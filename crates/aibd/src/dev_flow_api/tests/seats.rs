//! FLOW 3.3.7 (做法 r3 甲): how far every AI of a project is, read for all of them at once.

use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_desk::Desk;
use crate::dev_flow_seats::{seats_answer, Places};
use crate::dev_flow_split::ITEM_DEFER;
use aib_store::flow::{Ended, NewSpan};

fn read(h: &Here, desk: Option<&Desk>, p: &str) -> Said {
    seats_answer(
        true,
        Ok(h.db.clone()),
        &h.store,
        desk,
        &Places::default(),
        p,
    )
}

/// The project's AIs, how many work held against what `…/waiting` counts.
fn seats(h: &Here, p: &str) -> Vec<Value> {
    let v = ok(read(h, Some(h.steps.desk().as_ref()), p));
    let waits = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, p));
    assert_eq!(v["working"], waits["working"], "reason: two_counts");
    assert_eq!(v["project"], json!(p));
    let all = v["seats"].as_array().expect("reason: no_seats").clone();
    let cut_off = all.iter().filter(|r| r["state"] == "waiting_callback");
    let back = json!(cut_off.count());
    assert_eq!(back, waits["call_back"], "reason: two_counts_cut_off");
    all
}

fn row(h: &Here, p: &str, seat: &str) -> Value {
    let all = seats(h, p);
    let mut of = all.into_iter().filter(|r| r["seat"] == json!(seat));
    let one = of.next().expect("reason: not_listed");
    assert!(of.next().is_none(), "reason: listed_twice");
    one
}

fn working(h: &Here, id: &str, item: &str, seat: &str) {
    runs(h, id, item, seat, "work");
}

/// A span of `kind` of `seat` on `item`, open.
fn runs(h: &Here, id: &str, item: &str, seat: &str, kind: &str) {
    let span = NewSpan {
        id: id.to_owned(),
        run: format!("{RUN_PREFIX}{item}"),
        cell: CODE.to_owned(),
        who: format!("seat:{seat}"),
        kind: kind.to_owned(),
        start_at: AT.to_owned(),
        ended: None,
    };
    h.db.open_span(span).expect("span");
}

/// Another project, worked by the same short rulebook as the first: what is claimed in it is in
/// 寫程式 (001c4 on 86d02199a: with the default one it is in 審做法 and takes no done).
fn quick_project(h: &Here) -> String {
    let p = second_project(h);
    h.quiet_book(&p, aib_store::flow::RULEBOOK_FAST);
    p
}

/// None of `keys` is in `v`.
fn without(v: &Value, keys: &[&str]) {
    for k in keys {
        assert!(v.get(*k).is_none(), "reason: {k}_said {v}");
    }
}

// SEA1 the seat that writes: to claim, at work, then waiting; the ones that review: how many wait
// for them. What is not known or is none is left out, never 0
#[test]
fn every_ai_of_a_project_is_said_where_it_is() {
    let (h, hands, _k) = here_timed();
    let item = h.item(&[A], &[B, C]);
    let p = h.project();
    let all: Vec<Value> = seats(&h, &p).iter().map(|r| r["seat"].clone()).collect();
    assert_eq!(all, [json!(A), json!(B), json!(C)], "reason: not_as_named");
    let a = row(&h, &p, A);
    assert_eq!((&a["do"], &a["item"]), (&json!(DO_CLAIM), &json!(item)));
    assert_eq!(a["roles"], json!(["write"]));
    without(
        &a,
        &[
            "state",
            "since",
            "task_ms",
            "worked_ms",
            "reviews",
            "waits",
            "removed",
            "gone",
        ],
    );
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    hands.pass(30_000);
    let a = row(&h, &p, A);
    assert_eq!(a["state"], "working", "reason: not_at_work");
    assert_eq!((&a["item"], &a["do"]), (&json!(item), &json!(DO_DONE)));
    assert_eq!(a["cell"]["kind"], CODE);
    assert!(a["since"].is_string(), "reason: since_when");
    let b = row(&h, &p, B);
    assert_eq!(b["roles"], json!(["review"]));
    without(&b, &["state", "do", "item", "reviews", "waits"]);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    let a = row(&h, &p, A);
    assert_ne!(a["state"], "working", "reason: still_at_work");
    assert_eq!(a["waits"], "review", "reason: what_it_waits_for");
    without(&a, &["do", "why"]);
    for s in [B, C] {
        let want = json!({ "n": 1, "items": [item] });
        assert_eq!(row(&h, &p, s)["reviews"], want, "reason: {s}_to_review");
    }
}

// SEA2 a seat at work in another project: that it is elsewhere, and nothing of what it is
#[test]
fn another_projects_work_is_never_named() {
    let h = here();
    let other = second_project(&h);
    h.item(&[A], &[B, C]);
    let plum = id_of(h.page(&add(&other, "Secret plum", "i2")));
    ok(h.page(&assign(&plum, "write", A, "w2")));
    working(&h, "s1", &plum, A);
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["elsewhere"], true, "reason: not_said_elsewhere");
    without(
        &a,
        &[
            "state",
            "since",
            "task_ms",
            "worked_ms",
            "est_min",
            "item",
            "item_name",
            "cell",
            "do",
            "waits",
        ],
    );
    let all = json!(seats(&h, "dfp_1")).to_string();
    for s in [plum.as_str(), other.as_str(), "Secret plum", "Plum Orchard"] {
        assert!(!all.contains(s), "reason: named {s}");
    }
    assert_eq!(row(&h, &other, A)["item"], json!(plum));
    assert!(row(&h, &other, A).get("elsewhere").is_none());
}

// SEA3 (18992 r3 L2) at work here while the flow's next for it is in another project: it is here,
// as the count says
#[test]
fn a_seat_at_work_here_is_here_whatever_is_next() {
    let h = here();
    let other = quick_project(&h);
    let plum = id_of(h.page(&add(&other, "Plum", "i2")));
    ok(h.page(&assign(&plum, "write", A, "w2")));
    ok(h.seat(A, &file(&plum, "claim", "mine", "c2")));
    let item = h.item(&[A], &[B, C]);
    working(&h, "s1", &item, A);
    let judged = h.now(A);
    assert_eq!(judged["item"], json!(plum), "precondition: next_elsewhere");
    let a = row(&h, "dfp_1", A);
    assert_eq!((&a["state"], &a["item"]), (&json!("working"), &json!(item)));
    without(&a, &["elsewhere", "do"]);
}

// SEA4 what a seat waits for is said of this project alone
#[test]
fn what_is_waited_for_elsewhere_is_not_said_here() {
    let h = here();
    let other = second_project(&h);
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.page(&assign(&item, "review", D, "r3")));
    let plum = id_of(h.page(&add(&other, "Plum", "i2")));
    ok(h.page(&assign(&plum, "review", A, "r2")));
    assert_eq!(row(&h, "dfp_1", A)["waits"], "review");
    without(&row(&h, &other, A), &["waits", "why", "reviews", "do"]);
}

// SEA5 one taken off whose work still runs is counted and said so; one not named and not at work
// is not there
#[test]
fn a_seat_taken_off_at_work_is_still_listed() {
    let h = here();
    let item = h.item(&[A], &[B]);
    working(&h, "s1", &item, D);
    let d = row(&h, "dfp_1", D);
    assert_eq!(d["removed"], true, "reason: not_said_taken_off");
    assert_eq!((&d["state"], &d["roles"]), (&json!("working"), &json!([])));
    let named: Vec<Value> = seats(&h, "dfp_1")
        .iter()
        .map(|r| r["seat"].clone())
        .collect();
    assert_eq!(
        named,
        [json!(A), json!(B), json!(D)],
        "reason: one_too_many"
    );
}

// SEA6 one put away is gone, called to nothing; its name stands until another is named
#[test]
fn a_seat_put_away_is_said_to_be_gone() {
    let h = here();
    h.item(&[A], &[B]);
    h.archive(A);
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["gone"], true, "reason: not_said_gone");
    without(&a, &["do", "item", "waits", "removed"]);
    assert!(row(&h, "dfp_1", B).get("gone").is_none());
}

// SEA7 (aeb5c r3 L1) cut off when aibd ended: not at work, waiting to be called back, and counted
// beside what waits for the person
#[test]
fn a_seat_cut_off_waits_to_be_called_back() {
    let (h, hands, k1) = here_timed();
    let item = h.item(&[A], &[B]);
    let back = || {
        let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, "dfp_1"));
        v["call_back"].clone()
    };
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(back(), 0);
    hands.pass(30_000);
    k1.tick().expect("tick");
    drop(k1);
    hands.pass(120_000);
    let _later = h.restarted(&hands);
    let gone = back_after(A, aib_store::ENDED_BY_RESTART);
    let acts = plan_at_start(&h.db, &gone).expect("plan");
    marks().apply(&acts);
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["state"], "waiting_callback", "reason: said_at_work");
    assert_eq!(a["item"], json!(item));
    assert_eq!(back(), 1, "reason: not_counted");
    // (18992 on 8c3270d6e L1) taken off then, it is still counted, so it is still listed
    ok(h.page(&cancel(&item, "write", A, "x1")));
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["removed"], true, "reason: not_said_taken_off");
    assert_eq!(a["state"], "waiting_callback");
    assert_eq!(back(), 1);
}

// SEA8 a task put aside is asked of nobody
#[test]
fn a_task_put_aside_is_nobodys_next() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let item = h.item(&[A], &[B]);
    super::called::put(&h, &msgs, ITEM_DEFER, &item, "d1");
    without(&row(&h, "dfp_1", A), &["do", "item", "waits"]);
}

// SEA9 (R25) whether a seat may be called not read, or no desk: an error, never an empty row; no
// such project: 404
#[test]
fn what_is_not_read_is_an_error() {
    let h = here();
    h.item(&[A], &[B]);
    let (status, _) = code(&read(&h, None, "dfp_1"));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let desk = h.steps.desk().clone();
    let (status, _) = code(&read(&h, Some(desk.as_ref()), "dfp_none"));
    assert_eq!(status, StatusCode::NOT_FOUND);
    *h.notes.unread.lock().expect("unread") = true;
    let (status, _) = code(&read(&h, Some(desk.as_ref()), "dfp_1"));
    assert!(status.is_server_error(), "reason: read_as_nothing");
}

// SEA10 (afb95 on 8c3270d6e L1) what it handed in elsewhere only waits, and here it is called to
// something: that is said, not `elsewhere`; at work there, it is elsewhere
#[test]
fn a_seat_that_only_waits_elsewhere_is_called_here() {
    for (kind, there) in [("wait", false), ("work", true)] {
        let h = here();
        let other = second_project(&h);
        let item = h.item(&[A], &[B, C]);
        ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
        let plum = id_of(h.page(&add(&other, "Secret plum", "i2")));
        runs(&h, "s1", &plum, A, kind);
        let a = row(&h, "dfp_1", A);
        if there {
            assert_eq!(a["elsewhere"], true, "reason: at_work_there");
            without(&a, &["do", "item"]);
            continue;
        }
        without(&a, &["elsewhere", "state", "since"]);
        assert_eq!(a["do"], DO_DONE, "reason: said_elsewhere");
        assert_eq!(a["item"], json!(item));
        assert!(!a.to_string().contains("Secret plum"));
    }
}

// SEA11 (18992 on 8c3270d6e L2) a task here to claim, and a done of its in another project in
// review, which comes first: `elsewhere`, not a row with nothing to say
#[test]
fn a_claim_held_by_another_projects_review_is_elsewhere() {
    let h = here();
    let other = quick_project(&h);
    let plum = id_of(h.page(&add(&other, "Secret plum", "i2")));
    for (s, role, k) in [(A, "write", "w"), (B, "review", "r"), (C, "review", "q")] {
        ok(h.page(&assign(&plum, role, s, k)));
    }
    ok(h.seat(A, &file(&plum, "claim", "mine", "c2")));
    ok(h.seat(A, &file(&plum, "done", DONE_TEXT, "d2")));
    h.item(&[A], &[B, C]);
    let now = h.now(A);
    assert_eq!(now["waits"], "review", "precondition: held_there {now}");
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["elsewhere"], true, "reason: nothing_said");
    without(&a, &["do", "item", "waits", "why"]);
    assert_eq!(row(&h, &other, A)["waits"], "review");
}

// SEA12 (aeb5c on 5c8671b1b L2) what was waited is in `task_ms` and not in `worked_ms`, the one the
// page puts beside the estimate
#[test]
fn what_was_waited_is_not_worked() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    working(&h, "s1", &item, A);
    let ended = |kind: &str, ms: i64| NewSpan {
        id: format!("s_{kind}"),
        run: format!("{RUN_PREFIX}{item}"),
        cell: CODE.to_owned(),
        who: format!("seat:{A}"),
        kind: kind.to_owned(),
        start_at: AT.to_owned(),
        ended: Some(Ended {
            end_at: AT.to_owned(),
            ms,
            estimated: false,
            result: None,
        }),
    };
    without(&row(&h, "dfp_1", A), &["task_ms", "worked_ms"]);
    h.db.open_span(ended("wait", 7_000)).expect("wait");
    h.db.open_span(ended("work", 5_000)).expect("work");
    let a = row(&h, "dfp_1", A);
    assert_eq!(a["task_ms"], 12_000, "precondition: both_ended");
    assert_eq!(a["worked_ms"], 5_000, "reason: waited_as_worked");
}

/// Two projects of a hundred tasks, ten seats: how long the read takes (做法 r3: 50 ms, a release
/// build).
#[test]
#[ignore = "measured by hand: cargo test --release"]
fn the_seats_of_200_tasks_are_timed() {
    let h = here();
    let first = h.project();
    let other = second_project(&h);
    let names: Vec<String> = (0..6).map(|n| format!("seat_more{n}")).collect();
    for s in &names {
        seat_in(&h.store, s);
    }
    let mut all = vec![A, B, C, D];
    all.extend(names.iter().map(String::as_str));
    for (n, p) in [&first, &other].into_iter().enumerate() {
        for t in 0..100 {
            let k = format!("{n}-{t}");
            let item = id_of(h.page(&add(p, &format!("T{k}"), &format!("i{k}"))));
            let of = |i: usize| all[(t + i) % all.len()];
            for (i, role) in ["write", "review", "review"].into_iter().enumerate() {
                ok(h.page(&assign(&item, role, of(i), &format!("{role}{i}-{k}"))));
            }
        }
    }
    let begun = std::time::Instant::now();
    let v = ok(read(&h, Some(h.steps.desk().as_ref()), &first));
    let ms = begun.elapsed().as_millis();
    println!(
        "seats of 200 tasks: {ms} ms, {} rows",
        v["seats"].as_array().map_or(0, Vec::len)
    );
    let begun = std::time::Instant::now();
    ok(waiting_answer(true, Ok(h.db.clone()), &h.store, &first));
    let waits = begun.elapsed().as_millis();
    println!("waiting of 200 tasks: {waits} ms");
    assert!(ms < 50, "reason: slow {ms} ms");
    assert!(waits < 50, "reason: waiting_slow {waits} ms");
}
