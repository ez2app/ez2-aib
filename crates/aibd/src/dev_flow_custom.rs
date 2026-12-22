//! AI Dev Flow's 自己創造格子 (FLOW 2.4 做法 r4; afb95 r1/r3/r4, aeb5c r1/r3, 18992 r1): the
//! person's own cells, the 問你 that comes before one that declares a class, and the gate on a
//! seat's tools. The rows are `aib_store::flow::custom`'s (version 19, `V_CUSTOM`).
//!
//! - **A cell** ([`check_body`]): `{name, todo, done_when, deliver, ai: {brand, model}, review,
//!   actions}`, a key it does not take 400 `unknown_field` (R29), `actions` from
//!   [`ActionClass`] only. Its name is compared as the rulebooks' names are (one function, 2.2 N2)
//!   against the other cells and the built-in cells' four names: 400 `name_taken`. Made and
//!   changed by the person's page only ([`CREATE`], [`EDIT`]; a seat is 403, R24); an AI seat
//!   proposes ([`PROPOSE`], the second dev_flow act a seat sends): at most [`PROPOSAL_BYTES`],
//!   five not handled, one a minute; the person takes it as shown (its SHA-256) or turns it down.
//! - **The 問你 before it** ([`guard_cells`]): every edit of a rulebook's cells passes here before
//!   it is checked and kept (2.2's edit calls it): a guard that fits nothing any more is taken out
//!   first, then a cell that declares a class gets one right before it (aeb5c r1 L1). Never
//!   taken away by the page: sent without, kept with.
//! - **A change** ([`EDIT`]): its `dry_run` lists the rulebooks (their latest version) and the
//!   tasks standing in the cell or its 問你 (aeb5c r1 M2); kept, a new version and
//!   `dev_flow.custom_cell.changed` with the graphs only (AI Schedule voids what was signed).
//! - **The gate** ([`flow_tool_gate`], [`judge`]): in `seat_input`'s seat arm, before the host and
//!   site gates (afb95 r3 L1), keyed by the act's `type` ([`tool_class`]); an act with no class
//!   goes on without the file being opened (18992 r1 L1). A seat named on an open task: its tool
//!   is let through only when the task stands in a custom cell, the seat is the task's writer,
//!   the cell's version this step entered at declares every class, the step before was the 問你
//!   right before it that the person said yes to, on that very version (aeb5c r1 M1 M2, r3 N1),
//!   and the class is in [`ALLOW`], which is empty in this build: `host` can never be in it (R33),
//!   push and the rest wait for Andy (做法 r4 §6). A seat on two open tasks is refused (aeb5c r3
//!   L4). The gate only refuses or lets the act on: the site's window and the host's own approval
//!   are asked as before (afb95 r3 L2). A refusal is a row a seat, tool, reason and minute that
//!   counts (afb95 r4 N1) and its event once.
//! - **The yes** ([`GUARD_OK`]): the page's only; the seat that would work the cell is checked
//!   for powers its cell is not let through (`host`, `site`: 409 `seat_has_undeclared_powers`,
//!   R33), then the answer and the step into the cell are one write.
//!
//! - **In a rulebook** (2.4.4 做法 r4): the step machine stops at the cell and its 問你
//!   (`dev_flow_steps`); the task's writer reads what to do there ([`CELL_READ`]) and reports it
//!   done or not ([`CELL_REPORT`]), the two last acts a seat sends here. A report's words are the
//!   seat's: kept, given to the page only, in no event, note or other seat's words (R32). A cell
//!   that asks to be reviewed or names an AI is not joined yet ([`not_joined`]): refused when the
//!   rulebook is edited, and again where the task stands in one changed since.
//!
//! Not here (gaps said in the hand-in): an 問你 that guards nothing; a cell after the small item's
//! first review; a cell reviewed on its own or given to a named AI; trying a cell again by itself.
//! Before any field of [`ALLOW`] is opened, a yes must be kept with the head it was given on and
//! the gate must hold the writer's head now to it (afb95 2.4.4 r4 L2): a yes says the cell's
//! version and the task's latest done only, and work not committed is seen by no check here.

use crate::api::AppState;
use crate::dev_flow::{body_sha, gate, journal_new, not_finished, opened, plugin_on, read_failed};
use crate::dev_flow::{Opened, Refused};
use crate::dev_flow_api::{bad, check_idem, kept, kept_text, key_of, parse, said, wrote, Said};
use crate::dev_flow_not_run::NOT_RUN;
use crate::dev_flow_receipt::{self as receipt, Proof};
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_run_aside::PUT_ASIDE;
use crate::dev_flow_steps::{Reporting, Steps, Stop, CODE};
use aib_core::flowrec::event::{
    CALL_CHANGED, CELL_NOT_RUN, CELL_REPORTED, CUSTOM_CELL_CHANGED, CUSTOM_PROPOSAL, FILE_STATE,
    RECEIPT_CHANGED, RUN_ASIDE, TOOL_REFUSED,
};
use aib_core::graph::{ActionClass, Exits, Fail, Setting, CATALOG, CUSTOM_CELL, GUARD_FOR};
use aib_store::flow::custom::{
    custom_id_of, guarded_at, heard_of, refusal_id, text_setting, CellReportRow, CustomEdit,
    CustomVersionRow, FromProposal, GuardPass, GuardPassed, NewCustom, ProposalLimits,
    ProposalMarkRow, ProposalRow, RefusalRow, Reported, KIND_ASK, KIND_CUSTOM, MINUTE_MS,
    REPORT_NOT_OK, REPORT_OK,
};
use aib_store::flow::dry::{flow_run, DryRecordRow, RunMode, DRY_ID_PREFIX};
use aib_store::flow::receipts::{ReceiptRow, AGAIN};
use aib_store::flow::testers::{works_of, Moment, Standing, Works, TESTER};
use aib_store::flow::{
    cells_of_json, rulebook_graph_ref, sha256_hex, Cell, FlowDb, FlowRefused, FlowTable,
};
use aib_store::{NewEvent, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The page makes a cell.
pub const CREATE: &str = "dev_flow_custom_cell_create";
/// The page changes a cell (a new version; `dry_run` first lists what uses it).
pub const EDIT: &str = "dev_flow_custom_cell_edit";
/// An AI seat proposes a cell (the second dev_flow act a seat's token sends).
pub const PROPOSE: &str = "dev_flow_custom_cell_propose";
/// The page turns a proposal down.
pub const DECLINE: &str = "dev_flow_custom_proposal_decline";
/// The page says yes on the 問你 before a custom cell.
pub const GUARD_OK: &str = "dev_flow_custom_guard_ok";
/// The page has the writer ask for a cell's receipt once more (2.4.6 §3).
pub const RECEIPT_AGAIN: &str = "dev_flow_receipt_again";
/// The task's writer reads what to do in the person's own cell it stands in (2.4.4 §2A).
pub const CELL_READ: &str = "dev_flow_cell_read";
/// The task's writer reports that cell done, or not (2.4.4 §3).
pub const CELL_REPORT: &str = "dev_flow_cell_report";

/// The longest name, in characters (the rulebooks' too).
pub const NAME_MAX: usize = 40;
/// The longest to-do, in characters.
pub const TODO_MAX: usize = 2000;
/// The longest 「做完怎麼算」 and 「交出什麼」, in characters.
pub const NOTE_MAX: usize = 500;
/// The longest brand or model named, in characters.
pub const AI_MAX: usize = 60;
/// The longest words of a report, in characters.
pub const SAID_MAX: usize = 2000;
/// A report's id is this and 16 hex digits; its event's aggregate id [`REPORT_AGG_PREFIX`] and
/// the item.
pub const REPORT_PREFIX: &str = "cr_";
pub const REPORT_AGG_PREFIX: &str = "dev-flow:cell:";
/// The most bytes of a proposal's body as sent (aeb5c r1 L3).
pub const PROPOSAL_BYTES: usize = 8 * 1024;
/// A seat's proposals the person has not handled, at most; and one a minute (aeb5c r1 L3).
pub const PROPOSALS: ProposalLimits = ProposalLimits {
    open_max: 5,
    gap_ms: MINUTE_MS,
};
/// A new cell's id is this and 16 hex digits; a proposal's [`PROPOSAL_PREFIX`].
pub const CELL_PREFIX: &str = "cc_";
pub const PROPOSAL_PREFIX: &str = "cp_";
/// The aggregate of this part's events.
pub const AGGREGATE: &str = "dev_flow_custom";
/// A custom cell's aggregate id is this and its id.
pub const CELL_AGG_PREFIX: &str = "dev-flow:custom:";
/// A seat's refusals' aggregate id is this and the seat.
pub const TOOL_AGG_PREFIX: &str = "dev-flow:tool:";
/// The flow's file's own aggregate id (its [`FILE_STATE`] events).
pub const FILE_AGG: &str = "dev-flow:file";

// ---- 2.4.1: a cell's body (做法 r4 §1, R29) ----

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiIn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyIn {
    name: String,
    todo: String,
    #[serde(default)]
    done_when: String,
    #[serde(default)]
    deliver: String,
    #[serde(default)]
    ai: AiIn,
    #[serde(default)]
    review: bool,
    #[serde(default)]
    actions: Vec<String>,
    #[serde(default)]
    worker: Option<String>,
    #[serde(default)]
    proof: Option<String>,
}

/// A cell's body as checked and kept: its classes in [`ActionClass::ALL`]'s order, once each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body {
    pub name: String,
    pub todo: String,
    pub done_when: String,
    pub deliver: String,
    pub ai: AiIn,
    pub review: bool,
    pub actions: Vec<ActionClass>,
    /// Who works it (2.4.6 §1): [`TESTER`], or nobody said: the task's writer. Not written when
    /// none, so an older body is the same bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    /// The receipt it asks for (§2; [`Proof`]'s word); none: what the AI says is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

impl Body {
    /// The bytes kept (their SHA-256 is the version's).
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// A line of the person's (or an AI's): `1..=max` characters (`0..` when `may_be_empty`), no
/// control or direction character but a new line.
pub(crate) fn words_ok(s: &str, max: usize, may_be_empty: bool) -> bool {
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    let n = s.chars().count();
    let empty_ok = may_be_empty && n == 0;
    empty_ok || ((1..=max).contains(&n) && !s.trim().is_empty() && !s.chars().any(odd))
}

/// A body as sent: its keys, lengths and classes (R29), else 400 with the field's code.
pub(crate) fn check_body(v: &Value) -> Result<Body, Refused> {
    let b: BodyIn = serde_json::from_value(v.clone()).map_err(|e| {
        if e.to_string().starts_with("unknown field") {
            bad(
                "unknown_field",
                "a cell takes name, todo, done_when, deliver, ai, review, actions, worker, proof",
            )
        } else {
            bad("invalid_request", "the cell is {name, todo, ...}")
        }
    })?;
    if !words_ok(&b.name, NAME_MAX, false) || b.name.contains('\n') {
        return Err(bad("name", "a name is 1-40 characters on one line"));
    }
    if !words_ok(&b.todo, TODO_MAX, false) {
        return Err(bad("todo", "what to do is 1-2000 characters"));
    }
    if !words_ok(&b.done_when, NOTE_MAX, true) || !words_ok(&b.deliver, NOTE_MAX, true) {
        return Err(bad(
            "note_too_long",
            "done_when and deliver are at most 500 characters",
        ));
    }
    for w in [&b.ai.brand, &b.ai.model].into_iter().flatten() {
        if !words_ok(w, AI_MAX, false) || w.contains('\n') {
            return Err(bad("ai", "a brand or model is 1-60 characters"));
        }
    }
    let mut actions = Vec::new();
    for w in &b.actions {
        let Some(c) = ActionClass::parse(w) else {
            return Err(bad(
                "action_unknown",
                "an action is push, spend, outbound or host",
            ));
        };
        if actions.contains(&c) {
            return Err(bad("action_twice", "each action is named once"));
        }
        actions.push(c);
    }
    actions.sort();
    let worker = match b.worker.as_deref() {
        None | Some("writer") => None,
        Some(TESTER) => b.worker,
        Some(_) => return Err(bad("worker", "worker is writer or tester")),
    };
    let proof = match b.proof.as_deref() {
        None | Some("none") => None,
        Some(w) if Proof::parse(w).is_some() || heard_of(w).is_some() => b.proof,
        Some(_) => {
            return Err(bad(
                "proof",
                "proof is none, heard, heard_knives, suite or knives",
            ));
        }
    };
    if proof.is_some() && worker.is_none() {
        return Err(bad(
            "proof_needs_tester",
            "proof is of a cell the tester works: give the cell to the tester",
        ));
    }
    if let Some(w) = receipt_not_had(proof.as_deref()) {
        return Err(bad(w.code, w.message));
    }
    Ok(Body {
        name: b.name,
        todo: b.todo,
        done_when: b.done_when,
        deliver: b.deliver,
        ai: b.ai,
        review: b.review,
        actions,
        worker,
        proof,
    })
}

/// A kept body's classes (none when it does not read: the gate then refuses, R25).
pub fn actions_of(body_json: &str) -> Option<Vec<ActionClass>> {
    serde_json::from_str::<Body>(body_json)
        .ok()
        .map(|b| b.actions)
}

/// A kept body that does not read, or is not there (R25).
pub const UNREAD: rb::Wrong = rb::Wrong {
    code: "cannot_check",
    message: "your own cell's words could not be read",
};

/// What a cell asks that the flow does not do yet (2.4.4 §1): to be reviewed on its own, or to
/// be worked by a named AI. Taken and not done would be walking past it (R25).
pub fn not_joined(body_json: &str) -> Option<rb::Wrong> {
    let Ok(b) = serde_json::from_str::<Body>(body_json) else {
        return Some(UNREAD);
    };
    if b.review {
        return Some(rb::Wrong {
            code: "custom_review_not_joined",
            message: "a cell reviewed on its own is not followed yet: put a review cell after it",
        });
    }
    if b.ai.brand.is_some() || b.ai.model.is_some() {
        return Some(rb::Wrong {
            code: "custom_ai_not_joined",
            message: "a cell given to a named AI is not followed yet: the task's writer works it",
        });
    }
    None
}

/// A cell asks for a receipt that aibd's runner cannot give now (18992, afb95, aeb5c on f50593369
/// M1): one that went in all the same would wait for the person for good
/// ([`receipt::stand_of`]).
fn receipt_not_had(proof: Option<&str>) -> Option<rb::Wrong> {
    let proof = Proof::parse(proof?)?;
    (!receipt::can_be_had(proof)).then_some(rb::Wrong {
        code: "custom_receipt_not_joined",
        message: "a receipt runs in a sandbox that skips some tests, and sends no knives: none \
                  would be enough yet, so a cell cannot ask for one",
    })
}

/// [`not_joined`] on every custom cell of an edit's cells, each one's latest version.
pub(crate) fn bodies_joined(db: &FlowDb, cells: &[Cell]) -> Result<(), Refused> {
    let latest = db.custom_latest().map_err(read_failed)?;
    for c in cells.iter().filter(|c| c.kind == KIND_CUSTOM) {
        let id = text_setting(c, CUSTOM_CELL);
        let v = latest.iter().find(|v| Some(v.cell.as_str()) == id);
        if let Some(w) = v.map_or(Some(UNREAD), |v| not_joined(&v.body_json)) {
            return Err(bad(w.code, w.message));
        }
        let body = v.and_then(|v| serde_json::from_str::<Body>(&v.body_json).ok());
        if let Some(w) = body.and_then(|b| receipt_not_had(b.proof.as_deref())) {
            return Err(bad(w.code, w.message));
        }
        let tested = v.is_some_and(|v| works_of(&v.body_json) == Some(Works::Tester));
        if tested && id.is_some_and(|id| before_done(cells, id)) {
            return Err(tester_before_done());
        }
    }
    Ok(())
}

/// Whether `cells` run the custom cell `id` before 交完成單: there is no done there to test.
fn before_done(cells: &[Cell], id: &str) -> bool {
    let code = cells.iter().position(|c| c.kind == CODE);
    let mut early = cells[..code.unwrap_or(cells.len())].iter();
    early.any(|c| c.kind == KIND_CUSTOM && text_setting(c, CUSTOM_CELL) == Some(id))
}

fn tester_before_done() -> Refused {
    bad(
        "tester_before_done",
        "a tester works a cell after the done is handed in only: put the cell after 寫程式",
    )
}

/// The names a built-in cell answers to, as compared: each kind's and each tile's four words.
fn builtin_names() -> Vec<String> {
    let tiles = aib_core::graph::PALETTE
        .iter()
        .map(|t| format!("{}{t}", aib_core::graph::PALETTE_NAME_PREFIX));
    let keys: Vec<String> = CATALOG
        .iter()
        .map(|k| k.name_key.to_owned())
        .chain(tiles)
        .collect();
    keys.iter()
        .filter_map(|k| rb::words(k))
        .flat_map(|w| w.iter().map(|x| rb::name_key(x)))
        .collect()
}

/// A name a built-in cell has (2.2 N2's comparing): 400 `name_taken`.
fn builtin_taken(name: &str) -> Result<(), Refused> {
    let key = rb::name_key(name);
    if builtin_names().contains(&key) {
        return Err(bad("name_taken", "a built-in cell has this name"));
    }
    Ok(())
}

// ---- 2.4.1: the 問你 before a cell that declares (做法 r4 §1; aeb5c r1 L1) ----

/// What [`guard_cells`] refuses: a custom cell naming no cell there is.
pub const CUSTOM_UNKNOWN: &str = "custom_cell_unknown";

/// Whether a custom cell needs an 問你 before it: its cell's latest version declares a class.
/// `classes` says a cell's classes, none for a cell there is not.
fn needs_guard(
    c: &Cell,
    classes: &dyn Fn(&str) -> Option<Vec<ActionClass>>,
) -> Result<bool, &'static str> {
    let id = text_setting(c, CUSTOM_CELL).ok_or(CUSTOM_UNKNOWN)?;
    let got = classes(id).ok_or(CUSTOM_UNKNOWN)?;
    Ok(!got.is_empty())
}

/// A key for a new 問你 before `key`: `ask_<key>`, cut to 36 characters, with `_2`, `_3` … when
/// one of `keys` (the cells kept and the 問你s put) has it.
fn guard_key(keys: &[String], key: &str) -> String {
    let base: String = format!("ask_{key}").chars().take(36).collect();
    let taken = |k: &str| keys.iter().any(|c| c == k);
    if !taken(&base) {
        return base;
    }
    let mut n = 2;
    loop {
        let k = format!("{base}_{n}");
        if !taken(&k) {
            return k;
        }
        n += 1;
    }
}

/// An exit's target moved: `to` replaced by what `map` says.
fn moved(to: &str, map: &[(String, String)]) -> Option<String> {
    map.iter()
        .find(|(from, _)| from == to)
        .map(|(_, t)| t.clone())
}

fn redirect(e: &mut Exits, map: &[(String, String)]) {
    if let Some(t) = e.ok.as_ref().and_then(|t| moved(t, map)) {
        e.ok = Some(t);
    }
    for b in &mut e.results {
        if let Some(t) = moved(&b.to, map) {
            b.to = t;
        }
    }
    if let Some(Fail::Goto(to)) = &mut e.fail {
        if let Some(t) = moved(to, map) {
            *to = t;
        }
    }
}

/// The cells with the 問你s they must have (做法 r4 §1, aeb5c r1 L1): first every 問你 that
/// guards nothing any more is taken out (what it guards is not right after it, is not there, or
/// declares nothing now), then every custom cell that declares a class and has none right before
/// it gets one, `{kind: ask, settings: {guard_for: <its key>}}`. An exit that went to a guard
/// taken out goes to the cell after it; one that went to a guarded cell goes to its 問你, so no
/// line jumps the question. A custom cell naming no cell there is: `custom_cell_unknown`.
pub fn guard_cells(
    cells: Vec<Cell>,
    classes: &dyn Fn(&str) -> Option<Vec<ActionClass>>,
) -> Result<Vec<Cell>, &'static str> {
    let mut map: Vec<(String, String)> = Vec::new();
    let mut kept: Vec<Cell> = Vec::with_capacity(cells.len());
    for (i, c) in cells.iter().enumerate() {
        let is_guard = c.kind == KIND_ASK && text_setting(c, GUARD_FOR).is_some();
        if !is_guard {
            kept.push(c.clone());
            continue;
        }
        let fits = match guarded_at(&cells, i) {
            Some(_) => needs_guard(&cells[i + 1], classes)?,
            None => false,
        };
        if fits {
            kept.push(c.clone());
        } else if let Some(next) = cells.get(i + 1) {
            map.push((c.key.clone(), next.key.clone()));
        }
    }
    let mut keys: Vec<String> = kept.iter().map(|c| c.key.clone()).collect();
    let mut out: Vec<Cell> = Vec::with_capacity(kept.len() + 2);
    for c in kept {
        let guarded = out.last().is_some_and(|p: &Cell| {
            p.kind == KIND_ASK && text_setting(p, GUARD_FOR) == Some(c.key.as_str())
        });
        if c.kind == KIND_CUSTOM && !guarded && needs_guard(&c, classes)? {
            let key = guard_key(&keys, &c.key);
            keys.push(key.clone());
            map.push((c.key.clone(), key.clone()));
            out.push(Cell {
                key,
                kind: KIND_ASK.to_owned(),
                todo: Vec::new(),
                rules: Vec::new(),
                settings: vec![(GUARD_FOR.to_owned(), Setting::Text(c.key.clone()))],
                exits: Exits::default(),
            });
        } else if c.kind == KIND_CUSTOM && guarded && needs_guard(&c, classes)? {
            let g = out.last().map(|p| p.key.clone()).unwrap_or_default();
            map.push((c.key.clone(), g));
        }
        out.push(c);
    }
    // a guard's own exit is never sent back to itself
    for c in &mut out {
        let own: Vec<(String, String)> = map.iter().filter(|(_, t)| *t != c.key).cloned().collect();
        redirect(&mut c.exits, &own);
    }
    Ok(out)
}

/// [`guard_cells`] on a rulebook edit's cells, each custom cell's latest version read from the
/// file (2.2's `rulebook_edit_answer` calls this before its checks).
pub(crate) fn guarded(db: &FlowDb, cells: Vec<Cell>) -> Result<Vec<Cell>, Refused> {
    let latest = db.custom_latest().map_err(read_failed)?;
    let classes = |id: &str| -> Option<Vec<ActionClass>> {
        let v = latest.iter().find(|v| v.cell == id)?;
        actions_of(&v.body_json)
    };
    guard_cells(cells, &classes)
        .map_err(|code| bad(code, "a custom cell names a cell that is not there"))
}

// ---- 2.4.3: which tool has which class (做法 r4 §3; aeb5c r1 L2, afb95 r3 L1) ----

/// What a tool or act does, for the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// It does one of these to something outside the seat.
    Classed(&'static [ActionClass]),
    /// It does none of them; why.
    Classless(&'static str),
}

const PUSH_OUT: &[ActionClass] = &[ActionClass::Push, ActionClass::Outbound];
const OUT: &[ActionClass] = &[ActionClass::Outbound];
const HOST: &[ActionClass] = &[ActionClass::Host];
const READS: ToolKind = ToolKind::Classless("reads only");
const LOCAL: ToolKind = ToolKind::Classless("between seats and the person on this computer");

/// Every tool of `ctl.rs` (its list and its calls) and every act a host or site seat's token
/// makes, by name, with its class or why it has none. A tool named nowhere here turns the scan
/// test red (a mail or payment tool added later is classed before it ships).
pub const TOOLS: [(&str, ToolKind); 61] = [
    ("seat_list", READS),
    ("seat_send", LOCAL),
    ("seat_inbox", READS),
    ("seat_done", LOCAL),
    // r46 A5: the seat says what an open letter waits for; the letter stays open
    ("seat_wait", LOCAL),
    ("thread_list", READS),
    ("thread_view", READS),
    ("thread_open", LOCAL),
    ("thread_send", LOCAL),
    ("thread_react", LOCAL),
    ("ask_person", LOCAL),
    ("plan_note", LOCAL),
    (
        "seat_receipt",
        ToolKind::Classless("runs this computer's own check of a head"),
    ),
    (
        "seat_verify",
        ToolKind::Classless("runs this computer's own check"),
    ),
    ("seat_tree", READS),
    ("seat_now", LOCAL),
    ("seat_now_all", READS),
    ("pending_list", READS),
    ("pending_read", READS),
    ("pending_write", LOCAL),
    (crate::artifact::POST, LOCAL),
    ("dm_waiting", READS),
    ("dm_show", READS),
    ("dm_done", LOCAL),
    ("seat_handoff", LOCAL),
    (crate::perm_raise_act::ASK, LOCAL),
    (crate::perm_raise_act::LOWER, LOCAL),
    (crate::perm_raise_act::STATUS, READS),
    ("persona_propose", LOCAL),
    ("brain_note", LOCAL),
    ("host_list", READS),
    (crate::host_exec::EXEC, ToolKind::Classed(HOST)),
    (crate::site_seat::LIST, READS),
    (
        crate::site_seat::STATUS,
        ToolKind::Classless("reads a site, changes nothing"),
    ),
    (
        crate::site_seat::LOGS,
        ToolKind::Classless("reads a site's logs, changes nothing"),
    ),
    (
        crate::site_seat::INFO,
        ToolKind::Classless("reads a site, changes nothing"),
    ),
    (crate::site_seat::PUSH, ToolKind::Classed(PUSH_OUT)),
    (crate::site_seat::PUSH_LIST, READS),
    (crate::site_seat::PUSH_UNDO, ToolKind::Classed(PUSH_OUT)),
    (crate::site_seat::CACHE_FLUSH, ToolKind::Classed(OUT)),
    (crate::messages::INBOX, READS),
    (crate::messages::READ, READS),
    (CELL_READ, READS),
    (
        CELL_REPORT,
        ToolKind::Classless("writes what the task's writer says of its cell in the flow's file"),
    ),
    // 2.4.5 A: the flow's one tool and every act it sends; none pushes, spends or goes outside
    (
        crate::dev_flow_tool::TOOL,
        ToolKind::Classless("the flow's own tool: each act it sends has its own row"),
    ),
    (
        crate::dev_flow_api::TICKET_FILE,
        ToolKind::Classless("files a ticket of the seat's own task in the flow's file"),
    ),
    (
        crate::dev_flow_lookback::SUBMIT,
        ToolKind::Classless("files the writer's own 回頭看單 in the flow's file"),
    ),
    (
        crate::dev_flow_api::TASK_ESTIMATE,
        ToolKind::Classless("writes the writer's minutes for a task in the flow's file"),
    ),
    (
        crate::dev_flow_talk::POINT_PUT,
        ToolKind::Classless("writes a point of the talk in the flow's file"),
    ),
    (
        crate::dev_flow_split::BREAKDOWN_SUBMIT,
        ToolKind::Classless("writes the breakdown in the flow's file"),
    ),
    (
        crate::dev_flow_team::TEAM_PROPOSE,
        ToolKind::Classless("writes a team the person still has to take"),
    ),
    (
        crate::dev_flow_council::ANSWER,
        ToolKind::Classless("writes what the seat says in a council"),
    ),
    (
        crate::dev_flow_council::CONCLUDE,
        ToolKind::Classless("writes a council's conclusion in the flow's file"),
    ),
    (
        PROPOSE,
        ToolKind::Classless("writes a cell the person still has to take"),
    ),
    (
        crate::dev_flow_queue::QUEUE_JOIN,
        ToolKind::Classless("takes the seat's place in a queue"),
    ),
    (
        crate::dev_flow_queue::QUEUE_LEAVE,
        ToolKind::Classless("leaves the seat's place in a queue"),
    ),
    (
        crate::seat_fetch::FETCH,
        ToolKind::Classless("brings a commit into the seat's own copy, as FETCH_HEAD only"),
    ),
    (crate::dev_flow_read::TASK_READ, READS),
    (crate::dev_flow_diff::REVIEW_DIFF, READS),
    (crate::dev_flow_talk::TALK_VIEW, READS),
    (crate::dev_flow_split::BREAKDOWN_READ, READS),
];

/// A tool's or act's row of [`TOOLS`].
pub fn tool_row(name: &str) -> Option<ToolKind> {
    TOOLS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// An act's classes by its `type` (afb95 r3 L1): none for a classless one and for one not in
/// [`TOOLS`] (those reach no host and no site: the scan test holds every host and site act here).
pub fn tool_class(act: &str) -> &'static [ActionClass] {
    match tool_row(act) {
        Some(ToolKind::Classed(c)) => c,
        Some(ToolKind::Classless(_)) | None => &[],
    }
}

// ---- 2.4.3: the gate (做法 r4 §3) ----

/// The classes a flow lets a seat's tool do. `host` is no field: never let through, whatever
/// the table (R33, 做法 r4 §3 test 2b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Allow {
    pub push: bool,
    pub outbound: bool,
    pub spend: bool,
}

impl Allow {
    /// Whether `c` is let through.
    pub fn lets(self, c: ActionClass) -> bool {
        match c {
            ActionClass::Push => self.push,
            ActionClass::Outbound => self.outbound,
            ActionClass::Spend => self.spend,
            ActionClass::Host => false,
        }
    }
}

/// This build's table: empty (push waits for Andy's reading of R33 / 17C, 做法 r4 §6).
pub const ALLOW: Allow = Allow {
    push: false,
    outbound: false,
    spend: false,
};

/// Why the gate refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    ActionNotDeclared,
    AskNotAnswered,
    HostNotInFlow,
    PushNotInFlowYet,
    NotTheStepSeat,
    TwoTasksOpen,
    /// 2.4.6: named on tasks to test, and standing in no cell that is its to work (waiting for
    /// their turn, or said not ok).
    NoCellNow,
    /// Every task the seat is named on is put aside (afb95 on 2e77ccee8 L1): still in the flow.
    AllPutAside,
    /// Named on a task whose cell could not be found (R25).
    CellUnknown,
    /// The flow's file could not be read (R25).
    FlowUnread,
    /// FLOW 2.6 (r2 L1): the task's run has no mode this build reads (R25: neither real nor dry).
    ModeUnread,
}

impl Why {
    pub fn code(self) -> &'static str {
        match self {
            Why::ActionNotDeclared => "action_not_declared",
            Why::AskNotAnswered => "ask_not_answered",
            Why::HostNotInFlow => "host_not_in_flow",
            Why::PushNotInFlowYet => "push_not_in_flow_yet",
            Why::NotTheStepSeat => "not_the_step_seat",
            Why::TwoTasksOpen => "two_tasks_open",
            Why::NoCellNow => "no_cell_now",
            Why::AllPutAside => "all_put_aside",
            Why::CellUnknown => "flow_cell_unknown",
            Why::FlowUnread => "flow_unreadable",
            Why::ModeUnread => "run_mode_unreadable",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Why::ActionNotDeclared => "the task's cell does not declare what this tool does",
            Why::AskNotAnswered => "the person has not said yes before this cell, for this version",
            Why::HostNotInFlow => "a flow never changes a host: ask the person for a signed change",
            Why::PushNotInFlowYet => "this is not let through in a flow yet",
            Why::NotTheStepSeat => "only the seat working the task's cell uses its tools",
            Why::TwoTasksOpen => {
                "this seat is named on two open tasks; which cell it acts for is unknown"
            }
            Why::NoCellNow => "this seat stands in no cell that is its to work now",
            Why::AllPutAside => {
                "every task this seat is named on is put aside (`aside`: how many; `item`: the \
                 first). Take the task back, or have the person take this seat off each of them"
            }
            Why::CellUnknown => "the cell of the task this seat is named on cannot be found",
            Why::FlowUnread => {
                "AI Dev Flow's file (dev-flow.sqlite) could not be opened or read, so every host \
                 and site act of a seat is stopped; nothing is wrong with the host itself. See \
                 aibd's log"
            }
            Why::ModeUnread => "whether this task's run is a real or a dry one could not be read",
        }
    }
}

/// What the gate let through: the task, the step and the cell's version it rests on (2.6 reads
/// the run's mode from these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Through {
    pub item: String,
    pub step: String,
    pub cell: String,
    pub version: i64,
    pub classes: Vec<ActionClass>,
}

/// A refusal and where the seat stood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub why: Why,
    pub item: Option<String>,
    pub cell: Option<String>,
    /// How many tasks of the seat's are put aside ([`Why::AllPutAside`] only).
    pub aside: Option<usize>,
}

/// The gate's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// No class, or no open task of the seat's: the existing gates decide (aeb5c r1 M3).
    Free,
    /// Let on to the existing gates, which ask their own window as before (afb95 r3 L2).
    Through(Through),
    /// FLOW 2.6.2 (做法 r2 §2, M1): it would have gone through, but its run is a dry one: kept as
    /// what it would have done and answered so, never handed to the gates after this one.
    Dry(Through),
    Refused(Refusal),
}

fn no(why: Why, item: Option<&str>, cell: Option<&str>) -> Gate {
    Gate::Refused(Refusal {
        why,
        item: item.map(str::to_owned),
        cell: cell.map(str::to_owned),
        aside: None,
    })
}

/// The one task of the seat's open `tasks` its tools are for: the only one open, or, of a seat
/// that only tests (做法 2.4.6 r9 §1, afb95's three conditions), the one that takes its place as a
/// tester. One it writes or reviews besides makes them two.
fn task_of<'a>(now: &Moment<'_>, seat: &str, tasks: &'a [String]) -> Picked<'a> {
    let tested = now.tested_by(seat)?;
    if !tasks.iter().any(|t| tested.contains(t)) {
        return Ok(match tasks {
            [one] => Ok(one),
            _ => Err(Why::TwoTasksOpen),
        });
    }
    if tasks.iter().any(|t| !tested.contains(t)) {
        return Ok(Err(Why::TwoTasksOpen));
    }
    // every one counts, whatever its cell declares
    let busy = now.tester_busy(seat)?;
    Ok(match busy.as_slice() {
        [] => Err(Why::NoCellNow),
        [one] => tasks.iter().find(|t| *t == one).ok_or(Why::CellUnknown),
        [_, _, ..] => Err(Why::TwoTasksOpen),
    })
}

type Picked<'a> = aib_store::Result<Result<&'a String, Why>>;

/// [`judge`] once the act is known to have classes, on the file as it is at one moment
/// ([`FlowDb::at_once`]): every read refused when it fails (R25).
fn judge_classed(
    db: &Moment<'_>,
    seat: &str,
    classes: &[ActionClass],
    allow: Allow,
) -> aib_store::Result<Gate> {
    let tasks = db.seat_tasks_open(seat)?;
    let Some(first) = tasks.first() else {
        // afb95 2.4.6: one put aside is not outside the flow
        let aside = db.seat_tasks_aside(seat)?;
        return Ok(match aside.first() {
            Some(item) => Gate::Refused(Refusal {
                why: Why::AllPutAside,
                item: Some(item.clone()),
                cell: None,
                aside: Some(aside.len()),
            }),
            None => Gate::Free,
        });
    };
    // R33: a seat of the flow never acts on a host, whatever its cell says
    if classes.contains(&ActionClass::Host) {
        return Ok(no(Why::HostNotInFlow, Some(first), None));
    }
    // aeb5c r3 L4: a call names no task; with two open, which cell it is for is unknown
    let item = match task_of(db, seat, &tasks)? {
        Ok(item) => item,
        Err(why) => return Ok(no(why, None, None)),
    };
    let Some(step) = db.last_step(item)? else {
        return Ok(no(Why::CellUnknown, Some(item), None));
    };
    let cells = db
        .rulebook_version(&step.ruleset, Some(step.ruleset_version))?
        .and_then(|v| cells_of_json(&v.cells_json));
    let Some(cells) = cells else {
        return Ok(no(Why::CellUnknown, Some(item), None));
    };
    let Some(i) = cells.iter().position(|c| c.key == step.to_cell) else {
        return Ok(no(Why::CellUnknown, Some(item), None));
    };
    let key = cells[i].key.as_str();
    // afb95 r3: a built-in cell declares none of the four
    if cells[i].kind != KIND_CUSTOM {
        return Ok(no(Why::ActionNotDeclared, Some(item), Some(key)));
    }
    // aeb5c r3 N1: the version this step entered at, never 「the latest now」
    let Some((id, version)) = db.step_custom(&step.id)? else {
        return Ok(no(Why::CellUnknown, Some(item), Some(key)));
    };
    // afb95 r3 L5: the seat that works the cell, its writer or (2.4.6) its tester; no other
    let Some(worker) = db.cell_worker(item, &id, version)? else {
        return Ok(no(Why::CellUnknown, Some(item), Some(key)));
    };
    if worker.seat.as_deref() != Some(seat) {
        return Ok(no(Why::NotTheStepSeat, Some(item), Some(key)));
    }
    let declared = db
        .custom_version(&id, version)?
        .and_then(|v| actions_of(&v.body_json));
    let Some(declared) = declared else {
        return Ok(no(Why::CellUnknown, Some(item), Some(key)));
    };
    if !classes.iter().all(|c| declared.contains(c)) {
        return Ok(no(Why::ActionNotDeclared, Some(item), Some(key)));
    }
    // aeb5c r1 M1: the step right before this one entered the 問你 right before this cell, and
    // the person said yes there on this very version (M2)
    let steps = db.steps_of(item)?;
    let at = steps.iter().position(|s| s.id == step.id);
    let before = at.and_then(|n| n.checked_sub(1)).and_then(|n| steps.get(n));
    let guard = i.checked_sub(1).and_then(|g| {
        let (target, cell) = guarded_at(&cells, g)?;
        (target == key && cell == id).then(|| cells[g].key.as_str())
    });
    let answer = match (before, guard) {
        (Some(b), Some(g)) if b.to_cell == g && step.from_cell == g => db
            .guard_answer(&b.id)?
            .filter(|a| a.cell == id && a.version == version),
        _ => None,
    };
    let answered = answer.is_some();
    if !answered {
        return Ok(no(Why::AskNotAnswered, Some(item), Some(key)));
    }
    // afb95 2.4.6 r3: the yes was for the seat that worked the cell then
    if !db.yes_is_to(item, &step.id, &worker)? {
        return Ok(no(Why::AskNotAnswered, Some(item), Some(key)));
    }
    // afb95 2.4.4 r4 L2: a done filed since is other work than the person said yes to (the step
    // machine asks again; here too, whatever it did)
    if db.latest_done(item)?.map(|d| d.id) != answer.and_then(|a| a.done) {
        return Ok(no(Why::AskNotAnswered, Some(item), Some(key)));
    }
    if let Some(c) = classes.iter().find(|c| !allow.lets(**c)) {
        let why = match c {
            ActionClass::Host => Why::HostNotInFlow,
            ActionClass::Push | ActionClass::Outbound | ActionClass::Spend => Why::PushNotInFlowYet,
        };
        return Ok(no(why, Some(item), Some(key)));
    }
    let t = Through {
        item: item.clone(),
        step: step.id,
        cell: id,
        version,
        classes: classes.to_vec(),
    };
    // FLOW 2.6.2 (r2 M1, L1): the run's mode, set when it started; none is refused (R25)
    match db.run_mode(&flow_run(item))? {
        Some(RunMode::Real) => Ok(Gate::Through(t)),
        Some(RunMode::Dry) => Ok(Gate::Dry(t)),
        None => Ok(no(Why::ModeUnread, Some(item), Some(key))),
    }
}

/// The gate on a seat's act of `act` (做法 r4 §3), on the file: [`Gate::Free`] for an act with no
/// class without reading anything (18992 r1 L1); a read that fails refuses (R25).
pub fn judge(db: &FlowDb, seat: &str, act: &str, allow: Allow) -> Gate {
    let classes = tool_class(act);
    if classes.is_empty() {
        return Gate::Free;
    }
    match db.at_once(|now| judge_classed(now, seat, classes, allow)) {
        Ok(g) => g,
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow gate: the flow's file not read");
            no(Why::FlowUnread, None, None)
        }
    }
}

/// The milliseconds of the wall clock now.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn classes_json(c: &[ActionClass]) -> String {
    serde_json::to_string(c).unwrap_or_else(|_| "[]".to_owned())
}

/// Keep a refusal (afb95 r4 N1): its row of the minute counts up; a new row tells the page once
/// (18992 r1 N1). A failure is logged: the act is refused all the same.
fn keep_refusal(db: &FlowDb, store: &Store, seat: &str, act: &str, r: &Refusal, now_ms: i64) {
    let minute = now_ms / MINUTE_MS;
    let row = RefusalRow {
        id: refusal_id(seat, act, r.why.code(), minute),
        seat: seat.to_owned(),
        item: r.item.clone(),
        cell: r.cell.clone(),
        tool: act.to_owned(),
        classes: classes_json(tool_class(act)),
        reason: r.why.code().to_owned(),
        minute,
        times: 1,
        at: crate::sessions::now_rfc3339(),
    };
    match db.refusal_put(row.clone()) {
        Ok(true) => tell(
            store,
            format!("{TOOL_AGG_PREFIX}refused:{}", row.id),
            format!("{TOOL_AGG_PREFIX}{seat}"),
            TOOL_REFUSED,
            &row.at,
            json!({
                "seat": seat,
                "item": row.item,
                "cell": row.cell,
                "tool": act,
                "reason": row.reason,
            }),
        ),
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %e, "dev-flow gate: a refusal not kept"),
    }
}

/// Whether the gate's last read of the flow's file failed (2.4 「流程檔打不開要讓人看到」 r3 §1).
/// Set by [`gate_with`] alone; the server's is one ([`FILE_UNREAD`]), a test has its own.
#[derive(Debug, Default)]
pub struct FileFlag(AtomicBool);

impl FileFlag {
    pub const fn new() -> Self {
        FileFlag(AtomicBool::new(false))
    }

    pub fn unread(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// The last read's result. Read and set in one swap, so two acts at once tell one change
    /// (afb95 r2): `true` for the one that changed it.
    fn put(&self, unread: bool) -> bool {
        self.0.swap(unread, Ordering::SeqCst) != unread
    }
}

static FILE_UNREAD: FileFlag = FileFlag::new();

/// `dev_flow_file` of `GET /api/v1/version`: `ok` or `unreadable`, always one of the two, so a
/// version that does not know the field is never read as a good one (afb95 r2 M1). Never why,
/// nor where the file is: that is in aibd's log.
fn file_word(open: bool, unread: bool) -> &'static str {
    if open && !unread {
        "ok"
    } else {
        "unreadable"
    }
}

/// [`file_word`] of the server's file now, the plugin on or off: not open since the start, or the
/// gate's last read of it failed.
pub fn file_state() -> &'static str {
    file_word(opened().is_ok(), FILE_UNREAD.unread())
}

/// Keep what a read of the file came to; a change tells the open pages once (they read the
/// version again). The event is in the main database, not in the flow's file, and says only
/// which of the two it is.
fn file_read(flag: &FileFlag, store: &Store, unread: bool) {
    if !flag.put(unread) {
        return;
    }
    tell(
        store,
        new_id("ff_"),
        FILE_AGG.to_owned(),
        FILE_STATE,
        &crate::sessions::now_rfc3339(),
        json!({ "unreadable": unread }),
    );
}

/// The gate with the file as `open` gives it (the server's, or a test's): opened only for an act
/// with classes (18992 r1 L1); not open, refused (R25). A refusal is kept. `flag` keeps whether
/// the file read: an act with no class read nothing and leaves it; a dry record not kept is
/// refused, but the file did read.
pub fn gate_with(
    flag: &FileFlag,
    open: impl FnOnce() -> Opened,
    store: &Store,
    seat: &str,
    act: &str,
    allow: Allow,
    now_ms: i64,
) -> Gate {
    if tool_class(act).is_empty() {
        return Gate::Free;
    }
    let db = match open() {
        Ok(db) => db,
        Err(reason) => {
            tracing::warn!(reason = %reason, "dev-flow gate: the flow's file is not open");
            file_read(flag, store, true);
            return no(Why::FlowUnread, None, None);
        }
    };
    let g = judge(&db, seat, act, allow);
    let unread = matches!(&g, Gate::Refused(r) if r.why == Why::FlowUnread);
    file_read(flag, store, unread);
    match &g {
        Gate::Refused(r) => keep_refusal(&db, store, seat, act, r, now_ms),
        Gate::Dry(t) => {
            // a record not kept is refused: a dry run never answers for what it did not keep
            if !keep_dry(&db, act, t) {
                return no(Why::FlowUnread, Some(&t.item), Some(&t.cell));
            }
        }
        Gate::Free | Gate::Through(_) => {}
    }
    g
}

/// FLOW 2.6.2 (r2 M1): keep what a seat's act would have done in a dry run (`dry_records`):
/// the act's type and classes, nothing it would act on read from its body (R32).
fn keep_dry(db: &FlowDb, act: &str, t: &Through) -> bool {
    let row = DryRecordRow {
        id: new_id(DRY_ID_PREFIX),
        run: flow_run(&t.item),
        cell: Some(t.cell.clone()),
        action: act.to_owned(),
        what: classes_json(&t.classes),
        place: t.item.clone(),
        size: None,
        at: crate::sessions::now_rfc3339(),
    };
    match db.dry_record(row) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow gate: a dry record not kept");
            false
        }
    }
}

/// The answer of a seat's act in a dry run (r2 M1): 200, 「乾跑：只記不做」, done nothing.
fn dry_response(t: &Through, act: &str) -> Response {
    (
        StatusCode::OK,
        axum::Json(json!({
            "dry_run": true,
            "done": false,
            "act": act,
            "item": t.item,
            "cell": t.cell,
            "request_id": crate::guard::request_id(),
        })),
    )
        .into_response()
}

/// The answer of a refusal: 403 with its code and where the seat stood.
fn refusal_response(r: &Refusal) -> Response {
    let mut said = json!({
        "code": r.why.code(),
        "message": r.why.message(),
        "item": r.item,
        "cell": r.cell,
        "request_id": crate::guard::request_id(),
    });
    if let Some(n) = r.aside {
        said["aside"] = json!(n);
    }
    (StatusCode::FORBIDDEN, axum::Json(said)).into_response()
}

/// FLOW 2.4.3's gate on a seat token's act (做法 r4 §3; afb95 r3 L1 L2, 18992 r1 L1):
/// `seat_input` calls it in its seat arm before `host_seat_gate` and `site_seat_gate`, with the
/// body sent straight to `/api/v1/act` (a seat need not go through `ctl.rs`). `None`: the act
/// goes on to the gates after it, which ask their own window or approval as before; `Some`: the
/// refusal. The seat is the token's; a stopped seat's token goes on and is told so by its act's
/// own arm.
pub async fn flow_tool_gate(
    st: &AppState,
    key: &crate::seat_token::Key,
    body: &Value,
) -> Option<Response> {
    let act = body.get("type").and_then(Value::as_str)?;
    if tool_class(act).is_empty() {
        return None;
    }
    let seat = crate::seat_token::tokens().seat(key)?;
    let (store, act) = (st.store.clone(), act.to_owned());
    let at = now_ms();
    let named = act.clone();
    let got = tokio::task::spawn_blocking(move || {
        gate_with(&FILE_UNREAD, opened, &store, &seat, &act, ALLOW, at)
    })
    .await;
    match got {
        Ok(g) => gate_answer(&g, &named),
        Err(_) => Some(refusal_response(&Refusal {
            why: Why::FlowUnread,
            item: None,
            cell: None,
            aside: None,
        })),
    }
}

/// What the gate answers the act with; `None`: it goes on to the gates after this one. A dry
/// run's act never does (2.6.2).
fn gate_answer(g: &Gate, act: &str) -> Option<Response> {
    match g {
        Gate::Free | Gate::Through(_) => None,
        Gate::Refused(r) => Some(refusal_response(r)),
        Gate::Dry(t) => Some(dry_response(t, act)),
    }
}

// ---- 2.4.3 second half: powers of the seat a cell is given to (做法 r4 §3; R33) ----

/// The classes a seat of `mode` can do by its tools: a host seat changes hosts, a 管理網站 seat
/// pushes and changes a site; any other none.
pub fn seat_powers(mode: Option<&str>) -> &'static [ActionClass] {
    if crate::host_exec::mode_may_exec(mode) {
        HOST
    } else if crate::site_seat::mode_may_site(mode) {
        PUSH_OUT
    } else {
        &[]
    }
}

/// Whether a seat of `mode` may be given a cell that declares `declared`: each of its powers is
/// declared and let through (a host seat never, R33; a site seat not while push waits).
pub fn powers_fit(mode: Option<&str>, declared: &[ActionClass], allow: Allow) -> bool {
    seat_powers(mode)
        .iter()
        .all(|p| declared.contains(p) && allow.lets(*p))
}

// ---- events ----

fn tell(store: &Store, event_id: String, aggregate_id: String, kind: &str, at: &str, p: Value) {
    let ev = NewEvent {
        event_id,
        aggregate_type: AGGREGATE.into(),
        aggregate_id,
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload: p,
    };
    match store.append_next(ev) {
        Ok(_) => {}
        Err(e) if e.is_event_id_taken() => {}
        Err(e) => tracing::warn!(error = %e, event = kind, "dev-flow custom: event not written"),
    }
}

/// `dev_flow.custom_cell.changed`: the cell, its version and the graphs using it, ids only.
pub(crate) fn tell_changed(store: &Store, v: &CustomVersionRow, graphs: &[String]) {
    tell(
        store,
        format!("{CELL_AGG_PREFIX}{}", v.id),
        format!("{CELL_AGG_PREFIX}{}", v.cell),
        CUSTOM_CELL_CHANGED,
        &v.at,
        json!({ "cell": v.cell, "version": v.version, "used_by": graphs }),
    );
}

/// `dev_flow.custom_cell.proposal`: the proposal and what happened to it, never its words.
fn tell_proposal(store: &Store, proposal: &str, what: &str, at: &str) {
    tell(
        store,
        format!("{CELL_AGG_PREFIX}proposal:{proposal}:{what}"),
        format!("{CELL_AGG_PREFIX}proposal:{proposal}"),
        CUSTOM_PROPOSAL,
        at,
        json!({ "proposal": proposal, "what": what }),
    );
}

// ---- 2.4.2: what uses a cell (做法 r4 §2; aeb5c r1 M2) ----

/// The rulebooks (their latest version, not deleted) and the tasks standing in a cell or in its
/// 問你 that use the person's cell `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsedBy {
    pub graphs: Vec<String>,
    pub tasks: Vec<String>,
}

fn uses(cells: &[Cell], id: &str) -> bool {
    cells
        .iter()
        .any(|c| c.kind == KIND_CUSTOM && text_setting(c, CUSTOM_CELL) == Some(id))
}

pub(crate) fn used_by(db: &FlowDb, id: &str) -> aib_store::Result<UsedBy> {
    let snap = db.snapshot()?;
    let mut out = UsedBy::default();
    for v in &snap.latest {
        if rb::deleted(&snap, &v.rulebook) {
            continue;
        }
        if cells_of_json(&v.cells_json).is_some_and(|cells| uses(&cells, id)) {
            out.graphs.push(rulebook_graph_ref(&v.rulebook));
        }
    }
    for item in &snap.items {
        let Some(step) = db.last_step(&item.id)? else {
            continue;
        };
        let cells = db
            .rulebook_version(&step.ruleset, Some(step.ruleset_version))?
            .and_then(|v| cells_of_json(&v.cells_json))
            .unwrap_or_default();
        let at = cells.iter().position(|c| c.key == step.to_cell);
        let here = custom_id_of(&cells, &step.to_cell) == Some(id)
            || at
                .and_then(|i| guarded_at(&cells, i))
                .is_some_and(|(_, c)| c == id);
        if here {
            out.tasks.push(item.id.clone());
        }
    }
    Ok(out)
}

/// Whether a rulebook as it is now runs `id` [`before_done`].
fn runs_before_done(db: &FlowDb, id: &str) -> aib_store::Result<bool> {
    let snap = db.snapshot()?;
    let now = snap.latest.iter();
    let now = now.filter(|v| !rb::deleted(&snap, &v.rulebook));
    let mut cells = now.filter_map(|v| cells_of_json(&v.cells_json));
    Ok(cells.any(|cells| before_done(&cells, id)))
}

fn used_json(u: &UsedBy) -> Value {
    json!({ "graphs": u.graphs, "tasks": u.tasks })
}

// ---- the acts ----

fn version_json(v: &CustomVersionRow) -> Value {
    let body: Value = serde_json::from_str(&v.body_json).unwrap_or(Value::Null);
    json!({
        "id": v.cell,
        "version": v.version,
        "body": body,
        "sha256": v.sha256,
        "by": v.by,
        "at": v.at,
    })
}

fn version_done(v: &CustomVersionRow) -> String {
    kept_text(StatusCode::OK, &json!({ "cell": version_json(v) }))
}

/// A new id: `prefix` and 16 hex digits.
pub(crate) fn new_id(prefix: &str) -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{prefix}{hex}")
}

const CREATE_TAKES: &str = "type, body | from_proposal and proposal_sha256, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateIn {
    #[serde(rename = "type")]
    _kind: String,
    #[serde(default)]
    body: Option<Value>,
    #[serde(default)]
    from_proposal: Option<String>,
    #[serde(default)]
    proposal_sha256: Option<String>,
    idem_key: String,
}

/// `dev_flow_custom_cell_create` (the page's): a body, or a proposal taken as the page showed it
/// (`from_proposal` and its `proposal_sha256`; the body kept is the proposal's, afb95 r3 L4).
pub(crate) fn create_answer(
    db: &FlowDb,
    store: &Store,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: CreateIn = parse(body, CREATE_TAKES)?;
    check_idem(&b.idem_key)?;
    let (checked, from) = match (b.body, b.from_proposal, b.proposal_sha256) {
        (Some(v), None, None) => (check_body(&v)?, None),
        (None, Some(p), Some(sha)) => {
            let got = db.custom_proposal(&p).map_err(read_failed)?;
            let Some((row, _)) = got else {
                return Err(Refused::new(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "no such proposal",
                ));
            };
            let v: Value = serde_json::from_str(&row.body_json).map_err(|_| not_finished())?;
            let from = FromProposal {
                proposal: p,
                sha256: sha,
            };
            (check_body(&v)?, Some(from))
        }
        _ => {
            return Err(bad(
                "invalid_request",
                "body, or from_proposal with proposal_sha256: one of the two",
            ))
        }
    };
    builtin_taken(&checked.name)?;
    let taken = from.as_ref().map(|f| f.proposal.clone());
    let n = NewCustom {
        cell: new_id(CELL_PREFIX),
        name_key: rb::name_key(&checked.name),
        body_json: checked.json(),
        by: who.to_owned(),
        from,
    };
    let key = key_of(who, b.idem_key, body_sha(body), now);
    let w = db
        .custom_create(n, key, kept, version_done)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(row) = &w {
        tell_changed(store, row, &[]);
        if let Some(p) = &taken {
            tell_proposal(
                store,
                p,
                aib_store::flow::custom::PROPOSAL_ACCEPTED,
                &row.at,
            );
        }
    }
    wrote(w, |row| json!({ "cell": version_json(&row) }))
}

const EDIT_TAKES: &str = "type, cell, base_version, body, dry_run, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditIn {
    #[serde(rename = "type")]
    _kind: String,
    cell: String,
    base_version: i64,
    body: Value,
    #[serde(default)]
    dry_run: bool,
    idem_key: String,
}

/// `dev_flow_custom_cell_edit` (the page's): `dry_run` lists what uses the cell and writes
/// nothing (2.4.2); else the next version on `base_version` (409 `revision_mismatch`) and
/// `dev_flow.custom_cell.changed` with the graphs. A rulebook using it gets its 問你 on its next
/// edit; until then the gate reads each step's own version (做法 r4 §2).
pub(crate) fn edit_answer(db: &FlowDb, store: &Store, who: &str, body: &Value, now: &str) -> Said {
    let b: EditIn = parse(body, EDIT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !crate::dev_flow_api::id_ok(&b.cell) || b.base_version < 1 {
        return Err(bad("invalid_request", "cell is an id, base_version from 1"));
    }
    let checked = check_body(&b.body)?;
    builtin_taken(&checked.name)?;
    let used = used_by(db, &b.cell).map_err(read_failed)?;
    // 18992 2.4.4 碼 M1: in a rulebook already, it may not come to ask what the flow does not do
    // yet (a task going in would stop there); said at the dry run too
    if !used.graphs.is_empty() {
        if let Some(w) = not_joined(&checked.json()) {
            return Err(bad(w.code, w.message));
        }
        if checked.worker.is_some() && runs_before_done(db, &b.cell).map_err(read_failed)? {
            return Err(tester_before_done());
        }
    }
    if b.dry_run {
        let latest = db.custom_version(&b.cell, None).map_err(read_failed)?;
        if latest.is_none() {
            return Err(Refused::new(
                StatusCode::NOT_FOUND,
                "not_found",
                "no such cell",
            ));
        }
        return Ok((
            StatusCode::OK,
            json!({ "dry_run": true, "used_by": used_json(&used) }),
        ));
    }
    let e = CustomEdit {
        cell: b.cell,
        base_version: b.base_version,
        name_key: rb::name_key(&checked.name),
        body_json: checked.json(),
        by: who.to_owned(),
    };
    let key = key_of(who, b.idem_key, body_sha(body), now);
    let w = db
        .custom_edit(e, key, kept, version_done)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(row) = &w {
        tell_changed(store, row, &used.graphs);
    }
    wrote(
        w,
        |row| json!({ "cell": version_json(&row), "used_by": used_json(&used) }),
    )
}

const DECLINE_TAKES: &str = "type, proposal, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclineIn {
    #[serde(rename = "type")]
    _kind: String,
    proposal: String,
    idem_key: String,
}

fn mark_json(m: &ProposalMarkRow) -> Value {
    json!({ "proposal": m.proposal, "kind": m.kind, "cell": m.cell, "at": m.at })
}

/// `dev_flow_custom_proposal_decline` (the page's): the proposal marked declined, once.
pub(crate) fn decline_answer(
    db: &FlowDb,
    store: &Store,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: DeclineIn = parse(body, DECLINE_TAKES)?;
    check_idem(&b.idem_key)?;
    let key = key_of(who, b.idem_key, body_sha(body), now);
    let done = |m: &ProposalMarkRow| kept_text(StatusCode::OK, &json!({ "mark": mark_json(m) }));
    let w = db
        .proposal_decline(b.proposal, who.to_owned(), key, kept, done)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(m) = &w {
        tell_proposal(store, &m.proposal, &m.kind, &m.at);
    }
    wrote(w, |m| json!({ "mark": mark_json(&m) }))
}

const GUARD_TAKES: &str = "type, item, step, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuardIn {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    step: String,
    idem_key: String,
}

fn passed_json(p: &GuardPassed) -> Value {
    json!({
        "answer": {
            "step": p.answer.step,
            "cell": p.answer.cell,
            "version": p.answer.version,
            "classes": serde_json::from_str::<Value>(&p.answer.classes).unwrap_or(Value::Null),
            "at": p.answer.at,
        },
        "step": { "id": p.step.id, "from": p.step.from_cell, "to": p.step.to_cell },
    })
}

/// The seat that would work the custom cell after the 問你 the task stands at, held to the
/// classes that cell's latest version declares: refused when the seat has powers the cell is not
/// let through (做法 r4 §3 第 2 道, R33: `seat_has_undeclared_powers`; the task stays at the 問你
/// until the person names another seat). Answered: that seat and that version, for the yes to be
/// written for them only. None: the task is at no such 問你, or nobody works the cell; the yes is
/// refused where it would be written ([`FlowDb::guard_pass`]). `mode` reads a seat's mode.
fn powers_first(
    db: &FlowDb,
    item: &str,
    mode: &dyn Fn(&str) -> Result<Option<String>, ()>,
) -> Result<Option<(String, i64)>, Refused> {
    let step = db.last_step(item).map_err(read_failed)?;
    let cells = match &step {
        Some(s) => db
            .rulebook_version(&s.ruleset, Some(s.ruleset_version))
            .map_err(read_failed)?
            .and_then(|v| cells_of_json(&v.cells_json)),
        None => None,
    };
    let (Some(s), Some(cells)) = (step, cells) else {
        return Ok(None);
    };
    let i = cells.iter().position(|c| c.key == s.to_cell);
    let Some((_, id)) = i.and_then(|i| guarded_at(&cells, i)) else {
        return Ok(None);
    };
    let Some(latest) = db.custom_version(id, None).map_err(read_failed)? else {
        return Ok(None);
    };
    let worker = db
        .cell_worker(item, id, latest.version)
        .map_err(read_failed)?;
    let Some(seat) = worker.and_then(|w| w.seat) else {
        return Ok(None);
    };
    let declared = actions_of(&latest.body_json).unwrap_or_default();
    let Ok(m) = mode(&seat) else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the seat's record could not be read",
        ));
    };
    if !powers_fit(m.as_deref(), &declared, ALLOW) {
        return Err(Refused::new(
            StatusCode::CONFLICT,
            "seat_has_undeclared_powers",
            "this seat can do more than the cell is let do: name another seat to work it",
        ));
    }
    Ok(Some((seat, latest.version)))
}

/// `dev_flow_custom_guard_ok` (the page's only, afb95 r3 L3): the seat checked for powers, then
/// the yes and the step into the cell in one write; the step's event as every step's, the wait's
/// span ended and the writer told (2.4.4 §2A) by the step machine.
pub(crate) fn guard_ok_answer(
    db: &FlowDb,
    store: &Store,
    steps: Option<&Steps>,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: GuardIn = parse(body, GUARD_TAKES)?;
    check_idem(&b.idem_key)?;
    if !crate::dev_flow_api::id_ok(&b.item) || b.step.is_empty() || b.step.len() > 200 {
        return Err(bad("invalid_request", "item is an id, step a step's id"));
    }
    let mode = |seat: &str| -> Result<Option<String>, ()> {
        store
            .seat_meta(seat)
            .map(|m| m.and_then(|m| m.mode))
            .map_err(|_| ())
    };
    crate::dev_flow_four::not_rolling_back(db, &b.item)?;
    let checked = powers_first(db, &b.item, &mode)?;
    let planned = match steps {
        Some(s) => s.guard_spans(&b.item).map_err(read_failed)?,
        None => None,
    };
    let spans = planned.clone();
    let g = GuardPass {
        close: spans.as_ref().map(|p| p.close.clone()).unwrap_or_default(),
        open: spans.map(|p| p.open).unwrap_or_default(),
        item: b.item,
        guard_step: b.step,
        step_id: new_id("st_"),
        by: who.to_owned(),
        // nobody looked at is nobody's: a task that came to the 問你, or a seat named, since then
        // is not let in unchecked
        checked: Some(checked.unwrap_or_default()),
    };
    let key = key_of(who, b.idem_key, body_sha(body), now);
    let done = |p: &GuardPassed| kept_text(StatusCode::OK, &passed_json(p));
    let w = db.guard_pass(g, key, kept, done).map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(p) = &w {
        match steps {
            Some(s) => s.guard_passed(&p.step, planned),
            None => journal_new(db, store, FlowTable::Steps, &p.step.id),
        }
    }
    wrote(w, |p| passed_json(&p))
}

const AGAIN_TAKES: &str = "type, item, step, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgainIn {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    step: String,
    idem_key: String,
}

/// `dev_flow_receipt_again` (the page's only, 2.4.6 §3): the writer is to ask for the cell's
/// receipt once more. Nothing runs by it: the writer asks, and the person's fingerprint is asked
/// for as ever. Only while the person is waited for with it (409 `receipt_not_waited`).
pub(crate) fn again_answer(db: &FlowDb, who: &str, body: &Value, now: &str) -> Said {
    let b: AgainIn = parse(body, AGAIN_TAKES)?;
    check_idem(&b.idem_key)?;
    if !crate::dev_flow_api::id_ok(&b.item) || b.step.is_empty() || b.step.len() > 200 {
        return Err(bad("invalid_request", "item is an id, step a step's id"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), now);
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(crate::dev_flow_api::idem_conflict());
        }
        return crate::dev_flow_api::replayed(&first);
    }
    crate::dev_flow_four::not_rolling_back(db, &b.item)?;
    let at = match db.standing(&b.item).map_err(read_failed)? {
        Standing::Own(at) if at.step == b.step => at,
        Standing::Own(_) | Standing::Elsewhere | Standing::Unread => {
            return stopped(Stop::Flow(FlowRefused::StepMoved));
        }
    };
    let not_waited = || {
        Refused::new(
            StatusCode::CONFLICT,
            "receipt_not_waited",
            "this cell does not wait for you to ask for a receipt again",
        )
    };
    let of = receipt::done_head(db, &b.item).map_err(read_failed)?;
    let of = of.ok_or_else(not_waited)?;
    // read before it is judged: a run told in between is a row more, and the write is refused
    let seen = db.receipts_of(&of.seat, &of.head).map_err(read_failed)?;
    let stand = receipt::stand_of(db, &b.item, &at.cell, at.version).map_err(read_failed)?;
    if at.asked || at.works != Works::Tester || stand.why().is_none() {
        return Err(not_waited());
    }
    // asked once more, none would come: the person is told so, and nothing is kept
    if stand.why() == Some(receipt::NOT_HAD) {
        return Err(Refused::new(
            StatusCode::CONFLICT,
            receipt::NOT_HAD,
            "the runner there is now gives no receipt that would pass here",
        ));
    }
    let row = ReceiptRow {
        id: new_id(receipt::ROW_PREFIX),
        seat: of.seat,
        head: of.head,
        run: new_id("again_"),
        state: AGAIN.to_owned(),
        why: None,
        read: None,
        at: now.to_owned(),
    };
    let last = seen.last().map(|r| r.id.clone());
    let said = json!({ "item": b.item, "step": b.step, "again": true });
    let answer = said.clone();
    let done = move |_: &ReceiptRow| kept_text(StatusCode::OK, &said);
    let w = db
        .receipt_again(row, (b.item, b.step), last, key, kept, done)
        .map_err(read_failed)?;
    wrote(w, |_| answer)
}

/// Whether `body` is one of the page's acts here (a seat's token: 403 `page_only`).
pub fn is_page_act(body: &Value) -> bool {
    matches!(
        body.get("type").and_then(Value::as_str),
        Some(CREATE | EDIT | DECLINE | GUARD_OK | RECEIPT_AGAIN | NOT_RUN | PUT_ASIDE)
    )
}

/// Whether `body` is one of a seat's acts here.
pub fn is_seat_act(body: &Value) -> bool {
    matches!(
        body.get("type").and_then(Value::as_str),
        Some(PROPOSE | CELL_READ | CELL_REPORT)
    )
}

/// The page's act, blocking.
fn page_answer(
    db: &FlowDb,
    store: &Store,
    steps: Option<&Steps>,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    match body.get("type").and_then(Value::as_str) {
        Some(CREATE) => create_answer(db, store, who, body, now),
        Some(EDIT) => edit_answer(db, store, who, body, now),
        Some(DECLINE) => decline_answer(db, store, who, body, now),
        Some(GUARD_OK) => guard_ok_answer(db, store, steps, who, body, now),
        Some(RECEIPT_AGAIN) => again_answer(db, who, body, now),
        Some(NOT_RUN) => crate::dev_flow_not_run::answer(db, store, steps, who, body, now),
        Some(PUT_ASIDE) => crate::dev_flow_run_aside::answer(db, store, steps, who, body, now),
        Some(_) | None => Err(bad("invalid_request", "not an act of custom cells")),
    }
}

/// A page's act here (`seat_input` let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened())?;
        let steps = crate::dev_flow_steps::steps();
        let now = crate::sessions::now_rfc3339();
        page_answer(&db, &store, steps.as_deref(), &key, &body, &now)
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

const PROPOSE_TAKES: &str = "type, body, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeIn {
    #[serde(rename = "type")]
    _kind: String,
    body: Value,
    idem_key: String,
}

/// Whether the seat stands at an 問你 that guards a cell, on any task it is named on (afb95 r3
/// L3: a seat's act there is 403 `guard_is_owner_only`).
fn at_a_guard(db: &FlowDb, seat: &str) -> aib_store::Result<bool> {
    for item in db.seat_tasks_open(seat)? {
        let Some(s) = db.last_step(&item)? else {
            continue;
        };
        let cells = db
            .rulebook_version(&s.ruleset, Some(s.ruleset_version))?
            .and_then(|v| cells_of_json(&v.cells_json))
            .unwrap_or_default();
        let i = cells.iter().position(|c| c.key == s.to_cell);
        if i.and_then(|i| guarded_at(&cells, i)).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 403 `guard_is_owner_only` (afb95 r3 L3).
pub(crate) fn guard_owner_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "guard_is_owner_only",
        "the ask before this cell is answered by the person on the page only",
    )
}

fn proposal_json(p: &ProposalRow) -> Value {
    let body: Value = serde_json::from_str(&p.body_json).unwrap_or(Value::Null);
    let classes: Vec<&'static str> = actions_of(&p.body_json)
        .unwrap_or_default()
        .into_iter()
        .map(ActionClass::word_key)
        .collect();
    json!({
        "id": p.id,
        "seat": p.seat,
        "body": body,
        "sha256": p.sha256,
        "class_keys": classes,
        "at": p.at,
    })
}

/// `dev_flow_custom_cell_propose`, a seat's (做法 r4 §1): the body checked as the page's is, at
/// most [`PROPOSAL_BYTES`] as sent (400 `proposal_too_big`), the limits of [`PROPOSALS`] (429).
pub(crate) fn propose_answer(
    db: &FlowDb,
    store: &Store,
    seat: &str,
    body: &Value,
    now: (&str, i64),
) -> Said {
    if body
        .get("body")
        .is_some_and(|b| b.to_string().len() > PROPOSAL_BYTES)
    {
        return Err(bad("proposal_too_big", "a proposal is at most 8 KiB"));
    }
    let b: ProposeIn = parse(body, PROPOSE_TAKES)?;
    check_idem(&b.idem_key)?;
    if at_a_guard(db, seat).map_err(read_failed)? {
        return Err(guard_owner_only());
    }
    let checked = check_body(&b.body)?;
    let text = checked.json();
    let p = ProposalRow {
        id: new_id(PROPOSAL_PREFIX),
        seat: seat.to_owned(),
        sha256: sha256_hex(&text),
        body_json: text,
        at_ms: now.1,
        at: now.0.to_owned(),
    };
    let who = format!("seat:{seat}");
    let key = key_of(&who, b.idem_key, body_sha(body), now.0);
    let done =
        |p: &ProposalRow| kept_text(StatusCode::OK, &json!({ "proposal": proposal_json(p) }));
    let w = db
        .custom_propose(p, PROPOSALS, key, kept, done)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(p) = &w {
        tell_proposal(store, &p.id, "proposed", &p.at);
    }
    wrote(w, |p| json!({ "proposal": proposal_json(&p) }))
}

// ---- 2.4.4: the writer in the cell (做法 r4 §2A, §3) ----

const READ_TAKES: &str = "type, item";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadIn {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
}

/// The step machine's answer as this part's.
pub(crate) fn stopped(s: Stop) -> Said {
    match s {
        Stop::Flow(r) => {
            let (status, v) = crate::dev_flow_api::refusal_of(&r);
            Ok(crate::dev_flow_api::with_request_id(status, v))
        }
        Stop::Answer(status, v) => Ok(crate::dev_flow_api::with_request_id(status, v)),
        Stop::Failed(r) => Err(r),
    }
}

fn no_steps() -> Refused {
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "the step machine is not running; nothing was done (see the log)",
    )
}

/// `dev_flow_cell_read` (a seat's, the task's writer's only): what the step gave it to do in the
/// person's own cell the task stands in. The words are the person's, kept with the step.
pub(crate) fn read_answer(db: &FlowDb, steps: Option<&Steps>, seat: &str, body: &Value) -> Said {
    let b: ReadIn = parse(body, READ_TAKES)?;
    if !crate::dev_flow_api::id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    let steps = steps.ok_or_else(no_steps)?;
    let snap = db.snapshot().map_err(read_failed)?;
    let o = match steps.own_cell(&snap, &b.item, seat) {
        Ok(o) => o,
        Err(s) => return stopped(s),
    };
    let step = db
        .step(&o.step)
        .map_err(read_failed)?
        .ok_or_else(not_finished)?;
    let now = crate::sessions::now_rfc3339();
    Ok((
        StatusCode::OK,
        json!({
            "item": b.item,
            "step": step.id,
            "cell_key": step.to_cell,
            "version": o.version,
            "prompt": step.prompt,
            "receipt": receipt::view(db, &b.item, &o.cell, o.version).map_err(read_failed)?,
            "heard": steps.heard_here(&b.item, &now).map_err(read_failed)?,
        }),
    ))
}

const REPORT_TAKES: &str = "type, item, step, result, said, run, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportIn {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    step: String,
    result: String,
    said: String,
    #[serde(default)]
    run: Option<String>,
    idem_key: String,
}

/// `dev_flow.cell.reported`: the item and its project, the step and the result; never what was
/// said (R32).
fn tell_reported(store: &Store, r: &CellReportRow, project: Option<&str>) {
    let mut v = json!({ "item": r.item, "step": r.step, "result": r.result });
    // not read: left out, never blank
    if let Some(p) = project {
        v["project_id"] = json!(p);
    }
    tell(
        store,
        format!("{REPORT_AGG_PREFIX}{}", r.id),
        format!("{REPORT_AGG_PREFIX}{}", r.item),
        CELL_REPORTED,
        &r.at,
        v,
    );
}

/// `dev_flow.receipt.changed`: the item and its project, whose page reads again.
pub(crate) fn tell_receipt(store: &Store, item: &str, project: &str, at: &str) {
    tell(
        store,
        new_id("ev_"),
        format!("{REPORT_AGG_PREFIX}{item}"),
        RECEIPT_CHANGED,
        at,
        json!({ "item": item, "project_id": project }),
    );
}

/// `dev_flow.call.changed`: the item and its project; never the seat nor why (R32).
pub(crate) fn tell_call(store: &Store, item: &str, project: &str, at: &str) {
    tell(
        store,
        new_id("ev_"),
        format!("{REPORT_AGG_PREFIX}{item}"),
        CALL_CHANGED,
        at,
        json!({ "item": item, "project_id": project }),
    );
}

/// `dev_flow.cell.not_run`: the item and its project; never why (R32).
pub(crate) fn tell_not_run(store: &Store, row: &str, item: &str, project: &str, at: &str) {
    tell(
        store,
        format!("{REPORT_AGG_PREFIX}{row}"),
        format!("{REPORT_AGG_PREFIX}{item}"),
        CELL_NOT_RUN,
        at,
        json!({ "item": item, "project_id": project }),
    );
}

/// `dev_flow.run.aside`: the item and its project; never the command nor why (R32).
pub(crate) fn tell_run_aside(store: &Store, row: &str, item: &str, project: &str, at: &str) {
    tell(
        store,
        format!("{REPORT_AGG_PREFIX}{row}"),
        format!("{REPORT_AGG_PREFIX}{item}"),
        RUN_ASIDE,
        at,
        json!({ "item": item, "project_id": project }),
    );
}

/// `dev_flow_cell_report` (a seat's, the task's writer's only): `ok` and the task goes on, or
/// `not_ok` and it stays ([`Steps::cell_report`]). A key answered before is that answer, before
/// the task is looked at (afb95 2.4.4 r4 N2).
pub(crate) fn report_answer(
    db: &FlowDb,
    store: &Store,
    steps: Option<&Steps>,
    seat: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: ReportIn = parse(body, REPORT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !crate::dev_flow_api::id_ok(&b.item) || b.step.is_empty() || b.step.len() > 200 {
        return Err(bad("invalid_request", "item is an id, step a step's id"));
    }
    if ![REPORT_OK, REPORT_NOT_OK].contains(&b.result.as_str()) {
        return Err(bad("result", "result is ok or not_ok"));
    }
    if !words_ok(&b.said, SAID_MAX, false) {
        return Err(bad(
            "said",
            "said is 1-2000 characters, no control or direction character",
        ));
    }
    let odd = |r: &String| r.is_empty() || r.len() > 200;
    if b.run.as_ref().is_some_and(odd) {
        return Err(bad("invalid_request", "run is a receipt's run id"));
    }
    let who = format!("seat:{seat}");
    let key = key_of(&who, b.idem_key, body_sha(body), now);
    if let Some((sha, first)) = db.request(&who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(crate::dev_flow_api::idem_conflict());
        }
        return crate::dev_flow_api::replayed(&first);
    }
    let steps = steps.ok_or_else(no_steps)?;
    let item = crate::dev_flow_api::item_of(db, &b.item)?;
    let id = new_id(REPORT_PREFIX);
    let r = Reporting {
        item: &item,
        step: &b.step,
        seat,
        result: &b.result,
        said: &b.said,
        run: b.run.as_deref(),
        id: &id,
        now,
    };
    let (write, after) = match steps.cell_report(&r) {
        Ok(x) => x,
        Err(s) => return stopped(s),
    };
    let to = write.step.as_ref().map(|s| s.step.to_cell.clone());
    let answer = move |got: &Reported| {
        let r = &got.row;
        json!({
            "report": { "id": r.id, "item": r.item, "step": r.step, "result": r.result, "at": r.at },
            "moved_to": to.as_ref().filter(|_| got.moved),
        })
    };
    let done = answer.clone();
    let keep_answer = move |got: &Reported| kept_text(StatusCode::OK, &done(got));
    let w = db
        .cell_report(write, key, kept, keep_answer)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(got) = &w {
        let of = db.item(&got.row.item).ok().flatten();
        let project = of.as_ref().map(|i| i.project.as_str());
        tell_reported(store, &got.row, project);
        steps.filed(after);
        // a task held for space is looked at again, as after a ticket (甲段其餘 §C)
        crate::dev_flow_resource::ticket_filed(&got.row.item);
    }
    wrote(w, |got| answer(&got))
}

/// A seat token's act here (the seat is the token's, never the body's).
pub async fn seat_act(st: AppState, seat: String, body: Value) -> Response {
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened())?;
        let now = (crate::sessions::now_rfc3339(), now_ms());
        let steps = crate::dev_flow_steps::steps();
        match body.get("type").and_then(Value::as_str) {
            Some(CELL_READ) => read_answer(&db, steps.as_deref(), &seat, &body),
            Some(CELL_REPORT) => report_answer(&db, &store, steps.as_deref(), &seat, &body, &now.0),
            Some(_) | None => propose_answer(&db, &store, &seat, &body, (&now.0, now.1)),
        }
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

// ---- the page's reads ----

fn cells_answer(db: &FlowDb) -> Said {
    let cells: Vec<Value> = db
        .custom_latest()
        .map_err(read_failed)?
        .iter()
        .map(version_json)
        .collect();
    let proposals: Vec<Value> = db
        .proposals_open()
        .map_err(read_failed)?
        .iter()
        .map(proposal_json)
        .collect();
    let classes: Vec<Value> = ActionClass::ALL
        .iter()
        .map(|c| json!({ "class": c.as_str(), "key": c.word_key() }))
        .collect();
    Ok((
        StatusCode::OK,
        json!({ "cells": cells, "proposals": proposals, "classes": classes }),
    ))
}

fn cell_answer(db: &FlowDb, id: &str) -> Said {
    let versions = db.custom_versions(id).map_err(read_failed)?;
    if versions.is_empty() {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such cell",
        ));
    }
    let used = used_by(db, id).map_err(read_failed)?;
    let all: Vec<Value> = versions.iter().map(version_json).collect();
    Ok((
        StatusCode::OK,
        json!({ "id": id, "versions": all, "used_by": used_json(&used) }),
    ))
}

/// The person's own cell a task stands in, for the page (2.4.4 §5): the version it entered at,
/// its name, and what its writer reported there (an AI's words: the page marks them so).
fn in_cell(db: &FlowDb, s: &aib_store::flow::StepRow) -> aib_store::Result<Value> {
    let Some((cell, version)) = db.step_custom(&s.id)? else {
        return Ok(Value::Null);
    };
    let v = db.custom_version(&cell, Some(version))?;
    let works = v.as_ref().and_then(|v| works_of(&v.body_json));
    let receipt = if works == Some(Works::Tester) {
        receipt::view(db, &s.item, &cell, version)?
    } else {
        Value::Null
    };
    let reports: Vec<Value> = db
        .cell_reports(&s.id)?
        .iter()
        .map(|r| json!({ "result": r.result, "said": r.said, "at": r.at }))
        .collect();
    Ok(json!({
        "step": s.id,
        "cell_key": s.to_cell,
        "cell": v.as_ref().map(version_json),
        "receipt": receipt,
        "reports": reports,
    }))
}

/// A task's standing here: the 問你 it waits at (the cell, its latest version and classes,
/// what the person says yes to), the own cell it is in and its reports, what came of each own
/// cell, the ones the person left out of its next done and why each was left out last (2.4.6), and
/// how many times its seats' tools were refused (the sum).
pub(crate) fn item_answer(db: &FlowDb, item: &str) -> Said {
    if db.item(item).map_err(read_failed)?.is_none() {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such item",
        ));
    }
    let mut at_guard = Value::Null;
    let mut here = Value::Null;
    // by the rulebook as it is now, as the reviewers and the counts read them
    let snap = db.snapshot().map_err(read_failed)?;
    let (book, _) = crate::dev_flow_steps::book_in(&snap, item);
    let results = crate::dev_flow_not_run::came_of(db, item, &book).map_err(read_failed)?;
    if let Some(s) = db.last_step(item).map_err(read_failed)? {
        here = in_cell(db, &s).map_err(read_failed)?;
        let cells = db
            .rulebook_version(&s.ruleset, Some(s.ruleset_version))
            .map_err(read_failed)?
            .and_then(|v| cells_of_json(&v.cells_json))
            .unwrap_or_default();
        let i = cells.iter().position(|c| c.key == s.to_cell);
        if let Some((key, id)) = i.and_then(|i| guarded_at(&cells, i)) {
            let v = db.custom_version(id, None).map_err(read_failed)?;
            at_guard = json!({
                "step": s.id,
                "guard": s.to_cell,
                "cell_key": key,
                "cell": v.as_ref().map(version_json),
                "class_keys": v
                    .as_ref()
                    .and_then(|v| actions_of(&v.body_json))
                    .unwrap_or_default()
                    .into_iter()
                    .map(ActionClass::word_key)
                    .collect::<Vec<_>>(),
            });
        }
    }
    let ahead = db.not_runs(item, &book, true).map_err(read_failed)?;
    let ahead: Vec<Value> = ahead
        .iter()
        .map(|n| json!({ "cell": n.cell, "why": n.why }))
        .collect();
    let whys = db.last_whys(item, &book).map_err(read_failed)?;
    let whys: Vec<Value> = whys
        .iter()
        .map(|(cell, why)| json!({ "cell": cell, "why": why }))
        .collect();
    let rows = db.refusals_of(item).map_err(read_failed)?;
    let times: i64 = rows.iter().map(|r| r.times).sum();
    let list: Vec<Value> = rows
        .iter()
        .map(|r| json!({ "tool": r.tool, "reason": r.reason, "times": r.times, "at": r.at }))
        .collect();
    Ok((
        StatusCode::OK,
        json!({
            "item": item,
            "at_guard": at_guard,
            "in_cell": here,
            "results": results,
            "left_out_next": ahead,
            "left_out_last": whys,
            "refused": { "times": times, "rows": list },
        }),
    ))
}

/// [`item_answer`], and in the cell it stands in what AIB heard its tester run there (2.1.5 §3).
pub(crate) fn item_heard(db: &FlowDb, steps: Option<&Steps>, item: &str, now: &str) -> Said {
    let (status, mut v) = item_answer(db, item)?;
    if let Some(steps) = steps.filter(|_| !v["in_cell"].is_null()) {
        v["in_cell"]["heard"] = steps.heard_here(item, now).map_err(read_failed)?;
        v["in_cell"]["runs_aside"] = json!(crate::dev_flow_run_aside::asides_json(db, item)?);
    }
    Ok((status, v))
}

async fn read_off(f: impl FnOnce(&FlowDb) -> Said + Send + 'static) -> Response {
    let got = tokio::task::spawn_blocking(move || {
        let db: Arc<FlowDb> = gate(plugin_on(), opened())?;
        f(&db)
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

/// `GET /api/v1/dev-flow/custom-cells`: every cell's latest version, the proposals not handled
/// (an AI's words: the page shows them as text) and the four classes' word keys.
pub async fn cells() -> Response {
    read_off(cells_answer).await
}

/// `GET /api/v1/dev-flow/custom-cells/{id}`: a cell's versions and what uses it.
pub async fn cell(UrlPath(id): UrlPath<String>) -> Response {
    read_off(move |db| cell_answer(db, &id)).await
}

/// `GET /api/v1/dev-flow/items/{id}/custom`: the 問你 a task waits at and its refusals.
pub async fn item(UrlPath(id): UrlPath<String>) -> Response {
    read_off(move |db| {
        let now = crate::sessions::now_rfc3339();
        item_heard(db, crate::dev_flow_steps::steps().as_deref(), &id, &now)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_store::flow::{
        builtin_cells, cells_json, CellsFrom, Filer, NewItem, NewProject, NewRole, NewTicket,
        NewVersion, ReqKey, Request, Role, StepRow, StepWrite, TicketKind, Wrote, BUILTIN_FAST,
        BUILTIN_GENERAL, RULEBOOK_FAST, RULEBOOK_GENERAL,
    };

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const WRITER: &str = "seat_w";
    const REVIEWER: &str = "seat_r";
    const ITEM: &str = "i1";

    struct Here {
        dir: tempfile::TempDir,
        db: Arc<FlowDb>,
        store: Arc<Store>,
    }

    fn rk(k: &str) -> ReqKey {
        ReqKey {
            who: PAGE.into(),
            req_key: k.into(),
            body_sha: format!("sha-{k}"),
            at: AT.into(),
        }
    }

    fn role(h: &Here, id: &str, item: &str, role: Role, seat: &str, active: bool) {
        let r = NewRole {
            id: id.into(),
            item: item.into(),
            role,
            seat: seat.into(),
            active,
            set_by: PAGE.into(),
            at: AT.into(),
        };
        let w = h.db.assign(r, rk(id), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    fn item(h: &Here, id: &str) {
        let it = NewItem {
            id: id.into(),
            project: "p1".into(),
            parent: None,
            name: id.into(),
            how_to_test: "1. it runs".into(),
            est_min: None,
        };
        let w = h.db.add_item(it, rk(id), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    /// `base` with an 問你 (`ask_ssl`) guarding the custom cell `ssl` (running `cc_1`) after 寫程式.
    fn guarded(base: Vec<Cell>) -> Vec<Cell> {
        let mut cells = base;
        let at = cells.iter().position(|c| c.kind == "code").expect("code") + 1;
        let cell = |key: &str, kind: &str, set: (&str, &str)| Cell {
            key: key.into(),
            kind: kind.into(),
            todo: Vec::new(),
            rules: Vec::new(),
            settings: vec![(set.0.to_string(), Setting::Text(set.1.to_string()))],
            exits: Exits::default(),
        };
        cells.insert(at, cell("ask_ssl", KIND_ASK, (GUARD_FOR, "ssl")));
        cells.insert(at + 1, cell("ssl", KIND_CUSTOM, (CUSTOM_CELL, "cc_1")));
        cells
    }

    fn book(h: &Here, rulebook: &str, base: Vec<Cell>) {
        let v = NewVersion {
            rulebook: rulebook.into(),
            base_version: 1,
            cells: CellsFrom::Given(cells_json(&guarded(base))),
            by: PAGE.into(),
        };
        let w =
            h.db.add_version(v, rk(&format!("v-{rulebook}")), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    fn body(actions: &[&str]) -> String {
        json!({ "name": "查 SSL 到期", "todo": "check the certificate", "actions": actions })
            .to_string()
    }

    fn put_cell(h: &Here, actions: &[&str]) {
        let checked = check_body(&serde_json::from_str(&body(actions)).expect("json")).expect("ok");
        let n = NewCustom {
            cell: "cc_1".into(),
            name_key: rb::name_key(&checked.name),
            body_json: checked.json(),
            by: PAGE.into(),
            from: None,
        };
        let w = h.db.custom_create(n, rk("cell"), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    fn edit_cell(h: &Here, base: i64, actions: &[&str]) {
        let checked = check_body(&serde_json::from_str(&body(actions)).expect("json")).expect("ok");
        let e = CustomEdit {
            cell: "cc_1".into(),
            base_version: base,
            name_key: rb::name_key(&checked.name),
            body_json: checked.json(),
            by: PAGE.into(),
        };
        let w =
            h.db.custom_edit(e, rk(&format!("edit{base}")), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    /// A project, the task `i1` written by [`WRITER`] and reviewed by [`REVIEWER`], 一般開發 v2
    /// with `ask_ssl` and `ssl` after 寫程式, and `cc_1` declaring `actions`.
    fn here(actions: &[&str]) -> Here {
        here_run(actions, Some(RunMode::Real))
    }

    /// A project whose task's run started as `mode` (none: never started, FLOW 2.6 r2 L1).
    fn here_run(actions: &[&str], mode: Option<RunMode>) -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let p = NewProject {
            id: "p1".into(),
            name: "Kiwi".into(),
            station: "draft".into(),
            budget_milli: None,
            ruleset: RULEBOOK_GENERAL.into(),
            created_at: AT.into(),
        };
        let req = Request {
            who: PAGE.into(),
            req_key: "p".into(),
            body_sha: "p".into(),
            answer: "{}".into(),
            at: AT.into(),
        };
        db.create_project(p, req).expect("project");
        let h = Here { dir, db, store };
        item(&h, ITEM);
        role(&h, "rw", ITEM, Role::Write, WRITER, true);
        role(&h, "rr", ITEM, Role::Review, REVIEWER, true);
        book(&h, RULEBOOK_GENERAL, builtin_cells(BUILTIN_GENERAL));
        put_cell(&h, actions);
        if let Some(m) = mode {
            let kept = h.db.run_start(&flow_run(ITEM), m, AT).expect("run");
            assert_eq!(kept, m, "reason: run_not_started");
        }
        h
    }

    fn step(h: &Here, id: &str, after: Option<&str>, from: &str, to: &str) {
        step_of(h, ITEM, id, after, (from, to));
    }

    fn step_of(h: &Here, item: &str, id: &str, after: Option<&str>, (from, to): (&str, &str)) {
        let w = StepWrite {
            after: after.map(Into::into),
            step: StepRow {
                id: id.into(),
                item: item.into(),
                from_cell: from.into(),
                to_cell: to.into(),
                ruleset: RULEBOOK_GENERAL.into(),
                ruleset_version: 2,
                ticket: None,
                prompt: String::new(),
                at: AT.into(),
            },
            close: Vec::new(),
            open: Vec::new(),
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        };
        assert!(
            h.db.move_step(w).expect("step"),
            "reason: step_not_written {id}"
        );
    }

    /// The page's yes on the 問你 the task stands at, by its act.
    fn yes(h: &Here, guard_step: &str, k: &str) -> Said {
        yes_on(h, ITEM, guard_step, k)
    }

    fn yes_on(h: &Here, item: &str, guard_step: &str, k: &str) -> Said {
        let b = json!({ "type": GUARD_OK, "item": item, "step": guard_step, "idem_key": k });
        guard_ok_answer(&h.db, &h.store, None, PAGE, &b, AT)
    }

    /// The task in `ssl` after the person's yes: s1 claim -> code, s2 code -> ask_ssl, yes.
    fn at_cell(h: &Here) -> String {
        step(h, "s1", None, "claim", "code");
        step(h, "s2", Some("s1"), "code", "ask_ssl");
        let got = yes(h, "s2", "y1").expect("yes");
        assert_eq!(got.0, StatusCode::OK, "reason: yes_refused {:?}", got.1);
        got.1["step"]["id"].as_str().expect("step id").to_owned()
    }

    const TESTS: &str = "seat_t";

    /// `cc_1` is worked by the task's tester from here on.
    fn tested_cell(h: &Here, actions: &[&str]) {
        let checked = check_body(&serde_json::from_str(&body(actions)).expect("json")).expect("ok");
        let mut kept_body: Value = serde_json::from_str(&checked.json()).expect("json");
        kept_body[aib_store::flow::testers::WORKER] = json!(aib_store::flow::testers::TESTER);
        let e = CustomEdit {
            cell: "cc_1".into(),
            base_version: 1,
            name_key: rb::name_key(&checked.name),
            body_json: kept_body.to_string(),
            by: PAGE.into(),
        };
        let w = h.db.custom_edit(e, rk("tested"), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    /// `seat` is named to test `item`.
    fn tests(h: &Here, item: &str, seat: &str) {
        let r = aib_store::flow::testers::TesterRow {
            id: format!("t-{item}-{seat}"),
            item: item.into(),
            seat: seat.into(),
            active: true,
            set_by: PAGE.into(),
            at: AT.into(),
        };
        let k = rk(&r.id);
        let now = h.db.tester_leaves(item).expect("read");
        let w = h.db.tester_assign(r, now, k, kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    /// Two more tasks; each of the three handed in, its run started, tested by [`TESTS`].
    fn three_tested() -> Here {
        let h = here(&["push", "outbound"]);
        tested_cell(&h, &["push", "outbound"]);
        for n in ["i2", "i3"] {
            item(&h, n);
            h.db.run_start(&flow_run(n), RunMode::Real, AT)
                .expect("run");
        }
        for n in [ITEM, "i2", "i3"] {
            let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
            raw.execute(
                "INSERT INTO tickets (id, project, item, kind, who, body, at)
                 VALUES (?1, 'p1', ?2, 'done', 'seat_w', '{}', ?3)",
                rusqlite::params![format!("d-{n}"), n, AT],
            )
            .expect("done");
            tests(&h, n, TESTS);
        }
        h
    }

    /// `item` in the cell `ssl` after the person's yes; the step it is there by.
    fn in_cell(h: &Here, item: &str) -> String {
        let (s1, s2) = (format!("{item}-1"), format!("{item}-2"));
        step_of(h, item, &s1, None, ("claim", "code"));
        step_of(h, item, &s2, Some(&s1), ("code", "ask_ssl"));
        let got = yes_on(h, item, &s2, &format!("y-{item}")).expect("yes");
        assert_eq!(got.0, StatusCode::OK, "reason: yes_refused {:?}", got.1);
        got.1["step"]["id"].as_str().expect("step id").to_owned()
    }

    fn not_ok(h: &Here, item: &str, step: &str) {
        let (cell, version) = h.db.step_custom(step).expect("read").expect("own");
        let r = aib_store::flow::custom::CellReport {
            row: CellReportRow {
                id: format!("cr-{step}"),
                step: step.into(),
                item: item.into(),
                cell,
                version,
                result: REPORT_NOT_OK.into(),
                said: "it did not start".into(),
                seat: TESTS.into(),
                done: None,
                at: AT.into(),
            },
            step: None,
            wait: None,
            not_ok_max: 20,
            run: None,
        };
        let k = rk(&format!("r-{step}"));
        let w = h.db.cell_report(r, k, kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    fn why(g: &Gate) -> &'static str {
        match g {
            Gate::Refused(r) => r.why.code(),
            Gate::Through(_) => "through",
            Gate::Dry(_) => "dry",
            Gate::Free => "free",
        }
    }

    const TEST_PUSH: Allow = Allow {
        push: true,
        outbound: true,
        spend: false,
    };

    fn events(h: &Here, kind: &str) -> usize {
        let all = h.store.events_after(0, 1000).expect("events");
        all.iter().filter(|e| e.event_type == kind).count()
    }

    fn opened_db(h: &Here) -> impl FnOnce() -> Opened {
        let db = h.db.clone();
        move || Ok(db)
    }

    // DCU-1 (§1, R29, R24) a body takes its own keys only, its lengths, the four classes; a name
    // a built-in cell has in any language is taken; a seat's token never makes or edits a cell
    #[test]
    fn a_cells_body_is_checked_and_built_in_names_are_taken() {
        let ok = json!({ "name": "查 SSL 到期", "todo": "x", "actions": ["outbound", "push"] });
        let b = check_body(&ok).expect("ok");
        assert_eq!(b.actions, vec![ActionClass::Push, ActionClass::Outbound]);
        let code = |v: Value| check_body(&v).err().map(|r| r.code).unwrap_or("ok");
        assert_eq!(
            code(json!({ "name": "a", "todo": "x", "colour": 1 })),
            "unknown_field"
        );
        let acts = |a: Value| json!({ "name": "a", "todo": "x", "actions": a });
        assert_eq!(code(acts(json!(["mail"]))), "action_unknown");
        assert_eq!(code(acts(json!(["push", "push"]))), "action_twice");
        assert_eq!(
            code(json!({ "name": "a", "todo": "x".repeat(2001) })),
            "todo"
        );
        assert_eq!(code(json!({ "name": "", "todo": "x" })), "name");
        let long = json!({ "name": "a", "todo": "x", "deliver": "y".repeat(501) });
        assert_eq!(code(long), "note_too_long");
        let h = here(&["outbound"]);
        for (n, name) in ["審查", "REVIEW", " review ", "問你"].iter().enumerate() {
            let cell = json!({ "name": name, "todo": "x" });
            let b = json!({ "type": CREATE, "body": cell, "idem_key": format!("k{n}") });
            let r = create_answer(&h.db, &h.store, PAGE, &b, AT)
                .err()
                .map(|r| r.code);
            assert_eq!(r, Some("name_taken"), "reason: builtin_name_free {name}");
        }
        let cell = json!({ "name": "查 SSL 到期", "todo": "x" });
        let b = json!({ "type": CREATE, "body": cell, "idem_key": "dup" });
        let got = create_answer(&h.db, &h.store, PAGE, &b, AT).expect("answer");
        assert_eq!(got.1["code"], "name_taken", "reason: other_cells_name_free");
        assert!(is_page_act(&json!({ "type": CREATE })) && is_page_act(&json!({ "type": EDIT })));
        assert!(!is_seat_act(&json!({ "type": CREATE })));
        assert!(is_seat_act(&json!({ "type": PROPOSE })));
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let seat_arm = &src[src
            .find("        Caller::Seat(key) => {")
            .expect("seat arm")..];
        let seat_arm = &seat_arm[..seat_arm.find("        Caller::StartupToken").expect("end")];
        let refused = "if crate::dev_flow_custom::is_page_act(&body) {\n                \
                       return crate::dev_flow_four::page_only().into_response();";
        assert!(seat_arm.contains(refused), "reason: seat_makes_a_cell");
    }

    fn cell(key: &str, kind: &str, set: Option<(&str, &str)>) -> Cell {
        Cell {
            key: key.into(),
            kind: kind.into(),
            todo: Vec::new(),
            rules: Vec::new(),
            settings: set
                .map(|(k, v)| vec![(k.to_string(), Setting::Text(v.to_string()))])
                .unwrap_or_default(),
            exits: Exits::default(),
        }
    }

    fn keys(cells: &[Cell]) -> Vec<String> {
        cells.iter().map(|c| c.key.clone()).collect()
    }

    // DCU-2 (§1; aeb5c r1 L1, 做法 r4 §3 test 10) the 問你 is put before a cell that declares,
    // put back when the page sends it without, taken out when the cell declares nothing or is
    // gone, and an orphan (問你 → 審查 → the cell) is taken out before a new one is put
    #[test]
    fn guard_cells_puts_one_ask_right_before_and_clears_orphans() {
        let declares = |id: &str| match id {
            "cc_out" => Some(vec![ActionClass::Outbound]),
            "cc_none" => Some(Vec::new()),
            _ => None,
        };
        let ssl = || cell("ssl", KIND_CUSTOM, Some((CUSTOM_CELL, "cc_out")));
        let base = vec![
            cell("code", "code", None),
            ssl(),
            cell("hand_in", "hand_in", None),
        ];
        let got = guard_cells(base, &declares).expect("guarded");
        assert_eq!(
            keys(&got),
            ["code", "ask_ssl", "ssl", "hand_in"],
            "reason: no_ask_put"
        );
        assert_eq!(text_setting(&got[1], GUARD_FOR), Some("ssl"));
        let again = guard_cells(got.clone(), &declares).expect("again");
        assert_eq!(keys(&again), keys(&got), "reason: ask_put_twice");
        let mut sent = got.clone();
        sent.remove(1);
        let back = guard_cells(sent, &declares).expect("back");
        assert_eq!(
            keys(&back),
            keys(&got),
            "reason: ask_taken_away_by_the_page"
        );
        let mut none = got.clone();
        none[2] = cell("ssl", KIND_CUSTOM, Some((CUSTOM_CELL, "cc_none")));
        let gone = guard_cells(none, &declares).expect("none");
        assert_eq!(
            keys(&gone),
            ["code", "ssl", "hand_in"],
            "reason: ask_kept_for_nothing"
        );
        let mut deleted = got.clone();
        deleted.remove(2);
        let gone = guard_cells(deleted, &declares).expect("deleted");
        assert_eq!(
            keys(&gone),
            ["code", "hand_in"],
            "reason: ask_left_for_a_deleted_cell"
        );
        let mut moved = got.clone();
        moved.insert(2, cell("review_other", "review_other", None));
        let fixed = guard_cells(moved, &declares).expect("moved");
        assert_eq!(
            keys(&fixed),
            ["code", "review_other", "ask_ssl", "ssl", "hand_in"],
            "reason: orphan_kept"
        );
        let mut jump = got.clone();
        jump[0].exits.ok = Some("ssl".into());
        let fixed = guard_cells(jump, &declares).expect("jump");
        assert_eq!(
            fixed[0].exits.ok.as_deref(),
            Some("ask_ssl"),
            "reason: line_jumps_the_ask"
        );
        let lost = vec![cell("x", KIND_CUSTOM, Some((CUSTOM_CELL, "cc_gone")))];
        assert_eq!(guard_cells(lost, &declares).err(), Some(CUSTOM_UNKNOWN));
        let src = include_str!("dev_flow_api.rs").replace("\r\n", "\n");
        let edit = &src[src.find("fn rulebook_edit_answer(").expect("edit")..];
        let call = edit
            .find("crate::dev_flow_custom::guarded(&db, cells)?")
            .expect("guarded");
        let check = edit.find("rb::check(&cells, &before)").expect("check");
        assert!(call < check, "reason: edit_kept_without_its_asks");
    }

    /// The names a source puts in `"name": "…"` and `Some("…") =>`, from `from` to `to`.
    fn names_in(src: &str, from: &str, to: &str, pat: &str) -> Vec<String> {
        let a = src.find(from).expect("from");
        let b = a + src[a..].find(to).expect("to");
        src[a..b]
            .split(pat)
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .map(str::to_owned)
            .collect()
    }

    // DCU-3 (§3; aeb5c r1 L2, afb95 r3 L1) every tool of ctl.rs's list and of its calls, and every
    // act a host or site seat's token makes, has its row; the classed ones are host_exec,
    // site_push, site_push_undo and site_cache_flush
    #[test]
    fn every_tool_and_seat_act_has_its_class() {
        let ctl = include_str!("ctl.rs").replace("\r\n", "\n");
        let listed = names_in(
            &ctl,
            "fn mcp_base_tools() -> Value {",
            "\n}\n",
            "\"name\": \"",
        );
        let site = names_in(&ctl, "fn site_tools() -> Value {", "\n}\n", "\"name\": \"");
        let called = names_in(
            &ctl,
            "\"tools/call\" => {",
            "let (text, is_error) = match said",
            "Some(\"",
        );
        assert!(
            listed.len() > 20 && site.len() == 8 && called.len() > 20,
            "reason: scan_empty"
        );
        for n in listed.iter().chain(&site).chain(&called) {
            assert!(tool_row(n).is_some(), "reason: tool_without_class {n}");
        }
        let acts = crate::host_exec::HOST_SEAT_ACTS
            .iter()
            .chain(crate::site_seat::SITE_SEAT_ACTS.iter());
        for a in acts {
            assert!(tool_row(a).is_some(), "reason: seat_act_without_class {a}");
        }
        for (i, (n, _)) in TOOLS.iter().enumerate() {
            assert!(
                !TOOLS[..i].iter().any(|(m, _)| m == n),
                "reason: row_twice {n}"
            );
        }
        let classed: Vec<&str> = TOOLS
            .iter()
            .filter(|(_, k)| matches!(k, ToolKind::Classed(_)))
            .map(|(n, _)| *n)
            .collect();
        assert_eq!(
            classed,
            [
                "host_exec",
                "site_push",
                "site_push_undo",
                "site_cache_flush"
            ]
        );
        assert_eq!(tool_class("site_push"), PUSH_OUT);
        assert_eq!(tool_class("host_exec"), HOST);
        assert!(tool_class("seat_send").is_empty() && tool_class("no_such").is_empty());
    }

    // DCU-4 (§3 test 1, afb95 r4 N1) a cell that does not declare push: site_push is refused
    // action_not_declared, one row and one event
    #[test]
    fn a_tool_its_cell_does_not_declare_is_refused_and_kept() {
        let h = here(&["outbound"]);
        at_cell(&h);
        let g = gate_with(
            &FileFlag::new(),
            opened_db(&h),
            &h.store,
            WRITER,
            "site_push",
            TEST_PUSH,
            0,
        );
        assert_eq!(why(&g), "action_not_declared");
        let rows = h.db.refusals_of(ITEM).expect("rows");
        assert_eq!(rows.len(), 1, "reason: refusal_not_kept");
        assert_eq!((rows[0].tool.as_str(), rows[0].times), ("site_push", 1));
        assert_eq!(events(&h, TOOL_REFUSED), 1, "reason: event_not_once");
    }

    // DCD-6 (3.3.2; 18992 card r1 L1, R24) a cell of the person's own has the person's name of it
    // on the task's card and on the card of the item above, where its key alone says nothing
    #[test]
    fn a_cell_of_the_persons_own_has_its_name_on_the_card() {
        let h = here(&["outbound"]);
        at_cell(&h);
        item(&h, "i0");
        let view = h.db.split_view("p1").expect("view").expect("project");
        let m = aib_store::flow::ItemMove {
            id: ITEM.into(),
            parent: Some("i0".into()),
            position: 1,
            tree_rev: view.project.tree_rev,
        };
        let w = h.db.move_item(m, rk("under"), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
        let card = |id: &str| {
            let db: Opened = Ok(h.db.clone());
            let got = crate::dev_flow_card::card_answer(true, db, &h.store, id, &|_| None);
            got.expect("reason: no_card").1
        };
        let is = json!({ "cell": "ssl", "kind": KIND_CUSTOM, "name": "查 SSL 到期" });
        let same = |v: &Value| ["cell", "kind", "name"].iter().all(|k| v[k] == is[k]);
        let own = card(ITEM);
        assert!(same(&own["at"]), "reason: at_not_named {}", own["at"]);
        let all = own["stations"].as_array().expect("reason: no_stations");
        assert!(all.iter().any(same), "reason: station_not_named");
        let code = all.iter().find(|s| s["cell"] == "code").expect("code");
        assert!(code.get("name").is_none(), "reason: built_in_cell_named");
        let tree = crate::dev_flow_board::tree_answer(true, Ok(h.db.clone()), &h.store, "p1");
        let tree = tree.expect("reason: no_tree").1;
        let rows = tree["rows"].as_array().expect("rows");
        let row = rows.iter().find(|r| r["id"] == ITEM).expect("row");
        assert!(same(&row["at"]), "reason: tree_not_named {row}");
        let above = card("i0");
        let place = &above["places"]["cells"][0];
        assert!(same(place), "reason: place_not_named {place}");
        assert_eq!(place["tasks"], 1);
        let below = &above["below"][0]["at"];
        assert!(same(below), "reason: below_not_named {below}");
    }

    // DCU-5 (§3 test 2; afb95 r3 L2) push declared, no yes yet: ask_not_answered; yes: the empty
    // table refuses push_not_in_flow_yet; the test table lets it through to the gates after it
    #[test]
    fn push_needs_the_yes_and_the_table() {
        let h = here(&["push", "outbound"]);
        step(&h, "s1", None, "claim", "code");
        step(&h, "s2", Some("s1"), "code", "ask_ssl");
        step(&h, "s3", Some("s2"), "ask_ssl", "ssl");
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "ask_not_answered"
        );
        let h = here(&["push", "outbound"]);
        let entered = at_cell(&h);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", ALLOW)),
            "push_not_in_flow_yet"
        );
        let Gate::Through(t) = judge(&h.db, WRITER, "site_push", TEST_PUSH) else {
            panic!("reason: test_table_refused");
        };
        assert_eq!(
            (t.item.as_str(), t.step.as_str(), t.version),
            (ITEM, entered.as_str(), 1)
        );
        assert_eq!(why(&judge(&h.db, WRITER, "site_status", ALLOW)), "free");
    }

    // DFO13 (2.4.4; afb95 r4 L2) a done filed after the person's yes: the yes was to other work
    #[test]
    fn a_done_filed_after_the_yes_shuts_the_gate() {
        let h = here(&["push", "outbound"]);
        at_cell(&h);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "through"
        );
        for (kind, id) in [(TicketKind::Claim, "dft_c"), (TicketKind::Done, "dft_d")] {
            let t = NewTicket {
                id: id.into(),
                item: ITEM.into(),
                kind,
                body: "{}".into(),
                at: "2026-12-12T10:00:00.000Z".into(),
            };
            let filer = Filer::Seat(WRITER.into());
            let w =
                h.db.file_ticket(t, filer, rk(id), kept, |_| String::new())
                    .expect("ticket");
            assert!(matches!(w, Wrote::New(_)), "reason: not_filed {w:?}");
        }
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "ask_not_answered",
            "reason: an_old_yes_still_counts"
        );
    }

    // DCU-6 (§3 test 2b, R33) host declared and answered: host_exec is refused host_not_in_flow,
    // with every field of the table on; the table has no host
    #[test]
    fn host_is_never_let_through() {
        let h = here(&["host"]);
        at_cell(&h);
        let all = Allow {
            push: true,
            outbound: true,
            spend: true,
        };
        assert_eq!(
            why(&judge(&h.db, WRITER, "host_exec", all)),
            "host_not_in_flow"
        );
        assert!(ActionClass::ALL
            .iter()
            .all(|c| *c == ActionClass::Host || all.lets(*c)));
        assert!(!all.lets(ActionClass::Host), "reason: host_in_the_table");
    }

    // DCU-7 (§3 test 3; afb95 r3) a built-in cell declares nothing: at 寫程式 every classed tool is
    // refused, a classless one goes on
    #[test]
    fn a_built_in_cell_lets_no_classed_tool_through() {
        let h = here(&["push", "outbound"]);
        step(&h, "s1", None, "claim", "code");
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "action_not_declared"
        );
        let flush = judge(&h.db, WRITER, "site_cache_flush", TEST_PUSH);
        assert_eq!(why(&flush), "action_not_declared");
        assert_eq!(why(&judge(&h.db, WRITER, "seat_send", TEST_PUSH)), "free");
    }

    // DCU-8 (§3 test 4; aeb5c r1 M3) a seat never named, or taken off, is the existing gates';
    // a named seat is judged with no time span open at all (waiting for review, after a restart)
    #[test]
    fn the_naming_decides_never_a_time_span() {
        let h = here(&["push", "outbound"]);
        assert_eq!(
            why(&judge(&h.db, "seat_never", "site_push", TEST_PUSH)),
            "free"
        );
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "flow_cell_unknown"
        );
        step(&h, "s1", None, "claim", "code");
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "action_not_declared"
        );
        role(&h, "rw0", ITEM, Role::Write, WRITER, false);
        assert_eq!(why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)), "free");
        let src = include_str!("dev_flow_custom.rs");
        let body = &src[src.find("fn judge_classed(").expect("judge")..];
        let body = &body[..body.find("\n}\n").expect("end")];
        assert!(!body.contains("span"), "reason: gate_reads_spans");
    }

    // DDY-1 (FLOW 2.6.2 §2, r2 M1) in a dry run the act that would go through is kept as what it
    // would have done and answered 200 dry_run: the gates after this one are never reached
    #[test]
    fn a_dry_run_keeps_the_act_and_hands_it_to_no_other_gate() {
        let h = here_run(&["push", "outbound"], Some(RunMode::Dry));
        at_cell(&h);
        let g = gate_with(
            &FileFlag::new(),
            opened_db(&h),
            &h.store,
            WRITER,
            "site_push",
            TEST_PUSH,
            0,
        );
        assert_eq!(why(&g), "dry", "reason: dry_run_handed_on");
        let rows = h.db.dry_records_of(&flow_run(ITEM)).expect("rows");
        assert_eq!(rows.len(), 1, "reason: dry_not_kept");
        assert_eq!(rows[0].action, "site_push");
        // aeb5c 2.6 L5: the answer ends the act here; the same act in a real run goes on
        let r = gate_answer(&g, "site_push").expect("reason: dry_handed_on");
        assert_eq!(r.status(), StatusCode::OK);
        let h = here_run(&["push", "outbound"], Some(RunMode::Real));
        at_cell(&h);
        let g = gate_with(
            &FileFlag::new(),
            opened_db(&h),
            &h.store,
            WRITER,
            "site_push",
            TEST_PUSH,
            0,
        );
        assert_eq!(why(&g), "through");
        assert!(gate_answer(&g, "site_push").is_none(), "reason: real_held");
    }

    // DDY-2 (FLOW 2.6.2 §2, r2 L1) a task whose run has no mode is refused, never read as real
    #[test]
    fn a_run_with_no_mode_is_refused_not_taken_as_real() {
        let h = here_run(&["push", "outbound"], None);
        at_cell(&h);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "run_mode_unreadable"
        );
        assert!(h
            .db
            .dry_records_of(&flow_run(ITEM))
            .expect("rows")
            .is_empty());
    }

    // DCU-9 (§3 test 8; aeb5c r1 M1) the yes holds for the entry right after it: back to 寫程式
    // and in again without a yes is ask_not_answered; a new yes lets it through again
    #[test]
    fn a_yes_holds_for_the_next_entry_only() {
        let h = here(&["push", "outbound"]);
        let s3 = at_cell(&h);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "through"
        );
        step(&h, "s4", Some(&s3), "ssl", "code");
        step(&h, "s5", Some("s4"), "code", "ask_ssl");
        step(&h, "s6", Some("s5"), "ask_ssl", "ssl");
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "ask_not_answered"
        );
        step(&h, "s7", Some("s6"), "ssl", "code");
        step(&h, "s8", Some("s7"), "code", "ask_ssl");
        let got = yes(&h, "s8", "y2").expect("yes");
        assert_eq!(got.0, StatusCode::OK);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "through"
        );
    }

    // DCU-10 (§3 test 9; aeb5c r1 M2, r3 N1) the version the step entered at is the one checked:
    // a yes on version 1 and a step on version 2 is ask_not_answered; a later version declaring
    // push does not let the step of version 1 push; a new yes on version 2 does
    #[test]
    fn the_yes_and_the_step_are_one_version() {
        let h = here(&["outbound"]);
        let s3 = at_cell(&h);
        edit_cell(&h, 1, &["outbound", "push"]);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "action_not_declared"
        );
        step(&h, "s4", Some(&s3), "ssl", "code");
        step(&h, "s5", Some("s4"), "code", "ask_ssl");
        let path = h.dir.path().join(aib_store::flow::FLOW_FILE);
        let raw = rusqlite::Connection::open(&path).expect("raw");
        raw.execute(
            "INSERT INTO guard_answers (step, item, cell, version, classes, by, at)
             VALUES ('s5', 'i1', 'cc_1', 1, '[\"outbound\"]', 'page', 't')",
            [],
        )
        .expect("old yes");
        step(&h, "s6", Some("s5"), "ask_ssl", "ssl");
        assert_eq!(
            h.db.step_custom("s6").expect("read"),
            Some(("cc_1".into(), 2))
        );
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "ask_not_answered"
        );
        step(&h, "s7", Some("s6"), "ssl", "code");
        step(&h, "s8", Some("s7"), "code", "ask_ssl");
        assert_eq!(yes(&h, "s8", "y2").expect("yes").0, StatusCode::OK);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "through"
        );
    }

    // DCU-11 (§3 test 14; afb95 r3 L5, aeb5c r3 L4) the task's reviewer is not the step's seat;
    // a seat named on two open tasks is refused whatever the cells
    #[test]
    fn only_the_steps_seat_on_one_task_uses_the_cells_classes() {
        let h = here(&["push", "outbound"]);
        at_cell(&h);
        assert_eq!(
            why(&judge(&h.db, REVIEWER, "site_push", TEST_PUSH)),
            "not_the_step_seat"
        );
        item(&h, "i2");
        role(&h, "rw2", "i2", Role::Write, WRITER, true);
        assert_eq!(
            why(&judge(&h.db, WRITER, "site_push", TEST_PUSH)),
            "two_tasks_open"
        );
    }

    // DCU-22 (2.4.6 r9 §1, afb95's conditions 2 and 3) named to test three tasks, a seat uses the
    // tools of the one it stands in, and the task's writer does not; that one said not ok, it has
    // none until it is in the next
    #[test]
    fn a_tester_acts_on_the_one_task_it_stands_in() {
        let h = three_tested();
        let push = |seat: &str| judge(&h.db, seat, "site_push", TEST_PUSH);
        assert_eq!(why(&push(TESTS)), "no_cell_now", "reason: not_there_yet");
        let s = in_cell(&h, ITEM);
        let Gate::Through(t) = push(TESTS) else {
            panic!("reason: tester_held {:?}", push(TESTS));
        };
        assert_eq!((t.item.as_str(), t.version), (ITEM, 2));
        assert_eq!(why(&push(WRITER)), "not_the_step_seat");
        not_ok(&h, ITEM, &s);
        assert_eq!(why(&push(TESTS)), "no_cell_now", "reason: acts_after_no");
        assert_eq!(
            why(&judge(&h.db, TESTS, "host_exec", TEST_PUSH)),
            "host_not_in_flow"
        );
        in_cell(&h, "i2");
        let Gate::Through(t) = push(TESTS) else {
            panic!("reason: the_next_held {:?}", push(TESTS));
        };
        assert_eq!(t.item, "i2");
    }

    // DCU-23 (2.4.6 r9 §1, afb95's condition 1) a tester that writes or reviews another open task
    // has no tools of the flow
    #[test]
    fn a_tester_with_another_task_in_hand_has_no_tools() {
        for as_role in [Role::Write, Role::Review] {
            let h = three_tested();
            in_cell(&h, ITEM);
            item(&h, "i4");
            role(&h, "other", "i4", as_role, TESTS, true);
            assert_eq!(
                why(&judge(&h.db, TESTS, "site_push", TEST_PUSH)),
                "two_tasks_open",
                "reason: not_counted {as_role:?}"
            );
            role(&h, "off", "i4", as_role, TESTS, false);
            assert_eq!(why(&judge(&h.db, TESTS, "site_push", TEST_PUSH)), "through");
        }
    }

    // DCU-24 (2.4.6 r9 §1, condition 2) a file that has one tester in two cells: which one a call
    // is for is unknown
    #[test]
    fn a_tester_in_two_cells_has_no_tools() {
        let h = three_tested();
        in_cell(&h, ITEM);
        tests(&h, "i2", "seat_u");
        in_cell(&h, "i2");
        let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
        let by_hand = "INSERT INTO item_testers (id, item, seat, active, set_by, at)
                       VALUES ('x', 'i2', 'seat_t', 1, 'x', 't')";
        raw.execute(by_hand, []).expect("named");
        assert_eq!(
            why(&judge(&h.db, TESTS, "site_push", TEST_PUSH)),
            "two_tasks_open"
        );
    }

    // DCU-25 (2.4.6 r9 §1; afb95 on 0f92ae0ed) a seat whose tasks are all put aside is in the flow
    // still: no tool of its own, and no host, and is told why and of how many tasks (afb95 on
    // 2e77ccee8 L1); one never named is the existing gates'
    #[test]
    fn a_seat_whose_tasks_are_put_aside_is_not_outside_the_flow() {
        let h = three_tested();
        in_cell(&h, ITEM);
        let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
        raw.execute("UPDATE items SET skip_at = 't', skip_why = 'later'", [])
            .expect("aside");
        for seat in [TESTS, WRITER] {
            for act in ["site_push", "host_exec"] {
                let got = judge(&h.db, seat, act, TEST_PUSH);
                assert_eq!(why(&got), "all_put_aside", "reason: let_past {seat} {act}");
                let Gate::Refused(r) = got else {
                    panic!("reason: not_refused");
                };
                let many = if seat == TESTS { 3 } else { 1 };
                assert_eq!(r.aside, Some(many), "reason: how_many {seat}");
                assert!(r.item.is_some());
            }
        }
        let got = judge(&h.db, "seat_never", "site_push", TEST_PUSH);
        assert_eq!(why(&got), "free");
    }

    // DCU-26 (2.4.6 r3, afb95) the person's yes was for the writer then: the one named after it
    // has no tools on it
    #[test]
    fn a_yes_for_another_seat_gives_no_tools() {
        let h = here(&["push", "outbound"]);
        at_cell(&h);
        role(&h, "rw-off", ITEM, Role::Write, WRITER, false);
        role(&h, "rw-on", ITEM, Role::Write, "seat_w2", true);
        assert_eq!(
            why(&judge(&h.db, "seat_w2", "site_push", TEST_PUSH)),
            "ask_not_answered"
        );
    }

    // DCU-27 (2.4.6 r9 §1) before the yes the powers of the seat that will work the cell are
    // looked at, and that seat and version are what the yes is written for
    #[test]
    fn the_powers_looked_at_are_those_of_the_seat_that_works_the_cell() {
        let h = three_tested();
        step(&h, "s1", None, "claim", "code");
        step(&h, "s2", Some("s1"), "code", "ask_ssl");
        let of = |who: &'static str| {
            move |seat: &str| -> Result<Option<String>, ()> {
                Ok((seat == who).then(|| "host".to_owned()))
            }
        };
        let got = powers_first(&h.db, ITEM, &of(TESTS));
        assert_eq!(
            got.err().map(|r| r.code),
            Some("seat_has_undeclared_powers"),
            "reason: another_seat_looked_at"
        );
        let got = powers_first(&h.db, ITEM, &of(WRITER)).ok().flatten();
        assert_eq!(got, Some((TESTS.to_owned(), 2)));
    }

    // DCU-12 (§3 test 15; afb95 r4 N1, 18992 r1 N1) three refusals in a minute are one row that
    // counts three and one event; the next minute is a new row
    #[test]
    fn refusals_in_a_minute_are_counted_in_one_row() {
        let h = here(&["outbound"]);
        at_cell(&h);
        for _ in 0..3 {
            let g = gate_with(
                &FileFlag::new(),
                opened_db(&h),
                &h.store,
                WRITER,
                "site_push",
                ALLOW,
                120_000,
            );
            assert_eq!(why(&g), "action_not_declared");
        }
        let rows = h.db.refusals_of(ITEM).expect("rows");
        assert_eq!(rows.iter().map(|r| r.times).collect::<Vec<_>>(), vec![3]);
        assert_eq!(events(&h, TOOL_REFUSED), 1, "reason: event_each_time");
        gate_with(
            &FileFlag::new(),
            opened_db(&h),
            &h.store,
            WRITER,
            "site_push",
            ALLOW,
            180_000,
        );
        assert_eq!(h.db.refusals_of(ITEM).expect("rows").len(), 2);
    }

    // DCU-13 (§3 test 12; afb95 r3 L3) the 問你 is passed by the page only: a seat at it sends a
    // proposal, 403 guard_is_owner_only; a seat's ticket there is refused by the step machine;
    // guard_pass is called by the page's act alone
    #[test]
    fn the_ask_is_the_pages_only() {
        let h = here(&["outbound"]);
        step(&h, "s1", None, "claim", "code");
        step(&h, "s2", Some("s1"), "code", "ask_ssl");
        let b = json!({ "type": PROPOSE, "body": { "name": "x", "todo": "y" }, "idem_key": "k" });
        let r = propose_answer(&h.db, &h.store, WRITER, &b, (AT, 0))
            .err()
            .map(|r| r.code);
        assert_eq!(r, Some("guard_is_owner_only"));
        assert!(
            h.db.guard_answer("s2").expect("read").is_none(),
            "reason: seat_wrote_a_yes"
        );
        let steps = include_str!("dev_flow_steps.rs").replace("\r\n", "\n");
        let prep = &steps[steps.find("pub(crate) fn prepare(").expect("prepare")..];
        let guard = prep
            .find("if w.kind.as_deref() == Some(KIND_ASK) && matches!(f.filer, Filer::Seat(_)) {")
            .expect("guard");
        let filed = prep.find("self.db.may_file_as(").expect("may_file_as");
        assert!(guard < filed, "reason: ticket_passes_the_ask");
        for f in [
            include_str!("seat_input.rs"),
            include_str!("dev_flow_api.rs"),
            steps.as_str(),
        ] {
            assert!(!f.contains(".guard_pass("), "reason: guard_pass_elsewhere");
        }
        let own = include_str!("dev_flow_custom.rs");
        let (code, _) = own.split_once("\n#[cfg(test)]").expect("tests");
        assert_eq!(
            code.matches(".guard_pass(").count(),
            1,
            "reason: guard_pass_twice"
        );
        let at = code.find("fn guard_ok_answer(").expect("answer");
        assert!(code.find(".guard_pass(").expect("call") > at);
    }

    // DCU-14 (§1 test 13; afb95 r3 L4, aeb5c r1 L3) a proposal lists its classes' word keys; it is
    // taken only with the SHA-256 of the body shown; 8 KiB and one a minute
    #[test]
    fn a_proposal_is_shown_with_its_classes_and_taken_as_shown() {
        let h = here(&["outbound"]);
        let b = json!({
            "type": PROPOSE,
            "body": { "name": "推站", "todo": "push the theme", "actions": ["push", "outbound"] },
            "idem_key": "k1",
        });
        let got = propose_answer(&h.db, &h.store, REVIEWER, &b, (AT, 1_000)).expect("proposed");
        assert_eq!(got.0, StatusCode::OK);
        let id = got.1["proposal"]["id"].as_str().expect("id").to_owned();
        let sha = got.1["proposal"]["sha256"]
            .as_str()
            .expect("sha")
            .to_owned();
        let list = cells_answer(&h.db).expect("cells").1;
        let keys = &list["proposals"][0]["class_keys"];
        let want = [
            "ui.devflow.custom.class_push",
            "ui.devflow.custom.class_outbound",
        ];
        assert_eq!(keys, &json!(want));
        let small = json!({ "name": "b", "todo": "c" });
        let again = json!({ "type": PROPOSE, "body": small, "idem_key": "k2" });
        let soon = propose_answer(&h.db, &h.store, REVIEWER, &again, (AT, 2_000)).expect("answer");
        assert_eq!(soon.1["code"], "proposal_too_soon");
        let large = json!({ "name": "b", "todo": "c".repeat(9000) });
        let big = json!({ "type": PROPOSE, "body": large, "idem_key": "k3" });
        let r = propose_answer(&h.db, &h.store, REVIEWER, &big, (AT, 90_000))
            .err()
            .map(|r| r.code);
        assert_eq!(r, Some("proposal_too_big"));
        let take = |sha: &str, k: &str| {
            let b = json!({
                "type": CREATE, "from_proposal": id, "proposal_sha256": sha, "idem_key": k,
            });
            create_answer(&h.db, &h.store, PAGE, &b, AT).expect("answer")
        };
        assert_eq!(
            take("0".repeat(64).as_str(), "t1").1["code"],
            "proposal_changed"
        );
        let made = take(&sha, "t2");
        assert_eq!(made.0, StatusCode::OK, "{:?}", made.1);
        assert_eq!(made.1["cell"]["version"], 1);
        assert_eq!(events(&h, CUSTOM_PROPOSAL), 2, "reason: proposal_events");
    }

    // DCU-15 (18992 r1 L1, §3 test 5) the file is not opened for an act with no class; a classed
    // one with the file not open is refused
    #[test]
    fn a_classless_act_never_opens_the_file() {
        let h = here(&["outbound"]);
        let opened_n = std::cell::Cell::new(0);
        let open = || {
            opened_n.set(opened_n.get() + 1);
            Err("broken".to_string())
        };
        for act in [
            "seat_send",
            "seat_now",
            "thread_send",
            "message_inbox",
            "site_status",
        ] {
            assert_eq!(
                why(&gate_with(
                    &FileFlag::new(),
                    open,
                    &h.store,
                    WRITER,
                    act,
                    ALLOW,
                    0
                )),
                "free"
            );
        }
        assert_eq!(opened_n.get(), 0, "reason: file_opened_for_a_classless_act");
        let g = gate_with(
            &FileFlag::new(),
            open,
            &h.store,
            WRITER,
            "site_push",
            ALLOW,
            0,
        );
        assert_eq!(why(&g), "flow_unreadable", "reason: unread_let_through");
        assert_eq!(opened_n.get(), 1);
    }

    // DCU-16 (§3 test 7; afb95 r3 L1) the gate is in seat_input's seat arm, before the host and
    // site gates and before any act's own arm; ctl.rs has none of it (a seat POSTs /act itself)
    #[test]
    fn the_gate_sits_where_a_seat_posts() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let arm = &src[src
            .find("        Caller::Seat(key) => {")
            .expect("seat arm")..];
        let arm = &arm[..arm.find("        Caller::StartupToken").expect("end")];
        let gate = arm
            .find("crate::dev_flow_custom::flow_tool_gate(&st, &key, &body).await")
            .expect("reason: gate_not_in_seat_input");
        let host = arm
            .find("crate::host_exec::host_seat_gate(")
            .expect("host gate");
        let site = arm
            .find("crate::site_seat::site_seat_gate(")
            .expect("site gate");
        let first_arm = arm.find("is_seat_act(&body)").expect("arms");
        assert!(
            gate < host && gate < site && gate < first_arm,
            "reason: gate_after_another"
        );
        let ctl = include_str!("ctl.rs");
        assert!(!ctl.contains("flow_tool_gate"), "reason: gate_in_ctl");
        let own = include_str!("dev_flow_custom.rs");
        let (code, _) = own.split_once("\n#[cfg(test)]").expect("tests");
        let f = &code[code.find("pub async fn flow_tool_gate(").expect("fn")..];
        let f = &f[..f.find("\n}\n").expect("end")];
        assert!(
            f.contains("Ok(g) => gate_answer(&g, &named),"),
            "reason: gate_answers"
        );
    }

    // DCU-17 (§3 test 6, 18992 r1 N2; R33) a host seat and a 管理網站 seat are never given a cell
    // while the table is empty; a seat made a host seat after its task reached the cell is
    // refused host_exec by the first gate all the same
    #[test]
    fn a_seat_with_powers_is_not_given_the_cell() {
        let all = [ActionClass::Push, ActionClass::Outbound, ActionClass::Host];
        assert!(
            !powers_fit(Some("host"), &all, TEST_PUSH),
            "reason: host_seat_given"
        );
        assert!(
            !powers_fit(Some("site"), &all, ALLOW),
            "reason: site_seat_given"
        );
        assert!(
            powers_fit(Some("site"), &all, TEST_PUSH),
            "reason: test_table_not_read"
        );
        assert!(powers_fit(Some("work"), &[], ALLOW) && powers_fit(None, &[], ALLOW));
        let h = here(&["push", "outbound"]);
        step(&h, "s1", None, "claim", "code");
        step(&h, "s2", Some("s1"), "code", "ask_ssl");
        let host = |_: &str| -> Result<Option<String>, ()> { Ok(Some("host".into())) };
        let r = powers_first(&h.db, ITEM, &host).err().map(|r| r.code);
        assert_eq!(r, Some("seat_has_undeclared_powers"));
        let unread = |_: &str| -> Result<Option<String>, ()> { Err(()) };
        let r = powers_first(&h.db, ITEM, &unread).err().map(|r| r.code);
        assert_eq!(
            r,
            Some("dev_flow_unavailable"),
            "reason: unread_record_let_through"
        );
        assert_eq!(yes(&h, "s2", "y1").expect("yes").0, StatusCode::OK);
        assert_eq!(
            why(&judge(&h.db, WRITER, "host_exec", TEST_PUSH)),
            "host_not_in_flow"
        );
        let own = include_str!("dev_flow_custom.rs");
        let f = &own[own.find("pub(crate) fn guard_ok_answer(").expect("fn")..];
        let checked = f
            .find("let checked = powers_first(db, &b.item, &mode)?;")
            .expect("powers");
        assert!(
            checked < f.find(".guard_pass(").expect("pass"),
            "reason: given_unchecked"
        );
    }

    // DCU-18 (§2; aeb5c r1 M2) a change lists the two rulebooks and the task in the cell first and
    // writes nothing; kept, version 2 and one event naming both graphs; a step entering after
    // keeps version 2
    #[test]
    fn a_change_lists_what_uses_the_cell_then_keeps_a_version() {
        let h = here(&["outbound"]);
        book(&h, RULEBOOK_FAST, builtin_cells(BUILTIN_FAST));
        let s3 = at_cell(&h);
        let b = |dry: bool, k: &str| {
            json!({
                "type": EDIT, "cell": "cc_1", "base_version": 1, "dry_run": dry, "idem_key": k,
                "body": { "name": "查 SSL 到期", "todo": "check again", "actions": ["outbound"] },
            })
        };
        let dry = edit_answer(&h.db, &h.store, PAGE, &b(true, "d"), AT)
            .expect("dry")
            .1;
        let sorted = |v: &Value| {
            let mut g: Vec<String> = v
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            g.sort();
            g
        };
        let graphs = vec![
            "rulebook:builtin:fast".to_string(),
            "rulebook:builtin:general".into(),
        ];
        assert_eq!(
            sorted(&dry["used_by"]["graphs"]),
            graphs,
            "reason: first_rulebook_only"
        );
        assert_eq!(dry["used_by"]["tasks"], json!([ITEM]));
        assert_eq!(
            h.db.custom_versions("cc_1").expect("v").len(),
            1,
            "reason: dry_run_wrote"
        );
        let before = events(&h, CUSTOM_CELL_CHANGED);
        let done = edit_answer(&h.db, &h.store, PAGE, &b(false, "e"), AT)
            .expect("edit")
            .1;
        assert_eq!(done["cell"]["version"], 2);
        assert_eq!(
            events(&h, CUSTOM_CELL_CHANGED),
            before + 1,
            "reason: event_not_once"
        );
        let all = h.store.events_after(0, 1000).expect("events");
        let last = all
            .iter()
            .rev()
            .find(|e| e.event_type == CUSTOM_CELL_CHANGED)
            .expect("ev");
        assert_eq!(sorted(&last.payload["used_by"]), graphs);
        step(&h, "s4", Some(&s3), "ssl", "code");
        step(&h, "s5", Some("s4"), "code", "ask_ssl");
        let got = yes(&h, "s5", "y2").expect("yes").1;
        let id = got["step"]["id"].as_str().expect("id");
        assert_eq!(
            h.db.step_custom(id).expect("read"),
            Some(("cc_1".into(), 2))
        );
    }

    fn file_states(h: &Here) -> Vec<Value> {
        let all = h.store.events_after(0, 1000).expect("events");
        all.iter()
            .filter(|e| e.event_type == FILE_STATE)
            .map(|e| e.payload.clone())
            .collect()
    }

    // DCU-18 (流程檔打不開 r3 §1 §2, test 2, 2c, 3) the flag follows the last read of the file and
    // each change tells the pages once; what is told is the one word, no path and no reason
    #[test]
    fn a_file_that_does_not_read_is_told_once_and_so_is_its_return() {
        let h = here(&["outbound"]);
        at_cell(&h);
        let flag = FileFlag::new();
        let broken = || Err("/secret/dev-flow.sqlite is broken".to_string());
        let bad = || gate_with(&flag, broken, &h.store, WRITER, "site_push", ALLOW, 0);
        let good = || {
            gate_with(
                &flag,
                opened_db(&h),
                &h.store,
                WRITER,
                "site_push",
                ALLOW,
                0,
            )
        };
        assert_eq!(why(&good()), "action_not_declared");
        assert!(file_states(&h).is_empty(), "reason: told_with_no_change");
        assert_eq!(why(&bad()), "flow_unreadable");
        assert!(flag.unread(), "reason: flag_not_up");
        assert_eq!(why(&bad()), "flow_unreadable");
        let up = json!({ "unreadable": true });
        assert_eq!(
            file_states(&h),
            vec![up.clone()],
            "reason: told_each_time_or_more_than_the_word"
        );
        assert_eq!(why(&good()), "action_not_declared");
        assert!(!flag.unread(), "reason: flag_not_down");
        good();
        assert_eq!(
            file_states(&h),
            vec![up, json!({ "unreadable": false })],
            "reason: return_not_told_once"
        );
    }

    // DCU-19 (r3 test 2a; 18992 r1 L1) an act with no class read nothing: the flag stays up
    #[test]
    fn an_act_that_reads_nothing_leaves_the_flag() {
        let h = here(&["outbound"]);
        let flag = FileFlag::new();
        let broken = || Err("broken".to_string());
        gate_with(&flag, broken, &h.store, WRITER, "site_push", ALLOW, 0);
        let g = gate_with(
            &flag,
            opened_db(&h),
            &h.store,
            WRITER,
            "seat_send",
            ALLOW,
            0,
        );
        assert_eq!(why(&g), "free");
        assert!(flag.unread(), "reason: flag_down_with_nothing_read");
        assert_eq!(file_states(&h).len(), 1);
    }

    // DCU-20 (r3 test 2, 2b; 18992 r1 L1) the file open but its tables not reading puts the flag
    // up; a dry record not kept is refused all the same, but the file read: the flag stays down
    #[test]
    fn a_dry_record_not_kept_is_not_a_file_unread() {
        let h = here_run(&["push", "outbound"], Some(RunMode::Dry));
        at_cell(&h);
        let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
        raw.execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON dry_records
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .expect("trigger");
        let flag = FileFlag::new();
        let go = || {
            gate_with(
                &flag,
                opened_db(&h),
                &h.store,
                WRITER,
                "site_push",
                TEST_PUSH,
                0,
            )
        };
        assert_eq!(why(&go()), "flow_unreadable", "reason: unkept_let_through");
        assert!(!flag.unread(), "reason: flag_up_for_a_record_not_kept");
        raw.execute_batch("ALTER TABLE item_roles RENAME TO item_roles_gone;")
            .expect("rename");
        assert_eq!(why(&go()), "flow_unreadable");
        assert!(flag.unread(), "reason: unread_table_not_seen");
    }

    // DCU-21 (r3 test 1; afb95 r2 M1) the version always says one of the two words, the plugin on
    // or off, on its fallback too
    #[test]
    fn the_version_always_says_whether_the_file_reads() {
        assert_eq!(file_word(true, false), "ok", "reason: ok_not_said");
        for (open, unread) in [(false, false), (false, true), (true, true)] {
            assert_eq!(file_word(open, unread), "unreadable", "reason: bad_as_ok");
        }
        let src = include_str!("workspace.rs").replace("\r\n", "\n");
        let f = &src[src.find("pub async fn version(").expect("route")..];
        let f = &f[..f.find("\n}\n").expect("end")];
        assert!(
            f.contains(
                "\n    body[\"dev_flow_file\"] = json!(crate::dev_flow_custom::file_state());\n"
            ),
            "reason: version_says_nothing"
        );
        assert!(!f.contains("plugin_on"), "reason: only_while_on");
    }
}
