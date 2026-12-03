#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 無終端機第 2 段 (3e53b 16:10 point 4): the page reads the end of aibd.log through
//! `{"type":"aib_log_tail"}` on `POST /api/v1/act`. A real aibd: the confirmed built-in page gets
//! the lines with this aibd's own start-up token masked; a user folder page, a seat and the
//! start-up token get nothing.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon};

const TAIL: &str = r#"{"type":"aib_log_tail"}"#;

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_reads_the_log_and_this_aibds_token_is_masked() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (_, token) = d.addr_token();
    let page = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let seat_tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    // a line that carries the token as printed, after whatever aibd wrote itself
    let log = data_path(dir.path()).join("aibd.log");
    let mut text = std::fs::read_to_string(&log).unwrap_or_default();
    text.push_str(&format!("log-tail-marker token={token}\n"));
    std::fs::write(&log, text).unwrap();

    let r = d.call("POST", "/api/v1/act", Some(&page), Some(TAIL)).await;
    assert_eq!(r.code, 200, "reason: page_reads {}", r.body);
    assert!(!r.body.contains(&token), "reason: token_masked {}", r.body);
    let logs = r.json["logs"].as_array().unwrap();
    assert_eq!(logs[0]["which"], "data", "reason: data_first {}", r.body);
    let lines: Vec<&str> = logs[0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l.as_str())
        .collect();
    assert_eq!(
        lines.last().copied(),
        Some("log-tail-marker token=***"),
        "reason: last_line {}",
        r.body
    );
    assert!(
        !r.body.contains(dir.path().to_str().unwrap()),
        "reason: no_folder_names"
    );

    for (name, cred) in [
        ("user_folder_page", Some(user.as_str())),
        ("seat_token", Some(seat_tok.as_str())),
        ("startup_token", None),
    ] {
        let r = d.call("POST", "/api/v1/act", cred, Some(TAIL)).await;
        assert!(
            (400..500).contains(&r.code),
            "reason: {name} refused {}",
            r.body
        );
        assert!(
            !r.body.contains("log-tail-marker"),
            "reason: {name} no lines"
        );
    }
    d.shutdown().await;
}
