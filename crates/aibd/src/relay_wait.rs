//! What keeps a seat from going on on its next account, kept and said
//! (DESIGN-relay-wait-and-carry-18992-1219 r3 §2.1, §2.1a, §2.3; afb95 0M 2L, aeb5c 0M 4L).
//!
//! - A seat whose relay was held by its own work under way ([`keeps_waiting`]) stays on the
//!   waiting list with one record ([`Wait`]): on which account, since when, why, and what runs.
//!   A failed try does not take the record away: the wait is one wait (it was started over every
//!   ten minutes, with a new countdown card each time).
//! - The record ends when the seat moved, its account freed, the account it is on changed, or
//!   the seat is no more (its record gone from the store; never "not running": right after a
//!   start no seat runs yet, aeb5c r3 L1).
//! - [`Carried`]: the waiting list is in a file and why a seat is on it is in memory. After a
//!   restart of aibd the seats found on it get a countdown as any idle seat on a full account
//!   does. They are not taken off the list: a seat whose own account frees first is told to go
//!   on only while it is there.
//!
//! Nothing here reads a clock, the book or a process: the caller gives them.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The one reason a wait may be ended by its cap (r3 §2.2): work in the background, with the
/// test machines, the receipts and the processes all read and nothing held there.
pub const BACKGROUND: &str = "background_work";

/// How many names a wait says, and how long each may be.
pub const NAMES_MAX: usize = 5;
const NAME_CHARS: usize = 40;

/// A carried seat's countdown starts at the earliest this long after aibd did: an update waits
/// for the seats to come back (up to 90 s) and then looks twice for the same conversation
/// (afb95 r3 L1).
pub const CARRIED_AFTER_S: u64 = 180;

/// Is the seat still to be moved once what it does is over? Then it stays on the waiting list.
/// Any other refusal is a relay that did not go, as before.
pub fn keeps_waiting(why: &str) -> bool {
    matches!(
        why,
        BACKGROUND
            | "lease_unknown"
            | "receipt_unknown"
            | "lease_held_or_queued"
            | "receipt_in_flight"
            | "procs_unread"
    )
}

/// What holds a seat, each look in three states (`None`: not read). A seat with nothing running
/// goes, as it did. One with work goes on being `background_work` only when both lists were
/// read: what could not be read is said as that (afb95 r2 L3), and never ends by itself.
pub fn wait_why(
    lease: Option<bool>,
    receipts: Option<bool>,
    kids: Option<usize>,
) -> Option<&'static str> {
    if lease == Some(true) {
        return Some("lease_held_or_queued");
    }
    if receipts == Some(true) {
        return Some("receipt_in_flight");
    }
    match kids {
        None => Some("procs_unread"),
        Some(0) => None,
        Some(_) if lease.is_none() => Some("lease_unknown"),
        Some(_) if receipts.is_none() => Some("receipt_unknown"),
        Some(_) => Some(BACKGROUND),
    }
}

/// What runs under a seat: how many, how many names, and the first [`NAMES_MAX`] of the names
/// in order, each once. One way to say it, so two looks can be compared (aeb5c r3 L3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    /// `None`: the processes were not read.
    pub procs: Option<usize>,
    pub kinds: usize,
    pub names: Vec<String>,
}

impl Work {
    pub fn of(names: Option<&[String]>) -> Work {
        let Some(names) = names else {
            return Work::default();
        };
        let all: BTreeSet<String> = names
            .iter()
            .map(|n| n.chars().take(NAME_CHARS).collect())
            .collect();
        Work {
            procs: Some(names.len()),
            kinds: all.len(),
            names: all.into_iter().take(NAMES_MAX).collect(),
        }
    }

    pub fn said(&self) -> Value {
        json!({"procs": self.procs, "kinds": self.kinds, "names": self.names})
    }
}

/// One seat's wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// The account it waits to leave.
    pub account: String,
    pub why: &'static str,
    pub since: u64,
    /// Since when the reason has been [`BACKGROUND`] without a break.
    pub cap_since: Option<u64>,
    pub work: Work,
    /// Its relay has stopped it and is starting it: the pass says how that ended.
    pub moving: bool,
}

pub type Waits = BTreeMap<String, Wait>;

/// One look at `seat`, held by `why` on `account`. Whether it is to be said: a new wait, or
/// another reason. The same account keeps `since`; another account is another wait.
pub fn note(
    m: &mut Waits,
    seat: &str,
    account: &str,
    why: &'static str,
    work: Work,
    now: u64,
) -> bool {
    let old = m.get(seat).filter(|w| w.account == account);
    let cap_since = (why == BACKGROUND).then(|| old.and_then(|w| w.cap_since).unwrap_or(now));
    let said = old.is_none_or(|w| w.why != why);
    let since = old.map_or(now, |w| w.since);
    m.insert(
        seat.to_owned(),
        Wait {
            account: account.to_owned(),
            why,
            since,
            cap_since,
            work,
            moving: false,
        },
    );
    said
}

/// `account.relay_waits`: no account id, no command line.
pub fn waits_event(seat: &str, w: &Wait) -> Value {
    json!({"seat": seat, "why": w.why, "since": w.since, "cap_at": null, "work": w.work.said()})
}

/// `account.relay_wait_end`.
pub fn end_event(seat: &str, outcome: &str) -> Value {
    json!({"seat": seat, "outcome": outcome})
}

/// The waits that are over without a relay, taken out: `over` says how, `None` while a wait
/// still stands (or that cannot be told). One whose relay is under way is left to the pass.
pub fn sweep(
    m: &mut Waits,
    over: &dyn Fn(&str, &str) -> Option<&'static str>,
) -> Vec<(String, &'static str)> {
    let ended: Vec<(String, &'static str)> = m
        .iter()
        .filter(|(_, w)| !w.moving)
        .filter_map(|(s, w)| over(s, &w.account).map(|o| (s.clone(), o)))
        .collect();
    for (s, _) in &ended {
        m.remove(s);
    }
    ended
}

/// The waits now.
pub fn waits() -> MutexGuard<'static, Waits> {
    static W: OnceLock<Mutex<Waits>> = OnceLock::new();
    W.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The relay of `seat` has stopped it (`true`), or did not go after all.
pub fn moving(seat: &str, now_moving: bool) {
    if let Some(w) = waits().get_mut(seat) {
        w.moving = now_moving;
    }
}

/// The seats aibd found on the waiting list when it started, and when that was.
///
/// One change the person can see (afb95 r3 L2): a seat that was on the list only because its
/// account was read at its limit (its last turn went well) is moved after a restart too, as
/// any idle seat on a full account is; with no restart it waits for a turn of its own.
#[derive(Debug, Default)]
pub struct Carried {
    seats: BTreeSet<String>,
    at: u64,
}

impl Carried {
    pub fn found(seats: BTreeSet<String>, at: u64) -> Carried {
        Carried { seats, at }
    }

    /// Those to be counted down now: none before [`CARRIED_AFTER_S`]; one that left the list
    /// is forgotten.
    pub fn due(&mut self, now: u64, on_list: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
        self.seats.retain(|s| on_list(s));
        if now.saturating_sub(self.at) < CARRIED_AFTER_S {
            return BTreeSet::new();
        }
        self.seats.clone()
    }

    /// `seat` goes: from here it is a move like any other.
    pub fn goes(&mut self, seat: &str) {
        self.seats.remove(seat);
    }
}

pub fn carried() -> MutexGuard<'static, Carried> {
    static C: OnceLock<Mutex<Carried>> = OnceLock::new();
    C.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// r3 §2.2, §2.3: what keeps a seat waiting; a list that was not read is said so.
    #[test]
    fn what_holds_a_seat_is_said_in_three_states() {
        let (no, yes) = (Some(false), Some(true));
        assert_eq!(wait_why(no, no, Some(0)), None);
        assert_eq!(wait_why(no, no, Some(2)), Some(BACKGROUND));
        assert_eq!(wait_why(yes, None, None), Some("lease_held_or_queued"));
        assert_eq!(wait_why(None, yes, Some(2)), Some("receipt_in_flight"));
        assert_eq!(wait_why(no, no, None), Some("procs_unread"));
        assert_eq!(
            wait_why(None, no, Some(2)),
            Some("lease_unknown"),
            "reason: unread_lease_taken_for_none"
        );
        assert_eq!(
            wait_why(no, None, Some(2)),
            Some("receipt_unknown"),
            "reason: unread_receipts_taken_for_none"
        );
        // nothing running: it goes, as before
        assert_eq!(wait_why(None, None, Some(0)), None);
        for why in [
            wait_why(no, no, Some(2)),
            wait_why(yes, no, Some(0)),
            wait_why(no, yes, Some(0)),
            wait_why(no, no, None),
            wait_why(None, no, Some(2)),
            wait_why(no, None, Some(2)),
        ] {
            assert!(
                why.is_some_and(keeps_waiting),
                "reason: wait_taken_for_failure {why:?}"
            );
        }
        for why in [
            "all_full",
            "no_handoff",
            "restart_refused",
            "stop_unconfirmed",
            "seat_busy",
        ] {
            assert!(!keeps_waiting(why), "reason: failure_taken_for_wait {why}");
        }
    }

    /// T3d, T3e: one wait across failed tries; the cap's clock starts when only background work
    /// is left; another account is another wait.
    #[test]
    fn a_wait_is_one_wait_until_the_account_changes() {
        let mut m = Waits::new();
        let w = || Work::of(Some(&names(&["sleep"])));
        assert!(note(&mut m, "s", "a", "receipt_in_flight", w(), 100));
        assert_eq!(m["s"].cap_since, None, "reason: cap_runs_for_a_receipt");
        assert!(
            !note(&mut m, "s", "a", "receipt_in_flight", w(), 700),
            "reason: same_wait_said_twice"
        );
        assert!(
            note(&mut m, "s", "a", BACKGROUND, w(), 2500),
            "reason: other_reason_not_said"
        );
        assert_eq!(
            (m["s"].since, m["s"].cap_since),
            (100, Some(2500)),
            "reason: wait_started_over"
        );
        assert!(!note(&mut m, "s", "a", BACKGROUND, w(), 3100));
        assert_eq!(
            (m["s"].since, m["s"].cap_since),
            (100, Some(2500)),
            "reason: wait_started_over"
        );
        // a machine held in between: the cap's clock starts over
        note(&mut m, "s", "a", "lease_held_or_queued", w(), 3200);
        note(&mut m, "s", "a", BACKGROUND, w(), 3300);
        assert_eq!(
            m["s"].cap_since,
            Some(3300),
            "reason: cap_counts_the_machine"
        );
        assert!(
            note(&mut m, "s", "b", BACKGROUND, w(), 4000),
            "reason: other_account_same_wait"
        );
        assert_eq!(
            (m["s"].since, m["s"].cap_since),
            (4000, Some(4000)),
            "reason: other_account_same_wait"
        );
        let e = waits_event("s", &m["s"]);
        assert_eq!(
            e,
            json!({"seat": "s", "why": BACKGROUND, "since": 4000, "cap_at": null,
                "work": {"procs": 1, "kinds": 1, "names": ["sleep"]}}),
            "reason: event_fields"
        );
    }

    /// T3d: each way a wait ends with no relay; one that stands, and one being moved, stay.
    #[test]
    fn a_wait_ends_once_and_not_while_it_is_moved() {
        let mut m = Waits::new();
        for s in ["freed", "gone", "stands", "moving"] {
            note(&mut m, s, "a", BACKGROUND, Work::default(), 1);
        }
        m.get_mut("moving").unwrap().moving = true;
        let over = |s: &str, acct: &str| {
            assert_eq!(acct, "a");
            match s {
                "freed" | "moving" => Some("freed"),
                "gone" => Some("gone"),
                _ => None,
            }
        };
        assert_eq!(
            sweep(&mut m, &over),
            vec![("freed".to_owned(), "freed"), ("gone".to_owned(), "gone")],
            "reason: wait_end_wrong"
        );
        assert!(sweep(&mut m, &over).is_empty(), "reason: wait_end_twice");
        assert_eq!(
            m.keys().collect::<Vec<_>>(),
            ["moving", "stands"],
            "reason: wait_end_wrong"
        );
    }

    /// aeb5c r3 L3: the same work is said the same way whatever order it is found in, seven
    /// names too; not read is not none.
    #[test]
    fn the_same_work_is_said_the_same_way() {
        let a = names(&["g", "b", "a", "c", "b", "d", "e", "f"]);
        let mut b = a.clone();
        b.reverse();
        let w = Work::of(Some(&a));
        assert_eq!(w, Work::of(Some(&b)), "reason: order_changes_the_work");
        assert_eq!(
            (w.procs, w.kinds, w.names.as_slice()),
            (Some(8), 7, names(&["a", "b", "c", "d", "e"]).as_slice()),
            "reason: work_not_bounded"
        );
        assert_eq!(
            Work::of(Some(&["x".repeat(99)])).names[0].len(),
            NAME_CHARS,
            "reason: work_not_bounded"
        );
        assert_eq!(Work::of(None).procs, None, "reason: unread_is_none");
        assert_eq!(Work::of(Some(&[])).procs, Some(0));
    }

    /// r3 §2.1a, afb95 r3 L1: no countdown in the first three minutes; one that left the list
    /// or went is carried no more.
    #[test]
    fn a_carried_seat_is_due_three_minutes_after_the_start() {
        let set = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>();
        let mut c = Carried::found(set(&["a", "b", "c"]), 1000);
        assert!(
            c.due(1000 + CARRIED_AFTER_S - 1, &|_| true).is_empty(),
            "reason: carried_too_early"
        );
        assert_eq!(
            c.due(1000 + CARRIED_AFTER_S, &|s| s != "b"),
            set(&["a", "c"]),
            "reason: carried_not_due"
        );
        c.goes("a");
        assert_eq!(c.due(2000, &|_| true), set(&["c"]), "reason: carried_twice");
    }
}
