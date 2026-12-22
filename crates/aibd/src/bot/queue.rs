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

/// The `why`s a letter closes with when no answer of the bot came into its conversation.
const NOT_ANSWERED: [&str; 6] = [
    super::api_pass::NOT_SENT,
    super::codex_pass::GAVE_UP,
    super::held::GAVE_UP,
    super::held::NO_PLACE,
    crate::duet_mailbox::NOT_CARRIED,
    crate::duet_mailbox::TOO_LONG,
];

/// What a letter's row does not say about its seat.
#[derive(Clone, Debug, Default)]
pub struct Seat {
    /// The bot's `reply_secs` ([`super::caps::Cap`]).
    pub reply_secs: u64,
    /// The loop guard paused it: nothing goes out until its owner's 「繼續」.
    pub paused: bool,
    /// Its letters whose answer waits for the conversation ([`super::held::ids_of`]).
    pub held: std::collections::BTreeSet<String>,
}

/// A letter's row as the page's `calls[].bot`: `status` ([`Status::word`]), `late_at` (unix
/// seconds: an open letter counts as late from then on; null for one that is over), `held` (the
/// answer is here and waits for the conversation to take it) and `paused` (it waits for the
/// owner's 「繼續」). Read only, and nothing of the letter's words.
pub fn shown(row: &aib_store::MessageRow, seat: &Seat, now: i64) -> serde_json::Value {
    let word = |k: &str| row.item.get(k).and_then(serde_json::Value::as_str);
    let failed = row.item.get("failed").and_then(serde_json::Value::as_bool) == Some(true);
    let held = seat.held.contains(&row.message_id);
    let open = |read| Status::open(read, row.created_unix, now, seat.reply_secs);
    let (status, waits) = match word("status") {
        _ if failed => (Status::Failed, false),
        // answered, whatever the row says: it closes once the conversation takes the answer
        _ if held => (Status::Answered, false),
        Some("done") if word("done_why").is_some_and(|w| NOT_ANSWERED.contains(&w)) => {
            (Status::Failed, false)
        }
        Some("done") => (Status::Answered, false),
        Some("read") => (open(true), true),
        Some("delivered") => (open(false), true),
        _ if open(false) == Status::Late => (Status::Late, true),
        _ => (Status::Sent, true),
    };
    let late_at = (waits && row.created_unix > 0).then(|| {
        row.created_unix
            .saturating_add(i64::try_from(seat.reply_secs).unwrap_or(i64::MAX))
    });
    serde_json::json!({"status": status.word(), "late_at": late_at, "held": held,
        "paused": waits && seat.paused})
}

/// What [`shown`] needs of each bot seat among `to_keys` (`seat:<id>`), read from `data`.
/// Blocking.
pub fn seats_of<'a>(
    to_keys: impl IntoIterator<Item = &'a str>,
    provider: &dyn Fn(&str) -> Option<String>,
    data: &std::path::Path,
) -> std::collections::BTreeMap<String, Seat> {
    let keys: std::collections::BTreeSet<&str> = to_keys.into_iter().collect();
    keys.into_iter()
        .filter_map(|k| {
            let id = k.strip_prefix("seat:")?;
            let p = provider(id).filter(|p| crate::bot::is_bot(p))?;
            let seat = Seat {
                reply_secs: super::caps::of(&p)?.reply_secs,
                paused: super::loop_guard::Paused::load(data).is_paused(id),
                held: super::held::ids_of(data, id),
            };
            Some((k.to_owned(), seat))
        })
        .collect()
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

    /// The page's word for each way a letter can stand.
    #[test]
    fn a_letters_row_reads_as_one_status() {
        let t = 1_000_000;
        let row = |item: serde_json::Value| aib_store::MessageRow {
            message_id: "q_1".into(),
            thread_id: "t_1".into(),
            from_key: "human:x".into(),
            to_key: "seat:seat_b".into(),
            created: String::new(),
            created_unix: t,
            updated: String::new(),
            rev: 1,
            item: item.as_object().cloned().unwrap_or_default(),
            body: Some("private words".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let seat = Seat {
            reply_secs: 120,
            ..Seat::default()
        };
        let say = |item, at| shown(&row(item), &seat, at)["status"].clone();
        use serde_json::json;
        assert_eq!(say(json!({"status": "queued"}), t + 5), "sent");
        assert_eq!(say(json!({"status": "delivered"}), t + 5), "delivered");
        assert_eq!(say(json!({"status": "read"}), t + 5), "read");
        for open in ["queued", "delivered", "read"] {
            assert_eq!(say(json!({"status": open}), t + 120), "late", "{open}");
        }
        assert_eq!(
            say(json!({"status": "queued", "failed": true}), t),
            "failed"
        );
        let done = |why: &str| json!({"status": "done", "done_why": why});
        assert_eq!(say(done(crate::bot::api_pass::ANSWERED), t), "answered");
        for why in NOT_ANSWERED {
            assert_eq!(
                say(done(why), t),
                "failed",
                "reason: no_answer_said_as_one {why}"
            );
        }
        let v = shown(&row(json!({"status": "delivered"})), &seat, t + 5);
        assert_eq!(v["late_at"], t + 120);
        assert_eq!(
            (&v["held"], &v["paused"]),
            (&json!(false), &json!(false)),
            "{v}"
        );
        assert!(!v.to_string().contains("private"), "{v}");
        // its answer waits for the conversation; or the seat is paused
        let held = Seat {
            held: std::iter::once("q_1".to_owned()).collect(),
            ..seat.clone()
        };
        let v = shown(&row(json!({"status": "delivered"})), &held, t + 900);
        assert_eq!(v["status"], "answered", "reason: held_answer_said_late {v}");
        assert_eq!((&v["held"], &v["late_at"]), (&json!(true), &json!(null)));
        let paused = Seat {
            paused: true,
            ..seat.clone()
        };
        let v = shown(&row(json!({"status": "queued"})), &paused, t);
        assert_eq!(v["paused"], true, "reason: pause_not_said {v}");
        assert_eq!(shown(&row(done("已回")), &paused, t)["paused"], false);
    }

    #[test]
    fn only_bot_seats_are_looked_up() {
        let d = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let of = |s: &str| {
            (s != "seat_gone").then(|| match s {
                "seat_bot" => crate::bot::DUET.to_owned(),
                _ => "claude".to_owned(),
            })
        };
        let got = seats_of(
            [
                "seat:seat_bot",
                "seat:seat_cli",
                "seat:seat_gone",
                "human:x",
            ],
            &of,
            d.path(),
        );
        assert_eq!(got.keys().collect::<Vec<_>>(), ["seat:seat_bot"]);
        assert!(got["seat:seat_bot"].reply_secs >= 30);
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
