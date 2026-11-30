#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
//! 3e53b REVIEW-subreaper r1 乙 on a real Linux process tree: each seat's root is aibd's reaper
//! (`aibd __aibd-reaper …`), the child subreaper of the seat. Its own test program, so the
//! reaper path set here is this process's only one.
#![cfg(target_os = "linux")]

use aibd::lineage::Lineage;
use aibd::platform::tree::{spawn_tree, SpawnSpec, TreeHandle};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn reaper_on() {
    aibd::platform::reaper::use_exe(env!("CARGO_BIN_EXE_aibd").into());
    assert!(aibd::platform::reaper::exe().is_some(), "reason: no_reaper");
}

/// `/proc/<pid>/stat` after the name: (state, parent); `None` once the pid is gone.
fn state_parent(pid: u32) -> Option<(String, u32)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut f = s[s.rfind(')')? + 1..].split_whitespace();
    Some((f.next()?.to_owned(), f.next()?.parse().ok()?))
}

fn within(secs: u64, what: &str, mut ok: impl FnMut() -> bool) {
    let t = Instant::now();
    while !ok() {
        assert!(t.elapsed() < Duration::from_secs(secs), "reason: {what}");
        #[allow(clippy::disallowed_methods)] // test pacing only
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn pid_in(f: &Path) -> u32 {
    let mut p = 0;
    within(10, "no_pid_written", || {
        p = std::fs::read_to_string(f)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        p != 0
    });
    p
}

/// `/bin/sh -c <script> root <file>`: `$1` in the script is `file`.
fn seat(session: &str, script: &str, file: &Path) -> TreeHandle {
    spawn_tree(&SpawnSpec {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            script.into(),
            "root".into(),
            file.as_os_str().to_owned(),
        ],
        cwd: None,
        env: vec![],
        env_clear: false,
        session_id: format!("{session}-{}", std::process::id()),
        watch_forks: false,
        discard_output: true,
        stdin_piped: false,
        lineage: Some(Arc::new(Lineage::detect())),
        inject: None,
    })
    .unwrap()
}

/// M4: the seat double-forks a grandchild into its own session (`setsid`) and exits. The
/// grandchild comes back to the seat's reaper, the stop finds and ends it, it is reaped, and
/// the stop says observed_clean (the slot is freed).
#[test]
fn a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("gc pid");
    let mut h = seat(
        "s-reaper-gc",
        "( setsid sh -c 'echo $$ > \"$1\"; exec sleep 30' gc \"$1\" & ) ; exit 0",
        &f,
    );
    let reaper = h.root_pid();
    let gc = pid_in(&f);
    within(10, "not_adopted", || {
        state_parent(gc).is_some_and(|(_, parent)| parent == reaper)
    });
    // the seat itself has ended; the reaper stays while what it adopted runs
    #[allow(clippy::disallowed_methods)] // test pacing only
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        state_parent(reaper).is_some_and(|(st, _)| st != "Z")
            && state_parent(gc).is_some_and(|(_, parent)| parent == reaper),
        "reason: reaper_left_early"
    );
    let rep = h.cleanup(Duration::from_millis(500)).unwrap();
    if state_parent(gc).is_some_and(|(st, _)| st != "Z") {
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
    within(2, "not_reaped", || state_parent(gc).is_none());
}

/// 3e53b r1 M1: an orphan that ends while the seat runs is reaped at once, not left a zombie;
/// and the test process's own exited child is still its own to wait for.
#[test]
fn an_orphan_ending_while_the_seat_runs_is_reaped_within_a_second() {
    reaper_on();
    let mut own = Command::new("true").spawn().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("orphan pid");
    let mut h = seat(
        "s-reaper-orphan",
        "( sh -c 'echo $$ > \"$1\"; sleep 0.3' o \"$1\" & ) ; exec sleep 30",
        &f,
    );
    let orphan = pid_in(&f);
    within(5, "orphan_not_ended", || {
        !state_parent(orphan).is_some_and(|(st, _)| st != "Z")
    });
    within(1, "orphan_left_zombie", || state_parent(orphan).is_none());
    let _ = h.cleanup(Duration::from_millis(500)).unwrap();
    assert!(
        matches!(own.try_wait(), Ok(Some(_))),
        "reason: own_child_taken"
    );
}

/// The seat's end is what aibd sees: its exit code, or the signal that ended it.
#[test]
fn the_seats_exit_code_and_signal_come_through_the_reaper() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("unused");
    let mut h = seat("s-reaper-code", "exit 7", &f);
    assert_eq!(
        h.wait_root(Duration::from_secs(10)).unwrap(),
        Some(7),
        "reason: code_lost"
    );
    let mut h = seat("s-reaper-sig", "kill -USR1 $$", &f);
    let _ = h.wait_root(Duration::from_secs(10)).unwrap();
    let end = h.root_end().unwrap();
    assert_eq!(
        (end.code, end.signal),
        (None, Some(10)),
        "reason: signal_lost"
    );
}
