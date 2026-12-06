//! The filter lists at work: which lists are on ([`sofa_core::filter_lists`]), downloading them through the web
//! engine ([`crate::fetch`]), and compiling them for the ad blocker, all on one worker thread so the window never
//! waits for a download or for the compiler.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use sofa_core::ads::CompiledLists;
use sofa_core::fetch::{FetchError, FetchRequest};
use sofa_core::filter_lists::{ListError, ListFacts, ListStore, MAX_LIST_BYTES};

use crate::{fetch, paths};

/// Why lists are downloaded, which decides what is said once they are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Automatic updates: nothing is said.
    Auto,
    /// "Update" on one list, or a list switched on that was never downloaded.
    One,
    /// "Update all lists".
    All,
    /// "Stronger ad blocking" switched on.
    Stronger,
    /// A list added by its address: it only stays when its download worked.
    Add,
}

impl Purpose {
    /// The name QML knows this purpose by.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::One => "one",
            Self::All => "all",
            Self::Stronger => "stronger",
            Self::Add => "add",
        }
    }
}

/// How one round of downloads went.
#[derive(Debug)]
pub struct Round {
    /// Why it was made.
    pub purpose: Purpose,
    /// Each list's name, with how many rules it has now or why it has no new text.
    pub lists: Vec<(String, Result<u32, ListError>)>,
}

enum Job {
    Compile,
    Download { ids: Vec<String>, purpose: Purpose },
}

/// Called on the worker thread once the lists in use changed, with the rounds of downloads that ended since.
type Listener = Box<dyn Fn(Vec<Round>) + Send>;

/// The lists and the thread that works on them.
pub struct Filters {
    store: Mutex<ListStore>,
    jobs: OnceLock<mpsc::Sender<Job>>,
    // The lists whose download is under way or waiting its turn.
    busy: Mutex<Vec<String>>,
    listener: Mutex<Option<Listener>>,
}

/// Sofa's filter lists (kept in the data folder).
pub fn filters() -> &'static Filters {
    static FILTERS: OnceLock<Filters> = OnceLock::new();
    FILTERS.get_or_init(|| Filters {
        store: Mutex::new(ListStore::open(folder())),
        jobs: OnceLock::new(),
        busy: Mutex::new(Vec::new()),
        listener: Mutex::new(None),
    })
}

fn folder() -> Option<PathBuf> {
    paths::data_dir().map(|dir| dir.join("filters"))
}

/// Now, in milliseconds since 1970.
pub fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// When this copy of Sofa was installed, in milliseconds since 1970: the date of its program file, which is how old
/// the built-in lists are at most. 0 when the file doesn't say (some package stores date every file 1970); the
/// built-in lists then count as due for the first automatic update.
pub fn installed_ms() -> u64 {
    let modified = std::env::current_exe().and_then(std::fs::metadata).and_then(|file| file.modified());
    let since = modified.ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

impl Filters {
    /// Starts the worker thread and has it compile the lists that are on. Until they are in, the first pages'
    /// requests wait for them (that tenth of a second), so they load without their ads.
    pub fn start(&'static self) {
        let (sender, receiver) = mpsc::channel();
        if self.jobs.set(sender).is_err() {
            // Started already.
            return;
        }
        let spawned = std::thread::Builder::new().name("sofa-filters".to_owned()).spawn(move || self.work(&receiver));
        match spawned {
            Ok(_) => {
                crate::ad_blocker().loading();
                self.send(Job::Compile);
            }
            Err(error) => {
                eprintln!("sofa-tv-browser: the filter lists could not be loaded ({error}); ads are not blocked");
            }
        }
    }

    /// The lists. Held only for a look or a change, never across a download.
    pub fn store(&self) -> MutexGuard<'_, ListStore> {
        // Every change leaves the store whole (one field or one entry), so a lock poisoned by a panic elsewhere is
        // used as it is.
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has `listener` called (on the worker thread) each time the lists in use changed.
    pub fn listen(&self, listener: impl Fn(Vec<Round>) + Send + 'static) {
        *self.listener.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(listener));
    }

    /// Whether list `id` is being downloaded, or waits for its turn.
    pub fn is_busy(&self, id: &str) -> bool {
        self.busy().iter().any(|busy| busy == id)
    }

    /// Whether any list is being downloaded.
    pub fn any_busy(&self) -> bool {
        !self.busy().is_empty()
    }

    fn busy(&self) -> MutexGuard<'_, Vec<String>> {
        // A list of names: whole after every change.
        self.busy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Compiles the lists that are on again, after a change to which ones are.
    pub fn compile_soon(&self) {
        self.send(Job::Compile);
    }

    /// Downloads the lists `ids` one after the other, then compiles.
    pub fn download(&self, ids: Vec<String>, purpose: Purpose) {
        if ids.is_empty() {
            return;
        }
        self.busy().extend(ids.iter().cloned());
        self.send(Job::Download { ids, purpose });
    }

    fn send(&self, job: Job) {
        // Without the worker thread (it couldn't be started) nothing is compiled, and that was said then.
        if let Some(jobs) = self.jobs.get()
            && jobs.send(job).is_err()
        {
            eprintln!("sofa-tv-browser: the filter lists' thread has ended; the lists stay as they are");
        }
    }

    fn work(&self, jobs: &mpsc::Receiver<Job>) {
        let mut rounds = Vec::new();
        let mut next = jobs.recv().ok();
        while let Some(job) = next.take() {
            if let Job::Download { ids, purpose } = job {
                rounds.push(self.download_now(ids, purpose));
            }
            next = match jobs.try_recv() {
                Ok(job) => Some(job),
                // Nothing else waits: the lists are compiled once for all that changed.
                Err(mpsc::TryRecvError::Empty) => {
                    self.compile();
                    self.tell(std::mem::take(&mut rounds));
                    jobs.recv().ok()
                }
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
        }
    }

    fn download_now(&self, ids: Vec<String>, purpose: Purpose) -> Round {
        let mut lists = Vec::with_capacity(ids.len());
        for id in ids {
            let address = self.store().get(&id).and_then(|list| list.url.clone());
            let downloaded = match &address {
                Some(address) => download_text(address),
                // The store says so itself below.
                None => Err(FetchError::Other),
            };
            let mut store = self.store();
            let result = store.refresh(&id, now_ms(), |_| downloaded);
            let name = store.get(&id).map_or_else(|| id.clone(), |list| list.name.clone());
            if purpose == Purpose::Add
                && result.is_err()
                && let Err(error) = store.remove(&id)
            {
                eprintln!("sofa-tv-browser: a list that couldn't be downloaded could not be taken out again: {error}");
            }
            drop(store);
            self.busy().retain(|busy| *busy != id);
            lists.push((name, result.map(|facts| facts.rules)));
        }
        Round { purpose, lists }
    }

    fn compile(&self) {
        let (texts, uncounted) = {
            let store = self.store();
            let uncounted: Vec<String> =
                store.lists().iter().filter(|list| list.rules == 0).map(|list| list.id.clone()).collect();
            (store.texts(), uncounted)
        };
        // A built-in list is counted the first time it is compiled: Settings shows how many rules each list has.
        let counted: Vec<(&str, u32)> = texts
            .iter()
            .filter(|text| uncounted.contains(&text.id))
            .map(|text| (text.id.as_str(), ListFacts::of(&text.text).rules))
            .collect();
        if !counted.is_empty() {
            let mut store = self.store();
            for (id, rules) in &counted {
                store.set_rules(id, *rules);
            }
            if let Err(error) = store.save() {
                eprintln!("sofa-tv-browser: {error}");
            }
        }
        crate::ad_blocker().publish(CompiledLists::compile(&texts));
    }

    fn tell(&self, rounds: Vec<Round>) {
        if let Some(listener) = self.listener.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            listener(rounds);
        }
    }
}

/// The text of the list at `address`, fetched the way Sofa fetches its own files.
fn download_text(address: &str) -> Result<String, FetchError> {
    let request = FetchRequest::new(address, MAX_LIST_BYTES, fetch::plain_http_allowed())?;
    fetch::fetch_and_wait(request)?.text()
}
