//! Fetching a file for Sofa itself (a filter list, a bookmarks file at a web address) through the web engine.
//!
//! The rules are [`sofa_core::fetch`]'s; the C++ side (`cpp/sofa/fetcher.*`) drives the engine. A fetch takes the
//! road a page's requests take (the same resolver, proxy and network code), in a profile of its own that keeps no
//! cookies and no cache, and every address it is about to contact, redirects included, is asked about first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};

use cxx_qt_lib::QString;
use sofa_core::fetch::{Failure, FetchError, FetchRequest};

use crate::paths;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("sofa/fetcher.h");

        /// Fetches `url` into a file in `folder`, giving up past `max_bytes`; `fetch_done(id, …)` follows on the
        /// main thread. From any thread.
        #[namespace = "sofa"]
        #[cxx_name = "startFetch"]
        fn start_fetch(id: u64, url: &QString, max_bytes: u64, folder: &QString);

        /// Ends the application's event loop with `code`.
        #[namespace = "sofa"]
        #[cxx_name = "endApp"]
        fn end_app(code: i32);
    }

    /// Why a fetch ended. The C++ side maps the engine's reasons onto these.
    #[namespace = "sofa"]
    #[derive(Debug)]
    enum FetchFailure {
        /// The file is there.
        None,
        Refused,
        TooLarge,
        TimedOut,
        Unreachable,
        Offline,
        NotFound,
        Forbidden,
        ServerError,
        Secure,
        Disk,
        Cancelled,
        Other,
    }

    #[namespace = "sofa"]
    extern "Rust" {
        /// Whether fetch `id` may ask `url` (the encoded address): its own address, then each redirect's.
        #[cxx_name = "fetchMayAsk"]
        fn fetch_may_ask(id: u64, url: &[u8]) -> bool;

        /// Fetch `id` ended: the file is at `path` (its type `kind`, fetched from `address` after redirects), or
        /// `failure` says why there is none.
        #[cxx_name = "fetchDone"]
        fn fetch_done(id: u64, failure: FetchFailure, path: &QString, kind: &QString, address: &QString);
    }
}

/// A fetched file, in Sofa's cache folder until this value is dropped.
#[derive(Debug)]
pub struct Fetched {
    path: PathBuf,
    /// The type the server gave the file (`text/plain`), "" when it gave none.
    pub kind: String,
    /// The address the file came from, after redirects.
    pub address: String,
}

impl Fetched {
    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file's bytes.
    ///
    /// # Errors
    ///
    /// The file can't be read.
    pub fn bytes(&self) -> Result<Vec<u8>, FetchError> {
        std::fs::read(&self.path).map_err(|_| FetchError::Disk)
    }

    /// The file as text; bytes that aren't UTF-8 become the replacement character.
    ///
    /// # Errors
    ///
    /// The file can't be read.
    pub fn text(&self) -> Result<String, FetchError> {
        self.bytes().map(|bytes| {
            String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
        })
    }
}

impl Drop for Fetched {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What a fetch ends with.
pub type Outcome = Result<Fetched, FetchError>;

struct Pending {
    request: FetchRequest,
    // What the rules said when they refused an address of this fetch.
    refused: Option<FetchError>,
    done: Box<dyn FnOnce(Outcome) + Send>,
}

fn pending() -> MutexGuard<'static, BTreeMap<u64, Pending>> {
    static PENDING: Mutex<BTreeMap<u64, Pending>> = Mutex::new(BTreeMap::new());
    // Each change is one insert or remove, so a lock poisoned by a panic elsewhere is used as it is.
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `http://` addresses may be fetched: in development builds only, to fetch from a test server.
pub const fn plain_http_allowed() -> bool {
    cfg!(debug_assertions)
}

/// The folder fetched files land in, made private; `None` when there is nowhere to put them.
fn folder() -> Option<PathBuf> {
    let dir = paths::cache_dir()?.join("fetch");
    sofa_core::settings::create_private_dir(&dir).ok()?;
    Some(dir)
}

/// Fetches `request`; `done` gets the file or the reason there is none, on the main thread, after this returns.
/// From any thread.
///
/// One exception: when the cache folder can't be made, `done` gets [`FetchError::Disk`] at once, on the calling
/// thread and before this returns. A `done` that touches Qt objects hops to their thread itself.
pub fn fetch(request: FetchRequest, done: impl FnOnce(Outcome) + Send + 'static) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let Some(folder) = folder() else {
        done(Err(FetchError::Disk));
        return;
    };
    // Only has to differ from the other ids.
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let address = QString::from(request.address());
    let max_bytes = request.max_bytes();
    pending().insert(id, Pending { request, refused: None, done: Box::new(done) });
    ffi::start_fetch(id, &address, max_bytes, &QString::from(folder.to_string_lossy().as_ref()));
}

/// Fetches `request` and waits for it. For worker threads only: on the main thread it would wait for ever, as the
/// answer comes through that thread.
pub fn fetch_and_wait(request: FetchRequest) -> Outcome {
    let (sender, receiver) = mpsc::channel();
    fetch(request, move |outcome| {
        // The receiver is gone only when its thread is, and then nobody wants the file.
        let _ = sender.send(outcome);
    });
    receiver.recv().unwrap_or(Err(FetchError::Cancelled))
}

fn fetch_may_ask(id: u64, url: &[u8]) -> bool {
    let Ok(url) = std::str::from_utf8(url) else { return false };
    // The fetch's own rules under the lock; the request rules after it is let go, as they may wait for the filter
    // lists to be read, and other threads starting a fetch would wait that long too.
    let Some(hop) = pending().get_mut(&id).map(|fetch| fetch.request.check_hop(url)) else { return false };
    let verdict = hop.and_then(|()| {
        if crate::request_policy().blocks_fetch(url) {
            Err(FetchError::Blocked(sofa_core::fetch::host_of(url)))
        } else {
            Ok(())
        }
    });
    match verdict {
        Ok(()) => true,
        Err(error) => {
            if let Some(fetch) = pending().get_mut(&id) {
                fetch.refused.get_or_insert(error);
            }
            false
        }
    }
}

fn fetch_done(id: u64, failure: ffi::FetchFailure, path: &QString, kind: &QString, address: &QString) {
    // Taken out before `done` runs, so `done` may start another fetch.
    let Some(fetch) = pending().remove(&id) else { return };
    let path = PathBuf::from(String::from(path));
    let outcome = match failure_of(failure) {
        None => Ok(Fetched { path, kind: String::from(kind), address: String::from(address) }),
        Some(failure) => {
            // Whatever part of the file arrived is not kept.
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
            Err(FetchError::from_failure(failure, &fetch.request.host(), fetch.refused))
        }
    };
    (fetch.done)(outcome);
}

fn failure_of(failure: ffi::FetchFailure) -> Option<Failure> {
    use ffi::FetchFailure as F;
    Some(match failure {
        F::None => return None,
        F::Refused => Failure::Refused,
        F::TooLarge => Failure::TooLarge,
        F::TimedOut => Failure::TimedOut,
        F::Unreachable => Failure::Unreachable,
        F::Offline => Failure::Offline,
        F::NotFound => Failure::NotFound,
        F::Forbidden => Failure::Forbidden,
        F::ServerError => Failure::ServerError,
        F::Secure => Failure::Secure,
        F::Disk => Failure::Disk,
        F::Cancelled => Failure::Cancelled,
        // A cxx enum can hold any number: one the C++ side doesn't name counts as "anything else".
        _ => Failure::Other,
    })
}
