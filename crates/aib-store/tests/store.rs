#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use aib_store::{NewEvent, Store, StoreError};
use serde_json::json;

fn ev(agg: &str, seq: i64, id: &str) -> NewEvent {
    NewEvent {
        event_id: id.into(),
        aggregate_type: "seat".into(),
        aggregate_id: agg.into(),
        sequence: seq,
        event_type: "seat.created".into(),
        correlation_id: None,
        occurred_at: "2026-11-07T00:00:00Z".into(),
        payload: json!({"n": seq}),
    }
}

#[test]
fn migrations_apply_once_and_reopen_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    {
        let s = Store::open(&db).unwrap();
        assert_eq!(
            s.applied_migrations().unwrap(),
            vec![1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert!(s.integrity_ok().unwrap());
    }
    let s = Store::open(&db).unwrap();
    assert_eq!(
        s.applied_migrations().unwrap(),
        vec![1, 2, 3, 4, 5, 6, 7, 8]
    );
}

#[test]
fn edited_migration_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    drop(Store::open(&db).unwrap());
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute(
        "UPDATE schema_migrations SET checksum = 'x' WHERE version = 1",
        [],
    )
    .unwrap();
    drop(c);
    match Store::open(&db) {
        Err(StoreError::MigrationChecksum { version: 1, .. }) => {}
        other => panic!("expected checksum error, got {:?}", other.err()),
    }
}

#[test]
fn newer_database_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    drop(Store::open(&db).unwrap());
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute(
        "INSERT INTO schema_migrations (version, name, checksum) VALUES (99, 'future', 'f')",
        [],
    )
    .unwrap();
    drop(c);
    assert!(matches!(
        Store::open(&db),
        Err(StoreError::UnknownMigration(99))
    ));
}

#[test]
fn events_survive_restart_and_cursor_reads_across_aggregates() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    {
        let s = Store::open(&db).unwrap();
        let g = s
            .append(vec![
                ev("seat-a", 1, "e1"),
                ev("seat-b", 1, "e2"),
                ev("seat-a", 2, "e3"),
            ])
            .unwrap();
        assert_eq!(g, vec![1, 2, 3]);
    }
    let s = Store::open(&db).unwrap();
    let all = s.events_after(0, 100).unwrap();
    assert_eq!(
        all.iter().map(|e| e.event_id.as_str()).collect::<Vec<_>>(),
        ["e1", "e2", "e3"]
    );
    assert_eq!(all[2].payload, json!({"n": 2}));
    let tail = s.events_after(2, 100).unwrap();
    assert_eq!(tail.len(), 1);
    assert_eq!(tail[0].global_seq, 3);
    let first = s.events_for_after("seat-a", 0, 1).unwrap();
    assert_eq!(first[0].global_seq, 1);
    let next = s
        .events_for_after("seat-a", first[0].global_seq, 1)
        .unwrap();
    assert_eq!(next[0].global_seq, 3);
    assert!(s
        .events_for_after("seat-a", next[0].global_seq, 1)
        .unwrap()
        .is_empty());
    assert!(s.events_for_after("missing", 0, 1).unwrap().is_empty());
}

#[test]
fn sequence_gap_or_repeat_rolls_back_whole_batch() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    s.append(vec![ev("seat-a", 1, "e1")]).unwrap();
    let err = s
        .append(vec![ev("seat-b", 1, "e2"), ev("seat-a", 1, "e3")])
        .unwrap_err();
    assert!(matches!(
        err,
        StoreError::SequenceConflict {
            expected: 2,
            got: 1,
            ..
        }
    ));
    // e2 must not have been written: the batch is one transaction.
    assert_eq!(s.events_after(0, 10).unwrap().len(), 1);
    assert!(s.append(vec![ev("seat-a", 3, "e4")]).is_err());
}

#[test]
fn duplicate_event_id_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    s.append(vec![ev("seat-a", 1, "same")]).unwrap();
    assert!(matches!(
        s.append(vec![ev("seat-b", 1, "same")]),
        Err(StoreError::Sqlite(_))
    ));
}

/// FLOW 1.1: a row's event is looked for by its id; a second write of the same id is told
/// apart from a sequence conflict.
#[test]
fn an_event_is_found_by_its_id_and_a_taken_id_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    assert!(!s.has_event("same").unwrap());
    s.append(vec![ev("seat-a", 1, "same")]).unwrap();
    assert!(s.has_event("same").unwrap());
    assert!(!s.has_event("other").unwrap());
    let taken = s.append(vec![ev("seat-b", 1, "same")]).unwrap_err();
    assert!(
        taken.is_event_id_taken(),
        "reason: taken_id_not_seen {taken}"
    );
    let seq = s.append(vec![ev("seat-a", 1, "third")]).unwrap_err();
    assert!(matches!(seq, StoreError::SequenceConflict { .. }));
    assert!(!seq.is_event_id_taken(), "reason: sequence_read_as_taken");
}

/// FLOW 1.1 (18992 1.1 完成 L1): only a UNIQUE failure on `events.event_id` is a taken id;
/// another UNIQUE failure from SQLite (here the aggregate's sequence) is not.
#[test]
fn another_unique_failure_is_not_a_taken_event_id() {
    let unique = |msg: &str| {
        StoreError::Sqlite(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE),
            Some(msg.to_owned()),
        ))
    };
    let taken = unique("UNIQUE constraint failed: events.event_id");
    assert!(taken.is_event_id_taken(), "reason: taken_id_not_seen");
    let other = unique("UNIQUE constraint failed: events.aggregate_id, events.sequence");
    assert!(
        !other.is_event_id_taken(),
        "reason: other_unique_read_as_taken"
    );
}

/// ADR 0002 measurement. Run with `cargo test -p aib-store --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_10k_events() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let t = std::time::Instant::now();
    for b in 0..100 {
        let batch = (1..=100)
            .map(|i| ev(&format!("agg-{b}"), i, &format!("e-{b}-{i}")))
            .collect();
        s.append(batch).unwrap();
    }
    let w = t.elapsed();
    let t = std::time::Instant::now();
    let mut cur = 0;
    let mut n = 0;
    loop {
        let page = s.events_after(cur, 500).unwrap();
        if page.is_empty() {
            break;
        }
        n += page.len();
        cur = page.last().unwrap().global_seq;
    }
    println!(
        "write 10k in 100 batches: {w:?}; cursor read {n}: {:?}",
        t.elapsed()
    );
    assert_eq!(n, 10_000);
}

#[test]
fn the_last_events_are_the_newest_few_oldest_first() {
    // N-workspace slots read the newest few events, not from a cursor
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    assert!(s.events_last(3).unwrap().is_empty());
    for i in 1..=5 {
        s.append(vec![ev(&format!("seat_{i}"), 1, &format!("ev_{i}"))])
            .unwrap();
    }
    let ids: Vec<String> = s
        .events_last(3)
        .unwrap()
        .into_iter()
        .map(|e| e.event_id)
        .collect();
    assert_eq!(
        ids,
        ["ev_3", "ev_4", "ev_5"],
        "reason: not_newest_oldest_first"
    );
    assert_eq!(s.events_last(50).unwrap().len(), 5);
}

#[test]
fn events_of_some_types_are_the_newest_few_oldest_first() {
    // N-ws-dismiss-persist: the slots' dismissals are read back by type at start
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let typed = |i: i64, t: &str| NewEvent {
        event_type: t.into(),
        ..ev(&format!("ev_{i}"), 1, &format!("ev_{i}"))
    };
    let kinds = [
        "slot.dismissed",
        "seat.created",
        "slot.restored",
        "slot.dismissed",
    ];
    for (i, k) in kinds.iter().enumerate() {
        s.append(vec![typed(i64::try_from(i).unwrap(), k)]).unwrap();
    }
    let ids = |limit| -> Vec<String> {
        s.events_of_types(&["slot.dismissed", "slot.restored"], limit)
            .unwrap()
            .into_iter()
            .map(|e| e.event_id)
            .collect()
    };
    assert_eq!(
        ids(10),
        ["ev_0", "ev_2", "ev_3"],
        "reason: other_type_or_order"
    );
    assert_eq!(ids(2), ["ev_2", "ev_3"], "reason: not_newest");
    assert!(s.events_of_types(&[], 10).unwrap().is_empty());
}

/// 2.1.5 (18992 r3 L4): one seat's events of a type since a time, read from near it on.
#[test]
fn a_seats_events_since_a_time_are_read_from_near_it() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let one = |i: i64, seat: &str, t: &str, at: &str| NewEvent {
        event_type: t.into(),
        occurred_at: at.into(),
        payload: serde_json::json!({ "seat_id": seat }),
        ..ev(&format!("ev_{i}"), 1, &format!("ev_{i}"))
    };
    let none = s.events_of_seat_since("ran", "a", "2026-12-13T03:00:00.000Z", 9);
    assert!(none.unwrap().is_empty(), "reason: empty_store");
    let since = "2026-12-13T03:00:00.000Z";
    let mut all = Vec::new();
    for i in 0..2000 {
        all.push(one(i, "a", "ran", "2026-12-12T03:00:00.000Z"));
    }
    all.push(one(2000, "a", "ran", "2026-12-13T02:59:58.000Z"));
    all.push(one(2001, "b", "ran", since));
    all.push(one(2002, "a", "other", since));
    all.push(one(2003, "a", "ran", since));
    all.push(one(2004, "a", "ran", "2026-12-13T04:00:00.000Z"));
    s.append(all).unwrap();
    let ids = |limit| -> Vec<String> {
        let got = s.events_of_seat_since("ran", "a", since, limit).unwrap();
        got.into_iter().map(|e| e.event_id).collect()
    };
    let want = ["ev_2000", "ev_2003", "ev_2004"];
    assert_eq!(ids(9), want, "reason: not_since");
    assert_eq!(ids(2), ["ev_2000", "ev_2003"], "reason: not_oldest_first");
    // a command that is no test says so and takes none of the limit; one kept before records said
    // what they are does (做法 打錯的測試指令由人放行 §6)
    let later = "2026-12-13T05:00:00.000Z";
    let kind = |i: i64, kind: serde_json::Value| NewEvent {
        payload: serde_json::json!({ "seat_id": "a", "kind": kind }),
        ..one(i, "a", "ran", later)
    };
    let mut all: Vec<NewEvent> = (3000..3050)
        .map(|i| kind(i, serde_json::Value::Null))
        .collect();
    all.push(kind(3050, "tests".into()));
    all.push(one(3051, "a", "ran", later));
    s.append(all).unwrap();
    let got = s.events_of_seat_since("ran", "a", later, 2).unwrap();
    let got: Vec<&str> = got.iter().map(|e| e.event_id.as_str()).collect();
    assert_eq!(got, ["ev_3050", "ev_3051"], "reason: no_test_counted");
    let bad = s.events_of_seat_since("ran", "a", "yesterday", 9);
    assert!(bad.is_err(), "reason: no_time_read_as_all");
}

/// b58db R1 (DESIGN-page-perf-backend): the newest seq in one read, and events of some types /
/// one aggregate between a cursor and that seq, the first or (tail) the last few, oldest first.
#[test]
fn events_where_keeps_types_aggregate_and_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    assert_eq!(s.latest_seq().unwrap(), 0, "reason: empty_latest");
    let rows = [
        ("a", 1, "seat.created"),
        ("b", 1, "slot.dismissed"),
        ("b", 2, "seat.created"),
        ("a", 2, "slot.dismissed"),
        ("a", 3, "seat.rejoin_failed"),
    ];
    for (i, (agg, seq, t)) in rows.iter().enumerate() {
        s.append(vec![NewEvent {
            event_type: (*t).into(),
            ..ev(agg, *seq, &format!("e{i}"))
        }])
        .unwrap();
    }
    let latest = s.latest_seq().unwrap();
    assert_eq!(latest, 5, "reason: latest_wrong");
    let ids = |cursor, upto, limit, agg: Option<&str>, types: Option<&[&str]>, tail| {
        let types: Option<Vec<String>> = types.map(|t| t.iter().map(|x| (*x).to_owned()).collect());
        s.events_where(cursor, upto, limit, agg, types.as_deref(), tail)
            .unwrap()
            .into_iter()
            .map(|e| e.event_id)
            .collect::<Vec<_>>()
    };
    let dismissed: &[&str] = &["slot.dismissed"];
    assert_eq!(
        ids(0, latest, 10, None, Some(dismissed), false),
        ["e1", "e3"],
        "reason: types_not_kept"
    );
    assert_eq!(
        ids(0, latest, 1, None, Some(dismissed), false),
        ["e1"],
        "reason: not_first"
    );
    assert_eq!(
        ids(0, latest, 1, None, Some(dismissed), true),
        ["e3"],
        "reason: tail_not_last"
    );
    assert_eq!(
        ids(
            0,
            latest,
            10,
            Some("a"),
            Some(&["slot.dismissed", "seat.rejoin_failed"][..]),
            false
        ),
        ["e3", "e4"],
        "reason: aggregate_not_kept"
    );
    assert_eq!(
        ids(0, 3, 10, None, Some(dismissed), false),
        ["e1"],
        "reason: past_upto"
    );
    assert_eq!(
        ids(2, latest, 10, None, Some(dismissed), false),
        ["e3"],
        "reason: cursor_not_kept"
    );
    assert_eq!(
        ids(0, latest, 2, None, None, true),
        ["e3", "e4"],
        "reason: tail_untyped"
    );
    assert!(ids(0, latest, 10, None, Some(&["no.such"][..]), false).is_empty());
}
