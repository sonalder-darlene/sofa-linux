//! `Backup`, the QML singleton behind Settings → Export settings and Import settings: it gathers what a backup
//! carries, protects it with a password through the system's crypto library (the thin C++ layer), writes the file
//! into the Downloads folder, and reads one back, checked whole before anything changes.
//!
//! The file's format and its checks are in [`sofa_core::backup`]. Restoring changes here what Rust keeps (filter
//! lists, allowed sites, Quick access, bookmarks, web apps and their launchers, the sites where the pointer is off);
//! the settings themselves go through `Session` from QML, which applies each one as Settings does.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("sofa/backupcrypto.h");
        /// `count` random bytes from the system; empty when it has none.
        #[namespace = "sofa"]
        #[cxx_name = "backupRandom"]
        fn backup_random(count: usize) -> Vec<u8>;
        /// The 32-byte key PBKDF2-HMAC-SHA512 derives from `password` (NFC) and `salt`; empty on failure.
        #[namespace = "sofa"]
        #[cxx_name = "backupKey"]
        fn backup_key(password: &str, salt: &[u8], iterations: u32) -> Vec<u8>;
        /// `plain` encrypted with AES-256-GCM, the tag at its end; empty on failure.
        #[namespace = "sofa"]
        #[cxx_name = "backupSeal"]
        fn backup_seal(plain: &[u8], key: &[u8], iv: &[u8]) -> Vec<u8>;
        /// Decrypts and checks `data`; false when the tag doesn't match.
        #[namespace = "sofa"]
        #[cxx_name = "backupOpen"]
        fn backup_open(data: &[u8], key: &[u8], iv: &[u8], plain: &mut Vec<u8>) -> bool;
    }

    extern "RustQt" {
        /// Settings backups.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Backup = super::BackupRust;

        /// Starts saving a backup into the Downloads folder, protected with `password`, or without a password when
        /// it is "". "" when it began (`saved` follows), else "short" (the password is too short).
        #[qinvokable]
        fn save(self: Pin<&mut Self>, password: &QString) -> QString;
        /// The newest settings files in the Downloads folder: `[{path, name}]`, at most 5.
        #[qinvokable]
        fn files(&self) -> QString;
        /// Reads the file at `path` (a path or a `file:` address) and keeps it for `unlock` and `restore`:
        /// `{locked: true}` when it needs a password, `{app, saved}` when it is ready, or `{error}` (`large`,
        /// `notSettings`, `newer`, `unreadable`).
        #[qinvokable]
        fn open(self: Pin<&mut Self>, path: &QString) -> QString;
        /// Starts opening the file read with `password`; `unlocked` follows.
        #[qinvokable]
        fn unlock(self: Pin<&mut Self>, password: &QString);
        /// Restores the file opened: what Rust keeps changes now; the answer lists the rest for QML: `{settings:
        /// [[key, value]], keysToPage, tiles, bookmarks, apps, leftOut, listsOn}`, or `{error}` when no file is open.
        #[qinvokable]
        fn restore(self: Pin<&mut Self>) -> QString;
        /// Lets go of the file opened.
        #[qinvokable]
        fn forget(self: Pin<&mut Self>);

        /// A backup was saved: `{name, folder, protected, picture}` or `{error}`.
        #[qsignal]
        fn saved(self: Pin<&mut Self>, result: QString);
        /// The file opened with the password: `{app, saved}`, or `{error}` (`wrongPassword`, `notSettings`, `newer`).
        #[qsignal]
        fn unlocked(self: Pin<&mut Self>, result: QString);
    }

    impl cxx_qt::Threading for Backup {}
}

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::backup::{
    self, AppEntry, Backup, BackupError, ITERATIONS, IV_BYTES, ListChoice, Opened, SALT_BYTES, Sealed, TAG_BYTES, Tile,
};
use sofa_core::filter_lists::ListError;
use sofa_core::library::Library;
use sofa_core::pointer_sites::KeysToPage;
use sofa_core::settings::{KeyFile, SETTINGS};
use sofa_core::webapps::{self, WebApp};

use crate::filters::{self, Purpose, filters};
use crate::library_object::{free_name, local_path, utc_date};
use crate::reply::text;
use crate::{paths, pointer_object, webapps_object};

const KEY_BYTES: usize = 32;

/// A file read, kept between the questions of a restore.
#[derive(Debug)]
enum Held {
    Locked(Sealed),
    Open(Box<Backup>),
}

/// State behind [`qobject::Backup`].
#[derive(Debug, Default)]
pub struct BackupRust {
    held: Option<Held>,
    // Counts the files opened and the passwords tried: only the latest answer is taken.
    latest: u64,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn error(code: &str) -> QString {
    text(&json!({ "error": code }))
}

/// `contents` protected with `password`, with a new salt and IV; `None` when the system's crypto library failed.
pub fn seal(contents: &[u8], password: &str) -> Option<Sealed> {
    let salt = qobject::backup_random(SALT_BYTES);
    let iv = qobject::backup_random(IV_BYTES);
    if salt.len() != SALT_BYTES || iv.len() != IV_BYTES {
        return None;
    }
    let mut key = qobject::backup_key(password, &salt, ITERATIONS);
    let data = if key.len() == KEY_BYTES { qobject::backup_seal(contents, &key, &iv) } else { Vec::new() };
    key.fill(0);
    (data.len() == contents.len() + TAG_BYTES).then_some(Sealed { iterations: ITERATIONS, salt, iv, data })
}

/// The contents of `sealed`, opened with `password`.
///
/// # Errors
///
/// [`BackupError::NotSettings`] for parts Sofa never writes; [`BackupError::WrongPassword`] for a wrong password or
/// a changed file.
pub fn open_sealed(sealed: &Sealed, password: &str) -> Result<Vec<u8>, BackupError> {
    if !sealed.is_usable() {
        return Err(BackupError::NotSettings);
    }
    if !backup::password_worth_trying(password) {
        return Err(BackupError::WrongPassword);
    }
    let mut key = qobject::backup_key(password, &sealed.salt, sealed.iterations);
    let mut plain = Vec::new();
    let opened = key.len() == KEY_BYTES && qobject::backup_open(&sealed.data, &key, &sealed.iv, &mut plain);
    key.fill(0);
    if opened { Ok(plain) } else { Err(BackupError::WrongPassword) }
}

fn settings_file() -> KeyFile {
    KeyFile::load(paths::config_dir().map(|d| d.join("settings.conf")), SETTINGS)
}

fn keys_to_page_file() -> KeysToPage {
    KeysToPage::load(paths::config_dir().map(|d| d.join(pointer_object::FILE)))
}

fn library() -> Option<Library> {
    let dir = paths::data_dir()?;
    Library::open(&dir.join("library.db"))
        .map_err(|e| eprintln!("sofa-tv-browser: the bookmarks could not be read for a backup: {e}"))
        .ok()
}

/// Everything a backup carries, as it is now.
fn gather() -> Backup {
    let library = library();
    let tiles = library.as_ref().and_then(|l| l.tiles().ok()).unwrap_or_default();
    let apps_dir = webapps_object::apps_dir();
    Backup {
        app: format!("{} for Linux", env!("CARGO_PKG_VERSION")),
        saved: now(),
        settings: backup::settings_of(&settings_file()),
        keys_to_page: Some(keys_to_page_file().sites().map(str::to_owned).collect()),
        left_out: 0,
        lists: backup::lists_of(filters().store().lists()),
        ad_blocking_off: crate::ad_blocker().allowed_sites(),
        allowed_sites: crate::site_filter().allowed_sites(),
        tiles: tiles.into_iter().map(|t| Tile { title: t.title, url: t.url }).collect(),
        bookmarks: library.as_ref().and_then(|l| l.bookmarks_to_export().ok()).unwrap_or_default(),
        folders: library.as_ref().and_then(|l| l.folders_to_export().ok()).unwrap_or_default(),
        apps: webapps_object::load_list()
            .apps()
            .iter()
            .map(|app| AppEntry {
                id: app.id.clone(),
                name: app.name.clone(),
                url: app.start_url.clone(),
                added: app.added,
                icon: apps_dir
                    .as_ref()
                    .filter(|_| !app.icon.is_empty())
                    .and_then(|dir| std::fs::read(dir.join(&app.icon)).ok())
                    .and_then(|bytes| webapps::icon_extension(&bytes).map(|kind| (kind.to_owned(), bytes))),
            })
            .collect(),
    }
}

/// Writes `bytes` as a new settings file in `dir`; its path.
fn write_file(dir: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let path = free_name(dir, &format!("sofa-settings-{}", utc_date(now())), "json");
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn summary(b: &Backup) -> QString {
    text(&json!({ "app": b.app, "saved": b.saved }))
}

fn warn(result: Result<(), ListError>) {
    if let Err(error) = result {
        eprintln!("sofa-tv-browser: {error}");
    }
}

/// Each list as the file has it on or off; a list the user added that isn't here is added when it is on, and
/// downloaded like one added by hand. Returns whether a list was switched on, so it is downloading.
fn apply_lists(choices: &[ListChoice]) -> bool {
    let filters = filters();
    let mut switched_on = false;
    for c in choices {
        let here = filters
            .store()
            .lists()
            .iter()
            .find(|l| match &c.id {
                Some(id) => &l.id == id,
                None => l.url.as_deref() == Some(c.url.as_str()) && l.site == c.site,
            })
            .cloned();
        match here {
            None if c.on => {
                let added = {
                    let mut store = filters.store();
                    if c.site {
                        store.add_site(&c.url, filters::now_ms())
                    } else {
                        store.add(&c.url, filters::now_ms())
                    }
                };
                match added {
                    Ok(id) => {
                        filters.download(vec![id], if c.site { Purpose::SiteAdd } else { Purpose::Add });
                        switched_on = true;
                    }
                    Err(error) => eprintln!("sofa-tv-browser: {error}"),
                }
            }
            None => {}
            Some(here) if here.site => {
                let url = (here.id == sofa_core::site_filters::GAMBLING && here.url.as_deref() != Some(c.url.as_str()))
                    .then_some(c.url.as_str());
                if c.on && (!here.enabled || url.is_some()) {
                    filters.switch_site_on(&here.id, url);
                    switched_on = true;
                } else if !c.on && here.enabled {
                    warn(filters.store().set_enabled(&here.id, false));
                }
            }
            Some(here) if here.enabled != c.on => {
                let missing = {
                    let mut store = filters.store();
                    warn(store.set_enabled(&here.id, c.on));
                    c.on && !store.has_text(&here.id)
                };
                if missing {
                    filters.download(vec![here.id.clone()], Purpose::One);
                }
                switched_on |= c.on;
            }
            Some(_) => {}
        }
    }
    filters.compile_soon();
    switched_on
}

/// Adds the file's web apps that aren't here (by their address), with their icons and launchers. How many were added.
fn restore_apps(apps: &[AppEntry]) -> usize {
    let Some(dir) = webapps_object::apps_dir() else { return 0 };
    let mut list = webapps_object::load_list();
    let mut added = 0;
    for entry in apps {
        if list.is_full() {
            break;
        }
        if list.apps().iter().any(|a| a.start_url == entry.url) {
            continue;
        }
        let id = if list.get(&entry.id).is_none() { Some(entry.id.clone()) } else { list.new_id(&entry.url) };
        let Some(id) = id else { continue };
        let icon = entry.icon.as_ref().and_then(|(kind, bytes)| {
            let name = webapps::icon_file_name(&id, kind);
            match sofa_core::settings::write_replacing(&dir.join(&name), bytes) {
                Ok(()) => Some(name),
                Err(error) => {
                    eprintln!("sofa-tv-browser: a web app's icon could not be written: {error}");
                    None
                }
            }
        });
        let app = WebApp {
            id,
            name: entry.name.clone(),
            start_url: entry.url.clone(),
            icon: icon.unwrap_or_default(),
            added: if entry.added > 0 { entry.added } else { u64::try_from(now()).unwrap_or(0) },
        };
        if let Err(error) = list.add(app.clone()) {
            eprintln!("sofa-tv-browser: the list of web apps could not be written: {error}");
            break;
        }
        webapps_object::write_launcher(&app, &dir);
        added += 1;
    }
    added
}

/// The sites where the pointer is off become the file's.
fn restore_keys_to_page(sites: &[String]) {
    let mut file = keys_to_page_file();
    let old: Vec<String> = file.sites().map(str::to_owned).collect();
    let gone = old.iter().filter(|s| !sites.contains(s)).map(|s| (s, false));
    let changes: Vec<(&String, bool)> = gone.chain(sites.iter().map(|s| (s, true))).collect();
    for (site, keys) in changes {
        if let Err(error) = file.set(&format!("https://{site}/"), keys) {
            eprintln!("sofa-tv-browser: the sites where the pointer is off could not be written: {error}");
            return;
        }
    }
}

/// Restores what Rust keeps; the settings are handed back for QML.
fn apply(b: &Backup) -> Value {
    if let Some(sites) = &b.keys_to_page {
        restore_keys_to_page(sites);
    }
    let lists_on = apply_lists(&b.lists);
    for site in &b.ad_blocking_off {
        if let Err(error) = crate::ad_blocker().allow_site(&format!("https://{site}/"), true, false) {
            eprintln!("sofa-tv-browser: the sites without ad blocking could not be written: {error}");
        }
    }
    for site in &b.allowed_sites {
        if let Err(error) = crate::site_filter().allow(&format!("https://{site}/"), false) {
            eprintln!("sofa-tv-browser: the sites let through Site filters could not be written: {error}");
        }
    }
    let (mut tiles, mut bookmarks) = (0, 0);
    if let Some(mut library) = library() {
        let here: Vec<String> = library.tiles().unwrap_or_default().into_iter().map(|t| t.url).collect();
        for tile in b.tiles.iter().filter(|t| !here.contains(&t.url)) {
            let title = if tile.title.trim().is_empty() { &tile.url } else { &tile.title };
            match library.add_tile(title, &tile.url) {
                Ok(()) => tiles += 1,
                Err(e) => eprintln!("sofa-tv-browser: a Quick access tile could not be added: {e}"),
            }
        }
        match library.import_bookmarks(&b.bookmarks, &b.folders, now()) {
            Ok(done) => bookmarks = done.bookmarks,
            Err(e) => eprintln!("sofa-tv-browser: the bookmarks could not be added: {e}"),
        }
    }
    let apps = restore_apps(&b.apps);
    let defaults = KeyFile::load(None, SETTINGS);
    let settings: Vec<Value> = b
        .settings
        .iter()
        .map(|(key, value)| json!([key, value.clone().unwrap_or_else(|| defaults.get(key).to_owned())]))
        .collect();
    json!({
        "settings": settings,
        "keysToPage": b.keys_to_page.is_some(),
        "tiles": tiles,
        "bookmarks": bookmarks,
        "apps": apps,
        "leftOut": b.left_out,
        "listsOn": lists_on,
    })
}

impl qobject::Backup {
    fn save(self: Pin<&mut Self>, password: &QString) -> QString {
        let password = String::from(password);
        if !password.is_empty() && !backup::password_fits(&password) {
            return QString::from("short");
        }
        let contents = gather();
        let picture = settings_file().get("home_background") == "image";
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let plain = contents.to_file();
            let bytes = if password.is_empty() { Some(plain) } else { seal(&plain, &password).map(|s| s.to_file()) };
            let result = match (bytes, paths::downloads_dir()) {
                (None, _) => json!({ "error": "crypto" }),
                (_, None) => json!({ "error": "nowhere" }),
                (Some(bytes), Some(dir)) => match write_file(&dir, &bytes) {
                    Ok(path) => json!({
                        "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        "folder": dir.to_string_lossy(),
                        "protected": !password.is_empty(),
                        "picture": picture,
                    }),
                    Err(e) => {
                        eprintln!("sofa-tv-browser: the settings file could not be written: {e}");
                        json!({ "error": "write" })
                    }
                },
            };
            let queued = thread.queue(move |object| object.saved(text(&result)));
            // Refused only once the window is gone: nobody waits for the answer.
            drop(queued);
        });
        QString::default()
    }

    fn files(&self) -> QString {
        let Some(dir) = paths::downloads_dir() else { return QString::from("[]") };
        let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                name.starts_with("sofa-settings") && name.ends_with(".json") && e.file_type().is_ok_and(|t| t.is_file())
            })
            .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), e.path()))
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        let list: Vec<Value> = files
            .into_iter()
            .take(5)
            .map(|(_, p)| {
                json!({
                    "path": p.to_string_lossy(),
                    "name": p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                })
            })
            .collect();
        text(&Value::Array(list))
    }

    fn open(mut self: Pin<&mut Self>, path: &QString) -> QString {
        let mut this = self.as_mut().rust_mut();
        this.held = None;
        this.latest += 1;
        let Some(path) = local_path(&String::from(path)) else { return error(BackupError::Unreadable.code()) };
        let too_large = std::fs::metadata(&path).is_ok_and(|m| m.len() > backup::MAX_BYTES);
        if too_large {
            return error(BackupError::TooLarge.code());
        }
        let Ok(bytes) = std::fs::read(&path) else { return error(BackupError::Unreadable.code()) };
        match backup::read(&bytes, now()) {
            Ok(Opened::Locked(sealed)) => {
                this.held = Some(Held::Locked(sealed));
                text(&json!({ "locked": true }))
            }
            Ok(Opened::Open(b)) => {
                let answer = summary(&b);
                this.held = Some(Held::Open(b));
                answer
            }
            Err(e) => error(e.code()),
        }
    }

    fn unlock(mut self: Pin<&mut Self>, password: &QString) {
        let password = String::from(password);
        let (sealed, serial) = {
            let mut this = self.as_mut().rust_mut();
            this.latest += 1;
            let sealed = match &this.held {
                Some(Held::Locked(sealed)) => Some(sealed.clone()),
                _ => None,
            };
            (sealed, this.latest)
        };
        let Some(sealed) = sealed else {
            self.unlocked(error(BackupError::NotSettings.code()));
            return;
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let opened = open_sealed(&sealed, &password).and_then(|plain| backup::read_opened(&plain, now()));
            let queued = thread.queue(move |mut object| {
                if object.latest != serial {
                    return;
                }
                let answer = match opened {
                    Ok(b) => {
                        let answer = summary(&b);
                        object.as_mut().rust_mut().held = Some(Held::Open(Box::new(b)));
                        answer
                    }
                    Err(e) => error(e.code()),
                };
                object.as_mut().unlocked(answer);
            });
            drop(queued);
        });
    }

    fn restore(mut self: Pin<&mut Self>) -> QString {
        let held = self.as_mut().rust_mut().held.take();
        match held {
            Some(Held::Open(b)) => text(&apply(&b)),
            Some(locked @ Held::Locked(_)) => {
                self.rust_mut().held = Some(locked);
                error(BackupError::WrongPassword.code())
            }
            None => error(BackupError::NotSettings.code()),
        }
    }

    fn forget(self: Pin<&mut Self>) {
        let mut this = self.rust_mut();
        this.held = None;
        this.latest += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "sofa test pass 1";

    fn hex(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(u8::is_ascii_hexdigit).collect();
        s.chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap_or("00"), 16).unwrap_or(0)).collect()
    }

    #[test]
    fn the_key_is_pbkdf2_hmac_sha512() {
        // A published PBKDF2-HMAC-SHA512 vector (P = "password", S = "salt", c = 1), its first 32 bytes.
        assert_eq!(
            qobject::backup_key("password", b"salt", 1),
            hex("867f70cf1ade02cff3752599a3a53dc4af34c7a669815ae5d513554e1c8cf252")
        );
    }

    #[test]
    fn a_protected_file_round_trips_and_refuses_a_wrong_password_or_a_change() {
        let plain = "{\"format\":\"sofa-settings\"} é ✓".as_bytes();
        let sealed = seal(plain, "correct horse").expect("the system's crypto library seals");
        assert_eq!((sealed.salt.len(), sealed.iv.len(), sealed.data.len()), (16, 12, plain.len() + 16));
        assert_eq!(open_sealed(&sealed, "correct horse").as_deref(), Ok(plain));
        assert_eq!(open_sealed(&sealed, "correct hors"), Err(BackupError::WrongPassword));
        assert_eq!(open_sealed(&sealed, ""), Err(BackupError::WrongPassword));
        let mut changed = sealed.clone();
        changed.data[3] ^= 1;
        assert_eq!(open_sealed(&changed, "correct horse"), Err(BackupError::WrongPassword));
        // The rounds are part of the key: a file that asks for others opens with a different key.
        let fewer = Sealed { iterations: sealed.iterations - 1, ..sealed.clone() };
        assert_eq!(open_sealed(&fewer, "correct horse"), Err(BackupError::WrongPassword));
        let other = seal(plain, "correct horse").expect("seals");
        assert_ne!((other.salt, other.iv), (sealed.salt, sealed.iv));
    }

    #[test]
    fn the_same_password_in_another_unicode_form_opens() {
        let sealed = seal(b"x", "cafe\u{301}-password").expect("seals");
        assert_eq!(open_sealed(&sealed, "caf\u{e9}-password").as_deref(), Ok(&b"x"[..]));
    }

    #[test]
    fn a_file_sealed_by_sofa_on_android_opens() -> Result<(), BackupError> {
        // Sealed with the password above by Sofa on Android's own encryption code (100,000 rounds, its minimum).
        let file = include_bytes!("../../tests/backup/android-protected.json");
        let Opened::Locked(sealed) = backup::read(file, now())? else { return Err(BackupError::NotSettings) };
        assert_eq!(sealed.iterations, 100_000);
        let b = backup::read_opened(&open_sealed(&sealed, PASSWORD)?, now())?;
        assert_eq!(b.app, "1.3.1");
        assert_eq!(open_sealed(&sealed, "sofa test pass 2"), Err(BackupError::WrongPassword));
        Ok(())
    }
}
