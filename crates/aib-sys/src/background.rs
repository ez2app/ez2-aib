//! B1 (519d0 11-15 22:13, Andy agreed 22:1x): a child that leaves the darwin background tier.
//!
//! aibd runs as a launchd `ProcessType = Background` job, and every process it starts inherits
//! the background tier: CPU on the efficiency cores and throttled IO. Measured on 11-15: the
//! same 40 `git cherry` calls took 2.7 s in the foreground and 9.1 s in the background, so
//! aib-slice's scan started from aibd ran past aib-drive's 10-minute limit while the same
//! scan from a shell took under 5 minutes. aibd itself stays a background job; only the
//! children it starts for real work leave the tier.
//!
//! The call is `setpriority(PRIO_DARWIN_PROCESS, 0, 0)` — public (`sys/resource.h`), on the
//! process itself, no privilege needed — made in the forked child before `exec`, so every
//! process the child starts in turn is out of the tier too.

use std::os::unix::process::CommandExt;
use std::process::Command;

/// Makes `cmd`'s child leave the darwin background tier before it execs. A child that
/// cannot leave it still runs, only as slowly as before B1.
pub fn foreground_child(cmd: &mut Command) {
    // SAFETY: the hook runs in the forked child before `exec`; `leave` makes one
    // `setpriority` syscall, which is async-signal-safe and allocates nothing.
    unsafe { cmd.pre_exec(leave) };
}

fn leave() -> std::io::Result<()> {
    // SAFETY: `setpriority` on this process with constant arguments; no pointers.
    let _ = unsafe { libc::setpriority(libc::PRIO_DARWIN_PROCESS, 0, 0) };
    Ok(())
}

/// L1 (DESIGN-resource-budget-001c4-1215 r4 §12.2; Andy 12-15 「讓 AI 守規矩」): how a seat's
/// whole tree starts lower than the person's own programs. Set in the forked child before
/// `exec`, so the seat and every process it starts in turn inherit it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Low {
    /// nice [`LOW_NICE`] and throttled disk IO; the network is left alone (9ad07 12-15: the AI
    /// talks to its provider at full speed). A user cannot raise a nice value back.
    Nice,
    /// the darwin background tier (`taskpolicy -b`): efficiency cores, throttled disk IO **and
    /// network**. Its own switch, off by default.
    Background,
}

/// The nice value [`Low::Nice`] starts a seat at (the same as perf-thermal's).
pub const LOW_NICE: i32 = 10;

// `sys/resource.h` (public): `setiopolicy_np` is not in the libc crate
const IOPOL_TYPE_DISK: libc::c_int = 0;
const IOPOL_SCOPE_PROCESS: libc::c_int = 0;
const IOPOL_DEFAULT: libc::c_int = 0;
/// The disk IO policy [`Low::Nice`] starts a seat with (`IOPOL_THROTTLE`).
pub const IO_THROTTLE: i32 = 3;
const IOPOL_THROTTLE: libc::c_int = IO_THROTTLE;
extern "C" {
    fn setiopolicy_np(iotype: libc::c_int, scope: libc::c_int, policy: libc::c_int) -> libc::c_int;
    fn getiopolicy_np(iotype: libc::c_int, scope: libc::c_int) -> libc::c_int;
}

/// This process's own disk IO policy (`getiopolicy_np`; -1 when it cannot be read).
pub fn io_policy_self() -> i32 {
    // SAFETY: integers only, on this process.
    unsafe { getiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS) }
}

/// This process's disk IO back to the default (afb95 REVIEW-rules-l1 M1: a guard a seat starts,
/// such as sheetguard's PreToolUse hook with its 10 s, must not be throttled with the seat).
/// The nice value stays: a user cannot raise it back.
pub fn io_default_self() -> bool {
    // SAFETY: integers only, on this process.
    unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_DEFAULT) == 0 }
}

/// Makes `cmd`'s child start at `low` before it execs. A child that cannot be lowered still
/// runs, at normal priority (nothing here refuses a start).
pub fn low_child(cmd: &mut Command, low: Low) {
    let hook: fn() -> std::io::Result<()> = match low {
        Low::Nice => lower_nice,
        Low::Background => lower_background,
    };
    // SAFETY: the hook runs in the forked child before `exec`; each makes plain syscalls with
    // constant arguments (async-signal-safe, no allocation).
    unsafe { cmd.pre_exec(hook) };
}

fn lower_nice() -> std::io::Result<()> {
    // SAFETY: `setpriority` on this process with constant arguments; no pointers.
    let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, LOW_NICE) };
    // SAFETY: `setiopolicy_np` on this process with constant integer arguments; no pointers.
    let _ = unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE) };
    Ok(())
}

fn lower_background() -> std::io::Result<()> {
    // SAFETY: `setpriority` on this process with constant arguments; no pointers.
    let _ = unsafe { libc::setpriority(libc::PRIO_DARWIN_PROCESS, 0, libc::PRIO_DARWIN_BG) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L1a: a child started [`Low::Nice`] runs at [`LOW_NICE`]; one started without stays at
    /// this process's own value (both sides of the rule).
    #[test]
    fn a_child_started_low_runs_at_nice_ten_and_one_without_does_not() {
        let own = crate::prio::nice_of(std::process::id()).unwrap();
        assert!(own < LOW_NICE, "the test needs to run below {LOW_NICE}");
        let mut low = Command::new("/bin/sleep");
        low.arg("30");
        low_child(&mut low, Low::Nice);
        let mut low = low.spawn().unwrap();
        let mut plain = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let (l, p) = (
            crate::prio::nice_of(low.id()).unwrap(),
            crate::prio::nice_of(plain.id()).unwrap(),
        );
        let _ = (low.kill(), plain.kill(), low.wait(), plain.wait());
        assert_eq!(l, LOW_NICE);
        assert_eq!(p, own);
    }
}
