#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
//! 3e53b RULING-linux-stop-unconfirmed 甲 on a real Linux process tree: aibd as the child
//! subreaper. Its own test program (one process): the subreaper must be set before this
//! process has any child, so each test sets it first, and nothing else here forks before.
#![cfg(target_os = "linux")]

use aibd::lineage::Lineage;
use aibd::platform::subreaper::Subreaper;
use aibd::platform::tree::{spawn_tree, SpawnSpec};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn on() {
    assert_eq!(
        aibd::platform::become_subreaper(),
        Subreaper::On,
        "reason: subreaper_off"
    );
}

/// `/proc/<pid>/stat` after the name: (state, parent); `None` once the pid is gone.
fn state_parent(pid: u32) -> Option<(String, u32)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut f = s[s.rfind(')')? + 1..].split_whitespace();
    Some((f.next()?.to_owned(), f.next()?.parse().ok()?))
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let t = Instant::now();
    while !ok() {
        assert!(t.elapsed() < Duration::from_secs(10), "reason: {what}");
        #[allow(clippy::disallowed_methods)] // test pacing only
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// M4: the root double-forks a grandchild into its own session (`setsid`) and exits, the
/// middle exits too. The grandchild comes back to this process (not init), the stop finds and
/// ends it on the first signal, reaps it, and says observed_clean (the slot is freed).
#[test]
fn a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean() {
    on();
    let me = std::process::id();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("gc pid");
    let spec = SpawnSpec {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            "( setsid sh -c 'echo $$ > \"$1\"; exec sleep 30' gc \"$1\" & ) ; exit 0".into(),
            "root".into(),
            f.clone().into_os_string(),
        ],
        cwd: None,
        env: vec![],
        env_clear: false,
        session_id: format!("s-subreaper-{me}"),
        watch_forks: false,
        discard_output: true,
        stdin_piped: false,
        lineage: Some(Arc::new(Lineage::detect())),
        inject: None,
    };
    let mut h = spawn_tree(&spec).unwrap();
    let mut gc = 0;
    until("no_grandchild_pid", || {
        gc = std::fs::read_to_string(&f)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        gc != 0
    });
    until("not_adopted", || {
        state_parent(gc).is_some_and(|(_, parent)| parent == me)
    });
    let rep = h.cleanup(Duration::from_millis(500)).unwrap();
    let left = state_parent(gc);
    if left.as_ref().is_some_and(|(st, _)| st != "Z") {
        let _ = Command::new("kill").args(["-9", &gc.to_string()]).status();
    }
    assert!(rep.survivors.is_empty(), "reason: survivors {rep:?}");
    assert_eq!(
        rep.unverified_reason(),
        Some("observed_clean"),
        "reason: not_observed_clean {rep:?}"
    );
    assert!(
        rep.blind_spots().contains(&"started_by_another_daemon"),
        "reason: no_blind_spot {rep:?}"
    );
    // ended on SIGTERM: an exited (zombie) grandchild is gone, never sent SIGKILL
    assert!(
        !rep.steps
            .iter()
            .any(|s| s.signal == "SIGKILL" && s.targets.contains(&gc)),
        "reason: zombie_signalled {rep:?}"
    );
    assert_eq!(left, None, "reason: not_reaped {gc} {rep:?}");
}

/// M3: reaping one adopted pid takes that one only; aibd's own exited children stay for
/// their own wait (no `waitpid(-1)`).
#[test]
fn reaping_an_adopted_pid_leaves_aibds_own_children_to_their_wait() {
    on();
    let mut own: Vec<_> = (0..4)
        .map(|_| Command::new("true").spawn().unwrap())
        .collect();
    let other = Command::new("true").spawn().unwrap();
    let pid = other.id();
    for c in own.iter().map(|c| c.id()).chain([pid]) {
        until("not_exited", || {
            state_parent(c).is_some_and(|(st, _)| st == "Z")
        });
    }
    assert!(
        aibd::platform::subreaper::reap_adopted(pid),
        "reason: not_reaped"
    );
    assert_eq!(state_parent(pid), None, "reason: still_there");
    for c in &mut own {
        assert!(
            matches!(c.try_wait(), Ok(Some(_))),
            "reason: own_child_taken {}",
            c.id()
        );
    }
    drop(other);
}
