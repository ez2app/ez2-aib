//! AI Dev Flow, the built-in plugin `ai-dev-flow` (FLOW 1.1 part 1, 做法 r2; 18992 r1/r2, aeb5c
//! r1): aibd's half of its own database file ([`aib_store::flow::FlowDb`]).
//!
//! - `GET /api/v1/dev-flow/projects`: `{projects: [...]}`, oldest first.
//! - `GET /api/v1/dev-flow/projects/{id}`: one project, or 404 `not_found`.
//! - act `dev_flow_project_create {type, name, idem_key}` (`POST /api/v1/act`): the built-in page
//!   in this pairing only (seat_input refuses a user folder page and a seat's token, 做法 r2 L1).
//!   The same caller with the same `idem_key` and body gets the first answer again; another
//!   body is 409 `idem_conflict`. A key this body does not take is 400 `unknown_field` (R29).
//!
//! The plugin switched off: every route and the act answer 409 `plugin_off` (as disk-clean). The
//! file that did not open at start: 503 `dev_flow_unavailable` with the reason kept from the
//! open (never dropped with `.ok()`, 做法 r2 第 5 節); aibd itself runs on.
//!
//! **Events.** A new row is written with `journaled = 0`, then its event goes to the main
//! database's `events` with a fixed `event_id` ([`aib_store::flow::event_id`]), then the row is
//! marked. At start, [`reconcile`] looks for each unmarked row's event in `events` first: there,
//! the row is only marked; not there, the event is written and the row marked (one layer,
//! 18992 L1). A write that meets the same `event_id` counts as there; any other failure (a
//! sequence conflict among them) is logged and the row waits for the next start. Payloads carry
//! ids only (R32): a project's name stays in the local file.
//!
//! FLOW 1.2 (做法 r3 §3, 18992 L1): every event of a project, its tickets' and step moves'
//! too, is on one aggregate, `dev-flow:project:<id>` ([`aggregate_of`]), and takes the next
//! sequence of the main database ([`Store::append_next`]); this file keeps none. The items,
//! tickets, roles and the verdict are [`crate::dev_flow_api`]'s.

use crate::api::AppState;
use crate::guard::{request_id, Caller};
use aib_core::flowrec::event::{
    AI_LANG_CHANGED, BREAKDOWN_MADE, DRAFT_LOCKED, DRAFT_MADE, LOOKBACK, POINT_PUT,
    PROJECT_CREATED, ROLLBACK_ENDED, ROLLBACK_STARTED, RULEBOOK_ASSIGNED, RULEBOOK_CHANGED,
    RULEBOOK_LIST_CHANGED, SENT_BACK, STEP_MOVED, SUMMARY_HEARD, SUMMARY_MADE, SUMMARY_STARTED,
    TEAM_PLANNED, TICKET_FILED, WAIT_ANSWERED, WAIT_MADE,
};
use aib_store::flow::{Created, FlowDb, FlowTable, NewProject, ProjectRow, Request, Unjournaled};
use aib_store::{NewEvent, Store, StoreError};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// The built-in plugin's name (its switch is read by it).
pub const PLUGIN: &str = "ai-dev-flow";
/// The act that creates a project.
pub const CREATE: &str = "dev_flow_project_create";
/// The key under `capabilities` of `GET /api/v1/version`, there only while the plugin is on.
pub const CAPABILITY: &str = "ai_dev_flow";
/// The version of this API the capability names.
pub const API: u32 = 1;
/// The main database's `aggregate_type` of a project's events.
pub const AGGREGATE_PROJECT: &str = "dev_flow_project";
/// A project's `aggregate_id` is this and its id (做法 r3 §3: never a bare id another
/// aggregate could have).
pub const AGGREGATE_PREFIX: &str = "dev-flow:project:";
/// The main database's `aggregate_type` of a rulebook's events (FLOW 2.1).
pub const AGGREGATE_RULEBOOK: &str = "dev_flow_rulebook";
/// A rulebook's `aggregate_id` is this and its id.
pub const RULEBOOK_PREFIX: &str = "dev-flow:rulebook:";
/// Where a new project starts.
pub const STATION_FIRST: &str = "draft";
/// The rules a project follows until rulesets come (2.2).
pub const RULESET_BUILTIN: &str = "builtin:general";
/// The longest project name taken, in characters.
pub const NAME_MAX: usize = 200;
/// The longest `idem_key` taken, in bytes (printable ASCII, as message_send).
pub const IDEM_MAX: usize = 64;
/// A new project's id: this and 16 hex digits.
pub const PROJECT_ID_PREFIX: &str = "dfp_";

const NOT_YET: &str = "the AI Dev Flow file has not been opened yet";

/// The file as the server left it: open, or the reason it is not.
pub type Opened = Result<Arc<FlowDb>, String>;

static OPENED: OnceLock<Opened> = OnceLock::new();

/// The server sets this once at start.
pub fn set_opened(o: Opened) {
    let _ = OPENED.set(o);
}

/// The file, or why it is not open.
pub fn opened() -> Opened {
    match OPENED.get() {
        Some(o) => o.clone(),
        None => Err(NOT_YET.to_owned()),
    }
}

/// Is the built-in plugin switched on now? Reads the switches file: blocking.
pub(crate) fn plugin_on() -> bool {
    let Some(h) = crate::plugins_page::home_now() else {
        return false;
    };
    crate::plugins_page::builtin_on(&h, PLUGIN)
}

/// `capabilities.ai_dev_flow` on the version body while the plugin is on (做法 r2 M2): the
/// API's version, its reads and its acts (1.2 做法 r3 §4).
pub fn add_capability(v: &mut Value, switched_on: bool) {
    if switched_on {
        v["capabilities"][CAPABILITY] = json!({
            "api": API,
            "reads": crate::dev_flow_api::READS.as_slice(),
            "acts": crate::dev_flow_api::ACTS.as_slice(),
        });
    }
}

/// Open `path` (building it when missing, for this user only), mark its sidecars owner only and
/// bring the events of its unmarked rows into `store`. The error is the reason the routes give.
pub fn start(path: &Path, store: &Store) -> Opened {
    let db = open_at(path)?;
    if let Err(e) = crate::platform::restrict_db_sidecars(path) {
        tracing::warn!(error = %e, "dev-flow file sidecars not restricted");
    }
    match reconcile(&db, store) {
        Ok(r) if r == Reconciled::default() => {}
        Ok(r) => tracing::info!(
            marked = r.marked,
            written = r.written,
            failed = r.failed,
            later = r.later,
            "dev-flow rows' events reconciled"
        ),
        Err(e) => tracing::warn!(error = %e, "dev-flow rows not reconciled"),
    }
    // FLOW 1.1b part 2a: the spans a stop left are joined before any ticket (dev_flow_time)
    crate::dev_flow_time::install(Arc::clone(&db), plugin_on());
    Ok(db)
}

/// [`FlowDb::open`] with aibd's private file maker; the error as text.
pub fn open_at(path: &Path) -> Opened {
    match FlowDb::open(path, &crate::platform::new_private_file) {
        Ok(db) => Ok(Arc::new(db)),
        Err(e) => Err(e.to_string()),
    }
}

// ---- events ----

/// What [`journal_row`] did with one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Journaled {
    /// Its event was there: only marked.
    Marked,
    /// Its event was written, then the row marked.
    Written,
    /// No row left to make its event of (its item gone): left as it is.
    NotYet,
}

/// What [`reconcile`] did, row by row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Reconciled {
    pub marked: usize,
    pub written: usize,
    pub failed: usize,
    pub later: usize,
}

/// A project's `aggregate_id` in the main database.
pub fn aggregate_of(project: &str) -> String {
    format!("{AGGREGATE_PREFIX}{project}")
}

/// One event of `project`'s aggregate; [`Store::append_next`] gives it its sequence (1 here
/// is what a project's first event has).
fn flow_event(
    table: FlowTable,
    id: &str,
    project: &str,
    kind: &str,
    at: &str,
    payload: Value,
) -> NewEvent {
    NewEvent {
        event_id: aib_store::flow::event_id(table, id),
        aggregate_type: AGGREGATE_PROJECT.into(),
        aggregate_id: aggregate_of(project),
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload,
    }
}

fn project_event(id: &str, at: &str) -> NewEvent {
    let payload = json!({ "project_id": id });
    flow_event(FlowTable::Projects, id, id, PROJECT_CREATED, at, payload)
}

/// The event of an unmarked row (ids, kind, cells and time only, R32); none when the row is
/// gone or its item is.
fn event_of(db: &FlowDb, row: &Unjournaled) -> aib_store::Result<Option<NewEvent>> {
    match row.table {
        FlowTable::Projects => {
            let at = match db.project(&row.id)? {
                Some(p) => p.created_at,
                None => crate::sessions::now_rfc3339(),
            };
            Ok(Some(project_event(&row.id, &at)))
        }
        FlowTable::Tickets => {
            let Some(t) = db.ticket(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": t.project,
                "item_id": t.item,
                "ticket_id": t.id,
                "kind": t.kind,
                "at": t.at,
            });
            let ev = flow_event(row.table, &t.id, &t.project, TICKET_FILED, &t.at, payload);
            Ok(Some(ev))
        }
        FlowTable::Steps => {
            let Some(s) = db.step(&row.id)? else {
                return Ok(None);
            };
            let Some(item) = db.item(&s.item)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": item.project,
                "item_id": s.item,
                "step_id": s.id,
                "from": s.from_cell,
                "to": s.to_cell,
                "at": s.at,
            });
            let ev = flow_event(row.table, &s.id, &item.project, STEP_MOVED, &s.at, payload);
            Ok(Some(ev))
        }
        // 甲段其餘 §E: the person's 「不對」, ids and line numbers only (what was seen stays here)
        FlowTable::SendBacks => {
            let Some(b) = db.sendback(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": b.project,
                "item_id": b.item,
                "ticket_id": b.id,
                "lines": b.lines,
                "at": b.at,
            });
            let ev = flow_event(row.table, &b.id, &b.project, SENT_BACK, &b.at, payload);
            Ok(Some(ev))
        }
        // FLOW 2.1: a rulebook's new version, its id, number and SHA-256 only (the page reads
        // it again on this); on the rulebook's own aggregate, it is no project's
        FlowTable::RulebookVersions => {
            let Some(v) = db.version_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "rulebook_id": v.rulebook,
                "version": v.version,
                "sha256": v.sha256,
                "at": v.at,
            });
            Ok(Some(NewEvent {
                event_id: aib_store::flow::event_id(row.table, &v.id),
                aggregate_type: AGGREGATE_RULEBOOK.into(),
                aggregate_id: format!("{RULEBOOK_PREFIX}{}", v.rulebook),
                sequence: 1,
                event_type: RULEBOOK_CHANGED.into(),
                correlation_id: None,
                occurred_at: v.at.clone(),
                payload,
            }))
        }
        // FLOW 2.1 (aeb5c r2 L2): a project's ai_lang set; the page reads the preview again
        FlowTable::Settings => {
            let Some(s) = db.setting(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": s.project,
                "setting_id": s.id,
                "ai_lang": s.ai_lang,
                "at": s.at,
            });
            let ev = flow_event(
                row.table,
                &s.id,
                &s.project,
                AI_LANG_CHANGED,
                &s.at,
                payload,
            );
            Ok(Some(ev))
        }
        // FLOW 2.2: a rulebook named for a project or an item, ids only
        FlowTable::Assigns => {
            let Some(a) = db.assign_row(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": a.project,
                "assign_id": a.id,
                "target_id": a.target,
                "rulebook_id": a.rulebook,
                "at": a.at,
            });
            let ev = flow_event(
                row.table,
                &a.id,
                &a.project,
                RULEBOOK_ASSIGNED,
                &a.at,
                payload,
            );
            Ok(Some(ev))
        }
        // FLOW 2.2: the list changed (a name, a delete, an undelete), on the rulebook's own
        // aggregate; its id only (never the name: the page reads the list again)
        FlowTable::Names | FlowTable::Marks => {
            let got = if row.table == FlowTable::Names {
                db.name_row(&row.id)?.map(|n| (n.rulebook, n.at))
            } else {
                db.rb_mark_row(&row.id)?.map(|m| (m.rulebook, m.at))
            };
            let Some((rulebook, at)) = got else {
                return Ok(None);
            };
            Ok(Some(NewEvent {
                event_id: aib_store::flow::event_id(row.table, &row.id),
                aggregate_type: AGGREGATE_RULEBOOK.into(),
                aggregate_id: format!("{RULEBOOK_PREFIX}{rulebook}"),
                sequence: 1,
                event_type: RULEBOOK_LIST_CHANGED.into(),
                correlation_id: None,
                occurred_at: at.clone(),
                payload: json!({ "rulebook_id": rulebook, "at": at }),
            }))
        }
        // 3.2.3: a 回頭看單, ids, status and the done share only (the AI's words stay in the file)
        FlowTable::Lookbacks => {
            let Some(l) = db.lookback(&row.id)? else {
                return Ok(None);
            };
            let Some(item) = db.item(&l.task)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": item.project,
                "item_id": l.task,
                "lookback_id": l.id,
                "status": l.status,
                "done_pct": l.done_pct,
                "at": l.at,
            });
            let ev = flow_event(row.table, &l.id, &item.project, LOOKBACK, &l.at, payload);
            Ok(Some(ev))
        }
        // FLOW 4.1: a draft made and a draft locked, ids, version and hash only (R32: no row
        // of it, no word of the talk)
        FlowTable::Drafts => {
            let Some(d) = db.draft_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = draft_payload(&d, &d.made_at);
            let ev = flow_event(
                row.table, &d.id, &d.project, DRAFT_MADE, &d.made_at, payload,
            );
            Ok(Some(ev))
        }
        FlowTable::DraftLocks => {
            let Some(d) = db.draft_by_id(&row.id)? else {
                return Ok(None);
            };
            let Some(at) = d.lock.as_ref().map(|l| l.at.clone()) else {
                return Ok(None);
            };
            let payload = draft_payload(&d, &at);
            let ev = flow_event(row.table, &d.id, &d.project, DRAFT_LOCKED, &at, payload);
            Ok(Some(ev))
        }
        // 18992 4.1 r1 L1: a point written, ids and its rev only (no word of it, R32)
        FlowTable::PointPuts => {
            let Some(p) = db.point_put(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": p.project,
                "point_id": p.point,
                "rev": p.rev,
                "at": p.at,
            });
            let ev = flow_event(row.table, &p.id, &p.project, POINT_PUT, &p.at, payload);
            Ok(Some(ev))
        }
        // FLOW 5.1.1 (18992 r1 L2): one event a breakdown, its version and the draft's only
        FlowTable::Breakdowns => {
            let Some(b) = db.breakdown_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": b.project,
                "breakdown_id": b.id,
                "version": b.version,
                "draft_version": b.draft_version,
                "at": b.at,
            });
            let ev = flow_event(row.table, &b.id, &b.project, BREAKDOWN_MADE, &b.at, payload);
            Ok(Some(ev))
        }
        // FLOW 5.2: ids, versions, brands and how a brand ended only; never a word of what a
        // reading seat said nor of the summary (R32: the page reads them with the route)
        FlowTable::SummaryRounds => {
            let Some(r) = db.summary_round(&row.id)? else {
                return Ok(None);
            };
            let brands: Value = serde_json::from_str(&r.brands_json).unwrap_or(Value::Null);
            let payload = json!({
                "project_id": r.project,
                "round_id": r.id,
                "breakdown_version": r.breakdown_version,
                "tree_rev": r.tree_rev,
                "brands": brands,
                "at": r.at,
            });
            let ev = flow_event(
                row.table,
                &r.id,
                &r.project,
                SUMMARY_STARTED,
                &r.at,
                payload,
            );
            Ok(Some(ev))
        }
        FlowTable::SummaryFindings => {
            let Some(f) = db.finding_by_id(&row.id)? else {
                return Ok(None);
            };
            let Some(r) = db.summary_round(&f.summary)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": r.project,
                "round_id": r.id,
                "finding_id": f.id,
                "brand": f.brand,
                "ended": f.ended,
                "at": f.at,
            });
            let ev = flow_event(row.table, &f.id, &r.project, SUMMARY_HEARD, &f.at, payload);
            Ok(Some(ev))
        }
        FlowTable::Summaries => {
            let Some(z) = db.summary_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": z.project,
                "summary_id": z.id,
                "round_id": z.round,
                "headline": z.headline,
                "at": z.at,
            });
            let ev = flow_event(row.table, &z.id, &z.project, SUMMARY_MADE, &z.at, payload);
            Ok(Some(ev))
        }
        FlowTable::TeamPlans => {
            let Some(t) = db.team_plan_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": t.project,
                "plan_id": t.id,
                "version": t.version,
                "from_ai": t.from_ai,
                "at": t.at,
            });
            let ev = flow_event(row.table, &t.id, &t.project, TEAM_PLANNED, &t.at, payload);
            Ok(Some(ev))
        }
        // FLOW 6.2: ids, kinds and codes only; a wait's words stay in the file (the page reads
        // them with the route)
        FlowTable::Waits => {
            let Some(w) = db.wait_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": w.project,
                "wait_id": w.id,
                "item_id": w.item,
                "kind": w.kind,
                "at": w.made_at,
            });
            let ev = flow_event(row.table, &w.id, &w.project, WAIT_MADE, &w.made_at, payload);
            Ok(Some(ev))
        }
        FlowTable::WaitAnswers => {
            let Some(a) = db.wait_answer_by_id(&row.id)? else {
                return Ok(None);
            };
            let Some(w) = db.wait_by_id(&a.wait)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": w.project,
                "wait_id": w.id,
                "answer_id": a.id,
                "answer": a.answer,
                "at": a.at,
            });
            let ev = flow_event(row.table, &a.id, &w.project, WAIT_ANSWERED, &a.at, payload);
            Ok(Some(ev))
        }
        FlowTable::Rollbacks => {
            let Some(r) = db.rollback_by_id(&row.id)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": r.project,
                "rollback_id": r.id,
                "item_id": r.item,
                "n": r.n,
                "undo_of": r.undo_of,
                "at": r.at,
            });
            let ev = flow_event(
                row.table,
                &r.id,
                &r.project,
                ROLLBACK_STARTED,
                &r.at,
                payload,
            );
            Ok(Some(ev))
        }
        FlowTable::RollbackEnds => {
            let Some(e) = db.rollback_end_by_id(&row.id)? else {
                return Ok(None);
            };
            let Some(r) = db.rollback_by_id(&e.rollback)? else {
                return Ok(None);
            };
            let payload = json!({
                "project_id": r.project,
                "rollback_id": r.id,
                "end_id": e.id,
                "result": e.result,
                "snapshot": e.snapshot,
                "made": e.made,
                "at": e.at,
            });
            let ev = flow_event(row.table, &e.id, &r.project, ROLLBACK_ENDED, &e.at, payload);
            Ok(Some(ev))
        }
    }
}

/// A draft's event payload: the project, the draft's id, its version and hash, and when.
fn draft_payload(d: &aib_store::flow::DraftRow, at: &str) -> Value {
    json!({
        "project_id": d.project,
        "draft_id": d.id,
        "version": d.version,
        "sha256": d.sha256,
        "at": at,
    })
}

/// One row's event into `store`, looked for first (18992 L1), then the row marked.
fn journal_row(db: &FlowDb, store: &Store, row: &Unjournaled) -> aib_store::Result<Journaled> {
    let there = store.has_event(&row.event_id())?;
    journal_row_seen(db, store, row, there)
}

/// [`journal_row`] once `there` says whether the event was found (a test's way in: not found,
/// then found on write, 18992 1.1 完成 L1).
fn journal_row_seen(
    db: &FlowDb,
    store: &Store,
    row: &Unjournaled,
    there: bool,
) -> aib_store::Result<Journaled> {
    if there {
        db.mark_journaled(row.table, row.id.clone())?;
        return Ok(Journaled::Marked);
    }
    let Some(ev) = event_of(db, row)? else {
        return Ok(Journaled::NotYet);
    };
    match store.append_next(ev) {
        Ok(_) => {}
        // not found, then found on write: the event is there (its id is fixed)
        Err(e) if e.is_event_id_taken() => {}
        Err(e) => return Err(e),
    }
    db.mark_journaled(row.table, row.id.clone())?;
    Ok(Journaled::Written)
}

/// A row just written: its event now; when that fails the row stays unmarked and the next
/// start writes it.
pub(crate) fn journal_new(db: &FlowDb, store: &Store, table: FlowTable, id: &str) {
    let un = Unjournaled {
        table,
        id: id.to_owned(),
    };
    if let Err(e) = journal_row(db, store, &un) {
        tracing::warn!(
            table = table.as_str(),
            id = %id,
            error = %e,
            "dev-flow row's event not written"
        );
    }
}

/// At start: every unmarked row's event, once. A row that fails is logged and left for the
/// next start; aibd goes on.
pub fn reconcile(db: &FlowDb, store: &Store) -> aib_store::Result<Reconciled> {
    let mut out = Reconciled::default();
    for row in db.unjournaled()? {
        match journal_row(db, store, &row) {
            Ok(Journaled::Marked) => out.marked += 1,
            Ok(Journaled::Written) => out.written += 1,
            Ok(Journaled::NotYet) => out.later += 1,
            Err(e) => {
                tracing::warn!(
                    table = row.table.as_str(),
                    id = %row.id,
                    error = %e,
                    "dev-flow row's event not written"
                );
                out.failed += 1;
            }
        }
    }
    Ok(out)
}

// ---- answers ----

/// A refusal: `{code, message, request_id}` with its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub(crate) status: StatusCode,
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl Refused {
    pub(crate) fn new(
        status: StatusCode,
        code: &'static str,
        message: impl Into<String>,
    ) -> Refused {
        Refused {
            status,
            code,
            message: message.into(),
        }
    }

    pub(crate) fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({ "code": self.code, "message": self.message, "request_id": request_id() })),
        )
            .into_response()
    }
}

pub(crate) type Answer = Result<Value, Refused>;

fn answer(a: Answer) -> Response {
    match a {
        Ok(v) => Json(v).into_response(),
        Err(r) => r.into_response(),
    }
}

fn unavailable(reason: String) -> Refused {
    Refused {
        status: StatusCode::SERVICE_UNAVAILABLE,
        code: "dev_flow_unavailable",
        message: reason,
    }
}

pub(crate) fn read_failed(e: StoreError) -> Refused {
    tracing::warn!(error = %e, "dev-flow file not read");
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "the AI Dev Flow file could not be read; see the log",
    )
}

pub(crate) fn not_finished() -> Refused {
    Refused::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "the request did not finish",
    )
}

/// The plugin on and the file open, in that order.
pub(crate) fn gate(on: bool, opened: Opened) -> Result<Arc<FlowDb>, Refused> {
    if !on {
        return Err(Refused::new(
            StatusCode::CONFLICT,
            "plugin_off",
            "AI Dev Flow is switched off",
        ));
    }
    opened.map_err(unavailable)
}

pub(crate) fn project_json(p: &ProjectRow) -> Value {
    json!({
        "id": p.id,
        "name": p.name,
        "station": p.station,
        "budget_milli": p.budget_milli,
        "ruleset": p.ruleset,
        "rev": p.rev,
        "tree_rev": p.tree_rev,
        "created_at": p.created_at,
    })
}

/// A new project as the file will hold it (rev and tree_rev start at 1).
fn row_of(p: &NewProject) -> ProjectRow {
    ProjectRow {
        id: p.id.clone(),
        name: p.name.clone(),
        station: p.station.clone(),
        budget_milli: p.budget_milli,
        ruleset: p.ruleset.clone(),
        rev: 1,
        tree_rev: 1,
        created_at: p.created_at.clone(),
        journaled: false,
    }
}

fn list_answer(on: bool, opened: Opened) -> Answer {
    let db = gate(on, opened)?;
    let rows = db.projects().map_err(read_failed)?;
    // 9ad07 Q1 (DESIGN-r40-council-autoitem r4): the default 「共同對話」 is not listed
    let (_, hidden) = db.chat_hidden().map_err(read_failed)?;
    let rows = rows.iter().filter(|p| !hidden.contains(&p.id));
    Ok(json!({ "projects": rows.map(project_json).collect::<Vec<_>>() }))
}

fn project_answer(on: bool, opened: Opened, id: &str) -> Answer {
    let db = gate(on, opened)?;
    match db.project(id).map_err(read_failed)? {
        Some(p) => Ok(project_json(&p)),
        None => Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        )),
    }
}

/// `GET /api/v1/dev-flow/projects`.
pub async fn list() -> Response {
    let got = tokio::task::spawn_blocking(|| list_answer(plugin_on(), opened())).await;
    answer(got.unwrap_or_else(|_| Err(not_finished())))
}

/// `GET /api/v1/dev-flow/projects/{id}`.
pub async fn one(UrlPath(id): UrlPath<String>) -> Response {
    let read = move || project_answer(plugin_on(), opened(), &id);
    let got = tokio::task::spawn_blocking(read).await;
    answer(got.unwrap_or_else(|_| Err(not_finished())))
}

// ---- the act ----

/// `dev_flow_project_create`'s body; any other key is refused (R29).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateBody {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    idem_key: String,
}

/// A name as shown: 1–[`NAME_MAX`] characters, trimmed, no control or direction character.
pub(crate) fn name_ok(s: &str) -> bool {
    let n = s.chars().count();
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=NAME_MAX).contains(&n) && s.trim() == s && !s.chars().any(odd)
}

pub(crate) fn idem_ok(k: &str) -> bool {
    (1..=IDEM_MAX).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_graphic())
}

fn parse_create(body: &Value) -> Result<CreateBody, Refused> {
    let b: CreateBody = serde_json::from_value(body.clone()).map_err(|e| {
        if e.to_string().starts_with("unknown field") {
            Refused::new(
                StatusCode::BAD_REQUEST,
                "unknown_field",
                "only type, name and idem_key are taken",
            )
        } else {
            Refused::new(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "body must be {type, name, idem_key}, each text",
            )
        }
    })?;
    if b.kind != CREATE {
        return Err(Refused::new(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "type must be dev_flow_project_create",
        ));
    }
    if !name_ok(&b.name) {
        return Err(Refused::new(
            StatusCode::BAD_REQUEST,
            "name",
            "name is 1-200 characters, trimmed, no control characters",
        ));
    }
    if !idem_ok(&b.idem_key) {
        return Err(Refused::new(
            StatusCode::BAD_REQUEST,
            "idem_key",
            "idem_key is 1-64 printable ASCII characters",
        ));
    }
    Ok(b)
}

/// SHA-256 of the body as JSON with its keys in order (serde_json's map is sorted).
pub(crate) fn body_sha(body: &Value) -> String {
    let d = Sha256::digest(body.to_string().as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// The act, blocking: `who` is the caller's key, `id` the new project's id if one is made.
pub(crate) fn create_answer(
    on: bool,
    opened: Opened,
    store: &Store,
    who: &str,
    body: &Value,
    id: String,
    now: String,
) -> Answer {
    let db = gate(on, opened)?;
    let b = parse_create(body)?;
    let p = NewProject {
        id,
        name: b.name,
        station: STATION_FIRST.into(),
        budget_milli: None,
        ruleset: RULESET_BUILTIN.into(),
        created_at: now.clone(),
    };
    let first = json!({ "project": project_json(&row_of(&p)) });
    let req = Request {
        who: who.to_owned(),
        req_key: b.idem_key,
        body_sha: body_sha(body),
        answer: first.to_string(),
        at: now,
    };
    match db.create_project(p, req).map_err(read_failed)? {
        Created::New(row) => {
            let un = Unjournaled {
                table: FlowTable::Projects,
                id: row.id.clone(),
            };
            if let Err(e) = journal_row(&db, store, &un) {
                // the row stays unmarked; the next start writes its event
                tracing::warn!(id = %row.id, error = %e, "dev-flow project's event not written");
            }
            Ok(json!({ "project": project_json(&row) }))
        }
        Created::Replayed(kept) => serde_json::from_str(&kept).map_err(|_| not_finished()),
        Created::Conflict => Err(Refused::new(
            StatusCode::CONFLICT,
            "idem_conflict",
            "this idem_key was sent before with another body",
        )),
    }
}

/// act `dev_flow_project_create` from the built-in page in this pairing (seat_input checks
/// which page it is before it calls this).
pub async fn create_act(st: AppState, c: Caller, body: Value) -> Response {
    let Some(who) = crate::contacts_api::page_key(&c) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Ok(id) = crate::sessions::new_id(PROJECT_ID_PREFIX) else {
        return not_finished().into_response();
    };
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let now = crate::sessions::now_rfc3339();
        create_answer(plugin_on(), opened(), &store, &who, &body, id, now)
    })
    .await;
    answer(got.unwrap_or_else(|_| Err(not_finished())))
}

/// Whether the project create takes every key of `body` (the contract test of
/// `crates/aibd/docs/dev-flow-api.md`).
#[cfg(test)]
pub(crate) fn create_takes(body: &Value) -> bool {
    !matches!(parse_create(body), Err(r) if r.code == "unknown_field")
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "2026-12-11T09:00:00.000Z";
    const WHO: &str = "human:0011223344556677";

    struct Here {
        db: Arc<FlowDb>,
        store: Store,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = open_at(&dir.path().join(aib_store::flow::FLOW_FILE)).expect("flow open");
        let store = Store::open(&dir.path().join("aibd.sqlite")).expect("store open");
        Here {
            db,
            store,
            _dir: dir,
        }
    }

    fn body(name: &str, key: &str) -> Value {
        json!({ "type": CREATE, "name": name, "idem_key": key })
    }

    fn create(h: &Here, b: &Value, id: &str) -> Answer {
        create_answer(
            true,
            Ok(h.db.clone()),
            &h.store,
            WHO,
            b,
            id.to_owned(),
            AT.to_owned(),
        )
    }

    fn refused(a: Answer) -> Refused {
        match a {
            Ok(v) => panic!("answered {v}"),
            Err(r) => r,
        }
    }

    fn created_events(h: &Here, id: &str) -> usize {
        h.store
            .events_of(&aggregate_of(id), 0, 10)
            .expect("events")
            .iter()
            .filter(|e| e.event_type == PROJECT_CREATED)
            .count()
    }

    #[test]
    fn the_plugin_switched_off_answers_409_plugin_off() {
        let h = here();
        for a in [
            list_answer(false, Ok(h.db.clone())),
            project_answer(false, Ok(h.db.clone()), "dfp_1"),
            create_answer(
                false,
                Ok(h.db.clone()),
                &h.store,
                WHO,
                &body("one", "k1"),
                "dfp_1".into(),
                AT.into(),
            ),
            // off comes first, before the file is asked for
            list_answer(false, Err("not open".into())),
        ] {
            let r = refused(a);
            assert_eq!((r.status, r.code), (StatusCode::CONFLICT, "plugin_off"));
        }
        assert!(
            h.db.projects().expect("list").is_empty(),
            "reason: written_while_off"
        );
    }

    #[test]
    fn a_file_that_did_not_open_answers_503_with_its_reason() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path().join(aib_store::flow::FLOW_FILE);
        std::fs::write(&p, b"").expect("empty file");
        let why = match open_at(&p) {
            Ok(_) => panic!("an empty file opened"),
            Err(why) => why,
        };
        assert!(why.contains("empty"), "reason: reason_not_kept {why}");
        for a in [
            list_answer(true, Err(why.clone())),
            project_answer(true, Err(why.clone()), "dfp_1"),
        ] {
            let r = refused(a);
            assert_eq!(
                (r.status, r.code, r.message.as_str()),
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "dev_flow_unavailable",
                    why.as_str()
                )
            );
        }
        // the file is left as it was
        assert_eq!(std::fs::metadata(&p).expect("meta").len(), 0);
    }

    #[test]
    fn a_created_project_is_listed_and_read_with_its_event() {
        let h = here();
        let v = create(&h, &body("first", "k1"), "dfp_1").expect("create");
        assert_eq!(v["project"]["id"], "dfp_1");
        assert_eq!(v["project"]["name"], "first");
        assert_eq!(v["project"]["station"], STATION_FIRST);
        assert_eq!(v["project"]["rev"], 1);
        assert_eq!(v["project"]["budget_milli"], Value::Null);
        let all = list_answer(true, Ok(h.db.clone())).expect("list");
        assert_eq!(all["projects"].as_array().map(Vec::len), Some(1));
        assert_eq!(all["projects"][0], v["project"]);
        let one = project_answer(true, Ok(h.db.clone()), "dfp_1").expect("one");
        assert_eq!(one, v["project"]);
        let r = refused(project_answer(true, Ok(h.db.clone()), "dfp_none"));
        assert_eq!((r.status, r.code), (StatusCode::NOT_FOUND, "not_found"));
        // its event, ids only, and the row marked
        assert_eq!(created_events(&h, "dfp_1"), 1);
        let ev = h
            .store
            .events_of("dev-flow:project:dfp_1", 0, 10)
            .expect("events");
        assert_eq!(ev[0].event_id, "dev-flow:projects:dfp_1");
        assert_eq!(ev[0].sequence, 1);
        assert_eq!(ev[0].payload, json!({ "project_id": "dfp_1" }));
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
    }

    #[test]
    fn the_same_key_and_body_make_one_project() {
        let h = here();
        let first = create(&h, &body("first", "k1"), "dfp_1").expect("create");
        let again = create(&h, &body("first", "k1"), "dfp_2").expect("again");
        assert_eq!(again, first, "reason: not_the_first_answer");
        assert_eq!(h.db.projects().expect("list").len(), 1);
        assert_eq!(created_events(&h, "dfp_1"), 1);
        assert_eq!(created_events(&h, "dfp_2"), 0);
    }

    #[test]
    fn the_same_key_with_another_body_is_idem_conflict() {
        let h = here();
        create(&h, &body("first", "k1"), "dfp_1").expect("create");
        let r = refused(create(&h, &body("second", "k1"), "dfp_2"));
        assert_eq!((r.status, r.code), (StatusCode::CONFLICT, "idem_conflict"));
        assert_eq!(h.db.projects().expect("list").len(), 1);
        // another caller's same key is its own
        let other = create_answer(
            true,
            Ok(h.db.clone()),
            &h.store,
            "human:other",
            &body("second", "k1"),
            "dfp_3".into(),
            AT.into(),
        )
        .expect("another caller");
        assert_eq!(other["project"]["id"], "dfp_3");
    }

    #[test]
    fn an_unknown_field_is_refused_400() {
        let h = here();
        let mut b = body("first", "k1");
        b["owner"] = json!("me");
        let r = refused(create(&h, &b, "dfp_1"));
        assert_eq!(
            (r.status, r.code),
            (StatusCode::BAD_REQUEST, "unknown_field")
        );
        let r = refused(create(&h, &json!({ "type": CREATE, "name": "x" }), "dfp_1"));
        assert_eq!(
            (r.status, r.code),
            (StatusCode::BAD_REQUEST, "invalid_request")
        );
        let r = refused(create(&h, &body(" padded", "k1"), "dfp_1"));
        assert_eq!(r.code, "name");
        let r = refused(create(&h, &body("first", "has space"), "dfp_1"));
        assert_eq!(r.code, "idem_key");
        assert!(h.db.projects().expect("list").is_empty());
    }

    fn unmarked(h: &Here, id: &str, key: &str) {
        let p = NewProject {
            id: id.into(),
            name: "stopped".into(),
            station: STATION_FIRST.into(),
            budget_milli: None,
            ruleset: RULESET_BUILTIN.into(),
            created_at: AT.into(),
        };
        let req = Request {
            who: WHO.into(),
            req_key: key.into(),
            body_sha: "h".into(),
            answer: "{}".into(),
            at: AT.into(),
        };
        assert!(matches!(
            h.db.create_project(p, req).expect("row"),
            Created::New(_)
        ));
    }

    /// 做法 r2 M5: the event written, the row still 0 (a stop between the two): only marked,
    /// no second event.
    #[test]
    fn a_row_whose_event_is_there_is_only_marked() {
        let h = here();
        unmarked(&h, "dfp_1", "k1");
        h.store
            .append(vec![project_event("dfp_1", AT)])
            .expect("event before the stop");
        let r = reconcile(&h.db, &h.store).expect("reconcile");
        assert_eq!(
            r,
            Reconciled {
                marked: 1,
                ..Reconciled::default()
            }
        );
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
        assert_eq!(created_events(&h, "dfp_1"), 1);
    }

    /// 18992 1.1 完成 L1: not found, then found on write (the event came in between): the
    /// UNIQUE on its id is read as "there", the row is marked and the event is still one.
    #[test]
    fn an_event_found_only_on_write_is_taken_as_there() {
        let h = here();
        unmarked(&h, "dfp_1", "k1");
        h.store
            .append(vec![project_event("dfp_1", AT)])
            .expect("event in between");
        let row = h.db.unjournaled().expect("unjournaled").remove(0);
        let got = journal_row_seen(&h.db, &h.store, &row, false).expect("taken read as there");
        assert_eq!(got, Journaled::Written, "reason: taken_not_read_as_there");
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
        assert_eq!(created_events(&h, "dfp_1"), 1);
    }

    /// The row written, the event not (a stop before it): written once, then marked; a second
    /// start does nothing.
    #[test]
    fn a_row_without_its_event_gets_it_once() {
        let h = here();
        unmarked(&h, "dfp_1", "k1");
        let r = reconcile(&h.db, &h.store).expect("reconcile");
        assert_eq!(
            r,
            Reconciled {
                written: 1,
                ..Reconciled::default()
            }
        );
        assert_eq!(created_events(&h, "dfp_1"), 1);
        assert!(h.store.has_event("dev-flow:projects:dfp_1").expect("has"));
        assert!(h.db.unjournaled().expect("unjournaled").is_empty());
        let again = reconcile(&h.db, &h.store).expect("again");
        assert_eq!(again, Reconciled::default());
        assert_eq!(created_events(&h, "dfp_1"), 1);
    }

    #[test]
    fn the_capability_is_there_only_while_the_plugin_is_on() {
        let base = json!({ "capabilities": { "routes": [] } });
        let mut off = base.clone();
        add_capability(&mut off, false);
        assert_eq!(off, base, "reason: capability_while_off");
        assert!(off["capabilities"].get(CAPABILITY).is_none());
        let mut on = base.clone();
        add_capability(&mut on, true);
        let cap = &on["capabilities"][CAPABILITY];
        assert_eq!(cap["api"], 1);
        assert_eq!(cap["reads"], json!(crate::dev_flow_api::READS.as_slice()));
        assert_eq!(cap["acts"], json!(crate::dev_flow_api::ACTS.as_slice()));
    }

    /// 做法 r2 L1: the act is the built-in page's in this pairing; a user folder page and a
    /// seat's token are refused before anything is created.
    #[test]
    fn a_user_folder_page_and_a_seat_create_no_project() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find("        Some(crate::dev_flow::CREATE) => {")
            .expect("reason: arm_moved");
        let end = src[at..].find("\n        }\n").expect("reason: arm_end");
        let arm = &src[at..at + end];
        let gate = arm
            .find("held_as_user_page(&page).await || page.carried;")
            .expect("reason: a_user_page_creates");
        let call = arm
            .find("crate::dev_flow::create_act(")
            .expect("reason: arm_does_not_create");
        assert!(gate < call, "reason: created_before_the_gate");
        assert!(arm.contains("StatusCode::FORBIDDEN"));
        let seat = src
            .find("== Some(crate::dev_flow::CREATE) {")
            .expect("reason: a_seat_creates");
        let send = src
            .find("return crate::seat_send::act(st, key, body).await;")
            .expect("reason: seat_send_moved");
        assert!(seat < send, "reason: seat_refused_too_late");
    }

    /// crates/aibd/docs/dev-flow-api.md is the contract: each route and act it lists is one aibd has (only
    /// add: a name taken away fails here).
    #[test]
    fn every_route_and_act_in_the_doc_exists() {
        let doc = include_str!("../docs/dev-flow-api.md");
        let (mut routes, mut acts) = (0, 0);
        for span in doc.split('`').skip(1).step_by(2) {
            if let Some(r) = span.strip_prefix("GET ") {
                assert!(
                    crate::guard::ROUTES.contains(&r),
                    "reason: doc_route_missing {r}"
                );
                routes += 1;
            } else if let Some(a) = span.strip_prefix("act ") {
                assert!(
                    crate::seat_input::PAGE_ACTS.contains(&a),
                    "reason: doc_act_missing {a}"
                );
                acts += 1;
            }
        }
        assert!(routes >= 2 && acts >= 1, "reason: doc_not_read");
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECTS));
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECT));
        assert!(crate::seat_input::PAGE_ACTS.contains(&CREATE));
    }
}
