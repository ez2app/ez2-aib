//! 浮動訊息 aibd 側 (5b560 12-08; Andy 12-08 「不是所有的問題都丟給用戶」): a seat that hands the
//! turn back writes its own next step in its status line ([`crate::seat_now`] `next`); the
//! built-in page's notice card shows it ("AIB 會送給 @席:…"), counts 15 s and asks aibd to send it:
//!
//! `POST /api/v1/act {"type":"seat_next_send","seat_id":…,"next_sha256":<sha256 of the next the page saw>}`
//!
//! - **Who**: a confirmed pairing on the built-in page; not a user folder page (it never reads the
//!   words), not a pairing carried over an update. A seat token has no such act (a seat's acts are
//!   dispatched by `seat_now::act` and friends; this type is not one of them), so a seat cannot
//!   make aibd send itself or another seat anything.
//! - **aibd reads the line now** ([`check`]), the page only names it by hash: the seat has a
//!   `next`; it is not `busy` or `decide` (it moved on, or waits for the person); the line was
//!   written at most [`FRESH_S`] ago; SHA-256 of aibd's own text equals `next_sha256` (the step
//!   the page showed is the step sent, not a newer one); and the step does not ask a person for
//!   something ([`needs_person`], a word list: a hint for the card, not a line of defence;
//!   afb95 REVIEW-pr947 N1): a step with one of those words stays on the card, it is not sent.
//! - **A limit in a row, off unless set** (afb95 REVIEW-pr947 L2; Andy 12-08 16:5x 「要的就是讓
//!   AI 一直持續開發，設了五次就要能設開關可以關閉」): aibd counts the steps it sent back to one
//!   seat since a person last typed to it ([`AutoRuns`]). The whole machine's `next_auto_limit`
//!   ([`limit`]) decides: `0` = off, no limit (the default); `n` = after `n` in a row it sends no
//!   more (`next_auto_limit`, the card stays: 「已連續自動 n 次，等你按」) until a person types
//!   anything to that seat ([`crate::seat_send::person_spoke`]). Setting the limit (any value)
//!   starts every seat's count at 0: a limit counts from when it is set, it does not stop a
//!   seat already running at once (5b560 12-08). The count is in
//!   aibd's memory (as the seat-to-seat rounds): it keeps a seat from going round by itself and
//!   spending, it is no security line. The same step answered again (`again`) is not counted.
//! - **The limit** is `<data>/next-auto-limit.json` (`aib-next-auto-limit/v1`, [`LIMIT_FILE`]),
//!   read at start ([`load_limit`]) and moved by the built-in page in this pairing only
//!   (`{"type":"next_auto_set","limit":0..=99}`; `{"type":"next_auto_status"}` reads it): a new
//!   value is in force for the next send and the next `/now` (no restart). A link, a file over
//!   4096 bytes, another shape or a number over [`LIMIT_MAX`] reads as `0`.
//! - **Sent** through [`crate::seat_send::next_send`] (aeb5c REVIEW-nextsend L1): from
//!   `system:next` with its own marker ([`crate::seat_send::NEXT_MARKER`]: the seat's own step sent
//!   back, not a person, not another seat, not the 自動推進's work order), never marked a work
//!   order, the seat-to-seat rule of the seat's own mode; keyed by
//!   `send_key = next:<seat_id>:<sha256>:<unix time the line was written>`: two tabs or two
//!   machines counting the same card send it once (the second answers the first message,
//!   `again: true`); the same words written again later are a new step (aeb5c N3).
//! - Journals `seat.next_sent {seat_id, sha256, len, message_id, state, again, by}`: never the words.

use crate::api::AppState;
use crate::guard::request_id;
use crate::seat_now::Now;
use aib_store::NewEvent;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::Path;

pub const KIND: &str = "seat_next_send";
/// A next step written longer ago than this (seconds) is not sent: the page counts 15 s after
/// the seat hands the turn back, so an old one is a card left open, not this step.
pub const FRESH_S: i64 = 30 * 60;

/// Words that make a next step a person's (the store's person words, then what a step for the
/// person says): such a step is shown, never sent to the seat as its own work.
pub const PERSON_EXTRA: [&str; 10] = [
    "使用者",
    "用戶",
    "主人",
    "密碼",
    "PIN",
    "請你",
    "你來",
    "按單",
    "簽核",
    "人工",
];

/// Whether a next step asks a person for something ([`aib_store::PERSON_WORDS`] + [`PERSON_EXTRA`]).
pub fn needs_person(next: &str) -> bool {
    aib_store::PERSON_WORDS
        .iter()
        .chain(PERSON_EXTRA.iter())
        .any(|w| next.contains(w))
}

/// `next_auto_limit` when nothing set it: 0 = off, no limit (Andy 12-08 16:5x).
pub const LIMIT_DEFAULT: u32 = 0;
/// The largest limit the page may set.
pub const LIMIT_MAX: u32 = 99;
/// The page's acts: set the limit, read it.
pub const LIMIT_SET: &str = "next_auto_set";
pub const LIMIT_STATUS: &str = "next_auto_status";
pub const LIMIT_FILE: &str = "next-auto-limit.json";
pub const LIMIT_SCHEMA: &str = "aib-next-auto-limit/v1";

static LIMIT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(LIMIT_DEFAULT);

/// The limit in force now (0 = off).
pub fn limit() -> u32 {
    LIMIT.load(std::sync::atomic::Ordering::SeqCst)
}

fn set_limit(n: u32) {
    LIMIT.store(n, std::sync::atomic::Ordering::SeqCst);
}

/// The limit written in `data`, `None` when there is no file; a link, a file over 4096 bytes,
/// another shape or a number over [`LIMIT_MAX`] is `Some(0)` (off).
pub fn read_limit(data: &Path) -> Option<u32> {
    let file = data.join(LIMIT_FILE);
    let m = std::fs::symlink_metadata(&file).ok()?;
    if !m.is_file() || m.len() > 4096 {
        return Some(0);
    }
    let v: Option<Value> = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let n = v
        .filter(|v| v["schema"] == LIMIT_SCHEMA)
        .and_then(|v| v["limit"].as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n <= LIMIT_MAX);
    Some(n.unwrap_or(0))
}

/// At start (server.rs): the limit written in `data`, when there is one.
pub fn load_limit(data: &Path) {
    if let Some(n) = read_limit(data) {
        set_limit(n);
    }
}

/// Write the limit in `data` (not through a link).
pub fn write_limit(data: &Path, n: u32, by: &str, at: u64) -> Result<(), &'static str> {
    let file = data.join(LIMIT_FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| !m.is_file()) {
        return Err("next_auto_limit_store");
    }
    let body = serde_json::to_vec(&json!({"schema": LIMIT_SCHEMA, "limit": n, "by": by, "at": at}))
        .map_err(|_| "next_auto_limit_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "next_auto_limit_store")
}

/// `{type, limit}` of a set body: a whole number 0..=[`LIMIT_MAX`], nothing else taken.
pub fn parse_limit(body: &Value) -> Option<u32> {
    let o = body.as_object()?;
    if o.keys().any(|k| !matches!(k.as_str(), "type" | "limit")) {
        return None;
    }
    let n = u32::try_from(o.get("limit")?.as_u64()?).ok()?;
    (n <= LIMIT_MAX).then_some(n)
}

/// Consecutive steps sent back per seat since a person last typed to it.
#[derive(Debug, Default)]
pub struct AutoRuns(std::collections::HashMap<String, u32>);

impl AutoRuns {
    /// How many in a row for `seat`.
    pub fn runs(&self, seat: &str) -> u32 {
        self.0.get(seat).copied().unwrap_or(0)
    }
    /// Whether aibd stops sending `seat` its steps until a person types, under `limit`
    /// (0 = off: never).
    pub fn held(&self, seat: &str, limit: u32) -> bool {
        limit != 0 && self.runs(seat) >= limit
    }
    /// One more step sent (a new message, not the same one answered again).
    pub fn sent(&mut self, seat: &str) {
        *self.0.entry(seat.to_owned()).or_insert(0) += 1;
    }
    /// A person typed to `seat`: it counts from 0 again.
    pub fn person_spoke(&mut self, seat: &str) {
        self.0.remove(seat);
    }
    /// The limit was set: every seat counts from 0 again.
    pub fn restart(&mut self) {
        self.0.clear();
    }
}

static AUTO: std::sync::LazyLock<std::sync::Mutex<AutoRuns>> =
    std::sync::LazyLock::new(Default::default);

fn auto() -> std::sync::MutexGuard<'static, AutoRuns> {
    AUTO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `seat` is held: [`limit`] steps sent in a row, no person since (never when off).
pub fn auto_held(seat: &str) -> bool {
    auto().held(seat, limit())
}

/// A person typed to `seat` (called from [`crate::seat_send::person_spoke`]).
pub fn person_spoke(seat: &str) {
    auto().person_spoke(seat);
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The seat's line now ⇒ the step to send, or why not. Pure: `now_unix` is the clock.
pub fn check(line: Option<&Now>, next_sha256: &str, now_unix: i64) -> Result<String, &'static str> {
    if !is_sha256(next_sha256) {
        return Err("next_sha256");
    }
    let Some(n) = line else {
        return Err("no_line");
    };
    let Some(next) = n.next.as_deref() else {
        return Err("no_next");
    };
    if matches!(n.state, "busy" | "decide") {
        return Err("seat_not_waiting");
    }
    let fresh = crate::revive::unix_of(&n.updated_at).is_some_and(|w| now_unix - w <= FRESH_S);
    if !fresh {
        return Err("next_expired");
    }
    if crate::seat_now::sha(next) != next_sha256 {
        return Err("next_changed");
    }
    if needs_person(next) {
        return Err("next_needs_person");
    }
    Ok(next.to_owned())
}

/// What [`send`] did, or why it did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    Done(crate::seat_send::SystemSent),
    Refused(&'static str),
}

/// The send itself (the page's act): [`check`] on the board now, then at most [`limit`] in a
/// row ([`AutoRuns`]), then [`crate::seat_send::next_send`] with
/// `send_key = next:<seat_id>:<sha256>:<written>`.
pub async fn send(st: &AppState, seat_id: &str, next_sha256: &str, now_unix: i64) -> Sent {
    let line = crate::seat_now::board().get(seat_id);
    let next = match check(line.as_ref(), next_sha256, now_unix) {
        Ok(n) => n,
        Err(c) => return Sent::Refused(c),
    };
    // aeb5c N3: the same words written again later are a new step (the time the seat wrote
    // its line is in the key); two tabs counting the same card still send once
    let written = line
        .as_ref()
        .and_then(|n| crate::revive::unix_of(&n.updated_at))
        .unwrap_or(0);
    let key = format!("next:{seat_id}:{next_sha256}:{written}");
    // afb95 L2: held at the limit (never when off); a step already sent (a second tab) is still answered again
    if auto_held(seat_id) {
        return match crate::seat_send::next_sent_before(st, &key).await {
            Some(s) => Sent::Done(s),
            None => Sent::Refused("next_auto_limit"),
        };
    }
    match crate::seat_send::next_send(st, seat_id, &next, &key).await {
        Ok(s) => {
            if !s.again {
                auto().sent(seat_id);
            }
            Sent::Done(s)
        }
        Err(c) => Sent::Refused(c),
    }
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// The status and words for a refused code.
fn refused(code: &'static str) -> Response {
    let held;
    let (status, words) = match code {
        "next_sha256" => (StatusCode::BAD_REQUEST, "next_sha256 must be 64 lowercase hex"),
        "next_needs_person" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "the next step asks a person for something: it stays on the card, it is not sent",
        ),
        "seat_not_found" => (StatusCode::NOT_FOUND, "no such seat"),
        "next_auto_limit" => {
            let n = limit();
            held = format!("已連續自動 {n} 次，等你按: the seat's steps were sent back {n} times in a row with no person typing to it; it stays on the card until a person types to that seat");
            (StatusCode::CONFLICT, held.as_str())
        }
        "internal" | "message_not_stored" => {
            (StatusCode::INTERNAL_SERVER_ERROR, "the step was not stored")
        }
        _ => (
            StatusCode::CONFLICT,
            "the seat's next step is not the one the page saw (gone, changed, too old, or the seat is busy / waits for the person), or the seat takes no input now",
        ),
    };
    refuse(status, code, words)
}

/// The act (dispatched from `seat_input::act` for a confirmed page).
pub async fn act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    if crate::seat_input::held_as_user_page(&page).await {
        return refuse(
            StatusCode::FORBIDDEN,
            "seat_next_send_built_in_page_only",
            "a seat's next step is sent from the built-in page only",
        );
    }
    if page.carried {
        return refuse(
            StatusCode::FORBIDDEN,
            "carried_pair_read_and_safe_only",
            "a pairing carried over an update sends no next step; pair again",
        );
    }
    let fields_ok = body.as_object().is_some_and(|o| {
        o.keys()
            .all(|k| matches!(k.as_str(), "type" | "seat_id" | "next_sha256"))
    });
    let s = |k: &str| body.get(k).and_then(Value::as_str);
    let (Some(seat_id), Some(given)) = (s("seat_id"), s("next_sha256")) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, seat_id, next_sha256}",
        );
    };
    if !fields_ok || !crate::assign::seat_id_ok(seat_id) {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, seat_id, next_sha256}",
        );
    }
    let now_unix = i64::try_from(crate::pair_carry::now_unix()).unwrap_or(i64::MAX);
    let sent = match send(&st, seat_id, given, now_unix).await {
        Sent::Done(s) => s,
        Sent::Refused(c) => return refused(c),
    };
    let len = crate::seat_now::board()
        .get(seat_id)
        .and_then(|n| n.next)
        .map_or(0, |n| n.chars().count());
    journal(
        &st,
        json!({"seat_id": seat_id, "sha256": given, "len": len, "message_id": sent.message_id,
            "state": sent.state, "again": sent.again,
            "by": format!("page:{}", hex8(&page.digest))}),
    )
    .await;
    Json(
        json!({"seat_id": seat_id, "message_id": sent.message_id, "state": sent.state,
        "again": sent.again}),
    )
    .into_response()
}

/// `next_auto_set` / `next_auto_status` (dispatched from `seat_input::act`): the built-in page in
/// this pairing only, as the dispatch switch.
pub async fn limit_act(
    st: AppState,
    page: crate::pairing::PageAccess,
    kind: &str,
    body: Value,
) -> Response {
    if crate::seat_input::held_as_user_page(&page).await || page.carried {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "next_auto_limit is set from the built-in page in this pairing only",
        );
    }
    let by = format!("page:{}", hex8(&page.digest));
    if kind == LIMIT_STATUS {
        let n = limit();
        return Json(json!({"limit": n, "on": n != 0, "max": LIMIT_MAX})).into_response();
    }
    let Some(n) = parse_limit(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, limit: 0..=99} (0 = off)",
        );
    };
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "next_auto_limit_off",
            "aibd has no data folder for the limit here",
        );
    };
    let at = crate::pair_carry::now_unix();
    let who = by.clone();
    let wrote = tokio::task::spawn_blocking(move || write_limit(&data, n, &who, at)).await;
    if !matches!(wrote, Ok(Ok(()))) {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the limit could not be written",
        );
    }
    // in force for the next send, no restart (by its whole path: knife NQ27 anchors this line)
    crate::seat_next_send::set_limit(n);
    // 5b560 12-08: a limit counts from when it is set
    auto().restart();
    crate::seats::side_event(
        &st,
        LIMIT_SET,
        "seat.next_auto_limit",
        json!({"limit": n, "by": by}),
    )
    .await;
    Json(json!({"done": true, "limit": n, "on": n != 0, "at": at})).into_response()
}

fn hex8(b: &[u8]) -> String {
    b.iter().take(8).map(|x| format!("{x:02x}")).collect()
}

async fn journal(st: &AppState, payload: Value) {
    let Ok(event_id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let event = NewEvent {
        event_id: event_id.clone(),
        aggregate_type: "seat_now".into(),
        aggregate_id: event_id,
        sequence: 1,
        event_type: "seat.next_sent".into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload,
    };
    let store = st.store.clone();
    let _ = tokio::task::spawn_blocking(move || store.append(vec![event])).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "2026-12-08T05:00:00.000Z";

    fn line(state: &'static str, next: Option<&str>) -> Now {
        Now {
            item: "x".into(),
            done: 2,
            total: 2,
            state,
            track: Some(80),
            why: None,
            idea: Some("給人看的".into()),
            next: next.map(Into::into),
            options: None,
            updated_at: AT.into(),
        }
    }

    fn at() -> i64 {
        crate::revive::unix_of(AT).unwrap_or(0)
    }

    #[test]
    fn the_step_the_page_saw_is_the_step_sent() {
        let n = line("reply", Some("跑 kcall2 全套"));
        let h = crate::seat_now::sha("跑 kcall2 全套");
        assert_eq!(
            check(Some(&n), &h, at() + 15),
            Ok("跑 kcall2 全套".into()),
            "reason: fresh_step_refused"
        );
        // the page hashed a trimmed or changed text: not sent
        let other = crate::seat_now::sha("跑 kcall2 全套 ");
        assert_eq!(check(Some(&n), &other, at()), Err("next_changed"));
        assert_eq!(check(Some(&n), "ABC", at()), Err("next_sha256"));
        assert_eq!(check(Some(&n), &h.to_uppercase(), at()), Err("next_sha256"));
    }

    #[test]
    fn a_seat_that_moved_on_or_waits_for_the_person_gets_nothing() {
        let h = crate::seat_now::sha("下一步");
        for s in ["busy", "decide"] {
            assert_eq!(
                check(Some(&line(s, Some("下一步"))), &h, at()),
                Err("seat_not_waiting"),
                "reason: sent_while_{s}"
            );
        }
        assert_eq!(check(Some(&line("reply", None)), &h, at()), Err("no_next"));
        assert_eq!(check(None, &h, at()), Err("no_line"));
        // idea is never a next step
        let idea = crate::seat_now::sha("給人看的");
        assert_eq!(
            check(Some(&line("reply", None)), &idea, at()),
            Err("no_next")
        );
    }

    #[test]
    fn an_old_step_is_not_sent() {
        let n = line("reply", Some("下一步"));
        let h = crate::seat_now::sha("下一步");
        assert!(
            check(Some(&n), &h, at() + FRESH_S).is_ok(),
            "reason: edge_refused"
        );
        assert_eq!(check(Some(&n), &h, at() + FRESH_S + 1), Err("next_expired"));
        let mut bad = n.clone();
        bad.updated_at = "yesterday".into();
        assert_eq!(check(Some(&bad), &h, at()), Err("next_expired"));
    }

    #[test]
    fn five_in_a_row_then_held_until_a_person_types() {
        let mut a = AutoRuns::default();
        for i in 0..5 {
            assert!(!a.held("s1", 5), "reason: held_after_{i}");
            a.sent("s1");
        }
        assert!(a.held("s1", 5), "reason: sixth_not_held");
        assert!(!a.held("s2", 5), "reason: other_seat_held");
        a.person_spoke("s2");
        assert!(a.held("s1", 5), "reason: other_seats_person_freed_it");
        a.person_spoke("s1");
        assert_eq!(a.runs("s1"), 0, "reason: person_did_not_reset");
        assert!(!a.held("s1", 5));
        a.sent("s1");
        a.sent("s2");
        a.restart();
        assert_eq!(
            (a.runs("s1"), a.runs("s2")),
            (0, 0),
            "reason: set_did_not_restart"
        );
    }

    /// Andy 12-08 16:5x: 0 = off, never held however many in a row; a limit set later holds a
    /// seat already past it, and 1 holds after one.
    #[test]
    fn off_is_never_held_and_a_limit_holds_at_its_number() {
        let mut a = AutoRuns::default();
        for i in 0..50 {
            assert!(!a.held("s1", 0), "reason: held_while_off_{i}");
            a.sent("s1");
        }
        assert!(a.held("s1", 5), "reason: past_limit_not_held");
        assert!(a.held("s1", 50), "reason: at_limit_not_held");
        assert!(!a.held("s1", 51), "reason: under_limit_held");
        let mut b = AutoRuns::default();
        assert!(!b.held("s1", 1), "reason: held_before_any");
        b.sent("s1");
        assert!(b.held("s1", 1), "reason: one_not_held");
        assert_eq!(LIMIT_DEFAULT, 0, "reason: default_not_off");
    }

    /// The limit file: missing ⇒ none (the default stays), a number ⇒ it, anything else ⇒ off.
    #[test]
    fn the_limit_file_reads_a_number_or_off() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_limit(d.path()), None, "reason: missing_read_as_set");
        write_limit(d.path(), 5, "page:t", 1).unwrap();
        assert_eq!(read_limit(d.path()), Some(5), "reason: five_not_read");
        write_limit(d.path(), 0, "page:t", 2).unwrap();
        assert_eq!(read_limit(d.path()), Some(0));
        let f = d.path().join(LIMIT_FILE);
        for bad in [
            json!({"schema": "other/v1", "limit": 5}),
            json!({"schema": LIMIT_SCHEMA, "limit": 100}),
            json!({"schema": LIMIT_SCHEMA, "limit": -1}),
            json!({"schema": LIMIT_SCHEMA, "limit": "5"}),
        ] {
            std::fs::write(&f, bad.to_string()).unwrap();
            assert_eq!(
                read_limit(d.path()),
                Some(0),
                "reason: bad_read_as_set {bad}"
            );
        }
        std::fs::write(&f, json!({"schema": LIMIT_SCHEMA, "limit": 99}).to_string()).unwrap();
        assert_eq!(read_limit(d.path()), Some(99), "reason: max_not_read");
        assert_eq!(
            parse_limit(&json!({"type": LIMIT_SET, "limit": 0})),
            Some(0)
        );
        assert_eq!(
            parse_limit(&json!({"type": LIMIT_SET, "limit": 99})),
            Some(99)
        );
        for bad in [
            json!({"type": LIMIT_SET, "limit": 100}),
            json!({"type": LIMIT_SET, "limit": -1}),
            json!({"type": LIMIT_SET, "limit": 2.5}),
            json!({"type": LIMIT_SET, "limit": "5"}),
            json!({"type": LIMIT_SET}),
            json!({"type": LIMIT_SET, "limit": 5, "seat_id": "x"}),
        ] {
            assert_eq!(parse_limit(&bad), None, "reason: bad_body_taken {bad}");
        }
    }

    #[test]
    fn a_step_for_the_person_stays_on_the_card() {
        for t in [
            "請 Andy 按 CONT 單",
            "等真人確認",
            "請你輸入密碼",
            "用 Touch ID 簽",
            "叫使用者重開",
            "交主人決定",
        ] {
            let h = crate::seat_now::sha(t);
            assert_eq!(
                check(Some(&line("reply", Some(t))), &h, at()),
                Err("next_needs_person"),
                "reason: person_step_sent {t}"
            );
        }
        for t in ["收據綠了就送 aeb5c 審", "跑 clippy --tests 再推側分支"] {
            assert!(!needs_person(t), "reason: seat_step_held {t}");
        }
    }
}
