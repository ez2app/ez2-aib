//! S89-events-push (a9136 11-18, ORDER-workspace-519d0-1118 第三波 2; ADR 0003): events over
//! SSE, so a page stops asking every 2 seconds. `GET /api/v1/events/stream[?cursor=N]
//! [&aggregate_id=…][&types=a,b][&from=now]` (or the `Last-Event-ID` header) answers
//! `text/event-stream`: every stored event after the cursor, then each new one as it is written.
//! `types` (b58db 12-16) sends only those types, stored or pushed; `from=now` starts after the
//! newest stored event (nothing older sent; a reconnect's `Last-Event-ID` still wins). Each SSE message is one event,
//! `id:` its `global_seq`, `data:` the same object `GET /api/v1/events` lists.
//!
//! No timer: the store calls [`woke`] after each write it made ([`aib_store::Store::on_write`]),
//! which wakes every open stream to read what is new. A stream that falls more than
//! [`BUFFER`] events behind is ended (the page reconnects with its last id and catches up from
//! SQLite; a slow page never holds aibd up, ADR 0003). When aibd stops, [`close`] ends every
//! stream first, so the graceful stop does not wait on an open page.

use crate::api::AppState;
use axum::extract::{Extension, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::sync::{mpsc, watch};

/// How many events a stream may hold for a page that has not read them yet.
pub const BUFFER: usize = 256;
/// How many streams may be open at once (5d33a f0b7d7d5 N1: one page keeps one; this leaves
/// room for several pages and tabs, and stops a runaway client from holding many).
pub const STREAMS_MAX: usize = 16;
/// How many stored events one read takes.
const PAGE: u32 = 200;

static TICK: OnceLock<watch::Sender<u64>> = OnceLock::new();
/// Seat output that grew (`session.output_grew`): only in memory, never stored (the lines are in
/// their segment files, `crate::output_seg`); a stream that falls behind loses the oldest.
static GREW: OnceLock<tokio::sync::broadcast::Sender<(String, i64, u32)>> = OnceLock::new();
/// When each session last told it grew.
static GREW_AT: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());
/// At most one `session.output_grew` per session in this long.
pub const GREW_EVERY: std::time::Duration = std::time::Duration::from_millis(500);
/// How many grew notices a stream may hold.
const GREW_BUFFER: usize = 64;
static CLOSING: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// One open stream, counted while its task runs.
struct Slot;

impl Slot {
    fn take() -> Option<Slot> {
        OPEN.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            (n < STREAMS_MAX).then_some(n + 1)
        })
        .ok()
        .map(|_| Slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Install the wake-up (once, at start) and hook it to the store's writes.
pub fn install(store: &aib_store::Store) {
    let (tx, _) = watch::channel(0u64);
    let _ = TICK.set(tx);
    let _ = GREW.set(tokio::sync::broadcast::channel(GREW_BUFFER).0);
    store.on_write(woke);
    CLOSING.store(false, Ordering::SeqCst);
}

/// A session's output reached line `last` of segment `seg`: tell the open streams, at most once
/// per [`GREW_EVERY`] per session (the first line after a quiet spell is told at once; the page
/// reads every line from the output route, this only wakes it).
pub fn output_grew(session: &str, last: i64, seg: u32) {
    if !grew_due(session, std::time::Instant::now()) {
        return;
    }
    if let Some(t) = GREW.get() {
        let _ = t.send((session.to_owned(), last, seg));
    }
}

/// Whether `session` may tell it grew at `now`, and if so it is marked told.
fn grew_due(session: &str, now: std::time::Instant) -> bool {
    let mut at = GREW_AT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = at.iter_mut().find(|(s, _)| s == session) {
        if now.duration_since(e.1) < GREW_EVERY {
            return false;
        }
        e.1 = now;
        return true;
    }
    // one entry per session that wrote lately: the oldest go first
    if at.len() >= 256 {
        at.sort_by_key(|(_, t)| *t);
        at.drain(..128);
    }
    at.push((session.to_owned(), now));
    true
}

/// The type of a grew notice.
pub const GREW_TYPE: &str = "session.output_grew";
/// The types only pushed, never stored: a stream that names only these reads no stored event.
pub const PUSHED_ONLY: [&str; 5] = [
    crate::needs::push::EVENT,
    GREW_TYPE,
    crate::seat_watch::EVENT,
    crate::consent_pending::EVENT_PENDING,
    crate::consent_pending::EVENT_DONE,
];

/// Which types a stream sends (b58db 12-16): every one, or those `types=` named.
#[derive(Clone, Debug)]
pub struct Kinds(Option<Vec<String>>);

impl Kinds {
    /// `types=` read by the rule `GET /api/v1/events` reads it by; `None` when refused.
    pub fn of(raw: Option<&str>) -> Option<Self> {
        match raw.map(crate::api::events_types) {
            None => Some(Self(None)),
            Some(Some(t)) => Some(Self(Some(t))),
            Some(None) => None,
        }
    }
    /// Whether an event of type `t` is sent.
    pub fn wants(&self, t: &str) -> bool {
        self.0.as_ref().is_none_or(|v| v.iter().any(|x| x == t))
    }
    /// Whether `t` was asked for by its name (every type: no).
    pub fn names(&self, t: &str) -> bool {
        self.0.is_some() && self.wants(t)
    }
    /// Whether a stored event can be one it sends (not when it names only pushed types).
    pub fn reads_store(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|v| v.iter().any(|x| !PUSHED_ONLY.contains(&x.as_str())))
    }
}

/// A grew notice as SSE: no `id:` (it is not stored and a reconnect does not ask for it).
fn sse_grew(session: &str, last: i64, seg: u32) -> Event {
    let data = serde_json::json!({
        "type": GREW_TYPE,
        "payload": {"session_id": session, "last": last, "seg": seg},
    });
    Event::default().data(data.to_string())
}

/// Something was written: every open stream reads what is new.
pub fn woke() {
    if let Some(t) = TICK.get() {
        t.send_modify(|n| *n = n.wrapping_add(1));
    }
    crate::needs::push::wrote();
}

/// aibd is stopping: every stream ends now.
pub fn close() {
    CLOSING.store(true, Ordering::SeqCst);
    woke();
}

/// b58db / 9ad07 12-16: a parameter this stream does not take is refused (400), so a page can tell
/// an aibd that reads `types=` / `from=` from an older one that would have sent everything.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamQuery {
    cursor: Option<i64>,
    aggregate_id: Option<String>,
    /// The built-in page asks to be told of the system-wide keys ([`crate::hotkeys`]).
    #[serde(default)]
    keys: u8,
    /// b58db 12-16: only these types, comma separated ([`Kinds`]).
    types: Option<String>,
    /// b58db 12-16: `now` ⇒ after the newest stored event; a cursor with it is refused.
    from: Option<String>,
}

/// Where a stream starts: `Last-Event-ID` (a reconnect) wins over `?cursor=`; neither ⇒ 0.
pub fn start_at(headers: &HeaderMap, cursor: Option<i64>) -> i64 {
    headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok())
        .or(cursor)
        .unwrap_or(0)
        .max(0)
}

struct Rx(mpsc::Receiver<Result<Event, Infallible>>);

impl futures_core::Stream for Rx {
    type Item = Result<Event, Infallible>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// One stored event as SSE: `id:` its global_seq, `data:` the object `GET /events` lists.
pub fn sse_of(e: &aib_store::StoredEvent) -> Event {
    let data = serde_json::json!({
        "global_seq": e.global_seq,
        "event_id": e.event_id,
        "aggregate_type": e.aggregate_type,
        "aggregate_id": e.aggregate_id,
        "sequence": e.sequence,
        "type": e.event_type,
        "schema_version": e.schema_version,
        "correlation_id": e.correlation_id,
        "occurred_at": e.occurred_at,
        "payload": e.payload,
    });
    Event::default()
        .id(e.global_seq.to_string())
        .data(data.to_string())
}

/// Whether the credential that opened a stream still opens it (afb95 REVIEW-r45-relogin appendix
/// 1, M-backend): a page's pairing still confirmed, a preview's parent pairing still confirmed;
/// the start-up token and a seat's token are not ended by a pairing. Read the same way as the
/// guard, changing nothing (a carried pairing is not marked used by it).
fn opener_holds(c: &crate::guard::Caller, pairing: Option<&crate::pairing::Pairing>) -> bool {
    use crate::guard::Caller;
    match c {
        Caller::Page(p) if p.preview => crate::web_preview::parent_of(&p.digest)
            .is_some_and(|parent| pairing.is_some_and(|pr| pr.confirmed_digest(parent))),
        Caller::Page(p) => pairing.is_some_and(|pr| pr.confirmed_digest(p.digest)),
        Caller::StartupToken | Caller::Seat(_) => true,
        Caller::Anonymous => false,
    }
}

/// `GET /api/v1/events/stream`.
pub async fn stream(
    State(st): State<AppState>,
    Extension(c): Extension<crate::guard::Caller>,
    pairing: Option<Extension<std::sync::Arc<crate::pairing::Pairing>>>,
    headers: HeaderMap,
    q: Result<Query<StreamQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let pairing = pairing.map(|p| p.0);
    let Some(tick) = TICK.get() else {
        return crate::guard::error_response(
            aib_core::ErrorCode::Internal,
            "event push is not running",
            &crate::guard::request_id(),
        );
    };
    let bad = |field: &str| {
        crate::guard::error_response(
            aib_core::ErrorCode::InvalidRequest,
            &format!("{field} is not one this stream takes"),
            &crate::guard::request_id(),
        )
    };
    // a parameter not taken, or one that does not read (cursor=abc): 400 in the API's shape
    let Ok(Query(q)) = q else {
        return bad("a parameter");
    };
    let Some(kinds) = Kinds::of(q.types.as_deref()) else {
        return bad("types");
    };
    let from_now = match (q.from.as_deref(), q.cursor) {
        (None, _) => false,
        (Some("now"), None) => true,
        (Some("now"), Some(_)) => return bad("cursor with from"),
        (Some(_), _) => return bad("from"),
    };
    let newest = if from_now {
        let s = st.store.clone();
        match tokio::task::spawn_blocking(move || s.latest_seq()).await {
            Ok(Ok(n)) => Some(n),
            _ => {
                return crate::guard::error_response(
                    aib_core::ErrorCode::Internal,
                    "the newest event could not be read",
                    &crate::guard::request_id(),
                )
            }
        }
    } else {
        None
    };
    let Some(slot) = Slot::take() else {
        let body = serde_json::json!({
            "code": "too_many_streams",
            "message": "too many event streams are open; close one or read GET /api/v1/events",
            "request_id": crate::guard::request_id(),
        });
        return (axum::http::StatusCode::TOO_MANY_REQUESTS, axum::Json(body)).into_response();
    };
    let mut wake = tick.subscribe();
    let mut grew = GREW
        .get()
        .filter(|_| kinds.wants(GREW_TYPE))
        .map(tokio::sync::broadcast::Sender::subscribe);
    // the stuck-alert plugin's facts (COUNCIL-r40-chat-next6 2, condition B): a built-in page's
    // stream only; listening keeps the minute pass running
    let (mut watch_rx, listening) =
        if kinds.wants(crate::seat_watch::EVENT) && crate::seat_watch::reads(&c).await {
            (
                Some(crate::seat_watch::subscribe()),
                Some(crate::seat_watch::Listening::start(&st)),
            )
        } else {
            (None, None)
        };
    // 9ad07 12-16 C: the requests waiting for the finger, to the owner's page only; listening
    // keeps the queue's listing running
    let (mut consent_rx, consent_listening) = if (kinds
        .wants(crate::consent_pending::EVENT_PENDING)
        || kinds.wants(crate::consent_pending::EVENT_DONE))
        && crate::consent_pending::pushed_to(&c).await
    {
        (
            Some(crate::consent_pending::subscribe()),
            Some(crate::consent_pending::Listening::start()),
        )
    } else {
        (None, None)
    };
    // 待決收齊: that the list of what waits for the person changed, to the owner's page that asks
    // for it by name; listening keeps the look at it running
    let hears = kinds.names(crate::needs::push::EVENT)
        && q.aggregate_id.is_none()
        && crate::needs::push::may_hear(&c, pairing.as_deref()).await;
    let mut needs_rx = hears.then(crate::needs::push::subscribe);
    let mut needs_listening = hears.then(|| crate::needs::push::Listening::start(&st));
    let mut cursor = start_at(&headers, newest.or(q.cursor));
    let (tx, rx) = mpsc::channel(BUFFER);
    let store = st.store.clone();
    let only = q.aggregate_id;
    let joined = if q.keys == 1 {
        crate::hotkeys::join(&c, only.is_some(), &tx).await
    } else {
        None
    };
    tokio::spawn(async move {
        let _slot = slot;
        let _joined = joined;
        let _listening = listening;
        let mut consent_listening = consent_listening;
        loop {
            if CLOSING.load(Ordering::SeqCst) {
                return;
            }
            // M-backend: a revoked or lapsed credential's stream ends here; a revoke wakes every
            // stream (crate::pairing), so it ends at once, not when the page goes away
            if !opener_holds(&c, pairing.as_deref()) {
                return;
            }
            // mark seen before reading: a write during the read wakes the next round
            wake.borrow_and_update();
            // only pushed types named: nothing stored is read
            if kinds.reads_store() {
                loop {
                    let (s, o) = (store.clone(), only.clone());
                    let got = tokio::task::spawn_blocking(move || match o {
                        Some(id) => s.events_for_after(&id, cursor, PAGE),
                        None => s.events_after(cursor, PAGE),
                    })
                    .await;
                    let Ok(Ok(evs)) = got else {
                        return;
                    };
                    let n = evs.len();
                    for e in evs {
                        cursor = e.global_seq;
                        if !kinds.wants(&e.event_type) {
                            continue;
                        }
                        // full ⇒ the page is too slow: end, it reconnects and catches up
                        if tx.try_send(Ok(sse_of(&e))).is_err() {
                            return;
                        }
                    }
                    if n < PAGE as usize {
                        break;
                    }
                }
            }
            loop {
                tokio::select! {
                    changed = wake.changed() => if changed.is_err() { return } else { break },
                    () = tx.closed() => return,
                    w = next_watch(&mut watch_rx) => {
                        // a full stream drops the fact, never the stream (the page reads them
                        // all again from GET /api/v1/seat-watch when it reconnects)
                        if let Some(f) = w {
                            if only.is_none() {
                                let _ = tx.try_send(Ok(crate::seat_watch::sse(&f)));
                            }
                        }
                    }
                    n = next_watch(&mut consent_rx) => {
                        // a full stream drops the notice, never the stream (the page reads the
                        // list again from GET /api/v1/consent/pending when it reconnects)
                        if let Some(n) = n {
                            let t = n["type"].as_str().unwrap_or_default();
                            // afb95 N2-a: the pairing as it is now; revoked or no longer the
                            // owner's ⇒ this stream is told no more of them
                            if !crate::consent_pending::still_pushed_to(&c, pairing.as_deref()).await {
                                consent_rx = None;
                                drop(consent_listening.take());
                            } else if only.is_none() && kinds.wants(t) {
                                let _ = tx.try_send(Ok(crate::consent_pending::sse(&n)));
                            }
                        }
                    }
                    n = next_watch(&mut needs_rx) => {
                        // the page as it is now, before each notice; one dropped by a full
                        // stream is made good by the next (a page reads the whole list)
                        let hears = crate::needs::push::may_hear(&c, pairing.as_deref()).await;
                        if !hears {
                            needs_rx = None;
                            drop(needs_listening.take());
                        } else if let Some(n) = n {
                            let _ = tx.try_send(Ok(crate::consent_pending::sse(&n)));
                        }
                    }
                    g = next_grew(&mut grew) => {
                        let Some((sid, last, seg)) = g else { continue };
                        let wanted = only.as_deref().is_none_or(|o| {
                            o == sid || o == crate::session_output::aggregate_id(&sid)
                        });
                        // a full stream drops the notice, never the stream (the page reads lines
                        // from the output route anyway)
                        if wanted {
                            let _ = tx.try_send(Ok(sse_grew(&sid, last, seg)));
                        }
                    }
                }
            }
        }
    });
    Sse::new(Rx(rx)).into_response()
}

/// The next pushed seat fact ([`crate::seat_watch`]); `None` when one was missed, and never
/// when the stream is not a built-in page's (it then never answers).
async fn next_watch(
    rx: &mut Option<tokio::sync::broadcast::Receiver<serde_json::Value>>,
) -> Option<serde_json::Value> {
    match rx {
        Some(r) => match r.recv().await {
            Ok(f) => Some(f),
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => None,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                *rx = None;
                None
            }
        },
        None => std::future::pending().await,
    }
}

/// The next grew notice; `None` when one was missed (the stream fell behind) and never when there
/// is no notice channel (it then never answers).
async fn next_grew(
    rx: &mut Option<tokio::sync::broadcast::Receiver<(String, i64, u32)>>,
) -> Option<(String, i64, u32)> {
    match rx {
        Some(r) => match r.recv().await {
            Ok(g) => Some(g),
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => None,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                *rx = None;
                None
            }
        },
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session tells it grew at most once per GREW_EVERY; another session is not held up by it.
    #[test]
    fn grew_is_told_at_most_twice_a_second_per_session() {
        let t0 = std::time::Instant::now();
        assert!(grew_due("s_grew_a", t0));
        assert!(
            !grew_due("s_grew_a", t0 + std::time::Duration::from_millis(100)),
            "reason: grew_not_bounded"
        );
        assert!(grew_due(
            "s_grew_b",
            t0 + std::time::Duration::from_millis(100)
        ));
        assert!(
            grew_due("s_grew_a", t0 + GREW_EVERY),
            "reason: grew_never_again"
        );
    }

    /// A reconnect resumes after the id it last saw; the header wins over the query.
    #[test]
    fn a_reconnect_starts_after_the_last_id_it_saw() {
        let mut h = HeaderMap::new();
        assert_eq!(start_at(&h, None), 0);
        assert_eq!(start_at(&h, Some(7)), 7);
        assert_eq!(start_at(&h, Some(-3)), 0);
        h.insert("last-event-id", "42".parse().unwrap());
        assert_eq!(start_at(&h, Some(7)), 42);
    }

    /// b58db 12-16: `types=` keeps those types, stored or pushed; one naming only pushed types
    /// reads no stored event; a name the events read refuses is refused.
    #[test]
    fn a_stream_sends_only_the_types_it_named() {
        let all = Kinds::of(None).unwrap();
        assert!(all.wants("seat.opened") && all.wants(GREW_TYPE) && all.reads_store());
        let watch = Kinds::of(Some("seat.watch")).unwrap();
        assert!(watch.wants("seat.watch"), "reason: named_type_dropped");
        assert!(
            !watch.wants("seat.opened") && !watch.wants(GREW_TYPE),
            "reason: other_type_sent"
        );
        assert!(!watch.reads_store(), "reason: pushed_only_reads_store");
        let both = Kinds::of(Some("seat.watch,seat.opened")).unwrap();
        assert!(both.reads_store(), "reason: stored_type_not_read");
        assert!(both.wants("seat.opened") && !both.wants("seat.closed"));
        assert!(
            Kinds::of(Some("Seat.Watch")).is_none(),
            "reason: bad_types_taken"
        );
        assert!(Kinds::of(Some("")).is_none(), "reason: bad_types_taken");
        // 待決收齊: a stream of every type asked for nothing by name
        assert!(watch.names("seat.watch") && !watch.names("seat.opened"));
        assert!(!all.names("seat.watch"), "reason: every_type_is_named");
        // the pushed ones are only listened to when named
        let src = include_str!("events_push.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        assert!(
            code.contains(concat!(".filter(|_| kinds.wants(", "GREW_TYPE))"))
                && code.contains(concat!("if kinds.wants(crate::seat_watch::", "EVENT)")),
            "reason: unnamed_pushed_type_listened"
        );
    }

    /// N1: at most STREAMS_MAX open at once; one closing frees its place.
    #[test]
    fn open_streams_are_capped() {
        let held: Vec<Slot> = (0..STREAMS_MAX).map_while(|_| Slot::take()).collect();
        assert_eq!(held.len(), STREAMS_MAX);
        assert!(Slot::take().is_none(), "reason: streams_not_capped");
        drop(held);
        assert!(Slot::take().is_some());
    }
}
