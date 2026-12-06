//! How long a notice stays on screen: long enough to read from the sofa, longer for more words.

/// The shortest a notice stays, in milliseconds.
pub const BASE_MS: u32 = 5000;
const PER_TEN_WORDS_MS: u32 = 1000;
/// The longest a notice stays, in milliseconds.
pub const MAX_MS: u32 = 12_000;

/// How long `text` stays: 5 s, plus 1 s for every 10 words, at most [`MAX_MS`].
#[must_use]
pub fn show_ms(text: &str) -> u32 {
    let tens = u32::try_from(text.split_whitespace().count() / 10).unwrap_or(u32::MAX);
    BASE_MS.saturating_add(tens.saturating_mul(PER_TEN_WORDS_MS)).min(MAX_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(n: usize) -> String {
        vec!["word"; n].join(" ")
    }

    #[test]
    fn a_short_notice_stays_five_seconds() {
        assert_eq!(show_ms("Bookmarked"), 5000);
        assert_eq!(show_ms(""), 5000);
    }

    #[test]
    fn ten_more_words_stay_a_second_longer() {
        assert_eq!(show_ms(&words(9)), 5000);
        assert_eq!(show_ms(&words(10)), 6000);
        assert_eq!(show_ms(&words(31)), 8000);
    }

    #[test]
    fn a_very_long_text_stays_twelve_seconds() {
        assert_eq!(show_ms(&words(70)), 12_000);
        assert_eq!(show_ms(&words(400)), 12_000);
    }

    #[test]
    fn line_breaks_and_runs_of_spaces_count_as_one_gap() {
        assert_eq!(show_ms("  one\n\ntwo   three "), 5000);
    }
}
