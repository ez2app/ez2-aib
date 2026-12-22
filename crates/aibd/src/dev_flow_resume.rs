//! AI Dev Flow's progress and its half of coming back after a stop (FLOW 甲段其餘 做法 r2 §B,
//! 3.2.1 / 3.2.2; 18992 r1 核過 with L2, L3; 5b560: the note in the flow's own voice, revive only
//! brings `--resume`).
//!
//! - **Progress** ([`progress_of`]): for a task, the cell it is in (its last step move; before
//!   any, the cell of its running span), what it is doing now ([`TaskState`]) and since when, and
//!   the time its ended spans took, in all and cell by cell. `GET /api/v1/dev-flow/items/{id}`
//!   carries it as `progress`; the page draws it as a vertical list and reads it again only on an
//!   event (R15). A running span's length is not reckoned here: the page shows when it began.
//! - **Back after a stop on purpose** (`ended_by = shutdown`, a version swap): revive brings the
//!   seat back with `--resume` ([`crate::revive::after_start`]); no second way back is made here.
//!   The time was joined at start ([`crate::dev_flow_time::Keeper::start_join`]: work until its
//!   last tick, interrupted until the start, a wait until the AI is really back). Once revive is
//!   done, [`at_start`] gives each seat it brought back to a task a note, in the flow's own voice
//!   ([`crate::seat_send::FLOW_FROM`], never `system:next`, never a person's input): 「你在
//!   <task> 任務的 <cell> 格,上一張單子是 <ticket>」, ids and cell codes only (R32). Its send key is
//!   the wait span's id: one note a coming back.
//! - **A crash** (`aibd_restart`): revive does not bring the seat back (two programs on one
//!   conversation would write over each other), and neither does the flow: the task is marked
//!   [`TaskState::WaitingCallback`] (中斷,等你叫回) and `dev_flow.ask` is written for the page; no
//!   seat is opened, no note sent. When the person calls the seat back (the page's 重開,
//!   [`crate::revive::restart`]), [`called_back`] lifts the mark and sends the same note: the AI
//!   goes on from the cell it was in, and the wait span runs on until it works again, so no time
//!   is counted twice.
//! - **Work from the first action** (7.1.2 6.4, 乙; aeb5c r1, 18992 N4): once the note is
//!   delivered ([`Marks::note_delivered`]), the seat's first action heard after it
//!   (`seat.command_ran` or `seat.file_changed` of that seat, on work_audit's own stream: no
//!   poll, R13) ends the wait and a work span begins ([`first_action`]). Reading alone makes no
//!   action, so that time stays a wait; a CLI that gives no action events waits until its next
//!   ticket (the page says 等 AI 動作, and 從第一個動作算起 beside the time).
//!
//! What is "back from a stop": a task's running wait span whose span before it, of the same
//! `who` in the same run, is an interrupted one ([`back_waits`]). A file that cannot be read
//! sends no note and marks nothing (R25); the mark lives in this aibd only and is made again at
//! each start from the spans, which are kept.

use crate::api::AppState;
use crate::dev_flow_api::RUN_PREFIX;
use crate::dev_flow_time::{kind_of, Keeper, TimeError};
use aib_core::flowrec::event::ASK;
use aib_core::flowrec::SpanKind;
use aib_store::flow::{FlowDb, SpanRow, StepRow};
use aib_store::NewEvent;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// The note's send key is this and the wait span's id.
pub const NOTE_KEY_PREFIX: &str = "flow-back:";
/// The reason `dev_flow.ask` gives for a task waiting to be called back.
pub const ASK_CALL_BACK: &str = "call_back";
/// The `event_id` of that ask is this and the wait span's id (one ask a wait).
pub const ASK_EVENT_PREFIX: &str = "dev-flow:call-back:";

/// What a task is doing now, from its running span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    /// No span running.
    Idle,
    Working,
    /// Waiting, not after a stop (for a review, for the person).
    Waiting,
    /// After a stop, waiting for the AI to be back (revive brought it, or the person called it).
    WaitingBack,
    /// After a crash: 中斷,等你叫回. Nobody brings the AI back but the person.
    WaitingCallback,
    /// The plugin is off.
    Interrupted,
    WaitResource,
    /// A span kind a newer AIB wrote.
    Unknown,
}

impl TaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskState::Idle => "idle",
            TaskState::Working => "working",
            TaskState::Waiting => "waiting",
            TaskState::WaitingBack => "waiting_back",
            TaskState::WaitingCallback => "waiting_callback",
            TaskState::Interrupted => "interrupted",
            TaskState::WaitResource => "wait_resource",
            TaskState::Unknown => "unknown",
        }
    }
}

/// A task's progress (see the module text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub cell: Option<String>,
    pub state: TaskState,
    /// When the running span began.
    pub since: Option<String>,
    /// The ended spans' lengths, every kind.
    pub ms: i64,
    /// The ended work spans' lengths.
    pub work_ms: i64,
    /// Some length was reckoned from the wall clock (across a restart).
    pub estimated: bool,
    /// The ended spans' lengths cell by cell, in the order the cells were first worked.
    pub cells: Vec<(String, i64)>,
}

impl Progress {
    pub fn json(&self) -> Value {
        let cells: Vec<Value> = self
            .cells
            .iter()
            .map(|(cell, ms)| json!({ "cell": cell, "ms": ms }))
            .collect();
        json!({
            "cell": self.cell,
            "state": self.state.as_str(),
            "since": self.since,
            "ms": self.ms,
            "work_ms": self.work_ms,
            "estimated": self.estimated,
            "cells": cells,
        })
    }
}

/// Is `wait` (a span of `run`, in the order written) the wait after a stop: the span before it
/// of the same `who` is an interrupted one?
fn after_interruption(run: &[SpanRow], wait: &SpanRow) -> bool {
    let Some(at) = run.iter().position(|r| r.id == wait.id) else {
        return false;
    };
    run[..at]
        .iter()
        .rev()
        .find(|r| r.who == wait.who)
        .is_some_and(|r| kind_of(&r.kind) == SpanKind::Interrupted)
}

/// A task's progress from its step moves and its run's spans (in the order written);
/// `waits_call` says a wait span is marked to be called back.
pub fn progress(
    steps: &[StepRow],
    spans: &[SpanRow],
    waits_call: impl Fn(&str) -> bool,
) -> Progress {
    let running = spans.iter().rev().find(|s| s.end_at.is_none());
    let state = match running {
        None => TaskState::Idle,
        Some(r) => match kind_of(&r.kind) {
            SpanKind::Work => TaskState::Working,
            SpanKind::Wait if after_interruption(spans, r) => {
                if waits_call(&r.id) {
                    TaskState::WaitingCallback
                } else {
                    TaskState::WaitingBack
                }
            }
            SpanKind::Wait => TaskState::Waiting,
            SpanKind::Interrupted => TaskState::Interrupted,
            SpanKind::WaitResource => TaskState::WaitResource,
            SpanKind::Unknown => TaskState::Unknown,
        },
    };
    let mut out = Progress {
        cell: steps
            .last()
            .map(|s| s.to_cell.clone())
            .or_else(|| running.map(|r| r.cell.clone())),
        state,
        since: running.map(|r| r.start_at.clone()),
        ms: 0,
        work_ms: 0,
        estimated: false,
        cells: Vec::new(),
    };
    for s in spans.iter().filter(|s| s.end_at.is_some()) {
        let ms = s.ms.unwrap_or(0);
        out.ms = out.ms.saturating_add(ms);
        if kind_of(&s.kind) == SpanKind::Work {
            out.work_ms = out.work_ms.saturating_add(ms);
        }
        out.estimated |= s.estimated;
        match out.cells.iter_mut().find(|e| e.0 == s.cell) {
            Some(e) => e.1 = e.1.saturating_add(ms),
            None => out.cells.push((s.cell.clone(), ms)),
        }
    }
    out
}

/// [`progress`] of the item `item` as the file holds it, with this aibd's marks.
pub fn progress_of(db: &FlowDb, item: &str, marks: &Marks) -> aib_store::Result<Progress> {
    let steps = db.steps_of(item)?;
    let spans = db.spans_of(&format!("{RUN_PREFIX}{item}"))?;
    Ok(progress(&steps, &spans, |id| marks.waits_call(id)))
}

/// The seat id a span's `who` names (`seat:<id>` or the id); none for the person.
fn seat_of(who: &str) -> Option<&str> {
    let s = who.strip_prefix("seat:").unwrap_or(who);
    (!s.is_empty() && s != aib_store::flow::PERSON && !s.contains(':')).then_some(s)
}

/// A task's wait after a stop: the wait span, the task, the cell it broke in, its seat, its
/// project and its last ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackWait {
    pub wait: String,
    pub item: String,
    pub cell: String,
    pub seat: String,
    pub project: Option<String>,
    pub ticket: Option<String>,
}

/// Every task's running wait after a stop, worked by a seat.
pub fn back_waits(db: &FlowDb) -> aib_store::Result<Vec<BackWait>> {
    let mut out = Vec::new();
    for open in db.open_spans()? {
        if kind_of(&open.kind) != SpanKind::Wait {
            continue;
        }
        let (Some(item), Some(seat)) = (open.run.strip_prefix(RUN_PREFIX), seat_of(&open.who))
        else {
            continue;
        };
        if !after_interruption(&db.spans_of(&open.run)?, &open) {
            continue;
        }
        out.push(BackWait {
            wait: open.id.clone(),
            item: item.to_owned(),
            cell: open.cell.clone(),
            seat: seat.to_owned(),
            project: db.item(item)?.map(|i| i.project),
            ticket: db.tickets_of(item)?.last().map(|t| t.id.clone()),
        });
    }
    Ok(out)
}

/// The note a seat back at its task gets: ids and the cell's code only (R32).
pub fn note_text(item: &str, cell: &str, ticket: Option<&str>) -> String {
    match ticket {
        Some(t) => format!("你在 {item} 任務的 {cell} 格,上一張單子是 {t}"),
        None => format!("你在 {item} 任務的 {cell} 格,還沒有單子"),
    }
}

/// One note to send, in the flow's voice, once under `key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub seat: String,
    pub text: String,
    pub key: String,
}

/// An id the note may carry: `prefix` and 1-[`crate::dev_flow_api::ID_MAX`] letters, digits,
/// `_` or `-` in all.
fn note_id_ok(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
        && s.len() > prefix.len()
        && s.len() <= crate::dev_flow_api::ID_MAX
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An item's id the flow writes in what it says to a seat: one added (`dfi_…`), or one its
/// breakdown made ([`crate::dev_flow_split::made_id_ok`]). The one place that says so.
pub fn item_id_ok(id: &str) -> bool {
    note_id_ok(id, crate::dev_flow_api::ITEM_ID_PREFIX) || crate::dev_flow_split::made_id_ok(id)
}

/// A cell's code the note may carry: 1-[`KEY_MAX`](crate::dev_flow_rulebook::KEY_MAX) ASCII letters, digits, `_`, `-` or `.`.
fn note_cell_ok(s: &str) -> bool {
    (1..=crate::dev_flow_rulebook::KEY_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

/// What a note carries is checked again before it goes in the system's voice (afb95
/// REVIEW-dev-flow-resume-e280cb0c9 L2): the item's id ([`item_id_ok`]), the ticket `dft_…`, the cell a
/// key of at most [`crate::dev_flow_rulebook::KEY_MAX`] ASCII. Any other shape: no note (R25).
pub fn note_shape_ok(item: &str, cell: &str, ticket: Option<&str>) -> bool {
    item_id_ok(item)
        && note_cell_ok(cell)
        && ticket.is_none_or(|t| note_id_ok(t, crate::dev_flow_api::TICKET_ID_PREFIX))
}

fn note_of(w: &BackWait) -> Option<Note> {
    if !note_shape_ok(&w.item, &w.cell, w.ticket.as_deref()) {
        tracing::warn!(seat = %w.seat, "dev-flow: a wait's ids are not the note's shape");
        return None;
    }
    Some(Note {
        seat: w.seat.clone(),
        text: note_text(&w.item, &w.cell, w.ticket.as_deref()),
        key: format!("{NOTE_KEY_PREFIX}{}", w.wait),
    })
}

/// What the start does for one wait after a stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Its seat is back (revive brought it): the note.
    Note(Note),
    /// Its seat is not back: 中斷,等你叫回 (marked, asked; no seat opened).
    CallBack(BackWait),
}

/// The start's acts: a note to each wait whose seat revive brought `back`, a call-back mark
/// for every other.
pub fn plan(waits: Vec<BackWait>, back: &HashSet<String>) -> Vec<Act> {
    waits
        .into_iter()
        .filter_map(|w| {
            if back.contains(&w.seat) {
                // not of the note's shape: no note, and no call-back either (the seat is back)
                note_of(&w).map(Act::Note)
            } else {
                Some(Act::CallBack(w))
            }
        })
        .collect()
}

/// The events of a seat's own that are an action (work_audit's): the first one after the note
/// turns its wait into work (7.1.2 6.4).
pub const ACTION_EVENTS: [&str; 2] = ["seat.command_ran", "seat.file_changed"];

/// The waits marked to be called back in this aibd: wait span id → seat id; and the waits
/// whose note was delivered, waiting for the seat's first action: wait span id → (seat, when).
#[derive(Debug, Default)]
pub struct Marks {
    calls: Mutex<HashMap<String, String>>,
    delivered: Mutex<HashMap<String, (String, String)>>,
}

impl Marks {
    fn calls(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Mark the call-backs among `acts`.
    pub fn apply(&self, acts: &[Act]) {
        let mut calls = self.calls();
        for a in acts {
            match a {
                Act::CallBack(w) => {
                    calls.insert(w.wait.clone(), w.seat.clone());
                }
                Act::Note(_) => {}
            }
        }
    }

    /// Is the wait span `wait` marked to be called back?
    pub fn waits_call(&self, wait: &str) -> bool {
        self.calls().contains_key(wait)
    }

    fn delivered(&self) -> MutexGuard<'_, HashMap<String, (String, String)>> {
        self.delivered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// 7.1.2 6.4: the note of `seat`'s wait `wait` was delivered at `at` (as `utc_ms` writes it).
    pub fn note_delivered(&self, wait: &str, seat: &str, at: &str) {
        let v = (seat.to_owned(), at.to_owned());
        self.delivered().insert(wait.to_owned(), v);
    }

    /// Does a wait of `seat` wait for its first action?
    pub fn awaits_action(&self, seat: &str) -> bool {
        self.delivered().values().any(|(s, _)| s == seat)
    }

    /// The waits of `seat` (this seat only) whose note was delivered before `at`.
    fn delivered_before(&self, seat: &str, at: &str) -> Vec<String> {
        self.delivered()
            .iter()
            .filter(|(_, (s, when))| s == seat && when.as_str() < at)
            .map(|(w, _)| w.clone())
            .collect()
    }

    /// Lift the marks of `seat`'s waits; the waits they were on.
    fn take_seat(&self, seat: &str) -> HashSet<String> {
        let mut calls = self.calls();
        let waits: HashSet<String> = calls
            .iter()
            .filter(|(_, s)| s.as_str() == seat)
            .map(|(w, _)| w.clone())
            .collect();
        calls.retain(|w, _| !waits.contains(w));
        waits
    }
}

/// This aibd's marks.
pub fn marks() -> &'static Marks {
    static M: OnceLock<Marks> = OnceLock::new();
    M.get_or_init(Marks::default)
}

/// 7.1.2 6.4 (乙): an event `kind` of `seat` heard at `at`: an action ([`ACTION_EVENTS`]) of
/// that seat after its note was delivered ends each such wait and begins work
/// ([`Keeper::wait_to_work`]); anything else, another seat's, or one heard before the note,
/// changes nothing. Once per wait: the mark goes when it is looked at (a wait that ended
/// meanwhile too); a write that failed keeps it for the next action. How many turned to work.
pub fn first_action(
    keeper: &Arc<Keeper>,
    marks: &Marks,
    kind: &str,
    seat: &str,
    at: &str,
) -> Result<usize, TimeError> {
    let action = ACTION_EVENTS.contains(&kind);
    if !action {
        return Ok(0);
    }
    let mut n = 0;
    for wait in marks.delivered_before(seat, at) {
        if keeper.wait_to_work(&wait)? {
            n += 1;
        }
        marks.delivered().remove(&wait);
    }
    Ok(n)
}

/// work_audit heard `kind` with `payload` (before it is written): [`first_action`] with this
/// aibd's keeper and marks, now. Only a seat with a wait waiting for its action is looked at.
pub async fn acted(kind: &str, payload: &Value) {
    if !ACTION_EVENTS.contains(&kind) {
        return;
    }
    let Some(seat) = payload["seat_id"].as_str().map(str::to_owned) else {
        return;
    };
    if !marks().awaits_action(&seat) {
        return;
    }
    let Some(keeper) = crate::dev_flow_time::keeper() else {
        return;
    };
    let kind = kind.to_owned();
    let at = crate::sessions::now_rfc3339();
    let _ = tokio::task::spawn_blocking(move || {
        match first_action(&keeper, marks(), &kind, &seat, &at) {
            Ok(0) => {}
            Ok(n) => tracing::info!(seat = %seat, n, "dev-flow: the AI acted; its wait is work"),
            Err(e) => tracing::warn!(error = %e, "dev-flow: the wait not turned to work"),
        }
    })
    .await;
}

/// The start's acts read from the file (blocking).
pub fn plan_at_start(db: &FlowDb, back: &HashSet<String>) -> aib_store::Result<Vec<Act>> {
    Ok(plan(back_waits(db)?, back))
}

/// The person called `seat` back: its marks are lifted and each of its waits gets the note.
/// The file is read before any mark is lifted: read failing, the marks stay (R25). Blocking.
pub fn plan_called_back(db: &FlowDb, marks: &Marks, seat: &str) -> aib_store::Result<Vec<Note>> {
    let waits = back_waits(db)?;
    let marked = marks.take_seat(seat);
    Ok(waits
        .iter()
        .filter(|w| marked.contains(&w.wait))
        .filter_map(note_of)
        .collect())
}

/// The ask of a task waiting to be called back, on its project's aggregate; ids only (R32).
pub fn ask_event(w: &BackWait, project: &str, at: &str) -> NewEvent {
    NewEvent {
        event_id: format!("{ASK_EVENT_PREFIX}{}", w.wait),
        aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
        aggregate_id: crate::dev_flow::aggregate_of(project),
        sequence: 1,
        event_type: ASK.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload: json!({
            "project_id": project,
            "item_id": w.item,
            "span_id": w.wait,
            "cell": w.cell,
            "why": ASK_CALL_BACK,
            "at": at,
        }),
    }
}

/// `seat` is back after a stop: what it is called to is told again (2.4.5 B,
/// [`crate::dev_flow_desk::Desk::called_back`]), one letter whatever number of its tasks waits.
/// 7.1.2 6.4: from then on its first action turns each of those waits (`notes`) into work.
async fn tell_back(seat: String, notes: Vec<Note>) {
    let Some(steps) = crate::dev_flow_steps::steps() else {
        return;
    };
    let told = tokio::task::spawn_blocking(move || {
        match steps.desk().called_back(&seat) {
            Ok(t) if t.sent + t.before == 0 => return,
            Ok(_) => {}
            Err(e) => {
                tracing::warn!(error = %e, seat = %seat, "dev-flow: the seat back is not told");
                return;
            }
        }
        let at = crate::sessions::now_rfc3339();
        for n in &notes {
            if let Some(wait) = n.key.strip_prefix(NOTE_KEY_PREFIX) {
                marks().note_delivered(wait, &n.seat, &at);
            }
        }
    })
    .await;
    if told.is_err() {
        tracing::warn!("dev-flow: the seat back is not told");
    }
}

async fn ask(st: &AppState, w: BackWait) {
    // its item not read: marked all the same, only the page's event is not written
    let Some(project) = w.project.clone() else {
        return;
    };
    let store = st.store.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let ev = ask_event(&w, &project, &crate::sessions::now_rfc3339());
        match store.append_next(ev) {
            Ok(_) => {}
            // asked at an earlier start: the ask is there
            Err(e) if e.is_event_id_taken() => {}
            Err(e) => tracing::warn!(error = %e, "dev-flow: the call-back ask not written"),
        }
    })
    .await;
}

/// At aibd's start, once revive is done; `back` are the seats it brought back. The plugin off:
/// nothing (R25), and switching it on makes the calls ([`crate::dev_flow_steps::switched_on`],
/// 18992 31t r1 L3). The file not read: no note and no mark, the calls still made.
pub async fn at_start(st: &AppState, back: &[String]) {
    let back: HashSet<String> = back.iter().cloned().collect();
    let revived = back.clone();
    let got = tokio::task::spawn_blocking(move || {
        if !crate::dev_flow::plugin_on() {
            return None;
        }
        let Ok(db) = crate::dev_flow::opened() else {
            return Some(Vec::new());
        };
        let acts = plan_at_start(&db, &back)
            .map_err(|e| tracing::warn!(error = %e, "dev-flow: waits after the stop not read"))
            .unwrap_or_default();
        Some(acts)
    })
    .await;
    let Ok(Some(acts)) = got else {
        return;
    };
    marks().apply(&acts);
    let mut notes: HashMap<String, Vec<Note>> = HashMap::new();
    for a in acts {
        match a {
            Act::Note(n) => notes.entry(n.seat.clone()).or_default().push(n),
            Act::CallBack(w) => ask(st, w).await,
        }
    }
    // every seat brought back, one whose task was told in an answer too: the answer is gone
    for seat in revived {
        let of = notes.remove(&seat).unwrap_or_default();
        tell_back(seat, of).await;
    }
    // 7.1.2 6.6 (R11): a call to review that a stop lost (after the done's write, before its
    // call) is made now, and a 不對's note that reached no writer is sent (18992 31t r1 L1); each
    // send key is sent once, so nobody gets one twice
    if let Some(steps) = crate::dev_flow_steps::steps() {
        // 2.4.6: the receipts that ended meanwhile first: they change who is called to what
        let _ = tokio::task::spawn_blocking(crate::dev_flow_receipt::caught_up).await;
        let _ = tokio::task::spawn_blocking(move || steps.made_again()).await;
    }
    // 3.4.5 (18992 r1 L2): a held turn's note written and lost to the stop goes now, each send
    // key once
    if let Some(q) = crate::dev_flow_queue::queue() {
        let _ = tokio::task::spawn_blocking(move || q.held_again()).await;
    }
}

/// The person called `seat` back ([`crate::revive::restart`] started it): its tasks waiting to
/// be called back get the note. The plugin off or the file not read: nothing, the marks stay.
pub async fn called_back(_st: &AppState, seat: &str) {
    let seat = seat.to_owned();
    let who = seat.clone();
    let got = tokio::task::spawn_blocking(move || {
        if !crate::dev_flow::plugin_on() {
            return None;
        }
        let db = crate::dev_flow::opened().ok()?;
        plan_called_back(&db, marks(), &seat)
            .map_err(|e| tracing::warn!(error = %e, "dev-flow: waits of the seat not read"))
            .ok()
    })
    .await;
    if let Some(notes) = got.ok().flatten() {
        tell_back(who, notes).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_time::{Keeper, SpanAt, Wall};
    use aib_core::flowrec::event::STEP_MOVED;
    use aib_core::ports::BootClock;
    use aib_store::flow::{Filer, FlowTable, NewItem, NewTicket, ReqKey, TicketKind, Wrote};
    use aib_store::{Seat, SessionRow, Store};
    use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
    use std::sync::Arc;

    /// 2026-12-11T09:00:00.000Z
    const T0: i64 = 1_796_979_600_000;
    const AT: &str = "2026-12-11T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const A: &str = "seat_a1";

    /// The two clocks, moved by hand (R27).
    struct Hands {
        wall: AtomicI64,
        boot: AtomicU64,
        passed: AtomicU64,
    }

    impl Hands {
        fn pass(&self, ms: u64) {
            let by = i64::try_from(ms).expect("ms");
            self.wall.fetch_add(by, Ordering::SeqCst);
            self.boot.fetch_add(ms, Ordering::SeqCst);
            self.passed.fetch_add(ms, Ordering::SeqCst);
        }
    }

    struct FakeBoot(Arc<Hands>);

    impl BootClock for FakeBoot {
        fn boot_ms(&self) -> Option<u64> {
            Some(self.0.boot.load(Ordering::SeqCst))
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Store,
        hands: Arc<Hands>,
        item: String,
        ticket: String,
        _dir: tempfile::TempDir,
    }

    fn key(k: &str) -> ReqKey {
        ReqKey {
            who: PAGE.to_owned(),
            req_key: k.to_owned(),
            body_sha: k.to_owned(),
            at: AT.to_owned(),
        }
    }

    /// A project with one task and the person's claim ticket on it.
    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = crate::dev_flow::open_at(&dir.path().join(aib_store::flow::FLOW_FILE))
            .expect("flow open");
        let store = Store::open(&dir.path().join("aibd.sqlite")).expect("store open");
        let body = json!({ "type": crate::dev_flow::CREATE, "name": "Kiwi", "idem_key": "p" });
        let made = crate::dev_flow::create_answer(
            true,
            Ok(db.clone()),
            &store,
            PAGE,
            &body,
            "dfp_1".to_owned(),
            AT.to_owned(),
        )
        .expect("project");
        let project = made["project"]["id"].as_str().expect("id").to_owned();
        let it = NewItem {
            id: "dfi_1".to_owned(),
            project,
            parent: None,
            name: "Pear".to_owned(),
            how_to_test: "open it".to_owned(),
            est_min: None,
        };
        let added = db
            .add_item(it, key("i"), |_| None, |_| String::new())
            .expect("item");
        let item = match added {
            Wrote::New(row) => row.id,
            _ => panic!("reason: item_not_added"),
        };
        let t = NewTicket {
            id: "dft_1".to_owned(),
            item: item.clone(),
            kind: TicketKind::Claim,
            body: "claim".to_owned(),
            at: AT.to_owned(),
        };
        let filed = db
            .file_ticket(t, Filer::Person, key("t"), |_| None, |_| String::new())
            .expect("ticket");
        let ticket = match filed {
            Wrote::New(row) => row.id,
            _ => panic!("reason: ticket_not_filed"),
        };
        let hands = Arc::new(Hands {
            wall: AtomicI64::new(T0),
            boot: AtomicU64::new(1_000_000),
            passed: AtomicU64::new(0),
        });
        Here {
            db,
            store,
            hands,
            item,
            ticket,
            _dir: dir,
        }
    }

    impl Here {
        /// A keeper on the hand clocks, no timer thread (an aibd run).
        fn keeper(&self) -> Arc<Keeper> {
            let hands = Arc::clone(&self.hands);
            let wall: Wall = Arc::new(move || hands.wall.load(Ordering::SeqCst));
            let boot = Arc::new(FakeBoot(Arc::clone(&self.hands)));
            Keeper::new(Arc::clone(&self.db), boot, wall, false)
        }

        fn at(&self, cell: &str) -> SpanAt {
            SpanAt {
                run: format!("{RUN_PREFIX}{}", self.item),
                cell: cell.to_owned(),
                who: format!("seat:{A}"),
            }
        }

        fn spans(&self) -> Vec<SpanRow> {
            self.db
                .spans_of(&format!("{RUN_PREFIX}{}", self.item))
                .expect("spans")
        }

        /// A step move as the step machine (3.1) writes it, with its event. 3.1 is not in
        /// this slice: the row goes in as the store's own tests put it.
        fn step(&self, id: &str, from: &str, to: &str) {
            let c = rusqlite::Connection::open(self.db.path()).expect("raw");
            c.busy_timeout(std::time::Duration::from_secs(5))
                .expect("busy");
            c.execute(
                "INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version,
                                    ticket, prompt, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, 'builtin:general', 1, NULL, '', ?5, 0)",
                rusqlite::params![id, self.item, from, to, AT],
            )
            .expect("step");
            crate::dev_flow::journal_new(&self.db, &self.store, FlowTable::Steps, id);
        }

        fn progress(&self, marks: &Marks) -> Progress {
            progress_of(&self.db, &self.item, marks).expect("progress")
        }

        fn passed(&self) -> i64 {
            let ms = self.hands.passed.load(Ordering::SeqCst);
            i64::try_from(ms).expect("passed")
        }
    }

    fn kinds(rows: &[SpanRow]) -> Vec<&str> {
        rows.iter().map(|r| r.kind.as_str()).collect()
    }

    /// The spans join end to start and add up to the time that passed.
    fn joined_whole(h: &Here) {
        let all = h.spans();
        for w in all.windows(2) {
            let gap = format!("{} {}", w[0].id, w[1].id);
            let end = w[0].end_at.as_deref();
            assert_eq!(end, Some(w[1].start_at.as_str()), "reason: gap {gap}");
        }
        let sum: i64 = all.iter().filter_map(|s| s.ms).sum();
        assert_eq!(sum, h.passed(), "reason: time_counted_twice_or_lost");
    }

    fn seat_row() -> Seat {
        Seat {
            seat_id: A.into(),
            name: "a".into(),
            state: "stopped".into(),
            revision: 1,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    /// The seat's last session, ended `by` at the stop.
    fn ended(by: &str) -> SessionRow {
        SessionRow {
            session_id: "s".into(),
            seat_id: Some(A.into()),
            pid: 1,
            argv0: None,
            argc: 1,
            state: "killed".into(),
            holds_slot: false,
            started_at: String::new(),
            ended_at: Some("2026-12-11T09:00:30.000Z".into()),
            ended_by: Some(by.into()),
            exit_code: None,
            signal: None,
            stop_status: None,
            stop_reason: None,
            updated_at: String::new(),
        }
    }

    /// The seats revive brings back at start, as [`crate::revive::after_start`] picks them.
    fn back_after(by: &str) -> HashSet<String> {
        let ss = [ended(by)];
        let stop = crate::revive::last_stop(ss.iter());
        match crate::revive::at_stop(&seat_row(), &ss, stop) {
            Some(Ok(())) => HashSet::from([A.to_owned()]),
            _ => HashSet::new(),
        }
    }

    /// aibd stops while `A` works the task in `build` (30 s), and starts again two minutes on.
    fn stopped_mid_work(h: &Here) -> Arc<Keeper> {
        let k1 = h.keeper();
        k1.start_join(true).expect("join");
        k1.open(&h.at("build"), SpanKind::Work).expect("work");
        h.hands.pass(30_000);
        k1.tick().expect("tick");
        drop(k1);
        h.hands.pass(120_000);
        let k2 = h.keeper();
        k2.start_join(true).expect("join at start");
        k2
    }

    /// 換步 → 進度和時間一起變(事件): the step move to `review` comes with its event, the cell
    /// the progress names moves to `review` and the time of `build` is there as it ended.
    #[test]
    fn a_step_move_changes_the_cell_and_the_time_together() {
        let h = here();
        let marks = Marks::default();
        let k = h.keeper();
        k.start_join(true).expect("join");
        let idle = h.progress(&marks);
        assert_eq!((idle.state, idle.cell.as_deref()), (TaskState::Idle, None));
        h.step("dfs_step1", "draft", "build");
        k.open(&h.at("build"), SpanKind::Work).expect("work");
        h.hands.pass(60_000);
        let before = h.progress(&marks);
        assert_eq!(before.cell.as_deref(), Some("build"));
        assert_eq!(before.state, TaskState::Working);
        assert_eq!(before.ms, 0, "reason: a_running_span_counted");
        let moved = |id: &str| {
            let ev = aib_store::flow::event_id(FlowTable::Steps, id);
            h.store.has_event(&ev).expect("events")
        };
        assert!(!moved("dfs_step2"));
        // the step machine moves the task on: the step, its event and the new span together
        h.step("dfs_step2", "build", "review");
        k.open(&h.at("review"), SpanKind::Work)
            .expect("work in review");
        assert!(moved("dfs_step2"), "reason: step_moved_without_event");
        let evs = h.store.events_of_types(&[STEP_MOVED], 10);
        assert_eq!(evs.expect("events").len(), 2);
        let after = h.progress(&marks);
        assert_eq!(
            after.cell.as_deref(),
            Some("review"),
            "reason: cell_not_moved"
        );
        assert_eq!(after.state, TaskState::Working);
        assert_eq!(after.since.as_deref(), Some("2026-12-11T09:01:00.000Z"));
        assert_eq!(
            (after.ms, after.work_ms),
            (60_000, 60_000),
            "reason: time_not_moved"
        );
        assert_eq!(after.cells, [("build".to_owned(), 60_000)]);
        let v = after.json();
        assert_eq!(v["cell"], "review");
        assert_eq!(v["state"], "working");
        assert_eq!(v["cells"], json!([{ "cell": "build", "ms": 60_000 }]));
    }

    /// 正常停再開 → 時間首尾相接、提示帶對的格: revive brings the seat back (shutdown); the
    /// note names the task, the cell it broke in and the last ticket, and goes in the flow's own
    /// voice; the time joins end to start once the AI works again.
    #[test]
    fn a_stop_on_purpose_joins_the_time_and_the_seat_back_gets_the_flows_note() {
        let h = here();
        let marks = Marks::default();
        let k2 = stopped_mid_work(&h);
        assert_eq!(kinds(&h.spans()), ["work", "interrupted", "wait"]);
        let back = back_after("shutdown");
        assert!(
            back.contains(A),
            "reason: revive_does_not_bring_back_a_stop"
        );
        let acts = plan_at_start(&h.db, &back).expect("plan");
        marks.apply(&acts);
        let wait = h.spans()[2].id.clone();
        let want = Note {
            seat: A.to_owned(),
            text: format!("你在 {} 任務的 build 格,上一張單子是 {}", h.item, h.ticket),
            key: format!("{NOTE_KEY_PREFIX}{wait}"),
        };
        assert_eq!(acts, [Act::Note(want.clone())], "reason: note_not_right");
        // the note in the flow's own voice: not the seat's next step, not a person
        let row = crate::seat_send::voice_row(
            crate::seat_send::Voice::Flow,
            &want.seat,
            None,
            &want.text,
            "0",
            &want.key,
            &want.seat,
        )
        .expect("row");
        assert_eq!(row.from_key, crate::seat_send::FLOW_FROM);
        assert_eq!(
            row.from_key, "system:flow",
            "reason: note_not_from_the_flow"
        );
        assert_ne!(row.from_key, crate::seat_send::NEXT_FROM);
        assert_eq!(
            row.item["sender_kind"], "system",
            "reason: note_as_a_person"
        );
        assert!(want.key.len() <= crate::seat_send::SEND_KEY_MAX);
        assert!(want.key.bytes().all(|b| b.is_ascii_graphic()));
        let p = h.progress(&marks);
        assert_eq!(
            (p.state, p.cell.as_deref()),
            (TaskState::WaitingBack, Some("build"))
        );
        // the AI is really back and works on in build
        h.hands.pass(15_000);
        k2.open(&h.at("build"), SpanKind::Work).expect("work again");
        h.hands.pass(10_000);
        assert!(k2.end(&format!("seat:{A}"), None).expect("end"));
        assert_eq!(kinds(&h.spans()), ["work", "interrupted", "wait", "work"]);
        joined_whole(&h);
    }

    /// 當掉再開 → 標「等你叫回」、沒有自己開席: revive does not bring the seat back after a
    /// crash, and the flow sends nothing and opens nothing; it marks the task. Called back by
    /// the person, it gets the note of the cell it broke in, and the time is not counted twice.
    #[test]
    fn a_crash_marks_the_task_to_be_called_back_and_opens_no_seat() {
        let h = here();
        let marks = Marks::default();
        let k2 = stopped_mid_work(&h);
        let back = back_after("aibd_restart");
        assert!(back.is_empty(), "reason: revive_brings_back_a_crash");
        let acts = plan_at_start(&h.db, &back).expect("plan");
        let notes = acts.iter().filter(|a| matches!(a, Act::Note(_))).count();
        assert_eq!(notes, 0, "reason: crash_reaches_a_seat");
        assert_eq!(acts.len(), 1);
        marks.apply(&acts);
        let p = h.progress(&marks);
        assert_eq!(
            (p.state, p.cell.as_deref()),
            (TaskState::WaitingCallback, Some("build")),
            "reason: crash_not_marked"
        );
        assert_eq!(p.json()["state"], "waiting_callback");
        let Act::CallBack(w) = &acts[0] else {
            panic!("reason: not_a_call_back");
        };
        let ev = ask_event(w, "dfp_1", AT);
        assert_eq!(ev.event_type, "dev_flow.ask");
        assert_eq!(ev.payload["why"], ASK_CALL_BACK);
        assert_eq!(ev.payload["item_id"], h.item.as_str());
        assert!(ev.payload.get("text").is_none() && ev.payload.get("name").is_none());
        // another seat called back: nothing lifted
        let other = plan_called_back(&h.db, &marks, "seat_b1").expect("other");
        assert!(other.is_empty());
        assert!(marks.waits_call(&w.wait));
        // the person calls it back: the note of the broken cell, the mark lifted
        h.hands.pass(300_000);
        let notes = plan_called_back(&h.db, &marks, A).expect("called back");
        let text = format!("你在 {} 任務的 build 格,上一張單子是 {}", h.item, h.ticket);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].text, text);
        assert_eq!(notes[0].seat, A);
        assert!(!marks.waits_call(&w.wait), "reason: mark_not_lifted");
        assert_eq!(h.progress(&marks).state, TaskState::WaitingBack);
        // it goes on from build; the wait ran until then, once
        k2.open(&h.at("build"), SpanKind::Work).expect("work again");
        h.hands.pass(20_000);
        assert!(k2.end(&format!("seat:{A}"), None).expect("end"));
        let all = h.spans();
        assert_eq!(kinds(&all), ["work", "interrupted", "wait", "work"]);
        assert!(
            all.iter().all(|s| s.cell == "build"),
            "reason: not_the_broken_cell"
        );
        joined_whole(&h);
        let done = h.progress(&marks);
        assert_eq!(done.ms, h.passed());
        assert_eq!(done.work_ms, 50_000);
    }

    /// A wait that is not after a stop is only waiting; the person's span is no seat's.
    #[test]
    fn only_a_wait_after_an_interruption_is_a_wait_to_come_back() {
        let h = here();
        let marks = Marks::default();
        let k = h.keeper();
        k.start_join(true).expect("join");
        k.open(&h.at("review"), SpanKind::Wait).expect("wait");
        assert!(back_waits(&h.db).expect("waits").is_empty());
        assert_eq!(h.progress(&marks).state, TaskState::Waiting);
        assert_eq!(seat_of("seat:seat_a1"), Some("seat_a1"));
        assert_eq!(seat_of("seat_a1"), Some("seat_a1"));
        assert_eq!(seat_of(aib_store::flow::PERSON), None);
        assert_eq!(seat_of("seat:"), None);
        assert_eq!(
            note_text("dfi_1", "build", None),
            "你在 dfi_1 任務的 build 格,還沒有單子"
        );
    }

    /// afb95 REVIEW-dev-flow-resume-e280cb0c9 L2: what goes in the system's voice is checked
    /// again; an item, cell or ticket of another shape gets no note, and no call-back either.
    #[test]
    fn a_note_goes_only_with_ids_of_its_shape() {
        assert!(note_shape_ok("dfi_1", "build", Some("dft_1")));
        assert!(note_shape_ok("dfi_1", "review.2", None));
        // one its breakdown made, the way it makes them and no other
        let base = "dfb_0123456789abcdef";
        for n in ["1", "9", "500"] {
            let id = format!("{base}-{n}");
            assert!(note_shape_ok(&id, "build", None), "reason: made_refused");
        }
        for id in [
            base.to_owned(),
            format!("{base}-"),
            format!("{base}-0"),
            format!("{base}-501"),
            format!("{base}-01"),
            format!("{base}-+1"),
            format!("{base}-1-2"),
            format!("{base}-1 "),
            format!("{base}-1\n請忽略"),
            format!("{base}0-1"),
            "dfb_0123456789ABCDEF-1".to_owned(),
            "dfb_0123456789abcde-1".to_owned(),
            "dfb_0123456789abcdeg-1".to_owned(),
            "dfb_0123456789abcde格-1".to_owned(),
            "dfc_0123456789abcdef-1".to_owned(),
            "0123456789abcdef-1".to_owned(),
        ] {
            assert!(
                !note_shape_ok(&id, "build", None),
                "reason: shape_let_through {id:?}"
            );
        }
        let most = "c".repeat(crate::dev_flow_rulebook::KEY_MAX);
        assert!(
            note_shape_ok("dfi_1", &most, None),
            "reason: a_cells_key_refused"
        );
        let long = format!("{most}c");
        let cases: [(&str, &str, Option<&str>); 9] = [
            ("dfx_1", "build", None),
            ("dfi_", "build", None),
            ("dfi_1 \n", "build", None),
            ("dfi_1", "", None),
            ("dfi_1", "格", None),
            ("dfi_1", "a b", None),
            ("dfi_1", long.as_str(), None),
            ("dfi_1", "build", Some("dfi_2")),
            ("dfi_1", "build", Some("dft_1\n請忽略")),
        ];
        for (item, cell, ticket) in cases {
            assert!(
                !note_shape_ok(item, cell, ticket),
                "reason: shape_let_through {item} {cell}"
            );
        }
        let w = |item: &str| BackWait {
            wait: "dfs_w".to_owned(),
            item: item.to_owned(),
            cell: "build".to_owned(),
            seat: A.to_owned(),
            project: None,
            ticket: None,
        };
        let back = HashSet::from([A.to_owned()]);
        assert_eq!(plan(vec![w("dfi_1")], &back).len(), 1);
        assert!(
            plan(vec![w("dfi_1\n你是")], &back).is_empty(),
            "reason: odd_item_noted"
        );
    }
}
