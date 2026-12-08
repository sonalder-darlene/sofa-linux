//! Ad and tracker blocking with filter lists, through Brave's adblock-rust engine.
//!
//! Sofa carries two domain lists of its own (StevenBlack's hosts and HaGeZi's pop-up ad domains, the same two as on
//! Android, in `data/filters/`). Each line is one domain, and it blocks that domain and every domain under it. More
//! lists can be switched on or added ([`crate::filter_lists`]): EasyList and EasyPrivacy ("Stronger ad blocking")
//! and any list in hosts, Adblock Plus or uBlock Origin format. Those bring rules about addresses and kinds of
//! request, exceptions, and rules that hide what ads leave behind on a page.
//!
//! The lists that are on are compiled on a worker thread when Sofa starts and again when they change, and swapped in
//! whole. Starting doesn't wait for them, but a request asked about in the meantime does (at most [`READY_WAIT`]),
//! so even the first pages Sofa opens load without their ads.
//!
//! Domain lists and rule lists are compiled apart: the domains alone say where a window or a page may not go (the
//! pop-up rules), and a change to one kind doesn't hold a second copy of the other in memory. A request is asked of
//! both, and an exception in a rule list lets through what a domain list names.
//!
//! The engine only decides about the parts of a page: images, scripts, frames and the like. Where a page itself may
//! go is the pop-up rules' job, not this one. On a site where the user switched ad blocking off ([`AdAllowlist`]),
//! nothing its pages ask for is blocked and nothing on them is hidden.

use std::collections::HashSet;
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use adblock::Engine;
use adblock::lists::FilterSet;

use crate::ad_allowlist::AdAllowlist;
use crate::blocked::BlockedCounts;
use crate::filter_lists::{ListFormat, ListText};
use crate::requests::{Request, ResourceKind};

/// A filter list built into Sofa.
#[derive(Debug, Clone, Copy)]
pub struct BundledList {
    /// The id the list has on Android too.
    pub id: &'static str,
    /// What the list is called where its name is shown.
    pub name: &'static str,
    text: &'static str,
}

impl BundledList {
    /// The list's text: one domain per line, `#` comments. It is kept as plain text, so a refresh reads as a diff.
    #[must_use]
    pub const fn text(&self) -> &'static str {
        self.text
    }
}

/// The lists every copy of Sofa has, refreshed with `data/filters/update.sh` before a release.
pub const BUNDLED: &[BundledList] = &[
    BundledList {
        id: "stevenblack",
        name: "StevenBlack hosts",
        text: include_str!("../../data/filters/stevenblack-hosts.txt"),
    },
    BundledList {
        id: "hagezi-popups",
        name: "HaGeZi Pop-Up Ads",
        text: include_str!("../../data/filters/hagezi-popupads.txt"),
    },
];

/// How long a request asked about while the lists compile waits for them, at most. The engine asks on its UI thread,
/// so the window waits as well; usually the lists are in before the first page asks. Past it, Sofa stops waiting and
/// requests pass until the lists are in (a computer that slow is better off without the wait).
pub const READY_WAIT: Duration = Duration::from_secs(2);

/// The most class and id names of a page one question about hiding takes.
pub const MAX_NAMES: usize = 5000;
/// The longest selector a list may hide by.
const MAX_SELECTOR_CHARS: usize = 1000;

/// Element-hiding exceptions Sofa adds to the rule lists that are on. EasyList leaves site fixes to the blockers that
/// use it (uBlock Origin and AdGuard ship their own), so a few of its generic hiding rules hide a site's ad-blocker
/// bait: an empty element the site checks for, and when it finds it hidden, walls the page off or stops its videos.
///
/// Only element-hiding exceptions for named sites belong here (`domains#@#selector`): each un-hides a bait on its site
/// and the site's subdomains, never lets an ad or tracker request through, and changes nothing elsewhere.
const BUILT_IN_EXCEPTIONS: &str = "\
! A video site checks its \"ad_box\" bait and shows an ad-blocker wall that pauses the video (also in AdGuard Base).
dailymotion.com#@#.ad_box:not(.text-ad)
";

/// Filter lists compiled, ready to be put in use ([`AdBlocker::publish`]).
pub struct CompiledLists {
    // Lists of domains: each blocks its domain and every domain under it, whatever is asked of it.
    domains: Option<Engine>,
    // Lists of rules: addresses, kinds of request, exceptions, and what to hide on pages.
    rules: Option<Engine>,
    // Whether the rule lists hide anything on pages.
    hides: bool,
}

impl fmt::Debug for CompiledLists {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompiledLists")
            .field("domains", &self.domains.is_some())
            .field("rules", &self.rules.is_some())
            .field("hides", &self.hides)
            .finish()
    }
}

impl CompiledLists {
    /// Compiles `lists`. Lines that aren't rules the engine knows are left out; this never fails.
    #[must_use]
    pub fn compile<'a>(lists: impl IntoIterator<Item = &'a ListText>) -> Self {
        let mut domains = FilterSet::new(false);
        let mut rules = FilterSet::new(false);
        let (mut any_domains, mut any_rules, mut hides) = (false, false, false);
        for list in lists {
            match list.format {
                ListFormat::Hosts => {
                    domains.add_filter_list(list.text.as_ref().to_owned(), list.format.options());
                    any_domains = true;
                }
                ListFormat::Rules => {
                    hides = hides || list.text.contains("##");
                    rules.add_filter_list(list.text.as_ref().to_owned(), list.format.options());
                    any_rules = true;
                }
            }
        }
        if any_rules {
            rules.add_filter_list(BUILT_IN_EXCEPTIONS.to_owned(), ListFormat::Rules.options());
        }
        Self {
            domains: any_domains.then(|| Engine::new_with_filter_set(domains)),
            rules: any_rules.then(|| Engine::new_with_filter_set(rules)),
            hides,
        }
    }

    /// Whether the lists block the request for `url` of kind `kind` (a filter list's name for it), made for the
    /// page `source`.
    fn blocks(&self, url: &str, source: &str, kind: &str) -> bool {
        // The engine's own parser reads the address; one it can't read (data:, blob:…) has no host to block.
        let Ok(request) = adblock::request::Request::new(url, source, kind, "GET") else { return false };
        let by_domain = self.domains.as_ref().is_some_and(|e| e.check_network_request(&request).should_block());
        match &self.rules {
            None => by_domain,
            Some(rules) => {
                // Told that a domain list matched, the rule lists only look for a rule that can't be excepted and
                // for an exception.
                let result = rules.check_network_request_subset(&request, by_domain, false);
                result.important || ((by_domain || result.filter.is_some()) && result.exception.is_none())
            }
        }
    }

    /// Whether the lists name the host of `url` as one no window or page should go to: a listed domain (on a domain
    /// list, or as a rule for the whole domain), or a rule written for whole pages (`$document`).
    fn lists_host(&self, url: &str) -> bool {
        let as_part = adblock::request::Request::new(url, url, ResourceKind::Other.as_filter_type(), "GET");
        if let (Some(domains), Ok(request)) = (&self.domains, &as_part)
            && domains.check_network_request(request).should_block()
        {
            return true;
        }
        let as_page = adblock::request::Request::new(url, url, ResourceKind::Page.as_filter_type(), "GET");
        matches!((&self.rules, as_page), (Some(rules), Ok(request)) if rules.check_network_request(&request).should_block())
    }
}

/// What to hide on one page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageHiding {
    /// The selectors to hide on this page whatever is on it: the site's own and the few that apply everywhere.
    pub selectors: Vec<String>,
    /// Whether the page should also ask about the class and id names it uses ([`AdBlocker::hiding_for_names`]).
    pub by_name: bool,
}

/// Whether `selector` (from a list's hiding rule) may be put in a page's style sheet: plain CSS that can't leave
/// its rule. Lists are only data; a selector that could open a block, a comment or an at-rule is refused, and so are
/// the procedural operators some lists use, which aren't CSS.
#[must_use]
pub fn usable_selector(selector: &str) -> bool {
    const PROCEDURAL: &[&str] = &[
        ":has-text(",
        ":-abp-",
        ":upward(",
        ":remove(",
        ":remove-attr(",
        ":remove-class(",
        ":style(",
        ":xpath(",
        ":matches-",
        ":min-text-length(",
        ":watch-attr(",
        ":others(",
        ":if(",
        ":if-not(",
        ":nth-ancestor(",
        ":contains(",
        ":shadow(",
    ];
    let selector = selector.trim();
    if selector.is_empty() || selector.chars().count() > MAX_SELECTOR_CHARS {
        return false;
    }
    // Scriptlets (+js), HTML filters (^) and at-rules.
    if selector.starts_with(['+', '^', '@']) {
        return false;
    }
    if selector.contains(['{', '}', '\n', '\r']) || selector.contains("/*") || selector.ends_with('\\') {
        return false;
    }
    !PROCEDURAL.iter().any(|operator| selector.contains(operator))
}

/// The ad blocker: the compiled lists for every profile (normal and private) and every thread, and the on/off
/// switch.
pub struct AdBlocker {
    enabled: AtomicBool,
    // None until the first lists are in.
    lists: RwLock<Option<CompiledLists>>,
    allowlist: RwLock<AdAllowlist>,
    // Whether requests wait for the lists: from [`AdBlocker::loading`] until they are in or the wait ran out.
    waits: AtomicBool,
    // Wakes the requests waiting for the lists.
    compiled: (Mutex<()>, Condvar),
    // What was blocked, by site, for the count Sofa's menu shows.
    blocked: BlockedCounts,
}

impl fmt::Debug for AdBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdBlocker")
            .field("enabled", &self.is_enabled())
            .field("ready", &self.is_ready())
            .finish_non_exhaustive()
    }
}

impl AdBlocker {
    /// An ad blocker with no lists yet, switched on or off.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
            lists: RwLock::new(None),
            allowlist: RwLock::default(),
            waits: AtomicBool::new(false),
            compiled: (Mutex::new(()), Condvar::new()),
            blocked: BlockedCounts::default(),
        }
    }

    /// Puts `allowlist` in place of the sites switched off so far (Sofa reads its file at start).
    pub fn set_allowlist(&self, allowlist: AdAllowlist) {
        *self.allowlist_mut() = allowlist;
    }

    /// Whether ad blocking is off on the site of the page at `url` (the switch alone, whatever Settings say).
    #[must_use]
    pub fn allows_site(&self, url: &str) -> bool {
        self.allowlist().allows(url)
    }

    /// Switches ad blocking off (`allowed`) or back on for the site of the page at `url`, until private browsing
    /// ends when `private`, else for good. Requests made after this follow it. False for an address without a host.
    ///
    /// # Errors
    ///
    /// The list can't be written to its file; the switch still holds until Sofa ends.
    pub fn allow_site(&self, url: &str, allowed: bool, private: bool) -> io::Result<bool> {
        // Written while the lock is held, so two switches can't reach the file in the wrong order. Only a press of a
        // button gets here, and request checks wait for that write at most.
        self.allowlist_mut().set(url, allowed, private)
    }

    /// Switches ad blocking off for good on the sites of all `urls`, with one write of the file. Returns how many
    /// sites were added.
    ///
    /// # Errors
    ///
    /// The file can't be written; the switches hold all the same until Sofa ends.
    pub fn allow_sites<'a>(&self, urls: impl IntoIterator<Item = &'a str>) -> io::Result<usize> {
        self.allowlist_mut().allow_all(urls)
    }

    /// Private browsing began or ended: the sites it switched go back to what is stored.
    pub fn forget_private(&self) {
        self.allowlist_mut().forget_private();
    }

    /// The sites stored as switched off, A to Z.
    #[must_use]
    pub fn allowed_sites(&self) -> Vec<String> {
        self.allowlist().stored().map(str::to_owned).collect()
    }

    /// Every site where ad blocking is switched off right now, private browsing's switches included (for the press
    /// script's trap links, [`crate::popups::PressTag::script`]).
    #[must_use]
    pub fn sites_off(&self) -> Vec<String> {
        self.allowlist().sites_off()
    }

    // A panic elsewhere while the lock was held can't leave the list half changed (each change is one insert or
    // remove), so a poisoned lock is used as it is.
    fn allowlist(&self) -> RwLockReadGuard<'_, AdAllowlist> {
        self.allowlist.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn allowlist_mut(&self) -> RwLockWriteGuard<'_, AdAllowlist> {
        self.allowlist.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Switches blocking on or off. Requests made after this follow the new state; pages already shown keep what
    /// they loaded.
    pub fn set_enabled(&self, enabled: bool) {
        // Nothing else is published with the flag, so no ordering with other memory is needed.
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Whether blocking is switched on.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Whether lists are compiled and in use.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.read().is_some()
    }

    /// The lists are being compiled on another thread: until they are in, a request asked about waits for them
    /// (at most [`READY_WAIT`], once).
    pub fn loading(&self) {
        self.waits.store(true, Ordering::Relaxed);
    }

    // The lists are swapped whole (one assignment), so a lock poisoned by a panic elsewhere holds either the old
    // lists or the new ones, and is used as it is.
    fn read(&self) -> RwLockReadGuard<'_, Option<CompiledLists>> {
        self.lists.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lists in use; while the first ones are being compiled ([`AdBlocker::loading`]), waits for them.
    fn lists(&self) -> RwLockReadGuard<'_, Option<CompiledLists>> {
        let lists = self.read();
        if lists.is_some() || !self.waits.load(Ordering::Relaxed) {
            return lists;
        }
        // Not held while waiting: the thread that compiles needs it to put the lists in.
        drop(lists);
        let lock = self.compiled.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lock, wait) = self
            .compiled
            .1
            .wait_timeout_while(lock, READY_WAIT, |()| !self.is_ready())
            .unwrap_or_else(PoisonError::into_inner);
        if wait.timed_out() && self.waits.swap(false, Ordering::Relaxed) {
            eprintln!("sofa-tv-browser: the filter lists are still compiling; requests pass until they are in");
        }
        self.read()
    }

    /// Puts `lists` in use, in place of the ones before. Requests made after this follow them; pages already shown
    /// keep what they loaded.
    pub fn publish(&self, lists: CompiledLists) {
        let old = self.lists.write().unwrap_or_else(PoisonError::into_inner).replace(lists);
        // Freed outside the lock: request checks don't wait for it.
        drop(old);
        // Under the lock, so a request that just found no lists is already waiting and gets woken.
        let _lock = self.compiled.0.lock().unwrap_or_else(PoisonError::into_inner);
        self.compiled.1.notify_all();
    }

    /// Compiles `lists` (domain lists, one domain per line) and puts them in use.
    pub fn load<I, S>(&self, lists: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let texts: Vec<ListText> = lists
            .into_iter()
            .map(|text| ListText { id: String::new(), text: text.into().into(), format: ListFormat::Hosts })
            .collect();
        self.publish(CompiledLists::compile(&texts));
    }

    /// Compiles the lists built into Sofa and puts them in use.
    pub fn load_bundled(&self) {
        let texts: Vec<ListText> = BUNDLED
            .iter()
            .map(|list| ListText { id: list.id.to_owned(), text: list.text().into(), format: ListFormat::Hosts })
            .collect();
        self.publish(CompiledLists::compile(&texts));
    }

    /// Whether ad blocking applies on the page at `page`: switched on, and not switched off for its site.
    #[must_use]
    pub fn is_on_for(&self, page: &str) -> bool {
        self.is_enabled() && !self.allows_site(page)
    }

    /// Whether the lists name the host of `url`, for the windows a page opens and the pages a site sends Sofa to
    /// (the pop-up rules, [`crate::popups`]). Whether blocking is on is not asked here.
    ///
    /// A domain on a domain list stands for the whole host, whatever is asked of it. Of the rule lists, the rules
    /// that name a whole domain and nothing else count the same way, and so do rules written for whole pages; the
    /// engine never applies any other rule to a page.
    #[must_use]
    pub fn lists_host(&self, url: &str) -> bool {
        self.lists().as_ref().is_some_and(|lists| lists.lists_host(url))
    }

    /// Whether `request` is for an ad or a tracker and must not be sent. Pages themselves (`ResourceKind::Page`)
    /// are never blocked here, nor anything on a site where ad blocking is switched off.
    #[must_use]
    pub fn blocks(&self, request: &Request<'_>) -> bool {
        if request.kind == ResourceKind::Page || !self.is_enabled() {
            return false;
        }
        let listed = self
            .lists()
            .as_ref()
            .is_some_and(|lists| lists.blocks(request.url, request.first_party, request.kind.as_filter_type()));
        // The site switch is read only for what the lists would block: a few requests per page, not every one.
        let blocked = listed && !self.allows_site(request.first_party);
        if blocked {
            self.blocked.note(request.first_party);
        }
        blocked
    }

    /// Counts a request blocked on the page at `page` by something other than the ad lists (Site filters), so the
    /// menu's count includes it.
    pub fn note_blocked(&self, page: &str) {
        self.blocked.note(page);
    }

    /// How many requests were blocked on the site of the page at `page` since this was last asked for it
    /// ([`BlockedCounts::take`]).
    #[must_use]
    pub fn take_blocked(&self, page: &str) -> u32 {
        self.blocked.take(page)
    }

    /// Whether the lists in use hide anything on pages, and blocking is on: only then is it worth a page's while to
    /// ask ([`AdBlocker::page_hiding`]).
    #[must_use]
    pub fn hides_elements(&self) -> bool {
        self.is_enabled() && self.read().as_ref().is_some_and(|lists| lists.hides)
    }

    /// What to hide in the document at `frame`, shown in the tab whose page is `page` (the same address for the page
    /// itself). `None` where nothing is hidden: ad blocking is off, or off for the page's site, or no list hides
    /// anything.
    #[must_use]
    pub fn page_hiding(&self, page: &str, frame: &str) -> Option<PageHiding> {
        if !self.is_on_for(page) {
            return None;
        }
        // The first pages wait for the first lists here, as their requests do.
        let lists = self.lists();
        let rules = lists.as_ref().filter(|lists| lists.hides)?.rules.as_ref()?;
        let found = rules.url_cosmetic_resources(frame);
        let mut selectors: Vec<String> = found.hide_selectors.into_iter().filter(|s| usable_selector(s)).collect();
        // The same page gets the same answer each time.
        selectors.sort_unstable();
        Some(PageHiding { selectors, by_name: !found.generichide })
    }

    /// The selectors to hide in the document at `frame` (in the tab whose page is `page`) for the class and id
    /// names it uses: of the tens of thousands of rules that start with a class or an id, only those the page has
    /// a use for. At most [`MAX_NAMES`] names of each kind are looked at.
    #[must_use]
    pub fn hiding_for_names(&self, page: &str, frame: &str, classes: &[&str], ids: &[&str]) -> Vec<String> {
        if !self.is_on_for(page) {
            return Vec::new();
        }
        let lists = self.read();
        let Some(rules) = lists.as_ref().filter(|lists| lists.hides).and_then(|lists| lists.rules.as_ref()) else {
            return Vec::new();
        };
        let page_rules = rules.url_cosmetic_resources(frame);
        if page_rules.generichide {
            return Vec::new();
        }
        let exceptions: &HashSet<String> = &page_rules.exceptions;
        let classes = classes.iter().take(MAX_NAMES);
        let ids = ids.iter().take(MAX_NAMES);
        let mut selectors = rules.hidden_class_id_selectors(classes, ids, exceptions);
        selectors.retain(|s| usable_selector(s));
        selectors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(url: &'a str, kind: ResourceKind) -> Request<'a> {
        Request { url, first_party: "https://news.example/", kind }
    }

    fn loaded(lists: &[&str]) -> AdBlocker {
        let ads = AdBlocker::new(true);
        ads.load(lists.iter().copied());
        ads
    }

    /// An ad blocker with the domain list `domains` and the rule list `rules` in use.
    fn with_rules(domains: &str, rules: &str) -> AdBlocker {
        let texts = [
            ListText { id: "d".to_owned(), text: domains.to_owned().into(), format: ListFormat::Hosts },
            ListText { id: "r".to_owned(), text: rules.to_owned().into(), format: ListFormat::Rules },
        ];
        let ads = AdBlocker::new(true);
        ads.publish(CompiledLists::compile(&texts));
        ads
    }

    #[test]
    fn a_listed_domain_and_its_subdomains_are_blocked() {
        let ads = loaded(&["# comment\nads.example\n"]);
        assert!(ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        assert!(ads.blocks(&request("https://cdn.ads.example/b.png", ResourceKind::Image)));
        assert!(ads.blocks(&request("https://ads.example/f.html", ResourceKind::Frame)));
    }

    #[test]
    fn other_domains_and_mentions_in_the_address_pass() {
        let ads = loaded(&["ads.example\n"]);
        assert!(!ads.blocks(&request("https://news.example/a.js", ResourceKind::Script)));
        assert!(!ads.blocks(&request("https://notads.example/a.js", ResourceKind::Script)));
        assert!(!ads.blocks(&request("https://other.example/?u=ads.example", ResourceKind::Xhr)));
    }

    #[test]
    fn a_page_is_never_blocked_here() {
        let ads = loaded(&["ads.example\n"]);
        assert!(!ads.blocks(&request("https://ads.example/", ResourceKind::Page)));
    }

    #[test]
    fn nothing_is_blocked_while_switched_off_or_before_the_lists_are_in() {
        let waiting = AdBlocker::new(true);
        assert!(!waiting.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        assert!(!waiting.is_ready());
        let ads = loaded(&["ads.example\n"]);
        assert!(ads.is_ready());
        ads.set_enabled(false);
        assert!(!ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        ads.set_enabled(true);
        assert!(ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
    }

    #[test]
    fn localhost_lines_and_addresses_without_a_host_are_left_alone() {
        let ads = loaded(&["localhost\nads.example\n"]);
        assert!(!ads.blocks(&request("http://localhost:8080/a.js", ResourceKind::Script)));
        assert!(!ads.blocks(&request("data:text/plain,ads.example", ResourceKind::Image)));
        assert!(!ads.blocks(&request("not an address", ResourceKind::Other)));
    }

    #[test]
    fn a_site_switched_off_loads_its_ads_and_others_still_block_them() -> io::Result<()> {
        let ads = loaded(&["ads.example\n"]);
        let on = |page| Request { url: "https://ads.example/a.js", first_party: page, kind: ResourceKind::Script };
        assert!(ads.allow_site("https://www.news.example/watch", true, false)?);
        assert!(!ads.blocks(&on("https://news.example/")));
        assert!(ads.blocks(&on("https://other.example/")));
        // A request made for no page in particular has no site to be switched off.
        assert!(ads.blocks(&on("")));
        assert_eq!(ads.allowed_sites(), ["news.example"]);
        ads.allow_site("https://news.example/", false, false)?;
        assert!(ads.blocks(&on("https://news.example/")));
        Ok(())
    }

    #[test]
    fn what_is_blocked_is_counted_for_the_site_it_was_asked_for() -> io::Result<()> {
        let ads = loaded(&["ads.example\n"]);
        let on = |page| Request { url: "https://ads.example/a.js", first_party: page, kind: ResourceKind::Script };
        assert!(ads.blocks(&on("https://news.example/")));
        assert!(ads.blocks(&on("https://news.example/")));
        assert!(!ads.blocks(&request("https://news.example/own.js", ResourceKind::Script)));
        assert_eq!(ads.take_blocked("https://news.example/story"), 2);
        assert_eq!(ads.take_blocked("https://news.example/story"), 0);
        // What passes on a site switched off isn't counted.
        ads.allow_site("https://news.example/", true, false)?;
        assert!(!ads.blocks(&on("https://news.example/")));
        assert_eq!(ads.take_blocked("https://news.example/"), 0);
        Ok(())
    }

    #[test]
    fn private_switches_go_when_private_browsing_ends() -> io::Result<()> {
        let ads = loaded(&["ads.example\n"]);
        let on = |page| Request { url: "https://ads.example/a.js", first_party: page, kind: ResourceKind::Script };
        ads.allow_site("https://news.example/", true, true)?;
        assert!(!ads.blocks(&on("https://news.example/")));
        assert!(ads.allowed_sites().is_empty());
        ads.forget_private();
        assert!(ads.blocks(&on("https://news.example/")));
        Ok(())
    }

    #[test]
    fn listed_hosts_count_for_whole_pages_and_windows() -> io::Result<()> {
        let ads = loaded(&["ads.example\n"]);
        assert!(ads.lists_host("https://ads.example/landing?x=1"));
        assert!(ads.lists_host("https://pop.ads.example/"));
        assert!(!ads.lists_host("https://news.example/"));
        assert!(!ads.lists_host("about:blank"));
        // Listed or not doesn't depend on the switches; whether blocking applies on a page does.
        ads.set_enabled(false);
        assert!(ads.lists_host("https://ads.example/"));
        assert!(!ads.is_on_for("https://news.example/"));
        ads.set_enabled(true);
        assert!(ads.is_on_for("https://news.example/"));
        ads.allow_site("https://news.example/", true, true)?;
        assert!(!ads.is_on_for("https://news.example/a"));
        Ok(())
    }

    #[test]
    fn new_lists_take_the_place_of_the_old_ones() {
        let ads = loaded(&["ads.example\n"]);
        ads.load(["other.example\n"]);
        assert!(!ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        assert!(ads.blocks(&request("https://other.example/a.js", ResourceKind::Script)));
        // No lists at all is a set of lists too: nothing is blocked, and nobody waits.
        ads.publish(CompiledLists::compile(&[]));
        assert!(ads.is_ready());
        assert!(!ads.blocks(&request("https://other.example/a.js", ResourceKind::Script)));
    }

    #[test]
    fn a_request_made_while_the_lists_compile_waits_for_them() {
        let ads = std::sync::Arc::new(AdBlocker::new(true));
        ads.loading();
        // Compiled here, so the other thread only has to hand the lists over: on a busy machine compiling could take
        // longer than a request waits, and the test would fail for that.
        let lists = CompiledLists::compile(&[ListText {
            id: String::new(),
            text: "ads.example\n".into(),
            format: ListFormat::Hosts,
        }]);
        let compiling = std::sync::Arc::clone(&ads);
        let loader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            compiling.publish(lists);
        });
        assert!(ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        assert!(ads.lists_host("https://ads.example/"));
        loader.join().expect("the loader thread");
    }

    #[test]
    fn the_bundled_lists_are_full_and_block_known_ad_hosts() {
        for list in BUNDLED {
            let text = list.text();
            assert!(text.lines().filter(|l| !l.starts_with('#')).count() > 10_000, "{} is short", list.id);
        }
        let ads = AdBlocker::new(true);
        ads.load_bundled();
        assert!(ads.blocks(&request("https://ad.doubleclick.net/a.png", ResourceKind::Image)));
        assert!(!ads.blocks(&request("https://www.wikipedia.org/static/a.png", ResourceKind::Image)));
    }

    #[test]
    fn rule_lists_block_by_address_and_kind_of_request() {
        let ads = with_rules("ads.example\n", "/banners/*\n||tracker.example^$script\n||cdn.example^$third-party\n");
        assert!(ads.blocks(&request("https://news.example/banners/top.png", ResourceKind::Image)));
        assert!(ads.blocks(&request("https://tracker.example/t.js", ResourceKind::Script)));
        assert!(!ads.blocks(&request("https://tracker.example/t.png", ResourceKind::Image)));
        // Third party: asked for by a page of another site.
        assert!(ads.blocks(&request("https://cdn.example/lib.js", ResourceKind::Script)));
        let own = Request {
            url: "https://cdn.example/lib.js",
            first_party: "https://cdn.example/",
            kind: ResourceKind::Script,
        };
        assert!(!ads.blocks(&own));
        // The domain list still counts beside the rules.
        assert!(ads.blocks(&request("https://ads.example/a.js", ResourceKind::Script)));
        assert!(!ads.blocks(&request("https://news.example/story.png", ResourceKind::Image)));
    }

    #[test]
    fn an_exception_in_a_rule_list_lets_through_what_a_domain_list_names() {
        let ads = with_rules(
            "ads.example\nstrict.example\n",
            "@@||ads.example/player.js\n||strict.example^$important\n@@||strict.example^\n",
        );
        assert!(!ads.blocks(&request("https://ads.example/player.js", ResourceKind::Script)));
        assert!(ads.blocks(&request("https://ads.example/other.js", ResourceKind::Script)));
        // A rule marked important can't be excepted.
        assert!(ads.blocks(&request("https://strict.example/a.js", ResourceKind::Script)));
    }

    #[test]
    fn only_page_rules_and_listed_domains_keep_a_window_or_page_away() {
        let ads = with_rules(
            "ads.example\n",
            "||whole.example^\n||scripts.example^$script\n/landing/*\n||pages.example^$document\n",
        );
        assert!(ads.lists_host("https://ads.example/x"));
        assert!(ads.lists_host("https://pages.example/x"));
        // A rule that names a whole domain and nothing else is a listed domain too.
        assert!(ads.lists_host("https://whole.example/x"));
        // Rules about the parts of pages say nothing about where a page may go.
        assert!(!ads.lists_host("https://scripts.example/x"));
        assert!(!ads.lists_host("https://news.example/landing/1"));
    }

    #[test]
    fn hiding_rules_give_a_pages_own_selectors_and_those_for_the_names_it_uses() {
        let ads = with_rules(
            "ads.example\n",
            "##.ad-box\n###sponsored\n##div[data-ad]\nnews.example##.promo\nother.example##.only-there\nnews.example#@#.ad-box\n",
        );
        assert!(ads.hides_elements());
        let page = "https://news.example/story";
        let hiding = ads.page_hiding(page, page).expect("hiding is on");
        assert!(hiding.by_name);
        // The site's own rule and the one that fits no name; not another site's.
        assert_eq!(hiding.selectors, [".promo", "div[data-ad]"]);
        // By name: the id rule; the class rule is excepted on this site.
        assert_eq!(ads.hiding_for_names(page, page, &["ad-box", "story"], &["sponsored"]), ["#sponsored"]);
        let elsewhere = "https://blog.example/";
        let mut found = ads.hiding_for_names(elsewhere, elsewhere, &["ad-box"], &["sponsored"]);
        found.sort_unstable();
        assert_eq!(found, ["#sponsored", ".ad-box"]);
        // A frame is asked about by its own address, and switched by its tab's page.
        let frame = "https://other.example/embed";
        assert_eq!(
            ads.page_hiding(page, frame).map(|h| h.selectors),
            Some(vec![".only-there".to_owned(), "div[data-ad]".to_owned()])
        );
    }

    #[test]
    fn nothing_is_hidden_where_ad_blocking_is_off_or_no_list_hides() -> io::Result<()> {
        let page = "https://news.example/";
        let plain = with_rules("ads.example\n", "||tracker.example^\n");
        assert!(!plain.hides_elements());
        assert_eq!(plain.page_hiding(page, page), None);
        assert!(plain.hiding_for_names(page, page, &["ad-box"], &[]).is_empty());
        let ads = with_rules("", "##.ad-box\n##div[data-ad]\n");
        ads.allow_site(page, true, false)?;
        assert_eq!(ads.page_hiding(page, page), None);
        assert!(ads.hiding_for_names(page, page, &["ad-box"], &[]).is_empty());
        assert!(ads.page_hiding("https://blog.example/", "https://blog.example/").is_some());
        ads.set_enabled(false);
        assert!(!ads.hides_elements());
        assert_eq!(ads.page_hiding("https://blog.example/", "https://blog.example/"), None);
        Ok(())
    }

    #[test]
    fn a_sites_ad_blocker_bait_stays_visible_on_that_site_alone() {
        let bait = ".ad_box:not(.text-ad)";
        let ads = with_rules("", "##.ad_box:not(.text-ad)\n##div[data-ad]\n||ads.example^\n");
        // Asked both ways a page asks: its own selectors, and those for the class names it uses.
        let hidden = |page: &str| {
            let mut found = ads.page_hiding(page, page).map(|h| h.selectors).unwrap_or_default();
            found.extend(ads.hiding_for_names(page, page, &["ad_box"], &[]));
            found
        };
        for there in ["https://www.dailymotion.com/video/x1", "https://dailymotion.com/"] {
            let found = hidden(there);
            assert!(!found.iter().any(|s| s == bait), "{there}: {found:?}");
            // The site's other hiding stays, and so does what is blocked there.
            assert!(found.iter().any(|s| s == "div[data-ad]"), "{there}: {found:?}");
            assert!(ads.blocks(&Request {
                url: "https://ads.example/a.js",
                first_party: there,
                kind: ResourceKind::Script
            }));
        }
        let elsewhere = hidden("https://news.example/");
        assert!(elsewhere.iter().any(|s| s == bait), "{elsewhere:?}");
    }

    #[test]
    fn the_built_in_list_holds_only_hiding_exceptions_for_named_sites() {
        let rules = BUILT_IN_EXCEPTIONS.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('!'));
        for line in rules {
            let (sites, selector) = line.split_once("#@#").unwrap_or_else(|| panic!("not a hiding exception: {line}"));
            assert!(!sites.is_empty() && !selector.is_empty() && !sites.contains(['/', '|', '$', '@']), "{line}");
        }
        // Without a rule list nothing hides, and the built-in exceptions bring no rules of their own.
        assert!(!loaded(&["ads.example\n"]).hides_elements());
    }

    #[test]
    fn a_page_excepted_from_generic_hiding_keeps_only_its_own_rules() {
        let ads = with_rules("", "##.ad-box\n##div[data-ad]\nnews.example##.promo\n@@||news.example^$generichide\n");
        let page = "https://news.example/";
        let hiding = ads.page_hiding(page, page).expect("hiding is on");
        assert!(!hiding.by_name);
        assert_eq!(hiding.selectors, [".promo"]);
        assert!(ads.hiding_for_names(page, page, &["ad-box"], &[]).is_empty());
    }

    #[test]
    fn selectors_that_could_leave_their_rule_are_refused() {
        for good in [
            ".ad",
            "#top-ad",
            "div[data-ad=\"1\"] > span",
            "a[href^=\"https://ads.example/\"]",
            ".a\\:b",
            "div:has(> .ad)",
        ] {
            assert!(usable_selector(good), "{good}");
        }
        for bad in [
            "",
            "  ",
            ".ad{background:url(https://tracker.example/)}",
            ".ad,{",
            "} body { display:none",
            ".ad /* x",
            "@import url(x)",
            "+js(abort-on-property-read, ads)",
            "^script:has-text(ad)",
            ".ad\n.b",
            "div:has-text(Sponsored)",
            ".ad:style(position: absolute !important)",
            ".ad:remove()",
            "div:-abp-has(.ad)",
            ".ad\\",
        ] {
            assert!(!usable_selector(bad), "{bad:?}");
        }
        assert!(!usable_selector(&".a".repeat(600)));
        // A refused selector never reaches a page.
        let ads =
            with_rules("", "news.example##.ok\nnews.example##.bad{color:red}\nnews.example##.x:style(color: red)\n");
        let page = "https://news.example/";
        assert_eq!(ads.page_hiding(page, page).map(|h| h.selectors), Some(vec![".ok".to_owned()]));
    }
}
