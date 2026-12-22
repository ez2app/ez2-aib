//! The release workflow's two smokes against a stand-in aibd (src/bin/aib-verify-fake-aibd.rs) with
//! one mode for each way of being wrong (were tests/test_aibd_api_smoke.py and
//! tests/test_aibd_sessions_smoke.py). The real aibd is smoked by the release workflow.
#![allow(clippy::unwrap_used)]

use serde_json::{json, Value};
use std::process::Command;

const VERIFY: &str = env!("CARGO_BIN_EXE_aib-verify");
const FAKE: &str = env!("CARGO_BIN_EXE_aib-verify-fake-aibd");

struct Ran {
    rc: i32,
    v: Value,
    log: String,
}

fn run(args: &[&str], mode: &str, delay_ms: &str) -> Ran {
    let o = Command::new(VERIFY)
        .args(args)
        .env("FAKE_MODE", mode)
        .env("FAKE_DELAY_MS", delay_ms)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    let json = log
        .find('{')
        .map_or("null", |i| log[i..].lines().next().unwrap());
    Ran {
        rc: o.status.code().unwrap(),
        v: serde_json::from_str(json).unwrap(),
        log,
    }
}

fn api(mode: &str) -> Ran {
    run(&["api-smoke", FAKE, "--timeout", "60"], mode, "0")
}

fn sessions(mode: &str, more: &[&str], delay_ms: &str) -> Ran {
    // the wait for the start is wide (a busy runner), the marker's own limit is not
    let mut a = vec!["sessions-smoke", FAKE, "--fixture", FAKE];
    if !more.contains(&"--timeout") {
        a.extend(["--timeout", "60"]);
    }
    a.extend(more);
    run(&a, mode, delay_ms)
}

/// How it ended the aibd it started: with a polite signal where there is one.
fn ended(r: &Ran) {
    let how = r.v["stopped"].as_str().unwrap();
    assert!(
        ["sigint", "killed"].contains(&how),
        "reason: not_ended {}",
        r.log
    );
}

#[test]
fn a_good_aibd_passes_and_is_stopped_and_cleaned() {
    let r = api("good");
    assert_eq!(r.rc, 0, "{}", r.log);
    for k in [
        "pass",
        "loopback",
        "token_read",
        "run_info_pid_is_ours",
        "exited",
        "cleaned",
    ] {
        assert_eq!(r.v[k], true, "reason: {k} {}", r.log);
    }
    let want = json!([200, 401, 401, 200, 200, 401, 403]);
    let got = [
        "health_noauth",
        "metrics_noauth",
        "events_noauth",
        "metrics_auth",
        "events_auth",
        "metrics_wrong_token",
        "health_bad_host",
    ]
    .map(|k| r.v[k].clone());
    assert_eq!(json!(got), want, "{}", r.log);
    assert_eq!(r.v["failed"], Value::Null);
    ended(&r);
}

/// `key` got `status`, and only what `mode` breaks failed.
fn fails(mode: &str, key: &str, status: u16) {
    let r = api(mode);
    assert_eq!(r.rc, 1, "reason: wrong_answer_passed {mode} {}", r.log);
    assert_eq!(r.v[key], status, "{}", r.log);
    let failed: Vec<&String> = r.v["failed"].as_object().unwrap().keys().collect();
    let also: &[&str] = if mode == "open_metrics" {
        &["metrics_wrong_token"]
    } else {
        &[]
    };
    assert_eq!(failed, [&[key][..], also].concat(), "{}", r.log);
    assert_eq!(
        (&r.v["exited"], &r.v["cleaned"]),
        (&json!(true), &json!(true))
    );
}

#[test]
fn an_open_door_fails() {
    fails("open_metrics", "metrics_noauth", 200);
    fails("any_host", "health_bad_host", 200);
    fails("health_not_ok", "health_noauth", 200);
}

#[test]
fn a_bad_host_answered_with_anything_but_403_host_not_allowed_fails() {
    // bb7dc #534 High: none of these is "the guard refused"
    for (mode, status) in [
        ("bad_host_500", 500),
        ("bad_host_404", 404),
        ("bad_host_401", 401),
        ("bad_host_421", 421),
        ("bad_host_wrong_code", 403),
        ("bad_host_no_body", 403),
        ("bad_host_500_right_code", 500),
    ] {
        fails(mode, "health_bad_host", status);
    }
}

#[test]
fn a_401_without_its_code_fails() {
    let r = api("noauth_no_code");
    assert_eq!(
        (r.rc, &r.v["metrics_noauth"]),
        (1, &json!(401)),
        "{}",
        r.log
    );
    let why = r.v["failed"]["metrics_noauth"].as_str().unwrap();
    assert!(why.contains("code nothing"), "{}", r.log);
}

#[test]
fn a_run_info_pid_that_is_not_ours_fails() {
    let r = api("wrong_pid");
    assert_eq!(
        (r.rc, &r.v["run_info_pid_is_ours"]),
        (1, &json!(false)),
        "{}",
        r.log
    );
}

#[test]
fn an_aibd_that_does_not_start_fails_with_its_stderr() {
    let r = api("no_start");
    assert_eq!((r.rc, &r.v["started"]), (1, &json!(false)), "{}", r.log);
    assert_eq!(r.v["stopped"], "already_exited");
    assert!(
        r.v["err_tail"].to_string().contains("config error"),
        "{}",
        r.log
    );
}

#[test]
fn bad_usage_is_2() {
    for a in [
        &["api-smoke"][..],
        &["api-smoke", "/no/such"],
        &["sessions-smoke", FAKE],
        &["smoke"],
    ] {
        assert_eq!(run(a, "good", "0").rc, 2, "reason: bad_usage_taken {a:?}");
    }
}

#[test]
fn a_start_that_never_came_says_why() {
    let r = sessions("hang", &["--timeout", "5"], "0");
    assert_eq!((r.rc, &r.v["started"]), (1, &json!(false)), "{}", r.log);
    assert_eq!(
        (&r.v["start_wait_s"], &r.v["alive_at_timeout"]),
        (&json!(5.0), &json!(true))
    );
    assert_eq!(r.v["err_tail"], json!(["fake: up"]), "{}", r.log);
    ended(&r);
}

#[test]
fn no_sessions_api_is_a_named_skip_and_red_when_required() {
    let r = sessions("absent", &[], "0");
    assert_eq!((r.rc, &r.v["skipped"]), (0, &json!(true)), "{}", r.log);
    assert!(r.log.starts_with("SKIP sessions API absent "), "{}", r.log);
    let r = sessions("absent", &["--require"], "0");
    assert_eq!(
        (r.rc, &r.v["sessions"]),
        (1, &json!("absent")),
        "reason: required_api_skipped"
    );
}

/// As the release's verify job asks: from the folder of the uploaded aibd, the fixture beside it.
#[test]
fn a_fixture_given_from_the_folder_beside_passes() {
    let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("beside");
    let _ = std::fs::remove_dir_all(&d);
    let (v, fx) = (d.join("v"), d.join("fx"));
    let name = std::path::Path::new(FAKE).file_name().unwrap();
    for f in [&v, &fx] {
        std::fs::create_dir_all(f).unwrap();
        std::fs::copy(FAKE, f.join(name)).unwrap();
    }
    let name = name.to_str().unwrap();
    let (exe, fixture) = (format!("./{name}"), format!("../fx/./{name}"));
    let o = Command::new(VERIFY)
        .args(["sessions-smoke", "--require", "--timeout", "60"])
        .args(["--fixture", &fixture, &exe])
        .current_dir(&v)
        .env("FAKE_MODE", "good")
        .env("FAKE_DELAY_MS", "0")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "reason: beside {log}");
}

#[test]
fn a_clean_tree_passes() {
    let r = sessions("clean", &["--require"], "0");
    assert_eq!(r.rc, 0, "{}", r.log);
    assert_eq!(
        (&r.v["survivors"], &r.v["unknown_after"]),
        (&json!([]), &json!([]))
    );
    let before = r.v["alive_before"].as_object().unwrap();
    assert_eq!(
        before.len(),
        2,
        "child and grandchild are both looked at {}",
        r.log
    );
    assert!(
        before.contains_key(&r.v["grandchild_pid"].to_string()),
        "{}",
        r.log
    );
    assert!(
        before.contains_key(&r.v["session_pid"].to_string()),
        "{}",
        r.log
    );
    assert!(before.values().all(|v| v == "alive"), "{}", r.log);
    assert_eq!(r.v["leftovers_running"], Value::Null);
    ended(&r);
}

#[test]
fn observed_clean_counts_everywhere_but_on_windows() {
    let r = sessions("good", &[], "0");
    assert_eq!(r.rc, i32::from(cfg!(windows)), "{}", r.log);
    assert_eq!(r.v["stop_reason"], "observed_clean");
    assert_eq!(r.v["done_ok"], !cfg!(windows));
}

#[test]
fn a_leaky_kill_is_red_and_the_leftover_ends_by_itself() {
    let r = sessions("leaky", &[], "0");
    assert_eq!(r.rc, 1, "reason: leftover_not_seen {}", r.log);
    assert_eq!(
        r.v["survivors"],
        json!([r.v["grandchild_pid"]]),
        "{}",
        r.log
    );
    assert_eq!(r.v["done_ok"], true, "aibd itself said clean {}", r.log);
    assert_eq!(r.v["leftovers_running"], Value::Null, "{}", r.log);
}

#[test]
fn an_answer_the_contract_does_not_allow_is_red() {
    for mode in ["otherreason", "killedunv", "unconfirmed"] {
        let r = sessions(mode, &[], "0");
        assert_eq!(
            (r.rc, &r.v["done_ok"]),
            (1, &json!(false)),
            "reason: {mode} {}",
            r.log
        );
        assert_eq!(r.v["survivors"], json!([]), "{}", r.log);
    }
}

#[test]
fn a_late_marker_is_red_even_with_a_wide_wait_for_the_start() {
    let r = sessions("clean", &["--marker-timeout", "0.5"], "3000");
    assert_eq!(
        (r.rc, &r.v["marker"]),
        (1, &json!(false)),
        "reason: marker_limit_widened {}",
        r.log
    );
    // the same program within its limit is green: the red above is the limit
    let r = sessions("clean", &["--marker-timeout", "15"], "1000");
    assert_eq!((r.rc, &r.v["marker"]), (0, &json!(true)), "{}", r.log);
}
