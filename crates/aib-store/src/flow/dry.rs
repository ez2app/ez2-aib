//! FLOW 2.6 共用乾跑引擎 in the file (version [`V_DRY`]; 做法 r2 §2, aeb5c r1/r2, 18992 r1): a
//! run's mode, written once when it starts, and what a dry run would have done. The rules are
//! aibd's (`dev_flow_custom`'s gate reads the mode; no action of aibd's goes through
//! `aib_core::graph::act_or_list` yet, see dev-flow-api.md 2.6): this part reads and writes.
//!
//! - A dev flow task's run is `task:<item>` ([`FLOW_RUN_PREFIX`], aibd's `RUN_PREFIX`), started
//!   by its claim: the claim's own transaction writes `real` ([`run_starts_in`]); the flow has no
//!   dry button (§2: the engine is for the AI schedule's graphs).
//! - A run with no row has no mode: whoever reads it refuses (R25, r2 L1), never 「real」.
//! - The version step writes `real` for each task that started before it ([`RUN_MODES_BEFORE`]):
//!   one with a claim or a step.

use super::*;

/// A dev flow task's run: this and the item's id (aibd's `dev_flow_api::RUN_PREFIX`, one value).
pub const FLOW_RUN_PREFIX: &str = "task:";
/// A dry record's id starts with this.
pub const DRY_ID_PREFIX: &str = "dry_";

/// The version step's rows: `real` for every task with a claim or a step before it, at its first
/// one (r2 L1). Runs in [`migrate`] before the triggers.
pub(crate) const RUN_MODES_BEFORE: &str = "
INSERT INTO run_modes (run, mode, at)
SELECT 'task:' || item, 'real', MIN(at) FROM (
    SELECT item, at FROM tickets WHERE kind = 'claim'
    UNION ALL
    SELECT item, at FROM steps
) GROUP BY item;
";

pub use aib_core::graph::RunMode;

/// A dev flow task's run id.
pub fn flow_run(item: &str) -> String {
    format!("{FLOW_RUN_PREFIX}{item}")
}

/// One thing a dry run would have done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRecordRow {
    pub id: String,
    pub run: String,
    pub cell: Option<String>,
    pub action: String,
    pub what: String,
    pub place: String,
    pub size: Option<i64>,
    pub at: String,
}

/// The task `item`'s run starts as `mode`, in the caller's transaction; a run that has its mode
/// keeps it (a claim made again does not change it).
pub(crate) fn run_starts_in(
    tx: &Transaction<'_>,
    item: &str,
    mode: RunMode,
    at: &str,
) -> rusqlite::Result<()> {
    let run = flow_run(item);
    let had: Option<String> = tx
        .query_row(
            "SELECT mode FROM run_modes WHERE run = ?1",
            params![run],
            |r| r.get(0),
        )
        .optional()?;
    if had.is_none() {
        tx.execute(
            "INSERT INTO run_modes (run, mode, at) VALUES (?1, ?2, ?3)",
            params![run, mode.as_str(), at],
        )?;
    }
    Ok(())
}

const DRY_SELECT: &str = "SELECT id, run, cell, action, what, place, size, at FROM dry_records";

fn dry_from(r: &Row<'_>) -> rusqlite::Result<DryRecordRow> {
    Ok(DryRecordRow {
        id: r.get(0)?,
        run: r.get(1)?,
        cell: r.get(2)?,
        action: r.get(3)?,
        what: r.get(4)?,
        place: r.get(5)?,
        size: r.get(6)?,
        at: r.get(7)?,
    })
}

/// [`FlowDb::run_mode`].
pub(super) fn mode_in(c: &Connection, run: &str) -> rusqlite::Result<Option<RunMode>> {
    let m: Option<String> = c
        .query_row(
            "SELECT mode FROM run_modes WHERE run = ?1",
            params![run],
            |r| r.get(0),
        )
        .optional()?;
    Ok(m.as_deref().and_then(RunMode::parse))
}

impl FlowDb {
    /// A run starts as `mode` (the AI schedule's runs; a dev flow task's starts at its claim):
    /// once; a run that has a mode keeps it, and the answer is the kept one.
    pub fn run_start(&self, run: &str, mode: RunMode, at: &str) -> Result<RunMode> {
        let (run, at) = (run.to_owned(), at.to_owned());
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let had: Option<String> = tx
                .query_row(
                    "SELECT mode FROM run_modes WHERE run = ?1",
                    params![run],
                    |r| r.get(0),
                )
                .optional()?;
            let kept = match had {
                Some(m) => RunMode::parse(&m),
                None => {
                    tx.execute(
                        "INSERT INTO run_modes (run, mode, at) VALUES (?1, ?2, ?3)",
                        params![run, mode.as_str(), at],
                    )?;
                    Some(mode)
                }
            };
            tx.commit()?;
            kept.ok_or(StoreError::Invalid(
                "run_modes: a mode this build does not know",
            ))
        })
    }

    /// The mode of run `run`; none: no row, or a word this build does not know (r2 L1: the caller
    /// refuses, R25).
    pub fn run_mode(&self, run: &str) -> Result<Option<RunMode>> {
        let c = self.read()?;
        Ok(mode_in(&c, run)?)
    }

    /// Keep what a dry run would have done (only added).
    pub fn dry_record(&self, d: DryRecordRow) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT INTO dry_records (id, run, cell, action, what, place, size, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![d.id, d.run, d.cell, d.action, d.what, d.place, d.size, d.at],
            )?;
            Ok(())
        })
    }

    /// What run `run` would have done, oldest first.
    pub fn dry_records_of(&self, run: &str) -> Result<Vec<DryRecordRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{DRY_SELECT} WHERE run = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![run], dry_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
