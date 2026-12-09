#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The channel set from the page is in force at once (aeb5c REVIEW-pr960-2ce2d588cc L1): with
//! the same kept list, `update_check` and `update_compare` answer for the channel written a
//! moment ago, back and forth, without a new check. Its own process: the kept list is aibd's
//! one in memory.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_set_on_the_page_is_in_force_for_the_next_answer() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    // a preview far ahead of this build, and no newer release
    aibd::update_check::keep_list(json!([
        {"tag_name": "aibd-v9.0.0-preview.1", "prerelease": true, "draft": false,
         "published_at": "2026-12-08T10:00:00Z", "html_url": "https://github.com/x", "body": "n"}
    ]));
    for (channel, light, versions) in [
        ("stable", "none", json!([])),
        ("preview", "yellow", json!(["9.0.0-preview.1"])),
        ("stable", "none", json!([])),
    ] {
        let r = act(
            &d,
            &page,
            json!({"type": "update_channel_set", "channel": channel}),
        )
        .await;
        assert_eq!(r.code, 200, "{}", r.body);
        let c = act(&d, &page, json!({"type": "update_check"})).await;
        assert_eq!(c.code, 200, "{}", c.body);
        assert_eq!(
            c.json["channel_set"], channel,
            "reason: set_not_read {}",
            c.body
        );
        assert_eq!(
            c.json["light"], light,
            "reason: light_not_flipped {channel} {}",
            c.body
        );
        let m = act(&d, &page, json!({"type": "update_compare"})).await;
        assert_eq!(m.code, 200, "{}", m.body);
        let got: Vec<Value> = m.json["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["version"].clone())
            .collect();
        assert_eq!(
            json!(got),
            versions,
            "reason: compare_not_flipped {channel} {}",
            m.body
        );
    }
    d.shutdown().await;
}
