//! FLOW 2.4.5 B (做法 r12b B): work goes into the folder kept for its project and into no other.

use super::*;
use crate::dev_flow_brings::Reviewed;
use crate::dev_flow_folder::{asks, first_claim, held, refusal, Not};
use crate::dev_flow_steps::SeatCopy;
use aib_store::flow::folders::FolderRow;
use std::path::{Path, PathBuf};

const OWNER: &str = "seat_aaaaa1111";

/// The project of `item` is worked in `folder`, `owner`'s, from now on.
pub(super) fn kept_at(h: &Here, item: &str, folder: &Path, owner: &str) {
    moves(h, item, (folder, owner), &json!([]));
}

/// As [`kept_at`], letting go of the claims `left` says.
fn moves(h: &Here, item: &str, (folder, owner): (&Path, &str), left: &Value) {
    let project = h.db.item(item).expect("read").expect("item").project;
    let was = h.db.project_folder(&project).expect("read").map(|r| r.id);
    let row = FolderRow {
        id: format!("f{}", h.n.fetch_add(1, Ordering::Relaxed)),
        project,
        folder: folder.to_str().expect("utf-8").to_owned(),
        owner: owner.to_owned(),
        by: PAGE.to_owned(),
        at: AT.to_owned(),
        left: left.to_string(),
    };
    let now = h.db.folder_moment(&row.project).expect("read");
    let put = h.db.folder_put(row, was, &now).expect("put");
    assert!(put, "reason: not_kept");
}

/// `seat` was opened in a copy off [`OWNER`]'s folder.
pub(super) fn opened_off(h: &Here, seat: &str) {
    let opened = NewEvent {
        event_id: format!("evt_{seat}"),
        aggregate_type: "seat".to_owned(),
        aggregate_id: seat.to_owned(),
        sequence: 0,
        event_type: "seat.opened".to_owned(),
        correlation_id: None,
        occurred_at: AT.to_owned(),
        payload: json!({ "opened_by": { "repo": "with:aaaaa", "with_seat_id": OWNER } }),
    };
    h.store.append_next(opened).expect("opened");
}

fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().expect("tempdir");
    let (kept, other) = (d.path().join("kept"), d.path().join("other"));
    for p in [&kept, &other] {
        std::fs::create_dir_all(p).expect("folder");
    }
    (d, kept, other)
}

// FOL3 both have to be so: who the copy came off as aibd wrote it, and the folder git goes to
#[test]
fn work_goes_into_the_projects_folder_and_no_other() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let (d, kept, other) = folders();
    let asks = |seat: &str, base: &Path| held(&h.db, &h.store, &item, seat, Some(base));
    let before = asks("seat_f1", &other);
    assert_eq!(before, Ok(None), "reason: none_kept_and_refused");
    kept_at(&h, &item, &kept, OWNER);
    opened_off(&h, "seat_f1");
    assert_eq!(asks("seat_f1", &kept), Ok(Some(OWNER.to_owned())));
    let off = asks("seat_f1", &other);
    assert_eq!(off, Err(Not::Another), "reason: the_base_file_believed");
    let gone = asks("seat_f1", &d.path().join("gone"));
    assert_eq!(gone, Err(Not::Unread), "reason: gone_and_taken");
    let no_copy = held(&h.db, &h.store, &item, "seat_f1", None);
    assert_eq!(no_copy, Err(Not::Unread), "reason: no_copy_and_merged");
    let nobody = asks("seat_f2", &kept);
    assert_eq!(nobody, Err(Not::Unread), "reason: opened_by_nobody");
    kept_at(&h, &item, &kept, "seat_ddddd4444");
    let no = refusal(&h.db, &h.store, (&item, "seat_f1"), Some(&kept));
    let code = no.map(|n| n.code);
    assert_eq!(code, Some("another_folder"), "reason: off_another_seat");
}

// FOL4 合回 that is lit says it before anything is done, and no path with it
#[test]
fn merge_back_into_another_folder_is_refused() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "b1")));
    ok(h.seat(C, &file(&item, "review", "fine", "v1")));
    assert!(merge_ready(&h.cx(true), &merge(&item, "m1")).is_ok());
    let (_d, kept, _) = folders();
    kept_at(&h, &item, &kept, OWNER);
    let Err(Ok((status, v))) = merge_ready(&h.cx(true), &merge(&item, "m2")) else {
        panic!("reason: off_an_unknown_folder_and_ready");
    };
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(v["code"], "folder_not_read");
    assert!(!v.to_string().contains("kept"), "reason: path_said");
}

// FOL6 (afb95 449ff0a17 L1 L3) what 合回 asks while it holds the folder: the project's, whatever
// it was when 合回 was pressed; the seat aibd says it is is not in a turn, whatever the base file
// beside the copy calls it
#[test]
fn the_folder_and_its_seat_are_asked_while_it_is_held() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let (_d, kept, other) = folders();
    opened_off(&h, "seat_f1");
    let want = Reviewed {
        item: item.clone(),
        done: "dft_1".to_owned(),
        head: "a".repeat(40),
        writer: "seat_f1".to_owned(),
    };
    let asked = |author: &str, busy: &str| {
        let dbs = (&*h.db, &*h.store);
        let in_turn = |s: &str| s == busy;
        let got = asks(dbs, &want, (&kept, author), &other, &in_turn);
        let no = got.expect("asked").expect_err("reason: merged");
        (no.code, no.more["author"].clone())
    };
    // none kept: the flow's own question alone (nothing of the item is passed)
    assert_eq!(asked(OWNER, OWNER).0, "merge_not_ready");
    kept_at(&h, &item, &kept, OWNER);
    assert_eq!(asked(OWNER, "").0, "merge_not_ready");
    let busy = asked(OWNER, OWNER);
    assert_eq!(busy, ("author_busy", json!("aaaaa")), "reason: not_asked");
    let renamed = asked("seat_ddddd4444", OWNER).0;
    assert_eq!(renamed, "another_folder", "reason: the_base_file_believed");
    kept_at(&h, &item, &other, OWNER);
    let moved = asked(OWNER, "").0;
    assert_eq!(moved, "another_folder", "reason: not_asked_again");
}

/// The last claim of `item` as a move lets go of it.
fn let_go(h: &Here, item: &str, there: bool) -> Value {
    let all = h.db.tickets_of(item).expect("read");
    let last = all.iter().rev().find(|t| t.kind == "claim").expect("claim");
    json!({ "item": item, "claim": last.id, "there": there })
}

fn counted_from(h: &Here, item: &str) -> Option<String> {
    first_claim(&h.db, item).expect("read").map(|t| t.id)
}

// FOL7 (r12d §1) a task let go of whose head stayed behind is claimed again and counted from
// there, through any later move; one whose head went along is counted as before
#[test]
fn a_task_let_go_of_is_counted_from_its_next_claim() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let (_d, kept, other) = folders();
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let first = counted_from(&h, &item);
    moves(&h, &item, (&kept, OWNER), &json!([let_go(&h, &item, true)]));
    assert_eq!(counted_from(&h, &item), first, "reason: what_went_along");
    moves(
        &h,
        &item,
        (&other, OWNER),
        &json!([let_go(&h, &item, false)]),
    );
    assert_eq!(counted_from(&h, &item), None, "reason: the_old_claim");
    let done = h.seat(A, &file(&item, "done", DONE_TEXT, "d1"));
    assert_eq!(code(&done).1, "no_claim", "reason: handed_in_on_it");
    assert_eq!(h.now(A)["do"], DO_CLAIM, "reason: not_told_to_claim");
    h.repo.commit(&"2".repeat(40));
    ok(h.seat(A, &file(&item, "claim", "mine", "c2")));
    let second = counted_from(&h, &item);
    assert!(second.is_some() && second != first);
    moves(&h, &item, (&kept, OWNER), &json!([let_go(&h, &item, true)]));
    assert_eq!(counted_from(&h, &item), second, "reason: only_the_last");
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d2")));
    let asked = h.repo.asked.lock().expect("asked").clone();
    let old = asked.iter().any(|(_, c)| *c != "2".repeat(40));
    assert!(!asked.is_empty() && !old, "reason: counted_from_the_old");
}

// FOL8 (r12c §4) a copy off the folder the project left neither claims nor hands in, and nothing
// is kept of it
#[test]
fn a_copy_off_the_old_folder_files_nothing() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let off = |not: Option<Not>| {
        *h.repo.off.lock().expect("off") = not.map(|n| (A.to_owned(), n));
    };
    let files = |kind: &str, words: &str, key: &str| h.seat(A, &file(&item, kind, words, key));
    off(Some(Not::Another));
    let got = code(&files("claim", "mine", "c1"));
    assert_eq!(got, (StatusCode::CONFLICT, "another_folder".to_owned()));
    off(Some(Not::Unread));
    assert_eq!(code(&files("claim", "mine", "c2")).1, "folder_not_read");
    let none = h.db.tickets_of(&item).expect("read");
    assert!(none.is_empty(), "reason: claimed");
    off(None);
    ok(files("claim", "mine", "c3"));
    off(Some(Not::Another));
    let got = code(&files("done", DONE_TEXT, "d1")).1;
    assert_eq!(got, "another_folder", "reason: handed_in");
    off(None);
    ok(files("done", DONE_TEXT, "d2"));
}

// FOL9 the seat is called to write nothing of that project, and the person is told
#[test]
fn a_copy_off_the_old_folder_is_not_called_to_write() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let (_d, kept, _) = folders();
    let moved = |off: &[&str]| {
        let off = off.iter().map(|s| (*s).to_owned()).collect();
        *h.notes.off.lock().expect("off") = off;
        *h.notes.copies.lock().expect("copies") = vec![(A.to_owned(), SeatCopy::Of("/one".into()))];
        h.steps.desk().everyone();
    };
    moved(&[A]);
    assert_eq!(h.now(A)["do"], DO_CLAIM, "reason: none_kept_and_held");
    kept_at(&h, &item, &kept, OWNER);
    moved(&[A]);
    assert_eq!(h.now(A)["why"], "copy_off_old_folder", "reason: not_said");
    let on = h.db.calls_on(A).expect("calls");
    assert!(on.is_empty(), "reason: called_all_the_same");
    moved(&[]);
    assert_eq!(h.now(A)["do"], DO_CLAIM, "reason: held_all_the_same");
}

// FOL10 two tasks let go of and given to one seat: it claims one, then the other, neither waiting
// for the other
#[test]
fn two_tasks_let_go_of_do_not_hold_each_other() {
    let h = here();
    let p = h.project();
    let t: Vec<String> = [A, C]
        .iter()
        .map(|w| {
            let it = text(&ok(h.page(&add(&p, w, &format!("a-{w}"))))["item"]["id"]);
            ok(h.page(&assign(&it, "write", w, &format!("w-{w}"))));
            ok(h.seat(w, &file(&it, "claim", "mine", &format!("c-{w}"))));
            it
        })
        .collect();
    let (_d, kept, _) = folders();
    let left = json!([let_go(&h, &t[0], false), let_go(&h, &t[1], false)]);
    moves(&h, &t[0], (&kept, OWNER), &left);
    for it in &t {
        ok(h.page(&assign(it, "write", D, &format!("n-{it}"))));
    }
    let now = h.now(D);
    assert_eq!(now["do"], DO_CLAIM, "reason: waits_for_the_other");
    let one = text(&now["item"]);
    ok(h.seat(D, &file(&one, "claim", "mine", "n1")));
    assert_eq!(h.now(D)["do"], DO_DONE, "reason: called_away");
    let other = t.iter().find(|i| **i != one).expect("other");
    let got = code(&h.seat(D, &file(other, "claim", "mine", "n2"))).1;
    assert_eq!(got, "previous_not_done", "reason: two_at_once");
}

// FOL11 (afb95 0701e3ec3 L2) the project moved between a ticket being made ready and its writing:
// nothing is written, so no head of the old folder is the first after the move
#[test]
fn a_ticket_made_ready_before_a_move_is_not_written() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    let (_d, kept, other) = folders();
    let filer = Filer::Seat(A.to_owned());
    let row = h.db.item(&item).expect("read").expect("item");
    let moved_after = |kind: TicketKind, words: &str, id: &str, to: &Path| {
        let body = form(&item, kind.as_str(), words);
        let f = Filing {
            item: &row,
            kind,
            filer: &filer,
            id,
            body: &body,
            about: None,
            now: AT,
        };
        let p = h.steps.prepare(&f).expect("reason: not_prepared");
        kept_at(&h, &item, to, OWNER);
        let t = NewTicket {
            id: id.to_owned(),
            item: item.clone(),
            kind,
            body: body.clone(),
            at: AT.to_owned(),
        };
        let key = key_of(A, id.into(), id.into(), AT);
        let got =
            h.db.file_ticket_with(t, filer.clone(), p.extra, key, super::kept, ticket_done);
        let no = Wrote::Refused(FlowRefused::StepMoved);
        assert_eq!(got.expect("write"), no, "reason: written {id}");
        assert!(h.db.ticket(id).expect("read").is_none());
    };
    moved_after(TicketKind::Claim, "mine", "dft_claim", &kept);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    moved_after(TicketKind::Done, DONE_TEXT, "dft_done", &other);
}
