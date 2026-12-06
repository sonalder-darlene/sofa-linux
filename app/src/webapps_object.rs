//! `WebApps`, the QML singleton for web apps ("Add as app"): the saved apps, adding one from the page in sight,
//! starting and removing one, and, in an app's own process, which app this is and which addresses stay in it. The
//! rules are in [`sofa_core::webapps`]; this side keeps the files: the list and icons in the data folder, the
//! launchers in the user's applications folder, the profiles in the engine's folders.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Web apps.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type WebApps = super::WebAppsRust;

        /// The app this process runs as `{id, name, url}`, or "" in the browser.
        #[qinvokable]
        fn current(&self) -> QString;
        /// The saved apps: `[{id, name, url, icon}]`, `icon` a file address or "".
        #[qinvokable]
        fn list(&self) -> QString;
        /// Whether `url` stays in this app's window (always true in the browser).
        #[qinvokable]
        #[cxx_name = "inScope"]
        fn in_scope(&self, url: &QString) -> bool;
        /// Opens `url` in the browser: the Sofa running takes it, or one starts.
        #[qinvokable]
        #[cxx_name = "openInBrowser"]
        fn open_in_browser(&self, url: &QString);
        /// Starts the app called `id` in its own process; false when there is no such app.
        #[qinvokable]
        fn launch(&self, id: &QString) -> bool;
        /// The script that reports, in the page's isolated world, the page's manifest and icon links as JSON.
        #[qinvokable]
        #[cxx_name = "reportScript"]
        fn report_script(&self) -> QString;
        /// Starts adding the page at `page_url` titled `title` as an app; `report` is what the report script
        /// returned. "" when it began (`added` or `failed` follows), else why not, as a sentence.
        #[qinvokable]
        fn add(self: Pin<&mut Self>, page_url: &QString, title: &QString, report: &QString) -> QString;
        /// Removes the app called `id`: its launcher, its icon, its data. "" when done, else why not.
        #[qinvokable]
        fn remove(self: Pin<&mut Self>, id: &QString) -> QString;

        /// The app `name` was added (with a launcher when `launcher`).
        #[qsignal]
        fn added(self: Pin<&mut Self>, name: QString, launcher: bool);
        /// Adding failed: `why` as a sentence.
        #[qsignal]
        fn failed(self: Pin<&mut Self>, why: QString);
        /// The list changed.
        #[qsignal]
        fn changed(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for WebApps {}
}

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::fetch::FetchRequest;
use sofa_core::webapps::{self, AppId, AppList, Manifest, PageIcon, WebApp};

use crate::fetch::{self, Fetched};
use crate::{APP_ID, paths};

/// The engine's folder for its profiles, inside Sofa's data and cache folders.
const ENGINE_DIR: &str = "QtWebEngine";

/// The app this process runs, set once at start by `--app`.
static CURRENT: OnceLock<WebApp> = OnceLock::new();

/// The app this process runs, if it runs one.
pub fn current() -> Option<&'static WebApp> {
    CURRENT.get()
}

/// Reads `--app`'s id: the saved app this process is to run, which becomes [`current`].
///
/// # Errors
///
/// The id is not one of a saved app: a sentence for the command line.
pub fn open_current(id: &str) -> Result<&'static WebApp, String> {
    let app = AppId::parse(id)
        .and_then(|id| load_list().get(&id).cloned())
        .ok_or_else(|| format!("no web app called '{id}' (add one with Add as app in Sofa's menu)"))?;
    Ok(CURRENT.get_or_init(|| app))
}

/// The folder of the list and the icons.
pub(crate) fn apps_dir() -> Option<PathBuf> {
    paths::data_dir().map(|d| d.join("apps"))
}

pub(crate) fn load_list() -> AppList {
    AppList::load(apps_dir().map(|d| d.join("apps.json")))
}

/// The user's applications folder, where launchers go (`$XDG_DATA_HOME/applications`).
fn applications_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .map(|dir| dir.join("applications"))
}

fn launcher_path(id: &AppId) -> Option<PathBuf> {
    applications_dir().map(|d| d.join(format!("{}.desktop", id.desktop_id(APP_ID))))
}

/// Whether launchers can be written: not from inside a Flatpak, whose sandbox has no way to the applications
/// folder (there the start page's Apps row is the way in).
fn launchers_possible() -> bool {
    !paths::is_flatpak()
}

/// The program as a launcher names it: the bare name when that name on `PATH` is this very program (an update
/// then keeps the launcher working), else the absolute path.
fn program_for_launcher() -> String {
    let exe = std::env::current_exe().ok();
    let own = exe.as_deref().and_then(|p| p.canonicalize().ok());
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(crate::options::PROGRAM))
            .find(|candidate| candidate.is_file())
            .and_then(|found| found.canonicalize().ok())
    });
    match (own, exe) {
        (Some(own), _) if on_path.as_ref() == Some(&own) => crate::options::PROGRAM.to_owned(),
        (_, Some(exe)) => exe.to_string_lossy().into_owned(),
        _ => crate::options::PROGRAM.to_owned(),
    }
}

/// Starts this program with `args`, not waiting for it (a thread collects it when it ends).
fn spawn_self(args: &[&str]) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    spawn(Command::new(exe).args(args))
}

fn spawn(command: &mut Command) -> bool {
    match command.stdin(Stdio::null()).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                // Only collects the ended process; how it ended is its own business.
                let _ = child.wait();
            });
            true
        }
        Err(error) => {
            eprintln!("sofa-tv-browser: could not start {:?}: {error}", command.get_program());
            false
        }
    }
}

/// Tells the desktop's menus that launchers changed (KDE's service cache), when its tool is there; other desktops
/// watch the folder themselves.
fn refresh_menus() {
    let found = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("kbuildsycoca6").is_file()));
    if found {
        spawn(Command::new("kbuildsycoca6").stdout(Stdio::null()).stderr(Stdio::null()));
    }
}

/// Removes the web profile folders `keep` says go (see [`webapps::remove_app_profiles`]), from the data and the
/// cache folder.
fn remove_profiles(keep: impl Fn(&AppId) -> bool) {
    for dir in [paths::data_dir(), paths::cache_dir()].into_iter().flatten() {
        if let Err(error) = webapps::remove_app_profiles(&dir.join(ENGINE_DIR), &keep) {
            eprintln!("sofa-tv-browser: a web app's data could not be removed: {error}");
        }
    }
}

/// At the browser's start: the data of apps no longer on the list goes (one removed while it ran, then left behind
/// by a crash).
pub fn remove_left_behind() {
    let Some(listed) = listed_ids() else { return };
    remove_profiles(|id| listed.contains(id));
}

/// When an app's process closes, its engine gone: if the app was removed meanwhile, its data goes now.
pub fn at_app_exit(app: &WebApp) {
    if listed_ids().is_some_and(|listed| !listed.contains(&app.id)) {
        remove_profiles(|id| id != &app.id);
    }
}

/// The ids of the apps on the list, to keep their data; `None` when the list can't be read, and then no app's data
/// may go.
fn listed_ids() -> Option<Vec<AppId>> {
    let listed = apps_dir().and_then(|dir| webapps::listed_ids(&dir.join("apps.json")));
    if listed.is_none() {
        eprintln!("sofa-tv-browser: the list of web apps could not be read; the data of every web app is kept");
    }
    listed
}

/// Milliseconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A file address for a path, for QML.
fn file_url(path: &Path) -> String {
    let mut out = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            out.push(char::from(*byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The page script behind `reportScript`: the manifest link and up to 20 icon links, resolved by the page.
const REPORT_SCRIPT: &str = r#"(function () {
  var m = document.querySelector('link[rel~="manifest" i]');
  var icons = Array.prototype.slice.call(
      document.querySelectorAll('link[rel~="icon" i], link[rel~="apple-touch-icon" i]'), 0, 20);
  return JSON.stringify({
    manifest: m && m.href ? String(m.href) : "",
    icons: icons.map(function (e) {
      return { rel: String(e.getAttribute("rel") || "").toLowerCase(), href: String(e.href || ""),
               sizes: String(e.getAttribute("sizes") || "") };
    })
  });
})()"#;

/// What the page reported: its manifest's address and its icon links.
fn read_report(report: &str) -> (Option<String>, Vec<PageIcon>) {
    let value: Value = serde_json::from_str(report).unwrap_or(Value::Null);
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let manifest = Some(text(&value, "manifest")).filter(|m| sofa_core::sites::is_web_url(m));
    let icons = value
        .get("icons")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(20)
        .map(|v| PageIcon { rel: text(v, "rel"), href: text(v, "href"), sizes: text(v, "sizes") })
        .collect();
    (manifest, icons)
}

/// An app on its way in: what is known so far.
#[derive(Debug, Clone)]
struct Draft {
    serial: u64,
    page_url: String,
    name: String,
    start_url: String,
    page_icons: Vec<PageIcon>,
}

/// State behind [`qobject::WebApps`].
#[derive(Debug, Default)]
pub struct WebAppsRust {
    // Counts the additions started: only the latest one's answer is passed on.
    latest: u64,
}

impl qobject::WebApps {
    fn current(&self) -> QString {
        current().map_or_else(QString::default, |app| {
            QString::from(json!({ "id": app.id.as_str(), "name": app.name, "url": app.start_url }).to_string().as_str())
        })
    }

    fn list(&self) -> QString {
        let dir = apps_dir();
        let apps: Vec<Value> = load_list()
            .apps()
            .iter()
            .map(|app| {
                let icon = dir
                    .as_ref()
                    .filter(|_| !app.icon.is_empty())
                    .map(|d| d.join(&app.icon))
                    .filter(|p| p.is_file())
                    .map(|p| file_url(&p))
                    .unwrap_or_default();
                json!({ "id": app.id.as_str(), "name": app.name, "url": app.start_url, "icon": icon })
            })
            .collect();
        QString::from(Value::Array(apps).to_string().as_str())
    }

    fn in_scope(&self, url: &QString) -> bool {
        current().is_none_or(|app| webapps::in_scope(&String::from(url), &app.start_url))
    }

    fn open_in_browser(&self, url: &QString) {
        let url = String::from(url);
        if sofa_core::sites::is_web_url(&url) {
            spawn_self(&["--", &url]);
        }
    }

    fn launch(&self, id: &QString) -> bool {
        let id = String::from(id);
        AppId::parse(&id).is_some_and(|id| load_list().get(&id).is_some()) && spawn_self(&["--app", &id])
    }

    fn report_script(&self) -> QString {
        QString::from(REPORT_SCRIPT)
    }

    fn add(mut self: Pin<&mut Self>, page_url: &QString, title: &QString, report: &QString) -> QString {
        let page_url = String::from(page_url);
        if !sofa_core::sites::is_web_url(&page_url) {
            return QString::from("Only a web page can become an app.");
        }
        if load_list().is_full() {
            return QString::from("There are as many apps as Sofa keeps: remove one first.");
        }
        let (manifest, page_icons) = read_report(&String::from(report));
        let name = webapps::clean_name(&String::from(title)).unwrap_or_else(|| {
            sofa_core::sites::pretty_host(&sofa_core::sites::host_of(&page_url).unwrap_or_default())
        });
        let serial = {
            let mut this = self.as_mut().rust_mut();
            this.latest += 1;
            this.latest
        };
        let draft = Draft { serial, page_url: page_url.clone(), name, start_url: page_url, page_icons };
        let thread = self.qt_thread();
        let manifest_request =
            manifest.and_then(|m| FetchRequest::new(&m, webapps::MAX_MANIFEST_BYTES, fetch::plain_http_allowed()).ok());
        match manifest_request {
            Some(request) => fetch::fetch(request, move |outcome| {
                let manifest = outcome.ok().and_then(|file| {
                    let text = file.text().ok()?;
                    Manifest::parse(&text, &file.address, &draft.page_url)
                });
                with_manifest(draft, manifest, thread);
            }),
            None => with_manifest(draft, None, thread),
        }
        QString::default()
    }

    fn remove(mut self: Pin<&mut Self>, id: &QString) -> QString {
        let Some(id) = AppId::parse(&String::from(id)) else { return QString::from("There is no such app.") };
        let mut list = load_list();
        let app = match list.remove(&id) {
            Ok(Some(app)) => app,
            Ok(None) => return QString::from("There is no such app."),
            Err(error) => {
                eprintln!("sofa-tv-browser: the list of web apps could not be written: {error}");
                return QString::from("The app could not be removed: Sofa's data folder can't be written.");
            }
        };
        if let Some(path) = launcher_path(&id).filter(|p| p.exists())
            && let Err(error) = std::fs::remove_file(&path)
        {
            eprintln!("sofa-tv-browser: a web app's launcher could not be removed: {error}");
        }
        if let Some(icon) = apps_dir().filter(|_| !app.icon.is_empty()).map(|d| d.join(&app.icon))
            && icon.exists()
            && let Err(error) = std::fs::remove_file(&icon)
        {
            eprintln!("sofa-tv-browser: a web app's icon could not be removed: {error}");
        }
        remove_profiles(|other| other != &id);
        refresh_menus();
        self.as_mut().changed();
        QString::default()
    }
}

/// The manifest is read (or there is none): the icon comes next.
fn with_manifest(mut draft: Draft, manifest: Option<Manifest>, thread: cxx_qt::CxxQtThread<qobject::WebApps>) {
    if let Some(manifest) = &manifest {
        if let Some(name) = &manifest.name {
            draft.name.clone_from(name);
        }
        if let Some(start) = &manifest.start_url {
            draft.start_url.clone_from(start);
        }
    }
    let icon_url = manifest
        .as_ref()
        .and_then(Manifest::best_icon)
        .map(|icon| icon.url.clone())
        .or_else(|| webapps::best_page_icon(&draft.page_icons, &draft.page_url));
    let request =
        icon_url.and_then(|u| FetchRequest::new(&u, webapps::MAX_ICON_BYTES, fetch::plain_http_allowed()).ok());
    match request {
        Some(request) => fetch::fetch(request, move |outcome| finish(draft, outcome.ok(), &thread)),
        None => finish(draft, None, &thread),
    }
}

/// Everything is in: the app is saved with its icon and launcher, and the screens are told.
fn finish(draft: Draft, icon: Option<Fetched>, thread: &cxx_qt::CxxQtThread<qobject::WebApps>) {
    let outcome = save(&draft, icon.as_ref());
    let serial = draft.serial;
    let queued = thread.queue(move |mut object| {
        if object.latest != serial {
            return;
        }
        match outcome {
            Ok((name, launcher)) => {
                object.as_mut().added(QString::from(name.as_str()), launcher);
                object.as_mut().changed();
            }
            Err(why) => object.as_mut().failed(QString::from(why)),
        }
    });
    // Refused only once the window (and this object with it) is gone: nobody waits for the answer.
    drop(queued);
}

/// Saves the app: icon, list entry, launcher. Its name and whether a launcher was written, or why it failed.
fn save(draft: &Draft, icon: Option<&Fetched>) -> Result<(String, bool), &'static str> {
    const NO_DISK: &str = "The app could not be added: Sofa's data folder can't be written.";
    let mut list = load_list();
    let id = list.new_id(&draft.start_url).ok_or("Only a web page can become an app.")?;
    let dir = apps_dir().ok_or(NO_DISK)?;
    let bytes = icon.and_then(|file| file.bytes().ok());
    let icon_file = match bytes.as_deref().and_then(|b| webapps::icon_extension(b).map(|ext| (b, ext))) {
        Some((bytes, ext)) => {
            let name = webapps::icon_file_name(&id, ext);
            sofa_core::settings::write_replacing(&dir.join(&name), bytes).map_err(|_| NO_DISK)?;
            name
        }
        None => String::new(),
    };
    let app =
        WebApp { id, name: draft.name.clone(), start_url: draft.start_url.clone(), icon: icon_file, added: now() };
    list.add(app.clone()).map_err(|_| NO_DISK)?;
    Ok((app.name.clone(), write_launcher(&app, &dir)))
}

/// Writes the app's launcher; whether there is one.
pub(crate) fn write_launcher(app: &WebApp, dir: &Path) -> bool {
    if !launchers_possible() {
        return false;
    }
    let Some(path) = launcher_path(&app.id) else { return false };
    let icon = (!app.icon.is_empty()).then(|| dir.join(&app.icon).to_string_lossy().into_owned());
    let text =
        webapps::desktop_entry(app, &program_for_launcher(), &app.id.desktop_id(APP_ID), icon.as_deref(), APP_ID);
    // A launcher is not private: the menus read it. 0644 like any other.
    let written =
        path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&path, text).is_ok();
    if written {
        refresh_menus();
    } else {
        eprintln!("sofa-tv-browser: the launcher of a web app could not be written");
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_report_is_read_defensively() {
        let (manifest, icons) = read_report(
            r#"{"manifest":"https://a.example/m.json","icons":[{"rel":"icon","href":"https://a.example/i.png","sizes":"32x32"}]}"#,
        );
        assert_eq!(manifest.as_deref(), Some("https://a.example/m.json"));
        assert_eq!(icons.len(), 1);
        let (manifest, icons) = read_report(r#"{"manifest":"javascript:1","icons":"x"}"#);
        assert!(manifest.is_none() && icons.is_empty());
        let (manifest, icons) = read_report("garbage");
        assert!(manifest.is_none() && icons.is_empty());
    }

    #[test]
    fn file_addresses_are_escaped() {
        assert_eq!(file_url(Path::new("/a b/c#d.png")), "file:///a%20b/c%23d.png");
    }
}
