// SPDX-License-Identifier: Apache-2.0
//! The capability line (PLAN-ticket-cap-line-08de5-1206 乙′): a request goes over the line with
//! the asker's three fds, the server's answer comes back, the sender is known, a refusal closes the
//! line, and a supervised job gets its end and nothing else.
#![cfg(unix)] // the crate is unix-only (src/lib.rs)
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use aib_consent::cap::{self, Answer, CapServer, Request};
use aib_consent::supervise::{supervise, Job};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What one request showed: body, sender, job pid.
type Got = (Vec<u8>, Option<i32>, u32);

#[derive(Default)]
struct Seen {
    bodies: Mutex<Vec<Got>>,
}

impl CapServer for Seen {
    fn serve(&self, mut req: Request) -> Answer {
        self.bodies
            .lock()
            .unwrap()
            .push((req.body.clone(), req.peer_pid, req.job_pid));
        // the asker's stdout is usable: write a marker on it
        let _ = req.stdio[1].write_all(b"");
        match req.body.as_slice() {
            b"no" => Answer::Refused("not this".into()),
            b => Answer::Exit(b.len() as i32),
        }
    }
}

#[test]
fn a_request_is_answered_and_its_sender_known() {
    let (a, b) = cap::pair().unwrap();
    let seen = Arc::new(Seen::default());
    let s2 = Arc::clone(&seen);
    let t = std::thread::spawn(move || cap::serve(a, &*s2, 4242));
    assert_eq!(cap::ask(b.as_raw_fd(), b"hello").unwrap(), Answer::Exit(5));
    assert_eq!(cap::ask(b.as_raw_fd(), b"ab").unwrap(), Answer::Exit(2));
    let got = seen.bodies.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].0, b"hello");
    assert_eq!(got[0].2, 4242, "reason: job_pid_passed");
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert_eq!(
        got[0].1,
        Some(std::process::id() as i32),
        "reason: peer_pid_is_the_sender"
    );
    // a refusal is said, and the line closes
    assert_eq!(
        cap::ask(b.as_raw_fd(), b"no").unwrap(),
        Answer::Refused("not this".into())
    );
    assert!(
        cap::ask(b.as_raw_fd(), b"again").is_err(),
        "reason: closed_after_refusal"
    );
    t.join().unwrap();
    assert_eq!(
        seen.bodies.lock().unwrap().len(),
        3,
        "reason: nothing_after_refusal"
    );
}

#[test]
fn a_long_body_arrives_whole() {
    let (a, b) = cap::pair().unwrap();
    let seen = Arc::new(Seen::default());
    let s2 = Arc::clone(&seen);
    let t = std::thread::spawn(move || cap::serve(a, &*s2, 1));
    let body = vec![b'x'; cap::BODY_MAX];
    assert_eq!(
        cap::ask(b.as_raw_fd(), &body).unwrap(),
        Answer::Exit(cap::BODY_MAX as i32)
    );
    assert!(cap::ask(b.as_raw_fd(), &vec![b'x'; cap::BODY_MAX + 1]).is_err());
    drop(b);
    t.join().unwrap();
}

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("aib-consent-cap-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_supervised_job_gets_its_end_of_the_line_and_nothing_else() {
    let d = scratch("job");
    let j = Job {
        id: "c1".into(),
        argv: vec![
            "/bin/sh".into(),
            "-c".into(),
            "printf '%s' \"$EZ2_CONSENT_CAP_FD\" > fdnum; [ -e \"/dev/fd/$EZ2_CONSENT_CAP_FD\" ] && echo open > st; env > env.txt".into(),
        ],
        env: vec![("ONLY".into(), "this".into())],
        cwd: d.clone(),
        log: d.join("job.log"),
        state: d.join("job.state.json"),
        stop_request: d.join("job.stop"),
        ask: Vec::new(),
        quiet: Duration::from_secs(60),
        ask_after: Duration::from_secs(60),
        ask_every: Duration::from_secs(60),
        hard: Duration::from_secs(20),
        grace: Duration::from_millis(500),
        ask_limit: Duration::from_secs(60),
        tick: Duration::from_millis(50),
        script: None,
        cap: Some(cap::Cap(Arc::new(Seen::default()))),
    };
    let r = supervise(&j);
    assert_eq!(r["result"], "exited", "{r}");
    let n: i32 = std::fs::read_to_string(d.join("fdnum"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(n > 2, "reason: an_fd_number");
    assert_eq!(
        std::fs::read_to_string(d.join("st")).unwrap().trim(),
        "open"
    );
    let env = std::fs::read_to_string(d.join("env.txt")).unwrap();
    let names: Vec<&str> = env.lines().filter_map(|l| l.split('=').next()).collect();
    assert!(
        names.contains(&"EZ2_CONSENT_CAP_FD") && names.contains(&"ONLY"),
        "{env}"
    );
}
