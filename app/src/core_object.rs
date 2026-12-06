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
        /// The ways to donate that Support Sofa lists: `[{id, address, short}]`.
        #[qinvokable]
        fn coins(&self) -> QString;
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

    fn coins(&self) -> QString {
        let list: Vec<serde_json::Value> = sofa_core::donations::COINS
            .iter()
            .map(|c| serde_json::json!({ "id": c.id, "address": c.address, "short": sofa_core::donations::short(c.address) }))
            .collect();
        crate::reply::text(&serde_json::Value::Array(list))
    }
}
