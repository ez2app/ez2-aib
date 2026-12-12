//! FLOW 3.3.4 每一席的用量 in the file (version [`V_ROUNDS`]; 3.3.4 做法 r1 to r4): what a seat's
//! turns (a round each) took, and how much of it goes to which item.
//!
//! - `rounds`: a seat's turn, a row when it ends, once: when it began and ended, why it ended,
//!   and its tokens as its own program said them (none: it said none, never 0). `round_shares`:
//!   what of them goes to an item and a cell. Both only added, written in one transaction.
//! - **Which items**: those the seat's spans at work say it wrote between the round's two times,
//!   read when it is written (never which are open at that moment, which may be the next one's),
//!   and those it filed a review of between them: a reviewer has no span of its own. Neither:
//!   those it was called to review when the round began (it reads, and files later). None at all:
//!   the round is not kept, it is no work of the flow.
//! - **How much**: equal parts by task, what is left over to the earliest, then each task's
//!   part among its cells by the same rule. The parts always add up to the round.

use super::*;

/// Why a round ended: its program said it was done, or failed, or ended without a word of it.
pub const ROUND_DONE: &str = "done";
pub const ROUND_ERROR: &str = "error";
pub const ROUND_STOPPED: &str = "stopped";

/// What a round took: written, read for the first time, and read again (from the cache).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    pub output: i64,
    pub fresh: i64,
    pub reread: i64,
}

impl Tokens {
    /// Both added up; at the most an `i64` holds, never past it.
    pub fn plus(self, o: Tokens) -> Tokens {
        Tokens {
            output: self.output.saturating_add(o.output),
            fresh: self.fresh.saturating_add(o.fresh),
            reread: self.reread.saturating_add(o.reread),
        }
    }

    /// The `i`th of `n` equal parts; what is left over is the first's.
    fn part(self, i: usize, n: usize) -> Tokens {
        let n = i64::try_from(n.max(1)).unwrap_or(i64::MAX);
        let of = |all: i64| all / n + if i == 0 { all % n } else { 0 };
        Tokens {
            output: of(self.output),
            fresh: of(self.fresh),
            reread: of(self.reread),
        }
    }
}

/// A seat's turn that ended. `helpers`: its tokens have those of the agents it started in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundRow {
    pub id: String,
    pub seat: String,
    pub brand: String,
    pub conversation: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub why: String,
    pub tokens: Option<Tokens>,
    pub helpers: bool,
}

/// What of a round goes to the items asked for, written or reviewed: the cells worked, its part
/// of the tokens, and whether the round was of other items or cells too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundOn {
    pub round: RoundRow,
    pub role: Role,
    pub cells: Vec<String>,
    pub tokens: Option<Tokens>,
    pub split: bool,
}

/// What a seat worked in a round: an item in a cell, writing or reviewing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Worked {
    item: String,
    cell: String,
    role: Role,
}

/// The parts of `tokens` for what was worked, in its order.
fn shares_of(worked: Vec<Worked>, tokens: Option<Tokens>) -> Vec<(Worked, Option<Tokens>)> {
    let mut tasks: Vec<Vec<Worked>> = Vec::new();
    for w in worked {
        match tasks.iter_mut().find(|t| t[0].item == w.item) {
            Some(t) if t.contains(&w) => {}
            Some(t) => t.push(w),
            None => tasks.push(vec![w]),
        }
    }
    let n = tasks.len();
    let mut out = Vec::new();
    for (i, task) in tasks.into_iter().enumerate() {
        let of_task = tokens.map(|t| t.part(i, n));
        let cells = task.len();
        for (j, w) in task.into_iter().enumerate() {
            out.push((w, of_task.map(|t| t.part(j, cells))));
        }
    }
    out
}

fn worked_from(role: Role) -> impl Fn(&Row<'_>) -> rusqlite::Result<Worked> {
    move |r| {
        Ok(Worked {
            item: r.get(0)?,
            cell: r.get(1)?,
            role,
        })
    }
}

/// What the seat worked between the two times: what it wrote (a span still open runs on; one
/// closed at the very start was before it), the earliest first, then what it filed a review of;
/// neither: what it was called to review when the round began.
fn worked_in(
    c: &Connection,
    seat: &str,
    start: &str,
    end: &str,
) -> rusqlite::Result<Vec<Worked>> {
    let mut st = c.prepare(
        "SELECT i.id, s.cell FROM spans s
           JOIN items i ON i.id = substr(s.run, length(?4) + 1)
          WHERE substr(s.run, 1, length(?4)) = ?4
            AND s.who = ?1 AND s.kind = 'work' AND s.start_at < ?3
            AND (s.end_at IS NULL OR s.end_at > ?2)
          ORDER BY s.rowid",
    )?;
    let who = format!("seat:{seat}");
    let rows = st.query_map(
        params![who, start, end, dry::FLOW_RUN_PREFIX],
        worked_from(Role::Write),
    )?;
    let mut out: Vec<Worked> = rows.collect::<rusqlite::Result<_>>()?;
    // the cell the task stood in before the review's own step moved it
    let mut st = c.prepare(
        "SELECT t.item, COALESCE((SELECT s.to_cell FROM steps s
                  WHERE s.item = t.item AND s.at <= t.at AND s.ticket IS NOT t.id
                  ORDER BY s.rowid DESC LIMIT 1), '')
           FROM tickets t
          WHERE t.who = ?1 AND t.kind = 'review' AND t.at > ?2 AND t.at <= ?3
          ORDER BY t.rowid",
    )?;
    let rows = st.query_map(params![seat, start, end], worked_from(Role::Review))?;
    out.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    if !out.is_empty() {
        return Ok(out);
    }
    // the call's last row at the start says it holds
    let mut st = c.prepare(
        "SELECT c.item, COALESCE((SELECT s.to_cell FROM steps s WHERE s.id = c.step), '')
           FROM seat_calls c
          WHERE c.seat = ?1 AND c.act = 'review' AND c.state = 'on' AND c.at <= ?2
            AND NOT EXISTS (SELECT 1 FROM seat_calls d
                 WHERE d.seat = c.seat AND d.item = c.item AND d.act = c.act
                   AND d.about IS c.about AND d.step IS c.step
                   AND d.rowid > c.rowid AND d.at <= ?2)
          ORDER BY c.rowid",
    )?;
    let rows = st.query_map(params![seat, start], worked_from(Role::Review))?;
    rows.collect()
}

/// Three columns from `at`; a round's are all there or none is.
fn tokens_from(r: &Row<'_>, at: usize) -> rusqlite::Result<Option<Tokens>> {
    let output: Option<i64> = r.get(at)?;
    let fresh: Option<i64> = r.get(at + 1)?;
    let reread: Option<i64> = r.get(at + 2)?;
    Ok(match (output, fresh, reread) {
        (Some(output), Some(fresh), Some(reread)) => Some(Tokens {
            output,
            fresh,
            reread,
        }),
        _ => None,
    })
}

impl FlowDb {
    /// Keep a round that ended, with what each item gets of it; the projects of those items.
    /// None: the seat worked nothing of the flow in it, or it is kept already.
    pub fn round_ended(&self, r: RoundRow) -> Result<BTreeSet<String>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let known = "SELECT EXISTS(SELECT 1 FROM rounds WHERE id = ?1)";
            if tx.query_row(known, params![r.id], |x| x.get(0))? {
                return Ok(BTreeSet::new());
            }
            let worked = worked_in(&tx, &r.seat, &r.start_at, &r.end_at)?;
            let shares = shares_of(worked, r.tokens);
            if shares.is_empty() {
                return Ok(BTreeSet::new());
            }
            let t = r.tokens;
            tx.execute(
                "INSERT INTO rounds (id, seat, brand, conversation, start_at, end_at, why,
                                     output, fresh, reread, helpers)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    r.id,
                    r.seat,
                    r.brand,
                    r.conversation,
                    r.start_at,
                    r.end_at,
                    r.why,
                    t.map(|t| t.output),
                    t.map(|t| t.fresh),
                    t.map(|t| t.reread),
                    r.helpers
                ],
            )?;
            let mut projects = BTreeSet::new();
            for (w, t) in &shares {
                tx.execute(
                    "INSERT INTO round_shares (round, item, cell, role, output, fresh, reread,
                                               split)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        r.id,
                        w.item,
                        w.cell,
                        w.role.as_str(),
                        t.map(|t| t.output),
                        t.map(|t| t.fresh),
                        t.map(|t| t.reread),
                        shares.len() > 1
                    ],
                )?;
                if let Some(i) = item_in(&tx, &w.item)? {
                    projects.insert(i.project);
                }
            }
            tx.commit()?;
            Ok(projects)
        })
    }

    /// The rounds with a part for any of `items`, as they were written: each once, its parts for
    /// them added up; one that wrote and reviewed among them once for each.
    pub fn rounds_on(&self, items: &[&str]) -> Result<Vec<RoundOn>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT r.rowid, r.id, r.seat, r.brand, r.conversation, r.start_at, r.end_at, r.why,
                    r.output, r.fresh, r.reread, r.helpers,
                    s.cell, s.role, s.output, s.fresh, s.reread, s.split
               FROM round_shares s JOIN rounds r ON r.id = s.round
              WHERE s.item = ?1 ORDER BY s.rowid",
        )?;
        let mut out: BTreeMap<(i64, String), RoundOn> = BTreeMap::new();
        for item in items {
            let rows = st.query_map(params![item], |r| {
                let round = RoundRow {
                    id: r.get(1)?,
                    seat: r.get(2)?,
                    brand: r.get(3)?,
                    conversation: r.get(4)?,
                    start_at: r.get(5)?,
                    end_at: r.get(6)?,
                    why: r.get(7)?,
                    tokens: tokens_from(r, 8)?,
                    helpers: r.get(11)?,
                };
                let role: String = r.get(13)?;
                let on = RoundOn {
                    round,
                    role: Role::parse(&role).unwrap_or(Role::Write),
                    cells: vec![r.get(12)?],
                    tokens: tokens_from(r, 14)?,
                    split: r.get(17)?,
                };
                Ok(((r.get::<_, i64>(0)?, role), on))
            })?;
            for row in rows {
                let (at, on) = row?;
                let Some(was) = out.get_mut(&at) else {
                    out.insert(at, on);
                    continue;
                };
                for cell in on.cells {
                    if !was.cells.contains(&cell) {
                        was.cells.push(cell);
                    }
                }
                was.tokens = was.tokens.zip(on.tokens).map(|(a, b)| a.plus(b));
            }
        }
        Ok(out.into_values().collect())
    }

    /// The seats that filed a review of any of `items`, each with the first one's time and the
    /// last one's.
    pub fn reviews_by(&self, items: &[&str]) -> Result<BTreeMap<String, (String, String)>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT who, MIN(at), MAX(at) FROM tickets
              WHERE item = ?1 AND kind = 'review' AND who <> ?2 GROUP BY who",
        )?;
        let mut out: BTreeMap<String, (String, String)> = BTreeMap::new();
        for item in items {
            let rows = st.query_map(params![item, PERSON], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
            for row in rows {
                let (who, first, last): (String, String, String) = row?;
                let was = out
                    .entry(who)
                    .or_insert_with(|| (first.clone(), last.clone()));
                was.0 = was.0.clone().min(first);
                was.1 = was.1.clone().max(last);
            }
        }
        Ok(out)
    }

    /// The seats called now to review any of `items`, each with when the first such call came.
    pub fn called_to_review(&self, items: &[&str]) -> Result<BTreeMap<String, String>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT c.seat, c.at FROM seat_calls c
              WHERE c.item = ?1 AND c.act = 'review' AND {} ORDER BY c.rowid DESC",
            calls::CALL_IS_ON
        ))?;
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        for item in items {
            let rows = st.query_map(params![item], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for row in rows {
                let (seat, at): (String, String) = row?;
                let was = out.entry(seat).or_insert_with(|| at.clone());
                *was = was.clone().min(at);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worked(all: &[(&str, &str)]) -> Vec<Worked> {
        let one = |(item, cell): &(&str, &str)| Worked {
            item: (*item).to_owned(),
            cell: (*cell).to_owned(),
            role: Role::Write,
        };
        all.iter().map(one).collect()
    }

    fn outputs(all: &[(Worked, Option<Tokens>)]) -> Vec<(&str, &str, i64)> {
        let mut out = Vec::new();
        for (w, t) in all {
            let n = t.map_or(-1, |t| t.output);
            out.push((w.item.as_str(), w.cell.as_str(), n));
        }
        out
    }

    fn of(output: i64) -> Option<Tokens> {
        Some(Tokens {
            output,
            fresh: output + 1,
            reread: output + 2,
        })
    }

    // RND1 (做法 r1 §2) equal parts by task, what is left over to the earliest; a task worked in
    // two cells has no more than another; the parts add up to the round, each of the three
    #[test]
    fn a_rounds_parts_are_equal_and_add_up() {
        let three = worked(&[("i1", "code"), ("i2", "code"), ("i3", "code")]);
        let parts = shares_of(three.clone(), of(100));
        assert_eq!(
            outputs(&parts),
            [("i1", "code", 34), ("i2", "code", 33), ("i3", "code", 33)]
        );
        let twice = [("i1", "code"), ("i2", "code"), ("i1", "look"), ("i1", "code")];
        let parts = shares_of(worked(&twice), of(101));
        assert_eq!(
            outputs(&parts),
            [("i1", "code", 26), ("i1", "look", 25), ("i2", "code", 50)],
            "reason: not_by_task_first"
        );
        for n in [0, 1, 2, 7, 100, 101] {
            for w in [three.clone(), worked(&twice)] {
                let parts = shares_of(w, of(n));
                let parts = parts.iter().filter_map(|(_, t)| *t);
                let sum = parts.fold(Tokens::default(), Tokens::plus);
                assert_eq!(Some(sum), of(n), "reason: parts_do_not_add_up");
            }
        }
    }

    // RND2 a round whose program said no number has parts with none, never 0
    #[test]
    fn a_round_with_no_number_has_parts_with_none() {
        let parts = shares_of(worked(&[("i1", "code"), ("i2", "code")]), None);
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|(_, t)| t.is_none()), "reason: a_zero");
        assert!(shares_of(Vec::new(), of(5)).is_empty());
    }
}
