//! `Lock`, the QML singleton for the parental PIN: whether one is set, choosing and checking it, the pause after
//! wrong tries, and how long an unlock of Settings or History lasts. The rules are in `sofa_core::pin`; the PIN's
//! file sits beside the settings, on its own.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("sofa/pinhash.h");

        /// PBKDF2 with HMAC-SHA-256 of `pin` with `salt`, `rounds` times over.
        #[namespace = "sofa"]
        #[cxx_name = "pinHash"]
        fn pin_hash(pin: &[u8], salt: &[u8], rounds: i32) -> Vec<u8>;
    }

    extern "RustQt" {
        /// The parental PIN, as QML sees it.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, active)]
        type Lock = super::LockRust;

        /// Saves `pin` (four digits) as the PIN; false when it isn't four digits or can't be written.
        #[qinvokable]
        fn choose(self: Pin<&mut Self>, pin: &QString) -> bool;
        /// Turns the PIN off.
        #[qinvokable]
        #[cxx_name = "turnOff"]
        fn turn_off(self: Pin<&mut Self>);
        /// Tries `pin`: `{result: "right" | "wrong" | "wait", triesLeft, waitMs, fails}`.
        #[qinvokable]
        fn check(self: Pin<&mut Self>, pin: &QString) -> QString;
        /// Milliseconds until another try is allowed, or 0.
        #[qinvokable]
        #[cxx_name = "waitLeft"]
        fn wait_left(self: Pin<&mut Self>) -> f64;
        /// Whether the PIN counts as entered for Settings and History (always, while none is set).
        #[qinvokable]
        #[cxx_name = "isOpen"]
        fn is_open(&self) -> bool;
        /// The PIN was entered for Settings or History: they stay open for a while.
        #[qinvokable]
        fn open(self: Pin<&mut Self>);
        /// Browsing is back on screen, or Sofa left it: Settings and History ask again.
        #[qinvokable]
        fn close(self: Pin<&mut Self>);
        /// The PIN's file, as shown to someone who forgot the PIN ("" when there is none).
        #[qinvokable]
        #[cxx_name = "filePath"]
        fn file_path(&self) -> QString;
    }
}

use std::pin::Pin as StdPin;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::json;
use sofa_core::pin::{Gate, Outcome, PIN, Pin};
use sofa_core::settings::KeyFile;

use crate::paths;
use crate::reply::text;

const PIN_FILE: &str = "pin.conf";
/// Rounds of the hash: enough that a check takes a moment, little enough for a small TV computer.
const HASH_ROUNDS: i32 = 10_000;

/// State behind [`qobject::Lock`].
#[derive(Debug)]
pub struct LockRust {
    /// Whether a PIN is set.
    active: bool,
    pin: Pin,
    gate: Gate,
    started: Instant,
}

impl Default for LockRust {
    fn default() -> Self {
        let pin = Pin::new(KeyFile::load(paths::config_dir().map(|d| d.join(PIN_FILE)), PIN), hash);
        Self { active: pin.is_set(), pin, gate: Gate::default(), started: Instant::now() }
    }
}

/// PBKDF2 with HMAC-SHA-256, from Qt.
fn hash(pin: &str, salt: &[u8]) -> Vec<u8> {
    qobject::pin_hash(pin.as_bytes(), salt, HASH_ROUNDS)
}

/// The wall clock in milliseconds since 1970.
fn wall_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl LockRust {
    /// Milliseconds since Sofa started, on a clock that never goes back.
    fn steady_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl qobject::Lock {
    fn choose(mut self: StdPin<&mut Self>, pin: &QString) -> bool {
        let saved = self.as_mut().rust_mut().pin.set(&String::from(pin)).unwrap_or_else(|error| {
            eprintln!("sofa-tv-browser: the PIN could not be saved: {error}");
            false
        });
        let active = self.pin.is_set();
        self.set_active(active);
        saved
    }

    fn turn_off(mut self: StdPin<&mut Self>) {
        if let Err(error) = self.as_mut().rust_mut().pin.remove() {
            eprintln!("sofa-tv-browser: the PIN could not be removed: {error}");
        }
        let active = self.pin.is_set();
        self.set_active(active);
    }

    fn check(self: StdPin<&mut Self>, pin: &QString) -> QString {
        let reply = match self.rust_mut().pin.check(&String::from(pin), wall_ms()) {
            Outcome::Right => json!({ "result": "right" }),
            Outcome::Wrong { tries_left, wait_ms, fails } => {
                json!({ "result": "wrong", "triesLeft": tries_left, "waitMs": wait_ms, "fails": fails })
            }
            Outcome::Wait(wait_ms) => json!({ "result": "wait", "waitMs": wait_ms }),
        };
        text(&reply)
    }

    fn wait_left(self: StdPin<&mut Self>) -> f64 {
        // At most half an hour: exact as a float.
        let ms = self.rust_mut().pin.wait_left(wall_ms());
        f64::from(u32::try_from(ms).unwrap_or(u32::MAX))
    }

    fn is_open(&self) -> bool {
        !self.pin.is_set() || self.gate.is_open(self.steady_ms())
    }

    fn open(self: StdPin<&mut Self>) {
        let now = self.steady_ms();
        self.rust_mut().gate.open(now);
    }

    fn close(self: StdPin<&mut Self>) {
        self.rust_mut().gate.close();
    }

    fn file_path(&self) -> QString {
        let path = paths::config_dir().map(|d| d.join(PIN_FILE));
        QString::from(path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default().as_str())
    }
}
