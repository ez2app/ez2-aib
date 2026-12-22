#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-22: a codex seat whose account is used up goes on by itself on the next account, end
//! to end on the fake `codex app-server`: the failed turn is heard, the move is shown and counted
//! down first (a codex conversation does not go along), then the seat runs on the other account.
//! Its own binary: it sets this process's AIB home with the account-relay plugin on. The clocks
//! are aibd's own (30 s each), so it takes up to two minutes.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{read_log, seat_dir, Daemon};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const NEXT: &str = "codex:a1";

/// How many threads codex was asked to start in `cwd` (one for each start of the seat).
fn threads(cwd: &std::path::Path) -> usize {
    read_log(cwd)
        .iter()
        .filter_map(|(_, l)| serde_json::from_slice::<Value>(l).ok())
        .filter(|v| v["method"] == "thread/start")
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_seat_goes_on_when_its_account_is_used_up() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let home = dir.path().join("aib-home");
    let accounts = home.join("state").join("accounts");
    let next = accounts.join(NEXT.replace(':', "-"));
    std::fs::create_dir_all(&next).unwrap();
    std::fs::write(next.join("auth.json"), "{}").unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", true).unwrap();
    let book = json!({"accounts": [{"id": NEXT, "family": "codex", "label": "B", "method": "oauth",
            "key_last4": null, "added_at": 1_797_253_740}],
        "order": {"codex": ["codex:first", NEXT]}, "seats": {}});
    let file = accounts.join("book.json");
    std::fs::write(&file, book.to_string()).unwrap();
    let on = |seat: &str| {
        let b: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        b["seats"][seat].as_str().map(str::to_owned)
    };

    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "cx");
    let (seat, _) = d.open_as("codex", "safe", &cwd).await;
    let cred = d.page(true).await;
    for _ in 0..100 {
        let r = d.act(Some(&cred), &seat, "used up").await;
        if r.code == 200 {
            break;
        }
        assert_eq!(r.json["code"], "seat_starting", "{}", r.body);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let end = Instant::now() + Duration::from_secs(170);
    let mut shown = false;
    while on(&seat).as_deref() != Some(NEXT) || threads(&cwd) < 2 {
        let ask = json!({"type": "acct_list"}).to_string();
        let r = d.call("POST", "/api/v1/act", Some(&cred), Some(&ask)).await;
        let card = &r.json["relay_countdown"][&seat];
        shown |= card["to"] == "B";
        // nothing is moved before its countdown was shown
        assert!(
            shown || on(&seat).is_none(),
            "reason: moved_with_no_warning {}",
            r.body
        );
        assert!(
            Instant::now() < end,
            "reason: codex_seat_waits_in_vain {}",
            r.body
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert!(shown, "reason: moved_with_no_warning");
    d.shutdown().await;
}
