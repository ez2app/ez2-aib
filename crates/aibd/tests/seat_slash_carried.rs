#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 5b560 12-09 final ruling on afb95 REVIEW-seat-slash-2c52fbe959 M1, end to end: a pairing
//! carried over an update and not confirmed again is not the owner. What it sends a safe seat,
//! one-to-one or as a call in a thread, reaches the seat as one block under aibd's mark (a
//! `/name` there is not the seat's skill), and the rows say `not_owner: true`; a page paired in
//! this run still reaches the seat with its text alone.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::MessageDb;
use harness::{log_with, seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

fn put_carry(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let path = aibd::pair_carry::path(&dir.join("data"));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn blocks_of(line: &[u8]) -> Vec<String> {
    let v: Value = serde_json::from_slice(line).unwrap();
    assert_eq!(v["type"], "user");
    v["message"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["text"].as_str().unwrap().to_owned())
        .collect()
}

const MARK: &str = "[aibd] 來自 換版前帶過來的配對";

#[tokio::test(flavor = "multi_thread")]
async fn a_carried_pairings_slash_reaches_the_seat_in_aibds_block_one_to_one_and_in_a_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let later = d.page(true).await; // carried over the update below
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let r = d
        .call("GET", "/api/v1/pair/status", Some(&later), None)
        .await;
    assert_eq!(r.code, 200, "reason: carried_pairing_not_taken {}", r.body);
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let lib = MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
    let item_of = |id: &str, k: &str| lib.get(id).unwrap().unwrap().item.get(k).cloned();

    // one-to-one from the carried pairing: one block under aibd's mark; the row says so
    let r = act(
        &d,
        &later,
        json!({"type": "message_send", "to_seat": format!("seat:{seat}"), "body": "/probe-x hi"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let log = log_with(&cwd, 1);
    assert_eq!(log.len(), 1, "reason: not_typed");
    let b = blocks_of(&log[0].1);
    assert!(
        b.len() == 1 && b[0].starts_with(MARK) && b[0].ends_with("\n/probe-x hi"),
        "reason: carried_typed_slash_starts_a_block {b:?}"
    );
    let id = r.json["message"]["message_id"].as_str().unwrap().to_owned();
    assert_eq!(
        item_of(&id, "not_owner"),
        Some(json!(true)),
        "reason: carried_row_not_marked"
    );
    assert_eq!(item_of(&id, "user_page"), Some(json!(false)));

    // a call in a thread from the carried pairing: the seat's line has no block that starts
    // with the text, and the block that carries it names the carried pairing
    let r = act(
        &d,
        &later,
        json!({"type": "thread_open", "title": "示範", "members": [{"seat": seat, "role": "author"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &later,
        json!({"type": "thread_send", "thread_id": t, "to": [seat], "body": "/probe-y go"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let log = log_with(&cwd, 2);
    assert_eq!(log.len(), 2, "reason: call_not_typed");
    let b = blocks_of(&log[1].1);
    assert!(
        !b.iter().any(|x| x.trim_start().starts_with('/'))
            && b.iter()
                .any(|x| x.starts_with(MARK) && x.ends_with("\n/probe-y go")),
        "reason: carried_call_slash_starts_a_block {b:?}"
    );

    // a page paired in this run is the owner: its text alone, the row not marked
    let owner = d.page(true).await;
    let r = act(
        &d,
        &owner,
        json!({"type": "message_send", "to_seat": format!("seat:{seat}"), "body": "/probe-z hi"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let log = log_with(&cwd, 3);
    assert_eq!(log.len(), 3, "reason: owner_not_typed");
    assert_eq!(
        blocks_of(&log[2].1),
        vec!["/probe-z hi".to_owned()],
        "reason: owners_text_not_its_own_block"
    );
    let id = r.json["message"]["message_id"].as_str().unwrap().to_owned();
    assert_eq!(
        item_of(&id, "not_owner"),
        Some(json!(false)),
        "reason: owner_row_marked"
    );
    d.shutdown().await;
}
