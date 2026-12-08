#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Pictures are the built-in page's in this pairing only (afb95 REVIEW-pr965 L2): a seat's own
//! token and a pairing carried over an update keep none and hand none to a seat or a thread.
//! Its own process: aibd is restarted with a carried pairing.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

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

/// The three asks with a picture, by `cred`, each refused with `code`; nothing copied.
async fn refused(d: &Daemon, cred: &str, seat: &str, id: &str, cwd: &Path, code: &str) {
    let pic = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n1234");
    for body in [
        json!({"type": "media_put", "png_base64": pic}),
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
        json!({"type": "thread_send", "thread_id": "t_0123456789abcdef", "body": "x",
               "to": [seat], "media": [id]}),
    ] {
        let r = act(d, cred, body.clone()).await;
        assert_eq!(r.code, 403, "{body}: {}", r.body);
        assert_eq!(r.json["code"], code, "{body}: {}", r.body);
    }
    assert!(!cwd.join("附圖").exists(), "reason: copied");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_token_and_a_carried_pairing_keep_and_hand_no_picture() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    // a dgrs seat: its own posts are not safe, so only "is it the person" keeps it out
    let (seat, _) = d.open("dgrs", &cwd).await;
    let page = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below
    let pic = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n1234");
    let r = act(&d, &page, json!({"type": "media_put", "png_base64": pic})).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let id = r.json["media_id"].as_str().unwrap().to_string();

    // the seat's own token: a thread post with pictures is the person's only
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = act(
        &d,
        &tok,
        json!({"type": "thread_send", "thread_id": "t_0123456789abcdef", "body": "x",
               "to": [seat], "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    for body in [
        json!({"type": "media_put", "png_base64": pic}),
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    ] {
        let r = act(&d, &tok, body.clone()).await;
        assert!(r.code >= 400, "reason: seat_token_took {body}: {}", r.body);
    }
    // a seat's text to a seat with pictures: refused, not sent without them
    let r = act(
        &d,
        &tok,
        json!({"type": "seat_send", "to": seat, "text": "x", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: seat_send_took_media {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    assert!(!cwd.join("附圖").exists(), "reason: copied_for_a_seat");

    // a pairing carried over an update
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    refused(&d, &later, &seat, &id, &cwd, "page_only").await;
    d.shutdown().await;
}
