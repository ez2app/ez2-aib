//! `aib-start.exe`, the no-window starter on Windows (Andy 12-03 14:5x「先解決不要再開任何的
//! 終端機 也可以用」; PLAN-win-no-console-08de5-1203 r1; ebab8 15:06 option 乙; 3e53b
//! REVIEW-win-nowindow-security L1–L3, 15:05 points 1–4).
//!
//! It has no console of its own (`windows_subsystem = "windows"` in `main.rs`) and does one of
//! two fixed things:
//! - `--signin` (the Run value at sign-in): start the installed aibd.exe, no window;
//! - nothing (the AIB shortcut): run the installed `aibd.exe ctl web`, no window. That starts
//!   aibd first when it is down and opens the page; the pairing code rides in the address and
//!   Windows Hello asks the owner in its own window, so nothing needs a console.
//!
//! What it starts is `<local app data>\AIB\aibd.exe`, the local app data folder asked of the OS
//! (never the environment, never this program's own path), and only when no layer of it is a
//! link. Nothing of the caller's is passed on: any other argument starts nothing. It asks for
//! no rights the caller does not have. A second aibd is refused by aibd itself (rc 3, in its
//! log), not here.
//!
//! aibd is started with [`FLAGS`]: CREATE_NO_WINDOW gives it a console nobody sees, which every
//! child of aibd shares (a seat is stopped with CTRL_BREAK to its group, which needs that shared
//! console), so no child opens a window either. What happened goes to `<data>\aibd.log` as one
//! JSON line, since nobody sees a window; `aibd ctl web`'s error output is appended there too
//! (its normal output, which holds the pairing code, is not kept).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The icon the build puts in the program (build.rs reads the same file).
pub mod icon_res;

/// The starter's file name, beside aibd.exe.
pub const NAME: &str = "aib-start.exe";
/// The Run value's argument.
pub const SIGNIN: &str = "--signin";
/// The install folder's name under local app data (aibd's `winsetup::DIR_NAME`).
pub const DIR: &str = "AIB";
/// aibd's file name there (aibd's `winsetup::EXE_NAME`).
pub const EXE: &str = "aibd.exe";
/// aibd's log in its data folder (aibd's `logfile::NAME`).
pub const LOG: &str = "aibd.log";
/// CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: no window, and its own group (the same value as
/// the setup's start in aibd's ctl.rs). Never CREATE_NEW_CONSOLE (0x10, a window) or
/// DETACHED_PROCESS (0x08, no console for aibd's seats to share).
pub const FLAGS: u32 = 0x0800_0000 | 0x0000_0200;

/// What the starter was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The Run value at sign-in: aibd, no window.
    SignIn,
    /// The AIB shortcut: `aibd ctl web`, no window.
    Open,
}

impl Mode {
    /// The arguments given to aibd.exe: fixed, nothing of the caller's.
    pub fn aibd_args(self) -> &'static [&'static str] {
        match self {
            Mode::SignIn => &[],
            Mode::Open => &["ctl", "web", "--shortcut"],
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::SignIn => "signin",
            Mode::Open => "open",
        }
    }
}

/// The mode for the arguments after the program name: none ⇒ [`Mode::Open`], exactly
/// [`SIGNIN`] ⇒ [`Mode::SignIn`]; anything else starts nothing (the error names how many were
/// given, never what they were).
pub fn mode(args: &[OsString]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Open),
        [a] if a == SIGNIN => Ok(Mode::SignIn),
        _ => Err(format!(
            "aib-start takes {SIGNIN} or nothing ({} argument(s) given); nothing started",
            args.len()
        )),
    }
}

/// The aibd.exe to start: `<local>\AIB\aibd.exe`, when `local` (the OS's local app data
/// folder) is given and absolute, none of `<local>`, `<local>\AIB` and that aibd.exe is a link
/// (`is_link`, not followed), and aibd.exe is a file (`is_file`).
pub fn target(
    local: Option<&Path>,
    is_link: &dyn Fn(&Path) -> bool,
    is_file: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    let local = local
        .filter(|l| l.is_absolute())
        .ok_or("no_local_app_data: the OS gave no local app data folder; nothing started")?;
    let dir = local.join(DIR);
    let exe = dir.join(EXE);
    for p in [local, dir.as_path(), exe.as_path()] {
        if is_link(p) {
            return Err(format!(
                "link_on_the_way: {} is a link; nothing started",
                p.display()
            ));
        }
    }
    if !is_file(&exe) {
        return Err(format!(
            "no_aibd: {} is not there; install AIB again",
            exe.display()
        ));
    }
    Ok(exe)
}

/// aibd's data folder, as aibd finds it with nothing set (`platform::default_data_dir`:
/// `<roaming>\Ez2\AIB\data` when that is there and not the local one, else
/// `<local>\Ez2\AIB\data`). `None` when the OS gave no local folder.
pub fn data_dir(
    roaming: Option<&Path>,
    local: Option<&Path>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let under = |b: &Path| b.join("Ez2").join("AIB").join("data");
    let local = under(local?);
    match roaming.map(under) {
        Some(r) if r != local && exists(&r) => Some(r),
        _ => Some(local),
    }
}

/// `s` as a JSON string (quotes, backslash and control characters escaped).
pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// RFC 3339 UTC from Unix seconds (aibd's `install::rfc3339`, civil-from-days).
pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// One line for aibd's log: what the starter did (`outcome`: started / refused / failed).
pub fn record(mode: Option<Mode>, outcome: &str, detail: &str, secs: u64) -> String {
    let level = if outcome == "started" {
        "INFO"
    } else {
        "ERROR"
    };
    format!(
        "{{\"timestamp\":{},\"level\":\"{level}\",\"target\":\"aib_start\",\"fields\":{{\"message\":\"aib-start\",\"mode\":{},\"outcome\":{},\"detail\":{}}}}}",
        json_str(&rfc3339(secs)),
        json_str(mode.map(Mode::as_str).unwrap_or("-")),
        json_str(outcome),
        json_str(detail),
    )
}

/// The starter (Windows): see [`win::run`].
#[cfg(windows)]
pub fn run(args: &[OsString]) -> i32 {
    win::run(args)
}

/// Off Windows there is nothing to start this way.
#[cfg(not(windows))]
pub fn run(_: &[OsString]) -> i32 {
    eprintln!("{NAME} is for Windows only");
    2
}

#[cfg(windows)]
pub mod win {
    //! The Windows half: the two known folders, the link check, and the start itself.

    use super::{data_dir, mode, record, target, Mode, FLAGS, LOG};
    use std::ffi::{c_void, OsString};
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    #[repr(C)]
    pub struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    /// FOLDERID_LocalAppData {F1B32785-6FBA-4FCF-9D55-7B8E7F157091}
    pub const LOCAL_APP_DATA: Guid = Guid {
        d1: 0xF1B3_2785,
        d2: 0x6FBA,
        d3: 0x4FCF,
        d4: [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91],
    };
    /// FOLDERID_RoamingAppData {3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}
    pub const ROAMING_APP_DATA: Guid = Guid {
        d1: 0x3EB6_85DB,
        d2: 0x65F9,
        d3: 0x4CF6,
        d4: [0xA0, 0x3A, 0xE3, 0xEF, 0x65, 0x72, 0x9F, 0x3D],
    };

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            flags: u32,
            token: *mut c_void,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(pv: *mut c_void);
    }

    /// Longest folder path read (characters), against a string with no end.
    const MAX_PATH_CHARS: usize = 32_768;

    /// A known folder as the OS reports it (KF_FLAG_DEFAULT), or `None`.
    pub fn known(id: &Guid) -> Option<PathBuf> {
        let mut p: *mut u16 = std::ptr::null_mut();
        // SAFETY: `id` points at a GUID for the call's length; the token is null (this user);
        // `p` is written by the call with a CoTaskMemAlloc'd string, freed once below.
        let hr = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) };
        if p.is_null() {
            return None;
        }
        let mut wide = Vec::new();
        if hr >= 0 {
            for i in 0..MAX_PATH_CHARS {
                // SAFETY: `p` is the NUL-terminated string the call returned; `i` stops at its NUL
                // (or at MAX_PATH_CHARS), so the offset stays inside it.
                let at = unsafe { p.add(i) };
                // SAFETY: `at` is inside that string (above), aligned as the call's u16s are.
                let c = unsafe { *at };
                if c == 0 {
                    break;
                }
                wide.push(c);
            }
        }
        // SAFETY: `p` was allocated by the shell with CoTaskMemAlloc and is freed exactly once;
        // the documentation asks for it to be freed even when the call failed.
        unsafe { CoTaskMemFree(p.cast()) };
        (hr >= 0 && !wide.is_empty()).then(|| PathBuf::from(OsString::from_wide(&wide)))
    }

    /// A symbolic link, junction or other reparse point (not followed)?
    pub fn is_link(p: &Path) -> bool {
        // FILE_ATTRIBUTE_REPARSE_POINT
        std::fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 0x400 != 0)
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    /// aibd's log, to append to (`None`: no data folder yet, or not opened).
    fn log_file(data: Option<&Path>) -> Option<std::fs::File> {
        let d = data.filter(|d| d.is_dir())?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(d.join(LOG))
            .ok()
    }

    pub fn run(args: &[OsString]) -> i32 {
        let local = known(&LOCAL_APP_DATA);
        let data = data_dir(
            known(&ROAMING_APP_DATA).as_deref(),
            local.as_deref(),
            &|p| p.exists(),
        );
        let say = |m: Option<Mode>, outcome: &str, detail: &str| {
            if let Some(mut f) = log_file(data.as_deref()) {
                let _ = f.write_all(format!("{}\n", record(m, outcome, detail, now())).as_bytes());
            }
        };
        let m = match mode(args) {
            Ok(m) => m,
            Err(e) => {
                say(None, "refused", &e);
                return 2;
            }
        };
        let exe = match target(local.as_deref(), &is_link, &|p| p.is_file()) {
            Ok(e) => e,
            Err(e) => {
                say(Some(m), "refused", &e);
                return 2;
            }
        };
        // `aibd ctl web` says what went wrong on stderr: into aibd's log, since nobody sees its
        // window; its stdout (the pairing code) is not kept
        let err = match (m, log_file(data.as_deref())) {
            (Mode::Open, Some(f)) => Stdio::from(f),
            _ => Stdio::null(),
        };
        let started = Command::new(&exe)
            .args(m.aibd_args())
            .current_dir(exe.parent().unwrap_or(Path::new("\\")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(err)
            .creation_flags(FLAGS)
            .spawn();
        match started {
            Ok(c) => {
                let pid = c.id();
                if m == Mode::Open {
                    let result = aib_sys::winstop::allow_installed_foreground(pid);
                    let detail = match result {
                        Ok(granted) => format!("pid {pid}: {granted}"),
                        Err(error) => format!("pid {pid}: {error}"),
                    };
                    say(Some(m), "foreground", &detail);
                }
                say(Some(m), "started", &format!("pid {pid}"));
                0
            }
            Err(e) => {
                say(Some(m), "failed", &format!("start {}: {e}", exe.display()));
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_signin_or_nothing_is_taken_and_nothing_is_passed_on() {
        assert_eq!(mode(&os(&[])), Ok(Mode::Open), "reason: shortcut_opens");
        assert_eq!(
            mode(&os(&["--signin"])),
            Ok(Mode::SignIn),
            "reason: signin_starts"
        );
        for bad in [
            &["--signin", "x"][..],
            &["ctl", "web"],
            &["--SIGNIN"],
            &["C:\\evil.exe"],
            &[""],
        ] {
            let e = mode(&os(bad)).expect_err("refused");
            assert!(e.contains("nothing started"), "reason: refused_said {e}");
            assert!(
                !e.contains("evil") && !e.contains("ctl"),
                "reason: argument_not_echoed {e}"
            );
        }
        assert!(
            Mode::SignIn.aibd_args().is_empty(),
            "reason: server_no_args"
        );
        assert_eq!(
            Mode::Open.aibd_args(),
            ["ctl", "web", "--shortcut"],
            "reason: web_only"
        );
    }

    fn root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Users\u\AppData\Local")
        } else {
            PathBuf::from("/Users/u/AppData/Local")
        }
    }

    #[test]
    fn only_the_installed_aibd_is_started() {
        let local = root();
        let exe = local.join("AIB").join("aibd.exe");
        let no_link = |_: &Path| false;
        let there = |_: &Path| true;
        assert_eq!(
            target(Some(&local), &no_link, &there),
            Ok(exe.clone()),
            "reason: installed"
        );
        let e = target(None, &no_link, &there).unwrap_err();
        assert!(e.starts_with("no_local_app_data"), "reason: none {e}");
        let e = target(Some(Path::new("AppData")), &no_link, &there).unwrap_err();
        assert!(e.starts_with("no_local_app_data"), "reason: relative {e}");
        let e = target(Some(&local), &no_link, &|_: &Path| false).unwrap_err();
        assert!(e.starts_with("no_aibd"), "reason: missing {e}");
        for linked in [local.clone(), local.join("AIB"), exe.clone()] {
            let is_link = |p: &Path| p == linked;
            let e = target(Some(&local), &is_link, &there).unwrap_err();
            assert!(
                e.starts_with("link_on_the_way"),
                "reason: link {} {e}",
                linked.display()
            );
        }
    }

    #[test]
    fn the_flags_give_no_window_and_a_group_of_its_own_and_nothing_else() {
        assert_eq!(FLAGS & 0x0800_0000, 0x0800_0000, "reason: no_window");
        assert_eq!(FLAGS & 0x0000_0200, 0x0000_0200, "reason: own_group");
        assert_eq!(FLAGS & 0x18, 0, "reason: no_console_window_no_detach");
        assert_eq!(FLAGS, 0x0800_0200, "reason: exactly_these");
    }

    #[test]
    fn the_data_folder_is_aibds_own_choice() {
        let local = root();
        let roaming = local.parent().unwrap().join("Roaming");
        let want_local = local.join("Ez2").join("AIB").join("data");
        let want_roaming = roaming.join("Ez2").join("AIB").join("data");
        assert_eq!(
            data_dir(Some(&roaming), Some(&local), &|_| false),
            Some(want_local.clone()),
            "reason: new_install_local"
        );
        assert_eq!(
            data_dir(Some(&roaming), Some(&local), &|p| p == want_roaming),
            Some(want_roaming),
            "reason: older_roaming_kept"
        );
        assert_eq!(
            data_dir(None, Some(&local), &|_| true),
            Some(want_local),
            "reason: no_roaming"
        );
        assert_eq!(
            data_dir(Some(&roaming), None, &|_| true),
            None,
            "reason: no_local"
        );
    }

    #[test]
    fn the_record_is_one_json_line_with_what_was_said_escaped() {
        let l = record(Some(Mode::SignIn), "started", "pid 7", 0);
        assert_eq!(
            l,
            "{\"timestamp\":\"1970-01-01T00:00:00Z\",\"level\":\"INFO\",\"target\":\"aib_start\",\"fields\":{\"message\":\"aib-start\",\"mode\":\"signin\",\"outcome\":\"started\",\"detail\":\"pid 7\"}}",
            "reason: exact"
        );
        let r = record(None, "refused", "a\"b\\c\nd\u{1}", 1_796_000_000);
        assert!(!r.contains('\n'), "reason: one_line");
        assert!(
            r.contains("\"level\":\"ERROR\""),
            "reason: refused_is_error"
        );
        assert!(r.contains("\"mode\":\"-\""), "reason: no_mode");
        assert!(
            r.contains(r#""detail":"a\"b\\c\nd\u0001""#),
            "reason: escaped {r}"
        );
        assert!(
            r.contains("\"timestamp\":\"2026-11-30T"),
            "reason: stamp {r}"
        );
    }
}
