//! FLOW 3.3.4 (做法 r1 to r5): what each seat took, on the card, from what the real acts wrote.

use super::*;
use crate::dev_flow_card::card_answer;
use crate::dev_flow_usage::{keep, told, Ended};
use crate::sessions::now_rfc3339;
use aib_core::flowrec::event::ROUND_ENDED;

type Turn = Option<String>;

fn usage(h: &Here, item: &str, turn_of: &dyn Fn(&str) -> Turn) -> Value {
    let got = card_answer(true, Ok(h.db.clone()), &h.store, item, turn_of);
    ok(got)["usage"].clone()
}

fn still(h: &Here, item: &str) -> Value {
    usage(h, item, &|_| None)
}

/// `at` milliseconds after the hands' first time, as it is written.
fn after(at: i64) -> String {
    aib_core::flowrec::utc_ms(T0 + at).expect("reason: no_time")
}

/// `seat`'s turn between two times after the first, with `output` written and 1 read; none: its
/// program said no count.
fn turn(h: &Here, seat: &str, (from, to): (i64, i64), output: Option<i64>) {
    let mut line = json!({ "type": "result", "session_id": "c1" });
    if let Some(n) = output {
        line["usage"] = json!({ "output_tokens": n, "input_tokens": 1 });
    }
    let e = Ended {
        store: h.store.clone(),
        session: format!("s_{seat}"),
        seat: seat.to_owned(),
        start_at: after(from),
        end_at: after(to),
        told: told(seat, line.to_string().as_bytes(), false),
    };
    keep(&h.db, &e);
}

fn seat_of(v: &Value, seat: &str) -> Value {
    let all = v["seats"].as_array().expect("reason: no_seats");
    let one = all.iter().find(|s| s["seat"] == seat);
    one.expect("reason: no_such_seat").clone()
}

// DUS-7 the writer's turn is on the card with its numbers and times; a turn with no work of the
// flow is not; one told to have no count is said so, never as 0
#[test]
fn the_card_says_what_its_writer_took() {
    let (h, hands, _k) = here_timed();
    let item = h.item(&[A], &[B]);
    assert!(still(&h, &item).is_null(), "reason: a_part_with_nothing");
    turn(&h, A, (-9_000, -5_000), Some(7));
    assert!(still(&h, &item).is_null(), "reason: a_chat_counted");
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    turn(&h, A, (-1_000, 5_000), Some(100));
    let v = still(&h, &item);
    let a = seat_of(&v, A);
    assert_eq!((&a["role"], &a["output"]), (&json!("write"), &json!(100)));
    assert_eq!(a["fresh"], 1);
    assert_eq!(a["rounds"], 1);
    assert_eq!(a["no_helpers"], 1, "reason: helpers_not_said");
    assert!(a.get("n").is_none(), "reason: a_number_for_one_alone");
    assert!(a.get("running").is_none(), "reason: running_between_turns");
    assert_eq!(v["rounds"][0]["state"], "ended");
    assert_eq!(v["rounds"][0]["end_at"], after(5_000));
    hands.pass(9_000);
    turn(&h, A, (5_000, 9_000), None);
    let v = still(&h, &item);
    let a = seat_of(&v, A);
    assert_eq!((&a["rounds"], &a["unknown"]), (&json!(2), &json!(1)));
    assert_eq!(a["output"], 100);
    assert!(
        v["rounds"][1].get("output").is_none(),
        "reason: a_zero_for_none"
    );
    // a turn under way: on the card while it runs, kept nowhere
    let v = usage(&h, &item, &|s| (s == A).then(|| after(9_000)));
    let a = seat_of(&v, A);
    assert_eq!(a["running"], true, "reason: running_not_said");
    assert!(a.get("end_at").is_none(), "reason: an_end_while_it_runs");
    assert_eq!(v["rounds"][2]["state"], "running");
    assert_eq!(v["rounds"][2]["start_at"], after(9_000));
}

// DUS-9 the project's own line (用量): what its AIs' turns took, not known before a number is
// told and never 0; near its limit it is reminded once, and at it the next step waits
#[test]
fn a_projects_usage_line_counts_its_turns() {
    let (h, _hands, _k) = here_timed();
    let item = h.item(&[A], &[B]);
    let project = h.db.item(&item).unwrap().unwrap().project;
    let line = || crate::dev_flow_four::usage_line(&h.db, &project).unwrap();
    assert!(line()["used_milli"].is_null(), "reason: a_zero_for_none");
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    turn(&h, A, (-1_000, 5_000), None);
    assert!(line()["used_milli"].is_null(), "reason: a_zero_for_none");
    turn(&h, A, (5_000, 9_000), Some(99));
    let v = line();
    assert_eq!(v["used_milli"], 100, "reason: turns_not_counted");
    assert_eq!(v["more"], true, "reason: a_turn_with_no_number_unsaid");
    let waits = |kind: &str| {
        let all = h.db.waits_of(&project).unwrap();
        all.iter().filter(|w| w.wait.kind == kind).count()
    };
    assert_eq!(waits(aib_store::flow::WAIT_USAGE_80), 0);
    let rev = h.db.project(&project).unwrap().unwrap().rev;
    let key = aib_store::flow::ReqKey {
        who: "human:p".to_owned(),
        req_key: "b".to_owned(),
        body_sha: "b".to_owned(),
        at: after(9_000),
    };
    let set =
        h.db.set_budget(project.clone(), rev, Some(120), key, kept, |_| {
            String::new()
        });
    assert!(matches!(set, Ok(aib_store::flow::Wrote::New(_))));
    turn(&h, A, (9_000, 11_000), Some(1));
    turn(&h, A, (11_000, 12_000), Some(1));
    assert_eq!(
        waits(aib_store::flow::WAIT_USAGE_80),
        1,
        "reason: not_reminded_once"
    );
    assert_eq!(
        (&line()["past_80"], &line()["at_limit"]),
        (&json!(true), &json!(false))
    );
    turn(&h, A, (12_000, 13_000), Some(20));
    assert_eq!(line()["at_limit"], true);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    assert_eq!(
        waits(aib_store::flow::WAIT_USAGE_LIMIT),
        1,
        "reason: a_limit_that_holds_nothing"
    );
}

// DUS-8 (做法 r5) a reviewer has a line of its own: from its review when no turn of it was told,
// one time and no 0; with its turn's numbers once told. Called and in no turn: not running
#[test]
fn a_reviewer_has_a_line_of_its_own() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    assert_eq!(h.called("review"), [B], "precondition: not_called");
    assert!(still(&h, &item).is_null(), "reason: called_is_not_at_it");
    // a call is written at aibd's own time
    let v = usage(&h, &item, &|s| (s == B).then(now_rfc3339));
    let b = seat_of(&v, B);
    assert_eq!(b["running"], true, "reason: reviewing_not_said");
    assert_eq!(b["role"], "review");
    // in a turn that began before it was called: it is at something else
    let v = usage(&h, &item, &|s| (s == B).then(|| after(-1)));
    assert!(v.is_null(), "reason: not_called_yet");
    ok(h.seat(B, &fail(&item, "r1")));
    let v = still(&h, &item);
    let b = seat_of(&v, B);
    assert_eq!(b["start_at"], AT);
    for k in ["end_at", "worked_ms", "output", "running"] {
        assert!(b.get(k).is_none(), "reason: {k}_of_no_turn");
    }
    assert!(v.get("rounds").is_none());
    turn(&h, B, (-3_000, 2_000), Some(40));
    let b = seat_of(&still(&h, &item), B);
    assert_eq!(b["output"], 40, "reason: review_not_counted");
    assert_eq!(b["worked_ms"], 5_000);
}

// DUS-9 two of one brand and role have a number by who began first, and the one still at its
// first turn is in that order too; an item above adds its tasks up, those put aside too, a turn
// shared by two of them once
#[test]
fn an_item_above_adds_up_and_the_alike_are_told_apart() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "u2")));
    for (i, (item, seat)) in [(&pear, B), (&plum, B), (&pear, C)].iter().enumerate() {
        let key = format!("r{i}");
        ok(h.page(&assign(item, "review", seat, &key)));
    }
    for (item, w, n) in [(&pear, A, "1"), (&plum, D, "2")] {
        let key = |k: &str| format!("{k}{n}");
        ok(h.page(&assign(item, "write", w, &key("w"))));
        ok(h.seat(w, &file(item, "claim", "mine", &key("c"))));
        ok(h.seat(w, &file(item, "done", DONE_TEXT, &key("d"))));
    }
    ok(h.seat(B, &file(&pear, "review", "fine", "f1")));
    ok(h.seat(B, &file(&plum, "review", "fine", "f2")));
    turn(&h, B, (-2_000, 1_000), Some(101));
    assert_eq!(seat_of(&still(&h, &pear), B)["output"], 51);
    assert_eq!(seat_of(&still(&h, &plum), B)["output"], 50);
    let v = usage(&h, &fruit, &|s| (s == C).then(now_rfc3339));
    let b = seat_of(&v, B);
    assert_eq!(b["output"], 101, "reason: parts_lost");
    assert_eq!(b["rounds"], 1, "reason: one_turn_twice");
    assert_eq!(b["n"], 1);
    assert_eq!(seat_of(&v, C)["n"], 2, "reason: running_not_in_the_order");
    skip_the_older_way(&h.db, &plum, "later");
    let b = seat_of(&still(&h, &fruit), B);
    assert_eq!(b["output"], 101, "reason: spent_on_one_put_aside_lost");
}

// DUS-10 only the last 300 turns are listed; what came before is in `before`, so a line drawn
// from it ends at the seat's own total
#[test]
fn what_is_not_listed_is_added_up() {
    let (h, _hands, _k) = here_timed();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    for i in 0..305 {
        turn(&h, A, (i * 10 + 1, i * 10 + 9), Some(2));
    }
    let v = still(&h, &item);
    let rounds = v["rounds"].as_array().expect("rounds");
    assert_eq!((rounds.len(), &v["cut"]), (300, &json!(5)));
    let a = seat_of(&v, A);
    assert_eq!(a["before"], 5 * 3, "reason: what_is_cut_is_lost");
    assert_eq!(a["output"], 305 * 2);
}

// DUS-11 (R32) each project hears that a turn of it ended, with its own id and nothing else
#[test]
fn a_turns_end_tells_its_project_and_no_more() {
    let (h, _hands, _k) = here_timed();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    turn(&h, A, (1, 9), Some(2));
    let project = h.project();
    let of = crate::dev_flow::aggregate_of(&project);
    let all = h.store.events_of(&of, 0, 100).expect("events");
    let ends: Vec<_> = all.iter().filter(|e| e.event_type == ROUND_ENDED).collect();
    assert_eq!(ends.len(), 1, "reason: not_told_once");
    assert_eq!(ends[0].payload, json!({ "project_id": project }));
}
