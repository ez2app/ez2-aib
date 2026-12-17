//! 「AIB 主機」's space limit (DRAFT-aib-plugin-spec-v1 r3 §8; 9ad07 12-15 ④): the plugin's own
//! settings `low_free_gb` (5–500, default 25) and `on_low` (`warn` | `no_compile` | `auto_clean`,
//! default `warn`), kept in the plugin's settings file (spec r3 §3.1, [`settings_file`]).
//! - Apart from the host cards' display settings (`plugin_settings` table `aib-host`, in
//!   `<data>/plugin-settings/aib-host/settings.json`): those are page-only and never ask the
//!   owner; these limits can ask the owner's fingerprint, so they share no file and no key.
//!
//! - `act host_limits_get {}`: the limit now, with its range and choices.
//! - `act host_limits_set {low_free_gb?, on_low?, ticket?}`: the built-in page in this pairing
//!   only. Turning to `auto_clean`, or changing anything while it is on, needs the owner's
//!   fingerprint (`owner_when: "auto_clean"`; [`OP_AUTO_CLEAN`], the ticket bound to the new
//!   limit). v1 deletes nothing: `auto_clean` picks like `no_compile` until the real-delete commit
//!   (afb95 review first).
//! - Then aibd writes the limit into aib-lease's own file beside the hosts file
//!   ([`aib_lease::hosts::limits_path`]): `no_pick_below_gb` is the limit for `no_compile` only;
//!   for `warn` and `auto_clean` it is aib-lease's own 15 GB, so a warning or a clean never
//!   changes which machine is picked (9ad07 12-15).
//!   aib-lease reads that file and falls back to 15 GB.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::api::AppState;

pub const GET: &str = "host_limits_get";
pub const SET: &str = "host_limits_set";
/// The owner's fingerprint for `on_low: auto_clean` (spec r3 §8 `owner_when`).
pub const OP_AUTO_CLEAN: &str = "host.on_low_auto_clean";
pub const LOW_MIN: u64 = aib_lease::hosts::LIMIT_GB_MIN;
pub const LOW_MAX: u64 = aib_lease::hosts::LIMIT_GB_MAX;
pub const LOW_DEFAULT: u64 = 25;
pub const WARN: &str = "warn";
pub const NO_COMPILE: &str = "no_compile";
pub const AUTO_CLEAN: &str = "auto_clean";
pub const ON_LOW: [&str; 3] = [WARN, NO_COMPILE, AUTO_CLEAN];
/// aib-lease's own limit when only warned (its `LOW_DISK_KB`, GB).
pub const LEASE_FLOOR_GB: u64 = aib_lease::hosts::LOW_DISK_KB / (1024 * 1024);
/// The longest settings file read (spec r3 §3.1: ≤ 64 KB).
pub const SETTINGS_MAX: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub low_free_gb: u64,
    pub on_low: &'static str,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            low_free_gb: LOW_DEFAULT,
            on_low: WARN,
        }
    }
}

fn on_low_word(s: &str) -> Option<&'static str> {
    ON_LOW.iter().copied().find(|w| *w == s)
}

/// `<home>/state/aib-plugin/data/<id>/settings.json` (spec r3 §3.1's `<data>`: under aibd's state,
/// never in the plugins folder, where a folder is read as an installed plugin).
pub fn settings_file(home: &Path) -> PathBuf {
    home.join("state")
        .join("aib-plugin")
        .join("data")
        .join(crate::host_plugin::PLUGIN)
        .join("settings.json")
}

/// The settings file's text ⇒ the limits; a value missing, of the wrong type or out of range is
/// its default (and `false`: not all of it read).
pub fn parse_settings(text: &str) -> (Limits, bool) {
    let d = Limits::default();
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text) else {
        return (d, false);
    };
    let low = o
        .get("low_free_gb")
        .and_then(Value::as_u64)
        .filter(|n| (LOW_MIN..=LOW_MAX).contains(n));
    let on = o
        .get("on_low")
        .and_then(Value::as_str)
        .and_then(on_low_word);
    let read = low.is_some() && on.is_some();
    (
        Limits {
            low_free_gb: low.unwrap_or(d.low_free_gb),
            on_low: on.unwrap_or(d.on_low),
        },
        read,
    )
}

/// The limits now: none written ⇒ the defaults; `problem` when a file is there and not read.
pub fn read_limits(home: &Path) -> (Limits, Option<&'static str>) {
    let f = settings_file(home);
    let text = std::fs::File::open(&f).and_then(|h| {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::Read::take(h, SETTINGS_MAX), &mut s)?;
        Ok(s)
    });
    match text {
        Ok(t) => match parse_settings(&t) {
            (l, true) => (l, None),
            (l, false) => (l, Some("settings_not_read")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Limits::default(), None),
        Err(_) => (Limits::default(), Some("settings_not_read")),
    }
}

/// `host_limits_set`'s body: `(low_free_gb?, on_low?, ticket?)`, at least one of the first two;
/// nothing else read.
pub fn asked_set(body: &Value) -> Option<(Option<u64>, Option<&'static str>, Option<String>)> {
    let o = body.as_object()?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type" | "low_free_gb" | "on_low" | "ticket" | "idem_key"
        )
    }) {
        return None;
    }
    let low = match o.get("low_free_gb") {
        None => None,
        Some(v) => Some(v.as_u64().filter(|n| (LOW_MIN..=LOW_MAX).contains(n))?),
    };
    let on = match o.get("on_low") {
        None => None,
        Some(v) => Some(on_low_word(v.as_str()?)?),
    };
    let ticket = match o.get("ticket") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return None,
    };
    (low.is_some() || on.is_some()).then_some((low, on, ticket))
}

/// Does going from `was` to `now` need the owner (spec r3 §8 `owner_when: "auto_clean"`)? Turning
/// it on, or any change while it stays on.
pub fn needs_owner(was: Limits, now: Limits) -> bool {
    now.on_low == AUTO_CLEAN && was != now
}

/// What aibd writes for aib-lease: the limit it picks by (for `warn` its own 15 GB) and the
/// owner's numbers.
pub fn lease_text(l: Limits) -> String {
    let pick = if l.on_low == NO_COMPILE {
        l.low_free_gb
    } else {
        LEASE_FLOOR_GB
    };
    format!(
        "{}\n",
        json!({"no_pick_below_gb": pick, "low_free_gb": l.low_free_gb, "on_low": l.on_low,
               "written_by": "aibd host_limits_set"})
    )
}

fn settings_text(l: Limits) -> String {
    format!(
        "{}\n",
        json!({"low_free_gb": l.low_free_gb, "on_low": l.on_low})
    )
}

/// Written beside the old file and renamed over it: a crash leaves one or the other.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("path_not_absolute".into());
    }
    let dir = path.parent().ok_or("no_folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("no_name")?;
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    (
        status,
        Json(json!({"code": "refused", "reason": reason,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn said(l: Limits, problem: Option<&str>) -> Value {
    json!({"low_free_gb": l.low_free_gb, "on_low": l.on_low,
           "min": LOW_MIN, "max": LOW_MAX, "default": LOW_DEFAULT, "choices": ON_LOW,
           "lease_floor_gb": LEASE_FLOOR_GB, "problem": problem})
}

/// `act host_limits_get {}`.
pub async fn get_act() -> Response {
    let Some(home) = crate::plugins_page::home_now() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    let read = tokio::task::spawn_blocking(move || read_limits(&home)).await;
    let Ok((l, problem)) = read else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "settings_not_read");
    };
    Json(said(l, problem)).into_response()
}

/// `act host_limits_set {low_free_gb?, on_low?, ticket?}` (the caller checks the page).
pub async fn set_act(st: AppState, body: Value, by: String) -> Response {
    let Some((low, on, ticket)) = asked_set(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_host_limits_set");
    };
    let Some(home) = crate::plugins_page::home_now() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    let h = home.clone();
    let Ok((was, _)) = tokio::task::spawn_blocking(move || read_limits(&h)).await else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "settings_not_read");
    };
    let now = Limits {
        low_free_gb: low.unwrap_or(was.low_free_gb),
        on_low: on.unwrap_or(was.on_low),
    };
    if now == was {
        return crate::repos::nothing_to_do("limits_unchanged");
    }
    if needs_owner(was, now) {
        // the ticket binds the new limit
        let bound = json!({"low_free_gb": now.low_free_gb, "on_low": now.on_low});
        let ask = crate::owner_ok::Ask {
            category: aib_approve::category::Category::Command,
            operation: OP_AUTO_CLEAN,
            resource: format!("主機空間低於 {} GB 時自動清理", now.low_free_gb),
            params: serde_json::to_vec(&bound).unwrap_or_default(),
            by,
        };
        let Some(ticket) = ticket else {
            let shown = json!([{"k": "門檻", "v": format!("{} GB", now.low_free_gb)},
                {"k": "不足時", "v": "自動清理(先列清單;真的刪要另一版)"}]);
            return crate::account_relay::asked_with_ticket(&ask, shown).0;
        };
        if !crate::owner_ok::approved_for(&ticket, &ask) {
            return crate::repos::not_approved();
        }
    }
    let (sf, lf) = (settings_file(&home), aib_lease::hosts::limits_path());
    let wrote = tokio::task::spawn_blocking(move || {
        write_whole(&sf, &settings_text(now))?;
        Ok::<_, String>(write_whole(&lf, &lease_text(now)).is_ok())
    })
    .await;
    let lease = match wrote {
        Ok(Ok(lease)) => lease,
        Ok(Err(_)) | Err(_) => {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, "settings_not_written")
        }
    };
    crate::seats::side_event(
        &st,
        "host_plugin",
        "plugin.host_limits_set",
        json!({"old": {"low_free_gb": was.low_free_gb, "on_low": was.on_low},
               "new": {"low_free_gb": now.low_free_gb, "on_low": now.on_low},
               "lease_written": lease}),
    )
    .await;
    let mut v = said(now, None);
    v["done"] = json!(true);
    v["lease_written"] = json!(lease);
    Json(v).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec r3 §8 (9ad07 12-15 ④): the limit is 5–500 GB, default 25, `on_low` one of three;
    /// turning to `auto_clean` or changing anything while it is on needs the owner; aib-lease is
    /// told the limit it picks by (its own 15 GB for a warning) and reads it back the same.
    #[test]
    fn the_space_limit_is_read_in_range_and_auto_clean_needs_the_owner() {
        let d = Limits::default();
        assert_eq!((d.low_free_gb, d.on_low), (25, WARN));
        assert_eq!(
            parse_settings(r#"{"low_free_gb": 40, "on_low": "no_compile"}"#),
            (
                Limits {
                    low_free_gb: 40,
                    on_low: NO_COMPILE
                },
                true
            )
        );
        for bad in [
            r#"{"low_free_gb": 4, "on_low": "warn"}"#,
            r#"{"low_free_gb": 501, "on_low": "warn"}"#,
            r#"{"low_free_gb": 30, "on_low": "delete_all"}"#,
            "[]",
        ] {
            let (l, read) = parse_settings(bad);
            assert!(!read, "reason: bad_settings_read {bad}");
            assert!(l.low_free_gb >= LOW_MIN && l.low_free_gb <= LOW_MAX);
        }
        // the act's body
        assert_eq!(
            asked_set(&json!({"type": SET, "low_free_gb": 30})),
            Some((Some(30), None, None))
        );
        assert_eq!(
            asked_set(&json!({"on_low": "auto_clean", "ticket": "t1"})),
            Some((None, Some(AUTO_CLEAN), Some("t1".into())))
        );
        for bad in [
            json!({}),
            json!({"low_free_gb": 4}),
            json!({"low_free_gb": 501}),
            json!({"low_free_gb": "30"}),
            json!({"on_low": "rm"}),
            json!({"low_free_gb": 30, "path": "/"}),
            json!({"low_free_gb": 30, "ticket": 3}),
        ] {
            assert_eq!(asked_set(&bad), None, "reason: bad_set_read {bad}");
        }
        // the owner: turning auto_clean on, or a change while on; not for warn / no_compile
        let at = |low, on| Limits {
            low_free_gb: low,
            on_low: on,
        };
        assert!(
            needs_owner(at(25, WARN), at(25, AUTO_CLEAN)),
            "reason: auto_clean_without_owner"
        );
        assert!(
            needs_owner(at(25, AUTO_CLEAN), at(40, AUTO_CLEAN)),
            "reason: auto_clean_limit_without_owner"
        );
        assert!(!needs_owner(at(25, WARN), at(40, NO_COMPILE)));
        assert!(!needs_owner(at(25, AUTO_CLEAN), at(25, WARN)));
        // aib-lease's file: the limit for no_compile only, its own 15 GB for warn and auto_clean
        // (9ad07 12-15: a warning or a clean never changes which machine is picked)
        let kb = |l| aib_lease::hosts::parse_limits(&lease_text(l));
        assert_eq!(
            kb(at(40, NO_COMPILE)),
            Some(40 * 1024 * 1024),
            "reason: lease_limit"
        );
        assert_eq!(
            kb(at(40, AUTO_CLEAN)),
            Some(aib_lease::hosts::LOW_DISK_KB),
            "reason: clean_changed_pick"
        );
        assert_eq!(
            kb(at(40, WARN)),
            Some(aib_lease::hosts::LOW_DISK_KB),
            "reason: warn_changed_pick"
        );
        // written and read back
        let h = tempfile::tempdir().unwrap();
        assert_eq!(
            read_limits(h.path()),
            (d, None),
            "reason: missing_not_default"
        );
        let f = settings_file(h.path());
        write_whole(&f, &settings_text(at(60, NO_COMPILE))).unwrap();
        assert_eq!(read_limits(h.path()), (at(60, NO_COMPILE), None));
        std::fs::write(&f, "{").unwrap();
        assert_eq!(
            read_limits(h.path()),
            (d, Some("settings_not_read")),
            "reason: broken_settings_silent"
        );
        assert!(
            !f.starts_with(aib_plugin::plugins_dir(h.path())),
            "reason: settings_in_plugins_folder"
        );
        assert_eq!(
            write_whole(Path::new("rel/settings.json"), "{}"),
            Err("path_not_absolute".into())
        );
    }
}
