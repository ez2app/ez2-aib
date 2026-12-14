//! What a work seat does, journaled (W1 condition 6, 5d33a CHECK-preview-work-seat and
//! PREREAD-worktierpv2 M1; 519d0 QUEUE-after-demo #1): every file tool the seat uses gives
//! `seat.file_changed` (the path in its folder, sha256 first 12 hex before and after), every
//! command gives `seat.command_ran` (the command, whether it failed, seconds). Both name the
//! seat and, when its turn came from a conversation, that conversation.
//!
//! Read from the seat's own stream-json output (aibd does not run the tools): the "before"
//! hash is taken when the `tool_use` line is read, which can already be after a fast tool
//! ran; "failed" is claude's `is_error` (a command's exit code is not in the stream). A command
//! that goes on in the background has not ended when its result comes, so its `failed` is null
//! (`background: "started"`); when claude says how it ended, with its exit code, a second record
//! says so (`background: "ended"`). A command that runs tests has two records too, wherever it
//! runs: one when it begins, so that one whose result never comes is seen not to have ended
//! (aibd stopped, or the work handed in meanwhile; afb95 on dd2055918 L1).
//!
//! A codex seat's commands are its `commandExecution` items ([`codex_seen`]), with their own exit
//! code. One that ran and whose result was not heard is recorded too, `failed` null and
//! `unheard` saying why (afb95 r3 M1, 18992 r3 L1): [`CUT`], [`STOPPED`], [`NO_CODE`] or
//! [`GONE`]. Nothing is guessed, and it is no pass. One that was not let run has its beginning
//! taken back (`refused`). Not heard at all: any other brand's commands.
//!
//! What a command is (`kind`, `clear`, `same`; [`aib_core::runs`], [`key`]) is read of it as it
//! was typed, before it is masked, and kept beside it; `none_ran`: its tests ran, and there was
//! not one. `started_at` is when it began: the last run of a command is the one begun last.
//!
//! AI Dev Flow reads the test commands here (`dev_flow_tickets::runs_short`): it catches a test
//! not run, or red, not a writer set on fooling it (a script of its own under a test's name).

use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub mod key;
mod mask;

/// The tools that change a file, and the input key naming it.
const FILE_TOOLS: [(&str, &str); 4] = [
    ("Edit", "file_path"),
    ("Write", "file_path"),
    ("MultiEdit", "file_path"),
    ("NotebookEdit", "notebook_path"),
];

/// The tools that run a command: claude's (`PowerShell` on Windows, whose real output was not
/// seen yet), and codex's item.
const COMMAND_TOOLS: [&str; 3] = ["Bash", "PowerShell", CODEX];
pub(crate) const CODEX: &str = "commandExecution";

/// Whether the commands a seat of `brand` runs are heard here with their exit codes. Of the other
/// brands no output with both was read yet; each is added here once it was.
pub fn hears(brand: &str) -> bool {
    matches!(brand, "claude" | "codex" | "agy" | "grok" | "copilot")
}

/// Why a command's result was not heard: its line was longer than aibd reads
/// ([`crate::session_output::MAX_LINE`]),
pub const CUT: &str = "cut";
/// it was stopped,
pub const STOPPED: &str = "stopped";
/// it ended and no exit code was said,
pub const NO_CODE: &str = "no_code";
/// or its seat's session ended first.
pub const GONE: &str = "gone";

/// One tool call waiting for its result.
#[derive(Debug, Clone)]
struct Open {
    seat: String,
    tool: String,
    cwd: PathBuf,
    path: Option<PathBuf>,
    command: Option<String>,
    before: Option<String>,
    /// Asked to run in the background (`run_in_background`).
    background: bool,
    /// It goes on in the background; its end may still come.
    going: bool,
    /// Its beginning is recorded, so its end is no act of its own.
    begun: bool,
    /// That its result was not heard is said already; a result still counts.
    told: bool,
    at: Instant,
    /// When it began, as a record says it.
    started: String,
    /// The folder it ran in, when its tool says (codex).
    folder: Option<String>,
}

/// What a record says of a call's end.
#[derive(Debug, Clone, Copy, Default)]
struct Told {
    /// None: there is no result (yet).
    failed: Option<bool>,
    background: Option<&'static str>,
    unheard: Option<&'static str>,
    none_ran: bool,
    refused: bool,
}

/// The longest command kept in a record, in characters (0eed7 VERIFYPLAN E5: long ones cut).
pub const COMMAND_MAX: usize = 300;

/// A run of key-like characters this long or longer is masked (E5: no token / key shapes).
pub const SECRET_RUN: usize = 24;

/// What a record may say (0eed7 VERIFYPLAN E5): the passwords and tokens of a command line
/// masked (`mask.rs`), the home folder written as `~`, a long key-like run (letters, digits,
/// `_ - + =`) masked, at most [`COMMAND_MAX`] characters.
pub fn scrub(text: &str, home: Option<&Path>) -> String {
    let mut t = mask::secrets(text);
    if let Some(h) = home.and_then(Path::to_str).filter(|h| h.len() > 1) {
        t = t.replace(h, "~");
    }
    let mut out = String::with_capacity(t.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.chars().count() >= SECRET_RUN {
            out.push_str(&format!("<masked {}>", run.chars().count()));
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in t.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '=') {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    if out.chars().count() > COMMAND_MAX {
        out = out.chars().take(COMMAND_MAX).collect::<String>() + "…";
    }
    out
}

/// A file's place as a record says it: relative to the seat's folder when inside it, else
/// scrubbed.
fn shown_path(p: &Path, cwd: &Path, home: Option<&Path>) -> String {
    match p.strip_prefix(cwd) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => scrub(&p.to_string_lossy(), home),
    }
}

fn seats() -> std::sync::MutexGuard<'static, HashMap<String, PathBuf>> {
    static S: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// A call: its seat and the id its tool gave it (codex counts its own in each session).
type Call = (String, String);

fn open_calls() -> std::sync::MutexGuard<'static, HashMap<Call, Open>> {
    static O: OnceLock<Mutex<HashMap<Call, Open>>> = OnceLock::new();
    O.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The calls last closed, at most [`CLOSED_MAX`]: a line said twice opens none again.
fn closed() -> std::sync::MutexGuard<'static, VecDeque<Call>> {
    static C: OnceLock<Mutex<VecDeque<Call>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

const CLOSED_MAX: usize = 512;

fn close(call: Call) {
    let mut c = closed();
    if c.len() >= CLOSED_MAX {
        c.pop_front();
    }
    c.push_back(call);
}

fn channel() -> &'static OnceLock<tokio::sync::mpsc::UnboundedSender<(String, Value)>> {
    static TX: OnceLock<tokio::sync::mpsc::UnboundedSender<(String, Value)>> = OnceLock::new();
    &TX
}

/// A work seat's session starts in `cwd`: its output is watched from now on.
pub fn watch(seat: &str, cwd: &Path) {
    send(left(seat));
    seats().insert(seat.to_owned(), cwd.to_path_buf());
}

/// What the last session of `seat` left open ended with it, or is not heard any more (afb95 N2):
/// its commands ran, and their results were not heard.
fn left(seat: &str) -> Vec<(String, Value)> {
    let mut open = Vec::new();
    open_calls().retain(|_, o| {
        let other = o.seat != seat;
        if !other {
            open.push(o.clone());
        }
        other
    });
    closed().retain(|c| c.0 != seat);
    open.iter().filter_map(|o| not_heard(o, GONE)).collect()
}

/// The journal writer (once, at aibd start).
pub fn start(st: crate::api::AppState) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
    if channel().set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some((kind, payload)) = rx.recv().await {
            // 7.1.2 6.4: a seat's first action after its call-back note turns its wait into
            // work, heard here as it happens (no poll, R13)
            // (a background command's end is no act of the seat's: it was one when it started;
            // nor is one its last session left)
            let act = is_act(&payload);
            if act {
                crate::dev_flow_resume::acted(&kind, &payload).await;
                // 乙段 3.4 其餘: a build command with no build place is a bypass (its class only;
                // here, after the record, never on the line-reading path: 18992 L1)
                crate::dev_flow_queue::heard(&kind, &payload).await;
            }
            if !crate::seat_send::journal_event(&st, &kind, payload).await {
                tracing::warn!(event = %kind, "work seat record not written");
            }
        }
    });
}

/// What a record is of when a command has two: its start, or its end.
pub(crate) const STARTED: &str = "started";
const ENDED: &str = "ended";

/// Is this record something the seat did now? The end of one whose start was is not, nor one left
/// by its last session.
fn is_act(payload: &Value) -> bool {
    payload["background"] != ENDED && payload["unheard"] != GONE
}

/// What claude writes into the result of a command that goes on in the background: asked to, or
/// moved there when its time was up.
const IN_BACKGROUND: [&str; 2] = [
    "Command running in background with ID: ",
    "moved to the background (ID: ",
];

/// Does a text of this result say so, by `says`?
fn printed(block: &Value, says: impl Fn(&str) -> bool) -> bool {
    match &block["content"] {
        Value::String(t) => says(t),
        Value::Array(parts) => parts.iter().any(|p| p["text"].as_str().is_some_and(&says)),
        _ => false,
    }
}

/// Whether the result begins with claude's word that the command was not let run: its first text
/// only, as what a command printed may come after it (afb95 on 92c196820 N1).
fn begins_not_let(block: &Value) -> bool {
    let said = &block["content"];
    let said = said.as_str().or_else(|| said[0]["text"].as_str());
    said.is_some_and(not_let)
}

/// Does this result say the command goes on in the background?
fn goes_on(line: &Value, block: &Value) -> bool {
    let text = printed(block, |t| IN_BACKGROUND.iter().any(|w| t.contains(w)));
    text || line["tool_use_result"]["backgroundTaskId"].is_string()
}

/// How a background command ended, as claude's `task_notification` says it: `Ok(failed)` with
/// the exit code its summary ends in, else why there is none ([`STOPPED`], or other words:
/// [`NO_CODE`]). Only the end is read: the summary also holds the AI's own description of the
/// command.
fn ended(line: &Value) -> Result<bool, &'static str> {
    let status = line["status"].as_str().unwrap_or("");
    let summary = line["summary"].as_str().unwrap_or("").trim_end();
    let code = summary.strip_suffix(')').unwrap_or(summary);
    let code = code
        .rsplit_once(' ')
        .filter(|(said, _)| said.ends_with("exit code"))
        .and_then(|(_, n)| n.parse::<i64>().ok());
    match (status, code) {
        ("completed", Some(0)) => Ok(false),
        ("completed" | "failed", Some(n)) if n != 0 => Ok(true),
        ("killed" | "stopped", _) => Err(STOPPED),
        _ => Err(NO_CODE),
    }
}

/// What one output line says about tools: calls started, calls answered, background commands
/// ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Use {
        id: String,
        name: String,
        input: Value,
    },
    Done {
        id: String,
        failed: bool,
        /// The result says the command goes on in the background.
        goes_on: bool,
        /// What it printed says that not one test ran.
        none_ran: bool,
    },
    Ended {
        id: String,
        failed: bool,
    },
    /// It ended, and its result was not said: why.
    Unheard {
        id: String,
        why: &'static str,
    },
    /// It was not let run.
    Refused {
        id: String,
    },
    /// claude did not let it run ([`NOT_LET`]).
    Denied {
        id: String,
    },
}

/// How claude's answer begins, and what follows the tool's name in it, when a command is not on
/// the seat's list (tried on claude 2.1.345). What a command that ran printed stands after its
/// `Exit code`, so it is not taken for this.
const NOT_LET: [&str; 2] = [
    "Permission to use ",
    " has been denied because Claude Code is running in ",
];

fn not_let(said: &str) -> bool {
    let [begins, then] = NOT_LET;
    let rest = said.strip_prefix(begins);
    rest.and_then(|r| r.split_once(then))
        .is_some_and(|(tool, _)| !tool.contains(char::is_whitespace))
}

fn mentions(line: &[u8], w: &[u8]) -> bool {
    line.windows(w.len()).any(|x| x == w)
}

/// The tool calls and results in one stream-json line (claude's `assistant` / `user`
/// messages). Lines without either are not parsed.
pub fn seen(line: &[u8]) -> Vec<Seen> {
    if !mentions(line, b"tool_use") && !mentions(line, b"tool_result") {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };
    if v["type"] == "system" && v["subtype"] == "task_notification" {
        let id = v["tool_use_id"].as_str().map(str::to_owned);
        let end = ended(&v);
        if id.is_none() || end.is_err() {
            // the names only: which of them are there tells whether they are read right
            let names = v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>());
            tracing::info!(?names, "a background command's end without an exit code");
        }
        return match (id, end) {
            (Some(id), Ok(failed)) => vec![Seen::Ended { id, failed }],
            (Some(id), Err(why)) => vec![Seen::Unheard { id, why }],
            (None, _) => Vec::new(),
        };
    }
    let Some(blocks) = v["message"]["content"].as_array() else {
        return Vec::new();
    };
    blocks
        .iter()
        .filter_map(|b| match b["type"].as_str()? {
            "tool_use" => Some(Seen::Use {
                id: b["id"].as_str()?.to_owned(),
                name: b["name"].as_str()?.to_owned(),
                input: b["input"].clone(),
            }),
            "tool_result" if b["is_error"] == true && begins_not_let(b) => Some(Seen::Denied {
                id: b["tool_use_id"].as_str()?.to_owned(),
            }),
            "tool_result" => Some(Seen::Done {
                id: b["tool_use_id"].as_str()?.to_owned(),
                failed: b["is_error"].as_bool().unwrap_or(false),
                goes_on: goes_on(&v, b),
                none_ran: printed(b, aib_core::runs::none_ran),
            }),
            _ => None,
        })
        .collect()
}

/// The commands one line of a codex seat says it started or ended: its `commandExecution` items
/// (fields as codex-cli 0.174.0 prints them, `codex app-server generate-json-schema`; no real
/// line of a run read yet). One the person typed, and words typed into one already running, are
/// not the AI's commands. An end carries the command, so one whose start was not heard counts.
pub fn codex_seen(line: &[u8]) -> Vec<Seen> {
    // a long run's output comes in many lines of its own, which are not read
    let says = |w: &str| mentions(line, w.as_bytes());
    if !says(CODEX) || !(says("item/started") || says("item/completed")) {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };
    let item = &v["params"]["item"];
    let source = item["source"].as_str();
    if v.get("id").is_some()
        || item["type"] != CODEX
        || matches!(source, Some("userShell" | "unifiedExecInteraction"))
    {
        return Vec::new();
    }
    let (Some(id), Some(command)) = (item["id"].as_str(), item["command"].as_str()) else {
        return Vec::new();
    };
    let id = id.to_owned();
    let start = Seen::Use {
        id: id.clone(),
        name: CODEX.to_owned(),
        input: json!({ "command": command, "ran_ms": item["durationMs"], "cwd": item["cwd"] }),
    };
    match v["method"].as_str() {
        Some("item/started") => return vec![start],
        Some("item/completed") => {}
        _ => return Vec::new(),
    }
    let none_ran = item["aggregatedOutput"]
        .as_str()
        .is_some_and(aib_core::runs::none_ran);
    let done = |failed, goes_on| Seen::Done {
        id: id.clone(),
        failed,
        goes_on,
        none_ran,
    };
    let end = match (item["status"].as_str(), item["exitCode"].as_i64()) {
        // afb95 r3 L2: it did not run, which is neither red nor a start
        (Some("declined"), _) => Seen::Refused { id },
        (Some("inProgress"), _) => done(false, true),
        (Some("completed"), Some(0)) => done(false, false),
        (Some("completed" | "failed"), Some(n)) if n != 0 => done(true, false),
        _ => Seen::Unheard { id, why: NO_CODE },
    };
    vec![start, end]
}

/// sha256 of a file's bytes, first 12 hex; `None` when it is not there (made / removed).
pub fn sha12(p: &Path) -> Option<String> {
    use sha2::Digest;
    let bytes = std::fs::read(p).ok()?;
    let d = sha2::Sha256::digest(&bytes);
    Some(d.iter().take(6).map(|b| format!("{b:02x}")).collect())
}

/// The file a file tool names, resolved against the seat's folder.
fn file_of(name: &str, input: &Value, cwd: &Path) -> Option<PathBuf> {
    let key = FILE_TOOLS.iter().find(|(t, _)| *t == name)?.1;
    let p = PathBuf::from(input[key].as_str()?);
    Some(if p.is_absolute() { p } else { cwd.join(p) })
}

/// The record a finished call gives: `(event type, payload)`; tools that neither change a
/// file nor run a command give none. `background`: the record is of a background command's
/// start or end, and only its end has a `failed`.
fn record(
    o: &Open,
    told: Told,
    thread: Option<String>,
    home: Option<&Path>,
) -> Option<(String, Value)> {
    let secs = (o.at.elapsed().as_secs_f64() * 1000.0).round() / 1000.0;
    if let Some(p) = &o.path {
        let after = sha12(p);
        return Some((
            "seat.file_changed".into(),
            json!({"seat_id": o.seat, "thread_id": thread, "tool": o.tool,
                   "path": shown_path(p, &o.cwd, home), "before": o.before, "after": after,
                   "failed": told.failed, "secs": secs}),
        ));
    }
    let command = o.command.as_ref()?;
    let (kind, clear, same) = told_of(o, command, key::key());
    Some((
        "seat.command_ran".into(),
        json!({"seat_id": o.seat, "thread_id": thread, "tool": o.tool,
               "background": told.background, "unheard": told.unheard,
               "kind": kind, "clear": clear, "same": same, "none_ran": told.none_ran,
               "refused": told.refused, "started_at": o.started,
               "command": scrub(command, home), "failed": told.failed, "secs": secs}),
    ))
}

/// What a command is, read as it was typed: what it runs, whether the exit code is that run's
/// own, and which command it is.
fn told_of(
    o: &Open,
    command: &str,
    key: Option<&key::Key>,
) -> (Option<&'static str>, bool, Option<String>) {
    let Some(run) = aib_core::runs::read(command, o.tool == "PowerShell") else {
        return (None, false, None);
    };
    let same = key.map(|k| k.of(o.folder.as_deref(), &run.what));
    (Some(run.kind.as_str()), run.clear, same)
}

/// A command began, and has no result yet.
const BEGUN: Told = Told {
    failed: None,
    background: Some(STARTED),
    unheard: None,
    none_ran: false,
    refused: false,
};

/// The commands of `seat` that began and whose end was not heard yet, as records of what is
/// going on (18992 on dd2055918 L1): the record of its beginning may not be written yet. Not
/// those a record says were not heard.
pub fn open_runs(seat: &str) -> Vec<Value> {
    let open: Vec<Open> = open_calls()
        .values()
        .filter(|o| o.seat == seat && !o.told)
        .cloned()
        .collect();
    open.iter()
        .filter_map(|o| tell(o, BEGUN))
        .filter(|(kind, _)| kind == "seat.command_ran")
        .map(|(_, payload)| payload)
        .collect()
}

/// [`record`], with the conversation the seat's turn came from.
fn tell(o: &Open, told: Told) -> Option<(String, Value)> {
    let thread = crate::reply_back::thread_of(&o.seat);
    let home = crate::seats::home_dir(|k| std::env::var(k).ok());
    record(o, told, thread, home.as_deref())
}

/// The record of a command that ran and whose result was not heard; none when that was said
/// already.
fn not_heard(o: &Open, why: &'static str) -> Option<(String, Value)> {
    if o.told || o.command.is_none() {
        return None;
    }
    tell(
        o,
        Told {
            failed: None,
            background: o.begun.then_some(ENDED),
            unheard: Some(why),
            ..Told::default()
        },
    )
}

/// One output line of a claude seat.
pub fn heard(seat: &str, line: &[u8], cut: bool) {
    hear(seat, line, cut, seen);
}

/// One output line of a codex seat.
pub fn heard_codex(seat: &str, line: &[u8], cut: bool) {
    hear(seat, line, cut, codex_seen);
}

fn hear(seat: &str, line: &[u8], cut: bool, read: fn(&[u8]) -> Vec<Seen>) {
    let Some(cwd) = seats().get(seat).cloned() else {
        return;
    };
    send(if cut {
        cut_records(seat, line)
    } else {
        records(seat, read(line), &cwd)
    });
}

fn send(records: Vec<(String, Value)>) {
    let Some(tx) = channel().get() else {
        return;
    };
    for r in records {
        let _ = tx.send(r);
    }
}

/// A result longer than aibd reads has no whole JSON, and is often the red one (afb95 r3 M1): a
/// command whose id is in it ran, and its result was not heard. With no open id in it (it may
/// come after the cut) that is said of each command of the seat's still open, but not of one
/// known to go on in the background. The calls stay open: a result heard later counts.
fn cut_records(seat: &str, line: &[u8]) -> Vec<(String, Value)> {
    let codex = mentions(line, b"item/completed") && mentions(line, CODEX.as_bytes());
    if !codex && !mentions(line, b"tool_result") {
        return Vec::new();
    }
    let mut lost = Vec::new();
    {
        let mut open = open_calls();
        let named: Vec<Call> = open
            .keys()
            .filter(|c| c.0 == seat && mentions(line, format!("\"{}\"", c.1).as_bytes()))
            .cloned()
            .collect();
        for (call, o) in open.iter_mut().filter(|(c, _)| c.0 == seat) {
            let this = if named.is_empty() {
                !o.going
            } else {
                named.contains(call)
            };
            if this && o.command.is_some() {
                lost.push(o.clone());
                o.told = true;
            }
        }
    }
    lost.iter().filter_map(|o| not_heard(o, CUT)).collect()
}

/// When a call began: now, or as long ago as its end says it ran.
fn began(input: &Value) -> (Instant, String) {
    let ago = Duration::from_millis(input["ran_ms"].as_u64().unwrap_or(0));
    let now = Instant::now();
    (
        now.checked_sub(ago).unwrap_or(now),
        crate::sessions::rfc3339_ago(ago),
    )
}

/// The records of what one output line of `seat` says; the calls still open are kept.
fn records(seat: &str, said: Vec<Seen>, cwd: &Path) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for s in said {
        match s {
            Seen::Use { id, name, input } => {
                let call = (seat.to_owned(), id);
                if closed().contains(&call) || open_calls().contains_key(&call) {
                    continue;
                }
                let path = file_of(&name, &input, cwd);
                let before = path.as_deref().and_then(sha12);
                let command = COMMAND_TOOLS
                    .contains(&name.as_str())
                    .then(|| input["command"].as_str().map(str::to_owned))
                    .flatten();
                let folder = input["cwd"].as_str().filter(|_| name == CODEX);
                let folder = folder.map(str::to_owned);
                let (at, started) = began(&input);
                let windows = name == "PowerShell";
                let read = |c: &String| aib_core::runs::read(c, windows).is_some();
                let begun = command.as_ref().is_some_and(read);
                let o = Open {
                    seat: seat.to_owned(),
                    cwd: cwd.to_path_buf(),
                    tool: name,
                    background: input["run_in_background"].as_bool() == Some(true),
                    going: false,
                    begun,
                    told: false,
                    path,
                    command,
                    before,
                    at,
                    started,
                    folder,
                };
                if begun {
                    out.extend(tell(&o, BEGUN));
                }
                open_calls().insert(call, o);
            }
            Seen::Done {
                id,
                failed,
                goes_on,
                none_ran,
            } => {
                let call = (seat.to_owned(), id);
                let Some(mut o) = open_calls().remove(&call) else {
                    continue;
                };
                // one refused (a hook, the person) never ran: it did not start (afb95 N1)
                let started = o.command.is_some() && !failed && (o.background || goes_on);
                if !started {
                    let told = Told {
                        failed: Some(failed),
                        background: o.begun.then_some(ENDED),
                        none_ran,
                        ..Told::default()
                    };
                    out.extend(tell(&o, told));
                    close(call);
                    continue;
                }
                if !o.begun {
                    out.extend(tell(&o, BEGUN));
                }
                (o.going, o.begun, o.told) = (true, true, false);
                open_calls().insert(call, o); // its end may still come
            }
            Seen::Ended { id, failed } => {
                let call = (seat.to_owned(), id);
                let Some(o) = open_calls().remove(&call) else {
                    continue;
                };
                let told = Told {
                    failed: Some(failed),
                    background: Some(ENDED),
                    ..Told::default()
                };
                out.extend(tell(&o, told));
                close(call);
            }
            Seen::Unheard { id, why } => {
                let call = (seat.to_owned(), id);
                let Some(o) = open_calls().remove(&call) else {
                    continue;
                };
                out.extend(not_heard(&o, why));
                close(call);
            }
            // a run of the tests not let run is no red one (aeb5c on fe76c4627 L2); any other
            // is recorded as it was, failed
            Seen::Denied { id } => {
                let call = (seat.to_owned(), id);
                let Some(o) = open_calls().remove(&call) else {
                    continue;
                };
                let told = Told {
                    failed: (!o.begun).then_some(true),
                    background: o.begun.then_some(ENDED),
                    refused: o.begun,
                    ..Told::default()
                };
                out.extend(tell(&o, told));
                close(call);
            }
            Seen::Refused { id } => {
                let call = (seat.to_owned(), id);
                let o = open_calls().remove(&call);
                if let Some(o) = o.filter(|o| o.begun) {
                    let told = Told {
                        background: Some(ENDED),
                        refused: true,
                        ..Told::default()
                    };
                    out.extend(tell(&o, told));
                }
                close(call);
            }
        }
    }
    out
}

/// W1 #6 (0eed7 VERIFY N2: every commit was "trial"): a work seat commits as itself, the
/// persona's name with the seat's short id, at an address that is never a real mailbox.
pub fn git_identity(seat_id: &str, name: &str) -> Vec<(String, String)> {
    let short = seat_id.strip_prefix("seat_").unwrap_or(seat_id);
    let short = &short[..short.len().min(5)];
    let who = format!("{name} ({short})");
    let mail = format!("{seat_id}@aibd.invalid");
    [
        ("GIT_AUTHOR_NAME", who.clone()),
        ("GIT_AUTHOR_EMAIL", mail.clone()),
        ("GIT_COMMITTER_NAME", who),
        ("GIT_COMMITTER_EMAIL", mail),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// A file tool and a command, as claude's stream-json gives them, become one record each;
    /// a read tool gives none.
    #[test]
    fn a_work_seats_file_change_and_command_are_each_one_record() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("clamp.js");
        std::fs::write(&f, "old").unwrap();
        let use_line = json!({"type":"assistant","message":{"content":[
            {"type":"text","text":"x"},
            {"type":"tool_use","id":"t1","name":"Edit","input":{"file_path":"clamp.js"}},
            {"type":"tool_use","id":"t2","name":"Bash","input":{"command":"node --test"}},
            {"type":"tool_use","id":"t3","name":"Read","input":{"file_path":"clamp.js"}}]}})
        .to_string();
        let s = seen(use_line.as_bytes());
        assert_eq!(s.len(), 3, "reason: tool_use_missed {s:?}");
        let mut open = Vec::new();
        for x in &s {
            if let Seen::Use { id, name, input } = x {
                let path = file_of(name, input, d.path());
                open.push((
                    id.clone(),
                    Open {
                        seat: "seat_ab".into(),
                        cwd: d.path().to_path_buf(),
                        tool: name.clone(),
                        before: path.as_deref().and_then(sha12),
                        path,
                        command: (name == "Bash")
                            .then(|| input["command"].as_str().map(str::to_owned))
                            .flatten(),
                        background: false,
                        going: false,
                        begun: false,
                        told: false,
                        at: Instant::now(),
                        started: String::new(),
                        folder: None,
                    },
                ));
            }
        }
        std::fs::write(&f, "new").unwrap();
        let done = json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"1 failed"}]}})
        .to_string();
        assert_eq!(
            seen(done.as_bytes()),
            vec![Seen::Done {
                id: "t2".into(),
                failed: true,
                goes_on: false,
                none_ran: false
            }]
        );
        let told = |failed| Told {
            failed: Some(failed),
            ..Told::default()
        };
        let (k, p) = record(&open[0].1, told(false), Some("th_1".into()), None).unwrap();
        assert_eq!(k, "seat.file_changed");
        assert_eq!(p["before"], sha12_of(b"old"), "reason: before_hash");
        assert_eq!(p["after"], sha12_of(b"new"), "reason: after_hash");
        assert_eq!(p["thread_id"], "th_1");
        assert_eq!(p["path"], "clamp.js", "reason: path_not_relative");
        let (k, p) = record(&open[1].1, told(true), None, None).unwrap();
        assert_eq!(k, "seat.command_ran");
        assert_eq!(p["command"], "node --test");
        assert_eq!(p["failed"], true, "reason: failure_lost");
        assert!(
            record(&open[2].1, told(false), None, None).is_none(),
            "reason: read_recorded"
        );
        assert!(seen(br#"{"type":"result","result":"ok"}"#).is_empty());
    }

    /// The payloads the lines give, one seat's, read by `read`.
    fn told_by(read: fn(&[u8]) -> Vec<Seen>, seat: &str, lines: &[Value]) -> Vec<Value> {
        lines
            .iter()
            .flat_map(|l| records(seat, read(l.to_string().as_bytes()), Path::new("/nowhere")))
            .map(|(_, p)| p)
            .collect()
    }

    /// The records the lines give, one seat's: `(failed, background)` of each command.
    fn said(seat: &str, lines: &[Value]) -> Vec<(Value, Value)> {
        told_by(seen, seat, lines)
            .iter()
            .map(|p| (p["failed"].clone(), p["background"].clone()))
            .collect()
    }

    /// `(failed, background, unheard)` of each record.
    fn whole(records: &[Value]) -> Vec<(Value, Value, Value)> {
        records
            .iter()
            .map(|p| {
                let of = |k: &str| p[k].clone();
                (of("failed"), of("background"), of("unheard"))
            })
            .collect()
    }

    fn bash(id: &str, input: Value) -> Value {
        json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":id,"name":"Bash","input":input}]}})
    }

    fn result(id: &str, content: Value) -> Value {
        json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":id,"is_error":false,"content":content}]}})
    }

    fn end(id: &str, status: &str, summary: &str) -> Value {
        json!({"type":"system","subtype":"task_notification","task_id":"b1",
               "tool_use_id":id,"status":status,"summary":summary})
    }

    const RUNNING: &str = "Command running in background with ID: b1. Output is written to: x";
    const MOVED: &str =
        "running 9 tests\nCommand did not complete within its 120s timeout and was \
         moved to the background (ID: b1). Output is being written to: x";

    /// afb95 r2 M1: a background command's result comes when it starts, `is_error` false: no
    /// word on red or green then, and its end says it. One in the foreground is as before.
    #[test]
    fn a_background_command_is_neither_green_nor_red_until_it_ends() {
        let none = || (Value::Null, json!("started"));
        let test = json!({"command":"make all"});
        let asked = json!({"command":"make all","run_in_background":true});
        // the other side first (R18): in the foreground the result is the end
        let lines = [bash("bg0", test.clone()), result("bg0", json!("ok"))];
        let fg = said("s_fg", &lines);
        assert_eq!(fg, [(json!(false), Value::Null)], "reason: foreground_lost");
        // asked for: known by the input alone, by the result's words alone, by its own field
        let s = said("s_1", &[bash("bg1", asked), result("bg1", json!("ok"))]);
        assert_eq!(s, [none()], "reason: started_taken_as_green input");
        let lines = [bash("bg2", test.clone()), result("bg2", json!(RUNNING))];
        let s = said("s_2", &lines);
        assert_eq!(s, [none()], "reason: started_taken_as_green words");
        let parts = json!([{"type":"text","text":MOVED}]);
        let s = said("s_3", &[bash("bg3", test.clone()), result("bg3", parts)]);
        assert_eq!(s, [none()], "reason: timed_out_taken_as_green");
        let mut field = result("bg4", json!("ok"));
        field["tool_use_result"] = json!({"backgroundTaskId":"b1"});
        let s = said("s_4", &[bash("bg4", test), field]);
        assert_eq!(s, [none()], "reason: started_taken_as_green field");
        // refused before it ran: nothing goes on, and it is said as any other that failed
        let asked = json!({"command":"make all","run_in_background":true});
        let mut refused = result("bg5", json!("not allowed"));
        refused["message"]["content"][0]["is_error"] = json!(true);
        let s = said("s_5", &[bash("bg5", asked), refused]);
        let failed = [(json!(true), Value::Null)];
        assert_eq!(s, failed, "reason: refused_is_running");
        // the ends: red, green, and one that says no code
        let red = "Background command \"all (exit code 0)\" failed with exit code 101";
        let s = said("s_1", &[end("bg1", "failed", red)]);
        let want = |failed: bool| [(json!(failed), json!("ended"))];
        assert_eq!(s, want(true), "reason: background_red_lost");
        let green = "Background command \"all\" completed (exit code 0)";
        let s = said("s_2", &[end("bg2", "completed", green)]);
        assert_eq!(s, want(false), "reason: background_green_lost");
        // stopped, and no code said: it is over, and its result was not heard (18992 r3 L1)
        let killed = "Background command \"exit code 0\" was stopped";
        let s = whole(&told_by(seen, "s_3", &[end("bg3", "killed", killed)]));
        let stopped = (Value::Null, json!("ended"), json!(STOPPED));
        assert_eq!(s, [stopped], "reason: end_guessed");
        let s = whole(&told_by(seen, "s_4", &[end("bg4", "failed", "it failed")]));
        let no_code = (Value::Null, json!("ended"), json!(NO_CODE));
        assert_eq!(s, [no_code], "reason: end_guessed no_code");
        // an end is told once, and only of a command heard
        let lines = [end("bg1", "failed", red), end("bg9", "failed", red)];
        let s = said("s_1", &lines);
        assert!(s.is_empty(), "reason: end_told_again {s:?}");
    }

    /// A background command's end is not an act of the seat's (its wait would turn to work, and
    /// a build would be counted twice); its start and any other record are.
    #[test]
    fn a_background_commands_end_is_no_act_of_the_seats() {
        let act = |background: Value| is_act(&json!({ "background": background }));
        assert!(act(Value::Null), "reason: foreground_no_act");
        assert!(act(json!("started")), "reason: start_no_act");
        assert!(!act(json!("ended")), "reason: end_an_act");
        let lost = |why: &str| is_act(&json!({ "background": null, "unheard": why }));
        assert!(lost(CUT), "reason: cut_no_act");
        assert!(!lost(GONE), "reason: left_an_act");
    }

    /// The records a cut line gives.
    fn cut(seat: &str, line: &Value) -> Vec<(Value, Value, Value)> {
        let mut l = line.to_string().into_bytes();
        l.truncate(l.len() - 8);
        let got: Vec<Value> = cut_records(seat, &l).into_iter().map(|(_, p)| p).collect();
        whole(&got)
    }

    /// afb95 r3 M1: a result whose line was cut was not heard; one heard later counts.
    #[test]
    fn a_command_whose_result_line_was_cut_is_recorded_as_not_heard() {
        let test = json!({"command":"make b"});
        let lost = || (Value::Null, Value::Null, json!(CUT));
        said("c_1", &[bash("x1", test.clone()), bash("x2", test.clone())]);
        let long = result("x1", json!("running 900 tests"));
        assert_eq!(cut("c_1", &long), [lost()], "reason: cut_result_dropped");
        assert!(cut("c_1", &long).is_empty(), "reason: cut_told_twice");
        assert!(cut("c_2", &long).is_empty(), "reason: cut_of_another_seat");
        let s = said("c_1", &[result("x1", json!("ok"))]);
        assert_eq!(s, [(json!(false), Value::Null)], "reason: later_lost");
        // a cut result of a tool that runs nothing is not a command's
        let read = json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"r1","name":"Read","input":{"file_path":"a"}}]}});
        said("c_3", &[bash("x3", test.clone()), read]);
        assert!(cut("c_3", &result("r1", json!("long"))).is_empty());
        // its id after the cut: said of every one open, not of one in the background
        let asked = json!({"command":"make c","run_in_background":true});
        said("c_3", &[bash("x4", asked), result("x4", json!("ok"))]);
        let none = result("not_there", json!("long"));
        assert_eq!(cut("c_3", &none), [lost()], "reason: cut_id_not_found");
        // a line that is no result says nothing
        said("c_4", &[bash("x5", test)]);
        assert!(cut("c_4", &bash("x6", json!({"command":"x5"}))).is_empty());
    }

    /// afb95 r3 M1: what a seat's last session left open ran, and its result was not heard; its
    /// record says when it began, so one begun later and heard is the last.
    #[test]
    fn a_command_left_open_by_a_session_is_recorded_as_not_heard() {
        let asked = json!({"command":"make a","run_in_background":true});
        said("g_1", &[bash("g1", asked), result("g1", json!("ok"))]);
        said("g_1", &[bash("g2", json!({"command":"make b"}))]);
        let mut gone: Vec<Value> = left("g_1").into_iter().map(|(_, p)| p).collect();
        gone.sort_by_key(|p| p["command"].as_str().map(str::to_owned));
        let on: Vec<_> = gone
            .iter()
            .map(|p| (p["command"].clone(), p["background"].clone()))
            .collect();
        let want = [
            (json!("make a"), json!("ended")),
            (json!("make b"), Value::Null),
        ];
        assert_eq!(on, want, "reason: left_dropped");
        for p in &gone {
            assert_eq!(p["unheard"], GONE, "reason: left_unsaid");
            assert_eq!(p["started_at"].as_str().map(str::len), Some(24));
        }
        assert!(left("g_1").is_empty(), "reason: left_told_twice");
    }

    /// 18992 on dd2055918 L1: one that began and did not end is going on.
    #[test]
    fn a_command_that_has_not_ended_is_told_as_going_on() {
        let test = json!({"command": "/bin/zsh -lc 'cargo test'"});
        let start = codex("item/started", "item_1", test);
        told_by(codex_seen, "o_1", &[start]);
        let on = open_runs("o_1");
        assert_eq!(on.len(), 1, "reason: open_dropped");
        assert_eq!(on[0]["background"], STARTED, "reason: open_not_going_on");
        assert_eq!(on[0]["kind"], "tests");
        assert!(open_runs("o_2").is_empty(), "reason: anothers");
        // a file tool runs nothing
        let edit = json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"o2","name":"Edit","input":{"file_path":"a"}}]}});
        said("o_3", &[edit]);
        assert!(open_runs("o_3").is_empty(), "reason: an_edit_going_on");
        let more = json!({"status": "completed", "exitCode": 0});
        let end = codex("item/completed", "item_1", more);
        told_by(codex_seen, "o_1", &[end]);
        assert!(open_runs("o_1").is_empty(), "reason: ended_going_on");
    }

    /// 2.1.5 做法 r3 §1: what a command is, read before it is masked.
    #[test]
    fn a_record_says_what_its_command_is() {
        let of = |command: &str, folder: Option<&str>| {
            let more = json!({"command": command, "cwd": folder});
            let line = codex("item/started", "k1", more);
            told_by(codex_seen, "k_1", &[line]);
            let call = ("k_1".to_owned(), "k1".to_owned());
            let o = open_calls().remove(&call).unwrap();
            told_of(&o, command, Some(&key::Key::new([7; 32])))
        };
        let name = "a_test_whose_name_is_longer_than_the_mask_lets";
        let one = of(&format!("cargo test {name}_1"), Some("/a"));
        assert_eq!((one.0, one.1), (Some("tests"), true));
        assert_eq!(one, of(&format!("cargo test {name}_1"), Some("/a")));
        let two = of(&format!("cargo test {name}_2"), Some("/a"));
        assert_ne!(one.2, two.2, "reason: masked_alike_is_one");
        let away = of(&format!("cargo test {name}_1"), Some("/b"));
        assert_ne!(one.2, away.2, "reason: another_folder_is_one");
        let piped = of("cargo test | tail", None);
        assert_eq!((piped.0, piped.1), (Some("tests"), false));
        assert_eq!(of("git log", None), (None, false, None));
    }

    /// afb95 r3 L1: a name typed wrong runs no test and ends with 0.
    #[test]
    fn a_run_of_no_test_says_so() {
        let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored";
        let of = |id: &str, text: Value| {
            let test = bash(id, json!({"command":"cargo test not_there"}));
            told_by(seen, "n_1", &[test, result(id, text)])[1]["none_ran"].clone()
        };
        assert_eq!(of("n1", json!(none)), true, "reason: no_test_unsaid");
        assert_eq!(of("n2", json!([{"type":"text","text":none}])), true);
        let some = json!("test result: ok. 3 passed; 0 failed;");
        assert_eq!(of("n3", some), false, "reason: some_taken_as_none");
        let more = json!({"status":"completed","exitCode":0,"aggregatedOutput":none,
            "command":"cargo test x"});
        let s = told_by(codex_seen, "n_2", &[codex("item/completed", "n4", more)]);
        assert_eq!(s[1]["none_ran"], true, "reason: codex_no_test_unsaid");
    }

    /// afb95 on dd2055918 L1: a test command's beginning is recorded, and only that is an act;
    /// one that was not let run has it taken back.
    #[test]
    fn a_test_run_is_recorded_when_it_begins_and_when_it_ends() {
        let test = || json!({"command":"cargo test"});
        let s = told_by(seen, "e_1", &[bash("e1", test())]);
        let begun = (Value::Null, json!("started"), Value::Null);
        assert_eq!(
            whole(&s),
            std::slice::from_ref(&begun),
            "reason: beginning_unsaid"
        );
        assert!(is_act(&s[0]), "reason: beginning_no_act");
        let end = told_by(seen, "e_1", &[result("e1", json!("ok"))]);
        let want = (json!(false), json!("ended"), Value::Null);
        assert_eq!(whole(&end), [want], "reason: end_lost");
        assert!(!is_act(&end[0]), "reason: one_act_counted_twice");
        assert_eq!(s[0]["started_at"], end[0]["started_at"]);
        // asked to go on in the background: its beginning is said once
        let asked = json!({"command":"cargo test","run_in_background":true});
        let lines = [bash("e2", asked), result("e2", json!("ok"))];
        let s = told_by(seen, "e_1", &lines);
        assert_eq!(
            whole(&s),
            std::slice::from_ref(&begun),
            "reason: beginning_said_twice"
        );
        let no = json!({"command":"cargo test","status":"declined"});
        let lines = [
            codex("item/started", "e3", test()),
            codex("item/completed", "e3", no),
        ];
        let s = told_by(codex_seen, "e_2", &lines);
        let back = (Value::Null, json!("ended"), Value::Null);
        assert_eq!(whole(&s), [begun, back], "reason: refused_left_open");
        assert_eq!(s[1]["refused"], true, "reason: refused_unsaid");
    }

    /// aeb5c on fe76c4627 L2: a seat in 沙盒開發 may run `node --test` and not `cd a && node
    /// --test`: the second did not run, so it is no red one. Any other is recorded as before, and
    /// a red run that prints the same words is red.
    #[test]
    fn a_test_run_claude_did_not_let_run_is_not_red() {
        let words = "Permission to use Bash has been denied because Claude Code is running in \
                     don't ask mode. IMPORTANT: You *may* attempt";
        let red = |id: &str, said: &str| {
            let mut r = result(id, json!(said));
            r["message"]["content"][0]["is_error"] = json!(true);
            r
        };
        let test = || json!({"command":"cd a && node --test"});
        let s = told_by(seen, "d_1", &[bash("d1", test()), red("d1", words)]);
        let begun = (Value::Null, json!("started"), Value::Null);
        let back = (Value::Null, json!("ended"), Value::Null);
        assert_eq!(whole(&s), [begun.clone(), back], "reason: denied_is_red");
        assert_eq!(s[1]["refused"], true, "reason: not_let_run_unsaid");
        let other = bash("d2", json!({"command":"make all"}));
        let s = told_by(seen, "d_1", &[other, red("d2", words)]);
        let failed = (json!(true), Value::Null, Value::Null);
        assert_eq!(whole(&s), [failed], "reason: another_command_lost");
        let ran = format!("Exit code 1\n{words}");
        let s = told_by(seen, "d_1", &[bash("d3", test()), red("d3", &ran)]);
        let ended = (json!(true), json!("ended"), Value::Null);
        let want = [begun, ended];
        assert_eq!(whole(&s), want, "reason: red_taken_as_not_run");
        let parts = json!([{"type":"text","text":"Exit code 1"},{"type":"text","text":words}]);
        let mut later = red("d4", "");
        later["message"]["content"][0]["content"] = parts;
        let s = told_by(seen, "d_1", &[bash("d4", test()), later]);
        assert_eq!(whole(&s), want, "reason: a_later_text_read");
    }

    /// claude's tool on Windows runs commands too.
    #[test]
    fn a_powershell_command_is_one_record() {
        let mut line = bash("p1", json!({"command":"make"}));
        line["message"]["content"][0]["name"] = json!("PowerShell");
        let s = said("p_1", &[line, result("p1", json!("ok"))]);
        assert_eq!(s, [(json!(false), Value::Null)], "reason: powershell");
    }

    /// One `commandExecution` line of codex's.
    fn codex(method: &str, id: &str, more: Value) -> Value {
        let mut item = json!({"type": CODEX, "id": id, "cwd": "/w",
            "command": "/bin/zsh -lc 'make'", "status": "inProgress"});
        if let (Some(i), Some(m)) = (item.as_object_mut(), more.as_object()) {
            i.extend(m.clone());
        }
        json!({"method": method, "params": {"threadId": "t", "item": item}})
    }

    /// 2.1.5 做法 r3 §2: each status codex has, with and without its exit code, of each source.
    #[test]
    fn a_codex_command_says_how_it_ended() {
        let green = (json!(false), Value::Null, Value::Null);
        let red = (json!(true), Value::Null, Value::Null);
        let lost = (Value::Null, Value::Null, json!(NO_CODE));
        let on = (Value::Null, json!("started"), Value::Null);
        let cases = [
            ("completed", json!(0), Some(green)),
            ("completed", json!(101), Some(red.clone())),
            ("completed", Value::Null, Some(lost.clone())),
            ("failed", json!(101), Some(red)),
            ("failed", json!(0), Some(lost.clone())),
            ("failed", Value::Null, Some(lost.clone())),
            ("declined", Value::Null, None),
            ("declined", json!(0), None),
            ("inProgress", Value::Null, Some(on)),
            ("not known", json!(0), Some(lost)),
        ];
        let mut n = 0;
        for (status, code, want) in &cases {
            for (source, ai) in [
                ("agent", true),
                ("unifiedExecStartup", true),
                ("userShell", false),
                ("unifiedExecInteraction", false),
            ] {
                n += 1;
                let id = format!("i{n}");
                let start = codex("item/started", &id, json!({ "source": source }));
                let more = json!({"source": source, "status": status, "exitCode": code});
                let end = codex("item/completed", &id, more);
                let got = whole(&told_by(codex_seen, "x_1", &[start, end]));
                let want: Vec<_> = want.iter().filter(|_| ai).cloned().collect();
                assert_eq!(got, want, "reason: codex_end {status} {code} {source}");
            }
        }
        assert_eq!(n, 40);
    }

    #[test]
    fn a_codex_command_is_told_once_and_counts_without_its_start() {
        let end = |id: &str, code: i64| {
            let more = json!({"status": "completed", "exitCode": code, "durationMs": 2000});
            codex("item/completed", id, more)
        };
        let s = told_by(codex_seen, "x_2", &[end("item_1", 1), end("item_1", 1)]);
        assert_eq!(s.len(), 1, "reason: codex_end_told_twice");
        assert_eq!(s[0]["failed"], true, "reason: codex_red_lost");
        assert_eq!(s[0]["command"], "/bin/zsh -lc 'make'");
        assert!(s[0]["secs"].as_f64().unwrap() >= 2.0, "reason: ran_ms_lost");
        // another seat counts its own from one
        let s = told_by(codex_seen, "x_3", &[end("item_1", 0)]);
        assert_eq!(s.len(), 1, "reason: codex_id_of_another_seat");
        // one that went on, and then ended
        let on = codex("item/completed", "item_2", json!({}));
        let s = whole(&told_by(codex_seen, "x_2", &[on, end("item_2", 1)]));
        let want = [
            (Value::Null, json!("started"), Value::Null),
            (json!(true), json!("ended"), Value::Null),
        ];
        assert_eq!(s, want, "reason: codex_late_end");
        // a request of codex's own, and a line that is another item's
        let mut asks = end("item_3", 0);
        asks["id"] = json!(7);
        let mut other = end("item_4", 0);
        other["params"]["item"]["type"] = json!("agentMessage");
        other["params"]["item"]["text"] = json!(CODEX);
        assert!(told_by(codex_seen, "x_2", &[asks, other]).is_empty());
        // cut: the command started, and its end was not heard
        let start = codex("item/started", "item_1", json!({}));
        told_by(codex_seen, "x_4", &[start]);
        let lost = (Value::Null, Value::Null, json!(CUT));
        assert_eq!(cut("x_4", &end("item_1", 1)), [lost], "reason: codex_cut");
    }

    fn sha12_of(b: &[u8]) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(b)
            .iter()
            .take(6)
            .map(|x| format!("{x:02x}"))
            .collect()
    }

    /// 0eed7 VERIFYPLAN E5: no home folder, no key-like run, long commands cut.
    #[test]
    fn a_record_says_no_home_folder_and_no_key_shape() {
        let home = Path::new("/Users/someone");
        let s = scrub(
            "cat /Users/someone/.ssh/id && echo sk-ant-abcdefghijklmnopqrstuvwxyz0123",
            Some(home),
        );
        assert!(!s.contains("/Users/someone"), "reason: home_kept {s}");
        assert!(s.contains("~/.ssh/id"), "{s}");
        assert!(!s.contains("abcdefghijklmnop"), "reason: key_kept {s}");
        assert!(s.contains("<masked "), "{s}");
        assert_eq!(scrub("node --test", Some(home)), "node --test");
        let s = scrub("mysql -phunter2 && cargo test", Some(home));
        assert_eq!(s, "mysql -p*** && cargo test", "reason: password_kept");
        let long = scrub(&"a ".repeat(400), None);
        assert_eq!(long.chars().count(), COMMAND_MAX + 1, "reason: not_cut");
    }

    /// 0eed7 VERIFY N2: two work seats commit under two names.
    #[test]
    fn each_work_seat_commits_as_itself() {
        let a = git_identity("seat_abcdef0123", "作者");
        let b = git_identity("seat_99999aaaa", "審查");
        let get = |v: &[(String, String)], k: &str| {
            v.iter()
                .find(|(x, _)| x == k)
                .map(|(_, y)| y.clone())
                .unwrap()
        };
        assert_eq!(get(&a, "GIT_AUTHOR_NAME"), "作者 (abcde)");
        assert_eq!(
            get(&a, "GIT_COMMITTER_EMAIL"),
            "seat_abcdef0123@aibd.invalid"
        );
        assert_ne!(
            get(&a, "GIT_AUTHOR_NAME"),
            get(&b, "GIT_AUTHOR_NAME"),
            "reason: same_identity"
        );
    }
}
