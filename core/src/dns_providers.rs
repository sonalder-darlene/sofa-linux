//! The built-in choices for Custom DNS: DNS over HTTPS services in four privacy tiers, ranked from most to least
//! private, and in that rank order inside each tier too.
//!
//! The order is a ranking and is locked by a test. Addresses were checked against each service's own pages and
//! answered over DNS over HTTPS in November 2026; the "about" lines summarise each one's privacy policy as published
//! then. Re-check both before changing anything here.

/// How private a service is, from most to least.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// "Private".
    Private,
    /// "Private with trade-offs".
    TradeOffs,
    /// "Limited privacy".
    Limited,
    /// "Utility-first".
    Utility,
}

impl Tier {
    /// The four tiers in rank order.
    pub const ALL: [Self; 4] = [Self::Private, Self::TradeOffs, Self::Limited, Self::Utility];

    /// The name the screens look the tier's words up by.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::TradeOffs => "trade_offs",
            Self::Limited => "limited",
            Self::Utility => "utility",
        }
    }

    /// The tier's colour, `#rrggbb`.
    #[must_use]
    pub fn color(self) -> &'static str {
        match self {
            Self::Private => "#35b26f",
            Self::TradeOffs => "#f2a33a",
            Self::Limited => "#e8702a",
            Self::Utility => "#e5484d",
        }
    }
}

/// One built-in choice: one variant of one service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// What Settings stores.
    pub id: &'static str,
    /// The service's name.
    pub name: &'static str,
    /// What this variant blocks, or that it blocks nothing: the name the screens look the words up by.
    pub variant: &'static str,
    /// Who runs it and what it keeps: the name the screens look the words up by.
    pub about: &'static str,
    /// Its privacy tier.
    pub tier: Tier,
    /// Its DNS over HTTPS addresses, asked in order.
    pub endpoints: &'static [&'static str],
}

const fn provider(
    id: &'static str,
    name: &'static str,
    variant: &'static str,
    about: &'static str,
    tier: Tier,
    endpoints: &'static [&'static str],
) -> Provider {
    Provider { id, name, variant, about, tier, endpoints }
}

/// Every built-in choice, in rank order.
pub const ALL: &[Provider] = &[
    // Private
    provider("quad9", "Quad9", "blocks_malware", "quad9", Tier::Private, &["https://dns.quad9.net/dns-query"]),
    provider("quad9-unfiltered", "Quad9", "unfiltered", "quad9", Tier::Private, &["https://dns10.quad9.net/dns-query"]),
    provider(
        "uncensoreddns",
        "UncensoredDNS",
        "unfiltered",
        "uncensoreddns",
        Tier::Private,
        &["https://anycast.uncensoreddns.org/dns-query", "https://unicast.uncensoreddns.org/dns-query"],
    ),
    provider(
        "digitalegesellschaft",
        "Digitale Gesellschaft",
        "unfiltered",
        "digitalegesellschaft",
        Tier::Private,
        &["https://dns.digitale-gesellschaft.ch/dns-query"],
    ),
    provider(
        "hagezi",
        "HaGeZi DNS",
        "blocks_ads_malware",
        "hagezi",
        Tier::Private,
        // Three servers with the same lists.
        &[
            "https://root.hagezi.org/dns-query",
            "https://wurzn.hagezi.org/dns-query",
            "https://juuri.hagezi.org/dns-query",
        ],
    ),
    provider(
        "hagezi-threats",
        "HaGeZi DNS",
        "blocks_malware",
        "hagezi",
        Tier::Private,
        &["https://ctif.hagezi.org/dns-query"],
    ),
    provider(
        "dnsforge",
        "dnsforge.de",
        "blocks_ads_malware",
        "dnsforge",
        Tier::Private,
        &["https://dnsforge.de/dns-query"],
    ),
    provider(
        "dnsforge-family",
        "dnsforge.de",
        "blocks_family_safesearch",
        "dnsforge",
        Tier::Private,
        &["https://clean.dnsforge.de/dns-query"],
    ),
    provider(
        "dnsforge-unfiltered",
        "dnsforge.de",
        "unfiltered",
        "dnsforge",
        Tier::Private,
        &["https://blank.dnsforge.de/dns-query"],
    ),
    // Private with trade-offs
    provider(
        "cloudflare",
        "Cloudflare 1.1.1.1",
        "unfiltered",
        "cloudflare",
        Tier::TradeOffs,
        &["https://cloudflare-dns.com/dns-query"],
    ),
    provider(
        "cloudflare-malware",
        "Cloudflare 1.1.1.2",
        "blocks_malware",
        "cloudflare",
        Tier::TradeOffs,
        &["https://security.cloudflare-dns.com/dns-query"],
    ),
    provider(
        "cloudflare-family",
        "Cloudflare 1.1.1.3",
        "blocks_malware_adult",
        "cloudflare",
        Tier::TradeOffs,
        &["https://family.cloudflare-dns.com/dns-query"],
    ),
    provider("dnssb", "DNS.SB", "unfiltered", "dnssb", Tier::TradeOffs, &["https://doh.sb/dns-query"]),
    provider(
        "adguard",
        "AdGuard DNS",
        "blocks_ads",
        "adguard",
        Tier::TradeOffs,
        &["https://dns.adguard-dns.com/dns-query"],
    ),
    provider(
        "adguard-unfiltered",
        "AdGuard DNS",
        "unfiltered",
        "adguard",
        Tier::TradeOffs,
        &["https://unfiltered.adguard-dns.com/dns-query"],
    ),
    provider(
        "cleanbrowsing",
        "CleanBrowsing",
        "blocks_malware",
        "cleanbrowsing",
        Tier::TradeOffs,
        &["https://doh.cleanbrowsing.org/doh/security-filter/"],
    ),
    provider(
        "cleanbrowsing-family",
        "CleanBrowsing",
        "blocks_family_cleanbrowsing",
        "cleanbrowsing",
        Tier::TradeOffs,
        &["https://doh.cleanbrowsing.org/doh/family-filter/"],
    ),
    // Limited privacy
    provider(
        "bancuh",
        "Bancuh",
        "blocks_family_safesearch",
        "bancuh",
        Tier::Limited,
        // No shared host name: one server per name, all with the same filter.
        &[
            "https://fr-dns1.bancuh.com/dns-query",
            "https://fr-dns2.bancuh.com/dns-query",
            "https://us-dns1.bancuh.com/dns-query",
            "https://sg-dns1.bancuh.com/dns-query",
            "https://jp-dns1.bancuh.com/dns-query",
        ],
    ),
    provider("tiarap", "Tiarap", "blocks_ads_malware", "tiarap", Tier::Limited, &["https://doh.tiar.app/dns-query"]),
    provider("controld", "Control D", "unfiltered", "controld", Tier::Limited, &["https://freedns.controld.com/p0"]),
    provider(
        "controld-malware",
        "Control D",
        "blocks_malware",
        "controld",
        Tier::Limited,
        &["https://freedns.controld.com/p1"],
    ),
    provider(
        "controld-ads",
        "Control D",
        "blocks_ads",
        "controld",
        Tier::Limited,
        &["https://freedns.controld.com/p2"],
    ),
    // Utility-first
    provider("google", "Google Public DNS", "unfiltered", "google", Tier::Utility, &["https://dns.google/dns-query"]),
    provider(
        "dns4eu",
        "DNS4EU",
        "blocks_malware",
        "dns4eu",
        Tier::Utility,
        &["https://protective.joindns4.eu/dns-query"],
    ),
    provider(
        "dns4eu-ads",
        "DNS4EU",
        "blocks_ads_malware",
        "dns4eu",
        Tier::Utility,
        &["https://noads.joindns4.eu/dns-query"],
    ),
    provider(
        "dns4eu-unfiltered",
        "DNS4EU",
        "unfiltered_court",
        "dns4eu",
        Tier::Utility,
        &["https://unfiltered.joindns4.eu/dns-query"],
    ),
    provider("opendns", "OpenDNS", "blocks_phishing", "opendns", Tier::Utility, &["https://doh.opendns.com/dns-query"]),
    provider(
        "opendns-family",
        "OpenDNS FamilyShield",
        "blocks_adult",
        "opendns",
        Tier::Utility,
        &["https://doh.familyshield.opendns.com/dns-query"],
    ),
    provider(
        "dnsforfamily",
        "DNS for Family",
        "blocks_family_safesearch",
        "dnsforfamily",
        Tier::Utility,
        &["https://dns-doh.dnsforfamily.com/dns-query"],
    ),
    provider(
        "dnsforfamily-no-safesearch",
        "DNS for Family",
        "blocks_family",
        "dnsforfamily",
        Tier::Utility,
        &["https://dns-doh-no-safe-search.dnsforfamily.com/dns-query"],
    ),
];

/// The built-in choice stored as `id`.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static Provider> {
    ALL.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dns::DohAddress;

    #[test]
    fn the_ranking_keeps_its_order() {
        let services: Vec<&str> = ALL.iter().map(|p| p.name).collect::<Vec<_>>();
        let mut ranked = services.clone();
        ranked.dedup();
        assert_eq!(
            ranked,
            [
                "Quad9",
                "UncensoredDNS",
                "Digitale Gesellschaft",
                "HaGeZi DNS",
                "dnsforge.de",
                "Cloudflare 1.1.1.1",
                "Cloudflare 1.1.1.2",
                "Cloudflare 1.1.1.3",
                "DNS.SB",
                "AdGuard DNS",
                "CleanBrowsing",
                "Bancuh",
                "Tiarap",
                "Control D",
                "Google Public DNS",
                "DNS4EU",
                "OpenDNS",
                "OpenDNS FamilyShield",
                "DNS for Family",
            ]
        );
        // Tiers never go back up the ranking.
        let tiers: Vec<usize> =
            ALL.iter().map(|p| Tier::ALL.iter().position(|t| *t == p.tier).unwrap_or(usize::MAX)).collect();
        assert!(tiers.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(ALL.iter().filter(|p| p.tier == Tier::Private).count(), 9);
        assert_eq!(ALL.len(), 30);
    }

    #[test]
    fn ids_are_unique_and_never_look_like_an_address() {
        for (i, p) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|q| q.id != p.id), "{}", p.id);
            assert!(p.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", p.id);
            assert_eq!(by_id(p.id), Some(p));
        }
        assert_eq!(by_id("no-such-service"), None);
        assert_eq!(by_id(""), None);
    }

    #[test]
    fn every_address_is_a_plain_https_one() {
        for p in ALL {
            assert!(!p.endpoints.is_empty(), "{}", p.id);
            for endpoint in p.endpoints {
                let parsed = DohAddress::parse(endpoint);
                assert_eq!(parsed.as_ref().map(DohAddress::as_str), Some(*endpoint), "{}", p.id);
            }
        }
    }
}
