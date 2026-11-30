//! Linux: aibd is the "child subreaper" of everything its sessions start
//! (3e53b RULING-linux-stop-unconfirmed 甲). A process whose parent exits is
//! re-parented to aibd instead of init, so the stop's scans still see it: the
//! same gap macOS closes with M1 lineage. Set once, first thing in `run`,
//! and read back; anything else is `Off`, and a stop stays
//! `lineage_unavailable` as before.
//!
//! What aibd adopts it must reap, or the zombies fill `pids.max`; but only
//! what a stop found as its own: aibd's own `Child`ren (seat roots, gh / git
//! helpers) are waited for by their owners, and `gh_view` keeps its children
//! unreaped on purpose (waitid `WNOWAIT`, no pid reuse), so a reap of every
//! child (`waitpid(-1)`) is never done here.

use std::sync::OnceLock;

/// Whether aibd adopts its sessions' orphans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subreaper {
    /// Set and read back as set, while aibd had no child yet.
    On,
    /// Why not: `not_set`, `not_linux`, `late` (children already there),
    /// `children_unreadable`, `set_failed`, `read_back_0`, `read_back_failed`.
    Off(&'static str),
}

static STATE: OnceLock<Subreaper> = OnceLock::new();

/// Set it, once: later calls return what the first one found.
pub fn set_early() -> Subreaper {
    *STATE.get_or_init(set_now)
}

/// What [`set_early`] found; `Off("not_set")` when it was never called.
pub fn state() -> Subreaper {
    STATE.get().copied().unwrap_or(Subreaper::Off("not_set"))
}

#[cfg(target_os = "linux")]
fn set_now() -> Subreaper {
    use nix::sys::prctl;
    // a child started before this would leave its orphans to init (M2): set
    // only while there is none. A child already gone cannot be seen here,
    // which is why the call is the first thing `run` does.
    match children_lists() {
        Some(l) if none_listed(&l) => {}
        Some(_) => return Subreaper::Off("late"),
        None => return Subreaper::Off("children_unreadable"),
    }
    if prctl::set_child_subreaper(true).is_err() {
        return Subreaper::Off("set_failed");
    }
    read_back(prctl::get_child_subreaper().map_err(|_| ()))
}

#[cfg(not(target_os = "linux"))]
fn set_now() -> Subreaper {
    Subreaper::Off("not_linux")
}

/// M2: only a read-back `1` is `On`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn read_back(got: Result<bool, ()>) -> Subreaper {
    match got {
        Ok(true) => Subreaper::On,
        Ok(false) => Subreaper::Off("read_back_0"),
        Err(()) => Subreaper::Off("read_back_failed"),
    }
}

/// `/proc/self/task/<tid>/children` of every thread; `None` when any read fails.
#[cfg(target_os = "linux")]
fn children_lists() -> Option<Vec<String>> {
    std::fs::read_dir("/proc/self/task")
        .ok()?
        .map(|t| std::fs::read_to_string(t.ok()?.path().join("children")).ok())
        .collect()
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn none_listed(lists: &[String]) -> bool {
    lists.iter().all(|l| l.trim().is_empty())
}

/// Reap `pid` if it is an exited child of aibd (state `Z`, parent aibd) and
/// aibd is the subreaper: called only for a process a stop found as its own,
/// never aibd's own `Child` (the caller leaves the root to its wait). One
/// `waitid(P_PID, pid, WEXITED | WNOHANG)`; `true` when it was reaped.
#[cfg(target_os = "linux")]
pub fn reap_adopted(pid: u32) -> bool {
    use nix::sys::wait::{waitid, Id, WaitPidFlag, WaitStatus};
    if state() != Subreaper::On {
        return false;
    }
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    if !zombie_child_of(&stat, std::process::id()) {
        return false;
    }
    let Ok(raw) = i32::try_from(pid) else {
        return false;
    };
    matches!(
        waitid(
            Id::Pid(nix::unistd::Pid::from_raw(raw)),
            WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG,
        ),
        Ok(s) if s != WaitStatus::StillAlive
    )
}

#[cfg(not(target_os = "linux"))]
pub fn reap_adopted(pid: u32) -> bool {
    let _ = pid;
    false
}

/// `/proc/<pid>/stat`: state `Z` and parent `me`. The name may hold spaces
/// and parentheses, so the fields are read after its last `)`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn zombie_child_of(stat: &str, me: u32) -> bool {
    let Some(rest) = stat.rfind(')').map(|i| &stat[i + 1..]) else {
        return false;
    };
    let mut f = rest.split_whitespace();
    f.next() == Some("Z") && f.next().and_then(|p| p.parse::<u32>().ok()) == Some(me)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_read_back_one_is_on() {
        assert_eq!(read_back(Ok(true)), Subreaper::On);
        assert_eq!(read_back(Ok(false)), Subreaper::Off("read_back_0"));
        assert_eq!(read_back(Err(())), Subreaper::Off("read_back_failed"));
    }

    #[test]
    fn set_only_while_no_thread_lists_a_child() {
        assert!(none_listed(&["".into(), "\n".into()]));
        assert!(none_listed(&[]));
        assert!(!none_listed(&["".into(), "4242 \n".into()]));
    }

    /// M2: `On` comes from the read-back, and aibd sets it before its runtime starts.
    #[test]
    fn the_set_is_read_back_and_comes_before_the_runtime() {
        let me = include_str!("subreaper.rs");
        let code = &me[..me.find("\n#[cfg(test)]").unwrap_or(0)];
        assert!(
            // split so the knife's anchor is only the code's line
            code.contains(concat!(
                "    read_back(prctl::get_child_",
                "subreaper().map_err(|_| ()))\n}"
            )),
            "reason: not_read_back"
        );
        let main = include_str!("../main.rs");
        let (Some(set), Some(rt)) = (
            main.find("match platform::become_subreaper() {"),
            main.find("let code = match aibd::runtime::build() {"),
        ) else {
            panic!("reason: main_moved");
        };
        assert!(set < rt, "reason: set_after_runtime");
    }

    #[test]
    fn only_an_exited_child_of_aibd_is_reaped() {
        assert!(zombie_child_of("77 (sleep) Z 10 77 77 0", 10));
        // a name with spaces and a ")" of its own
        assert!(zombie_child_of("77 (a ) b) Z 10 77", 10));
        assert!(!zombie_child_of("77 (sleep) S 10 77", 10), "running");
        assert!(!zombie_child_of("77 (sleep) Z 11 77", 10), "another parent");
        assert!(!zombie_child_of("77 sleep Z 10", 10), "unreadable");
    }
}
