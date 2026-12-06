//! `Switches`, the QML singleton for the page switches in Settings ([`sofa_core::page_rules`]): it tells the web
//! engine what they mean, and pages bind to the ones each view sets itself.
//!
//! The settings themselves stay with `Session`; this object is told each change.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("sofa/page_rules.h");

        /// Whether cookies may be kept and read, for the site in the address bar and for content from other sites.
        #[namespace = "sofa"]
        #[cxx_name = "setCookieRules"]
        fn set_cookie_rules(first_party: bool, third_party: bool);

        /// Whether every request carries Global Privacy Control.
        #[namespace = "sofa"]
        #[cxx_name = "setSendGpc"]
        fn set_send_gpc(on: bool);
    }

    extern "RustQt" {
        /// The page switches.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, javascript)]
        #[qproperty(bool, autoplay)]
        #[qproperty(bool, gpc)]
        #[qproperty(QString, gpc_script, cxx_name = "gpcScript")]
        type Switches = super::SwitchesRust;

        /// The setting `key` was switched `on` or off (after `Session` saved it): the web engine and the pages
        /// follow at once.
        #[qinvokable]
        fn switched(self: Pin<&mut Self>, key: &QString, on: bool);
    }
}

use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use sofa_core::page_rules::{self, PageRules};
use sofa_core::settings::{KeyFile, SETTINGS};

use crate::paths;

/// State behind [`qobject::Switches`].
#[derive(Debug)]
pub struct SwitchesRust {
    rules: PageRules,
    /// Pages run their scripts.
    javascript: bool,
    /// Video and sound may start without a press.
    autoplay: bool,
    /// Pages are told Global Privacy Control is on.
    gpc: bool,
    /// What tells a page's scripts so, run before them.
    gpc_script: QString,
}

impl Default for SwitchesRust {
    fn default() -> Self {
        let rules = saved();
        Self {
            rules,
            javascript: rules.javascript,
            autoplay: rules.autoplay,
            gpc: rules.send_gpc,
            gpc_script: QString::from(page_rules::GPC_SCRIPT),
        }
    }
}

fn saved() -> PageRules {
    PageRules::read(&KeyFile::load(paths::config_dir().map(|d| d.join("settings.conf")), SETTINGS))
}

/// Tells the web engine what `rules` mean for cookies and request headers.
fn hand_over(rules: PageRules) {
    qobject::set_cookie_rules(rules.cookie_allowed(false), rules.cookie_allowed(true));
    qobject::set_send_gpc(rules.send_gpc);
}

/// Hands the saved switches to the web engine, before the first page loads.
pub fn apply_saved() {
    hand_over(saved());
}

impl qobject::Switches {
    fn switched(mut self: Pin<&mut Self>, key: &QString, on: bool) {
        let rules = self.rules.with(&String::from(key), on);
        self.as_mut().rust_mut().rules = rules;
        hand_over(rules);
        self.as_mut().set_javascript(rules.javascript);
        self.as_mut().set_autoplay(rules.autoplay);
        self.as_mut().set_gpc(rules.send_gpc);
    }
}
