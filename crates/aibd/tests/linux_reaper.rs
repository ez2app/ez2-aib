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

/// One layer's signal lines, read by the shell itself with builtins only.
const L: &str = "while read -r l; do case $l in PPid*|SigBlk*|SigIgn*) printf \"%s \" \"$l\";; esac; done < /proc/self/status";

/// SIGHUP | SIGINT | SIGTERM (bits 0, 1, 14).
const TERM_INT_HUP: u64 = 0x4003;
/// SIGHUP | SIGTERM | SIGPIPE (bits 0, 14, 12).
const TERM_HUP_PIPE: u64 = 0x5001;
/// SIGHUP | SIGINT | SIGTERM | SIGPIPE.
const TERM_INT_HUP_PIPE: u64 = 0x5003;

/// The hex mask after `key:` in `/proc/<pid>/status` lines (joined by spaces or not); a
/// missing or unreadable one is all ones, so an assertion on it fails.
fn sig_bits(lines: &str, key: &str) -> u64 {
    lines
        .split(&format!("{key}:"))
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .and_then(|h| u64::from_str_radix(h, 16).ok())
        .unwrap_or(u64::MAX)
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
        low: None,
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
    // 90856 lin d7cdbd2e40 (gc blocked TERM / INT / HUP like the reaper): each layer writes
    // its own PPid / SigBlk / SigIgn with builtins only (no child waited for: dash resets its
    // mask after a wait, which would hide what was passed down)
    let script = format!(
        "{L} > \"$1.seat\"; ( {L} > \"$1.sub\"; setsid sh -c '{L} > \"$1.gcsh\"; \
         echo $$ > \"$1\"; exec sleep 30' gc \"$1\" & ) ; exit 0"
    );
    let mut h = seat("s-reaper-gc", &script, &f);
    let reaper = h.root_pid();
    let gc = pid_in(&f);
    let layer =
        |ext: &str| std::fs::read_to_string(format!("{}.{ext}", f.display())).unwrap_or_default();
    let layers = format!(
        "seat=[{}] sub=[{}] gcsh=[{}]",
        layer("seat").trim(),
        layer("sub").trim(),
        layer("gcsh").trim()
    );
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
    // 90856 lin be9416fdb5: the grandchild needed the SIGKILL round (SIGTERM did not end it in
    // 500 ms); its signal state before the stop says why (run with --nocapture)
    let sig_lines = std::fs::read_to_string(format!("/proc/{gc}/status"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("Sig") || l.starts_with("Shd"))
        .collect::<Vec<_>>()
        .join(" ");
    let gc_comm = std::fs::read_to_string(format!("/proc/{gc}/comm")).unwrap_or_default();
    // f163c 19:0x N1: the reaper's own mask next to the grandchild's (passed down, or set below)
    let reaper_sig = std::fs::read_to_string(format!("/proc/{reaper}/status"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("SigBlk") || l.starts_with("SigIgn"))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!(
        "diag gc={gc} comm={} {sig_lines} reaper={reaper} {reaper_sig} {layers}",
        gc_comm.trim()
    );
    // what the seat was started with reaches the grandchild: nothing blocked, TERM / HUP /
    // PIPE at default (INT may be ignored: dash ignores INT / QUIT in a background job)
    assert_eq!(
        sig_bits(&sig_lines, "SigBlk") & TERM_INT_HUP,
        0,
        "reason: gc_sig_blocked {sig_lines} reaper={reaper_sig} {layers}"
    );
    assert_eq!(
        sig_bits(&sig_lines, "SigIgn") & TERM_HUP_PIPE,
        0,
        "reason: gc_sig_ignored {sig_lines} reaper={reaper_sig} {layers}"
    );
    let rep = h.cleanup(Duration::from_millis(500)).unwrap();
    eprintln!("diag steps={:?}", rep.steps);
    // the grandchild ends in the TERM round, while the reaper is there to reap it
    assert!(
        rep.steps.iter().all(|s| !s.signal.starts_with("SIGKILL")),
        "reason: needed_kill_round steps={:?} {sig_lines} {layers}",
        rep.steps
    );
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
    // 90856 lin 16daeea0a4 (OrbStack container, PID 1 not aibd): not_reaped once; say where the
    // grandchild was left and who would have to reap it
    let t = Instant::now();
    while state_parent(gc).is_some() {
        assert!(
            t.elapsed() < Duration::from_secs(2),
            "reason: not_reaped gc={gc} gc_state_parent={:?} reaper={reaper} reaper_state_parent={:?} pid1_comm={:?} steps={:?} gc_sig_before={sig_lines}",
            state_parent(gc),
            state_parent(reaper),
            std::fs::read_to_string("/proc/1/comm").ok(),
            rep.steps
        );
        #[allow(clippy::disallowed_methods)] // test pacing only
        std::thread::sleep(Duration::from_millis(20));
    }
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
    let mut h = seat("s-reaper-sig", "sleep 0.3; kill -USR1 $$", &f);
    let _ = h.wait_root(Duration::from_secs(10)).unwrap();
    let end = h.root_end().unwrap();
    assert_eq!(
        (end.code, end.signal),
        (None, Some(10)),
        "reason: signal_lost"
    );
}

/// C1: the seat ends while something it left runs on; aibd knows the seat's end at once, and
/// the reaper stays to reap what is left.
#[test]
fn the_seats_end_is_known_at_once_while_the_reaper_stays() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("bg pid");
    let mut h = seat(
        "s-reaper-c1",
        // a real seat runs for a while; aibd reads which process the seat is meanwhile
        "sleep 0.3; ( sh -c 'echo $$ > \"$1\"; exec sleep 30' bg \"$1\" & ) ; exit 3",
        &f,
    );
    let reaper = h.root_pid();
    let bg = pid_in(&f);
    assert_eq!(
        h.wait_root(Duration::from_secs(1)).unwrap(),
        Some(3),
        "reason: exit_late"
    );
    assert!(
        state_parent(reaper).is_some_and(|(st, _)| st != "Z"),
        "reason: reaper_gone"
    );
    let _ = h.cleanup(Duration::from_millis(500)).unwrap();
    within(2, "bg_left", || state_parent(bg).is_none());
}

/// C2: the seat starts with no signal blocked (the reaper's TERM / INT / HUP block is its own).
/// ebab8 12:03 (run 47259071448 host 2 / 3 red): both checks are read from outside, on the
/// seat itself — the pid it wrote before `exec sleep` (exec keeps the pid), whose parent is
/// this seat's reaper — never on "a child of the reaper named sleep". What sh reads of itself
/// is only diagnosis: sh blocks every signal around its fork / wait (sigfillset shape).
#[test]
fn the_seat_starts_with_no_signal_blocked() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("sigblk");
    let mut h = seat(
        "s-reaper-c2",
        "echo $$ > \"$1.pid.t\" && mv \"$1.pid.t\" \"$1.pid\"; \
         grep '^SigBlk:' /proc/$$/status > \"$1.t\" && mv \"$1.t\" \"$1\"; exec sleep 30",
        &f,
    );
    let reaper = h.root_pid();
    let seat_pid = pid_in(&f.with_extension("pid"));
    let mut inside = String::new();
    within(10, "no_sigblk", || {
        inside = std::fs::read_to_string(&f).unwrap_or_default();
        !inside.is_empty()
    });
    // the seat once it is `sleep`, and only while its parent is this seat's reaper
    let mut outside = String::new();
    let mut who = String::new();
    within(10, "seat_not_sleep", || {
        let comm = std::fs::read_to_string(format!("/proc/{seat_pid}/comm")).unwrap_or_default();
        let parent = state_parent(seat_pid).map(|(_, p)| p);
        let cmd = std::fs::read(format!("/proc/{seat_pid}/cmdline"))
            .map(|b| String::from_utf8_lossy(&b).replace('\0', " "))
            .unwrap_or_default();
        who = format!(
            "seat={seat_pid} ppid={parent:?} comm={} cmdline={} reaper(root)={reaper}",
            comm.trim(),
            cmd.trim()
        );
        if comm.trim() != "sleep" || parent != Some(reaper) {
            return false;
        }
        outside = std::fs::read_to_string(format!("/proc/{seat_pid}/status"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with("SigBlk") || l.starts_with("SigIgn"))
            .collect::<Vec<_>>()
            .join(" ");
        // still the same seat under the same reaper after the read
        state_parent(seat_pid).is_some_and(|(_, p)| p == reaper)
    });
    eprintln!("diag {who} inside={} outside={outside}", inside.trim());
    let _ = h.cleanup(Duration::from_millis(500)).unwrap();
    assert_eq!(
        sig_bits(&outside, "SigBlk"),
        0,
        "reason: seat_mask_not_empty {who} outside={outside} inside={}",
        inside.trim()
    );
    // 90856 lin d7cdbd2e40: nor ignored (the Rust runtime ignores PIPE; the seat gets default)
    assert_eq!(
        sig_bits(&outside, "SigIgn") & TERM_INT_HUP_PIPE,
        0,
        "reason: seat_sig_ignored {who} outside={outside}"
    );
}

/// C4: a seat that kills its own reaper sends its orphans to init: that stop is never
/// observed_clean.
#[test]
fn a_seat_that_killed_its_reaper_is_never_observed_clean() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("seat pid");
    let mut h = seat(
        "s-reaper-c4",
        "echo $$ > \"$1\"; kill -9 $PPID; exec sleep 30",
        &f,
    );
    let reaper = h.root_pid();
    let _ = pid_in(&f);
    within(5, "reaper_not_killed", || {
        !state_parent(reaper).is_some_and(|(st, _)| st != "Z")
    });
    let rep = h.cleanup(Duration::from_millis(500)).unwrap();
    assert_eq!(
        rep.unverified_reason(),
        Some("lineage_unavailable"),
        "reason: reaper_loss_hidden {rep:?}"
    );
}

/// C5: a line written into the reaper's pipe by someone else ("the seat exited") is checked
/// against the seat itself; while the seat runs it is not believed.
#[test]
fn a_false_exited_line_is_not_believed_while_the_seat_runs() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("seat pid");
    let mut h = seat(
        "s-reaper-c5",
        "echo \"exited $$ 0 code 0\" > /proc/$PPID/fd/3 2>/dev/null; echo $$ > \"$1\"; exec sleep 30",
        &f,
    );
    let _ = pid_in(&f);
    assert_eq!(
        h.wait_root(Duration::from_secs(1)).unwrap(),
        None,
        "reason: fake_exit_taken"
    );
    let _ = h.cleanup(Duration::from_millis(500)).unwrap();
}

/// r2b M1: the seat cannot open its reaper's pipe through /proc (the reaper is not dumpable),
/// while aibd still reads which processes are under it.
#[test]
fn the_seat_cannot_open_its_reapers_pipe() {
    reaper_on();
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("open");
    // the try is in a subshell: `:` is a special built-in, and dash (Debian's /bin/sh) exits on
    // its failed redirection, so a refused open would leave no answer (90856 trixie no_result)
    let mut h = seat(
        "s-reaper-dump",
        "if ( : > /proc/$PPID/fd/3 ) 2>/dev/null; then r=opened; else r=denied; fi; \\
         echo $r > \"$1.t\" && mv \"$1.t\" \"$1\"; exec sleep 30",
        &f,
    );
    let reaper = h.root_pid();
    let mut got = String::new();
    within(10, "no_result", || {
        got = std::fs::read_to_string(&f).unwrap_or_default();
        !got.is_empty()
    });
    let kids = std::fs::read_to_string(format!("/proc/{reaper}/task/{reaper}/children"))
        .unwrap_or_default();
    let _ = h.cleanup(Duration::from_millis(500)).unwrap();
    assert_eq!(got.trim(), "denied", "reason: pipe_open_to_seat");
    assert!(!kids.trim().is_empty(), "reason: children_unreadable");
}

/// pv16 (3e53b RULING-pv16-orphans rules 1–6, K1 / K2): a grandchild that ignores TERM needs
/// the KILL round. It is killed under the reaper one pid at a time, never by a group KILL with
/// the reaper in it; the reaper says `done`, ends, and the stop is observed_clean with no gap.
/// Once inside the seat's group, once after `setsid` (out of the group, still under the reaper:
/// f163c L1). It must be reaped by the reaper: in a container whose PID 1 is a shell, a zombie
/// left to PID 1 stays.
#[test]
fn a_grandchild_that_ignores_term_is_killed_under_the_reaper_never_with_it() {
    reaper_on();
    for (name, start) in [("ingroup", "sh"), ("setsid", "setsid sh")] {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("gc pid");
        // an ignored TERM stays ignored across exec, so sleep itself ignores it
        let script = format!(
            "( {start} -c 'trap \"\" TERM; echo $$ > \"$1\"; exec sleep 30' gc \"$1\" & ) ; exit 0"
        );
        let mut h = seat(&format!("s-reaper-kill-{name}"), &script, &f);
        let reaper = h.root_pid();
        let gc = pid_in(&f);
        within(10, "not_adopted", || {
            state_parent(gc).is_some_and(|(_, parent)| parent == reaper)
        });
        let rep = h.cleanup(Duration::from_millis(300)).unwrap();
        eprintln!(
            "diag {name} gc={gc} steps={:?} gaps={:?}",
            rep.steps, rep.known_gaps
        );
        // whatever the result, the grandchild is not left running (only this test's own pid)
        if state_parent(gc).is_some_and(|(st, _)| st != "Z") {
            let _ = Command::new("kill").args(["-9", &gc.to_string()]).status();
        }
        assert!(
            rep.steps
                .iter()
                .any(|s| s.signal == "SIGKILL(under the reaper)" && s.targets.contains(&gc)),
            "reason: not_killed_under_the_reaper {name} {:?}",
            rep.steps
        );
        assert!(
            rep.steps.iter().all(|s| s.signal != "SIGKILL(group)"),
            "reason: group_kill_with_the_reaper {name} {:?}",
            rep.steps
        );
        assert!(
            !rep.known_gaps.contains(&"reaper_killed_with_children"),
            "reason: reaper_killed_with_children {name} {rep:?}"
        );
        assert!(rep.survivors.is_empty(), "reason: survivors {name} {rep:?}");
        assert_eq!(
            rep.unverified_reason(),
            Some("observed_clean"),
            "reason: not_observed_clean {name} {rep:?}"
        );
        let t = Instant::now();
        while state_parent(gc).is_some() {
            assert!(
                t.elapsed() < Duration::from_secs(2),
                "reason: not_reaped {name} gc={gc} {:?} pid1_comm={:?}",
                state_parent(gc),
                std::fs::read_to_string("/proc/1/comm").ok()
            );
            #[allow(clippy::disallowed_methods)] // test pacing only
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
