#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // waits on a plain sleep for the child it started
#![cfg(unix)]

//! 席的通行碼改放檔案 (afb95 12-15 M1): the card commands, as a seat runs them, while the tree is
//! in aibd. A named pass file that gives no token: rc 2, the words say the start-up token is
//! not used, and nothing reaches aibd. No file named (not a seat), or a good one: the op goes
//! to aibd. The real `aib-plan` binary, its environment set on the child alone.

use serde_json::json;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Runs `aib-plan note N x` against a tree whose marker names a run folder that points at
/// `listener`; `pass`: the value of AIB_SEAT_TOKEN_FILE (None: not set). Answers the exit code,
/// stderr, and whether anything connected to `listener`.
fn note(dir: &Path, listener: &TcpListener, pass: Option<&Path>) -> (i32, String, bool) {
    let data = dir.join("data.json");
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-plan"));
    c.args(["note", "N", "x", "--by", "7b81e", "--data"])
        .arg(&data)
        .env("HOME", dir)
        .env_remove("AIB_SEAT_TOKEN_FILE")
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(p) = pass {
        c.env("AIB_SEAT_TOKEN_FILE", p);
    }
    let mut child = c.spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    let mut reached = false;
    let status = loop {
        match listener.accept() {
            Ok((s, _)) => {
                reached = true;
                drop(s); // closed with no answer: the binary sees aibd down
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => panic!("accept: {e}"),
        }
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        assert!(Instant::now() < end, "reason: aib_plan_hung");
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut err = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut err).unwrap();
    (status.code().unwrap_or(-1), err, reached)
}

#[test]
fn a_seat_whose_pass_file_gives_no_token_sends_nothing() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data.json");
    std::fs::write(&data, "{}").unwrap();
    let run = d.path().join("run");
    std::fs::create_dir(&run).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(
        run.join("aibd.json"),
        json!({"ip": "127.0.0.1", "port": port}).to_string(),
    )
    .unwrap();
    std::fs::write(run.join("aibd.token"), "start-up").unwrap();
    std::fs::write(
        aib_plan::via_aibd::mark_path(&data),
        json!({"pid": 0, "run": run}).to_string(),
    )
    .unwrap();

    // a named file that is not there: stops, says so, reaches nothing
    let (rc, err, reached) = note(d.path(), &listener, Some(&d.path().join("gone")));
    assert_eq!(rc, 2, "reason: broken_pass_went_on {err}");
    assert!(err.contains("開機碼"), "reason: broken_pass_unsaid {err}");
    assert!(!reached, "reason: broken_pass_sent");
    assert_eq!(std::fs::read_to_string(&data).unwrap(), "{}");

    // not a seat (no file named): the op goes to aibd with the start-up token
    let (rc, err, reached) = note(d.path(), &listener, None);
    assert!(reached, "reason: not_a_seat_not_sent rc {rc} {err}");
    assert_ne!(rc, 2, "{err}");

    // a seat with a good file: the op goes to aibd
    let good = d.path().join("pass");
    std::fs::write(&good, "seat-tok").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (rc, err, reached) = note(d.path(), &listener, Some(&good));
    assert!(reached, "reason: good_pass_not_sent rc {rc} {err}");
    assert_ne!(rc, 2, "{err}");
}
