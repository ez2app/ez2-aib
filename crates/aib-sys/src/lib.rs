//! aib-sys — the one crate allowed to call OS process APIs directly.
//!
//! Scope (API list v0.2, DECISION-4 A, 2026-11-07): macOS M1–M4; plus the
//! Windows Job Object in [`job`] (DECISION-8 item 2, DECISION-11, 2026-11-08).
//!
//! | # | call | grade |
//! |---|---|---|
//! | M1 | `proc_pidinfo(pid, 17 = PROC_PIDUNIQIDENTIFIERINFO)` | **private SPI** (not in any public SDK header) |
//! | M2 | `proc_pidinfo(pid, PROC_PIDTBSDINFO)` | declared, **no stability promise** (`libproc.h`: "private interfaces") |
//! | M3 | `proc_listpids(PROC_PPID_ONLY, ppid)` | declared, no stability promise |
//! | M4 | `proc_listallpids` | declared, no stability promise |
//! | M5 | `waitid(P_PID, pid, WEXITED \| WNOWAIT [\| WNOHANG])` | **public POSIX** (`sys/wait.h`); own children only |
//! | T1 | IOHID `PMU tdie*` temperature events ([`thermal`]) | **private SPI**, looked up with `dlsym`, may disappear |
//! | T2 | `notify_get_state("com.apple.system.thermalpressurelevel")` ([`thermal`]) | **public** (`notify.h`) |
//! | P1–P5 | Secure Enclave owner keys (`presence_macos`, macOS only): `SecKeyCreateRandomKey`, `SecKeyCreateWithData`, `SecKeyCreateSignature`, `LAContext` | public, except P2 restores a key by its token object id (`"toid"`), a **private attribute** — callers verify every signature under the registered public key (a matching reported key alone proves nothing) |
//! | P6–P7 | Secure Enclave sealer keys (`presence_macos::create_sealer` / `seal` / `unseal`, macOS only): `SecKeyCreateRandomKey` with only `kSecAccessControlPrivateKeyUsage` and `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, `SecKeyCreateEncryptedData` / `SecKeyCreateDecryptedData` (`kSecKeyAlgorithmECIESEncryptionCofactorVariableIVX963SHA256AESGCM`): a customer Ez2 host key's passphrase sealed to this Mac, opened with no window (PLAN-onekey-per-customer-afb95-1212 §3). No wall against a same-user program | public, except the key is restored by `"toid"` as P2 |
//! | H1 | `ProcessIdToSessionId`, `WTSGetActiveConsoleSessionId` ([`hello`], Windows only): is this process in the active console session; the rest of `hello` (code mapping, DER / ECCPUBLICBLOB, prompt text) is plain Rust on every platform. The NCrypt Passport key calls come in W1b (S102, DESIGN-S102-windows-hello-56cda-1115 r1) | **public** (`processthreadsapi.h`, `winbase.h`) |
//! | H2 | `NCryptOpenStorageProvider(MS_NGC_KEY_STORAGE_PROVIDER)`, `NCryptCreatePersistedKey(ECDSA_P256)`, `NCryptFinalizeKey`, `NCryptOpenKey`, `NCryptExportKey(ECCPUBLICBLOB)`, `NCryptSetProperty(Use Context)`, `NCryptSignHash`, `NCryptDeleteKey`, `NCryptFreeObject`, `BCryptHash(SHA256)` ([`hello_ncrypt`], Windows only, W1b): the Windows Hello owner key; **unverified until W0** on a Hello laptop. `BCryptImportKeyPair(ECCPUBLICBLOB)`, `BCryptVerifySignature`, `BCryptDestroyKey` ([`hello_ncrypt::verify`], S10-3b-1): checks a signature with the stored public key, no Hello, runs in CI | **public** (`ncrypt.h`, `bcrypt.h`) |
//! | R1 | `RegSetKeyValueW`, `RegGetValueW`, `RegDeleteKeyValueW` on the current user's `Software\Microsoft\Windows\CurrentVersion\Run` only, plus `OpenProcessToken` / `GetTokenInformation(TokenElevation)` ([`winrun`], Windows only): `aibd setup` (COND-win-installer-3e53b r1) | **public** (`winreg.h`, `securitybaseapi.h`) |
//! | S2 | `GetConsoleProcessList`, `GetUserDefaultUILanguage` ([`winrun::own_console`], [`winrun::ui_lang`], Windows only): is the console window ours (opened by the AIB shortcut) and which of the four languages to say its two lines in (ebab8 11-26 12:39) | public (`consoleapi3.h`, `winnls.h`) |
//! | S1 | `SHGetKnownFolderPath(Desktop, Programs; ProgramFiles, ProgramFilesX86, ProgramData, LocalAppData for [`winshortcut::program_folder`], 3e53b REVIEW-acu N2; Profile for [`winshortcut::profile_folder`], the skills page's home)`, `CoCreateInstance(ShellLink)` → `IShellLinkW` (`SetPath` / `SetArguments` / `SetWorkingDirectory` / `SetIconLocation` / `SetDescription`, `GetPath(SLGP_RAWPATH)` / `GetArguments`) + `IPersistFile` `Save` / `Load` ([`winshortcut`], Windows only): the setup's "AIB" shortcut on this user's desktop and Start menu, pointing at the installed `aibd.exe ctl web` (ebab8 11-26 12:20) | public (`shlobj_core.h`, `shobjidl_core.h`, `objidl.h`) |
//! | U2 | `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)`, `OpenProcess(PROCESS_TERMINATE \| PROCESS_QUERY_LIMITED_INFORMATION \| SYNCHRONIZE)`, `QueryFullProcessImageNameW`, `OpenProcessToken` / `GetTokenInformation(TokenUser, TokenSessionId)` on that handle, `TerminateProcess` on the same handle ([`winstop`], Windows only): the setup ends the one running copy of the installed `aibd.exe` of this user and session (PLAN-win-upgrade-path-90856-1126, 3e53b 11-26) | public (`tlhelp32.h`, `processthreadsapi.h`, `securitybaseapi.h`) |
//! | J1 | `CreateFileW(FILE_FLAG_OPEN_REPARSE_POINT \| FILE_FLAG_BACKUP_SEMANTICS)`, `DeviceIoControl(FSCTL_SET_REPARSE_POINT)` with an `IO_REPARSE_TAG_MOUNT_POINT` buffer ([`winlink`], Windows only): a skill turned on for Claude is a junction from `<home>\.claude\skills\<name>` to the skill's own folder (no Developer Mode, no privilege; DESIGN-skill-manage-ebab8-1127 r1, 3e53b PRE-READ-skill-manage r1 §2); read back and taken away with plain `std` in aibd | public (`fileapi.h`, `ioapiset.h`, `winioctl.h`, `ntifs.h`) |
//! | R2 | `setpriority` / `getpriority(PRIO_PROCESS, pid)` ([`prio`], macOS only) and `SetInformationJobObject(JobObjectExtendedLimitInformation)` with `JOB_OBJECT_LIMIT_PRIORITY_CLASS` ([`job::Job::set_low`], Windows only): perf-thermal lowers the processes aibd started (macOS: each pid only after aibd's tree identity check; a user cannot raise it back; Windows: the held Job, given back by dropping the limit; DESIGN-plugins-perf-clean-ebab8-1127 r1 §B, 3e53b PRE-READ r1 B1 B2) | public (`sys/resource.h`, `jobapi2.h`) |
//! | C1 | `CredWriteW` / `CredReadW` / `CredDeleteW` / `CredFree` (generic credential `<service>:<account>`, `CRED_PERSIST_LOCAL_MACHINE`) ([`credstore`], Windows only); `SecItemDelete` (`presence_macos` K4, macOS only): an API key of a second account kept in the system's store, not a plain file (6770f IFACE-account-relay r1; 3e53b PRE-READ-multi-account M2). No wall against a same-user program | public (`wincred.h`, `SecItem.h`) |
//! | F1 | `CreateFileW(FILE_READ_ATTRIBUTES, share read \| write \| delete, FILE_FLAG_BACKUP_SEMANTICS [\| FILE_FLAG_OPEN_REPARSE_POINT])`, `GetFileInformationByHandleEx(FileIdInfo, FileBasicInfo)` on that handle ([`fileid`], Windows; `lstat` / `stat` on Unix): which file or folder a path names now, by its volume and 128-bit id, never its creation time (disk-clean; 3e53b PRE-READ-fileid-3e53b-1128) | **public** (`fileapi.h`, `winbase.h`) |
//! | F3 | `GetFinalPathNameByHandleW(FILE_NAME_NORMALIZED \| VOLUME_NAME_NT)` and `SetFileInformationByHandle(FileDispositionInfo)` on an open handle (`fileid::final_path`, `fileid::remove_open`, Windows only): where a file aibd opened under a seat's folder really is, and taking back one it made in the wrong place, by its handle (media attach; afb95 REVIEW-pr965-567822b5f2 L1) | **public** (`fileapi.h`, `winbase.h`) |
//! | F5 | `GetFileInformationByHandleEx(FileIdInfo, FileBasicInfo)`, `SetFileInformationByHandle(FileRenameInfo)` with `ReplaceIfExists` 0, and `(FileDispositionInfoEx)` with `DELETE \| POSIX_SEMANTICS \| IGNORE_READONLY_ATTRIBUTE`, each on a handle aibd opened (`fileid::of_open`, `fileid::rename_open`, `fileid::remove_now`, Windows only): AI Dev Flow cleans a build folder and moves a file into its trash and back by the handle it looked at, never by a path, never over another file (FLOW 3.4.4, 6.3) | **public** (`fileapi.h`, `winbase.h`) |
//! | F4 | `renameatx_np(RENAME_EXCL)` (macOS), `renameat2(RENAME_NOREPLACE)` (Linux), `MoveFileExW` with no flag (Windows), `GetFileInformationByHandle` (`nNumberOfLinks`, Windows), `fsetxattr` / `fgetxattr(com.apple.quarantine)` (macOS) ([`attachfile`]): a file the person dropped on the page is moved into a seat's `附件/` never over a file there, only when it has one name, and marked as downloaded (SPEC-paste-any-file-39ac5-1211; afb95 REVIEW-spec-paste-any-file L1) | **public** (`stdio.h`, `sys/xattr.h`, `winbase.h`, `fileapi.h`) |
//! | F2 | `GetCompressedFileSizeW` ([`ondisk`], Windows; `st_blocks` on Unix): how much of the disk a file takes, so a sparse disk image is not shown as terabytes (disk-clean sizes; f163c REVIEW-chain-6770f-f163c-1b78c277 L2) | **public** (`fileapi.h`) |
//! | K1 | `signal(SIGINT, SIGTERM, SIGHUP)` (Unix), `SetConsoleCtrlHandler` (Windows) with a handler that only stores a flag ([`stop`]): `aib-knife` in place stops what it runs and puts the changed file back before it ends (afb95 12-12 M2) | **public** (POSIX `signal.h`, `consoleapi.h`) |
//! | B1 | `setpriority(PRIO_DARWIN_PROCESS, 0, 0)` in a child before `exec` (`background`, macOS only): the child leaves the background tier aibd's launchd job puts it in | **public** (`sys/resource.h`) |
//! | L1 | `setpriority(PRIO_PROCESS, 0, 10)` with `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`, or `setpriority(PRIO_DARWIN_PROCESS, 0, PRIO_DARWIN_BG)`, in a seat's child before `exec` ([`background::low_child`], macOS only): a seat's whole tree starts below the person's programs (DESIGN-resource-budget-001c4-1215 r4 §12.2); `getiopolicy_np` / `setiopolicy_np(…, IOPOL_DEFAULT)` on itself ([`background::io_default_self`]): a guard the seat starts (aib-seathook) takes its disk IO back (afb95 REVIEW-rules-l1 M1) | **public** (`sys/resource.h`) |
//! | D1 | `CFUserNotificationCreate` with one text field, `CFUserNotificationReceiveResponse`, `CFUserNotificationGetResponseValue` (macOS); `CreateWindowExW` (topmost: text, edit box, OK / Cancel), `SetWindowLongPtrW(GWLP_WNDPROC)` on the edit box so paste does nothing, `SetTimer`, `IsDialogMessageW`, `CreateFontW`, `ProcessIdToSessionId` (Windows) ([`typed`]): the red-level delete's own window where the owner types a fixed phrase before the fingerprint (DECISION-cleanup-catalog r2, 3e53b PRE-READ-confirm-typed-3e53b-1128). Not a wall: a same-user program can send keys; the fingerprint after it is | public (`CFUserNotification.h`, `winuser.h`, `wingdi.h`) |
//! | SC1 | `CGPreflightScreenCaptureAccess` (CoreGraphics), then the system's own `/usr/sbin/screencapture -i -x -t png <file>` into a fresh name in aibd's own 0700 folder ([`capture`], macOS only; elsewhere `Unsupported`): the person picks a part of the screen with the system crosshair for the page's 📸 (5b560 12-08). Run inside `aib-capture` ([`capture::capture_main`]), which aibd starts disclaimed (SC3); aibd reads the file back. aibd's own `CGPreflightScreenCaptureAccess` (its hidden `screen-preflight`) only refuses 📸 while aibd itself is ticked (afb95 H) | public (`CGWindow.h`, macOS 10.15+); the program by absolute path, empty environment |
//! | SC2 | `CGRequestScreenCaptureAccess` (CoreGraphics) in `aib-capture ask` ([`capture::capture_main`]), then the system's own `/usr/bin/open` with one fixed address from aibd, the Screen Recording pane (`x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture`) ([`capture::open_pane`], macOS only; elsewhere `Unsupported`): only when the person presses the page's 「打開螢幕錄製設定」 (5b560 12-09). The system shows its own window and lists `aib-capture` (never aibd); the person ticks it. Taking a picture never calls it (SC1 only reads the permission) | public (`CGWindow.h`, macOS 10.15+); the program by absolute path, environment HOME only |
//! | SC3 | `responsibility_spawnattrs_setdisclaim` on a `posix_spawn` (one place, [`disclaim`], macOS only), looked up with `dlsym`; `responsibility_get_pid_responsible_for_pid` in its test: aibd starts `aib-capture` answering for itself, so the Screen Recording tick is `aib-capture`'s and no seat under aibd borrows it (afb95 DESIGN-screen-perm-seat-inherit-fix r0; 5b560 VERIFY 12-09). Missing or refused ⇒ nothing started, never a plain spawn | **private SPI** (`spawn_private.h`), may disappear: then 📸 is `capture_unavailable` |
//! | DBT1 | `clock_gettime(CLOCK_MONOTONIC)` (macOS), `clock_gettime(CLOCK_BOOTTIME)` (Linux), `QueryInterruptTime` (Windows) ([`bootclock`]): milliseconds since boot with sleep counted, for AI Dev Flow's time spans (FLOW 1.1 做法 r2 M3); Windows and Linux as documented, not yet measured across a sleep | **public** (`time.h`, `realtimeapiset.h`) |
//! | PW1 | on battery, low power ([`power`]): IOKit, `NSProcessInfo`, WinRT | public |
//! | E1 | `proc_pidinfo(PROC_PIDTBSDINFO)` (M2: uid, real and saved uid, start, terminal), `proc_pidpath`, `getsid`, then `kill(pid, SIGTERM \| SIGKILL)` to that one pid (macOS); `pidfd_open(pid)`, `/proc/<pid>/stat` + `status` + `exe` read with the fd held, then `pidfd_send_signal(fd, SIGTERM \| SIGKILL)` (Linux; no pidfd ⇒ `unsupported`, never a plain `kill`); `OpenProcess(PROCESS_TERMINATE \| PROCESS_QUERY_LIMITED_INFORMATION \| SYNCHRONIZE)`, the U2 reads on that handle, `TerminateProcess` on it (Windows; force end only) ([`endone`]): the person ends one program a seat left behind, after its fingerprint; who it is and whose it is are read on what is ended (DESIGN-r46-ghost-end-18992-1218, afb95 REVIEW-r46-ghost-end M1 M2). macOS has no pidfd: the microseconds between the check and `kill` stay open | public (`libproc.h` declared, no stability promise; `unistd.h`, `signal.h`; Linux 5.3+ syscalls; `processthreadsapi.h`) |
//! | K1 | `RegisterHotKey(NULL, 1..=3, MOD_CONTROL \| … \| MOD_NOREPEAT)`, `GetMessageW`, `OpenInputDesktop` / `GetUserObjectInformationW(UOI_NAME)` / `CloseDesktop` ([`hotkey`], Windows only; elsewhere not there yet): at most three system-wide keys the person set, held by a process of their own (`aibd hotkey-run`) that ends with aibd. The system tells only of those keys: no hook, no raw input, no key state (`test_only_calls` refuses their names); nothing is told while the lock screen is up | public (`winuser.h`) |
//!
//! Third-party FFI (afb95 REVIEW-seat-schedule-jiff C4): calls a crate makes inside itself, not
//! ours. Our code calls no `unsafe` API of these crates; a new feature or version of one that
//! opens another call is reviewed again.
//!
//! | # | crate, feature | call | where |
//! |---|---|---|---|
//! | X1 | `jiff =1.1.1`, `tz-system` | Windows: the system's current time zone, read only, through `windows-link`; macOS / Linux: `TZ` and `/etc/localtime` read as files, no FFI | `aibd` only (`seat_when::Local`, seat schedules' local time); Windows' zone rules come with `jiff-tzdb`, so a rules update means a new version (r46 upkeep) |
//!
//! T1 / T2 feed thermal protection (R1); their rules are in [`thermal`]. Unlike M1, a wrong
//! T1 reading would cause an action, so it fails closed (error, never 0 or a guess).
//!
//! Rules that callers rely on:
//!
//! - **M1 only adds candidates.** A caller may use `parent_unique` to find a
//!   re-parented descendant; it must never decide an action from M1 alone.
//!   Before a signal, identity is checked with the public fields
//!   (pid, start time from M2), plus `unique` when it is available. If any of
//!   them cannot be read or does not match, no signal is sent, and no group
//!   signal that could reach an unverified process is used either.
//! - **M1 can be switched off.** [`selfcheck::run`] is meant to run once at
//!   start-up; if it fails, the caller disables M1 until restart, records the
//!   failure tag, and marks every cancel report `lineage_unavailable: true`.
//!   Without M1 the caller falls back to events plus the backstop scan, which
//!   can observe and mark but **cannot** promise a clean tree: it must report
//!   `tree_not_clean` / UNVERIFIED, never `clean` because a scan saw nothing.
//! - **Errors are classified, never guessed.** [`SysError::Gone`] is the only
//!   result that means "this process no longer exists"; permission errors and
//!   unknown failures are different variants. A list that does not fit after
//!   retries is [`SysError::Incomplete`], never a truncated list.
//! - **M5 looks, it never reaps.** [`ChildExit`] tells whether our own child
//!   has exited while leaving it a zombie, so its pid and process group
//!   number cannot be reused until the one real `wait()` after every signal
//!   (ADR 0008 rule 3, same rule as `proc_group` in Python, #509). The result
//!   counts only when the kernel's `si_pid` is the asked pid. `ECHILD` is
//!   [`SysError::NotChild`] (not ours, or already reaped elsewhere), never
//!   "gone". Measured on macOS 15.7.9: M1 and M2 return [`SysError::Gone`]
//!   for our own **unreaped zombie**, which still holds its pid ⇒ for our own
//!   child "Gone" from M1 / M2 does not mean the pid is free; ask M5.
//! - **PID reuse is narrowed, not removed.** Between an identity check and
//!   `kill()` there is still a short window; macOS has no pidfd.
//!
//! Tested platforms are listed in the API list (macOS 15 arm64); anything
//! else is UNVERIFIED and relies on the start-up self-check.
//!
//! Only `aibd`, `aib-procwatch` (its child listing, DECISION-10 B) and `aib-approve`
//! (owner keys, DECISION-t135b-objc2-deps) may depend on this crate; `aib-forkcount` only through aib-procwatch
//! (checked by `aib-xtask deps`).

pub mod attachfile;
#[cfg(target_os = "macos")]
pub mod background;
pub mod bootclock;
pub mod capture;
pub mod credstore;
#[cfg(target_os = "macos")]
pub mod disclaim;
// DESIGN-durable-replace-c2f0b-1128: flush, then rename (Windows MoveFileExW WRITE_THROUGH)
pub mod durable;
// E1 (r46 ghost seats): end one program a seat left, checked on what is ended
pub mod endone;
pub mod fake;
pub mod fileid;
#[cfg(target_os = "macos")]
pub mod held;
pub mod hello;
#[cfg(windows)]
pub mod hello_consent;
#[cfg(windows)]
pub mod hello_ncrypt;
// AP26 W-4: owner-present measurements, compiled for tests only (the source guard in
// test_only_calls checks this line)
#[cfg(test)]
mod hello_measure;
pub mod hotkey;
#[cfg(windows)]
pub mod job;
pub mod list;
#[cfg(target_os = "macos")]
mod macos;
pub mod noindex;
pub mod ondisk;
pub mod power;
#[cfg(target_os = "macos")]
pub mod presence_macos;
pub mod prio;
pub mod procargs;
#[cfg(target_os = "linux")]
pub mod report_fd;
pub mod run_group;
pub mod selfcheck;
#[cfg(windows)]
pub mod session;
pub mod settle;
#[cfg(target_os = "macos")]
pub mod stdio_only;
pub mod stop;
pub mod sysdir;
#[cfg(test)]
mod test_only_calls;
pub mod thermal;
#[cfg(target_os = "macos")]
mod thermal_macos;
pub mod typed;
pub mod winhold;
pub mod winlink;
pub mod winrun;
pub mod winsddl;
pub mod winshortcut;
pub mod winstop;
#[cfg(windows)]
pub mod wintrust;

#[cfg(target_os = "macos")]
pub use macos::{sigchld, sigchld_keep_zombies, Macos, Sigchld};
pub use thermal::{DieTemps, NoThermal, ThermalInfo};

/// M1: `p_uniqueid` / `p_puniqueid`. `parent_unique` is the creator's unique
/// id and survives re-parenting (measured, not documented by Apple).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UniqueIds {
    pub unique: u64,
    pub parent_unique: u64,
}

/// M2: the public identity and lineage fields of `proc_bsdinfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BsdInfo {
    pub pid: u32,
    /// Current parent (1 after re-parenting to launchd).
    pub ppid: u32,
    pub pgid: u32,
    pub uid: u32,
    pub start_sec: u64,
    pub start_usec: u64,
    /// Short command name (at most 16 bytes, lossy UTF-8).
    pub comm: String,
}

/// Every failure of an OS call, classified.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SysError {
    /// The process does not exist (`ESRCH`). The only "it is gone" result.
    #[error("process does not exist")]
    Gone,
    /// `EPERM` / `EACCES`. Not "gone": the process may well be running.
    #[error("permission denied")]
    PermissionDenied,
    /// The OS returned a different number of bytes than the structure has.
    /// Nothing from a partial structure is ever read.
    #[error("returned {got} bytes, expected {want}")]
    LengthMismatch { got: usize, want: usize },
    /// A pid list still did not fit after the retries.
    #[error("pid list incomplete after retries")]
    Incomplete,
    /// Any other errno.
    #[error("os error {0}")]
    Os(i32),
    /// The call failed and set no errno.
    #[error("failed without an errno")]
    Unknown,
    /// Not available on this OS.
    #[error("not supported on this OS")]
    Unsupported,
    /// The pid does not fit the OS type (above `i32::MAX`).
    #[error("pid out of range")]
    BadPid,
    /// `ECHILD` from M5: not our child, or already reaped by someone else.
    /// Not "gone": whoever reaped it may be about to reuse the pid.
    #[error("not a child of this process, or already reaped")]
    NotChild,
    /// `ECHILD` from M5 while `SIGCHLD` is ignored / `SA_NOCLDWAIT`: the
    /// kernel reaps our children at once, so M5 can never see them (ADR 0008
    /// rule 3 premise). Like `NotChild`, nothing may be signalled; unlike it,
    /// the cause is ours to fix (`sigchld_keep_zombies`).
    #[error("SIGCHLD is ignored: the kernel reaped the child (ADR 0008 rule 3)")]
    ChildrenAutoReaped,
    /// A spawn failed with `cause` after the process existed, and the
    /// process could not be confirmed gone within the bound. It may still
    /// exist: the caller must report it, never treat it as cleaned up.
    #[error("spawn failed ({cause}); child {pid} not confirmed gone")]
    NotReaped { pid: u32, cause: Box<SysError> },
    /// T1 / T2 read a value outside its plausible range. Never replaced by a guess.
    #[error("implausible reading")]
    Implausible,
    /// A private SPI symbol (T1) is not in this macOS. The call is off, aibd still runs.
    #[error("private SPI symbol not found")]
    SpiMissing,
    /// A `notify.h` call (T2) returned this `NOTIFY_STATUS_*` code (not an errno).
    #[error("notify status {0}")]
    Notify(u32),
}

impl SysError {
    /// Classify an errno from a failed call. `0` means none was set.
    pub fn from_errno(errno: i32) -> Self {
        match errno {
            0 => SysError::Unknown,
            3 => SysError::Gone,                  // ESRCH
            1 | 13 => SysError::PermissionDenied, // EPERM, EACCES
            10 => SysError::NotChild,             // ECHILD
            e => SysError::Os(e),
        }
    }

    /// Short stable tag for metrics and reports.
    pub fn tag(&self) -> &'static str {
        match self {
            SysError::Gone => "gone",
            SysError::PermissionDenied => "permission_denied",
            SysError::LengthMismatch { .. } => "length_mismatch",
            SysError::Incomplete => "incomplete",
            SysError::Os(_) => "os_error",
            SysError::Unknown => "unknown",
            SysError::Unsupported => "unsupported",
            SysError::BadPid => "bad_pid",
            SysError::NotChild => "not_child",
            SysError::ChildrenAutoReaped => "children_auto_reaped",
            SysError::NotReaped { .. } => "not_reaped",
            SysError::Implausible => "implausible",
            SysError::SpiMissing => "spi_missing",
            SysError::Notify(_) => "notify_status",
        }
    }
}

/// Check the byte count of a fixed-size `proc_pidinfo` read.
/// `n <= 0` is a failure classified by `errno`; any other count that is not
/// exactly `want` is a length mismatch.
pub fn check_struct_read(n: i32, want: usize, errno: i32) -> Result<(), SysError> {
    if n <= 0 {
        return Err(SysError::from_errno(errno));
    }
    let got = usize::try_from(n).map_err(|_| SysError::Unknown)?;
    if got == want {
        Ok(())
    } else {
        Err(SysError::LengthMismatch { got, want })
    }
}

/// M1–M4 behind one interface, so callers can be tested with
/// [`fake::FakeProcessInfo`] without touching the OS.
pub trait ProcessInfo: Send + Sync {
    /// M1 (private SPI).
    fn unique_ids(&self, pid: u32) -> Result<UniqueIds, SysError>;
    /// M2.
    fn bsd_info(&self, pid: u32) -> Result<BsdInfo, SysError>;
    /// The start time in seconds, of a process of another account too where
    /// the platform can read that (macOS; M2 alone is refused there).
    fn start_sec(&self, pid: u32) -> Result<u64, SysError> {
        self.bsd_info(pid).map(|b| b.start_sec)
    }
    /// M3: current children of `ppid`. A gone parent gives an empty list
    /// (the OS cannot tell the two apart here).
    fn children(&self, ppid: u32) -> Result<Vec<u32>, SysError>;
    /// M4: every pid on the machine.
    fn all_pids(&self) -> Result<Vec<u32>, SysError>;
}

/// M5 result for one of our own children, read without reaping it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitState {
    /// Still running (only from [`ChildExit::peek`]).
    Running,
    /// Exited with this status; still a zombie, not reaped.
    Exited(i32),
    /// Killed by this signal; still a zombie, not reaped.
    Signaled(i32),
}

/// M5 behind one interface (real: [`Macos`]; tests: [`fake::FakeChildExit`]).
/// Neither call ever reaps: the caller's single `wait()` does that, after
/// every signal it means to send has been sent.
pub trait ChildExit: Send + Sync {
    /// Has our child `pid` exited? Never blocks.
    fn peek(&self, pid: u32) -> Result<ExitState, SysError>;
    /// Block until our child `pid` has exited (`EINTR` is retried). Never
    /// returns [`ExitState::Running`].
    fn wait_exit(&self, pid: u32) -> Result<ExitState, SysError>;
}

/// Turn one `waitid` result into an [`ExitState`]. `si_pid == 0` with
/// `WNOHANG` = still running; any other pid than `pid` is not trusted
/// (a63ab #509: the result counts only for the target).
pub fn exit_state_from(
    pid: u32,
    si_pid: i32,
    si_code: i32,
    si_status: i32,
) -> Result<ExitState, SysError> {
    if si_pid == 0 {
        return Ok(ExitState::Running);
    }
    if u32::try_from(si_pid).ok() != Some(pid) {
        return Err(SysError::Unknown);
    }
    match si_code {
        1 => Ok(ExitState::Exited(si_status)),       // CLD_EXITED
        2 | 3 => Ok(ExitState::Signaled(si_status)), // CLD_KILLED, CLD_DUMPED
        _ => Err(SysError::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errno_classes_are_distinct() {
        assert_eq!(SysError::from_errno(3), SysError::Gone);
        assert_eq!(SysError::from_errno(1), SysError::PermissionDenied);
        assert_eq!(SysError::from_errno(13), SysError::PermissionDenied);
        assert_eq!(SysError::from_errno(0), SysError::Unknown);
        assert_eq!(SysError::from_errno(22), SysError::Os(22));
        assert_eq!(SysError::from_errno(10), SysError::NotChild);
        assert_eq!(SysError::NotChild.tag(), "not_child");
    }

    #[test]
    fn exit_state_counts_only_for_the_asked_pid() {
        assert_eq!(exit_state_from(42, 0, 0, 0), Ok(ExitState::Running));
        assert_eq!(exit_state_from(42, 42, 1, 7), Ok(ExitState::Exited(7)));
        assert_eq!(exit_state_from(42, 42, 2, 9), Ok(ExitState::Signaled(9)));
        assert_eq!(exit_state_from(42, 42, 3, 6), Ok(ExitState::Signaled(6)));
        assert_eq!(exit_state_from(42, 43, 1, 0), Err(SysError::Unknown));
        assert_eq!(exit_state_from(42, -1, 1, 0), Err(SysError::Unknown));
        // stopped / continued / trapped are not exits
        assert_eq!(exit_state_from(42, 42, 5, 19), Err(SysError::Unknown));
    }

    #[test]
    fn struct_read_needs_the_exact_length() {
        assert_eq!(check_struct_read(56, 56, 0), Ok(()));
        assert_eq!(
            check_struct_read(48, 56, 0),
            Err(SysError::LengthMismatch { got: 48, want: 56 })
        );
        assert_eq!(
            check_struct_read(64, 56, 0),
            Err(SysError::LengthMismatch { got: 64, want: 56 })
        );
        assert_eq!(check_struct_read(0, 56, 3), Err(SysError::Gone));
        assert_eq!(
            check_struct_read(-1, 56, 1),
            Err(SysError::PermissionDenied)
        );
        assert_eq!(check_struct_read(0, 56, 0), Err(SysError::Unknown));
    }
}
