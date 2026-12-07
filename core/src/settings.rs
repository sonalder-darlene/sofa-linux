//! Sofa's settings and its session (the tab list, the page left off), each a small `key=value` text file.
//!
//! Only known keys are kept, and each value is checked before it is stored, so a hand-edited or damaged file can't
//! put anything odd in front of the rest of the app. Files are replaced in one step (written beside, then renamed),
//! so a crash never leaves half a file.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::address;
use crate::arrangement::{Arrangement, HomeLayout, MENU};
use crate::background;
use crate::dns;
use crate::history_days;
use crate::page_look;
use crate::players;
use crate::pointer_sites;
use crate::shared_file;
use crate::start::{self, Choice};

/// The keys Settings keeps, with their defaults. The names match Sofa on Android, so a settings backup reads the same.
pub const SETTINGS: &[(&str, &str)] = &[
    // Empty until the user chose one at first start: Sofa doesn't pick a search engine for them.
    ("search_engine", ""),
    ("open_at_start", "home"),
    ("start_page", ""),
    ("adblock", "true"),
    // Whether the filter lists that are on are downloaded again every few days.
    ("auto_update_lists", "false"),
    // The questions about ad blocking were asked once: the offer of stronger blocking, and keeping lists up to date.
    ("stronger_asked", "false"),
    ("list_updates_asked", "false"),
    // Days, or -1 (always) or 0 (never): crate::history_days.
    ("history_days", "90"),
    // Custom DNS (crate::dns): the main and the fallback service, each a built-in service's id, a DNS over HTTPS
    // address typed in, or "" for none; and "never use the system's DNS".
    ("dns_main", ""),
    ("dns_fallback", ""),
    ("dns_strict", "false"),
    // The page switches (crate::page_rules).
    ("cookies", "true"),
    ("block_3p_cookies", "true"),
    ("send_gpc", "false"),
    ("javascript", "true"),
    ("autoplay", "true"),
    // The menu's buttons in the user's order, hidden ones marked; "" is the default menu (crate::arrangement).
    ("menu_buttons", ""),
    // The start page's rows, buttons and lines of bookmarks; "" is the default page (crate::arrangement).
    ("home_layout", ""),
    // Whether the start page shows Most visited.
    ("most_visited", "true"),
    // What the start page is drawn on, and how much its picture is veiled (crate::background).
    ("home_background", ""),
    ("home_dim", background::DEFAULT_DIM),
    // How large pages are shown, in percent (crate::page_look), and whether sites without a dark theme are darkened.
    ("text_zoom", "100"),
    ("dark_pages", "false"),
    // Whether Back on a page goes to the page before it, when there is one, instead of opening the menu.
    ("back_goes_back", "false"),
    // Whether cookies, site storage, cache, history, the places in videos and the open tabs go each time Sofa closes
    // (crate::clearing).
    ("clear_on_exit", "false"),
    // The player "Play in…" sends videos to: a desktop entry of crate::players::KNOWN, "ask" (every time), or
    // empty until one was chosen.
    ("video_player", ""),
    // Videos in full screen go to that player by themselves.
    ("force_external_player", "false"),
    // The pointer's speed: 1 slow, 2 normal, 3 fast (crate::pointer_sites).
    ("cursor_speed", "2"),
];

/// The keys the session file keeps: browsing state, never part of a settings backup.
pub const SESSION: &[(&str, &str)] = &[
    ("tabs", ""),
    ("last_page", ""),
    // The engine version the "out of date" notice was last shown for, and when (seconds since 1970).
    ("engine_warned_version", ""),
    ("engine_warned_at", "0"),
    // Which of the web engine's profiles is in use: it counts up each time browsing data is cleared (crate::clearing).
    ("profile", "0"),
];

/// One `key=value` file with a fixed set of keys.
///
/// Another Sofa process (a web app's window) may write the same file: [`KeyFile::set`] reads it again first and
/// changes only the key it sets ([`crate::shared_file`]).
#[derive(Debug, Clone)]
pub struct KeyFile {
    path: Option<PathBuf>,
    known: &'static [(&'static str, &'static str)],
    // The values that aren't their key's default.
    values: BTreeMap<&'static str, String>,
    // The same, as the file held them when last read or written.
    on_disk: BTreeMap<&'static str, String>,
}

impl KeyFile {
    /// The file at `path` (`None`: memory only) with the keys of `known`. A missing or unreadable file gives the
    /// defaults; unknown keys and values that don't pass their check are dropped.
    #[must_use]
    pub fn load(path: Option<PathBuf>, known: &'static [(&'static str, &'static str)]) -> Self {
        let mut file = Self { path, known, values: BTreeMap::new(), on_disk: BTreeMap::new() };
        let text = file.path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        file.values = file.parse(&text);
        file.on_disk = file.values.clone();
        file
    }

    fn parse(&self, text: &str) -> BTreeMap<&'static str, String> {
        let mut values = BTreeMap::new();
        for line in text.lines() {
            let Some((key, raw)) = line.split_once('=') else { continue };
            let Some(key) = self.key(key.trim()) else { continue };
            if let Some(value) = check(key, &unescape(raw)).filter(|v| v != self.default(key)) {
                values.insert(key, value);
            }
        }
        values
    }

    /// Reads what another process (a web app's window) wrote to the file since it was last read or written here,
    /// so that [`KeyFile::get`] gives it. Writes nothing; changes made here that aren't written yet are kept.
    pub fn refresh(&mut self) {
        self.take_in_others();
    }

    /// Takes in what another process wrote to the file since it was last read or written here, keeping the changes
    /// made here that aren't written yet.
    fn take_in_others(&mut self) {
        let Some(text) = self.path.as_deref().and_then(shared_file::read_now) else { return };
        let theirs = self.parse(&text);
        self.values = shared_file::merge_map(&self.on_disk, &self.values, theirs.clone());
        self.on_disk = theirs;
    }

    /// The value of `key`, or its default; "" for a key this file doesn't keep.
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        let Some(key) = self.key(key) else { return "" };
        self.values.get(key).map_or_else(|| self.default(key), String::as_str)
    }

    /// Sets `key` to `value` after checking it, and writes the file. Returns whether the value was taken. What
    /// another process wrote to the other keys meanwhile is kept, and read here from now on.
    ///
    /// # Errors
    ///
    /// The file can't be written (the value is still kept in memory, and written with the next change).
    pub fn set(&mut self, key: &str, value: &str) -> io::Result<bool> {
        self.set_all(&[(key, value)])
    }

    /// Sets each `(key, value)` as [`KeyFile::set`] does, reading the file once and writing it once: the other
    /// process sees all the new values or none. Returns whether every value was taken; the ones that pass their
    /// check are set even when another doesn't.
    ///
    /// # Errors
    ///
    /// As [`KeyFile::set`].
    pub fn set_all(&mut self, pairs: &[(&str, &str)]) -> io::Result<bool> {
        let mut checked = Vec::with_capacity(pairs.len());
        for (key, value) in pairs {
            if let Some(key) = self.key(key)
                && let Some(value) = check(key, value)
            {
                checked.push((key, value));
            }
        }
        let all_taken = checked.len() == pairs.len();
        if checked.is_empty() {
            return Ok(all_taken);
        }
        self.take_in_others();
        let mut changed = false;
        for (key, value) in checked {
            if self.get(key) == value {
                continue;
            }
            changed = true;
            if value == self.default(key) {
                self.values.remove(key);
            } else {
                self.values.insert(key, value);
            }
        }
        if changed {
            self.save()?;
        }
        Ok(all_taken)
    }

    fn key(&self, key: &str) -> Option<&'static str> {
        self.known.iter().find(|(k, _)| *k == key).map(|(k, _)| *k)
    }

    fn default(&self, key: &str) -> &'static str {
        self.known.iter().find(|(k, _)| *k == key).map_or("", |(_, d)| *d)
    }

    fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut text = String::from(
            "# Written by Sofa. Unknown keys and unexpected values are dropped when it reads this file.\n",
        );
        for (key, value) in &self.values {
            text.push_str(key);
            text.push('=');
            text.push_str(&escape(value));
            text.push('\n');
        }
        write_replacing(path, text.as_bytes())?;
        self.on_disk.clone_from(&self.values);
        Ok(())
    }
}

/// Makes the folder `dir` (and the folders above it that are missing) readable by the user alone, as Sofa's own
/// folders are: they hold what the user browsed.
///
/// # Errors
///
/// A folder can't be made.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// Writes `bytes` to `path` through a file beside it and a rename, making the folder first (see
/// [`create_private_dir`]).
///
/// # Errors
///
/// The folder or the file can't be written.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        create_private_dir(dir)?;
    }
    replace_through_rename(path, bytes, 0o600)
}

/// Like [`write_replacing`], for a file other programs read (a launcher the menus list): the folder is made
/// like any other (`mkdir -p`) and the file is 0644.
///
/// # Errors
///
/// The folder or the file can't be written.
pub fn write_replacing_shared(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    replace_through_rename(path, bytes, 0o644)
}

/// Writes `bytes` to a file beside `path` made with `mode`, then renames it over `path`.
fn replace_through_rename(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        // On the disk before the rename: a power cut then leaves the old file or the new one, never an empty one.
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    // The rename itself is a change to the folder; it is made durable too.
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => std::fs::File::open(dir)?.sync_all(),
        _ => Ok(()),
    }
}

/// `value` as `key` keeps it, or `None` when it doesn't fit.
fn check(key: &str, value: &str) -> Option<String> {
    let v = value.trim();
    match key {
        "search_engine" => (v.is_empty() || address::engine(v).is_some()).then(|| v.to_owned()),
        "adblock"
        | "dns_strict"
        | "cookies"
        | "block_3p_cookies"
        | "send_gpc"
        | "javascript"
        | "autoplay"
        | "most_visited"
        | "dark_pages"
        | "back_goes_back"
        | "clear_on_exit"
        | "auto_update_lists"
        | "stronger_asked"
        | "list_updates_asked"
        | "force_external_player" => matches!(v, "true" | "false").then(|| v.to_owned()),
        // A service this Sofa doesn't know, or a kind of address it can't use, is not kept.
        "dns_main" | "dns_fallback" => (dns::Choice::from_stored(v).stored() == v).then(|| v.to_owned()),
        "cursor_speed" => pointer_sites::is_speed(v).then(|| v.to_owned()),
        "history_days" => v.parse::<i32>().ok().filter(|d| history_days::CHOICES.contains(d)).map(|d| d.to_string()),
        "video_player" => (v.is_empty() || v == players::ASK || players::KNOWN.contains(&v)).then(|| v.to_owned()),
        "open_at_start" => Some(Choice::from_id(v).id().to_owned()),
        // Kept as Sofa itself would write them: ids it doesn't know and repeats are gone.
        "menu_buttons" => (v.len() <= 1024).then(|| Arrangement::decode(MENU, v).encode()),
        "home_layout" => (v.len() <= 1024).then(|| HomeLayout::decode(v, true).encode()),
        // A picture is taken on trust here: whether its file is there is looked at when the page is drawn.
        "home_background" => Some(background::Choice::decode(v, true).encode()),
        "home_dim" => Some(background::dim(v).0.to_owned()),
        "text_zoom" => page_look::text_size(v).map(|size| size.to_string()),
        "start_page" | "last_page" => {
            if v.is_empty() {
                Some(String::new())
            } else {
                start::web_address(v)
            }
        }
        // The tab list is checked again when it is read (crate::tabs::decode); here it only has to be text.
        "tabs" => (value.len() <= 64 * 1024).then(|| value.to_owned()),
        "engine_warned_version" => {
            (v.len() <= 32 && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')).then(|| v.to_owned())
        }
        "engine_warned_at" | "last_fail" => v.parse::<u64>().ok().map(|n| n.to_string()),
        // The parental PIN's file (crate::pin): a salt and a hash as hex, and the wrong tries in a row.
        "salt" | "hash" => (v.len() <= 128 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| v.to_ascii_lowercase()),
        "fails" | "profile" => v.parse::<u32>().ok().map(|n| n.to_string()),
        _ => None,
    }
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sofa-settings-test-{}-{name}", std::process::id())).join("settings.conf")
    }

    #[test]
    fn a_shared_file_is_replaced_whole_and_readable_with_no_leftover() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let path = temp("shared").with_file_name("app.desktop");
        write_replacing_shared(&path, b"first, a longer text")?;
        write_replacing_shared(&path, b"second")?;
        assert_eq!(std::fs::read(&path)?, b"second");
        // 0644 less what the umask takes away from others; never private.
        assert_eq!(std::fs::metadata(&path)?.permissions().mode() & 0o700, 0o600);
        assert_ne!(std::fs::metadata(&path)?.permissions().mode() & 0o044, 0);
        let names: Vec<_> = std::fs::read_dir(path.parent().expect("a folder"))?
            .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<_>>()?;
        assert_eq!(names, ["app.desktop"]);
        std::fs::remove_dir_all(path.parent().expect("a folder"))?;
        Ok(())
    }

    #[test]
    fn a_file_is_replaced_whole_and_private_with_no_leftover() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let path = temp("replace");
        write_replacing(&path, b"first, a longer text")?;
        write_replacing(&path, b"second")?;
        assert_eq!(std::fs::read(&path)?, b"second");
        assert_eq!(std::fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        let names: Vec<_> = std::fs::read_dir(path.parent().expect("a folder"))?
            .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<_>>()?;
        assert_eq!(names, ["settings.conf"]);
        std::fs::remove_dir_all(path.parent().expect("a folder"))?;
        Ok(())
    }

    #[test]
    fn defaults_come_back_for_unset_keys() {
        let s = KeyFile::load(None, SETTINGS);
        assert_eq!(s.get("open_at_start"), "home");
        assert_eq!(s.get("search_engine"), "");
        assert_eq!(s.get("nonsense"), "");
    }

    #[test]
    fn values_are_checked_before_they_are_kept() -> io::Result<()> {
        let mut s = KeyFile::load(None, SETTINGS);
        assert!(s.set("search_engine", "duckduckgo")?);
        assert!(!s.set("search_engine", "evil")?);
        assert_eq!(s.get("search_engine"), "duckduckgo");
        assert!(s.set("start_page", "example.com/tv")?);
        assert_eq!(s.get("start_page"), "https://example.com/tv");
        assert!(!s.set("start_page", "javascript:alert(1)")?);
        assert!(!s.set("tabs", "x")?);
        assert_eq!(s.get("adblock"), "true");
        assert!(s.set("adblock", "false")?);
        assert!(!s.set("adblock", "maybe")?);
        assert_eq!(s.get("adblock"), "false");
        assert!(s.set("dns_main", "quad9")?);
        assert!(s.set("dns_fallback", "https://dns.example/dns-query")?);
        assert!(!s.set("dns_main", "tls://dns.example")?);
        assert!(!s.set("dns_fallback", "192.0.2.53")?);
        assert!(!s.set("dns_main", "no-such-service")?);
        assert_eq!((s.get("dns_main"), s.get("dns_fallback")), ("quad9", "https://dns.example/dns-query"));
        assert!(s.set("dns_main", "")?);
        assert_eq!(s.get("dns_strict"), "false");
        assert!(s.set("dns_strict", "true")?);
        assert!(!s.set("dns_strict", "yes")?);
        for (key, default) in [
            ("cookies", "true"),
            ("block_3p_cookies", "true"),
            ("send_gpc", "false"),
            ("javascript", "true"),
            ("autoplay", "true"),
        ] {
            assert_eq!(s.get(key), default, "{key}");
            assert!(!s.set(key, "1")?, "{key}");
            assert!(s.set(key, "false")?, "{key}");
            assert_eq!(s.get(key), "false", "{key}");
        }
        assert_eq!(history_days::from_stored(s.get("history_days")), history_days::DEFAULT);
        assert_eq!(s.get("history_days"), history_days::DEFAULT.to_string());
        assert!(s.set("video_player", "mpv")?);
        assert!(s.set("video_player", "ask")?);
        assert!(!s.set("video_player", "evil")?);
        assert_eq!(s.get("force_external_player"), "false");
        assert!(s.set("force_external_player", "true")?);
        assert!(s.set("history_days", "-1")?);
        assert!(!s.set("history_days", "12")?);
        assert_eq!(s.get("history_days"), "-1");
        let mut session = KeyFile::load(None, SESSION);
        assert!(session.set("engine_warned_version", "132.0.6834.210")?);
        assert!(!session.set("engine_warned_version", "132.0; rm")?);
        assert!(session.set("engine_warned_at", "1795000000")?);
        assert!(!session.set("engine_warned_at", "-5")?);
        assert_eq!(session.get("engine_warned_at"), "1795000000");
        assert_eq!(session.get("profile"), "0");
        assert!(session.set("profile", "3")?);
        assert!(!session.set("profile", "-1")?);
        assert!(!session.set("profile", "3/..")?);
        assert_eq!(session.get("profile"), "3");
        assert_eq!(s.get("clear_on_exit"), "false");
        assert!(s.set("clear_on_exit", "true")?);
        assert!(!s.set("clear_on_exit", "on")?);
        Ok(())
    }

    #[test]
    fn orders_are_kept_as_sofa_writes_them() -> io::Result<()> {
        let mut s = KeyFile::load(None, SETTINGS);
        assert_eq!(s.get("menu_buttons"), "");
        assert!(s.set("menu_buttons", "settings, nonsense ,home,-back,back")?);
        let stored = s.get("menu_buttons").to_owned();
        assert!(stored.starts_with("settings,home,watch,play_in,-back,forward"), "{stored}");
        // The default written out is stored as nothing, so a later default reaches it.
        assert!(s.set("menu_buttons", "home,watch")?);
        assert_eq!(s.get("menu_buttons"), "");
        assert!(!s.set("menu_buttons", &"x,".repeat(600))?);
        assert!(s.set("home_layout", "bookmarks,-most_visited,quick_access;-settings,exit,nonsense;7")?);
        assert_eq!(s.get("home_layout"), "bookmarks,most_visited,quick_access,apps;;4");
        assert!(s.set("most_visited", "false")?);
        assert!(!s.set("most_visited", "no")?);
        assert_eq!(s.get("most_visited"), "false");
        assert_eq!(s.get("home_dim"), "medium");
        assert!(s.set("home_background", " gradient:aurora ")?);
        assert_eq!(s.get("home_background"), "gradient:aurora");
        // Something Sofa doesn't know is kept as the theme's own background.
        assert!(s.set("home_background", "color:sky")?);
        assert_eq!(s.get("home_background"), "");
        assert!(s.set("home_background", "image")?);
        assert_eq!(s.get("home_background"), "image");
        assert!(s.set("home_dim", "loud")?);
        assert_eq!(s.get("home_dim"), "medium");
        assert!(s.set("home_dim", "off")?);
        assert_eq!(s.get("home_dim"), "off");
        Ok(())
    }

    #[test]
    fn the_page_look_takes_only_what_settings_offers() -> io::Result<()> {
        let mut s = KeyFile::load(None, SETTINGS);
        assert_eq!(s.get("text_zoom"), "100");
        assert!(s.set("text_zoom", " 130 ")?);
        assert_eq!(s.get("text_zoom"), "130");
        assert!(!s.set("text_zoom", "131")?);
        assert!(!s.set("text_zoom", "large")?);
        assert_eq!(s.get("text_zoom"), "130");
        assert_eq!(s.get("dark_pages"), "false");
        assert!(s.set("dark_pages", "true")?);
        assert!(!s.set("dark_pages", "1")?);
        assert_eq!(s.get("dark_pages"), "true");
        assert_eq!(s.get("back_goes_back"), "false");
        assert!(s.set("back_goes_back", "true")?);
        assert!(!s.set("back_goes_back", "yes")?);
        assert_eq!(s.get("back_goes_back"), "true");
        Ok(())
    }

    #[test]
    fn a_file_round_trips_and_drops_what_it_doesnt_know() -> io::Result<()> {
        let path = temp("round");
        let mut s = KeyFile::load(Some(path.clone()), SESSION);
        s.set("tabs", "0\nhttps://a.example/\nhttps://b.example/\\x")?;
        s.set("last_page", "https://a.example/")?;
        let mut text = std::fs::read_to_string(&path)?;
        text.push_str("unknown=1\nlast_page_without_equals\n");
        std::fs::write(&path, text)?;
        let back = KeyFile::load(Some(path.clone()), SESSION);
        assert_eq!(back.get("tabs"), "0\nhttps://a.example/\nhttps://b.example/\\x");
        assert_eq!(back.get("last_page"), "https://a.example/");
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
        Ok(())
    }

    #[test]
    fn folders_are_made_for_the_user_alone() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let path = temp("private");
        let mut s = KeyFile::load(Some(path.clone()), SETTINGS);
        s.set("open_at_start", "last")?;
        let dir = path.parent().unwrap_or(&path);
        assert_eq!(std::fs::metadata(dir)?.permissions().mode() & 0o777, 0o700);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn setting_the_default_removes_the_line() -> io::Result<()> {
        let path = temp("default");
        let mut s = KeyFile::load(Some(path.clone()), SETTINGS);
        s.set("open_at_start", "last")?;
        assert!(std::fs::read_to_string(&path)?.contains("open_at_start=last"));
        s.set("open_at_start", "home")?;
        assert!(!std::fs::read_to_string(&path)?.contains("open_at_start"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
        Ok(())
    }

    #[test]
    fn two_processes_writing_one_file_keep_each_others_changes() -> io::Result<()> {
        let path = temp("two");
        let mut browser = KeyFile::load(Some(path.clone()), SETTINGS);
        let mut app = KeyFile::load(Some(path.clone()), SETTINGS);
        browser.set("open_at_start", "last")?;
        app.set("video_player", "ask")?;
        browser.set("adblock", "true")?;
        let back = KeyFile::load(Some(path.clone()), SETTINGS);
        assert_eq!((back.get("open_at_start"), back.get("video_player"), back.get("adblock")), ("last", "ask", "true"));
        // What the other process wrote is read here once this one writes.
        assert_eq!(browser.get("video_player"), "ask");
        // Set back to the value this process last saw, after the other one changed it: still written.
        app.set("open_at_start", "home")?;
        assert_eq!(KeyFile::load(Some(path.clone()), SETTINGS).get("open_at_start"), "home");
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
        Ok(())
    }

    #[test]
    fn a_refresh_reads_the_other_processs_changes_and_writes_nothing() -> io::Result<()> {
        let path = temp("refresh");
        let mut browser = KeyFile::load(Some(path.clone()), SETTINGS);
        let mut app = KeyFile::load(Some(path.clone()), SETTINGS);
        browser.set("adblock", "false")?;
        app.refresh();
        assert_eq!(app.get("adblock"), "false");
        app.set("video_player", "ask")?;
        assert_eq!(browser.get("video_player"), "");
        browser.refresh();
        assert_eq!((browser.get("video_player"), browser.get("adblock")), ("ask", "false"));
        // Nothing is written: a file removed meanwhile stays removed.
        std::fs::remove_file(&path)?;
        browser.refresh();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
        Ok(())
    }

    #[test]
    fn several_keys_are_set_together_and_keep_the_other_processs_changes() -> io::Result<()> {
        let path = temp("all");
        let mut browser = KeyFile::load(Some(path.clone()), SETTINGS);
        let mut app = KeyFile::load(Some(path.clone()), SETTINGS);
        browser.set("adblock", "false")?;
        app.set("video_player", "ask")?;
        assert!(browser.set_all(&[("open_at_start", "last"), ("cursor_speed", "3"), ("adblock", "true")])?);
        let back = KeyFile::load(Some(path.clone()), SETTINGS);
        assert_eq!(
            ["open_at_start", "cursor_speed", "adblock", "video_player"].map(|k| back.get(k)),
            ["last", "3", "true", "ask"]
        );
        // A value that doesn't pass its check, or an unknown key, is left out; the others are still set.
        assert!(!browser.set_all(&[("cursor_speed", "9"), ("no_such_key", "1"), ("adblock", "false")])?);
        let back = KeyFile::load(Some(path.clone()), SETTINGS);
        assert_eq!((back.get("cursor_speed"), back.get("adblock")), ("3", "false"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
        Ok(())
    }
}
