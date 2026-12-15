//! FLOW 2.1.4 (做法 r3 乙): what each cell of a project's rulebooks was walked, read of what the
//! real acts wrote. Which time of a cell a span is of is tested beside the code.

use super::*;
use crate::dev_flow_cells::cells_answer;
use crate::dev_flow_split::ITEM_DEFER;
use crate::dev_flow_steps::HAND_IN;
use aib_store::flow::{Ended, NewSpan};

fn read(h: &Here, p: &str) -> Value {
    ok(cells_answer(true, Ok(h.db.clone()), p))
}

/// The numbers of `rulebook` in the project of `h`.
fn book(h: &Here, rulebook: &str) -> Value {
    let v = read(h, "dfp_1");
    let all = v["rulebooks"].as_array().expect("reason: no_rulebooks");
    let one = all.iter().find(|b| b["ruleset"] == rulebook);
    one.expect("reason: no_such_rulebook").clone()
}

fn cell(book: &Value, key: &str) -> Value {
    let all = book["cells"].as_array().expect("reason: no_cells");
    let one = all.iter().find(|c| c["key"] == key);
    one.expect("reason: no_such_cell").clone()
}

/// How many have passed `key` of 快速通道 and how often it was gone into.
fn fast(h: &Here, key: &str) -> (Value, Value) {
    let c = cell(&book(h, RULEBOOK_FAST), key);
    (c["passed"].clone(), c["times"].clone())
}

/// A span of `item`, over after `ms`; none: it runs.
fn span(h: &Here, id: &str, item: &str, (at, kind): (&str, &str), ms: Option<i64>) {
    let span = NewSpan {
        id: id.to_owned(),
        run: format!("{RUN_PREFIX}{item}"),
        cell: at.to_owned(),
        who: format!("seat:{id}"),
        kind: kind.to_owned(),
        start_at: AT.to_owned(),
        ended: ms.map(|ms| Ended {
            end_at: AT.to_owned(),
            ms,
            estimated: false,
            result: None,
        }),
    };
    h.db.open_span(span).expect("span");
}

// CEL5 a row for each cell of the rulebook the tasks follow, 0 said where nothing was done; a
// rulebook nobody follows or walked is not there; no such project: 404
#[test]
fn every_cell_has_a_row() {
    let h = here();
    h.item(&[A], &[B]);
    let v = read(&h, "dfp_1");
    assert_eq!(v["rulebooks"].as_array().map(Vec::len), Some(1));
    assert!(v.get("unmatched").is_none());
    let b = book(&h, RULEBOOK_FAST);
    assert_eq!(b["tasks"], 1);
    assert!(b.get("gone").is_none());
    let table = aib_store::flow::builtin_table(RULEBOOK_FAST).expect("table");
    let want: Vec<Value> = table
        .iter()
        .map(|c| json!({ "key": c.kind, "passed": 0, "times": 0, "timed": 0 }))
        .collect();
    assert_eq!(b["cells"], json!(want), "reason: a_cell_without_its_row");
    let (status, _) = code(&cells_answer(true, Ok(h.db.clone()), "dfp_none"));
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// CEL6 what the task is past is passed; sent back it is not, and that is counted on the cell it
// was sent back from; one no step goes into is passed and has no times
#[test]
fn one_sent_back_has_not_passed() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(fast(&h, "claim"), (json!(1), json!(1)));
    assert_eq!(fast(&h, CODE), (json!(0), json!(1)), "reason: stands_there");
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    assert_eq!(fast(&h, CODE), (json!(1), json!(1)), "reason: not_passed");
    assert_eq!(fast(&h, HAND_IN), (json!(1), json!(0)));
    ok(h.seat(B, &fail(&item, "r1")));
    assert_eq!(fast(&h, CODE), (json!(0), json!(2)), "reason: still_passed");
    let review = cell(&book(&h, RULEBOOK_FAST), "review_other");
    assert_eq!(review["failed"], 1, "reason: not_where_it_failed");
    let code = cell(&book(&h, RULEBOOK_FAST), CODE);
    assert!(code.get("failed").is_none());
}

// CEL7 (18992 r1 N2) no step leaves 回頭看: it is passed once the task looked back, not before
#[test]
fn look_back_is_passed_when_it_was_done() {
    let h = here();
    h.steps.set_inbox(Arc::new(super::called::Empty));
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "r1")));
    ok(h.seat(C, &file(&item, "review", "fine", "r2")));
    assert_eq!(h.cell(&item).as_deref(), Some(LOOKBACK));
    assert_eq!(fast(&h, LOOKBACK), (json!(0), json!(1)), "reason: early");
    assert_eq!(fast(&h, "review_other"), (json!(1), json!(1)));
    ok(h.look_back(A, &item, "l1"));
    assert_eq!(fast(&h, LOOKBACK), (json!(1), json!(1)), "reason: never");
}

// CEL8 審做法 is walked once for a small item: the task it was not the turn of skipped it, it has
// not passed it; taken out of the rulebook, what was walked of it is in `gone` with its kind
#[test]
fn a_review_that_was_not_its_turn_is_skipped() {
    let h = here();
    h.quiet_book(&h.project(), GENERAL);
    let (_, t) = h.minor("Fruit", &[A, C]);
    ok(h.seat(A, &file(&t[0], "claim", "mine", "c1")));
    ok(h.seat(B, &file(&t[0], "review", "fine", "r1")));
    ok(h.seat(C, &file(&t[1], "claim", "mine", "c2")));
    for x in &t {
        assert_eq!(h.cell(x).as_deref(), Some(CODE), "precondition: at_code");
    }
    let b = book(&h, GENERAL);
    assert_eq!(b["tasks"], 2);
    let row = cell(&b, "review_plan");
    assert_eq!(row["passed"], 1, "reason: skipped_is_passed");
    assert_eq!(row["skipped"], 1, "reason: skipped_not_said");
    let plan = cell(&b, "plan");
    assert_eq!((&plan["passed"], &plan["times"]), (&json!(2), &json!(0)));
    assert!(plan.get("skipped").is_none(), "reason: plan_said_skipped");
    let mut cells = h.cells();
    cells.remove(place(&cells, "review_plan"));
    ok(h.page(&rb_edit(1, &cells, "out")));
    let b = book(&h, GENERAL);
    let gone = &b["gone"];
    assert_eq!(gone.as_array().map(Vec::len), Some(1), "reason: lost");
    assert_eq!(gone[0]["key"], "review_plan");
    assert_eq!(gone[0]["kind"], "review_plan", "reason: not_named");
    assert_eq!(gone[0]["times"], 1);
}

// CEL9 the project follows another rulebook in the middle: what was walked stays under the one it
// was walked by, the task is counted under the new one, and so is what it is past
#[test]
fn what_was_walked_stays_under_its_rulebook() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    h.quiet_book(&h.project(), RULEBOOK_STRICT);
    let (was, now) = (book(&h, RULEBOOK_FAST), book(&h, RULEBOOK_STRICT));
    assert_eq!((&was["tasks"], &now["tasks"]), (&json!(0), &json!(1)));
    let (was, now) = (cell(&was, CODE), cell(&now, CODE));
    assert_eq!((&was["times"], &was["passed"]), (&json!(1), &json!(0)));
    assert_eq!((&now["times"], &now["passed"]), (&json!(0), &json!(1)));
}

// CEL12 (18992 on b5db33595 M1) a 補審 is walked back to from 回頭看, on the review that passed:
// nobody sent the task back
#[test]
fn a_backfill_is_no_sending_back() {
    let h = here();
    h.steps.set_inbox(Arc::new(super::called::Empty));
    let (_, t) = h.minor("Fruit", &[A]);
    ok(h.page(&assign(&t[0], "review", C, "rc")));
    let cells = review_plan_out_and_back(&h);
    ok(h.seat(A, &file(&t[0], "claim", "mine", "c1")));
    ok(h.seat(A, &file(&t[0], "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&t[0], "review", "fine", "r1")));
    ok(h.seat(C, &file(&t[0], "review", "fine", "r2")));
    assert_eq!(h.cell(&t[0]).as_deref(), Some(LOOKBACK), "precondition");
    let count = ok(h.page(&dry(rb_edit(2, &cells, "e2"))));
    ok(h.page(&confirmed(rb_edit(2, &cells, "e3"), &count)));
    let at = h.cell(&t[0]);
    assert_eq!(at.as_deref(), Some("review_plan"), "precondition: back");
    let b = book(&h, GENERAL);
    for c in b["cells"].as_array().expect("cells") {
        assert!(c.get("failed").is_none(), "reason: said_sent_back {c}");
    }
}

// CEL13 (18992 on b5db33595 L1) the project follows another rulebook while the task is in
// review, and the review fails: it failed where it stood, under the one it came there by
#[test]
fn it_failed_under_the_rulebook_it_stood_in() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    h.quiet_book(&h.project(), RULEBOOK_STRICT);
    ok(h.seat(B, &fail(&item, "r1")));
    let was = cell(&book(&h, RULEBOOK_FAST), "review_other");
    assert_eq!(was["failed"], 1, "reason: not_where_it_stood");
    let now = cell(&book(&h, RULEBOOK_STRICT), "review_other");
    assert!(now.get("failed").is_none(), "reason: never_there {now}");
}

// CEL10 a task put aside is not among the tasks, what was walked of it is; every ended length is
// in the answer once: the cells, what goes on, and what is of no rulebook
#[test]
fn every_length_is_there_once() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let item = h.item(&[A], &[B]);
    let fig = h.another("Fig", &[C], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(C, &file(&fig, "claim", "mine", "c2")));
    super::called::put(&h, &msgs, ITEM_DEFER, &fig, "x1");
    span(&h, "s1", &item, (CODE, "work"), Some(50));
    span(&h, "s2", &item, (CODE, "interrupted"), Some(4));
    span(&h, "s3", &fig, (CODE, "work"), Some(600));
    span(&h, "s4", &fig, (CODE, "work"), None);
    span(&h, "s5", &fig, (LOOKBACK, "wait"), Some(7_000));
    span(&h, "s6", "dfi_of_nobody", (CODE, "work"), Some(80_000));
    let b = book(&h, RULEBOOK_FAST);
    assert_eq!(b["tasks"], 1, "reason: put_aside_counted");
    let code = cell(&b, CODE);
    assert_eq!((&code["times"], &code["timed"]), (&json!(2), &json!(1)));
    assert_eq!(code["worked_ms"], 50, "reason: goes_on_and_averaged");
    assert_eq!(code["stopped_ms"], 4);
    assert!(code.get("waited_ms").is_none(), "reason: stop_is_a_wait");
    assert_eq!(code["running"], json!({ "n": 1, "worked_ms": 600 }));
    let lost = json!({ "times": 1, "waited_ms": 7_000 });
    assert_eq!(read(&h, "dfp_1")["unmatched"], lost, "reason: lost");
}

/// Two hundred tasks that walked to 回頭看: how long the read takes (做法 r3: 50 ms, a release
/// build).
#[test]
#[ignore = "measured by hand: cargo test --release"]
fn the_cells_of_200_tasks_are_timed() {
    let h = here();
    for t in 0..200 {
        let item = h.another(&format!("T{t}"), &[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", &format!("c{t}"))));
        ok(h.seat(A, &file(&item, "done", DONE_TEXT, &format!("d{t}"))));
        for s in [B, C] {
            ok(h.seat(s, &file(&item, "review", "fine", &format!("r{t}"))));
        }
        assert_eq!(h.cell(&item).as_deref(), Some(LOOKBACK));
        for (n, kind) in ["work", "wait"].into_iter().enumerate() {
            span(&h, &format!("s{t}-{n}"), &item, (CODE, kind), Some(9));
        }
    }
    let begun = std::time::Instant::now();
    let v = read(&h, "dfp_1");
    let ms = begun.elapsed().as_millis();
    let n = &v["rulebooks"][0]["tasks"];
    println!("cells of {n} tasks: {ms} ms");
    assert!(ms < 50, "reason: slow {ms} ms");
}
