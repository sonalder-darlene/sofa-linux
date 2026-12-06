//! Pages never start other apps: an address that only another program could open (`mailto:`, `tel:`, a store or an
//! app's own scheme) is not followed. Web addresses and the kinds of address the web engine shows itself go on as
//! before.

/// What happens to an address a page wants to go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaving {
    /// The web engine shows it itself: a web page, or one of the engine's own kinds of address.
    Stays,
    /// An app link that names a web page to use where the app can't be opened: that page is loaded instead.
    Fallback(String),
    /// Only another app could open it: not followed.
    OtherApp,
}

/// The kinds of address the web engine handles itself, besides `http` and `https`.
const INSIDE: &[&str] = &[
    "about",
    "blob",
    "chrome",
    "chrome-error",
    "chrome-extension",
    "data",
    "devtools",
    "file",
    "filesystem",
    "javascript",
    "qrc",
    "view-source",
];

/// What to do with `url`, an address a page (or a frame in it) is about to load.
#[must_use]
pub fn leaving(url: &str) -> Leaving {
    let Some(scheme) = scheme(url) else { return Leaving::Stays };
    if scheme.eq_ignore_ascii_case("http")
        || scheme.eq_ignore_ascii_case("https")
        || INSIDE.iter().any(|inside| scheme.eq_ignore_ascii_case(inside))
    {
        return Leaving::Stays;
    }
    if scheme.eq_ignore_ascii_case("intent") {
        // Never the app; the page's own web fallback if it has one.
        return web_fallback(url).map_or(Leaving::OtherApp, Leaving::Fallback);
    }
    Leaving::OtherApp
}

/// The scheme of `url`, when it has one: letters, digits, `+`, `-` and `.` before the first colon, starting with a
/// letter. An address without one is relative, and stays where it is.
fn scheme(url: &str) -> Option<&str> {
    let (scheme, _) = url.trim_start().split_once(':')?;
    let mut bytes = scheme.bytes();
    let first_is_letter = bytes.next().is_some_and(|b| b.is_ascii_alphabetic());
    (first_is_letter && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))).then_some(scheme)
}

/// The web page an `intent:` address names for browsers that can't open the app (`S.browser_fallback_url=…` among
/// the `;`-separated parts after `#Intent;`), when it is a web address.
fn web_fallback(url: &str) -> Option<String> {
    let (_, extras) = url.split_once("#Intent;")?;
    let encoded = extras.split(';').find_map(|part| part.strip_prefix("S.browser_fallback_url="))?;
    let fallback = percent_decode(encoded);
    let lower = fallback.get(..8).unwrap_or(&fallback).to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")).then_some(fallback)
}

/// `text` with its `%XX` escapes read; anything that isn't one stays as written, and bytes that aren't UTF-8 become
/// the replacement character.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .filter(|pair| pair.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        if let Some(byte) = escaped {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_pages_and_the_engines_own_addresses_stay() {
        for url in [
            "https://example.com/",
            "HTTP://example.com/",
            "about:blank",
            "data:text/html,hello",
            "blob:https://example.com/1234",
            "javascript:void(0)",
            "file:///tmp/page.html",
            "view-source:https://example.com/",
            "chrome-error://chromewebdata/",
            "chrome-extension://abcdef/index.html",
            "/relative/path",
            "page.html?x=a:b",
            "",
            "//example.com/x",
        ] {
            assert_eq!(leaving(url), Leaving::Stays, "{url}");
        }
    }

    #[test]
    fn addresses_for_other_apps_are_not_followed() {
        for url in [
            "mailto:someone@example.com",
            "tel:+41000000000",
            "sms:123",
            "market://details?id=org.example.app",
            "magnet:?xt=urn:btih:abc",
            "steam://run/1",
            "MAILTO:someone@example.com",
            "web+thing:abc",
            "ftp://example.com/file",
            "  mailto:someone@example.com",
        ] {
            assert_eq!(leaving(url), Leaving::OtherApp, "{url}");
        }
    }

    #[test]
    fn an_app_link_goes_to_its_web_fallback_only() {
        let with = "intent://example.org/x#Intent;scheme=https;package=org.example.app;\
                    S.browser_fallback_url=https%3A%2F%2Fexample.org%2Fweb%3Fa%3D1;end";
        assert_eq!(leaving(with), Leaving::Fallback("https://example.org/web?a=1".to_owned()));
        let plain = "intent://x#Intent;S.browser_fallback_url=http://example.org/;end";
        assert_eq!(leaving(plain), Leaving::Fallback("http://example.org/".to_owned()));
        // No fallback, or one that isn't a web page: nothing opens.
        for url in [
            "intent://example.org/x#Intent;scheme=https;package=org.example.app;end",
            "intent://x#Intent;S.browser_fallback_url=market%3A%2F%2Fdetails;end",
            "intent://x#Intent;S.browser_fallback_url=javascript%3Aalert(1);end",
            "intent://x#Intent;S.browser_fallback_url=;end",
            "intent://x?S.browser_fallback_url=https://example.org/",
            "intent:#Intent;B.browser_fallback_url=https://example.org/;end",
        ] {
            assert_eq!(leaving(url), Leaving::OtherApp, "{url}");
        }
    }

    #[test]
    fn escapes_are_read_and_broken_ones_left_alone() {
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("%C3%A9"), "é");
        assert_eq!(percent_decode("%ff"), "\u{fffd}");
        assert_eq!(percent_decode("%+1"), "%+1");
    }
}
