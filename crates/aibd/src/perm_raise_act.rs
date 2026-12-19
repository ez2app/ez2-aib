//! 暫時提權, who asks and who answers (DESIGN-perm-four-18992-1219-r4 §一 1, 3, 11).
//!
//! A seat, with its own token only (the seat is the token's, never the body's):
//! - [`ASK`] `{to, why}`: a card for the person; nothing is raised.
//! - [`LOWER`] `{to?}`: down only, asks nobody; without `to`, what it held before.
//! - [`STATUS`]: its own permission and its raise.
//!
//! The built-in page of this pairing:
//! - [`ANSWER`] `{seat_id, raise_id? | to?, hold, at?, ticket?}`: the card's answer, or the
//!   person raising a seat itself. Without a ticket the owner's window and `202 {ticket, at,
//!   latest}`; with it, the raise waits for the seat's turn to end.
//! - [`REFUSE`] `{raise_id}`, [`BACK`] `{seat_id, now?}`, [`LIST`].

use crate::api::AppState;
use crate::perm_raise::{self as rules, Asked, Held, Hold};
use crate::perm_raise_do as doing;
use aib_store::PermRaise;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const ASK: &str = "perm_raise_ask";
pub const LOWER: &str = "perm_lower";
pub const STATUS: &str = "seat_perm_status";
pub const ANSWER: &str = "perm_raise_answer";
pub const REFUSE: &str = "perm_raise_refuse";
pub const BACK: &str = "perm_raise_back";
pub const LIST: &str = "perm_raise_list";
/// The page's acts; a seat's token is refused them (403 page_only).
pub const PAGE: [&str; 4] = [ANSWER, REFUSE, BACK, LIST];

pub fn is_seat_act(body: &Value) -> bool {
    matches!(body["type"].as_str(), Some(ASK | LOWER | STATUS))
}

pub fn is_page_act(body: &Value) -> bool {
    body["type"].as_str().is_some_and(|t| PAGE.contains(&t))
}

/// A refusal's status and its words, for the seat or the page.
fn no(code: &'static str) -> Response {
    let (status, words) = match code {
        "invalid_request" => (StatusCode::BAD_REQUEST, "the body is not this act's"),
        "why_bad" => (
            StatusCode::BAD_REQUEST,
            "why is one line of 1 to 200 characters, none of them unseen",
        ),
        "already_full" => (StatusCode::CONFLICT, "this seat is at 全開 already"),
        "not_a_raise" => (StatusCode::CONFLICT, "that is not above what it holds now"),
        "raise_open" => (
            StatusCode::CONFLICT,
            "a raise of this seat is asked for or on already",
        ),
        "brand_loses_talk" => (
            StatusCode::CONFLICT,
            "this brand starts a new conversation at a restart, so it cannot be raised for a time yet",
        ),
        "manage_not_yet" => (
            StatusCode::CONFLICT,
            "管理 (one site or one machine) cannot be given for a time yet",
        ),
        "refused_lately" => (
            StatusCode::TOO_MANY_REQUESTS,
            "the person said no to this one within the hour; go on without it",
        ),
        "asked_too_often" => (
            StatusCode::TOO_MANY_REQUESTS,
            "three asks within ten minutes; wait",
        ),
        "cannot_raise_self" => (
            StatusCode::FORBIDDEN,
            "a seat only lowers itself; ask the person with perm_raise_ask",
        ),
        "owner_window_none" => (
            StatusCode::FORBIDDEN,
            "a raise needs the owner's signed yes; turn on the owner check in the settings first",
        ),
        "dgrs_needs_switch" => (
            StatusCode::FORBIDDEN,
            "this machine has not turned dgrs seats on for the page (AIBD_SEAT_INPUT_DGRS=1)",
        ),
        "today_too_late" => (StatusCode::CONFLICT, "less than ten minutes of today are left"),
        "today_unknown" => (
            StatusCode::CONFLICT,
            "this computer does not say when its day ends; choose another time",
        ),
        "period_bad" => (
            StatusCode::BAD_REQUEST,
            "at is the one the first answer gave, and it is not an hour old",
        ),
        "raise_gone" => (StatusCode::NOT_FOUND, "no such raise now"),
        "seat_not_found" => (StatusCode::NOT_FOUND, "no such seat"),
        "mode_unknown" => (StatusCode::CONFLICT, "this seat's mode is not one a raise knows"),
        c => match crate::work_folder::words(c) {
            Some(w) => (StatusCode::CONFLICT, w),
            None => (StatusCode::INTERNAL_SERVER_ERROR, "not read or not written"),
        },
    };
    crate::perm_apply::refuse(status, code, words)
}

/// When 「今天」 ends for a raise pressed at `at`; 0, read by nobody, for another time.
fn today(hold: Hold, at: i64, day_end: Option<i64>) -> Result<i64, &'static str> {
    match (hold, day_end) {
        (Hold::Today, None) => Err("today_unknown"),
        (Hold::Today, Some(end)) if !rules::today_offered(at, end) => Err("today_too_late"),
        (_, end) => Ok(end.unwrap_or(0)),
    }
}

fn now() -> i64 {
    i64::try_from(crate::pair_carry::now_unix()).unwrap_or(i64::MAX)
}

fn keys_in(body: &Value, keys: &[&str]) -> bool {
    body.as_object()
        .is_some_and(|o| o.keys().all(|k| k == "type" || keys.contains(&k.as_str())))
}

fn sha(t: &str) -> String {
    Sha256::digest(t.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a mode gives, as a raise to it gives it.
fn full(mode: &str) -> Held {
    Held::new(mode, crate::perm_apply::mode_items(mode))
}

pub(crate) fn row(seat: &str, from: &Held, to: &Held, why: &str) -> Option<PermRaise> {
    Some(PermRaise {
        raise_id: crate::sessions::new_id("pr_").ok()?,
        seat_id: seat.to_owned(),
        state: "asked".into(),
        from_base: from.base.clone(),
        from_items: from.items.json(),
        to_base: to.base.clone(),
        to_items: to.items.json(),
        target_json: None,
        why: why.to_owned(),
        why_sha: sha(why),
        words: None,
        hold: None,
        asked_at: now(),
        at: None,
        latest: None,
        took_at: None,
        until: None,
        seen_at: None,
        now_base: None,
        now_items: None,
        ticket: None,
        sig: None,
        by: None,
        over_why: None,
        over_at: None,
    })
}

/// A seat's own act; `seat` is its token's.
pub async fn seat_act(st: AppState, seat: &str, body: Value) -> Response {
    match body["type"].as_str() {
        Some(ASK) => ask(&st, seat, &body).await,
        Some(LOWER) => lower(&st, seat, &body).await,
        _ => status(&st, seat).await,
    }
}

async fn ask(st: &AppState, seat: &str, body: &Value) -> Response {
    let (Some(to), Some(why), true) = (
        body["to"].as_str(),
        body["why"].as_str(),
        keys_in(body, &["to", "why"]),
    ) else {
        return no("invalid_request");
    };
    if !rules::why_ok(why) {
        return no("why_bad");
    }
    let Some(n) = doing::seat_now(st, seat).await else {
        return no("seat_not_found");
    };
    if let Err(code) = rules::may_raise(&n.provider, &n.held.base, to) {
        return no(code);
    }
    if let Err(code) = crate::work_folder::before_window(st, seat, to, None).await {
        return no(code);
    }
    if !opens(to) {
        return no("dgrs_needs_switch");
    }
    // nothing signs here: the card could never be answered
    if !crate::owner_ok::can_sign() {
        return no("owner_window_none");
    }
    let at = now();
    let (db, id, want) = (st.messages.clone(), seat.to_owned(), to.to_owned());
    let may = doing::off(move || {
        if db.raise_open(&id).map_err(|_| "internal")?.is_some() {
            return Err("raise_open");
        }
        let before = db
            .raises_since(&id, at - rules::REFUSED_SECS - rules::ASKED_SECS)
            .map_err(|_| "internal")?;
        let asked: Vec<Asked<'_>> = before
            .iter()
            .map(|r| Asked {
                at: r.asked_at,
                to: &r.to_base,
                over_why: r.over_why.as_deref(),
                over_at: r.over_at,
            })
            .collect();
        rules::may_ask(&asked, &want, at)
    })
    .await
    .unwrap_or(Err("internal"));
    if let Err(code) = may {
        return no(code);
    }
    let Some(r) = row(seat, &n.held, &full(to), why) else {
        return no("internal");
    };
    let (db, r2) = (st.messages.clone(), r.clone());
    match doing::off(move || db.raise_put(&r2)).await {
        Some(Ok(true)) => {}
        Some(Ok(false)) => return no("raise_open"),
        _ => return no("internal"),
    }
    doing::said(st, &r, "asked", None).await;
    doing::watch(st);
    (
        StatusCode::ACCEPTED,
        Json(json!({"raise_id": r.raise_id, "state": "asked",
            "note": "the person sees a card; go on with what you can do now, you are told when it is answered"})),
    )
        .into_response()
}

/// Whether this machine opens a seat in `mode` from the page.
fn opens(mode: &str) -> bool {
    crate::perm_switch::page_opens(
        mode,
        crate::preview::is_preview(),
        crate::seat_input::dgrs_input_on(),
    )
}

async fn lower(st: &AppState, seat: &str, body: &Value) -> Response {
    if !keys_in(body, &["to"]) {
        return no("invalid_request");
    }
    let Some(n) = doing::seat_now(st, seat).await else {
        return no("seat_not_found");
    };
    let open = match doing::open_row(st, seat).await {
        Ok(r) => r,
        Err(()) => return no("internal"),
    };
    let before = open
        .as_ref()
        .filter(|r| r.state == "on")
        .and_then(|r| Held::read(&r.from_base, &r.from_items));
    let to = match (&body["to"], before) {
        (Value::Null, Some(b)) => b,
        (Value::Null, None) => return no("raise_gone"),
        (Value::String(t), _) if rules::rank(t).is_some() => {
            if !matches!(t.as_str(), "safe" | "work" | "dgrs") {
                return no("manage_not_yet");
            }
            full(t)
        }
        _ => return no("invalid_request"),
    };
    let to = rules::lower_of(&n.held, &to);
    let up = body["to"]
        .as_str()
        .is_some_and(|t| rules::rank(t) > rules::rank(&n.held.base));
    if up {
        return no("cannot_raise_self");
    }
    if to == n.held {
        return Json(json!({"unchanged": true, "mode": n.held.base})).into_response();
    }
    let asked = to.base.clone();
    let to = crate::work_folder::fit(st, seat, &to).await;
    let note = if to.base == asked {
        "you are restarted at it when this turn ends, ten minutes from now at the latest"
    } else {
        "you work in a folder the person named, where no such seat runs: you go down to this one instead, at the end of this turn, ten minutes from now at the latest"
    };
    if !doing::want_lower(st, seat, &to).await {
        return no("internal");
    }
    (
        StatusCode::ACCEPTED,
        Json(json!({"to": to.base, "note": note})),
    )
        .into_response()
}

async fn status(st: &AppState, seat: &str) -> Response {
    let Some(n) = doing::seat_now(st, seat).await else {
        return no("seat_not_found");
    };
    let Ok(r) = doing::open_row(st, seat).await else {
        return no("internal");
    };
    Json(json!({"mode": n.held.base, "items": n.held.items.keys_on(),
        "raise": r.map(|r| doing::view(&r, false))}))
    .into_response()
}

/// The page's acts; the caller ([`crate::seat_input`]) let only the built-in page of this
/// pairing through. `by` is `page:<pairing>`.
pub async fn page_act(st: AppState, body: Value, by: String) -> Response {
    match body["type"].as_str() {
        Some(ANSWER) => answer(&st, &body, by).await,
        Some(REFUSE) => refuse_act(&st, &body, by).await,
        Some(BACK) => back(&st, &body, by).await,
        _ => list(&st).await,
    }
}

async fn list(st: &AppState) -> Response {
    let Some(mut out) = doing::page_list(st).await else {
        return no("internal");
    };
    let can = crate::owner_ok::can_sign();
    out["offered"] = json!(can);
    out["not_offered_why"] = json!((!can).then_some("owner_window_none"));
    Json(out).into_response()
}

/// `(at, ticket)` the page brings back, both or neither.
fn brought(body: &Value) -> Option<Option<(i64, String)>> {
    match (&body["at"], &body["ticket"]) {
        (Value::Null, Value::Null) => Some(None),
        (a, Value::String(t)) => a.as_i64().map(|a| Some((a, t.clone()))),
        _ => None,
    }
}

async fn answer(st: &AppState, body: &Value, by: String) -> Response {
    let keys = ["seat_id", "raise_id", "to", "hold", "at", "ticket"];
    let (Some(seat), Some(hold), Some(back), true) = (
        body["seat_id"]
            .as_str()
            .filter(|s| aib_store::ranks::key_ok(s)),
        body["hold"].as_str().and_then(Hold::of),
        brought(body),
        keys_in(body, &keys),
    ) else {
        return no("invalid_request");
    };
    let Ok(open) = doing::open_row(st, seat).await else {
        return no("internal");
    };
    let Some(n) = doing::seat_now(st, seat).await else {
        return no("seat_not_found");
    };
    // the card's own row, or the person raising the seat itself
    let asked = match (body["raise_id"].as_str(), body["to"].as_str(), open) {
        (Some(id), None, Some(r)) if r.raise_id == id && r.state == "asked" => Some(r),
        (Some(_), _, _) => return no("raise_gone"),
        (None, Some(_), None) => None,
        // 「一直開著」 over a raise that is on: another press, judged from before that raise
        (None, Some(to), Some(r)) if r.state == "on" && hold == Hold::Always && to == r.to_base => {
            return keep(st, &r, &n, back, by).await;
        }
        (None, Some(_), Some(_)) => return no("raise_open"),
        _ => return no("invalid_request"),
    };
    let to = asked
        .as_ref()
        .map(|r| r.to_base.clone())
        .or_else(|| body["to"].as_str().map(str::to_owned))
        .unwrap_or_default();
    if let Err(code) = rules::may_raise(&n.provider, &n.held.base, &to) {
        return no(code);
    }
    // before the window: nobody signs for a seat that would not start
    if let Err(code) = crate::work_folder::before_window(st, seat, &to, None).await {
        return no(code);
    }
    if !opens(&to) {
        return no("dgrs_needs_switch");
    }
    let Some(mut r) = asked.clone().or_else(|| row(seat, &n.held, &full(&to), "")) else {
        return no("internal");
    };
    // what the window says it goes from is what the seat holds now
    r.from_base = n.held.base.clone();
    r.from_items = n.held.items.json();
    if asked
        .as_ref()
        .is_some_and(|a| a.from_base != r.from_base || a.from_items != r.from_items)
    {
        doing::end(st, &asked.unwrap_or(r), "perm_changed").await;
        return no("raise_gone");
    }
    let (ticket, r) = match signed_row(r, &n, hold, back, by).await {
        Ok(x) => x,
        Err(resp) => return *resp,
    };
    if !ticket {
        return no("internal");
    }
    let (db, r2, was) = (st.messages.clone(), r.clone(), asked.is_some());
    let wrote = doing::off(move || {
        if was {
            db.raise_move("asked", &r2)
        } else {
            db.raise_put(&r2)
        }
    })
    .await;
    if !matches!(wrote, Some(Ok(true))) {
        return no("raise_gone");
    }
    doing::wait(st, &r).await;
    Json(json!({"ok": true, "raise": doing::view(&r, true)})).into_response()
}

/// The owner's window for `r`, or with what the page brought back the row as it was signed.
/// `Err`: the answer to send (the 202 with the ticket too).
async fn signed_row(
    mut r: PermRaise,
    n: &doing::Now,
    hold: Hold,
    back: Option<(i64, String)>,
    by: String,
) -> Result<(bool, PermRaise), Box<Response>> {
    if !crate::owner_ok::can_sign() {
        return Err(Box::new(no("owner_window_none")));
    }
    let t = now();
    let at = back.as_ref().map_or(t, |(a, _)| *a);
    if !rules::may_take(at, t) || at > t {
        return Err(Box::new(no("period_bad")));
    }
    let told = doing::off(move || {
        let u = u64::try_from(at).unwrap_or(0);
        let end = crate::touch::day_end_of(u).and_then(|t| i64::try_from(t).ok());
        let begin = u64::try_from(at + rules::WAIT_SECS).unwrap_or(0);
        (end, crate::touch::minute_of(begin))
    })
    .await;
    let Some((day_end, begin)) = told else {
        return Err(Box::new(no("internal")));
    };
    let latest = match today(hold, at, day_end) {
        Ok(end) => hold.latest(at, end),
        Err(code) => return Err(Box::new(no(code))),
    };
    let (Some(from), Some(to)) = (
        Held::read(&r.from_base, &r.from_items),
        Held::read(&r.to_base, &r.to_items),
    ) else {
        return Err(Box::new(no("internal")));
    };
    let code = crate::perm_switch::seat_code(&r.seat_id);
    let words = rules::window_line(&code, &from.base, &to.base, hold, at, |_| begin.clone());
    let ask = doing::ask_of(
        &r.seat_id,
        &n.provider,
        &n.persona,
        &from,
        &to,
        r.target_json.as_deref(),
        &r.why_sha,
        hold.word(),
        at,
        latest,
        &words,
        by.clone(),
    );
    let Some((_, ticket)) = back else {
        return Err(Box::new(match crate::owner_ok::ask(&ask) {
            crate::owner_ok::Asked::Ticket(t) => {
                let ends = crate::owner_ok::expires_at(&t, None);
                (
                    StatusCode::ACCEPTED,
                    Json(json!({"ticket": t, "reason": "owner_check_pending",
                        "expires_at": ends, "at": at, "latest": latest})),
                )
                    .into_response()
            }
            other => crate::repos::asked_as(other),
        }));
    };
    let Some(sig) = crate::owner_ok::approved_signed_for(&ticket, &ask) else {
        return Err(Box::new(crate::repos::not_approved()));
    };
    r.state = "waiting".into();
    r.words = Some(words);
    r.hold = Some(hold.word().into());
    r.at = Some(at);
    r.latest = latest;
    r.ticket = Some(ticket);
    r.sig = Some(sig.iter().map(|b| format!("{b:02x}")).collect());
    r.by = Some(by);
    Ok((true, r))
}

/// 「一直開著」 pressed on a raise that is on (§一 7, way 2): the same to, for good, from what the
/// seat held before that raise. Nothing restarts: it runs at it already.
async fn keep(
    st: &AppState,
    on: &PermRaise,
    n: &doing::Now,
    back: Option<(i64, String)>,
    by: String,
) -> Response {
    let Some(mut r) = row(
        &on.seat_id,
        &Held::new(&on.from_base, n.held.items),
        &n.held,
        &on.why,
    ) else {
        return no("internal");
    };
    r.from_items = on.from_items.clone();
    // only what the raise itself put there is kept for good
    if !doing::holds_as_put(on, &n.held) {
        return no("not_a_raise");
    }
    let (_, r) = match signed_row(r, n, Hold::Always, back, by).await {
        Ok(x) => x,
        Err(resp) => return *resp,
    };
    if !doing::kept(st, on, r.clone()).await {
        return no("raise_gone");
    }
    Json(json!({"ok": true, "kept": true, "raise": doing::view(&r, true)})).into_response()
}

async fn refuse_act(st: &AppState, body: &Value, by: String) -> Response {
    let (Some(id), true) = (body["raise_id"].as_str(), keys_in(body, &["raise_id"])) else {
        return no("invalid_request");
    };
    let db = st.messages.clone();
    let rows = doing::off(move || db.raises_open()).await;
    let Some(Ok(rows)) = rows else {
        return no("internal");
    };
    // a raise that waits is taken back the same way: the person changed their mind
    let Some(mut r) = rows
        .into_iter()
        .find(|r| r.raise_id == id && matches!(r.state.as_str(), "asked" | "waiting"))
    else {
        return no("raise_gone");
    };
    r.by = Some(by);
    if !doing::end(st, &r, "refused").await {
        return no("raise_gone");
    }
    doing::tell(
        st,
        &r.seat_id,
        &r.raise_id,
        "這次沒有同意。照現在能做的繼續。",
    )
    .await;
    Json(json!({"ok": true})).into_response()
}

async fn back(st: &AppState, body: &Value, by: String) -> Response {
    let (Some(seat), true) = (
        body["seat_id"]
            .as_str()
            .filter(|s| aib_store::ranks::key_ok(s)),
        keys_in(body, &["seat_id", "now"]),
    ) else {
        return no("invalid_request");
    };
    let at_once = body["now"] == true;
    match doing::take_back(st, seat, at_once, &by).await {
        Ok((state, by)) => Json(json!({"ok": true, "state": state, "back_by": by})).into_response(),
        Err(code) => no(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seats_acts_and_the_pages_are_apart() {
        for t in [ASK, LOWER, STATUS] {
            let b = json!({"type": t});
            assert!(is_seat_act(&b) && !is_page_act(&b), "reason: {t}");
        }
        for t in PAGE {
            let b = json!({"type": t});
            assert!(is_page_act(&b) && !is_seat_act(&b), "reason: {t}");
        }
    }

    #[test]
    fn today_is_given_only_where_its_end_is_known_and_not_near() {
        assert_eq!(today(Hold::Today, 1_000, None), Err("today_unknown"));
        assert_eq!(
            today(Hold::Today, 1_000, Some(1_500)),
            Err("today_too_late")
        );
        assert_eq!(today(Hold::Today, 1_000, Some(9_000)), Ok(9_000));
        assert!(today(Hold::Always, 1_000, None).is_ok(), "reason: no_other");
    }

    #[test]
    fn the_time_and_the_ticket_come_together() {
        assert_eq!(brought(&json!({})), Some(None));
        assert_eq!(
            brought(&json!({"at": 5, "ticket": "t"})),
            Some(Some((5, "t".into())))
        );
        assert_eq!(brought(&json!({"at": 5})), None, "reason: time_alone");
        assert_eq!(brought(&json!({"ticket": "t"})), None);
        assert!(!keys_in(
            &json!({"type": ASK, "to": "x", "seat_id": "y"}),
            &["to"]
        ));
    }
}
