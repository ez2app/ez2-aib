//! R2 (perf-thermal; DESIGN-plugins-perf-clean-ebab8-1127 r1 §B, 3e53b PRE-READ-plugins-perf-clean
//! r1 B1 B2): one process's scheduling priority on macOS, `setpriority` / `getpriority(PRIO_PROCESS,
//! pid)` (`sys/resource.h`, public).
//!
//! - The caller proves `pid` is its own first (aibd: the session tree's identity check, pid +
//!   start time + unique id, right before the call); this module takes the pid as given.
//! - A user may raise the nice value of its own processes but never lower it back (that needs
//!   root), so there is no "restore" here: a process that was lowered stays so until it ends.
//! - Windows lowers a whole Job through its limit instead ([`crate::job::Job::set_low`]); there
//!   the held Job handle is the identity and no pid is looked up.
//!
//! Off macOS both calls are [`SysError::Unsupported`].

use crate::SysError;

/// Set `pid`'s nice value to `nice` (higher = lower priority).
#[cfg(target_os = "macos")]
pub fn set_nice(pid: u32, nice: i32) -> Result<(), SysError> {
    if pid == 0 || i32::try_from(pid).is_err() {
        return Err(SysError::BadPid);
    }
    // SAFETY: integers only; `PRIO_PROCESS` with a pid that is not 0 (0 would be this process).
    let r = unsafe { libc::setpriority(libc::PRIO_PROCESS, pid, nice) };
    if r == 0 {
        Ok(())
    } else {
        Err(SysError::from_errno(
            std::io::Error::last_os_error().raw_os_error().unwrap_or(0),
        ))
    }
}

/// `pid`'s nice value now.
#[cfg(target_os = "macos")]
pub fn nice_of(pid: u32) -> Result<i32, SysError> {
    if pid == 0 || i32::try_from(pid).is_err() {
        return Err(SysError::BadPid);
    }
    // -1 is also a real nice value: clear errno first and read it after
    // SAFETY: `__error` returns this thread's errno location, valid for the thread's life.
    let e = unsafe { libc::__error() };
    // SAFETY: `e` is this thread's errno; writing 0 is how `getpriority` errors are told apart.
    unsafe { *e = 0 };
    // SAFETY: integers only, as in `set_nice`.
    let r = unsafe { libc::getpriority(libc::PRIO_PROCESS, pid) };
    // SAFETY: reading this thread's errno right after the call.
    let err = unsafe { *e };
    if r == -1 && err != 0 {
        return Err(SysError::from_errno(err));
    }
    Ok(r)
}

/// Not on this OS.
#[cfg(not(target_os = "macos"))]
pub fn set_nice(_pid: u32, _nice: i32) -> Result<(), SysError> {
    Err(SysError::Unsupported)
}

/// Not on this OS.
#[cfg(not(target_os = "macos"))]
pub fn nice_of(_pid: u32) -> Result<i32, SysError> {
    Err(SysError::Unsupported)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// R2a: a child of ours is lowered and reads back; it cannot be raised back (no root).
    #[test]
    fn our_child_is_lowered_and_not_raised_back() {
        let mut c = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = c.id();
        let before = nice_of(pid).unwrap();
        if before < 10 {
            set_nice(pid, 10).unwrap();
            assert_eq!(nice_of(pid).unwrap(), 10);
            assert_eq!(set_nice(pid, before), Err(SysError::PermissionDenied));
        }
        assert_eq!(set_nice(0, 10), Err(SysError::BadPid));
        let _ = c.kill();
        let _ = c.wait();
    }
}
