//! `Dns`, the QML singleton for Custom DNS ([`sofa_core::dns`]): what the DNS screens list, the choice handed to the
//! web engine, Settings' Test and the check that the chosen services still answer.
//!
//! The settings themselves stay with `Session`; this object is given their values. The questions it wants sent go
//! out as `ask` signals (the window passes them to the C++ `DohClient`) and come back through `answer`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        /// Qt's list of strings.
        type QStringList = cxx_qt_lib::QStringList;

        include!("sofa/dns.h");

        /// Tells the web engine how to look names up: with the DNS over HTTPS services at `addresses` only, or
        /// (`secure` false) with the system's DNS; false when it refuses.
        #[namespace = "sofa"]
        #[cxx_name = "setDnsMode"]
        fn set_dns_mode(secure: bool, addresses: &QStringList) -> bool;

        /// Whether the web engine reaches sites through a proxy.
        #[namespace = "sofa"]
        #[cxx_name = "proxyInUse"]
        fn proxy_in_use() -> bool;
    }

    extern "RustQt" {
        /// Custom DNS.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Dns = super::DnsRust;

        /// The built-in services in rank order, as JSON: `[{id, name, variant, about, tier, color}]`.
        #[qinvokable]
        fn providers(&self) -> QString;
        /// A stored choice as JSON: `{kind: "system" | "provider" | "custom", name, variant, tier, address}`.
        #[qinvokable]
        fn describe(&self, choice: &QString) -> QString;
        /// A typed DNS over HTTPS address as Settings stores it, or "" when Sofa can't use it.
        #[qinvokable]
        fn typed(&self, text: &QString) -> QString;
        /// Hands the choice (the stored `main` and `fallback`, and "never use the system's DNS") to the web engine.
        /// False when the engine refused it.
        #[qinvokable]
        fn apply(self: Pin<&mut Self>, main: &QString, fallback: &QString, strict: bool) -> bool;
        /// Whether a proxy looks names up instead of the DNS chosen here.
        #[qinvokable]
        #[cxx_name = "proxyInUse"]
        fn proxy_in_use(&self) -> bool;
        /// Looks one name up with each chosen service on its own; `tested` follows.
        #[qinvokable]
        fn test(self: Pin<&mut Self>);
        /// A page started loading: time, now and then, to check that the chosen services still answer.
        #[qinvokable]
        #[cxx_name = "pageStarted"]
        fn page_started(self: Pin<&mut Self>);
        /// The page itself is going to `address`: a name of the home network is looked up by the system's DNS.
        #[qinvokable]
        fn opening(self: Pin<&mut Self>, address: &QString);
        /// A page's name could not be looked up: time to check, soon, whether the chosen services are still there.
        #[qinvokable]
        #[cxx_name = "lookupFailed"]
        fn lookup_failed(self: Pin<&mut Self>);
        /// The network changed: what was learned about the chosen services on the old one is forgotten.
        #[qinvokable]
        #[cxx_name = "networkChanged"]
        fn network_changed(self: Pin<&mut Self>);
        /// The reply to an `ask`: the DNS message in hexadecimal, or `error` saying why there is none. `on_screen`:
        /// whether Sofa's window can be seen now.
        #[qinvokable]
        fn answer(self: Pin<&mut Self>, token: i32, error: &QString, answer: &QString, ms: i32, on_screen: bool);

        /// Post the DNS message `query` (hexadecimal) to `address`, and call `answer` with `token`.
        #[qsignal]
        fn ask(self: Pin<&mut Self>, token: i32, address: QString, query: QString);
        /// How each chosen service did in `test`, as JSON: `[{name, variant, ok, ms, reason}]`, `reason` a code
        /// (`dnsReason` in texts.js).
        #[qsignal]
        fn tested(self: Pin<&mut Self>, results: QString);
        /// No chosen service answers; `strict`: sites won't load until one does.
        #[qsignal]
        fn unreachable(self: Pin<&mut Self>, strict: bool);
        /// The system's DNS took over from the chosen services, which can't be reached: a page whose name just
        /// failed can be loaded again.
        #[qsignal]
        #[cxx_name = "systemTookOver"]
        fn system_took_over(self: Pin<&mut Self>);
    }
}

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Instant;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QStringList};
use serde_json::{Value, json};
use sofa_core::dns::{self, Ask, Asking, Choice, Mode, Outage, Setup, Standby};
use sofa_core::dns_providers;
use sofa_core::settings::{KeyFile, SETTINGS};

use crate::paths;
use crate::reply::text;

/// Which run of questions a reply belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    /// Settings' Test.
    Test,
    /// The check that the chosen services still answer.
    Check,
}

/// State behind [`qobject::Dns`].
#[derive(Debug)]
pub struct DnsRust {
    /// The stored choices, as last applied.
    main: String,
    fallback: String,
    /// The services in use, main first.
    chosen: Vec<Choice>,
    /// When the system's DNS stands in for them.
    standby: Standby,
    outage: Outage,
    started: Instant,
    test: Option<Asking>,
    check: Option<Asking>,
    /// The questions out: token → the run and the row it is for.
    awaited: HashMap<i32, (Run, usize)>,
    next_token: i32,
}

impl Default for DnsRust {
    fn default() -> Self {
        let settings = saved();
        Self {
            main: settings.get("dns_main").to_owned(),
            fallback: settings.get("dns_fallback").to_owned(),
            chosen: dns::chosen(settings.get("dns_main"), settings.get("dns_fallback")),
            standby: Standby::new(settings.get("dns_strict") == "true"),
            outage: Outage::new(),
            started: Instant::now(),
            test: None,
            check: None,
            awaited: HashMap::new(),
            next_token: 1,
        }
    }
}

fn saved() -> KeyFile {
    KeyFile::load(paths::config_dir().map(|d| d.join("settings.conf")), SETTINGS)
}

/// Hands `setup` to the web engine; false when it refused.
fn hand_over(setup: &Setup) -> bool {
    let mut addresses = QStringList::default();
    for address in &setup.addresses {
        addresses.append(QString::from(address.as_str()));
    }
    qobject::set_dns_mode(setup.mode == Mode::Only, &addresses)
}

/// Hands the saved choice to the web engine, before the first page loads. Nothing to do while no service is chosen:
/// the engine then asks the system's DNS, as it does on its own.
pub fn apply_saved() {
    let settings = saved();
    let setup = dns::setup(settings.get("dns_main"), settings.get("dns_fallback"), false);
    if setup.mode != Mode::System && !hand_over(&setup) {
        eprintln!(
            "sofa-tv-browser: the web engine refused the DNS services chosen in Settings; it uses the system's DNS"
        );
    }
}

/// With `SOFA_DEBUG_DNS=1`, who is asked and how each check ended go to the error output. Never a site's name.
fn debug(what: impl FnOnce() -> String) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("SOFA_DEBUG_DNS").is_some_and(|v| v == "1")) {
        eprintln!("sofa-tv-browser: dns: {}", what());
    }
}

/// `bytes` in hexadecimal.
fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String can't fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// The bytes `hex` stands for, or `None` when it isn't hexadecimal.
fn from_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) || !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect()
}

/// What the screens show for a stored choice.
fn description(choice: &Choice) -> Value {
    match choice {
        Choice::System => json!({ "kind": "system", "name": "" }),
        Choice::Provider(p) => {
            json!({ "kind": "provider", "name": p.name, "variant": p.variant, "tier": p.tier.id() })
        }
        Choice::Custom(address) => json!({ "kind": "custom", "name": address.host(), "address": address.as_str() }),
    }
}

impl qobject::Dns {
    fn providers(&self) -> QString {
        let list: Vec<Value> = dns_providers::ALL
            .iter()
            .map(|p| {
                json!({
                    "id": p.id, "name": p.name, "variant": p.variant, "about": p.about,
                    "tier": p.tier.id(), "color": p.tier.color(),
                })
            })
            .collect();
        text(&Value::Array(list))
    }

    fn describe(&self, choice: &QString) -> QString {
        text(&description(&Choice::from_stored(&String::from(choice))))
    }

    fn typed(&self, text: &QString) -> QString {
        dns::DohAddress::from_typed(&String::from(text)).map(|a| QString::from(a.as_str())).unwrap_or_default()
    }

    fn apply(self: Pin<&mut Self>, main: &QString, fallback: &QString, strict: bool) -> bool {
        let (main, fallback) = (String::from(main), String::from(fallback));
        let mut this = self.rust_mut();
        this.chosen = dns::chosen(&main, &fallback);
        // A new choice: what the old one did is forgotten, and replies still on their way are dropped.
        this.standby = Standby::new(strict);
        this.outage = Outage::new();
        this.check = None;
        this.awaited.retain(|_, (run, _)| *run != Run::Check);
        this.main = main;
        this.fallback = fallback;
        hand_over(&dns::setup(&this.main, &this.fallback, false))
    }

    fn opening(self: Pin<&mut Self>, address: &QString) {
        let home = dns::home_host(&String::from(address)).is_some();
        let mut this = self.rust_mut();
        if this.standby.opening(home) {
            this.hand_over_now();
        }
    }

    fn lookup_failed(mut self: Pin<&mut Self>) {
        let now = self.now();
        let mut this = self.as_mut().rust_mut();
        if this.chosen.is_empty() || this.check.is_some() || !this.outage.check_due_after_failure(now) {
            return;
        }
        self.start_check();
    }

    fn network_changed(mut self: Pin<&mut Self>) {
        let now = self.now();
        let mut this = self.as_mut().rust_mut();
        this.outage.network_changed();
        // While the system's DNS stands in, the chosen services get their chance on the new network at once.
        if this.standby.is_silent() && this.check.is_none() && !this.chosen.is_empty() && this.outage.check_due(now) {
            self.start_check();
        }
    }

    fn proxy_in_use(&self) -> bool {
        qobject::proxy_in_use()
    }

    fn test(mut self: Pin<&mut Self>) {
        let (asking, asks) = Asking::start(self.chosen.clone(), true);
        {
            let mut this = self.as_mut().rust_mut();
            this.awaited.retain(|_, (run, _)| *run != Run::Test);
            this.test = Some(asking);
        }
        self.as_mut().send(Run::Test, asks);
        self.finish_test();
    }

    fn page_started(mut self: Pin<&mut Self>) {
        let now = self.now();
        let mut this = self.as_mut().rust_mut();
        if this.chosen.is_empty() || this.check.is_some() || !this.outage.check_due(now) {
            return;
        }
        self.start_check();
    }

    /// Asks the chosen services, one after the other, whether they are there.
    fn start_check(mut self: Pin<&mut Self>) {
        let mut this = self.as_mut().rust_mut();
        let (asking, asks) = Asking::start(this.chosen.clone(), false);
        this.check = Some(asking);
        self.send(Run::Check, asks);
    }

    fn answer(mut self: Pin<&mut Self>, token: i32, error: &QString, answer: &QString, ms: i32, on_screen: bool) {
        let Some((run, row)) = self.as_mut().rust_mut().awaited.remove(&token) else { return };
        let error = String::from(error);
        let message = from_hex(&String::from(answer));
        let reply = match (&message, error.is_empty()) {
            (Some(message), true) => Ok(message.as_slice()),
            (None, true) => Err("not a DNS answer"),
            (_, false) => Err(error.as_str()),
        };
        let ms = u64::try_from(ms).unwrap_or(0);
        let mut this = self.as_mut().rust_mut();
        let asking = match run {
            Run::Test => this.test.as_mut(),
            Run::Check => this.check.as_mut(),
        };
        let Some(asking) = asking else { return };
        let asks = asking.answer(row, reply, ms);
        self.as_mut().send(run, asks);
        match run {
            Run::Test => self.finish_test(),
            Run::Check => self.finish_check(on_screen),
        }
    }

    /// Milliseconds since this object was made.
    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Sends `asks` out, each under a token of its own.
    fn send(mut self: Pin<&mut Self>, run: Run, asks: Vec<Ask>) {
        let Ok(query) = dns::test_query() else { return };
        let query = to_hex(&query);
        for ask in asks {
            let token = {
                let mut this = self.as_mut().rust_mut();
                let token = this.next_token;
                this.next_token = token.checked_add(1).unwrap_or(1);
                this.awaited.insert(token, (run, ask.row));
                token
            };
            self.as_mut().ask(token, QString::from(ask.address.as_str()), QString::from(query.as_str()));
        }
    }

    /// Reports the test once every service is settled.
    fn finish_test(mut self: Pin<&mut Self>) {
        if !self.test.as_ref().is_some_and(Asking::is_done) {
            return;
        }
        let Some(asking) = self.as_mut().rust_mut().test.take() else { return };
        let results: Vec<Value> = asking
            .rows()
            .iter()
            .map(|row| {
                let mut line = description(&row.choice);
                line["ok"] = json!(row.outcome == Some(Ok(())));
                line["ms"] = json!(row.ms);
                line["reason"] = match &row.outcome {
                    Some(Err(why)) => json!(why.code()),
                    _ => json!(""),
                };
                line
            })
            .collect();
        self.tested(text(&Value::Array(results)));
    }

    /// Ends the check once it is settled: silence from every chosen service is said, when someone can see it.
    fn finish_check(mut self: Pin<&mut Self>, on_screen: bool) {
        if !self.check.as_ref().is_some_and(Asking::is_done) {
            return;
        }
        let now = self.now();
        let mut this = self.as_mut().rust_mut();
        let Some(asking) = this.check.take() else { return };
        this.awaited.retain(|_, (run, _)| *run != Run::Check);
        // A service that answers, even with an error, is there: its word stands and nothing else is asked.
        let reached = asking.any_reached();
        debug(|| {
            if reached {
                return "check: a chosen service is there".to_owned();
            }
            let why: Vec<String> = asking
                .rows()
                .iter()
                .filter_map(|row| row.outcome.as_ref()?.as_ref().err().map(ToString::to_string))
                .collect();
            format!("check: no chosen service can be reached ({})", why.join("; "))
        });
        let changed = this.standby.checked(reached);
        if changed {
            this.hand_over_now();
        }
        if reached {
            this.outage.answered();
            return;
        }
        let tell = this.outage.unanswered(now, on_screen);
        let strict = this.standby.is_strict();
        if tell {
            self.as_mut().unreachable(strict);
        }
        if changed {
            self.system_took_over();
        }
    }
}

impl DnsRust {
    /// Tells the web engine who looks names up now: the chosen services, or the system's DNS standing in.
    fn hand_over_now(&self) {
        let system = self.standby.system_for_now();
        debug(|| {
            (if system { "the system's DNS is asked for now" } else { "the chosen services are asked" }).to_owned()
        });
        if !hand_over(&dns::setup(&self.main, &self.fallback, self.standby.system_for_now())) {
            eprintln!("sofa-tv-browser: the web engine refused a change of DNS");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_go_to_hexadecimal_and_back() {
        assert_eq!(to_hex(&[0, 1, 0xab, 0xff]), "0001abff");
        assert_eq!(from_hex("0001ABff"), Some(vec![0, 1, 0xab, 0xff]));
        assert_eq!(from_hex(""), Some(Vec::new()));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
        assert_eq!(from_hex("é1"), None);
        assert_eq!(from_hex("+f"), None);
    }

    #[test]
    fn a_choice_is_described_for_the_screens() {
        assert_eq!(description(&Choice::from_stored(""))["kind"], "system");
        let quad9 = description(&Choice::from_stored("quad9"));
        assert_eq!((quad9["name"].as_str(), quad9["tier"].as_str()), (Some("Quad9"), Some("private")));
        let custom = description(&Choice::from_stored("https://dns.example/q"));
        assert_eq!((custom["kind"].as_str(), custom["name"].as_str()), (Some("custom"), Some("dns.example")));
    }
}
