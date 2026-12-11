//! AI Dev Flow's API past its projects (FLOW 1.2 做法 r3; 18992 r1 / r2, aeb5c r1, afb95
//! security r1): an item with its tickets, step moves and time; the acts that add and change
//! items, file tickets, name who writes and who reviews an item, and the person's verdict.
//! `docs/api/dev-flow.md` is the contract: what it lists is only added to
//! (`tests::every_route_act_and_field_in_the_doc_exists`).
//!
//! **Who sends what** ([`who_may`], afb95 L1): a seat's token sends `dev_flow_ticket_file` and
//! nothing else of these, only on an item it is named on in `item_roles` (a claim or a done when
//! it writes, a review when it reviews); every other act is the built-in page's in this
//! pairing. A host or site seat's token is stopped before this by its own closed list
//! (`HOST_SEAT_ACTS`, `SITE_SEAT_ACTS`, with no `dev_flow_*`). The seat is the token's, never
//! the body's: a `seat_id` in the body is not read.
//!
//! **A review is not by its author** compares seat ids: a seat opened again, or another seat of
//! the same AI, has another id. This keeps our code and the flow from mistakes; it is no guard
//! against an AI (R24). A ticket the person files from the page has
//! [`aib_store::flow::PERSON`] as its author.
//!
//! **idem_key**: every act takes one, kept per caller (aeb5c L1). The same caller with the same
//! key and body gets the first answer again; another body is 409 `idem_conflict`. Kept: a write
//! done, and a refusal of the request itself ([`kept_under_key`]); never a refusal of the
//! moment, never an end of the owner's window ([`window_kept`], 18992 r2 L1).
//!
//! **The verdict 對** (`dev_flow_accept` with verdict `ok`, 做法 r3 §2A): the owner's OS window
//! only (owner_ok, [`OP_ACCEPT`], category ProjectRuling); no word of the request skips it. The
//! first send answers 202 with a ticket and is kept nowhere; the page waits for the
//! `owner.answer` event (no polling, L2) and sends the same body with `ticket` (the key's hash
//! leaves `ticket` out). What the window binds is aibd's own: `{item, verdict,
//! done_ticket_sha256}` of the item's latest done ticket, made again on the resend, so a done
//! ticket filed in between is `content_changed` and nothing changes (afb95 M1). The window shows
//! aibd's fixed words and the hash's first 8 characters before any name ([`accept_object`],
//! afb95 L2). No window on this machine (Linux, the switch off): 403 `owner_check_unavailable`
//! and nothing changes (R25). The verdict `not_ok` asks no window.
//!
//! **The tree by hand** (FLOW 甲段其餘 做法 r2 §A, 5.1.4; 18992 r1 核過): the page builds the
//! project's levels, moves an item (`dev_flow_item_move`, with the project's `tree_rev`; under
//! itself or anything under it is refused in the file's transaction), puts one aside
//! (`dev_flow_item_skip`: time and reason, the item stays) and keeps 怎麼試 a line a number
//! (`tests` of `dev_flow_item_edit`: a number stays with its line, one taken off stays empty;
//! 3.1 r2's 「同一行」 is this number). All page only. `GET /api/v1/dev-flow/projects/{id}/items`
//! reads the tree with its tree_rev. Answers carry codes and numbers only; the page has the
//! words (R22).
//!
//! **The team opened after 同意** (FLOW 甲段其餘 做法 r2 §D, 5.2.3; 18992 r1 核過 with N2): the
//! person presses 「同意,開始做」 on the page, which only queues; the page then opens each chosen
//! seat in turn through the one opener there is (`seat_open`, the checks of
//! `POST /api/v1/seats/open`; a dgrs seat asks the person's fingerprint, one window a seat, never
//! one for all), and names each seat that opened with `dev_flow_item_assign`. One not opened is
//! 沒開 on the page; the others still open and nothing is taken back. So `item_roles` is written
//! by the act the person starts from the page, `set_by` the person's page; aibd never names a
//! seat on its own, and a seat's token is 403 `page_only` here as on `seats/open` (guard). The
//! page's word that a seat opened is not taken (R25): a seat named to a role is one the main
//! database has and has not archived ([`seat_named_ok`]); taking one off needs no seat.
//!
//! **Waiting for space** (FLOW 甲段其餘 做法 r2 §C, 3.4.0 等資源): a claim may say how much disk
//! space its task needs (`need_gb`, kept with the claim); `dev_flow_item_recheck` is the
//! person's 「再看一次」 on a task held for it (page only); `progress` carries the wait
//! (`crate::dev_flow_resource`). A ticket a seat files on a held task looks at it again.
//!
//! **驗收、不對就退回** (FLOW 甲段其餘 做法 r2 §E, 6.1; 18992 r1 核過): the page shows a box a line
//! of 怎麼試 and 對 only once every box is ticked (the page's; aibd's 對 is the window above). 不對
//! is `dev_flow_accept` with verdict `not_ok`, page only like every verdict: it names at least one
//! line that failed (`lines`, numbers of lines in force) and what the person saw (`saw`), or it
//! is 400. The verdict and its `item_sendbacks` row are written in one transaction
//! ([`FlowDb::send_back`]); the event `dev_flow.item.sent_back` carries ids and line numbers only.
//! The task goes back to `code` (寫程式) from the review step it waits in (`review_other` or
//! `lookback`): the step machine writes that move ([`Steps::step_back`]; none running: only
//! logged), its words name the lines and the verdict, and the writer is the latest seat named to
//! write in `item_roles`. That seat open: it gets one
//! note in the flow's own voice (`system:flow`, [`crate::seat_send::flow_send`]) with the item,
//! the done ticket, the line numbers and the verdict's id, never the person's words (R32: they
//! stay in this file and the page). Not open (archived, gone) or none named: no note; the page
//! says 等 … 回來, and another writer is the person's own `dev_flow_item_assign`.
//!
//! **Tickets are forms, and steps move only on them** (FLOW 3.1 做法 r3; `crate::dev_flow_tickets`,
//! `crate::dev_flow_steps`): a claim, done or review is its form as JSON; AIB fills in what it
//! checks itself (heads, the files the work brings, 範圍外, test files, the test commands heard)
//! and decides every field's kind; a form not complete, or a field AIB could not check, is not
//! filed (R25). The ticket, those checks and the step it moves are one transaction. No step
//! machine running: 503, no ticket taken. `dev_flow_merge_back` is the person's 合回 of an item
//! whose reviews light it (§5): aibd gives the head, the page names only the item.
//!
//! **加一個任務,同意才排進去** (FLOW 3.3.5 做法 r3 §6; 18992 r1 M3): the page proposes a task
//! under a small item (`dev_flow_task_propose`, page only; a change of its words is a new rev).
//! The seat named to write that small item is asked for an estimate in the flow's own voice
//! (its id, rev and words: the person's words for the AI, as a step's 怎麼試 lines are) and
//! answers with `dev_flow_task_estimate` (that seat's token only; the page is 403 `seat_only`).
//! `dev_flow_task_accept` is the person's 同意 in the owner's window ([`OP_TASK_ACCEPT`], no
//! word of the request skips it, R24): only then is the task written to `items`, so nothing
//! claims it before. No estimate of the words it has now is 409 `not_estimated`, before any
//! window; a small item the person accepted already is 409 `item_done` (back to the discussion).

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, idem_ok, journal_new, name_ok, not_finished, opened, plugin_on, read_failed,
    Opened, Refused,
};
use crate::dev_flow_resource::Step;
use crate::dev_flow_resume::{marks, progress_of, Note};
use crate::dev_flow_steps::{Filing, Prepared, Steps, Stop};
use crate::guard::{request_id, Caller};
use crate::owner_ok::{Ask, Asked, State};
use aib_approve::category::Category;
use aib_core::flowrec::event::{PROPOSAL_ESTIMATED, PROPOSAL_PUT};
use aib_store::flow::{
    EstimateRow, Filer, FlowDb, FlowRefused, FlowTable, ItemEdit, ItemMove, ItemRow, ItemSkip,
    NewEstimate, NewItem, NewProposal, NewRole, NewSendBack, NewTicket, ProposalAccept,
    ProposalEdit, ProposalRow, ReqKey, Role, RoleRow, SendBackRow, SentBack, SpanRow, StepRow,
    TestEdit, TicketKind, TicketRow, Wrote,
};
use aib_store::{NewEvent, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::sync::Arc;

/// Add an item (page only).
pub const ITEM_ADD: &str = "dev_flow_item_add";
/// Change an item at its rev (page only).
pub const ITEM_EDIT: &str = "dev_flow_item_edit";
/// File a claim, done or review ticket (the page; a seat on its own items).
pub const TICKET_FILE: &str = "dev_flow_ticket_file";
/// Name a seat to write or review an item, or take it off (page only).
pub const ITEM_ASSIGN: &str = "dev_flow_item_assign";
/// The person's verdict on the latest done ticket (page only; `ok` asks the owner's window).
pub const ACCEPT: &str = "dev_flow_accept";
/// The owner check's operation of the verdict 對 (on [`crate::owner_ok::WIRED`]).
pub const OP_ACCEPT: &str = "dev_flow.accept";
/// Put an item under another, or in another place among its siblings, at the project's
/// tree_rev (page only; 甲段其餘 §A).
pub const ITEM_MOVE: &str = "dev_flow_item_move";
/// Put an item aside (先不做) with its reason, at its rev (page only; 甲段其餘 §A).
pub const ITEM_SKIP: &str = "dev_flow_item_skip";
/// The person's 「再看一次」 on a task waiting for disk space (page only; 甲段其餘 §C).
pub const ITEM_RECHECK: &str = "dev_flow_item_recheck";
/// The person's 合回 of an item whose reviews light it (page only; 3.1 §5): aibd merges the
/// head the passes are on, through `seats::merge_back` with that head expected.
pub const MERGE_BACK: &str = "dev_flow_merge_back";
/// Propose a task under a small item, or change a proposal's words at its rev (page only;
/// 3.3.5).
pub const TASK_PROPOSE: &str = "dev_flow_task_propose";
/// A seat's estimate of one rev of a proposal (only a seat named to write its small item;
/// 3.3.5).
pub const TASK_ESTIMATE: &str = "dev_flow_task_estimate";
/// The person's 同意 of an estimated proposal: the owner's window, then the task is written
/// (page only; 3.3.5).
pub const TASK_ACCEPT: &str = "dev_flow_task_accept";
/// The owner check's operation of [`TASK_ACCEPT`] (on [`crate::owner_ok::WIRED`]).
pub const OP_TASK_ACCEPT: &str = "dev_flow.task_accept";

/// The reads `capabilities.ai_dev_flow` lists.
pub const READS: [&str; 9] = [
    crate::guard::DEV_FLOW_PROJECTS,
    crate::guard::DEV_FLOW_PROJECT,
    crate::guard::DEV_FLOW_ITEM,
    crate::guard::DEV_FLOW_ITEM_TICKETS,
    crate::guard::DEV_FLOW_ITEM_STEPS,
    crate::guard::DEV_FLOW_ITEM_SPANS,
    crate::guard::DEV_FLOW_PROJECT_ITEMS,
    crate::guard::DEV_FLOW_PROJECT_TREE,
    crate::guard::DEV_FLOW_BOARD,
];
/// The acts `capabilities.ai_dev_flow` lists.
pub const ACTS: [&str; 13] = [
    crate::dev_flow::CREATE,
    ITEM_ADD,
    ITEM_EDIT,
    TICKET_FILE,
    ITEM_ASSIGN,
    ACCEPT,
    ITEM_MOVE,
    ITEM_SKIP,
    ITEM_RECHECK,
    MERGE_BACK,
    TASK_PROPOSE,
    TASK_ESTIMATE,
    TASK_ACCEPT,
];

/// A new item's id: this and 16 hex digits.
pub const ITEM_ID_PREFIX: &str = "dfi_";
/// A new ticket's id (a verdict too).
pub const TICKET_ID_PREFIX: &str = "dft_";
/// A new `item_roles` row's id.
pub const ROLE_ID_PREFIX: &str = "dfr_";
/// A task's run in `spans` is this and the item's id (flowrec `RunKind::Task`).
pub const RUN_PREFIX: &str = "task:";
/// The longest 怎麼試 taken, in characters (a line a test).
pub const HOW_TO_TEST_MAX: usize = 4000;
/// The longest ticket taken, in bytes.
pub const TICKET_BODY_MAX: usize = 16 * 1024;
/// The most minutes an item may be expected to take.
pub const EST_MIN_MAX: i64 = 10_000;
/// The longest id or seat id taken.
pub const ID_MAX: usize = 64;
/// How many of an item's last tickets `GET /api/v1/dev-flow/items/{id}` shows.
pub const TICKETS_SHOWN: usize = 20;
/// The verdict 對 and 不對 as the body says them.
pub const VERDICT_OK: &str = "ok";
pub const VERDICT_NOT_OK: &str = "not_ok";
/// The window's fixed words of a verdict 對, before the done ticket's 8 characters.
pub const ACCEPT_WORDS: &str = "驗收通過";
/// How much of the project's and item's names the window shows after the fixed words.
pub const NAMES_SHOWN: usize = 40;
/// The most lines one 不對 names (甲段其餘 §E).
pub const LINES_MAX: usize = 100;
/// The longest `saw` of a 不對 (what the person saw), in characters.
pub const SAW_MAX: usize = 2000;
/// The send key of the 不對 note to the writer: this and the verdict ticket's id (one note a 不對;
/// the same prefix as a failing review's note, under another ticket's id).
pub const SENDBACK_KEY_PREFIX: &str = crate::dev_flow_steps::BACK_KEY_PREFIX;
/// A proposal's id (3.3.5): this and 16 hex digits.
pub const PROPOSAL_ID_PREFIX: &str = aib_store::flow::PROPOSAL_ID_PREFIX;
/// An estimate's id (3.3.5).
pub const ESTIMATE_ID_PREFIX: &str = "dfe_";
/// The longest reason an estimate gives, in characters (one line).
pub const WHY_MAX: usize = 500;
/// The send key of the note asking for an estimate: this, the proposal and its rev (one note a
/// rev).
pub const ESTIMATE_KEY_PREFIX: &str = "flow-estimate:";
/// The window's fixed words of an accept, before the minutes estimated.
pub const TASK_ACCEPT_WORDS: &str = "排進新任務";
/// The fixed event ids of a proposal put (`<proposal>:<rev>`) and estimated (`<estimate id>`).
pub const PUT_EVENT_PREFIX: &str = "dev-flow:proposal-put:";
pub const ESTIMATED_EVENT_PREFIX: &str = "dev-flow:proposal-estimated:";

/// AI Dev Flow's acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowAct {
    ProjectCreate,
    ItemAdd,
    ItemEdit,
    TicketFile,
    ItemAssign,
    Accept,
    ItemMove,
    ItemSkip,
    ItemRecheck,
    MergeBack,
    TaskPropose,
    TaskEstimate,
    TaskAccept,
}

impl FlowAct {
    pub const ALL: [FlowAct; 13] = [
        FlowAct::ProjectCreate,
        FlowAct::ItemAdd,
        FlowAct::ItemEdit,
        FlowAct::TicketFile,
        FlowAct::ItemAssign,
        FlowAct::Accept,
        FlowAct::ItemMove,
        FlowAct::ItemSkip,
        FlowAct::ItemRecheck,
        FlowAct::MergeBack,
        FlowAct::TaskPropose,
        FlowAct::TaskEstimate,
        FlowAct::TaskAccept,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FlowAct::ProjectCreate => crate::dev_flow::CREATE,
            FlowAct::ItemAdd => ITEM_ADD,
            FlowAct::ItemEdit => ITEM_EDIT,
            FlowAct::TicketFile => TICKET_FILE,
            FlowAct::ItemAssign => ITEM_ASSIGN,
            FlowAct::Accept => ACCEPT,
            FlowAct::ItemMove => ITEM_MOVE,
            FlowAct::ItemSkip => ITEM_SKIP,
            FlowAct::ItemRecheck => ITEM_RECHECK,
            FlowAct::MergeBack => MERGE_BACK,
            FlowAct::TaskPropose => TASK_PROPOSE,
            FlowAct::TaskEstimate => TASK_ESTIMATE,
            FlowAct::TaskAccept => TASK_ACCEPT,
        }
    }

    /// The act `body`'s `type` names, if it is one of these.
    pub fn of(body: &Value) -> Option<FlowAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        FlowAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Who may send an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhoMay {
    /// The built-in page in this pairing, and a seat's token (on its own items only).
    PageAndSeat,
    /// The built-in page in this pairing only: a seat's token is 403 `page_only`.
    PageOnly,
    /// A seat's token only (on the items it is named on): the page is 403 `seat_only`.
    SeatOnly,
}

/// afb95 L1: the one table of who may send which act; a seat never names itself, never edits
/// the plan, never gives a verdict (對 or 不對: else an AI could keep sending another seat's
/// work back).
pub fn who_may(act: FlowAct) -> WhoMay {
    match act {
        FlowAct::TicketFile => WhoMay::PageAndSeat,
        FlowAct::ProjectCreate => WhoMay::PageOnly,
        FlowAct::ItemAdd => WhoMay::PageOnly,
        FlowAct::ItemEdit => WhoMay::PageOnly,
        FlowAct::ItemAssign => WhoMay::PageOnly,
        FlowAct::Accept => WhoMay::PageOnly,
        FlowAct::ItemMove => WhoMay::PageOnly,
        FlowAct::ItemSkip => WhoMay::PageOnly,
        FlowAct::ItemRecheck => WhoMay::PageOnly,
        // 3.1 §5: AI 不能自己合 (規格 8)
        FlowAct::MergeBack => WhoMay::PageOnly,
        // 3.3.5: the person proposes and accepts; the seat that writes the small item estimates
        FlowAct::TaskPropose => WhoMay::PageOnly,
        FlowAct::TaskEstimate => WhoMay::SeatOnly,
        FlowAct::TaskAccept => WhoMay::PageOnly,
    }
}

/// Whether `body` is one of AI Dev Flow's acts (a seat's token: [`seat_act`] answers it).
pub fn is_flow_act(body: &Value) -> bool {
    FlowAct::of(body).is_some()
}

/// The refusal a seat's token gets for `body` before anything is read ([`who_may`]).
pub(crate) fn seat_refusal(body: &Value) -> Option<Refused> {
    let act = FlowAct::of(body)?;
    match who_may(act) {
        WhoMay::PageAndSeat => None,
        WhoMay::SeatOnly => None,
        WhoMay::PageOnly => Some(Refused::new(
            StatusCode::FORBIDDEN,
            "page_only",
            "this AI Dev Flow act is the built-in page's; a seat files its own tickets only",
        )),
    }
}

// ---- the owner's window (the verdict 對) ----

/// The owner's window as the verdict 對 uses it: owner_ok's own in aibd ([`AibdWindow`]), a
/// stand-in in tests (R27).
pub(crate) trait OwnerWindow {
    fn ask(&self, ask: &Ask) -> Asked;
    fn state(&self, ticket: &str, by: &str) -> State;
    fn approved_for(&self, ticket: &str, ask: &Ask) -> bool;
}

/// owner_ok's window: [`crate::owner_ok::WIRED`], its gate and its switch.
pub(crate) struct AibdWindow;

impl OwnerWindow for AibdWindow {
    fn ask(&self, ask: &Ask) -> Asked {
        crate::owner_ok::ask(ask)
    }

    fn state(&self, ticket: &str, by: &str) -> State {
        crate::owner_ok::state(ticket, by)
    }

    fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
        crate::owner_ok::approved_for(ticket, ask)
    }
}

/// SHA-256 of `text`, lower-case hex.
fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The window's object (afb95 L2): aibd's fixed words and the done ticket's first 8 characters
/// first, then the project's and the item's names (a person's or an AI's words) cleaned as
/// [`crate::owner_ok::object_shown`] cleans and cut to [`NAMES_SHOWN`]: a long name, or one
/// written to look like the fixed words, never moves the 8 characters. The ticket's own text is
/// an AI's and is never in the window.
pub fn accept_object(project: &str, item: &str, done_sha: &str) -> String {
    let names = crate::owner_ok::object_shown(&format!("{project} · {item}"));
    let sha8 = done_sha.get(..8).unwrap_or(done_sha);
    let done = format!("完成單 {sha8}");
    crate::owner_ok::fixed_then_cut(&[ACCEPT_WORDS, &done], &names, NAMES_SHOWN)
}

/// What the owner approves for the verdict 對, made by aibd from the file (afb95 M1): the item,
/// the verdict, and its latest done ticket's id and whole SHA-256 (afb95 1.2 碼 N1: a later done
/// ticket with the same text is another ticket). Never a word of the page's.
fn accept_params(item: &str, done_id: &str, done_sha: &str) -> Vec<u8> {
    let p = json!({
        "item": item,
        "verdict": VERDICT_OK,
        "done_ticket": done_id,
        "done_ticket_sha256": done_sha,
    });
    serde_json::to_vec(&p).unwrap_or_default()
}

/// The verdict 對's ask, made again from the file on every send.
pub(crate) fn accept_ask(
    project: &str,
    item: &ItemRow,
    done_id: &str,
    done_sha: &str,
    by: &str,
) -> Ask {
    Ask {
        category: Category::ProjectRuling,
        operation: OP_ACCEPT,
        resource: accept_object(project, &item.name, done_sha),
        params: accept_params(&item.id, done_id, done_sha),
        by: by.to_owned(),
    }
}

/// How the owner's window came out for one send of a verdict 對.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WindowSaid {
    /// Asked: 202 with this ticket.
    Asked(String),
    /// No window, owner_ok's word: `owner_check_unavailable`, `pair_touch_busy`,
    /// `pair_touch_cooling`, `pair_touch_limited`, or one owner_ok adds later.
    Unavailable(&'static str),
    /// The ticket is not answered yet: 202 with it again.
    Pending(String),
    /// The owner said no.
    Denied,
    /// The ticket's time is over, or it is not this page's.
    Expired,
    /// Approved, but not for what the file says now (a done ticket filed since).
    ContentChanged,
    /// Approved for this very request (used up now): the verdict is written.
    Approved,
}

/// Kept under the request's key, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeptUnderKey {
    Yes,
    No,
}

/// 18992 r2 L1: which ends of the window are kept under the key: the approved one only (by the
/// verdict's own write). Every other end is the moment's (a busy window, a no, a ticket out of
/// time, a done ticket filed since), so the same key works again; a 202 is never kept (M1).
fn window_kept(said: &WindowSaid) -> KeptUnderKey {
    match said {
        WindowSaid::Asked(_) => KeptUnderKey::No,
        WindowSaid::Unavailable(_) => KeptUnderKey::No,
        WindowSaid::Pending(_) => KeptUnderKey::No,
        WindowSaid::Denied => KeptUnderKey::No,
        WindowSaid::Expired => KeptUnderKey::No,
        WindowSaid::ContentChanged => KeptUnderKey::No,
        WindowSaid::Approved => KeptUnderKey::Yes,
    }
}

/// The window for `ask`: asked when there is no ticket, else the ticket read and, approved,
/// checked against `ask` as it is made now (used up when it holds).
fn window_said(window: &dyn OwnerWindow, ticket: Option<&str>, ask: &Ask) -> WindowSaid {
    let Some(t) = ticket else {
        return match window.ask(ask) {
            Asked::Ticket(t) => WindowSaid::Asked(t),
            Asked::Unavailable(why) => WindowSaid::Unavailable(why),
        };
    };
    match window.state(t, &ask.by) {
        State::Pending => WindowSaid::Pending(t.to_owned()),
        State::Refused(_) => WindowSaid::Denied,
        State::Expired => WindowSaid::Expired,
        State::Unavailable(why) => WindowSaid::Unavailable(why),
        State::Approved { .. } => {
            if window.approved_for(t, ask) {
                WindowSaid::Approved
            } else {
                WindowSaid::ContentChanged
            }
        }
    }
}

// ---- answers ----

/// An answer: its status and body, or a refusal.
pub(crate) type Said = Result<(StatusCode, Value), Refused>;

fn said(s: Said) -> Response {
    match s {
        Ok((status, v)) => (status, Json(v)).into_response(),
        Err(r) => r.into_response(),
    }
}

fn bad(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::BAD_REQUEST, code, message)
}

fn idem_conflict() -> Refused {
    Refused::new(
        StatusCode::CONFLICT,
        "idem_conflict",
        "this idem_key was sent before with another body",
    )
}

fn no_item() -> Refused {
    Refused::new(StatusCode::NOT_FOUND, "not_found", "no such item")
}

/// `{code, message}` and a `request_id` on an answer that is not a success.
fn with_request_id(status: StatusCode, mut v: Value) -> (StatusCode, Value) {
    if !status.is_success() && v.is_object() {
        v["request_id"] = json!(request_id());
    }
    (status, v)
}

/// A refusal of the flow as status and body (the rev now on a stale one).
fn refusal_of(r: &FlowRefused) -> (StatusCode, Value) {
    let (status, code, message) = match r {
        FlowRefused::ProjectMissing => (StatusCode::NOT_FOUND, "not_found", "no such project"),
        FlowRefused::ItemMissing => (StatusCode::NOT_FOUND, "not_found", "no such item"),
        FlowRefused::TooDeep => (
            StatusCode::BAD_REQUEST,
            "too_deep",
            "an item sits at most 3 levels under its project",
        ),
        FlowRefused::Stale(_) => (
            StatusCode::CONFLICT,
            "revision_mismatch",
            "the item changed since it was read; read it again",
        ),
        FlowRefused::NotAssigned => (
            StatusCode::FORBIDDEN,
            "not_assigned",
            "this seat is not named on this item for this ticket",
        ),
        FlowRefused::NoDoneTicket => (
            StatusCode::CONFLICT,
            "no_done_ticket",
            "this item has no done ticket yet",
        ),
        FlowRefused::ReviewerIsAuthor => (
            StatusCode::CONFLICT,
            "reviewer_is_author",
            "a done ticket is reviewed by another than who filed it",
        ),
        FlowRefused::ReviewerIsWriter => (
            StatusCode::CONFLICT,
            "reviewer_is_writer",
            "a seat does not review the item it writes",
        ),
        FlowRefused::DoneChanged => (
            StatusCode::CONFLICT,
            "content_changed",
            "a done ticket was filed after the window was asked; press again",
        ),
        FlowRefused::TreeStale(_) => (
            StatusCode::CONFLICT,
            "revision_mismatch",
            "the project's tree changed since it was read; read it again",
        ),
        FlowRefused::Cycle => (
            StatusCode::CONFLICT,
            "item_cycle",
            "an item does not go under itself or under an item under it",
        ),
        FlowRefused::AlreadySkipped => (
            StatusCode::CONFLICT,
            "already_skipped",
            "this item is put aside already",
        ),
        FlowRefused::LineMissing(_) => (
            StatusCode::CONFLICT,
            "test_line_missing",
            "a line of how_to_test named by its number is not there; read it again",
        ),
        FlowRefused::StepMoved => (
            StatusCode::CONFLICT,
            "step_moved",
            "the task moved while the ticket was checked; file it again",
        ),
        FlowRefused::ItemDone => (
            StatusCode::CONFLICT,
            "item_done",
            "the person accepted this small item already; add more from the discussion",
        ),
        FlowRefused::NotSmallItem => (
            StatusCode::BAD_REQUEST,
            "not_small_item",
            "a task is proposed under a small item (level 1)",
        ),
        FlowRefused::ProposalMissing => (StatusCode::NOT_FOUND, "not_found", "no such proposal"),
        FlowRefused::AlreadyAccepted => (
            StatusCode::CONFLICT,
            "already_accepted",
            "this proposal is a task already",
        ),
        FlowRefused::NotEstimated => (
            StatusCode::CONFLICT,
            "not_estimated",
            "no estimate of the words this proposal has now; wait for the AI's estimate",
        ),
    };
    let mut v = json!({ "code": code, "message": message });
    if let FlowRefused::Stale(rev) | FlowRefused::TreeStale(rev) = r {
        v["expected_revision"] = json!(rev);
    }
    if let FlowRefused::LineMissing(n) = r {
        v["line"] = json!(n);
    }
    (status, v)
}

/// The refusals kept under the request's key (做法 r3 §2A, 18992 r2 L1): those that say the
/// request itself is wrong (a move, a put aside or a line at a rev or tree_rev that has moved
/// on is answered the same way for good). One of the moment (no such item or project yet, a
/// seat not named yet, no done ticket yet, a done ticket filed since) is not: the same key may
/// pass later.
fn kept_under_key(r: &FlowRefused) -> KeptUnderKey {
    match r {
        FlowRefused::Stale(_) => KeptUnderKey::Yes,
        FlowRefused::TooDeep => KeptUnderKey::Yes,
        FlowRefused::ReviewerIsAuthor => KeptUnderKey::Yes,
        FlowRefused::ReviewerIsWriter => KeptUnderKey::Yes,
        FlowRefused::ProjectMissing => KeptUnderKey::No,
        FlowRefused::ItemMissing => KeptUnderKey::No,
        FlowRefused::NotAssigned => KeptUnderKey::No,
        FlowRefused::NoDoneTicket => KeptUnderKey::No,
        FlowRefused::DoneChanged => KeptUnderKey::No,
        FlowRefused::TreeStale(_) => KeptUnderKey::Yes,
        FlowRefused::Cycle => KeptUnderKey::Yes,
        FlowRefused::AlreadySkipped => KeptUnderKey::Yes,
        FlowRefused::LineMissing(_) => KeptUnderKey::Yes,
        FlowRefused::StepMoved => KeptUnderKey::No,
        FlowRefused::ItemDone => KeptUnderKey::No,
        FlowRefused::NotSmallItem => KeptUnderKey::Yes,
        FlowRefused::ProposalMissing => KeptUnderKey::No,
        FlowRefused::AlreadyAccepted => KeptUnderKey::Yes,
        FlowRefused::NotEstimated => KeptUnderKey::No,
    }
}

/// The text kept under a request's key: its status and body, given again as they were.
fn kept_text(status: StatusCode, body: &Value) -> String {
    json!({ "status": status.as_u16(), "body": body }).to_string()
}

/// [`aib_store::flow::Keep`] of these acts: [`kept_under_key`]'s table.
fn kept(r: &FlowRefused) -> Option<String> {
    match kept_under_key(r) {
        KeptUnderKey::Yes => {
            let (status, v) = refusal_of(r);
            Some(kept_text(status, &v))
        }
        KeptUnderKey::No => None,
    }
}

/// The answer kept under a key, given again.
fn replayed(kept: &str) -> Said {
    let v: Value = serde_json::from_str(kept).map_err(|_| not_finished())?;
    let status = v["status"]
        .as_u64()
        .and_then(|s| u16::try_from(s).ok())
        .and_then(|s| StatusCode::from_u16(s).ok())
        .ok_or_else(not_finished)?;
    Ok(with_request_id(status, v["body"].clone()))
}

/// What a write of the file came to, as an answer.
fn wrote<T>(w: Wrote<T>, done: impl FnOnce(T) -> Value) -> Said {
    match w {
        Wrote::New(row) => Ok((StatusCode::OK, done(row))),
        Wrote::Replayed(kept) => replayed(&kept),
        Wrote::Conflict => Err(idem_conflict()),
        Wrote::Refused(r) => {
            let (status, v) = refusal_of(&r);
            Ok(with_request_id(status, v))
        }
    }
}

fn item_json(i: &ItemRow) -> Value {
    json!({
        "id": i.id,
        "project": i.project,
        "parent": i.parent,
        "level": i.level,
        "ord": i.ord,
        "name": i.name,
        "how_to_test": i.how_to_test,
        "est_min": i.est_min,
        "skip_at": i.skip_at,
        "skip_why": i.skip_why,
        "ruleset": i.ruleset,
        "rev": i.rev,
        "tests": i
            .tests
            .iter()
            .map(|l| json!({ "n": l.n, "text": l.text }))
            .collect::<Vec<_>>(),
    })
}

fn ticket_json(t: &TicketRow) -> Value {
    json!({
        "id": t.id,
        "project": t.project,
        "item": t.item,
        "kind": t.kind,
        "who": t.who,
        "body": t.body,
        "at": t.at,
    })
}

fn step_json(s: &StepRow) -> Value {
    json!({
        "id": s.id,
        "item": s.item,
        "from": s.from_cell,
        "to": s.to_cell,
        "ruleset": s.ruleset,
        "ruleset_version": s.ruleset_version,
        "ticket": s.ticket,
        "prompt": s.prompt,
        "at": s.at,
    })
}

fn span_json(s: &SpanRow) -> Value {
    json!({
        "id": s.id,
        "run": s.run,
        "cell": s.cell,
        "who": s.who,
        "kind": s.kind,
        "start_at": s.start_at,
        "last_alive": s.last_alive,
        "end_at": s.end_at,
        "ms": s.ms,
        "estimated": s.estimated,
        "result": s.result,
    })
}

fn role_json(r: &RoleRow) -> Value {
    json!({
        "id": r.id,
        "item": r.item,
        "role": r.role,
        "seat": r.seat,
        "active": r.active,
        "set_by": r.set_by,
        "at": r.at,
    })
}

/// The text kept for a write done (`answer` of the file's writes).
fn item_done(row: &ItemRow) -> String {
    kept_text(StatusCode::OK, &json!({ "item": item_json(row) }))
}

fn ticket_done(row: &TicketRow) -> String {
    kept_text(StatusCode::OK, &json!({ "ticket": ticket_json(row) }))
}

fn role_done(row: &RoleRow) -> String {
    kept_text(StatusCode::OK, &json!({ "role": role_json(row) }))
}

// ---- reads ----

/// The item, or 404.
fn item_of(db: &FlowDb, id: &str) -> Result<ItemRow, Refused> {
    db.item(id).map_err(read_failed)?.ok_or_else(no_item)
}

fn item_answer(on: bool, opened: Opened, id: &str) -> Said {
    let steps = crate::dev_flow_steps::steps();
    item_answer_on(on, opened, id, steps.as_ref().map(|s| s.inspect()))
}

/// [`item_answer`] with what the writer's head is read now with (7.1.2 6.3); none: not read,
/// so 合回 is not lit (R25).
fn item_answer_on(
    on: bool,
    opened: Opened,
    id: &str,
    inspect: Option<&dyn crate::dev_flow_tickets::Inspect>,
) -> Said {
    let db = gate(on, opened)?;
    let item = item_of(&db, id)?;
    let steps = db.steps_of(id).map_err(read_failed)?;
    let tickets = db.tickets_of(id).map_err(read_failed)?;
    let ruleset = match &item.ruleset {
        Some(r) => r.clone(),
        None => db
            .project(&item.project)
            .map_err(read_failed)?
            .map(|p| p.ruleset)
            .unwrap_or_default(),
    };
    let write = db.seats(id, Role::Write).map_err(read_failed)?;
    let review = db.seats(id, Role::Review).map_err(read_failed)?;
    let from = tickets.len().saturating_sub(TICKETS_SHOWN);
    let last: Vec<Value> = tickets[from..].iter().map(ticket_json).collect();
    let progress = progress_of(&db, id, marks()).map_err(read_failed)?;
    let resource = crate::dev_flow_resource::view_of(&db, id).map_err(read_failed)?;
    // 甲段其餘 §E: the last 不對, `open` while its done ticket is still the latest
    let latest_done = tickets
        .iter()
        .rev()
        .find(|t| t.kind == TicketKind::Done.as_str())
        .map(|t| t.id.clone());
    let back = db.last_sendback(id).map_err(read_failed)?;
    let sent_back = back.map(|b| {
        let mut v = sendback_json(&b);
        let open = latest_done.as_deref() == Some(b.done_ticket.as_str());
        v["open"] = json!(open);
        v
    });
    // 3.1: AIB's own fields of each ticket with their kinds, and 合回 lit or not
    let checks = crate::dev_flow_steps::checks_view(&db, id).map_err(read_failed)?;
    // 7.1.2 6.3: not lit when the writer's head now is not the one the passes are on
    let merge = crate::dev_flow_steps::review_now(&db, id, inspect).map_err(read_failed)?;
    let mut out = (
        StatusCode::OK,
        json!({
            "item": item_json(&item),
            "cell": steps.last().map(|s| s.to_cell.clone()),
            "ruleset": ruleset,
            "tickets": last,
            "roles": { "write": write, "review": review },
            "progress": progress.json(),
            "sent_back": sent_back,
            "checks": checks,
            "review": merge,
        }),
    );
    // 甲段其餘 §C: the wait for disk space, and the state it puts the task in
    crate::dev_flow_resource::add_view(&mut out.1["progress"], resource);
    Ok(out)
}

fn tickets_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    item_of(&db, id)?;
    let rows = db.tickets_of(id).map_err(read_failed)?;
    let all: Vec<Value> = rows.iter().map(ticket_json).collect();
    Ok((StatusCode::OK, json!({ "tickets": all })))
}

fn steps_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    item_of(&db, id)?;
    let rows = db.steps_of(id).map_err(read_failed)?;
    let all: Vec<Value> = rows.iter().map(step_json).collect();
    Ok((StatusCode::OK, json!({ "steps": all })))
}

fn spans_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    item_of(&db, id)?;
    let rows = db
        .spans_of(&format!("{RUN_PREFIX}{id}"))
        .map_err(read_failed)?;
    let all: Vec<Value> = rows.iter().map(span_json).collect();
    Ok((StatusCode::OK, json!({ "spans": all })))
}

/// The project's items with the tree_rev they were read at (one moment), or 404.
fn project_items_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    let Some(t) = db.tree(id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let items: Vec<Value> = t.items.iter().map(item_json).collect();
    Ok((
        StatusCode::OK,
        json!({ "project": t.project.id, "tree_rev": t.project.tree_rev, "items": items }),
    ))
}

/// One read, off the async threads.
async fn read_off(id: String, f: fn(bool, Opened, &str) -> Said) -> Response {
    let got = tokio::task::spawn_blocking(move || f(plugin_on(), opened(), &id)).await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

/// `GET /api/v1/dev-flow/items/{id}`: the item, the cell it is in, its rules, its last tickets
/// and who writes and reviews it.
pub async fn item(UrlPath(id): UrlPath<String>) -> Response {
    read_off(id, item_answer).await
}

/// `GET /api/v1/dev-flow/projects/{id}/items`: the project's tree_rev and every item of it
/// with its lines of 怎麼試, by level, parent and place.
pub async fn project_items(UrlPath(id): UrlPath<String>) -> Response {
    read_off(id, project_items_answer).await
}

/// `GET /api/v1/dev-flow/items/{id}/tickets`: every ticket, in the order filed.
pub async fn tickets(UrlPath(id): UrlPath<String>) -> Response {
    read_off(id, tickets_answer).await
}

/// `GET /api/v1/dev-flow/items/{id}/steps`: every step move, in the order written.
pub async fn steps(UrlPath(id): UrlPath<String>) -> Response {
    read_off(id, steps_answer).await
}

/// `GET /api/v1/dev-flow/items/{id}/spans`: the task's time, in the order written.
pub async fn spans(UrlPath(id): UrlPath<String>) -> Response {
    read_off(id, spans_answer).await
}

// ---- the acts ----

/// `dev_flow_item_add`'s body; any other key is refused (R29).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemAddBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    #[serde(default)]
    parent: Option<String>,
    name: String,
    how_to_test: String,
    /// Minutes the person expects it to take (1-10000).
    #[serde(default)]
    est_min: Option<i64>,
    idem_key: String,
}

/// `dev_flow_item_edit`'s body: at least one of name, how_to_test, est_min and tests;
/// how_to_test and tests not both.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemEditBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    rev: i64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    how_to_test: Option<String>,
    #[serde(default)]
    est_min: Option<i64>,
    /// Every line of 怎麼試 wanted, in force after the edit (甲段其餘 §A).
    #[serde(default)]
    tests: Option<Vec<TestLineBody>>,
    idem_key: String,
}

/// One line of `tests`: `n` a line in force (its number stays; its text may change), none a
/// new line (it takes the next number the item never had).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TestLineBody {
    #[serde(default)]
    n: Option<i64>,
    text: String,
}

/// `dev_flow_item_move`'s body: under `parent` (left out or null: under the project) at
/// `position` among its new siblings (1 the first; past the last, the last), if the project is
/// still at `tree_rev`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemMoveBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    #[serde(default)]
    parent: Option<String>,
    position: i64,
    tree_rev: i64,
    idem_key: String,
}

/// `dev_flow_item_skip`'s body: the item put aside at its `rev`, and why.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemSkipBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    rev: i64,
    why: String,
    idem_key: String,
}

/// `dev_flow_ticket_file`'s body. `seat_id` is taken and never read (做法 r3 §5 6): the seat is
/// the token's.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    kind: String,
    body: String,
    #[serde(default, rename = "seat_id")]
    _seat_id: Option<Value>,
    /// A claim's disk space its task needs, in GB (甲段其餘 §C); a claim only.
    #[serde(default)]
    need_gb: Option<f64>,
    idem_key: String,
}

/// `dev_flow_item_recheck`'s body: the task to look at again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecheckBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    idem_key: String,
}

/// `dev_flow_item_assign`'s body: `cancel` takes the seat off the role.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    role: String,
    seat: String,
    #[serde(default)]
    cancel: bool,
    idem_key: String,
}

/// `dev_flow_accept`'s body: these keys and no other (afb95 M1: no ticket id or hash from the
/// page; aibd finds the done ticket itself). `lines` and `saw` are 不對's (甲段其餘 §E).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    verdict: String,
    #[serde(default)]
    ticket: Option<String>,
    /// The numbers of the lines of 怎麼試 that failed.
    #[serde(default)]
    lines: Option<Vec<i64>>,
    /// What the person saw (the person's own words).
    #[serde(default)]
    saw: Option<String>,
    idem_key: String,
}

const ADD_TAKES: &str = "type, project, parent, name, how_to_test, est_min, idem_key";
const EDIT_TAKES: &str = "type, item, rev, name, how_to_test, est_min, tests, idem_key";
const FILE_TAKES: &str = "type, item, kind, body, need_gb, idem_key";
const ASSIGN_TAKES: &str = "type, item, role, seat, cancel, idem_key";
const ACCEPT_TAKES: &str = "type, item, verdict, ticket, lines, saw, idem_key";
const MOVE_TAKES: &str = "type, item, parent, position, tree_rev, idem_key";
const SKIP_TAKES: &str = "type, item, rev, why, idem_key";
const RECHECK_TAKES: &str = "type, item, idem_key";
const MERGE_TAKES: &str = "type, item, idem_key";

/// `dev_flow_merge_back`'s body: the item only (no head, no seat: aibd finds both, §5).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MergeBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    idem_key: String,
}

/// `body` as the act's own type: a key it does not take is 400 `unknown_field` (R29), any other
/// shape 400 `invalid_request`.
fn parse<T: DeserializeOwned>(body: &Value, takes: &str) -> Result<T, Refused> {
    serde_json::from_value(body.clone()).map_err(|e| {
        if e.to_string().starts_with("unknown field") {
            bad("unknown_field", &format!("only {takes} are taken"))
        } else {
            bad("invalid_request", &format!("the body is {{{takes}}}"))
        }
    })
}

fn check_idem(k: &str) -> Result<(), Refused> {
    if idem_ok(k) {
        Ok(())
    } else {
        Err(bad(
            "idem_key",
            "idem_key is 1-64 printable ASCII characters",
        ))
    }
}

/// An id as aibd writes them: 1-[`ID_MAX`] letters, digits, `_` or `-`.
fn id_ok(s: &str) -> bool {
    (1..=ID_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A seat's id: `seat_` and an id.
fn seat_ok(s: &str) -> bool {
    s.starts_with("seat_") && id_ok(s)
}

/// 怎麼試: 1-[`HOW_TO_TEST_MAX`] characters, lines allowed, no other control or direction
/// character.
fn how_to_test_ok(s: &str) -> bool {
    let n = s.chars().count();
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    (1..=HOW_TO_TEST_MAX).contains(&n) && !s.trim().is_empty() && !s.chars().any(odd)
}

/// A line of 怎麼試 as `tests` sends it: 1-[`HOW_TO_TEST_MAX`] characters, no space at either
/// end, no line break, control or direction character.
fn test_line_ok(s: &str) -> bool {
    let n = s.chars().count();
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=HOW_TO_TEST_MAX).contains(&n) && s.trim() == s && !s.chars().any(odd)
}

/// `tests` as the file takes them: at least one line, each as [`test_line_ok`], all of them
/// within [`HOW_TO_TEST_MAX`] characters with their line breaks; each number 1 or more and
/// named once.
fn tests_of(lines: &[TestLineBody]) -> Result<Vec<TestEdit>, Refused> {
    let total: usize = lines.iter().map(|l| l.text.chars().count() + 1).sum();
    let all_ok = lines.iter().all(|l| test_line_ok(&l.text));
    if lines.is_empty() || !all_ok || total > HOW_TO_TEST_MAX + 1 {
        return Err(bad(
            "how_to_test",
            "how_to_test is 1 or more lines, 1-4000 characters in all",
        ));
    }
    let mut seen: Vec<i64> = Vec::new();
    for n in lines.iter().filter_map(|l| l.n) {
        if n < 1 || seen.contains(&n) {
            return Err(bad(
                "invalid_request",
                "a line's n is 1 or more and named once",
            ));
        }
        seen.push(n);
    }
    Ok(lines
        .iter()
        .map(|l| TestEdit {
            n: l.n,
            text: l.text.clone(),
        })
        .collect())
}

fn est_ok(m: i64) -> bool {
    (1..=EST_MIN_MAX).contains(&m)
}

/// What a 不對 says was seen: 1-[`SAW_MAX`] characters, lines allowed, no other control or
/// direction character.
fn saw_ok(s: &str) -> bool {
    let n = s.chars().count();
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    (1..=SAW_MAX).contains(&n) && !s.trim().is_empty() && !s.chars().any(odd)
}

/// A 不對's lines that failed (by number, in order) and what the person saw.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Failed {
    lines: Vec<i64>,
    saw: String,
}

/// 甲段其餘 §E: 不對 names 1-[`LINES_MAX`] lines, each 1 or more and once (400 `lines`), and what
/// was seen (400 `saw`). Whether each line is in force is the file's, in its transaction.
fn failed_of(lines: Option<Vec<i64>>, saw: Option<String>) -> Result<Failed, Refused> {
    let mut lines = lines.unwrap_or_default();
    lines.sort_unstable();
    let named_once = lines.windows(2).all(|w| w[0] != w[1]);
    if lines.is_empty() || lines.len() > LINES_MAX || lines[0] < 1 || !named_once {
        return Err(bad(
            "lines",
            "lines names 1-100 numbers of how_to_test that failed, each once",
        ));
    }
    let saw = saw.unwrap_or_default();
    if !saw_ok(&saw) {
        return Err(bad("saw", "saw is 1-2000 characters of what was seen"));
    }
    Ok(Failed { lines, saw })
}

/// A ticket's text: 1-[`TICKET_BODY_MAX`] bytes, no NUL. It is an AI's text: the page shows it
/// as plain text only (R32).
fn ticket_body_ok(s: &str) -> bool {
    (1..=TICKET_BODY_MAX).contains(&s.len()) && !s.contains('\0')
}

fn key_of(who: &str, idem_key: String, body_sha: String, at: &str) -> ReqKey {
    ReqKey {
        who: who.to_owned(),
        req_key: idem_key,
        body_sha,
        at: at.to_owned(),
    }
}

/// What an act's answer is made with: the plugin's switch, the file, the main database (the
/// events), the owner's window (the verdict 對), the step move (不對 takes a task back) and where
/// a 不對 leaves its note to the writer, sent once the answer is made ([`page_act`]).
pub(crate) struct Cx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) window: &'a dyn OwnerWindow,
    pub(crate) tell: &'a RefCell<Option<Note>>,
    /// The step machine (3.1); none: no ticket is taken (R25), and a 不對 moves no step.
    pub(crate) steps: Option<Arc<Steps>>,
}

impl Cx<'_> {
    fn db(&self) -> Result<Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }
}

/// A page act's sender: its key in `requests` and `by` for the owner's window.
pub(crate) struct PageWho {
    pub(crate) key: String,
    pub(crate) by: String,
}

/// What a write is made with: a new row's id and the time now.
pub(crate) struct Fresh {
    pub(crate) id: String,
    pub(crate) now: String,
}

fn add_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ItemAddBody = parse(body, ADD_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || b.parent.as_deref().is_some_and(|p| !id_ok(p)) {
        return Err(bad("invalid_request", "project and parent are ids"));
    }
    if !name_ok(&b.name) {
        return Err(bad(
            "name",
            "name is 1-200 characters, trimmed, no control characters",
        ));
    }
    if !how_to_test_ok(&b.how_to_test) {
        return Err(bad("how_to_test", "how_to_test is 1-4000 characters"));
    }
    if b.est_min.is_some_and(|m| !est_ok(m)) {
        return Err(bad("est_min", "est_min is 1-10000 minutes"));
    }
    let it = NewItem {
        id: fresh.id,
        project: b.project,
        parent: b.parent,
        name: b.name,
        how_to_test: b.how_to_test,
        est_min: b.est_min,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db.add_item(it, key, kept, item_done).map_err(read_failed)?;
    wrote(w, |row| json!({ "item": item_json(&row) }))
}

fn edit_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ItemEditBody = parse(body, EDIT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    let to_change = [
        b.name.is_some(),
        b.how_to_test.is_some(),
        b.est_min.is_some(),
        b.tests.is_some(),
    ];
    if !to_change.contains(&true) {
        return Err(bad("invalid_request", "nothing to change"));
    }
    if b.how_to_test.is_some() && b.tests.is_some() {
        return Err(bad("invalid_request", "how_to_test or tests, not both"));
    }
    if b.name.as_deref().is_some_and(|n| !name_ok(n)) {
        return Err(bad(
            "name",
            "name is 1-200 characters, trimmed, no control characters",
        ));
    }
    if matches!(&b.how_to_test, Some(h) if !how_to_test_ok(h)) {
        return Err(bad("how_to_test", "how_to_test is 1-4000 characters"));
    }
    if b.est_min.is_some_and(|m| !est_ok(m)) {
        return Err(bad("est_min", "est_min is 1-10000 minutes"));
    }
    let tests = b.tests.as_deref().map(tests_of).transpose()?;
    let e = ItemEdit {
        id: b.item,
        rev: b.rev,
        name: b.name,
        how_to_test: b.how_to_test,
        est_min: b.est_min,
        tests,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db.edit_item(e, key, kept, item_done).map_err(read_failed)?;
    wrote(w, |row| json!({ "item": item_json(&row) }))
}

/// A move of the tree: the file checks the tree_rev, loops and depth in its transaction.
fn move_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ItemMoveBody = parse(body, MOVE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) || b.parent.as_deref().is_some_and(|p| !id_ok(p)) {
        return Err(bad("invalid_request", "item and parent are ids"));
    }
    if b.position < 1 {
        return Err(bad("position", "position is 1 or more"));
    }
    let m = ItemMove {
        id: b.item,
        parent: b.parent,
        position: b.position,
        tree_rev: b.tree_rev,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db.move_item(m, key, kept, item_done).map_err(read_failed)?;
    wrote(w, |row| json!({ "item": item_json(&row) }))
}

/// 先不做: the time is the request's, the reason the person's; the item stays.
fn skip_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ItemSkipBody = parse(body, SKIP_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    if !name_ok(&b.why) {
        return Err(bad(
            "why",
            "why is 1-200 characters, trimmed, no control characters",
        ));
    }
    let s = ItemSkip {
        id: b.item,
        rev: b.rev,
        why: b.why,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db.skip_item(s, key, kept, item_done).map_err(read_failed)?;
    wrote(w, |row| json!({ "item": item_json(&row) }))
}

/// A kind a ticket is filed as: claim, done or review (a verdict is `dev_flow_accept`'s).
fn filed_kind(word: &str) -> Option<TicketKind> {
    TicketKind::parse(word).filter(|k| *k != TicketKind::Verdict)
}

/// A claim's `need_gb` in bytes: at least 0.1 GB, at most 100000 (甲段其餘 §C; afb95 L1).
fn need_of_gb(gb: f64) -> Result<i64, Refused> {
    let bytes = crate::dev_flow_resource::need_bytes(gb);
    bytes.ok_or_else(|| bad("need_gb", "need_gb is GB, at least 0.1, at most 100000"))
}

/// A ticket filed by the page (`Filer::Person`) or by a seat's token; its event follows.
fn file_answer(cx: &Cx<'_>, filer: Filer, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: TicketBody = parse(body, FILE_TAKES)?;
    check_idem(&b.idem_key)?;
    let Some(kind) = filed_kind(&b.kind) else {
        return Err(bad("kind", "kind is claim, done or review"));
    };
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    if !ticket_body_ok(&b.body) {
        return Err(bad("body", "body is 1-16384 bytes of text"));
    }
    let need = match (b.need_gb, kind) {
        (None, _) => None,
        (Some(gb), TicketKind::Claim) => Some(need_of_gb(gb)?),
        (Some(_), _) => return Err(bad("need_gb", "need_gb goes on a claim ticket only")),
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    // answered before: that answer, and nothing is checked or moved again
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(idem_conflict());
        }
        return replayed(&first);
    }
    let item = item_of(&db, &b.item)?;
    let Some(steps) = cx.steps.clone() else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the step machine is not running; no ticket is taken (see the log)",
        ));
    };
    let filing = Filing {
        item: &item,
        kind,
        filer: &filer,
        id: &fresh.id,
        body: &b.body,
        now: &fresh.now,
    };
    // 3.1 §2, §3: the form complete and AIB's own fields filled in, or nothing is filed
    let Prepared { mut extra, after } = match steps.prepare(&filing) {
        Ok(p) => p,
        Err(Stop::Flow(r)) => {
            let (status, v) = refusal_of(&r);
            return Ok(with_request_id(status, v));
        }
        Err(Stop::Answer(status, v)) => return Ok(with_request_id(status, v)),
        Err(Stop::Failed(r)) => return Err(r),
    };
    extra.need = need;
    let t = NewTicket {
        id: fresh.id,
        item: b.item,
        kind,
        body: b.body,
        at: fresh.now.clone(),
    };
    let w = db
        .file_ticket_with(t, filer, extra, key, kept, ticket_done)
        .map_err(read_failed)?;
    if let Wrote::New(row) = &w {
        journal_new(&db, cx.store, FlowTable::Tickets, &row.id);
        // the step it moved: its event, its spans' marks, the reviewers called or the writer told
        steps.filed(after);
        // 席交單時 (甲段其餘 §C): a task held for space is looked at again
        crate::dev_flow_resource::ticket_filed(&row.item);
    }
    wrote(w, |row| json!({ "ticket": ticket_json(&row) }))
}

/// 合回 (3.1 §5): lit for the item now (`dev_flow_steps::merge_state`, the review list read at
/// this moment), its writer seat and the head the passes are on; else the answer to give.
pub(crate) fn merge_ready(cx: &Cx<'_>, body: &Value) -> Result<(String, String), Said> {
    let db = cx.db().map_err(Err)?;
    let b: MergeBody = parse(body, MERGE_TAKES).map_err(Err)?;
    check_idem(&b.idem_key).map_err(Err)?;
    if !id_ok(&b.item) {
        return Err(Err(bad("invalid_request", "item is an id")));
    }
    item_of(&db, &b.item).map_err(Err)?;
    let state =
        crate::dev_flow_steps::merge_state(&db, &b.item, None).map_err(|e| Err(read_failed(e)))?;
    // aeb5c L2: the head the passes are on, never the last review's
    let want = state.head.clone();
    let (true, Some(head)) = (state.lit, want) else {
        let v = json!({
            "code": "merge_not_ready",
            "message": "合回 is lit only when enough other seats passed this head",
            "review": state.json(),
        });
        return Err(Ok(with_request_id(StatusCode::CONFLICT, v)));
    };
    let done = db.latest_done(&b.item).map_err(|e| Err(read_failed(e)))?;
    let check = match &done {
        Some(d) => db.check(&d.id).map_err(|e| Err(read_failed(e)))?,
        None => None,
    };
    let checks = check.as_ref().map(|c| c.checks.as_str());
    let writer = done
        .as_ref()
        .map(|d| crate::dev_flow_steps::writer_of_done(d, checks))
        .filter(|w| w.starts_with("seat_"));
    let Some(writer) = writer else {
        return Err(Err(Refused::new(
            StatusCode::CONFLICT,
            "no_writer",
            "the done ticket names no seat whose work is merged",
        )));
    };
    Ok((writer, head))
}

/// The page's 合回 of an item (3.1 §5): checked off the async threads, then the seat's own 合回
/// with the head the reviews passed expected (`seats::merge_back_expect`). Not pushed, no PR.
async fn merge_act(st: AppState, body: Value) -> Response {
    let store = st.store.clone();
    let ready = tokio::task::spawn_blocking(move || {
        // 合回 sends no verdict: no note to leave, no step to move
        let tell = RefCell::new(None);
        let cx = Cx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            window: &AibdWindow,
            tell: &tell,
            steps: None,
        };
        merge_ready(&cx, &body)
    })
    .await;
    match ready {
        Ok(Ok((seat, head))) => crate::seats::merge_back_expect(st, seat, Some(head)).await,
        Ok(Err(s)) => said(s),
        Err(_) => not_finished().into_response(),
    }
}

/// 甲段其餘 §D (R25): a seat named to write or review is one the main database has and has not
/// archived, whatever the page says it opened; 409 `seat_not_open` else, nothing written and
/// nothing kept under the key (a refusal of the moment).
fn seat_named_ok(store: &Store, seat: &str) -> Result<(), Refused> {
    match store.seat(seat) {
        Ok(Some(s)) if s.state != aib_store::ARCHIVED => Ok(()),
        Ok(_) => Err(Refused::new(
            StatusCode::CONFLICT,
            "seat_not_open",
            "no such seat, or it is archived: a role names a seat that is open",
        )),
        Err(e) => {
            tracing::warn!(error = %e, "seats not read");
            Err(not_finished())
        }
    }
}

/// 「再看一次」 (甲段其餘 §C): one look at a task held for disk space, kept under the key as
/// any act; the answer is what the look saw (`not_held`, `resumed`, `short`, `asked`).
fn recheck_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let r = crate::dev_flow_resource::resource();
    recheck_answer_with(cx, who, body, fresh, r.as_ref())
}

/// [`recheck_answer`] with the waits of this aibd, or a test's.
pub(crate) fn recheck_answer_with(
    cx: &Cx<'_>,
    who: &str,
    body: &Value,
    fresh: Fresh,
    r: Option<&Arc<crate::dev_flow_resource::Resource>>,
) -> Said {
    let db = cx.db()?;
    let b: RecheckBody = parse(body, RECHECK_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(idem_conflict());
        }
        return replayed(&first);
    }
    item_of(&db, &b.item)?;
    let Some(r) = r else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the wait for disk space is not running; see the log",
        ));
    };
    let looked = r.recheck(&b.item).map_err(|e| {
        tracing::warn!(error = %e, "dev-flow: the wait for space not looked at");
        Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the AI Dev Flow file could not be read; see the log",
        )
    })?;
    let v = looked.json(&b.item);
    let text = kept_text(StatusCode::OK, &v);
    let w = db.keep_answer(key, text).map_err(read_failed)?;
    wrote(w, |()| v)
}

fn assign_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: AssignBody = parse(body, ASSIGN_TAKES)?;
    check_idem(&b.idem_key)?;
    let Some(role) = Role::parse(&b.role) else {
        return Err(bad("role", "role is write or review"));
    };
    if !id_ok(&b.item) || !seat_ok(&b.seat) {
        return Err(bad("invalid_request", "item is an id, seat a seat's id"));
    }
    if !b.cancel {
        seat_named_ok(cx.store, &b.seat)?;
    }
    let r = NewRole {
        id: fresh.id,
        item: b.item,
        role,
        seat: b.seat,
        active: !b.cancel,
        set_by: who.to_owned(),
        at: fresh.now.clone(),
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db.assign(r, key, kept, role_done).map_err(read_failed)?;
    wrote(w, |row| json!({ "role": role_json(&row) }))
}

/// The accept's body hash without `ticket` (§2A, M1): the send with the ticket is the same
/// request as the one without it.
fn accept_sha(body: &Value) -> String {
    let mut b = body.clone();
    if let Some(o) = b.as_object_mut() {
        o.remove("ticket");
    }
    body_sha(&b)
}

/// The verdict, written while `done_id` is still the latest done ticket; its event follows.
fn write_verdict(db: &FlowDb, store: &Store, t: NewTicket, done_id: String, key: ReqKey) -> Said {
    let w = db
        .verdict(t, done_id, key, kept, ticket_done)
        .map_err(read_failed)?;
    if let Wrote::New(row) = &w {
        journal_new(db, store, FlowTable::Tickets, &row.id);
    }
    wrote(w, |row| json!({ "ticket": ticket_json(&row) }))
}

fn sendback_json(b: &SendBackRow) -> Value {
    json!({
        "ticket": b.id,
        "item": b.item,
        "done_ticket": b.done_ticket,
        "lines": b.lines,
        "saw": b.saw,
        "writer": b.writer,
        "writer_name": b.writer_name,
        "told": b.told,
        "at": b.at,
    })
}

fn sent_json(s: &SentBack) -> Value {
    json!({ "ticket": ticket_json(&s.ticket), "sent_back": sendback_json(&s.back) })
}

fn sent_done(s: &SentBack) -> String {
    kept_text(StatusCode::OK, &sent_json(s))
}

/// The writer's seat as the main database has it: its name, and whether it is there to be told
/// (open: not archived). Not read: not there (R25, no note).
fn writer_seen(store: &Store, seat: &str) -> (Option<String>, bool) {
    match store.seat(seat) {
        Ok(Some(s)) => {
            let here = s.state != aib_store::ARCHIVED;
            (Some(s.name), here)
        }
        Ok(None) => (None, false),
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: the writer's seat not read; no note");
            (None, false)
        }
    }
}

/// The step a 不對 asks for: the task from the cell it is in (its last step move: the review
/// step it waits in, `review_other` or `lookback`) back to `code`, worked by the writer
/// (`seat:<id>`; empty when none is named). No step yet: from nowhere, and none is moved.
fn step_back(db: &FlowDb, b: &SendBackRow) -> Step {
    let from = match db.last_step(&b.item) {
        Ok(last) => last.map(|s| s.to_cell),
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: the task's cell not read");
            None
        }
    };
    let who = match &b.writer {
        Some(w) => format!("seat:{w}"),
        None => String::new(),
    };
    Step {
        item: b.item.clone(),
        who,
        from: from.unwrap_or_default(),
        to: crate::dev_flow_steps::CODE.to_owned(),
    }
}

/// The step back written by the step machine; not there, or the task not in a review step
/// (held for space, say), it is only logged: the 不對 stands and the page shows it.
fn moved_back(steps: &Steps, step: &Step) {
    match steps.step_back(step) {
        Ok(true) => {}
        Ok(false) => tracing::info!(item = %step.item, from = %step.from,
            "dev-flow: 不對; the task is not in a review step, no step back"),
        Err(e) => tracing::warn!(error = %e, "dev-flow: 不對; the step back not written"),
    }
}

/// The note a 不對 gives its writer in the flow's own voice, when the writer was there: ids and
/// line numbers only, each checked again before it goes in the system's voice (R32; the person's
/// words are not in it). Another shape: no note (R25).
fn sendback_note(b: &SendBackRow) -> Option<Note> {
    let seat = b.writer.as_deref()?;
    if !b.told {
        return None;
    }
    let ids = seat_ok(seat) && id_ok(&b.item) && id_ok(&b.done_ticket) && id_ok(&b.id);
    let numbers = !b.lines.is_empty() && b.lines.iter().all(|n| *n >= 1);
    if !(ids && numbers) {
        tracing::warn!(item = %b.item, "dev-flow: a 不對's ids are not the note's shape");
        return None;
    }
    let lines = b
        .lines
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join("、");
    let (item, done, id) = (&b.item, &b.done_ticket, &b.id);
    let head = format!("驗收不對,退回寫程式:{item} 任務,完成單 {done}");
    Some(Note {
        seat: seat.to_owned(),
        text: format!("{head},怎麼試第 {lines} 條沒過,退回單 {id}"),
        key: format!("{SENDBACK_KEY_PREFIX}{id}"),
    })
}

/// 不對 written with its row while `done_id` is still the latest done ticket; then its two
/// events, the step back (with its own event), and the note left for [`page_act`] to send.
fn send_back_answer(
    cx: &Cx<'_>,
    db: &FlowDb,
    item: &ItemRow,
    done_id: String,
    t: NewTicket,
    failed: Failed,
    key: ReqKey,
) -> Said {
    let writer = db.writer(&item.id).map_err(read_failed)?;
    let (writer_name, told) = match writer.as_deref() {
        Some(w) => writer_seen(cx.store, w),
        None => (None, false),
    };
    let back = NewSendBack {
        lines: failed.lines,
        saw: failed.saw,
        writer,
        writer_name,
        told,
    };
    let w = db
        .send_back(t, done_id, back, key, kept, sent_done)
        .map_err(read_failed)?;
    if let Wrote::New(s) = &w {
        journal_new(db, cx.store, FlowTable::Tickets, &s.ticket.id);
        journal_new(db, cx.store, FlowTable::SendBacks, &s.back.id);
        let step = step_back(db, &s.back);
        tracing::info!(item = %step.item, from = %step.from, to = %step.to,
            "dev-flow: 不對; the task is asked back to 寫程式");
        match &cx.steps {
            Some(steps) => moved_back(steps, &step),
            None => tracing::warn!(item = %step.item, "dev-flow: 不對; no step machine, no step"),
        }
        *cx.tell.borrow_mut() = sendback_note(&s.back);
    }
    wrote(w, |s| sent_json(&s))
}

/// The 202 of a verdict 對 asked: the ticket, the 8 characters the window shows, and the event
/// the page waits for before it sends again (`owner.answer`; never a poll, 做法 r3 §2A L2).
fn asked_body(ticket: &str, ask: &Ask, done_sha: &str) -> Value {
    let words = crate::owner_ok::plain_words(ask.operation, &ask.params)
        .unwrap_or_else(|| crate::owner_ok::action_words(ask.operation).to_owned());
    json!({
        "done": false,
        "ticket": ticket,
        "reason": "owner_check_pending",
        "sha8": done_sha.get(..8),
        "words": words,
        "object": ask.resource,
        "wait_event": crate::owner_ok::OWNER_ANSWER,
    })
}

/// The answer of a window's end other than approved.
fn window_answer(said: &WindowSaid, ask: &Ask, done_sha: &str) -> (StatusCode, Value) {
    let refused = |status: StatusCode, code: &str, message: &str| {
        (status, json!({ "code": code, "message": message }))
    };
    match said {
        WindowSaid::Asked(t) => (StatusCode::ACCEPTED, asked_body(t, ask, done_sha)),
        WindowSaid::Pending(t) => (StatusCode::ACCEPTED, asked_body(t, ask, done_sha)),
        WindowSaid::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["code"] = json!(why);
            (StatusCode::FORBIDDEN, v)
        }
        WindowSaid::Denied => refused(
            StatusCode::FORBIDDEN,
            "denied",
            "the owner said no; nothing changed",
        ),
        WindowSaid::Expired => refused(
            StatusCode::FORBIDDEN,
            "expired",
            "the ticket is out of time or not this page's; press again",
        ),
        WindowSaid::ContentChanged => refusal_of(&FlowRefused::DoneChanged),
        WindowSaid::Approved => refused(StatusCode::OK, "approved", "approved"),
    }
}

/// The verdict 對 or 不對.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail,
}

fn accept_answer(cx: &Cx<'_>, who: &PageWho, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: AcceptBody = parse(body, ACCEPT_TAKES)?;
    check_idem(&b.idem_key)?;
    let verdict = match b.verdict.as_str() {
        VERDICT_OK => Verdict::Pass,
        VERDICT_NOT_OK => Verdict::Fail,
        _ => return Err(bad("verdict", "verdict is ok or not_ok")),
    };
    let ticket_bad = matches!(&b.ticket, Some(t) if !crate::owner_ok::ticket_ok(t));
    if !id_ok(&b.item) || ticket_bad {
        return Err(bad("invalid_request", "item is an id, ticket a ticket"));
    }
    // 甲段其餘 §E: 不對 names the lines that failed and what was seen; 對 names neither
    let failed = match verdict {
        Verdict::Fail => Some(failed_of(b.lines, b.saw)?),
        Verdict::Pass => {
            if b.lines.is_some() || b.saw.is_some() {
                return Err(bad(
                    "invalid_request",
                    "lines and saw go with the verdict not_ok only",
                ));
            }
            None
        }
    };
    let key = key_of(&who.key, b.idem_key, accept_sha(body), &fresh.now);
    // the same key answered before: that answer, and no window (a 202 is never kept)
    if let Some((sha, first)) = db.request(&key.who, &key.req_key).map_err(read_failed)? {
        if sha == key.body_sha {
            return replayed(&first);
        }
        return Err(idem_conflict());
    }
    let item = item_of(&db, &b.item)?;
    let Some(done) = db.latest_done(&item.id).map_err(read_failed)? else {
        let (status, v) = refusal_of(&FlowRefused::NoDoneTicket);
        return Ok(with_request_id(status, v));
    };
    let done_sha = sha256_hex(&done.body);
    let mut t = NewTicket {
        id: fresh.id,
        item: item.id.clone(),
        kind: TicketKind::Verdict,
        body: String::new(),
        at: fresh.now.clone(),
    };
    if let Some(failed) = failed {
        if b.ticket.is_some() {
            return Err(bad("ticket", "a ticket goes with the verdict ok only"));
        }
        t.body = json!({
            "verdict": VERDICT_NOT_OK,
            "done_ticket": done.id,
            "lines": failed.lines,
        })
        .to_string();
        return send_back_answer(cx, &db, &item, done.id, t, failed, key);
    }
    let project = db
        .project(&item.project)
        .map_err(read_failed)?
        .map(|p| p.name)
        .unwrap_or_default();
    let ask = accept_ask(&project, &item, &done.id, &done_sha, &who.by);
    let said = window_said(cx.window, b.ticket.as_deref(), &ask);
    if said == WindowSaid::Approved {
        t.body = json!({
            "verdict": VERDICT_OK,
            "done_ticket": done.id,
            "done_ticket_sha256": done_sha,
        })
        .to_string();
        return write_verdict(&db, cx.store, t, done.id, key);
    }
    let (status, v) = window_answer(&said, &ask, &done_sha);
    if window_kept(&said) == KeptUnderKey::Yes {
        let w = db
            .keep_answer(key, kept_text(status, &v))
            .map_err(read_failed)?;
        if let Wrote::Replayed(first) = w {
            return replayed(&first);
        }
    }
    Ok(with_request_id(status, v))
}

// ---- 3.3.5 加一個任務,同意才排進去 ----

/// `dev_flow_task_propose`'s body: `parent` (a small item) for a new proposal, or `proposal`
/// and the `rev` read to change its words.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeBody {
    #[serde(rename = "type")]
    _kind: String,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    proposal: Option<String>,
    #[serde(default)]
    rev: Option<i64>,
    name: String,
    how_to_test: String,
    idem_key: String,
}

/// `dev_flow_task_estimate`'s body: the minutes for the proposal at `proposal_rev`, and why.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EstimateBody {
    #[serde(rename = "type")]
    _kind: String,
    proposal: String,
    proposal_rev: i64,
    minutes: i64,
    why: String,
    idem_key: String,
}

/// `dev_flow_task_accept`'s body: the proposal at the `rev` the page shows; `ticket` on the
/// resend after the owner's window. No estimate or minutes from the page: aibd reads them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskAcceptBody {
    #[serde(rename = "type")]
    _kind: String,
    proposal: String,
    rev: i64,
    #[serde(default)]
    ticket: Option<String>,
    idem_key: String,
}

const PROPOSE_TAKES: &str = "type, parent, proposal, rev, name, how_to_test, idem_key";
const ESTIMATE_TAKES: &str = "type, proposal, proposal_rev, minutes, why, idem_key";
const TASK_ACCEPT_TAKES: &str = "type, proposal, rev, ticket, idem_key";

/// An estimate's reason: 1-[`WHY_MAX`] characters on one line, trimmed, no control or
/// direction character. It is an AI's text: the page shows it as plain text only.
fn why_ok(s: &str) -> bool {
    let n = s.chars().count();
    let odd = |c: char| aib_plugin::info::is_direction_control(c) || c.is_control();
    (1..=WHY_MAX).contains(&n) && s.trim() == s && !s.chars().any(odd)
}

fn estimate_json(e: &EstimateRow) -> Value {
    json!({
        "id": e.id,
        "proposal_rev": e.proposal_rev,
        "minutes": e.minutes,
        "why": e.why,
        "who": e.who,
        "at": e.at,
    })
}

/// A proposal as the page reads it: `estimate` only when there is one (it counts when
/// `estimated`), `item` only once it is accepted.
pub(crate) fn proposal_json(q: &ProposalRow) -> Value {
    let mut v = json!({
        "id": q.id,
        "rev": q.rev,
        "project": q.project,
        "parent": q.parent,
        "name": q.name,
        "how_to_test": q.how_to_test,
        "at": q.at,
        "estimated": q.estimated(),
    });
    if let Some(e) = &q.estimate {
        v["estimate"] = estimate_json(e);
    }
    if let Some(item) = &q.accepted {
        v["item"] = json!(item);
    }
    v
}

fn proposal_done(row: &ProposalRow) -> String {
    kept_text(StatusCode::OK, &json!({ "proposal": proposal_json(row) }))
}

fn estimate_done(row: &EstimateRow) -> String {
    kept_text(StatusCode::OK, &json!({ "estimate": estimate_json(row) }))
}

/// The flow's note asking the seat that writes the small item for an estimate of one rev: the
/// ids, the act to answer with, and the proposal's name and 怎麼試 (the person's words for the
/// AI, as a step's 怎麼試 lines are; never another seat's). No seat named to write it, or ids not
/// of their shape: no note (R25); the page says nobody estimates yet.
fn estimate_note(db: &FlowDb, q: &ProposalRow) -> Option<Note> {
    let seat = match db.writer(&q.parent) {
        Ok(s) => s?,
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: the small item's writer not read");
            return None;
        }
    };
    if !(seat_ok(&seat) && id_ok(&q.id) && id_ok(&q.parent)) {
        return None;
    }
    let mut text = format!(
        "請估時間:小項目 {} 加了一個任務(提案 {} 第 {} 版)。\n名稱:{}\n怎麼試:",
        q.parent, q.id, q.rev, q.name
    );
    let lines = aib_store::flow::test_lines(&q.how_to_test);
    for (n, line) in lines.iter().enumerate() {
        text.push_str(&format!("\n{}. {line}", n + 1));
    }
    text.push_str(&format!(
        "\n估好用 {TASK_ESTIMATE} 回 proposal {}、proposal_rev {}、minutes、why",
        q.id, q.rev
    ));
    Some(Note {
        seat,
        text,
        key: format!("{ESTIMATE_KEY_PREFIX}{}:{}", q.id, q.rev),
    })
}

/// 加一個任務: a new proposal under a small item, or its words changed at its rev (an estimate
/// of the old words no longer counts). Either way the seat that writes the small item is asked
/// for an estimate of the rev written ([`estimate_note`], sent once the answer is made). Nothing
/// goes into `items` here.
fn propose_answer(cx: &Cx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ProposeBody = parse(body, PROPOSE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !name_ok(&b.name) {
        return Err(bad(
            "name",
            "name is 1-200 characters, trimmed, no control characters",
        ));
    }
    if !how_to_test_ok(&b.how_to_test) {
        return Err(bad("how_to_test", "how_to_test is 1-4000 characters"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = match (b.parent, b.proposal, b.rev) {
        (Some(parent), None, None) if id_ok(&parent) => {
            let p = NewProposal {
                id: fresh.id,
                parent,
                name: b.name,
                how_to_test: b.how_to_test,
                who: who.to_owned(),
            };
            db.propose(p, key, kept, proposal_done)
        }
        (None, Some(id), Some(rev)) if id_ok(&id) => {
            let e = ProposalEdit {
                id,
                rev,
                name: b.name,
                how_to_test: b.how_to_test,
                who: who.to_owned(),
            };
            db.edit_proposal(e, key, kept, proposal_done)
        }
        _ => {
            return Err(bad(
                "invalid_request",
                "parent for a new proposal, or proposal and rev to change one",
            ))
        }
    };
    let w = w.map_err(read_failed)?;
    if let Wrote::New(q) = &w {
        *cx.tell.borrow_mut() = estimate_note(&db, q);
        let ev = proposal_event((PROPOSAL_PUT, PUT_EVENT_PREFIX), q, None, &q.at);
        tell_page(cx.store, ev);
    }
    wrote(w, |q| json!({ "proposal": proposal_json(&q) }))
}

/// A seat's estimate (its token's seat, never the body's): only a seat named to write the small
/// item the proposal is under, only for the rev it has now (the file checks both).
fn estimate_answer(cx: &Cx<'_>, seat: &str, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: EstimateBody = parse(body, ESTIMATE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.proposal) {
        return Err(bad("invalid_request", "proposal is an id"));
    }
    if !est_ok(b.minutes) {
        return Err(bad("minutes", "minutes is 1-10000"));
    }
    if !why_ok(&b.why) {
        return Err(bad("why", "why is 1-500 characters on one line"));
    }
    let e = NewEstimate {
        id: fresh.id,
        proposal: b.proposal,
        proposal_rev: b.proposal_rev,
        minutes: b.minutes,
        why: b.why,
        who: seat.to_owned(),
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db
        .estimate(e, key, kept, estimate_done)
        .map_err(read_failed)?;
    if let Wrote::New(e) = &w {
        estimated_told(&db, cx.store, e);
    }
    wrote(w, |e| json!({ "estimate": estimate_json(&e) }))
}

/// 18992 r1 L1: the page hears of a proposal put or estimated, on its project's aggregate, so
/// 同意 lights without a read of its own (R13). Ids, the rev and the time only (R32): never the
/// name, the 怎麼試 or the AI's reason. The event's id is fixed: written once.
fn proposal_event(
    (kind, prefix): (&str, &str),
    q: &ProposalRow,
    estimate: Option<&EstimateRow>,
    at: &str,
) -> NewEvent {
    let (rev, of) = match estimate {
        Some(e) => (e.proposal_rev, e.id.clone()),
        None => (q.rev, format!("{}:{}", q.id, q.rev)),
    };
    let mut payload = json!({ "project_id": q.project, "proposal_id": q.id, "rev": rev, "at": at });
    if let Some(e) = estimate {
        payload["estimate_id"] = json!(e.id);
    }
    NewEvent {
        event_id: format!("{prefix}{of}"),
        aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
        aggregate_id: crate::dev_flow::aggregate_of(&q.project),
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload,
    }
}

/// The event written; not written, the log says so and the page reads on its next event.
fn tell_page(store: &Store, ev: NewEvent) {
    match store.append_next(ev) {
        Ok(_) => {}
        Err(e) if e.is_event_id_taken() => {}
        Err(e) => tracing::warn!(error = %e, "dev-flow: a proposal's event not written"),
    }
}

/// An estimate's event, on the project its proposal is in.
fn estimated_told(db: &FlowDb, store: &Store, e: &EstimateRow) {
    match db.proposal(&e.proposal) {
        Ok(Some(q)) => {
            let kind = (PROPOSAL_ESTIMATED, ESTIMATED_EVENT_PREFIX);
            tell_page(store, proposal_event(kind, &q, Some(e), &e.at));
        }
        Ok(None) => {}
        Err(err) => tracing::warn!(error = %err, "dev-flow: an estimate's proposal not read"),
    }
}

/// Why an accept is answered before any window: accepted already, another rev, or no estimate
/// of the words it has now (3.3.5 L5). The file checks the same again when it writes.
fn accept_early(q: &ProposalRow, rev: i64) -> Option<FlowRefused> {
    if q.accepted.is_some() {
        return Some(FlowRefused::AlreadyAccepted);
    }
    if q.rev != rev {
        return Some(FlowRefused::Stale(q.rev));
    }
    if !q.estimated() {
        return Some(FlowRefused::NotEstimated);
    }
    None
}

/// What the owner approves for an accept, made by aibd from the file on every send: the
/// proposal, its rev and the estimate shown. Changed words or a later estimate make another ask
/// (`content_changed`). The window shows the fixed words and the minutes before the name.
fn task_accept_ask(q: &ProposalRow, e: &EstimateRow, by: &str) -> Ask {
    let p = json!({
        "proposal": q.id,
        "rev": q.rev,
        "estimate": e.id,
        "minutes": e.minutes,
    });
    let minutes = format!("{} 分鐘", e.minutes);
    let fixed = [TASK_ACCEPT_WORDS, minutes.as_str()];
    let name = crate::owner_ok::object_shown(&q.name);
    Ask {
        category: Category::ProjectRuling,
        operation: OP_TASK_ACCEPT,
        resource: crate::owner_ok::fixed_then_cut(&fixed, &name, NAMES_SHOWN),
        params: serde_json::to_vec(&p).unwrap_or_default(),
        by: by.to_owned(),
    }
}

/// 同意,排進去 (R24): the owner's window first, as the verdict 對; approved for this very
/// proposal, rev and estimate, the task is written to `items`. The first send is 202 with a
/// ticket and is kept nowhere; no window on this machine is 403 and nothing is written.
fn task_accept_answer(cx: &Cx<'_>, who: &PageWho, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: TaskAcceptBody = parse(body, TASK_ACCEPT_TAKES)?;
    check_idem(&b.idem_key)?;
    let ticket_bad = matches!(&b.ticket, Some(t) if !crate::owner_ok::ticket_ok(t));
    if !id_ok(&b.proposal) || ticket_bad {
        return Err(bad("invalid_request", "proposal is an id, ticket a ticket"));
    }
    let key = key_of(&who.key, b.idem_key, accept_sha(body), &fresh.now);
    if let Some((sha, first)) = db.request(&key.who, &key.req_key).map_err(read_failed)? {
        if sha == key.body_sha {
            return replayed(&first);
        }
        return Err(idem_conflict());
    }
    let Some(q) = db.proposal(&b.proposal).map_err(read_failed)? else {
        let (status, v) = refusal_of(&FlowRefused::ProposalMissing);
        return Ok(with_request_id(status, v));
    };
    if let Some(r) = accept_early(&q, b.rev) {
        let (status, v) = refusal_of(&r);
        return Ok(with_request_id(status, v));
    }
    let Some(e) = q.estimate.as_ref() else {
        return Err(not_finished());
    };
    let ask = task_accept_ask(&q, e, &who.by);
    let said = window_said(cx.window, b.ticket.as_deref(), &ask);
    if matches!(said, WindowSaid::Approved) {
        let a = ProposalAccept {
            proposal: q.id.clone(),
            rev: q.rev,
            estimate: e.id.clone(),
        };
        let w = db
            .accept_proposal(a, key, kept, item_done)
            .map_err(read_failed)?;
        return wrote(w, |row| json!({ "item": item_json(&row) }));
    }
    let (status, mut v) = match &said {
        WindowSaid::ContentChanged => (
            StatusCode::CONFLICT,
            json!({
                "code": "content_changed",
                "message": "the proposal or its estimate changed after the window; press again",
            }),
        ),
        _ => window_answer(&said, &ask, ""),
    };
    if let Some(o) = v.as_object_mut() {
        o.remove("sha8");
    }
    Ok(with_request_id(status, v))
}

/// A page act of AI Dev Flow but the project's own.
pub(crate) fn page_answer(
    act: FlowAct,
    cx: &Cx<'_>,
    who: &PageWho,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        FlowAct::ProjectCreate => Err(bad(
            "invalid_request",
            "dev_flow_project_create is answered by its own arm",
        )),
        FlowAct::ItemAdd => add_answer(cx, &who.key, body, fresh),
        FlowAct::ItemEdit => edit_answer(cx, &who.key, body, fresh),
        FlowAct::TicketFile => file_answer(cx, Filer::Person, &who.key, body, fresh),
        FlowAct::ItemAssign => assign_answer(cx, &who.key, body, fresh),
        FlowAct::Accept => accept_answer(cx, who, body, fresh),
        FlowAct::ItemMove => move_answer(cx, &who.key, body, fresh),
        FlowAct::ItemSkip => skip_answer(cx, &who.key, body, fresh),
        FlowAct::ItemRecheck => recheck_answer(cx, &who.key, body, fresh),
        FlowAct::MergeBack => Err(bad(
            "invalid_request",
            "dev_flow_merge_back is answered by its own arm",
        )),
        FlowAct::TaskPropose => propose_answer(cx, &who.key, body, fresh),
        FlowAct::TaskEstimate => Err(Refused::new(
            StatusCode::FORBIDDEN,
            "seat_only",
            "an estimate is the seat's that writes the small item",
        )),
        FlowAct::TaskAccept => task_accept_answer(cx, who, body, fresh),
    }
}

/// The prefix of the row an act makes.
fn id_prefix(act: FlowAct) -> &'static str {
    match act {
        FlowAct::ProjectCreate => crate::dev_flow::PROJECT_ID_PREFIX,
        FlowAct::ItemAdd => ITEM_ID_PREFIX,
        FlowAct::ItemEdit => ITEM_ID_PREFIX,
        FlowAct::TicketFile => TICKET_ID_PREFIX,
        FlowAct::ItemAssign => ROLE_ID_PREFIX,
        FlowAct::Accept => TICKET_ID_PREFIX,
        FlowAct::ItemMove => ITEM_ID_PREFIX,
        FlowAct::ItemSkip => ITEM_ID_PREFIX,
        FlowAct::ItemRecheck => ITEM_ID_PREFIX,
        FlowAct::MergeBack => ITEM_ID_PREFIX,
        FlowAct::TaskPropose => PROPOSAL_ID_PREFIX,
        FlowAct::TaskEstimate => ESTIMATE_ID_PREFIX,
        FlowAct::TaskAccept => ITEM_ID_PREFIX,
    }
}

/// A page's AI Dev Flow act (seat_input let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let by = format!(
        "page:{}",
        page.digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let Some(key) = crate::contacts_api::page_key(&Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = FlowAct::of(&body) else {
        return bad("invalid_request", "not an AI Dev Flow act").into_response();
    };
    if act == FlowAct::MergeBack {
        return merge_act(st, body).await;
    }
    let Ok(id) = crate::sessions::new_id(id_prefix(act)) else {
        return not_finished().into_response();
    };
    let who = PageWho { key, by };
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let tell = RefCell::new(None);
        let answer = {
            let cx = Cx {
                on: plugin_on(),
                opened: opened(),
                store: &store,
                window: &AibdWindow,
                tell: &tell,
                steps: crate::dev_flow_steps::steps(),
            };
            let fresh = Fresh {
                id,
                now: crate::sessions::now_rfc3339(),
            };
            page_answer(act, &cx, &who, &body, fresh)
        };
        (answer, tell.into_inner())
    })
    .await;
    let (answer, note) = got.unwrap_or_else(|_| (Err(not_finished()), None));
    if let Some(n) = note {
        tell_writer(&st, &n).await;
    }
    said(answer)
}

/// 不對's note to the writer, once under its key, in the flow's own voice (甲段其餘 §E). Not sent
/// is logged: the 不對 is written all the same, and the step back's words name its lines.
async fn tell_writer(st: &AppState, n: &Note) {
    match crate::seat_send::flow_send(st, &n.seat, &n.text, &n.key).await {
        Ok(s) => tracing::info!(seat = %n.seat, state = %s.state, again = s.again,
            "dev-flow: the writer has the flow's 不對 note"),
        Err(code) => tracing::warn!(seat = %n.seat, code, "dev-flow: the 不對 note not sent"),
    }
}

/// A seat token's act, the seat as the token says: [`who_may`] first, then the ticket filed
/// on an item the seat is named on.
pub(crate) fn seat_answer(cx: &Cx<'_>, seat: &str, body: &Value, fresh: Fresh) -> Said {
    if let Some(r) = seat_refusal(body) {
        return Err(r);
    }
    let who = format!("seat:{seat}");
    // 3.3.5: the one act of a seat's but its tickets
    if FlowAct::of(body) == Some(FlowAct::TaskEstimate) {
        return estimate_answer(cx, seat, &who, body, fresh);
    }
    file_answer(cx, Filer::Seat(seat.to_owned()), &who, body, fresh)
}

/// A seat token's AI Dev Flow act (seat_input: after the host and site seats' closed lists).
pub async fn seat_act(st: AppState, seat: String, body: Value) -> Response {
    if let Some(r) = seat_refusal(&body) {
        return r.into_response();
    }
    let prefix = FlowAct::of(&body).map_or(TICKET_ID_PREFIX, id_prefix);
    let Ok(id) = crate::sessions::new_id(prefix) else {
        return not_finished().into_response();
    };
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        // a seat sends no verdict: nothing here moves a step or leaves a note
        let tell = RefCell::new(None);
        let cx = Cx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            window: &AibdWindow,
            tell: &tell,
            steps: crate::dev_flow_steps::steps(),
        };
        let fresh = Fresh {
            id,
            now: crate::sessions::now_rfc3339(),
        };
        seat_answer(&cx, &seat, &body, fresh)
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_resume::{first_action, plan_at_start, plan_called_back, Act, Marks};
    use crate::dev_flow_steps::stand::{Notes, Repo, HEAD_1, HEAD_2};
    use crate::dev_flow_time::{Keeper, Wall};
    use crate::owner_ok::{Owner, WindowGate};
    use aib_core::flowrec::event::{PROJECT_CREATED, SENT_BACK, STEP_MOVED, TICKET_FILED};
    use aib_core::ports::BootClock;
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Mutex;

    const AT: &str = "2026-12-11T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const BY: &str = "page:0011223344556677";
    const PROJECT_NAME: &str = "Kiwi Orchard";
    const ITEM_NAME: &str = "Pear Basket";
    const DONE_TEXT: &str = "done: the basket holds three pears";
    /// What the person saw on a 不對 (their own words: never in an event or the note).
    const SAW: &str = "the basket fell over at the second pear";
    const A: &str = "seat_a1";
    const B: &str = "seat_b1";
    const C: &str = "seat_c1";
    const D: &str = "seat_d1";

    /// The stand-in window (R27): answers from its list (a yes when it is empty) and keeps
    /// what it showed.
    struct Says {
        answers: Mutex<Vec<Result<(), &'static str>>>,
        shown: Mutex<Vec<String>>,
    }

    impl crate::touch::Presence for Says {
        fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.shown.lock().expect("shown").push(reason.to_owned());
            let mut a = self.answers.lock().expect("answers");
            if a.is_empty() {
                Ok(())
            } else {
                a.remove(0)
            }
        }
    }

    /// A gate busy for its first `busy` windows, then open.
    struct Gate {
        busy: AtomicUsize,
    }

    impl WindowGate for Gate {
        fn open(&self) -> Result<(), &'static str> {
            let left = self.busy.load(Ordering::SeqCst);
            if left == 0 {
                return Ok(());
            }
            self.busy.store(left - 1, Ordering::SeqCst);
            Err("pair_touch_busy")
        }

        fn closed(&self, _yes: bool) {}
    }

    /// owner_ok's own Owner with the stand-in window, its window run inline.
    struct Stand(Arc<Owner>);

    impl OwnerWindow for Stand {
        fn ask(&self, ask: &Ask) -> Asked {
            self.0.ask(ask, |f| f())
        }

        fn state(&self, ticket: &str, by: &str) -> State {
            self.0.state(ticket, by)
        }

        fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
            self.0.approved_for(ticket, ask)
        }
    }

    /// A machine with no window (Linux, the switch off).
    struct NoWindow;

    impl OwnerWindow for NoWindow {
        fn ask(&self, _ask: &Ask) -> Asked {
            Asked::Unavailable(crate::owner_ok::UNAVAILABLE)
        }

        fn state(&self, _ticket: &str, _by: &str) -> State {
            State::Unavailable(crate::owner_ok::UNAVAILABLE)
        }

        fn approved_for(&self, _ticket: &str, _ask: &Ask) -> bool {
            false
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        stand: Stand,
        /// The seats' repository and the flow's notes, as the step machine sees them (3.1).
        repo: Arc<Repo>,
        notes: Arc<Notes>,
        steps: Arc<Steps>,
        says: Arc<Says>,
        tell: RefCell<Option<Note>>,
        n: AtomicUsize,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        here_with(Vec::new(), 0)
    }

    fn here_with(answers: Vec<Result<(), &'static str>>, busy: usize) -> Here {
        here_on(answers, busy, None).0
    }

    /// [`here`] with a time keeper on the hand clocks (7.1.2 4, R27): the step machine writes
    /// the spans its moves end and begin, as aibd's does; the keeper joined at start.
    fn here_timed() -> (Here, Arc<Hands>, Arc<Keeper>) {
        let hands = Arc::new(Hands {
            wall: AtomicI64::new(T0),
            boot: AtomicU64::new(BOOT_0),
            passed: AtomicU64::new(0),
        });
        let (h, k) = here_on(Vec::new(), 0, Some(&hands));
        (h, hands, k.expect("reason: no_keeper"))
    }

    fn here_on(
        answers: Vec<Result<(), &'static str>>,
        busy: usize,
        hands: Option<&Arc<Hands>>,
    ) -> (Here, Option<Arc<Keeper>>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let repo = Arc::new(Repo::new());
        let notes = Arc::new(Notes::default());
        let keeper = hands.map(|hands| started(hands, &db));
        let steps = Steps::new(crate::dev_flow_steps::Parts {
            db: db.clone(),
            store: store.clone(),
            keeper: keeper.clone(),
            resource: None,
            inspect: repo.clone(),
            call: notes.clone(),
        });
        let says = Arc::new(Says {
            answers: Mutex::new(answers),
            shown: Mutex::default(),
        });
        let gate = Arc::new(Gate {
            busy: AtomicUsize::new(busy),
        });
        let owner = Owner::new(says.clone(), gate, crate::owner_ok::unix_now).dry_by(|| false);
        for s in [A, B, C, D] {
            seat_in(&store, s);
        }
        let h = Here {
            db,
            store,
            stand: Stand(Arc::new(owner)),
            repo,
            notes,
            steps,
            says,
            tell: RefCell::new(None),
            n: AtomicUsize::new(0),
            _dir: dir,
        };
        (h, keeper)
    }

    /// 2026-12-11T09:00:00.000Z, as `AT`.
    const T0: i64 = 1_796_979_600_000;
    const BOOT_0: u64 = 1_000_000;

    /// The two clocks, moved by hand (R27), as dev_flow_resume's tests have them.
    struct Hands {
        wall: AtomicI64,
        boot: AtomicU64,
        /// The time that passed (what the spans' lengths must add up to).
        passed: AtomicU64,
    }

    impl Hands {
        fn pass(&self, ms: u64) {
            let by = i64::try_from(ms).expect("ms");
            self.wall.fetch_add(by, Ordering::SeqCst);
            self.boot.fetch_add(ms, Ordering::SeqCst);
            self.passed.fetch_add(ms, Ordering::SeqCst);
        }

        fn passed(&self) -> i64 {
            i64::try_from(self.passed.load(Ordering::SeqCst)).expect("passed")
        }
    }

    struct FakeBoot(Arc<Hands>);

    impl BootClock for FakeBoot {
        fn boot_ms(&self) -> Option<u64> {
            Some(self.0.boot.load(Ordering::SeqCst))
        }
    }

    /// The wall clock of the hands, written as the spans and the events write a time.
    fn wall_at(hands: &Hands) -> String {
        let ms = hands.wall.load(Ordering::SeqCst);
        aib_core::flowrec::utc_ms(ms).expect("reason: wall_not_written")
    }

    /// An aibd run's keeper on the hand clocks, no timer thread, joined as `install` joins it.
    fn started(hands: &Arc<Hands>, db: &Arc<FlowDb>) -> Arc<Keeper> {
        let h = Arc::clone(hands);
        let wall: Wall = Arc::new(move || h.wall.load(Ordering::SeqCst));
        let boot = Arc::new(FakeBoot(Arc::clone(hands)));
        let k = Keeper::new(Arc::clone(db), boot, wall, false);
        assert!(
            k.start_join(true).is_ok(),
            "reason: spans_not_joined_at_start"
        );
        k
    }

    impl Here {
        fn cx(&self, on: bool) -> Cx<'_> {
            Cx {
                on,
                opened: Ok(self.db.clone()),
                store: &self.store,
                window: &self.stand,
                tell: &self.tell,
                steps: Some(self.steps.clone()),
            }
        }

        fn fresh(&self) -> Fresh {
            self.fresh_as("dfx_")
        }

        /// A new id with the prefix aibd gives the act's row (the flow's notes take those only).
        fn fresh_as(&self, prefix: &str) -> Fresh {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            Fresh {
                id: format!("{prefix}{n}"),
                now: AT.to_owned(),
            }
        }

        /// The built-in page's act.
        fn page(&self, body: &Value) -> Said {
            self.page_on(true, body)
        }

        fn page_on(&self, on: bool, body: &Value) -> Said {
            let who = PageWho {
                key: PAGE.to_owned(),
                by: BY.to_owned(),
            };
            let act = FlowAct::of(body).expect("reason: not_a_flow_act");
            page_answer(act, &self.cx(on), &who, body, self.fresh_as(id_prefix(act)))
        }

        /// A seat token's act.
        fn seat(&self, seat: &str, body: &Value) -> Said {
            seat_answer(&self.cx(true), seat, body, self.fresh_as(TICKET_ID_PREFIX))
        }

        fn project(&self) -> String {
            let b = json!({
                "type": crate::dev_flow::CREATE,
                "name": PROJECT_NAME,
                "idem_key": "p",
            });
            let v = crate::dev_flow::create_answer(
                true,
                Ok(self.db.clone()),
                &self.store,
                PAGE,
                &b,
                "dfp_1".to_owned(),
                AT.to_owned(),
            )
            .expect("create");
            text(&v["project"]["id"])
        }

        /// A project with one item; `write` writes it, `review` review it.
        fn item(&self, write: &[&str], review: &[&str]) -> String {
            let p = self.project();
            let v = ok(self.page(&add(&p, ITEM_NAME, "i")));
            let item = text(&v["item"]["id"]);
            for s in write {
                ok(self.page(&assign(&item, "write", s, &format!("w-{s}"))));
            }
            for s in review {
                ok(self.page(&assign(&item, "review", s, &format!("r-{s}"))));
            }
            item
        }

        /// An item `A` writes and `B` reviews, with `A`'s claim and done tickets.
        fn done_item(&self) -> String {
            let item = self.item(&[A], &[B]);
            ok(self.seat(A, &file(&item, "claim", "mine", "c0")));
            ok(self.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
            item
        }

        /// Another item of the project, `write` writing it and `review` reviewing it.
        fn another(&self, name: &str, write: &[&str], review: &[&str]) -> String {
            let p = self.project();
            let k = name.replace(' ', "-");
            let v = ok(self.page(&add(&p, name, &format!("i-{k}"))));
            let item = text(&v["item"]["id"]);
            for s in write {
                ok(self.page(&assign(&item, "write", s, &format!("w-{k}-{s}"))));
            }
            for s in review {
                ok(self.page(&assign(&item, "review", s, &format!("r-{k}-{s}"))));
            }
            item
        }

        /// The cell the item's last step put it in.
        fn cell(&self, item: &str) -> Option<String> {
            let last = self.db.last_step(item).expect("step");
            last.map(|s| s.to_cell)
        }

        fn verdicts(&self, item: &str) -> usize {
            let all = self.db.tickets_of(item).expect("tickets");
            all.iter().filter(|t| t.kind == "verdict").count()
        }

        fn shown(&self) -> Vec<String> {
            self.says.shown.lock().expect("shown").clone()
        }

        /// The item's step moves back to `code` from a review step (a 不對's or a failing
        /// review's), in order.
        fn backs(&self, item: &str) -> Vec<StepRow> {
            let steps = self.db.steps_of(item).expect("steps");
            let from_review = |s: &StepRow| {
                let c = s.from_cell.as_str();
                c == crate::dev_flow_steps::REVIEW || c == crate::dev_flow_steps::LOOKBACK
            };
            steps
                .into_iter()
                .filter(|s| s.to_cell == crate::dev_flow_steps::CODE && from_review(s))
                .collect()
        }

        /// The note a 不對 left for the writer (taken: the next act starts with none).
        fn told(&self) -> Option<Note> {
            self.tell.borrow_mut().take()
        }
    }

    fn text(v: &Value) -> String {
        v.as_str().expect("reason: not_text").to_owned()
    }

    /// A seat in the main database as an open writes it (甲段其餘 §D, R25: a role names one).
    fn seat_in(store: &Store, id: &str) {
        let seat = aib_store::Seat {
            seat_id: id.to_owned(),
            name: id.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let event = aib_store::NewEvent {
            event_id: format!("ev_{id}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: id.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let made = store.create_seat(seat, event, None, 201, json!({}));
        assert!(made.is_ok(), "reason: seat_not_made {id}");
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            Ok((status, v)) => panic!("answered {status} {v}"),
            Err(r) => panic!("refused {} {}", r.code, r.message),
        }
    }

    /// The status and code of an answer.
    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((status, v)) => (*status, text_or_empty(&v["code"])),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn text_or_empty(v: &Value) -> String {
        v.as_str().unwrap_or_default().to_owned()
    }

    fn add(project: &str, name: &str, key: &str) -> Value {
        json!({
            "type": ITEM_ADD,
            "project": project,
            "name": name,
            "how_to_test": "open it",
            "idem_key": key,
        })
    }

    fn edit(item: &str, rev: i64, name: &str, key: &str) -> Value {
        json!({ "type": ITEM_EDIT, "item": item, "rev": rev, "name": name, "idem_key": key })
    }

    /// A ticket's form for an item with one line of 怎麼試 (3.1 §2), `words` in its own box: a
    /// claim's words, a done's what it did, a review's (a pass) what it saw.
    fn form(item: &str, kind: &str, words: &str) -> String {
        let v = match kind {
            "claim" => json!({
                "task": item,
                "words": words,
                "how_to_test": "open it and count",
                "files": ["crates/basket/"],
                "rules": ["R25"],
            }),
            "done" => json!({
                "did": words,
                "lines": [{ "n": 1, "saw": "three pears" }],
                "not_tried": "Windows",
                "ran": "cargo test -p basket",
                "read_only": "the tree",
                "platforms": "macOS",
            }),
            "review" => json!({
                "verdict": "pass",
                "lines": [{ "n": 1, "ok": true, "saw": words }],
                "rules": ["R25"],
                "ran": "cargo test -p basket",
                "read_only": "the tree",
                "platforms": "macOS",
            }),
            other => panic!("reason: no_form_for {other}"),
        };
        v.to_string()
    }

    /// The done ticket's body as filed for `words`.
    fn done_body(words: &str) -> String {
        form("", "done", words)
    }

    fn file(item: &str, kind: &str, words: &str, key: &str) -> Value {
        let body = form(item, kind, words);
        json!({ "type": TICKET_FILE, "item": item, "kind": kind, "body": body, "idem_key": key })
    }

    /// A review that sends line 1 back.
    fn fail(item: &str, key: &str) -> Value {
        let body = json!({
            "verdict": "fail",
            "lines": [{ "n": 1, "ok": false, "saw": "two pears" }],
            "rules": ["R25"],
            "ran": "cargo test -p basket",
            "read_only": "the tree",
            "platforms": "macOS",
        });
        file_form(item, "review", &body, key)
    }

    fn assign(item: &str, role: &str, seat: &str, key: &str) -> Value {
        json!({ "type": ITEM_ASSIGN, "item": item, "role": role, "seat": seat, "idem_key": key })
    }

    /// A verdict; 不對 names line 1 (an item `add` makes has that one line) and what was seen.
    fn accept(item: &str, verdict: &str, key: &str) -> Value {
        let mut b = json!({ "type": ACCEPT, "item": item, "verdict": verdict, "idem_key": key });
        if verdict == VERDICT_NOT_OK {
            b["lines"] = json!([1]);
            b["saw"] = json!(SAW);
        }
        b
    }

    fn not_ok(item: &str, lines: Value, saw: &str, key: &str) -> Value {
        json!({
            "type": ACCEPT,
            "item": item,
            "verdict": VERDICT_NOT_OK,
            "lines": lines,
            "saw": saw,
            "idem_key": key,
        })
    }

    fn with_ticket(body: &Value, ticket: &str) -> Value {
        let mut b = body.clone();
        b["ticket"] = json!(ticket);
        b
    }

    /// The ticket of a 202.
    fn asked(s: Said) -> String {
        match s {
            Ok((StatusCode::ACCEPTED, v)) => text(&v["ticket"]),
            other => panic!("reason: not_asked {:?}", code(&other)),
        }
    }

    fn sha8_of(text: &str) -> String {
        sha256_hex(text)[..8].to_owned()
    }

    /// §5 1: The spec's walk: a project, a claim, a done and a review; one event each, in the
    /// order written, its sequence the main database's and its global_seq rising.
    #[test]
    fn a_project_walks_claim_done_review_with_one_event_each_in_order() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "looks right", "v1")));
        let ev = h
            .store
            .events_of(&crate::dev_flow::aggregate_of("dfp_1"), 0, 50)
            .expect("events");
        let kinds: Vec<&str> = ev.iter().map(|e| e.event_type.as_str()).collect();
        // 3.1: a claim and a done each move the task, one step event after its ticket's
        assert_eq!(
            kinds,
            [
                PROJECT_CREATED,
                TICKET_FILED,
                STEP_MOVED,
                TICKET_FILED,
                STEP_MOVED,
                TICKET_FILED
            ],
            "reason: not_one_event_each"
        );
        let filed: Vec<&str> = ev[1..]
            .iter()
            .filter_map(|e| e.payload["kind"].as_str())
            .collect();
        assert_eq!(filed, ["claim", "done", "review"]);
        let seqs: Vec<i64> = ev.iter().map(|e| e.sequence).collect();
        assert_eq!(
            seqs,
            [1, 2, 3, 4, 5, 6],
            "reason: sequence_not_the_main_databases"
        );
        assert!(
            ev.windows(2).all(|w| w[0].global_seq < w[1].global_seq),
            "reason: global_seq_out_of_order"
        );
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
    }

    /// §5 2: A key an act does not take is 400 `unknown_field` (R29), from the page and a seat.
    #[test]
    fn a_key_no_act_takes_is_unknown_field() {
        let h = here();
        let item = h.done_item();
        let bodies = [
            add("dfp_1", "two", "x1"),
            edit(&item, 1, "n", "x2"),
            file(&item, "claim", "x", "x3"),
            assign(&item, "write", A, "x4"),
            accept(&item, VERDICT_OK, "x5"),
            accept(&item, VERDICT_NOT_OK, "x6"),
        ];
        for b in bodies {
            let mut extra = b.clone();
            extra["extra"] = json!(1);
            let got = code(&h.page(&extra));
            assert_eq!(
                got,
                (StatusCode::BAD_REQUEST, "unknown_field".to_owned()),
                "reason: extra_key_taken {b}"
            );
        }
        let mut seat = file(&item, "claim", "x", "x7");
        seat["extra"] = json!(1);
        assert_eq!(code(&h.seat(A, &seat)).1, "unknown_field");
        assert!(h.shown().is_empty(), "reason: window_asked_for_a_bad_body");
    }

    /// §5 3: The same caller, key and body: one write, the first answer again; another body is
    /// 409 `idem_conflict`. The page's key and a seat's are each their own.
    #[test]
    fn the_same_key_writes_once_and_another_body_is_idem_conflict() {
        let h = here();
        let p = h.project();
        let first = ok(h.page(&add(&p, "one", "k1")));
        let again = ok(h.page(&add(&p, "one", "k1")));
        assert_eq!(again, first, "reason: not_the_first_answer");
        assert!(
            h.db.item("dfi_1").expect("read").is_none(),
            "reason: written_twice"
        );
        let other = h.page(&add(&p, "two", "k1"));
        assert_eq!(
            code(&other),
            (StatusCode::CONFLICT, "idem_conflict".to_owned())
        );
        // the same key from the page and from a seat: two callers, two tickets
        let item = text(&first["item"]["id"]);
        ok(h.page(&assign(&item, "write", A, "w")));
        let by_seat = ok(h.seat(A, &file(&item, "claim", "mine", "same")));
        let by_page = ok(h.page(&file(&item, "claim", "mine", "same")));
        assert_ne!(by_seat["ticket"]["id"], by_page["ticket"]["id"]);
        assert_eq!(by_seat["ticket"]["who"], A);
        assert_eq!(by_page["ticket"]["who"], aib_store::flow::PERSON);
        assert_eq!(h.db.tickets_of(&item).expect("tickets").len(), 2);
    }

    /// §5 4: The plugin off: every read and act is 409 `plugin_off`, nothing written; no
    /// capability.
    #[test]
    fn the_plugin_off_answers_plugin_off_on_every_read_and_act() {
        let h = here();
        let item = h.done_item();
        let reads: [fn(bool, Opened, &str) -> Said; 4] =
            [item_answer, tickets_answer, steps_answer, spans_answer];
        for r in reads {
            let got = code(&r(false, Ok(h.db.clone()), &item));
            assert_eq!(got, (StatusCode::CONFLICT, "plugin_off".to_owned()));
        }
        let acts = [
            add("dfp_1", "two", "o1"),
            edit(&item, 1, "n", "o2"),
            file(&item, "claim", "x", "o3"),
            assign(&item, "write", C, "o4"),
            accept(&item, VERDICT_OK, "o5"),
            accept(&item, VERDICT_NOT_OK, "o6"),
        ];
        let before = h.db.tickets_of(&item).expect("tickets").len();
        for b in &acts {
            let got = code(&h.page_on(false, b));
            assert_eq!(got.1, "plugin_off", "reason: act_while_off {b}");
        }
        let seat = seat_answer(&h.cx(false), A, &acts[2], h.fresh());
        assert_eq!(code(&seat).1, "plugin_off");
        assert_eq!(h.db.tickets_of(&item).expect("tickets").len(), before);
        assert!(h.db.seats(&item, Role::Write).expect("seats") == [A]);
        assert!(h.shown().is_empty(), "reason: window_while_off");
        let mut v = json!({ "capabilities": {} });
        crate::dev_flow::add_capability(&mut v, false);
        assert!(v["capabilities"].get("ai_dev_flow").is_none());
    }

    /// §5 5: A seat files on the items it is named on only, and never reviews a done it filed.
    #[test]
    fn a_seat_files_on_its_own_items_and_never_reviews_its_own_done() {
        let h = here();
        let item = h.item(&[A], &[B]);
        let not_mine = h.seat(B, &file(&item, "claim", "mine", "b1"));
        assert_eq!(
            code(&not_mine),
            (StatusCode::FORBIDDEN, "not_assigned".to_owned())
        );
        ok(h.seat(A, &file(&item, "claim", "mine", "a1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "a2")));
        // A taken off writing and named to review: still not on its own done
        let mut off = assign(&item, "write", A, "off");
        off["cancel"] = json!(true);
        ok(h.page(&off));
        ok(h.page(&assign(&item, "review", A, "ra")));
        let own = h.seat(A, &file(&item, "review", "fine", "a3"));
        assert_eq!(
            code(&own),
            (StatusCode::CONFLICT, "reviewer_is_author".to_owned())
        );
        ok(h.seat(B, &file(&item, "review", "fine", "b2")));
    }

    /// §5 6: A `seat_id` in the body is not read: the seat is the token's.
    #[test]
    fn a_seat_id_in_the_body_is_not_read() {
        let h = here();
        let item = h.item(&[A], &[]);
        let mut as_a = file(&item, "claim", "mine", "s1");
        as_a["seat_id"] = json!(A);
        let got = h.seat(B, &as_a);
        assert_eq!(
            code(&got),
            (StatusCode::FORBIDDEN, "not_assigned".to_owned())
        );
        let mut as_b = file(&item, "claim", "mine", "s2");
        as_b["seat_id"] = json!(B);
        let v = ok(h.seat(A, &as_b));
        assert_eq!(v["ticket"]["who"], A, "reason: body_seat_read");
    }

    /// §5 7: The verdict 對 asks the stand-in window; its no and its time running out are no
    /// verdict; no window on this machine is 403 `owner_check_unavailable` and nothing changes.
    #[test]
    fn the_verdict_ok_asks_the_window_and_a_no_or_a_timeout_is_no_verdict() {
        for (said, word) in [
            (Err("pair_touch_denied"), "denied"),
            (Err(crate::touch::TIMEOUT), "expired"),
        ] {
            let h = here_with(vec![said], 0);
            let item = h.done_item();
            let body = accept(&item, VERDICT_OK, "v1");
            let t = asked(h.page(&body));
            assert_eq!(h.shown().len(), 1, "reason: no_window");
            let got = h.page(&with_ticket(&body, &t));
            assert_eq!(code(&got), (StatusCode::FORBIDDEN, word.to_owned()));
            assert_eq!(h.verdicts(&item), 0, "reason: a_no_made_a_verdict {word}");
            assert!(h.db.request(PAGE, "v1").expect("request").is_none());
        }
        let h = here();
        let item = h.done_item();
        let cx = Cx {
            window: &NoWindow,
            ..h.cx(true)
        };
        let who = PageWho {
            key: PAGE.to_owned(),
            by: BY.to_owned(),
        };
        let got = accept_answer(&cx, &who, &accept(&item, VERDICT_OK, "v2"), h.fresh());
        let unavailable = (
            StatusCode::FORBIDDEN,
            crate::owner_ok::UNAVAILABLE.to_owned(),
        );
        assert_eq!(code(&got), unavailable);
        assert_eq!(h.verdicts(&item), 0);
        assert!(h.db.request(PAGE, "v2").expect("request").is_none());
        // 甲段其餘 §E: 對 with no window changes nothing: no 不對, no step back, no note
        assert!(h.db.last_sendback(&item).expect("read").is_none());
        assert!(h.backs(&item).is_empty() && h.told().is_none());
        // aibd's own window with no owner check started here: no window either
        let row = h.db.item(&item).expect("read").expect("item");
        let ask = accept_ask(PROJECT_NAME, &row, "dft_x", "ab", BY);
        assert!(matches!(AibdWindow.ask(&ask), Asked::Unavailable(_)));
        // the verdict 不對 asks no window
        ok(h.page(&accept(&item, VERDICT_NOT_OK, "v3")));
        assert!(h.shown().is_empty(), "reason: not_ok_asked_a_window");
        assert_eq!(h.verdicts(&item), 1);
    }

    /// §5 8: An event says ids, kinds and times: never a project's name or a ticket's text.
    #[test]
    fn an_event_carries_no_name_and_no_ticket_text() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "claim words", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "review words", "v1")));
        ok(h.page(&accept(&item, VERDICT_NOT_OK, "n1")));
        let ev = h
            .store
            .events_of(&crate::dev_flow::aggregate_of("dfp_1"), 0, 50)
            .expect("events");
        // the project, three tickets and the verdict, the claim's and the done's steps, and the
        // 不對's row and its step back to `code` (甲段其餘 §E)
        assert_eq!(ev.len(), 9, "reason: events_missing");
        assert_eq!(ev[6].event_type, TICKET_FILED);
        assert_eq!(ev[7].event_type, SENT_BACK);
        assert_eq!(ev[7].payload["lines"], json!([1]));
        assert_eq!(ev[8].event_type, STEP_MOVED);
        assert_eq!(ev[8].payload["to"], crate::dev_flow_steps::CODE);
        let allowed = [
            "project_id",
            "item_id",
            "ticket_id",
            "step_id",
            "kind",
            "from",
            "to",
            "station",
            "lines",
            "at",
        ];
        for e in &ev {
            let all = e.payload.to_string();
            for secret in [
                PROJECT_NAME,
                ITEM_NAME,
                DONE_TEXT,
                "claim words",
                "review words",
                SAW,
            ] {
                assert!(!all.contains(secret), "reason: told {secret} {all}");
            }
            let keys = e.payload.as_object().expect("reason: not_an_object");
            for k in keys.keys() {
                assert!(allowed.contains(&k.as_str()), "reason: payload_key {k}");
            }
        }
    }

    /// Whether `act` takes the key `field` (its value aside): not refused as unknown.
    fn takes(act: FlowAct, field: &str) -> bool {
        let mut body = json!({ "type": act.name() });
        body[field] = Value::Null;
        let known = |r: Result<(), Refused>| !matches!(r, Err(e) if e.code == "unknown_field");
        match act {
            FlowAct::ProjectCreate => crate::dev_flow::create_takes(&body),
            FlowAct::ItemAdd => known(parse::<ItemAddBody>(&body, ADD_TAKES).map(drop)),
            FlowAct::ItemEdit => known(parse::<ItemEditBody>(&body, EDIT_TAKES).map(drop)),
            FlowAct::TicketFile => known(parse::<TicketBody>(&body, FILE_TAKES).map(drop)),
            FlowAct::ItemAssign => known(parse::<AssignBody>(&body, ASSIGN_TAKES).map(drop)),
            FlowAct::Accept => known(parse::<AcceptBody>(&body, ACCEPT_TAKES).map(drop)),
            FlowAct::ItemMove => known(parse::<ItemMoveBody>(&body, MOVE_TAKES).map(drop)),
            FlowAct::ItemSkip => known(parse::<ItemSkipBody>(&body, SKIP_TAKES).map(drop)),
            FlowAct::ItemRecheck => known(parse::<RecheckBody>(&body, RECHECK_TAKES).map(drop)),
            FlowAct::MergeBack => known(parse::<MergeBody>(&body, MERGE_TAKES).map(drop)),
            FlowAct::TaskPropose => known(parse::<ProposeBody>(&body, PROPOSE_TAKES).map(drop)),
            FlowAct::TaskEstimate => known(parse::<EstimateBody>(&body, ESTIMATE_TAKES).map(drop)),
            FlowAct::TaskAccept => {
                known(parse::<TaskAcceptBody>(&body, TASK_ACCEPT_TAKES).map(drop))
            }
        }
    }

    /// §5 9: `docs/api/dev-flow.md` is the contract: each route, act and act field it lists is
    /// one aibd has (a field added passes; one taken away fails here).
    #[test]
    fn every_route_act_and_field_in_the_doc_exists() {
        let doc = include_str!("../../../docs/api/dev-flow.md");
        let (mut routes, mut acts, mut fields) = (0, 0, 0);
        for span in doc.split('`').skip(1).step_by(2) {
            if let Some(r) = span.strip_prefix("GET ") {
                assert!(
                    crate::guard::ROUTES.contains(&r),
                    "reason: doc_route_missing {r}"
                );
                routes += 1;
            } else if let Some(a) = span.strip_prefix("act ") {
                assert!(ACTS.contains(&a), "reason: doc_act_missing {a}");
                assert!(crate::seat_input::PAGE_ACTS.contains(&a));
                acts += 1;
            } else if let Some(f) = span.strip_prefix("field ") {
                let (a, name) = f.split_once('.').expect("reason: field_not_act_dot_name");
                let act = FlowAct::ALL.into_iter().find(|x| x.name() == a);
                let act = act.unwrap_or_else(|| panic!("reason: doc_field_of_no_act {f}"));
                assert!(takes(act, name), "reason: doc_field_missing {f}");
                fields += 1;
            }
        }
        assert!(
            routes >= 6 && acts >= 6 && fields >= 25,
            "reason: doc_not_read"
        );
        // and the check itself refuses a key no act takes
        assert!(!takes(FlowAct::Accept, "done_ticket_sha256"));
        assert!(!takes(FlowAct::ProjectCreate, "station"));
        for r in READS {
            assert!(crate::guard::ROUTES.contains(&r));
        }
    }

    /// §5 10: The verdict 對: the 202 is kept nowhere; the same key with the ticket does it once;
    /// again, the same answer; the same key with another body, 409.
    #[test]
    fn the_202_is_kept_nowhere_and_the_resend_with_its_ticket_writes_once() {
        let h = here();
        let item = h.done_item();
        let body = accept(&item, VERDICT_OK, "k1");
        let t = asked(h.page(&body));
        assert!(
            h.db.request(PAGE, "k1").expect("request").is_none(),
            "reason: 202_kept"
        );
        let done = ok(h.page(&with_ticket(&body, &t)));
        assert_eq!(done["ticket"]["kind"], "verdict");
        assert_eq!(done["ticket"]["who"], aib_store::flow::PERSON);
        let again = ok(h.page(&with_ticket(&body, &t)));
        assert_eq!(again, done, "reason: not_the_first_answer");
        // the key's hash leaves the ticket out: the send without it is the same request
        let plain = ok(h.page(&body));
        assert_eq!(plain, done, "reason: ticket_in_the_hash");
        assert_eq!(h.verdicts(&item), 1, "reason: verdict_twice");
        let other = h.page(&accept(&item, VERDICT_NOT_OK, "k1"));
        assert_eq!(
            code(&other),
            (StatusCode::CONFLICT, "idem_conflict".to_owned())
        );
        assert_eq!(h.shown().len(), 1, "reason: window_asked_again");
        // what was approved: the latest done ticket's whole hash
        let id = text(&done["ticket"]["id"]);
        let row = h.db.ticket(&id).expect("read").expect("verdict");
        let v: Value = serde_json::from_str(&row.body).expect("json");
        assert_eq!(v["done_ticket_sha256"], sha256_hex(&done_body(DONE_TEXT)));
    }

    /// §5 11: A seat's token sends `dev_flow_ticket_file` only (afb95 L1); host and site seats
    /// none; the page names who writes, and only that seat claims.
    #[test]
    fn only_the_page_plans_names_and_gives_a_verdict() {
        let h = here();
        let item = h.done_item();
        let page_only = [
            json!({ "type": crate::dev_flow::CREATE, "name": "x", "idem_key": "s0" }),
            add("dfp_1", "two", "s1"),
            edit(&item, 1, "n", "s2"),
            assign(&item, "write", A, "s3"),
            accept(&item, VERDICT_OK, "s4"),
            accept(&item, VERDICT_NOT_OK, "s5"),
        ];
        for b in &page_only {
            let got = code(&h.seat(A, b));
            assert_eq!(got, (StatusCode::FORBIDDEN, "page_only".to_owned()), "{b}");
        }
        assert!(h.shown().is_empty() && h.verdicts(&item) == 0);
        for act in FlowAct::ALL {
            let want = if act == FlowAct::TicketFile {
                WhoMay::PageAndSeat
            } else if act == FlowAct::TaskEstimate {
                WhoMay::SeatOnly
            } else {
                WhoMay::PageOnly
            };
            assert_eq!(who_may(act), want, "reason: who_may {}", act.name());
        }
        // the page names A to write: A claims, C does not
        let fresh = h.another("Plum Crate", &[A], &[]);
        ok(h.seat(A, &file(&fresh, "claim", "mine", "c1")));
        let not_named = h.seat(C, &file(&fresh, "claim", "mine", "c2"));
        assert_eq!(code(&not_named).1, "not_assigned");
        // host and site seats: no dev_flow_ act on their closed lists
        let all: Vec<&str> = crate::host_exec::HOST_SEAT_ACTS
            .iter()
            .chain(crate::site_seat::SITE_SEAT_ACTS.iter())
            .copied()
            .collect();
        assert!(all.iter().all(|a| !a.starts_with("dev_flow_")), "{all:?}");
        let ticket = file(&fresh, "claim", "mine", "c3");
        assert!(
            !crate::site_seat::site_seat_may(&ticket),
            "reason: site_seat_files"
        );
        assert!(
            !crate::host_exec::host_seat_may(&ticket),
            "reason: host_seat_files"
        );
        // seat_input: a seat's flow act is answered after both seat gates, before seat_send
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let host = src
            .find("host_exec::host_seat_gate(&st, &key, &body)")
            .expect("reason: host_gate_moved");
        let site = src
            .find("site_seat::site_seat_gate(&st, &key, &body)")
            .expect("reason: site_gate_moved");
        let flow = src
            .find("crate::dev_flow_api::seat_act(st, seat, body).await;")
            .expect("reason: seat_flow_arm_moved");
        let send = src
            .find("return crate::seat_send::act(st, key, body).await;")
            .expect("reason: seat_send_moved");
        assert!(
            host < site && site < flow && flow < send,
            "reason: seat_gates_order"
        );
    }

    /// §5 12: The 202 names the event the page waits for; the page polls nothing.
    #[test]
    fn the_page_waits_for_owner_answer_and_never_polls() {
        let h = here();
        let item = h.done_item();
        let got = h.page(&accept(&item, VERDICT_OK, "w1"));
        let v = match got {
            Ok((StatusCode::ACCEPTED, v)) => v,
            other => panic!("reason: not_asked {:?}", code(&other)),
        };
        assert_eq!(v["wait_event"], crate::owner_ok::OWNER_ANSWER);
        assert_eq!(v["reason"], "owner_check_pending");
        assert_eq!(v["sha8"], sha8_of(&done_body(DONE_TEXT)));
        let js = include_str!("../../../apps/web/dist/dev-flow.js");
        for poll in ["setInterval", "/api/v1/owner/"] {
            assert!(!js.contains(poll), "reason: page_polls {poll}");
        }
    }

    /// §5 13: A done ticket filed between the window and the resend: `content_changed`, no
    /// verdict, the key free; pressed again, the window shows the new ticket's 8 characters.
    #[test]
    fn a_done_filed_after_the_window_is_content_changed() {
        let h = here();
        let item = h.done_item();
        let body = accept(&item, VERDICT_OK, "c1");
        let t = asked(h.page(&body));
        // the work changed and is handed in again (3.1: a done on the new head)
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "done again: four pears now", "d2")));
        let newer = &done_body("done again: four pears now");
        let got = h.page(&with_ticket(&body, &t));
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "content_changed".to_owned())
        );
        assert_eq!(h.verdicts(&item), 0, "reason: verdict_on_an_old_done");
        assert!(h.db.request(PAGE, "c1").expect("request").is_none());
        let t2 = asked(h.page(&body));
        assert_ne!(t2, t);
        let shown = h.shown();
        assert!(shown[0].contains(&sha8_of(&done_body(DONE_TEXT))));
        assert!(
            shown[1].contains(&sha8_of(newer)),
            "reason: old_ticket_shown"
        );
        ok(h.page(&with_ticket(&body, &t2)));
        assert_eq!(h.verdicts(&item), 1);
        // what the window binds: the item, the verdict, the done ticket's id and whole hash
        let row = h.db.item(&item).expect("read").expect("item");
        let done_id = h.db.latest_done(&item).expect("read").expect("done").id;
        let ask = accept_ask(PROJECT_NAME, &row, &done_id, &sha256_hex(newer), BY);
        let params: Value = serde_json::from_slice(&ask.params).expect("params");
        let want = json!({
            "item": item,
            "verdict": VERDICT_OK,
            "done_ticket": done_id,
            "done_ticket_sha256": sha256_hex(newer),
        });
        assert_eq!(params, want, "reason: params_not_the_whole_hash");
        // the page names no done ticket
        let mut named = accept(&item, VERDICT_OK, "c2");
        named["done_ticket_sha256"] = json!(sha256_hex(newer));
        assert_eq!(code(&h.page(&named)).1, "unknown_field");
    }

    /// 13b (afb95 1.2 碼 N1). A done ticket with the very same text filed between the window
    /// and the resend is another ticket: `content_changed`, no verdict.
    #[test]
    fn a_done_with_the_same_text_filed_after_the_window_is_content_changed() {
        let h = here();
        let item = h.done_item();
        let body = accept(&item, VERDICT_OK, "s1");
        let t = asked(h.page(&body));
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d3")));
        let got = h.page(&with_ticket(&body, &t));
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "content_changed".to_owned()),
            "reason: same_text_done_took_the_verdict"
        );
        assert_eq!(h.verdicts(&item), 0);
    }

    /// §5 14: A busy window is the moment's: the same key passes when the window opens.
    #[test]
    fn a_busy_window_keeps_nothing_under_the_key() {
        let h = here_with(Vec::new(), 1);
        let item = h.done_item();
        let body = accept(&item, VERDICT_OK, "b1");
        let busy = h.page(&body);
        assert_eq!(
            code(&busy),
            (StatusCode::FORBIDDEN, "pair_touch_busy".to_owned())
        );
        assert!(
            h.db.request(PAGE, "b1").expect("request").is_none(),
            "reason: busy_kept"
        );
        let t = asked(h.page(&body));
        ok(h.page(&with_ticket(&body, &t)));
        assert_eq!(h.verdicts(&item), 1, "reason: busy_key_never_passes");
    }

    /// §5 15: The window's object: aibd's words and the 8 characters first and whole, the names
    /// after them, cleaned and cut, whatever they hold.
    #[test]
    fn the_window_shows_the_fixed_words_and_eight_characters_before_any_name() {
        // the done is kept as its form (3.1), so its hash is the form's, as the window binds
        let sha = sha256_hex(&done_body(DONE_TEXT));
        let fixed = format!("{ACCEPT_WORDS} · 完成單 {}", &sha[..8]);
        let fake = format!("{ACCEPT_WORDS} · 完成單 00000000");
        let names = [
            format!("\u{202e}{fake}"),
            format!("{fake}\u{200b}\u{200b}"),
            "長".repeat(500),
            format!("a\nb{}", "\u{202e}x".repeat(100)),
        ];
        for name in &names {
            let shown = accept_object(PROJECT_NAME, name, &sha);
            assert!(
                crate::owner_ok::fixed_first(&shown, &fixed, &[fake.as_str()]).is_ok(),
                "reason: fixed_not_first {shown}"
            );
            let tail = &shown[fixed.len()..];
            assert!(
                tail.chars().count() <= NAMES_SHOWN + 4,
                "reason: names_not_cut {shown}"
            );
            for bad in ['\u{202e}', '\u{200b}', '\n'] {
                assert!(!shown.contains(bad), "reason: hidden_char_shown {shown:?}");
            }
        }
        // the window itself, for a long name: its object line starts with the fixed words
        let h = here();
        let item = h.done_item();
        let long = "名".repeat(200);
        ok(h.page(&edit(&item, 1, &long, "e")));
        asked(h.page(&accept(&item, VERDICT_OK, "l1")));
        let shown = h.shown();
        let line = shown[0].lines().nth(1).expect("reason: no_object_line");
        assert!(
            line.starts_with(&format!("對象:{fixed}")),
            "reason: window {line}"
        );
    }

    /// §5 16: Two seats review: each files a review; another does not; one taken off no more.
    #[test]
    fn two_reviewers_review_and_one_taken_off_does_not() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c0")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        ok(h.seat(C, &file(&item, "review", "fine", "c1")));
        let other = h.seat(D, &file(&item, "review", "fine", "d1"));
        assert_eq!(code(&other).1, "not_assigned");
        let mut off = assign(&item, "review", C, "off");
        off["cancel"] = json!(true);
        ok(h.page(&off));
        let gone = h.seat(C, &file(&item, "review", "again", "c2"));
        assert_eq!(code(&gone).1, "not_assigned");
        assert_eq!(h.db.seats(&item, Role::Review).expect("seats"), [B]);
        // a seat that writes is not named to review
        let both = h.page(&assign(&item, "review", A, "ra"));
        assert_eq!(code(&both).1, "reviewer_is_writer");
    }

    /// The reads: an item with its cell, rules, last tickets and roles; 404 for no item.
    #[test]
    fn an_item_is_read_with_its_tickets_and_roles() {
        let h = here();
        let item = h.done_item();
        let v = ok(item_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(v["item"]["name"], ITEM_NAME);
        assert_eq!(v["ruleset"], "builtin:general");
        assert_eq!(v["tickets"][1]["body"], done_body(DONE_TEXT));
        assert_eq!(v["roles"], json!({ "write": [A], "review": [B] }));
        assert_eq!(v["cell"], crate::dev_flow_steps::REVIEW);
        // 3.1: AIB's own fields of each ticket, and 合回 not lit with one reviewer not in yet
        let done = text(&v["tickets"][1]["id"]);
        assert_eq!(v["checks"][&done]["fields"]["head"]["value"], HEAD_1);
        assert_eq!(v["checks"][&done]["fields"]["head"]["kind"], "checked");
        assert_eq!(v["review"]["lit"], false);
        assert_eq!(v["review"]["waiting"], json!([B]));
        let t = ok(tickets_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(t["tickets"].as_array().map(Vec::len), Some(2));
        let s = ok(steps_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(s["steps"].as_array().map(Vec::len), Some(2));
        let sp = ok(spans_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(sp["spans"], json!([]));
        // 甲段其餘 §B: the progress of an item nothing ran on yet
        let idle = h.another("Plum Crate", &[A], &[]);
        let v = ok(item_answer(true, Ok(h.db.clone()), &idle));
        assert_eq!(v["progress"]["state"], "idle");
        assert_eq!(v["progress"]["cell"], Value::Null);
        assert_eq!(v["progress"]["ms"], 0);
        assert_eq!(v["progress"]["cells"], json!([]));
        let none = item_answer(true, Ok(h.db.clone()), "dfi_none");
        assert_eq!(code(&none), (StatusCode::NOT_FOUND, "not_found".to_owned()));
    }

    /// A stale rev is kept under its key (the request is wrong); a refusal of the moment is not.
    #[test]
    fn a_stale_edit_is_kept_and_a_missing_item_is_not() {
        let h = here();
        let item = h.item(&[], &[]);
        let stale = edit(&item, 9, "n", "e1");
        let got = h.page(&stale);
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "revision_mismatch".to_owned())
        );
        assert!(
            h.db.request(PAGE, "e1").expect("request").is_some(),
            "reason: stale_not_kept"
        );
        let missing = file("dfi_none", "claim", "x", "m1");
        assert_eq!(code(&h.page(&missing)).1, "not_found");
        assert!(
            h.db.request(PAGE, "m1").expect("request").is_none(),
            "reason: moment_kept"
        );
        for r in [
            FlowRefused::ProjectMissing,
            FlowRefused::ItemMissing,
            FlowRefused::NotAssigned,
            FlowRefused::NoDoneTicket,
            FlowRefused::DoneChanged,
        ] {
            assert!(kept(&r).is_none(), "reason: moment_kept {r:?}");
        }
        for s in [
            WindowSaid::Asked("t".into()),
            WindowSaid::Unavailable("pair_touch_busy"),
            WindowSaid::Pending("t".into()),
            WindowSaid::Denied,
            WindowSaid::Expired,
            WindowSaid::ContentChanged,
        ] {
            assert_eq!(
                window_kept(&s),
                KeptUnderKey::No,
                "reason: window_kept {s:?}"
            );
        }
    }

    // ---- 甲段其餘 §A (5.1.4): the tree by hand ----

    fn add_under(project: &str, parent: &str, name: &str, key: &str) -> Value {
        let mut b = add(project, name, key);
        b["parent"] = json!(parent);
        b
    }

    fn move_to(item: &str, parent: Option<&str>, position: i64, tree_rev: i64, key: &str) -> Value {
        json!({
            "type": ITEM_MOVE,
            "item": item,
            "parent": parent,
            "position": position,
            "tree_rev": tree_rev,
            "idem_key": key,
        })
    }

    fn skip(item: &str, rev: i64, why: &str, key: &str) -> Value {
        json!({ "type": ITEM_SKIP, "item": item, "rev": rev, "why": why, "idem_key": key })
    }

    fn lines(item: &str, rev: i64, tests: Value, key: &str) -> Value {
        json!({ "type": ITEM_EDIT, "item": item, "rev": rev, "tests": tests, "idem_key": key })
    }

    fn id_of(s: Said) -> String {
        text(&ok(s)["item"]["id"])
    }

    fn tree_rev_of(h: &Here, project: &str) -> i64 {
        let v = ok(project_items_answer(true, Ok(h.db.clone()), project));
        v["tree_rev"].as_i64().expect("reason: no_tree_rev")
    }

    /// The numbers of an item's lines as the answer gives them.
    fn numbers(item: &Value) -> Vec<i64> {
        let all = item["tests"].as_array().expect("reason: no_tests");
        all.iter().filter_map(|l| l["n"].as_i64()).collect()
    }

    /// 甲段其餘 §A 1: The spec's 怎麼試: three levels built by hand, put in another order, one put
    /// aside (先不做) with its reason; all of it is there after the file is opened again.
    #[test]
    fn three_levels_reordered_and_put_aside_are_there_after_a_reopen() {
        let h = here();
        let p = h.project();
        let small = id_of(h.page(&add(&p, "small", "a1")));
        let other = id_of(h.page(&add(&p, "other", "a2")));
        let task = id_of(h.page(&add_under(&p, &small, "task", "a3")));
        let step = id_of(h.page(&add_under(&p, &task, "step", "a4")));
        let read = tree_rev_of(&h, &p);
        ok(h.page(&move_to(&other, None, 1, read, "m1")));
        let put = ok(h.page(&skip(&step, 1, "after the demo", "s1")));
        assert_eq!(put["item"]["skip_why"], "after the demo");
        assert_eq!(put["item"]["skip_at"], AT, "reason: skip_time_not_written");
        let path = h.db.path().to_path_buf();
        let Here { db, _dir, .. } = h;
        drop(db);
        let again = crate::dev_flow::open_at(&path).expect("reopen");
        let v = ok(project_items_answer(true, Ok(again), &p));
        let rows = v["items"].as_array().expect("items");
        let shape: Vec<Value> = rows
            .iter()
            .map(|i| json!([i["name"], i["level"], i["ord"], i["skip_why"]]))
            .collect();
        assert_eq!(
            shape,
            [
                json!(["other", 1, 1, null]),
                json!(["small", 1, 2, null]),
                json!(["task", 2, 1, null]),
                json!(["step", 3, 1, "after the demo"]),
            ],
            "reason: not_there_after_a_reopen"
        );
    }

    /// 甲段其餘 §A 2: Two pages read the same tree_rev and move two items under each other: the
    /// first moves, the second is 409 `revision_mismatch` (kept under its key) and nothing more
    /// moves; read again, the same move is refused in the file's transaction (`item_cycle`).
    #[test]
    fn two_pages_moving_items_under_each_other_the_second_is_refused() {
        let h = here();
        let p = h.project();
        let a = id_of(h.page(&add(&p, "a", "a1")));
        let b = id_of(h.page(&add(&p, "b", "a2")));
        let read = tree_rev_of(&h, &p);
        ok(h.page(&move_to(&a, Some(b.as_str()), 1, read, "m1")));
        let second = h.page(&move_to(&b, Some(a.as_str()), 1, read, "m2"));
        assert_eq!(
            code(&second),
            (StatusCode::CONFLICT, "revision_mismatch".to_owned()),
            "reason: second_move_taken"
        );
        if let Ok((_, v)) = &second {
            assert_eq!(v["expected_revision"], read + 1);
        }
        assert!(
            h.db.request(PAGE, "m2").expect("request").is_some(),
            "reason: stale_move_not_kept"
        );
        let now = tree_rev_of(&h, &p);
        let looped = h.page(&move_to(&b, Some(a.as_str()), 1, now, "m3"));
        assert_eq!(
            code(&looped),
            (StatusCode::CONFLICT, "item_cycle".to_owned()),
            "reason: loop_taken"
        );
        let b_row = h.db.item(&b).expect("read").expect("b");
        assert_eq!(b_row.parent, None, "reason: b_moved");
        assert_eq!(tree_rev_of(&h, &p), now, "reason: refused_move_wrote");
    }

    /// 甲段其餘 §A 3: A seat's token sends none of the hand's acts: 403 `page_only`, nothing
    /// changes; the page's arm and the version's list have them.
    #[test]
    fn a_seat_sends_none_of_the_hand_acts() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "mine", "a1")));
        ok(h.page(&assign(&item, "write", A, "w")));
        let read = tree_rev_of(&h, &p);
        let bodies = [
            move_to(&item, None, 1, read, "s1"),
            skip(&item, 2, "no", "s2"),
            lines(&item, 2, json!([{ "n": 1, "text": "x" }]), "s3"),
        ];
        for b in &bodies {
            let got = code(&h.seat(A, b));
            assert_eq!(got, (StatusCode::FORBIDDEN, "page_only".to_owned()), "{b}");
        }
        let row = h.db.item(&item).expect("read").expect("item");
        assert_eq!((row.rev, row.skip_at), (1, None), "reason: seat_changed_it");
        assert_eq!(tree_rev_of(&h, &p), read);
        for act in [FlowAct::ItemMove, FlowAct::ItemSkip] {
            assert_eq!(
                who_may(act),
                WhoMay::PageOnly,
                "reason: who_may {}",
                act.name()
            );
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
            assert!(ACTS.contains(&act.name()));
        }
    }

    /// 甲段其餘 §A 4: 怎麼試 a line a number: the middle line taken off, the others keep theirs;
    /// a new line takes a number the item never had; a number not there is 409
    /// `test_line_missing`; the item read again shows the same.
    #[test]
    fn taking_a_middle_line_off_keeps_the_other_numbers() {
        let h = here();
        let p = h.project();
        let mut b = add(&p, "lines", "a1");
        b["how_to_test"] = json!("open it\nclick go\nsee the list");
        let v = ok(h.page(&b));
        let item = text(&v["item"]["id"]);
        assert_eq!(numbers(&v["item"]), [1, 2, 3]);
        let two = json!([{ "n": 1, "text": "open it" }, { "n": 3, "text": "see the list" }]);
        let v = ok(h.page(&lines(&item, 1, two, "e1")));
        assert_eq!(numbers(&v["item"]), [1, 3], "reason: numbers_moved");
        assert_eq!(v["item"]["how_to_test"], "open it\nsee the list");
        let three = json!([
            { "n": 1, "text": "open it" },
            { "n": 3, "text": "see the whole list" },
            { "text": "close it" }
        ]);
        let v = ok(h.page(&lines(&item, 2, three, "e2")));
        assert_eq!(numbers(&v["item"]), [1, 3, 4], "reason: number_given_again");
        assert_eq!(v["item"]["tests"][1]["text"], "see the whole list");
        let gone = h.page(&lines(&item, 3, json!([{ "n": 2, "text": "x" }]), "e3"));
        assert_eq!(
            code(&gone),
            (StatusCode::CONFLICT, "test_line_missing".to_owned())
        );
        let read = ok(item_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(numbers(&read["item"]), [1, 3, 4]);
    }

    /// 甲段其餘 §A 5 (R29): A key the hand's acts do not take is 400 `unknown_field`, a line of
    /// `tests` too; a bad position, reason, line or both how_to_test and tests: 400, nothing
    /// written.
    #[test]
    fn a_key_the_hand_acts_do_not_take_is_unknown_field() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "one", "a1")));
        let read = tree_rev_of(&h, &p);
        for b in [
            move_to(&item, None, 1, read, "x1"),
            skip(&item, 1, "later", "x2"),
            lines(&item, 1, json!([{ "n": 1, "text": "x" }]), "x3"),
        ] {
            let mut extra = b.clone();
            extra["extra"] = json!(1);
            let got = code(&h.page(&extra));
            assert_eq!(
                got,
                (StatusCode::BAD_REQUEST, "unknown_field".to_owned()),
                "reason: extra_key_taken {b}"
            );
        }
        let in_line = lines(&item, 1, json!([{ "n": 1, "text": "x", "extra": 1 }]), "x4");
        assert_eq!(code(&h.page(&in_line)).1, "unknown_field");
        let mut both = lines(&item, 1, json!([{ "text": "x" }]), "x5");
        both["how_to_test"] = json!("x");
        let bad_ones = [
            (move_to(&item, None, 0, read, "x6"), "position"),
            (skip(&item, 1, "", "x7"), "why"),
            (lines(&item, 1, json!([]), "x8"), "how_to_test"),
            (
                lines(&item, 1, json!([{ "text": "a\nb" }]), "x9"),
                "how_to_test",
            ),
            (
                lines(&item, 1, json!([{ "n": 0, "text": "x" }]), "xa"),
                "invalid_request",
            ),
            (both, "invalid_request"),
        ];
        for (b, want) in bad_ones {
            let got = code(&h.page(&b));
            assert_eq!(got, (StatusCode::BAD_REQUEST, want.to_owned()), "{b}");
        }
        let row = h.db.item(&item).expect("read").expect("item");
        assert_eq!((row.rev, row.skip_at), (1, None), "reason: bad_body_wrote");
        assert_eq!(tree_rev_of(&h, &p), read);
    }

    /// 甲段其餘 §A 6 (R11): The same key and body moves and puts aside once and answers the
    /// first answer again; another body under it is 409 `idem_conflict`.
    #[test]
    fn the_same_key_moves_and_puts_aside_once() {
        let h = here();
        let p = h.project();
        let a = id_of(h.page(&add(&p, "a", "a1")));
        id_of(h.page(&add(&p, "b", "a2")));
        let read = tree_rev_of(&h, &p);
        let first = ok(h.page(&move_to(&a, None, 2, read, "m1")));
        let again = ok(h.page(&move_to(&a, None, 2, read, "m1")));
        assert_eq!(again, first, "reason: not_the_first_answer");
        assert_eq!(tree_rev_of(&h, &p), read + 1, "reason: moved_twice");
        let other = h.page(&move_to(&a, None, 1, read, "m1"));
        assert_eq!(
            code(&other),
            (StatusCode::CONFLICT, "idem_conflict".to_owned())
        );
        let put = ok(h.page(&skip(&a, 1, "later", "s1")));
        assert_eq!(ok(h.page(&skip(&a, 1, "later", "s1"))), put);
        let row = h.db.item(&a).expect("read").expect("a");
        assert_eq!(row.rev, 2, "reason: put_aside_twice");
        let twice = h.page(&skip(&a, 2, "later", "s2"));
        assert_eq!(
            code(&twice),
            (StatusCode::CONFLICT, "already_skipped".to_owned())
        );
    }

    /// 甲段其餘 §A 7: The plugin off: the tree's read and the hand's acts are 409 `plugin_off`.
    #[test]
    fn the_plugin_off_answers_plugin_off_on_the_tree_and_its_acts() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "one", "a1")));
        let read = project_items_answer(false, Ok(h.db.clone()), &p);
        assert_eq!(code(&read), (StatusCode::CONFLICT, "plugin_off".to_owned()));
        for b in [
            move_to(&item, None, 1, 2, "o1"),
            skip(&item, 1, "later", "o2"),
            lines(&item, 1, json!([{ "text": "x" }]), "o3"),
        ] {
            assert_eq!(code(&h.page_on(false, &b)).1, "plugin_off", "{b}");
        }
        let missing = project_items_answer(true, Ok(h.db.clone()), "dfp_none");
        assert_eq!(
            code(&missing),
            (StatusCode::NOT_FOUND, "not_found".to_owned())
        );
    }

    /// 甲段其餘 §D 1: Two seats chosen and both opened (each its own window on the page): each
    /// is named on the item, two rows, `set_by` the person's page and never the seat or aibd.
    #[test]
    fn a_team_of_two_opened_is_named_with_the_person_as_setter() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "team", "t1")));
        let (w, r) = ("seat_w9", "seat_r9");
        seat_in(&h.store, w);
        seat_in(&h.store, r);
        let one = ok(h.page(&assign(&item, "write", w, "tw")));
        let two = ok(h.page(&assign(&item, "review", r, "tr")));
        for (v, seat) in [(&one, w), (&two, r)] {
            assert_eq!(v["role"]["set_by"], PAGE, "reason: setter_not_the_person");
            assert_eq!(v["role"]["seat"], seat);
            assert_eq!(v["role"]["active"], true);
        }
        assert_eq!(
            h.db.seats(&item, Role::Write).expect("w"),
            vec![w.to_owned()]
        );
        assert_eq!(
            h.db.seats(&item, Role::Review).expect("r"),
            vec![r.to_owned()]
        );
    }

    /// 甲段其餘 §D 2 (R25): A seat whose window was cancelled was never opened: naming it is 409
    /// `seat_not_open` and writes nothing, the one opened is named; an archived seat is not open
    /// either; taking a seat off needs no open seat.
    #[test]
    fn a_seat_not_opened_is_not_named_and_the_other_still_is() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "team", "t1")));
        let opened = "seat_w8";
        seat_in(&h.store, opened);
        let never = h.page(&assign(&item, "review", "seat_never1", "tn"));
        assert_eq!(
            code(&never),
            (StatusCode::CONFLICT, "seat_not_open".to_owned()),
            "reason: a_seat_not_opened_named"
        );
        ok(h.page(&assign(&item, "write", opened, "tw")));
        assert_eq!(
            h.db.seats(&item, Role::Write).expect("w"),
            vec![opened.to_owned()]
        );
        assert!(h.db.seats(&item, Role::Review).expect("r").is_empty());
        let gone = "seat_gone1";
        seat_in(&h.store, gone);
        let archived = h
            .store
            .archive_seat(gone, "ev_arch1".to_owned(), AT.to_owned(), "t");
        assert!(
            matches!(archived, Ok(aib_store::SeatArchive::Archived { .. })),
            "reason: not_archived"
        );
        let late = h.page(&assign(&item, "review", gone, "tg"));
        assert_eq!(
            code(&late),
            (StatusCode::CONFLICT, "seat_not_open".to_owned()),
            "reason: an_archived_seat_named"
        );
        assert!(h.db.seats(&item, Role::Review).expect("r").is_empty());
        let mut off = assign(&item, "write", opened, "toff");
        off["cancel"] = json!(true);
        let shut = h
            .store
            .archive_seat(opened, "ev_arch2".to_owned(), AT.to_owned(), "t");
        assert!(
            matches!(shut, Ok(aib_store::SeatArchive::Archived { .. })),
            "reason: not_archived"
        );
        ok(h.page(&off));
        assert!(h.db.seats(&item, Role::Write).expect("w").is_empty());
    }

    /// 甲段其餘 §D 3: A seat's token names no seat (its own or another): 403 `page_only`, no row.
    #[test]
    fn a_seat_token_names_no_team() {
        let h = here();
        let p = h.project();
        let item = id_of(h.page(&add(&p, "team", "t1")));
        for (seat, named) in [(A, A), (A, B)] {
            let got = h.seat(seat, &assign(&item, "write", named, "ts"));
            assert_eq!(
                code(&got),
                (StatusCode::FORBIDDEN, "page_only".to_owned()),
                "reason: a_seat_named_one"
            );
        }
        assert!(h.db.seats(&item, Role::Write).expect("w").is_empty());
    }

    /// 甲段其餘 §C: a claim says the disk space its task needs (kept with it, in bytes); on
    /// another kind, or 0, it is 400 `need_gb`; 「再看一次」 is the page's (a seat 403 `page_only`,
    /// the plugin off 409 `plugin_off`).
    #[test]
    fn a_claim_keeps_its_need_and_the_recheck_is_the_pages() {
        let h = here();
        let item = h.item(&[A], &[]);
        let mut claim = file(&item, "claim", "mine", "n1");
        claim["need_gb"] = json!(12.5);
        ok(h.seat(A, &claim));
        assert_eq!(h.db.need_of(&item).expect("need"), Some(12_500_000_000));
        let mut done = file(&item, "done", DONE_TEXT, "n2");
        done["need_gb"] = json!(1);
        let not_claim = code(&h.seat(A, &done));
        assert_eq!(not_claim, (StatusCode::BAD_REQUEST, "need_gb".to_owned()));
        let mut zero = file(&item, "claim", "mine", "n3");
        zero["need_gb"] = json!(0);
        assert_eq!(code(&h.seat(A, &zero)).1, "need_gb");
        // afb95 L1: a need that rounds to 0 bytes is no need at all
        let mut tiny = file(&item, "claim", "mine", "n4");
        tiny["need_gb"] = json!(1e-10);
        assert_eq!(
            code(&h.seat(A, &tiny)).1,
            "need_gb",
            "reason: a_need_of_0_bytes_kept"
        );
        assert_eq!(h.db.need_of(&item).expect("need"), Some(12_500_000_000));
        let recheck = json!({ "type": ITEM_RECHECK, "item": item, "idem_key": "r1" });
        let by_seat = code(&h.seat(A, &recheck));
        assert_eq!(by_seat, (StatusCode::FORBIDDEN, "page_only".to_owned()));
        assert_eq!(code(&h.page_on(false, &recheck)).1, "plugin_off");
        assert!(ACTS.contains(&ITEM_RECHECK));
        assert!(crate::seat_input::PAGE_ACTS.contains(&ITEM_RECHECK));
    }

    // ---- 甲段其餘 §E (6.1): 驗收、不對就退回 ----

    /// An item `A` writes and `B` reviews with two lines of 怎麼試 (1 and 2), `A`'s claim and
    /// done tickets on it (so it waits in `review_other`), and `C` named to write after `A` (the
    /// latest writer).
    fn two_line_item(h: &Here) -> (String, String) {
        let item = h.item(&[A], &[B]);
        let tests = json!([{ "n": 1, "text": "open it" }, { "text": "see the list" }]);
        ok(h.page(&lines(&item, 1, tests, "two")));
        ok(h.seat(A, &file(&item, "claim", "mine", "c0")));
        let done = ok(h.seat(A, &two_line_done(&item, DONE_TEXT, "d1")));
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
        ok(h.page(&assign(&item, "write", C, "wc")));
        (item, text(&done["ticket"]["id"]))
    }

    /// A done on an item with two lines of 怎麼試 (3.1: what was seen on each line).
    fn two_line_done(item: &str, words: &str, key: &str) -> Value {
        let mut f: Value = serde_json::from_str(&done_body(words)).expect("form");
        f["lines"] = json!([{ "n": 1, "saw": "it opens" }, { "n": 2, "saw": "three rows" }]);
        file_form(item, "done", &f, key)
    }

    /// 甲段其餘 §E: 不對 with no line, a line twice or below 1, or nothing seen is 400 and
    /// nothing changes; a line not in force is 409 `test_line_missing`; 對 names no line.
    #[test]
    fn a_not_ok_without_a_line_or_what_was_seen_is_refused() {
        let h = here();
        let (item, _) = two_line_item(&h);
        let long = "x".repeat(SAW_MAX + 1);
        let mut no_lines = not_ok(&item, json!([1]), SAW, "a0");
        no_lines.as_object_mut().expect("body").remove("lines");
        let mut no_saw = not_ok(&item, json!([1]), SAW, "a1");
        no_saw.as_object_mut().expect("body").remove("saw");
        let refused = [
            (no_lines, "lines"),
            (not_ok(&item, json!([]), SAW, "a2"), "lines"),
            (not_ok(&item, json!([0]), SAW, "a3"), "lines"),
            (not_ok(&item, json!([1, 1]), SAW, "a4"), "lines"),
            (no_saw, "saw"),
            (not_ok(&item, json!([1]), "  ", "a5"), "saw"),
            (not_ok(&item, json!([1]), &long, "a6"), "saw"),
            (not_ok(&item, json!([1]), "a\u{202e}b", "a7"), "saw"),
        ];
        for (b, word) in &refused {
            let got = code(&h.page(b));
            assert_eq!(got, (StatusCode::BAD_REQUEST, (*word).to_owned()), "{b}");
        }
        let gone = h.page(&not_ok(&item, json!([1, 3]), SAW, "a8"));
        assert_eq!(
            code(&gone),
            (StatusCode::CONFLICT, "test_line_missing".to_owned())
        );
        let mut ok_with_lines = accept(&item, VERDICT_OK, "a9");
        ok_with_lines["lines"] = json!([1]);
        assert_eq!(code(&h.page(&ok_with_lines)).1, "invalid_request");
        assert_eq!(h.verdicts(&item), 0, "reason: refused_not_ok_written");
        assert!(h.db.last_sendback(&item).expect("read").is_none());
        assert!(
            h.backs(&item).is_empty(),
            "reason: refused_not_ok_moved_a_step"
        );
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
        assert!(h.told().is_none(), "reason: refused_not_ok_told");
        assert!(h.shown().is_empty());
    }

    /// 甲段其餘 §E, the spec's 怎麼試 (按「不對」→ 退回給原來的 AI): the task goes back to 寫程式
    /// with the lines named, to the latest writer; that seat gets one note in the flow's own
    /// voice with ids and line numbers only; the event carries no words; the same key again
    /// writes, moves and tells nothing more.
    #[test]
    fn a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice() {
        let h = here();
        let (item, done) = two_line_item(&h);
        let body = not_ok(&item, json!([2]), SAW, "n1");
        let v = ok(h.page(&body));
        let back = &v["sent_back"];
        assert_eq!(back["writer"], C, "reason: not_the_latest_writer");
        assert_eq!(back["lines"], json!([2]));
        assert_eq!(back["saw"], SAW);
        assert_eq!(back["done_ticket"], done.as_str());
        assert_eq!(back["told"], true);
        assert_eq!(v["ticket"]["kind"], "verdict");
        let verdict = text(&v["ticket"]["id"]);
        // back to `code` from the review step it waited in, by the step machine; the step's
        // words name the line, its own text and the 不對, never what was seen (R32)
        assert_eq!(
            h.cell(&item).as_deref(),
            Some(CODE),
            "reason: not_asked_back_to_write"
        );
        let backs = h.backs(&item);
        assert_eq!(backs.len(), 1, "reason: not_asked_back_to_write");
        assert_eq!(backs[0].from_cell, REVIEW);
        assert_eq!(backs[0].ticket.as_deref(), Some(verdict.as_str()));
        let words = &backs[0].prompt;
        assert!(
            words.contains("第 2 條") && words.contains(&verdict),
            "{words}"
        );
        assert!(
            words.contains("2. see the list"),
            "reason: line_not_in_the_words"
        );
        assert!(!words.contains(SAW), "reason: saw_in_the_words");
        // the 不對 tells the writer itself: the step back calls no one
        assert!(h.notes.to(BACK_KEY_PREFIX).is_empty(), "reason: told_twice");
        // the note: to the writer, ids and the line number, never the person's words
        let note = h.told().expect("reason: writer_not_told");
        assert_eq!(note.seat, C);
        assert_eq!(note.key, format!("{SENDBACK_KEY_PREFIX}{verdict}"));
        for id in [&item, &done, &verdict] {
            assert!(note.text.contains(id.as_str()), "reason: note_without {id}");
        }
        assert!(note.text.contains("第 2 條"), "reason: no_line");
        assert!(!note.text.contains(SAW), "reason: saw_told");
        let row = crate::seat_send::voice_row(
            crate::seat_send::Voice::Flow,
            &note.seat,
            None,
            &note.text,
            "0",
            &note.key,
            &note.seat,
        )
        .expect("row");
        assert_eq!(row.from_key, "system:flow", "reason: not_the_flow");
        assert_eq!(row.item["sender_kind"], "system");
        assert!(crate::seat_send::flow_line(&note.text).is_ok());
        assert!(note.key.len() <= crate::seat_send::SEND_KEY_MAX);
        // the event: ids and the line number
        let ev = h
            .store
            .events_of(&crate::dev_flow::aggregate_of("dfp_1"), 0, 50)
            .expect("events");
        assert_eq!(ev.last().expect("events").event_type, STEP_MOVED);
        let last = ev
            .iter()
            .rev()
            .find(|e| e.event_type == SENT_BACK)
            .expect("reason: no_sent_back_event");
        assert_eq!(last.payload["lines"], json!([2]));
        assert_eq!(last.payload["ticket_id"], verdict.as_str());
        let words = last.payload.to_string();
        assert!(!words.contains(SAW), "reason: saw_in_the_event");
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
        // the page reads it with the item, open while that done ticket is the latest
        let read = ok(item_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(read["sent_back"]["open"], true);
        assert_eq!(read["sent_back"]["writer_name"], C);
        // the same key: the first answer, nothing more
        let again = ok(h.page(&body));
        assert_eq!(again, v, "reason: not_the_first_answer");
        assert_eq!(h.backs(&item).len(), 1, "reason: moved_twice");
        assert!(h.told().is_none(), "reason: told_twice");
        assert_eq!(h.verdicts(&item), 1);
        // a new done ticket answers it
        ok(h.seat(C, &two_line_done(&item, "done again", "d2")));
        let read = ok(item_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(read["sent_back"]["open"], false);
    }

    /// 甲段其餘 §E: the writer not there (archived) is not told: the 不對 is written with its
    /// writer and `told` false, so the page says 等 … 回來; with no writer named, none either.
    #[test]
    fn a_writer_not_there_is_not_told_and_the_page_waits() {
        let h = here();
        let (item, _) = two_line_item(&h);
        let gone = h
            .store
            .archive_seat(C, "ev_gone_c".to_owned(), AT.to_owned(), "test")
            .expect("archive");
        assert!(matches!(gone, aib_store::SeatArchive::Archived { .. }));
        let v = ok(h.page(&not_ok(&item, json!([1, 2]), SAW, "g1")));
        assert_eq!(v["sent_back"]["writer"], C, "reason: writer_lost");
        assert_eq!(v["sent_back"]["told"], false, "reason: told_one_gone");
        assert_eq!(v["sent_back"]["lines"], json!([1, 2]));
        assert!(h.told().is_none(), "reason: note_to_a_seat_not_there");
        assert_eq!(h.backs(&item).len(), 1, "reason: the_task_did_not_go_back");
        let read = ok(item_answer(true, Ok(h.db.clone()), &item));
        assert_eq!(read["sent_back"]["told"], false);
        // no writer named any more (3.1: a done has a writer when filed): written, nobody told,
        // the task back with no seat made up for it
        let p2 = h.another("Plum Crate", &[D], &[B]);
        ok(h.seat(D, &file(&p2, "claim", "mine", "pc")));
        ok(h.seat(D, &file(&p2, "done", DONE_TEXT, "pd")));
        ok(h.page(&cancel(&p2, "write", D, "pw")));
        let v = ok(h.page(&accept(&p2, VERDICT_NOT_OK, "g2")));
        assert_eq!(v["sent_back"]["writer"], Value::Null);
        assert_eq!(v["sent_back"]["told"], false);
        assert!(h.told().is_none());
        assert_eq!(h.backs(&p2).len(), 1, "reason: the_task_did_not_go_back");
    }

    // ---- 3.1 (做法 r3 §7): the three tickets, the step machine, review and 合回 ----

    use crate::dev_flow_steps::{BACK_KEY_PREFIX, CODE, LOOKBACK, REVIEW, REVIEW_KEY_PREFIX};

    /// A ticket of `kind` with its form as given.
    fn file_form(item: &str, kind: &str, form: &Value, key: &str) -> Value {
        let body = form.to_string();
        json!({ "type": TICKET_FILE, "item": item, "kind": kind, "body": body, "idem_key": key })
    }

    fn cancel(item: &str, role: &str, seat: &str, key: &str) -> Value {
        let mut b = assign(item, role, seat, key);
        b["cancel"] = json!(true);
        b
    }

    fn merge(item: &str, key: &str) -> Value {
        json!({ "type": MERGE_BACK, "item": item, "idem_key": key })
    }

    impl Here {
        /// The item's latest done ticket's id.
        fn done(&self, item: &str) -> String {
            self.db.latest_done(item).expect("read").expect("done").id
        }

        /// 合回 lit for the item now.
        fn lit(&self, item: &str) -> bool {
            let v = crate::dev_flow_steps::review_view(&self.db, item).expect("review");
            v["lit"] == json!(true)
        }

        /// The item read's review, the writer's head read now with the stand-in (7.1.2 6.3).
        fn review_read(&self, item: &str) -> Value {
            let read = item_answer_on(true, Ok(self.db.clone()), item, Some(self.steps.inspect()));
            ok(read)["review"].clone()
        }

        /// AIB's own fields of a ticket as the item read gives them.
        fn fields(&self, item: &str, ticket: &str) -> Value {
            let v = ok(item_answer(true, Ok(self.db.clone()), item));
            v["checks"][ticket]["fields"].clone()
        }

        fn tickets(&self, item: &str) -> usize {
            self.db.tickets_of(item).expect("tickets").len()
        }

        /// aibd started again after it was killed: a new keeper on the same file and clocks,
        /// joined at start, and a new step machine with it (the old ones are not used again).
        fn restarted(&self, hands: &Arc<Hands>) -> (Arc<Keeper>, Arc<Steps>) {
            let k = started(hands, &self.db);
            let steps = Steps::new(crate::dev_flow_steps::Parts {
                db: self.db.clone(),
                store: self.store.clone(),
                keeper: Some(k.clone()),
                resource: None,
                inspect: self.repo.clone(),
                call: self.notes.clone(),
            });
            (k, steps)
        }

        /// A step machine on this file with `keeper` (a new aibd's, before or after it joined).
        fn machine(&self, keeper: Option<Arc<Keeper>>) -> Arc<Steps> {
            Steps::new(crate::dev_flow_steps::Parts {
                db: self.db.clone(),
                store: self.store.clone(),
                keeper,
                resource: None,
                inspect: self.repo.clone(),
                call: self.notes.clone(),
            })
        }

        /// A seat token's act on the step machine `steps`.
        fn seat_on(&self, steps: &Arc<Steps>, seat: &str, body: &Value) -> Said {
            let cx = Cx {
                steps: Some(steps.clone()),
                ..self.cx(true)
            };
            seat_answer(&cx, seat, body, self.fresh_as(TICKET_ID_PREFIX))
        }

        /// The item's spans, in the order written.
        fn spans(&self, item: &str) -> Vec<SpanRow> {
            self.db
                .spans_of(&format!("{RUN_PREFIX}{item}"))
                .expect("spans")
        }
    }

    /// The seats revive brings back at start after `seat`'s session ended `by`, as
    /// [`crate::revive::after_start`] picks them.
    fn back_after(seat: &str, by: &str) -> HashSet<String> {
        let row = aib_store::Seat {
            seat_id: seat.to_owned(),
            name: seat.to_owned(),
            state: "stopped".to_owned(),
            revision: 1,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let ss = [aib_store::SessionRow {
            session_id: "s".to_owned(),
            seat_id: Some(seat.to_owned()),
            pid: 1,
            argv0: None,
            argc: 1,
            state: "killed".to_owned(),
            holds_slot: false,
            started_at: String::new(),
            ended_at: Some("2026-12-11T09:00:30.000Z".to_owned()),
            ended_by: Some(by.to_owned()),
            exit_code: None,
            signal: None,
            stop_status: None,
            stop_reason: None,
            updated_at: String::new(),
        }];
        let stop = crate::revive::last_stop(ss.iter());
        match crate::revive::at_stop(&row, &ss, stop) {
            Some(Ok(())) => HashSet::from([seat.to_owned()]),
            _ => HashSet::new(),
        }
    }

    /// §7 1 (規格的怎麼試): a done whose line-by-line is short or blank is not filed, and the
    /// task does not move.
    #[test]
    fn a_done_short_of_a_line_of_how_to_test_is_not_filed_and_nothing_moves() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        let mut f: Value = serde_json::from_str(&done_body("did it")).expect("form");
        f["lines"] = json!([]);
        let short = h.seat(A, &file_form(&item, "done", &f, "d1"));
        assert_eq!(
            code(&short),
            (StatusCode::BAD_REQUEST, "lines_short".to_owned())
        );
        f["lines"] = json!([{ "n": 1, "saw": "  " }]);
        let blank = h.seat(A, &file_form(&item, "done", &f, "d2"));
        assert_eq!(code(&blank).1, "ticket_blank");
        f["lines"] = json!([{ "n": 1, "saw": "three" }]);
        f["not_tried"] = json!("");
        assert_eq!(
            code(&h.seat(A, &file_form(&item, "done", &f, "d3"))).1,
            "ticket_blank"
        );
        assert_eq!(h.tickets(&item), 1, "reason: a_short_done_filed");
        assert_eq!(
            h.cell(&item).as_deref(),
            Some(CODE),
            "reason: moved_on_a_short_done"
        );
        // and a review before any done is not taken either
        let early = h.seat(B, &file(&item, "review", "fine", "v1"));
        assert_eq!(code(&early).1, "no_done_ticket");
    }

    /// §7 2: a claim with a box blank is not filed; a seat with a task not handed in claims no
    /// other; no step machine running takes no ticket at all (R25).
    #[test]
    fn a_claim_blank_or_before_the_last_task_is_handed_in_is_refused() {
        let h = here();
        let one = h.item(&[A], &[B]);
        let two = h.another("Plum Crate", &[A], &[B]);
        for blank in ["words", "how_to_test"] {
            let mut f: Value = serde_json::from_str(&form(&one, "claim", "mine")).expect("form");
            f[blank] = json!(" ");
            let got = h.seat(A, &file_form(&one, "claim", &f, &format!("b-{blank}")));
            assert_eq!(code(&got).1, "ticket_blank", "reason: blank_{blank}_taken");
        }
        let mut f: Value = serde_json::from_str(&form(&one, "claim", "mine")).expect("form");
        f["files"] = json!([]);
        assert_eq!(
            code(&h.seat(A, &file_form(&one, "claim", &f, "b-f"))).1,
            "ticket_blank"
        );
        f["files"] = json!(["crates/basket/"]);
        f["task"] = json!(two);
        assert_eq!(
            code(&h.seat(A, &file_form(&one, "claim", &f, "b-t"))).1,
            "ticket_task"
        );
        assert_eq!(h.tickets(&one), 0);
        ok(h.seat(A, &file(&one, "claim", "mine", "c1")));
        assert_eq!(h.cell(&one).as_deref(), Some(CODE));
        let before = h.seat(A, &file(&two, "claim", "mine", "c2"));
        assert_eq!(
            code(&before),
            (StatusCode::CONFLICT, "previous_not_done".to_owned())
        );
        assert_eq!(
            h.cell(&two),
            None,
            "reason: claimed_before_the_last_handed_in"
        );
        ok(h.seat(A, &file(&one, "done", DONE_TEXT, "d1")));
        ok(h.seat(A, &file(&two, "claim", "mine", "c3")));
        // the claim's own fields: its head and the rules it follows, checked by AIB
        let claim = h.db.tickets_of(&two).expect("tickets")[0].id.clone();
        let fields = h.fields(&two, &claim);
        assert_eq!(
            fields["head"],
            json!({ "kind": "checked", "value": HEAD_1 })
        );
        assert_eq!(fields["previous_open"]["value"], json!([]));
        assert_eq!(fields["ruleset"]["value"]["ruleset"], "builtin:general");
        // no step machine: 503, nothing filed
        let cx = Cx {
            steps: None,
            ..h.cx(true)
        };
        let none = seat_answer(&cx, A, &file(&one, "claim", "mine", "c4"), h.fresh());
        let unavailable = (
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable".to_owned(),
        );
        assert_eq!(code(&none), unavailable);
        assert_eq!(h.tickets(&one), 2);
    }

    /// §7 3, 4, 12: the done lists the files its work brings, 範圍外 the ones the claim did not
    /// name (filed, marked: 只標紅不擋), the test files, the test commands heard (AI 說的) and
    /// that what is not committed does not count; no test command: no pass.
    #[test]
    fn a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        *h.repo.files.lock().expect("files") = vec![
            "crates/basket/src/lib.rs".to_owned(),
            "crates/basket/tests/count.rs".to_owned(),
            "docs/other.md".to_owned(),
        ];
        h.repo.runs.lock().expect("runs").clear();
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        let f = h.fields(&item, &h.done(&item));
        assert_eq!(f["files"]["kind"], "checked");
        assert_eq!(f["out_of_scope"]["value"], json!(["docs/other.md"]));
        assert_eq!(
            f["test_files"]["value"],
            json!(["crates/basket/src/lib.rs", "crates/basket/tests/count.rs"])
        );
        assert_eq!(f["uncommitted"]["value"], "not_counted");
        assert_eq!(f["test_runs"], json!({ "kind": "said", "value": [] }));
        assert_eq!(f["writer"]["value"], A);
        // 沒有測試紀錄: no pass; a fail is still a review
        let pass = h.seat(B, &file(&item, "review", "fine", "v1"));
        assert_eq!(
            code(&pass),
            (StatusCode::CONFLICT, "no_test_record".to_owned())
        );
        ok(h.seat(B, &fail(&item, "v2")));
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
        // the test command heard, as the seat ran it (an alias or a skip would be shown too)
        h.repo.ran("cargo  test -p basket", false);
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "again", "d2")));
        let f = h.fields(&item, &h.done(&item));
        let heard = json!([{ "command": "cargo  test -p basket", "result": "green" }]);
        assert_eq!(f["test_runs"], json!({ "kind": "said", "value": heard }));
        ok(h.seat(B, &file(&item, "review", "fine", "v3")));
    }

    /// §7 5: a review on a head that moved after the done is not taken (先重交); handed in
    /// again on the new head, a pass on the old one does not count.
    #[test]
    fn a_review_after_the_work_moved_is_refused_until_it_is_handed_in_again() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        h.repo.moved(HEAD_2);
        let moved = h.seat(C, &file(&item, "review", "fine", "c1"));
        assert_eq!(
            code(&moved),
            (StatusCode::CONFLICT, "head_moved".to_owned())
        );
        // nothing new to hand in while the kept head is the same
        let same = h.seat(A, &file(&item, "done", "again", "d2"));
        assert_eq!(code(&same).1, "nothing_new");
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "again", "d3")));
        ok(h.seat(C, &file(&item, "review", "fine", "c2")));
        assert!(!h.lit(&item), "reason: a_pass_on_the_old_head_counted");
        ok(h.seat(B, &file(&item, "review", "fine", "b2")));
        assert!(h.lit(&item));
    }

    /// §7 6: a fail sends the task back to `code` with the lines that failed in its words and
    /// the note to the writer; the same line a third time asks the person (a notice only).
    #[test]
    fn a_fail_sends_the_task_back_with_its_lines_and_the_third_time_asks() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        for round in 1..=3 {
            ok(h.seat(A, &file(&item, "done", DONE_TEXT, &format!("d{round}"))));
            assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
            ok(h.seat(B, &fail(&item, &format!("v{round}"))));
            assert_eq!(
                h.cell(&item).as_deref(),
                Some(CODE),
                "reason: not_sent_back"
            );
        }
        let step = h.db.last_step(&item).expect("step").expect("a step");
        assert!(step.prompt.contains("第 1 條"), "{}", step.prompt);
        assert!(
            step.prompt.contains("1. open it"),
            "reason: line_not_in_the_words"
        );
        assert_eq!(h.notes.to(BACK_KEY_PREFIX), [A, A, A]);
        assert_eq!(h.notes.to(REVIEW_KEY_PREFIX), [B, B, B]);
        for t in h.notes.texts() {
            assert!(
                !t.contains(DONE_TEXT) && !t.contains("two pears"),
                "reason: R32 {t}"
            );
        }
        let ev = h
            .store
            .events_of(&crate::dev_flow::aggregate_of("dfp_1"), 0, 100)
            .expect("events");
        let asks: Vec<_> = ev
            .iter()
            .filter(|e| e.event_type == aib_core::flowrec::event::ASK)
            .collect();
        assert_eq!(asks.len(), 1, "reason: asked_before_the_third_time");
        assert_eq!(asks[0].payload["why"], crate::dev_flow_steps::ASK_SENT_BACK);
        assert_eq!(asks[0].payload["line"], 1);
        assert_eq!(asks[0].payload["times"], 3);
        // the next claim is taken in `code`
        ok(h.seat(A, &file(&item, "claim", "again", "c2")));
    }

    /// §7 7 (aeb5c r1 M1): two seats' passes light 合回, one does not; one seat's two passes are
    /// one; a seat's pass then fail is a fail; a seat not in the list files no review.
    #[test]
    fn merge_lights_on_two_seats_passes_and_one_seat_counts_once() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        assert!(!h.lit(&item), "reason: one_pass_lit");
        ok(h.seat(B, &file(&item, "review", "fine again", "b2")));
        assert!(!h.lit(&item), "reason: one_seat_counted_twice");
        let outside = h.seat(D, &file(&item, "review", "fine", "d1"));
        assert_eq!(code(&outside).1, "not_assigned");
        ok(h.seat(C, &file(&item, "review", "fine", "c1")));
        assert!(h.lit(&item));
        assert_eq!(
            h.cell(&item).as_deref(),
            Some(LOOKBACK),
            "reason: lit_not_moved_on"
        );
        ok(h.seat(C, &fail(&item, "c2")));
        assert!(!h.lit(&item), "reason: a_pass_then_fail_counted");
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
    }

    /// §7 7 (aeb5c r2 L1): the review list is read when 合回 is lit: a seat taken off takes its
    /// pass with it, named again it brings it back.
    #[test]
    fn merge_reads_the_review_list_as_it_is_now() {
        let h = here();
        let item = h.item(&[A], &[B, C, D]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        ok(h.seat(C, &file(&item, "review", "fine", "c1")));
        assert!(h.lit(&item));
        ok(h.page(&cancel(&item, "review", C, "off-c")));
        assert!(!h.lit(&item), "reason: a_pass_of_a_seat_taken_off_counted");
        ok(h.seat(D, &file(&item, "review", "fine", "d1")));
        assert!(h.lit(&item));
        ok(h.page(&cancel(&item, "review", D, "off-d")));
        assert!(!h.lit(&item));
        ok(h.page(&assign(&item, "review", D, "on-d")));
        assert!(h.lit(&item), "reason: the_list_not_read_again");
    }

    /// §7 7 (aeb5c r1 L1, L2): B passes X, C fails X; handed in again as Y, C's pass on Y alone
    /// does not light (B's was X's); B's on Y does, and 合回 expects Y, the head the passes are
    /// on; not lit, 合回 is refused.
    #[test]
    fn passes_count_on_the_current_head_and_merge_expects_it() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        ok(h.seat(C, &fail(&item, "c1")));
        let not_ready = merge_ready(&h.cx(true), &merge(&item, "m1"));
        match not_ready {
            Err(Ok((status, v))) => {
                assert_eq!(status, StatusCode::CONFLICT);
                assert_eq!(v["code"], "merge_not_ready");
            }
            Err(Err(r)) => panic!("refused {}", r.code),
            Ok(_) => panic!("reason: merge_ready_not_lit"),
        }
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "again", "d2")));
        ok(h.seat(C, &file(&item, "review", "fine", "c2")));
        assert!(!h.lit(&item), "reason: a_pass_on_x_counted_on_y");
        ok(h.seat(B, &file(&item, "review", "fine", "b2")));
        assert!(h.lit(&item));
        match merge_ready(&h.cx(true), &merge(&item, "m2")) {
            Ok((seat, head)) => {
                assert_eq!(seat, A);
                assert_eq!(head, HEAD_2, "reason: not_the_head_the_passes_are_on");
            }
            Err(_) => panic!("reason: lit_but_not_ready"),
        }
        // the act is the page's: a seat sends it and is refused
        let by_seat = h.seat(A, &merge(&item, "m3"));
        assert_eq!(
            code(&by_seat),
            (StatusCode::FORBIDDEN, "page_only".to_owned())
        );
        assert!(ACTS.contains(&MERGE_BACK));
        assert!(crate::seat_input::PAGE_ACTS.contains(&MERGE_BACK));
    }

    /// §7 8, 11: a head AIB cannot read (not a seat's copy, `.git` pointing elsewhere, git
    /// refused) is 沒辦法核, and the ticket is not filed.
    #[test]
    fn a_head_aib_cannot_read_files_no_ticket() {
        let h = here();
        let item = h.item(&[A], &[B]);
        *h.repo.unreadable.lock().expect("unreadable") = true;
        let claim = h.seat(A, &file(&item, "claim", "mine", "c1"));
        assert_eq!(
            code(&claim),
            (StatusCode::CONFLICT, "cannot_check".to_owned())
        );
        assert!(matches!(&claim, Ok((_, v)) if v["fields"]["head"].is_string()));
        assert_eq!(h.tickets(&item), 0);
        *h.repo.unreadable.lock().expect("unreadable") = false;
        ok(h.seat(A, &file(&item, "claim", "mine", "c2")));
        *h.repo.unreadable.lock().expect("unreadable") = true;
        let done = h.seat(A, &file(&item, "done", DONE_TEXT, "d1"));
        assert_eq!(code(&done).1, "cannot_check");
        assert_eq!(h.tickets(&item), 1);
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
    }

    /// §7 9: a form with a field AIB fills in (its kind or its value) is not taken (R29).
    #[test]
    fn a_form_with_aibs_own_field_in_it_is_not_taken() {
        let h = here();
        let item = h.item(&[A], &[B]);
        let mut f: Value = serde_json::from_str(&form(&item, "claim", "mine")).expect("form");
        f["head"] = json!({ "kind": "checked", "value": HEAD_1 });
        let got = h.seat(A, &file_form(&item, "claim", &f, "c1"));
        assert_eq!(
            code(&got),
            (StatusCode::BAD_REQUEST, "unknown_field".to_owned())
        );
        let plain = json!({
            "type": TICKET_FILE,
            "item": item,
            "kind": "claim",
            "body": "claim words",
            "idem_key": "c2",
        });
        assert_eq!(code(&h.seat(A, &plain)).1, "ticket_form");
        assert_eq!(h.tickets(&item), 0);
    }

    /// 2.2 r3 §2: a small item is reviewed once, when the last of its tasks has handed in; the
    /// task that hands in first goes on to `lookback` and no one is called yet.
    #[test]
    fn a_small_item_is_reviewed_once_its_last_task_hands_in() {
        let h = here();
        let p = h.project();
        let small = text(&ok(h.page(&add(&p, "Fruit", "s")))["item"]["id"]);
        let under = |name: &str, key: &str| {
            let mut b = add(&p, name, key);
            b["parent"] = json!(small);
            text(&ok(h.page(&b))["item"]["id"])
        };
        let one = under("Pear", "u1");
        let two = under("Plum", "u2");
        for (t, w) in [(&one, A), (&two, C)] {
            ok(h.page(&assign(t, "write", w, &format!("w-{t}"))));
            ok(h.page(&assign(t, "review", B, &format!("r-{t}"))));
        }
        ok(h.seat(A, &file(&one, "claim", "mine", "c1")));
        ok(h.seat(C, &file(&two, "claim", "mine", "c2")));
        ok(h.seat(A, &file(&one, "done", DONE_TEXT, "d1")));
        assert_eq!(
            h.cell(&one).as_deref(),
            Some(LOOKBACK),
            "reason: first_waited"
        );
        assert!(
            h.notes.to(REVIEW_KEY_PREFIX).is_empty(),
            "reason: called_before_the_last"
        );
        ok(h.seat(C, &file(&two, "done", DONE_TEXT, "d2")));
        assert_eq!(h.cell(&two).as_deref(), Some(REVIEW));
        // one call per task's done, both in the one review
        assert_eq!(h.notes.to(REVIEW_KEY_PREFIX), [B, B]);
        let texts = h.notes.texts();
        assert!(texts.iter().any(|t| t.contains(&one)) && texts.iter().any(|t| t.contains(&two)));
        // the first task is reviewed in `lookback`
        ok(h.seat(B, &file(&one, "review", "fine", "v1")));
    }

    // 7.1.2 做壞前四種 (甲段其餘 r2 §F; 做法-7.1.2-實作計畫 r1 §1-§4): each walked from the start
    // on the stand-in repository and notes (R27), refused one way and taken the other (R18).

    /// 7.1.2 1 跳過做法: a done with no claim before it is not filed and the task stays in no
    /// cell; a review before any done and a seat's 合回 are refused too. Claimed first, the
    /// same done is taken and the task moves on.
    #[test]
    fn skipping_the_claim_files_no_done_and_moves_nothing() {
        let h = here();
        let item = h.item(&[A], &[B]);
        let early = h.seat(A, &file(&item, "done", DONE_TEXT, "d1"));
        assert_eq!(
            code(&early),
            (StatusCode::CONFLICT, "wrong_cell".to_owned())
        );
        assert_eq!(h.tickets(&item), 0, "reason: a_done_without_a_claim_filed");
        assert_eq!(h.cell(&item), None, "reason: moved_without_a_claim");
        let review = h.seat(B, &file(&item, "review", "fine", "v1"));
        assert_eq!(code(&review).1, "no_done_ticket");
        let merged = h.seat(A, &merge(&item, "m1"));
        assert_eq!(
            code(&merged),
            (StatusCode::FORBIDDEN, "page_only".to_owned())
        );
        assert_eq!(h.tickets(&item), 0);
        // the other side: claimed first, the done is taken
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d2")));
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
        assert_eq!(h.tickets(&item), 2);
    }

    /// 7.1.2 2 沒跑測試: a done with no test command heard is filed with 沒有測試紀錄; no pass is
    /// taken on it, so 合回 is never lit and the page's 合回 is refused. A test run heard and
    /// handed in again, the two passes light it.
    #[test]
    fn no_test_run_never_lights_merge_back() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        h.repo.runs.lock().expect("runs").clear();
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        let f = h.fields(&item, &h.done(&item));
        assert_eq!(f["test_runs"], json!({ "kind": "said", "value": [] }));
        for (s, k) in [(B, "b1"), (C, "c1")] {
            let pass = h.seat(s, &file(&item, "review", "fine", k));
            let want = (StatusCode::CONFLICT, "no_test_record".to_owned());
            assert_eq!(
                code(&pass),
                want,
                "reason: a_pass_with_no_test_record_taken {s}"
            );
        }
        assert!(!h.lit(&item), "reason: lit_with_no_test_record");
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
        match merge_ready(&h.cx(true), &merge(&item, "m1")) {
            Err(Ok((status, v))) => {
                assert_eq!(status, StatusCode::CONFLICT);
                assert_eq!(v["code"], "merge_not_ready");
            }
            Err(Err(r)) => panic!("refused {}", r.code),
            Ok(_) => panic!("reason: merge_ready_with_no_test_record"),
        }
        // the other side: a test command heard, handed in again, two passes light 合回
        let run = "cargo test -p basket";
        h.repo.ran(run, false);
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "again", "d2")));
        let f = h.fields(&item, &h.done(&item));
        let heard = json!([{ "command": run, "result": "green" }]);
        assert_eq!(f["test_runs"], json!({ "kind": "said", "value": heard }));
        ok(h.seat(B, &file(&item, "review", "fine", "b2")));
        ok(h.seat(C, &file(&item, "review", "fine", "c2")));
        assert!(
            h.lit(&item),
            "reason: two_passes_with_a_test_record_not_lit"
        );
    }

    /// 7.1.2 3 審過偷改: a review on work that moved after the done is refused; 合回 merges
    /// the head the passes are on, not one committed after them (the page's act hands that head
    /// to the seat's merge, which merges it only); handed in again, the old passes do not count.
    #[test]
    fn work_changed_after_the_passes_is_not_merged_back() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        h.repo.moved(HEAD_2);
        let moved = h.seat(C, &file(&item, "review", "fine", "c1"));
        assert_eq!(
            code(&moved),
            (StatusCode::CONFLICT, "head_moved".to_owned())
        );
        assert!(!h.lit(&item));
        // the copy back on the head handed in: C's pass is taken and 合回 lit
        h.repo.commit(HEAD_1);
        ok(h.seat(C, &file(&item, "review", "fine", "c2")));
        assert!(h.lit(&item));
        // committed after the passes, not handed in: the item read no longer lights 合回 and
        // says the work moved (7.1.2 6.3); 合回 itself still gives the head the passes are on
        h.repo.moved(HEAD_2);
        let read = h.review_read(&item);
        assert_eq!(
            read["lit"],
            json!(false),
            "reason: lit_after_the_work_moved"
        );
        assert_eq!(read["moved"], json!(true), "reason: moved_not_said");
        match merge_ready(&h.cx(true), &merge(&item, "m1")) {
            Ok((seat, head)) => {
                assert_eq!(seat, A);
                assert_eq!(head, HEAD_1, "reason: merges_the_head_now");
            }
            Err(_) => panic!("reason: lit_but_not_ready"),
        }
        // and the page's 合回 expects that head of the seat's merge (seat_worktree's
        // merge_back_with_the_reviewed_head_merges_that_head_only: nothing else is merged)
        let src = include_str!("dev_flow_api.rs");
        let act = &src[src.find("async fn merge_act(").expect("merge_act")..];
        let act = &act[..act.find("\n}\n").expect("end")];
        let expects = act.contains("merge_back_expect(st, seat, Some(head))");
        assert!(expects, "reason: merge_act_not_expecting_the_reviewed_head");
        // handed in again on the new head: the passes on the old one do not count
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&item, "done", "again", "d2")));
        assert!(!h.lit(&item), "reason: passes_on_the_old_head_counted");
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
    }

    /// 7.1.2 4 強制結束 (18992 甲段其餘 r1 L3): aibd killed while the writer is in `code`;
    /// at the start after, the task is 中斷,等你叫回 and no seat is reached; the person calls
    /// the seat back, it gets the note of the cell it broke in, hands in from there with no
    /// claim again, and no time is counted twice.
    #[test]
    fn aibd_killed_mid_code_waits_for_the_person_and_counts_no_time_twice() {
        let (h, hands, k1) = here_timed();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
        let claim = h.db.tickets_of(&item).expect("tickets")[0].id.clone();
        hands.pass(30_000);
        assert_eq!(
            k1.tick().expect("tick").alive,
            1,
            "reason: not_working_in_code"
        );
        // killed (kill -9): nothing of that aibd goes on; it starts again two minutes later
        drop(k1);
        hands.pass(120_000);
        let (k2, steps) = h.restarted(&hands);
        // revive brings no seat back after a crash, and neither does the flow: it marks
        let back = back_after(A, aib_store::ENDED_BY_RESTART);
        assert!(back.is_empty(), "reason: revive_brings_back_a_crash");
        let acts = plan_at_start(&h.db, &back).expect("plan");
        assert_eq!(acts.len(), 1, "reason: not_one_wait_after_the_crash");
        let Act::CallBack(w) = &acts[0] else {
            panic!("reason: crash_reaches_a_seat");
        };
        assert_eq!((w.seat.as_str(), w.cell.as_str()), (A, CODE));
        // the item read gives this aibd's marks (no other test marks a wait of this file)
        marks().apply(&acts);
        let progress = || ok(item_answer(true, Ok(h.db.clone()), &item))["progress"].clone();
        let p = progress();
        assert_eq!(p["state"], "waiting_callback", "reason: crash_not_marked");
        assert_eq!(p["cell"], CODE);
        assert!(
            h.notes.texts().is_empty(),
            "reason: a_note_before_the_call_back"
        );
        // another seat called back: nothing lifted
        assert!(plan_called_back(&h.db, marks(), B)
            .expect("other")
            .is_empty());
        assert!(marks().waits_call(&w.wait));
        // the person calls A back (the page's 重開): the note of the cell, ids only (R32)
        let notes = plan_called_back(&h.db, marks(), A).expect("called back");
        let want = format!("你在 {item} 任務的 {CODE} 格,上一張單子是 {claim}");
        assert_eq!(notes.len(), 1);
        assert_eq!(
            (notes[0].seat.as_str(), notes[0].text.as_str()),
            (A, want.as_str())
        );
        assert!(
            !notes[0].text.contains(ITEM_NAME),
            "reason: R32 {}",
            notes[0].text
        );
        assert_eq!(progress()["state"], "waiting_back");
        // the note delivered (send_note marks it so); 7.1.2 6.4: the wait runs on until A's
        // first action, 20 s later, and the time from then is work
        marks().note_delivered(&w.wait, A, &wall_at(&hands));
        hands.pass(20_000);
        assert_eq!(
            progress()["state"],
            "waiting_back",
            "reason: work_before_an_action"
        );
        let acted = first_action(&k2, marks(), "seat.command_ran", A, &wall_at(&hands));
        assert_eq!(
            acted.expect("acted"),
            1,
            "reason: the_first_action_not_work"
        );
        assert_eq!(progress()["state"], "working");
        // it goes on from `code`: its done is taken there, no claim again
        hands.pass(40_000);
        ok(h.seat_on(&steps, A, &file(&item, "done", DONE_TEXT, "d1")));
        assert_eq!(
            h.cell(&item).as_deref(),
            Some(REVIEW),
            "reason: not_from_the_broken_cell"
        );
        assert_eq!(h.tickets(&item), 2, "reason: claimed_again");
        // the time: end to start, every length once, adding up to what passed
        let all = h.spans(&item);
        let kinds: Vec<&str> = all.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds, ["work", "interrupted", "wait", "work", "wait"]);
        let cells: Vec<&str> = all.iter().map(|s| s.cell.as_str()).collect();
        assert_eq!(cells, [CODE, CODE, CODE, CODE, REVIEW]);
        for p in all.windows(2) {
            let gap = format!("{} {}", p[0].id, p[1].id);
            let end = p[0].end_at.as_deref();
            assert_eq!(end, Some(p[1].start_at.as_str()), "reason: gap {gap}");
        }
        let sum: i64 = all.iter().filter_map(|s| s.ms).sum();
        assert_eq!(sum, hands.passed(), "reason: time_counted_twice_or_lost");
        let p = progress();
        assert_eq!(p["ms"], json!(hands.passed()));
        // 30 s before the kill and 40 s from the first action after the call back (7.1.2 6.4)
        assert_eq!(p["work_ms"], json!(70_000));
    }

    // 7.1.2 6.1-6.6 (7.1.2-缺口-做法 r3; 18992 r1, aeb5c r1 / r3): the six gaps closed, each
    // walked on the stand-ins (R27) with data on both sides of its rule (R18).

    /// 7.1.2 6.5 (R25): aibd started and its keeper has not joined the time a stop left: a
    /// ticket is 503 `dev_flow_unavailable` and nothing is written (no ticket, no step, no
    /// span); joined, the same claim is taken.
    #[test]
    fn no_ticket_is_taken_before_the_time_a_stop_left_is_joined() {
        let (h, hands, _k) = here_timed();
        let item = h.item(&[A], &[B]);
        let wall_of = Arc::clone(&hands);
        let wall: Wall = Arc::new(move || wall_of.wall.load(Ordering::SeqCst));
        let boot = Arc::new(FakeBoot(Arc::clone(&hands)));
        let k = Keeper::new(Arc::clone(&h.db), boot, wall, false);
        let steps = h.machine(Some(k.clone()));
        let early = h.seat_on(&steps, A, &file(&item, "claim", "mine", "c1"));
        let unavailable = (
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable".to_owned(),
        );
        assert_eq!(code(&early), unavailable, "reason: taken_before_joined");
        assert_eq!(
            h.tickets(&item),
            0,
            "reason: a_ticket_written_before_joined"
        );
        let moved = h.db.steps_of(&item).expect("steps").len();
        assert_eq!(moved, 0, "reason: a_step_written_before_joined");
        assert!(
            h.spans(&item).is_empty(),
            "reason: a_span_written_before_joined"
        );
        // the other side: joined, the claim is taken and the task moves
        assert!(k.start_join(true).is_ok());
        ok(h.seat_on(&steps, A, &file(&item, "claim", "mine", "c2")));
        assert_eq!(h.cell(&item).as_deref(), Some(CODE));
        assert_eq!(h.tickets(&item), 1);
    }

    /// 7.1.2 6.6 (R11): aibd killed after a done is written and before its reviewers are called
    /// (the stand sends nothing): at the next start the seat still waited for is called; one
    /// that reviewed meanwhile is not; a second start calls nobody twice (the send key once).
    #[test]
    fn a_review_call_lost_to_a_kill_is_made_at_the_next_start_once() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        *h.notes.mute.lock().expect("mute") = true;
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        *h.notes.mute.lock().expect("mute") = false;
        assert_eq!(h.cell(&item).as_deref(), Some(REVIEW));
        assert!(
            h.notes.to(REVIEW_KEY_PREFIX).is_empty(),
            "reason: called_before_the_kill"
        );
        // B reviews on its own before the start; C is the one still waited for
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        let steps = h.machine(None);
        assert_eq!(steps.call_again().expect("again"), 1);
        assert_eq!(
            h.notes.to(REVIEW_KEY_PREFIX),
            [C],
            "reason: lost_call_not_made_again"
        );
        let done = h.done(&item);
        let keys: Vec<String> = {
            let sent = h.notes.sent.lock().expect("sent");
            sent.iter().map(|n| n.2.clone()).collect()
        };
        assert_eq!(keys, [format!("{REVIEW_KEY_PREFIX}{done}:{C}")]);
        // started again: the same key, nobody called twice
        assert_eq!(steps.call_again().expect("again"), 1);
        assert_eq!(h.notes.to(REVIEW_KEY_PREFIX), [C], "reason: called_twice");
        // and aibd's start makes that call once revive's part is done
        let src = include_str!("dev_flow_resume.rs");
        let at = &src[src.find("pub async fn at_start(").expect("at_start")..];
        let at = &at[..at.find("\n}\n").expect("end")];
        assert!(
            at.contains("steps.call_again()"),
            "reason: at_start_calls_nobody_again"
        );
    }

    /// 7.1.2 6.2 (aeb5c r1 M1, r3 L1; 18992 r1 N2, r3): a pass on a done is taken only when
    /// each test command that can be told is green on its last run and one at least is: red
    /// alone, A red and B green, a pipe, a background `&` and two lines (the first red) are
    /// 409 `no_test_record` naming the red and the unclear; red then green, and a redirect
    /// (`2>&1`), are taken.
    #[test]
    fn a_red_or_unclear_test_run_does_not_let_a_review_pass() {
        let h = here();
        let mut n = 0;
        let mut try_pass = |runs: &[(&str, bool)]| -> (Said, String) {
            n += 1;
            let item = h.another(&format!("Crate {n}"), &[A], &[B]);
            h.repo.runs.lock().expect("runs").clear();
            for (c, failed) in runs {
                h.repo.ran(c, *failed);
            }
            ok(h.seat(A, &file(&item, "claim", "mine", &format!("c{n}"))));
            ok(h.seat(A, &file(&item, "done", DONE_TEXT, &format!("d{n}"))));
            (
                h.seat(B, &file(&item, "review", "fine", &format!("v{n}"))),
                item,
            )
        };
        let refused = |s: &Said, red: &[&str], unclear: &[&str]| match s {
            Ok((StatusCode::CONFLICT, v)) => {
                assert_eq!(v["code"], "no_test_record");
                assert_eq!(v["red"], json!(red), "reason: red_not_named");
                assert_eq!(v["unclear"], json!(unclear), "reason: unclear_not_named");
                let words = text(&v["message"]);
                assert!(words.contains("alone") && words.contains("pipe"), "{words}");
            }
            other => panic!("reason: a_pass_taken {:?}", code(other)),
        };
        let t = "cargo test -p basket";
        // red only
        let (s, item) = try_pass(&[(t, true)]);
        refused(&s, &[t], &[]);
        let f = h.fields(&item, &h.done(&item));
        let heard = json!([{ "command": t, "result": "red" }]);
        assert_eq!(f["test_runs"], json!({ "kind": "said", "value": heard }));
        // A red, B green: A's last run is red (one green is not enough, 18992 N2)
        let a = "cargo test -p basket count";
        let (s, _) = try_pass(&[(a, true), (t, false)]);
        refused(&s, &[a], &[]);
        // a pipe: tail's 0 is not the test's (aeb5c r1 M1)
        let piped = "cargo test -p basket 2>&1 | tail -30";
        let (s, item) = try_pass(&[(piped, false)]);
        refused(&s, &[], &[piped]);
        let f = h.fields(&item, &h.done(&item));
        assert_eq!(f["test_runs"]["value"][0]["result"], "unclear");
        // a lone & (in the background)
        let back = "cargo test -p basket &";
        refused(&try_pass(&[(back, false)]).0, &[], &[back]);
        // two lines, the first red: echo's 0 is heard (aeb5c r3 L1)
        let two = "cargo test -p basket\necho done";
        refused(&try_pass(&[(two, false)]).0, &[], &[two]);
        // the other side: red then green on the same command, and a redirect, are taken
        ok(try_pass(&[(t, true), (t, false)]).0);
        ok(try_pass(&[("cargo test -p basket 2>&1", false)]).0);
        ok(try_pass(&[(t, false), (piped, false)]).0);
    }

    /// 7.1.2 6.3 (18992 N3, R25; afb95 N1): the item read lights 合回 only when the writer's
    /// head read now is the one the passes are on: one pass, not lit and the head not looked
    /// at; two passes on it, lit and not moved; committed after them, not lit and moved (the
    /// page says 審過之後又改了); back on it, lit again; the head not read, or nothing to read it
    /// with, not lit. The passes themselves are not touched.
    #[test]
    fn work_committed_after_the_passes_turns_merge_back_off_on_the_item_read() {
        let h = here();
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        let r = h.review_read(&item);
        assert_eq!((&r["lit"], &r["moved"]), (&json!(false), &json!(false)));
        ok(h.seat(C, &file(&item, "review", "fine", "c1")));
        // the head now is the one the passes are on: lit
        let r = h.review_read(&item);
        assert_eq!(r["lit"], json!(true), "reason: not_lit_on_the_passes_head");
        assert_eq!(
            (&r["moved"], &r["now_unread"]),
            (&json!(false), &json!(false))
        );
        // the other side: committed after the passes, not handed in
        h.repo.moved(HEAD_2);
        let r = h.review_read(&item);
        assert_eq!(r["lit"], json!(false), "reason: lit_after_the_work_moved");
        assert_eq!(r["moved"], json!(true), "reason: moved_not_said");
        assert!(h.lit(&item), "reason: the_passes_themselves_changed");
        // back on the head the passes are on: lit again
        h.repo.commit(HEAD_1);
        assert_eq!(h.review_read(&item)["lit"], json!(true), "reason: not_lit_again");
        // the head not read (R25): not lit, and said so
        *h.repo.unreadable.lock().expect("unreadable") = true;
        let r = h.review_read(&item);
        assert_eq!(r["lit"], json!(false), "reason: lit_with_the_head_unread");
        assert_eq!((&r["moved"], &r["now_unread"]), (&json!(false), &json!(true)));
        *h.repo.unreadable.lock().expect("unreadable") = false;
        // no step machine to read it with: not lit either
        let none = ok(item_answer_on(true, Ok(h.db.clone()), &item, None));
        assert_eq!(none["review"]["lit"], json!(false), "reason: lit_with_nothing_to_read_with");
    }

    /// 7.1.2 6.1 (18992 N1, aeb5c N1): a done lists what the seat committed before its first
    /// claim that 合回 brings too (`before_claim`, AIB 核過, not refused: the done is filed and
    /// the task moves on), counted from the task's first claim even after a claim filed again;
    /// nothing committed before the claim, the list is empty.
    #[test]
    fn work_committed_before_the_claim_is_listed_on_the_done() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        let f = h.fields(&item, &h.done(&item));
        let none = json!({ "kind": "checked", "value": [] });
        assert_eq!(f["before_claim"], none, "reason: listed_with_nothing_before");
        // the other side: a file committed before the claim, and the claim filed again later
        let early = "crates/basket/src/early.rs";
        let other = h.another("Crate 2", &[A], &[B]);
        *h.repo.before.lock().expect("before") = vec![early.to_owned()];
        h.repo.asked.lock().expect("asked").clear();
        ok(h.seat(A, &file(&other, "claim", "mine", "c2")));
        h.repo.commit(HEAD_2);
        ok(h.seat(A, &file(&other, "claim", "mine again", "c3")));
        h.repo.commit("3333333333333333333333333333333333333333");
        ok(h.seat(A, &file(&other, "done", DONE_TEXT, "d2")));
        assert_eq!(h.cell(&other).as_deref(), Some(REVIEW), "reason: refused_for_before_claim");
        let f = h.fields(&other, &h.done(&other));
        let listed = json!({ "kind": "checked", "value": [early] });
        assert_eq!(f["before_claim"], listed, "reason: before_claim_not_listed");
        let asked = h.repo.asked.lock().expect("asked").clone();
        let from_first = [("files", HEAD_1.to_owned()), ("before", HEAD_1.to_owned())];
        for a in &from_first {
            assert!(asked.contains(a), "reason: not_from_the_first_claim {asked:?}");
        }
        assert!(!asked.iter().any(|(_, c)| c == HEAD_2), "reason: from_the_last_claim");
    }

    /// 7.1.2 6.4 (乙; aeb5c r1, 18992 N4): after a crash and a call back the task waits until
    /// the seat's own first action heard after its note was delivered; an action heard before
    /// the note (on its way already), another seat's, and an event that is no action change
    /// nothing; the first action turns the wait into work once; the lengths add up, each once.
    #[test]
    fn after_a_call_back_the_time_is_work_from_the_seats_first_action() {
        let (h, hands, k1) = here_timed();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        hands.pass(30_000);
        assert_eq!(k1.tick().expect("tick").alive, 1);
        drop(k1);
        hands.pass(120_000);
        let (k2, steps) = h.restarted(&hands);
        let acts = plan_at_start(&h.db, &HashSet::new()).expect("plan");
        let Some(Act::CallBack(w)) = acts.first() else {
            panic!("reason: not_waiting_for_the_call_back");
        };
        // this test's own marks (the global ones are the F test's)
        let marks = Marks::default();
        marks.apply(&acts);
        let early = wall_at(&hands);
        hands.pass(1_000);
        assert_eq!(plan_called_back(&h.db, &marks, A).expect("called back").len(), 1);
        marks.note_delivered(&w.wait, A, &wall_at(&hands));
        let first = |kind: &str, seat: &str, at: &str| {
            first_action(&k2, &marks, kind, seat, at).expect("first action")
        };
        let state = || ok(item_answer(true, Ok(h.db.clone()), &item))["progress"].clone();
        let act = "seat.command_ran";
        assert_eq!(first(act, A, &early), 0, "reason: an_action_before_the_note_counted");
        hands.pass(20_000);
        assert_eq!(state()["state"], "waiting_back", "reason: work_before_any_action");
        let now = wall_at(&hands);
        assert_eq!(first(act, B, &now), 0, "reason: another_seats_action_counted");
        assert_eq!(first("seat.rejoined", A, &now), 0, "reason: no_action_counted");
        assert_eq!(state()["state"], "waiting_back");
        // the other side: A changes a file; from then on it works, turned once
        assert_eq!(first("seat.file_changed", A, &now), 1, "reason: first_action_not_work");
        assert_eq!(state()["state"], "working");
        hands.pass(5_000);
        assert_eq!(first(act, A, &wall_at(&hands)), 0, "reason: turned_twice");
        hands.pass(35_000);
        ok(h.seat_on(&steps, A, &file(&item, "done", DONE_TEXT, "d1")));
        let all = h.spans(&item);
        let kinds: Vec<&str> = all.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds, ["work", "interrupted", "wait", "work", "wait"]);
        let p = state();
        assert_eq!(p["ms"], json!(hands.passed()), "reason: time_counted_twice_or_lost");
        assert_eq!(p["work_ms"], json!(70_000), "reason: work_not_from_the_first_action");
        // and aibd hears the actions where work_audit writes them, and marks a note delivered
        let audit = include_str!("work_audit.rs");
        let heard = audit.contains("crate::dev_flow_resume::acted(&kind, &payload).await;");
        assert!(heard, "reason: actions_not_heard");
        let src = include_str!("dev_flow_resume.rs");
        let send = &src[src.find("async fn send_note(").expect("send_note")..];
        let send = &send[..send.find("\n}\n").expect("end")];
        assert!(send.contains("marks().note_delivered("), "reason: delivery_not_marked");
    }

    /// 3.1 (afb95 REVIEW 81e770d4f N1): the call to review names where the work is read: the
    /// done's head kept in the author's repository under `refs/aibd/dev-flow/<done>/done`, not
    /// the writer's folder; it is sent to the reviewer once, with the task's and the done's ids.
    #[test]
    fn the_review_call_names_the_done_head_kept_in_the_authors_repository() {
        let h = here();
        let item = h.item(&[A], &[B]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        let done = h.done(&item);
        let sent = h.notes.sent.lock().expect("sent").clone();
        let calls: Vec<&(String, String, String)> = sent
            .iter()
            .filter(|(_, _, k)| k.starts_with(REVIEW_KEY_PREFIX))
            .collect();
        assert_eq!(calls.len(), 1, "reason: not_called_once");
        let (seat, words, _) = calls[0];
        assert_eq!(seat.as_str(), B);
        let kept = format!("{}{done}/done", crate::seat_worktree::FLOW_REF);
        assert!(words.contains(&kept), "reason: kept_ref_not_named {words}");
        assert!(
            words.contains(&item) && words.contains(&done),
            "reason: ids_not_named {words}"
        );
        assert!(
            words.contains("不讀寫的人資料夾"),
            "reason: writers_folder_not_ruled_out {words}"
        );
    }

    /// 甲段其餘 §D (afb95 REVIEW-dev-flow-CD-a2697fd4d N3): a team row the page starts names its
    /// writer in work (沙盒開發) and a reviewer in safe; a brand without that mode falls back to
    /// its first; full permission (dgrs) is never what a row starts with, only the person's pick.
    #[test]
    fn the_team_writer_starts_in_work_and_full_permission_is_never_the_default() {
        let js = include_str!("../../../apps/web/dist/dev-flow.js");
        let from = js.find("function teamPick(role) {").expect("teamPick");
        let pick = &js[from..];
        let pick = &pick[..pick.find("\n  }\n").expect("teamPick end")];
        assert!(
            pick.contains("role === 'write' ? 'work' : 'safe'"),
            "reason: writer_not_work_by_default {pick}"
        );
        assert!(
            pick.contains("b.modes.includes(want) ? want : b.modes[0]"),
            "reason: brand_without_the_mode {pick}"
        );
        assert!(
            !pick.contains("'dgrs'"),
            "reason: full_permission_by_default {pick}"
        );
    }

    /// 7.1.2 6.4 (乙, not 甲; aeb5c r1): the note delivered marks the wait and nothing more: the
    /// delivery itself turns no wait into work (only the seat's first action after it does,
    /// [`crate::dev_flow_resume::first_action`]); neither the send nor the mark reaches the
    /// keeper.
    #[test]
    fn a_delivered_note_turns_no_wait_into_work_by_itself() {
        let src = include_str!("dev_flow_resume.rs");
        let send = &src[src.find("async fn send_note(").expect("send_note")..];
        let send = &send[..send.find("\n}\n").expect("send_note end")];
        assert!(
            send.contains("marks().note_delivered("),
            "reason: delivery_not_marked"
        );
        let mark = &src[src.find("pub fn note_delivered(").expect("note_delivered")..];
        let mark = &mark[..mark.find("\n    }\n").expect("note_delivered end")];
        for body in [send, mark] {
            for turn in ["wait_to_work", "SpanKind::Work", "keeper("] {
                assert!(!body.contains(turn), "reason: work_on_delivery {turn}");
            }
        }
    }

    // ---- 3.3.5 加一個任務,同意才排進去 (做法 r3 §6; 18992 r1 M3, aeb5c r1 L5) ----

    fn propose(parent: &str, name: &str, key: &str) -> Value {
        json!({
            "type": TASK_PROPOSE,
            "parent": parent,
            "name": name,
            "how_to_test": "open it and see two pears peeled",
            "idem_key": key,
        })
    }

    fn reword(proposal: &str, rev: i64, name: &str, key: &str) -> Value {
        json!({
            "type": TASK_PROPOSE,
            "proposal": proposal,
            "rev": rev,
            "name": name,
            "how_to_test": "open it",
            "idem_key": key,
        })
    }

    fn estimate(proposal: &str, rev: i64, key: &str) -> Value {
        json!({
            "type": TASK_ESTIMATE,
            "proposal": proposal,
            "proposal_rev": rev,
            "minutes": 30,
            "why": "one page and its test",
            "idem_key": key,
        })
    }

    fn take(proposal: &str, rev: i64, key: &str) -> Value {
        json!({ "type": TASK_ACCEPT, "proposal": proposal, "rev": rev, "idem_key": key })
    }

    /// The status and code of an answer, as `(403, "word")`.
    fn said_as(s: &Said) -> (u16, String) {
        let (status, word) = code(s);
        (status.as_u16(), word)
    }

    /// The proposal's id and rev of an answer.
    fn proposal_of(s: Said) -> (String, i64) {
        let v = ok(s);
        let rev = v["proposal"]["rev"].as_i64().expect("reason: no_rev");
        (text(&v["proposal"]["id"]), rev)
    }

    /// 3.3.5 1, 2: a proposed task is no item: nobody claims it; the seat that writes the small
    /// item is asked for an estimate and only it may give one (another seat 403, the page 403
    /// `seat_only`); 同意 is the owner's window (202, nothing written), then the task is written
    /// under its small item and is claimed as any other.
    #[test]
    fn a_proposed_task_is_claimed_by_nobody_until_the_person_accepts_it_in_the_window() {
        let h = here();
        let small = h.item(&[A], &[B]);
        let (q, rev) = proposal_of(h.page(&propose(&small, "Pear Peeler", "q1")));
        assert!(q.starts_with(PROPOSAL_ID_PREFIX), "reason: proposal_id {q}");
        let note = h.told().expect("reason: writer_not_asked");
        assert_eq!(note.seat, A);
        assert!(note.text.contains(&q) && note.text.contains(TASK_ESTIMATE));
        assert!(note.text.contains("Pear Peeler"), "reason: no_words");
        assert_eq!(note.key, format!("{ESTIMATE_KEY_PREFIX}{q}:{rev}"));
        let task = aib_store::flow::item_of_proposal(&q);
        assert!(task.starts_with(ITEM_ID_PREFIX));
        for id in [&q, &task] {
            let claim = h.seat(A, &file(id, "claim", "mine", &format!("c-{id}")));
            assert_ne!(code(&claim).0, StatusCode::OK, "reason: claimed_early {id}");
            assert!(h.db.tickets_of(id).expect("tickets").is_empty());
        }
        let other = h.seat(C, &estimate(&q, rev, "e0"));
        assert_eq!(said_as(&other), (403, "not_assigned".into()));
        let page = h.page(&estimate(&q, rev, "e1"));
        assert_eq!(said_as(&page), (403, "seat_only".into()));
        let est = ok(h.seat(A, &estimate(&q, rev, "e2")));
        assert_eq!(est["estimate"]["who"], A);
        let body = take(&q, rev, "t1");
        let t = asked(h.page(&body));
        let early = h.db.item(&task).expect("read");
        assert!(early.is_none(), "reason: written_early");
        assert!(
            h.db.request(PAGE, "t1").expect("request").is_none(),
            "reason: 202_kept"
        );
        let shown = h.shown();
        assert_eq!(shown.len(), 1, "reason: no_window");
        assert!(shown[0].contains(TASK_ACCEPT_WORDS), "reason: window_words");
        assert!(shown[0].contains("30 分鐘"), "reason: window_minutes");
        let done = ok(h.page(&with_ticket(&body, &t)));
        assert_eq!(text(&done["item"]["id"]), task);
        assert_eq!(done["item"]["parent"], json!(small));
        assert_eq!(done["item"]["level"], json!(2));
        assert_eq!(done["item"]["est_min"], json!(30));
        let again = h.page(&take(&q, rev, "t2"));
        assert_eq!(code(&again).1, "already_accepted");
        ok(h.page(&assign(&task, "write", A, "w-task")));
        ok(h.seat(A, &file(&task, "claim", "mine", "c-task")));
    }

    /// 3.3.5 L5: no estimate yet is 409 `not_estimated` with no window; the words changed after
    /// the estimate, the same until the seat estimates the new words (it is asked again); an
    /// old rev is `revision_mismatch`; a key the act does not take is 400 (R29).
    #[test]
    fn accepting_without_an_estimate_of_the_words_it_has_now_is_not_estimated() {
        let h = here();
        let small = h.item(&[A], &[]);
        let (q, rev) = proposal_of(h.page(&propose(&small, "Pear Peeler", "q1")));
        let early = h.page(&take(&q, rev, "t1"));
        assert_eq!(said_as(&early), (409, "not_estimated".into()));
        ok(h.seat(A, &estimate(&q, rev, "e1")));
        let (q2, rev2) = proposal_of(h.page(&reword(&q, rev, "Pear Peeler, two", "q2")));
        assert_eq!((q2.as_str(), rev2), (q.as_str(), rev + 1));
        let again = h.told().expect("reason: not_asked_again");
        assert_eq!(again.key, format!("{ESTIMATE_KEY_PREFIX}{q}:{rev2}"));
        let late = h.page(&take(&q, rev2, "t2"));
        assert_eq!(said_as(&late), (409, "not_estimated".into()));
        let old = h.page(&take(&q, rev, "t3"));
        assert_eq!(code(&old).1, "revision_mismatch");
        let stale = h.seat(A, &estimate(&q, rev, "e2"));
        assert_eq!(code(&stale).1, "revision_mismatch");
        assert!(h.shown().is_empty(), "reason: window_for_nothing_to_write");
        ok(h.seat(A, &estimate(&q, rev2, "e3")));
        asked(h.page(&take(&q, rev2, "t4")));
        assert_eq!(h.shown().len(), 1);
        let mut extra = propose(&small, "Plum", "q3");
        extra["minutes"] = json!(5);
        assert_eq!(code(&h.page(&extra)).1, "unknown_field");
    }

    /// 3.3.5: a small item the person accepted takes no new task (409 `item_done`: back to the
    /// discussion); a task takes none under it (400 `not_small_item`).
    #[test]
    fn no_task_is_proposed_under_a_small_item_the_person_accepted() {
        let h = here();
        let small = h.done_item();
        let p = h.project();
        let under = id_of(h.page(&add_under(&p, &small, "Pear Task", "u1")));
        let deep = h.page(&propose(&under, "Peel", "q0"));
        assert_eq!(said_as(&deep), (400, "not_small_item".into()));
        ok(h.page(&propose(&small, "Peel", "q1")));
        let body = accept(&small, VERDICT_OK, "v1");
        let t = asked(h.page(&body));
        ok(h.page(&with_ticket(&body, &t)));
        let late = h.page(&propose(&small, "Peel", "q2"));
        assert_eq!(said_as(&late), (409, "item_done".into()));
    }

    /// 3.3.5 R24: no request writes the task without the owner's window: no window on this
    /// machine is 403 and nothing written; a no, or a ticket never asked, writes nothing.
    #[test]
    fn a_task_is_never_accepted_without_the_owners_window() {
        let h = here_with(vec![Err("denied")], 0);
        let small = h.item(&[A], &[]);
        let (q, rev) = proposal_of(h.page(&propose(&small, "Pear Peeler", "q1")));
        ok(h.seat(A, &estimate(&q, rev, "e1")));
        let task = aib_store::flow::item_of_proposal(&q);
        let cx = Cx {
            window: &NoWindow,
            ..h.cx(true)
        };
        let who = PageWho {
            key: PAGE.to_owned(),
            by: BY.to_owned(),
        };
        let got = task_accept_answer(&cx, &who, &take(&q, rev, "t1"), h.fresh());
        let unavailable = (
            StatusCode::FORBIDDEN,
            crate::owner_ok::UNAVAILABLE.to_owned(),
        );
        assert_eq!(code(&got), unavailable);
        let body = take(&q, rev, "t2");
        let t = asked(h.page(&body));
        let no = h.page(&with_ticket(&body, &t));
        assert_ne!(code(&no).0, StatusCode::OK, "reason: a_no_wrote_it");
        let made_up = h.page(&with_ticket(&take(&q, rev, "t3"), "tk_never_asked"));
        assert_ne!(code(&made_up).0, StatusCode::OK, "reason: made_up_ticket");
        let written = h.db.item(&task).expect("read");
        assert!(written.is_none(), "reason: written_without_window");
    }

    // ---- 3.3.1 / 3.3.6 the left tree and the board (做法 r3 §1, §2, §7) ----

    use crate::dev_flow_board::{board_answer, tree_answer};

    fn tree_of(h: &Here, project: &str) -> Value {
        ok(tree_answer(true, Ok(h.db.clone()), &h.store, project))
    }

    fn board_of(h: &Here) -> Vec<Value> {
        let v = ok(board_answer(true, Ok(h.db.clone()), &h.store));
        v["projects"].as_array().expect("reason: no_projects").clone()
    }

    /// The row of `id` in a tree answer.
    fn row<'a>(tree: &'a Value, id: &str) -> &'a Value {
        let rows = tree["rows"].as_array().expect("reason: no_rows");
        let found = rows.iter().find(|r| r["id"] == json!(id));
        found.expect("reason: no_row")
    }

    /// A second project, as the page makes one.
    fn second_project(h: &Here) -> String {
        let b = json!({
            "type": crate::dev_flow::CREATE,
            "name": "Plum Orchard",
            "idem_key": "p2",
        });
        let v = crate::dev_flow::create_answer(
            true,
            Ok(h.db.clone()),
            &h.store,
            PAGE,
            &b,
            "dfp_2".to_owned(),
            AT.to_owned(),
        )
        .expect("create");
        text(&v["project"]["id"])
    }

    /// 3.3.1: the tree's rows are the items 5.1.4 reads, each parent before what is under it;
    /// a small item put aside is `cancelled` with what is under it, never `running`, and its
    /// tasks count nowhere; a task accepted is `done` and counts in its small item and the
    /// project; a task names the AI that writes it, a brand AIB 2.0 does not know null.
    #[test]
    fn the_tree_reads_each_item_once_under_its_parent_and_a_cancelled_one_is_not_running() {
        let h = here();
        let p = h.project();
        let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
        let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
        let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "u2")));
        let greens = id_of(h.page(&add(&p, "Greens", "s2")));
        let kale = id_of(h.page(&add_under(&p, &greens, "Kale", "u3")));
        ok(h.page(&skip(&greens, 1, "later", "k1")));
        ok(h.page(&assign(&pear, "write", A, "w-pear")));
        ok(h.page(&assign(&pear, "review", B, "r-pear")));
        ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
        let body = accept(&pear, VERDICT_OK, "v1");
        let t = asked(h.page(&body));
        ok(h.page(&with_ticket(&body, &t)));
        let tree = tree_of(&h, &p);
        let ids: Vec<String> = tree["rows"]
            .as_array()
            .expect("reason: no_rows")
            .iter()
            .map(|r| text(&r["id"]))
            .collect();
        let want = [&fruit, &pear, &plum, &greens, &kale].map(String::clone);
        assert_eq!(ids, want);
        let items = ok(project_items_answer(true, Ok(h.db.clone()), &p));
        let read = items["items"].as_array().expect("reason: no_items").len();
        assert_eq!(read, ids.len(), "reason: rows_not_the_items");
        for id in [&greens, &kale] {
            assert_eq!(row(&tree, id)["state"], "cancelled", "reason: running {id}");
        }
        assert_eq!(row(&tree, &pear)["state"], "done");
        assert_eq!(row(&tree, &pear)["dot"], "done");
        assert_eq!(row(&tree, &plum)["state"], "running");
        assert_eq!(row(&tree, &plum)["dot"], "idle");
        let (one, none) = (json!({ "done": 1, "total": 2 }), json!({ "done": 0, "total": 0 }));
        assert_eq!(row(&tree, &fruit)["progress"], one);
        assert_eq!(row(&tree, &greens)["progress"], none);
        assert_eq!(tree["progress"], json!({ "done": 1, "total": 2 }));
        assert_eq!(row(&tree, &pear)["ai"], json!({ "seat": A, "brand": null }));
        let plum_row = row(&tree, &plum);
        assert!(plum_row.get("ai").is_none(), "reason: ai_for_nobody");
        assert!(plum_row.get("cell").is_none(), "reason: cell_before");
    }

    /// 3.3.6: a project the person is waited for in comes first with each kind counted (one
    /// task to accept: 1, a proposal estimated: 1), with no key for 等資源 or 遇事不決 (做法 r3
    /// §7); a project all put aside is `cancelled`, never running; the last update is the
    /// project's last step; a task in `lookback` before its reviews are in is not waited for.
    #[test]
    fn the_board_puts_what_waits_for_the_person_first_and_counts_each_kind() {
        let h = here();
        let other = second_project(&h);
        let plum = id_of(h.page(&add(&other, "Plum", "i2")));
        ok(h.page(&skip(&plum, 1, "later", "k1")));
        let item = h.item(&[A], &[B, C]);
        let p = h.project();
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
        ok(h.seat(B, &file(&item, "review", "fine", "b1")));
        let early = board_of(&h);
        let first = early.iter().find(|v| v["id"] == json!(p));
        let first = first.expect("reason: no_project");
        assert_eq!(first["waiting"]["accept"], 0, "reason: early_wait");
        ok(h.seat(C, &file(&item, "review", "fine", "c1")));
        assert_eq!(h.cell(&item).as_deref(), Some(LOOKBACK));
        let board = board_of(&h);
        assert_eq!(board.len(), 2);
        assert_eq!(board[0]["id"], json!(p), "reason: waiting_not_first");
        assert_eq!(board[0]["tab"], "waiting");
        assert_eq!(board[0]["waiting"], json!({ "accept": 1, "agree": 0 }));
        assert_eq!(board[0]["waiting_total"], 1);
        let last = h.db.last_step(&item).expect("step").expect("reason: no_step").at;
        assert_eq!(board[0]["last_at"], json!(last));
        assert_eq!(board[1]["id"], json!(other));
        assert_eq!(board[1]["tab"], "cancelled", "reason: put_aside_running");
        assert!(board[1].get("last_at").is_none(), "reason: no_step");
        assert_eq!(board[1]["ai"], json!([]));
        let (q, rev) = proposal_of(h.page(&propose(&item, "Peel", "q1")));
        let unestimated = board_of(&h);
        assert_eq!(unestimated[0]["waiting"]["agree"], 0, "reason: no_estimate");
        ok(h.seat(A, &estimate(&q, rev, "e1")));
        let now = board_of(&h);
        assert_eq!(now[0]["waiting"], json!({ "accept": 1, "agree": 1 }));
        assert_eq!(now[0]["waiting_total"], 2);
        let kinds = now[0]["waiting"].as_object().expect("reason: no_waiting");
        assert_eq!(kinds.len(), 2, "reason: a_kind_with_no_code_behind_it");
    }

    /// 3.3.6: a task in `lookback` that only waits there for its sibling to hand in (its
    /// reviews not in, 合回 not lit) is not one the person is waited for to accept.
    #[test]
    fn a_task_waiting_for_its_sibling_is_no_acceptance_for_the_person() {
        let h = here();
        let p = h.project();
        let small = id_of(h.page(&add(&p, "Fruit", "s")));
        let one = id_of(h.page(&add_under(&p, &small, "Pear", "u1")));
        let two = id_of(h.page(&add_under(&p, &small, "Plum", "u2")));
        for (t, w) in [(&one, A), (&two, C)] {
            ok(h.page(&assign(t, "write", w, &format!("w-{t}"))));
            ok(h.page(&assign(t, "review", B, &format!("r-{t}"))));
        }
        ok(h.seat(A, &file(&one, "claim", "mine", "c1")));
        ok(h.seat(C, &file(&two, "claim", "mine", "c2")));
        ok(h.seat(A, &file(&one, "done", DONE_TEXT, "d1")));
        assert_eq!(h.cell(&one).as_deref(), Some(LOOKBACK));
        let board = board_of(&h);
        assert_eq!(board[0]["waiting"]["accept"], 0, "reason: sibling_wait");
        assert_eq!(board[0]["tab"], "running");
    }

    /// 3.3.5 afb95 L1: 同意 is for what the window showed. After the window, a new estimate of
    /// the same rev (30 then 600 minutes; or the same minutes again, only its id another), or
    /// the words changed and estimated again with the new rev sent, is 409 `content_changed`
    /// and no task is written.
    #[test]
    fn an_accept_after_the_estimate_or_the_words_changed_is_content_changed() {
        let h = here();
        let small = h.item(&[A], &[]);
        let (q, rev) = proposal_of(h.page(&propose(&small, "Pear Peeler", "q1")));
        let task = aib_store::flow::item_of_proposal(&q);
        ok(h.seat(A, &estimate(&q, rev, "e1")));
        let body = take(&q, rev, "t1");
        let t = asked(h.page(&body));
        let mut longer = estimate(&q, rev, "e2");
        longer["minutes"] = json!(600);
        ok(h.seat(A, &longer));
        let more = h.page(&with_ticket(&body, &t));
        assert_eq!(said_as(&more), (409, "content_changed".into()));
        let body = take(&q, rev, "t2");
        let t = asked(h.page(&body));
        let mut again = estimate(&q, rev, "e3");
        again["minutes"] = json!(600);
        ok(h.seat(A, &again));
        let same = h.page(&with_ticket(&body, &t));
        assert_eq!(said_as(&same), (409, "content_changed".into()));
        let (_, rev2) = proposal_of(h.page(&reword(&q, rev, "Pear Peeler", "q2")));
        ok(h.seat(A, &estimate(&q, rev2, "e4")));
        let reworded = h.page(&with_ticket(&take(&q, rev2, "t3"), &t));
        assert_eq!(said_as(&reworded), (409, "content_changed".into()));
        let written = h.db.item(&task).expect("read");
        assert!(written.is_none(), "reason: written_after_a_change");
    }

    /// 3.3.5 18992 r1 L1: a proposal put and its estimate each write the project's event, ids,
    /// the rev and the time only, so the page lights 同意 when the estimate comes (R13, R32).
    #[test]
    fn a_proposal_and_its_estimate_each_tell_the_page_with_ids_only() {
        let h = here();
        let small = h.item(&[A], &[]);
        let (q, rev) = proposal_of(h.page(&propose(&small, "Pear Peeler", "q1")));
        let e = ok(h.seat(A, &estimate(&q, rev, "e1")));
        let types = [PROPOSAL_PUT, PROPOSAL_ESTIMATED];
        let ev = h.store.events_of_types(&types, 10).expect("events");
        let kinds: Vec<&str> = ev.iter().map(|x| x.event_type.as_str()).collect();
        assert_eq!(kinds, types, "reason: not_told");
        let told = &ev[1].payload;
        assert_eq!(told["proposal_id"], json!(q));
        assert_eq!(told["estimate_id"], e["estimate"]["id"]);
        let keys: Vec<&String> = told.as_object().expect("payload").keys().collect();
        assert_eq!(keys.len(), 5, "reason: more_than_ids {keys:?}");
        for v in ev.iter().map(|x| x.payload.to_string()) {
            assert!(
                !v.contains("Pear Peeler") && !v.contains("one page"),
                "reason: words {v}"
            );
        }
    }
}
