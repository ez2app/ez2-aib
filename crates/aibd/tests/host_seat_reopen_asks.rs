#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! A host seat started again from the page asks the owner (c2f0b DESIGN-host-reopen-owner r1;
//! 3e53b PREREAD-host-reopen-owner 11-29 conditions 1–4). pv11 opened a host seat with the
//! owner's fingerprint and then let 重開 / 換模型 / 清對話 start it again with none. One walk in
//! the real stores: each of the three is asked, with its own ticket (one act's does not pass for
//! another's); 換模型 writes nothing before the answer; a host no longer on the list is refused
//! before anyone is asked; a template for a host seat is not taken. Its own binary: the owner is
//! set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The seat's sessions that run now.
async fn running(d: &Daemon, seat: &str) -> Vec<String> {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    r.json["sessions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| {
                    s["seat_id"] == seat
                        && matches!(s["state"].as_str(), Some("running" | "pending"))
                })
                .filter_map(|s| s["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

async fn stop(d: &Daemon, seat: &str) {
    for sid in running(d, seat).await {
        let r = d
            .call("DELETE", &format!("/api/v1/sessions/{sid}"), None, None)
            .await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
    }
    for _ in 0..100 {
        if running(d, seat).await.is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: host_seat_never_stopped");
}

/// The window answers on its own thread: wait until `want` windows were answered.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

fn items(on: &[&str]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, _) in aibd::perm_tpl::ITEMS {
        m.insert(k.to_owned(), json!(on.contains(&k)));
    }
    Value::Object(m)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_seat_started_again_from_the_page_asks_the_owner_each_time() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    host_seat::managed_host(&data, "mh_r1");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_r1").await;
    stop(&d, &h).await;
    let restart = |key: &str, ticket: Option<&str>| {
        let mut b = json!({"type": "seat_restart", "seat_id": h, "idem_key": key});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b
    };

    // 重開 a stopped host seat: asked, nothing started before the answer
    let asked = n.load(Ordering::SeqCst);
    let r = act(&d, &page, restart("hr-1", None)).await;
    assert_eq!(
        r.code, 202,
        "reason: host_seat_restarted_unasked {}",
        r.body
    );
    assert_eq!(r.json["reason"], "owner_check_pending", "{}", r.body);
    let rt = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, asked + 1).await;
    assert!(
        running(&d, &h).await.is_empty(),
        "reason: started_before_the_owner"
    );

    // 清對話 is its own ask: its ticket does not restart the seat
    let asked = n.load(Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_clear", "seat_id": h, "handoff_at": "2026-11-29T09:00:00Z",
               "idem_key": "hr-c1"}),
    )
    .await;
    assert_eq!(r.code, 202, "reason: host_seat_cleared_unasked {}", r.body);
    let ct = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, asked + 1).await;
    let r = act(&d, &page, restart("hr-2", Some(&ct))).await;
    assert_eq!(r.code, 403, "reason: clear_ticket_restarted {}", r.body);
    assert!(running(&d, &h).await.is_empty());

    // the restart's own ticket: started
    let r = act(&d, &page, restart("hr-3", Some(&rt))).await;
    assert_eq!(
        r.code, 200,
        "reason: approved_host_restart_refused {}",
        r.body
    );

    // 換模型 on the running host seat: asked before the model is written or the seat stopped
    let asked = n.load(Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_model_set", "seat_id": h, "model": "sonnet", "idem_key": "hr-m1"}),
    )
    .await;
    assert_eq!(r.code, 202, "reason: host_seat_model_unasked {}", r.body);
    answered(&n, asked + 1).await;
    let r = d.call("GET", "/api/v1/seats", None, None).await;
    let me = r.json["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["seat_id"] == h.as_str())
        .cloned()
        .unwrap_or_default();
    assert_ne!(me["model"], "sonnet", "reason: model_written_unasked {me}");

    // a host taken off the list: the next ask is refused before the owner is asked
    let messages = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    assert!(messages.managed_host_remove("mh_r1").unwrap());
    let asked = n.load(Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_model_set", "seat_id": h, "model": "sonnet", "idem_key": "hr-m2"}),
    )
    .await;
    assert_eq!(r.code, 409, "reason: gone_host_asked {}", r.body);
    assert_eq!(r.json["code"], "host_unknown", "{}", r.body);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        n.load(Ordering::SeqCst),
        asked,
        "reason: window_for_a_gone_host"
    );

    // a template for a host seat is not taken (lowering one restarted it with no fingerprint)
    let r = act(
        &d,
        &page,
        json!({"type": "perm_template_add", "name": "主機用", "base": "host",
               "items": items(&["chat"])}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: host_template_taken {}", r.body);
    assert_eq!(r.json["code"], "template_base", "{}", r.body);
    d.shutdown().await;
}
