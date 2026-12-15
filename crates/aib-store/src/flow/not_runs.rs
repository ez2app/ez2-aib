//! FLOW 2.4.6 這次不跑 and the five results of a cell, in the file (version [`V_TESTERS`]; 做法 r9
//! §5, §6). The person alone says a tester's cell is not run: of one done (`cell_not_runs`), or
//! before there is one (`cell_not_run_plans`, for the first filed after). Only added to; nothing
//! of it is a yes for a tool.
//!
//! [`FlowDb::cell_results`] is the one answer to what came of each of the person's own cells: the
//! page, the reviewers' reading and the person's own try all read it, so none of them takes
//! 「沒跑」 or 「AI 說的」 for passed.

use super::custom::{custom_id_of, latest_in, CellReportRow, REPORT_OK};
use super::receipts::ReportRun;
use super::testers::{hand_over_in, works_of, Leaves, TesterWait, Works};
use super::*;

/// One of the person's words on a cell not to be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRunRow {
    pub id: String,
    pub item: String,
    /// The cell's key.
    pub cell: String,
    /// The person's cell it was of then: a key is given to another once its cell is taken out.
    pub custom: String,
    pub of: NotRunOf,
    pub why: String,
    pub by: String,
    /// `false`: taken back, the cell is run after all.
    pub on: bool,
    pub at: String,
}

/// Of what a [`NotRunRow`] is said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRunOf {
    /// Of this done, said while the task stood at `step`.
    Done { done: String, step: String },
    /// Before its done: the first one filed after `after` (none: the first of all), while the
    /// person's cell is at `version`.
    Next { after: Option<String>, version: i64 },
}

impl NotRunRow {
    /// The latest done of the task when it was said.
    fn done(&self) -> Option<&String> {
        match &self.of {
            NotRunOf::Done { done, .. } => Some(done),
            NotRunOf::Next { after, .. } => after.as_ref(),
        }
    }
}

/// What the person's word writes: the row and, when the task stands where it is to go on from,
/// the wait it goes on by ([`FlowDb::tester_waits_open`]) and the spans that end there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRunWrite {
    pub row: NotRunRow,
    pub leaves: Leaves,
    pub wait: Option<TesterWait>,
}

/// What came of a cell (§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellCame {
    /// Passed, with a receipt AIB read.
    Receipt,
    /// The AI says so, and no receipt.
    Said,
    Failed,
    NotRun,
    /// Of a done before the latest.
    OldDone,
}

impl CellCame {
    pub fn as_str(self) -> &'static str {
        match self {
            CellCame::Receipt => "receipt",
            CellCame::Said => "said",
            CellCame::Failed => "failed",
            CellCame::NotRun => "not_run",
            CellCame::OldDone => "old_done",
        }
    }

    /// Nothing is left to look at: all but these two are said beside the count of what passed.
    pub fn passed(self) -> bool {
        matches!(self, CellCame::Receipt | CellCame::Said)
    }
}

/// What came of the cell `cell` (its key) of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellResult {
    pub cell: String,
    pub came: CellCame,
    /// The report it rests on (none: not run).
    pub report: Option<CellReportRow>,
    pub run: Option<ReportRun>,
    /// The person's word: why it is not run, or goes on though it failed.
    pub not_run: Option<NotRunRow>,
    /// [`CellCame::OldDone`]: the latest done is of the same commit.
    pub same_head: bool,
    /// [`CellCame::Failed`], from before it was kept which done it was said of.
    pub done_unknown: bool,
}

const RUN_SELECT: &str =
    "SELECT id, item, cell, custom, done, step, why, by, state, at FROM cell_not_runs";
const PLAN_SELECT: &str =
    "SELECT id, item, cell, custom, done, version, why, by, state, at FROM cell_not_run_plans";

fn run_from(r: &Row<'_>) -> rusqlite::Result<NotRunRow> {
    let state: String = r.get(8)?;
    Ok(NotRunRow {
        id: r.get(0)?,
        item: r.get(1)?,
        cell: r.get(2)?,
        custom: r.get(3)?,
        of: NotRunOf::Done {
            done: r.get(4)?,
            step: r.get(5)?,
        },
        why: r.get(6)?,
        by: r.get(7)?,
        on: state == "on",
        at: r.get(9)?,
    })
}

fn plan_from(r: &Row<'_>) -> rusqlite::Result<NotRunRow> {
    let state: String = r.get(8)?;
    Ok(NotRunRow {
        id: r.get(0)?,
        item: r.get(1)?,
        cell: r.get(2)?,
        custom: r.get(3)?,
        of: NotRunOf::Next {
            after: r.get(4)?,
            version: r.get(5)?,
        },
        why: r.get(6)?,
        by: r.get(7)?,
        on: state == "on",
        at: r.get(9)?,
    })
}

/// Whether the cell `key` of `cells` is the person's cell `custom`, not another by that key.
fn is_cell(cells: &[Cell], key: &str, custom: &str) -> bool {
    custom_id_of(cells, key) == Some(custom)
}

/// The last word of each of `cells` of `item` in the table of `select`, of those whose done is
/// `done`.
fn last_words_in(
    c: &Connection,
    cells: &[Cell],
    select: &str,
    from: fn(&Row<'_>) -> rusqlite::Result<NotRunRow>,
    item: &str,
    done: Option<&str>,
) -> rusqlite::Result<Vec<NotRunRow>> {
    let mut st = c.prepare(&format!(
        "{select} WHERE item = ?1 AND done IS ?2 ORDER BY rowid"
    ))?;
    let mut out: Vec<NotRunRow> = Vec::new();
    for row in st.query_map(params![item, done], from)? {
        let row = row?;
        if is_cell(cells, &row.cell, &row.custom) {
            out.retain(|o| o.cell != row.cell);
            out.push(row);
        }
    }
    Ok(out)
}

/// The done of `item` filed before `done`.
fn done_before_in(c: &Connection, item: &str, done: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT id FROM tickets WHERE item = ?1 AND kind = 'done'
           AND rowid < (SELECT rowid FROM tickets WHERE id = ?2) ORDER BY rowid DESC LIMIT 1",
        params![item, done],
        |r| r.get(0),
    )
    .optional()
}

/// Those of `cells` the person said not to run on `item`, of its latest done; `upcoming`: of the
/// one about to be filed. What was said of a done is before what was said ahead of it, and a word
/// ahead is for the one done after it, while the cell is as it was then.
pub(super) fn not_runs_in(
    c: &Connection,
    item: &str,
    cells: &[Cell],
    upcoming: bool,
) -> rusqlite::Result<Vec<NotRunRow>> {
    let latest = latest_done_in(c, item)?.map(|d| d.id);
    let (of, before) = match (upcoming, latest) {
        (true, latest) => (None, latest),
        (false, Some(d)) => {
            let before = done_before_in(c, item, &d)?;
            (Some(d), before)
        }
        (false, None) => return Ok(Vec::new()),
    };
    let mut out = last_words_in(c, cells, PLAN_SELECT, plan_from, item, before.as_deref())?;
    let mut stands = Vec::new();
    for p in &out {
        stands.push(match &p.of {
            NotRunOf::Next { version, .. } => {
                latest_in(c, &p.custom)?.is_some_and(|v| v.version == *version)
            }
            NotRunOf::Done { .. } => true,
        });
    }
    let mut stands = stands.into_iter();
    out.retain(|_| stands.next() == Some(true));
    if let Some(d) = &of {
        for row in last_words_in(c, cells, RUN_SELECT, run_from, item, Some(d))? {
            out.retain(|o| o.cell != row.cell);
            out.push(row);
        }
    }
    out.retain(|o| o.on);
    Ok(out)
}

/// Whether the person said the cell `key` of `cells` is not run on the latest done of `item`.
pub(super) fn left_out_in(
    c: &Connection,
    item: &str,
    cells: &[Cell],
    key: &str,
) -> rusqlite::Result<bool> {
    let words = not_runs_in(c, item, cells, false)?;
    Ok(words.iter().any(|w| w.cell == key))
}

/// Why the person last left each of `cells` out of a done of `item`, whichever that was: its key
/// and the words, in the order of `cells`.
fn last_whys_in(
    c: &Connection,
    item: &str,
    cells: &[Cell],
) -> rusqlite::Result<Vec<(String, String)>> {
    let mut st = c.prepare(
        "SELECT cell, custom, why FROM
           (SELECT cell, custom, why, at, rowid AS n FROM cell_not_runs
              WHERE item = ?1 AND state = 'on'
            UNION ALL
            SELECT cell, custom, why, at, rowid AS n FROM cell_not_run_plans
              WHERE item = ?1 AND state = 'on')
         ORDER BY at DESC, n DESC",
    )?;
    let mut whys: BTreeMap<String, String> = BTreeMap::new();
    let mut rows = st.query([item])?;
    while let Some(r) = rows.next()? {
        let (key, custom): (String, String) = (r.get(0)?, r.get(1)?);
        if is_cell(cells, &key, &custom) && !whys.contains_key(&key) {
            whys.insert(key, r.get(2)?);
        }
    }
    let keys = cells.iter().map(|c| c.key.clone());
    Ok(keys
        .filter_map(|k| whys.remove(&k).map(|why| (k, why)))
        .collect())
}

/// Every report of the person's cell `custom` as the cell `key` of `item`, oldest first, with the
/// done it is about.
fn reports_in(
    c: &Connection,
    item: &str,
    key: &str,
    custom: &str,
) -> rusqlite::Result<Vec<(CellReportRow, Option<String>)>> {
    let mut st = c.prepare(
        "SELECT r.id, r.step, r.item, r.cell, r.version, r.result, r.said, r.seat, r.done, r.at,
                COALESCE((SELECT d.done FROM report_dones d WHERE d.report = r.id), r.done)
         FROM cell_reports r JOIN steps s ON s.id = r.step
         WHERE r.item = ?1 AND s.to_cell = ?2 AND r.cell = ?3 ORDER BY r.rowid",
    )?;
    let rows = st.query_map(params![item, key, custom], |r| {
        let row = CellReportRow {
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
        };
        Ok((row, r.get(10)?))
    })?;
    rows.collect()
}

fn head_in(c: &Connection, done: &str) -> rusqlite::Result<Option<String>> {
    let q = "SELECT head FROM ticket_checks WHERE ticket = ?1";
    let head = c.query_row(q, params![done], |r| r.get(0)).optional()?;
    Ok(head.flatten())
}

/// What came of the cell `key`, the person's `custom` (§6): what was said on the latest
/// done first; then the person's word; then what was said before. None: nothing yet.
fn result_in(
    c: &Connection,
    item: &str,
    key: &str,
    custom: &str,
    words: &[NotRunRow],
) -> rusqlite::Result<Option<CellResult>> {
    let latest = latest_done_in(c, item)?.map(|d| d.id);
    let all = reports_in(c, item, key, custom)?;
    let word = words.iter().find(|w| w.cell == key).cloned();
    let of = |came, report: Option<&CellReportRow>| CellResult {
        cell: key.to_owned(),
        came,
        report: report.cloned(),
        run: None,
        not_run: word.clone(),
        same_head: false,
        done_unknown: false,
    };
    // the last word on it: a writer says not ok, works on and says ok; a tester's not ok is the
    // last there can be on a done (`failed_on_this_done`)
    let mut on = all.iter().rev();
    let on = on.find(|(_, d)| latest.is_some() && *d == latest);
    if let Some((r, _)) = on.filter(|(r, _)| r.result != REPORT_OK) {
        return Ok(Some(of(CellCame::Failed, Some(r))));
    }
    if let Some((r, _)) = on {
        let run = receipts::report_run_of(c, &r.id)?;
        let came = if run.is_some() {
            CellCame::Receipt
        } else {
            CellCame::Said
        };
        return Ok(Some(CellResult {
            run,
            not_run: None,
            ..of(came, Some(r))
        }));
    }
    if word.is_some() {
        return Ok(Some(of(CellCame::NotRun, None)));
    }
    let Some((r, done)) = all.last() else {
        return Ok(None);
    };
    Ok(Some(match done {
        None if r.result == REPORT_OK => of(CellCame::Said, Some(r)),
        None => CellResult {
            done_unknown: latest.is_some(),
            ..of(CellCame::Failed, Some(r))
        },
        Some(old) => {
            let now = match &latest {
                Some(d) => head_in(c, d)?,
                None => None,
            };
            CellResult {
                same_head: now.is_some() && now == head_in(c, old)?,
                ..of(CellCame::OldDone, Some(r))
            }
        }
    }))
}

impl FlowDb {
    /// [`not_runs_in`] of the rulebook `book` as it is now.
    pub fn not_runs(&self, item: &str, book: &str, upcoming: bool) -> Result<Vec<NotRunRow>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        Ok(not_runs_in(
            &tx,
            item,
            &cells.unwrap_or_default(),
            upcoming,
        )?)
    }

    /// [`last_whys_in`] of the rulebook `book` as it is now.
    pub fn last_whys(&self, item: &str, book: &str) -> Result<Vec<(String, String)>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        Ok(last_whys_in(&tx, item, &cells.unwrap_or_default())?)
    }

    /// What came of each of the person's own cells of the rulebook `book` on the task `item`, in
    /// the rulebook's order; one with nothing yet is not among them.
    pub fn cell_results(&self, item: &str, book: &str) -> Result<Vec<CellResult>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        let cells = cells.unwrap_or_default();
        let words = not_runs_in(&tx, item, &cells, false)?;
        let mut out = Vec::new();
        for c in &cells {
            if let Some(custom) = custom_id_of(&cells, &c.key) {
                out.extend(result_in(&tx, item, &c.key, custom, &words)?);
            }
        }
        Ok(out)
    }

    /// Whether the cell `key` of `book` is a tester's now: the person's cell it runs, and its
    /// latest version.
    pub fn testers_cell(&self, book: &str, key: &str) -> Result<Option<(String, i64)>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        let cells = cells.unwrap_or_default();
        let Some(id) = custom_id_of(&cells, key) else {
            return Ok(None);
        };
        let v = latest_in(&tx, id)?;
        let v = v.filter(|v| works_of(&v.body_json) == Some(Works::Tester));
        Ok(v.map(|v| (id.to_owned(), v.version)))
    }

    /// The person's word on a cell, with the wait the task goes on by, in one IMMEDIATE
    /// transaction: the task's last step, its tester and its latest done as they were read, and the
    /// cell a tester's still, else 409 `step_moved` and nothing kept.
    pub fn cell_not_run(
        &self,
        w: NotRunWrite,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&NotRunRow) -> String + Send + 'static,
    ) -> Result<Wrote<NotRunRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let r = &w.row;
            if item_in(&tx, &r.item)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            }
            if done_in(&tx, &r.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDone);
            }
            if aside_in(&tx, &r.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDeferred);
            }
            let done = latest_done_in(&tx, &r.item)?.map(|d| d.id);
            if last_step_in(&tx, &r.item)? != w.leaves.step || done.as_ref() != r.done() {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            let cell = latest_in(&tx, &r.custom)?;
            if cell.and_then(|v| works_of(&v.body_json)) != Some(Works::Tester) {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            let state = if r.on { "on" } else { "off" };
            match &r.of {
                NotRunOf::Done { done, step } => tx.execute(
                    "INSERT INTO cell_not_runs
                       (id, item, cell, custom, step, done, why, by, state, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![r.id, r.item, r.cell, r.custom, step, done, r.why, r.by, state, r.at],
                )?,
                NotRunOf::Next { after, version } => tx.execute(
                    "INSERT INTO cell_not_run_plans
                       (id, item, cell, custom, version, done, why, by, state, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        r.id, r.item, r.cell, r.custom, version, after, r.why, r.by, state, r.at
                    ],
                )?,
            };
            if let Some(wait) = &w.wait {
                if !hand_over_in(&tx, wait, &w.leaves)? {
                    // nothing kept, the word neither: the transaction is dropped
                    return Ok(Wrote::Refused(FlowRefused::StepMoved));
                }
            }
            keep_in(&tx, &key, &answer(r))?;
            tx.commit()?;
            Ok(Wrote::New(w.row))
        })
    }
}
