//! Custom DNS: which DNS services look site names up, as Settings keeps the choice and as the web engine takes it.
//!
//! A choice is a built-in service ([`crate::dns_providers`]), a DNS over HTTPS address typed in, or the system's own
//! DNS. The main choice is asked first, then the fallback. Off until a service is chosen: Sofa then contacts no DNS
//! service of its own.
//!
//! The web engine is only ever told "the chosen services alone" or "the system's DNS" ([`Mode`]), and [`Standby`]
//! says which: the system's DNS takes over only while no chosen service can be reached, or for a name of the home
//! network, and never with "never use the system's DNS". So a service's own answer, "no such name" included, is
//! final: it is not asked again elsewhere.

use std::fmt;

use crate::dns_message::{self, Malformed};
use crate::dns_providers::{self, Provider};

/// The longest address kept.
const MAX_ADDRESS: usize = 2048;

/// A DNS over HTTPS server's address (RFC 8484), such as `https://dns.example/dns-query`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DohAddress {
    text: String,
    host: String,
}

impl DohAddress {
    /// A stored address in its exact form, or `None` when it isn't one: only `https://`, with a host, without a
    /// user name, a fragment or a template part (`{…}`), and written the way it is kept.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if !text.starts_with("https://") || text.len() > MAX_ADDRESS {
            return None;
        }
        if text.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '{' | '}')) {
            return None;
        }
        let url = url::Url::parse(text).ok()?;
        let host = url.host_str().filter(|h| !h.is_empty())?;
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return None;
        }
        (url.as_str() == text).then(|| Self { text: text.to_owned(), host: host.to_owned() })
    }

    /// What someone typed, made into an address: spaces around it trimmed, the scheme's and the host's case
    /// ignored, and a bare name (`dns.example/dns-query`) taken as DNS over HTTPS. `None` for anything else: another
    /// scheme (`tls://`), or an IP address on its own (plain DNS).
    #[must_use]
    pub fn from_typed(typed: &str) -> Option<Self> {
        let t = typed.trim();
        let scheme_end = t.find("://").filter(|&i| i > 0 && t[..i].bytes().all(|b| b.is_ascii_alphabetic()));
        let with_scheme = match scheme_end {
            Some(i) if t[..i].eq_ignore_ascii_case("https") => format!("https{}", &t[i..]),
            Some(_) => return None,
            None if looks_like_ip(t) || t.is_empty() => return None,
            None => format!("https://{t}"),
        };
        if with_scheme.chars().any(char::is_whitespace) {
            return None;
        }
        // The address as the URL rules write it (host in lower case, a path of at least "/").
        let url = url::Url::parse(&with_scheme).ok()?;
        Self::parse(url.as_str())
    }

    /// The address itself.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The short name Settings shows: the host.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }
}

/// An IP address on its own, with or without a port: what plain DNS would be given as.
fn looks_like_ip(s: &str) -> bool {
    let before_port = s.split(':').next().unwrap_or(s);
    s.starts_with('[')
        || (!before_port.is_empty() && before_port.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        || s.bytes().filter(|b| *b == b':').count() > 1
}

/// What looks names up in one slot (main or fallback).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The system's own DNS (as main), or nothing (as fallback).
    System,
    /// A built-in service.
    Provider(&'static Provider),
    /// A DNS over HTTPS address typed in.
    Custom(DohAddress),
}

impl Choice {
    /// The choice a stored value stands for. A service this Sofa doesn't know (a removed one, or another kind of
    /// address from a settings file written elsewhere) reads as the system's DNS.
    #[must_use]
    pub fn from_stored(value: &str) -> Self {
        if let Some(provider) = dns_providers::by_id(value) {
            Self::Provider(provider)
        } else if let Some(address) = DohAddress::parse(value) {
            Self::Custom(address)
        } else {
            Self::System
        }
    }

    /// What Settings stores: "" for the system's DNS, a built-in service's id, or the address itself.
    #[must_use]
    pub fn stored(&self) -> &str {
        match self {
            Self::System => "",
            Self::Provider(provider) => provider.id,
            Self::Custom(address) => address.as_str(),
        }
    }

    /// The short name: the service, or the typed address's host; `None` for the system's DNS.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::System => None,
            Self::Provider(provider) => Some(provider.name),
            Self::Custom(address) => Some(address.host()),
        }
    }

    /// The DNS over HTTPS addresses to ask, in order.
    #[must_use]
    pub fn endpoints(&self) -> Vec<&str> {
        match self {
            Self::System => Vec::new(),
            Self::Provider(provider) => provider.endpoints.to_vec(),
            Self::Custom(address) => vec![address.as_str()],
        }
    }
}

/// The services chosen, main first, each once. Empty: Custom DNS is off.
#[must_use]
pub fn chosen(main: &str, fallback: &str) -> Vec<Choice> {
    let mut all = Vec::new();
    for choice in [Choice::from_stored(main), Choice::from_stored(fallback)] {
        if choice != Choice::System && !all.contains(&choice) {
            all.push(choice);
        }
    }
    all
}

/// How the web engine looks names up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The system's DNS only: Custom DNS is off, or the system's DNS stands in for now.
    System,
    /// The chosen services only.
    Only,
}

/// What the web engine is told: the mode and the DNS over HTTPS addresses, asked in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// Who is asked.
    pub mode: Mode,
    /// Every address of the main choice, then every address of the fallback.
    pub addresses: Vec<String>,
}

/// The setup for the stored `main` and `fallback` choices; `system_for_now` is whether the system's DNS stands in
/// for them ([`Standby::system_for_now`]).
#[must_use]
pub fn setup(main: &str, fallback: &str, system_for_now: bool) -> Setup {
    let mut addresses: Vec<String> = Vec::new();
    for choice in chosen(main, fallback) {
        for endpoint in choice.endpoints() {
            if !addresses.iter().any(|a| a == endpoint) {
                addresses.push(endpoint.to_owned());
            }
        }
    }
    let mode = if addresses.is_empty() || system_for_now { Mode::System } else { Mode::Only };
    Setup { mode, addresses }
}

/// The endings of names only a home network knows.
const HOME_SUFFIXES: [&str; 6] = [".local", ".lan", ".home.arpa", ".internal", ".localdomain", ".home"];

/// Whether `host` is a name only the home network knows: one without a dot, or with an ending reserved or commonly
/// used for home networks. Never an IP address, and never `localhost`, which needs no DNS at all.
#[must_use]
pub fn is_home_name(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host.ends_with(".localhost") || host.contains(':') {
        return false;
    }
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return false;
    }
    !host.contains('.') || HOME_SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
}

/// The host of a web address when it is a home network's name ([`is_home_name`]).
#[must_use]
pub fn home_host(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    match url.host()? {
        url::Host::Domain(name) if is_home_name(name) => Some(name.to_owned()),
        _ => None,
    }
}

/// When the system's DNS stands in for the chosen services.
///
/// Two reasons, both only without "never use the system's DNS": no chosen service can be reached (an outage), and the
/// page being opened is on the home network, whose names no service outside knows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standby {
    strict: bool,
    silent: bool,
    home: bool,
}

impl Standby {
    /// Nothing known yet: the chosen services are asked. `strict` is "never use the system's DNS".
    #[must_use]
    pub fn new(strict: bool) -> Self {
        Self { strict, silent: false, home: false }
    }

    /// "Never use the system's DNS".
    #[must_use]
    pub fn is_strict(self) -> bool {
        self.strict
    }

    /// Whether no chosen service could be reached when last checked.
    #[must_use]
    pub fn is_silent(self) -> bool {
        self.silent
    }

    /// Whether the system's DNS is asked for now.
    #[must_use]
    pub fn system_for_now(self) -> bool {
        !self.strict && (self.silent || self.home)
    }

    /// A check ended: `reached` is whether a chosen service could be reached. True when who is asked changes.
    pub fn checked(&mut self, reached: bool) -> bool {
        self.change(|s| s.silent = !reached)
    }

    /// A page is being opened: `home` is whether its name is the home network's. True when who is asked changes.
    pub fn opening(&mut self, home: bool) -> bool {
        self.change(|s| s.home = home)
    }

    fn change(&mut self, set: impl FnOnce(&mut Self)) -> bool {
        let before = self.system_for_now();
        set(self);
        before != self.system_for_now()
    }
}

/// The name a test looks up: reserved for examples (RFC 2606) and answered by every resolver.
pub const TEST_HOST: &str = "example.com";

/// The query a test sends.
///
/// # Errors
///
/// Never for [`TEST_HOST`]; the error is the wire format's.
pub fn test_query() -> Result<Vec<u8>, Malformed> {
    dns_message::query(TEST_HOST, dns_message::A)
}

/// Why a service's reply to a question is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// The service couldn't be asked: what the network said, in a few words.
    Unreached(String),
    /// The service has no address left to ask.
    NoAddress,
    /// What came back is not a DNS answer.
    Malformed(Malformed),
    /// A DNS answer with this error code, or with no address in it.
    Code(u8),
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreached(why) => f.write_str(why),
            Self::NoAddress => f.write_str("no address"),
            Self::Malformed(what) => what.fmt(f),
            Self::Code(code) => write!(f, "DNS error {code}"),
        }
    }
}

impl NoAnswer {
    /// This reason as a short code for the screens, which choose the words in the user's language (`dnsReason` in
    /// `app/qml/texts.js`): a word, then after a space what the network said or the DNS error number.
    #[must_use]
    pub fn code(&self) -> String {
        match self {
            Self::Unreached(why) => format!("unreached {why}"),
            Self::NoAddress => "no-address".to_owned(),
            Self::Malformed(Malformed::Name) => "name".to_owned(),
            Self::Malformed(Malformed::Short) => "short".to_owned(),
            Self::Malformed(Malformed::NotAnAnswer) => "not-an-answer".to_owned(),
            Self::Malformed(Malformed::Truncated) => "truncated".to_owned(),
            Self::Malformed(Malformed::Label) => "label".to_owned(),
            Self::Code(code) => format!("dns-error {code}"),
        }
    }
}

impl std::error::Error for NoAnswer {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Malformed(what) => Some(what),
            Self::Unreached(_) | Self::NoAddress | Self::Code(_) => None,
        }
    }
}

impl From<Malformed> for NoAnswer {
    fn from(what: Malformed) -> Self {
        Self::Malformed(what)
    }
}

/// Whether `answer`, what a service sent back for [`test_query`], is a real answer with an address.
///
/// # Errors
///
/// [`NoAnswer::Malformed`] when it is not a DNS answer, [`NoAnswer::Code`] for a DNS error or an answer without an
/// address.
pub fn test_verdict(answer: &[u8]) -> Result<(), NoAnswer> {
    let read = dns_message::parse(answer)?;
    if read.rcode != dns_message::NOERROR || read.addresses.is_empty() {
        return Err(NoAnswer::Code(read.rcode));
    }
    Ok(())
}

/// One DNS question to send: which row of an [`Asking`] it is for, and the DNS over HTTPS address to send it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The row's place in [`Asking::rows`].
    pub row: usize,
    /// The address to post [`test_query`] to.
    pub address: String,
}

/// How one chosen service did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The service.
    pub choice: Choice,
    /// Milliseconds spent asking it so far, failed addresses included.
    pub ms: u64,
    /// `None` while it is being asked (or not asked yet).
    pub outcome: Option<Result<(), NoAnswer>>,
    /// The address being asked: its place among the choice's addresses.
    at: usize,
}

/// Asks each chosen service the test question: each service's addresses in order until one answers.
///
/// All services at once for Settings' Test, which shows how each did. One after the other for the "isn't answering"
/// check, which stops at the first that answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asking {
    rows: Vec<Row>,
    all_at_once: bool,
}

impl Asking {
    /// Starts asking `choices`; the questions to send first come with it.
    #[must_use]
    pub fn start(choices: Vec<Choice>, all_at_once: bool) -> (Self, Vec<Ask>) {
        let rows: Vec<Row> = choices.into_iter().map(|choice| Row { choice, ms: 0, outcome: None, at: 0 }).collect();
        let mut asking = Self { rows, all_at_once };
        let first = if all_at_once { asking.rows.len() } else { 1 };
        let asks = (0..first.min(asking.rows.len())).filter_map(|row| asking.ask(row)).collect();
        (asking, asks)
    }

    /// The question for `row`'s current address; a row without one is done, unanswered.
    fn ask(&mut self, row: usize) -> Option<Ask> {
        let entry = self.rows.get_mut(row)?;
        match entry.choice.endpoints().get(entry.at) {
            Some(address) => Some(Ask { row, address: (*address).to_owned() }),
            None => {
                entry.outcome.get_or_insert(Err(NoAnswer::NoAddress));
                None
            }
        }
    }

    /// `row`'s question came back after `ms` milliseconds: the DNS message, or why there is none. The questions to
    /// send next come back (none once everything is settled).
    pub fn answer(&mut self, row: usize, reply: Result<&[u8], &str>, ms: u64) -> Vec<Ask> {
        let Some(entry) = self.rows.get_mut(row) else { return Vec::new() };
        if entry.outcome.is_some() {
            return Vec::new();
        }
        entry.ms = entry.ms.saturating_add(ms);
        let verdict = match reply {
            Ok(message) => test_verdict(message),
            Err(why) => Err(NoAnswer::Unreached(why.to_owned())),
        };
        if let Err(failure) = verdict {
            // The service's next address, if it has one.
            entry.at += 1;
            if entry.at < entry.choice.endpoints().len() {
                return self.ask(row).into_iter().collect();
            }
            entry.outcome = Some(Err(failure));
            // One after the other: the next service's turn.
            return if self.all_at_once { Vec::new() } else { self.ask(row + 1).into_iter().collect() };
        }
        entry.outcome = Some(Ok(()));
        Vec::new()
    }

    /// How each service did, in the order given.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Whether a service answered.
    #[must_use]
    pub fn any_answered(&self) -> bool {
        self.rows.iter().any(|row| row.outcome == Some(Ok(())))
    }

    /// Whether a service could be reached: it answered, even if with a DNS error. A service that says "I can't look
    /// that up" is there, and its word stands.
    #[must_use]
    pub fn any_reached(&self) -> bool {
        self.rows.iter().any(|row| matches!(row.outcome, Some(Ok(()) | Err(NoAnswer::Code(_)))))
    }

    /// Whether nothing more is awaited: every service settled, or, one after the other, one answered.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.rows.iter().all(|row| row.outcome.is_some()) || (!self.all_at_once && self.any_answered())
    }
}

/// When to check that the chosen services still answer, and when to say that they don't.
///
/// The check is made as pages load, at most once per [`Outage::CHECK_GAP_MS`]. "Custom DNS isn't answering" is said
/// once until a chosen service answers again, at most every [`Outage::NOTICE_GAP_MS`], and only when someone can see
/// it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outage {
    checked_at: Option<u64>,
    told: bool,
    told_at: Option<u64>,
}

impl Outage {
    /// The shortest time between two checks.
    pub const CHECK_GAP_MS: u64 = 60_000;
    /// The shortest time between two checks when a page's name just failed to look up.
    pub const FAILED_GAP_MS: u64 = 10_000;
    /// The shortest time between two notices, so a flaky network doesn't nag.
    pub const NOTICE_GAP_MS: u64 = 5 * 60_000;

    /// Nothing checked, nothing said.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether to check now (`now` in milliseconds on any steady clock); true also counts the check as made.
    pub fn check_due(&mut self, now: u64) -> bool {
        if self.checked_at.is_some_and(|at| now.saturating_sub(at) < Self::CHECK_GAP_MS) {
            return false;
        }
        self.checked_at = Some(now);
        true
    }

    /// Whether to check now because a page's name failed to look up: sooner than [`Outage::check_due`] would, so a
    /// service that went away is noticed with the first page it fails. True also counts the check as made.
    pub fn check_due_after_failure(&mut self, now: u64) -> bool {
        if self.checked_at.is_some_and(|at| now.saturating_sub(at) < Self::FAILED_GAP_MS) {
            return false;
        }
        self.checked_at = Some(now);
        true
    }

    /// A chosen service answered: a later outage is news.
    pub fn answered(&mut self) {
        self.told = false;
    }

    /// No chosen service answered. Whether to say so now; `on_screen` is whether anyone would see it (true then
    /// counts as said).
    pub fn unanswered(&mut self, now: u64, on_screen: bool) -> bool {
        if self.told || self.told_at.is_some_and(|at| now.saturating_sub(at) < Self::NOTICE_GAP_MS) || !on_screen {
            return false;
        }
        self.told = true;
        self.told_at = Some(now);
        true
    }

    /// The network changed: the next page load checks again at once.
    pub fn network_changed(&mut self) {
        self.checked_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_https_addresses_are_kept() {
        for good in [
            "https://dns.example/dns-query",
            "https://dns.example/",
            "https://dns.example:8443/q?x=1",
            "https://192.0.2.53/dns-query",
            "https://[2001:db8::53]/dns-query",
        ] {
            assert_eq!(DohAddress::parse(good).as_ref().map(DohAddress::as_str), Some(good));
        }
        for bad in [
            "",
            "quad9",
            "http://dns.example/dns-query",
            "tls://dns.example",
            "192.0.2.53",
            "https://",
            "https://dns.example",
            "https://DNS.example/dns-query",
            "https://user@dns.example/dns-query",
            "https://dns.example/dns-query#x",
            "https://dns.example/dns-query{?dns}",
            "https://dns.example/dns query",
            "https://dns.example/\n",
            " https://dns.example/",
        ] {
            assert_eq!(DohAddress::parse(bad), None, "{bad:?}");
        }
        assert_eq!(DohAddress::parse(&format!("https://dns.example/{}", "a".repeat(MAX_ADDRESS))), None);
        assert_eq!(
            DohAddress::parse("https://dns.example:8443/q").map(|a| a.host().to_owned()).as_deref(),
            Some("dns.example")
        );
    }

    #[test]
    fn a_typed_address_is_tidied_or_refused() {
        let typed = |t: &str| DohAddress::from_typed(t).map(|a| a.as_str().to_owned());
        assert_eq!(typed("  https://dns.example/dns-query "), Some("https://dns.example/dns-query".to_owned()));
        assert_eq!(typed("HTTPS://DNS.Example/dns-query"), Some("https://dns.example/dns-query".to_owned()));
        assert_eq!(typed("dns.example/dns-query"), Some("https://dns.example/dns-query".to_owned()));
        assert_eq!(typed("dns.example"), Some("https://dns.example/".to_owned()));
        assert_eq!(typed("https://9.9.9.9/dns-query"), Some("https://9.9.9.9/dns-query".to_owned()));
        for bad in [
            "",
            "   ",
            "https://",
            "tls://dns.example",
            "http://dns.example/dns-query",
            "192.0.2.53",
            "192.0.2.53:5353",
            "[2001:db8::53]",
            "2001:db8::53",
            "dns.example/a b",
            "https://dns.example/{?dns}",
        ] {
            assert_eq!(typed(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_choice_reads_back_as_it_was_stored() {
        assert_eq!(Choice::from_stored(""), Choice::System);
        assert_eq!(Choice::from_stored("quad9").name(), Some("Quad9"));
        assert_eq!(Choice::from_stored("quad9").stored(), "quad9");
        let custom = Choice::from_stored("https://dns.example/dns-query");
        assert_eq!(custom.stored(), "https://dns.example/dns-query");
        assert_eq!(custom.name(), Some("dns.example"));
        assert_eq!(custom.endpoints(), ["https://dns.example/dns-query"]);
        // Unknown services and other kinds of DNS read as the system's.
        for other in ["no-such-service", "tls://dns.example", "192.0.2.53", "Quad9"] {
            assert_eq!(Choice::from_stored(other), Choice::System, "{other}");
        }
        assert_eq!(Choice::System.name(), None);
        assert!(Choice::System.endpoints().is_empty());
    }

    #[test]
    fn the_engine_is_given_main_then_fallback() {
        let off = setup("", "", false);
        assert_eq!((off.mode, off.addresses.len()), (Mode::System, 0));

        let both = setup("uncensoreddns", "quad9", false);
        assert_eq!(both.mode, Mode::Only);
        assert_eq!(
            both.addresses,
            [
                "https://anycast.uncensoreddns.org/dns-query",
                "https://unicast.uncensoreddns.org/dns-query",
                "https://dns.quad9.net/dns-query"
            ]
        );
        // The system's DNS standing in: the engine is told so, whatever is chosen.
        assert_eq!(setup("quad9", "", true).mode, Mode::System);
        // The same service twice is asked once; a fallback alone is the only service.
        assert_eq!(setup("quad9", "quad9", false).addresses, ["https://dns.quad9.net/dns-query"]);
        assert_eq!(setup("", "https://dns.example/q", false).addresses, ["https://dns.example/q"]);
        assert_eq!(setup("gone-service", "quad9", false).addresses, ["https://dns.quad9.net/dns-query"]);
        assert_eq!(chosen("quad9", "quad9").len(), 1);
        assert_eq!(chosen("controld", "controld-ads").len(), 2);
    }

    #[test]
    fn a_test_needs_a_real_answer_with_an_address() -> Result<(), Malformed> {
        let query = test_query()?;
        let mut answer = query.clone();
        answer[2] = 0x81;
        answer[3] = 0x80;
        // No error, but no address either.
        assert_eq!(test_verdict(&answer), Err(NoAnswer::Code(0)));
        answer[7] = 1;
        answer.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 1]);
        assert_eq!(test_verdict(&answer), Ok(()));
        answer[3] = 0x82;
        assert_eq!(test_verdict(&answer), Err(NoAnswer::Code(2)));
        assert_eq!(test_verdict(&query), Err(NoAnswer::Malformed(Malformed::NotAnAnswer)));
        assert_eq!(test_verdict(b"<html>"), Err(NoAnswer::Malformed(Malformed::Short)));
        assert_eq!(NoAnswer::Code(2).to_string(), "DNS error 2");
        assert_eq!(NoAnswer::Unreached("timed out".to_owned()).to_string(), "timed out");
        assert_eq!(NoAnswer::Code(2).code(), "dns-error 2");
        assert_eq!(NoAnswer::Unreached("Host not found".to_owned()).code(), "unreached Host not found");
        assert_eq!(NoAnswer::Malformed(Malformed::NotAnAnswer).code(), "not-an-answer");
        Ok(())
    }

    /// A DNS answer to the test question with one address.
    fn good() -> Vec<u8> {
        let mut answer = test_query().expect("the test name can be asked");
        answer[2] = 0x81;
        answer[3] = 0x80;
        answer[7] = 1;
        answer.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 1]);
        answer
    }

    #[test]
    fn a_test_asks_every_service_at_once_and_each_address_in_turn() {
        let (mut asking, first) = Asking::start(chosen("uncensoreddns", "quad9"), true);
        assert_eq!(
            first,
            [
                Ask { row: 0, address: "https://anycast.uncensoreddns.org/dns-query".to_owned() },
                Ask { row: 1, address: "https://dns.quad9.net/dns-query".to_owned() },
            ]
        );
        assert!(!asking.is_done());
        // The first address fails: the service's second one is asked.
        let next = asking.answer(0, Err("timed out"), 5000);
        assert_eq!(next, [Ask { row: 0, address: "https://unicast.uncensoreddns.org/dns-query".to_owned() }]);
        assert!(asking.answer(1, Ok(&good()), 40).is_empty());
        assert!(!asking.is_done());
        assert!(asking.answer(0, Ok(&good()), 30).is_empty());
        assert!(asking.is_done());
        assert_eq!(asking.rows()[0].outcome, Some(Ok(())));
        assert_eq!((asking.rows()[0].ms, asking.rows()[1].ms), (5030, 40));
        // A late or repeated reply changes nothing.
        assert!(asking.answer(0, Err("late"), 9).is_empty());
        assert!(asking.answer(7, Err("no such row"), 9).is_empty());
        assert_eq!(asking.rows()[0].ms, 5030);
    }

    #[test]
    fn a_service_with_no_address_left_keeps_its_last_failure() {
        let (mut asking, _) = Asking::start(chosen("quad9", "https://dns.example/q"), true);
        assert!(asking.answer(0, Ok(b"<html>"), 12).is_empty());
        assert!(asking.answer(1, Err("host not found"), 3).is_empty());
        assert!(asking.is_done());
        assert!(!asking.any_answered());
        assert_eq!(asking.rows()[0].outcome, Some(Err(NoAnswer::Malformed(Malformed::Short))));
        assert_eq!(asking.rows()[1].outcome, Some(Err(NoAnswer::Unreached("host not found".to_owned()))));
    }

    #[test]
    fn a_check_asks_the_fallback_only_when_the_main_is_silent() {
        let (mut asking, first) = Asking::start(chosen("quad9", "cloudflare"), false);
        assert_eq!(first, [Ask { row: 0, address: "https://dns.quad9.net/dns-query".to_owned() }]);
        assert!(asking.answer(0, Ok(&good()), 20).is_empty());
        assert!(asking.is_done() && asking.any_answered());

        let (mut asking, _) = Asking::start(chosen("quad9", "cloudflare"), false);
        let next = asking.answer(0, Err("timed out"), 5000);
        assert_eq!(next, [Ask { row: 1, address: "https://cloudflare-dns.com/dns-query".to_owned() }]);
        assert!(!asking.is_done());
        assert!(asking.answer(1, Err("timed out"), 5000).is_empty());
        assert!(asking.is_done() && !asking.any_answered());

        let (asking, none) = Asking::start(Vec::new(), false);
        assert!(none.is_empty() && asking.is_done() && !asking.any_answered());
    }

    #[test]
    fn home_names_are_told_from_the_rest() {
        for home in [
            "nas",
            "printer.local",
            "router.lan",
            "box.home.arpa",
            "tv.internal",
            "pc.localdomain",
            "a.home",
            "NAS.Lan",
            "nas.",
        ] {
            assert!(is_home_name(home), "{home}");
        }
        for other in
            ["example.com", "localhost", "app.localhost", "192.168.1.1", "::1", "", "lan.example", "homelocal.example"]
        {
            assert!(!is_home_name(other), "{other}");
        }
        assert_eq!(home_host("http://nas:8096/web/").as_deref(), Some("nas"));
        assert_eq!(home_host("https://router.lan/").as_deref(), Some("router.lan"));
        for other in [
            "https://example.com/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "http://localhost:8080/",
            "ftp://nas/",
            "nas",
        ] {
            assert_eq!(home_host(other), None, "{other}");
        }
    }

    #[test]
    fn the_system_stands_in_only_for_an_outage_or_a_home_name_and_never_when_strict() {
        let mut standby = Standby::new(false);
        assert!(!standby.system_for_now());
        // A service was reached: nothing changes.
        assert!(!standby.checked(true));
        // None could be: the system's DNS takes over, once.
        assert!(standby.checked(false));
        assert!(standby.system_for_now() && standby.is_silent());
        assert!(!standby.checked(false));
        // A home page meanwhile changes nothing, and keeps the system's DNS when the services are back.
        assert!(!standby.opening(true));
        assert!(!standby.checked(true));
        assert!(standby.system_for_now());
        assert!(standby.opening(false));
        assert!(!standby.system_for_now());

        let mut strict = Standby::new(true);
        assert!(!strict.checked(false));
        assert!(!strict.opening(true));
        assert!(!strict.system_for_now() && strict.is_silent() && strict.is_strict());
    }

    #[test]
    fn a_service_that_answers_with_an_error_was_reached() {
        let mut refused = good();
        refused[3] = 0x85;
        let (mut asking, _) = Asking::start(chosen("quad9", "cloudflare"), false);
        // The main refuses the test name: the fallback is asked, and is silent.
        assert_eq!(asking.answer(0, Ok(&refused), 20).len(), 1);
        assert!(asking.answer(1, Err("timed out"), 5000).is_empty());
        assert!(asking.is_done() && !asking.any_answered() && asking.any_reached());

        let (mut asking, _) = Asking::start(chosen("quad9", ""), false);
        assert!(asking.answer(0, Ok(b"<html>"), 20).is_empty());
        assert!(asking.is_done() && !asking.any_reached());
    }

    #[test]
    fn checks_are_spaced_and_an_outage_is_said_once() {
        let mut outage = Outage::new();
        assert!(outage.check_due(1_000));
        assert!(!outage.check_due(1_000 + Outage::CHECK_GAP_MS - 1));
        assert!(outage.check_due(1_000 + Outage::CHECK_GAP_MS));

        // Nobody to see it: not said, and still to say.
        assert!(!outage.unanswered(2_000, false));
        assert!(outage.unanswered(3_000, true));
        // Said once for this outage.
        assert!(!outage.unanswered(3_000 + Outage::NOTICE_GAP_MS, true));
        // Back, then out again within the gap: quiet. After the gap: said again.
        outage.answered();
        assert!(!outage.unanswered(3_000 + Outage::NOTICE_GAP_MS - 1, true));
        assert!(outage.unanswered(3_000 + Outage::NOTICE_GAP_MS, true));

        outage.network_changed();
        assert!(outage.check_due(3_000 + Outage::NOTICE_GAP_MS));

        // A name that failed asks for a check sooner, but not at once after one.
        let mut outage = Outage::new();
        assert!(outage.check_due(0));
        assert!(!outage.check_due_after_failure(Outage::FAILED_GAP_MS - 1));
        assert!(outage.check_due_after_failure(Outage::FAILED_GAP_MS));
        assert!(!outage.check_due(Outage::FAILED_GAP_MS + 1));
    }
}
