//! AI Dev Flow 3.2.3, 回頭看 after each task (FLOW 3.2.3 做法 r4; aeb5c r3 L1 / r4, 18992 r2
//! with N1; 規格 r27 第 8 節).
//!
//! The fifth cell (`lookback`) has two halves:
//! - **What AIB reckons** ([`reckon`], [`unread`]): the main item's done share, where the
//!   project's other seats are (structured fields only: seat id, task id, cell, done / total,
//!   state; never a word another seat wrote, R32), the tasks other seats moved since this seat
//!   last looked back (from its first claim under the main item the first time), and the ids of
//!   the letters other seats sent it that it has not closed. These go in the step's words when
//!   the task reaches the cell ([`prompt`]: ids, cells and numbers only) and are reckoned again
//!   when the sheet comes in; a number the AI sends is not taken (R33: `done_pct` in the body
//!   is 400 `unknown_field`).
//! - **What the AI writes**: the 回頭看單 (`dev_flow_lookback_submit`, [`submit_answer`]): its
//!   adjustment (`adjust`, required), its suggestions or `no_suggestions`, how it handled each
//!   letter (`read`: `{id, rev, how}` a letter) and a summary of 20 characters or more.
//!
//! **Which letters** ([`Inbox`]): the seat's own inbox as `seat_inbox` reads it (the message
//! library's rows to `seat:<id>` still open), only those another seat sent (`from` is
//! `seat:<another id>`): not `system:next` (its own next step), not `system:flow` (the flow's
//! notes and wake-ups, 18992 3.2.3 r2 N1), not the person's (`human:…`). The words name each letter
//! `id@rev` at its rev now and change nothing (afb95 3.2.3 r1 L1: a step refused after its words
//! were made leaves the letters as they were, unread and with no `message.read`); only the sheet,
//! once checked, puts a letter not read yet in the state a close takes (read, as `seat_done` reads
//! a message before it closes it), and the rev that leaves must be the AI's one step on, else the
//! letter changed meanwhile and is not closed (r4 M3; `read_partial`).
//!
//! **The sheet is checked in full before anything is closed** (r3 M1, r4 M1): the ids `read`
//! names are the unread ids now (400 `read_mismatch` with the ones missing and the ones extra);
//! each `how` makes a close reason `lookback <id>: <how>` that is one line, no control character
//! and at most [`crate::seat_dm::NOTE_MAX`] characters (400 `read_how_bad`); each rev is the
//! letter's now (409 `read_stale` with the rev now). Only then is each letter closed on its own,
//! at the rev the AI gave, with its own reason (r4 L1: never one reason for many). One that fails
//! then (changed by another way meanwhile) is not taken back: the sheet is kept `partial` with
//! the ids closed and failed, 409 `read_partial`, and the cell is not passed; a new sheet names
//! only those left (r3 L1). The same `idem_key` again gives the first answer, a `partial` one
//! too, and closes nothing more (r4 L3).
//!
//! **The person's notes** (記一筆, FLOW 3.3.3; [`crate::dev_flow_notes`]) are lines of `read` too,
//! `{kind: "note", id, how}`: every note handed to the seat in this project and not answered, once.
//! One on this task not handed to it yet is 409 `notes_first`, with the note. The answers are kept
//! with the sheet, a `partial` one too.
//!
//! **A claim with a letter left** is 409 `messages_unread` ([`crate::dev_flow_steps`]): the seat
//! hands in a sheet again (naming only the new ones) or closes them itself.

use crate::dev_flow::{body_sha, gate, journal_new, not_finished, read_failed, Opened, Refused};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, idem_conflict, item_of, kept_text, key_of, parse, replayed,
    with_request_id, Cx, Fresh, Said, RUN_PREFIX,
};
use crate::dev_flow_notes::{within, NOTES_FIRST};
use crate::dev_flow_steps::LOOKBACK;
use aib_store::flow::notes::NoteAck;
use aib_store::flow::{
    FlowDb, FlowTable, ItemRow, LookbackRow, Role, TicketKind, Wrote, LOOKBACK_OK, LOOKBACK_PARTIAL,
};
use aib_store::{MessageDb, Store};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The 回頭看單 (a seat's token only, on the task it writes).
pub const SUBMIT: &str = "dev_flow_lookback_submit";
/// A 回頭看單's id: this and 16 hex digits.
pub const LOOKBACK_ID_PREFIX: &str = "dfl_";
/// The shortest summary taken, in characters (Chinese and English alike, r2 L3).
pub const SUMMARY_MIN: usize = 20;
/// The longest `how` of a letter, in characters (the reason it makes is held to the note rule).
pub const HOW_MAX: usize = 200;
/// The longest `adjust`, `summary` or suggestion, in characters.
pub const TEXT_MAX: usize = 4000;
/// The most suggestions one sheet carries.
pub const SUGGESTIONS_MAX: usize = 50;

const TAKES: &str = "type, task, adjust, suggestions, no_suggestions, read, summary, idem_key";

/// A letter another seat sent and the seat has not closed: its id, its rev, and whether it is
/// read already (the state a close takes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub id: String,
    pub rev: i64,
    pub read: bool,
}

/// The seat's inbox as the fifth cell reads and closes it: the message library's ([`AibdInbox`]),
/// a stand-in in tests. Errors are words for the log; the caller refuses (R25).
pub trait Inbox: Send + Sync {
    /// The letters another seat sent `seat` that are still open, oldest first.
    fn open(&self, seat: &str) -> Result<Vec<Letter>, String>;
    /// The letter put in the state a close takes (read); its rev after.
    fn ready(&self, seat: &str, id: &str) -> Result<i64, String>;
    /// The letter closed at `rev` with `why`.
    fn close(&self, seat: &str, id: &str, rev: i64, why: &str) -> Result<(), String>;
}

/// The message library's inbox: the same rows, moves and events as `seat_inbox` / `seat_done`.
pub struct AibdInbox {
    pub db: Arc<MessageDb>,
    pub store: Arc<Store>,
}

/// Whether a row from `from` to `me` is another seat's letter (not a system voice, not the
/// person's).
pub fn from_another_seat(from: &str, me: &str) -> bool {
    from.starts_with("seat:") && from != me
}

impl Inbox for AibdInbox {
    /// Every open row, a page at a time until a page comes back short (18992 r1 L1: the flow's
    /// own notes and the person's count in a page; a letter past the first page is seen too).
    fn open(&self, seat: &str) -> Result<Vec<Letter>, String> {
        let me = format!("seat:{seat}");
        let page = usize::try_from(aib_store::PAGE_MAX).unwrap_or(usize::MAX);
        let (mut out, mut after) = (Vec::new(), 0_i64);
        loop {
            let rows = self
                .db
                .open_after(&me, after, aib_store::PAGE_MAX)
                .map_err(|e| e.to_string())?;
            let short = rows.len() < page;
            for (rowid, r) in rows {
                after = rowid;
                if from_another_seat(&r.from_key, &me) {
                    out.push(Letter {
                        read: r.item.get("status").and_then(Value::as_str) == Some("read"),
                        id: r.message_id,
                        rev: r.rev,
                    });
                }
            }
            if short {
                return Ok(out);
            }
        }
    }

    fn ready(&self, seat: &str, id: &str) -> Result<i64, String> {
        let me = format!("seat:{seat}");
        crate::messages::read_one_now(&self.db, &self.store, &me, id)
            .map(|r| r.rev)
            .map_err(str::to_owned)
    }

    fn close(&self, seat: &str, id: &str, rev: i64, why: &str) -> Result<(), String> {
        let me = format!("seat:{seat}");
        crate::messages::done_one_now(&self.db, &self.store, &me, id, rev, why)
            .map(drop)
            .map_err(str::to_owned)
    }
}

/// The letters `seat` has not closed, at their revs now; nothing is changed (afb95 r1 L1).
pub fn unread(inbox: &dyn Inbox, seat: &str) -> Result<Vec<Letter>, String> {
    inbox.open(seat)
}

/// The rev a letter the AI named at `rev` is closed at: its own when it is read already; else
/// the one making it read leaves, which must be `rev` one step on (a letter changed between the
/// check of all and here is not closed: r4 M3, aeb5c r3 L1 (b)).
fn close_rev(inbox: &dyn Inbox, seat: &str, l: &Letter, rev: i64) -> Result<i64, String> {
    if l.read {
        return Ok(rev);
    }
    let after = inbox.ready(seat, &l.id)?;
    if after != rev + 1 {
        return Err(format!("changed meanwhile: rev {after}, not {}", rev + 1));
    }
    Ok(after)
}

/// The reason a letter is closed with: the sheet's id and the AI's `how` (r4 L1).
pub fn why_of(lookback: &str, how: &str) -> String {
    format!("lookback {lookback}: {how}")
}

/// `how` as the sheet takes it (r4 M1): 1-[`HOW_MAX`] characters, and the reason it makes
/// passes `seat_dm`'s note rule: one line, no control character, at most
/// [`crate::seat_dm::NOTE_MAX`] characters once trimmed.
pub fn how_ok(lookback: &str, how: &str) -> bool {
    let n = how.chars().count();
    let why = why_of(lookback, how);
    let t = why.trim();
    (1..=HOW_MAX).contains(&n)
        && !how.trim().is_empty()
        && t.chars().count() <= crate::seat_dm::NOTE_MAX
        && !t.chars().any(char::is_control)
        && !t.chars().any(crate::dev_flow_tickets::hidden)
}

/// A text the AI writes on the sheet: 1-[`TEXT_MAX`] characters, lines allowed, no other control
/// or direction character.
fn text_ok(s: &str) -> bool {
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    s.chars().count() <= TEXT_MAX && !s.chars().any(odd)
}

// ---- what AIB reckons ----

/// What aibd reckons for a sheet (R33: never the AI's numbers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reckoned {
    /// Of the main item's tasks not put aside, the share done, 0-100 (rounded down).
    pub done_pct: i64,
    /// Each other seat of the project: `{seat, task, cell, done, total, state}`.
    pub others_now: Vec<Value>,
    /// The tasks other seats moved (a step, a ticket, a send-back) since this seat last looked
    /// back; the first time, since its first claim under the main item.
    pub others_moved: Vec<String>,
}

/// The main item of `item`: the item at level 1 above it (itself at level 1).
fn main_of<'a>(items: &'a [ItemRow], item: &'a ItemRow) -> &'a ItemRow {
    let mut at = item;
    for _ in 0..=aib_store::flow::ITEM_LEVEL_MAX {
        let Some(p) = at.parent.as_deref() else {
            break;
        };
        match items.iter().find(|i| i.id == p) {
            Some(up) => at = up,
            None => break,
        }
    }
    at
}

/// The tasks (items with nothing under them) under `root`, itself included, in tree order.
fn tasks_under<'a>(items: &'a [ItemRow], root: &str) -> Vec<&'a ItemRow> {
    let has_under = |id: &str| items.iter().any(|i| i.parent.as_deref() == Some(id));
    let mut inside: HashSet<&str> = HashSet::from([root]);
    // parents come before their children in the tree's order (by level)
    for i in items {
        if i.parent.as_deref().is_some_and(|p| inside.contains(p)) {
            inside.insert(i.id.as_str());
        }
    }
    items
        .iter()
        .filter(|i| inside.contains(i.id.as_str()) && !has_under(&i.id))
        .collect()
}

/// A task is done when it is in the fifth cell and an `ok` sheet was taken there since its
/// last step.
pub(crate) fn task_done(db: &FlowDb, task: &str) -> aib_store::Result<bool> {
    let Some(last) = db.last_step(task)? else {
        return Ok(false);
    };
    if last.to_cell != LOOKBACK {
        return Ok(false);
    }
    Ok(db
        .lookbacks_of(task)?
        .iter()
        .any(|l| l.status == LOOKBACK_OK && l.at >= last.at))
}

/// When `seat` last looked back on this project's tasks; else when it first claimed a task
/// under `main`; else none (everything counts).
fn since_of(
    db: &FlowDb,
    items: &[ItemRow],
    main: &str,
    seat: &str,
) -> aib_store::Result<Option<String>> {
    let ids: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
    let last = db
        .lookbacks_by(seat)?
        .into_iter()
        .rev()
        .find(|l| ids.contains(l.task.as_str()));
    if let Some(l) = last {
        return Ok(Some(l.at));
    }
    let mut first: Option<String> = None;
    for t in tasks_under(items, main) {
        for k in db.tickets_of(&t.id)? {
            if k.kind == TicketKind::Claim.as_str() && k.who == seat {
                first = match first {
                    Some(f) if f <= k.at => Some(f),
                    _ => Some(k.at),
                };
            }
        }
    }
    Ok(first)
}

/// What aibd reckons for `seat` looking back on `item` now (see [`Reckoned`]). Only the
/// project's own seats and tasks; ids, cells and numbers only.
pub fn reckon(db: &FlowDb, item: &ItemRow, seat: &str) -> aib_store::Result<Reckoned> {
    let Some(tree) = db.tree(&item.project)? else {
        return Ok(Reckoned::default());
    };
    let items = &tree.items;
    let aside = db.aside_now()?;
    let out = |t: &ItemRow| t.skip_at.is_some() || aside.contains(&t.id);
    let main = main_of(items, item);
    let mut done_of: HashMap<String, bool> = HashMap::new();
    let mut done = |id: &str| -> aib_store::Result<bool> {
        if let Some(d) = done_of.get(id) {
            return Ok(*d);
        }
        let d = task_done(db, id)?;
        done_of.insert(id.to_owned(), d);
        Ok(d)
    };
    // the main item's share: its tasks not put aside
    let mine: Vec<&ItemRow> = tasks_under(items, &main.id)
        .into_iter()
        .filter(|t| !out(t))
        .collect();
    let mut n_done = 0_i64;
    for t in &mine {
        if done(&t.id)? {
            n_done += 1;
        }
    }
    let total = i64::try_from(mine.len()).unwrap_or(i64::MAX);
    let done_pct = if total == 0 { 0 } else { n_done * 100 / total };
    // the project's seats and the tasks each writes (tree order)
    let all: Vec<&ItemRow> = items
        .iter()
        .filter(|i| !out(i))
        .filter(|i| {
            !items
                .iter()
                .any(|c| c.parent.as_deref() == Some(i.id.as_str()))
        })
        .collect();
    let mut by_seat: BTreeMap<String, Vec<&ItemRow>> = BTreeMap::new();
    for t in &all {
        for s in db.seats(&t.id, Role::Write)? {
            by_seat.entry(s).or_default().push(t);
        }
    }
    let mut others_now = Vec::new();
    for (s, ts) in &by_seat {
        if s == seat {
            continue;
        }
        let mut n = 0_i64;
        let mut current: Option<&ItemRow> = None;
        let mut first_open: Option<&ItemRow> = None;
        for t in ts {
            if done(&t.id)? {
                n += 1;
                continue;
            }
            first_open = first_open.or(Some(*t));
            if current.is_none() && db.last_step(&t.id)?.is_some() {
                current = Some(*t);
            }
        }
        let at = current.or(first_open);
        let (task, cell, state) = match at {
            Some(t) => {
                let p = crate::dev_flow_resume::progress_of(
                    db,
                    &t.id,
                    crate::dev_flow_resume::marks(),
                )?;
                (Some(t.id.clone()), p.cell, Some(p.state.as_str()))
            }
            None => (None, None, None),
        };
        others_now.push(json!({
            "seat": s,
            "task": task,
            "cell": cell,
            "done": n,
            "total": ts.len(),
            "state": state,
        }));
    }
    // what other seats moved since this seat last looked back
    let since = since_of(db, items, &main.id, seat)?.unwrap_or_default();
    let mut others_moved = Vec::new();
    for t in &all {
        if db.seats(&t.id, Role::Write)?.iter().any(|s| s == seat) {
            continue;
        }
        let stepped = db.steps_of(&t.id)?.iter().any(|s| s.at > since);
        let filed = stepped || db.tickets_of(&t.id)?.iter().any(|k| k.at > since);
        if filed {
            others_moved.push(t.id.clone());
        }
    }
    Ok(Reckoned {
        done_pct,
        others_now,
        others_moved,
    })
}

/// The next task `seat` writes under the same main item, with no step yet and not put aside
/// (test 9: the same seat, the same main item).
pub fn next_task(db: &FlowDb, item: &ItemRow, seat: &str) -> aib_store::Result<Option<String>> {
    let Some(tree) = db.tree(&item.project)? else {
        return Ok(None);
    };
    let main = main_of(&tree.items, item);
    let aside = db.aside_now()?;
    for t in tasks_under(&tree.items, &main.id) {
        let out = t.skip_at.is_some() || aside.contains(&t.id);
        if out || t.id == item.id || db.last_step(&t.id)?.is_some() {
            continue;
        }
        let writers = db.seats(&t.id, Role::Write)?;
        if writers.iter().any(|s| s == seat) {
            return Ok(Some(t.id.clone()));
        }
    }
    Ok(None)
}

/// The words of the fifth cell (做法 §3 提示): ids, cells and numbers only (R32). The letters
/// are made ready first and named `id@rev` (r4 M3, L2); an inbox not wired or not read says so
/// and the sheet is checked when it comes (R25).
pub fn prompt(
    db: &FlowDb,
    inbox: Option<&dyn Inbox>,
    item: &ItemRow,
    seat: &str,
) -> aib_store::Result<String> {
    let r = reckon(db, item, seat)?;
    let now: Vec<String> = r
        .others_now
        .iter()
        .map(|o| {
            let w = |k: &str| o[k].as_str().unwrap_or("-").to_owned();
            format!(
                "{} 在 {} 的 {} 格({}/{},{})",
                w("seat"),
                w("task"),
                w("cell"),
                o["done"],
                o["total"],
                w("state")
            )
        })
        .collect();
    let list = |v: &[String]| {
        if v.is_empty() {
            "無".to_owned()
        } else {
            v.join("、")
        }
    };
    let letters = match inbox.map(|i| unread(i, seat)) {
        Some(Ok(u)) => {
            let named: Vec<String> = u.iter().map(|l| format!("{}@{}", l.id, l.rev)).collect();
            format!("你還有 {} 則沒讀({})", u.len(), list(&named))
        }
        Some(Err(e)) => {
            tracing::warn!(error = %e, "dev-flow: the inbox not read for the lookback words");
            "收件匣讀不到,交單時 AIB 再核".to_owned()
        }
        None => "收件匣讀不到,交單時 AIB 再核".to_owned(),
    };
    Ok(format!(
        "{} 任務:回頭看,看完再領下一個任務。主項目 {}%;同專案的席:{};你上次回頭看以後動過的:{};\
         {}。交回頭看單 {SUBMIT}:每則訊息一行 {{id, rev, how}}",
        item.id,
        r.done_pct,
        list(&now),
        list(&r.others_moved),
        letters
    ))
}

// ---- the sheet ----

/// `dev_flow_lookback_submit`'s body; any other key is refused (R29), `done_pct` too (R33).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitBody {
    #[serde(rename = "type")]
    _kind: String,
    task: String,
    adjust: String,
    #[serde(default)]
    suggestions: Vec<String>,
    #[serde(default)]
    no_suggestions: bool,
    #[serde(default)]
    read: Vec<ReadLine>,
    summary: String,
    idem_key: String,
}

/// One line of `read`: a letter (`kind` `msg`, or not given) by its id and the rev the AI saw,
/// or a note of the person's (`kind` `note`, no `rev`: its words never change); and how the AI
/// handled it.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReadLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rev: Option<i64>,
    how: String,
}

/// A line of `read` that answers a note.
const NOTE: &str = "note";
/// A line of `read` that closes a letter; what a line with no `kind` is.
const MSG: &str = "msg";

impl ReadLine {
    fn is_note(&self) -> bool {
        self.kind.as_deref() == Some(NOTE)
    }

    /// A letter's line has a rev and a note's none.
    fn shape_ok(&self) -> bool {
        matches!(
            (self.kind.as_deref(), self.rev),
            (None | Some(MSG), Some(_)) | (Some(NOTE), None)
        )
    }
}

/// The body read as the sheet (a test's way to ask which keys it takes).
#[cfg(test)]
pub(crate) fn parsed(body: &Value) -> Result<(), Refused> {
    parse::<SubmitBody>(body, TAKES).map(drop)
}

/// The sheet's own words checked before the inbox is read: the 400 to give, or none.
fn words_refused(b: &SubmitBody, id: &str) -> Option<Said> {
    if b.adjust.trim().is_empty() {
        return Some(Err(bad(
            "adjust_empty",
            "adjust says what changed, or 不用改,因為 …",
        )));
    }
    let texts = [&b.adjust, &b.summary];
    if !texts.iter().all(|t| text_ok(t))
        || b.suggestions.len() > SUGGESTIONS_MAX
        || !b
            .suggestions
            .iter()
            .all(|s| !s.trim().is_empty() && text_ok(s))
    {
        return Some(Err(bad(
            "text_bad",
            "adjust, summary and each suggestion: at most 4000 characters, no control character",
        )));
    }
    if b.suggestions.is_empty() != b.no_suggestions {
        return Some(Err(bad(
            "suggestions_unclear",
            "suggestions, or no_suggestions true: one of the two",
        )));
    }
    if b.summary.trim().chars().count() < SUMMARY_MIN {
        return Some(Err(bad(
            "summary_short",
            "summary is at least 20 characters",
        )));
    }
    if !b.read.iter().all(|l| id_ok(&l.id)) {
        return Some(Err(bad("invalid_request", "each read id is an id")));
    }
    if !b.read.iter().all(ReadLine::shape_ok) {
        let msg = "a read line is a letter {id, rev, how} or a note {kind: note, id, how}";
        return Some(Err(bad("invalid_request", msg)));
    }
    // r4 M1: each how before anything is closed (with the revs, in the check of all)
    let bad_how = b.read.iter().find(|l| !how_ok(id, &l.how))?;
    let msg = "how is 1-200 characters, one line, no control character; nothing is closed";
    let more = json!({ "id": bad_how.id });
    Some(answer_with(
        StatusCode::BAD_REQUEST,
        "read_how_bad",
        msg,
        more,
    ))
}

/// An answer with its code and more fields.
fn answer_with(status: StatusCode, code: &str, message: &str, more: Value) -> Said {
    let mut v = json!({ "code": code, "message": message });
    if let (Some(o), Some(m)) = (v.as_object_mut(), more.as_object()) {
        o.extend(m.clone());
    }
    Ok(with_request_id(status, v))
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

/// A sheet as the API gives it.
pub fn lookback_json(l: &LookbackRow) -> Value {
    json!({
        "id": l.id,
        "task": l.task,
        "who": l.who,
        "status": l.status,
        "done_pct": l.done_pct,
        "others_now": json_of(&l.others_now_json),
        "others_moved": json_of(&l.others_moved_json),
        "unread_ids": json_of(&l.unread_ids_json),
        "adjust": l.adjust,
        "suggestions": json_of(&l.suggestions_json),
        "no_suggestions": l.no_suggestions,
        "read": json_of(&l.read_json),
        "closed_ids": json_of(&l.closed_ids_json),
        "failed_ids": json_of(&l.failed_ids_json),
        "summary": l.summary,
        "at": l.at,
    })
}

fn unavailable(what: &str) -> Refused {
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        format!("{what}; nothing is closed (see the log)"),
    )
}

/// The 回頭看單 from `seat` (its token's), `who` its key in `requests`.
pub(crate) fn submit_answer(
    cx: &Cx<'_>,
    seat: &str,
    who: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    let db = gate(cx.on, cx.opened.clone())?;
    let b: SubmitBody = parse(body, TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.task) {
        return Err(bad("invalid_request", "task is an id"));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    // answered before: that answer (a partial one too), and nothing is closed again (r4 L3)
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(idem_conflict());
        }
        return replayed(&first);
    }
    let item = item_of(&db, &b.task)?;
    let writers = db.seats(&item.id, Role::Write).map_err(read_failed)?;
    if !writers.iter().any(|w| w == seat) {
        return Err(Refused::new(
            StatusCode::FORBIDDEN,
            "not_assigned",
            "only the seat that writes this task looks back on it",
        ));
    }
    let cell = db
        .last_step(&item.id)
        .map_err(read_failed)?
        .map(|s| s.to_cell);
    if cell.as_deref() != Some(LOOKBACK) {
        let more = json!({ "cell": cell });
        let msg = "the task is not at the 回頭看 cell";
        return answer_with(StatusCode::CONFLICT, "not_at_step", msg, more);
    }
    if let Some(refused) = words_refused(&b, &fresh.id) {
        return refused;
    }
    let Some(inbox) = cx.steps.as_ref().and_then(|s| s.inbox()) else {
        return Err(unavailable("the inbox is not wired"));
    };
    let now = unread(&*inbox, seat).map_err(|e| {
        tracing::warn!(error = %e, "dev-flow: the inbox not read for a lookback");
        unavailable("the inbox could not be read")
    })?;
    // 3.3.3 (補 r4a, r5 L1): a note on this task the seat was not handed comes first; it goes
    // with this refusal, written as handed over where the answer leaves, not here
    let session = crate::dev_flow_notes::session_of(cx.store, seat);
    let unseen = db
        .notes_unseen(seat, session.as_deref(), &item.id)
        .map_err(read_failed)?;
    if !unseen.is_empty() {
        let more = json!({ "waiting": unseen.len() });
        let msg = "the person wrote a note on this task you were not handed yet: read the notes \
                   here, then hand in again; more may come";
        return answer_with(StatusCode::CONFLICT, NOTES_FIRST, msg, more);
    }
    let open = db
        .notes_unanswered(seat, &item.project)
        .map_err(read_failed)?;
    let (answers, letters): (Vec<&ReadLine>, Vec<&ReadLine>) =
        b.read.iter().partition(|l| l.is_note());
    let answered: HashSet<&str> = answers.iter().map(|l| l.id.as_str()).collect();
    let left: Vec<_> = open
        .iter()
        .filter(|n| !answered.contains(n.id.as_str()))
        .collect();
    let strange: Vec<&str> = answered
        .iter()
        .copied()
        .filter(|id| !open.iter().any(|n| n.id == *id))
        .collect();
    let notes_off = !left.is_empty() || !strange.is_empty() || answered.len() != answers.len();
    // the check of all, before anything is closed (r3 M1): the ids, then the revs
    let named: Vec<&str> = letters.iter().map(|l| l.id.as_str()).collect();
    let named_set: HashSet<&str> = named.iter().copied().collect();
    let now_of: HashMap<&str, &Letter> = now.iter().map(|l| (l.id.as_str(), l)).collect();
    let missing: Vec<Value> = now
        .iter()
        .filter(|l| !named_set.contains(l.id.as_str()))
        .map(|l| json!({ "id": l.id, "rev": l.rev }))
        .collect();
    let extra: Vec<&str> = named
        .iter()
        .copied()
        .filter(|id| !now_of.contains_key(id))
        .collect();
    let letters_off = !missing.is_empty() || !extra.is_empty() || named_set.len() != named.len();
    if letters_off || notes_off {
        let mut more = json!({ "missing": missing, "extra": extra });
        if notes_off {
            // with their words (r5 L2): an id alone is no note read; they were handed over
            // before, so this counts as no other time
            let (list, cut) = within(&left);
            more["missing_notes"] = json!(list);
            more["missing_notes_cut"] = json!(cut);
            more["extra_notes"] = json!(strange);
        }
        let msg = "read names every letter not read now and every note not answered, each once, \
                   and no other";
        return answer_with(StatusCode::BAD_REQUEST, "read_mismatch", msg, more);
    }
    let stale: Vec<Value> = letters
        .iter()
        .filter(|l| now_of.get(l.id.as_str()).map(|n| n.rev) != l.rev)
        .map(|l| json!({ "id": l.id, "rev": now_of.get(l.id.as_str()).map(|n| n.rev) }))
        .collect();
    if !stale.is_empty() {
        let more = json!({ "stale": stale });
        let msg = "a letter changed after it was read: read it again, nothing is closed";
        return answer_with(StatusCode::CONFLICT, "read_stale", msg, more);
    }
    let r = reckon(&db, &item, seat).map_err(read_failed)?;
    // each letter on its own, at the rev the AI gave (made read first when it is not yet), with
    // its own reason (r4 L1)
    let (mut closed, mut failed) = (Vec::new(), Vec::new());
    for l in &letters {
        let why = why_of(&fresh.id, l.how.trim());
        let shut = match (now_of.get(l.id.as_str()), l.rev) {
            (Some(n), Some(rev)) => close_rev(&*inbox, seat, n, rev),
            _ => Err("not open now".to_owned()),
        };
        match shut.and_then(|rev| inbox.close(seat, &l.id, rev, &why)) {
            Ok(()) => closed.push(l.id.clone()),
            Err(e) => {
                let id = &l.id;
                tracing::warn!(error = %e, id = %id, "dev-flow: a letter a lookback did not close");
                failed.push(l.id.clone());
            }
        }
    }
    let ok = failed.is_empty();
    let unread_ids: Vec<&str> = now.iter().map(|l| l.id.as_str()).collect();
    let row = LookbackRow {
        id: fresh.id.clone(),
        task: item.id.clone(),
        run: format!("{RUN_PREFIX}{}", item.id),
        who: seat.to_owned(),
        done_pct: r.done_pct,
        others_now_json: json!(r.others_now).to_string(),
        others_moved_json: json!(r.others_moved).to_string(),
        unread_ids_json: json!(unread_ids).to_string(),
        adjust: b.adjust.clone(),
        suggestions_json: json!(b.suggestions).to_string(),
        no_suggestions: b.no_suggestions,
        read_json: json!(b.read).to_string(),
        closed_ids_json: json!(closed).to_string(),
        failed_ids_json: json!(failed).to_string(),
        status: if ok { LOOKBACK_OK } else { LOOKBACK_PARTIAL }.to_owned(),
        summary: b.summary.clone(),
        at: fresh.now.clone(),
    };
    let (status, out) = if ok {
        let next = next_task(&db, &item, seat).map_err(read_failed)?;
        (
            StatusCode::OK,
            json!({ "lookback": lookback_json(&row), "next": next }),
        )
    } else {
        (
            StatusCode::CONFLICT,
            json!({
                "code": "read_partial",
                "message": "some letters were not closed (they changed meanwhile); hand in \
                            the ones left with a new idem_key",
                "closed": closed,
                "failed": failed,
                "lookback": lookback_json(&row),
            }),
        )
    };
    let kept = kept_text(status, &out);
    // the letters are closed before the sheet is written (afb95 r1 N2): a sheet not written
    // leaves in the log which ones it closed (ids only, R32)
    let unwritten = |why: &str| {
        let ids = closed.join(",");
        let id = &fresh.id;
        tracing::warn!(lookback = %id, closed = %ids, why, "dev-flow: a lookback not written");
    };
    let acks = answers.iter().map(|l| NoteAck {
        note: l.id.clone(),
        seat: seat.to_owned(),
        how: l.how.trim().to_owned(),
        lookback: fresh.id.clone(),
        at: fresh.now.clone(),
    });
    let wrote = match db.add_lookback(row, acks.collect(), key, move |_| kept) {
        Ok(w) => w,
        Err(e) => {
            unwritten("store");
            return Err(read_failed(e));
        }
    };
    match wrote {
        Wrote::New(row) => {
            journal_new(&db, cx.store, FlowTable::Lookbacks, &row.id);
            Ok(with_request_id(status, out))
        }
        Wrote::Replayed(first) => {
            unwritten("replayed");
            replayed(&first)
        }
        Wrote::Conflict => {
            unwritten("idem_conflict");
            Err(idem_conflict())
        }
        Wrote::Refused(_) => {
            unwritten("refused");
            Err(not_finished())
        }
    }
}

/// `GET /api/v1/dev-flow/items/{id}/lookbacks`: the task's sheets, `partial` and `ok`.
pub(crate) fn lookbacks_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    item_of(&db, id)?;
    let rows = db.lookbacks_of(id).map_err(read_failed)?;
    let all: Vec<Value> = rows.iter().map(lookback_json).collect();
    Ok((StatusCode::OK, json!({ "lookbacks": all })))
}
