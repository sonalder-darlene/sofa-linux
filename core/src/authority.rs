//! The small text rules the address screens share: the host and port of an address's authority, and a prefix test that
//! ignores ASCII case. Kept in one place so what the address field accepts and what a saved page accepts agree.

/// An address's authority, `host` or `host:port`, split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostPort<'a> {
    /// The host as written: a name, an IPv4 address, or an IPv6 address without its brackets.
    pub host: &'a str,
    /// Whether the host was written in brackets (an IPv6 address).
    pub bracketed: bool,
    /// The port digits, when there is a port.
    pub port: Option<&'a str>,
}

/// The longest IPv6 address text (`0000:…:0000` with an IPv4 tail).
const MAX_IPV6: usize = 45;

/// Splits `s` (an authority without user info, path, query or fragment) into host and port, or `None` when it isn't
/// one: a name (any script, for IDN), an IPv4 address or a bracketed IPv6 address, then an optional port of one to
/// five digits.
pub(crate) fn host_port(s: &str) -> Option<HostPort<'_>> {
    const BAD: &[char] = &['<', '>', '"', '\\', '{', '}', '|', '^', '`', '%', '@'];
    if let Some(rest) = s.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        let hex_or_dot = |c: char| c.is_ascii_hexdigit() || c == ':' || c == '.';
        if inside.len() > MAX_IPV6 || !inside.contains(':') || !inside.chars().all(hex_or_dot) {
            return None;
        }
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return None,
        };
        return port_ok(port).then_some(HostPort { host: inside, bracketed: true, port });
    }
    let (host, port) = match s.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (s, None),
    };
    if host.is_empty()
        || host.starts_with('.')
        || host.chars().any(|c| c.is_whitespace() || c == '[' || c == ']' || BAD.contains(&c))
    {
        return None;
    }
    port_ok(port).then_some(HostPort { host, bracketed: false, port })
}

fn port_ok(port: Option<&str>) -> bool {
    port.is_none_or(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `s` starts with the ASCII `prefix`, in any case.
pub(crate) fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// `s` without the ASCII `prefix` (in any case), or `None` when it doesn't start with it.
pub(crate) fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    // The prefixes are ASCII, so a match ends on a char boundary.
    starts_with_ignore_case(s, prefix).then(|| &s[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_ports_split() {
        assert_eq!(host_port("example.com"), Some(HostPort { host: "example.com", bracketed: false, port: None }));
        assert_eq!(host_port("nas:5000"), Some(HostPort { host: "nas", bracketed: false, port: Some("5000") }));
        assert_eq!(host_port("[::1]"), Some(HostPort { host: "::1", bracketed: true, port: None }));
        assert_eq!(host_port("[::1]:8080"), Some(HostPort { host: "::1", bracketed: true, port: Some("8080") }));
        assert_eq!(host_port("[2001:db8::1]:80").map(|h| h.host), Some("2001:db8::1"));
    }

    #[test]
    fn things_that_are_not_authorities_are_refused() {
        for bad in [
            "",
            ":80",
            "host:",
            "host:123456",
            "host:8a",
            "[::1",
            "[::1]x",
            "[]",
            "[1]",
            "[xyz:1]",
            "a b",
            ".x",
            "a@b",
            "::1",
            "2001:db8::1",
        ] {
            assert_eq!(host_port(bad), None, "{bad}");
        }
    }

    #[test]
    fn prefixes_ignore_case() {
        assert!(starts_with_ignore_case("HTTPS://x", "https://"));
        assert!(!starts_with_ignore_case("htt", "https://"));
        assert_eq!(strip_prefix_ignore_case("HtTp://x", "http://"), Some("x"));
        assert_eq!(strip_prefix_ignore_case("ftp://x", "http://"), None);
        // A multi-byte letter right after a short input can't cut a character in half.
        assert!(!starts_with_ignore_case("é", "ab"));
    }
}
