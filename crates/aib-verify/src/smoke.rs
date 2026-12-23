//! `aib-verify api-smoke` and `aib-verify sessions-smoke`: the two checks the release workflow
//! runs on a built aibd, before the upload and again on what was uploaded, on macOS and Windows
//! (Andy 12-22: Python that AIB 2.0 needs is rewritten in Rust; were scripts/aibd-api-smoke.py,
//! 043dd 11-08, and scripts/aibd-sessions-smoke.py, 1ced7 11-09).
//!
//! Both start aibd with `AIBD_BIND=127.0.0.1:0` (the OS picks a free port) and `AIBD_DATA_DIR` in
//! a new temporary folder, never the user's own, with its output in a file (a pipe can be held
//! open by a leftover child), and read its start-up line `{"listening", "token_file"}`. Only the
//! process they started is ever signalled, through its handle; the folder is removed after.
//! Each prints one JSON line with every result.
//!
//! **api-smoke**: the address is loopback with a real port, `run/aibd.json` names the process
//! started here, and each question of [`ASKED`] gets exactly the status and the JSON field the
//! guard contract gives (aib-core ErrorCode). Any other answer (500, 404, another code, no body)
//! fails; nothing answering at all is told as a network error.
//!
//! **sessions-smoke**: opens a program that has a grandchild (`aib-fixture-tree smoke-tree`, the
//! only program the policy lists), closes the session, and checks that the whole tree is gone.
//! - 404 / 405 on POST = this aibd has no sessions API: skipped (exit 0), with `--require` exit 1.
//! - DELETE must say it is done the way the contract allows ([`done_ok`]), with no survivors, and
//!   every pid (session, child, grandchild) must be seen gone from outside within 10 s.
//! - "Gone" needs proof: [`alive`] answers alive / gone / unknown, and unknown is never gone
//!   (bb7dc #537 High 2).
//! - No pid is ever signalled here (it may have been reused, bb7dc #537 High 1): the fixture and
//!   its child exit by themselves once the stop file is there; any still running are told as
//!   `leftovers_running`.
//!
//! exit: 0 pass or skipped, 1 a check failed, 2 usage or a file is missing.

use crate::http;
use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const USAGE: &str = "       aib-verify api-smoke <aibd> [--timeout S]
       aib-verify sessions-smoke <aibd> --fixture <aib-fixture-tree> [--require] [--timeout S] [--marker-timeout S]";

/// Most of an answer that is read.
const ANSWER_MAX: usize = 80 * 1024;

type Results = Map<String, Value>;

// ---- one question to aibd ----------------------------------------------------------------

/// The status and the JSON body (`None`: no body, or not JSON).
type Answer = (u16, Option<Value>);

struct Ask<'a> {
    method: &'a str,
    path: &'a str,
    token: Option<&'a str>,
    /// The `Host` header, when it is not the address asked.
    host: Option<&'a str>,
    body: Option<&'a Value>,
    timeout: Duration,
}

impl<'a> Ask<'a> {
    fn get(path: &'a str, token: Option<&'a str>) -> Ask<'a> {
        Ask {
            method: "GET",
            path,
            token,
            host: None,
            body: None,
            timeout: Duration::from_secs(10),
        }
    }
}

/// Asks on a connection of its own, straight to loopback (never through a proxy). `Err` = nothing
/// answered: the kind of network error.
fn ask(addr: SocketAddr, q: &Ask<'_>) -> Result<Answer, String> {
    let kind = |e: std::io::Error| format!("{:?}", e.kind());
    let end = Instant::now() + q.timeout;
    let mut s = TcpStream::connect_timeout(&addr, q.timeout).map_err(kind)?;
    s.set_write_timeout(Some(q.timeout)).map_err(kind)?;
    let own = addr.to_string();
    let body = q.body.map(Value::to_string).unwrap_or_default();
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        q.method,
        q.path,
        q.host.unwrap_or(&own)
    );
    if let Some(t) = q.token {
        head += &format!("Authorization: Bearer {t}\r\n");
    }
    if q.body.is_some() {
        head += &format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
    }
    s.write_all(format!("{head}\r\n{body}").as_bytes())
        .map_err(kind)?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    while !http::whole(&raw) && raw.len() < ANSWER_MAX {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("TimedOut".to_owned());
        }
        s.set_read_timeout(Some(left)).map_err(kind)?;
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(kind(e)),
        }
    }
    let code = http::status(&raw).ok_or_else(|| "NoHttpAnswer".to_owned())?;
    let json = http::parse(&raw)
        .ok()
        .map(|(_, v)| v)
        .filter(|v| !v.is_null());
    Ok((code, json))
}

// ---- the aibd under test -----------------------------------------------------------------

/// The aibd a smoke started; dropped without [`Started::stop`], it is ended.
struct Started {
    child: Child,
    err: PathBuf,
}

/// The start-up line: where it listens and where the token is.
struct Line {
    listening: String,
    token_file: PathBuf,
}

impl Started {
    fn new(exe: &Path, work: &Path, policy: Option<&Path>) -> std::io::Result<Started> {
        let err = work.join("err.txt");
        let mut c = Command::new(exe);
        c.env("AIBD_BIND", "127.0.0.1:0")
            .env("AIBD_DATA_DIR", work.join("data"))
            .env_remove("AIBD_ALLOWED_ORIGINS")
            .env_remove("AIBD_SESSION_POLICY")
            .stdin(Stdio::null())
            .stdout(File::create(work.join("out.txt"))?)
            .stderr(File::create(&err)?);
        if let Some(p) = policy {
            c.env("AIBD_SESSION_POLICY", p);
        }
        Ok(Started {
            child: c.spawn()?,
            err,
        })
    }

    fn ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// aibd prints one JSON line when it listens; tracing goes to stderr.
    fn line(&mut self, work: &Path, wait: Duration) -> Option<Line> {
        let end = Instant::now() + wait;
        while Instant::now() < end {
            if self.ended() {
                return None;
            }
            let raw = std::fs::read(work.join("out.txt")).unwrap_or_default();
            let text = String::from_utf8_lossy(&raw);
            let found = text
                .split_inclusive('\n')
                .filter(|l| l.ends_with('\n'))
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find_map(|v| {
                    Some(Line {
                        listening: v["listening"].as_str()?.to_owned(),
                        token_file: PathBuf::from(v["token_file"].as_str().unwrap_or_default()),
                    })
                });
            if found.is_some() {
                return found;
            }
            pause(100);
        }
        None
    }

    /// The last lines it wrote to stderr.
    fn tail(&self) -> Value {
        let raw = std::fs::read(&self.err).unwrap_or_default();
        let text = String::from_utf8_lossy(&raw);
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        json!(lines[lines.len().saturating_sub(3)..])
    }

    /// Ends the process started here, politely first where the OS has a polite signal.
    fn stop(&mut self) -> &'static str {
        if self.ended() {
            return "already_exited";
        }
        // our own child, not reaped yet: its pid cannot have been given to another program
        if cfg!(unix)
            && crate::daemon::signal(self.child.id(), "INT")
            && until(5.0, || self.ended())
        {
            return "sigint";
        }
        let _ = self.child.kill();
        if until(5.0, || self.ended()) {
            "killed"
        } else {
            "error:still_running"
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Whether `done` becomes true within `seconds`; asked once more at the end.
fn until(seconds: f64, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    while Instant::now() < end {
        if done() {
            return true;
        }
        pause(100);
    }
    done()
}

/// A new folder in the system's temporary one.
fn work_dir(name: &str) -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let p = std::env::temp_dir().join(format!("{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&p)?;
    Ok(p)
}

/// Windows lets go of a file a moment after its program ended.
fn remove(work: &Path) -> bool {
    until(5.0, || {
        let _ = std::fs::remove_dir_all(work);
        !work.exists()
    })
}

fn token(file: &Path) -> String {
    std::fs::read_to_string(file)
        .map(|t| t.trim().to_owned())
        .unwrap_or_default()
}

// ---- api-smoke ---------------------------------------------------------------------------

const UNAUTHORIZED: Option<(&str, &str)> = Some(("code", "unauthorized"));

#[derive(Clone, Copy)]
enum Token {
    None,
    Right,
    Wrong,
}

struct Asked {
    key: &'static str,
    path: &'static str,
    token: Token,
    host: Option<&'static str>,
    status: u16,
    field: Option<(&'static str, &'static str)>,
}

const fn asked(
    key: &'static str,
    path: &'static str,
    token: Token,
    host: Option<&'static str>,
    status: u16,
    field: Option<(&'static str, &'static str)>,
) -> Asked {
    Asked {
        key,
        path,
        token,
        host,
        status,
        field,
    }
}

const HEALTH: &str = "/api/v1/health";
const METRICS: &str = "/api/v1/metrics";
const EVENTS: &str = "/api/v1/events";

/// What is asked, and the exact answer the guard contract gives.
const ASKED: [Asked; 7] = [
    asked(
        "health_noauth",
        HEALTH,
        Token::None,
        None,
        200,
        Some(("status", "ok")),
    ),
    asked(
        "metrics_noauth",
        METRICS,
        Token::None,
        None,
        401,
        UNAUTHORIZED,
    ),
    asked(
        "events_noauth",
        EVENTS,
        Token::None,
        None,
        401,
        UNAUTHORIZED,
    ),
    asked("metrics_auth", METRICS, Token::Right, None, 200, None),
    asked("events_auth", EVENTS, Token::Right, None, 200, None),
    asked(
        "metrics_wrong_token",
        METRICS,
        Token::Wrong,
        None,
        401,
        UNAUTHORIZED,
    ),
    // DNS rebinding guard
    asked(
        "health_bad_host",
        HEALTH,
        Token::None,
        Some("evil.example"),
        403,
        Some(("code", "host_not_allowed")),
    ),
];

/// `None` when the answer is exactly what the contract says, else why not.
fn wrong(a: &Asked, (status, body): &Answer) -> Option<String> {
    if *status != a.status {
        return Some(format!("status {status}, want {}", a.status));
    }
    let (name, want) = a.field?;
    let have = body.as_ref().and_then(|b| b.get(name));
    if have.and_then(Value::as_str) == Some(want) {
        return None;
    }
    let have = have.map_or_else(|| "nothing".to_owned(), Value::to_string);
    Some(format!("{name} {have}, want \"{want}\""))
}

fn api(exe: &Path, work: &Path, wait: Duration, res: &mut Results) -> bool {
    let mut d = match Started::new(exe, work, None) {
        Ok(d) => d,
        Err(e) => {
            res.insert("start_error".into(), json!(e.to_string()));
            return false;
        }
    };
    let pid = d.child.id();
    res.insert("pid".into(), json!(pid));
    let line = d.line(work, wait);
    res.insert("started".into(), json!(line.is_some()));
    let ok = line.is_some_and(|l| {
        res.insert("listening".into(), json!(l.listening));
        let addr = l.listening.parse::<SocketAddr>().ok();
        let addr = addr.filter(|a| a.ip().is_loopback() && a.is_ipv4() && a.port() > 0);
        let token = token(&l.token_file);
        let run = l.token_file.with_file_name("aibd.json");
        let ours = std::fs::read_to_string(run)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v["pid"].as_u64() == Some(u64::from(pid)));
        res.insert("loopback".into(), json!(addr.is_some()));
        res.insert("token_read".into(), json!(!token.is_empty()));
        res.insert("run_info_pid_is_ours".into(), json!(ours));
        let Some(addr) = addr else { return false };
        let failed = answers(addr, &token, res);
        let fine = !token.is_empty() && ours && failed.is_empty();
        if !failed.is_empty() {
            res.insert("failed".into(), Value::Object(failed));
        }
        fine
    });
    let how = d.stop();
    res.insert("stopped".into(), json!(how));
    res.insert("exited".into(), json!(d.ended()));
    if !ok {
        res.insert("err_tail".into(), d.tail());
    }
    ok && !how.starts_with("error")
}

/// Asks everything; what was answered wrongly.
fn answers(addr: SocketAddr, token: &str, res: &mut Results) -> Results {
    let mut failed = Map::new();
    for a in &ASKED {
        let q = Ask {
            token: match a.token {
                Token::None => None,
                Token::Right => Some(token),
                Token::Wrong => Some("smoke-wrong-token"),
            },
            host: a.host,
            timeout: Duration::from_secs(5),
            ..Ask::get(a.path, None)
        };
        let why = match ask(addr, &q) {
            Ok(got) => {
                res.insert(a.key.into(), json!(got.0));
                wrong(a, &got)
            }
            Err(e) => {
                res.insert(a.key.into(), json!(0));
                Some(format!("network error {e}"))
            }
        };
        if let Some(why) = why {
            failed.insert(a.key.into(), json!(why));
        }
    }
    failed
}

// ---- sessions-smoke ----------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    Alive,
    Gone,
    /// It could not be told; never counted as gone.
    Unknown,
}

impl Life {
    fn word(self) -> &'static str {
        match self {
            Life::Alive => "alive",
            Life::Gone => "gone",
            Life::Unknown => "unknown",
        }
    }
}

/// What `ps -o stat= -p <pid>` said. Not listed is exit 1 with nothing written; a zombie has
/// ended and only waits to be reaped.
fn life_from_ps(rc: Option<i32>, out: &str, err: &str) -> Life {
    match (rc, out.trim()) {
        (Some(0), s) if s.starts_with('Z') => Life::Gone,
        (Some(0), s) if !s.is_empty() => Life::Alive,
        (Some(1), "") if err.trim().is_empty() => Life::Gone,
        _ => Life::Unknown,
    }
}

/// What `tasklist /FI "PID eq <pid>" /FO CSV /NH` said. A process has a row of quoted fields
/// with the pid second; no process gives one line of plain words (in the system's language);
/// on stderr only its `INFO:` line is taken for that.
fn life_from_tasklist(pid: u32, rc: Option<i32>, out: &str, err: &str) -> Life {
    let none = |s: &str| s.trim_start().starts_with("INFO:") && s.trim().lines().count() == 1;
    if rc == Some(0) && out.trim().is_empty() && none(err) {
        return Life::Gone;
    }
    let rows: Vec<&str> = out.lines().filter(|l| !l.trim().is_empty()).collect();
    let bad = |l: &&str| ["ERROR:", "WARNING:"].iter().any(|w| l.contains(w));
    if rc != Some(0) || rows.is_empty() || rows.iter().any(bad) || err.contains("ERROR:") {
        return Life::Unknown;
    }
    let field = format!("\",\"{pid}\",\"");
    if rows.iter().any(|r| r.contains(&field)) {
        Life::Alive
    } else if rows.iter().any(|r| r.trim_start().starts_with('"')) {
        Life::Unknown // rows, but not of this pid: not the answer that was asked for
    } else {
        Life::Gone
    }
}

/// Whether the process is there, seen from outside.
pub fn alive(pid: u32) -> Life {
    if pid == 0 {
        return Life::Unknown;
    }
    let run = |c: &mut Command| c.stdin(Stdio::null()).output().ok();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if cfg!(windows) {
        let mut c = Command::new("tasklist");
        c.args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]);
        run(&mut c).map_or(Life::Unknown, |o| {
            life_from_tasklist(pid, o.status.code(), &text(&o.stdout), &text(&o.stderr))
        })
    } else {
        let mut c = Command::new("ps");
        c.args(["-o", "stat=", "-p", &pid.to_string()]);
        run(&mut c).map_or(Life::Unknown, |o| {
            life_from_ps(o.status.code(), &text(&o.stdout), &text(&o.stderr))
        })
    }
}

/// Whether a DELETE answer says "done" the way the contract allows (CONTRACT-sessions-preview2,
/// a63ab 11-09 on #539 M2 = B): `killed` + `clean` everywhere; elsewhere than on Windows also
/// `stop_unconfirmed` + `unverified` for the reason `observed_clean`; never with a survivor.
fn done_ok(answer: &Value, windows: bool) -> bool {
    let stop = &answer["stop"];
    if !stop["survivors"].as_array().is_some_and(Vec::is_empty) {
        return false;
    }
    match (answer["state"].as_str(), stop["status"].as_str()) {
        (Some("killed"), Some("clean")) => true,
        (Some("stop_unconfirmed"), Some("unverified")) => {
            !windows && stop["reason"] == "observed_clean"
        }
        _ => false,
    }
}

struct Limits {
    /// For aibd's start-up line.
    start: Duration,
    /// For the marker of the program aibd started: a limit of its own, so a wider wait for the
    /// start never widens this one (bb7dc #537).
    marker: Duration,
}

/// The two pids the fixture writes: its own and its child's.
fn read_marker(p: &Path) -> Option<(u32, u32)> {
    let t = std::fs::read_to_string(p).ok()?;
    let mut n = t.split_whitespace().map(str::parse::<u32>);
    Some((n.next()?.ok()?, n.next()?.ok()?))
}

fn sessions(
    exe: &Path,
    fixture: &Path,
    work: &Path,
    limits: &Limits,
    require: bool,
    res: &mut Results,
) -> bool {
    let policy = work.join("session-policy.json");
    // M1 gate (043dd 11-09): aibd starts only listed programs; exactly the one started here
    let list =
        json!({ "programs": [{ "name": "aib-fixture-tree", "path": fixture, "signer": null }] });
    let started = std::fs::write(&policy, list.to_string())
        .and_then(|()| Started::new(exe, work, Some(&policy)));
    let mut d = match started {
        Ok(d) => d,
        Err(e) => {
            res.insert("start_error".into(), json!(e.to_string()));
            return false;
        }
    };
    let line = d.line(work, limits.start);
    res.insert("started".into(), json!(line.is_some()));
    let mut pids = Vec::new();
    let stop_file = work.join("stop");
    let ok = match line {
        Some(l) => tree(
            &l, fixture, work, &stop_file, limits, require, res, &mut pids,
        ),
        None => {
            // a start that never came is evidence, not a verdict: how long it was waited for
            res.insert("start_wait_s".into(), json!(limits.start.as_secs_f64()));
            res.insert("alive_at_timeout".into(), json!(!d.ended()));
            res.insert("err_tail".into(), d.tail());
            false
        }
    };
    // no pid is signalled: the fixture and its child end on the stop file
    let _ = File::create(&stop_file);
    let left = |pids: &[u32]| -> Vec<u32> {
        let mut p = pids.to_vec();
        p.retain(|p| alive(*p) != Life::Gone);
        p
    };
    if !until(5.0, || left(&pids).is_empty()) {
        res.insert("leftovers_running".into(), json!(left(&pids)));
    }
    res.insert("stopped".into(), json!(d.stop()));
    ok
}

/// Opens the program, closes it, and looks at its tree from outside.
#[allow(clippy::too_many_arguments)] // the parts of one run, used once
fn tree(
    line: &Line,
    fixture: &Path,
    work: &Path,
    stop_file: &Path,
    limits: &Limits,
    require: bool,
    res: &mut Results,
    pids: &mut Vec<u32>,
) -> bool {
    let token = token(&line.token_file);
    res.insert("token_read".into(), json!(!token.is_empty()));
    let Ok(addr) = line.listening.parse::<SocketAddr>() else {
        res.insert("listening".into(), json!(line.listening));
        return false;
    };
    // (status, body) with 0 for nothing answered
    let call = |method: &str, path: &str, body: Option<&Value>, seconds: u64| -> (u16, Value) {
        let q = Ask {
            method,
            path,
            token: Some(&token),
            host: None,
            body,
            timeout: Duration::from_secs(seconds),
        };
        ask(addr, &q).map_or((0, Value::Null), |(c, v)| (c, v.unwrap_or(Value::Null)))
    };
    let marker = work.join("pids.txt");
    let argv = json!([fixture, "smoke-tree", marker, stop_file]);
    let open = json!({ "argv": argv, "cwd": work });
    let (code, body) = call("POST", "/api/v1/sessions", Some(&open), 10);
    res.insert("post".into(), json!(code));
    if matches!(code, 404 | 405) {
        res.insert("sessions".into(), json!("absent"));
        res.insert("skipped".into(), json!(!require));
        return !require;
    }
    res.insert("sessions".into(), json!("present"));
    res.insert("session_id".into(), body["id"].clone());
    res.insert("session_pid".into(), body["pid"].clone());
    let id = body["id"].as_str().filter(|s| !s.is_empty());
    let pid = body["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
    let (201, Some(id), Some(pid)) = (code, id, pid) else {
        return false;
    };
    pids.push(pid);
    let marked = until(limits.marker.as_secs_f64(), || marker.exists());
    res.insert("marker".into(), json!(marked));
    res.insert("marker_wait_s".into(), json!(limits.marker.as_secs_f64()));
    let (child, grand) = read_marker(&marker).unwrap_or((0, 0));
    for p in [child, grand] {
        // the session's pid may be the child itself (no program in between)
        if p > 0 && !pids.contains(&p) {
            pids.push(p);
        }
    }
    let look =
        |pids: &[u32]| -> Vec<(u32, Life)> { pids.iter().map(|p| (*p, alive(*p))).collect() };
    let of = |all: &[(u32, Life)], want: Life| -> Vec<u32> {
        let mut out = all.to_vec();
        out.retain(|(_, l)| *l == want);
        out.into_iter().map(|(p, _)| p).collect()
    };
    let before = look(pids);
    let words: Results = before
        .iter()
        .map(|(p, l)| (p.to_string(), json!(l.word())))
        .collect();
    res.insert("alive_before".into(), Value::Object(words));
    res.insert("grandchild_pid".into(), json!(grand));
    let one = format!("/api/v1/sessions/{id}");
    let state = |v: &Value| match &v["state"] {
        Value::Null => v["status"].clone(),
        s => s.clone(),
    };
    let (got, body) = call("GET", &one, None, 10);
    let running = state(&body);
    res.insert("get_running".into(), json!(got));
    res.insert("state_running".into(), running.clone());
    let (deleted, body) = call("DELETE", &one, None, 30);
    let done = done_ok(&body, cfg!(windows));
    res.insert("delete".into(), json!(deleted));
    res.insert("delete_state".into(), body["state"].clone());
    for k in ["status", "reason", "survivors"] {
        res.insert(format!("stop_{k}"), body["stop"][k].clone());
    }
    res.insert("done_ok".into(), json!(done));
    let gone = until(10.0, || look(pids).iter().all(|(_, l)| *l == Life::Gone));
    let after = look(pids);
    res.insert("survivors".into(), json!(of(&after, Life::Alive)));
    res.insert("unknown_after".into(), json!(of(&after, Life::Unknown)));
    let (code, body) = call("GET", &one, None, 10);
    res.insert("get_after".into(), json!(code));
    res.insert("state_after".into(), state(&body));
    !token.is_empty()
        && marked
        && grand > 0
        && grand != child
        && before.iter().all(|(_, l)| *l == Life::Alive)
        && got == 200
        && running == "running"
        && (200..300).contains(&deleted)
        && done
        && gone
}

// ---- the commands ------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct Args {
    exe: PathBuf,
    fixture: Option<PathBuf>,
    require: bool,
    timeout: Duration,
    marker_timeout: Duration,
}

/// `v` as a whole path with its `.` and `..` taken out, by the text alone (Python's abspath). The
/// uploaded files are asked with `../fx/...`; `std::path::absolute` leaves the `..` in on Unix, and
/// aibd refuses a policy with one.
fn whole(v: &str) -> std::io::Result<PathBuf> {
    let mut out = PathBuf::new();
    for c in std::path::absolute(v)?.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

/// `sessions`: the options of `sessions-smoke`, else those of `api-smoke`.
fn parse(argv: &[String], sessions: bool) -> Result<Args, String> {
    let file = |v: &str, what: &str| {
        let p = whole(v).map_err(|e| format!("{v}: {e}"))?;
        if p.is_file() {
            Ok(p)
        } else {
            Err(format!("no such {what}: {}", p.display()))
        }
    };
    let mut exe = None;
    let mut a = Args {
        exe: PathBuf::new(),
        fixture: None,
        require: false,
        timeout: Duration::from_secs(20),
        marker_timeout: Duration::from_secs(20),
    };
    let mut it = argv.iter();
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        let seconds = |v: &String| {
            v.parse::<f64>()
                .ok()
                .and_then(|s| Duration::try_from_secs_f64(s).ok())
                .filter(|d| *d <= Duration::from_secs(3600))
                .ok_or(format!("{k} needs seconds (up to 3600)"))
        };
        match k.as_str() {
            "--timeout" => a.timeout = seconds(v()?)?,
            "--marker-timeout" if sessions => a.marker_timeout = seconds(v()?)?,
            "--fixture" if sessions => a.fixture = Some(file(v()?, "fixture")?),
            "--require" if sessions => a.require = true,
            o if o.starts_with('-') || exe.is_some() => {
                return Err(format!("unknown argument {o}"))
            }
            p => exe = Some(file(p, "file")?),
        }
    }
    a.exe = exe.ok_or("which aibd?")?;
    if sessions && a.fixture.is_none() {
        return Err("--fixture is needed: aibd starts no shell and no interpreter".to_owned());
    }
    Ok(a)
}

fn name(p: &Path) -> Value {
    json!(p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

pub fn run(kind: &str, argv: &[String]) -> i32 {
    let is_sessions = kind == "sessions-smoke";
    let a = match parse(argv, is_sessions) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("aib-verify {kind}: {e}\n{USAGE}");
            return 2;
        }
    };
    let mut res = Map::new();
    res.insert("exe".into(), name(&a.exe));
    let work = match work_dir(if is_sessions {
        "aibd-sessions-smoke"
    } else {
        "aibd-smoke"
    }) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("aib-verify {kind}: temporary folder: {e}");
            return 1;
        }
    };
    let mut ok = match &a.fixture {
        Some(f) => {
            let limits = Limits {
                start: a.timeout,
                marker: a.marker_timeout,
            };
            sessions(&a.exe, f, &work, &limits, a.require, &mut res)
        }
        None => api(&a.exe, &work, a.timeout, &mut res),
    };
    let cleaned = remove(&work);
    res.insert("cleaned".into(), json!(cleaned));
    // the release check of the API has always wanted a clean end; the other one only tells it
    ok = ok && (cleaned || is_sessions);
    res.insert("pass".into(), json!(ok));
    let skipped = res.get("skipped") == Some(&json!(true));
    let lead = if skipped {
        "SKIP sessions API absent "
    } else {
        ""
    };
    println!("{lead}{}", Value::Object(res));
    i32::from(!ok)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    #[test]
    fn done_is_only_what_the_contract_allows() {
        let answer = |state: &str, status: &str, reason: &str, survivors: Value| json!({ "state": state, "stop": { "status": status, "reason": reason, "survivors": survivors } });
        for (state, status, reason, survivors, windows, want) in [
            ("killed", "clean", "", json!([]), true, true),
            ("killed", "clean", "", json!([]), false, true),
            ("killed", "clean", "", json!([5]), false, false),
            ("killed", "clean", "", Value::Null, false, false),
            (
                "killed",
                "unverified",
                "observed_clean",
                json!([]),
                false,
                false,
            ),
            (
                "stop_unconfirmed",
                "unverified",
                "observed_clean",
                json!([]),
                false,
                true,
            ),
            (
                "stop_unconfirmed",
                "unverified",
                "observed_clean",
                json!([]),
                true,
                false,
            ),
            (
                "stop_unconfirmed",
                "unverified",
                "lineage_unavailable",
                json!([]),
                false,
                false,
            ),
            (
                "stop_unconfirmed",
                "tree_not_clean",
                "",
                json!([]),
                false,
                false,
            ),
            ("exited", "clean", "", json!([]), false, false),
        ] {
            let a = answer(state, status, reason, survivors);
            assert_eq!(
                done_ok(&a, windows),
                want,
                "reason: done_rule {windows} {a}"
            );
        }
        assert!(!done_ok(&Value::Null, false), "reason: no_answer_is_done");
    }

    #[test]
    fn only_clear_words_of_ps_are_gone() {
        for (rc, out, err, want) in [
            (Some(0), "Ss\n", "", Life::Alive),
            (Some(0), "Z+\n", "", Life::Gone),
            (Some(1), "\n", "", Life::Gone),
            (Some(1), "", "ps: cannot read /proc\n", Life::Unknown),
            (Some(0), "", "", Life::Unknown),
            (Some(2), "", "", Life::Unknown),
            (None, "", "", Life::Unknown),
        ] {
            assert_eq!(
                life_from_ps(rc, out, err),
                want,
                "reason: ps_misread {rc:?} {out:?} {err:?}"
            );
        }
    }

    #[test]
    fn only_clear_words_of_tasklist_are_gone() {
        let row = "\"aib-fixture-tree.exe\",\"4312\",\"Console\",\"1\",\"3,204 K\"\r\n";
        let none = "INFO: No tasks are running which match the specified criteria.\r\n";
        for (rc, out, err, want) in [
            (Some(0), row, "", Life::Alive),
            (Some(0), row, none, Life::Alive),
            (Some(0), "", none, Life::Gone),
            (Some(0), "", "warning\r\n", Life::Unknown),
            (Some(1), "", none, Life::Unknown),
            (
                Some(0),
                "ERROR: The RPC server is unavailable.\r\n",
                "",
                Life::Unknown,
            ),
            (Some(0), "x\r\n", "ERROR: x\r\n", Life::Unknown),
            (Some(0), none, "", Life::Gone),
            (
                Some(0),
                "\"x.exe\",\"14312\",\"Console\",\"1\",\"3 K\"\r\n",
                "",
                Life::Unknown,
            ),
            (Some(0), "", "", Life::Unknown),
            (Some(1), "ERROR: Access denied\r\n", "", Life::Unknown),
        ] {
            assert_eq!(
                life_from_tasklist(4312, rc, out, err),
                want,
                "reason: tasklist_misread {out:?} {err:?}"
            );
        }
    }

    #[test]
    fn a_process_is_alive_until_it_ended_and_pid_0_is_never_gone() {
        assert_eq!(alive(std::process::id()), Life::Alive);
        assert_eq!(alive(0), Life::Unknown, "reason: no_pid_is_gone");
        let mut c = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = c.id();
        c.wait().unwrap();
        assert_eq!(alive(pid), Life::Gone, "reason: ended_process_not_gone");
    }

    #[test]
    fn nothing_answering_is_a_network_error_not_a_refusal() {
        // a port that was free a moment ago: bound, read, given back
        let addr = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(
            ask(addr, &Ask::get(HEALTH, None)).is_err(),
            "reason: silence_is_an_answer"
        );
    }

    #[test]
    fn usage() {
        let me = std::env::current_exe().unwrap().display().to_string();
        let s = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
        for (argv, sessions) in [
            (s(&[]), false),
            (s(&["/no/such/aibd"]), false),
            (s(&[&me, "--timeout"]), false),
            (s(&[&me, "--timeout", "soon"]), false),
            (s(&[&me, "--timeout", "-1"]), false),
            (s(&[&me, &me]), false),
            (s(&[&me, "--require"]), false),
            (s(&[&me]), true),
            (s(&[&me, "--fixture", "/no/such/fixture"]), true),
        ] {
            assert!(
                parse(&argv, sessions).is_err(),
                "reason: bad_usage_taken {argv:?}"
            );
        }
        let a = parse(
            &s(&[&me, "--fixture", &me, "--timeout", "60", "--require"]),
            true,
        )
        .unwrap();
        assert_eq!(
            (a.timeout.as_secs(), a.marker_timeout.as_secs(), a.require),
            (60, 20, true),
            "reason: the_start_wait_widened_the_marker_wait"
        );
    }
}
