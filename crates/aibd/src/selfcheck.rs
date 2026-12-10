//! `aibd selfcheck`: what this build can do on this machine, said plainly.
//!
//! Every row is one capability with one status. Nothing is reported as fine
//! that was not checked here, and nothing that only exists as library code is
//! reported as working (a63ab PLAN-rust-preview, 2026-11-08):
//!
//! - process management: really started and stopped once (contract §6):
//!   `/bin/sh -c 'sleep 30 & wait'` → stop → the stop's own answer. macOS
//!   can never prove a clean stop, so no survivor seen = `unverified`
//!   (reason, e.g. `observed_clean`); a survivor = `failed:tree_not_clean`;
//!   a platform without sessions in this build = `not_wired`;
//! - Windows Job Object (`windows_job`): selfcheck runs aibd's own start-up
//!   step here (J0: `Job::adopt_current`, KILL_ON_JOB_CLOSE, no breakaway) and
//!   reads it back from the kernel (this process listed in the Job, the limit
//!   flags); `ok` only when all of that holds. Sessions run in their own Job
//!   nested in J0, which `process_management` exercises. (Before 1ced7's
//!   Windows run, 11-15, this row said `unverified … not wired` although both
//!   were wired.)
//! - macOS lineage (M1): even when its start-up check passes it only adds
//!   candidates, so it is `unverified`, never "clean" (DECISION-23).
//!
//! The exit code is 1 only when a row `failed`; `unverified`, `unsupported`
//! and `not_wired` are honest answers, not failures.

use crate::config::Config;
use crate::lineage::Lineage;
use crate::platform::session::{SpawnFail, SpawnFn, Spec, Stop, StopStatus};
use crate::platform::ChildReaping;
use std::sync::Arc;
use std::time::Duration;

/// One capability's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Checked here and it failed; the tag is stable (for scripts / metrics).
    Failed(String),
    /// Present, but not proven on this machine (or not provable as clean).
    Unverified,
    /// Does not exist on this platform.
    Unsupported,
    /// Library code exists, nothing in this build uses it yet.
    NotWired,
}

impl Status {
    /// `ok` | `failed:<tag>` | `unverified` | `unsupported` | `not_wired`.
    pub fn label(&self) -> String {
        match self {
            Status::Ok => "ok".into(),
            Status::Failed(tag) => format!("failed:{tag}"),
            Status::Unverified => "unverified".into(),
            Status::Unsupported => "unsupported".into(),
            Status::NotWired => "not_wired".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
    /// Extra facts as key / value (e.g. `wait_mode`), flattened into the JSON.
    pub notes: Vec<(&'static str, String)>,
}

impl Row {
    fn new(name: &'static str, status: Status, detail: impl Into<String>) -> Self {
        Row {
            name,
            status,
            detail: detail.into(),
            notes: Vec::new(),
        }
    }
}

/// A local candidate's label (Andy 12-08 17:3x: 本機候選 = `pv19-r<n>`), set only when such a
/// build is made (`AIBD_LOCAL_LABEL=pv19-r1 cargo build …`). The version itself stays the
/// published one (`CARGO_PKG_VERSION`): the update check orders by it, so the next public
/// preview still reads as newer; the label is shown, never compared.
pub const LOCAL_LABEL: Option<&str> = option_env!("AIBD_LOCAL_LABEL");

/// `aibd 0.2.0-preview.1 macos-aarch64`, and ` pv19-r1` after it on a labelled local build
pub fn version_line() -> String {
    version_line_with(LOCAL_LABEL)
}

fn version_line_with(label: Option<&str>) -> String {
    let base = format!(
        "aibd {} {}-{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    match label {
        Some(l) if !l.is_empty() => format!("{base} {l}"),
        _ => base,
    }
}

/// When this aibd's executable was put in place, RFC 3339 UTC; `None` when the path or its time
/// cannot be read. The page shows it under the version as 「安裝於」 (12-08 18:3x).
/// Mac / Linux: the file's ctime, which the swap's `mv` into place sets; the mtime is when the
/// file was placed beside it first, and `cp -p` keeps even older (r5 showed 15:28Z: 5b560 12-09,
/// aeb5c's ctime). Windows: the mtime.
///
/// On Windows the setup's stamp beside the program ([`crate::winsetup::INSTALLED_AT`]) comes
/// first: when the setup moved this very program in (its SHA-256 is the stamp's). A copy made
/// outside the setup keeps an older mtime there (5b560 12-08). No stamp, or a stamp of another
/// program ⇒ the mtime. Mac / Linux: the ctime only (no stamp).
pub fn installed_at() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    // this program's SHA-256, read once: it cannot change under a running process
    static SHA: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    installed_at_with(&exe, cfg!(windows), &|p| {
        SHA.get_or_init(|| crate::install::sha256_file(p).ok())
            .clone()
    })
}

/// [`installed_at`] for the program `exe`: the setup's stamp first when `stamp` (Windows),
/// then the file's own time ([`installed_at_of`]); `sha_of` is the program's SHA-256.
pub fn installed_at_with(
    exe: &std::path::Path,
    stamp: bool,
    sha_of: &dyn Fn(&std::path::Path) -> Option<String>,
) -> Option<String> {
    if stamp {
        if let Some(secs) = stamped_at(exe, sha_of) {
            return Some(crate::install::rfc3339(secs));
        }
    }
    installed_at_of(exe)
}

/// The setup's stamp beside `exe`: a plain file (not a link), small, ours and naming `exe`.
fn stamped_at(
    exe: &std::path::Path,
    sha_of: &dyn Fn(&std::path::Path) -> Option<String>,
) -> Option<u64> {
    let f = exe.parent()?.join(crate::winsetup::INSTALLED_AT);
    let m = std::fs::symlink_metadata(&f).ok()?;
    if !m.file_type().is_file() || m.len() > crate::winsetup::INSTALLED_AT_MAX {
        return None;
    }
    let text = std::fs::read_to_string(&f).ok()?;
    crate::winsetup::stamp_read(&text, &sha_of(exe)?)
}

/// The file's own put-in-place time: the ctime on Mac / Linux (a rename into place sets it),
/// the mtime on Windows. The ctime also moves when the file's mode, owner or extended
/// attributes change (chmod / chown / xattr, e.g. a quarantine flag cleared): then it shows
/// that later time, never one before the file was put in place (18992 REVIEW r7 N1).
fn installed_at_of(p: &std::path::Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    Some(crate::install::rfc3339(placed_secs(&m)?))
}

#[cfg(unix)]
fn placed_secs(m: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    u64::try_from(m.ctime()).ok()
}

#[cfg(not(unix))]
fn placed_secs(m: &std::fs::Metadata) -> Option<u64> {
    let t = m.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}

/// What [`check_process_management`] saw: the stop, and whether the tree's
/// child had reported it started before the stop (bb7dc #549 3bacd239: a
/// stop that only met the root is not a tree stopped).
#[derive(Debug)]
pub struct Checked {
    pub stop: Stop,
    pub child_started: bool,
    /// The root was still running right before the stop. A tree that had
    /// already ended was not stopped by us: the row cannot say it was
    /// (a9136 11-09, found by the leaf-ends-at-once knife).
    pub tree_running: bool,
}

/// How long the check waits for its child to report it started.
pub const CHILD_WAIT: Duration = Duration::from_secs(3);

/// The check tree: a shell that starts `sleep`, then writes the child's pid
/// to the marker file (`$1`) and waits.
pub const CHECK_SCRIPT: &str = "sleep 30 & echo $! > \"$1\"; wait";

/// Start one small tree (a shell with a child) and stop it, the way a
/// session is started and stopped: the stop comes only once the child has
/// reported it started, or after [`CHILD_WAIT`] (then `child_started` is
/// false and the row cannot say a tree was stopped). Blocks at most about
/// 3 s + 2 s + the stop's checks.
pub fn check_process_management(
    spawn: SpawnFn,
    lineage: Option<Arc<Lineage>>,
) -> Result<Checked, SpawnFail> {
    use crate::platform::lifecycle::{CheckTree, Current, Lifecycle, Step};
    match <Current as Lifecycle>::check_tree() {
        Step::Done(CheckTree::Shell(script)) => check_tree(spawn, lineage, script, CHILD_WAIT),
        // aibd itself (Windows): the same handshake, through the same spawn
        Step::Done(CheckTree::SelfExec) => match std::env::current_exe() {
            Ok(exe) => check_argv(
                spawn,
                lineage,
                vec![
                    exe.to_string_lossy().into_owned(),
                    crate::platform::check_tree::ROOT_ARG.into(),
                ],
                CHILD_WAIT,
            ),
            Err(_) => Err(SpawnFail {
                tag: "current_exe_unreadable".into(),
                left_running: None,
            }),
        },
        // The check tree is a POSIX shell (`/bin/sh`): started on Windows it
        // would fail as `enoent` and turn the row (and selfcheck's exit code)
        // red for a missing check, not a broken process manager. Not started
        // at all: `not_wired` until a Windows check tree exists (a9136, #554).
        Step::Unsupported { .. } | Step::NotApplicable { .. } => {
            let _ = (spawn, lineage);
            Err(SpawnFail {
                tag: NO_CHECK_TREE.into(),
                left_running: None,
            })
        }
    }
}

/// [`check_process_management`]'s tag on a platform with no check tree yet.
pub const NO_CHECK_TREE: &str = "no_check_tree";

/// [`check_process_management`] with the script and the wait given (tests:
/// a script whose child never starts).
#[doc(hidden)]
pub fn check_tree(
    spawn: SpawnFn,
    lineage: Option<Arc<Lineage>>,
    script: &str,
    wait: Duration,
) -> Result<Checked, SpawnFail> {
    check_argv(
        spawn,
        lineage,
        vec!["/bin/sh".into(), "-c".into(), script.into(), "sh".into()],
        wait,
    )
}

/// Start `argv` + the marker path as the check tree and stop it once its
/// child wrote its pid to the marker, or after `wait`.
#[doc(hidden)]
pub fn check_argv(
    spawn: SpawnFn,
    lineage: Option<Arc<Lineage>>,
    mut argv: Vec<String>,
    wait: Duration,
) -> Result<Checked, SpawnFail> {
    // One number per check, never per process: two checks in one process (tests
    // run in parallel threads) must not share a marker or a session id. The
    // clock alone is not enough: macOS reads it in microseconds, and two checks
    // started in the same microsecond read each other's marker (#745 CI).
    static CHECKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let marker = std::env::temp_dir().join(format!(
        "aibd-selfcheck-{}-{n}-{}.child",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let _ = std::fs::remove_file(&marker);
    // One session id per check, never per process: the stop's marker sweep
    // (ADR 0004 layer 3) adopts every process carrying `AIBD_SESSION=<id>`,
    // so two checks sharing an id would stop each other's trees (#579 CI:
    // a concurrent test's stop took this tree's background child).
    let spec = Spec {
        id: format!("selfcheck-{}-{n}", std::process::id()),
        argv: {
            argv.push(marker.to_string_lossy().into_owned());
            argv
        },
        cwd: std::env::temp_dir(),
        env: Vec::new(),
        pass: Vec::new(),
        input: false,
    };
    let mut run = spawn(&spec, lineage)?;
    let started = || {
        std::fs::read_to_string(&marker)
            .ok()
            .is_some_and(|s| s.trim().parse::<u32>().is_ok())
    };
    let op = crate::timers::SELFCHECK_CHILD_WAIT.begin(Some(std::time::Instant::now() + wait));
    let mut child_started = started();
    while !child_started && op.tick() {
        child_started = started();
    }
    drop(op);
    let tree_running = matches!(run.try_exit(), Ok(None));
    // stopped whatever the handshake said: never leave the check tree behind
    let stop = run.stop(Duration::from_secs(2));
    let _ = std::fs::remove_file(&marker);
    Ok(Checked {
        stop,
        child_started,
        tree_running,
    })
}

/// The `process_management` row from [`check_process_management`]'s answer.
pub fn process_row(r: &Result<Checked, SpawnFail>) -> Row {
    const N: &str = "process_management";
    match r {
        Err(f) if f.tag == "unsupported_platform" => Row::new(
            N,
            Status::NotWired,
            "sessions are not available on this platform in this build",
        ),
        Err(f) if f.tag == NO_CHECK_TREE => Row::new(
            N,
            Status::NotWired,
            "this build has no check tree for this platform yet: the process manager was not exercised",
        ),
        Err(f) => {
            let mut row = Row::new(
                N,
                Status::Failed(if f.left_running.is_some() {
                    "spawn_left_running".into()
                } else {
                    "spawn_failed".into()
                }),
                format!("could not start the check tree: {}", f.tag),
            );
            row.notes.push(("tag", f.tag.clone()));
            row
        }
        Ok(Checked { stop, .. })
            if !stop.survivors.is_empty() || stop.status == StopStatus::TreeNotClean =>
        {
            let mut row = Row::new(
                N,
                Status::Failed("tree_not_clean".into()),
                format!(
                    "started and stopped a tree of {}: {} still running",
                    stop.tree_size,
                    stop.survivors.len()
                ),
            );
            row.notes
                .push(("survivors", stop.survivors.len().to_string()));
            row
        }
        // only the root was there to stop: not a tree stopped (bb7dc #549)
        Ok(Checked {
            child_started: false,
            stop,
            ..
        }) => {
            let mut row = Row::new(
                N,
                Status::Unverified,
                format!(
                    "the check tree's child did not report it started within {} s: \
                     only the root was stopped (tree of {}), not a tree",
                    CHILD_WAIT.as_secs(),
                    stop.tree_size
                ),
            );
            row.notes.push(("reason", "child_not_started".to_string()));
            row
        }
        // the tree had ended on its own before the stop: nothing was stopped
        Ok(Checked {
            tree_running: false,
            stop,
            ..
        }) => {
            let mut row = Row::new(
                N,
                Status::Unverified,
                format!(
                    "the check tree ended on its own before the stop (tree of {}): \
                     the process manager did not stop it",
                    stop.tree_size
                ),
            );
            row.notes
                .push(("reason", "tree_ended_before_stop".to_string()));
            row
        }
        Ok(Checked { stop, .. }) => match &stop.status {
            StopStatus::Clean => Row::new(
                N,
                Status::Ok,
                format!(
                    "started and stopped a tree of {}: proven clean",
                    stop.tree_size
                ),
            ),
            StopStatus::Unverified(reason) => {
                let mut row = Row::new(
                    N,
                    Status::Unverified,
                    format!(
                        "started and stopped a tree of {}: no survivor seen, not provable as clean ({reason})",
                        stop.tree_size
                    ),
                );
                row.notes.push(("reason", reason.clone()));
                row
            }
            // handled above
            StopStatus::TreeNotClean => Row::new(N, Status::Failed("tree_not_clean".into()), ""),
        },
    }
}

/// What the J0 check saw (Windows, [`check_j0`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum J0Seen {
    /// This process joined a new Job; what the kernel then said about it.
    Joined {
        /// This process is in the Job's process list (`IsProcessInJob`).
        listed: bool,
        /// The Job has `KILL_ON_JOB_CLOSE`.
        kill_on_close: bool,
        /// The Job lets a process break away (must not).
        breakaway: bool,
    },
    /// Creating, joining or reading the Job failed (tag).
    Failed(String),
}

/// Run aibd's start-up J0 step in this process (`Job::adopt_current`, the call
/// `main` makes before it serves) and read the Job back. The Job is returned
/// with the answer and must never be dropped while this process still has
/// work to do: dropping it closes J0 and KILL_ON_JOB_CLOSE ends this process
/// (`aibd selfcheck` forgets it; the OS closes it at exit).
#[cfg(windows)]
pub fn check_j0() -> (J0Seen, Option<aib_sys::job::Job>) {
    use aib_sys::job::{Job, BREAKAWAY_FLAGS, LIMIT_FLAGS};
    let j0 = match Job::adopt_current() {
        Ok(j) => j,
        Err(e) => return (J0Seen::Failed(e.tag().to_owned()), None),
    };
    let me = std::process::id();
    let seen = match (j0.members(), j0.limit_flags()) {
        (Ok(m), Ok(flags)) => J0Seen::Joined {
            listed: m.iter().any(|m| m.pid == me),
            kill_on_close: flags & LIMIT_FLAGS == LIMIT_FLAGS,
            breakaway: flags & BREAKAWAY_FLAGS != 0,
        },
        (Err(e), _) | (_, Err(e)) => J0Seen::Failed(e.tag().to_owned()),
    };
    (seen, Some(j0))
}

/// The `windows_job` row (`j0`: [`check_j0`]'s answer, `None` = not run).
pub fn job_row(os: &str, j0: Option<&J0Seen>) -> Row {
    const N: &str = "windows_job";
    if os != "windows" {
        return Row::new(N, Status::Unsupported, "Windows only");
    }
    let fail = |tag: &str, detail: &str| Row::new(N, Status::Failed(tag.into()), detail);
    match j0 {
        None => Row::new(
            N,
            Status::Unverified,
            "aibd's start-up Job (J0) was not checked by this run",
        ),
        Some(J0Seen::Failed(tag)) => {
            let mut row = fail(
                "j0_failed",
                "could not put this process in a Job: aibd refuses to start the same way (DECISION-21)",
            );
            row.notes.push(("tag", tag.clone()));
            row
        }
        Some(J0Seen::Joined { listed: false, .. }) => fail(
            "j0_not_listed",
            "joined a Job, but the kernel does not list this process in it",
        ),
        Some(J0Seen::Joined {
            kill_on_close: false,
            ..
        }) => fail(
            "j0_no_kill_on_close",
            "the Job has no KILL_ON_JOB_CLOSE: sessions would outlive aibd",
        ),
        Some(J0Seen::Joined {
            breakaway: true, ..
        }) => fail(
            "j0_breakaway",
            "the Job lets processes break away: a session could leave it",
        ),
        Some(J0Seen::Joined { .. }) => Row::new(
            N,
            Status::Ok,
            "aibd's start-up step ran here: this process joined its own Job (J0) with \
             KILL_ON_JOB_CLOSE and no breakaway, read back from the kernel; aibd does the same \
             before it serves and refuses to start without it. Each session runs in its own Job \
             nested in J0 (process_management above started and stopped one)",
        ),
    }
}

/// All rows, from what was looked up (injected so tests never touch the real
/// environment or start a child; `process` is [`process_row`], `j0` is
/// [`check_j0`]'s answer on Windows).
pub fn rows(
    config: Result<Config, String>,
    lineage: &Lineage,
    reaping: &ChildReaping,
    os: &str,
    process: Row,
    j0: Option<&J0Seen>,
) -> Vec<Row> {
    let mut out = vec![Row::new("version", Status::Ok, version_line())];
    out.push(match config {
        Ok(c) => Row::new(
            "config",
            Status::Ok,
            format!(
                "bind {} (loopback only), data dir {}",
                c.bind,
                c.data_dir.display()
            ),
        ),
        Err(e) => Row::new("config", Status::Failed("config".into()), e),
    });
    out.push(lineage_row(lineage, os));
    out.push(reaping_row(reaping));
    out.push(process);
    out.push(job_row(os, j0));
    out
}

fn lineage_row(lineage: &Lineage, os: &str) -> Row {
    if os != "macos" {
        return Row::new("lineage_m1", Status::Unsupported, "macOS only");
    }
    let sc = lineage.selfcheck_status();
    if lineage.enabled() {
        Row::new(
            "lineage_m1",
            Status::Unverified,
            "start-up check passed; lineage only adds candidates and is never reported clean (DECISION-23)",
        )
    } else {
        let tag = sc.strip_prefix("failed:").unwrap_or(sc);
        Row::new(
            "lineage_m1",
            Status::Failed(tag.to_owned()),
            "start-up check failed: lineage is off until restart",
        )
    }
}

fn reaping_row(r: &ChildReaping) -> Row {
    let mut row = match r {
        ChildReaping::Keeps(_) => Row::new(
            "sigchld",
            Status::Ok,
            "exited children stay until reaped (ADR 0008 rule 3)",
        ),
        ChildReaping::AutoReaps(_) => Row::new(
            "sigchld",
            Status::Unverified,
            "inherited: the kernel reaps children at once; the server resets it to default when it starts, this check does not",
        ),
        ChildReaping::Unreadable(tag) => Row::new(
            "sigchld",
            Status::Failed(format!("sigchld:{tag}")),
            "could not read the SIGCHLD disposition",
        ),
        ChildReaping::Unsupported => Row::new("sigchld", Status::Unsupported, "POSIX only"),
    };
    if let ChildReaping::Keeps(s) | ChildReaping::AutoReaps(s) = r {
        row.notes.push(("disposition", (*s).to_owned()));
    }
    row
}

/// pv16 (3e53b RULING-pv16-orphans 題 2): `seat_reaper`, Linux only. `ok` when a seat's reaper
/// can make itself the child subreaper; else `unverified` with a fixed reason code: seats
/// still open (never blocked), but what they leave behind goes to init and a stop is never
/// claimed clean. `probe` is [`crate::platform::reaper::probe`]'s answer (`None` off Linux).
pub fn seat_reaper_row(os: &str, probe: Option<Result<(), String>>) -> Row {
    match (os, probe) {
        ("linux", Some(Ok(()))) => Row::new("seat_reaper", Status::Ok, "on"),
        ("linux", Some(Err(why))) => {
            Row::new("seat_reaper", Status::Unverified, format!("off:{why}"))
        }
        _ => Row::new("seat_reaper", Status::Unsupported, "Linux only"),
    }
}

/// PID 1 names known to reap every orphan (f163c L1 on 22945703f5: a shell as PID 1 reaps none).
const KNOWN_INITS: [&str; 8] = [
    "init",
    "systemd",
    "tini",
    "docker-init",
    "dumb-init",
    "catatonit",
    "s6-svscan",
    "runit",
];

/// pv16 (3e53b RULING-pv16-orphans 題 3 甲): `pid1_no_init`, Linux only. selfcheck is not the
/// server, so it reads the name of this system's PID 1 (`/proc/1/comm`, given as `pid1_comm`).
/// `ok` only for a known init; aibd itself, a shell or anything else there may reap no orphans
/// (a container started without `--init`) ⇒ `unverified` with what to do. The name is never
/// printed. Nothing changes how aibd runs.
pub fn pid1_row(os: &str, pid1_comm: Option<&str>) -> Row {
    const NAME: &str = "pid1_no_init";
    if os != "linux" {
        return Row::new(NAME, Status::Unsupported, "Linux only");
    }
    match pid1_comm.map(str::trim) {
        Some(n) if KNOWN_INITS.contains(&n) => Row::new(NAME, Status::Ok, "PID 1 is an init"),
        Some("aibd") => Row::new(
            NAME,
            Status::Unverified,
            "aibd is PID 1 with no init: what stopped seats leave behind is never reaped; start the container with --init",
        ),
        Some(_) => Row::new(
            NAME,
            Status::Unverified,
            "PID 1 is not a known init: what stopped seats leave behind may never be reaped; start the container with --init",
        ),
        None => Row::new(NAME, Status::Unverified, "PID 1 could not be read"),
    }
}

/// a20: the pairing row, from `AIBD_PAIRING` **in the environment selfcheck runs in**,
/// not the running aibd's, which a service may have started with another value (5d33a
/// REVIEW-pweak L1); the row says so (`source=this_shell`). A weak pairing is `unverified`
/// with the plain sentence; it never fails the check.
/// `os`: the system this aibd runs on (`std::env::consts::OS`); on Windows and macOS an unset
/// value is the owner's Hello / fingerprint ([`crate::pairing::ConfirmChannel::from_env_here`]).
pub fn pairing_row(env_value: Option<&str>, os: &str) -> Row {
    use crate::pairing::ConfirmChannel;
    let windows = os == "windows";
    let ch = ConfirmChannel::from_env_here(env_value, crate::pairing::presence_os(os));
    let mut row = match ch {
        ConfirmChannel::Off => Row::new("pairing", Status::Ok, "off"),
        // the owner's fingerprint / Windows Hello, never the weak y (f163c / 3e53b N1)
        ConfirmChannel::TouchId => Row::new(
            "pairing",
            Status::Ok,
            if windows { "Windows Hello" } else { "Touch ID" },
        ),
        ConfirmChannel::TerminalUnverified => Row::new(
            "pairing",
            Status::Unverified,
            "WEAK pairing on: answering y in the terminal only means this account on this machine agreed, not the person (an AI on the same account can answer); it ends when Windows Hello / Touch ID pairing lands",
        ),
    };
    if let Some(m) = ch.method() {
        row.notes.push(("method", m.to_owned()));
    }
    row.notes.push(("source", "this_shell".to_owned()));
    row
}

/// web-live (3e53b PRE-READ-web-live r1, L1 on f2919c14): every selfcheck has this row with
/// `web_live` = `true` / `false`; the release smoke wants rc 0, JSON, and exactly `false`, and
/// stops on anything else (a crash, an empty answer, another shape).
pub fn web_live_row(on: bool) -> Row {
    let mut row = if on {
        Row::new(
            "web_live",
            Status::Unverified,
            "DEV build: page files may be read from a folder (AIBD_WEB_LIVE or <data>/web-live); anything that can write that folder changes the built-in page; never ship this build",
        )
    } else {
        Row::new("web_live", Status::Ok, "off")
    };
    row.notes.push(("web_live", on.to_string()));
    row
}

/// The no-window starter this aibd carries (ebab8 15:06; f163c R1, 3e53b 15:05 point 4): every
/// selfcheck has this row; `starter_kind` is `real` or `none`, `starter_sha256` the SHA-256 fixed
/// at build. The release checks a Windows build says `real` with the SHA-256 of the starter it
/// ships beside it; elsewhere `none` is what is expected (nothing to start that way). A Windows
/// build carrying `none` cannot install, so it is not ok there.
pub fn starter_row(s: &crate::winstart::Starter, windows: bool) -> Row {
    let real = crate::winstart::usable(s).is_ok();
    let mut row = match (windows, real) {
        (true, true) | (false, false) => Row::new("starter", Status::Ok, s.kind),
        (true, false) => Row::new(
            "starter",
            Status::Unverified,
            "this Windows build carries no usable aib-start.exe: its setup installs nothing (a build without AIB_START_EXE; never ship it)",
        ),
        (false, true) => Row::new("starter", Status::Ok, "carried, not used here"),
    };
    row.notes.push(("starter_kind", s.kind.to_owned()));
    row.notes.push(("starter_sha256", s.sha256.to_owned()));
    row
}

/// What sits where the setup puts the no-window starter (`<LocalAppData>\AIB\aib-start.exe`), as
/// [`read_installed`] finds it (08de5 第 4 段 third commit; ebab8 21:42, 3e53b / c2f0b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnDisk {
    /// The install folder is not known here (the OS gave no LocalAppData).
    Unknown,
    Absent,
    /// A link (or other non-file) stands there; it is not followed or read.
    NotAFile,
    Unreadable(String),
    /// The file's SHA-256.
    File(String),
}

/// Read what is at `p` without following a link there: a link (or anything but a plain file)
/// is [`OnDisk::NotAFile`], never read. Read only; nothing is written or fixed.
pub fn read_installed(p: &std::path::Path) -> OnDisk {
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return OnDisk::Absent,
        Err(e) => return OnDisk::Unreadable(e.kind().to_string()),
    };
    if !meta.file_type().is_file() {
        return OnDisk::NotAFile;
    }
    match std::fs::read(p) {
        // looked at again after the read: a link put there meanwhile is not taken as the file
        Ok(b) if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file()) => {
            OnDisk::File(crate::winstart::sha256_hex(&b))
        }
        Ok(_) => OnDisk::NotAFile,
        Err(e) => OnDisk::Unreadable(e.kind().to_string()),
    }
}

/// The installed no-window starter against the one this aibd carries (08de5 第 4 段 third
/// commit). `aibd update` does not replace it on Windows (it refuses there) and the setup does
/// (place_starter); an aibd.exe swapped in by hand leaves the older starter beside it, and this
/// row says so. It is a reminder, not a guard: the same user can replace either file (3e53b);
/// anything but the carried file says to run the setup again. Off Windows: unsupported.
pub fn starter_installed_row(s: &crate::winstart::Starter, on_disk: &OnDisk, windows: bool) -> Row {
    const N: &str = "starter_installed";
    const AGAIN: &str =
        "run aibd.exe setup again to put the aib-start.exe this aibd carries beside it";
    if !windows {
        return Row::new(N, Status::Unsupported, "Windows only");
    }
    let want = s.sha256.to_ascii_lowercase();
    let mut row = match on_disk {
        OnDisk::File(got) if *got == want => Row::new(N, Status::Ok, "the one this aibd carries"),
        OnDisk::File(got) => {
            let mut r = Row::new(
                N,
                Status::Unverified,
                format!("aib-start.exe beside aibd.exe is not the one this aibd carries: {AGAIN}"),
            );
            r.notes.push(("installed_sha256", got.clone()));
            r
        }
        OnDisk::Absent => Row::new(N, Status::Unverified, format!("no aib-start.exe beside aibd.exe: {AGAIN}")),
        OnDisk::NotAFile => Row::new(
            N,
            Status::Unverified,
            "aib-start.exe beside aibd.exe is not a plain file (a link?); not read. The setup refuses a link there: remove it, then run aibd.exe setup again",
        ),
        OnDisk::Unreadable(e) => Row::new(N, Status::Unverified, format!("aib-start.exe beside aibd.exe could not be read ({e})")),
        OnDisk::Unknown => Row::new(N, Status::Unverified, "the install folder is not known here (no LocalAppData from the OS)"),
    };
    row.notes.push(("starter_sha256", want));
    row
}

/// 1 when any row failed, else 0.
pub fn exit_code(rows: &[Row]) -> u8 {
    u8::from(rows.iter().any(|r| matches!(r.status, Status::Failed(_))))
}

/// One line per row: `name  status  detail [k=v ...]`, then a summary line.
pub fn render_text(rows: &[Row]) -> String {
    let mut s = String::new();
    for r in rows {
        s.push_str(&format!(
            "{:<20} {:<12} {}",
            r.name,
            r.status.label(),
            r.detail
        ));
        for (k, v) in &r.notes {
            s.push_str(&format!(" {k}={v}"));
        }
        s.push('\n');
    }
    let count = |f: fn(&Status) -> bool| rows.iter().filter(|r| f(&r.status)).count();
    s.push_str(&format!(
        "summary: {} ok, {} failed, {} unverified, {} not wired, {} unsupported{}\n",
        count(|s| *s == Status::Ok),
        count(|s| matches!(s, Status::Failed(_))),
        count(|s| *s == Status::Unverified),
        count(|s| *s == Status::NotWired),
        count(|s| *s == Status::Unsupported),
        if count(|s| *s != Status::Ok && *s != Status::Unsupported) > 0 {
            " (not a clean bill: read the rows above)"
        } else {
            ""
        },
    ));
    s
}

/// `[{name, status, detail, ...notes}]`
pub fn render_json(rows: &[Row]) -> serde_json::Value {
    serde_json::Value::Array(
        rows.iter()
            .map(|r| {
                let mut m = serde_json::Map::new();
                m.insert("name".into(), r.name.into());
                m.insert("status".into(), r.status.label().into());
                m.insert("detail".into(), r.detail.clone().into());
                for (k, v) in &r.notes {
                    m.insert((*k).into(), v.clone().into());
                }
                serde_json::Value::Object(m)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    /// A local candidate's label is shown after the platform; the version itself is unchanged,
    /// so the update check still reads it (and a later public preview reads as newer).
    #[test]
    fn a_local_label_follows_the_version_line_and_leaves_the_version_alone() {
        let plain = super::version_line_with(None);
        assert_eq!(super::version_line_with(Some("")), plain);
        assert_eq!(
            super::version_line_with(Some("pv19-r1")),
            format!("{plain} pv19-r1")
        );
        let ver = plain.split(' ').nth(1).unwrap();
        assert_eq!(ver, env!("CARGO_PKG_VERSION"));
        let cur = crate::update_check::parse(ver).expect("the version still parses");
        // the next public preview after this one (main is at preview.19 itself, so a fixed
        // "preview.19" no longer reads as newer)
        let (head, n) = ver.rsplit_once('.').expect("the version ends in .<n>");
        let n: u32 = n.parse().expect("the version's last part is a number");
        let later = format!("{head}.{}", n + 1);
        let next = crate::update_check::parse(&later).unwrap();
        assert!(next > cur, "{later} must read as newer than {ver}");
    }

    /// 「安裝於」 is when the file was put in place: on Mac / Linux its ctime, which a rename into
    /// place sets (an older mtime kept by `cp -p` is not it: r5 showed 15:28Z, 5b560 12-09); on
    /// Windows its mtime. A path that is not there is `None`, not a made-up time.
    #[test]
    fn installed_at_is_when_the_file_was_put_in_place_or_none() {
        let d = tempfile::tempdir().unwrap();
        let placed = d.path().join("aibd.new");
        let f = std::fs::File::create(&placed).unwrap();
        // placed with an older mtime: 2026-12-08T10:23:45Z
        let t = std::time::UNIX_EPOCH + Duration::from_secs(1_796_725_425);
        f.set_modified(t).unwrap();
        drop(f);
        let p = d.path().join("aibd");
        std::fs::rename(&placed, &p).unwrap();
        let got = super::installed_at_of(&p);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_ne!(
                got.as_deref(),
                Some("2026-12-08T10:23:45Z"),
                "reason: kept_mtime_shown"
            );
            let c = u64::try_from(std::fs::metadata(&p).unwrap().ctime()).unwrap();
            assert_eq!(
                got.as_deref(),
                Some(crate::install::rfc3339(c).as_str()),
                "reason: not_the_ctime"
            );
        }
        #[cfg(not(unix))]
        assert_eq!(got.as_deref(), Some("2026-12-08T10:23:45Z"));
        assert_eq!(super::installed_at_of(&d.path().join("missing")), None);
        assert!(
            super::installed_at().is_some(),
            "the test binary's own time reads"
        );
    }

    /// 5b560 12-08: on Windows the setup's stamp comes first, only when it names this very
    /// program; Mac / Linux read the file's own time only (the ctime), stamp or not.
    #[test]
    fn the_setup_stamp_comes_first_on_windows_only_for_this_program() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("aibd.exe");
        let f = std::fs::File::create(&exe).unwrap();
        // the file's mtime: 2026-12-08T10:23:45Z
        f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_796_725_425))
            .unwrap();
        drop(f);
        let sha = "ab".repeat(32);
        let mine = |_: &std::path::Path| Some("ab".repeat(32));
        // the file's own time: the mtime on Windows, the ctime on Mac / Linux
        let own = super::installed_at_of(&exe);
        let mtime = own.as_deref();
        let stamp = d.path().join(crate::winsetup::INSTALLED_AT);
        // no stamp: the mtime
        assert_eq!(
            super::installed_at_with(&exe, true, &mine).as_deref(),
            mtime
        );
        // the setup's stamp for this program (2026-12-08T11:00:00Z)
        std::fs::write(&stamp, crate::winsetup::stamp_text(1_796_727_600, &sha)).unwrap();
        assert_eq!(
            super::installed_at_with(&exe, true, &mine).as_deref(),
            Some("2026-12-08T11:00:00Z"),
            "reason: stamp_not_first"
        );
        // Mac / Linux: unchanged, the mtime
        assert_eq!(
            super::installed_at_with(&exe, false, &mine).as_deref(),
            mtime,
            "reason: stamp_read_off_windows"
        );
        // another program's stamp, or a program that cannot be read: the mtime
        let other = |_: &std::path::Path| Some("cd".repeat(32));
        assert_eq!(
            super::installed_at_with(&exe, true, &other).as_deref(),
            mtime
        );
        let unread = |_: &std::path::Path| None;
        assert_eq!(
            super::installed_at_with(&exe, true, &unread).as_deref(),
            mtime
        );
        // larger than a stamp can be: not read
        let mut big = crate::winsetup::stamp_text(1_796_727_600, &sha);
        big.push_str(&" ".repeat(crate::winsetup::INSTALLED_AT_MAX as usize));
        std::fs::write(&stamp, &big).unwrap();
        assert_eq!(
            super::installed_at_with(&exe, true, &mine).as_deref(),
            mtime,
            "reason: big_stamp_read"
        );
        // exactly the largest size: read
        let mut edge = crate::winsetup::stamp_text(1_796_727_600, &sha);
        let pad = crate::winsetup::INSTALLED_AT_MAX as usize - edge.len();
        edge.push_str(&" ".repeat(pad));
        std::fs::write(&stamp, &edge).unwrap();
        assert_eq!(
            super::installed_at_with(&exe, true, &mine).as_deref(),
            Some("2026-12-08T11:00:00Z"),
            "reason: edge_stamp_unread"
        );
        // a folder where the stamp goes: the mtime
        std::fs::remove_file(&stamp).unwrap();
        std::fs::create_dir(&stamp).unwrap();
        assert_eq!(
            super::installed_at_with(&exe, true, &mine).as_deref(),
            mtime
        );
        std::fs::remove_dir(&stamp).unwrap();
        // a link to a good stamp: not read (Unix here; Windows links need a right)
        #[cfg(unix)]
        {
            let real = d.path().join("real.json");
            std::fs::write(&real, crate::winsetup::stamp_text(1_796_727_600, &sha)).unwrap();
            std::os::unix::fs::symlink(&real, &stamp).unwrap();
            assert_eq!(
                super::installed_at_with(&exe, true, &mine).as_deref(),
                mtime,
                "reason: link_stamp_read"
            );
        }
    }

    /// pv16 (3e53b RULING-pv16-orphans 題 2 / 3 甲): neither row ever fails the check; off
    /// and PID 1 = aibd are `unverified` with a fixed code, never a path or pid.
    #[test]
    fn the_reaper_and_pid1_rows_say_off_or_pid1_and_never_fail() {
        let on = seat_reaper_row("linux", Some(Ok(())));
        assert_eq!((on.status.clone(), on.detail.as_str()), (Status::Ok, "on"));
        let off = seat_reaper_row("linux", Some(Err("subreaper:EPERM".into())));
        assert_eq!(off.status, Status::Unverified, "reason: off_not_unverified");
        assert_eq!(off.detail, "off:subreaper:EPERM");
        assert_eq!(seat_reaper_row("macos", None).status, Status::Unsupported);
        let pid1 = pid1_row("linux", Some("aibd\n"));
        assert_eq!(
            pid1.status,
            Status::Unverified,
            "reason: pid1_aibd_not_flagged"
        );
        assert!(pid1.detail.contains("--init"), "{}", pid1.detail);
        assert_eq!(pid1_row("linux", Some("tini\n")).status, Status::Ok);
        assert_eq!(pid1_row("linux", Some("systemd\n")).status, Status::Ok);
        // f163c L1: a shell as PID 1 (a plain container) reaps no orphans either
        for sh in ["bash\n", "sh\n"] {
            let r = pid1_row("linux", Some(sh));
            assert_eq!(r.status, Status::Unverified, "reason: shell_pid1_ok {sh}");
            assert!(
                r.detail.contains("--init") && !r.detail.contains("bash"),
                "{}",
                r.detail
            );
        }
        assert_eq!(pid1_row("linux", None).status, Status::Unverified);
        assert_eq!(
            pid1_row("windows", Some("aibd")).status,
            Status::Unsupported
        );
        assert_eq!(
            exit_code(&[on, off, pid1]),
            0,
            "reason: a_row_failed_the_check"
        );
    }

    #[test]
    fn the_pairing_row_names_a_weak_pairing_and_never_fails() {
        let off = pairing_row(None, "linux");
        assert_eq!(off.detail, "off");
        // f163c / 3e53b N1 (c2904f8cfa): the row names the channel this aibd really uses; on
        // Windows an unset value is Hello, and Touch ID / Hello is never called off or weak
        let hello = pairing_row(None, "windows");
        assert_eq!(
            (hello.status.clone(), hello.detail.as_str()),
            (Status::Ok, "Windows Hello")
        );
        let touch = pairing_row(Some("touchid"), "linux");
        assert_eq!(
            (touch.status.clone(), touch.detail.as_str()),
            (Status::Ok, "Touch ID")
        );
        // ebab8 11-28 18:42: a Mac with nothing set says Touch ID, not off
        let mac = pairing_row(None, "macos");
        assert_eq!(
            (mac.status.clone(), mac.detail.as_str()),
            (Status::Ok, "Touch ID"),
            "reason: mac_unset_row_off"
        );
        assert_eq!(pairing_row(Some("off"), "windows").detail, "off");
        assert_eq!(pairing_row(Some("off"), "macos").detail, "off");
        assert_eq!((off.name, off.status.clone()), ("pairing", Status::Ok));
        let asked = pairing_row(Some("terminal-unverified"), "windows");
        // a20 r3b: weak and named so on every platform
        assert_eq!(asked.status, Status::Unverified);
        assert!(asked.detail.contains("not the person"), "{}", asked.detail);
        assert_eq!(asked.notes[0], ("method", "terminal_y".to_owned()));
        // 5d33a L1: the row never passes for the running aibd's setting
        let src = ("source", "this_shell".to_owned());
        assert_eq!(asked.notes.last(), Some(&src));
        assert_eq!(off.notes.last(), Some(&src));
        assert_eq!(exit_code(&[asked]), 0);
    }

    use super::*;
    use std::path::PathBuf;

    const K: ChildReaping = ChildReaping::Keeps("default");

    fn cfg() -> Result<Config, String> {
        Config::from_lookup(|_| None, Some(PathBuf::from("/tmp/aibd-x"))).map_err(|e| e.to_string())
    }

    fn nw() -> Row {
        process_row(&fail("unsupported_platform", None))
    }

    fn status_of(rows: &[Row], name: &str) -> String {
        rows.iter()
            .find(|r| r.name == name)
            .map(|r| r.status.label())
            .unwrap_or_default()
    }

    #[test]
    fn macos_lineage_that_passed_is_unverified_never_ok() {
        let l = Lineage::from_selfcheck(
            std::sync::Arc::new(aib_sys::fake::FakeProcessInfo::default()),
            Ok(()),
        );
        let rows = rows(cfg(), &l, &K, "macos", nw(), None);
        assert_eq!(status_of(&rows, "lineage_m1"), "unverified");
        assert_eq!(exit_code(&rows), 0);
        assert!(render_text(&rows).contains("not a clean bill"));
    }

    #[test]
    fn a_failed_lineage_check_is_failed_with_its_tag_and_exit_1() {
        let l = Lineage::disabled("failed:child_ppid");
        let rows = rows(cfg(), &l, &K, "macos", nw(), None);
        assert_eq!(status_of(&rows, "lineage_m1"), "failed:child_ppid");
        assert_eq!(exit_code(&rows), 1);
    }

    /// A stop of a tree whose child reported it started.
    fn stop(status: StopStatus, survivors: Vec<u32>) -> Checked {
        Checked {
            stop: Stop {
                status,
                survivors,
                tree_size: 2,
                signals: Vec::new(),
                blind_spots: Vec::new(),
                candidates: Default::default(),
            },
            child_started: true,
            tree_running: true,
        }
    }

    fn fail(tag: &str, left: Option<u32>) -> Result<Checked, SpawnFail> {
        Err(SpawnFail {
            tag: tag.into(),
            left_running: left,
        })
    }

    /// contract §6: the row is the stop's own answer, never better.
    #[test]
    fn process_management_reports_the_real_stop_never_better() {
        let un = |r: &str| StopStatus::Unverified(r.into());
        let label = |r: Result<Checked, SpawnFail>| process_row(&r).status.label();
        assert_eq!(label(Ok(stop(un("observed_clean"), vec![]))), "unverified");
        assert_eq!(
            process_row(&Ok(stop(un("observed_clean"), vec![]))).notes,
            vec![("reason", "observed_clean".to_string())]
        );
        assert_eq!(
            label(Ok(stop(un("candidates_unreadable"), vec![]))),
            "unverified"
        );
        // a survivor fails the row whatever the status says
        assert_eq!(
            label(Ok(stop(un("observed_clean"), vec![7]))),
            "failed:tree_not_clean"
        );
        assert_eq!(
            label(Ok(stop(StopStatus::TreeNotClean, vec![]))),
            "failed:tree_not_clean"
        );
        assert_eq!(label(Ok(stop(StopStatus::Clean, vec![]))), "ok");
        assert_eq!(label(fail("unsupported_platform", None)), "not_wired");
        assert_eq!(label(fail(NO_CHECK_TREE, None)), "not_wired");
        assert_eq!(label(fail("enoent", None)), "failed:spawn_failed");
        assert_eq!(label(fail("os_1", Some(9))), "failed:spawn_left_running");
    }

    /// Without a check tree for the platform the spawn is never called
    /// (Windows has one since a9136 11-09: aibd itself).
    #[cfg(not(any(unix, windows)))]
    #[test]
    fn no_check_tree_is_not_wired_and_never_spawns() {
        fn must_not_spawn(
            _: &Spec,
            _: Option<Arc<Lineage>>,
        ) -> Result<Box<dyn crate::platform::session::Running>, SpawnFail> {
            panic!("the check tree was started on a platform without one")
        }
        let r = check_process_management(must_not_spawn, None);
        assert_eq!(
            r.as_ref().map_err(|f| f.tag.as_str()).err(),
            Some(NO_CHECK_TREE)
        );
        assert_eq!(process_row(&r).status.label(), "not_wired");
    }

    /// bb7dc #549 3bacd239: a stop that only met the root (the child never
    /// reported it started) is `unverified` / `child_not_started`, never ok;
    /// a survivor still fails the row.
    #[test]
    fn a_tree_whose_child_never_started_is_never_reported_as_stopped() {
        let only_root = |status, survivors| {
            let mut c = stop(status, survivors);
            c.child_started = false;
            c.stop.tree_size = 1;
            process_row(&Ok(c))
        };
        for st in [
            StopStatus::Clean,
            StopStatus::Unverified("observed_clean".into()),
        ] {
            let row = only_root(st, vec![]);
            assert_eq!(row.status.label(), "unverified");
            assert_eq!(row.notes, vec![("reason", "child_not_started".to_string())]);
        }
        assert_eq!(
            only_root(StopStatus::Clean, vec![5]).status.label(),
            "failed:tree_not_clean"
        );
    }

    /// a9136 11-09: a tree that ended before the stop was not stopped by us;
    /// a survivor still fails the row.
    #[test]
    fn a_tree_that_ended_before_the_stop_is_not_reported_as_stopped() {
        let ended = |status, survivors| {
            let mut c = stop(status, survivors);
            c.tree_running = false;
            process_row(&Ok(c))
        };
        let row = ended(StopStatus::Clean, vec![]);
        assert_eq!(row.status.label(), "unverified");
        assert_eq!(
            row.notes,
            vec![("reason", "tree_ended_before_stop".to_string())]
        );
        assert_eq!(
            ended(StopStatus::Clean, vec![5]).status.label(),
            "failed:tree_not_clean"
        );
    }

    #[test]
    fn a_failed_process_check_makes_the_exit_code_1() {
        let p = process_row(&Ok(stop(StopStatus::TreeNotClean, vec![3])));
        let rows = rows(
            cfg(),
            &Lineage::disabled("unsupported"),
            &K,
            "macos",
            p,
            None,
        );
        assert_eq!(exit_code(&rows), 1);
    }

    /// Not checked = `unverified`, never `ok`; elsewhere `unsupported`.
    #[test]
    fn windows_job_is_unverified_when_not_checked_and_unsupported_elsewhere() {
        let l = Lineage::disabled("unsupported");
        assert_eq!(
            status_of(&rows(cfg(), &l, &K, "windows", nw(), None), "windows_job"),
            "unverified"
        );
        assert_eq!(
            status_of(&rows(cfg(), &l, &K, "windows", nw(), None), "lineage_m1"),
            "unsupported"
        );
        assert_eq!(
            status_of(&rows(cfg(), &l, &K, "macos", nw(), None), "windows_job"),
            "unsupported"
        );
    }

    /// 1ced7's Windows run (11-15): the row said `unverified … not wired` while
    /// sessions were in Jobs. It now says what the J0 check saw: `ok` only when the
    /// process is listed, KILL_ON_JOB_CLOSE is set and breakaway is not; anything
    /// else fails (aibd would refuse to start, or its sessions could outlive it).
    #[test]
    fn windows_job_says_what_the_j0_check_saw() {
        let row = |j: J0Seen| job_row("windows", Some(&j));
        let good = J0Seen::Joined {
            listed: true,
            kill_on_close: true,
            breakaway: false,
        };
        let r = row(good.clone());
        assert_eq!(r.status, Status::Ok);
        assert!(r.detail.contains("KILL_ON_JOB_CLOSE"), "{}", r.detail);
        assert!(!r.detail.contains("not wired"), "{}", r.detail);
        let bad = |listed, kill_on_close, breakaway| {
            row(J0Seen::Joined {
                listed,
                kill_on_close,
                breakaway,
            })
            .status
            .label()
        };
        assert_eq!(bad(false, true, false), "failed:j0_not_listed");
        assert_eq!(bad(true, false, false), "failed:j0_no_kill_on_close");
        assert_eq!(bad(true, true, true), "failed:j0_breakaway");
        let f = row(J0Seen::Failed("permission_denied".into()));
        assert_eq!(f.status.label(), "failed:j0_failed");
        assert_eq!(f.notes, vec![("tag", "permission_denied".to_string())]);
        // the J0 answer never shows on another platform
        assert_eq!(job_row("macos", Some(&good)).status, Status::Unsupported);
        let l = Lineage::disabled("unsupported");
        let all = rows(cfg(), &l, &K, "windows", nw(), Some(&good));
        assert_eq!(status_of(&all, "windows_job"), "ok");
    }

    #[test]
    fn a_bad_config_fails_the_check() {
        let bad = Config::from_lookup(
            |k| (k == "AIBD_BIND").then(|| "0.0.0.0:1".to_string()),
            Some(PathBuf::from("/tmp/x")),
        )
        .map_err(|e| e.to_string());
        let rows = rows(
            bad,
            &Lineage::disabled("unsupported"),
            &K,
            "linux",
            nw(),
            None,
        );
        assert_eq!(status_of(&rows, "config"), "failed:config");
        assert_eq!(exit_code(&rows), 1);
    }

    #[test]
    fn json_has_one_object_per_row_with_notes_flattened() {
        let mut rows = rows(
            cfg(),
            &Lineage::disabled("unsupported"),
            &K,
            "linux",
            nw(),
            None,
        );
        rows[0].notes.push(("wait_mode", "poll".into()));
        let j = render_json(&rows);
        let a = j.as_array().expect("array");
        assert_eq!(a.len(), rows.len());
        assert_eq!(a[0]["name"], "version");
        assert_eq!(a[0]["status"], "ok");
        assert_eq!(a[0]["wait_mode"], "poll");
        assert!(a[0]["detail"].as_str().unwrap_or("").starts_with("aibd "));
    }

    #[test]
    fn an_inherited_ignored_sigchld_is_unverified_and_an_unreadable_one_fails() {
        let l = Lineage::disabled("unsupported");
        let auto = rows(
            cfg(),
            &l,
            &ChildReaping::AutoReaps("ignored"),
            "linux",
            nw(),
            None,
        );
        assert_eq!(status_of(&auto, "sigchld"), "unverified");
        assert_eq!(exit_code(&auto), 0);
        let j = render_json(&auto);
        let row = j
            .as_array()
            .and_then(|a| a.iter().find(|r| r["name"] == "sigchld"))
            .cloned()
            .unwrap_or_default();
        assert_eq!(row["disposition"], "ignored");
        let bad = rows(
            cfg(),
            &l,
            &ChildReaping::Unreadable("os".into()),
            "linux",
            nw(),
            None,
        );
        assert_eq!(status_of(&bad, "sigchld"), "failed:sigchld:os");
        assert_eq!(exit_code(&bad), 1);
        assert_eq!(
            status_of(&rows(cfg(), &l, &K, "linux", nw(), None), "sigchld"),
            "ok"
        );
    }
}

#[cfg(test)]
mod starter_row_tests {
    use crate::winstart::{sha256_hex, Starter, KIND_REAL};

    #[test]
    fn the_starter_row_says_its_kind_and_hash() {
        let mut v = vec![0u8; 2048];
        v[..2].copy_from_slice(b"MZ");
        let b: &'static [u8] = Box::leak(v.into_boxed_slice());
        let sha: &'static str = Box::leak(sha256_hex(b).into_boxed_str());
        let real = Starter {
            bytes: b,
            sha256: sha,
            kind: KIND_REAL,
        };
        let j = super::render_json(&[super::starter_row(&real, true)]).to_string();
        assert!(j.contains("\"starter_kind\":\"real\""), "reason: kind {j}");
        assert!(j.contains(sha), "reason: sha {j}");
        assert!(j.contains("\"status\":\"ok\""), "reason: ok {j}");
        let none = Starter {
            bytes: &[],
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            kind: "none",
        };
        let w = super::render_json(&[super::starter_row(&none, true)]).to_string();
        assert!(
            !w.contains("\"status\":\"ok\""),
            "reason: none_not_ok_on_windows {w}"
        );
        let m = super::render_json(&[super::starter_row(&none, false)]).to_string();
        assert!(
            m.contains("\"status\":\"ok\""),
            "reason: none_ok_elsewhere {m}"
        );
        assert!(
            m.contains("\"starter_kind\":\"none\""),
            "reason: none_kind {m}"
        );
    }
}

#[cfg(test)]
mod web_live_row_tests {
    /// web-live: every build has the row; its `web_live` is what the release smoke reads (WL3).
    #[test]
    fn web_live_row_says_true_or_false() {
        let off = super::render_json(&[super::web_live_row(false)]).to_string();
        assert!(off.contains("\"name\":\"web_live\"") && off.contains("\"web_live\":\"false\""));
        let on = super::render_json(&[super::web_live_row(true)]).to_string();
        assert!(on.contains("\"web_live\":\"true\""));
    }

    /// WL4: a normal build is not a web-live build (the constant hard-coded true goes red).
    #[cfg(not(feature = "web-live"))]
    #[test]
    fn a_normal_build_is_not_web_live() {
        assert!(!std::hint::black_box(crate::static_files::WEB_LIVE));
    }
}

#[cfg(test)]
mod starter_installed_tests {
    use super::{read_installed, starter_installed_row, OnDisk};
    use crate::winstart::{sha256_hex, Starter, KIND_REAL};

    fn carried() -> Starter {
        let mut v = vec![0u8; 2048];
        v[..2].copy_from_slice(b"MZ");
        let b: &'static [u8] = Box::leak(v.into_boxed_slice());
        let sha: &'static str = Box::leak(sha256_hex(b).into_boxed_str());
        Starter {
            bytes: b,
            sha256: sha,
            kind: KIND_REAL,
        }
    }

    fn status(s: &Starter, d: &OnDisk, windows: bool) -> String {
        starter_installed_row(s, d, windows).status.label()
    }

    #[test]
    fn the_carried_starter_on_disk_is_ok_and_another_or_none_says_run_the_setup_again() {
        let s = carried();
        let same = OnDisk::File(s.sha256.to_string());
        assert_eq!(status(&s, &same, true), "ok", "reason: same_ok");
        let other = OnDisk::File(sha256_hex(b"older"));
        let r = starter_installed_row(&s, &other, true);
        assert_eq!(r.status.label(), "unverified", "reason: other_not_ok");
        assert!(
            r.detail.contains("run aibd.exe setup again"),
            "reason: words {}",
            r.detail
        );
        assert!(
            !r.detail.contains("tamper"),
            "reason: not_a_guard {}",
            r.detail
        );
        let r = starter_installed_row(&s, &OnDisk::Absent, true);
        assert_eq!(r.status.label(), "unverified", "reason: absent_not_ok");
        assert!(
            r.detail.contains("run aibd.exe setup again"),
            "reason: words {}",
            r.detail
        );
        for d in [
            OnDisk::NotAFile,
            OnDisk::Unknown,
            OnDisk::Unreadable("x".into()),
        ] {
            assert_eq!(status(&s, &d, true), "unverified", "reason: {d:?}");
        }
        assert_eq!(
            status(&s, &same, false),
            "unsupported",
            "reason: off_windows"
        );
        // never a failure: the release smoke wants selfcheck to exit 0
        assert_eq!(
            super::exit_code(&[starter_installed_row(&s, &other, true)]),
            0
        );
    }

    #[test]
    fn the_file_is_read_without_following_a_link() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("aib-start.exe");
        assert_eq!(read_installed(&p), OnDisk::Absent, "reason: absent");
        std::fs::write(&p, b"MZ starter").unwrap();
        assert_eq!(
            read_installed(&p),
            OnDisk::File(sha256_hex(b"MZ starter")),
            "reason: file"
        );
        #[cfg(unix)]
        {
            let real = d.path().join("real.exe");
            std::fs::write(&real, b"MZ starter").unwrap();
            std::fs::remove_file(&p).unwrap();
            std::os::unix::fs::symlink(&real, &p).unwrap();
            assert_eq!(
                read_installed(&p),
                OnDisk::NotAFile,
                "reason: link_not_followed"
            );
        }
    }
}
