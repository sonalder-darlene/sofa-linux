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
}
