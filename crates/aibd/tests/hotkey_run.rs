//! `aibd hotkey-run` (aib_sys::hotkey): looked at before anything else in `main`, so it reads no
//! setting and writes no file, never becomes the server, and ends when its stdin does.
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Started the way aibd will: an empty environment, in a folder of its own that stays empty.
fn start(dir: &std::path::Path, args: &[&str]) -> Child {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aibd"));
    c.arg("hotkey-run").args(args).current_dir(dir).env_clear();
    // a data folder it would have to make, if it ever came that far
    c.env("AIBD_DATA_DIR", dir.join("data"));
    if let Some(r) = std::env::var_os("SystemRoot") {
        c.env("SystemRoot", r);
    }
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start")
}

/// Waits `ms`: test pacing on a channel nobody writes to.
#[allow(clippy::disallowed_methods)] // ADR 0005 named exception: test pacing, not a daemon timer
fn pause(ms: u64) {
    let (_tx, rx) = std::sync::mpsc::channel::<()>();
    let _ = rx.recv_timeout(Duration::from_millis(ms));
}

fn ended(c: &mut Child) -> Option<i32> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Ok(Some(s)) = c.try_wait() {
            return s.code();
        }
        pause(20);
    }
    let _ = c.kill();
    let _ = c.wait();
    None
}

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("aibd-hotkey-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    d
}

#[test]
fn a_wrong_argument_ends_it_and_nothing_is_read_or_written() {
    let d = folder("bad");
    for bad in [
        &[][..],
        &["-", "-", "-"],
        &["C-A-r"],
        &["C-A-r", "-", "-", "x"],
        &["C-r", "-", "-"],
    ] {
        let mut c = start(&d, bad);
        assert_eq!(ended(&mut c), Some(64), "reason: not_refused {bad:?}");
        let mut out = String::new();
        let _ = c.stdout.take().map(|mut o| o.read_to_string(&mut out));
        assert_eq!(out, "", "reason: said_something {bad:?}");
    }
    let left = std::fs::read_dir(&d).map(Iterator::count).ok();
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(left, Some(0), "reason: wrote_a_file");
}

/// On Windows this asks the system for a real key on whoever's desktop it runs, so there it is
/// run only by name, with the person at that machine (the trial); the other tests ask for none.
#[test]
#[cfg_attr(
    windows,
    ignore = "asks the system for a real key: only with the person there"
)]
fn it_says_its_version_first_and_ends_with_its_stdin() {
    let d = folder("run");
    let mut c = start(&d, &["-", "-", "C-A-S-F11"]);
    let mut lines = BufReader::new(c.stdout.take().expect("stdout")).lines();
    let mut line = || lines.next().and_then(Result::ok).unwrap_or_default();
    let v = Command::new(env!("CARGO_BIN_EXE_aibd"))
        .arg("--version")
        .output()
        .expect("version");
    let v = String::from_utf8_lossy(&v.stdout).trim().to_string();
    assert_eq!(line(), format!("v {v}"), "reason: no_version");
    if cfg!(windows) {
        // `no 3`: a machine with no desktop to ask on, or the key is taken there
        assert!(
            ["on 3", "no 3"].contains(&line().as_str()),
            "reason: no_answer"
        );
        pause(500);
        assert!(
            c.try_wait().is_ok_and(|s| s.is_none()),
            "reason: ended_alone"
        );
        drop(c.stdin.take());
        assert_eq!(ended(&mut c), Some(0), "reason: outlives_stdin");
    } else {
        assert_eq!(ended(&mut c), Some(3), "reason: not_here_yet");
    }
    let left = std::fs::read_dir(&d).map(Iterator::count).ok();
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(left, Some(0), "reason: wrote_a_file");
}
