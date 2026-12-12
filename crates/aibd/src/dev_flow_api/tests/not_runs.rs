//! FLOW 2.4.6 (做法 r9 §5, §6): a tester's cell the person says is not run this time, and what came
//! of each of the person's own cells.

use super::called::put;
use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_cells::cells_answer;
use crate::dev_flow_custom::is_page_act;
use crate::dev_flow_not_run::{answer, NOT_RUN};
use crate::dev_flow_read::TASK_READ;
use crate::dev_flow_resource::GB;
use crate::dev_flow_split::{ITEM_DEFER, ITEM_UNDEFER};

const WHY: &str = "no Windows at hand";
const SECOND: &str = "own_2";

/// A task for each of `writers`, its own small item each, tested by `C` in `BACK` and in `SECOND`
/// when `two`, before 審成果.
fn tested(h: &Here, writers: &[&str], actions: &[&str], two: bool) -> Vec<String> {
    let id = h.tested("try it", actions);
    let mut t = Vec::new();
    for (n, w) in writers.iter().enumerate() {
        t.extend(h.minor(&format!("Fruit{n}"), &[*w]).1);
    }
    h.quiet_book(&h.project(), GENERAL);
    let mut cells = with_own(h.cells(), REVIEW, BACK, &id);
    if two {
        cells = with_own(cells, REVIEW, SECOND, &h.tested("try that", &[]));
    }
    ok(h.page(&rb_edit(1, &cells, "book")));
    for item in &t {
        h.tester(item, C);
    }
    t
}

/// The person's word on `cell` of `item`.
fn said(h: &Here, item: &str, cell: &str, undo: bool, key: &str) -> Said {
    let mut b = json!({
        "type": NOT_RUN,
        "item": item,
        "cell": cell,
        "undo": undo,
        "idem_key": key,
    });
    if !undo {
        b["why"] = json!(WHY);
    }
    if let Some(s) = h.db.last_step(item).expect("read") {
        b["step"] = json!(s.id);
    }
    let s = answer(&h.db, &h.store, Some(&h.steps), PAGE, &b, AT);
    looked(&h.steps, None, &b, s)
}

fn left_out(h: &Here, item: &str, cell: &str, key: &str) -> Value {
    ok(said(h, item, cell, false, key))
}

/// What came of `cell` of `item`: the result and why.
fn came(h: &Here, item: &str, cell: &str) -> (String, String) {
    let v = ok(crate::dev_flow_custom::item_answer(&h.db, item));
    let all = v["results"].as_array().expect("reason: no_results").clone();
    let r = all.into_iter().find(|r| r["cell"] == cell);
    let r = r.unwrap_or(Value::Null);
    (text_or_empty(&r["result"]), text_or_empty(&r["why"]))
}

fn is(result: &str, why: &str) -> (String, String) {
    (result.to_owned(), why.to_owned())
}

/// The number `what` of the cell `key` in `GET …/cells`.
fn counted(h: &Here, key: &str, what: &str) -> i64 {
    let v = ok(cells_answer(true, Ok(h.db.clone()), &h.project()));
    let books = v["rulebooks"].as_array().expect("reason: no_books").clone();
    let cells = books.iter().flat_map(|b| b["cells"].as_array().cloned());
    let mut cells = cells.flatten();
    let cell = cells.find(|c| c["key"] == key).expect("reason: no_cell");
    cell[what].as_i64().unwrap_or(0)
}

/// `A`'s new work of `item`, handed in.
fn again(h: &Here, item: &str, head: &str, key: &str) {
    h.repo.own_at(A, head);
    h.hand_in(A, item, key);
}

// TNR1 (§5) left out while it is tested: the task goes on with no report, the next one goes in,
// the reviewers read it was not run and why, and nobody counts it as passed. The next done asks
// again; past the tests it is not taken back
#[test]
fn a_cell_left_out_lets_the_task_go_on() {
    let h = here();
    let t = tested(&h, &[A, D], &[], false);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.plan_passed(D, &t[1], "2");
    h.hand_in(A, item, "d1");
    h.hand_in(D, &t[1], "d2");
    assert_eq!((h.at(item), h.at(&t[1])), (BACK.into(), CODE.into()));
    let none = code(&said(&h, item, BACK, true, "n0")).1;
    assert_eq!(none, "nothing_left_out");
    let v = left_out(&h, item, BACK, "n1");
    assert_eq!(v["done"], json!(h.done(item)));
    assert_eq!(h.at(item), REVIEW, "reason: it_stays");
    assert_eq!(h.at(&t[1]), BACK, "reason: place_kept");
    assert_eq!(came(&h, item, BACK), is("not_run", WHY));
    let read = ok(h.seat(B, &json!({ "type": TASK_READ, "item": item })));
    assert_eq!(read["own_cells"][0]["result"], "not_run", "{read}");
    assert_eq!(counted(&h, BACK, "not_run"), 1);
    assert_eq!(counted(&h, BACK, "passed"), 0, "reason: left_out_is_passed");
    let twice = code(&said(&h, item, BACK, false, "n2")).1;
    assert_eq!(twice, "left_out_already");
    let late = code(&said(&h, item, BACK, true, "n3")).1;
    assert_eq!(late, "past_the_tests", "reason: reviewed_twice");
    ok(h.seat(B, &fail(item, "f1")));
    ok(h.report(C, &t[1], "ok", "r1"));
    again(&h, item, HEAD_2, "d3");
    assert_eq!(h.at(item), BACK, "reason: not_asked_again");
    ok(h.report(C, item, "ok", "r2"));
    assert_eq!(came(&h, item, BACK), is("said", ""));
    assert_eq!(counted(&h, BACK, "said"), counted(&h, BACK, "passed"));
}

// TNR2 (§5) at the 問你 before it: the cell is left out with no yes kept for anybody's tools
#[test]
fn a_cell_left_out_at_its_question_keeps_no_yes() {
    let h = here();
    let t = tested(&h, &[A], &["push"], false);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    let asked = h.last(item).id;
    assert_ne!(h.at(item), BACK, "precondition: at its question");
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), REVIEW);
    let yes = h.db.guard_answer(&asked).expect("read");
    assert!(yes.is_none(), "reason: a_yes");
}

// TNR3 (§4, §5, §6) said not ok, and the person has it go on: it is a failed one still, with why,
// and the writer is not called to hand it in again
#[test]
fn one_that_failed_and_goes_on_is_failed() {
    let h = here();
    let t = tested(&h, &[A], &[], true);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    ok(h.report(C, item, "not_ok", "r1"));
    assert_eq!(h.now(A)["do"], DO_DONE, "precondition");
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), SECOND, "reason: it_stays");
    assert_eq!(came(&h, item, BACK), is("failed", WHY));
    assert_ne!(h.now(A)["do"], DO_DONE, "reason: handed_in_again");
    ok(h.report(C, item, "ok", "r2"));
    assert_eq!(h.at(item), REVIEW);
    assert_eq!(counted(&h, BACK, "not_passed"), 1);
    assert_eq!(counted(&h, BACK, "passed"), 0, "reason: failed_is_passed");
}

// TNR4 (§5) said ahead of the first done: that done passes the cell over, the next one does not;
// with nobody named to test it, nobody is asked for
#[test]
fn a_cell_left_out_ahead_is_for_the_next_done_only() {
    let h = here();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    ok(h.page(&cancel(item, "tester", C, "off")));
    h.plan_passed(A, item, "1");
    let missing = || {
        let p = h.project();
        let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, &p));
        let rows = v["waiting"].as_array().expect("reason: no_list").clone();
        let is = |r: &&Value| r["kind"] == "assign_tester";
        rows.iter().filter(is).count()
    };
    assert_eq!(missing(), 1, "precondition");
    let v = left_out(&h, item, BACK, "n1");
    assert_eq!(v["done"], Value::Null);
    assert_eq!(missing(), 0, "reason: asked_for_a_tester");
    let ahead = ok(crate::dev_flow_custom::item_answer(&h.db, item));
    assert_eq!(ahead["left_out_next"][0]["why"], WHY);
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), REVIEW, "reason: it_waits");
    assert_eq!(came(&h, item, BACK), is("not_run", WHY));
    ok(h.seat(B, &fail(item, "f1")));
    ok(h.page(&assign(item, "tester", C, "on")));
    again(&h, item, HEAD_2, "d2");
    assert_eq!(h.at(item), BACK, "reason: left_out_for_good");
}

// TNR5 (§5) said ahead, and taken back, or the cell changed since: it is run
#[test]
fn a_cell_left_out_ahead_and_changed_is_run() {
    for changed in [false, true] {
        let h = here();
        let t = tested(&h, &[A], &[], false);
        let item = &t[0];
        h.plan_passed(A, item, "1");
        left_out(&h, item, BACK, "n1");
        if changed {
            let v = h.db.custom_latest().expect("read")[0].clone();
            let b = json!({
                "type": crate::dev_flow_custom::EDIT,
                "cell": v.cell,
                "base_version": v.version,
                "body": { "name": "try it", "todo": "more", "worker": "tester" },
                "idem_key": "e1",
            });
            ok(crate::dev_flow_custom::edit_answer(
                &h.db, &h.store, PAGE, &b, AT,
            ));
        } else {
            ok(said(&h, item, BACK, true, "n2"));
        }
        h.hand_in(A, item, "d1");
        assert_eq!(h.at(item), BACK, "reason: passed_over {changed}");
    }
}

// TNR6 (§5) one that waits for its tester goes on at once, the tester at work on another
#[test]
fn one_that_waits_goes_on_when_its_cell_is_left_out() {
    let h = here();
    let t = tested(&h, &[A, D], &[], false);
    h.plan_passed(A, &t[0], "1");
    h.plan_passed(D, &t[1], "2");
    h.hand_in(A, &t[0], "d1");
    h.hand_in(D, &t[1], "d2");
    assert_eq!(h.at(&t[1]), CODE, "precondition");
    left_out(&h, &t[1], BACK, "n1");
    assert_eq!(h.at(&t[1]), REVIEW, "reason: it_waits");
    assert_eq!(h.at(&t[0]), BACK);
}

// TNR7 (§5) taken back among the tests: the cell is tested on the same done, and those after it
// again; one that passed is not left out
#[test]
fn a_cell_run_after_all_is_gone_back_to() {
    let h = here();
    let t = tested(&h, &[A], &[], true);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    left_out(&h, item, SECOND, "n0");
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), REVIEW, "reason: the_second_is_run");
    let h = here();
    let t = tested(&h, &[A], &[], true);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), SECOND);
    ok(said(&h, item, BACK, true, "n2"));
    assert_eq!(h.at(item), BACK, "reason: not_gone_back");
    ok(h.report(C, item, "ok", "r1"));
    assert_eq!(h.at(item), SECOND);
    let passed = code(&said(&h, item, BACK, false, "n3")).1;
    assert_eq!(passed, "cell_passed");
    ok(h.report(C, item, "ok", "r2"));
    assert_eq!(h.at(item), REVIEW);
}

// TNR8 (§5) the page's alone, with why, of a cell the tester works, where the task still is
#[test]
fn a_cell_is_left_out_by_the_person_with_why() {
    let h = here();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    let mut b = json!({ "type": NOT_RUN, "item": item, "cell": BACK, "idem_key": "k1" });
    assert!(is_page_act(&b), "reason: a_seat_may");
    let say = |b: &Value| code(&answer(&h.db, &h.store, Some(&h.steps), PAGE, b, AT)).1;
    assert_eq!(say(&b), "why");
    b["why"] = json!(WHY);
    b["cell"] = json!(REVIEW);
    assert_eq!(say(&b), "not_a_testers_cell");
    b["cell"] = json!(BACK);
    b["step"] = json!("dfs_0");
    assert_eq!(say(&b), "step_moved");
    let events = h.store.events_after(0, 10_000).expect("events");
    assert!(events.iter().all(|e| !e.payload.to_string().contains(WHY)));
}

// TNR10 (§5) held for room on the disk on its way to the cell, which is left out meanwhile: with
// room again it goes past it
#[test]
fn one_held_for_room_goes_past_a_cell_left_out() {
    let (h, free, resource) = here_spaced();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    plan_passed_needing(&h, item);
    free.store(5 * GB, Ordering::SeqCst);
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), CODE, "precondition: held");
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), CODE, "reason: no_room_yet");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), REVIEW, "reason: gone_into");
}

// TNR9 (afb95 on ede5d241e N1) put aside while it is tested, its writer works on the next task
// and it is brought back: what the tester says is of other work now, and is not taken
#[test]
fn a_report_on_work_that_changed_while_aside_is_not_taken() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let t = tested(&h, &[A, A], &[], false);
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    put(&h, &msgs, ITEM_DEFER, &t[0], "a1");
    h.plan_passed(A, &t[1], "2");
    h.repo.own_at(A, HEAD_2);
    put(&h, &msgs, ITEM_UNDEFER, &t[0], "a2");
    assert_eq!(h.at(&t[0]), BACK, "precondition");
    let late = code(&h.report(C, &t[0], "ok", "r1")).1;
    assert_eq!(late, "work_changed", "reason: other_work_tested");
}
