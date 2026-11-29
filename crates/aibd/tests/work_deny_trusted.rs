#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 3e53b 11-29 15:33 / 15:43 N1: a claude work seat, at open and at 重開, is started with aibd's
//! own `<data>/trusted` in the sandbox's denyRead, and the status-line gate folded in after it
//! does not take that away. Read off the argument line the fake provider logs.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::{json, Value};
use std::path::Path;

/// The sandbox `--settings` of each start the fake provider logged in `cwd`, once there are `n`.
fn sandbox_settings(cwd: &Path, n: usize) -> Vec<Value> {
    let mut got = Vec::new();
    for _ in 0..100 {
        got = std::fs::read_to_string(cwd.join("fake-provider-args.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter_map(|(_, j)| serde_json::from_str::<Vec<String>>(j).ok())
            .filter_map(|a| {
                a.windows(2)
                    .filter(|w| w[0] == "--settings")
                    .filter_map(|w| serde_json::from_str::<Value>(&w[1]).ok())
                    .find(|v| v.get("sandbox").is_some())
            })
            .collect();
        if got.len() >= n {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    got
}

fn denies_trusted(v: &Value, data: &Path) -> bool {
    let want = data.canonicalize().unwrap().join("trusted");
    v["sandbox"]["filesystem"]["denyRead"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|d| {
            let p = Path::new(d);
            p.file_name().is_some_and(|n| n == "trusted")
                && p.parent()
                    .and_then(|q| q.canonicalize().ok())
                    .is_some_and(|q| q.join("trusted") == want)
        })
}
/// The closed list (08de5, 3e53b PRE-READ-work-sandbox r3) in a start's sandbox settings:
/// another seat's folder, the names that may not be there yet, aibd's own sessions folder and
/// the account's `.ssh` are read-denied; the seat's own folder and the one above it are not.
fn closed_list_missing(v: &Value, data: &Path, cwd: &Path, other: &Path) -> Vec<String> {
    let deny: Vec<&str> = v["sandbox"]["filesystem"]["denyRead"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let data = data.canonicalize().unwrap();
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
    let mut wrong = Vec::new();
    for want in [
        other.to_path_buf(),
        data.join("sites"),
        data.join("previews"),
        data.join("sessions"),
        data.join("seat-git"),
        home.join(".ssh"),
        home.join(".ez2-aib"),
    ] {
        if !deny.contains(&want.to_str().unwrap()) {
            wrong.push(format!("not denied: {}", want.display()));
        }
    }
    for never in [cwd, cwd.parent().unwrap(), data.as_path()] {
        if deny.contains(&never.to_str().unwrap()) {
            wrong.push(format!("denied: {}", never.display()));
        }
    }
    wrong
}

#[tokio::test(flavor = "multi_thread")]
async fn a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart() {
    std::env::set_var("AIBD_SEAT_NOW_GATE", "1");
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    // another seat's folder, there before this seat opens
    let other = aibd::folders::folder(&data, "seat-work").join("seat_other_0000");
    std::fs::create_dir_all(&other).unwrap();
    let other = other.canonicalize().unwrap();
    let body = json!({"persona_uid": "un0eba", "provider": "claude", "mode": "work"}).to_string();
    let r = d
        .call("POST", "/api/v1/seats/open", None, Some(&body))
        .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let sid = r.json["session"]["id"].as_str().unwrap().to_owned();
    let cwd = aibd::folders::folder(&data, "seat-work")
        .join(&seat)
        .canonicalize()
        .unwrap();
    let opened = sandbox_settings(&cwd, 1);
    assert_eq!(opened.len(), 1, "reason: no_sandbox_settings_at_open");
    assert!(
        denies_trusted(&opened[0], &data),
        "reason: trusted_readable_at_open {}",
        opened[0]
    );
    assert!(
        opened[0]["hooks"].is_object(),
        "reason: gate_not_folded {}",
        opened[0]
    );
    let wrong = closed_list_missing(&opened[0], &data, &cwd, &other);
    assert!(
        wrong.is_empty(),
        "reason: closed_list_at_open {wrong:?} {}",
        opened[0]
    );

    // 重開: stopped, then started again by the page
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{sid}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let cred = d.page(true).await;
    let b = json!({"type": "seat_restart", "seat_id": seat, "idem_key": "wdt-1"}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(&cred), Some(&b)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let both = sandbox_settings(&cwd, 2);
    assert_eq!(both.len(), 2, "reason: no_sandbox_settings_at_restart");
    assert!(
        denies_trusted(&both[1], &data),
        "reason: trusted_readable_at_restart {}",
        both[1]
    );
    assert!(
        both[1]["hooks"].is_object(),
        "reason: gate_not_folded_at_restart {}",
        both[1]
    );
    let wrong = closed_list_missing(&both[1], &data, &cwd, &other);
    assert!(
        wrong.is_empty(),
        "reason: closed_list_at_restart {wrong:?} {}",
        both[1]
    );
    d.shutdown().await;
}
