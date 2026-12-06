//! `PointerSites`, the QML singleton behind the pointer per site and its speed ([`sofa_core::pointer_sites`]).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The sites where the remote's arrows go to the page, and the pointer's speed.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type PointerSites = super::PointerSitesRust;

        /// Whether the pointer is off on the page at `url`: the arrows go to the page there.
        #[qinvokable]
        #[cxx_name = "keysToPage"]
        fn keys_to_page(&self, url: &QString) -> bool;
        /// Turns the pointer off (`keys`) or back on for the site of the page at `url`; false for a page without a
        /// site (nothing changes then).
        #[qinvokable]
        fn set(self: Pin<&mut Self>, url: &QString, keys: bool) -> bool;
        /// The pointer's speed stored as `value` (Settings' `cursor_speed`), as a factor of the normal speed.
        #[qinvokable]
        #[cxx_name = "speedFactor"]
        fn speed_factor(&self, value: &QString) -> f64;
        /// Reads the sites again from their file (a restored backup wrote it).
        #[qinvokable]
        fn reload(self: Pin<&mut Self>);
    }
}

use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use sofa_core::pointer_sites::{self, KeysToPage};

use crate::paths;

/// The file the sites are kept in, in Sofa's configuration folder.
pub(crate) const FILE: &str = "keys-to-page.txt";

/// State behind [`qobject::PointerSites`].
#[derive(Debug)]
pub struct PointerSitesRust {
    sites: KeysToPage,
}

impl Default for PointerSitesRust {
    fn default() -> Self {
        Self { sites: KeysToPage::load(paths::config_dir().map(|d| d.join(FILE))) }
    }
}

impl qobject::PointerSites {
    fn keys_to_page(&self, url: &QString) -> bool {
        self.sites.keys_to_page(&String::from(url))
    }

    fn set(self: Pin<&mut Self>, url: &QString, keys: bool) -> bool {
        match self.rust_mut().sites.set(&String::from(url), keys) {
            Ok(changed) => changed,
            Err(error) => {
                eprintln!("sofa: could not keep the pointer's sites: {error}");
                true
            }
        }
    }

    fn speed_factor(&self, value: &QString) -> f64 {
        pointer_sites::speed_factor(&String::from(value))
    }

    fn reload(self: Pin<&mut Self>) {
        self.rust_mut().sites = PointerSitesRust::default().sites;
    }
}
