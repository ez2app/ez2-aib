//! r46 DESIGN-msg-need-wake r2 §1 A3 (afb95 REVIEW §5-2, appendix; 1.x dm_queue.py supersede): a
//! seat's new letter of a working kind (order / rule / pipeline) to a seat supersedes that same
//! sender's earlier live letters of the same kind to the same seat. "The same sender" is the row's
//! own `from_key`, never a name in the letter; the person's letters, another seat's and the
//! system's are never touched.
//!
//! - The new row names the old ones (`supersedes`); each old one names the new (`superseded_by`).
//! - An old letter still queued (not given to the seat yet) is archived as `superseded` (aibd's
//!   move in aib-dmq); one delivered or read keeps its status: the seat has it already.
//! - A letter on hold for the person (`hold_human`) is never superseded (MN11): the person
//!   decides it.
use serde_json::{json, Map, Value};

use aib_dmq::{decide, Decision, Status};
use aib_store::{MessageRow, Updated};

use crate::api::AppState;

/// The kinds a newer letter supersedes.
pub const SUPERSEDE_KINDS: [&str; 3] = ["order", "rule", "pipeline"];

/// The statuses an old letter is superseded in.
pub const LIVE: [&str; 4] = ["queued", "claimed", "delivered", "read"];

/// The rows a new letter `new_id` from `from_key` of `kind` supersedes, out of the receiver's open
/// rows.
pub fn targets<'a>(
    rows: &'a [MessageRow],
    from_key: &str,
    kind: &str,
    new_id: &str,
) -> Vec<&'a MessageRow> {
    if !SUPERSEDE_KINDS.contains(&kind) {
        return Vec::new();
    }
    let s = |r: &MessageRow, k: &str| r.item.get(k).and_then(Value::as_str).map(str::to_owned);
    rows.iter()
        .filter(|r| r.message_id != new_id && r.from_key == from_key)
        .filter(|r| s(r, "sender_kind").as_deref() == Some("seat"))
        .filter(|r| s(r, "kind").as_deref() == Some(kind))
        .filter(|r| s(r, "status").is_some_and(|st| LIVE.contains(&st.as_str())))
        .collect()
}

/// The old row's item once `new_id` supersedes it: marked, and archived when still queued;
/// `None` when it is not live any more (closed, on hold, gone) and stays as it is.
pub fn superseded_item(
    item: &Map<String, Value>,
    new_id: &str,
    at: i64,
) -> Option<Map<String, Value>> {
    let status = item.get("status").and_then(Value::as_str)?;
    if !LIVE.contains(&status) {
        return None;
    }
    let mut it = if status == "queued" {
        let req = aib_dmq::Request {
            seat: "",
            to: Status::Archived,
            actor: Some("system"),
            why: Some("superseded"),
            evidence: None,
            evidence_ref: (None, None),
            expect_status: Some(Status::Queued),
            caller_is_seat: false,
            now: at,
        };
        match decide(item, &req) {
            Decision::Allow(o) => o.item,
            Decision::Refuse { .. } => return None,
        }
    } else {
        item.clone()
    };
    it.insert("superseded_by".into(), json!(new_id));
    it.insert("superseded_at".into(), json!(at));
    Some(it)
}

/// The receiver's open rows that `row` (not stored yet) supersedes. Blocking reads on a thread.
pub async fn before_insert(st: &AppState, row: &MessageRow, kind: &str) -> Vec<MessageRow> {
    if !SUPERSEDE_KINDS.contains(&kind) {
        return Vec::new();
    }
    let (db, key) = (st.messages.clone(), row.to_key.clone());
    let rows = tokio::task::spawn_blocking(move || db.open_to(&key, aib_store::PAGE_MAX))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    targets(&rows, &row.from_key, kind, &row.message_id)
        .into_iter()
        .cloned()
        .collect()
}

/// Mark each old row superseded by `new_id`, at the revision it was read at; one that moved
/// since is left as it is now. The ids written.
pub async fn mark(st: &AppState, old: Vec<MessageRow>, new_id: &str) -> Vec<String> {
    if old.is_empty() {
        return Vec::new();
    }
    let (db, new) = (st.messages.clone(), new_id.to_owned());
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let now = crate::sessions::now_rfc3339();
    let written = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for r in old {
            let Some(item) = superseded_item(&r.item, &new, at) else {
                continue;
            };
            if let Ok(Updated::Done(a)) = db.update(&r.message_id, r.rev, item, &now) {
                out.push(*a);
            }
        }
        out
    })
    .await
    .unwrap_or_default();
    let ids: Vec<String> = written.iter().map(|r| r.message_id.clone()).collect();
    if !written.is_empty() {
        crate::messages::journal(
            st.store.clone(),
            st.messages.clone(),
            "message.superseded",
            json!({"by": new_id}),
            written,
        )
        .await;
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "seat:seat_aaaaaaaaaaaaaaaa";

    fn row(id: &str, from: &str, kind: &str, status: &str, sender: &str) -> MessageRow {
        let mut r = crate::seat_send::queued_row(
            "seat_aaaaaaaaaaaaaaaa",
            "seat_bbbbbbbbbbbbbbbb",
            Some("safe"),
            "x",
            "s",
        )
        .unwrap();
        r.message_id = id.into();
        r.from_key = from.into();
        r.item.insert("id".into(), json!(id));
        r.item.insert("kind".into(), json!(kind));
        r.item.insert("status".into(), json!(status));
        r.item.insert("sender_kind".into(), json!(sender));
        r
    }

    fn ids(v: &[&MessageRow]) -> Vec<String> {
        v.iter().map(|r| r.message_id.clone()).collect()
    }

    /// MN5: the same sender's letter of the same working kind is superseded; another kind, a plain
    /// letter, another sender, the person's letter are not.
    #[test]
    fn only_the_same_senders_letter_of_the_same_working_kind_is_superseded() {
        let rows = [
            row("q_1", A, "order", "delivered", "seat"),
            row("q_2", A, "rule", "delivered", "seat"),
            row(
                "q_3",
                "seat:seat_cccccccccccccccc",
                "order",
                "delivered",
                "seat",
            ),
            row("q_4", A, "order", "read", "human"),
            row("q_5", A, "order", "queued", "seat"),
            row("q_6", A, "other", "delivered", "seat"),
            row("q_7", A, "notice", "delivered", "seat"),
            row("q_new", A, "order", "queued", "seat"),
        ];
        assert_eq!(ids(&targets(&rows, A, "order", "q_new")), ["q_1", "q_5"]);
        assert_eq!(ids(&targets(&rows, A, "rule", "q_new")), ["q_2"]);
        assert!(targets(&rows, A, "other", "q_new").is_empty());
        assert!(targets(&rows, A, "notice", "q_new").is_empty());
    }

    /// MN11: a letter on hold for the person, or one closed, is never superseded.
    #[test]
    fn a_held_or_closed_letter_is_never_superseded() {
        let rows = [
            row("q_1", A, "order", "hold_human", "seat"),
            row("q_2", A, "order", "done", "seat"),
            row("q_3", A, "order", "archived", "seat"),
            row("q_4", A, "order", "queued", "seat"),
        ];
        assert_eq!(ids(&targets(&rows, A, "order", "q_new")), ["q_4"]);
        assert!(superseded_item(&rows[0].item, "q_new", 9).is_none());
        assert!(superseded_item(&rows[1].item, "q_new", 9).is_none());
    }

    /// MN6: a queued old letter is archived as superseded; one the seat has keeps its status and
    /// only gains superseded_by.
    #[test]
    fn a_queued_letter_is_archived_and_a_read_one_only_marked() {
        let q =
            superseded_item(&row("q_1", A, "order", "queued", "seat").item, "q_new", 9).unwrap();
        assert_eq!(q["status"], "archived");
        assert_eq!(q["archived_why"], "superseded");
        assert_eq!(q["superseded_by"], "q_new");
        let r = superseded_item(&row("q_2", A, "order", "read", "seat").item, "q_new", 9).unwrap();
        assert_eq!(r["status"], "read");
        assert_eq!(r["superseded_by"], "q_new");
    }
}
