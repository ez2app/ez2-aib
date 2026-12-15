#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 9ad07 12-15 (Andy's r40o screenshot: every seat's answer was 「沒做成:You've hit your weekly
//! limit · resets Dec 18 at 8pm (Asia/Taipei) · out of usage credits」): a turn that failed on
//! its account's limit comes back to the conversation in aibd's words, with when it frees in the
//! page's zone and `usage_limit` on the post; none of the program's English. Any other failure
//! keeps 「沒做成:<原因>」.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The seat's brought-back post answering `pid`, once it is there.
async fn answer(d: &Daemon, page: &str, t: &str, pid: &str) -> Value {
    let mut last = String::new();
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let v = d
            .call("GET", &format!("/api/v1/threads/{t}"), Some(page), None)
            .await;
        assert_eq!(v.code, 200, "{}", v.body);
        let posts = v.json["posts"].as_array().cloned().unwrap_or_default();
        if let Some(p) = posts
            .into_iter()
            .find(|p| p["reply_to"] == pid && p["auto"] == "turn_failed")
        {
            return p;
        }
        last = v.body;
    }
    panic!("reason: nothing_brought_back {last}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_at_its_accounts_limit_comes_back_in_aibds_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let page = d.page(true).await;
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "上限",
               "members": [{"seat": a, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    // no `to`: nothing is delivered, so no turn of the test's program answers first; the
    // origin is noted by hand as seat_send::redeliver would
    let ask = |text: &str| json!({"type": "thread_send", "thread_id": t, "body": text});
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    };

    let r = act(&d, &page, ask("做一件事")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_owned();
    aibd::reply_back::note(&a, &t, &pid, now() - 1);
    aibd::reply_back::heard(
        &a,
        "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":true,\"result\":\"You've hit your weekly limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei) \u{b7} out of usage credits\"}".as_bytes(),
    );
    let p = answer(&d, &page, &t, &pid).await;
    let body = p["body"].as_str().unwrap_or_default();
    assert!(!body.contains("hit your"), "reason: english_posted {p}");
    assert!(
        !body.starts_with("沒做成"),
        "reason: limit_as_any_failure {p}"
    );
    assert!(body.contains("用量到上限"), "reason: limit_not_said {p}");
    assert!(body.contains("12/18 20:00"), "reason: reset_not_said {p}");
    assert!(
        p["usage_limit"]["resets_at"].as_u64().is_some(),
        "reason: usage_limit_not_on_post {p}"
    );
    assert_eq!(p["failed"], p["body"], "reason: failed_kept_english {p}");
    assert!(p["calls"].as_array().is_none_or(|c| c.is_empty()));

    // any other failure keeps its own words
    let r = act(&d, &page, ask("再一件")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_owned();
    aibd::reply_back::note(&a, &t, &pid, now() - 1);
    aibd::reply_back::heard(
        &a,
        br#"{"type":"result","subtype":"success","is_error":true,"result":"API Error: 429 Too Many Requests"}"#,
    );
    let p = answer(&d, &page, &t, &pid).await;
    assert_eq!(
        p["body"], "沒做成:API Error: 429 Too Many Requests",
        "reason: other_failure_said_limit {p}"
    );
    assert!(
        p.get("usage_limit").is_none(),
        "reason: usage_limit_on_other {p}"
    );
    d.shutdown().await;
}
