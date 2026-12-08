#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! TP5 (B42; afb95 on the B42 design, M1 / Q4): a user folder page keeps no long text and hands
//! none on. Its own test binary, as media_userpage.rs: the web source a user folder sets is the
//! whole process's, so any other test beside it would read as a user folder page too.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{read_log, seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_folder_page_keeps_and_hands_no_long_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let built_in = d.page(true).await;
    let r = act(
        &d,
        &built_in,
        json!({"type": "text_put", "text": "一份長文"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let id = r.json["media_id"].as_str().unwrap().to_string();

    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for body in [
        json!({"type": "text_put", "text": "x"}),
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    ] {
        let r = act(&d, &user, body.clone()).await;
        assert_eq!(r.code, 403, "{body}: {}", r.body);
        assert_eq!(r.json["code"], "page_only", "{body}: {}", r.body);
    }
    assert!(!cwd.join("附件").exists(), "reason: copied_for_a_user_page");
    assert!(read_log(&cwd).is_empty(), "reason: typed_for_a_user_page");
    d.shutdown().await;
}
