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

/// The limits a bot's letters go by: its row's, lowered by the plugin page's shared settings
/// when those are lower (never raised past the row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_chars: usize,
    pub per_min: u32,
}

impl Limits {
    /// The row's own limits.
    pub fn of(cap: &Cap) -> Self {
        Limits {
            max_chars: cap.max_chars,
            per_min: cap.per_min,
        }
    }

    /// Each limit the smaller of this and the shared settings' (`values.max_chars`,
    /// `values.per_min` of the plugin's settings answer); a missing or nonsense value leaves it.
    pub fn with_shared(self, shared: Option<&serde_json::Value>) -> Self {
        let v = shared.map(|s| &s["values"]);
        let n = |k: &str| v.and_then(|v| v[k].as_u64()).filter(|&n| n >= 1);
        Limits {
            max_chars: n("max_chars").map_or(self.max_chars, |m| {
                self.max_chars.min(usize::try_from(m).unwrap_or(usize::MAX))
            }),
            per_min: n("per_min").map_or(self.per_min, |m| {
                self.per_min.min(u32::try_from(m).unwrap_or(u32::MAX))
            }),
        }
    }
}

/// How many characters `text` has (what `max_chars` counts).
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Whether `text` fits in one letter under `l`.
pub fn fits(l: &Limits, text: &str) -> bool {
    chars(text) <= l.max_chars
}

/// The line the conversation shows for a letter that was too long and was not sent.
pub fn too_long_line(cap: &Cap, l: &Limits, len: usize) -> String {
    format!(
        "{BY_AIBD}這封有 {len} 字，超過 {} 一封 {} 字的上限，沒有寄出。請分成幾封，或把長文改成附件再送。",
        cap.name, l.max_chars
    )
}

/// Whether a seat that sent letters at `sent_at` (unix seconds) may send one more at `now`
/// under `l.per_min`: the letters of the last 60 seconds are counted.
pub fn may_send(l: &Limits, sent_at: impl IntoIterator<Item = i64>, now: i64) -> bool {
    let recent = sent_at
        .into_iter()
        .filter(|&at| at > 0 && now - at < 60 && at <= now)
        .count();
    recent < l.per_min as usize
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

    fn lim() -> Limits {
        Limits::of(duet())
    }

    #[test]
    fn a_letter_over_the_limit_does_not_fit_and_says_so() {
        let c = duet();
        let l = lim();
        assert!(fits(&l, &"字".repeat(c.max_chars)));
        assert!(!fits(&l, &"字".repeat(c.max_chars + 1)));
        let line = too_long_line(c, &l, 9120);
        assert!(line.starts_with(BY_AIBD) && line.contains("9120") && line.contains("8000"));
    }

    #[test]
    fn a_seat_sends_at_most_per_min_letters_a_minute() {
        let c = &lim();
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
    fn the_shared_settings_only_lower_the_limits() {
        let l = lim();
        let s = serde_json::json!({"values": {"max_chars": 3000, "per_min": 9}});
        assert_eq!(
            l.with_shared(Some(&s)),
            Limits {
                max_chars: 3000,
                per_min: l.per_min
            },
            "reason: per_min_raised"
        );
        assert_eq!(l.with_shared(None), l);
        let bad = serde_json::json!({"values": {"max_chars": 0, "per_min": "x"}});
        assert_eq!(l.with_shared(Some(&bad)), l);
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
