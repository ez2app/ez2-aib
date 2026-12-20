//! What the stuck-alert plugin reads of each working seat (9ad07 COUNCIL-r40-chat-next6 item 2,
//! condition B; Andy 12-16 「能外掛化就外掛化」): the core gives the facts and pushes their
//! changes; the plugin judges the four reasons (撞到額度上限 / 等別席回覆 N 分鐘 / N 分鐘沒有輸出
//! / 開不起來) and keeps the threshold (20 minutes by default). Nothing here judges "stuck".
//!
//! - `GET /api/v1/seat-watch`: `{seats: [fact …], every_s}` for the built-in page (and a
//!   carried pairing's page): a user folder page, a seat or no credential is refused.
//! - Each fact (aibd's own readings only, never a word a seat wrote): `seat_id`, `session` (its
//!   newest session's state), `start_failed`, `in_turn`, `last_input_at`, `last_output_at`,
//!   `now_state` / `now_at` (its status line's state and when it wrote it), `limit_at` (its last
//!   turn failed on its account's limit, aibd's reading of the program's result), and
//!   `receipt_in_flight` (a receipt run it asked is under way: it waits, it is not stuck). A
//!   test machine it holds or waits for is on `GET /api/v1/hosts` (`seat`), not asked here: that
//!   is one ssh to every machine.
//! - A working seat: one whose newest session is live or failed to start, or one with a status
//!   line. A seat whose session ended otherwise and has no line is not listed (not stuck).
//! - Pushed: while a built-in page holds the event stream open, [`crate::timers::SEAT_WATCH`]
//!   reads the facts once a minute and sends `seat.watch` (the seat's fact; `{seat_id, gone:
//!   true}` for one no longer working) for each that changed. Not stored. The page counts the
//!   minutes itself on its one shared minute timer, from `last_output_at` / `now_at`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Serialize;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::guard::Caller;

/// How often the facts are read while a built-in page listens.
pub const EVERY_S: u64 = 60;
/// The pushed event's type.
pub const EVENT: &str = "seat.watch";
/// How many pushed facts a stream may hold.
const BUFFER: usize = 128;

/// One working seat as the plugin reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub seat_id: String,
    pub session: Option<&'static str>,
    pub start_failed: bool,
    pub in_turn: bool,
    pub last_input_at: Option<String>,
    pub last_output_at: Option<String>,
    pub now_state: Option<&'static str>,
    pub now_at: Option<String>,
    pub limit_at: Option<String>,
    pub receipt_in_flight: bool,
}

/// A session that never got its program going: a queued start that failed, or a spawn that
/// failed.
pub fn failed_start(state: &str, ended_by: Option<&str>) -> bool {
    state == "failed" || ended_by == Some("spawn_failed")
}

/// Is a seat with this newest session state and status line working (listed)?
pub fn working(session: Option<&str>, start_failed: bool, has_line: bool) -> bool {
    has_line || start_failed || matches!(session, Some("running" | "pending"))
}

/// The facts now, by seat.
pub fn facts_of(st: &AppState) -> BTreeMap<String, Fact> {
    // newest first: the first session of each seat is its newest
    let mut newest: BTreeMap<String, crate::sessions::Session> = BTreeMap::new();
    for s in st.sessions.list() {
        if let Some(id) = s.seat_id.clone() {
            newest.entry(id).or_insert(s);
        }
    }
    let lines = crate::seat_now::board().all();
    let mut out_at: BTreeMap<String, String> = BTreeMap::new();
    for u in crate::usage::board().all() {
        if let (Some(seat), Some(at)) = (u.seat_id, u.last_output_at) {
            let e = out_at.entry(seat).or_default();
            if at > *e {
                *e = at;
            }
        }
    }
    let seats: std::collections::BTreeSet<String> =
        newest.keys().chain(lines.keys()).cloned().collect();
    let mut facts = BTreeMap::new();
    for seat in seats {
        let s = newest.get(&seat);
        let session = s.map(|s| s.state);
        let start_failed = s.is_some_and(|s| failed_start(s.state, s.ended_by));
        let line = lines.get(&seat);
        if !working(session, start_failed, line.is_some()) {
            continue;
        }
        let f = Fact {
            seat_id: seat.clone(),
            session,
            start_failed,
            in_turn: st.sessions.in_turn(&seat),
            last_input_at: st.sessions.last_input_at(&seat),
            last_output_at: out_at.get(&seat).cloned(),
            now_state: line.map(|l| l.state),
            now_at: line.map(|l| l.updated_at.clone()),
            limit_at: crate::account_relay::limit_failed_at(&seat),
            receipt_in_flight: crate::receipt_run::seat_in_flight(&seat),
        };
        facts.insert(seat, f);
    }
    facts
}

/// What to push going from `old` to `new`: each fact new or changed, and `{seat_id, gone}` for
/// each seat no longer working.
pub fn changed(old: &BTreeMap<String, Fact>, new: &BTreeMap<String, Fact>) -> Vec<Value> {
    let mut v: Vec<Value> = new
        .iter()
        .filter(|(k, f)| old.get(*k) != Some(*f))
        .map(|(_, f)| json!(f))
        .collect();
    v.extend(
        old.keys()
            .filter(|k| !new.contains_key(*k))
            .map(|k| json!({"seat_id": k, "gone": true})),
    );
    v
}

fn tx() -> &'static tokio::sync::broadcast::Sender<Value> {
    static T: OnceLock<tokio::sync::broadcast::Sender<Value>> = OnceLock::new();
    T.get_or_init(|| tokio::sync::broadcast::channel(BUFFER).0)
}

/// A stream's receiver of pushed facts.
pub fn subscribe() -> tokio::sync::broadcast::Receiver<Value> {
    tx().subscribe()
}

/// A pushed fact as SSE: no `id:` (it is not stored and a reconnect does not ask for it).
pub fn sse(fact: &Value) -> axum::response::sse::Event {
    axum::response::sse::Event::default().data(json!({"type": EVENT, "payload": fact}).to_string())
}

static LISTENERS: AtomicUsize = AtomicUsize::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// A built-in page's stream listening, counted while it is held.
pub struct Listening;

impl Listening {
    /// Count a listener and make sure the pass runs.
    pub fn start(st: &AppState) -> Listening {
        LISTENERS.fetch_add(1, Ordering::SeqCst);
        ensure_started(st.clone());
        Listening
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        LISTENERS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn listened() -> bool {
    LISTENERS.load(Ordering::SeqCst) > 0
}

/// The pass on [`crate::timers::SEAT_WATCH`], only while a built-in page listens.
fn ensure_started(st: AppState) {
    if !listened() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-seat-watch".into())
        .spawn(move || {
            let op = crate::timers::SEAT_WATCH.begin(None);
            // the page read the facts as it opened: only what changes from here is pushed
            let mut last = facts_of(&st);
            while listened() && op.tick() {
                let now = facts_of(&st);
                for f in changed(&last, &now) {
                    let _ = tx().send(f);
                }
                last = now;
            }
            drop(op);
            RUNNING.store(false, Ordering::SeqCst);
            // a page that came while the pass was ending found it running: look once more
            if listened() {
                ensure_started(st);
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("seat watch: could not start the thread");
    }
}

/// Is `c` a caller that reads the facts (and is pushed them): the start-up token, or a page
/// that is not a user folder's.
pub async fn reads(c: &Caller) -> bool {
    match c {
        Caller::StartupToken => true,
        Caller::Page(p) => !p.preview && !crate::seat_input::held_as_user_page(p).await,
        Caller::Anonymous | Caller::Seat(_) => false,
    }
}

/// `GET /api/v1/seat-watch`.
pub async fn list(State(st): State<AppState>, Extension(c): Extension<Caller>) -> Response {
    if !reads(&c).await {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"code": "seat_watch_built_in_page_only",
                "message": "the seats' facts are read by the built-in page",
                "request_id": crate::guard::request_id()})),
        )
            .into_response();
    }
    let facts = tokio::task::spawn_blocking(move || facts_of(&st))
        .await
        .unwrap_or_default();
    Json(json!({"seats": facts.values().collect::<Vec<_>>(), "every_s": EVERY_S})).into_response()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn fact(seat: &str) -> Fact {
        Fact {
            seat_id: seat.into(),
            session: Some("running"),
            start_failed: false,
            in_turn: true,
            last_input_at: Some("2026-12-16T00:00:00Z".into()),
            last_output_at: Some("2026-12-16T00:01:00Z".into()),
            now_state: Some("busy"),
            now_at: Some("2026-12-16T00:00:30Z".into()),
            limit_at: None,
            receipt_in_flight: false,
        }
    }

    /// Only what changed is pushed: a new seat, a changed fact, a seat gone; the same fact twice
    /// is nothing.
    #[test]
    fn only_a_changed_fact_or_a_gone_seat_is_pushed() {
        let a = fact("seat_a");
        let old: BTreeMap<String, Fact> = [("seat_a".to_owned(), a.clone())].into();
        assert!(changed(&old, &old).is_empty(), "reason: same_pushed");
        let mut b = fact("seat_b");
        b.limit_at = Some("2026-12-16T00:02:00Z".into());
        let mut a2 = a.clone();
        a2.last_output_at = Some("2026-12-16T00:03:00Z".into());
        let new: BTreeMap<String, Fact> =
            [("seat_a".to_owned(), a2), ("seat_b".to_owned(), b)].into();
        let v = changed(&old, &new);
        assert_eq!(v.len(), 2, "reason: change_or_new_missed {v:?}");
        assert_eq!(v[0]["last_output_at"], "2026-12-16T00:03:00Z");
        assert_eq!(
            v[1]["limit_at"], "2026-12-16T00:02:00Z",
            "reason: limit_not_pushed"
        );
        let gone = changed(&new, &BTreeMap::new());
        assert_eq!(
            gone,
            vec![
                json!({"seat_id": "seat_a", "gone": true}),
                json!({"seat_id": "seat_b", "gone": true})
            ],
            "reason: gone_not_pushed"
        );
    }

    /// A seat is listed while its session is live, failed to start, or it has a status line;
    /// a seat whose session ended otherwise is not stuck.
    #[test]
    fn a_working_seat_is_listed_and_an_ended_one_is_not() {
        assert!(working(Some("running"), false, false));
        assert!(working(Some("pending"), false, false));
        assert!(working(None, false, true), "reason: line_not_listed");
        assert!(
            working(Some("failed"), failed_start("failed", None), false),
            "reason: failed_start_not_listed"
        );
        assert!(
            !working(Some("exited"), false, false),
            "reason: ended_listed"
        );
        assert!(failed_start("exited", Some("spawn_failed")));
        assert!(!failed_start("exited", Some("root_exit")));
        // the fact carries every field the plugin's four reasons need
        let v = json!(fact("seat_a"));
        for k in [
            "seat_id",
            "session",
            "start_failed",
            "in_turn",
            "last_input_at",
            "last_output_at",
            "now_state",
            "now_at",
            "limit_at",
            "receipt_in_flight",
        ] {
            assert!(v.get(k).is_some(), "reason: no_{k} {v}");
        }
    }
}
