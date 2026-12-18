//! The switch for how many messages one seat may send another in a rolling hour.
//!
//! `POST /api/v1/act`, from the built-in page in this pairing only (as `talk_resume`; a seat's
//! token is refused):
//! - `{"type":"talk_limit_set","level":"standard"|"wide"|"off"|"unlimited"}`: one seat may send
//!   60 / 240 / any number of messages in a rolling hour; `unlimited` lifts the two stops below
//!   too. Written to `<data>/talk-limit.json`, kept over a restart, each move journaled as
//!   `talk.limit.set` (from, to, who).
//! - `{"type":"talk_limit_status"}`: the level now and the limits that stay whatever it is.
//!
//! At every level but `unlimited`, the two stops against seats talking without end stay: a cabin's
//! [`crate::seat_send::CABIN_PER_HOUR`] in the hour stops the cabin until a person presses
//! 繼續, and [`crate::seat_send::ROUND_LIMIT`] rounds between two seats with no person typing
//! stops the pair. `unlimited` (Andy 12-18: 「一定要有一個設定是,全不設限」) lifts them both, and
//! a thread's [`crate::threads::QUIET_LIMIT`] posts in a row with no person;
//! only the pace of [`crate::seat_send::PER_MINUTE`] a minute from one seat to another stays,
//! against two seats answering each other in a tight loop. Like the counts themselves this is a
//! pace, not a security line: a missing, unreadable or foreign file is `standard`.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const SET: &str = "talk_limit_set";
pub const STATUS: &str = "talk_limit_status";
pub const FILE: &str = "talk-limit.json";
pub const SCHEMA: &str = "aib-talk-limit/v1";
/// One seat's hour when the level is `wide`.
pub const WIDE_PER_HOUR: usize = 240;

/// How many messages one seat may send in a rolling hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    /// [`crate::seat_send::SEAT_PER_HOUR`] (60).
    #[default]
    Standard,
    /// [`WIDE_PER_HOUR`] (240).
    Wide,
    /// No count per seat; the cabin's hour and the rounds still hold.
    Off,
    /// No count per seat, no cabin hour and no rounds: seats talk until the person stops them
    /// (only the minute's pace stays).
    Unlimited,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Standard => "standard",
            Level::Wide => "wide",
            Level::Off => "off",
            Level::Unlimited => "unlimited",
        }
    }

    pub fn of(w: &str) -> Option<Level> {
        match w {
            "standard" => Some(Level::Standard),
            "wide" => Some(Level::Wide),
            "off" => Some(Level::Off),
            "unlimited" => Some(Level::Unlimited),
            _ => None,
        }
    }

    /// One seat's messages in a rolling hour; `None` = not counted.
    pub fn per_hour(self) -> Option<usize> {
        match self {
            Level::Standard => Some(crate::seat_send::SEAT_PER_HOUR),
            Level::Wide => Some(WIDE_PER_HOUR),
            Level::Off | Level::Unlimited => None,
        }
    }

    /// Whether the cabin's hour and the rounds between two seats hold at this level.
    pub fn stops_hold(self) -> bool {
        self != Level::Unlimited
    }
}

/// The level in `data`; `standard` when missing, a link, too large or not this shape.
pub fn read(data: &Path) -> Level {
    let file = data.join(FILE);
    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 4096);
    ok.then(|| std::fs::read(&file).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["schema"] == SCHEMA)
        .and_then(|v| v["level"].as_str().and_then(Level::of))
        .unwrap_or_default()
}

/// The level this aibd starts with: its data folder's, else `standard`.
pub fn load() -> Level {
    crate::bridge_cfg::dir()
        .map(|d| read(&d))
        .unwrap_or_default()
}

/// Write the level, who moved it and when.
pub fn write(data: &Path, level: Level, by: &str, at: u64) -> Result<(), &'static str> {
    let file = data.join(FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("talk_limit_store");
    }
    let body = serde_json::to_vec(&json!({"schema": SCHEMA, "level": level.word(), "by": by,
        "at": at}))
    .map_err(|_| "talk_limit_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "talk_limit_store")
}

/// Whether a page may move or read the switch: the built-in page in this pairing only; a user
/// folder page (HTML an AI can write) and a pairing carried over an update may not.
pub fn page_may_move(user_page: bool, carried: bool) -> bool {
    !user_page && !carried
}

/// `{level}` of a set body (nothing else taken).
pub fn parse(body: &Value) -> Option<Level> {
    let o = body.as_object()?;
    if o.keys().any(|k| k != "type" && k != "level") {
        return None;
    }
    Level::of(o.get("level")?.as_str()?)
}

/// What the page shows: the level, one seat's hour (`null` = not counted), the two stops
/// (`null` when `unlimited` lifts them) and the minute's pace that stays at every level.
pub fn status_of(level: Level) -> Value {
    let held = level.stops_hold();
    json!({
        "level": level.word(),
        "levels": ["standard", "wide", "off", "unlimited"],
        "seat_per_hour": level.per_hour(),
        "cabin_per_hour": held.then_some(crate::seat_send::CABIN_PER_HOUR),
        "round_limit": held.then_some(crate::seat_send::ROUND_LIMIT),
        "thread_quiet_limit": held.then_some(crate::threads::QUIET_LIMIT),
        "per_minute": crate::seat_send::PER_MINUTE,
    })
}

fn refuse(status: StatusCode, reason: &str, message: &str) -> Response {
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

/// `talk_limit_set`, for the built-in page `by` (`page:<pair>`).
pub async fn set(st: AppState, body: Value, by: String) -> Response {
    let Some(level) = parse(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "talk_limit_body",
            "body must be {type, level: standard|wide|off|unlimited}",
        );
    };
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "talk_limit_off",
            "aibd has no data folder for the switch here",
        );
    };
    let at = crate::pair_carry::now_unix();
    let b2 = by.clone();
    let wrote = tokio::task::spawn_blocking(move || write(&data, level, &b2, at)).await;
    if !matches!(wrote, Ok(Ok(()))) {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "talk_limit_store",
            "the switch could not be written",
        );
    }
    let from = crate::seat_send::set_level(level);
    crate::seats::side_event(
        &st,
        SET,
        "talk.limit.set",
        json!({"from": from.word(), "to": level.word(), "by": by, "at": at}),
    )
    .await;
    let mut out = status_of(level);
    out["done"] = json!(true);
    out["from"] = json!(from.word());
    Json(out).into_response()
}

/// `talk_limit_status`, for the built-in page.
pub async fn status() -> Response {
    Json(status_of(crate::seat_send::level())).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_built_in_page_in_this_pairing() {
        assert!(page_may_move(false, false));
        assert!(!page_may_move(true, false), "reason: user_page_may_move");
        assert!(!page_may_move(false, true), "reason: carried_pair_may_move");
        assert!(!page_may_move(true, true));
    }

    #[test]
    fn levels_and_body() {
        assert_eq!(Level::Standard.per_hour(), Some(60));
        assert_eq!(Level::Wide.per_hour(), Some(240));
        assert_eq!(Level::Off.per_hour(), None);
        assert_eq!(Level::Unlimited.per_hour(), None);
        for w in ["standard", "wide", "off", "unlimited"] {
            assert_eq!(Level::of(w).map(Level::word), Some(w));
        }
        assert_eq!(
            parse(&json!({"type": SET, "level": "wide"})),
            Some(Level::Wide)
        );
        assert_eq!(parse(&json!({"type": SET, "level": "huge"})), None);
        assert_eq!(parse(&json!({"type": SET})), None);
        assert_eq!(
            parse(&json!({"type": SET, "level": "off", "cabin": 0})),
            None
        );
        let s = status_of(Level::Off);
        assert_eq!(s["seat_per_hour"], Value::Null);
        assert_eq!(s["cabin_per_hour"], 360);
        assert_eq!(s["round_limit"], 40);
        // unlimited: the two stops are said lifted; the minute's pace is said kept
        let u = status_of(Level::Unlimited);
        assert_eq!(u["level"], "unlimited");
        assert_eq!(
            u["cabin_per_hour"],
            Value::Null,
            "reason: unlimited_says_cabin_held"
        );
        assert_eq!(
            u["round_limit"],
            Value::Null,
            "reason: unlimited_says_rounds_held"
        );
        assert_eq!(u["thread_quiet_limit"], Value::Null);
        assert_eq!(s["thread_quiet_limit"], 20);
        assert_eq!(u["per_minute"], 6);
        assert_eq!(s["per_minute"], 6);
    }

    /// The level written is the level read after a restart; a missing, foreign or linked file
    /// is `standard`.
    #[test]
    fn kept_over_a_restart() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Level::Standard);
        write(d.path(), Level::Wide, "page:00", 1).unwrap();
        assert_eq!(read(d.path()), Level::Wide);
        write(d.path(), Level::Off, "page:00", 2).unwrap();
        assert_eq!(read(d.path()), Level::Off);
        write(d.path(), Level::Unlimited, "page:00", 3).unwrap();
        assert_eq!(
            read(d.path()),
            Level::Unlimited,
            "reason: unlimited_not_kept"
        );
        std::fs::write(d.path().join(FILE), r#"{"schema":"x","level":"off"}"#).unwrap();
        assert_eq!(read(d.path()), Level::Standard);
        std::fs::write(d.path().join(FILE), "not json").unwrap();
        assert_eq!(read(d.path()), Level::Standard);
    }
}
