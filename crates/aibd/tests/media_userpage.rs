#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! Pictures are the built-in page's in this pairing only (5b560 12-08): a user folder page (a
//! page an AI can write) keeps none and hands none to a seat or a thread. Its own process: the
//! user folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{read_log, seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_folder_page_keeps_and_hands_no_picture() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    // a picture kept from the built-in page before the user page is there
    let built_in = d.page(true).await;
    let pic = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n1234");
    let r = act(
        &d,
        &built_in,
        json!({"type": "media_put", "png_base64": pic}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let id = r.json["media_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &built_in,
        json!({"type": "thread_open", "title": "共同對話", "members": [{"seat": seat, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();

    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;

    let r = act(&d, &user, json!({"type": "media_put", "png_base64": pic})).await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only");
    let r = act(
        &d,
        &user,
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only");
    let r = act(
        &d,
        &user,
        json!({"type": "thread_send", "thread_id": t, "body": "x", "to": [seat], "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only");
    // the words alone still go (safe seat), nothing copied
    let r = act(
        &d,
        &user,
        json!({"type": "seat_input", "seat_id": seat, "text": "y"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(!cwd.join("附圖").exists(), "reason: copied_for_a_user_page");
    assert!(read_log(&cwd).len() <= 1);
    d.shutdown().await;
}
