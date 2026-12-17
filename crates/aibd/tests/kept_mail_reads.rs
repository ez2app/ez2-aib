#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! 9ad07 q_00d1ec79, CPU design 2 (condition b): a read of the message library the slots list
//! keeps is read again only when the library changed: a write of this process, a write of
//! another connection (another process: the file and its write-ahead log move), or another
//! key; what it gives is what reading every time gives. Its own process: the write counter is
//! the whole process's, so no other test may write meanwhile.

use aib_store::{MessageDb, MessageRow, PAGE_MAX};
use aibd::contacts::KeptRead;
use serde_json::json;

fn row(n: i64, to: &str, status: &str) -> MessageRow {
    let mut item = serde_json::Map::new();
    item.insert("status".into(), json!(status));
    MessageRow {
        message_id: format!("m_{n:04}"),
        thread_id: String::new(),
        from_key: "seat:z".into(),
        to_key: to.into(),
        created: format!("2026-12-18T01:00:{:02}Z", n % 60),
        created_unix: n,
        updated: String::new(),
        rev: 1,
        item,
        body: Some("x".into()),
        body_sha256: String::new(),
        len: 1,
        idem_owner: None,
        idem_key: None,
        journaled: false,
    }
}

#[test]
fn a_kept_read_is_read_again_only_when_the_library_changed() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("messages.sqlite");
    let db = MessageDb::open(&path).unwrap();
    db.insert(row(1, "seat:a", "queued")).unwrap();
    let kept: KeptRead<Vec<String>, Vec<MessageRow>> = KeptRead::new();
    let keys = vec!["seat:a".to_owned()];
    let every_time = |keys: &[String]| db.open_to_each(keys, PAGE_MAX).unwrap();
    let get = |keys: &[String]| {
        kept.get(&db, keys.to_vec(), || db.open_to_each(keys, PAGE_MAX).ok())
            .unwrap()
    };
    assert_eq!(*get(&keys), every_time(&keys), "reason: kept_differs");
    let n = kept.reads();
    assert_eq!(n, 1);
    for _ in 0..3 {
        get(&keys);
    }
    assert_eq!(kept.reads(), n, "reason: unchanged_library_reread");
    // this process writes
    db.insert(row(2, "seat:a", "queued")).unwrap();
    let got = get(&keys);
    assert_eq!(got.len(), 2, "reason: own_write_missed");
    assert_eq!(*got, every_time(&keys), "reason: kept_differs");
    assert_eq!(kept.reads(), n + 1, "reason: unchanged_library_reread");
    // another process writes: a second connection, not this library's writer
    let other = rusqlite::Connection::open(&path).unwrap();
    other
        .execute(
            "UPDATE messages SET item = json_set(item, '$.status', 'done') WHERE message_id = 'm_0001'",
            [],
        )
        .unwrap();
    let got = get(&keys);
    assert_eq!(got.len(), 1, "reason: other_process_write_missed");
    assert_eq!(*got, every_time(&keys), "reason: kept_differs");
    // another key
    let b = vec!["seat:b".to_owned()];
    db.insert(row(3, "seat:b", "delivered")).unwrap();
    get(&keys);
    let r = kept.reads();
    assert_eq!(get(&b).len(), 1, "reason: other_key_kept");
    assert_eq!(kept.reads(), r + 1, "reason: other_key_kept");
    drop(other);
}
