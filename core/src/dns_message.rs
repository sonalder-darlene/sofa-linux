//! The DNS wire format (RFC 1035), just enough to test a DNS service: one A or AAAA question out, the addresses and
//! the shortest TTL back. A CNAME chain needs no work: a resolver puts the final addresses in the answer section
//! too, so every A or AAAA record in it is taken.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The record type for IPv4 addresses.
pub const A: u8 = 1;
/// The record type for IPv6 addresses.
pub const AAAA: u8 = 28;
/// The answer code of an answer without an error.
pub const NOERROR: u8 = 0;
/// The answer code for "the server failed".
pub const SERVFAIL: u8 = 2;
/// The answer code for "no such name".
pub const NXDOMAIN: u8 = 3;

/// What went wrong with a name or a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Malformed {
    /// The name has an empty or over-long label, is too long, or isn't ASCII.
    Name,
    /// The message ends before what it announces.
    Short,
    /// The message is a question, not an answer.
    NotAnAnswer,
    /// The answer was cut short by the server.
    Truncated,
    /// A name inside the message is not laid out as names are.
    Label,
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "a name that can't be asked",
            Self::Short => "a DNS message cut short",
            Self::NotAnAnswer => "not a DNS answer",
            Self::Truncated => "a DNS answer cut short by the server",
            Self::Label => "a badly formed DNS name",
        })
    }
}

impl std::error::Error for Malformed {}

/// What a resolver said. `ttl` is in seconds, the smallest of the records taken (0 when none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The answer code (`NOERROR`, `SERVFAIL`, `NXDOMAIN`…).
    pub rcode: u8,
    /// Every A and AAAA record of the answer section.
    pub addresses: Vec<IpAddr>,
    /// The shortest time, in seconds, any of them may be kept.
    pub ttl: u32,
}

/// A query for `host`'s `kind` records ([`A`] or [`AAAA`]) with recursion desired. The id is 0, as RFC 8484 asks
/// over HTTPS, so that identical queries are cached alike.
///
/// # Errors
///
/// The name can't be encoded: an empty or over-long label, too long as a whole, or not ASCII.
pub fn query(host: &str, kind: u8) -> Result<Vec<u8>, Malformed> {
    // Id 0, flags: recursion desired, one question.
    let mut out = vec![0, 0, 0x01, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    let name = host.strip_suffix('.').unwrap_or(host);
    for label in name.split('.') {
        let bytes = label.as_bytes();
        let length = u8::try_from(bytes.len()).ok().filter(|n| (1..=63).contains(n)).ok_or(Malformed::Name)?;
        if !label.is_ascii() {
            return Err(Malformed::Name);
        }
        out.push(length);
        out.extend_from_slice(bytes);
    }
    out.push(0);
    if out.len() > 12 + 255 {
        return Err(Malformed::Name);
    }
    // QTYPE, QCLASS IN.
    out.extend_from_slice(&[0, kind, 0, 1]);
    Ok(out)
}

/// Reads a response.
///
/// # Errors
///
/// Anything malformed, so a broken server counts as a failure, never as "no such site".
pub fn parse(msg: &[u8]) -> Result<Answer, Malformed> {
    let u16_at = |i: usize| -> Result<usize, Malformed> {
        let pair = msg.get(i..i + 2).ok_or(Malformed::Short)?;
        Ok(usize::from(pair[0]) << 8 | usize::from(pair[1]))
    };
    if msg.len() < 12 {
        return Err(Malformed::Short);
    }
    if msg[2] & 0x80 == 0 {
        return Err(Malformed::NotAnAnswer);
    }
    if msg[2] & 0x02 != 0 {
        return Err(Malformed::Truncated);
    }
    let rcode = msg[3] & 0x0f;
    let questions = u16_at(4)?;
    let answers = u16_at(6)?;
    let mut i = 12;
    for _ in 0..questions {
        i = skip_name(msg, i)? + 4;
    }
    let mut addresses = Vec::new();
    let mut ttl = u32::MAX;
    for _ in 0..answers {
        i = skip_name(msg, i)?;
        let kind = u16_at(i)?;
        let class = u16_at(i + 2)?;
        let record_ttl = u32::try_from(u16_at(i + 4)? << 16 | u16_at(i + 6)?).unwrap_or(u32::MAX);
        let length = u16_at(i + 8)?;
        i += 10;
        let data = msg.get(i..i + length).ok_or(Malformed::Short)?;
        let address = match (class, u8::try_from(kind)) {
            (1, Ok(A)) => <[u8; 4]>::try_from(data).ok().map(|b| IpAddr::V4(Ipv4Addr::from(b))),
            (1, Ok(AAAA)) => <[u8; 16]>::try_from(data).ok().map(|b| IpAddr::V6(Ipv6Addr::from(b))),
            _ => None,
        };
        if let Some(address) = address {
            addresses.push(address);
            ttl = ttl.min(record_ttl);
        }
        i += length;
    }
    let ttl = if addresses.is_empty() { 0 } else { ttl };
    Ok(Answer { rcode, addresses, ttl })
}

/// The index just past the name at `start`: labels, ending in a zero byte or a two-byte pointer.
fn skip_name(msg: &[u8], start: usize) -> Result<usize, Malformed> {
    let mut i = start;
    loop {
        let length = usize::from(*msg.get(i).ok_or(Malformed::Short)?);
        if length == 0 {
            return Ok(i + 1);
        } else if length & 0xc0 == 0xc0 {
            return Ok(i + 2);
        } else if length & 0xc0 != 0 {
            return Err(Malformed::Label);
        }
        i += 1 + length;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer to `query` with `rcode` and these records (`(type, ttl, data)`), each named by a pointer to the
    /// question.
    fn answer(query: &[u8], rcode: u8, records: &[(u8, u32, &[u8])]) -> Vec<u8> {
        let mut msg = query.to_vec();
        msg[2] = 0x81;
        msg[3] = 0x80 | rcode;
        msg[7] = u8::try_from(records.len()).expect("few records");
        for (kind, ttl, data) in records {
            msg.extend_from_slice(&[0xc0, 12, 0, *kind, 0, 1]);
            msg.extend_from_slice(&ttl.to_be_bytes());
            msg.extend_from_slice(&u16::try_from(data.len()).expect("short data").to_be_bytes());
            msg.extend_from_slice(data);
        }
        msg
    }

    #[test]
    fn a_query_is_laid_out_as_the_wire_format_says() -> Result<(), Malformed> {
        let q = query("example.com", A)?;
        assert_eq!(&q[..12], &[0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&q[12..], b"\x07example\x03com\x00\x00\x01\x00\x01");
        assert_eq!(query("example.com.", AAAA)?[q.len() - 3], AAAA);
        Ok(())
    }

    #[test]
    fn names_that_cant_be_asked_are_refused() {
        assert_eq!(query("", A), Err(Malformed::Name));
        assert_eq!(query("a..b", A), Err(Malformed::Name));
        assert_eq!(query(&"a".repeat(64), A), Err(Malformed::Name));
        assert_eq!(query("exämple.com", A), Err(Malformed::Name));
        let long = vec!["a".repeat(63); 4].join(".");
        assert_eq!(query(&long, A), Err(Malformed::Name));
        assert!(query(&"a".repeat(63), A).is_ok());
    }

    #[test]
    fn addresses_and_the_shortest_ttl_are_read() -> Result<(), Malformed> {
        let q = query("example.com", A)?;
        let cname: &[u8] = b"\x03www\xc0\x0c";
        let msg = answer(
            &q,
            NOERROR,
            &[(5, 30, cname), (A, 300, &[93, 184, 215, 14]), (A, 120, &[192, 0, 2, 1]), (AAAA, 600, &[0x20; 16])],
        );
        let read = parse(&msg)?;
        assert_eq!(read.rcode, NOERROR);
        assert_eq!(read.ttl, 120);
        assert_eq!(read.addresses.len(), 3);
        assert_eq!(read.addresses[0], IpAddr::V4(Ipv4Addr::new(93, 184, 215, 14)));
        Ok(())
    }

    #[test]
    fn an_error_answer_keeps_its_code_and_has_no_address() -> Result<(), Malformed> {
        let q = query("nowhere.example", A)?;
        let read = parse(&answer(&q, NXDOMAIN, &[]))?;
        assert_eq!((read.rcode, read.addresses.len(), read.ttl), (NXDOMAIN, 0, 0));
        assert_eq!(parse(&answer(&q, SERVFAIL, &[]))?.rcode, SERVFAIL);
        Ok(())
    }

    #[test]
    fn a_broken_message_is_a_failure_never_an_answer() -> Result<(), Malformed> {
        let q = query("example.com", A)?;
        assert_eq!(parse(&q), Err(Malformed::NotAnAnswer));
        assert_eq!(parse(&q[..11]), Err(Malformed::Short));
        let full = answer(&q, NOERROR, &[(A, 60, &[192, 0, 2, 1])]);
        for cut in 12..full.len() {
            assert_eq!(parse(&full[..cut]), Err(Malformed::Short), "cut at {cut}");
        }
        let mut truncated = full.clone();
        truncated[2] |= 0x02;
        assert_eq!(parse(&truncated), Err(Malformed::Truncated));
        let mut label = full;
        label[12] = 0x80;
        assert_eq!(parse(&label), Err(Malformed::Label));
        // A record of the wrong size for its type is skipped, not read as an address.
        let odd = answer(&q, NOERROR, &[(A, 60, &[1, 2, 3])]);
        assert_eq!(parse(&odd)?.addresses.len(), 0);
        Ok(())
    }
}
