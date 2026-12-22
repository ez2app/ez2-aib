#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The ways a claude seat leaves its account besides a limit (Andy 12-22): its owner disables the
//! account and ticks 「接續」; the account is not paid for; it is signed out; and 「現在就換」 from a
//! page that is closed before the answer. Each time the seat goes on by itself on the next account,
//! in the same conversation, and one that was stopped at its work is told so once; an account that
//! refused it is said to be in trouble.
//!
//! One test in its own binary: the owner, the home and the accounts are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{act, keep_conversation, resumed, texts, until, Owner};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

const IDS: [&str; 5] = [
    "claude:first",
    "claude:a1",
    "claude:b2",
    "claude:c3",
    "claude:d4",
];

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
async fn a_claude_seat_goes_on_when_its_account_is_disabled_unpaid_signed_out_or_left() {
    let o = Owner::set();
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
    let trouble = |id: &str| {
        let b: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let kind = b["trouble"][id]["kind"].as_str();
        kind.unwrap_or_default().to_owned()
    };

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    // disabled, 「接續」 ticked
    let one = seat_dir(dir.path(), "one");
    let (a, _) = d.open("safe", &one).await;
    let conv = keep_conversation(&claude, &one).await;
    assert_eq!(running_on(&d, &page, &a).await, IDS[0]);
    let off = json!({"type": "acct_disable", "provider": "claude", "id": IDS[0],
        "stop_seats": true, "rejoin": true});
    let r = act(&d, &page, off).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_on(&d, &page, &a, IDS[1], "disabled_seat_left").await;
    goes_on_once(&one, &conv, "disabled_seat_left").await;

    // not paid for, then signed out: each a new seat, on the account that is next then
    for (n, (words, kind)) in [("unpaid", "payment"), ("signed out", "login")]
        .into_iter()
        .enumerate()
    {
        let (from, to) = (IDS[n + 1], IDS[n + 2]);
        let cwd = seat_dir(dir.path(), kind);
        let (s, _) = d.open("safe", &cwd).await;
        assert_eq!(running_on(&d, &page, &s).await, from, "the case {words}");
        let kept = accounts.join(from.replace(':', "-"));
        let conv = keep_conversation(&kept, &cwd).await;
        owner::say(&d, &page, &s, &cwd, words).await;
        until_on(&d, &page, &s, to, "refused_seat_left").await;
        goes_on_once(&cwd, &conv, "refused_seat_left").await;
        assert_eq!(trouble(from), kind, "reason: trouble_not_kept {words}");
    }

    // 「現在就換」, and the page is closed the moment it is asked: done to its end all the same
    let cwd = seat_dir(dir.path(), "closed");
    let (s, _) = d.open("safe", &cwd).await;
    assert_eq!(running_on(&d, &page, &s).await, IDS[3], "the case");
    let conv = keep_conversation(&accounts.join(IDS[3].replace(':', "-")), &cwd).await;
    let mut now = json!({"type": "seat_acct_pin", "seat_id": s, "id": IDS[4], "now": true});
    let n = o.asked.load(Ordering::SeqCst);
    let r = act(&d, &page, now.clone()).await;
    assert_eq!(r.code, 202, "{}", r.body);
    o.answered(n + 1).await;
    now["ticket"] = r.json["ticket"].clone();
    let (addr, body, cred) = (d.addr_token().0, now.to_string(), page.clone());
    tokio::task::spawn_blocking(move || {
        let mut c = std::net::TcpStream::connect(addr).unwrap();
        write!(
            c,
            "POST /api/v1/act HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {cred}\r\n\
             Idempotency-Key: closed-1\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        // long enough for the request to be read, too short for a seat to stop and start
        c.set_read_timeout(Some(Duration::from_millis(60))).unwrap();
        let early = c.read(&mut [0u8; 1]).is_ok_and(|n| n > 0);
        assert!(!early, "the case: it was answered before the page closed");
    })
    .await
    .unwrap();
    until_on(&d, &page, &s, IDS[4], "left_with_the_page").await;
    until("left_with_the_page", || resumed(&cwd, &conv)).await;
    // it was in no turn: nothing to go on with, so nothing is said to it
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(told(&cwd).0, 0, "reason: idle_seat_told {}", told(&cwd).1);
    d.shutdown().await;
}
