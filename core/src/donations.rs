//! The addresses Settings → Support Sofa shows, each with its QR code (a picture in the app's resources, named by
//! the coin's id). Sofa only shows them: a donation goes from the donor's wallet straight to the address.

/// One way to donate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coin {
    /// Names the coin's QR picture; never changes.
    pub id: &'static str,
    /// The address a wallet pays.
    pub address: &'static str,
}

/// The coins, in the order they are listed.
pub const COINS: &[Coin] = &[
    Coin {
        id: "btc",
        address: "sp1qqglkmsmm6fkxzmnjtzzlyfshur2w80zlmaddvq497lesc569aahekqe9h5fvpjn53yz9hfjgc5f872acxx8pqf2jp8pypl3vth4ten4a3s5p9jrv",
    },
    Coin { id: "lightning", address: "sonalder@cake.cash" },
    Coin {
        id: "xmr",
        address: "469dA6keA9w9EfensKZJnaZCmqQY4foXedwnN98Sm7QVeJeXTMR7EAU913oPqzFRVJes8uyYQWixm6oqH3i37Vyf1NbomdG",
    },
    Coin {
        id: "zec",
        address: "u1paq3l7dms04sml8r4gp40hdh8wu73hlj70rafmyay23rx2rr6kynx2t0dgge2m6nsu6rcsl4xnhp255t3qv062jfrrw3jx4uygkasts8",
    },
    Coin { id: "eth", address: "0xC88455aa2b489Ba83Ed9606EA9627466C37C4D5a" },
];

/// A long address cut to its first and last characters, for a row's second line.
#[must_use]
pub fn short(address: &str) -> String {
    let chars: Vec<char> = address.chars().collect();
    if chars.len() <= 24 {
        return address.to_owned();
    }
    let head: String = chars.iter().take(12).collect();
    let tail: String = chars.iter().skip(chars.len() - 8).collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_coin_has_an_address_of_its_kind() {
        let shape: &[(&str, &str, usize)] =
            &[("btc", "sp1q", 116), ("lightning", "", 18), ("xmr", "4", 95), ("zec", "u1", 106), ("eth", "0x", 42)];
        assert_eq!(COINS.len(), shape.len());
        for (coin, (id, prefix, length)) in COINS.iter().zip(shape) {
            assert_eq!(coin.id, *id);
            assert!(coin.address.starts_with(prefix), "{id}");
            assert_eq!(coin.address.len(), *length, "{id}");
            assert!(coin.address.bytes().all(|b| b.is_ascii_graphic()), "{id}");
        }
        assert!(COINS[1].address.contains('@'));
    }

    #[test]
    fn a_long_address_is_cut_to_its_ends() {
        assert_eq!(short("sonalder@cake.cash"), "sonalder@cake.cash");
        assert_eq!(short(COINS[4].address), "0xC88455aa2b…C37C4D5a");
        assert_eq!(short(&"a".repeat(24)), "a".repeat(24));
    }
}
