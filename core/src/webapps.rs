//! Web apps ("Add as app"): a site saved with its own name and icon, opened in a window of its own, in a process of
//! its own with a web profile of its own, so its logins stay apart from browsing and from other apps.
//!
//! What this module decides, with no Qt and no network:
//!
//! - [`AppId`]: the name an app is known by. It is a part of the launcher's file name, of the D-Bus name the app's
//!   process claims (one process per app), of the profile's folder name and of the icon's file name, so it is
//!   restricted to lower-case letters, digits and `_`, starting with a letter.
//! - [`AppList`]: the saved apps, a small JSON file.
//! - [`Manifest`]: what a site's web app manifest says (name, start address, icons), read defensively.
//! - [`best_page_icon`]: the icon to take from a page without a manifest.
//! - [`icon_extension`]: whether fetched bytes are a picture a launcher can show.
//! - [`desktop_entry`]: the launcher file.
//! - [`in_scope`]: which addresses stay in the app's window, and which open in the browser.

use std::io;
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use url::Url;

use crate::settings::write_replacing;
use crate::sites;

/// The longest id, well inside what D-Bus allows for one element of a name.
const MAX_ID_LEN: usize = 48;
/// The longest name kept for an app.
pub const MAX_NAME_CHARS: usize = 60;
/// The largest manifest read.
pub const MAX_MANIFEST_BYTES: u64 = 256 << 10;
/// The largest icon kept.
pub const MAX_ICON_BYTES: u64 = 1 << 20;
/// The most apps kept: a TV's home screen, not an app store.
pub const MAX_APPS: usize = 64;
/// The icon size a TV launcher draws well; icons closest to it (from above) are preferred.
const WANTED_ICON_PX: u32 = 256;

/// The name of a saved web app: 1 to 48 characters, lower-case ASCII letters, digits and `_`, the first a letter.
///
/// # Examples
///
/// ```
/// use sofa_core::webapps::AppId;
///
/// assert_eq!(AppId::parse("example_com").map(|id| id.as_str().to_owned()), Some("example_com".to_owned()));
/// assert!(AppId::parse("../x").is_none());
/// assert!(AppId::parse("1x").is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppId(String);

impl AppId {
    /// `text` as an id, or `None` when it isn't one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut bytes = text.bytes();
        let first_ok = bytes.next().is_some_and(|b| b.is_ascii_lowercase());
        let rest_ok = bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        (first_ok && rest_ok && text.len() <= MAX_ID_LEN).then(|| Self(text.to_owned()))
    }

    /// A new id for an app on `host`, not among `taken`: the host's letters and digits joined by `_`
    /// (`www.example.com` → `example_com`), then `_2`, `_3` … for a second app of the same site.
    #[must_use]
    pub fn for_host<'a>(host: &str, taken: impl IntoIterator<Item = &'a Self> + Clone) -> Self {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let mut base = String::with_capacity(host.len() + 4);
        for c in host.chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                base.push(c);
            } else if !base.ends_with('_') && !base.is_empty() {
                base.push('_');
            }
        }
        let mut base = base.trim_end_matches('_').to_owned();
        if !base.starts_with(|c: char| c.is_ascii_lowercase()) {
            base.insert_str(0, "app_");
        }
        // Room for "_" and a number.
        base.truncate(MAX_ID_LEN - 4);
        let base = base.trim_end_matches('_').to_owned();
        let free = |candidate: &str| !taken.clone().into_iter().any(|id| id.0 == candidate);
        if free(&base) {
            return Self(base);
        }
        let mut n: u32 = 2;
        loop {
            let candidate = format!("{base}_{n}");
            if free(&candidate) || n >= 9999 {
                return Self(candidate);
            }
            n += 1;
        }
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the app's web profile (its folders in the engine's data and cache folders). The `app-` start and
    /// the `-` keep it apart from the browser's own profiles, whose names have no `-` before their number.
    #[must_use]
    pub fn profile_name(&self) -> String {
        format!("app-{}", self.0)
    }

    /// The desktop file id of the app's launcher, and the name its process claims on the session bus and gives its
    /// window: `<browser's app id>.<id>`.
    #[must_use]
    pub fn desktop_id(&self, browser_id: &str) -> String {
        format!("{browser_id}.{}", self.0)
    }
}

impl std::fmt::Display for AppId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One saved web app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebApp {
    /// Its id.
    pub id: AppId,
    /// Its name, as the launcher and the start page show it.
    pub name: String,
    /// The address it opens at.
    pub start_url: String,
    /// The file name of its icon in the apps folder (`<id>.png` …), "" when it has none.
    pub icon: String,
    /// When it was added (milliseconds since 1970).
    pub added: u64,
}

impl WebApp {
    fn to_json(&self) -> Value {
        json!({ "id": self.id.as_str(), "name": self.name, "url": self.start_url, "icon": self.icon, "added": self.added })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default();
        let id = AppId::parse(text("id"))?;
        let start_url = text("url");
        if !sites::is_web_url(start_url) {
            return None;
        }
        let icon = text("icon");
        // Only a file of its own in the apps folder.
        let icon = if icon_name_ok(&id, icon) { icon.to_owned() } else { String::new() };
        Some(Self {
            name: clean_name(text("name")).unwrap_or_else(|| id.as_str().to_owned()),
            start_url: start_url.to_owned(),
            icon,
            added: value.get("added").and_then(Value::as_u64).unwrap_or(0),
            id,
        })
    }
}

/// Whether `file` is a name [`icon_file_name`] gives for `id`.
fn icon_name_ok(id: &AppId, file: &str) -> bool {
    file.strip_prefix(id.as_str())
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|ext| ICON_TYPES.iter().any(|(e, _)| *e == ext))
}

/// The file name of `id`'s icon of the type `extension` (one [`icon_extension`] gives).
#[must_use]
pub fn icon_file_name(id: &AppId, extension: &str) -> String {
    format!("{}.{extension}", id.as_str())
}

/// The saved apps, in the order they were added, kept as a JSON file.
#[derive(Debug, Default, Clone)]
pub struct AppList {
    path: Option<PathBuf>,
    apps: Vec<WebApp>,
}

impl AppList {
    /// The apps kept at `path` (`None`: memory only). A missing or unreadable file gives none; entries that don't
    /// read, and second entries with an id already seen, are dropped.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let value = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let mut apps: Vec<WebApp> = Vec::new();
        for entry in value.as_ref().and_then(|v| v.get("apps")).and_then(Value::as_array).into_iter().flatten() {
            if let Some(app) = WebApp::from_json(entry)
                && !apps.iter().any(|a| a.id == app.id)
                && apps.len() < MAX_APPS
            {
                apps.push(app);
            }
        }
        Self { path, apps }
    }

    /// The apps.
    #[must_use]
    pub fn apps(&self) -> &[WebApp] {
        &self.apps
    }

    /// The app called `id`.
    #[must_use]
    pub fn get(&self, id: &AppId) -> Option<&WebApp> {
        self.apps.iter().find(|a| &a.id == id)
    }

    /// Whether no more apps fit.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.apps.len() >= MAX_APPS
    }

    /// A new id for an app at `start_url` (see [`AppId::for_host`]); `None` for an address that isn't a web page.
    #[must_use]
    pub fn new_id(&self, start_url: &str) -> Option<AppId> {
        let host = Url::parse(start_url).ok().filter(|_| sites::is_web_url(start_url))?.host_str()?.to_owned();
        Some(AppId::for_host(&host, self.apps.iter().map(|a| &a.id)))
    }

    /// Adds `app` (replacing one with the same id) and writes the file.
    ///
    /// # Errors
    ///
    /// The file can't be written; the list in memory has the app all the same.
    pub fn add(&mut self, app: WebApp) -> io::Result<()> {
        if let Some(old) = self.apps.iter_mut().find(|a| a.id == app.id) {
            *old = app;
        } else {
            self.apps.push(app);
        }
        self.save()
    }

    /// Takes the app called `id` off the list and writes the file; the app, or `None` when there was none.
    ///
    /// # Errors
    ///
    /// The file can't be written.
    pub fn remove(&mut self, id: &AppId) -> io::Result<Option<WebApp>> {
        let Some(at) = self.apps.iter().position(|a| &a.id == id) else { return Ok(None) };
        let app = self.apps.remove(at);
        self.save()?;
        Ok(Some(app))
    }

    /// The list as JSON for the screens: `[{id, name, url, icon}]`, `icon` being the icon's file name.
    #[must_use]
    pub fn to_json(&self) -> String {
        Value::Array(self.apps.iter().map(WebApp::to_json).collect()).to_string()
    }

    fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let value = json!({ "version": 1, "apps": self.apps.iter().map(WebApp::to_json).collect::<Vec<_>>() });
        write_replacing(path, value.to_string().as_bytes())
    }
}

/// A name as an app keeps it: control characters and line breaks out, spaces folded, at most
/// [`MAX_NAME_CHARS`] characters; `None` when nothing is left.
#[must_use]
pub fn clean_name(text: &str) -> Option<String> {
    let folded: Vec<&str> =
        text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    let name: String = folded.join(" ").chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// One icon a manifest or a page names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconChoice {
    /// Its address (absolute).
    pub url: String,
    /// The largest side its `sizes` give, 0 when unknown; `u32::MAX` for `any` (a drawing that scales).
    pub size: u32,
    /// Whether its type or address says SVG.
    pub svg: bool,
}

impl IconChoice {
    /// How good the icon is for a launcher: larger is better up to [`WANTED_ICON_PX`] and a little worse past it;
    /// a drawing that scales is as good as the wanted size; unknown sizes come last.
    fn score(&self) -> u32 {
        match self.size {
            0 => 1,
            u32::MAX => WANTED_ICON_PX * 4,
            s if s >= WANTED_ICON_PX => WANTED_ICON_PX * 4 - (s - WANTED_ICON_PX).min(WANTED_ICON_PX * 3 - 1) / 4,
            s => s * 2,
        }
    }
}

/// The largest side named in an icon's `sizes` attribute (`"48x48 192x192"` → 192), `u32::MAX` for `any`, 0 when
/// none reads.
#[must_use]
pub fn largest_size(sizes: &str) -> u32 {
    sizes
        .split_ascii_whitespace()
        .filter_map(|s| {
            if s.eq_ignore_ascii_case("any") {
                return Some(u32::MAX);
            }
            let (w, h) = s.to_ascii_lowercase().split_once('x').map(|(w, h)| (w.to_owned(), h.to_owned()))?;
            Some(w.parse::<u32>().ok()?.max(h.parse::<u32>().ok()?))
        })
        .max()
        .unwrap_or(0)
}

/// What a site's web app manifest says, as far as Sofa uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// `name`, else `short_name`, cleaned (see [`clean_name`]).
    pub name: Option<String>,
    /// `start_url`, resolved, when it is a web page on the page's own origin (as browsers require).
    pub start_url: Option<String>,
    /// The icons that may be drawn on a launcher (not those only for masks or monochrome badges), resolved.
    pub icons: Vec<IconChoice>,
}

impl Manifest {
    /// Reads `text`, fetched from `manifest_url` for the page at `page_url`. `None` when it is not a JSON object.
    #[must_use]
    pub fn parse(text: &str, manifest_url: &str, page_url: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let object = value.as_object()?;
        let base = Url::parse(manifest_url).ok()?;
        let page = Url::parse(page_url).ok()?;
        let field = |key: &str| object.get(key).and_then(Value::as_str);
        let name = field("name").and_then(clean_name).or_else(|| field("short_name").and_then(clean_name));
        let start_url = field("start_url")
            .and_then(|s| base.join(s).ok())
            .filter(|u| u.origin() == page.origin() && sites::is_web_url(u.as_str()))
            .map(String::from);
        let icons = object.get("icons").and_then(Value::as_array).map(|list| icons_of(list, &base)).unwrap_or_default();
        Some(Self { name, start_url, icons })
    }

    /// The icon to fetch for the launcher, if the manifest names one.
    #[must_use]
    pub fn best_icon(&self) -> Option<&IconChoice> {
        best_of(&self.icons)
    }
}

fn icons_of(list: &[Value], base: &Url) -> Vec<IconChoice> {
    list.iter()
        .filter_map(Value::as_object)
        .filter(|icon| purpose_ok(icon))
        .filter_map(|icon| {
            let src = icon.get("src").and_then(Value::as_str)?;
            let url = base.join(src).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
            let kind = icon.get("type").and_then(Value::as_str).unwrap_or_default();
            let svg = kind.eq_ignore_ascii_case("image/svg+xml") || url.path().to_ascii_lowercase().ends_with(".svg");
            let size = largest_size(icon.get("sizes").and_then(Value::as_str).unwrap_or_default());
            Some(IconChoice { url: url.into(), size, svg })
        })
        .collect()
}

/// Whether an icon is for any use: no `purpose`, or one that lists `any`.
fn purpose_ok(icon: &Map<String, Value>) -> bool {
    icon.get("purpose")
        .and_then(Value::as_str)
        .is_none_or(|p| p.trim().is_empty() || p.split_ascii_whitespace().any(|w| w.eq_ignore_ascii_case("any")))
}

fn best_of(icons: &[IconChoice]) -> Option<&IconChoice> {
    // The first of equals wins: sites list their main icon first.
    icons.iter().rev().max_by_key(|icon| icon.score())
}

/// One icon a page's own markup names (`<link rel="icon" …>`, `<link rel="apple-touch-icon" …>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageIcon {
    /// `rel`, in lower case.
    pub rel: String,
    /// `href`, as the page resolved it.
    pub href: String,
    /// `sizes`.
    pub sizes: String,
}

/// The icon to take from a page without a manifest (or whose manifest has none): the largest the page names, an
/// Apple touch icon (180 pixels when it says nothing) before plain icons of unknown size, else the site's
/// `/favicon.ico`.
#[must_use]
pub fn best_page_icon(icons: &[PageIcon], page_url: &str) -> Option<String> {
    let page = Url::parse(page_url).ok().filter(|_| sites::is_web_url(page_url))?;
    let choices: Vec<IconChoice> = icons
        .iter()
        .filter(|icon| icon.rel.split_ascii_whitespace().any(|r| matches!(r, "icon" | "apple-touch-icon")))
        .filter_map(|icon| {
            let url = page.join(&icon.href).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
            let mut size = largest_size(&icon.sizes);
            if size == 0 && icon.rel.contains("apple-touch-icon") {
                size = 180;
            }
            let svg = url.path().to_ascii_lowercase().ends_with(".svg");
            Some(IconChoice { url: url.into(), size, svg })
        })
        .collect();
    best_of(&choices).map(|c| c.url.clone()).or_else(|| page.join("/favicon.ico").ok().map(String::from))
}

/// The picture types kept as icons, by file extension and the bytes they start with.
const ICON_TYPES: &[(&str, &[u8])] = &[
    ("png", b"\x89PNG\r\n\x1a\n"),
    ("jpg", b"\xff\xd8\xff"),
    ("ico", b"\x00\x00\x01\x00"),
    ("webp", b"RIFF"),
    ("gif", b"GIF8"),
    ("svg", b""),
];

/// The file extension for fetched icon bytes, by what they are (never by what the server said), or `None` when they
/// are no picture a launcher can show. An SVG drawing counts only when it is text that holds an `<svg` element and
/// no script.
#[must_use]
pub fn icon_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_ICON_BYTES {
        return None;
    }
    for (ext, magic) in ICON_TYPES {
        if magic.is_empty() {
            continue;
        }
        let webp_ok = *ext != "webp" || bytes.get(8..12) == Some(b"WEBP");
        if bytes.starts_with(magic) && webp_ok {
            return Some(ext);
        }
    }
    let text = std::str::from_utf8(bytes).ok()?.to_ascii_lowercase();
    let start = text.trim_start_matches('\u{feff}').trim_start();
    let svg = (start.starts_with("<svg") || start.starts_with("<?xml") || start.starts_with("<!--"))
        && text.contains("<svg")
        && !text.contains("<script")
        && !text.contains("<foreignobject");
    svg.then_some("svg")
}

/// The ids the list file at `path` names, read as loosely as it can be, to tell which apps' data may be removed:
/// an entry [`AppList::load`] would drop still counts. Empty when there is no file; `None` when the file is there
/// but can't be read as a list, so that no app's sign-ins are removed on a guess.
#[must_use]
pub fn listed_ids(path: &std::path::Path) -> Option<Vec<AppId>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let value: Value = serde_json::from_str(&text).ok()?;
    let apps = value.get("apps")?.as_array()?;
    Some(apps.iter().filter_map(|app| app.get("id")?.as_str().and_then(AppId::parse)).collect())
}

/// Removes the web profile folders of apps in `dir` (the engine's data or cache folder) that `keep` says go: each
/// folder named `app-<id>` for a valid id gets `keep(&id)`, and goes when that is false. Returns how many went. A
/// missing `dir` has nothing to remove; a link with such a name is removed as a link, never followed; anything else
/// in `dir` is left alone.
///
/// # Errors
///
/// `dir` can't be listed, or a folder can't be removed; the others are still tried, and the first error is returned.
pub fn remove_app_profiles(dir: &std::path::Path, keep: impl Fn(&AppId) -> bool) -> io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    let mut first_error = None;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix("app-")).and_then(AppId::parse) else { continue };
        if keep(&id) {
            continue;
        }
        let path = entry.path();
        let gone = match entry.file_type() {
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(error) => Err(error),
        };
        match gone {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(removed), Err)
}

/// Whether `url` stays in the window of the app that opened at `start_url`: a web page of the same site (the same
/// registrable domain, so a site's sign-in host stays in the app). Anything else opens in the browser.
#[must_use]
pub fn in_scope(url: &str, start_url: &str) -> bool {
    sites::is_web_url(url) && sites::same_registrable_domain(url, start_url)
}

/// The launcher file for `app`: run as `program --app <id>`, named `name`, with the icon at `icon` (an absolute
/// path; `fallback_icon`, an icon theme name, when there is none), its window matched through `desktop_id`.
#[must_use]
pub fn desktop_entry(app: &WebApp, program: &str, desktop_id: &str, icon: Option<&str>, fallback_icon: &str) -> String {
    let host = sites::host_of(&app.start_url).unwrap_or_default();
    let exec = format!("{} --app {}", exec_argument(program), app.id.as_str());
    let lines = [
        "[Desktop Entry]".to_owned(),
        "Version=1.5".to_owned(),
        "Type=Application".to_owned(),
        format!("Name={}", escape_value(&app.name)),
        format!("Comment={}", escape_value(&format!("Web app: {host}"))),
        format!("Exec={}", escape_value(&exec)),
        format!("Icon={}", escape_value(icon.unwrap_or(fallback_icon))),
        "Terminal=false".to_owned(),
        "StartupNotify=true".to_owned(),
        format!("StartupWMClass={}", escape_value(desktop_id)),
        "SingleMainWindow=true".to_owned(),
        "Categories=Network;".to_owned(),
        format!("X-Sofa-WebApp={}", app.id.as_str()),
    ];
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// `value` as a desktop file's string value keeps it: backslashes doubled, line breaks and tabs written out, and a
/// leading space kept (`\s`).
fn escape_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for (i, c) in value.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ' ' if i == 0 => out.push_str("\\s"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// A program path as one argument of an `Exec` line: as it is when it holds nothing the line treats specially, else
/// in double quotes with `"`, `` ` ``, `$` and `\` escaped (the desktop entry rules).
fn exec_argument(program: &str) -> String {
    const RESERVED: &[char] =
        &[' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`', '%', '='];
    if !program.is_empty() && !program.contains(RESERVED) {
        return program.to_owned();
    }
    let mut out = String::from('"');
    for c in program.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        if c == '%' {
            // A field code otherwise.
            out.push('%');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> AppId {
        AppId::parse(text).expect("a valid id")
    }

    #[test]
    fn ids_take_only_safe_names() {
        for bad in ["", "A", "a-b", "a.b", "a/b", "_a", "9a", "é", &"a".repeat(49)] {
            assert!(AppId::parse(bad).is_none(), "{bad:?}");
        }
        for good in ["a", "example_com", "a9_", &"a".repeat(48)] {
            assert!(AppId::parse(good).is_some(), "{good:?}");
        }
    }

    #[test]
    fn an_id_comes_from_the_host_and_is_unique() {
        let none: Vec<AppId> = Vec::new();
        assert_eq!(AppId::for_host("www.Example.COM", &none).as_str(), "example_com");
        assert_eq!(AppId::for_host("tv.example-site.co.uk.", &none).as_str(), "tv_example_site_co_uk");
        assert_eq!(AppId::for_host("9gag.com", &none).as_str(), "app_9gag_com");
        assert_eq!(AppId::for_host("192.168.1.1", &none).as_str(), "app_192_168_1_1");
        assert_eq!(AppId::for_host("[::1]", &none).as_str(), "app_1");
        let taken = vec![id("example_com"), id("example_com_2")];
        assert_eq!(AppId::for_host("example.com", &taken).as_str(), "example_com_3");
        let long = format!("{}.com", "a".repeat(80));
        let made = AppId::for_host(&long, &none);
        assert!(AppId::parse(made.as_str()).is_some() && made.as_str().len() <= MAX_ID_LEN - 4);
    }

    #[test]
    fn every_made_id_is_valid() {
        let none: Vec<AppId> = Vec::new();
        for host in ["", ".", "-", "xn--bcher-kva.example", "a_b.c", "localhost", "ÄÖ.de"] {
            let made = AppId::for_host(host, &none);
            assert!(AppId::parse(made.as_str()).is_some(), "{host:?} gave {made}");
        }
    }

    #[test]
    fn names_derived_from_an_id_never_meet_the_browser_profile() {
        let app = id("default");
        assert_eq!(app.profile_name(), "app-default");
        assert_eq!(crate::clearing::generation_of("default", &app.profile_name()), None);
        assert_eq!(app.desktop_id("org.example.Sofa"), "org.example.Sofa.default");
    }

    fn app(text: &str, url: &str) -> WebApp {
        WebApp { id: id(text), name: "Example".into(), start_url: url.into(), icon: String::new(), added: 1 }
    }

    #[test]
    fn the_list_is_kept_and_read_back() {
        let dir = std::env::temp_dir().join(format!("sofa-webapps-test-{}", std::process::id()));
        let path = dir.join("apps.json");
        let mut list = AppList::load(Some(path.clone()));
        assert!(list.apps().is_empty());
        let mut first = app("example_com", "https://example.com/");
        first.icon = "example_com.png".into();
        list.add(first.clone()).expect("written");
        list.add(app("example_org", "https://example.org/tv")).expect("written");
        let again = AppList::load(Some(path.clone()));
        assert_eq!(again.apps().len(), 2);
        assert_eq!(again.get(&id("example_com")), Some(&first));
        let mut again = again;
        assert!(again.remove(&id("example_com")).expect("written").is_some());
        assert!(again.remove(&id("example_com")).expect("written").is_none());
        assert_eq!(AppList::load(Some(path.clone())).apps().len(), 1);
        std::fs::remove_file(&path).expect("test file removed");
        std::fs::remove_dir(&dir).expect("test folder removed");
    }

    #[test]
    fn a_list_file_cannot_point_outside() {
        let text = r#"{"apps":[
            {"id":"../x","name":"A","url":"https://a.example/"},
            {"id":"good","name":"B","url":"javascript:alert(1)"},
            {"id":"fine","name":"C\nD","url":"https://c.example/","icon":"../../etc/passwd"},
            {"id":"fine","name":"dup","url":"https://d.example/"},
            {"id":"other","name":"E","url":"https://e.example/","icon":"fine.png"}
        ]}"#;
        let dir = std::env::temp_dir().join(format!("sofa-webapps-read-{}", std::process::id()));
        let path = dir.join("apps.json");
        write_replacing(&path, text.as_bytes()).expect("written");
        let list = AppList::load(Some(path.clone()));
        let ids: Vec<&str> = list.apps().iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["fine", "other"]);
        assert_eq!(list.apps()[0].name, "C D");
        assert_eq!(list.apps()[0].icon, "");
        // Another app's icon file is not this one's.
        assert_eq!(list.apps()[1].icon, "");
        std::fs::remove_file(&path).expect("test file removed");
        std::fs::remove_dir(&dir).expect("test folder removed");
    }

    #[test]
    fn new_ids_need_a_web_page() {
        let list = AppList::default();
        assert_eq!(list.new_id("https://www.example.com/x").map(|i| i.0), Some("example_com".to_owned()));
        assert!(list.new_id("file:///tmp/x.html").is_none());
        assert!(list.new_id("about:blank").is_none());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  My\n\tApp \u{7}"), Some("My App".to_owned()));
        assert_eq!(clean_name(" \n "), None);
        assert_eq!(clean_name(&"x".repeat(100)).map(|n| n.chars().count()), Some(MAX_NAME_CHARS));
    }

    #[test]
    fn sizes_read_as_the_largest_side() {
        assert_eq!(largest_size("16x16 192x192 48x48"), 192);
        assert_eq!(largest_size("512X256"), 512);
        assert_eq!(largest_size("any"), u32::MAX);
        assert_eq!(largest_size("big"), 0);
        assert_eq!(largest_size(""), 0);
    }

    const PAGE: &str = "https://app.example.com/home";
    const MANIFEST_URL: &str = "https://app.example.com/static/manifest.json";

    #[test]
    fn a_manifest_gives_name_start_and_icon() {
        let text = r#"{
            "name": "Example TV", "short_name": "Ex",
            "start_url": "../tv?source=app",
            "icons": [
                {"src": "i/48.png", "sizes": "48x48"},
                {"src": "i/mask.png", "sizes": "512x512", "purpose": "maskable"},
                {"src": "i/256.png", "sizes": "256x256", "purpose": "any maskable"},
                {"src": "i/1024.png", "sizes": "1024x1024"}
            ]
        }"#;
        let manifest = Manifest::parse(text, MANIFEST_URL, PAGE).expect("a manifest");
        assert_eq!(manifest.name.as_deref(), Some("Example TV"));
        assert_eq!(manifest.start_url.as_deref(), Some("https://app.example.com/tv?source=app"));
        assert_eq!(manifest.icons.len(), 3);
        assert_eq!(manifest.best_icon().map(|i| i.url.as_str()), Some("https://app.example.com/static/i/256.png"));
    }

    #[test]
    fn a_manifest_cannot_send_the_app_elsewhere() {
        let text = r#"{"short_name":"S","start_url":"https://evil.example/","icons":[{"src":"javascript:x"},{"src":"data:image/png;base64,AA"}]}"#;
        let manifest = Manifest::parse(text, MANIFEST_URL, PAGE).expect("a manifest");
        assert_eq!(manifest.name.as_deref(), Some("S"));
        assert_eq!(manifest.start_url, None);
        assert!(manifest.icons.is_empty());
        assert!(Manifest::parse("[1,2]", MANIFEST_URL, PAGE).is_none());
        assert!(Manifest::parse("not json", MANIFEST_URL, PAGE).is_none());
        // A byte order mark is allowed.
        assert!(Manifest::parse("\u{feff}{}", MANIFEST_URL, PAGE).is_some());
    }

    #[test]
    fn a_scaling_drawing_or_a_large_icon_wins() {
        let svg =
            r#"{"icons":[{"src":"a.png","sizes":"192x192"},{"src":"b.svg","type":"image/svg+xml","sizes":"any"}]}"#;
        let manifest = Manifest::parse(svg, MANIFEST_URL, PAGE).expect("a manifest");
        assert!(manifest.best_icon().is_some_and(|i| i.svg));
        let near = r#"{"icons":[{"src":"a.png","sizes":"192x192"},{"src":"b.png","sizes":"512x512"}]}"#;
        let manifest = Manifest::parse(near, MANIFEST_URL, PAGE).expect("a manifest");
        assert_eq!(manifest.best_icon().map(|i| i.size), Some(512));
    }

    #[test]
    fn a_page_icon_is_chosen_or_the_favicon_guessed() {
        let icons = [
            PageIcon { rel: "icon".into(), href: "/f32.png".into(), sizes: "32x32".into() },
            PageIcon { rel: "apple-touch-icon".into(), href: "touch.png".into(), sizes: String::new() },
            PageIcon { rel: "stylesheet".into(), href: "/big.png".into(), sizes: "999x999".into() },
        ];
        assert_eq!(best_page_icon(&icons, PAGE).as_deref(), Some("https://app.example.com/touch.png"));
        assert_eq!(best_page_icon(&[], PAGE).as_deref(), Some("https://app.example.com/favicon.ico"));
        assert_eq!(best_page_icon(&[], "about:blank"), None);
    }

    #[test]
    fn icons_are_known_by_their_bytes() {
        assert_eq!(icon_extension(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(icon_extension(b"\xff\xd8\xff\xe0"), Some("jpg"));
        assert_eq!(icon_extension(b"\x00\x00\x01\x00\x01"), Some("ico"));
        assert_eq!(icon_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(icon_extension(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(icon_extension(b"<?xml version=\"1.0\"?><svg xmlns=\"x\"/>"), Some("svg"));
        assert_eq!(icon_extension(b"<svg><script>alert(1)</script></svg>"), None);
        assert_eq!(icon_extension(b"<html><body>Not found</body></html>"), None);
        assert_eq!(icon_extension(b""), None);
        assert_eq!(icon_extension(&vec![0x89; (MAX_ICON_BYTES + 1) as usize]), None);
    }

    #[test]
    fn the_ids_listed_are_read_loosely_and_an_unreadable_list_names_none() {
        let dir = std::env::temp_dir().join(format!("sofa-webapps-listed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test folder made");
        let path = dir.join("apps.json");
        assert_eq!(listed_ids(&path), Some(Vec::new()));
        // An entry the list itself drops (its address doesn't read) keeps its data all the same.
        let text = r#"{"version":1,"apps":[{"id":"news","url":"https://news.example/"},{"id":"odd","url":"not one"}]}"#;
        std::fs::write(&path, text).expect("list written");
        assert_eq!(AppList::load(Some(path.clone())).apps().len(), 1);
        let ids: Vec<String> = listed_ids(&path).expect("a list").iter().map(|id| id.as_str().to_owned()).collect();
        assert_eq!(ids, ["news", "odd"]);
        // A damaged file, or one that isn't a list, names nothing: it isn't a list without apps.
        for damaged in [&text[..40], "", "[]", "{\"apps\":{}}"] {
            std::fs::write(&path, damaged).expect("list written");
            assert_eq!(listed_ids(&path), None, "{damaged}");
        }
        std::fs::remove_file(&path).expect("test file removed");
        std::fs::remove_dir(&dir).expect("test folder removed");
    }

    #[test]
    fn only_app_profiles_that_go_are_removed() {
        let dir = std::env::temp_dir().join(format!("sofa-webapps-profiles-{}", std::process::id()));
        for name in ["app-kept", "app-gone", "default", "default-2", "app-Bad", "other"] {
            std::fs::create_dir_all(dir.join(name).join("inner")).expect("test folder made");
        }
        let removed = remove_app_profiles(&dir, |id| id.as_str() == "kept").expect("removed");
        assert_eq!(removed, 1);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .expect("listed")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["app-Bad", "app-kept", "default", "default-2", "other"]);
        assert_eq!(remove_app_profiles(&dir.join("missing"), |_| false).expect("nothing to do"), 0);
        for name in left {
            std::fs::remove_dir(dir.join(&name).join("inner")).expect("test folder removed");
            std::fs::remove_dir(dir.join(&name)).expect("test folder removed");
        }
        std::fs::remove_dir(&dir).expect("test folder removed");
    }

    #[test]
    fn scope_is_the_site() {
        let start = "https://www.example.com/app";
        assert!(in_scope("https://login.example.com/x", start));
        assert!(in_scope("http://example.com/", start));
        assert!(!in_scope("https://example.org/", start));
        assert!(!in_scope("mailto:a@example.com", start));
        assert!(!in_scope("https://a.github.io/", "https://b.github.io/"));
    }

    #[test]
    fn the_launcher_runs_the_app_and_names_its_window() {
        let mut web = app("example_com", "https://example.com/");
        web.name = " Ex\nample".into();
        let text = desktop_entry(&web, "sofa-tv-browser", "org.example.Sofa.example_com", None, "org.example.Sofa");
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("\nName=\\sEx\\nample\n"));
        assert!(text.contains("\nExec=sofa-tv-browser --app example_com\n"));
        assert!(text.contains("\nIcon=org.example.Sofa\n"));
        assert!(text.contains("\nStartupWMClass=org.example.Sofa.example_com\n"));
        assert!(!text.contains("FormFactors"));
        let text = desktop_entry(&web, "/opt/my apps/so$fa", "d", Some("/x/i.png"), "f");
        assert!(text.contains("\nExec=\"/opt/my apps/so\\\\$fa\" --app example_com\n"), "{text}");
        assert!(text.contains("\nIcon=/x/i.png\n"));
    }

    #[test]
    fn exec_arguments_are_quoted_only_when_needed() {
        assert_eq!(exec_argument("/usr/bin/sofa-tv-browser"), "/usr/bin/sofa-tv-browser");
        assert_eq!(exec_argument("/a b/c"), "\"/a b/c\"");
        assert_eq!(exec_argument("/a\"b"), "\"/a\\\"b\"");
        assert_eq!(exec_argument("/100%"), "\"/100%%\"");
    }
}
