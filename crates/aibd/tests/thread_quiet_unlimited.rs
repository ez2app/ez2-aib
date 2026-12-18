#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-18 (9ad07 r46): the talk limit `unlimited` lifts a thread's "20 posts in a row with
//! no person" too; at `standard` the 21st seat post waits for a person as before.
//!
//! Its own binary: the level is the whole process's. It waits out one minute, so that the
//! thread's own 20 a minute is not what refuses.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

#[tokio::test(flavor = "multi_thread")]
async fn unlimited_lets_seats_post_past_twenty_without_a_person() {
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
    let r = act(
        page.clone(),
        json!({"type": "thread_open", "title": "安靜",
               "members": [{"seat": a, "role": "author"}, {"seat": b, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let post =
        |i: usize| json!({"type": "thread_send", "thread_id": t, "body": format!("第 {i} 則")});
    for i in 0..20 {
        let r = act(ta.clone(), post(i)).await;
        assert_eq!(r.code, 201, "reason: post_refused_early {i} {}", r.body);
    }
    tokio::time::sleep(std::time::Duration::from_secs(61)).await;
    let r = act(ta.clone(), post(20)).await;
    assert_eq!(r.code, 429, "reason: no_quiet_limit {}", r.body);
    assert!(r.body.contains("thread_needs_a_person"), "{}", r.body);
    let r = act(
        page.clone(),
        json!({"type": "talk_limit_set", "level": "unlimited"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(ta.clone(), post(21)).await;
    assert_eq!(
        r.code, 201,
        "reason: unlimited_kept_the_quiet_limit {}",
        r.body
    );
    let r = act(
        page.clone(),
        json!({"type": "talk_limit_set", "level": "standard"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(ta.clone(), post(22)).await;
    assert_eq!(
        r.code, 429,
        "reason: standard_lost_the_quiet_limit {}",
        r.body
    );
    aibd::seat_token::tokens().revoke(&a);
    d.shutdown().await;
}
