//! FLOW 2.4.5 B (做法 r12b B): work goes into the folder kept for its project and into no other.

use super::*;
use crate::dev_flow_brings::Reviewed;
use crate::dev_flow_folder::{asks, held, refusal, Not};
use aib_store::flow::folders::FolderRow;
use std::path::{Path, PathBuf};

const OWNER: &str = "seat_aaaaa1111";

/// The project of `item` is worked in `folder`, `owner`'s, from now on.
pub(super) fn kept_at(h: &Here, item: &str, folder: &Path, owner: &str) {
    let project = h.db.item(item).expect("read").expect("item").project;
    let was = h.db.project_folder(&project).expect("read").map(|r| r.id);
    let row = FolderRow {
        id: format!("f{}", h.n.fetch_add(1, Ordering::Relaxed)),
        project,
        folder: folder.to_str().expect("utf-8").to_owned(),
        owner: owner.to_owned(),
        by: PAGE.to_owned(),
        at: AT.to_owned(),
        left: "[]".to_owned(),
    };
    assert!(h.db.folder_put(row, was).expect("put"), "reason: not_kept");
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
