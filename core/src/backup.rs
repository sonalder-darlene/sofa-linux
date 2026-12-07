//! The settings backup: a file that carries Sofa's settings to another computer or through a reinstall, in the
//! format Sofa on Android reads and writes, so a backup moves between the two.
//!
//! The file is JSON: `{"format": "sofa-settings", "version": 1, …}` with the contents, or, protected with a password,
//! the same two fields, `"encryption"` (the key derivation, its iterations and salt, the cipher and its IV) and
//! `"data"`: the contents encrypted, in Base64. The encryption itself (PBKDF2-HMAC-SHA512 and AES-256-GCM) is done by
//! the system's crypto library outside this crate; this module reads and writes the file and checks every part of
//! it.
//!
//! What a file carries: the settings [`CARRIED`] lists (a value as Settings itself could have set it; `null` means
//! "the default"), the sites where the pointer is off (`keys_to_page`, a setting on Android), the filter lists and
//! Site filters categories that are on, the sites with ad blocking off, the sites let through Site filters, Quick
//! access, bookmarks with their folders, and the web apps with their icons (a part Sofa on Android leaves aside).
//!
//! Never in a file: the parental PIN, browsing data (history, cookies, site storage, open tabs, the page left off,
//! where videos stopped), sites allowed in private browsing, the start page picture, web apps' own data, and what
//! Sofa only remembers for itself (questions already asked, notices shown).
//!
//! Restoring replaces the settings with the file's and adds its lists, sites, tiles, bookmarks and apps to what is
//! there; it never removes any (the sites where the pointer is off are a setting, so they are replaced). A setting
//! this Sofa can't use, or a value it would not take, is left out and counted.

use std::collections::HashSet;
use std::fmt;

use serde_json::{Map, Value, json};

use crate::bookmark_file::{Entry, FolderEntry, MAX_ENTRIES, MAX_FOLDERS};
use crate::filter_lists::{self, FilterList};
use crate::folders;
use crate::settings::{KeyFile, SETTINGS};
use crate::site_filters::{GAMBLING, GAMBLING_URLS};
use crate::sites;
use crate::webapps::{self, AppId, MAX_APPS};

/// What the file says it is.
pub const FORMAT: &str = "sofa-settings";
/// The format's version; a file with a higher one is refused.
pub const VERSION: i64 = 1;
/// Larger files are refused before they are read; one with 20,000 bookmarks is about 3 MB.
pub const MAX_BYTES: u64 = 8 << 20;
/// At most this many sites in each list of sites a file carries.
pub const MAX_SITES: usize = 5_000;
/// At most this many filter lists.
pub const MAX_LISTS: usize = 100;
/// At most this many Quick access tiles.
pub const MAX_TILES: usize = 200;
const MAX_URL: usize = 4_000;
const MAX_TITLE: usize = 500;
const MAX_TEXT: usize = 2_000;
/// Web app icons together take at most this much of a file; an app past it travels without its icon.
const MAX_ICONS_BYTES: usize = 2 << 20;

/// The key derivation a protected file names.
pub const KDF: &str = "PBKDF2-HMAC-SHA512";
/// The cipher a protected file names.
pub const CIPHER: &str = "AES-256-GCM";
/// PBKDF2 rounds for a new file: OWASP's figure for HMAC-SHA512 (2023). Kept in each file, so a later Sofa can ask
/// for more.
pub const ITERATIONS: u32 = 210_000;
/// The rounds a file may ask for: fewer is weaker than Sofa ever wrote, more would keep the computer busy for minutes.
pub const ITERATION_RANGE: std::ops::RangeInclusive<u32> = 100_000..=10_000_000;
/// The shortest password a new file takes, in UTF-16 code units (as Sofa on Android counts).
pub const MIN_PASSWORD: usize = 8;
/// The longest password, in UTF-16 code units.
pub const MAX_PASSWORD: usize = 1024;
/// A new file's salt, in bytes.
pub const SALT_BYTES: usize = 16;
const MAX_SALT_BYTES: usize = 64;
/// The GCM IV, in bytes.
pub const IV_BYTES: usize = 12;
/// The GCM tag at the end of the encrypted data, in bytes.
pub const TAG_BYTES: usize = 16;

/// The JSON type a setting has in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `true` or `false`.
    Bool,
    /// A whole number.
    Number,
    /// One line of text.
    Text,
}

/// The settings a file carries, by their key (the same on both apps), with the type a file gives them. Those Sofa on
/// Android has and this Sofa doesn't are left out when a file sets them; the questions Sofa asked once
/// (`stronger_asked`, `list_updates_asked`) are never carried.
pub const CARRIED: &[(&str, Kind)] = &[
    ("menu_buttons", Kind::Text),
    ("open_at_start", Kind::Text),
    ("start_page", Kind::Text),
    ("home_layout", Kind::Text),
    ("home_background", Kind::Text),
    ("home_dim", Kind::Text),
    ("dark_pages", Kind::Bool),
    ("most_visited", Kind::Bool),
    ("text_zoom", Kind::Number),
    ("search_engine", Kind::Text),
    ("cursor_speed", Kind::Number),
    ("back_goes_back", Kind::Bool),
    ("javascript", Kind::Bool),
    ("autoplay", Kind::Bool),
    ("video_player", Kind::Text),
    ("force_external_player", Kind::Bool),
    ("adblock", Kind::Bool),
    ("auto_update_lists", Kind::Bool),
    ("dns_main", Kind::Text),
    ("dns_fallback", Kind::Text),
    ("dns_strict", Kind::Bool),
    ("cookies", Kind::Bool),
    ("block_3p_cookies", Kind::Bool),
    ("send_gpc", Kind::Bool),
    ("history_days", Kind::Number),
    ("clear_on_exit", Kind::Bool),
];

/// The setting that lists the sites where the pointer is off (a list of host names).
pub const KEYS_TO_PAGE: &str = "keys_to_page";

/// What [`CARRIED`] keeps of the start page background: a picture never travels.
const PICTURE: &str = "image";

/// Why a file can't be restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupError {
    /// Larger than [`MAX_BYTES`].
    TooLarge,
    /// Not a settings file, or a damaged one.
    NotSettings,
    /// Saved by a newer Sofa, in a format this one doesn't know.
    Newer,
    /// The password is wrong, or the file was changed after it was saved (one check can't tell the two apart).
    WrongPassword,
    /// The file couldn't be read.
    Unreadable,
}

impl BackupError {
    /// The name the screens know this error by.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "large",
            Self::NotSettings => "notSettings",
            Self::Newer => "newer",
            Self::WrongPassword => "wrongPassword",
            Self::Unreadable => "unreadable",
        }
    }
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "the file is too large to be a settings file",
            Self::NotSettings => "not a settings file",
            Self::Newer => "saved by a newer version",
            Self::WrongPassword => "wrong password, or the file was changed",
            Self::Unreadable => "the file could not be read",
        })
    }
}

impl std::error::Error for BackupError {}

/// The parts of a protected file: rounds, salt and IV for the key and the cipher, and the encrypted data with its
/// tag at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    /// PBKDF2 rounds.
    pub iterations: u32,
    /// The salt.
    pub salt: Vec<u8>,
    /// The GCM IV.
    pub iv: Vec<u8>,
    /// The ciphertext and the 16-byte tag.
    pub data: Vec<u8>,
}

impl Sealed {
    /// Whether these are parts Sofa could have written: rounds in [`ITERATION_RANGE`], a salt of 16 to 64 bytes, a
    /// 12-byte IV and at least a tag of data. Checked before any work is done with them, so a crafted file can't keep
    /// the computer busy.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        ITERATION_RANGE.contains(&self.iterations)
            && (SALT_BYTES..=MAX_SALT_BYTES).contains(&self.salt.len())
            && self.iv.len() == IV_BYTES
            && self.data.len() >= TAG_BYTES
    }

    /// The protected file: the header, the encryption's parameters and the data.
    #[must_use]
    pub fn to_file(&self) -> Vec<u8> {
        let mut o = header();
        o.insert(
            "encryption".to_owned(),
            json!({
                "kdf": KDF,
                "iterations": self.iterations,
                "salt": base64_encode(&self.salt),
                "cipher": CIPHER,
                "iv": base64_encode(&self.iv),
            }),
        );
        o.insert("data".to_owned(), json!(base64_encode(&self.data)));
        Value::Object(o).to_string().into_bytes()
    }
}

/// Whether `password` may protect a new file: [`MIN_PASSWORD`] to [`MAX_PASSWORD`] UTF-16 code units.
#[must_use]
pub fn password_fits(password: &str) -> bool {
    (MIN_PASSWORD..=MAX_PASSWORD).contains(&password.encode_utf16().count())
}

/// Whether `password` is worth trying on a protected file (opening never asks for the minimum: a file may come from
/// elsewhere).
#[must_use]
pub fn password_worth_trying(password: &str) -> bool {
    !password.is_empty() && password.encode_utf16().count() <= MAX_PASSWORD
}

/// A filter list as a file has it; `id` is one every copy of Sofa has, or `None` for a list the user added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListChoice {
    /// The list's id, for the lists every copy has.
    pub id: Option<String>,
    /// Where it is downloaded from.
    pub url: String,
    /// Whether it is on.
    pub on: bool,
    /// Whether it is a Site filters list.
    pub site: bool,
}

/// A Quick access tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Its title.
    pub title: String,
    /// Its address.
    pub url: String,
}

/// A web app as a file carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Its id.
    pub id: AppId,
    /// Its name.
    pub name: String,
    /// The address it opens at.
    pub url: String,
    /// When it was added (milliseconds since 1970).
    pub added: u64,
    /// Its icon: the file type ([`webapps::icon_extension`]) and the bytes.
    pub icon: Option<(String, Vec<u8>)>,
}

/// What a settings file holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Backup {
    /// The version of Sofa that saved it, as the file says ("" when it doesn't).
    pub app: String,
    /// When it was saved (milliseconds since 1970; 0 when the file doesn't say).
    pub saved: i64,
    /// Each setting and its value as Settings keeps it; `None` is the default.
    pub settings: Vec<(&'static str, Option<String>)>,
    /// The sites where the pointer is off; `None` when the file doesn't say.
    pub keys_to_page: Option<Vec<String>>,
    /// How many settings were left out when the file was read.
    pub left_out: usize,
    /// The filter lists.
    pub lists: Vec<ListChoice>,
    /// The sites with ad blocking off.
    pub ad_blocking_off: Vec<String>,
    /// The sites let through Site filters.
    pub allowed_sites: Vec<String>,
    /// Quick access.
    pub tiles: Vec<Tile>,
    /// The bookmarks, each with its folder.
    pub bookmarks: Vec<Entry>,
    /// Every bookmark folder, empty ones too.
    pub folders: Vec<FolderEntry>,
    /// The web apps.
    pub apps: Vec<AppEntry>,
}

/// A file read: either protected (its parts, to open with the password) or open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// Protected with a password.
    Locked(Sealed),
    /// Its contents, checked.
    Open(Box<Backup>),
}

fn header() -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("format".to_owned(), json!(FORMAT));
    o.insert("version".to_owned(), json!(VERSION));
    o
}

fn kind_of(key: &str) -> Option<Kind> {
    CARRIED.iter().find(|(k, _)| *k == key).map(|(_, kind)| *kind)
}

/// The settings of `file` as a backup carries them: each of [`CARRIED`], `None` where it is at its default. History
/// is always written as the period in use, and a start page picture is left out (a restore then keeps the background
/// the other computer has).
#[must_use]
pub fn settings_of(file: &KeyFile) -> Vec<(&'static str, Option<String>)> {
    let defaults = KeyFile::load(None, SETTINGS);
    CARRIED
        .iter()
        .filter(|(key, _)| !(*key == "home_background" && file.get(key) == PICTURE))
        .map(|(key, _)| {
            let value = file.get(key);
            let is_default = value == defaults.get(key) && *key != "history_days";
            (*key, (!is_default).then(|| value.to_owned()))
        })
        .collect()
}

impl Backup {
    /// The file's contents, unprotected: the JSON Sofa on Android writes, with `app` as the version that saved it
    /// and `saved` the moment (milliseconds since 1970).
    #[must_use]
    pub fn to_file(&self) -> Vec<u8> {
        let mut o = header();
        o.insert("app".to_owned(), json!(self.app));
        o.insert("saved".to_owned(), json!(self.saved));
        let mut settings = Map::new();
        for (key, value) in &self.settings {
            let typed = match (value, kind_of(key)) {
                (None, _) | (_, None) => Value::Null,
                (Some(v), Some(Kind::Bool)) => json!(v == "true"),
                (Some(v), Some(Kind::Number)) => v.parse::<i64>().map_or(Value::Null, |n| json!(n)),
                (Some(v), Some(Kind::Text)) => json!(v),
            };
            settings.insert((*key).to_owned(), typed);
        }
        if let Some(sites) = &self.keys_to_page {
            let mut sorted = sites.clone();
            sorted.sort();
            settings.insert(KEYS_TO_PAGE.to_owned(), json!(sorted));
        }
        o.insert("settings".to_owned(), Value::Object(settings));
        let lists: Vec<Value> =
            self.lists.iter().map(|l| json!({ "id": l.id, "url": l.url, "on": l.on, "site": l.site })).collect();
        o.insert("filter_lists".to_owned(), Value::Array(lists));
        o.insert("ad_blocking_off".to_owned(), json!(self.ad_blocking_off));
        o.insert("allowed_sites".to_owned(), json!(self.allowed_sites));
        let tiles: Vec<Value> = self.tiles.iter().map(|t| json!({ "title": t.title, "url": t.url })).collect();
        o.insert("quick_access".to_owned(), Value::Array(tiles));
        let bookmarks: Vec<Value> = self
            .bookmarks
            .iter()
            .map(|e| {
                let mut b = Map::new();
                b.insert("title".to_owned(), json!(e.title));
                b.insert("url".to_owned(), json!(e.url));
                if let Some(added) = e.added {
                    b.insert("added".to_owned(), json!(added));
                }
                if !e.folder.is_empty() {
                    b.insert("folder".to_owned(), json!(e.folder));
                }
                Value::Object(b)
            })
            .collect();
        o.insert("bookmarks".to_owned(), Value::Array(bookmarks));
        let folders: Vec<Value> = self
            .folders
            .iter()
            .map(|f| {
                let mut v = Map::new();
                v.insert("path".to_owned(), json!(f.path));
                if let Some(added) = f.added {
                    v.insert("added".to_owned(), json!(added));
                }
                Value::Object(v)
            })
            .collect();
        o.insert("folders".to_owned(), Value::Array(folders));
        let mut icon_budget = MAX_ICONS_BYTES;
        let apps: Vec<Value> = self
            .apps
            .iter()
            .map(|a| {
                let mut v = Map::new();
                v.insert("id".to_owned(), json!(a.id.as_str()));
                v.insert("name".to_owned(), json!(a.name));
                v.insert("url".to_owned(), json!(a.url));
                v.insert("added".to_owned(), json!(a.added));
                if let Some((kind, bytes)) = &a.icon
                    && bytes.len() <= icon_budget
                {
                    icon_budget -= bytes.len();
                    v.insert("icon_type".to_owned(), json!(kind));
                    v.insert("icon".to_owned(), json!(base64_encode(bytes)));
                }
                Value::Object(v)
            })
            .collect();
        o.insert("web_apps".to_owned(), Value::Array(apps));
        Value::Object(o).to_string().into_bytes()
    }
}

/// The filter lists as a backup carries them: every list with an address, by id for the lists every copy has.
#[must_use]
pub fn lists_of(lists: &[FilterList]) -> Vec<ListChoice> {
    let defaults: HashSet<String> = filter_lists::defaults().into_iter().map(|l| l.id).collect();
    lists
        .iter()
        .filter_map(|l| {
            let url = l.url.clone()?;
            Some(ListChoice { id: defaults.contains(&l.id).then(|| l.id.clone()), url, on: l.enabled, site: l.site })
        })
        .collect()
}

/// Reads a settings file (`bytes`, as found on disk), checking every part. `now` (milliseconds since 1970) caps the
/// dates it gives.
///
/// # Errors
///
/// [`BackupError::TooLarge`], [`BackupError::NotSettings`] for anything that isn't a settings file Sofa could have
/// written, [`BackupError::Newer`] for a later format.
pub fn read(bytes: &[u8], now: i64) -> Result<Opened, BackupError> {
    read_part(bytes, true, now)
}

/// Reads the contents of a protected file once opened.
///
/// # Errors
///
/// As [`read`]; protected contents inside protected contents count as [`BackupError::NotSettings`].
pub fn read_opened(plain: &[u8], now: i64) -> Result<Backup, BackupError> {
    match read_part(plain, false, now)? {
        Opened::Open(backup) => Ok(*backup),
        Opened::Locked(_) => Err(BackupError::NotSettings),
    }
}

/// A missing version is the first one. A number past [`VERSION`] (`2`, `2.0`) is [`BackupError::Newer`]; any
/// other value that isn't a whole number from 0 to [`VERSION`] (`"1"`, `-1`, `0.5`) is not a file Sofa wrote.
fn check_version(version: Option<&Value>) -> Result<(), BackupError> {
    let Some(v) = version else { return Ok(()) };
    match v.as_i64() {
        Some(n) if (0..=VERSION).contains(&n) => Ok(()),
        // VERSION is small: exact as a float.
        _ if v.as_f64().is_some_and(|n| n > VERSION as f64) => Err(BackupError::Newer),
        _ => Err(BackupError::NotSettings),
    }
}

fn read_part(bytes: &[u8], outer: bool, now: i64) -> Result<Opened, BackupError> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_BYTES {
        return Err(BackupError::TooLarge);
    }
    let o: Value = serde_json::from_slice(bytes).map_err(|_| BackupError::NotSettings)?;
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(BackupError::NotSettings);
    }
    check_version(o.get("version"))?;
    if let Some(e) = o.get("encryption").filter(|e| !e.is_null()) {
        let text = |key: &str| e.get(key).and_then(Value::as_str).unwrap_or_default();
        // Encrypted twice is not a file Sofa writes.
        if !outer || text("kdf") != KDF || text("cipher") != CIPHER {
            return Err(BackupError::NotSettings);
        }
        let sealed = Sealed {
            iterations: e.get("iterations").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
            salt: base64_decode(text("salt")).ok_or(BackupError::NotSettings)?,
            iv: base64_decode(text("iv")).ok_or(BackupError::NotSettings)?,
            data: base64_decode(o.get("data").and_then(Value::as_str).unwrap_or_default())
                .ok_or(BackupError::NotSettings)?,
        };
        if !sealed.is_usable() {
            return Err(BackupError::NotSettings);
        }
        return Ok(Opened::Locked(sealed));
    }
    Ok(Opened::Open(Box::new(contents(&o, now))))
}

fn contents(o: &Value, now: i64) -> Backup {
    let mut backup = Backup {
        app: o.get("app").and_then(Value::as_str).map(|s| s.chars().take(100).collect()).unwrap_or_default(),
        saved: o.get("saved").and_then(Value::as_i64).filter(|s| *s > 0).unwrap_or(0),
        ..Backup::default()
    };
    if let Some(settings) = o.get("settings").and_then(Value::as_object) {
        let mut check = KeyFile::load(None, SETTINGS);
        for (key, raw) in settings {
            if key == KEYS_TO_PAGE {
                match raw {
                    Value::Null => backup.keys_to_page = Some(Vec::new()),
                    _ => match names_rule(raw) {
                        Some(sites) => backup.keys_to_page = Some(sites),
                        None => backup.left_out += 1,
                    },
                }
                continue;
            }
            let Some(&(carried, kind)) = CARRIED.iter().find(|(k, _)| *k == key.as_str()) else {
                // A setting this Sofa doesn't have; one at its default ("null") or an empty list loses nothing.
                if !raw.is_null() && raw.as_array().is_none_or(|a| !a.is_empty()) {
                    backup.left_out += 1;
                }
                continue;
            };
            if raw.is_null() {
                backup.settings.push((carried, None));
                continue;
            }
            match setting_value(&mut check, carried, kind, raw) {
                Some(value) => backup.settings.push((carried, Some(value))),
                None => backup.left_out += 1,
            }
        }
    }
    backup.lists = clean_lists(
        array(o, "filter_lists")
            .filter_map(|l| {
                let url = l.get("url").and_then(Value::as_str).filter(|u| !u.is_empty())?;
                Some(ListChoice {
                    id: l.get("id").and_then(Value::as_str).map(str::to_owned),
                    url: url.to_owned(),
                    on: l.get("on").and_then(Value::as_bool).unwrap_or(false),
                    site: l.get("site").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect(),
    );
    backup.ad_blocking_off = clean_names(strings(array(o, "ad_blocking_off")));
    backup.allowed_sites = clean_names(strings(array(o, "allowed_sites")));
    backup.tiles = clean_entries(entries(array(o, "quick_access"), now), MAX_TILES)
        .into_iter()
        .map(|e| Tile { title: e.title, url: e.url })
        .collect();
    backup.bookmarks = clean_entries(entries(array(o, "bookmarks"), now), MAX_ENTRIES);
    backup.folders = clean_folders(
        array(o, "folders")
            .map(|f| FolderEntry {
                path: strings(f.get("path").and_then(Value::as_array).into_iter().flatten()),
                added: f.get("added").and_then(Value::as_i64).filter(|a| *a > 0).map(|a| a.min(now)),
            })
            .collect(),
    );
    backup.apps = clean_apps(array(o, "web_apps"));
    backup
}

/// The value Settings would keep for `raw` under `key`, or `None` when it is of the wrong type or Settings would not
/// take it. A start page picture is never taken: it never travels.
fn setting_value(check: &mut KeyFile, key: &'static str, kind: Kind, raw: &Value) -> Option<String> {
    let text = match (kind, raw) {
        (Kind::Bool, Value::Bool(b)) => b.to_string(),
        (Kind::Number, Value::Number(n)) => whole(n)?.to_string(),
        (Kind::Text, Value::String(s)) if s.chars().count() <= MAX_TEXT && !s.contains(['\n', '\r']) => s.clone(),
        _ => return None,
    };
    if key == "home_background" && text.trim() == PICTURE {
        return None;
    }
    // Settings' own check: the value as it would be kept, or nothing.
    check.set(key, &text).ok().filter(|taken| *taken)?;
    Some(check.get(key).to_owned())
}

/// A whole number, given as one or as a float with nothing after the point.
fn whole(n: &serde_json::Number) -> Option<i64> {
    n.as_i64().or_else(|| {
        let f = n.as_f64()?;
        (f.fract() == 0.0 && f.abs() <= f64::from(i32::MAX)).then_some(f as i64)
    })
}

/// A list of site names (each one host name, as a set of sites is kept), at most [`MAX_SITES`]; `None` when it isn't
/// one.
fn names_rule(raw: &Value) -> Option<Vec<String>> {
    let items = raw.as_array().filter(|a| a.len() <= MAX_SITES)?;
    let mut sites = Vec::with_capacity(items.len());
    for item in items {
        let name = item.as_str().filter(|s| is_name(s))?;
        sites.push(name.to_owned());
    }
    Some(sites)
}

fn array<'a>(o: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    o.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn strings<'a>(values: impl Iterator<Item = &'a Value>) -> Vec<String> {
    values.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn entries<'a>(values: impl Iterator<Item = &'a Value>, now: i64) -> Vec<Entry> {
    values
        .filter_map(|e| {
            let url = e.get("url").and_then(Value::as_str).filter(|u| !u.is_empty())?;
            Some(Entry {
                title: e.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
                url: url.to_owned(),
                added: e.get("added").and_then(Value::as_i64).filter(|a| *a > 0).map(|a| a.min(now)),
                folder: strings(e.get("folder").and_then(Value::as_array).into_iter().flatten()),
            })
        })
        .collect()
}

/// A site name as a file lists it: 1 to 300 characters, no spaces.
fn is_name(s: &str) -> bool {
    (1..=300).contains(&s.chars().count()) && !s.chars().any(char::is_whitespace)
}

/// Site names a file lists (sites with ad blocking off, sites let through Site filters): checked, first copy of
/// each, at most [`MAX_SITES`].
#[must_use]
pub fn clean_names(names: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    names.into_iter().filter(|n| is_name(n) && seen.insert(n.clone())).take(MAX_SITES).collect()
}

/// Whether `url` is a web address a tile or a bookmark may have.
fn is_web_address(url: &str) -> bool {
    url.len() <= MAX_URL && !url.chars().any(char::is_whitespace) && sites::is_web_url(url)
}

/// Tiles or bookmarks a file lists: web addresses only, first copy of each, at most `max`; titles on one line and
/// capped, folder paths cleaned as typed folder names are and no deeper than Sofa keeps.
#[must_use]
pub fn clean_entries(entries: Vec<Entry>, max: usize) -> Vec<Entry> {
    let mut seen = HashSet::new();
    entries
        .into_iter()
        .filter(|e| is_web_address(&e.url) && seen.insert(e.url.clone()))
        .take(max)
        .map(|e| Entry {
            title: e.title.replace(['\n', '\r'], " ").trim().chars().take(MAX_TITLE).collect(),
            folder: clean_path(&e.folder),
            ..e
        })
        .collect()
}

/// The bookmark folders a file lists by path, paths cleaned as [`clean_entries`] cleans them, first copy of each,
/// at most [`MAX_FOLDERS`].
#[must_use]
pub fn clean_folders(folders: Vec<FolderEntry>) -> Vec<FolderEntry> {
    let mut seen = HashSet::new();
    folders
        .into_iter()
        .map(|f| FolderEntry { path: clean_path(&f.path), ..f })
        .filter(|f| !f.path.is_empty() && seen.insert(f.path.clone()))
        .take(MAX_FOLDERS)
        .collect()
}

fn clean_path(path: &[String]) -> Vec<String> {
    path.iter().map(|n| folders::clean_name(n)).filter(|n| !n.is_empty()).take(folders::MAX_DEPTH).collect()
}

/// The lists in a file that Sofa takes: the ones every copy has, by id (a known list keeps its own address and kind;
/// the gambling list keeps the size the file chose), and the ones the user added, by an https address. An id this
/// Sofa doesn't know is left out, and so is a second entry for one list. At most [`MAX_LISTS`].
#[must_use]
pub fn clean_lists(lists: Vec<ListChoice>) -> Vec<ListChoice> {
    let defaults = filter_lists::defaults();
    let mut seen = HashSet::new();
    lists
        .into_iter()
        .filter_map(|l| {
            let Some(id) = &l.id else {
                let usable =
                    l.url.len() <= MAX_URL && !l.url.chars().any(char::is_whitespace) && l.url.starts_with("https://");
                return (usable && seen.insert(format!("{}{}", l.url, l.site))).then_some(l);
            };
            let known = defaults.iter().find(|d| &d.id == id)?;
            if !seen.insert(known.id.clone()) {
                return None;
            }
            if known.id == GAMBLING && GAMBLING_URLS.contains(&l.url.as_str()) {
                return Some(ListChoice { site: true, ..l });
            }
            Some(ListChoice { id: Some(known.id.clone()), url: known.url.clone()?, on: l.on, site: known.site })
        })
        .take(MAX_LISTS)
        .collect()
}

/// The web apps in a file that Sofa takes: a usable id and a web address, the first one of each id, at most
/// [`MAX_APPS`]; an icon only when its bytes are a picture of the type the file names.
fn clean_apps<'a>(values: impl Iterator<Item = &'a Value>) -> Vec<AppEntry> {
    let mut seen = HashSet::new();
    values
        .filter_map(|a| {
            let text = |key: &str| a.get(key).and_then(Value::as_str).unwrap_or_default();
            let id = AppId::parse(text("id"))?;
            let url = text("url");
            if !is_web_address(url) || !seen.insert(id.clone()) {
                return None;
            }
            let icon = base64_decode(text("icon"))
                .filter(|bytes| u64::try_from(bytes.len()).is_ok_and(|n| n <= webapps::MAX_ICON_BYTES))
                .and_then(|bytes| {
                    let kind = webapps::icon_extension(&bytes)?;
                    (kind == text("icon_type")).then(|| (kind.to_owned(), bytes))
                });
            Some(AppEntry {
                name: webapps::clean_name(text("name")).unwrap_or_else(|| id.as_str().to_owned()),
                url: url.to_owned(),
                added: a.get("added").and_then(Value::as_u64).unwrap_or(0),
                icon,
                id,
            })
        })
        .take(MAX_APPS)
        .collect()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard Base64 with padding, on one line.
#[must_use]
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(BASE64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard Base64, with or without padding; line breaks and spaces are skipped. `None` for anything else.
#[must_use]
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0;
    let mut padding = 0;
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        let v = BASE64.iter().position(|&b| b == c)?;
        acc = (acc << 6) | u32::try_from(v).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    // Six bits left over can't be a byte; padding past two signs is no Base64.
    (bits < 6 && padding <= 2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn parse(text: &str) -> Backup {
        match read(text.as_bytes(), NOW) {
            Ok(Opened::Open(b)) => *b,
            other => panic!("not an open file: {other:?}"),
        }
    }

    fn value<'a>(b: &'a Backup, key: &str) -> Option<&'a Option<String>> {
        b.settings.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    #[test]
    fn base64_matches_the_standard() {
        // RFC 4648 §10.
        for (plain, coded) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE=")]
        {
            assert_eq!(base64_encode(plain.as_bytes()), coded);
            assert_eq!(base64_decode(coded).as_deref(), Some(plain.as_bytes()));
        }
        assert_eq!(base64_decode("Zm9v\nYmFy").as_deref(), Some(&b"foobar"[..]));
        assert_eq!(base64_decode("Zm9vYg").as_deref(), Some(&b"foob"[..]));
        for bad in ["Zm9v!", "Z", "Zg==Zg==", "Zg==="] {
            assert_eq!(base64_decode(bad), None, "{bad}");
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(base64_decode(&base64_encode(&all)), Some(all));
    }

    #[test]
    fn takes_values_settings_could_have_set() {
        let b = parse(
            r#"{"format":"sofa-settings","version":1,"app":"1.3.1","saved":1700000000000,"settings":{
                "text_zoom":130,"cursor_speed":3,"history_days":30.0,"adblock":false,"search_engine":"brave",
                "dns_main":"https://dns.example/dns-query","dns_fallback":"","home_background":"gradient:aurora",
                "keys_to_page":["tv.example","app.example"],"open_at_start":"last","theme":null,"menu_buttons":null}}"#,
        );
        assert_eq!(b.left_out, 0);
        assert_eq!((b.app.as_str(), b.saved), ("1.3.1", 1_700_000_000_000));
        assert_eq!(value(&b, "text_zoom"), Some(&Some("130".to_owned())));
        assert_eq!(value(&b, "cursor_speed"), Some(&Some("3".to_owned())));
        assert_eq!(value(&b, "history_days"), Some(&Some("30".to_owned())));
        assert_eq!(value(&b, "adblock"), Some(&Some("false".to_owned())));
        assert_eq!(value(&b, "search_engine"), Some(&Some("brave".to_owned())));
        assert_eq!(value(&b, "home_background"), Some(&Some("gradient:aurora".to_owned())));
        assert_eq!(value(&b, "dns_fallback"), Some(&Some(String::new())));
        // null is the default; a setting this Sofa doesn't have, at its default, costs nothing.
        assert_eq!(value(&b, "menu_buttons"), Some(&None));
        assert_eq!(value(&b, "theme"), None);
        assert_eq!(b.keys_to_page, Some(vec!["tv.example".to_owned(), "app.example".to_owned()]));
    }

    #[test]
    fn leaves_out_what_settings_could_not_have_set() {
        let b = parse(
            r#"{"format":"sofa-settings","version":1,"settings":{
                "theme":"light","voice_search":true,"user_agent":"tv","text_zoom":1000,"cursor_speed":0,
                "history_days":12,"adblock":"yes","search_engine":"nowhere","dns_main":"udp://192.0.2.53",
                "start_page":"javascript:alert(1)","home_background":"image","video_player":"gone.app/.Player",
                "keys_to_page":["ok.example",3],"open_at_start":"home\nX: 1","text_zoom_typo":2,
                "last_page":"https://example.com/","tabs":"0\nhttps://example.com/","stronger_asked":true,
                "private_mode":true,"pin":"1234","hash":"00","salt":"00"}}"#,
        );
        assert!(b.settings.is_empty(), "{:?}", b.settings);
        assert_eq!(b.keys_to_page, None);
        assert_eq!(b.left_out, 22);
    }

    #[test]
    fn never_carries_browsing_data_the_pin_or_questions_asked() {
        for key in [
            "last_page",
            "tabs",
            "private_mode",
            "setup_done",
            "pin",
            "hash",
            "salt",
            "fails",
            "profile",
            "engine_warned_version",
            "engine_warned_at",
            "stronger_asked",
            "list_updates_asked",
            "remember_history",
        ] {
            assert!(kind_of(key).is_none(), "{key}");
        }
        // Every carried key is one Settings keeps.
        let defaults = KeyFile::load(None, SETTINGS);
        for (key, _) in CARRIED {
            assert!(SETTINGS.iter().any(|(k, _)| k == key), "{key}");
            let _ = defaults.get(key);
        }
    }

    #[test]
    fn settings_out_are_typed_as_sofa_on_android_types_them() -> std::io::Result<()> {
        let mut file = KeyFile::load(None, SETTINGS);
        file.set("text_zoom", "150")?;
        file.set("dark_pages", "true")?;
        file.set("search_engine", "ecosia")?;
        file.set("home_background", "image")?;
        let settings = settings_of(&file);
        assert!(!settings.iter().any(|(k, _)| *k == "home_background"), "a picture never travels");
        let b = Backup { app: "0.1.0".to_owned(), saved: 5, settings, ..Backup::default() };
        let v: Value = serde_json::from_slice(&b.to_file()).map_err(std::io::Error::other)?;
        let s = &v["settings"];
        assert_eq!(s["text_zoom"], json!(150));
        assert_eq!(s["dark_pages"], json!(true));
        assert_eq!(s["search_engine"], json!("ecosia"));
        assert_eq!(s["adblock"], Value::Null);
        // History is written as the period in use, even the default.
        assert_eq!(s["history_days"], json!(90));
        assert_eq!(s["cursor_speed"], Value::Null);
        assert_eq!((v["format"].clone(), v["version"].clone()), (json!(FORMAT), json!(1)));
        assert!(s.get("stronger_asked").is_none());
        Ok(())
    }

    #[test]
    fn a_file_round_trips() -> std::io::Result<()> {
        let mut file = KeyFile::load(None, SETTINGS);
        file.set("menu_buttons", "settings,home,-back")?;
        file.set("home_layout", "bookmarks,-most_visited,quick_access;;4")?;
        file.set("cookies", "false")?;
        file.set("dns_main", "quad9")?;
        let id = AppId::parse("example_com").ok_or_else(|| std::io::Error::other("id"))?;
        let png = b"\x89PNG\r\n\x1a\n0000".to_vec();
        let out = Backup {
            app: "0.1.0 for Linux".to_owned(),
            saved: 1_700_000_000_000,
            settings: settings_of(&file),
            keys_to_page: Some(vec!["tv.example".to_owned()]),
            left_out: 0,
            lists: vec![
                ListChoice {
                    id: Some("easylist".to_owned()),
                    url: "https://easylist.to/easylist/easylist.txt".to_owned(),
                    on: true,
                    site: false,
                },
                ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: true, site: true },
            ],
            ad_blocking_off: vec!["news.example".to_owned()],
            allowed_sites: vec!["casino.example".to_owned()],
            tiles: vec![Tile { title: "Tube".to_owned(), url: "https://tube.example/".to_owned() }],
            bookmarks: vec![Entry {
                title: "A".to_owned(),
                url: "https://a.example/".to_owned(),
                added: Some(5),
                folder: vec!["News".to_owned()],
            }],
            folders: vec![FolderEntry { path: vec!["News".to_owned()], added: Some(4) }],
            apps: vec![AppEntry {
                id,
                name: "Example".to_owned(),
                url: "https://example.com/".to_owned(),
                added: 3,
                icon: Some(("png".to_owned(), png)),
            }],
        };
        let back = parse(std::str::from_utf8(&out.to_file()).map_err(std::io::Error::other)?);
        let mut expected = out.clone();
        expected.settings.sort_by_key(|(k, _)| *k);
        let mut got = back.clone();
        got.settings.sort_by_key(|(k, _)| *k);
        assert_eq!(got, expected);
        Ok(())
    }

    #[test]
    fn lists_by_id_or_by_https_address() {
        let gambling_full = GAMBLING_URLS[2].to_owned();
        let lists = clean_lists(vec![
            ListChoice {
                id: Some("easylist".to_owned()),
                url: "https://elsewhere.example/l.txt".to_owned(),
                on: true,
                site: true,
            },
            ListChoice { id: Some(GAMBLING.to_owned()), url: gambling_full.clone(), on: true, site: false },
            ListChoice {
                id: Some("easylist".to_owned()),
                url: "https://easylist.to/easylist/easylist.txt".to_owned(),
                on: false,
                site: false,
            },
            ListChoice {
                id: Some("from-a-later-version".to_owned()),
                url: "https://later.example/l.txt".to_owned(),
                on: true,
                site: false,
            },
            ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: true, site: false },
            ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: true, site: true },
            ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: false, site: false },
            ListChoice { id: None, url: "http://lists.example/plain.txt".to_owned(), on: true, site: false },
            ListChoice { id: None, url: "file:///tmp/list.txt".to_owned(), on: true, site: false },
        ]);
        assert_eq!(
            lists,
            vec![
                ListChoice {
                    id: Some("easylist".to_owned()),
                    url: "https://easylist.to/easylist/easylist.txt".to_owned(),
                    on: true,
                    site: false
                },
                ListChoice { id: Some(GAMBLING.to_owned()), url: gambling_full, on: true, site: true },
                ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: true, site: false },
                ListChoice { id: None, url: "https://lists.example/mine.txt".to_owned(), on: true, site: true },
            ]
        );
    }

    #[test]
    fn lists_out_name_known_lists_by_id() {
        let mut lists = filter_lists::defaults();
        lists.push(FilterList { id: "u1".to_owned(), site: true, ..lists[2].clone() });
        lists[0].url = None;
        let out = lists_of(&lists);
        assert!(out.iter().all(|l| l.id.as_deref() != Some("stevenblack")), "no address, not carried");
        assert!(out.iter().any(|l| l.id.as_deref() == Some("easylist") && !l.on));
        assert!(out.iter().any(|l| l.id.is_none() && l.site));
    }

    #[test]
    fn entries_are_web_addresses_once_with_clean_titles_and_folders() {
        let deep: Vec<String> = (1..=30).map(|i| format!("L{i}")).collect();
        let e = |title: &str, url: &str, folder: Vec<String>| Entry {
            title: title.to_owned(),
            url: url.to_owned(),
            added: Some(5),
            folder,
        };
        let out = clean_entries(
            vec![
                e(
                    "A\nsite",
                    "https://a.example/",
                    vec![" News ".to_owned(), String::new(), "Tech\nand toys".to_owned()],
                ),
                e("Again", "https://a.example/", vec![]),
                e("Script", "javascript:void(0)", vec![]),
                e(&"x".repeat(900), "http://b.example/", deep),
                e("Spaced", "https://c.example/a b", vec![]),
            ],
            10,
        );
        assert_eq!(out.iter().map(|e| e.url.as_str()).collect::<Vec<_>>(), ["https://a.example/", "http://b.example/"]);
        assert_eq!(out[0].title, "A site");
        assert_eq!(out[0].folder, ["News", "Tech and toys"]);
        assert_eq!(out[1].title.chars().count(), 500);
        assert_eq!(out[1].folder.len(), folders::MAX_DEPTH);
        assert_eq!(clean_entries(out, 1).len(), 1);
        let f = clean_folders(vec![
            FolderEntry { path: vec!["News".to_owned()], added: Some(5) },
            FolderEntry { path: vec![" News".to_owned()], added: None },
            FolderEntry { path: vec!["  ".to_owned()], added: None },
        ]);
        assert_eq!(f, vec![FolderEntry { path: vec!["News".to_owned()], added: Some(5) }]);
    }

    #[test]
    fn site_lists_are_checked_and_capped() {
        let names =
            clean_names(vec!["a.example".to_owned(), "a.example".to_owned(), "has space".to_owned(), String::new()]);
        assert_eq!(names, ["a.example"]);
        let many: Vec<String> = (0..6000).map(|i| format!("s{i}.example")).collect();
        assert_eq!(clean_names(many).len(), MAX_SITES);
    }

    #[test]
    fn apps_need_an_id_and_a_web_address_and_icons_must_be_what_they_say() {
        let png = base64_encode(b"\x89PNG\r\n\x1a\n0000");
        let text = format!(
            r#"{{"format":"sofa-settings","version":1,"web_apps":[
                {{"id":"tube_example","name":"Tube","url":"https://tube.example/","added":7,"icon_type":"png","icon":"{png}"}},
                {{"id":"tube_example","name":"Again","url":"https://tube.example/"}},
                {{"id":"Bad Id","name":"X","url":"https://x.example/"}},
                {{"id":"local","name":"Local","url":"file:///etc/passwd"}},
                {{"id":"liar","name":"Liar","url":"https://liar.example/","icon_type":"svg","icon":"{png}"}}]}}"#
        );
        let b = parse(&text);
        assert_eq!(b.apps.len(), 2);
        assert_eq!(b.apps[0].icon.as_ref().map(|(k, _)| k.as_str()), Some("png"));
        assert_eq!(b.apps[1].id.as_str(), "liar");
        assert_eq!(b.apps[1].icon, None);
    }

    #[test]
    fn damaged_or_foreign_files_are_refused() {
        for (text, error) in [
            ("", BackupError::NotSettings),
            ("{", BackupError::NotSettings),
            ("[]", BackupError::NotSettings),
            (r#"{"format":"bookmarks","version":1}"#, BackupError::NotSettings),
            (r#"{"format":"sofa-settings","version":2}"#, BackupError::Newer),
            (r#"{"format":"sofa-settings","version":2.0}"#, BackupError::Newer),
            (r#"{"format":"sofa-settings","version":1e300}"#, BackupError::Newer),
            (r#"{"format":"sofa-settings","version":"2"}"#, BackupError::NotSettings),
            (r#"{"format":"sofa-settings","version":"1"}"#, BackupError::NotSettings),
            (r#"{"format":"sofa-settings","version":-1}"#, BackupError::NotSettings),
            (r#"{"format":"sofa-settings","version":0.5}"#, BackupError::NotSettings),
            (r#"{"format":"sofa-settings","version":null}"#, BackupError::NotSettings),
            (
                r#"{"format":"sofa-settings","version":1,"encryption":{"kdf":"scrypt","cipher":"AES-256-GCM"}}"#,
                BackupError::NotSettings,
            ),
        ] {
            assert_eq!(read(text.as_bytes(), NOW), Err(error), "{text}");
        }
        let big = vec![b' '; usize::try_from(MAX_BYTES).unwrap_or(usize::MAX) + 1];
        assert_eq!(read(&big, NOW), Err(BackupError::TooLarge));
        // Odd parts in an otherwise good file are ignored, not fatal.
        let b = parse(
            r#"{"format":"sofa-settings","settings":[],"bookmarks":{"a":1},"quick_access":[1,{"url":3}],"folders":null}"#,
        );
        assert_eq!(b, Backup::default());
        // A whole version up to this one, or none, is read.
        for version in ["", r#","version":0"#, r#","version":1"#] {
            assert_eq!(parse(&format!(r#"{{"format":"sofa-settings"{version}}}"#)), Backup::default(), "{version}");
        }
    }

    #[test]
    fn protected_files_are_read_and_checked() {
        let sealed = Sealed { iterations: ITERATIONS, salt: vec![1; 16], iv: vec![2; 12], data: vec![3; 40] };
        let file = sealed.to_file();
        assert_eq!(read(&file, NOW), Ok(Opened::Locked(sealed.clone())));
        // The version and the date are only inside.
        let outside: Value = serde_json::from_slice(&file).unwrap_or_default();
        assert!(outside.get("app").is_none() && outside.get("saved").is_none());
        for bad in [
            Sealed { iterations: 1_000, ..sealed.clone() },
            Sealed { iterations: 20_000_000, ..sealed.clone() },
            Sealed { salt: vec![1; 4], ..sealed.clone() },
            Sealed { salt: vec![1; 65], ..sealed.clone() },
            Sealed { iv: vec![2; 16], ..sealed.clone() },
            Sealed { data: vec![3; 15], ..sealed.clone() },
        ] {
            assert_eq!(read(&bad.to_file(), NOW), Err(BackupError::NotSettings));
        }
        // Protected inside protected is not a file Sofa writes.
        assert_eq!(read_opened(&file, NOW), Err(BackupError::NotSettings));
        let damaged = String::from_utf8_lossy(&file).replace("\"salt\":\"", "\"salt\":\"!");
        assert_eq!(read(damaged.as_bytes(), NOW), Err(BackupError::NotSettings));
    }

    #[test]
    fn a_file_in_the_shape_sofa_on_android_writes_is_read() {
        let b = parse(include_str!("../../tests/backup/android-plain.json"));
        assert_eq!((b.app.as_str(), b.saved), ("1.3.1", 1_764_000_000_000));
        let taken = |key: &str| value(&b, key).cloned().flatten();
        assert_eq!(taken("text_zoom").as_deref(), Some("115"));
        assert_eq!(taken("search_engine").as_deref(), Some("brave"));
        assert_eq!(taken("open_at_start").as_deref(), Some("last"));
        assert_eq!(taken("home_dim").as_deref(), Some("strong"));
        assert_eq!(taken("dns_main").as_deref(), Some("quad9"));
        assert_eq!(taken("history_days").as_deref(), Some("30"));
        assert_eq!(taken("autoplay").as_deref(), Some("false"));
        assert!(taken("menu_buttons").is_some_and(|m| m.starts_with("home,watch,play_in,back")));
        assert_eq!(value(&b, "start_page"), Some(&None));
        // Not on this computer: an Android player, DNS over TLS, and the settings Sofa on Android alone has (theme,
        // suggestions, voice search, user agent, Sofa Player, Watch, frame rate, Safe Browsing, DRM, updates).
        assert_eq!(value(&b, "video_player"), None);
        assert_eq!(value(&b, "dns_fallback"), None);
        assert_eq!(b.left_out, 14);
        assert_eq!(b.keys_to_page, Some(vec!["arrows.example".to_owned(), "tv.example".to_owned()]));
        assert_eq!(b.lists.len(), 9);
        assert!(b.lists.iter().any(|l| l.id.as_deref() == Some(GAMBLING) && l.url == GAMBLING_URLS[1] && l.on));
        assert_eq!(
            (b.ad_blocking_off.as_slice(), b.allowed_sites.as_slice()),
            (&["news.example".to_owned()][..], &["games.example".to_owned()][..])
        );
        assert_eq!(b.tiles.len(), 2);
        assert_eq!(b.bookmarks[0].folder, ["Kitchen"]);
        assert_eq!(b.folders.len(), 2);
        assert!(b.apps.is_empty());
    }

    #[test]
    fn passwords_are_counted_as_sofa_on_android_counts_them() {
        assert!(!password_fits("short"));
        assert!(password_fits("12345678"));
        // Eight characters, four of them outside the Basic Multilingual Plane: twelve UTF-16 units.
        assert!(password_fits("ab😀😀😀😀cd"));
        assert!(!password_fits(&"x".repeat(1025)));
        assert!(password_worth_trying("short"));
        assert!(!password_worth_trying(""));
    }
}
