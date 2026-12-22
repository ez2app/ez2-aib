//! AI Dev Flow 6.2.1, 6.2.3 and 6.2.4 (FLOW 乙段 6.2 做法 r2 §1, §3, §4; afb95 r1 N1, r2): the
//! fast lane for a small matter, the usage limit, and 等你, the one list of what waits for the
//! person. 一鍵退回 (6.2.2) is [`crate::dev_flow_rollback`]'s; it puts what stopped it here too.
//!
//! - **小事** (`dev_flow_small_add`, the page only): a task made at once, no breakdown, in the
//!   rulebook 快速通道 (one transaction: the item, its `small` mark and its assign). It still says
//!   how it is tested (an empty 怎麼試 is 400 `how_to_test_required`) and still has the fast lane's
//!   one review (the rulebook's own cell).
//! - **變大就停** ([`hold_before_step`], at every step move, 2.2's next cell): a small task still in
//!   快速通道 whose hand-in brings more than [`SMALL_FILES_MAX`] files or [`SMALL_LINES_MAX`]
//!   lines added and taken away, or whose work took more than [`SMALL_TIME_TIMES`] × its estimate,
//!   is held: its ticket is filed, the next one is not handed out, and 等你 says how big it grew.
//!   「照小事繼續」 moves it on and it is not asked again; 「轉一般流程」 is the page's 2.2 assign
//!   first (its 補審 asked there, 2.2 即時套用), then the answer moves it on. The limits are
//!   constants: the settings page shows them and cannot change them (第一版).
//! - **用量上限** (6.2.3): the usage aibd counted ([`record_usage`]; a brand with no conversion
//!   is not counted toward it). At 80 % one reminder, written in the usage row's own
//!   transaction, once a limit; at the limit the next step is not handed out (the step at hand is
//!   finished: its ticket is filed) and 等你 says so with 第 N 格. 「這次繼續」 moves that one step
//!   on; a limit raised past the usage (`dev_flow_usage_limit_set`, the project's rev) answers
//!   every step it held and moves them. A running AI is never stopped for it (R12).
//! - **等你** (6.2.4): `GET /api/v1/dev-flow/projects/{id}/waits` reads the one list; a question
//!   asked again with other words is a new row of its key and only that one is answered, with
//!   the words the page showed (`content_sha256`: else 409 `wait_changed`, the new words shown).
//!   A wait never times out: no timer (R2, R13), waiting long is never a yes. **An answer is a
//!   list's, never a consent** (afb95 N1): a rollback's own window ([`crate::owner_ok`]) is
//!   asked whatever 等你 was answered. Only the task that waits, and those that need it (5.1),
//!   stop; every other task moves on (a project with a rollback running excepted, 6.2.2 §2.1).
//!   AIB's delete / pay / send-out buttons are not in the flow (2.4 r4); outside it they keep
//!   their own windows.

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, journal_new, name_ok, not_finished, opened, plugin_on, read_failed, Opened,
    Refused,
};
use crate::dev_flow_api::{
    bad, check_idem, est_ok, how_to_test_ok, id_ok, item_json, kept, kept_text, key_of, parse,
    refusal_of, replayed, said, with_request_id, wrote, Fresh, Said, ITEM_ID_PREFIX, RUN_PREFIX,
};
use crate::dev_flow_resource::Step;
use crate::dev_flow_steps::{After, Ready, Steps, Stop};
use crate::dev_flow_tickets::Inspect;
use aib_core::flowrec::SpanKind;
use aib_store::flow::{
    sha256_hex, usage_at_limit, usage_past_80, Answered, AssignRow, FlowDb, FlowRefused, FlowTable,
    ItemRow, NewItem, ProjectRow, ReqKey, StepWrite, UsageAfter, UsageRow, WaitAnswerRow, WaitRow,
    WaitView, Wrote, RULEBOOK_FAST, SMALL_GENERAL, SMALL_KEEP, USAGE_GO_ON, USAGE_RAISED,
    WAIT_COUNCIL, WAIT_ROLLBACK, WAIT_SEEN, WAIT_SMALL_GROWN, WAIT_USAGE_80, WAIT_USAGE_LIMIT,
};
use aib_store::{Store, StoreError};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// 小事: a task in the fast lane.
pub const SMALL_ADD: &str = "dev_flow_small_add";
/// An answer to a wait of 等你.
pub const WAIT_ANSWER: &str = "dev_flow_waiting_answer";
/// The project's usage limit set (or taken off).
pub const USAGE_LIMIT_SET: &str = "dev_flow_usage_limit_set";

/// 變大就停: more files than this.
pub const SMALL_FILES_MAX: usize = 5;
/// 變大就停: more lines added and taken away than this.
pub const SMALL_LINES_MAX: u64 = 200;
/// 變大就停: more work than this many times the estimate.
pub const SMALL_TIME_TIMES: i64 = 2;
/// The largest limit (in the project's own unit, thousandths).
pub const BUDGET_MAX: i64 = 1_000_000_000_000;

pub const WAIT_ID_PREFIX: &str = "dfy_";
/// Who answered a wait aibd answered itself (a limit raised past the usage).
pub const AIBD_BY: &str = "aibd";
pub const ANSWER_ID_PREFIX: &str = "dfo_";
pub const USAGE_ID_PREFIX: &str = "dfv_";

// ---- who may send what ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FourAct {
    SmallAdd,
    WaitAnswer,
    UsageLimitSet,
}

impl FourAct {
    pub const ALL: [FourAct; 3] = [
        FourAct::SmallAdd,
        FourAct::WaitAnswer,
        FourAct::UsageLimitSet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FourAct::SmallAdd => SMALL_ADD,
            FourAct::WaitAnswer => WAIT_ANSWER,
            FourAct::UsageLimitSet => USAGE_LIMIT_SET,
        }
    }

    pub fn of(body: &Value) -> Option<FourAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        FourAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Every act here is the person's, from the built-in page (R24): a seat's token is 403.
pub fn is_four_act(body: &Value) -> bool {
    FourAct::of(body).is_some()
}

pub(crate) fn page_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "page_only",
        "this AI Dev Flow act is the built-in page's",
    )
}

/// 409 `rollback_running` when a rollback of the item's project runs (6.2.2 §2.1: no seat named,
/// no ticket, no merge back until it ends). An item not there: nothing to hold here.
pub(crate) fn not_rolling_back(db: &FlowDb, item: &str) -> Result<(), Refused> {
    let Some(it) = db.item(item).map_err(read_failed)? else {
        return Ok(());
    };
    match db.rollback_running(&it.project).map_err(read_failed)? {
        None => Ok(()),
        Some(_) => Err(Refused::new(
            StatusCode::CONFLICT,
            "rollback_running",
            "a rollback of this project runs; nothing is handed out or merged until it ends",
        )),
    }
}

// ---- 變大就停 and the usage limit, at a step move ----

/// What a filing saw that 變大就停 reads: the files its hand-in brings (none for a claim or a
/// review), the head it was filed on and the head of the task's first claim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) files: usize,
    pub(crate) head: Option<String>,
    pub(crate) claim: Option<String>,
}

/// The files a ticket's checks say its hand-in brings (`files` checked by AIB).
pub(crate) fn files_in(checks: &str) -> usize {
    let v: Value = serde_json::from_str(checks).unwrap_or(Value::Null);
    v["files"]["value"].as_array().map_or(0, Vec::len)
}

/// How big a small task is now: lines none when they could not be counted (the files and the
/// time still tell); minutes of its own work spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) files: usize,
    pub(crate) lines: Option<u64>,
    pub(crate) minutes: i64,
    pub(crate) est_min: Option<i64>,
}

impl Size {
    /// Past one of the fast lane's limits.
    pub(crate) fn grown(&self) -> bool {
        let files = self.files > SMALL_FILES_MAX;
        let lines = self.lines.is_some_and(|l| l > SMALL_LINES_MAX);
        let time = self
            .est_min
            .is_some_and(|e| e > 0 && self.minutes > e.saturating_mul(SMALL_TIME_TIMES));
        files || lines || time
    }

    fn json(&self) -> Value {
        json!({
            "files": self.files,
            "lines": self.lines,
            "minutes": self.minutes,
            "est_min": self.est_min,
            "files_max": SMALL_FILES_MAX,
            "lines_max": SMALL_LINES_MAX,
            "time_times": SMALL_TIME_TIMES,
        })
    }
}

/// The head the task's work is counted from, as AIB kept it
/// ([`crate::dev_flow_folder::first_claim`]).
pub(crate) fn first_claim_head(db: &FlowDb, item: &str) -> aib_store::Result<Option<String>> {
    match crate::dev_flow_folder::first_claim(db, item)? {
        Some(t) => Ok(db.check(&t.id)?.and_then(|c| c.head)),
        None => Ok(None),
    }
}

/// Minutes of the task's work spans: ended ones as measured, a running one to `now`.
fn minutes_of(db: &FlowDb, item: &str, now: &str) -> aib_store::Result<i64> {
    let now_ms = crate::dev_flow_time::parse_utc_ms(now);
    let mut ms: i64 = 0;
    for s in db.spans_of(&format!("{RUN_PREFIX}{item}"))? {
        if crate::dev_flow_time::kind_of(&s.kind) != SpanKind::Work {
            continue;
        }
        let took = match (
            s.ms,
            now_ms,
            crate::dev_flow_time::parse_utc_ms(&s.start_at),
        ) {
            (Some(m), _, _) => m,
            (None, Some(n), Some(start)) => n.saturating_sub(start).max(0),
            (None, _, _) => 0,
        };
        ms = ms.saturating_add(took);
    }
    Ok(ms / 60_000)
}

/// The task's size now ([`Size`]): the files `seen`, the lines from its first claim's head to
/// the head filed (read in the author's repository), its work time.
fn size_of(
    db: &FlowDb,
    inspect: &dyn Inspect,
    item: &ItemRow,
    step: &Step,
    seen: &Seen,
    now: &str,
) -> aib_store::Result<Size> {
    let seat = step.who.strip_prefix("seat:").unwrap_or(&step.who);
    let lines = match (&seen.head, &seen.claim) {
        (Some(done), Some(claim)) => inspect.lines_between(seat, claim, done).ok(),
        _ => None,
    };
    Ok(Size {
        files: seen.files,
        lines,
        minutes: minutes_of(db, &item.id, now)?,
        est_min: item.est_min,
    })
}

fn step_json(step: &Step) -> String {
    json!({ "item": step.item, "who": step.who, "from": step.from, "to": step.to }).to_string()
}

/// The step a wait holds, as written.
pub(crate) fn step_of(w: &WaitRow) -> Option<Step> {
    let v: Value = serde_json::from_str(w.step_json.as_deref()?).ok()?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(Step {
        item: s("item")?,
        who: s("who")?,
        from: s("from")?,
        to: s("to")?,
    })
}

fn new_id(prefix: &str) -> aib_store::Result<String> {
    crate::sessions::new_id(prefix).map_err(|_| StoreError::Invalid("no id"))
}

/// A question for 等你, not written yet (a fresh id).
pub(crate) fn wait_row(
    item: &ItemRow,
    kind: &str,
    key: String,
    content: &Value,
    step: Option<&Step>,
    now: &str,
) -> aib_store::Result<WaitRow> {
    let text = content.to_string();
    Ok(WaitRow {
        id: new_id(WAIT_ID_PREFIX)?,
        project: item.project.clone(),
        item: Some(item.id.clone()),
        kind: kind.to_owned(),
        key,
        content_sha256: sha256_hex(&text),
        content_json: text,
        step_json: step.map(step_json),
        made_at: now.to_owned(),
    })
}

/// A question put in 等你 ([`FlowDb::put_wait`]: the same words asked again are the same row).
pub(crate) fn put_wait(
    db: &FlowDb,
    item: &ItemRow,
    kind: &str,
    key: String,
    content: &Value,
    step: Option<&Step>,
    now: &str,
) -> aib_store::Result<(WaitRow, bool)> {
    db.put_wait(wait_row(item, kind, key, content, step, now)?)
}

/// Before a step moves (2.2's next cell, the ticket read and checked): the wait that holds it,
/// or none and the step goes. Nothing is written here: the wait goes into the ticket's own
/// transaction ([`aib_store::flow::TicketExtra::wait`], R10), so a ticket not filed leaves no
/// wait behind. The usage limit first (the whole project), then 變大就停 (a small task still in
/// 快速通道 that was not answered 照小事繼續). Only this task is held; every other moves on.
pub(crate) fn hold_before_step(
    db: &FlowDb,
    inspect: &dyn Inspect,
    item: &ItemRow,
    step: &Step,
    seen: &Seen,
    now: &str,
) -> aib_store::Result<Option<WaitRow>> {
    let Some(p) = db.project(&item.project)? else {
        return Ok(None);
    };
    let used = db.usage_total(&p.id)?;
    if usage_at_limit(used, p.budget_milli) {
        let content = json!({
            "item": item.id,
            "budget_milli": p.budget_milli,
            "used_milli": used,
            "from": step.from,
            "to": step.to,
            "n": crate::dev_flow_split::cell_n(&step.from),
        });
        let key = format!("{WAIT_USAGE_LIMIT}:{}:{}", item.id, step.from);
        let w = wait_row(item, WAIT_USAGE_LIMIT, key, &content, Some(step), now)?;
        return Ok(Some(w));
    }
    if !db.is_small(&item.id)? || db.small_kept(&item.id)? {
        return Ok(None);
    }
    let snap = db.snapshot()?;
    let book = crate::dev_flow_rulebook::rulebook_of_item(&snap, &item.id);
    if !book.is_some_and(|(b, _)| b == RULEBOOK_FAST) {
        return Ok(None);
    }
    let size = size_of(db, inspect, item, step, seen, now)?;
    if !size.grown() {
        return Ok(None);
    }
    let mut content = size.json();
    content["item"] = json!(item.id);
    content["from"] = json!(step.from);
    content["to"] = json!(step.to);
    let key = format!("{WAIT_SMALL_GROWN}:{}", item.id);
    let w = wait_row(item, WAIT_SMALL_GROWN, key, &content, Some(step), now)?;
    Ok(Some(w))
}

/// FLOW 6.2.3: the 80 % reminder after a turn of `project`'s work was counted (3.3.4,
/// [`crate::dev_flow_usage::keep`]), its event journaled. A reminder not written is logged: the
/// next turn asks again.
pub(crate) fn remind_80(db: &FlowDb, store: &Store, project: &str, at: &str) {
    let made = new_id(WAIT_ID_PREFIX).and_then(|id| db.remind_80(project, id, at));
    match made {
        Ok(Some(w)) => journal_new(db, store, FlowTable::Waits, &w.id),
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "dev-flow: a usage reminder not written"),
    }
}

/// FLOW 6.2.3: usage that is no turn of a seat's own work (遇事不決's asked), and the 80 %
/// reminder in the same transaction, its event journaled. `milli` none: the brand has no
/// conversion and the row is not counted toward the limit. A seat's turns of a task are counted
/// from what 3.3.4 keeps of them; nothing here trusts an AI's own word (R33).
pub fn record_usage(
    db: &FlowDb,
    store: &Store,
    project: &str,
    item: Option<&str>,
    brand: &str,
    milli: Option<i64>,
) -> aib_store::Result<UsageAfter> {
    let u = UsageRow {
        id: new_id(USAGE_ID_PREFIX)?,
        project: project.to_owned(),
        item: item.map(str::to_owned),
        brand: brand.to_owned(),
        milli,
        at: crate::sessions::now_rfc3339(),
    };
    let after = db.add_usage(u, new_id(WAIT_ID_PREFIX)?)?;
    if let Some(w) = &after.warned {
        journal_new(db, store, FlowTable::Waits, &w.id);
    }
    Ok(after)
}

// ---- what an answer is made with ----

pub(crate) struct FourCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    /// The step machine (a held step moves on through it, in the answer's own transaction);
    /// none: an answer that moves a step is 503 and nothing is written.
    pub(crate) steps: Option<Arc<Steps>>,
}

impl FourCx<'_> {
    fn db(&self) -> Result<Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }
}

fn seen_before(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(crate::dev_flow_api::idem_conflict()),
    }
}

fn refused_as(r: FlowRefused) -> Said {
    let (status, v) = refusal_of(&r);
    Ok(with_request_id(status, v))
}

/// A SHA-256 as aibd writes it: lower case (aeb5c 6.2 N1: an upper-case one would only ever be
/// `wait_changed`).
fn sha_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A wait as the page reads it: its words (the page has the sentences, R22), whether it is open.
pub(crate) fn wait_json(v: &WaitView) -> Value {
    let w = &v.wait;
    json!({
        "id": w.id,
        "kind": w.kind,
        "item": w.item,
        "content": serde_json::from_str::<Value>(&w.content_json).unwrap_or(Value::Null),
        "content_sha256": w.content_sha256,
        "made_at": w.made_at,
        "holds_step": w.step_json.is_some(),
        "open": v.open(),
        "answer": v.answer.as_ref().map(answer_json),
    })
}

fn answer_json(a: &WaitAnswerRow) -> Value {
    json!({ "id": a.id, "wait": a.wait, "answer": a.answer, "by": a.by, "at": a.at })
}

fn answer_done(a: &WaitAnswerRow) -> String {
    kept_text(StatusCode::OK, &json!({ "answer": answer_json(a) }))
}

/// The answers a kind of wait takes.
pub fn answers_of(kind: &str) -> &'static [&'static str] {
    match kind {
        WAIT_SMALL_GROWN => &[SMALL_KEEP, SMALL_GENERAL],
        WAIT_USAGE_LIMIT => &[USAGE_GO_ON],
        WAIT_USAGE_80 | WAIT_ROLLBACK | WAIT_COUNCIL => &[WAIT_SEEN],
        _ => &[],
    }
}

/// Whether the answer moves the step the wait holds.
fn moves_on(kind: &str, answer: &str) -> bool {
    matches!(
        (kind, answer),
        (WAIT_SMALL_GROWN, SMALL_KEEP | SMALL_GENERAL) | (WAIT_USAGE_LIMIT, USAGE_GO_ON)
    )
}

fn step_not_read() -> Refused {
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "the step this wait holds could not be made; nothing is answered, see the log",
    )
}

/// The step the wait holds, for the answer's own transaction (aeb5c 6.2 M3: both are written or
/// neither, so no answered wait leaves its task where it was); none: the wait holds none, or its
/// task had moved. A step that cannot be read or made, or no step machine: nothing is answered
/// (R25). `anew`: the task follows another rulebook now (轉一般流程).
fn held_step(cx: &FourCx<'_>, w: &WaitRow, anew: bool) -> Result<Option<Ready>, Refused> {
    if w.step_json.is_none() {
        return Ok(None);
    }
    let (Some(steps), Some(step)) = (&cx.steps, step_of(w)) else {
        tracing::warn!(wait = %w.id, "dev-flow: no step machine, or a held step does not read");
        return Err(step_not_read());
    };
    let ready = if anew {
        steps.ready_held_anew(&step)
    } else {
        steps.ready_held(&step)
    };
    match ready {
        Ok(Some(r)) => Ok(Some(r)),
        Ok(None) => {
            tracing::info!(item = %step.item, "dev-flow: the held step had moved");
            Ok(None)
        }
        Err(Stop::Failed(r)) => Err(r),
        Err(Stop::Flow(_) | Stop::Answer(..)) => Err(step_not_read()),
    }
}

/// The two halves of a held step: what is written with the answer, and what follows it.
fn halves(r: Option<Ready>) -> (Option<StepWrite>, Option<After>) {
    r.map_or((None, None), |r| (Some(r.write), Some(r.after)))
}

/// An answer written: its event, and what its step's move makes happen when it moved.
fn answered(cx: &FourCx<'_>, db: &FlowDb, got: &Answered, after: Option<After>) {
    journal_new(db, cx.store, FlowTable::WaitAnswers, &got.row.id);
    if let (true, Some(steps), Some(after)) = (got.moved, &cx.steps, after) {
        steps.held_written(after);
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SmallBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    #[serde(default)]
    parent: Option<String>,
    name: String,
    how_to_test: String,
    #[serde(default)]
    est_min: Option<i64>,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerBody {
    #[serde(rename = "type")]
    _kind: String,
    wait: String,
    answer: String,
    content_sha256: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    rev: i64,
    budget_milli: Option<i64>,
    idem_key: String,
}

const SMALL_TAKES: &str = "type, project, parent, name, how_to_test, est_min, idem_key";
const ANSWER_TAKES: &str = "type, wait, answer, content_sha256, idem_key";
const LIMIT_TAKES: &str = "type, project, rev, budget_milli, idem_key";

fn small_done(row: &ItemRow) -> String {
    kept_text(
        StatusCode::OK,
        &json!({ "item": item_json(row), "small": true }),
    )
}

/// `dev_flow_small_add` (the page): a task in the fast lane, its 怎麼試 required.
fn small_answer(cx: &FourCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: SmallBody = parse(body, SMALL_TAKES)?;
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
    // 6.2.1: a small matter is still tested: one line at least
    if b.how_to_test.trim().is_empty() {
        return Err(bad(
            "how_to_test_required",
            "a small task says how it is tested: one line at least",
        ));
    }
    if !how_to_test_ok(&b.how_to_test) {
        return Err(bad("how_to_test", "how_to_test is 1-4000 characters"));
    }
    if b.est_min.is_some_and(|m| !est_ok(m)) {
        return Err(bad("est_min", "est_min is 1-10000 minutes"));
    }
    let assign = AssignRow {
        id: format!("{}:fast", fresh.id),
        project: b.project.clone(),
        target: fresh.id.clone(),
        rulebook: Some(RULEBOOK_FAST.to_owned()),
        by: who.to_owned(),
        at: fresh.now.clone(),
    };
    let it = NewItem {
        id: fresh.id,
        project: b.project,
        parent: b.parent,
        name: b.name,
        how_to_test: b.how_to_test,
        est_min: b.est_min,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db
        .add_small_item(it, assign, key, kept, small_done)
        .map_err(read_failed)?;
    if let Wrote::New(row) = &w {
        journal_new(
            &db,
            cx.store,
            FlowTable::Assigns,
            &format!("{}:fast", row.id),
        );
    }
    wrote(w, |row| json!({ "item": item_json(&row), "small": true }))
}

/// 轉一般流程 is taken once the task no longer follows 快速通道 (the page's 2.2 assign first).
fn still_fast(db: &FlowDb, w: &WaitRow) -> Result<bool, Refused> {
    let Some(item) = &w.item else {
        return Ok(false);
    };
    let snap = db.snapshot().map_err(read_failed)?;
    let book = crate::dev_flow_rulebook::rulebook_of_item(&snap, item);
    Ok(book.is_some_and(|(b, _)| b == RULEBOOK_FAST))
}

/// `dev_flow_waiting_answer` (the page): the latest question of its key, with the words shown.
/// The answer is a list's (afb95 N1): it moves a held step on, and is never a window's yes.
fn wait_answer(cx: &FourCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: AnswerBody = parse(body, ANSWER_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.wait) || !sha_ok(&b.content_sha256) {
        return Err(bad(
            "invalid_request",
            "wait is an id, content_sha256 64 hex",
        ));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen_before(&db, &key)? {
        return first;
    }
    let Some(w) = db.wait_by_id(&b.wait).map_err(read_failed)? else {
        return refused_as(FlowRefused::WaitMissing);
    };
    // 6.2.2 §2.1: no step moves while a rollback of the project runs
    if db
        .rollback_running(&w.project)
        .map_err(read_failed)?
        .is_some()
    {
        return refused_as(FlowRefused::RollbackRunning);
    }
    if !answers_of(&w.kind).contains(&b.answer.as_str()) {
        return Err(bad(
            "answer_not_for_kind",
            "this wait does not take that answer",
        ));
    }
    if w.kind == WAIT_SMALL_GROWN && b.answer == SMALL_GENERAL && still_fast(&db, &w)? {
        return Ok(with_request_id(
            StatusCode::CONFLICT,
            json!({
                "code": "still_fast_lane",
                "message": "name the rulebook 一般開發 for this task first (its 補審 is asked there)",
            }),
        ));
    }
    let a = WaitAnswerRow {
        id: fresh.id,
        wait: w.id.clone(),
        answer: b.answer,
        content_sha256: b.content_sha256,
        by: who.to_owned(),
        at: fresh.now,
    };
    let (write, after) = if moves_on(&w.kind, &a.answer) {
        halves(held_step(cx, &w, a.answer == SMALL_GENERAL)?)
    } else {
        (None, None)
    };
    let got = db
        .answer_wait(a, write, key, kept, answer_done)
        .map_err(read_failed)?;
    if let Wrote::New(done) = &got {
        answered(cx, &db, done, after);
    }
    if let Wrote::Refused(FlowRefused::WaitChanged) = &got {
        // 內容變了重問: the words now, to ask again with
        let latest = db
            .waits_of(&w.project)
            .map_err(read_failed)?
            .into_iter()
            .rev()
            .find(|v| v.wait.key == w.key)
            .map(|v| wait_json(&v));
        let (status, mut v) = refusal_of(&FlowRefused::WaitChanged);
        v["wait"] = latest.unwrap_or(Value::Null);
        return Ok(with_request_id(status, v));
    }
    wrote(got, |a| json!({ "answer": answer_json(&a.row) }))
}

fn project_done(p: &ProjectRow) -> String {
    kept_text(
        StatusCode::OK,
        &json!({ "project": p.id, "rev": p.rev, "budget_milli": p.budget_milli }),
    )
}

/// A limit raised past the usage answers every step it held (`raised`, aibd's) and moves them.
/// One that can not be moved stays open and is said in the log; the others go on (aeb5c int6 L3,
/// afb95 int6 N5: the limit is set already, and the request asked again is only its answer).
fn free_held(cx: &FourCx<'_>, db: &FlowDb, p: &ProjectRow, now: &str) -> Result<(), Refused> {
    let used = db.usage_total(&p.id).map_err(read_failed)?;
    if usage_at_limit(used, p.budget_milli) {
        return Ok(());
    }
    for v in db.waits_of(&p.id).map_err(read_failed)? {
        if !v.open() || v.wait.kind != WAIT_USAGE_LIMIT {
            continue;
        }
        let a = WaitAnswerRow {
            id: new_id(ANSWER_ID_PREFIX).map_err(read_failed)?,
            wait: v.wait.id.clone(),
            answer: USAGE_RAISED.to_owned(),
            content_sha256: v.wait.content_sha256.clone(),
            by: AIBD_BY.to_owned(),
            at: now.to_owned(),
        };
        let Ok(step) = held_step(cx, &v.wait, false) else {
            tracing::warn!(wait = %v.wait.id, "dev-flow: a step held at the limit stays held");
            continue;
        };
        let (write, after) = halves(step);
        match db.answer_wait_aibd(a, write) {
            Ok(Some(done)) => answered(cx, db, &done, after),
            Ok(None) => {}
            Err(e) => {
                tracing::warn!(wait = %v.wait.id, error = %e, "dev-flow: a step held at the limit stays held");
            }
        }
    }
    Ok(())
}

/// `dev_flow_usage_limit_set` (the page): the limit (none: no limit) at the project's rev.
fn limit_answer(cx: &FourCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: LimitBody = parse(body, LIMIT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    if b.budget_milli
        .is_some_and(|m| !(1..=BUDGET_MAX).contains(&m))
    {
        return Err(bad(
            "budget_milli",
            "budget_milli is 1 or more (thousandths), or null for no limit",
        ));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    if let Some(first) = seen_before(&db, &key)? {
        return first;
    }
    // 6.2.2 §2.1 (aeb5c 6.2 M1): a limit raised moves the steps it held, none while a rollback runs
    if db
        .rollback_running(&b.project)
        .map_err(read_failed)?
        .is_some()
    {
        return refused_as(FlowRefused::RollbackRunning);
    }
    let w = db
        .set_budget(b.project, b.rev, b.budget_milli, key, kept, project_done)
        .map_err(read_failed)?;
    if let Wrote::New(p) = &w {
        free_held(cx, &db, p, &fresh.now)?;
    }
    wrote(
        w,
        |p| json!({ "project": p.id, "rev": p.rev, "budget_milli": p.budget_milli }),
    )
}

/// The project's 用量: what its AIs' turns took and what else is counted, in tokens written and
/// newly read. No number told at all is not known, never 0 (R33); `more`: something worked here
/// told none, so there is more than it says.
pub(crate) fn usage_line(db: &FlowDb, project: &str) -> aib_store::Result<Value> {
    let budget = db.project(project)?.and_then(|p| p.budget_milli);
    let used = db.usage_total(project)?;
    let known = db.usage_known(project)?;
    Ok(json!({
        "used_milli": known.any.then_some(used),
        "more": known.any && !known.all,
        "budget_milli": budget,
        "past_80": budget.is_some_and(|b| usage_past_80(used, b)),
        "at_limit": usage_at_limit(used, budget),
    }))
}

/// `GET /api/v1/dev-flow/projects/{id}/waits`: 等你, the usage and its limit, the fast lane's
/// limits (constants, shown and not changed here), and the rollback running if one is.
fn read_answer(cx: &FourCx<'_>, project: &str) -> Said {
    let db = cx.db()?;
    let Some(p) = db.project(project).map_err(read_failed)? else {
        return refused_as(FlowRefused::ProjectMissing);
    };
    let waits = db.waits_of(project).map_err(read_failed)?;
    let running = db.rollback_running(project).map_err(read_failed)?;
    let v = json!({
        "project": p.id,
        "rev": p.rev,
        "waits": waits.iter().map(wait_json).collect::<Vec<_>>(),
        "open": waits.iter().filter(|w| w.open()).count(),
        "usage": usage_line(&db, project).map_err(read_failed)?,
        "small": {
            "files_max": SMALL_FILES_MAX,
            "lines_max": SMALL_LINES_MAX,
            "time_times": SMALL_TIME_TIMES,
        },
        "rollback_running": running.map(|r| r.id),
    });
    Ok((StatusCode::OK, v))
}

pub(crate) fn page_answer(
    act: FourAct,
    cx: &FourCx<'_>,
    key: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        FourAct::SmallAdd => small_answer(cx, key, body, fresh),
        FourAct::WaitAnswer => wait_answer(cx, key, body, fresh),
        FourAct::UsageLimitSet => limit_answer(cx, key, body, fresh),
    }
}

fn fresh_for(act: FourAct) -> Option<Fresh> {
    let prefix = match act {
        FourAct::SmallAdd => ITEM_ID_PREFIX,
        FourAct::WaitAnswer | FourAct::UsageLimitSet => ANSWER_ID_PREFIX,
    };
    let id = crate::sessions::new_id(prefix).ok()?;
    Some(Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    })
}

/// Run `f` with this aibd's context, off the async threads.
async fn with_cx(st: &AppState, f: impl FnOnce(&FourCx<'_>) -> Said + Send + 'static) -> Said {
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let cx = FourCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            steps: crate::dev_flow_steps::steps(),
        };
        f(&cx)
    })
    .await;
    got.unwrap_or_else(|_| Err(not_finished()))
}

/// A page's act of the four.
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = FourAct::of(&body) else {
        return bad("invalid_request", "not an act of the four").into_response();
    };
    let Some(fresh) = fresh_for(act) else {
        return not_finished().into_response();
    };
    said(with_cx(&st, move |cx| page_answer(act, cx, &key, &body, fresh)).await)
}

/// `GET /api/v1/dev-flow/projects/{id}/waits`.
pub async fn waits(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if !id_ok(&id) {
        return bad("invalid_request", "project is an id").into_response();
    }
    said(with_cx(&st, move |cx| read_answer(cx, &id)).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_steps::stand::{Notes, Repo};
    use crate::dev_flow_steps::{CLAIM, CODE, REVIEW, REVIEW_PLAN};
    use crate::dev_flow_tickets::Ran;
    use crate::seat_worktree::{CannotCheck, FlowHead};
    use aib_store::flow::{NewProject, Request, RULEBOOK_GENERAL};

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const P: &str = "dfp_four";

    /// A stand-in for AIB's own reading of the work (R27): lines as given.
    struct Lines(Option<u64>);

    impl Inspect for Lines {
        fn keep_head(&self, _: &str, _: &str, _: FlowHead) -> Result<String, CannotCheck> {
            Err(CannotCheck::NoBase)
        }
        fn names_between(&self, _: &str, _: &str, _: &str) -> Result<Vec<String>, CannotCheck> {
            Ok(Vec::new())
        }
        fn before_claim(&self, _: &str, _: &str) -> Result<Vec<String>, CannotCheck> {
            Ok(Vec::new())
        }
        fn early(
            &self,
            _: &FlowDb,
            _: (&str, &str),
            _: &str,
            _: &str,
        ) -> Result<Vec<crate::dev_flow_brings::Early>, CannotCheck> {
            Ok(Vec::new())
        }
        fn head_now(&self, _: &str) -> Result<String, CannotCheck> {
            Err(CannotCheck::NoBase)
        }
        fn off_kept(
            &self,
            _: &FlowDb,
            _: &str,
            _: &str,
        ) -> Result<(), crate::dev_flow_folder::Not> {
            Ok(())
        }
        fn has_mod_tests(&self, _: &str, _: &str, _: &str) -> Result<bool, CannotCheck> {
            Ok(false)
        }
        fn commands(&self, _: &str, _: &str, _: &str) -> Result<Vec<Ran>, CannotCheck> {
            Ok(Vec::new())
        }
        fn lines_between(&self, _: &str, _: &str, _: &str) -> Result<u64, CannotCheck> {
            self.0.ok_or(CannotCheck::NoBase)
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        steps: Option<Arc<Steps>>,
        _dir: tempfile::TempDir,
    }

    impl Here {
        fn cx(&self) -> FourCx<'_> {
            FourCx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                steps: self.steps.clone(),
            }
        }

        fn act(&self, body: &Value, id: &str) -> (StatusCode, Value) {
            let act = FourAct::of(body).expect("an act of the four");
            let fresh = Fresh {
                id: id.to_owned(),
                now: AT.to_owned(),
            };
            match page_answer(act, &self.cx(), PAGE, body, fresh) {
                Ok(v) => v,
                Err(r) => (r.status, json!({ "code": r.code })),
            }
        }

        fn small(&self, id: &str, est_min: Option<i64>) -> ItemRow {
            let body = json!({
                "type": SMALL_ADD, "project": P, "name": format!("小事 {id}"),
                "how_to_test": "1. 打開還在", "est_min": est_min, "idem_key": format!("k-{id}"),
            });
            let (status, _) = self.act(&body, id);
            assert_eq!(status, StatusCode::OK, "precondition: small task");
            self.db.item(id).expect("read").expect("item")
        }

        fn plain(&self, id: &str) -> ItemRow {
            let it = NewItem {
                id: id.to_owned(),
                project: P.to_owned(),
                parent: None,
                name: id.to_owned(),
                how_to_test: "1. it runs".to_owned(),
                est_min: None,
            };
            let k = ReqKey {
                who: PAGE.to_owned(),
                req_key: format!("plain-{id}"),
                body_sha: id.to_owned(),
                at: AT.to_owned(),
            };
            let w = self
                .db
                .add_item(it, k, kept, |_| String::new())
                .expect("add");
            assert!(matches!(w, Wrote::New(_)), "precondition: item");
            self.db.item(id).expect("read").expect("item")
        }

        fn open(&self) -> Vec<WaitView> {
            let all = self.db.waits_of(P).expect("waits");
            all.into_iter().filter(|w| w.open()).collect()
        }
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let p = NewProject {
            id: P.to_owned(),
            name: "Kiwi".to_owned(),
            station: "draft".to_owned(),
            budget_milli: None,
            ruleset: RULEBOOK_GENERAL.to_owned(),
            created_at: AT.to_owned(),
        };
        let req = Request {
            who: PAGE.to_owned(),
            req_key: "p".to_owned(),
            body_sha: "p".to_owned(),
            answer: "{}".to_owned(),
            at: AT.to_owned(),
        };
        db.create_project(p, req).expect("project");
        let steps = Steps::new(crate::dev_flow_steps::Parts {
            db: db.clone(),
            store: store.clone(),
            keeper: None,
            resource: None,
            inspect: Arc::new(Repo::new()),
            call: Arc::new(Notes::default()),
        });
        Here {
            db,
            store,
            steps: Some(steps),
            _dir: dir,
        }
    }

    fn step(item: &str) -> Step {
        Step {
            item: item.to_owned(),
            who: "seat:seat_w1".to_owned(),
            from: CODE.to_owned(),
            to: REVIEW.to_owned(),
        }
    }

    fn seen(files: usize) -> Seen {
        Seen {
            files,
            head: Some("b".repeat(40)),
            claim: Some("a".repeat(40)),
        }
    }

    fn held(h: &Here, it: &ItemRow, files: usize, lines: Option<u64>) -> Option<WaitRow> {
        hold_before_step(&h.db, &Lines(lines), it, &step(&it.id), &seen(files), AT)
            .expect("hold")
            .map(|w| h.db.put_wait(w).expect("put").0)
    }

    fn answer(h: &Here, w: &WaitRow, answer: &str, sha: &str, k: &str) -> (StatusCode, Value) {
        let body = json!({
            "type": WAIT_ANSWER, "wait": w.id, "answer": answer, "content_sha256": sha,
            "idem_key": k,
        });
        h.act(&body, &format!("dfo_{k}"))
    }

    // DFF1 (§1 測試 1) a small task with no 怎麼試 is 400 how_to_test_required, nothing written;
    // with one it is a task in 快速通道 with its mark
    #[test]
    fn a_small_task_says_how_it_is_tested_and_follows_the_fast_lane() {
        let h = here();
        for empty in ["", "  \n "] {
            let body = json!({
                "type": SMALL_ADD, "project": P, "name": "改一個字",
                "how_to_test": empty, "idem_key": format!("e{}", empty.len()),
            });
            let (status, v) = h.act(&body, "dfi_empty");
            assert_eq!(
                (status, v["code"].as_str()),
                (StatusCode::BAD_REQUEST, Some("how_to_test_required")),
                "reason: small_without_tests"
            );
        }
        assert!(h.db.item("dfi_empty").expect("read").is_none());
        let it = h.small("dfi_s1", Some(10));
        assert!(
            h.db.is_small(&it.id).expect("read"),
            "reason: no_small_mark"
        );
        let snap = h.db.snapshot().expect("snap");
        let book = crate::dev_flow_rulebook::rulebook_of_item(&snap, &it.id);
        let book = book.map(|b| b.0);
        assert_eq!(
            book.as_deref(),
            Some(RULEBOOK_FAST),
            "reason: not_fast_lane"
        );
    }

    // DFF2 (§1 測試 2, 怎麼試) a small task past a limit is held and 等你 says how big; at the
    // limits it goes; another task with as many files is not held (先做不受影響的)
    #[test]
    fn a_small_task_grown_past_a_limit_waits_and_others_go_on() {
        let h = here();
        let it = h.small("dfi_s2", Some(10));
        assert!(held(&h, &it, SMALL_FILES_MAX, Some(SMALL_LINES_MAX)).is_none());
        let w = held(&h, &it, SMALL_FILES_MAX + 1, Some(1));
        let w = w.expect("reason: six_files_not_held");
        assert_eq!(w.kind, WAIT_SMALL_GROWN);
        let content: Value = serde_json::from_str(&w.content_json).expect("json");
        assert_eq!(content["files"], json!(SMALL_FILES_MAX + 1));
        assert_eq!(step_of(&w), Some(step(&it.id)), "reason: held_step_lost");
        let lines = held(&h, &it, 1, Some(SMALL_LINES_MAX + 1));
        assert!(lines.is_some(), "reason: lines_not_held");
        let other = h.plain("dfi_p1");
        assert!(
            held(&h, &other, 50, Some(5000)).is_none(),
            "reason: an_unrelated_task_held"
        );
    }

    // DFF3 (§1 測試 4, §4 內容變了重問) 照小事繼續 with the words shown moves on and is not asked
    // again; old words are 409 wait_changed with the new ones
    #[test]
    fn keep_small_is_asked_once_and_old_words_are_asked_again() {
        let h = here();
        let it = h.small("dfi_s3", None);
        let first = held(&h, &it, 6, None).expect("held");
        let second = held(&h, &it, 7, None).expect("held again");
        assert_ne!(first.id, second.id, "reason: new_words_same_row");
        let (status, v) = answer(&h, &second, SMALL_KEEP, &first.content_sha256, "a1");
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(v["code"], "wait_changed", "reason: old_words_taken");
        assert_eq!(
            v["wait"]["id"],
            json!(second.id),
            "reason: new_words_not_shown"
        );
        let (status, _) = answer(&h, &second, SMALL_KEEP, &second.content_sha256, "a2");
        assert_eq!(status, StatusCode::OK);
        assert!(
            held(&h, &it, 40, None).is_none(),
            "reason: asked_again_after_keep"
        );
        let (status, v) = answer(&h, &second, SMALL_KEEP, &second.content_sha256, "a3");
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("wait_answered"))
        );
    }

    // DFF4 (§1 測試 3) 轉一般流程 while the task still follows 快速通道 is 409 still_fast_lane;
    // an answer a kind does not take is 400
    #[test]
    fn general_is_taken_once_the_rulebook_is_general() {
        let h = here();
        let it = h.small("dfi_s4", None);
        let w = held(&h, &it, 9, None).expect("held");
        let (status, v) = answer(&h, &w, SMALL_GENERAL, &w.content_sha256, "g1");
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("still_fast_lane"))
        );
        let (status, v) = answer(&h, &w, USAGE_GO_ON, &w.content_sha256, "g2");
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("answer_not_for_kind"))
        );
        assert_eq!(h.open().len(), 1, "reason: a_refused_answer_closed_it");
    }

    // DFF5 (§3 怎麼試) a limit of 100: 80 reminds once, 85 not again; at 100 the step is held
    // (its ticket filed elsewhere) with 第 N 格; the limit raised answers it
    #[test]
    fn at_the_limit_the_next_step_waits_and_a_raised_limit_frees_it() {
        let h = here();
        let it = h.small("dfi_s5", None);
        let rev = h.db.project(P).expect("read").expect("p").rev;
        let set = |rev: i64, b: i64, k: &str| {
            let body = json!({
                "type": USAGE_LIMIT_SET, "project": P, "rev": rev, "budget_milli": b,
                "idem_key": k,
            });
            h.act(&body, "dfo_set")
        };
        assert_eq!(set(rev, 100, "l1").0, StatusCode::OK);
        let add = |m: i64| {
            record_usage(&h.db, &h.store, P, Some(&it.id), "claude", Some(m)).expect("usage")
        };
        assert!(add(80).warned.is_some(), "reason: no_80_reminder");
        assert!(add(5).warned.is_none(), "reason: reminded_every_time");
        assert!(
            held(&h, &it, 0, None).is_none(),
            "reason: held_below_the_limit"
        );
        assert!(add(15).warned.is_none());
        let w = held(&h, &it, 0, None).expect("reason: next_step_handed_out_at_the_limit");
        assert_eq!(w.kind, WAIT_USAGE_LIMIT);
        let content: Value = serde_json::from_str(&w.content_json).expect("json");
        assert_eq!(content["n"], json!(crate::dev_flow_split::cell_n(CODE)));
        let other = h.plain("dfi_p5");
        assert!(
            held(&h, &other, 0, None).is_some(),
            "reason: the_limit_is_the_projects",
        );
        let rev = h.db.project(P).expect("read").expect("p").rev;
        assert_eq!(set(rev, 1000, "l2").0, StatusCode::OK);
        let open: Vec<String> = h.open().into_iter().map(|v| v.wait.kind).collect();
        assert_eq!(
            open,
            [WAIT_USAGE_80.to_owned()],
            "reason: raised_limit_left_steps_held",
        );
    }

    /// The cell `item` is in.
    fn cell(h: &Here, item: &str) -> Option<String> {
        h.db.last_step(item).expect("step").map(|s| s.to_cell)
    }

    /// `item` moved from `from` to `to` by the step machine.
    fn walk(h: &Here, item: &str, from: &str, to: &str) {
        let s = Step {
            from: from.to_owned(),
            to: to.to_owned(),
            ..step(item)
        };
        let steps = h.steps.as_ref().expect("steps");
        assert!(steps.move_held(&s).expect("move"), "precondition: {to}");
    }

    fn rolling(h: &Here, item: &str, id: &str) {
        let r = aib_store::flow::NewRollback {
            id: id.to_owned(),
            project: P.to_owned(),
            item: item.to_owned(),
            undo_of: None,
            b: "b".repeat(40),
            h: "c".repeat(40),
            c: "d".repeat(40),
            list_sha256: "e".repeat(64),
            who: PAGE.to_owned(),
            at: AT.to_owned(),
            nth: None,
        };
        let row = h.db.begin_rollback(r).expect("begin");
        assert!(row.is_ok(), "precondition: rollback running");
    }

    // DFF11 (§4, aeb5c 6.2 M3) the answer and the step it moves are one write: 照小事繼續 puts
    // the task in its next cell; no step machine to make the step: 503 and the wait is open
    // still, never an answered wait over a task left where it was
    #[test]
    fn an_answer_moves_its_task_or_is_not_written() {
        let mut h = here();
        let it = h.small("dfi_m1", None);
        walk(&h, &it.id, CLAIM, CODE);
        let w = held(&h, &it, 9, None).expect("held");
        let steps = h.steps.take();
        let (status, v) = answer(&h, &w, SMALL_KEEP, &w.content_sha256, "m1");
        assert_eq!(
            (status, v["code"].as_str()),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Some("dev_flow_unavailable")
            )
        );
        assert_eq!(h.open().len(), 1, "reason: answered_without_its_step");
        assert_eq!(cell(&h, &it.id).as_deref(), Some(CODE));
        h.steps = steps;
        let (status, _) = answer(&h, &w, SMALL_KEEP, &w.content_sha256, "m2");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            cell(&h, &it.id).as_deref(),
            Some(REVIEW),
            "reason: answered_task_left_there"
        );
        assert!(h.open().is_empty());
        let moved = h.store.events_after(0, 1000).expect("events");
        let moved = moved
            .iter()
            .filter(|e| e.event_type == "dev_flow.step.moved")
            .count();
        assert!(moved >= 2, "reason: the_step_not_told {moved}");
    }

    // DFF12 (6.2.2 §2.1, aeb5c 6.2 M1) while a rollback runs nothing of 等你 or the limit moves a
    // task: the answer and the raised limit are 409 rollback_running, the waits open still; once
    // it ends the raised limit answers and moves
    #[test]
    fn nothing_moves_a_held_task_while_a_rollback_runs() {
        let h = here();
        let it = h.plain("dfi_m2");
        walk(&h, &it.id, CLAIM, CODE);
        let set = |b: i64, k: &str| {
            let rev = h.db.project(P).expect("read").expect("p").rev;
            let body = json!({
                "type": USAGE_LIMIT_SET, "project": P, "rev": rev, "budget_milli": b,
                "idem_key": k,
            });
            h.act(&body, "dfo_set")
        };
        assert_eq!(set(10, "n1").0, StatusCode::OK);
        record_usage(&h.db, &h.store, P, Some(&it.id), "claude", Some(10)).expect("usage");
        let w = held(&h, &it, 0, None).expect("held at the limit");
        rolling(&h, &it.id, "dfj_m2");
        let (status, v) = answer(&h, &w, USAGE_GO_ON, &w.content_sha256, "n2");
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("rollback_running"))
        );
        let (status, v) = set(1000, "n3");
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("rollback_running")),
            "reason: a_raised_limit_moves_under_a_rollback"
        );
        assert_eq!(cell(&h, &it.id).as_deref(), Some(CODE));
        let end = aib_store::flow::RollbackEndRow {
            id: "dfj_m2:end".to_owned(),
            rollback: "dfj_m2".to_owned(),
            result: aib_store::flow::ROLLBACK_STOPPED.to_owned(),
            snapshot: None,
            made: None,
            reason: None,
            at: AT.to_owned(),
        };
        assert!(h.db.end_rollback(end).expect("end"));
        assert_eq!(set(1000, "n4").0, StatusCode::OK);
        assert_eq!(
            cell(&h, &it.id).as_deref(),
            Some(REVIEW),
            "reason: a_raised_limit_left_its_task"
        );
    }

    // DFF14 (aeb5c int6 L3, afb95 int6 N5) a held step that does not read stays open; the ones
    // after it go on, and the limit's own answer is 200
    #[test]
    fn a_held_step_that_does_not_read_leaves_the_others_to_go_on() {
        let h = here();
        let it = h.plain("dfi_m4");
        walk(&h, &it.id, CLAIM, CODE);
        let set = |b: i64, k: &str| {
            let rev = h.db.project(P).expect("read").expect("p").rev;
            let body = json!({
                "type": USAGE_LIMIT_SET, "project": P, "rev": rev, "budget_milli": b,
                "idem_key": k,
            });
            h.act(&body, "dfo_set")
        };
        assert_eq!(set(10, "p1").0, StatusCode::OK);
        record_usage(&h.db, &h.store, P, Some(&it.id), "claude", Some(10)).expect("usage");
        let odd = hold_before_step(&h.db, &Lines(None), &it, &step(&it.id), &seen(0), AT)
            .expect("hold")
            .expect("held");
        let odd = WaitRow {
            id: "dfw_odd".to_owned(),
            key: "odd".to_owned(),
            step_json: Some("{}".to_owned()),
            ..odd
        };
        assert!(h.db.put_wait(odd).expect("put").1, "precondition: first");
        held(&h, &it, 0, None).expect("held at the limit");
        assert_eq!(set(1000, "p2").0, StatusCode::OK);
        assert_eq!(
            cell(&h, &it.id).as_deref(),
            Some(REVIEW),
            "reason: the_ones_after_it_left_held"
        );
        let open: Vec<String> = h.open().into_iter().map(|v| v.wait.id).collect();
        assert!(open.contains(&"dfw_odd".to_owned()), "reason: answered");
    }

    // DFF13 (6.2.1, aeb5c 6.2 L4) 轉一般流程 on a claim the fast lane held goes to the next cell of
    // 一般開發 (審做法), not to the one the fast lane named
    #[test]
    fn general_goes_to_its_own_next_cell() {
        let h = here();
        let it = h.small("dfi_m3", None);
        let s = Step {
            from: CLAIM.to_owned(),
            to: CODE.to_owned(),
            ..step(&it.id)
        };
        let w = hold_before_step(&h.db, &Lines(None), &it, &s, &seen(9), AT)
            .expect("hold")
            .expect("held");
        let w = h.db.put_wait(w).expect("put").0;
        let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
        raw.execute(
            "INSERT INTO rulebook_assigns (id, project, target, rulebook, by, at)
             VALUES ('dfg_m3', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![P, it.id, RULEBOOK_GENERAL, PAGE, AT],
        )
        .expect("assign");
        let (status, _) = answer(&h, &w, SMALL_GENERAL, &w.content_sha256, "g3");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            cell(&h, &it.id).as_deref(),
            Some(REVIEW_PLAN),
            "reason: the_fast_lanes_cell_kept"
        );
    }

    // DFF6 (§4 等太久不算同意) a wait has no time: asked long ago it is still open, nothing answers
    // it but the person, and this module arms no timer (R2, R13)
    #[test]
    fn a_wait_never_times_out() {
        let h = here();
        let it = h.small("dfi_s6", None);
        let old = WaitRow {
            id: "dfy_old".to_owned(),
            project: P.to_owned(),
            item: Some(it.id.clone()),
            kind: WAIT_SMALL_GROWN.to_owned(),
            key: format!("{WAIT_SMALL_GROWN}:{}", it.id),
            content_json: "{}".to_owned(),
            content_sha256: sha256_hex("{}"),
            step_json: None,
            made_at: "2026-12-10T09:00:00.000Z".to_owned(),
        };
        h.db.put_wait(old).expect("put");
        assert_eq!(h.open().len(), 1, "reason: an_old_wait_closed");
        let src = include_str!("dev_flow_four.rs");
        let code = src.split("#[cfg(test)]").next().unwrap_or_default();
        assert!(
            !code.contains("timers::") && !code.contains("tokio::time"),
            "reason: a_wait_times_out"
        );
    }

    // DFF7 every act here is the page's: a seat's token is refused before anything is read
    #[test]
    fn every_act_of_the_four_is_the_pages() {
        for act in FourAct::ALL {
            assert!(is_four_act(&json!({ "type": act.name() })));
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
        }
        assert!(crate::dev_flow_api::READS.contains(&crate::guard::DEV_FLOW_PROJECT_WAITS),);
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECT_WAITS));
        assert_eq!(page_only().status, StatusCode::FORBIDDEN);
    }

    // DFF9 (6.2.2 §2.1, afb95 L3) a rollback running holds its project: no seat named and no
    // merge back (409 rollback_running) until it ends; an item that is not there is not held
    #[test]
    fn a_running_rollback_holds_the_project() {
        let h = here();
        let it = h.plain("dfi_r1");
        assert!(not_rolling_back(&h.db, &it.id).is_ok());
        let r = aib_store::flow::NewRollback {
            id: "dfj_1".to_owned(),
            project: P.to_owned(),
            item: it.id.clone(),
            undo_of: None,
            b: "b".repeat(40),
            h: "c".repeat(40),
            c: "d".repeat(40),
            list_sha256: "e".repeat(64),
            who: PAGE.to_owned(),
            at: AT.to_owned(),
            nth: None,
        };
        let row = h.db.begin_rollback(r).expect("begin").expect("locked");
        let held = not_rolling_back(&h.db, &it.id).expect_err("reason: not_locked");
        assert_eq!(
            (held.status, held.code),
            (StatusCode::CONFLICT, "rollback_running")
        );
        assert!(not_rolling_back(&h.db, "dfi_none").is_ok());
        let end = aib_store::flow::RollbackEndRow {
            id: format!("{}:end", row.id),
            rollback: row.id.clone(),
            result: aib_store::flow::ROLLBACK_STOPPED.to_owned(),
            snapshot: None,
            made: None,
            reason: None,
            at: AT.to_owned(),
        };
        assert!(h.db.end_rollback(end).expect("end"));
        assert!(not_rolling_back(&h.db, &it.id).is_ok(), "reason: lock_left");
    }

    // DFF10 (6.2.1, 6.2.3, 6.2.2 §2.1, R10) the step machine asks 等你 before the wait for
    // space at every move, the wait going into the ticket's own transaction (nothing written
    // before it), and takes no ticket while a rollback runs; merge back and naming a seat ask
    // the lock too
    #[test]
    fn the_step_machine_asks_the_four_before_a_move() {
        let steps = include_str!("dev_flow_steps.rs");
        let ready = steps.split_once("    fn ready(").map_or("", |(_, r)| r);
        let ask = ready.find("let wait = match &mv {");
        let go = ready.find("if !held && self.go(&f.item.id, &m)? {");
        assert!(
            ask.is_some() && go.is_some() && ask < go,
            "reason: a_move_not_held_by_a_wait"
        );
        let to_ticket = ready.find("            wait,\n            folder: None,\n        };");
        assert!(
            to_ticket.is_some() && to_ticket < go,
            "reason: a_wait_not_the_tickets"
        );
        let src = include_str!("dev_flow_four.rs");
        let hold = src
            .split_once("pub(crate) fn hold_before_step(")
            .map_or("", |(_, r)| r);
        let hold = hold
            .split_once("pub fn record_usage(")
            .map_or("", |(h, _)| h);
        assert!(
            !hold.is_empty() && !hold.contains("put_wait(") && !steps.contains("put_wait("),
            "reason: a_wait_written_before_its_ticket"
        );
        let lock = "if rd(self.db.rollback_running(&f.item.project))?.is_some() {\n            \
                    return Err(Stop::Flow(FlowRefused::RollbackRunning));";
        assert!(steps.contains(lock), "reason: a_ticket_while_rolling_back");
        let api = include_str!("dev_flow_api.rs");
        let asks = api.matches("crate::dev_flow_four::not_rolling_back(&db, &b.item)");
        assert_eq!(asks.count(), 2, "reason: merge_or_seat_while_rolling_back");
        // aeb5c 6.2 M1: the page's other 合回 (a seat's copy) asks the folder, before it merges
        let seats = include_str!("seats.rs");
        let holds = seats.find("crate::dev_flow_rollback::holds_merge(&store, &at)");
        let merges = seats.find("crate::seat_worktree::merge_back(&tree, &hooks,");
        assert!(
            holds.is_some() && holds < merges,
            "reason: a_copy_merged_while_rolling_back"
        );
    }

    // DFF8 (R16, R22, R24) the page: every act of the four and of 一鍵退回 sent from it, read
    // again on the events, never on a timer, text only, each word the glossary's in four
    // languages; 等你's answer carries the words it showed
    #[test]
    fn the_page_shows_the_four_from_the_routes_and_events() {
        let js = include_str!("../../../apps/web/dist/dev-flow-four.js");
        let html = include_str!("../../../apps/web/dist/dev-flow.html");
        assert!(html.contains("dev-flow-four.js"), "reason: page_not_loaded");
        assert!(
            js.contains("/waits") && js.contains("/rollbacks"),
            "reason: route_not_read"
        );
        let rollback = crate::dev_flow_rollback::RollbackAct::ALL.map(|a| a.name());
        for act in FourAct::ALL.map(FourAct::name).into_iter().chain(rollback) {
            assert!(js.contains(&format!("'{act}'")), "reason: act {act}");
        }
        assert!(
            js.contains("content_sha256: w.content_sha256"),
            "reason: answer_blind"
        );
        assert!(js.contains("'dev_flow.wait.made'") && js.contains("'dev_flow.rollback.ended'"));
        assert!(
            !js.contains("setInterval") && !js.contains("setTimeout"),
            "reason: polls"
        );
        assert!(!js.contains("innerHTML"), "reason: html_from_words");
        let glossary = include_str!("../../../docs/i18n/GLOSSARY-aib2.json");
        let g: Value = serde_json::from_str(glossary).expect("json");
        let terms = g["terms"].as_array().expect("terms");
        let mut n = 0;
        let ours = |k: &str| k.starts_with("ui.devflow.four.");
        for t in terms.iter().filter(|t| t["key"].as_str().is_some_and(ours)) {
            for lang in ["zh-TW", "en", "ja", "ko"] {
                let w = t[lang].as_str().expect("reason: term_without_lang");
                assert!(
                    js.contains(w),
                    "reason: page_word_differs {} {lang}",
                    t["key"]
                );
            }
            n += 1;
        }
        assert!(n >= 60, "reason: glossary_not_read");
    }
}
