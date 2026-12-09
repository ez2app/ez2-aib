#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep
#![cfg(unix)]

//! 5b560 FINDING-aibd-cpu-message-counts (12-08): the page asks for the seat list and the
//! contacts every 2.5 s, and each answer read the whole message library and every message's
//! JSON again (one core all the time). The lists now read it again only when it changed: asked
//! over and over with nothing written, it is read once; a message written (here by a second
//! library, as an import does, or by another program straight into the file) shows on the very
//! next answer. Its own file: the read count is the process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::{MessageDb, MessageRow};
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

/// A seat's `decide` to `me`, delivered, written now.
fn seat_decides(lib: &MessageDb, seat_key: &str, me: &str) {
    let (a, b) = if seat_key < me {
        (seat_key, me)
    } else {
        (me, seat_key)
    };
    let mut item = serde_json::Map::new();
    item.insert("id".into(), json!("q_00000000000000d1"));
    item.insert("status".into(), json!("delivered"));
    item.insert("talk_kind".into(), json!("decide"));
    item.insert("sender_seat".into(), json!(seat_key));
    lib.insert(MessageRow {
        message_id: "q_00000000000000d1".into(),
        thread_id: format!("{a}~{b}"),
        from_key: seat_key.into(),
        to_key: me.into(),
        created: "2099-01-01T00:00:00.000Z".into(),
        created_unix: 4_070_908_800,
        updated: "2099-01-01T00:00:00.000Z".into(),
        rev: 1,
        item,
        body: Some("要你決定".into()),
        body_sha256: "0".repeat(64),
        len: 4,
        idem_owner: None,
        idem_key: None,
        journaled: true,
    })
    .unwrap();
}

async fn seat_unread(d: &Daemon, cred: &str, seat: &str) -> Value {
    let r = d.call("GET", "/api/v1/seats", Some(cred), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["seat_id"] == seat)
        .map(|s| s["unread"].clone())
        .unwrap_or_else(|| panic!("no seat {seat}: {}", r.body))
}

async fn contact_unread(d: &Daemon, cred: &str, key: &str) -> Value {
    let r = d.call("GET", "/api/v1/contacts", Some(cred), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["contacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == key)
        .map(|c| c["unread"].clone())
        .unwrap_or_else(|| panic!("no row {key}: {}", r.body))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lists_read_the_library_again_only_when_it_changed() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "seat")).await;
    let cred = d.page(true).await;
    let seat_key = format!("seat:{seat}");
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(
                &json!({"type": "message_send", "to_seat": seat_key, "body": "請看一下"})
                    .to_string(),
            ),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let me = r.json["message"]["from_seat"].as_str().unwrap().to_string();

    // nothing written: asked six times, read at most once (aibd writing meanwhile ⇒ try again)
    let mut quiet = false;
    for _ in 0..10 {
        let w0 = aib_store::message_writes_done();
        let r0 = aibd::contacts::count_fact_reads();
        for _ in 0..3 {
            assert_eq!(seat_unread(&d, &cred, &seat).await, 0);
            assert_eq!(contact_unread(&d, &cred, &seat_key).await, 0);
        }
        let reads = aibd::contacts::count_fact_reads() - r0;
        if aib_store::message_writes_done() != w0 {
            continue;
        }
        assert!(reads <= 1, "reason: read_again_unchanged {reads}");
        quiet = true;
        break;
    }
    assert!(quiet, "the library was written to on every try");

    // written by another library of the process: the very next answers count it
    let lib = MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
    seat_decides(&lib, &seat_key, &me);
    assert_eq!(
        seat_unread(&d, &cred, &seat).await,
        1,
        "reason: kept_after_change"
    );
    assert_eq!(
        contact_unread(&d, &cred, &seat_key).await,
        1,
        "reason: kept_after_change"
    );

    // written by another program (aeb5c REVIEW-pr968 L1): a plain connection, not a MessageDb
    // of this process, so the process's write count does not move and only the library file's
    // mark (its -wal grows) can tell. aibd writing meanwhile proves nothing ⇒ try again.
    let path = dir.path().join("data").join("messages.sqlite");
    let mut want = 1;
    let mut proved = false;
    for n in 2..12 {
        let w0 = aib_store::message_writes_done();
        let c = rusqlite::Connection::open(&path).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        let id = format!("q_{n:016x}");
        let added = c
            .execute(
                "INSERT INTO messages (message_id, thread_id, from_key, to_key, created,
                 created_unix, updated, rev, item, body, body_sha256, len, idem_owner, idem_key,
                 journaled)
                 SELECT ?1, thread_id, from_key, to_key, created, created_unix + ?2, updated, rev,
                 json_set(item, '$.id', ?1), body, body_sha256, len, NULL, NULL, journaled
                 FROM messages WHERE message_id = 'q_00000000000000d1'",
                rusqlite::params![id, n],
            )
            .unwrap();
        assert_eq!(added, 1, "the copy was not written");
        drop(c);
        want += 1;
        assert_eq!(
            seat_unread(&d, &cred, &seat).await,
            want,
            "reason: outside_write_missed"
        );
        assert_eq!(
            contact_unread(&d, &cred, &seat_key).await,
            want,
            "reason: outside_write_missed"
        );
        if aib_store::message_writes_done() == w0 {
            proved = true;
            break;
        }
    }
    assert!(
        proved,
        "aibd wrote on every try; the outside write was never alone"
    );
    d.shutdown().await;
}
