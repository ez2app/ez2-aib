#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! `GET /api/v1/seat-watch` (COUNCIL-r40-chat-next6 item 2, condition B): the facts the
//! stuck-alert plugin judges, aibd's own readings, for the built-in page only. Its own process:
//! the user folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

fn fact_of<'a>(v: &'a Value, seat: &str) -> Option<&'a Value> {
    v["seats"].as_array()?.iter().find(|f| f["seat_id"] == seat)
}

/// SW1–SW4: a running seat is listed with its session, its status line's state and time, no
/// limit and no receipt; nothing a seat wrote but the state word; a seat, a user folder page and
/// no page are refused.
#[tokio::test(flavor = "multi_thread")]
async fn the_built_in_page_reads_each_working_seats_facts() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let page = d.page(true).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let now = json!({"type": "seat_now", "item": "祕密的工作項目", "done": 1, "total": 3,
        "state": "reply", "why": "等 9ad07", "next": "下一步"});
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&now.to_string()))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);

    // SW1 the facts
    let r = d.call("GET", "/api/v1/seat-watch", Some(&page), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["every_s"], aibd::seat_watch::EVERY_S);
    let f = fact_of(&r.json, &seat).unwrap_or_else(|| panic!("reason: not_listed {}", r.body));
    assert_eq!(f["session"], "running", "reason: session {f}");
    assert_eq!(f["now_state"], "reply", "reason: now_state {f}");
    assert!(f["now_at"].is_string(), "reason: no_now_at {f}");
    assert_eq!(f["start_failed"], false);
    assert!(f["limit_at"].is_null(), "reason: limit_without_one {f}");
    assert_eq!(f["receipt_in_flight"], false);
    // SW2 never a word the seat wrote
    for w in ["祕密的工作項目", "等 9ad07", "下一步"] {
        assert!(!r.body.contains(w), "reason: seat_words_shown {w}");
    }
    // SW3 the seat's own token: refused by the guard
    let r = d.call("GET", "/api/v1/seat-watch", Some(&tok), None).await;
    assert_eq!(r.code, 403, "reason: seat_reads {}", r.body);
    // SW4 a user folder page
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let r = d.call("GET", "/api/v1/seat-watch", Some(&user), None).await;
    assert_eq!(r.code, 403, "reason: user_page_reads {}", r.body);
    assert_eq!(r.json["code"], "seat_watch_built_in_page_only");
    d.shutdown().await;
}
