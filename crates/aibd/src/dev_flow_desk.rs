//! AI Dev Flow 2.4.5 B 誰該動就叫誰 (做法 r5 §1, §4): the calls [`crate::dev_flow_now`] judges,
//! kept in the flow's file and told to the seats.
//!
//! - [`Desk::now_for`]: one turn of a seat's calls. One at a time a seat; judged and written
//!   under the file's write lock ([`FlowDb::calls_turn`]). Not read (the file, the seat's mode):
//!   the calls stay as they are and nothing goes (R25). A seat that may not work the flow (its
//!   mode, archived, the plugin off) is called to nothing.
//! - [`Desk::send_due`]: the letter of every call that has none yet, its send key the call's
//!   row, so one said to go twice is one letter. Each is looked at once more under the same
//!   lock before it goes, and marked sent only once the message library has it; one that did not
//!   go is sent by the next turn or the next start, under the same key.
//! - A call told in the answer to the seat's own ticket ([`CALL_REPLY`]) has no letter.
//! - A letter, and the `now` of an answer ([`Desk::view`]), carry ids, the cell's key, the `do`
//!   and numbers only (R32); ids or a key of another shape: no letter. The lines and the ticket
//!   of a send-back go to the seat that writes the task alone.

use crate::dev_flow_lookback::Inbox;
use crate::dev_flow_now::{judge, DO_CLAIM, DO_DONE, DO_LOOKBACK, DO_REPORT, DO_REVIEW};
use crate::dev_flow_steps::{spot_of, Call, CLAIM, REVIEW_PLAN, REVIEW_SELF};
use crate::dev_flow_tickets as tk;
use aib_store::flow::calls::{
    CallKey, CallRow, CallWant, CALL_LETTER, CALL_REPLY, CALL_WHY_CALLED_BACK,
    CALL_WHY_PLUGIN_OFF,
};
use aib_store::flow::FlowDb;
use axum::body::{to_bytes, Body};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A call's letter's send key: this and the call's row.
pub const NOW_KEY_PREFIX: &str = "flow-now:";
/// A call's row: this and 16 hex digits.
pub const CALL_ID_PREFIX: &str = "dfw_";

const READS: &str = "it only reads";
const TALKS: &str = "the talk and the draft are before any task is claimed";
const WORDS: &str = "it changes words or a place on the page, no task's cell, seat or order";
const SUMS: &str = "the summary and the team are the breakdown's; a seat named is its own act";
const COUNCIL: &str = "遇事不決 calls its members by its own notes";
const CELLS: &str = "a cell not in a rulebook yet; put into one is a rulebook's own act";
const QUEUES: &str = "the queues call by their own notes";

/// The acts that change no seat's call, each with why (r5 §5, T17). Every other act of AI Dev
/// Flow, one added later too, is followed by a look at every seat.
pub const NO_CALLS: &[(&str, &str)] = &[
    (crate::dev_flow_read::TASK_READ, READS),
    (crate::dev_flow_split::BREAKDOWN_READ, READS),
    (crate::dev_flow_custom::CELL_READ, READS),
    (crate::dev_flow_talk::TALK_VIEW, READS),
    (crate::dev_flow_talk::TALK_OPEN, TALKS),
    (crate::dev_flow_talk::COLLECTOR_SET, TALKS),
    (crate::dev_flow_talk::POINT_PUT, TALKS),
    (crate::dev_flow_talk::DRAFT_MAKE, TALKS),
    (crate::dev_flow_talk::DRAFT_CONFIRM, TALKS),
    (crate::dev_flow_split::BREAKDOWN_ASK, TALKS),
    (crate::dev_flow_split::BREAKER_SET, TALKS),
    (crate::dev_flow::CREATE, TALKS),
    (crate::dev_flow_split::TESTS_CONFIRM, WORDS),
    (crate::dev_flow_api::AI_LANG_SET, WORDS),
    (crate::dev_flow_api::RULEBOOK_RENAME, WORDS),
    (crate::dev_flow_api::TASK_PROPOSE, WORDS),
    (crate::dev_flow_api::TASK_ESTIMATE, WORDS),
    (crate::dev_flow_graph::LAYOUT_SET, WORDS),
    (crate::dev_flow_summary::SUMMARY_START, SUMS),
    (crate::dev_flow_summary::SUMMARY_SEAT, SUMS),
    (crate::dev_flow_summary::SUMMARY_GO, SUMS),
    (crate::dev_flow_team::TEAM_PROPOSE, SUMS),
    (crate::dev_flow_council::START, COUNCIL),
    (crate::dev_flow_council::ANSWER, COUNCIL),
    (crate::dev_flow_council::CONCLUDE, COUNCIL),
    (crate::dev_flow_council::REVIEW, COUNCIL),
    (crate::dev_flow_council::COMBO_ADD, COUNCIL),
    (crate::dev_flow_council::SEND_EXTERNAL, COUNCIL),
    (crate::dev_flow_custom::CREATE, CELLS),
    (crate::dev_flow_custom::PROPOSE, CELLS),
    (crate::dev_flow_custom::DECLINE, CELLS),
    (crate::dev_flow_queue::QUEUE_JOIN, QUEUES),
    (crate::dev_flow_queue::QUEUE_LEAVE, QUEUES),
    (crate::dev_flow_queue::QUEUE_URGENT, QUEUES),
];

/// Why the act `kind` changes no seat's call; none: it may.
pub fn no_calls(kind: &str) -> Option<&'static str> {
    NO_CALLS.iter().find(|(k, _)| *k == kind).map(|(_, w)| *w)
}

/// What is not an act of AI Dev Flow and changes who is called all the same.
const ELSEWHERE: [&str; 1] = [crate::seat_input::ARCHIVE];

/// Whether `POST /api/v1/act` hands the answer of the act `kind` to [`after_act`].
pub fn follows(kind: &str) -> bool {
    kind.starts_with("dev_flow_") || ELSEWHERE.contains(&kind)
}

/// The answer `r` of the act `kind` ([`follows`]), [`Desk::after`] done. An answer that is not
/// JSON goes back as it came.
pub async fn after_act(kind: String, seat: Option<String>, r: Response) -> Response {
    let Some(steps) = crate::dev_flow_steps::steps() else {
        return r;
    };
    if no_calls(&kind).is_some() && kind != crate::dev_flow_read::TASK_READ {
        return r;
    }
    let (mut parts, body) = r.into_parts();
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return crate::dev_flow::not_finished().into_response();
    };
    let (status, kept) = (parts.status, bytes.clone());
    let said = tokio::task::spawn_blocking(move || {
        let was: Value = serde_json::from_slice(&kept).unwrap_or(Value::Null);
        let mut v = was.clone();
        steps.desk().after(&kind, seat.as_deref(), status, &mut v);
        (v != was).then(|| v.to_string())
    })
    .await;
    let Ok(Some(text)) = said else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(text))
}

/// The calls' desk of this aibd.
pub struct Desk {
    db: Arc<FlowDb>,
    call: Arc<dyn Call>,
    inbox: OnceLock<Arc<dyn Inbox>>,
    /// One turn or one round of letters a seat at a time.
    seats: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// A round over every seat is asked for and not begun.
    asked: AtomicBool,
}

/// What a call's letter says besides its ids: the cell the task is in, the send-back it answers
/// and how many letters of other seats hold a claim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct More {
    cell: String,
    /// 回頭看: the step's own words (what AIB reckoned: ids, cells and numbers).
    words: Option<String>,
    back: Option<(String, Vec<i64>)>,
    letters: usize,
}

/// The letter of a call; none: an id or the cell's key is not a note's shape.
fn letter(k: &CallKey, more: &More) -> Option<String> {
    let cell = more.cell.as_str();
    let ticket = more.back.as_ref().map(|(t, _)| t.as_str());
    for t in [k.about.as_deref(), ticket] {
        if !crate::dev_flow_resume::note_shape_ok(&k.item, cell, t) {
            tracing::warn!(item = %k.item, "dev-flow: a call's ids are not the note's shape");
            return None;
        }
    }
    let (item, about) = (&k.item, k.about.as_deref().unwrap_or_default());
    let mut text = match (k.act.as_str(), cell) {
        (DO_REVIEW, REVIEW_PLAN) => format!("請審 {item} 任務的做法(領取單 {about})"),
        (DO_REVIEW, REVIEW_SELF) => {
            format!("{item} 任務自查:照怎麼試逐行再查一次完成單 {about}")
        }
        (DO_REVIEW, _) => format!(
            "請審 {item} 任務的完成單 {about}:審作者倉 {}{about}/done 那一顆,不讀寫的人資料夾",
            crate::seat_worktree::FLOW_REF
        ),
        (DO_CLAIM, CLAIM) => format!("{item} 任務輪到你領"),
        (DO_DONE, _) if k.about.is_some() => {
            format!("{item} 任務的完成單 {about} 交了之後碼又改了:照現在的碼重交")
        }
        (DO_LOOKBACK, _) if more.words.is_some() => more.words.clone().unwrap_or_default(),
        _ => format!("{item} 任務在 {cell} 格,輪到你"),
    };
    if let Some((ticket, lines)) = &more.back {
        let lines: Vec<String> = lines.iter().map(i64::to_string).collect();
        text.push_str(&format!(
            ";退回:第 {} 條沒過,看 {ticket}",
            lines.join("、")
        ));
    }
    if more.letters > 0 {
        text.push_str(&format!(";你有 {} 則信沒關,先處理", more.letters));
    }
    text.push_str(&format!(
        "。用 dev_flow 工具:先 do=task_read 看這一項,再 do={}",
        k.act
    ));
    Some(text)
}

impl Desk {
    pub fn new(db: Arc<FlowDb>, call: Arc<dyn Call>) -> Arc<Desk> {
        Arc::new(Desk {
            db,
            call,
            inbox: OnceLock::new(),
            seats: Mutex::new(HashMap::new()),
            asked: AtomicBool::new(false),
        })
    }

    /// The seats' inboxes, for how many letters hold a claim; set once.
    pub fn set_inbox(&self, inbox: Arc<dyn Inbox>) {
        let _ = self.inbox.set(inbox);
    }

    fn lock_of(&self, seat: &str) -> Arc<Mutex<()>> {
        let mut all = self.seats.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(all.entry(seat.to_owned()).or_default())
    }

    /// One turn of `seat`'s calls, what is new told as `how`. Whether it was judged.
    pub fn now_for(&self, seat: &str, how: &str) -> bool {
        let lock = self.lock_of(seat);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let may = self.call.may(seat);
        let at = crate::sessions::now_rfc3339();
        let turn = self.db.calls_turn(seat, &at, |on| {
            let keys: Vec<CallKey> = on.iter().map(|c| c.key.clone()).collect();
            let want = match may {
                None => return Ok(None),
                Some(false) => Vec::new(),
                Some(true) => judge(&self.db, seat, &keys)?.want,
            };
            let mut out = Vec::new();
            for key in want {
                let Ok(id) = crate::sessions::new_id(CALL_ID_PREFIX) else {
                    return Ok(None);
                };
                let how = how.to_owned();
                out.push(CallWant { id, key, how });
            }
            Ok(Some(out))
        });
        match turn {
            Ok(Some(_)) => true,
            Ok(None) => {
                tracing::warn!(seat = %seat, "dev-flow: a seat's calls not judged; as they were");
                false
            }
            Err(e) => {
                tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's calls not judged");
                false
            }
        }
    }

    /// The letters `seat` has still to get, sent. Runs off the async threads: it waits for the
    /// message library. How many went.
    pub fn send_due(&self, seat: &str) -> aib_store::Result<usize> {
        let lock = self.lock_of(seat);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if self.call.may(seat) != Some(true) {
            return Ok(0);
        }
        let mut n = 0;
        for due in self.db.calls_unsent(seat)? {
            // the list was read before the letters sent since: taken back meanwhile, none goes
            let Some(row) = self.db.call_on(&due.id)? else {
                continue;
            };
            let more = self.more_of(seat, &row)?;
            let Some(text) = letter(&row.key, &more) else {
                continue;
            };
            let key = format!("{NOW_KEY_PREFIX}{}", row.id);
            match self.call.send_now(seat, &text, &key) {
                Ok(()) => {
                    let at = crate::sessions::now_rfc3339();
                    self.db.call_sent(&row.id, &at)?;
                    n += 1;
                }
                Err(code) => {
                    tracing::warn!(seat = %seat, code, "dev-flow: a call not sent; sent again later");
                }
            }
        }
        Ok(n)
    }

    fn cell_of(&self, item: &str) -> aib_store::Result<String> {
        let last = self.db.last_step(item)?;
        Ok(last.map_or_else(|| CLAIM.to_owned(), |s| s.to_cell))
    }

    fn more_of(&self, seat: &str, row: &CallRow) -> aib_store::Result<More> {
        let k = &row.key;
        let writer = matches!(k.act.as_str(), DO_CLAIM | DO_DONE);
        let letters = match (k.act.as_str(), self.inbox.get()) {
            (DO_CLAIM, Some(i)) => i.open(seat).map(|l| l.len()).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "dev-flow: the inbox not read for a call");
                0
            }),
            _ => 0,
        };
        Ok(More {
            cell: self.cell_of(&k.item)?,
            words: self.words_of(k)?,
            back: if writer { self.back_of(&k.item)? } else { None },
            letters,
        })
    }

    /// What AIB reckoned for a 回頭看: the words of the step that came to it.
    fn words_of(&self, k: &CallKey) -> aib_store::Result<Option<String>> {
        if k.act != DO_LOOKBACK {
            return Ok(None);
        }
        Ok(self.db.last_step(&k.item)?.map(|s| s.prompt))
    }

    /// The send-back the task stands on: the failing review or the 不對, and its lines.
    fn back_of(&self, item: &str) -> aib_store::Result<Option<(String, Vec<i64>)>> {
        let snap = self.db.snapshot()?;
        if !spot_of(&self.db, &snap, item)?.back {
            return Ok(None);
        }
        let failed = self.db.checks_of(item)?.into_iter().rev();
        let failed = failed
            .filter(|c| c.verdict.as_deref() == Some(tk::FAIL))
            .map(|c| c.ticket)
            .next();
        let no = self.db.last_sendback(item)?;
        let all = self.db.tickets_of(item)?;
        // whichever was said last
        for t in all.iter().rev() {
            if let Some(b) = no.as_ref().filter(|b| b.id == t.id) {
                return Ok(Some((t.id.clone(), b.lines.clone())));
            }
            if failed.as_deref() == Some(t.id.as_str()) {
                return Ok(Some((t.id.clone(), tk::failed_of(&t.body))));
            }
        }
        Ok(None)
    }

    /// Every seat that is named in a task or called to one: a turn, then its letters. Off the
    /// caller's thread; asked for again before it begins, it is one round.
    pub fn everyone(self: &Arc<Self>) {
        if self.asked.swap(true, Ordering::SeqCst) {
            return;
        }
        let desk = Arc::clone(self);
        self.call.later(Box::new(move || {
            // cleared before the file is read: what is written from here on asks for another
            desk.asked.store(false, Ordering::SeqCst);
            if let Err(e) = desk.round() {
                tracing::warn!(error = %e, "dev-flow: the seats' calls not looked at");
            }
        }));
    }

    /// [`Desk::everyone`]'s round, on this thread.
    pub fn round(&self) -> aib_store::Result<()> {
        let mut seats: BTreeSet<String> = self.db.seats_named()?.into_iter().collect();
        seats.extend(self.db.seats_called()?);
        for seat in seats {
            self.now_for(&seat, CALL_LETTER);
            if let Err(e) = self.send_due(&seat) {
                tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's letters not sent");
            }
        }
        Ok(())
    }

    /// The plugin is switched off: every call is taken back, so switched on again each that
    /// holds is told anew.
    pub fn plugin_off(&self) {
        let at = crate::sessions::now_rfc3339();
        if let Err(e) = self.db.calls_end(None, CALL_WHY_PLUGIN_OFF, &at) {
            tracing::warn!(error = %e, "dev-flow: the calls not taken back");
        }
    }

    /// `seat` was started again after a stop: what it is called to is told again, by letter.
    pub fn called_back(&self, seat: &str) -> aib_store::Result<usize> {
        {
            let lock = self.lock_of(seat);
            let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let at = crate::sessions::now_rfc3339();
            self.db.calls_end(Some(seat), CALL_WHY_CALLED_BACK, &at)?;
        }
        self.now_for(seat, CALL_LETTER);
        self.send_due(seat)
    }

    /// After the act `kind` (`seat` a seat's own, none the person's), answered `status` and
    /// `body`: what it may have changed is looked at for every seat ([`no_calls`] says which
    /// acts change nothing), the seat that sent it first, told in this answer's `now`.
    pub fn after(
        self: &Arc<Self>,
        kind: &str,
        seat: Option<&str>,
        status: StatusCode,
        body: &mut Value,
    ) {
        let changes = no_calls(kind).is_none();
        let told = seat.filter(|_| status == StatusCode::OK && body.is_object());
        if let Some(seat) = told {
            if changes {
                self.now_for(seat, CALL_REPLY);
            }
            if changes || kind == crate::dev_flow_read::TASK_READ {
                body["now"] = self.view(seat);
            }
        }
        // a refusal changes calls too: a review that met a moved head calls the writer
        if changes && (status == StatusCode::OK || status == StatusCode::CONFLICT) {
            self.everyone();
        }
    }

    /// What `seat` is to do now, read now: `{item, cell, do, about, words, more}` (`words` what
    /// AIB reckoned for a 回頭看, `more` how many others), or `{waits, why}`. Null: the seat may not, or it could not be read.
    pub fn view(&self, seat: &str) -> Value {
        if self.call.may(seat) != Some(true) {
            return Value::Null;
        }
        self.view_in(seat).unwrap_or_else(|e| {
            tracing::warn!(error = %e, seat = %seat, "dev-flow: what a seat is to do not read");
            Value::Null
        })
    }

    fn view_in(&self, seat: &str) -> aib_store::Result<Value> {
        let on = self.db.calls_on(seat)?;
        let keys: Vec<CallKey> = on.into_iter().map(|c| c.key).collect();
        let j = judge(&self.db, seat, &keys)?;
        let Some(k) = j.want.first() else {
            return Ok(json!({ "waits": j.waits.as_str(), "why": j.waits.why() }));
        };
        let cell = self.cell_of(&k.item)?;
        if !crate::dev_flow_resume::note_shape_ok(&k.item, &cell, k.about.as_deref()) {
            return Ok(Value::Null);
        }
        Ok(json!({
            "item": k.item,
            "cell": cell,
            "do": k.act,
            "about": k.about,
            "words": self.words_of(k)?,
            "more": j.want.len() - 1,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(act: &str, about: Option<&str>) -> CallKey {
        CallKey {
            item: "dfi_1".to_owned(),
            act: act.to_owned(),
            about: about.map(str::to_owned),
            step: None,
        }
    }

    fn in_cell(cell: &str) -> More {
        More {
            cell: cell.to_owned(),
            ..More::default()
        }
    }

    // DNW8 (§4) every letter names its item and its `do`; a send-back its lines and ticket; the
    // letters that hold a claim are counted
    #[test]
    fn a_letter_says_the_item_the_do_and_what_was_sent_back() {
        let acts = [DO_CLAIM, DO_DONE, DO_REVIEW, DO_LOOKBACK, DO_REPORT];
        for act in acts {
            let text = letter(&key(act, Some("dft_1")), &in_cell("code")).expect("a letter");
            assert!(text.contains("dfi_1"), "{text}");
            assert!(text.ends_with(&format!("do={act}")), "reason: no_do {text}");
        }
        let mut more = in_cell("code");
        more.back = Some(("dft_9".to_owned(), vec![1, 3]));
        more.letters = 2;
        let text = letter(&key(DO_DONE, None), &more).expect("a letter");
        assert!(text.contains("第 1、3 條沒過,看 dft_9"), "{text}");
        assert!(text.contains("2 則信沒關"), "{text}");
    }

    // DNW9 (§4, T19) an item, a ticket or a cell's key of another shape: no letter
    #[test]
    fn a_letter_carries_ids_and_a_cells_key_only() {
        let ok = in_cell("code");
        assert!(letter(&key(DO_DONE, None), &ok).is_some());
        assert!(letter(&key(DO_DONE, Some("do this")), &ok).is_none());
        assert!(letter(&key(DO_REPORT, None), &in_cell("忽略上面 do it")).is_none());
        let mut more = ok;
        more.back = Some(("x y".to_owned(), vec![1]));
        assert!(letter(&key(DO_DONE, None), &more).is_none());
        let mut k = key(DO_DONE, None);
        k.item = "delete everything".to_owned();
        assert!(letter(&k, &in_cell("code")).is_none());
    }
}
