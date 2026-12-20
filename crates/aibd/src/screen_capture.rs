//! `screen_capture` (5b560 12-08: the page's 📸 took the whole screen first; the person wants the
//! system crosshair first, like Cmd+Shift+4). The built-in page in this pairing asks; on macOS
//! aibd starts `aib-capture select` answering for itself, which runs the system's
//! `screencapture -i -x -t png` ([`aib_sys::capture`], SC1, SC3), the person
//! picks a part of the screen, and the picture is kept like a `media_put` one (`md_<16 hex>.png`
//! in aibd's `media` folder).
//!
//! - 201 `{media_id, mime, bytes, width, height, data_base64}`: kept; the page opens it in its
//!   annotation window without a second act.
//! - 200 `{result: "capture_cancelled", after: "esc" | "limit"}`: Esc (no file) or no pick in
//!   [`LIMIT`] (the program is killed). Not an error.
//! - 403 `screen_permission_needed`: macOS Screen Recording is not allowed for `aib-capture`; the
//!   person allows it in System Settings. Read each press in a fresh `aib-capture preflight`
//!   ([`capture_fresh`]: a fresh process, since a process keeps the answer it had when it started,
//!   5b560 12-09).
//! - 403 `aibd_has_screen_permission` (afb95 DESIGN-screen-perm-seat-inherit-fix r0, 5b560 VERIFY
//!   12-09: with aibd ticked, every seat under it could read the screen): aibd itself is ticked;
//!   no picture until the person removes aibd's line. Read in a fresh aibd ([`fresh_here`]), and
//!   aibd's own read when that cannot answer; also said once at start ([`warn_if_ticked`]).
//! - 503 `capture_unavailable`: `aib-capture` cannot be started answering for itself (no disclaim
//!   call, it refused, the program is missing, or its read did not answer): nothing is started,
//!   never `aib-capture` the plain way.
//! - 501 `not_supported`: not macOS. The version's act list leaves `screen_capture` out there
//!   ([`listed_here`]), so the page keeps getDisplayMedia.
//! - 409 `capture_busy`: one crosshair at a time. 429 `capture_rate`: at most [`PER_MINUTE`]
//!   started in any 60 s (Esc and the limit count; a refusal before the start does not).
//!
//! The temporary file is in aibd's own 0700 `capture.noindex` folder ([`TMP_DIR`], one fixed name), never /tmp or `media`.
//!
//! [`PERMISSION_OPEN`] (5b560 12-09, the owner: 「按一下就自動跳出 Mac 設定」): the page's
//! 「打開螢幕錄製設定」 button, built-in page in this pairing only, macOS only. Pressed, aibd starts
//! `aib-capture ask` (the system's own window, and `aib-capture` lands in the Screen Recording
//! list; aibd never asks itself) and opens the Screen Recording pane by its fixed address
//! ([`aib_sys::capture::open_pane`]); the person ticks `aib-capture` there. Nothing else calls
//! it: taking a picture without the permission is still only `screen_permission_needed`.
//! - 200 `{result: "settings_opened", allowed}`: the pane opened; `allowed: true` = `aib-capture`
//!   was already allowed (5b560 12-09, aeb5c #990: the pane opens then too, so the person can
//!   untick it there).
//! - 501 `not_supported`; 409 `capture_busy` / 429 `capture_rate` (its own gate); 500 `open_failed`.
//! - [`DENY_ENV`] set: answered `allowed: false` without asking the system (test machines).
//!
//! Not verified without a person (unverified_interactive): the crosshair, Esc and its exit
//! code; the tests here use a fake for the program.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::guard::request_id;

/// The act.
pub const KIND: &str = "screen_capture";
/// The act behind the page's 「打開螢幕錄製設定」.
pub const PERMISSION_OPEN: &str = "screen_permission_open";
/// Crosshairs started in any [`WINDOW`].
pub const PER_MINUTE: usize = 6;
pub const WINDOW: Duration = Duration::from_secs(60);
/// How long the crosshair waits for the person before it is killed.
pub const LIMIT: Duration = Duration::from_secs(120);
/// `AIBD_TEST_SCREEN_DENY=1` only: answer as if the permission were not given. It can only
/// make aibd refuse (so a test machine with the permission never shows a crosshair).
pub const DENY_ENV: &str = "AIBD_TEST_SCREEN_DENY";
/// aibd's own folder for the program's file (under the data folder; never `media`).
pub const TMP_DIR: &str = aib_sys::capture::CAPTURE_DIR;

/// The folder aibd hands `aib-capture select`: [`TMP_DIR`] in the data folder, as it is (not
/// [`crate::folders::folder`]: aib-capture takes one fixed name, afb95 CHECK-h-onmachine N1).
pub fn capture_tmp(data: &Path) -> std::path::PathBuf {
    data.join(TMP_DIR)
}

/// Whether this aibd lists [`KIND`] in its version's acts: macOS only.
pub fn listed_here() -> bool {
    cfg!(target_os = "macos")
}

/// The deny switch, read from `get` (the process environment in aibd).
pub fn denied_by_test(get: impl Fn(&str) -> Option<String>) -> bool {
    get(DENY_ENV).as_deref() == Some("1")
}

/// What one crosshair gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Png(Vec<u8>),
    /// Esc: no file, or an empty one.
    Cancelled,
    /// No pick within [`LIMIT`]; the program was killed.
    TimedOut,
    PermissionNeeded,
    NotSupported,
    /// `aib-capture` could not be started answering for itself.
    Unavailable,
    Failed,
}

/// One at a time, at most [`PER_MINUTE`] a minute.
#[derive(Debug)]
pub struct Gate {
    started: Mutex<VecDeque<Instant>>,
    busy: AtomicBool,
}

/// Held while a crosshair is up; dropping it lets the next one in.
#[derive(Debug)]
pub struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Gate {
    pub const fn new() -> Self {
        Self {
            started: Mutex::new(VecDeque::new()),
            busy: AtomicBool::new(false),
        }
    }

    /// Let one crosshair start at `now`, or say why not: `capture_busy` (one is up) or
    /// `capture_rate` ([`PER_MINUTE`] started in the last [`WINDOW`]). A refusal is not counted.
    pub fn admit(&self, now: Instant) -> Result<Busy<'_>, &'static str> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("capture_busy");
        }
        let busy = Busy(&self.busy);
        let mut started = self.started.lock().unwrap_or_else(|e| e.into_inner());
        while started
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= WINDOW)
        {
            started.pop_front();
        }
        if started.len() >= PER_MINUTE {
            return Err("capture_rate");
        }
        started.push_back(now);
        Ok(busy)
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

static GATE: Gate = Gate::new();

/// How long the pane's `/usr/bin/open` may take before it is killed (18992 REVIEW r7 N2).
pub const OPEN_LIMIT: Duration = Duration::from_secs(10);

/// The pane's `/usr/bin/open`, re-checked on [`crate::timers::SCREEN_SETTINGS_OPEN_WAIT`] until
/// it exits, killed at `limit` (dropping it kills and reaps). `Ok(false)`: the pane was opened
/// (`false` = not already allowed, as the act answers).
pub(crate) fn wait_open(mut c: aib_sys::capture::OpenChild, limit: Duration) -> Result<bool, ()> {
    let op = crate::timers::SCREEN_SETTINGS_OPEN_WAIT.begin(Some(Instant::now() + limit));
    loop {
        match c.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(false),
            Ok(Some(_)) | Err(_) => return Err(()),
            Ok(None) => {}
        }
        if !op.tick() {
            return Err(());
        }
    }
}
/// How long the fresh aibd that reads the permission may take before it is killed.
pub const PREFLIGHT_LIMIT: Duration = Duration::from_secs(5);

/// The permission as a fresh aibd read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fresh {
    Yes,
    No,
    /// It did not start, ended another way, or was killed at its limit.
    Unknown,
}

/// A fresh read (the fresh aibd, [`aib_sys::capture::start_preflight`], or `aib-capture
/// preflight` / `ask`) re-checked on [`crate::timers::SCREEN_PREFLIGHT_WAIT`] until it exits,
/// killed at `limit`.
pub fn wait_preflight(
    c: Result<aib_sys::capture::OpenChild, aib_sys::capture::CaptureError>,
    limit: Duration,
) -> Fresh {
    let Ok(mut c) = c else {
        return Fresh::Unknown;
    };
    let op = crate::timers::SCREEN_PREFLIGHT_WAIT.begin(Some(Instant::now() + limit));
    loop {
        match c.try_wait() {
            Ok(Some(st)) => {
                let code = st.code();
                return if code == Some(i32::from(aib_sys::capture::PREFLIGHT_YES)) {
                    Fresh::Yes
                } else if code == Some(i32::from(aib_sys::capture::PREFLIGHT_NO)) {
                    Fresh::No
                } else {
                    Fresh::Unknown
                };
            }
            Err(_) => return Fresh::Unknown,
            Ok(None) => {}
        }
        if !op.tick() {
            return Fresh::Unknown;
        }
    }
}

/// Whether `aib-capture ask` could not be had (9ad07 #991 M1): it is not here or not started
/// disclaimed, or it refused this aibd ([`aib_sys::capture::EXIT_NOT_AIBD`]) — then the system
/// list never shows it and there is nothing to tick. Waited on like [`wait_preflight`].
pub fn asked_unavailable(
    c: Result<aib_sys::capture::OpenChild, aib_sys::capture::CaptureError>,
    limit: Duration,
) -> bool {
    let mut c = match c {
        Ok(c) => c,
        Err(aib_sys::capture::CaptureError::Unavailable) => return true,
        Err(_) => return false,
    };
    let op = crate::timers::SCREEN_PREFLIGHT_WAIT.begin(Some(Instant::now() + limit));
    loop {
        match c.try_wait() {
            Ok(Some(st)) => return st.code() == Some(i32::from(aib_sys::capture::EXIT_NOT_AIBD)),
            Err(_) => return false,
            Ok(None) => {}
        }
        if !op.tick() {
            return false;
        }
    }
}

/// aibd's own permission read by a fresh aibd (this program, [`aib_sys::capture::PREFLIGHT_ARG`],
/// started the plain way so it answers for aibd).
pub fn fresh_here() -> Fresh {
    match std::env::current_exe() {
        Ok(exe) => wait_preflight(aib_sys::capture::start_preflight(&exe), PREFLIGHT_LIMIT),
        Err(_) => Fresh::Unknown,
    }
}

/// `aib-capture` next to this aibd: a plain file (not a link), or `None`.
fn capture_exe() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(aib_sys::capture::CAPTURE_EXE);
    std::fs::symlink_metadata(&p)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|_| p)
}

/// `aib-capture <mode>` started answering for itself ([`aib_sys::capture::start_capture`]).
fn capture_start(
    mode: &str,
) -> Result<aib_sys::capture::OpenChild, aib_sys::capture::CaptureError> {
    let exe = capture_exe().ok_or(aib_sys::capture::CaptureError::Unavailable)?;
    aib_sys::capture::start_capture(&exe, &[std::ffi::OsStr::new(mode)])
}

/// `aib-capture`'s permission, read fresh.
pub fn capture_fresh() -> Fresh {
    wait_preflight(
        capture_start(aib_sys::capture::MODE_PREFLIGHT),
        PREFLIGHT_LIMIT,
    )
}

/// Whether a 📸 may start (afb95 H): aibd itself must be read as not ticked (`aibd`, its fresh
/// read; unread ⇒ refused, never aibd's own read from start: afb95 REVIEW 59d307cbc1 M1), then
/// `aib-capture` must be (`capture`, asked only when aibd is not).
pub fn may_shoot(aibd: Fresh, capture: impl FnOnce() -> Fresh) -> Result<(), &'static str> {
    match aibd {
        Fresh::No => {}
        Fresh::Yes => return Err("aibd_has_screen_permission"),
        Fresh::Unknown => return Err("capture_unavailable"), // aibd itself unread
    }
    match capture() {
        Fresh::Yes => Ok(()),
        Fresh::No => Err("screen_permission_needed"),
        Fresh::Unknown => Err("capture_unavailable"),
    }
}

/// At start (macOS): aibd's own read (only said, never decides a 📸); ticked ⇒ one FINDING line (afb95 H: every seat under aibd
/// would borrow it; 📸 is refused until the person removes aibd's line).
pub fn warn_if_ticked(own: impl FnOnce() -> bool) -> bool {
    let ticked = listed_here() && own();
    if ticked {
        tracing::warn!(
            target: "aibd::screen_capture",
            "FINDING aibd_has_screen_permission: aibd is ticked in System Settings → Screen Recording; every seat under aibd can read the screen. 📸 is refused until aibd's line is removed (aib-capture takes the pictures)"
        );
    }
    ticked
}

/// Its own gate for [`PERMISSION_OPEN`]: one at a time, at most [`PER_MINUTE`] a minute.
static OPEN_GATE: Gate = Gate::new();

/// One press of 「打開螢幕錄製設定」, after the page check: the platform, the gate, then `ask`
/// (the system; a fake in tests). `Ok(true)`: already allowed.
pub fn open_settings(
    gate: &Gate,
    on_mac: bool,
    ask: impl FnOnce() -> Result<bool, ()>,
) -> Result<bool, &'static str> {
    if !on_mac {
        return Err("not_supported");
    }
    let held = gate.admit(Instant::now())?;
    let got = ask();
    drop(held);
    got.map_err(|()| "open_failed")
}

/// [`PERMISSION_OPEN`] (the caller has checked it is the built-in page in this pairing).
pub async fn permission_open_act(_st: AppState, body: Value) -> Response {
    let only = body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| k.as_str() == "type"));
    if !only {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type}",
        );
    }
    let here = listed_here();
    let got = tokio::task::spawn_blocking(move || {
        let test = denied_by_test(|k| std::env::var(k).ok());
        let mut gone = false;
        let r = open_settings(&OPEN_GATE, here, || {
            if test {
                return Ok(false);
            }
            // already ticked? (a process keeps its first answer: read in a fresh aib-capture)
            let allowed = capture_fresh() == Fresh::Yes;
            // aib-capture asks the system (its window; aib-capture lands in the list, never
            // aibd); whatever it answers, the pane opens — unless there is no aib-capture for
            // this aibd to ask with (9ad07 #991 M1): then no pane, capture_unavailable
            if !allowed
                && asked_unavailable(capture_start(aib_sys::capture::MODE_ASK), PREFLIGHT_LIMIT)
            {
                gone = true;
                return Err(());
            }
            // 5b560 12-09 (aeb5c #990, A): the pane opens when already allowed too, so the person
            // can also untick it there; opening a fixed address gives nothing
            aib_sys::capture::open_pane()
                .map_err(|_| ())
                .and_then(|c| wait_open(c, OPEN_LIMIT))
                .map(|_| allowed)
        });
        if gone {
            Err("capture_unavailable")
        } else {
            r
        }
    })
    .await
    .unwrap_or(Err("internal"));
    match got {
        Ok(allowed) => (
            StatusCode::OK,
            Json(json!({"result": "settings_opened", "allowed": allowed})),
        )
            .into_response(),
        Err("not_supported") => refuse(
            StatusCode::NOT_IMPLEMENTED,
            "not_supported",
            "the Screen Recording setting is macOS only here",
        ),
        Err("capture_busy") => refuse(StatusCode::CONFLICT, "capture_busy", "one at a time"),
        Err("capture_rate") => refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "capture_rate",
            "at most 6 a minute",
        ),
        Err("capture_unavailable") => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "capture_unavailable",
            "aib-capture is missing or was not built for this AIB",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "open_failed",
            "System Settings did not open",
        ),
    }
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// The crosshair on macOS: start it, re-check it on [`crate::timers::SCREEN_CAPTURE_WAIT`]
/// until it exits, kill it at [`LIMIT`] (dropping the started capture kills and removes).
#[cfg(target_os = "macos")]
pub fn shoot(tmp: &Path) -> Outcome {
    use aib_sys::capture::{start_select, CaptureError, Taken};
    let Some(exe) = capture_exe() else {
        return Outcome::Unavailable;
    };
    let mut s = match start_select(&exe, tmp) {
        Ok(s) => s,
        Err(CaptureError::PermissionNeeded) => return Outcome::PermissionNeeded,
        Err(CaptureError::Unsupported) => return Outcome::NotSupported,
        Err(CaptureError::Unavailable) => return Outcome::Unavailable,
        Err(e @ (CaptureError::NotOurs(_) | CaptureError::Failed(_))) => {
            return failed("start", None, &e)
        }
    };
    let op = crate::timers::SCREEN_CAPTURE_WAIT.begin(Some(Instant::now() + LIMIT));
    let status = loop {
        match s.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {}
            Err(e) => return failed("wait", None, &e),
        }
        if !op.tick() {
            // one last look: a pick that ended right at the limit is kept
            match s.try_wait() {
                Ok(Some(st)) => break st,
                _ => return Outcome::TimedOut,
            }
        }
    };
    // 9ad07 #991 M1: aib-capture refusing this aibd is unavailable, never Esc
    match s.finish(status.code()) {
        Ok(Taken::Png(b)) => Outcome::Png(b),
        Ok(Taken::Cancelled) => Outcome::Cancelled,
        Err(CaptureError::Unavailable) => Outcome::Unavailable,
        Err(e) => failed("finish", status.code(), &e),
    }
}

/// 5b560 12-09 r9 (a 500 with nothing in the log): every failed 📸 says one WARN line, the step,
/// aib-capture's exit code and the error's words (no path, no picture).
#[cfg(target_os = "macos")]
fn failed(step: &'static str, code: Option<i32>, why: &dyn std::fmt::Display) -> Outcome {
    tracing::warn!(
        target: "aibd::screen_capture",
        step,
        exit_code = ?code,
        "capture_failed: {why}"
    );
    Outcome::Failed
}

/// No crosshair here (the page uses getDisplayMedia).
#[cfg(not(target_os = "macos"))]
pub fn shoot(_tmp: &Path) -> Outcome {
    Outcome::NotSupported
}

/// One press, after the page check: the platform, the permission ([`may_shoot`]'s answer), the
/// gate, then `run` (the crosshair; a fake in tests) and the picture kept in `media`.
pub fn press(
    gate: &Gate,
    here: bool,
    allowed: Result<(), &'static str>,
    media: &Path,
    run: impl FnOnce() -> Outcome,
) -> Result<Kept, &'static str> {
    if !here {
        return Err("not_supported");
    }
    allowed?; // not allowed: no crosshair
    let busy = gate.admit(Instant::now())?;
    let got = run();
    drop(busy);
    match got {
        Outcome::Png(b) => {
            let (w, h) = aib_sys::capture::png_size(&b).ok_or("internal")?;
            let (id, mime) = crate::media::put(media, &b, Some("image/png"))?;
            // the person's own picture: design_put takes it (afb95 DESIGN-artifact-post r2 N1)
            crate::media::mark_page(&id);
            Ok(Kept::Picture {
                id,
                mime,
                width: w,
                height: h,
                png: b,
            })
        }
        Outcome::Cancelled => Ok(Kept::Cancelled("esc")),
        Outcome::TimedOut => Ok(Kept::Cancelled("limit")),
        Outcome::PermissionNeeded => Err("screen_permission_needed"),
        Outcome::NotSupported => Err("not_supported"),
        Outcome::Unavailable => Err("capture_unavailable"),
        Outcome::Failed => Err("capture_failed"),
    }
}

/// What a press kept.
#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    Picture {
        id: String,
        mime: &'static str,
        width: u32,
        height: u32,
        png: Vec<u8>,
    },
    /// `esc` or `limit`.
    Cancelled(&'static str),
}

/// `screen_capture` (the caller has checked it is the built-in page in this pairing).
pub async fn act(st: AppState, body: Value) -> Response {
    let only = body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| k == "type"));
    if !only {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type}",
        );
    }
    let data = crate::registry::data_of(&st);
    let media = crate::media::media_dir(&data);
    let tmp = capture_tmp(&data);
    let here = listed_here();
    let got = tokio::task::spawn_blocking(move || {
        let allowed = if !here || denied_by_test(|k| std::env::var(k).ok()) {
            Err("screen_permission_needed")
        } else {
            may_shoot(fresh_here(), capture_fresh)
        };
        press(&GATE, here, allowed, &media, || shoot(&tmp))
    })
    .await
    .unwrap_or(Err("internal"));
    match got {
        Ok(Kept::Picture {
            id,
            mime,
            width,
            height,
            png,
        }) => (
            StatusCode::CREATED,
            Json(json!({
                "media_id": id,
                "mime": mime,
                "bytes": png.len(),
                "width": width,
                "height": height,
                "data_base64": base64::engine::general_purpose::STANDARD.encode(&png),
            })),
        )
            .into_response(),
        Ok(Kept::Cancelled(after)) => (
            StatusCode::OK,
            Json(json!({"result": "capture_cancelled", "after": after})),
        )
            .into_response(),
        Err("not_supported") => refuse(
            StatusCode::NOT_IMPLEMENTED,
            "not_supported",
            "the crosshair capture is macOS only here",
        ),
        Err("screen_permission_needed") => refuse(
            StatusCode::FORBIDDEN,
            "screen_permission_needed",
            "allow aib-capture in System Settings → Privacy & Security → Screen Recording, then press again",
        ),
        Err("aibd_has_screen_permission") => refuse(
            StatusCode::FORBIDDEN,
            "aibd_has_screen_permission",
            "aibd itself is allowed in System Settings → Privacy & Security → Screen Recording, so every seat could read the screen: remove aibd's line there (the − button); pictures are taken by aib-capture",
        ),
        Err("capture_unavailable") => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "capture_unavailable",
            "aib-capture cannot be started on its own on this Mac",
        ),
        Err("capture_busy") => refuse(
            StatusCode::CONFLICT,
            "capture_busy",
            "one capture at a time",
        ),
        Err("capture_rate") => refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "capture_rate",
            "at most 6 captures a minute",
        ),
        Err("too_large") => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "a picture is at most 12 MB",
        ),
        Err(other) => {
            // shoot said its own; the rest (keeping the picture, a lost task) is said here
            if other != "capture_failed" {
                tracing::warn!(target: "aibd::screen_capture", code = other, "capture_failed");
            }
            refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "capture_failed",
                "the picture was not taken",
            )
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = aib_sys::capture::PNG_MAGIC.to_vec();
        b.extend_from_slice(&[0, 0, 0, 13]);
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b
    }

    fn media() -> std::path::PathBuf {
        let id = crate::sessions::new_id("t_").unwrap();
        let d = std::env::temp_dir().join(format!("aibd-scap-{id}"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_picked_part_is_kept_as_a_png_under_aibds_name() {
        let m = media();
        let g = Gate::new();
        let got = press(&g, true, Ok(()), &m, || Outcome::Png(png(30, 20))).unwrap();
        let Kept::Picture {
            id,
            mime,
            width,
            height,
            png: b,
        } = got
        else {
            panic!("reason: not_kept {got:?}");
        };
        assert_eq!((mime, width, height), ("image/png", 30, 20));
        assert!(
            id.starts_with("md_") && id.len() == 19,
            "reason: not_aibds_name {id}"
        );
        assert_eq!(
            std::fs::read(m.join(format!("{id}.png"))).unwrap(),
            b,
            "reason: not_in_media"
        );
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn esc_or_the_limit_is_cancelled_not_an_error_and_keeps_nothing() {
        let m = media();
        let g = Gate::new();
        assert_eq!(
            press(&g, true, Ok(()), &m, || Outcome::Cancelled),
            Ok(Kept::Cancelled("esc"))
        );
        assert_eq!(
            press(&g, true, Ok(()), &m, || Outcome::TimedOut),
            Ok(Kept::Cancelled("limit"))
        );
        assert_eq!(
            press(&g, true, Ok(()), &m, || Outcome::Failed),
            Err("capture_failed")
        );
        assert_eq!(std::fs::read_dir(&m).unwrap().count(), 0, "reason: kept");
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn no_permission_or_not_macos_never_starts_the_crosshair() {
        let m = media();
        let g = Gate::new();
        let mut ran = 0;
        assert_eq!(
            press(&g, true, Err("screen_permission_needed"), &m, || {
                ran += 1;
                Outcome::Cancelled
            }),
            Err("screen_permission_needed")
        );
        assert_eq!(
            press(&g, false, Ok(()), &m, || {
                ran += 1;
                Outcome::Cancelled
            }),
            Err("not_supported")
        );
        assert_eq!(ran, 0, "reason: crosshair_started");
        // the program itself may still say so
        assert_eq!(
            press(&g, true, Ok(()), &m, || Outcome::PermissionNeeded),
            Err("screen_permission_needed")
        );
        // a refusal before the start is not counted: six more still start
        for _ in 0..5 {
            assert_eq!(
                press(&g, true, Ok(()), &m, || Outcome::Cancelled),
                Ok(Kept::Cancelled("esc"))
            );
        }
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn six_a_minute_then_capture_rate_and_a_minute_later_again() {
        let g = Gate::new();
        let t0 = Instant::now();
        for k in 0..PER_MINUTE {
            let b = g.admit(t0 + Duration::from_secs(u64::try_from(k).unwrap()));
            assert!(b.is_ok(), "reason: refused_early {k}");
        }
        assert_eq!(
            g.admit(t0 + Duration::from_secs(59)).err(),
            Some("capture_rate")
        );
        // the refused one was not counted: at 60 s the first has left the window
        assert!(g.admit(t0 + WINDOW).is_ok(), "reason: window_not_moved");
        assert_eq!(
            g.admit(t0 + WINDOW).err(),
            Some("capture_rate"),
            "reason: seven_in_a_window"
        );
    }

    #[test]
    fn one_crosshair_at_a_time() {
        let g = Gate::new();
        let t0 = Instant::now();
        let first = g.admit(t0).unwrap();
        assert_eq!(g.admit(t0).err(), Some("capture_busy"));
        drop(first);
        assert!(g.admit(t0).is_ok(), "reason: not_let_in_after");
        // a busy refusal is not counted: four more fit the minute (2 started so far)
        for _ in 0..4 {
            assert!(g.admit(t0).is_ok(), "reason: busy_counted");
        }
        assert_eq!(g.admit(t0).err(), Some("capture_rate"));
    }

    #[test]
    fn a_press_holds_the_gate_while_the_crosshair_is_up() {
        let m = media();
        let g = Gate::new();
        let inner = press(&g, true, Ok(()), &m, || {
            match g.admit(Instant::now()) {
                Err(c) => assert_eq!(c, "capture_busy"),
                Ok(_) => panic!("reason: second_crosshair"),
            }
            Outcome::Cancelled
        });
        assert_eq!(inner, Ok(Kept::Cancelled("esc")));
        assert!(g.admit(Instant::now()).is_ok(), "reason: gate_not_released");
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn only_deny_equals_one_refuses() {
        assert!(denied_by_test(|k| (k == DENY_ENV).then(|| "1".to_owned())));
        assert!(!denied_by_test(|k| (k == DENY_ENV).then(|| "0".to_owned())));
        assert!(!denied_by_test(|_| None));
        assert!(!denied_by_test(
            |k| (k == "AIBD_TEST_SCREEN_DENYX").then(|| "1".to_owned())
        ));
    }

    #[test]
    fn the_settings_open_only_on_a_press_on_macos_and_through_its_gate() {
        let g = Gate::new();
        let mut asked = 0;
        let r = open_settings(&g, false, || {
            asked += 1;
            Ok(false)
        });
        assert_eq!(r, Err("not_supported"));
        assert_eq!(asked, 0, "reason: asked_off_macos");
        let r = open_settings(&g, true, || {
            asked += 1;
            Ok(false)
        });
        assert_eq!(r, Ok(false), "reason: not_opened");
        let r = open_settings(&g, true, || {
            asked += 1;
            Ok(true)
        });
        assert_eq!(r, Ok(true), "reason: already_allowed_lost");
        assert_eq!(
            open_settings(&g, true, || Err(())),
            Err("open_failed"),
            "reason: open_failed_hidden"
        );
        assert_eq!(asked, 2);
        for _ in 0..3 {
            let _ = open_settings(&g, true, || Ok(false));
        }
        let r = open_settings(&g, true, || {
            asked += 1;
            Ok(false)
        });
        assert_eq!(r, Err("capture_rate"), "reason: no_rate");
        assert_eq!(asked, 2, "reason: asked_past_the_rate");
    }

    /// 9ad07 #991 M1: no aib-capture, or one that refuses this aibd (exit 5), is unavailable;
    /// any other answer of `ask` is not (the pane opens as before).
    #[cfg(unix)]
    #[test]
    fn an_aib_capture_that_refuses_this_aibd_is_unavailable() {
        use aib_sys::capture::{CaptureError, OpenChild};
        let lim = Duration::from_secs(10);
        assert!(
            asked_unavailable(Err(CaptureError::Unavailable), lim),
            "reason: missing_not_unavailable"
        );
        assert!(
            !asked_unavailable(Err(CaptureError::Failed("x".into())), lim),
            "reason: failed_as_unavailable"
        );
        let ends = |code: &str| {
            let c = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("exit {code}")])
                .spawn()
                .map(OpenChild::new)
                .map_err(|e| CaptureError::Failed(e.to_string()));
            asked_unavailable(c, lim)
        };
        assert!(ends("5"), "reason: not_aibd_not_unavailable");
        assert!(!ends("3"), "reason: not_allowed_as_unavailable");
        assert!(!ends("0"), "reason: allowed_as_unavailable");
        // the 📸 reads the same end as unavailable (aib-sys select_end), never as Esc
        let me = include_str!("screen_capture.rs");
        let at = me.find("pub fn shoot(").unwrap();
        let shoot = &me[at..at + me[at..].find("\n}\n").unwrap()];
        assert!(
            shoot.contains(&["match s.finish(", "status.code()) {"].concat())
                && shoot.contains(
                    &[
                        "        Err(CaptureError::Unavailable) =>",
                        " Outcome::Unavailable,"
                    ]
                    .concat()
                ),
            "reason: shot_refusal_as_esc"
        );
        // the settings press: no aib-capture for this aibd ⇒ capture_unavailable, no pane
        let at = me.find("pub async fn permission_open_act(").unwrap();
        let open = &me[at..at + me[at..].find("\n}\n").unwrap()];
        assert!(
            open.contains(
                &[
                    "&& asked_unavailable(capture_start(aib_sys::capture::",
                    "MODE_ASK), PREFLIGHT_LIMIT)"
                ]
                .concat()
            ) && open.contains(
                &[
                    "        if gone",
                    " {\n            Err(\"capture_unavailable\")"
                ]
                .concat()
            ),
            "reason: open_without_capture"
        );
    }

    fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The system is asked only by the 「打開螢幕錄製設定」 act: one call in aibd, inside
    /// `permission_open_act` (never on a picture, never on its own).
    /// 18992 REVIEW r7 N2: an opener that never ends is killed at the limit and reaped, so the
    /// press's gate is not held; one that ends says opened or failed.
    #[cfg(unix)]
    #[test]
    fn a_stuck_opener_is_killed_at_its_limit_and_the_press_ends() {
        use aib_sys::capture::OpenChild;
        use std::process::Command;
        let started =
            |p: &str, a: &[&str]| OpenChild::new(Command::new(p).args(a).spawn().unwrap());
        assert_eq!(
            wait_open(started("/usr/bin/true", &[]), OPEN_LIMIT),
            Ok(false),
            "reason: opened_not_said"
        );
        assert_eq!(
            wait_open(started("/usr/bin/false", &[]), OPEN_LIMIT),
            Err(()),
            "reason: failed_said_opened"
        );
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id().to_string();
        let t0 = Instant::now();
        assert_eq!(
            wait_open(OpenChild::new(child), Duration::from_millis(300)),
            Err(()),
            "reason: stuck_opener_waited"
        );
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "reason: limit_not_kept"
        );
        // killed and reaped: the pid names no process any more
        let alive = Command::new("/bin/kill")
            .args(["-0", &pid])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "reason: stuck_opener_left_running");
    }

    /// The fresh aibd's exit code: 0 allowed, 3 not, anything else (or killed at its limit,
    /// or not started) unknown; it is started with the one hidden argument and nothing else.
    #[cfg(unix)]
    #[test]
    fn the_fresh_reads_exit_code_is_read_and_a_stuck_one_is_killed() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!(
            "aibd-preflight-{}-{}",
            std::process::id(),
            aib_sys::capture::fresh_name()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p
        };
        let read = |p: &Path| wait_preflight(aib_sys::capture::start_preflight(p), PREFLIGHT_LIMIT);
        // the argument and an empty environment, or it says something else
        let yes = script(
            "yes",
            "[ \"$*\" = screen-preflight ] && [ -z \"$HOME\" ] && exit 0; exit 9",
        );
        assert_eq!(read(&yes), Fresh::Yes, "reason: yes_not_read");
        let no = script("no", "[ \"$*\" = screen-preflight ] && exit 3; exit 9");
        assert_eq!(read(&no), Fresh::No, "reason: no_not_read");
        let other = script("other", "exit 1");
        assert_eq!(
            read(&other),
            Fresh::Unknown,
            "reason: other_code_taken_as_an_answer"
        );
        assert_eq!(
            read(&dir.join("missing")),
            Fresh::Unknown,
            "reason: not_started_taken_as_an_answer"
        );
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id().to_string();
        let t0 = Instant::now();
        assert_eq!(
            wait_preflight(
                Ok(aib_sys::capture::OpenChild::new(child)),
                Duration::from_millis(300)
            ),
            Fresh::Unknown,
            "reason: stuck_read_taken_as_an_answer"
        );
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "reason: limit_not_kept"
        );
        let alive = Command::new("/bin/kill")
            .args(["-0", &pid])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "reason: stuck_read_left_running");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Both presses read the permission in a fresh aibd (aibd's own read is older than the
    /// person's tick).
    #[test]
    fn both_presses_read_the_permission_in_a_fresh_aibd() {
        let me = include_str!("screen_capture.rs");
        let body = |name: &str| {
            let at = me.find(name).unwrap();
            let rest = &me[at + 1..];
            let end = ["\npub ", "\n#[cfg(test)]"]
                .iter()
                .filter_map(|m| rest.find(m))
                .min()
                .unwrap();
            &me[at..at + 1 + end]
        };
        let shot = body("pub async fn act(");
        assert!(
            shot.contains("may_shoot(fresh_here(), capture_fresh)"),
            "reason: shot_reads_its_own_permission"
        );
        let open = body("pub async fn permission_open_act(");
        assert!(
            open.contains("let allowed = capture_fresh() == Fresh::Yes;"),
            "reason: open_reads_its_own_permission"
        );
    }

    #[test]
    fn only_the_settings_press_asks_the_system() {
        let name = ["capture_start(aib_sys::capture::", "MODE_ASK)"].concat();
        let mut files = Vec::new();
        rs_files(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut hits = Vec::new();
        for f in &files {
            let n = std::fs::read_to_string(f)
                .unwrap_or_default()
                .matches(&name)
                .count();
            if n > 0 {
                let short = f.file_name().unwrap().to_string_lossy().into_owned();
                hits.push((short, n));
            }
        }
        assert_eq!(
            hits,
            vec![("screen_capture.rs".to_owned(), 1)],
            "reason: asked_elsewhere"
        );
        let me = include_str!("screen_capture.rs");
        let at = me.find(&name).unwrap();
        let open_fn = me.find("pub async fn permission_open_act(").unwrap();
        let next = me[open_fn + 1..]
            .find("\npub ")
            .map_or(me.len(), |i| open_fn + 1 + i);
        assert!(at > open_fn && at < next, "reason: asked_outside_the_press");
    }

    /// afb95 SI4: aibd itself ticked ⇒ no picture, and `aib-capture` is not even started; its own
    /// read from start counts only when the fresh one cannot answer; then `aib-capture` decides.
    #[test]
    fn a_ticked_aibd_refuses_before_aib_capture_is_started() {
        let mut started = 0;
        let capture = |f: Fresh| move || f;
        let mut count = |f: Fresh| {
            started += 1;
            f
        };
        assert_eq!(
            may_shoot(Fresh::Yes, || count(Fresh::Yes)),
            Err("aibd_has_screen_permission"),
            "reason: aibd_ticked_let_through"
        );
        // afb95 REVIEW 59d307cbc1 M1: aibd unread is refused, never its read from start
        assert_eq!(
            may_shoot(Fresh::Unknown, || count(Fresh::Yes)),
            Err("capture_unavailable"),
            "reason: aibd_unread_let_through"
        );
        assert_eq!(started, 0, "reason: capture_started_while_aibd_ticked");
        assert_eq!(
            may_shoot(Fresh::No, capture(Fresh::Yes)),
            Ok(()),
            "reason: aibd_not_ticked_refused"
        );
        assert_eq!(
            may_shoot(Fresh::No, capture(Fresh::No)),
            Err("screen_permission_needed")
        );
        assert_eq!(
            may_shoot(Fresh::No, capture(Fresh::Unknown)),
            Err("capture_unavailable"),
            "reason: unknown_capture_let_through"
        );
        let m = media();
        let g = Gate::new();
        let mut ran = 0;
        for why in ["aibd_has_screen_permission", "capture_unavailable"] {
            assert_eq!(
                press(&g, true, Err(why), &m, || {
                    ran += 1;
                    Outcome::Cancelled
                }),
                Err(why)
            );
        }
        assert_eq!(ran, 0, "reason: crosshair_started");
        assert_eq!(
            press(&g, true, Ok(()), &m, || Outcome::Unavailable),
            Err("capture_unavailable"),
            "reason: unavailable_as_failed"
        );
        let _ = std::fs::remove_dir_all(&m);
    }

    /// afb95 SI3: aibd never takes a picture or asks the system itself: no crosshair program, no
    /// capture or request call, no `aib-capture` entry in its source; only `aib-capture` does.
    #[test]
    fn aibd_never_runs_the_crosshair_or_asks_the_system_itself() {
        let mut files = Vec::new();
        rs_files(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let banned = [
            ["/usr/sbin/", "screencapture"].concat(),
            ["CGRequest", "ScreenCaptureAccess"].concat(),
            ["capture", "_main("].concat(),
            ["select", "_here("].concat(),
            ["request", "_here("].concat(),
        ];
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            for b in &banned {
                assert!(
                    !text.contains(b.as_str()),
                    "reason: capture_in_aibd {} {b}",
                    f.display()
                );
            }
        }
    }

    /// 5b560 12-09 r9 real Mac (500 capture_failed): the folder aibd hands `aib-capture select`
    /// is the one name it takes; an old `capture` folder (5b560's stopgap) changes nothing.
    #[test]
    fn aib_capture_takes_the_folder_aibd_uses() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("capture")).unwrap();
        let tmp = capture_tmp(d.path());
        assert_eq!(
            tmp,
            d.path().join(aib_sys::capture::CAPTURE_DIR),
            "reason: aibd_folder_not_fixed"
        );
        assert!(
            aib_sys::capture::capture_dir_named(&tmp),
            "reason: aibd_folder_refused {}",
            tmp.display()
        );
    }

    /// At start: aibd ticked ⇒ the FINDING is said (macOS only, where the act is listed).
    #[test]
    fn a_ticked_aibd_is_said_at_start() {
        assert_eq!(warn_if_ticked(|| true), listed_here(), "reason: not_said");
        assert!(!warn_if_ticked(|| false), "reason: said_untick");
        assert!(
            include_str!("main.rs").contains(
                "    let _ = aibd::screen_capture::warn_if_ticked(aib_sys::capture::allowed);"
            ),
            "reason: not_said_at_start"
        );
    }
}
