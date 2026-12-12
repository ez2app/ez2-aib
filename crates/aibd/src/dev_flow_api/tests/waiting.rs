//! FLOW 3.3.5 (做法 r3 M2, r3a, r3b): what waits for the person, listed for one project and counted
//! on the board by the one function.

use super::called::need;
use super::*;
use crate::dev_flow_board::{board_answer, waiting_answer};
use crate::dev_flow_folder::Not;
use crate::dev_flow_now::Project;
use aib_store::flow::folders::FolderRow;
use aib_store::flow::{
    DraftRow, NewSpan, ResourceMark, WaitRow, MARK_ASKED, MARK_WAITING, WAIT_ROLLBACK,
    WAIT_USAGE_80,
};
use aib_store::StoreError;

fn listed(h: &Here, p: &str) -> Value {
    ok(waiting_answer(true, Ok(h.db.clone()), &h.store, p))
}

fn on_board(h: &Here, p: &str) -> Value {
    let v = ok(board_answer(true, Ok(h.db.clone()), &h.store));
    let all = v["projects"].as_array().expect("projects").clone();
    let row = all.into_iter().find(|r| r["id"] == json!(p));
    row.expect("reason: no_row")
}

/// The kinds and items listed of `p`, held against the board's counts.
fn waits(h: &Here, p: &str) -> Vec<(String, String)> {
    let v = listed(h, p);
    let rows = v["waiting"].as_array().expect("reason: no_list").clone();
    let board = on_board(h, p);
    let n = json!(rows.len());
    assert_eq!(board["waiting_total"], n, "reason: two_sums");
    assert_eq!(v["total"], board["waiting_total"], "reason: two_sums");
    assert_eq!(v["station_now"], board["station_now"]);
    let counted = board["waiting"].as_object().expect("reason: no_counts");
    for (kind, n) in counted {
        let here = rows.iter().filter(|r| r["kind"] == json!(kind)).count();
        assert_eq!(n, &json!(here), "reason: two_sums {kind}");
    }
    let by_station = v["n"].as_object().expect("reason: no_stations");
    let all: u64 = by_station.values().filter_map(Value::as_u64).sum();
    assert_eq!(json!(all), v["total"], "reason: a_station_left_out");
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    rows.iter()
        .map(|r| (word(&r["kind"]), word(&r["item"])))
        .collect()
}

fn of(all: &[(&str, &String)]) -> Vec<(String, String)> {
    let owned = |(k, i): &(&str, &String)| ((*k).to_owned(), (*i).clone());
    all.iter().map(owned).collect()
}

fn wait(id: &str, kind: &str, of: Option<&String>) -> WaitRow {
    WaitRow {
        id: id.to_owned(),
        project: "dfp_1".to_owned(),
        item: of.cloned(),
        kind: kind.to_owned(),
        key: format!("k-{id}"),
        content_json: "{}".to_owned(),
        content_sha256: "a".repeat(64),
        step_json: None,
        made_at: AT.to_owned(),
    }
}

// WTG1 a task passed waits for 驗收 and for 合回, each its own thing and each once; what was done
// waits no more, and a task accepted asks for no 合回 nobody needs
#[test]
fn a_passed_task_waits_to_be_accepted_and_merged_until_each_is_done() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: in_review");
    for s in [B, C] {
        ok(h.seat(s, &file(&item, "review", "fine", "r1")));
    }
    let both = of(&[("accept", &item), ("merge", &item)]);
    assert_eq!(waits(&h, "dfp_1"), both);
    let kept = crate::dev_flow_afterclean::keep_merged(&h.db, &item, &"1".repeat(40), AT);
    assert_eq!(kept, Some(true), "precondition: merged");
    let left = of(&[("accept", &item)]);
    assert_eq!(waits(&h, "dfp_1"), left, "reason: merged_still_asked");
    let body = accept(&item, VERDICT_OK, "v1");
    let t = asked(h.page(&body));
    ok(h.page(&with_ticket(&body, &t)));
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: done_still_asked");
    // WTG6 all of it done and a rollback stopped: the project is under 等你, its station 完成
    assert_eq!(on_board(&h, "dfp_1")["tab"], "done", "precondition: done");
    let stopped = wait("dfy_1", WAIT_ROLLBACK, Some(&item));
    assert!(h.db.put_wait(stopped).expect("wait").1);
    let row = on_board(&h, "dfp_1");
    assert_eq!(row["tab"], "waiting", "reason: done_and_not_seen");
    assert_eq!(row["station_now"], "done");
}

// WTG7 (afb95 on 91bba8274 L1) a writer with no copy off a seat's folder is never merged here;
// one of which too little was written is asked for as any; a store not read is no list
#[test]
fn work_that_cannot_be_merged_here_is_not_said_to_be_merged() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    for s in [B, C] {
        ok(h.seat(s, &file(&item, "review", "fine", "r1")));
    }
    let row = FolderRow {
        id: "dfw_1".to_owned(),
        project: "dfp_1".to_owned(),
        folder: "/f".to_owned(),
        owner: D.to_owned(),
        by: BY.to_owned(),
        at: AT.to_owned(),
        left: "{}".to_owned(),
    };
    let moment = h.db.folder_moment("dfp_1").expect("moment");
    assert!(h.db.folder_put(row, None, &moment).expect("put"));
    let snap = h.db.snapshot().expect("snapshot");
    let said = |off: Result<String, Not>| {
        let p = Project::read(&h.db, &snap, "dfp_1").expect("read");
        let p = p.expect("reason: no_project");
        let all = p.for_person(&|_| Ok(off.clone())).expect("said");
        let words: Vec<&str> = all.iter().map(|(why, _)| why.as_str()).collect();
        words.join(",")
    };
    assert_eq!(said(Ok(D.to_owned())), "merge");
    assert_eq!(said(Ok(B.to_owned())), "merge_not_here");
    let shared = said(Err(Not::Another));
    assert_eq!(shared, "merge_not_here", "reason: a_press_that_fails");
    assert_eq!(said(Err(Not::Unread)), "merge", "reason: guessed");
    let p = Project::read(&h.db, &snap, "dfp_1").expect("read");
    let p = p.expect("reason: no_project");
    let gone = p.for_person(&|_| Err(StoreError::Invalid("x")));
    assert!(gone.is_err(), "reason: unread_is_nothing");
}

// WTG2 what another task needs and nobody writes, or too few review, is the person's to name; with
// nobody waiting for it, it is not asked for
#[test]
fn somebody_to_write_or_review_is_asked_for_where_it_is_waited_for() {
    let h = here();
    let p = h.project();
    let pear = h.another("Pear", &[], &[]);
    assert_eq!(waits(&h, &p), of(&[]), "reason: asked_for_nobody");
    let yam = h.another("Yam", &[C], &[]);
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&yam, &pear, true, "n1")));
    assert_eq!(waits(&h, &p), of(&[("assign_writer", &pear)]));
    ok(h.page(&assign(&pear, "write", A, "w1")));
    ok(h.page(&assign(&pear, "review", B, "r1")));
    assert_eq!(waits(&h, &p), of(&[]), "reason: a_writer_is_named");
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
    let few = of(&[("assign_reviewers", &pear)]);
    assert_eq!(waits(&h, &p), few, "reason: said_twice_or_not");
    ok(h.page(&assign(&pear, "review", D, "r2")));
    assert_eq!(waits(&h, &p), of(&[]));
}

// WTG3 a task put aside while it is written holds its seat's next claim: bring it back
#[test]
fn a_task_put_aside_in_hand_is_asked_for_while_it_holds_another() {
    let h = here();
    let p = h.project();
    let pear = h.another("Pear", &[A], &[B, C]);
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    let msgs = crate::messages::scratch_db();
    let body = json!({
        "type": crate::dev_flow_split::ITEM_DEFER,
        "item": pear,
        "tree_rev": tree_rev_of(&h, &p),
        "running_ok": true,
        "idem_key": "o1",
    });
    ok(h.split(&msgs, &body));
    assert_eq!(waits(&h, &p), of(&[]), "reason: it_holds_nothing");
    h.another("Fig", &[A], &[B, C]);
    assert_eq!(waits(&h, &p), of(&[("put_aside", &pear)]));
}

// WTG4 a question of 等你 is listed with its id, at the station it is answered at; answered or of
// an item put aside it is not; a wait for the disk only once the person alone looks again; a
// draft until it is confirmed
#[test]
fn what_has_a_row_of_its_own_is_listed_from_that_row() {
    let h = here();
    let item = h.item(&[], &[]);
    for w in [
        wait("dfy_1", WAIT_USAGE_80, None),
        wait("dfy_2", WAIT_ROLLBACK, Some(&item)),
    ] {
        assert!(h.db.put_wait(w).expect("wait").1);
    }
    let v = listed(&h, "dfp_1");
    assert_eq!(v["n"], json!({ "dev": 2 }), "reason: station");
    assert_eq!(v["waiting"][0]["id"], "dfy_1", "reason: cannot_be_answered");
    let mark = |id: &str, state: &str| ResourceMark {
        id: id.to_owned(),
        item: item.clone(),
        state: state.to_owned(),
        from_cell: "claim".to_owned(),
        to_cell: "code".to_owned(),
        who: A.to_owned(),
        need: 9,
        free: Some(1),
        since_ms: 1,
        at: AT.to_owned(),
    };
    let has = |kind: &str| waits(&h, "dfp_1").iter().any(|(k, _)| k == kind);
    assert!(h.db.add_mark(mark("m1", MARK_WAITING), None).expect("mark"));
    assert!(!has("space"), "reason: it_looks_by_itself");
    let after = Some("m1".to_owned());
    assert!(h.db.add_mark(mark("m2", MARK_ASKED), after).expect("mark"));
    assert!(has("space"), "reason: asked_and_not_said");
    ok(h.page(&skip(&item, 1, "later", "s1")));
    let left = waits(&h, "dfp_1");
    assert_eq!(left, of(&[("usage_80", &String::new())]), "reason: aside");
    let d = DraftRow {
        id: "dfd_1".to_owned(),
        project: "dfp_1".to_owned(),
        version: 0,
        rows_json: String::new(),
        sha256: String::new(),
        made_at: AT.to_owned(),
        lock: None,
    };
    let key = key_of(PAGE, "m".to_owned(), "m".to_owned(), AT);
    let rows = |_: &[_]| ("[]".to_owned(), "a".repeat(64));
    let made = h.db.make_draft(d, key, rows, |d| d.id.clone());
    made.expect("draft");
    let v = listed(&h, "dfp_1");
    assert_eq!(v["n"]["draft"], 1, "reason: not_confirmed");
    assert_eq!(v["at"], "draft");
}

// WTG8 where the page stops: the talk with nothing yet, the items made by hand, the work once a
// step moved, 完成 at the end; how many work now
#[test]
fn a_project_is_opened_where_it_stands() {
    let h = here();
    let other = second_project(&h);
    let at = |p: &str| listed(&h, p)["at"].clone();
    assert_eq!(at(&other), "talk", "reason: nothing_yet");
    ok(h.page(&add(&other, "Plum", "i2")));
    assert_eq!(at(&other), "split", "reason: by_hand");
    let item = h.item(&[A], &[B, C]);
    assert_eq!(at("dfp_1"), "split");
    assert_eq!(listed(&h, "dfp_1")["working"], 0);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(listed(&h, "dfp_1")["at"], "dev", "reason: begun");
    let work = NewSpan {
        id: "s9".to_owned(),
        run: format!("{}{item}", crate::dev_flow_api::RUN_PREFIX),
        cell: "code".to_owned(),
        who: format!("seat:{B}"),
        kind: "work".to_owned(),
        start_at: AT.to_owned(),
        ended: None,
    };
    let before = listed(&h, "dfp_1")["working"].as_u64();
    h.db.open_span(work).expect("span");
    let now = listed(&h, "dfp_1")["working"].as_u64();
    assert_eq!(now, before.map(|n| n + 1), "reason: nobody_at_work");
}

// WTG5 what cannot be read is said by its name and never 0; the other projects are listed as ever
#[test]
fn a_project_not_read_is_said_and_the_others_are_listed() {
    let h = here();
    let p = h.project();
    let other = second_project(&h);
    let fig = h.another("Fig", &[A], &[B, C]);
    ok(h.seat(A, &file(&fig, "claim", "mine", "c1")));
    let row = FolderRow {
        id: "dfw_1".to_owned(),
        project: p.clone(),
        folder: "/f".to_owned(),
        owner: D.to_owned(),
        by: BY.to_owned(),
        at: AT.to_owned(),
        left: "{}".to_owned(),
    };
    let moment = h.db.folder_moment(&p).expect("moment");
    assert!(h.db.folder_put(row, None, &moment).expect("put"));
    let v = listed(&h, &p);
    assert_eq!(v["unreadable"], "work", "reason: unread_unsaid {v}");
    assert!(v.get("total").is_none(), "reason: unread_is_0");
    let board = on_board(&h, &p);
    assert_eq!(board["unreadable"], "work");
    assert!(board.get("waiting_total").is_none(), "reason: unread_is_0");
    assert_eq!(waits(&h, &other), of(&[]));
}

/// Ten projects of twenty tasks, how long the board takes (3.3.5 r3a: 50 ms, a release build).
#[test]
#[ignore = "measured by hand: cargo test --release"]
fn the_board_of_200_tasks_is_timed() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    for n in 0..10 {
        let b = json!({
            "type": crate::dev_flow::CREATE, "name": format!("P{n}"), "idem_key": format!("p{n}"),
        });
        let (id, at) = (format!("dfp_{n}"), AT.to_owned());
        let opened = Ok(h.db.clone());
        crate::dev_flow::create_answer(true, opened, &h.store, PAGE, &b, id.clone(), at)
            .expect("create");
        h.quiet_book(&id, aib_store::flow::RULEBOOK_FAST);
        let mut before: Option<String> = None;
        for t in 0..20 {
            let k = format!("{n}-{t}");
            let item = id_of(h.page(&add(&id, &format!("T{t}"), &format!("i{k}"))));
            ok(h.page(&assign(&item, "write", [A, B][t % 2], &format!("w{k}"))));
            if let Some(b) = before.replace(item.clone()) {
                ok(h.split(&msgs, &need(&item, &b, true, &format!("n{k}"))));
            }
        }
    }
    let begun = std::time::Instant::now();
    ok(board_answer(true, Ok(h.db.clone()), &h.store));
    let ms = begun.elapsed().as_millis();
    println!("board of 200 tasks: {ms} ms");
    assert!(ms < 50, "reason: slow {ms} ms");
}
