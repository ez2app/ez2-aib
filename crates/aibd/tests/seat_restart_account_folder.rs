#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-16: after the r40x swap the safe seats 08fa8 / a74ea / 0ee26 could not be started
//! again from the page: each ended in a second, rc 1, `Error: Session ID <id> is already in
//! use.` A seat on an account (book.json `seats`) keeps its turns in that account's folder only;
//! the restart looked for `<id>.jsonl` in aibd's own claude folder, found none and started the
//! id anew (`--session-id`), which claude refuses for a conversation it has. Here a safe seat
//! whose conversation is in its account's folder only is started again from the page, then
//! comes back after aibd stopped and started again (N-revive, the next swap's way): each time it
//! resumes it and runs. Its own binary: it sets this process's AIB home once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

const ACCT: &str = "claude:0a1b2c3d4e5f";

fn starts(cwd: &std::path::Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(cwd.join("fake-provider-args.log"))
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|l| l.ends_with('\n'))
        .filter_map(|l| l.trim_end().split_once(' '))
        .filter_map(|(_, list)| serde_json::from_str(list).ok())
        .collect()
}

fn after(argv: &[String], flag: &str) -> Option<String> {
    argv.iter()
        .position(|a| a == flag)
        .and_then(|i| argv.get(i + 1).cloned())
}

/// claude's project folder name for `cwd` (aib_seatopen::claude_project_dir)
fn project(cwd: &std::path::Path) -> String {
    cwd.to_str()
        .unwrap()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart_and_rejoin() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    // aibd's own claude folder: none of the seat's turns are kept here
    let own = dir.path().join("claude-config");
    std::fs::create_dir_all(own.join("projects")).unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", &own);
    let home = dir.path().join("aib-home");
    let accounts = home.join("state").join("accounts");
    let acct = accounts.join(ACCT.replace(':', "-"));
    std::fs::create_dir_all(&acct).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    // the plugin on: off, a seat starts on the first account (below)
    let relay = |on: bool| {
        aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", on).unwrap();
    };
    relay(true);
    let book = |seats: Value| {
        json!({"accounts": [{"id": ACCT, "family": "claude", "label": "第一", "method": "oauth",
                "key_last4": null, "added_at": 1_797_253_740}],
               "order": {"claude": [ACCT, "claude:first"]}, "seats": seats})
    };
    std::fs::write(
        accounts.join("book.json"),
        serde_json::to_vec(&book(json!({}))).unwrap(),
    )
    .unwrap();

    let w = seat_dir(dir.path(), "safe-seat");
    // the fake answers --session-id of a kept conversation as claude does
    std::fs::write(w.join("fake-claude-session-ids"), "").unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, first) = d.open("safe", &w).await;
    // "running" is said before the fake has written its argv (as tests/rejoin.rs waits)
    let id = after(&started(&w, 1, "open").await[0], "--session-id")
        .expect("reason: opened_without_an_id");
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{first}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    // the seat is on the account, and its claude kept the conversation in that folder only
    std::fs::write(
        accounts.join("book.json"),
        serde_json::to_vec(&book(Value::Object(
            [(seat.clone(), json!(ACCT))].into_iter().collect(),
        )))
        .unwrap(),
    )
    .unwrap();
    let kept = acct.join("projects").join(project(&w));
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join(format!("{id}.jsonl")), "{\"type\":\"user\"}\n").unwrap();

    let cred = d.page(true).await;
    let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": "acct-restart"});
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_restarted {}", r.body);
    let sid = r.json["session_id"].as_str().unwrap().to_owned();
    let running = comes_back(&d, &w, &seat, &id, 2, "page_restart").await;
    assert_eq!(running, sid, "reason: another_session_running");

    // 001c4 / 9ad07 (DESIGN-swap-r40y): at a swap aibd stops with the seat running and starts
    // again on the same data; N-revive brings the seat back the same way
    d.shutdown().await;
    let mut d = Daemon::start(dir.path()).await;
    let running = comes_back(&d, &w, &seat, &id, 3, "rejoin").await;

    // Andy 12-22 「沒開只能用主帳號」: the plugin off, its next start is on the first account, in
    // the same conversation: the turns since are carried over the older copy that account's
    // folder kept, and that copy stays beside it
    let mine = own.join("projects").join(project(&w));
    std::fs::create_dir_all(&mine).unwrap();
    let old = mine.join(format!("{id}.jsonl"));
    std::fs::write(&old, "{\"type\":\"old\"}\n").unwrap();
    std::fs::File::options()
        .append(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(900))
        .unwrap();
    relay(false);
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{running}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let cred = d.page(true).await;
    let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": "acct-restart-off"});
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_restarted_off {}", r.body);
    comes_back(&d, &w, &seat, &id, 4, "plugin_off").await;
    let kept: Value =
        serde_json::from_slice(&std::fs::read(accounts.join("book.json")).unwrap()).unwrap();
    assert!(
        kept["seats"].get(&seat).is_none(),
        "reason: not_on_the_first_account {kept}"
    );
    assert_eq!(
        std::fs::read_to_string(&old).unwrap(),
        "{\"type\":\"user\"}\n",
        "reason: turns_since_dropped"
    );
    assert_eq!(
        std::fs::read_dir(&mine).unwrap().count(),
        2,
        "reason: old_copy_lost"
    );
    d.shutdown().await;
}

/// The seat's `n`th start resumed `id` (no `--session-id`) and the seat still runs 1.5 s later
/// (claude ends a refused start at once): the session that runs.
async fn comes_back(
    d: &Daemon,
    w: &std::path::Path,
    seat: &str,
    id: &str,
    n: usize,
    why: &str,
) -> String {
    let seen = started(w, n, why).await;
    let again = &seen[n - 1];
    // afb95 12-16: the receipt shows the argv the provider got (events keep argc / argv0 only)
    eprintln!("ARGV {why} {}", serde_json::json!(again));
    assert_eq!(
        after(again, "--resume").as_deref(),
        Some(id),
        "reason: {why}_started_anew {again:?}"
    );
    assert!(
        !again.iter().any(|a| a == "--session-id"),
        "reason: {why}_session_id_of_a_kept_conversation {again:?}"
    );
    // still running a while later: not ended in a second
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    let list = r.json["sessions"].as_array().cloned().unwrap_or_default();
    let running: Vec<&Value> = list.iter().filter(|s| s["state"] == "running").collect();
    assert_eq!(running.len(), 1, "reason: {why}_ended {}", r.body);
    running[0]["id"].as_str().unwrap().to_owned()
}

/// The seat's starts once there are `n` whole lines.
async fn started(w: &std::path::Path, n: usize, why: &str) -> Vec<Vec<String>> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let seen = starts(w);
        if seen.len() >= n {
            return seen;
        }
        assert!(
            std::time::Instant::now() < end,
            "reason: {why}_no_start {seen:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
