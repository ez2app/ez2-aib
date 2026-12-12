#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! AI Dev Flow: what is the person's is refused to a seat's own token on the real route (aeb5c
//! 2.3 L4: the source was read for the branch, the act was never sent; a branch above that takes
//! the act first would have stayed green). The graph's places (2.3 §8), the four (6.2), the
//! rollback acts (6.2.2), a custom cell's making and yes (2.4 §1) and, since 2.4.5, every act that
//! is the person's: 403 `page_only` each. A safe seat's token does nothing of the flow at all.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

async fn daemon() -> (tempfile::TempDir, Daemon) {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    (dir, d)
}

/// Both halves in one test: the harness's aibd is one a process.
#[tokio::test(flavor = "multi_thread")]
async fn a_seats_token_does_none_of_the_persons_dev_flow_acts() {
    let (dir, d) = daemon().await;
    let (seat, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    let token = aibd::seat_token::tokens().issue(&seat).unwrap();
    for act in aibd::dev_flow_read::THE_PERSONS {
        let body = json!({ "type": act, "idem_key": "k1" }).to_string();
        let r = d
            .call("POST", "/api/v1/act", Some(&token), Some(&body))
            .await;
        // the queues say it once they run (dev_flow_queue's own tests hold their page_only):
        // here they may not, and nothing is done all the same
        if aibd::dev_flow_queue::is_act(&json!({ "type": act })) {
            assert!(r.code >= 400, "reason: a_seat_reached {act} {}", r.body);
            continue;
        }
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("page_only")),
            "reason: a_seat_reached {act} {}",
            r.body
        );
    }
    // 2.4.5 T6 (afb95 L2, N1): a safe seat's token sends none of the flow's acts, those the
    // seat's tool sends above all, nor one made later; it reads no council
    let copy = seat_dir(dir.path(), "wt01/b");
    let (safe, _) = d.open("safe", &copy).await;
    let safe = aibd::seat_token::tokens().issue(&safe).unwrap();
    // (seat_fetch is no act of the flow alone: a safe seat may fetch its registered repo. Another
    // seat's work it may not: seat_fetch.rs, a_safe_seat_brings_no_other_seats_work)
    let sent = aibd::dev_flow_tool::DOS.iter().filter_map(|x| x.act);
    let sent = sent.filter(|a| a.starts_with("dev_flow_"));
    for act in sent.chain(["dev_flow_made_later"]) {
        let body = json!({ "type": act }).to_string();
        let said = |r: &harness::Reply| (r.code, r.json["code"].as_str().map(str::to_owned));
        let r = d
            .call("POST", "/api/v1/act", Some(&safe), Some(&body))
            .await;
        assert_eq!(
            said(&r),
            (403, Some("mode_not_allowed".to_owned())),
            "reason: safe_seat_reached {act} {}",
            r.body
        );
        // T7a: the same from a dgrs seat reaches the act's own arm
        let r = d
            .call("POST", "/api/v1/act", Some(&token), Some(&body))
            .await;
        let code = said(&r).1;
        assert_ne!(
            code.as_deref(),
            Some("mode_not_allowed"),
            "reason: dgrs_seat_refused {act}"
        );
    }
    // a safe seat whose folder is a copy off another seat's brings none of that one's work
    let base = json!({ "base": dir.path().join("a"), "author": seat }).to_string();
    std::fs::write(copy.parent().unwrap().join("aibd-base.json"), base).unwrap();
    let body = json!({ "type": "seat_fetch", "sha": "0".repeat(40) }).to_string();
    let r = d
        .call("POST", "/api/v1/act", Some(&safe), Some(&body))
        .await;
    assert_eq!(r.code, 403, "reason: safe_seat_brought_work {}", r.body);
    assert!(r.body.contains("mode_not_allowed"), "{}", r.body);
    // 3.3.5: what waits for the person is the page's to read (afb95 on 91bba8274 N3)
    let waiting = "/api/v1/dev-flow/projects/dfp_1/waiting";
    for seat in [&token, &safe] {
        let r = d.call("GET", waiting, Some(seat), None).await;
        assert_eq!(r.code, 403, "reason: a_seat_read_it {}", r.body);
    }
    let council = "/api/v1/dev-flow/councils/dfc_1";
    let r = d.call("GET", council, Some(&safe), None).await;
    assert_eq!(r.json["code"], "mode_not_allowed", "{}", r.body);
    let r = d.call("GET", council, Some(&token), None).await;
    assert_ne!(r.json["code"], "mode_not_allowed", "{}", r.body);
}
