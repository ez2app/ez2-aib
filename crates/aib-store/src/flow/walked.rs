//! Which stations before 開發 a project has been through (做法 沒做過的站不標做完 r2): said by AIB,
//! never guessed from what comes before the station it is at. All of it is read by the one SELECT.

use super::*;

/// The stations a project has been through. Each stays so once it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Walked {
    /// It has a point, or a draft: a talk opened with nothing said is none.
    pub talk: bool,
    /// A version of its draft was confirmed, whatever was made since.
    pub draft: bool,
    /// It was broken down.
    pub split: bool,
    /// It has a team's plan, and a seat was named to write one of its items at the first plan's
    /// time or later. Worked out, not kept: nothing says which plan the person agreed to.
    pub team: bool,
}

/// `team`: from the plan to the project's items to their roles (`item_roles_of`), in this order
/// (CROSS JOIN), so with no plan no item is read. `active = 1`: was named once, not is named now.
/// An item of an older breakdown counts. Both times are written by the one clock as UTC with
/// three places of a second, so they compare as text.
const WALKED: &str = "SELECT
    EXISTS (SELECT 1 FROM points WHERE project = ?1)
        OR EXISTS (SELECT 1 FROM drafts WHERE project = ?1),
    EXISTS (SELECT 1 FROM draft_locks WHERE project = ?1),
    EXISTS (SELECT 1 FROM breakdowns WHERE project = ?1),
    EXISTS (SELECT 1 FROM team_plans p CROSS JOIN items i CROSS JOIN item_roles r
            WHERE p.project = ?1 AND p.version = 1 AND i.project = p.project
              AND r.item = i.id AND r.role = ?2 AND r.active = 1 AND r.at >= p.at)";

impl FlowDb {
    /// The stations `project` has been through, all read at one moment.
    pub fn walked(&self, project: &str) -> Result<Walked> {
        let c = self.read()?;
        let role = Role::Write.as_str();
        Ok(c.query_row(WALKED, params![project, role], |r| {
            Ok(Walked {
                talk: r.get(0)?,
                draft: r.get(1)?,
                split: r.get(2)?,
                team: r.get(3)?,
            })
        })?)
    }
}
