//! 「把主機交給一位夥伴管」 on the built-in page, read-only half (B3 slice 1; DESIGN-hostmode-
//! 3e53b-1123 r5 §2 / 13.3; IFACE-host-handoff-c2f0b-1128; ebab8 + 3e53b 11-28 21:39 Q1–Q4).
//! `POST /api/v1/act` from the built-in page in this pairing only:
//!
//! - `{"type":"managed_host_list"}`: the machines already handed to a partner (the
//!   `managed_hosts` rows), with the pinned address, user and the host key's fingerprint.
//! - `{"type":"managed_host_candidates","kind":"test"}`: aibd's own pinned test machines
//!   (`<data>/trusted/hosts.json`), each with its name, OS, whether it is already handed over and
//!   why not; never where or as whom (HM14, [`crate::managed_test::candidates`]).
//!
//! Nothing connects and nothing is written; adding and taking back (owner's verification) are
//! the next slice.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const LIST: &str = "managed_host_list";
pub const CANDIDATES: &str = "managed_host_candidates";

fn refuse(status: StatusCode, reason: &str) -> Response {
    let message = match reason {
        "page_only" => {
            "machines are handed to a partner from the built-in page in this pairing only"
        }
        "kind" => "body must be {type, kind}; kind is \"test\" in this version",
        _ => "the machines handed to a partner could not be read",
    };
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::INTERNAL_SERVER_ERROR => "internal",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "message": message,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

pub(crate) fn refuse_page_only() -> Response {
    refuse(StatusCode::FORBIDDEN, "page_only")
}

/// One `managed_hosts` row as the page is told it.
fn row(h: &aib_store::managed_test::ManagedHost) -> Value {
    json!({
        "id": h.id, "name": h.name, "addr": h.addr, "port": h.port, "user": h.user,
        "hostkey_sha256": crate::test_host_add::fingerprint(&h.hostkey).unwrap_or_default(),
        "kind": h.kind, "source": h.source,
    })
}

pub async fn list(st: AppState) -> Response {
    let db = st.messages.clone();
    match tokio::task::spawn_blocking(move || db.managed_host_list()).await {
        Ok(Ok(hs)) => {
            Json(json!({"hosts": hs.iter().map(row).collect::<Vec<_>>()})).into_response()
        }
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "store"),
    }
}

pub async fn candidates(st: AppState, body: &Value) -> Response {
    if body.get("kind").and_then(Value::as_str) != Some("test") {
        return refuse(StatusCode::BAD_REQUEST, "kind");
    }
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let got = tokio::task::spawn_blocking(move || {
        let file = data
            .join(crate::trusted_hosts::DIR)
            .join(crate::trusted_hosts::FILE);
        let trusted = if std::fs::symlink_metadata(&file).is_err() {
            Vec::new()
        } else {
            crate::trusted_hosts::load(&file).ok()?.0
        };
        // not read: every one is refused as interfaces_unreadable (managed_test::refused)
        let own = crate::host_addr::own_addresses().unwrap_or_default();
        let managed = db.managed_host_list().ok()?;
        let names: Vec<&str> = managed.iter().map(|h| h.name.as_str()).collect();
        Some(crate::managed_test::candidates(&trusted, &own, &names))
    })
    .await;
    match got {
        Ok(Some(v)) => Json(v).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "store"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B3 slice 1: the list tells the page the pinned address, user and the host key's
    /// fingerprint, never the key path or the whole key line.
    #[test]
    fn a_listed_host_says_where_and_its_fingerprint_not_its_key_file() {
        let h = aib_store::managed_test::ManagedHost {
            id: "h_0123456789abcdef".into(),
            name: "lin-macmini".into(),
            addr: "192.0.2.10".into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam"
                .into(),
            kind: "test".into(),
            source: "trusted".into(),
            key_path: "/d/trusted/partner_test_ed25519".into(),
            added_at: 1,
            added_by: "page:00".into(),
        };
        let v = row(&h);
        assert_eq!(v["addr"], "192.0.2.10");
        assert_eq!(v["port"], 22);
        assert!(
            v["hostkey_sha256"].as_str().unwrap().starts_with("SHA256:"),
            "reason: no_fingerprint {v}"
        );
        let text = v.to_string();
        for x in ["partner_test_ed25519", "AAAAC3NzaC1lZDI1NTE5", "page:00"] {
            assert!(!text.contains(x), "reason: list_says {x}");
        }
    }
}
