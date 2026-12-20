//! r46 DESIGN-msg-need-wake r2 §1 A5 (afb95 REVIEW-r46-msg-need-wake L2): a work order read and
//! then left four hours.
//!
//! - A seat's act `message_wait {message_id, expected_revision, who}` (MCP `seat_wait`): the seat
//!   says what it waits for on a letter it has read. The letter stays read (never closed): it
//!   writes `wait {text, who, at}` (aib-dmq's own `wait.text`, so [`aib_dmq::view::wait_stale`]
//!   and [`aib_dmq::view::wait_overdue`] read it as the 1.x queue did).
//! - [`wait_cards`]: an `order` / `pipeline` letter read and untouched past aib-dmq's four hours
//!   is a slot-4 card per letter: 「派工讀了 4 小時沒動」, or, when the seat said what it waits
//!   for, 「它說在等 <who>(席自己說的)」 (L2: a seat's own words, never "dealt with"). The
//!   cards are made when the page reads the slots: no timer.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use aib_store::{MessageRow, Updated};

use crate::api::AppState;
use crate::seat_input::refuse_code as refuse;
use crate::slots::Card;

pub const WAIT: &str = "message_wait";

/// The longest `who` a seat may write (characters).
pub const WHO_MAX: usize = 120;

/// The kinds whose letter is a card when left (the work orders, as A4 closes them).
pub const WATCHED_KINDS: [&str; 2] = ["order", "pipeline"];

/// `who` as written: one line, 1 to [`WHO_MAX`] characters, no control character; else why not.
pub fn who_ok(who: Option<&str>) -> Result<String, &'static str> {
    let w = who.map(str::trim).unwrap_or("");
    if w.is_empty() {
        return Err("who_missing");
    }
    if w.chars().count() > WHO_MAX {
        return Err("who_too_long");
    }
    if w.chars().any(char::is_control) {
        return Err("who_not_one_line");
    }
    Ok(w.to_owned())
}

/// The letter's item once the seat said it waits for `who` at `now` (pure); `None` when it is not
/// a read letter (only a letter it has read is waited on; the status never moves).
pub fn waited_item(item: &Map<String, Value>, who: &str, now: i64) -> Option<Map<String, Value>> {
    if item.get("status").and_then(Value::as_str) != Some("read") {
        return None;
    }
    let mut it = item.clone();
    it.insert("wait".into(), json!({"text": who, "who": who, "at": now}));
    Some(it)
}

/// `message_wait` for the receiver `me` (`seat:<seat id>`).
pub async fn wait_as(st: AppState, me: String, body: Value) -> Response {
    let Some(id) = body
        .get("message_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, message_id, expected_revision, who}",
        );
    };
    let Some(seen) = body.get("expected_revision").and_then(Value::as_i64) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "expected_revision is the revision you saw",
        );
    };
    let who = match who_ok(body.get("who").and_then(Value::as_str)) {
        Ok(w) => w,
        Err(code) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                code,
                "who is one line of what you wait for, at most 120 characters",
            )
        }
    };
    let (db, i) = (st.messages.clone(), id.clone());
    let row = match tokio::task::spawn_blocking(move || db.get(&i)).await {
        Ok(Ok(Some(r))) if r.to_key == me => r,
        Ok(Ok(_)) => {
            return refuse(
                StatusCode::NOT_FOUND,
                "message_not_found",
                "no such message to you",
            )
        }
        _ => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "messages not read",
            )
        }
    };
    if row.rev != seen {
        return refuse(
            StatusCode::CONFLICT,
            "revision_mismatch",
            "the letter changed since you saw it: run seat_inbox again",
        );
    }
    let Some(item) = waited_item(&row.item, &who, unix_now()) else {
        return refuse(
            StatusCode::CONFLICT,
            "not_read",
            "only a letter you have read and not closed is waited on",
        );
    };
    let (db, stamp) = (st.messages.clone(), crate::sessions::now_rfc3339());
    let after =
        match tokio::task::spawn_blocking(move || db.update(&id, row.rev, item, &stamp)).await {
            Ok(Ok(Updated::Done(a))) => *a,
            Ok(Ok(Updated::Stale(_))) => {
                return refuse(
                    StatusCode::CONFLICT,
                    "revision_mismatch",
                    "the letter changed since you saw it: run seat_inbox again",
                )
            }
            Ok(Ok(Updated::Missing)) => {
                return refuse(
                    StatusCode::NOT_FOUND,
                    "message_not_found",
                    "no such message",
                )
            }
            _ => {
                return refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "message not written",
                )
            }
        };
    crate::messages::journal(
        st.store.clone(),
        st.messages.clone(),
        "message.wait",
        json!({ "by": me }),
        vec![after.clone()],
    )
    .await;
    Json(json!({ "message": crate::messages::object(&after, &me, true) })).into_response()
}

/// A work order to a seat read and untouched past aib-dmq's four hours: one slot-4 card each,
/// card id `mailwait:<seat>:<message id>`.
pub fn wait_cards(rows: &[MessageRow], now: i64) -> Vec<Card> {
    rows.iter()
        .filter_map(|r| {
            let seat = r.to_key.strip_prefix("seat:")?;
            let kind = r
                .item
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("other");
            if !WATCHED_KINDS.contains(&kind) {
                return None;
            }
            let v = Value::Object(r.item.clone());
            let said = if aib_dmq::view::wait_overdue(&v, now) {
                let who = r.item["wait"]["text"].as_str().unwrap_or("");
                format!("它說在等 {who}(席自己說的)")
            } else if aib_dmq::view::wait_stale(&v, now) {
                "派工讀了 4 小時沒動".to_owned()
            } else {
                return None;
            };
            let at = aib_dmq::view::touched_at(&v)?;
            Some(Card {
                card_id: format!("mailwait:{seat}:{}", r.message_id),
                slot: 4,
                name: crate::slots::NAMES[3],
                kind: "message.wait_stale".into(),
                seat_id: Some(seat.to_owned()),
                session_id: None,
                at: crate::sessions::rfc3339_of_unix(at),
                global_seq: None,
                item: Some(said),
                why: None,
                pct: None,
                card: None,
                rec: None,
                state: Some("讀了超過 4 小時，沒有結、也沒有新的動作".into()),
                src: r.from_key.strip_prefix("seat:").map(str::to_owned),
                tag: None,
                open: Some(json!({"thread_id": r.thread_id, "message_id": r.message_id})),
                actions: crate::slots::actions(4),
            })
        })
        .collect()
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const H4: i64 = aib_dmq::view::STALE_WAIT_S;

    fn row(kind: &str, status: &str, read_at: i64) -> MessageRow {
        let mut r = crate::seat_send::queued_row(
            "seat_aaaaaaaaaaaaaaaa",
            "seat_bbbbbbbbbbbbbbbb",
            Some("safe"),
            "x",
            "s",
        )
        .unwrap();
        r.item.insert("kind".into(), json!(kind));
        r.item.insert("status".into(), json!(status));
        r.item.insert("read_at".into(), json!(read_at));
        r
    }

    /// L2: a seat writes what it waits for on a letter it read; the letter stays read.
    #[test]
    fn a_wait_is_written_on_a_read_letter_only_and_never_closes_it() {
        let r = row("order", "read", NOW - 60);
        let it = waited_item(&r.item, "001c4 的收據", NOW).unwrap();
        assert_eq!(it["status"], "read", "reason: wait_moved_the_status");
        assert_eq!(it["wait"]["text"], "001c4 的收據");
        assert_eq!(it["wait"]["at"], NOW);
        for s in ["queued", "delivered", "done", "archived", "hold_human"] {
            assert!(
                waited_item(&row("order", s, NOW).item, "x", NOW).is_none(),
                "reason: waited_on_{s}"
            );
        }
        assert_eq!(who_ok(Some("  ")), Err("who_missing"));
        assert_eq!(who_ok(None), Err("who_missing"));
        assert_eq!(who_ok(Some("a\nb")), Err("who_not_one_line"));
        assert_eq!(
            who_ok(Some(&"字".repeat(WHO_MAX))).unwrap().chars().count(),
            WHO_MAX
        );
        assert_eq!(who_ok(Some(&"字".repeat(WHO_MAX + 1))), Err("who_too_long"));
    }

    /// MN8: a work order read 4 h ago and untouched is a card, not a moment before; a seat's
    /// wait changes the words (its own, never "dealt with"); another kind is never a card.
    #[test]
    fn a_work_order_left_four_hours_is_a_card_and_a_wait_changes_its_words() {
        assert!(
            wait_cards(&[row("order", "read", NOW - H4)], NOW).is_empty(),
            "reason: card_before_four_hours"
        );
        let c = wait_cards(&[row("order", "read", NOW - H4 - 1)], NOW);
        assert_eq!(c.len(), 1, "reason: no_card_at_four_hours");
        assert_eq!(c[0].slot, 4);
        assert_eq!(c[0].item.as_deref(), Some("派工讀了 4 小時沒動"));
        assert!(c[0].card_id.starts_with("mailwait:seat_bbbbbbbbbbbbbbbb:"));
        // the seat said what it waits for, and that is 4 h old too
        let mut r = row("pipeline", "read", NOW - H4 - 100);
        r.item = waited_item(&r.item, "afb95 審稿", NOW - H4 - 1).unwrap();
        let c = wait_cards(&[r.clone()], NOW);
        assert_eq!(c.len(), 1, "reason: waited_order_hidden");
        assert_eq!(
            c[0].item.as_deref(),
            Some("它說在等 afb95 審稿(席自己說的)")
        );
        // a fresh wait puts the card off: the seat touched it
        r.item = waited_item(&r.item, "afb95 審稿", NOW - 60).unwrap();
        assert!(
            wait_cards(&[r], NOW).is_empty(),
            "reason: fresh_wait_still_a_card"
        );
        for k in ["other", "notice", "rule"] {
            assert!(
                wait_cards(&[row(k, "read", NOW - H4 - 1)], NOW).is_empty(),
                "reason: card_for_{k}"
            );
        }
        assert!(
            wait_cards(&[row("order", "delivered", NOW - H4 - 1)], NOW).is_empty(),
            "reason: card_for_unread"
        );
    }
}
