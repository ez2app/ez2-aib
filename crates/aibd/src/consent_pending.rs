//! `GET /api/v1/consent/pending` (9ad07 12-16 C): the requests waiting for the owner's finger,
//! each with its whole sheet, so the owner's page shows the sheet before the finger (the system
//! finger window holds a few lines only; b58db read `consent_run`).
//!
//! - **Who:** the owner's page only: a confirmed pairing, not carried over an update, not a user
//!   folder's page, not a preview. The start-up token, a seat and anything else get 403
//!   `consent_owner_page_only` (an unconfirmed pairing never reaches it: the guard).
//! - **Read only:** the queue's folders are listed and each request and sheet read once
//!   ([`aib_consent::prepare::look`]); nothing is moved, copied, staged, locked or written, and
//!   no request is made. Asking twice gives the same answer.
//! - **What:** `{pending: [...], more}`, oldest first, at most [`PENDING_MAX`]; each `{id,
//!   stage, kind, seat, summary, name, sha256, purpose, hosts, lint, rehearsal, text, why,
//!   too_long, cmd, kind_why}`. A request that is no SIGN sheet (`why: not_sign`) is never shown a
//!   finger window in 2.x (the runner records `not_allowed` / `only_sign_in_2x`): `cmd` says what
//!   it asks (`aib …`, `claude plugin …`, `generic …`) when it classifies, `kind_why` why not
//!   (`argv_shape`, `argv_chars`, `aib_subcommand`, …) when it does not.
//!   `stage` is `queued` (in `inbox/`) or `deciding` (in `running/`, neither a done record nor a
//!   run's state file: the window is open or about to be). `purpose` and `hosts` are what the finger window shows ([`crate::consent_run`]);
//!   `text` is the whole sheet, `null` when it is not UTF-8 (`why: not_utf8`); a request with no
//!   sheet to show says why (`not_sign`, `sign_unreadable`, `unreadable`, …).
//! - The sha256 here is of the bytes read now; the window hashes the bytes it copies when the
//!   request is decided. The sheet's own words may hold anything, a sha too: only the `sha256`
//!   field is aibd's.
//! - **Pushed** (9ad07 12-16, so the page does not ask every few seconds): while the owner's page
//!   holds the event stream open, [`crate::timers::CONSENT_WATCH`] lists the queue's folders
//!   every [`WATCH_EVERY_S`] s (each waiting request read for its sheet's path, the sheet only
//!   looked at) and pushes `consent.pending {id}` for a request that began waiting, moved from
//!   `queued` to `deciding` or whose sheet changed in place (afb95 N2-b: the page reads it
//!   again), and `consent.done {id, how}` for one that stopped. Each notice is pushed only if
//!   the page's pairing is still the owner's then (afb95 N2-a: revoked ⇒ nothing more). Not stored: no other
//!   caller reads them (`GET /api/v1/events` never lists them), as `seat.watch`.
//! - macOS only (the queue's runner is a macOS LaunchAgent); elsewhere the list is empty.

use crate::api::AppState;
use crate::guard::{request_id, Caller};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};

/// Most requests listed at once (each sheet is at most 256 KiB).
pub const PENDING_MAX: usize = 20;

/// Whether `page` is the owner's page here: confirmed, not carried over an update, not a
/// preview, not a user folder's page (`user_page`: what the page credential or the folder says).
pub fn owner_page(page: &crate::pairing::PageAccess, user_page: bool) -> bool {
    page.confirmed && !page.carried && !page.preview && !user_page
}

fn refuse() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"code": "consent_owner_page_only",
            "message": "only the owner's confirmed page reads the requests waiting",
            "request_id": request_id()})),
    )
        .into_response()
}

pub async fn pending(State(_st): State<AppState>, Extension(c): Extension<Caller>) -> Response {
    let Caller::Page(page) = &c else {
        return refuse();
    };
    let user_page = crate::seat_input::held_as_user_page(page).await;
    if !owner_page(page, user_page) {
        return refuse();
    }
    let read = tokio::task::spawn_blocking(here).await;
    match read {
        Ok((list, more)) => Json(json!({"pending": list, "more": more})).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code": "internal", "message": "internal error",
                "request_id": request_id()})),
        )
            .into_response(),
    }
}

/// This home (`HOME`) and its queue (`EZ2_AIB_STATE_ROOT`, else `~/.ez2-aib`), as the runner
/// resolves them ([`crate::consent_run::run_once_here`]).
#[cfg(target_os = "macos")]
fn queue_here() -> Option<(aib_consent::queue::Queue, std::path::PathBuf)> {
    use std::path::PathBuf;
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let root = std::env::var_os("EZ2_AIB_STATE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".ez2-aib"));
    Some((aib_consent::queue::Queue::new(&root), home))
}

/// The requests waiting now, as the page lists them (the ghost-seats box counts a seat's).
#[cfg(target_os = "macos")]
pub(crate) fn waiting_now() -> (Vec<Value>, usize) {
    here()
}

#[cfg(target_os = "macos")]
fn here() -> (Vec<Value>, usize) {
    match queue_here() {
        Some((q, home)) => list(&q, &home),
        None => (Vec::new(), 0),
    }
}

#[cfg(not(target_os = "macos"))]
fn here() -> (Vec<Value>, usize) {
    (Vec::new(), 0)
}

/// One request waiting for the finger: its file's time, name, id, stage and path.
#[cfg(target_os = "macos")]
type Waiting = (i64, String, String, &'static str, std::path::PathBuf);

/// The requests of `q` waiting for the finger, oldest first (by the file's time, then its name):
/// each one in `inbox/` (`queued`), and each one in `running/` with neither a done record nor a
/// run's state file (`deciding`: the window is open or about to be). One listed approved and
/// running (`<id>.state.json`) is not waiting any more. Folders listed only; no file is read.
#[cfg(target_os = "macos")]
fn waiting(q: &aib_consent::queue::Queue) -> Vec<Waiting> {
    use aib_consent::request::id_ok;
    use std::os::unix::fs::MetadataExt;
    let mut found: Vec<Waiting> = Vec::new();
    for (dir, stage) in [(q.inbox(), "queued"), (q.running(), "deciding")] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rid) = name.strip_suffix(".json").filter(|r| id_ok(r)) else {
                continue; // dot files, `<id>.state.json`, `<id>.stop`, bad names
            };
            let p = dir.join(&name);
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if !m.file_type().is_file() {
                continue;
            }
            if stage == "deciding" && (q.done().join(&name).exists() || q.state_path(rid).exists())
            {
                continue; // decided (its record is written) or approved and running
            }
            found.push((m.mtime(), name.clone(), rid.to_owned(), stage, p));
        }
    }
    found.sort();
    found
}

/// The requests of `q` waiting, as [`waiting`], at most [`PENDING_MAX`], and how many more.
#[cfg(target_os = "macos")]
pub fn list(q: &aib_consent::queue::Queue, home: &std::path::Path) -> (Vec<Value>, usize) {
    use aib_consent::request::{read_json, MAX_REQ_BYTES};
    let found = waiting(q);
    let more = found.len().saturating_sub(PENDING_MAX);
    let list = found
        .into_iter()
        .take(PENDING_MAX)
        .map(|(_, _, rid, stage, p)| match read_json(&p, MAX_REQ_BYTES) {
            Some(req) => entry(&rid, stage, &req, home),
            None => json!({"id": rid, "stage": stage, "why": "unreadable"}),
        })
        .collect();
    (list, more)
}

/// One request waiting, as `crate::needs` counts it: no word of its sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// `queued` or `deciding`.
    pub stage: &'static str,
    /// Its file's time (Unix seconds).
    pub at: i64,
    pub seat: Option<String>,
    /// When a queued one is `expired` (its own `t` and [`aib_consent::request::EXPIRE_S`]).
    pub ends: Option<i64>,
}

/// The requests waiting now; `None` off macOS (there is no queue). A queue there that cannot be
/// read is an error, where [`list`] shows an empty one.
#[cfg(target_os = "macos")]
pub fn rows_now() -> std::io::Result<Option<Vec<Row>>> {
    match queue_here() {
        Some((q, _)) => rows_of(&q).map(Some),
        None => Err(std::io::Error::other("no HOME")),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn rows_now() -> std::io::Result<Option<Vec<Row>>> {
    Ok(None)
}

#[cfg(target_os = "macos")]
pub fn rows_of(q: &aib_consent::queue::Queue) -> std::io::Result<Vec<Row>> {
    use aib_consent::request::{read_json, EXPIRE_S, MAX_REQ_BYTES};
    for dir in [q.inbox(), q.running()] {
        let all = match std::fs::read_dir(&dir) {
            Ok(all) => all,
            // never used here yet: no request
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        // `waiting` passes over what it cannot look at: here that is said
        for e in all {
            match std::fs::symlink_metadata(e?.path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    let rows = waiting(q).into_iter().map(|(at, _, id, stage, p)| {
        let req = read_json(&p, MAX_REQ_BYTES);
        let seat = req.as_ref().and_then(|r| r.get("seat")).and_then(seat_of);
        let asked = req.as_ref().and_then(|r| r.get("t")?.as_i64());
        let keeps = i64::try_from(EXPIRE_S).unwrap_or(i64::MAX);
        Row {
            id,
            stage,
            at,
            seat,
            ends: asked.filter(|_| stage == "queued").map(|t| t + keeps),
        }
    });
    Ok(rows.collect())
}

// ------------------------------------------------------------- pushed (9ad07 12-16 C+)

/// A request began waiting for the finger: `{id}`.
pub const EVENT_PENDING: &str = "consent.pending";
/// A request stopped waiting: `{id, how}`; `how` is its done record's `result` (`denied`: the
/// owner cancelled, `expired`, `not_allowed`, `invalid`, `failed`, `ok`, …), `approved` when it
/// was approved and runs now, `gone` when it left with neither.
pub const EVENT_DONE: &str = "consent.done";
/// How often the queue's folders are listed while the owner's page listens.
pub const WATCH_EVERY_S: u64 = 2;
/// How many pushed notices a stream may hold.
const BUFFER: usize = 64;

fn tx() -> &'static tokio::sync::broadcast::Sender<Value> {
    static T: std::sync::OnceLock<tokio::sync::broadcast::Sender<Value>> =
        std::sync::OnceLock::new();
    T.get_or_init(|| tokio::sync::broadcast::channel(BUFFER).0)
}

/// A stream's receiver of pushed notices (`{type, payload}`).
pub fn subscribe() -> tokio::sync::broadcast::Receiver<Value> {
    tx().subscribe()
}

/// A pushed notice as SSE: no `id:` (it is not stored: `GET /api/v1/events` never lists it, so
/// no other caller reads it; a reconnecting page reads the list again).
pub fn sse(n: &Value) -> axum::response::sse::Event {
    axum::response::sse::Event::default().data(n.to_string())
}

/// Whether `c` is pushed these notices: the owner's page only, as [`pending`] reads.
pub async fn pushed_to(c: &Caller) -> bool {
    match c {
        Caller::Page(p) => owner_page(p, crate::seat_input::held_as_user_page(p).await),
        _ => false,
    }
}

/// [`pushed_to`] with the pairing as it is now, asked before each notice (afb95 N2-a): a page
/// whose pairing was revoked, or is no longer a confirmed owner's one, is told nothing more.
pub async fn still_pushed_to(c: &Caller, pairing: Option<&crate::pairing::Pairing>) -> bool {
    let Caller::Page(was) = c else {
        return false;
    };
    let Some(now) = pairing.and_then(|p| p.access_digest(was.digest)) else {
        return false;
    };
    // a preview is told by its token, not by the pairing: kept as it was
    let now = crate::pairing::PageAccess {
        preview: was.preview,
        ..now
    };
    owner_page(&now, crate::seat_input::held_as_user_page(&now).await)
}

/// Each request waiting, by id, with what tells a change of it: its stage, its request file's
/// and its sheet's modified time and size ([`stamp_of`]).
pub type Stamps = std::collections::BTreeMap<String, String>;

/// The notices from one listing to the next: `consent.pending` for each id new in `now` or whose
/// stamp changed (afb95 N2-b: moved from `queued` to `deciding`, or its sheet edited in place:
/// the page reads it again), `consent.done` (`how` from `how`) for each id gone from it; ids in
/// order.
pub fn changes(before: &Stamps, now: &Stamps, how: impl Fn(&str) -> String) -> Vec<Value> {
    let mut v: Vec<Value> = now
        .iter()
        .filter(|(id, s)| before.get(*id) != Some(*s))
        .map(|(id, _)| json!({"type": EVENT_PENDING, "payload": {"id": id}}))
        .collect();
    v.extend(
        before
            .keys()
            .filter(|id| !now.contains_key(*id))
            .map(|id| json!({"type": EVENT_DONE, "payload": {"id": id, "how": how(id)}})),
    );
    v
}

/// A request's stamp: `stage|request file|sheet` (each file `mtime.nsec:size`, empty when it
/// is not there or names no file). The request (at most [`aib_consent::request::MAX_REQ_BYTES`])
/// is read for the sheet's path; the sheet is only looked at, not read.
#[cfg(target_os = "macos")]
fn stamp_of(p: &std::path::Path, stage: &str, home: &std::path::Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let st = |m: std::fs::Metadata| format!("{}.{}:{}", m.mtime(), m.mtime_nsec(), m.len());
    let req = std::fs::symlink_metadata(p).map(st).unwrap_or_default();
    let sheet = aib_consent::request::read_json(p, aib_consent::request::MAX_REQ_BYTES)
        .and_then(|r| r.get("argv")?.get(1)?.as_str().map(str::to_owned))
        .and_then(|a| aib_consent::request::expand_user(&a, home))
        .and_then(|s| std::fs::metadata(s).ok())
        .map(st)
        .unwrap_or_default();
    format!("{stage}|{req}|{sheet}")
}

/// The requests waiting now with their stamps (none off macOS).
fn stamps_here() -> Stamps {
    #[cfg(target_os = "macos")]
    if let Some((q, home)) = queue_here() {
        return waiting(&q)
            .into_iter()
            .map(|(_, _, rid, stage, p)| {
                let s = stamp_of(&p, stage, &home);
                (rid, s)
            })
            .collect();
    }
    Stamps::new()
}

/// How a request stopped waiting ([`EVENT_DONE`]).
fn how_here(rid: &str) -> String {
    #[cfg(target_os = "macos")]
    if let Some((q, _)) = queue_here() {
        let done = q.done().join(format!("{rid}.json"));
        if let Some(r) =
            aib_consent::request::read_json(&done, aib_consent::request::MAX_REQ_BYTES * 4)
                .and_then(|m| m.get("result").and_then(Value::as_str).map(str::to_owned))
        {
            return r;
        }
        if q.state_path(rid).exists() {
            return "approved".into();
        }
    }
    let _ = rid;
    "gone".into()
}

static LISTENERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The owner's page's stream listening, counted while it is held.
pub struct Listening;

impl Listening {
    /// Count a listener and make sure the listing runs.
    pub fn start() -> Listening {
        LISTENERS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        ensure_started();
        Listening
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        LISTENERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn listened() -> bool {
    LISTENERS.load(std::sync::atomic::Ordering::SeqCst) > 0
}

/// How many streams listen now (tests: only the owner's page's stream does).
pub fn listeners() -> usize {
    LISTENERS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The listing on [`crate::timers::CONSENT_WATCH`], only while the owner's page listens.
fn ensure_started() {
    use std::sync::atomic::Ordering;
    if !listened() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-consent-watch".into())
        .spawn(|| {
            // the page read the list as it opened: only what changes from here is pushed
            let mut last = stamps_here();
            // an operation, begun again at its lifetime while the page still listens
            while listened() {
                let op = crate::timers::CONSENT_WATCH.begin(None);
                while listened() && op.tick() {
                    let now = stamps_here();
                    for n in changes(&last, &now, how_here) {
                        let _ = tx().send(n);
                    }
                    if now != last {
                        crate::needs::touch();
                    }
                    last = now;
                }
                drop(op);
            }
            RUNNING.store(false, Ordering::SeqCst);
            // a page that came while the listing was ending found it running: look once more
            if listened() {
                ensure_started();
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("consent watch: could not start the thread");
    }
}

/// Who sent a request: a 1.x seat code (as [`aib_consent::request::seat`] reads it) or a 2.0
/// seat id (`seat_` and 16 lowercase hex: b58db's walk on 062f19bbe, a request from a 2.0 seat
/// read `null`); anything else none.
#[cfg(target_os = "macos")]
pub fn seat_of(v: &Value) -> Option<String> {
    aib_consent::request::seat(v).or_else(|| {
        let s = v.as_str()?;
        let hex = s.strip_prefix("seat_")?;
        (hex.len() == 16
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| s.to_owned())
    })
}

/// One request as listed.
#[cfg(target_os = "macos")]
fn entry(
    rid: &str,
    stage: &str,
    req: &serde_json::Map<String, Value>,
    home: &std::path::Path,
) -> Value {
    use aib_consent::request;
    let strong = req.get("strong") == Some(&Value::Bool(true));
    let argv = req.get("argv").unwrap_or(&Value::Null);
    let classified = request::classify(argv, strong, home);
    let kind = classified.ok().map(request::Kind::as_str);
    // b58db / aeb5c 12-16 M2: what a request that is no SIGN sheet asks, as one shell-quoted
    // line (only once classify took it: its words are checked then); none else
    let cmd = classified.ok().and_then(|_| {
        let words: Vec<String> = argv
            .as_array()?
            .iter()
            .map(|a| a.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        Some(request::display_cmd(&words))
    });
    // and why aibd does not take one it cannot classify (classify's refusal word)
    let kind_why = classified.err();
    let summary = req
        .get("summary")
        .and_then(Value::as_str)
        .map(request::clean_summary);
    let mut v = json!({"id": rid, "stage": stage, "kind": kind,
        "seat": seat_of(req.get("seat").unwrap_or(&Value::Null)),
        "summary": summary, "name": null, "sha256": null, "purpose": null, "hosts": [],
        "lint": null, "rehearsal": null, "text": null, "why": null, "too_long": null,
        "cmd": cmd, "kind_why": kind_why});
    match aib_consent::prepare::look(req, home) {
        Ok(l) => {
            let text = std::str::from_utf8(&l.raw).ok();
            v["name"] = json!(l.name);
            v["sha256"] = json!(l.sha256);
            v["purpose"] = json!(crate::consent_run::no_sha(&crate::consent_run::purpose(
                &l.raw
            )));
            v["hosts"] = json!(crate::consent_run::hosts(&l.raw).0);
            v["lint"] = l.lint.unwrap_or(Value::Null);
            v["rehearsal"] = l.rehearsal.unwrap_or(Value::Null);
            v["text"] = json!(text);
            if text.is_none() {
                v["why"] = json!("not_utf8");
            } else if let Err(t) = crate::consent_run::window(&l.name, &l.raw) {
                // 001c4 / b58db 12-16: the window's own first refusal, so the page never
                // measures it another way (name, then purpose, then hosts)
                v["too_long"] = json!({"field": t.field, "max": t.max});
            }
        }
        Err(why) => v["why"] = json!(why),
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(confirmed: bool, carried: bool, preview: bool) -> crate::pairing::PageAccess {
        crate::pairing::PageAccess {
            digest: Default::default(),
            confirmed,
            user_page: false,
            carried,
            preview,
        }
    }

    /// A new id is told pending, a gone one done with how it went; one still there is not told.
    #[test]
    fn each_request_is_told_once_as_it_comes_and_goes() {
        let set = |v: &[(&str, &str)]| -> Stamps {
            v.iter()
                .map(|(i, s)| ((*i).to_owned(), (*s).to_owned()))
                .collect()
        };
        let got = changes(
            &set(&[("a", "1"), ("b", "1")]),
            &set(&[("b", "1"), ("c", "1")]),
            |id| format!("how-{id}"),
        );
        assert_eq!(
            got,
            vec![
                json!({"type": EVENT_PENDING, "payload": {"id": "c"}}),
                json!({"type": EVENT_DONE, "payload": {"id": "a", "how": "how-a"}}),
            ],
            "reason: changes"
        );
        assert!(changes(&set(&[("b", "1")]), &set(&[("b", "1")]), |_| String::new()).is_empty());
        // afb95 N2-b: the same id moved on or its sheet changed is told again
        assert_eq!(
            changes(
                &set(&[("b", "queued|1|1")]),
                &set(&[("b", "deciding|1|1")]),
                |_| String::new()
            ),
            vec![json!({"type": EVENT_PENDING, "payload": {"id": "b"}})],
            "reason: changed_not_told"
        );
    }

    /// b58db 12-16 walk: a 2.0 seat id is who sent it, as a 1.x code is.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_request_names_its_seat_by_code_or_by_seat_id() {
        assert_eq!(seat_of(&json!("c477a")).as_deref(), Some("c477a"));
        assert_eq!(
            seat_of(&json!("seat_0123456789abcdef")).as_deref(),
            Some("seat_0123456789abcdef"),
            "reason: seat_id_not_read"
        );
        assert_eq!(seat_of(&json!("seat_0123456789abcde")), None);
        assert_eq!(seat_of(&json!("seat_0123456789ABCDEF")), None);
        assert_eq!(seat_of(&json!("seat_0123456789abcdef0")), None);
        assert_eq!(seat_of(&json!("x y")), None);
        assert_eq!(seat_of(&json!(5)), None);
    }

    /// Only a confirmed pairing that was not carried over, is no preview and no user folder's
    /// page reads what waits for the owner's finger.
    #[test]
    fn only_the_owners_page_reads_the_requests_waiting() {
        assert!(owner_page(&page(true, false, false), false));
        assert!(
            !owner_page(&page(false, false, false), false),
            "reason: unconfirmed"
        );
        assert!(
            !owner_page(&page(true, true, false), false),
            "reason: carried"
        );
        assert!(
            !owner_page(&page(true, false, true), false),
            "reason: preview"
        );
        assert!(
            !owner_page(&page(true, false, false), true),
            "reason: user_page"
        );
    }
}
