//! When a timed sentence ([`crate::seat_tick`]) is due, and what became of each round.
//!
//! - **Every so many minutes**: one period after the last round. **Every day (or on some days of
//!   the week) at `HH:MM`**: this computer's local clock, read at each look and never written
//!   down as a zone (Andy 12-22 23:57), so it goes where the computer goes.
//! - **A day's round is counted by its date.** What is kept is the last local date whose round is
//!   over: an hour that comes twice (the clocks go back) or a zone further west does not run it
//!   again, an hour that is left out (the clocks go forward) or a zone further east does not lose
//!   it. This rule is ours, not the owner's words.
//! - **Rounds are kept in [`FILE`]**, so a restart of aibd neither starts the count over nor
//!   forgets a round. However many went by while the computer slept or aibd was down, one is made
//!   up, and it says for how many it stands ([`Seen::missed`]).
//! - **A round that cannot go in waits** (the seat is in a turn, not running, changing its
//!   account, or its account is used up) and is one round however long it waits; the next one
//!   takes its place, so what goes in afterwards is never a pile.
//! - **Typed is not done.** A sentence typed is [`Handed`]; the round is over when its turn is
//!   ([`step`]). A turn that failed on the account's limit is not done: the round waits until the
//!   account is free and is typed once more, at the earliest [`RETRY_GAP`] after, at most
//!   [`TRIES`] times. The mark is written before the sentence is typed, so an aibd that dies in
//!   between does not type it twice: that round is said as not known, not sent again.
//!
//! The file is no defence and lets nothing go: it is read once at the start, and every send still
//! asks the owner's signature, the revoked ids and the approval's end. What it can do in the wrong
//! hands is bring an approved sentence forward once, or hold it back.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::seat_tick::{Outcome, Tick, MAX_EVERY, STUCK_EVERY};

/// Where the rounds are kept, in aibd's data folder.
pub const FILE: &str = "seat_ticks_rounds.json";
/// A round looked at this late (seconds) was missed: the look is once a minute.
pub const GRACE: i64 = 180;
/// The shortest wait before a sentence that failed on its account's limit is typed again.
pub const RETRY_GAP: i64 = 15 * 60;
/// A round is typed at most this many times.
pub const TRIES: u32 = 3;
/// A bot's letter not answered for a whole period, and at least this long, makes room for the next.
pub const LETTER_WAIT: i64 = 3600;
/// How many rounds the page can look back on.
pub const HIST: usize = 8;
const DAY: i64 = 86_400;

/// This computer's local clock: the date as a day number (1970-01-01 is 0) and the minute of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub day: i64,
    pub minute: i64,
}

/// `HH:MM` as minutes of the day (two digits each).
pub fn minute_of(hm: &str) -> Option<i64> {
    let b = hm.as_bytes();
    if b.len() != 5 || b[2] != b':' || !hm.is_ascii() {
        return None;
    }
    let two = |a: u8, b: u8| {
        (a.is_ascii_digit() && b.is_ascii_digit())
            .then(|| i64::from(a - b'0') * 10 + i64::from(b - b'0'))
    };
    let (h, m) = (two(b[0], b[1])?, two(b[3], b[4])?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// The days of the week an entry runs on: `""` every day, else `1` (Monday) to `7` (Sunday),
/// each once and in order, not all seven (that is every day).
pub fn days_ok(days: &str) -> bool {
    days.len() < 7
        && days.bytes().all(|b| (b'1'..=b'7').contains(&b))
        && days.as_bytes().windows(2).all(|w| w[0] < w[1])
}

/// The local clock at the unix second `at` from what the system says of it (`MM-DD HH:MM`): the
/// date is the one of the three around the UTC date that has this month and day.
pub fn local_from(at: i64, said: &str) -> Option<Local> {
    let (md, hm) = said.trim().split_once(' ')?;
    let minute = minute_of(hm)?;
    let utc = at.div_euclid(DAY);
    (utc - 1..=utc + 1)
        .find(|d| crate::sessions::rfc3339_of_unix(d * DAY).get(5..10) == Some(md))
        .map(|day| Local { day, minute })
}

/// The local clock now, asked of the system; none when it does not say.
pub fn local_at(at: i64) -> Option<Local> {
    local_from(at, &crate::touch::date_says_now(at, "+%m-%d %H:%M")?)
}

/// Does `t` run on the date `day`?
fn runs_on(t: &Tick, day: i64) -> bool {
    // 1970-01-01 was a Thursday
    let iso = (day + 3).rem_euclid(7) + 1;
    t.days.is_empty()
        || t.days
            .bytes()
            .any(|b| i64::from(b.saturating_sub(b'0')) == iso)
}

/// The last date whose `t.daily` has come at `l`.
fn come(t: &Tick, l: Local) -> i64 {
    let at = minute_of(&t.daily).unwrap_or(0);
    l.day - i64::from(l.minute < at)
}

/// In how many days from `l` the next round of the daily `t` is (0: today), `over` being the last
/// date done.
pub fn next_in_days(t: &Tick, l: Local, over: Option<i64>) -> Option<i64> {
    let from = come(t, l).max(over.unwrap_or(i64::MIN)) + 1;
    (from..from + 8)
        .find(|d| runs_on(t, *d))
        .map(|d| (d - l.day).max(0))
}

/// A sentence typed (or a letter put in a bot's mailbox) whose end is not known yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handed {
    /// When, in unix seconds, and as aibd's record of the seat's last text has it.
    pub at: i64,
    pub began: String,
    /// The account the seat was on, when known.
    pub account: Option<String>,
    /// A daily round's date, over once this is.
    pub day: Option<i64>,
    /// Its turn was seen to fail on the account's limit.
    pub limited: bool,
    /// How its turn ended by the program's own result line (none: no such line was seen).
    pub ended: Option<bool>,
    /// The seat was seen in no turn with no such line yet: the next look says how it stands.
    pub idle: bool,
    /// A bot's letter: its id.
    pub letter: Option<String>,
    /// That letter stood in the bot's queue at the last look.
    pub queued: bool,
    /// Typed by this run of aibd (never read from the file: false).
    #[serde(skip)]
    pub here: bool,
}

/// One round that is over, as the page looks back on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub at: i64,
    pub end: String,
    #[serde(default)]
    pub missed: u32,
}

/// One entry's rounds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// The approval these rounds are of: another one starts afresh.
    pub id: String,
    /// The time the next period is counted from.
    pub base: Option<i64>,
    /// A daily entry: the last local date whose round is over.
    pub day: Option<i64>,
    /// When the round now due was first looked at, and how many rounds it stands for as of the last
    /// look (0: it is in time; 1: only itself, late).
    pub due_at: Option<i64>,
    pub missed: u32,
    /// Why the round now due has not gone in (the page's word; empty: nothing waits).
    pub waits: String,
    /// How often the round now due was typed and failed on the account's limit.
    pub tries: u32,
    pub handed: Option<Handed>,
    /// When the last round ended, how (`sent` or why not), and how many it made up.
    pub last_at: Option<i64>,
    pub last: String,
    pub last_missed: u32,
    /// Rounds in a row that were skipped, and whole periods a due sentence has waited.
    pub stuck: u32,
    pub late: u32,
    /// Its owner was told that the round now due waits for them ([`called`]).
    pub told: bool,
    /// Rounds so far (sent or skipped).
    pub round: u64,
    pub hist: Vec<Mark>,
}

impl Seen {
    /// `t` seen for the first time (or approved anew): its first round is one period away, or
    /// the next time its hour comes.
    fn first(t: &Tick, now: i64, local: Option<Local>) -> Seen {
        Seen {
            id: t.id.clone(),
            base: Some(now),
            day: day_over(t, local),
            ..Seen::default()
        }
    }

    /// `t` approved anew (another hour, other words, the thirty days over): counted afresh, and what
    /// the seat did so far is kept to look back on. A sentence still in its turn stays.
    fn anew(self, t: &Tick, now: i64, local: Option<Local>) -> Seen {
        Seen {
            handed: self.handed.map(|h| Handed { day: None, ..h }),
            last_at: self.last_at,
            last: self.last,
            last_missed: self.last_missed,
            round: self.round,
            hist: self.hist,
            ..Seen::first(t, now, local)
        }
    }

    /// The round is over at `at` with `end`.
    fn over(&mut self, at: i64, end: &str) {
        let missed = self.missed;
        self.last_at = Some(at);
        self.last = end.to_owned();
        self.last_missed = missed;
        self.round += 1;
        self.late = 0;
        self.told = false;
        self.tries = 0;
        self.missed = 0;
        self.due_at = None;
        self.waits = String::new();
        self.handed = None;
        self.hist.push(Mark {
            at,
            end: end.to_owned(),
            missed,
        });
        let drop = self.hist.len().saturating_sub(HIST);
        self.hist.drain(..drop);
    }
}

/// For a daily `t`: the last date that has come.
pub fn day_over(t: &Tick, local: Option<Local>) -> Option<i64> {
    if t.daily.is_empty() {
        return None;
    }
    local.map(|l| come(t, l))
}

/// The rounds of `t` that have come and are not over: how many, and how late (seconds) the
/// oldest is for an entry on a period, the newest for a daily one.
fn come_due(t: &Tick, s: &Seen, now: i64, local: Option<Local>) -> Option<(u32, i64)> {
    if t.daily.is_empty() {
        let p = i64::from(t.every_min.max(1)) * 60;
        let gone = now.saturating_sub(s.base?);
        let n = gone / p;
        return (n >= 1).then(|| (u32::try_from(n).unwrap_or(u32::MAX), gone - p));
    }
    let l = local?;
    let last = come(t, l);
    // the oldest looked at is a year and a bit back: an approval lasts thirty days
    let from = s.day?.max(last - 400);
    let days: Vec<i64> = (from + 1..=last).filter(|d| runs_on(t, *d)).collect();
    let newest = *days.last()?;
    let late = (l.day - newest) * DAY + (l.minute - minute_of(&t.daily)?) * 60;
    Some((u32::try_from(days.len()).unwrap_or(u32::MAX), late))
}

/// The entries with a round due at `now` (unix seconds). A seat not in `seen` yet is put there
/// and is not due; seats no longer on the list are dropped. One whose last sentence is still
/// [`Handed`] is not due: a round never goes in on top of another.
pub fn due(
    list: &[Tick],
    seen: &mut HashMap<String, Seen>,
    now: i64,
    local: Option<Local>,
) -> Vec<Tick> {
    seen.retain(|s, _| list.iter().any(|t| &t.seat_id == s));
    let mut out = Vec::new();
    for t in list {
        let s = match seen.get_mut(&t.seat_id) {
            Some(s) if s.id == t.id => s,
            _ => {
                let was = seen.remove(&t.seat_id).unwrap_or_default();
                seen.insert(t.seat_id.clone(), was.anew(t, now, local));
                continue;
            }
        };
        // stopped by itself: neither due nor missed ([`rest`] when it goes again)
        if t.off {
            continue;
        }
        // a clock set back, or a date the computer has not come to: counted from now
        if s.base.is_none_or(|b| b > now) {
            s.base = Some(now);
        }
        if let (false, Some(l)) = (t.daily.is_empty(), local) {
            if s.day.is_none_or(|d| d > l.day + 1) {
                s.day = Some(come(t, l));
            }
        }
        if s.handed.is_some() {
            continue;
        }
        let Some((n, late)) = come_due(t, s, now, local) else {
            continue;
        };
        s.due_at.get_or_insert(now);
        // counted at each look, so also what went by while the round waited is said when it goes
        s.missed = if late > GRACE { n } else { 0 };
        out.push(t.clone());
    }
    out
}

/// Book one try of `t`; `Some((rounds, why))` when a `seat.tick_stuck` is due: at [`STUCK_EVERY`]
/// rounds in a row that did not go in, and every [`STUCK_EVERY`] more.
pub fn after(
    seen: &mut Seen,
    out: &Outcome,
    t: &Tick,
    now: i64,
    local: Option<Local>,
) -> Option<(u32, &'static str)> {
    let over = |s: &mut Seen, end: &str| {
        s.over(now, end);
        s.base = Some(now);
        s.day = s.day.max(day_over(t, local));
    };
    match out {
        Outcome::Handed(h) => {
            seen.waits = String::new();
            seen.late = 0;
            // a very short turn can be over before this is written down: how it ended stays
            let was = seen.handed.take().filter(|w| w.at == h.at);
            let (ended, limited) = was.map_or((None, false), |w| (w.ended, w.limited));
            seen.handed = Some(Handed {
                ended: h.ended.or(ended),
                limited: h.limited || limited,
                ..h.clone()
            });
            None
        }
        Outcome::Planned => {
            over(seen, "planned");
            seen.stuck = 0;
            None
        }
        Outcome::Skipped(why) => {
            over(seen, why);
            seen.stuck += 1;
            seen.stuck
                .is_multiple_of(STUCK_EVERY)
                .then_some((seen.stuck, *why))
        }
        Outcome::Later(why) => {
            seen.waits = (*why).to_owned();
            let since = seen
                .handed
                .as_ref()
                .map(|h| h.at)
                .or(seen.due_at)
                .unwrap_or(now);
            let period = i64::from(t.every_min.clamp(1, MAX_EVERY)) * 60;
            let late = u32::try_from((now - since).max(0) / period).unwrap_or(u32::MAX);
            // waiting for its account or for its own turn to end is no trouble, however long
            let tell = late > seen.late && late.is_multiple_of(STUCK_EVERY) && !patient(why);
            seen.late = late;
            let call = !seen.told && called(t, seen, now);
            seen.told |= call;
            (tell || call).then_some((seen.stuck.saturating_add(late).max(1), *why))
        }
    }
}

/// Why a round waits: its letter is still in the bot's own queue.
pub const LETTER_QUEUED: &str = "letter_queued";

/// Is a round that waits for `why` one that goes on by itself: nobody has to look at it.
pub fn patient(why: &str) -> bool {
    [LIMIT, PAID, WORKING, "letter_open"].contains(&why)
}

/// An entry by the hour of the day whose round waits this long (seconds) for something that does not
/// end by itself needs its owner: its period is a day, and three of them are too long to say so.
pub const CALL_AFTER: i64 = 3600;

/// Does the round `t` waits with need its owner by [`CALL_AFTER`]?
pub fn called(t: &Tick, s: &Seen, now: i64) -> bool {
    let long = s.due_at.is_some_and(|d| now - d >= CALL_AFTER);
    long && !t.daily.is_empty() && !s.waits.is_empty() && !patient(&s.waits)
}

/// When the newest round missed so far should have gone in, `MM-DD HH:MM` (`say` tells it of a unix
/// second): the round that is made up says so. `None`: none was missed.
pub fn meant_for(
    t: &Tick,
    s: &Seen,
    local: Option<Local>,
    say: &dyn Fn(i64) -> Option<String>,
) -> Option<String> {
    if s.missed == 0 {
        return None;
    }
    if t.daily.is_empty() {
        return say(s.base? + i64::from(s.missed) * i64::from(t.every_min) * 60);
    }
    let last = come(t, local?);
    let day = (last - 7..=last).rev().find(|d| runs_on(t, *d))?;
    let date = crate::sessions::rfc3339_of_unix(day * DAY);
    Some(format!("{} {}", date.get(5..10)?, t.daily))
}

/// The handed round of `t` is over with `end`. The next period is counted from when it was typed;
/// after a turn longer than the period from its end, or one round would follow another with no
/// rest between. A daily hour that came meanwhile is due now, not missed.
pub fn settled(s: &mut Seen, t: &Tick, end: &str, now: i64, local: Option<Local>) {
    let Some(h) = s.handed.clone() else {
        return;
    };
    s.over(now, end);
    // (not known whether it was done: the count is left as it is)
    match end {
        DONE | WENT_ON => s.stuck = 0,
        UNKNOWN | UNSEEN => {}
        _ => s.stuck += 1,
    }
    let long = now - h.at >= i64::from(t.every_min) * 60;
    s.base = Some(if long { now } else { h.at });
    s.day = s.day.max(h.day);
    if come_due(t, s, now, local).is_some() {
        s.due_at = Some(now);
    }
}

/// What aibd sees of a seat whose sentence is [`Handed`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    /// A program of the seat runs.
    pub live: bool,
    pub in_turn: bool,
    /// Something was typed to it after the sentence.
    pub more_typed: bool,
    /// Its last turn, after the last text, failed on its account's limit.
    pub limited: bool,
    /// The account it is on can take nothing now.
    pub full: bool,
    /// It went to another account and its conversation did not come along.
    pub anew: bool,
}

/// What to do with a handed sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Not over: why.
    Wait(&'static str),
    /// Over: how.
    Over(&'static str),
    /// It was not done: the round is due again.
    Again,
}

/// The seat's account can take nothing (or the last turn failed on its limit just now).
pub const LIMIT: &str = "account_limit";
/// The seat is on a paid key for now, its owner did not let the sentence spend: it waits for the
/// plan's own account.
pub const PAID: &str = "account_costs";
/// As [`PAID`], and one of the plan's accounts is free again: the seat takes it when it is started
/// anew, which is its owner's to do.
pub const BACK: &str = "account_back";
/// It has nothing but what is paid for, and its owner did not let the sentence spend.
pub const COSTS: &str = "costs_not_ticked";
/// It is in the seat, whose turn is not over.
pub const WORKING: &str = "seat_in_turn";
/// The turn with it ended.
pub const DONE: &str = "sent";
/// It was cut off by the limit, and the same conversation went on later.
pub const WENT_ON: &str = "went_on";
/// Whether it was done is not known: aibd or the seat stopped before its turn was seen to end.
/// Never typed again.
pub const UNKNOWN: &str = "end_unknown";
/// Its turn ended with an error of its own (not the account's limit), or was stopped by hand.
pub const FAILED: &str = "turn_failed";
/// Its turn is over and the program said nothing of how.
pub const UNSEEN: &str = "ended_unseen";
/// Typed [`TRIES`] times, and each time the account was used up.
pub const GAVE_UP: &str = "account_limit_again";

pub fn step(h: &Handed, l: &Look, now: i64, tries: u32) -> Step {
    if l.in_turn {
        return Step::Wait(WORKING);
    }
    let limited = l.limited || h.limited;
    if limited && !l.limited {
        // what came after it in the same conversation went well: the seat went on from there
        if l.more_typed && !l.anew {
            return Step::Over(WENT_ON);
        }
    }
    if limited {
        if tries + 1 >= TRIES {
            return Step::Over(GAVE_UP);
        }
        return if l.full || now - h.at < RETRY_GAP {
            Step::Wait(LIMIT)
        } else {
            Step::Again
        };
    }
    if !h.here || !l.live {
        return Step::Over(UNKNOWN);
    }
    // the line can come a moment after the turn is over: one more look before it is given up
    if h.ended.is_none() && !h.idle {
        return Step::Wait(WORKING);
    }
    Step::Over(match h.ended {
        Some(true) => DONE,
        Some(false) => FAILED,
        None => UNSEEN,
    })
}

/// A bot's letter that stood in its queue for long (the bot paused, its day's count full) has gone out
/// ([`Handed::queued`]): its round is the one of now. The hours that came while it stood are not owed,
/// or a second letter would follow it at once.
pub fn left_queue(h: &mut Handed, queued: bool, t: &Tick, now: i64, local: Option<Local>) {
    if h.queued && !queued && now - h.at > GRACE {
        h.at = now;
        h.day = h.day.max(day_over(t, local));
    }
    h.queued = queued;
}

/// The end of a bot's letter from its row (`status`, `failed`) at `now`: `period` seconds long is
/// the entry's. One still in the bot's queue is waited for however long: the next would be put
/// behind it, and all would go out together (each paid for, where the bot is).
pub fn letter_step(status: Option<&str>, failed: bool, at: i64, now: i64, period: i64) -> Step {
    match status {
        None => Step::Over(UNKNOWN),
        Some(_) if failed => Step::Over("letter_failed"),
        Some("queued") => Step::Wait(LETTER_QUEUED),
        Some("delivered" | "read") if now - at >= period.max(LETTER_WAIT) => {
            Step::Over("letter_not_answered")
        }
        Some("delivered" | "read") => Step::Wait("letter_open"),
        Some(_) => Step::Over(DONE),
    }
}

/// The paused list goes again: what was due while it stood is no missed round.
pub fn rest(list: &[Tick], seen: &mut HashMap<String, Seen>, now: i64, local: Option<Local>) {
    for t in list {
        if let Some(s) = seen.get_mut(&t.seat_id) {
            s.base = Some(now);
            s.day = s.day.max(day_over(t, local));
            s.due_at = None;
            s.missed = 0;
            s.waits = String::new();
        }
    }
}

/// The rounds in `bytes`; one that does not read is none, as before there was a file.
pub fn parse(bytes: &[u8]) -> HashMap<String, Seen> {
    serde_json::from_slice(bytes).unwrap_or_default()
}

/// The rounds kept in the folder's file (none there, or none that reads: empty).
pub fn load(path: &std::path::Path) -> HashMap<String, Seen> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => {
            std::fs::read(path).map(|b| parse(&b)).unwrap_or_default()
        }
        _ => HashMap::new(),
    }
}

/// The bytes of `seen` in the file, the seats in order.
pub fn bytes_of(seen: &HashMap<String, Seen>) -> Vec<u8> {
    let sorted: std::collections::BTreeMap<_, _> = seen.iter().collect();
    serde_json::to_vec(&sorted).unwrap_or_default()
}

/// Keep `seen`, whole or not at all, readable by this user only.
pub fn save(path: &std::path::Path, seen: &HashMap<String, Seen>) -> Result<(), String> {
    crate::platform::write_private_file(path, &bytes_of(seen)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const MIN: i64 = 60;
    fn every(seat: &str, min: u32) -> Tick {
        Tick {
            seat_id: seat.into(),
            every_min: min,
            text: "x".into(),
            ..Tick::default()
        }
    }
    fn daily(hm: &str, days: &str) -> Tick {
        Tick {
            daily: hm.into(),
            days: days.into(),
            ..every("a", MAX_EVERY)
        }
    }
    fn at(day: i64, hm: &str) -> Option<Local> {
        Some(Local {
            day,
            minute: minute_of(hm).unwrap(),
        })
    }
    fn hand(at: i64) -> Handed {
        Handed {
            at,
            here: true,
            ended: Some(true),
            ..Handed::default()
        }
    }

    #[test]
    fn a_time_is_two_digits_each_and_days_are_monday_to_sunday_once() {
        assert_eq!(minute_of("09:05"), Some(545));
        for bad in ["9:05", "24:00", "09:60", "09-05", "", "0９:05", "+9:05"] {
            assert_eq!(minute_of(bad), None, "reason: time_taken {bad}");
        }
        for ok in ["", "1", "12345", "67"] {
            assert!(days_ok(ok), "reason: days_refused {ok}");
        }
        for bad in ["0", "8", "11", "21", "1234567", "1,2"] {
            assert!(!days_ok(bad), "reason: days_taken {bad}");
        }
    }

    /// The system says the month and day only; the date is found beside the UTC one, over a new
    /// year too.
    #[test]
    fn the_local_date_is_found_beside_the_utc_one() {
        let ny = 1_798_761_600; // 2027-01-01T00:00:00Z
        let d = ny / DAY;
        let l = local_from(ny, "12-31 19:00").unwrap();
        assert_eq!((l.day, l.minute), (d - 1, 19 * 60), "reason: west");
        let l = local_from(ny - 1, "01-01 07:59").unwrap();
        assert_eq!((l.day, l.minute), (d, 7 * 60 + 59), "reason: east");
        assert_eq!(local_from(ny, "06-01 07:59"), None, "reason: odd_date");
        assert_eq!(local_from(ny, "01-01"), None);
        // 2027-01-01 is a Friday
        assert!(runs_on(&daily("09:00", "5"), d), "reason: weekday");
        assert!(!runs_on(&daily("09:00", "4"), d) && runs_on(&daily("09:00", ""), d));
    }

    /// However many rounds went by while nobody looked, one is due, and it says how many.
    #[test]
    fn a_missed_round_is_made_up_once_and_says_for_how_many() {
        let list = [every("a", 30)];
        let mut seen = HashMap::new();
        assert!(due(&list, &mut seen, 0, None).is_empty());
        // the look a little late is in time
        assert_eq!(due(&list, &mut seen, 31 * MIN, None).len(), 1);
        assert_eq!(seen["a"].missed, 0, "reason: a_late_look_is_a_miss");
        let s = seen.get_mut("a").unwrap();
        assert_eq!(
            after(
                s,
                &Outcome::Handed(hand(31 * MIN)),
                &list[0],
                31 * MIN,
                None
            ),
            None
        );
        settled(s, &list[0], DONE, 32 * MIN, None);
        // six hours asleep, or aibd down: read back from the file
        let kept = serde_json::to_vec(&seen).unwrap();
        let mut seen = parse(&kept);
        let now = 32 * MIN + 6 * 3600;
        assert_eq!(due(&list, &mut seen, now, None).len(), 1, "reason: lost");
        assert_eq!(seen["a"].missed, 12, "reason: missed_not_counted");
        let s = seen.get_mut("a").unwrap();
        after(s, &Outcome::Handed(hand(now)), &list[0], now, None);
        settled(s, &list[0], DONE, now + MIN, None);
        assert_eq!((s.last_missed, s.missed), (12, 0));
        assert!(
            due(&list, &mut seen, now + 2 * MIN, None).is_empty(),
            "reason: made_up_twice"
        );
        assert_eq!(due(&list, &mut seen, now + 30 * MIN, None).len(), 1);
    }

    #[test]
    fn a_daily_round_comes_once_a_date_whatever_the_clock_does() {
        let t = [daily("02:30", "")];
        let d = 20_000;
        let mut seen = HashMap::new();
        // set after its hour: the first is tomorrow's; before it, today's
        assert!(due(&t, &mut seen, 0, at(d, "10:00")).is_empty());
        assert_eq!(seen["a"].day, Some(d), "reason: past_hour_today_due");
        assert!(due(&t, &mut seen, 1, at(d + 1, "02:29")).is_empty());
        assert_eq!(due(&t, &mut seen, 2, at(d + 1, "02:30")).len(), 1);
        assert_eq!(seen["a"].missed, 0);
        let done = |now: i64, l: Option<Local>, seen: &mut HashMap<String, Seen>| {
            after(seen.get_mut("a").unwrap(), &Outcome::Planned, &t[0], now, l);
        };
        done(3, at(d + 1, "02:30"), &mut seen);
        // the clocks go back: 02:30 comes a second time
        assert!(
            due(&t, &mut seen, 4, at(d + 1, "02:00")).is_empty()
                && due(&t, &mut seen, 5, at(d + 1, "02:31")).is_empty(),
            "reason: twice_when_the_clocks_go_back"
        );
        // they go forward: 02:30 does not come, 03:00 does
        assert_eq!(
            due(&t, &mut seen, 6, at(d + 2, "03:00")).len(),
            1,
            "reason: lost_when_the_clocks_go_forward"
        );
        done(7, at(d + 2, "03:00"), &mut seen);
        // west over the date line, and the same date again
        assert!(due(&t, &mut seen, 8, at(d + 1, "22:00")).is_empty());
        assert!(
            due(&t, &mut seen, 9, at(d + 2, "02:30")).is_empty(),
            "reason: twice_in_a_zone_further_west"
        );
        // asleep for three dates: one, for three
        assert_eq!(due(&t, &mut seen, 10, at(d + 5, "09:00")).len(), 1);
        assert_eq!(seen["a"].missed, 3);
        done(11, at(d + 5, "09:00"), &mut seen);
        assert!(due(&t, &mut seen, 12, at(d + 5, "23:59")).is_empty());
        // a clock that is not read lets nothing go
        assert!(due(&t, &mut seen, 13, None).is_empty());
    }

    #[test]
    fn a_weekly_round_runs_on_its_days_only() {
        let d = 20_004; // a Tuesday
        assert!(runs_on(&daily("09:00", "2"), d));
        let t = [daily("09:00", "15")];
        let mut seen = HashMap::new();
        assert!(due(&t, &mut seen, 0, at(d, "08:00")).is_empty());
        assert_eq!(next_in_days(&t[0], at(d, "08:00").unwrap(), None), Some(3));
        assert!(
            due(&t, &mut seen, 1, at(d, "09:00")).is_empty(),
            "reason: ran_on_a_tuesday"
        );
        assert_eq!(due(&t, &mut seen, 2, at(d + 3, "09:00")).len(), 1);
        // today's still to come, today's over
        let e = daily("09:00", "");
        assert_eq!(next_in_days(&e, at(d, "08:00").unwrap(), None), Some(0));
        assert_eq!(next_in_days(&e, at(d, "09:00").unwrap(), None), Some(1));
        assert_eq!(next_in_days(&e, at(d, "08:00").unwrap(), Some(d)), Some(1));
    }

    /// A round that waits is one round, and the next takes its place.
    #[test]
    fn a_waiting_round_stays_one_and_is_not_said_missed() {
        let t = [every("a", 20)];
        let mut seen = HashMap::new();
        due(&t, &mut seen, 0, None);
        for m in [20, 21, 45, 90] {
            assert_eq!(due(&t, &mut seen, m * MIN, None).len(), 1);
            let s = seen.get_mut("a").unwrap();
            // a wait that is over by itself calls nobody; one for a seat that is closed does
            let mut same = s.clone();
            let told = after(&mut same, &Outcome::Later(LIMIT), &t[0], m * MIN, None);
            assert_eq!(told, None, "reason: a_patient_wait_told");
            assert_eq!(
                (same.waits.as_str(), same.missed, same.round, same.stuck),
                (LIMIT, same.missed, 0, 0)
            );
            let told = after(s, &Outcome::Later("seat_not_running"), &t[0], m * MIN, None);
            assert_eq!(told.is_some(), m == 90, "reason: told_at {m}");
        }
        let s = seen.get_mut("a").unwrap();
        after(s, &Outcome::Handed(hand(95 * MIN)), &t[0], 95 * MIN, None);
        assert!(s.waits.is_empty());
        assert!(
            due(&t, &mut seen, 200 * MIN, None).is_empty(),
            "reason: on_top_of_another"
        );
        // its turn took longer than a period: the next is one period after its end, not on its heels
        let s = seen.get_mut("a").unwrap();
        settled(s, &t[0], DONE, 200 * MIN, None);
        assert!(
            due(&t, &mut seen, 219 * MIN, None).is_empty(),
            "reason: one_round_on_the_heels_of_another"
        );
        assert_eq!(due(&t, &mut seen, 220 * MIN, None).len(), 1);
        assert_eq!(seen["a"].missed, 0, "reason: a_long_turn_is_a_miss");
    }

    /// What went by while a round waited is said when it goes, and when it was meant.
    #[test]
    fn a_round_that_waited_for_days_says_so_when_it_goes() {
        let t = [daily("09:00", "")];
        let mut seen = HashMap::new();
        due(&t, &mut seen, 0, at(100, "08:00"));
        assert_eq!(due(&t, &mut seen, 60 * MIN, at(100, "09:00")).len(), 1);
        assert_eq!(seen["a"].missed, 0, "reason: in_time");
        let s = seen.get_mut("a").unwrap();
        after(s, &Outcome::Later(LIMIT), &t[0], 60 * MIN, at(100, "09:00"));
        let noon = at(102, "12:00");
        let now = 60 * MIN + 2 * DAY + 180 * MIN;
        assert_eq!(due(&t, &mut seen, now, noon).len(), 1);
        assert_eq!(seen["a"].missed, 3, "reason: the_wait_is_not_said");
        assert_eq!(seen["a"].due_at, Some(60 * MIN));
        let date = crate::sessions::rfc3339_of_unix(102 * DAY);
        assert_eq!(
            meant_for(&t[0], &seen["a"], noon, &|_| None).unwrap(),
            format!("{} 09:00", &date[5..10])
        );
        // on a period: one that waited ten minutes is late, not missed twice
        let e = [every("b", 30)];
        due(&e, &mut seen, 0, None);
        due(&e, &mut seen, 30 * MIN, None);
        assert_eq!(seen["b"].missed, 0);
        due(&e, &mut seen, 40 * MIN, None);
        assert_eq!(seen["b"].missed, 1);
        let when = meant_for(&e[0], &seen["b"], None, &|x| Some(x.to_string()));
        assert_eq!(when.unwrap(), (30 * MIN).to_string());
    }

    /// One that runs once a day and waits for a closed seat calls its owner after an hour, once; a
    /// wait for the account never does.
    #[test]
    fn a_daily_round_that_waits_for_a_closed_seat_calls_its_owner_after_an_hour() {
        let t = daily("09:00", "");
        let s = |waits: &str| Seen {
            due_at: Some(0),
            waits: waits.into(),
            ..Seen::default()
        };
        let mut c = s("seat_not_running");
        let shut = Outcome::Later("seat_not_running");
        let told: Vec<bool> = [59, 60, 61, 180]
            .iter()
            .map(|m| after(&mut c, &shut, &t, m * MIN, None).is_some())
            .collect();
        assert_eq!(told, [false, true, false, false], "reason: not_called_once");
        assert!(!called(&t, &c, CALL_AFTER - 1) && called(&t, &c, CALL_AFTER));
        assert!(!called(&t, &s(LIMIT), DAY) && !called(&t, &s(PAID), DAY));
        assert!(!called(&every("a", 60), &c, DAY), "reason: a_short_period");
        c.over(1, DONE);
        assert!(!c.told);
    }

    #[test]
    fn three_rounds_in_a_row_that_do_not_go_in_are_told_and_then_every_three() {
        let t = every("a", 10);
        let mut s = Seen::default();
        let skip = Outcome::Skipped("bad_signature");
        let told: Vec<_> = (1..=7)
            .map(|i| after(&mut s, &skip, &t, i * 600, None))
            .collect();
        assert_eq!(told[2], Some((3, "bad_signature")), "reason: not_told");
        assert_eq!(told[5], Some((6, "bad_signature")));
        assert!(told[0].is_none() && told[3].is_none() && told[6].is_none());
        assert_eq!((s.round, s.base), (7, Some(4200)));
        // one that goes in starts the count again
        after(&mut s, &Outcome::Handed(hand(4800)), &t, 4800, None);
        settled(&mut s, &t, DONE, 4860, None);
        assert_eq!(s.stuck, 0, "reason: count_not_started_again");
        assert_eq!(after(&mut s, &skip, &t, 5400, None), None);
        assert_eq!(s.hist.len(), HIST);
    }

    #[test]
    fn typed_is_not_done_until_its_turn_is() {
        let h = hand(0);
        let ok = Look {
            live: true,
            ..Look::default()
        };
        let far = RETRY_GAP;
        assert_eq!(
            step(
                &h,
                &Look {
                    in_turn: true,
                    ..ok
                },
                far,
                0
            ),
            Step::Wait(WORKING)
        );
        assert_eq!(step(&h, &ok, far, 0), Step::Over(DONE));
        // its own error, or no word of how it ended: neither is called done
        for (ended, end) in [(Some(false), FAILED), (None, UNSEEN)] {
            let first = Handed { ended, ..h.clone() };
            assert_eq!(
                step(&first, &ok, far, 0) == Step::Wait(WORKING),
                ended.is_none(),
                "reason: given_up_at_the_first_look"
            );
            let h = Handed {
                idle: true,
                ..first
            };
            assert_eq!(
                step(&h, &ok, far, 0),
                Step::Over(end),
                "reason: called_done"
            );
        }
        // its turn failed on the limit: not done, and once more when the account is free
        let lim = Look {
            limited: true,
            full: true,
            ..ok
        };
        assert_eq!(
            step(&h, &lim, far, 0),
            Step::Wait(LIMIT),
            "reason: said_done_at_the_limit"
        );
        let free = Look { full: false, ..lim };
        assert_eq!(step(&h, &free, far, 0), Step::Again);
        assert_eq!(
            step(&h, &free, far - 1, 0),
            Step::Wait(LIMIT),
            "reason: again_at_once"
        );
        assert_eq!(
            step(&h, &free, far, TRIES - 1),
            Step::Over(GAVE_UP),
            "reason: tried_for_ever"
        );
        // aibd was restarted meanwhile: the mark in the file is enough
        let kept = Handed {
            limited: true,
            here: false,
            ..h.clone()
        };
        assert_eq!(step(&kept, &ok, far, 0), Step::Again);
        assert_eq!(
            step(&kept, &Look { full: true, ..ok }, far, 0),
            Step::Wait(LIMIT)
        );
        // the relay (or a person) went on in the same conversation: not typed a second time
        let on = Look {
            more_typed: true,
            ..ok
        };
        assert_eq!(
            step(&kept, &on, far, 0),
            Step::Over(WENT_ON),
            "reason: typed_twice_after_a_relay"
        );
        // on another account in a new conversation it is gone
        assert_eq!(step(&kept, &Look { anew: true, ..on }, far, 0), Step::Again);
        // not seen to end: said so, never typed again
        let gone = Look::default();
        assert_eq!(step(&h, &gone, far, 0), Step::Over(UNKNOWN));
        let before = Handed { here: false, ..h };
        assert_eq!(
            step(&before, &ok, far, 0),
            Step::Over(UNKNOWN),
            "reason: a_restart_says_done"
        );
    }

    /// The mark read back from the file is of an earlier run, whatever the file says.
    #[test]
    fn approved_anew_it_is_counted_afresh_and_its_past_stays() {
        let (mut old, mut new) = (every("a", 20), every("a", 60));
        (old.id, new.id) = ("tk_1".into(), "tk_2".into());
        let mut seen = HashMap::new();
        due(&[old.clone()], &mut seen, 0, None);
        let s = seen.get_mut("a").unwrap();
        after(s, &Outcome::Handed(hand(20 * MIN)), &old, 20 * MIN, None);
        settled(s, &old, DONE, 21 * MIN, None);
        after(s, &Outcome::Skipped("bad_signature"), &old, 40 * MIN, None);
        after(s, &Outcome::Handed(hand(60 * MIN)), &old, 60 * MIN, None);
        assert!(due(&[new.clone()], &mut seen, 61 * MIN, None).is_empty());
        let s = seen.get_mut("a").unwrap();
        assert_eq!(s.id, "tk_2");
        assert_eq!(
            (s.hist.len(), s.last.as_str(), s.round),
            (2, "bad_signature", 2),
            "reason: the_past_is_gone"
        );
        assert_eq!(s.stuck, 0, "reason: old_trouble_kept");
        assert!(s.handed.is_some(), "reason: a_running_turn_forgotten");
        settled(s, &new, DONE, 62 * MIN, None);
        assert!(due(&[new.clone()], &mut seen, 119 * MIN, None).is_empty());
        assert_eq!(due(&[new], &mut seen, 120 * MIN, None).len(), 1);
    }

    #[test]
    fn one_stopped_by_itself_is_not_due_and_misses_nothing() {
        let mut t = [every("a", 20), every("b", 20)];
        t[0].off = true;
        let mut seen = HashMap::new();
        due(&t, &mut seen, 0, None);
        let out = due(&t, &mut seen, 300 * MIN, None);
        assert_eq!(out.len(), 1, "reason: a_stopped_one_goes");
        assert_eq!(out[0].seat_id, "b");
        t[0].off = false;
        rest(&t[..1], &mut seen, 300 * MIN, None);
        due(&t, &mut seen, 320 * MIN, None);
        assert_eq!(seen["a"].missed, 0, "reason: the_stop_is_a_miss");
        assert_eq!(seen["b"].missed, 16, "reason: another_ones_count_changed");
    }

    #[test]
    fn a_round_made_up_says_when_it_was_meant() {
        let say = |at: i64| Some(format!("{}", at / MIN));
        let mut s = Seen {
            base: Some(0),
            ..Seen::default()
        };
        let t = every("a", 20);
        assert_eq!(meant_for(&t, &s, None, &say), None, "reason: late_in_time");
        s.missed = 3;
        assert_eq!(meant_for(&t, &s, None, &say).as_deref(), Some("60"));
        // day 20445 is 2025-12-23, a Tuesday; the hour comes later that day, so it was Monday's
        let l = at(20445, "08:00");
        let of = |days: &str| meant_for(&daily("09:00", days), &s, l, &say);
        assert_eq!(of("").as_deref(), Some("12-22 09:00"));
        assert_eq!(of("7").as_deref(), Some("12-21 09:00"), "reason: other_day");
    }

    #[test]
    fn a_turn_over_before_the_typing_is_written_down_keeps_its_end() {
        let t = every("a", 20);
        let of = |at, ended| Handed {
            at,
            ended,
            here: true,
            ..Handed::default()
        };
        let mut s = Seen {
            handed: Some(of(5, Some(false))),
            ..Seen::default()
        };
        after(&mut s, &Outcome::Handed(of(5, None)), &t, 5, None);
        let h = s.handed.clone().unwrap();
        assert_eq!(h.ended, Some(false), "reason: the_end_is_lost");
        // another sentence's end is not this one's
        after(&mut s, &Outcome::Handed(of(9, None)), &t, 9, None);
        assert_eq!(
            s.handed.unwrap().ended,
            None,
            "reason: an_older_end_is_taken"
        );
    }

    #[test]
    fn a_handed_sentence_read_back_is_of_an_earlier_run() {
        let mut s = Seen {
            handed: Some(hand(5)),
            ..Seen::default()
        };
        s.handed.as_mut().unwrap().began = "t".into();
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        assert!(load(&p).is_empty());
        save(&p, &HashMap::from([("a".to_owned(), s)])).unwrap();
        let back = load(&p);
        let h = back["a"].handed.clone().unwrap();
        assert_eq!((h.at, h.began.as_str()), (5, "t"));
        assert!(!h.here, "reason: earlier_run_taken_for_this_one");
        std::fs::write(&p, "{\"a\":{\"handed\":{\"at\":1,\"here\":true}}}").unwrap();
        assert!(!load(&p)["a"].handed.clone().unwrap().here);
        std::fs::write(&p, "not json").unwrap();
        assert!(load(&p).is_empty());
    }

    #[test]
    fn a_bots_letter_is_over_when_it_is_answered_or_has_had_its_time() {
        let p = 20 * MIN;
        assert_eq!(
            letter_step(Some("delivered"), false, 0, LETTER_WAIT - 1, p),
            Step::Wait("letter_open")
        );
        assert_eq!(
            letter_step(Some("queued"), false, 0, 60, p),
            Step::Wait(LETTER_QUEUED)
        );
        assert_eq!(
            letter_step(Some("queued"), false, 0, 9 * DAY, p),
            Step::Wait(LETTER_QUEUED),
            "reason: another_put_behind_it"
        );
        assert_eq!(letter_step(Some("done"), false, 0, 60, p), Step::Over(DONE));
        assert_eq!(
            letter_step(Some("queued"), true, 0, 60, p),
            Step::Over("letter_failed"),
            "reason: a_failed_letter_is_done"
        );
        assert_eq!(
            letter_step(Some("read"), false, 0, LETTER_WAIT, p),
            Step::Over("letter_not_answered"),
            "reason: one_lost_letter_ends_the_schedule"
        );
        assert_eq!(
            letter_step(Some("read"), false, 0, LETTER_WAIT, 86_400),
            Step::Wait("letter_open")
        );
        assert_eq!(letter_step(None, false, 0, 1, p), Step::Over(UNKNOWN));
    }

    /// A letter that stood in a paused bot's queue for days and then goes out is its round of now: no
    /// second one follows for the hours in between.
    #[test]
    fn a_letter_that_stood_is_the_round_of_when_it_goes_out() {
        let l = |day, minute| Some(Local { day, minute });
        let t = daily("09:00", "");
        let at = |day: i64, minute: i64| day * DAY + minute * MIN;
        let mut h = Handed {
            at: at(100, 540),
            day: Some(100),
            letter: Some("msg_1".into()),
            ..Handed::default()
        };
        left_queue(&mut h, true, &t, at(100, 541), l(100, 541));
        left_queue(&mut h, true, &t, at(103, 599), l(103, 599));
        assert_eq!((h.at, h.day), (at(100, 540), Some(100)));
        left_queue(&mut h, false, &t, at(103, 600), l(103, 600));
        assert_eq!(
            (h.at, h.day, h.queued),
            (at(103, 600), Some(103), false),
            "reason: the_hours_it_stood_are_owed"
        );
        // answered from here on in its own time; one that went out at once is left as it was
        left_queue(&mut h, false, &t, at(103, 700), l(103, 700));
        assert_eq!(h.at, at(103, 600));
        let mut quick = Handed {
            at: 0,
            queued: true,
            ..Handed::default()
        };
        left_queue(&mut quick, false, &t, 60, l(0, 1));
        assert_eq!((quick.at, quick.day), (0, None));
    }

    #[test]
    fn a_list_let_go_again_makes_up_nothing() {
        let t = [every("a", 20)];
        let mut seen = HashMap::new();
        due(&t, &mut seen, 0, None);
        let now = 50 * 3600;
        rest(&t, &mut seen, now, None);
        assert!(
            due(&t, &mut seen, now + 60, None).is_empty(),
            "reason: pause_made_up"
        );
        // approved anew: counted afresh
        let mut again = t.clone();
        again[0].id = "tk_2".into();
        seen.get_mut("a").unwrap().base = Some(0);
        assert!(due(&again, &mut seen, now, None).is_empty());
        assert_eq!(seen["a"].base, Some(now), "reason: old_rounds_kept");
        // a clock set back does not hold it for ever
        seen.get_mut("a").unwrap().base = Some(now * 2);
        assert!(due(&again, &mut seen, now, None).is_empty());
        assert_eq!(seen["a"].base, Some(now), "reason: held_by_a_clock");
        // taken off the list, it is forgotten
        due(&[], &mut seen, now, None);
        assert!(seen.is_empty(), "reason: a_seat_off_the_list_kept");
    }
}
