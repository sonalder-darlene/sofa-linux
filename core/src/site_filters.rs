//! Site filters: whole sites blocked by category (adult sites, gambling, unsafe sites, drugs) or by lists of the
//! user's own, whether ad blocking is on or not, every way in: pages, their parts, links, redirects, and what Sofa
//! fetches itself.
//!
//! The lists are kept in the same store as the ad lists ([`crate::filter_lists`], marked `"site": true`) and
//! downloaded the same way, but only their whole domains count: a domain blocks itself and every domain under it.
//! Each domain is kept as a 64-bit hash in one sorted array, so even the largest gambling list (over 600,000
//! domains) takes about 5 MB.
//!
//! A site the user lets through from the block screen ("Allow this site") is kept by its registrable domain, so
//! allowing `www.example.com` allows all of `example.com`. One allowed in private browsing is kept in memory only,
//! until private browsing ends.

use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use url::Url;

use crate::filter_lists::FilterList;
use crate::settings::write_replacing;
use crate::shared_file;
use crate::sites;

/// Adult sites (HaGeZi NSFW).
pub const ADULT: &str = "site-adult";
/// Gambling (HaGeZi Gambling, in three sizes).
pub const GAMBLING: &str = "site-gambling";
/// Unsafe sites: fake download sites and malware (FMHY Basic).
pub const UNSAFE: &str = "site-unsafe";
/// Drugs (the Block List Project's list).
pub const DRUGS: &str = "site-drugs";
/// The categories, in the order Settings shows them: Drugs last, since its list also blocks some medicine sites.
pub const CATEGORIES: [&str; 4] = [ADULT, GAMBLING, UNSAFE, DRUGS];

pub(crate) const ADULT_URL: &str =
    "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/nsfw-onlydomains.txt";
/// The gambling list's three sizes, smallest first: popular sites, more sites (the one a category starts with),
/// all known sites.
pub const GAMBLING_URLS: [&str; 3] = [
    "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/gambling.mini-onlydomains.txt",
    "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/gambling.medium-onlydomains.txt",
    "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/gambling-onlydomains.txt",
];
pub(crate) const UNSAFE_URL: &str =
    "https://raw.githubusercontent.com/fmhy/FMHYFilterlist/main/filterlist-basic-domains.txt";
pub(crate) const DRUGS_URL: &str = "https://blocklistproject.github.io/Lists/alt-version/drugs-nl.txt";

/// How long a request waits for the lists while they are read at start, at most, when a list was on when Sofa last
/// ran. Reading them takes a fraction of a second; until then, a page opened at once (from another app, at start)
/// must not slip through.
pub const START_WAIT: Duration = Duration::from_secs(10);

/// The most sites a user can allow.
const MAX_ALLOWED: usize = 10_000;

/// The categories as every copy of Sofa has them: off, each with the list it downloads when switched on.
pub(crate) fn categories() -> Vec<FilterList> {
    let category = |id: &str, name: &str, url: &str| FilterList {
        id: id.to_owned(),
        name: name.to_owned(),
        url: Some(url.to_owned()),
        asset: None,
        enabled: false,
        rules: 0,
        updated: 0,
        error: None,
        expires_hours: 0,
        site: true,
    };
    vec![
        category(ADULT, "HaGeZi NSFW", ADULT_URL),
        category(GAMBLING, "HaGeZi Gambling", GAMBLING_URLS[1]),
        category(UNSAFE, "FMHY", UNSAFE_URL),
        category(DRUGS, "Blocklist Project", DRUGS_URL),
    ]
}

/// Whether `id` is one of the four categories (not a list the user added).
#[must_use]
pub fn is_category(id: &str) -> bool {
    CATEGORIES.contains(&id)
}

/// What a category is called in Settings and on the block screen.
#[must_use]
pub fn category_name(id: &str) -> Option<&'static str> {
    match id {
        ADULT => Some("Adult sites"),
        GAMBLING => Some("Gambling"),
        UNSAFE => Some("Unsafe sites"),
        DRUGS => Some("Drugs"),
        _ => None,
    }
}

/// What `list` is called where a site is blocked: its category, or the list's own name.
#[must_use]
pub fn list_name(list: &FilterList) -> String {
    category_name(&list.id).map_or_else(|| list.name.clone(), str::to_owned)
}

/// Which of the gambling list's sizes `url` is (0 popular, 1 more, 2 all), if any.
#[must_use]
pub fn gambling_size(url: &str) -> Option<usize> {
    GAMBLING_URLS.iter().position(|u| *u == url)
}

/// The domain a line of a site list blocks: a bare domain, a hosts-file line pointing at a sink address, or a
/// `||domain^` rule; `None` for anything else (comments, rules about addresses or parts of pages, hiding rules).
/// A hosts line naming several domains gives the first; [`domains_of_line`] gives them all.
#[must_use]
pub fn domain_of_line(line: &str) -> Option<String> {
    domains_of_line(line).into_iter().next()
}

/// Every domain a line of a site list blocks (see [`domain_of_line`]).
#[must_use]
pub fn domains_of_line(raw: &str) -> Vec<String> {
    let line = raw.trim().trim_start_matches('\u{feff}');
    if line.is_empty() || line.starts_with('!') || line.starts_with('[') || is_hiding_rule(line) {
        return Vec::new();
    }
    // "#" starts a comment at the start of a line or after a space, as in hosts files.
    let line = match line.find('#') {
        Some(0) => return Vec::new(),
        Some(at) if line[..at].ends_with([' ', '\t']) => line[..at].trim_end(),
        _ => line,
    };
    if let Some(domain) = plain_domain(line) {
        return vec![domain];
    }
    let mut words = line.split_whitespace();
    if let Some(first) = words.next()
        && SINKS.contains(&first)
    {
        return words.filter_map(plain_domain).collect();
    }
    line.strip_prefix("||").and_then(|rest| rest.strip_suffix('^')).and_then(plain_domain).into_iter().collect()
}

const SINKS: [&str; 4] = ["0.0.0.0", "127.0.0.1", "::", "::1"];
const IGNORED_HOSTS: [&str; 6] =
    ["localhost", "localhost.localdomain", "local", "broadcasthost", "0.0.0.0", "127.0.0.1"];

/// Whether `line` hides parts of pages (`site##.ad`, `#@#`, `#?#`, `#$#`) rather than naming a domain.
fn is_hiding_rule(line: &str) -> bool {
    ["##", "#@#", "#?#", "#$#", "#%#"].iter().any(|mark| line.contains(mark))
}

/// `s` in lower case when it is a host name with at least one dot (`ads.example.com`, `x-1.cdn.test.`).
fn plain_domain(s: &str) -> Option<String> {
    let s = s.strip_suffix('.').unwrap_or(s);
    let bytes = s.as_bytes();
    let ok_end = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
    if bytes.len() < 3 || !ok_end(bytes.first()) || !ok_end(bytes.last()) || s.contains("..") || !s.contains('.') {
        return None;
    }
    if !bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) {
        return None;
    }
    let host = s.to_ascii_lowercase();
    (!IGNORED_HOSTS.contains(&host.as_str())).then_some(host)
}

/// FNV-1a, 64 bits: the same hash for the same name in every run, so nothing depends on a random seed.
fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The domains of one site list, as hashes: each blocks itself and every domain under it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteSet {
    hashes: Box<[u64]>,
}

impl SiteSet {
    /// Reads a list's text: every line that names a whole domain counts, the rest is left out. A web page served in
    /// place of a list (a sign-in or error page) gives an empty set.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let first = text.trim_start_matches('\u{feff}').trim_start();
        if first.starts_with('<') {
            return Self::default();
        }
        let mut hashes: Vec<u64> = text.lines().flat_map(domains_of_line).map(|d| fnv1a(&d)).collect();
        hashes.sort_unstable();
        hashes.dedup();
        Self { hashes: hashes.into_boxed_slice() }
    }

    /// How many domains the list names (each counted once).
    #[must_use]
    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    /// Whether the list names no domain at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    /// Whether `host` (lower case) or a domain above it is on the list. A bare top-level domain (`com`) never is.
    #[must_use]
    pub fn blocks(&self, host: &str) -> bool {
        if self.hashes.is_empty() {
            return false;
        }
        let mut name = host.trim_end_matches('.');
        loop {
            if self.hashes.binary_search(&fnv1a(name)).is_ok() {
                return true;
            }
            match name.split_once('.') {
                Some((_, rest)) if rest.contains('.') => name = rest,
                _ => return false,
            }
        }
    }
}

/// A site list ready to block: its id, the name the block screen says, and its domains.
#[derive(Debug, Clone)]
pub struct SiteList {
    /// The list's id in the store.
    pub id: String,
    /// What the block screen calls it ([`list_name`]).
    pub name: String,
    /// Its domains.
    pub sites: SiteSet,
}

/// Why a site is blocked, for the block screen: "`site` is on the `list` list in Site filters."
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    /// The site: the registrable domain of the address's host.
    pub site: String,
    /// The host of the address itself, as it was asked for.
    pub host: String,
    /// The list that names it ([`list_name`]).
    pub list: String,
}

/// The sites let through from the block screen, by registrable domain. Kept in a small text file, one domain per
/// line; those allowed in private browsing are kept in memory only.
#[derive(Debug, Default, Clone)]
pub struct SiteAllowlist {
    path: Option<PathBuf>,
    stored: BTreeSet<String>,
    // The same, as the file held them when last read or written (another Sofa process writes it too).
    on_disk: BTreeSet<String>,
    private: HashSet<String>,
}

impl SiteAllowlist {
    /// The sites kept at `path` (`None`: memory only). A missing or unreadable file gives none; lines that aren't a
    /// host name are dropped.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let text = path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let stored = parse_allowed(&text);
        Self { path, on_disk: stored.clone(), stored, private: HashSet::new() }
    }

    /// Takes in what another process wrote since the file was last read or written here ([`crate::shared_file`]).
    fn take_in_others(&mut self) {
        let Some(text) = self.path.as_deref().and_then(shared_file::read_now) else { return };
        let theirs = parse_allowed(&text);
        self.stored = shared_file::merge_set(&self.on_disk, &self.stored, theirs.clone());
        self.on_disk = theirs;
    }

    /// Whether the site `host` is on was let through.
    #[must_use]
    pub fn contains(&self, host: &str) -> bool {
        site_of_host(host).is_some_and(|site| self.private.contains(&site) || self.stored.contains(&site))
    }

    /// Lets the site `host` is on through: until private browsing ends when `private`, else for good. Returns the
    /// site.
    ///
    /// # Errors
    ///
    /// The file can't be written; the site is let through all the same until Sofa ends.
    pub fn allow(&mut self, host: &str, private: bool) -> io::Result<Option<String>> {
        let Some(site) = site_of_host(host) else { return Ok(None) };
        if private {
            self.private.insert(site.clone());
            return Ok(Some(site));
        }
        self.take_in_others();
        if self.stored.len() < MAX_ALLOWED && self.stored.insert(site.clone()) {
            self.save()?;
        }
        Ok(Some(site))
    }

    /// Lets the sites of all `hosts` through for good, writing the file once (a restored backup can name thousands).
    /// Returns how many sites were added.
    ///
    /// # Errors
    ///
    /// The file can't be written; the sites are let through all the same until Sofa ends.
    pub fn allow_all<'a>(&mut self, hosts: impl IntoIterator<Item = &'a str>) -> io::Result<usize> {
        self.take_in_others();
        let before = self.stored.len();
        for site in hosts.into_iter().filter_map(site_of_host) {
            if self.stored.len() >= MAX_ALLOWED {
                break;
            }
            self.stored.insert(site);
        }
        let added = self.stored.len() - before;
        if added > 0 {
            self.save()?;
        }
        Ok(added)
    }

    /// Blocks `site` (as [`SiteAllowlist::stored`] gives it) again. False when it wasn't allowed.
    ///
    /// # Errors
    ///
    /// The file can't be written; the site is blocked all the same until Sofa ends.
    pub fn remove(&mut self, site: &str) -> io::Result<bool> {
        self.take_in_others();
        if !self.stored.remove(site) {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Private browsing began or ended: the sites it let through are blocked again.
    pub fn forget_private(&mut self) {
        self.private.clear();
    }

    /// The stored sites, A to Z; private browsing's are never among them.
    pub fn stored(&self) -> impl Iterator<Item = &str> {
        self.stored.iter().map(String::as_str)
    }

    fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut text = String::new();
        for site in &self.stored {
            text.push_str(site);
            text.push('\n');
        }
        write_replacing(path, text.as_bytes())?;
        self.on_disk.clone_from(&self.stored);
        Ok(())
    }
}

/// The sites a file of allowed sites names, at most [`MAX_ALLOWED`].
fn parse_allowed(text: &str) -> BTreeSet<String> {
    text.lines().filter_map(site_of_line).take(MAX_ALLOWED).collect()
}

/// The registrable domain of `host`, in lower case.
fn site_of_host(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.contains(['/', ' ', '#']) {
        return None;
    }
    // Brackets make an IPv6 address read as a host.
    let address = if host.contains(':') && !host.starts_with('[') {
        format!("http://[{host}]/")
    } else {
        format!("http://{host}/")
    };
    sites::registrable_domain(&address)
}

/// A stored line: a site written by Sofa (or by hand), checked again.
fn site_of_line(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    site_of_host(line).filter(|site| site == line)
}

/// The host of `url` as a site list is asked about it: lower case, without a trailing dot; `None` for an address
/// without one (and for anything not on the web: `data:`, `blob:`, Sofa's own schemes).
fn host_of(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https" | "ws" | "wss") {
        return None;
    }
    let host = match parsed.host()? {
        url::Host::Domain(d) => d.trim_end_matches('.').to_ascii_lowercase(),
        url::Host::Ipv4(ip) => ip.to_string(),
        url::Host::Ipv6(ip) => ip.to_string(),
    };
    (!host.is_empty()).then_some(host)
}

/// The addresses an HLS playlist (`#EXTM3U`) leads to: its address lines (variant playlists, segments) and the
/// `URI="…"` of its tags (renditions, keys, init segments), resolved against `base`, the playlist's own address
/// after redirects. Empty for anything that isn't a playlist. At most `max` addresses, the first ones.
#[must_use]
pub fn playlist_addresses(body: &str, base: &str, max: usize) -> Vec<String> {
    let body = body.trim_start_matches('\u{feff}');
    if !body.trim_start().starts_with("#EXTM3U") {
        return Vec::new();
    }
    let Ok(base) = Url::parse(base) else { return Vec::new() };
    let mut found: Vec<String> = Vec::new();
    for line in body.lines().map(str::trim) {
        let mut add = |reference: &str| {
            if let Ok(url) = base.join(reference)
                && !found.iter().any(|f| f == url.as_str())
            {
                found.push(url.into());
            }
        };
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('#') {
            add(line);
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("URI=\"") {
            let after = &rest[at + 5..];
            let Some(end) = after.find('"') else { break };
            add(&after[..end]);
            rest = &after[end + 1..];
        }
    }
    found.truncate(max);
    found
}

/// Site filters at work: the lists that are on, the sites let through, for every profile and every thread.
#[derive(Debug, Default)]
pub struct SiteFilter {
    // None until the lists are first read.
    lists: RwLock<Option<Vec<SiteList>>>,
    allowlist: RwLock<SiteAllowlist>,
    // Whether requests wait for the lists: from [`SiteFilter::loading`] until they are in or the wait ran out.
    waits: AtomicBool,
    compiled: (Mutex<()>, Condvar),
}

impl SiteFilter {
    /// Site filters with no lists yet and no site allowed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts `allowlist` in place of the sites allowed so far (Sofa reads its file at start).
    pub fn set_allowlist(&self, allowlist: SiteAllowlist) {
        *self.allowlist_mut() = allowlist;
    }

    /// A site list was on when Sofa last ran, and the lists are being read on another thread: until they are in, an
    /// address asked about waits for them (at most [`START_WAIT`], once).
    pub fn loading(&self) {
        self.waits.store(true, Ordering::Relaxed);
    }

    /// Puts `lists` in use, in place of the ones before. Requests made after this follow them.
    pub fn publish(&self, lists: Vec<SiteList>) {
        let old = self.lists.write().unwrap_or_else(PoisonError::into_inner).replace(lists);
        drop(old);
        // Under the lock, so an address that just found no lists is already waiting and gets woken.
        let _lock = self.compiled.0.lock().unwrap_or_else(PoisonError::into_inner);
        self.compiled.1.notify_all();
    }

    /// Whether any site list is on (and read): only then is it worth looking where an address leads.
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.lists().as_ref().is_some_and(|lists| lists.iter().any(|l| !l.sites.is_empty()))
    }

    /// Why the site at `url` is blocked, or `None`: no list that is on names it, or the user let it through. Asked
    /// for every request of every page, from any thread.
    #[must_use]
    pub fn listed(&self, url: &str) -> Option<Blocked> {
        let host = host_of(url)?;
        let list = {
            let lists = self.lists();
            lists.as_ref()?.iter().find(|l| l.sites.blocks(&host))?.name.clone()
        };
        if self.allowlist().contains(&host) {
            return None;
        }
        let site = site_of_host(&host).unwrap_or_else(|| host.clone());
        Some(Blocked { site, host, list })
    }

    /// The first of `urls` Site filters block, with why.
    #[must_use]
    pub fn first_listed<'a>(&self, urls: impl IntoIterator<Item = &'a str>) -> Option<(&'a str, Blocked)> {
        urls.into_iter().find_map(|url| self.listed(url).map(|blocked| (url, blocked)))
    }

    /// Lets the site of `url` through, until private browsing ends when `private`. Returns the site, `None` for an
    /// address without a host.
    ///
    /// # Errors
    ///
    /// The file can't be written; the site is let through all the same until Sofa ends.
    pub fn allow(&self, url: &str, private: bool) -> io::Result<Option<String>> {
        let Some(host) = host_of(url) else { return Ok(None) };
        self.allowlist_mut().allow(&host, private)
    }

    /// Lets the sites of all `urls` through for good, with one write of the file. Returns how many sites were added.
    ///
    /// # Errors
    ///
    /// The file can't be written; the sites are let through all the same until Sofa ends.
    pub fn allow_all<'a>(&self, urls: impl IntoIterator<Item = &'a str>) -> io::Result<usize> {
        let hosts: Vec<String> = urls.into_iter().filter_map(host_of).collect();
        self.allowlist_mut().allow_all(hosts.iter().map(String::as_str))
    }

    /// Blocks `site` (as [`SiteFilter::allowed_sites`] gives it) again. False when it wasn't allowed.
    ///
    /// # Errors
    ///
    /// The file can't be written; the site is blocked all the same until Sofa ends.
    pub fn block_again(&self, site: &str) -> io::Result<bool> {
        self.allowlist_mut().remove(site)
    }

    /// The sites stored as let through, A to Z.
    #[must_use]
    pub fn allowed_sites(&self) -> Vec<String> {
        self.allowlist().stored().map(str::to_owned).collect()
    }

    /// Private browsing began or ended: the sites it let through are blocked again.
    pub fn forget_private(&self) {
        self.allowlist_mut().forget_private();
    }

    // Swapped whole, or changed by one insert or remove: a lock poisoned by a panic elsewhere is used as it is.
    fn allowlist(&self) -> RwLockReadGuard<'_, SiteAllowlist> {
        self.allowlist.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn allowlist_mut(&self) -> RwLockWriteGuard<'_, SiteAllowlist> {
        self.allowlist.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self) -> RwLockReadGuard<'_, Option<Vec<SiteList>>> {
        self.lists.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lists in use; while the first ones are being read ([`SiteFilter::loading`]), waits for them.
    fn lists(&self) -> RwLockReadGuard<'_, Option<Vec<SiteList>>> {
        let lists = self.read();
        if lists.is_some() || !self.waits.load(Ordering::Relaxed) {
            return lists;
        }
        drop(lists);
        let lock = self.compiled.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lock, wait) = self
            .compiled
            .1
            .wait_timeout_while(lock, START_WAIT, |()| self.read().is_none())
            .unwrap_or_else(PoisonError::into_inner);
        if wait.timed_out() && self.waits.swap(false, Ordering::Relaxed) {
            eprintln!("sofa-tv-browser: the site filters are still being read; sites pass until they are in");
        }
        self.read()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(lists: &[(&str, &str, &str)]) -> SiteFilter {
        let filter = SiteFilter::new();
        filter.publish(
            lists
                .iter()
                .map(|(id, name, text)| SiteList {
                    id: (*id).to_owned(),
                    name: (*name).to_owned(),
                    sites: SiteSet::parse(text),
                })
                .collect(),
        );
        filter
    }

    fn temp_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sofa-site-filters-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_list_keeps_whole_domains_from_every_way_lists_write_them() {
        let text = "\u{feff}# Title: test\n! comment\n[Adblock Plus 2.0]\ncasino.example\n0.0.0.0 bets.example # note\n\
                    127.0.0.1 a.example b.example\n||poker.example^\n||ads.example/banner^\nexample.org##.ad\n\
                    /banner/*\nlocalhost\n0.0.0.0 0.0.0.0\nCAPS.Example.\nnodot\nbad..example\n-x.example\n";
        let set = SiteSet::parse(text);
        for host in ["casino.example", "bets.example", "a.example", "b.example", "poker.example", "caps.example"] {
            assert!(set.blocks(host), "{host}");
        }
        assert!(!set.blocks("ads.example") && !set.blocks("example.org") && !set.blocks("localhost"));
        assert_eq!(set.len(), 6);
        // The same domain twice counts once.
        assert_eq!(SiteSet::parse("a.example\na.example\nA.example\n").len(), 1);
    }

    #[test]
    fn a_domain_blocks_what_is_under_it_but_never_a_bare_top_level_domain() {
        let set = SiteSet::parse("casino.example\nexample\n");
        assert!(set.blocks("casino.example") && set.blocks("www.casino.example") && set.blocks("a.b.casino.example."));
        assert!(!set.blocks("notcasino.example") && !set.blocks("example.com"));
        // "example" alone has no dot: it is not a domain a list can name.
        assert!(!set.blocks("other.example"));
    }

    #[test]
    fn a_page_served_instead_of_a_list_names_nothing() {
        assert!(SiteSet::parse("<!doctype html>\n<p>casino.example</p>\ncasino.example\n").is_empty());
        assert!(SiteSet::parse("").is_empty());
    }

    #[test]
    fn a_large_list_is_read_whole() {
        let text: String = (0..40_000).map(|i| format!("site{i}.example\n")).collect();
        let set = SiteSet::parse(&text);
        assert_eq!(set.len(), 40_000);
        assert!(set.blocks("site0.example") && set.blocks("www.site39999.example") && !set.blocks("site40000.example"));
    }

    #[test]
    fn listed_names_the_site_and_the_list_for_pages_and_their_parts() {
        let filter = filter(&[("site-gambling", "Gambling", "bet365.com\n"), ("u1", "My list", "casino.example\n")]);
        let blocked = filter.listed("https://www.bet365.com/en/").expect("listed");
        assert_eq!(
            (blocked.site.as_str(), blocked.host.as_str(), blocked.list.as_str()),
            ("bet365.com", "www.bet365.com", "Gambling")
        );
        assert_eq!(filter.listed("http://img.casino.example:8080/a.png").map(|b| b.list), Some("My list".to_owned()));
        assert_eq!(filter.listed("wss://casino.example/socket").map(|b| b.site), Some("casino.example".to_owned()));
        assert!(filter.listed("https://example.com/").is_none());
        // Not on the web: nothing to block.
        assert!(filter.listed("data:text/html,casino.example").is_none());
        assert!(filter.listed("sofa-standin:pixel.gif").is_none());
        assert!(filter.listed("not an address").is_none());
        let urls = ["https://ok.example/", "https://bet365.com/x", "https://casino.example/"];
        assert_eq!(filter.first_listed(urls).map(|(url, _)| url), Some("https://bet365.com/x"));
        assert!(filter.is_on());
    }

    #[test]
    fn nothing_is_blocked_without_lists_and_no_list_means_off() {
        let none = SiteFilter::new();
        assert!(none.listed("https://casino.example/").is_none() && !none.is_on());
        let empty = filter(&[("u1", "Empty", "# nothing\n")]);
        assert!(!empty.is_on());
    }

    #[test]
    fn an_allowed_site_passes_whole_and_private_allows_end_with_private_browsing() -> io::Result<()> {
        let filter = filter(&[("site-adult", "Adult sites", "example.co.uk\nother.example\n")]);
        assert_eq!(filter.allow("https://www.news.example.co.uk/a", false)?, Some("example.co.uk".to_owned()));
        assert!(filter.listed("https://video.example.co.uk/").is_none());
        assert_eq!(filter.allowed_sites(), ["example.co.uk"]);
        assert_eq!(filter.allow("https://other.example/", true)?, Some("other.example".to_owned()));
        assert!(filter.listed("https://other.example/").is_none());
        // Private browsing's allows are never listed as stored, and go when it ends.
        assert_eq!(filter.allowed_sites(), ["example.co.uk"]);
        filter.forget_private();
        assert!(filter.listed("https://other.example/").is_some());
        assert!(filter.block_again("example.co.uk")?);
        assert!(!filter.block_again("example.co.uk")?);
        assert!(filter.listed("https://video.example.co.uk/").is_some());
        assert_eq!(filter.allow("about:blank", false)?, None);
        Ok(())
    }

    #[test]
    fn many_sites_let_through_at_once_are_written_together() -> io::Result<()> {
        let path = temp_file("many");
        let filter = SiteFilter::new();
        filter.set_allowlist(SiteAllowlist::load(Some(path.clone())));
        let pages: Vec<String> = (0..5_000).map(|i| format!("https://a.site{i}.example/")).collect();
        let added =
            filter.allow_all(pages.iter().map(String::as_str).chain(["about:blank", "https://site1.example/"]))?;
        assert_eq!(added, 5_000);
        let read = SiteAllowlist::load(Some(path.clone()));
        assert_eq!(read.stored().count(), 5_000);
        assert!(read.contains("www.site4999.example"));
        std::fs::remove_file(&path)?;
        Ok(())
    }

    #[test]
    fn allowed_sites_are_kept_in_their_file_and_odd_lines_dropped() -> io::Result<()> {
        let path = temp_file("allowed");
        let mut list = SiteAllowlist::load(Some(path.clone()));
        list.allow("www.example.com", false)?;
        list.allow("192.168.1.1", false)?;
        list.allow("private.example", true)?;
        let text = std::fs::read_to_string(&path)?;
        assert_eq!(text, "192.168.1.1\nexample.com\n");
        std::fs::write(&path, format!("{text}# a comment\nWWW.Example.org\nnot a site\n../x\nexample.net\n"))?;
        let read = SiteAllowlist::load(Some(path.clone()));
        assert_eq!(read.stored().collect::<Vec<_>>(), ["192.168.1.1", "example.com", "example.net"]);
        assert!(read.contains("a.b.example.com") && !read.contains("private.example"));
        std::fs::remove_file(&path)?;
        Ok(())
    }

    #[test]
    fn two_processes_keep_each_others_allowed_sites() -> io::Result<()> {
        let path = temp_file("two");
        let mut browser = SiteAllowlist::load(Some(path.clone()));
        browser.allow("both.example", false)?;
        let mut app = SiteAllowlist::load(Some(path.clone()));
        app.allow("app.example", false)?;
        browser.allow("browser.example", false)?;
        // Blocked again in one window, it isn't let through again by the other's next write.
        browser.remove("app.example")?;
        app.allow("later.example", false)?;
        let read = SiteAllowlist::load(Some(path.clone()));
        assert_eq!(read.stored().collect::<Vec<_>>(), ["both.example", "browser.example", "later.example"]);
        std::fs::remove_file(&path)?;
        Ok(())
    }

    #[test]
    fn the_categories_are_site_lists_off_and_gambling_starts_at_the_recommended_size() {
        let lists = categories();
        assert_eq!(lists.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), CATEGORIES);
        assert!(
            lists.iter().all(|l| l.site && !l.enabled && l.url.as_deref().is_some_and(|u| u.starts_with("https://")))
        );
        assert_eq!(lists[1].url.as_deref().and_then(gambling_size), Some(1));
        assert_eq!(gambling_size(GAMBLING_URLS[2]), Some(2));
        assert_eq!(list_name(&lists[0]), "Adult sites");
        let mut own = lists[0].clone();
        own.id = "u1".to_owned();
        own.name = "My list".to_owned();
        assert_eq!(list_name(&own), "My list");
        assert!(is_category(DRUGS) && !is_category("u1"));
    }

    #[test]
    fn a_playlist_leads_to_its_variants_segments_keys_and_renditions() {
        let master = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",URI=\"audio/en.m3u8\"\n\
                      #EXT-X-STREAM-INF:BANDWIDTH=1\n720p.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2\nhttps://cdn.casino.example/1080p.m3u8\n\
                      #EXT-X-KEY:METHOD=AES-128,URI=\"/key\"\n#EXT-X-MAP:URI=\"init.mp4\"\n\n720p.m3u8\n";
        let found = playlist_addresses(master, "https://video.example/live/master.m3u8?t=1", 10);
        assert_eq!(
            found,
            [
                "https://video.example/live/audio/en.m3u8",
                "https://video.example/live/720p.m3u8",
                "https://cdn.casino.example/1080p.m3u8",
                "https://video.example/key",
                "https://video.example/live/init.mp4",
            ]
        );
        assert_eq!(playlist_addresses(master, "https://video.example/m.m3u8", 2).len(), 2);
        // Not a playlist: a video file's first bytes, a page.
        assert!(playlist_addresses("\u{0}\u{0}ftypisom", "https://video.example/a.mp4", 10).is_empty());
        assert!(playlist_addresses("<html>", "https://video.example/", 10).is_empty());
    }

    #[test]
    fn a_request_waits_for_the_first_lists_once_they_are_announced() {
        let filter = std::sync::Arc::new(SiteFilter::new());
        filter.loading();
        let later = std::sync::Arc::clone(&filter);
        let publisher = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            later.publish(vec![SiteList {
                id: "u1".to_owned(),
                name: "x".to_owned(),
                sites: SiteSet::parse("casino.example\n"),
            }]);
        });
        // Asked before the lists are in: the answer still follows them.
        assert!(filter.listed("https://casino.example/").is_some());
        assert!(publisher.join().is_ok());
    }
}
