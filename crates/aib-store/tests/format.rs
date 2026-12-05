#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! The file on disk does not move with the SQLite this crate bundles (rusqlite 0.40.2 -> 0.41.1,
//! SQLite 3.53 -> 3.54, for RUSTSEC-2026-0459; ebab8 12-05 16:36: "the stored format unchanged
//! must have a test assertion").
//!
//! - `fixtures/store-rusqlite-0.40.2.sqlite` was written by this crate built with rusqlite 0.40.2
//!   (the test below with `AIB_STORE_WRITE_FIXTURE=<path>`, run on the commit before the
//!   upgrade): this build must open it, find every migration applied and read its events.
//! - A file this build writes carries the header an older SQLite 3 reads: going back a version
//!   of aibd must not meet a file it cannot open.
//! - The bundled SQLite is one with the fix.

use aib_store::{NewEvent, Store};
use serde_json::json;
use std::path::Path;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/store-rusqlite-0.40.2.sqlite"
);

fn ev(seq: i64) -> NewEvent {
    NewEvent {
        event_id: format!("fixture-{seq}"),
        aggregate_type: "seat".into(),
        aggregate_id: "fixture-seat".into(),
        sequence: seq,
        event_type: "seat.created".into(),
        correlation_id: None,
        occurred_at: "2026-12-05T00:00:00Z".into(),
        payload: json!({"n": seq, "text": "written before the SQLite upgrade"}),
    }
}

/// The 100-byte database header (sqlite.org/fileformat2.html §1.3), the fields that decide
/// whether another SQLite 3 can open the file.
fn header_fields(p: &Path) -> (Vec<u8>, u16, u8, u8, u32, u32) {
    let h = std::fs::read(p).unwrap();
    let be32 = |o: usize| u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
    (
        h[..16].to_vec(),
        u16::from_be_bytes([h[16], h[17]]),
        h[18],
        h[19],
        be32(44),
        be32(56),
    )
}

fn assert_header(p: &Path, what: &str) {
    let (magic, page, write_v, read_v, schema_format, encoding) = header_fields(p);
    assert_eq!(magic, b"SQLite format 3\0", "reason: {what} magic");
    assert_eq!(page, 4096, "reason: {what} page size");
    // 2 = WAL; a reader older than 3.7.0 would refuse it, and so it was before this upgrade
    assert_eq!(
        (write_v, read_v),
        (2, 2),
        "reason: {what} WAL file format versions"
    );
    assert_eq!(schema_format, 4, "reason: {what} schema format");
    assert_eq!(encoding, 1, "reason: {what} UTF-8");
}

#[test]
fn a_file_written_before_the_sqlite_upgrade_opens_and_reads_the_same() {
    if let Some(out) = std::env::var_os("AIB_STORE_WRITE_FIXTURE") {
        // run once on the commit before the upgrade; the file is then committed
        let out = std::path::PathBuf::from(out);
        let _ = std::fs::remove_file(&out);
        let s = Store::open(&out).unwrap();
        s.append(vec![ev(1), ev(2), ev(3)]).unwrap();
        drop(s);
        assert!(
            !out.with_extension("sqlite-wal").exists(),
            "reason: checkpointed"
        );
        return;
    }
    assert_header(Path::new(FIXTURE), "fixture");
    // on a copy: opening runs the writer and may touch the file
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    std::fs::copy(FIXTURE, &db).unwrap();
    let s = Store::open(&db).unwrap();
    assert_eq!(
        s.applied_migrations().unwrap(),
        vec![1, 2, 3, 4, 5, 6, 7, 8],
        "reason: migrations as the old build left them"
    );
    assert!(s.integrity_ok().unwrap(), "reason: integrity");
    let got = s.events_after(0, 10).unwrap();
    assert_eq!(got.len(), 3, "reason: three events");
    for (i, e) in got.iter().enumerate() {
        let n = i64::try_from(i).unwrap() + 1;
        assert_eq!(e.event_id, format!("fixture-{n}"), "reason: id {n}");
        assert_eq!(e.sequence, n, "reason: sequence {n}");
        assert_eq!(
            e.payload,
            json!({"n": n, "text": "written before the SQLite upgrade"}),
            "reason: payload {n}"
        );
    }
    // and it still takes a write
    s.append(vec![ev(4)]).unwrap();
    assert_eq!(s.events_after(0, 10).unwrap().len(), 4, "reason: appended");
}

#[test]
fn a_file_this_build_writes_has_the_header_every_sqlite_3_reads() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("aibd.sqlite");
    let s = Store::open(&db).unwrap();
    s.append(vec![ev(1)]).unwrap();
    drop(s);
    assert_header(&db, "store");
    let m = dir.path().join("messages.sqlite");
    drop(aib_store::MessageDb::open(&m).unwrap());
    assert_header(&m, "messages");
    let w = dir.path().join("workspace.sqlite");
    drop(aib_store::WorkspaceDb::open(&w).unwrap());
    assert_header(&w, "workspace");
}

#[test]
fn the_bundled_sqlite_has_the_wal_page_size_fix() {
    // CVE-2026-119375 is fixed in SQLite 3.54.0
    assert!(
        rusqlite::version_number() >= 3_054_000,
        "reason: bundled SQLite {}",
        rusqlite::version()
    );
}
