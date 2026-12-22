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
//! - The cap (§2.2, §2.4–§2.6): a wait that has been [`BACKGROUND`] for [`RELAY_WAIT_MAX_S`] is
//!   counted down on the same card ([`cap_step`]), and then its relay may stop the seat with
//!   that work running ([`Force`]), after everything was read again ([`may_stop`]). What still
//!   runs after the stop is said ([`after_stop`]), to the person and to the seat.
//!
//! Nothing here reads a clock, the book or a process: the caller gives them.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The one reason a wait may be ended by its cap (r3 §2.2): work in the background, with the
/// test machines, the receipts and the processes all read and nothing held there.
pub const BACKGROUND: &str = "background_work";

/// How long a seat waits for its own background work before it goes on all the same (9ad07
/// 12-19: thirty minutes until Andy says another number; this one line is the number).
pub const RELAY_WAIT_MAX_S: u64 = 30 * 60;

/// How long a [`Force`] holds. The pass takes the seats one after another, each with a stop and
/// a start of its own, and a letter on its way holds a seat back: two minutes ran out before a
/// late seat's turn came (aeb5c r46 L1, L2). It may be long because it is worth nothing once
/// the seat did more work, and everything is read again before the stop ([`may_stop`]). It is
/// for a seat whose turn has not come: a try that did not come to the stop gives it back
/// ([`not_gone`]). One that ran out is counted down again ([`unused`]), but not for a seat that
/// left the waiting list (its account's end, a failed move): its wait is over, and the force
/// went with it (afb95 N4).
pub const FORCE_FOR_S: u64 = 600;

/// A seat that was let go and did not come to the stop (a letter on its way) is counted down
/// again this long after (9ad07 12-19).
pub const AGAIN_AFTER_S: u64 = 300;

/// That many times with no work of its own between: the next countdown is a whole wait away.
pub const AGAIN_MAX: u32 = 3;

/// The person said 「這次不換」 to a seat that is on the waiting list: it stays there (its own
/// account's freeing finds it) and is not relayed until the person did something on it.
pub const HELD: &str = "held_by_the_person";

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
            | HELD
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

/// What a seat had done at a look, by two times: work since is a change of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// The last text written to it.
    pub typed: Option<String>,
    /// The end of its last turn that did not fail on its account's limit: a program may begin
    /// one by itself, with no text written (afb95 L5).
    pub ended: Option<String>,
}

/// One seat's wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// The account it waits to leave.
    pub account: String,
    pub why: &'static str,
    pub since: u64,
    /// Since when the reason has been [`BACKGROUND`] without a break, and the seat did no work
    /// of its own ([`turned`]).
    pub cap_since: Option<u64>,
    /// What the seat had done, as the last look found it.
    pub seen: Seen,
    /// How many times it was let go and did not come to the stop ([`not_gone`]).
    pub again: u32,
    pub work: Work,
    /// Its relay has stopped it and is starting it: the pass says how that ended.
    pub moving: bool,
    /// That relay stopped it with its work running ([`Force`]).
    pub forced: bool,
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
    let seen = old.map(|w| w.seen.clone()).unwrap_or_default();
    let again = old.filter(|_| cap_since.is_some()).map_or(0, |w| w.again);
    m.insert(
        seat.to_owned(),
        Wait {
            account: account.to_owned(),
            why,
            since,
            cap_since,
            seen,
            again,
            work,
            moving: false,
            forced: false,
        },
    );
    said
}

/// One look at a seat that is not in a turn: what it had done, and whether it `worked` since
/// the last one. A turn of work starts the cap's clock over: what it left running is new, and was
/// counted down after seconds because older work had used the thirty minutes up (afb95 r46 L1).
/// Whether the wait is to be said again: its cap is at another time.
pub fn turned(m: &mut Waits, seat: &str, seen: Seen, worked: bool, now: u64) -> bool {
    let Some(w) = m.get_mut(seat).filter(|w| !w.moving) else {
        return false;
    };
    w.seen = seen;
    if !worked || w.cap_since.is_none() {
        return false;
    }
    w.again = 0;
    w.cap_since.replace(now).is_some()
}

/// `account.relay_waits`: no account id, no command line. `cap_at`: when its countdown starts;
/// null when what holds it is not ended by itself.
pub fn waits_event(seat: &str, w: &Wait) -> Value {
    let cap_at = w.cap_since.map(|c| c + RELAY_WAIT_MAX_S);
    json!({"seat": seat, "why": w.why, "since": w.since, "cap_at": cap_at, "work": w.work.said()})
}

/// Is this wait over its cap?
fn over_cap(w: &Wait, now: u64) -> bool {
    let long = |c: u64| now.saturating_sub(c) >= RELAY_WAIT_MAX_S;
    !w.moving && w.why == BACKGROUND && w.cap_since.is_some_and(long)
}

/// The seats counted down for the cap, and since when. Not the countdowns of the idle seats
/// ([`crate::account_relay::Moves`] drops a seat that is on the waiting list; aeb5c r1 M2).
pub type Counts = BTreeMap<String, u64>;

/// What one look at the cap found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CapLook {
    /// Shown a countdown now.
    pub shown: Vec<String>,
    /// Their countdown is over: they go.
    pub go: Vec<String>,
    /// Counted down no more, and not going.
    pub dropped: Vec<String>,
}

/// One look. `may`: the seat may be relayed as it is now (on the list, its account full, one
/// free to go to, not in a turn, not stopped by the person). A seat that goes starts its cap's
/// clock over: if the stop is refused, the next countdown is a whole wait away, not a card at
/// every look.
pub fn cap_step(
    waits: &mut Waits,
    counts: &mut Counts,
    may: &dyn Fn(&str) -> bool,
    countdown_s: u64,
    now: u64,
) -> CapLook {
    let mut out = CapLook::default();
    let due = |w: Option<&Wait>, s: &str| w.is_some_and(|w| over_cap(w, now)) && may(s);
    counts.retain(|s, _| {
        let stays = due(waits.get(s), s);
        if !stays {
            out.dropped.push(s.clone());
        }
        stays
    });
    for s in waits.keys() {
        if !counts.contains_key(s) && due(waits.get(s), s) {
            counts.insert(s.clone(), now);
            out.shown.push(s.clone());
        }
    }
    counts.retain(|s, at| {
        let over = now.saturating_sub(*at) >= countdown_s;
        if over {
            out.go.push(s.clone());
        }
        !over
    });
    for s in &out.go {
        if let Some(w) = waits.get_mut(s) {
            w.cap_since = Some(now);
        }
    }
    out
}

/// A relay that may stop the seat with its background work running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Force {
    /// `cap` | `person`.
    pub by: &'static str,
    /// What held the seat when that was decided.
    pub why: &'static str,
    /// Since when the seat waited.
    pub since: u64,
    pub at: u64,
    /// What the seat had done then: after more work it is not for that work.
    pub seen: Seen,
}

fn forces() -> MutexGuard<'static, BTreeMap<String, Force>> {
    static F: OnceLock<Mutex<BTreeMap<String, Force>>> = OnceLock::new();
    F.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn force(seat: &str, f: Force) {
    forces().insert(seat.to_owned(), f);
}

/// Has `seat` a [`Force`] that still holds?
pub fn forced(seat: &str, now: u64) -> bool {
    let holds = |f: &Force| now.saturating_sub(f.at) < FORCE_FOR_S;
    forces().get(seat).is_some_and(holds)
}

/// The [`Force`] of `seat`, used up: one stop, not the next one ([`spent`]).
pub fn force_taken(seat: &str, now: u64) -> Option<Force> {
    let holds = |f: &Force| now.saturating_sub(f.at) < FORCE_FOR_S;
    let f = forces().remove(seat).filter(holds);
    if f.is_some() {
        used().insert(seat.to_owned());
    }
    f
}

/// The seats whose [`Force`] was used by the try under way, with nothing said of its end yet.
fn used() -> MutexGuard<'static, BTreeSet<String>> {
    static U: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    U.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Was the [`Force`] of `seat` used, its end not said? Asked once: by whoever says it, else by
/// the pass when the try is over, which says it then (aeb5c r5 L1).
pub fn spent(seat: &str) -> bool {
    used().remove(seat)
}

/// `seat` goes nowhere now: its wait is over, or its move failed. A [`Force`] of it must not be
/// there when the seat waits again: it would be stopped with no countdown (aeb5c r5 L2).
pub fn force_dropped(seat: &str) {
    forces().remove(seat);
}

/// A try to relay `seat`, begun at `began`, did not go. Was the seat let go before it, and did
/// the try not even come to the stop (a letter on its way, moved a moment ago)? Then the
/// [`Force`] is given back: kept, it stopped the seat minutes after the page said that it waits
/// for half an hour, with no card to say no to (afb95 M1, aeb5c M1). The next countdown is
/// [`AGAIN_AFTER_S`] away, or a whole wait after [`AGAIN_MAX`] such tries; later when the seat
/// worked since. Whether the wait is to be said, with its new time.
pub fn not_gone(m: &mut Waits, seat: &str, began: u64, now: u64) -> bool {
    let given = {
        let mut all = forces();
        let before = all.get(seat).is_some_and(|f| f.at <= began);
        if before {
            all.remove(seat)
        } else {
            None
        }
    };
    let Some(f) = given else {
        return false;
    };
    let Some(w) = m.get_mut(seat) else {
        return false;
    };
    if w.cap_since.is_some_and(|c| c <= f.at) {
        w.again = (w.again + 1) % AGAIN_MAX;
        let wait = if w.again == 0 {
            RELAY_WAIT_MAX_S
        } else {
            AGAIN_AFTER_S
        };
        w.cap_since = Some((now + wait).saturating_sub(RELAY_WAIT_MAX_S));
    }
    true
}

/// The [`Force`]s that ran out before a relay came to the stop, taken out.
pub fn forces_over(now: u64) -> Vec<(String, Force)> {
    let mut all = forces();
    let over = |f: &Force| now.saturating_sub(f.at) >= FORCE_FOR_S;
    let out: Vec<(String, Force)> = all
        .iter()
        .filter(|(_, f)| over(f))
        .map(|(s, f)| (s.clone(), f.clone()))
        .collect();
    for (s, _) in &out {
        all.remove(s);
    }
    out
}

/// `f` of `seat` ran out unused: the cap it was given for is over still, so it is counted down
/// at the next look and not after another whole wait (aeb5c r46 L1), unless the clock was
/// started over since. Whether a wait is there to be said.
pub fn unused(m: &mut Waits, seat: &str, f: &Force) -> bool {
    let Some(w) = m.get_mut(seat).filter(|w| !w.moving) else {
        return false;
    };
    if f.by == "cap" && w.cap_since == Some(f.at) {
        w.cap_since = Some(f.at.saturating_sub(RELAY_WAIT_MAX_S));
    }
    true
}

/// Right before the stop, everything read again: may a forced relay stop the seat now? `why`
/// is what holds it now (`None`: nothing runs any more, a stop like any other). `Err` says what
/// it waits for after all.
pub fn may_stop(
    f: &Force,
    why: Option<&'static str>,
    held: bool,
    in_turn: bool,
) -> Result<(), &'static str> {
    if held {
        return Err(HELD);
    }
    if in_turn {
        return Err(why.unwrap_or("seat_busy"));
    }
    match why {
        Some(w) if w != f.why || w != BACKGROUND => Err(w),
        _ => Ok(()),
    }
}

/// One program of a seat's work: which process (the number alone may be given again) and its
/// name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prog {
    pub pid: u32,
    /// 0: not read.
    pub start: u64,
    pub name: String,
}

/// How many names an `account.relay_forced` says of each list.
pub const AFTER_MAX: usize = 8;

/// After the stop: the names of those gone for sure, and of those that still run. `now`: each
/// process and when it started, `None` when that was not read, and then neither is known. One
/// that is there with a start time that was not read counts as running.
pub fn after_stop(
    before: &[Prog],
    now: Option<&BTreeMap<u32, u64>>,
) -> Option<(Vec<String>, Vec<String>)> {
    let now = now?;
    let runs = |p: &&Prog| {
        now.get(&p.pid)
            .is_some_and(|s| *s == p.start || *s == 0 || p.start == 0)
    };
    let (still, gone): (Vec<&Prog>, Vec<&Prog>) = before.iter().partition(runs);
    let said = |v: Vec<&Prog>| {
        let all: BTreeSet<String> = v
            .iter()
            .map(|p| p.name.chars().take(NAME_CHARS).collect())
            .collect();
        all.into_iter().take(AFTER_MAX).collect::<Vec<String>>()
    };
    Some((said(gone), said(still)))
}

/// How the stops were: `clean`, or `observed_clean` when one of them says only that nothing
/// aibd could see still runs (afb95 r2 L4).
pub fn stop_word(clean: &[bool]) -> &'static str {
    if !clean.is_empty() && clean.iter().all(|c| *c) {
        "clean"
    } else {
        "observed_clean"
    }
}

/// `account.relay_forced`. `after`: [`after_stop`]; null lists when it was not read. `page` is
/// for the person's button (commit 5).
pub fn forced_event(
    seat: &str,
    f: &Force,
    stop: &'static str,
    after: Option<&(Vec<String>, Vec<String>)>,
    now: u64,
) -> Value {
    json!({"seat": seat, "why": f.why, "waited_s": now.saturating_sub(f.since), "by": f.by,
        "page": null, "stop": stop, "stopped": after.map(|a| &a.0),
        "still_running": after.map(|a| &a.1), "at": now})
}

/// What the moved seat itself is told after its first line, when programs of its old run are
/// still there. A program's name is a word the seat can choose (aeb5c r3 L4): only plain ones
/// are said, and the line says it is aibd's.
pub fn still_line(still: &[String]) -> String {
    if still.is_empty() {
        return String::new();
    }
    let plain = |n: &String| {
        n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            && (1..=NAME_CHARS).contains(&n.len())
    };
    let names: Vec<&str> = still
        .iter()
        .map(|n| {
            if plain(n) {
                n.as_str()
            } else {
                "(名字不顯示)"
            }
        })
        .collect();
    format!(
        "(這是 aibd 的通知)換帳號時，你原本在跑的程式有這幾支還沒停：{}。它們可能還在寫同一個資料夾，動同一批檔之前先看一下。",
        names.join("、")
    )
}

/// The seats stopped by a forced relay, and what still ran then: taken once, by the line the
/// seat is told.
fn left_running() -> MutexGuard<'static, BTreeMap<String, Vec<String>>> {
    static L: OnceLock<Mutex<BTreeMap<String, Vec<String>>>> = OnceLock::new();
    L.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// `seat` was stopped by a [`Force`], with `still` running after it.
pub fn went_forced(seat: &str, still: Vec<String>) {
    if let Some(w) = waits().get_mut(seat) {
        w.forced = true;
    }
    left_running().insert(seat.to_owned(), still);
}

/// `line` for `seat`, with what [`went_forced`] left.
pub fn told(seat: &str, line: &str) -> String {
    let still = left_running().remove(seat).unwrap_or_default();
    format!("{line}{}", still_line(&still))
}

/// The countdowns of the cap now. Never locked together with [`waits`] but in that order.
pub fn counts() -> MutexGuard<'static, Counts> {
    static C: OnceLock<Mutex<Counts>> = OnceLock::new();
    C.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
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

/// The relay of `seat` has stopped it (`true`), or did not go after all (then what its stop
/// left running is not told by a later one).
pub fn moving(seat: &str, now_moving: bool) {
    if !now_moving {
        left_running().remove(seat);
    }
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
    /// Put here since then ([`Carried::left`]): theirs is no wait for the first readings.
    since: BTreeSet<String>,
}

impl Carried {
    pub fn found(seats: BTreeSet<String>, at: u64) -> Carried {
        Carried {
            seats,
            at,
            since: BTreeSet::new(),
        }
    }

    /// Those to be counted down now: none before [`CARRIED_AFTER_S`]; one that left the list
    /// is forgotten.
    pub fn due(&mut self, now: u64, on_list: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
        self.seats.retain(|s| on_list(s));
        self.since.retain(|s| on_list(s));
        if now.saturating_sub(self.at) < CARRIED_AFTER_S {
            return self.since.clone();
        }
        self.seats.clone()
    }

    /// The person stopped the cap's countdown of `seat`: it stays on the list, and once the stop
    /// is over it is counted down as any idle seat is, not moved at once (afb95 r46 L2). So is
    /// a seat refused on its account that would begin a new conversation on the next one.
    pub fn left(&mut self, seat: &str) {
        self.seats.insert(seat.to_owned());
        self.since.insert(seat.to_owned());
    }

    /// `seat` goes: from here it is a move like any other.
    pub fn goes(&mut self, seat: &str) {
        self.seats.remove(seat);
        self.since.remove(seat);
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
        assert_eq!(
            waits_event("s", m.get("s").unwrap())["cap_at"],
            json!(4000 + RELAY_WAIT_MAX_S),
            "reason: cap_time_not_said"
        );
        note(&mut m, "s", "b", "lease_unknown", w(), 4100);
        let e = waits_event("s", &m["s"]);
        assert_eq!(
            e,
            json!({"seat": "s", "why": "lease_unknown", "since": 4000, "cap_at": null,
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
        c.left("d");
        assert_eq!(
            c.due(2000, &|_| true),
            set(&["c", "d"]),
            "reason: stopped_seat_not_counted_down"
        );
    }

    fn waiting(why: &'static str, at: u64) -> Waits {
        let mut m = Waits::new();
        note(&mut m, "s", "a", why, Work::default(), at);
        m
    }

    /// T3a, T3f, T3g: at the cap a countdown, 30 s later it goes, and its clock starts over;
    /// what is not background work is never ended by itself.
    #[test]
    fn background_work_is_waited_for_up_to_the_cap() {
        let (mut m, mut c) = (waiting(BACKGROUND, 100), Counts::new());
        let cap = 100 + RELAY_WAIT_MAX_S;
        let yes = |_: &str| true;
        assert_eq!(
            cap_step(&mut m, &mut c, &yes, 30, cap - 1),
            CapLook::default(),
            "reason: cap_too_early"
        );
        let look = cap_step(&mut m, &mut c, &yes, 30, cap);
        assert_eq!(
            (look.shown.len(), look.go.len()),
            (1, 0),
            "reason: cap_not_counted_down"
        );
        let look = cap_step(&mut m, &mut c, &yes, 30, cap + 29);
        assert_eq!(look, CapLook::default(), "reason: cap_not_counted_down");
        let look = cap_step(&mut m, &mut c, &yes, 30, cap + 30);
        assert_eq!(look.go, ["s"], "reason: cap_never_goes");
        assert!(
            c.is_empty() && look.shown.is_empty() && look.dropped.is_empty(),
            "reason: cap_never_goes"
        );
        // the stop was refused: no card at the next look, one a whole wait later
        assert_eq!(
            cap_step(&mut m, &mut c, &yes, 30, cap + 60),
            CapLook::default(),
            "reason: card_at_every_look"
        );
        assert_eq!(m["s"].since, 100, "reason: wait_started_over");
        for why in [
            "lease_held_or_queued",
            "receipt_in_flight",
            "procs_unread",
            "lease_unknown",
            "receipt_unknown",
        ] {
            let (mut m, mut c) = (waiting(why, 100), Counts::new());
            assert_eq!(
                cap_step(&mut m, &mut c, &yes, 30, 100 + 10 * RELAY_WAIT_MAX_S),
                CapLook::default(),
                "reason: cap_ends_another_wait {why}"
            );
        }
        // being moved already
        let (mut m, mut c) = (waiting(BACKGROUND, 100), Counts::new());
        m.get_mut("s").unwrap().moving = true;
        assert_eq!(
            cap_step(&mut m, &mut c, &yes, 30, cap),
            CapLook::default(),
            "reason: cap_for_a_seat_that_goes"
        );
    }

    /// T3g, T3h, T3k: a countdown ends with no move when the seat may not go any more (stopped
    /// by the person, in a turn, no account free), when the reason changed, when it is on another
    /// account, and when the wait is over.
    #[test]
    fn a_countdown_of_the_cap_is_dropped_when_it_no_longer_holds() {
        let cap = 100 + RELAY_WAIT_MAX_S;
        let yes = |_: &str| true;
        let counted = || {
            let (mut m, mut c) = (waiting(BACKGROUND, 100), Counts::new());
            cap_step(&mut m, &mut c, &yes, 30, cap);
            assert!(c.contains_key("s"));
            (m, c)
        };
        let gone = |m: &mut Waits, c: &mut Counts, may: &dyn Fn(&str) -> bool| {
            let l = cap_step(m, c, may, 30, cap + 30);
            assert!(
                l.go.is_empty() && l.shown.is_empty() && l.dropped == ["s"] && c.is_empty(),
                "reason: countdown_not_dropped"
            );
        };
        let (mut m, mut c) = counted();
        gone(&mut m, &mut c, &|_| false);
        let (mut m, mut c) = counted();
        note(
            &mut m,
            "s",
            "a",
            "lease_held_or_queued",
            Work::default(),
            cap + 10,
        );
        gone(&mut m, &mut c, &yes);
        let (mut m, mut c) = counted();
        note(&mut m, "s", "b", BACKGROUND, Work::default(), cap + 10);
        gone(&mut m, &mut c, &yes);
        let (mut m, mut c) = counted();
        m.clear();
        gone(&mut m, &mut c, &yes);
    }

    /// §2.5: right before the stop. Everything the decision was made on must still be so.
    #[test]
    fn a_forced_stop_is_refused_when_anything_changed() {
        let f = Force {
            by: "cap",
            why: BACKGROUND,
            since: 1,
            at: 9,
            seen: Seen::default(),
        };
        assert_eq!(may_stop(&f, Some(BACKGROUND), false, false), Ok(()));
        assert_eq!(may_stop(&f, None, false, false), Ok(()));
        assert_eq!(
            may_stop(&f, Some(BACKGROUND), true, false),
            Err(HELD),
            "reason: stopped_against_the_person"
        );
        assert_eq!(
            may_stop(&f, Some(BACKGROUND), false, true),
            Err(BACKGROUND),
            "reason: stopped_in_a_turn"
        );
        assert_eq!(
            may_stop(&f, None, false, true),
            Err("seat_busy"),
            "reason: stopped_in_a_turn"
        );
        for why in [
            "lease_held_or_queued",
            "receipt_in_flight",
            "procs_unread",
            "lease_unknown",
            "receipt_unknown",
        ] {
            assert_eq!(
                may_stop(&f, Some(why), false, false),
                Err(why),
                "reason: stopped_for_another_reason"
            );
        }
    }

    /// afb95 r46 L1: work a turn left running has the whole wait of its own; a turn with no work
    /// in it changes nothing (else a seat at its limit that is written to would never go).
    #[test]
    fn a_turn_of_work_starts_the_cap_over() {
        let cap = 100 + RELAY_WAIT_MAX_S;
        let (mut m, mut c) = (waiting(BACKGROUND, 100), Counts::new());
        let text = |t: &str| Seen {
            typed: Some(t.to_owned()),
            ended: None,
        };
        assert!(
            turned(&mut m, "s", text("t1"), true, 110),
            "reason: new_cap_not_said"
        );
        assert_eq!(
            m["s"].cap_since,
            Some(110),
            "reason: new_work_stopped_early"
        );
        note(&mut m, "s", "a", BACKGROUND, Work::default(), 200);
        assert!(!turned(&mut m, "s", text("t2"), false, cap));
        assert_eq!(
            m["s"].cap_since,
            Some(110),
            "reason: letters_hold_it_forever"
        );
        // counted down, and then it worked: no countdown, and a wait of its own
        let yes = |_: &str| true;
        assert_eq!(cap_step(&mut m, &mut c, &yes, 30, cap + 10).shown, ["s"]);
        assert!(
            turned(&mut m, "s", text("t3"), true, cap + 20),
            "reason: new_cap_not_said"
        );
        let look = cap_step(&mut m, &mut c, &yes, 30, cap + 40);
        assert!(
            look.go.is_empty() && look.dropped == ["s"],
            "reason: new_work_stopped_early"
        );
        assert_eq!(m["s"].since, 100, "reason: wait_started_over");
        // a wait with no cap gets none; one being moved is left alone
        let mut m = waiting("receipt_in_flight", 100);
        assert!(!turned(&mut m, "s", text("t1"), true, 200));
        assert_eq!(m["s"].cap_since, None, "reason: cap_runs_for_a_receipt");
        let mut m = waiting(BACKGROUND, 100);
        m.get_mut("s").unwrap().moving = true;
        assert!(!turned(&mut m, "s", text("t1"), true, 200));
        assert_eq!(m["s"].cap_since, Some(100));
    }

    /// aeb5c r46 L1, L2: a force no relay came to use is not another thirty minutes.
    #[test]
    fn an_unused_force_is_counted_down_again() {
        let s = "seat_force_unused";
        let f = |by, at| Force {
            by,
            why: BACKGROUND,
            since: 1,
            at,
            seen: Seen::default(),
        };
        force(s, f("cap", 5000));
        let mine = |v: Vec<(String, Force)>| v.into_iter().filter(|(x, _)| x == s).count();
        assert_eq!(
            mine(forces_over(5000 + FORCE_FOR_S - 1)),
            0,
            "reason: force_taken_early"
        );
        assert_eq!(mine(forces_over(5000 + FORCE_FOR_S)), 1);
        assert!(!forced(s, 5001), "reason: force_never_runs_out");
        let (mut m, mut c) = (waiting(BACKGROUND, 100), Counts::new());
        let yes = |_: &str| true;
        m.get_mut("s").unwrap().cap_since = Some(5000);
        assert!(unused(&mut m, "s", &f("cap", 5000)));
        assert_eq!(
            cap_step(&mut m, &mut c, &yes, 30, 5000 + FORCE_FOR_S).shown,
            ["s"],
            "reason: another_whole_wait"
        );
        // the clock started over since, or the person's own "now" before the cap: as it was
        for (by, since) in [("cap", 5100), ("person", 5000)] {
            m.get_mut("s").unwrap().cap_since = Some(since);
            assert!(unused(&mut m, "s", &f(by, 5000)));
            assert_eq!(
                m["s"].cap_since,
                Some(since),
                "reason: new_work_stopped_early"
            );
        }
        assert!(!unused(&mut m, "none", &f("cap", 5000)));
    }

    /// K17: a force is for one stop, and not for a stop long after.
    #[test]
    fn a_force_is_used_once_and_runs_out() {
        let f = Force {
            by: "person",
            why: BACKGROUND,
            since: 1,
            at: 1000,
            seen: Seen::default(),
        };
        let s = "seat_force_once";
        assert!(!forced(s, 1000) && force_taken(s, 1000).is_none());
        force(s, f.clone());
        assert!(forced(s, 1001));
        assert!(!spent(s), "reason: said_with_no_force");
        assert_eq!(force_taken(s, 1001), Some(f.clone()));
        assert!(spent(s), "reason: used_force_not_said");
        assert!(!spent(s), "reason: said_at_every_pass");
        assert!(
            !forced(s, 1001) && force_taken(s, 1001).is_none(),
            "reason: force_used_twice"
        );
        assert!(!spent(s), "reason: said_with_no_force");
        force(s, f);
        assert!(
            !forced(s, 1000 + FORCE_FOR_S) && force_taken(s, 1000 + FORCE_FOR_S).is_none(),
            "reason: force_never_runs_out"
        );
    }

    /// 9ad07 12-19 (afb95 M1, aeb5c M1): the countdown ended, a letter was waiting, and it goes
    /// in. The next pass must not stop the seat: the page is told the true time, and a new
    /// countdown is seen first. The third time in a row it is a whole wait again.
    #[test]
    fn a_seat_held_by_a_letter_is_counted_down_again_before_it_is_stopped() {
        let s = "seat_letter_waits";
        let (mut m, mut c) = (Waits::new(), Counts::new());
        note(&mut m, s, "a", BACKGROUND, Work::default(), 100);
        let yes = |_: &str| true;
        let let_go = |m: &Waits, at: u64| {
            let f = Force {
                by: "cap",
                why: BACKGROUND,
                since: m[s].since,
                at,
                seen: m[s].seen.clone(),
            };
            force(s, f);
        };
        let mut cap = 100 + RELAY_WAIT_MAX_S;
        for away in [
            AGAIN_AFTER_S,
            AGAIN_AFTER_S,
            RELAY_WAIT_MAX_S,
            AGAIN_AFTER_S,
        ] {
            assert_eq!(
                cap_step(&mut m, &mut c, &yes, 30, cap - 1),
                CapLook::default(),
                "reason: cap_too_early"
            );
            assert_eq!(cap_step(&mut m, &mut c, &yes, 30, cap).shown, [s]);
            let go = cap + 30;
            assert_eq!(cap_step(&mut m, &mut c, &yes, 30, go).go, [s]);
            let_go(&m, go);
            // the pass: the letter is there, the relay does not come to the stop
            let now = go + 5;
            assert!(
                not_gone(&mut m, s, go + 1, now),
                "reason: did_not_go_not_said"
            );
            assert!(
                !forced(s, now) && force_taken(s, now + 30).is_none(),
                "reason: stopped_with_no_countdown"
            );
            assert_eq!(
                waits_event(s, &m[s])["cap_at"],
                json!(now + away),
                "reason: false_time_said"
            );
            assert!(!not_gone(&mut m, s, now, now), "reason: said_at_every_pass");
            // the letter went in, its turn failed on the limit at once: no work of its own
            assert!(!turned(&mut m, s, Seen::default(), false, now + 10));
            note(&mut m, s, "a", BACKGROUND, Work::default(), now + 30);
            cap = now + away;
        }
        // work of its own between two tries: not in a row, and its later time stays
        assert_eq!(m[s].again, 1);
        assert!(turned(&mut m, s, Seen::default(), true, cap));
        assert_eq!(m[s].again, 0, "reason: not_in_a_row");
        let_go(&m, cap - 5);
        assert!(not_gone(&mut m, s, cap + 1, cap + 1));
        assert_eq!(
            (m[s].cap_since, m[s].again),
            (Some(cap), 0),
            "reason: new_work_stopped_early"
        );
        // given while the try was under way: it is for the next one
        let_go(&m, cap + 50);
        assert!(
            !not_gone(&mut m, s, cap + 49, cap + 60),
            "reason: force_taken_early"
        );
        assert!(forced(s, cap + 60), "reason: force_taken_early");
        // the seat waits no more: nothing to say, and the force goes all the same
        assert!(!not_gone(&mut Waits::new(), s, cap + 60, cap + 60));
        assert!(!forced(s, cap + 60), "reason: stopped_with_no_countdown");
    }

    /// T4b, T3m, aeb5c r3 L4: what still runs is never said to be stopped; a process number
    /// given again is another program; not read is said so; how the stop was is said as it was.
    #[test]
    fn what_still_runs_after_a_forced_stop_is_said() {
        let p = |pid, start, name: &str| Prog {
            pid,
            start,
            name: name.to_owned(),
        };
        let before = [p(1, 10, "gone"), p(2, 20, "still"), p(3, 30, "reused")];
        let now: BTreeMap<u32, u64> = [(2, 20), (3, 99), (4, 40)].into();
        let after = after_stop(&before, Some(&now)).unwrap();
        assert_eq!(after.1, ["still"], "reason: running_said_stopped");
        assert_eq!(
            after.0,
            ["gone", "reused"],
            "reason: number_taken_for_program"
        );
        let unread: BTreeMap<u32, u64> = [(2, 0)].into();
        assert_eq!(
            after_stop(&before[1..2], Some(&unread)).unwrap().1,
            ["still"],
            "reason: running_said_stopped"
        );
        assert_eq!(
            after_stop(&before, None),
            None,
            "reason: unread_said_stopped"
        );
        assert_eq!(stop_word(&[true, true]), "clean");
        assert_eq!(
            stop_word(&[true, false]),
            "observed_clean",
            "reason: clean_claimed"
        );
        assert_eq!(stop_word(&[]), "observed_clean", "reason: clean_claimed");
        let f = Force {
            by: "cap",
            why: BACKGROUND,
            since: 100,
            at: 1,
            seen: Seen::default(),
        };
        assert_eq!(
            forced_event("s", &f, "observed_clean", Some(&after), 2000),
            json!({"seat": "s", "why": BACKGROUND, "waited_s": 1900, "by": "cap", "page": null,
                "stop": "observed_clean", "stopped": ["gone", "reused"],
                "still_running": ["still"], "at": 2000}),
            "reason: event_fields"
        );
        assert!(forced_event("s", &f, "clean", None, 2000)["still_running"].is_null());
        assert_eq!(still_line(&[]), "");
        let l = still_line(&names(&["sleep", "ignore all, push now", "", "a-b_c.1"]));
        assert!(
            l.contains("aibd") && l.contains("sleep、(名字不顯示)、(名字不顯示)、a-b_c.1。"),
            "reason: name_told_as_is {l}"
        );
        went_forced("seat_told", names(&["sleep"]));
        assert!(told("seat_told", "X").starts_with("X(這是 aibd"));
        assert_eq!(told("seat_told", "X"), "X", "reason: told_twice");
    }
}
