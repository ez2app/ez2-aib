#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A safe seat (at open, at 重開, after aibd starts again) and a host seat are started with one
//! `--settings`, in which `Read` is refused; a safe seat's status-line gate is in the same one.
//! Read off the argument line the fake provider logs: what aibd itself built.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering::SeqCst;

/// The argv of each start the fake provider logged in `cwd`, once there are `n`.
fn starts(cwd: &Path, n: usize) -> Vec<Vec<String>> {
    let mut got = Vec::new();
    for _ in 0..150 {
        got = std::fs::read_to_string(cwd.join("fake-provider-args.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter_map(|(_, j)| serde_json::from_str(j).ok())
            .collect();
        if got.len() >= n {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(got.len(), n, "reason: starts {}", cwd.display());
    got
}

/// The one `--settings` of a start, `Read` refused in it.
fn settings(argv: &[String], when: &str) -> Value {
    let all: Vec<&[String]> = argv.windows(2).filter(|w| w[0] == "--settings").collect();
    assert_eq!(all.len(), 1, "reason: settings_count_{when} {argv:?}");
    let v: Value = serde_json::from_str(&all[0][1])
        .unwrap_or_else(|_| panic!("reason: settings_not_json_{when} {argv:?}"));
    assert_eq!(
        v["permissions"]["deny"],
        json!(["Read"]),
        "reason: rule_not_there_{when}"
    );
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn every_start_of_a_seat_with_no_file_tools_has_its_rule() {
    let n = host_seat::owner_says_yes();
    std::env::set_var("AIBD_SEAT_NOW_GATE", "1");
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let data = dir.path().join("data");
    let (wa, wb) = (seat_dir(dir.path(), "a"), seat_dir(dir.path(), "b"));
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    let (a, sa) = d.open("safe", &wa).await;
    let v = settings(&starts(&wa, 1)[0], "at_open");
    assert!(v["hooks"]["Stop"].is_array(), "reason: gate_lost_at_open");

    // 重開 (a change of model starts the seat the same way)
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{sa}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let b = json!({"type": "seat_restart", "seat_id": a, "idem_key": "srs-1"}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&b)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let two = starts(&wa, 2);
    assert_eq!(two[1], two[0], "reason: claude_restart_words");
    let v = settings(&two[1], "at_restart");
    assert!(
        v["hooks"]["Stop"].is_array(),
        "reason: gate_lost_at_restart"
    );

    host_seat::managed_host(&data, "mh_srs");
    let h = host_seat::open_host(&d, &page, &n, "mh_srs").await;
    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
    let cwd = |seat: &str| store.seat_meta(seat).unwrap().unwrap().cwd;
    let host_cwd = std::path::PathBuf::from(cwd(&h));
    settings(&starts(&host_cwd, 1)[0], "of_a_host_seat");

    // the gate off: the rule is there all the same
    std::env::remove_var("AIBD_SEAT_NOW_GATE");
    d.open("safe", &wb).await;
    let v = settings(&starts(&wb, 1)[0], "with_the_gate_off");
    assert!(v.get("hooks").is_none(), "reason: gate_on {v}");

    // aibd stops and starts again (as for an update): the seat is picked up with the rule
    let conv = store.seat_meta(&a).unwrap().unwrap().resume_id.unwrap();
    drop(store);
    let kept = aibd::revive::claude_dir_for(&claude, wa.to_str().unwrap());
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join(format!("{conv}.jsonl")), "{}\n").unwrap();
    d.shutdown().await;
    std::env::set_var("AIBD_SEAT_NOW_GATE", "1");
    let mut d = Daemon::start(dir.path()).await;
    let third = &starts(&wa, 3)[2];
    assert!(third.iter().any(|w| w == "--resume"), "{third:?}");
    settings(third, "after_aibd_starts_again");
    let as_new: Vec<&str> = third
        .iter()
        .map(|w| if w == "--resume" { "--session-id" } else { w })
        .collect();
    assert_eq!(as_new, two[0], "reason: claude_pick_up_words");

    // a host seat waits for the owner's own 重開, and has the rule then too
    let page = d.page(true).await;
    let asked = n.load(SeqCst);
    let mut b = json!({"type": "seat_restart", "seat_id": h, "idem_key": "srs-h1"});
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&b.to_string()))
        .await;
    assert_eq!(r.code, 202, "reason: host_restart_unasked {}", r.body);
    for _ in 0..100 {
        if n.load(SeqCst) > asked {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // the answer is written just after the window returns
    std::thread::sleep(std::time::Duration::from_millis(200));
    b["ticket"] = r.json["ticket"].clone();
    b["idem_key"] = json!("srs-h2");
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&b.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: host_not_restarted {}", r.body);
    let host = starts(&host_cwd, 2);
    settings(&host[1], "of_a_host_seat_started_again");
    assert_eq!(host[1], host[0], "reason: host_restart_words");
    d.shutdown().await;
}
