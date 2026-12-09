//! SC3 (afb95 DESIGN-screen-perm-seat-inherit-fix r0, 5b560 VERIFY-screen-perm-seat-inherit
//! 12-09): start a program that answers for itself to macOS privacy (TCC), not for aibd.
//!
//! macOS asks the "responsible" process whether a child may record the screen: a child of
//! aibd, and every program a seat runs under it, borrowed aibd's Screen Recording tick
//! (5b560 measured `osascript` in a seat say yes once AIB was ticked). Only `aib-capture` is
//! meant to hold that permission, so aibd starts it here with
//! `responsibility_spawnattrs_setdisclaim(attr, 1)` on a `posix_spawn` and nowhere else.
//!
//! The call is a **private SPI** (`spawn_private.h`, not in the public SDK), looked up with
//! `dlsym`. No symbol, or the call says no ⇒ [`DisclaimError::Unavailable`] and nothing is
//! started: never a plain spawn instead (a plain one would hand the seat-wide permission back).
//!
//! The child: its own process group (killed as a group when dropped), signals at their default
//! with none blocked, stdin / stdout / stderr on `/dev/null`, an optional fd 3 the caller
//! hands over, nothing else this process holds open (`POSIX_SPAWN_CLOEXEC_DEFAULT`), and an
//! empty environment. Every `unsafe` block is one FFI call or one pointer cast with its own
//! SAFETY note.

use std::ffi::{c_void, CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;

/// `int responsibility_spawnattrs_setdisclaim(posix_spawnattr_t *attrs, int disclaim)`.
pub type SetDisclaim =
    unsafe extern "C" fn(*mut libc::posix_spawnattr_t, libc::c_int) -> libc::c_int;

/// `pid_t responsibility_get_pid_responsible_for_pid(pid_t pid)`.
type ResponsibleFor = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;

const SET_DISCLAIM: &CStr = c"responsibility_spawnattrs_setdisclaim";
const RESPONSIBLE_FOR: &CStr = c"responsibility_get_pid_responsible_for_pid";
const DEV_NULL: &CStr = c"/dev/null";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DisclaimError {
    /// The private call is missing, or it refused: nothing was started.
    #[error("the system's disclaim call is not available")]
    Unavailable,
    #[error("start failed: {0}")]
    Failed(String),
}

fn sym(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: `RTLD_DEFAULT` searches the images already loaded; `name` is NUL-terminated.
    let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!p.is_null()).then_some(p)
}

/// The system's disclaim call, if this macOS has it.
pub fn find_set_disclaim() -> Option<SetDisclaim> {
    let p = sym(SET_DISCLAIM)?;
    // SAFETY: the signature of `responsibility_spawnattrs_setdisclaim` (spawn_private.h, as
    // Chromium's and LLDB's launchers declare it).
    Some(unsafe { std::mem::transmute::<*mut c_void, SetDisclaim>(p) })
}

/// The pid macOS holds responsible for `pid` (privacy prompts and permissions); `None` when the
/// call is missing or says no (it answers -1).
pub fn responsible_for(pid: u32) -> Option<u32> {
    let p = sym(RESPONSIBLE_FOR)?;
    // SAFETY: `pid_t responsibility_get_pid_responsible_for_pid(pid_t)` (responsibility.h).
    let f = unsafe { std::mem::transmute::<*mut c_void, ResponsibleFor>(p) };
    let pid = libc::pid_t::try_from(pid).ok()?;
    // SAFETY: a lookup by pid with no pointers.
    let r = unsafe { f(pid) };
    u32::try_from(r).ok().filter(|r| *r > 0)
}

/// A started program: ended with its group and reaped when dropped, unless it was already
/// reaped by [`Disclaimed::try_wait`].
#[derive(Debug)]
pub struct Disclaimed {
    pid: libc::pid_t,
    reaped: bool,
}

impl Disclaimed {
    pub fn id(&self) -> u32 {
        u32::try_from(self.pid).unwrap_or(0)
    }

    /// Like `Child::try_wait`: `Some` once it has exited (and is reaped).
    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        if self.reaped {
            return Err(std::io::Error::other("already reaped"));
        }
        let mut status: libc::c_int = 0;
        // SAFETY: our own unreaped child; `status` is a valid out pointer.
        let r = unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) };
        match r {
            0 => Ok(None),
            r if r == self.pid => {
                self.reaped = true;
                Ok(Some(ExitStatus::from_raw(status)))
            }
            _ => Err(std::io::Error::last_os_error()),
        }
    }

    /// Like `Child::wait`: blocks until it exits (the caller has its own limit, or knows it ends).
    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        if self.reaped {
            return Err(std::io::Error::other("already reaped"));
        }
        let mut status: libc::c_int = 0;
        // SAFETY: our own unreaped child; `status` is a valid out pointer.
        let r = unsafe { libc::waitpid(self.pid, &mut status, 0) };
        if r == self.pid {
            self.reaped = true;
            Ok(ExitStatus::from_raw(status))
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}

impl Drop for Disclaimed {
    fn drop(&mut self) {
        if self.reaped {
            return;
        }
        // its own group (POSIX_SPAWN_SETPGROUP 0): the unreaped leader keeps the group number
        // from being reused, so this reaches only what it started
        // SAFETY: a signal to our own unreaped child's group.
        let _ = unsafe { libc::killpg(self.pid, libc::SIGKILL) };
        let mut status: libc::c_int = 0;
        // SAFETY: our own unreaped child; it was just killed, so this returns.
        let _ = unsafe { libc::waitpid(self.pid, &mut status, 0) };
        self.reaped = true;
    }
}

struct Attr(libc::posix_spawnattr_t);

impl Drop for Attr {
    fn drop(&mut self) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: initialised by `posix_spawnattr_init` in `spawn` (not null).
        let _ = unsafe { libc::posix_spawnattr_destroy(&mut self.0) };
    }
}

struct Actions(libc::posix_spawn_file_actions_t);

impl Drop for Actions {
    fn drop(&mut self) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: initialised by `posix_spawn_file_actions_init` in `spawn` (not null).
        let _ = unsafe { libc::posix_spawn_file_actions_destroy(&mut self.0) };
    }
}

fn check(what: &str, rc: libc::c_int) -> Result<(), DisclaimError> {
    if rc == 0 {
        Ok(())
    } else {
        Err(DisclaimError::Failed(format!("{what} rc {rc}")))
    }
}

fn cstr(b: &[u8]) -> Result<CString, DisclaimError> {
    CString::new(b).map_err(|_| DisclaimError::Failed("a NUL in an argument".into()))
}

/// Start `exe args…` disclaimed (module docs). `set` is [`find_set_disclaim`]'s answer (a
/// test passes `None`); `fd3` is handed to the child as its fd 3.
pub fn spawn(
    exe: &Path,
    args: &[&std::ffi::OsStr],
    fd3: Option<std::os::fd::BorrowedFd<'_>>,
    set: Option<SetDisclaim>,
) -> Result<Disclaimed, DisclaimError> {
    use std::os::fd::AsRawFd;
    let Some(set) = set else {
        return Err(DisclaimError::Unavailable); // no call: nothing started
    };
    let path = cstr(exe.as_os_str().as_bytes())?;
    let mut argv_owned = vec![path.clone()];
    for a in args {
        argv_owned.push(cstr(a.as_bytes())?);
    }
    let mut argv: Vec<*mut libc::c_char> =
        argv_owned.iter().map(|c| c.as_ptr().cast_mut()).collect();
    argv.push(std::ptr::null_mut());
    let envp: Vec<*mut libc::c_char> = vec![std::ptr::null_mut()];

    let mut attr = Attr(std::ptr::null_mut());
    // SAFETY: `attr.0` is a valid place for the attribute object.
    check("attr init", unsafe {
        libc::posix_spawnattr_init(&mut attr.0)
    })?;
    let flags = libc::POSIX_SPAWN_SETPGROUP
        | libc::POSIX_SPAWN_SETSIGDEF
        | libc::POSIX_SPAWN_SETSIGMASK
        | libc::POSIX_SPAWN_CLOEXEC_DEFAULT;
    let flags =
        libc::c_short::try_from(flags).map_err(|_| DisclaimError::Failed("spawn flags".into()))?;
    // SAFETY: an initialised attribute object.
    check("setflags", unsafe {
        libc::posix_spawnattr_setflags(&mut attr.0, flags)
    })?;
    // SAFETY: an initialised attribute object; 0 = a new group led by the child.
    check("setpgroup", unsafe {
        libc::posix_spawnattr_setpgroup(&mut attr.0, 0)
    })?;
    // SAFETY: an all-zero sigset_t is a valid value to fill.
    let mut none: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: `none` is a valid sigset_t.
    let _ = unsafe { libc::sigemptyset(&mut none) };
    // SAFETY: an initialised attribute object and a valid set.
    check("setsigmask", unsafe {
        libc::posix_spawnattr_setsigmask(&mut attr.0, &none)
    })?;
    let mut defaults = none;
    for s in [libc::SIGPIPE, libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: `defaults` is a valid sigset_t and `s` a signal number.
        let _ = unsafe { libc::sigaddset(&mut defaults, s) };
    }
    // SAFETY: an initialised attribute object and a valid set.
    check("setsigdefault", unsafe {
        libc::posix_spawnattr_setsigdefault(&mut attr.0, &defaults)
    })?;
    // SAFETY: `set` is the system's disclaim call (or a test's), given the attribute object.
    if unsafe { set(&mut attr.0, 1) } != 0 {
        return Err(DisclaimError::Unavailable); // refused: nothing started
    }

    let mut acts = Actions(std::ptr::null_mut());
    // SAFETY: `acts.0` is a valid place for the file actions object.
    check("actions init", unsafe {
        libc::posix_spawn_file_actions_init(&mut acts.0)
    })?;
    for (fd, mode) in [
        (0, libc::O_RDONLY),
        (1, libc::O_WRONLY),
        (2, libc::O_WRONLY),
    ] {
        // SAFETY: an initialised actions object and a NUL-terminated path.
        check("addopen", unsafe {
            libc::posix_spawn_file_actions_addopen(&mut acts.0, fd, DEV_NULL.as_ptr(), mode, 0)
        })?;
    }
    if let Some(f) = fd3 {
        // dup2 onto itself is no action, and CLOEXEC_DEFAULT would then close it
        if f.as_raw_fd() == 3 {
            return Err(DisclaimError::Failed("fd 3 handed over as fd 3".into()));
        }
        // SAFETY: an initialised actions object; `f` is open for the length of this call.
        check("adddup2", unsafe {
            libc::posix_spawn_file_actions_adddup2(&mut acts.0, f.as_raw_fd(), 3)
        })?;
    }
    let mut pid: libc::pid_t = 0;
    // SAFETY: every pointer is valid and NUL-terminated for the length of the call; argv and
    // envp end with a null pointer.
    let rc = unsafe {
        libc::posix_spawn(
            &mut pid,
            path.as_ptr(),
            &acts.0,
            &attr.0,
            argv.as_ptr(),
            envp.as_ptr(),
        )
    };
    check("posix_spawn", rc)?;
    Ok(Disclaimed { pid, reaped: false })
}

/// Can this process tell a child that answers for itself from a plain one? Only while it does
/// not answer for itself. Once the session that started it is gone (a `nohup` run whose ssh
/// closed, now under launchd), macOS makes every process it starts answer for itself, a plain
/// one too: `responsibility_get_pid_responsible_for_pid` gives each its own pid (18992 measured
/// on both test Macs, 12-09). There a responsibility test proves nothing, so it says so, red on
/// its own reason, and never passes by default (5b560 12-09).
#[cfg(test)]
pub(crate) fn assert_measurable_here() {
    let me = std::process::id();
    let r = responsible_for(me);
    assert!(
        measurable(me, r),
        "reason: cannot_measure_here: this test process answers for itself ({r:?}); \
         started detached with its session gone; run it from a live ssh or GUI session"
    );
}

/// [`assert_measurable_here`]'s rule: some other process answers for this one.
#[cfg(test)]
fn measurable(me: u32, responsible: Option<u32>) -> bool {
    responsible.is_some_and(|r| r != me)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The rule that keeps a detached run from passing by default (5b560 12-09).
    #[test]
    fn a_process_that_answers_for_itself_cannot_measure() {
        assert!(!measurable(7, Some(7)), "reason: self_responsible_measured");
        assert!(!measurable(7, None), "reason: unknown_responsible_measured");
        assert!(measurable(7, Some(3)), "reason: session_child_not_measured");
        // both responsibility tests look first
        let call = ["assert_measurable", "_here();"].concat();
        let mine = include_str!("disclaim.rs");
        let fn_at = mine
            .find(
                &[
                    "fn a_disclaimed_child",
                    "_answers_for_itself_and_is_ended_when_dropped(",
                ]
                .concat(),
            )
            .unwrap();
        assert!(
            mine[fn_at..fn_at + 200].contains(&call),
            "reason: disclaim_test_unguarded"
        );
        let cap = include_str!("capture.rs");
        let fn_at = cap
            .find("fn aib_capture_is_started_answering_for_itself(")
            .unwrap();
        assert!(
            cap[fn_at..fn_at + 200].contains(&call),
            "reason: capture_test_unguarded"
        );
    }

    /// A missing call starts nothing (afb95 SI2: never a plain spawn instead).
    #[test]
    fn no_disclaim_call_starts_nothing() {
        let dir = std::env::temp_dir().join(format!(
            "aibsys-disclaim-{}-{}",
            std::process::id(),
            crate::capture::fresh_name()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let got = spawn(Path::new("/usr/bin/touch"), &[mark.as_os_str()], None, None);
        assert_eq!(
            got.err(),
            Some(DisclaimError::Unavailable),
            "reason: spawned_without_disclaim"
        );
        assert!(!mark.exists(), "reason: spawned_without_disclaim");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A refused disclaim starts nothing either.
    #[test]
    fn a_refused_disclaim_starts_nothing() {
        unsafe extern "C" fn refuse(
            _: *mut libc::posix_spawnattr_t,
            _: libc::c_int,
        ) -> libc::c_int {
            22
        }
        let dir = std::env::temp_dir().join(format!(
            "aibsys-disclaim-r-{}-{}",
            std::process::id(),
            crate::capture::fresh_name()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let got = spawn(
            Path::new("/usr/bin/touch"),
            &[mark.as_os_str()],
            None,
            Some(refuse as SetDisclaim),
        );
        assert_eq!(
            got.err(),
            Some(DisclaimError::Unavailable),
            "reason: spawned_after_a_refusal"
        );
        assert!(!mark.exists(), "reason: spawned_after_a_refusal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// afb95 SI1: the child answers for itself (macOS holds it, not this process, responsible),
    /// a plain child does not; it runs with an empty environment, its exit code is read, and one
    /// that never ends is killed with its group when dropped.
    #[test]
    fn a_disclaimed_child_answers_for_itself_and_is_ended_when_dropped() {
        assert_measurable_here();
        let set = find_set_disclaim().expect("reason: no_disclaim_on_this_mac");
        let c = spawn(
            Path::new("/bin/sleep"),
            &[std::ffi::OsStr::new("30")],
            None,
            Some(set),
        )
        .unwrap();
        assert_eq!(
            responsible_for(c.id()),
            Some(c.id()),
            "reason: not_disclaimed"
        );
        let mut plain = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        assert_ne!(
            responsible_for(plain.id()),
            Some(plain.id()),
            "reason: plain_child_answers_for_itself"
        );
        let _ = plain.kill();
        let _ = plain.wait();
        let pid = c.id().to_string();
        drop(c);
        let alive = std::process::Command::new("/bin/kill")
            .args(["-0", &pid])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "reason: left_running");
        let script = std::ffi::OsStr::new("[ -z \"$HOME\" ] && exit 5; exit 9");
        let mut c = spawn(
            Path::new("/bin/sh"),
            &[std::ffi::OsStr::new("-c"), script],
            None,
            Some(set),
        )
        .unwrap();
        assert_eq!(
            c.wait().unwrap().code(),
            Some(5),
            "reason: environment_not_empty"
        );
    }
}
