#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! afb95 REVIEW-seat-slash M1 / M2 end to end: a real aibd, a safe seat on the fake provider.
//! The built-in page's `message_send` reaches the seat as the text alone (the owner's `/name`
//! is the owner's skill, #999) and its row says `user_page: false`; while a user folder page
//! serves `/`, the same send reaches the seat as one block under aibd's mark (a `/name` there is
//! not the seat's skill) and its row says `user_page: true`. Its own test binary: the user
//! folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::MessageDb;
use harness::{log_with, seat_dir, Daemon};
use serde_json::{json, Value};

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

#[tokio::test(flavor = "multi_thread")]
async fn a_user_pages_slash_reaches_the_seat_in_aibds_block_and_its_row_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let send = json!({"type": "message_send", "to_seat": format!("seat:{seat}"),
        "body": "/probe-x hi"})
    .to_string();
    let lib = MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
    let user_page_of = |r: &harness::Reply| {
        let id = r.json["message"]["message_id"].as_str().unwrap().to_owned();
        lib.get(&id)
            .unwrap()
            .unwrap()
            .item
            .get("user_page")
            .cloned()
    };

    // the owner on the built-in page: the text alone, the row not a user page's
    let built_in = d.page(true).await;
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&send))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let log = log_with(&cwd, 1);
    assert_eq!(log.len(), 1, "reason: not_typed");
    assert_eq!(
        blocks_of(&log[0].1),
        vec!["/probe-x hi".to_owned()],
        "reason: owners_text_not_its_own_block"
    );
    assert_eq!(
        user_page_of(&r),
        Some(json!(false)),
        "reason: owners_row_marked"
    );

    // a user folder page serves `/`: its own pairing types in aibd's block, and so does the
    // built-in credential while the page is there (held_as_user_page)
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for (n, (who, cred)) in [
        ("user_page", &user),
        ("built_in_while_user_page", &built_in),
    ]
    .into_iter()
    .enumerate()
    {
        let r = d.call("POST", "/api/v1/act", Some(cred), Some(&send)).await;
        assert_eq!(r.code, 200, "{who} {}", r.body);
        let log = log_with(&cwd, n + 2);
        let b = blocks_of(&log[n + 1].1);
        assert!(
            b.len() == 1
                && b[0].starts_with("[aibd] 來自 用戶頁")
                && b[0].ends_with("\n/probe-x hi"),
            "reason: user_page_slash_starts_a_block {who} {b:?}"
        );
        assert_eq!(
            user_page_of(&r),
            Some(json!(true)),
            "reason: user_page_row_not_marked {who}"
        );
    }
    d.shutdown().await;
}
