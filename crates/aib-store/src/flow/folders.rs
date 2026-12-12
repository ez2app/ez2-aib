//! FLOW 2.4.5 B in the file (version [`V_FOLDERS`]; 做法 r12a §2, r12c): the folder a project's
//! work is merged into. `project_folders`, only added to: the last row of a project counts.
//!
//! A row's `folder` is a path of this computer as aibd read it of its own seats; who may be told
//! it is the caller's to see to.

use super::*;

/// Where a project's work goes from `at` on. `owner`: the seat whose own folder it is. `left`:
/// the tasks the person let go of when it moved there, as JSON (r12d §1: where a task's first claim
/// is counted from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    pub id: String,
    pub project: String,
    pub folder: String,
    pub owner: String,
    pub by: String,
    pub at: String,
    pub left: String,
}

const READ: &str = "SELECT id, project, folder, owner, by, at, left_claims FROM project_folders";

fn row_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<FolderRow> {
    Ok(FolderRow {
        id: r.get(0)?,
        project: r.get(1)?,
        folder: r.get(2)?,
        owner: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
        left: r.get(6)?,
    })
}

pub(super) fn last_in(c: &Connection, project: &str) -> rusqlite::Result<Option<FolderRow>> {
    let of = format!("{READ} WHERE project = ?1 ORDER BY rowid DESC LIMIT 1");
    c.query_row(&of, params![project], row_of).optional()
}

/// What [`FlowDb::folder_put`] compares: how much was written of `project`'s work, and how many
/// rollbacks of any project began and ended. All of it is only added to, or its `rev` goes up.
const WROTE: &str = "SELECT
    (SELECT COUNT(*) FROM tickets WHERE project = ?1) || '.' ||
    (SELECT COUNT(*) FROM defers WHERE project = ?1) || '.' ||
    (SELECT COUNT(*) || '.' || COALESCE(SUM(rev), 0) FROM items WHERE project = ?1) || '.' ||
    (SELECT COUNT(*) FROM steps WHERE item IN (SELECT id FROM items WHERE project = ?1)) || '.' ||
    (SELECT COUNT(*) FROM afterclean_marks
     WHERE item IN (SELECT id FROM items WHERE project = ?1)) || '.' ||
    (SELECT COUNT(*) FROM rollbacks) || '.' || (SELECT COUNT(*) FROM rollback_ends)";

fn wrote_in(c: &Connection, project: &str) -> rusqlite::Result<String> {
    c.query_row(WROTE, params![project], |r| r.get(0))
}

impl FlowDb {
    /// Where the file stands for a move of `project` (r12d §3): read before its tasks are, and
    /// given back to [`FlowDb::folder_put`].
    pub fn folder_moment(&self, project: &str) -> Result<String> {
        let c = self.read()?;
        Ok(wrote_in(&c, project)?)
    }

    /// The folder `project` is worked in now; none: it was never said.
    pub fn project_folder(&self, project: &str) -> Result<Option<FolderRow>> {
        let c = self.read()?;
        Ok(last_in(&c, project)?)
    }

    /// Every folder `project` was ever worked in, the first said first.
    pub fn folders_of(&self, project: &str) -> Result<Vec<FolderRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{READ} WHERE project = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![project], row_of)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every move that let go of a task, of every project, in the order written.
    pub fn folders_left(&self) -> Result<Vec<FolderRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{READ} WHERE left_claims <> '[]' ORDER BY rowid"))?;
        let rows = st.query_map([], row_of)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The project's folder is `row`'s from now on, when its last one is `was` still (its id;
    /// none: it had none) and nothing of its work was written since `moment`
    /// ([`FlowDb::folder_moment`]). `false`: something was, nothing is written.
    pub fn folder_put(&self, row: FolderRow, was: Option<String>, moment: &str) -> Result<bool> {
        let moment = moment.to_owned();
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if last_in(&tx, &row.project)?.map(|r| r.id) != was {
                return Ok(false);
            }
            if wrote_in(&tx, &row.project)? != moment {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO project_folders (id, project, folder, owner, by, at, left_claims)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    row.id,
                    row.project,
                    row.folder,
                    row.owner,
                    row.by,
                    row.at,
                    row.left
                ],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }
}
