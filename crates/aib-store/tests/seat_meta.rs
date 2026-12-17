#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
//! A11 S37: a seat's revive data is written with the seat (one transaction)
//! and read back after a restart; the resume id is pending until reported,
//! filled once. Mirrors the Python spec S1–S4 / R8
//! (aib/tests/test-restart-a11-revive-2240e-1113.py, frozen reference).

use aib_store::{BrandRow, NewEvent, ResumeFill, Seat, SeatCreate, SeatMeta, Store, StoreError};
use serde_json::json;

fn seat(id: &str, at: &str) -> Seat {
    Seat {
        seat_id: id.into(),
        name: format!("name of {id}"),
        state: "CREATED".into(),
        revision: 1,
        created_at: at.into(),
        updated_at: at.into(),
    }
}

fn created(id: &str, ev: &str) -> NewEvent {
    NewEvent {
        event_id: ev.into(),
        aggregate_type: "seat".into(),
        aggregate_id: id.into(),
        sequence: 1,
        event_type: "seat.created".into(),
        correlation_id: None,
        occurred_at: "2026-11-13T00:00:00.000Z".into(),
        payload: json!({}),
    }
}

fn meta(id: &str, resume: Option<&str>) -> SeatMeta {
    SeatMeta {
        seat_id: id.into(),
        provider: "claude".into(),
        role: Some("dev".into()),
        cwd: "/work/tree".into(),
        model: Some("model-x".into()),
        model_pinned: true,
        resume_id: resume.map(Into::into),
        project_uid: Some("proj-1".into()),
        persona_uid: Some("persona-1".into()),
        brain_route: Some("route/a".into()),
        updated_at: "2026-11-13T00:00:00.000Z".into(),
        mode: Some("dgrs".into()),
        axis_id: Some("axis-1".into()),
        cabin: Some("dab9".into()),
    }
}

fn open_with_meta(s: &Store, id: &str, at: &str, m: SeatMeta) -> aib_store::Result<SeatCreate> {
    s.create_seat_with_meta(
        seat(id, at),
        m,
        created(id, &format!("ev_{id}")),
        None,
        201,
        json!({}),
    )
}

#[test]
fn opening_a_seat_writes_its_revive_data_and_it_survives_a_restart() {
    // S1: the data is there right after the seat opens, not at the next snapshot
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    {
        let s = Store::open(&db).unwrap();
        let r = open_with_meta(
            &s,
            "seat_a",
            "2026-11-13T00:00:01.000Z",
            meta("seat_a", None),
        )
        .unwrap();
        assert!(matches!(r, SeatCreate::Created(_)));
        assert_eq!(s.seat_meta("seat_a").unwrap(), Some(meta("seat_a", None)));
    }
    let s = Store::open(&db).unwrap();
    assert_eq!(s.seat_meta("seat_a").unwrap(), Some(meta("seat_a", None)));
    assert_eq!(s.seat("seat_a").unwrap().unwrap().revision, 1);
}

#[test]
fn a_seat_opened_without_meta_has_none() {
    // S2: the existing route is unchanged
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    s.create_seat(
        seat("seat_a", "t1"),
        created("seat_a", "ev_1"),
        None,
        201,
        json!({}),
    )
    .unwrap();
    assert_eq!(s.seat_meta("seat_a").unwrap(), None);
}

#[test]
fn refused_meta_means_the_seat_did_not_open() {
    // S3 (2.0 reverses 1.x): the store is the record, so no meta = no seat, visibly
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let mut empty_cwd = meta("seat_a", None);
    empty_cwd.cwd = String::new();
    assert!(open_with_meta(&s, "seat_a", "t1", empty_cwd).is_err());
    assert!(matches!(
        open_with_meta(&s, "seat_a", "t1", meta("seat_other", None)),
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(s.seat("seat_a").unwrap(), None);
    assert_eq!(s.seat_meta("seat_a").unwrap(), None);
    assert!(s.events_after(0, 10).unwrap().is_empty());
}

#[test]
fn an_empty_resume_id_is_refused_never_stored_as_a_value() {
    // S4: pending is None, "" is not a value
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    assert!(matches!(
        open_with_meta(&s, "seat_a", "t1", meta("seat_a", Some(""))),
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(s.seat("seat_a").unwrap(), None);
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", None)).unwrap();
    assert!(matches!(
        s.fill_resume_id("seat_a", "", "ev_f", "t2"),
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(s.seat_meta("seat_a").unwrap().unwrap().resume_id, None);
}

#[test]
fn the_resume_id_is_filled_once_with_an_event_and_no_revision() {
    // S4: backfill = UPDATE + event; retries and other values write nothing
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", None)).unwrap();
    assert_eq!(
        s.fill_resume_id("seat_a", "conv-1", "ev_f1", "2026-11-13T00:00:05.000Z")
            .unwrap(),
        ResumeFill::Filled
    );
    let m = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(m.resume_id.as_deref(), Some("conv-1"));
    assert_eq!(m.updated_at, "2026-11-13T00:00:05.000Z");
    let evs = s.events_of("seat_a", 0, 10).unwrap();
    assert_eq!(
        evs.iter()
            .map(|e| (e.sequence, e.event_type.as_str()))
            .collect::<Vec<_>>(),
        [(1, "seat.created"), (2, "seat.resume_id_filled")]
    );
    assert!(!evs[1].payload.to_string().contains("conv-1"));
    assert_eq!(
        s.fill_resume_id("seat_a", "conv-1", "ev_f2", "t3").unwrap(),
        ResumeFill::AlreadySet
    );
    assert_eq!(
        s.fill_resume_id("seat_a", "conv-2", "ev_f3", "t4").unwrap(),
        ResumeFill::Conflict {
            existing: "conv-1".into()
        }
    );
    assert_eq!(
        s.seat_meta("seat_a").unwrap().unwrap().resume_id.as_deref(),
        Some("conv-1")
    );
    assert_eq!(s.events_of("seat_a", 0, 10).unwrap().len(), 2);
    assert_eq!(s.seat("seat_a").unwrap().unwrap().revision, 1);
    assert_eq!(
        s.fill_resume_id("seat_none", "conv-1", "ev_f4", "t5")
            .unwrap(),
        ResumeFill::NoMeta
    );
}

#[test]
fn the_previous_seat_is_the_newest_other_one_with_that_resume_id() {
    // R8 (lookup half): same conversation in any cabin, never the new seat itself
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let mut old = meta("seat_old", Some("conv-1"));
    old.project_uid = Some("proj-old".into());
    open_with_meta(&s, "seat_old", "2026-11-13T00:00:01.000Z", old).unwrap();
    let mut mid = meta("seat_mid", Some("conv-1"));
    mid.project_uid = Some("proj-mid".into());
    open_with_meta(&s, "seat_mid", "2026-11-13T00:00:02.000Z", mid).unwrap();
    open_with_meta(
        &s,
        "seat_new",
        "2026-11-13T00:00:03.000Z",
        meta("seat_new", Some("conv-1")),
    )
    .unwrap();
    open_with_meta(
        &s,
        "seat_x",
        "2026-11-13T00:00:04.000Z",
        meta("seat_x", Some("conv-9")),
    )
    .unwrap();
    let prev = s
        .previous_seat_with_resume("conv-1", "seat_new")
        .unwrap()
        .unwrap();
    assert_eq!(prev.seat_id, "seat_mid");
    assert_eq!(prev.project_uid.as_deref(), Some("proj-mid"));
    assert_eq!(
        s.previous_seat_with_resume("conv-9", "seat_x").unwrap(),
        None
    );
    assert_eq!(
        s.previous_seat_with_resume("conv-none", "seat_new")
            .unwrap(),
        None
    );
}

#[test]
fn the_database_itself_refuses_empty_resume_ids_null_keys_and_bad_seat_lists() {
    // review L1/L2 (Codex 1ad12972): the constraints hold without the Rust checks
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    drop(Store::open(&db).unwrap());
    let c = rusqlite::Connection::open(&db).unwrap();
    // foreign keys stay on: the parent seat exists, so only the CHECKs decide
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    c.execute(
        "INSERT INTO seats (seat_id, name, state, created_at, updated_at)
         VALUES ('seat_a', 'a', 'CREATED', 't', 't')",
        [],
    )
    .unwrap();
    let meta = |seat: Option<&str>, resume: Option<&str>| {
        c.execute(
            "INSERT INTO seat_meta (seat_id, provider, cwd, model_pinned, resume_id, updated_at)
             VALUES (?1, 'claude', '/w', 0, ?2, 't')",
            rusqlite::params![seat, resume],
        )
    };
    let empty = meta(Some("seat_a"), Some(""));
    assert!(
        matches!(&empty, Err(e) if e.to_string().contains("CHECK constraint failed")),
        "{empty:?}"
    );
    assert!(meta(None, None).is_err());
    assert!(meta(Some("seat_a"), None).is_ok());
    let alive = |cabin: Option<&str>, seats: &str| {
        c.execute(
            "INSERT INTO cabin_alive (cabin, last_seen, seats_json) VALUES (?1, 1, ?2)",
            rusqlite::params![cabin, seats],
        )
    };
    assert!(alive(None, "[]").is_err());
    assert!(alive(Some("cab1"), "{}").is_err());
    assert!(alive(Some("cab1"), "not json").is_err());
    assert!(alive(Some("cab1"), r#"["s1"]"#).is_ok());
    // 0005 (B4-1b-1): mode is dgrs / safe or nothing; axis and cabin are not empty
    let opened = |col: &str, v: &str| {
        c.execute(
            &format!("UPDATE seat_meta SET {col} = ?1 WHERE seat_id = 'seat_a'"),
            rusqlite::params![v],
        )
    };
    assert!(opened("mode", "dgrs").is_ok());
    assert!(opened("mode", "safe").is_ok());
    // 0006 (W1, 0eed7 a2cd0ccc4 H): a work seat is written too
    assert!(opened("mode", "work").is_ok(), "reason: work_mode_refused");
    assert!(opened("mode", "root").is_err(), "a role is not a mode");
    assert!(opened("mode", "").is_err());
    assert!(opened("axis_id", "").is_err());
    assert!(opened("cabin", "").is_err());
    assert!(opened("cabin", &"c".repeat(65)).is_err());
    assert!(opened("cabin", "dab9").is_ok());
}

/// B4-1b-1: what a seat was opened as is read back with the rest, and a seat opened
/// before migration 0005 reads as "not known" (None), never as a default.
#[test]
fn the_open_fields_round_trip_and_older_rows_read_as_none() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let mut old = meta("seat_old", None);
    (old.mode, old.axis_id, old.cabin) = (None, None, None);
    open_with_meta(&s, "seat_old", "2026-11-13T00:00:01.000Z", old.clone()).unwrap();
    open_with_meta(
        &s,
        "seat_new",
        "2026-11-13T00:00:02.000Z",
        meta("seat_new", None),
    )
    .unwrap();
    assert_eq!(s.seat_meta("seat_old").unwrap(), Some(old.clone()));
    let new = s.seat_meta("seat_new").unwrap().unwrap();
    assert_eq!(
        (
            new.mode.as_deref(),
            new.axis_id.as_deref(),
            new.cabin.as_deref()
        ),
        (Some("dgrs"), Some("axis-1"), Some("dab9"))
    );
    // every seat's meta at once, oldest seat first (the seat list reads it in one go)
    let all = s.seat_metas().unwrap();
    assert_eq!(
        all.iter().map(|m| m.seat_id.as_str()).collect::<Vec<_>>(),
        ["seat_old", "seat_new"]
    );
    assert_eq!(all[0], old);
}

#[test]
fn the_fill_event_takes_the_next_sequence_after_other_seat_events() {
    // review L3: MAX + 1, not a fixed 2
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", None)).unwrap();
    let mut more = created("seat_a", "ev_2");
    more.sequence = 2;
    more.event_type = "seat.ready".into();
    let mut third = more.clone();
    third.sequence = 3;
    third.event_id = "ev_3".into();
    s.append(vec![more, third]).unwrap();
    assert_eq!(
        s.fill_resume_id("seat_a", "conv-1", "ev_f", "t2").unwrap(),
        ResumeFill::Filled
    );
    let evs = s.events_of("seat_a", 0, 10).unwrap();
    assert_eq!(
        evs.last().map(|e| (e.sequence, e.event_type.as_str())),
        Some((4, "seat.resume_id_filled"))
    );
}

#[test]
fn a_fill_whose_event_cannot_be_written_changes_nothing() {
    // review L3: the UPDATE and its event are one transaction
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", None)).unwrap();
    // the event id is taken already (the seat's first event)
    assert!(s
        .fill_resume_id("seat_a", "conv-1", "ev_seat_a", "t2")
        .is_err());
    assert_eq!(s.seat_meta("seat_a").unwrap(), Some(meta("seat_a", None)));
    assert_eq!(s.events_of("seat_a", 0, 10).unwrap().len(), 1);
}

/// 1a93b seat_clear: the resume id is swapped only from the one read before (or from none),
/// with an event that carries no id.
#[test]
fn the_resume_id_is_swapped_only_from_the_one_read_before() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", None)).unwrap();
    // none kept: swapped from none
    assert!(s
        .swap_resume_id("seat_a", None, "conv-1", "ev_s1", "t2")
        .unwrap());
    // another id was read: nothing written
    assert!(
        !s.swap_resume_id("seat_a", Some("conv-x"), "conv-2", "ev_s2", "t3")
            .unwrap(),
        "reason: swapped_over_another_id"
    );
    assert!(
        !s.swap_resume_id("seat_a", None, "conv-2", "ev_s3", "t4")
            .unwrap(),
        "reason: swapped_over_another_id"
    );
    assert!(s
        .swap_resume_id("seat_a", Some("conv-1"), "conv-2", "ev_s4", "t5")
        .unwrap());
    assert_eq!(
        s.seat_meta("seat_a").unwrap().unwrap().resume_id.as_deref(),
        Some("conv-2")
    );
    let evs = s.events_of("seat_a", 0, 10).unwrap();
    let swapped: Vec<_> = evs
        .iter()
        .filter(|e| e.event_type == "seat.resume_id_swapped")
        .collect();
    assert_eq!(swapped.len(), 2, "reason: one_event_per_swap");
    assert!(
        !evs.iter().any(|e| e.payload.to_string().contains("conv-")),
        "reason: id_in_event"
    );
    assert!(!s
        .swap_resume_id("seat_nope", None, "conv-3", "ev_s5", "t6")
        .unwrap());
    assert!(matches!(
        s.swap_resume_id("seat_a", Some("conv-2"), "", "ev_s6", "t7"),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn a_seats_model_is_changed_pinned_and_journaled() {
    // 1a93b 11-21 (519d0 06:45 point 2): a seat whose usage ran out goes on on another model
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(
        &s,
        "seat_a",
        "2026-11-13T00:00:01.000Z",
        meta("seat_a", Some("r1")),
    )
    .unwrap();
    assert!(s
        .set_model("seat_a", "sonnet", "ev_m1", "2026-11-13T00:00:02.000Z")
        .unwrap());
    let m = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(m.model.as_deref(), Some("sonnet"), "reason: model_not_set");
    assert!(m.model_pinned, "reason: model_not_pinned");
    assert_eq!(
        m.resume_id.as_deref(),
        Some("r1"),
        "reason: conversation_lost"
    );
    assert!(
        !s.set_model("nope", "sonnet", "ev_m2", "t").unwrap(),
        "reason: unknown_seat_set"
    );
    assert!(
        s.set_model("seat_a", "", "ev_m3", "t").is_err(),
        "reason: empty_model_set"
    );
}

#[test]
fn a_seats_mode_is_changed_only_from_the_mode_it_has() {
    // r41 perm.switch (9ad07 12-16): seat_meta.mode written for the seat's next start, only
    // when nothing changed it meanwhile; one seat.mode_set event
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(
        &s,
        "seat_a",
        "2026-11-13T00:00:01.000Z",
        meta("seat_a", Some("r1")),
    )
    .unwrap();
    let was = s.seat_meta("seat_a").unwrap().unwrap().mode.unwrap();
    let to = if was == "work" { "safe" } else { "work" };
    assert!(
        !s.set_mode("seat_a", to, "dgrs-not-it", "ev_d0", "t")
            .unwrap(),
        "reason: mode_set_over_another"
    );
    assert_eq!(
        s.seat_meta("seat_a").unwrap().unwrap().mode.as_deref(),
        Some(was.as_str())
    );
    assert!(s
        .set_mode("seat_a", to, &was, "ev_d1", "2026-11-13T00:00:02.000Z")
        .unwrap());
    let m = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(m.mode.as_deref(), Some(to), "reason: mode_not_set");
    assert_eq!(
        m.resume_id.as_deref(),
        Some("r1"),
        "reason: conversation_lost"
    );
    assert!(
        !s.set_mode("nope", to, &was, "ev_d2", "t").unwrap(),
        "reason: unknown_seat_set"
    );
    assert!(
        s.set_mode("seat_a", "", to, "ev_d3", "t").is_err(),
        "reason: empty_mode_set"
    );
}

#[test]
fn mg17_a_seat_switches_its_persona_and_brain_at_open_and_says_so() {
    // §8 8b-2 (6770f): what a merge set for the seat's next open is written when it opens
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(
        &s,
        "seat_a",
        "2026-11-13T00:00:01.000Z",
        meta("seat_a", Some("r1")),
    )
    .unwrap();
    assert!(s
        .switch_identity("seat_a", Some("persona-2"), None, "mb_1", "ev_i1", "t2")
        .unwrap());
    let m = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(
        m.persona_uid.as_deref(),
        Some("persona-2"),
        "reason: persona_not_switched"
    );
    assert_eq!(
        m.brain_route.as_deref(),
        Some("route/a"),
        "reason: brain_changed_unasked"
    );
    assert_eq!(
        m.resume_id.as_deref(),
        Some("r1"),
        "reason: conversation_lost"
    );
    assert!(s
        .switch_identity("seat_a", None, Some("route/b"), "mb_2", "ev_i2", "t3")
        .unwrap());
    let m = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(
        m.persona_uid.as_deref(),
        Some("persona-2"),
        "reason: persona_lost"
    );
    assert_eq!(
        m.brain_route.as_deref(),
        Some("route/b"),
        "reason: brain_not_switched"
    );
    let evs = s.events_of("seat_a", 0, 10).unwrap();
    let sw: Vec<_> = evs
        .iter()
        .filter(|e| e.event_type == "seat.identity_switched")
        .collect();
    assert_eq!(sw.len(), 2, "reason: not_journaled");
    assert_eq!(sw[0].payload["persona_from"], "persona-1");
    assert_eq!(sw[0].payload["persona_to"], "persona-2");
    assert_eq!(sw[1].payload["brain_switched"], true);
    assert!(
        !sw[1].payload.to_string().contains("route/b"),
        "reason: route_in_event"
    );
    assert!(
        !s.switch_identity("nope", Some("p"), None, "mb_3", "ev_i3", "t")
            .unwrap(),
        "reason: unknown_seat_switched"
    );
    for (p, b) in [(None, None), (Some(""), None), (None, Some(""))] {
        assert!(
            matches!(
                s.switch_identity("seat_a", p, b, "mb_4", "ev_i4", "t"),
                Err(StoreError::Invalid(_))
            ),
            "reason: empty_switch {p:?} {b:?}"
        );
    }
}

fn session(id: &str, seat: &str, pid: u32, at: &str) -> (aib_store::SessionRow, NewEvent) {
    let row = aib_store::SessionRow {
        session_id: id.into(),
        seat_id: Some(seat.into()),
        pid,
        argv0: Some("sh".into()),
        argc: 1,
        state: if pid > 0 { "exited" } else { "failed" }.into(),
        holds_slot: false,
        started_at: at.into(),
        ended_at: Some(at.into()),
        ended_by: None,
        exit_code: Some(0),
        signal: None,
        stop_status: None,
        stop_reason: None,
        updated_at: at.into(),
    };
    let ev = NewEvent {
        event_id: format!("ev_{id}"),
        aggregate_type: "session".into(),
        aggregate_id: id.into(),
        sequence: 1,
        event_type: "session.started".into(),
        correlation_id: None,
        occurred_at: at.into(),
        payload: json!({"id": id}),
    };
    (row, ev)
}

/// 9ad07 DESIGN-r40-pick-recent (Andy 12-16 「最近開過」): a persona's last open is the newest
/// start of a session with a process of any of its seats; a spawn that failed (pid 0) is not an
/// open, however new; a persona that never started is not listed.
#[test]
fn a_personas_last_open_is_its_seats_newest_started_session() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    let with = |id: &str, persona: &str| SeatMeta {
        persona_uid: Some(persona.into()),
        ..meta(id, None)
    };
    for (id, persona) in [
        ("seat_a", "persona-1"),
        ("seat_b", "persona-1"),
        ("seat_c", "persona-2"),
        ("seat_d", "persona-3"),
    ] {
        open_with_meta(&s, id, "2026-12-01T00:00:00.000Z", with(id, persona)).unwrap();
    }
    for (id, seat, pid, at) in [
        ("s_a1", "seat_a", 11, "2026-12-01T08:00:00.000Z"),
        ("s_b1", "seat_b", 12, "2026-12-03T09:30:00.000Z"),
        ("s_b2", "seat_b", 13, "2026-12-02T10:00:00.000Z"),
        ("s_b3", "seat_b", 0, "2026-12-09T00:00:00.000Z"),
        ("s_c1", "seat_c", 14, "2026-12-02T07:00:00.000Z"),
        ("s_d1", "seat_d", 0, "2026-12-05T00:00:00.000Z"),
    ] {
        let (row, ev) = session(id, seat, pid, at);
        s.session_event(row, ev).unwrap();
    }
    let got = s.persona_last_open().unwrap();
    assert_eq!(
        got.get("persona-1").map(String::as_str),
        Some("2026-12-03T09:30:00.000Z"),
        "reason: not_the_newest_or_a_failed_spawn_counted {got:?}"
    );
    assert_eq!(
        got.get("persona-2").map(String::as_str),
        Some("2026-12-02T07:00:00.000Z"),
        "reason: another_personas_seat {got:?}"
    );
    assert!(
        !got.contains_key("persona-3"),
        "reason: never_started_listed {got:?}"
    );
    assert_eq!(got.len(), 2, "{got:?}");
}

/// r43 seat_brand_set (afb95 L4): the brand, model, pin and conversation are written only from
/// the row as read; going back is the same write the other way, so it reaches only that row.
#[test]
fn a_brand_is_set_only_from_the_row_read_and_goes_back_only_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
    open_with_meta(&s, "seat_a", "t1", meta("seat_a", Some("conv-1"))).unwrap();
    let from = BrandRow::of(&meta("seat_a", Some("conv-1")));
    let to = BrandRow {
        provider: "codex".into(),
        model: None,
        pinned: false,
        resume_id: Some("conv-2".into()),
    };
    // a row that is not the one read (another model meanwhile): nothing written
    let mut stale = from.clone();
    stale.model = Some("model-y".into());
    assert!(
        !s.set_brand("seat_a", &stale, &to, false, "ev_b0", "t2")
            .unwrap(),
        "reason: brand_set_over_another_row"
    );
    let mut stale = from.clone();
    stale.resume_id = None;
    assert!(
        !s.set_brand("seat_a", &stale, &to, false, "ev_b1", "t2")
            .unwrap(),
        "reason: brand_set_over_another_row"
    );
    let mut stale = from.clone();
    stale.pinned = false;
    assert!(
        !s.set_brand("seat_a", &stale, &to, false, "ev_b2", "t2")
            .unwrap(),
        "reason: brand_set_over_another_row"
    );
    assert_eq!(
        s.seat_meta("seat_a").unwrap(),
        Some(meta("seat_a", Some("conv-1")))
    );
    assert!(s
        .set_brand("seat_a", &from, &to, false, "ev_b3", "t3")
        .unwrap());
    let now = s.seat_meta("seat_a").unwrap().unwrap();
    assert_eq!(BrandRow::of(&now), to);
    assert_eq!(
        now.mode.as_deref(),
        Some("dgrs"),
        "reason: mode_changed_by_brand"
    );
    assert_eq!(now.persona_uid.as_deref(), Some("persona-1"));
    // the same switch again finds the new row: nothing written
    assert!(!s
        .set_brand("seat_a", &from, &to, false, "ev_b4", "t4")
        .unwrap());
    // back: only from the new row, only to the old one
    assert!(s
        .set_brand("seat_a", &to, &from, true, "ev_b5", "t5")
        .unwrap());
    assert_eq!(
        s.seat_meta("seat_a").unwrap().unwrap().resume_id.as_deref(),
        Some("conv-1")
    );
    let evs = s.events_of("seat_a", 0, 10).unwrap();
    let set: Vec<_> = evs
        .iter()
        .filter(|e| e.event_type == "seat.brand_set")
        .collect();
    assert_eq!(set.len(), 2, "reason: one_event_per_brand_set");
    assert_eq!(
        set[0].payload,
        json!({"from": "claude", "to": "codex", "back": false})
    );
    assert_eq!(
        set[1].payload,
        json!({"from": "codex", "to": "claude", "back": true})
    );
    assert!(
        !evs.iter().any(|e| e.payload.to_string().contains("conv-")),
        "reason: id_in_event"
    );
    assert!(!s
        .set_brand("seat_nope", &from, &to, false, "ev_b6", "t6")
        .unwrap());
    let mut empty = to.clone();
    empty.provider = String::new();
    assert!(matches!(
        s.set_brand("seat_a", &from, &empty, false, "ev_b7", "t7"),
        Err(StoreError::Invalid(_))
    ));
}
