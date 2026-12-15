//! FLOW 2.4.6 (做法 r9, r11): the tasks another seat tests, one at a time a tester; whom each of
//! the seats is called to meanwhile, and what the person is asked to name.

use super::called::put;
use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_now::{shown_to, Shown};
use crate::dev_flow_read::TASK_READ;
use crate::dev_flow_split::{ITEM_DEFER, ITEM_UNDEFER};
use aib_store::flow::testers::{WAIT_AGAIN, WAIT_NEXT};

pub(super) const HEAD_3: &str = "3333333333333333333333333333333333333333";

/// A cell of the writer's own, before the tester's or after it.
const NOTE: &str = "note";

/// A task for each of `writers`, each in a small item of its own, in a rulebook with the cell
/// `BACK` a tester works before 審成果; `actions` what it declares.
fn tested_tasks(h: &Here, writers: &[&str], actions: &[&str]) -> Vec<String> {
    let id = h.tested("try it", actions);
    let mut t = Vec::new();
    for (n, w) in writers.iter().enumerate() {
        t.extend(h.minor(&format!("Fruit{n}"), &[*w]).1);
    }
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(h.cells(), REVIEW, BACK, &id), "book")));
    t
}

/// [`tested_tasks`], all of one small item.
fn tested_in_one(h: &Here, writers: &[&str], actions: &[&str]) -> Vec<String> {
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

/// The rows of `kind` the person is waited for with, as the page reads them.
fn waited_for(h: &Here, kind: &str) -> Vec<Value> {
    let p = h.project();
    let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, &p));
    let rows = v["waiting"].as_array().expect("reason: no_list").clone();
    rows.into_iter().filter(|r| r["kind"] == kind).collect()
}

/// The rows of who tests.
fn no_tester(h: &Here) -> Vec<Value> {
    waited_for(h, "assign_tester")
}

/// The open wait of `item`: its id.
fn turn(h: &Here, item: &str) -> Option<String> {
    h.db.tester_wait(item).expect("read").map(|w| w.id)
}

// DFT1 (做法 r9 §2, §3; r11 §2, §7) two tasks of one tester: the second waits where it stands,
// through a start too, and goes in when the first is done. The writer of one with its tester, or
// on its way there, claims nothing new, be it called to or not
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
    let claim = |key: &str| h.seat(A, &file(&t[2], "claim", "mine", key));
    assert_eq!(code(&claim("c3")).1, "previous_in_test");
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
    assert_ne!(h.now(A)["waits"], "tester", "reason: not_free");
    ok(claim("c4"));
}

// DFT60 (做法 r9 §1) two writers that test each other's task: neither waits for the other, each is
// called to the other's once its own is handed in, and both go on
#[test]
fn two_writers_test_each_others_tasks() {
    let h = here();
    let t = tested_tasks(&h, &[A, D], &[]);
    h.tester(&t[0], D);
    h.tester(&t[1], A);
    h.plan_passed(A, &t[0], "1");
    h.plan_passed(D, &t[1], "2");
    h.hand_in(A, &t[0], "d1");
    h.hand_in(D, &t[1], "d2");
    for item in &t {
        assert_eq!(h.at(item), BACK, "reason: waits_for_each_other");
    }
    assert_eq!(doing(&h, D), to_do(DO_REPORT, &t[0]));
    assert_eq!(doing(&h, A), to_do(DO_REPORT, &t[1]));
    ok(h.report(D, &t[0], "ok", "r1"));
    ok(h.report(A, &t[1], "ok", "r2"));
    for item in &t {
        assert_eq!(h.at(item), REVIEW, "reason: not_on");
    }
}

// DFT61 (18992 on fccdd8197 L1) the writer's done held for room on the disk, then let go: the
// tester, at work on a task of its own, is not taken off it, be the task let in from the writing
// or from the tester's cell said not ok
#[test]
fn a_held_done_let_go_takes_no_tester_off_its_own_task() {
    use crate::dev_flow_resource::GB;
    let (h, free, resource) = here_spaced();
    let t = tested_tasks(&h, &[A, C], &[]);
    let item = &t[0];
    h.tester(item, C);
    plan_passed_needing(&h, item);
    h.plan_passed(C, &t[1], "2");
    let own = [(format!("{RUN_PREFIX}{}", t[1]), CODE.to_owned())];
    assert_eq!(h.running(C), own, "precondition");
    for n in 1..=2 {
        let stood = h.last(item).id;
        free.store(5 * GB, Ordering::SeqCst);
        h.hand_in(A, item, &format!("d{n}"));
        assert_eq!(h.last(item).id, stood, "precondition: held {n}");
        free.store(100 * GB, Ordering::SeqCst);
        resource.recheck(item).expect("look");
        assert_eq!(h.at(item), BACK, "precondition: let go {n}");
        assert_eq!(h.last(item).ticket, Some(h.done(item)));
        assert_eq!(h.running(C), own, "reason: taken_off_its_own {n}");
        ok(h.report(C, item, "not_ok", &format!("r{n}")));
        assert_eq!(h.running(C), own, "reason: off_after_its_word {n}");
        h.repo.own_at(A, HEAD_3);
    }
}

// DFT62 (afb95 on fe76c4627 L1, L2; 18992 N1) the writer's done held for room while the tester
// works on a task of its own: the writer's time on it ends, the board says it waits, and the
// tester's wait for it begins once its own task is out of its hands
#[test]
fn a_held_done_is_nobodys_work_and_the_tester_waits_once_it_is_free() {
    use crate::dev_flow_resource::GB;
    let (h, free, _resource) = here_spaced();
    let t = tested_tasks(&h, &[A, C], &[]);
    let item = &t[0];
    h.tester(item, C);
    h.tester(&t[1], D);
    plan_passed_needing(&h, item);
    h.plan_passed(C, &t[1], "2");
    let run = |i: &str| format!("{RUN_PREFIX}{i}");
    let on = |seat: &str| h.running(seat).into_iter().map(|s| s.0).collect::<Vec<_>>();
    assert_eq!(on(A), [run(item)], "precondition");
    assert_eq!(on(C), [run(&t[1])], "precondition");
    free.store(5 * GB, Ordering::SeqCst);
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), CODE, "precondition: held");
    assert!(on(A).is_empty(), "reason: writer_still_timed");
    assert_eq!(on(C), [run(&t[1])], "reason: taken_off_its_own");
    let project = h.db.item(item).expect("read").expect("item").project;
    let tree = tree_of(&h, &project);
    assert_eq!(row(&tree, item)["dot"], "waiting", "reason: said_at_work");
    h.hand_in(C, &t[1], "d2");
    assert_eq!(h.at(&t[1]), BACK, "precondition: it needs no room");
    assert_eq!(on(C), [run(item)], "reason: wait_not_begun");
}

// DFT64 (18992 on b3f151afa6 L1) held for room as its review passed, then sent back by the person:
// it is written again, and neither its dot nor its writer's time says it waits for room. Handed in
// again with no room, it goes to its review once there is some (afb95 on e97817e56b L1)
#[test]
fn what_left_the_cell_it_was_held_in_waits_for_no_room() {
    use crate::dev_flow_resource::GB;
    let (h, free, resource) = here_spaced();
    let item = h.item(&[A], &[B, D]);
    let mut claim = file(&item, "claim", "mine", "c1");
    claim["need_gb"] = json!(10.0);
    ok(h.seat(A, &claim));
    h.hand_in(A, &item, "d1");
    ok(h.seat(B, &file(&item, "review", "fine", "v1")));
    free.store(5 * GB, Ordering::SeqCst);
    ok(h.seat(D, &file(&item, "review", "fine", "v2")));
    assert_eq!(h.at(&item), REVIEW, "precondition: held");
    let dot = || row(&tree_of(&h, &h.project()), &item)["dot"].clone();
    assert_eq!(dot(), "waiting", "precondition");
    ok(h.page(&accept(&item, VERDICT_NOT_OK, "n1")));
    assert_eq!(h.at(&item), CODE, "precondition: sent back");
    let open = h.db.open_spans().expect("open");
    let waits = open.iter().any(|s| s.kind == "wait_resource");
    assert!(!waits, "reason: timed_as_waiting");
    assert_eq!(dot(), "working", "reason: said_waiting");
    h.repo.own_at(A, HEAD_3);
    h.hand_in(A, &item, "d2");
    assert_eq!(h.at(&item), CODE, "precondition: held again");
    assert_eq!(dot(), "waiting", "reason: not_said_held_again");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(&item).expect("look");
    assert_eq!(h.at(&item), REVIEW, "reason: handed_in_and_never_reviewed");
}

// DFT65 (18992 on b3f151afa6 L1) held for room, then put aside: the tester, free again, waits for
// nothing of it, and its dot does not say it waits
#[test]
fn what_is_put_aside_while_held_is_waited_for_by_nobody() {
    use crate::dev_flow_resource::GB;
    let (h, free, _resource) = here_spaced();
    let msgs = crate::messages::scratch_db();
    let t = tested_tasks(&h, &[A, C], &[]);
    h.tester(&t[0], C);
    h.tester(&t[1], D);
    plan_passed_needing(&h, &t[0]);
    h.plan_passed(C, &t[1], "2");
    free.store(5 * GB, Ordering::SeqCst);
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), CODE, "precondition: held");
    put(&h, &msgs, ITEM_DEFER, &t[0], "x1");
    h.hand_in(C, &t[1], "d2");
    let run = format!("{RUN_PREFIX}{}", t[0]);
    assert!(
        h.running(C).iter().all(|s| s.0 != run),
        "reason: waits_for_what_is_aside"
    );
    let tree = tree_of(&h, &h.project());
    assert_ne!(row(&tree, &t[0])["dot"], "waiting", "reason: said_waiting");
}

// DFT63 (afb95 on fe76c4627 N1) the other way round: a seat's own done held for room takes it from
// the task it works on, as the done does with room
#[test]
fn a_seats_own_held_done_is_what_it_waits_for() {
    use crate::dev_flow_resource::GB;
    let (h, free, _resource) = here_spaced();
    let mut t = Vec::new();
    for name in ["Fruit", "Greens"] {
        t.extend(h.minor(name, &[A]).1);
    }
    // a seat writes one task at a time: the first is in its review when it claims the second, and
    // sent back while it works on that one
    let mut claim = file(&t[0], "claim", "mine", "c1");
    claim["need_gb"] = json!(10.0);
    ok(h.seat(A, &claim));
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), REVIEW, "precondition: room enough");
    ok(h.seat(A, &file(&t[1], "claim", "mine", "c2")));
    ok(h.seat(B, &fail(&t[0], "v1")));
    assert_eq!(h.at(&t[0]), CODE, "precondition: sent back");
    let on = || h.running(A).into_iter().map(|s| s.0).collect::<Vec<_>>();
    assert_eq!(on(), [format!("{RUN_PREFIX}{}", t[1])], "precondition");
    let stood = h.last(&t[0]).id;
    free.store(5 * GB, Ordering::SeqCst);
    h.repo.own_at(A, HEAD_3);
    h.hand_in(A, &t[0], "d2");
    assert_eq!(h.last(&t[0]).id, stood, "precondition: held");
    let want = [format!("{RUN_PREFIX}{}", t[0])];
    assert_eq!(on(), want, "reason: left_on_the_other");
}

// DFT7 (aeb5c on 5b0e160f4 M2) two tasks of one small item, the plan of it reviewed once: the
// first one tested waits for the other in 回頭看, and the last one takes the review of both
#[test]
fn two_tasks_of_a_small_item_are_tested_and_reviewed_together() {
    let h = here();
    let t = tested_in_one(&h, &[A, D], &[]);
    for item in &t {
        h.tester(item, C);
    }
    h.plan_passed(A, &t[0], "1");
    ok(h.seat(D, &file(&t[1], "claim", "mine", "c-2")));
    assert_eq!(h.at(&t[1]), CODE, "precondition");
    h.hand_in(A, &t[0], "d1");
    h.hand_in(D, &t[1], "d2");
    ok(h.report(C, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[0]), LOOKBACK);
    assert_eq!(h.at(&t[1]), BACK, "reason: not_let_in");
    ok(h.report(C, &t[1], "ok", "r2"));
    assert_eq!(h.at(&t[1]), REVIEW);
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
    let t = tested_in_one(&h, &[A, D], &[]);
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

// DFT8 (18992 on 5b0e160f4 M1) a done handed in again with no room on the disk: once there is room
// it is tested, be it filed from the tester's cell said not ok or from a cell of the writer's after
// it, with an 問你 before that cell or not; what the writer says there meanwhile takes it nowhere.
// The step the person's answer lets go is the same one
#[test]
fn a_done_held_for_room_is_tested_all_the_same() {
    use crate::dev_flow_resource::GB;
    for (guarded, later) in [(false, false), (false, true), (true, false), (true, true)] {
        let (h, free, resource) = here_spaced();
        let push: &[&str] = if guarded { &["push"] } else { &[] };
        let id = h.tested("try it", if later { &[] } else { push });
        let mut cells = with_own(h.cells(), REVIEW, BACK, &id);
        if later {
            let note = h.own("note it", push);
            cells = with_own(cells, REVIEW, NOTE, &note);
        }
        let item = h.item_on(&[B], &cells);
        h.tester(&item, C);
        plan_passed_needing(&h, &item);
        h.hand_in(A, &item, "d1");
        if guarded && !later {
            ok(h.yes(&item, "y1"));
        }
        assert_eq!(h.at(&item), BACK);
        ok(h.report(C, &item, if later { "ok" } else { "not_ok" }, "r1"));
        if guarded && later {
            ok(h.yes(&item, "y1"));
        }
        let stood = h.last(&item);
        assert_eq!(stood.to_cell, if later { NOTE } else { BACK });
        free.store(5 * GB, Ordering::SeqCst);
        h.repo.own_at(A, HEAD_3);
        h.hand_in(A, &item, "d2");
        assert_eq!(h.last(&item).id, stood.id, "precondition: held");
        if later {
            let said = h.report(A, &item, "ok", "r2");
            assert_eq!(code(&said).1, "waits_for_tester", "reason: walked_past");
        }
        let to = if guarded && !later { ASK_BACK } else { BACK };
        let step = crate::dev_flow_resource::Step {
            item: item.clone(),
            who: format!("seat:{A}"),
            from: stood.to_cell.clone(),
            to: stood.to_cell,
        };
        let ready = h.steps.ready_held(&step).ok().flatten();
        let write = ready.expect("reason: not_made").write;
        assert_eq!(write.step.to_cell, to, "reason: the_answers_step");
        assert_eq!(write.tested, Some(h.done(&item)));
        free.store(100 * GB, Ordering::SeqCst);
        resource.recheck(&item).expect("look");
        assert_eq!(h.at(&item), to, "reason: not_tested {guarded} {later}");
        assert_eq!(h.last(&item).ticket, Some(h.done(&item)));
        if guarded && !later {
            ok(h.yes(&item, "y2"));
        }
        ok(h.report(C, &item, "ok", "r3"));
        assert_ne!(h.at(&item), BACK, "reason: never_goes_on");
    }
}

// DFT17 (aeb5c on 132745838 M2) handed in for the first time with no room on the disk, and the
// tester at work on another task once there is: it waits to be tested, and is
#[test]
fn a_first_done_held_for_room_waits_for_its_tester() {
    use crate::dev_flow_resource::GB;
    let (h, free, resource) = here_spaced();
    let t = tested_tasks(&h, &[A, D], &[]);
    for item in &t {
        h.tester(item, C);
    }
    plan_passed_needing(&h, &t[0]);
    h.plan_passed(D, &t[1], "2");
    h.hand_in(D, &t[1], "d2");
    assert_eq!(h.at(&t[1]), BACK, "precondition");
    free.store(5 * GB, Ordering::SeqCst);
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), CODE, "precondition: held");
    assert_eq!(why_waits(&h, &t[0]), None, "precondition: for room");
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(&t[0]).expect("look");
    assert_eq!(h.at(&t[0]), CODE, "reason: not_tested");
    assert_eq!(why_waits(&h, &t[0]).as_deref(), Some(WAIT_AGAIN));
    ok(h.report(C, &t[1], "ok", "r2"));
    assert_eq!(h.at(&t[0]), BACK, "reason: not_let_in");
    assert_eq!(h.last(&t[0]).ticket, Some(h.done(&t[0])));
}

// DFT18 (aeb5c on 132745838 M3) one with its tester, or waiting for it, put aside: its writer is
// called to the next one, and may claim it
#[test]
fn one_put_aside_while_it_is_tested_holds_no_claim() {
    for queued in [false, true] {
        let h = here();
        let msgs = crate::messages::scratch_db();
        let t = tested_tasks(&h, &[D, A, A], &[]);
        for item in &t {
            h.tester(item, C);
        }
        if queued {
            h.plan_passed(D, &t[0], "0");
            h.hand_in(D, &t[0], "d0");
        }
        h.plan_passed(A, &t[1], "1");
        h.hand_in(A, &t[1], "d1");
        assert_eq!(h.at(&t[1]) == BACK, !queued, "precondition");
        let claim = |key: &str| h.seat(A, &file(&t[2], "claim", "mine", key));
        assert_eq!(code(&claim("c1")).1, "previous_in_test", "precondition");
        put(&h, &msgs, ITEM_DEFER, &t[1], "a1");
        assert_eq!(doing(&h, A), to_do(DO_CLAIM, &t[2]));
        ok(claim("c2"));
    }
}

// DFT9 (afb95 on 5b0e160f4 M1) in 回頭看 with a new done to be tested, waiting for the tester or
// for room on the disk: the other task of the small item put aside sends nothing to its review,
// and the done is tested when its turn comes
#[test]
fn a_small_items_review_waits_for_the_done_to_be_tested() {
    use crate::dev_flow_resource::GB;
    for low in [false, true] {
        let (h, free, resource) = here_spaced();
        let msgs = crate::messages::scratch_db();
        let id = h.tested("try it", &[]);
        let (minor, t) = h.minor("Fruit", &[A, D]);
        let (_, other) = h.minor("Nuts", &[D]);
        h.quiet_book(&h.project(), GENERAL);
        ok(h.page(&rb_edit(1, &with_own(h.cells(), REVIEW, BACK, &id), "book")));
        h.tester(&t[0], C);
        h.tester(&other[0], C);
        plan_passed_needing(&h, &t[0]);
        h.hand_in(A, &t[0], "d1");
        ok(h.report(C, &t[0], "ok", "r1"));
        assert_eq!(h.at(&t[0]), LOOKBACK);
        if low {
            free.store(5 * GB, Ordering::SeqCst);
        } else {
            h.plan_passed(D, &other[0], "2");
            h.hand_in(D, &other[0], "d0");
            assert_eq!(h.at(&other[0]), BACK, "precondition: no place");
        }
        h.repo.own_at(A, HEAD_3);
        h.hand_in(A, &t[0], "d2");
        assert_eq!(h.at(&t[0]), LOOKBACK, "precondition: waits");
        put(&h, &msgs, ITEM_DEFER, &t[1], "a1");
        assert_eq!(h.at(&t[0]), LOOKBACK, "reason: walked_past low={low}");
        let none: [&str; 0] = [];
        assert_eq!(h.calls(&minor), none, "reason: review_called low={low}");
        if low {
            free.store(100 * GB, Ordering::SeqCst);
            resource.recheck(&t[0]).expect("look");
        } else {
            ok(h.report(C, &other[0], "ok", "r2"));
        }
        assert_eq!(h.at(&t[0]), BACK, "reason: never_tested low={low}");
        assert_eq!(h.last(&t[0]).ticket, Some(h.done(&t[0])));
    }
}

// DFT10 (afb95 on 5b0e160f4 M1) an ok held for room, then a new done that waits for the tester: the
// step that ok asked for is not made any more, the wait keeps its turn
#[test]
fn a_step_kept_since_before_the_done_is_not_made() {
    use crate::dev_flow_resource::GB;
    let (h, free, resource) = here_spaced();
    let id = h.tested("try it", &[]);
    let note = h.own("note it", &[]);
    let cells = with_own(h.cells(), REVIEW, BACK, &id);
    let (_, t) = h.minor("Fruit", &[A]);
    let (_, other) = h.minor("Nuts", &[D]);
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(cells, REVIEW, NOTE, &note), "book")));
    let (item, other) = (&t[0], &other[0]);
    h.tester(item, C);
    h.tester(other, C);
    h.plan_passed(D, other, "2");
    plan_passed_needing(&h, item);
    h.hand_in(A, item, "d1");
    ok(h.report(C, item, "ok", "r1"));
    assert_eq!(h.at(item), NOTE);
    h.hand_in(D, other, "d0");
    assert_eq!(h.at(other), BACK, "precondition: no place");
    free.store(5 * GB, Ordering::SeqCst);
    let held = ok(h.report(A, item, "ok", "r2"));
    assert_eq!(held["moved_to"], Value::Null, "precondition: held");
    free.store(100 * GB, Ordering::SeqCst);
    h.repo.own_at(A, HEAD_3);
    h.hand_in(A, item, "d2");
    let waits = turn(&h, item);
    assert!(waits.is_some(), "precondition: waits");
    resource.recheck(item).expect("look");
    assert_eq!(h.at(item), NOTE, "reason: the_old_ok_took_it_on");
    assert_eq!(turn(&h, item), waits, "reason: turn_lost");
    ok(h.report(C, other, "ok", "r3"));
    assert_eq!(h.at(item), BACK, "reason: never_tested");
}

// DFT11 (18992 L2, afb95 N1, aeb5c L3 on 5b0e160f4) an ok whose next cell is the tester's: moved_to
// is that cell when the task went there, null when it waits for its turn, asked again too
#[test]
fn an_ok_that_waits_for_the_tester_says_it_did_not_move() {
    let h = here();
    let id = h.tested("try it", &[]);
    let note = h.own("note it", &[]);
    let cells = with_own(h.cells(), REVIEW, NOTE, &note);
    let (_, one) = h.minor("Fruit", &[A]);
    let (_, two) = h.minor("Nuts", &[D]);
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(cells, REVIEW, BACK, &id), "book")));
    for (n, seat, item) in [("1", A, &one[0]), ("2", D, &two[0])] {
        h.tester(item, C);
        h.plan_passed(seat, item, n);
        h.hand_in(seat, item, &format!("d{n}"));
        assert_eq!(h.at(item), NOTE);
    }
    let went = ok(h.report(A, &one[0], "ok", "r1"));
    assert_eq!(went["moved_to"], json!(BACK));
    for n in 0..2 {
        let waits = ok(h.report(D, &two[0], "ok", "r2"));
        assert_eq!(waits["moved_to"], Value::Null, "reason: said_moved {n}");
    }
    assert_eq!(h.at(&two[0]), NOTE);
    assert_eq!(why_waits(&h, &two[0]).as_deref(), Some(WAIT_NEXT));
    ok(h.report(C, &one[0], "ok", "r3"));
    assert_eq!(h.at(&two[0]), BACK);
}

// DFT12 (18992 on 5b0e160f4 L1) the tester named anew has another task to test first: what it says
// of this one meanwhile is not taken, and the task keeps its turn
#[test]
fn a_report_made_while_the_task_waits_loses_it_no_turn() {
    let h = here();
    let t = tested_tasks(&h, &[A, C], &["push"]);
    for (n, seat, item, tester) in [("1", A, &t[0], C), ("2", C, &t[1], D)] {
        h.tester(item, tester);
        h.plan_passed(seat, item, n);
        h.hand_in(seat, item, &format!("d{n}"));
        ok(h.yes(item, &format!("y{n}")));
        assert_eq!(h.at(item), BACK);
    }
    ok(h.page(&assign(&t[0], "tester", D, "t3")));
    let waits = turn(&h, &t[0]);
    assert!(waits.is_some(), "precondition: waits");
    let said = h.report(D, &t[0], "ok", "r1");
    assert_eq!(code(&said).1, "waits_for_tester", "reason: asked_again");
    assert_eq!(turn(&h, &t[0]), waits, "reason: turn_lost");
    ok(h.report(D, &t[1], "ok", "r2"));
    assert_eq!(h.at(&t[0]), ASK_BACK, "reason: never_let_in");
}

// DFT13 (做法 r9 §3; aeb5c on 5b0e160f4 M3) the seat that tests is put away: what stands in its
// cell and what waits for it are to have another one named, nothing goes in for it, and both are
// tested by the ones named then
#[test]
fn tasks_of_a_tester_put_away_have_another_one_named() {
    let h = here();
    let t = tested_tasks(&h, &[A, D], &[]);
    for (n, seat, item) in [("1", A, &t[0]), ("2", D, &t[1])] {
        h.tester(item, C);
        h.plan_passed(seat, item, n);
        h.hand_in(seat, item, &format!("d{n}"));
    }
    assert_eq!((h.at(&t[0]), h.at(&t[1])), (BACK.into(), CODE.into()));
    assert!(no_tester(&h).is_empty(), "precondition");
    h.archive(C);
    assert_eq!(no_tester(&h).len(), 2, "reason: waits_for_nobody");
    for seat in [A, D] {
        let now = h.now(seat);
        assert_eq!(now["why"], "assign_tester", "reason: not_told {now}");
    }
    ok(h.page(&assign(&t[0], "tester", D, "t1")));
    assert_eq!(h.at(&t[1]), CODE, "reason: in_with_nobody_there");
    assert_eq!(doing(&h, D), to_do(DO_REPORT, &t[0]));
    ok(h.report(D, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[0]), REVIEW);
    ok(h.page(&assign(&t[1], "tester", A, "t2")));
    assert_eq!(h.at(&t[1]), BACK, "reason: not_let_in");
    assert!(no_tester(&h).is_empty());
}

// DFT14 (aeb5c on 5b0e160f4 L2; afb95 L2) said not ok for no fault of the work, it is handed in as
// it is and tested again. What was said is for the one that writes it now, not for a writer before
// it still named
#[test]
fn a_done_that_failed_is_handed_in_again_as_it_is() {
    let h = here();
    let t = tested_tasks(&h, &[A], &[]);
    let item = &t[0];
    h.tester(item, C);
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    let again = |key: &str| h.seat(A, &file(item, "done", DONE_TEXT, key));
    assert_eq!(code(&again("d2")).1, "nothing_new", "precondition");
    let step = h.last(item).id;
    ok(h.report(C, item, "not_ok", "r1"));
    ok(again("d3"));
    assert_eq!(h.at(item), BACK);
    assert_ne!(h.last(item).id, step, "reason: the_step_that_failed");
    ok(h.report(C, item, "not_ok", "r2"));
    ok(h.page(&assign(item, "write", D, "w2")));
    let told = |seat: &str| task_read(&h, seat, item).get("failed_test").is_some();
    assert!(told(D), "reason: not_told");
    assert!(!told(A), "reason: told_one_before");
}

// DFT16 (aeb5c on 5b0e160f4 L4) the one that writes it is taken off while it is tested: no report
// is taken without one, so the person is asked to name one
#[test]
fn a_task_tested_with_nobody_to_write_it_is_the_persons() {
    let h = here();
    let t = tested_tasks(&h, &[A], &[]);
    h.tester(&t[0], C);
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), BACK);
    assert!(waited_for(&h, "assign_writer").is_empty(), "precondition");
    ok(h.page(&cancel(&t[0], "write", A, "w2")));
    let said = h.report(C, &t[0], "ok", "r1");
    assert_eq!(code(&said).1, "no_writer", "precondition");
    let rows = waited_for(&h, "assign_writer");
    assert_eq!(rows.len(), 1, "reason: waits_for_nobody");
    assert_eq!(rows[0]["item"], json!(t[0]));
}

// DFT15 (afb95 on 5b0e160f4 L1) the work is shown to the one that tests it while it stands in its
// cell, and at no other time: not at the 問你, not once it said so, not to the one before it
#[test]
fn the_work_is_shown_to_its_tester_in_the_cell_only() {
    let h = here();
    let t = tested_tasks(&h, &[A], &["push"]);
    let item = &t[0];
    h.tester(item, C);
    let shown = |seat: &str| {
        let snap = h.db.snapshot().expect("snapshot");
        let row = h.db.item(item).expect("read").expect("item");
        shown_to(&h.db, &snap, seat, &row).expect("read")
    };
    assert_eq!(shown(C), Shown::NotNow, "reason: before_the_work");
    h.plan_passed(A, item, "1");
    h.hand_in(A, item, "d1");
    assert_eq!(h.at(item), ASK_BACK);
    assert_eq!(shown(C), Shown::NotNow, "reason: at_the_ask");
    ok(h.yes(item, "y1"));
    assert_eq!(shown(C), Shown::Done(h.done(item), A.to_owned()));
    assert_eq!(shown(D), Shown::NotYours);
    assert_eq!(shown(A), Shown::NotYours);
    ok(h.page(&assign(item, "tester", D, "t2")));
    assert_eq!(shown(C), Shown::NotYours, "reason: to_the_one_before");
    assert_eq!(h.at(item), ASK_BACK);
    ok(h.yes(item, "y2"));
    ok(h.report(D, item, "not_ok", "r1"));
    assert_eq!(shown(D), Shown::NotNow, "reason: after_its_word");
    h.repo.own_at(A, HEAD_3);
    h.hand_in(A, item, "d3");
    ok(h.yes(item, "y3"));
    ok(h.report(D, item, "ok", "r2"));
    assert_eq!(h.at(item), REVIEW);
    assert_eq!(shown(D), Shown::NotNow, "reason: in_review");
}
