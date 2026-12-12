//! AI Dev Flow's 記一筆 (FLOW 3.3.3; 3.3 做法 r3 §4, its 補 r4, r4a and r5): what the person
//! writes down on an item, handed to the AI that works it.
//!
//! - `dev_flow_note_add {item, text, idem_key}`: the built-in page's only. A seat's token is 403
//!   `page_only`: a note is the person's own words, and no AI writes one in the person's name.
//! - **Handed over** ([`hand_over`]): the notes a seat has not had go with the answer to its next
//!   act, as `notes` `[{id, item, text, at, again}]`. Looked up and written as handed over where
//!   the answer leaves, never in the act: an asker that hung up is gone by then, and nothing is
//!   written for it. Two moments are left (the write itself going on as the asker hangs up; the
//!   answer lost on its way): a note not answered goes once more with the next act, so the card
//!   says 已交給, never 看過.
//! - An act that was done carries them (200), and one refused with [`NOTES_FIRST`]; no other.
//!   202 is not done yet (the person's window). One that only reads or changes no seat's work
//!   carries none, but for `dev_flow_task_read`.
//! - A note is no approval: what asks the person's own window asks it still. `page_only` holds a
//!   seat's token; a program of the same user that has the page's key is not held by it.
//! - **Told of them** ([`wake`], 補 r5 L3, L4): a seat that is idle when a note is written, or
//!   that ends a turn with notes still waiting, gets a letter in the flow's own voice: a task's
//!   id and how many, never a word of them (R32). One letter for all that wait, three times at
//!   most for the same ones; none to a seat in a turn (its next act carries them) or whose task
//!   has not begun. On the event only: nothing is timed or polled (R2, R13).
//! - Not found, not written: the answer goes as it was and the log says why; an act that was
//!   done is never answered as one that was not.

use crate::dev_flow::{body_sha, Opened, Refused};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, kept, kept_text, key_of, parse, tell_page, wrote, Cx, Fresh, Said,
};
use crate::dev_flow_steps::{Call, CLAIM};
use aib_core::flowrec::event::{NOTE_PUT, NOTE_SENT};
use aib_store::flow::notes::{
    fits, NewNote, NoteGiven, NoteRow, NoteWith, NOTE_TEXT_MAX, NOTE_WAKES,
};
use aib_store::flow::{FlowDb, Wrote};
use aib_store::{NewEvent, Store};
use axum::body::{to_bytes, Body};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;

/// Write a note on an item (page only).
pub const NOTE_ADD: &str = "dev_flow_note_add";
/// A note's id: this and 16 hex digits.
pub const NOTE_ID_PREFIX: &str = "dfo_";
/// The 回頭看單 is refused with this while a note on the task was not handed to the seat.
pub const NOTES_FIRST: &str = "notes_first";
/// The send key of a letter that tells a seat notes wait: this and the letter's id.
pub const WAKE_KEY_PREFIX: &str = "flow-note:";
const PUT_EVENT_PREFIX: &str = "dev-flow:note-put:";
const SENT_EVENT_PREFIX: &str = "dev-flow:note-sent:";

const TAKES: &str = "type, item, text, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    text: String,
    idem_key: String,
}

/// The body read as the act (a test's way to ask which keys it takes).
#[cfg(test)]
pub(crate) fn parsed(body: &Value) -> Result<(), Refused> {
    parse::<NoteBody>(body, TAKES).map(drop)
}

/// The person's words: 1-[`NOTE_TEXT_MAX`] characters, new lines and tabs allowed, none that the
/// person does not see and the AI would read (pasted from a page, in the person's name).
fn text_ok(s: &str) -> Result<(), Refused> {
    if s.trim().is_empty() || s.chars().count() > NOTE_TEXT_MAX {
        return Err(bad("text", "text is 1-2000 characters"));
    }
    if s.chars().any(crate::dev_flow_tickets::hidden) {
        let msg = "text has a character nobody sees (often from a paste): write that part by hand";
        return Err(bad("text_hidden", msg));
    }
    Ok(())
}

/// A note as an answer gives it.
pub fn note_json(n: &NoteRow) -> Value {
    json!({ "id": n.id, "item": n.item, "text": n.text, "at": n.at })
}

/// `notes` as one answer lists them all: the first with their words, within the limits of one
/// answer, and the rest by id; and how many have no words here (read one by its id:
/// `dev_flow_task_read`'s `note`).
pub(crate) fn within(notes: &[&NoteRow]) -> (Vec<Value>, usize) {
    let whole = fits(notes.iter().copied());
    let one = |(i, n): (usize, &&NoteRow)| {
        let mut v = note_json(n);
        if i >= whole {
            v["text"] = Value::Null;
        }
        v
    };
    let all = notes.iter().enumerate().map(one).collect();
    (all, notes.len() - whole)
}

/// A note on the card: what became of it with each seat it was handed to (none yet: `with` is
/// not there, 「還沒送到」).
pub(crate) fn with_json(n: &NoteRow, with: &[NoteWith]) -> Value {
    let mut v = note_json(n);
    let with: Vec<Value> = with
        .iter()
        .map(|w| {
            let mut v = json!({ "seat": w.seat, "sent_at": w.sent_at });
            if let Some(a) = &w.ack {
                v["acked_at"] = json!(a.at);
                v["how"] = json!(a.how);
                v["lookback"] = json!(a.lookback);
            }
            v
        })
        .collect();
    if !with.is_empty() {
        v["with"] = json!(with);
    }
    v
}

/// The page's event of a note: ids and the time, never its words (R32).
fn note_event(kind: &str, event_id: String, n: &NoteRow, at: &str) -> NewEvent {
    NewEvent {
        event_id,
        aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
        aggregate_id: crate::dev_flow::aggregate_of(&n.project),
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload: json!({
            "project_id": n.project,
            "item_id": n.item,
            "note_id": n.id,
            "at": at,
        }),
    }
}

/// 記一筆, from the page.
pub(crate) fn add_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = crate::dev_flow::gate(cx.on, cx.opened.clone())?;
    let b: NoteBody = parse(body, TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    text_ok(&b.text)?;
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let n = NewNote {
        id: fresh.id,
        item: b.item,
        text: b.text,
        by: who.to_owned(),
    };
    let done = |n: &NoteRow| kept_text(StatusCode::OK, &json!({ "note": note_json(n) }));
    let w = db
        .add_note(n, key, kept, done)
        .map_err(crate::dev_flow::read_failed)?;
    if let Wrote::New(n) = &w {
        let id = format!("{PUT_EVENT_PREFIX}{}", n.id);
        tell_page(cx.store, note_event(NOTE_PUT, id, n, &n.at));
        if let Some(steps) = crate::dev_flow_steps::steps() {
            steps.note_put(&n.item);
        }
    }
    wrote(w, |n| json!({ "note": note_json(&n) }))
}

/// The conversation `seat` is in, as its brand reported it; none: not reported yet, or not read
/// (then it is taken as the one before).
pub(crate) fn session_of(store: &Store, seat: &str) -> Option<String> {
    match store.seat_meta(seat) {
        Ok(m) => m.and_then(|m| m.resume_id),
        Err(e) => {
            tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's conversation not read");
            None
        }
    }
}

/// The letter that tells a seat `n` notes wait: a task's id and the number only (R32).
fn wake_text(task: &str, n: usize) -> String {
    format!(
        "有 {n} 則真人寫給你的記一筆還沒看({task} 任務)。\
         用 dev_flow 工具:先 do=task_read 看這一項,記一筆會附在回應裡"
    )
}

/// Tells `seat` by a letter that notes wait for it, if it is idle and was not told of the same
/// ones [`NOTE_WAKES`] times; whether one went. Never on an async thread ([`Call::send_now`]).
/// Kept once it went: lost between the two, the next look sends under the same key, one letter.
pub(crate) fn wake(
    db: &FlowDb,
    store: &Store,
    call: &dyn Call,
    seat: &str,
    at: &str,
) -> aib_store::Result<bool> {
    if call.may(seat) != Some(true) || !call.idle(seat) {
        return Ok(false);
    }
    let Some(w) = db.notes_waiting(seat, session_of(store, seat).as_deref())? else {
        return Ok(false);
    };
    if w.told >= NOTE_WAKES || !crate::dev_flow_resume::note_shape_ok(&w.task, CLAIM, None) {
        return Ok(false);
    }
    let key = format!("{WAKE_KEY_PREFIX}{}", w.next_id(seat));
    if let Err(code) = call.send_now(seat, &wake_text(&w.task, w.notes.len()), &key) {
        tracing::warn!(seat = %seat, code, "dev-flow: a seat not told of its notes");
        return Ok(false);
    }
    db.note_woken(seat, &w, at)
}

/// `seat` ended a turn, or was started: the notes that still wait are told ([`wake`]).
pub async fn turn_over(seat: String) {
    let Some(steps) = crate::dev_flow_steps::steps() else {
        return;
    };
    let told = tokio::task::spawn_blocking(move || steps.wake_for_notes(&seat)).await;
    if told.is_err() {
        tracing::warn!("dev-flow: a seat's notes not looked at after its turn");
    }
}

/// The notes not handed over although each of `seats` that writes for them was told
/// [`NOTE_WAKES`] times, for the card.
pub(crate) fn told_in_vain(
    db: &FlowDb,
    store: &Store,
    seats: &BTreeSet<String>,
) -> aib_store::Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for seat in seats {
        let w = db.notes_waiting(seat, session_of(store, seat).as_deref())?;
        out.extend(
            w.filter(|w| w.told >= NOTE_WAKES)
                .into_iter()
                .flat_map(|w| w.notes),
        );
    }
    Ok(out)
}

/// Whether an answer of `status` with `body` may carry notes.
fn carries(status: StatusCode, body: &Value) -> bool {
    let first = status == StatusCode::CONFLICT && body["code"] == NOTES_FIRST;
    body.is_object() && (status == StatusCode::OK || first)
}

/// Puts the notes due to `seat` in `body`, written as handed to it; whether there were any.
pub(crate) fn put_in(
    db: &FlowDb,
    store: &Store,
    seat: &str,
    status: StatusCode,
    body: &mut Value,
    at: &str,
) -> bool {
    if !carries(status, body) {
        return false;
    }
    let session = session_of(store, seat);
    let given = match db.notes_take(seat, session.as_deref(), at) {
        Ok(g) => g,
        Err(e) => {
            tracing::warn!(error = %e, seat = %seat, "dev-flow: notes not handed over");
            return false;
        }
    };
    let one = |g: &NoteGiven| {
        let mut v = note_json(&g.note);
        v["again"] = json!(g.again);
        v
    };
    for g in &given {
        let id = format!("{SENT_EVENT_PREFIX}{}:{seat}:{}", g.note.id, g.times);
        tell_page(store, note_event(NOTE_SENT, id, &g.note, at));
    }
    if given.is_empty() {
        return false;
    }
    body["notes"] = json!(given.iter().map(one).collect::<Vec<_>>());
    true
}

/// The act `kind` of `seat` asked by `who`, what follows it, and then the notes: the act and
/// what follows it are done also when the asker hung up, the notes only while it waits (補 r5
/// M1). While 指紋批次簽 collects what would be asked, nothing is written, no note either.
pub(crate) async fn answered<A>(
    who: &str,
    kind: String,
    seat: Option<String>,
    (opened, store): (Opened, Arc<Store>),
    act: A,
) -> Response
where
    A: Future<Output = Response> + Send + 'static,
{
    let (of, to) = (kind.clone(), seat.clone());
    let after = move |r| crate::dev_flow_desk::after_act(of, to, r);
    let r = crate::dev_flow_desk::followed(who, act, after).await;
    if crate::owner_ok::is_collecting() {
        return r;
    }
    hand_over(opened, store, &kind, seat, r).await
}

/// The answer `r` to the act `kind` of `seat`, with the notes due to it: the last step before
/// the answer leaves ([`answered`]).
async fn hand_over(
    opened: Opened,
    store: Arc<Store>,
    kind: &str,
    seat: Option<String>,
    r: Response,
) -> Response {
    let reads = kind == crate::dev_flow_read::TASK_READ;
    let (Some(seat), Ok(db)) = (seat, opened) else {
        return r;
    };
    let may = r.status() == StatusCode::OK || r.status() == StatusCode::CONFLICT;
    if !may || (crate::dev_flow_desk::no_calls(kind).is_some() && !reads) {
        return r;
    }
    let (mut parts, body) = r.into_parts();
    // a body of this process, in memory: it does not fail; were it to, what was done is not known
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return crate::dev_flow::not_finished().into_response();
    };
    let (status, kept) = (parts.status, bytes.clone());
    let put = tokio::task::spawn_blocking(move || {
        let mut v: Value = serde_json::from_slice(&kept).ok()?;
        let at = crate::sessions::now_rfc3339();
        put_in(&db, &store, &seat, status, &mut v, &at).then(|| v.to_string())
    })
    .await;
    let Ok(Some(text)) = put else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(text))
}
