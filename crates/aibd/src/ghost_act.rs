//! Ghost seats, the person's buttons (r46; DESIGN-ghost-seats-9ad07-1218 r1 §3, afb95 REVIEW
//! decisions 1 and M1): ask one fixed line, rest one seat, rest the clean ones together, stop
//! reminding. Every act is the built-in page's in this pairing only (seat_input refuses a seat's
//! token, a preview, a carried page and a user folder page before these run). Nothing here is
//! done because of a kind alone: the kinds are hints (afb95 M2), the person presses.
//!
//! - ask: the fixed [`ASK_TEXT`] through the page's own letter path (messages::send), as the
//!   person's page; the page cannot put its own words in (M1).
//! - rest: a clean seat (no open turn, no program of its own running, no ticket waiting) is
//!   stopped as the stop button stops it, the conversation kept; not clean ⇒ 409 with what
//!   blocks; the person may press "rest anyway", which asks for a fingerprint naming the seat
//!   and what blocks (decision 1).
//! - rest_all: one fingerprint for the list the page showed, matched by its code; a list that
//!   changed between the press and the run does nothing (`list_changed`); a seat that is not
//!   clean any more when its turn comes is skipped and named, never rested anyway.
//! - mute: page_prefs `ghost_mute`, undone in the settings.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::seat_input::refuse_code as refuse;

pub const ASK: &str = "ghost_ask";
pub const REST: &str = "ghost_rest";
pub const REST_ALL: &str = "ghost_rest_all";
pub const MUTE: &str = "ghost_mute";
/// The fingerprint operations: one seat rested although something blocks; a batch rested.
pub const OP_REST: &str = "ghost.rest";
pub const OP_REST_ALL: &str = "ghost.rest_all";

/// The one line "ask" sends (M1: fixed; the page sends no text).
pub const ASK_TEXT: &str =
    "你還在嗎?看到請用 seat_now 寫一下你在做什麼,或說你在等誰。(本人頁面「幽靈席位」問的一句)";

/// A 2.0 seat id: `seat_` and 16 lowercase hex.
pub fn seat_id_ok(id: &str) -> bool {
    id.strip_prefix("seat_").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn seat_of(body: &Value) -> Option<&str> {
    body.get("seat_id")
        .and_then(Value::as_str)
        .filter(|s| seat_id_ok(s))
}

fn bad(what: &str) -> Response {
    refuse(StatusCode::BAD_REQUEST, "invalid_request", what)
}

/// `ghost_ask {seat_id, idem_key}`: the fixed line, as the person's letter.
pub async fn ask(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(id) = seat_of(&body) else {
        return bad("body must be {type, seat_id, idem_key}");
    };
    let mut letter = json!({
        "type": crate::messages::SEND,
        "to_seat": format!("seat:{id}"),
        "body": ASK_TEXT,
    });
    if let Some(k) = body.get("idem_key") {
        letter["idem_key"] = k.clone();
    }
    crate::messages::send(st, page, letter).await
}

/// One seat's check now: `None` when it has no live session (nothing to rest).
async fn check_now(st: &AppState, seat_id: &str) -> Option<crate::ghost::Check> {
    let procs = tokio::task::spawn_blocking(crate::ghost_read::procs_now)
        .await
        .ok()
        .flatten();
    let tickets = tokio::task::spawn_blocking(crate::ghost_read::tickets_by_seat)
        .await
        .ok()
        .flatten();
    let (db, key) = (st.messages.clone(), format!("seat:{seat_id}"));
    let letters = tokio::task::spawn_blocking(move || db.open_to(&key, aib_store::PAGE_MAX))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let t = tickets.map(|b| b.get(seat_id).copied().unwrap_or(0));
    crate::ghost_read::seat_facts(st, seat_id, procs.as_deref(), &letters, t).map(|(_, c, _)| c)
}

/// Stop the seat's session as the stop button does (the conversation kept), unless a turn
/// began since the check: then nothing is stopped (`changed`).
async fn stop_seat(st: &AppState, seat_id: &str) -> Result<(), &'static str> {
    let Some(sid) = st.sessions.live_session(seat_id) else {
        // (aibd may be moving it: it is not started again)
        crate::account_relay::person_stops_seat(seat_id);
        return Err("not_running");
    };
    let (s, seat) = (st.sessions.clone(), seat_id.to_owned());
    let done = tokio::task::spawn_blocking(move || {
        if s.in_turn(&seat) {
            return Err("changed");
        }
        // its person's stop, as the stop button's: no relay starts it again
        crate::account_relay::person_stops_seat(&seat);
        s.stop(&sid, crate::sessions::DEFAULT_GRACE)
            .map(|_| ())
            .map_err(|_| "not_stopped")
    })
    .await;
    done.unwrap_or(Err("internal"))
}

/// The fingerprint ask for one seat rested although `blocks` (decision 1: the window names the
/// seat and what is unfinished).
pub fn rest_ask(seat_id: &str, blocks: &[String], by: String) -> crate::owner_ok::Ask {
    let params = json!({"seat_id": seat_id, "blocks": blocks});
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_REST,
        resource: crate::seats::seat_code(seat_id),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// `ghost_rest {seat_id, idem_key, anyway?, ticket?}`.
pub async fn rest(st: AppState, body: Value, by: String) -> Response {
    let Some(id) = seat_of(&body).map(str::to_owned) else {
        return bad("body must be {type, seat_id, idem_key}");
    };
    let anyway = body.get("anyway") == Some(&Value::Bool(true));
    let Some(check) = check_now(&st, &id).await else {
        return Json(json!({"done": true, "nothing": true, "reason": "not_running"}))
            .into_response();
    };
    let blocks = check.blocks();
    if !blocks.is_empty() {
        if !anyway {
            return (
                StatusCode::CONFLICT,
                Json(json!({"code": "not_clean", "blocks": blocks,
                    "message": "something is unfinished; the person may rest it anyway",
                    "request_id": crate::guard::request_id()})),
            )
                .into_response();
        }
        let ask = rest_ask(&id, &blocks, by);
        let Some(ticket) = body.get("ticket").and_then(Value::as_str) else {
            return crate::repos::asked(&ask);
        };
        if !crate::owner_ok::approved_for(ticket, &ask) {
            return crate::repos::not_approved();
        }
    }
    match stop_seat(&st, &id).await {
        Ok(()) => Json(json!({"done": true, "rested": id})).into_response(),
        Err("not_running") => {
            Json(json!({"done": true, "nothing": true, "reason": "not_running"})).into_response()
        }
        Err("changed") => refuse(
            StatusCode::CONFLICT,
            "changed",
            "the seat began a turn; read the list again",
        ),
        Err(code) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code, "not rested"),
    }
}

/// The batch as aibd makes it now: its seat ids, its code, and the codes of the safe seats on it
/// (decision 1: the window says so on a line of its own).
async fn batch_now(st: &AppState) -> (Vec<String>, String, Vec<String>) {
    let v = crate::ghost_read::list(st, false, crate::ghost::Limits::default()).await;
    let ids: Vec<String> = v["rest_all"]["seat_ids"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let sha = crate::ghost::list_sha(&ids);
    let store = st.store.clone();
    let metas = tokio::task::spawn_blocking(move || store.seat_metas())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let safe = metas
        .iter()
        .filter(|m| m.mode.as_deref() == Some("safe") && ids.contains(&m.seat_id))
        .map(|m| crate::seats::seat_code(&m.seat_id))
        .collect();
    (ids, sha, safe)
}

/// The fingerprint ask for a batch: how many, the match code, the safe seats on it.
pub fn rest_all_ask(
    ids: &[String],
    sha: &str,
    safe: &[String],
    by: String,
) -> crate::owner_ok::Ask {
    let params = json!({"count": ids.len(), "list_sha": sha, "seat_ids": ids, "safe": safe});
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_REST_ALL,
        resource: format!("{} 席", ids.len()),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// `ghost_rest_all {list_sha, idem_key, ticket?}`.
pub async fn rest_all(st: AppState, body: Value, by: String) -> Response {
    let Some(want) = body.get("list_sha").and_then(Value::as_str) else {
        return bad("body must be {type, list_sha, idem_key}");
    };
    let (ids, sha, safe) = batch_now(&st).await;
    if ids.is_empty() {
        return Json(json!({"done": true, "nothing": true, "rested": [], "skipped": []}))
            .into_response();
    }
    if sha != want {
        return refuse(
            StatusCode::CONFLICT,
            "list_changed",
            "the list changed; read it again and press again",
        );
    }
    let ask = rest_all_ask(&ids, &sha, &safe, by);
    let Some(ticket) = body.get("ticket").and_then(Value::as_str) else {
        return crate::repos::asked(&ask);
    };
    if !crate::owner_ok::approved_for(ticket, &ask) {
        return crate::repos::not_approved();
    }
    let (mut rested, mut skipped) = (Vec::new(), Vec::new());
    for id in &ids {
        // each seat is checked again when its turn comes; not clean ⇒ skipped, never anyway
        let blocks = check_now(&st, id)
            .await
            .map(|c| c.blocks())
            .unwrap_or_default();
        if !blocks.is_empty() {
            skipped.push(json!({"seat_id": id, "why": blocks}));
            continue;
        }
        match stop_seat(&st, id).await {
            Ok(()) => rested.push(json!(id)),
            Err(code) => skipped.push(json!({"seat_id": id, "why": [code]})),
        }
    }
    Json(json!({"done": true, "rested": rested, "skipped": skipped})).into_response()
}

/// The new `ghost_mute` value with one change made; `None` when the body is not one change.
pub fn muted_with(old: &Value, body: &Value) -> Option<Value> {
    let on = body.get("on")?.as_bool()?;
    let kind = body.get("kind")?.as_str()?;
    let mut v = json!({
        "seats": old.get("seats").cloned().unwrap_or_else(|| json!({})),
        "outside": old.get("outside").cloned().unwrap_or_else(|| json!([])),
    });
    let set = |list: &mut Value, x: &str| {
        let a = list.as_array_mut()?;
        a.retain(|y| y.as_str() != Some(x));
        if on {
            a.push(json!(x));
        }
        Some(())
    };
    if kind == "outside" {
        let exe = body.get("exe")?.as_str()?;
        set(&mut v["outside"], exe)?;
    } else {
        let id = seat_of(body)?;
        if !crate::ghost::KIND_WORDS.contains(&kind) {
            return None;
        }
        let seats = v["seats"].as_object_mut()?;
        let list = seats.entry(id.to_owned()).or_insert_with(|| json!([]));
        set(list, kind)?;
        if list.as_array().is_some_and(Vec::is_empty) {
            seats.remove(id);
        }
    }
    Some(v)
}

/// `ghost_mute {seat_id, kind, on}` or `{kind: "outside", exe, on}`: page_prefs `ghost_mute`,
/// checked as every page pref is ([`crate::page_prefs`]); read and written at one revision.
pub async fn mute(st: AppState, body: Value) -> Response {
    let data = crate::registry::data_of(&st);
    let done = tokio::task::spawn_blocking(move || {
        let name = crate::page_prefs::GHOST_MUTE;
        let (old, rev) = crate::page_prefs::get(&data, name).map_err(|_| "unreadable")?;
        let new = muted_with(&old, &body).ok_or("invalid_request")?;
        match crate::page_prefs::set(&data, name, rev, new) {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(_)) => Err("invalid_request"),
            Err(_) => Err("unreadable"),
        }
    })
    .await
    .unwrap_or(Err("internal"));
    match done {
        Ok(rev) => Json(json!({"done": true, "revision": rev})).into_response(),
        Err("invalid_request") => {
            bad("body must be {type, seat_id, kind, on} or {type, kind: \"outside\", exe, on}")
        }
        Err(code) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code, "not kept"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "seat_0123456789abcdef";

    #[test]
    fn a_mute_adds_and_removes_one_kind_of_one_seat_and_keeps_the_rest() {
        let old = json!({"seats": {A: ["idle"]}, "outside": ["codex"]});
        let v = muted_with(&old, &json!({"seat_id": A, "kind": "no_wake", "on": true})).unwrap();
        assert_eq!(
            v["seats"][A],
            json!(["idle", "no_wake"]),
            "reason: mute_not_added {v}"
        );
        assert_eq!(v["outside"], json!(["codex"]), "reason: outside_lost");
        let v = muted_with(&v, &json!({"seat_id": A, "kind": "idle", "on": false})).unwrap();
        assert_eq!(
            v["seats"][A],
            json!(["no_wake"]),
            "reason: mute_not_removed {v}"
        );
        let v = muted_with(&v, &json!({"seat_id": A, "kind": "no_wake", "on": false})).unwrap();
        assert!(v["seats"].get(A).is_none(), "reason: empty_seat_kept {v}");
        // twice on is once
        let v = muted_with(&old, &json!({"seat_id": A, "kind": "idle", "on": true})).unwrap();
        assert_eq!(v["seats"][A], json!(["idle"]), "reason: kind_twice");
        let v = muted_with(
            &json!({}),
            &json!({"kind": "outside", "exe": "claude", "on": true}),
        )
        .unwrap();
        assert_eq!(
            v,
            json!({"seats": {}, "outside": ["claude"]}),
            "reason: fresh_shape {v}"
        );
        assert!(
            crate::page_prefs::ghost_mute_ok(&v).is_ok(),
            "reason: shape_refused_by_prefs"
        );
    }

    #[test]
    fn a_mute_that_is_not_one_known_change_is_refused() {
        for b in [
            json!({"seat_id": A, "kind": "sleepy", "on": true}),
            json!({"seat_id": "seat_x", "kind": "idle", "on": true}),
            json!({"seat_id": A, "kind": "idle"}),
            json!({"kind": "outside", "on": true}),
        ] {
            assert!(muted_with(&json!({}), &b).is_none(), "reason: taken {b}");
        }
    }

    #[test]
    fn the_rest_windows_name_the_seat_what_blocks_and_the_batch() {
        let a = rest_ask(A, &["turn_open".into()], "page:x".into());
        assert_eq!(a.operation, OP_REST);
        let p: Value = serde_json::from_slice(&a.params).unwrap();
        assert_eq!(
            p["blocks"],
            json!(["turn_open"]),
            "reason: blocks_not_signed"
        );
        let words = crate::owner_ok::plain_words(OP_REST, &a.params).unwrap_or_default();
        assert!(
            words.contains("01234"),
            "reason: seat_not_in_window {words}"
        );
        assert!(
            words.contains("有一輪還沒做完"),
            "reason: block_not_in_window {words}"
        );
        let ids = vec![A.to_owned(), "seat_fedcba9876543210".to_owned()];
        let sha = crate::ghost::list_sha(&ids);
        let b = rest_all_ask(&ids, &sha, &["fedcb".into()], "page:x".into());
        let words = crate::owner_ok::plain_words(OP_REST_ALL, &b.params).unwrap_or_default();
        assert!(
            words.contains("2 席"),
            "reason: count_not_in_window {words}"
        );
        assert!(words.contains(&sha), "reason: code_not_in_window {words}");
        assert!(
            words.contains("fedcb"),
            "reason: safe_not_in_window {words}"
        );
        // another list is another request
        let c = rest_all_ask(
            &ids[..1],
            &crate::ghost::list_sha(&ids[..1]),
            &[],
            "page:x".into(),
        );
        assert_ne!(b.params, c.params, "reason: list_not_signed");
    }

    #[test]
    fn the_ask_line_is_fixed_and_one_line() {
        assert!(!ASK_TEXT.contains('\n'));
        assert!(ASK_TEXT.contains("seat_now"));
        assert!(seat_id_ok(A));
        assert!(
            !seat_id_ok("seat_0123456789ABCDEF"),
            "reason: upper_hex_taken"
        );
        assert!(!seat_id_ok("seat_0123"), "reason: short_taken");
    }
}
