//! FLOW 2.1.5 §3: a cell whose tester's `ok` is taken only once AIB heard its tests green there.

use super::*;
use crate::dev_flow_custom::{edit_answer, item_heard, report_answer, CELL_REPORT, EDIT};
use crate::dev_flow_testers::testers_answer;
use crate::dev_flow_tickets::Ran;

const TEST: &str = "cargo test -p basket";
const KNIVES: &str = "bash crates/basket/knives/knives-basket.sh";
const SECOND: &str = "own_2";
const LATER: &str = "2026-12-11T10:00:00.000Z";
const LAST: &str = "2026-12-11T11:00:00.000Z";

/// The person's cell `name`, a tester's, whose `proof` is this.
fn cell(h: &Here, name: &str, proof: &str) -> String {
    let id = h.own(name, &[]);
    let b = json!({
        "type": EDIT,
        "cell": id,
        "base_version": 1,
        "body": { "name": name, "todo": OWN_TODO, "worker": "tester", "proof": proof },
        "idem_key": format!("g-{}", name.replace(' ', "-")),
    });
    ok(edit_answer(&h.db, &h.store, PAGE, &b, AT));
    id
}

/// A project whose tasks go through a tester's cell of each of `proofs` before 審成果, and a task
/// of `A` in it, not claimed yet.
fn book(h: &Here, proofs: &[&str]) -> String {
    let item = h.minor("Fruit", &[A]).1.remove(0);
    h.quiet_book(&h.project(), GENERAL);
    let mut cells = h.cells();
    for (n, proof) in proofs.iter().enumerate() {
        let id = cell(h, &format!("try {n}"), proof);
        cells = with_own(cells, REVIEW, [BACK, SECOND][n], &id);
    }
    ok(h.page(&rb_edit(1, &cells, "book")));
    item
}

/// [`book`], `C` its tester, handed in: it stands in the first of the cells.
fn in_cell(h: &Here, proofs: &[&str]) -> String {
    let item = book(h, proofs);
    h.tester(&item, C);
    h.plan_passed(A, &item, "1");
    h.hand_in(A, &item, "d1");
    assert_eq!(h.at(&item), BACK, "precondition");
    item
}

fn ran(h: &Here, runs: Vec<Ran>) {
    *h.repo.runs.lock().expect("runs") = runs;
}

/// `C` says `how` at `now`.
fn says(h: &Here, item: &str, how: &str, now: &str, key: &str) -> Said {
    let b = json!({
        "type": CELL_REPORT,
        "item": item,
        "step": h.last(item).id,
        "result": how,
        "said": OWN_SAID,
        "idem_key": key,
    });
    let s = report_answer(&h.db, &h.store, Some(&*h.steps), C, &b, now);
    looked(&h.steps, Some(C), &b, s)
}

fn green(command: &str) -> Ran {
    Ran::new(command, false)
}

// HRD1 an ok is not taken while a test of it is red, goes on, or was not heard, or with none
// green; the 409 names the command, and the task stays. The same command green, it is
#[test]
fn an_ok_is_taken_once_every_test_heard_is_green() {
    let h = here();
    let item = in_cell(&h, &["heard"]);
    let going = Ran {
        failed: None,
        running: true,
        ..green(TEST)
    };
    let lost = Ran {
        failed: None,
        unheard: Some("cut".to_owned()),
        ..green(TEST)
    };
    let none = Ran {
        none_ran: true,
        ..green(TEST)
    };
    let quick = || green("cargo test -p basket count");
    let piped = "cargo test -p basket | tail -3";
    for (n, (runs, want, list, command)) in [
        (
            vec![quick(), Ran::new(TEST, true)],
            "tests_red",
            "red",
            TEST,
        ),
        (vec![quick(), going], "tests_running", "running", TEST),
        (vec![quick(), lost], "tests_unheard", "too_long", TEST),
        (vec![green(piped)], "tests_not_heard", "unclear", piped),
        (vec![none], "tests_not_heard", "", ""),
        (Vec::new(), "tests_not_heard", "", ""),
        (vec![green("cargo build")], "tests_not_heard", "", ""),
    ]
    .into_iter()
    .enumerate()
    {
        ran(&h, runs);
        match says(&h, &item, "ok", AT, &format!("r{n}")) {
            Ok((StatusCode::CONFLICT, v)) => {
                assert_eq!(v["code"], want, "reason: another_code {n}");
                let named = list.is_empty() || v[list] == json!([command]);
                assert!(named, "reason: command_not_named {n} {v}");
            }
            other => panic!("reason: ok_taken {n} {:?}", code(&other)),
        }
    }
    assert_eq!(h.at(&item), BACK, "reason: moved_on");
    assert_eq!(h.reports(&item), 0, "reason: a_refused_report_kept");
    ran(&h, vec![Ran::new(TEST, true), green(TEST)]);
    ok(says(&h, &item, "ok", AT, "last"));
    assert_eq!(h.at(&item), REVIEW);
}

// HRD2 (R18, the other side) a not_ok needs nothing heard, and a cell that asks for nothing takes
// an ok as before
#[test]
fn a_not_ok_and_a_cell_that_asks_for_nothing_are_taken_as_before() {
    let h = here();
    let item = in_cell(&h, &["none", "heard"]);
    ran(&h, Vec::new());
    ok(says(&h, &item, "ok", AT, "r1"));
    assert_eq!(h.at(&item), SECOND, "reason: asked_of_every_cell");
    ok(says(&h, &item, "not_ok", AT, "r2"));
}

// HRD3 only what the tester ran since the task came into this very cell: the one before it, and
// another seat's, are not asked about, so one run passes one cell only (afb95 r3 N2)
#[test]
fn only_the_runs_of_this_cell_count() {
    let h = here();
    let item = in_cell(&h, &["heard", "heard"]);
    ok(says(&h, &item, "ok", LATER, "r1"));
    assert_eq!(h.last(&item).at, LATER, "precondition");
    h.repo.runs_of.lock().expect("runs of").clear();
    ok(says(&h, &item, "ok", LAST, "r2"));
    let asked = h.repo.runs_of.lock().expect("runs of").clone();
    let want = (C.to_owned(), LATER.to_owned(), LAST.to_owned());
    assert_eq!(asked.first(), Some(&want), "reason: another_window");
}

// HRD4 a cell that asks for knives too: a test alone is not enough, nor a knife script alone
#[test]
fn a_knives_cell_needs_a_test_and_a_knife_script() {
    let h = here();
    let item = in_cell(&h, &["heard_knives"]);
    let said = |runs: Vec<Ran>, key: &str| {
        ran(&h, runs);
        code(&says(&h, &item, "ok", AT, key)).1
    };
    let no = said(vec![green(TEST)], "r1");
    assert_eq!(no, "knives_not_heard", "reason: passed_without_knives");
    assert_eq!(said(vec![green(KNIVES)], "r2"), "tests_not_heard");
    let red = vec![green(TEST), Ran::new(KNIVES, true)];
    assert_eq!(said(red, "r3"), "tests_red", "reason: red_knives_passed");
    assert_eq!(said(vec![green(TEST), green(KNIVES)], "r4"), "");
    assert_eq!(h.at(&item), REVIEW);
}

/// The person sets the run `run` aside.
fn aside(h: &Here, item: &str, run: &str) {
    let b = json!({
        "type": crate::dev_flow_run_aside::PUT_ASIDE,
        "item": item,
        "run": run,
        "why": "a typo",
        "idem_key": format!("a-{run}"),
    });
    ok(crate::dev_flow_run_aside::answer(
        &h.db,
        &h.store,
        Some(&h.steps),
        PAGE,
        &b,
        AT,
    ));
}

// HRD8 (做法 打錯的測試指令由人放行 §4) a run of the tester's the person set aside is not counted
// here either, and a knife script set aside is none that was heard green
#[test]
fn a_run_set_aside_is_not_counted_in_the_testers_cell() {
    let h = here();
    let item = in_cell(&h, &["heard_knives"]);
    let of = |command: &str, run: &str, failed: bool| Ran {
        same: Some(format!("k:{command}")),
        run: Some(run.to_owned()),
        ..Ran::new(command, failed)
    };
    let typo = of("cargo test -p baskett", "t1", true);
    let mut runs = vec![typo, of(TEST, "t2", false), of(KNIVES, "t3", true)];
    ran(&h, runs.clone());
    let said = |key: &str| code(&says(&h, &item, "ok", AT, key)).1;
    assert_eq!(said("r1"), "tests_red", "precondition");
    aside(&h, &item, "t1");
    assert_eq!(said("r2"), "tests_red", "reason: more_than_one_set_aside");
    aside(&h, &item, "t3");
    assert_eq!(said("r3"), "knives_not_heard", "reason: aside_is_green");
    let page = ok(item_heard(&h.db, Some(&*h.steps), &item, AT))["in_cell"].clone();
    assert_eq!(page["heard"]["short"], "knives_not_heard");
    assert_eq!(page["heard"]["runs"][0]["run"], "t1", "reason: red_gone");
    assert_eq!(page["runs_aside"][0]["why"], "a typo");
    runs.push(of(KNIVES, "t4", false));
    ran(&h, runs);
    assert_eq!(said("r4"), "");
}

// HRD5 (R25) commands that cannot be read are not taken for none red; a receipt is not this
// cell's
#[test]
fn what_cannot_be_read_passes_nothing() {
    let h = here();
    let item = in_cell(&h, &["heard"]);
    *h.repo.runs_unread.lock().expect("unread") = true;
    let unread = says(&h, &item, "ok", AT, "r1");
    assert_eq!(code(&unread).1, "cannot_check", "reason: unread_passed");
    let why = unread.map(|(_, v)| v["why"].clone()).unwrap_or_default();
    assert_eq!(why, "runs_key_missing", "reason: why_unsaid");
    let seen = || ok(item_heard(&h.db, Some(&*h.steps), &item, AT))["in_cell"]["heard"].clone();
    assert_eq!(seen()["runs"], Value::Null, "reason: unread_as_none");
    *h.repo.runs_unread.lock().expect("unread") = false;
    let mut b = json!({
        "type": CELL_REPORT,
        "item": item,
        "step": h.last(&item).id,
        "result": "ok",
        "said": OWN_SAID,
        "run": "r_1",
        "idem_key": "r2",
    });
    let named = report_answer(&h.db, &h.store, Some(&*h.steps), C, &b, AT);
    assert_eq!(code(&named).1, "receipt_not_wanted");
    b["idem_key"] = json!("r3");
    if let Some(b) = b.as_object_mut() {
        b.remove("run");
    }
    ok(report_answer(&h.db, &h.store, Some(&*h.steps), C, &b, AT));
}

/// A seat of the brand `provider`.
fn of_brand(h: &Here, id: &str, provider: &str) {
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
        provider: provider.to_owned(),
        role: None,
        cwd: "/w".to_owned(),
        model: None,
        model_pinned: false,
        resume_id: None,
        project_uid: None,
        persona_uid: None,
        brain_route: None,
        updated_at: AT.to_owned(),
        mode: Some("work".to_owned()),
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
    let got = h
        .store
        .create_seat_with_meta(seat, meta, event, None, 201, json!({}));
    assert!(got.is_ok(), "precondition: seat");
}

// HRD6 a seat AIB hears no command of is not named to test such a cell, and its row says why; a
// cell that asks for nothing takes it
#[test]
fn a_seat_aib_does_not_hear_is_not_named_for_it() {
    for (proof, no) in [("heard", true), ("none", false)] {
        let h = here();
        let item = book(&h, &[proof]);
        for (id, brand) in [
            ("seat_g", "other"),
            ("seat_x", "codex"),
            ("seat_l", "claude"),
        ] {
            of_brand(&h, id, brand);
        }
        let v = ok(testers_answer(true, Ok(h.db.clone()), &h.store, &item));
        assert_eq!(v["tasks"][0]["heard"], no, "reason: task_unsaid");
        let seats = v["seats"].as_array().expect("reason: no_seats");
        let unheard = |id: &str| {
            let s = seats.iter().find(|s| s["seat"] == id);
            s.expect("reason: not_listed")["unheard"].clone()
        };
        assert_eq!(unheard("seat_g"), no, "reason: row {proof}");
        assert_eq!(unheard("seat_x"), false);
        assert_eq!(unheard("seat_l"), false);
        let named = h.page(&assign(&item, "tester", "seat_g", "t1"));
        // with nothing to hear it still has no tool to report with
        let want = if no {
            "tester_not_heard"
        } else {
            "no_flow_tool"
        };
        assert_eq!(code(&named).1, want, "reason: named {proof}");
        ok(h.page(&assign(&item, "tester", "seat_x", "t2")));
        // taken off again whatever the brand
        h.tester(&item, "seat_g");
        let mut off = assign(&item, "tester", "seat_g", "t3");
        off["cancel"] = json!(true);
        ok(h.page(&off));
    }
}

// HRD7 the tester is told what AIB looks at, and it and the person see what was heard so far; the
// cell that was passed says it was heard, and is no receipt
#[test]
fn what_was_heard_is_shown() {
    let h = here();
    let item = in_cell(&h, &["heard", "none"]);
    let told = h.last(&item).prompt;
    let says_it = told.contains("這一格 AIB 會自己查") && !told.contains("NOT-FALLEN");
    assert!(says_it, "reason: not_told {told}");
    ran(&h, vec![Ran::new(TEST, true), green(TEST)]);
    let page = ok(item_heard(&h.db, Some(&*h.steps), &item, AT));
    let want = json!({
        "knives": false,
        "runs": [{ "command": TEST, "result": "green" }],
        "more": 0,
        "short": null,
    });
    assert_eq!(page["in_cell"]["heard"], want, "reason: page");
    assert_eq!(page["in_cell"]["receipt"], Value::Null);
    assert_eq!(ok(h.read_own(C, &item))["heard"], want, "reason: tester");
    ok(says(&h, &item, "ok", AT, "r1"));
    assert!(!h.last(&item).prompt.contains("AIB 會自己查"));
    ok(says(&h, &item, "ok", AT, "r2"));
    let page = ok(item_heard(&h.db, Some(&*h.steps), &item, AT));
    let came = |n: usize| json!([page["results"][n]["result"], page["results"][n]["heard"]]);
    assert_eq!(came(0), json!(["said", { "knives": false }]));
    assert_eq!(came(1), json!(["said", null]), "reason: heard_of_none");
}
