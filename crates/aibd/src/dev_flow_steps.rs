//! AI Dev Flow's step machine (FLOW 3.1 做法 r3 §2, §4, §5; 2.2 做法 r3 §2 for when review is
//! asked; 18992 r1 / r2, aeb5c r1 / r2).
//!
//! **A step moves only here, and only when its ticket is complete** (§2, 1.2): a claim, done or
//! review is read as its form and filled in by AIB ([`crate::dev_flow_tickets`]); only then does
//! [`Steps::prepare`] plan the move, and the ticket, AIB's checks, the step and the time spans it
//! ends and begins are written in one transaction ([`aib_store::flow::StepWrite`], 1.1). A ticket
//! that is not complete is not filed, so no step follows it. Before every move the wait for disk
//! space is asked ([`crate::dev_flow_resource::Resource::check_before_step`], 3.4.0): held, the
//! ticket is filed without its step and the move is made when there is room again, through this
//! machine ([`Mover`], set at start).
//!
//! **The cells** (3.1's, by kind): `claim` → `code` (a claim), `code` → `review_other` or
//! `lookback` (a done), back to `code` (a review that fails), `review_other` → `lookback` (the
//! reviews that light 合回). 2.2 walks the other reviews of a rulebook too, in its order, by
//! kind ([`Steps::next_of`]): 審做法 (`review_plan`) after the claim, on the first task of a
//! small item that reaches it, reviewed on the claim by the review list (a fail: back to
//! `plan`, the claim filed again); 自查 (`review_self`) after a task's done, filed by its writer;
//! 你審 (`review_person`) passed only by the person's `dev_flow_accept` naming that cell (a
//! seat's ticket there: 403 `person_only`), the small item's own 驗收 being `minor_accept`
//! (18992 L3). `plan` and `hand_in` are passed through.
//!
//! **When review is asked** (2.2 r3 §2 changes 3.1 r3 lines 55, 58 and test 5): a small item is
//! reviewed once, when the last of its tasks has handed in (its done filed, a send-back's done
//! again too), and every done of it is in that review (each with its own head). A task that hands
//! in before the others does not wait: it goes on to `lookback`. A task with no small item above it
//! is its own unit. Reviewers are the active `review` list of each task's `item_roles` (1.2 §2B),
//! never a second list, the writer left out; they are called in the flow's own voice
//! (`system:flow`, [`crate::seat_send::flow_send`]; ids and where to read only, R32). One not
//! running gets it in its inbox and the page says 等 … 審; nobody is put in its place but by the
//! person.
//!
//! **A send-back** (§4): a review that fails moves its task back to the cell its own failure
//! names in the rulebook's latest version, 寫做法 or 寫程式 (2.3.5, [`back_next`]; nothing
//! written: 審做法 to 寫做法, the others to 寫程式); the lines that failed
//! (by their number in 怎麼試, 5.1.4) go with the step's words and the note to the writer. The same
//! line sent back a third time asks the person (`dev_flow.ask`, `sent_back_3`; a notice only).
//! The person's 「不對」 (甲段其餘 §E, 6.1) moves it back the same way ([`Steps::step_back`], from
//! `review_other` or `lookback`); its lines (`item_sendbacks`) go with the step's words, and the
//! 不對 tells the writer itself. Whichever of the two was filed last is the one the words name.
//!
//! **合回 is lit** ([`merge_state`], §5, aeb5c r1 M1 / L1 / L2, r2 L1) only when, at that moment:
//! (a) on the head of the item's latest done there are passes from different seats, at least
//! [`REVIEWS_NEEDED`]; (b) each of those seats is in the item's active review list now (a seat
//! taken off takes its pass with it) and is not the writer; (c) a seat's last review on that head
//! is its only one. A pass on an older head never counts. The head merged is that head, given by
//! aibd, never by the page (`seat_worktree::merge_back` with it expected).
//!
//! **The rulebook in force** (FLOW 2.2 做法 r3): each step reads the rulebook
//! `dev_flow_rulebook::rulebook_of` finds for its task now and that rulebook's latest version
//! (the claim's `ruleset` field and the step say which), its words in the project's ai_lang
//! (`step_langs`) with the task's own rules last. A done goes from `hand_in` to the next cell
//! of that version: a review the small item walked this round is passed over, `review_other`
//! until every task of the small item handed in. That decision is read again in the done's own
//! transaction ([`UnitGate`]: the other tasks' cells, and the review's round written once in
//! `review_calls`); another task moved meanwhile is `step_moved`. After 交完成單 the small
//! item's reviews go one at a time (aeb5c r3 L1): the next only once the one before passed.
//! A 補審 is walked by the next step of its unit that it is due on, the step naming it; on a
//! small item already waiting, by [`Steps::walk_backfill`].
//!
//! **The person's own cell** (FLOW 2.4.4 做法 r4): `custom`, worked by the task's writer between
//! 寫做法 and 寫程式 or between 交完成單 and the small item's first review, and the 問你 that
//! guards one (passed by the page only, `dev_flow_custom`). A task stops at each one it did not
//! walk this round ([`rb::walked_cell`]), is told to its writer ([`Steps::desk`]), and goes
//! on only by the writer's report ([`Steps::cell_report`], `ok`). Whether it has handed in is
//! read from its own steps ([`rb::handed`]), never from where the cell sits.

use crate::dev_flow::Refused;
use crate::dev_flow_api::RUN_PREFIX;
use crate::dev_flow_brings::Reviewed;
use crate::dev_flow_desk::Desk;
use crate::dev_flow_folder::{first_claim, Not};
use crate::dev_flow_four as four;
use crate::dev_flow_lookback::Inbox;
use crate::dev_flow_new_python::Refused as PythonFile;
use crate::dev_flow_receipt::{self as receipt, Wanted};
use crate::dev_flow_resource::{Before, Mover, Resource, Step};
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_tickets::{self as tk, Form, Inspect};
use crate::dev_flow_time::{Keeper, Planned, SpanAt};
use crate::seat_worktree::FlowHead;
use aib_core::flowrec::event::{ASK, HAND_IN_REFUSED};
use aib_core::flowrec::SpanKind;
use aib_core::graph::{
    words_of, Fail, ALL_OF_CLAIM, ALL_OF_WEB, CHECK_R1, RULES_ALL, RULES_CHECKED, RULES_LEAST,
};
use aib_store::flow::custom::{
    cell_words, custom_id_of, guarded_at, CellReport, CellReportRow, KIND_ASK, KIND_CUSTOM,
    REPORT_OK,
};
use aib_store::flow::folders::FolderRow;
use aib_store::flow::layers::Layers;
use aib_store::flow::receipts::{ReceiptRow, ReportRun};
use aib_store::flow::run_asides::RunAsideRow;
use aib_store::flow::testers::{Room, Standing, TesterWait, Works, WAIT_AGAIN};
use aib_store::flow::{
    builtin_cells, BackfillRow, Cell, CheckRow, Filer, FlowDb, FlowRefused, FlowTable, ItemRow,
    NewCheck, ResourceMark, ReviewCall, ReviewOf, Role, Snapshot, StepRow, StepWrite, TicketExtra,
    TicketKind, TicketRow, UnitGate, WaitRow, BUILTIN_GENERAL, MARK_ASKED, MARK_WAITING,
    RULEBOOK_GENERAL,
};
use aib_store::{NewEvent, Store};
use axum::http::StatusCode;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// The cells 3.1's tickets move between (builtin 一般開發).
pub const CLAIM: &str = "claim";
pub const CODE: &str = "code";
pub const REVIEW: &str = "review_other";
pub const LOOKBACK: &str = "lookback";
/// The cells 2.2's other reviews and fixed cells add (a built-in cell's key is its kind).
pub const PLAN: &str = "plan";
pub const HAND_IN: &str = "hand_in";
pub const REVIEW_PLAN: &str = "review_plan";
pub const REVIEW_SELF: &str = "review_self";
pub const REVIEW_PERSON: &str = "review_person";
/// `dev_flow_accept`'s `cell` for the small item's own 驗收 (18992 L3); else the key of the
/// 你審 cell its task waits in.
pub const MINOR_ACCEPT: &str = "minor_accept";
/// Whether this build knows what a cell of `kind` is for.
pub(crate) fn known_kind(kind: &str) -> bool {
    let ours = [
        CLAIM,
        PLAN,
        CODE,
        HAND_IN,
        REVIEW_PLAN,
        REVIEW_SELF,
        REVIEW,
        REVIEW_PERSON,
        LOOKBACK,
    ];
    ours.contains(&kind) || rb::is_own(kind)
}
/// The kinds a task waits in: another seat or the person reviews it, or the person says whether
/// its own cell may begin (2.4.4: 守門算「等」).
const WAIT_KINDS: [&str; 4] = [REVIEW_PLAN, REVIEW, REVIEW_PERSON, KIND_ASK];
/// The kinds a task of a small item is in once its own part is done (handed in, its 自查
/// passed): the small item's reviews after 交完成單 wait for every task to be in one.
const UNIT_HANDED: [&str; 3] = [REVIEW, REVIEW_PERSON, LOOKBACK];
/// The acts after which a small item may have no task left to hand in ([`Steps::after_act`]): a
/// task taken out of it, or the small item brought back with the open one put aside meanwhile.
const CHANGES_UNIT: [&str; 4] = [
    crate::dev_flow_split::ITEM_DEFER,
    crate::dev_flow_split::ITEM_UNDEFER,
    crate::dev_flow_split::ITEM_SKIP,
    crate::dev_flow_api::ITEM_MOVE,
];
/// The kinds a review that fails, or a 不對, sends a task back from, to the cell [`back_next`]
/// gives. (審做法 too sends back, to 寫做法 only: no done is handed in yet.)
const BACK_FROM: [&str; 4] = [REVIEW_SELF, REVIEW, REVIEW_PERSON, LOOKBACK];
/// The version of builtin 一般開發 the steps followed before rulebooks came (2.1: a step now
/// keeps the version its rules were read from, the latest at that moment).
pub const RULESET_VERSION: i64 = 1;
/// Between a step's own words and its cell's rules (2.1 §2).
pub const RULES_BREAK: &str = "\n\n";
/// How many seats pass a head before 合回 is lit (this version: 2, chosen at 組隊).
pub const REVIEWS_NEEDED: usize = 2;
/// The same line sent back this many times asks the person.
pub const SENT_BACK_ASK: usize = 3;
/// A step move's id: this and 16 hex digits.
pub const STEP_ID_PREFIX: &str = "dfm_";
/// A `head_seen` row's id: this and 16 hex digits.
pub const HEAD_SEEN_ID_PREFIX: &str = "dfv_";
/// The reason `dev_flow.ask` gives for a line sent back [`SENT_BACK_ASK`] times.
pub const ASK_SENT_BACK: &str = "sent_back_3";
/// The `event_id` of that ask is this and the failing review's id (one ask a review).
pub const ASK_EVENT_PREFIX: &str = "dev-flow:sent-back:";
/// A send-back note's send key: this and the failing review's id.
pub const BACK_KEY_PREFIX: &str = "flow-sendback:";
/// The send key of the words that a late review is there ([`Late`]): this and its ticket.
pub const LATE_KEY_PREFIX: &str = "flow-late:";
/// How many `not_ok` one step takes (2.4.4 §3, 18992 r2 L5).
pub const NOT_OK_MAX: i64 = 20;

/// Where a seat's copy comes from, as it is kept beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatCopy {
    /// Not read: nothing is said of it (R25).
    Unread,
    /// The seat has no copy of its own.
    No,
    /// The folder its copy comes off.
    Of(PathBuf),
}

/// The flow's own voice to a seat (`system:flow`): aibd's [`AibdCall`], a stand-in in tests.
pub trait Call: Send + Sync {
    /// A note to `seat`, sent once under `key` (the inbox keeps it for a seat not running).
    fn note(&self, seat: &str, text: &str, key: &str);
    /// The seat the note under `key` went to, once it went (18992 31t r1 L1); not sent, or not
    /// read: none.
    fn sent_to(&self, key: &str) -> Option<String>;
    /// The note sent before this comes back, for a caller that keeps whether it went (2.4.5 B);
    /// `Err` why not. Never called on an async thread.
    fn send_now(&self, seat: &str, text: &str, key: &str) -> Result<(), &'static str> {
        self.note(seat, text, key);
        Ok(())
    }
    /// The letter sent under `key` before, as it is now: a failed one did not reach the seat.
    fn letter(&self, _key: &str) -> Letter {
        Letter::None
    }
    /// The session the seat runs in now.
    fn session(&self, _seat: &str) -> Option<String> {
        None
    }
    /// The time a call is judged at.
    fn now(&self) -> String {
        crate::sessions::now_rfc3339()
    }
    /// Whether the seat may be told to work the flow now: the plugin on, the seat there and of a
    /// mode that may. None: not read.
    fn may(&self, _seat: &str) -> Option<bool> {
        Some(true)
    }
    /// Whether the seat is in no turn now.
    fn idle(&self, _seat: &str) -> bool {
        true
    }

    /// Whether 合回 could ever take the seat's work into this machine's folders (2.4.5 B). None:
    /// not read.
    fn mergeable(&self, _seat: &str) -> Option<bool> {
        Some(true)
    }
    /// Whether the seat was put away (not read: not said, R25).
    fn gone(&self, _seat: &str) -> bool {
        false
    }
    /// Where the seat's own copy comes from (做法 r9 §3, r10 §6).
    fn copy_of(&self, _seat: &str) -> SeatCopy {
        SeatCopy::Unread
    }
    /// The seat's copy came off another folder than the project's, `kept`
    /// ([`crate::dev_flow_folder::off_another`]).
    fn off_another(&self, seat: &str, kept: &FolderRow) -> bool;
    /// Whether a letter that calls a seat to `item` went is news: the pages read again.
    fn untold(&self, _item: &str) {}
    /// `job` run off this thread; a stand-in runs it here.
    fn later(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

/// What became of a letter ([`Call::letter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Letter {
    /// None was sent under that key.
    None,
    /// Not written to any session yet: it goes when the seat's turn ends or it starts.
    Waits,
    /// Written to this session of the seat (none: the row does not say).
    There { session: Option<String> },
    /// It could not be given to the seat, and why.
    Failed(String),
    /// Not read.
    Unread,
}

/// [`Letter`] of a message's row.
fn letter_of(row: &aib_store::MessageRow) -> Letter {
    let item = &row.item;
    if item.get("failed").and_then(Value::as_bool) == Some(true) {
        let code = item.get("failed_code").and_then(Value::as_str);
        return Letter::Failed(code.unwrap_or("not_written").to_owned());
    }
    // one written and not confirmed is queued too, and is never written again: it does not wait
    if crate::seat_send::waits_to_be_written(row) {
        return Letter::Waits;
    }
    let session = item.get("session_id").and_then(Value::as_str);
    Letter::There {
        session: session.map(str::to_owned),
    }
}

/// [`crate::seat_send::flow_send`] on aibd's runtime.
pub struct AibdCall {
    pub st: crate::api::AppState,
    pub rt: tokio::runtime::Handle,
}

impl Call for AibdCall {
    fn note(&self, seat: &str, text: &str, key: &str) {
        let st = self.st.clone();
        let (seat, text, key) = (seat.to_owned(), text.to_owned(), key.to_owned());
        self.rt.spawn(async move {
            match crate::seat_send::flow_send(&st, &seat, &text, &key).await {
                Ok(s) => tracing::info!(
                    seat = %seat,
                    state = %s.state,
                    again = s.again,
                    "dev-flow: the flow's note sent"
                ),
                Err(code) => {
                    tracing::warn!(seat = %seat, code, "dev-flow: the flow's note not sent")
                }
            }
        });
    }

    /// The messages database's row the flow wrote under `key` (the row `flow_send` answers
    /// again): its `seat:<id>`. Called off the async threads.
    fn sent_to(&self, key: &str) -> Option<String> {
        match self.st.messages.by_idem(crate::seat_send::FLOW_FROM, key) {
            Ok(row) => row.and_then(|r| r.to_key.strip_prefix("seat:").map(str::to_owned)),
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: whether a note went is not read");
                None
            }
        }
    }

    fn send_now(&self, seat: &str, text: &str, key: &str) -> Result<(), &'static str> {
        let sent = crate::seat_send::flow_send(&self.st, seat, text, key);
        self.rt.block_on(sent).map(drop)
    }

    /// The library's row under `key`: `failed` stands on it from the moment it could not be
    /// written ([`crate::seat_send::settled_item`]) until the person lets it go again.
    fn letter(&self, key: &str) -> Letter {
        let from = crate::seat_send::FLOW_FROM;
        let row = match self.st.messages.by_idem(from, key) {
            Ok(row) => row,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: whether a letter went is not read");
                return Letter::Unread;
            }
        };
        row.map_or(Letter::None, |r| letter_of(&r))
    }

    fn session(&self, seat: &str) -> Option<String> {
        self.st.sessions.live_session(seat)
    }

    fn may(&self, seat: &str) -> Option<bool> {
        if !crate::dev_flow::plugin_on() {
            return Some(false);
        }
        let here = match self.st.store.seat(seat) {
            Ok(s) => s.is_some_and(|s| s.state != aib_store::ARCHIVED),
            Err(_) => return None,
        };
        let mode = self.st.store.seat_meta(seat).ok()?.and_then(|m| m.mode);
        Some(here && crate::dev_flow_read::flow_mode_may(mode.as_deref()))
    }

    fn idle(&self, seat: &str) -> bool {
        !self.st.sessions.in_turn(seat)
    }

    fn mergeable(&self, seat: &str) -> Option<bool> {
        crate::seats::mergeable(&self.st.store, seat)
    }

    fn gone(&self, seat: &str) -> bool {
        archived(&self.st.store, seat)
    }

    fn copy_of(&self, seat: &str) -> SeatCopy {
        crate::seats::copy_of(&self.st.store, seat)
    }

    fn off_another(&self, seat: &str, kept: &FolderRow) -> bool {
        crate::dev_flow_folder::off_another(&self.st.store, seat, kept)
    }

    fn untold(&self, item: &str) {
        let project = crate::dev_flow::opened().ok().and_then(|db| {
            let i = db.item(item).ok().flatten()?;
            Some(i.project)
        });
        if let Some(p) = project {
            let at = crate::sessions::now_rfc3339();
            crate::dev_flow_custom::tell_call(&self.st.store, item, &p, &at);
        }
    }

    fn later(&self, job: Box<dyn FnOnce() + Send>) {
        self.rt.spawn_blocking(job);
    }
}

/// What a [`Steps`] is made of.
pub struct Parts {
    pub db: Arc<FlowDb>,
    pub store: Arc<Store>,
    pub keeper: Option<Arc<Keeper>>,
    pub resource: Option<Arc<Resource>>,
    pub inspect: Arc<dyn Inspect>,
    pub call: Arc<dyn Call>,
}

/// The step machine of this aibd.
pub struct Steps {
    db: Arc<FlowDb>,
    store: Arc<Store>,
    keeper: Option<Arc<Keeper>>,
    resource: Option<Arc<Resource>>,
    inspect: Arc<dyn Inspect>,
    call: Arc<dyn Call>,
    /// What each seat is called to do (2.4.5 B): every call to a seat goes by it.
    desk: Arc<Desk>,
    /// The seats' inboxes the fifth cell reads (3.2.3), set once at start; none: not wired
    /// (a test's machine), and no letter holds a claim.
    inbox: OnceLock<Arc<dyn Inbox>>,
}

static STEPS: OnceLock<Arc<Steps>> = OnceLock::new();

/// aibd's step machine, once started; none: tickets are not taken (503, R25).
pub fn steps() -> Option<Arc<Steps>> {
    STEPS.get().cloned()
}

/// At start, after the file, the spans and the wait for space (server): the machine, and the
/// wait for space's [`Mover`] set to it.
pub fn start(st: crate::api::AppState) {
    let Ok(db) = crate::dev_flow::opened() else {
        return;
    };
    let hooks = crate::seats::seat_git_hooks(st.sessions.private_dir());
    let inspect = tk::AibdInspect {
        store: st.store.clone(),
        hooks,
    };
    let inbox = Arc::new(crate::dev_flow_lookback::AibdInbox {
        db: st.messages.clone(),
        store: st.store.clone(),
    });
    let parts = Parts {
        db,
        store: st.store.clone(),
        keeper: crate::dev_flow_time::keeper(),
        resource: crate::dev_flow_resource::resource(),
        inspect: Arc::new(inspect),
        call: Arc::new(AibdCall {
            st,
            rt: tokio::runtime::Handle::current(),
        }),
    };
    // 7.1.2 6.5: the machine asks the keeper before every ticket; said once here when it is not
    // joined at start (a write the start's joining refused), so the 503s have their reason
    if let Some(k) = &parts.keeper {
        if !k.joined().unwrap_or(false) {
            tracing::warn!("dev-flow: the spans a stop left are not joined; no ticket till then");
        }
    }
    let s = Steps::new(parts);
    s.set_inbox(inbox);
    if let Some(r) = crate::dev_flow_resource::resource() {
        r.set_mover(Arc::clone(&s) as Arc<dyn Mover>);
    }
    let _ = STEPS.set(s);
}

/// The plugin switched on (`plugins_page::set`, after the spans' own switch; 18992 31t r1 L3):
/// what a start with it off did not make is made now ([`Steps::made_again`]), and a held turn's
/// note a stop lost is sent (3.4.5, 18992 r1 L2: [`crate::dev_flow_queue::Queue::held_again`]).
/// Only this switch moves it, never a timer (R2).
pub fn switched_on() {
    receipt::caught_up();
    if let Some(s) = steps() {
        s.made_again();
    }
    if let Some(q) = crate::dev_flow_queue::queue() {
        q.held_again();
    }
}

/// What the item read says of a 不對's note (18992 31t r1 L1 / L2): the seat it reached and that
/// seat's name (none: not yet), and whether the writer the 不對 names is archived now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackSeen {
    pub to: Option<String>,
    pub to_name: Option<String>,
    pub writer_archived: bool,
}

/// `seat` archived in the main database (not read: not said, R25).
pub(crate) fn archived(store: &Store, seat: &str) -> bool {
    matches!(store.seat(seat), Ok(Some(s)) if s.state == aib_store::ARCHIVED)
}

/// Why a ticket is not filed: a refusal of the file's (as the store says it), an answer with
/// its body, or a read that failed.
#[derive(Debug, Clone)]
pub(crate) enum Stop {
    Flow(FlowRefused),
    Answer(StatusCode, Value),
    Failed(Refused),
}

fn rd<T>(r: aib_store::Result<T>) -> Result<T, Stop> {
    r.map_err(|e| Stop::Failed(crate::dev_flow::read_failed(e)))
}

/// `got`; none: it is not taken now, and when that is for something not read the log says so
/// (18992 on e031c9f89 L2: else the small item `minor` waits and nobody knows).
fn read_or_said<T>(got: Result<T, Stop>, minor: &str) -> Option<T> {
    match got {
        Ok(v) => Some(v),
        Err(Stop::Failed(r)) => {
            tracing::warn!(code = %r.code, %minor, "dev-flow: not read, a due review not begun");
            None
        }
        Err(_) => None,
    }
}

fn answer(status: StatusCode, code: &str, message: &str, more: Value) -> Stop {
    let mut v = json!({ "code": code, "message": message });
    if let (Some(o), Some(m)) = (v.as_object_mut(), more.as_object()) {
        o.extend(m.clone());
    }
    Stop::Answer(status, v)
}

fn wrong_cell(cell: Option<&str>) -> Stop {
    answer(
        StatusCode::CONFLICT,
        "wrong_cell",
        "this ticket does not move the task from the cell it is in",
        json!({ "cell": cell }),
    )
}

/// 403 `guard_is_owner_only`: the task stands at the 問你 before the person's own cell.
fn guard_stop(cell: Option<&str>) -> Stop {
    let r = crate::dev_flow_custom::guard_owner_only();
    answer(r.status, r.code, &r.message, json!({ "cell": cell }))
}

/// R25: a field AIB could not check, and the ticket is not filed.
fn cannot_stop(f: &tk::Fields) -> Result<(), Stop> {
    let cannot = f.cannot();
    if cannot.is_empty() {
        return Ok(());
    }
    let fields: serde_json::Map<String, Value> = cannot
        .into_iter()
        .map(|(n, why)| (n.to_owned(), json!(why)))
        .collect();
    let mut more = json!({ "fields": fields });
    if let Some(why) = more["fields"][TEST_RUNS].as_str() {
        more["says"] = json!(tk::commands_unread_says(why));
    }
    Err(answer(
        StatusCode::CONFLICT,
        "cannot_check",
        "AIB could not check this itself, so the ticket is not filed (沒辦法核)",
        more,
    ))
}

/// What a ticket or a record kept says; one that does not read back is 沒辦法核, never taken as
/// asking for nothing (R25; afb95 on 7742a6679 L1).
fn read_back<T>(field: &'static str, got: Option<T>) -> Result<T, Stop> {
    got.ok_or_else(|| {
        let why = tk::cannot(&crate::seat_worktree::CannotCheck::RecordUnreadable);
        match cannot_stop(&tk::Fields(vec![(field, why)])) {
            Err(stop) => stop,
            Ok(()) => Stop::Failed(crate::dev_flow::not_finished()),
        }
    })
}

/// Why a hand-in was not taken ([`HAND_IN_REFUSED`]): it brings Python files, or what it brings
/// could not be read.
pub const BRINGS_PYTHON: &str = "python";
pub const NOT_READ: &str = "not_read";
pub const RUNS_NOT_READ: &str = "runs_not_read";
/// The done's field of the test runs heard.
const TEST_RUNS: &str = "test_runs";
/// The runs the person set aside, where they cannot be read (2.1.5).
const RUNS_ASIDE: &str = "runs_aside";

/// The `aggregate_id` of an item's hand-ins not taken.
pub fn not_taken_of(item: &str) -> String {
    format!("dev-flow:hand-in:{item}")
}

/// The most files a refusal names one by one.
const REFUSED_NAMED: usize = 50;

/// Every rule of `need` is in one of the lists `said`; else 400 `rules_short` naming the others.
fn rules_in(need: &[&str], said: &[&[String]]) -> Result<(), Stop> {
    let missing = tk::rules_missing(need, said);
    if missing.is_empty() {
        return Ok(());
    }
    Err(answer(
        StatusCode::BAD_REQUEST,
        "rules_short",
        "the ticket's rules lack some this cell asks for: check the work against them too",
        json!({ "missing": missing }),
    ))
}

/// A span's `who` for a seat (as the act's own key and the wait for space say it).
fn who_of(seat: &str) -> String {
    format!("seat:{seat}")
}

/// A ticket being filed, as the act read it.
pub struct Filing<'a> {
    pub item: &'a ItemRow,
    pub kind: TicketKind,
    pub filer: &'a Filer,
    pub id: &'a str,
    pub body: &'a str,
    /// The ticket a review says it read (2.4.5 §2b); none: not asked (a claim, a done).
    pub about: Option<&'a str>,
    pub now: &'a str,
}

/// A move from cell to cell, worked by `seat`: the span it begins and whether it may end the
/// seat's span on another task (a seat that took its next task is not pulled back by a review).
/// The cells by key, each with its kind (2.2: a rulebook's own keys), and the 補審 it walks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    from: String,
    to: String,
    seat: String,
    from_kind: String,
    to_kind: String,
    backfill: Option<String>,
    /// [`StepWrite::over`].
    over: Vec<String>,
    /// The failing review that sends it back: its ticket and step are written together, so the
    /// step's words take its lines from here, not from the file (001c4 int12).
    failed: Option<Back>,
    /// It sends work already handed in back ([`is_back`]; from the person's own cell or its 問你,
    /// [`Steps::ready_move`] says it).
    back: bool,
    /// The seat that worked the cell left, when another one works the next ([`Steps::worked_by`]):
    /// its spans on this task end, and `seat`'s on other tasks go on.
    passed: Option<String>,
    /// `seat` is not the one whose ticket or report moves the task ([`Steps::worked_by`] put it
    /// there): what it does elsewhere goes on.
    given: bool,
}

/// Whose ticket or report takes a task on ([`Steps::worked_by`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MovedBy {
    /// The seat the move names: it is made as that seat acts.
    Itself,
    /// A report kept before: the seat that works the cell the task leaves.
    Report,
    /// A ticket kept before: the task's writer.
    HandIn,
}

impl Move {
    /// A move from `from` (of kind `kind`) to the cell [`Steps::next_of`] found.
    fn to_next(from: &str, kind: &str, next: Next, seat: &str) -> Move {
        Move {
            from: from.to_owned(),
            to: next.key,
            seat: seat.to_owned(),
            back: is_back(kind, &next.kind),
            from_kind: kind.to_owned(),
            to_kind: next.kind,
            backfill: next.backfill,
            over: next.over,
            failed: None,
            passed: None,
            given: false,
        }
    }

    /// The writer works its own cells; in 審做法, 審成果 and 你審 its task waits.
    fn kind(&self) -> SpanKind {
        if WAIT_KINDS.contains(&self.to_kind.as_str()) {
            SpanKind::Wait
        } else {
            SpanKind::Work
        }
    }

    /// The writer's own ticket or report moved it (a claim, a done, a done handed in again, its
    /// 自查, its own cell done): its span in hand ends here.
    fn steals(&self) -> bool {
        if self.given {
            return false;
        }
        let own = matches!(
            self.from_kind.as_str(),
            CLAIM | PLAN | CODE | REVIEW_SELF | KIND_CUSTOM
        );
        own || (self.to_kind == REVIEW && self.from_kind == LOOKBACK)
    }

    /// A review that failed, or the person's 不對, takes the task back to 寫做法 or 寫程式.
    fn sent_back(&self) -> bool {
        self.back
    }
}

/// The failing review that sent its task back last, of an item's `checks` in their order: of two
/// on one ticket the first, the other came late ([`Late`]).
pub(crate) fn moved_by_fail(checks: &[CheckRow]) -> Option<&CheckRow> {
    let failed = |c: &&CheckRow| c.verdict.as_deref() == Some(tk::FAIL);
    let last = checks.iter().rev().find(failed)?;
    let same = |c: &&CheckRow| c.about.is_some() && c.about == last.about;
    checks.iter().filter(failed).find(same).or(Some(last))
}

/// What a task's next cell is looked for with (2.2 做法 r3 §2).
#[derive(Debug, Clone, Copy, Default)]
struct Way {
    /// The task's done is filed after its last claim: `code` is passed over.
    past_code: bool,
    /// This move is a hand-in (a done): a small item's review walked before it is due again.
    hand_in: bool,
    /// Every other task of the small item is past its own part ([`UNIT_HANDED`]): the small
    /// item's reviews after 交完成單 are due.
    all: bool,
    /// The done this move hands in is not filed yet: what the person said ahead of it counts
    /// ([`FlowDb::not_runs`]).
    unfiled: bool,
}

/// The cell a move goes to: its key and kind, the 補審 it walks (`backfill_steps`), and the cells
/// it goes past by the person's word ([`StepWrite::over`]).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Next {
    key: String,
    kind: String,
    backfill: Option<String>,
    over: Vec<String>,
}

impl Next {
    fn at(c: &Cell, backfill: Option<String>) -> Next {
        Next {
            key: c.key.clone(),
            kind: c.kind.clone(),
            backfill,
            over: Vec::new(),
        }
    }
}

/// A task's place: the latest cells of the rulebook it follows, the cells of the version its
/// last step was taken under (the latest when it has none), its cell's key and kind.
struct Where {
    cells: Vec<Cell>,
    old: Vec<Cell>,
    key: Option<String>,
    kind: Option<String>,
    /// The last step's id.
    last: Option<String>,
}

impl Where {
    /// The task's own steps, oldest first ([`rb::walks_of`]).
    fn mine(&self, snap: &Snapshot, item: &str) -> Vec<rb::Walk> {
        rb::walks_of(snap, &[item], &[self.old.as_slice(), self.cells.as_slice()])
    }

    /// The words the setting `key` of the latest cells of `kind` holds (2.1.5): of the one the
    /// task is in, or, in none of them, of every one (afb95 on 7742a6679 N3).
    fn words<'a>(&'a self, kind: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
        let of_kind = move |c: &&Cell| c.kind == kind;
        let mut all = self.cells.iter().filter(of_kind);
        let here = all.find(|c| Some(&c.key) == self.key.as_ref());
        let cells = self.cells.iter().filter(of_kind);
        let cells = cells.filter(move |c| here.is_none_or(|h| h.key == c.key));
        let words = cells.flat_map(move |c| words_of(&c.settings, key));
        words.map(String::as_str)
    }
}

/// The tasks a seat writes and has not handed in ([`Steps::open_elsewhere`]).
#[derive(Debug, Default)]
struct OpenTasks {
    code: Vec<String>,
    /// Sent back to 寫做法.
    plan: Vec<String>,
    /// Handed in, and waiting for its tester or with it (2.4.6).
    tested: Vec<String>,
}

impl OpenTasks {
    /// What it has in its own hand.
    fn all(self) -> Vec<String> {
        self.code.into_iter().chain(self.plan).collect()
    }
}

/// Another task of a small item, the kind of the cell it is in and its last step (none: not
/// claimed yet).
struct Other {
    id: String,
    kind: Option<String>,
    last: Option<String>,
}

/// A send-back the step's words name: a failing review's or the person's 「不對」's (`person`),
/// its ticket and the lines that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Back {
    ticket: String,
    lines: Vec<i64>,
    person: bool,
}

/// What follows a ticket once it is written: its step's event, the spans' marks, the calls.
#[derive(Debug, Default)]
pub struct After {
    step: Option<StepRow>,
    planned: Option<Planned>,
    /// The kinds of the cells the step left and reached (what its calls are made by).
    from_kind: String,
    to_kind: String,
    /// The wait of 等你 the ticket brought ([`TicketExtra::wait`]): its event, when it was new.
    wait: Option<String>,
    /// The step an `ok` is held from for want of space (2.4.4): looked at again once its row is
    /// there ([`Steps::held_ok`]).
    held: Option<Step>,
    /// A review that came after another had moved its task ([`Late`]).
    late: Option<Late>,
}

/// A review of the same ticket as the one that moved the task, handed in after it: both seats
/// were called at once. It is kept beside the first and moves nothing; one that fails is said to
/// the seat that writes the task.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Late {
    item: String,
    ticket: String,
    /// Who is told; none: it passed, or nobody writes the task.
    tell: Option<String>,
}

impl After {
    /// Whether the ticket is a review that came late ([`Late`]).
    pub fn late(&self) -> bool {
        self.late.is_some()
    }
}

/// The words that say a late review is there: ids only (R32); none: one is not of its shape.
fn late_words(late: &Late) -> Option<String> {
    if !crate::dev_flow_resume::note_shape_ok(&late.item, CLAIM, Some(&late.ticket)) {
        return None;
    }
    let (item, ticket) = (&late.item, &late.ticket);
    Some(format!(
        "{item} 任務又來一張沒過的審查單 {ticket}:兩位同時在審,這一位交得晚。改的時候兩張一起看。\
         用 dev_flow 工具:do=task_read 看這一項的 reviews"
    ))
}

/// What a ticket brings into its transaction ([`TicketExtra`]: the act adds a claim's need),
/// and what follows it ([`Steps::filed`]).
#[derive(Debug)]
pub struct Prepared {
    pub extra: TicketExtra,
    pub after: After,
}

/// A report of the person's own cell, as the act read it ([`Steps::cell_report`]).
pub(crate) struct Reporting<'a> {
    pub(crate) item: &'a ItemRow,
    pub(crate) step: &'a str,
    pub(crate) seat: &'a str,
    /// `ok` or `not_ok`, as the act checked it.
    pub(crate) result: &'a str,
    pub(crate) said: &'a str,
    /// The receipt it names (2.4.6).
    pub(crate) run: Option<&'a str>,
    pub(crate) id: &'a str,
    pub(crate) now: &'a str,
}

/// The custom cell a task stands in, read for its writer ([`Steps::own_cell`]).
pub(crate) struct OwnCell {
    w: Where,
    pub(crate) step: String,
    pub(crate) cell: String,
    pub(crate) version: i64,
}

/// Whose test runs AIB hears in a cell ([`Steps::heard_of`]).
struct HeardOf {
    seat: String,
    since: String,
    knives: bool,
}

/// The runs of `rows`, as [`tk::Ran::run`] names them.
fn runs_aside(rows: &[RunAsideRow]) -> Vec<String> {
    rows.iter().map(|r| r.run.clone()).collect()
}

/// A review not filed yet, counted as if it were (the review that lights 合回 moves its task).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vote {
    pub seat: String,
    pub head: String,
    pub pass: bool,
}

/// Whether 合回 is lit for an item now, and why (§5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeState {
    /// The item's latest done ticket.
    pub done: Option<String>,
    /// Its head: the one the passes count on and 合回 merges.
    pub head: Option<String>,
    pub need: usize,
    /// The seats whose pass counts, in the order they last reviewed.
    pub passed: Vec<String>,
    /// The seats in the review list with no review on this head yet, or whose last one failed an
    /// earlier done on it: handed in again with no new commit, it is theirs to review (等 … 審).
    pub waiting: Vec<String>,
    pub lit: bool,
    /// The done's writer (its own field, else who filed it): whose head is read now (6.3).
    pub writer: Option<String>,
}

impl MergeState {
    pub fn json(&self) -> Value {
        json!({
            "done": self.done,
            "head": self.head,
            "need": self.need,
            "passed": self.passed,
            "waiting": self.waiting,
            "lit": self.lit,
        })
    }
}

/// The writer a done names (AIB's own field), else who filed it.
pub fn writer_of_done(done: &TicketRow, checks: Option<&str>) -> String {
    let v: Value = checks
        .and_then(|c| serde_json::from_str(c).ok())
        .unwrap_or(Value::Null);
    v["writer"]["value"]
        .as_str()
        .map_or_else(|| done.who.clone(), str::to_owned)
}

/// Where the person's last 不對 (`said_no`, its ticket) is among the item's tickets `ids`, oldest
/// first; `true` when one was said and its ticket is not there: 合回 is not lit then (afb95 2.3.5
/// N1, R25).
pub(crate) fn place_of_no(said_no: Option<&str>, ids: &[&str]) -> (Option<usize>, bool) {
    let at = said_no.and_then(|no| ids.iter().position(|id| *id == no));
    (at, said_no.is_some() && at.is_none())
}

fn commits_of(all: &[crate::dev_flow_brings::Early]) -> Vec<String> {
    all.iter().map(|e| e.commit.clone()).collect()
}

/// §5: 合回 lit or not for `item` at this moment, with `vote` counted as filed.
pub fn merge_state(db: &FlowDb, item: &str, vote: Option<&Vote>) -> aib_store::Result<MergeState> {
    let mut out = MergeState {
        need: REVIEWS_NEEDED,
        ..MergeState::default()
    };
    let Some(done) = db.latest_done(item)? else {
        return Ok(out);
    };
    out.done = Some(done.id.clone());
    let check = db.check(&done.id)?;
    let writer = writer_of_done(&done, check.as_ref().map(|c| c.checks.as_str()));
    out.writer = Some(writer.clone());
    let listed = check.as_ref().and_then(|c| tk::early_of(&c.checks));
    let Some(head) = check.and_then(|c| c.head) else {
        return Ok(out);
    };
    // aeb5c r2 L1: the review list as it is now, not as it was when each review was filed
    let reviewers = db.seats(item, Role::Review)?;
    let writers = db.seats(item, Role::Write)?;
    let tickets = db.tickets_of(item)?;
    // 2.3.5: a done the person said 不對 to is handed in again first, whoever passed it, and what
    // was passed before that 不對 does not count on the next done, its head the same or not
    let said_no = db.last_sendback(item)?.map(|b| b.id);
    let ids: Vec<&str> = tickets.iter().map(|t| t.id.as_str()).collect();
    let (back, lost) = place_of_no(said_no.as_deref(), &ids);
    let before_back = |id: &str| back.is_some_and(|at| tickets[..at].iter().any(|t| t.id == id));
    let sent_back = before_back(&done.id);
    let who: HashMap<String, String> = tickets
        .iter()
        .map(|t| (t.id.clone(), t.who.clone()))
        .collect();
    let claims: Vec<String> = tickets
        .iter()
        .filter(|t| t.kind == TicketKind::Claim.as_str())
        .map(|t| t.id.clone())
        .collect();
    let checks = db.checks_of(item)?;
    // r10b, afb95 on 44092c195 L1: a review of a done that does not list all the latest one does
    // did not see it
    let unshown = |id: &str| match (&listed, checks.iter().find(|c| c.ticket == id)) {
        (Some(want), Some(c)) => !tk::lists_all(&c.checks, want),
        _ => false,
    };
    let mut votes: Vec<(String, bool, bool)> = Vec::new();
    for c in checks.iter().filter(|c| c.verdict.is_some()) {
        // 2.2: a review of a plan (審做法, about a claim) is not a review of the work
        if c.about.as_ref().is_some_and(|a| claims.contains(a)) {
            continue;
        }
        if !sent_back && c.about.as_deref().is_some_and(before_back) {
            continue;
        }
        if c.about.as_deref().is_some_and(unshown) {
            continue;
        }
        // aeb5c r1 L1: a pass on an older head is not a pass on this one
        if c.head.as_deref() != Some(head.as_str()) {
            continue;
        }
        let Some(seat) = who.get(&c.ticket) else {
            continue;
        };
        let pass = c.verdict.as_deref() == Some(tk::PASS);
        votes.push((seat.clone(), pass, c.about.as_ref() == Some(&done.id)));
    }
    if let Some(v) = vote.filter(|v| v.head == head) {
        votes.push((v.seat.clone(), v.pass, true));
    }
    // (c) a seat's last review on this head is its only one
    let mut last: Vec<(String, bool, bool)> = Vec::new();
    for v in votes {
        last.retain(|(s, _, _)| *s != v.0);
        last.push(v);
    }
    let reviewed: Vec<String> = last
        .iter()
        .filter(|(_, pass, this)| *pass || *this)
        .map(|(s, _, _)| s.clone())
        .collect();
    out.passed = last
        .into_iter()
        .filter(|(_, pass, _)| *pass)
        .map(|(s, _, _)| s)
        // (b) in the review list now, and not who wrote it
        .filter(|s| reviewers.contains(s))
        .filter(|s| !writers.contains(s) && *s != writer && *s != done.who)
        .collect();
    out.waiting = reviewers
        .iter()
        // who handed it in never reviews it, named to write it still or not (afb95 N1)
        .filter(|r| **r != writer && **r != done.who)
        .filter(|r| !writers.contains(r) && !reviewed.contains(r))
        .cloned()
        .collect();
    // (a) different seats, as many as the rules want
    out.lit = !lost && !sent_back && out.passed.len() >= out.need;
    out.head = Some(head);
    Ok(out)
}

/// 2.4.5 B (18992 M2, aeb5c M1): the latest done of `item`, in a cell of `kind`, passed and the
/// task is in 回頭看: what its writer commits since is other work, and a review that comes late
/// does not call it back. Still in 審成果 (lit by a change of the review list alone) it is not:
/// the review that moves it on has to meet the head handed in.
pub(crate) fn settled(db: &FlowDb, item: &str, kind: &str) -> aib_store::Result<bool> {
    Ok(kind == LOOKBACK && merge_state(db, item, None)?.lit)
}

/// How many times each line of 怎麼試 was sent back on `item` (by number, in number order).
pub fn sent_back(db: &FlowDb, item: &str) -> aib_store::Result<Vec<(i64, usize)>> {
    let fails: Vec<(String, Option<String>)> = db
        .checks_of(item)?
        .into_iter()
        .filter(|c| c.verdict.as_deref() == Some(tk::FAIL))
        .map(|c| (c.ticket, c.about))
        .collect();
    let mut out: Vec<(i64, usize)> = Vec::new();
    // two that fail one ticket sent it back once
    let mut said: HashSet<(Option<String>, i64)> = HashSet::new();
    for t in db.tickets_of(item)? {
        let Some((_, about)) = fails.iter().find(|(id, _)| *id == t.id) else {
            continue;
        };
        for n in tk::failed_of(&t.body) {
            if about.is_some() && !said.insert((about.clone(), n)) {
                continue;
            }
            match out.iter_mut().find(|(m, _)| *m == n) {
                Some(e) => e.1 += 1,
                None => out.push((n, 1)),
            }
        }
    }
    out.sort_unstable();
    Ok(out)
}

/// The item's review as `GET items/{id}` carries it: 合回 lit or not, who passed, who is waited
/// for, and the lines sent back how often.
pub fn review_view(db: &FlowDb, item: &str) -> aib_store::Result<Value> {
    let state = merge_state(db, item, None)?;
    view_of(db, item, &state)
}

fn view_of(db: &FlowDb, item: &str, state: &MergeState) -> aib_store::Result<Value> {
    let mut v = state.json();
    let back: Vec<Value> = sent_back(db, item)?
        .into_iter()
        .map(|(n, times)| json!({ "n": n, "times": times }))
        .collect();
    v["sent_back"] = json!(back);
    Ok(v)
}

/// What the writer's head read now says of a lit 合回 (7.1.2 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadNow {
    /// The head the passes are on: lit as it was.
    Same,
    /// Committed after the passes (審過之後又改了): not lit, the done is handed in again.
    Moved,
    /// Not read (no step machine, the copy's `.git` not plain, a link, too big): not lit (R25).
    Unread,
}

/// 7.1.2 6.3: the review as the item read gives it, with the writer's head read now when 合回
/// would be lit ([`Inspect::head_now`]: the copy's `.git` read as plain files, no git, no link
/// followed, bounded). Another head than the one the passes are on: `moved` true and `lit`
/// false; not read: `lit` false and `now_unread` true (R25). A hint only (afb95 N1): what 合回
/// merges is still the head kept under the done's ref, and the seat's merge checks it again
/// (`head_moved`).
pub fn review_now(
    db: &FlowDb,
    item: &str,
    inspect: Option<&dyn Inspect>,
) -> aib_store::Result<Value> {
    let state = merge_state(db, item, None)?;
    let mut v = view_of(db, item, &state)?;
    let now = match (&state.head, &state.writer) {
        (Some(head), Some(writer)) if state.lit => Some(match inspect {
            Some(i) => match i.head_now(writer) {
                Ok(n) if n == *head => HeadNow::Same,
                Ok(_) => HeadNow::Moved,
                Err(_) => HeadNow::Unread,
            },
            None => HeadNow::Unread,
        }),
        _ => None,
    };
    v["moved"] = json!(now == Some(HeadNow::Moved));
    v["now_unread"] = json!(now == Some(HeadNow::Unread));
    if matches!(now, Some(HeadNow::Moved | HeadNow::Unread)) {
        v["lit"] = json!(false);
    }
    Ok(v)
}

/// Every ticket's AIB-filled fields as `GET items/{id}` carries them: `{ticket: checks}`.
pub fn checks_view(db: &FlowDb, item: &str) -> aib_store::Result<Value> {
    let mut m = serde_json::Map::new();
    for c in db.checks_of(item)? {
        let checks: Value = serde_json::from_str(&c.checks).unwrap_or(Value::Null);
        m.insert(
            c.ticket.clone(),
            json!({ "head": c.head, "about": c.about, "verdict": c.verdict, "fields": checks }),
        );
    }
    Ok(Value::Object(m))
}

impl Steps {
    /// What this machine reads the seats' work with (the item read's head now, 7.1.2 6.3).
    pub fn inspect(&self) -> &dyn Inspect {
        &*self.inspect
    }

    pub fn new(p: Parts) -> Arc<Self> {
        Arc::new(Steps {
            desk: Desk::new(Arc::clone(&p.db), Arc::clone(&p.call)),
            db: p.db,
            store: p.store,
            keeper: p.keeper,
            resource: p.resource,
            inspect: p.inspect,
            call: p.call,
            inbox: OnceLock::new(),
        })
    }

    /// The seats' inboxes the fifth cell reads (3.2.3); set once (a second is not taken).
    pub fn set_inbox(&self, inbox: Arc<dyn Inbox>) {
        self.desk.set_inbox(Arc::clone(&inbox));
        if self.inbox.set(inbox).is_err() {
            tracing::warn!("dev-flow: the inbox was set already");
        }
    }

    /// What became of a receipt, kept ([`receipt::keep`]): the seats' calls are looked at, and
    /// the pages hear of the tasks that may wait for it. Whether it was new.
    pub(crate) fn receipt(&self, r: ReceiptRow) -> aib_store::Result<bool> {
        let (seat, at) = (r.seat.clone(), r.at.clone());
        if !receipt::keep(&self.db, r)? {
            return Ok(false);
        }
        // it is kept: the seats are looked at, whether or not the list of tasks reads
        let waited = receipt::waited_by(&self.db, &seat).unwrap_or_else(|e| {
            tracing::warn!(error = %e, seat = %seat, "dev-flow: what waits for a receipt not read");
            Vec::new()
        });
        for (item, project) in waited {
            crate::dev_flow_custom::tell_receipt(&self.store, &item, &project, &at);
        }
        self.desk().everyone();
        Ok(true)
    }

    /// What each seat is called to do.
    pub fn desk(&self) -> &Arc<Desk> {
        &self.desk
    }

    /// Why each letter `seat` has still to get did not go, oldest first.
    pub(crate) fn untold_of(&self, seat: &str) -> aib_store::Result<Vec<&'static str>> {
        let all = self.db.calls_untold()?.into_iter();
        Ok(all
            .filter(|(c, _)| c.seat == seat)
            .map(|(_, w)| w)
            .collect())
    }

    /// Tells `seat` of the notes that wait for it, when it is idle (3.3.3 補 r5 L3).
    pub fn wake_for_notes(&self, seat: &str) {
        let at = crate::sessions::now_rfc3339();
        let told = crate::dev_flow_notes::wake(&self.db, &self.store, &*self.call, seat, &at);
        if let Err(e) = told {
            tracing::warn!(error = %e, seat = %seat, "dev-flow: a seat's notes not looked at");
        }
    }

    /// A note was written on `item`: the seats that write for it are told, off this thread.
    pub fn note_put(self: &Arc<Self>, item: &str) {
        let (steps, item) = (Arc::clone(self), item.to_owned());
        self.call
            .later(Box::new(move || match steps.db.writers_under(&item) {
                Ok(seats) => seats.iter().for_each(|s| steps.wake_for_notes(s)),
                Err(e) => tracing::warn!(error = %e, "dev-flow: whom a note goes to not read"),
            }));
    }

    /// The seats' inboxes, once set.
    pub fn inbox(&self) -> Option<Arc<dyn Inbox>> {
        self.inbox.get().cloned()
    }

    /// The seat that writes the task a claim or a done is filed on: the filing seat (named to
    /// write it, as [`FlowDb::may_file`] said), or for the person's page the seat named first.
    fn writer_of(&self, f: &Filing<'_>) -> Result<String, Stop> {
        match f.filer {
            Filer::Seat(s) => Ok(s.clone()),
            Filer::Person => rd(self.db.seats(&f.item.id, Role::Write))?
                .first()
                .cloned()
                .ok_or_else(|| {
                    answer(
                        StatusCode::CONFLICT,
                        "no_writer",
                        "no seat writes this task; name one first",
                        json!({}),
                    )
                }),
        }
    }

    /// The tasks of the item's project the seat writes and has not handed in: the ones in
    /// 寫程式 or in the person's own cell (2.4.4 r2 L2; one waiting at its 問你 is not in hand),
    /// and the ones a review or a 不對 sent back to 寫做法 (2.3.5). One handed in and waiting for
    /// its tester, or in the tester's cell, is in the tester's hand (2.4.6); one said not ok
    /// there is its writer's again.
    fn open_elsewhere(&self, item: &ItemRow, seat: &str) -> Result<OpenTasks, Stop> {
        let mut out = OpenTasks::default();
        let Some(tree) = rd(self.db.tree(&item.project))? else {
            return Ok(out);
        };
        let aside = rd(self.db.aside_now())?;
        let layers = Layers::of(&tree.items, &tree.broken);
        for other in tree.items.iter().filter(|i| i.id != item.id) {
            let Some((from, to)) = rd(self.last_kinds(&other.id))? else {
                continue;
            };
            let writes = rd(self.db.seats(&other.id, Role::Write))?;
            if !writes.iter().any(|s| s == seat) {
                continue;
            }
            if rd(self.with_tester(&other.id))? {
                // as a seat is judged: the one named to write it now is held by it, no other
                // and while it is put aside nothing of it is waited for (aeb5c on 132745838 M3)
                let named = rd(self.db.writer(&other.id))?.as_deref() == Some(seat);
                if named && !layers.out(other, &aside) {
                    out.tested.push(other.id.clone());
                }
                continue;
            }
            let open = match to.as_str() {
                // let go of when the project moved: not in hand till it is claimed again
                CODE if rd(first_claim(&self.db, &other.id))?.is_none() => continue,
                CODE | KIND_CUSTOM => &mut out.code,
                PLAN if is_back(&from, &to) => &mut out.plan,
                _ => continue,
            };
            open.push(other.id.clone());
        }
        Ok(out)
    }

    /// Whether `item` waits for its tester, or stands in the tester's cell and was not said
    /// `not_ok` there (2.4.6): nothing of it is its writer's to do.
    fn with_tester(&self, item: &str) -> aib_store::Result<bool> {
        if self.db.tester_wait(item)?.is_some() {
            return Ok(true);
        }
        Ok(match self.db.standing(item)? {
            Standing::Own(s) if s.works == Works::Tester => !self.db.said_no(&s.step)?,
            Standing::Own(_) | Standing::Elsewhere | Standing::Unread => false,
        })
    }

    /// Whether the latest done of `item` is to be tested and no step was made for it yet: one held
    /// for room on the disk, or for the person's answer (18992 on 5b0e160f4 M1).
    fn done_to_walk(&self, snap: &Snapshot, item: &str) -> aib_store::Result<bool> {
        Ok(self.db.done_not_walked(item)? && has_tested(&self.db, snap, item)?)
    }

    /// The kinds of the cells the task's last step left and entered, each read in the version
    /// that step was taken under, else in the one before it. No step: none.
    fn last_kinds(&self, item: &str) -> aib_store::Result<Option<(String, String)>> {
        let mut steps = self.db.last_two_steps(item)?.into_iter();
        let Some(last) = steps.next() else {
            return Ok(None);
        };
        let before = steps.next();
        let cells = |s: Option<&StepRow>| -> aib_store::Result<Vec<Cell>> {
            let Some(s) = s else {
                return Ok(Vec::new());
            };
            let v = self
                .db
                .rulebook_version(&s.ruleset, Some(s.ruleset_version))?;
            Ok(
                v.and_then(|v| aib_store::flow::cells_of_json(&v.cells_json))
                    .unwrap_or_default(),
            )
        };
        let (now, was) = (cells(Some(&last))?, cells(before.as_ref())?);
        let both = [now.as_slice(), was.as_slice()];
        Ok(Some((
            rb::kind_in(&last.from_cell, &both),
            rb::kind_in(&last.to_cell, &both),
        )))
    }

    /// The keeper of the time, when there is one.
    pub(crate) fn keeper(&self) -> Option<&Arc<Keeper>> {
        self.keeper.as_ref()
    }

    /// The wait for space before a move (3.4.0): `false` when the task is held (the move is
    /// made by [`Mover::move_on`] once there is room). Not readable: refused (R25).
    fn go(&self, item: &str, m: &Move) -> Result<bool, Stop> {
        let Some(r) = &self.resource else {
            return Ok(true);
        };
        // another's move takes no seat off the task it works on now, as in [`Steps::plan`]
        let own = m.steals();
        let left = m.passed.as_deref().map(who_of);
        match r.check_before_step(&step_held(item, m), own, left.as_deref()) {
            Ok(Before::Go) => Ok(true),
            Ok(Before::Held(_)) => Ok(false),
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the wait for space not read before a step");
                Err(Stop::Failed(Refused::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "dev_flow_unavailable",
                    "the disk space could not be checked before the step; see the log",
                )))
            }
        }
    }

    /// `m` with the seat that works the cell it goes to (2.4.6 §1): a cell the task's tester
    /// works, and the 問你 before it, are the tester's; out of one the writer goes on (or the seat
    /// `m` names that is not the tester). Between two other cells `m` as it is. `by`: whose
    /// ticket or report moves it.
    fn worked_by(&self, item: &str, mut m: Move, by: MovedBy) -> aib_store::Result<Move> {
        let tests = |w: Option<Works>| w == Some(Works::Tester);
        let stands = match self.db.standing(item)? {
            Standing::Own(s) => Some(s),
            Standing::Elsewhere | Standing::Unread => None,
        };
        let from = tests(stands.as_ref().map(|s| s.works));
        let to = match &stands {
            // the cell after the 問你 it stands at, by the rulebook it stands in
            Some(s) if s.asked && s.key == m.to => from,
            Some(_) | None => {
                let (book, _) = self.book_of(item)?;
                let next = self.db.cell_worker_to(item, &book, &m.to)?;
                tests(next.map(|w| w.works))
            }
        };
        if !from && !to {
            return Ok(m);
        }
        let tester = self.db.tester(item)?.unwrap_or_default();
        let writer = self.db.writer(item)?.unwrap_or_default();
        let left = if from { &tester } else { &writer };
        let moved_by = match by {
            MovedBy::Itself => m.seat.clone(),
            MovedBy::Report => left.clone(),
            MovedBy::HandIn => writer.clone(),
        };
        if to {
            m.seat.clone_from(&tester);
        } else if m.seat == tester {
            m.seat.clone_from(&writer);
        }
        m.passed = (*left != m.seat).then(|| left.clone());
        m.given = moved_by != m.seat;
        Ok(m)
    }

    /// The spans a move ends and begins (none without a keeper, when nobody works the next cell,
    /// or when the seat works on another task now and the move is not its own). Those of the seat
    /// the task leaves end either way.
    fn plan(&self, item: &str, m: &Move) -> Option<Planned> {
        let k = self.keeper.as_ref()?;
        let who = who_of(&m.seat);
        let run = format!("{RUN_PREFIX}{item}");
        let open = self.db.open_spans().ok()?;
        let ended = match &m.passed {
            Some(seat) => {
                let left = who_of(seat);
                let left = open.iter().filter(|r| r.run == run && r.who == left);
                let left: Vec<String> = left.map(|r| r.id.clone()).collect();
                k.plan_end(&left, None)
                    .inspect_err(|e| {
                        tracing::warn!(error = %e, "dev-flow: the spans a seat leaves not planned");
                    })
                    .ok()
            }
            None => None,
        };
        let elsewhere = !m.steals() && open.iter().any(|r| r.who == who && r.run != run);
        if m.seat.is_empty() || elsewhere {
            return ended;
        }
        let at = SpanAt {
            run,
            cell: m.to.clone(),
            who,
        };
        match k.plan_open(&at, m.kind()) {
            Ok(mut p) => {
                p.close.extend(ended.into_iter().flat_map(|e| e.close));
                Some(p)
            }
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the step's spans not planned");
                ended
            }
        }
    }

    /// The words the step gives the AI for its new cell (ids, cells and the item's own lines of
    /// 怎麼試 only, R32: never another seat's words).
    fn prompt_of(&self, item: &ItemRow, m: &Move) -> aib_store::Result<String> {
        Ok(match m.to_kind.as_str() {
            CODE | PLAN if m.sent_back() => {
                let back = match &m.failed {
                    Some(b) => Some(b.clone()),
                    None => self.last_back(&item.id)?,
                };
                let mut p = match &back {
                    Some(Back {
                        ticket,
                        lines,
                        person: false,
                    }) => format!(
                        "{} 任務退回:第 {} 條沒過(重審單 {ticket})。下一張領取單照這幾條:",
                        item.id,
                        lines_text(lines)
                    ),
                    // 甲段其餘 §E: the person's 不對, its lines and its id (never what was seen, R32)
                    Some(Back {
                        ticket,
                        lines,
                        person: true,
                    }) => format!(
                        "{} 任務退回:驗收不對,第 {} 條沒過(退回單 {ticket})。下一張領取單照這幾條:",
                        item.id,
                        lines_text(lines)
                    ),
                    None => format!("{} 任務退回到 {} 格。", item.id, m.to_kind),
                };
                for (n, text) in back
                    .iter()
                    .flat_map(|b| b.lines.iter())
                    .filter_map(|n| item.tests.iter().find(|l| l.n == *n))
                    .map(|l| (l.n, &l.text))
                {
                    p.push_str(&format!("\n{n}. {text}"));
                }
                p
            }
            CODE => format!(
                "{} 任務:照領取單寫程式;寫完交完成單,逐行照怎麼試寫看到什麼",
                item.id
            ),
            PLAN => format!("{} 任務退回:做法沒過,照重審單改好再交領取單", item.id),
            REVIEW_PLAN => format!("{} 任務:領取單已交,等審查席審做法", item.id),
            REVIEW_SELF => format!(
                "{} 任務:完成單已交,自己照怎麼試逐行再查一次,交重審單(自查)",
                item.id
            ),
            REVIEW => format!("{} 任務:完成單已交,等審查席審", item.id),
            REVIEW_PERSON => format!("{} 任務:審成果已過,等人在頁面驗收這一格", item.id),
            KIND_ASK => format!("{} 任務:等人在頁面按可以,下一格才開始", item.id),
            // 3.2.3: what AIB reckons and the letters not read, ids and numbers only (R32)
            LOOKBACK => crate::dev_flow_lookback::prompt(
                &self.db,
                self.inbox.get().map(|i| &**i),
                item,
                &m.seat,
            )?,
            other => format!("{} 任務:{other} 格", item.id),
        })
    }

    /// The words of the person's own cell `key` in the latest version of the rulebook the task
    /// follows ([`cell_words`] of that cell's latest version). Not read: said so, never left out
    /// (R25: the writer asks the person). With them the version's id ([`StepWrite::own`]), empty
    /// when not read: no version is that one.
    fn cell_prompt(&self, item: &str, key: &str) -> aib_store::Result<(String, String)> {
        let (book, _) = self.book_of(item)?;
        let cells = self
            .db
            .rulebook_version(&book, None)?
            .and_then(|v| aib_store::flow::cells_of_json(&v.cells_json))
            .unwrap_or_default();
        let version = match custom_id_of(&cells, key) {
            Some(id) => self.db.custom_version(id, None)?,
            None => None,
        };
        Ok(version.map_or_else(
            || {
                let words = format!("{item} 任務:{key} 格要做什麼讀不到,先停下來問本人");
                (words, String::new())
            },
            |v| (cell_words(&v.body_json), v.id),
        ))
    }

    /// The item's last send-back: its last failing review or the person's last 「不對」
    /// (`item_sendbacks`, 甲段其餘 §E), whichever was filed later (by the order of the item's
    /// tickets: two filed in the same millisecond still have an order).
    fn last_back(&self, item: &str) -> aib_store::Result<Option<Back>> {
        let review = self.last_fail(item)?.map(|(ticket, lines)| Back {
            ticket,
            lines,
            person: false,
        });
        let person = self.db.last_sendback(item)?.map(|b| Back {
            ticket: b.id,
            lines: b.lines,
            person: true,
        });
        let (Some(r), Some(p)) = (&review, &person) else {
            return Ok(review.or(person));
        };
        let tickets = self.db.tickets_of(item)?;
        let place = |id: &str| tickets.iter().position(|t| t.id == id);
        Ok(if place(&p.ticket) > place(&r.ticket) {
            person
        } else {
            review
        })
    }

    /// The failing review that sent the item back last, and its failed lines.
    fn last_fail(&self, item: &str) -> aib_store::Result<Option<(String, Vec<i64>)>> {
        let fail = self.db.checks_of(item)?;
        let Some(c) = moved_by_fail(&fail) else {
            return Ok(None);
        };
        let body = self
            .db
            .ticket(&c.ticket)?
            .map(|t| t.body)
            .unwrap_or_default();
        Ok(Some((c.ticket.clone(), tk::failed_of(&body))))
    }

    /// The rulebook a task follows now (`rulebook_of`, 2.2 做法 §0) and its own added rules.
    pub(crate) fn book_of(&self, item: &str) -> aib_store::Result<(String, Vec<String>)> {
        let snap = self.db.snapshot()?;
        Ok(book_in(&snap, item))
    }

    /// The step's row, the ai_lang its words were made in, and into the person's own cell the
    /// version its words are ([`StepWrite::own`]).
    fn step_row(
        &self,
        item: &ItemRow,
        m: &Move,
        ticket: Option<&str>,
        at: &str,
    ) -> Result<(StepRow, String, Option<String>), Stop> {
        let id = crate::sessions::new_id(STEP_ID_PREFIX)
            .map_err(|_| Stop::Failed(crate::dev_flow::not_finished()))?;
        // 2.4.4 §2: the person's own words of the cell, the same a guard's yes gives
        let (mut prompt, own) = if m.to_kind == KIND_CUSTOM {
            let (words, version) = rd(self.cell_prompt(&item.id, &m.to))?;
            (words, Some(version))
        } else {
            (rd(self.prompt_of(item, m))?, None)
        };
        // 2.1 §2, 2.2 §2 (one function): the cell's rules as the latest version of the rulebook
        // the task follows has them now, in the project's ai_lang, the task's own rules after them,
        // through the same function as the page's preview; the rulebook and version they came
        // from, and the language
        let (book, extra) = rd(self.book_of(&item.id))?;
        let rules = rd(crate::dev_flow_api::rule_words(
            &self.db,
            &book,
            &item.project,
            &m.to,
            &extra,
        ))?;
        if let Some(text) = &rules.text {
            prompt.push_str(RULES_BREAK);
            prompt.push_str(text);
        }
        let row = StepRow {
            id,
            item: item.id.clone(),
            from_cell: m.from.clone(),
            to_cell: m.to.clone(),
            ruleset: book,
            ruleset_version: rules.version,
            ticket: ticket.map(str::to_owned),
            prompt,
            at: at.to_owned(),
        };
        Ok((row, rules.ai_lang.to_owned(), own))
    }

    /// The ticket's checks and, when there is room, its move, for one transaction.
    fn ready(
        &self,
        f: &Filing<'_>,
        check: NewCheck,
        mv: Option<Move>,
        after: Option<String>,
        gate: Option<UnitGate>,
    ) -> Result<Prepared, Stop> {
        let mv = match mv {
            Some(m) => Some(rd(self.worked_by(&f.item.id, m, MovedBy::Itself))?),
            None => None,
        };
        // FLOW 6.2.1 / 6.2.3: a wait of 等你 holds this move first, written with the ticket (R10)
        let claim = matches!(f.kind, TicketKind::Claim);
        let wait = match &mv {
            Some(m) => self.four_held(f.item, claim, f.now, &check, m)?,
            None => None,
        };
        let held = wait.is_some();
        let mut out = After {
            wait: wait.as_ref().map(|w| w.id.clone()),
            ..After::default()
        };
        let mut extra = TicketExtra {
            still: None,
            need: None,
            check: Some(check),
            step: None,
            review: ReviewOf::Done,
            about: None,
            wait,
            folder: None,
        };
        if let Some(m) = mv {
            if !held && self.go(&f.item.id, &m)? {
                let planned = self.plan(&f.item.id, &m);
                let (step, lang, own) = self.step_row(f.item, &m, Some(f.id), f.now)?;
                let (close, open) = match &planned {
                    Some(p) => (p.close.clone(), p.open.clone()),
                    None => (Vec::new(), Vec::new()),
                };
                // 18992 L1: the review's round names this step
                let gate = gate.map(|mut g| {
                    if let Some(c) = &mut g.call {
                        c.step = step.id.clone();
                    }
                    g
                });
                extra.step = Some(StepWrite {
                    after,
                    step: step.clone(),
                    close,
                    open,
                    lang: Some(lang),
                    own,
                    backfill: m.backfill.clone(),
                    gate,
                    tested: matches!(f.kind, TicketKind::Done).then(|| f.id.to_owned()),
                    over: m.over.clone(),
                });
                out = After {
                    step: Some(step),
                    planned,
                    from_kind: m.from_kind,
                    to_kind: m.to_kind,
                    wait: None,
                    held: None,
                    late: None,
                };
            }
        }
        Ok(Prepared { extra, after: out })
    }

    /// FLOW 6.2.1 and 6.2.3 (做法 r2 §1, §3): the usage limit reached, or a small task grown
    /// past the fast lane, holds the move (the wait); the wait is written in the ticket's own
    /// transaction (R10: no wait without its ticket), its event once the ticket is filed
    /// ([`Steps::filed`]). The answer moves it ([`Steps::move_held`]).
    fn four_held(
        &self,
        item: &ItemRow,
        is_claim: bool,
        now: &str,
        check: &NewCheck,
        m: &Move,
    ) -> Result<Option<WaitRow>, Stop> {
        let step = Step {
            item: item.id.clone(),
            who: who_of(&m.seat),
            from: m.from.clone(),
            to: m.to.clone(),
        };
        let claim = if is_claim {
            None
        } else {
            rd(four::first_claim_head(&self.db, &item.id))?
        };
        let seen = four::Seen {
            files: four::files_in(&check.checks),
            head: check.head.clone(),
            claim,
        };
        let inspect = &*self.inspect;
        rd(four::hold_before_step(
            &self.db, inspect, item, &step, &seen, now,
        ))
    }

    /// A ticket read and filled in, its move planned (see the module text). Nothing is written
    /// here but the heads kept under the ticket's refs in the author's repository.
    pub(crate) fn prepare(&self, f: &Filing<'_>) -> Result<Prepared, Stop> {
        // 7.1.2 6.5 (R25): no ticket before the time a stop left is joined; nothing written
        self.joined_first()?;
        // FLOW 6.2.2 §2.1: while a rollback of the project runs, no ticket is taken
        if rd(self.db.rollback_running(&f.item.project))?.is_some() {
            return Err(Stop::Flow(FlowRefused::RollbackRunning));
        }
        let snap = rd(self.db.snapshot())?;
        let w = rd(where_in(&self.db, &snap, &f.item.id))?;
        if let Some(of) = self.late_of(f, &w)? {
            return self.prepare_late(f, &snap, &w, of);
        }
        // 2.2 §4 (r2 L2, aeb5c L3): 你審 is passed by the person's page only (dev_flow_accept)
        if w.kind.as_deref() == Some(REVIEW_PERSON) && matches!(f.filer, Filer::Seat(_)) {
            return Err(answer(
                StatusCode::FORBIDDEN,
                "person_only",
                "this cell is passed by the person on the page only (dev_flow_accept)",
                json!({ "cell": w.key }),
            ));
        }
        // FLOW 2.4 (afb95 r3 L3): the 問你 before a custom cell is passed by the person's page
        // only (dev_flow_custom_guard_ok); a seat's ticket there passes nothing
        if w.kind.as_deref() == Some(KIND_ASK) && matches!(f.filer, Filer::Seat(_)) {
            return Err(guard_stop(w.key.as_deref()));
        }
        // 2.2 §2: what a review reviews is the cell its task is in
        let review = matches!(f.kind, TicketKind::Review);
        if review && rd(to_be_tested(&self.db, &snap, &f.item.id))? {
            return Err(answer(
                StatusCode::CONFLICT,
                "waits_for_tester",
                "this done is tested first; it is reviewed once the task is past the test cell",
                json!({ "cell": w.key }),
            ));
        }
        let review = match w.kind.as_deref() {
            Some(REVIEW_PLAN) => ReviewOf::Plan,
            Some(REVIEW_SELF) => ReviewOf::SelfCheck,
            _ => ReviewOf::Done,
        };
        // 1.2 first: a seat named for this kind, a review on another's done
        if let Some(r) = rd(self.db.may_file_as(&f.item.id, f.kind, f.filer, review))? {
            return Err(Stop::Flow(r));
        }
        let tests: Vec<i64> = f.item.tests.iter().map(|l| l.n).collect();
        let form = tk::read_form(f.kind, f.body, &f.item.id, &tests)
            .map_err(|r| Stop::Answer(StatusCode::BAD_REQUEST, r.json()))?;
        let mut p = match form {
            Form::Claim(c) => self.prepare_claim(f, &snap, &w, &c),
            Form::Done(_) => self.prepare_done(f, &snap, &w),
            Form::Review(r) => self.prepare_review(f, &snap, &w, &r),
        }?;
        p.extra.review = review;
        p.extra.about = f.about.map(str::to_owned);
        Ok(p)
    }

    /// What a review filed now reviews when another review of the same ticket has moved the task
    /// already: two were called at once and this one is the later. None: it is no such review.
    /// The ticket is the latest the writer handed in, so what is said of it is still of use; it
    /// left its review by another seat's word (a plan: whatever that said; a done: it was sent
    /// back), and this seat has said nothing of it.
    fn late_of(&self, f: &Filing<'_>, w: &Where) -> Result<Option<ReviewOf>, Stop> {
        let Filer::Seat(seat) = f.filer else {
            return Ok(None);
        };
        let here = [REVIEW_PLAN, REVIEW_SELF, REVIEW, LOOKBACK];
        let in_review = w.kind.as_deref().is_some_and(|k| here.contains(&k));
        if in_review || !matches!(f.kind, TicketKind::Review) {
            return Ok(None);
        }
        let all = rd(self.db.tickets_of(&f.item.id))?;
        let of = |t: &TicketRow, k: TicketKind| t.kind == k.as_str();
        let handed = |t: &&TicketRow| of(t, TicketKind::Claim) || of(t, TicketKind::Done);
        let Some(last) = all.iter().rev().find(handed) else {
            return Ok(None);
        };
        let plan = of(last, TicketKind::Claim);
        let mut by_another = false;
        for c in rd(self.db.checks_of(&f.item.id))? {
            let Some(said) = c.verdict.filter(|_| c.about.as_ref() == Some(&last.id)) else {
                continue;
            };
            let who = all.iter().find(|t| t.id == c.ticket).map(|t| &t.who);
            if who == Some(seat) {
                return Ok(None);
            }
            // a 自查 is its writer's own: nobody else was called to that one
            let other = who.is_some_and(|x| *x != last.who);
            by_another |= other && (plan || said == tk::FAIL);
        }
        Ok(by_another.then_some(if plan { ReviewOf::Plan } else { ReviewOf::Done }))
    }

    /// The late review ([`Steps::late_of`]): checked as any of its kind, kept, and no step.
    fn prepare_late(
        &self,
        f: &Filing<'_>,
        snap: &Snapshot,
        w: &Where,
        of: ReviewOf,
    ) -> Result<Prepared, Stop> {
        if let Some(r) = rd(self.db.may_file_as(&f.item.id, f.kind, f.filer, of))? {
            return Err(Stop::Flow(r));
        }
        let tests: Vec<i64> = f.item.tests.iter().map(|l| l.n).collect();
        let form = tk::read_form(f.kind, f.body, &f.item.id, &tests)
            .map_err(|r| Stop::Answer(StatusCode::BAD_REQUEST, r.json()))?;
        let Form::Review(r) = form else {
            return Err(wrong_cell(w.key.as_deref()));
        };
        let mut p = match of {
            ReviewOf::Plan => self.review_plan(f, snap, w, &r, true),
            _ => self.review_done(f, snap, w, &r, true),
        }?;
        let writer = rd(self.db.writer(&f.item.id))?;
        p.after.late = Some(Late {
            item: f.item.id.clone(),
            ticket: f.id.to_owned(),
            tell: writer.filter(|_| r.verdict == tk::FAIL),
        });
        p.extra.review = of;
        p.extra.about = f.about.map(str::to_owned);
        Ok(p)
    }

    /// The ticket a review of `item` filed now is about: its latest claim in 審做法 and until a
    /// done follows it, else its latest done (2.4.5 §2).
    pub(crate) fn review_about(&self, item: &str) -> aib_store::Result<Option<String>> {
        let w = where_in(&self.db, &self.db.snapshot()?, item)?;
        let claim = TicketKind::Claim.as_str();
        let all = self.db.tickets_of(item)?;
        let last = all.iter().rposition(|t| t.kind == claim);
        let done = self.db.latest_done(item)?.map(|d| d.id);
        let done_at = all.iter().rposition(|t| Some(&t.id) == done.as_ref());
        if w.kind.as_deref() != Some(REVIEW_PLAN) && done_at >= last {
            return Ok(done);
        }
        Ok(last.map(|i| all[i].id.clone()))
    }

    /// 7.1.2 6.5: with a time keeper, a ticket is taken only once it says it is joined
    /// ([`Keeper::joined_for_ticket`]: the start's joining done, what it left tried again first
    /// (18992 31t r1 L4), no interruption running); else 503
    /// `dev_flow_unavailable` and nothing is written. A keeper that cannot be read is not joined
    /// (R25).
    fn joined_first(&self) -> Result<(), Stop> {
        let Some(k) = &self.keeper else {
            return Ok(());
        };
        if k.joined_for_ticket().unwrap_or(false) {
            return Ok(());
        }
        Err(Stop::Failed(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the time a stop left is not joined yet; no ticket is taken until it is (see the log)",
        )))
    }

    /// The writer's copy came off the folder the project is worked in (r12c §4); nothing of it is
    /// kept otherwise. That folder's row, read before it is asked: [`TicketExtra::folder`].
    fn in_folder(&self, item: &ItemRow, writer: &str) -> Result<Option<String>, Stop> {
        let kept = rd(self.db.project_folder(&item.project))?.map(|r| r.id);
        let off = self.inspect.off_kept(&self.db, &item.id, writer);
        off.map_err(|not| {
            let said = match not {
                Not::Another => {
                    "this copy came off a folder the project left; another seat is to write it"
                }
                Not::Unread => "the project's folder, or the one this copy came off, was not read",
            };
            answer(StatusCode::CONFLICT, not.word(), said, json!({}))
        })?;
        Ok(kept)
    }

    /// 領取單: the task in no cell yet, back in `code`, or back in 寫做法 (審做法 failed); the
    /// seat has no other task in `code` (上一個走完); its head kept under the claim's ref. From
    /// no cell or 寫做法 it moves to the next cell (2.2: 審做法 when it is due, else `code`).
    fn prepare_claim(
        &self,
        f: &Filing<'_>,
        sn: &Snapshot,
        w: &Where,
        form: &tk::ClaimForm,
    ) -> Result<Prepared, Stop> {
        let writer = self.writer_of(f)?;
        let replan = w.kind.as_deref() == Some(PLAN);
        if !(w.key.is_none() || w.kind.as_deref() == Some(CODE) || replan) {
            return Err(wrong_cell(w.key.as_deref()));
        }
        // a task sent back to 寫做法 leaves it by its claim filed again only: held there by
        // another one sent back the same way, neither would ever go on; so that one holds a new
        // task's claim only (2.3.5 §2 6)
        let open = self.open_elsewhere(f.item, &writer)?;
        let new = w.key.is_none();
        if !open.code.is_empty() || (new && !open.plan.is_empty()) {
            return Err(answer(
                StatusCode::CONFLICT,
                "previous_not_done",
                "the seat has a task it has not handed in; it finishes that one first",
                json!({ "items": if new { open.all() } else { open.code } }),
            ));
        }
        // 2.4.6 做法 r9 §3: its tester tests the head it handed in, and the next commit of the one
        // tree the seat has would leave the report about nothing
        if new && !open.tested.is_empty() {
            return Err(answer(
                StatusCode::CONFLICT,
                "previous_in_test",
                "a task the seat handed in is tested by another seat; it claims once that is done",
                json!({ "items": open.tested }),
            ));
        }
        let open = open.all();
        let least: Vec<&str> = w.words(CLAIM, RULES_LEAST).collect();
        rules_in(&least, &[&form.rules])?;
        let kept = self.in_folder(f.item, &writer)?;
        self.letters_first(&writer)?;
        let head = self.inspect.keep_head(&writer, f.id, FlowHead::Claim);
        // 2.2 §2: the rulebook the task follows now and its latest version, as the step reads
        let (book, _) = book_in(sn, &f.item.id);
        let latest = rd(self.db.rulebook_version(&book, None))?;
        let version = latest.map_or(1, |v| v.version);
        let fields = tk::claim_fields(&head, &open, &book, version);
        cannot_stop(&fields)?;
        let check = NewCheck {
            head: head.ok(),
            about: None,
            verdict: None,
            checks: fields.text(),
        };
        let from = match (&w.key, replan) {
            (None, _) => Some((CLAIM.to_owned(), CLAIM)),
            (Some(k), true) => Some((k.clone(), PLAN)),
            (Some(_), false) => None,
        };
        let mv = match from {
            Some((key, kind)) => {
                let next = rd(self.next_of(sn, f.item, w, &key, Way::default()))?;
                Some(Move::to_next(&key, kind, next, &writer))
            }
            None => None,
        };
        let mut p = self.ready(f, check, mv, w.last.clone(), None)?;
        p.extra.folder = Some(kept);
        Ok(p)
    }

    /// 3.2.3: a letter another seat sent the writer and it has not closed holds its claim (409
    /// `messages_unread` with the ids): it hands in a 回頭看單 again naming only those, or closes
    /// them. Not read: refused (R25); no inbox wired: nothing to hold.
    fn letters_first(&self, writer: &str) -> Result<(), Stop> {
        let Some(inbox) = self.inbox.get() else {
            return Ok(());
        };
        let open = inbox.open(writer).map_err(|e| {
            tracing::warn!(error = %e, "dev-flow: the inbox not read before a claim");
            Stop::Failed(Refused::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "dev_flow_unavailable",
                "the seat's inbox could not be read before the claim; see the log",
            ))
        })?;
        if open.is_empty() {
            return Ok(());
        }
        let ids: Vec<String> = open.into_iter().map(|l| l.id).collect();
        Err(answer(
            StatusCode::CONFLICT,
            "messages_unread",
            "letters from other seats are not closed: hand in a 回頭看單 naming them first",
            json!({ "ids": ids }),
        ))
    }

    /// 完成單: the task in `code` with a claim; AIB fills in what it brings. It goes from
    /// 交完成單 to the next cell ([`Steps::next_of`]): its 自查, the small item's review once
    /// every task handed in (先到的不等, 2.2 r3), else `lookback`. Handed in already and the work
    /// changed since (§2 表: 頭碼對不上 → 先重交): handed in again, on its new head; with the
    /// head the same there is nothing new to hand in. Handed in again in the person's own cell
    /// (2.4.4 §4), the task stays in it: its writer reports on the new head; with an 問你 before
    /// that cell it goes back to that 問你, the person's yes having been to the work as it was. In
    /// a rulebook with a tester's cell ([`has_tested`]) it goes to the first own cell after
    /// 交完成單 instead, always by a step.
    fn prepare_done(&self, f: &Filing<'_>, sn: &Snapshot, w: &Where) -> Result<Prepared, Stop> {
        let writer = self.writer_of(f)?;
        let kind = w.kind.clone().unwrap_or_default();
        let in_own = kind == KIND_CUSTOM && rb::handed(&w.mine(sn, &f.item.id));
        let again = in_own || rb::HANDED_KINDS.contains(&kind.as_str());
        if kind != CODE && !again {
            return Err(wrong_cell(w.key.as_deref()));
        }
        let kept = self.in_folder(f.item, &writer)?;
        let tickets = rd(self.db.tickets_of(&f.item.id))?;
        let is_claim = |t: &&TicketRow| t.kind == TicketKind::Claim.as_str();
        let claim = tickets.iter().rev().find(is_claim);
        // 7.1.2 6.1: what the work brings is counted from the task's first claim (合回 brings
        // all of it, a claim filed again after a send-back included)
        let first = rd(first_claim(&self.db, &f.item.id))?;
        let (Some(claim), Some(first)) = (claim, first) else {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_claim",
                "a done ticket counts from its claim; file the claim first",
                json!({}),
            ));
        };
        let claim_head = rd(self.db.check(&first.id))?.and_then(|c| c.head);
        let files = tk::files_of_claim(&claim.body);
        let mut seen = tk::done_fields(
            &*self.inspect,
            &writer,
            f.id,
            claim_head.as_deref(),
            &files,
            &self.runs_from(&f.item.id, &writer, claim)?,
            f.now,
        );
        seen.fields.put("writer", tk::checked(json!(writer)));
        // r10a: what was there before and is of no task, for the reviewers to read too
        let early = match (claim_head.as_deref(), seen.head.as_deref()) {
            (Some(c), Some(h)) => {
                let of = (f.item.id.as_str(), writer.as_str());
                self.inspect.early(&self.db, of, c, h)
            }
            _ => Err(crate::seat_worktree::CannotCheck::HeadUnreadable),
        };
        let shown = early.as_ref().map(|l| commits_of(l)).unwrap_or_default();
        let early = tk::early_field(early);
        seen.fields.put("before_commits", early);
        if seen.fields.cannot().iter().any(|(n, _)| *n == TEST_RUNS) {
            self.tell_not_taken(f, seen.head.as_deref(), RUNS_NOT_READ, 0);
        }
        cannot_stop(&seen.fields)?;
        if again {
            let last = match rd(self.db.latest_done(&f.item.id))? {
                Some(d) => rd(self.db.check(&d.id))?,
                None => None,
            };
            // one that lists less, or was filed before there was a list, is handed in again for
            // it (aeb5c r10 L2, afb95 on 44092c195 L1)
            let listed = last
                .as_ref()
                .is_some_and(|c| tk::lists_all(&c.checks, &shown));
            // refused for its test record (7.1.2 6.2), and there is one now: the work is the same,
            // the done is not
            let asides = runs_aside(&self.asides_of(&f.item.id)?);
            let short = |runs: &[tk::TestRun]| tk::short_but(runs, &asides).is_some();
            let was = last.as_ref().map(|c| tk::runs_of(&c.checks));
            let was_short = was.as_deref().is_some_and(short);
            // short still, with a command run since: the person sets aside what the done lists
            let listed_run = |r: &tk::TestRun| was.iter().flatten().any(|l| l.run == r.run);
            let ran_since = tk::last_runs(&seen.runs)
                .into_iter()
                .any(|r| r.run.is_some() && !listed_run(r));
            let run_since = was_short && (ran_since || !short(&seen.runs));
            let before = last.and_then(|c| c.head);
            // aeb5c on 5b0e160f4 L2: said not ok, and nothing of the work was why (the machine it
            // was tried on, say): handed in again as it is, it is tested again
            let same = before.is_some() && before == seen.head && listed && !run_since;
            if same && !rd(self.tested_again(&f.item.id))? {
                // put back as it was handed in: the reviewers are called to it again
                if let (Some(d), Some(h)) = (rd(self.db.latest_done(&f.item.id))?, &before) {
                    if rd(self.db.head_seen_of(&d.id))?.is_some() {
                        self.seen_moved(&d.id, h, f.now);
                    }
                }
                return Err(answer(
                    StatusCode::CONFLICT,
                    "nothing_new",
                    "the work has not changed since its done ticket; it waits for review",
                    json!({ "head": before }),
                ));
            }
        }
        if w.words(HAND_IN, RULES_CHECKED).any(|r| r == CHECK_R1) {
            self.no_new_python(f, &writer, &mut seen)?;
        }
        let check = NewCheck {
            head: seen.head.clone(),
            about: Some(claim.id.clone()),
            verdict: None,
            checks: seen.fields.text(),
        };
        let from = w.key.clone().unwrap_or_default();
        if in_own && !rd(has_tested(&self.db, sn, &f.item.id))? {
            let mv = own_guard(w).map(|g| Move::to_next(&from, &kind, Next::at(g, None), &writer));
            let mut p = self.ready(f, check, mv, w.last.clone(), None)?;
            p.extra.still = w.last.clone();
            p.extra.folder = Some(kept);
            return Ok(p);
        }
        let others = rd(self.others_of(sn, f.item))?;
        let all = all_handed(&others);
        let way = Way {
            past_code: true,
            hand_in: true,
            all,
            unfiled: true,
        };
        let next = rd(self.next_of(sn, f.item, w, HAND_IN, way))?;
        let gate = self.gate_of(f.item, f.now, &others, &next, f.id)?;
        let mv = Move::to_next(&from, &kind, next, &writer);
        let mut p = self.ready(f, check, Some(mv), w.last.clone(), Some(gate))?;
        p.extra.folder = Some(kept);
        Ok(p)
    }

    /// 2.1.5 §2: what the done would bring holds no Python file added or changed, read by AIB at
    /// the head it keeps of it, again at every hand-in; else 409 `rule_broken` naming them, and
    /// the task stays with its writer. What cannot be read is 沒辦法核, not passed (R25).
    fn no_new_python(
        &self,
        f: &Filing<'_>,
        writer: &str,
        seen: &mut tk::DoneSeen,
    ) -> Result<(), Stop> {
        let got = match &seen.head {
            Some(h) => self.inspect.new_python(writer, h),
            None => Err(crate::seat_worktree::CannotCheck::HeadUnreadable),
        };
        let found = match got {
            Ok(found) => found,
            Err(e) => {
                self.tell_not_taken(f, seen.head.as_deref(), NOT_READ, 0);
                seen.fields.put(RULES_CHECKED, tk::cannot(&e));
                return cannot_stop(&seen.fields);
            }
        };
        if found.is_empty() {
            let checked = tk::checked(json!([CHECK_R1]));
            seen.fields.put(RULES_CHECKED, checked);
            return Ok(());
        }
        self.tell_not_taken(f, seen.head.as_deref(), BRINGS_PYTHON, found.len());
        let one = |r: &PythonFile| json!({ "path": r.path, "why": r.why });
        let files: Vec<Value> = found.iter().take(REFUSED_NAMED).map(one).collect();
        Err(answer(
            StatusCode::CONFLICT,
            "rule_broken",
            "the work brings Python files (R1: Rust only): write them in Rust or take them out, \
             commit, and hand the done in again; if a file came with a merge, merge the latest \
             main once more",
            json!({
                "rules": [{ "rule": CHECK_R1, "files": files, "more": found.len() - files.len() }],
            }),
        ))
    }

    /// 2.1.5 §6: a hand-in not taken, so that the person sees on the card why the task is still with
    /// its writer: once for the same work and reason. Not written, only logged: the refusal is said
    /// to the seat all the same.
    fn tell_not_taken(&self, f: &Filing<'_>, head: Option<&str>, why: &str, files: usize) {
        let of = not_taken_of(&f.item.id);
        let ev = NewEvent {
            event_id: format!("{of}:{}:{why}", head.unwrap_or("none")),
            aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
            aggregate_id: of,
            sequence: 1,
            event_type: HAND_IN_REFUSED.into(),
            correlation_id: None,
            occurred_at: f.now.to_owned(),
            payload: json!({
                "project_id": f.item.project,
                "item_id": f.item.id,
                "seat": f.filer.who(),
                "why": why,
                "files": files,
            }),
        };
        match self.store.append_next(ev) {
            Ok(_) => {}
            Err(e) if e.is_event_id_taken() => {}
            Err(e) => tracing::warn!(error = %e, "dev-flow: a hand-in not taken is not written"),
        }
    }

    /// Whether the latest done of `item` is to be handed in again though the work is the same: a
    /// cell was said not ok on it, or no receipt of it can be had ([`receipt::moved`]).
    fn tested_again(&self, item: &str) -> aib_store::Result<bool> {
        match self.db.latest_done(item)? {
            Some(done) if self.db.done_failed(&done.id)? => Ok(true),
            Some(_) => receipt::moved(&self.db, item),
            None => Ok(false),
        }
    }

    /// The other tasks of the item's small item ([`unit_in`]), each with the kind of its cell.
    fn others_of(&self, snap: &Snapshot, item: &ItemRow) -> aib_store::Result<Vec<Other>> {
        let mut out = Vec::new();
        let minor = item.parent.as_deref().unwrap_or(&item.id);
        for t in unit_in(snap, minor) {
            if t == item.id {
                continue;
            }
            let w = where_in(&self.db, snap, &t)?;
            out.push(Other {
                id: t,
                kind: w.kind,
                last: w.last,
            });
        }
        Ok(out)
    }

    /// `next cell` (2.2 做法 r3 §2, aeb5c r3 L1): from `from` in the latest cells of the rulebook
    /// the task follows. A 補審 of its unit put before where it is and due now first (the first
    /// task of a small item that steps walks the small item's). Else the first cell after
    /// `from` it stops at, one cell at a time: `code` unless the work is handed in, `lookback`,
    /// its 自查 not walked, a small item's review the small item did not walk with no other
    /// task of it there (審做法 on the first task that reaches it; 審成果 and 你審 once every
    /// task handed in, in the rulebook's order: the next only after the one before passed, also
    /// while another task sits in that one, aeb5c on e031c9f89 M1).
    /// Nothing to stop at: `lookback`. The person's own cell (2.4.4 §2) stops it once a round:
    /// before 寫程式 only while the work is not handed in, after 交完成單 only once it is, and
    /// again at every hand-in, but for one the person left out (2.4.6 §5); the 問你 before one
    /// wherever that cell would. Not handed in, yet
    /// already past 寫程式 in the latest cells (a version moved its cell there): `code` is next.
    fn next_of(
        &self,
        snap: &Snapshot,
        item: &ItemRow,
        w: &Where,
        from: &str,
        way: Way,
    ) -> aib_store::Result<Next> {
        let others = self.others_of(snap, item)?;
        let mut ids: Vec<&str> = others.iter().map(|o| o.id.as_str()).collect();
        ids.push(&item.id);
        let both = [w.old.as_slice(), w.cells.as_slice()];
        let mut walks = rb::walks_of(snap, &ids, &both);
        let mine = rb::walks_of(snap, &[item.id.as_str()], &both);
        if way.hand_in {
            walks.push(rb::Walk {
                item: item.id.clone(),
                from: CODE.to_owned(),
                from_key: CODE.to_owned(),
                to: HAND_IN.to_owned(),
                hand_in: true,
                back: false,
            });
        }
        let there = |kind: &str| others.iter().any(|o| o.kind.as_deref() == Some(kind));
        // another task is in the review `c`, or in one before it (or of no cell any more)
        let review_held = |c: &Cell| {
            let place = |kind: &str| w.cells.iter().position(|x| x.kind == kind);
            let mut kinds = others.iter().filter_map(|o| o.kind.as_deref());
            kinds.any(|k| rb::after_hand_in(k) && place(k) <= place(&c.kind))
        };
        let due = |c: &Cell| match c.kind.as_str() {
            REVIEW_SELF => !rb::walked(&mine, REVIEW_SELF),
            REVIEW_PLAN => !rb::walked(&walks, REVIEW_PLAN) && !there(REVIEW_PLAN),
            k if rb::after_hand_in(k) => way.all && !rb::walked(&walks, k) && !review_held(c),
            _ => false,
        };
        let minor = item.parent.clone().unwrap_or_else(|| item.id.clone());
        let ours: Vec<&BackfillRow> = rb::pending_backfills(snap, &minor)
            .into_iter()
            .filter(|b| b.unit == minor || b.unit == item.id)
            .collect();
        let at = rb::place_in(&w.old, &w.cells, from);
        for b in &ours {
            let Some(i) = w.cells.iter().position(|c| c.kind == b.cell) else {
                continue;
            };
            if at.is_some_and(|p| rb::is_before(i, p)) && due(&w.cells[i]) {
                return Ok(Next::at(&w.cells[i], Some(b.id.clone())));
            }
        }
        let code = w.cells.iter().position(|c| c.kind == CODE);
        if let (false, Some(p), Some(code)) = (way.past_code, at, code) {
            // the cell it is in was moved past 寫程式: the work is still to be written
            if p.at > code || (p.at == code && !p.exact) {
                return Ok(fixed_next(w, CODE));
            }
        }
        let (book, _) = book_in(snap, &item.id);
        let left_out = self.db.not_runs(&item.id, &book, way.unfiled)?;
        let own_due = |i: usize| {
            let Some(c) = w.cells.get(i).filter(|c| c.kind == KIND_CUSTOM) else {
                return false;
            };
            // 2.4.6 §5: the person said it is not run on this done
            if left_out.iter().any(|n| n.cell == c.key) {
                return false;
            }
            let after = code.is_some_and(|code| i > code);
            let walked = rb::walked_cell(&mine, &c.key, after);
            after == way.past_code && (way.hand_in || !walked)
        };
        let stop = |i: usize, c: &Cell| match c.kind.as_str() {
            CODE => !way.past_code,
            LOOKBACK => true,
            KIND_CUSTOM => own_due(i),
            KIND_ASK => guarded_at(&w.cells, i).is_some() && own_due(i + 1),
            _ => due(c),
        };
        let after = at.map_or(0, |p| p.at + 1);
        let ahead = || w.cells.iter().enumerate().skip(after);
        let found = ahead().find(|(i, c)| stop(*i, c));
        let to = found.map_or(w.cells.len(), |(i, _)| i);
        let past = ahead().take_while(|(i, _)| *i < to);
        let out = |key: &str| left_out.iter().any(|n| n.cell == key);
        let over = past.filter(|(_, c)| out(&c.key));
        let over = over.map(|(_, c)| c.key.clone()).collect();
        let Some((_, c)) = found else {
            return Ok(Next {
                key: LOOKBACK.to_owned(),
                kind: LOOKBACK.to_owned(),
                backfill: None,
                over,
            });
        };
        let walks_one = ours.iter().find(|b| b.cell == c.kind);
        Ok(Next {
            over,
            ..Next::at(c, walks_one.map(|b| b.id.clone()))
        })
    }

    /// What a move is decided on (18992 L1, 2.2 r1 L1), read again where it is written: each
    /// other task of its small item still at the step it was read at; to 審成果 or 你審, the small
    /// item's review of these dones (its round: the tasks' latest dones, `done` this task's)
    /// sent once.
    fn gate_of(
        &self,
        item: &ItemRow,
        now: &str,
        others: &[Other],
        to: &Next,
        done: &str,
    ) -> Result<UnitGate, Stop> {
        let mut dones = vec![format!("{}:{done}", item.id)];
        for o in others {
            let done = rd(self.db.latest_done(&o.id))?;
            let done = done.map(|d| d.id).unwrap_or_default();
            dones.push(format!("{}:{done}", o.id));
        }
        dones.sort_unstable();
        let call = match (&item.parent, rb::after_hand_in(&to.kind)) {
            (Some(minor), true) => Some(ReviewCall {
                unit: minor.clone(),
                cell: to.key.clone(),
                round: aib_store::flow::sha256_hex(&dones.join("\n")),
                step: String::new(),
                at: now.to_owned(),
            }),
            _ => None,
        };
        // 18992 2.2 r1 L1: each other task's last step as read, never a key read as a kind
        let others = others.iter().map(|o| (o.id.clone(), o.last.clone()));
        Ok(UnitGate {
            others: others.collect(),
            call,
        })
    }

    /// 重審單, by the cell its task is in: 審做法 ([`Steps::review_plan`]); 自查, 審成果, or a
    /// review of a done in `lookback` ([`Steps::review_done`]).
    fn prepare_review(
        &self,
        f: &Filing<'_>,
        snap: &Snapshot,
        w: &Where,
        r: &tk::ReviewForm,
    ) -> Result<Prepared, Stop> {
        match w.kind.as_deref() {
            Some(REVIEW_PLAN) => self.review_plan(f, snap, w, r, false),
            Some(REVIEW_SELF) | Some(REVIEW) | Some(LOOKBACK) => {
                self.review_done(f, snap, w, r, false)
            }
            _ => Err(wrong_cell(w.key.as_deref())),
        }
    }

    /// The writer's head is `head`, not the one the done `done` was handed in at (or is it
    /// again): kept, so the reviewers are called off it and its writer to it (2.4.5 B r5 §3).
    /// Not kept, only logged: the next review that meets it keeps it.
    fn seen_moved(&self, done: &str, head: &str, at: &str) {
        let kept = crate::sessions::new_id(HEAD_SEEN_ID_PREFIX)
            .map_err(|_| "no id".to_owned())
            .and_then(|id| {
                let r = aib_store::flow::calls::HeadSeenRow {
                    id,
                    done: done.to_owned(),
                    head: head.to_owned(),
                    at: at.to_owned(),
                };
                self.db.head_seen(r).map_err(|e| e.to_string())
            });
        if let Err(e) = kept {
            tracing::warn!(error = %e, "dev-flow: a head that moved is not kept");
        }
    }

    /// 審做法 (2.2 r3 §2): on the task's latest claim, by a seat of its review list that does
    /// not write it (no done needed). A pass moves it on: to `code`, or past it when a done was
    /// filed after that claim (a 補審 walked after the hand-in); a fail sends it back to 寫做法.
    /// A `late` one moves nothing.
    fn review_plan(
        &self,
        f: &Filing<'_>,
        snap: &Snapshot,
        w: &Where,
        r: &tk::ReviewForm,
        late: bool,
    ) -> Result<Prepared, Stop> {
        let tickets = rd(self.db.tickets_of(&f.item.id))?;
        let is_claim = |t: &TicketRow| t.kind == TicketKind::Claim.as_str();
        let Some(at) = tickets.iter().rposition(is_claim) else {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_claim",
                "a plan is reviewed on its claim; there is none",
                json!({}),
            ));
        };
        let claim = &tickets[at];
        named_latest(f, &claim.id)?;
        let done_after = tickets[at + 1..]
            .iter()
            .any(|t| t.kind == TicketKind::Done.as_str());
        if w.words(REVIEW_PLAN, RULES_ALL).any(|o| o == ALL_OF_CLAIM) {
            let named = read_back(RULES_ALL, tk::rules_of_claim(&claim.body))?;
            let need: Vec<&str> = named.iter().map(String::as_str).collect();
            rules_in(&need, &[&r.rules, &r.rules_not_yet])?;
        }
        let writer = rd(self.db.writer(&f.item.id))?.unwrap_or_default();
        if writer.is_empty() {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_writer",
                "no seat writes this task now; its plan is reviewed once the person names one",
                json!({}),
            ));
        }
        if f.filer.who() == writer {
            return Err(Stop::Flow(FlowRefused::ReviewerIsAuthor));
        }
        let head = rd(self.db.check(&claim.id))?.and_then(|c| c.head);
        let now = self.inspect.head_now(&writer);
        let fields = tk::review_fields(&claim.id, head.as_deref(), &now, &writer);
        cannot_stop(&fields)?;
        let check = NewCheck {
            head,
            about: Some(claim.id.clone()),
            verdict: Some(r.verdict.clone()),
            checks: fields.text(),
        };
        if late {
            return self.ready(f, check, None, w.last.clone(), None);
        }
        let from = w.key.clone().unwrap_or_default();
        let next = if r.verdict == tk::PASS {
            let all = all_handed(&rd(self.others_of(snap, f.item))?);
            let way = Way {
                past_code: done_after,
                hand_in: false,
                all,
                unfiled: false,
            };
            rd(self.next_of(snap, f.item, w, &from, way))?
        } else {
            back_next(w)
        };
        let mv = Move::to_next(&from, REVIEW_PLAN, next, &writer);
        self.ready(f, check, Some(mv), w.last.clone(), None)
    }

    /// 重審單 on the latest done: 審成果 by another seat than its writer, or 自查 by its writer
    /// (2.2), with the head still the one the done was handed in at (read now as files); a pass
    /// on a done with no test record is refused. A fail sends the task back ([`back_next`]); the
    /// pass that lights 合回, or the 自查 that passes, moves it on to its next cell. A `late` one
    /// is of the head the done keeps, whatever its writer did since, and moves nothing.
    fn review_done(
        &self,
        f: &Filing<'_>,
        snap: &Snapshot,
        w: &Where,
        r: &tk::ReviewForm,
        late: bool,
    ) -> Result<Prepared, Stop> {
        let Some(done) = rd(self.db.latest_done(&f.item.id))? else {
            return Err(Stop::Flow(FlowRefused::NoDoneTicket));
        };
        named_latest(f, &done.id)?;
        let kind = w.kind.clone().unwrap_or_default();
        let done_check = rd(self.db.check(&done.id))?;
        if !r.rules_not_yet.is_empty() {
            return Err(answer(
                StatusCode::BAD_REQUEST,
                "ticket_rules",
                "the work is there: a rule is checked now; rules_not_yet is for a plan's review",
                json!({ "field": "rules_not_yet" }),
            ));
        }
        // another seat's review, at 回頭看 too: there a task handed in before the last of its small
        // item is reviewed, and it counts for 合回 all the same (afb95 on 7742a6679 M1)
        if kind != REVIEW_SELF {
            let checks = done_check.as_ref().map_or("", |c| c.checks.as_str());
            self.review_rules(f, w, checks, &r.rules)?;
        }
        let writer = writer_of_done(&done, done_check.as_ref().map(|c| c.checks.as_str()));
        // a done the person filed for its writer: that seat does not review it either
        let others_done = kind != REVIEW_SELF;
        if others_done && done.who == aib_store::flow::PERSON && f.filer.who() == writer {
            return Err(Stop::Flow(FlowRefused::ReviewerIsAuthor));
        }
        let done_head = done_check.as_ref().and_then(|c| c.head.clone());
        let now = self.inspect.head_now(&writer);
        let mut fields = tk::review_fields(&done.id, done_head.as_deref(), &now, &writer);
        cannot_stop(&fields)?;
        let (Some(head), Ok(now)) = (done_head, now) else {
            return Err(Stop::Failed(crate::dev_flow::not_finished()));
        };
        let now = if late { head.clone() } else { now };
        // §7 test 5: the work changed after the done: that done is handed in again first
        if now != head {
            if !rd(settled(&self.db, &f.item.id, &kind))? {
                self.seen_moved(&done.id, &now, f.now);
            }
            return Err(answer(
                StatusCode::CONFLICT,
                "head_moved",
                "the work changed after the done ticket; it is handed in again before review",
                json!({ "done": done.id, "want": head, "now": now }),
            ));
        }
        let pass = r.verdict == tk::PASS;
        let runs = done_check
            .as_ref()
            .map(|c| tk::runs_of(&c.checks))
            .unwrap_or_default();
        // 7.1.2 6.2: each test command that can be told green on its last run, one at least
        // but those the person set aside, read now (2.1.5): pressed after the done was filed, the
        // review sent again passes
        let rows = if pass {
            self.asides_of(&f.item.id)?
        } else {
            Vec::new()
        };
        let asides = runs_aside(&rows);
        let used = tk::last_runs(&runs)
            .into_iter()
            .filter(|r| tk::is_aside(r, &asides))
            .filter_map(|r| rows.iter().find(|a| Some(&a.run) == r.run.as_ref()))
            .map(|a| a.id.as_str())
            .collect::<Vec<&str>>();
        if !used.is_empty() {
            fields.put(RUNS_ASIDE, tk::checked(json!(used)));
        }
        if let (true, Some(short)) = (pass, tk::short_but(&runs, &asides)) {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_test_record",
                "the done ticket has no green test run AIB can tell, or one whose last run is \
                 red (沒有測試紀錄): it cannot pass. The writer runs the test command alone (no \
                 pipe, no ; && || &, no ! in front, not inside $( ), <( ), >( ) or backquotes, \
                 one line) in the foreground, waits until it ends, and hands the done in again: \
                 the work need not change. One in unheard ran and AIB did not hear its result: \
                 the same command is run again; one in too_long printed more than AIB reads, \
                 so it is run again into a file (the same command with > file 2>&1). A command \
                 mistyped is red however often it is run: only then, tell the person which one, \
                 who can press 「這一條不算」 on it in the done ticket",
                json!({
                    "done": done.id,
                    "red": short.red,
                    "unclear": short.unclear,
                    "running": short.running,
                    "unheard": short.unheard,
                    "too_long": short.too_long,
                    "hint": "run_alone",
                }),
            ));
        }
        let check = NewCheck {
            head: Some(head.clone()),
            about: Some(done.id.clone()),
            verdict: Some(r.verdict.clone()),
            checks: fields.text(),
        };
        if late {
            return self.ready(f, check, None, w.last.clone(), None);
        }
        let from = w.key.clone().unwrap_or_default();
        if !pass {
            let mut mv = Move::to_next(&from, &kind, back_next(w), &writer);
            mv.failed = Some(Back {
                ticket: f.id.to_owned(),
                lines: tk::failed_of(f.body),
                person: false,
            });
            return self.ready(f, check, Some(mv), w.last.clone(), None);
        }
        let on = match kind.as_str() {
            REVIEW_SELF => true,
            REVIEW => {
                let vote = Vote {
                    seat: f.filer.who().to_owned(),
                    head,
                    pass,
                };
                rd(merge_state(&self.db, &f.item.id, Some(&vote)))?.lit
            }
            _ => false,
        };
        if !on {
            return self.ready(f, check, None, w.last.clone(), None);
        }
        let others = rd(self.others_of(snap, f.item))?;
        let all = all_handed(&others);
        let way = Way {
            past_code: true,
            hand_in: false,
            all,
            unfiled: false,
        };
        let next = rd(self.next_of(snap, f.item, w, &from, way))?;
        let gate = self
            .gate_of(f.item, f.now, &others, &next, &done.id)
            .map(Some)?;
        let mv = Move::to_next(&from, &kind, next, &writer);
        self.ready(f, check, Some(mv), w.last.clone(), gate)
    }

    /// 2.1.5 §3: a review of the work names every rule the cell asks for: the latest claim's, and
    /// a page's when the done (`checks`, what AIB read of it) touches one.
    fn review_rules(
        &self,
        f: &Filing<'_>,
        w: &Where,
        checks: &str,
        said: &[String],
    ) -> Result<(), Stop> {
        let mut need: Vec<String> = Vec::new();
        for of in w.words(REVIEW, RULES_ALL) {
            match of {
                ALL_OF_CLAIM => {
                    let tickets = rd(self.db.tickets_of(&f.item.id))?;
                    let is_claim = |t: &&TicketRow| t.kind == TicketKind::Claim.as_str();
                    let claim = tickets.iter().rev().find(is_claim);
                    let named = claim.and_then(|t| tk::rules_of_claim(&t.body));
                    need.extend(read_back(RULES_ALL, named)?);
                }
                ALL_OF_WEB if read_back(RULES_ALL, tk::touches_pages(checks))? => {
                    need.extend(tk::PAGE_RULES.map(str::to_owned));
                }
                _ => {}
            }
        }
        let need: Vec<&str> = need.iter().map(String::as_str).collect();
        rules_in(&need, &[said])
    }

    // ---- 2.4.4: the person's own cell, worked and reported by the task's writer (2.4.6: or its
    // tester) ----

    /// The person's own cell the task stands in, for the seat that works it: another seat is 403
    /// `not_the_step_seat`, a task at the 問你 403 `guard_is_owner_only`, one not in such a cell
    /// 409 `wrong_cell`.
    pub(crate) fn own_cell(
        &self,
        snap: &Snapshot,
        item: &str,
        seat: &str,
    ) -> Result<OwnCell, Stop> {
        // one that does not read is the writer's here; the report then says it cannot be read
        let works = match rd(self.db.standing(item))? {
            Standing::Own(s) => s.works,
            Standing::Elsewhere | Standing::Unread => Works::Writer,
        };
        let worker = match works {
            Works::Writer => rd(self.db.writer(item))?,
            Works::Tester => rd(self.db.tester(item))?,
        };
        if worker.as_deref() != Some(seat) {
            return Err(answer(
                StatusCode::FORBIDDEN,
                "not_the_step_seat",
                "only the seat that works this cell reads and reports it",
                json!({}),
            ));
        }
        let w = rd(where_in(&self.db, snap, item))?;
        if w.kind.as_deref() == Some(KIND_ASK) {
            return Err(guard_stop(w.key.as_deref()));
        }
        let custom = match &w.last {
            Some(id) if w.kind.as_deref() == Some(KIND_CUSTOM) => rd(self.db.step_custom(id))?,
            _ => None,
        };
        let (Some((cell, version)), Some(step)) = (custom, w.last.clone()) else {
            return Err(wrong_cell(w.key.as_deref()));
        };
        Ok(OwnCell {
            w,
            step,
            cell,
            version,
        })
    }

    /// What the seat that works it says of the person's own cell its task stands in (2.4.4 §3,
    /// §4), read and decided; [`FlowDb::cell_report`] keeps it. `not_ok`: a row, the task stays.
    /// `ok`: the next cell ([`Steps::next_of`]) with everything a done's move has (the small item
    /// read again, its review asked once, the waits for space and of 等你 first); held, the row is
    /// kept and the move waits. Once the work is handed in, the writer's head must be the one its
    /// latest done was filed at: else 409 `work_changed` (hand it in again first), and 409
    /// `cannot_check` when it cannot be read (R25).
    pub(crate) fn cell_report(&self, r: &Reporting<'_>) -> Result<(CellReport, After), Stop> {
        if rd(self.db.rollback_running(&r.item.project))?.is_some() {
            return Err(Stop::Flow(FlowRefused::RollbackRunning));
        }
        self.joined_first()?;
        let snap = rd(self.db.snapshot())?;
        let o = self.own_cell(&snap, &r.item.id, r.seat)?;
        if o.step != r.step {
            return Err(Stop::Flow(FlowRefused::StepMoved));
        }
        // before a yes is looked for: where it waits it has its turn, and keeps it (18992 on
        // 5b0e160f4 L1). A done of the seat's own on its way to be tested is not walked past
        let wrote = rd(self.db.writer(&r.item.id))?.as_deref() == Some(r.seat);
        if rd(self.db.tester_wait(&r.item.id))?.is_some()
            || (wrote && rd(to_be_tested(&self.db, &snap, &r.item.id))?)
        {
            return Err(answer(
                StatusCode::CONFLICT,
                "waits_for_tester",
                "the task waits here for its tester; nothing is reported or answered meanwhile",
                json!({ "cell": o.cell }),
            ));
        }
        self.only_what_is_joined(&o)?;
        self.yes_first(r, &o)?;
        let mut out = CellReport {
            row: CellReportRow {
                id: r.id.to_owned(),
                step: o.step.clone(),
                item: r.item.id.clone(),
                cell: o.cell.clone(),
                version: o.version,
                result: r.result.to_owned(),
                said: r.said.to_owned(),
                seat: r.seat.to_owned(),
                done: None,
                at: r.now.to_owned(),
            },
            step: None,
            wait: None,
            not_ok_max: NOT_OK_MAX,
            run: self.receipt_named(r, &o)?,
        };
        if r.result != REPORT_OK {
            return Ok((out, After::default()));
        }
        let handed = rb::handed(&o.w.mine(&snap, &r.item.id));
        let check = if handed {
            let (done, check) = self.head_still(r)?;
            out.row.done = Some(done);
            check
        } else {
            NewCheck {
                head: None,
                about: None,
                verdict: None,
                checks: "{}".to_owned(),
            }
        };
        let others = rd(self.others_of(&snap, r.item))?;
        let way = Way {
            past_code: handed,
            hand_in: false,
            all: all_handed(&others),
            unfiled: false,
        };
        let from = o.w.key.clone().unwrap_or_default();
        let ask = rd(self.ask_first(&r.item.id, &o.w))?;
        let asked = ask.is_some();
        let next = match ask {
            Some(guard) => guard,
            None => rd(self.next_of(&snap, r.item, &o.w, &from, way))?,
        };
        let gate = match &out.row.done {
            Some(done) if !asked => Some(self.gate_of(r.item, r.now, &others, &next, done)?),
            _ => None,
        };
        let m = Move::to_next(&from, KIND_CUSTOM, next, r.seat);
        let m = rd(self.worked_by(&r.item.id, m, MovedBy::Itself))?;
        out.wait = self.four_held(r.item, false, r.now, &check, &m)?;
        let mut after = After {
            wait: out.wait.as_ref().map(|w| w.id.clone()),
            ..After::default()
        };
        // held for space: the mark is kept first, the row with the answer; the move is made when
        // there is room, and only with that row there ([`Steps::ready_move`])
        if out.wait.is_some() {
            return Ok((out, after));
        }
        if !self.go(&r.item.id, &m)? {
            after.held = Some(step_held(&r.item.id, &m));
            return Ok((out, after));
        }
        let planned = self.plan(&r.item.id, &m);
        // back to the 問你 it is the done's own step, made late ([`Steps::prepare_done`])
        let again = out.row.done.as_deref().filter(|_| asked);
        let tested = again.map(str::to_owned);
        let (step, lang, own) = self.step_row(r.item, &m, again, r.now)?;
        let (close, open) = match &planned {
            Some(p) => (p.close.clone(), p.open.clone()),
            None => (Vec::new(), Vec::new()),
        };
        let gate = gate.map(|mut g| {
            if let Some(c) = &mut g.call {
                c.step = step.id.clone();
            }
            g
        });
        after = After {
            step: Some(step.clone()),
            planned,
            from_kind: m.from_kind.clone(),
            to_kind: m.to_kind.clone(),
            wait: None,
            held: None,
            late: None,
        };
        out.step = Some(StepWrite {
            after: Some(o.step),
            step,
            close,
            open,
            lang: Some(lang),
            own,
            backfill: m.backfill,
            gate,
            tested,
            over: m.over,
        });
        Ok((out, after))
    }

    /// 2.4.6 §1: the person's yes was for another seat than the one reporting. The task goes back
    /// to the 問你 and nothing of the report is kept (409 `ask_again`).
    fn yes_first(&self, r: &Reporting<'_>, o: &OwnCell) -> Result<(), Stop> {
        if rd(self.yes_stands(&r.item.id, &o.w))? {
            return Ok(());
        }
        if let (Some(guard), Some(from)) = (own_guard(&o.w), &o.w.key) {
            let step = Step {
                item: r.item.id.clone(),
                who: who_of(r.seat),
                from: from.clone(),
                to: guard.key.clone(),
            };
            rd(self.move_now(&step, true, None))?;
        }
        Err(answer(
            StatusCode::CONFLICT,
            "ask_again",
            "the person said yes to another seat; the person is asked again first",
            json!({ "cell": o.cell }),
        ))
    }

    /// The receipt the report names, as aibd read it (2.4.6 §2, §3); none: the cell asks for none.
    /// One that asks takes no report without: an `ok` needs one that passes, a `not_ok` one that
    /// has a result of the tests.
    fn receipt_named(&self, r: &Reporting<'_>, o: &OwnCell) -> Result<Option<ReportRun>, Stop> {
        let ok = r.result == REPORT_OK;
        let no = |code: &str, message: &str| {
            let of = json!({ "cell": o.cell, "run": r.run });
            Err(answer(StatusCode::CONFLICT, code, message, of))
        };
        let proof = match rd(receipt::wanted(&self.db, &o.cell, o.version))? {
            Wanted::Nothing if r.run.is_none() => return Ok(None),
            Wanted::Heard { knives } if r.run.is_none() => {
                if ok {
                    self.tests_heard(r, o, knives)?;
                }
                return Ok(None);
            }
            Wanted::Nothing | Wanted::Heard { .. } => {
                return no(
                    "receipt_not_wanted",
                    "this cell asks for no receipt: name none",
                );
            }
            Wanted::Unread => {
                return no(
                    "cannot_check",
                    "the receipt this cell asks for could not be read",
                );
            }
            Wanted::Proof(p) => p,
        };
        let Some(run) = r.run else {
            return if ok {
                no(
                    "receipt_needed",
                    "this cell asks for a receipt: name its run",
                )
            } else {
                no(
                    "receipt_no_verdict",
                    "name the run of the receipt that shows it",
                )
            };
        };
        let rows = match rd(receipt::done_head(&self.db, &r.item.id))? {
            Some(of) => rd(receipt::rows_for(&self.db, &of, proof))?,
            None => Vec::new(),
        };
        match receipt::named(&rows, run, proof, ok) {
            Ok(named) => Ok(Some(named)),
            Err(code) => no(code, receipt::why_not(code)),
        }
    }

    /// 2.1.5 §3: AIB heard the reporting seat run a test in this step, the last run of each green,
    /// and where `knives` a knife script too ([`tk::not_heard`]); else the 409 says what is short
    /// and nothing is kept. Which commit they ran on is not looked at: that is a receipt's.
    fn tests_heard(&self, r: &Reporting<'_>, o: &OwnCell, knives: bool) -> Result<(), Stop> {
        let Some(step) = rd(self.db.step(&o.step))? else {
            return Err(Stop::Failed(crate::dev_flow::not_finished()));
        };
        let ran = self.inspect.commands(r.seat, &step.at, r.now);
        let ran = ran.map_err(|e| {
            let why = tk::cannot_code(&e);
            let says = tk::commands_unread_says(why);
            let of = json!({ "cell": o.cell, "why": why });
            answer(StatusCode::CONFLICT, "cannot_check", says, of)
        })?;
        let asides = runs_aside(&self.asides_of(&r.item.id)?);
        let Some((code, short)) = tk::not_heard(&ran, knives, &asides) else {
            return Ok(());
        };
        Err(answer(
            StatusCode::CONFLICT,
            code,
            tk::not_heard_says(code),
            json!({
                "cell": o.cell,
                "since": step.at,
                "red": short.red,
                "unclear": short.unclear,
                "running": short.running,
                "unheard": short.unheard,
                "too_long": short.too_long,
            }),
        ))
    }

    /// What AIB heard the tester of `item` run in the cell it stands in ([`tk::heard_json`]);
    /// null: AIB is to hear nothing there. `runs` null: not read.
    pub(crate) fn heard_here(&self, item: &str, now: &str) -> aib_store::Result<Value> {
        let Some(h) = self.heard_of(item)? else {
            return Ok(Value::Null);
        };
        let knives = h.knives;
        let asides = runs_aside(&self.db.run_asides(item)?);
        Ok(match self.inspect.commands(&h.seat, &h.since, now) {
            Ok(ran) => tk::heard_json(&ran, knives, &asides),
            Err(e) => {
                let why = tk::cannot_code(&e);
                json!({
                    "knives": knives,
                    "runs": null,
                    "more": 0,
                    "short": "cannot_check",
                    "why": why,
                })
            }
        })
    }

    /// Whose runs AIB hears in the cell `item` stands in, and from when; none: it is to hear
    /// nothing there.
    fn heard_of(&self, item: &str) -> aib_store::Result<Option<HeardOf>> {
        let Some(step) = self.db.last_step(item)? else {
            return Ok(None);
        };
        let Some((cell, version)) = self.db.step_custom(&step.id)? else {
            return Ok(None);
        };
        let Wanted::Heard { knives } = receipt::wanted(&self.db, &cell, version)? else {
            return Ok(None);
        };
        let seat = self.db.tester(item)?;
        Ok(seat.map(|seat| HeardOf {
            seat,
            since: step.at,
            knives,
        }))
    }

    /// The runs of `item` the person set aside (2.1.5); not read back: 沒辦法核, never as none.
    fn asides_of(&self, item: &str) -> Result<Vec<RunAsideRow>, Stop> {
        read_back(RUNS_ASIDE, self.db.run_asides(item).ok())
    }

    /// From when the runs of `writer` are the task's: its first claim since it was named, or the
    /// last done that was sent back ([`aib_store::flow::FlowDb::runs_begin`]), so that a claim
    /// filed again hides no red run (afb95 on 7ce3fe60a L1); a claim from before that rule: the
    /// latest claim, as it was then. With them the runs that went on as the done sent back was
    /// handed in, for bad news only ([`tk::ran_from`]).
    fn runs_from(&self, item: &str, writer: &str, claim: &TicketRow) -> Result<tk::RunsFrom, Stop> {
        let Some(b) = rd(self.db.runs_begin(item, writer))? else {
            return Ok(tk::RunsFrom::at(&claim.at));
        };
        let check = rd(self.db.check(&b.claim))?;
        let first = check.is_some_and(|c| tk::counts_from_first(&c.checks));
        if !first {
            return Ok(tk::RunsFrom::at(&claim.at));
        }
        let mut from = tk::RunsFrom::at(b.at());
        if let Some(done) = &b.back {
            let check = rd(self.db.check(done))?;
            from.left = check.map_or_else(Vec::new, |c| tk::went_on(&c.checks, &b.claimed_at));
        }
        Ok(from)
    }

    /// The run `run` of `item` the person may set aside (2.1.5 這一條不算), of what AIB heard now:
    /// its tester's in the cell it stands in, or its writer's since they are the task's. 404 where
    /// it is neither; 409 where its command ran again since, where it is not red nor unheard, and
    /// where the runs cannot be read (R25).
    pub(crate) fn run_to_put_aside(
        &self,
        item: &str,
        run: &str,
        now: &str,
    ) -> Result<tk::TestRun, Stop> {
        let mut of: Vec<(String, tk::RunsFrom)> = Vec::new();
        if let Some(h) = rd(self.heard_of(item))? {
            of.push((h.seat, tk::RunsFrom::at(&h.since)));
        }
        let tickets = rd(self.db.tickets_of(item))?;
        let last = |k: TicketKind| tickets.iter().rev().find(|t| t.kind == k.as_str());
        if let (Some(done), Some(claim)) = (last(TicketKind::Done), last(TicketKind::Claim)) {
            let check = rd(self.db.check(&done.id))?;
            let writer = writer_of_done(done, check.as_ref().map(|c| c.checks.as_str()));
            let since = self.runs_from(item, &writer, claim)?;
            of.push((writer, since));
        }
        let no = |status, code: &str, says: &str| {
            Err(answer(
                status,
                code,
                says,
                json!({ "item": item, "run": run }),
            ))
        };
        let mut unread = None;
        for (seat, since) in of {
            let runs = match tk::ran_from(&*self.inspect, &seat, &since, now) {
                Ok(ran) => tk::tests_in(&ran),
                Err(e) => {
                    unread = Some(tk::commands_unread_says(tk::cannot_code(&e)));
                    continue;
                }
            };
            let its = |r: &&tk::TestRun| r.run.as_deref() == Some(run);
            let Some(r) = runs.iter().rev().find(its) else {
                continue;
            };
            if !tk::last_runs(&runs).iter().any(its) {
                return no(
                    StatusCode::CONFLICT,
                    "run_again_since",
                    "this command ran again since: the later run counts, and this one no more",
                );
            }
            if !tk::may_put_aside(r) {
                return no(
                    StatusCode::CONFLICT,
                    "run_not_short",
                    "only a run that ended red, or whose result was not heard, is set aside",
                );
            }
            return Ok(r.clone());
        }
        match unread {
            Some(says) => no(StatusCode::CONFLICT, "cannot_check", says),
            None => no(
                StatusCode::NOT_FOUND,
                "run_missing",
                "no such run of this task is counted now",
            ),
        }
    }

    /// The version the step entered the cell at asks for nothing the flow does not do yet (§1,
    /// §3, test 9): a cell changed to be reviewed, or given to another AI, after it was put in
    /// the rulebook stops its task here, never walked past (R25), until the person changes the
    /// cell back: its latest version asking for nothing more lets the task on (18992 碼 M1).
    fn only_what_is_joined(&self, o: &OwnCell) -> Result<(), Stop> {
        let asks = |version: Option<i64>| -> aib_store::Result<Option<rb::Wrong>> {
            let v = self.db.custom_version(&o.cell, version)?;
            Ok(v.map_or(Some(crate::dev_flow_custom::UNREAD), |v| {
                crate::dev_flow_custom::not_joined(&v.body_json)
            }))
        };
        let Some(why) = rd(asks(Some(o.version)))? else {
            return Ok(());
        };
        // a version that does not read is never passed over (afb95 碼 N1)
        let unread = why.code == crate::dev_flow_custom::UNREAD.code;
        if !unread && rd(asks(None))?.is_none() {
            return Ok(());
        }
        Err(answer(
            StatusCode::CONFLICT,
            why.code,
            why.message,
            json!({ "cell": o.cell, "version": o.version }),
        ))
    }

    /// 2.4.4 §4: the writer's head now is the head its latest done was filed at; that done's id
    /// and its check (what the waits of 等你 count). The writer's whoever reports (2.4.6 §1): a
    /// tester has no work of its own in the task, and the writer is called to a head that moved.
    fn head_still(&self, r: &Reporting<'_>) -> Result<(String, NewCheck), Stop> {
        let Some(done) = rd(self.db.latest_done(&r.item.id))? else {
            return Err(Stop::Flow(FlowRefused::NoDoneTicket));
        };
        let check = rd(self.db.check(&done.id))?;
        let want = check.as_ref().and_then(|c| c.head.clone());
        let Some(writer) = rd(self.db.writer(&r.item.id))? else {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_writer",
                "no seat writes this task now; its work is compared once the person names one",
                json!({}),
            ));
        };
        let head = self.inspect.head_now(&writer);
        let fields = tk::review_fields(&done.id, want.as_deref(), &head, &writer);
        cannot_stop(&fields)?;
        let (Some(want), Ok(now)) = (want, head) else {
            return Err(Stop::Failed(crate::dev_flow::not_finished()));
        };
        if now != want {
            if writer != r.seat {
                self.seen_moved(&done.id, &now, r.now);
            }
            return Err(answer(
                StatusCode::CONFLICT,
                "work_changed",
                "the work changed after the done ticket; hand it in again, then report",
                json!({ "done": done.id, "want": want, "now": now }),
            ));
        }
        let checks = check.map(|c| c.checks).unwrap_or_default();
        let check = NewCheck {
            head: Some(want),
            about: None,
            verdict: None,
            checks,
        };
        Ok((done.id, check))
    }

    /// The spans the person's yes ends and begins ([`FlowDb::guard_pass`]): the wait at the 問你
    /// ends, the work in the cell after it begins, of the seat that works it. None without a time
    /// keeper or such a seat.
    pub(crate) fn guard_spans(&self, item: &str) -> aib_store::Result<Option<Planned>> {
        let snap = self.db.snapshot()?;
        let w = where_in(&self.db, &snap, item)?;
        let i = w.old.iter().position(|c| Some(&c.key) == w.key.as_ref());
        let (Some(i), Some(from)) = (i, &w.key) else {
            return Ok(None);
        };
        let Some((to, _)) = guarded_at(&w.old, i) else {
            return Ok(None);
        };
        let next = Next {
            key: to.to_owned(),
            kind: KIND_CUSTOM.to_owned(),
            backfill: None,
            over: Vec::new(),
        };
        let writer = self.db.writer(item)?.unwrap_or_default();
        let m = Move::to_next(from, KIND_ASK, next, &writer);
        let m = self.worked_by(item, m, MovedBy::Itself)?;
        Ok(self.plan(item, &m))
    }

    /// The person's yes is written: its step's event, its spans' marks, the cell's seat told.
    pub(crate) fn guard_passed(&self, step: &StepRow, planned: Option<Planned>) {
        let after = After {
            step: Some(step.clone()),
            planned,
            from_kind: KIND_ASK.to_owned(),
            to_kind: KIND_CUSTOM.to_owned(),
            ..After::default()
        };
        self.written(after, true);
    }

    /// 合回 of `item` was pressed and its writer's work is in the folder it merges into (merged
    /// now, or there already): the `merged` mark of `item` and of every other task that writer
    /// handed in last whose done passed (合回 lit) and whose head that folder holds, each once a
    /// done (aeb5c B r5 M2 a; 18992: one not reviewed gets none, the mark starts its cleanup).
    /// Whether `item` has its mark.
    pub fn record_merged(&self, item: &str) -> aib_store::Result<bool> {
        let writer_at = |id: &str| -> aib_store::Result<Option<(String, String)>> {
            let Some(d) = self.db.latest_done(id)? else {
                return Ok(None);
            };
            let checks = self.db.check(&d.id)?.map(|c| c.checks);
            Ok(Some((writer_of_done(&d, checks.as_deref()), d.at)))
        };
        let Some((writer, _)) = writer_at(item)? else {
            return Ok(false);
        };
        let tasks = self.db.items_done_by(&writer)?;
        let marks = self.db.after_marks()?;
        let mut kept = false;
        let mut new = false;
        for t in &tasks {
            let Some((_, at)) = writer_at(t)?.filter(|(w, _)| *w == writer) else {
                continue;
            };
            let merged = aib_store::flow::MARK_MERGED;
            let mut there = marks
                .iter()
                .any(|m| m.item == *t && m.kind == merged && m.at >= at);
            let state = merge_state(&self.db, t, None)?;
            if let (false, true, Some(head)) = (there, state.lit, &state.head) {
                match self.inspect.base_holds(&writer, head) {
                    Ok(Some(now)) => {
                        let put = crate::dev_flow_afterclean::keep_merged(&self.db, t, &now, &at);
                        there = put.is_some();
                        new |= put == Some(true);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        tracing::warn!(why = ?e, item = %t, "dev-flow: whether a task is merged not read");
                    }
                }
            }
            kept |= there && t == item;
        }
        if new {
            crate::dev_flow_afterclean::kick();
        }
        Ok(kept)
    }

    /// `review` ([`review_now`]'s) of work 合回 is lit for and that is not merged yet, with
    /// `not_here`: 合回 can never take it here ([`Call::mergeable`]; not read: it is not said),
    /// and then not lit; else with `brings`: what it would bring that is not passed, for the
    /// person to see before pressing (r10b; not read: not there, and 合回 asks again).
    pub fn merge_here(&self, item: &str, mut review: Value) -> aib_store::Result<Value> {
        review["not_here"] = json!(false);
        // not `review["lit"]`: a copy that is gone has no head to read, and is said to be gone
        let m = merge_state(&self.db, item, None)?;
        if !m.lit {
            return Ok(review);
        }
        let (Some(done), Some(head), Some(writer)) = (m.done, m.head, m.writer) else {
            return Ok(review);
        };
        let at = self.db.latest_done(item)?.map(|d| d.at).unwrap_or_default();
        let merged = aib_store::flow::MARK_MERGED;
        let marks = self.db.after_marks()?;
        let mut of = marks.iter().filter(|m| m.item == item && m.kind == merged);
        if of.any(|m| m.at >= at) {
            return Ok(review);
        }
        if self.call.mergeable(&writer) == Some(false) {
            review["lit"] = json!(false);
            review["not_here"] = json!(true);
            return Ok(review);
        }
        if review["lit"] != true {
            return Ok(review);
        }
        let want = Reviewed {
            item: item.to_owned(),
            done,
            head,
            writer,
        };
        match self.inspect.brings(&self.db, &want) {
            Ok(b) => review["brings"] = b.json(&want.writer),
            Err(e) => tracing::debug!(why = ?e, "dev-flow: what 合回 would bring not read"),
        }
        Ok(review)
    }

    /// The ticket is written: its step's event, its spans' marks, then the calls its move makes.
    pub fn filed(&self, after: After) {
        self.written(after, true);
    }

    /// The row of an `ok` held for space is there now: when the wait was let go meanwhile (room
    /// again between the mark and the row: the move saw no `ok` and stayed), the move is made
    /// here, else nobody makes it (aeb5c 2.4.4 碼 L3).
    fn held_ok(&self, step: &Step) {
        let waits = |m: &ResourceMark| m.state == MARK_WAITING || m.state == MARK_ASKED;
        match self.db.last_mark(&step.item) {
            Ok(m) if m.as_ref().is_some_and(waits) => {}
            Ok(_) => self.move_on(step),
            Err(e) => tracing::warn!(error = %e, "dev-flow: the wait of an ok not read"),
        }
    }

    /// [`Steps::filed`]; `calls` false for the person's own step back (§E tells the writer).
    fn written(&self, after: After, calls: bool) {
        // the wait the ticket brought: its row is there when it was new (the same words asked
        // again kept the older row, journaled when it was written)
        if let Some(id) = &after.wait {
            match self.db.wait_by_id(id) {
                Ok(Some(_)) => {
                    crate::dev_flow::journal_new(&self.db, &self.store, FlowTable::Waits, id);
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "dev-flow: the wait not read for its event"),
            }
        }
        if let Some(step) = &after.held {
            self.held_ok(step);
        }
        if let Some((late, to)) = after
            .late
            .as_ref()
            .and_then(|l| Some((l, l.tell.as_ref()?)))
        {
            if let Some(text) = late_words(late) {
                let key = format!("{LATE_KEY_PREFIX}{}", late.ticket);
                self.call.note(to, &text, &key);
            }
        }
        let Some(step) = after.step else {
            return;
        };
        // 2.4.6: no room in the tester's cell, so the store kept a wait in the step's place
        let kept = self.db.step(&step.id).unwrap_or_else(|e| {
            let item = &step.item;
            tracing::warn!(error = %e, %item, "dev-flow: the step not read for its event");
            None
        });
        if kept.is_none() {
            if let (Some(k), Some(mut p)) = (&self.keeper, after.planned) {
                p.open.clear();
                k.planned_written(&p);
            }
            return;
        }
        crate::dev_flow::journal_new(&self.db, &self.store, FlowTable::Steps, &step.id);
        if let (Some(k), Some(p)) = (&self.keeper, &after.planned) {
            k.planned_written(p);
            if let Some(r) = &self.resource {
                r.spans_moved();
            }
        }
        if calls && is_back(&after.from_kind, &after.to_kind) {
            if let Err(e) = self.stuck_ask(&step.item) {
                tracing::warn!(error = %e, item = %step.item, "dev-flow: the sent-back ask not made");
            }
        }
        // 18992 2.2 r1 M2: a task landing in lookback may leave its small item all waiting
        if calls && after.to_kind == LOOKBACK {
            match self.db.item(&step.item) {
                Ok(Some(it)) => self.walk_pending(it.parent.as_deref().unwrap_or(&it.id)),
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "dev-flow: the task not read for 補審"),
            }
        }
    }

    /// Whether the person's yes before the cell the task is in was for the seat that works it now
    /// (2.4.6 §1).
    fn yes_stands(&self, item: &str, w: &Where) -> aib_store::Result<bool> {
        match &w.last {
            Some(step) => self.db.yes_stands(item, step),
            None => Ok(true),
        }
    }

    /// The 問你 the task in the person's own cell goes back to before anything else (aeb5c 碼 r2
    /// M1): there is one before the cell and the person's yes is not to the task's latest done
    /// (handed in again with no room to step back, or no yes was asked for when it went in), or
    /// not for the seat that works the cell now (2.4.6 §1).
    fn ask_first(&self, item: &str, w: &Where) -> aib_store::Result<Option<Next>> {
        let Some(guard) = own_guard(w).filter(|_| w.kind.as_deref() == Some(KIND_CUSTOM)) else {
            return Ok(None);
        };
        let steps = self.db.steps_of(item)?;
        let yes = match steps.iter().rev().nth(1) {
            Some(before) => self.db.guard_answer(&before.id)?,
            None => None,
        };
        let done = self.db.latest_done(item)?.map(|d| d.id);
        let stands = yes.is_some_and(|y| y.done == done) && self.yes_stands(item, w)?;
        Ok((!stands).then(|| Next::at(guard, None)))
    }

    /// Whether the person said the cell `key` is not run on the latest done of `item` (2.4.6 §5).
    fn left_out(&self, snap: &Snapshot, item: &str, key: &str) -> aib_store::Result<bool> {
        let (book, _) = book_in(snap, item);
        let all = self.db.not_runs(item, &book, false)?;
        Ok(all.iter().any(|n| n.cell == key))
    }

    /// Whether the writer's last word on the cell `step` entered is an `ok` that still stands:
    /// one about the task's latest done, or said before any was asked for (18992 碼 L1: a done
    /// filed after it is other work).
    fn ok_stands(&self, item: &str, step: &str) -> aib_store::Result<bool> {
        let said = self.db.last_report(step)?;
        let Some(r) = said.filter(|r| r.result == REPORT_OK) else {
            return Ok(false);
        };
        Ok(r.done.is_none() || self.db.latest_done(item)?.map(|d| d.id) == r.done)
    }

    /// What a start, or the plugin switched on, makes again: the 補審 asked for while a rollback
    /// held the lock (aeb5c int6 L1), then every seat's calls looked at (2.4.5 B): a call a stop
    /// lost has no letter yet and goes now, under its own key (R11). Both ways in look at the
    /// plugin first: off, no seat is called (aeb5c int7 M1).
    pub fn made_again(&self) {
        self.walk_all_pending();
        self.let_in();
        self.desk.everyone();
    }

    /// [`BackSeen`] of `b`.
    pub fn back_seen(&self, b: &aib_store::flow::SendBackRow) -> BackSeen {
        // since 2.4.5 B the writer's call says it; a 不對 from before has its own note
        let told = self.db.told_of_back(&b.item, &b.id).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "dev-flow: whether a 不對 was told not read");
            None
        });
        let to = told.or_else(|| self.call.sent_to(&format!("{BACK_KEY_PREFIX}{}", b.id)));
        let to_name = to
            .as_deref()
            .and_then(|s| crate::dev_flow_api::writer_seen(&self.store, s).0);
        let writer = b.writer.as_deref();
        BackSeen {
            to,
            to_name,
            writer_archived: writer.is_some_and(|w| archived(&self.store, w)),
        }
    }

    /// A review sent the task back: the same line a third time asks the person (a notice only).
    fn stuck_ask(&self, item: &str) -> aib_store::Result<()> {
        let Some((review, lines)) = self.last_fail(item)? else {
            return Ok(());
        };
        let times = sent_back(&self.db, item)?;
        let stuck: Vec<(i64, usize)> = times
            .into_iter()
            .filter(|(n, t)| lines.contains(n) && *t >= SENT_BACK_ASK)
            .collect();
        if let Some((n, t)) = stuck.first() {
            let project = self.db.item(item)?.map(|i| i.project).unwrap_or_default();
            let ev = ask_event(&project, item, &review, *n, *t);
            match self.store.append_next(ev) {
                Ok(_) => {}
                Err(e) if e.is_event_id_taken() => {}
                Err(e) => tracing::warn!(error = %e, "dev-flow: the sent-back ask not written"),
            }
        }
        Ok(())
    }

    /// A step held for space goes on (3.4.0, [`Mover`]): the same move, written now with its
    /// spans, if the task is still in the cell it was in; then the calls the move makes.
    pub fn move_held(&self, step: &Step) -> aib_store::Result<bool> {
        self.move_now(step, true, None)
    }

    /// The person's 「不對」 (甲段其餘 §E, 6.1): the task back from the review step it waits in
    /// (自查, 審成果, 你審 or `lookback`, by kind, or the person's own cell and its 問你 once the
    /// work is handed in, 2.4.4 r2 L3; its last step, `from`) to the cell
    /// [`back_next`] gives, worked by the writer the 不對 named (`seat:<id>`; empty: no span
    /// begins). The kind of the cell it went to; not in one of those any more: none. No call: the
    /// 不對 tells the writer itself.
    pub fn step_back(
        &self,
        item: &str,
        who: &str,
        from: &str,
    ) -> aib_store::Result<Option<String>> {
        let snap = self.db.snapshot()?;
        let w = where_in(&self.db, &snap, item)?;
        let kind = w.kind.as_deref().unwrap_or_default();
        let own = rb::is_own(kind) && rb::handed(&w.mine(&snap, item));
        if w.key.as_deref() != Some(from) || !(own || BACK_FROM.contains(&kind)) {
            return Ok(None);
        }
        let next = back_next(&w);
        let step = Step {
            item: item.to_owned(),
            who: who.to_owned(),
            from: from.to_owned(),
            to: next.key,
        };
        Ok(self.move_now(&step, false, None)?.then_some(next.kind))
    }

    /// The person's 對 on a 你審 cell (18992 L3): the task, still in `cell`, goes on to its next
    /// cell; the small item's own 驗收 is another verdict (`minor_accept`). Not there: `false`.
    pub fn person_passed(&self, item: &str, cell: &str) -> aib_store::Result<bool> {
        let Some(it) = self.db.item(item)? else {
            return Ok(false);
        };
        let snap = self.db.snapshot()?;
        let w = where_in(&self.db, &snap, item)?;
        if w.key.as_deref() != Some(cell) || w.kind.as_deref() != Some(REVIEW_PERSON) {
            return Ok(false);
        }
        let all = all_handed(&self.others_of(&snap, &it)?);
        let way = Way {
            past_code: true,
            hand_in: false,
            all,
            unfiled: false,
        };
        let next = self.next_of(&snap, &it, &w, cell, way)?;
        let who = self.db.writer(item)?;
        let step = Step {
            item: item.to_owned(),
            who: who.map(|w| who_of(&w)).unwrap_or_default(),
            from: cell.to_owned(),
            to: next.key,
        };
        self.move_now(&step, true, next.backfill.as_deref())
    }

    /// The 補審 of the small item `minor` still to walk, one walked now when every task of it
    /// waits in `lookback` (18992 2.2 r1 M2: after a 2.2 act, and after any step that lands a
    /// task of it in `lookback`); one whose step is written is its task's. The next one is
    /// walked when that task lands in `lookback` again.
    pub fn walk_pending(&self, minor: &str) {
        if let Ok(snap) = self.db.snapshot() {
            self.walk_pending_in(&snap, minor);
        }
    }

    /// [`Steps::walk_pending`] by `snap`; whether a task went.
    fn walk_pending_in(&self, snap: &Snapshot, minor: &str) -> bool {
        for b in rb::pending_backfills(snap, minor) {
            if snap.backfill_steps.iter().any(|(_, bf)| *bf == b.id) {
                continue;
            }
            match self.walk_backfill(snap, minor, &b.id) {
                Ok(true) => return true,
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "dev-flow: a 補審 not walked"),
            }
        }
        false
    }

    /// [`Steps::walk_pending`] for every small item (after a 2.2 act, and once a rollback ended).
    pub fn walk_all_pending(&self) {
        self.walk_pending_of(None);
    }

    /// The tasks of `project` (none: of all) the person said 不對 to and no step took back (the
    /// 不對 and its step are two writes: a stop came between them, or the task was put aside): taken
    /// back now. One put aside, or under a rollback, moves at the next look ([`Steps::step_back`]).
    fn sent_back_owed(&self, project: Option<&str>) {
        let look = || -> aib_store::Result<()> {
            let snap = self.db.snapshot()?;
            let here = |i: &&ItemRow| project.is_none_or(|p| i.project == p);
            for i in snap.items.iter().filter(here) {
                if !self.db.sent_back_now(&i.id)? {
                    continue;
                }
                let Some(at) = where_in(&self.db, &snap, &i.id)?.key else {
                    continue;
                };
                let who = self.db.writer(&i.id)?;
                let who = who.map(|w| who_of(&w)).unwrap_or_default();
                if self.step_back(&i.id, &who, &at)?.is_some() {
                    tracing::info!(item = %i.id, "dev-flow: 不對 from before; sent back now");
                }
            }
            Ok(())
        };
        if let Err(e) = look() {
            tracing::warn!(error = %e, "dev-flow: whether a 不對 is owed its step not read");
        }
    }

    /// [`Steps::walk_all_pending`] of the small items of `project` (none: of all), by one
    /// snapshot (18992 on e031c9f89 L1): what moved since stops a step by its own gate.
    fn walk_pending_of(&self, project: Option<&str>) {
        self.sent_back_owed(project);
        let Ok(snap) = self.db.snapshot() else {
            return;
        };
        let here = |i: &&ItemRow| project.is_none_or(|p| i.project == p);
        let here: HashSet<&str> = snap.items.iter().filter(here).map(|i| &*i.id).collect();
        let tasks = rb::tasks_of(&snap).into_iter();
        let tasks = tasks.filter(|(t, _)| here.contains(t.as_str()));
        let mut minors: Vec<String> = tasks.map(|(_, m)| m).collect();
        minors.sort_unstable();
        minors.dedup();
        for minor in minors {
            // a task of it went: what is left is for when that one is back
            if self.walk_pending_in(&snap, &minor) {
                continue;
            }
            if let Err(e) = self.walk_handed(&snap, &minor) {
                tracing::warn!(error = %e, %minor, "dev-flow: a review that is due not begun");
            }
        }
    }

    /// 2.4.5 B 做法 r8 §3: the small item whose last task not handed in was put aside or moved
    /// away. No ticket takes the others to the review they were handed in for, so the task handed
    /// in last is taken there now, by the way its own hand-in would have gone ([`Steps::next_of`],
    /// every task handed in). `false`: a task is still to hand in or is in a review (that one's
    /// pass takes the small item on), no review is owed since the last hand-in by the version they
    /// were handed in under (a version added later asks with a 補審), the person accepted the small
    /// item, or it moved meanwhile.
    fn walk_handed(&self, snap: &Snapshot, minor: &str) -> aib_store::Result<bool> {
        let unit = unit_in(snap, minor);
        if unit.is_empty() || self.db.done(minor)? {
            return Ok(false);
        }
        let done = TicketKind::Done.as_str();
        let mut last: Option<(usize, &String, Where)> = None;
        for t in &unit {
            let w = where_in(&self.db, snap, t)?;
            if w.kind.as_deref() != Some(LOOKBACK) || to_be_tested(&self.db, snap, t)? {
                return Ok(false);
            }
            let handed = snap
                .moves
                .iter()
                .rposition(|m| m.item == *t && m.ticket_kind.as_deref() == Some(done));
            let later = last.as_ref().map(|(n, ..)| *n) < handed;
            if let (true, Some(at)) = (later, handed) {
                last = Some((at, t, w));
            }
        }
        let Some((_, t, w)) = last else {
            return Ok(false);
        };
        let Some(item) = snap.items.iter().find(|i| i.id == *t) else {
            return Ok(false);
        };
        let ids: Vec<&str> = unit.iter().map(String::as_str).collect();
        let walks = rb::walks_of(snap, &ids, &[w.old.as_slice(), w.cells.as_slice()]);
        let owed = |c: &Cell| rb::after_hand_in(&c.kind) && !rb::walked(&walks, &c.kind);
        if !w.old.iter().any(owed) {
            return Ok(false);
        }
        let way = Way {
            past_code: true,
            hand_in: false,
            all: true,
            unfiled: false,
        };
        let next = self.next_of(snap, item, &w, HAND_IN, way)?;
        if next.kind == LOOKBACK {
            return Ok(false);
        }
        let Some(done) = self.db.latest_done(&item.id)? else {
            return Ok(false);
        };
        let others = self.others_of(snap, item)?;
        let now = crate::sessions::now_rfc3339();
        let gate = self.gate_of(item, &now, &others, &next, &done.id);
        let Some(mut gate) = read_or_said(gate, minor) else {
            return Ok(false);
        };
        let who = self.db.writer(&item.id)?;
        let step = Step {
            item: item.id.clone(),
            who: who.map(|w| who_of(&w)).unwrap_or_default(),
            from: w.key.clone().unwrap_or_default(),
            to: next.key,
        };
        let ready = self.ready_move(&step, next.backfill.as_deref());
        let Some(mut ready) = read_or_said(ready, minor).flatten() else {
            return Ok(false);
        };
        // the round names its step, as a hand-in's does: 驗收 waits for a review that is out
        if let Some(c) = &mut gate.call {
            c.step = ready.write.step.id.clone();
        }
        ready.write.gate = Some(gate);
        if !self.db.move_step(ready.write)? {
            return Ok(false);
        }
        self.written(ready.after, true);
        Ok(true)
    }

    /// After the act `kind` (as [`Desk::after`]): one of [`CHANGES_UNIT`] may have left every task
    /// of a small item handed in ([`Steps::walk_handed`]); then the seats' calls.
    pub fn after_act(&self, kind: &str, seat: Option<&str>, status: StatusCode, body: &mut Value) {
        if status == StatusCode::OK && CHANGES_UNIT.contains(&kind) {
            // the answer names the item; not read, every project is looked at
            let id = &body["item"];
            let id = id["id"].as_str().or(id.as_str());
            let item = id.and_then(|i| self.db.item(i).ok().flatten());
            self.walk_pending_of(item.as_ref().map(|i| i.project.as_str()));
        }
        // before the seats are judged: whom the place goes to is called in the same look
        if crate::dev_flow_desk::no_calls(kind).is_none() {
            self.let_in();
        }
        self.desk.after(kind, seat, status, body);
    }

    /// 2.4.6 做法 r11 §4: the tasks that wait for their tester go in while there is room, the one
    /// that has waited longest first. Who tests a task is read now, never from the wait. Looked at
    /// after every act that may have made room, at a start, and once a held step went on; one not
    /// read is for the next look (R2: no timer).
    pub(crate) fn let_in(&self) {
        let waits = match self.db.tester_waits_open() {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the waits for a tester not read");
                return;
            }
        };
        for w in waits {
            match self.goes_in(&w) {
                Ok(true) => tracing::info!(item = %w.item, "dev-flow: a task goes in to be tested"),
                Ok(false) => {}
                Err(e) => {
                    let item = &w.item;
                    tracing::warn!(error = %e, %item, "dev-flow: a waiting task not moved");
                }
            }
        }
    }

    /// The task of `wait` goes on, when there is room where it goes now: the rulebook may have
    /// changed while it waited, so its next cell is looked for again, from where it stands (`next`)
    /// or from the cell it was to be tested from (`again`; gone from the rulebook, from 交完成單).
    /// `false`: no room, no tester there (its seat put away), put aside, moved, or handed in since
    /// (that hand-in has its own move, held for room on the disk or for the person): the wait and
    /// its turn are as they were. Room on the disk was asked for at the hand-in or the report that
    /// brought it here, and is not again (18992 N1), as for a task its small item let go of.
    fn goes_in(&self, wait: &TesterWait) -> aib_store::Result<bool> {
        let Some(item) = self.db.item(&wait.item)? else {
            return Ok(false);
        };
        let snap = self.db.snapshot()?;
        let w = where_in(&self.db, &snap, &item.id)?;
        let done = self.db.latest_done(&item.id)?.map(|d| d.id);
        if w.last.as_ref() != Some(&wait.step) || done != wait.done {
            return Ok(false);
        }
        let from = w.key.clone().unwrap_or_default();
        let again = wait.why == WAIT_AGAIN;
        let others = self.others_of(&snap, &item)?;
        let way = Way {
            past_code: again || rb::handed(&w.mine(&snap, &item.id)),
            hand_in: again,
            all: all_handed(&others),
            unfiled: false,
        };
        let left_out = self.left_out(&snap, &item.id, &wait.to)?;
        let mut next = match own_entry(&w.cells, &wait.to).filter(|_| again) {
            Some(_) if left_out => self.next_of(&snap, &item, &w, &wait.to, way)?,
            Some(c) => Next::at(c, None),
            None if again => self.next_of(&snap, &item, &w, HAND_IN, way)?,
            None => self.next_of(&snap, &item, &w, &from, way)?,
        };
        if again && left_out {
            next.over.push(wait.to.clone());
        }
        let (book, _) = self.book_of(&item.id)?;
        if self.db.tester_room(&item.id, &book, &next.key)? != Room::Free {
            return Ok(false);
        }
        let worker = self.db.cell_worker_to(&item.id, &book, &next.key)?;
        let tester = worker.filter(|w| w.works == Works::Tester);
        let tester = tester.and_then(|w| w.seat);
        if tester.is_some_and(|s| self.call.gone(&s)) {
            return Ok(false);
        }
        let now = crate::sessions::now_rfc3339();
        let gate = match &done {
            Some(d) => read_or_said(self.gate_of(&item, &now, &others, &next, d), &item.id),
            None => None,
        };
        if gate.is_none() && done.is_some() {
            return Ok(false);
        }
        let who = self.db.writer(&item.id)?;
        let step = Step {
            item: item.id.clone(),
            who: who.map(|w| who_of(&w)).unwrap_or_default(),
            from,
            to: next.key,
        };
        let ready = self.ready_way(&step, next.backfill.as_deref(), again, next.over);
        let Some(mut ready) = read_or_said(ready, &item.id).flatten() else {
            return Ok(false);
        };
        let id = ready.write.step.id.clone();
        ready.write.gate = gate.map(|mut g| {
            if let Some(c) = &mut g.call {
                c.step.clone_from(&id);
            }
            g
        });
        if !self.db.move_step(ready.write)? {
            return Ok(false);
        }
        self.written(ready.after, true);
        Ok(self.db.step(&id)?.is_some())
    }

    /// A 補審 walked now (2.2 §2): every task of the small item handed in and waiting in
    /// `lookback`, the first of them the 補審 is for goes to the cell of its kind, the step
    /// naming the 補審 (`backfill_steps`, 18992 L2), and that cell's calls are made. Otherwise
    /// nothing (`false`): a task still to hand in walks it by its own next step.
    pub fn walk_backfill(
        &self,
        snap: &Snapshot,
        minor: &str,
        backfill: &str,
    ) -> aib_store::Result<bool> {
        let Some(b) = snap.backfills.iter().find(|b| b.id == backfill) else {
            return Ok(false);
        };
        let mut first = None;
        for t in unit_in(snap, minor) {
            let w = where_in(&self.db, snap, &t)?;
            if w.kind.as_deref() != Some(LOOKBACK) || to_be_tested(&self.db, snap, &t)? {
                return Ok(false);
            }
            let mine = b.unit == minor || b.unit == t;
            let to = w.cells.iter().find(|c| c.kind == b.cell);
            if let (true, true, Some(to)) = (first.is_none(), mine, to) {
                first = Some((t, w.key.clone().unwrap_or_default(), to.key.clone()));
            }
        }
        let Some((item, from, to)) = first else {
            return Ok(false);
        };
        let who = self.db.writer(&item)?;
        let who = who.map(|w| who_of(&w)).unwrap_or_default();
        let step = Step {
            item,
            who,
            from,
            to,
        };
        self.move_now(&step, true, Some(backfill))
    }

    /// `step` written now, with its spans, while the task's last step still put it in
    /// `step.from` (a claim's: no step yet); `calls` as [`Steps::written`] says.
    fn move_now(
        &self,
        step: &Step,
        calls: bool,
        backfill: Option<&str>,
    ) -> aib_store::Result<bool> {
        // read once more when not written: the person's own cell changed after its words were read
        // (nobody asks for this step again); a task that moved is `None` there
        for _ in 0..2 {
            let ready = match self.ready_move(step, backfill) {
                Ok(Some(r)) => r,
                Ok(None) => return Ok(false),
                Err(Stop::Failed(r)) => {
                    tracing::warn!(item = %step.item, code = r.code, "dev-flow: a step not made");
                    return Ok(false);
                }
                Err(Stop::Flow(_) | Stop::Answer(..)) => return Ok(false),
            };
            if self.db.move_step(ready.write)? {
                self.written(ready.after, calls);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The step a wait of 等你 held, for the answer's own transaction (aeb5c 6.2 M3: an answer
    /// written without its step left the task there for good); none: the task had moved.
    pub(crate) fn ready_held(&self, step: &Step) -> Result<Option<Ready>, Stop> {
        self.ready_move(step, None)
    }

    /// [`Steps::ready_held`] once the task follows another rulebook (轉一般流程, aeb5c 6.2 L4): a
    /// claim held by the fast lane goes to the next cell of the rulebook it follows now (its 審做法
    /// when that has one due), not to the one the fast lane named; a hand-in's step as it was.
    pub(crate) fn ready_held_anew(&self, step: &Step) -> Result<Option<Ready>, Stop> {
        let snap = rd(self.db.snapshot())?;
        let Some(item) = rd(self.db.item(&step.item))? else {
            return Ok(None);
        };
        let w = rd(where_in(&self.db, &snap, &item.id))?;
        let planned = w.key.is_none() || w.kind.as_deref() == Some(PLAN);
        if !planned {
            return self.ready_move(step, None);
        }
        let next = rd(self.next_of(&snap, &item, &w, &step.from, Way::default()))?;
        let step = Step {
            to: next.key,
            ..step.clone()
        };
        self.ready_move(&step, next.backfill.as_deref())
    }

    /// The held step is written with its answer ([`Steps::ready_held`]): its event, its spans'
    /// marks and its calls.
    pub(crate) fn held_written(&self, after: After) {
        self.written(after, true);
    }

    /// `step` with its spans, not written: none when the task's last step no longer puts it in
    /// `step.from`.
    fn ready_move(&self, step: &Step, backfill: Option<&str>) -> Result<Option<Ready>, Stop> {
        self.ready_way(step, backfill, false, Vec::new())
    }

    /// Where a step kept out of the own cell or the 自查 `from` goes now: to `kept`, unless an own
    /// cell before it is due: one the person left out when the step was kept, and has run after
    /// all. No own cell is after a review of the small item ([`rb::joined`]), so no step kept out
    /// of one of those can go past any.
    fn kept_next(
        &self,
        snap: &Snapshot,
        item: &ItemRow,
        w: &Where,
        from: &str,
        kept: Next,
    ) -> aib_store::Result<Next> {
        let here = entered(&w.cells, from);
        if entered(&w.cells, &kept.key) == here {
            return Ok(kept);
        }
        let way = Way {
            past_code: true,
            hand_in: false,
            all: all_handed(&self.others_of(snap, item)?),
            unfiled: false,
        };
        let now = self.next_of(snap, item, w, here, way)?;
        let place = |key: &str| w.cells.iter().position(|c| c.key == key);
        let before = place(&now.key) < place(&kept.key);
        Ok(if before && rb::is_own(&now.kind) {
            now
        } else {
            Next {
                over: now.over,
                ..kept
            }
        })
    }

    /// [`Steps::ready_move`]; `again`: the task waited to be tested from a cell on
    /// ([`WAIT_AGAIN`]), and goes there by its latest done, whatever was said where it stands. So
    /// does one handed in again whose own step was held until now: from the cell a done goes to,
    /// not to where the kept step says nor past it (18992 on 5b0e160f4 M1). `over`: the cells the
    /// step goes past by the person's word, where that is known ([`StepWrite::over`]).
    fn ready_way(
        &self,
        step: &Step,
        backfill: Option<&str>,
        again: bool,
        over: Vec<String>,
    ) -> Result<Option<Ready>, Stop> {
        let Some(item) = rd(self.db.item(&step.item))? else {
            return Ok(None);
        };
        let snap = rd(self.db.snapshot())?;
        let w = rd(where_in(&self.db, &snap, &item.id))?;
        let still = if step.from == CLAIM {
            w.key.is_none()
        } else {
            w.key.as_deref() == Some(step.from.as_str())
        };
        if !still {
            return Ok(None);
        }
        // 18992 on c8462063d: the person said 不對 while the hand-in waited (for space, say): it is
        // not sent to the reviewers any more, its writer hands it in again
        let held_done = w.kind.as_deref() == Some(CODE);
        if held_done && rd(self.db.sent_back_now(&item.id))? {
            return Ok(None);
        }
        let seat = step.who.strip_prefix("seat:").unwrap_or(&step.who);
        let next = Next {
            key: step.to.clone(),
            kind: rb::kind_in(&step.to, &[w.cells.as_slice(), w.old.as_slice()]),
            backfill: backfill.map(str::to_owned),
            over,
        };
        let from_kind = w.kind.clone().unwrap_or_else(|| step.from.clone());
        let back = matches!(next.kind.as_str(), CODE | PLAN);
        // out of 寫程式 a step not back is its done's own, held since it was filed: handed in for the
        // first time it is tested the same (aeb5c on 132745838 M2)
        let handed = from_kind == CODE
            || rb::HANDED_KINDS.contains(&from_kind.as_str())
            || (rb::is_own(&from_kind) && rb::handed(&w.mine(&snap, &item.id)));
        let held = !again && !back && handed && rd(self.done_to_walk(&snap, &item.id))?;
        let target = entered(&w.cells, &next.key).to_owned();
        let left_out = !back && handed && rd(self.left_out(&snap, &item.id, &target))?;
        // what is left of a round: out of an own cell or a 自查, on from it
        let on = !again && (rb::is_own(&from_kind) || from_kind == REVIEW_SELF);
        let next = if held {
            let way = Way {
                past_code: true,
                hand_in: true,
                all: all_handed(&rd(self.others_of(&snap, &item))?),
                unfiled: false,
            };
            rd(self.next_of(&snap, &item, &w, HAND_IN, way))?
        } else if left_out {
            // kept for room on the disk, say, and the cell it goes to left out meanwhile
            let way = Way {
                past_code: true,
                hand_in: again,
                all: all_handed(&rd(self.others_of(&snap, &item))?),
                unfiled: false,
            };
            let after = if on {
                entered(&w.cells, &step.from)
            } else {
                target.as_str()
            };
            let mut further = rd(self.next_of(&snap, &item, &w, after, way))?;
            further.over.extend(next.over);
            further.over.push(target);
            further
        } else if !back && handed && on {
            // kept since the report or the 自查: a cell it was to go past may be run after all by now
            rd(self.kept_next(&snap, &item, &w, &step.from, next))?
        } else {
            next
        };
        let again = again || held;
        let mut m = Move::to_next(&step.from, &from_kind, next, seat);
        let mut tested = None;
        let tickets = rd(self.db.tickets_of(&item.id))?;
        let mut ticket = tickets.last().map(|t| t.id.clone());
        // 2.4.4: out of the person's own cell or its 問你 a task goes back (不對), to that cell's
        // own 問你 (a done filed again), or on, and on only by the writer's last word `ok` (R25:
        // a move held before the report was kept is none). No ticket made that last one: the
        // task's last ticket, often a done, would read as a hand-in
        if again {
            ticket = rd(self.db.latest_done(&item.id))?.map(|d| d.id);
            tested.clone_from(&ticket);
        } else if rb::is_own(&from_kind) {
            let to_code = matches!(m.to_kind.as_str(), CODE | PLAN);
            m.back = to_code && rb::handed(&w.mine(&snap, &item.id));
            // 2.4.6 §5: left by the person's word, with no yes and no `ok` of it asked for
            let here = entered(&w.cells, &step.from);
            let left = !m.back && rd(self.left_out(&snap, &item.id, here))?;
            if left {
                m.over.push(here.to_owned());
            }
            let asked = m.back || left;
            if let (false, Some(guard)) = (asked, rd(self.ask_first(&item.id, &w))?) {
                // whatever step was kept: the new work is asked about first
                m = Move::to_next(&step.from, &from_kind, guard, seat);
                ticket = rd(self.db.latest_done(&item.id))?.map(|d| d.id);
                tested.clone_from(&ticket);
            }
            let to_guard = own_guard(&w).is_some_and(|g| g.key == m.to);
            if !m.back && !to_guard {
                let stands = match &w.last {
                    _ if left => true,
                    Some(id) if from_kind == KIND_CUSTOM => rd(self.ok_stands(&item.id, id))?,
                    _ => false,
                };
                if !stands {
                    return Ok(None);
                }
                ticket = None;
            }
        }
        // 18992 on fccdd8197 L1: a kept step names who works the next cell, not who moved it
        let by = match ticket {
            None if from_kind == KIND_CUSTOM => MovedBy::Report,
            _ => MovedBy::HandIn,
        };
        let m = rd(self.worked_by(&item.id, m, by))?;
        let now = crate::sessions::now_rfc3339();
        let (row, lang, own) = self.step_row(&item, &m, ticket.as_deref(), &now)?;
        // no seat to work it (a 不對 with no writer named): the move, and no span begins
        let planned = self.plan(&item.id, &m);
        let (close, open) = match &planned {
            Some(p) => (p.close.clone(), p.open.clone()),
            None => (Vec::new(), Vec::new()),
        };
        let write = StepWrite {
            after: w.last,
            step: row.clone(),
            close,
            open,
            lang: Some(lang),
            own,
            backfill: m.backfill.clone(),
            gate: None,
            tested,
            over: m.over.clone(),
        };
        let after = After {
            step: Some(row),
            planned,
            from_kind: m.from_kind,
            to_kind: m.to_kind,
            wait: None,
            held: None,
            late: None,
        };
        Ok(Some(Ready { write, after }))
    }
}

/// A step ready to be written, and what is said once it is.
pub(crate) struct Ready {
    pub(crate) write: StepWrite,
    pub(crate) after: After,
}

impl Mover for Steps {
    fn move_on(&self, step: &Step) {
        match self.move_held(step) {
            // no act made this move: the seats are told from here
            Ok(true) => {
                self.let_in();
                let all = &self.desk;
                all.everyone();
            }
            // not held any more, whoever is to work on it is called
            Ok(false) => {
                tracing::info!(item = %step.item, "dev-flow: the held step is not made");
                let desk = &self.desk;
                desk.everyone();
            }
            Err(e) => tracing::warn!(error = %e, "dev-flow: the held step not written"),
        }
    }
}

/// The step `m` is, as the wait for space keeps it.
fn step_held(item: &str, m: &Move) -> Step {
    Step {
        item: item.to_owned(),
        who: who_of(&m.seat),
        from: m.from.clone(),
        to: m.to.clone(),
    }
}

/// The rulebook a task follows in `snap` (一般開發 when the task is not there) and its own rules.
pub(crate) fn book_in(snap: &Snapshot, item: &str) -> (String, Vec<String>) {
    let book = rb::rulebook_of_item(snap, item);
    let book = book.map_or_else(|| RULEBOOK_GENERAL.to_owned(), |b| b.0);
    (book, crate::dev_flow_api::task_rules_of(snap, item))
}

/// The latest cells of the rulebook the task follows in `snap`.
pub(crate) fn cells_in(snap: &Snapshot, item: &str) -> Vec<Cell> {
    let (book, _) = book_in(snap, item);
    let of = rb::latest_cells(snap, &book).map(|(_, cells)| cells);
    of.unwrap_or_else(|| builtin_cells(BUILTIN_GENERAL))
}

/// Where a task is ([`Where`]): the rulebook it follows in `snap` and that rulebook's latest
/// cells, the cells of the version its last step was taken under, its cell's key and kind.
fn where_in(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<Where> {
    let (book, _) = book_in(snap, item);
    let cells = match rb::latest_cells(snap, &book) {
        Some((_, cells)) => cells,
        None => builtin_cells(BUILTIN_GENERAL),
    };
    let last = db.last_step(item)?;
    let old = match &last {
        Some(s) => db
            .rulebook_version(&s.ruleset, Some(s.ruleset_version))?
            .and_then(|v| aib_store::flow::cells_of_json(&v.cells_json)),
        None => None,
    };
    let old = old.unwrap_or_else(|| cells.clone());
    let key = last.as_ref().map(|s| s.to_cell.clone());
    let kind = key
        .as_deref()
        .map(|k| rb::kind_in(k, &[old.as_slice(), cells.as_slice()]));
    Ok(Where {
        cells,
        old,
        key,
        kind,
        last: last.map(|s| s.id),
    })
}

/// Where a task stands, as 「誰該動就叫誰」 reads it (2.4.5 B): its cell's key and kind (none: not
/// claimed), the step that put it there and that step's place among all, whether that step sent
/// it back, and whether its work is handed in ([`rb::handed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Spot {
    pub key: Option<String>,
    pub kind: Option<String>,
    pub step: Option<String>,
    pub moved: usize,
    pub back: bool,
    pub handed: bool,
    /// The rulebook it follows now has a 審成果.
    pub reviewed: bool,
}

/// Whether the cell it is in is another's to work: a review, or the person's own.
pub(crate) fn waits_for_another(s: &Spot) -> bool {
    s.kind.as_deref().is_some_and(|k| WAIT_KINDS.contains(&k))
}

/// [`Spot`] of `item`.
pub(crate) fn spot_of(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<Spot> {
    let w = where_in(db, snap, item)?;
    let mine = w.mine(snap, item);
    let moved = snap.moves.iter().rposition(|m| m.item == item);
    Ok(Spot {
        back: mine.last().is_some_and(|m| m.back),
        handed: rb::handed(&mine),
        moved: moved.map_or(0, |i| i + 1),
        reviewed: w.cells.iter().any(|c| c.kind == REVIEW),
        key: w.key,
        kind: w.kind,
        step: w.last,
    })
}

/// 2.4.5 §2b: the ticket a review names is the latest one, `now` (asked again in the write's own
/// transaction).
fn named_latest(f: &Filing<'_>, now: &str) -> Result<(), Stop> {
    match f.about {
        Some(a) if a != now => Err(Stop::Flow(FlowRefused::TicketChanged(now.to_owned()))),
        _ => Ok(()),
    }
}

/// The key and kind of the cell a task is in now (none: not claimed yet), as the step machine
/// reads them (18992 L3: what `dev_flow_accept`'s `cell` is checked against), and the step
/// that put it there.
pub fn cell_now(
    db: &FlowDb,
    snap: &Snapshot,
    item: &str,
) -> aib_store::Result<Option<(String, String, String)>> {
    let w = where_in(db, snap, item)?;
    Ok(match (w.key, w.kind, w.last) {
        (Some(key), Some(kind), Some(step)) => Some((key, kind, step)),
        _ => None,
    })
}

/// The 問你 right before the person's own cell the task is in, in the latest cells (18992 r4 N2):
/// none when it has none there, or the cell itself is gone.
fn own_guard(w: &Where) -> Option<&Cell> {
    let at = w
        .cells
        .iter()
        .position(|c| Some(&c.key) == w.key.as_ref())?;
    let before = at.checked_sub(1)?;
    guarded_at(&w.cells, before)?;
    w.cells.get(before)
}

/// The person's own cell `key` of `cells`, entered by the 問你 before it when it has one (or the
/// 問你 `key` itself); none: it is there no more.
pub(crate) fn own_entry<'a>(cells: &'a [Cell], key: &str) -> Option<&'a Cell> {
    let i = cells.iter().position(|c| c.key == key)?;
    if guarded_at(cells, i).is_some() {
        return cells.get(i);
    }
    let own = cells.get(i).filter(|c| c.kind == KIND_CUSTOM)?;
    let before = i.checked_sub(1).filter(|b| guarded_at(cells, *b).is_some());
    Some(before.and_then(|b| cells.get(b)).unwrap_or(own))
}

/// The person's own cell a step to `key` goes to: the one after the 問你 `key`, else `key`.
fn entered<'a>(cells: &'a [Cell], key: &'a str) -> &'a str {
    let i = cells.iter().position(|c| c.key == key);
    let to = i.and_then(|i| guarded_at(cells, i));
    to.map_or(key, |(to, _)| to)
}

/// Whether the rulebook `item` follows has a cell a tester works: a done filed again is then tested
/// from the first own cell after 交完成單 on (2.4.6 做法 r9 §4), whichever it stands in.
fn has_tested(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<bool> {
    let (book, _) = book_in(snap, item);
    Ok(!db.tested_cells(&book)?.is_empty())
}

/// Whether `item` is to have its latest done tested before anything else goes on (2.4.6), in
/// whatever cell it stands: it waits for its tester ([`WAIT_AGAIN`]), or the done's own step is
/// held for room on the disk or for the person. A review or a 補審 there would take it on past the
/// cells it is to be tested in. (A 你審 takes no done of a seat's: none waits there.)
pub(crate) fn to_be_tested(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<bool> {
    if db.tester_wait(item)?.is_some_and(|w| w.why == WAIT_AGAIN) {
        return Ok(true);
    }
    if !db.done_not_walked(item)? || !has_tested(db, snap, item)? {
        return Ok(false);
    }
    let w = where_in(db, snap, item)?;
    let waits = match db.item(item)? {
        Some(i) => db.waits_of(&i.project)?,
        None => Vec::new(),
    };
    let here = w.key.unwrap_or_default();
    Ok(crate::dev_flow_now::held_in(db, &waits, item, &here)?.is_some())
}

/// Whether the task is in the person's own cell or its 問你 with its work handed in (2.4.4 r2 L1:
/// the small item's 驗收 waits for it), or waits to go in to be tested (2.4.6).
pub fn in_own_handed(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<bool> {
    if db.tester_wait(item)?.is_some() {
        return Ok(true);
    }
    let w = where_in(db, snap, item)?;
    let own = w.kind.as_deref().is_some_and(rb::is_own);
    Ok(own && rb::handed(&w.mine(snap, item)))
}

/// The tasks of the small item `minor` ([`rb::counted_tasks`]; a task with no small item above
/// it is its own, 2.2 r3 §2).
fn unit_in(snap: &Snapshot, minor: &str) -> Vec<String> {
    let all = rb::counted_tasks(snap).into_iter();
    all.filter(|(_, m)| m == minor).map(|(t, _)| t).collect()
}

/// Whether the small item of `item`, in a rulebook with no 審成果, is all in 回頭看: nobody is called
/// to review it and 合回 is never lit, so its 驗收 does not wait for that (aeb5c on b21db0038 M1).
pub(crate) fn walked_unreviewed(
    db: &FlowDb,
    snap: &Snapshot,
    item: &str,
) -> aib_store::Result<bool> {
    if spot_of(db, snap, item)?.reviewed {
        return Ok(false);
    }
    let tasks = rb::counted_tasks(snap);
    let Some((_, minor)) = tasks.iter().find(|(t, _)| t == item) else {
        return Ok(false);
    };
    for t in unit_in(snap, minor) {
        if spot_of(db, snap, &t)?.kind.as_deref() != Some(LOOKBACK) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Every other task of the small item is past its own part ([`UNIT_HANDED`]).
fn all_handed(others: &[Other]) -> bool {
    others
        .iter()
        .all(|o| o.kind.as_deref().is_some_and(|k| UNIT_HANDED.contains(&k)))
}

/// The fixed cell of `kind` in the task's latest cells (its key; a built-in cell's is its kind).
fn fixed_next(w: &Where, kind: &str) -> Next {
    let key = w.cells.iter().find(|c| c.kind == kind);
    Next {
        key: key.map_or_else(|| kind.to_owned(), |c| c.key.clone()),
        kind: kind.to_owned(),
        backfill: None,
        over: Vec::new(),
    }
}

/// Where a task sent back from the cell it is in goes (2.3.5): what that cell's failure says in
/// the latest version, 寫做法 or 寫程式 (審做法: 寫做法 only). The default otherwise (審做法 to
/// 寫做法, any other to 寫程式): nothing written, the cell gone from that version, or 回頭看,
/// which is no review. What does not read as one of those is the default too, and is logged
/// (R25; an edit refuses it first, [`rb::joined`]).
fn back_next(w: &Where) -> Next {
    let kind = w.kind.as_deref().unwrap_or_default();
    let usual = if kind == REVIEW_PLAN { PLAN } else { CODE };
    let here = w.cells.iter().find(|c| Some(&c.key) == w.key.as_ref());
    let Some(fail) = here
        .filter(|_| rb::exit_joined(kind))
        .and_then(|c| c.exits.fail.as_ref())
    else {
        return fixed_next(w, usual);
    };
    let to = match fail {
        Fail::Goto(to) => w.cells.iter().find(|c| c.key == *to),
        _ => None,
    };
    match to {
        Some(c) if c.kind == usual || c.kind == PLAN => Next {
            key: c.key.clone(),
            kind: c.kind.clone(),
            backfill: None,
            over: Vec::new(),
        },
        _ => {
            tracing::warn!(cell = %kind, "dev-flow: a review's failure not followed; the default");
            fixed_next(w, usual)
        }
    }
}

/// Whether a step from a `from` cell to a `to` cell (kinds) sends work already handed in back.
fn is_back(from: &str, to: &str) -> bool {
    matches!(to, CODE | PLAN) && BACK_FROM.contains(&from)
}

/// `1、3` (numbers only).
fn lines_text(lines: &[i64]) -> String {
    lines
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join("、")
}

/// The ask of a line sent back [`SENT_BACK_ASK`] times, on the project's aggregate; ids and
/// numbers only (R32).
pub fn ask_event(project: &str, item: &str, review: &str, line: i64, times: usize) -> NewEvent {
    let at = crate::sessions::now_rfc3339();
    NewEvent {
        event_id: format!("{ASK_EVENT_PREFIX}{review}"),
        aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
        aggregate_id: crate::dev_flow::aggregate_of(project),
        sequence: 1,
        event_type: ASK.into(),
        correlation_id: None,
        occurred_at: at.clone(),
        payload: json!({
            "project_id": project,
            "item_id": item,
            "ticket_id": review,
            "line": line,
            "times": times,
            "why": ASK_SENT_BACK,
            "at": at,
        }),
    }
}

/// Stand-ins (R27): a seat's repository as values, and the flow's voice as a list.
#[cfg(test)]
pub(crate) mod stand {
    use super::*;
    use crate::seat_worktree::CannotCheck;
    use std::sync::Mutex;

    /// The head every seat's copy has unless a test sets another (40 hex).
    pub(crate) const HEAD_1: &str = "1111111111111111111111111111111111111111";
    pub(crate) const HEAD_2: &str = "2222222222222222222222222222222222222222";

    /// A seat's repository: its head (kept under a ticket's ref and read now), the files the
    /// work brings, the commands heard, the Rust files with `mod tests`.
    pub(crate) struct Repo {
        pub(crate) head: Mutex<String>,
        /// The head read now, when the copy moved after its last kept head.
        pub(crate) now: Mutex<Option<String>>,
        pub(crate) files: Mutex<Vec<String>>,
        pub(crate) runs: Mutex<Vec<tk::Ran>>,
        /// The commands cannot be read.
        pub(crate) runs_unread: Mutex<bool>,
        /// Whose commands were asked for, from when to when.
        pub(crate) runs_of: Mutex<Vec<(String, String, String)>>,
        pub(crate) mod_tests: Mutex<Vec<String>>,
        /// The copy's head cannot be read (沒辦法核).
        pub(crate) unreadable: Mutex<bool>,
        /// What was committed before a claim (7.1.2 6.1).
        pub(crate) before: Mutex<Vec<String>>,
        /// What a done lists as there before its claim and of no task (r10a).
        pub(crate) early: Mutex<Vec<crate::dev_flow_brings::Early>>,
        /// What 合回 would bring; none: not read.
        pub(crate) brings: Mutex<Option<crate::dev_flow_brings::Brings>>,
        /// The claim heads the count was asked from: `("files", claim)`, `("before", claim)`.
        pub(crate) asked: Mutex<Vec<(&'static str, String)>>,
        /// The head of a seat's own copy, where seats have one each (2.4.5 B).
        pub(crate) own: Mutex<HashMap<String, String>>,
        /// The base holds every seat's work.
        pub(crate) merged: Mutex<bool>,
        /// The author's folder and the hooks folder, where a test has real ones.
        pub(crate) folder: Mutex<Option<(PathBuf, PathBuf)>>,
        /// The files R1 refuses of what the copy brings; none: not read.
        pub(crate) python: Mutex<Option<Vec<PythonFile>>>,
        /// Why a seat's copy is not of the project's folder (none here: it is).
        pub(crate) off: Mutex<Option<(String, Not)>>,
    }

    impl Repo {
        pub(crate) fn new() -> Repo {
            Repo {
                head: Mutex::new(HEAD_1.to_owned()),
                now: Mutex::new(None),
                files: Mutex::new(vec!["crates/basket/src/lib.rs".to_owned()]),
                runs: Mutex::new(vec![tk::Ran::new("cargo test -p basket", false)]),
                runs_unread: Mutex::new(false),
                runs_of: Mutex::new(Vec::new()),
                mod_tests: Mutex::new(vec!["crates/basket/src/lib.rs".to_owned()]),
                unreadable: Mutex::new(false),
                before: Mutex::new(Vec::new()),
                early: Mutex::new(Vec::new()),
                brings: Mutex::new(None),
                asked: Mutex::new(Vec::new()),
                own: Mutex::new(HashMap::new()),
                merged: Mutex::new(false),
                folder: Mutex::new(None),
                python: Mutex::new(Some(Vec::new())),
                off: Mutex::new(None),
            }
        }

        /// `seat`'s own copy is at `head` now.
        pub(crate) fn own_at(&self, seat: &str, head: &str) {
            let mut own = self.own.lock().expect("own");
            own.insert(seat.to_owned(), head.to_owned());
        }

        fn own_of(&self, seat: &str) -> Option<String> {
            self.own.lock().expect("own").get(seat).cloned()
        }

        /// The copy committed again: the next kept head and the head now are `head`.
        pub(crate) fn commit(&self, head: &str) {
            *self.head.lock().expect("head") = head.to_owned();
            *self.now.lock().expect("now") = None;
        }

        /// The seat ran `cmd`, its exit code not 0 when `failed` (as work_audit heard it).
        pub(crate) fn ran(&self, cmd: &str, failed: bool) {
            self.runs
                .lock()
                .expect("runs")
                .push(tk::Ran::new(cmd, failed));
        }

        /// The copy moved after it was kept, nothing handed in yet.
        pub(crate) fn moved(&self, head: &str) {
            *self.now.lock().expect("now") = Some(head.to_owned());
        }

        fn read(&self) -> Result<String, CannotCheck> {
            if *self.unreadable.lock().expect("unreadable") {
                return Err(CannotCheck::HeadUnreadable);
            }
            Ok(self.head.lock().expect("head").clone())
        }
    }

    impl Inspect for Repo {
        fn keep_head(&self, seat: &str, _: &str, _: FlowHead) -> Result<String, CannotCheck> {
            let head = self.read()?;
            Ok(self.own_of(seat).unwrap_or(head))
        }

        fn base_holds(&self, _: &str, head: &str) -> Result<Option<String>, CannotCheck> {
            let merged = *self.merged.lock().expect("merged");
            merged
                .then(|| Some(head.to_owned()))
                .ok_or(CannotCheck::NoBase)
        }

        fn names_between(&self, _: &str, claim: &str, _: &str) -> Result<Vec<String>, CannotCheck> {
            self.read()?;
            self.asked
                .lock()
                .expect("asked")
                .push(("files", claim.to_owned()));
            Ok(self.files.lock().expect("files").clone())
        }

        fn before_claim(&self, _: &str, claim: &str) -> Result<Vec<String>, CannotCheck> {
            self.read()?;
            self.asked
                .lock()
                .expect("asked")
                .push(("before", claim.to_owned()));
            Ok(self.before.lock().expect("before").clone())
        }

        fn early(
            &self,
            _: &FlowDb,
            _: (&str, &str),
            _: &str,
            _: &str,
        ) -> Result<Vec<crate::dev_flow_brings::Early>, CannotCheck> {
            self.read()?;
            Ok(self.early.lock().expect("early").clone())
        }

        fn brings(
            &self,
            _: &FlowDb,
            _: &Reviewed,
        ) -> Result<crate::dev_flow_brings::Brings, CannotCheck> {
            let of = self.brings.lock().expect("brings").clone();
            of.ok_or(CannotCheck::NoBase)
        }

        fn new_python(&self, _: &str, done: &str) -> Result<Vec<PythonFile>, CannotCheck> {
            let mut asked = self.asked.lock().expect("asked");
            asked.push(("python", done.to_owned()));
            let python = self.python.lock().expect("python").clone();
            python.ok_or(CannotCheck::TooBig)
        }

        fn head_now(&self, seat: &str) -> Result<String, CannotCheck> {
            let head = self.read()?;
            if let Some(own) = self.own_of(seat) {
                return Ok(own);
            }
            Ok(self.now.lock().expect("now").clone().unwrap_or(head))
        }

        fn off_kept(&self, _: &FlowDb, _: &str, seat: &str) -> Result<(), Not> {
            let off = self.off.lock().expect("off").clone();
            let not = off.filter(|(s, _)| s == seat).map(|(_, not)| not);
            not.map_or(Ok(()), Err)
        }

        fn author_folder(
            &self,
            _: &str,
            kept: Option<PathBuf>,
        ) -> Result<(PathBuf, PathBuf), CannotCheck> {
            let folder = self.folder.lock().expect("folder").clone();
            let (dir, hooks) = folder.ok_or(CannotCheck::NoBase)?;
            Ok((kept.unwrap_or(dir), hooks))
        }

        fn has_mod_tests(&self, _: &str, _: &str, path: &str) -> Result<bool, CannotCheck> {
            Ok(self
                .mod_tests
                .lock()
                .expect("mod")
                .iter()
                .any(|p| p == path))
        }

        fn commands(&self, seat: &str, from: &str, to: &str) -> Result<Vec<tk::Ran>, CannotCheck> {
            let of = (seat.to_owned(), from.to_owned(), to.to_owned());
            self.runs_of.lock().expect("runs of").push(of);
            if *self.runs_unread.lock().expect("unread") {
                return Err(CannotCheck::RunsKey);
            }
            // a run whose name says when it began (`<time>/<command>`) is heard from then on only
            let before = |r: &tk::Ran| {
                let at = r.run.as_deref().and_then(|n| n.split_once('/'));
                at.is_some_and(|(at, _)| at < from)
            };
            let mut runs = self.runs.lock().expect("runs").clone();
            runs.retain(|r| !before(r));
            Ok(runs)
        }
    }

    /// The flow's notes as sent: (seat, text, key). A key already sent is not sent again, as
    /// `seat_send::flow_send` answers it again and writes nothing (R11).
    #[derive(Default)]
    pub(crate) struct Notes {
        pub(crate) sent: Mutex<Vec<(String, String, String)>>,
        /// aibd killed before its calls (7.1.2 6.6): nothing is sent while this is set.
        pub(crate) mute: Mutex<bool>,
        /// The seats put away: told nothing (2.4.5 B).
        pub(crate) gone: Mutex<Vec<String>>,
        /// The seats in a turn (3.3.3).
        pub(crate) busy: Mutex<Vec<String>>,
        /// Whether a seat may be told cannot be read.
        pub(crate) unread: Mutex<bool>,
        /// What is said of a seat's work being mergeable (none here: it is).
        pub(crate) merges: Mutex<Vec<(String, Option<bool>)>>,
        /// What is said of where a seat's copy comes from (none here: not read).
        pub(crate) copies: Mutex<Vec<(String, SeatCopy)>>,
        /// The seats whose copy came off another folder than the one kept for their project.
        pub(crate) off: Mutex<Vec<String>>,
        /// A letter is written and cannot be given to its seat, for this: it stays, failed.
        pub(crate) refuse: Mutex<Option<&'static str>>,
        /// The letters that stayed failed: (seat, key, why).
        pub(crate) failed: Mutex<Vec<(String, String, String)>>,
        /// The seats whose letters wait for their start.
        pub(crate) queues: Mutex<Vec<String>>,
        /// The session each seat runs in, and got its letters in since.
        pub(crate) live: Mutex<HashMap<String, String>>,
        /// The time (none: the tests' own day).
        pub(crate) clock: Mutex<Option<String>>,
        /// Run once, when the next letter has gone and the one after it has not.
        pub(crate) after_one: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl Notes {
        /// The seats sent a note whose key starts with `prefix`.
        pub(crate) fn to(&self, prefix: &str) -> Vec<String> {
            let sent = self.sent.lock().expect("sent");
            sent.iter()
                .filter(|(_, _, k)| k.starts_with(prefix))
                .map(|(s, _, _)| s.clone())
                .collect()
        }

        pub(crate) fn texts(&self) -> Vec<String> {
            let sent = self.sent.lock().expect("sent");
            sent.iter().map(|(_, t, _)| t.clone()).collect()
        }
    }

    impl Call for Notes {
        fn note(&self, seat: &str, text: &str, key: &str) {
            if *self.mute.lock().expect("mute") {
                return;
            }
            let mut sent = self.sent.lock().expect("sent");
            if sent.iter().any(|(_, _, k)| k == key) {
                return;
            }
            sent.push((seat.to_owned(), text.to_owned(), key.to_owned()));
        }

        /// Muted: it did not go, as a call a stop lost.
        fn send_now(&self, seat: &str, text: &str, key: &str) -> Result<(), &'static str> {
            if let Some(why) = *self.refuse.lock().expect("refuse") {
                let mut failed = self.failed.lock().expect("failed");
                let taken = failed.iter().any(|(_, k, _)| k == key);
                assert!(!taken, "reason: a_failed_letters_key_sent_again");
                failed.push((seat.to_owned(), key.to_owned(), why.to_owned()));
                return Err("not_written");
            }
            self.note(seat, text, key);
            let muted = *self.mute.lock().expect("mute");
            let then = self.after_one.lock().expect("after").take();
            if let Some(then) = then {
                then();
            }
            (!muted).then_some(()).ok_or("muted")
        }

        fn may(&self, seat: &str) -> Option<bool> {
            let gone = self.gone.lock().expect("gone").iter().any(|s| s == seat);
            (!*self.unread.lock().expect("unread")).then_some(!gone)
        }

        fn letter(&self, key: &str) -> Letter {
            let failed = self.failed.lock().expect("failed");
            if let Some((_, _, why)) = failed.iter().find(|(_, k, _)| k == key) {
                return Letter::Failed(why.clone());
            }
            let sent = self.sent.lock().expect("sent");
            let Some((seat, _, _)) = sent.iter().find(|(_, _, k)| k == key) else {
                return Letter::None;
            };
            let queues = self.queues.lock().expect("queues");
            if queues.iter().any(|s| s == seat) {
                return Letter::Waits;
            }
            let live = self.live.lock().expect("live");
            let session = live.get(key).cloned();
            Letter::There { session }
        }

        fn session(&self, seat: &str) -> Option<String> {
            self.live.lock().expect("live").get(seat).cloned()
        }

        fn now(&self) -> String {
            let at = self.clock.lock().expect("clock").clone();
            at.unwrap_or_else(|| "2026-12-11T10:00:00.000Z".to_owned())
        }

        fn idle(&self, seat: &str) -> bool {
            !self.busy.lock().expect("busy").iter().any(|s| s == seat)
        }

        fn mergeable(&self, seat: &str) -> Option<bool> {
            let of = self.merges.lock().expect("merges");
            let said = of.iter().find(|(s, _)| s == seat);
            said.map_or(Some(true), |(_, m)| *m)
        }

        fn gone(&self, seat: &str) -> bool {
            self.gone.lock().expect("gone").iter().any(|s| s == seat)
        }

        fn copy_of(&self, seat: &str) -> SeatCopy {
            let of = self.copies.lock().expect("copies");
            let said = of.iter().find(|(s, _)| s == seat);
            said.map_or(SeatCopy::Unread, |(_, c)| c.clone())
        }

        fn off_another(&self, seat: &str, _: &FolderRow) -> bool {
            self.off.lock().expect("off").iter().any(|s| s == seat)
        }

        fn sent_to(&self, key: &str) -> Option<String> {
            let sent = self.sent.lock().expect("sent");
            sent.iter()
                .find(|(_, _, k)| k == key)
                .map(|(s, _, _)| s.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_core::graph::{Exits, Setting};

    fn cell(key: &str, kind: &str, asks: &[&str]) -> Cell {
        let words = asks.iter().map(|w| (*w).to_owned()).collect();
        Cell {
            key: key.to_owned(),
            kind: kind.to_owned(),
            todo: Vec::new(),
            rules: Vec::new(),
            settings: vec![(RULES_ALL.to_owned(), Setting::Words(words))],
            exits: Exits::default(),
        }
    }

    // DNW67 what the library's row says became of a letter, as `seat_send` settles it: one that
    // could not be written failed whatever its status, and is there again once it is let go
    #[test]
    fn what_became_of_a_letter_is_read_off_its_row() {
        use crate::seat_send::{settled_item, Settled};
        let new = json!({ "status": "queued", "sender_kind": "system" });
        let new = new.as_object().expect("item").clone();
        let as_of = |how: Settled<'_>| settled_item(new.clone(), &how, 1).expect("settled");
        let letter_of = |item: &serde_json::Map<String, Value>| {
            letter_of(&aib_store::MessageRow {
                message_id: "m1".into(),
                thread_id: String::new(),
                from_key: crate::seat_send::FLOW_FROM.into(),
                to_key: "seat:seat_a".into(),
                created: String::new(),
                created_unix: 0,
                updated: String::new(),
                rev: 1,
                item: item.clone(),
                body: None,
                body_sha256: String::new(),
                len: 0,
                idem_owner: None,
                idem_key: None,
                journaled: true,
            })
        };
        assert_eq!(letter_of(&new), Letter::Waits);
        let there = Letter::There {
            session: Some("s".into()),
        };
        assert_eq!(letter_of(&as_of(Settled::Delivered("s"))), there);
        // written late and not confirmed: nobody writes it again, so it does not wait
        assert_eq!(letter_of(&as_of(Settled::Pending("s"))), there);
        for code in ["seat_input_closed", "seat_takes_no_input", "internal"] {
            let row = as_of(Settled::Failed(code));
            let got = letter_of(&row);
            assert_eq!(
                got,
                Letter::Failed(code.into()),
                "reason: failed_taken_for_sent"
            );
        }
        let held = as_of(Settled::Failed("seat_swapping"));
        let free = crate::msg_release::released_item(&held, 2).expect("reason: not_let_go");
        assert_eq!(letter_of(&free), Letter::Waits);
    }

    // 2.1.5 (afb95 on 7742a6679 N3) two cells of a kind: the one the task is in says what it asks
    // for; in none of them (回頭看) every one does
    #[test]
    fn the_cell_the_task_is_in_says_what_it_asks_for() {
        let at = |key: &str| Where {
            cells: vec![
                cell("one", REVIEW, &[ALL_OF_CLAIM]),
                cell("two", REVIEW, &[ALL_OF_WEB]),
            ],
            old: Vec::new(),
            key: Some(key.to_owned()),
            kind: None,
            last: None,
        };
        let asks = |key: &str| -> Vec<String> {
            let w = at(key);
            w.words(REVIEW, RULES_ALL).map(str::to_owned).collect()
        };
        assert_eq!(asks("one"), [ALL_OF_CLAIM], "reason: the_others_too");
        assert_eq!(asks("two"), [ALL_OF_WEB], "reason: the_first_for_both");
        let both = [ALL_OF_CLAIM, ALL_OF_WEB];
        assert_eq!(asks(LOOKBACK), both, "reason: one_left_out");
    }

    // 2.1.5 (R25; afb95 on 7742a6679 L1) a claim or a done's record that does not read back is
    // 沒辦法核, not one that asks for nothing
    #[test]
    fn what_does_not_read_back_is_not_taken_as_asking_for_nothing() {
        for got in [
            read_back(RULES_ALL, tk::rules_of_claim("{").map(|_| ())),
            read_back(RULES_ALL, tk::touches_pages("{}").map(|_| ())),
        ] {
            match got {
                Err(Stop::Answer(StatusCode::CONFLICT, v)) => {
                    assert_eq!(v["code"], "cannot_check");
                    let why = json!({ "rules_all": "record_unreadable" });
                    assert_eq!(v["fields"], why, "reason: not_said_why");
                }
                _ => panic!("reason: not_read_passed"),
            }
        }
    }
}
