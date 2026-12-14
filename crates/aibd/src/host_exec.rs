//! `host_exec`: a host seat runs one command on a test container assigned to it (B3 slice 4;
//! DESIGN-hostmode-3e53b-1123 r5 §3-4; IFACE-host-handoff-c2f0b-1128 r1; 3e53b PRE-READ r1
//! L1 / N1 and IFACE r1 L1). Every run, in this order, each step refusing the run:
//!
//! 1. the host is one of this seat's (`seat_hosts`); not one ⇒ `host_unknown`, the same word as
//!    a host that does not exist (H4);
//! 2. its row is read again and is a test container (closed comparison,
//!    [`crate::managed_test::handoff_target`]); a jump (`via`) is read again too and must be a
//!    `server` row with its jump user; a row gone or changed ⇒ `host_unknown`;
//! 3. both addresses are checked again ([`crate::host_addr::host_ok`]: never this computer,
//!    never a reserved range);
//! 4. one run's ssh configuration and known hosts ([`crate::host_jump`]): the pinned host keys
//!    only, `StrictHostKeyChecking yes`, the partner key only, no agent, no forwarding;
//! 5. the system ssh ([`crate::host_ssh::system_ssh`]) `-F <file> -T -e none -- aib-target
//!    <command>`, stdout and stderr each kept to [`OUT_CAP`] bytes, stopped at the seat's
//!    timeout (at most [`TIMEOUT_MAX_S`]), when the host is taken back or the seat closes
//!    ([`stop_host`] / [`stop_seat`]);
//! 6. the run files removed; one `host_exec_log` row: the command's first 2 KB and how it
//!    ended, never the output.
use aib_store::managed_test::{HostExecLog, ManagedHost};
use serde_json::{json, Value};
use std::io::Read;
use std::net::IpAddr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The most of stdout, and of stderr, a run gives back.
pub const OUT_CAP: usize = 256 * 1024;
/// The longest a seat may ask a run to take.
pub const TIMEOUT_MAX_S: u64 = 600;
/// A run's time when the seat names none.
pub const TIMEOUT_DEFAULT_S: u64 = 120;

/// A log row's `stopped` while its run goes (or when aibd stopped mid-run).
pub const RUNNING_WORD: &str = "running";
/// What a row still saying [`RUNNING_WORD`] says once a later aibd starts (3e53b L2: a swap or a
/// stop cut it; the command on the container may have done part of its work).
pub const LEFT_WORD: &str = "aibd_stopped";

/// The one word for a host this seat may not reach, whatever the reason (H4).
pub const UNKNOWN: &str = "host_unknown";

/// The container and, when it is reached through one, its jump, both read now.
#[derive(Debug, Clone)]
pub struct Route {
    pub target: ManagedHost,
    pub hop: Option<ManagedHost>,
}

/// Step 1–2: `host` (a row's id or name) as this seat may reach it now.
pub fn resolve(
    db: &aib_store::MessageDb,
    seat_id: &str,
    host: &str,
) -> Result<Route, &'static str> {
    let mine = db.seat_hosts_of(seat_id).map_err(|_| "store")?;
    for id in mine {
        let Some(row) = db.managed_host_get(&id).map_err(|_| "store")? else {
            continue;
        };
        if row.id != host && row.name != host {
            continue;
        }
        if !crate::managed_test::handoff_target(&row.kind) {
            return Err(UNKNOWN);
        }
        if !crate::managed_test::partner_source(&row) {
            return Err(crate::managed_test::SITE_CLOSED);
        }
        let hop = match (&row.via, &row.hop_user) {
            (None, None) => None,
            (Some(v), Some(_)) => {
                let h = db
                    .managed_host_get(v)
                    .map_err(|_| "store")?
                    .ok_or(UNKNOWN)?;
                if h.kind != "server" {
                    return Err(UNKNOWN);
                }
                Some(h)
            }
            _ => return Err(UNKNOWN),
        };
        return Ok(Route { target: row, hop });
    }
    Err(UNKNOWN)
}

/// Step 3: the pinned address, checked again.
pub fn address(h: &ManagedHost, own: &[IpAddr]) -> Result<IpAddr, &'static str> {
    let ip: IpAddr = h.addr.parse().map_err(|_| "host_addr_refused")?;
    crate::host_addr::host_ok(ip, own).map_err(|_| "host_addr_refused")?;
    Ok(ip)
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The exit code; `None` when it was stopped or did not start.
    pub rc: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Bytes past [`OUT_CAP`] that were read and dropped (stdout + stderr).
    pub cut_bytes: u64,
    /// `timeout` / `taken_back` / `seat_closed`; `None` when it ended by itself.
    pub stopped: Option<&'static str>,
    /// Whether the program was started at all (a run stopped before it never starts it).
    pub started: bool,
}

/// A run that may be stopped from outside: the reason, set once.
#[derive(Default)]
pub struct Stop {
    flag: AtomicBool,
    why: Mutex<Option<&'static str>>,
}

impl Stop {
    pub fn set(&self, why: &'static str) {
        if let Ok(mut w) = self.why.lock() {
            w.get_or_insert(why);
        }
        self.flag.store(true, Ordering::SeqCst);
    }
    fn reason(&self) -> Option<&'static str> {
        if !self.flag.load(Ordering::SeqCst) {
            return None;
        }
        self.why.lock().ok().and_then(|w| *w)
    }
}

/// Runs one seat may have at once (3e53b REVIEW-hostexec N1).
pub const SEAT_MAX: usize = 4;
/// Runs this computer may have at once.
pub const ALL_MAX: usize = 16;

/// One registered run: its seat, its host (set once resolved), how to stop it.
type Entry = (String, Arc<Mutex<String>>, Arc<Stop>);
static RUNNING: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Registered while a run goes (from before its host is read, 3e53b L1); removed when dropped.
pub struct Registered {
    host: Arc<Mutex<String>>,
    stop: Arc<Stop>,
}

impl Registered {
    /// A run of `seat_id`, its host not known yet; `None` past [`SEAT_MAX`] / [`ALL_MAX`].
    pub fn try_new(seat_id: &str) -> Option<Registered> {
        let mut r = RUNNING.lock().ok()?;
        let mine = r.iter().filter(|(s, _, _)| s == seat_id).count();
        if mine >= SEAT_MAX || r.len() >= ALL_MAX {
            return None;
        }
        let (host, stop) = (
            Arc::new(Mutex::new(String::new())),
            Arc::new(Stop::default()),
        );
        r.push((seat_id.to_owned(), host.clone(), stop.clone()));
        Some(Registered { host, stop })
    }
    /// The run's host, once read; a take-back from now on stops it.
    pub fn set_host(&self, host_id: &str) {
        if let Ok(mut h) = self.host.lock() {
            host_id.clone_into(&mut h);
        }
    }
    pub fn stop(&self) -> &Stop {
        &self.stop
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        if let Ok(mut r) = RUNNING.lock() {
            r.retain(|(_, _, s)| !Arc::ptr_eq(s, &self.stop));
        }
    }
}

fn stop_where(pick: impl Fn(&str, &str) -> bool, why: &'static str) -> usize {
    let Ok(r) = RUNNING.lock() else {
        return 0;
    };
    let mut n = 0;
    for (seat, host, s) in r.iter() {
        let h = host.lock().map(|h| h.clone()).unwrap_or_default();
        if pick(seat, &h) {
            s.set(why);
            n += 1;
        }
    }
    n
}

/// How many runs are going on `host_id` now (a site take-back is refused while any is).
pub fn running_on(host_id: &str) -> usize {
    let Ok(r) = RUNNING.lock() else {
        return usize::MAX;
    };
    r.iter()
        .filter(|(_, h, _)| h.lock().map(|h| *h == host_id).unwrap_or(true))
        .count()
}

/// A host taken back: every run on it is stopped.
pub fn stop_host(host_id: &str) -> usize {
    stop_where(|_, h| h == host_id, "taken_back")
}

/// A seat closed: every run of it is stopped.
pub fn stop_seat(seat_id: &str) -> usize {
    stop_where(|s, _| s == seat_id, "seat_closed")
}

fn capped(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<(Vec<u8>, u64)> {
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = r.by_ref().take(OUT_CAP as u64).read_to_end(&mut b);
        // the rest is read and dropped (counted), so the program never waits on a full pipe
        let rest = std::io::copy(&mut r, &mut std::io::sink()).unwrap_or(0);
        (b, rest)
    })
}

/// How long a stopped run's Job is waited on to be empty (Windows); the Job's close ends what is
/// left either way.
#[cfg(windows)]
const TREE_GONE_S: u64 = 5;

/// Step 5: run `prog args`, stopped at `timeout_s` or by `stop`, and everything it started with
/// it: its own process group (unix), its own Job Object (Windows, DESIGN-hostmode §5 W4: the
/// second ssh a ProxyJump starts is in the Job, so a take-back, a seat's close and the time
/// limit end the jump too; without a Job the run is not started).
pub fn run(prog: &Path, args: &[String], timeout_s: u64, stop: &Stop) -> Outcome {
    run_in(prog, args, None, timeout_s, stop)
}

/// [`run`] started in `cwd` (host_exec: the run folder, so `-F` names a file with no blank,
/// [`crate::host_jump::argv`]).
pub fn run_in(
    prog: &Path,
    args: &[String],
    cwd: Option<&Path>,
    timeout_s: u64,
    stop: &Stop,
) -> Outcome {
    let mut c = Command::new(prog);
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    crate::host_ssh::system_env(&mut c)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let none = |why, started| Outcome {
        rc: None,
        stdout: Vec::new(),
        stderr: Vec::new(),
        cut_bytes: 0,
        stopped: why,
        started,
    };
    // stopped while it was being got ready (taken back, seat closed): never started (3e53b L1)
    if let Some(why) = stop.reason() {
        return none(Some(why), false);
    }
    #[cfg(windows)]
    let Ok(job) = aib_sys::job::Job::new() else {
        return none(None, false);
    };
    // suspended, put in the Job, then resumed: nothing of the run is ever outside it
    #[cfg(windows)]
    let spawned = job.spawn(&mut c).ok();
    #[cfg(not(windows))]
    let spawned = c.spawn().ok();
    let Some(mut child) = spawned else {
        return none(None, false);
    };
    let out = child.stdout.take().map(capped);
    let err = child.stderr.take().map(capped);
    let deadline = std::time::Instant::now().checked_add(std::time::Duration::from_secs(
        timeout_s.clamp(1, TIMEOUT_MAX_S),
    ));
    let op = crate::timers::HOST_EXEC_WAIT.begin(deadline);
    let mut ended: Option<Option<i32>> = None;
    let stopped = loop {
        if ended.is_none() {
            ended = crate::gh_view::ended_unreaped(&mut child);
        }
        let read = out
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
            && err
                .as_ref()
                .is_none_or(std::thread::JoinHandle::is_finished);
        if ended.is_some() && read {
            break None;
        }
        if let Some(why) = stop.reason() {
            break Some(why);
        }
        if !op.tick() {
            break Some("timeout");
        }
    };
    if stopped.is_some() {
        #[cfg(unix)]
        if let Ok(pid) = i32::try_from(child.id()) {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
        #[cfg(windows)]
        let _ = job.terminate(1);
        let _ = child.kill();
        let _ = child.wait();
        // the answer says stopped once the tree is gone, not while the jump still runs
        #[cfg(windows)]
        let _ = job.wait_empty(std::time::Duration::from_secs(TREE_GONE_S));
        return none(stopped, true);
    }
    let _ = child.wait();
    let (stdout, a) = out.and_then(|h| h.join().ok()).unwrap_or_default();
    let (stderr, b) = err.and_then(|h| h.join().ok()).unwrap_or_default();
    Outcome {
        rc: ended.flatten(),
        stdout,
        stderr,
        cut_bytes: a + b,
        stopped: None,
        started: true,
    }
}

/// What one run needs from aibd: its data folder, the ssh program and this computer's
/// addresses (a test gives its own).
pub struct Env<'a> {
    pub data: &'a Path,
    pub ssh: &'a Path,
    pub own: &'a [IpAddr],
    pub now: i64,
}

/// The whole run for a seat: steps 1–6; the answer the seat's tool shows.
pub fn exec(
    db: &aib_store::MessageDb,
    env: &Env<'_>,
    seat_id: &str,
    host: &str,
    command: &str,
    timeout_s: Option<u64>,
) -> Result<Value, &'static str> {
    exec_between(db, env, seat_id, host, command, timeout_s, &|| {})
}

/// [`exec`] with `between` called once the run is registered, read and logged, just before the
/// program would start (a test stops it there).
fn exec_between(
    db: &aib_store::MessageDb,
    env: &Env<'_>,
    seat_id: &str,
    host: &str,
    command: &str,
    timeout_s: Option<u64>,
    between: &dyn Fn(),
) -> Result<Value, &'static str> {
    if command.is_empty() || command.len() > crate::host_ssh::MAX_COMMAND || command.contains('\0')
    {
        return Err("command");
    }
    let timeout = timeout_s.unwrap_or(TIMEOUT_DEFAULT_S);
    if timeout == 0 || timeout > TIMEOUT_MAX_S {
        return Err("timeout");
    }
    // a swap of this preview under way: no new run that it would cut (host seat swap r1, L1)
    if crate::preview_swap::swapping() {
        return Err("preview_swapping");
    }
    // registered before the host is read (3e53b L1): a take-back or a close from here on
    // either finds the run or happened before the second read, which then refuses it
    let reg = Registered::try_new(seat_id).ok_or("host_busy")?;
    let first = resolve(db, seat_id, host)?;
    reg.set_host(&first.target.id);
    let route = resolve(db, seat_id, &first.target.id)?;
    let key = crate::managed_test::key_for_kind(env.data, &route.target.kind).ok_or(UNKNOWN)?;
    let t_ip = address(&route.target, env.own)?;
    let h_ip = route
        .hop
        .as_ref()
        .map(|h| address(h, env.own))
        .transpose()?;
    let target = crate::host_ssh::Target {
        id: &route.target.id,
        ip: t_ip,
        port: route.target.port,
        user: &route.target.user,
        key: &key,
    };
    let hop = match (&route.hop, h_ip) {
        (Some(h), Some(ip)) => Some(crate::host_ssh::Target {
            id: &h.id,
            ip,
            port: h.port,
            user: route.target.hop_user.as_deref().ok_or(UNKNOWN)?,
            key: &key,
        }),
        _ => None,
    };
    let dir = crate::host_jump::run_dir(env.data)?;
    // logged before it runs (3e53b L2): a row that cannot be written runs nothing; aibd
    // stopping mid-run leaves the row saying running
    let log_id = db
        .host_exec_log_add(&HostExecLog {
            at: env.now,
            seat_id: seat_id.to_owned(),
            host_id: route.target.id.clone(),
            command: command.to_owned(),
            rc: None,
            stopped: Some(RUNNING_WORD.to_owned()),
        })
        .map_err(|_| "store")?;
    between();
    let files = crate::host_jump::write_run(
        &dir,
        crate::host_ssh::Os::here(),
        hop.as_ref()
            .zip(route.hop.as_ref())
            .map(|(t, h)| (t, h.hostkey.as_str())),
        (&target, &route.target.hostkey),
    )?;
    let args = crate::host_jump::argv(&files.config, command, Some(target.user))?;
    let cwd = files.dir().ok_or("run_dir")?;
    let o = run_in(env.ssh, &args, Some(cwd), timeout, reg.stop());
    drop(files);
    drop(reg);
    // the command ran: its answer is given even when the row cannot be finished
    let logged = db
        .host_exec_log_end(log_id, o.rc.map(i64::from), o.stopped)
        .is_ok();
    Ok(json!({
        "logged": logged,
        "started": o.started,
        "host": route.target.name,
        "rc": o.rc,
        "stdout": String::from_utf8_lossy(&o.stdout),
        "stderr": String::from_utf8_lossy(&o.stderr),
        "truncated_bytes": o.cut_bytes,
        "stopped": o.stopped,
    }))
}

/// `host_list`: this seat's hosts as the tool shows them (name, address:port, user), the rows
/// that are still test containers only.
pub fn list(db: &aib_store::MessageDb, seat_id: &str) -> Result<Value, &'static str> {
    let mut out = Vec::new();
    for id in db.seat_hosts_of(seat_id).map_err(|_| "store")? {
        if let Ok(r) = resolve(db, seat_id, &id) {
            out.push(json!({"name": r.target.name, "addr": format!("{}:{}", r.target.addr, r.target.port), "user": r.target.user}));
        }
    }
    Ok(json!({"hosts": out}))
}

/// The seat act types (seat token only; never a page).
pub const EXEC: &str = "host_exec";
pub const LIST: &str = "host_list";

pub fn is_seat_act(body: &Value) -> bool {
    matches!(body.get("type").and_then(Value::as_str), Some(EXEC | LIST))
}

/// A `host_exec` body: `{type, host, command, timeout_s?}` and nothing else.
pub fn parse(body: &Value) -> Result<(String, String, Option<u64>), &'static str> {
    let o = body.as_object().ok_or("invalid_request")?;
    if !o
        .keys()
        .all(|k| matches!(k.as_str(), "type" | "host" | "command" | "timeout_s"))
    {
        return Err("unknown_field");
    }
    let host = o.get("host").and_then(Value::as_str).ok_or("host")?;
    let command = o.get("command").and_then(Value::as_str).ok_or("command")?;
    let timeout = match o.get("timeout_s") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().ok_or("timeout")?),
    };
    Ok((host.to_owned(), command.to_owned(), timeout))
}

/// Whether a seat opened in `mode` has the host tools: a host seat only.
pub fn mode_may_exec(mode: Option<&str>) -> bool {
    mode == Some("host")
}

fn refuse(status: axum::http::StatusCode, code: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    (
        status,
        axum::Json(
            json!({ "code": code, "message": code, "request_id": crate::guard::request_id() }),
        ),
    )
        .into_response()
}

/// C18 (LIST-host-seat-outbound-tools r1; 3e53b PREREAD P1 / point 2): the answer when a seat
/// token's act is not one a host seat may make; `None` lets the act go on. A host seat is one
/// whose token was issued host-only, or whose record says `host`; a record that cannot be read
/// is refused too (fail closed). A seat with no record, or one opened before migration 0005
/// (mode `None`, older than the host mode), goes by its token alone.
pub async fn host_seat_gate(
    st: &crate::api::AppState,
    key: &crate::seat_token::Key,
    body: &Value,
) -> Option<axum::response::Response> {
    use axum::http::StatusCode;
    if host_seat_may(body) {
        return None;
    }
    let tokens = crate::seat_token::tokens();
    // a stopped seat's token: the act's own branch says "this seat has stopped"
    let seat = tokens.seat(key)?;
    let store = st.store.clone();
    let read = tokio::task::spawn_blocking(move || store.seat_meta(&seat)).await;
    let host = match read {
        Ok(Ok(meta)) => {
            let mode = meta.and_then(|m| m.mode);
            // r21d (5b560 12-11, 第 11 格): a 管理網站 seat's token is narrowed like a host seat's
            // (the guard lets it POST /act only), but its acts are the site seat gate's, right
            // after this one; refused here, a site seat never reached its site tools
            if site_acts_elsewhere(mode.as_deref()) {
                return None;
            }
            tokens.host_only(key) || mode.as_deref() == Some("host")
        }
        // refused too, with its own word: the seat may well not be a host seat (3e53b
        // REVIEW-pv12-c18-hostgate 3)
        _ => return Some(refuse(StatusCode::FORBIDDEN, SEAT_RECORD_UNREAD)),
    };
    host.then(|| refuse(StatusCode::FORBIDDEN, HOST_TOOLS_ONLY))
}

/// Whether a seat of `mode` has its acts judged by [`crate::site_seat::site_seat_gate`] rather
/// than here: a 管理網站 seat only (its token stays host_only, so it reaches `/act` only).
pub fn site_acts_elsewhere(mode: Option<&str>) -> bool {
    mode == Some(crate::site_seat::MODE)
}

/// C18: a seat token's act when the seat's record could not be read (fail closed).
pub const SEAT_RECORD_UNREAD: &str = "seat_record_unread";

/// What a host seat's other acts are answered (C18).
pub const HOST_TOOLS_ONLY: &str = "host_seat_tools_only";

/// C18 (3e53b 20:29 裁定 甲): the only acts a host seat's token makes. Its two host tools, and
/// four reads that pv11 already narrows to the owner's words (inbox, one message, the
/// conversations and one conversation). Everything else, `message_done` too (its `why` and
/// `evidence` are free text going out), is [`HOST_TOOLS_ONLY`]. A closed list: an act added
/// later is refused until it is named here.
pub const HOST_SEAT_ACTS: [&str; 6] = [
    EXEC,
    LIST,
    crate::messages::INBOX,
    crate::messages::READ,
    crate::threads::LIST,
    crate::threads::VIEW,
];

/// Whether `body`'s act is one of [`HOST_SEAT_ACTS`].
pub fn host_seat_may(body: &Value) -> bool {
    body.get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| HOST_SEAT_ACTS.contains(&t))
}

/// The seat act: the seat is the token's (never the body's) and must be a host seat.
pub async fn seat_act(
    st: crate::api::AppState,
    seat_id: &str,
    body: Value,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    let (store, sid) = (st.store.clone(), seat_id.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&sid).ok().flatten())
        .await
        .ok()
        .flatten();
    let Some(meta) = meta else {
        return refuse(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    if !mode_may_exec(meta.mode.as_deref()) {
        return refuse(StatusCode::FORBIDDEN, "host_mode_only");
    }
    let db = st.messages.clone();
    let sid = seat_id.to_owned();
    if body.get("type").and_then(Value::as_str) == Some(LIST) {
        return match tokio::task::spawn_blocking(move || list(&db, &sid)).await {
            Ok(Ok(v)) => axum::Json(v).into_response(),
            _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
    }
    let (host, command, timeout) = match parse(&body) {
        Ok(p) => p,
        Err(c) => return refuse(StatusCode::BAD_REQUEST, c),
    };
    let data = crate::registry::data_of(&st);
    let done = tokio::task::spawn_blocking(move || {
        let ssh = crate::host_ssh::system_ssh()?;
        let own = crate::host_addr::own_addresses()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let env = Env {
            data: &data,
            ssh: &ssh,
            own: &own,
            now,
        };
        exec(&db, &env, &sid, &host, &command, timeout)
    })
    .await;
    match done {
        Ok(Ok(v)) => axum::Json(v).into_response(),
        Ok(Err(c)) if c == UNKNOWN => refuse(StatusCode::NOT_FOUND, c),
        Ok(Err(c)) => refuse(StatusCode::BAD_REQUEST, c),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam";

    /// r21d: only a 管理網站 seat's acts go on to the site seat gate; a host seat, a seat of
    /// an unknown mode and one with no mode stay this gate's.
    #[test]
    fn only_a_site_seat_goes_on_to_its_own_gate() {
        assert!(site_acts_elsewhere(Some("site")), "reason: site_held_here");
        for m in [Some("host"), Some("no-such-mode"), Some("dgrs"), None] {
            assert!(!site_acts_elsewhere(m), "reason: let_by {m:?}");
        }
    }

    fn db() -> (tempfile::TempDir, aib_store::MessageDb) {
        let d = tempfile::tempdir().unwrap();
        let m = aib_store::MessageDb::open(&d.path().join("m.db")).unwrap();
        (d, m)
    }

    fn row(id: &str, kind: &str, addr: &str) -> ManagedHost {
        ManagedHost {
            id: id.into(),
            name: format!("n-{id}"),
            addr: addr.into(),
            port: 22,
            user: "partner".into(),
            hostkey: KEY.into(),
            kind: kind.into(),
            source: if kind == "server" {
                "manual"
            } else {
                "trusted"
            }
            .into(),
            key_path: "/d/k".into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: None,
            hop_user: None,
        }
    }

    /// The body takes host, command and timeout_s only; the tools are a host seat's only.
    #[test]
    fn the_body_is_host_command_and_time_only_for_a_host_seat() {
        let ok = json!({"type": EXEC, "host": "box", "command": "uptime", "timeout_s": 30});
        assert_eq!(
            parse(&ok).unwrap(),
            ("box".into(), "uptime".into(), Some(30))
        );
        assert_eq!(
            parse(&json!({"type": EXEC, "host": "box", "command": "x", "seat": "other"}))
                .unwrap_err(),
            "unknown_field",
            "reason: seat_from_the_body"
        );
        assert_eq!(
            parse(&json!({"type": EXEC, "host": "box", "command": "x", "timeout_s": -1}))
                .unwrap_err(),
            "timeout"
        );
        assert!(is_seat_act(&json!({"type": LIST})) && !is_seat_act(&json!({"type": "seat_send"})));
        assert!(mode_may_exec(Some("host")));
        for m in [Some("dgrs"), Some("work"), Some("safe"), None] {
            assert!(!mode_may_exec(m), "reason: host_tools_for {m:?}");
        }
    }

    /// A seat reaches only its own test containers, through a jump that is still a server;
    /// anything else is the one word `host_unknown`.
    #[test]
    fn a_seat_reaches_its_own_containers_only_and_through_a_listed_server() {
        let (_d, m) = db();
        m.managed_host_add(&row("h_hop", "server", "10.0.3.1"))
            .unwrap();
        let mut c1 = row("h_c1", "test_container", "10.0.3.7");
        c1.via = Some("h_hop".into());
        c1.hop_user = Some("aibhop".into());
        m.managed_host_add(&c1).unwrap();
        m.managed_host_add(&row("h_c2", "test_container", "10.0.3.8"))
            .unwrap();
        m.seat_hosts_set("seat_a", &["h_c1".into()], 1, "page:00")
            .unwrap();
        let r = resolve(&m, "seat_a", "n-h_c1").unwrap();
        assert_eq!(r.target.id, "h_c1");
        assert_eq!(r.hop.unwrap().id, "h_hop");
        assert_eq!(resolve(&m, "seat_a", "h_c1").unwrap().target.id, "h_c1");
        // another seat's container, a container never assigned, the server itself: one word
        for h in ["h_c2", "n-h_c2", "h_hop", "nothing"] {
            assert_eq!(
                resolve(&m, "seat_a", h).unwrap_err(),
                UNKNOWN,
                "reason: reached {h}"
            );
        }
        assert_eq!(
            resolve(&m, "seat_b", "h_c1").unwrap_err(),
            UNKNOWN,
            "reason: another_seat_reached"
        );
        // a server assigned to a seat (never by the page) is still not reached
        m.seat_hosts_set("seat_x", &["h_hop".into()], 1, "page:00")
            .unwrap();
        assert_eq!(
            resolve(&m, "seat_x", "h_hop").unwrap_err(),
            UNKNOWN,
            "reason: server_reached"
        );
        // the jump taken back: its containers are not reached
        m.managed_host_remove("h_hop").unwrap();
        // nor when a container takes the jump's id
        m.managed_host_add(&row("h_hop", "test_container", "10.0.3.1"))
            .unwrap();
        assert_eq!(
            resolve(&m, "seat_a", "h_c1").unwrap_err(),
            UNKNOWN,
            "reason: jump_through_a_container"
        );
        m.managed_host_remove("h_hop").unwrap();
        assert_eq!(
            resolve(&m, "seat_a", "h_c1").unwrap_err(),
            UNKNOWN,
            "reason: jump_gone_still_reached"
        );
        assert_eq!(list(&m, "seat_a").unwrap()["hosts"], json!([]));
        // an address of this computer, or a reserved one, is never reached
        let own: Vec<IpAddr> = vec!["10.0.3.7".parse().unwrap()];
        assert!(
            address(&row("x", "test_container", "10.0.3.7"), &own).is_err(),
            "reason: own_address_reached"
        );
        assert!(
            address(&row("x", "test_container", "127.0.0.1"), &[]).is_err(),
            "reason: loopback_reached"
        );
        assert!(address(&row("x", "test_container", "10.0.3.9"), &own).is_ok());
    }

    /// The output is kept to its cap, the rest counted; a run is stopped at its time and by a
    /// take-back, its whole group with it.
    #[cfg(unix)]
    #[test]
    fn a_run_is_capped_timed_and_stopped_from_outside() {
        let sh = Path::new("/bin/sh");
        let big = format!(
            "/usr/bin/head -c {} /dev/zero; echo err >&2; exit 3",
            OUT_CAP + 100
        );
        let o = run(sh, &["-c".into(), big], 30, &Stop::default());
        assert_eq!(o.rc, Some(3));
        assert_eq!(o.stdout.len(), OUT_CAP, "reason: output_not_capped");
        assert_eq!(o.cut_bytes, 100);
        assert_eq!(o.stderr, b"err\n");
        let t0 = std::time::Instant::now();
        let o = run(
            sh,
            &["-c".into(), "/bin/sleep 30 & /bin/sleep 30".into()],
            1,
            &Stop::default(),
        );
        assert_eq!(
            o.stopped,
            Some("timeout"),
            "reason: not_stopped_at_its_time"
        );
        assert!(t0.elapsed().as_secs() < 10);
        // taken back while it runs (another seat's run on another host is not touched)
        let reg = Registered::try_new("seat_s").unwrap();
        reg.set_host("h_s");
        let other = Registered::try_new("seat_o").unwrap();
        other.set_host("h_o");
        let d = tempfile::tempdir().unwrap();
        let (mark, mark2) = (d.path().join("m"), d.path().join("m2"));
        let mk = mark.clone();
        // a bounded wait: a mark that never comes is a red test, not a hung one (90856 hl4)
        let stopper = std::thread::spawn(move || {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !mk.exists() {
                if std::time::Instant::now() > until {
                    return 0;
                }
                std::thread::yield_now();
            }
            stop_host("h_s")
        });
        let t1 = std::time::Instant::now();
        // the path goes as its own argument ($1), never into the script: a test folder with a
        // blank (Application Support) stays one word (90856 hl4)
        let touch = |script: &str, p: &std::path::Path| -> Vec<String> {
            vec![
                "-c".into(),
                script.into(),
                "sh".into(),
                p.display().to_string(),
            ]
        };
        let o = run(
            sh,
            &touch("/usr/bin/touch \"$1\"; /bin/sleep 30", &mark),
            30,
            reg.stop(),
        );
        assert_eq!(stopper.join().unwrap(), 1);
        assert!(
            t1.elapsed().as_secs() < 10,
            "reason: taken_back_not_stopped"
        );
        assert_eq!(
            o.stopped,
            Some("taken_back"),
            "reason: taken_back_not_stopped"
        );
        assert!(o.started);
        assert!(
            other.stop().reason().is_none(),
            "reason: another_run_stopped"
        );
        assert_eq!(stop_seat("seat_o"), 1);
        assert_eq!(other.stop().reason(), Some("seat_closed"));
        drop(other);
        drop(reg);
        assert_eq!(stop_host("h_s"), 0, "reason: run_kept_registered");
        // stopped before it starts: never started
        let pre = Registered::try_new("seat_p").unwrap();
        pre.set_host("h_p");
        assert_eq!(stop_host("h_p"), 1);
        let o = run(sh, &touch("/usr/bin/touch \"$1\"", &mark2), 30, pre.stop());
        assert!(!o.started && !mark2.exists(), "reason: started_after_stop");
        assert_eq!(o.stopped, Some("taken_back"));
    }

    /// The two callers of the stop registry are wired: a take-back stops the host's runs once
    /// it has left every seat, a seat's close stops its runs where its token is revoked
    /// (`stop_host` / `stop_seat` themselves: a_run_is_capped_timed_and_stopped_from_outside).
    #[test]
    fn a_take_back_and_a_seat_close_stop_their_runs() {
        let web = include_str!("managed_host_web.rs");
        let (drop_at, stop_at) = (
            web.find("        db.seat_hosts_drop_host(&row.id).map_err(|_| \"store\")?;"),
            web.find("        crate::host_exec::stop_host(&row.id);"),
        );
        assert!(stop_at.is_some(), "reason: take_back_keeps_runs");
        assert!(
            drop_at < stop_at,
            "reason: stopped_before_it_left_the_seats"
        );
        let ses = include_str!("sessions.rs");
        let (revoke_at, stop_at) = (
            ses.find("                crate::seat_token::tokens().revoke(seat);"),
            ses.find("                crate::host_exec::stop_seat(seat);"),
        );
        assert!(stop_at.is_some(), "reason: close_keeps_runs");
        assert!(
            revoke_at.is_some() && revoke_at < stop_at,
            "reason: stopped_before_the_token_goes"
        );
    }

    /// At most SEAT_MAX runs of one seat at once; one ending frees its place.
    #[test]
    fn a_seat_runs_at_most_four_at_once() {
        let regs: Vec<_> = (0..SEAT_MAX)
            .map(|_| Registered::try_new("seat_n").unwrap())
            .collect();
        assert!(
            Registered::try_new("seat_n").is_none(),
            "reason: more_than_seat_max"
        );
        let other = Registered::try_new("seat_n2");
        assert!(other.is_some(), "reason: another_seat_held_back");
        drop(regs);
        assert!(Registered::try_new("seat_n").is_some());
    }

    /// A site's container left on a seat by a registration before this release (through a server,
    /// with the jump user): not listed, every run refused with one word and ssh never started;
    /// the partner's own test machine on the same seat runs as before.
    #[cfg(unix)]
    #[test]
    fn a_site_s_container_on_a_seat_is_never_run_on() {
        use std::os::unix::fs::PermissionsExt;
        let (d, m) = db();
        let data = d.path().join("data");
        std::fs::create_dir_all(data.join("trusted")).unwrap();
        m.managed_host_add(&row("h_hop", "server", "10.0.3.1"))
            .unwrap();
        let mut site = row("h_site", "test_container", "10.0.3.7");
        site.source = "site".into();
        site.via = Some("h_hop".into());
        site.hop_user = Some("aibhop".into());
        m.managed_host_add(&site).unwrap();
        m.managed_host_add(&row("h_mine", "test_container", "10.0.3.8"))
            .unwrap();
        m.seat_hosts_set("seat_a", &["h_site".into(), "h_mine".into()], 1, "page:00")
            .unwrap();
        let ran = d.path().join("ssh-ran");
        let fake = d.path().join("ssh");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh
echo x >> '{}'
echo ok
",
                ran.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let env = Env {
            data: &data,
            ssh: &fake,
            own: &[],
            now: 7,
        };
        for h in ["n-h_site", "h_site"] {
            assert_eq!(
                exec(&m, &env, "seat_a", h, "uptime", None).err(),
                Some(crate::managed_test::SITE_CLOSED),
                "reason: site_container_run_on {h}"
            );
        }
        assert!(!ran.exists(), "reason: ssh_started_for_a_site_container");
        let v = exec(&m, &env, "seat_a", "n-h_mine", "uptime", None);
        assert!(
            v.as_ref().is_ok_and(|v| v["rc"] == 0),
            "reason: added_container_refused {v:?}"
        );
        assert!(ran.exists(), "reason: added_container_not_run");
        let names: Vec<String> = list(&m, "seat_a").unwrap()["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["n-h_mine"], "reason: site_container_listed");
    }

    /// The whole run: the program gets only `-F <this run's file>`, the file is gone after,
    /// and the log keeps the command, not the output.
    #[cfg(unix)]
    #[test]
    fn a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only() {
        use std::os::unix::fs::PermissionsExt;
        let (d, m) = db();
        let data = d.path().join("data");
        std::fs::create_dir_all(data.join("trusted")).unwrap();
        m.managed_host_add(&row("h_c1", "test_container", "10.0.3.7"))
            .unwrap();
        m.seat_hosts_set("seat_a", &["h_c1".into()], 1, "page:00")
            .unwrap();
        // a stand-in ssh: says its arguments and the file's first line, then the secret output
        let fake = d.path().join("ssh");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho \"$@\"\n/usr/bin/head -1 \"$2\"\necho SECRET-OUTPUT\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let env = Env {
            data: &data,
            ssh: &fake,
            own: &[],
            now: 7,
        };
        let v = exec(&m, &env, "seat_a", "n-h_c1", "uptime", None).unwrap();
        let out = v["stdout"].as_str().unwrap();
        assert!(
            out.starts_with("-F ") && out.contains(" -T -e none -- aib-target uptime\n"),
            "reason: other_arguments {out}"
        );
        assert!(
            out.contains("Host aib-target\n"),
            "reason: not_this_runs_file {out}"
        );
        assert_eq!(v["rc"], 0);
        let left: Vec<_> = std::fs::read_dir(data.join("run").join("hk"))
            .unwrap()
            .collect();
        assert!(left.is_empty(), "reason: run_files_kept");
        let log = m.host_exec_log_of("seat_a", 5).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].command, "uptime");
        assert!(
            !format!("{log:?}").contains("SECRET-OUTPUT"),
            "reason: output_logged"
        );
        // taken back after it is read and logged, before ssh starts: it never starts, and the
        // row said running until then
        let between = || {
            let rows = m.host_exec_log_of("seat_a", 1).unwrap();
            assert_eq!(
                rows[0].stopped.as_deref(),
                Some(RUNNING_WORD),
                "reason: not_logged_before_it_runs"
            );
            assert_eq!(
                stop_host("h_c1"),
                1,
                "reason: run_not_registered_before_it_starts"
            );
        };
        let v = exec_between(&m, &env, "seat_a", "n-h_c1", "reboot", None, &between).unwrap();
        assert_eq!(v["started"], false);
        assert_eq!(v["stopped"], "taken_back");
        let rows = m.host_exec_log_of("seat_a", 1).unwrap();
        assert_eq!(rows[0].command, "reboot");
        assert_eq!(rows[0].stopped.as_deref(), Some("taken_back"));
        assert_eq!(
            exec(&m, &env, "seat_b", "n-h_c1", "uptime", None).unwrap_err(),
            UNKNOWN
        );
        assert_eq!(
            exec(&m, &env, "seat_a", "n-h_c1", "uptime", Some(601)).unwrap_err(),
            "timeout"
        );
        assert_eq!(
            m.host_exec_log_of("seat_a", 5).unwrap().len(),
            2,
            "reason: refused_run_logged"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_partner_run_exports_writable_home_and_logs_only_the_requested_command() {
        use std::os::unix::fs::PermissionsExt;
        let (d, m) = db();
        let data = d.path().join("data");
        std::fs::create_dir_all(data.join("trusted")).unwrap();
        let mut partner = row("h_partner_home", "test_container", "10.0.3.7");
        partner.user = "aibpartner".into();
        m.managed_host_add(&partner).unwrap();
        m.seat_hosts_set(
            "seat_partner_home",
            &["h_partner_home".into()],
            1,
            "page:00",
        )
        .unwrap();
        let fake = d.path().join("ssh");
        std::fs::write(&fake, "#!/bin/sh\nprintf '%s' \"$8\"\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let env = Env {
            data: &data,
            ssh: &fake,
            own: &[],
            now: 7,
        };
        let command = "printf '%s' \"$HOME\"";
        let result = exec(
            &m,
            &env,
            "seat_partner_home",
            "n-h_partner_home",
            command,
            None,
        )
        .unwrap();
        let sent = result["stdout"].as_str().unwrap();
        let (setup, body) = sent.split_once('\n').unwrap();
        assert!(setup.contains("[ -w /home/aibpartner/work ]"));
        assert!(setup.contains("export HOME=/home/aibpartner/work"));
        assert_eq!(body, command);
        assert_eq!(result["rc"], 0);
        assert_eq!(
            m.host_exec_log_of("seat_partner_home", 1).unwrap()[0].command,
            command
        );
    }

    /// C18: the closed list is exactly the six; every other act a seat makes is not on it,
    /// a new word included.
    #[test]
    fn a_host_seat_makes_its_six_acts_and_no_other() {
        for t in [
            "host_exec",
            "host_list",
            "message_inbox",
            "message_read",
            "thread_list",
            "thread_view",
        ] {
            assert!(host_seat_may(&json!({"type": t})), "reason: refused {t}");
        }
        for t in [
            "seat_send",
            "message_send",
            "message_done",
            "message_outbox",
            "thread_open",
            "thread_send",
            "thread_read",
            "seat_now",
            "seat_now_check",
            "seat_now_mine",
            "seat_handoff",
            "seat_ask",
            "gh_view",
            "dm_waiting",
            "dm_show",
            "dm_done",
            "brain_note",
            "pending_list",
            "pending_read",
            "pending_write",
            "seat_fetch",
            "seat_now_all",
            "verify_seat",
            "verify_receipt",
            "verify_events",
            "verify_bundle",
            "verify_preview_get",
            "receipt_request",
            "receipt_read",
            "receipt_withdraw",
            "receipt_list",
            "persona_propose",
            "persona_propose_status",
            "persona_propose_withdraw",
            "a_new_act_nobody_named",
        ] {
            assert!(!host_seat_may(&json!({"type": t})), "reason: let_by {t}");
        }
        assert!(!host_seat_may(&json!({})), "reason: let_by_no_type");
    }
}
