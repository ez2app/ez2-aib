//! AI Dev Flow 2.1.4 流程規章頁 (做法 r3 乙; 18992, aeb5c): what each cell of a project's rulebooks
//! was walked, `GET /api/v1/dev-flow/projects/{id}/cells`. The page's and the start-up token's (a
//! seat's token is refused by the guard); nothing is written or kept for it.
//!
//! - **Each rulebook on its own**: one key in two rulebooks is two cells. A step names its
//!   rulebook. A span names none: it is of the last time its task went into that cell before it
//!   began, or at the same moment. With one rulebook only to choose from the time is not asked
//!   (a clock put back loses nothing); with more and none before it, it is `unmatched`, put in
//!   none of them.
//! - **`passed`** is of the tasks not put aside that follow the rulebook now: the cell is before
//!   the one the task stands in, by the version of its last step. A review or a cell of the
//!   person's that the task was never in (it was not its turn) is `skipped`, not passed; a cell
//!   no step goes into (寫做法, 交完成單: done in the ticket) is passed, its `times` only how often
//!   it was sent back to. One sent back has not passed the cell it is in again. 回頭看 is passed
//!   when the task looked back, for no step leaves it. A cell of the person's own is passed by
//!   what came of it (2.4.6, [`FlowDb::cell_results`]): `said` are those of `passed` with the
//!   AI's word alone; `not_passed`, `not_run` and `old` (of a done before the latest) are none.
//!   One nothing came of, put in by the key of another say, is `skipped`; so is the 問你 before a
//!   cell that was not run.
//! - **`times`** is how often a cell was gone into, again after a sending back too, by every task,
//!   put aside since or not. **`timed`** is how many of those times have a length and are over as
//!   a whole: the three lengths are of these alone, so a length over `timed` is the average. What
//!   ended of a time still going on is in `running`.
//! - **`failed`** is how many reviews and 不對 of the person sent a task back from the cell: what
//!   the ticket says, never that a step goes back (a 補審 does too, on one that passed). It is of
//!   the rulebook the task was in that cell under. The card counts where one is sent back *to*
//!   (`sent_back`).
//! - The versions of one rulebook are added up. A cell the latest has no more is in `gone`.
//! - All that was worked, waited and stopped is here once: `cells`, `gone`, their `running` and
//!   `unmatched` add up to the project's ended spans (of kinds this build knows).
//!
//! What cannot be read is the error, never a 0 (R25).

use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{Said, RUN_PREFIX};
use crate::dev_flow_board::said;
use crate::dev_flow_card::{named, Spent};
use crate::dev_flow_lookback::task_done;
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_steps::LOOKBACK;
use crate::dev_flow_time::kind_of;
use aib_core::flowrec::SpanKind;
use aib_store::flow::cells::{CellSpan, CellStep};
use aib_store::flow::custom::{guarded_at, KIND_ASK, KIND_CUSTOM};
use aib_store::flow::not_runs::CellCame;
use aib_store::flow::{cells_of_json, Cell, FlowDb, Snapshot};
use aib_store::StoreError;
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Map, Value};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

const NOT_READ: StoreError = StoreError::Invalid("a version of a rulebook is not read");

/// One cell of one rulebook, as it was walked.
#[derive(Debug, Default)]
struct Tally {
    passed: usize,
    skipped: usize,
    times: usize,
    timed: usize,
    spent: Spent,
    running: usize,
    so_far: Spent,
    failed: usize,
    said: usize,
    not_run: usize,
    not_passed: usize,
    old: usize,
}

impl Tally {
    /// The person's own cell, behind the task now, by what came of it.
    fn came(&mut self, came: CellCame) {
        match came {
            CellCame::Receipt => {}
            CellCame::Said => self.said += 1,
            CellCame::Failed => self.not_passed += 1,
            CellCame::NotRun => self.not_run += 1,
            CellCame::OldDone => self.old += 1,
        }
        self.passed += usize::from(came.passed());
    }

    /// Its row's numbers, after what names it.
    fn json(&self, mut v: Map<String, Value>) -> Value {
        v.insert("passed".to_owned(), json!(self.passed));
        v.insert("times".to_owned(), json!(self.times));
        v.insert("timed".to_owned(), json!(self.timed));
        self.spent.put(&mut v);
        let some = [
            ("skipped", self.skipped),
            ("failed", self.failed),
            ("said", self.said),
            ("not_run", self.not_run),
            ("not_passed", self.not_passed),
            ("old", self.old),
        ];
        for (k, n) in some {
            if n > 0 {
                v.insert(k.to_owned(), json!(n));
            }
        }
        if self.running > 0 {
            let mut now = Map::new();
            now.insert("n".to_owned(), json!(self.running));
            self.so_far.put(&mut now);
            v.insert("running".to_owned(), Value::Object(now));
        }
        Value::Object(v)
    }
}

/// One time a task went into a cell.
struct Time<'a> {
    ruleset: &'a str,
    cell: &'a str,
    /// When; empty: the cell the task began in, before any step.
    at: &'a str,
    spent: Spent,
    ended: bool,
    running: bool,
}

/// The times the task of `steps` (all its own, in order) went into a cell.
fn times_of<'a>(steps: &[&'a CellStep]) -> Vec<Time<'a>> {
    let time = |ruleset: &'a str, cell: &'a str, at: &'a str| Time {
        ruleset,
        cell,
        at,
        spent: Spent::default(),
        ended: false,
        running: false,
    };
    let begun = steps.first().map(|s| time(&s.ruleset, &s.from_cell, ""));
    let into = steps.iter().map(|s| time(&s.ruleset, &s.to_cell, &s.at));
    begun.into_iter().chain(into).collect()
}

/// The one of `times` the span `s` is of, or none (see the module text).
fn time_at(times: &[Time<'_>], s: &CellSpan) -> Option<usize> {
    let of: Vec<usize> = (0..times.len())
        .filter(|i| times[*i].cell == s.cell)
        .collect();
    let before = of
        .iter()
        .rev()
        .find(|i| times[**i].at <= s.start_at.as_str());
    let first = *of.first()?;
    let one = of.iter().all(|i| times[*i].ruleset == times[first].ruleset);
    before.copied().or_else(|| one.then_some(first))
}

/// The cells of the versions the steps were taken under, each version read once.
struct Versions<'a> {
    db: &'a FlowDb,
    read: HashMap<(String, i64), Vec<Cell>>,
}

impl Versions<'_> {
    fn of(&mut self, rulebook: &str, version: i64) -> aib_store::Result<&[Cell]> {
        match self.read.entry((rulebook.to_owned(), version)) {
            Entry::Occupied(e) => Ok(e.into_mut().as_slice()),
            Entry::Vacant(e) => {
                let row = self.db.rulebook_version(rulebook, Some(version))?;
                let cells = row.and_then(|v| cells_of_json(&v.cells_json));
                Ok(e.insert(cells.ok_or(NOT_READ)?).as_slice())
            }
        }
    }
}

fn place(cells: &[Cell], key: &str) -> Option<usize> {
    cells.iter().position(|c| c.key == key)
}

/// What is counted: by rulebook, then by cell; and the spans of no rulebook's.
#[derive(Default)]
struct Counts {
    of: BTreeMap<String, BTreeMap<String, Tally>>,
    lost: usize,
    lost_spent: Spent,
}

impl Counts {
    fn at(&mut self, rulebook: &str, cell: &str) -> &mut Tally {
        let of = self.of.entry(rulebook.to_owned()).or_default();
        of.entry(cell.to_owned()).or_default()
    }

    /// What of the steps of one task (all its own, in order) was made by a ticket that says no, a
    /// ticket once, on the cell it stood in by the rulebook it went into it under.
    fn sent_back(&mut self, steps: &[&CellStep]) {
        let mut seen: HashSet<&str> = HashSet::new();
        for (n, s) in steps.iter().enumerate() {
            if s.no.as_deref().is_some_and(|t| seen.insert(t)) {
                let into = n.checked_sub(1).map_or(*s, |before| steps[before]);
                self.at(&into.ruleset, &s.from_cell).failed += 1;
            }
        }
    }

    /// How often the task of `steps` and `spans` (all its own, in order) was in each cell, and
    /// how long.
    fn walk(&mut self, steps: &[&CellStep], spans: &[&CellSpan]) {
        let mut times = times_of(steps);
        for s in spans {
            let kind = kind_of(&s.kind);
            if kind == SpanKind::Unknown {
                continue;
            }
            let ms = s.ms.unwrap_or(0);
            let Some(t) = time_at(&times, s).and_then(|i| times.get_mut(i)) else {
                self.lost += 1;
                self.lost_spent.count(kind, ms);
                continue;
            };
            t.spent.count(kind, ms);
            t.ended |= s.ms.is_some();
            t.running |= s.ms.is_none();
        }
        for t in times {
            let of = self.at(t.ruleset, t.cell);
            of.times += 1;
            if t.running {
                of.running += 1;
                of.so_far.add_all(t.spent);
            } else if t.ended {
                of.timed += 1;
                of.spent.add_all(t.spent);
            }
        }
    }
}

/// Whether a task goes into a cell of this kind only at its turn: a review, or the person's own.
fn at_its_turn(kind: &str) -> bool {
    rb::is_review(kind) || [KIND_CUSTOM, KIND_ASK].contains(&kind)
}

/// `GET /api/v1/dev-flow/projects/{id}/cells`'s answer, or 404.
pub(crate) fn cells_answer(on: bool, opened: Opened, id: &str) -> Said {
    let db = gate(on, opened)?;
    let snap = db.snapshot().map_err(read_failed)?;
    if !snap.projects.iter().any(|p| p.id == id) {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    }
    let v = counted(&db, &snap, id).map_err(read_failed)?;
    Ok((StatusCode::OK, v))
}

fn counted(db: &FlowDb, snap: &Snapshot, id: &str) -> aib_store::Result<Value> {
    let steps = db.steps_in(id)?;
    let spans = db.spans_in(id, RUN_PREFIX)?;
    let mut steps_of: HashMap<&str, Vec<&CellStep>> = HashMap::new();
    for s in &steps {
        steps_of.entry(&s.item).or_default().push(s);
    }
    let mut spans_of: HashMap<&str, Vec<&CellSpan>> = HashMap::new();
    for s in &spans {
        spans_of.entry(&s.item).or_default().push(s);
    }
    let mut versions = Versions {
        db,
        read: HashMap::new(),
    };
    let mut all = Counts::default();
    let ours = snap.items.iter().filter(|i| i.project == id);
    let items: Vec<&str> = ours.map(|i| i.id.as_str()).collect();
    for item in &items {
        let walked = steps_of.get(item).map_or(&[][..], Vec::as_slice);
        let timed = spans_of.get(item).map_or(&[][..], Vec::as_slice);
        all.walk(walked, timed);
        all.sent_back(walked);
    }
    let mut tasks: HashMap<String, usize> = HashMap::new();
    let every = rb::counted_tasks(snap).into_iter().map(|(t, _)| t);
    for task in every.filter(|t| items.contains(&t.as_str())) {
        let Some((book, _)) = rb::rulebook_of_item(snap, &task) else {
            continue;
        };
        *tasks.entry(book.clone()).or_default() += 1;
        let walked = steps_of.get(task.as_str()).map_or(&[][..], Vec::as_slice);
        let Some(last) = walked.last() else {
            continue;
        };
        let cells = versions.of(&last.ruleset, last.ruleset_version)?;
        let looked = last.to_cell == LOOKBACK && task_done(db, &task)?;
        let here = place(cells, &last.to_cell);
        let before = here.map_or(0, |p| p + usize::from(looked));
        let behind = cells.get(..before).unwrap_or_default();
        let was_in = |key: &str| {
            let first = walked.first().is_some_and(|s| s.from_cell == key);
            first || walked.iter().any(|s| s.to_cell == key)
        };
        let (_, latest) = rb::latest_cells(snap, &book).ok_or(NOT_READ)?;
        let same = |c: &&Cell| behind.iter().any(|b| b.key == c.key && b.kind == c.kind);
        // 2.4.6 §6: an own cell is passed by what came of it, never because the task went on
        let came = if latest.iter().any(|c| c.kind == KIND_CUSTOM) {
            db.cell_results(&task, &book)?
        } else {
            Vec::new()
        };
        let result = |key: &str| came.iter().find(|r| r.cell == key).map(|r| r.came);
        for (i, c) in latest.iter().enumerate().filter(|(_, c)| same(c)) {
            let of = all.at(&book, &c.key);
            let asks = guarded_at(&latest, i).map(|(key, _)| result(key));
            let unasked = matches!(asks, Some(None | Some(CellCame::NotRun)));
            let nothing = c.kind == KIND_CUSTOM || unasked;
            if let Some(r) = result(&c.key) {
                of.came(r);
            } else if !nothing && (was_in(&c.key) || !at_its_turn(&c.kind)) {
                of.passed += 1;
            } else {
                of.skipped += 1;
            }
        }
    }
    let mut out = Vec::new();
    for b in &snap.rulebooks {
        let follow = tasks.get(&b.id).copied().unwrap_or(0);
        let mut of = all.of.remove(&b.id).unwrap_or_default();
        if follow == 0 && of.is_empty() {
            continue;
        }
        let (_, latest) = rb::latest_cells(snap, &b.id).ok_or(NOT_READ)?;
        let mut rows = Vec::with_capacity(latest.len());
        for c in &latest {
            let mut v = Map::new();
            v.insert("key".to_owned(), json!(c.key));
            rows.push(of.remove(&c.key).unwrap_or_default().json(v));
        }
        let mut gone = Vec::with_capacity(of.len());
        for (key, t) in &of {
            gone.push(t.json(gone_name(db, &steps, &mut versions, &b.id, key)?));
        }
        let mut v = json!({ "ruleset": b.id, "tasks": follow, "cells": rows });
        if !gone.is_empty() {
            v["gone"] = json!(gone);
        }
        out.push(v);
    }
    let mut v = json!({ "project": id, "rulebooks": out });
    if all.lost > 0 {
        let mut m = Map::new();
        m.insert("times".to_owned(), json!(all.lost));
        all.lost_spent.put(&mut m);
        v["unmatched"] = Value::Object(m);
    }
    Ok(v)
}

/// What names the cell `key` that `rulebook` has no more: its key, and its kind and the person's
/// name of it by the last version a task was in it under.
fn gone_name(
    db: &FlowDb,
    steps: &[CellStep],
    versions: &mut Versions<'_>,
    rulebook: &str,
    key: &str,
) -> aib_store::Result<Map<String, Value>> {
    let was = |s: &&CellStep| s.ruleset == rulebook && (s.to_cell == key || s.from_cell == key);
    let cells = match steps.iter().rev().find(was) {
        Some(s) => versions.of(rulebook, s.ruleset_version)?,
        None => &[],
    };
    let mut v = named(db, cells, key)?;
    v.remove("cell");
    v.insert("key".to_owned(), json!(key));
    Ok(v)
}

/// `GET /api/v1/dev-flow/projects/{id}/cells`.
pub async fn cells(UrlPath(id): UrlPath<String>) -> Response {
    let read = move || cells_answer(plugin_on(), opened(), &id);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "rb_one";
    const TWO: &str = "rb_two";

    fn step(book: &str, from: &str, to: &str, at: &str) -> CellStep {
        CellStep {
            item: "t".to_owned(),
            from_cell: from.to_owned(),
            to_cell: to.to_owned(),
            ruleset: book.to_owned(),
            ruleset_version: 1,
            at: at.to_owned(),
            no: None,
        }
    }

    fn span(cell: &str, kind: &str, at: &str, ms: Option<i64>) -> CellSpan {
        CellSpan {
            item: "t".to_owned(),
            cell: cell.to_owned(),
            kind: kind.to_owned(),
            start_at: at.to_owned(),
            ms,
        }
    }

    fn walked(steps: &[CellStep], spans: &[CellSpan]) -> Counts {
        let mut all = Counts::default();
        let steps: Vec<&CellStep> = steps.iter().collect();
        all.walk(&steps, &spans.iter().collect::<Vec<_>>());
        all
    }

    // CEL1 (18992 r3 L1) one key in two rulebooks: each span is of the time before it or at the
    // same moment; before both, of none of them
    #[test]
    fn a_span_is_of_the_rulebook_the_cell_was_gone_into_under() {
        let steps = [
            step(ONE, "claim", "code", "T2"),
            step(ONE, "code", "review", "T4"),
            step(TWO, "review", "code", "T6"),
        ];
        let spans = [
            span("code", "work", "T2", Some(10)),
            span("code", "work", "T6", Some(5)),
            span("code", "work", "T1", Some(3)),
            span("nowhere", "wait", "T9", Some(2)),
        ];
        let mut all = walked(&steps, &spans);
        let one = all.at(ONE, "code").spent.json_of();
        assert_eq!(one, json!({"worked_ms": 10}));
        let two = all.at(TWO, "code").spent.json_of();
        assert_eq!(two, json!({"worked_ms": 5}));
        assert_eq!(all.lost, 2, "reason: put_in_one_of_them");
        let lost = json!({"worked_ms": 3, "waited_ms": 2});
        assert_eq!(all.lost_spent.json_of(), lost);
    }

    // CEL2 (18992 r3 L1) the clock was put back, and there is one rulebook: the time is not asked
    #[test]
    fn a_clock_put_back_loses_nothing_with_one_rulebook() {
        let steps = [step(ONE, "claim", "code", "T5")];
        let mut all = walked(&steps, &[span("code", "work", "T1", Some(10))]);
        assert_eq!((all.lost, all.at(ONE, "code").timed), (0, 1));
    }

    // CEL3 (18992 r3 L3) a time that stopped in the middle and goes on is not in the average, and
    // what ended of it is said beside
    #[test]
    fn a_time_still_going_on_is_not_in_the_average() {
        let steps = [
            step(ONE, "claim", "code", "T1"),
            step(ONE, "code", "review", "T2"),
            step(ONE, "review", "code", "T3"),
        ];
        let spans = [
            span("code", "work", "T1", Some(10)),
            span("code", "work", "T3", Some(4)),
            span("code", "interrupted", "T4", Some(2)),
            span("code", "work", "T5", None),
        ];
        let mut all = walked(&steps, &spans);
        let code = all.at(ONE, "code");
        assert_eq!((code.times, code.timed, code.running), (2, 1, 1));
        assert_eq!(code.spent.json_of(), json!({"worked_ms": 10}));
        let so_far = json!({"worked_ms": 4, "stopped_ms": 2});
        assert_eq!(code.so_far.json_of(), so_far, "reason: ended_part_lost");
    }

    // CEL4 a time with no length is gone into and not timed; a kind this build does not know is
    // in nothing
    #[test]
    fn a_time_with_no_length_is_not_timed() {
        let steps = [
            step(ONE, "claim", "code", "T1"),
            step(ONE, "code", "review", "T2"),
            step(ONE, "review", "code", "T3"),
        ];
        let spans = [
            span("code", "work", "T1", Some(10)),
            span("code", "of_tomorrow", "T3", Some(7)),
        ];
        let mut all = walked(&steps, &spans);
        let code = all.at(ONE, "code");
        assert_eq!((code.times, code.timed), (2, 1), "reason: over_times");
        assert_eq!(code.spent.json_of(), json!({"worked_ms": 10}));
        assert_eq!(all.at(ONE, "claim").times, 1, "reason: begun_not_counted");
    }

    // CEL11 (18992 on b5db33595 M1, L1) a step back on a ticket that passed is no sending back;
    // one ticket is counted once, where the task stood, under the rulebook it came there by
    #[test]
    fn only_a_ticket_that_says_no_sends_back() {
        let no = |t: &str, s: CellStep| CellStep {
            no: Some(t.to_owned()),
            ..s
        };
        let steps = [
            step(ONE, "code", "review", "T1"),
            no("r1", step(TWO, "review", "code", "T2")),
            no("r1", step(TWO, "code", "plan", "T3")),
            step(TWO, "plan", "lookback", "T4"),
            step(TWO, "lookback", "review", "T5"),
        ];
        let mut all = Counts::default();
        all.sent_back(&steps.iter().collect::<Vec<_>>());
        assert_eq!(all.at(ONE, "review").failed, 1, "reason: another_rulebook");
        for cell in ["review", "code", "lookback"] {
            assert_eq!(all.at(TWO, cell).failed, 0, "reason: {cell}_said_no");
        }
    }

    impl Spent {
        fn json_of(self) -> Value {
            let mut v = Map::new();
            self.put(&mut v);
            Value::Object(v)
        }
    }
}
