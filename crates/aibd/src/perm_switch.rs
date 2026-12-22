//! r41 perm.switch (9ad07 12-16, Andy 選甲): the page's permission switches for one open seat.
//! `act seat_perm_set {seat_id, items, ticket?, idem_key?}` from the built-in page of this
//! pairing only.
//!
//! - The page sends every item on or off ([`crate::perm_tpl::ITEMS`], all eleven). aibd picks
//!   the seat's mode itself ([`base_for`]): the lowest of safe < work < dgrs that gives every
//!   item switched on. What the seat then holds is what that mode gives, less 第二大腦 when it
//!   is switched off ([`effective`]; only that item can be taken away today). An item no mode
//!   gives (人格提案, 連主機) is refused (`item_not_enforceable`), never half given.
//! - Raising (a higher mode, or any item on that the seat does not hold now) asks the owner's
//!   fingerprint first; the window names the mode it goes from and to, and every item turned
//!   on ([`window_line`]). The ticket is bound to the seat, both modes and the items. Lowering
//!   asks nothing.
//! - Either way it takes effect at a restart: the seat's running session is stopped (refused in
//!   a turn, `seat_busy`; a stop not confirmed, `stop_unconfirmed`: nothing written either
//!   way), `seat_meta.mode` is written ([`aib_store::Store::set_mode`], compare-and-set), the
//!   seat's permission row gets the change waiting for its restart, and aibd starts it again in
//!   the conversation it keeps (`--resume`, [`crate::revive::restart`]). A lowering inside
//!   完全權限 leaves the seat stopped for the owner's own 重開, as a template's does.
//! - A host seat's permissions stay fixed in this version.
//! - Every step is an event ([`EVENT`], R13): `pending`, `restarting`, `done`, `failed` + `why`.
//!
//! Threat model (for afb95):
//! - A page that is not the owner's: refused unless the built-in page of this pairing
//!   (`carried`, a user folder page: 403). A raise still needs the owner's own fingerprint.
//! - Replay: a ticket is the owner_ok one — used once, for this very ask (seat, from, to, the
//!   items' normal form), from the same page, in time. Another seat, another set or another
//!   page is not approved.
//! - A seat raising itself: a seat has no pairing and cannot call this act; a seat that writes
//!   aibd's database or its page files is the same-user threat aibd's own checks do not cover
//!   (R24) — the fingerprint window shows what is turned on, and that is the guard.
//! - r41 residual risk (afb95 q_8746 R1, REVIEW-r41-perm-R1-R3): the guard is the owner's own
//!   check at the switch and at a seat's open, plus the work seat's sandbox (it cannot write
//!   aibd's data folder: seats::deny_rest_in_work_settings, knives-work-deny-trusted-c2f0b).
//!   What is stored after it is a record, not a guard (P10 / R24): `seat_meta.mode` (aibd.sqlite)
//!   and the `seat_perm` row (messages.sqlite) carry no signature and are read unchecked at a
//!   restart (perm_apply::at_restart), by [`crate::perm_apply::holds`] and at an open
//!   (seats.rs drop_tools). Only a dgrs seat or another program of this user can write them, and
//!   those already run anything as the user.
//! - A raise is bound to its own restart (afb95 R2): the restart failing takes it back (mode
//!   too, compare-and-set; not matching: the lowest, `seat.perm.rolled_back_conflict`); a raise
//!   still waiting past its time ([`crate::perm_apply::pending_fresh`]) is dropped at the next
//!   start, which starts the seat at the mode put back.

use crate::api::AppState;
use crate::perm_apply::{refuse, Change};
use crate::perm_tpl::{gives_now, needs_owner_change, turned_on, Items, DROPPABLE_NOW, ITEMS};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

/// The act kind.
pub const KIND: &str = "seat_perm_set";
/// The fingerprint operation of a switch that raises.
pub const OP: &str = "seat.perm_switch";
/// The event of every step.
pub const EVENT: &str = "seat.perm.switch";
/// The modes a switch can set, lowest first.
pub const MODES: [&str; 3] = ["safe", "work", "dgrs"];

/// A mode's words in the window.
pub fn mode_words(mode: &str) -> &'static str {
    match mode {
        "safe" => "討論研究",
        "work" => "沙盒開發",
        "dgrs" => "完全權限",
        "host" => "管理主機",
        _ => "?",
    }
}

/// The items switched on that no mode gives.
pub fn unheld(items: &Items) -> Vec<&'static str> {
    items
        .keys_on()
        .into_iter()
        .filter(|k| !gives_now("dgrs").contains(k))
        .collect()
}

/// The lowest mode that gives every item switched on (`None`: one no mode gives).
pub fn base_for(items: &Items) -> Option<&'static str> {
    MODES.into_iter().find(|m| {
        let gives = gives_now(m);
        items.keys_on().iter().all(|k| gives.contains(k))
    })
}

/// What a seat of `base` holds with these switches: what the mode gives, less each item that
/// can be taken away ([`DROPPABLE_NOW`]) and is switched off.
pub fn effective(base: &str, items: &Items) -> Items {
    let kept: Vec<&str> = gives_now(base)
        .iter()
        .copied()
        .filter(|k| items.on(k) || !DROPPABLE_NOW.contains(k))
        .collect();
    Items::from_keys(&kept)
}

/// Whether the built-in page may start a seat in `mode` on this machine, as its open does: safe
/// always, work in a preview, work and dgrs with the machine's dgrs switch.
pub fn page_opens(mode: &str, preview: bool, dgrs_on: bool) -> bool {
    match mode {
        "safe" => true,
        "work" => preview || dgrs_on,
        "dgrs" => dgrs_on,
        _ => false,
    }
}

/// What a switch from (`from`, `old`) to (`to`, `new`) is.
pub fn change(from: &str, old: &Items, to: &str, new: &Items) -> Change {
    if from == to && old == new {
        Change::Same
    } else if needs_owner_change(from, old, to, new) {
        Change::Raise
    } else {
        Change::Lower
    }
}

/// afb95 REVIEW-r41-A1-bodies M1: the change judged against the lowest of what the seat has —
/// its mode (`seat_meta.mode`, which a lower, a failed restart or a conflict may have put below
/// its row), what waits for its restart (`pending`), and the row it was last started with
/// (`now`). A raise over any of them is a raise (the owner is asked), so a seat lowered or put
/// at the lowest is never put back up without the fingerprint. With it, the base and items the
/// window says it goes from (the first of mode, pending, now it raises over).
pub fn change_over(
    mode: &str,
    now_base: &str,
    now: &Items,
    pending: Option<(&str, &Items)>,
    to: &str,
    new: &Items,
) -> (Change, String, Items) {
    let mode_held = crate::perm_apply::mode_items(mode);
    let mut over: Vec<(&str, &Items)> = vec![(mode, &mode_held)];
    over.extend(pending);
    over.push((now_base, now));
    for (base, held) in over {
        if change(base, held, to, new) == Change::Raise {
            return (Change::Raise, base.to_owned(), *held);
        }
    }
    (change(now_base, now, to, new), now_base.to_owned(), *now)
}

/// The seat's five-character code (`seat_18992d04…` → `18992`).
pub fn seat_code(seat_id: &str) -> String {
    seat_id
        .strip_prefix("seat_")
        .unwrap_or(seat_id)
        .chars()
        .take(5)
        .collect()
}

/// The window's line: which seat (its persona's name and code), from which mode to which,
/// every item turned on, restart said. Never cut (afb95 2): longer than the window shows whole
/// ([`crate::owner_ok::RESOURCE_MAX`]) is refused before anyone is asked.
pub fn window_line(who: &str, from: &str, to: &str, raised: &[&str]) -> String {
    let word = |k: &str| ITEMS.iter().find(|(x, _)| *x == k).map_or("?", |(_, w)| *w);
    let mut s = format!(
        "{who} · 權限 {} → {}(重開這一位後生效)",
        mode_words(from),
        mode_words(to)
    );
    if !raised.is_empty() {
        let r: Vec<&str> = raised.iter().copied().map(word).collect();
        s.push_str(&format!(";這次多開 {}", r.join("、")));
    }
    s
}

/// Which seat, as the window says it (afb95 S1): its persona's name as aibd reads it now and
/// its five-character code; never words the page sent.
pub async fn seat_who(st: &AppState, seat_id: &str) -> String {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let uid = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .and_then(|m| m.persona_uid);
    let name = match uid {
        Some(u) => crate::seats::persona_name_or_uid(st, &u).await,
        None => "?".to_owned(),
    };
    format!("{name} @{}", seat_code(seat_id))
}

/// Whether the window shows `line` whole (afb95 2: refused, never cut).
pub fn fits(line: &str) -> bool {
    line.chars().count() <= crate::owner_ok::RESOURCE_MAX
}

/// The owner's ask for a raise: bound to the seat, both modes, the items and the page's
/// one-time request id (`idem_key`).
#[allow(clippy::too_many_arguments)]
pub fn ask(
    seat: &str,
    who: &str,
    request: &str,
    from: &str,
    to: &str,
    new: &Items,
    raised: &[&str],
    by: String,
) -> crate::owner_ok::Ask {
    let params = serde_json::to_vec(&json!({
        "seat": seat, "request": request, "from": from, "to": to, "items": new.json(),
    }))
    .unwrap_or_default();
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: window_line(who, from, to, raised),
        params,
        by,
    }
}

/// The requests whose ticket was taken (`seat|idem_key`): sent again, 409 `request_used`
/// (afb95 2, 9ad07 3b). Kept while aibd runs, as the tickets are.
fn used() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static U: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    U.get_or_init(Default::default)
}

/// The body's fields: `(seat_id, items, idem_key, ticket)`; `None` when anything is missing,
/// odd or more.
pub fn fields(body: &Value) -> Option<(String, Items, String, Option<String>)> {
    let o = body.as_object()?;
    if !o.keys().all(|k| {
        matches!(
            k.as_str(),
            "type" | "seat_id" | "items" | "ticket" | "idem_key"
        )
    }) {
        return None;
    }
    let seat = o
        .get("seat_id")?
        .as_str()
        .filter(|s| aib_store::ranks::key_ok(s))?
        .to_owned();
    let items = Items::parse(o.get("items")?)?;
    let idem = o
        .get("idem_key")?
        .as_str()
        .filter(|k| (1..=128).contains(&k.len()))?
        .to_owned();
    let ticket = match o.get("ticket") {
        None => None,
        Some(t) => Some(t.as_str()?.to_owned()),
    };
    Some((seat, items, idem, ticket))
}

async fn said(st: &AppState, seat_id: &str, state: &str, more: Value) {
    let mut p = json!({"seat_id": seat_id, "state": state});
    if let (Some(p), Some(m)) = (p.as_object_mut(), more.as_object()) {
        for (k, v) in m {
            p.insert(k.clone(), v.clone());
        }
    }
    crate::seats::side_event(st, "seat_perm", EVENT, p).await;
}

/// `seat_perm_set`: the caller ([`crate::seat_input`]) refused a user folder page and a
/// carried pairing; `by` is `page:<pairing>`.
pub async fn act(st: AppState, body: Value, by: String) -> Response {
    let Some((seat_id, asked, idem, ticket)) = fields(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, seat_id, items (all eleven, each true or false), idem_key, ticket?}",
        );
    };
    let Some(mut to) = base_for(&asked) else {
        return (
            StatusCode::CONFLICT,
            Json(json!({"error": {"code": "item_not_enforceable",
                "message": "有幾項這一版沒有任何模式給得了,沒有換", "items": unheld(&asked)}})),
        )
            .into_response();
    };
    let (mode, now, pending, now_state, pending_state) =
        match crate::perm_apply::now_of(&st, &seat_id).await {
            Ok(x) => x,
            Err(r) => return *r,
        };
    if mode == "host" {
        return refuse(
            StatusCode::CONFLICT,
            "template_base",
            "a host seat's permissions are fixed in this version",
        );
    }
    if !MODES.contains(&mode.as_str()) {
        return refuse(
            StatusCode::CONFLICT,
            "mode_unknown",
            "this seat's mode is not one a switch knows",
        );
    }
    // what the seat runs with now, judged against the lowest of its mode, what waits and its
    // row (afb95 M1): a seat put below its row is raised only with the owner
    let mut new = effective(to, &asked);
    // what a template took from this work seat stays off unless it is asked for
    let provider = crate::perm_less::provider_of(&st, &seat_id).await;
    let has = pending.as_ref().unwrap_or(&now);
    new = crate::perm_less::still_off(&provider, &mode, has, &asked, to, new);
    let waits = pending_state
        .as_ref()
        .map(|p| p.base.as_str())
        .zip(pending.as_ref());
    let (ch, from, from_items) = change_over(&mode, &now_state.base, &now, waits, to, &new);
    if ch == Change::Same && pending_state.is_none() && from == mode {
        return Json(json!({"seat_id": seat_id, "unchanged": true, "mode": to,
            "items": serde_json::from_str::<Value>(&new.json()).ok()}))
        .into_response();
    }
    if st.sessions.in_turn(&seat_id) {
        return refuse(
            StatusCode::CONFLICT,
            "seat_busy",
            "the seat is in a turn now; switch its permissions when the turn is over",
        );
    }
    // afb95 r41 M2 (DNW30): held from here through its restart, so no other start (a page's
    // 重開, a relay, a clear, aibd's own start) comes between the stop and the restart with the
    // mode as it was: a lowering never leaves a session running above it
    let Some(_held) = crate::revive::hold(&seat_id) else {
        return refuse(
            StatusCode::CONFLICT,
            "seat_restarting",
            "the seat is being started or cleared now; switch its permissions when that is done",
        );
    };
    // said before anyone is asked: a mode the page could not open a seat in on this machine
    // (seat_input's page open: safe always, work in a preview, the rest with the dgrs switch)
    if to != mode
        && !page_opens(
            to,
            crate::preview::is_preview(),
            crate::seat_input::dgrs_input_on(),
        )
    {
        return refuse(
            StatusCode::FORBIDDEN,
            "dgrs_needs_switch",
            "this machine has not turned dgrs seats on for the page (AIBD_SEAT_INPUT_DGRS=1)",
        );
    }
    // 重開時補核工作資料夾 (afb95 12-19): the seat would not start in this mode in its folder.
    // Up: refused before the owner is asked. Down: to the lowest, and said
    let mut folder_why = None;
    if ch == Change::Raise {
        if let Err(code) = crate::work_folder::before_window(&st, &seat_id, to, None).await {
            let w = crate::work_folder::words(code).unwrap_or_default();
            return refuse(StatusCode::CONFLICT, code, w);
        }
    } else if let Err(code) = crate::work_folder::of_seat(&st, &seat_id, to, None).await {
        // a record not read just now takes nobody lower: the start asks again
        if code != crate::work_folder::NOT_READ {
            folder_why = Some(code);
            to = crate::perm_apply::LOWEST;
            new = effective(to, &asked);
        }
    }
    let (ch, from, from_items) = if folder_why.is_some() {
        change_over(&mode, &now_state.base, &now, waits, to, &new)
    } else {
        (ch, from, from_items)
    };
    if ch == Change::Raise {
        let raised = turned_on(&from_items, &new);
        let who = seat_who(&st, &seat_id).await;
        let mut a = ask(&seat_id, &who, &idem, &from, to, &new, &raised, by.clone());
        // 暫時提權 (r4 §一 7): turned on while the seat is raised for a time, it goes with the raise
        if matches!(crate::perm_raise_do::holds(&seat_id), Some(Some(_))) {
            a.resource.push_str(";到時間一起收回");
        }
        if !fits(&a.resource) {
            return refuse(
                StatusCode::CONFLICT,
                "window_too_long",
                "the window could not say all of it; nothing asked, nothing switched",
            );
        }
        let key = format!("{seat_id}|{idem}");
        let Some(t) = ticket else {
            return crate::repos::asked(&a);
        };
        if used()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&key)
        {
            return refuse(
                StatusCode::CONFLICT,
                "request_used",
                "this request was already switched with its ticket",
            );
        }
        if !crate::owner_ok::approved_for(&t, &a) {
            return crate::repos::not_approved();
        }
        used().lock().unwrap_or_else(|e| e.into_inner()).insert(key);
    }
    // the seat_perm log's own words (the store takes lower / raise_pending / revoke; the page's
    // PT_ACT names them): the change waits in pending until the restart below takes it
    let action = if ch == Change::Raise {
        "raise_pending"
    } else {
        "lower"
    };
    let keys = new.keys_on();
    said(
        &st,
        &seat_id,
        "pending",
        json!({"from": from, "to": to, "items": keys, "action": action, "by": by}),
    )
    .await;
    // stopped first: nothing is written while the old session may still run
    let running: Vec<String> = st
        .sessions
        .list()
        .into_iter()
        .filter(|x| x.seat_id.as_deref() == Some(seat_id.as_str()))
        .filter(|x| matches!(x.state, "running" | "pending"))
        .map(|x| x.id)
        .collect();
    for id in running {
        let s = st.sessions.clone();
        let stopped =
            tokio::task::spawn_blocking(move || s.stop(&id, crate::sessions::DEFAULT_GRACE)).await;
        if !matches!(stopped, Ok(Ok(ref rec)) if !rec.holds_slot) {
            said(&st, &seat_id, "failed", json!({"why": "stop_unconfirmed"})).await;
            return refuse(
                StatusCode::CONFLICT,
                "stop_unconfirmed",
                "沒確認它停了,權限沒有換;請到它那格看一下",
            );
        }
    }
    let state = aib_store::PermState {
        tpl_uid: format!("mode.{to}"),
        tpl_rev: 1,
        base: to.to_owned(),
        items_json: new.json(),
    };
    let open_def = aib_store::PermState {
        tpl_uid: format!("mode.{mode}"),
        tpl_rev: 1,
        base: mode.clone(),
        items_json: crate::perm_apply::mode_items(&mode).json(),
    };
    let waiting = state.clone();
    let (store, db, id, m, t2, who, act_word) = (
        st.store.clone(),
        st.messages.clone(),
        seat_id.clone(),
        mode.clone(),
        to.to_owned(),
        by.clone(),
        action.to_owned(),
    );
    let written = tokio::task::spawn_blocking(move || -> Result<(), &'static str> {
        let at = crate::sessions::now_rfc3339();
        if m != t2 {
            let ev = crate::sessions::new_id("ev_").map_err(|_| "internal")?;
            if !store
                .set_mode(&id, &t2, &m, &ev, &at)
                .map_err(|_| "internal")?
            {
                return Err("perm_changed");
            }
        }
        let w = db.seat_perm_pend_if(
            &id,
            &state,
            &now_state,
            pending_state.as_ref(),
            &act_word,
            &who,
            &at,
            None,
            Some(&open_def),
        );
        if matches!(w, Ok(aib_store::PermWrite::Done(_))) {
            return Ok(());
        }
        // the mode goes back: the seat never starts in a mode its row does not say
        if m != t2 {
            let back = crate::sessions::new_id("ev_").map_err(|_| "internal")?;
            if !store.set_mode(&id, &m, &t2, &back, &at).is_ok_and(|x| x) {
                // afb95 R2(i): the way back did not match: never left where the switch put it
                let low = crate::perm_apply::lowest_after_conflict(
                    &store,
                    &db,
                    &id,
                    "aibd:perm_switch",
                    &at,
                );
                return Err(if low { CONFLICT_LOWEST } else { "internal" });
            }
        }
        match w {
            Ok(aib_store::PermWrite::Conflict) => Err("perm_changed"),
            _ => Err("internal"),
        }
    })
    .await
    .unwrap_or(Err("internal"));
    if let Err(code) = written {
        said(&st, &seat_id, "failed", json!({"why": code})).await;
        if code == CONFLICT_LOWEST {
            conflict_said(&st, &seat_id, "not_written").await;
        }
        return if code == "perm_changed" || code == CONFLICT_LOWEST {
            refuse(
                StatusCode::CONFLICT,
                "perm_changed",
                "權限狀態已變更,請重整後再試",
            )
        } else {
            refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", "not written")
        };
    }
    let items_out = serde_json::from_str::<Value>(&new.json()).ok();
    // a lowering inside 完全權限 waits for the owner's own 重開 (as a template's lowering)
    if ch != Change::Raise && crate::perm_apply::restart_waits_for_owner(to) {
        said(
            &st,
            &seat_id,
            "failed",
            json!({"why": "restart_asks_owner"}),
        )
        .await;
        return Json(json!({"seat_id": seat_id, "mode": to, "items": items_out,
            "pending_restart": true, "restart_asks_owner": true, "stopped": true}))
        .into_response();
    }
    said(&st, &seat_id, "restarting", json!({})).await;
    let by_json = json!({"page": "built_in", "perm_switch": to});
    match crate::revive::restart_held(&st, &seat_id, by_json).await {
        Ok(session_id) => {
            said(&st, &seat_id, "done", json!({"session_id": session_id})).await;
            let mut b = json!({"seat_id": seat_id, "mode": to, "items": items_out,
                "restarting": true, "session_id": session_id});
            if let Some(c) = folder_why {
                b["lowered_further"] = json!(c);
            }
            Json(b).into_response()
        }
        Err(e) => {
            let why = match e {
                crate::revive::NotRestarted::Skip(s) => s.as_str(),
                crate::revive::NotRestarted::Running => "seat_running",
                crate::revive::NotRestarted::Archived => "seat_archived",
                crate::revive::NotRestarted::Unknown => "seat_not_found",
                crate::revive::NotRestarted::Unread => "seat_unread",
            };
            // afb95 R2: the owner's raise was for this restart; it failed, so the raise is
            // taken back now (the mode too), never applied by a later start
            if ch == Change::Raise {
                let (back, conflict) = rolled_back(&st, &seat_id, &waiting, &mode, to).await;
                if conflict {
                    conflict_said(&st, &seat_id, "restart_failed").await;
                }
                let now_mode = if conflict {
                    crate::perm_apply::LOWEST
                } else {
                    mode.as_str()
                };
                said(
                    &st,
                    &seat_id,
                    "failed",
                    json!({"why": why, "rolled_back": back}),
                )
                .await;
                return Json(
                    json!({"seat_id": seat_id, "mode": now_mode, "restart_failed": true,
                    "why": why, "rolled_back": back, "conflict": conflict}),
                )
                .into_response();
            }
            said(&st, &seat_id, "failed", json!({"why": why})).await;
            Json(json!({"seat_id": seat_id, "mode": to, "items": items_out,
                "pending_restart": true, "restart_failed": true, "why": why}))
            .into_response()
        }
    }
}

/// A write's way back that did not match, put at the lowest (afb95 R2(i)).
const CONFLICT_LOWEST: &str = "perm_conflict_lowest";

async fn conflict_said(st: &AppState, seat_id: &str, why: &str) {
    crate::seats::side_event(
        st,
        "seat_perm",
        "seat.perm.rolled_back_conflict",
        json!({"seat_id": seat_id, "to": crate::perm_apply::LOWEST, "why": why}),
    )
    .await;
}

/// A raise whose restart failed taken back (afb95 R2): the change waiting for it dropped (only
/// while it is still `waiting`), and the seat's mode back from `to` to `from`, compare-and-set.
/// `(written, conflict)`: either not matching (moved meanwhile), the seat is put at the lowest
/// instead ([`crate::perm_apply::lowest_after_conflict`], R2(i)), never left raised.
///
/// What the reply's `rolled_back` / `conflict` say (afb95 REVIEW-r41-perm-R1-R3 appendix 2 N5):
/// - `rolled_back: true, conflict: false`: the raise was dropped and the mode is `from` again.
/// - `rolled_back: true, conflict: true`: the way back did not match (the mode or the waiting
///   change moved meanwhile, e.g. lowered in between); the seat is at the lowest, never put
///   back up to `from`.
/// - `rolled_back: false, conflict: true`: not even the lowest could be written in full (a
///   store error or another change racing it); what is stored is whatever the last matching
///   write left, which is the owner's approved mode or one lowered after it, never more; the
///   next start reads it again ([`crate::perm_apply::stale_raise_dropped`]).
async fn rolled_back(
    st: &AppState,
    seat_id: &str,
    waiting: &aib_store::PermState,
    from: &str,
    to: &str,
) -> (bool, bool) {
    let (db, store, id, w, f, t) = (
        st.messages.clone(),
        st.store.clone(),
        seat_id.to_owned(),
        waiting.clone(),
        from.to_owned(),
        to.to_owned(),
    );
    tokio::task::spawn_blocking(move || {
        let at = crate::sessions::now_rfc3339();
        let dropped = matches!(
            db.seat_perm_drop_pending(&id, &w, "aibd:restart_failed", &at),
            Ok(aib_store::PermWrite::Done(_))
        );
        let back = dropped
            && (f == t
                || crate::sessions::new_id("ev_")
                    .is_ok_and(|ev| store.set_mode(&id, &f, &t, &ev, &at).is_ok_and(|x| x)));
        if back {
            return (true, false);
        }
        (
            crate::perm_apply::lowest_after_conflict(&store, &db, &id, "aibd:restart_failed", &at),
            true,
        )
    })
    .await
    .unwrap_or((false, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// afb95 S1: the page sends no window words: a body with `what` (or anything else) is not
    /// a switch.
    #[test]
    fn the_page_gives_no_window_words() {
        let items: Value = serde_json::from_str(&Items::from_keys(&["chat"]).json()).unwrap();
        let body = json!({"type": KIND, "seat_id": "seat_a1", "items": items, "idem_key": "k"});
        assert!(fields(&body).is_some(), "reason: plain_switch_refused");
        let mut with = body.clone();
        with["what"] = json!("只是換個顏色");
        assert!(fields(&with).is_none(), "reason: page_words_taken");
    }

    #[test]
    fn the_mode_is_the_lowest_that_gives_every_item_switched_on() {
        assert_eq!(base_for(&Items::from_keys(&["chat"])), Some("safe"));
        assert_eq!(base_for(&Items::from_keys(&[])), Some("safe"));
        assert_eq!(base_for(&Items::from_keys(&["chat", "code"])), Some("work"));
        assert_eq!(base_for(&Items::from_keys(&["brain"])), Some("work"));
        assert_eq!(base_for(&Items::from_keys(&["chat", "net"])), Some("dgrs"));
        assert_eq!(base_for(&Items::from_keys(&["push"])), Some("dgrs"));
        // an item no mode gives: none, and it is named
        assert_eq!(base_for(&Items::from_keys(&["chat", "persona"])), None);
        assert_eq!(base_for(&Items::from_keys(&["host"])), None);
        assert_eq!(
            unheld(&Items::from_keys(&["chat", "persona", "host"])),
            vec!["persona", "host"]
        );
        assert!(unheld(&Items::from_keys(&["chat", "net"])).is_empty());
    }

    #[test]
    fn a_seat_holds_what_its_mode_gives_less_the_brain_when_switched_off() {
        let w = effective("work", &Items::from_keys(&["chat", "code"]));
        assert_eq!(w, Items::from_keys(&["chat", "code", "own", "cmd"]));
        let w = effective("work", &Items::from_keys(&["chat", "brain"]));
        assert_eq!(
            w,
            Items::from_keys(&["chat", "code", "own", "cmd", "brain"])
        );
        let d = effective("dgrs", &Items::from_keys(&["net"]));
        assert!(d.on("any") && d.on("push") && d.on("net") && !d.on("brain"));
        assert_eq!(
            effective("safe", &Items::from_keys(&[])),
            Items::from_keys(&["chat"])
        );
    }

    #[test]
    fn a_switch_starts_only_a_mode_the_page_could_open_here() {
        assert!(page_opens("safe", false, false));
        assert!(!page_opens("work", false, false));
        assert!(page_opens("work", true, false));
        assert!(page_opens("work", false, true));
        assert!(!page_opens("dgrs", true, false));
        assert!(page_opens("dgrs", false, true));
        assert!(!page_opens("host", true, true));
    }

    #[test]
    fn up_a_mode_or_an_item_on_is_a_raise_and_down_is_not() {
        let safe = Items::from_keys(gives_now("safe"));
        let work = Items::from_keys(gives_now("work"));
        let work_nb = effective("work", &Items::from_keys(&["code"]));
        assert_eq!(change("safe", &safe, "work", &work), Change::Raise);
        assert_eq!(change("work", &work, "safe", &safe), Change::Lower);
        assert_eq!(change("work", &work, "work", &work_nb), Change::Lower);
        assert_eq!(change("work", &work_nb, "work", &work), Change::Raise);
        assert_eq!(change("work", &work, "work", &work), Change::Same);
        let dgrs = Items::from_keys(gives_now("dgrs"));
        assert_eq!(change("work", &work, "dgrs", &dgrs), Change::Raise);
        assert_eq!(change("dgrs", &dgrs, "work", &work), Change::Lower);
    }

    /// afb95 REVIEW-r41-A1-bodies M1: put below its row (a conflict, a lower waiting for its
    /// restart, a failed restart), sending the row's own items back is a raise; sending what the
    /// seat has is not (too strict the other way).
    #[test]
    fn a_seat_put_below_its_row_is_raised_back_only_with_the_owner() {
        let safe = Items::from_keys(gives_now("safe"));
        let work = Items::from_keys(gives_now("work"));
        // after a conflict: mode safe, a lower to safe waiting, the row still work
        let (ch, from, held) =
            change_over("safe", "work", &work, Some(("safe", &safe)), "work", &work);
        assert_eq!(ch, Change::Raise, "reason: conflict_raised_back_unasked");
        assert_eq!(
            (from.as_str(), &held),
            ("safe", &safe),
            "reason: window_from"
        );
        // the mode lowered with nothing waiting (a failed restart put it back)
        let (ch, ..) = change_over("safe", "work", &work, None, "work", &work);
        assert_eq!(
            ch,
            Change::Raise,
            "reason: mode_lowered_raised_back_unasked"
        );
        // a lower waiting, the mode not yet moved
        let (ch, ..) = change_over("work", "work", &work, Some(("safe", &safe)), "work", &work);
        assert_eq!(
            ch,
            Change::Raise,
            "reason: pending_lower_raised_back_unasked"
        );
        // too strict the other way: what the seat has, or less, is never a raise
        let (ch, ..) = change_over("safe", "work", &work, Some(("safe", &safe)), "safe", &safe);
        assert_ne!(ch, Change::Raise, "reason: lowest_asks_owner");
        let (ch, from, _) = change_over("work", "work", &work, None, "work", &work);
        assert_eq!(
            (ch, from.as_str()),
            (Change::Same, "work"),
            "reason: same_asks_owner"
        );
        let (ch, from, held) = change_over("work", "safe", &safe, None, "work", &work);
        assert_eq!(ch, Change::Raise, "reason: plain_raise_unasked");
        assert_eq!(
            (from.as_str(), &held),
            ("safe", &safe),
            "reason: plain_window_from"
        );
    }

    #[test]
    fn the_window_names_both_modes_and_every_item_turned_on() {
        let l = window_line("架構師 @18992", "work", "dgrs", &["any", "net"]);
        assert!(l.starts_with("架構師 @18992 · "), "{l}");
        assert!(l.contains("沙盒開發 → 完全權限"), "{l}");
        assert!(l.ends_with("這次多開 資料夾外、外網"), "{l}");
        assert!(!window_line("x @1", "work", "safe", &[]).contains("多開"));
        assert_eq!(seat_code("seat_18992d04ac0c7e89"), "18992");
        // longer than the window shows whole: refused, never cut
        let max = crate::owner_ok::RESOURCE_MAX;
        assert!(fits(&"字".repeat(max)));
        assert!(!fits(&"字".repeat(max + 1)), "reason: long_window_taken");
    }

    #[test]
    fn a_ticket_is_bound_to_the_seat_both_modes_and_the_items() {
        let n = Items::from_keys(gives_now("dgrs"));
        let a = ask(
            "seat_a",
            "w",
            "r1",
            "work",
            "dgrs",
            &n,
            &["any"],
            "page:x".into(),
        );
        let b = ask(
            "seat_b",
            "w",
            "r1",
            "work",
            "dgrs",
            &n,
            &["any"],
            "page:x".into(),
        );
        let c = ask(
            "seat_a",
            "w",
            "r1",
            "safe",
            "dgrs",
            &n,
            &["any"],
            "page:x".into(),
        );
        let r = ask(
            "seat_a",
            "w",
            "r2",
            "work",
            "dgrs",
            &n,
            &["any"],
            "page:x".into(),
        );
        let m = effective("dgrs", &Items::from_keys(&["chat"])); // brain off: dropped
        let d = ask(
            "seat_a",
            "w",
            "r1",
            "work",
            "dgrs",
            &m,
            &["any"],
            "page:x".into(),
        );
        assert_eq!(a.operation, OP);
        assert_ne!(a.params, b.params, "reason: another_seat_same_ticket");
        assert_ne!(a.params, c.params, "reason: another_from_same_ticket");
        assert_ne!(a.params, d.params, "reason: other_items_same_ticket");
        assert_ne!(a.params, r.params, "reason: other_request_same_ticket");
    }

    #[test]
    fn a_body_with_more_or_less_than_its_fields_is_refused() {
        let all = |on: &[&str]| {
            let mut m = serde_json::Map::new();
            for (k, _) in ITEMS {
                m.insert(k.to_owned(), json!(on.contains(&k)));
            }
            Value::Object(m)
        };
        let ok =
            json!({"type": KIND, "seat_id": "seat_a", "items": all(&["chat"]), "idem_key": "k"});
        assert!(fields(&ok).is_some());
        let mut no_key = ok.clone();
        no_key.as_object_mut().expect("body").remove("idem_key");
        assert!(fields(&no_key).is_none(), "reason: no_request_id_taken");
        let mut more = ok.clone();
        more["base"] = json!("dgrs");
        assert!(fields(&more).is_none(), "reason: page_base_taken");
        let mut few = ok.clone();
        few["items"].as_object_mut().expect("items").remove("net");
        assert!(fields(&few).is_none(), "reason: items_not_all");
        let mut bad = ok.clone();
        bad["ticket"] = json!(5);
        assert!(fields(&bad).is_none(), "reason: ticket_not_text");
    }

    /// afb95 r41 M2 (DNW30): a switch holds the seat from before its stop through the mode it
    /// writes to its own restart, with the hold every other start takes ([`crate::revive::hold`]:
    /// a page's 重開, a clear, a relay, aibd's own start): none starts the seat in between with
    /// the mode as it was, so a lowering never leaves a session running above it.
    #[test]
    fn a_switch_holds_the_seat_from_its_stop_through_its_restart() {
        let me = include_str!("perm_switch.rs");
        let act = &me[me.find("pub async fn act(").unwrap()..];
        let act = &act[..act.find("\n}\n").unwrap()];
        let held = act
            .find("let Some(_held) = crate::revive::hold(&seat_id) else {")
            .expect("reason: switch_not_held");
        let stop = act
            .find("s.stop(&id, crate::sessions::DEFAULT_GRACE)")
            .unwrap();
        let write = act.find(".set_mode(&id, &t2, &m, &ev, &at)").unwrap();
        let start = act
            .find("crate::revive::restart_held(&st, &seat_id, by_json)")
            .expect("reason: restart_not_under_the_hold");
        assert!(held < stop, "reason: held_after_the_stop");
        assert!(
            stop < write && write < start,
            "reason: written_outside_the_hold"
        );
        assert!(
            !act.contains("crate::revive::restart("),
            "reason: restart_not_under_the_hold"
        );
        let held = crate::revive::hold("seat_t_switch_held").expect("free");
        assert!(
            crate::revive::hold("seat_t_switch_held").is_none(),
            "reason: a_second_start_gets_in"
        );
        drop(held);
        assert!(crate::revive::hold("seat_t_switch_held").is_some());
    }
}
