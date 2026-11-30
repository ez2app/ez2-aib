//! Linux: each seat's root is a small reaper (3e53b REVIEW-subreaper r1 M1, choice 乙). The
//! same aibd program, started as `aibd __aibd-reaper <program> <args>…`, makes itself the child
//! subreaper (set, read back), starts the seat, and waits for every child it has: the seat's
//! orphans come back to it, not to init, and are reaped the moment they end. It has no other
//! child, so waiting for any (`waitpid(-1)`) takes nobody else's; aibd itself is not a
//! subreaper, and its own children (gh / git helpers, gh_view's WNOWAIT) are not touched.
//!
//! It leaves when the seat has ended and no child is left, with the seat's exit: its code, or
//! the same signal raised on itself. The stop's scans see the orphans under the recorded root
//! (the reaper), so lineage is not needed. TERM / INT / HUP are blocked in it (not handled):
//! a group signal ends the seat and the reaper stays to reap; children start with an empty
//! mask (std resets it). Anywhere but Linux nothing is wrapped.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The hidden first argument (not in USAGE).
pub const ARG: &str = "__aibd-reaper";

/// Exit code when the reaper could not become the subreaper or start the seat.
pub const NOT_STARTED: u8 = 125;

static EXE: OnceLock<PathBuf> = OnceLock::new();

/// Linux: seats are started through `exe` (this aibd). Elsewhere it does nothing.
pub fn use_exe(exe: PathBuf) {
    if cfg!(target_os = "linux") {
        let _ = EXE.set(exe);
    }
}

/// The program seats are started through, if any.
pub fn exe() -> Option<&'static Path> {
    EXE.get().map(PathBuf::as_path)
}

/// `(program, args)` the root is started as: through the reaper when there is one.
pub fn wrap(program: &Path, args: &[OsString]) -> (PathBuf, Vec<OsString>) {
    match exe() {
        Some(e) => {
            let mut a = vec![OsString::from(ARG), program.as_os_str().to_owned()];
            a.extend(args.iter().cloned());
            (e.to_path_buf(), a)
        }
        None => (program.to_path_buf(), args.to_vec()),
    }
}

/// Called first in `main`, before anything else runs: `Some(code)` when this process was
/// started as the reaper.
pub fn run_if_asked() -> Option<std::process::ExitCode> {
    let mut a = std::env::args_os().skip(1);
    if a.next().as_deref() != Some(std::ffi::OsStr::new(ARG)) {
        return None;
    }
    let rest: Vec<OsString> = a.collect();
    Some(std::process::ExitCode::from(run(&rest)))
}

/// M2 kept for the reaper: on only when the set worked and the read-back is 1.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn subreaper_on(set: Result<(), ()>, got: Result<bool, ()>) -> bool {
    matches!((set, got), (Ok(()), Ok(true)))
}

#[cfg(target_os = "linux")]
fn run(args: &[OsString]) -> u8 {
    use nix::errno::Errno;
    use nix::sys::prctl;
    use nix::sys::signal::{raise, SigSet, Signal};
    use nix::sys::wait::{waitpid, WaitStatus};
    let Some((program, rest)) = args.split_first() else {
        return NOT_STARTED;
    };
    let mut blocked = SigSet::empty();
    for s in [Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP] {
        blocked.add(s);
    }
    if blocked.thread_block().is_err() {
        return NOT_STARTED;
    }
    let set = prctl::set_child_subreaper(true).map_err(|_| ());
    if !subreaper_on(set, prctl::get_child_subreaper().map_err(|_| ())) {
        eprintln!("aibd reaper: subreaper_off");
        return NOT_STARTED;
    }
    let Ok(seat) = std::process::Command::new(program).args(rest).spawn() else {
        return NOT_STARTED;
    };
    let Ok(raw) = i32::try_from(seat.id()) else {
        return NOT_STARTED;
    };
    let root = nix::unistd::Pid::from_raw(raw);
    // the seat is waited for below with everything adopted; its Child is never waited on
    let mut end = None;
    loop {
        match waitpid(None, None) {
            Ok(s) if s.pid() == Some(root) => end = Some(s),
            Ok(_) | Err(Errno::EINTR) => {}
            // no child left: the seat and all it left behind have ended
            Err(_) => break,
        }
    }
    match end {
        Some(WaitStatus::Exited(_, code)) => u8::try_from(code).unwrap_or(1),
        Some(WaitStatus::Signaled(_, sig, _)) => {
            let mut only = SigSet::empty();
            only.add(sig);
            let _ = only.thread_unblock();
            let _ = raise(sig);
            u8::try_from(128 + sig as i32).unwrap_or(1)
        }
        _ => NOT_STARTED,
    }
}

#[cfg(not(target_os = "linux"))]
fn run(args: &[OsString]) -> u8 {
    let _ = args;
    NOT_STARTED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_only_when_set_and_read_back_as_one() {
        assert!(subreaper_on(Ok(()), Ok(true)));
        assert!(
            !subreaper_on(Ok(()), Ok(false)),
            "reason: read_back_ignored"
        );
        assert!(!subreaper_on(Ok(()), Err(())), "reason: read_back_ignored");
        assert!(!subreaper_on(Err(()), Ok(true)), "reason: set_ignored");
    }

    #[test]
    fn nothing_is_wrapped_without_a_reaper() {
        if exe().is_none() {
            let (p, a) = wrap(Path::new("/bin/x"), &["-y".into()]);
            assert_eq!(
                (p.as_path(), a),
                (Path::new("/bin/x"), vec![OsString::from("-y")])
            );
        }
    }
}
