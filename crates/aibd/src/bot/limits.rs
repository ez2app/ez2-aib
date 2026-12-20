//! The safety limits every bot shares (shared bot core plan §2, as in 1.x): one letter carries
//! at most the bot's `max_chars`, a seat sends at most `per_min` letters a minute, and a send
//! that failed on the network is tried [`RETRIES`] times before the conversation is told.
//!
//! A bot's answer is data: it only ever becomes a line in the seat's conversation. It cannot
//! open a seat, change a permission or run a tool; no bot gets tools in the first version.

use crate::bot::caps::Cap;

/// How many times a send that failed on the network is tried.
pub const RETRIES: u32 = 3;

/// The words a refusal line starts with, so the person sees aibd wrote it, not the bot.
pub const BY_AIBD: &str = "（aibd 代回）";

/// How many characters `text` has (what `max_chars` counts).
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Whether `text` fits in one letter to `cap`.
pub fn fits(cap: &Cap, text: &str) -> bool {
    chars(text) <= cap.max_chars
}

/// The line the conversation shows for a letter that was too long and was not sent.
pub fn too_long_line(cap: &Cap, len: usize) -> String {
    format!(
        "{BY_AIBD}這封有 {len} 字，超過 {} 一封 {} 字的上限，沒有寄出。請分成幾封，或把長文改成附件再送。",
        cap.name, cap.max_chars
    )
}

/// Whether a seat that sent letters at `sent_at` (unix seconds) may send one more at `now`
/// under `cap.per_min`: the letters of the last 60 seconds are counted.
pub fn may_send(cap: &Cap, sent_at: impl IntoIterator<Item = i64>, now: i64) -> bool {
    let recent = sent_at
        .into_iter()
        .filter(|&at| at > 0 && now - at < 60 && at <= now)
        .count();
    recent < cap.per_min as usize
}

/// Seconds to wait before try `n` (1-based) of a failed send: 2, 4, 8.
pub fn backoff_secs(n: u32) -> u64 {
    1u64 << n.clamp(1, RETRIES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::caps;

    fn duet() -> &'static Cap {
        caps::of(caps::DUET).unwrap()
    }

    #[test]
    fn a_letter_over_the_limit_does_not_fit_and_says_so() {
        let c = duet();
        assert!(fits(c, &"字".repeat(c.max_chars)));
        assert!(!fits(c, &"字".repeat(c.max_chars + 1)));
        let line = too_long_line(c, 9120);
        assert!(line.starts_with(BY_AIBD) && line.contains("9120") && line.contains("8000"));
    }

    #[test]
    fn a_seat_sends_at_most_per_min_letters_a_minute() {
        let c = duet();
        let t = 1_000_000;
        let full: Vec<i64> = (0..c.per_min as i64).map(|i| t - 50 + i).collect();
        assert!(!may_send(c, full.iter().copied(), t));
        assert!(may_send(c, full.iter().copied().skip(1), t));
        // a minute later they no longer count
        assert!(may_send(c, full.iter().copied(), t + 60));
        assert!(
            may_send(c, [0, 0, 0, 0, 0, 0, 0], t),
            "reason: unknown_times_not_counted"
        );
    }

    #[test]
    fn retries_back_off() {
        assert_eq!(
            (
                backoff_secs(1),
                backoff_secs(2),
                backoff_secs(3),
                backoff_secs(9)
            ),
            (2, 4, 8, 8)
        );
    }
}
