//! The files Sofa fetches itself: a filter list, a bookmarks file at a web address, and the like.
//!
//! Such a file is asked for by no page, so the rules for it live here: which addresses may be asked at all
//! ([`FetchRequest::new`]), which addresses a fetch may be sent on to ([`FetchRequest::check_hop`], asked again for
//! every redirect before that address is contacted), how large the file may be, and what to say in plain words when
//! it didn't come ([`FetchError`]). The fetching itself is the web engine's, so a fetch takes the same road to the
//! network as a page does.

use std::fmt;

use url::Url;

/// One file to fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRequest {
    address: String,
    max_bytes: u64,
    plain_http: bool,
}

impl FetchRequest {
    /// A request for the file at `address`, at most `max_bytes` long. Only `https://` addresses are taken; with
    /// `plain_http` (development builds, to fetch from a test server) `http://` ones too.
    ///
    /// # Errors
    ///
    /// The address isn't one, has no host, carries a user name or password, or isn't `https://`.
    pub fn new(address: &str, max_bytes: u64, plain_http: bool) -> Result<Self, FetchError> {
        let parsed = Url::parse(address.trim()).map_err(|_| FetchError::BadAddress)?;
        if !matches!(parsed.scheme(), "https" | "http") {
            return Err(FetchError::NotHttps);
        }
        if parsed.host_str().is_none_or(str::is_empty) || !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(FetchError::BadAddress);
        }
        let request = Self { address: parsed.into(), max_bytes, plain_http };
        request.check_hop(&request.address)?;
        Ok(request)
    }

    /// The address to ask, as the engine gets it.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The largest file taken, in bytes.
    #[must_use]
    pub const fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// The host asked, for messages.
    #[must_use]
    pub fn host(&self) -> String {
        host_of(&self.address)
    }

    /// Whether this fetch may ask `url`: its own address, or one a server sent it on to.
    ///
    /// # Errors
    ///
    /// [`FetchError::NotHttps`] for anything but `https://` (and `http://` where the request allows it);
    /// [`FetchError::Downgrade`] for an `http://` address when the fetch began as `https://`.
    pub fn check_hop(&self, url: &str) -> Result<(), FetchError> {
        let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
        if scheme.eq_ignore_ascii_case("https") {
            Ok(())
        } else if scheme.eq_ignore_ascii_case("http") {
            if self.address.starts_with("https:") {
                Err(FetchError::Downgrade)
            } else if self.plain_http {
                Ok(())
            } else {
                Err(FetchError::NotHttps)
            }
        } else {
            Err(FetchError::NotHttps)
        }
    }
}

/// The host of `url` as messages name it; "" when it has none.
#[must_use]
pub fn host_of(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

/// What `typed` means as the address of a file to fetch: `example.com/file` (typed with or without the `https://`
/// a field starts with) means https. `None` for nothing typed.
#[must_use]
pub fn typed_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    // The field starts with "https://"; an address pasted after it has the scheme twice.
    let typed =
        typed.strip_prefix("https://https://").map_or_else(|| typed.to_owned(), |rest| format!("https://{rest}"));
    if typed.is_empty() || typed == "https://" {
        None
    } else if typed.contains("://") {
        Some(typed)
    } else {
        Some(format!("https://{typed}"))
    }
}

/// Why the web engine gave up on a fetch, as far as it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The request rules refused an address before it was asked ([`FetchRequest::check_hop`], the request policy).
    Refused,
    /// The file is larger than the request takes.
    TooLarge,
    /// Nothing came for too long.
    TimedOut,
    /// The server couldn't be found or reached.
    Unreachable,
    /// No network.
    Offline,
    /// The server has nothing at that address.
    NotFound,
    /// The server refuses to give the file.
    Forbidden,
    /// The server answered with an error of its own.
    ServerError,
    /// No secure connection could be made (a certificate problem).
    Secure,
    /// The file couldn't be kept on this computer.
    Disk,
    /// Sofa is closing.
    Cancelled,
    /// Anything else.
    Other,
}

/// Why a file wasn't fetched, in plain words: `Display` for a log line or a longer message, [`FetchError::sentence`]
/// to show on its own (after "Couldn't add the list." and the like). [`FetchError::code`] is what is stored instead,
/// so the words can be made again later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Not an `https://` address.
    NotHttps,
    /// Not an address Sofa can fetch.
    BadAddress,
    /// A server sent the fetch from `https://` on to `http://`.
    Downgrade,
    /// Sofa's own rules block the host (a site filter).
    Blocked(String),
    /// The file is too large.
    TooLarge,
    /// The server took too long.
    TimedOut,
    /// The host wasn't found or didn't answer.
    Unreachable(String),
    /// No network connection.
    Offline,
    /// Nothing at that address.
    NotFound,
    /// The server refused.
    Forbidden,
    /// The server failed.
    ServerError,
    /// No secure connection.
    Secure,
    /// The file couldn't be written or read here.
    Disk,
    /// Sofa is closing.
    Cancelled,
    /// The engine gave no reason Sofa knows.
    Other,
}

impl FetchError {
    /// The error for what the engine reported about a fetch from `host`; `refused` is what the rules said when they
    /// refused an address of this fetch.
    #[must_use]
    pub fn from_failure(failure: Failure, host: &str, refused: Option<Self>) -> Self {
        match failure {
            Failure::Refused => refused.unwrap_or_else(|| Self::Blocked(host.to_owned())),
            Failure::TooLarge => Self::TooLarge,
            Failure::TimedOut => Self::TimedOut,
            Failure::Unreachable => Self::Unreachable(host.to_owned()),
            Failure::Offline => Self::Offline,
            Failure::NotFound => Self::NotFound,
            Failure::Forbidden => Self::Forbidden,
            Failure::ServerError => Self::ServerError,
            Failure::Secure => Self::Secure,
            Failure::Disk => Self::Disk,
            Failure::Cancelled => Self::Cancelled,
            Failure::Other => Self::Other,
        }
    }

    /// A short code for this error, to keep beside a list as the reason its last update failed.
    #[must_use]
    pub fn code(&self) -> String {
        match self {
            Self::NotHttps => "not-https".to_owned(),
            Self::BadAddress => "bad-address".to_owned(),
            Self::Downgrade => "downgrade".to_owned(),
            Self::Blocked(host) => format!("blocked {host}"),
            Self::TooLarge => "too-large".to_owned(),
            Self::TimedOut => "timed-out".to_owned(),
            Self::Unreachable(host) => format!("unreachable {host}"),
            Self::Offline => "offline".to_owned(),
            Self::NotFound => "not-found".to_owned(),
            Self::Forbidden => "forbidden".to_owned(),
            Self::ServerError => "server-error".to_owned(),
            Self::Secure => "secure".to_owned(),
            Self::Disk => "disk".to_owned(),
            Self::Cancelled => "cancelled".to_owned(),
            Self::Other => "other".to_owned(),
        }
    }

    /// The error a stored [`FetchError::code`] stands for; `None` for text that isn't one.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let (word, host) = code.split_once(' ').unwrap_or((code, ""));
        // A host comes back from a file: only what a host name can hold is shown again.
        let host = || host.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
        let host = || host().take(253).collect::<String>();
        Some(match word {
            "not-https" => Self::NotHttps,
            "bad-address" => Self::BadAddress,
            "downgrade" => Self::Downgrade,
            "blocked" => Self::Blocked(host()),
            "too-large" => Self::TooLarge,
            "timed-out" => Self::TimedOut,
            "unreachable" => Self::Unreachable(host()),
            "offline" => Self::Offline,
            "not-found" => Self::NotFound,
            "forbidden" => Self::Forbidden,
            "server-error" => Self::ServerError,
            "secure" => Self::Secure,
            "disk" => Self::Disk,
            "cancelled" => Self::Cancelled,
            "other" => Self::Other,
            _ => return None,
        })
    }
}

impl FetchError {
    /// This error as one sentence for the screen: capital first, full stop last.
    #[must_use]
    pub fn sentence(&self) -> String {
        sentence(&self.to_string())
    }
}

/// `words` as a sentence: its first letter a capital, a full stop at the end.
#[must_use]
pub fn sentence(words: &str) -> String {
    let mut chars = words.trim().chars();
    let Some(first) = chars.next() else { return String::new() };
    let mut out: String = first.to_uppercase().chain(chars).collect();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotHttps => f.write_str("only https:// addresses are allowed"),
            Self::BadAddress => f.write_str("this isn't a web address Sofa can fetch"),
            Self::Downgrade => f.write_str("the server sent Sofa on to an address that isn't secure (http://)"),
            Self::Blocked(host) if host.is_empty() => f.write_str("blocked by Site filters"),
            Self::Blocked(host) => write!(f, "blocked by Site filters ({host})"),
            Self::TooLarge => f.write_str("the file is too large"),
            Self::TimedOut => f.write_str("the server took too long to answer"),
            Self::Unreachable(host) if host.is_empty() => f.write_str("the server wasn't found or didn't answer"),
            Self::Unreachable(host) => write!(f, "couldn't reach {host}: it wasn't found or didn't answer"),
            Self::Offline => f.write_str("there is no network connection"),
            Self::NotFound => f.write_str("there's nothing at this address"),
            Self::Forbidden => f.write_str("the server refused to give the file"),
            Self::ServerError => f.write_str("the server answered with an error"),
            Self::Secure => f.write_str("couldn't make a secure connection to the server"),
            Self::Disk => f.write_str("the file couldn't be kept on this computer"),
            Self::Cancelled => f.write_str("stopped because Sofa was closing"),
            Self::Other => f.write_str("the file couldn't be fetched"),
        }
    }
}

impl std::error::Error for FetchError {}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn only_https_addresses_are_fetched() {
        let request = FetchRequest::new(" https://lists.example/easy.txt ", MB, false).expect("an https address");
        assert_eq!(request.address(), "https://lists.example/easy.txt");
        assert_eq!(request.host(), "lists.example");
        assert_eq!(request.max_bytes(), MB);
        assert_eq!(FetchRequest::new("http://lists.example/a.txt", MB, false), Err(FetchError::NotHttps));
        assert_eq!(FetchRequest::new("ftp://lists.example/a.txt", MB, true), Err(FetchError::NotHttps));
        assert_eq!(FetchRequest::new("file:///etc/passwd", MB, true), Err(FetchError::NotHttps));
        assert_eq!(FetchRequest::new("lists.example/a.txt", MB, false), Err(FetchError::BadAddress));
        assert_eq!(FetchRequest::new("", MB, false), Err(FetchError::BadAddress));
        assert_eq!(FetchRequest::new("https://user:pw@lists.example/a", MB, false), Err(FetchError::BadAddress));
    }

    #[test]
    fn plain_http_is_for_development_only() {
        let request = FetchRequest::new("http://127.0.0.1:9165/list.txt", MB, true).expect("allowed here");
        assert_eq!(request.check_hop("http://127.0.0.1:9165/other.txt"), Ok(()));
        assert_eq!(request.check_hop("https://lists.example/other.txt"), Ok(()));
    }

    #[test]
    fn a_redirect_is_checked_like_the_first_address() {
        let secure = FetchRequest::new("https://lists.example/a.txt", MB, false).expect("an https address");
        assert_eq!(secure.check_hop("https://cdn.example/a.txt"), Ok(()));
        assert_eq!(secure.check_hop("HTTPS://cdn.example/a.txt"), Ok(()));
        assert_eq!(secure.check_hop("http://cdn.example/a.txt"), Err(FetchError::Downgrade));
        assert_eq!(secure.check_hop("data:text/plain,x"), Err(FetchError::NotHttps));
        assert_eq!(secure.check_hop("nonsense"), Err(FetchError::NotHttps));
        // Even where plain http may be asked, a fetch that began secure stays secure.
        let secure = FetchRequest::new("https://lists.example/a.txt", MB, true).expect("an https address");
        assert_eq!(secure.check_hop("http://cdn.example/a.txt"), Err(FetchError::Downgrade));
    }

    #[test]
    fn a_typed_address_means_https() {
        assert_eq!(typed_address("example.com/list.txt").as_deref(), Some("https://example.com/list.txt"));
        assert_eq!(typed_address(" https://example.com/a ").as_deref(), Some("https://example.com/a"));
        assert_eq!(typed_address("https://https://example.com/a").as_deref(), Some("https://example.com/a"));
        assert_eq!(typed_address("http://example.com/a").as_deref(), Some("http://example.com/a"));
        assert_eq!(typed_address("https://"), None);
        assert_eq!(typed_address("  "), None);
    }

    #[test]
    fn what_the_engine_reports_becomes_an_error_with_the_host() {
        let from = |failure| FetchError::from_failure(failure, "lists.example", None);
        assert_eq!(from(Failure::Unreachable), FetchError::Unreachable("lists.example".to_owned()));
        assert_eq!(from(Failure::Refused), FetchError::Blocked("lists.example".to_owned()));
        assert_eq!(from(Failure::NotFound), FetchError::NotFound);
        // What the rules said when they refused wins over the bare "refused".
        assert_eq!(
            FetchError::from_failure(Failure::Refused, "lists.example", Some(FetchError::Downgrade)),
            FetchError::Downgrade
        );
        assert_eq!(FetchError::from_failure(Failure::TooLarge, "h", Some(FetchError::Downgrade)), FetchError::TooLarge);
    }

    #[test]
    fn errors_read_as_plain_sentences() {
        let all = [
            FetchError::NotHttps,
            FetchError::BadAddress,
            FetchError::Downgrade,
            FetchError::Blocked("bad.example".to_owned()),
            FetchError::Blocked(String::new()),
            FetchError::TooLarge,
            FetchError::TimedOut,
            FetchError::Unreachable("lists.example".to_owned()),
            FetchError::Unreachable(String::new()),
            FetchError::Offline,
            FetchError::NotFound,
            FetchError::Forbidden,
            FetchError::ServerError,
            FetchError::Secure,
            FetchError::Disk,
            FetchError::Cancelled,
            FetchError::Other,
        ];
        for error in &all {
            let text = error.sentence();
            assert!(text.starts_with(char::is_uppercase), "{text}");
            assert!(text.ends_with('.') && !error.to_string().ends_with('.'), "{text}");
            assert!(!text.contains("ERR_") && !text.contains("Error"), "{text}");
            // Stored as a code, the same sentence comes back.
            assert_eq!(FetchError::from_code(&error.code()).as_ref(), Some(error));
        }
        assert_eq!(
            FetchError::Unreachable("lists.example".to_owned()).sentence(),
            "Couldn't reach lists.example: it wasn't found or didn't answer."
        );
        assert_eq!(FetchError::Blocked("bad.example".to_owned()).sentence(), "Blocked by Site filters (bad.example).");
        assert_eq!(sentence(" no rules found "), "No rules found.");
        assert_eq!(sentence("done!"), "Done!");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn a_stored_code_never_brings_odd_text_back() {
        assert_eq!(FetchError::from_code("no rules found"), None);
        assert_eq!(
            FetchError::from_code("unreachable <b>x</b>.example"),
            Some(FetchError::Unreachable("bxb.example".to_owned()))
        );
    }
}
