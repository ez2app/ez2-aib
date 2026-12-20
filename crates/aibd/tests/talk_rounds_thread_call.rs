#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-18 (9ad07 r46): the person calling a seat in a shared conversation is the person
//! speaking to it: once the post is written into the seat, the rounds of every pair it is in
//! count again from 0, as when the person types in its own box (before, only that box did, and
//! an @ in a shared conversation woke the seats but left two of them stopped at 40).
//!
//! Its own binary: the rounds are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

#[tokio::test(flavor = "multi_thread")]
async fn a_persons_call_in_a_shared_conversation_counts_the_rounds_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let act = |c: String, v: Value| {
        let d = &d;
        async move {
            d.call("POST", "/api/v1/act", Some(&c), Some(&v.to_string()))
                .await
        }
    };
    for i in 0..2 {
        let r = act(
            ta.clone(),
            json!({"type": "seat_send", "to": b, "text": format!("第 {i} 封")}),
        )
        .await;
        assert!(r.code == 200 || r.code == 202, "{}", r.body);
    }
    assert_eq!(
        aibd::seat_send::rounds_between(&a, &b),
        2,
        "reason: rounds_not_counted"
    );
    let r = act(
        page.clone(),
        json!({"type": "thread_open", "title": "共同對話",
               "members": [{"seat": a, "role": "author"}, {"seat": b, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        page.clone(),
        json!({"type": "thread_send", "thread_id": t, "to": [b], "body": "繼續"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let mut left = u32::MAX;
    for _ in 0..200 {
        left = aibd::seat_send::rounds_between(&a, &b);
        if left == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(left, 0, "reason: person_call_did_not_count_again");
    aibd::seat_token::tokens().revoke(&a);
    d.shutdown().await;
}
