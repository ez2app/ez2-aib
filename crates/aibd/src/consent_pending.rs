//! `GET /api/v1/consent/pending` (9ad07 12-16 C): the requests waiting for the owner's finger,
//! each with its whole sheet, so the owner's page shows the sheet before the finger (the system
//! finger window holds a few lines only; b58db read `consent_run`).
//!
//! - **Who:** the owner's page only: a confirmed pairing, not carried over an update, not a user
//!   folder's page, not a preview. The start-up token, a seat and anything else get 403
//!   `consent_owner_page_only` (an unconfirmed pairing never reaches it: the guard).
//! - **Read only:** the queue's folders are listed and each request and sheet read once
//!   ([`aib_consent::prepare::look`]); nothing is moved, copied, staged, locked or written, and
//!   no request is made. Asking twice gives the same answer.
//! - **What:** `{pending: [...], more}`, oldest first, at most [`PENDING_MAX`]; each `{id,
//!   stage, kind, seat, summary, name, sha256, purpose, hosts, lint, rehearsal, text, why}`.
//!   `stage` is `queued` (in `inbox/`) or `deciding` (in `running/`, no done record yet: being
//!   asked or run). `purpose` and `hosts` are what the finger window shows ([`crate::consent_run`]);
//!   `text` is the whole sheet, `null` when it is not UTF-8 (`why: not_utf8`); a request with no
//!   sheet to show says why (`not_sign`, `sign_unreadable`, `unreadable`, …).
//! - The sha256 here is of the bytes read now; the window hashes the bytes it copies when the
//!   request is decided. The sheet's own words may hold anything, a sha too: only the `sha256`
//!   field is aibd's.
//! - macOS only (the queue's runner is a macOS LaunchAgent); elsewhere the list is empty.

use crate::api::AppState;
use crate::guard::{request_id, Caller};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};

/// Most requests listed at once (each sheet is at most 256 KiB).
pub const PENDING_MAX: usize = 20;

/// Whether `page` is the owner's page here: confirmed, not carried over an update, not a
/// preview, not a user folder's page (`user_page`: what the page credential or the folder says).
pub fn owner_page(page: &crate::pairing::PageAccess, user_page: bool) -> bool {
    page.confirmed && !page.carried && !page.preview && !user_page
}

fn refuse() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"code": "consent_owner_page_only",
            "message": "only the owner's confirmed page reads the requests waiting",
            "request_id": request_id()})),
    )
        .into_response()
}

pub async fn pending(State(_st): State<AppState>, Extension(c): Extension<Caller>) -> Response {
    let Caller::Page(page) = &c else {
        return refuse();
    };
    let user_page = crate::seat_input::held_as_user_page(page).await;
    if !owner_page(page, user_page) {
        return refuse();
    }
    let read = tokio::task::spawn_blocking(here).await;
    match read {
        Ok((list, more)) => Json(json!({"pending": list, "more": more})).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code": "internal", "message": "internal error",
                "request_id": request_id()})),
        )
            .into_response(),
    }
}

/// The list for this home (`HOME`) and queue (`EZ2_AIB_STATE_ROOT`, else `~/.ez2-aib`), as the
/// runner resolves them ([`crate::consent_run::run_once_here`]).
#[cfg(target_os = "macos")]
fn here() -> (Vec<Value>, usize) {
    use std::path::PathBuf;
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return (Vec::new(), 0);
    };
    let root = std::env::var_os("EZ2_AIB_STATE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".ez2-aib"));
    list(&aib_consent::queue::Queue::new(&root), &home)
}

#[cfg(not(target_os = "macos"))]
fn here() -> (Vec<Value>, usize) {
    (Vec::new(), 0)
}

/// The requests of `q` waiting, oldest first (by the file's time, then its name), at most
/// [`PENDING_MAX`], and how many more there are.
#[cfg(target_os = "macos")]
pub fn list(q: &aib_consent::queue::Queue, home: &std::path::Path) -> (Vec<Value>, usize) {
    use aib_consent::request::{id_ok, read_json, MAX_REQ_BYTES};
    use std::os::unix::fs::MetadataExt;
    let mut found: Vec<(i64, String, String, &'static str, std::path::PathBuf)> = Vec::new();
    for (dir, stage) in [(q.inbox(), "queued"), (q.running(), "deciding")] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rid) = name.strip_suffix(".json").filter(|r| id_ok(r)) else {
                continue; // dot files, `<id>.state.json`, `<id>.stop`, bad names
            };
            let p = dir.join(&name);
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if !m.file_type().is_file() {
                continue;
            }
            if stage == "deciding" && q.done().join(&name).exists() {
                continue; // decided: its record is written, the file goes next
            }
            found.push((m.mtime(), name.clone(), rid.to_owned(), stage, p));
        }
    }
    found.sort();
    let more = found.len().saturating_sub(PENDING_MAX);
    let list = found
        .into_iter()
        .take(PENDING_MAX)
        .map(|(_, _, rid, stage, p)| match read_json(&p, MAX_REQ_BYTES) {
            Some(req) => entry(&rid, stage, &req, home),
            None => json!({"id": rid, "stage": stage, "why": "unreadable"}),
        })
        .collect();
    (list, more)
}

/// One request as listed.
#[cfg(target_os = "macos")]
fn entry(
    rid: &str,
    stage: &str,
    req: &serde_json::Map<String, Value>,
    home: &std::path::Path,
) -> Value {
    use aib_consent::request;
    let strong = req.get("strong") == Some(&Value::Bool(true));
    let kind = request::classify(req.get("argv").unwrap_or(&Value::Null), strong, home)
        .ok()
        .map(request::Kind::as_str);
    let summary = req
        .get("summary")
        .and_then(Value::as_str)
        .map(request::clean_summary);
    let mut v = json!({"id": rid, "stage": stage, "kind": kind,
        "seat": request::seat(req.get("seat").unwrap_or(&Value::Null)),
        "summary": summary, "name": null, "sha256": null, "purpose": null, "hosts": [],
        "lint": null, "rehearsal": null, "text": null, "why": null});
    match aib_consent::prepare::look(req, home) {
        Ok(l) => {
            let text = std::str::from_utf8(&l.raw).ok();
            v["name"] = json!(l.name);
            v["sha256"] = json!(l.sha256);
            v["purpose"] = json!(crate::consent_run::no_sha(&crate::consent_run::purpose(
                &l.raw
            )));
            v["hosts"] = json!(crate::consent_run::hosts(&l.raw).0);
            v["lint"] = l.lint.unwrap_or(Value::Null);
            v["rehearsal"] = l.rehearsal.unwrap_or(Value::Null);
            v["text"] = json!(text);
            if text.is_none() {
                v["why"] = json!("not_utf8");
            }
        }
        Err(why) => v["why"] = json!(why),
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(confirmed: bool, carried: bool, preview: bool) -> crate::pairing::PageAccess {
        crate::pairing::PageAccess {
            digest: Default::default(),
            confirmed,
            user_page: false,
            carried,
            preview,
        }
    }

    /// Only a confirmed pairing that was not carried over, is no preview and no user folder's
    /// page reads what waits for the owner's finger.
    #[test]
    fn only_the_owners_page_reads_the_requests_waiting() {
        assert!(owner_page(&page(true, false, false), false));
        assert!(
            !owner_page(&page(false, false, false), false),
            "reason: unconfirmed"
        );
        assert!(
            !owner_page(&page(true, true, false), false),
            "reason: carried"
        );
        assert!(
            !owner_page(&page(true, false, true), false),
            "reason: preview"
        );
        assert!(
            !owner_page(&page(true, false, false), true),
            "reason: user_page"
        );
    }
}
