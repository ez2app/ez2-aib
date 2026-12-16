#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-16: after the r40x swap the safe seats 08fa8 / a74ea / 0ee26 could not be started
//! again from the page: each ended in a second, rc 1, `Error: Session ID <id> is already in
//! use.` A seat on an account (book.json `seats`) keeps its turns in that account's folder only;
//! the restart looked for `<id>.jsonl` in aibd's own claude folder, found none and started the
//! id anew (`--session-id`), which claude refuses for a conversation it has. Here a safe seat
//! whose conversation is in its account's folder only is started again from the page: it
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
async fn a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart() {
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
    let id = after(&starts(&w)[0], "--session-id").expect("reason: opened_without_an_id");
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
    let mut seen = Vec::new();
    for _ in 0..50 {
        seen = starts(&w);
        if seen.len() >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(seen.len() >= 2, "reason: no_second_start {seen:?}");
    let again = seen.last().unwrap();
    assert_eq!(
        after(again, "--resume").as_deref(),
        Some(id.as_str()),
        "reason: started_anew {again:?}"
    );
    assert!(
        !again.iter().any(|a| a == "--session-id"),
        "reason: session_id_of_a_kept_conversation {again:?}"
    );
    // still running a while later: not ended in a second
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    let list = r.json["sessions"].as_array().cloned().unwrap_or_default();
    assert!(
        list.iter()
            .any(|s| s["id"] == sid.as_str() && s["state"] == "running"),
        "reason: restart_ended {}",
        r.body
    );
    d.shutdown().await;
}
