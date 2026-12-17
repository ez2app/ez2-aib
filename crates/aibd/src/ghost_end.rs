//! Ghost seats: ending one program a seat left behind (r46; DESIGN-r46-ghost-end-18992-1218
//! §2, afb95 REVIEW-r46-ghost-end 4c7fad58eb703710 §4.2, M1–M3, L1).
//!
//! `ghost_end {id, idem_key, hard?, ticket?}`, the built-in page in this pairing only:
//! 1. the program is looked up again by `id` in a fresh left list ([`crate::ghost_left`]); not
//!    there ⇒ 409 `changed`;
//! 2. the fingerprint: `ghost.end` (ask it to end: SIGTERM) and `ghost.end.hard` (force:
//!    SIGKILL / TerminateProcess) are two operations, so a ticket for one never does the other
//!    (M3). The window's program name, pid, start and seat come from that fresh lookup, never
//!    from what the page sent; a page that sends anything else gets a window naming what aibd
//!    found;
//! 3. after the fingerprint the list is read again: the same row must still be there with the
//!    same [`aib_sys::endone::Want`] (still in the seat's folder, same start and program);
//! 4. [`aib_sys::endone::end_checked`] reads who it is and whose it is on what it ends (M1, M2)
//!    and sends one signal to that one pid: its children are not ended (they are listed next
//!    time, as left programs of their own).
//!
//! Force comes only after asking: on macOS and Linux `hard` is 409 `too_soon` unless an ask
//! went to that same row [`HARD_AFTER`] or more before. Windows has no polite ask for another
//! console's program: only `hard` there, in its own window that says unsaved work is lost
//! (§4.2); a plain end is 400 `hard_only`.
//!
//! The same `idem_key` (with the same `hard`) sent again gets the first answer back and ends
//! nothing (L1).
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use aib_sys::endone::Ended;

use crate::api::AppState;
use crate::ghost_left::Left;
use crate::seat_input::refuse_code as refuse;

pub const END: &str = "ghost_end";
/// The fingerprint operations: ask it to end; force (M3: two kinds).
pub const OP_END: &str = "ghost.end";
pub const OP_END_HARD: &str = "ghost.end.hard";
/// How long after an ask the force button may be pressed (design §2.5).
pub const HARD_AFTER: Duration = Duration::from_secs(5);
/// Answers kept for an `idem_key` sent again.
pub const KEEP_ANSWERS: usize = 64;

/// What aibd remembers between presses (in memory: a restart forgets it, and a force then
/// needs a new ask first).
#[derive(Default)]
pub struct Memo {
    /// row id ⇒ when the ask was sent
    asked: BTreeMap<String, Instant>,
    /// (idem_key, hard) ⇒ the answer given
    answers: VecDeque<((String, bool), Value)>,
}

impl Memo {
    /// The answer an `idem_key` already got with this `hard`.
    pub fn answer_of(&self, key: &str, hard: bool) -> Option<Value> {
        self.answers
            .iter()
            .find(|((k, h), _)| k == key && *h == hard)
            .map(|(_, v)| v.clone())
    }

    /// Keep an answer; the oldest goes past [`KEEP_ANSWERS`].
    pub fn keep(&mut self, key: &str, hard: bool, v: Value) {
        self.answers.push_back(((key.to_owned(), hard), v));
        while self.answers.len() > KEEP_ANSWERS {
            self.answers.pop_front();
        }
    }

    /// An ask went to row `id` at `at`.
    pub fn asked_at(&mut self, id: &str, at: Instant) {
        self.asked
            .retain(|_, t| at.saturating_duration_since(*t) < Duration::from_secs(3600));
        self.asked.insert(id.to_owned(), at);
    }

    /// Whether force may be pressed for row `id` at `now`: Windows always (it has no ask);
    /// elsewhere only [`HARD_AFTER`] or more after an ask to that row.
    pub fn hard_ok(&self, id: &str, now: Instant, windows: bool) -> bool {
        windows
            || self
                .asked
                .get(id)
                .is_some_and(|t| now.saturating_duration_since(*t) >= HARD_AFTER)
    }
}

fn memo() -> std::sync::MutexGuard<'static, Memo> {
    static M: OnceLock<Mutex<Memo>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(Memo::default()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A row id: 16 lowercase hex.
pub fn id_ok(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The fingerprint ask, every piece from aibd's own lookup `l` (M3).
pub fn end_ask(l: &Left, hard: bool, by: String) -> crate::owner_ok::Ask {
    let started_at = (l.started > 0).then(|| crate::install::rfc3339(l.started));
    let params = json!({
        "seat_id": l.seat_id,
        "exe": l.name,
        "pid": l.pid,
        "started_at": started_at,
        "id": l.id,
    });
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: if hard { OP_END_HARD } else { OP_END },
        resource: format!("{} {}", crate::seats::seat_code(&l.seat_id), l.name),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// What the page gets for one end.
pub fn answer(e: Ended, l: &Left, hard: bool) -> (StatusCode, Value) {
    let rid = crate::guard::request_id();
    match e {
        Ended::Sent => (
            StatusCode::OK,
            json!({"done": true, "ended": l.id, "pid": l.pid, "hard": hard}),
        ),
        Ended::Gone => (
            StatusCode::OK,
            json!({"done": true, "nothing": true, "reason": "gone"}),
        ),
        Ended::Changed => (
            StatusCode::CONFLICT,
            json!({"code": "changed", "message": "the program changed; read the list again",
                "request_id": rid}),
        ),
        Ended::OtherAccount | Ended::Refused => (
            StatusCode::FORBIDDEN,
            json!({"code": e.code(), "message": "not this account's program to end",
                "request_id": rid}),
        ),
        Ended::Unsupported => (
            StatusCode::NOT_IMPLEMENTED,
            json!({"code": "unsupported", "message": "this computer cannot end it safely",
                "request_id": rid}),
        ),
        Ended::Failed => (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"code": "not_ended", "message": "not ended", "request_id": rid}),
        ),
    }
}

async fn find(st: &AppState, id: &str) -> Option<Left> {
    crate::ghost_left::left_now(st)
        .await
        .into_iter()
        .find(|l| l.id == id)
}

fn changed() -> Response {
    refuse(
        StatusCode::CONFLICT,
        "changed",
        "the program is not in the list now; read it again",
    )
}

/// `ghost_end {id, idem_key, hard?, ticket?}`.
pub async fn end(st: AppState, body: Value, by: String) -> Response {
    let id = body.get("id").and_then(Value::as_str).filter(|i| id_ok(i));
    let key = body
        .get("idem_key")
        .and_then(Value::as_str)
        .filter(|k| (1..=128).contains(&k.len()));
    let (Some(id), Some(key)) = (id, key) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, id, idem_key, hard?}",
        );
    };
    let hard = body.get("hard") == Some(&Value::Bool(true));
    if let Some(v) = memo().answer_of(key, hard) {
        return Json(v).into_response();
    }
    if cfg!(windows) && !hard {
        return refuse(
            StatusCode::BAD_REQUEST,
            "hard_only",
            "Windows ends a left program only by force",
        );
    }
    let Some(l) = find(&st, id).await else {
        return changed();
    };
    if hard && !memo().hard_ok(id, Instant::now(), cfg!(windows)) {
        return refuse(
            StatusCode::CONFLICT,
            "too_soon",
            "ask it to end first; force comes a few seconds after",
        );
    }
    let ask = end_ask(&l, hard, by);
    let Some(ticket) = body.get("ticket").and_then(Value::as_str) else {
        return crate::repos::asked(&ask);
    };
    if !crate::owner_ok::approved_for(ticket, &ask) {
        return crate::repos::not_approved();
    }
    // after the window: the same row, the same program, still in the seat's folder
    let Some(now) = find(&st, id).await.filter(|n| n.want == l.want) else {
        return changed();
    };
    let want = now.want.clone();
    let ended = tokio::task::spawn_blocking(move || aib_sys::endone::end_checked(&want, hard))
        .await
        .unwrap_or(Ended::Failed);
    tracing::info!(target: "aibd::ghost", pid = now.pid, hard, code = ended.code(), "ghost_end");
    let (code, v) = answer(ended, &now, hard);
    {
        let mut m = memo();
        if ended == Ended::Sent && !hard {
            m.asked_at(id, Instant::now());
        }
        if matches!(ended, Ended::Sent | Ended::Gone) {
            m.keep(key, hard, v.clone());
        }
    }
    (code, Json(v)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_sys::endone::Want;

    fn left() -> Left {
        Left {
            id: "0123456789abcdef".into(),
            pid: 4242,
            started: 1_700_000_000,
            name: "node".into(),
            rss: 1,
            seat_id: "seat_0123456789abcdef".into(),
            want: Want {
                pid: 4242,
                start: 7,
                exe: "/opt/n/bin/node".into(),
            },
        }
    }

    /// M3: the ask and the force are two operations; the window's pieces are aibd's own.
    #[test]
    fn the_ask_and_the_force_are_two_fingerprint_kinds_from_aibds_lookup() {
        let l = left();
        let a = end_ask(&l, false, "page:1".into());
        let h = end_ask(&l, true, "page:1".into());
        assert_eq!(a.operation, OP_END);
        assert_eq!(h.operation, OP_END_HARD);
        assert_ne!(a.operation, h.operation);
        assert_eq!(a.resource, "01234 node");
        let p: Value = serde_json::from_slice(&h.params).unwrap();
        assert_eq!(p["pid"], 4242);
        assert_eq!(p["exe"], "node");
        assert_eq!(p["seat_id"], "seat_0123456789abcdef");
        assert!(!String::from_utf8_lossy(&h.params).contains("/opt"));
    }

    /// Design §2.5: force only after an ask to that row and HARD_AFTER; Windows always.
    #[test]
    fn force_comes_only_after_an_ask_to_that_row() {
        let mut m = Memo::default();
        let t = Instant::now();
        assert!(!m.hard_ok("a", t, false));
        assert!(m.hard_ok("a", t, true));
        m.asked_at("a", t);
        assert!(!m.hard_ok("a", t + Duration::from_secs(4), false));
        assert!(m.hard_ok("a", t + HARD_AFTER, false));
        assert!(!m.hard_ok("b", t + HARD_AFTER, false));
    }

    /// L1: the same idem_key with the same hard gets the first answer; another hard does not.
    #[test]
    fn the_same_idem_key_gets_the_first_answer_and_ends_nothing_again() {
        let mut m = Memo::default();
        assert_eq!(m.answer_of("k", false), None);
        m.keep("k", false, json!({"done": true}));
        assert_eq!(m.answer_of("k", false), Some(json!({"done": true})));
        assert_eq!(m.answer_of("k", true), None);
        for i in 0..KEEP_ANSWERS {
            m.keep(&format!("x{i}"), false, json!(i));
        }
        assert_eq!(m.answer_of("k", false), None, "the oldest went");
        assert_eq!(m.answers.len(), KEEP_ANSWERS);
    }

    /// Only a signal sent is "ended"; every refusal says so and is not 200.
    #[test]
    fn only_a_sent_signal_is_an_end() {
        let l = left();
        assert_eq!(answer(Ended::Sent, &l, false).0, StatusCode::OK);
        assert_eq!(answer(Ended::Sent, &l, true).1["hard"], true);
        assert_eq!(answer(Ended::Gone, &l, false).1["nothing"], true);
        for (e, code) in [
            (Ended::Changed, StatusCode::CONFLICT),
            (Ended::OtherAccount, StatusCode::FORBIDDEN),
            (Ended::Refused, StatusCode::FORBIDDEN),
            (Ended::Unsupported, StatusCode::NOT_IMPLEMENTED),
            (Ended::Failed, StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            let (c, v) = answer(e, &l, true);
            assert_eq!(c, code, "{e:?}");
            assert!(v.get("ended").is_none(), "{e:?}");
        }
    }

    #[test]
    fn a_row_id_is_16_lowercase_hex() {
        assert!(id_ok("0123456789abcdef"));
        assert!(!id_ok("0123456789ABCDEF"));
        assert!(!id_ok("0123456789abcde"));
        assert!(!id_ok("0123456789abcdeg"));
    }
}
