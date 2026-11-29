#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! C18 (3e53b F2): no seat reads a host seat's folder.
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

/// C18 (LIST §3b; 3e53b REVIEW F2): a seat that is the reviewer on an item a host seat is on
/// does not read the host seat's folder; the same reviewer reads a dgrs author's (the control).
#[tokio::test(flavor = "multi_thread")]
async fn no_seat_reads_a_host_seats_tree() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_c18t");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_c18t").await;
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "ra")).await;
    let (b, _) = d.open("dgrs", &seat_dir(dir.path(), "rb")).await;
    for (seat, role) in [(&h, "author"), (&b, "author"), (&a, "reviewer")] {
        let r = act(
            &d,
            &page,
            json!({"type": "assign_add", "node_id": "C18T", "seat_id": seat, "role": role}),
        )
        .await;
        assert_eq!(r.code, 200, "reason: assign {seat} {role} {}", r.body);
    }
    let ta = aibd::seat_token::tokens().issue_mode(&a, "dgrs").unwrap();
    for p in [
        format!("/api/v1/seats/{h}/tree"),
        format!("/api/v1/seats/{h}/tree/log"),
    ] {
        let r = d.call("GET", &p, Some(&ta), None).await;
        assert_eq!(r.code, 403, "reason: host_tree_read {p} {}", r.body);
        // tree_read answers {code: tree_read, reason: …} (3e53b / 90856: reason, not code)
        assert_eq!(r.json["code"], "tree_read", "{}", r.body);
        assert_eq!(r.json["reason"], "not_reviewer", "{}", r.body);
    }
    // the control: the same reviewer passes the reader for the dgrs author on the same item.
    // That author has no tree of a repo in this test, so the answer is the tree's own
    // (no_tree) or the tree itself; never a refused reader.
    let r = d
        .call("GET", &format!("/api/v1/seats/{b}/tree"), Some(&ta), None)
        .await;
    let read = r.code == 200;
    let past_the_reader = r.json["code"] == "tree_read" && r.json["reason"] == "no_tree";
    assert!(
        read || past_the_reader,
        "reason: control_reviewer_refused {} {}",
        r.code,
        r.body
    );
}
