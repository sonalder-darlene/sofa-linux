//! How many requests ad blocking stopped, per site, for the count Sofa's menu shows on a page ("12 blocked").
//!
//! The web engine says for which site a request was made, not for which tab, so the count is kept by site (the
//! registrable domain) until the tab showing that site collects it ([`BlockedCounts::take`]). A tab adds what it
//! collects to its own number and starts again at zero with each new page.

use std::sync::{Mutex, PoisonError};

use crate::sites;

/// The most sites counted at once; past it the site counted longest ago is forgotten. Counts nobody collects (a
/// page in a tab closed since) end that way.
const MAX_SITES: usize = 64;

/// Blocked requests, counted by the site they were made for.
#[derive(Debug, Default)]
pub struct BlockedCounts {
    // The site counted most recently last.
    sites: Mutex<Vec<(String, u32)>>,
}

impl BlockedCounts {
    /// One more request blocked on the page at `page`. An address without a site isn't counted.
    pub fn note(&self, page: &str) {
        let Some(site) = sites::registrable_domain(page) else { return };
        // Each change is one push or one remove, so a lock poisoned by a panic elsewhere holds a whole list.
        let mut counted = self.sites.lock().unwrap_or_else(PoisonError::into_inner);
        let so_far = counted.iter().position(|(s, _)| *s == site).map_or(0, |at| counted.remove(at).1);
        if counted.len() >= MAX_SITES {
            counted.remove(0);
        }
        counted.push((site, so_far.saturating_add(1)));
    }

    /// How many requests were blocked on the site of the page at `page` since it was last asked; asking starts the
    /// count again.
    pub fn take(&self, page: &str) -> u32 {
        let Some(site) = sites::registrable_domain(page) else { return 0 };
        let mut counted = self.sites.lock().unwrap_or_else(PoisonError::into_inner);
        counted.iter().position(|(s, _)| *s == site).map_or(0, |at| counted.remove(at).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_counted_by_site_until_collected() {
        let counts = BlockedCounts::default();
        counts.note("https://news.example/");
        counts.note("https://www.news.example/story?id=1");
        counts.note("https://other.example/");
        // The engine names the site; the tab asks with its page's address.
        assert_eq!(counts.take("https://news.example/story?id=1"), 2);
        assert_eq!(counts.take("https://news.example/"), 0);
        assert_eq!(counts.take("https://other.example/x"), 1);
        assert_eq!(counts.take("https://never.example/"), 0);
    }

    #[test]
    fn addresses_without_a_site_are_not_counted() {
        let counts = BlockedCounts::default();
        counts.note("");
        counts.note("about:blank");
        counts.note("data:text/html,x");
        assert_eq!(counts.take(""), 0);
        assert_eq!(counts.take("about:blank"), 0);
    }

    #[test]
    fn the_site_counted_longest_ago_is_forgotten_first() {
        let counts = BlockedCounts::default();
        for n in 0..MAX_SITES {
            counts.note(&format!("https://site{n}.example/"));
        }
        // Counted again: no longer the oldest.
        counts.note("https://site0.example/");
        counts.note("https://one-more.example/");
        assert_eq!(counts.take("https://site0.example/"), 2);
        assert_eq!(counts.take("https://site1.example/"), 0);
        assert_eq!(counts.take("https://site2.example/"), 1);
        assert_eq!(counts.take("https://one-more.example/"), 1);
    }
}
