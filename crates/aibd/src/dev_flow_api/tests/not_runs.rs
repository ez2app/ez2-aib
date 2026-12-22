//! FLOW 2.4.6 (做法 r9 §5, §6): a tester's cell the person says is not run this time, and what came
//! of each of the person's own cells.

use super::called::put;
use super::testers::HEAD_3;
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
    // why it was left out of the done before is there to say again
    let v = ok(crate::dev_flow_custom::item_answer(&h.db, item));
    assert_eq!(v["left_out_last"], json!([{ "cell": BACK, "why": WHY }]));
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
    // nor is the 問你 one that passed (aeb5c on cf39af327 L1)
    let ask = |what: &str| counted(&h, ASK_BACK, what);
    assert_eq!([ask("passed"), ask("skipped")], [0, 1]);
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
    let step = crate::dev_flow_resource::Step {
        item: item.clone(),
        who: format!("seat:{A}"),
        from: CODE.to_owned(),
        to: BACK.to_owned(),
    };
    let ready = h.steps.ready_held(&step).ok().flatten();
    let write = ready.expect("reason: not_made").write;
    assert_eq!(write.over, [BACK], "reason: goes_past_it_unsaid");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), REVIEW, "reason: gone_into");

    // the same out of a 自查 before it: its done's step was made, the one on is what waits
    let (h, free, resource) = here_spaced();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    let mut cells = h.cells();
    let at = place(&cells, BACK);
    cells.insert(at, review_cell("look", crate::dev_flow_steps::REVIEW_SELF));
    ok(h.page(&rb_edit(2, &cells, "book2")));
    plan_passed_needing(&h, item);
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), "look", "precondition: in_its_self_check");
    free.store(5 * GB, Ordering::SeqCst);
    ok(h.seat(A, &file(item, "review", "checked", "s1")));
    assert_eq!(h.at(item), "look", "precondition: held_out_of_it");
    left_out(&h, item, BACK, "n1");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), REVIEW, "reason: gone_into_from_its_self_check");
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

// TNR11 (afb95 on 2a331a2e4 M1) the key of a cell that was tested is given to another cell: nothing
// came of that one, nobody reads that it passed, and it is counted as skipped
#[test]
fn what_came_of_a_cell_is_not_of_the_next_by_its_key() {
    for left in [false, true] {
        let h = here();
        let t = tested(&h, &[A], &[], false);
        let item = &t[0];
        h.plan_passed(A, item, "1");
        h.hand_in(A, item, "d1");
        if left {
            left_out(&h, item, BACK, "n1");
        } else {
            ok(h.report(C, item, "ok", "r1"));
        }
        assert_eq!(h.at(item), REVIEW);
        assert_ne!(came(&h, item, BACK), is("", ""), "precondition");
        let other = h.tested("try that", &[]);
        let cells = with_own(without(h.cells(), BACK), REVIEW, BACK, &other);
        ok(h.page(&rb_edit(2, &cells, "book2")));
        assert_eq!(came(&h, item, BACK), is("", ""), "reason: anothers {left}");
        let read = ok(h.seat(B, &json!({ "type": TASK_READ, "item": item })));
        assert!(read.get("own_cells").is_none(), "reason: read {left}");
        let n = |what: &str| counted(&h, BACK, what);
        assert_eq!([n("passed"), n("not_run"), n("skipped")], [0, 0, 1]);
    }
}

// TNR12 (aeb5c on cf39af327 M2) said not ok, and handed in again with no room on the disk: the
// person's word, or taking it back, is kept and takes the task nowhere until there is room
#[test]
fn a_word_on_a_done_held_for_room_moves_nothing() {
    for undo in [false, true] {
        let (h, free, resource) = here_spaced();
        let t = tested(&h, &[A], &[], true);
        let item = &t[0];
        plan_passed_needing(&h, item);
        h.hand_in(A, item, "d1");
        ok(h.report(C, item, "not_ok", "r1"));
        let stood = h.last(item).id;
        free.store(5 * GB, Ordering::SeqCst);
        again(&h, item, HEAD_2, "d2");
        assert_eq!(h.last(item).id, stood, "precondition: held");
        let v = left_out(&h, item, BACK, "n1");
        assert_eq!(v["done"], json!(h.done(item)));
        if undo {
            ok(said(&h, item, BACK, true, "n2"));
        }
        let waits = h.db.tester_wait(item).expect("read");
        assert!(waits.is_none(), "reason: a_wait {undo}");
        assert_eq!(h.last(item).id, stood, "reason: no_room_yet {undo}");
        free.store(100 * GB, Ordering::SeqCst);
        resource.recheck(item).expect("look");
        assert_ne!(h.last(item).id, stood, "reason: never_goes_on {undo}");
        let to = if undo { BACK } else { SECOND };
        assert_eq!(h.at(item), to, "reason: word_not_read {undo}");
    }
}

// TNR13 (afb95 on 2a331a2e4 L1) tested, and held for room on its way past the next cell, which is
// run after all meanwhile: with room again the task goes into it
#[test]
fn one_held_on_its_way_past_a_cell_run_after_all_goes_into_it() {
    let (h, free, resource) = here_spaced();
    let t = tested(&h, &[A], &[], true);
    let item = &t[0];
    plan_passed_needing(&h, item);
    h.hand_in(A, item, "d1");
    left_out(&h, item, SECOND, "n1");
    free.store(5 * GB, Ordering::SeqCst);
    ok(h.report(C, item, "ok", "r1"));
    assert_eq!(h.at(item), BACK, "precondition: held");
    ok(said(&h, item, SECOND, true, "n2"));
    assert_eq!(h.at(item), BACK, "reason: no_room_yet");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), SECOND, "reason: passed_over");
}

// TNR14 (afb95 on 2a331a2e4 N1) said not ok, let go on, and taken back: it failed, and its writer
// is the one to hand it in again
#[test]
fn one_that_failed_and_is_run_after_all_is_its_writers() {
    let h = here();
    let t = tested(&h, &[A], &[], true);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    ok(h.report(C, item, "not_ok", "r1"));
    left_out(&h, item, BACK, "n1");
    assert_eq!(h.at(item), SECOND, "precondition");
    ok(said(&h, item, BACK, true, "n2"));
    assert_eq!(came(&h, item, BACK), is("failed", ""));
    assert_eq!(h.now(A)["do"], DO_DONE, "reason: waits_for_nobody");
    again(&h, item, HEAD_2, "d2");
    assert_eq!(h.at(item), BACK, "reason: not_tested_again");
}

// TNR15 (afb95 on 2a331a2e4 L2) the words said of an own cell are for the seat that writes the task
// now and its reviewers; one that wrote it before reads what came of the cell alone
#[test]
fn a_writer_before_reads_no_words_of_an_own_cell() {
    let h = here();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    ok(h.report(C, item, "not_ok", "r1"));
    ok(h.page(&assign(item, "write", D, "w2")));
    let read = |seat: &str| {
        let v = ok(h.seat(seat, &json!({ "type": TASK_READ, "item": item })));
        let r = v["own_cells"][0].clone();
        (text_or_empty(&r["result"]), r["report"]["said"].clone())
    };
    assert_eq!(read(D), ("failed".to_owned(), json!(OWN_SAID)));
    assert_eq!(read(A), ("failed".to_owned(), Value::Null), "reason: told");
}

// TNR16 (§6) the tree and the card say what came of an own cell by its name: one left out is not
// shown as done for having been stood in, and one of a done before is said to be tested again
#[test]
fn the_tree_and_the_card_say_what_came_of_a_cell() {
    let h = here();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    let row = || {
        let db = Ok(h.db.clone());
        let v = crate::dev_flow_board::tree_answer(true, db, &h.store, &h.project());
        let rows = ok(v)["rows"].as_array().cloned().expect("reason: no_rows");
        let row = rows.into_iter().find(|r| r["id"] == json!(item));
        row.expect("reason: no_row")
    };
    let own = || row()["own"].clone();
    let station = || {
        let db = Ok(h.db.clone());
        let v = crate::dev_flow_card::card_answer(true, db, &h.store, item, &|_| None);
        let all = ok(v)["stations"].as_array().cloned();
        let all = all.expect("reason: no_stations");
        let one = all.into_iter().find(|c| c["cell"] == BACK);
        one.expect("reason: no_cell")["came"].clone()
    };
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    assert_eq!((own(), station()), (Value::Null, Value::Null));
    assert_eq!(row()["own_none"], json!(["try it"]), "reason: none_unsaid");
    left_out(&h, item, BACK, "n1");
    assert_eq!(row()["own_none"], Value::Null, "reason: said_twice");
    for at in [own()[0].clone(), station()] {
        assert_eq!(at["result"], "not_run", "reason: not_said");
        assert_eq!([&at["name"], &at["why"]], [&json!("try it"), &json!(WHY)]);
        assert!(at.get("again").is_none(), "reason: tested_again");
    }
    ok(h.seat(B, &fail(item, "f1")));
    again(&h, item, HEAD_2, "d2");
    ok(h.report(C, item, "ok", "r1"));
    ok(h.seat(B, &fail(item, "f2")));
    again(&h, item, HEAD_3, "d3");
    let old = own()[0].clone();
    assert_eq!(old["result"], "old_done");
    assert_eq!(old["again"], true, "reason: tested_again_unsaid");
}

// TNR17 (afb95 on 337525a65 M1) the same out of a 自查 before the cell: its step on is held for room,
// the cell it was to go past is run after all, and with room again the task goes into it
#[test]
fn one_held_out_of_its_self_check_goes_into_a_cell_run_after_all() {
    let (h, free, resource) = here_spaced();
    let t = tested(&h, &[A], &[], false);
    let item = &t[0];
    let mut cells = h.cells();
    let at = place(&cells, BACK);
    cells.insert(at, review_cell("look", crate::dev_flow_steps::REVIEW_SELF));
    ok(h.page(&rb_edit(2, &cells, "book2")));
    plan_passed_needing(&h, item);
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), "look", "precondition");
    left_out(&h, item, BACK, "n1");
    free.store(5 * GB, Ordering::SeqCst);
    ok(h.seat(A, &file(item, "review", "checked", "s1")));
    assert_eq!(h.at(item), "look", "precondition: held");
    ok(said(&h, item, BACK, true, "n2"));
    assert_eq!(h.at(item), "look", "reason: no_room_yet");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), BACK, "reason: passed_over");
}
