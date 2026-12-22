//! What the person does next (`dev_flow_next.rs`), on real projects: one made by hand is asked
//! for nothing it has no button for, a task that is done wants no reviewer, and the breaker that
//! does not run is said as such.

use super::made::made_task;
use super::*;
use crate::dev_flow_next::{next_answer, Around, GONE, STOPPED};

fn next(h: &Here, around: &Around, p: &str) -> Value {
    ok(next_answer(true, || Ok(h.db.clone()), &h.store, around, p))
}

/// `seats` run, those of `busy` in a turn.
fn with(seats: &[&str], busy: &[&str]) -> Around {
    let all = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect();
    Around {
        live: all(seats),
        busy: all(busy),
        ..Around::default()
    }
}

#[test]
fn a_tree_made_by_hand_is_not_asked_to_confirm_its_tests() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let v = next(&h, &with(&[A], &[]), &p);
    // no confirm button and no team page there: who writes is named on the item
    let want = json!({ "kind": "assign_writer", "station": "dev", "n": 1, "item": pear });
    assert_eq!(v["next"], want, "reason: sent_where_nothing_can_be_done");
}

#[test]
fn a_breakdowns_tests_are_asked_for() {
    let h = here();
    let (p, _) = made_task(&h, A);
    let v = next(&h, &with(&[A], &[]), &p);
    assert_eq!(v["next"]["kind"], "confirm_tests", "reason: easily_missed");
    assert_eq!(v["next"]["n"], 1);
}

#[test]
fn a_task_that_is_done_wants_no_reviewer() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "u2")));
    ok(h.page(&assign(&pear, "write", A, "w-pear")));
    ok(h.page(&assign(&pear, "review", B, "r-pear")));
    let around = with(&[A, B], &[]);
    let v = next(&h, &around, &p);
    assert_eq!(
        v["review"]["tasks"],
        json!([pear, plum]),
        "reason: one_is_not_two"
    );
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
    let body = accept(&pear, VERDICT_OK, "v1");
    let t = asked(h.page(&body));
    ok(h.page(&with_ticket(&body, &t)));
    let v = next(&h, &around, &p);
    assert_eq!(
        v["review"]["tasks"],
        json!([plum]),
        "reason: done_and_still_asked"
    );
}

#[test]
fn a_seat_that_does_not_run_is_said_as_stopped() {
    let h = here();
    let (p, _) = made_task(&h, A);
    let v = next(&h, &with(&[A], &[A]), &p);
    assert_eq!(v["breaker"]["can"], true, "reason: it_runs");
    let v = next(&h, &with(&[B], &[]), &p);
    for who in ["breaker", "collector"] {
        assert_eq!(v[who]["why"], STOPPED, "reason: said_as_there {who}");
    }
    let rows = v["collect"].as_array().expect("reason: no_seats").clone();
    let mine = rows.iter().find(|r| r["seat"] == json!(A));
    let mine = mine.expect("reason: not_listed");
    assert_eq!(mine["why"], STOPPED, "reason: can_be_chosen");
    h.archive(A);
    let v = next(&h, &with(&[B], &[]), &p);
    assert_eq!(v["breaker"]["why"], GONE, "reason: gone_not_said");
}
