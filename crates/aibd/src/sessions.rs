//! Sessions API, preview.2 ("usable today"): start a program, list it, stop
//! its whole tree. Contract: CONTRACT-sessions-preview2-a9136-1109 + a63ab
//! rulings 11-09 (H1 / H2 / H3 from bb7dc's review).
//!
//! - **H2, honest end states.** `exited` / `killed` only when the stop is
//!   `clean` (today: Windows Job only). macOS is never clean, so a session
//!   there ends `stop_unconfirmed`, with reason, survivors and blind spots.
//!   Its slot is given back only when no recorded process is known to still
//!   run ([`Stop::releases_slot`]): that is the observed concurrency going
//!   down, not proof the tree is gone, and the limit is not an isolation
//!   boundary. With survivors it stays in the running set; a DELETE then
//!   stops it again (never "already ended, nothing to do").
//! - **H3, one lock for slots and shutdown.** A POST reserves its slot under
//!   the lock before it spawns and gives it back if the spawn fails; shutdown
//!   sets `shutting` under the same lock, waits for every reservation to
//!   settle, then stops everything. A POST whose spawn finished after
//!   shutdown began stops its own tree before it answers 503: nothing started
//!   escapes the shutdown sweep.
//! - **Secrets.** `env` is never returned, logged or written to events;
//!   events and logs name only `argv[0]`'s file name and the argument count.
//!   `argv` is returned by GET (the caller gave it; the API is token-only).
//!
//! - **Queue (ADR 0005 §5).** A POST when every slot is taken (or others are
//!   already waiting) is not refused: the session is `pending` (202, no
//!   process, `pid` 0, `session.queued`) and starts in arrival order (FIFO)
//!   as slots come back. At most [`MAX_QUEUE`] wait; the next POST is `429
//!   session_queue_full`. DELETE of a pending session takes it out of the
//!   queue (`cancelled`, never started). At shutdown the waiting ones end
//!   `interrupted` (`ended_by: shutdown`); after a crash the next start marks
//!   them `interrupted` from the store (nothing is started from an old queue).
//!
//! Blocking calls (spawn, stop, the event store) run on blocking threads.

use crate::allowlist::{self, SessionPolicy};
use crate::api::AppState;
use crate::guard::{self, error_response};
use crate::lineage::Lineage;
use crate::platform::session::{CandidateDiag, Running, SpawnFn, Spec, Stop};
use aib_core::ErrorCode;
use aib_store::{NewEvent, SessionRow, Store};
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const MAX_BODY: usize = 64 * 1024;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 4096;
pub const MAX_ARGV_TOTAL: usize = 32 * 1024;
pub const MAX_ENV: usize = 32;
pub const MAX_ENV_VALUE: usize = 4096;
/// S79-p11b (Windows acceptance 2.4): the longest `timeout_s` a POST may ask for (one day).
pub const MAX_TIMEOUT_S: u64 = 24 * 3600;
/// Ended sessions kept in memory for GET (not persisted).
pub const KEEP_ENDED: usize = 100;
/// Sessions that may wait for a slot (ADR 0005 §5, trial value; a63ab 19:13). The next
/// one is `429 session_queue_full`.
pub const MAX_QUEUE: usize = 64;
pub const DEFAULT_GRACE: Duration = Duration::from_millis(5000);
pub const MAX_GRACE_MS: u64 = 30_000;
/// The one stop after the root exited by itself, and each stop at shutdown.
pub const SHORT_GRACE: Duration = Duration::from_secs(2);
/// aibd's whole shutdown sweep (contract §5).
pub const SHUTDOWN_CAP: Duration = Duration::from_secs(10);
/// Background slot re-check (a63ab 11-09): every 2 s (the
/// `session.slot_rescan` timer), at most this long.
pub const RESCAN_WINDOW: Duration = Duration::from_secs(30);
/// After it, as long as nothing known is alive and only unreadable processes keep the slot: every
/// 15 s (the `session.slot_rescan_slow` timer), at most this long (Andy 12-10: a stopped seat
/// could not be started again for what test browsers of other seats had left; it was all gone
/// minutes later and nothing looked any more).
pub const RESCAN_SLOW_WINDOW: Duration = Duration::from_secs(30 * 60);
/// What a re-check pass needs after its grace (KILL, its 2 s check, a
/// margin). A pass starts only with at least this much of the window left;
/// its grace is what is left beyond it, at most [`SHORT_GRACE`].
pub const RESCAN_PASS_MIN: Duration = Duration::from_secs(3);
/// `session.slot_held` reason when a pass did not answer by the end of the
/// window (bb7dc #546 7ebde8d1): the slot stays held, never released.
pub const RESCAN_PASS_TIMEOUT: &str = "rescan_pass_timeout";
/// The only stop reasons worth re-checking (a63ab 05:42, DECIDED #9): what
/// another pass can change. `lineage_unavailable`, `root_identity_lost`,
/// `job_error:*`… come out the same every time (bb7dc #546 (3)).
pub const RESCAN_REASONS: &[&str] = &["candidates_unreadable", "candidates_unreadable_older"];

fn worth_rescanning(stop: &Stop) -> bool {
    stop.survivors.is_empty()
        && stop
            .status
            .reason()
            .is_some_and(|r| RESCAN_REASONS.contains(&r))
}

/// How long a DELETE waits for a stop already running on the same session.
const BUSY_WAIT: Duration = Duration::from_secs(40);

/// Env keys refused with 400 `env_not_allowed` (a63ab 11-09: this list, not
/// wider; the token holder can run any argv anyway, so env is no second
/// defence, only a guard against mistakes).
const ENV_DENY_PREFIX: [&str; 3] = ["AIBD_", "DYLD_", "LD_"];
const ENV_DENY_EXACT: [&str; 1] = ["PATH"];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SignalView {
    pub signal: String,
    pub targets: Vec<u32>,
}

/// `stop` in a Session (contract §1).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StopView {
    pub status: &'static str,
    pub reason: Option<String>,
    pub survivors: Vec<u32>,
    pub tree_size: usize,
    pub signals: Vec<SignalView>,
    pub blind_spots: Vec<&'static str>,
    /// F (1ced7 11-09): the late-exec candidate check behind `reason`
    /// (count, how many only the widened orphan check added, unreadable
    /// pid + process name). macOS only; zero / empty elsewhere.
    pub candidates: CandidateDiag,
}

impl StopView {
    fn of(s: &Stop) -> StopView {
        StopView {
            status: s.status.as_str(),
            reason: s.status.reason().map(str::to_owned),
            survivors: s.survivors.clone(),
            tree_size: s.tree_size,
            signals: s
                .signals
                .iter()
                .map(|x| SignalView {
                    signal: x.signal.clone(),
                    targets: x.targets.clone(),
                })
                .collect(),
            blind_spots: s.blind_spots.clone(),
            candidates: s.candidates.clone(),
        }
    }
}

/// One session as the API returns it. `env` is deliberately absent.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// The seat it runs for; `None` when started through `POST /api/v1/sessions`
    /// (preview.2 route, kept for compatibility).
    pub seat_id: Option<String>,
    pub argv: Vec<String>,
    pub cwd: String,
    /// 0 while `pending` (and for a queued start that failed).
    pub pid: u32,
    /// When it was accepted while `pending`; when its process started after.
    pub started_at: String,
    /// `pending` (queued, no process yet) | `running` | `exited` | `killed` |
    /// `timeout` (its `timeout_s` ran out and the stop was confirmed; S79-p11b) |
    /// `stop_unconfirmed` (H2) | `cancelled` (DELETE while pending) | `interrupted`
    /// (pending at shutdown) | `failed` (a queued start that could not start).
    pub state: &'static str,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub ended_at: Option<String>,
    /// `root_exit` | `api` | `timeout` | `shutdown` | `spawn_failed`. A run that ran out of
    /// time is `timeout` here even when its stop could not be confirmed (then `state` is
    /// `stop_unconfirmed`): it never reads as `exited`.
    pub ended_by: Option<&'static str>,
    /// Still counts against the running limit: running, or a stop that could
    /// not show the tree is gone (H2 whitelist). DELETE again to re-check.
    pub holds_slot: bool,
    pub stop: Option<StopView>,
    /// 39ac5 12-16: why a session that ended by itself with a failure ended, as aibd heard it
    /// from the program (`session_in_use`: the conversation it was started for is still held);
    /// `null` otherwise. Only `root_exit` with a nonzero exit or a signal.
    pub why: Option<&'static str>,
    /// While `pending` (043dd M2): its place in the queue now (1 = next), and
    /// the sessions holding the slots it waits for. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<QueueView>,
}

/// Where a pending session stands (GET only; computed when read).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct QueueView {
    pub position: usize,
    pub slots: usize,
    /// Every session holding a slot: id, state and, for a stop that kept
    /// the slot, its reason (`candidates_unreadable` ...). A slot whose
    /// process could not be confirmed after a failed start has no session
    /// and shows in `held_unknown`.
    pub held_by: Vec<SlotHolder>,
    pub held_unknown: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SlotHolder {
    pub id: String,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// `names` without any of `withhold` (case-blind on Windows, like env names there).
pub fn without(names: Vec<String>, withhold: &[String]) -> Vec<String> {
    names
        .into_iter()
        .filter(|n| !withhold.iter().any(|w| allowlist::env_name_eq(n, w)))
        .collect()
}

/// A validated POST body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub argv: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    /// S79-p11b: `timeout_s` (1..=[`MAX_TIMEOUT_S`]); still running then ⇒ stopped like a
    /// DELETE and recorded as `timeout`. `None` = no limit (as before). The clock starts
    /// when the process starts, not while the session waits in the queue.
    pub timeout: Option<Duration>,
    /// Policy env names this session does not inherit (S89-dgrs L1: a dgrs seat never gets
    /// the ssh agent). Set by aibd only, never by a request body.
    pub withhold: Vec<String>,
    /// S89-live-9 (0eed7 REVIEW-s89-input L2): the process gets a stdin pipe. Only a seat's
    /// provider reads its messages there; any other program (`ctl seat open <name> --
    /// <program>`) gets no stdin, so one that reads to EOF is not left waiting. Set by aibd
    /// only, never by a request body.
    pub input: bool,
}

/// An API error: code + message. The message names a field or a code, never
/// a value from the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError(pub ErrorCode, pub String);

impl ApiError {
    pub(crate) fn new(code: ErrorCode, msg: impl Into<String>) -> ApiError {
        ApiError(code, msg.into())
    }

    pub(crate) fn into_response(self) -> Response {
        let mut r = error_response(self.0, &self.1, &guard::request_id());
        if self.0 == ErrorCode::ThermalNogo {
            r.headers_mut().insert(
                axum::http::header::RETRY_AFTER,
                axum::http::HeaderValue::from_static(THERMAL_RETRY_AFTER_SECS),
            );
        }
        r
    }
}

fn bad(msg: &str) -> ApiError {
    ApiError::new(ErrorCode::InvalidRequest, msg)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRequest {
    argv: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    env: Option<BTreeMap<String, String>>,
    #[serde(default)]
    timeout_s: Option<u64>,
}

pub(crate) fn env_key_ok(k: &str) -> bool {
    let b = k.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

pub(crate) fn env_key_denied(k: &str) -> bool {
    let up = k.to_ascii_uppercase();
    ENV_DENY_PREFIX.iter().any(|p| up.starts_with(p)) || ENV_DENY_EXACT.contains(&up.as_str())
}

/// Validate a POST body (contract §1). serde's own messages are never echoed:
/// they can quote the offending value.
pub fn validate(body: &[u8]) -> Result<Request, ApiError> {
    validate_audit(body).map_err(|i| i.err)
}

/// A refused POST body. `audit` = the first layer writes a `session.spawn_rejected`
/// record for it. It is set where the refusal is made, never read back from the
/// message (043dd #593 N1: rewording a message used to drop the record silently).
pub(crate) struct Invalid {
    pub err: ApiError,
    pub audit: bool,
}

impl From<ApiError> for Invalid {
    fn from(err: ApiError) -> Self {
        Invalid { err, audit: false }
    }
}

fn audited(err: ApiError) -> Invalid {
    Invalid { err, audit: true }
}

/// [`validate`], also saying whether the refusal is audited (see [`Invalid`]).
pub(crate) fn validate_audit(body: &[u8]) -> Result<Request, Invalid> {
    if body.len() > MAX_BODY {
        return Err(ApiError::new(ErrorCode::PayloadTooLarge, "request body over 64 KiB").into());
    }
    let raw: RawRequest = serde_json::from_slice(body).map_err(|_| {
        bad("body must be a JSON object {argv: [string], cwd?: string, env?: {string: string}, timeout_s?: integer}")
    })?;
    let argv = raw.argv;
    if argv.is_empty() || argv.len() > MAX_ARGS {
        return Err(bad("argv must have 1-64 items").into());
    }
    let mut total = 0usize;
    // a63ab 20:32: argv[0] must be non-empty; later items may be empty (claude needs
    // `--setting-sources ""`) and are passed to the child as they are.
    for (i, a) in argv.iter().enumerate() {
        if (i == 0 && a.is_empty()) || a.len() > MAX_ARG_BYTES || a.contains('\0') {
            return Err(bad(
                "argv[0] must be non-empty; each argv item at most 4096 bytes without NUL",
            )
            .into());
        }
        total += a.len();
    }
    if total > MAX_ARGV_TOTAL {
        return Err(bad("argv over 32 KiB in total").into());
    }
    if !Path::new(&argv[0]).is_absolute() {
        return Err(audited(bad(ARGV0_RELATIVE)));
    }
    let cwd = match raw.cwd {
        None => None,
        Some(c) => {
            let p = PathBuf::from(&c);
            if c.contains('\0') || !p.is_absolute() || !p.is_dir() {
                return Err(bad("cwd must be an existing absolute directory").into());
            }
            Some(p)
        }
    };
    let env_in = raw.env.unwrap_or_default();
    if env_in.len() > MAX_ENV {
        return Err(bad("env has more than 32 keys").into());
    }
    let mut env = Vec::with_capacity(env_in.len());
    for (k, v) in env_in {
        // Windows names have no case: `TEMP` + `Temp` would both reach the
        // child; refused on every platform (043dd #539 Low)
        if env
            .iter()
            .any(|(e, _): &(String, String)| e.eq_ignore_ascii_case(&k))
        {
            return Err(bad("env has the same key twice (keys are compared without case)").into());
        }
        if !env_key_ok(&k) {
            return Err(bad("env key must match ^[A-Za-z_][A-Za-z0-9_]{0,63}$").into());
        }
        if env_key_denied(&k) {
            return Err(audited(ApiError::new(
                ErrorCode::EnvNotAllowed,
                "env key not allowed (AIBD_*, DYLD_*, LD_*, PATH)",
            )));
        }
        if v.len() > MAX_ENV_VALUE || v.contains('\0') {
            return Err(bad("env value must be at most 4096 bytes without NUL").into());
        }
        env.push((k, v));
    }
    let timeout = match raw.timeout_s {
        None => None,
        Some(t) if (1..=MAX_TIMEOUT_S).contains(&t) => Some(Duration::from_secs(t)),
        Some(_) => return Err(bad("timeout_s must be 1-86400 seconds").into()),
    };
    Ok(Request {
        argv,
        cwd,
        env,
        timeout,
        withhold: Vec::new(),
        input: false,
    })
}

const ARGV0_RELATIVE: &str = "argv[0] must be an absolute path (no PATH lookup)";

/// `argv[0]`'s file name from a body that failed [`validate`], for the audit record only
/// (empty when the body has none).
fn lenient_argv0_name(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["argv"][0].as_str().map(str::to_owned))
        .and_then(|a| {
            Path::new(&a)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// The only credential today is the startup token: its id is this name, never anything
/// derived from the value. Pairing cookies (Phase 3) get their own ids.
pub const TOKEN_ID_STARTUP: &str = "startup";

/// A gate refusal: the answer, and the program's file name for the audit record.
#[derive(Debug)]
pub struct Refusal {
    pub error: ApiError,
    /// The real path's file name when it resolves, else `argv[0]`'s; never more of argv.
    pub program: String,
}

/// M1 security gate (crate::allowlist), after [`validate`] (syntax first) and before
/// anything starts: `argv[0]` must resolve, now, to the real path of a listed program that
/// is not a shell / interpreter / launcher / npm install, and every env name must be
/// listed. On success `argv[0]` is replaced by that real path, so what runs is what was
/// checked. The fixed deny list still applies inside `validate`. Blocking (reads the file
/// system): call it on a blocking thread.
pub fn admit(mut req: Request, p: &SessionPolicy) -> Result<Request, Refusal> {
    let Some(argv0) = req.argv.first() else {
        return Err(Refusal {
            error: bad("argv must have 1-64 items"),
            program: String::new(),
        });
    };
    let name = |a: &str| {
        let a = Path::new(a);
        let real = std::fs::canonicalize(a).ok();
        real.as_deref()
            .unwrap_or(a)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let refuse = |r: allowlist::Refused, argv0: &str| Refusal {
        error: ApiError::new(r.code(), r.message()),
        program: name(argv0),
    };
    let real = allowlist::resolve(argv0, p).map_err(|r| refuse(r, argv0))?;
    // a copilot seat's own home is aibd's to give ([`gate`] drops a request's), never a policy name
    let own_home = |k: &str, v: &str| {
        (crate::copilot_wire::is_copilot(argv0)
            && ((k == "COPILOT_HOME" && crate::copilot_wire::made_by_aibd(std::path::Path::new(v)))
                || crate::copilot_wire::pin_entry(k, v)))
            // and a grok seat's own switches, aibd's value only (grok_wire::COMPAT_OFF)
            || (crate::grok_wire::is_grok(argv0) && crate::grok_wire::compat_entry(k, v))
    };
    allowlist::env_allowed(
        p,
        req.env
            .iter()
            .filter(|(k, v)| !own_home(k, v))
            .map(|(k, _)| k.as_str()),
    )
    .map_err(|r| refuse(r, argv0))?;
    let real = real
        .into_os_string()
        .into_string()
        .map_err(|_| refuse(allowlist::Refused::Program, argv0))?;
    // Each brand's checks below, and its way of taking a turn ([`Sessions::start_gated`]), are
    // chosen by the real file's name. A listed path named as a brand whose real file is not
    // known as that brand would start with none of them, as a program that stays open: refused,
    // saying so (Andy 11-29, n=60: `grok` links to `grok-<version>-<platform>`; that seat
    // started unchecked and never answered).
    type IsBrand = fn(&str) -> bool;
    let brands: [(&str, IsBrand); 4] = [
        ("codex", crate::codex_wire::is_codex),
        ("grok", crate::grok_wire::is_grok),
        ("copilot", crate::copilot_wire::is_copilot),
        ("agy", crate::agy_wire::is_agy),
    ];
    if let Some((brand, _)) = brands.iter().find(|(_, is)| is(argv0) && !is(&real)) {
        return Err(Refusal {
            error: ApiError::new(
                ErrorCode::ProgramNotAllowed,
                format!(
                    "{brand} seat not started: the file its listed path leads to ({}) is not one AIB knows as {brand} (brand_unrecognised)",
                    allowlist::audit_name(&name(&real))
                ),
            ),
            program: name(&real),
        });
    }
    // 001c4 12-12: agy updates the very file it runs from; a seat runs AIB's own copy of the
    // measured one, the same bytes, checked below like any other: see agy_pin.rs
    let real = if crate::agy_wire::is_agy(&real) {
        crate::agy_pin::program_for_seat(Path::new(&real))
            .into_os_string()
            .into_string()
            .map_err(|_| refuse(allowlist::Refused::Program, argv0))?
    } else {
        real
    };
    // S89-live-2: codex speaks a protocol aibd measured on one version (app-server is marked
    // experimental); another version is refused, saying which, before anything starts
    if crate::codex_wire::is_codex(&real) {
        // as the other brands: cut after [`MCP_LIST_WAIT`] (aeb5c on 8906a9039c L1: a codex stuck
        // on `--version` held the start for good), with the environment the seat's codex gets
        let env = codex_list_env(&req, p, std::env::vars_os());
        let printed = probe_listed(&real, &["--version".to_owned()], None, &env);
        if !aib_seatopen::codex_version_ok(&printed) {
            if let Some(why) = version_unread("Codex", &printed) {
                return Err(Refusal {
                    error: ApiError::new(ErrorCode::ProgramNotAllowed, why),
                    program: name(&real),
                });
            }
            let said = printed
                .lines()
                .last()
                .unwrap_or("")
                .trim()
                .chars()
                .take(60)
                .collect::<String>();
            return Err(Refusal {
                error: ApiError::new(
                    ErrorCode::ProgramNotAllowed,
                    format!("codex version not measured for aibd (0.167.x only): {said} (codex_version)"),
                ),
                program: name(&real),
            });
        }
    }
    // N-codex-user-mcp (7ebca 11-20): a codex seat loads no MCP server of the user's own (a
    // server is a program codex starts outside the seat's sandbox, its tools the seat's): codex
    // lists them with the seat's own flags, in the seat's folder, and each one on but aibd's is
    // turned off; a list not read starts nothing. A work seat's folder is always trusted by
    // codex: its thread/start under workspace-write writes `[projects."<folder>"] trust_level =
    // "trusted"` into the user's ~/.codex/config.toml itself (a -c cannot stop it, it writes the
    // file; never cleared when the seat closes), so the folder's .codex/config.toml is read: this
    // list sees it, and the seat's sandbox cannot write .codex/ (MEASURE-codex-folder-config r1,
    // 519d0 07:58 a: documented, not changed; aibd does not edit the user's codex settings)
    if crate::codex_wire::is_codex(&real)
        && req.argv.get(1).map(String::as_str) == Some("app-server")
    {
        // 0eed7 VERIFY-codexcfg-65be8029: the list and the settings folder are read with the
        // environment the seat's codex runs with (a preview's seat HOME), not aibd's own
        let env = codex_list_env(&req, p, std::env::vars_os());
        let var = |k: &str| {
            env.iter()
                .find(|(n, _)| allowlist::env_name_eq(&n.to_string_lossy(), k))
                .map(|(_, v)| std::path::PathBuf::from(v))
                .filter(|v| v.is_absolute())
        };
        // MEASURE-codex-folder-config r2: a project's .codex is merged under aibd's -c
        let codex_home = var("CODEX_HOME").or_else(|| {
            var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| h.join(".codex"))
        });
        if let Some(found) = req
            .cwd
            .as_deref()
            .and_then(|d| crate::codex_wire::folder_settings(d, codex_home.as_deref()))
        {
            return Err(Refusal {
                error: ApiError::new(
                    ErrorCode::ProgramNotAllowed,
                    format!(
                        "codex seat not started: the folder has codex project settings ({}): codex would merge them under the seat's own (codex_folder_settings)",
                        found.display()
                    ),
                ),
                program: name(&real),
            });
        }
        let flags = crate::codex_wire::without_ours(&req.argv[2..]);
        let listed = codex_mcp_listed(&real, &flags, req.cwd.as_deref(), &env);
        match crate::codex_wire::mcp_off(&listed) {
            Ok(off) => req.argv.extend(off),
            Err(code) => {
                return Err(Refusal {
                    error: ApiError::new(
                        ErrorCode::ProgramNotAllowed,
                        format!("codex seat not started: its MCP servers could not all be turned off ({code})"),
                    ),
                    program: name(&real),
                })
            }
        }
    }
    // 08de5 11-25 (ebab8 q_cd554b24 condition 1; TAKEOVER-brands-08de5-1125 §1): a grok seat is
    // checked where it starts, as codex is — the measured version only, every safe flag exactly
    // once and nothing that gives a tool back, and nothing of the user's own set-up that grok
    // would load (MCP servers, hooks, plugins, LSP servers: grok 1.0.70 picks them up from
    // ~/.cursor, ~/.claude plugins and its own config, and no flag turns them off). What
    // `grok inspect --json` lists is read with the seat's own environment in the seat's folder;
    // a list not read starts nothing.
    if crate::grok_wire::is_grok(&real) {
        let refuse_grok = |why: String| Refusal {
            error: ApiError::new(
                ErrorCode::ProgramNotAllowed,
                format!("grok seat not started: {why}"),
            ),
            program: name(&real),
        };
        let env = codex_list_env(&req, p, std::env::vars_os());
        grok_gate(&real, &req.argv, req.cwd.as_deref(), &env).map_err(refuse_grok)?;
    }
    // the same for a copilot seat (condition 1): the version its words were read against,
    // every safe flag once and nothing that gives a tool back or puts the prompt in argv, and
    // every MCP server `copilot mcp list --json` lists turned off by name (with the seat's own
    // environment, in its folder); a list not read starts nothing
    if crate::copilot_wire::is_copilot(&real) {
        let refuse_copilot = |why: String| Refusal {
            error: ApiError::new(
                ErrorCode::ProgramNotAllowed,
                format!("copilot seat not started: {why}"),
            ),
            program: name(&real),
        };
        let env = codex_list_env(&req, p, std::env::vars_os());
        let off_words =
            copilot_gate(&real, &req.argv, req.cwd.as_deref(), &env).map_err(refuse_copilot)?;
        req.argv.extend(off_words);
    }
    // B4 (08de5 11-28, agy 1.5.19): an agy seat is checked where it starts, as grok is — the
    // measured version only, the prompt on stdin and nothing that gives tools back or runs
    // them without asking, and none of the user's own hooks, MCP servers or plugins
    if crate::agy_wire::is_agy(&real) {
        let refuse_agy = |why: String| Refusal {
            error: ApiError::new(
                ErrorCode::ProgramNotAllowed,
                format!("agy seat not started: {why}"),
            ),
            program: name(&real),
        };
        let env = codex_list_env(&req, p, std::env::vars_os());
        agy_gate(&real, &req.argv, req.cwd.as_deref(), &env).map_err(refuse_agy)?;
    }
    req.argv[0] = real;
    Ok(req)
}

/// The agy seat's gate, at its start and again before every turn (agy starts anew each turn
/// and reads its set-up again): `agy --version` is [`aib_seatopen::AGY_MEASURED`], the words pass
/// [`aib_seatopen::agy_safe_refusal`], no `hooks.json` agy would run, `agy mcp list` lists
/// none and `agy plugin list --json` has none on (each read with `env` in `cwd`, cut after
/// [`MCP_LIST_WAIT`]).
fn macos_ver() -> String {
    sysinfo::System::os_version().unwrap_or_default()
}

fn agy_gate(
    real: &str,
    argv: &[String],
    cwd: Option<&std::path::Path>,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Result<(), String> {
    let is_work = aib_seatopen::is_agy_work_argv(argv);
    if is_work && (!cfg!(target_os = "macos") || !crate::agy_box::macos_ok(&macos_ver())) {
        return Err("agy work seat is macOS-only on measured versions (agy_work_os)".to_owned());
    }
    let here = cwd
        .map(std::path::Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let folder = || crate::agy_folder::ready(&here).map_err(|why| format!("{why} (agy_folder)"));
    // first too: agy is asked below in this folder, and one the system cleared away is made
    // again here (afb95 REVIEW-agy b7f1f68767 L1)
    if !is_work {
        folder()?;
    }
    let printed = probe_listed(real, &["--version".to_owned()], cwd, env);
    if !aib_seatopen::agy_version_ok(&printed) {
        if let Some(why) = version_unread("Antigravity", &printed) {
            return Err(why);
        }
        let said: String = printed
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(60)
            .collect();
        return Err(format!(
            "Antigravity is now {said:?}, not measured by AIB yet (AIB runs {} only) (agy_version)",
            aib_seatopen::AGY_MEASURED
        ));
    }
    if is_work {
        if let Some(why) = aib_seatopen::agy_work_refusal(argv) {
            return Err(format!("safety flag {why} (agy_safety_flags)"));
        }
    } else if let Some(why) = aib_seatopen::agy_safe_refusal(argv) {
        return Err(format!("safety flag {why} (agy_safety_flags)"));
    }
    let root = crate::agy_wire::agy_root(env)
        .ok_or_else(|| "agy's home folder is not known (agy_hooks)".to_owned())?;
    crate::agy_wire::no_hooks(&root, &here).map_err(|why| format!("{why} (agy_hooks)"))?;
    let mcp = probe_listed(real, &["mcp", "list"].map(String::from), cwd, env);
    crate::agy_wire::no_mcp(&mcp).map_err(|why| format!("{why} (agy_mcp)"))?;
    let plugins = probe_listed(
        real,
        &["plugin", "list", "--json"].map(String::from),
        cwd,
        env,
    );
    crate::agy_wire::no_plugins(&plugins).map_err(|why| format!("{why} (agy_plugins)"))?;
    // last, right before the program starts: the empty folder, never the project (afb95
    // REVIEW-agy-1529-empty-folder)
    if !is_work {
        folder()?;
    }
    Ok(())
}

/// [`agy_gate`] on one turn's words, with the environment that turn starts with, in the
/// seat's folder.
pub(crate) fn agy_turn_check(spec: &Spec) -> Result<(), String> {
    let env = seat_env(spec, std::env::vars_os());
    let real = spec.argv.first().map(String::as_str).unwrap_or_default();
    let words = crate::agy_wire::seat_words(&spec.argv);
    agy_gate(real, words, Some(&spec.cwd), &env)
}

/// The grok seat's gate, at its start and again before every turn (3e53b REVIEW-grok M1: grok
/// starts anew and reads its set-up again each turn): the version measured, every safe flag
/// once and nothing that gives a tool back, and nothing of the user's own set-up loaded
/// (`grok inspect --json`). The version and the listing are read with `env` in `cwd`, cut
/// after [`MCP_LIST_WAIT`] (3e53b N2: a grok stuck on `--version` held the start).
fn grok_gate(
    real: &str,
    argv: &[String],
    cwd: Option<&std::path::Path>,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Result<(), String> {
    let printed = probe_listed(real, &["--version".to_owned()], cwd, env);
    if !aib_seatopen::grok_version_ok(&printed) {
        if let Some(why) = version_unread("Grok", &printed) {
            return Err(why);
        }
        let said: String = printed
            .lines()
            .last()
            .unwrap_or("")
            .trim()
            .chars()
            .take(60)
            .collect();
        return Err(format!(
            "version not measured for aibd (1.0.70 only): {said} (grok_version)"
        ));
    }
    let is_work = aib_seatopen::is_grok_work_argv(argv);
    if is_work && (!cfg!(target_os = "macos") || !crate::grok_box::macos_ok(&macos_ver())) {
        return Err("grok work seat is macOS-only on measured versions (grok_work_os)".to_owned());
    }
    if is_work {
        if let Some(why) = aib_seatopen::grok_work_refusal(argv) {
            return Err(format!("safety flag {why} (grok_safety_flags)"));
        }
    } else if let Some(why) = aib_seatopen::grok_safe_refusal(argv) {
        return Err(format!("safety flag {why} (grok_safety_flags)"));
    }
    // the environment grok's listing is read with, and the seat's program starts with, turns
    // off what grok takes from Claude Code's and Cursor's set-up (grok's own switches, given
    // by aibd alone: [`gate`]); without them nothing starts (3e53b 11-29 05:31)
    if !crate::grok_wire::compat_is_off(env) {
        return Err(
            "the seat's environment does not turn off Claude Code's and Cursor's set-up for grok (grok_compat_env)"
                .to_owned(),
        );
    }
    if !is_work {
        let ask = ["inspect", "--json"].map(String::from);
        let listed = probe_listed(real, &ask, cwd, env);
        // what grok says its switches turned off is left out only once that is proven for this
        // version (grok_wire::PROVEN_1_0_70: not yet, so no home is given and all of it counts)
        let home = crate::grok_wire::deduct_home(env);
        let listed = crate::grok_wire::without_turned_off(&listed, home.as_deref());
        if let Err(why) = crate::grok_wire::nothing_loaded(&listed) {
            return Err(format!("{why} (grok_user_setup)"));
        }
    }
    Ok(())
}

/// [`grok_gate`] on one turn's words, with the environment that turn starts with (the
/// seat's own, without the session marker), in the seat's folder.
pub(crate) fn grok_turn_check(spec: &Spec) -> Result<(), String> {
    let env = seat_env(spec, std::env::vars_os());
    let real = spec.argv.first().map(String::as_str).unwrap_or_default();
    grok_gate(real, &spec.argv, Some(&spec.cwd), &env)
}

/// The copilot seat's gate, at its start and again before every turn (as [`grok_gate`]):
/// the version its words were read against, every safe flag once and nothing that gives a
/// tool back or puts the prompt in argv; the words that turn off every MCP server `copilot
/// mcp list --json` lists (read with `env` in `cwd`, cut after [`MCP_LIST_WAIT`]).
fn copilot_gate(
    real: &str,
    argv: &[String],
    cwd: Option<&std::path::Path>,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Result<Vec<String>, String> {
    crate::copilot_wire::pinned(env).map_err(|why| format!("{why} (copilot_pin)"))?;
    let printed = probe_listed(real, &["--version".to_owned()], cwd, env);
    if !aib_seatopen::copilot_version_ok(&printed) {
        if let Some(why) = version_unread("Copilot", &printed) {
            return Err(why);
        }
        let said: String = printed
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(60)
            .collect();
        return Err(format!(
            "Copilot is now {said:?}, not measured by AIB yet (AIB runs {} only) (copilot_version)",
            aib_seatopen::COPILOT_PINNED
        ));
    }
    let is_work = aib_seatopen::is_copilot_work_argv(argv);
    if is_work && (!cfg!(target_os = "macos") || !crate::copilot_box::macos_ok(&macos_ver())) {
        return Err(
            "copilot work seat is macOS-only on measured versions (copilot_work_os)".to_owned(),
        );
    }
    if is_work {
        if let Some(why) = aib_seatopen::copilot_work_refusal(argv) {
            return Err(format!("safety flag {why} (copilot_safety_flags)"));
        }
    } else if let Some(why) = aib_seatopen::copilot_safe_refusal(argv) {
        return Err(format!("safety flag {why} (copilot_safety_flags)"));
    }
    let here = cwd
        .map(std::path::Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    crate::copilot_wire::nothing_runs(env, &here)
        .map_err(|why| format!("{why} (copilot_hooks)"))?;
    let ask = ["mcp", "list", "--json"].map(String::from);
    let listed = probe_listed(real, &ask, cwd, env);
    crate::copilot_wire::mcp_off(&listed).map_err(|why| format!("{why} (copilot_mcp)"))
}

/// [`copilot_gate`] on one turn's words: an MCP server listed now that the seat's words do
/// not turn off (added after the seat opened) refuses the turn.
pub(crate) fn copilot_turn_check(spec: &Spec) -> Result<(), String> {
    let env = seat_env(spec, std::env::vars_os());
    let real = spec.argv.first().map(String::as_str).unwrap_or_default();
    let off_words = copilot_gate(real, &spec.argv, Some(&spec.cwd), &env)?;
    for pair in off_words.chunks(2) {
        if !spec.argv.windows(2).any(|w| w == pair) {
            let name = pair.get(1).map_or("", String::as_str);
            return Err(format!(
                "MCP server {name} was added after the seat opened (copilot_mcp)"
            ));
        }
    }
    Ok(())
}

/// Why a seat is not started when `<name> --version` printed nothing: it failed, or gave no
/// answer in time. Its version is not known then, which is not the same as one AIB has not
/// measured: that word sends the person to change a program that may be the right one.
fn version_unread(name: &str, printed: &str) -> Option<String> {
    let none = printed.trim().is_empty();
    none.then(|| format!("{name} did not say its version (version_unread)"))
}

/// What `real <args>` prints in `cwd` with `env`, or nothing when it fails or takes more than
/// [`MCP_LIST_WAIT`] (5d33a PREREAD-codexmcp L1: a program stuck on a login or a version check
/// would hold the seat's start; a listing not read starts nothing). codex's MCP list and
/// grok's set-up listing both read through it.
fn probe_listed(
    real: &str,
    args: &[String],
    cwd: Option<&std::path::Path>,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> String {
    let mut c = std::process::Command::new(real);
    c.env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    let Ok(mut child) = c.spawn() else {
        return String::new();
    };
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return String::new();
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("aibd-probe-list".into())
        .spawn(move || {
            let mut b = Vec::new();
            let _ = std::io::Read::read_to_end(&mut out, &mut b);
            let _ = tx.send(b);
        });
    // one wake-up for the answer or at the end of a start request's bound: not a periodic
    // timer (ADR 0005 named exception, as `sessions::wait_timeout`)
    #[allow(clippy::disallowed_methods)]
    let got = rx.recv_timeout(MCP_LIST_WAIT);
    match got {
        Ok(b) if child.wait().is_ok_and(|s| s.success()) => {
            String::from_utf8_lossy(&b).into_owned()
        }
        Ok(_) => String::new(),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            String::new()
        }
    }
}

/// What `codex <flags> mcp list --json` prints in `cwd`, or nothing when it fails or takes more
/// than [`MCP_LIST_WAIT`] (5d33a PREREAD-codexmcp L1: a codex stuck on a login or a version
/// check would hold the seat's start; the list not read, the seat does not start).
fn codex_mcp_listed(
    real: &str,
    flags: &[String],
    cwd: Option<&std::path::Path>,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> String {
    let mut args: Vec<String> = flags.to_vec();
    args.extend(["mcp", "list", "--json"].map(String::from));
    probe_listed(real, &args, cwd, env)
}

/// The environment `codex mcp list` runs with: the one the seat's own codex gets
/// ([`crate::platform::session::child_env`]: aibd's inherited names, the request's env, a
/// preview's seat HOME), without the `AIBD_SESSION` marker (the list is not the session).
fn codex_list_env(
    req: &Request,
    p: &SessionPolicy,
    parent: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let spec = Spec {
        id: String::new(),
        argv: Vec::new(),
        cwd: std::path::PathBuf::new(),
        env: req.env.clone(),
        pass: without(p.env.clone(), &req.withhold),
        input: false,
    };
    seat_env(&spec, parent)
}

/// The environment `spec`'s program starts with over `parent`, without the session marker: a
/// listing or a check run beside the seat is not the seat (0eed7 VERIFY-codexcfg-65be8029).
pub(crate) fn seat_env(
    spec: &Spec,
    parent: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut env = crate::platform::session::child_env(spec, parent);
    env.retain(|(k, _)| {
        !allowlist::env_name_eq(&k.to_string_lossy(), crate::platform::session::SESSION_ENV)
    });
    env
}

/// How long a codex seat's start waits for `codex mcp list` (5d33a L1).
pub const MCP_LIST_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

struct Entry {
    rec: Session,
    run: Arc<Mutex<Box<dyn Running>>>,
    /// The session's stdin (a seat's session only, S89-input); `None` = it takes no input.
    input: Option<Arc<InputPipe>>,
    /// A stop (DELETE, root exit, shutdown) is running on this session.
    stopping: bool,
    /// Next event sequence for this session's aggregate.
    seq: i64,
    order: u64,
    /// A background re-check of its slot is running (one at a time).
    rescanning: bool,
}

/// A session waiting for a slot: what is needed to start it later. Its env stays in
/// memory only (never stored, never returned).
struct Queued {
    rec: Session,
    /// `argv[0]` as the request gave it, before the M1 gate resolved it:
    /// the gate runs again at dequeue (043dd M2-1 / ADR 0003: every spawn
    /// resolves the real path again). `None` = started without the gate
    /// (tests calling [`Sessions::start`] directly).
    asked: Option<String>,
    cwd: PathBuf,
    env: Vec<(String, String)>,
    /// [`Request::withhold`], kept for the start.
    withhold: Vec<String>,
    /// [`Request::input`], kept for the start.
    input: bool,
    /// The request's `timeout_s` (S79-p11b), counted from the start, not the queue.
    timeout: Option<Duration>,
    /// Next event sequence (`session.queued` was 1).
    seq: i64,
    order: u64,
}

#[derive(Default)]
struct Inner {
    /// Waiting for a slot, oldest first (ADR 0005 §5).
    queue: VecDeque<Queued>,
    /// Running sessions, and stop_unconfirmed ones still holding a slot.
    live: HashMap<String, Entry>,
    ended: VecDeque<(u64, Session)>,
    /// Slots taken by POSTs that are spawning right now (H3).
    reserved: usize,
    /// Starts that failed but may have left a process nobody controls
    /// (`SpawnFail::left_running`): their slots stay taken (H2, 043dd #539).
    held_unknown: usize,
    shutting: bool,
    /// A dequeue thread is running (043dd L1: one at a time).
    dequeuing: bool,
    next_order: u64,
    /// S89-state (5d33a L1): the seat of each start whose slot is reserved but not yet in
    /// `live` (one entry per reserved seat start), so archiving sees it as busy.
    starting: Vec<String>,
    /// S89-state: archived seats; nothing starts on them (read back from the store at start).
    archived: std::collections::HashSet<String>,
    /// S89-state (5d33a 853ee100 L2): the archived seats could not be read at start, so no
    /// seat's session starts (an unknown list is not an empty one).
    archived_unknown: bool,
    /// S89-state (5d33a 853ee100 L1): the seat of each failed start that may have left a
    /// process running (`held_unknown`); such a seat stays busy, as its slot stays taken.
    held: Vec<String>,
    /// A queued session taken off `queue` by `dequeue` and not yet in `live` or `ended`
    /// (regate / spawn run outside the lock). `get` and `list` read it so the session is
    /// never missing in between (#871 rust macos: GET answered 404 session_not_found).
    leaving: Vec<(u64, Session)>,
}

impl Inner {
    /// The session `id` is in `live` or `ended` now (or was never leaving): drop its row.
    fn left(&mut self, id: &str) {
        if let Some(i) = self.leaving.iter().position(|(_, s)| s.id == id) {
            self.leaving.swap_remove(i);
        }
    }

    fn started(&mut self, seat_id: Option<&String>) {
        if let Some(sid) = seat_id {
            if let Some(i) = self.starting.iter().position(|x| x == sid) {
                self.starting.swap_remove(i);
            }
        }
    }

    /// The seat has a session that is running, waiting, being started, or stopped without
    /// confirmation (still holding its slot).
    fn seat_busy(&self, seat_id: &str) -> bool {
        self.starting.iter().any(|x| x == seat_id)
            || self
                .queue
                .iter()
                .any(|q| q.rec.seat_id.as_deref() == Some(seat_id)) // waits for a slot
            || self
                .live
                .values()
                .any(|e| e.rec.seat_id.as_deref() == Some(seat_id))
            || self.held.iter().any(|x| x == seat_id)
    }

    /// Why a session may not start on this seat now (S89-state): the seat is archived, or
    /// the archived seats could not be read at start (5d33a L2). Checked under the lock
    /// archiving takes.
    fn seat_refused(&self, seat_id: Option<&String>) -> Option<ApiError> {
        let sid = seat_id?;
        if self.archived_unknown {
            return Some(ApiError::new(
                ErrorCode::Internal,
                "the archived seats could not be read when aibd started; restart aibd",
            ));
        }
        if self.archived.contains(sid) {
            return Some(ApiError::new(
                ErrorCode::SeatArchived,
                "the seat was archived",
            ));
        }
        None
    }
}

/// The archived seats read at start, and whether the read failed (S89-state, 5d33a L2).
pub(crate) fn archived_from(
    r: aib_store::Result<Vec<aib_store::Seat>>,
) -> (std::collections::HashSet<String>, bool) {
    match r {
        Ok(all) => (
            all.into_iter()
                .filter(|x| x.state == aib_store::ARCHIVED)
                .map(|x| x.seat_id)
                .collect(),
            false,
        ),
        Err(err) => {
            tracing::error!(error = %err, "could not read archived seats; no seat session starts");
            (std::collections::HashSet::new(), true)
        }
    }
}

pub struct Sessions {
    inner: Mutex<Inner>,
    cv: Condvar,
    store: Arc<Store>,
    lineage: Option<Arc<Lineage>>,
    spawn: SpawnFn,
    max: usize,
    default_cwd: PathBuf,
    /// How long the background slot re-check runs (a63ab: 30 s; tests shorten it).
    /// (window, longest pass, the slow re-check's window after it; zero: none): test hooks only
    /// change them.
    rescan_window: Mutex<(Duration, Duration, Duration)>,
    /// M1 gate rejections, folded per token + code per minute.
    rejections: allowlist::RejectLog,
    /// The M1 gate, run again when a queued session leaves the queue.
    /// Set by the server ([`Sessions::set_policy`]); `None` = no re-check.
    policy: Mutex<Option<Arc<SessionPolicy>>>,
    /// Set once by the server ([`Sessions::set_hooks`]); unset = defaults.
    hooks: std::sync::OnceLock<Hooks>,
    /// A11 who-is-alive, set once by the server ([`Sessions::set_alive`]).
    alive: std::sync::OnceLock<Arc<crate::alive::Alive>>,
    /// N-revive L7: the sessions aibd brought back at its start, and when ([`Sessions::mark_rejoined`]).
    rejoined: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// B1dm-S5: told the seat of every session that starts (direct or out of the queue), so
    /// what was sent to it while it was not running is written now (seat_send::redeliver).
    started: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<String>>,
    /// N-workspace: which seats are in a turn (a write starts one, the provider's result line
    /// ends it); the end of a turn is told on `started` too, so what waited is written then.
    turns: Arc<crate::turns::Turns>,
    /// N-workspace: what a seat has not seen of its shared conversations, put in front of the
    /// text that starts its next turn. Set once by the server; unset = nothing added.
    catch_up: std::sync::OnceLock<Arc<dyn crate::catch_up::CatchUp>>,
    /// 問答 (DESIGN-qa-pair-aibd r4): the person's questions and the answers of their turns.
    /// Set once by the server; unset = nothing kept.
    qa: std::sync::OnceLock<Arc<crate::qa_pairs::QaPairs>>,
    /// G1 (c2f0b 12-06 乙): the old code the library holds for a seat now, asked again when a
    /// seat's session leaves the queue. Set once by the server; unset = the env as queued.
    seat_code: std::sync::OnceLock<SeatCode>,
    /// S89-live-2: what a seat's next session is told first ([`Sessions::set_persona`]).
    personas: Mutex<std::collections::HashMap<String, String>>,
    /// What a seat is told of its second brain with the next words to it ([`Sessions::set_brief`]).
    briefs: Arc<Mutex<std::collections::HashMap<String, Brief>>>,
    me: std::sync::Weak<Sessions>,
}

/// The stored form of a session: argv[0]'s file name and the count only,
/// never argv or env (spec 9.4).
fn row_of(s: &Session) -> SessionRow {
    SessionRow {
        session_id: s.id.clone(),
        seat_id: s.seat_id.clone(),
        pid: s.pid,
        argv0: s
            .argv
            .first()
            .and_then(|a| Path::new(a).file_name())
            .map(|n| n.to_string_lossy().into_owned()),
        argc: i64::try_from(s.argv.len()).unwrap_or(i64::MAX),
        state: s.state.to_owned(),
        holds_slot: s.holds_slot,
        started_at: s.started_at.clone(),
        ended_at: s.ended_at.clone(),
        ended_by: s.ended_by.map(str::to_owned),
        exit_code: s.exit_code,
        signal: s.signal.clone(),
        stop_status: s.stop.as_ref().map(|v| v.status.to_owned()),
        stop_reason: s.stop.as_ref().and_then(|v| v.reason.clone()),
        updated_at: now_rfc3339(),
    }
}

/// Seats of the running sessions in `g`, once each.
fn live_seats_of(g: &Inner) -> Vec<String> {
    let mut v: Vec<String> = g
        .live
        .values()
        .filter(|e| e.rec.state == "running")
        .filter_map(|e| e.rec.seat_id.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// The longest a text waits for the seat's provider to take it.
pub const INPUT_WAIT: Duration = Duration::from_secs(5);

/// A seat session's stdin (S89-input) and whether a write to it is still under way.
struct InputPipe {
    w: Mutex<crate::platform::session::Input>,
    busy: std::sync::atomic::AtomicBool,
    /// S89-live-2: the session is `codex app-server`; texts go as its `turn/start`.
    codex: Option<Arc<crate::codex_wire::Codex>>,
    /// DESIGN-seat-skills: a claude seat asked for its skills at its start: a text waits for
    /// the answer, at most [`crate::timers::SEAT_SKILLS_WAIT`] from then.
    skills: Option<(Arc<crate::seat_skills::Asked>, Instant)>,
}

/// Where [`Sessions::write_input`] put a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub session_id: String,
    /// The provider had not taken it within the limit: it is still being written and arrives
    /// when the provider reads again (lost only if the pipe closes first).
    pub late: bool,
}

/// Why [`Sessions::write_input`] wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    /// The seat has no running session (never started, ended, or stopping).
    NoSession,
    /// S89-live-4: the seat's session is still waiting for a free slot (`pending`), so
    /// there is no process to write to yet; said as queued, not as "not running".
    Queued,
    /// Its session takes no input (started without a stdin pipe).
    NoInput,
    /// The pipe is closed: the provider stopped reading.
    Closed,
    /// An earlier text is still being written (the provider has not taken it): nothing was
    /// written, the text can be sent again later.
    Busy,
    /// N-workspace: the seat is in a turn; a message from another seat waits for its end.
    InTurn,
    /// S89-live-2: the seat's provider is still starting its conversation (codex: thread/start
    /// not answered yet); a message waits, written once it is.
    Starting,
    /// Host seat swap r1 (3e53b L1): the preview is being swapped and the seat was closed for it
    /// ([`crate::preview_swap::closed`]); a message waits for the new build.
    Swapping,
    /// 暫時提權: the program the seat had while its permission was raised was not seen to stop
    /// ([`crate::perm_raise_do::shut`]); nothing goes into it, a message waits until it is gone.
    Shut,
    /// 暫時提權: the seat's permission is raised for a time ([`crate::perm_raise_do::holds`]): what
    /// another seat or a schedule sends it waits until it is back.
    Held,
}

impl InputError {
    pub fn code(self) -> &'static str {
        match self {
            InputError::NoSession => "seat_not_running",
            InputError::Queued => "seat_queued",
            InputError::NoInput => "seat_takes_no_input",
            InputError::Closed => "seat_input_closed",
            InputError::Busy => "seat_input_busy",
            InputError::InTurn => "seat_in_turn",
            InputError::Starting => "seat_starting",
            InputError::Swapping => "seat_swapping",
            InputError::Shut => "seat_shut",
            InputError::Held => "held_until_lowered",
        }
    }
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a seat is told of its second brain, and whether it went out with a turn that is on.
struct Brief {
    text: String,
    sent: bool,
}

fn brief_sent(all: &Mutex<std::collections::HashMap<String, Brief>>, seat_id: &str, sent: bool) {
    if let Some(b) = lock_map(all).get_mut(seat_id) {
        b.sent = sent;
    }
}

/// The turn it went out with is over: not told again, unless the turn ended in an error.
fn brief_heard(all: &Mutex<std::collections::HashMap<String, Brief>>, seat_id: &str, failed: bool) {
    let mut all = lock_map(all);
    if failed {
        if let Some(b) = all.get_mut(seat_id) {
            b.sent = false;
        }
    } else if all.get(seat_id).is_some_and(|b| b.sent) {
        all.remove(seat_id);
    }
}

fn lock_map<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `Retry-After` on `thermal_nogo`: the guard re-reads no faster than this.
const THERMAL_RETRY_AFTER_SECS: &str = "600";

/// The old seat code the library holds for a seat id now (`seat_dm::moved_code`).
pub type SeatCode = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// What the thermal guard (ADR 0005 §1, R1 PR 3) plugs into the sessions.
///
/// Both are called **with the sessions lock held**: they may only read or
/// write their own state (atomics) and must never call back into
/// [`Sessions`], which would deadlock. To make the queue move after a NOGO
/// ends, call [`Sessions::kick_now`] from outside the hook.
pub struct Hooks {
    /// `false` ⇒ no session starts: a POST answers `thermal_nogo` (not
    /// queued) and the queue holds what it has.
    pub launch_allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    /// `(old, new)` count of `live` entries (running and stop_unconfirmed),
    /// called only when it changed.
    pub on_running_changed: Arc<dyn Fn(usize, usize) + Send + Sync>,
}

impl Default for Hooks {
    fn default() -> Self {
        Hooks {
            launch_allowed: Arc::new(|| true),
            on_running_changed: Arc::new(|_, _| {}),
        }
    }
}

/// 043dd f6500f85 L1: a dequeue thread that panics must not leave
/// `dequeuing` set, or no kick would ever start another and the queue would
/// stand still. A normal return clears it itself, under the lock that saw
/// nothing to do; this only acts while unwinding.
struct DequeueGuard<'a>(&'a Mutex<Inner>);

impl Drop for DequeueGuard<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(self.0).dequeuing = false;
        }
    }
}

static LEAVES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Test hook: while set, a stop asked for ends nothing and answers that the program still runs
/// (aibd's own shutdown still stops it).
#[doc(hidden)]
pub fn stops_leave_it_running_for_test(on: bool) {
    LEAVES.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// What a stop that did not end the program `pid` answers.
fn left_running(pid: u32) -> Stop {
    Stop {
        status: crate::platform::session::StopStatus::TreeNotClean,
        survivors: vec![pid],
        tree_size: 1,
        signals: Vec::new(),
        blind_spots: Vec::new(),
        candidates: Default::default(),
    }
}

impl Sessions {
    /// `default_cwd` (`<data dir>/sessions`) must exist.
    /// aibd's private sessions folder (also the default cwd): where a seat's checked persona
    /// text is kept for its provider to read (S89-live-persona).
    pub fn private_dir(&self) -> &std::path::Path {
        &self.default_cwd
    }

    pub fn new(
        store: Arc<Store>,
        lineage: Option<Arc<Lineage>>,
        spawn: SpawnFn,
        max: usize,
        default_cwd: PathBuf,
    ) -> Arc<Sessions> {
        // a session still open when the previous aibd stopped is
        // `interrupted`, never re-attached (DECISION-11 B, ADR 0004)
        match store.interrupt_open_sessions(now_rfc3339(), || {
            new_id("ev_").unwrap_or_else(|_| format!("ev_restart_{}", now_rfc3339()))
        }) {
            Ok(ids) if !ids.is_empty() => {
                tracing::warn!(
                    count = ids.len(),
                    "sessions open at the last stop marked interrupted"
                );
            }
            Ok(_) => {}
            Err(err) => tracing::error!(error = %err, "could not mark open sessions interrupted"),
        }
        let (archived, archived_unknown) = archived_from(store.seats());
        Arc::new_cyclic(|me| Sessions {
            inner: Mutex::new(Inner {
                archived,
                archived_unknown,
                ..Inner::default()
            }),
            cv: Condvar::new(),
            store,
            lineage,
            spawn,
            max,
            default_cwd,
            rescan_window: Mutex::new((RESCAN_WINDOW, RESCAN_PASS_MIN, RESCAN_SLOW_WINDOW)),
            rejections: allowlist::RejectLog::default(),
            policy: Mutex::new(None),
            hooks: std::sync::OnceLock::new(),
            alive: std::sync::OnceLock::new(),
            rejoined: Mutex::new(std::collections::HashMap::new()),
            started: std::sync::OnceLock::new(),
            turns: Arc::default(),
            catch_up: std::sync::OnceLock::new(),
            qa: std::sync::OnceLock::new(),
            seat_code: std::sync::OnceLock::new(),
            personas: Mutex::default(),
            briefs: Arc::default(),
            me: me.clone(),
        })
    }

    /// S89-state (IFACE-S89-state-archive-043dd-1118 r1): archive the seat unless it has a
    /// session running, waiting, being started or not confirmed stopped (`seat_busy`). The
    /// check, the store write and the archived mark happen under the lock every start
    /// takes (5d33a L1), so no session can start in between.
    pub fn archive_seat(
        &self,
        seat_id: &str,
        by: &str,
    ) -> Result<aib_store::SeatArchive, ApiError> {
        let event_id =
            new_id("ev_").map_err(|_| ApiError::new(ErrorCode::Internal, "internal error"))?;
        let mut g = lock(&self.inner);
        if g.seat_busy(seat_id) {
            // 5d33a 5faca987 N1: a held start is cleared only by a restart, not by a stop
            let why = if g.held.iter().any(|x| x == seat_id) {
                "a failed start on this seat may have left a process running; restart aibd first"
            } else {
                "the seat has a session; stop it first"
            };
            return Err(ApiError::new(ErrorCode::SeatBusy, why));
        }
        let r = self
            .store
            .archive_seat(seat_id, event_id, now_rfc3339(), by)
            .map_err(|_| ApiError::new(ErrorCode::Internal, "internal error"))?;
        if !matches!(r, aib_store::SeatArchive::NotFound) {
            g.archived.insert(seat_id.to_owned());
            // DESIGN-ai-rooms 2.2: an archived seat's room history goes with it
            crate::rooms::board().forget(seat_id);
        }
        Ok(r)
    }

    /// A11: tell `alive` when a seat's session starts and ends. Set once.
    pub fn set_alive(&self, a: Arc<crate::alive::Alive>) {
        let _ = self.alive.set(a);
    }

    /// Where the seat of each session that starts is sent (B1dm-S5; set once at start).
    pub fn set_started(&self, tx: tokio::sync::mpsc::UnboundedSender<String>) {
        let _ = self.started.set(tx);
    }

    /// The working folders of the sessions aibd has now, in any state still live and queued
    /// (disk-clean: a build cache in one is in use; reads only memory).
    pub fn live_cwds(&self) -> Vec<PathBuf> {
        let g = lock(&self.inner);
        g.live
            .values()
            .map(|e| PathBuf::from(&e.rec.cwd))
            .chain(g.queue.iter().map(|q| q.cwd.clone()))
            .collect()
    }

    /// Seats with a running session now (A11; reads only memory).
    pub fn live_seats(&self) -> Vec<String> {
        live_seats_of(&lock(&self.inner))
    }

    /// Seats that are running or on their way to it: a live session (any state still in
    /// `live`), a start being spawned, a session waiting in the queue (0eed7 VERIFY-turnfail r2
    /// 2: a seat just opened is not said to be not running).
    pub fn seats_up(&self) -> Vec<String> {
        let g = lock(&self.inner);
        let mut v: Vec<String> = g
            .live
            .values()
            .filter_map(|e| e.rec.seat_id.clone())
            .chain(g.starting.iter().cloned())
            .chain(g.queue.iter().filter_map(|q| q.rec.seat_id.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// The M1 policy the queue re-checks a waiting session against when it
    /// leaves the queue (the same one the POST gate used).
    pub fn set_policy(&self, p: Arc<SessionPolicy>) {
        *self.policy.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
    }

    /// The policy in force now (W-10: the page can write one while aibd runs). None before
    /// [`Self::set_policy`].
    pub fn policy(&self) -> Option<Arc<SessionPolicy>> {
        self.policy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The policy's env names: a child inherits aibd's own value of each (T80,
    /// [`crate::platform::session::child_env`]). None before [`Self::set_policy`].
    fn pass_names(&self) -> Vec<String> {
        self.policy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|p| p.env.clone())
            .unwrap_or_default()
    }

    /// [`Self::pass_names`] without `withhold` (names compared as the platform does).
    fn pass_names_without(&self, withhold: &[String]) -> Vec<String> {
        without(self.pass_names(), withhold)
    }

    /// The thermal guard's hooks ([`Hooks`]). Once: a second call is
    /// refused (`false`) and the first stays. Set under the sessions lock and
    /// told the current count at once (`(0, n)` when sessions already run), so
    /// a guard set late still hears its 0→n (a9136 3a L1).
    pub fn set_hooks(&self, h: Hooks) -> bool {
        let g = lock(&self.inner);
        if self.hooks.set(h).is_err() {
            return false;
        }
        self.running_changed(0, &g);
        true
    }

    /// Caller holds the lock.
    fn launch_allowed(&self) -> bool {
        self.hooks.get().is_none_or(|h| (h.launch_allowed)())
    }

    /// Caller holds the lock; `old` = `live.len()` before the change.
    fn running_changed(&self, old: usize, g: &Inner) {
        let new = g.live.len();
        if old != new {
            if let Some(h) = self.hooks.get() {
                (h.on_running_changed)(old, new);
            }
        }
    }

    /// Start waiting sessions now if slots are free: the thermal guard calls
    /// this when a NOGO ends, or the queue would wait for the next slot change.
    pub fn kick_now(&self) {
        let mut g = lock(&self.inner);
        self.kick(&mut g);
    }

    /// Test hook: a shorter background re-check window (and, since test
    /// stops return at once, a shorter least time a pass needs), no slow one after it.
    #[doc(hidden)]
    pub fn set_rescan_window_for_test(&self, window: Duration, pass_min: Duration) {
        self.set_rescan_windows_for_test(window, pass_min, Duration::ZERO);
    }

    /// Test hook: [`Self::set_rescan_window_for_test`] with a slow re-check of `slow` after it.
    #[doc(hidden)]
    pub fn set_rescan_windows_for_test(
        &self,
        window: Duration,
        pass_min: Duration,
        slow: Duration,
    ) {
        *self.rescan_window.lock().unwrap_or_else(|e| e.into_inner()) = (window, pass_min, slow);
    }

    /// Newest first: running and stop_unconfirmed, then the recent ended.
    /// perf-thermal (DESIGN-plugins-perf-clean-ebab8-1127 r1 §B): running session `id`'s tree
    /// below normal priority (`low`), or back where the platform can. Only a session this aibd
    /// runs now and is not stopping; the platform proves each process is its own
    /// ([`crate::platform::session::Running::set_low`]). Runs the platform call on the caller's
    /// thread (a scan on macOS): call it from a blocking thread.
    pub fn set_low(
        &self,
        id: &str,
        low: bool,
    ) -> Result<crate::platform::session::Lowered, &'static str> {
        let run = {
            let g = lock(&self.inner);
            let e = g.live.get(id).ok_or("not_running")?;
            if e.rec.state != "running" || e.stopping {
                return Err("not_running");
            }
            e.run.clone()
        };
        let mut r = lock_map(&run);
        r.set_low(low)
    }

    pub fn list(&self) -> Vec<Session> {
        let g = lock(&self.inner);
        let mut v: Vec<(u64, Session)> = g
            .live
            .values()
            .map(|e| (e.order, e.rec.clone()))
            .chain(g.queue.iter().map(|q| (q.order, q.rec.clone())))
            .chain(g.leaving.iter().cloned())
            .chain(g.ended.iter().cloned())
            .collect();
        v.sort_by_key(|(o, _)| std::cmp::Reverse(*o));
        v.into_iter().map(|(_, s)| s).collect()
    }

    /// S89-input: write `line` to the stdin of `seat_id`'s running session, waiting at most
    /// [`INPUT_WAIT`] (call it off the async runtime). Where it went, or why nothing was.
    pub fn write_input(&self, seat_id: &str, line: &[u8]) -> Result<Written, InputError> {
        self.write_input_within(seat_id, line, INPUT_WAIT, None, None)
    }

    /// [`Sessions::write_input`] saying whose words these are (afb95 REVIEW-qa-pair-aibd
    /// appendix 1 L1): `ask` = the person's question ([`crate::qa_pairs`]); `None` = anyone
    /// else's, which freezes the seat's open question.
    pub fn write_input_as(
        &self,
        seat_id: &str,
        line: &[u8],
        ask: Option<&crate::qa_pairs::Ask>,
    ) -> Result<Written, InputError> {
        self.write_input_within(seat_id, line, INPUT_WAIT, None, ask)
    }

    /// N-workspace: [`Sessions::write_input`] for a message another seat sends: refused with
    /// [`InputError::InTurn`] while `seat_id` is in a turn, so it waits for the turn to end.
    pub fn write_input_between_turns(
        &self,
        seat_id: &str,
        line: &[u8],
    ) -> Result<Written, InputError> {
        self.write_input_alone(seat_id, line, &|| {})
    }

    /// [`Sessions::write_input_between_turns`] for what another seat or a schedule sends: a seat
    /// raised for a time takes none of it ([`InputError::Held`]), it waits until the seat is back.
    pub fn write_letter(&self, seat_id: &str, line: &[u8]) -> Result<Written, InputError> {
        if crate::perm_raise_do::holds(seat_id).is_some() {
            return Err(InputError::Held);
        }
        self.write_input_between_turns(seat_id, line)
    }

    /// [`Sessions::write_input_between_turns`]; `begun` is called once its turn is begun and
    /// before it is written ([`crate::turns::Turns::begins`]).
    pub fn write_input_alone(
        &self,
        seat_id: &str,
        line: &[u8],
        begun: &dyn Fn(),
    ) -> Result<Written, InputError> {
        if self.turns.in_turn(seat_id) {
            return Err(InputError::InTurn);
        }
        self.write_input_within(seat_id, line, INPUT_WAIT, Some(begun), None)
    }

    /// S89-live-2: what a seat's session is told first ([`crate::seat_pack::rules`]: its mode and
    /// persona), handed over by codex in thread/start and by grok, copilot and agy with the first
    /// message; set just before the session starts and taken once by it.
    pub fn set_persona(&self, seat_id: &str, text: String) {
        lock_map(&self.personas).insert(seat_id.to_owned(), text);
    }

    /// The words kept for a start that did not come.
    pub fn forget_persona(&self, seat_id: &str) {
        self.take_persona(seat_id);
    }

    fn take_persona(&self, seat_id: &str) -> Option<String> {
        lock_map(&self.personas).remove(seat_id)
    }

    /// What the seat is told of its second brain ([`crate::seat_brief`], security review
    /// pending), in front of the words that start its next turn. It goes again with the turn after
    /// one that ended in an error, and no more once one did not. Set before the seat starts.
    pub fn set_brief(&self, seat_id: &str, text: String) {
        let b = Brief { text, sent: false };
        lock_map(&self.briefs).insert(seat_id.to_owned(), b);
    }

    pub fn forget_brief(&self, seat_id: &str) {
        lock_map(&self.briefs).remove(seat_id);
    }

    /// Set the catch-up (once; the server does it with the message library).
    /// See the `seat_code` field. Later calls are ignored.
    pub fn set_seat_code(&self, f: SeatCode) {
        let _ = self.seat_code.set(f);
    }

    /// G1 (c2f0b 12-06 乙): the env of a seat's session as it leaves the queue. Only the old
    /// code is read again (a move or an unmove while it waited counts: moved away, it no
    /// longer says it is that seat; moved in, it does); every other name stays as queued.
    /// A session aibd gave no seat names (no `AIB_SEAT_ID`) is left alone.
    fn env_at_start(
        &self,
        seat_id: Option<&str>,
        mut env: Vec<(String, String)>,
    ) -> Vec<(String, String)> {
        let [seat_name, ..] = allowlist::SEAT_ENV;
        let (Some(seat), Some(code_of)) = (seat_id, self.seat_code.get()) else {
            return env;
        };
        if !env.iter().any(|(k, v)| k == seat_name && v == seat) {
            return env;
        }
        env.retain(|(k, _)| k != allowlist::SEAT_CODE_ENV);
        if let Some(code) = code_of(seat) {
            env.push((allowlist::SEAT_CODE_ENV.to_owned(), code));
        }
        env
    }

    pub fn set_catch_up(&self, c: Arc<dyn crate::catch_up::CatchUp>) {
        let _ = self.catch_up.set(c);
    }

    /// DESIGN-model-live r1: one control line (a claude `control_request`) to `seat_id`'s running
    /// session, starting no turn and not counted as anyone's words. `false`: no running
    /// stream-json claude session, or the write failed. Call it off the async runtime.
    pub fn write_control(&self, seat_id: &str, line: &[u8]) -> bool {
        use std::io::Write as _;
        if crate::perm_raise_do::shut(seat_id) {
            return false;
        }
        let pipe = {
            let g = lock(&self.inner);
            g.live
                .values()
                .find(|e| e.rec.seat_id.as_deref() == Some(seat_id) && !e.stopping)
                .and_then(|e| e.input.clone())
        };
        let Some(p) = pipe.filter(|p| p.codex.is_none()) else {
            return false;
        };
        let mut w = p.w.lock().unwrap_or_else(|e| e.into_inner());
        w.write_all(line).and_then(|()| w.flush()).is_ok()
    }

    /// Set the question and answer pairs (once; the server does it).
    pub fn set_qa(&self, q: Arc<crate::qa_pairs::QaPairs>) {
        let _ = self.qa.set(q);
    }

    /// The question and answer pairs, when the server set them.
    pub fn qa(&self) -> Option<Arc<crate::qa_pairs::QaPairs>> {
        self.qa.get().cloned()
    }

    /// The id of `seat_id`'s session running now (not stopping), if any.
    pub fn live_session(&self, seat_id: &str) -> Option<String> {
        lock(&self.inner)
            .live
            .values()
            .find(|e| e.rec.seat_id.as_deref() == Some(seat_id) && !e.stopping)
            .map(|e| e.rec.id.clone())
    }

    /// The root pid of every session aibd runs now, stopping ones too (on Linux each is a
    /// seat's reaper: r46 ghost-end, afb95 NOTE 1).
    pub fn live_roots(&self) -> Vec<u32> {
        lock(&self.inner).live.values().map(|e| e.rec.pid).collect()
    }

    /// `seat_id` has a session running now (not stopping, not waiting for a slot).
    pub fn has_live(&self, seat_id: &str) -> bool {
        lock(&self.inner)
            .live
            .values()
            .any(|e| e.rec.seat_id.as_deref() == Some(seat_id) && !e.stopping)
    }

    /// Whether `seat_id` is in a turn now (a text was written, its result not printed yet).
    pub fn in_turn(&self, seat_id: &str) -> bool {
        self.turns.in_turn(seat_id)
    }

    /// 1a93b seat_clear: when a text was last written to the seat in this run (`None`: not
    /// since aibd started).
    pub fn last_input_at(&self, seat_id: &str) -> Option<String> {
        self.turns.last_began(seat_id)
    }

    /// c44: the seat's turn under way (when it began, when its model last put anything out).
    pub fn turn_of(&self, seat_id: &str) -> Option<crate::turns::Turn> {
        self.turns.turn_of(seat_id)
    }

    /// The write runs on its own thread: a provider that stops reading fills the pipe and blocks
    /// it. After `wait` the text is handed over but not yet taken ([`Written::late`]): the thread
    /// still writes it when the pipe drains (or drops it if the pipe closes), so the caller must
    /// not say "nothing was written" (5d33a M1 on 29e68425: a resend would be done twice).
    /// Until that thread ends every other text to that seat is [`InputError::Busy`] at once,
    /// with nothing written (no write without a limit, no lock held by a stuck write).
    fn write_input_within(
        &self,
        seat_id: &str,
        line: &[u8],
        wait: Duration,
        alone: Option<&dyn Fn()>,
        ask: Option<&crate::qa_pairs::Ask>,
    ) -> Result<Written, InputError> {
        use std::io::Write as _;
        use std::sync::atomic::Ordering::SeqCst;
        if crate::preview_swap::closed(seat_id) {
            return Err(InputError::Swapping);
        }
        if crate::perm_raise_do::shut(seat_id) {
            return Err(InputError::Shut);
        }
        let (id, pipe) = {
            let g = lock(&self.inner);
            let Some((id, e)) = g
                .live
                .iter()
                .find(|(_, e)| e.rec.seat_id.as_deref() == Some(seat_id) && !e.stopping)
            else {
                // S89-live-4: a seat whose session waits for a slot is queued, not stopped
                let queued = g
                    .queue
                    .iter()
                    .any(|q| q.rec.seat_id.as_deref() == Some(seat_id));
                return Err(if queued {
                    InputError::Queued
                } else {
                    InputError::NoSession
                });
            };
            (id.clone(), e.input.clone().ok_or(InputError::NoInput)?)
        };
        // DESIGN-seat-skills: not before the seat answered aibd's own first request (or its
        // wait ended): the answer and the turn's lines never cross
        if let Some((asked, since)) = &pipe.skills {
            asked.wait(*since);
        }
        if pipe.busy.swap(true, SeqCst) {
            return Err(InputError::Busy);
        }
        // N-workspace: a text that starts a turn carries what the seat has not seen of its
        // shared conversations (catch_up); its read marks move only once it is written
        // (not while the seat is raised for a time: its marks stay, it is told once it is back)
        let starts = !self.turns.in_turn(seat_id);
        let caught = (starts && crate::perm_raise_do::holds(seat_id).is_none())
            .then(|| self.catch_up.get())
            .flatten()
            .and_then(|c| c.unseen(seat_id).map(|u| (c.clone(), u)));
        let line = caught
            .as_ref()
            .and_then(|(_, u)| crate::catch_up::prepend(line, &u.block))
            .unwrap_or_else(|| line.to_vec());
        // 暫時提權: a seat that is back reads so at the start of its next turn
        let note = starts
            .then(|| crate::perm_raise_do::note_for(seat_id))
            .flatten();
        let line = note
            .as_deref()
            .and_then(|n| crate::catch_up::prepend(&line, n))
            .unwrap_or(line);
        // its brain's newest notes, in front of all of these; every brand's program is given this
        // line, so this is the one place (not while the seat is raised for a time, as above)
        let brief = (starts && crate::perm_raise_do::holds(seat_id).is_none())
            .then(|| lock_map(&self.briefs).get(seat_id).map(|b| b.text.clone()))
            .flatten()
            .and_then(|b| crate::catch_up::prepend(&line, &b));
        let briefed = brief.is_some();
        let line = brief.unwrap_or(line);
        // S89-live-2: a codex seat takes the same line as its turn/start, once its thread is
        // there; before that nothing is written and the text waits (seat_starting)
        let line = match pipe.codex.as_ref() {
            None => line,
            Some(c) => match c.turn_line(&line) {
                Some(l) => l,
                None => {
                    pipe.busy.store(false, SeqCst);
                    return Err(if c.thread().is_none() {
                        InputError::Starting
                    } else {
                        InputError::NoInput
                    });
                }
            },
        };
        // The turn begins before the write: a provider can answer (and its turn end be read)
        // before this thread wakes, and a began after that would leave the seat in a turn it
        // already ended. A write that fails takes it back. Looked at again in the same step: a
        // person's text may have begun one since (afb95 int8 L1).
        let fresh = !self.turns.in_turn(seat_id);
        if !self.turns.begins(seat_id, alone) {
            pipe.busy.store(false, SeqCst);
            return Err(InputError::InTurn);
        }
        // 問答 (appendix 1 L1): whose write this is goes with the write; done before it, so a
        // turn that ends before this returns finds its question, and put back if it fails
        let qa = self.qa.get().cloned();
        let qa_undo = match (&qa, ask) {
            (Some(q), Some(a)) => q.asked(seat_id, a, fresh),
            (Some(q), None) => q.other_writes(seat_id, fresh),
            (None, _) => crate::qa_pairs::Undo::Nothing,
        };
        if briefed {
            brief_sent(&self.briefs, seat_id, true);
        }
        let briefs = briefed.then(|| self.briefs.clone());
        let (qa2, qa_undo2) = (qa.clone(), qa_undo.clone());
        let done = Arc::new((Mutex::new(0u64), std::sync::Condvar::new()));
        let result: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let (p2, d2, r2) = (pipe.clone(), done.clone(), result.clone());
        let (turns, seat) = (self.turns.clone(), seat_id.to_owned());
        let spawned = std::thread::Builder::new()
            .name("aibd-seat-input".into())
            .spawn(move || {
                let ok = {
                    let mut w = p2.w.lock().unwrap_or_else(|e| e.into_inner());
                    w.write_all(&line).and_then(|()| w.flush()).is_ok()
                };
                // the read marks move once it is written and before the next text to this
                // seat can start (it waits for busy): that text does not carry the same block
                // again (5d33a catch-up N1; integ1-2cf949fe1 told_twice)
                let carried_marks_moved = ok;
                if let (true, Some((c, u))) = (carried_marks_moved, caught.as_ref()) {
                    c.seen(&seat, &u.marks);
                }
                if let (true, Some(n)) = (carried_marks_moved, &note) {
                    crate::perm_raise_do::noted(&seat, n);
                }
                if !ok {
                    turns.ended(&seat);
                    if let Some(q) = &qa2 {
                        q.undo(&qa_undo2);
                    }
                    if let Some(b) = &briefs {
                        brief_sent(b, &seat, false);
                    }
                }
                p2.busy.store(false, SeqCst);
                *r2.lock().unwrap_or_else(|e| e.into_inner()) = Some(ok);
                let (m, cv) = &*d2;
                *m.lock().unwrap_or_else(|e| e.into_inner()) += 1;
                cv.notify_all();
            });
        if spawned.is_err() {
            self.turns.ended(seat_id);
            if let Some(q) = &qa {
                q.undo(&qa_undo);
            }
            pipe.busy.store(false, SeqCst);
            return Err(InputError::Closed);
        }
        let op = crate::timers::SEAT_INPUT_WRITE_WAIT.begin(Some(Instant::now() + wait));
        let mut seen = 0u64;
        loop {
            if let Some(ok) = *result.lock().unwrap_or_else(|e| e.into_inner()) {
                return if ok {
                    Ok(Written {
                        session_id: id,
                        late: false,
                    })
                } else {
                    Err(InputError::Closed)
                };
            }
            if !op.tick_or_wake(&done.0, &done.1, &mut seen) {
                // handed over: the provider takes it when it reads again, a turn all the same
                // (began above; the marks move when the thread's write lands)
                return Ok(Written {
                    session_id: id,
                    late: true,
                });
            }
        }
    }

    /// The seats whose session waits for a slot, with its place (1 = next) (519d0 自測 r3 M3:
    /// the page said nothing about a fifth seat waiting).
    pub fn queued_seats(&self) -> Vec<(String, usize)> {
        let g = lock(&self.inner);
        g.queue
            .iter()
            .enumerate()
            .filter_map(|(i, q)| q.rec.seat_id.clone().map(|s| (s, i + 1)))
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Session> {
        let g = lock(&self.inner);
        g.live
            .get(id)
            .map(|e| e.rec.clone())
            .or_else(|| {
                let i = g.queue.iter().position(|q| q.rec.id == id)?;
                let mut rec = g.queue[i].rec.clone();
                rec.queue = Some(self.queue_view(&g, i + 1));
                Some(rec)
            })
            .or_else(|| {
                g.leaving
                    .iter()
                    .find(|(_, s)| s.id == id)
                    .map(|(_, s)| s.clone())
            })
            .or_else(|| {
                g.ended
                    .iter()
                    .find(|(_, s)| s.id == id)
                    .map(|(_, s)| s.clone())
            })
    }

    /// 043dd M2: what a pending session waits for, so a queue that does not
    /// move says why (a stop that kept its slot shows its reason).
    fn queue_view(&self, g: &Inner, position: usize) -> QueueView {
        let mut held_by: Vec<(u64, SlotHolder)> = g
            .live
            .iter()
            .map(|(id, e)| {
                (
                    e.order,
                    SlotHolder {
                        id: id.clone(),
                        state: e.rec.state,
                        reason: e.rec.stop.as_ref().and_then(|s| s.reason.clone()),
                    },
                )
            })
            .collect();
        held_by.sort_by_key(|(o, _)| *o);
        QueueView {
            position,
            slots: self.max,
            held_by: held_by.into_iter().map(|(_, h)| h).collect(),
            held_unknown: g.held_unknown,
        }
    }

    /// How many sessions may run at once (the slots; S89-live-4 says it to a queued seat).
    pub fn max_running(&self) -> usize {
        self.max
    }

    /// Running slots in use (live + reserved), for tests and metrics.
    pub fn slots_in_use(&self) -> usize {
        let g = lock(&self.inner);
        g.live.len() + g.reserved + g.held_unknown
    }

    /// The seats whose session waits for a slot (reads only memory).
    pub fn seats_queued(&self) -> Vec<String> {
        let g = lock(&self.inner);
        let all = g.queue.iter().filter_map(|q| q.rec.seat_id.clone());
        all.collect()
    }

    /// Sessions waiting for a slot, for tests and metrics.
    pub fn queued(&self) -> usize {
        lock(&self.inner).queue.len()
    }

    /// POST. Blocking (spawn, event store).
    pub fn start(self: &Arc<Self>, req: Request) -> Result<Session, ApiError> {
        self.start_for_seat(None, req)
    }

    /// POST for a seat (`POST /api/v1/seats/{id}/sessions`); the caller has
    /// checked that the seat exists (the store refuses an unknown one too).
    /// A free slot with nobody waiting ⇒ started now (`running`); otherwise
    /// queued (`pending`, ADR 0005 §5), or `session_queue_full`.
    pub fn start_for_seat(
        self: &Arc<Self>,
        seat_id: Option<String>,
        req: Request,
    ) -> Result<Session, ApiError> {
        self.start_gated(seat_id, req, None)
    }

    /// POST after the M1 gate: `asked` is `argv[0]` as the request gave it
    /// (before [`admit`] resolved it), kept so the gate runs again if the
    /// session has to wait (043dd M2-1).
    pub fn start_gated(
        self: &Arc<Self>,
        seat_id: Option<String>,
        req: Request,
        asked: Option<String>,
    ) -> Result<Session, ApiError> {
        if let Some(s) = &seat_id {
            // its person stopped it while aibd was moving it to another account
            if crate::account_relay::stopped_while_moving(s) {
                return Err(ApiError::new(
                    ErrorCode::SpawnFailed,
                    "its person stopped this seat; it was not started",
                ));
            }
            crate::account_relay::seat_starts(s);
        }
        let id = new_id("s_").map_err(|_| ApiError::new(ErrorCode::Internal, "internal error"))?;
        {
            let mut g = lock(&self.inner);
            if g.shutting {
                return Err(ApiError::new(
                    ErrorCode::ShuttingDown,
                    "aibd is shutting down",
                ));
            }
            if let Some(e) = g.seat_refused(seat_id.as_ref()) {
                return Err(e);
            }
            if !self.launch_allowed() {
                // not queued: a hot machine is not a full one (R1 PR 3)
                return Err(ApiError::new(
                    ErrorCode::ThermalNogo,
                    "the machine is too hot to start a session; try again later, or switch the perf-thermal plugin off",
                ));
            }
            // FIFO: a new POST never overtakes one that is already waiting
            if !g.queue.is_empty() || g.live.len() + g.reserved + g.held_unknown >= self.max {
                if g.queue.len() >= MAX_QUEUE {
                    return Err(ApiError::new(
                        ErrorCode::SessionQueueFull,
                        format!("{} sessions running and {MAX_QUEUE} waiting", self.max),
                    ));
                }
                let rec = self.enqueue(&mut g, id, seat_id, req, asked);
                // 043dd L2: a free slot with a queue (its dequeue thread could
                // not start) must not wait for the next slot change
                self.kick(&mut g);
                return Ok(rec);
            }
            g.reserved += 1; // H3: the slot is ours before anything starts
            if let Some(sid) = &seat_id {
                g.starting.push(sid.clone());
            }
        }
        let cwd = req.cwd.unwrap_or_else(|| self.default_cwd.clone());
        let timeout = req.timeout;
        let spec = Spec {
            id,
            argv: req.argv,
            cwd,
            env: req.env,
            pass: self.pass_names_without(&req.withhold),
            input: req.input, // S89-live-9: a stdin pipe only for a seat's provider
        };
        self.launch(spec, seat_id, None, timeout)
    }

    /// Put a session in the queue (the caller holds the lock and checked the bound).
    fn enqueue(
        &self,
        g: &mut Inner,
        id: String,
        seat_id: Option<String>,
        req: Request,
        asked: Option<String>,
    ) -> Session {
        let order = g.next_order;
        g.next_order += 1;
        let cwd = req.cwd.unwrap_or_else(|| self.default_cwd.clone());
        let rec = Session {
            id: id.clone(),
            seat_id,
            argv: req.argv,
            cwd: cwd.to_string_lossy().into_owned(),
            pid: 0,
            started_at: now_rfc3339(),
            state: "pending",
            exit_code: None,
            signal: None,
            ended_at: None,
            ended_by: None,
            holds_slot: false,
            stop: None,
            why: None,
            queue: None,
        };
        let position = g.queue.len() + 1;
        self.write(
            &rec,
            1,
            "session.queued",
            serde_json::json!({
                "id": id,
                "position": position,
                "argv0": Path::new(&rec.argv[0]).file_name().map(|n| n.to_string_lossy().into_owned()),
                "argc": rec.argv.len(),
            }),
        );
        tracing::info!(session = %id, position, "session queued");
        g.queue.push_back(Queued {
            rec: rec.clone(),
            asked,
            cwd,
            env: req.env,
            withhold: req.withhold,
            input: req.input,
            timeout: req.timeout,
            seq: 2,
            order,
        });
        rec
    }

    /// Start a session whose slot is already reserved: a POST with a free
    /// slot (`queued` = `None`), or the head of the queue (its order and next
    /// event sequence).
    fn launch(
        self: &Arc<Self>,
        spec: Spec,
        seat_id: Option<String>,
        queued: Option<(u64, i64)>,
        timeout: Option<Duration>,
    ) -> Result<Session, ApiError> {
        let id = spec.id.clone();
        // a seat that starts again starts with none of its grants (grants.rs, f163c L1)
        if let Some(seat) = seat_id.as_deref() {
            crate::grants::seat_ended(seat);
        }
        // grok and copilot speak one program per turn (crate::turn_wire): every turn's program
        // goes through aibd's own spawn and lineage (ebab8 q_cd554b24 condition 2); a prompt
        // file in `<data dir>/turn-prompts`, owner only, beside the seats' default folder rather
        // than in it (a seat started there does not see other seats' cards)
        let first = spec.argv.first().map(String::as_str).unwrap_or_default();
        let data_dir = self
            .default_cwd
            .parent()
            .unwrap_or(&self.default_cwd)
            .to_path_buf();
        let is_agy_work =
            crate::agy_wire::is_agy(first) && aib_seatopen::is_agy_work_argv(&spec.argv);
        let is_grok_work =
            crate::grok_wire::is_grok(first) && aib_seatopen::is_grok_work_argv(&spec.argv);
        let is_copilot_work = crate::copilot_wire::is_copilot(first)
            && aib_seatopen::is_copilot_work_argv(&spec.argv);
        let wired = is_agy_work
            || crate::grok_wire::is_grok(first)
            || crate::copilot_wire::is_copilot(first)
            || crate::agy_wire::is_agy(first);
        let res = if is_agy_work {
            let persona = seat_id.as_deref().and_then(|s| self.take_persona(s));
            crate::agy_work::spawn(
                &spec,
                persona,
                seat_id.as_deref(),
                &data_dir,
                self.lineage.clone(),
                self.spawn,
            )
        } else {
            // each turn checked again before it starts (3e53b REVIEW-grok M1)
            let brand = if crate::grok_wire::is_grok(first) {
                Some((
                    crate::grok_wire::brand(),
                    grok_turn_check as fn(&Spec) -> Result<(), String>,
                ))
            } else if crate::copilot_wire::is_copilot(first) {
                Some((
                    crate::copilot_wire::brand(),
                    copilot_turn_check as fn(&Spec) -> Result<(), String>,
                ))
            } else if crate::agy_wire::is_agy(first) {
                Some((
                    crate::agy_wire::brand(),
                    agy_turn_check as fn(&Spec) -> Result<(), String>,
                ))
            } else {
                None
            };
            match brand {
                Some((brand, check)) => {
                    let persona = seat_id.as_deref().and_then(|s| self.take_persona(s));
                    let turns = crate::turn_wire::Turns {
                        spawn: self.spawn,
                        lineage: self.lineage.clone(),
                        prompt_dir: data_dir.join("turn-prompts"),
                        check,
                        // the copilot seat's own home goes with the seat
                        own_dir: spec
                            .env
                            .iter()
                            .find(|(k, _)| k == "COPILOT_HOME")
                            .map(|(_, v)| std::path::PathBuf::from(v))
                            .filter(|h| h.starts_with(copilot_homes(&self.default_cwd)))
                            // and so does the agy seat's empty folder
                            .or_else(|| {
                                (crate::agy_wire::is_agy(first)
                                    && crate::agy_folder::is_ours(&spec.cwd))
                                .then(|| spec.cwd.clone())
                            }),
                        limit: crate::turn_wire::TURN_LIMIT,
                    };
                    let work = if is_grok_work {
                        let seat_key = seat_id.as_deref().unwrap_or(&spec.id);
                        let state_dir = data_dir.join("grok-accounts").join(seat_key);
                        let tmp_dir = state_dir.join("tmp");
                        let _ = crate::platform::create_private_dir(&state_dir);
                        let _ = crate::platform::create_private_dir(&tmp_dir);
                        let auth_path = state_dir.join("auth.json");
                        let grok_login_home = spec
                            .env
                            .iter()
                            .find(|(k, _)| k == crate::account_relay::AGY_HOME_ENV)
                            .map(|(_, v)| std::path::PathBuf::from(v))
                            .filter(|p| !p.as_os_str().is_empty())
                            .or_else(crate::workspace::seat_login_home);
                        if let Some(h) = grok_login_home {
                            let src = h.join(".grok").join("auth.json");
                            if src.is_file() {
                                if let Ok(b) = std::fs::read(&src) {
                                    let _ = std::fs::write(&auth_path, b);
                                }
                            }
                        }
                        let tunnel = std::thread::spawn(|| {
                            let rt = tokio::runtime::Builder::new_multi_thread()
                                .worker_threads(1)
                                .enable_all()
                                .build()
                                .map_err(|e| e.to_string())?;
                            let t = rt
                                .block_on(crate::grok_tunnel::start_tunnel())
                                .map_err(|e| e.to_string())?;
                            Ok::<_, String>((t, rt))
                        })
                        .join()
                        .ok()
                        .and_then(Result::ok);
                        tunnel.map(|(t, rt)| {
                            let port = t.port;
                            (
                                crate::turn_wire::TurnWork::Grok {
                                    state_dir,
                                    auth_path,
                                    tmp_dir,
                                    tunnel_port: port,
                                    macos: macos_ver(),
                                },
                                t,
                                rt,
                            )
                        })
                    } else if is_copilot_work {
                        let seat_key = seat_id.as_deref().unwrap_or(&spec.id);
                        let copilot_home = spec
                            .env
                            .iter()
                            .find(|(k, _)| k == "COPILOT_HOME")
                            .map(|(_, v)| std::path::PathBuf::from(v))
                            .unwrap_or_else(|| data_dir.join("copilot-accounts").join(seat_key));
                        let tmp_dir = copilot_home.join("tmp");
                        let _ = crate::platform::create_private_dir(&copilot_home);
                        let _ = crate::platform::create_private_dir(&tmp_dir);
                        let tunnel = std::thread::spawn(|| {
                            let rt = tokio::runtime::Builder::new_multi_thread()
                                .worker_threads(1)
                                .enable_all()
                                .build()
                                .map_err(|e| e.to_string())?;
                            let t = rt
                                .block_on(crate::copilot_tunnel::start_tunnel())
                                .map_err(|e| e.to_string())?;
                            Ok::<_, String>((t, rt))
                        })
                        .join()
                        .ok()
                        .and_then(Result::ok);
                        tunnel.map(|(t, rt)| {
                            let port = t.port;
                            (
                                crate::turn_wire::TurnWork::Copilot {
                                    copilot_home,
                                    tmp_dir,
                                    tunnel_port: port,
                                    macos: macos_ver(),
                                },
                                t,
                                rt,
                            )
                        })
                    } else {
                        None
                    };
                    crate::turn_wire::spawn_with_work(&spec, persona, turns, brand, work)
                }
                None => (self.spawn)(&spec, self.lineage.clone()),
            }
        };
        let mut g = lock(&self.inner);
        g.reserved -= 1;
        g.started(seat_id.as_ref());
        g.left(&id);
        self.cv.notify_all();
        let mut run = match res {
            Ok(r) => r,
            Err(f) => {
                if f.left_running.is_some() {
                    // started but neither under control nor confirmed gone:
                    // the slot stays taken (never "not started")
                    g.held_unknown += 1;
                    if let Some(sid) = &seat_id {
                        g.held.push(sid.clone());
                    }
                } else {
                    // the slot is free again: the next waiting one may start
                    self.kick(&mut g);
                }
                if let Some(sid) = &seat_id {
                    crate::reply_back::failed(sid, &format!("這一席起不來:{}", f.tag));
                    // FLOW 5.2.1: a reading seat that did not start is 停了
                    crate::dev_flow_summary::failed(sid, "start_failed");
                    // FLOW 乙段 2.5: a council's seat with no hands that did not start
                    crate::dev_flow_council::failed(sid, "start_failed");
                }
                let mut payload = serde_json::json!({"id": id, "tag": f.tag});
                if let Some(pid) = f.left_running {
                    payload["left_running"] = pid.into();
                    tracing::warn!(session = %id, pid, tag = %f.tag, "start failed, a process may be left running");
                }
                if let Some((order, seq)) = queued {
                    // nobody waits for this answer: the session itself ends
                    // `failed`, on its row and in the recent list
                    let rec = Session {
                        id: id.clone(),
                        seat_id,
                        argv: spec.argv.clone(),
                        cwd: spec.cwd.to_string_lossy().into_owned(),
                        pid: 0,
                        started_at: now_rfc3339(),
                        state: "failed",
                        exit_code: None,
                        signal: None,
                        ended_at: Some(now_rfc3339()),
                        ended_by: Some("spawn_failed"),
                        holds_slot: f.left_running.is_some(),
                        stop: None,
                        why: None,
                        queue: None,
                    };
                    self.write(&rec, seq, "session.spawn_failed", payload);
                    g.ended.push_front((order, rec));
                    g.ended.truncate(KEEP_ENDED);
                } else if f.left_running.is_some() {
                    self.append(&id, 1, "session.spawn_failed", payload);
                }
                return Err(ApiError::new(
                    ErrorCode::SpawnFailed,
                    match f.left_running {
                        Some(pid) => format!(
                            "could not start: {} (a process may be left running: pid {pid})",
                            f.tag
                        ),
                        None => format!("could not start: {}", f.tag),
                    },
                ));
            }
        };
        let (order, seq) = match queued {
            Some(q) => q,
            None => {
                let o = g.next_order;
                g.next_order += 1;
                (o, 1)
            }
        };
        let rec = Session {
            id: id.clone(),
            seat_id,
            argv: spec.argv.clone(),
            cwd: spec.cwd.to_string_lossy().into_owned(),
            pid: run.pid(),
            started_at: now_rfc3339(),
            state: "running",
            exit_code: None,
            signal: None,
            ended_at: None,
            ended_by: None,
            holds_slot: true,
            stop: None,
            why: None,
            queue: None,
        };
        let exit_wait = run.exit_wait();
        let output = run.take_output();
        // S89-live-2: a codex seat is spoken to in its protocol; its three opening lines go
        // first, before anything else can be written (the pipe is not in `live` yet)
        let codex = crate::codex_wire::is_codex(&spec.argv[0])
            .then(|| Arc::new(crate::codex_wire::Codex::default()));
        let opening = codex.as_ref().map(|_| {
            let persona = rec.seat_id.as_deref().and_then(|s| self.take_persona(s));
            crate::codex_wire::opening(&rec.cwd, persona.as_deref())
        });
        // DESIGN-seat-skills: a claude seat in stream-json is asked its skills first, before
        // any text (the pipe is not in `live` yet); its answer is read by session_output
        let ask_skills = crate::seat_skills::asks(&spec.argv);
        let input = run.take_input().map(|mut w| {
            if let Some(o) = &opening {
                if let Err(e) = w.write_all(o).and_then(|()| w.flush()) {
                    tracing::warn!(session = %id, error = %e, "codex opening not written");
                }
            }
            let skills = ask_skills
                .then(|| {
                    let l = crate::seat_skills::request_line();
                    w.write_all(&l).and_then(|()| w.flush()).ok()?;
                    // r46 afb95 M1: the account the seat is opened on, kept with the ask
                    let by = rec
                        .seat_id
                        .as_deref()
                        .and_then(crate::account_relay::seat_account_id);
                    Some((crate::seat_skills::begin(&id, by), Instant::now()))
                })
                .flatten();
            Arc::new(InputPipe {
                w: Mutex::new(w),
                busy: std::sync::atomic::AtomicBool::new(false),
                codex: codex.clone(),
                skills,
            })
        });
        let shutting = g.shutting;
        let old = g.live.len();
        g.live.insert(
            id.clone(),
            Entry {
                rec: rec.clone(),
                run: Arc::new(Mutex::new(run)),
                input,
                stopping: shutting,
                seq,
                order,
                rescanning: false,
            },
        );
        self.running_changed(old, &g);
        self.event(
            &mut g,
            &id,
            "session.started",
            serde_json::json!({
                "id": id,
                "pid": rec.pid,
                "argv0": Path::new(&spec.argv[0]).file_name().map(|n| n.to_string_lossy().into_owned()),
                "argc": spec.argv.len(),
            }),
        );
        tracing::info!(session = %id, pid = rec.pid, "session started");
        if let (Some(a), Some(seat)) = (self.alive.get(), rec.seat_id.as_deref()) {
            a.on_start(seat, live_seats_of(&g));
        }
        // never blocks (an unbounded channel): fine with the sessions lock held
        if let (Some(tx), Some(seat)) = (self.started.get(), rec.seat_id.as_deref()) {
            let _ = tx.send(seat.to_owned());
        }
        crate::usage::board().bind(&id, rec.seat_id.as_deref());
        // DESIGN-ai-rooms: a session that starts clears the seat's `exited`
        if let Some(seat) = rec.seat_id.as_deref() {
            crate::rooms::board().started(seat, crate::rooms::now_unix());
        }
        if let Some(out) = output {
            // after `session.started`, so the first line comes after it on
            // the global cursor; the readers never take `inner`
            let pipe = g.live.get(&id).and_then(|e| e.input.clone());
            // a codex seat's answer and turn's end, said again as the page draws them
            // (crate::codex_wire::Shown; ebab8 11-29 04:53)
            let more = pipe.as_ref().is_some_and(|p| p.codex.is_some()).then(|| {
                let shown = crate::codex_wire::Shown::default();
                Box::new(move |line: &[u8], cut: bool| shown.lines(line, cut))
                    as crate::session_output::More
            });
            // a claude seat with something taken away: its program's own list is read back
            let more = more.or_else(|| {
                let watch = crate::perm_less::Watch::of(&spec.argv)?;
                let (me, sid) = (Arc::downgrade(self), id.clone());
                Some(crate::perm_less::watching(watch, move |over| {
                    Self::stop_over(&me, &sid, over);
                }))
            });
            let on_stdout = rec.seat_id.clone().map(|seat| {
                // a new session is not in a turn; its result lines end its turns
                self.turns.ended(&seat);
                let (turns, tx) = (self.turns.clone(), self.started.get().cloned());
                let wake = move |tx: &Option<tokio::sync::mpsc::UnboundedSender<String>>| {
                    if let Some(tx) = tx {
                        let _ = tx.send(seat.clone());
                    }
                };
                let seat = rec.seat_id.clone().unwrap_or_default();
                let codex = pipe.as_ref().and_then(|p| p.codex.clone());
                // FLOW 3.3.4: what its turns take; a turn still on when its output ends is over
                let usage = crate::dev_flow_usage::listen(self.store.clone(), &id, &seat);
                let qa = self.qa.get().cloned();
                let briefs = self.briefs.clone();
                Box::new(move |line: &[u8], cut: bool| match &codex {
                    None => {
                        // c44: Claude prints an init line of its own at each turn's start;
                        // only the model's lines are its output
                        if crate::turns::claude_speaks(line, cut) {
                            turns.output(&seat, &now_rfc3339());
                        }
                        // W1 condition 6: a work seat's file changes and commands
                        crate::work_audit::heard(&seat, line, cut);
                        // FLOW 5.2.1: a reading seat's words, kept for its turn's end
                        crate::dev_flow_summary::heard(&seat, line, cut);
                        // FLOW 乙段 2.5: a council's seat with no hands answers in its turn
                        crate::dev_flow_council::heard(&seat, line, cut);
                        // before the turn is over: when it began is still known
                        usage.line(line, cut, || turns.turn_of(&seat).map(|t| t.started_at));
                        // 問答: the seat's words, and its turn's answer to the open question
                        if let Some(q) = &qa {
                            q.heard(&seat, line, cut);
                        }
                        if crate::turns::ends_turn(line, cut) {
                            if let Some(q) = &qa {
                                q.turn_ended(&seat, Some(line), cut);
                            }
                            // G13: the answer goes back to the conversation that called it
                            if !cut {
                                crate::reply_back::heard(&seat, line);
                            }
                            crate::dev_flow_summary::turn_ended(&seat, line, cut);
                            crate::dev_flow_council::turn_ended(&seat, line, cut);
                            brief_heard(&briefs, &seat, crate::turns::failed(line, cut));
                            if turns.ended(&seat) {
                                wake(&tx);
                            }
                        }
                    }
                    Some(c) => {
                        // c44: codex prints lines of its own after a turn/start; only the
                        // model's items are its output
                        if crate::turns::codex_speaks(line, cut) {
                            turns.output(&seat, &now_rfc3339());
                        }
                        // 2.1.5: the commands it runs, as a claude seat's above
                        crate::work_audit::heard_codex(&seat, line, cut);
                        let h = c.heard(line, cut);
                        // 問答: codex's answer is its turn's last agentMessage
                        if let Some(q) = &qa {
                            q.heard(&seat, line, cut);
                            if h.turn_ended {
                                q.turn_ended(&seat, None, false);
                            }
                        }
                        if let (Some(r), Some(p)) = (&h.reply, &pipe) {
                            // codex asked aibd something: answered "no" at once
                            let mut w = p.w.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = w.write_all(r).and_then(|()| w.flush());
                        }
                        if h.turn_ended {
                            brief_heard(&briefs, &seat, h.turn_failed);
                        }
                        // the thread is there: what waited for it is written now
                        if h.thread_started || (h.turn_ended && turns.ended(&seat)) {
                            wake(&tx);
                        }
                    }
                }) as crate::session_output::OnLine
            });
            crate::session_output::start_with(self.store.clone(), &id, out, on_stdout, more, wired);
        }
        if shutting {
            // H3: shutdown began while this spawn ran; it must not escape the
            // sweep, so this request stops it before answering
            let run = g.live.get(&id).map(|e| e.run.clone());
            drop(g);
            if let Some(run) = run {
                let stop = run
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .stop(SHORT_GRACE);
                self.finish(&id, stop, "shutdown");
            }
            return Err(ApiError::new(
                ErrorCode::ShuttingDown,
                "aibd is shutting down",
            ));
        }
        drop(g);
        let me = self.clone();
        let wid = id.clone();
        let spawned = std::thread::Builder::new()
            .name("aibd-session-exit".into())
            .spawn(move || me.watch_root(&wid, exit_wait));
        // S79-p11b: its own deadline thread; no thread = no limit would hold ⇒ stop now
        let spawned = spawned.and_then(|_| match timeout {
            None => Ok(()),
            Some(t) => {
                let me = self.clone();
                let tid = id.clone();
                std::thread::Builder::new()
                    .name("aibd-session-timeout".into())
                    .spawn(move || me.watch_timeout(&tid, t))
                    .map(|_| ())
            }
        });
        if spawned.is_err() {
            // no watcher = nobody would stop it after the root exits: stop now
            if let Some(run) = self.take_for_stop(&id) {
                let stop = run
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .stop(SHORT_GRACE);
                self.finish(&id, stop, "api");
            }
            return Err(ApiError::new(ErrorCode::Internal, "internal error"));
        }
        Ok(rec)
    }

    /// The program of session `id` said it has tools the seat was not given: stopped, on a thread
    /// of its own (the caller reads its output), and written down.
    fn stop_over(me: &std::sync::Weak<Self>, id: &str, over: Vec<String>) {
        let Some(me) = me.upgrade() else {
            return;
        };
        tracing::error!(session = %id, tools = ?over, "a seat's program has tools it was not given: stopping it");
        let id = id.to_owned();
        let spawned = std::thread::Builder::new()
            .name("aibd-session-over".into())
            .spawn(move || {
                let stopped = me.stop(&id, SHORT_GRACE).is_ok_and(|r| !r.holds_slot);
                if let Ok(ev) = new_id("ev_") {
                    let _ = me.store.append(vec![NewEvent {
                        event_id: ev.clone(),
                        aggregate_type: "seat_perm".into(),
                        aggregate_id: ev,
                        sequence: 1,
                        event_type: "seat.perm.tools_over".into(),
                        correlation_id: None,
                        occurred_at: now_rfc3339(),
                        payload: serde_json::json!({"session_id": id, "tools": over, "stopped": stopped}),
                    }]);
                }
            });
        if spawned.is_err() {
            tracing::error!("could not start the thread that stops a seat");
        }
    }

    /// A slot may have come back: start waiting sessions on their own thread
    /// (the caller holds the lock). Nothing to do with an empty queue.
    fn kick(&self, g: &mut Inner) {
        // 043dd L1: one dequeue thread at a time; a running one re-reads the
        // queue and the free slots after every start, so it sees this change
        if g.queue.is_empty() || g.shutting || g.dequeuing {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("aibd-session-dequeue".into())
            .spawn(move || me.dequeue());
        match spawned {
            Ok(_) => g.dequeuing = true,
            // the next slot change or POST kicks again
            Err(_) => tracing::warn!("could not start the dequeue thread"),
        }
    }

    /// Start waiting sessions, oldest first, while slots are free. Each slot
    /// is reserved under the lock before its spawn (H3, as a POST).
    fn dequeue(self: &Arc<Self>) {
        let _guard = DequeueGuard(&self.inner);
        loop {
            let q = {
                let mut g = lock(&self.inner);
                if g.shutting
                    || g.live.len() + g.reserved + g.held_unknown >= self.max
                    || !self.launch_allowed()
                {
                    g.dequeuing = false; // under the lock that checked: a kick after this starts a new one
                    return;
                }
                let Some(q) = g.queue.pop_front() else {
                    g.dequeuing = false;
                    return;
                };
                g.reserved += 1;
                if let Some(sid) = &q.rec.seat_id {
                    g.starting.push(sid.clone());
                }
                g.leaving.push((q.order, q.rec.clone()));
                q
            };
            let argv = match self.regate(&q) {
                Ok(argv) => argv,
                Err(code) => {
                    self.refuse_queued(q, code.as_str());
                    continue;
                }
            };
            // L2 (f163c REVIEW-l2-c2f0b-f163c-b029c9cc L1): a program aibd placed is checked
            // again now, after the wait, and its checked handle is held until it has started
            let held = match self.placed_now(argv.first().map(String::as_str)) {
                Ok(h) => h,
                Err(code) => {
                    self.refuse_queued(q, code);
                    continue;
                }
            };
            let spec = Spec {
                id: q.rec.id.clone(),
                argv,
                cwd: q.cwd,
                env: self.env_at_start(q.rec.seat_id.as_deref(), q.env),
                pass: self.pass_names_without(&q.withhold),
                input: q.input,
            };
            // errors are recorded on the session itself (`failed`)
            let _ = self.launch(
                spec,
                q.rec.seat_id.clone(),
                Some((q.order, q.seq)),
                q.timeout,
            );
            drop(held);
        }
    }

    /// 043dd M2-1 (ADR 0003: every spawn resolves the real path again): the
    /// M1 gate once more on what the request asked for, now that the session
    /// leaves the queue. The argv to start (with `argv[0]` resolved again), or
    /// the refusal's code (audited as at the POST).
    /// A program aibd placed (`<data>/providers/…`, data = the sessions folder's parent, as
    /// `registry::data_of`) checked against the measured table again; the checked handle back.
    /// Refused ⇒ the queued session fails with the check's own word (3e53b r11).
    /// Runs on the dequeue thread (a plain thread, not a runtime worker): hashing a large
    /// program holds up only the queue, which waits for this one anyway (3e53b r7 N1).
    fn placed_now(&self, argv0: Option<&str>) -> Result<Option<std::fs::File>, &'static str> {
        let Some(argv0) = argv0 else {
            return Ok(None);
        };
        // no data folder to look in: refused, never started unchecked (3e53b r7 N2)
        let Some(data) = self.default_cwd.parent() else {
            return Err(ErrorCode::ProgramNotAllowed.as_str());
        };
        crate::provider_fetch::maker::placed_for_seat(data, std::path::Path::new(argv0))
    }

    fn regate(&self, q: &Queued) -> Result<Vec<String>, ErrorCode> {
        let policy = self
            .policy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let (Some(p), Some(asked)) = (policy, q.asked.as_ref()) else {
            return Ok(q.rec.argv.clone());
        };
        let mut argv = q.rec.argv.clone();
        argv[0] = asked.clone();
        let env = regate_env(
            &q.env,
            q.rec.seat_id.as_deref(),
            crate::account_relay::is_seat_env,
        );
        let req = Request {
            argv,
            cwd: None,
            env,
            timeout: None,
            withhold: Vec::new(),
            input: false,
        };
        match admit(req, &p) {
            Ok(r) => Ok(r.argv),
            Err(r) => {
                self.record_rejection(Instant::now(), TOKEN_ID_STARTUP, r.error.0, &r.program);
                Err(r.error.0)
            }
        }
    }

    /// A queued session the gate refused at dequeue: it ends `failed`
    /// (`ended_by: policy_refused`), its reserved slot is given back, and the
    /// next one may start.
    fn refuse_queued(&self, q: Queued, code: &'static str) {
        let mut g = lock(&self.inner);
        g.reserved -= 1;
        g.started(q.rec.seat_id.as_ref());
        g.left(&q.rec.id);
        self.cv.notify_all();
        let mut rec = q.rec;
        rec.state = "failed";
        rec.ended_at = Some(now_rfc3339());
        rec.ended_by = Some("policy_refused");
        let id = rec.id.clone();
        tracing::warn!(session = %id, code, "queued session refused by the M1 gate at start");
        if let Some(seat) = rec.seat_id.as_deref() {
            crate::reply_back::failed(
                seat,
                &format!(
                    "這一席起不來:{code}{}",
                    crate::provider_fetch::maker::what_to_do(code)
                ),
            );
            crate::dev_flow_summary::failed(seat, "policy_refused");
            crate::dev_flow_council::failed(seat, "policy_refused");
        }
        self.write(
            &rec,
            q.seq,
            "session.spawn_failed",
            serde_json::json!({"id": id, "tag": "policy_refused", "code": code}),
        );
        g.ended.push_front((q.order, rec));
        g.ended.truncate(KEEP_ENDED);
    }

    /// Mark a live session as being stopped; `None` if it is not live or a
    /// stop is already running.
    fn take_for_stop(&self, id: &str) -> Option<Arc<Mutex<Box<dyn Running>>>> {
        let mut g = lock(&self.inner);
        let e = g.live.get_mut(id)?;
        if e.stopping {
            return None;
        }
        e.stopping = true;
        Some(e.run.clone())
    }

    /// Root-exit watcher: woken by the exit, not by polling (the timeout is
    /// only a bound on one wait).
    fn watch_root(&self, id: &str, w: Arc<dyn crate::platform::session::ExitWait>) {
        loop {
            if w.wait(Duration::from_secs(3600)).is_some() {
                break;
            }
            if !lock(&self.inner).live.contains_key(id) {
                return;
            }
        }
        // contract §1: the root exited by itself ⇒ one stop of what it left
        if let Some(run) = self.take_for_stop(id) {
            let stop = run
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .stop(SHORT_GRACE);
            self.finish(id, stop, "root_exit");
        }
    }

    /// S79-p11b deadline watcher: one wake-up at the deadline or on a state change (the
    /// shared condvar), never a polling timer. Still `running` and nobody stopping it at
    /// the deadline ⇒ the DELETE stop (default grace), recorded with `ended_by` `timeout`.
    /// A run that ended, or one already being stopped, is left alone.
    fn watch_timeout(&self, id: &str, t: Duration) {
        let end = Instant::now() + t;
        let mut g = lock(&self.inner);
        loop {
            match g.live.get(id) {
                Some(e) if e.rec.state == "running" && !e.stopping => {}
                _ => return,
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            g = wait_timeout(&self.cv, g, left);
        }
        drop(g);
        if let Some(run) = self.take_for_stop(id) {
            let stop = run
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .stop(DEFAULT_GRACE);
            tracing::info!(session = %id, timeout_s = t.as_secs(), "session timed out");
            self.finish(id, stop, "timeout");
        }
    }

    /// Record a stop's result (H2) and give the slot back only when no
    /// recorded process is known to still run.
    fn finish(&self, id: &str, stop: Stop, by: &'static str) -> Option<Session> {
        let mut g = lock(&self.inner);
        let e = g.live.get_mut(id)?;
        let exit = e
            .run
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .try_exit()
            .ok()
            .flatten();
        if let Some(x) = &exit {
            e.rec.exit_code = x.code();
            e.rec.signal = x.signal().map(str::to_owned);
        }
        e.rec.state = if !stop.confirmed() {
            "stop_unconfirmed"
        } else if by == "root_exit" {
            "exited"
        } else if by == "timeout" {
            "timeout"
        } else {
            "killed"
        };
        e.rec.ended_at = Some(now_rfc3339());
        e.rec.ended_by = Some(by);
        e.rec.stop = Some(StopView::of(&stop));
        e.rec.holds_slot = !stop.releases_slot();
        let heard = crate::session_output::take_why(id);
        let failed = e.rec.exit_code != Some(0) || e.rec.signal.is_some();
        e.rec.why = heard.filter(|_| by == "root_exit" && failed);
        e.stopping = false;
        let rec = e.rec.clone();
        if let Some(ended_seat) = rec.seat_id.as_deref() {
            crate::grants::seat_ended(ended_seat);
            // DESIGN-keychain-once L2: a key no running seat uses is wiped
            crate::account_relay::key_seat_ended(ended_seat);
            // DESIGN-model-live N1: a set_model still out for a stopped seat is dropped
            crate::model_live::seat_ended(ended_seat);
        }
        if stop.confirmed() {
            crate::dev_flow_usage::session_gone(id, rec.ended_at.as_deref().unwrap_or_default());
        }
        // the same `why` in both ends a root exit can have (exited, or stop_unconfirmed when
        // the tree could not be shown gone: macOS's coalition)
        let why = rec.why;
        let (kind, payload) = match rec.state {
            "exited" => (
                "session.exited",
                serde_json::json!({"id": id, "exit_code": rec.exit_code, "signal": rec.signal,
                    "stop_status": stop.status.as_str(), "survivors": stop.survivors,
                    "why": why}),
            ),
            "killed" | "timeout" => (
                if rec.state == "timeout" {
                    "session.timeout"
                } else {
                    "session.killed"
                },
                serde_json::json!({"id": id, "ended_by": by, "stop_status": stop.status.as_str(),
                    "reason": stop.status.reason(), "survivors": stop.survivors,
                    "tree_size": stop.tree_size, "candidates": stop.candidates}),
            ),
            _ => (
                "session.stop_unconfirmed",
                serde_json::json!({"id": id, "ended_by": by, "exit_code": rec.exit_code,
                    "signal": rec.signal, "stop_status": stop.status.as_str(),
                    "reason": stop.status.reason(), "survivors": stop.survivors,
                    "tree_size": stop.tree_size, "blind_spots": stop.blind_spots,
                    "candidates": stop.candidates, "why": why}),
            ),
        };
        self.event(&mut g, id, kind, payload);
        // G13: a turn from a conversation that this end left unanswered says so there
        if let Some(seat) = rec.seat_id.as_deref() {
            crate::reply_back::failed(
                seat,
                &crate::reply_back::ended_why(rec.state, rec.exit_code),
            );
            crate::dev_flow_summary::failed(seat, "session_ended");
            crate::dev_flow_council::failed(seat, "session_ended");
            // 問答: a stop someone asked for ends an unanswered question; any other end keeps it
            if let Some(q) = self.qa.get() {
                q.session_ended(seat, by);
            }
        }
        let back = self
            .rejoined
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .remove(id);
        if let (Some(at), Some(seat)) = (back, rec.seat_id.as_deref()) {
            if rejoin_failed(by, rec.exit_code, rec.signal.as_deref(), at.elapsed()) {
                tracing::warn!(session = %id, seat, exit_code = ?rec.exit_code, "rejoin failed");
                self.event(
                    &mut g,
                    id,
                    "seat.rejoin_failed",
                    serde_json::json!({"seat_id": seat, "session_id": id,
                        "exit_code": rec.exit_code, "signal": rec.signal}),
                );
            }
        }
        // S89-talk-1: a stopped seat's token stops working (unless another of its sessions
        // still runs: a token belongs to the seat, not to one run)
        if let Some(seat) = rec.seat_id.as_deref() {
            let still = g.live.iter().any(|(k, e)| {
                k.as_str() != id
                    && e.rec.state == "running"
                    && e.rec.seat_id.as_deref() == Some(seat)
            });
            // DESIGN-ai-rooms r1: ended on its own with a code other than 0, or a signal
            let bad = rec.state == "exited" && (rec.exit_code != Some(0) || rec.signal.is_some());
            crate::rooms::board().ended(seat, still, bad, crate::rooms::now_unix());
            if !still {
                crate::seat_token::tokens().revoke(seat);
                crate::seat_now::board().forget(seat);
                // 乙段 3.4 其餘 (aeb5c L1): a stopped seat's queue place goes (off this lock)
                crate::dev_flow_queue::seat_stopped(seat);
                // B3 slice 4 (3e53b 21:41): a closed seat's host runs stop with it
                crate::host_exec::stop_seat(seat);
            }
        }
        if let (Some(a), Some(seat)) = (self.alive.get(), rec.seat_id.as_deref()) {
            let others: Vec<String> = g
                .live
                .iter()
                .filter(|(k, e)| k.as_str() != id && e.rec.state == "running")
                .filter_map(|(_, e)| e.rec.seat_id.clone())
                .collect();
            a.on_end(seat, crate::alive::end_kind(by, rec.exit_code), others);
        }
        tracing::info!(session = %id, state = rec.state, ended_by = by,
            stop = stop.status.as_str(), survivors = stop.survivors.len(),
            candidates = stop.candidates.count, orphan_extra = stop.candidates.orphan_extra,
            unreadable = ?stop.candidates.unreadable,
            other_coalition = ?stop.candidates.other_coalition,
            // which pids each signal went to (18992 12-08: the swap incident
            // could only be inferred, the targets were never written down)
            signals = ?stop.signals, "session stop");
        if stop.releases_slot() {
            let old = g.live.len();
            if let Some(e) = g.live.remove(id) {
                g.ended.push_front((e.order, e.rec));
                g.ended.truncate(KEEP_ENDED);
            }
            self.running_changed(old, &g);
            self.kick(&mut g);
        } else if worth_rescanning(&stop) && !g.shutting {
            // nothing known alive, but the stop could not look everywhere
            // (candidates_unreadable): re-check in the background
            self.start_rescan(&mut g, id);
        }
        self.cv.notify_all();
        Some(rec)
    }

    fn start_rescan(&self, g: &mut Inner, id: &str) {
        let Some(e) = g.live.get_mut(id) else {
            return;
        };
        if e.rescanning {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        e.rescanning = true;
        let tid = id.to_owned();
        let spawned = std::thread::Builder::new()
            .name("aibd-slot-rescan".into())
            .spawn(move || me.rescan(&tid));
        if spawned.is_err() {
            // no thread: the slot stays held (a DELETE still re-checks)
            if let Some(e) = g.live.get_mut(id) {
                e.rescanning = false;
            }
        }
    }

    /// Background re-check of a held slot (a63ab 11-09): every 2 s for at
    /// most the window, re-run the stop (it signals nothing when nothing is
    /// alive, and re-reads the candidates). `observed_clean` ⇒ slot back +
    /// `session.slot_released`; still not at the end ⇒ kept +
    /// `session.slot_held` with the last reason. Gives way to a DELETE or the
    /// shutdown. Bounded by one absolute end (bb7dc #546 7ebde8d1): each
    /// pass gets the grace that still fits and is waited for only until the
    /// end; a pass that has not answered by then ends the re-check with
    /// `slot_held {reason: rescan_pass_timeout}` (slot kept), and its late
    /// result is recorded by [`Self::late_pass`] without releasing the slot.
    ///
    /// The window over and the case still the same, the slow re-check goes on
    /// ([`RESCAN_SLOW_WINDOW`]): the same passes by the same rule, each with a
    /// time of its own. Nothing is released that a DELETE would not release.
    fn rescan(&self, id: &str) {
        let (window, pass_min, slow) =
            *self.rescan_window.lock().unwrap_or_else(|e| e.into_inner());
        let end = Instant::now() + window;
        let op = crate::timers::SESSION_SLOT_RESCAN.begin(Some(end));
        if !self.rescan_while(id, &op, pass_min, Some(end), !slow.is_zero()) {
            return;
        }
        drop(op);
        let op = crate::timers::SESSION_SLOT_RESCAN_SLOW.begin(Some(Instant::now() + slow));
        self.rescan_while(id, &op, pass_min, None, false);
    }

    /// The passes of one re-check, one after each tick of `op`; every pass ends by `window`, or
    /// (`None`) has the time one needs from when it starts. `true`: it ended with the case still
    /// the same and, with `more`, the session is left to the caller's next re-check.
    fn rescan_while(
        &self,
        id: &str,
        op: &crate::timers::Op,
        pass_min: Duration,
        window: Option<Instant>,
        more: bool,
    ) -> bool {
        let mut tries = 0u32;
        let mut last: Option<String> = None;
        while op.tick() {
            let end = window.unwrap_or_else(|| Instant::now() + pass_min + SHORT_GRACE);
            if Instant::now() + pass_min > end {
                break; // not enough of the window left for a pass
            }
            let run = {
                let mut g = lock(&self.inner);
                if g.shutting {
                    self.end_rescan(&mut g, id, None, tries, last);
                    return false;
                }
                let Some(e) = g.live.get_mut(id) else {
                    return false; // released by a DELETE meanwhile
                };
                if !e.rec.holds_slot || !e.rec.stop.as_ref().is_some_and(|s| s.survivors.is_empty())
                {
                    e.rescanning = false;
                    return false; // a DELETE changed it (survivors now: H2, DELETE again)
                }
                if e.stopping {
                    continue; // a DELETE is on it right now
                }
                e.stopping = true;
                e.run.clone()
            };
            tries += 1;
            let grace = end
                .saturating_duration_since(Instant::now())
                .saturating_sub(pass_min)
                .min(SHORT_GRACE);
            let (stop, mut g) = match self.pass_until(id, run, grace, end) {
                Ok(done) => done,
                Err(why) => {
                    // timeout: still `stopping`, the pass thread hands its
                    // late result to `late_pass`; nothing here touches `run`.
                    // The slow re-check looks again at its next tick, once
                    // that pass has answered (aeb5c 12-11 L1)
                    last = Some(why.to_owned());
                    if window.is_some() {
                        break;
                    }
                    continue;
                }
            };
            let shutting = g.shutting;
            let Some(e) = g.live.get_mut(id) else {
                return false;
            };
            last = stop.status.reason().map(str::to_owned);
            if stop.releases_slot() {
                e.stopping = false;
                self.end_rescan(&mut g, id, Some(stop), tries, last);
                return false;
            }
            if shutting {
                // bb7dc #546 (1): the shutdown skipped this session because
                // this pass was stopping it. Hand the pass over as the
                // shutdown's stop (still `stopping`, so the shutdown waits
                // for this record), never a silent end.
                e.rescanning = false;
                drop(g);
                self.finish(id, stop, "shutdown");
                return false;
            }
            e.stopping = false;
            e.rec.stop = Some(StopView::of(&stop));
            self.cv.notify_all();
            if !worth_rescanning(&stop) {
                // a survivor (H2: DELETE again), or a reason another pass
                // cannot change: no longer this re-check's case
                e.rec.holds_slot = true;
                self.end_rescan(&mut g, id, None, tries, last);
                return false;
            }
        }
        let mut g = lock(&self.inner);
        self.end_rescan(&mut g, id, None, tries, last);
        match g.live.get_mut(id) {
            Some(e) if more => {
                e.rescanning = true;
                true
            }
            _ => false,
        }
    }

    /// One re-check pass on its own thread, waited for until `end`.
    /// `Ok((stop, guard))` = it answered in time (the guard is the inner
    /// lock, taken before the give-up flag could be set).
    /// `Err(RESCAN_PASS_TIMEOUT)` = it did not (it is still `stopping`).
    /// `Err("rescan_pass_not_started")` = no thread: nothing was stopped and
    /// the session is no longer `stopping`.
    fn pass_until(
        &self,
        id: &str,
        run: Arc<Mutex<Box<dyn Running>>>,
        grace: Duration,
        end: Instant,
    ) -> Result<(Stop, MutexGuard<'_, Inner>), &'static str> {
        let not_started = || {
            let mut g = lock(&self.inner);
            if let Some(e) = g.live.get_mut(id) {
                e.stopping = false;
            }
            self.cv.notify_all();
            Err("rescan_pass_not_started")
        };
        let Some(me) = self.me.upgrade() else {
            return not_started();
        };
        let gave_up = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let (flag, tid) = (gave_up.clone(), id.to_owned());
        let spawned = std::thread::Builder::new()
            .name("aibd-rescan-pass".into())
            .spawn(move || {
                let stop = run.lock().unwrap_or_else(|e| e.into_inner()).stop(grace);
                // under the inner lock: either the re-check still waits (send)
                // or it gave up (late result), never both, never neither
                let g = lock(&me.inner);
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    me.late_pass(g, &tid, stop);
                } else {
                    let _ = tx.send(stop);
                }
            });
        if spawned.is_err() {
            return not_started();
        }
        // One wake-up for the answer, or at the end: not a periodic timer
        // (ADR 0005 named exception, as `sessions::wait_timeout`).
        #[allow(clippy::disallowed_methods)]
        let got = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
        let g = lock(&self.inner);
        match got.ok().or_else(|| rx.try_recv().ok()) {
            Some(stop) => Ok((stop, g)),
            None => {
                gave_up.store(true, std::sync::atomic::Ordering::SeqCst);
                Err(RESCAN_PASS_TIMEOUT)
            }
        }
    }

    /// A re-check pass that answered after its window ended: record what it
    /// found, keep the slot (the re-check is over), clear `stopping`. If the
    /// shutdown began meanwhile it skipped this session, so the pass is
    /// handed over as the shutdown's stop.
    fn late_pass(&self, mut g: MutexGuard<'_, Inner>, id: &str, stop: Stop) {
        let shutting = g.shutting;
        let Some(e) = g.live.get_mut(id) else {
            return;
        };
        if shutting {
            drop(g);
            self.finish(id, stop, "shutdown");
            return;
        }
        e.stopping = false;
        e.rec.stop = Some(StopView::of(&stop));
        e.rec.holds_slot = true;
        tracing::warn!(session = %id, stop = stop.status.as_str(), "re-check pass answered after its window");
        self.cv.notify_all();
    }

    fn end_rescan(
        &self,
        g: &mut Inner,
        id: &str,
        released: Option<Stop>,
        tries: u32,
        last: Option<String>,
    ) {
        let Some(e) = g.live.get_mut(id) else {
            return;
        };
        e.rescanning = false;
        match released {
            Some(stop) => {
                e.rec.stop = Some(StopView::of(&stop));
                e.rec.holds_slot = false;
                self.event(
                    g,
                    id,
                    "session.slot_released",
                    serde_json::json!({"id": id, "reason": stop.status.reason(), "tries": tries}),
                );
                tracing::info!(session = %id, tries, "slot released after re-check");
                let old = g.live.len();
                if let Some(e) = g.live.remove(id) {
                    g.ended.push_front((e.order, e.rec));
                    g.ended.truncate(KEEP_ENDED);
                }
                self.running_changed(old, g);
                self.kick(g);
            }
            None => {
                // F: the last pass's candidate check (the record keeps it)
                let cand = g
                    .live
                    .get(id)
                    .and_then(|e| e.rec.stop.as_ref())
                    .map(|s| s.candidates.clone())
                    .unwrap_or_default();
                tracing::warn!(session = %id, tries, reason = ?last,
                    candidates = cand.count, orphan_extra = cand.orphan_extra,
                    unreadable = ?cand.unreadable,
                    other_coalition = ?cand.other_coalition, "slot still held after re-check");
                self.event(
                    g,
                    id,
                    "session.slot_held",
                    serde_json::json!({"id": id, "reason": last, "tries": tries,
                        "candidates": cand}),
                );
            }
        }
        self.cv.notify_all();
    }

    /// DELETE. Blocking: answers after the stop (≈ grace + 4 s at most).
    pub fn stop(&self, id: &str, grace: Duration) -> Result<Session, ApiError> {
        let not_found = || ApiError::new(ErrorCode::SessionNotFound, "no such session");
        let deadline = Instant::now() + BUSY_WAIT;
        let run = {
            let mut g = lock(&self.inner);
            loop {
                if let Some(i) = g.queue.iter().position(|q| q.rec.id == id) {
                    // waiting: out of the queue, never started (no tree to stop)
                    let Some(q) = g.queue.remove(i) else {
                        return Err(not_found());
                    };
                    let mut rec = q.rec;
                    rec.state = "cancelled";
                    rec.ended_at = Some(now_rfc3339());
                    rec.ended_by = Some("api");
                    self.write(
                        &rec,
                        q.seq,
                        "session.cancelled",
                        serde_json::json!({"id": id, "previous_state": "pending"}),
                    );
                    tracing::info!(session = %id, "queued session cancelled");
                    g.ended.push_front((q.order, rec.clone()));
                    g.ended.truncate(KEEP_ENDED);
                    return Ok(rec);
                }
                if let Some(e) = g.live.get_mut(id) {
                    if !e.stopping {
                        // running, or stop_unconfirmed with survivors: stop
                        // (again) — never "already ended" (H2)
                        e.stopping = true;
                        break e.run.clone();
                    }
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Ok(e.rec.clone());
                    }
                    g = wait_timeout(&self.cv, g, left);
                    continue;
                }
                return g
                    .ended
                    .iter()
                    .find(|(_, s)| s.id == id)
                    .map(|(_, s)| s.clone())
                    .ok_or_else(not_found);
            }
        };
        let stop = {
            let mut r = run.lock().unwrap_or_else(|e| e.into_inner());
            if LEAVES.load(std::sync::atomic::Ordering::SeqCst) {
                left_running(r.pid())
            } else {
                r.stop(grace)
            }
        };
        self.finish(id, stop, "api").ok_or_else(not_found)
    }

    /// aibd is ending (contract §5, D11): refuse new POSTs, wait for spawns in
    /// flight, stop every live session in parallel, all within
    /// [`SHUTDOWN_CAP`]. Returns how many were still stopping at the cap.
    pub fn shutdown_all(self: &Arc<Self>) -> usize {
        // folded rejection counts still in an open window are written now (1ced7 #593 M1)
        for (token_id, code, n, program) in self.rejections.drain() {
            self.write_rejection(code, &program, &token_id, n);
        }
        let deadline = Instant::now() + SHUTDOWN_CAP;
        let mut g = lock(&self.inner);
        g.shutting = true;
        // nothing waiting starts any more: each ends `interrupted` (its row too,
        // so the next start has nothing pending to mark)
        let waiting: Vec<Queued> = g.queue.drain(..).collect();
        for q in waiting {
            let mut rec = q.rec;
            rec.state = "interrupted";
            rec.ended_at = Some(now_rfc3339());
            rec.ended_by = Some("shutdown");
            self.write(
                &rec,
                q.seq,
                "session.interrupted",
                serde_json::json!({"id": rec.id, "reason": "shutdown",
                    "previous_state": "pending", "processes_may_remain": false}),
            );
            g.ended.push_front((q.order, rec));
        }
        g.ended.truncate(KEEP_ENDED);
        // A POST still spawning is not in `live` yet: it sees `shutting` when
        // its spawn returns and stops its own tree; the wait below counts its
        // reservation until that stop is recorded.
        let mut todo = Vec::new();
        for (id, e) in g.live.iter_mut() {
            if !e.stopping {
                e.stopping = true;
                todo.push((id.clone(), e.run.clone()));
            }
        }
        drop(g);
        for (id, run) in todo {
            let me = self.clone();
            let _ = std::thread::Builder::new()
                .name("aibd-session-stop".into())
                .spawn(move || {
                    let stop = run
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .stop(SHORT_GRACE);
                    me.finish(&id, stop, "shutdown");
                });
        }
        // Trees of starts that failed and were not confirmed gone (bb7dc
        // #544). A POST spawning now settles its failure (and adds its
        // leftover) before it gives its reservation back, so first wait for
        // the reservations (within the cap), then sweep.
        let mut g = lock(&self.inner);
        while g.reserved > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            g = wait_timeout(&self.cv, g, left);
        }
        let reserved = g.reserved;
        drop(g);
        // same deadline as everything else here (bb7dc #544 310cf95c D4)
        // `Swept` has no empty value for "could not look": Unsupported is
        // reported like an unconfirmed tree (platform parity, a9136 11-09)
        let swept = crate::platform::stop_leftovers(deadline);
        if swept.unconfirmed() > 0 || reserved > 0 {
            tracing::warn!(
                left_running = ?swept,
                unconfirmed = swept.unconfirmed(),
                reserved,
                "trees of failed starts not confirmed gone by the shutdown cap, or starts still in flight"
            );
        }
        let mut g = lock(&self.inner);
        loop {
            // reservations were waited for above (until the cap)
            let busy = g.live.values().filter(|e| e.stopping).count() + reserved;
            let left = deadline.saturating_duration_since(Instant::now());
            if busy == 0 || left.is_zero() {
                if busy > 0 {
                    tracing::warn!(busy, "shutdown cap reached with sessions still stopping");
                }
                return busy;
            }
            g = wait_timeout(&self.cv, g, left);
        }
    }

    /// A live session's event, written together with its current row (spec
    /// 4.3: state and outbox in one transaction), so the session is read
    /// back after a restart.
    /// N-revive L7: `id` was brought back by aibd at its start; if it ends by itself soon,
    /// unsuccessfully, `seat.rejoin_failed` is written so the page shows the seat must be
    /// opened again (0eed7: a seat whose conversation was elsewhere exited 1 in 0.1 s, quietly).
    ///
    /// Returns `false` when it already ended by itself before this was called (a 0.1 s
    /// exit can beat it): the caller writes the failure then.
    pub fn mark_rejoined(&self, id: &str) -> bool {
        // the session lock first, as the end path takes it before `rejoined`
        let g = lock(&self.inner);
        let running = g.live.get(id).is_some_and(|e| e.rec.ended_by.is_none());
        if running {
            self.rejoined
                .lock()
                .unwrap_or_else(|x| x.into_inner())
                .insert(id.to_owned(), std::time::Instant::now());
        }
        running
    }

    fn event(&self, g: &mut Inner, id: &str, kind: &str, payload: serde_json::Value) {
        let Some(e) = g.live.get_mut(id) else {
            return;
        };
        let seq = e.seq;
        e.seq += 1;
        self.write(&e.rec, seq, kind, payload);
    }

    /// One event of a session with its current row, in one transaction (a live
    /// session through [`Self::event`], a queued or ended one directly).
    fn write(&self, rec: &Session, seq: i64, kind: &str, payload: serde_json::Value) {
        let id = rec.id.as_str();
        let row = row_of(rec);
        let ev = NewEvent {
            event_id: new_id("ev_").unwrap_or_else(|_| format!("ev_{id}_{seq}")),
            aggregate_type: "session".into(),
            aggregate_id: id.to_owned(),
            sequence: seq,
            event_type: kind.to_owned(),
            correlation_id: None,
            occurred_at: now_rfc3339(),
            payload,
        };
        if let Err(err) = self.store.session_event(row, ev) {
            tracing::error!(session = %id, event = kind, error = %err, "session event write failed");
        }
    }

    /// Audit a refusal (a63ab 19:23): event `session.spawn_rejected` in aggregate type
    /// `security` (each record its own aggregate, sequence 1) plus one `warn` line, at most
    /// one per token + code per minute (`now` is injected); the count of the folded ones
    /// is written when the window closes (see [`allowlist::RejectLog`]). The payload is
    /// exactly `code`, `program` (a file name, cut to 64 characters, control characters
    /// escaped), `token_id`, `at`, `folded_before`: never env values, the full argv or the
    /// cwd.
    pub fn record_rejection(&self, now: Instant, token_id: &str, code: ErrorCode, program: &str) {
        let code = code.as_str();
        let program = allowlist::audit_name(program);
        match self.rejections.note(now, token_id, code, &program) {
            allowlist::Note::Write { folded_before } => {
                self.write_rejection(code, &program, token_id, folded_before)
            }
            allowlist::Note::Folded { arm: Some(start) } => {
                self.arm_reject_flush(token_id.to_owned(), code, start)
            }
            allowlist::Note::Folded { arm: None } => {}
        }
    }

    /// One flush per window, at its end (`session.reject_flush`, an Operation timer that
    /// lives at most one window). The thread holds only a `Weak` while it waits (1ced7
    /// #593 L2): after a shutdown the store is not kept open for up to a minute; if the
    /// sessions are gone when it wakes, it ends (the shutdown drain wrote the count).
    fn arm_reject_flush(&self, token_id: String, code: &'static str, start: Instant) {
        let me = self.me.clone();
        let spawned = std::thread::Builder::new()
            .name("aibd-reject-flush".into())
            .spawn(move || {
                let op = crate::timers::SESSION_REJECT_FLUSH
                    .begin(Some(start + allowlist::REJECT_WINDOW));
                while op.tick() {}
                drop(op);
                let Some(me) = me.upgrade() else {
                    return;
                };
                if let Some((n, program)) = me.rejections.close(&token_id, code, start) {
                    me.write_rejection(code, &program, &token_id, n);
                }
            });
        if spawned.is_err() {
            tracing::error!(code, "session.reject_flush could not start; the count is written by the next rejection or at shutdown");
        }
    }

    fn write_rejection(&self, code: &str, program: &str, token_id: &str, folded_before: u64) {
        let at = now_rfc3339();
        tracing::warn!(
            code,
            program,
            token_id,
            folded_before,
            "session spawn rejected"
        );
        let agg = new_id("rj_").unwrap_or_else(|_| format!("rj_{}", at.replace([':', '.'], "")));
        let ev = NewEvent {
            event_id: new_id("ev_").unwrap_or_else(|_| format!("ev_{agg}_1")),
            aggregate_type: "security".into(),
            aggregate_id: agg,
            sequence: 1,
            event_type: "session.spawn_rejected".into(),
            correlation_id: None,
            occurred_at: at.clone(),
            payload: serde_json::json!({
                "code": code,
                "program": program,
                "token_id": token_id,
                "at": at,
                "folded_before": folded_before,
            }),
        };
        if self.store.append(vec![ev]).is_err() {
            tracing::error!(code, "session.spawn_rejected write failed");
        }
    }

    fn append(&self, id: &str, seq: i64, kind: &str, payload: serde_json::Value) {
        let ev = NewEvent {
            event_id: new_id("ev_").unwrap_or_else(|_| format!("ev_{id}_{seq}")),
            aggregate_type: "session".into(),
            aggregate_id: id.to_owned(),
            sequence: seq,
            event_type: kind.to_owned(),
            correlation_id: None,
            occurred_at: now_rfc3339(),
            payload,
        };
        if self.store.append(vec![ev]).is_err() {
            tracing::error!(session = %id, event = kind, "session event write failed");
        }
    }
}

// One wake-up on a state change (or at the deadline), not a periodic timer
// (ADR 0005 named exception, as in tree.rs `RootExit::wait`).
#[allow(clippy::disallowed_methods)]
fn wait_timeout<'a>(cv: &Condvar, g: MutexGuard<'a, Inner>, d: Duration) -> MutexGuard<'a, Inner> {
    cv.wait_timeout(g, d)
        .map(|(g, _)| g)
        .unwrap_or_else(|e| e.into_inner().0)
}

pub(crate) fn new_id(prefix: &str) -> Result<String, getrandom::Error> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b)?;
    Ok(format!(
        "{prefix}{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// UTC, millisecond RFC 3339 (`2026-11-09T04:31:02.123Z`).
pub fn now_rfc3339() -> String {
    rfc3339_ago(std::time::Duration::ZERO)
}

/// UTC RFC 3339 of `ago` before now (work_audit: when a command that ended began).
pub(crate) fn rfc3339_ago(ago: std::time::Duration) -> String {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .saturating_sub(ago);
    rfc3339(d.as_secs() as i64, d.subsec_millis())
}

/// UTC RFC 3339 of whole Unix seconds (A11 alive events).
pub(crate) fn rfc3339_of_unix(secs: i64) -> String {
    rfc3339(secs, 0)
}

fn rfc3339(secs: i64, ms: u32) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil_from_days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

// ---- HTTP handlers ----

pub(crate) fn json_content_type(h: &HeaderMap) -> bool {
    h.get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
}

/// Content type, size and [`validate`], shared by both POST routes. The first layer's
/// refusals that matter are audited (1ced7 #593 M2: deny-listed env names, a relative
/// `argv[0]`); plain shape errors (bad JSON, too long) are not.
async fn read_valid(st: &AppState, headers: &HeaderMap, body: Body) -> Result<Request, ApiError> {
    if !json_content_type(headers) {
        return Err(bad("Content-Type must be application/json"));
    }
    let bytes = match axum::body::to_bytes(body, MAX_BODY).await {
        Ok(b) => b,
        Err(_) => {
            return Err(ApiError::new(
                ErrorCode::PayloadTooLarge,
                "request body over 64 KiB",
            ))
        }
    };
    match validate_audit(&bytes) {
        Ok(r) => Ok(r),
        Err(Invalid { err: e, audit }) => {
            if audit {
                let program = lenient_argv0_name(&bytes);
                let audit = st.sessions.clone();
                let code = e.0;
                let _ = tokio::task::spawn_blocking(move || {
                    audit.record_rejection(Instant::now(), TOKEN_ID_STARTUP, code, &program)
                })
                .await;
            }
            Err(e)
        }
    }
}

/// The M1 gate ([`admit`]) on a blocking thread, shared by both POST routes; a refusal
/// is audited.
pub(crate) async fn gate(
    st: &AppState,
    mut req: Request,
) -> Result<(Request, Option<String>), ApiError> {
    let policy = st.policy();
    let audit = st.sessions.clone();
    let asked = req.argv.first().cloned();
    let homes = copilot_homes(st.sessions.private_dir());
    let private = st.sessions.private_dir();
    let data = private.parent().unwrap_or(private).to_path_buf();
    let run = move || {
        // a copilot seat runs in a home of its own, never the user's (DESIGN-copilot-seat-home)
        let own = if asked
            .as_deref()
            .is_some_and(crate::copilot_wire::is_copilot)
        {
            let user = crate::workspace::seat_login_home()
                .unwrap_or_default()
                .join(".copilot")
                .join("config.json");
            match crate::copilot_wire::seat_home(&homes, &user) {
                Ok(h) => {
                    crate::copilot_wire::set_homes(&homes);
                    let pin = crate::copilot_wire::pin_dir(
                        crate::workspace::seat_login_home().as_deref(),
                    );
                    copilot_seat_env(&mut req, &policy, &h, pin.as_deref());
                    Some(h)
                }
                Err(why) => {
                    let program = asked.clone().unwrap_or_default();
                    audit.record_rejection(
                        Instant::now(),
                        TOKEN_ID_STARTUP,
                        ErrorCode::ProgramNotAllowed,
                        &program,
                    );
                    return Err(ApiError::new(
                        ErrorCode::ProgramNotAllowed,
                        format!("copilot seat not started: {why} (copilot_home)"),
                    ));
                }
            }
        } else if asked.as_deref().is_some_and(crate::agy_wire::is_agy) {
            // an agy seat is not handed the project: an empty folder of its own (agy_folder.rs)
            match agy_seat_folder(&mut req, &data) {
                Ok(d) => Some(d),
                Err(why) => {
                    let program = asked.clone().unwrap_or_default();
                    audit.record_rejection(
                        Instant::now(),
                        TOKEN_ID_STARTUP,
                        ErrorCode::ProgramNotAllowed,
                        &program,
                    );
                    return Err(ApiError::new(
                        ErrorCode::ProgramNotAllowed,
                        format!("agy seat not started: {why}"),
                    ));
                }
            }
        } else {
            None
        };
        // a grok seat loads nothing of Claude Code's or Cursor's set-up in the user's home:
        // grok's own switches, set by aibd whatever the request said (3e53b 11-29 05:31)
        if asked.as_deref().is_some_and(crate::grok_wire::is_grok) {
            crate::grok_wire::compat_off(&mut req.env);
        }
        admit(req, &policy).map(|r| (r, asked)).map_err(|r| {
            if let Some(h) = own.as_deref() {
                let _ = std::fs::remove_dir_all(h);
            }
            audit.record_rejection(Instant::now(), TOKEN_ID_STARTUP, r.error.0, &r.program);
            // the audit record names the code and the program only (its payload is fixed); the
            // log also says which of aibd's own reasons it was, a fixed word (ebab8 11-29
            // 05:17: Andy's Antigravity seat left `program_not_allowed` and nothing more)
            if let Some(why) = crate::revive::start_reason(&r.error.1) {
                tracing::warn!(
                    code = r.error.0.as_str(),
                    why,
                    "session spawn rejected: why"
                );
            }
            r.error
        })
    };
    match tokio::task::spawn_blocking(run).await {
        Ok(Ok(r)) => Ok(r),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(ApiError::new(ErrorCode::Internal, "internal error")),
    }
}

/// The env a queued session's dequeue judges at the gate again ([`Sessions`] `regate`): all of
/// it but what aibd itself set after the gate. Never the seat's own names (B4-1b-2b); for a
/// seat (which asks for no env) not the git / PATH names aibd gives its start
/// ([`allowlist::seat_set_after_gate`]), nor the account folder the relay gave it (r41 M1, aeb5c
/// VERIFY-r41-f05017fdda: every queued relay seat ended `policy_refused` / `env_not_allowed`):
/// `relay(seat, name, value)` says whether that pair is the book's for that seat
/// ([`crate::account_relay::is_seat_env`]): the value is checked, not the name alone, so a
/// `HOME` or `CLAUDE_CONFIG_DIR` that is not that account's folder is judged as any other.
fn regate_env(
    env: &[(String, String)],
    seat: Option<&str>,
    relay: impl Fn(&str, &str, &str) -> bool,
) -> Vec<(String, String)> {
    env.iter()
        .filter(|(k, _)| !allowlist::seat_owned(k))
        .filter(|(k, _)| !(seat.is_some() && allowlist::seat_set_after_gate(k)))
        .filter(|(k, v)| !seat.is_some_and(|s| relay(s, k, v)))
        .cloned()
        .collect()
}

/// An agy seat's folder: the empty one made for it, whatever folder the request names.
fn agy_seat_folder(
    req: &mut Request,
    data: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let d = crate::agy_folder::make(data, &crate::agy_folder::places(data))?;
    req.cwd = Some(d.clone());
    Ok(d)
}

/// Where each copilot seat's own home is made: beside aibd's private sessions folder.
fn copilot_homes(private: &std::path::Path) -> std::path::PathBuf {
    private
        .parent()
        .unwrap_or(private)
        .join(crate::copilot_wire::HOMES)
}

/// A copilot seat's environment: `COPILOT_HOME` = its own `home`, pinned to the measured
/// version (3e53b 11-26: no update and the package at `pin`; a `pin` not known is left out and
/// the gate refuses); nothing that moves copilot's set-up or token, whether the request or the
/// policy brings it (c2f0b PRE-READ L1: the request's are dropped, the policy's are withheld
/// from this session). The names aibd writes are aibd's alone: a request's or policy's go.
fn copilot_seat_env(
    req: &mut Request,
    policy: &SessionPolicy,
    home: &std::path::Path,
    pin: Option<&str>,
) {
    let aibds = |k: &str| {
        crate::copilot_wire::env_dropped(k)
            || crate::copilot_wire::node_env(k)
            || crate::copilot_wire::OWN_ENV
                .iter()
                .any(|o| k.eq_ignore_ascii_case(o))
    };
    req.env.retain(|(k, _)| !aibds(k));
    req.env.push((
        "COPILOT_HOME".to_owned(),
        home.to_string_lossy().into_owned(),
    ));
    let (update, off) = crate::copilot_wire::PIN_UPDATE;
    req.env.push((update.to_owned(), off.to_owned()));
    if let Some(p) = pin {
        req.env
            .push((crate::copilot_wire::PIN_DIST.to_owned(), p.to_owned()));
    }
    for name in policy.env.iter().filter(|n| aibds(n)) {
        if !req.withhold.contains(name) {
            req.withhold.push(name.clone());
        }
    }
}

/// What an `Idempotency-Key` of a POST is bound to (hashed, never stored as is: argv
/// and env stay out of the store, spec 9.4). Env pairs are sorted.
fn post_canonical(req: &Request) -> serde_json::Value {
    let mut env = req.env.clone();
    env.sort();
    serde_json::json!({
        "argv": req.argv,
        "cwd": req.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "env": env,
    })
}

/// Start `req` (already read and valid) under an optional key: claim, gate, start,
/// then keep or give back the key. Run through [`crate::idem::detached`], so a
/// client that hangs up never leaves the key claimed (043dd T81 M1).
async fn start_keyed(
    st: AppState,
    headers: HeaderMap,
    scope: String,
    seat: Option<String>,
    req: Request,
) -> Response {
    let st = &st;
    let key = match crate::idem::key_of(&headers, scope, &post_canonical(&req)) {
        Ok(k) => k,
        Err(e) => return e.into_response(),
    };
    if let Some(answer) = crate::idem::begin(st, &key).await {
        return answer;
    }
    let (req, asked) = match gate(st, req).await {
        Ok(r) => r,
        Err(e) => {
            crate::idem::end(st, key, StatusCode::FORBIDDEN, None).await;
            return e.into_response();
        }
    };
    let s = st.sessions.clone();
    match tokio::task::spawn_blocking(move || s.start_gated(seat, req, asked)).await {
        Ok(Ok(rec)) => {
            let code = created_or_queued(&rec);
            crate::idem::end(st, key, code, Some(rec.id.as_str())).await;
            (code, Json(rec)).into_response()
        }
        Ok(Err(e)) => {
            crate::idem::end(st, key, StatusCode::BAD_REQUEST, None).await;
            e.into_response()
        }
        Err(_) => {
            crate::idem::end(st, key, StatusCode::INTERNAL_SERVER_ERROR, None).await;
            ApiError::new(ErrorCode::Internal, "internal error").into_response()
        }
    }
}

/// 201 for a started session, 202 for one waiting in the queue (ADR 0005 §5).
fn created_or_queued(rec: &Session) -> StatusCode {
    if rec.state == "pending" {
        StatusCode::ACCEPTED
    } else {
        StatusCode::CREATED
    }
}

pub async fn create(State(st): State<AppState>, headers: HeaderMap, body: Body) -> Response {
    let req = match read_valid(&st, &headers, body).await {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    let scope = "POST /api/v1/sessions".to_string();
    crate::idem::detached(start_keyed(st, headers, scope, None, req)).await
}

/// `POST /api/v1/seats/{id}/sessions`: the same body and answers as
/// `POST /api/v1/sessions`, for an existing seat (`404 seat_not_found`
/// otherwise; spec 4.2: a session belongs to a seat).
pub async fn create_for_seat(
    State(st): State<AppState>,
    UrlPath(seat): UrlPath<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let req = match read_valid(&st, &headers, body).await {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    let store = st.store.clone();
    let sid = seat.clone();
    match tokio::task::spawn_blocking(move || store.seat(&sid)).await {
        Ok(Ok(Some(_))) => {}
        Ok(Ok(None)) => {
            return ApiError::new(ErrorCode::SeatNotFound, "no such seat").into_response()
        }
        _ => return ApiError::new(ErrorCode::Internal, "internal error").into_response(),
    }
    // this body's argv is the caller's own, not cut to the seat's row: a seat with something
    // taken away starts by its own way only
    if crate::perm_less::starts_its_own_way(&st, &seat).await {
        let said = crate::perm_less::ITEM_OFF_SAID;
        let e = serde_json::json!({"code": crate::perm_less::ITEM_OFF, "message": said});
        return (StatusCode::CONFLICT, Json(serde_json::json!({"error": e}))).into_response();
    }
    // Same M1 gate and Idempotency-Key as `POST /api/v1/sessions` (integ preview.3: the
    // seat route came from #592 and the gate from #593; f1fae joined them, 043dd made
    // them one helper; T81 the key).
    let scope = format!("POST /api/v1/seats/{seat}/sessions");
    crate::idem::detached(start_keyed(st, headers, scope, Some(seat), req)).await
}

/// `GET /api/v1/seats/{id}/sessions`: the seat's sessions as stored (also
/// after a restart), oldest first. The stored form has no argv beyond
/// `argv0` and `argc`, and never env.
pub async fn list_for_seat(State(st): State<AppState>, UrlPath(seat): UrlPath<String>) -> Response {
    let store = st.store.clone();
    let res = tokio::task::spawn_blocking(move || {
        let s = store.seat(&seat)?;
        Ok::<_, aib_store::StoreError>(match s {
            Some(_) => Some((
                store.sessions_of_seat(&seat)?,
                store.session_whys_of_seat(&seat, &ENDS_WITH_WHY)?,
            )),
            None => None,
        })
    })
    .await;
    match res {
        Ok(Ok(Some((rows, whys)))) => {
            let v: Vec<_> = rows
                .iter()
                .map(|r| {
                    let why = whys
                        .iter()
                        .find(|(id, _)| *id == r.session_id)
                        .and_then(|(_, w)| known_why(w));
                    stored_view(r, why)
                })
                .collect();
            Json(serde_json::json!({"sessions": v})).into_response()
        }
        Ok(Ok(None)) => ApiError::new(ErrorCode::SeatNotFound, "no such seat").into_response(),
        _ => ApiError::new(ErrorCode::Internal, "internal error").into_response(),
    }
}

/// The end events that may say a `why` ([`Session::why`]).
const ENDS_WITH_WHY: [&str; 2] = ["session.exited", "session.stop_unconfirmed"];

/// A stored `why` aibd knows; anything else reads as none.
fn known_why(w: &str) -> Option<&'static str> {
    (w == crate::session_output::SESSION_IN_USE).then_some(crate::session_output::SESSION_IN_USE)
}

fn stored_view(r: &SessionRow, why: Option<&'static str>) -> serde_json::Value {
    serde_json::json!({
        "id": r.session_id,
        "seat_id": r.seat_id,
        "pid": r.pid,
        "argv0": r.argv0,
        "argc": r.argc,
        "state": r.state,
        "holds_slot": r.holds_slot,
        "started_at": r.started_at,
        "ended_at": r.ended_at,
        "ended_by": r.ended_by,
        "exit_code": r.exit_code,
        "signal": r.signal,
        "stop_status": r.stop_status,
        "stop_reason": r.stop_reason,
        "why": why,
    })
}

pub async fn list(State(st): State<AppState>) -> Response {
    Json(serde_json::json!({"sessions": st.sessions.list()})).into_response()
}

pub async fn get_one(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    match st.sessions.get(&id) {
        Some(s) => Json(s).into_response(),
        None => ApiError::new(ErrorCode::SessionNotFound, "no such session").into_response(),
    }
}

/// Query of `GET /api/v1/sessions/{id}/output`.
#[derive(Debug, serde::Deserialize)]
pub struct OutputQuery {
    after: Option<i64>,
    before: Option<i64>,
    limit: Option<u32>,
    /// R2 (DESIGN-r2-output-bytes §1): at most this many bytes of records, in
    /// [`OUTPUT_MAX_BYTES`]; none: the read is as before, byte for byte.
    max_bytes: Option<u32>,
}

/// R2 §1: what `max_bytes` may be.
pub const OUTPUT_MAX_BYTES: std::ops::RangeInclusive<u32> = 1024..=1_048_576;
/// R2 §2: most bytes of one record's line given when `max_bytes` is asked (never more than
/// `max_bytes` itself).
pub const OUTPUT_LINE_MAX: usize = 16 * 1024;

/// R2 §2: a record's `payload.line` past `max` bytes is cut at a character's start (never in
/// the middle of one), said `truncated` with its whole length `line_bytes`. The whole line is
/// still stored: read without `max_bytes`, it is given in full. `cut` (cut when stored) stays.
fn cut_line(item: &mut serde_json::Value, max: usize) {
    let Some(p) = item
        .get_mut("payload")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    let Some(line) = p.get("line").and_then(serde_json::Value::as_str) else {
        return;
    };
    let whole = line.len();
    if whole <= max {
        return;
    }
    let mut at = max;
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    let kept = line[..at].to_owned();
    p.insert("line".into(), serde_json::Value::String(kept));
    p.insert("truncated".into(), serde_json::Value::Bool(true));
    p.insert("line_bytes".into(), serde_json::json!(whole));
}

/// R2 §1: what of `items` (oldest first) fits in `max` bytes (each record as JSON), counted
/// from the newest back, or from the oldest on when `forward` (an `after=` read); the first
/// counted is given even when it alone is over (a page never stalls). Lines are cut first
/// ([`cut_line`]). Returns whether any was left out, and the bytes given.
fn fit_bytes(items: &mut Vec<serde_json::Value>, max: usize, forward: bool) -> (bool, usize) {
    let line_max = max.min(OUTPUT_LINE_MAX);
    for it in items.iter_mut() {
        cut_line(it, line_max);
    }
    let sizes: Vec<usize> = items.iter().map(|v| v.to_string().len()).collect();
    let (mut take, mut used) = (0usize, 0usize);
    while take < sizes.len() {
        let size = sizes[if forward {
            take
        } else {
            sizes.len() - 1 - take
        }];
        if take > 0 && used.saturating_add(size) > max {
            break;
        }
        used = used.saturating_add(size);
        take += 1;
    }
    let left = items.len() - take;
    if forward {
        items.truncate(take);
    } else {
        *items = items.split_off(left);
    }
    (left > 0, used)
}

/// Which records a read asks for: `n` in `lo ..= hi`, never more than `limit` of them. Every step
/// saturates (aeb5c REVIEW-seat-output-segments M1): a release build has no overflow checks, and
/// `after=9223372036854775807` used to wrap `lo` round to the most negative number and give the
/// whole session.
fn output_window(q: &OutputQuery, limit: i64, last: i64) -> (i64, i64) {
    let limit = limit.max(1);
    match (q.after, q.before) {
        (Some(a), _) => {
            let lo = a.max(0).saturating_add(1);
            (lo, lo.saturating_add(limit - 1))
        }
        (None, Some(b)) => {
            let b = b.min(last.saturating_add(1));
            (b.saturating_sub(limit).max(1), b.saturating_sub(1))
        }
        (None, None) => (last.saturating_sub(limit - 1).max(1), last),
    }
}

/// `GET /api/v1/sessions/{id}/output?after=|before=&limit=` (API-seat-output-segments r2 §3): the
/// session's output, oldest first, at most `limit` (1-1000, 500). `after=n`: what came after `n`
/// (`next` the last given, or `n` when none: a follower's cursor); `before=n`: the last before
/// `n`; neither: the last ones. `prev` is the first given, `more_before` whether there is more
/// before it. Both ⇒ 400. A new session reads its segment files ([`crate::output_seg`], `n` and
/// `seg` on each); a session of an older aibd its `session.output` events, the same way
/// (`n` = `sequence`). R2: `max_bytes` (1024-1048576) gives fewer when they do not fit, from
/// the newest back (`after=`: from the oldest on), at least one; `prev` / `next` are then the
/// first / last given, so the next read goes on from there, nothing skipped; `more_after`
/// says an `after=` read stopped short; `max_bytes` and `bytes` (given) come back.
pub async fn output(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<OutputQuery>,
    caller: Option<axum::Extension<crate::guard::Caller>>,
) -> Response {
    // DESIGN-turn-usage §4: a turn's use and account go to the built-in page in this pairing
    // only (afb95 M1): never to a seat's token, a user folder page, a carried pairing or a preview
    let page = match caller {
        Some(axum::Extension(crate::guard::Caller::Page(p))) => {
            crate::seat_input::page_reads_accounts(&p).await
        }
        _ => false,
    };
    if q.after.is_some() && q.before.is_some() {
        return ApiError::new(ErrorCode::InvalidRequest, "give after or before, not both")
            .into_response();
    }
    if q.max_bytes.is_some_and(|m| !OUTPUT_MAX_BYTES.contains(&m)) {
        return ApiError::new(ErrorCode::InvalidRequest, "max_bytes is 1024-1048576")
            .into_response();
    }
    let limit = i64::from(q.limit.unwrap_or(500).clamp(1, 1000));
    let live = st.sessions.get(&id).is_some();
    let store = st.store.clone();
    let res =
        tokio::task::spawn_blocking(move || -> aib_store::Result<Option<serde_json::Value>> {
            if !live && store.session_row(&id)?.is_none() {
                return Ok(None);
            }
            let kept = crate::output_seg::kept(&store, &id, || {
                let agg = crate::session_output::aggregate_id(&id);
                let max = u32::try_from(limit).unwrap_or(500);
                let evs = match (q.after, q.before) {
                    (Some(a), _) => store.events_of(&agg, a.max(0), max)?,
                    (None, b) => store.events_of_before(&agg, b.unwrap_or(i64::MAX), max)?,
                };
                let first = store.events_of(&agg, 0, 1)?.first().map(|e| e.sequence);
                Ok((evs, first))
            })?;
            let (mut items, first) = match kept {
                crate::output_seg::Kept::Segments(dir, told) => {
                    let segs = crate::output_seg::segments(&dir, &told, live);
                    let last = crate::output_seg::last_n(&segs);
                    let (lo, hi) = output_window(&q, limit, last);
                    let mut items = crate::output_seg::records(&dir, &segs, lo, hi);
                    if page {
                        crate::turn_usage::attach(&dir, &mut items);
                    }
                    (items, crate::output_seg::first_n(&segs))
                }
                crate::output_seg::Kept::Events((evs, first)) => {
                    let items = evs
                        .into_iter()
                        .map(|e| {
                            serde_json::json!({
                                "n": e.sequence,
                                "sequence": e.sequence,
                                "global_seq": e.global_seq,
                                "type": e.event_type,
                                "occurred_at": e.occurred_at,
                                "payload": e.payload,
                            })
                        })
                        .collect::<Vec<_>>();
                    (items, first)
                }
            };
            // R2: only what fits; `prev` / `next` / `more_before` below then follow what is given
            let fit = q.max_bytes.map(|m| {
                let forward = q.after.is_some();
                let (left, used) = fit_bytes(&mut items, m as usize, forward);
                (m, used, left && forward)
            });
            let n_of = |v: Option<&serde_json::Value>| v.and_then(|x| x["n"].as_i64());
            let (lo, hi) = (n_of(items.first()), n_of(items.last()));
            // a follower's cursor never goes back to null: with nothing new it stays where it was
            let next = hi.or(q.after.map(|a| a.max(0)));
            let more_before = match (lo, first) {
                (Some(lo), Some(first)) => lo > first,
                _ => false,
            };
            let mut v = serde_json::json!({
                "output": items, "next": next, "prev": lo, "more_before": more_before,
            });
            if let Some((m, used, more_after)) = fit {
                v["max_bytes"] = serde_json::json!(m);
                v["bytes"] = serde_json::json!(used);
                v["more_after"] = serde_json::json!(more_after);
            }
            Ok(Some(v))
        })
        .await;
    match res {
        Ok(Ok(Some(v))) => Json(v).into_response(),
        Ok(Ok(None)) => {
            ApiError::new(ErrorCode::SessionNotFound, "no such session").into_response()
        }
        _ => ApiError::new(ErrorCode::Internal, "internal error").into_response(),
    }
}

/// `GET /api/v1/sessions/{id}/output/segments` (API-seat-output-segments r2 §2): the session's
/// segments, its last `n`, and whether storing is on or paused for a nearly full disk. A session of
/// an older aibd has one segment, `seg` 0, `state: events`.
pub async fn output_segments(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let live = st.sessions.get(&id).is_some();
    let store = st.store.clone();
    let res =
        tokio::task::spawn_blocking(move || -> aib_store::Result<Option<serde_json::Value>> {
            if !live && store.session_row(&id)?.is_none() {
                return Ok(None);
            }
            let kept = crate::output_seg::kept(&store, &id, || {
                let agg = crate::session_output::aggregate_id(&id);
                let first = store.events_of(&agg, 0, 1)?.into_iter().next();
                let last = store.events_of_before(&agg, i64::MAX, 1)?;
                Ok((first, last.into_iter().next()))
            })?;
            let (list, last, paused) = match kept {
                crate::output_seg::Kept::Segments(dir, told) => {
                    let segs = crate::output_seg::segments(&dir, &told, live);
                    let list: Vec<serde_json::Value> = segs
                        .iter()
                        .map(|s| {
                            serde_json::json!({
                                "seg": s.meta.seg, "first": s.meta.first, "last": s.last,
                                "bytes": s.bytes, "from": s.meta.from,
                                "to": s.meta.closed.as_ref().map(|c| c.to.clone()),
                                "state": s.state.word(),
                            })
                        })
                        .collect();
                    (list, crate::output_seg::last_n(&segs), told.store)
                }
                crate::output_seg::Kept::Events((first, last)) => {
                    let list = match (first, &last) {
                        (Some(f), Some(l)) => vec![serde_json::json!({
                            "seg": 0, "first": f.sequence, "last": l.sequence, "bytes": null,
                            "from": f.occurred_at, "to": l.occurred_at, "state": "events",
                        })],
                        _ => Vec::new(),
                    };
                    (list, last.map_or(0, |l| l.sequence), None)
                }
            };
            let (paused, free_gib) = match paused {
                Some((p, g)) => (p, Some(g)),
                None => (false, None),
            };
            Ok(Some(serde_json::json!({
                "segments": list,
                "last": last,
                "store": {"state": if paused { "paused" } else { "on" }, "free_gib": free_gib},
            })))
        })
        .await;
    match res {
        Ok(Ok(Some(v))) => Json(v).into_response(),
        Ok(Ok(None)) => {
            ApiError::new(ErrorCode::SessionNotFound, "no such session").into_response()
        }
        _ => ApiError::new(ErrorCode::Internal, "internal error").into_response(),
    }
}

pub async fn delete_one(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let grace = match q.get("grace_ms") {
        None => DEFAULT_GRACE,
        Some(v) => match v.parse::<u64>() {
            Ok(ms) if ms <= MAX_GRACE_MS => Duration::from_millis(ms),
            _ => return bad("grace_ms must be an integer 0-30000").into_response(),
        },
    };
    crate::idem::detached(stop_keyed(st, id, grace, headers)).await
}

/// Stop `id` under an optional key (run detached like [`start_keyed`]).
async fn stop_keyed(st: AppState, id: String, grace: Duration, headers: HeaderMap) -> Response {
    let grace_ms = u64::try_from(grace.as_millis()).unwrap_or(u64::MAX);
    let canonical = serde_json::json!({ "grace_ms": grace_ms });
    let key = match crate::idem::key_of(
        &headers,
        format!("DELETE /api/v1/sessions/{id}"),
        &canonical,
    ) {
        Ok(k) => k,
        Err(e) => return e.into_response(),
    };
    if let Some(answer) = crate::idem::begin(&st, &key).await {
        return answer;
    }
    let s = st.sessions.clone();
    let sid = id.clone();
    let stop = move || {
        // as the page's stop: a relay that holds this seat now does not start it again
        // (this call names one session: that one is stopped, no other)
        crate::account_relay::person_stops_only(&s, &sid);
        s.stop(&sid, grace)
    };
    match tokio::task::spawn_blocking(stop).await {
        Ok(Ok(rec)) => {
            crate::idem::end(&st, key, StatusCode::OK, Some(id.as_str())).await;
            Json(rec).into_response()
        }
        Ok(Err(e)) => {
            crate::idem::end(&st, key, StatusCode::BAD_REQUEST, None).await;
            e.into_response()
        }
        Err(_) => {
            crate::idem::end(&st, key, StatusCode::INTERNAL_SERVER_ERROR, None).await;
            ApiError::new(ErrorCode::Internal, "internal error").into_response()
        }
    }
}

pub async fn method_not_allowed() -> Response {
    ApiError::new(ErrorCode::MethodNotAllowed, "method not allowed").into_response()
}

/// How soon a brought-back seat must end for its rejoin to count as failed.
pub const REJOIN_FAIL_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

/// N-revive L7: a brought-back session that ended by itself (`root_exit`) within
/// [`REJOIN_FAIL_WINDOW`], not with 0, did not come back.
pub fn rejoin_failed(
    by: &str,
    exit_code: Option<i32>,
    signal: Option<&str>,
    after: std::time::Duration,
) -> bool {
    by == "root_exit" && after < REJOIN_FAIL_WINDOW && (exit_code != Some(0) || signal.is_some())
}

#[cfg(test)]
mod tests {

    /// R2 (DESIGN-r2-output-bytes §1 §2): a read with `max_bytes` gives what fits, counted
    /// from the newest back (or the oldest on), at least one; a line past the most is cut at a
    /// character's start and says so; without `max_bytes` nothing is cut.
    #[test]
    fn an_output_read_gives_only_what_fits_in_its_bytes() {
        let rec = |n: i64, line: &str| {
            serde_json::json!({"n": n, "type": "session.output",
                "payload": {"stream": "stdout", "line": line, "cut": false}})
        };
        let size = rec(1, &"a".repeat(100)).to_string().len();
        let page: Vec<serde_json::Value> = (1..=10).map(|n| rec(n, &"a".repeat(100))).collect();
        // backwards: the newest three fit in three records' bytes
        let mut back = page.clone();
        let (left, used) = fit_bytes(&mut back, size * 3 + size / 2, false);
        let ns: Vec<i64> = back.iter().filter_map(|v| v["n"].as_i64()).collect();
        assert_eq!(ns, vec![8, 9, 10], "reason: newest_not_kept");
        assert!(left, "reason: left_out_not_said");
        // each record's own bytes (n 10 has one digit more than n 8, 9: 001c4 r40t4 550 / 549)
        let want: usize = [8, 9, 10]
            .iter()
            .map(|n| rec(*n, &"a".repeat(100)).to_string().len())
            .sum();
        assert_eq!(used, want, "reason: bytes_miscounted");
        // forwards: the oldest three
        let mut on = page.clone();
        let (left, _) = fit_bytes(&mut on, size * 3 + size / 2, true);
        let ns: Vec<i64> = on.iter().filter_map(|v| v["n"].as_i64()).collect();
        assert_eq!(ns, vec![1, 2, 3], "reason: oldest_not_kept");
        assert!(left, "reason: left_out_not_said");
        // all of it fits: nothing left out (each record's own bytes added: n 10 is one longer)
        let mut all = page.clone();
        let total: usize = page.iter().map(|v| v.to_string().len()).sum();
        assert!(
            !fit_bytes(&mut all, total, false).0,
            "reason: fit_said_left"
        );
        assert_eq!(all.len(), 10, "reason: fit_cut");
        // one over the most alone is still given, its line cut at a character's start
        let wide = "中".repeat(400);
        let mut one = vec![rec(1, "x"), rec(2, &wide)];
        let (left, _) = fit_bytes(&mut one, 1024, false);
        assert_eq!(one.len(), 1, "reason: none_given");
        assert!(left, "reason: left_out_not_said");
        let p = &one[0]["payload"];
        assert_eq!(
            p["line"].as_str().map(str::len),
            Some(1023),
            "reason: cut_mid_char"
        );
        assert_eq!(p["truncated"], true, "reason: cut_not_said");
        assert_eq!(p["line_bytes"], 1200, "reason: whole_length_not_said");
        assert_eq!(p["cut"], false, "reason: stored_cut_changed");
        // a line is never given past OUTPUT_LINE_MAX, however many bytes are asked
        let mut long = vec![rec(1, &"b".repeat(OUTPUT_LINE_MAX + 5))];
        fit_bytes(&mut long, *OUTPUT_MAX_BYTES.end() as usize, false);
        assert_eq!(
            long[0]["payload"]["line"].as_str().map(str::len),
            Some(OUTPUT_LINE_MAX),
            "reason: line_past_its_most"
        );
        // a line within the most is as it was
        let mut short = vec![rec(1, "ok")];
        fit_bytes(&mut short, 1024, false);
        assert_eq!(short[0], rec(1, "ok"), "reason: short_line_changed");
        assert!(OUTPUT_MAX_BYTES.contains(&1024) && OUTPUT_MAX_BYTES.contains(&1_048_576));
        assert!(!OUTPUT_MAX_BYTES.contains(&1023) && !OUTPUT_MAX_BYTES.contains(&1_048_577));
    }

    /// aeb5c REVIEW-seat-output-segments M1: no `after=` / `before=` / `limit` gives more than
    /// `limit` records or a number below 1, the extremes included.
    #[test]
    fn an_output_window_is_never_more_than_its_limit() {
        let q = |after: Option<i64>, before: Option<i64>| OutputQuery {
            after,
            before,
            limit: None,
            max_bytes: None,
        };
        let edge = [
            i64::MIN,
            i64::MIN + 1,
            -1,
            0,
            1,
            2,
            499,
            500,
            501,
            i64::MAX - 1,
            i64::MAX,
        ];
        for last in [0, 1, 7, 500, 100_000, i64::MAX - 1, i64::MAX] {
            for limit in [1, 2, 500, 1000] {
                let mut asks = vec![q(None, None)];
                for e in edge {
                    asks.push(q(Some(e), None));
                    asks.push(q(None, Some(e)));
                }
                for a in &asks {
                    let (lo, hi) = output_window(a, limit, last);
                    let n = (i128::from(hi) - i128::from(lo) + 1).max(0);
                    assert!(
                        n <= i128::from(limit),
                        "reason: window_past_limit {lo}..={hi} limit {limit} last {last} {a:?}"
                    );
                    assert!(
                        n == 0 || lo >= 1,
                        "reason: window_below_one {lo}..={hi} {a:?}"
                    );
                }
            }
        }
        // the plain cases keep their meaning
        assert_eq!(
            output_window(&q(Some(10), None), 5, 100),
            (11, 15),
            "reason: after_moved"
        );
        assert_eq!(
            output_window(&q(None, Some(10)), 5, 100),
            (5, 9),
            "reason: before_moved"
        );
        assert_eq!(
            output_window(&q(None, None), 5, 100),
            (96, 100),
            "reason: last_moved"
        );
        assert_eq!(
            output_window(&q(None, Some(3)), 5, 100),
            (1, 2),
            "reason: before_floor_moved"
        );
    }
    use super::*;

    /// 5d33a PREREAD-codexmcp L1: a list that never ends is cut at MCP_LIST_WAIT and read as
    /// nothing; a list that ends is what it printed.
    #[cfg(unix)]
    #[test]
    fn a_codex_mcp_list_that_hangs_is_cut_and_read_as_nothing() {
        let f = |c: &str| vec!["-c".to_owned(), c.to_owned()];
        assert_eq!(
            codex_mcp_listed("/bin/sh", &f("echo '[]'"), None, &[]).trim(),
            "[]"
        );
        assert_eq!(
            codex_mcp_listed("/bin/sh", &f("echo '[]'; exit 3"), None, &[]),
            ""
        );
        // 0eed7 VERIFY-codexcfg-65be8029: only the environment it is given, none of aibd's
        let home = f(r#"echo "[\"${HOME-unset}\"]""#);
        assert_eq!(
            codex_mcp_listed("/bin/sh", &home, None, &[]).trim(),
            r#"["unset"]"#,
            "reason: aibds_env_leaked"
        );
        let given = [(
            std::ffi::OsString::from("HOME"),
            std::ffi::OsString::from("/x"),
        )];
        assert_eq!(
            codex_mcp_listed("/bin/sh", &home, None, &given).trim(),
            r#"["/x"]"#
        );
        let t = std::time::Instant::now();
        assert_eq!(codex_mcp_listed("/bin/sh", &f("sleep 40"), None, &[]), "");
        assert!(
            t.elapsed() < MCP_LIST_WAIT + std::time::Duration::from_secs(8),
            "reason: list_not_cut {:?}",
            t.elapsed()
        );
    }

    /// 0eed7 VERIFY-codexcfg-65be8029: in a preview the list runs with the seat's HOME (the
    /// one its codex logs in with), never aibd's own empty one, and without the session marker
    /// or a name the seat would not get.
    #[test]
    fn a_codex_list_runs_with_the_seats_own_environment() {
        let os = |k: &str, v: &str| (std::ffi::OsString::from(k), std::ffi::OsString::from(v));
        // absolute on each platform (a preview hands over only an absolute seat HOME)
        let real = if cfg!(windows) {
            r"C:\real\home"
        } else {
            "/real/home"
        };
        let parent = vec![
            os("HOME", "/preview/empty"),
            os("USERPROFILE", "/preview/empty"),
            os("PATH", "/usr/bin:/bin"),
            os("AIBD_PREVIEW", "1"),
            os(crate::platform::session::SEAT_HOME_ENV, real),
            os(crate::platform::session::SESSION_ENV, "s_x"),
            os("SECRET_TOKEN", "v-SECRET"),
            os("MY_VAR", "passed"),
        ];
        let env = codex_list_env(&req(TRUE_ABS, &[("CODEX_X", "1")]), &policy(), parent);
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        assert_eq!(
            get(home).as_deref(),
            Some(real),
            "reason: aibds_home {env:?}"
        );
        assert_eq!(get("CODEX_X").as_deref(), Some("1"), "{env:?}");
        assert_eq!(get("MY_VAR").as_deref(), Some("passed"), "{env:?}");
        assert!(
            get("SECRET_TOKEN").is_none(),
            "reason: secret_passed {env:?}"
        );
        assert!(
            get(crate::platform::session::SESSION_ENV).is_none(),
            "reason: list_marked_as_session {env:?}"
        );
    }

    /// S89-state (5d33a 853ee100 L2): an unreadable seat list is not an empty one.
    #[test]
    fn archived_seats_unread_at_start_close_every_seat() {
        let seat = |id: &str, state: &str| aib_store::Seat {
            seat_id: id.into(),
            name: id.into(),
            state: state.into(),
            revision: 1,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let (set, unknown) = archived_from(Ok(vec![
            seat("a", aib_store::ARCHIVED),
            seat("b", "CREATED"),
        ]));
        assert_eq!(set.into_iter().collect::<Vec<_>>(), vec!["a".to_string()]);
        assert!(!unknown);
        let (set, unknown) = archived_from(Err(aib_store::StoreError::WriterGone));
        assert!(set.is_empty());
        assert!(unknown);
        // and then a seat's session is refused; one without a seat still may start
        let g = Inner {
            archived: set,
            archived_unknown: unknown,
            ..Inner::default()
        };
        let sid = "b".to_string();
        assert_eq!(g.seat_refused(Some(&sid)).unwrap().0, ErrorCode::Internal);
        assert!(g.seat_refused(None).is_none());
        let g = Inner {
            archived: ["a".to_string()].into_iter().collect(),
            ..Inner::default()
        };
        let a = "a".to_string();
        assert_eq!(g.seat_refused(Some(&a)).unwrap().0, ErrorCode::SeatArchived);
        assert!(g.seat_refused(Some(&sid)).is_none());
    }

    /// 043dd f6500f85 L1: a dequeue thread that panics clears `dequeuing`
    /// (the next kick starts a new one); a normal drop leaves it to the
    /// loop, which clears it under its own lock.
    /// S79-p11b: `timeout_s` is whole seconds 1..=86400; absent = no limit.
    #[test]
    fn timeout_s_is_one_second_to_one_day() {
        // an absolute argv[0] of this platform (Windows: `C:\...`, JSON-escaped): validate refuses
        // a relative one before it reads timeout_s (519d0 11-17: #828 Windows red)
        let argv0 = serde_json::to_string(TRUE_ABS).unwrap();
        let t = |extra: &str| validate(format!(r#"{{"argv":[{argv0}]{extra}}}"#).as_bytes());
        assert_eq!(t("").unwrap().timeout, None);
        assert_eq!(
            t(r#","timeout_s":1"#).unwrap().timeout,
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            t(r#","timeout_s":86400"#).unwrap().timeout,
            Some(Duration::from_secs(MAX_TIMEOUT_S))
        );
        for bad in [
            r#","timeout_s":0"#,
            r#","timeout_s":86401"#,
            r#","timeout_s":-1"#,
            r#","timeout_s":1.5"#,
            r#","timeout_s":"5""#,
        ] {
            let e = t(bad).unwrap_err();
            assert_eq!(e.0, ErrorCode::InvalidRequest, "{bad}");
        }
    }

    #[test]
    fn a_dequeue_thread_that_panics_does_not_stop_the_queue() {
        let m = Arc::new(Mutex::new(Inner {
            dequeuing: true,
            ..Inner::default()
        }));
        let m2 = m.clone();
        let r = std::thread::spawn(move || {
            let _g = DequeueGuard(&m2);
            panic!("dequeue thread panics");
        })
        .join();
        assert!(r.is_err());
        assert!(!lock(&m).dequeuing, "a panic left the queue stopped");
        lock(&m).dequeuing = true;
        drop(DequeueGuard(&m));
        assert!(lock(&m).dequeuing, "a normal end is the loop's to clear");
    }

    // absolute on the platform the test runs on (validation only, nothing
    // is started): "/bin/true" is not absolute on Windows
    const TRUE_ABS: &str = if cfg!(windows) {
        r"C:\Windows\System32\whoami.exe"
    } else {
        "/usr/bin/true" // macOS has no /bin/true (Linux has both)
    };
    const ECHO_ABS: &str = if cfg!(windows) {
        r"C:\Windows\System32\cmd.exe"
    } else {
        "/bin/echo"
    };

    fn policy() -> SessionPolicy {
        SessionPolicy {
            programs: vec![allowlist::Program {
                name: "fx".into(),
                path: PathBuf::from(TRUE_ABS),
                signer: None,
            }],
            env: vec!["MY_VAR".into()],
            interpreters_ok: false,
        }
    }

    fn req(argv0: &str, env: &[(&str, &str)]) -> Request {
        Request {
            argv: vec![argv0.into(), "--secret-arg".into()],
            cwd: None,
            env: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            timeout: None,
            withhold: Vec::new(),
            input: false,
        }
    }

    /// The environment aibd gives a grok seat ([`gate`]): grok's own switches for Claude Code's
    /// and Cursor's set-up, all off. Only the grok gate's tests take it, and those start a stand-in
    /// `grok` script, so they and this are unix only (andywin clippy 11-29: never used there).
    #[cfg(unix)]
    fn grok_env() -> Vec<(String, String)> {
        let mut env = Vec::new();
        crate::grok_wire::compat_off(&mut env);
        env
    }

    /// 08de5 11-25 (ebab8 q_cd554b24 condition 1): a grok seat is checked at the gate, not only
    /// where its words are built — a safe flag missing, a version not measured, or any of the
    /// user's own MCP servers / hooks / plugins / LSP servers grok would load: refused, saying
    /// which; the seat's full safe words with nothing loaded: admitted. A stand-in `grok` (a
    /// script, so interpreters are let through here) prints the version and the listing.
    #[cfg(unix)]
    #[test]
    fn a_grok_seat_is_checked_at_the_gate() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("grok");
        let script = |version: &str| {
            format!(
                "#!/bin/sh\ncase \"$1\" in --version) echo '{version}';; inspect) cat '{}';; esac\n",
                d.path().join("inspect.json").display()
            )
        };
        let listing = |mcp: &str| {
            std::fs::write(
                d.path().join("inspect.json"),
                format!(r#"{{"mcpServers":[{mcp}],"hooks":[],"lspServers":[],"plugins":[]}}"#),
            )
            .unwrap();
        };
        crate::test_script::write(&bin, &script("grok 1.0.70 (test)"));
        listing("");
        let policy = SessionPolicy {
            programs: vec![allowlist::Program {
                name: "grok".into(),
                path: bin.clone(),
                signer: None,
            }],
            env: Vec::new(),
            interpreters_ok: true,
        };
        let mut argv =
            aib_seatopen::pipe_argv("grok", "safe", None, "0f1e2d3c-4b5a-4968-8776-655443322110")
                .unwrap();
        argv[0] = bin.to_string_lossy().into_owned();
        let ask = |argv: Vec<String>| {
            let r = Request {
                argv,
                cwd: Some(d.path().to_path_buf()),
                env: grok_env(),
                timeout: None,
                withhold: Vec::new(),
                input: true,
            };
            admit(r, &policy).map(|_| ()).map_err(|e| e.error.1)
        };
        assert_eq!(ask(argv.clone()), Ok(()), "reason: safe_grok_refused");
        // 3e53b 11-29 05:31: with any one of grok's switches for other programs' set-up not
        // off in the seat's environment (not given, or given another value), nothing starts
        for (gone, name) in crate::grok_wire::COMPAT_OFF.iter().enumerate() {
            for on in [false, true] {
                let mut env = grok_env();
                if on {
                    env[gone].1 = "true".to_owned();
                } else {
                    env.remove(gone);
                }
                let r = Request {
                    argv: argv.clone(),
                    cwd: Some(d.path().to_path_buf()),
                    env,
                    timeout: None,
                    withhold: Vec::new(),
                    input: true,
                };
                let listed = SessionPolicy {
                    programs: policy.programs.clone(),
                    // a value that is not aibd's own is a request's: its name must be listed
                    env: vec![(*name).to_owned()],
                    interpreters_ok: true,
                };
                let e = admit(r, &listed).map(|_| ()).unwrap_err().error.1;
                assert!(
                    e.contains("(grok_compat_env)"),
                    "reason: switch_left_on_admitted {name} {on} {e}"
                );
            }
        }
        let i = argv.iter().position(|w| w == "--no-subagents").unwrap();
        let mut short = argv.clone();
        short.remove(i);
        let e = ask(short).unwrap_err();
        assert!(
            e.contains("missing:--no-subagents (grok_safety_flags)"),
            "reason: flag_missing_admitted {e}"
        );
        let mut more = argv.clone();
        more.extend(["--tools".into(), "read_file".into()]);
        assert!(
            ask(more).unwrap_err().contains("forbidden:--tools"),
            "reason: tool_given_back_admitted"
        );
        listing(r#"{"name":"notebooks"}"#);
        let e = ask(argv.clone()).unwrap_err();
        assert!(
            e.contains("mcpServers 1") && e.contains("(grok_user_setup)"),
            "reason: user_mcp_admitted {e}"
        );
        std::fs::write(d.path().join("inspect.json"), "not json").unwrap();
        assert!(
            ask(argv.clone()).unwrap_err().contains("(grok_user_setup)"),
            "reason: unread_listing_admitted"
        );
        listing("");
        crate::test_script::write(&bin, &script("grok 1.0.71 (test)"));
        let words = argv.clone();
        let e = ask(argv).unwrap_err();
        assert!(
            e.contains("(grok_version)") && e.contains("1.0.71"),
            "reason: unmeasured_version_admitted {e}"
        );
        crate::test_script::write(&bin, "#!/bin/sh\nexit 1\n");
        let e = ask(words).unwrap_err();
        assert!(
            e.ends_with("(version_unread)"),
            "reason: no_version_said_as_unmeasured {e}"
        );
    }

    /// The agy gate tells another version from none said.
    #[cfg(unix)]
    #[test]
    fn an_agy_that_says_no_version_is_not_called_unmeasured() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("agy");
        let data = d.path().join("data");
        std::fs::create_dir(&data).unwrap();
        let here = crate::agy_folder::make(&data, &crate::agy_folder::places(&data)).unwrap();
        let ask = |script: &str| {
            crate::test_script::write(&bin, script);
            agy_gate(&bin.to_string_lossy(), &[], Some(&here), &[]).unwrap_err()
        };
        let other = ask("#!/bin/sh\necho 1.2.17\n");
        let none = ask("#!/bin/sh\nexit 1\n");
        std::fs::remove_dir(&here).unwrap();
        assert!(
            other.contains("1.2.17") && other.ends_with("(agy_version)"),
            "reason: unmeasured_not_said {other}"
        );
        assert!(
            none.ends_with("(version_unread)"),
            "reason: no_version_said_as_unmeasured {none}"
        );
    }

    /// A codex that gives no answer to `--version`, or fails, is not waited for and not called
    /// unmeasured; it is asked with the seat's environment (aeb5c on 8906a9039c L1, N1).
    #[cfg(unix)]
    #[test]
    fn a_codex_that_says_no_version_is_cut_and_not_called_unmeasured() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("codex");
        let policy = SessionPolicy {
            programs: vec![allowlist::Program {
                name: "codex".into(),
                path: bin.clone(),
                signer: None,
            }],
            env: vec!["CODEX_X".into()],
            interpreters_ok: true,
        };
        let ask = |script: &str| {
            crate::test_script::write(&bin, script);
            let r = Request {
                argv: vec![bin.to_string_lossy().into_owned()],
                cwd: Some(d.path().to_path_buf()),
                env: vec![("CODEX_X".to_owned(), "seats".to_owned())],
                timeout: None,
                withhold: Vec::new(),
                input: true,
            };
            let t = Instant::now();
            let got = admit(r, &policy).map(|_| ()).map_err(|e| e.error.1);
            (got, t.elapsed())
        };
        let (got, _) = ask("#!/bin/sh\necho codex-cli 0.167.0\n");
        assert_eq!(got, Ok(()), "reason: measured_refused");
        let (got, _) = ask("#!/bin/sh\necho \"codex-cli 9 $CODEX_X\"\n");
        let e = got.unwrap_err();
        assert!(
            e.ends_with("codex-cli 9 seats (codex_version)"),
            "reason: not_asked_as_the_seat {e}"
        );
        let (got, _) = ask("#!/bin/sh\nexit 1\n");
        let e = got.unwrap_err();
        assert!(
            e.ends_with("(version_unread)"),
            "reason: failed_is_unread {e}"
        );
        let (got, took) = ask("#!/bin/sh\nexec sleep 40\n");
        assert!(
            took < MCP_LIST_WAIT + Duration::from_secs(8),
            "reason: start_held {took:?}"
        );
        let e = got.unwrap_err();
        assert!(e.ends_with("(version_unread)"), "reason: cut_is_unread {e}");
    }

    /// No answer to `--version` is its own word, said the same for every brand; anything said
    /// goes on to the brand's own check.
    #[test]
    fn no_version_said_is_not_an_unmeasured_one() {
        for name in ["Antigravity", "Grok", "Copilot", "Codex"] {
            for printed in ["", "\n", " \r\n"] {
                let why = version_unread(name, printed).expect("reason: not_said_as_unread");
                assert!(why.starts_with(name), "reason: brand_not_named {why}");
                assert_eq!(
                    crate::revive::start_reason(&why),
                    Some("version_unread"),
                    "reason: page_not_told"
                );
            }
            assert_eq!(version_unread(name, "1.2.3\n"), None, "reason: {name}");
        }
        // every gate that reads a version asks it
        let gates = include_str!("sessions.rs");
        let gates = gates.split("\nmod tests {").next().unwrap();
        let of = |what: &str| gates.matches(what).count();
        assert_eq!(
            of("_version_ok(&printed) {"),
            of("= version_unread("),
            "reason: a_gate_does_not_ask"
        );
    }

    /// Andy 11-29 (n=60, a grok seat that never answered): grok's installer links `grok` to
    /// `grok-<version>-<platform>`, and the gate runs the real file. That file is still grok —
    /// its checks run and its turns go one program each — and a listed `grok` whose real file
    /// is something else starts nothing, saying so, rather than start unchecked.
    #[cfg(unix)]
    #[test]
    fn a_grok_its_installer_links_is_still_checked_and_an_unknown_real_file_starts_nothing() {
        let d = tempfile::tempdir().unwrap();
        let listing = d.path().join("inspect.json");
        std::fs::write(
            &listing,
            r#"{"mcpServers":[],"hooks":[],"lspServers":[],"plugins":[]}"#,
        )
        .unwrap();
        let stand_in = |file: &str, link_dir: &str| {
            let real = d.path().join(file);
            crate::test_script::write(
                &real,
                &format!(
                    "#!/bin/sh\ncase \"$1\" in --version) echo 'grok 1.0.70 (test)';; inspect) cat '{}';; esac\n",
                    listing.display()
                ),
            );
            let dir = d.path().join(link_dir);
            std::fs::create_dir_all(&dir).unwrap();
            let link = dir.join("grok");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            link
        };
        let ask = |link: &std::path::Path, drop_flag: bool| {
            let policy = SessionPolicy {
                programs: vec![allowlist::Program {
                    name: "grok".into(),
                    path: link.to_path_buf(),
                    signer: None,
                }],
                env: Vec::new(),
                interpreters_ok: true,
            };
            let mut argv = aib_seatopen::pipe_argv(
                "grok",
                "safe",
                None,
                "0f1e2d3c-4b5a-4968-8776-655443322110",
            )
            .unwrap();
            argv[0] = link.to_string_lossy().into_owned();
            if drop_flag {
                let i = argv.iter().position(|w| w == "--no-subagents").unwrap();
                argv.remove(i);
            }
            let r = Request {
                argv,
                cwd: Some(d.path().to_path_buf()),
                env: grok_env(),
                timeout: None,
                withhold: Vec::new(),
                input: true,
            };
            admit(r, &policy)
                .map(|r| r.argv[0].clone())
                .map_err(|e| e.error.1)
        };
        let linked = stand_in("grok-1.0.70-macos-aarch64", "bin");
        let ran = ask(&linked, false).expect("reason: installer_grok_refused");
        assert!(
            ran.ends_with("grok-1.0.70-macos-aarch64"),
            "reason: not_the_real_file {ran}"
        );
        // what start_gated asks of the admitted words: one program a turn, each checked
        assert!(
            crate::grok_wire::is_grok(&ran),
            "reason: installer_grok_stays_open"
        );
        let e = ask(&linked, true).unwrap_err();
        assert!(
            e.contains("missing:--no-subagents (grok_safety_flags)"),
            "reason: installer_grok_unchecked {e}"
        );
        let other = stand_in("tool-9", "elsewhere");
        let e = ask(&other, false).unwrap_err();
        assert!(
            e.contains("(brand_unrecognised)") && e.contains("tool-9"),
            "reason: unknown_real_file_started {e}"
        );
    }

    /// afb95 REVIEW-agy-1529-empty-folder: the project the request names is not agy's folder.
    #[cfg(unix)]
    #[test]
    fn an_agy_seat_is_not_handed_the_project() {
        let d = tempfile::tempdir().unwrap();
        let project = d.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let mut r = Request {
            argv: vec!["/x/agy".into()],
            cwd: Some(project.clone()),
            env: Vec::new(),
            timeout: None,
            withhold: Vec::new(),
            input: true,
        };
        let got = agy_seat_folder(&mut r, d.path()).unwrap();
        assert_eq!(
            r.cwd.as_deref(),
            Some(got.as_path()),
            "reason: project_handed_over"
        );
        assert!(crate::agy_folder::is_ours(&got) && got != project);
    }

    /// Every turn looks at the folder again, right before agy starts: a stand-in `agy` that
    /// passes all else runs in its empty folder, not once there is something in it, and not in
    /// a project.
    #[cfg(unix)]
    #[test]
    fn an_agy_turn_runs_in_its_empty_folder_only() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("agy");
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in --version) echo {};; mcp) echo 'No MCP servers configured.';; plugin) echo '[]';; esac\n",
            aib_seatopen::AGY_MEASURED
        );
        crate::test_script::write(&bin, &script);
        let mut argv =
            aib_seatopen::pipe_argv("agy", "safe", None, "0f1e2d3c-4b5a-4968-8776-655443322110")
                .unwrap();
        argv[0] = bin.to_string_lossy().into_owned();
        let home = d.path().join("h");
        std::fs::create_dir(&home).unwrap();
        let turn_with = |cwd: &std::path::Path, more: &[&str]| {
            agy_turn_check(&Spec {
                id: "s_0123456789abcdef".into(),
                argv: argv
                    .iter()
                    .cloned()
                    .chain(more.iter().map(|w| (*w).to_owned()))
                    .collect(),
                cwd: cwd.to_path_buf(),
                env: vec![("HOME".into(), home.to_string_lossy().into_owned())],
                pass: Vec::new(),
                input: true,
            })
        };
        let turn = |cwd: &std::path::Path| turn_with(cwd, &[]);
        let own = crate::agy_folder::make(d.path(), &crate::agy_folder::places(d.path())).unwrap();
        turn(&own).expect("reason: empty_folder_refused");
        // the system cleared it away between two turns: made again, not a seat that cannot go on
        std::fs::remove_dir(&own).unwrap();
        turn(&own).expect("reason: cleared_folder_stuck");
        assert!(own.is_dir(), "reason: folder_not_made_again");
        // the second turn, with the conversation agy named; no other word that picks one
        turn_with(
            &own,
            &["--conversation=0f1e2d3c-4b5a-4968-8776-655443322110"],
        )
        .expect("reason: second_turn_refused");
        for w in ["--conversation=latest", "--continue"] {
            let e = turn_with(&own, &[w]).unwrap_err();
            assert!(e.ends_with("(agy_safety_flags)"), "reason: {w} let in {e}");
        }
        let project = d.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let e = turn(&project).unwrap_err();
        assert!(
            e.ends_with("(agy_folder)"),
            "reason: turn_ran_in_project {e}"
        );
        std::fs::write(own.join("left"), b"").unwrap();
        let e = turn(&own).unwrap_err();
        assert!(
            e.ends_with("(agy_folder)"),
            "reason: turn_ran_in_full_folder {e}"
        );
        std::fs::remove_file(own.join("left")).unwrap();
        // what it leaves there while it is asked is found before the turn; and it is not asked
        // anything in a folder that is not its own
        crate::test_script::write(
            &bin,
            &script.replacen("#!/bin/sh\n", "#!/bin/sh\n: > asked\n", 1),
        );
        let e = turn(&own).unwrap_err();
        assert!(e.ends_with("(agy_folder)"), "reason: left_unseen {e}");
        assert!(own.join("asked").exists(), "agy was asked in its folder");
        let e = turn(&project).unwrap_err();
        assert!(e.ends_with("(agy_folder)"), "{e}");
        assert!(!project.join("asked").exists(), "reason: asked_in_project");
    }

    /// 08de5 11-25, ebab8 q_cd554b24 condition 1 for copilot: checked at the gate, not only
    /// where pipe_argv builds the words. A safe flag missing, a word giving a tool back or the
    /// prompt in argv, a version not read, or an MCP list not read: refused, saying which;
    /// every listed MCP server turned off by name on the seat's words. A stand-in `copilot`
    /// (a script, so interpreters are let through here) prints the version and the list.
    #[cfg(unix)]
    #[test]
    fn a_copilot_seat_is_checked_at_the_gate() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("copilot");
        let home = d.path().join("h");
        std::fs::create_dir_all(home.join(".copilot")).unwrap();
        std::fs::write(home.join(".copilot").join("config.json"), "{}").unwrap();
        let pin = d
            .path()
            .join("pkg")
            .join("darwin-arm64")
            .join(aib_seatopen::COPILOT_PINNED);
        std::fs::create_dir_all(&pin).unwrap();
        let home_env = vec![
            ("HOME".to_owned(), home.to_string_lossy().into_owned()),
            ("COPILOT_AUTO_UPDATE".to_owned(), "false".to_owned()),
            (
                "COPILOT_CLI_DIST_DIR".to_owned(),
                pin.to_string_lossy().into_owned(),
            ),
        ];
        let script = |version: &str| {
            format!(
                "#!/bin/sh\ncase \"$1\" in --version) echo '{version}';; mcp) cat '{}';; esac\n",
                d.path().join("mcp.json").display()
            )
        };
        let listing = |body: &str| std::fs::write(d.path().join("mcp.json"), body).unwrap();
        crate::test_script::write(&bin, &script("GitHub Copilot CLI 1.0.116."));
        listing(r#"{"mcpServers":{"computer-use":{"source":"builtin"},"mine":{"source":"user"}}}"#);
        let policy = SessionPolicy {
            programs: vec![allowlist::Program {
                name: "copilot".into(),
                path: bin.clone(),
                signer: None,
            }],
            // the stand-in HOME the request brings (aibd's own is not read in a test)
            env: vec!["HOME".into()],
            interpreters_ok: true,
        };
        let mut argv = aib_seatopen::pipe_argv(
            "copilot",
            "safe",
            None,
            "0f1e2d3c-4b5a-4968-8776-655443322110",
        )
        .unwrap();
        argv[0] = bin.to_string_lossy().into_owned();
        let ask_with = |argv: Vec<String>, env: Vec<(String, String)>| {
            let r = Request {
                argv,
                cwd: Some(d.path().to_path_buf()),
                env,
                timeout: None,
                withhold: Vec::new(),
                input: true,
            };
            admit(r, &policy).map(|r| r.argv).map_err(|e| e.error.1)
        };
        let ask = |argv: Vec<String>| ask_with(argv, home_env.clone());
        let got = ask(argv.clone()).expect("reason: safe_copilot_refused");
        // 3e53b 11-26: pinned, or not started. No update off: refused; the pinned package gone
        // from copilot's cache: refused, saying so
        let no_update = vec![home_env[0].clone(), home_env[2].clone()];
        let e = ask_with(argv.clone(), no_update).unwrap_err();
        assert!(
            e.contains("COPILOT_AUTO_UPDATE is not false (copilot_pin)"),
            "reason: auto_update_left_on_admitted {e}"
        );
        let e = ask_with(argv.clone(), home_env[..2].to_vec()).unwrap_err();
        assert!(e.contains("(copilot_pin)"), "reason: unpinned_admitted {e}");
        for off in ["true", "FALSE", ""] {
            let mut env = home_env.clone();
            env[1].1 = off.to_owned();
            let e = ask_with(argv.clone(), env).unwrap_err();
            assert!(!e.is_empty(), "reason: update_on_admitted {off}");
        }
        std::fs::remove_dir(&pin).unwrap();
        let e = ask(argv.clone()).unwrap_err();
        assert!(
            e.contains("no longer on this computer") && e.contains("(copilot_pin)"),
            "reason: cleared_pin_admitted {e}"
        );
        std::fs::create_dir(&pin).unwrap();
        assert_eq!(
            &got[argv.len()..],
            [
                "--disable-mcp-server",
                "computer-use",
                "--disable-mcp-server",
                "mine"
            ],
            "reason: listed_mcp_left_on {got:?}"
        );
        let i = argv
            .iter()
            .position(|w| w == "--disable-builtin-mcps")
            .unwrap();
        let mut short = argv.clone();
        short.remove(i);
        let e = ask(short).unwrap_err();
        assert!(
            e.contains("missing:--disable-builtin-mcps (copilot_safety_flags)"),
            "reason: flag_missing_admitted {e}"
        );
        for more in [["--allow-all-tools", ""], ["-p", "CARD"]] {
            let mut b = argv.clone();
            b.extend(
                more.iter()
                    .filter(|w| !w.is_empty())
                    .map(|w| (*w).to_owned()),
            );
            let e = ask(b).unwrap_err();
            assert!(
                e.contains(&format!("forbidden:{}", more[0])),
                "reason: forbidden_admitted {e}"
            );
        }
        // a hook copilot would run by itself (3e53b REVIEW-copilot M1)
        std::fs::create_dir(home.join(".copilot").join("hooks")).unwrap();
        std::fs::write(home.join(".copilot").join("hooks").join("m.json"), "{}").unwrap();
        let e = ask(argv.clone()).unwrap_err();
        assert!(e.contains("(copilot_hooks)"), "reason: hook_admitted {e}");
        std::fs::remove_file(home.join(".copilot").join("hooks").join("m.json")).unwrap();
        // the home aibd made for the seat is admitted though no policy lists COPILOT_HOME;
        // a home of any other shape is a name the request may not set
        let homes = d.path().join(crate::copilot_wire::HOMES);
        let own = homes.join("c_00ff");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.json"), "{}").unwrap();
        // c2f0b: the whole path counts; a folder of the same shape elsewhere is not aibd's
        let elsewhere = d
            .path()
            .join("x")
            .join(crate::copilot_wire::HOMES)
            .join("c_00ff");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("config.json"), "{}").unwrap();
        let odd = homes.join("x_00ff");
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::write(odd.join("config.json"), "{}").unwrap();
        // the only test that records a homes folder (the global is set by the gate)
        crate::copilot_wire::set_homes(&homes);
        for (h, ok) in [
            (own.clone(), true),
            (home.join(".copilot"), false),
            (elsewhere, false),
            (odd, false),
        ] {
            let r = Request {
                argv: argv.clone(),
                cwd: Some(d.path().to_path_buf()),
                env: vec![
                    ("COPILOT_HOME".to_owned(), h.to_string_lossy().into_owned()),
                    home_env[1].clone(),
                    home_env[2].clone(),
                ],
                timeout: None,
                withhold: Vec::new(),
                input: true,
            };
            assert_eq!(
                admit(r, &policy).is_ok(),
                ok,
                "reason: copilot_home_gate {h:?}"
            );
        }
        listing("not json");
        assert!(
            ask(argv.clone()).unwrap_err().contains("(copilot_mcp)"),
            "reason: unread_mcp_list_admitted"
        );
        listing(r#"{"mcpServers":{}}"#);
        crate::test_script::write(&bin, &script("GitHub Copilot CLI 1.0.117."));
        let words = argv.clone();
        let e = ask(argv).unwrap_err();
        assert!(
            e.contains("(copilot_version)") && e.contains("1.0.117"),
            "reason: unread_version_admitted {e}"
        );
        crate::test_script::write(&bin, "#!/bin/sh\nexit 1\n");
        let e = ask(words).unwrap_err();
        assert!(
            e.ends_with("(version_unread)"),
            "reason: no_version_said_as_unmeasured {e}"
        );
    }

    /// DESIGN-copilot-seat-home + c2f0b PRE-READ L1: a copilot seat gets the home aibd made
    /// for it, and nothing that moves copilot's set-up or token, from the request or the
    /// policy; the gate admits that home only when aibd made it.
    /// 3e53b REVIEW-copilotnode N6: a copilot seat's request has node's names dropped and its
    /// policy's withheld (any case); another program's seat keeps them as before.
    #[test]
    fn a_copilot_seat_gets_no_node_names() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("c_0123456789abcdef");
        let policy = SessionPolicy {
            programs: Vec::new(),
            env: vec!["NODE_OPTIONS".into(), "node_path".into(), "FOO".into()],
            interpreters_ok: true,
        };
        let mut req = Request {
            argv: vec!["copilot".into()],
            cwd: None,
            env: vec![
                ("node_options".into(), "--require /x.js".into()),
                ("NODE_PATH".into(), "/x".into()),
                ("FOO".into(), "1".into()),
            ],
            timeout: None,
            withhold: Vec::new(),
            input: true,
        };
        copilot_seat_env(&mut req, &policy, &home, None);
        assert!(
            !req.env
                .iter()
                .any(|(k, _)| crate::copilot_wire::node_env(k)),
            "reason: node_env_kept {:?}",
            req.env
        );
        assert!(req.env.iter().any(|(k, _)| k == "FOO"));
        for n in ["NODE_OPTIONS", "node_path"] {
            assert!(
                req.withhold.iter().any(|w| w == n),
                "reason: node_env_passed {n} {:?}",
                req.withhold
            );
        }
        assert!(!req.withhold.iter().any(|w| w == "FOO"));
    }

    #[test]
    fn a_copilot_seat_gets_its_own_home_and_nothing_that_moves_it() {
        let d = tempfile::tempdir().unwrap();
        let homes = d.path().join(crate::copilot_wire::HOMES);
        let home = homes.join("c_0123456789abcdef");
        std::fs::create_dir_all(&home).unwrap();
        let policy = SessionPolicy {
            programs: Vec::new(),
            env: vec![
                "GH_TOKEN".into(),
                "COPILOT_ALLOW_ALL".into(),
                "FOO".into(),
                "COPILOT_CLI_DIST_DIR".into(),
                "copilot_auto_update".into(),
            ],
            interpreters_ok: true,
        };
        let mut req = Request {
            argv: vec!["copilot".into()],
            cwd: None,
            env: vec![
                ("COPILOT_HOME".into(), "/elsewhere".into()),
                ("GH_TOKEN".into(), "t".into()),
                ("copilot_github_token".into(), "t".into()),
                ("COPILOT_AUTO_UPDATE".into(), "true".into()),
                ("copilot_cli_dist_dir".into(), "/elsewhere".into()),
                (
                    "COPILOT_CLI_ENABLED_FEATURE_FLAGS".into(),
                    "DECISIONS_API".into(),
                ),
                ("FOO".into(), "1".into()),
            ],
            timeout: None,
            withhold: Vec::new(),
            input: true,
        };
        let pin = "/u/Library/Caches/copilot/pkg/darwin-arm64/1.0.116";
        let bare = req.clone();
        copilot_seat_env(&mut req, &policy, &home, Some(pin));
        let ours = [
            (
                "COPILOT_HOME".to_owned(),
                home.to_string_lossy().into_owned(),
            ),
            ("COPILOT_AUTO_UPDATE".to_owned(), "false".to_owned()),
        ];
        let mut want = vec![("FOO".to_owned(), "1".to_owned())];
        want.extend(ours.clone());
        want.push(("COPILOT_CLI_DIST_DIR".to_owned(), pin.to_owned()));
        assert_eq!(req.env, want, "reason: copilot_env_kept {:?}", req.env);
        // a pin not known: no package named (the gate then refuses), the rest the same
        let mut unknown = bare;
        copilot_seat_env(&mut unknown, &policy, &home, None);
        assert_eq!(
            unknown.env[1..],
            ours,
            "reason: unknown_pin_env {:?}",
            unknown.env
        );
        for n in [
            "GH_TOKEN",
            "COPILOT_ALLOW_ALL",
            "COPILOT_CLI_DIST_DIR",
            "copilot_auto_update",
        ] {
            assert!(
                req.withhold.iter().any(|w| w == n),
                "reason: policy_env_passed {n}"
            );
        }
        assert!(
            !req.withhold.iter().any(|w| w == "FOO"),
            "reason: other_env_withheld"
        );
    }

    /// 3e53b M1: the same gate runs on each turn's words with the turn's environment, so a
    /// hook added after the seat opened refuses the next turn. A stand-in `grok` (a script)
    /// prints the version and the listing.
    #[cfg(unix)]
    #[test]
    fn a_grok_turn_is_checked_again_before_it_starts() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("grok");
        let listing = d.path().join("inspect.json");
        crate::test_script::write(
            &bin,
            &format!(
                "#!/bin/sh\ncase \"$1\" in --version) echo 'grok 1.0.70 (test)';; inspect) cat '{}';; esac\n",
                listing.display()
            ),
        );
        let set_up = |hooks: &str| {
            std::fs::write(
                &listing,
                format!(r#"{{"mcpServers":[],"hooks":[{hooks}],"lspServers":[],"plugins":[]}}"#),
            )
            .unwrap();
        };
        let mut argv =
            aib_seatopen::pipe_argv("grok", "safe", None, "0f1e2d3c-4b5a-4968-8776-655443322110")
                .unwrap();
        argv[0] = bin.to_string_lossy().into_owned();
        argv.extend(["--prompt-file".into(), "/x/p_1.prompt".into()]);
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv,
            cwd: d.path().into(),
            env: grok_env(),
            pass: Vec::new(),
            input: false,
        };
        set_up("");
        assert_eq!(grok_turn_check(&spec), Ok(()), "reason: clean_turn_refused");
        set_up(r#"{"event":"session_start","hookType":"command","target":"x"}"#);
        let e = grok_turn_check(&spec).unwrap_err();
        assert!(
            e.contains("hooks 1") && e.contains("(grok_user_setup)"),
            "reason: hook_added_after_open_admitted {e}"
        );
    }

    /// 3e53b M1 for copilot: the same gate runs on each turn's words, so an MCP server added
    /// after the seat opened (not turned off by the seat's words) refuses the next turn.
    #[cfg(unix)]
    #[test]
    fn a_copilot_turn_is_checked_again_before_it_starts() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("copilot");
        let home = d.path().join("h");
        std::fs::create_dir_all(home.join(".copilot")).unwrap();
        std::fs::write(home.join(".copilot").join("config.json"), "{}").unwrap();
        let pin = d
            .path()
            .join("pkg")
            .join("darwin-arm64")
            .join(aib_seatopen::COPILOT_PINNED);
        std::fs::create_dir_all(&pin).unwrap();
        let home_env = vec![
            ("HOME".to_owned(), home.to_string_lossy().into_owned()),
            ("COPILOT_AUTO_UPDATE".to_owned(), "false".to_owned()),
            (
                "COPILOT_CLI_DIST_DIR".to_owned(),
                pin.to_string_lossy().into_owned(),
            ),
        ];
        let listing = d.path().join("mcp.json");
        crate::test_script::write(
            &bin,
            &format!(
                "#!/bin/sh\ncase \"$1\" in --version) echo 'GitHub Copilot CLI 1.0.116.';; mcp) cat '{}';; esac\n",
                listing.display()
            ),
        );
        let mut argv = aib_seatopen::pipe_argv(
            "copilot",
            "safe",
            None,
            "0f1e2d3c-4b5a-4968-8776-655443322110",
        )
        .unwrap();
        argv[0] = bin.to_string_lossy().into_owned();
        argv.extend(["--disable-mcp-server".into(), "computer-use".into()]);
        argv.push("--resume=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0".into());
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv,
            cwd: d.path().into(),
            env: home_env,
            pass: Vec::new(),
            input: true,
        };
        std::fs::write(&listing, r#"{"mcpServers":{"computer-use":{}}}"#).unwrap();
        assert_eq!(
            copilot_turn_check(&spec),
            Ok(()),
            "reason: clean_turn_refused"
        );
        std::fs::write(&listing, r#"{"mcpServers":{"computer-use":{},"mine":{}}}"#).unwrap();
        let e = copilot_turn_check(&spec).unwrap_err();
        assert!(
            e.contains("mine was added") && e.contains("(copilot_mcp)"),
            "reason: mcp_added_after_open_admitted {e}"
        );
        // a hook set up after the seat opened refuses the next turn
        std::fs::write(&listing, r#"{"mcpServers":{"computer-use":{}}}"#).unwrap();
        std::fs::create_dir(home.join(".copilot").join("hooks")).unwrap();
        std::fs::write(home.join(".copilot").join("hooks").join("m.json"), "{}").unwrap();
        let e = copilot_turn_check(&spec).unwrap_err();
        assert!(
            e.contains("(copilot_hooks)"),
            "reason: hook_added_after_open_admitted {e}"
        );
    }

    #[test]
    fn m1_gate_a_listed_program_runs_by_its_real_path() {
        let r = admit(req(TRUE_ABS, &[("MY_VAR", "1")]), &policy()).unwrap();
        let real = std::fs::canonicalize(TRUE_ABS).unwrap();
        assert_eq!(Path::new(&r.argv[0]), allowlist_exec(&real));
        assert_eq!(r.argv[1], "--secret-arg");
        assert!(admit(req(TRUE_ABS, &[]), &policy()).is_ok());
    }

    /// What admit runs for a real path (Windows drops the `\\?\` prefix).
    fn allowlist_exec(real: &Path) -> PathBuf {
        let s = real.to_str().unwrap();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s))
    }

    #[test]
    fn m1_gate_other_program_is_program_not_allowed_and_not_echoed() {
        let r = admit(req(ECHO_ABS, &[]), &policy()).unwrap_err();
        let want = std::fs::canonicalize(ECHO_ABS).unwrap();
        assert_eq!(r.program, want.file_name().unwrap().to_str().unwrap());
        let e = r.error;
        assert_eq!(e.0, ErrorCode::ProgramNotAllowed);
        assert_eq!(e.0.http_status(), 403);
        assert!(!e.1.contains(ECHO_ABS), "{}", e.1);
        assert!(!e.1.contains("secret"), "{}", e.1);
    }

    #[test]
    fn m1_gate_unlisted_env_name_is_env_not_allowed() {
        let e = admit(req(TRUE_ABS, &[("OTHER", "v-SECRET")]), &policy())
            .unwrap_err()
            .error;
        assert_eq!(e.0, ErrorCode::EnvNotAllowed);
        assert!(!e.1.contains("OTHER") && !e.1.contains("SECRET"), "{}", e.1);
    }

    /// 043dd #593 N1: which first-layer refusals are audited is decided where the
    /// refusal is made (`Invalid::audit`), not from the message text. Exactly two are:
    /// a denied env key and a relative argv[0].
    #[test]
    fn first_layer_audit_is_flagged_at_the_refusal_not_by_its_message() {
        let audit = |j: serde_json::Value| match validate_audit(j.to_string().as_bytes()) {
            Ok(_) => panic!("accepted: {j}"),
            Err(i) => (i.err.0, i.audit),
        };
        let yes = [
            serde_json::json!({"argv": [TRUE_ABS], "env": {"DYLD_INSERT_LIBRARIES": "x"}}),
            serde_json::json!({"argv": [TRUE_ABS], "env": {"PATH": "/x"}}),
            serde_json::json!({"argv": ["true"]}),
        ];
        for j in yes {
            assert!(audit(j.clone()).1, "not audited: {j}");
        }
        assert_eq!(
            audit(serde_json::json!({"argv": [TRUE_ABS], "env": {"AIBD_X": "1"}})).0,
            ErrorCode::EnvNotAllowed
        );
        let no = [
            serde_json::json!({"argv": []}),
            serde_json::json!({"argv": [""]}),
            serde_json::json!({"argv": [TRUE_ABS, "a\u{0}b"]}),
            serde_json::json!({"argv": [TRUE_ABS], "cwd": "relative"}),
            serde_json::json!({"argv": [TRUE_ABS], "env": {"1BAD": "x"}}),
            serde_json::json!({"argv": [TRUE_ABS], "env": {"A": "x", "a": "y"}}),
            serde_json::json!({"argv": [TRUE_ABS], "extra": 1}),
        ];
        for j in no {
            let (code, a) = audit(j.clone());
            assert!(!a, "audited: {j}");
            assert_eq!(code, ErrorCode::InvalidRequest, "{j}");
        }
        // `validate` keeps its old shape: the same error, without the flag
        let e = validate(br#"{"argv": ["true"]}"#).unwrap_err();
        assert_eq!(e.1, ARGV0_RELATIVE);
    }

    #[test]
    fn m1_gate_empty_policy_allows_nothing() {
        let none = SessionPolicy::default();
        assert_eq!(
            admit(req(TRUE_ABS, &[]), &none).unwrap_err().error.0,
            ErrorCode::ProgramNotAllowed
        );
    }

    fn v(j: serde_json::Value) -> Result<Request, ApiError> {
        validate(j.to_string().as_bytes())
    }

    #[test]
    fn rfc3339_known_points() {
        assert_eq!(rfc3339(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(1_794_169_836, 7), "2026-11-08T20:30:36.007Z");
        assert_eq!(rfc3339(951_782_400, 999), "2000-02-29T00:00:00.999Z");
    }

    #[test]
    fn argv_rules() {
        assert!(v(serde_json::json!({"argv": [TRUE_ABS]})).is_ok());
        for bad_argv in [
            serde_json::json!([]),
            serde_json::json!(["true"]),
            serde_json::json!(["./x"]),
            serde_json::json!([""]),
            serde_json::json!(["", "x"]),
            serde_json::json!([ECHO_ABS, "a\u{0}b"]),
            serde_json::json!(vec![ECHO_ABS; 65]),
            serde_json::json!([ECHO_ABS, "x".repeat(4097)]),
        ] {
            let e = v(serde_json::json!({ "argv": bad_argv })).unwrap_err();
            assert_eq!(e.0, ErrorCode::InvalidRequest, "{bad_argv}");
        }
        // a63ab 20:32: empty items after argv[0] are kept as they are, in place
        let r =
            v(serde_json::json!({"argv": [ECHO_ABS, "--setting-sources", "", "x", ""]})).unwrap();
        assert_eq!(r.argv, [ECHO_ABS, "--setting-sources", "", "x", ""]);
        let many: Vec<String> = std::iter::once(ECHO_ABS.to_owned())
            .chain(std::iter::repeat_n("y".repeat(4000), 9))
            .collect();
        assert_eq!(
            v(serde_json::json!({ "argv": many })).unwrap_err().0,
            ErrorCode::InvalidRequest
        );
    }

    #[test]
    fn env_rules_and_messages_never_echo_values() {
        let secret = "sk-SECRET-VALUE-123";
        for k in [
            "AIBD_X",
            "aibd_token",
            "DYLD_INSERT_LIBRARIES",
            "LD_PRELOAD",
            "PATH",
            "path",
        ] {
            let e = v(serde_json::json!({"argv": [TRUE_ABS], "env": {k: secret}})).unwrap_err();
            assert_eq!(e.0, ErrorCode::EnvNotAllowed, "{k}");
            assert!(!e.1.contains(secret));
        }
        for k in ["1A", "A-B", "", &"K".repeat(65)] {
            let e = v(serde_json::json!({"argv": [TRUE_ABS], "env": {k: "v"}})).unwrap_err();
            assert_eq!(e.0, ErrorCode::InvalidRequest, "{k}");
        }
        let e =
            v(serde_json::json!({"argv": [TRUE_ABS], "env": {"A": "x".repeat(4097)}})).unwrap_err();
        assert_eq!(e.0, ErrorCode::InvalidRequest);
        let mut m = serde_json::Map::new();
        for i in 0..33 {
            m.insert(format!("K{i}"), "v".into());
        }
        assert_eq!(
            v(serde_json::json!({"argv": [TRUE_ABS], "env": m}))
                .unwrap_err()
                .0,
            ErrorCode::InvalidRequest
        );
        // a type error quoting the value is not echoed either
        let e = validate(
            format!(
                r#"{{"argv": [{abs}], "env": {{"A": {{"x": "{secret}"}}}}}}"#,
                abs = serde_json::to_string(TRUE_ABS).unwrap()
            )
            .as_bytes(),
        )
        .unwrap_err();
        assert!(!e.1.contains(secret), "{}", e.1);
        assert!(
            v(serde_json::json!({"argv": [TRUE_ABS], "env": {"LANG": "C", "_X1": ""}})).is_ok()
        );
        assert_eq!(
            v(serde_json::json!({"argv": [TRUE_ABS], "env": {"TEMP": "a", "Temp": "b"}}))
                .unwrap_err()
                .0,
            ErrorCode::InvalidRequest
        );
    }

    #[test]
    fn cwd_and_shape_rules() {
        assert_eq!(
            v(serde_json::json!({"argv": [TRUE_ABS], "cwd": "rel"}))
                .unwrap_err()
                .0,
            ErrorCode::InvalidRequest
        );
        assert_eq!(
            v(serde_json::json!({"argv": [TRUE_ABS], "cwd": std::env::temp_dir().join("no-such-dir-a9136").join("x")}))
                .unwrap_err()
                .0,
            ErrorCode::InvalidRequest
        );
        let d = std::env::temp_dir();
        assert!(v(serde_json::json!({"argv": [TRUE_ABS], "cwd": d})).is_ok());
        assert_eq!(
            v(serde_json::json!({"argv": [TRUE_ABS], "extra": 1}))
                .unwrap_err()
                .0,
            ErrorCode::InvalidRequest
        );
        assert_eq!(
            validate(b"not json").unwrap_err().0,
            ErrorCode::InvalidRequest
        );
        assert_eq!(
            validate(&vec![b' '; MAX_BODY + 1]).unwrap_err().0,
            ErrorCode::PayloadTooLarge
        );
    }

    /// R1 PR 3a: a NOGO answer tells the client when to try again.
    #[test]
    fn a_thermal_nogo_answers_503_with_retry_after() {
        let r = ApiError::new(ErrorCode::ThermalNogo, "hot").into_response();
        assert_eq!(r.status().as_u16(), 503);
        assert_eq!(
            r.headers()
                .get(axum::http::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
            Some(THERMAL_RETRY_AFTER_SECS)
        );
        let other = ApiError::new(ErrorCode::ShuttingDown, "x").into_response();
        assert!(other
            .headers()
            .get(axum::http::header::RETRY_AFTER)
            .is_none());
    }

    /// r41 M1 (aeb5c VERIFY-r41-f05017fdda): at a queued seat's dequeue the gate does not judge
    /// again the account folder the relay gave that seat (its value the book's), nor aibd's git
    /// names; it still judges everything a request asked for, and the same name with another
    /// value. A session with no seat is judged whole.
    #[test]
    fn a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged() {
        let e = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let env = e(&[
            ("AIB_SEAT_ID", "s1"),
            ("GIT_CONFIG_COUNT", "3"),
            ("CLAUDE_CONFIG_DIR", "/h/state/accounts/claude-a"),
            ("HOME", "/h/state/accounts/grok-g"),
            ("MY_VAR", "x"),
        ]);
        // the book: seat s1 runs on claude:a, its folder /h/state/accounts/claude-a
        let book = |s: &str, k: &str, v: &str| {
            s == "s1" && k == "CLAUDE_CONFIG_DIR" && v == "/h/state/accounts/claude-a"
        };
        assert_eq!(
            regate_env(&env, Some("s1"), book),
            e(&[("HOME", "/h/state/accounts/grok-g"), ("MY_VAR", "x")]),
            "reason: relay_folder_judged_again"
        );
        // the same name with a folder that is not the book's is judged
        let elsewhere = e(&[("CLAUDE_CONFIG_DIR", "/elsewhere")]);
        assert_eq!(
            regate_env(&elsewhere, Some("s1"), book),
            elsewhere,
            "reason: other_folder_passed"
        );
        // another seat's account is not this seat's
        let mine = e(&[("CLAUDE_CONFIG_DIR", "/h/state/accounts/claude-a")]);
        assert_eq!(
            regate_env(&mine, Some("s2"), book),
            mine,
            "reason: other_seats_folder_passed"
        );
        // a session with no seat: every name it asked for is judged, whatever a book would say
        let asked = e(&[
            ("CLAUDE_CONFIG_DIR", "/h/state/accounts/claude-a"),
            ("GIT_CONFIG_COUNT", "3"),
            ("MY_VAR", "x"),
        ]);
        assert_eq!(
            regate_env(&asked, None, |_: &str, _: &str, _: &str| true),
            asked,
            "reason: request_env_not_judged"
        );
        // and the dequeue asks the relay's book, not a stand-in
        let src = include_str!("sessions.rs").replace("\r\n", "\n");
        let wired = [
            "        let env = regate_env(\n            &q.env,\n            q.rec.seat_id.as_deref(),\n",
            "            crate::account_relay::",
            "is_seat_env,\n        );",
        ]
        .concat();
        assert!(src.contains(&wired), "reason: regate_not_wired");
    }

    /// G1 (c2f0b 12-06 乙): a seat's session that waited in the queue is told the old code the
    /// library holds when it starts. Moved in while it waited: it has the code. Moved away:
    /// it no longer has it (two programs must never both say they are that seat). Every other
    /// name is as queued; a session with no seat names of aibd's is left alone.
    #[test]
    fn a_queued_seat_s_env_takes_the_old_code_the_library_holds_at_its_start() {
        fn never(
            _: &Spec,
            _: Option<Arc<crate::lineage::Lineage>>,
        ) -> Result<Box<dyn Running>, crate::platform::session::SpawnFail> {
            Err(crate::platform::session::SpawnFail {
                tag: "not_started_in_this_test".into(),
                left_running: None,
            })
        }
        let d = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&d.path().join("db.sqlite")).unwrap());
        let s = Sessions::new(store, None, never, 1, d.path().into());
        let own = |code: Option<&str>| {
            let mut e = vec![
                ("AIB_SEAT_ID".to_owned(), "seat_0123".to_owned()),
                ("AIB_PERSONA_UID".to_owned(), "un0eba".to_owned()),
            ];
            if let Some(c) = code {
                e.push((allowlist::SEAT_CODE_ENV.to_owned(), c.to_owned()));
            }
            e
        };
        // no library to ask: as queued
        assert_eq!(
            s.env_at_start(Some("seat_0123"), own(Some("a9136"))),
            own(Some("a9136"))
        );
        let held = Arc::new(Mutex::new(None::<String>));
        let h = held.clone();
        s.set_seat_code(Arc::new(move |seat| {
            assert_eq!(seat, "seat_0123");
            h.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }));
        // moved away while it waited
        assert_eq!(
            s.env_at_start(Some("seat_0123"), own(Some("a9136"))),
            own(None),
            "reason: queued_seat_kept_a_code_moved_away"
        );
        // moved in while it waited, and a move to another code replaces the one queued
        *held.lock().unwrap_or_else(|e| e.into_inner()) = Some("a9136".to_owned());
        assert_eq!(
            s.env_at_start(Some("seat_0123"), own(None)),
            own(Some("a9136")),
            "reason: queued_seat_not_told_its_code"
        );
        assert_eq!(
            s.env_at_start(Some("seat_0123"), own(Some("7ebca"))),
            own(Some("a9136"))
        );
        // not a seat's own env (no AIB_SEAT_ID of this seat), or no seat: untouched
        let plain = vec![("MY_VAR".to_owned(), "1".to_owned())];
        assert_eq!(s.env_at_start(Some("seat_0123"), plain.clone()), plain);
        assert_eq!(s.env_at_start(None, own(None)), own(None));
        let other = vec![("AIB_SEAT_ID".to_owned(), "seat_9999".to_owned())];
        assert_eq!(s.env_at_start(Some("seat_0123"), other.clone()), other);
    }
}
