#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! AI Dev Flow: what is the person's is refused to a seat's own token on the real route (aeb5c
//! 2.3 L4: the source was read for the branch, the act was never sent; a branch above that takes
//! the act first would have stayed green). The graph's places (2.3 §8), the four (6.2), the
//! rollback acts (6.2.2) and a custom cell's making and yes (2.4 §1): 403 `page_only` each.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

const THE_PERSONS: [&str; 11] = [
    aibd::dev_flow_graph::LAYOUT_SET,
    aibd::dev_flow_four::SMALL_ADD,
    aibd::dev_flow_four::WAIT_ANSWER,
    aibd::dev_flow_four::USAGE_LIMIT_SET,
    aibd::dev_flow_rollback::ROLLBACK,
    aibd::dev_flow_rollback::ROLLBACK_UNDO,
    aibd::dev_flow_rollback::SNAPSHOT_RESTORE,
    aibd::dev_flow_custom::CREATE,
    aibd::dev_flow_custom::EDIT,
    aibd::dev_flow_custom::DECLINE,
    aibd::dev_flow_custom::GUARD_OK,
];

#[tokio::test(flavor = "multi_thread")]
async fn a_seats_token_does_none_of_the_persons_dev_flow_acts() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let token = aibd::seat_token::tokens().issue(&seat).unwrap();
    for act in THE_PERSONS {
        let body = json!({ "type": act, "idem_key": "k1" }).to_string();
        let r = d
            .call("POST", "/api/v1/act", Some(&token), Some(&body))
            .await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("page_only")),
            "reason: a_seat_reached {act} {}",
            r.body
        );
    }
}
