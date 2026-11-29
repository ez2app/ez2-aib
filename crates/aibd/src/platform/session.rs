//! Platform-neutral session interface (sessions API preview.2). The API layer
//! (`crate::sessions`, a9136) only ever talks to these types; each platform
//! provides one [`SpawnFn`]:
//!
//! - macOS / POSIX: process group + recorded tree (`tree.rs`, a9136);
//! - Windows: one Job per session under J0 (`session_windows.rs`, 043dd),
//!   UNVERIFIED until it runs on a real machine.
//!
//! File boundary: BOUNDARY-sessions-win-043dd-1109 (11-09). Contract:
//! CONTRACT-sessions-preview2-a9136-1109 + a63ab rulings (H1 / H2 / H3).
//!
//! Every call that can block ([`Running::stop`], [`ExitWait::wait`]) is run by
//! the API layer off the async runtime (`spawn_blocking` or its own thread).

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::lineage::Lineage;

/// What to start, already validated by the API layer (absolute `argv[0]`,
/// existing absolute `cwd`, allowed env keys only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    /// `s_` + 16 hex; also the `AIBD_SESSION` marker value.
    pub id: String,
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    /// Added on top of what the child inherits from aibd ([`child_env`]); the
    /// platform then sets `AIBD_SESSION=<id>` last.
    pub env: Vec<(String, String)>,
    /// The policy's env names (`SessionPolicy::env`): aibd's own value of each
    /// is passed too, on top of [`BASE_ENV`] (T80). Filled by the API layer.
    pub pass: Vec<String>,
    /// stdin is a pipe aibd writes to ([`Running::take_input`]); otherwise the null device.
    /// Only a seat's session asks for it (S89-input, DECISION-council-seatinput §8).
    pub input: bool,
}

/// The write end of a session's stdin.
pub type Input = Box<dyn std::io::Write + Send>;

/// How the root process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    /// POSIX only: the signal name, e.g. `SIGKILL`. Windows never uses it.
    Signal(String),
    /// The root is over for us but its status cannot be told: macOS M5 could
    /// not read it because the root's identity was lost (reaped elsewhere).
    /// No code and no signal go on the wire (`exit_code: null`), never a made-up
    /// `-1` (043dd #544 Medium); the stop says why (`root_identity_lost`).
    Unknown,
}

impl Exit {
    pub fn code(&self) -> Option<i32> {
        match self {
            Exit::Code(c) => Some(*c),
            Exit::Signal(_) | Exit::Unknown => None,
        }
    }

    pub fn signal(&self) -> Option<&str> {
        match self {
            Exit::Code(_) | Exit::Unknown => None,
            Exit::Signal(s) => Some(s),
        }
    }
}

/// `stop.status` (contract §1, DECISION-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopStatus {
    /// Containment is proven: Windows only, when the Job is empty AND every
    /// handle opened beforehand says exited. Never on macOS.
    Clean,
    /// Nothing recorded is still running, but it cannot be proven that nothing
    /// escaped. The reason is a code from [`UNVERIFIED_REASONS`] or
    /// `job_error:<tag>` (Windows), never user text.
    Unverified(String),
    /// A recorded / marked process still runs (`survivors` lists them).
    TreeNotClean,
}

/// Every reason [`StopStatus::Unverified`] may carry, besides the Windows
/// `job_error:<tag>` family. Codes only; adding one is fine, renaming is not.
pub const UNVERIFIED_REASONS: &[&str] = &[
    // macOS: everything that can be seen is gone (the best macOS can say)
    "observed_clean",
    // M1 lineage off or a pass incomplete
    "lineage_unavailable",
    // the root was gone before it could be recorded
    "root_unrecorded",
    // the fork watcher knows it missed something
    "fork_watch_stopped",
    "fork_watch_unwatched",
    "fork_watch_list_failed",
    "fork_watch_child_unreadable",
    // DECISION-23 (c)/(d) candidates could not be read in full / at all
    "candidates_incomplete",
    "candidates_unreadable",
    // 5d33a 11-18: every unreadable candidate started before the session's root
    "candidates_unreadable_older",
    // bb7dc H1: the root could not be kept unreaped (reaped elsewhere, SIGCHLD
    // auto-reaps): the group number is no longer provably ours, so no group
    // signal was sent after that point
    "root_identity_lost",
    // the stop itself failed (an OS error while listing / signalling)
    "stop_failed",
    // a report whose reason could not be named (not reached today)
    "unclassified",
];

/// The only `unverified` reason that gives the slot back (a63ab 11-09 M1,
/// whitelist): it LOOKED and saw nothing left. Every other reason is "could
/// not look" (job errors, a lost root, unreadable candidates, a fork-watch
/// miss, ...) and keeps the slot; so does any reason not classified here.
pub const SLOT_RELEASING_REASONS: &[&str] = &["observed_clean"];

/// The marker every session process inherits (`AIBD_SESSION=<id>`).
pub const SESSION_ENV: &str = "AIBD_SESSION";

/// Windows reason prefix: `job_error:<tag>` (043dd).
pub const JOB_ERROR_PREFIX: &str = "job_error:";

impl StopStatus {
    /// The wire value of `stop.status`.
    pub fn as_str(&self) -> &'static str {
        match self {
            StopStatus::Clean => "clean",
            StopStatus::Unverified(_) => "unverified",
            StopStatus::TreeNotClean => "tree_not_clean",
        }
    }

    /// The wire value of `stop.reason` (only for `unverified`).
    pub fn reason(&self) -> Option<&str> {
        match self {
            StopStatus::Unverified(r) => Some(r),
            _ => None,
        }
    }
}

/// One signal step: what was sent and to whom (Windows: `job_terminate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    pub signal: String,
    pub targets: Vec<u32>,
}

/// F (1ced7 11-09 23:38): what the late-exec candidate check saw, so a
/// `candidates_unreadable` stop says which processes and which rule
/// (narrow, or the G1 widened orphan check) put them there. macOS only;
/// empty elsewhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct CandidateDiag {
    /// Candidates found (narrow + widened).
    pub count: usize,
    /// Of those, added only by the widened orphan check (G1 `unread_gone`).
    pub orphan_extra: usize,
    /// Candidates whose environment could not be read, at most
    /// [`UNREADABLE_LISTED`] of them (043dd #607 L1: a desktop can have a
    /// long run of launchd services; every record, event and log line
    /// carries this list).
    pub unreadable: Vec<UnreadableCandidate>,
    /// How many unreadable candidates were not listed. Left out of the JSON
    /// when 0. `count` is always the real total.
    #[serde(skip_serializing_if = "is_zero")]
    pub unreadable_more: usize,
    /// G1 coalition: unreadable candidates let go because they run in a
    /// coalition other than the session's (launchd services). Left out of
    /// the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_coalition: Vec<UnreadableCandidate>,
    /// Same limit for the coalition list.
    #[serde(skip_serializing_if = "is_zero")]
    pub other_coalition_more: usize,
}

/// A stop (a record's `stop`, or a `session.stop_unconfirmed` payload: both carry `survivors`
/// and `candidates`) where nothing of the session was left seen: no survivor and no candidate
/// that might be ours (unreadable, listed or past the list). Candidates let go — another
/// coalition's services, ones read as not ours, ones gone before they were read — do not count:
/// `candidates.count` is every candidate found, so it is not compared (0eed7 VERIFY-humanpath
/// 1f7fed004 H6: count 14, 13 other coalition, one mdworker gone in between). Callers also need
/// the stop to have looked everywhere: reason `observed_clean` (the slots' card, the page) or
/// the slot given back (`aibd ctl`). The record still says unverified (blind spots stay).
pub fn stop_seen_clean(stop: &serde_json::Value) -> bool {
    let c = &stop["candidates"];
    stop["survivors"].as_array().is_some_and(Vec::is_empty)
        && c["unreadable"].as_array().is_none_or(Vec::is_empty)
        && c["unreadable_more"].as_u64().unwrap_or(0) == 0
}

/// The most unreadable candidates one stop record lists.
pub const UNREADABLE_LISTED: usize = 16;

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One candidate: pid and the process name (not its arguments).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct UnreadableCandidate {
    pub pid: u32,
    pub comm: String,
    /// Its start (Unix seconds), read with its pid in one call, when it started strictly
    /// before the session's root (5d33a 11-18, N-ws-revive-held): what a rejoin lets go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
}

/// Result of one [`Running::stop`] (contract §1 `stop`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub status: StopStatus,
    pub survivors: Vec<u32>,
    pub tree_size: usize,
    pub signals: Vec<Signal>,
    /// What no layer here can rule out (macOS: always the DECISION-23 list).
    /// Windows: empty.
    pub blind_spots: Vec<&'static str>,
    /// F: the candidate check behind the status (see [`CandidateDiag`]).
    pub candidates: CandidateDiag,
}

impl Stop {
    /// State after a stop (H2, a63ab 11-09): `killed` / `exited` only when
    /// clean; otherwise `stop_unconfirmed`.
    pub fn confirmed(&self) -> bool {
        self.status == StopStatus::Clean
    }

    /// May the running-session slot be given back (H2)? Only when no recorded
    /// process is known to still run. This says the OBSERVED concurrency went
    /// down, not that the tree is proven gone (bb7dc 11-09): blind spots stay
    /// in the record, and the limit is not a resource-isolation boundary.
    pub fn releases_slot(&self) -> bool {
        let looked = match &self.status {
            StopStatus::Clean => true,
            StopStatus::Unverified(r) => SLOT_RELEASING_REASONS.contains(&r.as_str()),
            StopStatus::TreeNotClean => false,
        };
        looked && self.survivors.is_empty()
    }

    /// The macOS / POSIX mapping of a tree [`super::tree::Report`].
    pub fn from_report(r: &super::tree::Report) -> Stop {
        let status = match r.clean_status() {
            "clean" => StopStatus::Clean,
            "tree_not_clean" => StopStatus::TreeNotClean,
            _ => StopStatus::Unverified(r.unverified_reason().unwrap_or("unclassified").to_owned()),
        };
        Stop {
            status,
            survivors: r.survivors.clone(),
            tree_size: r.tree_size,
            signals: r
                .steps
                .iter()
                .map(|s| Signal {
                    signal: s.signal.to_owned(),
                    targets: s.targets.clone(),
                })
                .collect(),
            blind_spots: r.blind_spots(),
            candidates: CandidateDiag {
                count: r.candidates,
                orphan_extra: r.orphan_candidates_extra,
                unreadable_more: r
                    .candidates_unreadable
                    .len()
                    .saturating_sub(UNREADABLE_LISTED),
                unreadable: r
                    .candidates_unreadable
                    .iter()
                    .take(UNREADABLE_LISTED)
                    .enumerate()
                    .map(|(i, &pid)| UnreadableCandidate {
                        pid,
                        comm: r
                            .candidates_unreadable_comm
                            .get(i)
                            .cloned()
                            .unwrap_or_default(),
                        started: r
                            .candidates_unreadable_older_start
                            .get(i)
                            .copied()
                            .flatten(),
                    })
                    .collect(),
                other_coalition_more: r
                    .candidates_other_coalition
                    .len()
                    .saturating_sub(UNREADABLE_LISTED),
                other_coalition: r
                    .candidates_other_coalition
                    .iter()
                    .take(UNREADABLE_LISTED)
                    .enumerate()
                    .map(|(i, &pid)| UnreadableCandidate {
                        pid,
                        comm: r
                            .candidates_other_coalition_comm
                            .get(i)
                            .cloned()
                            .unwrap_or_default(),
                        started: None,
                    })
                    .collect(),
            },
        }
    }
}

/// Why a start failed (→ 422 `spawn_failed`). `tag` is a code such as
/// `enoent`, never a path or an argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnFail {
    pub tag: String,
    /// A process was started but could not be put under control nor
    /// confirmed gone (Windows: `Spawn(NotReaped)`, 043dd #539 M2): the API
    /// keeps the slot and records it. `None` = nothing is left running.
    pub left_running: Option<u32>,
}

impl SpawnFail {
    pub fn from_io(e: &std::io::Error) -> SpawnFail {
        use std::io::ErrorKind as K;
        let tag = match e.kind() {
            K::NotFound => "enoent".to_owned(),
            K::PermissionDenied => "eacces".to_owned(),
            _ => match e.raw_os_error() {
                Some(n) => format!("os_{n}"),
                None => "spawn_error".to_owned(),
            },
        };
        SpawnFail {
            tag,
            left_running: None,
        }
    }
}

/// Is `k` one of aibd's own variables? Case-insensitive on every platform:
/// Windows names are, and on POSIX dropping `aibd_x` too costs nothing.
pub fn is_aibd_key(k: &OsStr) -> bool {
    k.to_string_lossy()
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("AIBD_"))
}

fn same_key(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

/// The names a child inherits from aibd's own environment whatever the policy
/// says (T80): enough for a program to find its tools, home, locale and temp
/// folder. Anything else aibd has (tokens, API keys, cloud credentials) stays
/// out unless the policy lists the name ([`Spec::pass`]). POSIX also passes
/// every `LC_*`. Windows passes `HOME` too when aibd has it: Windows does not
/// set it, so it is there only because the user set it, and Git for Windows,
/// OpenSSH and the CLIs built on them read their config from it before
/// `USERPROFILE`; dropping it would point the child at another home (#745).
pub const BASE_ENV: &[&str] = if cfg!(windows) {
    &[
        "ALLUSERSPROFILE",
        "APPDATA",
        "COMPUTERNAME",
        "ComSpec",
        "CommonProgramFiles",
        "CommonProgramFiles(x86)",
        "CommonProgramW6432",
        "HOME",
        "HOMEDRIVE",
        "HOMEPATH",
        "LANG",
        "LOCALAPPDATA",
        "NUMBER_OF_PROCESSORS",
        "OS",
        "PATH",
        "PATHEXT",
        "PROCESSOR_ARCHITECTURE",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "PUBLIC",
        "SystemDrive",
        "SystemRoot",
        "TEMP",
        "TMP",
        "TZ",
        "USERDOMAIN",
        "USERNAME",
        "USERPROFILE",
        "windir",
    ]
} else {
    &[
        "COLORTERM",
        "HOME",
        "LANG",
        "LANGUAGE",
        "LOGNAME",
        "PATH",
        "SHELL",
        "TERM",
        "TMPDIR",
        "TZ",
        "USER",
    ]
};

/// Does a child inherit aibd's own `k`? [`BASE_ENV`], POSIX `LC_*`, or a
/// name in `pass`; never an `AIBD_*` key.
fn inherited(k: &OsStr, pass: &[String]) -> bool {
    if is_aibd_key(k) {
        return false;
    }
    BASE_ENV.iter().any(|b| same_key(k, OsStr::new(b)))
        || (!cfg!(windows) && k.to_string_lossy().starts_with("LC_"))
        || pass.iter().any(|p| same_key(k, OsStr::new(p)))
}

/// The child's whole environment (contract §1, one rule for both platforms,
/// 043dd #539 M3; narrowed by T80): from `parent` (aibd's own) only what
/// [`inherited`] lets through, then the request's `env` (replacing a parent
/// entry of the same name; Windows compares names without case), then
/// `AIBD_SESSION=<id>` last.
pub fn child_env(
    spec: &Spec,
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let parent: Vec<(OsString, OsString)> = parent.into_iter().collect();
    let parent_preview: Vec<(OsString, OsString)> = parent
        .iter()
        .filter(|(k, _)| {
            same_key(k, OsStr::new("AIBD_PREVIEW")) || same_key(k, OsStr::new(SEAT_HOME_ENV))
        })
        .cloned()
        .collect();
    let mut out: Vec<(OsString, OsString)> = parent
        .into_iter()
        .filter(|(k, _)| inherited(k, &spec.pass))
        .filter(|(k, _)| !spec.env.iter().any(|(rk, _)| same_key(k, OsStr::new(rk))))
        .collect();
    out.extend(
        spec.env
            .iter()
            .filter(|(k, _)| !is_aibd_key(OsStr::new(k)))
            .map(|(k, v)| (OsString::from(k), OsString::from(v))),
    );
    preview_seat_home(&mut out, &parent_preview, &spec.env);
    out.push((OsString::from(SESSION_ENV), OsString::from(&spec.id)));
    out
}

/// The preview's seat login (5d33a CHECK-preview-seat-home-5d33a-1119 (甲)): inside a preview
/// build (`AIBD_PREVIEW=1`) the provider runs with this machine's real HOME, which the
/// parent aibd handed over as `AIBD_SEAT_HOME` (absolute only), so it finds the login the
/// person already has; nothing is copied. The preview aibd keeps its own HOME. The seat is
/// told it is a preview seat (`AIBD_PREVIEW=1`).
pub const SEAT_HOME_ENV: &str = "AIBD_SEAT_HOME";

/// A home the seat itself was given (`asked`: account-relay's agy account, whose folder is the
/// seat's HOME / USERPROFILE, DESIGN-agy-accounts-08de5-1128) is kept: it is that account's
/// login, not the preview's own HOME.
fn preview_seat_home(
    out: &mut Vec<(OsString, OsString)>,
    parent: &[(OsString, OsString)],
    asked: &[(String, String)],
) {
    let get = |k: &str| {
        parent
            .iter()
            .find(|(pk, _)| same_key(pk, OsStr::new(k)))
            .map(|(_, v)| v.clone())
    };
    let in_preview = get("AIBD_PREVIEW").is_some_and(|v| v == "1");
    let Some(home) = get(SEAT_HOME_ENV).filter(|h| std::path::Path::new(h).is_absolute()) else {
        return;
    };
    if !in_preview {
        return;
    }
    let keys: &[&str] = if cfg!(windows) {
        &["HOME", "USERPROFILE"]
    } else {
        &["HOME"]
    };
    let given = |h: &str| {
        asked
            .iter()
            .any(|(a, _)| same_key(OsStr::new(a), OsStr::new(h)))
    };
    let keys: Vec<&str> = keys.iter().copied().filter(|h| !given(h)).collect();
    out.retain(|(k, _)| !keys.iter().any(|h| same_key(k, OsStr::new(h))));
    for k in keys {
        out.push((OsString::from(k), home.clone()));
    }
    out.push((OsString::from("AIBD_PREVIEW"), OsString::from("1")));
}

/// Waits for the root's exit while someone else may hold the [`Running`]
/// (a stop can run meanwhile). Never reaps.
pub trait ExitWait: Send + Sync {
    /// The root's exit once it has exited, or `None` at the timeout.
    fn wait(&self, timeout: Duration) -> Option<Exit>;
}

/// One started session tree.
/// The program's stdout and stderr (POSIX and Windows both capture them).
pub struct Output {
    pub stdout: Box<dyn std::io::Read + Send>,
    pub stderr: Box<dyn std::io::Read + Send>,
}

/// What a priority change did to one session (perf-thermal, DESIGN-plugins-perf-clean r1 §B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lowered {
    /// Processes changed (macOS: each one that passed the tree's identity check; Windows: the
    /// session's Job, counted as 1).
    pub done: usize,
    /// Recorded processes left alone: no longer the same process (pid reused), gone, or refused.
    pub skipped: usize,
}

pub trait Running: Send {
    fn pid(&self) -> u32;
    /// perf-thermal: this session's tree below normal priority (`low`), or back where the
    /// platform can (Windows; macOS cannot raise it back without root: `Err("not_on_macos")`).
    /// Only processes this handle started and still proves are its own (3e53b PRE-READ r1 B1).
    fn set_low(&mut self, _low: bool) -> Result<Lowered, &'static str> {
        Err("unsupported")
    }
    /// Take the output pipes once (`None`: not captured on this platform,
    /// or already taken). The caller must keep reading them: a full pipe
    /// stops the program.
    fn take_output(&mut self) -> Option<Output> {
        None
    }
    /// Take the stdin pipe once (`None`: the spec did not ask for it, or already taken).
    fn take_input(&mut self) -> Option<Input> {
        None
    }
    /// Has the root exited? Never blocks, never reaps (macOS: M5 `WNOWAIT`;
    /// the root is reaped only after the last signal, H1).
    fn try_exit(&mut self) -> std::io::Result<Option<Exit>>;
    /// A waiter that does not borrow `self` (for the root-exit watcher).
    fn exit_wait(&self) -> Arc<dyn ExitWait>;
    /// Stop the whole tree; also the one stop after the root exited by
    /// itself. Blocks at most about `grace` + 4 s. Callable again (a second
    /// DELETE on `stop_unconfirmed` re-runs it, H2).
    fn stop(&mut self, grace: Duration) -> Stop;
}

/// What each platform provides (`platform::session_unix::spawn`,
/// `platform::session_windows::spawn`). `lineage` is the shared M1 lineage
/// (macOS; `None` = off, and ignored elsewhere).
pub type SpawnFn = fn(&Spec, Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::tree::{Report, Step};

    #[test]
    fn status_wire_values_and_reason() {
        assert_eq!(StopStatus::Clean.as_str(), "clean");
        assert_eq!(StopStatus::TreeNotClean.as_str(), "tree_not_clean");
        let u = StopStatus::Unverified("observed_clean".into());
        assert_eq!(
            (u.as_str(), u.reason()),
            ("unverified", Some("observed_clean"))
        );
        assert_eq!(StopStatus::Clean.reason(), None);
    }

    fn stop(status: StopStatus, survivors: Vec<u32>) -> Stop {
        Stop {
            status,
            survivors,
            tree_size: 1,
            signals: vec![],
            blind_spots: vec![],
            candidates: Default::default(),
        }
    }

    #[test]
    fn only_clean_is_confirmed_and_survivors_keep_the_slot() {
        let unv = stop(StopStatus::Unverified("observed_clean".into()), vec![]);
        assert!(!unv.confirmed());
        assert!(unv.releases_slot());
        assert!(stop(StopStatus::Clean, vec![]).confirmed());
        let left = stop(StopStatus::TreeNotClean, vec![42]);
        assert!(!left.confirmed());
        assert!(!left.releases_slot());
        // whitelist (a63ab M1): every "could not look" reason keeps the slot,
        // and so does a reason nobody classified
        for r in UNVERIFIED_REASONS {
            let s = stop(StopStatus::Unverified((*r).into()), vec![]);
            assert_eq!(s.releases_slot(), *r == "observed_clean", "{r}");
        }
        assert!(!stop(StopStatus::Unverified("something_new".into()), vec![]).releases_slot());
        // nothing knowable: Windows job errors and the H1 latch keep the slot
        assert!(
            !stop(StopStatus::Unverified("job_error:terminate".into()), vec![]).releases_slot()
        );
        assert!(!stop(StopStatus::Unverified("root_identity_lost".into()), vec![]).releases_slot());
        assert!(!stop(StopStatus::Unverified("stop_failed".into()), vec![]).releases_slot());
        // a status that disagrees with its survivor list never frees the slot
        assert!(!stop(StopStatus::TreeNotClean, vec![]).releases_slot());
        assert!(!stop(StopStatus::Unverified("x".into()), vec![7]).releases_slot());
    }

    #[test]
    fn a_macos_report_maps_to_unverified_with_blind_spots_never_clean() {
        let r = Report {
            steps: vec![Step {
                signal: "SIGTERM(group)",
                targets: vec![10],
            }],
            tree_size: 3,
            candidates_complete: true,
            ..Report::default()
        };
        let s = Stop::from_report(&r);
        assert_eq!(s.status, StopStatus::Unverified("observed_clean".into()));
        assert!(!s.blind_spots.is_empty());
        assert_eq!(s.signals[0].signal, "SIGTERM(group)");
        assert_eq!(s.tree_size, 3);
        let left = Report {
            survivors: vec![11],
            ..r
        };
        assert_eq!(Stop::from_report(&left).status, StopStatus::TreeNotClean);
    }

    /// Unreadable candidates that all started before the root (5d33a 11-18): their own
    /// reason, still unverified, the slot still held; one not read as older keeps the old
    /// reason.
    #[test]
    fn older_unreadable_candidates_have_their_own_reason_and_keep_the_slot() {
        let mut r = Report {
            candidates: 1,
            candidates_unreadable: vec![12492],
            candidates_unreadable_comm: vec!["PlugInLibraryService".into()],
            candidates_unreadable_older: true,
            candidates_unreadable_older_start: vec![Some(1_794_990_000)],
            candidates_complete: true,
            ..Report::default()
        };
        let s = Stop::from_report(&r);
        assert_eq!(s.status.reason(), Some("candidates_unreadable_older"));
        assert!(!s.releases_slot());
        assert_eq!(s.candidates.unreadable[0].started, Some(1_794_990_000));
        r.candidates_unreadable_older = false;
        assert_eq!(
            Stop::from_report(&r).status.reason(),
            Some("candidates_unreadable")
        );
    }

    /// F (1ced7 11-09 23:38): the stop says which candidates it could not
    /// read (pid + process name, same order) and how many only the widened
    /// orphan check added.
    #[test]
    fn a_macos_report_carries_its_candidate_check_into_the_stop() {
        let r = Report {
            candidates: 3,
            orphan_candidates_extra: 1,
            candidates_unreadable: vec![9, 11],
            candidates_unreadable_comm: vec!["mdworker_shared".into(), "followupd".into()],
            candidates_complete: true,
            ..Report::default()
        };
        let s = Stop::from_report(&r);
        assert_eq!(s.status.reason(), Some("candidates_unreadable"));
        assert_eq!(
            s.candidates,
            CandidateDiag {
                count: 3,
                orphan_extra: 1,
                unreadable: vec![
                    UnreadableCandidate {
                        pid: 9,
                        comm: "mdworker_shared".into(),
                        started: None
                    },
                    UnreadableCandidate {
                        pid: 11,
                        comm: "followupd".into(),
                        started: None
                    },
                ],
                other_coalition: vec![],
                unreadable_more: 0,
                other_coalition_more: 0,
            }
        );
    }

    /// G1 coalition, the 1ced7 c25144e1 desktop stop (VERIFY-F-diag): the
    /// only candidate was pid 43028 DockHelper, a launchd service. Let go by
    /// its coalition, the stop no longer holds the slot, and it says so.
    #[test]
    fn the_dockhelper_stop_gives_the_slot_back_and_names_what_it_let_go() {
        let held = Report {
            candidates: 1,
            candidates_unreadable: vec![43028],
            candidates_unreadable_comm: vec!["DockHelper".into()],
            candidates_complete: true,
            ..Report::default()
        };
        assert_eq!(
            Stop::from_report(&held).status.reason(),
            Some("candidates_unreadable"),
            "before: the slot is held"
        );
        let r = Report {
            candidates: 1,
            candidates_other_coalition: vec![43028],
            candidates_other_coalition_comm: vec!["DockHelper".into()],
            candidates_complete: true,
            ..Report::default()
        };
        let s = Stop::from_report(&r);
        assert_ne!(s.status.reason(), Some("candidates_unreadable"));
        assert!(s.releases_slot(), "{:?}", s.status);
        assert_eq!(
            s.candidates.other_coalition,
            vec![UnreadableCandidate {
                pid: 43028,
                comm: "DockHelper".into(),
                started: None
            }]
        );
        assert!(s.candidates.unreadable.is_empty());
    }

    /// 043dd #607 L1: a long run of unreadable candidates is listed up to
    /// the limit; the rest is a number, and `count` stays the real total.
    #[test]
    fn a_long_run_of_unreadable_candidates_is_cut_at_the_limit() {
        let n = UNREADABLE_LISTED + 5;
        let r = Report {
            candidates: n,
            candidates_unreadable: (1..=n as u32).collect(),
            candidates_unreadable_comm: (1..=n).map(|i| format!("svc{i}")).collect(),
            candidates_complete: true,
            ..Report::default()
        };
        let c = Stop::from_report(&r).candidates;
        assert_eq!(c.count, n);
        assert_eq!(c.unreadable.len(), UNREADABLE_LISTED);
        assert_eq!(c.unreadable_more, 5);
        assert_eq!(c.unreadable[0].comm, "svc1");
        let j = serde_json::to_value(&c).unwrap();
        assert_eq!(j["unreadable_more"], 5);
        let short = Report {
            candidates: 1,
            candidates_unreadable: vec![9],
            candidates_unreadable_comm: vec!["x".into()],
            ..Report::default()
        };
        let j = serde_json::to_value(Stop::from_report(&short).candidates).unwrap();
        assert!(j.get("unreadable_more").is_none(), "{j}");
    }

    #[test]
    fn every_macos_reason_is_listed() {
        for r in [
            Report::default(),
            Report {
                candidates_complete: true,
                ..Report::default()
            },
            Report {
                candidates_complete: true,
                lineage_unavailable: true,
                ..Report::default()
            },
            Report {
                candidates_complete: true,
                candidates_unreadable: vec![5],
                ..Report::default()
            },
            Report {
                candidates_complete: true,
                candidates_unreadable: vec![5],
                candidates_unreadable_older: true,
                ..Report::default()
            },
            Report {
                candidates_complete: true,
                known_gaps: vec![crate::platform::tree::GAP_ROOT_UNRECORDED],
                ..Report::default()
            },
        ] {
            let reason = r.unverified_reason().unwrap();
            assert!(UNVERIFIED_REASONS.contains(&reason), "{reason} missing");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_fork_watch_gap_is_listed() {
        use crate::platform::fork_watch as fw;
        for g in [
            fw::GAP_STOPPED,
            fw::GAP_UNWATCHED,
            fw::GAP_LIST_FAILED,
            fw::GAP_CHILD_UNREADABLE,
        ] {
            assert!(UNVERIFIED_REASONS.contains(&g), "{g} missing");
        }
    }

    fn os(a: &str, b: &str) -> (OsString, OsString) {
        (a.into(), b.into())
    }

    #[test]
    fn child_env_drops_aibd_keys_applies_the_request_and_sets_the_marker_last() {
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv: vec!["/bin/true".into()],
            cwd: "/".into(),
            env: vec![("LANG".into(), "C".into()), ("MY".into(), "1".into())],
            pass: vec![],
            input: false,
        };
        let parent = vec![
            os("AIBD_TOKEN_FILE", "x"),
            os("aibd_lower", "x"),
            os("AIBD_SESSION", "s_parent"),
            os("LANG", "en_US.UTF-8"),
            os("HOME", "/h"),
        ];
        let env = child_env(&spec, parent);
        let keys: Vec<String> = env
            .iter()
            .map(|(k, _)| k.to_string_lossy().into())
            .collect();
        assert_eq!(keys, ["HOME", "LANG", "MY", "AIBD_SESSION"], "{env:?}");
        assert_eq!(
            env.last().unwrap(),
            &os("AIBD_SESSION", "s_0123456789abcdef")
        );
        assert!(env.contains(&os("LANG", "C")));
    }

    /// 5d33a CHECK-preview-seat-home (甲): only inside a preview, and only an absolute
    /// AIBD_SEAT_HOME, gives the provider the real HOME; the session id stays last.
    #[test]
    fn a_preview_seat_logs_in_with_the_real_home_and_nothing_else_does() {
        let spec = Spec {
            id: "s_1".into(),
            argv: vec!["/bin/true".into()],
            cwd: "/".into(),
            env: vec![],
            pass: vec![],
            input: false,
        };
        let real = if cfg!(windows) {
            r"C:\Users\real"
        } else {
            "/Users/real"
        };
        let own = if cfg!(windows) {
            r"C:\pv\home"
        } else {
            "/pv/home"
        };
        let home_key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let get = |env: &[(OsString, OsString)], k: &str| {
            env.iter()
                .find(|(ek, _)| ek == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        let base = || {
            vec![
                os("HOME", own),
                os("USERPROFILE", own),
                os(SEAT_HOME_ENV, real),
            ]
        };
        let mut preview = base();
        preview.push(os("AIBD_PREVIEW", "1"));
        let env = child_env(&spec, preview);
        assert_eq!(get(&env, home_key).as_deref(), Some(real), "{env:?}");
        assert_eq!(get(&env, "AIBD_PREVIEW").as_deref(), Some("1"));
        assert!(
            get(&env, SEAT_HOME_ENV).is_none(),
            "the hand-over key never reaches a seat"
        );
        assert_eq!(env.last().unwrap(), &os("AIBD_SESSION", "s_1"));
        // not a preview: the seat home is ignored
        let env = child_env(&spec, base());
        assert_eq!(get(&env, home_key).as_deref(), Some(own));
        assert!(get(&env, "AIBD_PREVIEW").is_none());
        // a relative seat home is ignored even in a preview
        let env = child_env(
            &spec,
            vec![
                os(home_key, own),
                os(SEAT_HOME_ENV, "rel"),
                os("AIBD_PREVIEW", "1"),
            ],
        );
        assert_eq!(get(&env, home_key).as_deref(), Some(own));
        // a seat given its own home (an agy account folder) keeps it in a preview too
        let acct = if cfg!(windows) {
            r"C:\aib\state\accounts\agy-x"
        } else {
            "/aib/state/accounts/agy-x"
        };
        let mine = Spec {
            env: vec![(home_key.to_owned(), acct.to_owned())],
            ..spec.clone()
        };
        let mut preview = base();
        preview.push(os("AIBD_PREVIEW", "1"));
        let env = child_env(&mine, preview);
        assert_eq!(
            get(&env, home_key).as_deref(),
            Some(acct),
            "reason: account_home_replaced {env:?}"
        );
        assert_eq!(
            env.iter().filter(|(k, _)| k == home_key).count(),
            1,
            "one home"
        );
    }

    /// T80: aibd's secrets stay out of a child; the base set, `LC_*` (POSIX)
    /// and the policy's names pass.
    #[test]
    fn child_env_passes_only_the_base_set_and_the_policy_names() {
        let spec = Spec {
            id: "s_1".into(),
            argv: vec!["/bin/true".into()],
            cwd: "/".into(),
            env: vec![],
            pass: vec!["ANTHROPIC_API_KEY".into()],
            input: false,
        };
        let parent = vec![
            os("PATH", "/usr/bin"),
            os("GITHUB_TOKEN", "ghp_x"),
            os("AWS_SECRET_ACCESS_KEY", "x"),
            os("ANTHROPIC_API_KEY", "sk-ant-x"),
            os("LC_ALL", "C"),
            os("OPENAI_API_KEY", "sk-x"),
        ];
        let env = child_env(&spec, parent);
        let keys: Vec<String> = env
            .iter()
            .map(|(k, _)| k.to_string_lossy().into())
            .collect();
        let want: &[&str] = if cfg!(windows) {
            &["PATH", "ANTHROPIC_API_KEY", "AIBD_SESSION"]
        } else {
            &["PATH", "ANTHROPIC_API_KEY", "LC_ALL", "AIBD_SESSION"]
        };
        assert_eq!(keys, want, "{env:?}");
    }

    #[test]
    fn the_base_set_lists_no_aibd_key_and_no_secret_looking_name() {
        for b in BASE_ENV {
            assert!(!is_aibd_key(OsStr::new(b)), "{b}");
            let u = b.to_ascii_uppercase();
            for bad in ["TOKEN", "KEY", "SECRET", "PASS", "AUTH", "CRED"] {
                assert!(!u.contains(bad), "{b} looks like a secret");
            }
        }
    }

    /// #745: the home folder reaches a child on both platforms; Windows also
    /// keeps its own home names (no platform skips this test).
    #[test]
    fn the_base_set_keeps_the_home_folder_on_both_platforms() {
        let has = |n: &str| {
            BASE_ENV
                .iter()
                .any(|b| same_key(OsStr::new(b), OsStr::new(n)))
        };
        assert!(has("HOME"));
        let windows_home: &[&str] = if cfg!(windows) {
            &[
                "USERPROFILE",
                "HOMEDRIVE",
                "HOMEPATH",
                "SystemRoot",
                "APPDATA",
                "LOCALAPPDATA",
            ]
        } else {
            &[]
        };
        for n in windows_home {
            assert!(has(n), "{n}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn child_env_replaces_a_parent_name_without_case_on_windows() {
        let spec = Spec {
            id: "s_1".into(),
            argv: vec!["C:\\x.exe".into()],
            cwd: "C:\\".into(),
            env: vec![("TEMP".into(), "D:\\t".into())],
            pass: vec![],
            input: false,
        };
        let env = child_env(&spec, vec![os("Temp", "C:\\t"), os("Aibd_X", "1")]);
        assert_eq!(env, vec![os("TEMP", "D:\\t"), os("AIBD_SESSION", "s_1")]);
    }

    #[test]
    fn spawn_fail_tags_carry_no_path() {
        let e = std::io::Error::new(std::io::ErrorKind::NotFound, "/secret/path");
        assert_eq!(SpawnFail::from_io(&e).tag, "enoent");
        let e = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(SpawnFail::from_io(&e).tag, "eacces");
        let e = std::io::Error::other("no errno");
        assert_eq!(SpawnFail::from_io(&e).tag, "spawn_error");
    }
}
