#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The limit a claude seat meets most, its account's five-hour one, in the words claude has for it
//! ("You've hit your session limit"): the seat goes on by itself on the next account, in the same
//! conversation, and is told so once. By those words alone, and with the line of the account's
//! numbers before them; what a seat says about such a limit moves nothing.
//!
//! One test in its own binary: the owner, the home and the accounts are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{act, keep_conversation, resumed, texts, until, Owner};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

const IDS: [&str; 3] = ["claude:first", "claude:a1", "claude:b2"];

/// How many lines aibd typed itself reached the seat in `cwd`, and the last one.
fn told(cwd: &Path) -> (usize, String) {
    let all: Vec<String> = texts(cwd)
        .into_iter()
        .filter(|t| t.contains("(aibd)"))
        .collect();
    (all.len(), all.last().cloned().unwrap_or_default())
}

async fn running_on(d: &Daemon, page: &str, seat: &str) -> String {
    let r = act(d, page, json!({"type": "acct_list"})).await;
    let on = r.json["seat_running"][seat].as_str();
    on.unwrap_or_default().to_owned()
}

async fn until_on(d: &Daemon, page: &str, seat: &str, id: &str, reason: &str) {
    for _ in 0..450 {
        if running_on(d, page, seat).await == id {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("reason: {reason} on {}", running_on(d, page, seat).await);
}

/// The seat in `cwd` goes on in its conversation and was told so once, not twice.
async fn goes_on_once(cwd: &Path, conv: &str, reason: &str) {
    until(reason, || resumed(cwd, conv) && told(cwd).0 > 0).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (n, last) = told(cwd);
    assert_eq!(n, 1, "reason: {reason} told {n} times: {last}");
    assert!(last.contains("同一個對話"), "reason: {reason} {last}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claude_seat_goes_on_when_its_session_limit_is_hit() {
    let _o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let home = dir.path().join("aib-home");
    let accounts = home.join("state").join("accounts");
    std::fs::create_dir_all(&accounts).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", true).unwrap();
    let list: Vec<Value> = IDS[1..]
        .iter()
        .map(|id| {
            json!({"id": id, "family": "claude", "label": id, "method": "oauth",
                "key_last4": null, "added_at": 1})
        })
        .collect();
    let file = accounts.join("book.json");
    let book = json!({"accounts": list, "order": {"claude": IDS}, "seats": {}});
    std::fs::write(&file, book.to_string()).unwrap();

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    for (n, words) in ["at its limit", "at its limit, with its numbers"]
        .into_iter()
        .enumerate()
    {
        let (from, to) = (IDS[n], IDS[n + 1]);
        let cwd = seat_dir(dir.path(), &format!("limit{n}"));
        let (s, _) = d.open("safe", &cwd).await;
        assert_eq!(running_on(&d, &page, &s).await, from, "the case {words}");
        let kept = match n {
            0 => claude.clone(),
            _ => accounts.join(from.replace(':', "-")),
        };
        let conv = keep_conversation(&kept, &cwd).await;
        // said by the seat in a turn that goes well: no limit
        let talk = "You've hit your session limit \u{b7} resets 3pm (Asia/Taipei)";
        owner::say(&d, &page, &s, &cwd, talk).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let limit = || {
            let b: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            b["limits"][from]["until"].as_u64()
        };
        assert!(limit().is_none(), "reason: talk_taken_for_a_limit");
        owner::say(&d, &page, &s, &cwd, words).await;
        until_on(&d, &page, &s, to, "session_limit_seat_left").await;
        goes_on_once(&cwd, &conv, "session_limit_seat_left").await;
        assert!(limit().is_some(), "reason: limit_not_kept");
    }
    d.shutdown().await;
}
