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
//! a group signal ends the seat and the reaper stays to reap. The seat is started with an
//! empty mask and those signals (and PIPE) at default, set in the spawn itself: std passes the
//! mask on (90856 lin d7cdbd2e40). Anywhere but Linux nothing is wrapped.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The hidden first argument (not in USAGE).
pub const ARG: &str = "__aibd-reaper";

/// Exit code when the reaper could not become the subreaper or start the seat.
pub const NOT_STARTED: u8 = 125;

static EXE: OnceLock<PathBuf> = OnceLock::new();

/// pv16 (3e53b RULING-pv16-orphans 題 2): what a seat's reaper would say, tried on this very
/// process (selfcheck only, after its own check tree): `Ok(())` when it can make itself the
/// child subreaper and reads that back, else a fixed reason code (`subreaper:<errno name>`,
/// `subreaper:read_back`). No path, pid or user name.
#[cfg(target_os = "linux")]
pub fn probe() -> Result<(), String> {
    use nix::sys::prctl;
    prctl::set_child_subreaper(true).map_err(|e| format!("subreaper:{e:?}"))?;
    match prctl::get_child_subreaper() {
        Ok(true) => Ok(()),
        Ok(false) => Err("subreaper:read_back".into()),
        Err(e) => Err(format!("subreaper:{e:?}")),
    }
}

/// Linux: seats are started through `exe` (this aibd). Elsewhere it does nothing.
pub fn use_exe(exe: PathBuf) {
    if cfg!(target_os = "linux") {
        let _ = EXE.set(exe);
    }
}

/// The program to start seats through: on Linux `/proc/self/exe`, which still runs this
/// very aibd after its file is replaced or deleted (an update), where the path
/// `current_exe` read would then be `… (deleted)` or another version (f163c #910 L1).
/// Elsewhere `current_exe`.
pub fn own_exe() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        return Some(PathBuf::from(LINUX_SELF_EXE));
    }
    std::env::current_exe().ok()
}

/// What [`own_exe`] gives on Linux.
const LINUX_SELF_EXE: &str = "/proc/self/exe";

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

/// r2b M1: hidden only when the set worked and the read-back is 0 (not dumpable).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn not_dumpable(set: Result<(), ()>, got: Result<bool, ()>) -> bool {
    matches!((set, got), (Ok(()), Ok(false)))
}

/// M2 kept for the reaper: on only when the set worked and the read-back is 1.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn subreaper_on(set: Result<(), ()>, got: Result<bool, ()>) -> bool {
    matches!((set, got), (Ok(()), Ok(true)))
}

/// One line to aibd on the report pipe (fd 3), when there is one.
#[cfg(target_os = "linux")]
fn say(report: &mut Option<std::fs::File>, line: &str) {
    use std::io::Write;
    if let Some(f) = report.as_mut() {
        let _ = f.write_all(format!("{line}\n").as_bytes());
    }
}

#[cfg(target_os = "linux")]
fn run(args: &[OsString]) -> u8 {
    use nix::errno::Errno;
    use nix::sys::prctl;
    use nix::sys::signal::{raise, SigSet, Signal};
    use nix::sys::wait::{waitpid, WaitStatus};
    // C1 / C3: the pipe only this process was given; close-on-exec from here on
    let mut report = aib_sys::report_fd::take_fd3();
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
    // 3e53b r2b M1: not dumpable, so the seat (same user) cannot open /proc/<this>/fd/3 and
    // write a false `done`; read back as 0
    let hidden = prctl::set_dumpable(false).map_err(|_| ());
    let hidden = not_dumpable(hidden, prctl::get_dumpable().map_err(|_| ()));
    let set = prctl::set_child_subreaper(true).map_err(|_| ());
    // C3: ON / OFF is said once, before the seat starts; a read-back that fails still starts it
    if !hidden {
        say(&mut report, "OFF:dumpable");
    } else if subreaper_on(set, prctl::get_child_subreaper().map_err(|_| ())) {
        say(&mut report, ON);
    } else {
        say(&mut report, "OFF:subreaper");
    }
    let Some(root) = spawn_seat(program, rest) else {
        return NOT_STARTED;
    };
    let Ok(seat_id) = u32::try_from(root.as_raw()) else {
        return NOT_STARTED;
    };
    let start = start_of(seat_id).unwrap_or(0);
    // the seat is waited for below with everything adopted
    let mut end = None;
    loop {
        match waitpid(None, None) {
            Ok(s) if s.pid() == Some(root) => {
                // C1: aibd knows at once, not when the last adopted one ends
                say(&mut report, &exited_line(seat_id, start, &s));
                end = Some(s);
            }
            Ok(_) | Err(Errno::EINTR) => {}
            // no child left: the seat and all it left behind have ended
            Err(_) => break,
        }
    }
    say(&mut report, DONE);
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

/// The signals the seat starts with unblocked and at their default action: the reaper's own
/// block (TERM / INT / HUP) and the Rust runtime's ignored PIPE.
#[cfg(target_os = "linux")]
fn seat_defaults() -> nix::sys::signal::SigSet {
    use nix::sys::signal::{SigSet, Signal};
    let mut s = SigSet::empty();
    for sig in [
        Signal::SIGTERM,
        Signal::SIGINT,
        Signal::SIGHUP,
        Signal::SIGPIPE,
    ] {
        s.add(sig);
    }
    s
}

/// 90856 lin d7cdbd2e40: std's `Command` passes the parent's signal mask on (Rust 1.99.1
/// "inherit the signal mask from the parent"), so the seat and every grandchild that never
/// waits for a child (dash resets its mask only after a wait) kept the reaper's TERM / INT /
/// HUP block, and a stop's SIGTERM never reached them. The seat is started with
/// `posix_spawnp` and an empty mask, those signals at their default; argv / env as bytes
/// (non-UTF-8 kept), the PATH search as `Command`. `None` = not started.
#[cfg(target_os = "linux")]
fn spawn_seat(program: &OsString, rest: &[OsString]) -> Option<nix::unistd::Pid> {
    use nix::spawn::{posix_spawnp, PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags};
    use nix::sys::signal::SigSet;
    use std::ffi::CString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let c = |o: &std::ffi::OsStr| CString::new(o.as_bytes()).ok();
    let path = c(program)?;
    let mut argv = vec![path.clone()];
    for a in rest {
        argv.push(c(a)?);
    }
    let mut envp = Vec::new();
    for (k, v) in std::env::vars_os() {
        let mut kv = k.into_vec();
        kv.push(b'=');
        kv.extend(v.into_vec());
        envp.push(CString::new(kv).ok()?);
    }
    let mut attr = PosixSpawnAttr::init().ok()?;
    attr.set_sigmask(&SigSet::empty()).ok()?;
    attr.set_sigdefault(&seat_defaults()).ok()?;
    attr.set_flags(
        PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF,
    )
    .ok()?;
    let actions = PosixSpawnFileActions::init().ok()?;
    posix_spawnp(&path, &actions, &attr, &argv, &envp).ok()
}

/// `exited <pid> <start> code <n>` / `exited <pid> <start> sig <n>`.
#[cfg(target_os = "linux")]
fn exited_line(pid: u32, start: u64, s: &nix::sys::wait::WaitStatus) -> String {
    use nix::sys::wait::WaitStatus;
    match s {
        WaitStatus::Signaled(_, sig, _) => format!("exited {pid} {start} sig {}", *sig as i32),
        WaitStatus::Exited(_, c) => format!("exited {pid} {start} code {c}"),
        _ => format!("exited {pid} {start} unknown"),
    }
}

#[cfg(not(target_os = "linux"))]
fn run(args: &[OsString]) -> u8 {
    let _ = args;
    NOT_STARTED
}

/// The first line: the reaper is the subreaper.
const ON: &str = "ON";
/// The last line: no child left.
const DONE: &str = "done";

/// `/proc/<pid>/stat`: (state, start time in clock ticks); `None` once it is gone.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn stat_of(pid: u32) -> Option<(String, u64)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_stat(&s)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_stat(s: &str) -> Option<(String, u64)> {
    // fields after the name (which may hold spaces and `)`): state is field 3, start 22
    let f: Vec<&str> = s[s.rfind(')')? + 1..].split_whitespace().collect();
    Some((f.first()?.to_string(), f.get(19)?.parse().ok()?))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn start_of(pid: u32) -> Option<u64> {
    stat_of(pid).map(|(_, s)| s)
}

/// C5: aibd's own check of an `exited` line: the seat's pid is gone, a zombie, or another
/// process now (a different start). Anything else = the line is not believed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn seat_gone(now: Option<(String, u64)>, start: u64) -> bool {
    match now {
        None => true,
        Some((state, s)) => state == "Z" || (start != 0 && s != start),
    }
}

/// What one `exited` line says, when it is well formed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_exited(line: &str) -> Option<(u32, u64, super::tree::RootEnd)> {
    let mut f = line.strip_prefix("exited ")?.split(' ');
    let pid = f.next()?.parse().ok()?;
    let start = f.next()?.parse().ok()?;
    let kind = f.next()?;
    let n: i32 = f.next()?.parse().ok()?;
    if f.next().is_some() {
        return None;
    }
    let end = match kind {
        "code" => super::tree::RootEnd {
            code: Some(n),
            signal: None,
        },
        "sig" => super::tree::RootEnd {
            code: None,
            signal: Some(n),
        },
        _ => return None,
    };
    Some((pid, start, end))
}

#[derive(Default)]
struct State {
    /// The first line: `Some(true)` = ON.
    first: Option<bool>,
    done: bool,
    eof: bool,
    /// C5: the seat as aibd itself read it (pid, start), not as any line says.
    seat: Option<(u32, u64)>,
    /// An `exited` line read before the seat was known: (pid, end).
    pending: Option<(u32, super::tree::RootEnd)>,
}

/// What a seat's reaper has said on its pipe, read by one aibd thread.
pub struct Reports {
    st: std::sync::Mutex<State>,
    cv: std::sync::Condvar,
    on_exit: Box<dyn Fn(super::tree::RootEnd) + Send + Sync>,
}

impl Reports {
    fn new(on_exit: Box<dyn Fn(super::tree::RootEnd) + Send + Sync>) -> Self {
        Reports {
            st: std::sync::Mutex::new(State::default()),
            cv: std::sync::Condvar::new(),
            on_exit,
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut g = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let t = f(&mut g);
        drop(g);
        self.cv.notify_all();
        t
    }

    /// C3: ON said first, within `timeout`; otherwise (OFF, nothing, a closed pipe) false.
    #[allow(clippy::disallowed_methods)] // one wake-up on the line or the deadline
    pub fn on(&self, timeout: std::time::Duration) -> bool {
        let g = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = self
            .cv
            .wait_timeout_while(g, timeout, |s| s.first.is_none() && !s.eof)
            .unwrap_or_else(|e| e.into_inner());
        g.first == Some(true)
    }

    /// C4: the reaper said it is done (nothing left under it), waiting up to `timeout` for
    /// the line or the pipe's end.
    #[allow(clippy::disallowed_methods)] // one wake-up on the line or the deadline
    pub fn done(&self, timeout: std::time::Duration) -> bool {
        let g = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = self
            .cv
            .wait_timeout_while(g, timeout, |s| !s.done && !s.eof)
            .unwrap_or_else(|e| e.into_inner());
        g.done
    }

    /// C5: the seat is the reaper's earliest child (what it adopts later descends from the
    /// seat, so started after it), read by aibd from /proc, never from a line.
    pub fn find_seat(&self, reaper: u32) {
        let op = crate::timers::TREE_CANCEL_WAIT.begin(Some(
            std::time::Instant::now() + std::time::Duration::from_secs(2),
        ));
        loop {
            let kids: Vec<(u32, u64)> = children_of(reaper)
                .into_iter()
                .filter_map(|c| start_of(c).map(|s| (c, s)))
                .collect();
            match earliest(&kids) {
                Some(seat) => {
                    self.seat_is(seat);
                    return;
                }
                // N1: two started in the same clock tick: which is the seat cannot be told
                None if !kids.is_empty() => return,
                None => {}
            }
            // the seat already ended before it could be read: its end comes with the reaper's
            if self.with(|s| s.pending.is_some() || s.eof) || !op.tick() {
                return;
            }
        }
    }

    fn seat_is(&self, seat: (u32, u64)) {
        let pending = self.with(|s| {
            s.seat = Some(seat);
            s.pending.take()
        });
        if let Some((pid, end)) = pending {
            self.exited(pid, end);
        }
    }

    /// An `exited` line: believed only for the seat aibd read, gone or a zombie now (C5).
    fn exited(&self, pid: u32, end: super::tree::RootEnd) {
        let seat = self.with(|s| {
            if s.seat.is_none() {
                s.pending = Some((pid, end));
            }
            s.seat
        });
        if let Some((seat_pid, start)) = seat {
            if pid == seat_pid && seat_gone(stat_of(pid), start) {
                (self.on_exit)(end);
            }
        }
    }

    /// One line read from the pipe.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn line(&self, l: &str) {
        let first = self.with(|s| {
            if s.first.is_some() {
                return false;
            }
            s.first = Some(l == ON);
            true
        });
        if first {
            return;
        }
        if l == DONE {
            self.with(|s| s.done = true);
        } else if let Some((pid, _, end)) = parse_exited(l) {
            self.exited(pid, end);
        }
    }
}

/// The one child with the earliest start; `None` when none, or when two share it (N1).
fn earliest(kids: &[(u32, u64)]) -> Option<(u32, u64)> {
    let min = kids.iter().map(|&(_, s)| s).min()?;
    let mut at = kids.iter().filter(|&&(_, s)| s == min);
    let one = *at.next()?;
    at.next().is_none().then_some(one)
}

/// The reaper's children (`/proc/<pid>/task/<pid>/children`; the reaper has one thread).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn children_of(pid: u32) -> Vec<u32> {
    std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|c| c.parse().ok())
        .collect()
}

/// The pipe set up for one seat's reaper, before it is started.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Pending {
    read: std::fs::File,
    write: std::fs::File,
}

/// Linux, with a reaper: a report pipe for `cmd`'s child (its fd 3). Otherwise `None`.
#[cfg(target_os = "linux")]
pub fn prepare(cmd: &mut std::process::Command) -> Option<Pending> {
    use std::os::fd::AsRawFd;
    exe()?;
    let (r, w) = nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC).ok()?;
    aib_sys::report_fd::give_as_fd3(cmd, w.as_raw_fd());
    Some(Pending {
        read: r.into(),
        write: w.into(),
    })
}

#[cfg(not(target_os = "linux"))]
pub fn prepare(cmd: &mut std::process::Command) -> Option<Pending> {
    let _ = cmd;
    None
}

impl Pending {
    /// After the reaper started: aibd's write end is closed and one thread reads the lines.
    /// `None` when the thread could not start (the seat then reads as without a reaper).
    pub fn started(
        self,
        on_exit: Box<dyn Fn(super::tree::RootEnd) + Send + Sync>,
    ) -> Option<std::sync::Arc<Reports>> {
        use std::io::BufRead;
        drop(self.write);
        let r = std::sync::Arc::new(Reports::new(on_exit));
        let r2 = r.clone();
        let read = self.read;
        std::thread::Builder::new()
            .name("aibd-reaper-report".into())
            .spawn(move || {
                for l in std::io::BufReader::new(read).lines() {
                    let Ok(l) = l else {
                        break;
                    };
                    r2.line(&l);
                }
                r2.with(|s| s.eof = true);
            })
            .ok()?;
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// f163c #910 L1: on Linux the reaper program is `/proc/self/exe`, never the path read
    /// at start (which an update turns into `… (deleted)`); elsewhere this program's path.
    #[test]
    fn the_reaper_program_is_proc_self_exe_on_linux() {
        let exe = own_exe().expect("own exe");
        if cfg!(target_os = "linux") {
            assert_eq!(exe, Path::new("/proc/self/exe"));
        } else {
            assert_eq!(Some(exe), std::env::current_exe().ok());
        }
    }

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
    fn an_exited_line_is_believed_only_when_the_seat_is_gone() {
        assert!(seat_gone(None, 5), "gone");
        assert!(seat_gone(Some(("Z".into(), 5)), 5), "zombie");
        assert!(
            seat_gone(Some(("S".into(), 9)), 5),
            "pid now another process"
        );
        assert!(
            !seat_gone(Some(("S".into(), 5)), 5),
            "reason: running_seat_taken_as_exited"
        );
        assert!(
            !seat_gone(Some(("R".into(), 5)), 0),
            "reason: no_start_taken"
        );
        let e = parse_exited("exited 12 34 sig 10").unwrap();
        assert_eq!((e.0, e.1, e.2.code, e.2.signal), (12, 34, None, Some(10)));
        let e = parse_exited("exited 12 34 code 7").unwrap();
        assert_eq!((e.2.code, e.2.signal), (Some(7), None));
        for bad in [
            "exited 12 34 code",
            "exited x 34 code 1",
            "exited 1 2 code 1 9",
            "ON",
        ] {
            assert!(parse_exited(bad).is_none(), "{bad}");
        }
        let s = "77 (a ) b) S 1 77 77 0 -1 4194560 1 0 0 0 0 0 0 0 20 0 1 0 4242 1 2";
        assert_eq!(parse_stat(s), Some(("S".to_string(), 4242)));
    }

    /// f163c / ebab8 21:17: a stop without lineage frees the slot only on ON + DONE. A
    /// `done` after OFF:dumpable (the seat could write the pipe) or OFF:subreaper (the
    /// orphans went to PID 1) is no ON: tree.rs keeps lineage_unavailable.
    #[test]
    fn done_after_an_off_is_never_on_and_on_then_done_is_both() {
        for off in ["OFF:dumpable", "OFF:subreaper"] {
            let r = Reports::new(Box::new(|_| {}));
            r.line(off);
            r.line(DONE);
            assert!(r.done(std::time::Duration::ZERO), "{off}");
            assert!(
                !r.on(std::time::Duration::ZERO),
                "reason: done_after_off_taken {off}"
            );
        }
        let r = Reports::new(Box::new(|_| {}));
        r.line(ON);
        r.line(DONE);
        assert!(r.on(std::time::Duration::ZERO), "reason: on_lost");
        assert!(r.done(std::time::Duration::ZERO), "reason: done_lost");
    }

    #[test]
    fn only_the_first_line_says_on_and_only_the_seat_aibd_read_can_end() {
        let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reports = |e: &std::sync::Arc<std::sync::atomic::AtomicBool>| {
            let e = e.clone();
            Reports::new(Box::new(move |_| {
                e.store(true, std::sync::atomic::Ordering::SeqCst)
            }))
        };
        let r = reports(&ended);
        r.line("OFF:subreaper");
        r.line(ON);
        assert!(!r.on(std::time::Duration::ZERO), "reason: late_on_taken");
        let r = reports(&ended);
        r.line(ON);
        assert!(r.on(std::time::Duration::ZERO));
        assert!(!r.done(std::time::Duration::ZERO));
        // a pid that is gone but is not the seat aibd read: not believed
        r.seat_is((u32::MAX - 1, 5));
        r.line("exited 4294967293 1 code 0");
        assert!(
            !ended.load(std::sync::atomic::Ordering::SeqCst),
            "reason: other_pid_taken"
        );
        // the seat itself, gone: believed, also when the line came before the seat was read
        let r = reports(&ended);
        r.line(ON);
        r.line("exited 4294967294 1 code 0");
        r.seat_is((u32::MAX - 1, 5));
        assert!(
            ended.load(std::sync::atomic::Ordering::SeqCst),
            "reason: seat_end_lost"
        );
        r.line(DONE);
        assert!(r.done(std::time::Duration::ZERO));
        // C5 (3e53b r2c N3): the seat named is running (this test process): not believed
        let me = std::process::id();
        let mine = stat_of(me);
        // N4: on Linux /proc must be read, or this part (and LR9) would be skipped quietly
        assert!(
            mine.is_some() || !cfg!(target_os = "linux"),
            "reason: proc_unreadable"
        );
        if let Some((_, start)) = mine {
            let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let r = reports(&running);
            r.line(ON);
            r.seat_is((me, start));
            r.line(&format!("exited {me} 1 code 0"));
            assert!(
                !running.load(std::sync::atomic::Ordering::SeqCst),
                "reason: running_seat_taken_as_exited"
            );
        }
    }

    #[test]
    fn hidden_only_when_set_and_read_back_as_not_dumpable() {
        assert!(not_dumpable(Ok(()), Ok(false)));
        assert!(!not_dumpable(Ok(()), Ok(true)), "reason: dumpable_ignored");
        assert!(!not_dumpable(Err(()), Ok(false)), "reason: set_ignored");
    }

    #[test]
    fn the_seat_is_the_one_earliest_child_never_a_tie() {
        assert_eq!(earliest(&[(9, 30), (7, 10), (8, 20)]), Some((7, 10)));
        assert_eq!(earliest(&[(7, 10), (8, 10)]), None, "reason: tie_taken");
        assert_eq!(earliest(&[]), None);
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
