//! Seat schedules (r46; DESIGN-seat-schedule-9ad07-1218 r0–r2, Andy 12-18「每週幾 n時n分自動執行
//! 什麼n次」「每一次排程要記錄執行的記錄」): a seat is typed a sentence on chosen weekdays at a
//! local hour and minute, always or n times, and every run is written down.
//!
//! - The list is `<data>/seat_schedules.json` (`{"schedules": [...]}`), written only by the
//!   built-in page a person paired (`seat_schedule_set` / `_clear`; `_list` / `_runs` read).
//!   Several per seat ([`MAX_PER_SEAT`]), each with its own id. It is not the timed-sentence
//!   list (`seat_ticks.json`): an aibd from before this never reads it, so an old version
//!   sends nothing from it and drops nothing of it (DESIGN 防線 還原舊版).
//! - Setting one needs the owner's fingerprint ([`OP_SET`]); its weekdays, hour, minute,
//!   times, what a missed time does, file name and words' SHA-256 are in the signed bytes, so
//!   a change of any of them is not sent until approved again. Clearing needs none. A seat
//!   sets none (no seat act, no MCP tool). Host and site seats take none. The timed sentences'
//!   急停 (`seat_tick_pause`) stops these too.
//! - When ([`crate::seat_when`]): this computer's local time, read fresh each pass; a zone
//!   that cannot be read sends nothing and says `time_zone_unread`. A time the clock skips runs
//!   once at the first instant after; one it goes through twice runs the first time only.
//! - Each run has a key: the schedule's id, the slot's local date and its hour and minute (afb95
//!   S1). The run's row is written before its sentence is sent (r1); a key had once is never
//!   had again (the library refuses it), whatever the clock, the zone or a repeated hour does.
//!   A row that cannot be written: that run is not sent and the next goes on.
//! - n times counts what went in (a row left at `sending` counts, r1); the count is the larger
//!   of the file's `done` (not signed: a smaller number there would run more) and the rows'.
//!   A manual run (`seat_schedule_run_now`, the person pressing) is written down and counts
//!   for nothing.
//! - Missed times (asleep, aibd off; afb95 S2): one row says how many; by default nothing more
//!   is done; a schedule set to `once` runs one time for all of them. Never one per missed time.
//! - The pass sleeps to the next time or 60 s, whichever is sooner ([`crate::timers::SEAT_SCHEDULE`],
//!   r1: after a sleep at most a minute late), and runs only while the list is not empty.
//! - What was typed is not kept in the rows: the schedule id and the first 12 of its SHA-256.
//!
//! What this does not stop: the same as the timed sentences (seat_tick's module doc): the
//! list and the revoked ids are local files an AI on the account can write; the signature is
//! what is trusted, for 30 days.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use aib_store::sched_runs::{self as runs, SchedRun};
use aib_store::NewEvent;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::AppState;
use crate::guard::request_id;
use crate::seat_tick::{self, Check, Outcome};
use crate::seat_when::{self, Days, Missed, Slot, Weekly, Zone};

pub const FILE: &str = "seat_schedules.json";
pub const REVOKED_FILE: &str = "seat_schedules_revoked.json";
pub const SET: &str = "seat_schedule_set";
pub const CLEAR: &str = "seat_schedule_clear";
pub const LIST: &str = "seat_schedule_list";
pub const RUNS: &str = "seat_schedule_runs";
pub const RUN_NOW: &str = "seat_schedule_run_now";
/// The operation the owner approves: one schedule.
pub const OP_SET: &str = "seat.schedule_set";
/// What a missed time does: nothing (the default), or one run for all of them.
pub const SKIP: &str = "skip";
pub const ONCE: &str = "once";
/// At most this many schedules per seat and in all; n at most this.
pub const MAX_PER_SEAT: usize = 8;
pub const MAX_ALL: usize = 64;
pub const MAX_TIMES: u32 = 10_000;
/// A time looked at within this many seconds of it is on time; later it was missed.
pub const GRACE: i64 = 120;
/// A run that waits for its seat's turn to end gives up after this many seconds.
pub const WAIT_TURN: i64 = 30 * 60;
/// The most missed times one look lists (the rest are not counted).
pub const LOOK_CAP: usize = 1000;
/// The longest a pass sleeps.
pub const MAX_SLEEP: i64 = 60;
/// Why nothing is sent: the time zone could not be read.
pub const ZONE_UNREAD: &str = "time_zone_unread";
/// The largest list file read.
const MAX_FILE: u64 = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sched {
    /// the schedule's own id (`sc_…`): its runs' keys start with it
    pub id: String,
    pub seat_id: String,
    /// weekdays, 0 = Monday … 6 = Sunday
    pub days: Vec<u8>,
    pub hour: u8,
    pub minute: u8,
    /// n times; 0 = always
    #[serde(default)]
    pub times: u32,
    /// [`SKIP`] or [`ONCE`]
    #[serde(default)]
    pub missed: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// a name under `<data>/ticks/` whose words are sent instead of `text`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(default)]
    pub text_sha256: String,
    #[serde(default)]
    pub set_at: String,
    /// this approval's id (cleared or replaced ⇒ revoked)
    #[serde(default)]
    pub approval: String,
    #[serde(default)]
    pub approved_at: u64,
    #[serde(default)]
    pub ticket: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub resource: String,
    #[serde(default)]
    pub sig: String,
    /// runs done as the file says (not signed: the larger of this and the rows' count is used)
    #[serde(default)]
    pub done: u32,
}

/// The weekly time of `s`; `None` when its days, hour or minute are not one.
pub fn weekly_of(s: &Sched) -> Option<Weekly> {
    Weekly::new(Days::of(&s.days)?, s.hour, s.minute)
}

/// What a missed time does for `s`.
pub fn missed_of(s: &Sched) -> Missed {
    if s.missed == ONCE {
        Missed::OnceAfter
    } else {
        Missed::Skip
    }
}

/// n, `None` = always.
pub fn times_of(s: &Sched) -> Option<u32> {
    (s.times > 0).then_some(s.times)
}

fn id_ok(id: &str) -> bool {
    id.strip_prefix("sc_").is_some_and(|r| {
        (8..=64).contains(&r.len())
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

/// Why an entry is refused (the act's `code`).
pub fn check(s: &Sched) -> Result<(), &'static str> {
    if !id_ok(&s.id) {
        return Err("schedule_id_invalid");
    }
    if s.seat_id.is_empty() || s.seat_id.len() > 128 {
        return Err("seat_id_invalid");
    }
    let mut seen = [false; 7];
    for d in &s.days {
        match seen.get_mut(usize::from(*d)) {
            Some(x) if !*x => *x = true,
            _ => return Err("days_invalid"),
        }
    }
    if weekly_of(s).is_none() {
        return Err("days_or_time_invalid");
    }
    if s.missed != SKIP && s.missed != ONCE {
        return Err("missed_invalid");
    }
    if s.times > MAX_TIMES {
        return Err("times_out_of_range");
    }
    if !s.file.is_empty() {
        if !s.text.is_empty() {
            return Err("text_or_file");
        }
        return if seat_tick::file_name_ok(&s.file) {
            Ok(())
        } else {
            Err("file_name")
        };
    }
    let n = s.text.trim().chars().count();
    if n == 0 || n > seat_tick::MAX_CHARS {
        return Err("text_length");
    }
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct List {
    #[serde(default)]
    schedules: Vec<Sched>,
}

/// The list in `bytes`: anything malformed is empty; an entry that fails [`check`], an id
/// named twice (the first kept), one past [`MAX_PER_SEAT`] for its seat or [`MAX_ALL`] is left
/// out.
pub fn parse(bytes: &[u8]) -> Vec<Sched> {
    let list: List = serde_json::from_slice(bytes).unwrap_or_default();
    let mut out: Vec<Sched> = Vec::new();
    for s in list.schedules {
        if out.len() >= MAX_ALL {
            break;
        }
        if check(&s).is_err()
            || out.iter().any(|o| o.id == s.id)
            || out.iter().filter(|o| o.seat_id == s.seat_id).count() >= MAX_PER_SEAT
        {
            continue;
        }
        out.push(s);
    }
    out
}

/// `list` with `s` in place of the entry with its id (or added).
pub fn with(mut list: Vec<Sched>, s: Sched) -> Result<Vec<Sched>, &'static str> {
    check(&s)?;
    if let Some(o) = list.iter_mut().find(|o| o.id == s.id) {
        if o.seat_id != s.seat_id {
            return Err("schedule_of_another_seat");
        }
        *o = s;
        return Ok(list);
    }
    if list.iter().filter(|o| o.seat_id == s.seat_id).count() >= MAX_PER_SEAT {
        return Err("too_many_for_this_seat");
    }
    if list.len() >= MAX_ALL {
        return Err("too_many_schedules");
    }
    list.push(s);
    Ok(list)
}

/// What the key signs for a schedule, field by field in this order.
#[derive(Serialize)]
struct SetParams<'a> {
    id: &'a str,
    seat_id: &'a str,
    days: &'a [u8],
    hour: u8,
    minute: u8,
    times: u32,
    missed: &'a str,
    file: &'a str,
    text_sha256: &'a str,
    at: u64,
    until: u64,
    approval: &'a str,
}

/// When the approval ends.
pub fn until_of(s: &Sched) -> u64 {
    s.approved_at.saturating_add(seat_tick::VALID_SECS)
}

/// The parameters of a schedule's approval, built from the schedule itself.
pub fn set_params(s: &Sched) -> Vec<u8> {
    serde_json::to_vec(&SetParams {
        id: &s.id,
        seat_id: &s.seat_id,
        days: &s.days,
        hour: s.hour,
        minute: s.minute,
        times: s.times,
        missed: &s.missed,
        file: &s.file,
        text_sha256: &s.text_sha256,
        at: s.approved_at,
        until: until_of(s),
        approval: &s.approval,
    })
    .unwrap_or_default()
}

fn ask_of(s: &Sched, resource: String, by: String) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_SET,
        resource,
        params: set_params(s),
        by,
    }
}

/// The bytes the key signed for this schedule, built again from it.
pub fn entry_binding(s: &Sched) -> Vec<u8> {
    crate::owner_ok::binding(&s.ticket, &ask_of(s, s.resource.clone(), s.by.clone()))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Whether the schedule's signature is the owner's key's of this very schedule.
pub fn signed(s: &Sched, c: &Check) -> bool {
    unhex(&s.sig).is_some_and(|sig| !sig.is_empty() && (c.verify)(&entry_binding(s), &sig))
}

/// Why `s` is not sent whatever its seat does: its file cannot be read, it has no signature,
/// its words are not the approved ones, the signature does not check out, its approval was
/// cleared or replaced, or its 30 days ended.
pub fn held(s: &Sched, body: &Result<String, &'static str>, c: &Check) -> Option<&'static str> {
    let body = match body {
        Ok(b) => b,
        Err(why) => return Some(*why),
    };
    if s.sig.is_empty() {
        return Some(seat_tick::UNSIGNED);
    }
    if seat_tick::text_sha256(body) != s.text_sha256 {
        return Some(seat_tick::CHANGED);
    }
    if !signed(s, c) {
        return Some(seat_tick::BAD_SIG);
    }
    if c.revoked.iter().any(|r| r == &s.approval) {
        return Some(seat_tick::REVOKED);
    }
    if c.now >= until_of(s) {
        return Some(seat_tick::EXPIRED);
    }
    None
}

/// What `s` would send now: its text, or its file's words.
pub fn body_of(s: &Sched, dir: Option<&std::path::Path>) -> Result<String, &'static str> {
    if s.file.is_empty() {
        return Ok(s.text.clone());
    }
    seat_tick::read_file(dir.ok_or("file_missing")?, &s.file)
}

fn sha12(s: &Sched) -> String {
    s.text_sha256.chars().take(12).collect()
}

/// The run rows' library could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookErr;

/// The run rows' library as a look uses it (the daemon's is the messages library; a test
/// gives one that fails where it wants).
pub trait Book {
    /// write a row first: its id, or `None` when its key was had already
    fn begin(&self, r: SchedRun) -> Result<Option<i64>, BookErr>;
    fn end(
        &self,
        row: i64,
        state: &str,
        why: &str,
        at: Option<i64>,
        session: &str,
    ) -> Result<(), BookErr>;
    fn last_due(&self, id: &str) -> Result<Option<i64>, BookErr>;
    fn counted(&self, id: &str) -> Result<u32, BookErr>;
    fn open(&self, id: &str) -> Result<Vec<SchedRun>, BookErr>;
}

impl Book for aib_store::MessageDb {
    fn begin(&self, r: SchedRun) -> Result<Option<i64>, BookErr> {
        self.sched_run_begin(r).map_err(|_| BookErr)
    }
    fn end(
        &self,
        row: i64,
        state: &str,
        why: &str,
        at: Option<i64>,
        session: &str,
    ) -> Result<(), BookErr> {
        self.sched_run_end(row, state, why, at, session)
            .map_err(|_| BookErr)
    }
    fn last_due(&self, id: &str) -> Result<Option<i64>, BookErr> {
        self.sched_last_due(id).map_err(|_| BookErr)
    }
    fn counted(&self, id: &str) -> Result<u32, BookErr> {
        self.sched_counted(id).map_err(|_| BookErr)
    }
    fn open(&self, id: &str) -> Result<Vec<SchedRun>, BookErr> {
        self.sched_open(id).map_err(|_| BookErr)
    }
}

/// Typing a schedule's words to its seat, as a look uses it.
pub trait Typist {
    /// type `s`'s words once: what happened and the session it went to (empty: none)
    fn send(&self, s: &Sched) -> (Outcome, String);
    /// whether the seat is in a turn now
    fn in_turn(&self, seat_id: &str) -> bool;
}

/// A row's state and why, from what one try did.
pub fn state_of(o: &Outcome) -> (&'static str, &'static str) {
    match o {
        Outcome::Sent | Outcome::Planned => (runs::SENT, ""),
        Outcome::Later => (runs::WAITING, ""),
        Outcome::Skipped(why) => (runs::NOT_SENT, why),
    }
}

/// What one look at a schedule did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Looked {
    /// the keys of the runs begun
    pub ran: Vec<String>,
    /// times that passed with no run, and whether one run was had for them
    pub missed: u32,
    pub caught_up: bool,
    /// the next time after now
    pub next: Option<i64>,
    /// why no run was begun when one was due, or nothing could be looked at
    pub why: Option<&'static str>,
}

/// The rows of `s` still going on: a waiting one is tried again until [`WAIT_TURN`], then not
/// sent; a sent one is done once its seat's turn is over.
fn go_on(s: &Sched, now: i64, book: &dyn Book, ty: &dyn Typist) {
    let Ok(open) = book.open(&s.id) else {
        return;
    };
    for r in open {
        let end = |state: &str, why: &str, at: Option<i64>, session: &str| {
            if book.end(r.row_id, state, why, at, session).is_err() {
                tracing::warn!(target: "aibd::schedule", row = r.row_id, "run row not finished");
            }
        };
        if r.state == runs::WAITING {
            if now.saturating_sub(r.due_at) > WAIT_TURN {
                end(runs::NOT_SENT, "seat_busy", Some(now), "");
                continue;
            }
            let (o, session) = ty.send(s);
            if o != Outcome::Later {
                let (state, why) = state_of(&o);
                end(
                    state,
                    why,
                    (state == runs::NOT_SENT).then_some(now),
                    &session,
                );
            }
        } else if r.state == runs::SENT && !ty.in_turn(&s.seat_id) {
            end(runs::DONE, "", Some(now), "");
        }
    }
}

/// One run of `s` at `slot`: counted against n, its row written first, then typed.
#[allow(clippy::too_many_arguments)] // each is one fact of this run
fn run(
    s: &Sched,
    w: Weekly,
    slot: Slot,
    catch_up: bool,
    now: i64,
    book: &dyn Book,
    ty: &dyn Typist,
    out: &mut Looked,
) {
    let Ok(counted) = book.counted(&s.id) else {
        out.why = Some("runs_unread");
        return;
    };
    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted)) {
        out.why = Some("times_done");
        return;
    }
    let key = seat_when::run_key(&s.id, w, slot);
    let row = SchedRun {
        sched_id: s.id.clone(),
        seat_id: s.seat_id.clone(),
        run_key: key.clone(),
        due_at: slot.at,
        local_day: seat_when::date_of(slot.day),
        slot: seat_when::hhmm(w),
        state: runs::SENDING.into(),
        catch_up,
        text_sha12: sha12(s),
        began_at: now,
        ..SchedRun::default()
    };
    let row_id = match book.begin(row) {
        Ok(Some(r)) => r,
        Ok(None) => {
            out.why = Some("run_had");
            return;
        }
        Err(BookErr) => {
            // r1: no row, no send; the next time goes on
            out.why = Some("run_not_written");
            return;
        }
    };
    out.ran.push(key);
    let (o, session) = ty.send(s);
    let (state, why) = state_of(&o);
    let at = (state == runs::NOT_SENT).then_some(now);
    if book.end(row_id, state, why, at, &session).is_err() {
        tracing::warn!(target: "aibd::schedule", row = row_id, "run row not finished");
    }
}

/// One look at `s` at `now`: rows going on are moved on; the times that came since the last
/// look are run (the newest, when on time), written down as missed, or run once for all
/// (afb95 S2). `seen` keeps the last time looked at per schedule in memory, so a library that
/// cannot be written does not hold the next time back.
pub fn look(
    s: &Sched,
    now: i64,
    zone: Option<&dyn Zone>,
    seen: &mut HashMap<String, i64>,
    book: &dyn Book,
    ty: &dyn Typist,
) -> Looked {
    let mut out = Looked::default();
    let Some(w) = weekly_of(s) else {
        out.why = Some("schedule_invalid");
        return out;
    };
    go_on(s, now, book, ty);
    let Some(zone) = zone else {
        out.why = Some(ZONE_UNREAD);
        return out;
    };
    let from = [
        i64::try_from(s.approved_at).unwrap_or(i64::MAX),
        book.last_due(&s.id).ok().flatten().unwrap_or(i64::MIN),
        seen.get(&s.id).copied().unwrap_or(i64::MIN),
    ]
    .into_iter()
    .max()
    .unwrap_or(i64::MAX);
    out.next = seat_when::next_after(w, now.max(from), zone);
    let Some(slots) = seat_when::slots_between(w, from, now, LOOK_CAP, zone) else {
        out.why = Some(ZONE_UNREAD);
        return out;
    };
    let Some(last) = slots.last().copied() else {
        return out;
    };
    seen.insert(s.id.clone(), last.at);
    let on_time = now.saturating_sub(last.at) <= GRACE;
    let n = u32::try_from(slots.len()).unwrap_or(u32::MAX);
    let missed = if on_time { n - 1 } else { n };
    let catch_up = !on_time && missed_of(s) == Missed::OnceAfter;
    if missed > 0 {
        let m = if on_time {
            slots[slots.len() - 2]
        } else {
            last
        };
        let row = SchedRun {
            sched_id: s.id.clone(),
            seat_id: s.seat_id.clone(),
            run_key: format!(
                "{}|missed|{}|{}",
                s.id,
                seat_when::date_of(m.day),
                seat_when::hhmm(w)
            ),
            due_at: m.at,
            local_day: seat_when::date_of(m.day),
            slot: seat_when::hhmm(w),
            state: runs::MISSED.into(),
            missed,
            catch_up,
            text_sha12: sha12(s),
            began_at: now,
            ended_at: Some(now),
            ..SchedRun::default()
        };
        if book.begin(row).is_err() {
            tracing::warn!(target: "aibd::schedule", missed, "missed row not written");
        }
        out.missed = missed;
        out.caught_up = catch_up;
    }
    if on_time || catch_up {
        run(s, w, last, catch_up, now, book, ty, &mut out);
    }
    out
}

/// The typist of a running aibd: the seat's mode, the signature, between turns only.
struct Live<'a> {
    st: &'a AppState,
    c: &'a Check<'a>,
    dir: Option<std::path::PathBuf>,
}

impl Typist for Live<'_> {
    fn send(&self, s: &Sched) -> (Outcome, String) {
        let none = String::new;
        let meta = match self.st.store.seat_meta(&s.seat_id) {
            Ok(Some(m)) => m,
            Ok(None) => return (Outcome::Skipped("seat_not_found"), none()),
            Err(_) => return (Outcome::Later, none()),
        };
        let user_page = crate::static_files::web_source() == "user";
        if let Err(code) = seat_tick::takes(
            meta.mode.as_deref(),
            user_page,
            crate::seat_input::dgrs_input_on(),
        ) {
            return (Outcome::Skipped(code), none());
        }
        let body = body_of(s, self.dir.as_deref());
        if let Some(why) = held(s, &body, self.c) {
            return (Outcome::Skipped(why), none());
        }
        let Ok(body) = body else {
            return (Outcome::Skipped("file_missing"), none());
        };
        let typed = if s.file.is_empty() {
            body
        } else {
            format!(
                "{}\n{body}",
                seat_tick::header(&s.file, &crate::sessions::now_rfc3339())
            )
        };
        let Ok(line) = crate::seat_input::user_line(&typed) else {
            return (Outcome::Skipped("text_refused"), none());
        };
        match self
            .st
            .sessions
            .write_input_between_turns(&s.seat_id, &line)
        {
            Ok(_) => (
                Outcome::Sent,
                self.st
                    .sessions
                    .live_session(&s.seat_id)
                    .unwrap_or_default(),
            ),
            Err(e) => (seat_tick::outcome_of(e), none()),
        }
    }

    fn in_turn(&self, seat_id: &str) -> bool {
        self.st.sessions.in_turn(seat_id)
    }
}

fn path() -> Option<std::path::PathBuf> {
    crate::workspace::data_file(FILE)
}

/// One writer of the list at a time (the acts and the pass's `done`).
fn file_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

/// The list on disk now (no file, or none to read: empty).
pub fn load_all() -> Vec<Sched> {
    let Some(p) = path() else {
        return Vec::new();
    };
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() && m.len() <= MAX_FILE => {
            std::fs::read(&p).map(|b| parse(&b)).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// The schedules that may run now: none while the timed sentences' 急停 is on.
pub fn load() -> Vec<Sched> {
    if seat_tick::load_all().1 {
        return Vec::new();
    }
    load_all()
}

fn save(list: &[Sched]) -> Result<(), String> {
    let p = path().ok_or("no data folder")?;
    let tmp = p.with_extension("json.tmp");
    let body =
        serde_json::to_vec_pretty(&json!({ "schedules": list })).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The file's `done` of `id` raised to `n` (never lowered).
fn bump_done(id: &str, n: u32) {
    let _l = file_lock();
    let mut list = load_all();
    let Some(s) = list.iter_mut().find(|s| s.id == id) else {
        return;
    };
    if s.done >= n {
        return;
    }
    s.done = n;
    if let Err(e) = save(&list) {
        tracing::warn!(target: "aibd::schedule", error = %e, "done count not written");
    }
}

/// The revoked approval ids on disk now.
pub fn load_revoked() -> Vec<String> {
    let Some(p) = crate::workspace::data_file(REVOKED_FILE) else {
        return Vec::new();
    };
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() && m.len() <= MAX_FILE => std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn revoke(ids: &[String]) -> Result<(), String> {
    let ids: Vec<String> = ids.iter().filter(|i| !i.is_empty()).cloned().collect();
    if ids.is_empty() {
        return Ok(());
    }
    let p = crate::workspace::data_file(REVOKED_FILE).ok_or("no data folder")?;
    let all = seat_tick::revoked_with(load_revoked(), &ids);
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn owner_verify(msg: &[u8], sig: &[u8]) -> bool {
    crate::owner_ok::verify(msg, sig)
}

fn now_secs() -> i64 {
    i64::try_from(crate::pair_carry::now_unix()).unwrap_or(i64::MAX)
}

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Start the pass when the list is not empty and it is not running (at start-up and after
/// each set). It stops by itself once the list is empty: no schedule, no thread.
pub fn ensure_started(st: AppState) {
    if load().is_empty() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-seat-schedule".into())
        .spawn(move || {
            let mut seen: HashMap<String, i64> = HashMap::new();
            loop {
                pass(&st, &mut seen);
                RUNNING.store(false, Ordering::SeqCst);
                if load().is_empty() || RUNNING.swap(true, Ordering::SeqCst) {
                    break;
                }
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("seat schedule: could not start the thread");
    }
}

fn pass(st: &AppState, seen: &mut HashMap<String, i64>) {
    let mut unread_told: Option<i64> = None;
    loop {
        let list = load();
        if list.is_empty() {
            return;
        }
        let now = now_secs();
        let zone = seat_when::Local::now();
        let revoked = load_revoked();
        let c = Check {
            now: u64::try_from(now).unwrap_or(0),
            verify: &owner_verify,
            revoked: &revoked,
        };
        let live = Live {
            st,
            c: &c,
            dir: seat_tick::ticks_dir(),
        };
        seen.retain(|id, _| list.iter().any(|s| &s.id == id));
        let mut next: Option<i64> = None;
        for s in &list {
            let l = look(
                s,
                now,
                zone.as_ref().map(|z| z as &dyn Zone),
                seen,
                &*st.messages,
                &live,
            );
            if !l.ran.is_empty() {
                if let Ok(n) = st.messages.sched_counted(&s.id) {
                    bump_done(&s.id, n);
                }
            }
            next = match (next, l.next) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        if zone.is_none() && unread_told.is_none_or(|t| now.saturating_sub(t) >= 3600) {
            unread_told = Some(now);
            tracing::warn!(target: "aibd::schedule", "time zone not read: no schedule is sent");
        }
        let wait = next.map_or(MAX_SLEEP, |n| n.saturating_sub(now).clamp(1, MAX_SLEEP));
        let op = crate::timers::SEAT_SCHEDULE.begin(Some(
            std::time::Instant::now()
                + std::time::Duration::from_secs(u64::try_from(wait).unwrap_or(1)),
        ));
        op.tick();
    }
}

/// A run row as the page reads it (no words, no page id).
pub fn run_view(r: &SchedRun) -> Value {
    json!({"row": r.row_id, "due_at": r.due_at, "day": r.local_day, "slot": r.slot,
        "state": r.state, "why": r.why, "manual": r.manual, "missed": r.missed,
        "catch_up": r.catch_up, "text_sha12": r.text_sha12, "session_id": r.session_id,
        "began_at": r.began_at, "ended_at": r.ended_at,
        "took": r.ended_at.map(|e| e.saturating_sub(r.began_at))})
}

/// The list as the page reads it: each schedule with its runs counted, why it would not go
/// now, its next time and its last row. No signature, ticket or page id leaves aibd.
fn listed(st: &AppState, list: &[Sched], seat: Option<&str>) -> Vec<Value> {
    let revoked = load_revoked();
    let now = now_secs();
    let c = Check {
        now: u64::try_from(now).unwrap_or(0),
        verify: &owner_verify,
        revoked: &revoked,
    };
    let zone = seat_when::Local::now();
    let dir = seat_tick::ticks_dir();
    list.iter()
        .filter(|s| seat.is_none_or(|x| x == s.seat_id))
        .map(|s| {
            let body = body_of(s, dir.as_deref());
            let counted = st.messages.sched_counted(&s.id).ok();
            let last = st
                .messages
                .sched_runs_page(&s.id, None)
                .ok()
                .and_then(|r| r.into_iter().next());
            let next = zone
                .as_ref()
                .zip(weekly_of(s))
                .and_then(|(z, w)| seat_when::next_after(w, now, z));
            json!({"id": s.id, "seat_id": s.seat_id, "days": s.days, "hour": s.hour,
                "minute": s.minute, "times": s.times, "missed": s.missed, "text": s.text,
                "file": s.file, "set_at": s.set_at,
                "done": counted.map(|n| seat_when::done_count(s.done, n)),
                "signed": signed(s, &c), "not_sent": held(s, &body, &c),
                "until": (s.approved_at > 0).then(|| until_of(s)),
                "next_at": next,
                "zone": if zone.is_some() { Value::Null } else { json!(ZONE_UNREAD) },
                "last": last.as_ref().map(run_view)})
        })
        .collect()
}

/// The approval id and time of a schedule being asked, by its ticket (memory only).
type AskedIds = (String, String, u64);
static ASKING: std::sync::OnceLock<std::sync::Mutex<HashMap<String, AskedIds>>> =
    std::sync::OnceLock::new();

fn asking() -> std::sync::MutexGuard<'static, HashMap<String, AskedIds>> {
    ASKING
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

fn record(st: &AppState, kind: &str, payload: Value) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let event = NewEvent {
        event_id: id.clone(),
        aggregate_type: "seat_schedule".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload,
    };
    if let Err(e) = st.store.append(vec![event]) {
        tracing::warn!(kind, error = %e, "seat schedule event not written");
    }
}

/// The weekdays as the window shows them: 一 … 日.
fn days_shown(days: &[u8]) -> String {
    const NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
    let mut d: Vec<u8> = days.to_vec();
    d.sort_unstable();
    d.iter()
        .filter_map(|x| NAMES.get(usize::from(*x)).copied())
        .collect()
}

/// The refusal for words the owner's window could not show whole.
pub const TOO_LONG: &str = "too_long";

/// The owner's window shows these words whole: [`crate::owner_ok::object_shown`] cuts past
/// [`crate::owner_ok::RESOURCE_MAX`] to a head … tail, so the words fit when what it shows is no
/// longer than that (afb95 r46 M1: words that do not fit are refused, never cut).
pub fn window_fits(resource: &str) -> bool {
    crate::owner_ok::object_shown(resource).chars().count() <= crate::owner_ok::RESOURCE_MAX
}

/// What the owner is asked for one schedule: [`set_params`] are the parameters; the window is
/// aibd's words (no word of the sentence itself). Words the window could not show whole (a long
/// file name with many days) are [`TOO_LONG`] before any window opens (afb95 r46 M1).
pub fn set_ask(s: &Sched, by: String) -> Result<crate::owner_ok::Ask, &'static str> {
    let times = match times_of(s) {
        Some(n) => format!("{n} 次"),
        None => "一直".to_owned(),
    };
    let missed = if missed_of(s) == Missed::OnceAfter {
        "錯過補一次"
    } else {
        "錯過跳過"
    };
    let what = if s.file.is_empty() {
        format!("{} 字", s.text.trim().chars().count())
    } else {
        format!("檔 {}", s.file)
    };
    let resource = format!(
        "{} 每週{} {:02}:{:02} · {times} · {missed} · {what} · 內容 {}",
        crate::seats::seat_code(&s.seat_id),
        days_shown(&s.days),
        s.hour,
        s.minute,
        sha12(s),
    );
    if !window_fits(&resource) {
        return Err(TOO_LONG);
    }
    Ok(ask_of(s, resource, by))
}

fn days_from(v: Option<&Value>) -> Vec<u8> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|d| {
                    d.as_u64()
                        .and_then(|n| u8::try_from(n).ok())
                        .unwrap_or(u8::MAX)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn u8_from(v: Option<&Value>) -> u8 {
    v.and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .unwrap_or(u8::MAX)
}

/// `seat_schedule_set {seat_id, id?, days, hour, minute, times, missed, text | file, ticket?}`,
/// `_clear {id}`, `_list {seat_id?}`, `_runs {id, before?}`, `_run_now {id}`: the built-in page a
/// person paired only. Setting is the owner's: without a ticket `202 {ticket, id}`, with it
/// written only when the ticket approves this very schedule.
pub async fn act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    if page.carried || crate::seat_input::held_as_user_page(&page).await {
        return refuse(
            StatusCode::FORBIDDEN,
            "seat_schedule_built_in_page_only",
            "a seat's schedule is set from the built-in page a person paired in this run",
        );
    }
    let kind = body
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let id = body
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    match kind.as_str() {
        LIST => {
            let seat = body
                .get("seat_id")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let st2 = st.clone();
            let v = tokio::task::spawn_blocking(move || listed(&st2, &load_all(), seat.as_deref()))
                .await
                .unwrap_or_default();
            Json(json!({ "schedules": v })).into_response()
        }
        RUNS => {
            let before = body.get("before").and_then(Value::as_i64);
            let m = st.messages.clone();
            let rows = tokio::task::spawn_blocking(move || m.sched_runs_page(&id, before))
                .await
                .ok()
                .and_then(Result::ok);
            match rows {
                Some(r) => Json(json!({ "runs": r.iter().map(run_view).collect::<Vec<_>>(),
                    "page": runs::RUNS_PAGE }))
                .into_response(),
                None => refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "runs not read",
                ),
            }
        }
        CLEAR => {
            if let Some(r) = take_out(&id) {
                return r;
            }
            record(&st, "seat.schedule_cleared", json!({ "id": id }));
            Json(json!({ "cleared": id })).into_response()
        }
        RUN_NOW => run_now(st, &id).await,
        SET => set(st, page, body, id).await,
        _ => refuse(StatusCode::BAD_REQUEST, "unknown_act_type", "no such act"),
    }
}

/// The person pressed 「現在做一次」: one manual run, written down, counting for nothing.
async fn run_now(st: AppState, id: &str) -> Response {
    let Some(s) = load_all().into_iter().find(|s| s.id == id) else {
        return refuse(StatusCode::NOT_FOUND, "no_schedule", "no such schedule");
    };
    let done = tokio::task::spawn_blocking(move || {
        let now = now_secs();
        let revoked = load_revoked();
        let c = Check {
            now: u64::try_from(now).unwrap_or(0),
            verify: &owner_verify,
            revoked: &revoked,
        };
        let live = Live {
            st: &st,
            c: &c,
            dir: seat_tick::ticks_dir(),
        };
        let nonce = crate::sessions::new_id("m").unwrap_or_default();
        let row = SchedRun {
            sched_id: s.id.clone(),
            seat_id: s.seat_id.clone(),
            run_key: format!("{}|manual|{now}|{nonce}", s.id),
            due_at: now,
            local_day: String::new(),
            slot: String::new(),
            state: runs::SENDING.into(),
            manual: true,
            text_sha12: sha12(&s),
            began_at: now,
            ..SchedRun::default()
        };
        let Ok(Some(row_id)) = Book::begin(&*st.messages, row) else {
            return Err("run_not_written");
        };
        let (o, session) = live.send(&s);
        // the person is there: a busy seat is said at once, not waited for
        let (state, why) = match o {
            Outcome::Later => (runs::NOT_SENT, "seat_busy"),
            o => state_of(&o),
        };
        let at = (state == runs::NOT_SENT).then_some(now);
        let _ = Book::end(&*st.messages, row_id, state, why, at, &session);
        Ok((state, why))
    })
    .await
    .unwrap_or(Err("internal"));
    match done {
        Ok((state, why)) => Json(json!({ "state": state, "why": why })).into_response(),
        Err(code) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            code,
            "the run was not written",
        ),
    }
}

async fn set(st: AppState, page: crate::pairing::PageAccess, body: Value, id: String) -> Response {
    let by = format!("page:{}", hex(&page.digest[..8]));
    let ticket = body.get("ticket").and_then(Value::as_str);
    let seat_id = body
        .get("seat_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let text = body.get("text").and_then(Value::as_str).unwrap_or_default();
    let file = body.get("file").and_then(Value::as_str).unwrap_or_default();
    if !text.is_empty() && !file.is_empty() {
        return refuse(
            StatusCode::BAD_REQUEST,
            "text_or_file",
            "a schedule's words are its text or a file's name, not both",
        );
    }
    let words = if file.is_empty() {
        text.to_owned()
    } else {
        let Some(dir) = seat_tick::ticks_dir() else {
            return refuse(StatusCode::BAD_REQUEST, "file_missing", "no such file");
        };
        match seat_tick::read_file(&dir, file) {
            Ok(b) => b,
            Err(code) => return refuse(
                StatusCode::BAD_REQUEST,
                code,
                "the file is a name under aibd's ticks folder: a plain UTF-8 file of at most 8 KB",
            ),
        }
    };
    let mut s = Sched {
        id,
        seat_id: seat_id.clone(),
        days: days_from(body.get("days")),
        hour: u8_from(body.get("hour")),
        minute: u8_from(body.get("minute")),
        times: body
            .get("times")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(u32::MAX),
        missed: body
            .get("missed")
            .and_then(Value::as_str)
            .unwrap_or(SKIP)
            .to_owned(),
        text: text.to_owned(),
        file: file.to_owned(),
        text_sha256: seat_tick::text_sha256(&words),
        set_at: crate::sessions::now_rfc3339(),
        ..Sched::default()
    };
    let store = st.store.clone();
    let sid = seat_id.clone();
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&sid))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
    let Some(meta) = meta else {
        return refuse(StatusCode::NOT_FOUND, "seat_not_found", "no such seat");
    };
    if !seat_tick::mode_takes_tick(meta.mode.as_deref()) {
        return refuse(
            StatusCode::FORBIDDEN,
            seat_tick::HOST_NO_TICK,
            "管理主機的席不接排程 (a host seat takes no schedule)",
        );
    }
    // the ids and time: new for a first ask (a new schedule gets its id here), the asked ones
    // for a ticket
    let asked = ticket.and_then(|k| asking().remove(k));
    let fresh = asked.is_none();
    let list = load_all();
    (s.id, s.approval, s.approved_at) = match asked {
        Some(a) => a,
        None => {
            let sched = if s.id.is_empty() {
                crate::sessions::new_id("sc_").unwrap_or_default()
            } else {
                s.id.clone()
            };
            (
                sched,
                crate::sessions::new_id("ap_").unwrap_or_default(),
                crate::pair_carry::now_unix(),
            )
        }
    };
    if s.approval.is_empty() {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "no id for this approval",
        );
    }
    // the file's `done` goes on for a schedule set again
    if let Some(o) = list.iter().find(|o| o.id == s.id) {
        s.done = o.done;
    }
    if let Err(code) = with(list.clone(), s.clone()) {
        return refuse(StatusCode::BAD_REQUEST, code, "schedule not set");
    }
    let ask = match set_ask(&s, by) {
        Ok(a) => a,
        Err(code) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                code,
                "the owner's window cannot show it whole: a shorter file name or fewer days",
            )
        }
    };
    let Some(ticket) = ticket else {
        return match crate::owner_ok::ask(&ask) {
            crate::owner_ok::Asked::Ticket(k) => {
                let mut a = asking();
                if a.len() >= MAX_ALL * 2 {
                    a.clear();
                }
                a.insert(k.clone(), (s.id.clone(), s.approval.clone(), s.approved_at));
                drop(a);
                (
                    StatusCode::ACCEPTED,
                    Json(json!({"done": false, "ticket": k, "id": s.id,
                        "reason": "owner_check_pending"})),
                )
                    .into_response()
            }
            crate::owner_ok::Asked::Unavailable(why) => (
                StatusCode::FORBIDDEN,
                Json(json!({"code": "forbidden", "reason": why,
                    "message": "this needs the owner's fingerprint, and it cannot be asked on this machine yet",
                    "request_id": request_id()})),
            )
                .into_response(),
        };
    };
    let sig = if fresh {
        None
    } else {
        crate::owner_ok::approved_signed_for(ticket, &ask)
    };
    let Some(sig) = sig else {
        return crate::repos::not_approved();
    };
    s.ticket = ticket.to_owned();
    s.by = ask.by.clone();
    s.resource = ask.resource.clone();
    s.sig = hex(&sig);
    if let Some(r) = put(&s) {
        return r;
    }
    record(
        &st,
        "seat.schedule_set",
        json!({"id": s.id, "seat_id": s.seat_id, "days": s.days, "hour": s.hour,
            "minute": s.minute, "times": s.times, "missed": s.missed, "file": s.file,
            "text_sha12": sha12(&s), "until": until_of(&s)}),
    );
    ensure_started(st.clone());
    let st2 = st.clone();
    let seat = s.seat_id.clone();
    let v = tokio::task::spawn_blocking(move || listed(&st2, &load_all(), Some(&seat)))
        .await
        .unwrap_or_default();
    Json(json!({ "id": s.id, "schedules": v })).into_response()
}

/// Write `s` into the list (one writer at a time): the replaced approval's id first, then the
/// list. `Some(refusal)` when it was not written.
fn put(s: &Sched) -> Option<Response> {
    let _l = file_lock();
    let list = load_all();
    let replaced: Vec<String> = list
        .iter()
        .filter(|o| o.id == s.id)
        .map(|o| o.approval.clone())
        .collect();
    let next = match with(list, s.clone()) {
        Ok(n) => n,
        Err(code) => return Some(refuse(StatusCode::BAD_REQUEST, code, "schedule not set")),
    };
    written(revoke(&replaced).and_then(|()| save(&next)))
}

/// Clear the schedule `id` (one writer at a time): its approval's id first, then the list.
/// `Some(refusal)` when it was not cleared.
fn take_out(id: &str) -> Option<Response> {
    let _l = file_lock();
    let list = load_all();
    let gone: Vec<String> = list
        .iter()
        .filter(|s| s.id == id)
        .map(|s| s.approval.clone())
        .collect();
    if gone.is_empty() {
        return Some(refuse(
            StatusCode::NOT_FOUND,
            "no_schedule",
            "no such schedule",
        ));
    }
    let next: Vec<Sched> = list.into_iter().filter(|s| s.id != id).collect();
    written(revoke(&gone).and_then(|()| save(&next)))
}

fn written(r: Result<(), String>) -> Option<Response> {
    let e = r.err()?;
    tracing::warn!(error = %e, "seat schedules not written");
    Some(refuse(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "list not written",
    ))
}

/// Whether `kind` is one of this module's acts.
pub fn is_act(kind: Option<&str>) -> bool {
    matches!(kind, Some(SET | CLEAR | LIST | RUNS | RUN_NOW))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const H: i64 = 3600;
    const DAY: i64 = 86_400;
    /// 2026-12-14 00:00 UTC, a Monday.
    const MON: i64 = 1_797_206_400;

    struct Fixed(i64);
    impl Zone for Fixed {
        fn offset(&self, _: i64) -> Option<i64> {
            Some(self.0)
        }
    }

    /// A library in memory: rows by key; `fail_begin` makes every first write fail.
    #[derive(Default)]
    struct Mem {
        rows: RefCell<Vec<SchedRun>>,
        fail_begin: RefCell<bool>,
    }

    impl Book for Mem {
        fn begin(&self, mut r: SchedRun) -> Result<Option<i64>, BookErr> {
            if *self.fail_begin.borrow() {
                return Err(BookErr);
            }
            let mut rows = self.rows.borrow_mut();
            if rows.iter().any(|x| x.run_key == r.run_key) {
                return Ok(None);
            }
            r.row_id = i64::try_from(rows.len()).unwrap() + 1;
            let id = r.row_id;
            rows.push(r);
            Ok(Some(id))
        }
        fn end(
            &self,
            row: i64,
            state: &str,
            why: &str,
            at: Option<i64>,
            session: &str,
        ) -> Result<(), BookErr> {
            let mut rows = self.rows.borrow_mut();
            let r = rows.iter_mut().find(|x| x.row_id == row).ok_or(BookErr)?;
            r.state = state.into();
            r.why = why.into();
            r.ended_at = at;
            if !session.is_empty() {
                r.session_id = session.into();
            }
            Ok(())
        }
        fn last_due(&self, id: &str) -> Result<Option<i64>, BookErr> {
            Ok(self
                .rows
                .borrow()
                .iter()
                .filter(|r| r.sched_id == id && !r.manual)
                .map(|r| r.due_at)
                .max())
        }
        fn counted(&self, id: &str) -> Result<u32, BookErr> {
            Ok(u32::try_from(
                self.rows
                    .borrow()
                    .iter()
                    .filter(|r| {
                        r.sched_id == id && !r.manual && runs::COUNTED.contains(&r.state.as_str())
                    })
                    .count(),
            )
            .unwrap())
        }
        fn open(&self, id: &str) -> Result<Vec<SchedRun>, BookErr> {
            Ok(self
                .rows
                .borrow()
                .iter()
                .filter(|r| r.sched_id == id && (r.state == runs::WAITING || r.state == runs::SENT))
                .cloned()
                .collect())
        }
    }

    impl Mem {
        fn states(&self) -> Vec<(String, String)> {
            self.rows
                .borrow()
                .iter()
                .map(|r| (r.run_key.clone(), r.state.clone()))
                .collect()
        }
    }

    /// Types what it is told to answer, and counts.
    struct Ty {
        answer: RefCell<Outcome>,
        sent: RefCell<u32>,
        turn: RefCell<bool>,
    }

    impl Ty {
        fn new(o: Outcome) -> Ty {
            Ty {
                answer: RefCell::new(o),
                sent: RefCell::new(0),
                turn: RefCell::new(false),
            }
        }
    }

    impl Typist for Ty {
        fn send(&self, _: &Sched) -> (Outcome, String) {
            let o = self.answer.borrow().clone();
            if o == Outcome::Sent {
                *self.sent.borrow_mut() += 1;
            }
            (o, "ses_1".into())
        }
        fn in_turn(&self, _: &str) -> bool {
            *self.turn.borrow()
        }
    }

    fn sched(days: &[u8], h: u8, m: u8, times: u32, missed: &str) -> Sched {
        Sched {
            id: "sc_0123456789abcdef".into(),
            seat_id: "seat_0123456789abcdef".into(),
            days: days.to_vec(),
            hour: h,
            minute: m,
            times,
            missed: missed.into(),
            text: "看一下收件匣".into(),
            text_sha256: seat_tick::text_sha256("看一下收件匣"),
            approved_at: u64::try_from(MON - 2 * H).unwrap(),
            approval: "ap_1".into(),
            ..Sched::default()
        }
    }

    const ALL: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];

    /// afb95 r46 M1: the owner's window is never cut. Every day, always, missed once and a file:
    /// a name of 19 makes the words 80 (shown whole), 20 makes them 81 and 60 (the longest name)
    /// 121: both refused before any window, not cut.
    #[test]
    fn words_the_window_would_cut_are_refused_not_cut() {
        let with_file = |n: usize| Sched {
            file: format!("{}.txt", "a".repeat(n)),
            ..sched(&ALL, 9, 0, 0, ONCE)
        };
        let fits = set_ask(&with_file(19), "page:0123abcd".into()).map(|a| a.resource);
        assert_eq!(
            fits.as_ref().map(|r| r.chars().count()),
            Ok(80),
            "reason: eighty_refused {fits:?}"
        );
        for n in [20, 60] {
            assert_eq!(
                set_ask(&with_file(n), "page:0123abcd".into()).map(|a| a.resource),
                Err(TOO_LONG),
                "reason: cut_window_taken {n}"
            );
        }
        // a short one: words, one day
        let short = set_ask(&sched(&[0], 9, 0, 1, SKIP), "page:0123abcd".into());
        assert!(short.is_ok(), "reason: short_refused {short:?}");
    }

    /// On time: one run, its row first; looked at again (another pass, a clock that went back)
    /// it is not run again (S1).
    #[test]
    fn a_time_runs_once_whatever_the_clock_does() {
        let z = Fixed(8 * H);
        let s = sched(&ALL, 9, 0, 0, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
        let mut seen = HashMap::new();
        let at = MON + H; // Monday 09:00 local
        let l = look(&s, at + 30, Some(&z), &mut seen, &book, &ty);
        assert_eq!(l.ran, vec!["sc_0123456789abcdef|2026-12-14|09:00"]);
        assert_eq!(*ty.sent.borrow(), 1);
        assert_eq!(l.next, Some(at + DAY));
        look(&s, at + 90, Some(&z), &mut seen, &book, &ty);
        // the clock goes back an hour, a fresh aibd (nothing in memory)
        let l = look(&s, at - 60 + 30, Some(&z), &mut HashMap::new(), &book, &ty);
        assert!(l.ran.is_empty(), "reason: clock_back_ran_again");
        let l = look(&s, at + 30, Some(&z), &mut HashMap::new(), &book, &ty);
        assert!(l.ran.is_empty(), "reason: same_time_ran_again {l:?}");
        assert_eq!(*ty.sent.borrow(), 1, "reason: sent_twice");
    }

    /// afb95 S1: the zone moves west right after a run (+9 to +8): the same 09:00 comes again
    /// by the wall clock and is not run; the key keeps it out.
    #[test]
    fn a_zone_moving_west_after_a_run_does_not_run_it_again() {
        let s = sched(&[0], 9, 0, 0, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
        let ran_at = MON; // Monday 09:00 at +9
        let l = look(
            &s,
            ran_at + 10,
            Some(&Fixed(9 * H)),
            &mut HashMap::new(),
            &book,
            &ty,
        );
        assert_eq!(l.ran.len(), 1);
        // now at +8: Monday 09:00 is an hour on
        let l = look(
            &s,
            ran_at + H + 10,
            Some(&Fixed(8 * H)),
            &mut HashMap::new(),
            &book,
            &ty,
        );
        assert!(l.ran.is_empty(), "reason: zone_change_ran_again");
        assert_eq!(*ty.sent.borrow(), 1);
    }

    /// n times: stops after n; a file that says fewer does not run more; a run not sent does
    /// not count; a manual run does not count.
    #[test]
    fn a_schedule_stops_after_n_runs() {
        let z = Fixed(8 * H);
        let mut s = sched(&ALL, 9, 0, 2, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
        let mut seen = HashMap::new();
        for d in 0..4 {
            look(&s, MON + d * DAY + H + 5, Some(&z), &mut seen, &book, &ty);
        }
        assert_eq!(*ty.sent.borrow(), 2, "reason: ran_past_n");
        s.done = 0;
        let l = look(&s, MON + 4 * DAY + H + 5, Some(&z), &mut seen, &book, &ty);
        assert_eq!(l.why, Some("times_done"), "reason: lowered_file_count_ran");
        // a run that did not go in leaves n as it was
        let s3 = Sched {
            id: "sc_1123456789abcdef".into(),
            ..sched(&ALL, 9, 0, 1, SKIP)
        };
        let ty2 = Ty::new(Outcome::Skipped("seat_not_running"));
        look(&s3, MON + H + 5, Some(&z), &mut HashMap::new(), &book, &ty2);
        assert_eq!(book.counted(&s3.id).unwrap(), 0, "reason: not_sent_counted");
    }

    /// Three days off (afb95 S2): skip ⇒ one missed row, nothing run; once ⇒ one missed row and
    /// one run; never one per missed time.
    #[test]
    fn three_days_off_runs_at_most_once() {
        let z = Fixed(8 * H);
        for (missed, runs_wanted) in [(SKIP, 0), (ONCE, 1)] {
            let s = sched(&ALL, 9, 0, 0, missed);
            let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
            let mut seen = HashMap::new();
            look(&s, MON + H + 5, Some(&z), &mut seen, &book, &ty);
            *ty.sent.borrow_mut() = 0;
            // off from Monday 09:01 to Thursday 10:00: Tue, Wed, Thu 09:00 passed
            let l = look(
                &s,
                MON + 3 * DAY + 2 * H,
                Some(&z),
                &mut HashMap::new(),
                &book,
                &ty,
            );
            assert_eq!(l.missed, 3, "reason: missed_count {missed}");
            assert_eq!(
                *ty.sent.borrow(),
                runs_wanted,
                "reason: caught_up_wrong {missed}"
            );
            assert_eq!(l.caught_up, missed == ONCE);
            let missed_rows = book
                .states()
                .iter()
                .filter(|(_, st)| st == runs::MISSED)
                .count();
            assert_eq!(missed_rows, 1, "reason: one_row_per_missed {missed}");
            // looked at again: nothing more
            let l = look(
                &s,
                MON + 3 * DAY + 2 * H + 60,
                Some(&z),
                &mut HashMap::new(),
                &book,
                &ty,
            );
            assert_eq!(l.missed, 0, "reason: missed_again {missed}");
            assert_eq!(*ty.sent.borrow(), runs_wanted, "reason: ran_again {missed}");
        }
    }

    /// A run whose row cannot be written is not sent (r1), and the next time goes on.
    #[test]
    fn a_row_not_written_sends_nothing_and_the_next_time_goes_on() {
        let z = Fixed(8 * H);
        let s = sched(&ALL, 9, 0, 0, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
        let mut seen = HashMap::new();
        *book.fail_begin.borrow_mut() = true;
        let l = look(&s, MON + H + 5, Some(&z), &mut seen, &book, &ty);
        assert_eq!(l.why, Some("run_not_written"));
        assert_eq!(*ty.sent.borrow(), 0, "reason: sent_without_row");
        // still failing a minute later: the same time is not tried again and again
        look(&s, MON + H + 65, Some(&z), &mut seen, &book, &ty);
        *book.fail_begin.borrow_mut() = false;
        let l = look(&s, MON + DAY + H + 5, Some(&z), &mut seen, &book, &ty);
        assert_eq!(l.ran.len(), 1, "reason: next_held_back");
        assert_eq!(l.missed, 0, "reason: failed_one_counted_missed");
        assert_eq!(*ty.sent.borrow(), 1);
    }

    /// A seat in a turn: the row waits and is tried again; once in it is sent, then done when
    /// the turn is over; past WAIT_TURN it is not sent.
    #[test]
    fn a_run_waits_for_the_turn_then_is_done_or_given_up() {
        let z = Fixed(8 * H);
        let s = sched(&ALL, 9, 0, 0, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Later));
        let mut seen = HashMap::new();
        look(&s, MON + H + 5, Some(&z), &mut seen, &book, &ty);
        assert_eq!(book.states()[0].1, runs::WAITING);
        *ty.answer.borrow_mut() = Outcome::Sent;
        *ty.turn.borrow_mut() = true;
        look(&s, MON + H + 65, Some(&z), &mut seen, &book, &ty);
        assert_eq!(
            book.states()[0].1,
            runs::SENT,
            "reason: waiting_not_retried"
        );
        *ty.turn.borrow_mut() = false;
        look(&s, MON + H + 125, Some(&z), &mut seen, &book, &ty);
        assert_eq!(
            book.states()[0].1,
            runs::DONE,
            "reason: not_done_after_turn"
        );
        // the next day: still in a turn past WAIT_TURN
        *ty.answer.borrow_mut() = Outcome::Later;
        look(&s, MON + DAY + H + 5, Some(&z), &mut seen, &book, &ty);
        look(
            &s,
            MON + DAY + H + WAIT_TURN + 10,
            Some(&z),
            &mut seen,
            &book,
            &ty,
        );
        let st = book.states();
        assert_eq!(st[1].1, runs::NOT_SENT, "reason: waited_forever");
    }

    /// A zone that cannot be read sends nothing and says so.
    #[test]
    fn a_zone_not_read_sends_nothing() {
        let s = sched(&ALL, 9, 0, 0, SKIP);
        let (book, ty) = (Mem::default(), Ty::new(Outcome::Sent));
        let l = look(&s, MON + H + 5, None, &mut HashMap::new(), &book, &ty);
        assert_eq!(l.why, Some(ZONE_UNREAD));
        assert_eq!(*ty.sent.borrow(), 0, "reason: sent_without_zone");
    }

    /// The signed bytes hold every field that decides what is sent and when; a change of any
    /// of them, not signed again, is not sent.
    #[test]
    fn a_changed_schedule_not_signed_again_is_not_sent() {
        let s = Sched {
            ticket: "t1".into(),
            by: "page:1".into(),
            resource: "r".into(),
            sig: "00".into(),
            ..sched(&[0, 2], 9, 0, 3, SKIP)
        };
        let signed_bytes = entry_binding(&s);
        let verify = move |m: &[u8], _: &[u8]| m == signed_bytes.as_slice();
        let c = Check {
            now: u64::try_from(MON).unwrap(),
            verify: &verify,
            revoked: &[],
        };
        let body = Ok(s.text.clone());
        assert_eq!(held(&s, &body, &c), None, "reason: own_signature_refused");
        let changes: Vec<(&str, Sched)> = vec![
            (
                "days",
                Sched {
                    days: vec![0, 3],
                    ..s.clone()
                },
            ),
            (
                "hour",
                Sched {
                    hour: 10,
                    ..s.clone()
                },
            ),
            (
                "minute",
                Sched {
                    minute: 1,
                    ..s.clone()
                },
            ),
            (
                "times",
                Sched {
                    times: 0,
                    ..s.clone()
                },
            ),
            (
                "missed",
                Sched {
                    missed: ONCE.into(),
                    ..s.clone()
                },
            ),
            (
                "seat",
                Sched {
                    seat_id: "seat_ffffffffffffffff".into(),
                    ..s.clone()
                },
            ),
            (
                "id",
                Sched {
                    id: "sc_ffffffffffffffff".into(),
                    ..s.clone()
                },
            ),
        ];
        for (what, x) in changes {
            assert_eq!(
                held(&x, &body, &c),
                Some(seat_tick::BAD_SIG),
                "reason: unsigned_change {what}"
            );
        }
        let other = Ok("另一句".to_owned());
        assert_eq!(
            held(&s, &other, &c),
            Some(seat_tick::CHANGED),
            "reason: words_changed"
        );
        let revoked = ["ap_1".to_owned()];
        let c2 = Check {
            revoked: &revoked,
            ..c
        };
        assert_eq!(held(&s, &body, &c2), Some(seat_tick::REVOKED));
        // `done` is not signed: changing it keeps the signature (it is checked against the rows)
        let d = Sched {
            done: 99,
            ..s.clone()
        };
        assert_eq!(held(&d, &body, &c), None);
    }

    /// An aibd from before this reads nothing to send from the new list (its own parser sees
    /// no timed sentence), and the new parser keeps only good entries.
    #[test]
    fn an_old_aibd_reads_no_sentence_from_the_new_list() {
        let s = sched(&[0], 9, 0, 0, SKIP);
        let bytes = serde_json::to_vec(&json!({ "schedules": [s.clone()] })).unwrap();
        assert!(seat_tick::parse(&bytes).is_empty(), "reason: old_reads_new");
        assert_eq!(parse(&bytes), vec![s.clone()]);
        // a timed-sentence list is no schedule list either
        let ticks = br#"{"ticks":[{"seat_id":"seat_a","every_min":5,"text":"x"}]}"#;
        assert!(parse(ticks).is_empty(), "reason: new_reads_old");
        let bad = [
            Sched {
                days: vec![],
                ..s.clone()
            },
            Sched {
                days: vec![7],
                ..s.clone()
            },
            Sched {
                days: vec![1, 1],
                ..s.clone()
            },
            Sched {
                hour: 24,
                ..s.clone()
            },
            Sched {
                missed: "all".into(),
                ..s.clone()
            },
            Sched {
                id: "x".into(),
                ..s.clone()
            },
            Sched {
                text: String::new(),
                ..s.clone()
            },
            Sched {
                times: MAX_TIMES + 1,
                ..s.clone()
            },
        ];
        for b in &bad {
            assert!(check(b).is_err(), "reason: bad_entry_kept {b:?}");
        }
    }

    /// Several per seat, up to MAX_PER_SEAT; an id keeps its seat.
    #[test]
    fn a_seat_has_several_schedules_up_to_its_cap() {
        let mut list = Vec::new();
        for i in 0..MAX_PER_SEAT {
            let s = Sched {
                id: format!("sc_{i:016x}"),
                ..sched(&[0], 9, 0, 0, SKIP)
            };
            list = with(list, s).unwrap();
        }
        let one_more = Sched {
            id: "sc_ffffffffffffffff".into(),
            ..sched(&[0], 9, 0, 0, SKIP)
        };
        assert_eq!(with(list.clone(), one_more), Err("too_many_for_this_seat"));
        let moved = Sched {
            id: list[0].id.clone(),
            seat_id: "seat_ffffffffffffffff".into(),
            ..sched(&[0], 9, 0, 0, SKIP)
        };
        assert_eq!(with(list, moved), Err("schedule_of_another_seat"));
    }
}
