//! FLOW 3.3.5 (做法 r3 M2, r3a, r3b): what waits for the person, listed for one project and counted
//! on the board by the one function.

use super::called::{above, follows_with, hands_in, need, put, read_by_two, xigua_merged};
use super::*;
use crate::dev_flow_board::{board_answer, waiting_answer};
use crate::dev_flow_folder::Not;
use crate::dev_flow_now::Project;
use crate::dev_flow_steps::{SeatCopy, REVIEW_PERSON};
use aib_store::flow::folders::FolderRow;
use aib_store::flow::{
    DraftLock, DraftRow, GoRow, NewSpan, NewSummary, NewTeamPlan, ResourceMark, StepRow, StepWrite,
    SummaryRound, WaitRow, MARK_ASKED, MARK_WAITING, WAIT_KINDS, WAIT_ROLLBACK,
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
    every_seat_finds_its_wait(h);
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    rows.iter()
        .map(|r| (word(&r["kind"]), word(&r["item"])))
        .collect()
}

/// aeb5c on 91bba8274 M1: what a seat is told the person is to do is on a project's list. A
/// rollback that runs, and a seat with no copy of its own, are on none.
fn every_seat_finds_its_wait(h: &Here) {
    let v = ok(board_answer(true, Ok(h.db.clone()), &h.store));
    let all = v["projects"].as_array().expect("projects").clone();
    if all.iter().any(|p| !p["unreadable"].is_null()) {
        return;
    }
    let mut kinds = Vec::new();
    for p in &all {
        let of = p["waiting"].as_object().expect("reason: no_counts");
        let there = of.iter().filter(|(_, n)| **n != json!(0));
        kinds.extend(there.map(|(k, _)| k.clone()));
    }
    for s in [A, B, C, D] {
        let now = h.now(s);
        let why = now["why"].as_str().unwrap_or_default();
        if now["waits"] != "person" || ["rollback_running", "no_copy_of_its_own"].contains(&why) {
            continue;
        }
        let is = |k: &String| {
            let asks = k == "guard" || WAIT_KINDS.contains(&k.as_str());
            k == why || why == "answer" && asks
        };
        assert!(kinds.iter().any(is), "reason: {s}_waits_for_{why}_unlisted");
    }
}

/// `seat`'s copy came off the folder of the seat `owner`, as aibd writes it at the open.
fn came_from(h: &Here, seat: &str, owner: &str) {
    let code = crate::seats::seat_code(owner);
    let by = json!({ "repo": format!("with:{code}"), "with_seat_id": owner });
    let opened = NewEvent {
        event_id: format!("evt_{seat}"),
        aggregate_type: "seat".to_owned(),
        aggregate_id: seat.to_owned(),
        sequence: 0,
        event_type: "seat.opened".to_owned(),
        correlation_id: None,
        occurred_at: AT.to_owned(),
        payload: json!({ "opened_by": by }),
    };
    h.store.append_next(opened).expect("opened");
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
// waits no more. 合回 comes first, and one accepted before it is merged is still to be merged: its
// files are in its writer's own copy, and nobody would say so (Andy's walk, 2026-12-23)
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
    let both = of(&[("merge", &item), ("accept", &item)]);
    assert_eq!(waits(&h, "dfp_1"), both, "reason: accepted_before_merged");
    let body = accept(&item, VERDICT_OK, "v1");
    let t = asked(h.page(&body));
    ok(h.page(&with_ticket(&body, &t)));
    let left = of(&[("merge", &item)]);
    assert_eq!(waits(&h, "dfp_1"), left, "reason: left_in_the_writers_copy");
    let kept = crate::dev_flow_afterclean::keep_merged(&h.db, &item, &"1".repeat(40), AT);
    assert_eq!(kept, Some(true), "precondition: merged");
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: done_still_asked");
    // WTG6 all of it done and a rollback stopped: the project is under 等你, its station 完成
    assert_eq!(on_board(&h, "dfp_1")["tab"], "done", "precondition: done");
    let stopped = wait("dfy_1", WAIT_ROLLBACK, Some(&item));
    assert!(h.db.put_wait(stopped).expect("wait").1);
    let row = on_board(&h, "dfp_1");
    assert_eq!(row["tab"], "waiting", "reason: done_and_not_seen");
    assert_eq!(row["station_now"], "done");
}

// WTG30 (the whole walk, 2026-12-23) a task passed by its two waits for no yes while a review of
// another of its small item is out: the act refuses it then. One alone in its small item waits
// for nothing more
#[test]
fn a_task_is_accepted_once_the_reviews_of_its_small_item_are_in() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, A]);
    let alone = read_by_two(&h, "Nuts", &[C]).remove(0);
    for (seat, x) in [(A, &t[0]), (A, &t[1]), (C, &alone)] {
        hands_in(&h, seat, x);
    }
    let passes = |s: &str, x: &str| {
        ok(h.seat(s, &file(x, "review", "fine", &format!("{s}-{x}"))));
    };
    passes(B, &t[1]);
    for s in [B, D] {
        passes(s, &t[0]);
        passes(s, &alone);
    }
    let accepts = || -> Vec<String> {
        let all = waits(&h, "dfp_1").into_iter();
        all.filter(|(k, _)| k == "accept").map(|(_, i)| i).collect()
    };
    let yes = accept(&t[0], VERDICT_OK, "v1");
    let no = code(&h.page(&yes)).1;
    assert_eq!(no, "not_waiting_on_this", "precondition");
    let now = [alone.clone()];
    assert_eq!(accepts(), now, "reason: asked_for_what_is_refused");
    passes(D, &t[1]);
    let mut all = accepts();
    all.sort();
    let mut every = vec![t[0].clone(), t[1].clone(), alone];
    every.sort();
    assert_eq!(all, every, "reason: not_asked_for");
    asked(h.page(&yes));
}

// WTG9 合回 of a task is not asked for while an earlier one of the same seat, sent back, is not
// passed again: one branch holds both, so the press would be refused (the walk of a whole
// project, 2026-12-23); another seat's waits for nothing, and all are asked for once it is passed
#[test]
fn a_merge_that_would_bring_work_sent_back_is_not_asked_for() {
    let (h, _hands, _keeper) = here_timed();
    let p = h.project();
    let names = [("Pear", A), ("Yam", A), ("Fig", D)];
    let [pear, yam, fig] = names.map(|(t, by)| h.another(t, &[by], &[B, C]));
    let hand_in = |by: &str, item: &str, n: &str| {
        ok(h.seat(by, &file(item, "done", DONE_TEXT, &format!("d{n}{item}"))));
    };
    let pass = |item: &str, by: &[&str], n: &str| {
        for s in by {
            ok(h.seat(s, &file(item, "review", "fine", &format!("r{n}{item}"))));
        }
    };
    for (item, by) in [(&pear, A), (&yam, A), (&fig, D)] {
        ok(h.seat(by, &file(item, "claim", "mine", &format!("c{item}"))));
        hand_in(by, item, "1");
    }
    pass(&pear, &[B], "1");
    ok(h.seat(C, &fail(&pear, "f1")));
    pass(&yam, &[B, C], "1");
    pass(&fig, &[B, C], "1");
    let merges = || {
        let all = waits(&h, &p).into_iter().filter(|(k, _)| k == "merge");
        let mut all: Vec<String> = all.map(|(_, i)| i).collect();
        all.sort();
        all
    };
    assert_eq!(
        merges(),
        std::slice::from_ref(&fig),
        "reason: a_press_that_is_refused"
    );
    hand_in(A, &pear, "2");
    assert_eq!(
        merges(),
        std::slice::from_ref(&fig),
        "reason: not_passed_again_yet"
    );
    pass(&pear, &[B, C], "2");
    let mut every = [pear, yam, fig];
    every.sort();
    assert_eq!(merges(), every, "reason: never_asked_for");
}

// WTG7 (afb95 on 91bba8274 L1) a writer with no copy off a seat's folder is never merged here;
// one of which too little was written is asked for as any; a store not read is no list; a seat that
// waits for it is why the 要先有 is said of it, once (aeb5c on b21db0038 L3)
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
    let said_of = |off: &dyn Fn(&str) -> Result<String, Not>| {
        let snap = h.db.snapshot().expect("snapshot");
        let p = Project::read(&h.db, &snap, "dfp_1").expect("read");
        let p = p.expect("reason: no_project");
        let all = p.for_person(&|s| Ok(off(s))).expect("said");
        let words: Vec<&str> = all.iter().map(|(why, _)| why.as_str()).collect();
        words.join(",")
    };
    let said = |off: Result<String, Not>| said_of(&|_| off.clone());
    assert_eq!(said(Ok(D.to_owned())), "merge");
    assert_eq!(said(Ok(B.to_owned())), "cannot_merge");
    let shared = said(Err(Not::Another));
    assert_eq!(shared, "cannot_merge", "reason: a_press_that_fails");
    assert_eq!(said(Err(Not::Unread)), "merge", "reason: guessed");
    let yam = h.another("Yam", &[D], &[]);
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&yam, &item, true, "n1")));
    let waited = said_of(&|s| {
        if s == D {
            Ok(D.to_owned())
        } else {
            Err(Not::Another)
        }
    });
    assert_eq!(waited, "merge_not_here", "reason: said_twice_or_not");
    let snap = h.db.snapshot().expect("snapshot");
    let p = Project::read(&h.db, &snap, "dfp_1").expect("read");
    let p = p.expect("reason: no_project");
    let gone = p.for_person(&|_| Err(StoreError::Invalid("x")));
    assert!(gone.is_err(), "reason: unread_is_nothing");
}

// WTG10 (review of 0031 M1) one accepted that can never be merged here waits for nothing: another
// writer named changes nothing of it. One that can be merged is asked for all the same
#[test]
fn work_accepted_and_never_to_be_merged_here_is_not_asked_for() {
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
    let said = |owner: &str| {
        let snap = h.db.snapshot().expect("snapshot");
        let p = Project::read(&h.db, &snap, "dfp_1").expect("read");
        let p = p.expect("reason: no_project");
        let all = p.for_person(&|_| Ok(Ok(owner.to_owned()))).expect("said");
        let words: Vec<&str> = all.iter().map(|(why, _)| why.as_str()).collect();
        words.join(",")
    };
    assert_eq!(said(B), "cannot_merge", "precondition: not from here");
    let body = accept(&item, VERDICT_OK, "v1");
    let t = asked(h.page(&body));
    ok(h.page(&with_ticket(&body, &t)));
    assert_eq!(said(B), "", "reason: nothing_ends_it");
    assert_eq!(said(D), "merge", "reason: left_in_the_writers_copy");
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

// WTG3a (the long walk's seed 17) the same when it is sent back to 寫做法: its seat is told it waits
// for the person and why, and once it is back, it is called to it
#[test]
fn a_plan_put_aside_holds_the_next_claim_and_its_seat_is_told() {
    let h = here();
    let p = h.project();
    let pear = h.another("Pear", &[A], &[B, C]);
    h.quiet_book(&p, GENERAL);
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.seat(B, &fail(&pear, "f1")));
    assert_eq!(h.cell(&pear).as_deref(), Some(PLAN), "precondition");
    h.another("Fig", &[A], &[B, C]);
    let msgs = crate::messages::scratch_db();
    let body = json!({
        "type": crate::dev_flow_split::ITEM_DEFER,
        "item": pear,
        "tree_rev": tree_rev_of(&h, &p),
        "running_ok": true,
        "idem_key": "o1",
    });
    ok(h.split(&msgs, &body));
    let now = h.now(A);
    let said = (&now["waits"], &now["why"]);
    assert_eq!(said, (&json!("person"), &json!("put_aside")), "{now}");
    assert_eq!(waits(&h, &p), of(&[("put_aside", &pear)]));
    put(&h, &msgs, crate::dev_flow_split::ITEM_UNDEFER, &pear, "o2");
    let now = h.now(A);
    let said = (&now["do"], &now["item"]);
    assert_eq!(said, (&json!(DO_CLAIM), &json!(pear)), "{now}");
    assert_eq!(waits(&h, &p), of(&[]), "reason: asked_for_still");
}

// WTG4 a question of 等你 is listed with its id, at the station it is answered at; answered or of
// an item put aside it is not; a wait for the disk only once the person alone looks again, of
// the cell it is in; one of a kind this build does not know is said to be of a later AIB
#[test]
fn what_has_a_row_of_its_own_is_listed_from_that_row() {
    let h = here();
    let item = h.item(&[], &[]);
    let later = "of_a_later_aib";
    let kinds: Vec<&str> = WAIT_KINDS.into_iter().chain([later]).collect();
    for k in &kinds {
        let of = (*k == WAIT_ROLLBACK).then_some(&item);
        let w = wait(&format!("dfy_{k}"), k, of);
        assert!(h.db.put_wait(w).expect("wait").1);
    }
    let v = listed(&h, "dfp_1");
    assert_eq!(v["n"], json!({ "dev": 6 }), "reason: station");
    for (i, k) in kinds.iter().enumerate() {
        let row = &v["waiting"][i];
        let said = if *k == later { "of_a_later_aib" } else { *k };
        assert_eq!(row["kind"], json!(said), "reason: {k}_unsaid");
        assert_eq!(row["station"], "dev");
        let id = json!(format!("dfy_{k}"));
        assert_eq!(row["id"], id, "reason: cannot_be_answered");
    }
    let mark = |id: &str, state: &str, from: &str| ResourceMark {
        id: id.to_owned(),
        item: item.clone(),
        state: state.to_owned(),
        from_cell: from.to_owned(),
        to_cell: "code".to_owned(),
        who: A.to_owned(),
        need: 9,
        free: Some(1),
        since_ms: 1,
        at: AT.to_owned(),
    };
    let has = |kind: &str| waits(&h, "dfp_1").iter().any(|(k, _)| k == kind);
    let marked = |m: ResourceMark, after: Option<&str>| {
        let put = h.db.add_mark(m, after.map(str::to_owned));
        assert!(put.expect("mark"));
    };
    marked(mark("m1", MARK_WAITING, "claim"), None);
    assert!(!has("space"), "reason: it_looks_by_itself");
    marked(mark("m2", MARK_ASKED, "claim"), Some("m1"));
    assert!(has("space"), "reason: asked_and_not_said");
    marked(mark("m3", MARK_ASKED, "code"), Some("m2"));
    assert!(!has("space"), "reason: of_a_cell_it_is_not_in");
    ok(h.page(&skip(&item, 1, "later", "s1")));
    assert!(!has("rollback_stopped"), "reason: aside");
    assert_eq!(waits(&h, "dfp_1").len(), 5);
}

/// A draft `id` of the project's, made at `at`.
fn drafted(h: &Here, id: &str, at: &str) {
    let d = DraftRow {
        id: id.to_owned(),
        project: "dfp_1".to_owned(),
        version: 0,
        rows_json: String::new(),
        sha256: String::new(),
        made_at: at.to_owned(),
        lock: None,
    };
    let key = key_of(PAGE, id.to_owned(), id.to_owned(), AT);
    let rows = |_: &[_]| ("[]".to_owned(), "a".repeat(64));
    let made = h.db.make_draft(d, key, rows, |d| d.id.clone());
    made.expect("draft");
}

// WTG9 (aeb5c on 91bba8274 L2, on b21db0038 L1) a draft waits until it is confirmed, or the work
// was begun without it; one made since the work began waits however many steps follow
#[test]
fn a_draft_waits_until_the_work_goes_on_without_it() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let has = || waits(&h, "dfp_1") == of(&[("draft", &String::new())]);
    drafted(&h, "dfd_1", "2026-12-10T09:00:00.000Z");
    assert!(has(), "reason: not_confirmed");
    assert_eq!(listed(&h, "dfp_1")["n"]["draft"], 1);
    assert_eq!(listed(&h, "dfp_1")["at"], "draft");
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: went_on_without_it");
    drafted(&h, "dfd_2", "2026-12-12T09:00:00.000Z");
    assert!(has(), "reason: made_since_and_unsaid");
    steps_on(&h, &item, "dfm_9", "code", "2026-12-12T10:00:00.000Z");
    assert!(has(), "reason: gone_at_the_next_step");
}

/// A round of the project's summary, and its summary `id`.
fn summed(h: &Here, id: &str) {
    let round = SummaryRound {
        id: format!("round_{id}"),
        project: "dfp_1".to_owned(),
        breakdown_version: 0,
        tree_rev: 1,
        brands_json: "[]".to_owned(),
        chars: 0,
        input_text: String::new(),
        aib_json: "[]".to_owned(),
        due_unix: 0,
        who: PAGE.to_owned(),
        at: AT.to_owned(),
    };
    let key = key_of(PAGE, format!("k_{id}"), id.to_owned(), AT);
    let begun = h.db.start_summary(round, key, kept, |r| r.id.clone());
    assert!(matches!(begun.expect("round"), Wrote::New(_)));
    let s = NewSummary {
        id: id.to_owned(),
        round: format!("round_{id}"),
        rows_json: "[]".to_owned(),
        headline: String::new(),
        at: AT.to_owned(),
    };
    let done = h.db.finish_summary(s).expect("summary");
    assert!(done.is_some(), "reason: no_summary");
}

// WTG10 the last summary waits until the person begins with it, or the work is begun without
#[test]
fn a_summary_waits_until_the_work_is_begun() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let one = of(&[("summary", &String::new())]);
    summed(&h, "dfs_1");
    assert_eq!(waits(&h, "dfp_1"), one);
    assert_eq!(listed(&h, "dfp_1")["n"], json!({ "team": 1 }));
    let go = GoRow {
        id: "dfg_1".to_owned(),
        summary: "dfs_1".to_owned(),
        seen: 0,
        who: PAGE.to_owned(),
        at: AT.to_owned(),
    };
    let key = key_of(PAGE, "g1".to_owned(), "g1".to_owned(), AT);
    let went = h.db.summary_go(go, key, kept, |g| g.id.clone());
    assert!(matches!(went.expect("go"), Wrote::New(_)));
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: begun_by_the_press");
    summed(&h, "dfs_2");
    assert_eq!(waits(&h, "dfp_1"), one, "reason: another_summary");
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let left = waits(&h, "dfp_1");
    assert_eq!(left, of(&[]), "reason: begun_without_the_press");
}

// WTG19 (001c4 on 55e755936, the long walk's seed 5) its plan in review and its writer taken off:
// nobody is called to a review that is refused, the person is asked who writes it; one named, the
// review is called and taken
#[test]
fn a_plan_nobody_writes_waits_for_a_writer_not_for_its_review() {
    let h = here();
    let p = h.project();
    h.quiet_book(&p, GENERAL);
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(h.cell(&item).as_deref(), Some(REVIEW_PLAN));
    assert_eq!(h.now(B)["do"], DO_REVIEW, "precondition: not_called");
    let mut off = assign(&item, "write", A, "x1");
    off["cancel"] = json!(true);
    ok(h.page(&off));
    assert_ne!(h.now(B)["do"], DO_REVIEW, "reason: called_and_refused");
    let who = of(&[("assign_writer", &item)]);
    assert_eq!(waits(&h, &p), who, "reason: nobody_is_asked_who_writes");
    // filed all the same (called just before): refused as it is
    let no = h.seat(B, &file(&item, "review", "a plan", "r0"));
    assert_eq!(code(&no).1, "no_writer", "reason: said_to_be_the_author");
    ok(h.page(&assign(&item, "write", C, "x2")));
    assert_eq!(waits(&h, &p), of(&[]), "reason: a_writer_is_named");
    assert_eq!(h.now(B)["do"], DO_REVIEW, "reason: not_called_again");
    ok(h.seat(B, &file(&item, "review", "a plan", "r1")));
}

// WTG11 (18992 on 91bba8274 M1) once the project is begun, a task nobody is named to write stands
// still though nobody waits for it: the first of them, one row; before it is begun, none
#[test]
fn work_nobody_writes_is_asked_for_once_the_project_is_begun() {
    let h = here();
    let p = h.project();
    let pear = h.another("Pear", &[A], &[B, C]);
    let fig = h.another("Fig", &[], &[]);
    let yam = h.another("Yam", &[], &[]);
    assert_eq!(waits(&h, &p), of(&[]), "reason: not_begun");
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    let first = of(&[("assign_writer", &fig)]);
    assert_eq!(waits(&h, &p), first, "reason: it_stands_still_unsaid");
    ok(h.page(&assign(&fig, "write", C, "w1")));
    assert_eq!(waits(&h, &p), of(&[("assign_writer", &yam)]));
    ok(h.page(&skip(&yam, 1, "later", "s1")));
    assert_eq!(waits(&h, &p), of(&[]), "reason: put_aside");
}

// WTG12 a task in hand another seat was named to write since holds the first one's next claim:
// take it off; with nothing else to claim it holds nothing
#[test]
fn a_task_given_to_another_is_asked_for_while_it_holds_its_first() {
    let h = here();
    let p = h.project();
    let pear = h.another("Pear", &[A], &[B, D]);
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.page(&assign(&pear, "write", C, "w1")));
    assert_eq!(waits(&h, &p), of(&[]), "reason: it_holds_nothing");
    h.another("Fig", &[A], &[B, D]);
    assert_eq!(h.now(A)["why"], "take_off_writer", "precondition: held");
    assert_eq!(waits(&h, &p), of(&[("take_off_writer", &pear)]));
    ok(h.page(&cancel(&pear, "write", A, "x1")));
    assert_eq!(waits(&h, &p), of(&[]), "reason: taken_off_and_asked");
}

// WTG13 what is needed has nothing to do under it, or the needs go round (a task moved under what
// waits for it): the person's, where the claim waits
#[test]
fn needs_that_can_never_be_met_are_the_persons() {
    let h = here();
    let p = h.project();
    let msgs = crate::messages::scratch_db();
    let pear = h.another("Pear", &[], &[]);
    let yam = h.another("Yam", &[A], &[]);
    ok(h.split(&msgs, &need(&yam, &pear, true, "n1")));
    put(&h, &msgs, crate::dev_flow_split::ITEM_DEFER, &pear, "d1");
    assert_eq!(waits(&h, &p), of(&[("needs_empty", &pear)]));
    put(&h, &msgs, crate::dev_flow_split::ITEM_UNDEFER, &pear, "u1");
    let fig = h.another("Fig", &[], &[]);
    ok(h.split(&msgs, &need(&fig, &yam, true, "n2")));
    let rev = tree_rev_of(&h, &p);
    ok(h.page(&move_to(&fig, Some(pear.as_str()), 1, rev, "m1")));
    assert_eq!(h.now(A)["why"], "needs_round", "precondition: a_round");
    assert_eq!(waits(&h, &p), of(&[("needs_round", &yam)]));
}

// WTG14 a 你審 cell the work came to is answered by the person, once its reviews are in
#[test]
fn the_persons_own_review_is_listed_when_the_work_is_there() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A]);
    let by_me = review_cell("by_me", REVIEW_PERSON);
    follows_with(&h, &above(&h, &t[0]), "review_other", by_me);
    hands_in(&h, A, &t[0]);
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: in_review");
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let there = h.cell(&t[0]);
    assert_eq!(there.as_deref(), Some("by_me"), "precondition: walked");
    assert_eq!(waits(&h, "dfp_1"), of(&[("answer", &t[0])]));
}

// WTG15 (aeb5c on 91bba8274 M1) what a seat needs was merged, into another folder than the one its
// copy came off: it is told so, and the list says the same, never 合回
#[test]
fn work_merged_into_another_folder_is_listed_as_the_seat_is_told() {
    let (h, x, _) = xigua_merged();
    let of_two = [(A, B, "/one"), (C, D, "/two")];
    for (s, owner, _) in of_two {
        came_from(&h, s, owner);
    }
    let copy = |(s, _, f): (&str, &str, &str)| (s.to_owned(), SeatCopy::Of(f.into()));
    *h.notes.copies.lock().expect("copies") = of_two.map(copy).to_vec();
    assert_eq!(h.now(A)["why"], "merge_not_here", "precondition: apart");
    let both = of(&[("merge_not_here", &x), ("accept", &x)]);
    assert_eq!(waits(&h, "dfp_1"), both);
}

// WTG16 (aeb5c on 91bba8274 M1) with no 審成果 in its rulebook nobody is called to review it, so
// 合回 is never lit: the seat that needs it is not told to have it pressed, nor is the person. Its
// 驗收 waits for the person all the same, once its small item is all handed in (aeb5c on b21db0038
// M1)
#[test]
fn work_nobody_is_called_to_review_is_not_asked_to_be_merged() {
    let h = here();
    let p = h.project();
    h.quiet_book(&p, GENERAL);
    let mut cells = h.cells();
    cells.retain(|c| c["key"] != "review_plan" && c["key"] != "review_other");
    ok(h.page(&rb_edit(1, &cells, "e1")));
    let pear = h.another("Pear", &[C], &[B, D]);
    let yam = h.another("Yam", &[A], &[]);
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&yam, &pear, true, "n1")));
    hands_in(&h, C, &pear);
    assert_eq!(h.cell(&pear).as_deref(), Some(LOOKBACK), "precondition: 1");
    assert!(h.on(B).is_empty() && h.on(D).is_empty(), "precondition: 2");
    assert_eq!(h.now(A)["why"], "merge_not_here", "reason: told_to_press");
    let both = of(&[("merge_not_here", &pear), ("accept", &pear)]);
    assert_eq!(waits(&h, &p), both, "reason: nobody_asked_to_accept");
    h.accepted(&pear, "v1");
    assert_eq!(waits(&h, &p), of(&[("merge_not_here", &pear)]));
    let (_, t) = h.minor("Fruit", &[D, C]); // B reviews both
    let to_accept = || {
        let all = waits(&h, &p).into_iter();
        let one = all.filter(|(k, _)| k == "accept").map(|(_, i)| i);
        one.collect::<Vec<String>>()
    };
    hands_in(&h, D, &t[0]);
    assert!(to_accept().is_empty(), "reason: before_the_other_handed_in");
    hands_in(&h, C, &t[1]);
    assert_eq!(to_accept(), t, "reason: all_handed_in");
}

// WTG18 (afb95 on b21db0038 L1) a task in a cell only a later AIB knows is said to be so, to the
// seat and to the person; its small item's 驗收 is not asked for and not taken
#[test]
fn work_in_a_cell_of_a_later_aib_is_not_accepted_for_it() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    hands_in(&h, A, &item);
    for s in [B, C] {
        ok(h.seat(s, &file(&item, "review", "fine", "r1")));
    }
    steps_on(&h, &item, "dfm_9", "cell_of_tomorrow", AT);
    let all = waits(&h, "dfp_1");
    let asks = |k: &str| all.contains(&(k.to_owned(), item.clone()));
    assert!(asks("of_a_later_aib"), "reason: unsaid {all:?}");
    assert!(!asks("answer") && !asks("accept"), "reason: {all:?}");
    assert_eq!(h.now(A)["why"], "of_a_later_aib");
    let r = h.page(&accept(&item, VERDICT_OK, "v1"));
    let held = (StatusCode::CONFLICT, "not_waiting_on_this".to_owned());
    assert_eq!(code(&r), held, "reason: accepted_past_it");
}

// WTG17 (aeb5c, 18992 on 91bba8274) a cell a seat proposed is answered once, so it waits in one
// project: that of its item that moved last, with none moved the one it was named on last, to write
// or to review it; one put aside only when there is no other (18992 on b21db0038 L1)
#[test]
fn a_proposal_of_a_seat_in_two_projects_waits_in_one() {
    let h = here();
    let other = second_project(&h);
    let item = h.item(&[A], &[B, C]);
    let plum = id_of(h.page(&add(&other, "Plum", "i2")));
    ok(h.page(&assign(&plum, "write", A, "w2")));
    let fig = id_of(h.page(&add(&other, "Fig", "i3")));
    ok(h.page(&assign(&item, "review", D, "r3")));
    ok(h.page(&assign(&fig, "write", D, "w3")));
    for (n, s) in [A, D, "seat_on_nothing"].into_iter().enumerate() {
        let q = aib_store::flow::custom::ProposalRow {
            id: format!("dfq_{n}"),
            seat: s.to_owned(),
            body_json: "{}".to_owned(),
            sha256: "a".repeat(64),
            at_ms: 1,
            at: AT.to_owned(),
        };
        let key = key_of(s, format!("q{n}"), format!("q{n}"), AT);
        let limits = crate::dev_flow_custom::PROPOSALS;
        let put = h.db.custom_propose(q, limits, key, kept, |q| q.id.clone());
        assert!(matches!(put.expect("proposal"), Wrote::New(_)));
    }
    let nothing = String::new();
    let one = of(&[("custom_proposal", &nothing), ("custom_proposal", &nothing)]);
    assert_eq!(waits(&h, &other), one, "reason: named_last");
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: answered_twice");
    assert_eq!(listed(&h, &other)["n"], json!({ "rules": 2 }));
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(waits(&h, "dfp_1"), one, "reason: moved_last");
    assert_eq!(waits(&h, &other), of(&[]), "reason: answered_twice");
    let msgs = crate::messages::scratch_db();
    let body = json!({
        "type": crate::dev_flow_split::ITEM_DEFER,
        "item": item,
        "tree_rev": tree_rev_of(&h, "dfp_1"),
        "running_ok": true,
        "idem_key": "o1",
    });
    ok(h.split(&msgs, &body));
    assert_eq!(waits(&h, &other), one, "reason: where_nobody_looks");
    assert_eq!(waits(&h, "dfp_1"), of(&[]), "reason: answered_twice");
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

// WTG20 (做法 沒做過的站不標做完 r2) the stations been through are said, the same on the board and
// in the project: none of one made by hand and begun; an AI's team is none until one is named
#[test]
fn a_station_nobody_was_at_is_not_said_to_be_done() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let walked = || {
        let (one, board) = (listed(&h, "dfp_1"), on_board(&h, "dfp_1"));
        assert_eq!(one["walked"], board["walked"], "reason: two_answers");
        one["walked"].clone()
    };
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    assert_eq!(listed(&h, "dfp_1")["at"], "dev");
    assert_eq!(walked(), json!([]), "reason: begun_is_all_done");
    drafted(&h, "dfd_1", AT);
    assert_eq!(walked(), json!(["talk"]), "reason: a_draft_not_confirmed");
    let lock = DraftLock {
        who: "person".to_owned(),
        at: AT.to_owned(),
    };
    let key = |k: &str| key_of(PAGE, k.to_owned(), k.to_owned(), AT);
    let sha = "a".repeat(64);
    let (p, id) = ("dfp_1".to_owned(), |d: &DraftRow| d.id.clone());
    let locked = h.db.lock_draft(p, 1, sha, lock, key("l1"), id);
    locked.expect("lock");
    assert_eq!(walked(), json!(["talk", "draft"]));
    let plan = NewTeamPlan {
        id: "dfe_1".to_owned(),
        project: "dfp_1".to_owned(),
        breakdown_version: 1,
        plan_json: "{}".to_owned(),
        from_ai: true,
        who: format!("seat:{D}"),
        at: "2026-12-12T09:00:00.000Z".to_owned(),
    };
    let planned = h.db.plan_team(plan, key("e1"), kept, |t| t.id.clone());
    assert!(matches!(planned.expect("plan"), Wrote::New(_)));
    assert_eq!(walked(), json!(["talk", "draft"]), "reason: proposed_alone");
    let named = NewRole {
        id: "dfr_9".to_owned(),
        item,
        role: Role::Write,
        seat: D.to_owned(),
        active: true,
        set_by: PAGE.to_owned(),
        at: "2026-12-12T09:00:00.001Z".to_owned(),
    };
    let named = h.db.assign(named, key("r9"), kept, |r| r.id.clone());
    assert!(matches!(named.expect("assign"), Wrote::New(_)));
    assert_eq!(walked(), json!(["talk", "draft", "team"]));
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
    assert_eq!(v["walked"], json!([]), "reason: the_stations_unsaid");
    let board = on_board(&h, &p);
    assert_eq!(board["unreadable"], "work");
    assert!(board.get("waiting_total").is_none(), "reason: unread_is_0");
    assert_eq!(waits(&h, &other), of(&[]));
}

/// One more step of `item`, to the cell `to`, at `at`.
fn steps_on(h: &Here, item: &str, id: &str, to: &str, at: &str) {
    let last = h.db.last_step(item).expect("step").expect("a step");
    let step = StepRow {
        id: id.to_owned(),
        from_cell: last.to_cell.clone(),
        to_cell: to.to_owned(),
        ticket: None,
        at: at.to_owned(),
        ..last.clone()
    };
    let w = StepWrite {
        after: Some(last.id),
        step,
        close: Vec::new(),
        open: Vec::new(),
        lang: None,
        own: None,
        backfill: None,
        gate: None,
        tested: None,
        over: Vec::new(),
    };
    assert!(h.db.move_step(w).expect("move"), "reason: not_moved");
}

/// `n` more steps of `item`, from 審成果 to 回頭看 and back.
fn walks(h: &Here, item: &str, n: usize) {
    for i in 0..n {
        let in_review = h.cell(item).as_deref() == Some(REVIEW);
        let to = if in_review { LOOKBACK } else { REVIEW };
        steps_on(h, item, &format!("dfm_{item}_{i}"), to, AT);
    }
}

/// Ten projects of twenty tasks, half of them handed in and in review, 3000 steps: how long the
/// board takes (3.3.5 r3a: 50 ms, a release build).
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
            let by = [A, B][t % 2];
            ok(h.page(&assign(&item, "write", by, &format!("w{k}"))));
            if t < 10 {
                for s in [C, D] {
                    ok(h.page(&assign(&item, "review", s, &format!("r{k}-{s}"))));
                }
                hands_in(&h, by, &item);
                walks(&h, &item, 28);
            } else if let Some(b) = before.replace(item.clone()) {
                ok(h.split(&msgs, &need(&item, &b, true, &format!("n{k}"))));
            }
        }
    }
    let steps = h.db.snapshot().expect("snapshot").moves.len();
    assert!(steps >= 3000, "precondition: {steps} steps");
    let begun = std::time::Instant::now();
    ok(board_answer(true, Ok(h.db.clone()), &h.store));
    let ms = begun.elapsed().as_millis();
    println!("board of 200 tasks: {ms} ms");
    assert!(ms < 50, "reason: slow {ms} ms");
}
