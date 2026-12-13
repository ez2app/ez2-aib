//! FLOW 2.4.6 這次不跑 (做法 r9 §5): the person alone says a tester's cell is not run on a task,
//! with why, and what came of each of the person's own cells (§6) as the page and the reviewers
//! read it.
//!
//! - The word is of the done it is said on. One said before there is a done is for the first
//!   filed after, while the cell is as it was then; each later done is asked about again.
//! - It is no yes: no tool is let through by it, and a cell that was said not ok stays failed.
//! - Where the task stands in the cell, or at the 問你 before it, it goes on: by a wait, as a task
//!   with no room does ([`Steps::let_in`]), so there is one way out of a cell and not two.
//! - Where the done's own step is held (no room on the disk, say) the word is kept and nothing
//!   goes: that step goes by it once it is let go ([`Steps::ready_way`]).
//! - Taken back before the reviews, the cell is tested on the same done. Past them it is not: what
//!   they passed would be walked again with nobody called to it. The person says 不對, and the
//!   done that follows asks for every cell again.

use crate::dev_flow::{body_sha, read_failed, Refused};
use crate::dev_flow_api::{bad, check_idem, kept, kept_text, key_of, parse, wrote, Said};
use crate::dev_flow_custom::{new_id, stopped, tell_not_run, words_ok};
use crate::dev_flow_receipt::Wanted;
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_steps::{book_in, own_entry, spot_of, to_be_tested, Spot, Steps, Stop, CODE};
use crate::dev_flow_time::Planned;
use aib_store::flow::custom::{CellReportRow, KIND_CUSTOM};
use aib_store::flow::not_runs::{CellCame, CellResult, NotRunOf, NotRunRow, NotRunWrite};
use aib_store::flow::testers::{Standing, TesterWait, WAIT_AGAIN, WAIT_NEXT};
use aib_store::flow::{Cell, FlowDb, FlowRefused, Snapshot, Wrote};
use aib_store::Store;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The page says a tester's cell is not run on a task, or is after all.
pub const NOT_RUN: &str = "dev_flow_cell_not_run";
/// A row's id is this and 16 hex digits.
const ROW_PREFIX: &str = "cnr_";
const WHY_MAX: usize = 500;

const TAKES: &str = "type, item, cell, step, why, undo, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    /// The cell's key in the rulebook the task follows.
    cell: String,
    /// The task's last step as the page showed it; none: not claimed yet.
    #[serde(default)]
    step: Option<String>,
    #[serde(default)]
    why: String,
    #[serde(default)]
    undo: bool,
    idem_key: String,
}

fn no(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::CONFLICT, code, message)
}

/// The spans of `seat` on `item`, to end now.
pub(crate) fn spans_end(
    db: &FlowDb,
    steps: Option<&Steps>,
    seat: &str,
    item: &str,
) -> Result<Option<Planned>, Refused> {
    let Some(k) = steps.and_then(Steps::keeper) else {
        return Ok(None);
    };
    let who = format!("seat:{seat}");
    let run = format!("{}{item}", crate::dev_flow_api::RUN_PREFIX);
    let open = db.open_spans().map_err(read_failed)?.into_iter();
    let its = open.filter(|s| s.who == who && s.run == run);
    let its: Vec<String> = its.map(|s| s.id).collect();
    let planned = k.plan_end(&its, None);
    planned
        .map(Some)
        .map_err(|_| crate::dev_flow::not_finished())
}

/// Where the task is, as the word is judged by.
struct At<'a> {
    spot: &'a Spot,
    cells: &'a [Cell],
    key: &'a str,
    wait: Option<&'a TesterWait>,
    standing: &'a Standing,
}

impl At<'_> {
    fn place(&self, key: &str) -> Option<usize> {
        self.cells.iter().position(|c| c.key == key)
    }

    /// The wait the task goes on by once the cell is not run: where it stands in it, or at its
    /// 問你. Elsewhere the cell is passed over when the task comes to it.
    fn leaves(&self) -> Option<&'static str> {
        let here = matches!(self.standing, Standing::Own(s) if s.key == self.key);
        (here && self.wait.is_none()).then_some(WAIT_NEXT)
    }

    /// The wait the task goes back to the cell by once it is run after all: none while it is
    /// still to come to it. Back it goes with no room on the disk asked for: one whose later cell
    /// is done and whose step on is held for room is tested meanwhile, not left out (aeb5c on
    /// 337525a65 N2).
    fn back(&self) -> Result<Option<&'static str>, Refused> {
        let entry = own_entry(self.cells, self.key);
        let entry = entry.and_then(|c| self.place(&c.key));
        let queued = self.wait.filter(|w| w.why == WAIT_AGAIN);
        let at = match queued {
            Some(w) => own_entry(self.cells, &w.to).map(|c| c.key.as_str()),
            None => self.spot.key.as_deref(),
        };
        // a cell the rulebook has no more: what came before it is not known, so it is passed
        let at = at.and_then(|k| self.place(k));
        if at.is_some_and(|at| entry.is_some_and(|e| at < e)) {
            return Ok(None);
        }
        let kind = self.spot.kind.as_deref().unwrap_or_default();
        if queued.is_none() && kind != CODE && !rb::is_own(kind) {
            return Err(no(
                "past_the_tests",
                "the task is in review by now; say 不對 there, and its next done is tested again",
            ));
        }
        Ok(Some(WAIT_AGAIN))
    }
}

/// A task as the person's word on a tester's cell of it is judged by: the word itself and the
/// page's buttons ([`crate::dev_flow_testers`]) by the one [`Look::goes`].
pub(crate) struct Look {
    pub(crate) book: String,
    cells: Vec<Cell>,
    spot: Spot,
    pub(crate) wait: Option<TesterWait>,
    standing: Standing,
    /// Its done is in, held where it was filed or not.
    handed: bool,
    held: bool,
    /// The cells left out of the done in, or of the next one while none is.
    pub(crate) words: Vec<NotRunRow>,
    pub(crate) results: Vec<CellResult>,
}

impl Look {
    pub(crate) fn of(db: &FlowDb, snap: &Snapshot, item: &str) -> aib_store::Result<Look> {
        let (book, _) = book_in(snap, item);
        let cells = rb::latest_cells(snap, &book).map(|(_, cells)| cells);
        let spot = spot_of(db, snap, item)?;
        let wait = db.tester_wait(item)?;
        let to_test = to_be_tested(db, snap, item)?;
        let handed = spot.handed || to_test;
        // the done's own step is held where it was filed: a wait would let it go with no room
        // (aeb5c on cf39af327 M2)
        let held = to_test && wait.as_ref().is_none_or(|w| w.why != WAIT_AGAIN);
        Ok(Look {
            words: db.not_runs(item, &book, !handed)?,
            results: db.cell_results(item, &book)?,
            standing: db.standing(item)?,
            cells: cells.unwrap_or_default(),
            book,
            spot,
            wait,
            handed,
            held,
        })
    }

    pub(crate) fn left_out(&self, cell: &str) -> bool {
        self.words.iter().any(|w| w.cell == cell)
    }

    /// The wait the task goes on by once the cell `cell` is not run, or is after all (`undo`);
    /// none: the word moves nothing. Refused when the word is not taken.
    pub(crate) fn goes(&self, cell: &str, undo: bool) -> Result<Option<&'static str>, Refused> {
        if self.left_out(cell) != undo {
            return Err(if undo {
                no("nothing_left_out", "this cell is run as it is")
            } else {
                no("left_out_already", "this cell is not run this time already")
            });
        }
        let at = At {
            spot: &self.spot,
            cells: &self.cells,
            key: cell,
            wait: self.wait.as_ref(),
            standing: &self.standing,
        };
        Ok(match (self.handed && !self.held, undo) {
            (false, _) => None,
            (true, true) => at.back()?,
            (true, false) => {
                let mut results = self.results.iter();
                if results.any(|r| r.cell == cell && r.came.passed()) {
                    return Err(no("cell_passed", "this cell passed on this done already"));
                }
                at.leaves()
            }
        })
    }
}

/// `dev_flow_cell_not_run` (the page's only): see the module text.
pub(crate) fn answer(
    db: &FlowDb,
    store: &Store,
    steps: Option<&Steps>,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: In = parse(body, TAKES)?;
    check_idem(&b.idem_key)?;
    let step_ok = |s: &String| !s.is_empty() && s.len() <= 200;
    let cell_ok = !b.cell.is_empty() && b.cell.len() <= 200;
    if !crate::dev_flow_api::id_ok(&b.item) || !cell_ok || !b.step.iter().all(step_ok) {
        let what = "item is an id, cell a cell's key, step a step's id";
        return Err(bad("invalid_request", what));
    }
    if !words_ok(&b.why, WHY_MAX, b.undo) {
        return Err(bad("why", "why is 1 to 500 characters, said by the person"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), now);
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(crate::dev_flow_api::idem_conflict());
        }
        return crate::dev_flow_api::replayed(&first);
    }
    let Some(item) = db.item(&b.item).map_err(read_failed)? else {
        return stopped(Stop::Flow(FlowRefused::ItemMissing));
    };
    crate::dev_flow_four::not_rolling_back(db, &b.item)?;
    // read first: what the task came to since is refused when it is written
    let mut leaves = db.tester_leaves(&b.item).map_err(read_failed)?;
    if leaves.step != b.step {
        return stopped(Stop::Flow(FlowRefused::StepMoved));
    }
    let snap = db.snapshot().map_err(read_failed)?;
    let (book, _) = book_in(&snap, &b.item);
    let cell = db.testers_cell(&book, &b.cell).map_err(read_failed)?;
    let Some((custom, version)) = cell else {
        return Err(no(
            "not_a_testers_cell",
            "only a cell the tester works can be left out; it is not one, or is changed since",
        ));
    };
    let look = Look::of(db, &snap, &b.item).map_err(read_failed)?;
    let done = db.latest_done(&b.item).map_err(read_failed)?.map(|d| d.id);
    let goes = look.goes(&b.cell, b.undo)?;
    let handed = look.handed;
    let id = new_id(ROW_PREFIX);
    let of = match (&done, &leaves.step) {
        (Some(done), Some(step)) if handed => NotRunOf::Done {
            done: done.clone(),
            step: step.clone(),
        },
        _ => NotRunOf::Next {
            after: done.clone(),
            version,
        },
    };
    let wait = goes.zip(leaves.step.clone()).map(|(why, step)| TesterWait {
        id: id.clone(),
        item: b.item.clone(),
        step,
        done: done.clone(),
        from: look.spot.key.clone().unwrap_or_default(),
        to: b.cell.clone(),
        seat: leaves.seat.clone(),
        why: why.to_owned(),
        at: now.to_owned(),
    });
    let mut planned = None;
    if let (Some(_), Some(seat)) = (&wait, &leaves.seat) {
        planned = spans_end(db, steps, seat, &b.item)?;
    }
    if let Some(p) = &planned {
        leaves.close.clone_from(&p.close);
    }
    let row = NotRunRow {
        id,
        item: b.item,
        cell: b.cell,
        custom,
        of,
        why: b.why,
        by: who.to_owned(),
        on: !b.undo,
        at: now.to_owned(),
    };
    let said = json!({
        "item": row.item,
        "cell": row.cell,
        "not_run": row.on,
        "done": done.filter(|_| handed),
    });
    let text = kept_text(StatusCode::OK, &said);
    let w = NotRunWrite { row, leaves, wait };
    let w = db.cell_not_run(w, key, kept, move |_| text);
    let w = w.map_err(read_failed)?;
    if let Wrote::New(r) = &w {
        if let (Some(k), Some(p)) = (steps.and_then(Steps::keeper), &planned) {
            k.planned_written(p);
        }
        tell_not_run(store, &r.id, &r.item, &item.project, now);
    }
    wrote(w, |_| said)
}

/// What came of a cell, for a page or a seat: what an AI said and why the person left it out are
/// shown as text only.
pub(crate) fn came_json(r: &CellResult) -> Value {
    let said = |r: &CellReportRow| json!({ "result": r.result, "said": r.said, "at": r.at });
    let run = r.run.as_ref().map(|run| {
        json!({
            "run": run.run,
            "os": run.os,
            "passed": run.passed,
            "failed": run.failed,
            "skipped": run.skipped,
            "knives": run.knives,
            "bit": run.bit,
        })
    });
    let mut v = json!({
        "cell": r.cell,
        "result": r.came.as_str(),
        "report": r.report.as_ref().map(said),
        "receipt": run,
        "why": r.not_run.as_ref().map(|w| w.why.as_str()),
    });
    if r.came == CellCame::OldDone {
        v["same_head"] = json!(r.same_head);
    }
    if r.done_unknown {
        v["done_unknown"] = json!(true);
    }
    v
}

/// [`came_json`] of every own cell of `item` something came of, in its rulebook's order.
pub(crate) fn came_of(db: &FlowDb, item: &str, book: &str) -> aib_store::Result<Vec<Value>> {
    let all = db.cell_results(item, book)?;
    let mut out = Vec::with_capacity(all.len());
    for r in &all {
        let mut v = came_json(r);
        // 2.1.5 §3: taken only because AIB heard its tests green ([`Steps::cell_report`])
        if let (CellCame::Said, Some(said)) = (r.came, &r.report) {
            let wanted = crate::dev_flow_receipt::wanted(db, &said.cell, said.version)?;
            if let Wanted::Heard { knives } = wanted {
                v["heard"] = json!({ "knives": knives });
            }
        }
        out.push(v);
    }
    Ok(out)
}

/// The own cells of one rulebook, for the page.
#[derive(Default)]
struct OwnCells {
    /// Each cell's key and the name the person gave it.
    names: Vec<(String, Value)>,
    /// A cell of it is the tester's: each done is tested again from the first own cell on.
    again: bool,
}

/// [`came_of`] for the page, of many tasks: the names of each rulebook's own cells are read once.
pub(crate) struct Came<'a> {
    db: &'a FlowDb,
    snap: &'a Snapshot,
    books: HashMap<String, OwnCells>,
}

impl<'a> Came<'a> {
    pub(crate) fn new(db: &'a FlowDb, snap: &'a Snapshot) -> Came<'a> {
        Came {
            db,
            snap,
            books: HashMap::new(),
        }
    }

    fn cells_of(&self, book: &str) -> aib_store::Result<OwnCells> {
        let mut own = OwnCells::default();
        let Some((_, cells)) = rb::latest_cells(self.snap, book) else {
            return Ok(own);
        };
        for c in cells.iter().filter(|c| c.kind == KIND_CUSTOM) {
            let named = crate::dev_flow_card::named(self.db, &cells, &c.key)?;
            let name = named.get("name").cloned().unwrap_or_default();
            own.names.push((c.key.clone(), name));
            own.again |= self.db.testers_cell(book, &c.key)?.is_some();
        }
        Ok(own)
    }

    /// What came of each own cell of the task `item`, each with its `name`; `again` on one of an
    /// earlier done that is tested anew.
    pub(crate) fn of(&mut self, item: &str) -> aib_store::Result<Vec<Value>> {
        let (book, _) = book_in(self.snap, item);
        if !self.books.contains_key(&book) {
            let own = self.cells_of(&book)?;
            self.books.insert(book.clone(), own);
        }
        let Some(own) = self.books.get(&book).filter(|o| !o.names.is_empty()) else {
            return Ok(Vec::new());
        };
        let mut all = came_of(self.db, item, &book)?;
        for v in &mut all {
            let name = own.names.iter().find(|(key, _)| v["cell"] == *key);
            v["name"] = name.map(|(_, n)| n.clone()).unwrap_or_default();
            if own.again && v["result"] == CellCame::OldDone.as_str() {
                v["again"] = json!(true);
            }
        }
        Ok(all)
    }

    /// The names of the own cells of `item` that are none of `came`, what [`Came::of`] gave: no
    /// result of them yet, a cell put into the rulebook since among them (afb95 on 0faff441e L1).
    pub(crate) fn untold(&self, item: &str, came: &[Value]) -> Vec<Value> {
        let (book, _) = book_in(self.snap, item);
        let own = self.books.get(&book).map(|o| o.names.as_slice());
        let left = own.unwrap_or_default().iter();
        let left = left.filter(|(key, _)| came.iter().all(|v| v["cell"] != *key));
        left.map(|(_, name)| name.clone()).collect()
    }
}
