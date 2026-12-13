//! FLOW 2.4.6 測的 AI in the file (version [`V_TESTERS`]; 做法 r9): the seat named to test a task,
//! who works a cell of the person's own, whose yes it was, the tasks waiting for their tester,
//! which done a report is about, the receipt it named and the cells the person said not to run.
//! Only added to. The rules of the page and of the steps are aibd's; what rests on what was read
//! is decided in the transaction that writes.
//!
//! - **One tester a task**: the last row of a task in `item_testers` counts. `item_roles` takes
//!   `write` and `review` only (its CHECK) and is not made again. The tester of a task neither
//!   writes nor reviews it: both tables are read in the naming's own transaction, both ways.
//! - **Who works a cell** has one answer ([`cell_worker_in`]): the cell's version says the writer
//!   (an older one says nothing: the writer) or the tester. The caller gives the version; this
//!   never takes the latest by itself. A version that does not read is nobody's ([`Worker`]
//!   none): every caller refuses it (R25).
//! - **One task at a time** ([`busy_in`]): a seat is taken by the task that stands in its test
//!   cell, or at the 問你 before it, until that step was said `not_ok`. Worked out from the steps,
//!   never kept. A step into such a cell asks for room in its own transaction ([`room_of_in`]).
//! - **No room, the task waits** ([`hold_in`]): the transaction that would write the step writes a
//!   row of `tester_waits` in its place, with the ticket or the report it came with. The task
//!   stands where it stood, takes nobody's place, and no report is taken there
//!   ([`waits_here_in`]). Whatever step is written next ends the wait ([`went_in`]); while a done
//!   waits to be tested that is its own step or one back to the writing ([`kept_here_in`]).

use super::custom::{guarded_at, last_report_in, latest_in, said, CellReportRow, REPORT_OK};
use super::*;

/// A cell's version says the tester works it, by this word under [`WORKER`].
pub const TESTER: &str = "tester";
/// The key of a cell's body that says who works it; not there: the task's writer.
pub const WORKER: &str = "worker";
/// The dones of a task one tester says `not_ok` to, at most; then the person decides (§4).
pub const TESTED_DONES_MAX: i64 = 20;
/// A wait's `why`: the cell it stands in is done, and the next one is the tester's: which one is
/// looked for again when there is room.
pub const WAIT_NEXT: &str = "next";
/// A wait's `why`: it was said not ok and handed in again, and is tested from the start.
pub const WAIT_AGAIN: &str = "again";

/// Who is to work a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Works {
    Writer,
    Tester,
}

/// Who works a cell now: whose it is, and the seat (none: nobody is named).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
    pub works: Works,
    pub seat: Option<String>,
}

/// One row of `item_testers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TesterRow {
    pub id: String,
    pub item: String,
    pub seat: String,
    pub active: bool,
    pub set_by: String,
    pub at: String,
}

/// A task that waits for its tester: `step` was its last one then, `done` its latest done, `from`
/// and `to` cells of its rulebook (`to` the tester's cell itself, never the 問你 before it: one key
/// for one wait, whoever wrote it). Who it waits for is read from `item_testers`, never from here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TesterWait {
    pub id: String,
    pub item: String,
    pub step: String,
    pub done: Option<String>,
    pub from: String,
    pub to: String,
    pub seat: Option<String>,
    pub why: String,
    pub at: String,
}

/// Where a task stands, as a tester's place is counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Not in a cell of the person's own, nor at the 問你 before one.
    Elsewhere,
    /// In one, or at its 問你 (`asked`).
    Own(Stand),
    /// Its rulebook or its cell does not read (R25: never taken for a free place).
    Unread,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stand {
    pub step: String,
    /// The cell's key in the rulebook (at the 問你: the cell after it).
    pub key: String,
    pub cell: String,
    /// The version entered at; at the 問你, the one a yes would keep now.
    pub version: i64,
    pub asked: bool,
    pub works: Works,
}

/// What a naming was planned on ([`FlowDb::tester_assign`]): the seat that tested the task and the
/// task's last step, as they were read, and the spans to end of that seat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leaves {
    pub seat: Option<String>,
    pub step: Option<String>,
    pub close: Vec<SpanClose>,
}

/// Who works a cell, by its body (none: it does not read).
pub fn works_of(body_json: &str) -> Option<Works> {
    let v: Value = serde_json::from_str(body_json).ok()?;
    match v.as_object()?.get(WORKER) {
        None => Some(Works::Writer),
        Some(w) if w == TESTER => Some(Works::Tester),
        Some(_) => None,
    }
}

const TESTER_SQL: &str =
    "SELECT seat, active FROM item_testers WHERE item = ?1 ORDER BY rowid DESC LIMIT 1";

/// The seat that tests `item` now.
pub(super) fn tester_in(c: &Connection, item: &str) -> rusqlite::Result<Option<String>> {
    let last = c
        .query_row(TESTER_SQL, params![item], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
        })
        .optional()?;
    Ok(last.and_then(|(seat, active)| active.then_some(seat)))
}

/// The tasks `seat` is named to test now.
pub(super) fn tested_by_in(c: &Connection, seat: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(
        "SELECT t.item FROM item_testers t
         WHERE t.seat = ?1 AND t.active = 1
           AND t.rowid = (SELECT MAX(q.rowid) FROM item_testers q WHERE q.item = t.item)
         ORDER BY t.item",
    )?;
    let rows = st.query_map(params![seat], |r| r.get(0))?;
    rows.collect()
}

fn works_in(c: &Connection, cell: &str, version: i64) -> rusqlite::Result<Option<Works>> {
    let body: Option<String> = c
        .query_row(
            "SELECT body_json FROM custom_cell_versions WHERE cell = ?1 AND version = ?2",
            params![cell, version],
            |r| r.get(0),
        )
        .optional()?;
    Ok(body.and_then(|b| works_of(&b)))
}

/// Who works `cell` at `version` in `item`: the one answer there is (module text). None: the
/// version is not there or does not read.
pub(super) fn cell_worker_in(
    c: &Connection,
    item: &str,
    cell: &str,
    version: i64,
) -> rusqlite::Result<Option<Worker>> {
    let Some(works) = works_in(c, cell, version)? else {
        return Ok(None);
    };
    let seat = match works {
        Works::Writer => writer_in(c, item)?,
        Works::Tester => tester_in(c, item)?,
    };
    Ok(Some(Worker { works, seat }))
}

/// The person's own cell that `key` is, or that the 問你 `key` guards: its key, its id, and
/// whether `key` is the 問你. Any other cell: none.
fn own_at(cells: &[Cell], key: &str) -> Option<(String, String, bool)> {
    let i = cells.iter().position(|c| c.key == key)?;
    if let Some((target, id)) = guarded_at(cells, i) {
        return Some((target.to_owned(), id.to_owned(), true));
    }
    let id = custom::custom_id_of(cells, key)?;
    Some((key.to_owned(), id.to_owned(), false))
}

/// Where `item` stands now.
pub(super) fn standing_in(c: &Connection, item: &str) -> rusqlite::Result<Standing> {
    let Some(id) = last_step_in(c, item)? else {
        return Ok(Standing::Elsewhere);
    };
    let Some(step) = step_in(c, &id)? else {
        return Ok(Standing::Unread);
    };
    let cells = version_in(c, &step.ruleset, Some(step.ruleset_version))?
        .and_then(|v| cells_of_json(&v.cells_json));
    let Some(cells) = cells.filter(|all| all.iter().any(|c| c.key == step.to_cell)) else {
        return Ok(Standing::Unread);
    };
    let Some((key, cell, asked)) = own_at(&cells, &step.to_cell) else {
        return Ok(Standing::Elsewhere);
    };
    let version: Option<i64> = if asked {
        latest_in(c, &cell)?.map(|v| v.version)
    } else {
        c.query_row(
            "SELECT version FROM step_customs WHERE step = ?1 AND cell = ?2",
            params![id, cell],
            |r| r.get(0),
        )
        .optional()?
    };
    let works = match version {
        Some(v) => works_in(c, &cell, v)?,
        None => None,
    };
    let (Some(version), Some(works)) = (version, works) else {
        return Ok(Standing::Unread);
    };
    Ok(Standing::Own(Stand {
        step: id,
        key,
        cell,
        version,
        asked,
        works,
    }))
}

/// Whether the step `step` was ever said `not_ok`: it takes no place any more, and no `ok`.
pub(super) fn said_no_in(c: &Connection, step: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM cell_reports WHERE step = ?1 AND result = 'not_ok')",
        params![step],
        |r| r.get(0),
    )
}

/// The refusal of a yes before a cell nobody is named to work.
pub(super) fn nobody_works(works: Works) -> FlowRefused {
    match works {
        Works::Writer => said(
            409,
            "no_writer",
            "nobody is named to write this task",
            false,
        ),
        Works::Tester => said(409, "no_tester", "nobody is named to test this task", false),
    }
}

/// The tasks that take `seat`'s place as a tester now ([`busy_in`]'s one definition): not put
/// aside, not waiting for its tester where it stands, standing in its test cell or at the 問你
/// before it, that step not said `not_ok`. One whose place does not read counts (R25).
///
/// Of those at a 問你 one takes the place at most: none while a task is in the cell, else the one
/// that came there first. A cell given to the tester while two tasks stand at its 問你 would
/// have each wait for the other (afb95 L2).
pub(super) fn busy_in(c: &Connection, seat: &str) -> rusqlite::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut asked: Option<(i64, String)> = None;
    for item in tested_by_in(c, seat)? {
        if aside_in(c, &item)? {
            continue;
        }
        let takes = match standing_in(c, &item)? {
            Standing::Elsewhere => false,
            Standing::Own(s) => {
                let waits = wait_in(c, &item)?.is_some_and(|w| w.step == s.step);
                let takes = s.works == Works::Tester && !waits && !said_no_in(c, &s.step)?;
                if takes && s.asked {
                    let at = step_place_in(c, &s.step)?;
                    if asked.as_ref().is_none_or(|(first, _)| at < *first) {
                        asked = Some((at, item));
                    }
                    continue;
                }
                takes
            }
            Standing::Unread => true,
        };
        if takes {
            out.push(item);
        }
    }
    if out.is_empty() {
        out.extend(asked.map(|(_, item)| item));
    }
    Ok(out)
}

/// Where the step `step` is in the order all steps were written in.
fn step_place_in(c: &Connection, step: &str) -> rusqlite::Result<i64> {
    let q = "SELECT rowid FROM steps WHERE id = ?1";
    c.query_row(q, params![step], |r| r.get(0))
}

/// Whether a task may enter a cell now ([`room_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// It may: the place is free, or the cell is not a tester's.
    Free,
    /// Nobody is named to test the task.
    NoTester,
    /// Another task has the tester's place.
    Busy,
    /// The cell was said `not_ok` on the latest done, by whoever worked it.
    Failed,
    /// This tester said `not_ok` to [`TESTED_DONES_MAX`] dones of the task: the person decides.
    TooMany,
}

impl Room {
    /// What the person's yes is refused for when there is none.
    pub(super) fn refused(self) -> Option<FlowRefused> {
        let (code, message) = match self {
            Room::Free => return None,
            Room::NoTester => return Some(nobody_works(Works::Tester)),
            Room::Busy => (
                "tester_busy",
                "the seat that tests this task has another one to test first",
            ),
            Room::Failed => (
                "failed_on_this_done",
                "this cell was said not ok on this done; it is tested again on the next one",
            ),
            Room::TooMany => (
                "too_many_failed",
                "this seat said not ok to too many dones of the task: name another one",
            ),
        };
        Some(said(409, code, message, false))
    }
}

/// The tester's cell that `to` of `cells` is, or is the 問你 before, for `item`: its key, the
/// person's cell by it, and the seat named to test the task (none: nobody). Any other cell: none;
/// so is one that does not read, the other checks' to say (the task is stopped inside it, its
/// place taken: [`Standing::Unread`]).
fn tested_at_in(
    c: &Connection,
    item: &str,
    cells: &[Cell],
    to: &str,
) -> rusqlite::Result<Option<(String, String, Option<String>)>> {
    let Some((key, cell, _)) = own_at(cells, to) else {
        return Ok(None);
    };
    let Some(v) = latest_in(c, &cell)? else {
        return Ok(None);
    };
    let worker = cell_worker_in(c, item, &cell, v.version)?;
    let tests = worker.filter(|w| w.works == Works::Tester);
    Ok(tests.map(|w| (key, cell, w.seat)))
}

/// Whether `item` may enter the cell `to` of `cells`: one that is the tester's, or the 問你 before
/// it, needs a tester named whose place no other task has, and a done this cell was not said
/// `not_ok` on by anyone, of a task this tester did not say it to [`TESTED_DONES_MAX`] of already
/// (nothing could be reported there, and the place would be taken for good). Any other cell:
/// always.
pub(super) fn room_in(
    c: &Connection,
    item: &str,
    cells: &[Cell],
    to: &str,
) -> rusqlite::Result<Room> {
    let Some((key, cell, seat)) = tested_at_in(c, item, cells, to)? else {
        return Ok(Room::Free);
    };
    let Some(seat) = seat else {
        return Ok(Room::NoTester);
    };
    if let Some(done) = latest_done_in(c, item)? {
        // left out by the person (§5) it is not gone into, so what was said there holds nothing
        let left_out = not_runs::left_out_in(c, item, cells, &key)?;
        if !left_out && failed_at_in(c, item, &key, Some(&cell), &done.id)? {
            return Ok(Room::Failed);
        }
        if dones_failed_in(c, item, &seat)? >= TESTED_DONES_MAX {
            return Ok(Room::TooMany);
        }
    }
    let mine = busy_in(c, &seat)?.iter().all(|i| i == item);
    Ok(if mine { Room::Free } else { Room::Busy })
}

/// What becomes of a step that asks for room in its own transaction ([`room_of_in`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Enter {
    Goes,
    /// No room in the cell of this key: the task waits where it stands ([`hold_in`]).
    Waits(String),
    /// Another seat tests the task than the one its time would begin for (18992 on 2e77ccee8 N3),
    /// or the person left the cell out, or has one run the step goes past.
    Stale,
}

/// Whether the step of `w` enters its cell now ([`room_in`]).
pub(super) fn room_of_in(tx: &Transaction<'_>, w: &StepWrite) -> rusqlite::Result<Enter> {
    let s = &w.step;
    let cells = version_in(tx, &s.ruleset, Some(s.ruleset_version))?
        .and_then(|v| cells_of_json(&v.cells_json));
    // a rulebook that does not read is the other checks' to say: no test cell is known of it
    let Some(cells) = cells else {
        return Ok(Enter::Goes);
    };
    let filed = w.tested.is_none() || latest_done_in(tx, &s.item)?.map(|d| d.id) == w.tested;
    // the other way round: one it goes past is run after all (afb95 on 2a331a2e4 L1)
    let out = not_runs::not_runs_in(tx, &s.item, &cells, !filed)?;
    if !w.over.iter().all(|k| out.iter().any(|n| n.cell == *k)) {
        return Ok(Enter::Stale);
    }
    let Some((key, _, seat)) = tested_at_in(tx, &s.item, &cells, &s.to_cell)? else {
        return Ok(Enter::Goes);
    };
    // left out since the step was planned (2.4.6 §5): its next cell is looked for again
    if out.iter().any(|n| n.cell == key) {
        return Ok(Enter::Stale);
    }
    let Some(seat) = seat else {
        return Ok(Enter::Waits(key));
    };
    if room_in(tx, &s.item, &cells, &s.to_cell)? != Room::Free {
        return Ok(Enter::Waits(key));
    }
    let its = |o: &NewSpan| o.who.strip_prefix("seat:") == Some(seat.as_str());
    Ok(if w.open.iter().all(its) {
        Enter::Goes
    } else {
        Enter::Stale
    })
}

/// Whether the step of `w` is none the task may take now: where it stands its latest done waits to
/// be tested ([`WAIT_AGAIN`]), and it is neither that done's own step ([`StepWrite::tested`]) nor
/// one back to the writing. Any other would end the wait and leave the done untested: a 補審, a
/// review of its small item, a step kept for room on the disk since before it (afb95 on 5b0e160f4 M1).
pub(super) fn kept_here_in(tx: &Transaction<'_>, w: &StepWrite) -> rusqlite::Result<bool> {
    let s = &w.step;
    let waits = wait_in(tx, &s.item)?.filter(|o| o.why == WAIT_AGAIN);
    if waits.is_none_or(|o| w.after.as_ref() != Some(&o.step)) {
        return Ok(false);
    }
    if w.tested.is_some() {
        return Ok(latest_done_in(tx, &s.item)?.map(|d| d.id) != w.tested);
    }
    let cells = version_in(tx, &s.ruleset, Some(s.ruleset_version))?
        .and_then(|v| cells_of_json(&v.cells_json));
    let to = cells.and_then(|all| all.into_iter().find(|c| c.key == s.to_cell));
    Ok(!to.is_some_and(|c| matches!(c.kind.as_str(), "code" | "plan")))
}

/// The step of `w` has no room in the tester's cell `to`: the wait is written in its place, by the
/// same transaction, and the spans it ends are ended; none begins. `again` when the step is a
/// done's own (it is tested from the first cell on), else `next`. `false`: the task has no step to
/// wait at, or a span to end no longer runs.
pub(super) fn hold_in(tx: &Transaction<'_>, w: &StepWrite, to: String) -> Result<bool> {
    let Some(step) = &w.after else {
        return Ok(false);
    };
    let s = &w.step;
    let done = latest_done_in(tx, &s.item)?.map(|d| d.id);
    let again = w.tested.is_some();
    let wait = TesterWait {
        id: s.id.clone(),
        item: s.item.clone(),
        step: step.clone(),
        done,
        from: s.from_cell.clone(),
        to,
        seat: tester_in(tx, &s.item)?,
        why: if again { WAIT_AGAIN } else { WAIT_NEXT }.to_owned(),
        at: s.at.clone(),
    };
    put_wait_in(tx, &wait)?;
    Ok(chain_in(tx, &w.close, &[])? == SpanWrite::Done)
}

/// A step of `item` is written: the wait it had open, if any, is over.
pub(super) fn went_in(tx: &Transaction<'_>, item: &str, at: &str) -> rusqlite::Result<()> {
    if let Some(open) = wait_in(tx, item)? {
        end_wait_in(tx, &open.id, "went", at)?;
    }
    Ok(())
}

/// Whether `item` waits for its tester at the step `step`: what is done there is done, and no
/// report of it is taken (18992 on 2e77ccee8 N4).
pub(super) fn waits_here_in(
    c: &Connection,
    item: &str,
    step: &str,
) -> rusqlite::Result<Option<FlowRefused>> {
    let waits = wait_in(c, item)?.is_some_and(|w| w.step == step);
    Ok(waits.then(|| {
        said(
            409,
            "waits_for_tester",
            "the task waits here for its tester; nothing is reported or answered meanwhile",
            false,
        )
    }))
}

/// The seat the yes before the step `step` of `item` was given for: `None` no yes there, `Some`
/// the seat kept (none kept: a yes from before [`V_TESTERS`]).
pub(super) fn yes_seat_in(
    c: &Connection,
    item: &str,
    step: &str,
) -> rusqlite::Result<Option<Option<String>>> {
    let before: Option<String> = c
        .query_row(
            "SELECT id FROM steps WHERE item = ?1
               AND rowid < (SELECT rowid FROM steps WHERE id = ?2)
             ORDER BY rowid DESC LIMIT 1",
            params![item, step],
            |r| r.get(0),
        )
        .optional()?;
    let Some(before) = before else {
        return Ok(None);
    };
    c.query_row(
        "SELECT (SELECT s.seat FROM guard_seats s WHERE s.step = g.step)
         FROM guard_answers g WHERE g.step = ?1",
        params![before],
        |r| r.get(0),
    )
    .optional()
}

/// Whether the yes before the cell `step` entered is to `worker`: no yes there asks for none, one
/// kept with no seat is the writer's only.
pub(super) fn yes_is_to_in(
    c: &Connection,
    item: &str,
    step: &str,
    worker: &Worker,
) -> rusqlite::Result<bool> {
    Ok(match yes_seat_in(c, item, step)? {
        None => true,
        Some(None) => worker.works == Works::Writer,
        Some(kept) => kept == worker.seat,
    })
}

/// How many dones of `item`, handed in by its writer now, `seat` said `not_ok` to (做法 r9 §4: a
/// tester says it once a done, and another tester or another writer counts from the start).
/// `tickets.who` is the seat's bare id ([`super::Filer::who`]), where a span's is `seat:<id>`.
fn dones_failed_in(c: &Connection, item: &str, seat: &str) -> rusqlite::Result<i64> {
    let writer = writer_in(c, item)?;
    c.query_row(
        "SELECT COUNT(DISTINCT d.done) FROM cell_reports r
         JOIN report_dones d ON d.report = r.id
         JOIN tickets t ON t.id = d.done
         WHERE r.item = ?1 AND r.seat = ?2 AND r.result = 'not_ok' AND t.who = ?3",
        params![item, seat, writer],
        |r| r.get(0),
    )
}

/// Whether the cell `key` of `item`, the person's `cell` (none: whichever was by that key), was
/// said `not_ok` on `done`, in whatever step it was entered.
fn failed_at_in(
    c: &Connection,
    item: &str,
    key: &str,
    cell: Option<&str>,
    done: &str,
) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM steps s
         JOIN cell_reports r ON r.step = s.id AND r.result = 'not_ok'
         JOIN report_dones d ON d.report = r.id AND d.done = ?3
         WHERE s.item = ?1 AND s.to_cell = ?2 AND (?4 IS NULL OR r.cell = ?4))",
        params![item, key, done, cell],
        |r| r.get(0),
    )
}

/// [`failed_at_in`] of the cell the step `step` entered.
pub(super) fn failed_on_in(c: &Connection, step: &str, done: &str) -> rusqlite::Result<bool> {
    let Some(s) = step_in(c, step)? else {
        return Ok(false);
    };
    let cells = version_in(c, &s.ruleset, Some(s.ruleset_version))?
        .and_then(|v| cells_of_json(&v.cells_json));
    let cell = cells.and_then(|all| own_at(&all, &s.to_cell));
    let cell = cell.as_ref().map(|(_, id, _)| id.as_str());
    failed_at_in(c, &s.item, &s.to_cell, cell, done)
}

/// The done the step `step` was entered to test: the one the person's yes before it was about,
/// else the last one filed when it was entered.
fn done_tested_in(c: &Connection, item: &str, step: &str) -> rusqlite::Result<Option<String>> {
    let yes: Option<Option<String>> = c
        .query_row(
            "SELECT g.done FROM guard_answers g WHERE g.step =
               (SELECT b.id FROM steps b WHERE b.item = ?1
                  AND b.rowid < (SELECT rowid FROM steps WHERE id = ?2)
                ORDER BY b.rowid DESC LIMIT 1)",
            params![item, step],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(done) = yes {
        return Ok(done);
    }
    c.query_row(
        "SELECT t.id FROM tickets t WHERE t.item = ?1 AND t.kind = 'done'
           AND t.at <= (SELECT at FROM steps WHERE id = ?2)
         ORDER BY t.rowid DESC LIMIT 1",
        params![item, step],
        |r| r.get(0),
    )
    .optional()
}

/// What a tester's report is refused for besides what a writer's is: the cell was said `not_ok`
/// on this done (409 `failed_on_this_done`); this step was said `not_ok`, whatever was handed in
/// since (409 `step_failed`: it has no place any more, and is tested again in a new step); a done
/// was filed after the step (409 `work_changed`: what was tested is another one).
pub(super) fn report_refused_in(
    c: &Connection,
    r: &custom::CellReportRow,
    done: Option<&str>,
) -> rusqlite::Result<Option<FlowRefused>> {
    let Some(done) = done else {
        return Ok(Some(FlowRefused::NoDoneTicket));
    };
    if failed_on_in(c, &r.step, done)? {
        return Ok(Some(said(
            409,
            "failed_on_this_done",
            "this cell was said not ok on this done; it is tested again on the next one",
            false,
        )));
    }
    if said_no_in(c, &r.step)? {
        return Ok(Some(said(
            409,
            "step_failed",
            "this step was said not ok; the new done is tested in a new step",
            false,
        )));
    }
    if done_tested_in(c, &r.item, &r.step)?.as_deref() != Some(done) {
        return Ok(Some(said(
            409,
            "work_changed",
            "the task was handed in again after this step; the new done is tested again",
            false,
        )));
    }
    Ok(None)
}

const WAIT_SELECT: &str = "SELECT id, item, step, done, from_cell, to_cell, seat, why, at
                           FROM tester_waits";

fn wait_from(r: &Row<'_>) -> rusqlite::Result<TesterWait> {
    Ok(TesterWait {
        id: r.get(0)?,
        item: r.get(1)?,
        step: r.get(2)?,
        done: r.get(3)?,
        from: r.get(4)?,
        to: r.get(5)?,
        seat: r.get(6)?,
        why: r.get(7)?,
        at: r.get(8)?,
    })
}

const OPEN_WAIT: &str =
    "NOT EXISTS (SELECT 1 FROM tester_wait_ends e WHERE e.wait = tester_waits.id)";

/// The wait `item` has open, if any (one at most: [`put_wait_in`]).
pub(super) fn wait_in(c: &Connection, item: &str) -> rusqlite::Result<Option<TesterWait>> {
    c.query_row(
        &format!("{WAIT_SELECT} WHERE item = ?1 AND {OPEN_WAIT} ORDER BY rowid DESC LIMIT 1"),
        params![item],
        wait_from,
    )
    .optional()
}

fn end_wait_in(tx: &Transaction<'_>, wait: &str, why: &str, at: &str) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO tester_wait_ends (wait, why, at) VALUES (?1, ?2, ?3)",
        params![wait, why, at],
    )?;
    Ok(())
}

/// Keep the wait `w`. The one open before it is ended, `another`; the same one asked for again (a
/// second review that passed, say) stays as it is, with its turn.
fn put_wait_in(tx: &Transaction<'_>, w: &TesterWait) -> rusqlite::Result<()> {
    if let Some(open) = wait_in(tx, &w.item)? {
        let same = (&open.step, &open.done, &open.to, &open.why);
        if same == (&w.step, &w.done, &w.to, &w.why) {
            return Ok(());
        }
        end_wait_in(tx, &open.id, "another", &w.at)?;
    }
    tx.execute(
        "INSERT INTO tester_waits (id, item, step, done, from_cell, to_cell, seat, why, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![w.id, w.item, w.step, w.done, w.from, w.to, w.seat, w.why, w.at],
    )?;
    Ok(())
}

/// The task of `wait` waits where it stands, and the spans it leaves end; `false`: another seat
/// tests it than was read, or a span to end no longer runs.
pub(super) fn hand_over_in(
    tx: &Transaction<'_>,
    wait: &TesterWait,
    leaves: &Leaves,
) -> Result<bool> {
    if tester_in(tx, &wait.item)? != leaves.seat {
        return Ok(false);
    }
    put_wait_in(tx, wait)?;
    Ok(chain_in(tx, &leaves.close, &[])? == SpanWrite::Done)
}

/// The flow's file at one moment: what the gate on a seat's tool reads is read in one read
/// transaction ([`FlowDb::at_once`]), so the task it picks, the cell it stands in and the person's
/// yes are of one another (做法 r9 §1, afb95).
pub struct Moment<'a>(&'a Connection);

impl Moment<'_> {
    /// [`FlowDb::seat_tasks_open`].
    pub fn seat_tasks_open(&self, seat: &str) -> Result<Vec<String>> {
        Ok(custom::tasks_named_in(self.0, seat)?.0)
    }

    /// The tasks a seat is named on that are put aside, not accepted.
    pub fn seat_tasks_aside(&self, seat: &str) -> Result<Vec<String>> {
        Ok(custom::tasks_named_in(self.0, seat)?.1)
    }

    /// The tasks `seat` is named to test now, ended or not.
    pub fn tested_by(&self, seat: &str) -> Result<Vec<String>> {
        Ok(tested_by_in(self.0, seat)?)
    }

    /// [`FlowDb::tester_busy`].
    pub fn tester_busy(&self, seat: &str) -> Result<Vec<String>> {
        Ok(busy_in(self.0, seat)?)
    }

    pub fn cell_worker(&self, item: &str, cell: &str, version: i64) -> Result<Option<Worker>> {
        Ok(cell_worker_in(self.0, item, cell, version)?)
    }

    /// [`yes_is_to_in`].
    pub fn yes_is_to(&self, item: &str, step: &str, worker: &Worker) -> Result<bool> {
        Ok(yes_is_to_in(self.0, item, step, worker)?)
    }

    pub fn last_step(&self, item: &str) -> Result<Option<StepRow>> {
        let last = last_steps_sql(1);
        let row = self.0.query_row(&last, params![item], step_from);
        Ok(row.optional()?)
    }

    pub fn steps_of(&self, item: &str) -> Result<Vec<StepRow>> {
        let mut st = self.0.prepare(&steps_sql())?;
        let rows = st.query_map(params![item], step_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn rulebook_version(
        &self,
        book: &str,
        version: Option<i64>,
    ) -> Result<Option<RulebookVersion>> {
        Ok(version_in(self.0, book, version)?)
    }

    pub fn step_custom(&self, step: &str) -> Result<Option<(String, i64)>> {
        Ok(custom::step_version_in(self.0, step)?)
    }

    pub fn custom_version(
        &self,
        cell: &str,
        version: i64,
    ) -> Result<Option<custom::CustomVersionRow>> {
        Ok(custom::one_version_in(self.0, cell, version)?)
    }

    pub fn guard_answer(&self, step: &str) -> Result<Option<custom::GuardAnswerRow>> {
        Ok(custom::answer_in(self.0, step)?)
    }

    pub fn latest_done(&self, item: &str) -> Result<Option<TicketRow>> {
        Ok(latest_done_in(self.0, item)?)
    }

    pub fn run_mode(&self, run: &str) -> Result<Option<dry::RunMode>> {
        Ok(dry::mode_in(self.0, run)?)
    }
}

impl FlowDb {
    /// What `f` reads, all of one moment ([`Moment`]).
    pub fn at_once<T>(&self, f: impl FnOnce(&Moment<'_>) -> Result<T>) -> Result<T> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        f(&Moment(&tx))
    }

    /// Who works the person's own cell a step of `item` to `key` goes to, or the one after the
    /// 問你 `key`: by the latest version of the rulebook `book` and of the cell, the ones such a
    /// step is written with. Any other cell, or one that does not read: none.
    pub fn cell_worker_to(&self, item: &str, book: &str, key: &str) -> Result<Option<Worker>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        let Some((_, cell, _)) = cells.and_then(|all| own_at(&all, key)) else {
            return Ok(None);
        };
        let Some(v) = latest_in(&tx, &cell)? else {
            return Ok(None);
        };
        Ok(cell_worker_in(&tx, item, &cell, v.version)?)
    }

    /// The seat that tests `item` now (none: nobody is named).
    pub fn tester(&self, item: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(tester_in(&c, item)?)
    }

    /// The keys of the cells of the rulebook `book` a tester works, in its order, by the latest
    /// versions; one that does not read is not among them.
    pub fn tested_cells(&self, book: &str) -> Result<Vec<String>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        let cells = cells.unwrap_or_default();
        let mut out = Vec::new();
        for c in &cells {
            let Some(id) = custom::custom_id_of(&cells, &c.key) else {
                continue;
            };
            let works = latest_in(&tx, id)?.and_then(|v| works_of(&v.body_json));
            if works == Some(Works::Tester) {
                out.push(c.key.clone());
            }
        }
        Ok(out)
    }

    /// The tasks `seat` is named to test now, ended or not.
    pub fn tested_by(&self, seat: &str) -> Result<Vec<String>> {
        let c = self.read()?;
        Ok(tested_by_in(&c, seat)?)
    }

    /// Whether the step `step` was ever said `not_ok` ([`said_no_in`]).
    pub fn said_no(&self, step: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(said_no_in(&c, step)?)
    }

    /// What a naming of another tester of `item` is planned on now: its spans are the caller's.
    pub fn tester_leaves(&self, item: &str) -> Result<Leaves> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        Ok(Leaves {
            seat: tester_in(&tx, item)?,
            step: last_step_in(&tx, item)?,
            close: Vec::new(),
        })
    }

    /// Every seat that is named to test a task now, each once.
    pub fn testers_now(&self) -> Result<Vec<String>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT DISTINCT t.seat FROM item_testers t WHERE t.active = 1
               AND t.rowid = (SELECT MAX(q.rowid) FROM item_testers q WHERE q.item = t.item)",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Whether a cell of the task was said `not_ok` on the done `done`.
    pub fn done_failed(&self, done: &str) -> Result<bool> {
        let c = self.read()?;
        let failed = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM report_dones d
             JOIN cell_reports r ON r.id = d.report AND r.result = 'not_ok'
             WHERE d.done = ?1)",
            params![done],
            |r| r.get(0),
        )?;
        Ok(failed)
    }

    /// Whether no step was made for the latest done of `item` yet: one held for room on the disk,
    /// or for the person's answer, say. No done: there is nothing to walk.
    pub fn done_not_walked(&self, item: &str) -> Result<bool> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some(done) = latest_done_in(&tx, item)? else {
            return Ok(false);
        };
        let walked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM steps WHERE item = ?1 AND ticket = ?2)",
            params![item, done.id],
            |r| r.get(0),
        )?;
        Ok(!walked)
    }

    /// What the tester of `item` said of its latest done when it said not ok where the task stands
    /// (做法 r11 §6); none: nothing said so, or another done was handed in since.
    pub fn failed_test(&self, item: &str) -> Result<Option<CellReportRow>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Standing::Own(at) = standing_in(&tx, item)? else {
            return Ok(None);
        };
        let Some(done) = latest_done_in(&tx, item)?.filter(|_| at.works == Works::Tester) else {
            return Ok(None);
        };
        let last = last_report_in(&tx, &at.step)?.filter(|r| r.result != REPORT_OK);
        let Some(mut said) = last.filter(|_| !at.asked) else {
            return Ok(None);
        };
        if !failed_on_in(&tx, &at.step, &done.id)? {
            return Ok(None);
        }
        // a row of one that said not ok names no done: it is kept beside it (`report_dones`)
        said.done = Some(done.id);
        Ok(Some(said))
    }

    /// The wait `item` has open at the step it stands at.
    pub fn tester_wait(&self, item: &str) -> Result<Option<TesterWait>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let last = last_step_in(&tx, item)?;
        Ok(wait_in(&tx, item)?.filter(|w| last.as_ref() == Some(&w.step)))
    }

    /// [`cell_worker_in`], read in one transaction.
    pub fn cell_worker(&self, item: &str, cell: &str, version: i64) -> Result<Option<Worker>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        Ok(cell_worker_in(&tx, item, cell, version)?)
    }

    /// Whether the yes before the cell the step `step` of `item` entered is to the seat that works
    /// it now ([`yes_is_to_in`]). A step into no cell of the person's own: there is none to ask.
    pub fn yes_stands(&self, item: &str, step: &str) -> Result<bool> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some((cell, version)) = custom::step_version_in(&tx, step)? else {
            return Ok(true);
        };
        Ok(match cell_worker_in(&tx, item, &cell, version)? {
            Some(w) => yes_is_to_in(&tx, item, step, &w)?,
            None => false,
        })
    }

    /// Where `item` stands, read in one transaction.
    pub fn standing(&self, item: &str) -> Result<Standing> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        Ok(standing_in(&tx, item)?)
    }

    /// The tasks that take `seat`'s place as a tester now ([`busy_in`]).
    pub fn tester_busy(&self, seat: &str) -> Result<Vec<String>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        Ok(busy_in(&tx, seat)?)
    }

    /// Whether `seat` writes or reviews `item` now, so it may not test it ([`has_role_in`]).
    pub fn writes_or_reviews(&self, item: &str, seat: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(has_role_in(&c, item, seat)?)
    }

    /// Every wait for a tester that is open, the first begun first.
    pub fn tester_waits_open(&self) -> Result<Vec<TesterWait>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{WAIT_SELECT} WHERE {OPEN_WAIT} ORDER BY rowid"))?;
        let rows = st.query_map([], wait_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Whether `item` may enter the cell `to` of the rulebook `book` now ([`room_in`]), by the
    /// latest versions.
    pub fn tester_room(&self, item: &str, book: &str, to: &str) -> Result<Room> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let cells = version_in(&tx, book, None)?.and_then(|v| cells_of_json(&v.cells_json));
        Ok(match cells {
            Some(all) => room_in(&tx, item, &all, to)?,
            None => Room::Free,
        })
    }

    /// Name the seat that tests a task, or take it off (`active` false), in one IMMEDIATE
    /// transaction (做法 r9 §1): one that writes or reviews the task is 409 `tester_has_role`.
    /// While the task stands in its test cell or at the 問你 before it, another seat than now is
    /// written with a wait where it stands (做法 r11 §1): the place and the yes of the seat before
    /// are gone with it, its spans `leaves.close` end, and the task enters the cell again, asked about
    /// again, when there is room. One that waits already has no place: only the name is written,
    /// its wait as it was. Where it stands not read: 409 `cannot_check` (R25: a yes for the seat
    /// before would count again once it reads). Planned on another tester or another step than
    /// there are now ([`Leaves`]), it is planned again: 409 `step_moved`, so no span of the seat
    /// before is missed.
    pub fn tester_assign(
        &self,
        r: TesterRow,
        leaves: Leaves,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TesterRow) -> String + Send + 'static,
    ) -> Result<Wrote<TesterRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if item_in(&tx, &r.item)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            }
            if r.active && has_role_in(&tx, &r.item, &r.seat)? {
                let why = said(
                    409,
                    "tester_has_role",
                    "this seat writes or reviews the task: another one tests it",
                    false,
                );
                return refused(tx, &key, keep, why);
            }
            let now = tester_in(&tx, &r.item)?;
            if now != leaves.seat || last_step_in(&tx, &r.item)? != leaves.step {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            let next = r.active.then(|| r.seat.clone());
            // taking off a seat that does not test the task changes nothing of it
            let other = now != next && (r.active || now.as_ref() == Some(&r.seat));
            let left = match standing_in(&tx, &r.item)? {
                Standing::Own(s) if s.works == Works::Tester => {
                    let waits = wait_in(&tx, &r.item)?.is_some_and(|w| w.step == s.step);
                    // one said not ok has no place to leave: it waits for its next done
                    (!waits && !said_no_in(&tx, &s.step)?).then_some(s)
                }
                Standing::Own(_) | Standing::Elsewhere => None,
                Standing::Unread if other => {
                    let why = said(
                        409,
                        "cannot_check",
                        "where this task stands could not be read; nobody is named meanwhile",
                        false,
                    );
                    return refused(tx, &key, keep, why);
                }
                Standing::Unread => None,
            };
            if other {
                tx.execute(
                    "INSERT INTO item_testers (id, item, seat, active, set_by, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![r.id, r.item, r.seat, r.active, r.set_by, r.at],
                )?;
            }
            if let Some(stand) = left.filter(|_| other) {
                let at = step_in(&tx, &stand.step)?;
                let wait = TesterWait {
                    id: r.id.clone(),
                    item: r.item.clone(),
                    done: latest_done_in(&tx, &r.item)?.map(|d| d.id),
                    from: at.map(|s| s.to_cell).unwrap_or_default(),
                    to: stand.key,
                    step: stand.step,
                    seat: next,
                    why: WAIT_AGAIN.to_owned(),
                    at: r.at.clone(),
                };
                put_wait_in(&tx, &wait)?;
            }
            if other && chain_in(&tx, &leaves.close, &[])? != SpanWrite::Done {
                // nothing kept, the name neither: the transaction is dropped
                return Ok(Wrote::Refused(FlowRefused::StepMoved));
            }
            keep_in(&tx, &key, &answer(&r))?;
            tx.commit()?;
            Ok(Wrote::New(r))
        })
    }
}

/// Whether `seat` writes or reviews `item` now.
pub(super) fn has_role_in(c: &Connection, item: &str, seat: &str) -> rusqlite::Result<bool> {
    for role in [Role::Write, Role::Review] {
        if seats_in(c, item, role)?.iter().any(|s| s == seat) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::custom::{CellReport, CustomEdit, GuardPass, NewCustom};
    use super::not_runs::{NotRunOf, NotRunRow, NotRunWrite};
    use super::*;

    const AT: &str = "2026-12-13T01:00:00.000Z";
    const TESTED: &str = r#"{"name":"Try it","todo":"run it","worker":"tester"}"#;
    const WRITTEN: &str = r#"{"name":"Note it","todo":"write it down"}"#;

    fn private(p: &Path) -> io::Result<()> {
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p);
        new.map(|_| ())
    }

    fn open_at(p: &Path) -> FlowDb {
        match FlowDb::open(p, &private) {
            Ok(db) => db,
            Err(e) => panic!("open: {e}"),
        }
    }

    fn key(k: &str) -> ReqKey {
        ReqKey {
            who: "page:1".into(),
            req_key: k.into(),
            body_sha: format!("sha-{k}"),
            at: AT.into(),
        }
    }

    fn no_keep(_: &FlowRefused) -> Option<String> {
        None
    }

    /// What a write came to, as one word: its refusal's code, or `new`.
    fn code<T: std::fmt::Debug>(w: Wrote<T>) -> String {
        match w {
            Wrote::Refused(FlowRefused::Answer { body, .. }) => {
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                v["code"].as_str().unwrap_or_default().to_owned()
            }
            Wrote::Refused(other) => format!("{other:?}"),
            Wrote::New(_) => "new".to_owned(),
            other => format!("{other:?}"),
        }
    }

    /// Tasks i1 to i3 of p1, each written by its own seat (`seat_w1` …) and handed in (`d1` …), and
    /// 一般開發 v2: after 交完成單 `note` (the writer's), then the 問你 `g` and `try` (the tester's).
    struct Flow {
        _dir: tempfile::TempDir,
        path: PathBuf,
        db: FlowDb,
    }

    fn flow() -> Flow {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(FLOW_FILE);
        let db = open_at(&path);
        let f = Flow {
            _dir: dir,
            path,
            db,
        };
        f.raw()
            .execute_batch(
                "INSERT INTO projects (id, name, station, ruleset, rev, tree_rev, created_at)
                 VALUES ('p1', 'P', 'draft', 'builtin:general', 1, 1, 't');",
            )
            .expect("project");
        for n in 1..=3 {
            let item = format!(
                "INSERT INTO items (id, project, level, ord, name, how_to_test, rev)
                 VALUES ('i{n}', 'p1', 1, {n}, 'T{n}', 'look', 1);
                 INSERT INTO item_roles (id, item, role, seat, active, set_by, at)
                 VALUES ('w{n}', 'i{n}', 'write', 'seat_w{n}', 1, 'page:1', 't');"
            );
            f.raw().execute_batch(&item).expect("item");
            f.done(&format!("d{n}"), &format!("i{n}"));
        }
        for (cell, body) in [("cc_note", WRITTEN), ("cc_try", TESTED)] {
            let n = NewCustom {
                cell: cell.into(),
                name_key: cell.into(),
                body_json: body.into(),
                by: "page:1".into(),
                from: None,
            };
            let w = f.db.custom_create(n, key(cell), no_keep, |_| String::new());
            assert_eq!(code(w.expect("create")), "new");
        }
        let mut cells = builtin_cells(BUILTIN_GENERAL);
        let hand_in = cells.iter().position(|c| c.kind == "hand_in");
        let at = hand_in.expect("hand_in") + 1;
        let own = [
            ("note", "custom", aib_core::graph::CUSTOM_CELL, "cc_note"),
            ("g", "ask", aib_core::graph::GUARD_FOR, "try"),
            ("try", "custom", aib_core::graph::CUSTOM_CELL, "cc_try"),
        ];
        for (n, (cell, kind, set, to)) in own.into_iter().enumerate() {
            let c = Cell {
                key: cell.into(),
                kind: kind.into(),
                todo: Vec::new(),
                rules: Vec::new(),
                settings: vec![(set.to_owned(), Setting::Text(to.to_owned()))],
                exits: Exits::default(),
            };
            cells.insert(at + n, c);
        }
        let v = NewVersion {
            rulebook: RULEBOOK_GENERAL.into(),
            base_version: 1,
            cells: CellsFrom::Given(cells_json(&cells)),
            by: "page:1".into(),
        };
        let w = f.db.add_version(v, key("v2"), no_keep, |_| String::new());
        assert_eq!(code(w.expect("version")), "new");
        f
    }

    fn step_to(id: &str, item: &str, after: Option<&str>, to: &str) -> StepWrite {
        StepWrite {
            after: after.map(Into::into),
            step: StepRow {
                id: id.into(),
                item: item.into(),
                from_cell: "code".into(),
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
        }
    }

    impl Flow {
        fn raw(&self) -> Connection {
            let c = Connection::open(&self.path).expect("raw");
            c.busy_timeout(Duration::from_secs(5)).expect("busy");
            c
        }

        /// The done `id` of `item`, by the seat that writes it, as [`super::super::Filer::who`] has it.
        fn done(&self, id: &str, item: &str) {
            self.raw()
                .execute(
                    "INSERT INTO tickets (id, project, item, kind, who, body, at)
                     SELECT ?1, 'p1', ?2, 'done', seat, '{}', ?3
                     FROM item_roles WHERE item = ?2 AND role = 'write'",
                    params![id, item, AT],
                )
                .expect("done");
        }

        /// `cell`'s words are `body` from its next version on.
        fn edit(&self, cell: &str, body: &str) {
            let v = self.db.custom_version(cell, None).expect("read");
            let base = v.expect("a version").version;
            let e = CustomEdit {
                cell: cell.into(),
                base_version: base,
                name_key: cell.into(),
                body_json: body.into(),
                by: "page:1".into(),
            };
            let k = key(&format!("edit-{cell}-{base}"));
            let w = self.db.custom_edit(e, k, no_keep, |_| String::new());
            assert_eq!(code(w.expect("edit")), "new");
        }

        /// Whether the step was written: with no room the task waits in its place ([`hold_in`]).
        fn step(&self, id: &str, item: &str, after: Option<&str>, to: &str) -> bool {
            let mut w = step_to(id, item, after, to);
            let waits = self.db.tester_wait(item).expect("read");
            let again = waits.filter(|w| w.why == WAIT_AGAIN);
            w.tested = again.and_then(|w| w.done);
            let w = self.db.move_step(w);
            let kept = self.db.step(id).expect("read").is_some();
            assert!(w.expect("move") || !kept);
            kept
        }

        /// The ids of the waits that are open, the first begun first.
        fn waits(&self) -> Vec<String> {
            let open = self.db.tester_waits_open().expect("read");
            open.into_iter().map(|w| w.id).collect()
        }

        fn name_with(
            &self,
            id: &str,
            item: &str,
            seat: &str,
            active: bool,
            close: Vec<SpanClose>,
        ) -> String {
            let r = TesterRow {
                id: id.into(),
                item: item.into(),
                seat: seat.into(),
                active,
                set_by: "page:1".into(),
                at: AT.into(),
            };
            let mut leaves = self.db.tester_leaves(item).expect("read");
            leaves.close = close;
            let w = self
                .db
                .tester_assign(r, leaves, key(id), no_keep, |_| String::new());
            code(w.expect("assign"))
        }

        fn name(&self, id: &str, item: &str, seat: &str) -> String {
            self.name_with(id, item, seat, true, Vec::new())
        }

        fn off(&self, id: &str, item: &str, seat: &str) -> String {
            self.name_with(id, item, seat, false, Vec::new())
        }

        /// The person's yes at the 問你 `step` entered; the step into `try` is `to`.
        fn yes(&self, item: &str, step: &str, to: &str) -> String {
            let g = GuardPass {
                item: item.into(),
                guard_step: step.into(),
                step_id: to.into(),
                by: "page:1".into(),
                ..GuardPass::default()
            };
            let w = self.db.guard_pass(g, key(to), no_keep, |_| String::new());
            code(w.expect("yes"))
        }

        fn report(&self, id: &str, item: &str, step: &str, seat: &str, result: &str) -> String {
            let (cell, version) = self.db.step_custom(step).expect("read").expect("own");
            let row = CellReportRow {
                id: id.into(),
                step: step.into(),
                item: item.into(),
                cell,
                version,
                result: result.into(),
                said: "looked".into(),
                seat: seat.into(),
                done: None,
                at: AT.into(),
            };
            let r = CellReport {
                row,
                step: None,
                wait: None,
                not_ok_max: 20,
                run: None,
            };
            let w = self.db.cell_report(r, key(id), no_keep, |_| String::new());
            code(w.expect("report"))
        }
    }

    // TST1 (2.4.6 §1) the last one named tests the task and no other; one that writes or reviews it
    // never does, and the one that tests it is named to neither; one taken off leaves nobody
    #[test]
    fn a_task_has_one_tester_that_neither_writes_nor_reviews_it() {
        let f = flow();
        assert_eq!(f.db.tester("i1").expect("read"), None);
        let who = f.name("t0", "i1", "seat_w1");
        assert_eq!(who, "tester_has_role", "reason: writer_tests");
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert_eq!(f.name("t2", "i1", "seat_u"), "new");
        let now = f.db.tester("i1").expect("read");
        assert_eq!(now.as_deref(), Some("seat_u"), "reason: not_the_last");
        for (id, role) in [("r1", Role::Write), ("r2", Role::Review)] {
            let r = NewRole {
                id: id.into(),
                item: "i1".into(),
                role,
                seat: "seat_u".into(),
                active: true,
                set_by: "page:1".into(),
                at: AT.into(),
            };
            let w = f.db.assign(r, key(id), no_keep, |_| String::new());
            let got = code(w.expect("assign"));
            assert_eq!(got, "tester_has_role", "reason: tester_named {role:?}");
        }
        // one that does not test it any more is taken off: the one that does stays
        assert_eq!(f.off("t3", "i1", "seat_t"), "new");
        let now = f.db.tester("i1").expect("read");
        assert_eq!(now.as_deref(), Some("seat_u"), "reason: another_taken_off");
        assert_eq!(f.off("t4", "i1", "seat_u"), "new");
        assert_eq!(f.db.tester("i1").expect("read"), None, "reason: not_off");
        let c = f.raw();
        assert!(c.execute("DELETE FROM item_testers", []).is_err());
    }

    // TST2 (§1, R25) who works a cell is what the version given says, never the latest; a version
    // that is not there, or says a word nobody knows, is nobody's
    #[test]
    fn who_works_a_cell_is_what_its_version_says() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        let on = |cell: &str, v: i64| f.db.cell_worker("i1", cell, v).expect("read");
        let is = |works: Works, seat: &str| {
            Some(Worker {
                works,
                seat: Some(seat.into()),
            })
        };
        assert_eq!(on("cc_note", 1), is(Works::Writer, "seat_w1"));
        assert_eq!(on("cc_try", 1), is(Works::Tester, "seat_t"));
        f.edit("cc_try", WRITTEN);
        assert_eq!(on("cc_try", 1), is(Works::Tester, "seat_t"), "latest taken");
        assert_eq!(on("cc_try", 2), is(Works::Writer, "seat_w1"));
        assert_eq!(on("cc_try", 9), None, "reason: no_such_version");
        assert_eq!(works_of(r#"{"worker":"anyone"}"#), None);
        assert_eq!(works_of("not a body"), None);
        let open = f.db.seat_tasks_open("seat_t").expect("read");
        assert_eq!(open, ["i1"], "reason: the_gate_lets_it_past");
    }

    // TST3 (§1) a seat tests one task at a time: the step of a second one into its 問你 is not
    // written; `not_ok` and 先不做 free the place, a task that waits has none, and with nobody
    // named no task goes in
    #[test]
    fn a_tester_has_one_task_at_a_time() {
        let f = flow();
        assert!(!f.step("a0", "i1", None, "g"), "reason: nobody_named");
        for (id, item) in [("t1", "i1"), ("t2", "i2"), ("t3", "i3")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), ["i1"]);
        assert!(f.step("b1", "i2", None, "note"), "reason: writers_cell");
        assert!(!f.step("b2", "i2", Some("b1"), "g"), "reason: two_at_once");
        assert!(!f.step("b3", "i2", Some("b1"), "try"), "reason: past_g");
        // the task that has the place goes on with it
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        assert!(!f.step("b4", "i2", Some("b1"), "g"), "reason: place_lost");
        assert_eq!(f.report("r1", "i1", "a2", "seat_t", "not_ok"), "new");
        let none: [&str; 0] = [];
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), none);
        assert!(f.step("b2", "i2", Some("b1"), "g"), "reason: not_freed");
        let aside = "UPDATE items SET skip_at = 't', skip_why = 'later' WHERE id = 'i2'";
        f.raw().execute(aside, []).expect("aside");
        assert!(f.step("c1", "i3", None, "g"), "reason: aside_has_it");
        assert_eq!(f.name("t4", "i3", "seat_u"), "new");
        for seat in ["seat_t", "seat_u"] {
            let busy = f.db.tester_busy(seat).expect("read");
            assert_eq!(busy, none, "reason: a_wait_takes_it {seat}");
        }
    }

    // TST8 (§1, afb95 L2) a cell given to the tester while two tasks stand at its 問你: the first
    // one goes in, the other is asked after it, and neither stays there for good
    #[test]
    fn two_tasks_at_one_ask_are_tested_one_after_the_other() {
        let f = flow();
        f.edit("cc_try", WRITTEN);
        for (id, item) in [("t1", "i1"), ("t2", "i2")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("b1", "i2", None, "g"));
        assert!(f.step("a1", "i1", None, "g"));
        f.edit("cc_try", TESTED);
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), ["i2"]);
        assert_eq!(f.yes("i1", "a1", "a2"), "tester_busy", "reason: both_in");
        assert_eq!(f.yes("i2", "b1", "b2"), "new", "reason: both_wait");
        assert_eq!(f.yes("i1", "a1", "a3"), "tester_busy", "reason: second_in");
        assert_eq!(f.report("r1", "i2", "b2", "seat_t", "not_ok"), "new");
        assert_eq!(f.yes("i1", "a1", "a4"), "new", "reason: stays_for_good");
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), ["i1"]);
    }

    // TST9 (§1, afb95 L1) the yes is written for the seat and the version looked at only, and for
    // nobody when nobody is named
    #[test]
    fn the_yes_is_for_the_seat_that_was_looked_at() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        let yes = |k: &str, seat: &str, version: i64| {
            let g = GuardPass {
                item: "i1".into(),
                guard_step: "a1".into(),
                step_id: k.into(),
                by: "page:1".into(),
                checked: Some((seat.into(), version)),
                ..GuardPass::default()
            };
            let w = f.db.guard_pass(g, key(k), no_keep, |_| String::new());
            code(w.expect("yes"))
        };
        assert_eq!(yes("y1", "seat_u", 1), "StepMoved", "reason: another_seat");
        assert_eq!(yes("y2", "seat_t", 2), "StepMoved", "reason: another_text");
        assert_eq!(f.db.guard_answer("a1").expect("read"), None);
        assert_eq!(yes("y3", "seat_t", 1), "new");
        // a cell the writer works, and nobody writes the task
        f.edit("cc_try", WRITTEN);
        let off = "INSERT INTO item_roles (id, item, role, seat, active, set_by, at)
                   VALUES ('w2x', 'i2', 'write', 'seat_w2', 0, 'page:1', 't')";
        f.raw().execute(off, []).expect("off");
        assert!(f.step("b1", "i2", None, "g"));
        assert_eq!(f.yes("i2", "b1", "b2"), "no_writer", "reason: for_nobody");
        assert_eq!(f.db.guard_answer("b1").expect("read"), None);
        // a yes on a cell the writer works keeps whom it was for too
        assert!(f.step("c1", "i3", None, "g"));
        assert_eq!(f.yes("i3", "c1", "c2"), "new");
        let seat = "SELECT seat FROM guard_seats WHERE step = 'c1'";
        let seat = f.raw().query_row(seat, [], |r| r.get::<_, String>(0));
        assert_eq!(seat.as_deref(), Ok("seat_w3"), "reason: writers_not_kept");
    }

    // TST4 (§1; 做法 r11 §1) another tester named while the task stands in the cell: from then on
    // the task waits there, with no step; nobody's place is taken, the yes before is nobody's, and
    // it is asked about again when it goes in. A span to end that does not run: nothing is kept
    #[test]
    fn another_tester_is_named_where_the_task_stands_and_it_waits() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        let gone = SpanClose {
            id: "no_such_span".into(),
            ended: Ended {
                end_at: AT.into(),
                ms: 1,
                estimated: false,
                result: None,
            },
        };
        let got = f.name_with("t2", "i1", "seat_u", true, vec![gone]);
        assert_eq!(got, "StepMoved", "reason: a_span_lost");
        let now = f.db.tester("i1").expect("read");
        assert_eq!(now.as_deref(), Some("seat_t"), "reason: half_written");
        assert!(f.waits().is_empty(), "reason: half_written");
        assert_eq!(f.name("t3", "i1", "seat_u"), "new");
        let open = f.db.tester_waits_open().expect("read");
        let here = TesterWait {
            id: "t3".into(),
            item: "i1".into(),
            step: "a2".into(),
            done: Some("d1".into()),
            from: "try".into(),
            to: "try".into(),
            seat: Some("seat_u".into()),
            why: WAIT_AGAIN.into(),
            at: AT.into(),
        };
        assert_eq!(open, [here], "reason: goes_on_where_it_stood");
        let last = f.db.last_step("i1").expect("read").map(|s| s.id);
        assert_eq!(last.as_deref(), Some("a2"), "reason: stepped");
        let none: [&str; 0] = [];
        for seat in ["seat_t", "seat_u"] {
            assert_eq!(f.db.tester_busy(seat).expect("read"), none);
        }
        let got = f.report("r1", "i1", "a2", "seat_u", REPORT_OK);
        assert_eq!(got, "ask_again", "reason: anothers_yes");
        assert!(f.step("a3", "i1", Some("a2"), "g"));
        assert!(f.waits().is_empty(), "reason: waits_for_good");
        assert_eq!(f.yes("i1", "a3", "a4"), "new");
        assert_eq!(f.report("r2", "i1", "a4", "seat_u", REPORT_OK), "new");
    }

    // TST15 (§2; 做法 r11 §2) with no room, the step is not written and the task waits where it
    // stands, its cell done: nothing more is reported there. Asked for again as it was, it keeps
    // its turn; with another done it is another wait, and `again` when the step is that done's own
    #[test]
    fn a_task_with_no_room_waits_where_it_stands() {
        let f = flow();
        for (id, item) in [("t1", "i1"), ("t2", "i2"), ("t3", "i3")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        for (id, item) in [("b1", "i2"), ("c1", "i3")] {
            assert!(f.step(id, item, None, "note"));
        }
        assert_eq!(f.report("r1", "i2", "b1", "seat_w2", REPORT_OK), "new");
        assert!(!f.step("b2", "i2", Some("b1"), "g"));
        assert!(!f.step("c2", "i3", Some("c1"), "g"));
        for how in [REPORT_OK, "not_ok"] {
            let got = f.report(&format!("x-{how}"), "i2", "b1", "seat_w2", how);
            assert_eq!(got, "waits_for_tester", "reason: reported_while_it_waits");
        }
        assert!(!f.step("b3", "i2", Some("b1"), "g"));
        assert_eq!(f.waits(), ["b2", "c2"], "reason: turn_lost");
        f.done("d2-2", "i2");
        let mut w = step_to("b4", "i2", Some("b1"), "g");
        w.tested = Some("d2-2".into());
        assert!(f.db.move_step(w).expect("move"));
        let open = f.db.tester_waits_open().expect("read");
        let seen: Vec<_> = open.iter().map(|w| (&*w.id, &*w.why)).collect();
        assert_eq!(seen, [("c2", WAIT_NEXT), ("b4", WAIT_AGAIN)]);
        assert_eq!(open[1].done.as_deref(), Some("d2-2"));
    }

    // TST19 (afb95 on 5b0e160f4 M1) where a done waits to be tested nothing goes on but that done's
    // own step: not one made for any other reason, nor for the done before it, whatever ticket it
    // carries. Back to the writing it goes all the same
    #[test]
    fn nothing_goes_past_a_done_that_waits_to_be_tested() {
        let f = flow();
        for (id, item) in [("t1", "i1"), ("t2", "i2")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert!(f.step("b1", "i2", None, "note"));
        f.done("d2-2", "i2");
        let to = |id: &str, to: &str, tested: Option<&str>| {
            let mut w = step_to(id, "i2", Some("b1"), to);
            w.step.ticket = Some("d2-2".into());
            w.tested = tested.map(Into::into);
            f.db.move_step(w).expect("move")
        };
        assert!(to("b2", "g", Some("d2-2")));
        assert_eq!(f.waits(), ["b2"]);
        for (id, cell, tested) in [
            ("b3", "lookback", None),
            ("b4", "review_other", None),
            ("b5", "g", Some("d2")),
            ("b6", "g", None),
        ] {
            assert!(!to(id, cell, tested), "reason: went_past {id}");
            assert_eq!(f.waits(), ["b2"], "reason: turn_lost {id}");
        }
        assert!(to("b7", "code", None), "reason: never_back");
        assert!(f.waits().is_empty());
    }

    // TST20 (18992 and afb95 on 5b0e160f4) a wait keeps the tester's cell, be it written for the
    // 問你 before it or by a naming: asked for again it is the same one, with its turn. A naming
    // planned on another tester or another step is planned again
    #[test]
    fn a_wait_is_the_same_one_whoever_writes_it() {
        let f = flow();
        for (id, item) in [("t1", "i1"), ("t2", "i2")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        assert_eq!(f.name("t3", "i1", "seat_u"), "new");
        let to = |n: usize| f.db.tester_waits_open().expect("read")[n].to.clone();
        assert_eq!((f.waits(), to(0)), (vec!["t3".to_owned()], "try".into()));
        assert_eq!(f.name("t4", "i2", "seat_u"), "new");
        assert!(f.step("b1", "i2", None, "g"));
        assert!(!f.step("a3", "i1", Some("a2"), "g"), "reason: two_at_once");
        assert_eq!(f.waits(), ["t3"], "reason: turn_lost");
        assert!(f.step("c1", "i3", None, "note"));
        assert!(!f.step("c2", "i3", Some("c1"), "g"));
        assert_eq!(to(1), "try", "reason: the_ask_kept");
        let old = Leaves {
            seat: Some("seat_t".into()),
            ..f.db.tester_leaves("i1").expect("read")
        };
        let moved = Leaves {
            step: Some("a1".into()),
            ..f.db.tester_leaves("i1").expect("read")
        };
        for (n, leaves) in [old, moved].into_iter().enumerate() {
            let r = TesterRow {
                id: format!("t5-{n}"),
                item: "i1".into(),
                seat: "seat_t".into(),
                active: true,
                set_by: "page:1".into(),
                at: AT.into(),
            };
            let k = key(&r.id);
            let w = f.db.tester_assign(r, leaves, k, no_keep, |_| String::new());
            assert_eq!(code(w.expect("assign")), "StepMoved");
        }
        let now = f.db.tester("i1").expect("read");
        assert_eq!(now.as_deref(), Some("seat_u"), "reason: half_written");
    }

    // TST16 (18992 on 2e77ccee8 N3) another seat tests the task than the one the step's time would
    // begin for: neither the step nor a wait is written, it is planned again
    #[test]
    fn a_step_planned_for_the_tester_before_is_not_written() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        let opens = |who: &str| {
            let mut w = step_to("a2", "i1", Some("a1"), "g");
            w.open.push(NewSpan {
                id: format!("sp-{who}"),
                run: "run-1".into(),
                cell: "g".into(),
                who: format!("seat:{who}"),
                kind: "wait".into(),
                start_at: AT.into(),
                ended: None,
            });
            f.db.move_step(w).expect("move")
        };
        assert!(f.step("a1", "i1", None, "note"));
        assert!(!opens("seat_u"), "reason: anothers_time");
        assert!(f.waits().is_empty());
        assert!(opens("seat_t"));
        let last = f.db.last_step("i1").expect("read").map(|s| s.id);
        assert_eq!(last.as_deref(), Some("a2"));
    }

    // TST18 (做法 r11; afb95 L1, L2, L5) where the task waits a yes is not taken, be the tester the
    // one the 問你 was for again: the wait and its turn are as they were, and the yes is to the
    // step it goes in by. What was said not ok is told of the latest done only
    #[test]
    fn a_yes_is_not_taken_where_the_task_waits() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        for (id, seat) in [("t2", "seat_u"), ("t3", "seat_t")] {
            assert_eq!(f.name(id, "i1", seat), "new");
            let got = f.yes("i1", "a1", "a2");
            assert_eq!(got, "waits_for_tester", "reason: past_the_queue {seat}");
            assert_eq!(f.waits(), ["t2"], "reason: turn_lost {seat}");
        }
        assert!(f.step("a3", "i1", Some("a1"), "g"));
        assert_eq!(f.yes("i1", "a3", "a4"), "new");
        let said = || f.db.failed_test("i1").expect("read");
        assert_eq!(said(), None);
        assert_eq!(f.report("r1", "i1", "a4", "seat_t", "not_ok"), "new");
        let told = said().map(|r| (r.done, r.said));
        assert_eq!(told, Some((Some("d1".into()), "looked".into())));
        f.done("d1-2", "i1");
        assert_eq!(said(), None, "reason: of_the_done_before");
    }

    // TST5 (§1 §4; afb95 r3) the yes is for the seat that works the cell then; a report of a seat
    // it was not for is refused, and so is one of a yes with no seat kept unless the writer's
    #[test]
    fn a_yes_is_for_the_seat_that_worked_the_cell_then() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        let c = f.raw();
        let kept: String = c
            .query_row("SELECT seat FROM guard_seats WHERE step = 'a1'", [], |r| {
                r.get(0)
            })
            .expect("kept");
        assert_eq!(kept, "seat_t");
        let got = f.report("r1", "i1", "a2", "seat_w1", REPORT_OK);
        assert_eq!(got, "not_the_step_seat", "reason: writer_reports");
        // named past the rule, as a file changed by hand would have it
        let by_hand = "INSERT INTO item_testers (id, item, seat, active, set_by, at)
                       VALUES ('t9', 'i1', 'seat_u', 1, 'x', 't')";
        c.execute(by_hand, []).expect("named");
        let got = f.report("r2", "i1", "a2", "seat_u", REPORT_OK);
        assert_eq!(got, "ask_again", "reason: anothers_yes");
        let w = |works: Works, seat: &str| Worker {
            works,
            seat: Some(seat.into()),
        };
        c.execute_batch("DROP TRIGGER guard_seats_no_delete; DELETE FROM guard_seats;")
            .expect("as before version 27");
        let to = |w: &Worker| yes_is_to_in(&c, "i1", "a2", w).expect("read");
        assert!(to(&w(Works::Writer, "seat_w1")), "reason: old_yes_lost");
        assert!(!to(&w(Works::Tester, "seat_t")), "reason: old_yes_taken");
    }

    // TST6 (§1 §4) each report keeps the done it is about; a cell said not ok is not said ok on
    // that done, nor entered on it again, and the step it was said in is never said ok whatever is
    // handed in after it; a task takes so many dones said not ok from one tester, then it does not
    // go in, and another tester starts from the beginning
    #[test]
    fn a_done_said_not_ok_is_never_said_ok() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "b1"), "new");
        assert_eq!(f.report("r1", "i1", "b1", "seat_t", "not_ok"), "new");
        let c = f.raw();
        let about = "SELECT done FROM report_dones WHERE report = 'r1'";
        let about: String = c.query_row(about, [], |r| r.get(0)).expect("kept");
        assert_eq!(about, "d1");
        let got = f.report("x1", "i1", "b1", "seat_t", REPORT_OK);
        assert_eq!(got, "failed_on_this_done", "reason: ok_after_not_ok");
        assert!(!f.step("a2", "i1", Some("b1"), "g"), "reason: in_again");
        for n in 2..=TESTED_DONES_MAX {
            f.done(&format!("d1-{n}"), "i1");
            let was = format!("b{}", n - 1);
            for (k, how) in [("x", REPORT_OK), ("y", "not_ok")] {
                let got = f.report(&format!("{k}{n}"), "i1", &was, "seat_t", how);
                assert_eq!(got, "step_failed", "reason: the_step_goes_on {how}");
            }
            let (a, b) = (format!("a{n}"), format!("b{n}"));
            assert!(f.step(&a, "i1", Some(&was), "g"), "reason: kept_out {n}");
            assert_eq!(f.yes("i1", &a, &b), "new");
            let id = format!("r{n}");
            assert_eq!(f.report(&id, "i1", &b, "seat_t", "not_ok"), "new");
        }
        f.done("d1-last", "i1");
        let last = format!("b{TESTED_DONES_MAX}");
        assert!(!f.step("z1", "i1", Some(&last), "g"), "reason: no_end");
        let none: [&str; 0] = [];
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), none);
        // this cell left out, the next of the same tester is not gone into either (18992 on
        // 2a331a2e4 N1): the person names another, or leaves that one out too
        f.edit("cc_note", TESTED);
        assert_eq!(word(&f, "n1", "i1", of_done("d1-last"), true), "new");
        let next = f.db.tester_room("i1", RULEBOOK_GENERAL, "note");
        assert_eq!(next.expect("read"), Room::TooMany, "reason: no_end_next");
        assert_eq!(word(&f, "n2", "i1", of_done("d1-last"), false), "new");
        let by_hand = "INSERT INTO item_testers (id, item, seat, active, set_by, at)
                       VALUES ('t9', 'i1', 'seat_u', 1, 'x', 't')";
        c.execute(by_hand, []).expect("named");
        assert!(f.step("z1", "i1", Some(&last), "g"), "reason: not_from_0");
    }

    // TST14 (§1; afb95 on 2e77ccee8 N2) at the 問你 with a done its cell was said not ok on already
    // (a file made by an earlier build): the yes is refused with why, not as a step that moved
    #[test]
    fn a_yes_on_a_done_that_failed_says_so() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "b1"), "new");
        assert_eq!(f.report("r1", "i1", "b1", "seat_t", "not_ok"), "new");
        let by_hand = "INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version,
                                          ticket, prompt, at, journaled)
                       SELECT 'a2', item, from_cell, to_cell, ruleset, ruleset_version, ticket,
                              prompt, at, journaled FROM steps WHERE id = 'a1'";
        f.raw().execute(by_hand, []).expect("back at the ask");
        let got = f.yes("i1", "a2", "b2");
        assert_eq!(got, "failed_on_this_done", "reason: why_unsaid");
        f.done("d1-2", "i1");
        assert_eq!(f.yes("i1", "a2", "b2"), "new");
    }

    // TST10 (§4; aeb5c on 0f92ae0ed L3) a report is about the done the step was entered to test:
    // one filed after it is neither said ok nor not ok there, be there a yes before the cell or not
    #[test]
    fn a_report_is_not_about_a_done_filed_after_the_step() {
        let f = flow();
        f.edit("cc_note", TESTED);
        for (id, item, seat) in [("t1", "i1", "seat_t"), ("t2", "i2", "seat_u")] {
            assert_eq!(f.name(id, item, seat), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        assert!(f.step("b2", "i2", None, "note"));
        for (n, (item, step, seat)) in [("i1", "a2", "seat_t"), ("i2", "b2", "seat_u")]
            .into_iter()
            .enumerate()
        {
            f.raw()
                .execute(
                    "INSERT INTO tickets (id, project, item, kind, who, body, at)
                     SELECT ?1, 'p1', ?2, 'done', who, '{}', '2026-12-13T02:00:00.000Z'
                     FROM tickets WHERE item = ?2 LIMIT 1",
                    params![format!("later{n}"), item],
                )
                .expect("later");
            for how in [REPORT_OK, "not_ok"] {
                let got = f.report(&format!("r{n}{how}"), item, step, seat, how);
                assert_eq!(got, "work_changed", "reason: of_another_done {item}");
            }
        }
        let c = f.raw();
        let kept = c.query_row("SELECT COUNT(*) FROM cell_reports", [], |r| r.get(0));
        assert_eq!(kept, Ok(0_i64));
    }

    // TST11 (§1, r8) with two cells of the tester's, the first one said not ok and gone past, the
    // next is a place and a report of its own
    #[test]
    fn the_next_test_cell_is_not_held_by_the_one_that_failed() {
        let f = flow();
        f.edit("cc_note", TESTED);
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "note"));
        assert_eq!(f.report("r1", "i1", "a1", "seat_t", "not_ok"), "new");
        let none: [&str; 0] = [];
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), none);
        assert!(f.step("a2", "i1", Some("a1"), "g"), "reason: held_by_note");
        assert_eq!(f.db.tester_busy("seat_t").expect("read"), ["i1"]);
        assert_eq!(f.yes("i1", "a2", "a3"), "new");
        assert_eq!(f.report("r2", "i1", "a3", "seat_t", REPORT_OK), "new");
    }

    // TST12 (§1, R25) the place is by the version the step entered at, at the 問你 by the latest;
    // a version that does not read takes it, and nobody else is named meanwhile
    #[test]
    fn the_place_is_by_the_version_that_counts_there() {
        let f = flow();
        for (id, item, seat) in [("t1", "i1", "seat_t"), ("t2", "i2", "seat_u")] {
            assert_eq!(f.name(id, item, seat), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        assert!(f.step("b1", "i2", None, "g"));
        f.edit("cc_try", WRITTEN);
        let busy = |seat: &str| f.db.tester_busy(seat).expect("read");
        let none: [&str; 0] = [];
        assert_eq!(busy("seat_t"), ["i1"], "reason: in_it_by_the_latest");
        assert_eq!(busy("seat_u"), none, "reason: at_the_ask_by_the_old");
        let unread = "INSERT INTO custom_cell_versions
                        (id, cell, version, name_key, body_json, sha256, by, at)
                      VALUES ('cc_try@3', 'cc_try', 3, 'cc_try', 'x', 'x', 'x', 't')";
        f.raw().execute(unread, []).expect("unread");
        assert_eq!(busy("seat_u"), ["i2"], "reason: unread_is_free");
        assert_eq!(f.name("t3", "i2", "seat_v"), "cannot_check");
        let now = f.db.tester("i2").expect("read");
        assert_eq!(now.as_deref(), Some("seat_u"), "reason: named_unread");
    }

    // TST13 (§1, r8; aeb5c on 0f92ae0ed M1) while a task waits for its tester another one is named,
    // or the one there taken off, and its wait and its turn are as they were; one said not ok has
    // no place to leave and waits for its next done, not for a tester
    #[test]
    fn a_task_that_waits_keeps_its_turn_when_its_tester_changes() {
        let f = flow();
        for (id, item) in [("t1", "i1"), ("t2", "i2")] {
            assert_eq!(f.name(id, item, "seat_t"), "new");
        }
        assert!(f.step("a1", "i1", None, "g"));
        assert!(f.step("b1", "i2", None, "note"));
        assert!(!f.step("b2", "i2", Some("b1"), "g"));
        let open = f.db.tester_waits_open().expect("read");
        assert_eq!(f.waits(), ["b2"]);
        assert_eq!(f.name("t3", "i2", "seat_u"), "new", "reason: held");
        assert_eq!(f.off("t4", "i2", "seat_u"), "new", "reason: not_taken_off");
        assert_eq!(f.db.tester("i2").expect("read"), None);
        assert!(!f.step("b3", "i2", Some("b1"), "g"), "reason: for_nobody");
        assert_eq!(f.db.tester_waits_open().expect("read"), open);
        assert_eq!(f.yes("i1", "a1", "a2"), "new");
        assert_eq!(f.report("r1", "i1", "a2", "seat_t", "not_ok"), "new");
        assert_eq!(f.name("t5", "i1", "seat_u"), "new");
        assert_eq!(f.waits(), ["b2"], "reason: waits_after_no");
    }

    // TST17 (§1; 做法 r11 §1) named anew while it waits in the cell itself, the wait stays its own
    #[test]
    fn a_tester_named_twice_where_the_task_stands_leaves_one_wait() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.off("t2", "i1", "seat_t"), "new");
        assert_eq!(f.waits(), ["t2"]);
        for (id, seat) in [("t3", "seat_u"), ("t4", "seat_t")] {
            assert_eq!(f.name(id, "i1", seat), "new");
            assert_eq!(f.waits(), ["t2"], "reason: turn_lost {seat}");
        }
    }

    /// The person's word that the cell `try` of `item` is not run, or (`on` false) is after all.
    fn word(f: &Flow, id: &str, item: &str, of: NotRunOf, on: bool) -> String {
        let row = NotRunRow {
            id: id.into(),
            item: item.into(),
            cell: "try".into(),
            custom: "cc_try".into(),
            of,
            why: "no machine".into(),
            by: "page:1".into(),
            on,
            at: AT.into(),
        };
        let leaves = f.db.tester_leaves(item).expect("read");
        let wait = None;
        let w = NotRunWrite { row, leaves, wait };
        let w = f.db.cell_not_run(w, key(id), no_keep, |_| String::new());
        code(w.expect("word"))
    }

    /// For the first done after `after`, `try` at `version`.
    fn ahead(after: &str, version: i64) -> NotRunOf {
        NotRunOf::Next {
            after: Some(after.into()),
            version,
        }
    }

    fn of_done(done: &str) -> NotRunOf {
        NotRunOf::Done {
            done: done.into(),
            step: "any".into(),
        }
    }

    /// How many cells of `item` are left out.
    fn left_out(f: &Flow, item: &str, upcoming: bool) -> usize {
        let all = f.db.not_runs(item, RULEBOOK_GENERAL, upcoming);
        all.expect("read").len()
    }

    /// What came of the own cells of `item`.
    fn came(f: &Flow, item: &str) -> Vec<(String, &'static str)> {
        let all = f.db.cell_results(item, RULEBOOK_GENERAL).expect("read");
        all.into_iter().map(|r| (r.cell, r.came.as_str())).collect()
    }

    // TNS1 (§5) a word said ahead is for the first done filed after it and no other, and only while
    // the cell is as it was; what is said of that done itself comes before it
    #[test]
    fn a_word_ahead_is_for_the_first_done_after_it() {
        let f = flow();
        let n = |upcoming: bool| left_out(&f, "i1", upcoming);
        let old = word(&f, "n0", "i1", ahead("d9", 1), true);
        assert_eq!(old, "StepMoved", "reason: of_another_done");
        assert_eq!(word(&f, "n1", "i1", ahead("d1", 1), true), "new");
        assert_eq!([n(false), n(true)], [0, 1]);
        f.done("d1-2", "i1");
        assert_eq!([n(false), n(true)], [1, 0], "reason: not_for_this_done");
        assert_eq!(came(&f, "i1"), [("try".to_owned(), "not_run")]);
        assert_eq!(word(&f, "n2", "i1", of_done("d1-2"), false), "new");
        assert_eq!(n(false), 0, "reason: taken_back_and_left_out");
        assert_eq!(word(&f, "n3", "i1", of_done("d1-2"), true), "new");
        assert_eq!(n(false), 1);
        f.done("d1-3", "i1");
        assert_eq!([n(false), n(true)], [0, 0], "reason: left_out_for_good");
        assert_eq!(word(&f, "n4", "i1", ahead("d1-3", 1), true), "new");
        f.edit("cc_try", TESTED);
        assert_eq!(n(true), 0, "reason: another_cell_by_now");
        assert!(f.raw().execute("DELETE FROM cell_not_runs", []).is_err());
    }

    // TNS2 (§6) the five results: the last word said on the latest done first, then the person's
    // word, then what was said of a done before; a cell that failed is failed, go on or not
    #[test]
    fn what_came_of_a_cell_is_one_of_five() {
        let f = flow();
        let is = |cell: &str, came: &'static str| (cell.to_owned(), came);
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(came(&f, "i1").is_empty(), "reason: nothing_yet");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "b1"), "new");
        assert_eq!(f.report("r1", "i1", "b1", "seat_t", "not_ok"), "new");
        assert_eq!(came(&f, "i1"), [is("try", "failed")]);
        assert_eq!(word(&f, "n1", "i1", of_done("d1"), true), "new");
        let all = f.db.cell_results("i1", RULEBOOK_GENERAL).expect("read");
        assert_eq!(all[0].came.as_str(), "failed", "reason: not_run_hides_it");
        assert!(all[0].not_run.is_some() && all[0].report.is_some());
        f.done("d1-2", "i1");
        let all = f.db.cell_results("i1", RULEBOOK_GENERAL).expect("read");
        assert_eq!(all[0].came.as_str(), "old_done");
        assert!(!all[0].same_head, "reason: no_head_is_the_same");
        for done in ["d1", "d1-2"] {
            let by_hand = "INSERT INTO ticket_checks (ticket, item, head, checks, at)
                           VALUES (?1, 'i1', 'abc', '{}', 't')";
            f.raw().execute(by_hand, [done]).expect("checks");
        }
        let all = f.db.cell_results("i1", RULEBOOK_GENERAL).expect("read");
        assert!(all[0].same_head, "reason: same_commit_unsaid");
        // the writer's own cell: not ok first, ok after more work on it
        assert!(f.step("c1", "i3", None, "note"));
        assert_eq!(f.report("r2", "i3", "c1", "seat_w3", "not_ok"), "new");
        assert_eq!(came(&f, "i3"), [is("note", "failed")]);
        assert_eq!(f.report("r3", "i3", "c1", "seat_w3", REPORT_OK), "new");
        assert_eq!(came(&f, "i3"), [is("note", "said")]);
        assert_eq!(word(&f, "n2", "i3", of_done("d3"), true), "new");
        let both = [is("note", "said"), is("try", "not_run")];
        assert_eq!(came(&f, "i3"), both);
    }

    // TNS3 (§5) a step planned into a cell left out meanwhile is not written, nor waited with
    #[test]
    fn no_step_goes_into_a_cell_left_out() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert_eq!(word(&f, "n1", "i1", of_done("d1"), true), "new");
        assert!(!f.step("a1", "i1", None, "g"), "reason: gone_into");
        assert!(f.waits().is_empty(), "reason: waits_for_it");
        assert_eq!(word(&f, "n2", "i1", of_done("d1"), false), "new");
        assert!(f.step("a1", "i1", None, "g"), "reason: kept_out");
    }

    // TNS4 (afb95 on 2a331a2e4 M1) the key `try` is given to another cell of the person's: what was
    // said of the one before it, by an AI or by the person, is not of it
    #[test]
    fn what_was_said_of_a_cell_is_not_of_another_by_its_key() {
        let f = flow();
        let is = |cell: &str, came: &'static str| (cell.to_owned(), came);
        f.edit("cc_note", TESTED);
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        assert_eq!(f.yes("i1", "a1", "b1"), "new");
        assert_eq!(f.report("r1", "i1", "b1", "seat_t", REPORT_OK), "new");
        assert_eq!(f.name("t3", "i3", "seat_u"), "new");
        assert!(f.step("c1", "i3", None, "g"));
        assert_eq!(f.yes("i3", "c1", "c2"), "new");
        assert_eq!(f.report("r3", "i3", "c2", "seat_u", "not_ok"), "new");
        let room = || f.db.tester_room("i3", RULEBOOK_GENERAL, "try");
        assert_eq!(room().expect("read"), Room::Failed, "precondition");
        assert_eq!(word(&f, "n1", "i2", of_done("d2"), true), "new");
        assert_eq!(word(&f, "n2", "i2", ahead("d2", 1), true), "new");
        let whys = || f.db.last_whys("i2", RULEBOOK_GENERAL).expect("read");
        let said = || [left_out(&f, "i2", false), left_out(&f, "i2", true)];
        let swap = |base: i64| {
            let v = f.db.rulebook_version(RULEBOOK_GENERAL, None).expect("read");
            let cells = cells_of_json(&v.expect("a version").cells_json);
            let mut cells = cells.expect("cells");
            let own = |key: &str| cells.iter().position(|c| c.key == key).expect("a cell");
            let (a, b) = (own("note"), own("try"));
            let of_a = std::mem::take(&mut cells[a].settings);
            let of_b = std::mem::replace(&mut cells[b].settings, of_a);
            cells[a].settings = of_b;
            let v = NewVersion {
                rulebook: RULEBOOK_GENERAL.into(),
                base_version: base,
                cells: CellsFrom::Given(cells_json(&cells)),
                by: "page:1".into(),
            };
            let k = key(&format!("swap{base}"));
            let w = f.db.add_version(v, k, no_keep, |_| String::new());
            assert_eq!(code(w.expect("version")), "new");
        };
        let before = (came(&f, "i1"), came(&f, "i2"), said(), whys());
        assert_eq!(before.0, [is("try", "said")], "precondition");
        assert_eq!(before.1, [is("try", "not_run")], "precondition");
        assert_eq!(before.2, [1, 1], "precondition");
        assert_eq!(before.3, [("try".to_owned(), "no machine".to_owned())]);
        swap(2);
        assert!(came(&f, "i1").is_empty(), "reason: anothers_report");
        assert!(came(&f, "i2").is_empty(), "reason: anothers_word");
        assert_eq!(said(), [0, 0], "reason: left_out_by_its_key");
        assert!(whys().is_empty(), "reason: anothers_why");
        assert_eq!(room().expect("read"), Room::Free, "reason: anothers_no");
        swap(3);
        assert_eq!(room().expect("read"), Room::Failed, "reason: its_no_lost");
        let after = (came(&f, "i1"), came(&f, "i2"), said(), whys());
        assert_eq!(after, before, "reason: its_own_lost");
    }

    // TNS5 (afb95 on 2a331a2e4 L1) a step that goes past a cell by the person's word, or leaves it
    // so, is not written once that cell is run after all
    #[test]
    fn no_step_goes_past_a_cell_that_is_run_after_all() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        let past = |id: &str| {
            let mut w = step_to(id, "i1", None, "review");
            w.over = vec!["try".to_owned()];
            f.db.move_step(w).expect("move")
        };
        assert_eq!(word(&f, "n1", "i1", of_done("d1"), true), "new");
        assert_eq!(word(&f, "n2", "i1", of_done("d1"), false), "new");
        assert!(!past("a1"), "reason: passed_over");
        assert!(f.waits().is_empty());
        assert_eq!(word(&f, "n3", "i1", of_done("d1"), true), "new");
        assert!(past("a1"), "reason: kept_back");
    }

    // TNS6 (18992 on 2a331a2e4 N2) the cell is the writer's by the time the word is written
    #[test]
    fn a_word_is_not_kept_on_a_cell_no_tester_works() {
        let f = flow();
        f.edit("cc_try", WRITTEN);
        let got = word(&f, "n1", "i1", of_done("d1"), true);
        assert_eq!(got, "StepMoved", "reason: not_a_testers");
        assert!(came(&f, "i1").is_empty());
    }

    // TST7 (§7) a version 26 file opens with the nine tables, its rows kept
    #[test]
    fn a_version_26_file_gets_the_testers_tables() {
        let f = flow();
        assert_eq!(f.name("t1", "i1", "seat_t"), "new");
        assert!(f.step("a1", "i1", None, "g"));
        let Flow { _dir, path, db } = f;
        drop(db);
        let c = Connection::open(&path).expect("raw");
        let mine = APPEND_ONLY.iter().filter(|t| t.since == V_TESTERS);
        let mine: Vec<&str> = mine.map(|t| t.table).collect();
        assert_eq!(mine.len(), 9);
        let since = APPEND_ONLY.iter().filter(|t| t.since >= V_TESTERS);
        for t in since.map(|t| t.table) {
            c.execute_batch(&format!("DROP TABLE {t}")).expect("drop");
        }
        c.pragma_update(None, "user_version", V_ITEM_INDEXES)
            .expect("back to 26");
        drop(c);
        let db = open_at(&path);
        let last = db.last_step("i1").expect("read").map(|s| s.id);
        assert_eq!(last.as_deref(), Some("a1"), "reason: rows_lost");
        assert_eq!(db.tester("i1").expect("read"), None);
        let c = Connection::open(&path).expect("raw");
        for t in &mine {
            let n = c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0));
            assert_eq!(n, Ok(0_i64), "{t}");
        }
    }
}
