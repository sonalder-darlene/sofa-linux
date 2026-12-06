//! The parental PIN: four digits, kept only as a salted hash, with a pause that grows after wrong tries. It lives in
//! a file of its own, so it never travels with the other settings. The wall clock times the pause, so it outlasts a
//! restart. No PIN set means nothing is locked.
//!
//! Four digits can be tried out offline whatever the hash: the pause is the real protection, the hash only avoids
//! keeping the PIN itself. The hash function comes from outside (the app has one from its toolkit).

use std::hash::{BuildHasher, RandomState};
use std::io;

use crate::settings::KeyFile;

/// The keys of the PIN's file.
pub const PIN: &[(&str, &str)] = &[("salt", ""), ("hash", ""), ("fails", "0"), ("last_fail", "0")];

/// How many digits a PIN has.
pub const LENGTH: usize = 4;
/// Wrong tries allowed before the first pause, for typos.
pub const FREE_TRIES: u32 = 5;
const FIRST_PAUSE_MS: u64 = 30_000;
const LONGEST_PAUSE_MS: u64 = 30 * 60_000;
const SALT_BYTES: usize = 16;

/// The hash of a PIN with its salt.
pub type Hasher = fn(pin: &str, salt: &[u8]) -> Vec<u8>;

/// What a try gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The PIN.
    Right,
    /// Not the PIN.
    Wrong {
        /// Tries left before a pause.
        tries_left: u32,
        /// The pause that has just started, in milliseconds, or 0.
        wait_ms: u64,
        /// Wrong tries in a row so far.
        fails: u32,
    },
    /// A pause is running, for this many milliseconds more: the PIN wasn't checked.
    Wait(u64),
}

/// The PIN of this install.
#[derive(Debug)]
pub struct Pin {
    file: KeyFile,
    hasher: Hasher,
}

/// Whether `pin` is four digits.
#[must_use]
pub fn valid(pin: &str) -> bool {
    pin.len() == LENGTH && pin.bytes().all(|b| b.is_ascii_digit())
}

/// The pause after `fails` wrong tries in a row, in milliseconds: 30 s after the fifth, doubling with each one
/// after, up to 30 minutes.
#[must_use]
pub fn pause_ms(fails: u32) -> u64 {
    if fails < FREE_TRIES {
        return 0;
    }
    (FIRST_PAUSE_MS << (fails - FREE_TRIES).min(6)).min(LONGEST_PAUSE_MS)
}

impl Pin {
    /// The PIN kept in `file` (loaded with [`PIN`]), hashed with `hasher`.
    #[must_use]
    pub fn new(file: KeyFile, hasher: Hasher) -> Self {
        Self { file, hasher }
    }

    /// Whether a PIN is set.
    #[must_use]
    pub fn is_set(&self) -> bool {
        !self.file.get("hash").is_empty() && !self.file.get("salt").is_empty()
    }

    /// Replaces any PIN; the wrong-try count starts again. False when `pin` isn't four digits.
    ///
    /// # Errors
    ///
    /// The file can't be written.
    pub fn set(&mut self, pin: &str) -> io::Result<bool> {
        if !valid(pin) {
            return Ok(false);
        }
        let salt = random_salt();
        let hash = (self.hasher)(pin, &salt);
        self.remove()?;
        self.file.set("salt", &hex(&salt))?;
        self.file.set("hash", &hex(&hash))?;
        Ok(true)
    }

    /// Turns the PIN off.
    ///
    /// # Errors
    ///
    /// The file can't be written.
    pub fn remove(&mut self) -> io::Result<()> {
        // The hash first: whatever goes wrong after, no PIN is left half set.
        for (key, default) in [("hash", ""), ("salt", ""), ("fails", "0"), ("last_fail", "0")] {
            self.file.set(key, default)?;
        }
        Ok(())
    }

    fn fails(&self) -> u32 {
        self.file.get("fails").parse().unwrap_or(0)
    }

    /// Milliseconds until another try is allowed, or 0; `now` is the wall clock in milliseconds.
    pub fn wait_left(&mut self, now: u64) -> u64 {
        let fails = self.fails();
        if fails < FREE_TRIES {
            return 0;
        }
        let last: u64 = self.file.get("last_fail").parse().unwrap_or(0);
        if now < last {
            // The clock was turned back: the pause starts again from now rather than being skipped.
            self.keep("last_fail", &now.to_string());
            return pause_ms(fails);
        }
        last.saturating_add(pause_ms(fails)).saturating_sub(now)
    }

    /// Tries `pin` at `now` (the wall clock in milliseconds).
    pub fn check(&mut self, pin: &str, now: u64) -> Outcome {
        let wait = self.wait_left(now);
        if wait > 0 {
            return Outcome::Wait(wait);
        }
        if self.matches(pin) {
            self.keep("fails", "0");
            self.keep("last_fail", "0");
            return Outcome::Right;
        }
        let fails = self.fails().saturating_add(1);
        self.keep("fails", &fails.to_string());
        self.keep("last_fail", &now.to_string());
        Outcome::Wrong { tries_left: FREE_TRIES.saturating_sub(fails), wait_ms: self.wait_left(now), fails }
    }

    fn matches(&self, pin: &str) -> bool {
        if !valid(pin) || !self.is_set() {
            return false;
        }
        let (Some(salt), Some(stored)) = (unhex(self.file.get("salt")), unhex(self.file.get("hash"))) else {
            return false;
        };
        let hash = (self.hasher)(pin, &salt);
        // Every byte is compared, whatever the first difference.
        hash.len() == stored.len() && hash.iter().zip(&stored).fold(0, |acc, (a, b)| acc | (a ^ b)) == 0
    }

    /// Writes a count. A write that fails leaves the value in memory, so the pause still holds for this run.
    fn keep(&mut self, key: &str, value: &str) {
        if let Err(error) = self.file.set(key, value) {
            eprintln!("sofa-tv-browser: the PIN file could not be written: {error}");
        }
    }
}

fn random_salt() -> [u8; SALT_BYTES] {
    // Each RandomState is keyed from the system's random source; two give 128 bits.
    let half = || RandomState::new().hash_one(0_u8).to_le_bytes();
    let mut salt = [0; SALT_BYTES];
    salt[..8].copy_from_slice(&half());
    salt[8..].copy_from_slice(&half());
    salt
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// When the PIN was last entered for Settings or History: they stay open after it until browsing is back on
/// screen, Sofa leaves the screen, or ten minutes pass. Anything else asks each time.
#[derive(Debug, Default, Clone, Copy)]
pub struct Gate {
    until_ms: Option<u64>,
}

impl Gate {
    /// How long an unlock lasts at most.
    pub const OPEN_MS: u64 = 10 * 60_000;

    /// Whether the PIN counts as entered at `now` (a clock that never goes back, in milliseconds).
    #[must_use]
    pub fn is_open(&self, now: u64) -> bool {
        self.until_ms.is_some_and(|until| now < until)
    }

    /// The PIN was entered at `now`.
    pub fn open(&mut self, now: u64) {
        self.until_ms = Some(now.saturating_add(Self::OPEN_MS));
    }

    /// Browsing is back on screen, or Sofa left it.
    pub fn close(&mut self) {
        self.until_ms = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    /// Not a real hash: enough to tell PINs and salts apart.
    fn toy_hash(pin: &str, salt: &[u8]) -> Vec<u8> {
        pin.bytes().chain(salt.iter().copied()).rev().collect()
    }

    fn pin() -> Pin {
        Pin::new(KeyFile::load(None, PIN), toy_hash)
    }

    #[test]
    fn a_pin_is_four_digits() {
        assert!(valid("0000"));
        assert!(valid("4821"));
        for odd in ["", "123", "12345", "12a4", "١٢٣٤", " 123", "1 23"] {
            assert!(!valid(odd), "{odd:?}");
        }
    }

    #[test]
    fn no_pin_is_set_until_one_is_chosen_and_none_after_it_is_removed() -> io::Result<()> {
        let mut p = pin();
        assert!(!p.is_set());
        assert!(!p.set("12345")?);
        assert!(!p.is_set());
        assert!(p.set("4821")?);
        assert!(p.is_set());
        assert_eq!(p.check("4821", NOW), Outcome::Right);
        p.remove()?;
        assert!(!p.is_set());
        assert!(matches!(p.check("4821", NOW), Outcome::Wrong { .. }));
        Ok(())
    }

    #[test]
    fn only_the_salt_and_the_hash_are_kept_and_each_pin_gets_its_own_salt() -> io::Result<()> {
        let mut p = pin();
        p.set("4821")?;
        let (salt, hash) = (p.file.get("salt").to_owned(), p.file.get("hash").to_owned());
        assert_eq!(salt.len(), 32);
        assert!(!hash.contains("4821"));
        assert_eq!(unhex(&hash), Some(toy_hash("4821", &unhex(&salt).unwrap_or_default())));
        p.set("4821")?;
        assert_ne!(p.file.get("salt"), salt);
        assert_eq!(p.check("4821", NOW), Outcome::Right);
        Ok(())
    }

    #[test]
    fn five_wrong_tries_are_free_then_the_pause_doubles_up_to_half_an_hour() {
        assert_eq!(pause_ms(0), 0);
        assert_eq!(pause_ms(4), 0);
        assert_eq!(pause_ms(5), 30_000);
        assert_eq!(pause_ms(6), 60_000);
        assert_eq!(pause_ms(7), 120_000);
        assert_eq!(pause_ms(10), 960_000);
        assert_eq!(pause_ms(11), 1_800_000);
        assert_eq!(pause_ms(12), 1_800_000);
        assert_eq!(pause_ms(u32::MAX), 1_800_000);
    }

    #[test]
    fn wrong_tries_count_down_to_a_pause_and_the_right_pin_clears_them() -> io::Result<()> {
        let mut p = pin();
        p.set("4821")?;
        for (i, left) in [4, 3, 2, 1].into_iter().enumerate() {
            let fails = u32::try_from(i + 1).unwrap_or(0);
            assert_eq!(p.check("0000", NOW), Outcome::Wrong { tries_left: left, wait_ms: 0, fails });
        }
        assert_eq!(p.check("0000", NOW), Outcome::Wrong { tries_left: 0, wait_ms: 30_000, fails: 5 });
        // During the pause nothing is checked, not even the right PIN.
        assert_eq!(p.check("4821", NOW + 1_000), Outcome::Wait(29_000));
        assert_eq!(p.wait_left(NOW + 29_999), 1);
        assert_eq!(p.wait_left(NOW + 30_000), 0);
        // The sixth wrong try doubles it.
        assert_eq!(p.check("1111", NOW + 30_000), Outcome::Wrong { tries_left: 0, wait_ms: 60_000, fails: 6 });
        assert_eq!(p.check("4821", NOW + 90_000), Outcome::Right);
        assert_eq!(p.wait_left(NOW + 90_000), 0);
        assert_eq!(p.check("0000", NOW + 90_001), Outcome::Wrong { tries_left: 4, wait_ms: 0, fails: 1 });
        Ok(())
    }

    #[test]
    fn a_clock_turned_back_starts_the_pause_again() -> io::Result<()> {
        let mut p = pin();
        p.set("4821")?;
        for _ in 0..5 {
            p.check("0000", NOW);
        }
        assert_eq!(p.wait_left(NOW - 3_600_000), 30_000);
        assert_eq!(p.wait_left(NOW - 3_600_000 + 10_000), 20_000);
        assert_eq!(p.wait_left(NOW - 3_600_000 + 30_000), 0);
        Ok(())
    }

    #[test]
    fn the_pause_outlasts_a_restart_and_a_damaged_file_matches_nothing() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("sofa-pin-test-{}", std::process::id())).join("pin.conf");
        let mut p = Pin::new(KeyFile::load(Some(path.clone()), PIN), toy_hash);
        p.set("4821")?;
        for _ in 0..5 {
            p.check("0000", NOW);
        }
        let mut again = Pin::new(KeyFile::load(Some(path.clone()), PIN), toy_hash);
        assert!(again.is_set());
        assert_eq!(again.check("4821", NOW + 5_000), Outcome::Wait(25_000));
        assert_eq!(again.check("4821", NOW + 30_000), Outcome::Right);
        let text = std::fs::read_to_string(&path)?;
        assert!(!text.contains("4821"), "{text}");
        // Values that aren't what Sofa writes are dropped when the file is read: the PIN then counts as not set.
        std::fs::write(&path, "salt=zz\nhash=12 34\nfails=-3\nlast_fail=soon\n")?;
        let mut odd = Pin::new(KeyFile::load(Some(path.clone()), PIN), toy_hash);
        assert!(!odd.is_set());
        assert_eq!(odd.wait_left(NOW), 0);
        std::fs::remove_file(&path)?;
        if let Some(dir) = path.parent() {
            std::fs::remove_dir(dir)?;
        }
        Ok(())
    }

    #[test]
    fn an_unlock_lasts_ten_minutes_or_until_it_is_closed() {
        let mut gate = Gate::default();
        assert!(!gate.is_open(0));
        gate.open(1_000);
        assert!(gate.is_open(1_000));
        assert!(gate.is_open(1_000 + Gate::OPEN_MS - 1));
        assert!(!gate.is_open(1_000 + Gate::OPEN_MS));
        gate.open(5_000);
        gate.close();
        assert!(!gate.is_open(5_001));
    }
}
