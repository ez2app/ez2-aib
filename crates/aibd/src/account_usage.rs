//! The page's AI account usage (Andy 11-27 20:2x: the AI login list shows each account's 5-hour and
//! weekly use as squares, like the terminal's 用量 panel): `POST /api/v1/act {"type":"account_usage"}`.
//!
//! The numbers are what the usage probes already wrote, one file per engine / window / tier, in
//! `<home>/.ez2/usage/*.json` (format `ez2-usage-v1`; `EZ2_USAGE_DIR` names another folder). Home is
//! `AIBD_SEAT_HOME` (a preview runs with a scratch `HOME` and gets the real one there), else `HOME`,
//! else `USERPROFILE` (Windows). aibd runs no probe here and asks no provider: read only.
//!
//! What the page gets is rebuilt from known fields with checked values ([`record`]); a file that is
//! not the format, too big, or has a value out of range is left out, never passed through. Each
//! answer has `state`: `ok` with `rows` (maybe empty), or `no_folder` (no probe has written here
//! yet, e.g. a Windows machine before the probes run there).

use std::path::{Path, PathBuf};

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

pub const KIND: &str = "account_usage";
/// The probes' file format.
pub const FORMAT: &str = "ez2-usage-v1";
/// One file larger than this is not read (today's are about 400 bytes).
pub const MAX_FILE_BYTES: u64 = 16 * 1024;
/// At most this many files are read.
pub const MAX_FILES: usize = 200;
/// The windows a row may name.
pub const WINDOWS: [&str; 2] = ["5h", "7d"];
/// Engines in the order the page lists them; others follow by name.
pub const ORDER: [&str; 6] = ["claude", "codex", "grok", "copilot", "gemini", "agy"];

/// The folder the probes write to, from a variable lookup (tests pass their own).
pub fn usage_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(d) = lookup("EZ2_USAGE_DIR").filter(|d| Path::new(d).is_absolute()) {
        return Some(PathBuf::from(d));
    }
    let home = lookup(crate::platform::session::SEAT_HOME_ENV)
        .filter(|h| Path::new(h).is_absolute())
        .or_else(|| lookup("HOME").filter(|h| !h.is_empty()))
        .or_else(|| lookup("USERPROFILE").filter(|h| !h.is_empty()))?;
    Some(PathBuf::from(home).join(".ez2").join("usage"))
}

fn word(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?;
    (!s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'))
    .then(|| s.to_owned())
}

/// One file's row for the page, or `None` when it is not a usable record.
pub fn record(v: &Value) -> Option<Value> {
    if v.get("schema").and_then(Value::as_str) != Some(FORMAT) {
        return None;
    }
    let engine = word(v.get("engine")?, 16)?;
    let window = word(v.get("window")?, 4).filter(|w| WINDOWS.contains(&w.as_str()))?;
    let tier = word(v.get("tier")?, 24)?;
    let status = word(v.get("status")?, 24)?;
    let used_pct = match v.get("used_pct") {
        Some(Value::Null) | None => None,
        Some(n) => Some(
            n.as_f64()
                .filter(|p| p.is_finite() && (0.0..=100.0).contains(p))?
                .round() as u64,
        ),
    };
    let resets_at = v
        .get("resets_at")
        .and_then(Value::as_i64)
        .filter(|t| (1_600_000_000..=4_000_000_000).contains(t));
    // `2026-11-27T12:19:27Z`: digits, `-`, `:`, `T`, `Z`, `.` only
    let observed_at = v.get("observed_at").and_then(Value::as_str).filter(|s| {
        s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'.'))
    });
    let reason_code = v.get("reason_code").and_then(|r| word(r, 40));
    Some(json!({
        "engine": engine,
        "window": window,
        "tier": tier,
        "status": status,
        "used_pct": used_pct,
        "resets_at": resets_at,
        "observed_at": observed_at,
        "reason_code": reason_code,
    }))
}

fn rank(engine: &str) -> usize {
    ORDER
        .iter()
        .position(|e| *e == engine)
        .unwrap_or(ORDER.len())
}

/// Every usable record in `dir`, in the page's order (engine, then window 5h before 7d, then tier).
pub fn read_dir(dir: &Path) -> Option<Vec<Value>> {
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten().take(MAX_FILES * 2) {
        if rows.len() >= MAX_FILES {
            break;
        }
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        // a plain file only (no link), small
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if !meta.file_type().is_file() || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Some(v) = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        if let Some(r) = record(&v) {
            rows.push(r);
        }
    }
    rows.sort_by(|a, b| {
        let k = |r: &Value| {
            let e = r["engine"].as_str().unwrap_or("").to_owned();
            (
                rank(&e),
                e,
                r["window"].as_str().unwrap_or("").to_owned(),
                r["tier"].as_str().unwrap_or("").to_owned(),
            )
        };
        k(a).cmp(&k(b))
    });
    Some(rows)
}

/// The answer for one folder.
pub fn answer(dir: Option<&Path>) -> Value {
    match dir.and_then(read_dir) {
        Some(rows) => json!({ "state": "ok", "rows": rows }),
        None => json!({ "state": "no_folder", "rows": [] }),
    }
}

/// `{"type":"account_usage"}`: read only; nothing of the caller's is used.
pub async fn page_act() -> Response {
    let got = tokio::task::spawn_blocking(|| {
        let dir = usage_dir(|k| std::env::var(k).ok());
        answer(dir.as_deref())
    })
    .await
    .unwrap_or_else(|_| json!({ "state": "no_folder", "rows": [] }));
    Json(got).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_file(engine: &str, window: &str, tier: &str, pct: Value) -> Value {
        json!({"schema": FORMAT, "engine": engine, "window": window, "tier": tier, "status": "ok",
               "used_pct": pct, "resets_at": 1795785823, "observed_at": "2026-11-27T12:19:27Z",
               "reason_code": null, "evidence": "Gemini Models rem=0.0000", "source": "agy:print:/usage"})
    }

    /// AU1: only the known fields go to the page; the probe's evidence / source text never does.
    #[test]
    fn a_record_keeps_only_checked_fields() {
        let r = record(&ok_file("agy", "5h", "shared", json!(100))).unwrap();
        assert_eq!(r["engine"], "agy");
        assert_eq!(r["used_pct"], 100);
        assert_eq!(r["resets_at"], 1795785823);
        let s = r.to_string();
        assert!(
            !s.contains("evidence") && !s.contains("rem=") && !s.contains("source"),
            "{s}"
        );
    }

    /// AU2: a value out of range or of the wrong shape leaves the file out.
    #[test]
    fn a_bad_record_is_left_out() {
        assert!(record(&ok_file("claude", "5h", "shared", json!(101))).is_none());
        assert!(record(&ok_file("claude", "1d", "shared", json!(5))).is_none());
        assert!(record(&ok_file("Claude<x>", "5h", "shared", json!(5))).is_none());
        let mut v = ok_file("claude", "5h", "shared", json!(5));
        v["schema"] = json!("other");
        assert!(record(&v).is_none());
        // no reading is a row without a percent, not a zero
        let r = record(&ok_file("codex", "7d", "shared", Value::Null)).unwrap();
        assert!(r["used_pct"].is_null());
    }

    /// AU3: the folder is the seats' home (a preview's real one) before HOME, then USERPROFILE.
    #[test]
    fn the_folder_follows_the_seat_home() {
        fn env(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<String> {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        }
        let seat = crate::platform::session::SEAT_HOME_ENV;
        let real = if cfg!(windows) { r"C:\Users\r" } else { "/r" }.to_owned();
        assert_eq!(
            usage_dir(env(vec![(seat, real.clone()), ("HOME", "/scratch".into())])),
            Some(PathBuf::from(&real).join(".ez2").join("usage"))
        );
        assert_eq!(
            usage_dir(env(vec![("USERPROFILE", "C:/Users/u".into())])),
            Some(PathBuf::from("C:/Users/u").join(".ez2").join("usage"))
        );
        assert_eq!(usage_dir(env(vec![])), None);
    }

    /// AU4: rows come in the page's order and a missing folder says so.
    #[test]
    fn rows_are_ordered_and_a_missing_folder_says_so() {
        let d = tempfile::tempdir().unwrap();
        for (n, e, w) in [
            ("a", "agy", "7d"),
            ("b", "claude", "7d"),
            ("c", "claude", "5h"),
        ] {
            std::fs::write(
                d.path().join(format!("{n}.json")),
                ok_file(e, w, "shared", json!(3)).to_string(),
            )
            .unwrap();
        }
        std::fs::write(d.path().join("x.json"), "not json").unwrap();
        let a = answer(Some(d.path()));
        let got: Vec<String> = a["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                format!(
                    "{}-{}",
                    r["engine"].as_str().unwrap(),
                    r["window"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(got, ["claude-5h", "claude-7d", "agy-7d"]);
        assert_eq!(answer(Some(&d.path().join("none")))["state"], "no_folder");
    }
}
