// SPDX-License-Identifier: Apache-2.0
//! The capability line (PLAN-ticket-cap-line-08de5-1206 乙′): a request goes over the line with
//! the asker's three fds, the server's answer comes back, the sender is known, a refusal closes the
//! line, and a supervised job gets its end and nothing else.
#![cfg(unix)] // the crate is unix-only (src/lib.rs)
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the late child waits for the main process to end, the test polls for its file (ADR 0005 named exception, as tests/supervise.rs)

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

/// Run as a child by [`the_line_closes_when_the_sheet_ends`]: leave the job's session (so the
/// end of the job's group does not take it along), say so in `left.txt`, wait until the main
/// process is gone, then ask on the inherited line; write what came back to `late.txt` in the
/// current folder.
#[test]
#[ignore = "run by the_line_closes_when_the_sheet_ends as the late child"]
fn late_child() {
    nix::unistd::setsid().unwrap();
    std::fs::write("left.txt", "").unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let fd: i32 = std::env::var(cap::CAP_ENV).unwrap().parse().unwrap();
    let got = match cap::ask(fd, b"late") {
        Ok(a) => format!("answered {a:?}"),
        Err(_) => "refused-by-closed-line".to_owned(),
    };
    // whole or not there: the test looks for the name and reads at once
    std::fs::write("late.part", got).unwrap();
    std::fs::rename("late.part", "late.txt").unwrap();
}

/// PLAN-ticket-cap-line §4: a descendant the sheet left running asks after the main process
/// ended ⇒ nothing is served (the supervisor shuts the line when the main process is gone).
#[test]
fn the_line_closes_when_the_sheet_ends() {
    let d = scratch("late");
    let me = std::env::current_exe().unwrap();
    let seen = Arc::new(Seen::default());
    let j = Job {
        id: "c10".into(),
        argv: vec![
            "/bin/sh".into(),
            "-c".into(),
            // the main process starts the late child in the background and ends once it has left
            // the group: ended sooner, the child is cleared away with the group, as it should be
            "\"$ME\" --exact late_child --ignored --test-threads=1 >/dev/null 2>&1 & \
             until [ -e left.txt ]; do /bin/sleep 0.05; done; exit 0"
                .into(),
        ],
        env: vec![("ME".into(), me.display().to_string())],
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
        cap: Some(cap::Cap(Arc::clone(&seen) as Arc<dyn CapServer>)),
    };
    let r = supervise(&j);
    assert_eq!(r["result"], "exited", "{r}");
    let late = d.join("late.txt");
    for _ in 0..100 {
        if late.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        std::fs::read_to_string(&late).unwrap(),
        "refused-by-closed-line",
        "reason: late_child_gets_no_answer"
    );
    assert!(
        seen.bodies.lock().unwrap().is_empty(),
        "reason: nothing_served_after_the_main_process"
    );
}

/// Run as a child by [`the_line_is_shut_before_the_group_is_told_to_end`]: ask on the inherited
/// line now, and write what came back to `now.txt` in the current folder.
#[test]
#[ignore = "run by the_line_is_shut_before_the_group_is_told_to_end"]
fn asking_child() {
    let fd: i32 = std::env::var(cap::CAP_ENV).unwrap().parse().unwrap();
    let got = match cap::ask(fd, b"now") {
        Ok(a) => format!("answered {a:?}"),
        Err(_) => "refused-by-closed-line".to_owned(),
    };
    std::fs::write("now.txt", got).unwrap();
}

/// What does not heed TERM has the whole grace to itself, and the line is shut by then: the one
/// told to end asks the moment it is told, and nothing is served. Both for what an ended main
/// process left in its group, and for a main process over its hard limit.
#[test]
fn the_line_is_shut_before_the_group_is_told_to_end() {
    // on TERM it asks and ends; until then it waits
    let asks = "trap '\"$ME\" --exact asking_child --ignored --test-threads=1 >/dev/null 2>&1; \
                exit 0' TERM; : > ready.txt; while :; do /bin/sleep 0.05; done";
    let left = format!("( {asks} ) & until [ -e ready.txt ]; do /bin/sleep 0.05; done; exit 0");
    for (name, script, hard, by) in [
        ("left-behind", left.as_str(), 60, "leftovers"),
        ("hard-limit", asks, 3, "hard_limit"),
    ] {
        let d = scratch(name);
        let seen = Arc::new(Seen::default());
        let me = std::env::current_exe().unwrap();
        let j = Job {
            id: "c11".into(),
            argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
            env: vec![("ME".into(), me.display().to_string())],
            cwd: d.clone(),
            log: d.join("job.log"),
            state: d.join("job.state.json"),
            stop_request: d.join("job.stop"),
            ask: Vec::new(),
            quiet: Duration::from_secs(60),
            ask_after: Duration::from_secs(60),
            ask_every: Duration::from_secs(60),
            hard: Duration::from_secs(hard),
            grace: Duration::from_secs(20),
            ask_limit: Duration::from_secs(60),
            tick: Duration::from_millis(50),
            script: None,
            cap: Some(cap::Cap(Arc::clone(&seen) as Arc<dyn CapServer>)),
        };
        let r = supervise(&j);
        assert_eq!(r["stopped_by"], by, "reason: {name} {r}");
        let got = std::fs::read_to_string(d.join("now.txt")).unwrap_or_default();
        assert_eq!(
            got, "refused-by-closed-line",
            "reason: {name}_gets_no_answer {r}"
        );
        assert!(
            seen.bodies.lock().unwrap().is_empty(),
            "reason: {name}_served_nothing"
        );
    }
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
