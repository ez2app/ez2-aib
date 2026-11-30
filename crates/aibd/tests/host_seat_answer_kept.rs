#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! C18 slice 2: a host seat's brought-back turn answer stays in its own window.
//! Its own binary: the owner is set once, before aibd starts (support/host_seat_open.rs).

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// C18 (3e53b PREREAD r1 point 1 a): the owner calls the host seat in a conversation another
/// seat is in; at the end of its turn aibd does not post its answer there (one fence, where
/// every post as a seat goes: threads::send_as), and puts its own fixed words instead.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_seats_answer_stays_in_its_own_window() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_c18b");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_c18b").await;
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "主機",
               "members": [{"seat": a, "role": "author"}, {"seat": h, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "to": [h], "body": "owner-words-c18"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"]
        .as_str()
        .or_else(|| r.json["post"]["id"].as_str())
        .unwrap_or_else(|| panic!("reason: no_post_id {}", r.body))
        .to_owned();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    aibd::reply_back::note(&h, &t, &pid, at - 1);
    aibd::reply_back::heard(
        &h,
        br#"{"type":"result","subtype":"success","is_error":false,"result":"host-secret-words"}"#,
    );
    let mut kept = false;
    let mut last = String::new();
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let v = d
            .call("GET", &format!("/api/v1/threads/{t}"), Some(&page), None)
            .await;
        assert_eq!(v.code, 200, "{}", v.body);
        let posts = v.json["posts"].as_array().cloned().unwrap_or_default();
        assert!(
            !v.body.contains("host-secret-words"),
            "reason: host_answer_posted {}",
            v.body
        );
        let from_h = format!("seat:{h}");
        assert!(
            !posts.iter().any(|p| p["from_seat"] == from_h.as_str()),
            "reason: a_post_as_the_host_seat {}",
            v.body
        );
        kept = posts.iter().any(|p| {
            p["auto"] == aibd::reply_back::HOST_KEPT_AUTO
                && p["body"] == aibd::reply_back::HOST_KEPT
        });
        last = v.body;
        if kept {
            break;
        }
    }
    assert!(kept, "reason: no_fixed_words {last}");
}
