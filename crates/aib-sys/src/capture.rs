//! SC1: the person picks a part of the screen with the system's own crosshair (macOS
//! `screencapture -i`, like Cmd+Shift+4) and aibd gets it as PNG bytes (5b560 12-08: the
//! 📸 button took the whole screen first; the person wants the crosshair first). The caller (aibd)
//! checks who asked, how often, and waits for the child on its own timer (ADR 0005); this
//! module only asks the permission, starts the program and reads its file back.
//!
//! Taking a picture never asks for the permission. Whether it is given is read in a fresh
//! process (`aib-capture preflight`, [`MODE_PREFLIGHT`]; 5b560 12-09, the owner's r7 test: ticked
//! in System Settings, 📸 still 403): `CGPreflightScreenCaptureAccess` keeps, inside one process,
//! the answer it had when that process started. The caller decides from that before
//! [`start_select`]. Asking is a separate call, `aib-capture ask` ([`MODE_ASK`]; 5b560 12-09, the
//! owner: 「按一下就自動跳出 Mac 設定」): `CGRequestScreenCaptureAccess` (the system's own window; it
//! also puts `aib-capture` in the Screen Recording list), then aibd opens the Screen Recording pane
//! by its fixed address ([`SCREEN_RECORDING_PANE`], [`open_pane`]). Only a person pressing the
//! page's 「打開螢幕錄製設定」 reaches it; the person ticks `aib-capture` there (a red line; AI
//! never clicks it).
//!
//! The file: `screencapture` writes `<dir>/<fresh name>` in the folder the caller names, which
//! must be aibd's own folder, mode 0700 ([`private_dir`] checks it): never /tmp, never the media
//! folder. The name is not created first: whether `screencapture` writes into a file already
//! there or puts a new one at the name is not documented, and Esc leaves no file at all
//! (5b560: 「Esc 取消 ⇒ 沒檔」). Read back with O_NOFOLLOW: a regular file of this user with one
//! link, starting with the PNG signature, at most [`MAX_BYTES`]; removed after. No file, or an
//! empty one ⇒ [`Taken::Cancelled`], not an error.
//!
//! Not verified without a person: the crosshair, Esc, and the exit code on Esc need someone at
//! the screen; aibd's tests use a fake (unverified_interactive).
//!
//! **Who holds the permission** (afb95 DESIGN-screen-perm-seat-inherit-fix r0, 5b560 VERIFY
//! 12-09: with aibd ticked, `osascript` in a seat read yes): macOS asks the process responsible
//! for a child, so every seat under a ticked aibd borrowed it. aibd no longer takes pictures
//! or asks the system itself: it starts [`CAPTURE_EXE`] (`aib-capture`, next to aibd)
//! disclaimed ([`crate::disclaim`], [`start_capture`]), and only that program is ticked. Its whole
//! life is [`capture_main`]: [`MODE_PREFLIGHT`] reads, [`MODE_ASK`] asks the system (its own
//! window; `aib-capture` lands in the list), [`MODE_SELECT`] runs the crosshair into one fresh
//! name in a 0700 folder. aibd's own read ([`start_preflight`], [`allowed`]) stays, to refuse
//! while aibd itself is ticked. No disclaim call ⇒ [`CaptureError::Unavailable`], never a plain
//! start.

use std::path::{Path, PathBuf};

/// The PNG file signature.
pub const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// A picture larger than this is refused.
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// What `/usr/sbin/screencapture` is given before the file name (18992 #972 L2): `-i` the
/// person picks (crosshair; Space for a window), `-x` no sound, `-t png`. Nothing that takes a
/// picture without the person: no `-R` / `-l` / `-D` / `-m` (a set area, window or screen),
/// `-T` (a delay), `-v` / `-V` (video), `-c` (the clipboard), nor one that opens it elsewhere.
pub const SCREENCAPTURE_ARGS: [&str; 4] = ["-i", "-x", "-t", "png"];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CaptureError {
    /// macOS: the person has not allowed aibd in System Settings → Screen Recording.
    #[error("screen recording is not allowed for aibd")]
    PermissionNeeded,
    /// No crosshair capture on this platform (Windows: the page uses getDisplayMedia).
    #[error("screen capture is not supported here")]
    Unsupported,
    /// The file at the name is not one this user's program wrote (a link, another owner,
    /// more links, not a PNG), or the folder is not aibd's own.
    #[error("the picture file is not ours: {0}")]
    NotOurs(&'static str),
    #[error("screen capture failed: {0}")]
    Failed(String),
    /// macOS: `aib-capture` cannot be started disclaimed (no system call, it refused, or the
    /// program is missing): nothing was started.
    #[error("aib-capture cannot be started on its own")]
    Unavailable,
}

/// What one capture gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    Png(Vec<u8>),
    /// The person pressed Esc (no file, or an empty one).
    Cancelled,
}

/// Width and height from a PNG's IHDR; `None` when `b` is not a PNG this reads.
pub fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || b[..8] != PNG_MAGIC || &b[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

/// Whether this process may take a picture (macOS: the permission as this process first read
/// it, so a permission given after it started is not seen; elsewhere: never). aibd asks a fresh
/// process first ([`start_preflight`]) and uses this only when that could not answer.
pub fn allowed() -> bool {
    imp::allowed()
}

/// The hidden argument aibd is re-run with to read the permission in a fresh process.
pub const PREFLIGHT_ARG: &str = "screen-preflight";
/// [`PREFLIGHT_ARG`]'s exit code: allowed.
pub const PREFLIGHT_YES: u8 = 0;
/// [`PREFLIGHT_ARG`]'s exit code: not allowed.
pub const PREFLIGHT_NO: u8 = 3;
/// [`PREFLIGHT_ARG`]'s exit code: no such permission on this platform.
pub const PREFLIGHT_NONE: u8 = 2;

/// The program that holds the Screen Recording permission, next to aibd.
pub const CAPTURE_EXE: &str = "aib-capture";
/// The name of the folder (in aibd's data) the crosshair writes into: `select` takes no other
/// (9ad07 #991 L2).
pub const CAPTURE_DIR: &str = "capture";
/// The names that folder has: [`CAPTURE_DIR`], or with the suffix aibd gives a new folder on
/// macOS so indexers keep out (aibd `folders::folder`: `capture.noindex`). 5b560 12-09 r9 on a
/// real Mac: `select` took only `capture`, so every 📸 there was refused (500 capture_failed).
pub const CAPTURE_DIR_NAMES: [&str; 2] = ["capture", "capture.noindex"];

/// Whether `dir` is named as aibd's capture folder ([`CAPTURE_DIR_NAMES`]).
pub fn capture_dir_named(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| {
        CAPTURE_DIR_NAMES
            .iter()
            .any(|c| n == std::ffi::OsStr::new(c))
    })
}
/// `aib-capture preflight`: [`PREFLIGHT_YES`] / [`PREFLIGHT_NO`] / [`PREFLIGHT_NONE`].
pub const MODE_PREFLIGHT: &str = "preflight";
/// `aib-capture ask`: the system's own window (once per program); the same codes.
pub const MODE_ASK: &str = "ask";
/// `aib-capture select <absolute path>`: the crosshair into that fresh name.
pub const MODE_SELECT: &str = "select";
/// [`capture_main`]: an argument it does not take.
pub const EXIT_USAGE: u8 = 64;
/// [`capture_main`]: the name or its folder is refused (not absolute, taken, not a 0700 folder).
pub const EXIT_REFUSED: u8 = 4;
/// [`capture_main`] select: the crosshair program did not end well (Esc may be this too).
pub const EXIT_FAILED: u8 = 1;
/// `aib-capture expect`: prints the aibd cdhash it was built for and exits 0,
/// or prints `none` and exits [`PREFLIGHT_NO`]. Read back by the swap sheet against the aibd it
/// puts in place (afb95 12-09).
pub const MODE_EXPECT: &str = "expect";
/// [`capture_main`] ask / select: the parent is not the aibd this was built for (or it cannot be
/// read): nothing asked, no crosshair.
pub const EXIT_NOT_AIBD: u8 = 5;

/// The build variable `aib-capture` reads its aibd's cdhash from (40 lowercase hex; afb95 12-09:
/// aibd is signed first, its cdhash read, then aib-capture built with it). Read in the
/// `aib-capture` crate, never here, so building it changes nothing in aibd. Without it, `ask` and
/// `select` are always refused.
pub const PARENT_CDHASH_VAR: &str = "AIB_CAPTURE_PARENT_CDHASH";

/// Whether `ppid` is the aibd `expect` names (afb95 12-09, SI6): a well-formed cdhash was built
/// in, the parent is not launchd (1: started by `open -a` / `launchctl`, not by aibd), and its
/// running code (validity checked) has exactly that cdhash. Anything unread ⇒ no.
pub fn parent_ok(
    expect: Option<&str>,
    ppid: u32,
    cdhash_of: impl FnOnce(u32) -> Option<String>,
) -> bool {
    let Some(want) = expect.filter(|w| {
        w.len() == 40
            && w.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }) else {
        return false;
    };
    if ppid <= 1 {
        return false;
    }
    let Some(got) = cdhash_of(ppid) else {
        return false;
    };
    same_bytes(got.as_bytes(), want.as_bytes())
}

/// Equal, in time that does not depend on where they differ.
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// All of `aib-capture` (its `main` passes its arguments, less the program name, and the
/// cdhash it was built with, [`PARENT_CDHASH_VAR`]). Reads no environment; the argument list is
/// the whole contract (module docs). `ask` and `select` only for that aibd ([`parent_ok`]).
pub fn capture_main(args: &[std::ffi::OsString], built_in: Option<&str>) -> u8 {
    capture_main_with(args, built_in, || {
        parent_ok(built_in, parent_pid(), imp::cdhash_of)
    })
}

#[cfg(unix)]
fn parent_pid() -> u32 {
    std::os::unix::process::parent_id()
}

#[cfg(not(unix))]
fn parent_pid() -> u32 {
    0
}

/// [`capture_main`] with the parent check given (tests).
pub fn capture_main_with(
    args: &[std::ffi::OsString],
    built_in: Option<&str>,
    parent: impl FnOnce() -> bool,
) -> u8 {
    let a: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    let needs_aibd = matches!(a.as_slice(), [m] if *m == MODE_ASK)
        || matches!(a.as_slice(), [m, _] if *m == MODE_SELECT);
    if needs_aibd && !parent() {
        return EXIT_NOT_AIBD;
    }
    match a.as_slice() {
        [m] if *m == MODE_PREFLIGHT => preflight_exit_code(),
        [m] if *m == MODE_EXPECT => {
            use std::io::Write;
            let said = built_in.unwrap_or("none");
            let _ = writeln!(std::io::stdout(), "{said}");
            if built_in.is_some() {
                0
            } else {
                PREFLIGHT_NO
            }
        }
        [m] if *m == MODE_ASK => {
            if !cfg!(target_os = "macos") {
                PREFLIGHT_NONE
            } else if imp::request_here() {
                PREFLIGHT_YES
            } else {
                PREFLIGHT_NO
            }
        }
        [m, path] if *m == MODE_SELECT => select_code(Path::new(path)),
        _ => EXIT_USAGE,
    }
}

/// `select`: refuse a name that is not absolute, not in a 0700 folder of this user, or taken;
/// else the crosshair, and its end as the exit code.
fn select_code(path: &Path) -> u8 {
    select_code_with(path, imp::select_here)
}

/// [`select_code`] with the crosshair given: tests pass a fake, so a check broken by a knife
/// never puts a real crosshair on the test machine's screen (it waited there for a click).
fn select_code_with(
    path: &Path,
    crosshair: impl FnOnce(&Path) -> Result<bool, CaptureError>,
) -> u8 {
    if !cfg!(target_os = "macos") {
        return PREFLIGHT_NONE;
    }
    if select_refused(path) {
        return EXIT_REFUSED;
    }
    match crosshair(path) {
        Ok(true) => 0,
        Ok(false) | Err(_) => EXIT_FAILED,
    }
}

/// Whether `select` refuses `path`: not absolute, a `..` in it (9ad07 #991 L2: `parent()` is
/// only the text), its folder not named as aibd's ([`capture_dir_named`]), not a 0700 folder of this user, or the
/// name taken.
fn select_refused(path: &Path) -> bool {
    use std::path::Component;
    let plain = path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
    let Some(dir) = path.parent().filter(|_| plain) else {
        return true;
    };
    if path.file_name().is_none() || !capture_dir_named(dir) {
        return true;
    }
    private_dir_exists(dir).is_err() || std::fs::symlink_metadata(path).is_ok()
}

/// [`private_dir`] without making it: `aib-capture` never creates folders.
#[cfg(unix)]
fn private_dir_exists(dir: &Path) -> Result<(), CaptureError> {
    if std::fs::symlink_metadata(dir).is_err() {
        return Err(CaptureError::NotOurs("no such folder"));
    }
    private_dir(dir)
}

#[cfg(not(unix))]
fn private_dir_exists(_dir: &Path) -> Result<(), CaptureError> {
    Err(CaptureError::Unsupported)
}

/// Start `aib-capture <args>` disclaimed (macOS; it answers for itself to the system, not for
/// aibd); the caller waits on its own timer. Elsewhere [`CaptureError::Unsupported`].
pub fn start_capture(exe: &Path, args: &[&std::ffi::OsStr]) -> Result<OpenChild, CaptureError> {
    imp::start_capture(exe, args)
}

/// In the fresh process started with [`PREFLIGHT_ARG`]: its exit code (reads only, shows no
/// window).
pub fn preflight_exit_code() -> u8 {
    if !cfg!(target_os = "macos") {
        return PREFLIGHT_NONE;
    }
    if imp::allowed() {
        PREFLIGHT_YES
    } else {
        PREFLIGHT_NO
    }
}

/// Start `exe` [`PREFLIGHT_ARG`] (aibd itself) with an empty environment and no input or
/// output; the caller waits for it on its own timer and reads [`PREFLIGHT_YES`] /
/// [`PREFLIGHT_NO`] from its exit code. Dropping it ends the child.
pub fn start_preflight(exe: &Path) -> Result<OpenChild, CaptureError> {
    std::process::Command::new(exe)
        .arg(PREFLIGHT_ARG)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(OpenChild::new)
        .map_err(|e| CaptureError::Failed(e.to_string()))
}

/// A fresh name in the caller's folder.
pub fn fresh_name() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("cap-{}-{n:x}.png", std::process::id())
}

/// Make `dir` (one level, mode 0700) when missing and check it is a plain folder of this
/// user that no one else may enter: a link, another owner or a group / other bit ⇒ NotOurs,
/// never repaired.
#[cfg(unix)]
pub fn private_dir(dir: &Path) -> Result<(), CaptureError> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(CaptureError::Failed(e.to_string())),
    }
    let m = std::fs::symlink_metadata(dir).map_err(|e| CaptureError::Failed(e.to_string()))?;
    // SAFETY: getuid has no arguments and cannot fail.
    let me = unsafe { libc::getuid() };
    if !m.is_dir() || m.uid() != me || m.permissions().mode() & 0o077 != 0 {
        return Err(CaptureError::NotOurs(
            "the capture folder is not aibd's own 0700 folder",
        ));
    }
    Ok(())
}

/// Read back what the program left at `path`: nothing ⇒ Cancelled; else not a link, a
/// regular file of this user with one link, a PNG, not too large. The file is removed after.
#[cfg(unix)]
pub fn read_back(path: &Path) -> Result<Taken, CaptureError> {
    let got = read_back_kept(path);
    if !matches!(got, Err(CaptureError::NotOurs(_))) {
        let _ = std::fs::remove_file(path);
    }
    got
}

#[cfg(unix)]
fn read_back_kept(path: &Path) -> Result<Taken, CaptureError> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let mut f = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Taken::Cancelled),
        Err(_) => return Err(CaptureError::NotOurs("not a plain file at aibd's name")),
    };
    let m = f
        .metadata()
        .map_err(|e| CaptureError::Failed(e.to_string()))?;
    // SAFETY: getuid has no arguments and cannot fail.
    let me = unsafe { libc::getuid() };
    if !m.is_file() || m.uid() != me || m.nlink() != 1 {
        return Err(CaptureError::NotOurs(
            "not a file this user's program wrote",
        ));
    }
    if m.len() == 0 {
        return Ok(Taken::Cancelled);
    }
    if m.len() > MAX_BYTES {
        return Err(CaptureError::Failed("the picture is too large".into()));
    }
    let mut b = Vec::new();
    f.by_ref()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut b)
        .map_err(|e| CaptureError::Failed(e.to_string()))?;
    if png_size(&b).is_none() {
        return Err(CaptureError::NotOurs("not a PNG"));
    }
    Ok(Taken::Png(b))
}

/// A started capture: the program's child and the name it writes. The caller waits for the
/// child on its own timer, then calls [`Started::finish`]; dropping it ends the child.
#[derive(Debug)]
pub struct Started {
    child: OpenChild,
    path: PathBuf,
}

impl Started {
    /// Like `Child::try_wait`, for the caller's timer.
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }

    /// After the child exited with `code` (`None`: by a signal): read the file back, then
    /// [`select_end`].
    #[cfg(unix)]
    pub fn finish(mut self, code: Option<i32>) -> Result<Taken, CaptureError> {
        // the child is gone (the caller saw it end): nothing left for Drop to end
        self.child.end();
        let got = read_back(&self.path);
        select_end(code, got)
    }
}

/// How `aib-capture select` ended (9ad07 #991 M1): its own refusals are never Esc —
/// [`EXIT_NOT_AIBD`] ⇒ [`CaptureError::Unavailable`] (this aibd is not the one it was built
/// for), [`EXIT_REFUSED`] / [`EXIT_USAGE`] ⇒ failed. Any other end that is not 0 with no file is
/// Esc (unverified which code Esc gives); with a file, failed.
pub fn select_end(
    code: Option<i32>,
    got: Result<Taken, CaptureError>,
) -> Result<Taken, CaptureError> {
    let is = |c: u8| code == Some(i32::from(c));
    if is(EXIT_NOT_AIBD) {
        return Err(CaptureError::Unavailable);
    }
    if is(EXIT_REFUSED) || is(EXIT_USAGE) {
        return Err(CaptureError::Failed("aib-capture refused the name".into()));
    }
    match got {
        Ok(Taken::Png(_)) if code != Some(0) => Err(CaptureError::Failed(
            "screencapture did not end well".into(),
        )),
        g => g,
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // ended first, so nothing writes the name after it is removed
        self.child.end();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A started helper (`aib-capture` disclaimed, the pane's `/usr/bin/open`, or
/// [`start_preflight`]'s fresh aibd): ended and reaped when dropped.
#[derive(Debug)]
pub struct OpenChild {
    inner: Inner,
}

#[derive(Debug)]
enum Inner {
    Std(std::process::Child),
    #[cfg(target_os = "macos")]
    Disclaimed(crate::disclaim::Disclaimed),
    Done,
}

impl OpenChild {
    /// A child the caller started itself (aibd's tests start /bin/sleep and /usr/bin/true).
    pub fn new(child: std::process::Child) -> Self {
        Self {
            inner: Inner::Std(child),
        }
    }

    /// Like `Child::try_wait`, for the caller's timer.
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        match &mut self.inner {
            Inner::Std(c) => c.try_wait(),
            #[cfg(target_os = "macos")]
            Inner::Disclaimed(c) => c.try_wait(),
            Inner::Done => Err(std::io::Error::other("already ended")),
        }
    }

    /// Its pid while it is not reaped.
    pub fn id(&self) -> Option<u32> {
        match &self.inner {
            Inner::Std(c) => Some(c.id()),
            #[cfg(target_os = "macos")]
            Inner::Disclaimed(c) => Some(c.id()),
            Inner::Done => None,
        }
    }

    /// End it now if it still runs (its group too, when disclaimed) and reap it.
    pub fn end(&mut self) {
        match std::mem::replace(&mut self.inner, Inner::Done) {
            Inner::Std(mut c) => {
                if matches!(c.try_wait(), Ok(None)) {
                    let _ = c.kill();
                }
                let _ = c.wait();
            }
            // its Drop kills the group and reaps
            #[cfg(target_os = "macos")]
            Inner::Disclaimed(c) => drop(c),
            Inner::Done => {}
        }
    }
}

impl Drop for OpenChild {
    fn drop(&mut self) {
        self.end();
    }
}

/// The Screen Recording pane of System Settings: a fixed address, nothing from outside in it.
pub const SCREEN_RECORDING_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// The person pressed 「打開螢幕錄製設定」: start opening [`SCREEN_RECORDING_PANE`] with the
/// system's `/usr/bin/open`. Asking the system is `aib-capture ask` ([`MODE_ASK`]), never aibd.
pub fn open_pane() -> Result<OpenChild, CaptureError> {
    imp::open_pane()
}

/// Start the crosshair: `aib-capture select` ([`start_capture`]) writing a fresh name in `dir`
/// (aibd's own 0700 folder, checked). The caller has decided the permission is given.
pub fn start_select(exe: &Path, dir: &Path) -> Result<Started, CaptureError> {
    #[cfg(unix)]
    private_dir(dir)?;
    let path = dir.join(fresh_name());
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(CaptureError::NotOurs("the fresh name is already taken"));
    }
    let child = start_capture(exe, &[std::ffi::OsStr::new(MODE_SELECT), path.as_os_str()])?;
    Ok(Started { child, path })
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{CaptureError, OpenChild, SCREENCAPTURE_ARGS};
    use std::path::Path;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
    }

    /// The system's own opener for the settings address; never looked up on PATH.
    const OPEN: &str = "/usr/bin/open";

    type CFRef = *const std::ffi::c_void;

    /// `CFDictionaryKeyCallBacks` / `CFDictionaryValueCallBacks`, only pointed at (declared as
    /// thermal_macos and presence_macos do, so the extern declarations agree).
    #[repr(C)]
    struct CallBacks {
        _p: [u8; 0],
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: CallBacks;
        static kCFTypeDictionaryValueCallBacks: CallBacks;
        fn CFNumberCreate(alloc: CFRef, kind: isize, value: *const std::ffi::c_void) -> CFRef;
        fn CFDictionaryCreate(
            alloc: CFRef,
            keys: *const CFRef,
            values: *const CFRef,
            n: isize,
            key_cb: *const CallBacks,
            value_cb: *const CallBacks,
        ) -> CFRef;
        fn CFDictionaryGetValue(d: CFRef, key: CFRef) -> CFRef;
        fn CFGetTypeID(x: CFRef) -> usize;
        fn CFDataGetTypeID() -> usize;
        fn CFDataGetLength(d: CFRef) -> isize;
        fn CFDataGetBytePtr(d: CFRef) -> *const u8;
        fn CFRelease(x: CFRef);
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecGuestAttributePid: CFRef;
        static kSecCodeInfoUnique: CFRef;
        fn SecCodeCopyGuestWithAttributes(
            host: CFRef,
            attrs: CFRef,
            flags: u32,
            guest: *mut CFRef,
        ) -> i32;
        fn SecCodeCheckValidity(code: CFRef, flags: u32, requirement: CFRef) -> i32;
        fn SecCodeCopySigningInformation(code: CFRef, flags: u32, info: *mut CFRef) -> i32;
    }

    /// kCFNumberSInt32Type
    const CF_SINT32: isize = 3;
    /// kSecCSSigningInformation
    const SIGNING_INFORMATION: u32 = 1 << 1;

    /// Released when dropped (a +1 reference from a Create / Copy call; null is nothing).
    struct Owned(CFRef);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a +1 reference this code got from a Create / Copy call.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    /// The cdhash (40 lowercase hex) of the running process `pid`, after the system checked that
    /// its code is still valid; `None` when anything cannot be read.
    pub fn cdhash_of(pid: u32) -> Option<String> {
        let pid = i32::try_from(pid).ok()?;
        // SAFETY: `pid` is a live i32 for the length of the call.
        let num =
            Owned(unsafe { CFNumberCreate(std::ptr::null(), CF_SINT32, (&raw const pid).cast()) });
        if num.0.is_null() {
            return None;
        }
        // SAFETY: an exported CFStringRef constant of Security.framework.
        let key = unsafe { kSecGuestAttributePid };
        let keys = [key];
        let values = [num.0];
        // SAFETY: one key and one value, both CF objects; the system's CFType callbacks.
        let attrs = Owned(unsafe {
            CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        });
        if attrs.0.is_null() {
            return None;
        }
        let mut code: CFRef = std::ptr::null();
        // SAFETY: a null host (the system), a valid dictionary, an out pointer.
        let rc = unsafe { SecCodeCopyGuestWithAttributes(std::ptr::null(), attrs.0, 0, &mut code) };
        let code = Owned(code);
        if rc != 0 || code.0.is_null() {
            return None;
        }
        // SAFETY: a code object from the call above; no requirement.
        if unsafe { SecCodeCheckValidity(code.0, 0, std::ptr::null()) } != 0 {
            return None;
        }
        let mut info: CFRef = std::ptr::null();
        // SAFETY: a valid code object and an out pointer.
        let rc = unsafe { SecCodeCopySigningInformation(code.0, SIGNING_INFORMATION, &mut info) };
        let info = Owned(info);
        if rc != 0 || info.0.is_null() {
            return None;
        }
        // SAFETY: an exported CFStringRef constant of Security.framework.
        let unique_key = unsafe { kSecCodeInfoUnique };
        // SAFETY: a valid dictionary and key; the value is not owned (get rule).
        let unique = unsafe { CFDictionaryGetValue(info.0, unique_key) };
        if unique.is_null() {
            return None;
        }
        // SAFETY: a valid CF object.
        let kind = unsafe { CFGetTypeID(unique) };
        // SAFETY: no arguments.
        let data_kind = unsafe { CFDataGetTypeID() };
        if kind != data_kind {
            return None;
        }
        // SAFETY: a valid CFData.
        let n = usize::try_from(unsafe { CFDataGetLength(unique) }).ok()?;
        // SAFETY: a valid CFData.
        let p = unsafe { CFDataGetBytePtr(unique) };
        if p.is_null() || n == 0 {
            return None;
        }
        // SAFETY: `n` bytes at `p`, owned by `info`, which lives past this read.
        let bytes = unsafe { std::slice::from_raw_parts(p, n) };
        let mut hex = String::with_capacity(n * 2);
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(hex, "{b:02x}");
        }
        Some(hex)
    }

    /// `aib-capture ask` only (`capture_main`).
    pub fn request_here() -> bool {
        // SAFETY: a documented CoreGraphics call with no arguments; it shows the system's own
        // window (once per program) and puts this program in the Screen Recording list. Never in
        // this crate's tests (5b560 12-09: no test waits on a system window for a click).
        !cfg!(test) && unsafe { CGRequestScreenCaptureAccess() }
    }

    pub fn open_pane() -> Result<OpenChild, CaptureError> {
        let mut open = std::process::Command::new(OPEN);
        open.arg(super::SCREEN_RECORDING_PANE).env_clear();
        if let Some(home) = std::env::var_os("HOME") {
            open.env("HOME", home);
        }
        open.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(OpenChild::new)
            .map_err(|e| CaptureError::Failed(e.to_string()))
    }

    /// The system's own screenshot program; never looked up on PATH.
    const SCREENCAPTURE: &str = "/usr/sbin/screencapture";

    pub fn allowed() -> bool {
        // SAFETY: a documented CoreGraphics call with no arguments; it only reads the
        // permission state and shows no window.
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    /// `aib-capture select` only (`capture_main`): the crosshair into `path`, waited for here
    /// (aibd kills this program's group at its own limit). `Ok(true)`: it ended well.
    pub fn select_here(path: &Path) -> Result<bool, CaptureError> {
        // never in this crate's tests (5b560 12-09: a knife that broke a check left a real
        // crosshair waiting for a click on the test machine): refused at once instead
        if cfg!(test) {
            return Err(CaptureError::Failed("no real crosshair in tests".into()));
        }
        // -i: the crosshair (Space switches to a window); -x: no sound; -t png
        std::process::Command::new(SCREENCAPTURE)
            .args(SCREENCAPTURE_ARGS)
            .arg(path)
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|st| st.success())
            .map_err(|e| CaptureError::Failed(e.to_string()))
    }

    pub fn start_capture(exe: &Path, args: &[&std::ffi::OsStr]) -> Result<OpenChild, CaptureError> {
        start_capture_with(exe, args, crate::disclaim::find_set_disclaim())
    }

    pub fn start_capture_with(
        exe: &Path,
        args: &[&std::ffi::OsStr],
        set: Option<crate::disclaim::SetDisclaim>,
    ) -> Result<OpenChild, CaptureError> {
        use crate::disclaim::{spawn, DisclaimError};
        match spawn(exe, args, None, set) {
            Ok(c) => Ok(OpenChild {
                inner: super::Inner::Disclaimed(c),
            }),
            Err(DisclaimError::Unavailable) => Err(CaptureError::Unavailable),
            Err(DisclaimError::Failed(e)) => Err(CaptureError::Failed(e)),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{CaptureError, OpenChild};
    use std::path::Path;

    pub fn allowed() -> bool {
        false
    }

    pub fn request_here() -> bool {
        false
    }

    pub fn cdhash_of(_pid: u32) -> Option<String> {
        None
    }

    pub fn open_pane() -> Result<OpenChild, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    pub fn select_here(_path: &Path) -> Result<bool, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    pub fn start_capture(
        _exe: &Path,
        _args: &[&std::ffi::OsStr],
    ) -> Result<OpenChild, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aibsys-cap-{tag}-{}", fresh_name()));
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        d
    }

    fn png() -> Vec<u8> {
        let mut b = PNG_MAGIC.to_vec();
        b.extend_from_slice(&[0, 0, 0, 13]);
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&3u32.to_be_bytes());
        b.extend_from_slice(&2u32.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn no_file_or_an_empty_one_is_cancelled_and_a_png_is_read_once() {
        let d = tmp("rb");
        let p = d.join("a.png");
        assert_eq!(read_back(&p), Ok(Taken::Cancelled));
        std::fs::write(&p, b"").unwrap();
        assert_eq!(read_back(&p), Ok(Taken::Cancelled));
        assert!(std::fs::symlink_metadata(&p).is_err(), "reason: empty_left");
        std::fs::write(&p, png()).unwrap();
        assert_eq!(read_back(&p), Ok(Taken::Png(png())));
        assert!(
            std::fs::symlink_metadata(&p).is_err(),
            "reason: picture_left"
        );
        std::fs::write(&p, b"GIF89a not a png at all, long enough").unwrap();
        assert!(matches!(read_back(&p), Err(CaptureError::NotOurs(_))));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_link_or_a_second_name_at_the_capture_name_is_not_ours_and_left() {
        let d = tmp("ln");
        let target = d.join("t.png");
        std::fs::write(&target, png()).unwrap();
        let p = d.join("a.png");
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert!(matches!(read_back(&p), Err(CaptureError::NotOurs(_))));
        assert!(
            std::fs::symlink_metadata(&p).is_ok(),
            "reason: link_removed"
        );
        std::fs::remove_file(&p).unwrap();
        std::fs::hard_link(&target, &p).unwrap();
        assert!(matches!(read_back(&p), Err(CaptureError::NotOurs(_))));
        std::fs::remove_file(&target).unwrap();
        // one link again: read
        assert_eq!(read_back(&p), Ok(Taken::Png(png())));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_capture_folder_is_aibds_own_0700_folder_never_repaired() {
        let d = tmp("pd");
        let mine = d.join("cap");
        assert_eq!(private_dir(&mine), Ok(()));
        assert_eq!(private_dir(&mine), Ok(()));
        std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o750)).unwrap();
        assert!(matches!(private_dir(&mine), Err(CaptureError::NotOurs(_))));
        assert_eq!(
            std::fs::symlink_metadata(&mine)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o750,
            "reason: repaired"
        );
        let link = d.join("caplink");
        std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&mine, &link).unwrap();
        assert!(matches!(private_dir(&link), Err(CaptureError::NotOurs(_))));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 18992 #972 L2: the person always picks; no argument takes a picture without them.
    #[test]
    fn the_crosshair_is_always_asked_and_nothing_skips_it() {
        assert!(SCREENCAPTURE_ARGS.contains(&"-i"), "reason: no_crosshair");
        for a in SCREENCAPTURE_ARGS {
            assert!(
                ["-i", "-x", "-t", "png"].contains(&a),
                "reason: argument_not_known {a}"
            );
        }
        for skip in [
            "-R", "-l", "-D", "-m", "-T", "-v", "-V", "-c", "-b", "-C", "-p", "-M", "-P", "-I",
            "-B", "-u", "-U", "-g", "-G",
        ] {
            assert!(
                !SCREENCAPTURE_ARGS.contains(&skip),
                "reason: skips_the_person {skip}"
            );
        }
    }

    #[test]
    fn png_size_reads_ihdr_only() {
        assert_eq!(png_size(&png()), Some((3, 2)));
        let mut b = png();
        b[12] = b'X';
        assert_eq!(png_size(&b), None);
        assert_eq!(png_size(&PNG_MAGIC), None);
    }

    /// The system's request is made in one place: `aib-capture ask` (afb95 H: aibd never asks,
    /// or aibd would land in the list). Taking a picture only reads the permission.
    #[test]
    fn only_asking_for_the_settings_calls_the_system_request() {
        let me = include_str!("capture.rs");
        // every call, in any form (`x || CGRequest…()` too), less the one extern declaration
        let call = ["CGRequest", "ScreenCaptureAccess()"].concat();
        let declared = format!("fn {call}");
        let calls: Vec<usize> = me
            .match_indices(&call)
            .map(|(i, _)| i)
            .filter(|i| !me[..*i].ends_with("fn "))
            .collect();
        assert_eq!(me.matches(&declared).count(), 1, "reason: declared_once");
        assert_eq!(calls.len(), 1, "reason: request_called_elsewhere");
        let at = calls[0];
        let f = me
            .find("    pub fn request_here() -> bool {\n        // SAFETY")
            .unwrap();
        let end = me[f + 1..]
            .find("\n    pub fn ")
            .map_or(me.len(), |i| f + 1 + i);
        assert!(at > f && at < end, "reason: request_outside_the_press");
        assert_eq!(
            SCREEN_RECORDING_PANE,
            [
                "x-apple.systempreferences:",
                "com.apple.preference.security?Privacy_ScreenCapture"
            ]
            .concat(),
            "reason: pane_address"
        );
    }

    /// `aib-capture` takes its three modes and nothing else; `select` only an absolute fresh
    /// name in an existing 0700 folder of this user (it never makes one).
    #[test]
    fn aib_capture_takes_three_modes_and_a_fresh_name_only() {
        let os = |v: &[&str]| -> Vec<std::ffi::OsString> { v.iter().map(Into::into).collect() };
        for bad in [
            vec![],
            vec!["preflight", "x"],
            vec!["ask", "x"],
            vec!["select"],
            vec!["select", "/a", "/b"],
            vec!["shoot"],
            vec!["-i"],
        ] {
            assert_eq!(
                capture_main(&os(&bad), None),
                EXIT_USAGE,
                "reason: usage {bad:?}"
            );
        }
        if !cfg!(target_os = "macos") {
            return;
        }
        let base = tmp("sel");
        let d = base.join(CAPTURE_DIR);
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        let taken = d.join("taken.png");
        std::fs::write(&taken, b"x").unwrap();
        let missing = base.join("no").join(CAPTURE_DIR).join("a.png");
        let open = base.join("open").join(CAPTURE_DIR);
        std::fs::create_dir_all(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        let other = base.join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o700)).unwrap();
        let alike = base.join("alike").join("capture.other");
        std::fs::create_dir_all(&alike).unwrap();
        std::fs::set_permissions(&alike, std::fs::Permissions::from_mode(0o700)).unwrap();
        // 9ad07 #991 L2: `capture/../capture` is the same 0700 folder, refused for the `..` alone
        let up = d.join("..").join(CAPTURE_DIR).join("a.png");
        for (path, why) in [
            ("rel.png".to_owned(), "relative"),
            (taken.display().to_string(), "taken"),
            (missing.display().to_string(), "folder_made"),
            (open.join("a.png").display().to_string(), "open_folder"),
            (
                other.join("a.png").display().to_string(),
                "not_the_capture_folder",
            ),
            (up.display().to_string(), "dot_dot"),
            (alike.join("a.png").display().to_string(), "capture_alike"),
        ] {
            // a fake crosshair: a broken check must not put a real one on the screen
            let mut shown = false;
            let code = select_code_with(Path::new(&path), |_| {
                shown = true;
                Ok(true)
            });
            assert!(code == EXIT_REFUSED && !shown, "reason: select_{why}");
        }
        // the other side: a fresh name in the capture folder reaches the crosshair (a fake)
        let mut shown = 0;
        let code = select_code_with(&d.join("a.png"), |_| {
            shown += 1;
            Ok(true)
        });
        assert!(code == 0 && shown == 1, "reason: fresh_name_refused");
        // aibd's folder on macOS is `capture.noindex` (5b560 r9 real Mac): reached as well
        let nx = base.join("nx").join("capture.noindex");
        std::fs::create_dir_all(&nx).unwrap();
        std::fs::set_permissions(&nx, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut shown = 0;
        let code = select_code_with(&nx.join("a.png"), |_| {
            shown += 1;
            Ok(true)
        });
        assert!(code == 0 && shown == 1, "reason: noindex_folder_refused");
        assert!(!base.join("no").exists(), "reason: folder_made");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 5b560 12-09: in tests neither the system's window nor the crosshair can come up and wait
    /// for a click (refused at once).
    #[cfg(target_os = "macos")]
    #[test]
    fn no_test_waits_on_a_system_window() {
        let d = tmp("nowin");
        assert!(
            matches!(
                imp::select_here(&d.join("a.png")),
                Err(CaptureError::Failed(_))
            ),
            "reason: real_crosshair_in_test"
        );
        assert!(!imp::request_here(), "reason: real_request_in_test");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 9ad07 #991 M1: aib-capture refusing this aibd is unavailable, its other refusals failed,
    /// never Esc; any other end with no file is Esc, a file after a bad end is failed.
    #[test]
    fn a_refusal_by_aib_capture_is_never_read_as_esc() {
        let esc = || Ok(Taken::Cancelled);
        assert!(
            matches!(
                select_end(Some(i32::from(EXIT_NOT_AIBD)), esc()),
                Err(CaptureError::Unavailable)
            ),
            "reason: not_aibd_as_esc"
        );
        for c in [EXIT_REFUSED, EXIT_USAGE] {
            assert!(
                matches!(
                    select_end(Some(i32::from(c)), esc()),
                    Err(CaptureError::Failed(_))
                ),
                "reason: refused_as_esc {c}"
            );
        }
        assert!(
            matches!(
                select_end(Some(i32::from(EXIT_FAILED)), esc()),
                Ok(Taken::Cancelled)
            ),
            "reason: esc_lost"
        );
        assert!(
            matches!(select_end(None, esc()), Ok(Taken::Cancelled)),
            "reason: esc_lost_signal"
        );
        assert!(
            matches!(
                select_end(Some(0), Ok(Taken::Png(png()))),
                Ok(Taken::Png(_))
            ),
            "reason: picture_lost"
        );
        assert!(
            matches!(
                select_end(Some(i32::from(EXIT_FAILED)), Ok(Taken::Png(png()))),
                Err(CaptureError::Failed(_))
            ),
            "reason: bad_end_kept"
        );
    }

    /// afb95 SI1: every `aib-capture` start answers for itself (not for aibd).
    #[cfg(target_os = "macos")]
    #[test]
    fn aib_capture_is_started_answering_for_itself() {
        crate::disclaim::assert_measurable_here();
        let c = start_capture(Path::new("/bin/sleep"), &[std::ffi::OsStr::new("30")])
            .expect("reason: not_started_answering_for_itself");
        let pid = c.id().unwrap();
        assert_eq!(
            crate::disclaim::responsible_for(pid),
            Some(pid),
            "reason: not_disclaimed"
        );
    }

    /// afb95 SI6: `select` only for the aibd it was built for; checked before anything else
    /// (here a relative name, refused later, shows the order). `preflight` / `expect` need no
    /// parent. `ask` is checked the same way (`needs_aibd`), but never run here: it would show
    /// the system's window.
    #[test]
    fn select_is_refused_unless_the_parent_is_the_aibd_built_in() {
        let os = |v: &[&str]| -> Vec<std::ffi::OsString> { v.iter().map(Into::into).collect() };
        let mut asked = 0;
        assert_eq!(
            capture_main_with(&os(&["select", "rel.png"]), None, || {
                asked += 1;
                false
            }),
            EXIT_NOT_AIBD,
            "reason: select_without_aibd"
        );
        assert_eq!(asked, 1, "reason: parent_not_asked");
        if cfg!(target_os = "macos") {
            assert_eq!(
                capture_main_with(&os(&["select", "rel.png"]), None, || true),
                EXIT_REFUSED,
                "reason: aibd_refused"
            );
        }
        let no_parent = || -> bool { panic!("reason: parent_asked_for_a_read") };
        let pre = capture_main_with(&os(&["preflight"]), None, no_parent);
        assert!(
            [PREFLIGHT_YES, PREFLIGHT_NO, PREFLIGHT_NONE].contains(&pre),
            "reason: preflight_code {pre}"
        );
        let h = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(capture_main_with(&os(&["expect"]), Some(h), no_parent), 0);
        assert_eq!(
            capture_main_with(&os(&["expect"]), None, no_parent),
            PREFLIGHT_NO,
            "reason: expect_without_a_build_cdhash"
        );
    }

    /// The parent check: a well-formed cdhash built in, not launchd, and exactly that cdhash.
    #[test]
    fn the_parent_must_be_the_aibd_built_in() {
        let h = "0123456789abcdef0123456789abcdef01234567";
        let same = |_: u32| Some(h.to_owned());
        assert!(parent_ok(Some(h), 4242, same), "reason: aibd_refused");
        assert!(
            !parent_ok(None, 4242, same),
            "reason: no_cdhash_built_in_let_through"
        );
        let up = h.to_uppercase();
        assert!(
            !parent_ok(Some(&up), 4242, |_| Some(up.clone())),
            "reason: malformed_built_in_let_through"
        );
        let short = &h[..39];
        assert!(
            !parent_ok(Some(short), 4242, |_| Some(short.to_owned())),
            "reason: short_let_through"
        );
        assert!(
            !parent_ok(Some(h), 1, same),
            "reason: launchd_parent_let_through"
        );
        assert!(
            !parent_ok(Some(h), 0, same),
            "reason: no_parent_let_through"
        );
        assert!(
            !parent_ok(Some(h), 4242, |_| None),
            "reason: unread_parent_let_through"
        );
        let other = "f123456789abcdef0123456789abcdef01234567";
        assert!(
            !parent_ok(Some(h), 4242, |_| Some(other.to_owned())),
            "reason: other_parent_let_through"
        );
        assert!(
            !parent_ok(Some(h), 4242, |_| Some(format!("{h}00"))),
            "reason: longer_parent_let_through"
        );
    }

    /// This test process's own parent: the cdhash is read as 40 hex, or not at all.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_running_parents_cdhash_reads_as_40_hex_or_none() {
        if let Some(h) = imp::cdhash_of(std::os::unix::process::parent_id()) {
            assert_eq!(h.len(), 40, "reason: cdhash_length {h}");
            assert!(
                h.bytes().all(|b| b.is_ascii_hexdigit()),
                "reason: cdhash_hex {h}"
            );
        }
        assert_eq!(imp::cdhash_of(u32::MAX), None, "reason: no_such_pid_read");
    }
}
