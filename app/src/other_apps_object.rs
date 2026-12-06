//! `OtherApps`, the QML singleton that says whether an address a page wants to load would start another app
//! ([`sofa_core::other_apps`]).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Pages never start other apps.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type OtherApps = super::OtherAppsRust;

        /// What to do with `url`, which a page is about to load: "" to let it load, "-" to drop it (only another
        /// app could open it), or the web address to load in its place.
        #[qinvokable]
        fn instead(&self, url: &QString) -> QString;
    }
}

use cxx_qt_lib::QString;
use sofa_core::other_apps::{Leaving, leaving};

/// State behind [`qobject::OtherApps`]: none.
#[derive(Debug, Default)]
pub struct OtherAppsRust;

impl qobject::OtherApps {
    fn instead(&self, url: &QString) -> QString {
        QString::from(answer(&leaving(&String::from(url))))
    }
}

/// `leaving` as QML reads it.
fn answer(leaving: &Leaving) -> &str {
    match leaving {
        Leaving::Stays => "",
        Leaving::OtherApp => "-",
        Leaving::Fallback(page) => page,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_answers_cannot_be_mistaken_for_each_other() {
        assert_eq!(answer(&leaving("https://example.com/")), "");
        assert_eq!(answer(&leaving("mailto:someone@example.com")), "-");
        assert_eq!(
            answer(&leaving("intent://x#Intent;scheme=app;S.browser_fallback_url=https%3A%2F%2Fexample.com%2Fa;end")),
            "https://example.com/a"
        );
    }
}
