//! AI Dev Flow 2.4.5 B 誰該動就叫誰 (做法 r5 §1, §4): the calls [`crate::dev_flow_now`] judges,
//! kept in the flow's file and told to the seats.
//!
//! - [`Desk::now_for`]: one turn of a seat's calls. One at a time a seat; judged and written
//!   under the file's write lock ([`FlowDb::calls_turn`]). Not read (the file, the seat's mode):
//!   the calls stay as they are and nothing goes (R25). A seat that may not work the flow (its
//!   mode, archived, the plugin off) is called to nothing.
//! - [`Desk::tell`]: the letter of every call that has none yet, its send key the call's
//!   row, so one said to go twice is one letter. Each is looked at once more under the same
//!   lock before it goes, and marked sent only once the message library has it; one that was not
//!   written there is sent by the next turn or the next start, under the same key. One that is
//!   there and could not be given to the seat did not go ([`Letter::Failed`]): another goes under
//!   a key of its own, once by itself ([`TRIES_BY_ITSELF`]), then when the person says so.
//! - What lay while the plugin was off, or in a project nothing moved in for [`OLD_AFTER_MS`],
//!   is not sent by itself: 等你 says who waits, and the person's 再叫一次 sends it.
//! - A call told in the answer to the seat's own ticket ([`CALL_REPLY`]) has no letter; only the
//!   one that answer says (18992 碼 M3), the others of the same turn get theirs.
//! - A letter, and the `now` of an answer ([`Desk::view`]), carry ids, the cell's key, the `do`
//!   and numbers only (R32); ids or a key of another shape: no letter. The lines and the ticket
//!   of a send-back go to the seat that writes the task alone.

use crate::dev_flow_lookback::Inbox;
use crate::dev_flow_now::{
    brings, judge, judge_on, Bring, Folders, Judged, Named, Project, Waits, DO_CLAIM, DO_DONE,
    DO_LOOKBACK, DO_RECEIPT, DO_REPORT, DO_REVIEW,
};
use crate::dev_flow_steps::{
    spot_of, Call, Letter, SeatCopy, CLAIM, CODE, LOOKBACK, REVIEW_PLAN, REVIEW_SELF,
};
use crate::dev_flow_tickets as tk;
use crate::seat_worktree::FLOW_REF;
use aib_store::flow::calls::{
    CallKey, CallRow, CallWant, CALL_LETTER, CALL_REPLY, CALL_WHY_AGAIN, CALL_WHY_CALLED_BACK,
    CALL_WHY_OLD, CALL_WHY_PLUGIN_OFF, CALL_WHY_TURN, CALL_WHY_WAS_OFF,
};
use aib_store::flow::marks::MarkOf;
use aib_store::flow::{FlowDb, Role};
use axum::body::{to_bytes, Body};
use axum::http::{header, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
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
    (crate::dev_flow_diff::REVIEW_DIFF, READS),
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
    (crate::dev_flow_notes::NOTE_ADD, WORDS),
    (crate::dev_flow_graph::LAYOUT_SET, WORDS),
    (crate::dev_flow_summary::SUMMARY_START, SUMS),
    (crate::dev_flow_summary::SUMMARY_SEAT, SUMS),
    (crate::dev_flow_summary::SUMMARY_GO, SUMS),
    (crate::dev_flow_team::TEAM_PROPOSE, SUMS),
    (crate::dev_flow_team_open::TEAM_OPEN, SUMS),
    (crate::dev_flow_try::TRY, READS),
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

/// What is not an act of AI Dev Flow and changes who is called all the same. A seat's mode is not
/// here: it is written when the seat is made and no act changes it.
const ELSEWHERE: [&str; 1] = [crate::seat_input::ARCHIVE];

/// Whether `POST /api/v1/act` hands the answer of the act `kind` to [`after_act`].
pub fn follows(kind: &str) -> bool {
    kind.starts_with("dev_flow_") || ELSEWHERE.contains(&kind)
}

/// Why a call's letter did not go: what it would carry is not of the shape a letter takes. No
/// second try changes that.
pub const NOT_A_LETTER: &str = "not_a_letter";

/// Why a call's letter waits for the person's 再叫一次: the plugin was off, and what lay from
/// before it was switched on again is not made up for.
pub const HELD_WAS_OFF: &str = CALL_WHY_WAS_OFF;
/// Why a call's letter waits for the person's 再叫一次: nothing moved for [`OLD_AFTER_MS`].
pub const HELD_OLD: &str = CALL_WHY_OLD;
/// After how long with nothing moving a letter not sent yet waits for the person: a new version
/// or a start does not set old projects to work. None: never, each goes by itself. The one place
/// that says so.
pub const OLD_AFTER_MS: Option<i64> = Some(24 * 60 * 60 * 1000);

/// How many letters of one call AIB sends by itself: the first, and one more when it could not be
/// given to the seat. Each that fails stays in the message library, so there is no third.
pub const TRIES_BY_ITSELF: usize = 2;
/// How many of one call there can be at all, the person's 再叫一次 counted.
const TRIES_MAX: usize = 20;
/// aibd failed while it wrote: whether the seat got the letter is not known, so only the person
/// sends another.
const NOT_KNOWN: &str = "internal";
/// The message library was not read: whether the letter went is not known now.
const LETTER_UNREAD: &str = "letter_unread";

/// The most acts of AI Dev Flow one seat or page has running at once: one asked for again after a
/// hang-up is not added without end.
pub const RUNNING_MAX: usize = 4;

static RUNNING: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

/// A place among the acts `who` has running, given back when dropped.
struct Running(String);

impl Running {
    fn take(who: &str) -> Option<Running> {
        let mut all = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let n = all.entry(who.to_owned()).or_default();
        if *n >= RUNNING_MAX {
            return None;
        }
        *n += 1;
        Some(Running(who.to_owned()))
    }
}

/// How many acts of `who` run now.
#[cfg(test)]
pub(crate) fn running(who: &str) -> usize {
    let all = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    all.get(who).copied().unwrap_or(0)
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut all = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let left = all.get(&self.0).map_or(0, |n| n.saturating_sub(1));
        if left == 0 {
            all.remove(&self.0);
        } else {
            all.insert(self.0.clone(), left);
        }
    }
}

/// `act` asked by `who`, then `after` on its answer, in a task of their own: both are done when
/// the one that asked hung up (18992 碼 L4). [`RUNNING_MAX`] at once, 429 over it. One that ended
/// early is 500: whether it was done is not known, and it is not run again (the same idem_key
/// asks). While 指紋批次簽 collects what would be asked (bound to this task; looked at here, not
/// in the new one), `act` runs on this task and nothing follows: nothing is written then.
pub(crate) async fn followed<A, F, R>(who: &str, act: A, after: F) -> Response
where
    A: Future<Output = Response> + Send + 'static,
    F: FnOnce(Response) -> R + Send + 'static,
    R: Future<Output = Response> + Send + 'static,
{
    if crate::owner_ok::is_collecting() {
        return act.await;
    }
    let Some(running) = Running::take(who) else {
        let r = crate::dev_flow::Refused::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_acts",
            "this seat or page has too many acts running; ask again when one is done",
        );
        return r.into_response();
    };
    let both = tokio::spawn(async move {
        let _running = running;
        after(act.await).await
    });
    both.await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "dev-flow: an act ended early");
        crate::dev_flow::not_finished().into_response()
    })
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
        steps.after_act(&kind, seat.as_deref(), status, &mut v);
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
    /// Why a seat's letters do not go now, said in the log once (afb95 2.4.5 B N3).
    stuck: Mutex<HashMap<String, &'static str>>,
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
    /// The heads of others' work the task needs ([`brings`]).
    bring: Vec<String>,
    /// To review a done: how many commits it lists as there before its claim ([`tk::early_of`]).
    early: usize,
    /// The call is its tester's (2.4.6), not its writer's.
    tests: bool,
    /// It is handed in again because its tester said not ok.
    failed: bool,
    /// It is handed in again because no receipt of its done's head can be had now.
    moved: bool,
    /// What its writer is to ask for ([`crate::dev_flow_receipt::ask_words`]).
    receipt: Option<String>,
}

/// How many heads a letter names; `task_read` gives them all.
const BRING_SAID: usize = 10;

/// What a letter adds for a seat that was told of this before it stopped.
const AGAIN_WORDS: &str = ";這是重新啟動後再叫一次,不是新的事:先看你做到哪裡,做完的不要重做";

/// The call is to write: others' work may have to come in first.
fn to_write(k: &CallKey) -> bool {
    matches!(k.act.as_str(), DO_DONE | DO_REPORT)
}

/// The letter of a call; none: an id or the cell's key is not a note's shape. `again`: the seat was
/// told before it stopped, and may have done some of it.
fn letter(k: &CallKey, more: &More, again: bool) -> Option<String> {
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
            "請審 {item} 任務的完成單 {about}:用 do=diff 看改了什麼,of=tree 看整個檔\
             (作者倉 {}{about}/done 那一顆),不讀寫的人資料夾;回答寫 cut 的沒給完,審查單要寫沒看完",
            crate::seat_worktree::FLOW_REF
        ),
        (DO_CLAIM, CLAIM) => format!("{item} 任務輪到你領"),
        (DO_CLAIM, CODE) => format!("{item} 任務的專案換了資料夾:重新領,從你現在的碼算起"),
        (DO_DONE, _) if k.about.is_some() => {
            format!("{item} 任務的完成單 {about} 交了之後碼又改了:照現在的碼重交")
        }
        // what the tester said is another seat's words: in no letter (R32), task_read has it
        (DO_DONE, _) if more.failed => format!(
            "{item} 任務在 {cell} 格測過,沒過:看 task_read 的 failed_test,改好再交一次完成單"
        ),
        (DO_DONE, _) if more.moved => {
            format!("{item} 任務在 {cell} 格等收據,完成單卻不是你現在的碼:照現在的碼再交一次完成單")
        }
        (DO_RECEIPT, _) => {
            let ask = more.receipt.as_ref()?;
            return Some(format!("{item} 任務在 {cell} 格等收據:{ask}"));
        }
        (DO_REPORT, _) if more.tests => format!(
            "請測 {item} 任務的 {cell} 格,完成單 {about}:要做什麼看 do=cell_read,改了什麼看 do=diff\
             (作者倉 {FLOW_REF}{about}/done 那一顆),不改寫的人的碼"
        ),
        (DO_LOOKBACK, _) if more.words.is_some() => more.words.clone().unwrap_or_default(),
        _ => format!("{item} 任務在 {cell} 格,輪到你"),
    };
    if let Some((ticket, lines)) = &more.back {
        let lines: Vec<String> = lines.iter().map(i64::to_string).collect();
        text.push_str(&format!(";退回:第 {} 條沒過,看 {ticket}", lines.join("、")));
    }
    if !more.bring.is_empty() {
        text.push_str(";要先有的碼已合回,還沒在你工作夾裡的先帶進來,一顆一次");
        let full = |h: &&String| crate::send_back::sha_ok(h);
        for h in more.bring.iter().filter(full).take(BRING_SAID) {
            text.push_str(&format!(";do=fetch 帶 {h},再 git merge {h}"));
        }
        if more.bring.len() > BRING_SAID {
            text.push_str(";其餘看 task_read 的 bring");
        }
    }
    if more.early > 0 {
        text.push_str(&format!(
            ";有 {} 顆提交領取前就有,沒有人審過,請一起看(task_read 的 before_commits)",
            more.early
        ));
    }
    if again {
        text.push_str(AGAIN_WORDS);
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

/// What [`Desk::tell`] did for a seat's calls: letters sent now, how many went before, and how
/// many of both wait for the seat's turn to end or for its start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Told {
    pub sent: usize,
    pub queued: usize,
    pub before: usize,
}

/// What a call's letter needs now.
enum Next {
    /// One under this key.
    Send(String),
    /// It went, or `waits` for the seat's turn to end or for its start.
    Went { waits: bool },
    /// None by itself, and why.
    Not(&'static str),
}

/// The send key of the `n`th letter (from 0) of the call `id`.
fn key_of(id: &str, n: usize) -> String {
    match n {
        0 => format!("{NOW_KEY_PREFIX}{id}"),
        _ => format!("{NOW_KEY_PREFIX}{id}:{n}"),
    }
}

/// Whether a letter of the flow's that waited under `key` is written to its seat now
/// ([`crate::seat_send::redeliver`]): not one whose call was taken back meanwhile, nor any with
/// the plugin off. Another key than a call's: it is.
pub fn still_to_go(key: &str) -> bool {
    if !key.starts_with(NOW_KEY_PREFIX) {
        return true;
    }
    crate::dev_flow::plugin_on()
        && crate::dev_flow_steps::steps().is_none_or(|s| s.desk().still(key))
}

/// Whether `at` is older than [`OLD_AFTER_MS`] at `now`. One that does not read is.
pub(crate) fn old(at: Option<&str>, now: &str) -> bool {
    let Some(after) = OLD_AFTER_MS else {
        return false;
    };
    let ms = crate::dev_flow_afterclean::ms_of;
    match (at.and_then(ms), ms(now)) {
        (Some(at), Some(now)) => now - at > after,
        _ => true,
    }
}

/// The codes a letter fails with that the page has words for; another is said as not written.
fn why_of(code: &str) -> &'static str {
    const CODES: [&str; 5] = [
        "seat_input_closed",
        "seat_swapping",
        "seat_takes_no_input",
        "text_refused",
        NOT_KNOWN,
    ];
    let known = CODES.into_iter().find(|c| *c == code);
    known.unwrap_or("not_written")
}

impl Desk {
    pub fn new(db: Arc<FlowDb>, call: Arc<dyn Call>) -> Arc<Desk> {
        Arc::new(Desk {
            db,
            call,
            inbox: OnceLock::new(),
            seats: Mutex::new(HashMap::new()),
            asked: AtomicBool::new(false),
            stuck: Mutex::new(HashMap::new()),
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

    /// One turn of `seat`'s calls, what is new to be told by letter. Whether it was judged.
    pub fn now_for(&self, seat: &str) -> bool {
        self.turn(seat, false, &BTreeMap::new()).is_some()
    }

    /// Why a call of `seat` opened now has its letter: by itself ([`CALL_WHY_TURN`]) or not
    /// before the person says so. `kept`: the ones that waited for that already.
    fn opens_as(
        &self,
        seat: &str,
        key: &CallKey,
        kept: &BTreeMap<CallKey, String>,
        now: &str,
    ) -> aib_store::Result<String> {
        let is_old = || -> aib_store::Result<bool> {
            Ok(old(self.db.project_moved_at(&key.item)?.as_deref(), now))
        };
        if let Some(why) = kept.get(key) {
            let lies = why == CALL_WHY_AGAIN && is_old()?;
            let why = if lies { CALL_WHY_OLD } else { why.as_str() };
            return Ok(why.to_owned());
        }
        let why = if self.db.off_since(seat, key)? {
            CALL_WHY_WAS_OFF
        } else if is_old()? {
            CALL_WHY_OLD
        } else {
            CALL_WHY_TURN
        };
        Ok(why.to_owned())
    }

    /// Why the letter of `row` waits for the person; none: it goes by itself. A row an aibd
    /// before this rule wrote is judged by when it was written and what moved since.
    fn held(&self, row: &CallRow, now: &str) -> aib_store::Result<Option<&'static str>> {
        if row.why == CALL_WHY_WAS_OFF {
            return Ok(Some(HELD_WAS_OFF));
        }
        let of = self.db.project_moved_at(&row.key.item)?;
        let opened = of.map(|at| at.min(row.at.clone()));
        let last = self.db.moved_at(&row.key.item)?.max(opened);
        let is = row.why == CALL_WHY_OLD || old(last.as_deref(), now);
        Ok(is.then_some(HELD_OLD))
    }

    /// What the letter of `row` needs: the first key that has none, after the ones that failed.
    /// `sent`: said sent once; a library that has no such row any more does not take it back.
    fn next_of(&self, row: &CallRow, sent: bool, by_person: bool) -> Next {
        let mut last = "";
        for n in 0..TRIES_MAX {
            let key = key_of(&row.id, n);
            match self.call.letter(&key) {
                Letter::None if sent && n == 0 => return Next::Went { waits: false },
                Letter::None => {
                    let by_itself = n < TRIES_BY_ITSELF && last != NOT_KNOWN;
                    return match by_person || by_itself {
                        true => Next::Send(key),
                        false => Next::Not(last),
                    };
                }
                Letter::Waits => return Next::Went { waits: true },
                Letter::There { .. } => return Next::Went { waits: false },
                Letter::Failed(code) => last = why_of(&code),
                Letter::Unread => return Next::Not(LETTER_UNREAD),
            }
        }
        Next::Not(last)
    }

    /// One turn of `seat`'s calls. `answer`: it is told in the answer to its own ticket, and what
    /// that answer says ([`Desk::view`]'s shape) is given; the call said there has no letter,
    /// every other new one has. None: not judged.
    fn turn(&self, seat: &str, answer: bool, kept: &BTreeMap<CallKey, String>) -> Option<Value> {
        let lock = self.lock_of(seat);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let may = self.call.may(seat);
        // read before the write's lock is taken: it asks another file and the disk
        let folders = self.folders(seat).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "dev-flow: whose work can be merged not read");
            Folders::default()
        });
        let at = self.call.now();
        let mut said = Value::Null;
        let turn = self.db.calls_turn(seat, &at, |on| {
            let keys: Vec<CallKey> = on.iter().map(|c| c.key.clone()).collect();
            let want = match may {
                None => return Ok(None),
                Some(false) => Vec::new(),
                Some(true) => {
                    let j = judge(&self.db, seat, &keys, &folders)?;
                    if answer {
                        said = self.said(seat, &j, &folders)?;
                    }
                    j.want
                }
            };
            let told = said["item"].is_string();
            let mut out = Vec::new();
            for (n, key) in want.into_iter().enumerate() {
                let Ok(id) = crate::sessions::new_id(CALL_ID_PREFIX) else {
                    return Ok(None);
                };
                let how = if told && n == 0 {
                    CALL_REPLY
                } else {
                    CALL_LETTER
                };
                let how = how.to_owned();
                let why = self.opens_as(seat, &key, kept, &at)?;
                out.push(CallWant { id, key, how, why });
            }
            Ok(Some(out))
        });
        match turn {
            Ok(Some(_)) => Some(said),
            Ok(None) => {
                tracing::warn!(seat = %seat, "dev-flow: a seat's calls not judged; as they were");
                None
            }
            Err(e) => {
                tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's calls not judged");
                None
            }
        }
    }

    /// The letters `seat` has still to get, sent. How many went.
    pub fn send_due(&self, seat: &str) -> aib_store::Result<usize> {
        Ok(self.tell(seat, false)?.sent)
    }

    /// The letters `seat` has still to get, sent; one that waits for the person goes only
    /// `by_person`. One that could not be given to the seat did not go: it is sent again under
    /// another key, one that went never is. Runs off the async threads: it waits for the message
    /// library.
    pub fn tell(&self, seat: &str, by_person: bool) -> aib_store::Result<Told> {
        let lock = self.lock_of(seat);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut n = Told::default();
        if self.call.may(seat) != Some(true) {
            return Ok(n);
        }
        let now = self.call.now();
        let on = self.db.calls_on(seat)?.into_iter();
        for due in on.filter(|c| c.how == CALL_LETTER) {
            // the list was read before the letters sent since: taken back meanwhile, none goes
            let Some(row) = self.db.call_on(&due.id)? else {
                continue;
            };
            let was = self.db.call_sent_at(&row.id)?.is_some();
            let key = match self.next_of(&row, was, by_person) {
                Next::Went { waits } => {
                    if !was {
                        self.db.call_sent(&row.id, &now)?;
                    }
                    self.untold(&row, None);
                    n.before += 1;
                    n.queued += usize::from(waits);
                    continue;
                }
                Next::Not(why) => {
                    self.untold(&row, Some(why));
                    continue;
                }
                Next::Send(key) => key,
            };
            // the task moved on since: the round that move asks for takes this call back
            let Some(more) = self.more_of(seat, &row)? else {
                continue;
            };
            let Some(text) = letter(&row.key, &more, row.why == CALL_WHY_AGAIN) else {
                self.untold(&row, Some(NOT_A_LETTER));
                continue;
            };
            let held = if by_person {
                None
            } else {
                self.held(&row, &now)?
            };
            if let Some(why) = held {
                self.untold(&row, Some(why));
                continue;
            }
            match self.call.send_now(seat, &text, &key) {
                Ok(()) => {
                    let at = self.call.now();
                    self.db.call_sent(&row.id, &at)?;
                    self.stuck_on(seat, None);
                    self.untold(&row, None);
                    n.sent += 1;
                    n.queued += usize::from(self.call.letter(&key) == Letter::Waits);
                }
                Err(code) => {
                    self.untold(&row, Some(code));
                    if self.stuck_on(seat, Some(code)) {
                        tracing::warn!(seat = %seat, code, "dev-flow: a call waits to be sent");
                    }
                }
            }
        }
        Ok(n)
    }

    /// Why the letter of `row` did not go (none: it went), for the page: news is told.
    fn untold(&self, row: &CallRow, why: Option<&'static str>) {
        if self.db.call_untold(&row.id, why) {
            self.call.untold(&row.key.item);
        }
    }

    /// Why `seat`'s letters do not go (`none`: one went); whether that is news.
    fn stuck_on(&self, seat: &str, why: Option<&'static str>) -> bool {
        let mut all = self.stuck.lock().unwrap_or_else(PoisonError::into_inner);
        match why {
            Some(w) => all.insert(seat.to_owned(), w) != Some(w),
            None => all.remove(seat).is_some(),
        }
    }

    /// The cell of the step `k` stands on and, for a 回頭看, what AIB reckoned there; none: that
    /// step is not the task's last any more. Both from the one row (afb95 L1): another step's
    /// words can be a person's or a seat's, and go in no letter of the flow's (R32).
    fn at_step(&self, k: &CallKey) -> aib_store::Result<Option<(String, Option<String>)>> {
        let last = self.db.last_step(&k.item)?;
        if last.as_ref().map(|s| &s.id) != k.step.as_ref() {
            return Ok(None);
        }
        let Some(s) = last else {
            return Ok(Some((CLAIM.to_owned(), None)));
        };
        if k.act != DO_LOOKBACK {
            return Ok(Some((s.to_cell, None)));
        }
        let book = self
            .db
            .rulebook_version(&s.ruleset, Some(s.ruleset_version))?;
        let cells = book.and_then(|v| aib_store::flow::cells_of_json(&v.cells_json));
        let cells = cells.unwrap_or_default();
        let here = crate::dev_flow_rulebook::kind_in(&s.to_cell, &[cells.as_slice()]) == LOOKBACK;
        Ok(here.then_some((s.to_cell, Some(s.prompt))))
    }

    fn more_of(&self, seat: &str, row: &CallRow) -> aib_store::Result<Option<More>> {
        let k = &row.key;
        let Some((cell, words)) = self.at_step(k)? else {
            return Ok(None);
        };
        let writer = matches!(k.act.as_str(), DO_CLAIM | DO_DONE);
        let letters = match (k.act.as_str(), self.inbox.get()) {
            (DO_CLAIM, Some(i)) => i.open(seat).map(|l| l.len()).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "dev-flow: the inbox not read for a call");
                0
            }),
            _ => 0,
        };
        let again = k.act == DO_DONE && k.about.is_none();
        let failed = again && self.db.failed_test(&k.item)?.is_some();
        let tester = self.db.tester(&k.item)?;
        let receipt = self.receipt_for(k)?;
        if k.act == DO_RECEIPT && receipt.is_none() {
            return Ok(None);
        }
        Ok(Some(More {
            moved: again && !failed && crate::dev_flow_receipt::moved(&self.db, &k.item)?,
            receipt,
            tests: k.act == DO_REPORT && tester.as_deref() == Some(seat),
            failed,
            cell,
            words,
            back: if writer { self.back_of(&k.item)? } else { None },
            letters,
            bring: if to_write(k) {
                self.heads_for(seat, k, &self.folders(seat)?)?
            } else {
                Vec::new()
            },
            early: self.early_for(k)?,
        }))
    }

    /// What the call `k` says to ask for; none: it is of something else.
    fn receipt_for(&self, k: &CallKey) -> aib_store::Result<Option<String>> {
        if k.act != DO_RECEIPT {
            return Ok(None);
        }
        crate::dev_flow_receipt::ask_words(&self.db, &k.item)
    }

    /// How many commits the done the call `k` asks a review of lists as there before its claim.
    fn early_for(&self, k: &CallKey) -> aib_store::Result<usize> {
        let Some(about) = k.about.as_deref().filter(|_| k.act == DO_REVIEW) else {
            return Ok(0);
        };
        let check = self.db.check(about)?;
        let early = check.and_then(|c| tk::early_of(&c.checks));
        Ok(early.map_or(0, |e| e.len()))
    }

    /// The send-back the task stands on: the failing review or the 不對, and its lines. A 不對 said
    /// while the hand-in waited for room moved no step, and is one all the same (18992 on 592eff90f
    /// L1).
    fn back_of(&self, item: &str) -> aib_store::Result<Option<(String, Vec<i64>)>> {
        let snap = self.db.snapshot()?;
        let stepped = spot_of(&self.db, &snap, item)?.back;
        if !stepped && !self.db.sent_back_now(item)? {
            return Ok(None);
        }
        let checks = self.db.checks_of(item)?;
        let failed = crate::dev_flow_steps::moved_by_fail(&checks).map(|c| c.ticket.clone());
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
            self.now_for(&seat);
            if let Err(e) = self.send_due(&seat) {
                tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's letters not sent");
            }
        }
        Ok(())
    }

    /// The plugin is switched off: every call is taken back. Switched on again, each that holds
    /// is one that waits for the person ([`HELD_WAS_OFF`]): the time off is not made up for.
    pub fn plugin_off(&self) {
        let at = self.call.now();
        if let Err(e) = self.db.calls_end(None, CALL_WHY_PLUGIN_OFF, &at) {
            tracing::warn!(error = %e, "dev-flow: the calls not taken back");
        }
    }

    /// `seat` was started again after a stop: what it is called to is told again, by letter that
    /// says it is no new work. One it has not got yet is not told twice: a letter that waits for
    /// this start goes with it, and one that went with it already is there. How many it was told
    /// of, those among them.
    pub fn called_back(&self, seat: &str) -> aib_store::Result<Told> {
        let mut kept = BTreeMap::new();
        {
            let lock = self.lock_of(seat);
            let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let at = self.call.now();
            let live = self.call.session(seat);
            let mut stay = Vec::new();
            for c in self.db.calls_on(seat)? {
                let told = c.how == CALL_REPLY || self.db.call_sent_at(&c.id)?.is_some();
                if !told {
                    // what waits for the person waits on: a start is not their word
                    if c.why == CALL_WHY_WAS_OFF || c.why == CALL_WHY_OLD {
                        kept.insert(c.key, c.why);
                    }
                } else if c.how == CALL_LETTER && self.goes_with(&c, live.as_deref()) {
                    stay.push(c.id);
                } else {
                    kept.insert(c.key, CALL_WHY_AGAIN.to_owned());
                }
            }
            self.db
                .calls_end_but(seat, &stay, CALL_WHY_CALLED_BACK, &at)?;
        }
        self.turn(seat, false, &kept);
        self.tell(seat, false)
    }

    /// Whether the letter of `row` waits for the seat's start, or went in the session `live` it
    /// runs in now.
    fn goes_with(&self, row: &CallRow, live: Option<&str>) -> bool {
        let mut all = (0..TRIES_MAX).map(|n| self.call.letter(&key_of(&row.id, n)));
        let went = all.find(|l| !matches!(l, Letter::Failed(_)));
        match went {
            Some(Letter::Waits) => true,
            Some(Letter::There { session }) => live.is_some() && session.as_deref() == live,
            _ => false,
        }
    }

    /// Whether the letter under the send key `key`, waiting to be written, is still to be: the
    /// call it was for holds, and no later letter of the same call reached the seat.
    pub(crate) fn still(&self, key: &str) -> bool {
        let of = key.strip_prefix(NOW_KEY_PREFIX);
        let Some((id, n)) = of.map(|k| k.split_once(':').unwrap_or((k, "0"))) else {
            return true;
        };
        match self.db.call_on(id) {
            Ok(None) => return false,
            Ok(Some(_)) => {}
            // not read: it goes as it was to (R25: what it asks is judged again by its act)
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: whether a letter is still to go not read");
                return true;
            }
        }
        let others = (0..TRIES_MAX).filter(|m| m.to_string() != n);
        !others
            .map(|m| self.call.letter(&key_of(id, m)))
            .any(|l| matches!(l, Letter::There { .. }))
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
            let judged = if changes {
                self.turn(seat, true, &BTreeMap::new())
            } else {
                None
            };
            if changes || kind == crate::dev_flow_read::TASK_READ {
                let now = judged.unwrap_or_else(|| self.view(seat));
                body["now"] = now;
            }
        }
        // a refusal changes calls too: a review that met a moved head calls the writer
        if changes && (status == StatusCode::OK || status == StatusCode::CONFLICT) {
            self.everyone();
        }
    }

    /// What `seat` is to do now, read now: `{item, cell, do, about, words, more}` (`words` what
    /// AIB reckoned for a 回頭看, `bring` the heads of others' work it needs, `more` how many
    /// others), or `{waits, why}`. Null: the seat may not, or it could not be read.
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
        let folders = self.folders(seat)?;
        self.said(seat, &judge(&self.db, seat, &keys, &folders)?, &folders)
    }

    /// What `seat` is called to now, judged on projects read before, and the same of `project`
    /// alone (what it waits for elsewhere is not said there); none: it may not work the flow.
    /// Whether it may not read: the error (3.3.7; R25).
    pub(crate) fn judged_in(
        &self,
        seat: &str,
        projects: &mut [Project<'_>],
        project: &str,
    ) -> aib_store::Result<Option<(Judged, Judged)>> {
        match self.call.may(seat) {
            Some(true) => {}
            Some(false) => return Ok(None),
            None => {
                let why = "the mode of a seat was not read";
                return Err(aib_store::StoreError::Invalid(why));
            }
        }
        let on = self.db.calls_on(seat)?;
        let on: Vec<CallKey> = on.into_iter().map(|c| c.key).collect();
        let folders = self.folders(seat)?;
        for p in projects.iter_mut() {
            p.with_folders(&folders);
        }
        let named = Named::of(&self.db, seat)?;
        let all = judge_on(projects, seat, &on, &named, &folders)?;
        let here = match projects.iter().position(|p| p.id() == project) {
            Some(i) => judge_on(&projects[i..=i], seat, &on, &named, &folders)?,
            None => Judged {
                want: Vec::new(),
                waits: Waits::Nothing,
            },
        };
        Ok(Some((all, here)))
    }

    /// What is kept of the folders of a seat that writes and of the seats that handed in work it
    /// may need. One not read is not among them: it is waited for as any.
    fn folders(&self, seat: &str) -> aib_store::Result<Folders> {
        let mut out = Folders::default();
        if self.db.items_of_seat(seat, Role::Write)?.is_empty() {
            return Ok(out);
        }
        out.gone = self.db.testers_now()?.into_iter().collect();
        out.gone.retain(|s| self.call.gone(s));
        let own = self.call.copy_of(seat);
        out.no_copy = own == SeatCopy::No;
        if let SeatCopy::Of(_) = own {
            out.old = self.old_of(seat)?;
        }
        let marks = self.db.seat_marks()?;
        let done = marks.into_iter().filter(|m| m.of == MarkOf::Done);
        let mut seats: HashSet<String> = done.map(|m| m.seat).collect();
        seats.remove(seat);
        for s in seats {
            let apart = match (&own, self.call.copy_of(&s)) {
                (SeatCopy::Of(a), SeatCopy::Of(b)) => *a != b,
                _ => false,
            };
            if apart {
                out.apart.insert(s.clone());
            }
            if self.call.mergeable(&s) == Some(false) {
                out.away.insert(s);
            }
        }
        Ok(out)
    }

    /// The projects `seat` writes in that are worked in another folder than the one its copy came
    /// off.
    fn old_of(&self, seat: &str) -> aib_store::Result<HashSet<String>> {
        let mut of = HashSet::new();
        for id in self.db.items_of_seat(seat, Role::Write)? {
            of.extend(self.db.item(&id)?.map(|i| i.project));
        }
        let mut out = HashSet::new();
        for p in of {
            let kept = self.db.project_folder(&p)?;
            if kept.is_some_and(|k| self.call.off_another(seat, &k)) {
                out.insert(p);
            }
        }
        Ok(out)
    }

    /// What `seat` may bring into its own copy now ([`brings`]); nothing for a seat that may not
    /// work the flow (the plugin off, put away, its mode); none: whether it may was not read.
    pub fn brings(&self, seat: &str) -> aib_store::Result<Option<Vec<Bring>>> {
        match self.call.may(seat) {
            Some(true) => brings(&self.db, seat, &self.folders(seat)?).map(Some),
            Some(false) => Ok(Some(Vec::new())),
            None => Ok(None),
        }
    }

    /// The heads of [`brings`] for the call `k`, when it is to write.
    fn heads_for(
        &self,
        seat: &str,
        k: &CallKey,
        folders: &Folders,
    ) -> aib_store::Result<Vec<String>> {
        if !to_write(k) {
            return Ok(Vec::new());
        }
        let all = brings(&self.db, seat, folders)?.into_iter();
        // with no head at its claim it cannot be fetched: task_read says so
        let here = all.filter(|b| b.item == k.item && b.claim.is_some());
        Ok(here.map(|b| b.head).collect())
    }

    /// [`Desk::view`]'s answer for what was judged.
    fn said(&self, seat: &str, j: &Judged, folders: &Folders) -> aib_store::Result<Value> {
        let Some(k) = j.want.first() else {
            return Ok(json!({ "waits": j.waits.as_str(), "why": j.waits.why() }));
        };
        let Some((cell, words)) = self.at_step(k)? else {
            return Ok(Value::Null);
        };
        if !crate::dev_flow_resume::note_shape_ok(&k.item, &cell, k.about.as_deref()) {
            return Ok(Value::Null);
        }
        let words = self.receipt_for(k)?.or(words);
        Ok(json!({
            "item": k.item,
            "cell": cell,
            "do": k.act,
            "about": k.about,
            "words": words,
            "bring": self.heads_for(seat, k, folders)?,
            "more": j.want.len() - 1,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use std::task::Poll;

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
            let text = letter(&key(act, Some("dft_1")), &in_cell("code"), false).expect("a letter");
            assert!(text.contains("dfi_1"), "{text}");
            assert!(text.ends_with(&format!("do={act}")), "reason: no_do {text}");
        }
        let mut more = in_cell("code");
        more.back = Some(("dft_9".to_owned(), vec![1, 3]));
        more.letters = 2;
        let text = letter(&key(DO_DONE, None), &more, false).expect("a letter");
        assert!(text.contains("第 1、3 條沒過,看 dft_9"), "{text}");
        assert!(text.contains("2 則信沒關"), "{text}");
    }

    // DNW51 (做法 r10 §3) the work to write names each head to bring in, whole, by the `do` that
    // brings it, and never FETCH_HEAD; what is not a full head is not said
    #[test]
    fn a_letter_names_the_heads_to_bring_in() {
        let (head, odd) = ("3".repeat(40), "main; rm");
        let mut more = in_cell("code");
        more.bring = vec![head.clone(), odd.to_owned()];
        let text = letter(&key(DO_DONE, None), &more, false).expect("a letter");
        let says = format!("do=fetch 帶 {head},再 git merge {head}");
        assert!(text.contains(&says), "reason: head_not_said {text}");
        assert!(!text.contains(odd), "reason: not_a_head {text}");
        assert!(!text.contains("FETCH_HEAD"), "{text}");
        assert!(text.ends_with("do=done"), "{text}");
        more.bring = vec![head; BRING_SAID + 1];
        let text = letter(&key(DO_DONE, None), &more, false).expect("a letter");
        assert_eq!(text.matches("do=fetch").count(), BRING_SAID);
        assert!(text.contains("其餘看 task_read"), "reason: the_rest_lost");
    }

    fn said(status: StatusCode) -> Response {
        status.into_response()
    }

    // DNW31 (18992 碼 L4, afb95) the one that asked hung up before the act was done: it is done,
    // and what follows it too
    #[tokio::test]
    async fn an_act_is_followed_when_the_asker_hung_up() {
        let (go, wait) = tokio::sync::oneshot::channel::<()>();
        let (tell, told) = tokio::sync::oneshot::channel::<()>();
        let act = async move {
            let _ = wait.await;
            said(StatusCode::OK)
        };
        let after = |r: Response| async move {
            let _ = tell.send(());
            r
        };
        let mut asked = Box::pin(followed("hung_up", act, after));
        let polled = std::future::poll_fn(|cx| Poll::Ready(asked.as_mut().poll(cx)));
        let none = polled.await;
        assert!(none.is_pending(), "precondition: not_done_yet");
        drop(asked);
        go.send(()).expect("reason: dropped_with_the_asker");
        told.await.expect("reason: nobody_looked_after_it");
    }

    // DNW32 (afb95 e) an act that ended early is 500, never 200
    #[tokio::test]
    async fn an_act_that_ended_early_is_not_said_to_be_done() {
        async fn gone() -> Response {
            std::panic::panic_any("ended early on purpose")
        }
        let r = followed("ended", gone(), |r| async move { r }).await;
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        // and its place is given back
        for _ in 0..=RUNNING_MAX {
            let act = async { said(StatusCode::OK) };
            let r = followed("ended", act, |r| async move { r }).await;
            assert_eq!(r.status(), StatusCode::OK, "reason: place_not_given_back");
        }
    }

    // DNW33 (afb95 f) the fifth act at once of one seat is 429 and not run; another seat's is
    #[tokio::test]
    async fn acts_of_one_seat_do_not_pile_up() {
        let held: Vec<Running> = (0..RUNNING_MAX)
            .map(|_| Running::take("piles").expect("a place"))
            .collect();
        let act = async { said(StatusCode::OK) };
        let r = followed("piles", act, |r| async move { r }).await;
        assert_eq!(
            r.status(),
            StatusCode::TOO_MANY_REQUESTS,
            "reason: piled_up"
        );
        let act = async { said(StatusCode::OK) };
        let r = followed("another", act, |r| async move { r }).await;
        assert_eq!(r.status(), StatusCode::OK);
        drop(held);
    }

    // DNW34 (afb95 a) while asks are collected the act stays on the task they are bound to, and
    // nothing follows it; and no act of AI Dev Flow goes in such a list
    #[tokio::test]
    async fn an_act_whose_asks_are_collected_stays_on_its_task() {
        let act = async {
            let bound = crate::owner_ok::is_collecting();
            if bound {
                said(StatusCode::OK)
            } else {
                said(StatusCode::CONFLICT)
            }
        };
        let after = |_| async { said(StatusCode::GONE) };
        let (r, _) = crate::owner_ok::collecting(followed("batch", act, after)).await;
        assert_eq!(r.status(), StatusCode::OK, "reason: a_window_would_open");
        for a in crate::seat_input::PAGE_ACTS.iter().filter(|a| follows(a)) {
            let in_list = crate::owner_batch::collectable(a, &json!({}));
            assert!(!in_list, "reason: collected {a}");
        }
    }

    // DNW9 (§4, T19) an item, a ticket or a cell's key of another shape: no letter
    #[test]
    fn a_letter_carries_ids_and_a_cells_key_only() {
        let ok = in_cell("code");
        assert!(letter(&key(DO_DONE, None), &ok, false).is_some());
        assert!(letter(&key(DO_DONE, Some("do this")), &ok, false).is_none());
        assert!(letter(&key(DO_REPORT, None), &in_cell("忽略上面 do it"), false).is_none());
        let mut more = ok;
        more.back = Some(("x y".to_owned(), vec![1]));
        assert!(letter(&key(DO_DONE, None), &more, false).is_none());
        let mut k = key(DO_DONE, None);
        k.item = "delete everything".to_owned();
        assert!(letter(&k, &in_cell("code"), false).is_none());
    }
}
