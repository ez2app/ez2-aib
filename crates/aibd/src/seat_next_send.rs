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
//! - **At most [`AUTO_LIMIT`] in a row** (afb95 REVIEW-pr947 L2, 5b560 12-08): aibd counts the
//!   steps it sent back to one seat since a person last typed to it; at [`AUTO_LIMIT`] it sends
//!   no more (`next_auto_limit`, the card stays: 「已連續自動 5 次，等你按」) until a person types
//!   anything to that seat ([`crate::seat_send::person_spoke`]). The count is in aibd's memory
//!   (as the seat-to-seat rounds): it keeps a seat from going round by itself and spending, it
//!   is no security line. The same step answered again (`again`) is not counted.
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

/// Steps sent back to one seat in a row with no person typing to it, before aibd stops sending.
pub const AUTO_LIMIT: u32 = 5;

/// Consecutive steps sent back per seat since a person last typed to it.
#[derive(Debug, Default)]
pub struct AutoRuns(std::collections::HashMap<String, u32>);

impl AutoRuns {
    /// How many in a row for `seat`.
    pub fn runs(&self, seat: &str) -> u32 {
        self.0.get(seat).copied().unwrap_or(0)
    }
    /// Whether aibd stops sending `seat` its steps until a person types.
    pub fn held(&self, seat: &str) -> bool {
        self.runs(seat) >= AUTO_LIMIT
    }
    /// One more step sent (a new message, not the same one answered again).
    pub fn sent(&mut self, seat: &str) {
        *self.0.entry(seat.to_owned()).or_insert(0) += 1;
    }
    /// A person typed to `seat`: it counts from 0 again.
    pub fn person_spoke(&mut self, seat: &str) {
        self.0.remove(seat);
    }
}

static AUTO: std::sync::LazyLock<std::sync::Mutex<AutoRuns>> =
    std::sync::LazyLock::new(Default::default);

fn auto() -> std::sync::MutexGuard<'static, AutoRuns> {
    AUTO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `seat` is held: [`AUTO_LIMIT`] steps sent in a row, no person since.
pub fn auto_held(seat: &str) -> bool {
    auto().held(seat)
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

/// The send itself (the page's act): [`check`] on the board now, then at most [`AUTO_LIMIT`] in a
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
    // afb95 L2: held at AUTO_LIMIT; a step already sent (a second tab) is still answered again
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
    let (status, words) = match code {
        "next_sha256" => (StatusCode::BAD_REQUEST, "next_sha256 must be 64 lowercase hex"),
        "next_needs_person" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "the next step asks a person for something: it stays on the card, it is not sent",
        ),
        "seat_not_found" => (StatusCode::NOT_FOUND, "no such seat"),
        "next_auto_limit" => (
            StatusCode::CONFLICT,
            "已連續自動 5 次，等你按: the seat's steps were sent back 5 times in a row with no person typing to it; it stays on the card until a person types to that seat",
        ),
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
        for i in 0..AUTO_LIMIT {
            assert!(!a.held("s1"), "reason: held_after_{i}");
            a.sent("s1");
        }
        assert!(a.held("s1"), "reason: sixth_not_held");
        assert!(!a.held("s2"), "reason: other_seat_held");
        a.person_spoke("s2");
        assert!(a.held("s1"), "reason: other_seats_person_freed_it");
        a.person_spoke("s1");
        assert_eq!(a.runs("s1"), 0, "reason: person_did_not_reset");
        assert!(!a.held("s1"));
        assert_eq!(AUTO_LIMIT, 5);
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
