//! FLOW 2.4.6 (做法 r9 §1, §5): what the page is told before the person names a tester or leaves a
//! cell out (`GET …/items/{id}/testers`).

use super::called::put;
use super::*;
use crate::dev_flow_not_run::{answer, NOT_RUN};
use crate::dev_flow_split::ITEM_DEFER;
use crate::dev_flow_testers::testers_answer;

const WHY: &str = "no Windows at hand";

/// The rulebook the project follows, with a cell `BACK` a tester works before 審成果.
fn tested_book(h: &Here) {
    tested_with(h, &[]);
}

/// The same, whose cell does `actions`: with one, the person is asked before it.
fn tested_with(h: &Here, actions: &[&str]) {
    let id = h.tested("try it", actions);
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(h.cells(), REVIEW, BACK, &id), "book")));
}

fn who(h: &Here, id: &str) -> Value {
    ok(testers_answer(true, Ok(h.db.clone()), &h.store, id))
}

fn ids(v: &Value) -> Vec<String> {
    let all = v["tasks"].as_array().expect("reason: no_tasks");
    all.iter().map(|t| text(&t["id"])).collect()
}

/// The one task of `id`'s own answer.
fn task(h: &Here, id: &str) -> Value {
    let v = who(h, id);
    assert_eq!(ids(&v), [id]);
    v["tasks"][0].clone()
}

/// The row of `seat` among those that could be named.
fn seat(v: &Value, seat: &str) -> Option<Value> {
    let all = v["seats"].as_array().expect("reason: no_seats");
    all.iter().find(|s| s["seat"] == seat).cloned()
}

/// What the button of `BACK` of `item` does.
fn can(h: &Here, item: &str) -> Value {
    let t = task(h, item);
    assert_eq!(t["cells"][0]["cell"], BACK);
    assert_eq!(t["cells"][0]["name"], "try it", "reason: unnamed");
    t["cells"][0]["can"].clone()
}

/// The person's word on `BACK` of `item`: the code it is refused with, or none.
fn word(h: &Here, item: &str, undo: bool, key: &str) -> Option<String> {
    let mut b = json!({
        "type": NOT_RUN,
        "item": item,
        "cell": BACK,
        "undo": undo,
        "why": WHY,
        "idem_key": key,
    });
    if let Some(s) = h.db.last_step(item).expect("read") {
        b["step"] = json!(s.id);
    }
    let s = answer(&h.db, &h.store, Some(&h.steps), PAGE, &b, AT);
    let s = looked(&h.steps, None, &b, s);
    s.is_err().then(|| code(&s).1)
}

// WTS1 (§1) every task of a small item that is to be tested, once, and which seat may not test
// which: one that writes or reviews it. One put aside is asked about no more
#[test]
fn who_could_test_the_tasks_of_a_small_item() {
    let h = here();
    let (small, t) = h.minor("Fruit", &[A, D]);
    assert_eq!(ids(&who(&h, &small)), [""; 0], "reason: no_cell_to_test");
    tested_book(&h);
    let v = who(&h, &small);
    assert_eq!(ids(&v), t);
    assert_eq!(v["tasks"][0]["tester"], Value::Null);
    let not = |s: &str| seat(&v, s).expect("reason: not_listed")["not"].clone();
    assert_eq!(not(A), json!([t[0]]));
    assert_eq!(not(B), json!(t), "reason: a_reviewer_tests");
    assert_eq!(not(C), json!([]));
    let has = |s: &str| seat(&v, s).expect("reason: not_listed")["has"].clone();
    let name = h.db.item(&t[0]).expect("read").expect("item").name;
    assert_eq!(has(A), json!({ "item": t[0], "name": name }));
    assert_eq!(has(C), Value::Null);
    ok(h.page(&assign(&t[0], "tester", C, "on")));
    let named = json!({ "seat": C, "gone": false });
    let said = task(&h, &t[0]);
    assert_eq!(said["tester"], named);
    assert_eq!(said["over"], false);
    let msgs = crate::messages::scratch_db();
    put(&h, &msgs, ITEM_DEFER, &t[0], "a1");
    assert_eq!(ids(&who(&h, &small)), [t[1].clone()], "reason: put_aside");
    assert_eq!(can(&h, &t[0]), Value::Null, "reason: a_button_put_aside");
    assert_eq!(task(&h, &t[0])["over"], true, "reason: over_unsaid");
    let none = testers_answer(true, Ok(h.db.clone()), &h.store, "dfi_none");
    assert_eq!(code(&none), (StatusCode::NOT_FOUND, "not_found".to_owned()));
}

// WTS2 (§4, §5) the button is what the word would be taken as: to leave out, to run after all, to
// go on though it failed, and none once it passed
#[test]
fn a_button_is_what_the_word_is_taken_as() {
    let h = here();
    let (_, t) = h.minor("Fruit", &[A]);
    let item = &t[0];
    tested_book(&h);
    h.tester(item, C);
    assert_eq!(can(&h, item), "leave", "reason: not_before_the_claim");
    h.plan_passed(A, item, "1");
    assert_eq!(word(&h, item, false, "n1"), None);
    let said = task(&h, item)["cells"][0].clone();
    assert_eq!(said["can"], "run");
    assert_eq!(said["left_out"], WHY);
    assert_eq!(word(&h, item, true, "n2"), None);
    let said = task(&h, item)["cells"][0].clone();
    assert_eq!(said["left_out"], Value::Null, "reason: taken_back");
    assert_eq!(said["last_why"], json!(WHY), "reason: why_not_kept");
    h.hand_in(A, item, "d1");
    assert_eq!(can(&h, item), "leave");
    ok(h.report(C, item, "not_ok", "r1"));
    assert_eq!(can(&h, item), "go_on", "reason: failed_is_left_out");
    h.repo.own_at(A, HEAD_2);
    h.hand_in(A, item, "d2");
    ok(h.report(C, item, "ok", "r2"));
    assert_eq!(can(&h, item), Value::Null, "reason: a_button_refused");
    let refused = word(&h, item, false, "n3");
    assert_eq!(refused.as_deref(), Some("cell_passed"));
}

// WTS3 (§1) what a task waits for, and how many wait behind the one that has the place
#[test]
fn what_a_task_waits_for_is_said() {
    let h = here();
    let first = h.minor("Fruit", &[A]).1.remove(0);
    let next = h.minor("Nuts", &[D]).1.remove(0);
    tested_book(&h);
    h.tester(&first, C);
    h.plan_passed(A, &first, "1");
    h.plan_passed(D, &next, "2");
    h.hand_in(A, &first, "d1");
    h.hand_in(D, &next, "d2");
    let waits = |id: &str| task(&h, id)["waits"].clone();
    assert_eq!(waits(&first), Value::Null);
    assert_eq!(waits(&next), json!({ "cell": BACK, "for": "nobody" }));
    assert_eq!(task(&h, &first)["behind"], 0);
    let v = who(&h, &next);
    let c = seat(&v, C).expect("reason: not_listed");
    assert_eq!(c["before"], 1, "reason: not_said_before");
    h.tester(&next, C);
    let name = h.db.item(&first).expect("read").expect("item").name;
    let before = json!({ "item": first, "name": name, "asks": false });
    let want = json!({ "cell": BACK, "for": "busy", "before": before });
    assert_eq!(waits(&next), want);
    assert_eq!(task(&h, &first)["behind"], 1);
    let v = who(&h, &next);
    let c = seat(&v, C).expect("reason: not_listed");
    assert_eq!(c["before"], 1, "reason: before_itself");
    ok(h.report(C, &first, "ok", "r1"));
    assert_eq!(h.at(&next), BACK, "precondition");
    assert_eq!(waits(&next), Value::Null);
}

// WTS4 (§1) what a seat has to do in another project: that there is something, never what
#[test]
fn another_projects_task_is_not_named() {
    let h = here();
    let t = h.minor("Fruit", &[A]).1;
    tested_book(&h);
    let p = second_project(&h);
    let v = ok(h.page(&add(&p, "Secret Plum", "s1")));
    let other = text(&v["item"]["id"]);
    ok(h.page(&assign(&other, "write", D, "s2")));
    let v = who(&h, &t[0]);
    let d = seat(&v, D).expect("reason: not_listed");
    assert_eq!(d["has"], json!({ "elsewhere": true }));
    let all = v.to_string();
    assert!(!all.contains("Secret Plum"), "reason: its_name {all}");
    assert!(!all.contains(&other), "reason: its_id {all}");
}

// WTS5 (§1) a seat that only reads, and one put away, are none to name; a tester put away is said
// to be gone, and its task waits for another
#[test]
fn a_seat_that_could_not_report_is_not_offered() {
    let h = here();
    let item = h.minor("Fruit", &[A]).1.remove(0);
    tested_book(&h);
    let made = |id: &str, mode: &str| {
        let seat = aib_store::Seat {
            seat_id: id.to_owned(),
            name: id.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let meta = aib_store::SeatMeta {
            seat_id: id.to_owned(),
            provider: "claude".to_owned(),
            role: None,
            cwd: "/w".to_owned(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: AT.to_owned(),
            mode: Some(mode.to_owned()),
            axis_id: None,
            cabin: None,
        };
        let event = aib_store::NewEvent {
            event_id: format!("ev_{id}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: id.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let store = &h.store;
        let got = store.create_seat_with_meta(seat, meta, event, None, 201, json!({}));
        assert!(got.is_ok(), "precondition: seat");
    };
    made("seat_reads", "safe");
    made("seat_works", "work");
    let v = who(&h, &item);
    assert_eq!(seat(&v, "seat_reads"), None, "reason: reads_only");
    assert_eq!(seat(&v, "seat_works").expect("listed")["brand"], "claude");
    h.tester(&item, C);
    h.archive(C);
    assert_eq!(seat(&who(&h, &item), C), None, "reason: put_away");
    h.plan_passed(A, &item, "1");
    h.hand_in(A, &item, "d1");
    let t = task(&h, &item);
    assert_eq!(t["tester"], json!({ "seat": C, "gone": true }));
    assert_ne!(h.at(&item), REVIEW, "reason: passed_over");
}

// WTS6 (§1) the one before it stands at its question, so the person's yes is what it waits for;
// their tester put away, another one is
#[test]
fn behind_a_question_the_yes_is_waited_for() {
    let h = here();
    let first = h.minor("Fruit", &[A]).1.remove(0);
    let next = h.minor("Nuts", &[D]).1.remove(0);
    tested_with(&h, &["push"]);
    for (item, seat, n) in [(&first, A, "1"), (&next, D, "2")] {
        h.tester(item, C);
        h.plan_passed(seat, item, n);
        h.hand_in(seat, item, &format!("d{n}"));
    }
    assert_ne!(h.at(&first), BACK, "precondition: at its question");
    let waits = task(&h, &next)["waits"].clone();
    assert_eq!(waits["for"], "busy", "{waits}");
    assert_eq!(waits["before"]["asks"], true, "reason: asks_unsaid");
    h.archive(C);
    let waits = task(&h, &next)["waits"].clone();
    assert_eq!(waits["for"], "gone", "reason: waits_for_one_put_away");
}

// WTS7 (§1; 18992 on da1614407) one tester said not ok to as many dones of a task as it may: the
// next one waits, and says that is why; another tester named, it is tested
#[test]
fn a_tester_that_failed_it_so_many_times_is_not_waited_for_in_silence() {
    let h = here();
    let item = h.minor("Fruit", &[A]).1.remove(0);
    tested_book(&h);
    h.tester(&item, C);
    h.plan_passed(A, &item, "1");
    for n in 1..=aib_store::flow::testers::TESTED_DONES_MAX {
        h.hand_in(A, &item, &format!("d{n}"));
        assert_eq!(h.at(&item), BACK, "reason: stopped_early {n}");
        ok(h.report(C, &item, "not_ok", &format!("r{n}")));
    }
    // it waits where it stands, so the cell is the same: what says it went in is a step
    let step = || h.db.last_step(&item).expect("read").map(|s| s.id);
    let before = step();
    h.hand_in(A, &item, "last");
    assert_eq!(step(), before, "reason: no_end");
    let want = json!({ "cell": BACK, "for": "too_many" });
    assert_eq!(task(&h, &item)["waits"], want, "reason: why_unsaid");
    ok(h.page(&assign(&item, "tester", D, "t2")));
    assert_eq!(h.at(&item), BACK, "reason: another_one_not_let_in");
    assert_ne!(step(), before, "reason: another_one_not_let_in");
}

// WTS8 (§1; 18992 on b3ced842d N3) a tester is named and free, and nobody looked yet: it is the
// task's turn, said as such, until it goes in
#[test]
fn a_task_whose_turn_it_is_says_so() {
    let h = here();
    let item = h.minor("Fruit", &[A]).1.remove(0);
    tested_book(&h);
    h.plan_passed(A, &item, "1");
    h.hand_in(A, &item, "d1");
    let waits = || task(&h, &item)["waits"].clone();
    assert_eq!(waits()["for"], "nobody", "precondition");
    // the row alone, with none of the looks that come after an act
    h.tester(&item, C);
    assert_eq!(waits(), json!({ "cell": BACK, "for": "turn" }));
    h.steps.let_in();
    assert_eq!(h.at(&item), BACK, "reason: not_let_in");
    assert_eq!(waits(), Value::Null, "reason: waits_inside");
}
