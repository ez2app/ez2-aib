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
//! **The cells** (builtin `一般開發`, version 1, the ones 3.1's tickets move): `claim` → `code`
//! (a claim), `code` → `review_other` or `lookback` (a done), back to `code` (a review that
//! fails), `review_other` → `lookback` (the reviews that light 合回). `plan` / `review_plan` and
//! the rulebooks' own order are 2.1 / 2.2's.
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
//! **A send-back** (§4): a review that fails moves its task back to `code`; the lines that failed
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
//! `review_calls`); another task moved meanwhile is `step_moved`. This build walks
//! `review_other` only (`RUN_KINDS`); a 補審 of it on a small item already waiting is walked
//! by [`Steps::walk_backfill`].

use crate::dev_flow::Refused;
use crate::dev_flow_api::RUN_PREFIX;
use crate::dev_flow_resource::{Before, Mover, Resource, Step};
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_tickets::{self as tk, Form, Inspect};
use crate::dev_flow_time::{Keeper, Planned, SpanAt};
use crate::seat_worktree::FlowHead;
use aib_core::flowrec::event::ASK;
use aib_core::flowrec::SpanKind;
use aib_store::flow::{
    builtin_cells, Cell, Filer, FlowDb, FlowRefused, FlowTable, ItemRow, NewCheck, ReviewCall,
    Role, Snapshot, StepRow, StepWrite, TicketExtra, TicketKind, TicketRow, UnitGate,
    BUILTIN_GENERAL, RULEBOOK_GENERAL,
};
use aib_store::{NewEvent, Store};
use axum::http::StatusCode;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// The cells 3.1's tickets move between (builtin 一般開發).
pub const CLAIM: &str = "claim";
pub const CODE: &str = "code";
pub const REVIEW: &str = "review_other";
pub const LOOKBACK: &str = "lookback";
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
/// The reason `dev_flow.ask` gives for a line sent back [`SENT_BACK_ASK`] times.
pub const ASK_SENT_BACK: &str = "sent_back_3";
/// The `event_id` of that ask is this and the failing review's id (one ask a review).
pub const ASK_EVENT_PREFIX: &str = "dev-flow:sent-back:";
/// A review call's send key: this, the done ticket and the seat (one call a done a seat).
pub const REVIEW_KEY_PREFIX: &str = "flow-review:";
/// A send-back note's send key: this and the failing review's id.
pub const BACK_KEY_PREFIX: &str = "flow-sendback:";

/// The flow's own voice to a seat (`system:flow`): aibd's [`AibdCall`], a stand-in in tests.
pub trait Call: Send + Sync {
    /// A note to `seat`, sent once under `key` (the inbox keeps it for a seat not running).
    fn note(&self, seat: &str, text: &str, key: &str);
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
    if let Some(r) = crate::dev_flow_resource::resource() {
        r.set_mover(Arc::clone(&s) as Arc<dyn Mover>);
    }
    let _ = STEPS.set(s);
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
    Err(answer(
        StatusCode::CONFLICT,
        "cannot_check",
        "AIB could not check this itself, so the ticket is not filed (沒辦法核)",
        json!({ "fields": fields }),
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
    pub now: &'a str,
}

/// A move from cell to cell, worked by `seat`: the span it begins and whether it may end the
/// seat's span on another task (a seat that took its next task is not pulled back by a review).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    from: String,
    to: String,
    seat: String,
}

impl Move {
    fn new(from: &str, to: &str, seat: &str) -> Move {
        Move {
            from: from.to_owned(),
            to: to.to_owned(),
            seat: seat.to_owned(),
        }
    }

    /// The writer works `code` and `lookback`; on `review_other` its task waits.
    fn kind(&self) -> SpanKind {
        if self.to == REVIEW {
            SpanKind::Wait
        } else {
            SpanKind::Work
        }
    }

    /// The writer's own ticket moved it (a claim, a done, a done handed in again): its span in
    /// hand ends here.
    fn steals(&self) -> bool {
        self.from == CLAIM || self.from == CODE || self.to == REVIEW
    }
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
}

/// What a ticket brings into its transaction ([`TicketExtra`]: the act adds a claim's need),
/// and what follows it ([`Steps::filed`]).
#[derive(Debug)]
pub struct Prepared {
    pub extra: TicketExtra,
    pub after: After,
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
    /// The seats in the review list with no review on this head yet (等 … 審).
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
    let Some(head) = check.and_then(|c| c.head) else {
        return Ok(out);
    };
    // aeb5c r2 L1: the review list as it is now, not as it was when each review was filed
    let reviewers = db.seats(item, Role::Review)?;
    let writers = db.seats(item, Role::Write)?;
    let who: HashMap<String, String> = db
        .tickets_of(item)?
        .into_iter()
        .map(|t| (t.id, t.who))
        .collect();
    let mut votes: Vec<(String, bool)> = Vec::new();
    for c in db.checks_of(item)?.iter().filter(|c| c.verdict.is_some()) {
        // aeb5c r1 L1: a pass on an older head is not a pass on this one
        if c.head.as_deref() != Some(head.as_str()) {
            continue;
        }
        let Some(seat) = who.get(&c.ticket) else {
            continue;
        };
        votes.push((seat.clone(), c.verdict.as_deref() == Some(tk::PASS)));
    }
    if let Some(v) = vote.filter(|v| v.head == head) {
        votes.push((v.seat.clone(), v.pass));
    }
    // (c) a seat's last review on this head is its only one
    let mut last: Vec<(String, bool)> = Vec::new();
    for (seat, pass) in votes {
        last.retain(|(s, _)| *s != seat);
        last.push((seat, pass));
    }
    let reviewed: Vec<String> = last.iter().map(|(s, _)| s.clone()).collect();
    out.passed = last
        .into_iter()
        .filter(|(_, pass)| *pass)
        .map(|(s, _)| s)
        // (b) in the review list now, and not who wrote it
        .filter(|s| reviewers.contains(s))
        .filter(|s| !writers.contains(s) && *s != writer && *s != done.who)
        .collect();
    out.waiting = reviewers
        .iter()
        .filter(|r| !writers.contains(r) && !reviewed.contains(r))
        .cloned()
        .collect();
    // (a) different seats, as many as the rules want
    out.lit = out.passed.len() >= out.need;
    out.head = Some(head);
    Ok(out)
}

/// How many times each line of 怎麼試 was sent back on `item` (by number, in number order).
pub fn sent_back(db: &FlowDb, item: &str) -> aib_store::Result<Vec<(i64, usize)>> {
    let fails: Vec<String> = db
        .checks_of(item)?
        .into_iter()
        .filter(|c| c.verdict.as_deref() == Some(tk::FAIL))
        .map(|c| c.ticket)
        .collect();
    let mut out: Vec<(i64, usize)> = Vec::new();
    for t in db
        .tickets_of(item)?
        .iter()
        .filter(|t| fails.contains(&t.id))
    {
        for n in tk::failed_of(&t.body) {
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
            db: p.db,
            store: p.store,
            keeper: p.keeper,
            resource: p.resource,
            inspect: p.inspect,
            call: p.call,
        })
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

    /// The task's last step (its cell is the step's `to`).
    fn last(&self, item: &str) -> Result<Option<StepRow>, Stop> {
        rd(self.db.last_step(item))
    }

    /// The tasks of the item's unit (2.2 r3 §2): the tasks under the same small item, not put
    /// aside; a task with no small item above it is its own unit.
    fn unit_of(&self, item: &ItemRow) -> aib_store::Result<Vec<ItemRow>> {
        let Some(parent) = &item.parent else {
            return Ok(vec![item.clone()]);
        };
        let Some(tree) = self.db.tree(&item.project)? else {
            return Ok(vec![item.clone()]);
        };
        let has_under = |id: &str| tree.items.iter().any(|i| i.parent.as_deref() == Some(id));
        Ok(tree
            .items
            .iter()
            .filter(|i| i.parent.as_deref() == Some(parent.as_str()) && i.skip_at.is_none())
            .filter(|i| !has_under(&i.id))
            .cloned()
            .collect())
    }

    /// Every other task of the unit has handed in (its cell past `code`): this done asks review.
    fn unit_handed_in(&self, item: &ItemRow) -> Result<bool, Stop> {
        for t in rd(self.unit_of(item))? {
            if t.id == item.id {
                continue;
            }
            let cell = self.last(&t.id)?.map(|s| s.to_cell);
            if !matches!(cell.as_deref(), Some(REVIEW) | Some(LOOKBACK)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The tasks of the item's project the seat writes and has not handed in (in `code`).
    fn open_elsewhere(&self, item: &ItemRow, seat: &str) -> Result<Vec<String>, Stop> {
        let Some(tree) = rd(self.db.tree(&item.project))? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for other in tree.items.iter().filter(|i| i.id != item.id) {
            let cell = self.last(&other.id)?.map(|s| s.to_cell);
            if cell.as_deref() != Some(CODE) {
                continue;
            }
            if rd(self.db.seats(&other.id, Role::Write))?
                .iter()
                .any(|s| s == seat)
            {
                out.push(other.id.clone());
            }
        }
        Ok(out)
    }

    /// The wait for space before a move (3.4.0): `false` when the task is held (the move is
    /// made by [`Mover::move_on`] once there is room). Not readable: refused (R25).
    fn go(&self, item: &str, m: &Move) -> Result<bool, Stop> {
        let Some(r) = &self.resource else {
            return Ok(true);
        };
        let step = Step {
            item: item.to_owned(),
            who: who_of(&m.seat),
            from: m.from.clone(),
            to: m.to.clone(),
        };
        match r.check_before_step(&step) {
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

    /// The spans a move ends and begins (none without a keeper, or when the seat works on
    /// another task now and the move is not its own).
    fn plan(&self, item: &str, m: &Move) -> Option<Planned> {
        let k = self.keeper.as_ref()?;
        let who = who_of(&m.seat);
        let run = format!("{RUN_PREFIX}{item}");
        if !m.steals() {
            let open = self.db.open_spans().ok()?;
            if open.iter().any(|r| r.who == who && r.run != run) {
                return None;
            }
        }
        let at = SpanAt {
            run,
            cell: m.to.clone(),
            who,
        };
        match k.plan_open(&at, m.kind()) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the step's spans not planned");
                None
            }
        }
    }

    /// The words the step gives the AI for its new cell (ids, cells and the item's own lines of
    /// 怎麼試 only, R32: never another seat's words).
    fn prompt_of(&self, item: &ItemRow, m: &Move) -> aib_store::Result<String> {
        Ok(match m.to.as_str() {
            CODE if m.from == REVIEW || m.from == LOOKBACK => {
                let back = self.last_back(&item.id)?;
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
                    None => format!("{} 任務退回到 {CODE} 格。", item.id),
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
            REVIEW => format!("{} 任務:完成單已交,等審查席審", item.id),
            LOOKBACK => format!("{} 任務:回頭看,看完再領下一個任務", item.id),
            other => format!("{} 任務:{other} 格", item.id),
        })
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

    /// The item's last failing review and its failed lines.
    fn last_fail(&self, item: &str) -> aib_store::Result<Option<(String, Vec<i64>)>> {
        let fail = self
            .db
            .checks_of(item)?
            .into_iter()
            .rev()
            .find(|c| c.verdict.as_deref() == Some(tk::FAIL));
        let Some(c) = fail else {
            return Ok(None);
        };
        let body = self
            .db
            .ticket(&c.ticket)?
            .map(|t| t.body)
            .unwrap_or_default();
        Ok(Some((c.ticket, tk::failed_of(&body))))
    }

    /// The rulebook a task follows now (`rulebook_of`, 2.2 做法 §0) and its own added rules.
    pub(crate) fn book_of(&self, item: &str) -> aib_store::Result<(String, Vec<String>)> {
        let snap = self.db.snapshot()?;
        Ok(book_in(&snap, item))
    }

    /// The step's row and the ai_lang its words were made in.
    fn step_row(
        &self,
        item: &ItemRow,
        m: &Move,
        ticket: Option<&str>,
        at: &str,
    ) -> Result<(StepRow, String), Stop> {
        let id = crate::sessions::new_id(STEP_ID_PREFIX)
            .map_err(|_| Stop::Failed(crate::dev_flow::not_finished()))?;
        let mut prompt = rd(self.prompt_of(item, m))?;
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
        Ok((row, rules.ai_lang.to_owned()))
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
        let mut extra = TicketExtra {
            need: None,
            check: Some(check),
            step: None,
        };
        let mut out = After::default();
        if let Some(m) = mv {
            if self.go(&f.item.id, &m)? {
                let planned = self.plan(&f.item.id, &m);
                let (step, lang) = self.step_row(f.item, &m, Some(f.id), f.now)?;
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
                    backfill: None,
                    gate,
                });
                out = After {
                    step: Some(step),
                    planned,
                };
            }
        }
        Ok(Prepared { extra, after: out })
    }

    /// A ticket read and filled in, its move planned (see the module text). Nothing is written
    /// here but the heads kept under the ticket's refs in the author's repository.
    pub(crate) fn prepare(&self, f: &Filing<'_>) -> Result<Prepared, Stop> {
        // 7.1.2 6.5 (R25): no ticket before the time a stop left is joined; nothing written
        self.joined_first()?;
        // 1.2 first: a seat named for this kind, a review on another's done
        if let Some(r) = rd(self.db.may_file(&f.item.id, f.kind, f.filer))? {
            return Err(Stop::Flow(r));
        }
        let tests: Vec<i64> = f.item.tests.iter().map(|l| l.n).collect();
        let form = tk::read_form(f.kind, f.body, &f.item.id, &tests)
            .map_err(|r| Stop::Answer(StatusCode::BAD_REQUEST, r.json()))?;
        match form {
            Form::Claim(_) => self.prepare_claim(f),
            Form::Done(_) => self.prepare_done(f),
            Form::Review(r) => self.prepare_review(f, &r),
        }
    }

    /// 7.1.2 6.5: with a time keeper, a ticket is taken only once it says it is joined
    /// ([`Keeper::joined`]: the start's joining done, no interruption running); else 503
    /// `dev_flow_unavailable` and nothing is written. A keeper that cannot be read is not joined
    /// (R25).
    fn joined_first(&self) -> Result<(), Stop> {
        let Some(k) = &self.keeper else {
            return Ok(());
        };
        if k.joined().unwrap_or(false) {
            return Ok(());
        }
        Err(Stop::Failed(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the time a stop left is not joined yet; no ticket is taken until it is (see the log)",
        )))
    }

    /// 領取單: the task in no cell yet, or back in `code`; the seat has no other task in `code`
    /// (上一個走完); its head kept under the claim's ref.
    fn prepare_claim(&self, f: &Filing<'_>) -> Result<Prepared, Stop> {
        let writer = self.writer_of(f)?;
        let last = self.last(&f.item.id)?;
        let cell = last.as_ref().map(|s| s.to_cell.clone());
        if !matches!(cell.as_deref(), None | Some(CODE)) {
            return Err(wrong_cell(cell.as_deref()));
        }
        let open = self.open_elsewhere(f.item, &writer)?;
        if !open.is_empty() {
            return Err(answer(
                StatusCode::CONFLICT,
                "previous_not_done",
                "the seat has a task it has not handed in; it finishes that one first",
                json!({ "items": open }),
            ));
        }
        let head = self.inspect.keep_head(&writer, f.id, FlowHead::Claim);
        // 2.2 §2: the rulebook the task follows now and its latest version, as the step reads
        let (book, _) = rd(self.book_of(&f.item.id))?;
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
        let mv = cell.is_none().then(|| Move::new(CLAIM, CODE, &writer));
        self.ready(f, check, mv, last.map(|s| s.id), None)
    }

    /// 完成單: the task in `code` with a claim; AIB fills in what it brings. The unit all handed
    /// in → `review_other` and review is asked; else `lookback` (先到的不等, 2.2 r3). Handed in
    /// already and the work changed since (§2 表: 頭碼對不上 → 先重交): handed in again, on its
    /// new head; with the head the same there is nothing new to hand in.
    fn prepare_done(&self, f: &Filing<'_>) -> Result<Prepared, Stop> {
        let writer = self.writer_of(f)?;
        let last = self.last(&f.item.id)?;
        let cell = last.as_ref().map(|s| s.to_cell.clone());
        let again = matches!(cell.as_deref(), Some(REVIEW) | Some(LOOKBACK));
        if cell.as_deref() != Some(CODE) && !again {
            return Err(wrong_cell(cell.as_deref()));
        }
        let tickets = rd(self.db.tickets_of(&f.item.id))?;
        let is_claim = |t: &&TicketRow| t.kind == TicketKind::Claim.as_str();
        let claim = tickets.iter().rev().find(is_claim);
        let Some(claim) = claim else {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_claim",
                "a done ticket counts from its claim; file the claim first",
                json!({}),
            ));
        };
        // 7.1.2 6.1: what the work brings is counted from the task's first claim (合回 brings
        // all of it, a claim filed again after a send-back included)
        let first = tickets.iter().find(is_claim).unwrap_or(claim);
        let claim_head = rd(self.db.check(&first.id))?.and_then(|c| c.head);
        let files = tk::files_of_claim(&claim.body);
        let mut seen = tk::done_fields(
            &*self.inspect,
            &writer,
            f.id,
            claim_head.as_deref(),
            &files,
            &claim.at,
            f.now,
        );
        seen.fields.put("writer", tk::checked(json!(writer)));
        cannot_stop(&seen.fields)?;
        if again {
            let before = match rd(self.db.latest_done(&f.item.id))? {
                Some(d) => rd(self.db.check(&d.id))?.and_then(|c| c.head),
                None => None,
            };
            if before.is_some() && before == seen.head {
                return Err(answer(
                    StatusCode::CONFLICT,
                    "nothing_new",
                    "the work has not changed since its done ticket; it waits for review",
                    json!({ "head": before }),
                ));
            }
        }
        let check = NewCheck {
            head: seen.head.clone(),
            about: Some(claim.id.clone()),
            verdict: None,
            checks: seen.fields.text(),
        };
        let all = self.unit_handed_in(f.item)?;
        let to = self.done_to(f.item, all)?;
        let gate = self.gate_of(f, all, to)?;
        let from = cell.unwrap_or_default();
        let mv = Move::new(&from, to, &writer);
        self.ready(f, check, Some(mv), last.map(|s| s.id), Some(gate))
    }

    /// Where a done takes its task (2.2 §2, r2 M1, r3 M1): the cell after 交完成單 in the latest
    /// version of the rulebook the task follows (`rulebook_of`), a review walked this round
    /// passed over (this done is a hand-in too), 審成果 / 你審 not due until every task of the
    /// small item has handed in (`all`; 先到的不等), and a review this machine does not walk yet
    /// passed over ([`rb::RUN_KINDS`]): 審成果 is `review_other`, anything else `lookback`.
    fn done_to(&self, item: &ItemRow, all: bool) -> Result<&'static str, Stop> {
        let snap = rd(self.db.snapshot())?;
        let (book, _) = book_in(&snap, &item.id);
        let cells = match rb::latest_cells(&snap, &book) {
            Some((_, cells)) => cells,
            None => builtin_cells(BUILTIN_GENERAL),
        };
        let unit: Vec<String> = rd(self.unit_of(item))?.into_iter().map(|t| t.id).collect();
        let ids: Vec<&str> = unit.iter().map(String::as_str).collect();
        let mut walks = rb::walks_of(&snap, &ids, &[cells.as_slice()]);
        walks.push(rb::Walk {
            from: CODE.to_owned(),
            to: "hand_in".to_owned(),
            hand_in: true,
        });
        let skip = |c: &Cell| {
            !rb::RUN_KINDS.contains(&c.kind.as_str())
                || rb::walked(&walks, &c.kind)
                || (rb::after_hand_in(&c.kind) && !all)
        };
        Ok(match rb::next_cell(&cells, &cells, "hand_in", &skip) {
            Some(c) if c.kind == REVIEW => REVIEW,
            _ => LOOKBACK,
        })
    }

    /// What a done's move is decided on (18992 L1), read again where it is written: the other
    /// tasks of its small item handed in or not; to `review_other`, the small item's review of
    /// these dones (its round: the tasks' latest dones, this one with them) sent once.
    fn gate_of(&self, f: &Filing<'_>, all: bool, to: &str) -> Result<UnitGate, Stop> {
        let unit = rd(self.unit_of(f.item))?;
        let mut others = Vec::new();
        let mut dones = vec![format!("{}:{}", f.item.id, f.id)];
        for t in unit.iter().filter(|t| t.id != f.item.id) {
            others.push(t.id.clone());
            let done = rd(self.db.latest_done(&t.id))?;
            let done = done.map(|d| d.id).unwrap_or_default();
            dones.push(format!("{}:{done}", t.id));
        }
        dones.sort_unstable();
        let call = match (&f.item.parent, to == REVIEW) {
            (Some(minor), true) => Some(ReviewCall {
                unit: minor.clone(),
                cell: REVIEW.to_owned(),
                round: aib_store::flow::sha256_hex(&dones.join("\n")),
                step: String::new(),
                at: f.now.to_owned(),
            }),
            _ => None,
        };
        Ok(UnitGate {
            others,
            handed: vec![REVIEW.to_owned(), LOOKBACK.to_owned()],
            all,
            call,
        })
    }

    /// 重審單: on the latest done, by another seat than its writer, with the head still the one
    /// the done was handed in at (read now as files); a pass on a done with no test record is
    /// refused. A fail sends the task back to `code`; the pass that lights 合回 moves it on.
    fn prepare_review(&self, f: &Filing<'_>, r: &tk::ReviewForm) -> Result<Prepared, Stop> {
        let Some(done) = rd(self.db.latest_done(&f.item.id))? else {
            return Err(Stop::Flow(FlowRefused::NoDoneTicket));
        };
        let last = self.last(&f.item.id)?;
        let cell = last.as_ref().map(|s| s.to_cell.clone());
        if !matches!(cell.as_deref(), Some(REVIEW) | Some(LOOKBACK)) {
            return Err(wrong_cell(cell.as_deref()));
        }
        let done_check = rd(self.db.check(&done.id))?;
        let writer = writer_of_done(&done, done_check.as_ref().map(|c| c.checks.as_str()));
        // a done the person filed for its writer: that seat does not review it either
        if done.who == aib_store::flow::PERSON && f.filer.who() == writer {
            return Err(Stop::Flow(FlowRefused::ReviewerIsAuthor));
        }
        let done_head = done_check.as_ref().and_then(|c| c.head.clone());
        let now = self.inspect.head_now(&writer);
        let fields = tk::review_fields(&done.id, done_head.as_deref(), &now, &writer);
        cannot_stop(&fields)?;
        let (Some(head), Ok(now)) = (done_head, now) else {
            return Err(Stop::Failed(crate::dev_flow::not_finished()));
        };
        // §7 test 5: the work changed after the done: that done is handed in again first
        if now != head {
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
        if let (true, Some(short)) = (pass, tk::runs_short(&runs)) {
            return Err(answer(
                StatusCode::CONFLICT,
                "no_test_record",
                "the done ticket has no green test run AIB can tell, or one whose last run is \
                 red (沒有測試紀錄): it cannot pass. The writer runs the test command alone (no \
                 pipe, no ; && || &, one line) and hands the done in again",
                json!({
                    "done": done.id,
                    "red": short.red,
                    "unclear": short.unclear,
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
        let from = cell.unwrap_or_default();
        let mv = if !pass {
            Some(Move::new(&from, CODE, &writer))
        } else {
            let vote = Vote {
                seat: f.filer.who().to_owned(),
                head,
                pass,
            };
            let state = rd(merge_state(&self.db, &f.item.id, Some(&vote)))?;
            (state.lit && from == REVIEW).then(|| Move::new(REVIEW, LOOKBACK, &writer))
        };
        self.ready(f, check, mv, last.map(|s| s.id), None)
    }

    /// The ticket is written: its step's event, its spans' marks, then the calls its move makes.
    pub fn filed(&self, after: After) {
        self.written(after, true);
    }

    /// [`Steps::filed`]; `calls` false for the person's own step back (§E tells the writer).
    fn written(&self, after: After, calls: bool) {
        let Some(step) = after.step else {
            return;
        };
        crate::dev_flow::journal_new(&self.db, &self.store, FlowTable::Steps, &step.id);
        if let (Some(k), Some(p)) = (&self.keeper, &after.planned) {
            k.planned_written(p);
        }
        if calls {
            self.after_move(&step.item, &step.from_cell, &step.to_cell);
        }
    }

    /// What a move makes happen besides itself, the same whether a ticket moved it or a held
    /// step went on: review asked when a task reaches `review_other`, the writer told when its
    /// task is sent back.
    fn after_move(&self, item: &str, from: &str, to: &str) {
        let done = if to == REVIEW {
            self.call_reviewers(item)
        } else if to == CODE && (from == REVIEW || from == LOOKBACK) {
            self.send_back(item)
        } else {
            Ok(())
        };
        if let Err(e) = done {
            tracing::warn!(error = %e, item = %item, "dev-flow: the calls of a step not made");
        }
    }

    /// Each task of the unit's reviewers get one call a done (2.2 r3: every done of the small
    /// item is in the review): ids and where to read only (R32).
    fn call_reviewers(&self, item: &str) -> aib_store::Result<()> {
        self.call_reviewers_of(item, false)
    }

    /// 7.1.2 6.6 (R11): at start, once [`crate::dev_flow_resume::at_start`] is done, every task
    /// waiting in `review_other` has its reviewers called again: aibd stopped between a done's
    /// write and its call lost the call. Only the seats with no review on the done's head yet
    /// (merge_state's `waiting`); the send key `flow-review:<done>:<seat>` is sent once, so a seat
    /// already called is not called twice, at this start or the next. How many tasks were looked
    /// at.
    pub fn call_again(&self) -> aib_store::Result<usize> {
        let mut n = 0;
        for p in self.db.projects()? {
            let Some(tree) = self.db.tree(&p.id)? else {
                continue;
            };
            for it in &tree.items {
                let in_review = self
                    .db
                    .last_step(&it.id)?
                    .is_some_and(|s| s.to_cell == REVIEW);
                if in_review {
                    self.call_reviewers_of(&it.id, true)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// [`Steps::call_reviewers`]; `again` (6.6): only the seats still waited for on each done.
    fn call_reviewers_of(&self, item: &str, again: bool) -> aib_store::Result<()> {
        let Some(it) = self.db.item(item)? else {
            return Ok(());
        };
        for t in self.unit_of(&it)? {
            let Some(done) = self.db.latest_done(&t.id)? else {
                continue;
            };
            let writers = self.db.seats(&t.id, Role::Write)?;
            let waited = if again {
                Some(merge_state(&self.db, &t.id, None)?.waiting)
            } else {
                None
            };
            for r in self.db.seats(&t.id, Role::Review)? {
                if writers.contains(&r) || r == done.who {
                    continue;
                }
                if waited.as_ref().is_some_and(|w| !w.contains(&r)) {
                    continue;
                }
                if !crate::dev_flow_resume::note_shape_ok(&t.id, REVIEW, Some(&done.id)) {
                    continue;
                }
                // afb95 REVIEW 81e770d4f N1: the work is the head kept under the ticket's ref in
                // the author's repository, not the writer's folder (its .git is the seat's file)
                let text = format!(
                    "請審 {} 任務的完成單 {}:在 GET /api/v1/dev-flow/items/{}/tickets 讀;\
                     審作者倉 {}{}/done 那一顆，不讀寫的人資料夾;交重審單",
                    t.id,
                    done.id,
                    t.id,
                    crate::seat_worktree::FLOW_REF,
                    done.id
                );
                let key = format!("{REVIEW_KEY_PREFIX}{}:{r}", done.id);
                self.call.note(&r, &text, &key);
            }
        }
        Ok(())
    }

    /// The writer is told its task came back and which lines; the same line a third time asks
    /// the person (a notice only).
    fn send_back(&self, item: &str) -> aib_store::Result<()> {
        let Some((review, lines)) = self.last_fail(item)? else {
            return Ok(());
        };
        let Some(done) = self.db.latest_done(item)? else {
            return Ok(());
        };
        let checks = self.db.check(&done.id)?.map(|c| c.checks);
        let writer = writer_of_done(&done, checks.as_deref());
        if crate::dev_flow_resume::note_shape_ok(item, CODE, Some(&review)) {
            let text = format!(
                "{item} 任務退回到 {CODE} 格:第 {} 條沒過,看重審單 {review};下一張領取單照這幾條",
                lines_text(&lines)
            );
            let key = format!("{BACK_KEY_PREFIX}{review}");
            self.call.note(&writer, &text, &key);
        }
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

    /// The person's 「不對」 (甲段其餘 §E, 6.1): the task back to `code` from the review step it
    /// waits in (`review_other` or `lookback`, its last step), worked by the writer the 不對 named
    /// (`seat:<id>`; empty: no span begins). Not in one of those any more, or another move: none
    /// (`false`). No call: the 不對 tells the writer itself.
    pub fn step_back(&self, step: &Step) -> aib_store::Result<bool> {
        let back = matches!(step.from.as_str(), REVIEW | LOOKBACK) && step.to == CODE;
        if !back {
            return Ok(false);
        }
        self.move_now(step, false, None)
    }

    /// A 補審 of 審成果 walked now (2.2 §2): every task of the small item handed in and waiting
    /// in `lookback`, the first of them goes to `review_other`, the step naming the 補審
    /// (`backfill_steps`, 18992 L2), and the reviewers are called. Otherwise nothing (`false`):
    /// a task still to hand in walks it by its own done.
    pub fn walk_backfill(
        &self,
        snap: &Snapshot,
        minor: &str,
        backfill: &str,
    ) -> aib_store::Result<bool> {
        let mut first = None;
        for (t, m) in rb::tasks_of(snap) {
            if m != minor {
                continue;
            }
            let cell = self.db.last_step(&t)?.map(|s| s.to_cell);
            if cell.as_deref() != Some(LOOKBACK) {
                return Ok(false);
            }
            if first.is_none() {
                first = Some(t);
            }
        }
        let Some(item) = first else {
            return Ok(false);
        };
        let who = self.db.writer(&item)?;
        let who = who.map(|w| who_of(&w)).unwrap_or_default();
        let step = Step {
            item,
            who,
            from: LOOKBACK.to_owned(),
            to: REVIEW.to_owned(),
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
        let Some(item) = self.db.item(&step.item)? else {
            return Ok(false);
        };
        let last = self.db.last_step(&item.id)?;
        let cell = last.as_ref().map(|s| s.to_cell.clone());
        let still = if step.from == CLAIM {
            cell.is_none()
        } else {
            cell.as_deref() == Some(step.from.as_str())
        };
        if !still {
            return Ok(false);
        }
        let seat = step.who.strip_prefix("seat:").unwrap_or(&step.who);
        let m = Move::new(&step.from, &step.to, seat);
        let ticket = self.db.tickets_of(&item.id)?.last().map(|t| t.id.clone());
        let now = crate::sessions::now_rfc3339();
        let Ok((row, lang)) = self.step_row(&item, &m, ticket.as_deref(), &now) else {
            return Ok(false);
        };
        // no seat to work it (a 不對 with no writer named): the move, and no span begins
        let planned = if seat.is_empty() {
            None
        } else {
            self.plan(&item.id, &m)
        };
        let (close, open) = match &planned {
            Some(p) => (p.close.clone(), p.open.clone()),
            None => (Vec::new(), Vec::new()),
        };
        let w = StepWrite {
            after: last.map(|s| s.id),
            step: row.clone(),
            close,
            open,
            lang: Some(lang),
            backfill: backfill.map(str::to_owned),
            gate: None,
        };
        if !self.db.move_step(w)? {
            return Ok(false);
        }
        let after = After {
            step: Some(row),
            planned,
        };
        self.written(after, calls);
        Ok(true)
    }
}

impl Mover for Steps {
    fn move_on(&self, step: &Step) {
        match self.move_held(step) {
            Ok(true) => {}
            Ok(false) => tracing::info!(item = %step.item, "dev-flow: the held step had moved"),
            Err(e) => tracing::warn!(error = %e, "dev-flow: the held step not written"),
        }
    }
}

/// The rulebook a task follows in `snap` (一般開發 when the task is not there) and its own rules.
fn book_in(snap: &Snapshot, item: &str) -> (String, Vec<String>) {
    let book = rb::rulebook_of_item(snap, item);
    let book = book.map_or_else(|| RULEBOOK_GENERAL.to_owned(), |b| b.0);
    (book, crate::dev_flow_api::task_rules_of(snap, item))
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
        pub(crate) mod_tests: Mutex<Vec<String>>,
        /// The copy's head cannot be read (沒辦法核).
        pub(crate) unreadable: Mutex<bool>,
        /// What was committed before a claim (7.1.2 6.1).
        pub(crate) before: Mutex<Vec<String>>,
        /// The claim heads the count was asked from: `("files", claim)`, `("before", claim)`.
        pub(crate) asked: Mutex<Vec<(&'static str, String)>>,
    }

    impl Repo {
        pub(crate) fn new() -> Repo {
            Repo {
                head: Mutex::new(HEAD_1.to_owned()),
                now: Mutex::new(None),
                files: Mutex::new(vec!["crates/basket/src/lib.rs".to_owned()]),
                runs: Mutex::new(vec![tk::Ran::new("cargo test -p basket", false)]),
                mod_tests: Mutex::new(vec!["crates/basket/src/lib.rs".to_owned()]),
                unreadable: Mutex::new(false),
                before: Mutex::new(Vec::new()),
                asked: Mutex::new(Vec::new()),
            }
        }

        /// The copy committed again: the next kept head and the head now are `head`.
        pub(crate) fn commit(&self, head: &str) {
            *self.head.lock().expect("head") = head.to_owned();
            *self.now.lock().expect("now") = None;
        }

        /// The seat ran `cmd`, its exit code not 0 when `failed` (as work_audit heard it).
        pub(crate) fn ran(&self, cmd: &str, failed: bool) {
            self.runs.lock().expect("runs").push(tk::Ran::new(cmd, failed));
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
        fn keep_head(&self, _: &str, _: &str, _: FlowHead) -> Result<String, CannotCheck> {
            self.read()
        }

        fn names_between(&self, _: &str, claim: &str, _: &str) -> Result<Vec<String>, CannotCheck> {
            self.read()?;
            self.asked.lock().expect("asked").push(("files", claim.to_owned()));
            Ok(self.files.lock().expect("files").clone())
        }

        fn before_claim(&self, _: &str, claim: &str) -> Result<Vec<String>, CannotCheck> {
            self.read()?;
            self.asked.lock().expect("asked").push(("before", claim.to_owned()));
            Ok(self.before.lock().expect("before").clone())
        }

        fn head_now(&self, _: &str) -> Result<String, CannotCheck> {
            let head = self.read()?;
            Ok(self.now.lock().expect("now").clone().unwrap_or(head))
        }

        fn has_mod_tests(&self, _: &str, _: &str, path: &str) -> Result<bool, CannotCheck> {
            Ok(self
                .mod_tests
                .lock()
                .expect("mod")
                .iter()
                .any(|p| p == path))
        }

        fn commands(&self, _: &str, _: &str, _: &str) -> Result<Vec<tk::Ran>, String> {
            Ok(self.runs.lock().expect("runs").clone())
        }
    }

    /// The flow's notes as sent: (seat, text, key). A key already sent is not sent again, as
    /// `seat_send::flow_send` answers it again and writes nothing (R11).
    #[derive(Default)]
    pub(crate) struct Notes {
        pub(crate) sent: Mutex<Vec<(String, String, String)>>,
        /// aibd killed before its calls (7.1.2 6.6): nothing is sent while this is set.
        pub(crate) mute: Mutex<bool>,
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
    }
}
