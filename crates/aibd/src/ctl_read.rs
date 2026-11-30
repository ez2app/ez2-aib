//! `aibd ctl act <type> [<json>]` (DECISION-council-ez2scope-ebab8-1130 0d; 3e53b
//! REVIEW-ctlread-acttable-3e53b-1130, 甲 with six conditions): the start-up token may ask the
//! read-only acts of [`CTL_READ_ACTS`] and nothing else, so a receipt can keep an act's answer
//! as the page gets it.
//!
//! - Refused here, in aibd, before anything is read or asked: any other type (an unknown one
//!   too, so the refusal does not tell which acts exist) is 403 `ctl_not_read` (1).
//! - `ez2_host_run` answers its reading rows only, through the same `ez2_host::command()` as the
//!   page (2); the answer is the page's function's, byte for byte (4).
//! - The list is fixed word for word and a new entry is 3e53b's to review; an act whose name
//!   says it carries a login, a link, a key or a token never goes on it (3).
//! - One event per call: the type, the status, the caller kind; never the body or the answer
//!   (5). A gate is asked at most once a second per card (`ez2_host::run`, 6).
//!
//! The start-up token is readable by an AI of the same account; what this opens is what that AI
//! could already read by driving the page (seat_input §9), without the page.

use crate::api::AppState;
use aib_store::NewEvent;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

/// Every act the start-up token may ask. Fixed; an addition is reviewed by 3e53b.
pub const CTL_READ_ACTS: &[&str] = &[crate::ez2_host::LIST, crate::ez2_host::RUN];

/// Words an act on [`CTL_READ_ACTS`] may never carry in its name.
const NEVER: [&str; 4] = ["login", "link", "key", "token"];

/// An act name that may be on [`CTL_READ_ACTS`] at all.
pub fn may_be_listed(name: &str) -> bool {
    !NEVER.iter().any(|w| name.contains(w))
}

/// The listed act named by `body`'s `type`, if it is one.
pub fn listed(body: Option<&Value>) -> Option<&'static str> {
    let k = body?.get("type")?.as_str()?;
    CTL_READ_ACTS.iter().find(|a| **a == k).copied()
}

/// `POST /api/v1/act` from the start-up token.
pub async fn act(st: AppState, body: Option<Json<Value>>) -> Response {
    let Some(kind) = listed(body.as_ref().map(|Json(b)| b)) else {
        return crate::seat_input::refuse_code(
            StatusCode::FORBIDDEN,
            "ctl_not_read",
            "the start-up token asks read-only acts only",
        );
    };
    let Some(Json(body)) = body else {
        return crate::seat_input::refuse_code(StatusCode::FORBIDDEN, "ctl_not_read", "no body");
    };
    let dry = crate::dryrun::on();
    if crate::dryrun::refused_kind(Some(kind), dry)
        || crate::dryrun::refused_unlisted(Some(kind), dry)
    {
        crate::dryrun::wipe(body);
        return crate::dryrun::unsupported();
    }
    let r = if kind == crate::ez2_host::LIST {
        crate::ez2_host::list(st.clone()).await
    } else {
        crate::ez2_host::run(st.clone(), body).await
    };
    record(&st, kind, r.status().as_u16()).await;
    r
}

async fn record(st: &AppState, kind: &'static str, status: u16) {
    let Ok(event_id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let event = NewEvent {
        event_id: event_id.clone(),
        aggregate_type: "ctl_read".into(),
        aggregate_id: event_id,
        sequence: 1,
        event_type: "act.ctl_read".into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: json!({"type": kind, "status": status, "caller": "startup_token"}),
    };
    let store = st.store.clone();
    let _ = tokio::task::spawn_blocking(move || store.append(vec![event])).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_up_token_reads_two_acts_named_word_for_word() {
        assert_eq!(
            CTL_READ_ACTS,
            ["ez2_host_list", "ez2_host_run"],
            "reason: ctl_list_changed"
        );
        for a in CTL_READ_ACTS {
            assert!(may_be_listed(a), "reason: secret_kind_listed {a}");
        }
        for never in [
            "ez2_host_login",
            "ez2_login_link",
            "ez2_host_key",
            "gh_token_set",
        ] {
            assert!(!may_be_listed(never), "reason: secret_kind_allowed {never}");
        }
        assert_eq!(
            listed(Some(&json!({"type": "ez2_host_run"}))),
            Some("ez2_host_run")
        );
        for other in [
            json!({"type": "ez2_host_add"}),
            json!({"type": "ez2_host_remove"}),
            json!({"type": "ez2_host_key"}),
            json!({"type": "seat_input"}),
            json!({"type": "no_such_act"}),
            json!({"type": 7}),
            json!({}),
        ] {
            assert_eq!(listed(Some(&other)), None, "reason: unlisted_taken {other}");
        }
        assert_eq!(listed(None), None);
    }
}
