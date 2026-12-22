#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The problem report through `{"type":"support_preview"}` on `POST /api/v1/act` (a real aibd):
//! the confirmed built-in page gets the text; a user folder page, a seat and the start-up token
//! get nothing. And `aibd support` in a terminal.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_gets_the_report_and_only_what_it_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let seat_tok = aibd::seat_token::tokens().issue(&seat).unwrap();

    // without the self-check: under a test `current_exe` is the test program, not aibd
    let ask = r#"{"type":"support_preview","lang":"zh-TW","leave_out":["checks"]}"#;
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(ask)).await;
    assert_eq!(r.code, 200, "reason: page_reads {}", r.body);
    let text = r.json["text"].as_str().unwrap();
    assert!(text.starts_with("AIB 問題回報\n"), "reason: lang\n{text}");
    let version = format!("aib = {}\n", env!("CARGO_PKG_VERSION"));
    assert!(text.contains(&version), "reason: version\n{text}");
    // the built-in plugins are aibd's to say
    assert!(text.contains("duet-mailbox = "), "reason: builtins\n{text}");
    assert!(
        !text.contains("\nbuiltin_plugins = unread"),
        "reason: said_unread\n{text}"
    );
    assert!(!text.contains("config = "), "reason: left_out\n{text}");
    let name = r.json["file_name"].as_str().unwrap();
    assert!(
        name.starts_with("aib-support-") && name.ends_with("Z.txt"),
        "reason: file_name {name}"
    );

    let typo = r#"{"type":"support_preview","lang":"en","leave_out":["check"]}"#;
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(typo)).await;
    assert_eq!(r.code, 400, "reason: guessed {}", r.body);

    for (name, cred) in [
        ("user_folder_page", Some(user.as_str())),
        ("seat_token", Some(seat_tok.as_str())),
        ("startup_token", None),
    ] {
        let r = d.call("POST", "/api/v1/act", cred, Some(ask)).await;
        assert!(
            (400..500).contains(&r.code),
            "reason: {name} refused {}",
            r.body
        );
        assert!(!r.body.contains("aib = "), "reason: {name} got_it");
    }
    d.shutdown().await;
}

/// The whole way with nothing faked: aibd's own version, plugins and self-check.
#[test]
fn aibd_support_shows_its_own_self_check_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_aibd"))
        .args(["support", "--lang", "en"])
        .env("HOME", dir.path())
        .env("EZ2_AIB_HOME", dir.path().join("aib"))
        .env("AIBD_DATA_DIR", dir.path().join("data"))
        .output()
        .unwrap();
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(o.status.success(), "reason: rc\n{out}");
    let version = format!("aib = {}\n", env!("CARGO_PKG_VERSION"));
    assert!(out.contains(&version), "reason: version\n{out}");
    assert!(out.contains("\nconfig = ok\n"), "reason: self_check\n{out}");
    assert!(out.contains("duet-mailbox = "), "reason: builtins\n{out}");
    // every row and code of the real self-check is one the report knows
    assert!(!out.contains("\nrows_not_known ="), "reason: row\n{out}");
    assert!(!out.contains('?'), "reason: shape\n{out}");
    let home = dir.path().to_str().unwrap();
    assert!(!out.contains(home), "reason: path\n{out}");
    let made = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(made, 0, "reason: wrote_something");
}
