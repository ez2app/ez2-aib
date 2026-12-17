//! E1 (r46 ghost seats; DESIGN-r46-ghost-end-18992-1218, afb95 REVIEW-r46-ghost-end
//! 4c7fad58eb703710): the person ends one program a seat left behind. Only that one pid,
//! never its group or its children. Who it is (start, program) and whose it is (the account)
//! are read again on what will be ended, right before the signal.
//!
//! How each OS holds "what will be ended":
//! - **Linux:** `pidfd_open(pid)` first. With the fd held, `/proc/<pid>/stat` (start in clock
//!   ticks since boot, terminal, session), `status` (the four uids) and `exe` are read; the
//!   signal goes through the fd (`pidfd_send_signal`), so it reaches the process the fd names
//!   or nothing. No pidfd (a kernel before 5.3: `ENOSYS`; refused: `EPERM`) ⇒
//!   [`Ended::Unsupported`]. There is no fallback to "read, then `kill(pid)`" (afb95 M2).
//! - **macOS:** no pidfd. M2 (`proc_bsdinfo`: uid, real and saved uid, start in µs, terminal)
//!   and `proc_pidpath` are read, then `kill(pid)`. A pid that ends and is reused inside the
//!   microseconds between the two is not ruled out (afb95 §4.3).
//! - **Windows:** `OpenProcess` with terminate + limited query + synchronize; the image path,
//!   the token's user SID and session and the creation time are read on that handle (as U2
//!   does), and `TerminateProcess` ends that same handle. There is no polite ask for another
//!   console's program: Windows ends only by force (`hard`), in its own fingerprint window
//!   (afb95 §4.2; no AttachConsole + CTRL_BREAK).
//!
//! [`may_end`] and [`end_on`] are plain Rust, tested on every platform with a fake hold.

use std::path::PathBuf;

use crate::SysError;

/// What a process is, read in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub pid: u32,
    /// Start, in this OS's own unit: macOS µs since 1970, Linux clock ticks since boot,
    /// Windows FILETIME 100 ns. Compared only with a start read by this module.
    pub start: u64,
    /// The account: macOS / Linux the uid as text (`mixed` when its real, effective and saved
    /// ids differ), Windows the token's user SID bytes then its session (4 bytes, LE).
    pub owner: Vec<u8>,
    /// The program's full path. Never shown on the page; only its file name is.
    pub exe: PathBuf,
    /// It has a controlling terminal and that terminal's session leader still runs (a person's
    /// own shell): never offered (afb95 §4.1). `None`: no such thing here (Windows) or not read.
    pub tty_open: Option<bool>,
}

/// The process the person agreed to end: what [`look`] read before the fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want {
    pub pid: u32,
    pub start: u64,
    pub exe: PathBuf,
}

/// What came of one end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The signal (or `TerminateProcess`) went to that process.
    Sent,
    /// It is not there any more; nothing was sent.
    Gone,
    /// Another program, another start, or a terminal of a person: nothing was sent.
    Changed,
    /// It runs as another account: nothing was sent (afb95 M1).
    OtherAccount,
    /// This OS cannot do it safely (no pidfd; a polite ask on Windows): nothing was sent.
    Unsupported,
    /// A pid that is never ended (0, 1, this process): nothing was sent.
    Refused,
    /// A read or the signal failed for another reason.
    Failed,
}

impl Ended {
    /// The code the page gets.
    pub fn code(self) -> &'static str {
        match self {
            Ended::Sent => "sent",
            Ended::Gone => "gone",
            Ended::Changed => "changed",
            Ended::OtherAccount => "other_account",
            Ended::Unsupported => "unsupported",
            Ended::Refused => "refused",
            Ended::Failed => "failed",
        }
    }
}

/// Whether `seen` is the process the person agreed to end, as this account. Pid first (0, 1
/// and this process are never ended: a `kill(0)` would reach a whole group), then the account,
/// then who it is, then a person's open terminal.
pub fn may_end(seen: &Seen, want: &Want, me: &[u8], my_pid: u32) -> Result<(), Ended> {
    if want.pid <= 1 || want.pid == my_pid || seen.pid != want.pid {
        return Err(Ended::Refused);
    }
    if me.is_empty() || seen.owner != me {
        return Err(Ended::OtherAccount);
    }
    if seen.start != want.start || seen.exe != want.exe {
        return Err(Ended::Changed);
    }
    if seen.tty_open == Some(true) {
        return Err(Ended::Changed);
    }
    Ok(())
}

/// A process held open for one end: its reads and its one signal go to the same thing.
pub trait Hold {
    /// What it is now, read on this hold.
    fn seen(&self) -> Result<Seen, SysError>;
    /// The one signal: `hard` = SIGKILL / TerminateProcess, else SIGTERM.
    fn signal(&self, hard: bool) -> Result<(), SysError>;
}

/// Open, read on the hold, check, then send once. Nothing is sent unless every step passed.
pub fn end_on<H: Hold>(
    opened: Result<H, SysError>,
    want: &Want,
    me: &[u8],
    my_pid: u32,
    hard: bool,
) -> Ended {
    let h = match opened {
        Ok(h) => h,
        Err(e) => return not_held(&e),
    };
    let seen = match h.seen() {
        Ok(s) => s,
        Err(e) => return not_held(&e),
    };
    if let Err(no) = may_end(&seen, want, me, my_pid) {
        return no;
    }
    match h.signal(hard) {
        Ok(()) => Ended::Sent,
        Err(SysError::Gone) => Ended::Gone,
        Err(SysError::Unsupported) => Ended::Unsupported,
        Err(SysError::PermissionDenied) => Ended::OtherAccount,
        Err(_) => Ended::Failed,
    }
}

fn not_held(e: &SysError) -> Ended {
    match e {
        SysError::Gone => Ended::Gone,
        SysError::Unsupported => Ended::Unsupported,
        SysError::PermissionDenied => Ended::OtherAccount,
        SysError::BadPid => Ended::Refused,
        _ => Ended::Failed,
    }
}

/// This process's account, in [`Seen::owner`]'s form.
pub fn me() -> Result<Vec<u8>, SysError> {
    os::me()
}

/// What `pid` is now (for the list and the fingerprint window).
pub fn look(pid: u32) -> Result<Seen, SysError> {
    if pid <= 1 {
        return Err(SysError::BadPid);
    }
    os::open(pid, true)?.seen()
}

/// End `want` once, checked on what is ended (see the module notes per OS).
pub fn end_checked(want: &Want, hard: bool) -> Ended {
    let my_pid = std::process::id();
    if want.pid <= 1 || want.pid == my_pid {
        return Ended::Refused;
    }
    let Ok(me) = me() else {
        return Ended::Failed;
    };
    end_on(os::open(want.pid, hard), want, &me, my_pid, hard)
}

/// The uid as [`Seen::owner`] holds it: its digits when every id given is the same, `mixed`
/// otherwise (a setuid program is never this account's to end).
pub fn uid_owner(ids: &[u32]) -> Vec<u8> {
    match ids.split_first() {
        Some((first, rest)) if rest.iter().all(|i| i == first) => first.to_string().into_bytes(),
        _ => b"mixed".to_vec(),
    }
}

/// `/proc/<pid>/stat`'s session, terminal and start (fields 6, 7, 22). The program name in
/// field 2 may hold spaces and parentheses: fields are counted after its last `)`.
pub fn stat_fields(stat: &str) -> Option<(u32, u64, u64)> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // after `)`: f[0] is field 3 (state), so field n is f[n - 3]
    let session = f.get(3)?.parse().ok()?;
    let tty = f.get(4)?.parse::<i64>().ok()?;
    let start = f.get(19)?.parse().ok()?;
    Some((session, u64::try_from(tty).unwrap_or(1), start))
}

/// `/proc/<pid>/status`'s `Uid:` line: real, effective, saved, filesystem.
pub fn status_uids(status: &str) -> Option<Vec<u32>> {
    let line = status.lines().find(|l| l.starts_with("Uid:"))?;
    let ids: Vec<u32> = line["Uid:".len()..]
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    (ids.len() == 4).then_some(ids)
}

#[cfg(target_os = "macos")]
mod os {
    use super::{uid_owner, Hold, Seen};
    use crate::{Macos, SysError};

    pub struct Mac {
        pid: u32,
    }

    pub fn me() -> Result<Vec<u8>, SysError> {
        // SAFETY: no arguments; getuid cannot fail.
        let r = unsafe { libc::getuid() };
        // SAFETY: as above.
        let e = unsafe { libc::geteuid() };
        Ok(uid_owner(&[r, e]))
    }

    pub fn open(pid: u32, _hard: bool) -> Result<Mac, SysError> {
        Ok(Mac { pid })
    }

    impl Hold for Mac {
        fn seen(&self) -> Result<Seen, SysError> {
            let m = Macos;
            let b = m.bsd_raw(self.pid)?;
            let exe = m.exe_path(self.pid)?;
            // NODEV is (dev_t)-1: no controlling terminal
            let tty_open = if b.e_tdev == u32::MAX || b.e_tdev == 0 {
                Some(false)
            } else {
                let sid = m.session_of(self.pid)?;
                Some(match m.bsd_raw(sid) {
                    Ok(_) | Err(SysError::PermissionDenied) => true,
                    Err(SysError::Gone) => false,
                    Err(e) => return Err(e),
                })
            };
            Ok(Seen {
                pid: b.pbi_pid,
                start: b
                    .pbi_start_tvsec
                    .saturating_mul(1_000_000)
                    .saturating_add(b.pbi_start_tvusec),
                owner: uid_owner(&[b.pbi_uid, b.pbi_ruid, b.pbi_svuid]),
                exe,
                tty_open,
            })
        }

        fn signal(&self, hard: bool) -> Result<(), SysError> {
            Macos.signal_one(self.pid, hard)
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::{stat_fields, status_uids, uid_owner, Hold, Seen};
    use crate::SysError;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    pub struct Pidfd {
        pid: u32,
        fd: OwnedFd,
    }

    fn errno() -> i32 {
        std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
    }

    pub fn me() -> Result<Vec<u8>, SysError> {
        // SAFETY: no arguments; getuid cannot fail.
        let r = unsafe { libc::getuid() };
        // SAFETY: as above.
        let e = unsafe { libc::geteuid() };
        Ok(uid_owner(&[r, e]))
    }

    /// `pidfd_open`; no pidfd here ⇒ `Unsupported` (afb95 M2: never a plain `kill`).
    pub fn open(pid: u32, _hard: bool) -> Result<Pidfd, SysError> {
        let p = libc::pid_t::try_from(pid).map_err(|_| SysError::BadPid)?;
        if p <= 1 {
            return Err(SysError::BadPid);
        }
        // SAFETY: the syscall takes a pid and flags 0 and returns a new fd or -1.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, p, 0) };
        if fd < 0 {
            return Err(match errno() {
                libc::ENOSYS | libc::EPERM => SysError::Unsupported,
                e => SysError::from_errno(e),
            });
        }
        let fd = i32::try_from(fd).map_err(|_| SysError::Unknown)?;
        // SAFETY: `fd` was just returned by pidfd_open and is owned by nobody else.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Pidfd { pid, fd })
    }

    fn read(path: String) -> Result<String, SysError> {
        std::fs::read_to_string(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => SysError::Gone,
            std::io::ErrorKind::PermissionDenied => SysError::PermissionDenied,
            _ => SysError::Unknown,
        })
    }

    impl Hold for Pidfd {
        /// Read with the fd held: a pid reused since the fd was opened shows another start.
        fn seen(&self) -> Result<Seen, SysError> {
            let stat = read(format!("/proc/{}/stat", self.pid))?;
            let (session, tty, start) = stat_fields(&stat).ok_or(SysError::Unknown)?;
            let uids = status_uids(&read(format!("/proc/{}/status", self.pid))?)
                .ok_or(SysError::Unknown)?;
            let exe = std::fs::read_link(format!("/proc/{}/exe", self.pid)).map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    SysError::Gone
                } else {
                    SysError::PermissionDenied
                }
            })?;
            let tty_open = if tty == 0 {
                false
            } else {
                session > 0 && std::path::Path::new(&format!("/proc/{session}")).exists()
            };
            Ok(Seen {
                pid: self.pid,
                start,
                owner: uid_owner(&uids),
                exe,
                tty_open: Some(tty_open),
            })
        }

        fn signal(&self, hard: bool) -> Result<(), SysError> {
            let sig = if hard { libc::SIGKILL } else { libc::SIGTERM };
            // SAFETY: the fd is a live pidfd owned by `self`; no siginfo (null), flags 0.
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    self.fd.as_raw_fd(),
                    sig,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            if rc != 0 {
                return Err(match errno() {
                    libc::ENOSYS => SysError::Unsupported,
                    e => SysError::from_errno(e),
                });
            }
            Ok(())
        }
    }
}

#[cfg(windows)]
mod os {
    use super::{Hold, Seen};
    use crate::job::Process;
    use crate::SysError;

    pub struct Win {
        p: Process,
    }

    fn owner(sid: Vec<u8>, session: u32) -> Vec<u8> {
        let mut v = sid;
        v.extend_from_slice(&session.to_le_bytes());
        v
    }

    pub fn me() -> Result<Vec<u8>, SysError> {
        let (sid, session) = crate::winstop::win::own_identity().map_err(|_| SysError::Unknown)?;
        Ok(owner(sid, session))
    }

    /// Windows ends only by force: a polite ask is `Unsupported` before anything is opened.
    pub fn open(pid: u32, hard: bool) -> Result<Win, SysError> {
        if !hard {
            return Err(SysError::Unsupported);
        }
        Ok(Win {
            p: Process::open_terminable(pid)?,
        })
    }

    impl Hold for Win {
        fn seen(&self) -> Result<Seen, SysError> {
            let s = crate::winstop::win::seen(&self.p).map_err(|_| SysError::PermissionDenied)?;
            Ok(Seen {
                pid: self.p.pid(),
                start: s.created,
                owner: owner(s.sid, s.session),
                exe: s.path,
                tty_open: None,
            })
        }

        fn signal(&self, hard: bool) -> Result<(), SysError> {
            if !hard {
                return Err(SysError::Unsupported);
            }
            self.p.terminate(1)
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod os {
    use super::{Hold, Seen};
    use crate::SysError;

    pub struct NoOs;

    pub fn me() -> Result<Vec<u8>, SysError> {
        Err(SysError::Unsupported)
    }

    pub fn open(_pid: u32, _hard: bool) -> Result<NoOs, SysError> {
        Err(SysError::Unsupported)
    }

    impl Hold for NoOs {
        fn seen(&self) -> Result<Seen, SysError> {
            Err(SysError::Unsupported)
        }
        fn signal(&self, _hard: bool) -> Result<(), SysError> {
            Err(SysError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        seen: Result<Seen, SysError>,
        sent: RefCell<Vec<(u32, bool)>>,
    }

    impl Hold for &Fake {
        fn seen(&self) -> Result<Seen, SysError> {
            self.seen.clone()
        }
        fn signal(&self, hard: bool) -> Result<(), SysError> {
            let pid = self.seen.as_ref().map_or(0, |s| s.pid);
            self.sent.borrow_mut().push((pid, hard));
            Ok(())
        }
    }

    const ME: &[u8] = b"501";

    fn seen(pid: u32, start: u64, owner: &[u8], exe: &str, tty: Option<bool>) -> Seen {
        Seen {
            pid,
            start,
            owner: owner.to_vec(),
            exe: PathBuf::from(exe),
            tty_open: tty,
        }
    }

    fn want() -> Want {
        Want {
            pid: 4242,
            start: 1_700_000_000_000_001,
            exe: PathBuf::from("/opt/tool/bin/node"),
        }
    }

    fn fake(s: Result<Seen, SysError>) -> Fake {
        Fake {
            seen: s,
            sent: RefCell::new(Vec::new()),
        }
    }

    fn run(f: &Fake, hard: bool) -> Ended {
        end_on(Ok(f), &want(), ME, 77, hard)
    }

    /// The one agreed process of this account: one signal, to that pid only, as asked.
    #[test]
    fn the_agreed_process_gets_one_signal_and_nothing_else_does() {
        let w = want();
        let f = fake(Ok(seen(
            w.pid,
            w.start,
            ME,
            "/opt/tool/bin/node",
            Some(false),
        )));
        assert_eq!(run(&f, false), Ended::Sent);
        assert_eq!(*f.sent.borrow(), vec![(4242, false)]);
        let g = fake(Ok(seen(w.pid, w.start, ME, "/opt/tool/bin/node", None)));
        assert_eq!(run(&g, true), Ended::Sent);
        assert_eq!(*g.sent.borrow(), vec![(4242, true)]);
    }

    /// afb95 L1: a pid reused after exit (another start) is not ended.
    #[test]
    fn a_reused_pid_is_not_ended() {
        let w = want();
        let f = fake(Ok(seen(w.pid, w.start + 1, ME, "/opt/tool/bin/node", None)));
        assert_eq!(run(&f, true), Ended::Changed);
        let g = fake(Ok(seen(w.pid, w.start - 1, ME, "/opt/tool/bin/node", None)));
        assert_eq!(run(&g, true), Ended::Changed);
        assert!(f.sent.borrow().is_empty() && g.sent.borrow().is_empty());
    }

    /// Design §3: the same pid and start but another program is not ended.
    #[test]
    fn another_program_at_the_same_pid_and_start_is_not_ended() {
        let w = want();
        let f = fake(Ok(seen(w.pid, w.start, ME, "/opt/tool/bin/nodejs", None)));
        assert_eq!(run(&f, true), Ended::Changed);
        assert!(f.sent.borrow().is_empty());
    }

    /// afb95 M1 / L1: another account (or mixed ids, a setuid program) is not ended.
    #[test]
    fn another_accounts_process_is_not_ended() {
        let w = want();
        let f = fake(Ok(seen(w.pid, w.start, b"0", "/opt/tool/bin/node", None)));
        assert_eq!(run(&f, true), Ended::OtherAccount);
        let g = fake(Ok(seen(
            w.pid,
            w.start,
            b"mixed",
            "/opt/tool/bin/node",
            None,
        )));
        assert_eq!(run(&g, true), Ended::OtherAccount);
        let h = fake(Ok(seen(w.pid, w.start, b"", "/opt/tool/bin/node", None)));
        assert_eq!(end_on(Ok(&h), &w, b"", 77, true), Ended::OtherAccount);
        assert!(f.sent.borrow().is_empty() && g.sent.borrow().is_empty());
        assert!(h.sent.borrow().is_empty());
    }

    /// afb95 §4.1: a program in a person's open terminal is not ended.
    #[test]
    fn a_program_in_an_open_terminal_is_not_ended() {
        let w = want();
        let f = fake(Ok(seen(
            w.pid,
            w.start,
            ME,
            "/opt/tool/bin/node",
            Some(true),
        )));
        assert_eq!(run(&f, false), Ended::Changed);
        assert!(f.sent.borrow().is_empty());
    }

    /// afb95 M2: no pidfd (or a hold that is refused) ⇒ unsupported, no signal at all.
    #[test]
    fn no_hold_sends_nothing() {
        let w = want();
        let f = fake(Ok(seen(w.pid, w.start, ME, "/opt/tool/bin/node", None)));
        let not_opened: Result<&Fake, SysError> = Err(SysError::Unsupported);
        assert_eq!(end_on(not_opened, &w, ME, 77, true), Ended::Unsupported);
        let gone: Result<&Fake, SysError> = Err(SysError::Gone);
        assert_eq!(end_on(gone, &w, ME, 77, true), Ended::Gone);
        let unread = fake(Err(SysError::Unknown));
        assert_eq!(run(&unread, true), Ended::Failed);
        assert!(f.sent.borrow().is_empty() && unread.sent.borrow().is_empty());
    }

    /// pid 0 and 1 (a group, init) and this process are never ended.
    #[test]
    fn pid_0_1_and_this_process_are_never_ended() {
        for pid in [0, 1, 77] {
            let w = Want { pid, ..want() };
            let f = fake(Ok(seen(pid, w.start, ME, "/opt/tool/bin/node", None)));
            assert_eq!(end_on(Ok(&f), &w, ME, 77, true), Ended::Refused);
            assert!(f.sent.borrow().is_empty());
        }
        let w = want();
        let f = fake(Ok(seen(w.pid + 1, w.start, ME, "/opt/tool/bin/node", None)));
        assert_eq!(run(&f, true), Ended::Refused);
        assert!(f.sent.borrow().is_empty());
    }

    /// The uid is this account's only when real, effective and saved ids agree.
    #[test]
    fn an_owner_is_one_uid_or_mixed() {
        assert_eq!(uid_owner(&[501, 501, 501]), b"501".to_vec());
        assert_eq!(uid_owner(&[501, 0, 501]), b"mixed".to_vec());
        assert_eq!(uid_owner(&[]), b"mixed".to_vec());
    }

    /// Linux stat: fields are counted after the name's last `)`, whatever the name holds.
    #[test]
    fn linux_stat_fields_are_counted_after_the_name() {
        let mut tail: Vec<String> = (3..=25).map(|n| n.to_string()).collect();
        tail[0] = "S".into();
        tail[6 - 3] = "900".into();
        tail[7 - 3] = "34816".into();
        tail[22 - 3] = "123456".into();
        let line = format!("4242 (a) b (c)) {}", tail.join(" "));
        assert_eq!(stat_fields(&line), Some((900, 34816, 123456)));
        tail[7 - 3] = "0".into();
        let line = format!("4242 (x) {}", tail.join(" "));
        assert_eq!(stat_fields(&line), Some((900, 0, 123456)));
        assert_eq!(stat_fields("4242 (x) S 1 2"), None);
    }

    /// Linux status: the four uids of the `Uid:` line, nothing else.
    #[test]
    fn linux_status_gives_the_four_uids() {
        let s = "Name:\tnode\nUid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(status_uids(s), Some(vec![1000; 4]));
        assert_eq!(status_uids("Uid:\t1000\t0\n"), None);
        assert_eq!(status_uids("Name:\tx\n"), None);
    }
}
