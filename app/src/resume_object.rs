//! `Resume`, the QML singleton for "Continue from": where long videos were left (the rules are in
//! `sofa_core::resume`), kept in the state folder.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Places in long videos.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Resume = super::ResumeRust;

        /// The place (seconds) to offer for the video of the page at `url`, which is at `position`; -1 for none
        /// (none kept, too old, not ahead, or private browsing: `in_private`).
        #[qinvokable]
        fn offer(self: Pin<&mut Self>, url: &QString, position: f64, in_private: bool) -> f64;
        /// The video of the page at `url` is at `position` of `duration`, `paused` or not: kept every five seconds
        /// while it plays, and at once when it pauses.
        #[qinvokable]
        fn remember(self: Pin<&mut Self>, url: &QString, position: f64, duration: f64, paused: bool, in_private: bool);
        /// Forgets every place (clearing browsing data).
        #[qinvokable]
        fn clear(self: Pin<&mut Self>);
    }
}

use std::pin::Pin;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use sofa_core::resume::ResumePoints;

/// The file in the state folder.
pub const RESUME_FILE: &str = "resume-points";
/// How often a playing video's place is written.
const SAVE_EVERY: Duration = Duration::from_secs(5);

/// State behind [`qobject::Resume`]: the places, read when first needed, and when they were last written.
#[derive(Debug, Default)]
pub struct ResumeRust {
    points: Option<ResumePoints>,
    saved: Option<Instant>,
}

impl ResumeRust {
    fn points(&mut self) -> &mut ResumePoints {
        self.points.get_or_insert_with(|| ResumePoints::load(crate::paths::state_dir().map(|d| d.join(RESUME_FILE))))
    }
}

/// Milliseconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl qobject::Resume {
    fn offer(self: Pin<&mut Self>, url: &QString, position: f64, in_private: bool) -> f64 {
        if in_private {
            return -1.0;
        }
        self.rust_mut().points().offer(&String::from(url), position, now()).unwrap_or(-1.0)
    }

    fn remember(self: Pin<&mut Self>, url: &QString, position: f64, duration: f64, paused: bool, in_private: bool) {
        let mut this = self.rust_mut();
        if !paused && this.saved.is_some_and(|at| at.elapsed() < SAVE_EVERY) {
            return;
        }
        this.saved = Some(Instant::now());
        if let Err(error) = this.points().save(&String::from(url), position, duration, in_private, now()) {
            eprintln!("sofa-tv-browser: the places in videos could not be saved: {error}");
        }
    }

    fn clear(self: Pin<&mut Self>) {
        if let Err(error) = self.rust_mut().points().clear() {
            eprintln!("sofa-tv-browser: the places in videos could not be cleared: {error}");
        }
    }
}
