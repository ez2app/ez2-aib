//! What every bot's letters share on their way (shared bot core plan §3): when the carrier
//! looks again, waking it the moment a line to a bot seat is posted, and the letter's status.
//!
//! The pace: a look at least every [`SLOW_SECS`]; while a letter posted in the last
//! [`FAST_FOR`] waits for its answer, every [`FAST_SECS`] (Andy 12-20 17:25 「回應太慢了」); and
//! at once when [`kick`] is called (送出就寄). A transport that answers in the request itself
//! (an API) needs none of this.

use std::sync::{Condvar, Mutex};

/// A look at least this often (seconds).
pub const SLOW_SECS: i64 = 60;
/// ... and this often while a recent letter waits for its answer.
pub const FAST_SECS: i64 = 8;
/// How long after its letter an answer is looked for fast.
pub const FAST_FOR: i64 = 600;

/// The wake counter and its signal: a carrier's timer waits on them
/// ([`crate::timers`]' `tick_or_wake`).
pub static KICKS: Mutex<u64> = Mutex::new(0);
pub static KICKED: Condvar = Condvar::new();

/// Wake the carriers now: a line to a bot seat was posted.
pub fn kick() {
    let mut n = KICKS.lock().unwrap_or_else(|e| e.into_inner());
    *n = n.wrapping_add(1);
    KICKED.notify_all();
}

/// [`kick`] when one of `deliveries` goes to a bot seat of `metas`.
pub fn kick_for(deliveries: &[aib_store::MessageRow], metas: &[aib_store::SeatMeta]) {
    let seats: Vec<(&str, &str)> = metas
        .iter()
        .map(|m| (m.seat_id.as_str(), m.provider.as_str()))
        .collect();
    if calls_bot(deliveries.iter().map(|d| d.to_key.as_str()), &seats) {
        kick();
    }
}

/// Whether one of `to_keys` (`seat:<id>`) is a bot seat of `seats` (id, provider).
pub fn calls_bot<'a>(to_keys: impl IntoIterator<Item = &'a str>, seats: &[(&str, &str)]) -> bool {
    to_keys.into_iter().any(|k| {
        k.strip_prefix("seat:")
            .is_some_and(|id| seats.iter().any(|(s, p)| *s == id && crate::bot::is_bot(p)))
    })
}

/// Whether one of the letters posted at `posted_at` (unix seconds; 0 = not known) was posted in
/// the last [`FAST_FOR`] and so is looked for fast.
pub fn waits_fast(posted_at: impl IntoIterator<Item = i64>, now: i64) -> bool {
    posted_at
        .into_iter()
        .any(|at| at > 0 && now - at < FAST_FOR)
}

/// Whether a look is due at `now`: woken, [`SLOW_SECS`] since the `last`, or [`FAST_SECS`]
/// while a recent letter waits (`fast`).
pub fn due(fast: bool, now: i64, last: i64, woken: bool) -> bool {
    if woken || now - last >= SLOW_SECS {
        return true;
    }
    fast && now - last >= FAST_SECS
}

/// Where one letter stands (plan §3). The waiting card, the 訊息 count and the health check
/// read the same answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Posted, nothing back yet.
    Sent,
    /// The carrier has it (a mailbox comment the bot can read).
    Delivered,
    /// The bot started reading it (👀).
    Read,
    /// The bot answered.
    Answered,
    /// No answer within the bot's `reply_secs`.
    Late,
    /// It could not be sent.
    Failed,
}

impl Status {
    /// The word the page reads.
    pub fn word(self) -> &'static str {
        match self {
            Status::Sent => "sent",
            Status::Delivered => "delivered",
            Status::Read => "read",
            Status::Answered => "answered",
            Status::Late => "late",
            Status::Failed => "failed",
        }
    }

    /// An open letter's status at `now`: read or delivered, and late once `reply_secs` passed
    /// since it was posted at `at` (0 = not known: never late).
    pub fn open(read: bool, at: i64, now: i64, reply_secs: u64) -> Status {
        let late = at > 0 && now - at >= i64::try_from(reply_secs).unwrap_or(i64::MAX);
        match (late, read) {
            (true, _) => Status::Late,
            (false, true) => Status::Read,
            (false, false) => Status::Delivered,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_due_slow_fast_or_woken() {
        let t = 1_000_000;
        assert!(due(false, t, 0, false), "reason: first_look");
        assert!(!due(false, t + 10, t, false), "reason: idle_fast");
        assert!(due(false, t + 60, t, false), "reason: minute_missed");
        assert!(due(false, t + 1, t, true), "reason: kick_missed");
        assert!(!due(true, t + 5, t, false), "reason: faster_than_fast");
        assert!(due(true, t + 8, t, false), "reason: fast_missed");
    }

    #[test]
    fn only_a_recent_letter_is_looked_for_fast() {
        let t = 1_000_000;
        assert!(waits_fast([t - 30], t));
        assert!(!waits_fast([t - FAST_FOR], t));
        assert!(!waits_fast([0], t), "reason: unknown_time_is_not_fast");
        assert!(!waits_fast(std::iter::empty(), t));
    }

    #[test]
    fn a_letter_turns_late_after_its_reply_time() {
        let t = 1_000_000;
        assert_eq!(Status::open(false, t - 10, t, 600), Status::Delivered);
        assert_eq!(Status::open(true, t - 10, t, 600), Status::Read);
        assert_eq!(Status::open(true, t - 600, t, 600), Status::Late);
        assert_eq!(Status::open(false, 0, t, 600), Status::Delivered);
        assert_eq!(Status::Late.word(), "late");
    }

    #[test]
    fn a_line_to_a_bot_seat_wakes_the_carriers() {
        let seats = [("seat_bot1", crate::bot::DUET), ("seat_cli", "claude")];
        assert!(calls_bot(["seat:seat_cli", "seat:seat_bot1"], &seats));
        assert!(!calls_bot(["seat:seat_cli"], &seats));
        assert!(!calls_bot(["seat_bot1"], &seats));
        let before = *KICKS.lock().unwrap();
        kick();
        assert_ne!(*KICKS.lock().unwrap(), before);
    }
}
