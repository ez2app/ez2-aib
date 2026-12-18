#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The message-limit switch (DESIGN-talk-limit-switch r0): only the built-in page in this
//! pairing moves one seat's hour; a seat's own token and a user folder page are refused (403
//! page_only), a level that is not one of the four is 400, and the level written is in the
//! data folder for the next start. The cabin's hour and the rounds are in every answer as they
//! stay.
//!
//! One test in its own binary: the level is the whole process's, as it is the whole machine's.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon};

fn set(level: &str) -> String {
    serde_json::json!({"type": "talk_limit_set", "level": level}).to_string()
}

const STATUS: &str = r#"{"type":"talk_limit_status"}"#;

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_moves_one_seats_hour() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let act = |c: String, b: String| {
        let d = &d;
        async move { d.call("POST", "/api/v1/act", Some(&c), Some(&b)).await }
    };

    // a seat's token neither moves nor reads the switch
    for b in [set("off"), set("unlimited"), STATUS.to_owned()] {
        let r = act(tok.clone(), b).await;
        assert_eq!(r.code, 403, "reason: seat_token_moved_the_limit {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
    }
    // a user folder page: HTML an AI can write
    for l in ["off", "unlimited"] {
        let r = act(user.clone(), set(l)).await;
        assert_eq!(r.code, 403, "reason: user_page_moved_the_limit {}", r.body);
    }
    assert_eq!(
        aibd::talk_limit::read(&data_path(dir.path())),
        aibd::talk_limit::Level::Standard,
        "reason: refused_set_written"
    );

    let r = act(cred.clone(), STATUS.to_owned()).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["level"], "standard", "{}", r.body);
    assert_eq!(r.json["seat_per_hour"], 60, "{}", r.body);
    assert_eq!(r.json["cabin_per_hour"], 360, "{}", r.body);
    assert_eq!(r.json["round_limit"], 40, "{}", r.body);

    let r = act(cred.clone(), set("huge")).await;
    assert_eq!(r.code, 400, "reason: odd_level_taken {}", r.body);

    let r = act(cred.clone(), set("wide")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["done"], true, "{}", r.body);
    assert_eq!(r.json["from"], "standard", "{}", r.body);
    assert_eq!(r.json["seat_per_hour"], 240, "{}", r.body);
    // kept for the next start
    assert_eq!(
        aibd::talk_limit::read(&data_path(dir.path())),
        aibd::talk_limit::Level::Wide,
        "reason: level_not_kept"
    );

    let r = act(cred.clone(), set("off")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["from"], "wide", "{}", r.body);
    let r = act(cred.clone(), STATUS.to_owned()).await;
    assert_eq!(r.json["level"], "off", "{}", r.body);
    assert!(r.json["seat_per_hour"].is_null(), "{}", r.body);
    assert_eq!(
        r.json["cabin_per_hour"], 360,
        "reason: off_lifted_the_cabin_hour {}",
        r.body
    );
    assert_eq!(
        r.json["round_limit"], 40,
        "reason: off_lifted_the_rounds {}",
        r.body
    );
    assert_eq!(
        aibd::talk_limit::read(&data_path(dir.path())),
        aibd::talk_limit::Level::Off
    );

    // Andy 12-18: unlimited, from the built-in page only; it says the two stops lifted and the
    // minute's pace kept, and is kept for the next start
    let r = act(cred.clone(), set("unlimited")).await;
    assert_eq!(r.code, 200, "reason: unlimited_refused {}", r.body);
    assert_eq!(r.json["from"], "off", "{}", r.body);
    assert!(r.json["round_limit"].is_null(), "{}", r.body);
    assert!(r.json["cabin_per_hour"].is_null(), "{}", r.body);
    assert_eq!(r.json["per_minute"], 6, "{}", r.body);
    assert_eq!(
        aibd::talk_limit::read(&data_path(dir.path())),
        aibd::talk_limit::Level::Unlimited,
        "reason: unlimited_not_kept"
    );
    let r = act(cred.clone(), set("standard")).await;
    assert_eq!(r.json["from"], "unlimited", "{}", r.body);
    assert_eq!(r.json["round_limit"], 40, "{}", r.body);
}
