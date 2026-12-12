//! FLOW 2.1.4 每一格走過幾次、多久 (做法 r3 乙): what `GET …/projects/{id}/cells` is counted on, of
//! every item of a project read at once (no read an item): its steps without their words, each
//! with the ticket that sent the task back by it, and its spans. Nothing is kept for it.

use super::*;

/// A step as it is counted: without the words it was made in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellStep {
    pub item: String,
    pub from_cell: String,
    pub to_cell: String,
    pub ruleset: String,
    pub ruleset_version: i64,
    pub at: String,
    /// The ticket it was made on, when that ticket says no: a review that fails, the person's
    /// 不對. A step back on a ticket that passed (a 補審 is walked so) has none.
    pub no: Option<String>,
}

/// A span as it is counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellSpan {
    pub item: String,
    pub cell: String,
    pub kind: String,
    pub start_at: String,
    /// Its length; none: it runs.
    pub ms: Option<i64>,
}

impl FlowDb {
    /// The steps of every item of `project`, in the order taken.
    pub fn steps_in(&self, project: &str) -> Result<Vec<CellStep>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT s.item, s.from_cell, s.to_cell, s.ruleset, s.ruleset_version, s.at,
                    CASE WHEN c.verdict = 'fail' OR b.id IS NOT NULL THEN s.ticket END
             FROM items i CROSS JOIN steps s ON s.item = i.id
             LEFT JOIN ticket_checks c ON c.ticket = s.ticket
             LEFT JOIN item_sendbacks b ON b.id = s.ticket
             WHERE i.project = ?1 ORDER BY s.rowid",
        )?;
        let rows = st.query_map(params![project], |r| {
            Ok(CellStep {
                item: r.get(0)?,
                from_cell: r.get(1)?,
                to_cell: r.get(2)?,
                ruleset: r.get(3)?,
                ruleset_version: r.get(4)?,
                at: r.get(5)?,
                no: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The spans of every item of `project`, in the order written; `prefix` and the item's id
    /// are a span's run. The spans are gone through once, whatever the number of items.
    pub fn spans_in(&self, project: &str, prefix: &str) -> Result<Vec<CellSpan>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT i.id, s.cell, s.kind, s.start_at,
                    CASE WHEN s.end_at IS NULL THEN NULL ELSE COALESCE(s.ms, 0) END
             FROM spans s CROSS JOIN items i ON i.id = substr(s.run, length(?2) + 1)
             WHERE substr(s.run, 1, length(?2)) = ?2 AND i.project = ?1 ORDER BY s.rowid",
        )?;
        let rows = st.query_map(params![project, prefix], |r| {
            Ok(CellSpan {
                item: r.get(0)?,
                cell: r.get(1)?,
                kind: r.get(2)?,
                start_at: r.get(3)?,
                ms: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
