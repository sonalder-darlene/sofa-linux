//! `BookmarkFetch`, a QML object that gets a bookmarks file from a web address, for computers under a TV where a
//! file is easier to reach by its address than through a file dialog. The file comes the way Sofa fetches its own
//! files ([`crate::fetch`]) and is then read like one picked from a folder.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// One screen's fetch of a bookmarks file.
        #[qobject]
        #[qml_element]
        type BookmarkFetch = super::BookmarkFetchRust;

        /// Starts fetching the file at the address typed. "" when the fetch began (`fetched` or `failed` follows),
        /// else why not, as a code (`problem` in texts.js). A fetch still under way is given up for the new one.
        #[qinvokable]
        fn start(self: Pin<&mut Self>, typed: &QString) -> QString;
        /// Lets go of the fetched file, once it is read.
        #[qinvokable]
        fn release(self: Pin<&mut Self>);

        /// The file is at `path` until `release` (or the next `start`).
        #[qsignal]
        fn fetched(self: Pin<&mut Self>, path: QString);
        /// There is no file: `why` as a code (`problem` in texts.js); `too_large` when it is larger than a bookmarks
        /// file may be.
        #[qsignal]
        fn failed(self: Pin<&mut Self>, why: QString, too_large: bool);
    }

    impl cxx_qt::Threading for BookmarkFetch {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use sofa_core::bookmark_file;
use sofa_core::fetch::{FetchError, FetchRequest, typed_address};

use crate::fetch::{self, Fetched};

/// State behind [`qobject::BookmarkFetch`].
#[derive(Debug, Default)]
pub struct BookmarkFetchRust {
    // Counts the fetches started here: only the latest one's answer is passed on.
    latest: u64,
    // The fetched file, kept until it is read.
    file: Option<Fetched>,
}

impl qobject::BookmarkFetch {
    fn start(mut self: Pin<&mut Self>, typed: &QString) -> QString {
        let Some(address) = typed_address(&String::from(typed)) else {
            return QString::from("type-bookmarks");
        };
        let max_bytes = u64::try_from(bookmark_file::MAX_BYTES).unwrap_or(u64::MAX);
        let request = match FetchRequest::new(&address, max_bytes, fetch::plain_http_allowed()) {
            Ok(request) => request,
            Err(error) => return QString::from(error.code().as_str()),
        };
        let serial = {
            let mut this = self.as_mut().rust_mut();
            this.file = None;
            this.latest += 1;
            this.latest
        };
        let thread = self.qt_thread();
        fetch::fetch(request, move |outcome| {
            let queued = thread.queue(move |mut object| {
                if object.latest != serial {
                    return;
                }
                match outcome {
                    Ok(file) => {
                        let path = QString::from(file.path().to_string_lossy().as_ref());
                        object.as_mut().rust_mut().file = Some(file);
                        object.as_mut().fetched(path);
                    }
                    Err(error) => {
                        let too_large = error == FetchError::TooLarge;
                        object.as_mut().failed(QString::from(error.code().as_str()), too_large);
                    }
                }
            });
            // Refused only once the screen (and this object with it) is gone: nobody waits for the file.
            drop(queued);
        });
        QString::default()
    }

    fn release(self: Pin<&mut Self>) {
        self.rust_mut().file = None;
    }
}
