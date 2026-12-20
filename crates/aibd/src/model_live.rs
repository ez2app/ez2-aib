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
//! - **Asked again** within the wait (afb95 REVIEW-r45-relay-chain-stack M1): the later choice
//!   takes the earlier one's place; the earlier one, when its wait ends, puts nothing back and
//!   says `superseded` (the page does not restart for it). **A success after the wait** (L1):
//!   the model the wait put back is set again to what claude now runs, unless the seat was asked
//!   for another model since ([`LATE_MAX`] such requests kept).

use crate::api::AppState;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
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

/// How many requests whose wait ended with no answer are kept for a late success (L1).
pub const LATE_MAX: usize = 32;

/// One request's wait (idle) and what to put back on an error.
#[derive(Clone)]
struct Pending {
    seat: String,
    from: String,
    to: String,
    by: String,
    /// What the seat's record had before (its model, `None` the brand's default, and whether it
    /// was pinned): what a switch that did not take puts back (aeb5c 12-18).
    was: (Option<String>, bool),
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

/// Requests whose wait ended with no answer (their old model put back), newest last (L1).
fn late() -> &'static Mutex<VecDeque<(String, Pending)>> {
    static L: OnceLock<Mutex<VecDeque<(String, Pending)>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// A request out (N1: the last choice wins): this seat's earlier requests still out, and its
/// late ones, no longer count.
/// A seat asked again before its earlier choice was answered (afb95 REVIEW-r45pv8c2b M1): what
/// is put back is what the seat had before the FIRST of them, not the record the earlier one
/// wrote; taken from the earlier request still waiting, or the seat's in the late list.
fn inherit_was(p: &mut Pending) {
    let earlier = pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .find(|q| q.seat == p.seat)
        .map(|q| q.was.clone());
    let earlier = earlier.or_else(|| {
        late()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .rev()
            .find(|(_, q)| q.seat == p.seat)
            .map(|(_, q)| q.was.clone())
    });
    if let Some(was) = earlier {
        p.was = was;
    }
}

fn begin(id: &str, p: Pending) {
    {
        let mut late_list = late().lock().unwrap_or_else(|e| e.into_inner());
        late_list.retain(|(_, q)| q.seat != p.seat);
    }
    let mut m = pending().lock().unwrap_or_else(|e| e.into_inner());
    m.retain(|_, q| q.seat != p.seat);
    m.insert(id.to_owned(), p);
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
    heard_in(store_slot().get().map(Arc::as_ref), v)
}

fn heard_in(store: Option<&aib_store::Store>, v: &Value) -> bool {
    let Some((id, ok)) = answer_of(v) else {
        return false;
    };
    let Some(p) = pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
    else {
        late_answer(store, &id, ok);
        return true;
    };
    if let Some(w) = &p.waiter {
        *w.took.lock().unwrap_or_else(|e| e.into_inner()) = Some(ok);
        *w.bumped.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        w.bumped.1.notify_all();
    }
    if let (false, Some(store)) = (ok, store) {
        put_back(store, &p, "refused");
    }
    true
}

/// L1: the answer to a request whose wait already ended. A success sets the model again to what
/// claude now runs (the wait had put the old one back); an error changes nothing (already back).
fn late_answer(store: Option<&aib_store::Store>, id: &str, ok: bool) {
    let p = {
        let mut late_list = late().lock().unwrap_or_else(|e| e.into_inner());
        let at = late_list.iter().position(|(i, _)| i == id);
        at.and_then(|n| late_list.remove(n))
    };
    let Some((_, p)) = p else {
        return;
    };
    let Some(store) = store.filter(|_| ok) else {
        return;
    };
    let Ok(ev) = crate::sessions::new_id("ev_") else {
        return;
    };
    let said = json!({"seat": p.seat, "from": p.from, "to": p.to, "by": p.by,
        "restart": false, "late": true});
    let _ = store.set_model_said(&p.seat, &p.to, said, &ev, &crate::sessions::now_rfc3339());
}

/// A request out, then its model written (afb95 appendix 1 L3: in this order, so an earlier
/// request of the seat whose wait ends in between is superseded and puts nothing back over this
/// one). Not written: the request is taken back, `false`.
fn start(store: &aib_store::Store, id: &str, p: Pending, said: Value) -> bool {
    let (seat, to) = (p.seat.clone(), p.to.clone());
    begin(id, p);
    let written = crate::sessions::new_id("ev_").ok().and_then(|ev| {
        store
            .set_model_said(&seat, &to, said, &ev, &crate::sessions::now_rfc3339())
            .ok()
    });
    if written != Some(true) {
        pending()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        return false;
    }
    true
}

/// The wait of a request is over: `took` is its answer (`None`: none in time). A refusal was put
/// back by [`heard_in`]; no answer puts `mine` back, unless a later choice of the seat took this
/// one's place (M1: then nothing is put back, `superseded`).
fn after_wait(
    store: &aib_store::Store,
    id: &str,
    took: Option<bool>,
    mine: Pending,
) -> Result<(), &'static str> {
    match took {
        Some(true) => Ok(()),
        Some(false) => Err("refused"),
        None => {
            let gone = pending()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
            if gone.is_none() {
                return Err("superseded");
            }
            put_back(store, &mine, "no_answer");
            let mut late_list = late().lock().unwrap_or_else(|e| e.into_inner());
            late_list.push_back((id.to_owned(), mine));
            while late_list.len() > LATE_MAX {
                late_list.pop_front();
            }
            Err("no_answer")
        }
    }
}

/// What the page is told when the live switch did not take: the code, and whether it should ask
/// again on the restart path (not when a later choice took this one's place).
pub fn not_live(why: &str) -> (&'static str, bool) {
    match why {
        "superseded" => ("model_superseded", false),
        _ => ("model_not_live", true),
    }
}

/// The old model back, and `seat.model_set_failed` said.
fn put_back(store: &aib_store::Store, p: &Pending, why: &str) {
    let Ok(ev) = crate::sessions::new_id("ev_") else {
        return;
    };
    let at = crate::sessions::now_rfc3339();
    let (model, pinned) = (p.was.0.as_deref(), p.was.1);
    // afb95 N1: the record as it truly is after (`to` is what ran, `model` null: the default)
    let said = json!({"seat": p.seat, "from": p.to, "to": p.from, "by": p.by,
        "restart": false, "put_back": true, "model": model, "pinned": pinned});
    let _ = store.restore_model_said(&p.seat, model, pinned, said, &ev, &at);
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
    was: (Option<String>, bool),
) -> Result<Value, &'static str> {
    let Ok(id) = crate::sessions::new_id(REQ_PREFIX) else {
        return Err("internal");
    };
    let in_turn = st.sessions.in_turn(seat);
    let waiter = (!in_turn).then(|| Arc::new(Waiter::default()));
    let mut p = Pending {
        seat: seat.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        by: by.to_owned(),
        was,
        waiter: waiter.clone(),
    };
    inherit_was(&mut p);
    let mine = Pending {
        waiter: None,
        ..p.clone()
    };
    let (store, i, said) = (
        st.store.clone(),
        id.clone(),
        json!({"seat": seat, "from": from, "to": to, "by": by, "restart": false}),
    );
    let started = tokio::task::spawn_blocking(move || start(&store, &i, p, said))
        .await
        .unwrap_or(false);
    if !started {
        return Err("not_written");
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
            put_back(&st.store, &p, "not_sent");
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
    after_wait(&st.store, &id, took, mine)?;
    Ok(json!({"live": true, "restart": false, "at": "now",
        "from": from, "to": to, "seat_id": seat, "model": to}))
}

/// N1: a seat that stopped or changed brand: its requests still out are dropped.
pub fn seat_ended(seat: &str) {
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|_, p| p.seat != seat);
    late()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, p)| p.seat != seat);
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

    const AT: &str = "2026-12-17T23:00:00Z";

    /// A store with one claude seat on `model`.
    fn store_with(dir: &std::path::Path, seat: &str, model: &str) -> aib_store::Store {
        let store = aib_store::Store::open(&dir.join("aibd.sqlite")).expect("store");
        let row = aib_store::Seat {
            seat_id: seat.to_owned(),
            name: seat.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let meta = aib_store::SeatMeta {
            seat_id: seat.to_owned(),
            provider: "claude".to_owned(),
            role: None,
            cwd: dir.display().to_string(),
            model: Some(model.to_owned()),
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: AT.to_owned(),
            mode: Some("work".to_owned()),
            axis_id: None,
            cabin: None,
        };
        let event = aib_store::NewEvent {
            event_id: format!("ev_{seat}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: seat.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let made = store.create_seat_with_meta(row, meta, event, None, 201, json!({}));
        assert!(made.is_ok(), "precondition: the seat");
        store
    }

    fn model_of(store: &aib_store::Store, seat: &str) -> Option<String> {
        store.seat_meta(seat).expect("meta").and_then(|m| m.model)
    }

    /// What `switch` does before it sends: the model written, the request out.
    fn ask(store: &aib_store::Store, seat: &str, id: &str, from: &str, to: &str) -> Pending {
        let said = json!({"seat": seat, "from": from, "to": to, "by": "page:t", "restart": false});
        let was = store
            .seat_meta(seat)
            .expect("meta")
            .map(|m| (m.model, m.model_pinned))
            .unwrap_or((None, false));
        let mut p = Pending {
            seat: seat.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            by: "page:t".to_owned(),
            was,
            waiter: Some(Arc::new(Waiter::default())),
        };
        inherit_was(&mut p);
        let mine = Pending {
            waiter: None,
            ..p.clone()
        };
        assert!(start(store, id, p, said), "precondition: written");
        mine
    }

    /// afb95 appendix 1 L3: the request is out before the model is written (an earlier wait
    /// ending in between is then superseded); a seat that is not there takes its request back.
    #[test]
    fn the_request_is_out_before_its_model_is_written() {
        let src = include_str!("model_live.rs").replace("\r\n", "\n");
        let at = src
            .find(concat!("fn start(", "store: &aib_store::Store"))
            .unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let out = body
            .find(concat!("begin(", "id, p);"))
            .expect("reason: not_begun");
        let written = body.find(concat!(".set_model_", "said(")).unwrap();
        assert!(out < written, "reason: written_before_out");
        let d = tempfile::tempdir().expect("dir");
        let store = store_with(d.path(), "seat_ml_there", "claude-opus-5-5");
        let p = Pending {
            seat: "seat_ml_not_there".to_owned(),
            from: "a".to_owned(),
            to: "b".to_owned(),
            by: "page:t".to_owned(),
            was: (None, false),
            waiter: None,
        };
        assert!(!start(&store, "aibd_model_gone_1", p, json!({})));
        assert!(
            !pending()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("aibd_model_gone_1"),
            "reason: request_left_out"
        );
    }

    fn success(id: &str) -> Value {
        json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": id, "response": {}}})
    }

    /// afb95 REVIEW-r45-relay-chain-stack M1: A asked, then B within the wait; A's wait ends with
    /// no answer (B took its place): nothing is put back, the record keeps B, the page is not
    /// sent to the restart path.
    #[test]
    fn a_choice_made_again_within_the_wait_keeps_the_second() {
        let d = tempfile::tempdir().expect("dir");
        let seat = "seat_ml_again";
        let store = store_with(d.path(), seat, "claude-opus-5-5");
        let a = ask(
            &store,
            seat,
            "aibd_model_again_a",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        let _b = ask(
            &store,
            seat,
            "aibd_model_again_b",
            "claude-sonnet-5-5",
            "claude-haiku-5-5",
        );
        assert_eq!(
            after_wait(&store, "aibd_model_again_a", None, a),
            Err("superseded")
        );
        assert_eq!(
            model_of(&store, seat).as_deref(),
            Some("claude-haiku-5-5"),
            "reason: earlier_wait_put_back_over_later_choice"
        );
        assert!(heard_in(Some(&store), &success("aibd_model_again_b")));
        assert_eq!(model_of(&store, seat).as_deref(), Some("claude-haiku-5-5"));
        assert_eq!(not_live("superseded"), ("model_superseded", false));
        assert_eq!(not_live("no_answer"), ("model_not_live", true));
        assert_eq!(not_live("refused"), ("model_not_live", true));
    }

    /// afb95 M1 L1: no answer in the wait puts the old model back; a success after it sets the
    /// record to what claude runs, unless the seat was asked for another model since.
    #[test]
    fn a_success_after_the_wait_sets_the_record_to_what_runs() {
        let d = tempfile::tempdir().expect("dir");
        let seat = "seat_ml_late";
        let store = store_with(d.path(), seat, "claude-opus-5-5");
        let a = ask(
            &store,
            seat,
            "aibd_model_late_a",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        assert_eq!(
            after_wait(&store, "aibd_model_late_a", None, a),
            Err("no_answer")
        );
        assert_eq!(model_of(&store, seat).as_deref(), Some("claude-opus-5-5"));
        assert!(heard_in(Some(&store), &success("aibd_model_late_a")));
        assert_eq!(
            model_of(&store, seat).as_deref(),
            Some("claude-sonnet-5-5"),
            "reason: late_success_left_the_old_model"
        );
        // again with no answer, then another choice: the late success no longer counts
        let c = ask(
            &store,
            seat,
            "aibd_model_late_c",
            "claude-sonnet-5-5",
            "claude-haiku-5-5",
        );
        assert_eq!(
            after_wait(&store, "aibd_model_late_c", None, c),
            Err("no_answer")
        );
        let _e = ask(
            &store,
            seat,
            "aibd_model_late_e",
            "claude-sonnet-5-5",
            "claude-opus-5-5",
        );
        assert!(heard_in(Some(&store), &success("aibd_model_late_c")));
        assert_eq!(
            model_of(&store, seat).as_deref(),
            Some("claude-opus-5-5"),
            "reason: late_success_over_a_later_choice"
        );
    }

    /// aeb5c 12-18 (pv8): a switch that did not take puts back exactly what the seat had: a
    /// seat on its brand's default stays on it, unpinned; a pinned seat stays pinned on its model.
    #[test]
    fn a_switch_not_taken_puts_back_the_default_or_the_pin_as_it_was() {
        let d = tempfile::tempdir().expect("dir");
        let store = store_with(d.path(), "seat_ml_default", "claude-opus-5-5");
        let dflt = "seat_ml_default";
        let pin = "seat_ml_pinned";
        std::fs::create_dir_all(d.path().join("p")).expect("dir");
        let pinned = store_with(&d.path().join("p"), pin, "claude-opus-5-5");
        // on the default: no model, not pinned
        let ev = |n: &str| format!("ev_restore_{n}");
        assert!(store
            .restore_model_said(dflt, None, false, json!({}), &ev("a"), AT)
            .expect("reason: default_not_written"));
        let meta = |s: &aib_store::Store, seat: &str| {
            let m = s.seat_meta(seat).expect("meta").expect("there");
            (m.model, m.model_pinned)
        };
        assert_eq!(
            meta(&store, dflt),
            (None, false),
            "precondition: on the default"
        );
        // refused
        let _a = ask(
            &store,
            dflt,
            "aibd_model_dflt_a",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        assert_eq!(
            meta(&store, dflt),
            (Some("claude-sonnet-5-5".to_owned()), true),
            "precondition: the choice written"
        );
        assert!(heard_in(Some(&store), &refusal("aibd_model_dflt_a")));
        assert_eq!(
            meta(&store, dflt),
            (None, false),
            "reason: default_pinned_on_refusal"
        );
        // no answer in the wait
        let b = ask(
            &store,
            dflt,
            "aibd_model_dflt_b",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        assert_eq!(
            after_wait(&store, "aibd_model_dflt_b", None, b),
            Err("no_answer")
        );
        assert_eq!(
            meta(&store, dflt),
            (None, false),
            "reason: default_pinned_on_no_answer"
        );
        // a pinned seat stays pinned on its own model
        assert!(pinned
            .restore_model_said(pin, Some("claude-haiku-5-5"), true, json!({}), &ev("p"), AT)
            .expect("precondition: pinned"));
        let _c = ask(
            &pinned,
            pin,
            "aibd_model_pin_c",
            "claude-haiku-5-5",
            "claude-sonnet-5-5",
        );
        assert!(heard_in(Some(&pinned), &refusal("aibd_model_pin_c")));
        assert_eq!(
            meta(&pinned, pin),
            (Some("claude-haiku-5-5".to_owned()), true),
            "reason: pin_lost_on_refusal"
        );
        // an unpinned seat on a model stays unpinned
        assert!(pinned
            .restore_model_said(
                pin,
                Some("claude-haiku-5-5"),
                false,
                json!({}),
                &ev("q"),
                AT
            )
            .expect("precondition: unpinned"));
        let _e = ask(
            &pinned,
            pin,
            "aibd_model_pin_e",
            "claude-haiku-5-5",
            "claude-sonnet-5-5",
        );
        assert!(heard_in(Some(&pinned), &refusal("aibd_model_pin_e")));
        assert_eq!(
            meta(&pinned, pin),
            (Some("claude-haiku-5-5".to_owned()), false),
            "reason: unpinned_pinned_on_refusal"
        );
        assert!(
            store
                .restore_model_said(dflt, Some(""), false, json!({}), &ev("z"), AT)
                .is_err(),
            "reason: empty_model_written"
        );
    }

    /// afb95 REVIEW-r45pv8c2b M1: two picks in a row, both refused (or the first's wait ended
    /// with no answer): what is put back is what the seat had before the first.
    #[test]
    fn two_picks_in_a_row_both_refused_put_back_what_was_before_the_first() {
        let d = tempfile::tempdir().expect("dir");
        let dflt = "seat_ml_two_default";
        let store = store_with(d.path(), dflt, "claude-opus-5-5");
        let ev = |n: &str| format!("ev_two_{n}");
        let meta = |s: &aib_store::Store, seat: &str| {
            let m = s.seat_meta(seat).expect("meta").expect("there");
            (m.model, m.model_pinned)
        };
        assert!(store
            .restore_model_said(dflt, None, false, json!({}), &ev("a"), AT)
            .expect("precondition: default"));
        let _x = ask(
            &store,
            dflt,
            "aibd_model_two_x",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        let _y = ask(
            &store,
            dflt,
            "aibd_model_two_y",
            "claude-opus-5-5",
            "claude-haiku-5-5",
        );
        assert!(heard_in(Some(&store), &refusal("aibd_model_two_y")));
        assert_eq!(
            meta(&store, dflt),
            (None, false),
            "reason: second_put_back_the_first"
        );
        // the first's wait ended with no answer, then a second pick refused
        let x = ask(
            &store,
            dflt,
            "aibd_model_two_x2",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        );
        assert_eq!(
            after_wait(&store, "aibd_model_two_x2", None, x),
            Err("no_answer")
        );
        let _y = ask(
            &store,
            dflt,
            "aibd_model_two_y2",
            "claude-opus-5-5",
            "claude-haiku-5-5",
        );
        assert!(heard_in(Some(&store), &refusal("aibd_model_two_y2")));
        assert_eq!(
            meta(&store, dflt),
            (None, false),
            "reason: late_first_put_back"
        );
        // a pinned seat: two picks, both refused
        let pin = "seat_ml_two_pinned";
        std::fs::create_dir_all(d.path().join("p")).expect("dir");
        let pinned = store_with(&d.path().join("p"), pin, "claude-opus-5-5");
        assert!(pinned
            .restore_model_said(pin, Some("claude-haiku-5-5"), true, json!({}), &ev("p"), AT)
            .expect("precondition: pinned"));
        let _x = ask(
            &pinned,
            pin,
            "aibd_model_two_px",
            "claude-haiku-5-5",
            "claude-sonnet-5-5",
        );
        let _y = ask(
            &pinned,
            pin,
            "aibd_model_two_py",
            "claude-haiku-5-5",
            "claude-opus-5-5",
        );
        assert!(heard_in(Some(&pinned), &refusal("aibd_model_two_py")));
        assert_eq!(
            meta(&pinned, pin),
            (Some("claude-haiku-5-5".to_owned()), true),
            "reason: second_put_back_the_first"
        );
    }

    fn refusal(id: &str) -> Value {
        json!({"type": "control_response", "response": {"subtype": "error",
            "request_id": id, "error": "no such model"}})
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
