//! Run one external command in its own process group / Windows Job and kill
//! the whole tree on timeout (ADR 0004: OS process calls stay in `aib-sys`).

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Output cap per stream (8 MiB) so a runaway child cannot exhaust memory.
const STREAM_CAP: usize = 8 * 1024 * 1024;

/// Result of running one command to completion or timeout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRun {
    pub rc: Option<i32>,
    pub timed_out: bool,
    pub output: String,
}

/// One stream of the command, read as it comes: what came so far is there to take, also when
/// something the command left behind holds the stream open for good.
struct Reading {
    got: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

fn read_capped(mut r: impl Read + Send + 'static) -> Reading {
    let got = Arc::new(Mutex::new(Vec::new()));
    let into = got.clone();
    let reader = std::thread::spawn(move || {
        let mut part = vec![0_u8; 64 * 1024];
        loop {
            let n = match r.read(&mut part) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut b = into.lock().unwrap_or_else(|e| e.into_inner());
            let room = STREAM_CAP.saturating_sub(b.len());
            b.extend_from_slice(&part[..n.min(room)]);
        }
    });
    Reading { got, reader }
}

/// How long the output of a tree that is gone has to close.
const CLOSING: Duration = Duration::from_secs(2);

/// The command has ended and its tree was killed; its output is read to the end. A program it left
/// outside its tree (a session of its own) may hold that open: the time limit and a stop count
/// here too (afb95 12-12 5330ea214e L1), and then there is no exit code.
fn read_out(run: GroupRun, streams: &[Reading], deadline: Instant) -> GroupRun {
    read_until(run, streams, deadline, crate::stop::asked)
}

/// [`read_out`] with the word that ends it given.
#[allow(clippy::disallowed_methods)] // a short poll, as below
fn read_until(
    mut run: GroupRun,
    streams: &[Reading],
    deadline: Instant,
    asked: impl Fn() -> bool,
) -> GroupRun {
    let closing = Instant::now() + CLOSING;
    let end = if run.timed_out {
        closing
    } else {
        deadline.max(closing)
    };
    while !streams.iter().all(|s| s.reader.is_finished()) {
        let stopped = asked();
        if stopped {
            run.rc = None;
            break;
        }
        if Instant::now() >= end {
            run.timed_out = true;
            run.rc = None;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut bytes = Vec::new();
    for s in streams {
        let b = s.got.lock().unwrap_or_else(|e| e.into_inner());
        if !bytes.is_empty() && !b.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(&b);
    }
    run.output = String::from_utf8_lossy(&bytes).into_owned();
    run
}

/// How long the command itself has to end after `SIGTERM` (it may have a file of its own to put
/// back). Only the command: what else is in its group is killed as soon as it has ended. One that
/// starts a group of its own (a control that runs tests through [`run_with_timeout`]) has to
/// listen ([`crate::stop::catch`]) and stop that group itself (afb95 12-12 5330ea214e L2).
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(5);

/// Our child has exited; it is not reaped, so its pid still names its group (ADR 0008 rule 3).
/// An error (it is no child of ours any more): the number may be somebody else's by now, so
/// nothing is sent to it (afb95 12-12 0f85f94c7d N1).
#[cfg(unix)]
fn exited(pid: u32) -> std::io::Result<bool> {
    // SAFETY: `siginfo_t` is plain data; all zero is a value of it.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let how = libc::WEXITED | libc::WNOWAIT | libc::WNOHANG;
    // SAFETY: `info` is ours and lives over the call; WNOWAIT reaps nothing.
    let r = unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, how) };
    if r != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: filled by the `waitid` that succeeded; 0 is "still running".
    Ok(unsafe { info.si_pid() } != 0)
}

/// `SIGKILL` to whatever is left of our child's group. The child is not reaped yet (the caller
/// does it afterwards), so the number is still its group's.
#[cfg(unix)]
fn kill_group(pid: u32) {
    let Ok(pgid) = i32::try_from(pid) else {
        return;
    };
    // SAFETY: pgid is our child's own process group (process_group(0)), not reaped yet.
    let _ = unsafe { libc::kill(-pgid, libc::SIGKILL) };
}

/// `SIGTERM` to the group, [`GRACE`] for the child to end, then [`kill_group`].
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // a short poll, as below
fn stop_group(pid: u32) {
    let Ok(pgid) = i32::try_from(pid) else {
        return;
    };
    // SAFETY: pgid is our child's own process group (process_group(0)), not reaped yet.
    let _ = unsafe { libc::kill(-pgid, libc::SIGTERM) };
    let end = Instant::now() + GRACE;
    while Instant::now() < end {
        match exited(pid) {
            Ok(true) => break,
            Ok(false) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return,
        }
    }
    kill_group(pid);
}

/// Files made from here on, by this program and what it starts, are as a GitHub runner makes them
/// (a self-hosted one starts at 077): `umask 022`. Nothing on Windows, which has none.
pub fn umask_022() {
    #[cfg(unix)]
    // SAFETY: `umask` only swaps the process's own mask and cannot fail.
    unsafe {
        libc::umask(0o022);
    }
}

/// Run `program` with `args` in `cwd` (inheriting env plus `extra_env`),
/// killing its entire process group / Job if it exceeds `timeout`. Asked to stop meanwhile
/// ([`crate::stop`]): the tree is stopped and there is no exit code.
pub fn run_with_timeout(
    program: &OsStr,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(OsString, OsString)],
    timeout: Duration,
) -> std::io::Result<GroupRun> {
    run_with_signal(program, args, cwd, extra_env, timeout).map(|(run, _)| run)
}

/// [`run_with_timeout`], and the signal that ended the command when one did that was not ours
/// (never on Windows).
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; short poll for process-group timeout
pub fn run_with_signal(
    program: &OsStr,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(OsString, OsString)],
    timeout: Duration,
) -> std::io::Result<(GroupRun, Option<i32>)> {
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Command, Stdio};

    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    let out = child.stdout.take().map(read_capped);
    let err = child.stderr.take().map(read_capped);
    let streams: Vec<Reading> = out.into_iter().chain(err).collect();

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut signal = None;
    let pid = child.id();
    let rc = loop {
        // looked at without reaping: what it left running in its group is killed by that number
        if exited(pid)? {
            kill_group(pid);
            let how = child.wait()?;
            signal = how.signal();
            break how.code();
        }
        if crate::stop::asked() {
            stop_group(pid);
            let _ = child.wait();
            break None;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            kill_group(pid);
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let run = GroupRun {
        rc,
        timed_out,
        output: String::new(),
    };
    Ok((read_out(run, &streams, deadline), signal))
}

/// Windows implementation using [`crate::session::SessionTree`] (`KILL_ON_JOB_CLOSE`).
#[cfg(windows)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; short poll for Job timeout
pub fn run_with_signal(
    program: &OsStr,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(OsString, OsString)],
    timeout: Duration,
) -> std::io::Result<(GroupRun, Option<i32>)> {
    use crate::session::{SessionTree, Spec};

    let mut argv = Vec::with_capacity(1 + args.len());
    argv.push(program.to_string_lossy().into_owned());
    for a in args {
        argv.push(a.to_string_lossy().into_owned());
    }
    let spec = Spec {
        argv,
        cwd: Some(cwd.to_path_buf()),
        env: extra_env.to_vec(),
        clear_env: false,
        stdin: false,
    };
    let mut tree = SessionTree::spawn(&spec).map_err(|e| std::io::Error::other(e.tag()))?;
    let streams: Vec<Reading> = match tree.take_output() {
        Some((o, e)) => vec![read_capped(o), read_capped(e)],
        None => Vec::new(),
    };
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let rc = loop {
        if let Some(code) = tree.try_exit()? {
            // what it left running in its Job holds the output open
            let _ = tree.kill(Duration::from_secs(2));
            break Some(code);
        }
        if crate::stop::asked() {
            let _ = tree.kill(Duration::from_secs(2));
            break None;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = tree.kill(Duration::from_secs(2));
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let run = GroupRun {
        rc,
        timed_out,
        output: String::new(),
    };
    Ok((read_out(run, &streams, deadline), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_command_and_captures_output() {
        let dir = std::env::temp_dir();
        #[cfg(unix)]
        let (prog, args) = (
            OsStr::new("sh"),
            vec![OsString::from("-c"), OsString::from("echo hi-knife")],
        );
        #[cfg(windows)]
        let (prog, args) = (
            OsStr::new("cmd"),
            vec![OsString::from("/C"), OsString::from("echo hi-knife")],
        );
        let r = run_with_timeout(prog, &args, &dir, &[], Duration::from_secs(10)).unwrap();
        assert!(!r.timed_out);
        assert_eq!(r.rc, Some(0));
        assert!(r.output.contains("hi-knife"), "{}", r.output);
    }

    #[test]
    fn kills_process_group_on_timeout() {
        let dir = std::env::temp_dir();
        #[cfg(unix)]
        let (prog, args) = (
            OsStr::new("sh"),
            vec![OsString::from("-c"), OsString::from("sleep 30")],
        );
        #[cfg(windows)]
        let (prog, args) = (
            OsStr::new("cmd"),
            vec![
                OsString::from("/C"),
                OsString::from("ping -n 30 127.0.0.1 >nul"),
            ],
        );
        let r = run_with_timeout(prog, &args, &dir, &[], Duration::from_millis(200)).unwrap();
        assert!(r.timed_out);
        assert_eq!(r.rc, None);
    }

    /// afb95 12-12 5330ea214e L1: the command ends at once and leaves a child in its tree with the
    /// output open. Its exit code comes back soon, and the child is gone.
    #[test]
    fn what_a_command_leaves_in_its_tree_is_ended_with_it() {
        let dir = std::env::temp_dir();
        #[cfg(unix)]
        let (prog, args) = (
            OsStr::new("sh"),
            ["-c", "sleep 60 & echo left $!"].map(OsString::from),
        );
        #[cfg(windows)]
        let (prog, args) = (
            OsStr::new("cmd"),
            ["/C", "start /B ping -n 60 127.0.0.1"].map(OsString::from),
        );
        let r = run_with_timeout(prog, &args, &dir, &[], Duration::from_secs(30)).unwrap();
        assert!(!r.timed_out, "waited_for_what_it_left");
        assert_eq!(r.rc, Some(0), "{}", r.output);
        #[cfg(unix)]
        {
            let left = r.output.trim().trim_start_matches("left ").to_owned();
            let there = std::process::Command::new("ps")
                .args(["-o", "stat=", "-p", &left])
                .output()
                .unwrap();
            let state = String::from_utf8_lossy(&there.stdout).trim().to_owned();
            // gone, or dead and not yet taken by its new parent
            assert!(state.is_empty() || state.starts_with('Z'), "left: {state}");
        }
    }

    /// [`read_until`] on every system (a Windows Job leaves nothing outside it that a test could
    /// start): this test itself holds the output open. The time limit ends it, and so does a stop,
    /// at once and not called out of time; what was said is kept.
    #[test]
    fn output_held_open_by_another_ends_at_the_limit_or_a_stop() {
        use std::io::Write;
        for stop in [false, true] {
            let (r, mut w) = std::io::pipe().unwrap();
            w.write_all(b"said").unwrap();
            let stream = read_capped(r);
            // it is there before the wait starts: a stop would not wait for it
            while stream.got.lock().unwrap().is_empty() {
                std::thread::yield_now();
            }
            let run = GroupRun {
                rc: Some(0),
                timed_out: false,
                output: String::new(),
            };
            let t0 = Instant::now();
            let long = Duration::from_secs(if stop { 60 } else { 3 });
            let run = read_until(run, &[stream], t0 + long, || {
                stop || t0.elapsed() > Duration::from_secs(60)
            });
            assert!(t0.elapsed() < Duration::from_secs(30), "waited_for_it");
            assert_eq!(run.timed_out, !stop, "reason: stop={stop}");
            assert_eq!(run.rc, None, "reason: exit_code_kept");
            assert_eq!(run.output, "said", "output_lost");
            drop(w);
        }
    }

    /// A pid that is no child of ours is an error, not "ended": the group of it would be killed.
    #[cfg(unix)]
    #[test]
    fn a_pid_not_our_child_is_not_called_ended() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        assert!(exited(child.id()).is_err(), "reason: another_pid_ended");
    }

    /// The same child in a group of its own is out of the tree: the time limit still counts, and
    /// what was said is kept.
    #[cfg(unix)]
    #[test]
    fn output_held_open_from_outside_the_tree_ends_at_the_limit() {
        let dir = std::env::temp_dir();
        let args = ["-c", "set -m; sleep 20 & echo said"].map(OsString::from);
        let t0 = Instant::now();
        let limit = Duration::from_secs(1);
        let r = run_with_timeout(OsStr::new("bash"), &args, &dir, &[], limit).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(15), "waited_for_it");
        assert!(r.timed_out, "no_limit");
        assert_eq!(r.rc, None);
        assert!(r.output.contains("said"), "output_lost");
    }
}
