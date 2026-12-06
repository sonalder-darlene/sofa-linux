//! `Core`, the QML singleton for the app's version and the `--check` report.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The Rust core, as QML sees it.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, version)]
        type Core = super::CoreRust;

        /// Prints one line of the `--check` report on standard output.
        #[qinvokable]
        fn report(&self, line: &QString);
        /// How long the notice `text` stays on screen, in milliseconds: longer for more words.
        #[qinvokable]
        #[cxx_name = "noticeMs"]
        fn notice_ms(&self, text: &QString) -> i32;
        /// The ways to donate that Support Sofa lists: `[{id, address, short}]`.
        #[qinvokable]
        fn coins(&self) -> QString;
        /// The licence Sofa comes under, in full.
        #[qinvokable]
        fn licence(&self) -> QString;
        /// The notices for what Sofa includes from others, in full.
        #[qinvokable]
        fn notices(&self) -> QString;
        /// The page sizes Settings offers, in percent: a JSON array of numbers.
        #[qinvokable]
        #[cxx_name = "textSizes"]
        fn text_sizes(&self) -> QString;
        /// The zoom pages get for the stored size `stored` (1 for their own size).
        #[qinvokable]
        #[cxx_name = "pageZoom"]
        fn page_zoom(&self, stored: &QString) -> f64;
    }
}

use cxx_qt_lib::QString;

/// State behind [`qobject::Core`].
#[derive(Debug)]
pub struct CoreRust {
    version: QString,
}

impl Default for CoreRust {
    fn default() -> Self {
        Self { version: QString::from(env!("CARGO_PKG_VERSION")) }
    }
}

impl qobject::Core {
    fn report(&self, line: &QString) {
        println!("{line}");
    }

    fn notice_ms(&self, text: &QString) -> i32 {
        i32::try_from(sofa_core::notice::show_ms(&String::from(text))).unwrap_or(i32::MAX)
    }

    fn coins(&self) -> QString {
        let list: Vec<serde_json::Value> = sofa_core::donations::COINS
            .iter()
            .map(|c| serde_json::json!({ "id": c.id, "address": c.address, "short": sofa_core::donations::short(c.address) }))
            .collect();
        crate::reply::text(&serde_json::Value::Array(list))
    }

    fn licence(&self) -> QString {
        QString::from(include_str!("../../LICENSE"))
    }

    fn notices(&self) -> QString {
        QString::from(include_str!("../../NOTICE.md"))
    }

    fn text_sizes(&self) -> QString {
        crate::reply::text(&serde_json::json!(sofa_core::page_look::TEXT_SIZES))
    }

    fn page_zoom(&self, stored: &QString) -> f64 {
        sofa_core::page_look::zoom(&String::from(stored))
    }
}
