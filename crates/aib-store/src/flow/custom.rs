//! FLOW 2.4 自己創造格子 in the file (version [`V_CUSTOM`]; 做法 r4 §1-§3, afb95 r1/r3/r4, aeb5c
//! r1/r3, 18992 r1): the person's own cells and their versions, an AI seat's proposals, the
//! version a step entered a custom cell at, the person's yes on the 問你 before it, and the tools
//! of a seat the flow's gate refused. The rules are aibd's (`dev_flow_custom`): this part reads and
//! writes, and each decision that rests on what was read is taken in the transaction that writes.
//!
//! - A version is numbered in one IMMEDIATE transaction under the primary key (cell, version)
//!   (18992 2.1 L1): two pages on the same base give one version and one `revision_mismatch`.
//! - A name is taken by another cell's latest version only (the person renames a cell by a new
//!   version); the built-in kinds' names are aibd's to refuse before.
//! - A step into a custom cell keeps the version it entered at ([`step_custom_in`], called by the
//!   one function that writes a step), so the gate reads that version and never 「now」 (aeb5c r3
//!   N1).
//! - The person's yes on the 問你 ([`FlowDb::guard_pass`]) writes the version shown and the step
//!   into the custom cell in one transaction: the two versions are one (aeb5c r1 M2).
//! - What the seat that works a cell says of it ([`FlowDb::cell_report`], version
//!   [`V_REPORT`], 2.4.4) is one row, and an `ok` that moves the task is written with its step in
//!   one transaction: neither is ever there without the other.
//! - Who works a cell, and whose yes it was, is [`super::testers`]' one answer (2.4.6).
//! - A refusal of the gate is a row a seat, tool, reason and minute that counts up (afb95 r4 N1;
//!   18992 r1 N1: the total is the sum of `times`).

use super::*;

/// A proposal the person took: a cell was made of it.
pub const PROPOSAL_ACCEPTED: &str = "accepted";
/// A proposal the person turned down.
pub const PROPOSAL_DECLINED: &str = "declined";
/// The kind of the person's own cell in a rulebook's cells.
pub const KIND_CUSTOM: &str = "custom";
/// 問你's kind.
pub const KIND_ASK: &str = "ask";
/// What a tester's cell asks for (`proof`) when AIB is to hear its tests green before an `ok` of
/// it is taken (FLOW 2.1.5 §3).
pub const HEARD: &str = "heard";
/// The same, and a knife script that ended with exit code 0 too.
pub const HEARD_KNIVES: &str = "heard_knives";
/// A refusal row's minute is the wall clock's milliseconds over this.
pub const MINUTE_MS: i64 = 60_000;

/// One version of a custom cell ([`V_CUSTOM`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomVersionRow {
    pub id: String,
    pub cell: String,
    pub version: i64,
    pub name_key: String,
    pub body_json: String,
    pub sha256: String,
    pub by: String,
    pub at: String,
}

/// A version's id: its cell and number (`cc_0a1b@2`).
pub fn custom_version_id(cell: &str, version: i64) -> String {
    format!("{cell}@{version}")
}

/// A new custom cell: its id (aibd's), its name as compared, its body as aibd checked it, and
/// the proposal it is made of when the person took one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCustom {
    pub cell: String,
    pub name_key: String,
    pub body_json: String,
    pub by: String,
    pub from: Option<FromProposal>,
}

/// The proposal a new cell is made of, and the SHA-256 of the body the page showed (afb95 r3
/// L4: another than the kept one is 409 `proposal_changed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromProposal {
    pub proposal: String,
    pub sha256: String,
}

/// A custom cell's next version, on the version the page read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEdit {
    pub cell: String,
    pub base_version: i64,
    pub name_key: String,
    pub body_json: String,
    pub by: String,
}

/// A cell an AI seat proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRow {
    pub id: String,
    pub seat: String,
    pub body_json: String,
    pub sha256: String,
    pub at_ms: i64,
    pub at: String,
}

/// What the person did with a proposal, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalMarkRow {
    pub id: String,
    pub proposal: String,
    pub kind: String,
    pub cell: Option<String>,
    pub by: String,
    pub at: String,
}

/// How many proposals a seat may have that the person has not handled, and how long after its
/// last one it may send the next (aeb5c r1 L3; worked out from `at_ms`, no timer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposalLimits {
    pub open_max: i64,
    pub gap_ms: i64,
}

/// The person's yes on a 問你 that guards a custom cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardAnswerRow {
    /// The step that entered the 問你.
    pub step: String,
    pub item: String,
    pub cell: String,
    pub version: i64,
    /// The version's classes as a JSON list.
    pub classes: String,
    /// The task's latest done when the person said yes (none: not handed in yet): the yes is to
    /// that work, and no later one (aeb5c 2.4.4 碼 r2 M1; afb95 N2: by id, never by the clock).
    pub done: Option<String>,
    pub by: String,
    pub at: String,
}

/// The page's yes on the 問你 a task stands at: the step that put it there and the new step's id,
/// with the spans that step ends and begins (2.4.4 §2: waiting for the person ends, the writer's
/// work begins; none without a time keeper).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuardPass {
    pub item: String,
    pub guard_step: String,
    pub step_id: String,
    pub by: String,
    /// The seat whose powers were looked at before this, and the version of the cell they were
    /// held to: not the two read here, nothing is written (2.4.6; afb95 L1). None: not looked at.
    pub checked: Option<(String, i64)>,
    pub close: Vec<SpanClose>,
    pub open: Vec<NewSpan>,
}

/// A report that the cell's work is done.
pub const REPORT_OK: &str = "ok";
/// A report that it is not: the task stays where it is.
pub const REPORT_NOT_OK: &str = "not_ok";

/// What a task's writer said of the person's own cell it works ([`V_REPORT`]): `said` is the
/// seat's words and only the page shows them, marked as an AI's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellReportRow {
    pub id: String,
    /// The step that entered the cell.
    pub step: String,
    pub item: String,
    pub cell: String,
    pub version: i64,
    pub result: String,
    pub said: String,
    pub seat: String,
    /// The done whose head the work was compared with (none: the task had not handed in, or a
    /// `not_ok`): the task's latest still when the row is written (18992 r3 N1), and the `ok`
    /// stands for that one only (18992 2.4.4 碼 L1).
    pub done: Option<String>,
    pub at: String,
}

/// A report kept ([`FlowDb::cell_report`]); `moved`: its step was written (with no room in the
/// tester's cell after it the task waits where it stands, 2.4.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    pub row: CellReportRow,
    pub moved: bool,
}

/// A report and what is written with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellReport {
    pub row: CellReportRow,
    /// The step an `ok` moves the task by; none: held (its wait, or its resource mark, has it),
    /// or `not_ok`.
    pub step: Option<StepWrite>,
    /// The wait of 等你 that holds the move (R10).
    pub wait: Option<WaitRow>,
    /// How many `not_ok` a step takes (18992 r2 L5); an `ok` is never counted.
    pub not_ok_max: i64,
    /// The receipt it names (2.4.6), read by aibd: kept with the row.
    pub run: Option<receipts::ReportRun>,
}

/// What a yes wrote: the answer and the step into the custom cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardPassed {
    pub answer: GuardAnswerRow,
    pub step: StepRow,
}

/// A seat's tool the gate refused, a row a seat, tool, reason and minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusalRow {
    pub id: String,
    pub seat: String,
    pub item: Option<String>,
    pub cell: Option<String>,
    pub tool: String,
    pub classes: String,
    pub reason: String,
    pub minute: i64,
    pub times: i64,
    pub at: String,
}

/// A refusal's row id: its seat, tool, reason and minute (one row of them).
pub fn refusal_id(seat: &str, tool: &str, reason: &str, minute: i64) -> String {
    format!("{seat}:{tool}:{reason}:{minute}")
}

// ---- a rulebook's cells, as the gate and the yes read them ----

/// A cell's text setting.
pub fn text_setting<'a>(c: &'a Cell, key: &str) -> Option<&'a str> {
    c.settings.iter().find_map(|(k, v)| match v {
        Setting::Text(t) if k == key => Some(t.as_str()),
        _ => None,
    })
}

/// The person's cell a custom cell at `key` runs: its id.
pub fn custom_id_of<'a>(cells: &'a [Cell], key: &str) -> Option<&'a str> {
    let c = cells
        .iter()
        .find(|c| c.key == key && c.kind == KIND_CUSTOM)?;
    text_setting(c, aib_core::graph::CUSTOM_CELL)
}

/// The custom cell the 問你 at `i` guards: the cell right after it, custom, the one its
/// `guard_for` names; that cell's key and the person's cell id. Any other 問你: none.
pub fn guarded_at(cells: &[Cell], i: usize) -> Option<(&str, &str)> {
    let ask = cells.get(i)?;
    if ask.kind != KIND_ASK {
        return None;
    }
    let target = text_setting(ask, aib_core::graph::GUARD_FOR)?;
    let next = cells.get(i + 1)?;
    if next.key != target || next.kind != KIND_CUSTOM {
        return None;
    }
    Some((
        next.key.as_str(),
        text_setting(next, aib_core::graph::CUSTOM_CELL)?,
    ))
}

/// A body's classes (`actions`) as a JSON list, as kept with a yes and a refusal.
pub fn classes_of(body_json: &str) -> String {
    let v: Value = serde_json::from_str(body_json).unwrap_or(Value::Null);
    match v.get("actions") {
        Some(Value::Array(a)) => Value::Array(a.clone()).to_string(),
        _ => "[]".to_owned(),
    }
}

/// Whether the `proof` of a cell asks that AIB hear its tests, and then whether a knife script
/// too.
pub fn heard_of(proof: &str) -> Option<bool> {
    match proof {
        HEARD => Some(false),
        HEARD_KNIVES => Some(true),
        _ => None,
    }
}

/// What the AI is told where AIB hears the tests itself (FLOW 2.1.5 §4).
const HEARD_WORDS: &str = "這一格 AIB 會自己查，不合就不收:
- 回 ok 以前，AIB 要聽到你在這一格裡跑過測試，每一條的最後一次都是綠的(結束碼 0)，至少一條。
- 進到這一格之後才起跑的才算;單獨一條、在前景、跑到結束。自己轉到背景也可以，等它結束再回報。後面不要接 | ; && ||。
- 認得的寫法:cargo test -p 名字、bash …/knives-x.sh、ssh 主機 'cargo test …'。PowerShell 寫成 powershell -Command \"cargo test …\"，不要用 -File。
- 輸出很長就寫進檔案(同一條後面加 > 檔案 2>&1)。
- 沒過或測不了就回 not_ok，那個不用先聽到測試。";
/// The line more of [`HEARD_KNIVES`].
const HEARD_KNIVES_WORDS: &str = "
- 這一格還要聽到一條刀檔跑完，結束碼 0。回報前先在它的輸出裡逐行找 MISSES、NOT-FALLEN，有就回 not_ok。";

/// The words a step into a custom cell gives the AI (2.4.4 §2): the version's 要做什麼, then
/// 做完怎麼算 and 交出什麼 where the person wrote them, then what AIB checks there by itself.
/// Every way into the cell asks this one.
pub fn cell_words(body_json: &str) -> String {
    let v: Value = serde_json::from_str(body_json).unwrap_or(Value::Null);
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let mut out = text("todo").to_owned();
    for (key, label) in [("done_when", "做完怎麼算"), ("deliver", "交出什麼")] {
        if !text(key).trim().is_empty() {
            out.push_str(&format!("\n\n{label}:{}", text(key)));
        }
    }
    if let Some(knives) = heard_of(text("proof")) {
        out.push_str("\n\n");
        out.push_str(HEARD_WORDS);
        if knives {
            out.push_str(HEARD_KNIVES_WORDS);
        }
    }
    out
}

const CU_VERSION_SELECT: &str = "SELECT id, cell, version, name_key, body_json, sha256, by, at \
                                 FROM custom_cell_versions";

fn cu_version_from(r: &Row<'_>) -> rusqlite::Result<CustomVersionRow> {
    Ok(CustomVersionRow {
        id: r.get(0)?,
        cell: r.get(1)?,
        version: r.get(2)?,
        name_key: r.get(3)?,
        body_json: r.get(4)?,
        sha256: r.get(5)?,
        by: r.get(6)?,
        at: r.get(7)?,
    })
}

const CU_PROPOSAL_SELECT: &str =
    "SELECT id, seat, body_json, sha256, at_ms, at FROM custom_cell_proposals";

fn cu_proposal_from(r: &Row<'_>) -> rusqlite::Result<ProposalRow> {
    Ok(ProposalRow {
        id: r.get(0)?,
        seat: r.get(1)?,
        body_json: r.get(2)?,
        sha256: r.get(3)?,
        at_ms: r.get(4)?,
        at: r.get(5)?,
    })
}

const CU_MARK_SELECT: &str = "SELECT id, proposal, kind, cell, by, at FROM proposal_marks";

fn cu_mark_from(r: &Row<'_>) -> rusqlite::Result<ProposalMarkRow> {
    Ok(ProposalMarkRow {
        id: r.get(0)?,
        proposal: r.get(1)?,
        kind: r.get(2)?,
        cell: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
    })
}

const CU_GUARD_SELECT: &str =
    "SELECT step, item, cell, version, classes, done, by, at FROM guard_answers";

fn cu_guard_from(r: &Row<'_>) -> rusqlite::Result<GuardAnswerRow> {
    Ok(GuardAnswerRow {
        step: r.get(0)?,
        item: r.get(1)?,
        cell: r.get(2)?,
        version: r.get(3)?,
        classes: r.get(4)?,
        done: r.get(5)?,
        by: r.get(6)?,
        at: r.get(7)?,
    })
}

const CU_REFUSAL_SELECT: &str = "SELECT id, seat, item, cell, tool, classes, reason, minute, \
                                 times, at FROM tool_refusals";

fn cu_refusal_from(r: &Row<'_>) -> rusqlite::Result<RefusalRow> {
    Ok(RefusalRow {
        id: r.get(0)?,
        seat: r.get(1)?,
        item: r.get(2)?,
        cell: r.get(3)?,
        tool: r.get(4)?,
        classes: r.get(5)?,
        reason: r.get(6)?,
        minute: r.get(7)?,
        times: r.get(8)?,
        at: r.get(9)?,
    })
}

const CU_REPORT_SELECT: &str = "SELECT id, step, item, cell, version, result, said, seat, done, \
                                at FROM cell_reports";

fn cu_report_from(r: &Row<'_>) -> rusqlite::Result<CellReportRow> {
    Ok(CellReportRow {
        id: r.get(0)?,
        step: r.get(1)?,
        item: r.get(2)?,
        cell: r.get(3)?,
        version: r.get(4)?,
        result: r.get(5)?,
        said: r.get(6)?,
        seat: r.get(7)?,
        done: r.get(8)?,
        at: r.get(9)?,
    })
}

pub(super) fn last_report_in(
    c: &Connection,
    step: &str,
) -> rusqlite::Result<Option<CellReportRow>> {
    c.query_row(
        &format!("{CU_REPORT_SELECT} WHERE step = ?1 ORDER BY rowid DESC LIMIT 1"),
        params![step],
        cu_report_from,
    )
    .optional()
}

fn not_ok_in(c: &Connection, step: &str) -> rusqlite::Result<i64> {
    c.query_row(
        "SELECT COUNT(*) FROM cell_reports WHERE step = ?1 AND result = 'not_ok'",
        params![step],
        |r| r.get(0),
    )
}

fn insert_report(tx: &Transaction<'_>, r: &CellReportRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO cell_reports (id, step, item, cell, version, result, said, seat, done, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![r.id, r.step, r.item, r.cell, r.version, r.result, r.said, r.seat, r.done, r.at],
    )
}

/// A refusal kept as `{code, message}` with its status (`keep`: given again under the key).
pub(super) fn said(status: u16, code: &str, message: &str, keep: bool) -> FlowRefused {
    FlowRefused::Answer {
        status,
        body: json!({ "code": code, "message": message }).to_string(),
        keep,
    }
}

pub(super) fn latest_in(c: &Connection, cell: &str) -> rusqlite::Result<Option<CustomVersionRow>> {
    c.query_row(
        &format!("{CU_VERSION_SELECT} WHERE cell = ?1 ORDER BY version DESC LIMIT 1"),
        params![cell],
        cu_version_from,
    )
    .optional()
}

/// Whether another cell's latest version has this name (as compared).
fn name_taken_in(
    c: &Connection,
    name_key: &str,
    other_than: Option<&str>,
) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM custom_cell_versions v
                       WHERE v.name_key = ?1 AND v.cell IS NOT ?2
                         AND v.version = (SELECT MAX(w.version) FROM custom_cell_versions w
                                          WHERE w.cell = v.cell))",
        params![name_key, other_than],
        |r| r.get(0),
    )
}

fn insert_version_in(tx: &Transaction<'_>, v: &CustomVersionRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO custom_cell_versions (id, cell, version, name_key, body_json, sha256, by, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            v.id,
            v.cell,
            v.version,
            v.name_key,
            v.body_json,
            v.sha256,
            v.by,
            v.at
        ],
    )
}

/// A version's row: (cell, version), its name as compared, its body, who and when.
fn version_of(
    at: (&str, i64),
    name_key: &str,
    body_json: &str,
    by: &str,
    when: &str,
) -> CustomVersionRow {
    CustomVersionRow {
        id: custom_version_id(at.0, at.1),
        cell: at.0.to_owned(),
        version: at.1,
        name_key: name_key.to_owned(),
        sha256: sha256_hex(body_json),
        body_json: body_json.to_owned(),
        by: by.to_owned(),
        at: when.to_owned(),
    }
}

/// Version 1 of a new cell ([`Row8::Custom`]).
pub fn first_version(
    cell: &str,
    name_key: &str,
    body_json: &str,
    by: &str,
    at: &str,
) -> CustomVersionRow {
    version_of((cell, 1), name_key, body_json, by, at)
}

/// The cell `v` is version 1 of, and that version.
pub(super) fn insert_new_in(tx: &Transaction<'_>, v: &CustomVersionRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO custom_cells (id, by, at) VALUES (?1, ?2, ?3)",
        params![v.cell, v.by, v.at],
    )?;
    insert_version_in(tx, v)
}

/// Each cell's latest version, in the order written.
pub(super) fn latest_all_in(c: &Connection) -> rusqlite::Result<Vec<CustomVersionRow>> {
    let mut st = c.prepare(
        "SELECT v.id, v.cell, v.version, v.name_key, v.body_json, v.sha256, v.by, v.at
         FROM custom_cell_versions v
         WHERE v.version = (SELECT MAX(w.version) FROM custom_cell_versions w
                            WHERE w.cell = v.cell)
         ORDER BY v.rowid",
    )?;
    let rows = st.query_map([], cu_version_from)?;
    rows.collect()
}

fn name_taken() -> FlowRefused {
    said(400, "name_taken", "another cell has this name", false)
}

/// Why a proposal may not be taken: not there, handled already, or not the body the page showed.
fn proposal_refusal_in(c: &Connection, f: &FromProposal) -> rusqlite::Result<Option<FlowRefused>> {
    let kept: Option<String> = c
        .query_row(
            "SELECT sha256 FROM custom_cell_proposals WHERE id = ?1",
            params![f.proposal],
            |r| r.get(0),
        )
        .optional()?;
    let Some(kept) = kept else {
        return Ok(Some(said(404, "not_found", "no such proposal", false)));
    };
    let handled: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM proposal_marks WHERE proposal = ?1)",
        params![f.proposal],
        |r| r.get(0),
    )?;
    if handled {
        return Ok(Some(said(
            409,
            "proposal_handled",
            "this proposal was handled already",
            true,
        )));
    }
    if kept != f.sha256 {
        return Ok(Some(said(
            409,
            "proposal_changed",
            "the proposal is not the one the page showed",
            false,
        )));
    }
    Ok(None)
}

/// A step into a custom cell (FLOW 2.4 §1): the version of the person's cell it entered at, its
/// latest now, written in the step's own transaction ([`move_in`]). A step into any other cell,
/// or into a custom cell naming no cell there is, writes nothing (the gate then refuses, R25).
/// `false`: the step's words are another version's ([`StepWrite::own`]: the person changed the
/// cell after they were read); nothing is written (afb95 2.4.4 碼 L1).
pub(super) fn step_custom_in(tx: &Transaction<'_>, w: &StepWrite) -> Result<bool> {
    let s = &w.step;
    let Some(v) = version_in(tx, &s.ruleset, Some(s.ruleset_version))? else {
        return Ok(true);
    };
    let Some(cells) = cells_of_json(&v.cells_json) else {
        return Ok(true);
    };
    let Some(id) = custom_id_of(&cells, &s.to_cell) else {
        return Ok(true);
    };
    let Some(latest) = latest_in(tx, id)? else {
        return Ok(true);
    };
    if w.own.as_ref().is_some_and(|own| *own != latest.id) {
        return Ok(false);
    }
    tx.execute(
        "INSERT INTO step_customs (step, cell, version) VALUES (?1, ?2, ?3)",
        params![s.id, id, latest.version],
    )?;
    Ok(true)
}

/// An item's verdict tickets, the latest first.
pub(super) const ACCEPTED_SQL: &str =
    "SELECT body FROM tickets WHERE item = ?1 AND kind = 'verdict' ORDER BY rowid DESC";

/// Whether the person accepted the task (its latest 驗收 verdict, not a 你審 cell's, is `ok`).
fn accepted_in(c: &Connection, item: &str) -> rusqlite::Result<bool> {
    let mut st = c.prepare(ACCEPTED_SQL)?;
    let bodies = st.query_map(params![item], |r| r.get::<_, String>(0))?;
    for b in bodies {
        let v: Value = serde_json::from_str(&b?).unwrap_or(Value::Null);
        if v.get("cell").is_some() {
            continue;
        }
        return Ok(v.get("verdict").and_then(Value::as_str) == Some("ok"));
    }
    Ok(false)
}

/// The tasks a seat is named on that are not accepted: those going on
/// ([`FlowDb::seat_tasks_open`]), and those put aside.
pub(super) fn tasks_named_in(
    c: &Connection,
    seat: &str,
) -> rusqlite::Result<(Vec<String>, Vec<String>)> {
    let mut named: Vec<String> = {
        let mut st = c.prepare(
            "SELECT DISTINCT r.item FROM item_roles r
             WHERE r.seat = ?1 AND r.active = 1
               AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                              WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
             ORDER BY r.item",
        )?;
        let rows = st.query_map(params![seat], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    // 2.4.6: one missed here is one the gate lets its seat past
    named.extend(testers::tested_by_in(c, seat)?);
    named.sort_unstable();
    named.dedup();
    let (mut open, mut aside) = (Vec::new(), Vec::new());
    for item in named {
        if accepted_in(c, &item)? {
            continue;
        }
        if aside_in(c, &item)? {
            aside.push(item);
        } else {
            open.push(item);
        }
    }
    Ok((open, aside))
}

/// The cell and version a step entered at ([`FlowDb::step_custom`]).
pub(super) fn step_version_in(
    c: &Connection,
    step: &str,
) -> rusqlite::Result<Option<(String, i64)>> {
    c.query_row(
        "SELECT cell, version FROM step_customs WHERE step = ?1",
        params![step],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// One version of a cell.
pub(super) fn one_version_in(
    c: &Connection,
    cell: &str,
    version: i64,
) -> rusqlite::Result<Option<CustomVersionRow>> {
    c.query_row(
        &format!("{CU_VERSION_SELECT} WHERE cell = ?1 AND version = ?2"),
        params![cell, version],
        cu_version_from,
    )
    .optional()
}

/// The yes on the 問你 a step entered ([`FlowDb::guard_answer`]).
pub(super) fn answer_in(c: &Connection, step: &str) -> rusqlite::Result<Option<GuardAnswerRow>> {
    c.query_row(
        &format!("{CU_GUARD_SELECT} WHERE step = ?1"),
        params![step],
        cu_guard_from,
    )
    .optional()
}

impl FlowDb {
    // ---- FLOW 2.4: the person's own cells (version V_CUSTOM) ----

    /// Make a custom cell and its version 1 (做法 r4 §1), in one IMMEDIATE transaction: a name
    /// another cell's latest version has is 400 `name_taken`; a proposal taken is checked and
    /// marked `accepted` with the cell in the same transaction (afb95 r3 L4).
    pub fn custom_create(
        &self,
        n: NewCustom,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&CustomVersionRow) -> String + Send + 'static,
    ) -> Result<Wrote<CustomVersionRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if name_taken_in(&tx, &n.name_key, None)? {
                return refused(tx, &key, keep, name_taken());
            }
            if let Some(f) = &n.from {
                if let Some(why) = proposal_refusal_in(&tx, f)? {
                    return refused(tx, &key, keep, why);
                }
            }
            let row = first_version(&n.cell, &n.name_key, &n.body_json, &n.by, &key.at);
            insert_new_in(&tx, &row)?;
            if let Some(f) = &n.from {
                tx.execute(
                    "INSERT INTO proposal_marks (id, proposal, kind, cell, by, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        format!("{}:{PROPOSAL_ACCEPTED}", f.proposal),
                        f.proposal,
                        PROPOSAL_ACCEPTED,
                        n.cell,
                        n.by,
                        key.at
                    ],
                )?;
            }
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// A custom cell's next version on `base_version`, read and numbered in one IMMEDIATE
    /// transaction (18992 2.1 L1): not the latest is 409 `revision_mismatch` with the latest.
    pub fn custom_edit(
        &self,
        e: CustomEdit,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&CustomVersionRow) -> String + Send + 'static,
    ) -> Result<Wrote<CustomVersionRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(latest) = latest_in(&tx, &e.cell)? else {
                return refused(
                    tx,
                    &key,
                    keep,
                    said(404, "not_found", "no such cell", false),
                );
            };
            if latest.version != e.base_version {
                let body = json!({
                    "code": "revision_mismatch",
                    "message": "the cell has a later version",
                    "latest": latest.version,
                });
                let why = FlowRefused::Answer {
                    status: 409,
                    body: body.to_string(),
                    keep: false,
                };
                return refused(tx, &key, keep, why);
            }
            if name_taken_in(&tx, &e.name_key, Some(&e.cell))? {
                return refused(tx, &key, keep, name_taken());
            }
            let v = latest.version + 1;
            let row = version_of((&e.cell, v), &e.name_key, &e.body_json, &e.by, &key.at);
            insert_version_in(&tx, &row)?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Every custom cell's latest version, oldest cell first.
    pub fn custom_latest(&self) -> Result<Vec<CustomVersionRow>> {
        let c = self.read()?;
        Ok(latest_all_in(&c)?)
    }

    /// A custom cell's `version`, or its latest when none.
    pub fn custom_version(
        &self,
        cell: &str,
        version: Option<i64>,
    ) -> Result<Option<CustomVersionRow>> {
        let c = self.read()?;
        Ok(match version {
            None => latest_in(&c, cell)?,
            Some(v) => one_version_in(&c, cell, v)?,
        })
    }

    /// Every version of a custom cell, the first first.
    pub fn custom_versions(&self, cell: &str) -> Result<Vec<CustomVersionRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{CU_VERSION_SELECT} WHERE cell = ?1 ORDER BY version"
        ))?;
        let rows = st.query_map(params![cell], cu_version_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---- an AI seat's proposals (做法 r4 §1; aeb5c r1 L3, afb95 r3 L4) ----

    /// Keep a proposal of a seat's, in one IMMEDIATE transaction: `limits.open_max` not handled
    /// already is 429 `too_many_proposals`, its last within `limits.gap_ms` 429
    /// `proposal_too_soon` (from the rows' `at_ms`: no timer).
    pub fn custom_propose(
        &self,
        p: ProposalRow,
        limits: ProposalLimits,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ProposalRow) -> String + Send + 'static,
    ) -> Result<Wrote<ProposalRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let open: i64 = tx.query_row(
                "SELECT COUNT(*) FROM custom_cell_proposals p
                 WHERE p.seat = ?1
                   AND NOT EXISTS (SELECT 1 FROM proposal_marks m WHERE m.proposal = p.id)",
                params![p.seat],
                |r| r.get(0),
            )?;
            if open >= limits.open_max {
                let why = said(
                    429,
                    "too_many_proposals",
                    "the person has not handled them",
                    false,
                );
                return refused(tx, &key, keep, why);
            }
            let last: Option<i64> = tx.query_row(
                "SELECT MAX(at_ms) FROM custom_cell_proposals WHERE seat = ?1",
                params![p.seat],
                |r| r.get(0),
            )?;
            if last.is_some_and(|l| p.at_ms.saturating_sub(l) < limits.gap_ms) {
                let why = said(429, "proposal_too_soon", "one proposal a minute", false);
                return refused(tx, &key, keep, why);
            }
            tx.execute(
                "INSERT INTO custom_cell_proposals (id, seat, body_json, sha256, at_ms, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![p.id, p.seat, p.body_json, p.sha256, p.at_ms, p.at],
            )?;
            keep_in(&tx, &key, &answer(&p))?;
            tx.commit()?;
            Ok(Wrote::New(p))
        })
    }

    /// The person turns a proposal down: marked `declined`, once.
    pub fn proposal_decline(
        &self,
        proposal: String,
        by: String,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ProposalMarkRow) -> String + Send + 'static,
    ) -> Result<Wrote<ProposalMarkRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let there: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM custom_cell_proposals WHERE id = ?1)",
                params![proposal],
                |r| r.get(0),
            )?;
            if !there {
                return refused(
                    tx,
                    &key,
                    keep,
                    said(404, "not_found", "no such proposal", false),
                );
            }
            let handled: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM proposal_marks WHERE proposal = ?1)",
                params![proposal],
                |r| r.get(0),
            )?;
            if handled {
                let why = said(
                    409,
                    "proposal_handled",
                    "this proposal was handled already",
                    true,
                );
                return refused(tx, &key, keep, why);
            }
            let row = ProposalMarkRow {
                id: format!("{proposal}:{PROPOSAL_DECLINED}"),
                proposal,
                kind: PROPOSAL_DECLINED.to_owned(),
                cell: None,
                by,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO proposal_marks (id, proposal, kind, cell, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![row.id, row.proposal, row.kind, row.cell, row.by, row.at],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// A proposal and what the person did with it (none: not handled).
    pub fn custom_proposal(
        &self,
        id: &str,
    ) -> Result<Option<(ProposalRow, Option<ProposalMarkRow>)>> {
        let c = self.read()?;
        let p = c
            .query_row(
                &format!("{CU_PROPOSAL_SELECT} WHERE id = ?1"),
                params![id],
                cu_proposal_from,
            )
            .optional()?;
        let Some(p) = p else {
            return Ok(None);
        };
        let m = c
            .query_row(
                &format!("{CU_MARK_SELECT} WHERE proposal = ?1"),
                params![id],
                cu_mark_from,
            )
            .optional()?;
        Ok(Some((p, m)))
    }

    /// The proposals the person has not handled, oldest first.
    pub fn proposals_open(&self) -> Result<Vec<ProposalRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{CU_PROPOSAL_SELECT} p WHERE NOT EXISTS \
             (SELECT 1 FROM proposal_marks m WHERE m.proposal = p.id) ORDER BY p.rowid"
        ))?;
        let rows = st.query_map([], cu_proposal_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---- the gate's rows (做法 r4 §3) ----

    /// The custom cell and version a step entered at (none: not a step into a custom cell).
    pub fn step_custom(&self, step: &str) -> Result<Option<(String, i64)>> {
        let c = self.read()?;
        Ok(step_version_in(&c, step)?)
    }

    /// The person's yes on the 問你 the step `step` entered (none: not answered).
    pub fn guard_answer(&self, step: &str) -> Result<Option<GuardAnswerRow>> {
        let c = self.read()?;
        Ok(answer_in(&c, step)?)
    }

    /// The page's yes on the 問你 a task stands at (afb95 r3 L3: only the page's act calls this),
    /// in one IMMEDIATE transaction: the task's last step is still `guard_step`, that step's cell
    /// is an 問你 guarding the custom cell right after it ([`guarded_at`]); the answer keeps that
    /// cell's latest version and classes and the task's latest done, and the step into the custom
    /// cell is written with it ([`move_in`], which keeps the same version in `step_customs`).
    pub fn guard_pass(
        &self,
        g: GuardPass,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&GuardPassed) -> String + Send + 'static,
    ) -> Result<Wrote<GuardPassed>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if aside_in(&tx, &g.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDeferred);
            }
            if last_step_in(&tx, &g.item)?.as_deref() != Some(g.guard_step.as_str()) {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            let Some(at) = step_in(&tx, &g.guard_step)? else {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            };
            // 2.4.6 做法 r11: its turn comes with a step of its own, asked about anew
            if let Some(why) = testers::waits_here_in(&tx, &g.item, &g.guard_step)? {
                return refused(tx, &key, keep, why);
            }
            let cells = version_in(&tx, &at.ruleset, Some(at.ruleset_version))?
                .and_then(|v| cells_of_json(&v.cells_json));
            let Some(cells) = cells else {
                let why = said(
                    503,
                    "dev_flow_unavailable",
                    "the rulebook does not read",
                    false,
                );
                return refused(tx, &key, keep, why);
            };
            let i = cells.iter().position(|c| c.key == at.to_cell);
            let Some((target, id)) = i.and_then(|i| guarded_at(&cells, i)) else {
                let why = said(
                    409,
                    "not_a_guard",
                    "the task is not at a guarding ask",
                    false,
                );
                return refused(tx, &key, keep, why);
            };
            let (target, id) = (target.to_owned(), id.to_owned());
            let Some(v) = latest_in(&tx, &id)? else {
                let why = said(
                    409,
                    "custom_cell_unknown",
                    "the guarded cell is not there",
                    false,
                );
                return refused(tx, &key, keep, why);
            };
            let Some(worker) = testers::cell_worker_in(&tx, &g.item, &id, v.version)? else {
                let why = said(
                    503,
                    "dev_flow_unavailable",
                    "the guarded cell does not read",
                    false,
                );
                return refused(tx, &key, keep, why);
            };
            // afb95 L1: a yes is always for a seat; one kept with none is from before version 27
            let Some(seat) = worker.seat else {
                return refused(tx, &key, keep, testers::nobody_works(worker.works));
            };
            let read = (seat.clone(), v.version);
            if g.checked.as_ref().is_some_and(|c| *c != read) {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            // afb95 2.4.6 2 N2: why there is no room, not that the step moved
            let room = testers::room_in(&tx, &g.item, &cells, &target)?;
            if let Some(why) = room.refused() {
                return refused(tx, &key, keep, why);
            }
            let row = GuardAnswerRow {
                step: g.guard_step.clone(),
                item: g.item.clone(),
                cell: id,
                version: v.version,
                classes: classes_of(&v.body_json),
                done: latest_done_in(&tx, &g.item)?.map(|d| d.id),
                by: g.by,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO guard_answers (step, item, cell, version, classes, done, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    row.step,
                    row.item,
                    row.cell,
                    row.version,
                    row.classes,
                    row.done,
                    row.by,
                    row.at
                ],
            )?;
            // 2.4.6 §1: whom this yes is for; the gate and the report hold the seat to it
            tx.execute(
                "INSERT INTO guard_seats (step, seat, at) VALUES (?1, ?2, ?3)",
                params![row.step, seat, row.at],
            )?;
            let step = StepRow {
                id: g.step_id,
                item: g.item,
                from_cell: at.to_cell,
                to_cell: target,
                ruleset: at.ruleset,
                ruleset_version: at.ruleset_version,
                ticket: None,
                prompt: cell_words(&v.body_json),
                at: key.at.clone(),
            };
            let w = StepWrite {
                after: Some(g.guard_step),
                step,
                close: g.close,
                open: g.open,
                lang: None,
                own: Some(v.id.clone()),
                backfill: None,
                gate: None,
                tested: None,
                over: Vec::new(),
            };
            if !move_in(&tx, &w)? {
                // nothing kept: the transaction is dropped
                return Ok(Wrote::Refused(FlowRefused::StepMoved));
            }
            let done = GuardPassed {
                answer: row,
                step: w.step,
            };
            keep_in(&tx, &key, &answer(&done))?;
            tx.commit()?;
            Ok(Wrote::New(done))
        })
    }

    // ---- 2.4.4: what the writer says of the cell it works ----

    /// Keep a report (2.4.4 §3), in one IMMEDIATE transaction: the task not put aside, its last
    /// step still the report's, the seat still the one that works the cell (403
    /// `not_the_step_seat`) and the one the person's yes was for (409 `ask_again`, 2.4.6), the done
    /// compared still its latest (409 `work_changed`); a `not_ok` past `not_ok_max` of the step is
    /// 429 `too_many_reports` (a tester's is held by [`testers::report_refused_in`] instead). The
    /// done each report is about is kept with it (`report_dones`). The wait, or the step, of
    /// an `ok` is written with it; the step not written, nothing is ([`FlowRefused::StepMoved`]).
    /// An `ok` said again of the same done while the one before it waits for its move adds no
    /// row: that row, and the move tried again.
    pub fn cell_report(
        &self,
        r: CellReport,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&Reported) -> String + Send + 'static,
    ) -> Result<Wrote<Reported>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if aside_in(&tx, &r.row.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDeferred);
            }
            if last_step_in(&tx, &r.row.item)?.as_deref() != Some(r.row.step.as_str()) {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            // who works it may have been changed since the act read it (afb95 2.4.4 碼 N1)
            let worker = testers::cell_worker_in(&tx, &r.row.item, &r.row.cell, r.row.version)?;
            let Some(worker) = worker.filter(|w| w.seat.as_ref() == Some(&r.row.seat)) else {
                let why = said(
                    403,
                    "not_the_step_seat",
                    "only the seat that works this cell reports it",
                    false,
                );
                return refused(tx, &key, keep, why);
            };
            if !testers::yes_is_to_in(&tx, &r.row.item, &r.row.step, &worker)? {
                let why = said(
                    409,
                    "ask_again",
                    "the person said yes to another seat; the person is asked again first",
                    false,
                );
                return refused(tx, &key, keep, why);
            }
            if r.row.done.is_some() && latest_done_in(&tx, &r.row.item)?.map(|d| d.id) != r.row.done
            {
                let why = said(
                    409,
                    "work_changed",
                    "a done was filed after the work was compared; report again",
                    false,
                );
                return refused(tx, &key, keep, why);
            }
            let ok = r.row.result == REPORT_OK;
            let about = latest_done_in(&tx, &r.row.item)?.map(|d| d.id);
            let tester = worker.works == testers::Works::Tester;
            if tester {
                let why = testers::report_refused_in(&tx, &r.row, about.as_deref())?;
                if let Some(why) = why {
                    return refused(tx, &key, keep, why);
                }
            }
            if let Some(why) = testers::waits_here_in(&tx, &r.row.item, &r.row.step)? {
                return refused(tx, &key, keep, why);
            }
            if !tester && !ok && not_ok_in(&tx, &r.row.step)? >= r.not_ok_max {
                let why = said(
                    429,
                    "too_many_reports",
                    "this step has as many not_ok as it takes; the person sees them",
                    false,
                );
                return refused(tx, &key, keep, why);
            }
            let before = last_report_in(&tx, &r.row.step)?
                .filter(|b| ok && b.result == REPORT_OK && b.done == r.row.done);
            let row = match before {
                Some(b) => b,
                None => {
                    insert_report(&tx, &r.row)?;
                    if let Some(done) = &about {
                        tx.execute(
                            "INSERT INTO report_dones (report, done) VALUES (?1, ?2)",
                            params![r.row.id, done],
                        )?;
                    }
                    if let Some(run) = &r.run {
                        receipts::report_run_in(&tx, &r.row.id, run, &r.row.at)?;
                    }
                    r.row
                }
            };
            if let Some(w) = &r.wait {
                put_wait_in(&tx, w)?;
            }
            let mut moved = false;
            if let Some(w) = &r.step {
                if !move_in(&tx, w)? {
                    return refused(tx, &key, keep, FlowRefused::StepMoved);
                }
                moved = last_step_in(&tx, &row.item)?.as_ref() == Some(&w.step.id);
            }
            let reported = Reported { row, moved };
            keep_in(&tx, &key, &answer(&reported))?;
            tx.commit()?;
            Ok(Wrote::New(reported))
        })
    }

    /// The reports of the cell a step entered, oldest first.
    pub fn cell_reports(&self, step: &str) -> Result<Vec<CellReportRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{CU_REPORT_SELECT} WHERE step = ?1 ORDER BY rowid"
        ))?;
        let rows = st.query_map(params![step], cu_report_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The last report of the cell a step entered (none: not said yet).
    pub fn last_report(&self, step: &str) -> Result<Option<CellReportRow>> {
        let c = self.read()?;
        Ok(last_report_in(&c, step)?)
    }

    /// A refusal of the gate (afb95 r4 N1): the row of this seat, tool, reason and minute counts
    /// up by one, or is written with `times` 1. `true`: a new row (its event is told once).
    pub fn refusal_put(&self, r: RefusalRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let n = tx.execute(
                "UPDATE tool_refusals SET times = times + 1
                 WHERE seat = ?1 AND tool = ?2 AND reason = ?3 AND minute = ?4",
                params![r.seat, r.tool, r.reason, r.minute],
            )?;
            if n == 0 {
                tx.execute(
                    "INSERT INTO tool_refusals (id, seat, item, cell, tool, classes, reason,
                                                minute, times, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9)",
                    params![
                        r.id, r.seat, r.item, r.cell, r.tool, r.classes, r.reason, r.minute, r.at
                    ],
                )?;
            }
            tx.commit()?;
            Ok(n == 0)
        })
    }

    /// The refusals of a task's seats while it was theirs, oldest first (the page sums `times`).
    pub fn refusals_of(&self, item: &str) -> Result<Vec<RefusalRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{CU_REFUSAL_SELECT} WHERE item = ?1 ORDER BY rowid"
        ))?;
        let rows = st.query_map(params![item], cu_refusal_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The tasks a seat is named on now, to write, to review or to test, that have not ended (做法
    /// r4 §3, aeb5c r1 M3: by the naming, never by a running time span): not accepted (its latest
    /// 驗收 is not `ok`) and not put aside, itself or above it. Read in one transaction.
    pub fn seat_tasks_open(&self, seat: &str) -> Result<Vec<String>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        Ok(tasks_named_in(&tx, seat)?.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private(p: &Path) -> io::Result<()> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map(|_| ())
    }

    fn open(d: &tempfile::TempDir) -> FlowDb {
        match FlowDb::open(&d.path().join(FLOW_FILE), &private) {
            Ok(db) => db,
            Err(e) => panic!("open: {e}"),
        }
    }

    fn key(k: &str) -> ReqKey {
        ReqKey {
            who: "page:1".into(),
            req_key: k.into(),
            body_sha: format!("sha-{k}"),
            at: "2026-12-12T09:00:00.000Z".into(),
        }
    }

    fn no_keep(_: &FlowRefused) -> Option<String> {
        None
    }

    fn code(w: &Wrote<impl std::fmt::Debug>) -> String {
        match w {
            Wrote::Refused(FlowRefused::Answer { body, .. }) => {
                let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                v["code"].as_str().unwrap_or("").to_owned()
            }
            Wrote::Refused(other) => format!("{other:?}"),
            Wrote::New(_) => "new".into(),
            other => format!("{other:?}"),
        }
    }

    fn new_cell(cell: &str, name: &str, body: &str) -> NewCustom {
        NewCustom {
            cell: cell.into(),
            name_key: name.into(),
            body_json: body.into(),
            by: "page:1".into(),
            from: None,
        }
    }

    const BODY: &str = r#"{"name":"SSL","todo":"check","actions":["outbound"]}"#;

    // DCU-S2 (2.4 §1-§2; 18992 2.1 L1) a cell's versions are numbered in the write's own
    // transaction: two edits on one base give one version and one revision_mismatch; a name
    // another cell's latest version has is taken, its own is not
    #[test]
    fn custom_versions_are_numbered_once_and_names_are_kept_apart() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        let w = db
            .custom_create(new_cell("cc_a", "ssl", BODY), key("k1"), no_keep, |_| {
                "1".into()
            })
            .expect("create");
        assert_eq!(code(&w), "new");
        let w = db
            .custom_create(new_cell("cc_b", "ssl", BODY), key("k2"), no_keep, |_| {
                "2".into()
            })
            .expect("create");
        assert_eq!(code(&w), "name_taken", "reason: name_twice");
        let edit = |name: &str| CustomEdit {
            cell: "cc_a".into(),
            base_version: 1,
            name_key: name.into(),
            body_json: BODY.into(),
            by: "page:1".into(),
        };
        let w = db
            .custom_edit(edit("ssl"), key("e1"), no_keep, |_| "e".into())
            .expect("edit");
        assert_eq!(code(&w), "new", "reason: own_name_refused");
        let w = db
            .custom_edit(edit("ssl two"), key("e2"), no_keep, |_| "e".into())
            .expect("edit");
        assert_eq!(code(&w), "revision_mismatch", "reason: base_not_checked");
        let all = db.custom_versions("cc_a").expect("versions");
        assert_eq!(
            all.iter().map(|v| v.version).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(
            all[1].sha256,
            sha256_hex(BODY),
            "reason: sha_not_of_the_bytes"
        );
        assert_eq!(db.custom_latest().expect("latest").len(), 1);
    }

    // DCU-S3 (2.4 §1; aeb5c r1 L3, afb95 r3 L4) five open proposals a seat at most, one a
    // minute; a proposal is taken only with the SHA-256 it has and only once
    #[test]
    fn proposals_are_limited_and_taken_once_as_shown() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        let limits = ProposalLimits {
            open_max: 5,
            gap_ms: MINUTE_MS,
        };
        let p = |n: i64| ProposalRow {
            id: format!("pr_{n}"),
            seat: "seat_a".into(),
            body_json: BODY.into(),
            sha256: sha256_hex(BODY),
            at_ms: n * MINUTE_MS,
            at: "t".into(),
        };
        for n in 1..=5 {
            let w = db
                .custom_propose(p(n), limits, key(&format!("p{n}")), no_keep, |_| "p".into())
                .expect("propose");
            assert_eq!(code(&w), "new", "reason: proposal_{n}_refused");
        }
        let w = db
            .custom_propose(p(6), limits, key("p6"), no_keep, |_| "p".into())
            .expect("propose");
        assert_eq!(code(&w), "too_many_proposals");
        let w = db
            .proposal_decline("pr_1".into(), "page:1".into(), key("d1"), no_keep, |_| {
                "d".into()
            })
            .expect("decline");
        assert_eq!(code(&w), "new");
        let mut soon = p(7);
        soon.at_ms = 5 * MINUTE_MS + 10;
        let w = db
            .custom_propose(soon, limits, key("p7"), no_keep, |_| "p".into())
            .expect("propose");
        assert_eq!(code(&w), "proposal_too_soon", "reason: minute_not_kept");
        let mut taken = new_cell("cc_p", "from ai", BODY);
        taken.from = Some(FromProposal {
            proposal: "pr_2".into(),
            sha256: "other".into(),
        });
        let w = db
            .custom_create(taken.clone(), key("c1"), no_keep, |_| "c".into())
            .expect("create");
        assert_eq!(code(&w), "proposal_changed", "reason: sha_not_compared");
        taken.from = Some(FromProposal {
            proposal: "pr_2".into(),
            sha256: sha256_hex(BODY),
        });
        let w = db
            .custom_create(taken.clone(), key("c2"), no_keep, |_| "c".into())
            .expect("create");
        assert_eq!(code(&w), "new");
        taken.cell = "cc_q".into();
        taken.name_key = "again".into();
        let w = db
            .custom_create(taken, key("c3"), no_keep, |_| "c".into())
            .expect("create");
        assert_eq!(code(&w), "proposal_handled", "reason: taken_twice");
        let open = db.proposals_open().expect("open");
        assert_eq!(open.len(), 3, "reason: handled_listed_as_open");
    }

    // DCU-S4 (2.4 §3; afb95 r4 N1, 18992 r1 N1) refusals of a seat, tool and reason in one minute
    // are one row that counts; another minute is a new row and the old one stays as it was
    #[test]
    fn refusals_in_a_minute_are_one_row_that_counts() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        let r = |minute: i64| RefusalRow {
            id: refusal_id("seat_a", "site_push", "action_not_declared", minute),
            seat: "seat_a".into(),
            item: Some("i1".into()),
            cell: Some("ssl".into()),
            tool: "site_push".into(),
            classes: "[\"push\"]".into(),
            reason: "action_not_declared".into(),
            minute,
            times: 1,
            at: "t".into(),
        };
        assert!(db.refusal_put(r(7)).expect("put"), "reason: first_not_new");
        assert!(
            !db.refusal_put(r(7)).expect("put"),
            "reason: second_new_row"
        );
        assert!(!db.refusal_put(r(7)).expect("put"));
        assert!(
            db.refusal_put(r(8)).expect("put"),
            "reason: next_minute_merged"
        );
        let rows = db.refusals_of("i1").expect("rows");
        let times: Vec<i64> = rows.iter().map(|x| x.times).collect();
        assert_eq!(times, vec![3, 1], "reason: not_counted");
        let c = Connection::open(d.path().join(FLOW_FILE)).expect("raw");
        let up = c.execute("UPDATE tool_refusals SET times = times + 2", []);
        assert!(up.is_err(), "reason: count_jumps");
        let up = c.execute("UPDATE tool_refusals SET reason = 'x'", []);
        assert!(up.is_err(), "reason: row_changed");
        let del = c.execute("DELETE FROM tool_refusals", []);
        assert!(del.is_err(), "reason: row_deleted");
    }
}
