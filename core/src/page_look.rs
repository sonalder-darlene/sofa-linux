//! How pages are shown: their size, one of a few steps the user picks in Settings.

/// The sizes Settings offers, in percent of a page's own size.
pub const TEXT_SIZES: [u16; 8] = [80, 90, 100, 115, 130, 150, 175, 200];
/// The size pages have until another is chosen.
pub const DEFAULT_TEXT_SIZE: u16 = 100;

/// The size `stored` names, when it is one of [`TEXT_SIZES`].
///
/// # Examples
///
/// ```
/// use sofa_core::page_look::text_size;
///
/// assert_eq!(text_size("130"), Some(130));
/// assert_eq!(text_size("131"), None);
/// ```
#[must_use]
pub fn text_size(stored: &str) -> Option<u16> {
    stored.trim().parse().ok().filter(|size| TEXT_SIZES.contains(size))
}

/// The zoom a page gets for `stored`: 1 for its own size, and for anything that isn't one of [`TEXT_SIZES`].
#[must_use]
pub fn zoom(stored: &str) -> f64 {
    f64::from(text_size(stored).unwrap_or(DEFAULT_TEXT_SIZE)) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_offered_sizes_are_taken() {
        assert_eq!(text_size(" 80 "), Some(80));
        assert_eq!(text_size("200"), Some(200));
        assert_eq!(text_size("100"), Some(DEFAULT_TEXT_SIZE));
        for odd in ["", "0", "79", "201", "1e2", "-100", "100%", "big"] {
            assert_eq!(text_size(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn the_zoom_is_the_size_as_a_factor() {
        assert!((zoom("115") - 1.15).abs() < 1e-9);
        assert!((zoom("80") - 0.8).abs() < 1e-9);
        assert!((zoom("200") - 2.0).abs() < 1e-9);
    }

    #[test]
    fn an_unknown_size_leaves_pages_as_they_are() {
        assert!((zoom("") - 1.0).abs() < 1e-9);
        assert!((zoom("5000") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_default_is_offered() {
        assert!(TEXT_SIZES.contains(&DEFAULT_TEXT_SIZE));
        assert!(TEXT_SIZES.is_sorted());
    }
}
