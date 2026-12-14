//! Platform Adapter (spec 7). Every `cfg(target_os)` / `cfg(unix|windows)` in
//! aibd lives under this module.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use lifecycle::{Lifecycle, Step};

pub mod check_tree;
#[cfg(target_os = "macos")]
pub mod fork_watch;
pub mod lifecycle;
#[cfg(target_os = "macos")]
pub mod macos_codesign;
#[cfg(target_os = "macos")]
pub mod macos_consent;
#[cfg(target_os = "macos")]
pub mod macos_launchd;
pub mod reaper;
pub mod sddl;
pub mod session;
#[cfg(unix)]
pub mod session_unix;
#[cfg(windows)]
pub mod session_windows;
pub mod tree;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as imp;
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
use windows as imp;

/// How exited children are kept (ADR 0008 rule 3 premise, 043dd #522 M1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChildReaping {
    /// Exited children stay zombies until we reap them (M5 can look).
    Keeps(&'static str),
    /// The kernel reaps them at once (`SIGCHLD` ignored / `SA_NOCLDWAIT`).
    AutoReaps(&'static str),
    /// Could not read it.
    Unreadable(String),
    /// Not a question on this platform (Windows keeps a HANDLE instead).
    Unsupported,
}

/// Read the `SIGCHLD` disposition (macOS); changes nothing.
pub fn child_reaping() -> ChildReaping {
    match <lifecycle::Current as Lifecycle>::child_reaping() {
        Step::Done(r) => r,
        Step::Unsupported { .. } | Step::NotApplicable { .. } => ChildReaping::Unsupported,
    }
}

/// At server start: an inherited ignored `SIGCHLD` is set back to default so
/// our children stay lookable until we reap them. Returns what it was when it
/// had to change it.
pub fn keep_child_zombies() -> Option<&'static str> {
    match <lifecycle::Current as Lifecycle>::keep_child_zombies() {
        Step::Done(was) => was,
        Step::Unsupported { .. } | Step::NotApplicable { .. } => None,
    }
}

/// The thermal sensors (R1): macOS reads T1 / T2; elsewhere both are
/// `Unsupported` and the guard is not set up (ADR 0005 §1 condition 4).
#[cfg(target_os = "macos")]
pub fn thermal_info() -> std::sync::Arc<dyn aib_sys::ThermalInfo> {
    std::sync::Arc::new(aib_sys::Macos)
}

/// See the macOS version: no thermal protection on this platform.
#[cfg(not(target_os = "macos"))]
pub fn thermal_info() -> std::sync::Arc<dyn aib_sys::ThermalInfo> {
    std::sync::Arc::new(aib_sys::NoThermal)
}

/// The platform's session starter (`session::SpawnFn`).
pub fn default_spawn() -> session::SpawnFn {
    match <lifecycle::Current as Lifecycle>::spawn() {
        Step::Done(f) => f,
        Step::Unsupported { .. } | Step::NotApplicable { .. } => unsupported_spawn,
    }
}

fn unsupported_spawn(
    _: &session::Spec,
    _: Option<std::sync::Arc<crate::lineage::Lineage>>,
) -> Result<Box<dyn session::Running>, session::SpawnFail> {
    Err(session::SpawnFail {
        tag: "unsupported_platform".into(),
        left_running: None,
    })
}

/// Stop the trees left by failed starts once more, all within `deadline`
/// (aibd is ending; bb7dc #544). Never an empty value for "could not look"
/// ([`lifecycle::Swept`]).
pub fn stop_leftovers(deadline: std::time::Instant) -> lifecycle::Swept {
    <lifecycle::Current as Lifecycle>::stop_leftovers(deadline)
}

/// Resolves when aibd should stop. What this platform does not hear is
/// logged once, here, so it is never silent.
pub async fn shutdown_signal() {
    let s = <lifecycle::Current as Lifecycle>::shutdown_signal();
    if !s.not_heard.is_empty() {
        tracing::warn!(
            platform = <lifecycle::Current as Lifecycle>::NAME,
            not_heard = ?s.not_heard,
            "shutdown: these events do not run the session shutdown (known limit)"
        );
    }
    s.wait.await;
}

/// The system's own curl and the null device to throw a body into (ez2_host F23 / F25): macOS
/// and Linux `/usr/bin/curl`; Windows the `curl.exe` in System32 (Windows 10 1803 and later ship
/// it; Schannel, measured on andywin 11-30). Never one found on PATH.
pub fn system_curl() -> (PathBuf, &'static str) {
    #[cfg(windows)]
    {
        let dir =
            aib_sys::sysdir::system_dir().unwrap_or_else(|| PathBuf::from("C:\\Windows\\System32"));
        (dir.join("curl.exe"), "NUL")
    }
    #[cfg(not(windows))]
    {
        (PathBuf::from("/usr/bin/curl"), "/dev/null")
    }
}

/// [`crate::consent_agent`] and [`crate::launch_agents`]: start looking after the owner-approval
/// agent and Ez2's other agents (macOS only). `data` is aibd's data folder.
pub fn consent_agent_start(data: &Path) {
    #[cfg(target_os = "macos")]
    macos_consent::start(data);
    #[cfg(not(target_os = "macos"))]
    let _ = data;
}

/// `aibd <tree>/src/cockpit/aib consent run-once` (macOS): become the 1.x approval runner.
/// Elsewhere there is no such agent (rc 5).
pub fn consent_runner(aib: &str) -> u8 {
    #[cfg(target_os = "macos")]
    return macos_consent::exec_runner(aib);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = aib;
        5
    }
}

/// OS default data dir: macOS `~/Library/Application Support/app.Ez2.AIB`; Windows
/// `%LOCALAPPDATA%\Ez2\AIB\data` for a new install, `%APPDATA%\Ez2\AIB\data` (roaming) only
/// when an older install already has it ([`pick_data_dir`]). Never the 1.x `~/.ez2-aib`.
pub fn default_data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("app", "Ez2", "AIB")
        .map(|p| pick_data_dir(p.data_dir(), p.data_local_dir()))
}

/// 5d33a L2 (PREREAD-shared-folder-noindex-a9136-1121): a roaming profile copies its folder to
/// the domain server, handoffs and receipts with it; a new install stays local, an older one
/// keeps the roaming folder it already has. On macOS both are the same folder.
pub fn pick_data_dir(roaming: &Path, local: &Path) -> PathBuf {
    if roaming != local && roaming.exists() {
        roaming.to_path_buf()
    } else {
        local.to_path_buf()
    }
}

/// aibd's own data directory (never the AIB 1.x state root) and its `run/`
/// subdirectory for files that only live while aibd runs (token, lock).
pub struct OsDirs(pub PathBuf);

impl OsDirs {
    pub fn data_dir(&self) -> PathBuf {
        self.0.clone()
    }
    pub fn run_dir(&self) -> PathBuf {
        self.0.join("run")
    }
}

/// The account folders a work seat's sandbox is read-denied under `home` on this platform: the
/// keys, AIB's own folder and what starts at sign-in (3e53b REVIEW-denyall L2: the OS choice
/// stays here, the seat code only takes the list).
pub fn account_deny_dirs(home: &Path) -> Vec<PathBuf> {
    let mut v = vec![home.join(".ssh"), home.join(".ez2-aib")];
    if cfg!(target_os = "macos") {
        v.push(home.join("Library").join("LaunchAgents"));
    } else if cfg!(windows) {
        v.push(
            [
                "AppData",
                "Roaming",
                "Microsoft",
                "Windows",
                "Start Menu",
                "Programs",
                "Startup",
            ]
            .iter()
            .fold(home.to_path_buf(), |p, n| p.join(n)),
        );
    } else {
        v.push(home.join(".config").join("systemd").join("user"));
        v.push(home.join(".config").join("autostart"));
    }
    v
}

/// Create a directory only the current user can enter, and verify it:
/// 0700 on Unix; on Windows a protected DACL with one entry for the current
/// user (CI-windows). Fails instead of continuing with a looser folder.
pub fn create_private_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)?;
    imp::restrict_dir(p)
}

/// Put `tmp` at `dst` so a power cut cannot leave half of it: flush `tmp`, rename, flush the
/// folder (Windows: MoveFileExW WRITE_THROUGH). DESIGN-durable-replace-c2f0b-1128. A failed
/// folder flush is only logged (the file is in place; 3e53b Q1).
pub fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    aib_sys::durable::replace(tmp, dst).map(|p| warn_dir_sync(dst, p))
}

/// [`replace_file`] for a file whose bytes did not change (a name change only).
pub fn rename_file(from: &Path, dst: &Path) -> std::io::Result<()> {
    aib_sys::durable::rename(from, dst).map(|p| warn_dir_sync(dst, p))
}

/// Flush `p`'s bytes to the disk (opened for writing: Windows refuses a read-only flush).
pub fn sync_file(p: &Path) -> std::io::Result<()> {
    aib_sys::durable::sync_file(p)
}

fn warn_dir_sync(dst: &Path, p: aib_sys::durable::Placed) {
    if let Some(e) = p.dir_sync {
        tracing::warn!(path = %dst.display(), error = %e, "folder flush after rename failed (the file is in place)");
    }
}

/// One [`write_private_file`] at a time: two of one path share its temp name. A seat restarted
/// while another of the same mode and card was opened took the other's temp file away, and the
/// open answered 500 or the restart was refused (001c4 12-11, chat_keep).
static PRIVATE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Write a file readable only by the current user, replacing any old one.
pub fn write_private_file(p: &Path, contents: &[u8]) -> std::io::Result<()> {
    let _one = PRIVATE_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = p.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    imp::private_file_options(&mut o);
    let mut f = o.open(&tmp)?;
    // Lock the (still empty) file down and check it before the secret goes in.
    if let Err(e) = imp::restrict_file(&tmp) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    f.write_all(contents)?;
    f.sync_all()?;
    drop(f);
    // the temp file keeps the owner-only ACL / mode it was given above (3e53b Q2)
    replace_file(&tmp, p)
}

/// The store's database file, owner only before SQLite writes anything to
/// it (session output is kept there, a63ab preview.3: 0600; the folder is
/// already [`create_private_dir`]). Created empty if missing (SQLite takes
/// an empty file as a new database), locked down and checked if it exists.
/// SQLite gives `-wal` / `-shm` the main file's permissions; they are
/// locked down too when present ([`restrict_db_sidecars`]).
pub fn private_db_file(p: &Path) -> std::io::Result<()> {
    if !p.exists() {
        let mut o = OpenOptions::new();
        o.write(true).create_new(true);
        imp::private_file_options(&mut o);
        match o.open(p) {
            Ok(f) => drop(f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    imp::restrict_file(p)
}

/// A new empty file for this user only, never over one that is there (`create_new`): the two
/// steps of [`private_db_file`] without its "already there, keep it". AI Dev Flow's database
/// builds its temporary file with it (FLOW 1.1 做法 r2 第 5 節: an empty file at the real
/// name would read as a damaged one).
/// [`new_private_file`] that hands back the file it made, open for writing: what goes in
/// goes into that very file, with no second open between (afb95 12-15 N2). Never follows a
/// link (unix: `O_NOFOLLOW`; `create_new` refuses whatever is already at `p`).
pub fn new_private_file_open(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    imp::private_file_options(&mut o);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags((nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_CLOEXEC).bits());
    }
    let f = o.open(p)?;
    // unix: on the handle, never the path (a link put there meanwhile is not followed; afb95
    // 12-15 N3); Windows: the owner-only ACL by path as every private file of aibd's
    #[cfg(unix)]
    let locked = {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))
            .and_then(|()| f.metadata())
            .and_then(|m| {
                if m.is_file() && m.permissions().mode() & 0o777 == 0o600 {
                    Ok(())
                } else {
                    Err(std::io::ErrorKind::PermissionDenied.into())
                }
            })
    };
    #[cfg(not(unix))]
    let locked = imp::restrict_file(p);
    if let Err(e) = locked {
        drop(f);
        let _ = std::fs::remove_file(p);
        return Err(e);
    }
    Ok(f)
}

pub fn new_private_file(p: &Path) -> std::io::Result<()> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    imp::private_file_options(&mut o);
    drop(o.open(p)?);
    imp::restrict_file(p)
}

/// `-wal` / `-shm` next to the database, when present: owner only.
pub fn restrict_db_sidecars(db: &Path) -> std::io::Result<()> {
    for ext in ["-wal", "-shm"] {
        let mut s = db.as_os_str().to_owned();
        s.push(ext);
        let p = PathBuf::from(s);
        if p.exists() {
            imp::restrict_file(&p)?;
        }
    }
    Ok(())
}

/// Physical memory in bytes (the default session limit, ADR 0005 §5); `None` when it
/// cannot be read. sysinfo reads it the platform's own way (macOS `hw.memsize`, Windows
/// `GlobalMemoryStatusEx`, Linux `/proc/meminfo`).
pub fn physical_memory() -> Option<u64> {
    // sysinfo 0.40: `System::new` can fail; no reading = no memory-based default
    let mut s = sysinfo::System::new().ok()?;
    s.refresh_memory();
    Some(s.total_memory()).filter(|m| *m > 0)
}

/// What a system-ssh child keeps of aibd's own environment ([`crate::hosts::child_env`];
/// 3e53b REVIEW-hosts-ssh-path L1 3): who and where home is, the agent socket, the language
/// and the temporary folder. Values the system decides are not here: [`system_child_env`].
#[cfg(not(windows))]
pub const CHILD_KEEP_ENV: &[&str] = &["HOME", "USER", "LOGNAME", "SSH_AUTH_SOCK", "LANG", "TMPDIR"];
/// What a system-ssh child keeps of aibd's own environment on Windows: who and where home is
/// and the temporary folder. `SystemRoot` / `ProgramData` come from the OS instead
/// ([`system_values`]).
#[cfg(windows)]
pub const CHILD_KEEP_ENV: &[&str] = &[
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "TEMP",
    "TMP",
];

/// The two values Windows' own ssh.exe / ssh-keygen.exe do not work without, asked of the OS
/// and never copied from aibd's environment (a same-account process sets that; 3e53b
/// REVIEW-hostwin4 N2, REVIEW-ez2stack-card L3): `SystemRoot` = the system directory's parent
/// (`GetSystemDirectoryW`), `ProgramData` = its known folder. Measured on andywin 11-29 (32 sets
/// of names): without `ProgramData` they end at once with 255 and print nothing; without
/// `SystemRoot` ssh cannot use the network. No other name of the fourteen tried is needed. A
/// value the OS does not give is left out: the program fails closed. Off Windows: nothing.
/// The one place for these (3e53b REVIEW-c2f0b-ez2after-four L1): [`crate::host_ssh::system_env`]
/// and [`system_child_env`] both call it.
#[cfg(windows)]
pub fn system_values(c: &mut std::process::Command) {
    if let Some(root) = aib_sys::sysdir::system_dir()
        .as_deref()
        .and_then(Path::parent)
    {
        c.env("SystemRoot", root);
    }
    if let Some(data) = aib_sys::winshortcut::program_folder("ProgramData") {
        c.env("ProgramData", data);
    }
}

/// Off Windows the system's ssh needs none of aibd's values.
#[cfg(not(windows))]
pub fn system_values(_c: &mut std::process::Command) {}

/// The system's own values for a system-ssh child, from the OS: `PATH` = the system's program
/// folders (on Windows `<system dir>;<system dir>\OpenSSH`), then [`system_values`].
pub fn system_child_env(c: &mut std::process::Command) {
    #[cfg(not(windows))]
    c.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    #[cfg(windows)]
    if let Some(d) = aib_sys::sysdir::system_dir() {
        let mut p = d.clone().into_os_string();
        p.push(";");
        p.push(d.join("OpenSSH"));
        c.env("PATH", p);
    }
    system_values(c);
}

/// Single-instance lock. Held for the life of the returned `File`.
/// Uses `std::fs::File::try_lock` (flock on Unix, LockFileEx on Windows).
pub fn instance_lock(p: &Path) -> std::io::Result<Option<File>> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(p)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Open `url` in the person's default browser (`aibd ctl web`, PLAN A5). Best effort: the
/// caller prints the address anyway. The url carries nothing secret (ADR 0006 §7: the
/// pairing code is typed in, never put in a link).
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut c = std::process::Command::new("open");
    #[cfg(windows)]
    let mut c = {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = std::process::Command::new("xdg-open");
    let st = c
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if st.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("browser opener: {st}")))
    }
}

/// The user id, for launchd's `gui/<uid>` and the "not with sudo" check (T97-2m).
#[cfg(unix)]
pub fn uid() -> Option<u32> {
    Some(nix::unistd::getuid().as_raw())
}

/// No user id on Windows.
#[cfg(not(unix))]
pub fn uid() -> Option<u32> {
    None
}

/// The launchd `aibd install` / `start` / `stop` / `uninstall` use (T97-2m): the real one on
/// macOS, the never-runs stand-in elsewhere (those platforms are refused before any call).
#[cfg(target_os = "macos")]
pub fn launchd() -> Box<dyn crate::install::Launchd> {
    Box::new(macos_launchd::Real)
}

/// Not macOS: no launchd.
#[cfg(not(target_os = "macos"))]
pub fn launchd() -> Box<dyn crate::install::Launchd> {
    Box::new(crate::install::NoLaunchd)
}

/// T97-3m: `/usr/bin/codesign` on macOS.
#[cfg(target_os = "macos")]
pub fn codesign() -> Box<dyn crate::install::update::Codesign> {
    Box::new(macos_codesign::Real)
}

/// Not macOS: `aibd update` refuses before it would ask (no_hw_approval).
#[cfg(not(target_os = "macos"))]
pub fn codesign() -> Box<dyn crate::install::update::Codesign> {
    Box::new(crate::install::update::NoCodesign)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3e53b REVIEW-denyall L2: each platform names its keys, AIB's folder and what starts at
    /// sign-in; nothing outside `home`.
    #[test]
    fn a_work_seat_is_denied_this_platforms_account_folders() {
        let h = Path::new("/h");
        let v = account_deny_dirs(h);
        assert!(
            v.contains(&h.join(".ssh")) && v.contains(&h.join(".ez2-aib")),
            "{v:?}"
        );
        assert!(v.iter().all(|p| p.starts_with(h) && p != h), "{v:?}");
        let start = if cfg!(target_os = "macos") {
            h.join("Library/LaunchAgents")
        } else if cfg!(windows) {
            h.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup")
        } else {
            h.join(".config/systemd/user")
        };
        assert!(v.contains(&start), "reason: no_sign_in_folder {v:?}");
    }

    /// The code part of a source file (before its test module).
    fn code_of(src: &'static str) -> &'static str {
        // by "mod tests {", not by line ends (a Windows checkout may have CRLF)
        src.find("mod tests {").map_or(src, |i| &src[..i])
    }

    /// DESIGN-durable-replace-c2f0b-1128: the places that put a new file in place go through
    /// replace_file / rename_file, and an executable is flushed before its hash is checked.
    #[test]
    fn files_put_in_place_are_flushed_and_renamed_durably() {
        let srcs = [
            ("platform/mod.rs", code_of(include_str!("mod.rs"))),
            ("install.rs", code_of(include_str!("../install.rs"))),
            (
                "install/update.rs",
                code_of(include_str!("../install/update.rs")),
            ),
            ("ctl.rs", code_of(include_str!("../ctl.rs"))),
        ];
        for (name, code) in srcs {
            assert!(
                !code.contains("std::fs::rename("),
                "{name}: a plain rename (use platform::replace_file / rename_file)"
            );
        }
        for (name, code) in [srcs[1], srcs[2]] {
            let flush = code.find("crate::platform::sync_file(&tmp)");
            let hash = code.find("sha256_file(&tmp)");
            assert!(
                flush.is_some() && flush < hash,
                "{name}: the copied executable is flushed before its hash is checked"
            );
        }
        assert!(
            srcs[3].1.matches("w.sync_all()").count() == 2,
            "ctl.rs: setup's copy of aibd and the starter it writes out are both flushed"
        );
        assert!(
            code_of(include_str!("mod.rs")).contains(concat!("    replace_", "file(&tmp, p)")),
            "write_private_file puts its file in place durably"
        );
    }

    #[test]
    fn second_instance_lock_is_refused_then_free_after_drop() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("aibd.lock");
        let a = instance_lock(&p).unwrap();
        assert!(a.is_some());
        assert!(instance_lock(&p).unwrap().is_none());
        drop(a);
        // Another test in this process may be starting a child at this moment: between its
        // fork and exec the child holds a copy of every descriptor, `a`'s included, so the
        // lock outlives `drop(a)` for a few milliseconds (seen twice in 40 lib runs on the
        // Pro 13, #640 receipts 11-11). The lock must come free, not instantly: when it is
        // still held, a blocking lock on another handle waits until the child lets go (no
        // polling), then the instance lock is taken again. Each round is one child letting
        // go; 10 rounds is far more children than overlap this moment, and the bound keeps
        // a broken lock from looping.
        let (tx, rx) = std::sync::mpsc::channel();
        let q = p.clone();
        std::thread::spawn(move || {
            for _ in 0..10 {
                if let Some(f) = instance_lock(&q).unwrap() {
                    let _ = tx.send(f);
                    return;
                }
                let w = OpenOptions::new().write(true).open(&q).unwrap();
                w.lock().unwrap();
                drop(w);
            }
        });
        // One wake-up for the answer, or at the deadline: not a periodic timer
        // (ADR 0005 named exception, as `sessions::wait_timeout`).
        #[allow(clippy::disallowed_methods)]
        let again = rx.recv_timeout(std::time::Duration::from_secs(10));
        assert!(again.is_ok(), "the lock never came free after drop");
    }

    /// Eight threads write one file over and over: none of them fails, and the file is whole.
    #[test]
    fn writers_of_one_private_file_do_not_take_each_others_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("work-prompt-0.md");
        let failed: usize = std::thread::scope(|s| {
            let all: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        (0..25)
                            .filter(|_| write_private_file(&p, b"the same text").is_err())
                            .count()
                    })
                })
                .collect();
            all.into_iter().map(|h| h.join().unwrap()).sum()
        });
        assert_eq!(failed, 0, "reason: a_write_lost_its_temp_file");
        assert_eq!(std::fs::read(&p).unwrap(), b"the same text");
    }

    #[test]
    fn private_file_replaces_and_is_owner_only() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t");
        write_private_file(&p, b"one").unwrap();
        write_private_file(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}

#[cfg(all(test, windows))]
mod windows_acl_tests {
    use super::*;
    use std::process::Command;

    fn icacls(p: &Path, args: &[&str]) {
        let st = Command::new(windows::acl_entries_tool())
            .arg(p)
            .args(args)
            .status()
            .unwrap_or_else(|e| panic!("icacls {}: {e}", p.display()));
        assert!(st.success(), "icacls {} {args:?}: {st}", p.display());
    }

    #[test]
    fn private_dir_and_file_are_owner_only_even_under_a_loose_parent() {
        let d = tempfile::tempdir().unwrap();
        // loose parent: Everyone (S-1-1-0) may read, inherited by children
        icacls(d.path(), &["/grant", "*S-1-1-0:(OI)(CI)R"]);
        let parent = windows::acl_entries(d.path()).unwrap();
        assert!(parent.len() >= 2, "{parent:?}");

        let run = d.path().join("run");
        create_private_dir(&run).unwrap();
        let tok = run.join("aibd.token");
        write_private_file(&tok, b"secret").unwrap();
        for p in [&run, &tok] {
            let e = windows::acl_entries(p).unwrap();
            assert_eq!(e.len(), 1, "{}: {e:?}", p.display());
            windows::verify_owner_only(p).unwrap();
        }
    }

    /// 3e53b N5 (host-win 673313002e): a file just narrowed by `restrict_file` passes
    /// `verify_owner_only` and its owner (`O:`, read from the OS) is this account's SID, on a
    /// plain account and an elevated one alike (an elevated administrator's new file may be
    /// owned by Administrators until `restrict_file` sets the owner).
    #[test]
    fn a_restricted_file_is_owned_by_this_account() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("key file");
        std::fs::write(&p, b"x").unwrap();
        windows::restrict_file(&p).expect("reason: restrict_failed");
        windows::verify_owner_only(&p).expect("reason: verify_failed");
        let (sddl, me) = windows::sddl_of(&p).expect("reason: sddl_unread");
        assert_eq!(
            sddl::owner_sid(&sddl).as_deref(),
            Some(me.as_str()),
            "reason: owner_not_me {sddl}"
        );
        println!("N5 owner={me} sddl={sddl}");
    }

    #[test]
    fn verify_rejects_an_extra_entry() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f");
        write_private_file(&p, b"x").unwrap();
        windows::verify_owner_only(&p).unwrap();
        icacls(&p, &["/grant", "*S-1-1-0:R"]);
        assert!(windows::verify_owner_only(&p).is_err());
    }
}
