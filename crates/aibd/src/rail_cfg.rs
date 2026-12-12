//! The glass sidebar's settings: when the page shrinks to the ball, where the sidebar sits, what
//! is pinned. The page (`rail.js`) only draws; what a setting may be is decided here.
//!
//! `POST /api/v1/act`, from the built-in page only (a seat's token and a user folder page are
//! refused; a pairing carried over an update may, it is only how the screen looks):
//! - `{"type":"rail_status"}`: the settings now and the choices for each.
//! - `{"type":"rail_set", …}`: one or more of the settings, the rest stay. Written to
//!   `<data>/rail.json`, kept over a restart. A value not among the choices changes nothing.
//!
//! A missing, unreadable or foreign file is the default, and a field that is no longer a choice
//! is that field's default.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

pub const SET: &str = "rail_set";
pub const STATUS: &str = "rail_status";
pub const FILE: &str = "rail.json";
pub const SCHEMA: &str = "aib-rail/v1";
/// Minutes with nobody at the page before it shrinks; 0 = never.
pub const IDLE: [u64; 5] = [0, 1, 3, 5, 10];
/// Minutes between the page's own timed reads while shrunk; 0 = as usual.
pub const SLOW: [u64; 3] = [0, 1, 5];
pub const DOCK: [&str; 4] = ["left", "right", "top", "bottom"];
/// What the sidebar lists, and so what can be pinned.
pub const ITEMS: [&str; 5] = ["decide", "seats", "shared", "inbox", "hosts"];
/// One read-change-write at a time (two windows of the page).
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rail {
    pub idle: u64,
    pub slow: u64,
    pub dock: &'static str,
    /// The sidebar is wide (names shown), not only marks.
    pub open: bool,
    /// The seats are listed under their row.
    pub kids: bool,
    pub pins: Vec<&'static str>,
    /// Where the ball was put, in thousandths of the window; `None` = by the sidebar's place.
    pub orb: Option<[u64; 2]>,
}

impl Default for Rail {
    fn default() -> Self {
        Rail {
            idle: 3,
            slow: 0,
            dock: "left",
            open: true,
            kids: true,
            pins: vec!["decide"],
            orb: None,
        }
    }
}

fn among(list: &[&'static str], v: &Value) -> Option<&'static str> {
    let w = v.as_str()?;
    list.iter().copied().find(|x| *x == w)
}

impl Rail {
    /// Take one field; `None` when the name or the value is not a choice (nothing is changed).
    fn take(&mut self, key: &str, v: &Value) -> Option<()> {
        match key {
            "idle" => self.idle = v.as_u64().filter(|n| IDLE.contains(n))?,
            "slow" => self.slow = v.as_u64().filter(|n| SLOW.contains(n))?,
            "dock" => self.dock = among(&DOCK, v)?,
            "open" => self.open = v.as_bool()?,
            "kids" => self.kids = v.as_bool()?,
            "pins" => {
                let mut out: Vec<&'static str> = Vec::new();
                for p in v.as_array()?.iter().take(ITEMS.len() + 1) {
                    let p = among(&ITEMS, p)?;
                    if out.contains(&p) {
                        return None;
                    }
                    out.push(p);
                }
                self.pins = out;
            }
            "orb" if v.is_null() => self.orb = None,
            "orb" => {
                let a = v.as_array().filter(|a| a.len() == 2)?;
                let at = |i: usize| a.get(i)?.as_u64().filter(|n| *n <= 1000);
                self.orb = Some([at(0)?, at(1)?]);
            }
            _ => return None,
        }
        Some(())
    }

    fn fields(&self) -> Value {
        json!({"idle": self.idle, "slow": self.slow, "dock": self.dock, "open": self.open,
            "kids": self.kids, "pins": self.pins, "orb": self.orb})
    }

    /// What the page gets: the settings and the choices.
    pub fn status(&self) -> Value {
        let mut v = self.fields();
        v["choices"] = json!({"idle": IDLE, "slow": SLOW, "dock": DOCK, "pins": ITEMS});
        v
    }
}

/// The settings in `data`; each field alone falls back to its default.
pub fn read(data: &Path) -> Rail {
    let file = data.join(FILE);
    let mut r = Rail::default();
    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 4096);
    let v = ok
        .then(|| std::fs::read(&file).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["schema"] == SCHEMA);
    if let Some(o) = v.as_ref().and_then(Value::as_object) {
        for (k, x) in o {
            let _ = r.take(k, x);
        }
    }
    r
}

pub fn write(data: &Path, r: &Rail) -> Result<(), &'static str> {
    let file = data.join(FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("rail_store");
    }
    let mut v = r.fields();
    v["schema"] = json!(SCHEMA);
    let body = serde_json::to_vec(&v).map_err(|_| "rail_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "rail_store")
}

/// The fields of a set body, at least one; `type` is left out.
fn wanted(body: &Value) -> Option<Map<String, Value>> {
    let mut o = body.as_object()?.clone();
    o.remove("type");
    (!o.is_empty()).then_some(o)
}

/// Change the settings in `data` by a set body: all of its fields or none.
pub fn change(data: &Path, body: &Value) -> Result<Rail, &'static str> {
    let o = wanted(body).ok_or("rail_body")?;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = read(data);
    for (k, v) in &o {
        r.take(k, v).ok_or("rail_body")?;
    }
    write(data, &r)?;
    Ok(r)
}

pub fn is_act(body: &Value) -> bool {
    matches!(body.get("type").and_then(Value::as_str), Some(SET | STATUS))
}

fn refuse(status: StatusCode, code: &str, reason: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": reason, "message": message,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// `rail_status` / `rail_set`, for the built-in page.
pub async fn act(body: Value) -> Response {
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "forbidden",
            "rail_off",
            "aibd has no data folder for the sidebar's settings here",
        );
    };
    let done = tokio::task::spawn_blocking(move || {
        if body.get("type").and_then(Value::as_str) == Some(STATUS) {
            return Ok(read(&data));
        }
        change(&data, &body)
    })
    .await;
    match done {
        Ok(Ok(r)) => Json(r.status()).into_response(),
        Ok(Err("rail_body")) => refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "rail_body",
            "body must be {type, idle | slow | dock | open | kids | pins | orb}, each one of its choices",
        ),
        _ => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "rail_store",
            "the sidebar's settings could not be written",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_choices_are_taken() {
        let d = tempfile::tempdir().unwrap();
        let set = |b: Value| change(d.path(), &b);
        let r = set(json!({"type": SET, "idle": 10, "dock": "top"})).unwrap();
        assert_eq!((r.idle, r.dock, r.slow), (10, "top", 0));
        for b in [
            json!({"type": SET}),
            json!({"type": SET, "idle": 2}),
            json!({"type": SET, "idle": -1}),
            json!({"type": SET, "idle": "3"}),
            json!({"type": SET, "slow": 3}),
            json!({"type": SET, "dock": "float"}),
            json!({"type": SET, "open": 1}),
            json!({"type": SET, "pins": ["decide", "decide"]}),
            json!({"type": SET, "pins": ["nope"]}),
            json!({"type": SET, "orb": [1, 1001]}),
            json!({"type": SET, "orb": [1]}),
            json!({"type": SET, "schema": "x"}),
            // one good field, one bad: neither
            json!({"type": SET, "idle": 1, "dock": "float"}),
        ] {
            assert_eq!(set(b.clone()), Err("rail_body"), "reason: odd_taken {b}");
        }
        assert_eq!(read(d.path()), r, "reason: refused_set_written");
    }

    #[test]
    fn kept_over_a_restart_and_the_rest_stays() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Rail::default());
        change(d.path(), &json!({"type": SET, "orb": [20, 500]})).unwrap();
        change(d.path(), &json!({"type": SET, "pins": ["hosts", "seats"]})).unwrap();
        let r = read(d.path());
        assert_eq!(r.orb, Some([20, 500]), "reason: other_field_lost");
        assert_eq!(r.pins, ["hosts", "seats"]);
        change(d.path(), &json!({"type": SET, "orb": null, "pins": []})).unwrap();
        assert_eq!(read(d.path()).orb, None);
        assert!(read(d.path()).pins.is_empty());
    }

    /// A field that is no choice is that field's default, the others are kept; a foreign, broken
    /// or too large file is the default.
    #[test]
    fn an_odd_file_is_the_default() {
        let d = tempfile::tempdir().unwrap();
        let put = |s: &str| std::fs::write(d.path().join(FILE), s).unwrap();
        put(r#"{"schema":"aib-rail/v1","idle":7,"dock":"right"}"#);
        let r = read(d.path());
        assert_eq!((r.idle, r.dock), (3, "right"), "reason: odd_field");
        put(r#"{"schema":"x","dock":"right"}"#);
        assert_eq!(read(d.path()), Rail::default(), "reason: foreign_taken");
        put("not json");
        assert_eq!(read(d.path()), Rail::default());
        put(&format!(
            r#"{{"schema":"aib-rail/v1","dock":"right","x":"{}"}}"#,
            "a".repeat(5000)
        ));
        assert_eq!(read(d.path()), Rail::default(), "reason: large_read");
    }

    #[test]
    fn the_page_gets_the_choices() {
        let v = Rail::default().status();
        assert_eq!(v["idle"], 3);
        assert_eq!(v["orb"], Value::Null);
        assert_eq!(v["choices"]["idle"], json!([0, 1, 3, 5, 10]));
        assert_eq!(v["choices"]["slow"], json!([0, 1, 5]));
    }
}
