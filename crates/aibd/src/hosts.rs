//! `GET /api/v1/hosts` (N-workspace third wave, 7b81e item 2; DESIGN-workspace-hosts-7b81e-1118,
//! a9136 11-18 12:03): how busy every test machine is, read only, from the same hosts file and
//! the same per-machine answer `aib-lease hosts` reads (`aib_lease::hosts`: config, ssh
//! arguments, answer parsing); nothing here takes, queues or releases a lease.
//!
//! - ssh: BatchMode, no agent or forwarding, connect timeout 5 s (`ssh_args_timeout`); each
//!   child is killed at [`ROUND_LIMIT`] by the registered timer `hosts.probe_wait`, so a hung
//!   machine never holds aibd. The ssh is the system's own by absolute path
//!   ([`crate::host_ssh::system_ssh`]: `/usr/bin/ssh`, Windows `<system dir>\OpenSSH\ssh.exe`),
//!   never one found on `PATH`; none there ⇒ offline, [`NO_SYSTEM_SSH`] (ebab8 11-29 00:00).
//! - One round at a time; a request that comes while one runs waits for it. The answer, a
//!   failed one too, is kept [`CACHE`] (a page polling every 2 s asks at most once a minute).
//! - The answer names machines by their hosts-file nickname only: no ssh target, user, jump or
//!   path (public repo rule §16), and only seat / run / queue length of who holds a machine.
//! - Built-in page only (a user folder page: 403, in the guard of this handler).

use crate::guard::{request_id, Caller};
use aib_lease::hosts::{self, HostCfg, HostView};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long an answer is kept.
pub const CACHE: Duration = Duration::from_secs(60);
/// The longest one machine's probe may take before its ssh is killed.
pub const ROUND_LIMIT: Duration = Duration::from_secs(15);
/// ssh connect timeout, seconds (a9136: ≤ 5).
pub const CONNECT_S: u32 = 5;
/// The most characters of a holder's `what` shown.
pub const WHAT_MAX: usize = 120;
/// `why` when this computer has no system ssh (ebab8 11-29 00:00: the system's own OpenSSH by
/// absolute path, never one found on `PATH`, [`crate::host_ssh::system_ssh`]).
pub const NO_SYSTEM_SSH: &str = "no system ssh on this computer";
/// `why` when a machine did not answer within [`ROUND_LIMIT`].
pub const NO_ANSWER: &str = "no answer in 15 s";

static LAST: tokio::sync::Mutex<Option<(Instant, Value)>> = tokio::sync::Mutex::const_new(None);

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// One machine as the page sees it: nickname, state, who holds it (seat, run), queue length,
/// load and disk flags; never where it is.
pub fn host_json(v: &HostView) -> Value {
    let what = v
        .what
        .as_deref()
        .map(|w| w.chars().take(WHAT_MAX).collect::<String>());
    json!({
        "name": v.name,
        "state": v.state.name(),
        "seat": v.owner,
        "what": what,
        "queue_len": v.queue_len,
        "queue_first": v.queue_first,
        "expect_end_epoch": v.expect_end_epoch,
        // a9136 hosts core 3: run id and start time (N-workspace-c2); the run id is cut like what
        "start_epoch": v.start_epoch,
        "run_id": v.run_id.as_deref().map(|r| r.chars().take(WHAT_MAX).collect::<String>()),
        "hot": hosts::is_hot(v),
        "unleased_busy": hosts::unleased_busy(v),
        "low_disk": hosts::low_disk(v),
        "disk_free_gb": v.disk_free_kb.map(|kb| kb / (1024 * 1024)),
        "load_per_core": hosts::load_ratio(v),
        // offline / unreadable: only the parser's own short words, never ssh's message
        "why": v.why.as_deref().filter(|_| v.state.name() == "offline" || v.state.name() == "unreadable"),
    })
}

/// The answer for a set of views, with when it was asked.
pub fn body(views: &[HostView], asof: &str) -> Value {
    let free = views.iter().filter(|v| v.state.name() == "free").count();
    json!({
        "source": "aib-lease",
        "asof": asof,
        "free": free,
        "hosts": views.iter().map(host_json).collect::<Vec<_>>(),
    })
}

/// A probe child's environment: cleared, then what it keeps of aibd's
/// ([`crate::platform::CHILD_KEEP_ENV`]: who and where home is, the language; 3e53b
/// REVIEW-hosts-ssh-path L1 3) and the system's own values, read from the OS
/// ([`crate::platform::system_child_env`]: `PATH`; on Windows also `SystemRoot` /
/// `ProgramData`, which ssh.exe needs or fails without a word: andywin 11-29,
/// 3e53b REVIEW-ez2stack-card M1, and L3: from the OS, not from aibd's environment).
pub(crate) fn child_env(c: &mut Command) {
    c.env_clear();
    for k in crate::platform::CHILD_KEEP_ENV {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    crate::platform::system_child_env(c);
}

/// Run one ssh (or the local probe), at most [`ROUND_LIMIT`]; (exit code, stdout), `None`
/// when it did not start.
fn run(mut cmd: Command) -> Option<(Option<i32>, String)> {
    child_env(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    // read while it runs, so a long answer cannot fill the pipe and hold the child
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = out.by_ref().take(1 << 20).read_to_string(&mut s);
            s
        })
    });
    let op = crate::timers::HOSTS_PROBE_WAIT.begin(Some(Instant::now() + ROUND_LIMIT));
    let code = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) => {}
            Err(_) => break None,
        }
        if !op.tick() {
            if let Ok(Some(s)) = child.try_wait() {
                break s.code();
            }
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
    };
    let out = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    Some((code, out))
}

/// The ssh to one machine through `jump`, by the system ssh's absolute path `ssh`.
fn ssh_cmd(ssh: &std::path::Path, h: &HostCfg, jump: Option<&str>) -> Command {
    let mut c = Command::new(ssh);
    c.args(hosts::ssh_args_timeout(h, jump, CONNECT_S));
    c
}

/// One machine, the way `aib-lease hosts` asks it (its fallback jump only after a network
/// failure, rc 255), with aibd's own timeouts, by this computer's system ssh.
fn ask(h: &HostCfg) -> HostView {
    ask_with(h, crate::host_ssh::system_ssh().ok())
}

/// [`ask`] with the system ssh given (`None`: this computer has none).
fn ask_with(h: &HostCfg, ssh: Option<std::path::PathBuf>) -> HostView {
    let not_started = || {
        let mut v = hosts::view(&h.name, None, "");
        v.why = Some(NO_SYSTEM_SSH.into());
        v
    };
    if h.ssh == "local" {
        // the system's own sh by path, never one on `PATH` (3e53b L1 2; none on Windows)
        let mut c = Command::new("/bin/sh");
        c.args(["-c", &hosts::remote_status_command()]);
        let Some((rc, out)) = run(c) else {
            let mut v = hosts::view(&h.name, None, "");
            v.why = Some("probe did not start".into());
            return v;
        };
        return hosts::view(&h.name, rc, &out);
    }
    let Some(ssh) = ssh else {
        return not_started();
    };
    let go = |jump: Option<&str>| run(ssh_cmd(&ssh, h, jump));
    let Some(mut got) = go(h.jump.as_deref()) else {
        return not_started();
    };
    if got.0 == Some(255) {
        if let Some(fb) = h.jump_fallback.as_deref() {
            if let Some(again) = go(Some(fb)) {
                got = again;
            }
        }
    }
    let mut v = if h.os == "windows" {
        hosts::windows_view(&h.name, got.0, &got.1)
    } else {
        hosts::view(&h.name, got.0, &got.1)
    };
    // started and killed at the limit: say so (view's own word is "no exit status")
    if got.0.is_none() {
        v.why = Some(NO_ANSWER.into());
    }
    v
}

/// Every machine in the hosts file at once; `None` = no hosts file (nothing to show).
pub fn probe() -> Option<Vec<HostView>> {
    let (_, cfg) = hosts::load_config().ok()?;
    Some(std::thread::scope(|s| {
        let hs: Vec<_> = cfg.iter().map(|h| s.spawn(move || ask(h))).collect();
        hs.into_iter()
            .zip(&cfg)
            .map(|(j, h)| {
                j.join().unwrap_or_else(|_| {
                    let mut v = hosts::view(&h.name, None, "");
                    v.why = Some("probe failed".into());
                    v
                })
            })
            .collect()
    }))
}

/// `GET /api/v1/hosts`.
pub async fn list(Extension(c): Extension<Caller>) -> Response {
    let built_in = match &c {
        Caller::StartupToken => true,
        Caller::Page(p) => !crate::seat_input::held_as_user_page(p).await,
        Caller::Anonymous | Caller::Seat(_) => false,
    };
    if !built_in {
        return refuse(
            StatusCode::FORBIDDEN,
            "hosts_built_in_page_only",
            "machine status is shown on the built-in page only",
        );
    }
    // one round at a time: a request that comes during a round waits here for its answer
    let mut last = LAST.lock().await;
    if let Some(v) = kept(last.as_ref()) {
        return Json(v).into_response();
    }
    let now = crate::sessions::now_rfc3339();
    let v = match tokio::task::spawn_blocking(probe).await {
        Ok(Some(views)) => body(&views, &now),
        Ok(None) => none_answer(&now),
        Err(_) => json!({"source": "aib-lease", "asof": now, "free": 0, "hosts": [],
                         "why": "probe failed"}),
    };
    *last = Some((Instant::now(), v.clone()));
    let mut v = v;
    v["age_s"] = json!(0);
    Json(v).into_response()
}

/// The answer kept, while it is younger than [`CACHE`], with its age.
fn kept(last: Option<&(Instant, Value)>) -> Option<Value> {
    if let Some((at, v)) = last {
        if at.elapsed() < CACHE {
            let mut v = v.clone();
            v["age_s"] = json!(at.elapsed().as_secs());
            return Some(v);
        }
    }
    None
}

fn none_answer(now: &str) -> Value {
    json!({"source": "none", "asof": now, "free": 0, "hosts": []})
}

/// The same answer from a thread of aibd's own (batch 7's stuck reminder asks whether a seat
/// holds or waits for a test machine): the kept one, else one round, kept for the page too.
/// Call it off the async runtime.
pub fn answer_blocking() -> Value {
    let mut last = LAST.blocking_lock();
    if let Some(v) = kept(last.as_ref()) {
        return v;
    }
    let now = crate::sessions::now_rfc3339();
    let v = match probe() {
        Some(views) => body(&views, &now),
        None => none_answer(&now),
    };
    *last = Some((Instant::now(), v.clone()));
    v
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// 3e53b REVIEW-ez2stack-card M1 / L3: a system-ssh child gets only the kept names and the
    /// system's own values; on Windows `SystemRoot` / `windir` / `ProgramData` are there and
    /// `SystemRoot` is the parent of the system dir the OS reports, not aibd's own variable.
    #[test]
    fn a_system_ssh_child_gets_the_kept_names_and_the_systems_own_values() {
        let mut c = Command::new("x");
        child_env(&mut c);
        let set: Vec<String> = c
            .get_envs()
            .filter(|(_, v)| v.is_some())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        let system = ["PATH", "SystemRoot", "ProgramData"];
        for k in &set {
            assert!(
                crate::platform::CHILD_KEEP_ENV.contains(&k.as_str())
                    || system.contains(&k.as_str()),
                "reason: extra_env {k}"
            );
        }
        assert!(set.iter().any(|k| k == "PATH"), "reason: no_path");
        #[cfg(windows)]
        {
            let d = aib_sys::sysdir::system_dir().expect("reason: system_dir_unreadable");
            let root = c
                .get_envs()
                .find(|(k, _)| *k == "SystemRoot")
                .and_then(|(_, v)| v)
                .map(std::path::PathBuf::from);
            assert_eq!(
                root.as_deref(),
                d.parent(),
                "reason: systemroot_not_from_os"
            );
            assert!(
                set.iter().any(|s| s == "ProgramData"),
                "reason: no_ProgramData"
            );
        }
    }

    #[test]
    fn a_machine_is_shown_by_its_nickname_with_who_holds_it_and_never_where_it_is() {
        let held = r#"{"state": "held", "lease": {"owner": "7b81e", "what": "7b81e-wsn2 全工作區整套",
            "expiry_epoch": 1.0, "acquired_epoch": 0.5, "run_id": "7b81e-wsn2-1",
            "host": "user@198.51.100.7", "cwd": "/Users/x/wt"}, "queue": [{"owner": "043dd"}]}"#;
        let v = hosts::view("andymini", Some(4), held);
        let j = host_json(&v);
        assert_eq!(j["name"], "andymini");
        assert_eq!(j["state"], "busy");
        assert_eq!(j["seat"], "7b81e");
        assert_eq!(j["queue_len"], 1);
        assert_eq!(j["queue_first"], "043dd");
        assert_eq!(j["start_epoch"], 0.5, "reason: start_missing");
        assert_eq!(j["run_id"], "7b81e-wsn2-1");
        let text = j.to_string();
        assert!(
            !text.contains("198.51.100.7") && !text.contains('@') && !text.contains("/Users"),
            "reason: where_shown {text}"
        );
        let off = hosts::view("pro13", Some(255), "");
        let j = host_json(&off);
        assert_eq!(j["state"], "offline");
        assert_eq!(j["why"], "ssh failed");
        let b = body(&[hosts::view("andymini", Some(4), held), off], "t");
        assert_eq!(
            (b["free"].as_u64(), b["hosts"].as_array().unwrap().len()),
            (Some(0), 2)
        );
        assert!(b.get("file").is_none(), "reason: path_shown");
    }

    #[test]
    fn every_ssh_is_batch_with_no_forwarding_and_a_five_second_connect() {
        let cfg =
            hosts::parse_config(r#"{"hosts": [{"name": "m", "ssh": "u@m.invalid"}]}"#).unwrap();
        let a = hosts::ssh_args_timeout(&cfg[0], None, CONNECT_S).join(" ");
        for want in [
            "BatchMode=yes",
            "ForwardAgent=no",
            "ClearAllForwardings=yes",
            "ConnectTimeout=5",
        ] {
            assert!(a.contains(want), "reason: ssh_{want} {a}");
        }
    }

    /// ebab8 11-29 00:00: the ssh to a machine is the system's own by absolute path, never
    /// one found on `PATH` (a program put first on `PATH` would be run by aibd).
    #[test]
    fn the_ssh_is_the_systems_own_by_its_path_never_looked_up() {
        let cfg =
            hosts::parse_config(r#"{"hosts": [{"name": "m", "ssh": "u@m.invalid"}]}"#).unwrap();
        let sys = std::path::Path::new("/usr/bin/ssh");
        let c = ssh_cmd(sys, &cfg[0], None);
        assert_eq!(
            c.get_program(),
            sys.as_os_str(),
            "reason: ssh_looked_up_on_path"
        );
        let own = include_str!("hosts.rs");
        let own = &own[..own.find("#[cfg(test)]").unwrap()];
        for by_name in [
            concat!("Command::new(", "\"ssh"),
            concat!("Command::new(", "\"sh\""),
        ] {
            assert!(!own.contains(by_name), "reason: program_by_name {by_name}");
        }
    }

    /// 3e53b REVIEW-hosts-ssh-path L1 3: a probe child gets none of aibd's own environment but
    /// the few it needs, and the system's own PATH.
    #[cfg(unix)]
    #[test]
    fn a_probe_child_gets_only_the_environment_it_needs() {
        std::env::set_var("AIBD_HOSTS_ENV_LEAK_TEST", "leaked");
        let (rc, out) = run(Command::new("/usr/bin/env")).unwrap();
        assert_eq!(rc, Some(0));
        assert!(
            !out.contains("AIBD_HOSTS_ENV_LEAK_TEST"),
            "reason: env_passed {out}"
        );
        assert!(
            out.lines()
                .any(|l| l == "PATH=/usr/bin:/bin:/usr/sbin:/sbin"),
            "reason: path_not_the_systems {out}"
        );
        for l in out.lines() {
            let k = l.split('=').next().unwrap_or_default();
            assert!(
                k == "PATH" || crate::platform::CHILD_KEEP_ENV.contains(&k),
                "reason: env_not_kept_list {k}"
            );
        }
    }

    /// With no system ssh the machine is offline for that reason, and no ssh is tried.
    #[test]
    fn with_no_system_ssh_a_machine_is_offline_saying_so() {
        let cfg =
            hosts::parse_config(r#"{"hosts": [{"name": "m", "ssh": "u@m.invalid"}]}"#).unwrap();
        let v = ask_with(&cfg[0], None);
        assert_eq!(v.state.name(), "offline");
        assert_eq!(
            v.why.as_deref(),
            Some(NO_SYSTEM_SSH),
            "reason: missing_ssh_not_said"
        );
        // a program that is not there does not start (that is the not-started answer)
        let nowhere = std::path::Path::new("/nonexistent-aib/ssh");
        assert!(run(ssh_cmd(nowhere, &cfg[0], None)).is_none());
        let v = ask_with(&cfg[0], Some(nowhere.to_path_buf()));
        assert_eq!(
            v.why.as_deref(),
            Some(NO_SYSTEM_SSH),
            "reason: not_started_not_said"
        );
    }

    #[test]
    fn a_long_holder_label_is_cut() {
        let long = format!(
            r#"{{"state": "held", "lease": {{"owner": "a", "what": "{}"}}, "queue": []}}"#,
            "字".repeat(500)
        );
        let j = host_json(&hosts::view("m", Some(4), &long));
        assert_eq!(j["what"].as_str().unwrap().chars().count(), WHAT_MAX);
    }
}
