//! r46 DESIGN-msg-need-wake r2 §1 A1 (afb95 REVIEW-r46-msg-need-wake §5-1, M1): a letter on
//! hold for the person (`hold_human`: its seat could not be given it) goes back in the queue
//! only when the person says so on the built-in page: `message_release {message_id, to?}`.
//!
//! - No `to` (or the same seat): the row goes `hold_human → queued` (the person's move in
//!   aib-dmq) with the hold's marks taken off, and aibd tries to write it now.
//! - `to` another seat: the letter is sent there as a new row. The sender stays the original
//!   sender: the row's `from_key`, never a name in the letter (afb95 §5-1, appendix). The old
//!   row is archived as `superseded` by the new one.
//!
//! Either way the letter is judged again as its original sender sending to that seat now: the
//! same rules a redeliver uses (`may_send`, a system or flow order as its origin seat, the
//! person's own rows as the page's). Refused ⇒ nothing moves, the letter stays on hold, and the
//! answer says `release_refused` with the rule's code (M1: a safe seat's letter is never sent
//! on to a dgrs seat this way). No fingerprint (§5-1): this is the page's own act only, never a
//! seat's (seat_input's PAGE_ACTS; a user folder or carried page is refused).
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use aib_dmq::{decide, Decision, Status};
use aib_store::{MessageRow, Updated};

use crate::api::AppState;
use crate::seat_input::refuse_code as refuse;

pub const RELEASE: &str = "message_release";

/// The marks a hold leaves on a row; taken off when it goes back in the queue.
pub const HOLD_MARKS: [&str; 4] = ["failed", "failed_code", "hold_why", "session_id"];

/// afb95 L3: the plain words of each [`crate::seat_send::HOLD_CODES`] (zh-TW, en, ja, ko; the
/// glossary's `ui.msg.hold.<code>`): the page shows these, never the code.
pub const HOLD_WORDS: [(&str, [&str; 4]); 6] = [
    (
        "seat_input_closed",
        [
            "收件的 AI 已經關了，信送不進去",
            "The receiving AI was closed; the letter could not be given to it",
            "受け取る AI が閉じていて、手紙を渡せませんでした",
            "받는 AI가 닫혀 있어 편지를 전하지 못했습니다",
        ],
    ),
    (
        "seat_swapping",
        [
            "收件的 AI 正在換版或換帳號，信先停著",
            "The receiving AI was being switched over; the letter is waiting",
            "受け取る AI が切り替え中で、手紙は止まっています",
            "받는 AI가 전환 중이어서 편지가 멈춰 있습니다",
        ],
    ),
    (
        "not_a_member",
        [
            "收件的 AI 已經不在這個對話裡",
            "The receiving AI is no longer in this conversation",
            "受け取る AI はもうこの会話にいません",
            "받는 AI가 더 이상 이 대화에 없습니다",
        ],
    ),
    (
        "text_expired",
        [
            "信放太久，內文已經不留了",
            "The letter waited too long; its text is no longer kept",
            "手紙が長く待ちすぎて、本文はもう残っていません",
            "편지가 너무 오래 기다려 본문이 더 이상 남아 있지 않습니다",
        ],
    ),
    (
        "internal",
        [
            "aibd 自己出錯，信沒送出去",
            "aibd itself failed; the letter was not sent",
            "aibd 自身のエラーで、手紙は送られませんでした",
            "aibd 자체 오류로 편지가 보내지지 않았습니다",
        ],
    ),
    (
        crate::seat_send::FLOW_OFF,
        [
            "專案外掛關著，信沒送出去",
            "The project plugin was off; the letter was not sent",
            "プロジェクトのプラグインがオフのため、手紙は送られませんでした",
            "프로젝트 플러그인이 꺼져 있어 편지가 보내지지 않았습니다",
        ],
    ),
];

/// The plain words of a hold code in `lang` (zh-TW, en, ja, ko; anything else zh-TW), or `None`.
pub fn hold_words(code: &str, lang: &str) -> Option<&'static str> {
    let i = match lang {
        "en" => 1,
        "ja" => 2,
        "ko" => 3,
        _ => 0,
    };
    HOLD_WORDS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, w)| w[i])
}

/// The row's item back in the queue (the person's move), or `None` when it is not on hold.
pub fn released_item(item: &Map<String, Value>, at: i64) -> Option<Map<String, Value>> {
    let req = aib_dmq::Request {
        seat: "",
        to: Status::Queued,
        actor: Some("human:page"),
        why: None,
        evidence: None,
        evidence_ref: (None, None),
        expect_status: Some(Status::HoldHuman),
        caller_is_seat: false,
        now: at,
    };
    let Decision::Allow(o) = decide(item, &req) else {
        return None;
    };
    let mut it = o.item;
    for k in HOLD_MARKS {
        it.remove(k);
    }
    it.insert("delivery".into(), json!("pending"));
    it.insert("released_at".into(), json!(at));
    Some(it)
}

/// The old row's item once its letter went on to another seat: archived, superseded by `new_id`
/// (aibd's move); `None` when it is not on hold.
pub fn forwarded_item(
    item: &Map<String, Value>,
    new_id: &str,
    at: i64,
) -> Option<Map<String, Value>> {
    let req = aib_dmq::Request {
        seat: "",
        to: Status::Archived,
        actor: Some("system"),
        why: Some("superseded"),
        evidence: None,
        evidence_ref: (None, None),
        expect_status: Some(Status::HoldHuman),
        caller_is_seat: false,
        now: at,
    };
    let Decision::Allow(o) = decide(item, &req) else {
        return None;
    };
    let mut it = o.item;
    it.insert("superseded_by".into(), json!(new_id));
    it.insert("superseded_at".into(), json!(at));
    Some(it)
}

/// The letter as a new row to `to_seat`: the same sender, text and kind, a new id and thread,
/// queued; `forwarded_from` names the old row. `None` when the old row is not on hold.
pub fn forwarded_row(
    old: &MessageRow,
    to_seat: &str,
    new_id: &str,
    now: &str,
    at: i64,
) -> Option<MessageRow> {
    let mut item = released_item(&old.item, at)?;
    item.remove("released_at");
    let to_key = format!("seat:{to_seat}");
    let thread_id = crate::messages::thread_of(&old.from_key, &to_key);
    for (k, v) in [
        ("id", json!(new_id)),
        ("thread", json!(thread_id)),
        ("sent_at", json!(at)),
        ("forwarded_from", json!(old.message_id)),
        ("forwarded_at", json!(at)),
    ] {
        item.insert(k.into(), v);
    }
    for k in ["delivered_at", "read_at", "superseded_by", "superseded_at"] {
        item.remove(k);
    }
    Some(MessageRow {
        message_id: new_id.to_owned(),
        thread_id,
        from_key: old.from_key.clone(),
        to_key,
        created: now.to_owned(),
        created_unix: at,
        updated: now.to_owned(),
        rev: 1,
        item,
        body: old.body.clone(),
        body_sha256: old.body_sha256.clone(),
        len: old.len,
        idem_owner: None,
        idem_key: None,
        journaled: false,
    })
}

/// Whether the row's letter may reach `to_seat` now, judged as its original sender (the rules
/// [`crate::seat_send::redeliver`] uses). `metas` is every seat aibd keeps.
pub fn may_reach(
    r: &MessageRow,
    to_seat: &str,
    metas: &[aib_store::SeatMeta],
    dgrs_on: bool,
) -> Result<(), &'static str> {
    let Some(to) = metas.iter().find(|m| m.seat_id == to_seat) else {
        return Err("seat_not_found");
    };
    let to_mode = to.mode.as_deref();
    let ss = crate::seat_send::by_system(r) || crate::seat_send::by_next(r);
    if ss || crate::seat_send::by_flow(r) {
        let origin = r.item.get("origin_seat").and_then(Value::as_str);
        let origin = origin.and_then(|o| metas.iter().find(|m| m.seat_id == o));
        return crate::seat_send::system_may_send(
            origin.map(|m| m.mode.as_deref()),
            to_mode,
            dgrs_on,
        );
    }
    if r.item.get("sender_kind").and_then(Value::as_str) == Some("human") {
        let user_page = r.item.get("user_page").and_then(Value::as_bool) == Some(true);
        return crate::seat_send::person_row_may_reach(user_page, to_mode, dgrs_on);
    }
    // the sender is the row's own key, never a name in the letter (afb95 appendix)
    let from = r.from_key.strip_prefix("seat:").unwrap_or("");
    let Some(from) = metas.iter().find(|m| m.seat_id == from) else {
        return Err("sender_unknown");
    };
    crate::seat_send::may_send(from.mode.as_deref(), to_mode, dgrs_on)
}

/// A 2.0 seat id: `seat_` and 16 lowercase hex.
pub fn seat_id_ok(id: &str) -> bool {
    id.strip_prefix("seat_").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn seat_of(key: &str) -> Option<&str> {
    key.strip_prefix("seat:")
}

fn refused(code: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"code": "release_refused", "why": code,
            "message": "the letter stays on hold: its sender may not reach that seat",
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// `message_release {message_id, to?}` from the person's built-in page.
pub async fn release(st: AppState, body: Value) -> Response {
    let Some(id) = body.get("message_id").and_then(Value::as_str) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, message_id, to?}",
        );
    };
    let want_to = match body.get("to") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_str().filter(|s| seat_id_ok(s)) {
            Some(s) => Some(s.to_owned()),
            None => {
                return refuse(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "to is a seat id",
                )
            }
        },
    };
    let (db, i) = (st.messages.clone(), id.to_owned());
    let row = match tokio::task::spawn_blocking(move || db.get(&i)).await {
        Ok(Ok(Some(r))) => r,
        Ok(Ok(None)) => {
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
                "messages not read",
            )
        }
    };
    let Some(here) = seat_of(&row.to_key).map(str::to_owned) else {
        return refuse(
            StatusCode::CONFLICT,
            "not_a_seat_letter",
            "only a letter to a seat is sent again",
        );
    };
    // a letter not on hold: released_item / forwarded_* give None below ⇒ 409 not_held
    let to = want_to.unwrap_or_else(|| here.clone());
    if to != here && row.item.get("post_id").is_some() {
        return refused("thread_letter");
    }
    let store = st.store.clone();
    let metas = tokio::task::spawn_blocking(move || store.seat_metas())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    if let Err(code) = may_reach(&row, &to, &metas, crate::seat_input::dgrs_input_on()) {
        tracing::info!(target: "aibd::messages", message_id = %row.message_id, code, "release_refused");
        return refused(code);
    }
    let (now, at) = (crate::sessions::now_rfc3339(), unix_now());
    let db = st.messages.clone();
    let done = if to == here {
        let Some(item) = released_item(&row.item, at) else {
            return refuse(
                StatusCode::CONFLICT,
                "not_held",
                "the letter is not waiting for you",
            );
        };
        let (id, rev) = (row.message_id.clone(), row.rev);
        tokio::task::spawn_blocking(move || match db.update(&id, rev, item, &now) {
            Ok(Updated::Done(a)) => Ok(vec![*a]),
            Ok(Updated::Stale(_) | Updated::Missing) => Err("changed"),
            Err(_) => Err("internal"),
        })
        .await
        .unwrap_or(Err("internal"))
    } else {
        let Ok(new_id) = crate::sessions::new_id("q_") else {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", "no id");
        };
        let (Some(new), Some(old_item)) = (
            forwarded_row(&row, &to, &new_id, &now, at),
            forwarded_item(&row.item, &new_id, at),
        ) else {
            return refuse(
                StatusCode::CONFLICT,
                "not_held",
                "the letter is not waiting for you",
            );
        };
        let (id, rev) = (row.message_id.clone(), row.rev);
        // the old row first, at the revision read: a row that moved since is not sent twice
        tokio::task::spawn_blocking(move || match db.update(&id, rev, old_item, &now) {
            Ok(Updated::Done(a)) => match db.insert(new.clone()) {
                Ok(_) => Ok(vec![*a, new]),
                Err(_) => Err("internal"),
            },
            Ok(Updated::Stale(_) | Updated::Missing) => Err("changed"),
            Err(_) => Err("internal"),
        })
        .await
        .unwrap_or(Err("internal"))
    };
    let rows = match done {
        Ok(r) => r,
        Err("changed") => {
            return refuse(
                StatusCode::CONFLICT,
                "changed",
                "the letter changed; read it again",
            )
        }
        Err(code) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, code, "not released"),
    };
    let sent = rows
        .last()
        .map(|r| r.message_id.clone())
        .unwrap_or_default();
    crate::messages::journal(
        st.store.clone(),
        st.messages.clone(),
        "message.released",
        json!({"by": "human", "to": format!("seat:{to}")}),
        rows,
    )
    .await;
    // write it now if the seat takes input; otherwise it waits for the seat's start as any
    // queued letter does
    tokio::spawn(crate::seat_send::redeliver(st.clone(), to.clone()));
    Json(json!({"done": true, "message_id": sent, "to": to, "moved": to != here})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L3: every hold code has its plain words in four languages, the glossary's, and no
    /// other code has any.
    #[test]
    fn every_hold_code_has_the_glossarys_plain_words() {
        let codes: Vec<&str> = HOLD_WORDS.iter().map(|(c, _)| *c).collect();
        assert_eq!(codes, crate::seat_send::HOLD_CODES, "reason: codes_differ");
        let g: Value =
            serde_json::from_str(include_str!("../../../docs/i18n/GLOSSARY-aib2.json")).unwrap();
        let terms = g["terms"].as_array().unwrap();
        for (code, words) in HOLD_WORDS {
            let key = format!("ui.msg.hold.{code}");
            let t = terms
                .iter()
                .find(|t| t["key"] == key.as_str())
                .unwrap_or_else(|| panic!("reason: not_in_glossary {key}"));
            for (lang, w) in ["zh-TW", "en", "ja", "ko"].iter().zip(words) {
                assert_eq!(t[*lang], w, "reason: differs {key} {lang}");
                assert_eq!(hold_words(code, lang), Some(w));
                assert!(!w.contains(code), "reason: code_in_words {key}");
            }
        }
        assert_eq!(hold_words("seat_takes_no_input", "zh-TW"), None);
        assert_eq!(hold_words("internal", "xx"), Some(HOLD_WORDS[4].1[0]));
    }

    fn held(status: &str) -> MessageRow {
        let mut r = crate::seat_send::queued_row(
            "0123456789abcdef",
            "1111111111111111",
            Some("safe"),
            "請做",
            "s",
        )
        .unwrap();
        r.from_key = "seat:seat_0123456789abcdef".into();
        r.to_key = "seat:seat_1111111111111111".into();
        r.item.insert("status".into(), json!(status));
        r.item.insert("failed".into(), json!(true));
        r.item
            .insert("failed_code".into(), json!("seat_input_closed"));
        r.item.insert("hold_why".into(), json!("seat_input_closed"));
        r.item.insert("session_id".into(), json!("s_1"));
        r.item.insert("kind".into(), json!("order"));
        r
    }

    fn meta(id: &str, mode: &str) -> aib_store::SeatMeta {
        aib_store::SeatMeta {
            seat_id: id.into(),
            provider: "claude".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: String::new(),
            mode: Some(mode.into()),
            axis_id: None,
            cabin: None,
        }
    }

    /// The person's release puts a held letter back in the queue with the hold's marks off;
    /// a letter not on hold is not moved.
    #[test]
    fn a_held_letter_goes_back_in_the_queue_without_its_hold_marks() {
        let r = held("hold_human");
        let it = released_item(&r.item, 9).unwrap();
        assert_eq!(it["status"], "queued");
        for k in HOLD_MARKS {
            assert!(it.get(k).is_none_or(Value::is_null), "{k} left: {it:?}");
        }
        assert_eq!(it["released_at"], 9);
        for s in ["queued", "delivered", "read", "done"] {
            assert!(released_item(&held(s).item, 9).is_none(), "{s} released");
        }
    }

    /// Sent on: the same sender and text, a new id to the new seat; the old row archived,
    /// superseded by it.
    #[test]
    fn a_letter_sent_on_keeps_its_sender_and_the_old_one_is_superseded() {
        let r = held("hold_human");
        let n = forwarded_row(&r, "seat_2222222222222222", "q_new", "t", 9).unwrap();
        assert_eq!(n.from_key, r.from_key);
        assert_eq!(n.to_key, "seat:seat_2222222222222222");
        assert_eq!(n.body, r.body);
        assert_eq!(n.item["status"], "queued");
        assert_eq!(n.item["kind"], "order");
        assert_eq!(n.item["forwarded_from"], json!(r.message_id));
        assert_eq!(n.item["id"], "q_new");
        assert!(n.item.get("session_id").is_none_or(Value::is_null));
        let o = forwarded_item(&r.item, "q_new", 9).unwrap();
        assert_eq!(o["status"], "archived");
        assert_eq!(o["archived_why"], "superseded");
        assert_eq!(o["superseded_by"], "q_new");
        assert!(forwarded_row(&held("read"), "seat_2222222222222222", "q", "t", 9).is_none());
        assert!(forwarded_item(&held("delivered").item, "q", 9).is_none());
    }

    /// M1 (MN10): judged as the original sender: a safe seat's letter is not sent on to a dgrs
    /// seat, to another safe seat it is; a sender aibd does not know is refused.
    #[test]
    fn a_safe_seats_letter_is_not_sent_on_to_a_dgrs_seat() {
        let r = held("hold_human");
        let metas = [
            meta("seat_0123456789abcdef", "safe"),
            meta("seat_2222222222222222", "dgrs"),
            meta("seat_3333333333333333", "safe"),
        ];
        assert_eq!(
            may_reach(&r, "seat_2222222222222222", &metas, true),
            Err("safe_cannot_send_to_dgrs")
        );
        assert_eq!(may_reach(&r, "seat_3333333333333333", &metas, true), Ok(()));
        assert_eq!(
            may_reach(&r, "seat_4444444444444444", &metas, true),
            Err("seat_not_found")
        );
        let mut stranger = r.clone();
        stranger.from_key = "seat:seat_9999999999999999".into();
        assert_eq!(
            may_reach(&stranger, "seat_3333333333333333", &metas, true),
            Err("sender_unknown")
        );
    }
}
