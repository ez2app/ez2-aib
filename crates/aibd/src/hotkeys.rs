//! The system-wide keys while aibd runs (DESIGN-rail-R2b-hotkeys r2, addendum 1): the settings'
//! acts for the built-in page, the second aibd that holds the keys ([`aib_sys::hotkey`]), and the
//! way of a press to one page ([`crate::hotkey_pages`]).
//!
//! The second aibd is treated as a stranger: it gets an empty environment and three checked
//! keys, and only its few known lines are read. Any other line, a line too long or presses too
//! fast end it, and it is not started again until the settings are saved or aibd starts anew.
//! A press is not stored and not logged; it goes to the page as `event: hotkey` without an `id:`,
//! so a reconnect never replays it.

use std::convert::Infallible;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::hotkey_cfg::{self, Hotkeys};
use crate::hotkey_pages::Pages;

/// Read the settings and how the keys stand.
pub const GET: &str = "hotkeys_get";
/// Change the settings (all of a group or nothing).
pub const SET: &str = "hotkeys_set";
/// The page says when a person last used it.
pub const USED: &str = "hotkey_used";
/// The page asks for the key it was told of; it acts only on a yes.
pub const TAKE: &str = "hotkey_take";

/// The longest line the second aibd may write.
const LINE_MAX: u64 = 200;
/// It tells at most two presses a second ([`aib_sys::hotkey::GAP`]); this many within one second
/// is not it any more (one more than two, for a late read).
const FAST: usize = 4;
/// How often it is started when it ends by itself.
const STARTS: u8 = 3;
/// After this long without ending, the count starts again.
const STEADY: Duration = Duration::from_secs(600);

type Tx = tokio::sync::mpsc::Sender<Result<Event, Infallible>>;

static EXE: OnceLock<PathBuf> = OnceLock::new();
static PAGES: LazyLock<Mutex<Pages<Tx>>> = LazyLock::new(|| Mutex::new(Pages::new(Instant::now())));
static RUN: Mutex<Run> = Mutex::new(Run {
    turn: 0,
    child: None,
    state: "off",
    keys: [None; 3],
});

/// The second aibd as it stands.
struct Run {
    /// Grows with every start and stop: a thread of an older turn says nothing any more.
    turn: u64,
    child: Option<Arc<Mutex<Kid>>>,
    /// `off`, `starting`, `on`, `not_here`, `other_version`, `stopped`.
    state: &'static str,
    /// Per slot: the system gave the key, refused it, or it was not asked for.
    keys: [Option<bool>; 3],
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// This program (main only: a test's own binary is never started as the second aibd).
pub fn set_exe(exe: PathBuf) {
    let _ = EXE.set(exe);
}

/// The second aibd, ended and reaped when dropped. On Windows it is in a Job that ends it with
/// aibd, whatever ends aibd; elsewhere it ends with its stdin.
struct Kid {
    child: Child,
    #[cfg(windows)]
    _job: aib_sys::job::Job,
}

impl Drop for Kid {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(exe: &Path, args: &[String; 3]) -> Option<Kid> {
    let mut c = Command::new(exe);
    c.arg(aib_sys::hotkey::RUN_ARG)
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        if let Some(r) = std::env::var_os("SystemRoot") {
            c.env("SystemRoot", r);
        }
        let job = aib_sys::job::Job::new().ok()?;
        let child = job.spawn(&mut c).ok()?;
        Some(Kid { child, _job: job })
    }
    #[cfg(not(windows))]
    {
        c.spawn().ok().map(|child| Kid { child })
    }
}

/// One known line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Version,
    /// Slot 1..=3 and whether the system gave it.
    Key(usize, bool),
    Press(usize),
}

/// Reads the second aibd until it ends (`Ok`) or is not what it should be.
fn listen(
    from: impl Read,
    version: &str,
    now: impl Fn() -> Instant,
    mut said: impl FnMut(Said),
) -> Result<(), &'static str> {
    let mut r = BufReader::new(from);
    let mut first = true;
    let mut last: Vec<Instant> = Vec::new();
    loop {
        let mut b = Vec::new();
        let n = r.by_ref().take(LINE_MAX).read_until(b'\n', &mut b);
        if !matches!(n, Ok(n) if n > 0) {
            return Ok(());
        }
        let line = b.strip_suffix(b"\n").ok_or("stopped")?;
        let line = std::str::from_utf8(line).map_err(|_| "stopped")?;
        if first {
            if line.strip_prefix("v ") != Some(version) {
                return Err("other_version");
            }
            first = false;
            said(Said::Version);
            continue;
        }
        let slot = |t: &str| ["1", "2", "3"].iter().position(|s| *s == t).map(|i| i + 1);
        let one = match line.split_once(' ') {
            Some(("on", s)) => slot(s).map(|s| Said::Key(s, true)),
            Some(("no", s)) => slot(s).map(|s| Said::Key(s, false)),
            _ => slot(line).map(Said::Press),
        };
        let one = one.ok_or("stopped")?;
        if matches!(one, Said::Press(_)) {
            let t = now();
            last.retain(|x| t.saturating_duration_since(*x) < Duration::from_secs(1));
            last.push(t);
            if last.len() >= FAST {
                return Err("stopped");
            }
        }
        said(one);
    }
}

/// Changes how it stands, unless a newer start or stop came.
fn set(turn: u64, f: impl FnOnce(&mut Run)) -> bool {
    let mut r = lock(&RUN);
    let mine = r.turn == turn;
    if mine {
        f(&mut r);
    }
    mine
}

/// Its exit code; killed when it does not end within the timer's two seconds.
fn ended(kid: &Mutex<Kid>) -> Option<i32> {
    let op = crate::timers::HOTKEY_END_WAIT.begin(None);
    loop {
        if let Ok(Some(s)) = lock(kid).child.try_wait() {
            return s.code();
        }
        if !op.tick() {
            let _ = lock(kid).child.kill();
            return None;
        }
    }
}

/// Holds the keys of one turn: starts the second aibd, reads it, starts it again when it ended
/// by itself, at most [`STARTS`] times.
fn hold(turn: u64, exe: &Path, args: &[String; 3], press: impl Fn(usize)) {
    let mut left = STARTS;
    while left > 0 {
        left -= 1;
        let began = Instant::now();
        let Some(mut kid) = start(exe, args) else {
            break;
        };
        let out = kid.child.stdout.take();
        let kid = Arc::new(Mutex::new(kid));
        let mine = set(turn, |r| {
            (r.child, r.state, r.keys) = (Some(kid.clone()), "starting", [None; 3]);
        });
        let (true, Some(out)) = (mine, out) else {
            return; // the kid is dropped here: ended and reaped
        };
        let end = listen(out, &crate::selfcheck::version_line(), Instant::now, |s| {
            let mine = set(turn, |r| match s {
                Said::Version => {}
                Said::Key(i, ok) => {
                    r.keys[i - 1] = Some(ok);
                    r.state = "on";
                }
                Said::Press(_) => {}
            });
            if let (true, Said::Press(i)) = (mine, s) {
                press(i);
            }
        });
        let state = match end {
            Err(why) => Some(why),
            Ok(()) if ended(&kid) == Some(i32::from(aib_sys::hotkey::NOT_HERE)) => Some("not_here"),
            Ok(()) => None,
        };
        let state = state.or((left == 0 && began.elapsed() < STEADY).then_some("stopped"));
        let mine = set(turn, |r| {
            (r.child, r.keys) = (None, [None; 3]);
            r.state = state.unwrap_or("starting");
        });
        if state.is_some() || !mine {
            return;
        }
        if began.elapsed() >= STEADY {
            left = STARTS;
        }
        crate::timers::HOTKEY_RESTART.begin(None).tick();
        if !set(turn, |_| {}) {
            return;
        }
    }
    set(turn, |r| r.state = "stopped");
}

/// Ends the second aibd; the system takes the keys back with it.
pub fn stop() {
    turn_over("off");
}

/// A new turn: whatever held the keys ends now.
fn turn_over(state: &'static str) -> u64 {
    let (old, turn) = {
        let mut r = lock(&RUN);
        r.turn += 1;
        (r.state, r.keys) = (state, [None; 3]);
        (r.child.take(), r.turn)
    };
    if let Some(k) = old {
        let mut k = lock(&k);
        let _ = k.child.kill();
        let _ = k.child.wait();
    }
    turn
}

/// Makes the keys what the settings say: at aibd's start and after each set.
pub fn apply(h: &Hotkeys) {
    let args = h.run_args().filter(|_| !crate::dryrun::on());
    let (Some(args), Some(exe)) = (args, EXE.get()) else {
        return stop();
    };
    let turn = turn_over("starting");
    let exe = exe.clone();
    let t = std::thread::Builder::new().name("hotkeys".into());
    if t.spawn(move || hold(turn, &exe, &args, press)).is_err() {
        set(turn, |r| r.state = "stopped");
    }
}

/// A slot was pressed: the page a person used last is told, if there is one.
pub fn press(slot: usize) {
    let Some(what) = aib_sys::hotkey::ACTIONS.get(slot.wrapping_sub(1)) else {
        return;
    };
    let Ok(n) = crate::sessions::new_id("hk_") else {
        return;
    };
    let e = told(json!({"do": what, "n": n}));
    lock(&PAGES).press(n, Instant::now(), |tx| tx.try_send(Ok(e)).is_ok());
}

/// An `event: hotkey` block: no `id:`, it is never stored.
fn told(v: Value) -> Event {
    Event::default().event("hotkey").data(v.to_string())
}

/// An open stream of the built-in page; leaves the list when dropped.
pub struct Joined(String);

impl Drop for Joined {
    fn drop(&mut self) {
        lock(&PAGES).leave(&self.0);
    }
}

fn who(page: &crate::pairing::PageAccess) -> String {
    page.digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// A stream may be told of keys when it is the main one of the built-in page in a confirmed
/// pairing. (aibd listens on this computer only: [`crate::config`].)
pub async fn join(c: &crate::guard::Caller, only: bool, tx: &Tx) -> Option<Joined> {
    let crate::guard::Caller::Page(a) = c else {
        return None;
    };
    if only || !a.confirmed || a.preview || crate::seat_input::held_as_user_page(a).await {
        return None;
    }
    let id = crate::sessions::new_id("hp_").ok()?;
    tx.try_send(Ok(told(json!({"page": id})))).ok()?;
    lock(&PAGES).join(id.clone(), who(a), tx.clone());
    Some(Joined(id))
}

pub fn is_act(body: &Value) -> bool {
    let k = body.get("type").and_then(Value::as_str);
    matches!(k, Some(GET | SET | USED | TAKE))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Used {
    #[serde(rename = "type")]
    _type: String,
    page: String,
    ago_s: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Take {
    #[serde(rename = "type")]
    _type: String,
    page: String,
    n: String,
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    let v = json!({"code": code, "reason": code, "message": message,
        "request_id": crate::guard::request_id()});
    (status, Json(v)).into_response()
}

/// The settings and how the keys stand now.
fn status(h: &Hotkeys) -> Value {
    let mut v = h.status();
    let r = lock(&RUN);
    v["run"] = json!({"here": aib_sys::hotkey::HERE, "state": r.state, "keys": r.keys,
        "missed": lock(&PAGES).missed(Instant::now())});
    v
}

/// The four acts, for the built-in page `page`.
pub async fn act(page: &crate::pairing::PageAccess, body: Value) -> Response {
    let bad = || {
        refuse(
            StatusCode::BAD_REQUEST,
            hotkey_cfg::BODY,
            "the body is not one of this act",
        )
    };
    match body.get("type").and_then(Value::as_str) {
        Some(USED) => {
            let Ok(u) = Used::deserialize(&body) else {
                return bad();
            };
            let ago = Duration::from_secs(u.ago_s.into());
            let ok = lock(&PAGES).used(&u.page, &who(page), ago, Instant::now());
            return Json(json!({"ok": ok})).into_response();
        }
        Some(TAKE) => {
            let Ok(t) = Take::deserialize(&body) else {
                return bad();
            };
            let ok = lock(&PAGES).take(&t.page, &who(page), &t.n, Instant::now());
            return Json(json!({"ok": ok})).into_response();
        }
        _ => {}
    }
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "hotkey_off",
            "aibd has no data folder for the shortcuts here",
        );
    };
    let done = tokio::task::spawn_blocking(move || {
        if body.get("type").and_then(Value::as_str) == Some(GET) {
            return Ok(hotkey_cfg::read(&data));
        }
        // one set and its start at a time: the keys end up as the last file written says
        static ONE: Mutex<()> = Mutex::new(());
        let _one = lock(&ONE);
        let before = hotkey_cfg::read(&data).run_args();
        let h = hotkey_cfg::change(&data, &body)?;
        // saving again also starts anew what had stopped
        if h.run_args() != before || lock(&RUN).state == "stopped" {
            apply(&h);
        }
        Ok(h)
    })
    .await;
    match done {
        Ok(Ok(h)) => Json(status(&h)).into_response(),
        Ok(Err(code)) => refuse(
            match code {
                hotkey_cfg::TAKEN => StatusCode::CONFLICT,
                hotkey_cfg::STORE => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::BAD_REQUEST,
            },
            code,
            "the shortcuts were not changed",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            hotkey_cfg::STORE,
            "the shortcuts were not changed",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(text: &str, step_ms: u64) -> (Vec<Said>, Result<(), &'static str>) {
        let mut got = Vec::new();
        let (t, n) = (Instant::now(), std::cell::Cell::new(0u32));
        let now = || {
            n.set(n.get() + 1);
            t + Duration::from_millis(step_ms) * n.get()
        };
        let r = listen(text.as_bytes(), "aibd 1", now, |s| got.push(s));
        (got, r)
    }

    #[test]
    fn only_the_known_lines_are_taken() {
        let (got, r) = hear("v aibd 1\non 1\nno 3\n1\n3\n", 600);
        assert_eq!(r, Ok(()));
        let want = [
            Said::Version,
            Said::Key(1, true),
            Said::Key(3, false),
            Said::Press(1),
            Said::Press(3),
        ];
        assert_eq!(got, want, "reason: line_lost");
        for odd in ["4\n", "0\n", "01\n", "on 4\n", "hello\n", "\n", "1 \n", "1"] {
            let (got, r) = hear(&format!("v aibd 1\n{odd}"), 600);
            assert_eq!(r, Err("stopped"), "reason: odd_line_taken {odd:?}");
            assert_eq!(got, [Said::Version], "reason: odd_line_taken {odd:?}");
        }
        let long = format!("v aibd 1\n{}", "1".repeat(1 << 20));
        assert_eq!(
            hear(&long, 600).1,
            Err("stopped"),
            "reason: long_line_taken"
        );
    }

    #[test]
    fn another_version_is_not_listened_to() {
        for v in ["v aibd 2\n1\n", "1\n", "v aibd 10\n1\n", "on 1\n"] {
            assert_eq!(
                hear(v, 600),
                (Vec::new(), Err("other_version")),
                "reason: other_version_heard {v:?}"
            );
        }
    }

    /// What a stand-in does after its lines.
    #[derive(Clone, Copy)]
    enum Then {
        /// Waits on its stdin, as the second aibd does.
        Waits,
        Exits(u8),
    }

    /// A stand-in for the second aibd: writes the version and `lines`, counts its starts in
    /// `<name>.n`, then `then`. No key is asked for. It gets no environment, so every path in it
    /// is whole.
    fn stand_in(dir: &Path, name: &str, lines: &str, then: Then) -> PathBuf {
        let (said, n) = (
            dir.join(format!("{name}.txt")),
            dir.join(format!("{name}.n")),
        );
        let v = crate::selfcheck::version_line();
        std::fs::write(&said, format!("v {v}\n{lines}")).unwrap();
        let (said, n) = (said.display(), n.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let then = match then {
                Then::Waits => "read x".to_owned(),
                Then::Exits(c) => format!("exit {c}"),
            };
            let f = dir.join(name);
            let body = format!("#!/bin/sh\necho x >> '{n}'\n/bin/cat '{said}'\n{then}\n");
            std::fs::write(&f, body).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
            f
        }
        #[cfg(windows)]
        {
            let then = match then {
                Then::Waits => "set /p x=".to_owned(),
                Then::Exits(c) => format!("exit {c}"),
            };
            let f = dir.join(format!("{name}.cmd"));
            let body = format!("@echo off\r\necho x>>\"{n}\"\r\ntype \"{said}\"\r\n{then}\r\n");
            std::fs::write(&f, body).unwrap();
            f
        }
    }

    /// Whether the process `pid` is there.
    fn alive(pid: u32) -> bool {
        let pid = pid.to_string();
        #[cfg(unix)]
        {
            let o = Command::new("/bin/kill").args(["-0", &pid]).output();
            o.is_ok_and(|o| o.status.success())
        }
        #[cfg(windows)]
        {
            let o = Command::new("tasklist")
                .args(["/nh", "/fo", "csv", "/fi", &format!("PID eq {pid}")])
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\""))
        }
    }

    /// One test for all that uses the one [`RUN`]. On Windows it goes through the real Job.
    #[test]
    #[allow(clippy::disallowed_methods)] // ADR 0005 named exception: test pacing, not a daemon timer
    fn the_second_aibd_is_held_ended_and_not_trusted() {
        let d = tempfile::tempdir().unwrap();
        let at = d.path().to_owned();
        let args = ["C-A-9", "-", "-"].map(str::to_owned);
        let (tx, rx) = std::sync::mpsc::channel();
        let go = |name: &str, lines: &str, then: Then| {
            let exe = stand_in(&at, name, lines, then);
            let (turn, args, tx) = (turn_over("starting"), args.clone(), tx.clone());
            std::thread::spawn(move || hold(turn, &exe, &args, |i| tx.send(i).unwrap()))
        };
        let starts = |name: &str| {
            let n = std::fs::read_to_string(at.join(format!("{name}.n"))).unwrap_or_default();
            n.lines().count()
        };
        let state = || {
            let r = lock(&RUN);
            (r.state, r.keys)
        };
        // it runs, says which keys it has, and a press comes through
        let t = go("good", "on 1\nno 2\n1\n", Then::Waits);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(20)),
            Ok(1),
            "reason: press_lost"
        );
        assert_eq!(
            state(),
            ("on", [Some(true), Some(false), None]),
            "reason: keys_not_said"
        );
        let pid = lock(&RUN).child.as_ref().map(|k| lock(k).child.id());
        assert!(pid.is_some_and(alive), "reason: not_held");
        stop();
        // looked at before the join: a child that goes on keeps its thread for ever
        assert!(!pid.is_some_and(alive), "reason: outlives_stop");
        t.join().unwrap();
        assert_eq!(state(), ("off", [None; 3]), "reason: still_on");
        // no such keys on this system: said so, not tried again
        go("none", "", Then::Exits(3)).join().unwrap();
        assert_eq!(
            (state().0, starts("none")),
            ("not_here", 1),
            "reason: not_here_unsaid"
        );
        // an unknown line: ended at once, not started again, no press of it counts
        go("odd", "rm 1\n2\n", Then::Waits).join().unwrap();
        assert_eq!(
            (state().0, starts("odd")),
            ("stopped", 1),
            "reason: odd_kept"
        );
        assert!(rx.try_recv().is_err(), "reason: odd_press_heard");
        // it ends by itself each time: three starts in all
        go("ends", "", Then::Exits(0)).join().unwrap();
        assert_eq!(
            (state().0, starts("ends")),
            ("stopped", 3),
            "reason: started_for_ever"
        );
        stop();
    }

    #[test]
    fn presses_too_fast_end_it() {
        let many = format!("v aibd 1\n{}", "2\n".repeat(50));
        assert_eq!(hear(&many, 500).1, Ok(()), "reason: own_pace_ended");
        let (got, r) = hear(&many, 100);
        assert_eq!(r, Err("stopped"), "reason: fast_presses_kept");
        assert_eq!(got.len(), FAST, "reason: fast_presses_kept"); // the version and three presses
    }
}
