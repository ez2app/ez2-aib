//! FLOW 2.4.6 (做法 r9, r11): the tasks another seat tests, one at a time a tester; whom each of
//! the seats is called to meanwhile, and what the person is asked to name.

use super::called::put;
use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_read::TASK_READ;
use crate::dev_flow_split::{ITEM_DEFER, ITEM_UNDEFER};
use aib_store::flow::testers::WAIT_AGAIN;

const HEAD_3: &str = "3333333333333333333333333333333333333333";

/// One small item whose tasks `writers` write, in a rulebook with the cell `BACK` a tester works
/// before 審成果; `actions` what it declares.
fn tested_tasks(h: &Here, writers: &[&str], actions: &[&str]) -> Vec<String> {
    let id = h.tested("try it", actions);
    let (_, t) = h.minor("Fruit", writers);
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(h.cells(), REVIEW, BACK, &id), "book")));
    t
}

/// Why `item` waits for its tester.
fn why_waits(h: &Here, item: &str) -> Option<String> {
    let w = h.db.tester_wait(item).expect("read");
    w.map(|w| w.why)
}

/// What `seat` is called to: the act and the task.
fn doing(h: &Here, seat: &str) -> (String, String) {
    let now = h.now(seat);
    (text_or_empty(&now["do"]), text_or_empty(&now["item"]))
}

fn to_do(act: &str, item: &str) -> (String, String) {
    (act.to_owned(), item.to_owned())
}

fn task_read(h: &Here, seat: &str, item: &str) -> Value {
    ok(h.seat(seat, &json!({ "type": TASK_READ, "item": item })))
}

/// The rows of who tests, as the page reads them.
fn no_tester(h: &Here) -> Vec<Value> {
    let p = h.project();
    let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, &p));
    let rows = v["waiting"].as_array().expect("reason: no_list").clone();
    rows.into_iter()
        .filter(|r| r["kind"] == "assign_tester")
        .collect()
}

// DFT1 (做法 r9 §2, §3; r11 §2, §7) two tasks of one tester: the second waits where it stands,
// through a start too, and goes in when the first is done. The writer of one with its tester, or
// on its way there, claims nothing new
#[test]
fn the_tasks_of_one_tester_are_tested_one_after_another() {
    let h = here();
    let t = tested_tasks(&h, &[A, D, A], &[]);
    for item in &t {
        h.tester(item, C);
    }
    h.plan_passed(A, &t[0], "1");
    h.plan_passed(D, &t[1], "2");
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), BACK);
    h.hand_in(D, &t[1], "d2");
    assert_eq!(h.at(&t[1]), CODE, "reason: two_at_once");
    assert_eq!(why_waits(&h, &t[1]).as_deref(), Some(WAIT_AGAIN));
    for seat in [A, D] {
        assert_eq!(h.now(seat)["waits"], "tester", "reason: more_to_do {seat}");
    }
    assert_eq!(doing(&h, C), to_do(DO_REPORT, &t[0]));
    let letters = h.letters(DO_REPORT);
    assert_eq!(letters.len(), 1, "reason: called_twice");
    assert!(letters[0].1.contains(&h.done(&t[0])), "{}", letters[0].1);
    h.machine(None).made_again();
    assert_eq!(h.at(&t[1]), CODE, "reason: a_start_lets_it_in");
    ok(h.report(C, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[0]), REVIEW);
    assert_eq!(h.at(&t[1]), BACK, "reason: not_let_in");
    assert_eq!(why_waits(&h, &t[1]), None);
    assert_eq!(doing(&h, C), to_do(DO_REPORT, &t[1]));
    assert_eq!(doing(&h, A), to_do(DO_CLAIM, &t[2]), "reason: not_free");
}

// DFT2 (做法 r9 §4; r11 §5, §6) said not ok: the writer is called to hand it in again and reads
// why in task_read, it alone; the place is the next one's. Handed in again it waits behind it, no
// review of it is taken meanwhile, and it is tested anew
#[test]
fn a_done_said_not_ok_goes_back_to_its_writer_and_waits_again() {
    let h = here();
    let t = tested_tasks(&h, &[A, D], &[]);
    for (item, seat, n) in [(&t[0], A, "1"), (&t[1], D, "2")] {
        h.tester(item, C);
        h.plan_passed(seat, item, n);
        h.hand_in(seat, item, &format!("d{n}"));
    }
    let (first, step) = (h.done(&t[0]), h.last(&t[0]).id);
    assert!(task_read(&h, A, &t[0]).get("failed_test").is_none());
    ok(h.report(C, &t[0], "not_ok", "r1"));
    assert_eq!(h.at(&t[1]), BACK, "reason: place_kept");
    assert_eq!(doing(&h, A), to_do(DO_DONE, &t[0]), "reason: not_called");
    let words = h.last_letter(DO_DONE);
    assert!(words.contains("failed_test"), "{words}");
    assert!(!words.contains(OWN_SAID), "reason: anothers_words {words}");
    let why = task_read(&h, A, &t[0])["failed_test"].clone();
    assert_eq!(why["said"], OWN_SAID);
    assert_eq!(why["about"], json!(first));
    for seat in [B, C] {
        let v = task_read(&h, seat, &t[0]);
        assert!(v.get("failed_test").is_none(), "reason: told {seat}");
    }
    h.repo.own_at(A, HEAD_3);
    h.hand_in(A, &t[0], "d3");
    assert_eq!(why_waits(&h, &t[0]).as_deref(), Some(WAIT_AGAIN));
    assert_eq!(h.now(A)["waits"], "tester");
    assert!(task_read(&h, A, &t[0]).get("failed_test").is_none());
    let early = h.seat(B, &file(&t[0], "review", "fine", "v1"));
    assert_eq!(code(&early).1, "waits_for_tester", "reason: reviewed_first");
    ok(h.report(C, &t[1], "ok", "r2"));
    assert_eq!(h.at(&t[0]), BACK);
    assert_ne!(h.last(&t[0]).id, step, "reason: the_step_that_failed");
    assert_eq!(doing(&h, C), to_do(DO_REPORT, &t[0]));
    ok(h.report(C, &t[0], "ok", "r3"));
    assert_eq!(h.at(&t[0]), REVIEW);
}

// DFT3 (做法 r11 §1; 18992 L3) another tester named by the page while the first is at work: the
// first one's time ends with the naming, and the second is asked about again
#[test]
fn another_tester_takes_the_task_over_and_is_asked_about() {
    let (h, _hands, _keeper) = here_timed();
    let t = tested_tasks(&h, &[A], &["push"]);
    let item = &t[0];
    let own = h.page(&assign(item, "tester", A, "t0"));
    assert_eq!(code(&own).1, "tester_has_role");
    let v = ok(h.page(&assign(item, "tester", C, "t1")));
    assert_eq!(v["role"]["role"], "tester");
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    ok(h.yes(item, "y1"));
    assert_eq!(h.at(item), BACK);
    let run = |cell: &str| (format!("{RUN_PREFIX}{item}"), cell.to_owned());
    assert_eq!(h.running(C), [run(BACK)], "precondition");
    // the same one again ends nothing
    ok(h.page(&assign(item, "tester", C, "t2")));
    assert_eq!(h.running(C), [run(BACK)], "reason: time_ended");
    ok(h.page(&assign(item, "tester", D, "t3")));
    assert!(h.running(C).is_empty(), "reason: time_goes_on");
    assert_eq!(h.at(item), ASK_BACK, "reason: not_asked_again");
    assert_eq!(h.running(D), [run(ASK_BACK)]);
    ok(h.yes(item, "y2"));
    assert_eq!(doing(&h, D), to_do(DO_REPORT, item));
    ok(h.report(D, item, "ok", "r1"));
    assert_eq!(h.at(item), REVIEW);
}

// DFT4 (做法 r9 §1; r11 §4) nobody is named to test: one thing to do for a small item, said before
// a task comes to the cell, and the task waits there. Named, the task goes in by that same act.
// One said not ok whose tester is taken off is its writer's still
#[test]
fn tasks_with_no_tester_are_one_thing_to_name() {
    let h = here();
    let t = tested_tasks(&h, &[A, D], &[]);
    assert!(no_tester(&h).is_empty(), "reason: before_the_start");
    h.plan_passed(A, &t[0], "1");
    let rows = no_tester(&h);
    assert_eq!(rows.len(), 1, "reason: one_a_task {rows:?}");
    assert_eq!(rows[0]["tasks"], json!(t));
    assert_eq!(rows[0]["cell"], BACK);
    assert_eq!(rows[0]["holds_writer"], false);
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), CODE, "reason: in_with_no_tester");
    assert_eq!(no_tester(&h)[0]["holds_writer"], true);
    let now = h.now(A);
    assert_eq!(now["waits"], "person", "{now}");
    assert_eq!(now["why"], "assign_tester");
    ok(h.page(&assign(&t[0], "tester", C, "t1")));
    assert_eq!(h.at(&t[0]), BACK, "reason: not_let_in");
    assert_eq!(no_tester(&h)[0]["tasks"], json!([t[1]]));
    ok(h.report(C, &t[0], "not_ok", "r1"));
    let mut off = assign(&t[0], "tester", C, "t2");
    off["cancel"] = json!(true);
    ok(h.page(&off));
    assert_eq!(why_waits(&h, &t[0]), None, "reason: waits_on_what_failed");
    assert_eq!(doing(&h, A), to_do(DO_DONE, &t[0]), "reason: nobody_called");
}

// DFT5 (做法 r11; 18992 L2, aeb5c L3) the cell is its writer's from a version on: a task that waits
// for a tester there goes in all the same
#[test]
fn a_wait_ends_when_the_cell_is_its_writers() {
    let h = here();
    let t = tested_tasks(&h, &[A], &[]);
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), CODE);
    let v = h.last(&t[0]);
    let cells = h.db.rulebook_version(&v.ruleset, None).expect("read");
    let cells = cells.expect("a version").cells_json;
    let all = aib_store::flow::cells_of_json(&cells).expect("cells");
    let id = aib_store::flow::custom::custom_id_of(&all, BACK).expect("own");
    let v = h.db.custom_version(id, None).expect("read").expect("there");
    let mut body: Value = serde_json::from_str(&v.body_json).expect("json");
    let all = body.as_object_mut().expect("a body");
    all.remove(aib_store::flow::testers::WORKER);
    let e = aib_store::flow::custom::CustomEdit {
        cell: id.to_owned(),
        base_version: v.version,
        name_key: rb::name_key("try it"),
        body_json: body.to_string(),
        by: PAGE.to_owned(),
    };
    let key = key_of(PAGE, "writers".into(), "sha".into(), AT);
    let w = h.db.custom_edit(e, key, kept, |_| String::new());
    assert!(matches!(w.expect("edit"), Wrote::New(_)));
    h.steps.let_in();
    assert_eq!(h.at(&t[0]), BACK, "reason: waits_for_good");
    assert_eq!(why_waits(&h, &t[0]), None);
    assert_eq!(doing(&h, A), to_do(DO_REPORT, &t[0]));
}

// DFT6 (做法 r11; aeb5c M1) the first in turn is put aside: it does not go in, and what comes after
// it does. Back, it has its turn when there is room
#[test]
fn one_put_aside_holds_nobody_behind_it() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let t = tested_tasks(&h, &[A, D, A], &[]);
    for item in &t {
        h.tester(item, C);
    }
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    h.plan_passed(D, &t[1], "2");
    h.hand_in(D, &t[1], "d2");
    assert_eq!(why_waits(&h, &t[1]).as_deref(), Some(WAIT_AGAIN));
    put(&h, &msgs, ITEM_DEFER, &t[1], "a1");
    ok(h.report(C, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[1]), CODE, "reason: put_aside_and_tested");
    h.plan_passed(A, &t[2], "3");
    h.hand_in(A, &t[2], "d3");
    assert_eq!(h.at(&t[2]), BACK, "reason: stands_behind_it");
    put(&h, &msgs, ITEM_UNDEFER, &t[1], "a2");
    assert_eq!(h.at(&t[1]), CODE, "reason: two_at_once");
    ok(h.report(C, &t[2], "ok", "r2"));
    assert_eq!(h.at(&t[1]), BACK, "reason: turn_lost");
}
