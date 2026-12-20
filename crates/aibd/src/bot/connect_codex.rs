//! Dots' card on 「BOT 串接」's page (batch 8): where the Codex desktop app's App Server listens
//! and which desktop conversation is Dots ([`super::transport_codex::Settings`]).
//!
//! - `bot_codex_set {bot, endpoint, thread_id}`: kept at once. The address can only be this
//!   computer's own (`ws://127.0.0.1:PORT`, `ws://localhost:PORT`, `ws://[::1]:PORT`, or
//!   `unix:///path` on macOS and Linux), and no key goes with a letter, so there is no owner
//!   window here (unlike a new API address, [`super::connect::OP_API`]).
//! - The page's status gets each Codex desktop bot's `codex: {endpoint, thread_id}` (empty when
//!   not set) from [`add_codex`].
//!
//! The page itself and its act routing belong to the plugin page's line (batch 9): it calls
//! [`add_codex`] from `bot_connect_status` and [`act`] for [`CODEX_SET`].

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::caps::Via;
use super::transport_codex::Settings;
use crate::api::AppState;

pub const CODEX_SET: &str = "bot_codex_set";

/// Each Codex desktop bot's address and conversation in the tabs (empty when not set).
pub fn add_codex(v: &mut Value, data_dir: &Path) {
    let Some(tabs) = v["tabs"].as_array_mut() else {
        return;
    };
    for b in tabs
        .iter_mut()
        .filter_map(|t| t["bots"].as_array_mut())
        .flatten()
    {
        if b["via"] != Via::CodexDesktop.word() {
            continue;
        }
        let Some(id) = b["id"].as_str().map(str::to_owned) else {
            continue;
        };
        let s = Settings::load(data_dir, &id).ok().flatten();
        b["codex"] = json!({
            "endpoint": s.as_ref().map_or("", |s| s.endpoint.as_str()),
            "thread_id": s.as_ref().map_or("", |s| s.thread_id.as_str()),
        });
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodexBody {
    #[serde(rename = "type")]
    _kind: String,
    bot: String,
    endpoint: String,
    thread_id: String,
}

fn refuse(status: StatusCode, code: &'static str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": code, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// The settings a body asks for, checked: the bot's id and what to keep, or the refusal's code.
pub fn settings_of(body: Value) -> Result<(&'static str, Settings), &'static str> {
    let req: CodexBody = serde_json::from_value(body).map_err(|_| "bot_codex_fields")?;
    let cap = super::caps::of(&req.bot)
        .filter(|c| c.via == Via::CodexDesktop)
        .ok_or("bot_not_codex")?;
    let endpoint = super::ws::Endpoint::parse(&req.endpoint)
        .ok_or("bot_codex_shape")?
        .word();
    let s = Settings {
        endpoint,
        thread_id: req.thread_id.trim().to_ascii_lowercase(),
    };
    s.check().map_err(|_| "bot_codex_shape")?;
    Ok((cap.id, s))
}

/// `bot_codex_set` for the built-in page `by`; `data` is the bots' data folder.
pub async fn act(st: AppState, body: Value, by: String, data: PathBuf) -> Response {
    let (id, s) = match settings_of(body) {
        Ok(x) => x,
        Err(code) => return refuse(StatusCode::BAD_REQUEST, code),
    };
    let saved = tokio::task::spawn_blocking(move || s.save(&data, id)).await;
    match saved {
        Ok(Ok(())) => {
            crate::seats::side_event(&st, "bot", "bot.codex_set", json!({"bot": id, "by": by}))
                .await;
            Json(json!({"done": true, "bot": id})).into_response()
        }
        Ok(Err(code)) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREAD: &str = "0199A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B";

    #[test]
    fn only_a_local_address_and_a_conversation_id_are_kept() {
        let ok = settings_of(json!({"type": CODEX_SET, "bot": "codexbot",
            "endpoint": " ws://127.0.0.1:4500/ ", "thread_id": THREAD}))
        .unwrap();
        assert_eq!(ok.0, "codexbot");
        assert_eq!(ok.1.endpoint, "ws://127.0.0.1:4500");
        assert_eq!(ok.1.thread_id, THREAD.to_ascii_lowercase());
        let no = |b: Value| settings_of(b).unwrap_err();
        assert_eq!(
            no(
                json!({"type": CODEX_SET, "bot": "codexbot", "endpoint": "ws://192.0.2.7:4500", "thread_id": THREAD})
            ),
            "bot_codex_shape"
        );
        assert_eq!(
            no(
                json!({"type": CODEX_SET, "bot": "codexbot", "endpoint": "ws://127.0.0.1:4500", "thread_id": "abc"})
            ),
            "bot_codex_shape"
        );
        assert_eq!(
            no(
                json!({"type": CODEX_SET, "bot": "grokapi", "endpoint": "ws://127.0.0.1:4500", "thread_id": THREAD})
            ),
            "bot_not_codex"
        );
        assert_eq!(
            no(json!({"type": CODEX_SET, "bot": "codexbot", "endpoint": "ws://127.0.0.1:4500"})),
            "bot_codex_fields"
        );
    }

    #[test]
    fn the_status_shows_the_kept_address() {
        let d = tempfile::tempdir().unwrap();
        let mut v = json!({"tabs": [{"bots": [{"id": "codexbot", "via": "codex_desktop"},
                                              {"id": "grokapi", "via": "api"}]}]});
        add_codex(&mut v, d.path());
        assert_eq!(v["tabs"][0]["bots"][0]["codex"]["endpoint"], "");
        assert!(v["tabs"][0]["bots"][1].get("codex").is_none());
        Settings {
            endpoint: "ws://127.0.0.1:4500".into(),
            thread_id: THREAD.to_ascii_lowercase(),
        }
        .save(d.path(), "codexbot")
        .unwrap();
        add_codex(&mut v, d.path());
        assert_eq!(
            v["tabs"][0]["bots"][0]["codex"]["endpoint"],
            "ws://127.0.0.1:4500"
        );
    }
}
