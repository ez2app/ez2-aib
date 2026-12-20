#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! How many attachments one text carries (DESIGN-attach8-drafts-18992, 9ad07 12-18): only the
//! built-in page in this pairing moves the number (a seat's own token and a user folder page are
//! 403 page_only), a number outside 1 to 12 is 400, the number written is in the data folder for
//! the next start, the version lists it, and a `seat_input` past it is 400 too_many_attachments
//! with the number and the count before any attachment is read.
//!
//! One test in its own binary: the number is the whole process's, as it is the whole machine's.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon};

fn set(max: i64) -> String {
    serde_json::json!({"type": "attach_limit_set", "max": max}).to_string()
}

const STATUS: &str = r#"{"type":"attach_limit_status"}"#;

/// A `seat_input` with `n` picture ids aibd does not keep.
fn send(seat: &str, n: usize) -> String {
    let ids = vec![serde_json::json!("md_0000000000000000"); n];
    serde_json::json!({"type": "seat_input", "seat_id": seat, "text": "看", "media": ids})
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_moves_the_attachments_number() {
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
    let listed = || {
        let (d, c) = (&d, cred.clone());
        async move {
            let v = d.call("GET", "/api/v1/version", Some(&c), None).await;
            assert_eq!(v.code, 200, "{}", v.body);
            v.json["capabilities"]["attach"].clone()
        }
    };

    // a seat's token neither moves nor reads the number
    for b in [set(3), STATUS.to_owned()] {
        let r = act(tok.clone(), b).await;
        assert_eq!(
            r.code, 403,
            "reason: seat_token_moved_the_number {}",
            r.body
        );
        assert!(r.body.contains("page_only"), "{}", r.body);
    }
    // a user folder page: HTML an AI can write
    let r = act(user.clone(), set(3)).await;
    assert_eq!(r.code, 403, "reason: user_page_moved_the_number {}", r.body);
    assert_eq!(
        aibd::attach_limit::read(&data_path(dir.path())),
        8,
        "reason: refused_set_written"
    );

    let r = act(cred.clone(), STATUS.to_owned()).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["max"], 8, "{}", r.body);
    assert_eq!(r.json["min"], 1, "{}", r.body);
    assert_eq!(r.json["ceiling"], 12, "{}", r.body);
    assert_eq!(listed().await["max"], 8, "reason: version_not_listed");

    // eight go past the count (refused later: aibd keeps none of these pictures); nine do not
    let r = act(cred.clone(), send(&seat, 8)).await;
    assert_ne!(
        r.json["code"], "too_many_attachments",
        "reason: eight_refused {}",
        r.body
    );
    let r = act(cred.clone(), send(&seat, 9)).await;
    assert_eq!(r.code, 400, "reason: nine_taken {}", r.body);
    assert_eq!(r.json["code"], "too_many_attachments", "{}", r.body);
    assert_eq!(r.json["max"], 8, "{}", r.body);
    assert_eq!(r.json["got"], 9, "{}", r.body);

    for bad in [0, 13, -1] {
        let r = act(cred.clone(), set(bad)).await;
        assert_eq!(r.code, 400, "reason: odd_number_taken {bad} {}", r.body);
    }

    let r = act(cred.clone(), set(3)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["done"], true, "{}", r.body);
    assert_eq!(r.json["from"], 8, "{}", r.body);
    assert_eq!(r.json["max"], 3, "{}", r.body);
    // kept for the next start, listed, and held
    assert_eq!(
        aibd::attach_limit::read(&data_path(dir.path())),
        3,
        "reason: number_not_kept"
    );
    assert_eq!(listed().await["max"], 3, "reason: version_not_moved");
    let r = act(cred.clone(), send(&seat, 3)).await;
    assert_ne!(
        r.json["code"], "too_many_attachments",
        "reason: three_refused {}",
        r.body
    );
    let r = act(cred.clone(), send(&seat, 4)).await;
    assert_eq!(
        r.json["code"], "too_many_attachments",
        "reason: four_taken {}",
        r.body
    );
    assert_eq!(r.json["max"], 3, "{}", r.body);
    assert_eq!(r.json["got"], 4, "{}", r.body);

    let r = act(cred.clone(), set(12)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["from"], 3, "{}", r.body);
    let r = act(cred.clone(), STATUS.to_owned()).await;
    assert_eq!(r.json["max"], 12, "{}", r.body);
    assert_eq!(listed().await["max"], 12);
    let r = act(cred.clone(), send(&seat, 13)).await;
    assert_eq!(
        r.json["code"], "too_many_attachments",
        "reason: past_ceiling {}",
        r.body
    );
    assert_eq!(r.json["got"], 13, "{}", r.body);
    assert_eq!(aibd::attach_limit::read(&data_path(dir.path())), 12);
}
