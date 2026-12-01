//! Run one external command in its own process group / Windows Job and kill
//! the whole tree on timeout (ADR 0004: OS process calls stay in `aib-sys`).

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// Output cap per stream (8 MiB) so a runaway child cannot exhaust memory.
const STREAM_CAP: usize = 8 * 1024 * 1024;

/// Result of running one command to completion or timeout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRun {
    pub rc: Option<i32>,
    pub timed_out: bool,
    pub output: String,
}

fn read_capped(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.by_ref().take(STREAM_CAP as u64).read_to_end(&mut buf);
        let _ = std::io::copy(&mut r, &mut std::io::sink());
        buf
    })
}

fn join_output(
    out_h: Option<std::thread::JoinHandle<Vec<u8>>>,
    err_h: Option<std::thread::JoinHandle<Vec<u8>>>,
) -> String {
    let mut bytes = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let err = err_h.and_then(|h| h.join().ok()).unwrap_or_default();
    if !err.is_empty() {
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(&err);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Run `program` with `args` in `cwd` (inheriting env plus `extra_env`),
/// killing its entire process group / Job if it exceeds `timeout`.
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; short poll for process-group timeout
pub fn run_with_timeout(
    program: &OsStr,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(OsString, OsString)],
    timeout: Duration,
) -> std::io::Result<GroupRun> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    const SIGKILL: i32 = 9;
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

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
    let out_h = child.stdout.take().map(read_capped);
    let err_h = child.stderr.take().map(read_capped);

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let rc = loop {
        match child.try_wait()? {
            Some(status) => break status.code(),
            None => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    if let Ok(pgid) = i32::try_from(child.id()) {
                        // SAFETY: pgid is our child's own process group (process_group(0));
                        // negating it signals only that group with SIGKILL.
                        unsafe {
                            let _ = kill(-pgid, SIGKILL);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };

    Ok(GroupRun {
        rc,
        timed_out,
        output: join_output(out_h, err_h),
    })
}

/// Windows implementation using [`crate::session::SessionTree`] (`KILL_ON_JOB_CLOSE`).
#[cfg(windows)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; short poll for Job timeout
pub fn run_with_timeout(
    program: &OsStr,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(OsString, OsString)],
    timeout: Duration,
) -> std::io::Result<GroupRun> {
    use crate::session::{SessionTree, Spec};
    use std::time::Instant;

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
    let (out_h, err_h) = match tree.take_output() {
        Some((o, e)) => (Some(read_capped(o)), Some(read_capped(e))),
        None => (None, None),
    };
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let rc = loop {
        if let Some(code) = tree
            .try_wait()
            .map_err(|e| std::io::Error::other(e.tag()))?
        {
            break Some(code as i32);
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = tree.kill(Duration::from_secs(2));
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };

    Ok(GroupRun {
        rc,
        timed_out,
        output: join_output(out_h, err_h),
    })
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
}
