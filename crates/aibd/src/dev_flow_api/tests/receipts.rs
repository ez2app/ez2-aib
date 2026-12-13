//! FLOW 2.4.6 (做法 r9 §2, §3): a cell its tester works that asks for a receipt: the writer asks for
//! it, the person's fingerprint is waited for, and the tester names it.

use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_custom::{again_answer, edit_answer, EDIT, RECEIPT_AGAIN};
use crate::dev_flow_now::DO_RECEIPT;
use crate::dev_flow_receipt::{done_head, keep, Read, PASSES};
use crate::receipt_run as rr;
use aib_store::flow::receipts::{ReceiptRow, REFUSED};

const LATER: &str = "2026-12-11T10:00:00.000Z";
const LAST: &str = "2026-12-11T11:00:00.000Z";

/// The person's cell `name`, given to the tester, asking for `proof`; from here on there is a
/// runner whose receipts pass.
fn given(h: &Here, id: &str, name: &str, proof: &str, key: &str) -> Said {
    PASSES.with(|p| p.set(true));
    edited(h, id, 1, name, proof, key)
}

fn edited(h: &Here, id: &str, base: i64, name: &str, proof: &str, key: &str) -> Said {
    let b = json!({
        "type": EDIT,
        "cell": id,
        "base_version": base,
        "body": { "name": name, "todo": OWN_TODO, "worker": "tester", "proof": proof },
        "idem_key": key,
    });
    edit_answer(&h.db, &h.store, PAGE, &b, AT)
}

/// Two tasks `A` writes and `C` tests, the first handed in and in the cell that asks for `proof`.
fn asked_for(h: &Here, proof: &str) -> Vec<String> {
    let id = h.own("try it", &[]);
    ok(given(h, &id, "try it", proof, "give"));
    let t: Vec<String> = ["Fruit", "Nuts"]
        .iter()
        .flat_map(|m| h.minor(m, &[A]).1)
        .collect();
    h.quiet_book(&h.project(), GENERAL);
    ok(h.page(&rb_edit(1, &with_own(h.cells(), REVIEW, BACK, &id), "book")));
    for item in &t {
        h.tester(item, C);
    }
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), BACK, "precondition");
    t
}

/// What aibd read in a full receipt of `failed` tests red and `bit` of `knives` caught.
fn read_of(failed: u64, knives: u64, bit: u64) -> Read {
    Read {
        result: true,
        green: failed == 0 && bit == knives,
        passed: 900,
        failed,
        skipped: 7,
        knives,
        bit,
        host: "mini".to_owned(),
        os: "mac".to_owned(),
        out_sha: "ab".to_owned(),
        ..Read::default()
    }
}

/// The run `run` of `A` at `head` is `state` at `at`, and the seats' calls are looked at.
fn told_at(h: &Here, head: &str, run: &str, state: &str, read: Option<&Read>, at: &str) {
    let row = ReceiptRow {
        id: String::new(),
        seat: A.to_owned(),
        head: head.to_owned(),
        run: run.to_owned(),
        state: state.to_owned(),
        why: None,
        read: read.map(|r| serde_json::to_string(r).expect("json")),
        at: at.to_owned(),
    };
    let new = h.steps.receipt(row);
    assert!(new.expect("keep"), "precondition: kept");
}

fn head_of(h: &Here, item: &str) -> String {
    let of = done_head(&h.db, item).expect("read");
    of.expect("reason: no_head").head
}

/// [`told_at`] of the head `item` was handed in at.
fn told(h: &Here, item: &str, run: &str, state: &str, read: Option<&Read>) {
    told_at(h, &head_of(h, item), run, state, read, AT);
}

/// The runner did not take what `A` asked for of `item`, for `why`.
fn refused_at(h: &Here, item: &str, run: &str, why: &str, at: &str) {
    let row = ReceiptRow {
        id: String::new(),
        seat: A.to_owned(),
        head: head_of(h, item),
        run: run.to_owned(),
        state: REFUSED.to_owned(),
        why: Some(why.to_owned()),
        read: None,
        at: at.to_owned(),
    };
    let new = h.steps.receipt(row);
    assert!(new.expect("keep"), "precondition: kept");
}

/// `C` says `how` of the cell, naming `run`.
fn says(h: &Here, item: &str, how: &str, run: Option<&str>, key: &str) -> Said {
    let mut b = json!({
        "type": crate::dev_flow_custom::CELL_REPORT,
        "item": item,
        "step": h.last(item).id,
        "result": how,
        "said": OWN_SAID,
        "idem_key": key,
    });
    if let Some(run) = run {
        b["run"] = json!(run);
    }
    let (db, steps) = (&h.db, Some(&*h.steps));
    let s = crate::dev_flow_custom::report_answer(db, &h.store, steps, C, &b, AT);
    looked(&h.steps, Some(C), &b, s)
}

/// The person presses 「再要一次」.
fn again(h: &Here, item: &str, key: &str) -> Said {
    let b = json!({
        "type": RECEIPT_AGAIN,
        "item": item,
        "step": h.last(item).id,
        "idem_key": key,
    });
    let s = again_answer(&h.db, PAGE, &b, AT);
    looked(&h.steps, None, &b, s)
}

/// How many letters asked `A` for a receipt.
fn letters(h: &Here) -> usize {
    let sent = h.notes.sent.lock().expect("sent");
    let to = sent.iter().filter(|(_, t, _)| t.contains("seat_receipt"));
    assert!(to.clone().all(|(s, _, _)| s == A), "reason: asked_another");
    to.count()
}

fn rows(h: &Here, kind: &str) -> usize {
    let p = h.project();
    let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, &p));
    let all = v["waiting"].as_array().expect("reason: no_list").clone();
    all.iter().filter(|r| r["kind"] == kind).count()
}

fn act_of(h: &Here, seat: &str) -> String {
    text_or_empty(&h.now(seat)["do"])
}

/// What the tester reads of the receipt: the stand, and why.
fn stand(h: &Here, item: &str) -> (String, String) {
    let v = ok(h.read_own(C, item))["receipt"].clone();
    (text_or_empty(&v["stand"]), text_or_empty(&v["why"]))
}

fn at(stand: &str, why: &str) -> (String, String) {
    (stand.to_owned(), why.to_owned())
}

// TRR1 (做法 r9 §2, §3) the writer is called to ask for a receipt of the head it handed in, begins
// nothing new meanwhile, and the tester is called once there is one; its report names it, and what
// AIB read in it is kept with the report
#[test]
fn the_writer_asks_and_the_tester_names_it() {
    let h = here();
    let t = asked_for(&h, "suite");
    let item = &t[0];
    let now = h.now(A);
    assert_eq!(now["do"], DO_RECEIPT, "reason: not_asked {now}");
    let words = text_or_empty(&now["words"]);
    assert!(words.contains(&head_of(&h, item)), "reason: {words}");
    // the answer to its own done says so, so no letter says it again
    let mut said = json!({});
    h.steps
        .after_act(TICKET_FILE, Some(A), StatusCode::OK, &mut said);
    assert_eq!(said["now"]["do"], DO_RECEIPT, "reason: not_in_the_answer");
    assert_eq!(letters(&h), 0, "reason: told_twice");
    assert_eq!(act_of(&h, C), "", "reason: tested_with_none");
    let claim = h.seat(A, &file(&t[1], "claim", "mine", "c2"));
    assert_eq!(code(&claim).1, "previous_in_test");
    told(&h, item, "r1", rr::WAITING_OWNER, None);
    assert_eq!(h.now(A)["why"], "receipt_owner");
    assert_eq!(rows(&h, "receipt_owner"), 1, "reason: not_the_persons");
    told(&h, item, "r1", rr::RUNNING, None);
    assert_eq!(h.now(A)["waits"], "receipt");
    assert_eq!(rows(&h, "receipt_owner"), 0);
    let none = |how: &str, key: &str| code(&says(&h, item, how, None, key)).1;
    assert_eq!(none("ok", "s1"), "receipt_needed");
    assert_eq!(none("not_ok", "s2"), "receipt_no_verdict");
    told(&h, item, "r1", rr::DONE, Some(&read_of(0, 0, 0)));
    assert_eq!(act_of(&h, C), DO_REPORT, "reason: tester_not_called");
    assert_eq!(h.now(A)["waits"], "tester");
    assert_eq!(letters(&h), 0, "reason: asked_twice");
    let other = says(&h, item, "ok", Some("r9"), "s3");
    assert_eq!(code(&other).1, "receipt_not_of_this_work");
    let got = ok(says(&h, item, "ok", Some("r1"), "s4"));
    assert_eq!(h.at(item), REVIEW);
    let kept = h.db.report_run(&text(&got["report"]["id"])).expect("read");
    let kept = kept.expect("reason: receipt_not_kept");
    let of = [&kept.run, &kept.host, &kept.os].map(String::as_str);
    assert_eq!(of, ["r1", "mini", "mac"]);
    assert_eq!([kept.passed, kept.skipped], [900, 7]);
    // §6: of the five results, the one with a receipt AIB read; an AI's word alone is `said`
    let all = h.db.cell_results(item, GENERAL).expect("read");
    assert_eq!(all[0].came.as_str(), "receipt", "reason: said_only");
    let cells = crate::dev_flow_cells::cells_answer(true, Ok(h.db.clone()), &h.project());
    let cells = ok(cells)["rulebooks"][0]["cells"].clone();
    let cells = cells.as_array().expect("reason: no_cells").clone();
    let row = cells.into_iter().find(|c| c["key"] == BACK);
    let row = row.expect("reason: no_cell");
    assert_eq!([&row["passed"], &row["said"]], [&json!(1), &Value::Null]);
}

// TRR2 (§3) a red one takes no ok and shows a not ok, and the writer hands in again
#[test]
fn a_red_receipt_is_a_not_ok() {
    let h = here();
    let t = asked_for(&h, "suite");
    let item = &t[0];
    told(&h, item, "r1", rr::RED, Some(&read_of(2, 0, 0)));
    assert_eq!(act_of(&h, C), DO_REPORT, "reason: tester_not_called");
    let fine = says(&h, item, "ok", Some("r1"), "s1");
    assert_eq!(code(&fine).1, "receipt_red");
    assert_eq!(h.reports(item), 0, "reason: kept");
    ok(says(&h, item, "not_ok", Some("r1"), "s2"));
    assert_eq!(act_of(&h, A), DO_DONE);
}

// TRR3 (§2, §3) knives asked for: a green one with none sent is asked for once more, then the
// person's; one with a knife not caught fails, and one with each caught passes
#[test]
fn knives_asked_for_are_sent_and_caught() {
    let h = here();
    let t = asked_for(&h, "knives");
    let item = &t[0];
    let bare = read_of(0, 0, 0);
    told(&h, item, "r1", rr::DONE, Some(&bare));
    assert_eq!(act_of(&h, A), DO_RECEIPT, "reason: not_asked_again");
    told(&h, item, "r2", rr::DONE, Some(&bare));
    assert_eq!(stand(&h, item), at("person", "no_knives"));
    assert_eq!(h.now(A)["why"], "receipt");
    let fine = says(&h, item, "ok", Some("r2"), "s1");
    assert_eq!(code(&fine).1, "receipt_not_enough");
    told(&h, item, "r3", rr::RED, Some(&read_of(0, 3, 2)));
    assert_eq!(stand(&h, item), at("ready", ""));
    let fine = says(&h, item, "ok", Some("r3"), "s2");
    assert_eq!(code(&fine).1, "receipt_red", "reason: a_knife_not_caught");
    told(&h, item, "r4", rr::DONE, Some(&read_of(0, 3, 3)));
    ok(says(&h, item, "ok", Some("r4"), "s3"));
    assert_eq!(h.at(item), REVIEW);
}

// TRR4 (§3) one lost is asked for once more by itself, and then the person says so: one press is
// one asking, however often it is sent, and it is taken only while it is waited for
#[test]
fn a_receipt_lost_twice_is_the_persons_to_ask_for() {
    let h = here();
    let t = asked_for(&h, "suite");
    let item = &t[0];
    assert_eq!(code(&again(&h, item, "a0")).1, "receipt_not_waited");
    // the first is asked for in the answer to its own done, each after it by letter
    for (n, run) in ["r1", "r2"].iter().enumerate() {
        assert_eq!(letters(&h), n, "reason: no_letter {run}");
        assert_eq!(act_of(&h, A), DO_RECEIPT, "reason: not_asked {run}");
        told(&h, item, run, rr::RUNNING, None);
        told(&h, item, run, rr::LOST, None);
    }
    assert_eq!(rows(&h, "receipt"), 1, "reason: not_the_persons");
    assert_eq!(stand(&h, item), at("person", "lost"));
    let said = ok(again(&h, item, "a1"));
    let same = ok(again(&h, item, "a1"));
    assert_eq!(same, said, "reason: not_the_same_answer");
    assert_eq!(act_of(&h, A), DO_RECEIPT, "reason: not_asked");
    assert_eq!(letters(&h), 2, "reason: no_letter");
    assert_eq!(rows(&h, "receipt"), 0);
    let twice = code(&again(&h, item, "a2")).1;
    assert_eq!(twice, "receipt_not_waited", "reason: pressed_twice");
    // a reason of the machine is the person's at once
    refused_at(&h, item, "r3", "disk_low", AT);
    assert_eq!(stand(&h, item), at("person", "disk_low"));
    // asked again, and refused for the same reason: one refused leaves its number to the next
    ok(again(&h, item, "a3"));
    assert_eq!(act_of(&h, A), DO_RECEIPT);
    refused_at(&h, item, "r3", "disk_low", AT);
    assert_eq!(stand(&h, item), at("person", "disk_low"), "reason: unsaid");
    assert_eq!(rows(&h, "receipt"), 1, "reason: nobody_is_waited_for");
}

// TRR10 (aeb5c on f50593369 M3) a page hears that the task waits for the person now, and for a
// receipt that came: the task and its project, once each, nothing of the run
#[test]
fn a_page_hears_what_became_of_a_receipt() {
    let h = here();
    let t = asked_for(&h, "suite");
    let heard = || -> Vec<Value> {
        let all = h.store.events_after(0, 10_000).expect("events");
        all.into_iter()
            .filter(|e| e.event_type == aib_core::flowrec::event::RECEIPT_CHANGED)
            .map(|e| e.payload)
            .collect()
    };
    assert!(heard().is_empty(), "precondition");
    refused_at(&h, &t[0], "r1", "disk_low", AT);
    let project = h.db.item(&t[0]).expect("read").expect("item").project;
    let want = json!({ "item": t[0], "project_id": project });
    assert_eq!(heard(), [want]);
    told(&h, &t[0], "r1", rr::WAITING_OWNER, None);
    assert_eq!(heard().len(), 2);
}

// TRR5 (§3) the writer's head is not the done's any more: it hands in again, with the same head
// too, and what was refused before that done holds nothing. Another seat named to write it hands
// it in again as well
#[test]
fn a_head_nobody_can_ask_for_is_handed_in_again() {
    let h = here();
    let t = asked_for(&h, "suite");
    let item = &t[0];
    refused_at(&h, item, "r1", "head_not_seat_head", AT);
    assert_eq!(act_of(&h, A), DO_DONE, "reason: not_called");
    let step = h.last(item).id;
    let mut f = h.fresh_as(TICKET_ID_PREFIX);
    f.now = LATER.to_owned();
    let b = file(item, "done", DONE_TEXT, "d2");
    let s = seat_answer(&h.cx(true), A, &b, f);
    ok(looked(&h.steps, Some(A), &b, s));
    assert_eq!(h.at(item), BACK);
    assert_ne!(h.last(item).id, step, "reason: not_a_new_step");
    assert_eq!(act_of(&h, A), DO_RECEIPT, "reason: the_old_refusal");
    // one that passes counts whenever it ran
    told(&h, item, "r0", rr::DONE, Some(&read_of(0, 0, 0)));
    assert_eq!(stand(&h, item), at("ready", ""));
    let h = here();
    let t = asked_for(&h, "suite");
    ok(h.page(&assign(&t[0], "write", D, "w2")));
    assert_eq!(act_of(&h, D), DO_DONE, "reason: nobody_can_ask");
    // one that passed before another seat was named is good still
    let h = here();
    let t = asked_for(&h, "suite");
    told(&h, &t[0], "r1", rr::DONE, Some(&read_of(0, 0, 0)));
    ok(h.page(&assign(&t[0], "write", D, "w3")));
    assert_eq!(stand(&h, &t[0]), at("ready", ""), "reason: asked_twice");
}

// TRR6 (§3) two of the writer's under way, of other heads: it is asked once one of them ended
#[test]
fn it_is_asked_for_when_there_is_room_for_a_run() {
    let h = here();
    let t = asked_for(&h, "suite");
    let item = &t[0];
    for (head, run) in [(HEAD_2, "o1"), ("4", "o2")] {
        told_at(&h, head, run, rr::RUNNING, None, AT);
    }
    assert_eq!(stand(&h, item), at("full", ""));
    assert_eq!(h.now(A)["waits"], "receipt");
    told_at(&h, "4", "o2", rr::DONE, Some(&read_of(0, 0, 0)), LAST);
    assert_eq!(act_of(&h, A), DO_RECEIPT, "reason: not_asked");
    let ran = says(&h, item, "ok", Some("o2"), "s1");
    assert_eq!(code(&ran).1, "receipt_not_of_this_work");
}

// TRR7 (§1, §2) a cell is the tester's after 交完成單 only, looked at when the rulebook and when the
// cell is edited; a receipt is asked for of a tester's cell alone, and by a word there is
#[test]
fn a_testers_cell_comes_after_the_hand_in() {
    let h = here();
    h.project();
    let id = h.own("try it", &[]);
    let cells = with_own(h.cells(), CODE, FRONT, &id);
    ok(h.page(&rb_edit(h.latest(), &cells, "book")));
    let moved = given(&h, &id, "try it", "none", "g1");
    assert_eq!(code(&moved).1, "tester_before_done", "reason: cell_edited");
    let other = h.own("try that", &[]);
    ok(given(&h, &other, "try that", "knives", "g2"));
    let cells = with_own(h.cells(), CODE, "own_2", &other);
    let mut b = rb_edit(h.latest(), &cells, "b2");
    b["dry_run"] = json!(true);
    let put = code(&h.page(&b)).1;
    assert_eq!(put, "tester_before_done", "reason: book_edited");
    let body = |worker: &str, proof: &str| {
        let b = json!({ "name": "x", "todo": "y", "worker": worker, "proof": proof });
        let got = crate::dev_flow_custom::check_body(&b);
        got.err().map(|r| r.code.to_owned()).unwrap_or_default()
    };
    assert_eq!(body("writer", "suite"), "proof_needs_tester");
    assert_eq!(body("tester", "windows"), "proof");
    assert_eq!(body("me", "none"), "worker");
    assert_eq!(body("tester", "knives"), "");
    assert_eq!(body("tester", "heard"), "");
    assert_eq!(body("tester", "heard_knives"), "");
    assert_eq!(body("writer", "heard"), "proof_needs_tester");
}

// TRR9 (18992 on f50593369 M1) with the runner there is, no receipt would be enough: a cell that
// asks for one comes into no rulebook, and in one it may not come to ask; a task in one kept from
// when there was a better runner waits for the person, and nobody is asked for what cannot come
#[test]
fn no_cell_asks_for_a_receipt_that_cannot_be_had() {
    let h = here();
    let t = asked_for(&h, "suite");
    let asked = letters(&h);
    PASSES.with(|p| p.set(false));
    h.steps.desk().everyone();
    assert_eq!(stand(&h, &t[0]), at("person", "receipt_not_joined"));
    assert_eq!(rows(&h, "receipt"), 1, "reason: not_the_persons");
    assert_eq!(letters(&h), asked, "reason: asked_for_it");
    let once_more = code(&again(&h, &t[0], "a1")).1;
    assert_eq!(once_more, "receipt_not_joined", "reason: asked_once_more");
    let no = "custom_receipt_not_joined";
    let cell = h.db.custom_latest().expect("read")[0].cell.clone();
    let knives = edited(&h, &cell, 2, "try it", "knives", "e1");
    assert_eq!(code(&knives).1, no, "reason: cell_edited");
    ok(edited(&h, &cell, 2, "try it", "none", "e2"));
    let other = h.own("try that", &[]);
    let alone = edited(&h, &other, 1, "try that", "suite", "e3");
    assert_eq!(code(&alone).1, no, "reason: in_no_rulebook");
    // one kept from when there was such a runner
    ok(given(&h, &other, "try that", "suite", "e4"));
    PASSES.with(|p| p.set(false));
    let cells = with_own(h.cells(), REVIEW, "own_2", &other);
    let put = h.page(&rb_edit(h.latest(), &cells, "b9"));
    assert_eq!(code(&put).1, no, "reason: book_edited");
}

// TRR8 (§3) only what is of a seat that writes a task of the flow is kept
#[test]
fn receipts_of_a_seat_outside_the_flow_are_not_kept() {
    let h = here();
    let t = asked_for(&h, "suite");
    let mut row = ReceiptRow {
        id: String::new(),
        seat: C.to_owned(),
        head: head_of(&h, &t[0]),
        run: "c1".to_owned(),
        state: rr::RUNNING.to_owned(),
        why: None,
        read: None,
        at: AT.to_owned(),
    };
    assert!(!keep(&h.db, row.clone()).expect("keep"), "reason: kept");
    row.seat = A.to_owned();
    assert!(keep(&h.db, row).expect("keep"));
}
