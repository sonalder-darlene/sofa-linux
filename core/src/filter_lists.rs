//! The filter lists ad blocking works with: which lists there are, where each one comes from, when it is due again,
//! and their downloaded texts.
//!
//! Every copy of Sofa has four: the two built in (always there, refreshed from their address when the user asks or
//! automatic updates are on) and EasyList and EasyPrivacy, which are only downloaded once "Stronger ad blocking" is
//! switched on. More can be added by address. The list of lists is kept as JSON in the same shape Sofa on Android
//! keeps it, so a settings backup reads the same on both.
//!
//! Nothing here touches the network: a download is handed in as a function ([`ListStore::refresh`]), so the rules
//! are tested without one.

use std::borrow::Cow;
use std::fmt;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use adblock::lists::{ExpiresInterval, FilterFormat, ParseOptions, ParsedLine, parse_filter, read_list_metadata};
use serde_json::{Map, Value, json};

use crate::ads::{BUNDLED, BundledList};
use crate::fetch::{self, FetchError};
use crate::settings::write_replacing;
use crate::site_filters::{self, SiteSet};

/// StevenBlack's hosts list, built in.
pub const STEVENBLACK: &str = "stevenblack";
/// HaGeZi's pop-up ad domains, built in.
pub const POPUPS: &str = "hagezi-popups";
/// EasyList, downloaded with "Stronger ad blocking".
pub const EASYLIST: &str = "easylist";
/// EasyPrivacy, downloaded with "Stronger ad blocking".
pub const EASYPRIVACY: &str = "easyprivacy";

const STEVENBLACK_URL: &str = "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts";
const POPUPS_URL: &str =
    "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/popupads-onlydomains.txt";
const EASYLIST_URL: &str = "https://easylist.to/easylist/easylist.txt";
const EASYPRIVACY_URL: &str = "https://easylist.to/easylist/easyprivacy.txt";

/// Larger than any common list (EasyList is about 2 MB), small enough for any computer under a TV.
pub const MAX_LIST_BYTES: u64 = 30 << 20;
/// Automatic updates look at the lists at most this often.
pub const CHECK_EVERY_MS: u64 = 6 * HOUR_MS;

const HOUR_MS: u64 = 60 * 60 * 1000;
const DEFAULT_REFRESH_HOURS: u32 = 4 * 24;
const LARGE_RULES: u32 = 200_000;
const MAX_NAME_CHARS: usize = 60;
const MAX_LISTS: usize = 200;
const STORE_FILE: &str = "lists.json";

/// One filter list as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterList {
    /// What the list's files are named after: lower-case letters, digits and `-`.
    pub id: String,
    /// The list's own title once read (`! Title: EasyList`), else a name Sofa gave it.
    pub name: String,
    /// Where it is downloaded from.
    pub url: Option<String>,
    /// The name of the copy built into Sofa, for the lists that have one.
    pub asset: Option<String>,
    /// Whether its rules are in use.
    pub enabled: bool,
    /// How many rules it had when it was last read.
    pub rules: u32,
    /// When it was last downloaded (milliseconds since 1970); 0 for never, or for the built-in copy.
    pub updated: u64,
    /// Why the last download failed ([`ListError::code`]), until one succeeds.
    pub error: Option<String>,
    /// How often the list asks to be refreshed (`! Expires: 4 days`), in hours; 0 when it doesn't say.
    pub expires_hours: u32,
    /// Blocks whole sites rather than ads: not an ad list, kept here for the part of Sofa that uses it.
    pub site: bool,
}

impl FilterList {
    fn new(id: &str, name: &str, url: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            url: Some(url.to_owned()),
            asset: None,
            enabled: true,
            rules: 0,
            updated: 0,
            error: None,
            expires_hours: 0,
            site: false,
        }
    }

    /// Whether Sofa carries a copy of this list.
    #[must_use]
    pub fn is_bundled(&self) -> bool {
        self.asset.is_some() && bundled_text(&self.id).is_some()
    }

    /// Whether this is one of the two lists behind "Stronger ad blocking", which go stale within days.
    #[must_use]
    pub fn is_stronger(&self) -> bool {
        self.id == EASYLIST || self.id == EASYPRIVACY
    }

    /// How long a download stays fresh for automatic updates, in hours: what the list asks for, between one and
    /// seven days, and at least three days for a very large list.
    #[must_use]
    pub fn refresh_hours(&self) -> u32 {
        let asked = if self.expires_hours > 0 { self.expires_hours } else { DEFAULT_REFRESH_HOURS };
        let least = if self.rules > LARGE_RULES { 3 * 24 } else { 24 };
        asked.clamp(least, 7 * 24)
    }

    /// Whether automatic updates should download this list again at `now`; a built-in copy dates from `installed`
    /// (both in milliseconds since 1970).
    #[must_use]
    pub fn is_due(&self, installed: u64, now: u64) -> bool {
        let since = if self.is_bundled() { self.updated.max(installed) } else { self.updated };
        now.saturating_sub(since) >= u64::from(self.refresh_hours()) * HOUR_MS
    }

    fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("id".to_owned(), json!(self.id));
        o.insert("name".to_owned(), json!(self.name));
        if let Some(url) = &self.url {
            o.insert("url".to_owned(), json!(url));
        }
        if let Some(asset) = &self.asset {
            o.insert("asset".to_owned(), json!(asset));
        }
        o.insert("enabled".to_owned(), json!(self.enabled));
        o.insert("rules".to_owned(), json!(self.rules));
        o.insert("updated".to_owned(), json!(self.updated));
        if let Some(error) = &self.error {
            o.insert("error".to_owned(), json!(error));
        }
        o.insert("expires".to_owned(), json!(self.expires_hours));
        if self.site {
            o.insert("site".to_owned(), json!(true));
        }
        Value::Object(o)
    }

    /// Reads one stored list; `None` for an entry that can't be one (no usable id).
    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let id = text("id").filter(|id| is_id(id))?;
        Some(Self {
            id: id.to_owned(),
            name: clean_name(text("name").unwrap_or(id)),
            url: text("url").filter(|u| u.len() <= 2048).map(str::to_owned),
            asset: text("asset").filter(|a| a.len() <= 64).map(str::to_owned),
            enabled: value.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            rules: u32::try_from(number("rules")).unwrap_or(u32::MAX),
            updated: number("updated"),
            error: text("error").map(|e| e.chars().take(300).collect()),
            expires_hours: u32::try_from(number("expires")).unwrap_or(0),
            site: value.get("site").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// Whether `id` can name a list's files: lower-case letters, digits and `-`, at most 40.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A list's name as it is shown: one line, no markup, at most [`MAX_NAME_CHARS`].
fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>'))
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn bundled_text(id: &str) -> Option<&'static str> {
    BUNDLED.iter().find(|b| b.id == id).map(BundledList::text)
}

/// The lists every copy of Sofa has: the two built in and on, EasyList and EasyPrivacy, off until "Stronger ad
/// blocking" is switched on, and the four Site filters categories, off ([`site_filters`]).
#[must_use]
pub fn defaults() -> Vec<FilterList> {
    let bundled =
        |id, name, url, asset: &str| FilterList { asset: Some(asset.to_owned()), ..FilterList::new(id, name, url) };
    let offered = |id, name, url| FilterList { enabled: false, ..FilterList::new(id, name, url) };
    let mut lists = vec![
        bundled(STEVENBLACK, "StevenBlack hosts", STEVENBLACK_URL, "blocklist-hosts.txt.gz"),
        bundled(POPUPS, "HaGeZi Pop-Up Ads", POPUPS_URL, "blocklist-popups.txt.gz"),
        offered(EASYLIST, "EasyList", EASYLIST_URL),
        offered(EASYPRIVACY, "EasyPrivacy", EASYPRIVACY_URL),
    ];
    lists.extend(site_filters::categories());
    lists
}

/// `stored` with the lists every copy has added where missing. An ad list the user added by the address of one of
/// the ad lists becomes that one, so its switch and "Stronger ad blocking" agree; the ids that change are returned as
/// (old, new), for the files kept by id. A list never becomes a Site filters category that way: that would turn an
/// ad list into one that blocks whole sites.
#[must_use]
pub fn complete(stored: Vec<FilterList>) -> (Vec<FilterList>, Vec<(String, String)>) {
    let mut lists = stored;
    let mut renamed = Vec::new();
    for default in defaults() {
        if lists.iter().any(|l| l.id == default.id) {
            continue;
        }
        let same = lists.iter_mut().find(|l| l.url == default.url && l.asset.is_none() && !l.site && !default.site);
        if let Some(same) = same {
            renamed.push((std::mem::replace(&mut same.id, default.id), same.id.clone()));
            same.name = default.name;
        } else {
            lists.push(default);
        }
    }
    (lists, renamed)
}

/// Whether "Stronger ad blocking" is on: EasyList and EasyPrivacy both are.
#[must_use]
pub fn stronger_on(lists: &[FilterList]) -> bool {
    let mut stronger = lists.iter().filter(|l| l.is_stronger()).peekable();
    stronger.peek().is_some() && stronger.all(|l| l.enabled)
}

/// Whether the user already chose about "Stronger ad blocking": one of its lists is on, or was downloaded (or
/// tried) once, so it was switched on at some point.
#[must_use]
pub fn stronger_chosen(lists: &[FilterList]) -> bool {
    lists.iter().any(|l| l.is_stronger() && (l.enabled || l.updated > 0 || l.error.is_some()))
}

/// How many rules of the ad lists that are on are in use.
#[must_use]
pub fn rules_in_use(lists: &[FilterList]) -> u64 {
    lists.iter().filter(|l| l.enabled && !l.site).map(|l| u64::from(l.rules)).sum()
}

/// The lists as the JSON text Sofa keeps (an array, as on Android).
#[must_use]
pub fn lists_to_json(lists: &[FilterList]) -> Value {
    Value::Array(lists.iter().map(FilterList::to_json).collect())
}

/// Reads stored lists; a damaged entry is dropped, never fatal, and a second entry with an id already seen too.
#[must_use]
pub fn lists_from_json(value: &Value) -> Vec<FilterList> {
    let mut lists: Vec<FilterList> = Vec::new();
    for entry in value.as_array().map_or(&[][..], Vec::as_slice) {
        if let Some(list) = FilterList::from_json(entry)
            && lists.len() < MAX_LISTS
            && lists.iter().all(|l| l.id != list.id)
        {
            lists.push(list);
        }
    }
    lists
}

/// How a list's text is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFormat {
    /// One domain per line, alone or after an IP address (a hosts file). Each blocks that domain and all under it.
    Hosts,
    /// Adblock Plus / uBlock Origin rules.
    Rules,
}

impl ListFormat {
    pub(crate) fn options(self) -> ParseOptions {
        let format = match self {
            Self::Hosts => FilterFormat::Hosts,
            Self::Rules => FilterFormat::Standard,
        };
        ParseOptions { format, ..ParseOptions::default() }
    }

    /// Which way `text` is written, from its first lines: a hosts file when every one of them is a host name, alone
    /// or after an IP address.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let mut seen = 0;
        for line in text.lines().map(str::trim) {
            if line.starts_with("[Adblock") {
                return Self::Rules;
            }
            if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            if !is_hosts_line(line) {
                return Self::Rules;
            }
            seen += 1;
            if seen >= 200 {
                break;
            }
        }
        Self::Hosts
    }
}

fn is_hosts_line(line: &str) -> bool {
    // A comment after the host starts at a `#` that follows a space; `example.com##.ad` is a hiding rule.
    let line = line.split_once(" #").or_else(|| line.split_once("\t#")).map_or(line, |(before, _)| before);
    let mut fields = line.split_whitespace();
    let is_host = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    match (fields.next(), fields.next(), fields.next()) {
        (Some(host), None, None) => is_host(host),
        (Some(ip), Some(host), None) => ip.parse::<IpAddr>().is_ok() && is_host(host),
        _ => false,
    }
}

/// What reading a list's text found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListFacts {
    /// How it is written.
    pub format: ListFormat,
    /// Its title, if it gives one.
    pub title: Option<String>,
    /// How often it asks to be refreshed, in hours; 0 when it doesn't say.
    pub expires_hours: u32,
    /// How many of its lines are rules Sofa can use.
    pub rules: u32,
}

impl ListFacts {
    /// Reads `text` as a Site filters list: only the whole domains it names count.
    #[must_use]
    pub fn of_sites(text: &str) -> Self {
        let header = read_list_metadata(text);
        let expires_hours = match header.expires {
            Some(ExpiresInterval::Hours(hours)) => u32::from(hours),
            Some(ExpiresInterval::Days(days)) => u32::from(days) * 24,
            None => 0,
        };
        Self {
            format: ListFormat::Hosts,
            title: header.title.map(|t| clean_name(&t)).filter(|t| !t.is_empty()),
            expires_hours,
            rules: u32::try_from(SiteSet::parse(text).len()).unwrap_or(u32::MAX),
        }
    }

    /// Reads `text` as a list.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let format = ListFormat::of(text);
        let options = format.options();
        // A web page (a sign-in page, an error page) is not a list, though some of its lines read as rules.
        let page = text.trim_start_matches('\u{feff}').trim_start().starts_with('<');
        let rules = text
            .lines()
            .filter(|_| !page)
            .filter(|line| match parse_filter(line, false, options) {
                Ok(ParsedLine::Network(_)) => true,
                // Hiding rules Sofa would refuse to apply aren't counted as rules.
                Ok(ParsedLine::Cosmetic(_)) => {
                    line.split_once("##").is_some_and(|(_, s)| crate::ads::usable_selector(s))
                }
                Err(_) => false,
            })
            .count();
        // The header is read for both kinds: hosts files have none, and then nothing is found.
        let header = read_list_metadata(text);
        let expires_hours = match header.expires {
            Some(ExpiresInterval::Hours(hours)) => u32::from(hours),
            Some(ExpiresInterval::Days(days)) => u32::from(days) * 24,
            None => 0,
        };
        Self {
            format,
            title: header.title.map(|t| clean_name(&t)).filter(|t| !t.is_empty()),
            expires_hours,
            rules: u32::try_from(rules).unwrap_or(u32::MAX),
        }
    }
}

/// Why a list couldn't be added, updated or changed: `Display` for a log line, [`ListError::code`] for the screens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// The download failed.
    Fetch(FetchError),
    /// The file that came holds no rules: not a filter list.
    NoRules,
    /// The list couldn't be written here.
    Save,
    /// A list with this address is there already.
    AlreadyAdded,
    /// There are as many lists as Sofa keeps.
    TooMany,
    /// The list has no address to download from.
    NoAddress,
    /// No list has this id.
    NoSuchList,
}

impl ListError {
    /// A short code for this error, kept beside the list as the reason its last update failed.
    #[must_use]
    pub fn code(&self) -> String {
        match self {
            Self::Fetch(error) => error.code(),
            Self::NoRules => "no-rules".to_owned(),
            Self::Save => "save".to_owned(),
            Self::AlreadyAdded => "already-added".to_owned(),
            Self::TooMany => "too-many".to_owned(),
            Self::NoAddress => "no-address".to_owned(),
            Self::NoSuchList => "no-such-list".to_owned(),
        }
    }

    /// The error a stored [`ListError::code`] stands for. Text that isn't a code (written by another version, or by
    /// hand) reads as [`FetchError::Other`], the plain "couldn't be fetched", rather than being shown as it is.
    #[must_use]
    pub fn from_code(code: &str) -> Self {
        match code {
            "no-rules" => Self::NoRules,
            "save" => Self::Save,
            "already-added" => Self::AlreadyAdded,
            "too-many" => Self::TooMany,
            "no-address" => Self::NoAddress,
            "no-such-list" => Self::NoSuchList,
            other => Self::Fetch(FetchError::from_code(other).unwrap_or(FetchError::Other)),
        }
    }
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fetch(error) => error.fmt(f),
            Self::NoRules => f.write_str("no rules found: this doesn't look like a filter list"),
            Self::Save => f.write_str("the list couldn't be saved on this computer"),
            Self::AlreadyAdded => f.write_str("this list is already added"),
            Self::TooMany => f.write_str("there are too many lists; remove one first"),
            Self::NoAddress => f.write_str("this list has no address to download from"),
            Self::NoSuchList => f.write_str("this list is no longer there"),
        }
    }
}

impl std::error::Error for ListError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Fetch(error) => Some(error),
            _ => None,
        }
    }
}

impl From<FetchError> for ListError {
    fn from(error: FetchError) -> Self {
        Self::Fetch(error)
    }
}

/// A list's text, ready to be compiled.
#[derive(Debug, Clone)]
pub struct ListText {
    /// Whose text it is.
    pub id: String,
    /// The text: the downloaded copy, or the one built into Sofa.
    pub text: Cow<'static, str>,
    /// How it is written.
    pub format: ListFormat,
}

/// The lists and their files: `lists.json` and one `<id>.txt` per downloaded list, in one folder.
#[derive(Debug)]
pub struct ListStore {
    dir: Option<PathBuf>,
    lists: Vec<FilterList>,
    last_check: u64,
}

impl ListStore {
    /// The lists kept in `dir` (`None`: in memory only), completed with the ones every copy has. A missing or
    /// damaged file gives those alone.
    #[must_use]
    pub fn open(dir: Option<PathBuf>) -> Self {
        let stored = dir
            .as_deref()
            .and_then(|d| std::fs::read_to_string(d.join(STORE_FILE)).ok())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .unwrap_or(Value::Null);
        let last_check = stored.get("last_auto_check").and_then(Value::as_u64).unwrap_or(0);
        let read = lists_from_json(stored.get("lists").unwrap_or(&Value::Null));
        let changed_from = read.clone();
        let (lists, renamed) = complete(read);
        let store = Self { dir, lists, last_check };
        for (from, to) in &renamed {
            if let (Some(from), Some(to)) = (store.text_file(from), store.text_file(to)) {
                // A list that was never downloaded has no file to carry over.
                let _ = std::fs::rename(from, to);
            }
        }
        if store.lists != changed_from && !changed_from.is_empty() {
            store.save_or_warn();
        }
        store
    }

    /// The lists, in the order Settings shows them.
    #[must_use]
    pub fn lists(&self) -> &[FilterList] {
        &self.lists
    }

    /// The list `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&FilterList> {
        self.lists.iter().find(|l| l.id == id)
    }

    fn text_file(&self, id: &str) -> Option<PathBuf> {
        is_id(id).then(|| self.dir.as_deref().map(|d| d.join(format!("{id}.txt")))).flatten()
    }

    /// Whether list `id` has a text to compile: a downloaded copy, or the one built in.
    #[must_use]
    pub fn has_text(&self, id: &str) -> bool {
        bundled_text(id).is_some() || self.text_file(id).is_some_and(|f| f.is_file())
    }

    /// Whether a downloaded copy of list `id` is kept.
    #[must_use]
    pub fn is_downloaded(&self, id: &str) -> bool {
        self.text_file(id).is_some_and(|f| f.is_file())
    }

    /// The texts of the ad lists that are on. A list without a text yet (never downloaded) is left out.
    #[must_use]
    pub fn texts(&self) -> Vec<ListText> {
        self.lists
            .iter()
            .filter(|l| l.enabled && !l.site)
            .filter_map(|l| {
                let text = self
                    .text_file(&l.id)
                    .and_then(|f| std::fs::read(f).ok())
                    .map(|bytes| Cow::Owned(String::from_utf8_lossy(&bytes).into_owned()))
                    .or_else(|| bundled_text(&l.id).map(Cow::Borrowed))?;
                let format = ListFormat::of(&text);
                Some(ListText { id: l.id.clone(), text, format })
            })
            .collect()
    }

    /// The texts of the Site filters lists that are on, with the name the block screen gives each. A list without a
    /// text yet (never downloaded) is left out.
    #[must_use]
    pub fn site_texts(&self) -> Vec<(ListText, String)> {
        self.lists
            .iter()
            .filter(|l| l.enabled && l.site)
            .filter_map(|l| {
                let bytes = std::fs::read(self.text_file(&l.id)?).ok()?;
                let text = Cow::Owned(String::from_utf8_lossy(&bytes).into_owned());
                Some((ListText { id: l.id.clone(), text, format: ListFormat::Hosts }, site_filters::list_name(l)))
            })
            .collect()
    }

    /// Whether any Site filters list is on.
    #[must_use]
    pub fn sites_on(&self) -> bool {
        self.lists.iter().any(|l| l.enabled && l.site)
    }

    /// Notes how many rules list `id` gave when it was compiled. Kept with the next save.
    pub fn set_rules(&mut self, id: &str, rules: u32) {
        if let Some(list) = self.lists.iter_mut().find(|l| l.id == id) {
            list.rules = rules;
        }
    }

    /// Switches list `id` on or off.
    ///
    /// # Errors
    ///
    /// [`ListError::NoSuchList`]; [`ListError::Save`] when the choice couldn't be written (it still holds until Sofa
    /// ends).
    pub fn set_enabled(&mut self, id: &str, on: bool) -> Result<(), ListError> {
        let list = self.lists.iter_mut().find(|l| l.id == id).ok_or(ListError::NoSuchList)?;
        list.enabled = on;
        self.save()
    }

    /// Adds the list at `url` (an ad list), not downloaded yet; gives its id.
    ///
    /// # Errors
    ///
    /// [`ListError::AlreadyAdded`], [`ListError::TooMany`], or [`ListError::Save`].
    pub fn add(&mut self, url: &str, now: u64) -> Result<String, ListError> {
        self.add_kind(url, false, now)
    }

    /// Adds the list at `url` to Site filters, not downloaded yet; gives its id. The same address may be an ad list
    /// as well.
    ///
    /// # Errors
    ///
    /// [`ListError::AlreadyAdded`], [`ListError::TooMany`], or [`ListError::Save`].
    pub fn add_site(&mut self, url: &str, now: u64) -> Result<String, ListError> {
        self.add_kind(url, true, now)
    }

    fn add_kind(&mut self, url: &str, site: bool, now: u64) -> Result<String, ListError> {
        if self.lists.iter().any(|l| l.url.as_deref() == Some(url) && l.site == site) {
            return Err(ListError::AlreadyAdded);
        }
        if self.lists.len() >= MAX_LISTS {
            return Err(ListError::TooMany);
        }
        // Named after the moment it was added; a second one in the same millisecond gets the next free number.
        let mut stamp = now;
        let id = loop {
            let id = format!("u{}", base36(stamp));
            if self.get(&id).is_none() {
                break id;
            }
            stamp += 1;
        };
        let host = fetch::host_of(url);
        let name = clean_name(if host.is_empty() { url } else { &host });
        self.lists.push(FilterList { site, ..FilterList::new(&id, &name, url) });
        self.save()?;
        Ok(id)
    }

    /// Points list `id` at another address (the gambling list's sizes). Its downloaded copy stays until a download
    /// from the new address succeeds.
    ///
    /// # Errors
    ///
    /// [`ListError::NoSuchList`], or [`ListError::Save`].
    pub fn set_url(&mut self, id: &str, url: &str) -> Result<(), ListError> {
        let list = self.lists.iter_mut().find(|l| l.id == id).ok_or(ListError::NoSuchList)?;
        list.url = Some(url.to_owned());
        self.save()
    }

    /// Puts back what a failed change of list `id` changed: its address, whether it is on and its last error.
    ///
    /// # Errors
    ///
    /// [`ListError::NoSuchList`], or [`ListError::Save`].
    pub fn restore(
        &mut self,
        id: &str,
        url: Option<String>,
        enabled: bool,
        error: Option<String>,
    ) -> Result<(), ListError> {
        let list = self.lists.iter_mut().find(|l| l.id == id).ok_or(ListError::NoSuchList)?;
        list.url = url;
        list.enabled = enabled;
        list.error = error;
        self.save()
    }

    /// Takes list `id` out, with its downloaded copy. A list every copy of Sofa has stays.
    ///
    /// # Errors
    ///
    /// [`ListError::NoSuchList`] (also for a list that can't be removed), or [`ListError::Save`].
    pub fn remove(&mut self, id: &str) -> Result<(), ListError> {
        if defaults().iter().any(|d| d.id == id) {
            return Err(ListError::NoSuchList);
        }
        let at = self.lists.iter().position(|l| l.id == id).ok_or(ListError::NoSuchList)?;
        self.lists.remove(at);
        self.delete_text(id);
        self.save()
    }

    /// Goes back to the copy of a built-in list that came with Sofa.
    ///
    /// # Errors
    ///
    /// [`ListError::NoSuchList`] (also for a list without a built-in copy), or [`ListError::Save`].
    pub fn reset_to_bundled(&mut self, id: &str) -> Result<(), ListError> {
        let list = self.lists.iter_mut().find(|l| l.id == id && l.is_bundled()).ok_or(ListError::NoSuchList)?;
        list.updated = 0;
        list.error = None;
        list.expires_hours = 0;
        list.rules = 0;
        self.delete_text(id);
        self.save()
    }

    fn delete_text(&self, id: &str) {
        if let Some(file) = self.text_file(id) {
            // Not there when the list was never downloaded.
            let _ = std::fs::remove_file(file);
        }
    }

    /// Downloads list `id` with `download` (given the list's address, gives its text) and keeps the new text. On
    /// failure the list keeps the text it had, and the reason is kept with it until a download succeeds.
    ///
    /// # Errors
    ///
    /// Why there is no new text: the download's own error, [`ListError::NoRules`] for a file that isn't a list,
    /// [`ListError::Save`], [`ListError::NoAddress`] or [`ListError::NoSuchList`].
    pub fn refresh(
        &mut self,
        id: &str,
        now: u64,
        download: impl FnOnce(&str) -> Result<String, FetchError>,
    ) -> Result<ListFacts, ListError> {
        let list = self.get(id).ok_or(ListError::NoSuchList)?;
        let url = list.url.clone().ok_or(ListError::NoAddress)?;
        let site = list.site;
        let result = download(&url).map_err(ListError::from).and_then(|text| {
            let facts = if site { ListFacts::of_sites(&text) } else { ListFacts::of(&text) };
            if facts.rules == 0 {
                return Err(ListError::NoRules);
            }
            if let Some(file) = self.text_file(id) {
                write_replacing(&file, text.as_bytes()).map_err(|_| ListError::Save)?;
            }
            Ok(facts)
        });
        let Some(list) = self.lists.iter_mut().find(|l| l.id == id) else { return Err(ListError::NoSuchList) };
        match &result {
            Ok(facts) => {
                // The lists Sofa names itself keep their names; another list is called what it calls itself.
                if !defaults().iter().any(|d| d.id == id)
                    && let Some(title) = &facts.title
                {
                    list.name.clone_from(title);
                }
                list.rules = facts.rules;
                list.updated = now;
                list.error = None;
                list.expires_hours = facts.expires_hours;
            }
            Err(error) => list.error = Some(error.code()),
        }
        self.save_or_warn();
        result
    }

    /// The lists automatic updates should download again at `now` (ad lists and Site filters): on, with an address,
    /// and due
    /// ([`FilterList::is_due`]). Empty when the lists were looked at less than [`CHECK_EVERY_MS`] ago; otherwise
    /// `now` is noted as the latest look.
    pub fn take_due(&mut self, installed: u64, now: u64) -> Vec<String> {
        if now.saturating_sub(self.last_check) < CHECK_EVERY_MS {
            return Vec::new();
        }
        self.last_check = now;
        self.save_or_warn();
        self.lists
            .iter()
            .filter(|l| l.enabled && l.url.is_some() && l.is_due(installed, now))
            .map(|l| l.id.clone())
            .collect()
    }

    /// Writes the list of lists.
    ///
    /// # Errors
    ///
    /// [`ListError::Save`].
    pub fn save(&self) -> Result<(), ListError> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let text = json!({ "lists": lists_to_json(&self.lists), "last_auto_check": self.last_check }).to_string();
        write_file(&dir.join(STORE_FILE), text.as_bytes()).map_err(|_| ListError::Save)
    }

    fn save_or_warn(&self) {
        if self.save().is_err() {
            eprintln!("sofa-tv-browser: the filter lists' settings could not be written; they hold until Sofa ends");
        }
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_replacing(path, bytes)
}

fn base36(mut n: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        // `n % 36` is below 36, so it indexes DIGITS and fits a usize.
        out.push(DIGITS[usize::try_from(n % 36).unwrap_or(0)]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * HOUR_MS;

    /// A folder of its own for one test, removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sofa-lists-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn store(&self) -> ListStore {
            ListStore::open(Some(self.0.clone()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const RULES: &str = "[Adblock Plus 2.0]\n! Title: Test <b>list</b>\n! Expires: 2 days (update frequency)\n||ads.example^\n/banner/*\n##.ad-box\nexample.com##.sponsor\n##+js(nope)\n";

    #[test]
    fn every_copy_starts_with_the_two_built_in_lists_on_and_the_stronger_two_off() {
        let lists = defaults();
        let ids: Vec<&str> = lists.iter().filter(|l| !l.site).map(|l| l.id.as_str()).collect();
        assert_eq!(ids, [STEVENBLACK, POPUPS, EASYLIST, EASYPRIVACY]);
        assert!(lists[0].enabled && lists[0].is_bundled() && lists[1].enabled && lists[1].is_bundled());
        assert!(!lists[2].enabled && !lists[2].is_bundled() && lists[2].is_stronger());
        assert!(!stronger_on(&lists) && !stronger_chosen(&lists));
        assert!(lists.iter().all(|l| l.url.as_deref().is_some_and(|u| u.starts_with("https://"))));
    }

    #[test]
    fn the_list_of_lists_reads_back_as_written_in_the_shared_shape() {
        let mut lists = defaults();
        lists[2].enabled = true;
        lists[2].rules = 92_591;
        lists[2].updated = 1_795_000_000_000;
        lists[2].expires_hours = 96;
        lists[3].error = Some("timed-out".to_owned());
        let json = lists_to_json(&lists);
        assert_eq!(lists_from_json(&json), lists);
        // The names of the keys are the ones Sofa on Android writes.
        let first = &json[0];
        assert_eq!(first["id"], "stevenblack");
        assert_eq!(first["asset"], "blocklist-hosts.txt.gz");
        assert_eq!(first["enabled"], true);
        assert_eq!(json[2]["expires"], 96);
        assert!(first.get("error").is_none() && first.get("site").is_none());
    }

    #[test]
    fn damaged_entries_are_dropped_and_odd_values_cleaned() {
        let json: Value = serde_json::from_str(
            r#"[{"id":"../../etc","name":"x"}, 7, {"name":"no id"},
                {"id":"u1","name":"A\u0007 <i>name</i>\nwith a line","url":"https://lists.example/a.txt","rules":-4},
                {"id":"u1","name":"twice"}]"#,
        )
        .expect("valid JSON");
        let lists = lists_from_json(&json);
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].id, "u1");
        assert_eq!(lists[0].name, "A iname/iwith a line");
        assert_eq!(lists[0].rules, 0);
        assert!(lists[0].enabled);
        assert!(lists_from_json(&Value::Null).is_empty());
    }

    #[test]
    fn missing_lists_are_added_and_one_added_by_a_known_address_becomes_that_list() {
        let mut custom = FilterList::new("u123", "easylist.to", EASYLIST_URL);
        custom.rules = 5;
        let (lists, renamed) = complete(vec![custom]);
        assert_eq!(renamed, [("u123".to_owned(), EASYLIST.to_owned())]);
        let easylist = lists.iter().find(|l| l.id == EASYLIST).expect("EasyList");
        assert_eq!((easylist.name.as_str(), easylist.rules, easylist.enabled), ("EasyList", 5, true));
        assert_eq!(lists.len(), defaults().len());
        // Complete already: nothing changes.
        let (again, renamed) = complete(lists.clone());
        assert_eq!(again, lists);
        assert!(renamed.is_empty());
    }

    #[test]
    fn a_list_is_due_after_what_it_asks_for_within_a_day_and_a_week() {
        let mut list = FilterList::new("u1", "x", "https://lists.example/a.txt");
        list.updated = 10 * DAY;
        assert_eq!(list.refresh_hours(), 96);
        assert!(!list.is_due(0, 13 * DAY));
        assert!(list.is_due(0, 14 * DAY));
        list.expires_hours = 1;
        assert_eq!(list.refresh_hours(), 24);
        list.expires_hours = 30 * 24;
        assert_eq!(list.refresh_hours(), 7 * 24);
        list.expires_hours = 24;
        list.rules = 250_000;
        assert_eq!(list.refresh_hours(), 3 * 24);
        // A list never downloaded is due at once.
        list.updated = 0;
        assert!(list.is_due(0, 4 * DAY));
    }

    #[test]
    fn a_built_in_copy_dates_from_when_sofa_was_installed() {
        let list = defaults().remove(0);
        assert!(!list.is_due(10 * DAY, 13 * DAY));
        assert!(list.is_due(10 * DAY, 14 * DAY));
        // Another list has no built-in copy to date.
        let other = FilterList::new("u1", "x", "https://lists.example/a.txt");
        assert!(other.is_due(10 * DAY, 11 * DAY));
    }

    #[test]
    fn stronger_is_on_only_with_both_lists_and_chosen_once_one_was_tried() {
        let mut lists = defaults();
        lists[2].enabled = true;
        assert!(!stronger_on(&lists));
        assert!(stronger_chosen(&lists));
        lists[3].enabled = true;
        assert!(stronger_on(&lists));
        let mut lists = defaults();
        lists[3].error = Some("timed-out".to_owned());
        assert!(stronger_chosen(&lists));
        assert!(!stronger_on(&[]));
    }

    #[test]
    fn hosts_files_and_rule_lists_are_told_apart() {
        assert_eq!(ListFormat::of("# comment\n0.0.0.0 ads.example\n127.0.0.1 localhost\n"), ListFormat::Hosts);
        assert_eq!(ListFormat::of("# Title: x\nads.example\ntracker.example # why\n"), ListFormat::Hosts);
        assert_eq!(ListFormat::of(BUNDLED[0].text()), ListFormat::Hosts);
        assert_eq!(ListFormat::of(BUNDLED[1].text()), ListFormat::Hosts);
        assert_eq!(ListFormat::of(RULES), ListFormat::Rules);
        assert_eq!(ListFormat::of("! comment\n||ads.example^\n"), ListFormat::Rules);
        assert_eq!(ListFormat::of("ads.example\n/banner/\n"), ListFormat::Rules);
        assert_eq!(ListFormat::of("example.com##.ad\n"), ListFormat::Rules);
        // A page of words is no hosts file.
        assert_eq!(ListFormat::of("<html>\n<body>Not found</body>\n"), ListFormat::Rules);
    }

    #[test]
    fn a_lists_header_and_rules_are_read() {
        let facts = ListFacts::of(RULES);
        assert_eq!(facts.format, ListFormat::Rules);
        assert_eq!(facts.title.as_deref(), Some("Test blist/b"));
        assert_eq!(facts.expires_hours, 48);
        // Two network rules and two hiding rules; the scriptlet isn't one Sofa uses.
        assert_eq!(facts.rules, 4);
        let hosts = ListFacts::of("# Title: nope\n0.0.0.0 a.example\n0.0.0.0 b.example\n0.0.0.0 localhost\n");
        assert_eq!((hosts.format, hosts.rules, hosts.title, hosts.expires_hours), (ListFormat::Hosts, 2, None, 0));
        assert_eq!(ListFacts::of("").rules, 0);
    }

    #[test]
    fn a_new_store_holds_the_default_lists_and_the_built_in_texts() {
        let folder = Folder::new("new");
        let store = folder.store();
        assert_eq!(store.lists(), defaults());
        let texts = store.texts();
        assert_eq!(texts.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), [STEVENBLACK, POPUPS]);
        assert!(texts.iter().all(|t| t.format == ListFormat::Hosts && matches!(t.text, Cow::Borrowed(_))));
        assert!(store.has_text(STEVENBLACK) && !store.is_downloaded(STEVENBLACK) && !store.has_text(EASYLIST));
        // Nothing is written until something changes.
        assert!(!folder.0.exists());
    }

    #[test]
    fn a_download_is_kept_and_read_again_at_the_next_start() -> Result<(), ListError> {
        let folder = Folder::new("refresh");
        let mut store = folder.store();
        store.set_enabled(EASYLIST, true)?;
        let facts = store.refresh(EASYLIST, 5 * DAY, |url| {
            assert_eq!(url, EASYLIST_URL);
            Ok(RULES.to_owned())
        })?;
        assert_eq!(facts.rules, 4);
        let store = folder.store();
        let list = store.get(EASYLIST).expect("EasyList");
        // Sofa's own name for the list stays; the rest comes from the text.
        assert_eq!((list.name.as_str(), list.rules, list.updated, list.expires_hours), ("EasyList", 4, 5 * DAY, 48));
        assert!(list.enabled && list.error.is_none());
        let texts = store.texts();
        assert_eq!(texts.len(), 3);
        assert_eq!((texts[2].id.as_str(), texts[2].format, &*texts[2].text), (EASYLIST, ListFormat::Rules, RULES));
        Ok(())
    }

    #[test]
    fn a_failed_download_keeps_the_old_text_and_says_why() -> Result<(), ListError> {
        let folder = Folder::new("failed");
        let mut store = folder.store();
        let id = store.add("https://lists.example/mine.txt", 1_000)?;
        store.refresh(&id, 2_000, |_| Ok("||one.example^\n".to_owned()))?;
        let failed = store.refresh(&id, 3_000, |_| Err(FetchError::TimedOut));
        assert_eq!(failed, Err(ListError::Fetch(FetchError::TimedOut)));
        let not_a_list = store.refresh(&id, 4_000, |_| Ok("<html><body>Sign in</body></html>".to_owned()));
        assert_eq!(not_a_list, Err(ListError::NoRules));
        let store = folder.store();
        let list = store.get(&id).expect("the added list");
        assert_eq!((list.updated, list.rules, list.error.as_deref()), (2_000, 1, Some("no-rules")));
        assert_eq!(&*store.texts()[2].text, "||one.example^\n");
        assert_eq!(ListError::from_code("no-rules"), ListError::NoRules);
        assert_eq!(ListError::from_code("timed-out"), ListError::Fetch(FetchError::TimedOut));
        assert_eq!(ListError::from_code("<script>"), ListError::Fetch(FetchError::Other));
        let all = [
            ListError::NoRules,
            ListError::Save,
            ListError::AlreadyAdded,
            ListError::TooMany,
            ListError::NoAddress,
            ListError::NoSuchList,
            ListError::Fetch(FetchError::Blocked("bad.example".to_owned())),
        ];
        for error in all {
            assert_eq!(ListError::from_code(&error.code()), error);
        }
        Ok(())
    }

    #[test]
    fn an_added_list_takes_its_own_title_and_can_be_removed_with_its_file() -> Result<(), ListError> {
        let folder = Folder::new("add");
        let mut store = folder.store();
        let id = store.add("https://lists.example/mine.txt", 1_000)?;
        assert_eq!(store.get(&id).map(|l| l.name.as_str()), Some("lists.example"));
        assert_eq!(store.add("https://lists.example/mine.txt", 1_001), Err(ListError::AlreadyAdded));
        let second = store.add("https://lists.example/other.txt", 1_000)?;
        assert_ne!(id, second);
        store.refresh(&id, 2_000, |_| Ok(RULES.to_owned()))?;
        assert_eq!(store.get(&id).map(|l| l.name.as_str()), Some("Test blist/b"));
        assert!(store.is_downloaded(&id));
        store.remove(&id)?;
        assert!(store.get(&id).is_none() && !folder.0.join(format!("{id}.txt")).exists());
        // The lists every copy has can't be removed.
        assert_eq!(store.remove(EASYLIST), Err(ListError::NoSuchList));
        assert_eq!(store.remove(STEVENBLACK), Err(ListError::NoSuchList));
        assert_eq!(folder.store().lists().len(), defaults().len() + 1);
        Ok(())
    }

    #[test]
    fn a_built_in_list_goes_back_to_the_copy_that_came_with_sofa() -> Result<(), ListError> {
        let folder = Folder::new("reset");
        let mut store = folder.store();
        store.refresh(POPUPS, 9_000, |_| Ok("only.example\n".to_owned()))?;
        assert_eq!(&*store.texts()[1].text, "only.example\n");
        store.reset_to_bundled(POPUPS)?;
        assert_eq!(store.get(POPUPS).map(|l| l.updated), Some(0));
        assert_eq!(&*store.texts()[1].text, BUNDLED[1].text());
        assert_eq!(store.reset_to_bundled(EASYLIST), Err(ListError::NoSuchList));
        Ok(())
    }

    #[test]
    fn automatic_updates_look_every_few_hours_and_take_only_lists_that_are_on_and_due() -> Result<(), ListError> {
        let folder = Folder::new("due");
        let mut store = folder.store();
        let installed = 100 * DAY;
        // Fresh from the install: nothing due.
        assert!(store.take_due(installed, installed + DAY).is_empty());
        // Too soon to look again, whatever is due.
        assert!(store.take_due(installed, installed + DAY + HOUR_MS).is_empty());
        // Four days on: the two built-in lists (the stronger two are off).
        assert_eq!(store.take_due(installed, installed + 5 * DAY), [STEVENBLACK, POPUPS]);
        store.set_enabled(EASYLIST, true)?;
        store.refresh(STEVENBLACK, installed + 5 * DAY, |_| Ok("a.example\n".to_owned()))?;
        // EasyList was never downloaded: due. StevenBlack was just refreshed: not due.
        assert_eq!(store.take_due(installed, installed + 6 * DAY), [POPUPS, EASYLIST]);
        // The time of the last look is kept across starts.
        assert!(folder.store().take_due(installed, installed + 6 * DAY + HOUR_MS).is_empty());
        Ok(())
    }

    #[test]
    fn an_upgrade_gets_the_site_filters_off_and_an_ad_list_with_the_same_address_stays_an_ad_list() {
        let mut old = FilterList::new("u9", "raw.githubusercontent.com", site_filters::ADULT_URL);
        old.rules = 3;
        let (lists, renamed) = complete(vec![old.clone()]);
        assert!(renamed.is_empty());
        assert_eq!(lists.iter().find(|l| l.id == "u9"), Some(&old));
        let adult = lists.iter().find(|l| l.id == site_filters::ADULT).expect("the category");
        assert!(adult.site && !adult.enabled);
        // Read back from the shared shape: the flag is written only for site lists.
        let json = lists_to_json(&lists);
        assert_eq!(lists_from_json(&json), lists);
        assert!(json.as_array().is_some_and(|a| a.iter().filter(|l| l.get("site").is_some()).count() == 4));
    }

    #[test]
    fn site_lists_count_their_sites_stay_apart_from_ad_lists_and_are_kept_up_to_date() -> Result<(), ListError> {
        let folder = Folder::new("sites");
        let mut store = folder.store();
        let ad = store.add("https://lists.example/both.txt", 1_000)?;
        let site = store.add_site("https://lists.example/both.txt", 1_001)?;
        assert_ne!(ad, site);
        assert_eq!(store.add_site("https://lists.example/both.txt", 1_002), Err(ListError::AlreadyAdded));
        let text = "! Title: Casinos\ncasino.example\n0.0.0.0 bets.example\n||poker.example^\n/banner/*\n";
        let facts = store.refresh(&site, 2_000, |_| Ok(text.to_owned()))?;
        assert_eq!((facts.rules, facts.title.as_deref()), (3, Some("Casinos")));
        assert_eq!(store.get(&site).map(|l| l.name.as_str()), Some("Casinos"));
        // A file naming no whole domain is no site list.
        assert_eq!(store.refresh(&site, 3_000, |_| Ok("/banner/*\n".to_owned())), Err(ListError::NoRules));
        // Site lists are not ad lists: they don't count as rules and aren't compiled with ads.
        store.set_enabled(&ad, false)?;
        assert_eq!(rules_in_use(store.lists()), 0);
        assert!(store.texts().iter().all(|t| t.id != site));
        let sites = store.site_texts();
        assert_eq!(sites.len(), 1);
        assert_eq!((sites[0].0.id.as_str(), sites[0].1.as_str()), (site.as_str(), "Casinos"));
        assert!(store.sites_on());
        // A category that is on and was never downloaded is due for automatic updates, as ad lists are.
        store.set_enabled(site_filters::DRUGS, true)?;
        let due = store.take_due(0, 30 * DAY);
        assert!(due.contains(&site_filters::DRUGS.to_owned()) && due.contains(&site));
        // Categories keep their names and can't be removed.
        store.refresh(site_filters::DRUGS, 31 * DAY, |_| Ok("! Title: Drugs list\npills.example\n".to_owned()))?;
        assert_eq!(store.get(site_filters::DRUGS).map(|l| l.name.as_str()), Some("Blocklist Project"));
        assert_eq!(store.remove(site_filters::DRUGS), Err(ListError::NoSuchList));
        Ok(())
    }

    #[test]
    fn a_list_pointed_elsewhere_keeps_its_copy_until_a_download_from_there_works() -> Result<(), ListError> {
        let folder = Folder::new("gambling");
        let mut store = folder.store();
        let id = site_filters::GAMBLING;
        store.set_enabled(id, true)?;
        store.refresh(id, 1_000, |_| Ok("bet.example\n".to_owned()))?;
        let before = store.get(id).cloned().expect("gambling");
        store.set_url(id, site_filters::GAMBLING_URLS[2])?;
        let failed = store.refresh(id, 2_000, |url| {
            assert_eq!(url, site_filters::GAMBLING_URLS[2]);
            Err(FetchError::TimedOut)
        });
        assert!(failed.is_err());
        store.restore(id, before.url.clone(), before.enabled, before.error.clone())?;
        let after = folder.store();
        let list = after.get(id).expect("gambling");
        assert_eq!(
            (list.url.as_deref(), list.enabled, list.error.as_deref()),
            (Some(site_filters::GAMBLING_URLS[1]), true, None)
        );
        assert_eq!(&*after.site_texts()[0].0.text, "bet.example\n");
        Ok(())
    }

    #[test]
    fn ids_name_files_and_nothing_else() {
        assert!(is_id("u1abc") && is_id("hagezi-popups"));
        assert!(!is_id("") && !is_id("../x") && !is_id("A") && !is_id("a.b") && !is_id(&"a".repeat(41)));
        assert_eq!(base36(0), "0");
        assert_eq!(base36(35), "z");
        assert_eq!(base36(36), "10");
        assert!(is_id(&format!("u{}", base36(u64::MAX))));
    }
}
