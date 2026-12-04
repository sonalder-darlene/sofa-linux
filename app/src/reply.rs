//! How the Rust side hands structured answers to QML: as JSON text.

use cxx_qt_lib::QString;
use serde_json::Value;

/// `value` as the JSON text QML parses.
pub fn text(value: &Value) -> QString {
    QString::from(value.to_string().as_str())
}
