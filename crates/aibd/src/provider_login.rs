//! 重新登入 AI from the page (DESIGN-relogin-card-a9136-1121 r2, 5d33a PREREAD-relogin 0/0/2/3 and
//! r2 0/0/0/3; Andy 11-21 09:1x「為什麼不直接彈窗」): a seat that ended for its login gets a
//! card with 「重新登入」; the built-in page in this pairing presses it, the owner's fingerprint
//! approves it, and aibd runs the provider's own login program the session policy lists.
//!
//! - `{"type":"provider_relogin","provider":"claude"|"codex"|"grok"|"copilot","ticket"?}`: the fingerprint ask,
//!   then the program is started with fixed words ([`args_of`]) and the environment a seat gets.
//!   The answer to this one request (no event, no replay) carries the sign-in address it printed,
//!   checked by [`url_ok`] (https, no user, no port, host exactly [`host_of`]) and rebuilt, and
//!   for codex the one-time device code (5d33a L2: treated as the address is).
//! - `{"type":"provider_relogin_code","login_id","code"}`: claude's paste-back code, written
//!   once to the program's stdin; the same pairing only.
//! - `{"type":"provider_relogin_state","login_id"}`: `running` / `ok` / `failed` and a reason
//!   code; never the address, the code or the program's output.
//!
//! The address, the code and the output live in memory for the round only: never a file, a log
//! line or an event. Events are `provider.login_started` / `provider.login_ended` with
//! `{provider, login_id, ok?, reason?}`. A preview aibd refuses (`login_in_parent`): its seats
//! use the parent's login (`AIBD_SEAT_HOME`). On Windows only claude logs in from the page
//! (Andy 11-26 02:0x「用那台既有的登入,過期或沒有一樣彈出綁定視窗」, c2f0b W-10: the native
//! exe the policy lists, run in the user's profile, the round in its own Job); the others
//! refuse until each is tried there (5d33a N5).
use std::collections::HashMap;
use std::io::Read;
#[cfg(unix)]
use std::process::{Child, Stdio};
use std::process::{ChildStdin, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::AppState;

pub const RELOGIN: &str = "provider_relogin";
pub const RELOGIN_CODE: &str = "provider_relogin_code";
pub const RELOGIN_STATE: &str = "provider_relogin_state";
/// The operation the owner approves.
pub const OP: &str = "provider.login";

/// The providers with a login aibd can run, and the one host each one's sign-in address may
/// have (P0 on Pro 13, DESIGN r2: claude 2.1.311 prints claude.com, codex 0.144.1
/// auth.openai.com).
pub const PROVIDERS: [(&str, &str); 5] = [
    ("claude", "claude.com"),
    ("codex", "auth.openai.com"),
    ("grok", "accounts.x.ai"),
    ("copilot", "github.com"),
    ("agy", "accounts.google.com"),
];

/// Other hosts a provider's sign-in address may have, each exactly as written (5b560 12-09:
/// claude 2.1.340 `auth login --claudeai` in an empty HOME prints https://claude.ai/oauth/… first;
/// Andy 11:09 重綁 Claude ended `url_host_refused`). The host in [`PROVIDERS`] stays.
pub const OTHER_HOSTS: [(&str, &str); 1] = [("claude", "claude.ai")];

/// `host` when it is one of `provider`'s [`OTHER_HOSTS`], exactly.
fn other_host(provider: &str, host: &str) -> Option<&'static str> {
    OTHER_HOSTS
        .iter()
        .find(|(p, h)| *p == provider && *h == host)
        .map(|(_, h)| *h)
}

/// The words the program is run with: fixed, nothing from the caller.
pub fn args_of(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "claude" => Some(&["auth", "login", "--claudeai"]),
        "codex" => Some(&["login", "--device-auth"]),
        "grok" => Some(&["login", "--device-auth"]),
        "copilot" => Some(&["login", "--device-code"]),
        "agy" => Some(&["login", "--no-browser"]),
        _ => None,
    }
}

/// The words that ask whether the login is there now (a yes or no only is read).
pub fn status_args_of(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "claude" => Some(&["auth", "status", "--json"]),
        "codex" => Some(&["login", "status"]),
        // grok 1.0.70 has no status command; `models` says which account it uses (exit 0 either way)
        "grok" => Some(&["models"]),
        "agy" => Some(&["login", "--status"]),
        _ => None,
    }
}

pub fn host_of(provider: &str) -> Option<&'static str> {
    PROVIDERS
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, h)| *h)
}

/// The program must not open a browser on aibd's machine: the page opens the address
/// (5d33a r2: a constant, this round only, never in a seat's environment).
#[cfg(unix)]
pub const NO_BROWSER: (&str, &str) = ("BROWSER", "/usr/bin/true");
#[cfg(not(unix))]
pub const NO_BROWSER: (&str, &str) = ("BROWSER", "none");

/// After a round ends, the next one for the same provider waits this long.
pub const COOL: Duration = Duration::from_secs(30);
/// The most a paste-back code may be.
pub const CODE_MAX: usize = 512;
/// The least a paste-back code may be.
pub const CODE_MIN: usize = 8;
/// The most output read from the program (one byte past it is dropped with the rest).
pub const OUT_MAX: usize = 64 * 1024;

/// `address` as the page may get it: https, no user part, no port, the host exactly
/// `host_of(provider)`; rebuilt from its parts (5d33a L1), else `None`.
pub fn url_ok(address: &str, provider: &str) -> Option<String> {
    let want = host_of(provider)?;
    let rest = address.strip_prefix("https://")?;
    // no fragment, nothing a browser reads differently (`\` is `/` to it), visible ASCII only
    if !rest.bytes().all(|b| b.is_ascii_graphic()) || rest.contains(['#', '\\']) {
        return None;
    }
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    // the authority is the host alone: a user part (`@`) or a port (`:`) makes it differ; an
    // other host of this provider is taken as itself, exactly ([`OTHER_HOSTS`])
    let want = other_host(provider, &rest[..cut]).unwrap_or(want);
    if &rest[..cut] != want {
        return None;
    }
    let tail = &rest[cut..];
    Some(format!("https://{want}{tail}"))
}

/// The first `https://…` run of non-space characters in `text`, ANSI colour codes taken out.
pub fn first_address(text: &str) -> Option<String> {
    let plain = strip_ansi(text);
    let at = plain.find("https://")?;
    let rest = &plain[at..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>')
        .unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

/// codex's one-time device code: a word of 4 and 4–5 capitals or digits joined by `-`, after the
/// address.
pub fn device_code(text: &str) -> Option<String> {
    let plain = strip_ansi(text);
    let after = plain.find("https://").map_or("", |i| &plain[i..]);
    after
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|w| {
            let Some((a, b)) = w.split_once('-') else {
                return false;
            };
            let part = |s: &str, lo: usize, hi: usize| {
                (lo..=hi).contains(&s.len())
                    && s.bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            };
            part(a, 4, 4) && part(b, 4, 5)
        })
        .map(str::to_owned)
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// A paste-back code: [`CODE_MIN`]–[`CODE_MAX`] visible ASCII, no space or line end.
pub fn code_ok(code: &str) -> bool {
    (CODE_MIN..=CODE_MAX).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_graphic())
}

/// Where a round is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Running,
    Ok,
    Failed(&'static str),
}

impl State {
    fn word(&self) -> &'static str {
        match self {
            State::Running => "running",
            State::Ok => "ok",
            State::Failed(_) => "failed",
        }
    }
}

/// One login round, in memory only.
pub struct Round {
    pub id: String,
    pub provider: &'static str,
    /// The pairing that pressed it: only it may send the code or read the state.
    pub by: String,
    pub state: State,
    pub input: Option<ChildStdin>,
    pub code_written: bool,
    pub ended: Option<Instant>,
    /// account-relay: the account this round logs in (none = the first); its browser opens the
    /// sign-in address (Andy 11-28 09:1x).
    pub account_id: Option<String>,
}

type Rounds = Mutex<HashMap<&'static str, Round>>;

fn rounds() -> &'static Rounds {
    static R: std::sync::OnceLock<Rounds> = std::sync::OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The providers whose login runs from the page on Windows (ebab8 11-26 02:08: claude only).
pub const WINDOWS_LOGINS: [&str; 1] = ["claude"];

/// May a round for `provider` start now? `(status, reason)` of the refusal.
pub fn gate(
    provider: &str,
    in_preview: bool,
    on_windows: bool,
    now: Instant,
) -> Result<&'static str, (StatusCode, &'static str)> {
    let Some(p) = PROVIDERS.iter().map(|(p, _)| *p).find(|p| *p == provider) else {
        return Err((StatusCode::BAD_REQUEST, "provider"));
    };
    if in_preview {
        return Err((StatusCode::CONFLICT, "login_in_parent"));
    }
    if on_windows && !WINDOWS_LOGINS.contains(&p) {
        return Err((StatusCode::NOT_IMPLEMENTED, "login_not_tried_here"));
    }
    let g = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(r) = g.get(p) {
        if r.state == State::Running {
            return Err((StatusCode::CONFLICT, "login_running"));
        }
        if r.ended.is_some_and(|e| now.duration_since(e) < COOL) {
            return Err((StatusCode::TOO_MANY_REQUESTS, "login_cooling"));
        }
    }
    Ok(p)
}

/// What the owner is asked: aibd's words and the provider's name only.
pub fn ask_of(provider: &str, by: String) -> crate::owner_ok::Ask {
    ask_for(provider, None, by)
}

/// [`ask_of`] for one account of account-relay (`(id, label)`): its name in the window and its
/// id in the parameters; none = the first account, the same ask as before.
pub fn ask_for(provider: &str, account: Option<(&str, &str)>, by: String) -> crate::owner_ok::Ask {
    let (resource, params) = match account {
        None => (
            format!("重新登入 {provider}(在瀏覽器授權)"),
            json!({"provider": provider}),
        ),
        Some((id, label)) => (
            format!("重新登入 {provider} 帳號「{label}」(在瀏覽器授權)"),
            json!({"provider": provider, "account_id": id}),
        ),
    };
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource,
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// [`env_of`] for `provider`'s login; a copilot login pinned as its seats are (3e53b 11-26:
/// it runs in the user's HOME, where it would download an update into the user's cache).
fn login_env(provider: &str, pass: &[String]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut env = env_of(pass);
    if crate::copilot_wire::is_copilot(provider) {
        crate::copilot_wire::pin_login(
            &mut env,
            crate::copilot_wire::pin_dir(crate::workspace::seat_login_home().as_deref()),
        );
    }
    env
}

/// The environment the login runs in: what a seat's session gets from aibd (the same HOME, so
/// the login lands where the seats read it), and [`NO_BROWSER`].
pub fn env_of(pass: &[String]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let spec = crate::platform::session::Spec {
        id: String::new(),
        argv: Vec::new(),
        cwd: std::path::PathBuf::new(),
        env: vec![(NO_BROWSER.0.to_owned(), NO_BROWSER.1.to_owned())],
        pass: pass.to_vec(),
        input: false,
    };
    crate::platform::session::child_env(&spec, std::env::vars_os())
        .into_iter()
        .filter(|(k, _)| k != crate::platform::session::SESSION_ENV)
        .collect()
}

pub(crate) fn command(
    prog: &std::path::Path,
    args: &[&str],
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Command {
    let mut c = Command::new(prog);
    c.args(args)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)));
    if let Some(home) = home_of(env, cfg!(windows)) {
        c.current_dir(home);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // its own group: at the end the whole group is killed
        c.process_group(0);
    }
    c
}

/// Where the login runs: `HOME`; on Windows `USERPROFILE` (c2f0b W-10 b: the user's profile,
/// where claude keeps its login), names read as Windows reads them (any case).
pub fn home_of(
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    windows: bool,
) -> Option<&std::ffi::OsString> {
    let name = if windows { "USERPROFILE" } else { "HOME" };
    env.iter()
        .find(|(k, _)| {
            if windows {
                k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(name))
            } else {
                k == name
            }
        })
        .map(|(_, v)| v)
        .filter(|v| !v.is_empty())
}

/// The login program and everything it starts (c2f0b W-10 c): on unix its own process group,
/// killed whole; on Windows its own Job ([`aib_sys::session::SessionTree`], KILL_ON_JOB_CLOSE,
/// inside aibd's J0, as a seat is), so nothing of a round outlives it on either.
pub struct Proc {
    #[cfg(unix)]
    child: Child,
    #[cfg(windows)]
    tree: aib_sys::session::SessionTree,
}

/// How long a Windows kill waits for the round's Job to empty.
#[cfg(windows)]
const KILL_LIMIT: Duration = Duration::from_secs(5);

impl Proc {
    /// Start `prog args` with exactly `env`, stdin / stdout / stderr piped; the output pipes
    /// are handed to [`read_into`].
    fn spawn(
        prog: &std::path::Path,
        args: &[&str],
        env: &[(std::ffi::OsString, std::ffi::OsString)],
        out: &Out,
    ) -> Result<(Proc, Option<ChildStdin>), &'static str> {
        #[cfg(unix)]
        {
            let mut cmd = command(prog, args, env);
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().map_err(|_| "login_not_started")?;
            if let Some(o) = child.stdout.take() {
                read_into(o, out.clone());
            }
            if let Some(e) = child.stderr.take() {
                read_into(e, out.clone());
            }
            let input = child.stdin.take();
            Ok((Proc { child }, input))
        }
        #[cfg(windows)]
        {
            // a path that is not text is not guessed at: the policy's exe is a plain path
            let exe = prog.to_str().ok_or("login_not_started")?;
            let spec = aib_sys::session::Spec {
                argv: std::iter::once(exe.to_owned())
                    .chain(args.iter().map(|a| (*a).to_owned()))
                    .collect(),
                cwd: home_of(env, true).map(std::path::PathBuf::from),
                env: env.to_vec(),
                clear_env: true,
                stdin: true,
            };
            let mut tree =
                aib_sys::session::SessionTree::spawn(&spec).map_err(|_| "login_not_started")?;
            if let Some((o, e)) = tree.take_output() {
                read_into(o, out.clone());
                read_into(e, out.clone());
            }
            let input = tree.take_input();
            Ok((Proc { tree }, input))
        }
    }

    /// `Some(exit code)` once the program ended (`Some(None)`: ended with no code); not reaped
    /// on unix, so the group's number stays ours for [`Proc::kill`].
    fn ended(&mut self) -> Option<Option<i32>> {
        #[cfg(unix)]
        {
            crate::gh_view::ended_unreaped(&mut self.child)
        }
        #[cfg(windows)]
        {
            match self.tree.try_exit() {
                Ok(Some(c)) => Some(Some(c)),
                Ok(None) => None,
                Err(_) => Some(None),
            }
        }
    }

    /// Kill the program and whatever it started.
    fn kill(&mut self) {
        #[cfg(unix)]
        {
            if let Ok(pid) = i32::try_from(self.child.id()) {
                let _ = nix::sys::signal::killpg(
                    nix::unistd::Pid::from_raw(pid),
                    nix::sys::signal::Signal::SIGKILL,
                );
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        #[cfg(windows)]
        {
            let _ = self.tree.kill(KILL_LIMIT);
        }
    }
}

/// The program's output so far, in memory, at most [`OUT_MAX`] bytes.
type Out = Arc<Mutex<Vec<u8>>>;

fn read_into(mut from: impl Read + Send + 'static, out: Out) {
    let _ = std::thread::Builder::new()
        .name("aibd-login-out".into())
        .spawn(move || {
            let mut b = [0u8; 1024];
            while let Ok(n) = from.read(&mut b) {
                if n == 0 {
                    break;
                }
                let mut o = out
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let room = OUT_MAX.saturating_sub(o.len());
                o.extend_from_slice(&b[..n.min(room)]);
            }
        });
}

/// What the page gets when the program printed its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub url: String,
    pub device_code: Option<String>,
}

/// Start `prog args` and wait (at most [`crate::timers::PROVIDER_LOGIN_URL_WAIT`]) for the
/// address it prints. The child and its stdin are given back to keep for the round; on any
/// refusal the child is killed.
pub fn start(
    prog: &std::path::Path,
    provider: &str,
    args: &[&str],
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Result<(Proc, Option<ChildStdin>, Started), &'static str> {
    let out: Out = Arc::new(Mutex::new(Vec::new()));
    let (mut child, input) = Proc::spawn(prog, args, env, &out)?;
    let op = crate::timers::PROVIDER_LOGIN_URL_WAIT.begin(None);
    loop {
        let text = {
            let o = out
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            String::from_utf8_lossy(&o).into_owned()
        };
        if let Some(a) = first_address(&text) {
            // the whole address is there once a space or line end follows it
            let whole = strip_ansi(&text)
                .split_once(a.as_str())
                .is_some_and(|(_, after)| after.starts_with(char::is_whitespace));
            let code = device_code(&text);
            if whole && (!matches!(provider, "codex" | "grok" | "copilot") || code.is_some()) {
                let Some(url) = url_ok(&a, provider) else {
                    child.kill();
                    return Err("url_host_refused");
                };
                return Ok((
                    child,
                    input,
                    Started {
                        url,
                        device_code: code,
                    },
                ));
            }
        }
        if child.ended().is_some() || !op.tick() {
            child.kill();
            return Err("no_url");
        }
    }
}

/// Is the login there now? `status_args_of` run to its end; claude: its JSON's `loggedIn`;
/// codex: exit 0.
pub fn logged_in(
    prog: &std::path::Path,
    provider: &str,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> bool {
    let Some(args) = status_args_of(provider) else {
        if provider == "copilot" {
            let home = env
                .iter()
                .find(|(k, _)| k == "HOME")
                .map(|(_, v)| std::path::PathBuf::from(v))
                .or_else(crate::workspace::seat_login_home);
            return home.is_some_and(|h| {
                crate::workspace::copilot_users(&h.join(".copilot").join("config.json"))
            }) && crate::workspace::copilot_token_stored("copilot-cli");
        }
        return false;
    };
    let (code, out) = crate::gh_view::run_timed(
        command(prog, args, env),
        &crate::timers::PROVIDER_LOGIN_STATUS_WAIT,
        None,
    );
    match provider {
        "claude" => {
            code == Some(0)
                && serde_json::from_slice::<Value>(&out)
                    .ok()
                    .and_then(|v| v.get("loggedIn").and_then(Value::as_bool))
                    == Some(true)
        }
        "grok" => code == Some(0) && grok_says_logged_in(&out),
        _ => code == Some(0),
    }
}

/// `grok models`' first line: `You are logged in with …` or `You are not authenticated.`
/// (grok 1.0.70, measured 08de5 11-25); its exit is 0 both ways, so the words are read.
pub fn grok_says_logged_in(out: &[u8]) -> bool {
    strip_ansi(&String::from_utf8_lossy(out))
        .lines()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.trim_start().starts_with("You are logged in"))
}

/// Wait for the program's end (at most [`crate::timers::PROVIDER_LOGIN_WAIT`]), then ask the
/// status. The reason code when it did not log in.
pub fn finish(
    mut child: Proc,
    prog: &std::path::Path,
    provider: &str,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
) -> Result<(), &'static str> {
    let op = crate::timers::PROVIDER_LOGIN_WAIT.begin(None);
    let code = loop {
        // seen without being reaped: the group's number stays ours for the kill below
        if let Some(c) = child.ended() {
            break c;
        }
        if !op.tick() {
            child.kill();
            return Err("timeout");
        }
    };
    // what it started may still hold the group (Job): nothing of it outlives the round
    child.kill();
    if code != Some(0) {
        return Err("exit_not_0");
    }
    if !logged_in(prog, provider, env) {
        return Err("not_logged_in");
    }
    Ok(())
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    let message = match reason {
        "provider" => "body must be {type, provider, ticket?}; provider is claude or codex",
        "login_in_parent" => "a preview logs in through the aibd that runs it: open its page",
        "login_not_tried_here" => "logging in from the page is not tried on this platform yet",
        "login_running" => "a login for this provider is running",
        "login_cooling" => "a login for this provider ended less than 30 s ago",
        "provider_not_listed" => "the session policy lists no such program",
        "login_not_started" => "the login program did not start",
        "url_host_refused" => "the login printed an address aibd does not hand on",
        "no_url" => "the login printed no address in time",
        "login_id" => "no such login round for this page",
        "code" => {
            "the code must be 8-512 visible characters, sent once, for a login that takes one"
        }
        _ => "the login could not be run",
    };
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::CONFLICT => "conflict",
        StatusCode::TOO_MANY_REQUESTS => "rate_limited",
        StatusCode::NOT_IMPLEMENTED => "not_implemented",
        StatusCode::BAD_GATEWAY => "bad_gateway",
        StatusCode::INTERNAL_SERVER_ERROR => "internal",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "message": message,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    #[serde(rename = "type")]
    _kind: String,
    provider: String,
    /// account-relay: the account to log in (none = the first, as before; 6770f IFACE r1)
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    ticket: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    #[serde(rename = "type")]
    _kind: String,
    login_id: String,
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    #[serde(rename = "type")]
    _kind: String,
    login_id: String,
}

/// The listed program for `provider`, resolved now (account-relay's key login uses it too).
pub(crate) fn program_of(st: &AppState, provider: &str) -> Option<std::path::PathBuf> {
    program(st, provider)
}

/// [`env_of`] with an account's config folder (`(variable, folder)`) in place of the first
/// account's (account-relay).
pub(crate) fn env_with(
    pass: &[String],
    account: Option<(&str, &std::path::Path)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut env = env_of(pass);
    if let Some((var, dir)) = account {
        env.retain(|(k, _)| k != var);
        env.push((var.into(), dir.as_os_str().to_owned()));
    }
    env
}

/// The listed program for `provider`, resolved now.
fn program(st: &AppState, provider: &str) -> Option<std::path::PathBuf> {
    let p = st.policy();
    p.programs
        .iter()
        .find(|e| e.name == provider)
        .and_then(|e| crate::allowlist::resolve(&e.path.to_string_lossy(), &p).ok())
}

/// `provider_relogin`, for the built-in page `by` (`page:<pair>`).
pub async fn relogin(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<Ask>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "provider");
    };
    let provider = match gate(
        &req.provider,
        crate::preview::is_preview(),
        cfg!(windows),
        Instant::now(),
    ) {
        Ok(p) => p,
        Err((s, why)) => return refuse(s, why),
    };
    if program(&st, provider).is_none() {
        return refuse(StatusCode::NOT_FOUND, "provider_not_listed");
    }
    let account = match crate::account_relay::relogin_folder(provider, req.account_id.as_deref()) {
        Ok(a) => a,
        Err(why) => return refuse(StatusCode::NOT_FOUND, why),
    };
    let label = req.account_id.as_deref().and_then(|id| {
        let home = crate::plugins_page::home_now()?;
        Some((id, crate::account_relay::read_book(&home).label(id)))
    });
    let ask = ask_for(
        provider,
        label
            .as_ref()
            .filter(|_| account.is_some())
            .map(|(id, l)| (*id, l.as_str())),
        by.clone(),
    );
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&ask);
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let account_id = req.account_id.clone().filter(|_| account.is_some());
    match start_round(&st, provider, account, account_id, by).await {
        Ok(v) => Json(v).into_response(),
        Err((s, why)) => refuse(s, why),
    }
}

/// account-relay's `acct_add`: the login of a new account's folder under the yes it already
/// has; `(login_id, url)`.
pub(crate) async fn start_for(
    st: &AppState,
    provider: &str,
    account: Option<(&'static str, std::path::PathBuf)>,
    account_id: Option<String>,
    by: String,
) -> Result<(String, Option<String>), (StatusCode, &'static str)> {
    let provider = gate(
        provider,
        crate::preview::is_preview(),
        cfg!(windows),
        Instant::now(),
    )?;
    let v = start_round(st, provider, account, account_id, by).await?;
    Ok((
        v["login_id"].as_str().unwrap_or_default().to_owned(),
        v["url"].as_str().map(str::to_owned),
    ))
}

/// One approved login round of `provider` (into `account`'s folder when given): its answer.
async fn start_round(
    st: &AppState,
    provider: &'static str,
    account: Option<(&'static str, std::path::PathBuf)>,
    account_id: Option<String>,
    by: String,
) -> Result<Value, (StatusCode, &'static str)> {
    let st = st.clone();
    let Some(prog) = program(&st, provider) else {
        return Err((StatusCode::NOT_FOUND, "provider_not_listed"));
    };
    let Ok(id) = crate::sessions::new_id("l_") else {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, "login"));
    };
    let account2 = account_id.clone();
    // taken before the program starts, so two approved presses cannot run two
    {
        let mut g = rounds()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if g.get(provider).is_some_and(|r| r.state == State::Running) {
            return Err((StatusCode::CONFLICT, "login_running"));
        }
        g.insert(
            provider,
            Round {
                id: id.clone(),
                provider,
                by: by.clone(),
                state: State::Running,
                input: None,
                code_written: false,
                ended: None,
                account_id,
            },
        );
    }
    let mut env = login_env(provider, &st.policy().env);
    if let Some((var, dir)) = &account {
        env.retain(|(k, _)| k != var);
        env.push(((*var).into(), dir.as_os_str().to_owned()));
    }
    let args = args_of(provider).unwrap_or_default();
    let (p2, e2) = (prog.clone(), env.clone());
    let started = tokio::task::spawn_blocking(move || start(&p2, provider, args, &e2))
        .await
        .unwrap_or(Err("login_not_started"));
    let (child, input, s) = match started {
        Ok(x) => x,
        Err(why) => {
            end(provider, &id, State::Failed(why));
            crate::seats::side_event(
                &st,
                "provider_login",
                "provider.login_ended",
                json!({"provider": provider, "login_id": id, "ok": false, "reason": why}),
            )
            .await;
            let status = if why == "login_not_started" {
                StatusCode::INTERNAL_SERVER_ERROR
            } else {
                StatusCode::BAD_GATEWAY
            };
            return Err((status, why));
        }
    };
    if let Some(r) = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_mut(provider)
        .filter(|r| r.id == id)
    {
        r.input = input;
    }
    crate::seats::side_event(
        &st,
        "provider_login",
        "provider.login_started",
        json!({"provider": provider, "login_id": id}),
    )
    .await;
    let (st2, id2) = (st.clone(), id.clone());
    tokio::spawn(async move {
        let done = tokio::task::spawn_blocking(move || finish(child, &prog, provider, &env))
            .await
            .unwrap_or(Err("login_lost"));
        let state = match done {
            Ok(()) => State::Ok,
            Err(why) => State::Failed(why),
        };
        end(provider, &id2, state.clone());
        let reason = match state {
            State::Failed(w) => Some(w),
            _ => None,
        };
        if reason.is_none() {
            let _ = tokio::task::spawn_blocking(move || {
                crate::account_relay::signed_in_again(provider, account2.as_deref());
            })
            .await;
        }
        crate::seats::side_event(
            &st2,
            "provider_login",
            "provider.login_ended",
            json!({"provider": provider, "login_id": id2, "ok": reason.is_none(),
                "reason": reason}),
        )
        .await;
    });
    // this answer is the only way the address and the code leave aibd (5d33a L2)
    let mode = if s.device_code.is_some() {
        "device"
    } else {
        "paste"
    };
    Ok(
        json!({"done": true, "login_id": id, "provider": provider, "mode": mode,
        "url": s.url, "device_code": s.device_code}),
    )
}

/// Mark round `id` of `provider` ended (its stdin closed).
fn end(provider: &str, id: &str, state: State) {
    if let Some(r) = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_mut(provider)
        .filter(|r| r.id == id)
    {
        r.state = state;
        r.input = None;
        r.ended = Some(Instant::now());
    }
}

/// Write `code` and a line end to round `id`'s program, once, for the pairing `by` that started
/// it; codex takes none.
pub fn write_code(id: &str, by: &str, code: &str) -> Result<(), (StatusCode, &'static str)> {
    let mut g = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(r) = g.values_mut().find(|r| r.id == id && r.by == by) else {
        return Err((StatusCode::NOT_FOUND, "login_id"));
    };
    if r.state != State::Running
        || r.code_written
        || (r.provider != "claude" && r.provider != "agy")
        || !code_ok(code)
    {
        return Err((StatusCode::BAD_REQUEST, "code"));
    }
    let Some(w) = r.input.as_mut() else {
        return Err((StatusCode::BAD_REQUEST, "code"));
    };
    r.code_written = true;
    let mut line = code.as_bytes().to_vec();
    line.push(b'\n');
    std::io::Write::write_all(w, &line)
        .and_then(|()| std::io::Write::flush(w))
        .map_err(|_| (StatusCode::CONFLICT, "code"))
}

/// Round `id`'s state for the pairing `by`.
pub fn state_of(id: &str, by: &str) -> Option<(State, &'static str)> {
    let g = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    g.values()
        .find(|r| r.id == id && r.by == by)
        .map(|r| (r.state.clone(), r.provider))
}

/// The account round `id` logs in, for the pairing `by` (`None`: no such round; `Some(None)`:
/// the first account).
pub fn account_of(id: &str, by: &str) -> Option<Option<String>> {
    let g = rounds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    g.values()
        .find(|r| r.id == id && r.by == by)
        .map(|r| r.account_id.clone())
}

/// `provider_relogin_code`, for the built-in page `by`.
pub async fn code(body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<Code>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "code");
    };
    match write_code(&req.login_id, &by, &req.code) {
        Ok(()) => (
            StatusCode::ACCEPTED,
            Json(json!({"done": false, "login_id": req.login_id, "state": "running"})),
        )
            .into_response(),
        Err((s, why)) => refuse(s, why),
    }
}

/// `provider_relogin_state`, for the built-in page `by`.
pub async fn look(body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<Look>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "login_id");
    };
    let Some((state, provider)) = state_of(&req.login_id, &by) else {
        return refuse(StatusCode::NOT_FOUND, "login_id");
    };
    let reason = match state {
        State::Failed(w) => Some(w),
        _ => None,
    };
    Json(
        json!({"login_id": req.login_id, "provider": provider, "state": state.word(),
        "reason": reason}),
    )
    .into_response()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// RL4 (5d33a L1): only https, no user, no port, the host exactly the provider's; rebuilt.
    #[test]
    fn only_the_providers_own_sign_in_address_is_handed_on() {
        let ok = "https://claude.com/cai/oauth/authorize?code=true&state=abc";
        assert_eq!(url_ok(ok, "claude").as_deref(), Some(ok));
        for bad in [
            "http://claude.com/cai/oauth/authorize",
            "https://evil.example/cai",
            "https://claude.com.evil.example/x",
            "https://x.claude.com/x",
            "https://user@claude.com/x",
            "https://user:pw@claude.com/x",
            "https://claude.com:8443/x",
            "https://CLAUDE.com/x",
            "https://claude.com\\@evil.example/x",
            "https://claude.com/x#frag",
            "https://claude.com@evil.example/x",
            "https://auth.openai.com/codex/device",
        ] {
            assert_eq!(url_ok(bad, "claude"), None, "reason: handed_on {bad}");
        }
        assert_eq!(
            url_ok("https://auth.openai.com/codex/device", "codex").as_deref(),
            Some("https://auth.openai.com/codex/device")
        );
        assert_eq!(url_ok("https://claude.com/x", "gemini"), None);
        // claude 2.1.340 signs in at claude.ai too (5b560 12-09, Andy 11:09 url_host_refused)
        let ai = "https://claude.ai/oauth/authorize?code=true&client_id=x&state=abc";
        assert_eq!(
            url_ok(ai, "claude").as_deref(),
            Some(ai),
            "reason: claude_ai_refused"
        );
        for bad in [
            "https://claude.ai.evil.example/oauth/authorize",
            "https://x.claude.ai/oauth/authorize",
            "https://evil-claude.ai/x",
            "https://CLAUDE.ai/x",
            "https://user@claude.ai/x",
            "https://claude.ai:443/x",
            "https://claude.ai@evil.example/x",
            "http://claude.ai/oauth/authorize",
        ] {
            assert_eq!(
                url_ok(bad, "claude"),
                None,
                "reason: claude_ai_like_handed_on {bad}"
            );
        }
        for other in ["codex", "grok", "copilot", "gemini"] {
            assert_eq!(
                url_ok("https://claude.ai/oauth/authorize", other),
                None,
                "reason: other_provider_host {other}"
            );
        }
        // grok / copilot: the hosts their device logins print (measured 08de5 11-25)
        assert_eq!(
            url_ok("https://accounts.x.ai/oauth2/device?user_code=X", "grok").as_deref(),
            Some("https://accounts.x.ai/oauth2/device?user_code=X")
        );
        assert_eq!(
            url_ok("https://github.com/login/device", "copilot").as_deref(),
            Some("https://github.com/login/device")
        );
        for (bad, p) in [
            ("https://x.ai/oauth2/device", "grok"),
            ("https://accounts.x.ai.evil.example/x", "grok"),
            ("https://github.com.evil.example/login/device", "copilot"),
            ("https://gist.github.com/x", "copilot"),
            ("https://github.com/login/device", "grok"),
        ] {
            assert_eq!(url_ok(bad, p), None, "reason: handed_on {bad}");
        }
    }

    /// ebab8 condition 5: grok's and copilot's own words, as their login and status print them
    /// (grok 1.0.70, copilot 1.0.115; codes made up).
    #[test]
    fn grok_and_copilot_logins_are_read_from_their_own_words() {
        let grok = "To sign in, open this URL in your browser:\n\n  https://accounts.x.ai/oauth2/device?user_code=QWER-TY12\n\nConfirm this code in your browser:\n\n  QWER-TY12\n";
        assert_eq!(
            first_address(grok).as_deref(),
            Some("https://accounts.x.ai/oauth2/device?user_code=QWER-TY12")
        );
        assert_eq!(device_code(grok).as_deref(), Some("QWER-TY12"));
        let copilot = "To authenticate, visit https://github.com/login/device and enter code ABCD-1234\nWaiting for authorization...\n";
        assert_eq!(
            first_address(copilot).as_deref(),
            Some("https://github.com/login/device")
        );
        assert_eq!(device_code(copilot).as_deref(), Some("ABCD-1234"));
        assert_eq!(args_of("grok"), Some(&["login", "--device-auth"][..]));
        assert_eq!(args_of("copilot"), Some(&["login", "--device-code"][..]));
        // grok: `models` exits 0 both ways; its first line is what says it
        assert_eq!(status_args_of("grok"), Some(&["models"][..]));
        assert!(grok_says_logged_in(
            b"You are logged in with grok.com.\n\nDefault model: grok-4.6\n"
        ));
        assert!(
            !grok_says_logged_in(b"You are not authenticated.\n\nDefault model: grok-4.6\n"),
            "reason: grok_not_authenticated_is_logged_in"
        );
        assert!(!grok_says_logged_in(b""), "reason: grok_empty_is_logged_in");
        assert!(
            !grok_says_logged_in(b"Default model: grok-4.6\nYou are logged in with grok.com.\n"),
            "reason: grok_not_first_line"
        );
        // copilot has no status words: its config and the stored token are looked at
        assert_eq!(status_args_of("copilot"), None);
    }

    #[test]
    fn the_address_and_the_device_code_are_read_from_the_output() {
        let claude = "Opening browser to sign in…\nIf the browser didn't open, visit: \u{1b}[1mhttps://claude.com/cai/oauth/authorize?a=1\u{1b}[0m\nPaste code here if prompted > ";
        assert_eq!(
            first_address(claude).as_deref(),
            Some("https://claude.com/cai/oauth/authorize?a=1")
        );
        assert_eq!(device_code(claude), None);
        let codex = "1. Open this link\n   https://auth.openai.com/codex/device\n2. Enter this one-time code\n   ABCD-12345\n";
        assert_eq!(
            first_address(codex).as_deref(),
            Some("https://auth.openai.com/codex/device")
        );
        assert_eq!(device_code(codex).as_deref(), Some("ABCD-12345"));
        assert_eq!(device_code("ABCD-1234 before any address"), None);
    }

    /// RL3: the words are fixed; nothing a caller sends is among them.
    #[test]
    fn the_program_runs_with_fixed_words_only() {
        assert_eq!(
            args_of("claude"),
            Some(&["auth", "login", "--claudeai"][..])
        );
        assert_eq!(args_of("codex"), Some(&["login", "--device-auth"][..]));
        assert_eq!(args_of("grok"), Some(&["login", "--device-auth"][..]));
        assert_eq!(args_of("copilot"), Some(&["login", "--device-code"][..]));
        assert_eq!(args_of("bash"), None);
        let bad = json!({"type": RELOGIN, "provider": "claude", "args": ["--email", "x"]});
        assert!(
            serde_json::from_value::<Ask>(bad).is_err(),
            "reason: caller_words_taken"
        );
    }

    #[test]
    fn a_code_is_visible_characters_of_a_bounded_length() {
        assert!(code_ok("abcDEF12-_#x"));
        assert!(!code_ok("short"));
        assert!(!code_ok("has space inside"));
        assert!(!code_ok("line\nend123"));
        assert!(!code_ok(&"x".repeat(CODE_MAX + 1)));
    }

    /// RL8 / N5: a preview, Windows, an unknown provider, a running round and a cooling one are
    /// refused.
    #[test]
    fn a_round_starts_only_in_the_parent_one_at_a_time() {
        let now = Instant::now();
        assert_eq!(
            gate("claude", true, false, now),
            Err((StatusCode::CONFLICT, "login_in_parent")),
            "reason: preview_logs_in"
        );
        // 11-26: on Windows claude logs in from the page; the others not yet (another test's
        // claude round may be running or cooling here, so only "not refused for Windows" is read)
        assert_ne!(
            gate("claude", false, true, now),
            Err((StatusCode::NOT_IMPLEMENTED, "login_not_tried_here")),
            "reason: windows_claude_refused"
        );
        for p in ["codex", "grok", "copilot"] {
            assert_eq!(
                gate(p, false, true, now),
                Err((StatusCode::NOT_IMPLEMENTED, "login_not_tried_here")),
                "reason: windows_{p}_let_through"
            );
        }
        assert_eq!(
            gate("bash", false, false, now),
            Err((StatusCode::BAD_REQUEST, "provider"))
        );
        // codex is kept for this test: the other tests do not use its slot
        let put = |state: State, ended: Option<Instant>| {
            rounds().lock().unwrap().insert(
                "codex",
                Round {
                    id: "l_t".into(),
                    provider: "codex",
                    by: "page:a".into(),
                    state,
                    input: None,
                    code_written: false,
                    ended,
                    account_id: None,
                },
            );
        };
        put(State::Running, None);
        assert_eq!(
            gate("codex", false, false, now),
            Err((StatusCode::CONFLICT, "login_running")),
            "reason: two_rounds"
        );
        put(State::Ok, Some(now));
        assert_eq!(
            gate("codex", false, false, now + Duration::from_secs(5)),
            Err((StatusCode::TOO_MANY_REQUESTS, "login_cooling")),
            "reason: no_cooling"
        );
        assert_eq!(gate("codex", false, false, now + COOL), Ok("codex"));
        // RL6: the state is the pressing pairing's only; codex takes no code
        assert!(
            state_of("l_t", "page:b").is_none(),
            "reason: other_page_reads"
        );
        assert_eq!(state_of("l_t", "page:a").map(|s| s.1), Some("codex"));
        assert_eq!(
            write_code("l_t", "page:a", "abcdefgh123"),
            Err((StatusCode::BAD_REQUEST, "code"))
        );
        rounds().lock().unwrap().remove("codex");
    }

    /// RL2: the fingerprint is asked for this operation, which is wired.
    #[test]
    fn the_login_asks_the_owners_fingerprint() {
        assert!(
            crate::owner_ok::WIRED.contains(&OP),
            "reason: login_without_fingerprint"
        );
        let a = ask_of("claude", "page:a".into());
        assert_eq!(a.operation, OP);
        assert!(!a.resource.contains("http"));
    }

    /// 3e53b 11-26: a copilot login is pinned (no update downloaded into the user's cache);
    /// another provider's login gets no copilot names.
    #[test]
    fn a_copilot_login_is_pinned() {
        let get = |env: &[(std::ffi::OsString, std::ffi::OsString)], k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        let cp = login_env("copilot", &[]);
        assert_eq!(
            get(&cp, "COPILOT_AUTO_UPDATE").as_deref(),
            Some("false"),
            "reason: copilot_login_unpinned"
        );
        for other in ["codex", "grok", "claude"] {
            let env = login_env(other, &[]);
            assert!(
                get(&env, "COPILOT_AUTO_UPDATE").is_none(),
                "reason: pin_given_to {other}"
            );
        }
    }

    /// c2f0b W-10 b: the login runs in HOME on unix and in the user's profile on Windows, the
    /// name read in any case there; an empty one is no folder.
    #[test]
    fn the_login_runs_in_the_users_profile_on_windows() {
        let env: Vec<(std::ffi::OsString, std::ffi::OsString)> = vec![
            ("HOME".into(), "/Users/u".into()),
            ("UserProfile".into(), r"C:\Users\u".into()),
        ];
        assert_eq!(
            home_of(&env, false).map(|v| v.to_string_lossy().into_owned()),
            Some("/Users/u".into()),
            "reason: unix_not_home"
        );
        assert_eq!(
            home_of(&env, true).map(|v| v.to_string_lossy().into_owned()),
            Some(r"C:\Users\u".into()),
            "reason: windows_not_profile"
        );
        let bare: Vec<(std::ffi::OsString, std::ffi::OsString)> = vec![
            ("HOME".into(), "/Users/u".into()),
            ("USERPROFILE".into(), "".into()),
        ];
        assert_eq!(home_of(&bare, true), None, "reason: windows_used_home");
        assert_eq!(home_of(&[], false), None);
    }

    /// RL10: the login runs with the seats' HOME and without a browser of its own; aibd's own
    /// keys and the session marker are not given.
    #[test]
    fn the_login_runs_where_the_seats_read_their_login() {
        let env = env_of(&[]);
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(get(NO_BROWSER.0).as_deref(), Some(NO_BROWSER.1));
        if let Ok(h) = std::env::var("HOME") {
            assert_eq!(get("HOME"), Some(h), "reason: home_not_the_seats");
        }
        assert!(get(crate::platform::session::SESSION_ENV).is_none());
        assert!(env
            .iter()
            .all(|(k, _)| !k.to_string_lossy().starts_with("AIBD_")));
    }

    #[cfg(unix)]
    fn script(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
        let p = dir.join("fake-login");
        crate::test_script::write(&p, &format!("#!/bin/sh\n{body}\n"));
        p
    }

    /// ebab8 condition 5: a grok / copilot login hands the page the address and the code only;
    /// whatever else the program prints (a token among it) is not in what comes back, and a
    /// device login without its code is not handed on.
    #[cfg(unix)]
    #[test]
    fn a_grok_or_copilot_login_hands_on_the_address_and_the_code_only() {
        let d = tempfile::tempdir().unwrap();
        let env = vec![("PATH".into(), "/usr/bin:/bin".into())];
        for (provider, body, url, code) in [
            (
                "grok",
                "echo 'token: xai-SECRETSECRETSECRET'\necho 'open: https://accounts.x.ai/oauth2/device?user_code=QWER-TY12 '\necho 'Confirm: QWER-TY12'\necho 'refresh_token=SECRETSECRET'\nsleep 30",
                "https://accounts.x.ai/oauth2/device?user_code=QWER-TY12",
                "QWER-TY12",
            ),
            (
                "copilot",
                "echo 'gho_SECRETSECRETSECRET'\necho 'To authenticate, visit https://github.com/login/device and enter code ABCD-1234'\nsleep 30",
                "https://github.com/login/device",
                "ABCD-1234",
            ),
        ] {
            let p = script(d.path(), body);
            let (mut child, _input, s) = start(&p, provider, &[], &env).unwrap();
            child.kill();
            assert_eq!(s.url, url, "reason: {provider}_url");
            assert_eq!(s.device_code.as_deref(), Some(code), "reason: {provider}_code");
            let handed = format!("{} {:?}", s.url, s.device_code);
            assert!(!handed.contains("SECRET"), "reason: {provider}_token_handed_on");
        }
        // an address with no code yet is waited on, not handed on without it
        let p = script(
            d.path(),
            "echo 'visit https://github.com/login/device now'\nexit 0",
        );
        assert_eq!(
            start(&p, "copilot", &[], &env).err(),
            Some("no_url"),
            "reason: copilot_without_code"
        );
        // grok's status: exit 0 with "not authenticated" is not a login
        let p = script(
            d.path(),
            "echo 'You are not authenticated.'\necho\necho 'Default model: grok-4.6'\nexit 0",
        );
        assert!(
            !logged_in(&p, "grok", &env),
            "reason: grok_exit_0_is_logged_in"
        );
        let p = script(
            d.path(),
            "echo 'You are logged in with grok.com.'\necho\necho 'Default model: grok-4.6'\nexit 0",
        );
        assert!(logged_in(&p, "grok", &env));
    }

    /// RL5 / RL6 / RL7: the address comes back, the code reaches the program once as a line,
    /// and a program that does not end is killed at the bound.
    #[cfg(unix)]
    #[test]
    fn the_program_prints_its_address_takes_the_code_and_is_ended() {
        let d = tempfile::tempdir().unwrap();
        let got = d.path().join("got");
        let p = script(
            d.path(),
            &format!(
                "echo 'visit: https://claude.com/cai/oauth/authorize?x=1'\nprintf 'Paste code > '\nread c\necho \"$c\" > '{}'\nexit 3",
                got.display()
            ),
        );
        let env = vec![("PATH".into(), "/usr/bin:/bin".into())];
        let (child, input, s) = start(&p, "claude", &[], &env).unwrap();
        assert_eq!(s.url, "https://claude.com/cai/oauth/authorize?x=1");
        assert_eq!(s.device_code, None);
        rounds().lock().unwrap().insert(
            "claude",
            Round {
                id: "l_c".into(),
                provider: "claude",
                by: "page:a".into(),
                state: State::Running,
                input,
                code_written: false,
                ended: None,
                account_id: None,
            },
        );
        assert_eq!(
            write_code("l_c", "page:b", "abcdefgh123"),
            Err((StatusCode::NOT_FOUND, "login_id")),
            "reason: other_page_writes"
        );
        write_code("l_c", "page:a", "abcdefgh123").unwrap();
        assert_eq!(
            write_code("l_c", "page:a", "abcdefgh123"),
            Err((StatusCode::BAD_REQUEST, "code")),
            "reason: code_written_twice"
        );
        assert_eq!(
            finish(child, &p, "claude", &env),
            Err("exit_not_0"),
            "reason: a_failed_login_is_ok"
        );
        assert_eq!(std::fs::read_to_string(&got).unwrap(), "abcdefgh123\n");
        rounds().lock().unwrap().remove("claude");
        // an address on another host is not handed on, and the program is not left running
        // (claude.ai is claude's own since 2.1.340: another host here)
        let p = script(
            d.path(),
            "echo 'visit: https://claude.ai.evil.example/x '\nsleep 30",
        );
        assert_eq!(
            start(&p, "claude", &[], &env).err(),
            Some("url_host_refused"),
            "reason: url_host_refused"
        );
    }
}
