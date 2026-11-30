#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DESIGN-update-notice-08de5-1130 slice 2 (ebab8 11-23 09:11 standing rule: a built-in-page
//! gate has an integration test and a knife). While a user folder page serves `/`, neither its
//! own pairing nor a built-in credential is told whether a newer aibd is out (403 page_only);
//! with the page gone, the built-in page is answered; a seat's token and no credential never are. `bridge.json` turns the check off, so this
//! test sends nothing out. Its own test binary: the data folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_is_told_about_a_newer_aibd() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("bridge.json"), r#"{"update_check": false}"#).unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let built_in = d.page(true).await;
    let ask = serde_json::json!({"type": "update_check"}).to_string();
    // DESIGN-update-notice r3–r5 U1: update_compare sits behind the same gate
    let cmp = serde_json::json!({"type": "update_compare"}).to_string();
    // Andy 11-30 丙: update_seen too
    let seen =
        serde_json::json!({"type": "update_seen", "version": "0.2.0-preview.99"}).to_string();

    let web = data.join("web");
    std::fs::create_dir_all(&web).unwrap();
    let page = web.join("index.html");
    std::fs::write(&page, "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for (who, cred) in [
        ("user_page", &user),
        ("built_in_while_user_page", &built_in),
    ] {
        let r = d.call("POST", "/api/v1/act", Some(cred), Some(&ask)).await;
        assert_eq!(r.code, 403, "reason: update_told_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
        assert!(
            !r.body.contains("current"),
            "reason: version_shown_{who} {}",
            r.body
        );
        let r = d.call("POST", "/api/v1/act", Some(cred), Some(&cmp)).await;
        assert_eq!(r.code, 403, "reason: compare_told_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
        let r = d.call("POST", "/api/v1/act", Some(cred), Some(&seen)).await;
        assert_eq!(r.code, 403, "reason: seen_taken_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
    }

    std::fs::remove_file(&page).unwrap();
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&ask))
        .await;
    assert_eq!(r.code, 200, "reason: built_in_page_refused {}", r.body);
    assert_eq!(
        r.json["disabled"], true,
        "reason: switch_not_read {}",
        r.body
    );
    assert_eq!(r.json["current"], env!("CARGO_PKG_VERSION"), "{}", r.body);
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&cmp))
        .await;
    assert_eq!(r.code, 200, "reason: compare_built_in_refused {}", r.body);
    assert_eq!(
        r.json["disabled"], true,
        "reason: compare_switch_not_read {}",
        r.body
    );

    // 3e53b PREREAD-update-notice §3: a seat's token is refused (a seat may only send and read
    // its own mail: 400 unknown_act_type, 90856 10:28 on lin), and so is no credential
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&ask)).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (400, Some("unknown_act_type")),
        "reason: update_told_seat_token {}",
        r.body
    );
    // 3e53b REVIEW f70378798b L: nothing about a version in the answer
    for word in ["disabled", "newer", "latest"] {
        assert!(
            !r.body.contains(word),
            "reason: answered_seat_token {word} {}",
            r.body
        );
    }
    let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&seen)).await;
    assert_eq!(r.code, 400, "reason: seen_taken_seat_token {}", r.body);
    assert!(
        !r.body.contains("\"seen\""),
        "reason: seen_seat_token {}",
        r.body
    );
    let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&cmp)).await;
    assert_eq!(r.code, 400, "reason: compare_told_seat_token {}", r.body);
    assert!(
        !r.body.contains("versions"),
        "reason: compare_answered_seat_token {}",
        r.body
    );
    let r = d.call("POST", "/api/v1/act", None, Some(&ask)).await;
    assert!(
        r.code == 401 || r.code == 403,
        "reason: update_told_no_credential {} {}",
        r.code,
        r.body
    );
    assert!(
        !r.body.contains("disabled"),
        "reason: answered_no_credential {}",
        r.body
    );
    d.shutdown().await;
}
