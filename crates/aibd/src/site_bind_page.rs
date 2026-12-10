//! The page's side of [`crate::site_bind`]: which AIs manage which site, whether one may start, a new
//! fingerprint where something changed, the end of it, another persona. The built-in page in this
//! pairing only (the caller's gate). Only [`RENEW`] gives a right, so only it needs the owner.

use crate::api::AppState;
use crate::site_bind::{self, Change, Kept, Verdict};
use crate::site_seat::{refuse, seat_ok, MODE};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

pub const LIST: &str = "site_bind_list";
pub const CHECK: &str = "site_bind_check";
pub const RENEW: &str = "site_bind_renew";
pub const END: &str = "site_bind_end";
pub const ROLE: &str = "site_bind_role";

/// The seat's program is there (running, waiting for a slot or being stopped): it was started with
/// what is to be changed, so it is stopped first.
pub const BUSY: &str = "site_seat_running";
/// Nothing changed: no fingerprint is asked for.
pub const SAME: &str = "site_bind_same";

/// The seat a body names, with no field but `more` beside it.
fn seat_in(body: &Value, more: &[&str]) -> Result<String, &'static str> {
    let o = body.as_object().ok_or("invalid_request")?;
    if !o
        .keys()
        .all(|k| k == "type" || k == "seat" || more.contains(&k.as_str()))
    {
        return Err("unknown_field");
    }
    o.get("seat")
        .and_then(Value::as_str)
        .filter(|s| seat_ok(s))
        .map(str::to_owned)
        .ok_or("seat")
}

/// What the page shows of a check. What is in a grant nobody can trust is not shown as agreed.
fn shown(got: &Result<Verdict, &'static str>) -> Value {
    let (state, code, changes): (_, _, &[Change]) = match got {
        Ok(Verdict::Same) => ("same", None, &[]),
        Ok(Verdict::Changed(c)) => ("changed", Some(site_bind::CHANGED), c.as_slice()),
        Ok(Verdict::Blocked(c)) => ("blocked", Some(*c), &[]),
        Ok(Verdict::Unread(c)) => ("unread", Some(*c), &[]),
        Err(c @ site_bind::NOT_BOUND) => ("none", Some(*c), &[]),
        Err(c) => ("unread", Some(*c), &[]),
    };
    let tools = changes
        .iter()
        .find(|c| c.what == "rights")
        .and_then(|c| Some((c.was.parse().ok()?, c.now.parse().ok()?)))
        .and_then(|(was, now)| site_bind::rights_diff(site_bind::RIGHTS, was, now))
        .map(|(added, gone)| json!({"added": added, "gone": gone}));
    json!({
        "done": true, "state": state, "code": code, "changes": changes, "tools": tools,
        "renew": site_bind::mended(changes),
    })
}

/// A site seat's record; a seat of another mode, or an archived one, is none.
fn site_seat(st: &AppState, seat: &str) -> Result<aib_store::SeatMeta, &'static str> {
    let row = st.store.seats().map_err(|_| "store")?;
    if !row
        .iter()
        .any(|s| s.seat_id == seat && s.state != "ARCHIVED")
    {
        return Err("seat");
    }
    st.store
        .seat_meta(seat)
        .map_err(|_| "store")?
        .filter(|m| m.mode.as_deref() == Some(MODE))
        .ok_or("seat")
}

/// The sessions of `seat` that have not ended.
pub(crate) fn sessions_of(st: &AppState, seat: &str) -> Vec<String> {
    st.sessions
        .list()
        .into_iter()
        .filter(|s| s.seat_id.as_deref() == Some(seat) && s.ended_at.is_none())
        .map(|s| s.id)
        .collect()
}

async fn off_runtime<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or(Err("internal"))
}

fn no(code: &'static str) -> Response {
    let status = match code {
        "internal" | "store" | site_bind::NOT_OFF => StatusCode::INTERNAL_SERVER_ERROR,
        BUSY | SAME | site_bind::REBIND => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    };
    refuse(status, code)
}

/// [`LIST`] `{}`: the seats that manage a site, by what this computer knows; no host is asked.
pub async fn list(st: &AppState) -> Response {
    let s = st.clone();
    let got = off_runtime(move || {
        let data = crate::registry::data_of(&s);
        let gone: Vec<String> = s
            .store
            .seats()
            .map_err(|_| "store")?
            .into_iter()
            .filter(|x| x.state == "ARCHIVED")
            .map(|x| x.seat_id)
            .collect();
        let metas = s.store.seat_metas().map_err(|_| "store")?;
        Ok(metas
            .iter()
            .filter(|m| m.mode.as_deref() == Some(MODE) && !gone.contains(&m.seat_id))
            .filter_map(|m| {
                // the site is the seat's own file: it is there also when the grant is gone
                let held = crate::site_seat::seat_held(&data, &m.seat_id).ok()?;
                let kept = site_bind::of_seat(&data, &m.seat_id);
                Some(json!({
                    "seat": m.seat_id,
                    "customer": held.customer,
                    "site": held.site,
                    "domain": held.domain,
                    "provider": m.provider,
                    "persona": m.persona_uid,
                    "running": !sessions_of(&s, &m.seat_id).is_empty(),
                    "at": kept.as_ref().ok().map(|k| k.grant.at),
                    "code": kept.err(),
                    "stopped": crate::site_bind_watch::why(&m.seat_id),
                }))
            })
            .collect::<Vec<_>>())
    })
    .await;
    match got {
        Ok(v) => axum::Json(json!({"done": true, "binds": v})).into_response(),
        Err(c) => no(c),
    }
}

/// The file at the top of the seat's folder that keeps it from starting: a program of the AI's brand
/// would take it for its own instructions ([`crate::seats::PROJECT_SETTINGS`]).
fn in_the_way(dir: &std::path::Path) -> Option<String> {
    let home = crate::seats::home_dir(|k| std::env::var(k).ok());
    let found = crate::seats::project_settings_in(dir, home.as_deref())?;
    let here = found.parent()? == dir.canonicalize().ok()?;
    here.then(|| found.file_name()?.to_str().map(str::to_owned))?
}

/// [`CHECK`] `{seat}`: what a start would find now, the host asked. Read only.
pub async fn check(st: &AppState, body: Value) -> Response {
    let s = st.clone();
    let got = off_runtime(move || {
        let seat = seat_in(&body, &[])?;
        let m = site_seat(&s, &seat)?;
        let data = crate::registry::data_of(&s);
        let mut v = shown(&site_bind::start(&data, &seat, &m.provider));
        v["file"] = json!(in_the_way(std::path::Path::new(&m.cwd)));
        Ok(v)
    })
    .await;
    match got {
        Ok(v) => axum::Json(v).into_response(),
        Err(c) => no(c),
    }
}

/// What a new grant of `seat` would be for: only where a fingerprint helps. The old grant, and the
/// site as the host says it now.
fn renewable(
    st: &AppState,
    seat: &str,
) -> Result<(Kept, crate::site_seat::Held, String), &'static str> {
    let m = site_seat(st, seat)?;
    if !sessions_of(st, seat).is_empty() {
        return Err(BUSY);
    }
    let data = crate::registry::data_of(st);
    // taken back: there is nothing to renew, a new AI is bound instead
    let old = site_bind::of_seat(&data, seat)?;
    let host = site_bind::host_says(&data, &old.grant, crate::site_seat::now());
    let held = site_bind::renewed(&old, seat, &m.provider, host, &crate::owner_ok::verify)?;
    Ok((old, held, m.provider))
}

/// What a [`RENEW`] came to.
enum Renewed {
    Asked(crate::owner_ok::Asked),
    NotApproved,
    Done,
}

/// [`RENEW`] `{seat, ticket?}`: the owner's fingerprint on what is true now. The first call raises
/// the window (202 + ticket), the second (with `ticket`) looks again and puts the new grant in the
/// old one's place. The seat is not started by it.
pub async fn renew(st: &AppState, body: Value, by: String) -> Response {
    let ticket = match body.get("ticket") {
        None => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return no("ticket"),
    };
    let (s, t) = (st.clone(), ticket.clone());
    let got = off_runtime(move || {
        let seat = seat_in(&body, &["ticket"])?;
        let (old, held, provider) = renewable(&s, &seat)?;
        let Some(t) = t else {
            // a yes that leaves no signature could not be checked at the next start: not asked for
            if !crate::owner_ok::can_sign() {
                return Ok(Renewed::Asked(crate::owner_ok::Asked::Unavailable(
                    "owner_key_needed",
                )));
            }
            let now = crate::site_seat::now();
            let (grant, ask) = site_bind::offer(&held, &provider, Some(&seat), by, now)?;
            let got = crate::owner_ok::ask(&ask);
            if let crate::owner_ok::Asked::Ticket(t) = &got {
                site_bind::offered(t, grant, &ask, Some(&seat), now);
            }
            return Ok(Renewed::Asked(got));
        };
        let sign = crate::owner_ok::approved_signed_for;
        let Some(new) = site_bind::taken(&t, &held, &provider, Some(&seat), &by, &sign) else {
            return Ok(Renewed::NotApproved);
        };
        let data = crate::registry::data_of(&s);
        site_bind::keep_again(&data, &old, &new)?;
        Ok(Renewed::Done)
    })
    .await;
    match got {
        Ok(Renewed::Asked(asked)) => crate::repos::asked_as(asked),
        Ok(Renewed::NotApproved) => crate::repos::not_approved(),
        Ok(Renewed::Done) => {
            crate::site_seat::changed(st).await;
            axum::Json(json!({"done": true})).into_response()
        }
        Err(c) => no(c),
    }
}

/// [`END`] `{seat}`: the seat manages no site any more. First the right, so that no tool of it runs
/// from here on, then its cards and windows, then its program: those also when the end could not be
/// written down, which is then said. The chat stays. No fingerprint: it only takes away.
pub async fn end(st: &AppState, body: Value) -> Response {
    let s = st.clone();
    let got = off_runtime(move || {
        let seat = seat_in(&body, &[])?;
        site_seat(&s, &seat)?;
        let off = match site_bind::unbind(&crate::registry::data_of(&s), &seat) {
            Ok(()) | Err(site_bind::NOT_BOUND) => Ok(()),
            Err(_) => Err(site_bind::NOT_OFF),
        };
        let stopped = crate::site_bind_watch::halt(&s, &seat);
        off.map(|()| stopped)
    })
    .await;
    crate::site_seat::changed(st).await;
    match got {
        Ok(stopped) => axum::Json(json!({"done": true, "stopped": stopped})).into_response(),
        Err(c) => no(c),
    }
}

/// [`ROLE`] `{seat, persona}`: the persona its next start is told; whoever made it. No fingerprint:
/// the persona is no part of the right, and the start still checks the right and the card's text.
pub async fn role(st: &AppState, body: Value) -> Response {
    let s = st.clone();
    let got = off_runtime(move || {
        let seat = seat_in(&body, &["persona"])?;
        let asked = body
            .get("persona")
            .and_then(Value::as_str)
            .filter(|u| crate::personas::uid_shape(u))
            .ok_or("persona")?;
        site_seat(&s, &seat)?;
        if !sessions_of(&s, &seat).is_empty() {
            return Err(BUSY);
        }
        let uid = crate::seat_next_apply::open_uid(&s.messages, asked)?;
        let cards = s.personas.cards().map_err(|_| "persona")?;
        if !cards.iter().any(|c| c.uid == uid) {
            return Err("persona");
        }
        let id = |p| crate::sessions::new_id(p).map_err(|_| "internal");
        s.store
            .switch_identity(
                &seat,
                Some(&uid),
                None,
                &id("role_")?,
                &id("ev_")?,
                &crate::sessions::now_rfc3339(),
            )
            .map_err(|_| "store")?;
        Ok(uid)
    })
    .await;
    match got {
        Ok(uid) => {
            crate::site_seat::changed(st).await;
            axum::Json(json!({"done": true, "persona": uid})).into_response()
        }
        Err(c) => no(c),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_body_names_one_seat_and_nothing_unknown() {
        let ok = json!({"type": CHECK, "seat": "seat_a1"});
        assert_eq!(seat_in(&ok, &[]), Ok("seat_a1".into()));
        let t = json!({"type": RENEW, "seat": "seat_a1", "ticket": "t"});
        assert_eq!(seat_in(&t, &["ticket"]), Ok("seat_a1".into()));
        assert_eq!(
            seat_in(&t, &[]),
            Err("unknown_field"),
            "reason: field_taken"
        );
        // the page never says which site: it is the grant's
        let site = json!({"type": RENEW, "seat": "seat_a1", "site": "abcd2345"});
        assert_eq!(seat_in(&site, &["ticket"]), Err("unknown_field"));
        assert_eq!(
            seat_in(&json!({"type": CHECK, "seat": "../x"}), &[]),
            Err("seat"),
            "reason: seat_path"
        );
    }

    #[test]
    fn the_page_is_told_what_a_fingerprint_can_mend() {
        let state = |v| shown(&v)["state"].clone();
        assert_eq!(state(Ok(Verdict::Same)), "same");
        assert_eq!(state(Ok(Verdict::Changed(vec![]))), "changed");
        assert_eq!(state(Ok(Verdict::Blocked("site_stopped"))), "blocked");
        assert_eq!(state(Ok(Verdict::Unread("ez2_timeout"))), "unread");
        assert_eq!(state(Err(site_bind::NOT_BOUND)), "none");
        assert_eq!(
            state(Err(site_bind::UNREAD)),
            "unread",
            "reason: unread_shown_as_none"
        );
        let c = Change {
            what: "domain",
            was: "a.example".into(),
            now: "b.example".into(),
        };
        let v = shown(&Ok(Verdict::Changed(vec![c])));
        assert_eq!(
            v["changes"],
            json!([{"what": "domain", "was": "a.example", "now": "b.example"}])
        );
        assert_eq!(v["tools"], Value::Null);
        assert_eq!(v["renew"], true, "reason: mend_not_offered");
        // a grant nobody signed: ended and bound anew, no fingerprint on the old chat
        let v = shown(&Ok(Verdict::Changed(vec![])));
        assert_eq!(v["renew"], false, "reason: mend_offered_for_nothing");
    }

    #[test]
    fn the_file_in_the_way_is_named() {
        let d = tempfile::tempdir().unwrap();
        let own = d.path().join("seat_a");
        std::fs::create_dir(&own).unwrap();
        assert_eq!(in_the_way(&own), None);
        std::fs::write(own.join("CLAUDE.md"), "x").unwrap();
        assert_eq!(
            in_the_way(&own).as_deref(),
            Some("CLAUDE.md"),
            "reason: file_not_named"
        );
    }

    /// The right goes before anything that can take time or fail.
    #[test]
    fn the_end_takes_the_right_first() {
        let src = include_str!("site_bind_page.rs");
        let src = &src[..src.find("mod tests").unwrap()];
        let end = &src[src.find("pub async fn end(").unwrap()..src.find("/// [`ROLE`]").unwrap()];
        let halt = include_str!("site_bind_watch.rs");
        let halt = &halt[halt.find("pub fn halt(").unwrap()..halt.find("fn live(").unwrap()];
        let at = |src: &str, s: &str| src.find(s).expect("reason: end_step_missing");
        assert!(
            at(end, "site_bind::unbind(") < at(end, "site_bind_watch::halt("),
            "reason: end_order"
        );
        let between = &end[at(end, "site_bind::unbind(")..at(end, "site_bind_watch::halt(")];
        assert!(
            !between.contains("return") && !between.contains("?;"),
            "reason: end_not_written_goes_on"
        );
        assert!(
            at(halt, "site_seat::seat_ended(") < at(halt, "sessions.stop("),
            "reason: halt_order"
        );
    }
}
