//! FLOW 3.3.8 (做法 r1, r1a-r1c): 先不做 is one act wherever it is pressed: the time, how it is
//! read again, and the old pages' act (`dev_flow_split`'s own tests have what it writes).

use super::called::{put, Empty};
use super::*;
use crate::dev_flow_card::card_answer;
use crate::dev_flow_lookback::task_done;
use crate::dev_flow_split::{ITEM_DEFER, ITEM_UNDEFER};

/// The card of `item` now.
fn card(h: &Here, item: &str) -> Value {
    let got = card_answer(true, Ok(h.db.clone()), &h.store, item, &|_| None);
    ok(got)
}

/// `item` as the project's read has it.
fn in_tree(h: &Here, item: &str) -> Value {
    let v = ok(project_items_answer(true, Ok(h.db.clone()), &h.project()));
    let all = v["items"].as_array().expect("reason: no_items");
    let one = all.iter().find(|i| i["id"] == item);
    one.expect("reason: not_in_the_tree").clone()
}

// DSK1, DSK9 a task worked now: asked first, its time stops where it was stopped and what it lay
// aside is not counted; 加回來 puts it back in the same cell and the time goes on from there
#[test]
fn what_is_put_aside_stops_its_time_and_goes_on_where_it_stopped() {
    let (h, hands, k) = here_timed();
    let msgs = crate::messages::scratch_db();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    hands.pass(30_000);
    let act = |kind: &str, key: &str| {
        let rev = tree_rev_of(&h, &h.project());
        json!({ "type": kind, "item": item, "tree_rev": rev, "idem_key": key })
    };
    let send = |body: &Value| h.split_on(true, Some(k.clone()), &msgs, body);
    let worked = || card(&h, &item)["basics"]["worked_ms"].clone();
    let mut body = act(ITEM_DEFER, "d1");
    body["reason"] = json!("later");
    let asked = send(&body).expect("answer").1;
    assert_eq!(asked["code"], "item_running", "reason: not_asked");
    let kind = &asked["running"][0]["kind"];
    assert_eq!(*kind, CODE, "reason: cell_not_named");
    let open = h.db.open_spans().expect("spans").len();
    assert_eq!(open, 1, "reason: stopped_unasked");
    body["running_ok"] = json!(true);
    body["idem_key"] = json!("d2");
    ok(send(&body));
    assert_eq!(worked(), 30_000, "reason: time_not_stopped");
    hands.pass(600_000);
    assert_eq!(worked(), 30_000, "reason: time_put_aside_counted");
    ok(send(&act(ITEM_UNDEFER, "u1")));
    assert_eq!(h.cell(&item).as_deref(), Some(CODE), "reason: cell_lost");
    hands.pass(20_000);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d3")));
    assert_eq!(worked(), 50_000, "reason: not_from_where_it_stopped");
}

// DSK16 (3.3.9; afb95 on 689b71537 N1) the person's own cell: the question says its name, and the
// three words of it are taken back as they came
#[test]
fn a_task_in_the_persons_own_cell_is_asked_about_by_its_name() {
    let (h, _, k) = here_timed();
    let msgs = crate::messages::scratch_db();
    let id = h.own("check ssl", &[]);
    let item = h.item_on(&[B], &with_own(h.cells(), CODE, FRONT, &id));
    h.plan_passed(A, &item, "1");
    assert_eq!(h.at(&item), FRONT, "precondition: not_there");
    let send = |body: &Value| h.split_on(true, Some(k.clone()), &msgs, body);
    let rev = tree_rev_of(&h, &h.project());
    let mut body = json!({
        "type": ITEM_DEFER,
        "item": item,
        "tree_rev": rev,
        "idem_key": "d1",
    });
    let asked = send(&body).expect("answer").1;
    let row = &asked["running"][0];
    assert_eq!(row["name"], "check ssl", "reason: cell_not_named {asked}");
    let seen = json!({ "item": row["item"], "who": row["who"], "cell": row["cell"] });
    body["running_ok"] = json!(true);
    body["running_seen"] = json!([seen]);
    body["idem_key"] = json!("d2");
    let v = ok(send(&body));
    assert_eq!(v["stopped"][0]["name"], "check ssl", "reason: not_stopped");
}

/// What the read says of an item put aside.
fn how(why: &str, at: &str, by_flow: bool) -> Value {
    json!({ "reason": why, "at": at, "by_flow": by_flow })
}

// DSK3, DSK7 the read and the card say how an item is put aside itself: by the person, by the
// flow (all under it are), by the older way; brought back, nothing
#[test]
fn the_read_and_the_card_say_how_it_is_put_aside() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let main = id_of(h.page(&add(&p, "Main", "m")));
    let pear = id_of(h.page(&add_under(&p, &main, "Pear", "t1")));
    let plum = id_of(h.page(&add(&p, "Plum", "i2")));
    let fig = id_of(h.page(&add(&p, "Fig", "i3")));
    ok(h.page(&skip(&pear, 1, "after the demo", "k1")));
    skip_the_older_way(&h.db, &plum, "later");
    let all = aib_store::flow::WHY_ALL_TASKS;
    let want = [
        (&pear, how("after the demo", AT, false)),
        (&main, how(all, AT, true)),
        (&plum, how("later", "t", false)),
        (&fig, Value::Null),
    ];
    for (id, said) in &want {
        let read = in_tree(&h, id);
        assert_eq!(read["aside"], *said, "reason: read {id}");
        assert_eq!(read["skip_at"], said["at"], "reason: old_page {id}");
        let by_flow = read["skip_why"] == all;
        assert!(!by_flow, "reason: old_page_shows_a_code {id}");
        assert_eq!(card(&h, id)["aside"], *said, "reason: card {id}");
    }
    put(&h, &msgs, ITEM_UNDEFER, &pear, "u1");
    put(&h, &msgs, ITEM_UNDEFER, &plum, "u2");
    for (id, _) in &want {
        assert!(in_tree(&h, id).get("aside").is_none(), "reason: back {id}");
        assert!(card(&h, id).get("aside").is_none(), "reason: back {id}");
    }
}

// DSK10 (aeb5c r3 M1) the only task put aside takes its small item with it; moved to another
// one, nothing under the small item is left to bring back: it comes back itself, and takes a
// task again
#[test]
fn a_small_item_whose_only_task_went_away_comes_back_itself() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let greens = id_of(h.page(&add(&p, "Greens", "s2")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "t1")));
    id_of(h.page(&add_under(&p, &greens, "Kale", "t2")));
    put(&h, &msgs, ITEM_DEFER, &pear, "d1");
    assert_eq!(in_tree(&h, &fruit)["aside"]["by_flow"], true);
    let rev = tree_rev_of(&h, &p);
    ok(h.page(&move_to(&pear, Some(&greens), 2, rev, "m1")));
    put(&h, &msgs, ITEM_UNDEFER, &fruit, "u1");
    let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "t3")));
    ok(h.page(&assign(&plum, "write", A, "w1")));
    ok(h.seat(A, &file(&plum, "claim", "mine", "c1")));
    let still = in_tree(&h, &pear)["aside"]["by_flow"].clone();
    assert_eq!(still, false, "reason: the_task_came_back_too");
}

// DSK20 (001c4's walk of 55e755936) a tree by hand has three layers: the breakdown's read names
// them so, not as a breakdown's four, and counts its tasks, the one put aside too
#[test]
fn a_tree_by_hand_has_its_own_layers_and_its_tasks_count() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "t1")));
    id_of(h.page(&add_under(&p, &fruit, "Plum", "t2")));
    put(&h, &msgs, ITEM_DEFER, &pear, "d1");
    let view = h.db.split_view(&p).expect("read").expect("view");
    let said = crate::dev_flow_split::view_json(&view, None);
    let rows = said["items"].as_array().expect("items").iter();
    let mut layers: Vec<_> = rows.map(|i| i["layer"].as_str()).collect();
    layers.sort_unstable();
    let want = [Some("minor"), Some("task"), Some("task")];
    assert_eq!(layers, want, "reason: wrong_layers");
    assert_eq!(said["totals"]["tasks"], 1, "reason: not_counted");
    assert_eq!(said["totals"]["deferred"], 1, "reason: aside_not_counted");
}

// DSK21 (001c4's long walk of de4274c6a, seed 13) 不對 on a task put aside: it cannot go back to
// its writer then, so nothing is written; brought back, the same 不對 sends it back and calls them
#[test]
fn a_task_put_aside_takes_no_send_back() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let item = h.item(&[A], &[B, D]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&item, "review", "fine", k)));
    }
    assert!(h.lit(&item), "precondition: passed");
    put(&h, &msgs, ITEM_DEFER, &item, "x1");
    let no = accept(&item, VERDICT_NOT_OK, "n1");
    let (status, why) = code(&h.page(&no));
    assert_eq!(status, StatusCode::CONFLICT, "reason: taken_put_aside");
    assert_eq!(why, "item_deferred");
    let back = h.db.last_sendback(&item).expect("read");
    assert!(back.is_none(), "reason: written_put_aside");
    put(&h, &msgs, ITEM_UNDEFER, &item, "x2");
    assert!(h.lit(&item), "reason: its_passes_lost");
    ok(h.page(&no));
    assert_eq!(h.cell(&item).as_deref(), Some(CODE), "reason: not_back");
    assert_eq!(h.now(A)["do"], DO_DONE, "reason: its_writer_not_called");
}

/// `item` handed in by A, passed by two, looked back on: nothing left to do of it.
fn walked(h: &Here) -> String {
    let item = h.item(&[A], &[B, D]);
    walk(h, &item);
    item
}

fn walk(h: &Here, item: &str) {
    ok(h.seat(A, &file(item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(item, "done", DONE_TEXT, "d1")));
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(item, "review", "fine", k)));
    }
    ok(h.look_back(A, item, "l1"));
    assert!(task_done(&h.db, item).expect("read"), "precondition: done");
}

/// The person's 不對 on `item`, its step not made: what a stop between the two writes leaves.
fn said_only(h: &Here, item: &str) {
    let done = h.db.latest_done(item).expect("read").expect("a done").id;
    let t = NewTicket {
        id: "dft_said".to_owned(),
        item: item.to_owned(),
        kind: TicketKind::Verdict,
        body: json!({ "verdict": VERDICT_NOT_OK, "done_ticket": done }).to_string(),
        at: AT.to_owned(),
    };
    let back = NewSendBack {
        lines: vec![1],
        saw: "two pears".to_owned(),
        writer: Some(A.to_owned()),
        writer_name: None,
        told: true,
    };
    let key = key_of(PAGE, "n1".to_owned(), "n1".to_owned(), AT);
    let w =
        h.db.send_back(t, done, back, key, kept, |_| "{}".to_owned());
    assert!(matches!(w.expect("write"), Wrote::New(_)));
    assert_eq!(h.cell(item).as_deref(), Some(LOOKBACK), "precondition");
}

// DSK22 (afb95 on c8462063d L1) a 不對 written and no step made: not done work, and the next start,
// or 加回來, sends it back and calls its writer
#[test]
fn a_send_back_with_no_step_is_made_good() {
    for by_start in [true, false] {
        let h = here();
        let msgs = crate::messages::scratch_db();
        h.steps.set_inbox(Arc::new(Empty));
        let item = walked(&h);
        said_only(&h, &item);
        let done = task_done(&h.db, &item).expect("read");
        assert!(!done, "reason: sent_back_is_done");
        if by_start {
            h.steps.made_again();
        } else {
            put(&h, &msgs, ITEM_DEFER, &item, "x1");
            h.steps.made_again();
            let at = h.cell(&item);
            assert_eq!(at.as_deref(), Some(LOOKBACK), "reason: moved_put_aside");
            put(&h, &msgs, ITEM_UNDEFER, &item, "x2");
        }
        let at = h.cell(&item);
        assert_eq!(at.as_deref(), Some(CODE), "reason: left_there {by_start}");
        assert_eq!(h.now(A)["do"], DO_DONE, "reason: its_writer_not_called");
    }
}

// DSK23 (18992 on c8462063d, on 592eff90f L1) 不對 said while the first hand-in waits for room, no
// step moved yet: room again, it is not sent on to the reviewers, who could never light it, and
// its writer is called to hand it in again, told which line failed and where to read it
#[test]
fn what_was_sent_back_while_held_is_not_sent_on() {
    use crate::dev_flow_resource::GB;
    let (h, free, resource) = here_spaced();
    let item = h.item(&[A], &[B, D]);
    let mut claim = file(&item, "claim", "mine", "c1");
    claim["need_gb"] = json!(10.0);
    ok(h.seat(A, &claim));
    free.store(5 * GB, Ordering::SeqCst);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    assert_eq!(h.cell(&item).as_deref(), Some(CODE), "precondition: held");
    ok(h.page(&accept(&item, VERDICT_NOT_OK, "n1")));
    assert_eq!(h.now(A)["waits"], "space", "precondition: no room yet");
    let before = h.called(DO_DONE).len();
    free.store(100 * GB, Ordering::SeqCst);
    resource.recheck(&item).expect("look");
    assert_eq!(h.cell(&item).as_deref(), Some(CODE), "reason: sent_on");
    assert_eq!(h.called(DO_DONE).len(), before + 1, "reason: not_called");
    let no = h.db.last_sendback(&item).expect("read").expect("a no").id;
    let said = h.last_letter(DO_DONE);
    let why = format!(";退回:第 1 條沒過,看 {no}");
    assert!(said.contains(&why), "reason: not_told_why {said}");
}

// DSK24 (afb95 on de4274c6a's long walk N1) who handed the work in, named to review it once another
// writes it: not among those waited for
#[test]
fn who_handed_it_in_is_not_waited_for_to_review_it() {
    let h = here();
    let item = h.item(&[A], &[B, D]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.page(&cancel(&item, "write", A, "x1")));
    ok(h.page(&assign(&item, "write", C, "x2")));
    ok(h.page(&assign(&item, "review", A, "x3")));
    let v = crate::dev_flow_steps::review_view(&h.db, &item).expect("review");
    assert_eq!(v["waiting"], json!([B, D]), "reason: waits_for_its_author");
}

// DSK25 (aeb5c on 592eff90f N1) with a 不對 that stands, neither the task nor its small item is
// accepted: none that the person took is sent back when aibd starts
#[test]
fn nothing_accepted_is_sent_back_at_a_start() {
    let h = here();
    h.steps.set_inbox(Arc::new(Empty));
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "t1")));
    for (s, role) in [(A, "write"), (B, "review"), (D, "review")] {
        ok(h.page(&assign(&pear, role, s, &format!("a-{s}"))));
    }
    walk(&h, &pear);
    said_only(&h, &pear);
    for (id, why) in [(&pear, "done_sent_back"), (&fruit, "no_done_ticket")] {
        let yes = h.page(&accept(id, VERDICT_OK, &format!("o-{id}")));
        assert_eq!(code(&yes).1, why, "reason: accepted_over_a_no");
        assert!(!h.db.done(id).expect("read"), "reason: accepted_over_a_no");
    }
    h.steps.made_again();
    assert_eq!(h.cell(&pear).as_deref(), Some(CODE));
}
