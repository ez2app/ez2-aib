//! One command with its whole tree, stopped when the caller says so (ADR 0004: OS process calls stay
//! in `aib-sys`). [`crate::run_group`] reads the output and knows one time limit; here the output goes
//! where the caller put it (a file, however long) and the caller decides, for as long as it runs.

use std::time::Duration;

/// How [`run_watched`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watched<W> {
    /// By itself; no code when a signal ended it.
    Ended(Option<i32>),
    /// Its tree was stopped, for this reason.
    Stopped(W),
}

/// How often [`run_watched`] asks.
const ASK_EVERY: Duration = Duration::from_millis(50);

/// Run `cmd` in its own process group / Job, its output wherever the caller put it, and ask `look`
/// all the while: `Some(why)` stops its whole tree and nothing outside it. What it leaves running
/// in its tree ends with it, as with [`crate::run_group::run_with_timeout`].
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; a short poll, as in `run_group`
pub fn run_watched<W>(
    cmd: &mut std::process::Command,
    mut look: impl FnMut() -> Option<W>,
) -> std::io::Result<Watched<W>> {
    use crate::run_group::{exited, kill_group, stop_group};
    use std::os::unix::process::CommandExt;
    let mut child = cmd.process_group(0).spawn()?;
    let pid = child.id();
    loop {
        // looked at without reaping, so the number is still its group's
        if exited(pid)? {
            kill_group(pid);
            return Ok(Watched::Ended(child.wait()?.code()));
        }
        if let Some(why) = look() {
            stop_group(pid);
            let _ = child.wait();
            return Ok(Watched::Stopped(why));
        }
        std::thread::sleep(ASK_EVERY);
    }
}

/// The same in a Job (`KILL_ON_JOB_CLOSE`).
#[cfg(windows)]
#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; a short poll, as in `run_group`
pub fn run_watched<W>(
    cmd: &mut std::process::Command,
    mut look: impl FnMut() -> Option<W>,
) -> std::io::Result<Watched<W>> {
    let other = |e: crate::SysError| std::io::Error::other(e.tag());
    let job = crate::job::Job::new().map_err(other)?;
    let mut child = job.spawn(cmd).map_err(other)?;
    let end = |job: &crate::job::Job| {
        let _ = job.terminate(1);
        let _ = job.wait_empty(Duration::from_secs(5));
    };
    loop {
        if let Some(st) = child.try_wait()? {
            end(&job);
            return Ok(Watched::Ended(st.code()));
        }
        if let Some(why) = look() {
            end(&job);
            let _ = child.wait();
            return Ok(Watched::Stopped(why));
        }
        std::thread::sleep(ASK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Instant;

    /// A command that starts a child of its own and waits for it, both for a minute; the child says
    /// its number in `said`.
    #[cfg(unix)]
    #[test]
    fn a_watched_command_is_stopped_with_its_children_and_nothing_else_is() {
        let dir = std::env::temp_dir().join(format!("aib-watched-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let said = dir.join("said");
        let mut beside = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let mut cmd = std::process::Command::new("sh");
        cmd.args([
            "-c",
            "sleep 60 & echo $! > said.new; mv said.new said; wait",
        ])
        .current_dir(&dir);
        let t0 = Instant::now();
        let r = run_watched(&mut cmd, || {
            (said.exists() || t0.elapsed() > Duration::from_secs(40)).then_some("asked")
        });
        let child = std::fs::read_to_string(&said).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        let others = beside.try_wait().unwrap();
        let _ = beside.kill();
        let _ = beside.wait();
        assert_eq!(r.unwrap(), Watched::Stopped("asked"));
        assert!(t0.elapsed() < Duration::from_secs(30), "waited_for_it");
        assert!(others.is_none(), "reason: another_program_was_ended");
        let there = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", child.trim()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&there.stdout).trim().to_owned();
        assert!(!child.trim().is_empty(), "the child never started");
        // gone, or dead and not yet taken by its new parent
        assert!(
            state.is_empty() || state.starts_with('Z'),
            "reason: its_child_was_left {state}"
        );
    }

    /// On every system: nobody asks, and its own end comes back.
    #[test]
    fn a_watched_command_left_alone_ends_by_itself() {
        let (prog, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let mut cmd = std::process::Command::new(prog);
        let r = run_watched(cmd.args([flag, "exit 7"]), || None::<()>);
        assert_eq!(r.unwrap(), Watched::Ended(Some(7)));
    }
}
