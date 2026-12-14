#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! G1 end to end (RETRO-pv17-6770f-1206 C7, ebab8 12-06 07:12: before the cabin pilot): the
//! environment the started program of a seat really has. A seat nobody moved runs with its own
//! three names and no `AIB_SEAT_CODE`; once the owner has moved an old code into it, its next
//! start (aibd restarts and brings the seat back) has `AIB_SEAT_CODE=<that code>`, and the seat
//! beside it still has none. Read from what the fake provider wrote of its own environment,
//! not from what `seat_env` returns.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The lines the fake provider wrote in `cwd`, one a start: the names aibd set and their
/// values. Waits up to 15 s for `n` whole lines.
fn envs_of(cwd: &std::path::Path, n: usize) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let text = std::fs::read_to_string(cwd.join("fake-provider-env.log")).unwrap_or_default();
        let whole = text.rfind('\n').map_or("", |i| &text[..=i]);
        let rows: Vec<Value> = whole
            .lines()
            .map(|l| serde_json::from_str(l.split_once(' ').unwrap().1).unwrap())
            .collect();
        if rows.len() >= n {
            return rows;
        }
        assert!(
            Instant::now() < end,
            "reason: no_env_line {} of {n} in {}",
            rows.len(),
            cwd.display()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_moved_seat_s_next_start_has_its_old_code_in_its_environment_and_the_other_has_not() {
    let dir = tempfile::tempdir().unwrap();
    let (a_dir, b_dir) = (seat_dir(dir.path(), "a"), seat_dir(dir.path(), "b"));
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &a_dir).await;
    let (b, _) = d.open("safe", &b_dir).await;
    // nobody moved: the three names, no code
    for (seat, cwd) in [(&a, &a_dir), (&b, &b_dir)] {
        let own = envs_of(cwd, 1).remove(0);
        assert_eq!(own["AIB_SEAT_ID"], seat.as_str(), "{own}");
        assert!(own["AIB_PERSONA_UID"].is_string(), "{own}");
        assert!(own["AIB_PERSONA_SHA"].is_string(), "{own}");
        assert!(
            own.get("AIB_SEAT_CODE").is_none(),
            "reason: unmoved_seat_has_a_code {own}"
        );
    }
    {
        let db =
            aib_store::MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
        db.seat_move("a9136", &a, "page:0123abcd", "2026-12-06T07:20:00Z")
            .unwrap();
    }
    d.shutdown().await;

    // aibd restarts and brings both seats back: the moved one is told its code
    let mut d = Daemon::start(dir.path()).await;
    let got = envs_of(&a_dir, 2).remove(1);
    assert_eq!(got["AIB_SEAT_ID"], a.as_str(), "{got}");
    assert_eq!(
        got["AIB_SEAT_CODE"], "a9136",
        "reason: moved_seat_started_without_its_code {got}"
    );
    let other = envs_of(&b_dir, 2).remove(1);
    assert_eq!(other["AIB_SEAT_ID"], b.as_str(), "{other}");
    assert!(
        other.get("AIB_SEAT_CODE").is_none(),
        "reason: other_seat_was_told_a_code {other}"
    );
    d.shutdown().await;
}

/// c2f0b 12-06 乙: a seat whose session waits for a slot when the owner moves an old code into
/// it starts with that code (the env of its open had none).
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_moved_while_it_waited_for_a_slot_starts_with_its_old_code() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start_max(dir.path(), 1).await;
    let (_, hold) = d.open("safe", &seat_dir(dir.path(), "hold")).await;
    let e_dir = seat_dir(dir.path(), "e");
    let body = json!({
        "persona_uid": "un0eba", "provider": "claude", "mode": "safe",
        "cwd": e_dir.to_str().unwrap(),
    })
    .to_string();
    let r = d
        .call("POST", "/api/v1/seats/open", None, Some(&body))
        .await;
    assert_eq!(r.json["session"]["state"], "pending", "{}", r.body);
    let e = r.json["seat"]["seat_id"].as_str().unwrap().to_string();
    {
        let db =
            aib_store::MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
        db.seat_move("a9136", &e, "page:0123abcd", "2026-12-06T07:40:00Z")
            .unwrap();
    }
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{hold}"), None, None)
        .await;
    assert!(r.code < 300, "{}", r.body);
    let got = envs_of(&e_dir, 1).remove(0);
    assert_eq!(got["AIB_SEAT_ID"], e.as_str(), "{got}");
    assert_eq!(
        got["AIB_SEAT_CODE"], "a9136",
        "reason: queued_seat_started_without_its_code {got}"
    );
    d.shutdown().await;
}

/// MEASURE-seat-pass-001c4-1214: a command in a codex work seat's sandbox reads any program's
/// environment, so a seat's pass is in none: the program is told a file of aibd's `run` folder
/// (which no work seat reads), the pass in it is the seat's own, and it goes with the seat.
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_s_pass_is_in_a_file_of_aibd_s_and_never_in_its_environment() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = seat_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let (seat, session) = d.open("safe", &cwd).await;
    let own = envs_of(&cwd, 1).remove(0);
    assert!(
        own.get("AIB_SEAT_TOKEN").is_none(),
        "reason: pass_in_the_environment"
    );
    let file = std::path::PathBuf::from(own["AIB_SEAT_TOKEN_FILE"].as_str().unwrap());
    let run = dir.path().join("data").join("run");
    assert!(
        file.canonicalize()
            .unwrap()
            .starts_with(run.canonicalize().unwrap()),
        "reason: pass_outside_run"
    );
    let pass = std::fs::read_to_string(&file).unwrap();
    assert!(
        !own.to_string().contains(&pass),
        "reason: pass_in_the_environment"
    );
    // afb95 12-15 第 5 點: in no name of its environment, no argument, and not in the config
    // its `aibd mcp` is started from (whose environment is the seat's and that config's)
    let all = std::fs::read_to_string(cwd.join("fake-provider-envall.log")).unwrap();
    assert!(
        !all.is_empty() && !all.contains(&pass),
        "reason: pass_in_the_environment"
    );
    let args = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap();
    assert!(!args.contains(&pass), "reason: pass_in_the_arguments");
    let line: Value = serde_json::from_str(args.lines().next().unwrap().split_once(' ').unwrap().1)
        .unwrap();
    let list: Vec<&str> = line
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let cfg = list
        .iter()
        .position(|a| *a == "--mcp-config")
        .map(|i| list[i + 1])
        .expect("reason: no_mcp_config");
    let cfg = if cfg.trim_start().starts_with('{') {
        cfg.to_owned()
    } else {
        std::fs::read_to_string(cfg).unwrap()
    };
    assert!(cfg.contains("mcp"), "reason: not_the_mcp_config {cfg}");
    assert!(!cfg.contains(&pass), "reason: pass_in_the_mcp_config");
    let r = d.call("GET", "/api/v1/seats", Some(&pass), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        r.body.contains(&seat) && r.body.contains("\"me\":true"),
        "reason: not_the_seat_s_own_pass {}",
        r.body
    );
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{session}"), None, None)
        .await;
    assert!(r.code < 300, "{}", r.body);
    let end = Instant::now() + Duration::from_secs(15);
    while file.exists() {
        assert!(Instant::now() < end, "reason: pass_left_behind");
        std::thread::sleep(Duration::from_millis(100));
    }
    let r = d.call("GET", "/api/v1/seats", Some(&pass), None).await;
    assert_eq!(r.code, 401, "reason: dead_pass_works {}", r.body);
    d.shutdown().await;

    // what a run that was cut off left behind is gone once aibd is up again
    let left = run.join("seat-pass").join("seat_gone");
    std::fs::create_dir_all(left.parent().unwrap()).unwrap();
    std::fs::write(&left, "x").unwrap();
    let mut d = Daemon::start(dir.path()).await;
    assert!(!left.exists(), "reason: stale_pass_kept");
    d.shutdown().await;
}
