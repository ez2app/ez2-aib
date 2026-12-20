//! Process trees for sessions (ADR 0004). A session owns every process it
//! starts, not just a process group:
//!
//! 1. the CLI leads a new process group;
//! 2. descendants are recorded as `(pid, start_time)`: on macOS by the
//!    kqueue fork watcher as they appear (`fork_watch`), plus parent-pid
//!    scans as a backstop;
//! 3. every process inherits `AIBD_SESSION=<id>`; a sweep over same-user
//!    processes finds ones the scans missed (double forks, re-parenting).
//!
//! Signals only ever go to a pid whose start time still matches the record,
//! so a reused pid is never hit. A group signal (`killpg(root)`) goes out only
//! while the group number is provably still ours: the root itself still runs
//! with its recorded start time, or a recorded member whose identity was just
//! checked is in that group (a group number cannot be reused while any member
//! exists). Otherwise only the checked single pids are signalled (043dd #510 H3).
//!
//! Misses that some layer KNOWS about (the fork watcher could not watch or
//! list, the root was never recorded) are collected as `known_gaps`; a cancel
//! with any of them is `unverified` with that code, never `observed_clean`.
//!
//! macOS lineage (M1, `crate::lineage`): processes re-parented to launchd
//! are linked back through their creator's unique id and added as
//! candidates. A candidate is signalled only after the public identity
//! check, plus its unique id. Without lineage (self-check failed, not
//! macOS, or an incomplete pass) a cancel report is never `clean`: it is
//! `unverified` at best.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::lineage::{Lineage, M1Cache};
use aib_sys::SysError;
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

pub const SESSION_ENV: &str = "AIBD_SESSION";

/// The nice value perf-thermal lowers a session's processes to (macOS; 0 is normal, 20 the
/// lowest). Not 20: the AI programs should still answer while the machine cools.
pub const LOW_NICE: i32 = 10;

#[derive(Debug, Clone)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    /// Extra environment. The caller decides what is inherited; aibd adds
    /// only `AIBD_SESSION`.
    pub env: Vec<(OsString, OsString)>,
    /// Start from an empty environment: `env` is then the whole of it
    /// (sessions: `session::child_env`, one rule for every platform).
    pub env_clear: bool,
    pub session_id: String,
    /// Layer 2 on macOS: watch forks with kqueue (ADR 0004 update). Always
    /// true in aibd; tests turn it off to check the other layers alone.
    pub watch_forks: bool,
    /// stdout / stderr go to the null device instead of pipes (sessions API:
    /// nobody reads them, and an unread pipe would block the program once it
    /// fills).
    pub discard_output: bool,
    /// stdin is a pipe ([`TreeHandle::take_stdin`]) instead of the null device
    /// (S89-input: a seat's provider reads its messages there).
    pub stdin_piped: bool,
    /// M1 lineage, shared by every session (`None` = off).
    pub lineage: Option<Arc<Lineage>>,
    /// L1 (DESIGN-resource-budget-001c4-1215 r4 §12.2): the tree starts this low (`None` =
    /// normal priority). macOS only; Linux starts it at normal priority.
    pub low: Option<crate::rules::Level>,
    /// Test hook: fail this step after the program started (bb7dc #544).
    /// Always `None` in aibd.
    #[doc(hidden)]
    pub inject: Option<Inject>,
}

/// A step of [`start_tree`] after `spawn()` succeeded that a test can make fail.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inject {
    RootWait,
    System,
    ForkWatch,
    /// Not a failure: wait 300 ms before the root is recorded, so a program
    /// that exits at once is gone by then unless it is held (G1
    /// root_unrecorded, DECISION-root-unrecorded-a9136-1110).
    RecordLate,
}

fn injected(spec: &SpawnSpec, at: Inject) -> std::io::Result<()> {
    if spec.inject == Some(at) {
        return Err(std::io::Error::other("injected"));
    }
    Ok(())
}

/// [`start_tree`] failed after the program had started (bb7dc #544 High):
/// something may still be running. The tree is always handed back under
/// control (a [`TreeHandle`]: every later signal goes through the H1
/// checks), so the caller can stop it and must not call it "not started"
/// unless that stop releases a slot.
pub struct StartFailed {
    pub err: std::io::Error,
    pub handle: Box<TreeHandle>,
}

impl StartFailed {
    pub fn root(&self) -> u32 {
        self.handle.root
    }
}

/// One step of a cancel / cleanup, for the `session.cancelled` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub signal: &'static str,
    pub targets: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub steps: Vec<Step>,
    /// Recorded processes still running (not zombies) at the end.
    pub survivors: Vec<u32>,
    /// How many processes the session was known to own.
    pub tree_size: usize,
    /// Found only by the environment-marker sweep.
    pub found_by_marker: Vec<u32>,
    /// First recorded by the fork watcher (macOS).
    pub found_by_watch: Vec<u32>,
    /// Fork events the watcher saw (proxy for the B1 descendant count).
    pub forks_seen: u64,
    /// First recorded through M1 lineage (re-parented, creator recorded).
    pub found_by_lineage: Vec<u32>,
    /// Lineage was off or a pass was incomplete: a missing survivor cannot
    /// be ruled out, so the result is never `clean`.
    pub lineage_unavailable: bool,
    /// Linux: the seat's root was its reaper, so orphans stayed under it and were scanned
    /// (3e53b RULING-linux-stop-unconfirmed, REVIEW-subreaper r1 乙); its blind spot is named.
    pub adopted_by_subreaper: bool,
    /// The platform can prove containment (Windows J0 + session Job). Never
    /// on macOS / Linux today, so a cancel there is at best `unverified`
    /// with reason `observed_clean` (DECISION-23).
    pub containment_proven: bool,
    /// DECISION-23 (c)/(d): same-uid processes with the "re-parented, then
    /// exec'd" signature that lineage cannot place.
    pub candidates: usize,
    /// Candidates whose environment could not be read (or was empty): they
    /// might be ours, so the cancel cannot be `observed_clean`. Never signalled.
    pub candidates_unreadable: Vec<u32>,
    /// F: the process name of each `candidates_unreadable` pid, same order.
    pub candidates_unreadable_comm: Vec<String>,
    /// G1 coalition: unreadable candidates let go because they run in a
    /// coalition other than the session's (a service launchd started), and
    /// their process names, same order. Never signalled, never counted.
    pub candidates_other_coalition: Vec<u32>,
    pub candidates_other_coalition_comm: Vec<String>,
    /// Every unreadable candidate started strictly before the session's root, its pid and
    /// start time read in one call, against the root's start recorded at the start (5d33a
    /// 11-18, N-ws-revive-held): none of them can descend from the root. The stop is still
    /// unverified (reason `candidates_unreadable_older`); only a seat's rejoin reads it.
    pub candidates_unreadable_older: bool,
    /// Of each `candidates_unreadable` pid, same order: its start when it was read as older
    /// than the root ([`started_before`]), else `None`.
    pub candidates_unreadable_older_start: Vec<Option<u64>>,
    /// The candidate list itself was read in full.
    pub candidates_complete: bool,
    /// G1: candidates only the widened orphan check added (a child of the
    /// session was gone before it could be read; see `unread_gone`).
    pub orphan_candidates_extra: usize,
    /// Misses a layer knows about (codes, sorted): `root_unrecorded` and the
    /// fork watcher's `fork_watch_*`. Any of them = never `observed_clean`.
    pub known_gaps: Vec<&'static str>,
    pub exit_code: Option<i32>,
}

/// The root was gone before its start time could be recorded: nothing it
/// started can be followed.
pub const GAP_ROOT_UNRECORDED: &str = "root_unrecorded";

/// bb7dc H1 (11-09): the root could not be kept unreaped until the last
/// signal (M5 said it is not our child any more: reaped elsewhere, or
/// `SIGCHLD` auto-reaps). Latched: no group signal is sent after that.
pub const GAP_ROOT_IDENTITY_LOST: &str = "root_identity_lost";

/// pv16 (3e53b RULING-pv16-orphans rule 5): the KILL round had to signal the seat's group with
/// its reaper in it (the reaper never said `done` after everything under it was killed, or
/// something was still left): the reaper ended with whatever it had not reaped yet, and those
/// went to init. Never `observed_clean`, never adopted.
pub const GAP_REAPER_KILLED_WITH_CHILDREN: &str = "reaper_killed_with_children";

/// [`GAP_REAPER_KILLED_WITH_CHILDREN`] when the steps under the reaper did not end the tree:
/// the reaper did not say `done`, or `left` recorded processes still run. The group KILL that
/// follows takes the reaper with them.
fn reaper_steps_gap(done: bool, left: usize) -> Option<&'static str> {
    (!done || left > 0).then_some(GAP_REAPER_KILLED_WITH_CHILDREN)
}

/// How the root ended, read without reaping it (macOS: M5 `WNOWAIT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootEnd {
    pub code: Option<i32>,
    /// POSIX signal number that ended it.
    pub signal: Option<i32>,
}

/// Blind spot named in every report without lineage.
pub const BLIND_SPOT_REPARENTED: &str = "reparented_after_intermediate_exit";
/// Linux subreaper (3e53b RULING-linux-stop-unconfirmed L5): a process started through
/// another long-running program (`systemd-run --user`, a tmux server already running,
/// anything under another subreaper) is never re-parented to the seat's reaper. The same rank as the
/// launchd blind spot: named, never claimed clean.
pub const BLIND_SPOT_OTHER_DAEMON: &str = "started_by_another_daemon";
/// DECISION-23: what no layer on macOS can rule out, named in every report
/// without proven containment. `env_cleared` covers `env -i` dropping the
/// marker; `uid_changed` a child that switched account (sudo / setuid): the
/// candidate check only looks at our own uid (1ced7, 11-08).
pub const BLIND_SPOTS_UNCONTAINED: [&str; 4] = [
    "exec_after_creator_exit",
    "env_cleared",
    "fork_watch_miss",
    "uid_changed",
];

impl Report {
    /// No recorded process is still running. NOT "clean" (043dd #510 M3):
    /// see [`Report::clean_status`] / [`Report::tree_status`].
    pub fn no_recorded_survivors(&self) -> bool {
        self.survivors.is_empty()
    }

    /// The three-way result for `aib_core::outcome::Observed::tree`.
    pub fn tree_status(&self) -> aib_core::outcome::Tree {
        use aib_core::outcome::Tree;
        match self.clean_status() {
            "clean" => Tree::Clean,
            "tree_not_clean" => Tree::NotClean,
            _ => Tree::Unverified(self.unverified_reason().unwrap_or("unverified")),
        }
    }

    /// What a cancel may claim (DECISION-23): `tree_not_clean` (a recorded
    /// or marked process still runs), `clean` only with proven containment
    /// and complete lineage, otherwise `unverified` (see
    /// [`Report::unverified_reason`]).
    pub fn clean_status(&self) -> &'static str {
        if !self.survivors.is_empty() {
            "tree_not_clean"
        } else if self.containment_proven && !self.lineage_unavailable {
            "clean"
        } else {
            "unverified"
        }
    }

    /// Why a cancel is `unverified` (a code, not user text): `observed_clean`
    /// = (a)-(d) all hold, nothing left within what can be seen.
    pub fn unverified_reason(&self) -> Option<&'static str> {
        if self.clean_status() != "unverified" {
            None
        } else if self.lineage_unavailable {
            Some("lineage_unavailable")
        } else if let Some(g) = self.known_gaps.first() {
            Some(*g)
        } else if !self.candidates_complete {
            Some("candidates_incomplete")
        } else if !self.candidates_unreadable.is_empty() {
            if self.candidates_unreadable_older {
                Some("candidates_unreadable_older")
            } else {
                Some("candidates_unreadable")
            }
        } else {
            Some("observed_clean")
        }
    }

    pub fn blind_spots(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.lineage_unavailable {
            v.push(BLIND_SPOT_REPARENTED);
        }
        if self.adopted_by_subreaper {
            v.push(BLIND_SPOT_OTHER_DAEMON);
        }
        if !self.containment_proven {
            v.extend(BLIND_SPOTS_UNCONTAINED);
        }
        v
    }
}

/// `candidates_unreadable_comm` for a candidate the process table read did
/// not list (its name was never read).
const NOT_IN_TABLE: &str = "(not in process table)";

/// A candidate missing from the process table read (c477a #614 M1 / M2).
#[derive(Debug, PartialEq, Eq)]
enum Missing {
    /// Still there by its unique id: may be ours, could not be read.
    Unreadable,
    /// Really gone since the candidate list was read.
    Gone,
    /// Could not tell: the check is not complete (never `observed_clean`).
    Incomplete,
}

fn missing_from_table(unique: Result<u64, SysError>) -> Missing {
    match unique {
        Ok(_) => Missing::Unreadable,
        Err(SysError::Gone) => Missing::Gone,
        Err(_) => Missing::Incomplete,
    }
}

#[derive(Default)]
struct CandidateCheck {
    count: usize,
    extra: usize,
    complete: bool,
    unreadable: Vec<u32>,
    unreadable_comm: Vec<String>,
    other_coalition: Vec<u32>,
    other_coalition_comm: Vec<String>,
    marked_alive: Vec<u32>,
    /// Of `unreadable`, how many started strictly before the root ([`started_before`]).
    older: usize,
    /// Of each `unreadable` pid, same order: its start when older, else `None`.
    older_start: Vec<Option<u64>>,
}

pub struct TreeHandle {
    session_id: String,
    stdin: Option<std::process::ChildStdin>,
    stdout: Option<ChildStdout>,
    /// Held (not read yet) so the CLI never gets EPIPE on stderr.
    _stderr: Option<ChildStderr>,
    exit: Arc<RootExit>,
    root: u32,
    /// The root's `Child`, kept unreaped until the last signal is sent (H1;
    /// macOS). `None` once reaped, or where the wait thread owns it.
    child: Option<Child>,
    /// No root-exit thread could be started (a failed start, bb7dc #544):
    /// nobody sets [`RootExit`], so the handle reaps the root itself after
    /// its last signal and on drop.
    own_wait: bool,
    /// H1 latch: the root stopped being provably our unreaped child.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    root_lost: bool,
    known: BTreeMap<u32, u64>,
    /// M1 (afb95 REVIEW-pr945): records whose pid a read showed held by
    /// another process (another start time). Kept for the count only: never
    /// a parent, never signalled.
    released: BTreeSet<(u32, u64)>,
    found_by_marker: Vec<u32>,
    found_by_watch: Vec<u32>,
    found_by_lineage: Vec<u32>,
    lineage: Option<Arc<Lineage>>,
    /// The platform said lineage is not needed and this seat's reaper said ON (Linux):
    /// orphans stay under the root.
    lineage_not_needed: bool,
    /// Linux: what this seat's reaper reported (C1 / C3 / C4).
    reports: Option<Arc<super::reaper::Reports>>,
    /// unique ids read while each process was alive (lineage on only)
    uniques: BTreeMap<u32, u64>,
    lineage_incomplete: bool,
    /// G1: the fork watcher saw a child gone before it could be read, or a
    /// lineage pass found a recorded process gone before its unique id was
    /// read (DECISION-lineage-gone-unread). Latched for the session
    /// (043dd 21:42 #1): widens the orphan check.
    unread_gone: bool,
    /// G1 (043dd M1): the session's coalition, set only when the root's
    /// read the same as aibd's own at start (the self-check of a private
    /// interface). `None` = no filter (the rule before G1).
    coalition: Option<u64>,
    /// Misses known to this handle (merged with the fork watcher's).
    gaps: BTreeSet<&'static str>,
    /// M1 reads of processes that are not ours, between passes (M4).
    m1_cache: M1Cache,
    #[cfg(target_os = "macos")]
    watch: Option<super::fork_watch::ForkWatch>,
}

fn new_system() -> std::io::Result<System> {
    System::new().map_err(|e| std::io::Error::other(format!("{e:?}")))
}

fn refresh(sys: &mut System, with_env: bool) {
    let mut kind = ProcessRefreshKind::nothing().without_tasks();
    if with_env {
        kind = kind.with_environ(UpdateKind::OnlyIfNotSet);
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
}

/// [`running`] from a fresh read of `pid` alone.
fn running_now(pid: u32, start: u64) -> bool {
    let Ok(mut one) = new_system() else {
        return false; // cannot check: do not send
    };
    one.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    running(&one, pid, start)
}

/// Is a recorded `(pid, start)` still that process? (G1, 043dd efbe548d M1)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ident {
    Running,
    Gone,
    /// listed, but its start time could not be checked: never signalled,
    /// never dropped (it counts as alive, identity unverified)
    Unverified,
}

/// sysinfo reads a setuid process (M2 EPERM) as an empty entry whose start
/// time is 0, while the fork watcher recorded its real start through sysctl.
/// So 0 means "sysinfo could not read it": ask the same fallback.
fn ident(seen_start: u64, start: u64, fallback: impl FnOnce() -> Result<u64, SysError>) -> Ident {
    if seen_start == start {
        return Ident::Running;
    }
    if seen_start != 0 {
        return Ident::Gone; // another process has the pid now
    }
    match fallback() {
        Ok(t) if t == start => Ident::Running,
        Ok(_) | Err(SysError::Gone) => Ident::Gone,
        Err(_) => Ident::Unverified,
    }
}

/// Another process holds the pid recorded with `start`: the start read now is another one. 0 is
/// "sysinfo could not read it" (a process of root, as a terminal's login): the fallback is asked
/// (afb95 12-11 M1). One that cannot say, or says gone, is no proof.
fn reused(seen_start: u64, start: u64, fallback: impl FnOnce() -> Result<u64, SysError>) -> bool {
    match seen_start {
        0 => start != 0 && fallback().is_ok_and(|t| t != start),
        t => t != start,
    }
}

/// An unreadable candidate that started strictly before the session's root cannot descend
/// from it (5d33a 11-18, N-ws-revive-held): its pid and start time come from one read (a
/// reused pid is read as itself), the root's from the start (`None` = not recorded = no).
/// Seconds: the same second is not before. Not macOS: no. Its start when it is older.
fn started_before(pid: u32, root_start: Option<u64>) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        use aib_sys::ProcessInfo;
        let r = root_start?;
        aib_sys::Macos
            .bsd_info(pid)
            .ok()
            .filter(|b| b.pid == pid && b.start_sec < r)
            .map(|b| b.start_sec)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, root_start);
        None
    }
}

/// Every unreadable candidate (at least one) was read as older than the root.
fn all_older(older: usize, unreadable: usize) -> bool {
    older > 0 && older == unreadable
}

/// The start time when sysinfo has none (macOS: sysctl, self-checked).
fn start_fallback(pid: u32) -> Result<u64, SysError> {
    #[cfg(target_os = "macos")]
    {
        if !super::fork_watch::sysctl_start_ok() {
            return Err(SysError::Unknown);
        }
        aib_sys::Macos.start_sec_sysctl(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        Err(SysError::Gone) // unchanged: no fallback there
    }
}

/// Set once a root read as a coalition other than aibd's: the private read
/// is not trusted again for the rest of this process.
static COALITION_DISTRUSTED: AtomicBool = AtomicBool::new(false);

/// G1 (043dd M1): the session's coalition, or `None` = no filter (the rule
/// before). `root` is read right after spawn; see [`coalition_rule`].
fn session_coalition(root: Result<u64, SysError>) -> Option<u64> {
    let me = coalition_of(std::process::id());
    let (filter, distrust) = coalition_rule(me, root, COALITION_DISTRUSTED.load(Ordering::Relaxed));
    if distrust {
        COALITION_DISTRUSTED.store(true, Ordering::Relaxed);
    }
    filter
}

/// The self-check of a private interface. A child starts in its parent's
/// coalition, so a root read as different means the read is not to be
/// trusted: no filter, now and for the rest of this aibd. A root that ended
/// before it could be read (`Gone`; an instant program: Mac B 11-09 13:35,
/// `printenv` held its slot on `AddressBookSourceSync`) does not disprove
/// it: aibd's own coalition is used. Any other error reading the root, or
/// aibd's own unread (or 0) = no filter for that session.
/// Returns (filter, distrust from now on).
fn coalition_rule(
    me: Result<u64, SysError>,
    root: Result<u64, SysError>,
    distrusted: bool,
) -> (Option<u64>, bool) {
    match (me, root) {
        _ if distrusted => (None, false),
        (Err(_) | Ok(0), _) => (None, false),
        (Ok(m), Ok(r)) if r != m => (None, true),
        (Ok(m), Ok(_)) => (Some(m), false),
        (Ok(m), Err(SysError::Gone)) => (Some(m), false),
        // bb7dc 981abfe8 M1: any other error proves nothing either way
        (Ok(_), Err(_)) => (None, false),
    }
}

fn coalition_of(pid: u32) -> Result<u64, SysError> {
    #[cfg(target_os = "macos")]
    {
        aib_sys::Macos.coalition(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        Err(SysError::Unknown)
    }
}

/// A candidate is let go only when both coalitions were read and differ:
/// launchd starts each service in a coalition of its own, a session's
/// processes (re-parented or not) stay in the session's. An unread one is
/// kept (checked by its environment, as before G1).
fn other_coalition(session: Option<u64>, candidate: Result<u64, SysError>) -> bool {
    // bb7dc 981abfe8 H1: 0 is not a coalition id, so it proves nothing
    matches!((session, candidate), (Some(s), Ok(c)) if c != 0 && c != s)
}

/// What one late-exec candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Candidate {
    /// Carries the session marker: part of the session, whatever its
    /// coalition.
    Ours,
    /// Environment read, no marker.
    NotOurs,
    /// Environment unreadable and nothing rules it out: it might be ours.
    Unreadable,
    /// Environment unreadable, but it runs in a coalition read as different
    /// from the session's: a service launchd started (1ced7 c25144e1:
    /// DockHelper), not a process of this session.
    OtherCoalition,
}

/// `marked`: `None` = the environment could not be read (or was empty),
/// `Some(m)` = read, and whether it carries the session marker. The
/// coalition is read only for an unreadable candidate: a readable one is
/// decided by its environment, as before.
fn classify(
    marked: Option<bool>,
    session: Option<u64>,
    coalition: impl FnOnce() -> Result<u64, SysError>,
) -> Candidate {
    match marked {
        Some(true) => Candidate::Ours,
        Some(false) => Candidate::NotOurs,
        None if other_coalition(session, coalition()) => Candidate::OtherCoalition,
        None => Candidate::Unreadable,
    }
}

/// Does a candidate's environment carry `want` (our session marker)? An
/// empty read is `None`, not "no": a cleared environment (`env -i`) and one
/// macOS would not show look the same, and both keep the candidate
/// (unreadable or other coalition), never let it go as not ours.
fn marked_of(env: &[Vec<u8>], want: &str) -> Option<bool> {
    (!env.is_empty()).then(|| env.iter().any(|e| e.as_slice() == want.as_bytes()))
}

/// A late-exec candidate's environment. On macOS it is read by aib-sys and
/// cut at its real end: sysinfo reads the apple strings after it as
/// variables, so a cleared environment (`env -i`) looked like one without
/// our marker and the candidate was let go as not ours (#614 CI). A read
/// that fails is an empty environment here, which keeps the candidate
/// (unreadable or other coalition), never "not ours".
fn candidate_env(pid: u32, p: &sysinfo::Process) -> Vec<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        let _ = p;
        aib_sys::Macos.environ(pid).unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        p.environ()
            .iter()
            .map(|e| e.as_encoded_bytes().to_vec())
            .collect()
    }
}

fn ident_of(sys: &System, pid: u32, start: u64) -> Ident {
    match sys.process(Pid::from_u32(pid)) {
        None => Ident::Gone,
        Some(p) if matches!(p.status(), ProcessStatus::Zombie | ProcessStatus::Dead) => Ident::Gone,
        Some(p) => ident(p.start_time(), start, || start_fallback(pid)),
    }
}

/// Only a checked identity counts for a signal.
fn running(sys: &System, pid: u32, start: u64) -> bool {
    ident_of(sys, pid, start) == Ident::Running
}

/// For "is anything left": an unverified one is left (never a quiet drop).
fn counts_as_alive(i: Ident) -> bool {
    i != Ident::Gone
}

/// Exit status of the CLI itself, set by a thread blocked in `wait()`: no
/// polling, and our direct child is reaped the moment it exits.
#[derive(Default)]
struct RootExit {
    status: Mutex<Option<RootEnd>>,
    /// The wait thread could not keep the root unreaped (H1).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    lost: std::sync::atomic::AtomicBool,
    cv: Condvar,
}

impl RootExit {
    /// The first end set stays: on Linux the seat reaper's report (C1) comes before the reaper's
    /// own exit, which may be much later.
    fn set(&self, end: RootEnd) {
        let mut g = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(end);
        }
        drop(g);
        self.cv.notify_all();
    }

    fn get(&self) -> Option<RootEnd> {
        *self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    // Waits for the root's exit event, bounded by the caller's timeout: one
    // wake-up on the event (or at the deadline), not a periodic timer (ADR 0005).
    #[allow(clippy::disallowed_methods)]
    fn wait(&self, timeout: Duration) -> Option<RootEnd> {
        let g = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = self
            .cv
            .wait_timeout_while(g, timeout, |s| s.is_none())
            .unwrap_or_else(|e| e.into_inner());
        *g
    }
}

/// Where a signal goes: the root's group, or one recorded `(pid, start)`.
#[derive(Clone, Copy)]
enum To {
    Group,
    Pid(u32, u64),
}

pub fn spawn_tree(spec: &SpawnSpec) -> std::io::Result<TreeHandle> {
    start_tree(spec).map_err(|f| match f {
        StartFailedOr::NotStarted(e) => e,
        StartFailedOr::Started(mut f) => {
            let _ = f.handle.cleanup(Duration::from_secs(2));
            f.err
        }
    })
}

/// [`spawn_tree`], but a failure after the program started hands back what
/// may still be running ([`StartFailed`]) instead of dropping it. A failure
/// before it started is `left: None` via the plain error.
pub fn start_tree(spec: &SpawnSpec) -> Result<TreeHandle, StartFailedOr> {
    // Linux: the seat's own reaper is the root (platform::reaper); elsewhere the program itself
    let (program, args) = super::reaper::wrap(&spec.program, &spec.args);
    let mut c = Command::new(&program);
    if spec.env_clear {
        c.env_clear();
    }
    c.args(&args)
        .env(SESSION_ENV, &spec.session_id)
        .stdin(if spec.stdin_piped {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    if spec.discard_output {
        c.stdout(Stdio::null()).stderr(Stdio::null());
    } else {
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    for (k, v) in &spec.env {
        c.env(k, v);
    }
    if let Some(d) = &spec.cwd {
        c.current_dir(d);
    }
    imp::new_group(&mut c);
    #[cfg(target_os = "macos")]
    if let Some(l) = spec.low {
        aib_sys::background::low_child(&mut c, l.sys());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = spec.low;
    // the seat gets stdin / stdout / stderr and nothing else this aibd holds open (5d33a
    // PREREAD-stdioonly L1: a seat is less trusted than a preview); registered before the
    // held hook, whose own pipes are close-on-exec already
    #[cfg(target_os = "macos")]
    aib_sys::stdio_only::stdio_only(&mut c);
    // Linux with a reaper: its report pipe, its fd 3 (3e53b REVIEW-subreaper r2 C1 / C3)
    let reports = super::reaper::prepare(&mut c);
    // macOS: held between fork and exec while it is recorded, so it cannot
    // run, fork or exit first (G1 root_unrecorded); elsewhere right after
    #[cfg(target_os = "macos")]
    let (child, rec) = aib_sys::held::spawn_held(&mut c, |pid| record(spec, pid))
        .map_err(StartFailedOr::NotStarted)?;
    #[cfg(target_os = "macos")]
    // the child execs only after `record` returned. None = the child died before it
    // handed its pid over (it never exec'd, aib_sys::held::spawn_held): record it as
    // before; it is already gone, and the root wait reports how
    let rec = match rec {
        Some(r) => r,
        None => record(spec, child.id()),
    };
    #[cfg(not(target_os = "macos"))]
    let child = c.spawn().map_err(StartFailedOr::NotStarted)?;
    #[cfg(not(target_os = "macos"))]
    let rec = record(spec, child.id());
    let mut child = child;
    let root = child.id();
    let root_coalition = rec.coalition;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let exit = Arc::new(RootExit::default());
    let reports = reports.and_then(|p| {
        let e = exit.clone();
        p.started(Box::new(move |end| e.set(end)))
    });
    if let Some(r) = &reports {
        r.find_seat(root);
    }
    // C3: lineage is not needed only for a seat whose reaper said ON before it started
    let lineage_not_needed = spec.lineage.as_ref().is_some_and(|l| l.is_not_needed())
        && reports
            .as_ref()
            .is_some_and(|r| r.on(Duration::from_secs(2)));
    let waited = match injected(spec, Inject::RootWait) {
        Ok(()) => start_root_wait_owned(child, root, exit.clone()),
        Err(e) => Err((e, Some(child))),
    };
    // bb7dc #544: no root-exit thread is no reason to drop the tree. macOS
    // gets the `Child` back (still unreaped, so every H1 check works) and
    // the handle reaps it itself after its last signal (`own_wait`).
    let (child, wait_err) = match waited {
        Ok(c) => (c, None),
        Err((e, c)) => (c, Some(e)),
    };
    let mut h = TreeHandle {
        session_id: spec.session_id.clone(),
        stdin,
        stdout,
        _stderr: stderr,
        exit,
        root,
        child,
        own_wait: wait_err.is_some(),
        root_lost: false,
        known: BTreeMap::new(),
        released: BTreeSet::new(),
        found_by_marker: Vec::new(),
        found_by_watch: Vec::new(),
        found_by_lineage: Vec::new(),
        lineage: spec.lineage.clone().filter(|l| l.enabled()),
        lineage_not_needed,
        reports,
        uniques: BTreeMap::new(),
        lineage_incomplete: false,
        unread_gone: false,
        coalition: session_coalition(root_coalition),
        gaps: BTreeSet::new(),
        m1_cache: M1Cache::default(),
        #[cfg(target_os = "macos")]
        watch: None,
    };
    if let Some(u) = rec.unique {
        h.uniques.insert(root, u);
    }
    let fail = |h: TreeHandle, err| {
        StartFailedOr::Started(StartFailed {
            err,
            handle: Box::new(h),
        })
    };
    if let Some(e) = rec.system_err {
        // nothing is recorded, so a later stop would see nothing to signal:
        // kill the group now, through the H1 check, and wait for the root
        // (bb7dc #544)
        if h.kill_group_unrecorded() {
            let _ = h.exit.wait(Duration::from_secs(2));
        }
        return Err(fail(h, e));
    }
    match rec.start {
        Some(start) => {
            h.known.insert(root, start);
            #[cfg(target_os = "macos")]
            match rec.watch {
                Some(Ok(w)) => h.watch = Some(w),
                // 043dd #510 M2 / bb7dc #544: never leave it running with
                // nobody holding it; the caller stops it and checks
                Some(Err(e)) => return Err(fail(h, e)),
                None => {}
            }
        }
        // 043dd #510 M1: gone before it could be recorded (a CLI that exits
        // at once; on macOS only if it could not be read while held)
        None => {
            h.gaps.insert(GAP_ROOT_UNRECORDED);
        }
    }
    if let Some(e) = wait_err {
        return Err(fail(h, e));
    }
    Ok(h)
}

/// What [`start_tree`] reads about the root before (macOS: while it is held
/// before exec) anything else: its coalition, its start time, the fork
/// watcher.
struct Recorded {
    coalition: Result<u64, SysError>,
    /// M1 lineage on: the root's unique id (the same before and after exec,
    /// measured on Pro 13 11-10), read while it cannot have exited yet.
    unique: Option<u64>,
    /// The process table could not be read (nothing is recorded then).
    system_err: Option<std::io::Error>,
    start: Option<u64>,
    #[cfg(target_os = "macos")]
    watch: Option<std::io::Result<super::fork_watch::ForkWatch>>,
}

fn record(spec: &SpawnSpec, root: u32) -> Recorded {
    let coalition = coalition_of(root);
    if spec.inject == Some(Inject::RecordLate) {
        #[allow(clippy::disallowed_methods)] // test hook only: `inject` is always None in aibd
        std::thread::sleep(Duration::from_millis(300));
    }
    let lineage = spec.lineage.clone().filter(|l| l.enabled());
    let mut rec = Recorded {
        coalition,
        unique: lineage.as_ref().and_then(|l| l.unique_of(root)),
        system_err: None,
        start: None,
        #[cfg(target_os = "macos")]
        watch: None,
    };
    let mut sys = match injected(spec, Inject::System).and_then(|()| new_system()) {
        Ok(s) => s,
        Err(e) => {
            rec.system_err = Some(e);
            return rec;
        }
    };
    refresh(&mut sys, false);
    let Some(start) = sys.process(Pid::from_u32(root)).map(|p| p.start_time()) else {
        return rec;
    };
    rec.start = Some(start);
    #[cfg(target_os = "macos")]
    if spec.watch_forks {
        rec.watch = Some(
            injected(spec, Inject::ForkWatch)
                .and_then(|()| super::fork_watch::ForkWatch::start(root, start, lineage)),
        );
    }
    #[cfg(not(target_os = "macos"))]
    let _ = spec.watch_forks;
    rec
}

/// Why [`start_tree`] failed: before the program started (nothing to stop),
/// or after (see [`StartFailed`]).
pub enum StartFailedOr {
    NotStarted(std::io::Error),
    Started(StartFailed),
}

/// The root-exit thread. macOS: M5 `waitid(WNOWAIT)` sees the exit WITHOUT
/// reaping, so the root's pid (= the group number) cannot be reused until
/// [`TreeHandle`] reaps it after its last signal (bb7dc H1); the `Child`
/// stays with the handle. Elsewhere the thread reaps at once (the old way;
/// group signals then rely on a live member's identity only).
#[cfg(target_os = "macos")]
fn start_root_wait_owned(
    child: Child,
    root: u32,
    exit: Arc<RootExit>,
) -> Result<Option<Child>, (std::io::Error, Option<Child>)> {
    use aib_sys::{ChildExit, ExitState};
    let started = std::thread::Builder::new()
        .name("aibd-root-wait".into())
        .spawn(move || {
            let end = match aib_sys::Macos.wait_exit(root) {
                Ok(ExitState::Exited(c)) => RootEnd {
                    code: Some(c),
                    signal: None,
                },
                Ok(ExitState::Signaled(n)) => RootEnd {
                    code: None,
                    signal: Some(n),
                },
                Ok(ExitState::Running) | Err(_) => {
                    // not our unreaped child any more: say so, never guess a status
                    exit.lost.store(true, std::sync::atomic::Ordering::SeqCst);
                    RootEnd {
                        code: None,
                        signal: None,
                    }
                }
            };
            exit.set(end);
        });
    match started {
        Ok(_) => Ok(Some(child)),
        Err(e) => Err((e, Some(child))),
    }
}

#[cfg(not(target_os = "macos"))]
fn start_root_wait_owned(
    mut child: Child,
    _root: u32,
    exit: Arc<RootExit>,
) -> Result<Option<Child>, (std::io::Error, Option<Child>)> {
    // the closure owns the child: if the thread cannot start it is dropped
    // unreaped (a drop never waits), so the group number stays ours
    std::thread::Builder::new()
        .name("aibd-root-wait".into())
        .spawn(move || {
            let end = match child.wait() {
                Ok(st) => root_end_of(&st),
                Err(_) => RootEnd {
                    code: None,
                    signal: None,
                },
            };
            exit.set(end);
        })
        .map_err(|e| (e, None))?;
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
fn root_end_of(st: &std::process::ExitStatus) -> RootEnd {
    root_end_of_status(st)
}

/// Waits for the root's exit without holding the [`TreeHandle`] (so a cancel
/// can run meanwhile). Woken by the root-wait thread, not by polling.
#[derive(Clone)]
pub struct RootWatch(Arc<RootExit>);

impl RootWatch {
    /// The root's exit once it has exited, or `None` at the timeout.
    pub fn wait(&self, timeout: Duration) -> Option<RootEnd> {
        self.0.wait(timeout)
    }
}

impl TreeHandle {
    pub fn root_watch(&self) -> RootWatch {
        RootWatch(self.exit.clone())
    }

    pub fn root_pid(&self) -> u32 {
        self.root
    }

    /// The root's recorded start time (with its pid: its identity), if it
    /// was recorded.
    pub fn root_start(&self) -> Option<u64> {
        self.known.get(&self.root).copied()
    }

    /// The root's stdin pipe, once (`None` unless the spec asked for one).
    pub fn take_stdin(&mut self) -> Option<std::process::ChildStdin> {
        self.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self._stderr.take()
    }

    /// Test hook: record a process as if a scan had found it.
    #[doc(hidden)]
    pub fn record_for_test(&mut self, pid: u32, start_time: u64) {
        self.known.insert(pid, start_time);
    }

    /// Test hook: the unique id a record was taken with (a pid reused within the same second
    /// differs only here).
    #[doc(hidden)]
    pub fn record_unique_for_test(&mut self, pid: u32, unique: u64) {
        self.uniques.insert(pid, unique);
    }

    /// Test hook: `pid`'s start time as the scans read it (`None` = not in the table).
    #[doc(hidden)]
    pub fn start_time_for_test(pid: u32) -> Option<u64> {
        let mut sys = new_system().ok()?;
        refresh(&mut sys, false);
        sys.process(Pid::from_u32(pid)).map(|p| p.start_time())
    }

    /// Test hook: what the fork watcher holds right now, without merging it.
    #[doc(hidden)]
    pub fn watched_for_test(&self) -> Vec<u32> {
        #[cfg(target_os = "macos")]
        if let Some(w) = &self.watch {
            return w.snapshot().into_iter().map(|(p, _)| p).collect();
        }
        Vec::new()
    }

    /// perf-thermal (DESIGN-plugins-perf-clean-ebab8-1127 r1 §B; 3e53b PRE-READ r1 B1): every
    /// recorded process at nice [`LOW_NICE`], each only after the same identity check a signal
    /// gets (still running with its recorded start time and unique id, read right now); one
    /// that fails it is skipped, never lowered by pid alone. A scan first adds what the tree
    /// started since.
    pub fn set_low(&mut self) -> super::session::Lowered {
        let _ = self.scan();
        self.absorb();
        let recorded: Vec<(u32, u64)> = self.known.iter().map(|(p, s)| (*p, *s)).collect();
        let mut out = super::session::Lowered::default();
        for (pid, start) in recorded {
            let ours = running_now(pid, start) && self.unique_ok(pid);
            if ours && aib_sys::prio::set_nice(pid, LOW_NICE).is_ok() {
                out.done += 1;
            } else {
                out.skipped += 1;
            }
        }
        out
    }

    pub fn known(&mut self) -> Vec<u32> {
        self.absorb();
        self.known.keys().copied().collect()
    }

    /// Merge what the fork watcher recorded since the last call.
    fn absorb(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(w) = &self.watch {
            let snap: BTreeMap<u32, u64> = w.snapshot().into_iter().collect();
            let uniques = w.uniques();
            self.gaps.extend(w.gaps());
            // never reset: once seen, the widened check holds to the stop
            self.unread_gone |= w.unread_gone();
            for (&pid, &start) in &snap {
                match self.known.get(&pid) {
                    None => {}
                    // M1 (afb95 REVIEW-pr945): the watcher saw a newer process
                    // on a recorded pid, so the record is a dead one: it gives
                    // up the key
                    Some(&old) if old < start && pid != self.root => self.release(pid, old),
                    Some(_) => continue,
                }
                self.known.insert(pid, start);
                self.found_by_watch.push(pid);
            }
            for (pid, u) in uniques {
                // only for the process recorded now: a released record's
                // unique id would make the new owner fail `unique_ok`
                if snap
                    .get(&pid)
                    .is_some_and(|s| self.known.get(&pid) == Some(s))
                {
                    self.uniques.entry(pid).or_insert(u);
                }
            }
        }
    }

    /// Read `pid`'s unique id the moment it is recorded, while it is alive
    /// (043dd #510 H2: a scan used to leave this to the next lineage pass,
    /// by which time the process could be gone).
    fn note_unique(&mut self, pid: u32, start: u64) {
        if let Some(Ok(u)) = self
            .lineage
            .as_ref()
            .map(|l| l.unique_of_recorded(pid, start))
        {
            self.uniques.entry(pid).or_insert(u);
        }
    }

    /// The one place this handle sends a signal (a63ab 11-09: every path
    /// goes through the same identity check, right before the send). A group
    /// signal only while the group number is provably ours
    /// ([`Self::group_is_ours`]); a single pid only while it still runs with
    /// its recorded start time and unique id. Returns whether it was sent.
    fn signal_checked(
        &mut self,
        sys: &System,
        alive: &[(u32, u64)],
        to: To,
        sig: imp::Sig,
    ) -> bool {
        match to {
            To::Group => {
                if !self.group_is_ours(sys, alive) {
                    return false;
                }
                imp::signal_group(self.root, sig);
            }
            To::Pid(pid, start) => {
                // read this one pid again now, not from the pass's snapshot
                // (`alive` came from it already): the gap to the send is
                // this read, not the whole pass
                if !(running_now(pid, start) && self.unique_ok(pid)) {
                    return false;
                }
                imp::signal_pid(pid, sig);
            }
        }
        true
    }

    /// May `killpg(root)` be sent? Only while the group number is provably
    /// still this session's (see the module comment). `alive` = recorded
    /// processes believed alive.
    fn group_is_ours(&mut self, sys: &System, alive: &[(u32, u64)]) -> bool {
        #[cfg(target_os = "macos")]
        {
            let _ = (sys, alive);
            self.root_is_our_unreaped_child()
        }
        #[cfg(not(target_os = "macos"))]
        self.group_is_ours_by_members(sys, alive)
    }

    /// H1: the root is our child and not reaped (running or a zombie),
    /// checked right now: its pid, and so the group number, cannot have
    /// been reused. Once that fails, latched: no more group signals from
    /// this handle.
    #[cfg(target_os = "macos")]
    fn root_is_our_unreaped_child(&mut self) -> bool {
        if self.root_lost || self.child.is_none() {
            return false;
        }
        use aib_sys::ChildExit;
        if self.exit.lost.load(std::sync::atomic::Ordering::SeqCst)
            || aib_sys::Macos.peek(self.root).is_err()
        {
            self.root_lost = true;
            self.gaps.insert(GAP_ROOT_IDENTITY_LOST);
            return false;
        }
        true
    }

    /// A start failed before anything was recorded (no process table yet):
    /// SIGKILL the group if that is provably safe. macOS: the H1 check.
    /// Elsewhere only while the root-exit thread has not seen (and so not
    /// reaped) the root: best effort, not an H1 guarantee.
    fn kill_group_unrecorded(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        let ours = self.root_is_our_unreaped_child();
        #[cfg(not(target_os = "macos"))]
        let ours = self.exit.get().is_none();
        if ours {
            imp::signal_group(self.root, imp::Sig::Kill);
        }
        ours
    }

    #[cfg(not(target_os = "macos"))]
    fn group_is_ours_by_members(&self, sys: &System, alive: &[(u32, u64)]) -> bool {
        if self
            .known
            .get(&self.root)
            .is_some_and(|s| running(sys, self.root, *s))
        {
            return true;
        }
        alive.iter().any(|(pid, start)| {
            *pid != self.root
                && running(sys, *pid, *start)
                && self.unique_ok(*pid)
                && imp::pgid_of(*pid) == Some(self.root)
        })
    }

    /// M1 pass: add processes whose creator is recorded. True if any.
    fn lineage_pass(&mut self) -> bool {
        let Some(l) = self.lineage.clone() else {
            return false;
        };
        let a = l.adopt(
            &self.known,
            &mut self.uniques,
            std::process::id(),
            &mut self.m1_cache,
        );
        if !a.complete {
            self.lineage_incomplete = true;
        }
        // DECISION-lineage-gone-unread (c477a 11-13): a recorded process gone
        // before its unique id was read is the G1 case — widen the orphan
        // check (latched, like the fork watch's own flag), never "incomplete"
        if a.gone_unread > 0 {
            self.unread_gone = true;
        }
        for f in &a.found {
            if self.known.insert(f.pid, f.start).is_none() {
                self.found_by_lineage.push(f.pid);
            }
        }
        !a.found.is_empty()
    }

    /// Extra identity check for a process whose unique id was recorded.
    /// Only ever refuses; a process without a recorded id relies on the
    /// `(pid, start_time)` check alone, as before.
    fn unique_ok(&self, pid: u32) -> bool {
        match (self.lineage.as_ref(), self.uniques.get(&pid)) {
            (Some(l), Some(u)) => l.same_unique(pid, *u),
            _ => true,
        }
    }

    fn forks_seen(&self) -> u64 {
        #[cfg(target_os = "macos")]
        if let Some(w) = &self.watch {
            return w.forks_seen();
        }
        0
    }

    /// Layer 2: add every live process whose parent is a recorded process.
    /// Call periodically while the session runs.
    pub fn scan(&mut self) -> std::io::Result<()> {
        let mut sys = new_system()?;
        refresh(&mut sys, false);
        self.scan_with(&sys);
        Ok(())
    }

    fn scan_with(&mut self, sys: &System) {
        self.absorb();
        self.release_reused(sys);
        // start times from this refresh validate the M1 cache (M4)
        self.m1_cache.starts = sys
            .processes()
            .iter()
            .map(|(p, pr)| (p.as_u32(), pr.start_time()))
            .collect();
        self.ppid_scan(sys);
        if self.lineage_pass() {
            self.ppid_scan(sys);
        }
    }

    /// M1 (afb95 REVIEW-pr945): a record whose pid this read shows held by
    /// another process (in the table, another start time) is dead for sure;
    /// it gives up the key so the new owner is judged by the usual rules
    /// (adopted if it is ours, left alone if not). A pid missing from the
    /// table, or whose start cannot be read at all, is not proof: the record
    /// stays ([`reused`]). The root is never released (macOS keeps it
    /// unreaped, H1).
    fn release_reused(&mut self, sys: &System) {
        let reused: Vec<(u32, u64)> = self
            .known
            .iter()
            .filter(|(pid, start)| {
                **pid != self.root
                    && sys
                        .process(Pid::from_u32(**pid))
                        .is_some_and(|p| reused(p.start_time(), **start, || start_fallback(**pid)))
            })
            .map(|(p, s)| (*p, *s))
            .collect();
        for (pid, start) in reused {
            // gone before its unique id was read, as in `lineage_pass`: the
            // orphan check is widened
            if self.lineage.is_some() && !self.uniques.contains_key(&pid) {
                self.unread_gone = true;
            }
            self.release(pid, start);
        }
    }

    fn release(&mut self, pid: u32, start: u64) {
        self.known.remove(&pid);
        self.uniques.remove(&pid);
        self.released.insert((pid, start));
    }

    fn ppid_scan(&mut self, sys: &System) {
        let me = std::process::id();
        loop {
            let mut added = false;
            for (pid, p) in sys.processes() {
                let pid = pid.as_u32();
                if pid == me || self.known.contains_key(&pid) {
                    continue;
                }
                if let Some(parent) = p.parent() {
                    let ppid = parent.as_u32();
                    if let Some(&pstart) = self.known.get(&ppid) {
                        // A child cannot be older than its recorded parent.
                        // That alone never catches a reused parent pid (the
                        // new owner and its children are always newer), so
                        // the parent must also be, in this same read, the
                        // process recorded: 39ac5's stop SIGTERMed Andy's own
                        // swap script, a child of a zsh that held a pid the
                        // seat's tree (45362 entries) had once recorded
                        // (READ-swap-kill-tree-18992-1208). A dead entry is
                        // never anyone's parent.
                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid);
                        if p.start_time() >= pstart && parent_ours {
                            self.known.insert(pid, p.start_time());
                            self.note_unique(pid, p.start_time());
                            added = true;
                        }
                    }
                }
            }
            if !added {
                break;
            }
        }
    }

    /// Layer 3: same-user processes that carry this session's marker.
    /// What the fork watcher has recorded is merged first, so the sweep only
    /// claims what no other layer found (043dd #510: with readable
    /// environments it took the watcher's finds as `found_by_marker`).
    pub fn sweep_marker(&mut self) -> std::io::Result<()> {
        self.absorb();
        let mut sys = new_system()?;
        refresh(&mut sys, true);
        self.sweep_with(&sys);
        self.scan_with(&sys);
        Ok(())
    }

    fn sweep_with(&mut self, sys: &System) {
        self.release_reused(sys);
        let want = format!("{SESSION_ENV}={}", self.session_id);
        let me = std::process::id();
        for (pid, p) in sys.processes() {
            let pid = pid.as_u32();
            if pid == me || self.known.contains_key(&pid) {
                continue;
            }
            if p.environ()
                .iter()
                .any(|e| e.to_str() == Some(want.as_str()))
            {
                self.known.insert(pid, p.start_time());
                self.note_unique(pid, p.start_time());
                self.found_by_marker.push(pid);
            }
        }
    }

    fn alive(&self, sys: &System) -> Vec<(u32, u64)> {
        self.known
            .iter()
            .filter(|(pid, start)| counts_as_alive(ident_of(sys, **pid, **start)))
            .map(|(p, s)| (*p, *s))
            .collect()
    }

    fn wait_gone(&mut self, grace: Duration) -> std::io::Result<Vec<(u32, u64)>> {
        let op = crate::timers::TREE_CANCEL_WAIT.begin(Some(Instant::now() + grace));
        loop {
            let mut sys = new_system()?;
            refresh(&mut sys, false);
            self.scan_with(&sys);
            let alive = self.alive(&sys);
            if alive.is_empty() || !op.tick() {
                return Ok(alive);
            }
        }
    }

    /// Cancel: graceful interrupt, then terminate, then kill; verify by
    /// `(pid, start_time)`. Idempotent: calling it again on a clean tree just
    /// verifies.
    pub fn cancel(&mut self, grace: Duration) -> std::io::Result<Report> {
        self.sweep_marker()?;
        let mut steps = Vec::new();
        let alive = self.wait_gone(Duration::ZERO)?;
        if !alive.is_empty() {
            let mut sys = new_system()?;
            refresh(&mut sys, false);
            if self.signal_checked(&sys, &alive, To::Group, imp::Sig::Interrupt) {
                steps.push(Step {
                    signal: "SIGINT(group)",
                    targets: vec![self.root],
                });
            }
            self.wait_gone(grace)?;
        }
        self.cleanup_into(grace, steps)
    }

    /// After the CLI exited by itself: stop anything it left behind.
    pub fn cleanup(&mut self, grace: Duration) -> std::io::Result<Report> {
        self.sweep_marker()?;
        self.cleanup_into(grace, Vec::new())
    }

    fn cleanup_into(&mut self, grace: Duration, mut steps: Vec<Step>) -> std::io::Result<Report> {
        // C4: the orphans were under the reaper only while it ran; one the seat ended early
        // (no `done`, not running) lost them to init
        let reaper_kept = self.reaper_kept();
        // pv16 (3e53b RULING-pv16-orphans rule 1): only a seat whose reaper said ON (Linux)
        let reaper_on = self.reports.as_ref().is_some_and(|r| r.on(Duration::ZERO));
        for sig in [imp::Sig::Terminate, imp::Sig::Kill] {
            let _ = self.sweep_marker();
            let mut alive = self.wait_gone(Duration::ZERO)?;
            if alive.is_empty() {
                break;
            }
            // the KILL round's 2 s: the steps under the reaper take part of it, never more
            // (rule 3: the stop's total deadline is not extended)
            let kill_until = Instant::now() + Duration::from_secs(2);
            if sig == imp::Sig::Kill && reaper_on {
                let (done, left) =
                    self.kill_under_the_reaper(&mut steps, kill_until - Duration::from_secs(1))?;
                if let Some(gap) = reaper_steps_gap(done, left.len()) {
                    self.gaps.insert(gap);
                }
                alive = left;
                if alive.is_empty() {
                    break;
                }
            }
            let mut sys = new_system()?;
            refresh(&mut sys, false);
            if self.signal_checked(&sys, &alive, To::Group, sig) {
                steps.push(Step {
                    signal: sig.group_name(),
                    targets: vec![self.root],
                });
            }
            let mut targets = Vec::new();
            for &(pid, start) in &alive {
                if self.signal_checked(&sys, &alive, To::Pid(pid, start), sig) {
                    targets.push(pid);
                }
            }
            steps.push(Step {
                signal: sig.name(),
                targets,
            });
            // without the reaper's steps the KILL round waits its 2 s as before
            self.wait_gone(if sig != imp::Sig::Kill {
                grace
            } else if reaper_on {
                kill_until.saturating_duration_since(Instant::now())
            } else {
                Duration::from_secs(2)
            })?;
        }
        // rule 5: a reaper killed with its children kept nothing (no adopted, no clean)
        let reaper_kept = reaper_kept && !self.gaps.contains(GAP_REAPER_KILLED_WITH_CHILDREN);
        let exit_code = self.exit.get().and_then(|s| s.code);
        // H1: every signal of this stop has been sent; only now may the root
        // be reaped (and its pid / group number become reusable)
        self.reap_root();
        let _ = self.sweep_marker();
        let mut survivors: Vec<u32> = self
            .wait_gone(Duration::ZERO)?
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        let check = self.check_candidates();
        survivors.extend(&check.marked_alive);
        // read before check.unreadable moves into the report
        let older = all_older(check.older, check.unreadable.len());
        Ok(Report {
            steps,
            survivors,
            tree_size: self.known.len() + self.released.len(),
            found_by_marker: self.found_by_marker.clone(),
            found_by_watch: self.found_by_watch.clone(),
            forks_seen: self.forks_seen(),
            found_by_lineage: self.found_by_lineage.clone(),
            lineage_unavailable: (self.lineage.is_none()
                && !(self.lineage_not_needed && reaper_kept))
                || self.lineage_incomplete,
            adopted_by_subreaper: self.lineage_not_needed && reaper_kept,
            containment_proven: false,
            candidates: check.count,
            candidates_unreadable: check.unreadable,
            candidates_unreadable_comm: check.unreadable_comm,
            candidates_other_coalition: check.other_coalition,
            candidates_other_coalition_comm: check.other_coalition_comm,
            candidates_unreadable_older: older,
            candidates_unreadable_older_start: check.older_start,
            candidates_complete: check.complete,
            orphan_candidates_extra: check.extra,
            known_gaps: self.gaps.iter().copied().collect(),
            exit_code,
        })
    }

    /// DECISION-23 (c)/(d), run only at the end of a cancel / cleanup (never in
    /// the idle loop): read each candidate's environment once. Our marker on a
    /// live one = ours and still running; an unreadable or empty environment =
    /// cannot be ruled out. Nothing here is ever signalled.
    fn check_candidates(&mut self) -> CandidateCheck {
        let (Some(l), Some(&root_unique)) = (self.lineage.clone(), self.uniques.get(&self.root))
        else {
            // the reaper (Linux) keeps orphans under the recorded root: no candidates to read
            return CandidateCheck {
                complete: self.lineage_not_needed,
                ..CandidateCheck::default()
            };
        };
        self.absorb();
        let c = l.late_exec_candidates(
            root_unique,
            std::process::id(),
            &self.known,
            self.unread_gone,
        );
        let mut out = CandidateCheck {
            count: c.pids.len(),
            extra: c.extra,
            complete: c.complete,
            ..CandidateCheck::default()
        };
        if c.pids.is_empty() {
            return out;
        }
        let Ok(mut sys) = new_system() else {
            out.complete = false;
            return out;
        };
        refresh(&mut sys, true);
        let want = format!("{SESSION_ENV}={}", self.session_id);
        for pid in c.pids {
            let Some(p) = sys.process(Pid::from_u32(pid)) else {
                // #614 CI (macOS 26): not in the process table read is not
                // proof it is gone; never drop it on a guess.
                match missing_from_table(l.unique_read(pid)) {
                    Missing::Unreadable => {
                        out.older_start.push(None);
                        out.unreadable.push(pid);
                        out.unreadable_comm.push(NOT_IN_TABLE.to_string());
                    }
                    Missing::Gone => {}
                    Missing::Incomplete => out.complete = false,
                }
                continue;
            };
            let env = candidate_env(pid, p);
            let marked = marked_of(&env, &want);
            let comm = p.name().to_string_lossy().into_owned();
            match classify(marked, self.coalition, || coalition_of(pid)) {
                Candidate::Ours => {
                    self.known.insert(pid, p.start_time());
                    self.found_by_marker.push(pid);
                    out.marked_alive.push(pid);
                }
                Candidate::NotOurs => {}
                Candidate::Unreadable => {
                    let older = started_before(pid, self.root_start());
                    out.older += usize::from(older.is_some());
                    out.older_start.push(older);
                    out.unreadable.push(pid);
                    out.unreadable_comm.push(comm);
                }
                Candidate::OtherCoalition => {
                    out.other_coalition.push(pid);
                    out.other_coalition_comm.push(comm);
                }
            }
        }
        out
    }

    /// pv16 steps 1 and 2 (3e53b RULING-pv16-orphans rules 2' and 3): SIGKILL each recorded
    /// process but the reaper (the root, by pid and start) one by one through
    /// [`Self::signal_checked`], never the group: the recorded ones are the root's descendants
    /// by parent and start ([`Self::ppid_scan`]), so one that left the group (`setsid`) is in
    /// them too. Up to 3 passes, for one forked in between. Then wait until `until` for the
    /// reaper's `done` and for the root to end. Returns whether `done` came and what still runs.
    fn kill_under_the_reaper(
        &mut self,
        steps: &mut Vec<Step>,
        until: Instant,
    ) -> std::io::Result<(bool, Vec<(u32, u64)>)> {
        let root = (self.root, self.known.get(&self.root).copied());
        for _ in 0..3 {
            let alive = self.wait_gone(Duration::ZERO)?;
            let under: Vec<(u32, u64)> = alive
                .iter()
                .copied()
                .filter(|&(pid, start)| (pid, Some(start)) != root)
                .collect();
            if under.is_empty() {
                break;
            }
            let mut sys = new_system()?;
            refresh(&mut sys, false);
            let mut targets = Vec::new();
            for &(pid, start) in &under {
                if self.signal_checked(&sys, &alive, To::Pid(pid, start), imp::Sig::Kill) {
                    targets.push(pid);
                }
            }
            steps.push(Step {
                signal: "SIGKILL(under the reaper)",
                targets,
            });
        }
        let done = self
            .reports
            .clone()
            .is_some_and(|r| r.done(until.saturating_duration_since(Instant::now())));
        let left = self.wait_gone(if done {
            until.saturating_duration_since(Instant::now())
        } else {
            Duration::ZERO
        })?;
        Ok((done, left))
    }

    /// C4 (3e53b REVIEW-subreaper r2): the seat's reaper is the one started (same pid and start)
    /// and still running, or it said `done` before it left. No reaper: nothing to check.
    fn reaper_kept(&self) -> bool {
        let Some(r) = &self.reports else {
            return true;
        };
        let start = self.known.get(&self.root).copied();
        start.is_some_and(|s| running_now(self.root, s)) || r.done(Duration::from_millis(500))
    }

    /// Wait for the CLI itself to exit (it may leave descendants running).
    pub fn wait_root(&mut self, timeout: Duration) -> std::io::Result<Option<i32>> {
        Ok(self.exit.wait(timeout).map(|s| s.code.unwrap_or(-1)))
    }

    /// The root's exit, if it has exited (never blocks, never reaps).
    pub fn root_end(&self) -> Option<RootEnd> {
        self.exit.get()
    }

    /// Reap the root if it has exited. Called after the last signal of a
    /// stop; afterwards no group signal is sent from this handle.
    fn reap_root(&mut self) {
        if self.own_wait {
            self.reap_own();
            return;
        }
        if self.exit.get().is_none() {
            return; // still running: keep it (a later stop may still need it)
        }
        if let Some(mut c) = self.child.take() {
            if !matches!(c.try_wait(), Ok(Some(_))) {
                // exited per M5 but not reapable now: keep trying on drop
                self.child = Some(c);
            }
        }
    }
}

impl TreeHandle {
    /// `own_wait`: reap the root if it has exited (never blocks), and record
    /// its end the way the root-exit thread would have.
    fn reap_own(&mut self) {
        if let Some(mut c) = self.child.take() {
            match c.try_wait() {
                Ok(Some(st)) => self.exit.set(root_end_of_status(&st)),
                _ => self.child = Some(c),
            }
        }
    }
}

fn root_end_of_status(st: &std::process::ExitStatus) -> RootEnd {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(st);
    #[cfg(not(unix))]
    let signal = None;
    RootEnd {
        code: st.code(),
        signal,
    }
}

impl Drop for TreeHandle {
    /// Never leave our exited root as a zombie for aibd's lifetime. A root
    /// still running is left alone (dropping a handle is not a stop).
    fn drop(&mut self) {
        if self.own_wait {
            self.reap_own();
            return;
        }
        if self.exit.get().is_some() {
            if let Some(c) = self.child.as_mut() {
                let _ = c.try_wait();
            }
        }
    }
}

#[cfg(unix)]
mod imp {
    use nix::sys::signal::{kill, killpg, Signal};
    use nix::unistd::Pid;
    use std::os::unix::process::CommandExt;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Sig {
        Interrupt,
        Terminate,
        Kill,
    }

    impl Sig {
        fn nix(self) -> Signal {
            match self {
                Sig::Interrupt => Signal::SIGINT,
                Sig::Terminate => Signal::SIGTERM,
                Sig::Kill => Signal::SIGKILL,
            }
        }
        pub fn name(self) -> &'static str {
            match self {
                Sig::Interrupt => "SIGINT",
                Sig::Terminate => "SIGTERM",
                Sig::Kill => "SIGKILL",
            }
        }
        pub fn group_name(self) -> &'static str {
            match self {
                Sig::Interrupt => "SIGINT(group)",
                Sig::Terminate => "SIGTERM(group)",
                Sig::Kill => "SIGKILL(group)",
            }
        }
    }

    pub fn new_group(c: &mut std::process::Command) {
        c.process_group(0);
    }

    /// Process group of `pid`, `None` if it cannot be read. macOS no longer
    /// needs it (H1 keeps the root unreaped instead of trusting a member).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn pgid_of(pid: u32) -> Option<u32> {
        let p = i32::try_from(pid).ok()?;
        nix::unistd::getpgid(Some(Pid::from_raw(p)))
            .ok()
            .and_then(|g| u32::try_from(g.as_raw()).ok())
    }

    pub fn signal_group(leader: u32, s: Sig) {
        if let Ok(p) = i32::try_from(leader) {
            let _ = killpg(Pid::from_raw(p), s.nix());
        }
    }

    pub fn signal_pid(pid: u32, s: Sig) {
        if let Ok(p) = i32::try_from(pid) {
            let _ = kill(Pid::from_raw(p), s.nix());
        }
    }
}

#[cfg(windows)]
mod imp {
    //! Windows: Job Object path not implemented yet (ADR 0004). Until it is,
    //! every operation is a no-op, so `cancel` reports survivors honestly
    //! instead of pretending the tree is gone. UNVERIFIED-desktop.

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Sig {
        Interrupt,
        Terminate,
        Kill,
    }

    impl Sig {
        pub fn name(self) -> &'static str {
            match self {
                Sig::Interrupt => "CTRL_BREAK(unimplemented)",
                Sig::Terminate => "TERMINATE(unimplemented)",
                Sig::Kill => "TERMINATE_JOB(unimplemented)",
            }
        }
        pub fn group_name(self) -> &'static str {
            self.name()
        }
    }

    pub fn new_group(_c: &mut std::process::Command) {}
    pub fn pgid_of(_pid: u32) -> Option<u32> {
        None
    }
    pub fn signal_group(_leader: u32, _s: Sig) {}
    pub fn signal_pid(_pid: u32, _s: Sig) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DECISION-614-l2-knife (043dd + Codex, a9136 11-12): from a whole
    /// KERN_PROCARGS2 answer to the classification, on every platform. A
    /// cleared environment followed by the apple strings is unreadable, never
    /// "not ours"; knife L2a (an empty read counted as "no marker") turns it
    /// red whatever the OS or the fork watcher does. This does not prove which
    /// reader `candidate_env` uses (that is the real `env -i` test below and
    /// knife L2 where sysinfo misreads), nor sysctl or pid races.
    #[test]
    fn a_cleared_environment_with_apple_strings_is_unreadable_not_ours() {
        let want = format!("{SESSION_ENV}=s-1");
        let class = |body: &[u8], session: Option<u64>, coalition: Result<u64, SysError>| {
            let mut b = 2_i32.to_ne_bytes().to_vec();
            b.extend_from_slice(body);
            let env: Vec<Vec<u8>> = aib_sys::procargs::environ(&b)
                .unwrap_or_default()
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect();
            classify(marked_of(&env, &want), session, || coalition)
        };
        let cleared = b"/bin/sleep\0\0\0\0/bin/sleep\x0030\0\0\0\0\0ptr_munge=\0\0main_stack=\0";
        assert_eq!(class(cleared, Some(7), Ok(7)), Candidate::Unreadable);
        assert_eq!(class(cleared, Some(7), Ok(9)), Candidate::OtherCoalition);
        let ours = format!("/bin/sleep\0\0/bin/sleep\x0030\0{want}\0HOME=/h\0\0\0ptr_munge=\0");
        assert_eq!(class(ours.as_bytes(), Some(7), Ok(7)), Candidate::Ours);
        let other = b"/bin/sleep\0\0/bin/sleep\x0030\0HOME=/h\0\0\0ptr_munge=\0";
        assert_eq!(class(other, Some(7), Ok(7)), Candidate::NotOurs);
        // the buffer stops after the arguments (macOS 27, another process)
        let cut = b"/bin/sleep\0\0/bin/sleep\x0030\0";
        assert_eq!(class(cut, Some(7), Ok(7)), Candidate::Unreadable);
    }

    /// Knife L2 probe (run with --ignored by the knife step only): does
    /// sysinfo read a cleared environment as variables on this machine? When
    /// it does not (macOS 27 shows no environment of another process at all),
    /// knife L2 cannot bite here and is skipped by name, not counted as bitten.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "probe for knife L2, run by the knife step"]
    fn probe_sysinfo_reads_a_cleared_environment_as_variables() {
        let mut child = Command::new("/usr/bin/env")
            .args(["-i", "/bin/sleep", "5"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let t = Instant::now();
        let env = loop {
            let mut sys = new_system().unwrap();
            refresh(&mut sys, true);
            if let Some(p) = sys.process(Pid::from_u32(pid)) {
                if p.name().to_string_lossy() == "sleep" {
                    break p.environ().len();
                }
            }
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "env -i never became sleep"
            );
            #[allow(clippy::disallowed_methods)] // test pacing only
            std::thread::sleep(Duration::from_millis(20));
        };
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            env > 0,
            "sysinfo reads the cleared environment correctly here"
        );
    }

    /// 043dd #614 L2, made deterministic (a9136 11-12): a late-exec candidate
    /// started with a cleared environment reads as an empty environment, so it
    /// is kept (unreadable or other coalition), never let go as "not ours".
    /// sysinfo's own read on macOS returns the apple strings (`ptr_munge=` …)
    /// as variables: a readable environment without our marker. The grandchild
    /// test in tests/tree.rs reaches this read only when the fork watcher
    /// missed the middle process, so a knife there bites only now and then.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_cleared_environment_reads_as_empty_not_as_apple_strings() {
        let mut child = Command::new("/usr/bin/env")
            .args(["-i", "/bin/sleep", "5"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let t = Instant::now();
        let env = loop {
            let mut sys = new_system().unwrap();
            refresh(&mut sys, true);
            if let Some(p) = sys.process(Pid::from_u32(pid)) {
                if p.name().to_string_lossy() == "sleep" {
                    break candidate_env(pid, p);
                }
            }
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "env -i never became sleep"
            );
            #[allow(clippy::disallowed_methods)] // test pacing only
            std::thread::sleep(Duration::from_millis(20));
        };
        let _ = child.kill();
        let _ = child.wait();
        let shown: Vec<String> = env
            .iter()
            .map(|e| String::from_utf8_lossy(e).into_owned())
            .collect();
        assert!(env.is_empty(), "a cleared environment read as {shown:?}");
    }

    /// c477a #614 M1 / M2: a candidate missing from the table is reported when
    /// it is still there, skipped only when really gone, and an unreadable
    /// answer leaves the check incomplete.
    #[test]
    fn a_candidate_missing_from_the_table_is_never_dropped_on_a_guess() {
        assert_eq!(missing_from_table(Ok(7)), Missing::Unreadable);
        assert_eq!(missing_from_table(Err(SysError::Gone)), Missing::Gone);
        for e in [
            SysError::PermissionDenied,
            SysError::Os(5),
            SysError::Unknown,
            SysError::Unsupported,
        ] {
            assert_eq!(missing_from_table(Err(e)), Missing::Incomplete);
        }
    }

    /// G1 (043dd efbe548d M1): sysinfo's 0 for a setuid process is checked
    /// through the fallback; an unchecked one is never dropped from "alive"
    /// and never counts as running for a signal.
    #[test]
    fn a_setuid_process_with_no_sysinfo_start_is_checked_through_the_fallback() {
        let never = || -> Result<u64, SysError> { panic!("fallback asked") };
        assert_eq!(ident(100, 100, never), Ident::Running);
        assert_eq!(ident(50, 100, never), Ident::Gone);
        assert_eq!(ident(0, 100, || Ok(100)), Ident::Running);
        assert_eq!(ident(0, 100, || Ok(99)), Ident::Gone);
        assert_eq!(ident(0, 100, || Err(SysError::Gone)), Ident::Gone);
        assert_eq!(
            ident(0, 100, || Err(SysError::PermissionDenied)),
            Ident::Unverified
        );
        assert_eq!(ident(0, 100, || Err(SysError::Unknown)), Ident::Unverified);
    }

    /// afb95 12-11 M1: the login of a terminal (root's: sysinfo reads its start as 0) on the pid
    /// of a child long gone is another process, so the record gives up the key. The recorded
    /// process itself, and one nothing could be read of, keep it.
    #[test]
    fn a_pid_is_reused_only_when_another_start_was_read() {
        let never = || -> Result<u64, SysError> { panic!("fallback asked") };
        assert!(reused(150, 100, never), "reason: another_start_kept");
        assert!(!reused(100, 100, never), "reason: our_own_released");
        assert!(reused(0, 100, || Ok(150)), "reason: roots_process_kept");
        assert!(!reused(0, 100, || Ok(100)), "reason: our_setuid_released");
        for e in [
            SysError::Gone,
            SysError::PermissionDenied,
            SysError::Unknown,
        ] {
            assert!(!reused(0, 100, || Err(e)), "reason: released_unread");
        }
        assert!(
            !reused(0, 0, || Ok(150)),
            "reason: an_unread_record_released"
        );
    }

    /// G1 (043dd M1, 1ced7 cbfaa52f): a launchd service in a coalition of
    /// its own is let go; anything not read, or a failed self-check, keeps
    /// the rule before G1.
    #[test]
    fn a_candidate_is_let_go_only_in_a_coalition_read_as_different() {
        assert!(other_coalition(Some(7), Ok(8)));
        assert!(
            !other_coalition(Some(7), Ok(7)),
            "same coalition: still checked"
        );
        assert!(
            !other_coalition(Some(7), Err(SysError::PermissionDenied)),
            "unread: kept"
        );
        assert!(
            !other_coalition(Some(7), Err(SysError::Gone)),
            "unread: kept"
        );
        assert!(
            !other_coalition(None, Ok(8)),
            "self-check failed: no filter"
        );
    }

    /// G1 coalition, the 1ced7 c25144e1 desktop stop: pid 43028 DockHelper
    /// (ppid 1, unreadable) next to 043dd's MEASURE-G1-coalition numbers
    /// (aibd's coalition 481, a launchd service its own, 75991). The
    /// session's own re-parented orphan stays in 481 and stays checked; the
    /// marker wins over any coalition; a readable candidate never needs one.
    #[test]
    fn the_dockhelper_candidate_is_let_go_and_our_orphan_is_kept() {
        let s = Some(481);
        assert_eq!(classify(None, s, || Ok(75991)), Candidate::OtherCoalition);
        assert_eq!(classify(None, s, || Ok(481)), Candidate::Unreadable);
        assert_eq!(
            classify(None, s, || Ok(0)),
            Candidate::Unreadable,
            "0 is not another coalition"
        );
        assert_eq!(classify(Some(true), s, || Ok(75991)), Candidate::Ours);
        assert_eq!(
            classify(Some(false), s, || Err(SysError::Unknown)),
            Candidate::NotOurs
        );
        assert_eq!(
            classify(None, s, || Err(SysError::PermissionDenied)),
            Candidate::Unreadable,
            "coalition not read: kept"
        );
        assert_eq!(
            classify(None, None, || Ok(75991)),
            Candidate::Unreadable,
            "self-check failed: the rule before"
        );
    }

    /// G1 self-check: a root read as aibd's own turns the filter on; one
    /// gone before it was read uses aibd's own; one read as another
    /// coalition turns it off for good; aibd's own unread = off.
    #[test]
    fn the_coalition_self_check() {
        let gone = || Err(SysError::Gone);
        assert_eq!(coalition_rule(Ok(481), Ok(481), false), (Some(481), false));
        assert_eq!(coalition_rule(Ok(481), gone(), false), (Some(481), false));
        for e in [SysError::PermissionDenied, SysError::Unknown] {
            assert_eq!(coalition_rule(Ok(481), Err(e), false), (None, false));
        }
        assert_eq!(coalition_rule(Ok(481), Ok(75991), false), (None, true));
        assert_eq!(coalition_rule(Ok(481), Ok(481), true), (None, false));
        assert_eq!(
            coalition_rule(Err(SysError::Unknown), Ok(481), false),
            (None, false)
        );
        assert_eq!(coalition_rule(Ok(0), Ok(0), false), (None, false));
    }

    /// 5d33a 11-18: older = read, strictly before, against a recorded root; macOS only.
    #[test]
    fn a_candidate_is_older_only_when_it_started_strictly_before_a_recorded_root() {
        let me = std::process::id();
        #[cfg(target_os = "macos")]
        {
            use aib_sys::ProcessInfo;
            let start = aib_sys::Macos.bsd_info(me).unwrap().start_sec;
            assert_eq!(super::started_before(me, Some(start + 1)), Some(start));
            assert_eq!(
                super::started_before(me, Some(start)),
                None,
                "the same second is not before"
            );
        }
        if cfg!(target_os = "macos") {
            assert!(super::started_before(me, Some(u64::MAX)).is_some());
        } else {
            assert_eq!(
                super::started_before(me, Some(u64::MAX)),
                None,
                "not macOS: never"
            );
        }
        assert_eq!(super::started_before(me, Some(0)), None);
        assert_eq!(
            super::started_before(me, None),
            None,
            "no recorded root: no"
        );
        assert_eq!(
            super::started_before(u32::MAX, Some(u64::MAX)),
            None,
            "not read: no"
        );
        assert!(super::all_older(2, 2));
        assert!(!super::all_older(1, 2), "one not read as older");
        assert!(
            !super::all_older(0, 0),
            "none unreadable is not this reason"
        );
    }

    /// G1: a root started by aibd is in aibd's coalition (macOS), so the
    /// filter is on; elsewhere it stays off.
    #[test]
    fn a_root_started_here_turns_the_coalition_filter_on_only_on_macos() {
        // a program that waits ~5 s on each platform (no /bin/sleep on Windows)
        let mut cmd = if cfg!(windows) {
            let mut w = std::process::Command::new("cmd");
            w.args(["/C", "ping", "-n", "6", "127.0.0.1"])
                .stdout(std::process::Stdio::null());
            w
        } else {
            let mut u = std::process::Command::new("/bin/sleep");
            u.arg("5");
            u
        };
        let mut c = cmd.spawn().unwrap();
        let got = session_coalition(coalition_of(c.id()));
        let _ = c.kill();
        let _ = c.wait();
        assert_eq!(got.is_some(), cfg!(target_os = "macos"));
    }

    #[test]
    fn an_unverified_process_still_counts_as_alive() {
        assert!(counts_as_alive(Ident::Running));
        assert!(counts_as_alive(Ident::Unverified));
        assert!(!counts_as_alive(Ident::Gone));
    }

    fn rep() -> Report {
        Report {
            candidates_complete: true,
            ..Report::default()
        }
    }

    /// DECISION-23: without proven containment the best a cancel can say is
    /// `unverified` / `observed_clean`; survivors win over everything.
    #[test]
    fn a_known_gap_is_never_observed_clean_and_comes_after_lineage() {
        // 043dd #510 H1 / M1: a miss some layer knows about names itself
        let r = Report {
            known_gaps: vec!["fork_watch_stopped", GAP_ROOT_UNRECORDED],
            ..rep()
        };
        assert_eq!(r.clean_status(), "unverified");
        assert_eq!(r.unverified_reason(), Some("fork_watch_stopped"));
        assert_eq!(
            r.tree_status(),
            aib_core::outcome::Tree::Unverified("fork_watch_stopped")
        );
        let r = Report {
            known_gaps: vec![GAP_ROOT_UNRECORDED],
            lineage_unavailable: true,
            ..rep()
        };
        assert_eq!(r.unverified_reason(), Some("lineage_unavailable"));
        let r = Report {
            known_gaps: vec![GAP_ROOT_UNRECORDED],
            survivors: vec![7],
            ..rep()
        };
        assert_eq!(r.tree_status(), aib_core::outcome::Tree::NotClean);
        assert_eq!(
            rep().tree_status(),
            aib_core::outcome::Tree::Unverified("observed_clean")
        );
    }

    /// pv16 (3e53b RULING-pv16-orphans rules 5 and 6 K3): when the steps under the reaper
    /// did not end the tree (no `done`, or something left), the stop names the gap and is
    /// never observed_clean or adopted; with `done` and nothing left there is no gap.
    #[test]
    fn a_reaper_killed_with_its_children_is_a_gap_never_observed_clean() {
        assert_eq!(reaper_steps_gap(true, 0), None, "reason: gap_after_done");
        for (done, left) in [(false, 0), (true, 1), (false, 2)] {
            assert_eq!(
                reaper_steps_gap(done, left),
                Some(GAP_REAPER_KILLED_WITH_CHILDREN),
                "reason: no_gap done={done} left={left}"
            );
        }
        let r = Report {
            known_gaps: vec![GAP_REAPER_KILLED_WITH_CHILDREN],
            ..rep()
        };
        assert_eq!(r.clean_status(), "unverified");
        assert_ne!(
            r.unverified_reason(),
            Some("observed_clean"),
            "reason: observed_clean_with_the_gap {r:?}"
        );
    }

    /// 3e53b RULING-linux-stop-unconfirmed M1 / L5: with lineage not needed (Linux subreaper)
    /// a stop may say observed_clean, never clean, and names the other-daemon blind spot; a
    /// lineage that is only off stays lineage_unavailable.
    #[test]
    fn a_subreaper_stop_may_be_observed_clean_and_names_its_blind_spot() {
        let r = Report {
            adopted_by_subreaper: true,
            ..rep()
        };
        assert_eq!(r.clean_status(), "unverified");
        assert_eq!(r.unverified_reason(), Some("observed_clean"));
        assert!(
            r.blind_spots().contains(&BLIND_SPOT_OTHER_DAEMON),
            "reason: no_other_daemon_spot {:?}",
            r.blind_spots()
        );
        assert!(!r.blind_spots().contains(&BLIND_SPOT_REPARENTED));
        let l = Lineage::not_needed("subreaper");
        assert!(l.is_not_needed() && !l.enabled(), "{l:?}");
        assert_eq!(l.selfcheck_status(), "not_needed:subreaper");
        for off in [
            Lineage::disabled("unsupported"),
            Lineage::disabled("failed:x"),
        ] {
            assert!(
                !off.is_not_needed(),
                "reason: off_reads_as_not_needed {off:?}"
            );
        }
    }

    #[test]
    fn decision_23_status_reason_and_blind_spots() {
        let r = rep();
        assert_eq!(r.clean_status(), "unverified");
        assert_eq!(r.unverified_reason(), Some("observed_clean"));
        assert_eq!(r.blind_spots(), BLIND_SPOTS_UNCONTAINED.to_vec());

        let r = Report {
            candidates_unreadable: vec![9],
            ..rep()
        };
        assert_eq!(r.unverified_reason(), Some("candidates_unreadable"));
        let r = Report {
            candidates_complete: false,
            ..rep()
        };
        assert_eq!(r.unverified_reason(), Some("candidates_incomplete"));
        let r = Report {
            lineage_unavailable: true,
            ..rep()
        };
        assert_eq!(r.unverified_reason(), Some("lineage_unavailable"));
        assert_eq!(r.blind_spots()[0], BLIND_SPOT_REPARENTED);

        let r = Report {
            survivors: vec![7],
            containment_proven: true,
            ..rep()
        };
        assert_eq!(r.clean_status(), "tree_not_clean");
        assert_eq!(r.unverified_reason(), None);

        // only proven containment with complete lineage may say clean
        let r = Report {
            containment_proven: true,
            ..rep()
        };
        assert_eq!(r.clean_status(), "clean");
        assert!(r.blind_spots().is_empty());
        let r = Report {
            containment_proven: true,
            lineage_unavailable: true,
            ..rep()
        };
        assert_eq!(r.clean_status(), "unverified");
    }
}
