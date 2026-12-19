//! The same words between two seats, again and again (DESIGN-talk-open-18992-1219-r2 §二 1): what
//! stops a letter at the talk limit `unlimited` ([`crate::talk_limit`]), where nothing counts
//! letters but the minute's pace.
//!
//! A letter whose words ([`print`]) the same pair sent [`TIMES`] times within the hour is not
//! sent; the pair is not stopped, so a letter that says something else goes at once. What this
//! does not see: the same meaning in other words, or a number added to each letter.

use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many times the same words go within [`WITHIN`]; the next one is not sent.
pub const TIMES: usize = 3;
/// The time the words are remembered.
pub const WITHIN: Duration = Duration::from_secs(3600);
/// The refusal's code.
pub const CODE: &str = "talk_same_words";
/// Its words, for the seat that wrote it.
pub const WORDS: &str = "not sent: these same words were sent three times within the hour. Write what is new and it is sent as usual; with nothing new to say, do not send it again (這句話一小時內已經寄過三次,這次沒有送。有新的內容就照常寄;沒有新的內容就不用再寄)";
/// This many in a row not sent between one pair: a card for the person.
pub const CARD_AT: u32 = 3;

/// The words' print: no white space, no full stop, comma or exclamation mark at the end, ASCII
/// letters in lower case. Digits and a question mark stay: 「3 條過」 and 「4 條過」 are news.
pub fn print(text: &str) -> [u8; 32] {
    let kept: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let end = |c: char| matches!(c, '.' | ',' | '!' | '\u{3002}' | '\u{ff0c}' | '\u{ff01}');
    Sha256::digest(kept.trim_end_matches(end).as_bytes()).into()
}

/// [`print`] as text, for a row's item.
pub fn print_hex(text: &str) -> String {
    print(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// What one pair sent within the hour.
#[derive(Debug, Default)]
pub struct Said {
    sent: VecDeque<(Instant, [u8; 32])>,
    /// how many in a row were not sent
    held: u32,
    /// when its last card was made (unix seconds)
    card: Option<i64>,
}

impl Said {
    /// Whether these words may go at `now`.
    pub fn may(&mut self, words: &[u8; 32], now: Instant) -> bool {
        while self
            .sent
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) >= WITHIN)
        {
            self.sent.pop_front();
        }
        self.sent.iter().filter(|(_, w)| w == words).count() < TIMES
    }

    /// They went.
    pub fn went(&mut self, words: [u8; 32], now: Instant) {
        self.sent.push_back((now, words));
        self.held = 0;
    }

    /// Other words went (a conversation's, counted in the database): no row of refusals now.
    pub fn other_words(&mut self) {
        self.held = 0;
    }

    /// They did not: a card at the [`CARD_AT`]th in a row, one an hour.
    pub fn not_sent(&mut self, unix: i64) {
        self.held += 1;
        let quiet = self.card.is_none_or(|t| unix - t >= 3600);
        if self.held >= CARD_AT && quiet {
            self.card = Some(unix);
        }
    }

    /// When the card now up was made: within the last hour.
    pub fn card(&self, unix: i64) -> Option<i64> {
        self.card.filter(|t| unix - t < 3600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fourth_time_is_not_sent_and_other_words_are() {
        let mut s = Said::default();
        let t = Instant::now();
        for i in 0..TIMES {
            assert!(s.may(&print("收到"), t), "reason: held_too_early {i}");
            s.went(print("收到"), t);
        }
        assert!(!s.may(&print("收到"), t), "reason: fourth_time_sent");
        assert!(s.may(&print("收到,3 條過"), t), "reason: new_words_held");
        // a round of ten lines, three times over, stops too
        let mut r = Said::default();
        for _ in 0..TIMES {
            for i in 0..10 {
                assert!(r.may(&print(&format!("第 {i} 句")), t));
                r.went(print(&format!("第 {i} 句")), t);
            }
        }
        assert!(!r.may(&print("第 0 句"), t), "reason: long_round_not_seen");
    }

    #[test]
    fn the_same_words_go_again_after_the_hour() {
        let mut s = Said::default();
        let t = Instant::now();
        for _ in 0..TIMES {
            s.went(print("好"), t);
        }
        let near = t + WITHIN - Duration::from_secs(1);
        assert!(!s.may(&print("好"), near), "reason: forgotten_early");
        assert!(s.may(&print("好"), t + WITHIN), "reason: never_forgotten");
    }

    #[test]
    fn what_counts_as_the_same_words() {
        assert_eq!(print("OK 好。"), print("ok好"), "reason: not_folded");
        assert_eq!(print("收到\u{ff01}"), print(" 收到 "), "reason: not_folded");
        assert_ne!(print("3 條過"), print("4 條過"), "reason: number_dropped");
        assert_ne!(
            print("可以\u{ff1f}"),
            print("可以\u{3002}"),
            "reason: question_dropped"
        );
    }

    #[test]
    fn a_card_at_the_third_in_a_row_one_an_hour() {
        let mut s = Said::default();
        s.not_sent(1000);
        s.not_sent(1001);
        assert_eq!(s.card(1001), None, "reason: card_too_early");
        s.went(print("新"), Instant::now());
        s.not_sent(1002);
        s.not_sent(1003);
        assert_eq!(s.card(1003), None, "reason: not_in_a_row");
        s.not_sent(1004);
        assert_eq!(s.card(1004), Some(1004), "reason: no_card");
        s.not_sent(1005);
        assert_eq!(s.card(1005), Some(1004), "reason: second_card_in_the_hour");
        s.not_sent(1004 + 3600);
        assert_eq!(s.card(1004 + 3600), Some(1004 + 3600));
    }
}
