//! 「BOT 串接」's plugin page (shared bot core plan §12, batch 4; Andy 12-20): shared settings
//! on top, and below them one tab per brand. Until the shared settings are done the tabs are
//! shown greyed, with the one thing to finish first (Andy chose 「變灰顯示」).
//!
//! Acts, from the built-in page in this pairing only ([`crate::seat_input`] checks):
//!
//! - `bot_connect_status {}`: the shared area (each item set or what is missing), the shared
//!   settings ([`crate::plugin_settings`] table `duet-mailbox`), and the tabs with each bot's
//!   key state. No key, token or part of one is in it.
//! - `bot_key_set {bot, key, ticket?}`: keeps an API bot's key ([`super::accounts::KeyStore`])
//!   with the owner's fingerprint ([`OP`]), the way the GitHub token card does: the first send
//!   raises the window (its parameters hold the key's SHA-256, never the key), the same body
//!   sent again with the approved ticket keeps it. The key is moved, never copied, and is in no
//!   answer, event, window or log.
//! - `bot_key_forget {bot}`: removes it (nothing to leak; the page asks first).
//! - `bot_check {bot}`: the five-step health check ([`super::health`]).
//! - `bot_api_set {bot, base_url, model, ticket?}` (batch 5, Andy 12-20 「外掛頁加兩格」): an API
//!   bot's address and model ([`super::transport_api::Settings`]). Changing only the model is
//!   kept at once; a new address needs the owner's fingerprint ([`OP_API`]), because the key is
//!   sent there: the window names its host.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::accounts::{self, Key, KeyStore};
use crate::api::AppState;

pub const STATUS: &str = "bot_connect_status";
pub const KEY_SET: &str = "bot_key_set";
pub const KEY_FORGET: &str = "bot_key_forget";
pub const CHECK: &str = "bot_check";
/// The owner check's operation (on [`crate::owner_ok::WIRED`]).
pub const OP: &str = "bot.key_set";
pub const API_SET: &str = "bot_api_set";
/// The owner check for a new API address.
pub const OP_API: &str = "bot.api_set";

/// The brands' tabs, in the page's order: the capability table's `parent`, and what the tab
/// says. A brand with no row yet is shown as coming later.
pub const TABS: &[(&str, &str)] = &[
    ("claude", "Claude Duet"),
    ("grok", "Grok"),
    ("codex", "Dots"),
    ("muse", "Muse"),
];

/// One item of the shared area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub title: &'static str,
    pub ok: bool,
    /// Whether the tabs wait for it.
    pub required: bool,
    pub say: String,
}

fn item(id: &'static str, title: &'static str, ok: bool, required: bool, say: String) -> Item {
    Item {
        id,
        title,
        ok,
        required,
        say,
    }
}

/// `HH:MM` times, comma separated, at most 8; empty is "none set".
pub fn wake_times_ok(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return true;
    }
    let parts: Vec<&str> = s.split(',').map(str::trim).collect();
    parts.len() <= 8
        && parts.iter().all(|p| {
            let b = p.as_bytes();
            b.len() == 5
                && b[2] == b':'
                && b[..2].iter().chain(&b[3..]).all(u8::is_ascii_digit)
                && p[..2].parse::<u8>().is_ok_and(|h| h < 24)
                && p[3..].parse::<u8>().is_ok_and(|m| m < 60)
        })
}

/// The shared area from the mailbox's GitHub side and the shared settings' values.
pub fn shared(gh: &accounts::GithubState, v: &Value) -> Vec<Item> {
    let mailbox = match (&gh.mailbox, gh.unreadable) {
        (Some((repo, pr)), _) => item(
            "mailbox",
            "信箱 repo",
            true,
            true,
            format!("已設好：{repo}，PR #{pr}"),
        ),
        (None, true) => item(
            "mailbox",
            "信箱 repo",
            false,
            true,
            "信箱設定檔讀不懂，請重新設定".into(),
        ),
        (None, false) => item(
            "mailbox",
            "信箱 repo",
            false,
            true,
            "還沒填信箱 repo 和 PR 號碼".into(),
        ),
    };
    let token = if gh.token {
        item("github_token", "GitHub 通行碼", true, true, "已設好".into())
    } else {
        item(
            "github_token",
            "GitHub 通行碼",
            false,
            true,
            "這台還沒有 GitHub 通行碼；貼一張同時勾了信箱 repo 和私人同步 repo 的通行碼".into(),
        )
    };
    let sync = v["sync_repo"].as_str().unwrap_or("").trim().to_owned();
    let sync = if sync.is_empty() {
        item(
            "sync_repo",
            "私人同步 repo",
            false,
            false,
            "還沒填；文字同步（第 3 批）才用得到，不擋下面的分頁".into(),
        )
    } else if crate::gh_view::repo_ok(&sync) {
        item(
            "sync_repo",
            "私人同步 repo",
            true,
            false,
            format!("已設好：{sync}（推之前會先確認它是私人 repo）"),
        )
    } else {
        item(
            "sync_repo",
            "私人同步 repo",
            false,
            false,
            "格式不對，要寫成「帳號/repo 名稱」".into(),
        )
    };
    let chars = v["max_chars"].as_i64().unwrap_or(8000);
    let per_min = v["per_min"].as_i64().unwrap_or(6);
    let limits = item(
        "limits",
        "安全上限",
        true,
        false,
        format!("一封最多 {chars} 字，每席每分鐘最多 {per_min} 封"),
    );
    let days = v["keep_days"].as_i64().unwrap_or(14);
    let attach = item(
        "attach",
        "附件資料夾",
        true,
        false,
        format!("「{}」，保留 {days} 天", crate::duet_attach::ATTACH_NAME),
    );
    let wake = v["wake_times"].as_str().unwrap_or("").trim().to_owned();
    let wake = if wake.is_empty() {
        item(
            "wake",
            "排程喚醒預設",
            true,
            false,
            "還沒設（不叫醒；之後再設也可以）".into(),
        )
    } else if wake_times_ok(&wake) {
        item("wake", "排程喚醒預設", true, false, format!("每天 {wake}"))
    } else {
        item(
            "wake",
            "排程喚醒預設",
            false,
            false,
            "時間格式不對，例如 09:00,14:00".into(),
        )
    };
    vec![mailbox, token, sync, limits, attach, wake]
}

/// The first item the tabs wait for, if any.
pub fn first_missing(items: &[Item]) -> Option<&Item> {
    items.iter().find(|i| i.required && !i.ok)
}

/// What the mailbox has carried so far (the Duet tab's 「目前狀態」).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traffic {
    pub letters_out: u64,
    pub replies_in: u64,
    /// The last reply, unix seconds.
    pub woke: Option<i64>,
}

/// The tabs: each brand's bots with their key state (no value) and, for the mailbox bot, its
/// traffic so far.
pub fn tabs(store: &dyn KeyStore, duet: &Traffic) -> Vec<Value> {
    TABS.iter()
        .map(|(brand, title)| {
            let bots: Vec<Value> = super::caps::TABLE
                .iter()
                .filter(|c| c.parent == *brand)
                .map(|c| {
                    let slot = accounts::api_slot(c.id);
                    let mut b = json!({
                        "id": c.id, "name": c.name, "wired": c.wired,
                        "via": c.via.word(), "needs_key": slot.is_some(),
                    });
                    if let Some(slot) = slot {
                        b["key"] = json!(accounts::key_word(store, &slot));
                    }
                    if c.via == super::caps::Via::GithubMailbox {
                        b["letters_out"] = json!(duet.letters_out);
                        b["replies_in"] = json!(duet.replies_in);
                        b["woke"] = json!(duet.woke);
                    }
                    b
                })
                .collect();
            json!({"brand": brand, "title": title, "soon": bots.is_empty(), "bots": bots})
        })
        .collect()
}

/// The whole answer of `bot_connect_status`.
pub fn status_value(
    gh: &accounts::GithubState,
    settings: &Value,
    store: &dyn KeyStore,
    duet: &Traffic,
) -> Value {
    let items = shared(gh, &settings["values"]);
    let missing =
        first_missing(&items).map(|i| json!({"id": i.id, "title": i.title, "say": i.say}));
    let shown: Vec<Value> = items
        .iter()
        .map(|i| json!({"id": i.id, "title": i.title, "ok": i.ok, "required": i.required, "say": i.say}))
        .collect();
    json!({
        "store": accounts::store_word(),
        "shared": {"ready": missing.is_none(), "first_missing": missing, "items": shown},
        "settings": settings,
        "tabs": tabs(store, duet),
    })
}

fn traffic_of(data_dir: &Path) -> Traffic {
    crate::duet_mailbox::State::load(data_dir)
        .map(|s| Traffic {
            letters_out: s.tally.letters_out,
            replies_in: s.tally.replies_in,
            woke: s.woke.values().copied().max(),
        })
        .unwrap_or_default()
}

fn refuse(status: StatusCode, code: &'static str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": code, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn plugin_on() -> bool {
    crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::duet_mailbox::PLUGIN))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// One of the page's acts (`kind` from its match), for the built-in page `by`.
pub async fn act(kind: &str, st: AppState, body: Value, by: String) -> Response {
    if !plugin_on() {
        return refuse(StatusCode::FORBIDDEN, "plugin_off");
    }
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "bot_connect_unavailable");
    };
    match kind {
        STATUS => {
            let settings_dir = crate::registry::data_of(&st);
            let r = tokio::task::spawn_blocking(move || {
                let table = crate::plugin_settings::table_of(crate::plugin_settings::BOT_CONNECT)?;
                let settings = crate::plugin_settings::get(
                    &settings_dir,
                    crate::plugin_settings::BOT_CONNECT,
                    table,
                )
                .ok()?;
                let store = accounts::store(&data);
                let mut v = status_value(
                    &accounts::github_state(&data),
                    &settings,
                    store.as_ref(),
                    &traffic_of(&data),
                );
                add_api(&mut v, &data);
                Some(v)
            })
            .await;
            match r {
                Ok(Some(v)) => Json(v).into_response(),
                Ok(None) => refuse(StatusCode::SERVICE_UNAVAILABLE, "store_unreadable"),
                Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            }
        }
        CHECK => {
            let Some(cap) = bot_of(&body) else {
                return refuse(StatusCode::BAD_REQUEST, "bot_unknown");
            };
            let r = tokio::task::spawn_blocking(move || {
                let store = accounts::store(&data);
                let wire = crate::pr_api::Curl(crate::duet_mailbox::system_curl(|k| {
                    std::env::var(k).ok()
                }));
                let h = super::health::of_bot(cap, &data, store.as_ref(), &wire, unix_now());
                super::health::report(cap.id, &h)
            })
            .await;
            match r {
                Ok(v) => Json(v).into_response(),
                Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            }
        }
        KEY_FORGET => {
            let Some(slot) = bot_of(&body).and_then(|c| accounts::api_slot(c.id)) else {
                return refuse(StatusCode::BAD_REQUEST, "bot_takes_no_key");
            };
            let r = tokio::task::spawn_blocking(move || accounts::store(&data).forget(&slot)).await;
            match r {
                Ok(Ok(())) => {
                    crate::seats::side_event(
                        &st,
                        "bot",
                        "bot.key_forgotten",
                        json!({"bot": slot.bot, "by": by}),
                    )
                    .await;
                    Json(json!({"done": true, "bot": slot.bot})).into_response()
                }
                Ok(Err(code)) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code),
                Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            }
        }
        KEY_SET => key_set(st, body, by, data).await,
        API_SET => api_set(st, body, by, data).await,
        _ => refuse(StatusCode::BAD_REQUEST, "body"),
    }
}

fn bot_of(body: &Value) -> Option<&'static super::caps::Cap> {
    body.get("bot")
        .and_then(Value::as_str)
        .and_then(super::caps::of)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyBody {
    #[serde(rename = "type")]
    _kind: String,
    bot: String,
    key: String,
    #[serde(default)]
    ticket: Option<String>,
}

/// The owner's window for keeping `key` as `bot`'s key: the parameters hold the key's SHA-256.
pub fn ask_of(bot: &str, key: &Key, by: String) -> crate::owner_ok::Ask {
    let params = json!({
        "bot": bot,
        "key_sha256": crate::owner_ok::params_sha256(key.expose()),
    });
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: format!("{bot} · API 金鑰"),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

async fn key_set(st: AppState, body: Value, by: String, data: std::path::PathBuf) -> Response {
    let Ok(mut req) = serde_json::from_value::<KeyBody>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "bot_key_fields");
    };
    // moved, not copied: the only copy is the Key, zeroed when dropped
    let raw = std::mem::take(&mut req.key);
    let Some(key) = Key::new(raw.trim().as_bytes().to_vec()) else {
        let mut raw = raw.into_bytes();
        raw.fill(0);
        return refuse(StatusCode::BAD_REQUEST, "bot_key_shape");
    };
    {
        let mut raw = raw.into_bytes();
        raw.fill(0);
    }
    let Some(slot) = accounts::api_slot(&req.bot) else {
        return refuse(StatusCode::BAD_REQUEST, "bot_takes_no_key");
    };
    let ask = ask_of(slot.bot, &key, by.clone());
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&ask);
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let kept = tokio::task::spawn_blocking(move || accounts::store(&data).write(&slot, &key)).await;
    match kept {
        Ok(Ok(())) => {
            crate::seats::side_event(
                &st,
                "bot",
                "bot.key_set",
                json!({"bot": slot.bot, "by": by}),
            )
            .await;
            Json(json!({"done": true, "stored": true, "bot": slot.bot})).into_response()
        }
        Ok(Err(code)) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    }
}

/// Each API bot's address and model in the tabs (`api: {base_url, model}`, empty when not set).
pub fn add_api(v: &mut Value, data_dir: &Path) {
    let Some(tabs) = v["tabs"].as_array_mut() else {
        return;
    };
    for b in tabs
        .iter_mut()
        .filter_map(|t| t["bots"].as_array_mut())
        .flatten()
    {
        if b["via"] != super::caps::Via::Api.word() {
            continue;
        }
        let Some(id) = b["id"].as_str().map(str::to_owned) else {
            continue;
        };
        let s = super::transport_api::Settings::load(data_dir, &id)
            .ok()
            .flatten();
        b["api"] = json!({
            "base_url": s.as_ref().map_or("", |s| s.base_url.as_str()),
            "model": s.as_ref().map_or("", |s| s.model.as_str()),
        });
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApiBody {
    #[serde(rename = "type")]
    _kind: String,
    bot: String,
    base_url: String,
    model: String,
    #[serde(default)]
    ticket: Option<String>,
}

/// The owner's window for sending `bot`'s key to a new address: it names the host.
pub fn api_ask_of(
    bot: &str,
    s: &super::transport_api::Settings,
    by: String,
) -> crate::owner_ok::Ask {
    let params = json!({"bot": bot, "host": s.host(), "base_url": s.base_url, "model": s.model});
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_API,
        resource: format!("{bot} · API 網址"),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// Whether keeping `new` needs the owner: its address is not the one kept now.
pub fn api_needs_owner(
    kept: Option<&super::transport_api::Settings>,
    new: &super::transport_api::Settings,
) -> bool {
    kept.is_none_or(|k| k.base_url != new.base_url)
}

async fn api_set(st: AppState, body: Value, by: String, data: std::path::PathBuf) -> Response {
    let Ok(req) = serde_json::from_value::<ApiBody>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "bot_api_fields");
    };
    let Some(cap) = super::caps::of(&req.bot).filter(|c| c.via == super::caps::Via::Api) else {
        return refuse(StatusCode::BAD_REQUEST, "bot_takes_no_key");
    };
    let d = data.clone();
    let kept = tokio::task::spawn_blocking(move || {
        super::transport_api::Settings::load(&d, cap.id)
            .ok()
            .flatten()
    })
    .await
    .unwrap_or(None);
    let new = super::transport_api::Settings {
        base_url: req.base_url.trim().trim_end_matches('/').to_owned(),
        model: req.model.trim().to_owned(),
        system: kept.as_ref().and_then(|k| k.system.clone()),
    };
    if new.check().is_err() {
        return refuse(StatusCode::BAD_REQUEST, "bot_api_shape");
    }
    if api_needs_owner(kept.as_ref(), &new) {
        let ask = api_ask_of(cap.id, &new, by.clone());
        let Some(ticket) = req.ticket else {
            return crate::repos::asked(&ask);
        };
        if !crate::owner_ok::approved_for(&ticket, &ask) {
            return crate::repos::not_approved();
        }
    }
    let saved = tokio::task::spawn_blocking(move || new.save(&data, cap.id)).await;
    match saved {
        Ok(Ok(())) => {
            crate::seats::side_event(&st, "bot", "bot.api_set", json!({"bot": cap.id, "by": by}))
                .await;
            Json(json!({"done": true, "bot": cap.id})).into_response()
        }
        Ok(Err(code)) => refuse(StatusCode::INTERNAL_SERVER_ERROR, code),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounts::{api_slot, key_dir, FileStore, GithubState};

    #[test]
    fn a_new_address_needs_the_owner_and_names_its_host() {
        use super::super::transport_api::Settings;
        let s = |u: &str, m: &str| Settings {
            base_url: u.into(),
            model: m.into(),
            system: None,
        };
        let kept = s("https://api.a.test/v1", "m1");
        assert!(api_needs_owner(None, &kept), "reason: first_address");
        assert!(!api_needs_owner(
            Some(&kept),
            &s("https://api.a.test/v1", "m2")
        ));
        assert!(api_needs_owner(
            Some(&kept),
            &s("https://api.b.test/v1", "m1")
        ));
        let ask = api_ask_of(
            "grokapi",
            &s("https://api.b.test:8443/v1", "m"),
            "page:x".into(),
        );
        assert_eq!(ask.operation, OP_API);
        let p: Value = serde_json::from_slice(&ask.params).unwrap();
        assert_eq!(p["host"], "api.b.test");
        assert_eq!(p["base_url"], "https://api.b.test:8443/v1");
        let d = tempfile::tempdir().unwrap();
        s("https://api.a.test/v1", "m1")
            .save(d.path(), "grokapi")
            .unwrap();
        let mut v = json!({"tabs": [{"bots": [{"id": "grokapi", "via": "api"}, {"id": "claudebot", "via": "github_mailbox"}]}]});
        add_api(&mut v, d.path());
        assert_eq!(v["tabs"][0]["bots"][0]["api"]["model"], "m1");
        assert!(v["tabs"][0]["bots"][1].get("api").is_none());
    }

    fn values(sync: &str, wake: &str) -> Value {
        json!({"sync_repo": sync, "max_chars": 8000, "per_min": 6, "keep_days": 14, "wake_times": wake})
    }

    fn gh(mailbox: bool, token: bool) -> GithubState {
        GithubState {
            mailbox: mailbox.then(|| ("owner/box".to_owned(), 7)),
            unreadable: false,
            token,
        }
    }

    #[test]
    fn the_tabs_wait_for_the_mailbox_then_the_token() {
        let items = shared(&gh(false, false), &values("", ""));
        assert_eq!(first_missing(&items).map(|i| i.id), Some("mailbox"));
        let items = shared(&gh(true, false), &values("", ""));
        assert_eq!(first_missing(&items).map(|i| i.id), Some("github_token"));
        let items = shared(&gh(true, true), &values("", ""));
        assert_eq!(
            first_missing(&items),
            None,
            "the sync repo does not hold the tabs"
        );
        let sync = items.iter().find(|i| i.id == "sync_repo").unwrap();
        assert!(!sync.ok && !sync.required);
    }

    #[test]
    fn every_shared_item_says_something_plain() {
        let items = shared(&gh(true, true), &values("me/notes", "09:00,14:00"));
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        assert_eq!(
            ids,
            [
                "mailbox",
                "github_token",
                "sync_repo",
                "limits",
                "attach",
                "wake"
            ]
        );
        assert!(items.iter().all(|i| i.ok && !i.say.is_empty()));
        assert!(items[0].say.contains("PR #7"));
        assert!(items[5].say.contains("09:00,14:00"));
        let bad = shared(&gh(true, true), &values("not a repo", "9am"));
        assert!(!bad[2].ok && !bad[5].ok);
        assert_eq!(first_missing(&bad), None);
    }

    #[test]
    fn wake_times_are_hours_and_minutes() {
        assert!(wake_times_ok("") && wake_times_ok("09:00") && wake_times_ok("09:00, 23:59"));
        for bad in ["9:00", "24:00", "09:60", "09-00", "ab:cd", "09:00,,10:00"] {
            assert!(!wake_times_ok(bad), "{bad}");
        }
        let many = ["09:00"; 9].join(",");
        assert!(!wake_times_ok(&many));
    }

    #[test]
    fn the_tabs_follow_the_table_and_show_no_key() {
        let d = tempfile::tempdir().unwrap();
        let s = FileStore {
            dir: key_dir(d.path()),
        };
        let slot = api_slot("grokapi").unwrap();
        s.write(&slot, &Key::new(b"xai-SECRETSECRET".to_vec()).unwrap())
            .unwrap();
        let t = Traffic {
            letters_out: 3,
            replies_in: 2,
            woke: Some(100),
        };
        let tabs = tabs(&s, &t);
        let brands: Vec<_> = tabs.iter().map(|t| t["brand"].as_str().unwrap()).collect();
        assert_eq!(brands, ["claude", "grok", "codex", "muse"]);
        assert_eq!(tabs[0]["bots"][0]["id"], crate::bot::DUET);
        assert_eq!(tabs[0]["bots"][0]["needs_key"], false);
        assert_eq!(tabs[0]["bots"][0]["letters_out"], 3);
        assert_eq!(tabs[1]["bots"][0]["key"], "key_set");
        assert_eq!(tabs[3]["soon"], true);
        let text = serde_json::to_string(&tabs).unwrap();
        assert!(!text.contains("SECRET"), "no key in the answer");
    }

    #[test]
    fn the_status_is_greyed_until_the_shared_part_is_done() {
        let d = tempfile::tempdir().unwrap();
        let s = FileStore {
            dir: key_dir(d.path()),
        };
        let settings = json!({"id": "duet-mailbox", "revision": 0, "values": values("", "")});
        let v = status_value(&gh(false, false), &settings, &s, &Traffic::default());
        assert_eq!(v["shared"]["ready"], false);
        assert_eq!(v["shared"]["first_missing"]["id"], "mailbox");
        assert_eq!(v["tabs"].as_array().unwrap().len(), TABS.len());
        let v = status_value(&gh(true, true), &settings, &s, &Traffic::default());
        assert_eq!(v["shared"]["ready"], true);
        assert!(v["shared"]["first_missing"].is_null());
    }

    #[test]
    fn the_window_holds_the_keys_hash_never_the_key() {
        let k = Key::new(b"xai-SECRETSECRET".to_vec()).unwrap();
        let a = ask_of("grokapi", &k, "page:x".into());
        assert_eq!(a.operation, OP);
        let p = String::from_utf8(a.params.clone()).unwrap();
        assert!(!p.contains("SECRET") && p.contains("key_sha256"));
        assert!(!a.resource.contains("SECRET"));
    }
}
