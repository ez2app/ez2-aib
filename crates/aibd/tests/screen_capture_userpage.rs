#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! `screen_capture` is the built-in page's in this pairing only (5b560 12-08): a user folder
//! page (a page an AI can write) never starts the crosshair. Its own process: the user folder
//! is set once per process. `AIBD_TEST_SCREEN_DENY=1`: no crosshair on a test machine.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_user_folder_page_never_captures_the_screen() {
    std::env::set_var(aibd::screen_capture::DENY_ENV, "1");
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let built_in = d.page(true).await;
    let body = json!({"type": "screen_capture"}).to_string();
    // the built-in page reaches the act (told why it cannot, never page_only)
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&body))
        .await;
    assert_ne!(r.json["code"], "page_only", "{}", r.body);

    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let r = d
        .call("POST", "/api/v1/act", Some(&user), Some(&body))
        .await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    d.shutdown().await;
}
