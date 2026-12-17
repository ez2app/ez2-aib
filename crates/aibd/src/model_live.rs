//! A claude seat's model changed while it runs, the way the CLI's own `/model` does (Andy 12-17
//! 20:57 「使用跟 CLI 裡的體驗一樣」; DESIGN-model-live-18992-1217 r1, afb95 REVIEW-model-live
//! 9d8780ce + app. 1 55e1af68).
//!
//! - **Live or restart is aibd's own call** ([`plan`]): the seat runs claude now, and the model
//!   asked for is a row of what that very session's `initialize` said it takes (its `value` or
//!   its `resolvedModel`). Nothing else of the seat changes on this path (provider, mode and
//!   permissions are not fields of the act). Anything else takes the restart path, with the
//!   fingerprint where that path asks for it. No field the page sends says "live".
//! - **How** (measured, §0.2): a `control_request {subtype: set_model, model: <resolvedModel>}`
//!   on the seat's stdin ([`crate::sessions::Sessions::write_control`]): no turn, no words in the
//!   conversation. Idle: claude answers at once and the next turn runs on it. In a turn: claude
//!   holds it and answers after the turn's result; aibd answers the page `at: next_turn` at once.
//! - **Kept**: the seat's model is written before the request (`seat.model_set {seat, from, to,
//!   by, restart: false}`), so a restart opens on it. An error answer (or none, when idle, within
//!   [`crate::timers::MODEL_SET_WAIT`]) puts the old one back and says `seat.model_set_failed`.
//! - The answer to aibd's request is read by its id ([`heard`]) and never kept as output.

use crate::api::AppState;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// The id prefix of aibd's own set_model requests.
pub const REQ_PREFIX: &str = "aibd_model_";

/// A model `value` that may be written in a line (afb95 r0 L1): `^[a-z0-9._\[\]-]+$`, 1–64.
pub fn value_ok(v: &str) -> bool {
    (1..=64).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._[]-".contains(&b))
}

/// Live, and the resolved model to ask for, or `None` (the restart path): a claude seat running
/// now, and `asked` a row (`value` or `resolvedModel`) of its own session's models.
pub fn plan(provider: &str, running: bool, models: &[Value], asked: &str) -> Option<String> {
    if provider != "claude" || !running {
        return None;
    }
    models
        .iter()
        .find(|m| m["value"] == asked || m["resolvedModel"] == asked)
        .and_then(|m| m["resolvedModel"].as_str())
        .filter(|r| aib_seatopen::model_shape(r))
        .map(str::to_owned)
}

/// One request's wait (idle) and what to put back on an error.
struct Pending {
    seat: String,
    from: String,
    to: String,
    by: String,
    /// `Some` while a caller waits for the answer (idle): bumped when it comes, with whether it
    /// took.
    waiter: Option<Arc<Waiter>>,
}

/// One caller's wait: a counter bumped when the answer comes (what the timer wakes on), and
/// whether it took.
#[derive(Default)]
struct Waiter {
    bumped: (Mutex<u64>, Condvar),
    took: Mutex<Option<bool>>,
}

fn pending() -> &'static Mutex<BTreeMap<String, Pending>> {
    static P: OnceLock<Mutex<BTreeMap<String, Pending>>> = OnceLock::new();
    P.get_or_init(Default::default)
}

fn store_slot() -> &'static OnceLock<Arc<aib_store::Store>> {
    static S: OnceLock<Arc<aib_store::Store>> = OnceLock::new();
    &S
}

/// Where a late error answer puts the old model back (the server sets it once).
pub fn install(store: Arc<aib_store::Store>) {
    let _ = store_slot().set(store);
}

/// The set_model request line with id `id`.
pub fn request_line(id: &str, model: &str) -> Vec<u8> {
    let mut l = json!({"type": "control_request", "request_id": id,
        "request": {"subtype": "set_model", "model": model}})
    .to_string()
    .into_bytes();
    l.push(b'\n');
    l
}

/// Whether the answer said the model took: `Some(true)` success, `Some(false)` error, `None` not
/// an answer to one of aibd's set_model requests.
pub fn answer_of(v: &Value) -> Option<(String, bool)> {
    if v.get("type").and_then(Value::as_str) != Some("control_response") {
        return None;
    }
    let r = v.get("response")?;
    let id = r.get("request_id")?.as_str()?;
    if !id.starts_with(REQ_PREFIX) {
        return None;
    }
    Some((
        id.to_owned(),
        r.get("subtype").and_then(Value::as_str) == Some("success"),
    ))
}

/// A stdout line: `true` when it answers one of aibd's set_model requests (read here, never kept
/// as output). An error with no one waiting (the next-turn case) puts the old model back.
pub fn heard(v: &Value) -> bool {
    let Some((id, ok)) = answer_of(v) else {
        return false;
    };
    let Some(p) = pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
    else {
        return true;
    };
    match &p.waiter {
        Some(w) => {
            *w.took.lock().unwrap_or_else(|e| e.into_inner()) = Some(ok);
            *w.bumped.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            w.bumped.1.notify_all();
        }
        None if !ok => put_back(&p, "refused"),
        None => {}
    }
    true
}

/// The old model back, and `seat.model_set_failed` said.
fn put_back(p: &Pending, why: &str) {
    let Some(store) = store_slot().get() else {
        return;
    };
    let Ok(ev) = crate::sessions::new_id("ev_") else {
        return;
    };
    let at = crate::sessions::now_rfc3339();
    let said = json!({"seat": p.seat, "from": p.to, "to": p.from, "by": p.by,
        "restart": false, "put_back": true});
    let _ = store.set_model_said(&p.seat, &p.from, said, &ev, &at);
    let Ok(ev2) = crate::sessions::new_id("ev_") else {
        return;
    };
    let e = aib_store::NewEvent {
        event_id: ev2.clone(),
        aggregate_type: "seat".into(),
        aggregate_id: ev2,
        sequence: 1,
        event_type: "seat.model_set_failed".into(),
        correlation_id: None,
        occurred_at: at,
        payload: json!({"seat": p.seat, "from": p.from, "to": p.to, "why": why}),
    };
    let _ = store.append(vec![e]);
}

/// The live switch: the model written, the request sent; idle, its answer waited for. The
/// answer for the page, or `Err` with a fixed word (the page then takes the restart path).
pub async fn switch(
    st: &AppState,
    seat: &str,
    from: &str,
    to: &str,
    by: &str,
) -> Result<Value, &'static str> {
    let Ok(id) = crate::sessions::new_id(REQ_PREFIX) else {
        return Err("internal");
    };
    let in_turn = st.sessions.in_turn(seat);
    let (store, s, t, said) = (
        st.store.clone(),
        seat.to_owned(),
        to.to_owned(),
        json!({"seat": seat, "from": from, "to": to, "by": by, "restart": false}),
    );
    let written = tokio::task::spawn_blocking(move || {
        let ev = crate::sessions::new_id("ev_").map_err(|_| ())?;
        store
            .set_model_said(&s, &t, said, &ev, &crate::sessions::now_rfc3339())
            .map_err(|_| ())
    })
    .await;
    if !matches!(written, Ok(Ok(true))) {
        return Err("not_written");
    }
    let waiter = (!in_turn).then(|| Arc::new(Waiter::default()));
    let p = Pending {
        seat: seat.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        by: by.to_owned(),
        waiter: waiter.clone(),
    };
    // N1: the last choice wins: an earlier request of this seat still out no longer counts
    {
        let mut m = pending().lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, q| q.seat != seat);
        m.insert(id.clone(), p);
    }
    let (sessions, s, line) = (st.sessions.clone(), seat.to_owned(), request_line(&id, to));
    let sent = tokio::task::spawn_blocking(move || sessions.write_control(&s, &line))
        .await
        .unwrap_or(false);
    if !sent {
        if let Some(p) = pending()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id)
        {
            put_back(&p, "not_sent");
        }
        return Err("not_sent");
    }
    let Some(w) = waiter else {
        return Ok(json!({"live": true, "restart": false, "at": "next_turn",
            "from": from, "to": to, "seat_id": seat, "model": to}));
    };
    let took = tokio::task::spawn_blocking(move || {
        let op = crate::timers::MODEL_SET_WAIT.begin(Some(
            std::time::Instant::now() + crate::timers::MODEL_SET_WAIT.max_lifetime,
        ));
        let mut seen = 0u64;
        loop {
            if let Some(ok) = *w.took.lock().unwrap_or_else(|e| e.into_inner()) {
                return Some(ok);
            }
            if !op.tick_or_wake(&w.bumped.0, &w.bumped.1, &mut seen) {
                return None;
            }
        }
    })
    .await
    .ok()
    .flatten();
    match took {
        Some(true) => Ok(json!({"live": true, "restart": false, "at": "now",
            "from": from, "to": to, "seat_id": seat, "model": to})),
        other => {
            // an error, or no answer in time: the old model back
            let p = pending()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id)
                .unwrap_or(Pending {
                    seat: seat.to_owned(),
                    from: from.to_owned(),
                    to: to.to_owned(),
                    by: by.to_owned(),
                    waiter: None,
                });
            put_back(
                &p,
                if other.is_none() {
                    "no_answer"
                } else {
                    "refused"
                },
            );
            Err(if other.is_none() {
                "no_answer"
            } else {
                "refused"
            })
        }
    }
}

/// N1: a seat that stopped or changed brand: its requests still out are dropped.
pub fn seat_ended(seat: &str) {
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|_, p| p.seat != seat);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models() -> Vec<Value> {
        vec![
            json!({"value": "default", "resolvedModel": "claude-opus-5-5"}),
            json!({"value": "sonnet", "resolvedModel": "claude-sonnet-5-5"}),
        ]
    }

    /// afb95 condition 2 / q_b9bc4146: live only for a running claude seat and a model of its own
    /// session's list; anything else is the restart path.
    #[test]
    fn live_only_for_a_running_claude_seat_and_a_model_of_its_own_list() {
        let m = models();
        assert_eq!(
            plan("claude", true, &m, "sonnet").as_deref(),
            Some("claude-sonnet-5-5")
        );
        assert_eq!(
            plan("claude", true, &m, "claude-sonnet-5-5").as_deref(),
            Some("claude-sonnet-5-5")
        );
        assert_eq!(
            plan("claude", true, &m, "fable"),
            None,
            "reason: model_off_the_list_live"
        );
        assert_eq!(
            plan("codex", true, &m, "sonnet"),
            None,
            "reason: other_brand_live"
        );
        assert_eq!(
            plan("claude", false, &m, "sonnet"),
            None,
            "reason: stopped_seat_live"
        );
        assert_eq!(plan("claude", true, &[], "sonnet"), None);
    }

    /// The request is aibd's own and its answer is read by id only.
    #[test]
    fn the_answer_is_read_by_aibds_own_id() {
        let l = request_line("aibd_model_1", "claude-sonnet-5-5");
        let v: Value = serde_json::from_slice(&l).unwrap();
        assert_eq!(v["request"]["subtype"], "set_model");
        assert!(l.ends_with(b"\n") && !l[..l.len() - 1].contains(&b'\n'));
        let ok = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "aibd_model_1", "response": {"model": "claude-sonnet-5-5"}}});
        assert_eq!(answer_of(&ok), Some(("aibd_model_1".into(), true)));
        let bad = json!({"type": "control_response", "response": {"subtype": "error",
            "request_id": "aibd_model_2", "error": "x"}});
        assert_eq!(answer_of(&bad), Some(("aibd_model_2".into(), false)));
        let other = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "aibd_skills_1"}});
        assert_eq!(answer_of(&other), None, "reason: another_answer_taken");
    }

    /// afb95 r0 L1: only a plain value may ever go into a line.
    #[test]
    fn a_value_with_a_space_or_a_newline_is_not_a_value() {
        for v in ["sonnet", "opus[1m]", "claude-opus-5-5", "a.b_c"] {
            assert!(value_ok(v), "{v}");
        }
        for v in [
            "",
            "son net",
            "sonnet\n/x",
            "Sonnet",
            "a;b",
            &"a".repeat(65),
        ] {
            assert!(!value_ok(v), "reason: value_taken {v:?}");
        }
    }
}
