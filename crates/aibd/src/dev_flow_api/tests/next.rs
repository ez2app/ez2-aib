//! What the person does next (`dev_flow_next.rs`), on real projects: one made by hand is asked
//! for nothing it has no button for, a task that is done wants no reviewer, and the breaker that
//! does not run is said as such.

use super::made::{another_draft, made_task};
use super::*;
use crate::dev_flow_next::{next_answer, Around, GONE, STOPPED};
use crate::dev_flow_seats::Places;

fn next(h: &Here, around: &Around, p: &str) -> Value {
    ok(next_answer(true, || Ok(h.db.clone()), &h.store, around, p))
}

/// `seats` run, those of `busy` in a turn.
fn with(seats: &[&str], busy: &[&str]) -> Around {
    let all = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect();
    Around {
        live: all(seats),
        busy: all(busy),
        places: Places::of(4, seats, &[]),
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

/// One who writes `t` and two who review it.
fn seats_on(h: &Here, t: &str) {
    ok(h.page(&assign(t, "write", A, "so-w")));
    ok(h.page(&assign(t, "review", B, "so-r1")));
    ok(h.page(&assign(t, "review", C, "so-r2")));
}

// G1: the work goes on and whoever is to do the next thing is stopped: it is said, with who and
// on what, and not that the AIs are at it; one whose turn it is not is not said
#[test]
fn a_stopped_seat_whose_turn_it_is_is_said() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    seats_on(&h, &pear);
    let off = |seat: &str, n: u64| {
        json!({ "kind": "seat_off", "station": "dev", "n": n, "item": pear, "seat": seat,
                "elsewhere": [] })
    };
    let v = next(&h, &with(&[], &[]), &p);
    assert_eq!(v["next"], off(A, 1), "reason: nobody_begins_said_as_at_it");
    let v = next(&h, &with(&[A], &[]), &p);
    assert_eq!(
        v["next"]["kind"], "working",
        "reason: said_of_the_reviewers"
    );
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    let v = next(&h, &with(&[B, C], &[]), &p);
    assert_eq!(
        v["next"],
        off(A, 1),
        "reason: writer_stopped_after_its_claim"
    );
    // looked at again days later, with nothing moved: `…/waiting` leaves it out then, this does not
    let mut later = with(&[], &[]);
    later.places.now = "2027-01-11T10:00:00.000Z".to_owned();
    let v = next(&h, &later, &p);
    assert_eq!(v["next"], off(A, 1), "reason: after_days_said_as_at_it");
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
    let v = next(&h, &with(&[A], &[]), &p);
    assert_eq!(v["next"], off(B, 2), "reason: both_reviewers_stopped");
    let v = next(&h, &with(&[A, B, C], &[]), &p);
    assert_eq!(v["next"]["kind"], "working");
}

// what waits is counted as 等你 counts it, the seat that does not run too: its number is read off
// the same machine as this one's
#[test]
fn what_waits_for_the_person_is_counted_as_its_list_does() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "u2")));
    seats_on(&h, &pear);
    for (role, s) in [("write", A), ("review", B), ("review", C)] {
        ok(h.page(&assign(&plum, role, s, &format!("plum-{s}"))));
    }
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
    for s in [B, C] {
        ok(h.seat(s, &file(&pear, "review", "fine", &format!("{s}-r"))));
    }
    let n = |up: &[&str]| {
        let v = next(&h, &with(up, &[]), &p);
        assert_eq!(v["next"]["kind"], "for_you", "{v}");
        v["next"]["n"].as_u64().expect("n")
    };
    let at_work = n(&[A, B, C]);
    assert_eq!(
        n(&[B, C]),
        at_work + 1,
        "reason: counted_off_another_machine"
    );
}

// the writer put away: another is named for the task, while it is the writer's turn; while the
// others review it is not needed
#[test]
fn a_task_whose_writer_was_put_away_wants_another() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    seats_on(&h, &pear);
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    let up = with(&[A, B, C], &[]);
    assert_eq!(next(&h, &up, &p)["next"]["kind"], "working");
    h.archive(A);
    let want = json!({ "kind": "writer_gone", "station": "dev", "n": 1, "item": pear });
    let v = next(&h, &with(&[B, C], &[]), &p);
    assert_eq!(v["next"], want, "reason: nobody_writes_said_as_at_it");
}

// H3: a breaker that waits for a place has its letter: it is not asked for a second one
#[test]
fn a_breaker_that_waits_for_a_place_is_not_asked_again() {
    let h = here();
    let (p, _) = made_task(&h, A);
    another_draft(&h, &p);
    let mut around = with(&[], &[]);
    around.queued = vec![(A.to_owned(), 1)];
    let v = next(&h, &around, &p);
    assert_eq!(
        v["next"]["kind"], "breaker_queued",
        "reason: asked_a_second_time"
    );
}

// H1: a stopped seat that has work in another project is said with that project: started, it
// goes on with it
#[test]
fn what_a_stopped_seat_has_elsewhere_is_said() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    ok(h.page(&assign(&pear, "write", A, "w1")));
    let b = json!({ "type": crate::dev_flow::CREATE, "name": "Fig", "idem_key": "p2" });
    let (id, at) = ("dfp_2".to_owned(), AT.to_owned());
    let db = Ok(h.db.clone());
    let v = crate::dev_flow::create_answer(true, db, &h.store, PAGE, &b, id, at);
    let other = text(&v.expect("create")["project"]["id"]);
    let of = |around: &Around| {
        let v = next(&h, around, &other);
        let rows = v["collect"].as_array().expect("rows").clone();
        let row = rows.into_iter().find(|r| r["seat"] == json!(A));
        row.expect("reason: not_listed")["elsewhere"].clone()
    };
    assert_eq!(
        of(&with(&[], &[])),
        json!([PROJECT_NAME]),
        "reason: started_unwarned"
    );
    assert_eq!(of(&with(&[A], &[])), Value::Null, "reason: said_of_one_up");
}

// G3: another draft is confirmed and what is broken down is of the one before: the breaker is
// next, and nothing begins on the old one: no finger is asked, no team is kept, nobody is named
// to write or claims. Once a task is claimed the work there is goes on
#[test]
fn an_older_drafts_breakdown_begins_nothing() {
    let h = here();
    let (p, t) = made_task(&h, D);
    let minor = {
        let v = h.db.item(&t).expect("read").expect("task");
        v.parent.expect("reason: no_small_item")
    };
    let sha = {
        let m = h.db.item(&minor).expect("read").expect("minor");
        crate::dev_flow_split::tests_sha(&m)
    };
    let confirm = |k: &str| {
        json!({ "type": crate::dev_flow_split::TESTS_CONFIRM, "item": minor, "sha256": sha,
                "idem_key": k })
    };
    assert_eq!(code(&h.page(&confirm("k0"))).0, StatusCode::ACCEPTED);
    ok(h.page(&assign(&t, "write", A, "w0")));
    another_draft(&h, &p);
    let v = next(&h, &with(&[D], &[]), &p);
    assert_eq!(
        v["next"]["kind"], "ask_breaker",
        "reason: led_to_the_old_one"
    );
    let old = (StatusCode::CONFLICT, "breakdown_outdated".to_owned());
    assert_eq!(
        code(&h.page(&confirm("k1"))),
        old,
        "reason: finger_asked_for_nothing"
    );
    assert_eq!(
        code(&h.page(&assign(&t, "write", B, "w1"))),
        old,
        "reason: named_to_the_old_work"
    );
    let claim = file(&t, "claim", "mine", "c1");
    assert_eq!(code(&h.seat(A, &claim)), old, "reason: old_work_begun");
    // taking a seat off, and naming who reviews, begins nothing
    ok(h.page(&assign(&t, "review", B, "r1")));
}

#[test]
fn a_draft_after_the_work_began_stops_nothing() {
    let h = here();
    let (p, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "w0")));
    ok(h.seat(A, &file(&t, "claim", "mine", "c1")));
    another_draft(&h, &p);
    ok(h.page(&assign(&t, "write", B, "w1")));
    let v = next(&h, &with(&[A, B, D], &[]), &p);
    assert_ne!(v["next"]["kind"], "ask_breaker", "reason: work_thrown_away");
}
