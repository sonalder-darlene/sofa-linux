//! `LinkMenu`, the QML singleton behind the menu of a link or picture held on a page ([`sofa_core::link_menu`]): what
//! it offers, its title, and the other programs a link can be opened in.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The link and picture menu.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type LinkMenu = super::LinkMenuRust;

        /// The menu for a press on `link` and `image` (either may be ""): its actions' names, comma-separated, in
        /// order; "" when there is nothing to offer.
        #[qinvokable]
        fn actions(&self, link: &QString, image: &QString) -> QString;

        /// The menu's title: the short address of the link, else of the picture; "" for none.
        #[qinvokable]
        fn title(&self, link: &QString, image: &QString) -> QString;

        /// The other programs on the computer that open web addresses, as JSON `[{id, name}]`, by name.
        #[qinvokable]
        fn openers(&self) -> QString;

        /// Opens `address` in the program `id` of [`Self::openers`]: "" when it started, "gone" when it is no longer
        /// installed, "failed" when it could not be started.
        #[qinvokable]
        #[cxx_name = "openIn"]
        fn open_in(&self, id: &QString, address: &QString) -> QString;
    }

    extern "RustQt" {
        /// Gets a picture held on a page into a file, for the start page's background.
        #[qobject]
        #[qml_element]
        type PictureFetch = super::PictureFetchRust;

        /// Starts getting the picture at `image` (a web or `data:` address) shown on the page at `page`. One of
        /// `fetched` or `failed` follows; a fetch still under way is given up for the new one.
        #[qinvokable]
        fn start(self: Pin<&mut Self>, image: &QString, page: &QString);
        /// Lets go of the fetched file, once it is read.
        #[qinvokable]
        fn release(self: Pin<&mut Self>);

        /// The picture is in the file at `path` until `release` (or the next `start`).
        #[qsignal]
        fn fetched(self: Pin<&mut Self>, path: QString);
        /// There is no picture: `why` is "blocked" (a site the blockers stop), "large" or "unreadable".
        #[qsignal]
        fn failed(self: Pin<&mut Self>, why: QString);
    }

    impl cxx_qt::Threading for PictureFetch {}
}

use std::path::{Path, PathBuf};
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use sofa_core::background::MAX_SOURCE_BYTES;
use sofa_core::fetch::{FetchError, FetchRequest};
use sofa_core::link_menu::{self, Opener};
use sofa_core::players;
use sofa_core::requests::{Request, ResourceKind};

use crate::fetch::{self, Fetched};
use crate::paths;

/// State behind [`qobject::LinkMenu`]: none, the programs are looked up each time.
#[derive(Debug, Default)]
pub struct LinkMenuRust;

/// The menu title's longest length, in characters.
const TITLE_MAX: usize = 80;

fn found() -> Vec<Opener> {
    let var = |name: &str| std::env::var(name).ok();
    let dirs =
        players::entry_dirs(var("XDG_DATA_HOME").as_deref(), var("XDG_DATA_DIRS").as_deref(), var("HOME").as_deref());
    link_menu::openers(&dirs, crate::APP_ID)
}

impl qobject::LinkMenu {
    fn actions(&self, link: &QString, image: &QString) -> QString {
        let ids: Vec<&str> = link_menu::actions(&String::from(link), &String::from(image))
            .into_iter()
            .map(link_menu::Action::id)
            .collect();
        QString::from(ids.join(",").as_str())
    }

    fn title(&self, link: &QString, image: &QString) -> QString {
        QString::from(link_menu::title(&String::from(link), &String::from(image), TITLE_MAX).as_str())
    }

    fn openers(&self) -> QString {
        let list: Vec<serde_json::Value> =
            found().iter().map(|o| serde_json::json!({ "id": o.id, "name": o.name })).collect();
        QString::from(serde_json::Value::Array(list).to_string().as_str())
    }

    fn open_in(&self, id: &QString, address: &QString) -> QString {
        let (id, address) = (String::from(id), String::from(address));
        if !link_menu::can_open_elsewhere(&address) {
            return QString::from("failed");
        }
        let Some(opener) = found().into_iter().find(|o| o.id == id) else { return QString::from("gone") };
        match crate::players_object::start(&opener.command(&address)) {
            Ok(()) => QString::from(""),
            Err(error) => {
                eprintln!("sofa: could not start {}: {error}", opener.id);
                QString::from("failed")
            }
        }
    }
}

/// Where the picture fetched for the background is: a fetched file (deleted when dropped), or one written here from
/// a `data:` address (deleted on release).
#[derive(Debug)]
enum Kept {
    Fetched(Fetched),
    Written(PathBuf),
}

impl Kept {
    fn path(&self) -> &Path {
        match self {
            Self::Fetched(file) => file.path(),
            Self::Written(path) => path,
        }
    }

    /// The file's path, as QML takes it.
    fn shown(&self) -> QString {
        QString::from(self.path().to_string_lossy().as_ref())
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Self::Written(path) = self {
            // Only this file, made here a moment ago; a failure leaves it in the cache folder.
            let _ = std::fs::remove_file(path);
        }
    }
}

/// State behind [`qobject::PictureFetch`].
#[derive(Debug, Default)]
pub struct PictureFetchRust {
    // Counts the fetches started here: only the latest one's answer is passed on.
    latest: u64,
    file: Option<Kept>,
}

/// Whether the blockers would stop the picture at `image` on the page at `page`.
fn blocked(image: &str, page: &str) -> bool {
    let blocker = crate::ad_blocker();
    blocker.lists_host(image) && blocker.is_on_for(page)
        || blocker.blocks(&Request { url: image, first_party: page, kind: ResourceKind::Image })
}

impl qobject::PictureFetch {
    fn start(mut self: Pin<&mut Self>, image: &QString, page: &QString) {
        let (image, page) = (String::from(image), String::from(page));
        let serial = {
            let mut this = self.as_mut().rust_mut();
            this.file = None;
            this.latest += 1;
            this.latest
        };
        let max_bytes = usize::try_from(MAX_SOURCE_BYTES).unwrap_or(usize::MAX);
        if let Some(bytes) = link_menu::data_url_bytes(&image, max_bytes) {
            let path = paths::cache_dir().map(|d| d.join(format!("start-page-picture-{serial}")));
            match path.filter(|p| p.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())) {
                Some(path) if std::fs::write(&path, bytes).is_ok() => {
                    let kept = Kept::Written(path);
                    let shown = kept.shown();
                    self.as_mut().rust_mut().file = Some(kept);
                    self.as_mut().fetched(shown);
                }
                _ => self.as_mut().failed(QString::from("unreadable")),
            }
            return;
        }
        if blocked(&image, &page) {
            self.as_mut().failed(QString::from("blocked"));
            return;
        }
        let request = match FetchRequest::new(&image, MAX_SOURCE_BYTES, fetch::plain_http_allowed()) {
            Ok(request) => request,
            Err(_) => {
                self.as_mut().failed(QString::from("unreadable"));
                return;
            }
        };
        let thread = self.qt_thread();
        fetch::fetch(request, move |outcome| {
            let queued = thread.queue(move |mut object| {
                if object.latest != serial {
                    return;
                }
                match outcome {
                    Ok(file) => {
                        let kept = Kept::Fetched(file);
                        let path = kept.shown();
                        object.as_mut().rust_mut().file = Some(kept);
                        object.as_mut().fetched(path);
                    }
                    Err(FetchError::TooLarge) => object.as_mut().failed(QString::from("large")),
                    Err(FetchError::Blocked(_)) => object.as_mut().failed(QString::from("blocked")),
                    Err(_) => object.as_mut().failed(QString::from("unreadable")),
                }
            });
            // Refused only once the window (and this object with it) is gone: nobody waits for the picture.
            drop(queued);
        });
    }

    fn release(self: Pin<&mut Self>) {
        self.rust_mut().file = None;
    }
}
