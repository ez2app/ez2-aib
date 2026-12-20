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
//!
//! 丙 (5b560 12-09; contract with aeb5c / 9ad07 REVIEW-pr981): the limits a seat's own stream said
//! ([`crate::usage::quota_of`]) are kept too, in aibd's own store `<data>/`[`STORE_NAME`], on
//! every such line ([`seen`]) and on `{"type":"account_usage_refresh","provider":…}`
//! ([`refresh_act`]), which only reads that brand's newest line again (no CLI is run, no provider
//! asked), at most once a [`REFRESH_SECS`] a provider. The answer merges the store with the probe
//! files, the newer `observed_at` winning per engine and window ([`merged`]); every row says
//! `fetched_at` (when aibd kept it: the store's write, or the probe file's time) and
//! `observed_at` (when it was seen).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::http::{header, StatusCode};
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
/// 丙: read a provider's newest stream line again and keep it.
pub const REFRESH: &str = "account_usage_refresh";
/// The page's provider keys and the engine each is kept under (gemini's seats are agy's).
pub const PROVIDERS: [(&str, &str); 5] = [
    ("claude", "claude"),
    ("codex", "codex"),
    ("gemini", "agy"),
    ("copilot", "copilot"),
    ("grok", "grok"),
];
/// A provider is refreshed at most once in this many seconds.
pub const REFRESH_SECS: u64 = 60;
/// aibd's own store of the stream's limits, in its data folder.
pub const STORE_NAME: &str = "account-usage-seen.json";
/// The store's format.
pub const STORE_FORMAT: &str = "aibd-account-usage-v1";
/// A store larger than this is not read (rows are about 250 bytes each).
pub const MAX_STORE_BYTES: u64 = 64 * 1024;
/// The window a probe calls the stream's tier (one account a brand, [`crate::usage::Quotas`]).
pub const STREAM_TIER: &str = "shared";

/// The seats' home folder, from a variable lookup (`AIBD_SEAT_HOME`, then `HOME`, then `USERPROFILE`).
pub fn home_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    lookup(crate::platform::session::SEAT_HOME_ENV)
        .filter(|h| Path::new(h).is_absolute())
        .or_else(|| lookup("HOME").filter(|h| !h.is_empty()))
        .or_else(|| lookup("USERPROFILE").filter(|h| !h.is_empty()))
        .map(PathBuf::from)
}

/// The folder the probes write to, from a variable lookup (tests pass their own).
pub fn usage_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(d) = lookup("EZ2_USAGE_DIR").filter(|d| Path::new(d).is_absolute()) {
        return Some(PathBuf::from(d));
    }
    Some(home_dir(lookup)?.join(".ez2").join("usage"))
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
    let observed_at = v.get("observed_at").and_then(stamp);
    let reason_code = v.get("reason_code").and_then(|r| word(r, 40));
    // 9ad07 12-15 A: a stream row of one account (an id aibd gives); a probe file names none
    let account = match v.get("account") {
        None | Some(Value::Null) => None,
        Some(a) => Some(
            a.as_str()
                .filter(|a| crate::account_relay::any_id_ok(a))?
                .to_owned(),
        ),
    };
    let mut r = json!({
        "engine": engine,
        "window": window,
        "tier": tier,
        "status": status,
        "used_pct": used_pct,
        "resets_at": resets_at,
        "observed_at": observed_at,
        "reason_code": reason_code,
    });
    if let Some(a) = account {
        r["account"] = json!(a);
    }
    Some(r)
}

/// A time as text: `2026-11-27T12:19:27Z`, digits, `-`, `:`, `T`, `Z`, `.` only.
fn stamp(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'.'))
    })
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
        if let Some(mut r) = record(&v) {
            // the probe's write is when it was kept
            r["fetched_at"] = json!(file_time(&meta));
            rows.push(r);
        }
    }
    sort_rows(&mut rows);
    Some(rows)
}

fn file_time(meta: &std::fs::Metadata) -> Option<String> {
    let t = meta.modified().ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(crate::install::rfc3339(secs))
}

/// The page's order: engine, then window 5h before 7d, then tier.
fn sort_rows(rows: &mut [Value]) {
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
}

fn observed(r: &Value) -> &str {
    r["observed_at"].as_str().unwrap_or("")
}

fn same_key(a: &Value, b: &Value) -> bool {
    a["engine"] == b["engine"] && a["window"] == b["window"] && a.get("account") == b.get("account")
}

/// The probe files' rows and the store's, per engine and window the newer `observed_at` only
/// (a tie keeps the probe's); in the page's order.
pub fn merged(files: Vec<Value>, store: Vec<Value>) -> Vec<Value> {
    let mut rows = files;
    for s in store {
        let probe_newer = rows
            .iter()
            .any(|f| same_key(f, &s) && observed(f) >= observed(&s));
        if probe_newer {
            continue;
        }
        rows.retain(|f| !same_key(f, &s));
        rows.push(s);
    }
    sort_rows(&mut rows);
    rows
}

/// The answer for one folder and the store's rows: `no_folder` only when both have nothing.
pub fn answer(dir: Option<&Path>, store: Vec<Value>) -> Value {
    match dir.and_then(read_dir) {
        Some(rows) => json!({ "state": "ok", "rows": merged(rows, store) }),
        None if !store.is_empty() => json!({ "state": "ok", "rows": merged(vec![], store) }),
        None => json!({ "state": "no_folder", "rows": [] }),
    }
}

/// A stream window's name as the page's window: claude's `five_hour` / `seven_day`, codex's
/// `primary` / `secondary` by their length; any other is not one of [`WINDOWS`].
fn stream_window(w: &Value) -> Option<&'static str> {
    match w["name"].as_str()? {
        "five_hour" => Some("5h"),
        "seven_day" => Some("7d"),
        "primary" | "secondary" => match w["window_mins"].as_u64()? {
            300 => Some("5h"),
            10_080 => Some("7d"),
            _ => None,
        },
        _ => None,
    }
}

/// One brand's stream limits ([`crate::usage::quota_of`] plus `seen_at`) as the page's rows, each
/// checked by [`record`] as a probe's would be, `fetched_at` given.
pub fn rows_of_quota(engine: &str, q: &Value, fetched_at: &str) -> Vec<Value> {
    let observed_at = q["seen_at"].as_u64().map(crate::install::rfc3339);
    let mut rows: Vec<Value> = Vec::new();
    for w in q["windows"].as_array().into_iter().flatten().take(8) {
        let Some(window) = stream_window(w) else {
            continue;
        };
        let status = w["status"]
            .as_str()
            .or(q["status"].as_str())
            .unwrap_or("ok");
        let v = json!({"schema": FORMAT, "engine": engine, "window": window, "tier": STREAM_TIER,
            "status": status, "used_pct": w["used_pct"], "resets_at": w["resets_at"],
            "observed_at": observed_at, "reason_code": null});
        let Some(mut r) = record(&v) else {
            continue;
        };
        r["fetched_at"] = json!(fetched_at);
        rows.retain(|o| !same_key(o, &r));
        rows.push(r);
    }
    rows
}

/// The store's rows with `new` put in: per engine, window and tier the newer `observed_at` (a tie
/// takes the new one, so its `fetched_at` moves); at most [`MAX_FILES`].
pub fn keep_in(old: &mut Vec<Value>, new: Vec<Value>) {
    for n in new {
        let at = old
            .iter()
            .position(|o| same_key(o, &n) && o["tier"] == n["tier"]);
        match at {
            Some(i) if observed(&n) >= observed(&old[i]) => old[i] = n,
            Some(_) => {}
            None if old.len() < MAX_FILES => old.push(n),
            None => {}
        }
    }
}

/// The store's rows from `p`, each checked as a probe's file would be; nothing when it is not a
/// plain small file of [`STORE_FORMAT`].
pub fn load_store(p: &Path) -> Vec<Value> {
    let plain = std::fs::symlink_metadata(p)
        .is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_STORE_BYTES);
    if !plain {
        return Vec::new();
    }
    let Some(v) = std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["schema"] == STORE_FORMAT)
    else {
        return Vec::new();
    };
    v["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_FILES)
        .filter_map(|row| {
            let mut x = row.clone();
            x["schema"] = json!(FORMAT);
            let mut r = record(&x)?;
            r["fetched_at"] = json!(stamp(&row["fetched_at"]));
            Some(r)
        })
        .collect()
}

/// Writes the store (owner-only, as aibd's other data).
pub fn save_store(p: &Path, rows: &[Value]) -> std::io::Result<()> {
    let body = json!({"schema": STORE_FORMAT, "rows": rows}).to_string();
    crate::platform::write_private_file(p, body.as_bytes())
}

/// A seat's line rewrites the store at most this often when its numbers did not change (afb95
/// REVIEW-usage-refresh N1, 5b560 12-09: seven or eight seats each writing every line).
pub const SAME_WRITE_SECS: u64 = 60;

/// The store in memory: its rows, what the file last got of them ([`numbers_of`]) and when.
#[derive(Default)]
struct Kept {
    rows: Vec<Value>,
    written: Option<(String, Instant)>,
}

/// The store in memory (`None`: not read from its file yet); its lock is held over a write.
static STORE: LazyLock<Mutex<Option<Kept>>> = LazyLock::new(|| Mutex::new(None));

/// The rows as the file would tell them apart, the times left out: two lines with the same
/// numbers are the same to [`should_write`].
pub fn numbers_of(rows: &[Value]) -> String {
    let bare: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut r = r.clone();
            if let Some(o) = r.as_object_mut() {
                o.remove("fetched_at");
                o.remove("observed_at");
            }
            r
        })
        .collect();
    serde_json::to_string(&bare).unwrap_or_default()
}

/// Whether the store is written now: a refresh always; a seat's line when its numbers differ
/// from the file's, or the file's are [`SAME_WRITE_SECS`] old (so the times it keeps lag by a
/// minute at most); never written yet, always.
pub fn should_write(
    written: Option<&(String, Instant)>,
    numbers: &str,
    now: Instant,
    refresh: bool,
) -> bool {
    let Some((was, at)) = written else {
        return true;
    };
    let same = was == numbers;
    let recent = now.saturating_duration_since(*at) < Duration::from_secs(SAME_WRITE_SECS);
    refresh || !same || !recent
}

fn store_path() -> Option<PathBuf> {
    crate::workspace::data_file(STORE_NAME)
}

/// The store's rows now (nothing before the data folder is set).
pub fn stored() -> Vec<Value> {
    let Some(p) = store_path() else {
        return Vec::new();
    };
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let kept = g.get_or_insert_with(|| Kept {
        rows: load_store(&p),
        written: None,
    });
    kept.rows.clone()
}

/// Puts `rows` in the store (in memory always) and writes it when [`should_write`] says so
/// (`refresh`: a page's refresh, always): the store after, or `None` with no data folder.
fn keep(rows: Vec<Value>, refresh: bool) -> Option<Vec<Value>> {
    let p = store_path()?;
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let kept = g.get_or_insert_with(|| Kept {
        rows: load_store(&p),
        written: None,
    });
    keep_in(&mut kept.rows, rows);
    let numbers = numbers_of(&kept.rows);
    let now = Instant::now();
    if should_write(kept.written.as_ref(), &numbers, now, refresh) {
        match save_store(&p, &kept.rows) {
            Ok(()) => kept.written = Some((numbers, now)),
            Err(e) => {
                tracing::warn!(file = STORE_NAME, error = %e, "account usage store not written")
            }
        }
    }
    Some(kept.rows.clone())
}

/// A seat's stream said a brand's limits ([`crate::usage::apply`]): kept in the store; nothing
/// while 預覽試跑 is on (a dry preview writes no file).
pub fn seen(brand: &str, q: &Value) {
    if crate::dryrun::on() {
        return;
    }
    let rows = rows_of_quota(brand, q, &crate::sessions::now_rfc3339());
    if !rows.is_empty() {
        let _ = keep(rows, false);
    }
}

/// A reading older than this is shown with the time it was taken (9ad07 12-15 A).
pub const STALE_SECS: i64 = 30 * 60;

/// 9ad07 12-15 A: a seat's stream said its account's limits: kept under that account (the one its
/// program started with, [`crate::account_relay::saw_quota`]), so each account shows its own and
/// not the last seat's of its brand. Nothing while 預覽試跑 is on.
pub fn seen_for(engine: &str, account: &str, q: &Value) {
    if crate::dryrun::on() || !crate::account_relay::any_id_ok(account) {
        return;
    }
    let mut rows = rows_of_quota(engine, q, &crate::sessions::now_rfc3339());
    for r in &mut rows {
        r["account"] = json!(account);
    }
    if !rows.is_empty() {
        let _ = keep(rows, false);
    }
}

/// The kept rows of each account as its windows for the account list: `{name, used_pct,
/// resets_at, status, observed_at, fetched_at, stale}`, `stale` when it was seen more than
/// [`STALE_SECS`] before `now` (or when is not known).
pub fn by_account(rows: &[Value], now: i64) -> BTreeMap<String, Value> {
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for r in rows {
        let Some(a) = r.get("account").and_then(Value::as_str) else {
            continue;
        };
        let name = match r["window"].as_str() {
            Some("5h") => "five_hour",
            Some("7d") => "seven_day",
            _ => continue,
        };
        let seen = r["observed_at"].as_str().and_then(crate::revive::unix_of);
        let stale = seen.is_none_or(|t| now - t > STALE_SECS);
        out.entry(a.to_owned()).or_default().push(json!({
            "name": name, "used_pct": r["used_pct"], "resets_at": r["resets_at"],
            "status": r["status"], "observed_at": r["observed_at"],
            "fetched_at": r["fetched_at"], "stale": stale,
        }));
    }
    out.into_iter().map(|(k, v)| (k, Value::Array(v))).collect()
}

/// The engine a page's provider key is kept under.
pub fn engine_of(provider: &str) -> Option<&'static str> {
    PROVIDERS
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, e)| *e)
}

/// When each engine was last refreshed.
#[derive(Default)]
pub struct Pace(Mutex<BTreeMap<&'static str, Instant>>);

impl Pace {
    /// `Ok` and the time taken, or the whole seconds still to wait (at least 1).
    pub fn take(&self, engine: &'static str, now: Instant) -> Result<(), u64> {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = g.get(engine) {
            let gone = now.saturating_duration_since(*at);
            let wait = Duration::from_secs(REFRESH_SECS).saturating_sub(gone);
            if !wait.is_zero() {
                let ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
                return Err(ms.div_ceil(1000).max(1));
            }
        }
        g.insert(engine, now);
        Ok(())
    }
}

static PACE: LazyLock<Pace> = LazyLock::new(Pace::default);

/// The rows a refresh reads again: the brand's newest stream line, only while the seat that said
/// it still runs (`live`); nothing otherwise (no seat open, or none said it).
pub fn fresh_rows(
    engine: &str,
    latest: Option<(Value, Option<String>)>,
    live: &[String],
    fetched_at: &str,
) -> Vec<Value> {
    let Some((q, Some(seat))) = latest else {
        return Vec::new();
    };
    if !live.contains(&seat) {
        return Vec::new();
    }
    rows_of_quota(engine, &q, fetched_at)
}

/// A refresh's answer: [`answer`] with the store after `fresh` went in, and `provider`,
/// `source`, `fetched_at`; `state` `ok` only when the stream gave a row now, else
/// `no_open_seat` (`source` `none`, `fetched_at` null) with the rows kept before.
pub fn refresh_answer(
    provider: &str,
    dir: Option<&Path>,
    fresh: &[Value],
    store: Vec<Value>,
    now: &str,
) -> Value {
    let mut a = answer(dir, store);
    a["provider"] = json!(provider);
    if fresh.is_empty() {
        a["state"] = json!("no_open_seat");
        a["source"] = json!("none");
        a["fetched_at"] = Value::Null;
    } else {
        a["state"] = json!("ok");
        a["source"] = json!("seat_stream");
        a["fetched_at"] = json!(now);
    }
    a
}

/// `{"type":"account_usage_refresh","provider":…}`: the provider's newest stream line read again
/// and kept; runs no CLI and asks no provider. 429 `usage_refresh_rate` with `retry_after` within
/// [`REFRESH_SECS`] of the last one for the same provider.
pub async fn refresh_act(st: crate::api::AppState, body: Value) -> Response {
    let provider = body["provider"].as_str().unwrap_or("").to_owned();
    let Some(engine) = engine_of(&provider) else {
        return crate::seat_input::refuse_code(
            StatusCode::BAD_REQUEST,
            "usage_provider_unknown",
            "provider is one of claude, codex, gemini, copilot, grok",
        );
    };
    if let Err(wait) = PACE.take(engine, Instant::now()) {
        let body = json!({"code": "usage_refresh_rate", "message": "refreshed a moment ago",
            "retry_after": wait, "request_id": crate::guard::request_id()});
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.to_string())],
            Json(body),
        )
            .into_response();
    }
    let live = st.sessions.live_seats();
    let latest = crate::usage::quotas().latest(engine);
    let agy_probe = if engine == "agy" && !crate::dryrun::on() {
        crate::provider_login::program_of(&st, "agy").map(|p| (p, st.policy().env.clone()))
    } else {
        None
    };
    let got = tokio::task::spawn_blocking(move || {
        let now = crate::sessions::now_rfc3339();
        let mut fresh = fresh_rows(engine, latest, &live, &now);
        if fresh.is_empty() {
            if let Some((ref prog, ref pass)) = agy_probe {
                fresh = probe_agy_usage(prog, pass, &now);
            }
        }
        if let Some((ref prog, ref pass)) = agy_probe {
            probe_agy_secondary_accounts(prog, pass, &now);
        }
        let store = if fresh.is_empty() {
            stored()
        } else {
            keep(fresh.clone(), true).unwrap_or_else(|| fresh.clone())
        };
        let dir = usage_dir(|k| std::env::var(k).ok());
        refresh_answer(&provider, dir.as_deref(), &fresh, store, &now)
    })
    .await
    .unwrap_or_else(|_| json!({ "state": "no_folder", "rows": [] }));
    Json(got).into_response()
}

/// Parse `agy usage` stdout into `account_usage` rows (`5h`/`7d` for `shared` and `claude_gpt`).
pub fn parse_agy_usage(out: &[u8], now: &str) -> Vec<Value> {
    let text = String::from_utf8_lossy(out);
    let mut rows = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let tier = if trimmed.starts_with("Gemini Models") {
            "shared"
        } else if trimmed.starts_with("Claude and GPT models") {
            "claude_gpt"
        } else {
            continue;
        };
        let window = if trimmed.contains("Five Hour Limit Remaining") {
            "5h"
        } else if trimmed.contains("Weekly Limit Remaining") {
            "7d"
        } else {
            continue;
        };
        let Some((_, after)) = trimmed.split_once("Remaining") else {
            continue;
        };
        let Some(rem) = after
            .split_whitespace()
            .next()
            .and_then(|t| t.strip_suffix('%'))
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|n| *n <= 100)
        else {
            continue;
        };
        rows.push(json!({
            "engine": "agy",
            "window": window,
            "tier": tier,
            "status": "ok",
            "used_pct": 100 - rem,
            "resets_at": Value::Null,
            "observed_at": now,
            "fetched_at": now,
        }));
    }
    rows
}

fn probe_agy_usage_with_home(
    prog: &Path,
    pass: &[String],
    now: &str,
    home_override: Option<&Path>,
) -> Vec<Value> {
    let mut env = crate::provider_login::env_of(pass);
    if let Some(h) = home_override {
        env.retain(|(k, _)| k != crate::account_relay::AGY_HOME_ENV);
        env.push((
            std::ffi::OsString::from(crate::account_relay::AGY_HOME_ENV),
            h.as_os_str().to_os_string(),
        ));
    }
    let cmd =
        crate::provider_login::command(&crate::agy_pin::program_for_seat(prog), &["usage"], &env);
    let (code, out) = crate::gh_view::run_timed(cmd, &crate::timers::AGY_MODELS_WAIT, None);
    if code == Some(0) {
        parse_agy_usage(&out, now)
    } else {
        Vec::new()
    }
}

fn probe_agy_usage(prog: &Path, pass: &[String], now: &str) -> Vec<Value> {
    probe_agy_usage_with_home(prog, pass, now, None)
}

fn probe_agy_secondary_accounts(prog: &Path, pass: &[String], now: &str) {
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    let book = crate::account_relay::read_book(&home);
    for a in book.accounts.iter().filter(|a| a.family == "agy") {
        let Some(dir) = crate::account_relay::folder_of(&home, &a.id) else {
            continue;
        };
        if !dir.is_dir() {
            continue;
        }
        let rows = probe_agy_usage_with_home(prog, pass, now, Some(&dir));
        if !rows.is_empty() {
            crate::account_relay::record_seen_usage(&a.id, rows);
        }
    }
}

/// Periodically refresh Antigravity quota in the background (at most once every 15 minutes).
pub fn maybe_probe_agy(st: &crate::api::AppState) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if crate::dryrun::on() {
        return;
    }
    let Some(prog) = crate::provider_login::program_of(st, "agy") else {
        return;
    };
    {
        let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if g.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(900)) {
            return;
        }
        *g = Some(now);
    }
    let pass = st.policy().env.clone();
    tokio::task::spawn_blocking(move || {
        let now = crate::sessions::now_rfc3339();
        let rows = probe_agy_usage(&prog, &pass, &now);
        if !rows.is_empty() {
            let _ = keep(rows, true);
        }
        probe_agy_secondary_accounts(&prog, &pass, &now);
    });
}

fn safe_profile_text(s: &str, max: usize) -> Option<String> {
    let t = s.trim();
    if t.is_empty() || t.len() > max || t.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(t.to_owned())
}

fn iso_day(s: &str) -> Option<String> {
    let b = s.trim().as_bytes();
    if b.len() < 10 {
        return None;
    }
    let d = &b[..10];
    if d[4] == b'-'
        && d[7] == b'-'
        && d[0..4].iter().all(u8::is_ascii_digit)
        && d[5..7].iter().all(u8::is_ascii_digit)
        && d[8..10].iter().all(u8::is_ascii_digit)
    {
        std::str::from_utf8(d).ok().map(str::to_owned)
    } else {
        None
    }
}

fn read_text_capped(path: &Path, max_bytes: u64) -> Option<String> {
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.len() > max_bytes {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn decode_jwt_payload(tok: &str) -> Option<Value> {
    use base64::Engine as _;
    let payload = tok.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn cap_word(s: &str) -> String {
    let mut chars = s.trim().chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn make_profile(
    account: Option<String>,
    plan: Option<String>,
    subscribed_at: Option<String>,
    renews_at: Option<String>,
    history: Vec<(&'static str, String)>,
) -> Option<Value> {
    if account.is_none()
        && plan.is_none()
        && subscribed_at.is_none()
        && renews_at.is_none()
        && history.is_empty()
    {
        return None;
    }
    let mut obj = serde_json::Map::new();
    if let Some(a) = account {
        obj.insert("account".into(), json!(a));
    }
    if let Some(p) = plan {
        obj.insert("plan".into(), json!(p));
    }
    if let Some(d) = subscribed_at {
        obj.insert("subscribed_at".into(), json!(d));
    }
    if let Some(r) = renews_at {
        obj.insert("renews_at".into(), json!(r));
    }
    if !history.is_empty() {
        let rows: Vec<Value> = history
            .into_iter()
            .map(|(k, v)| json!({"k": k, "v": v}))
            .collect();
        obj.insert("history".into(), Value::Array(rows));
    }
    Some(Value::Object(obj))
}

fn read_claude_profile(path: &Path) -> Option<Value> {
    let v = read_text_capped(path, 2 * 1024 * 1024)
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())?;
    let oa = v.get("oauthAccount")?;
    let account = oa
        .get("emailAddress")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 120));
    let plan = oa
        .get("planDisplayName")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 48));
    let paid_at = oa
        .get("subscriptionCreatedAt")
        .and_then(Value::as_str)
        .and_then(iso_day);
    let mut hist = Vec::new();
    if let Some(p) = &plan {
        hist.push(("購買方案", p.clone()));
    }
    if let Some(t) = oa
        .get("organizationRateLimitTier")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 64))
    {
        hist.push(("額度等級", t));
    }
    if let Some(b) = oa
        .get("billingType")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 48))
    {
        let label = match b.as_str() {
            "stripe_subscription" => "Stripe 定期訂閱".to_owned(),
            _ => b,
        };
        hist.push(("計費方式", label));
    }
    if let Some(ex) = oa.get("hasExtraUsageEnabled").and_then(Value::as_bool) {
        hist.push(("超額加購", if ex { "已開啟" } else { "未開啟" }.to_owned()));
    }
    if let Some(d) = &paid_at {
        hist.push(("訂閱開通", d.clone()));
    }
    if let Some(d) = oa
        .get("accountCreatedAt")
        .and_then(Value::as_str)
        .and_then(iso_day)
    {
        hist.push(("帳號建立", d));
    }
    // 9ad07 12-15 B: claude's own file has no renewal date; said so, never guessed
    let mut p = make_profile(account, plan, paid_at, None, hist)?;
    p["renews_said"] = json!(RENEWS_UNKNOWN);
    Some(p)
}

/// What a claude account's renewal shows: its file says none (9ad07 12-15 B: 「查不到」, the
/// subscription's first day beside it, nothing worked out).
pub const RENEWS_UNKNOWN: &str = "查不到";

fn read_codex_profile(path: &Path) -> Option<Value> {
    let v =
        read_text_capped(path, 256 * 1024).and_then(|t| serde_json::from_str::<Value>(&t).ok())?;
    let claims = v
        .get("tokens")
        .and_then(|t| t.get("id_token"))
        .and_then(Value::as_str)
        .and_then(decode_jwt_payload)?;
    let account = claims
        .get("email")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 120));
    let auth = claims.get("https://api.openai.com/auth");
    let plan = auth
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 48))
        .map(|s| cap_word(&s));
    let paid_at = auth
        .and_then(|a| a.get("chatgpt_subscription_active_start"))
        .and_then(Value::as_str)
        .and_then(iso_day);
    let renews_at = auth
        .and_then(|a| a.get("chatgpt_subscription_active_until"))
        .and_then(Value::as_str)
        .and_then(iso_day);
    let mut hist = Vec::new();
    if let Some(p) = &plan {
        hist.push(("購買方案", p.clone()));
    }
    if let Some(d) = &paid_at {
        hist.push(("訂閱起日", d.clone()));
    }
    if let Some(d) = &renews_at {
        hist.push(("本期到期", d.clone()));
    }
    if let Some(d) = auth
        .and_then(|a| a.get("chatgpt_subscription_last_checked"))
        .and_then(Value::as_str)
        .and_then(iso_day)
    {
        hist.push(("最後核對", d));
    }
    make_profile(account, plan, paid_at, renews_at, hist)
}

fn read_agy_profile(home: &Path) -> Option<Value> {
    let mut auth_method = None;
    let agy_email = read_text_capped(
        &home
            .join(".gemini")
            .join("antigravity-cli")
            .join("antigravity-oauth-token"),
        64 * 1024,
    )
    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    .and_then(|v| {
        auth_method = v
            .get("auth_method")
            .and_then(Value::as_str)
            .and_then(|s| safe_profile_text(s, 32));
        v.get("id_token_email")
            .and_then(Value::as_str)
            .and_then(|s| safe_profile_text(s, 120))
    })
    .or_else(|| {
        read_text_capped(
            &home.join(".gemini").join("google_accounts.json"),
            64 * 1024,
        )
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.get("active")
                .and_then(Value::as_str)
                .and_then(|s| safe_profile_text(s, 120))
        })
    });
    let mut hist = Vec::new();
    if let Some(m) = auth_method {
        hist.push(("授權類型", cap_word(&m)));
    }
    make_profile(agy_email, None, None, None, hist)
}

fn read_copilot_config_user(path: &Path) -> Option<String> {
    let txt = read_text_capped(path, 64 * 1024)?;
    let stripped: String = txt
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let v: Value = serde_json::from_str(&stripped).ok()?;
    v.get("last_logged_in_user")
        .and_then(|u| u.get("login").or(Some(u)))
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 80))
}

fn read_grok_profile(path: &Path) -> Option<Value> {
    let v =
        read_text_capped(path, 256 * 1024).and_then(|t| serde_json::from_str::<Value>(&t).ok())?;
    let (_, entry) = v.as_object().and_then(|m| m.iter().next())?;
    let account = entry
        .get("email")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 120));
    let team = entry
        .get("coding_data_team")
        .and_then(Value::as_str)
        .and_then(|s| safe_profile_text(s, 32))
        .map(|s| cap_word(&s));
    let tier = entry
        .get("key")
        .and_then(Value::as_str)
        .and_then(decode_jwt_payload)
        .and_then(|c| c.get("tier").and_then(Value::as_u64));
    let plan = match (team, tier) {
        (Some(t), Some(n)) => Some(format!("{t} · Tier {n}")),
        (Some(t), None) => Some(t),
        (None, Some(n)) => Some(format!("Tier {n}")),
        (None, None) => None,
    };
    let mut hist = Vec::new();
    if let Some(p) = &plan {
        hist.push(("方案等級", p.clone()));
    }
    if let Some(d) = entry
        .get("create_time")
        .and_then(Value::as_str)
        .and_then(iso_day)
    {
        hist.push(("最近登入", d));
    }
    make_profile(account, plan, None, None, hist)
}

/// Read-only extraction of non-secret account metadata (`account`, `plan`, `paid_at`, `renews_at`)
/// from each CLI's local login config under `home` and any secondary relay account folders.
/// Never reads or returns tokens or secrets.
pub fn read_profiles(home: &Path) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();

    if let Some(p) = read_claude_profile(&home.join(".claude.json")) {
        out.insert("claude".into(), p);
    }
    if let Some(p) = read_codex_profile(&home.join(".codex").join("auth.json")) {
        out.insert("codex".into(), p);
    }
    if let Some(p) = read_agy_profile(home) {
        out.insert("gemini".into(), p);
    }
    let gh_user = read_text_capped(
        &home.join(".config").join("gh").join("hosts.yml"),
        64 * 1024,
    )
    .and_then(|txt| {
        txt.lines().find_map(|line| {
            let t = line.trim();
            t.strip_prefix("user:")
                .map(str::trim)
                .and_then(|s| safe_profile_text(s.trim_matches('"').trim_matches('\''), 80))
        })
    })
    .or_else(|| read_copilot_config_user(&home.join(".copilot").join("config.json")));
    if let Some(p) = make_profile(gh_user, None, None, None, Vec::new()) {
        out.insert("copilot".into(), p);
    }
    if let Some(p) = read_grok_profile(&home.join(".grok").join("auth.json")) {
        out.insert("grok".into(), p);
    }

    let aib_home = home.join(".ez2-aib");
    let book = crate::account_relay::read_book(&aib_home);
    for a in &book.accounts {
        let Some(dir) = crate::account_relay::folder_of(&aib_home, &a.id) else {
            continue;
        };
        let prof = match a.family.as_str() {
            "claude" => read_claude_profile(&dir.join(".claude.json")),
            "codex" => read_codex_profile(&dir.join("auth.json")),
            "agy" => read_agy_profile(&dir),
            "grok" => read_grok_profile(&dir.join(".grok").join("auth.json")),
            "copilot" => make_profile(
                read_copilot_config_user(&dir.join("config.json")),
                None,
                None,
                None,
                Vec::new(),
            ),
            _ => None,
        };
        if let Some(p) = prof {
            out.insert(a.id.clone(), p);
        }
    }

    out
}

/// `{"type":"account_usage"}`: read only; nothing of the caller's is used.
pub async fn page_act() -> Response {
    let got = tokio::task::spawn_blocking(|| {
        let dir = usage_dir(|k| std::env::var(k).ok());
        let mut body = answer(dir.as_deref(), stored());
        if let Some(home) = home_dir(|k| std::env::var(k).ok()) {
            let profiles = read_profiles(&home);
            if !profiles.is_empty() {
                body["profiles"] = json!(profiles);
            }
        }
        body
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
        let a = answer(Some(d.path()), vec![]);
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
        assert_eq!(
            answer(Some(&d.path().join("none")), vec![])["state"],
            "no_folder"
        );
    }

    fn claude_q() -> Value {
        json!({"windows": [
            {"name": "five_hour", "used_pct": 41.4, "resets_at": 1795780800u64, "status": "allowed"},
            {"name": "seven_day", "used_pct": 74.0, "resets_at": 1795999999u64},
            {"name": "seven_day_opus", "used_pct": 9.0},
            {"name": "five_hour", "used_pct": 101.0}
        ], "source": "claude_stream", "status": "allowed_warning", "seen_at": 1795700000u64})
    }

    fn row(engine: &str, window: &str, tier: &str, observed: &str, pct: u64) -> Value {
        json!({"engine": engine, "window": window, "tier": tier, "status": "ok", "used_pct": pct,
               "resets_at": null, "observed_at": observed, "reason_code": null,
               "fetched_at": observed})
    }

    /// AU5: a stream's windows become the page's rows: claude's by name, codex's by length,
    /// any other window (or a value out of range) left out; checked as a probe's file.
    #[test]
    fn a_stream_line_becomes_checked_rows() {
        let rows = rows_of_quota("claude", &claude_q(), "2026-12-09T04:00:00Z");
        let got: Vec<(String, u64, String)> = rows
            .iter()
            .map(|r| {
                (
                    r["window"].as_str().unwrap().to_owned(),
                    r["used_pct"].as_u64().unwrap(),
                    r["status"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("5h".to_owned(), 41, "allowed".to_owned()),
                ("7d".to_owned(), 74, "allowed_warning".to_owned())
            ],
            "reason: stream_rows"
        );
        let r = &rows[0];
        assert_eq!(r["engine"], "claude");
        assert_eq!(r["tier"], STREAM_TIER);
        assert_eq!(r["resets_at"], 1795780800u64);
        assert_eq!(
            r["observed_at"],
            crate::install::rfc3339(1795700000),
            "reason: observed_is_seen"
        );
        assert_eq!(
            r["fetched_at"], "2026-12-09T04:00:00Z",
            "reason: fetched_given"
        );
        assert!(
            !r.to_string().contains("claude_stream"),
            "reason: source_kept"
        );
        let codex = json!({"windows": [
            {"name": "primary", "used_pct": 12.0, "window_mins": 300},
            {"name": "secondary", "used_pct": 30.0, "window_mins": 10080},
            {"name": "primary", "used_pct": 5.0, "window_mins": 60}
        ], "seen_at": 1795700000u64});
        let w: Vec<&str> = rows_of_quota("codex", &codex, "2026-12-09T04:00:00Z")
            .iter()
            .map(|r| match r["window"].as_str() {
                Some("5h") => "5h",
                Some("7d") => "7d",
                _ => "?",
            })
            .collect();
        assert_eq!(w, ["5h", "7d"], "reason: codex_by_length");
        // agy's `individual` is no window of the page's
        let agy = json!({"windows": [{"name": "individual", "used_pct": 100.0}], "seen_at": 1});
        assert!(
            rows_of_quota("agy", &agy, "x").is_empty(),
            "reason: agy_window"
        );
    }

    /// AU6: per engine and window the newer `observed_at` is shown, a tie the probe's.
    #[test]
    fn the_newer_of_probe_and_stream_is_shown() {
        let files = vec![
            row("claude", "5h", "shared", "2026-12-09T03:00:00Z", 10),
            row("claude", "5h", "max", "2026-12-09T03:00:00Z", 11),
            row("claude", "7d", "shared", "2026-12-09T05:00:00Z", 20),
            row("codex", "5h", "shared", "2026-12-09T04:00:00Z", 30),
        ];
        let store = vec![
            row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 40),
            row("claude", "7d", "shared", "2026-12-09T04:00:00Z", 50),
            row("codex", "5h", "shared", "2026-12-09T04:00:00Z", 60),
            row("agy", "5h", "shared", "2026-12-09T04:00:00Z", 70),
        ];
        let got: Vec<u64> = merged(files, store)
            .iter()
            .map(|r| r["used_pct"].as_u64().unwrap())
            .collect();
        assert_eq!(got, [40, 20, 30, 70], "reason: newer_per_window");
    }

    /// AU7: the store keeps the newer row per engine, window and tier; a tie takes the new one.
    #[test]
    fn the_store_keeps_the_newer_row() {
        let mut s = vec![row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 1)];
        keep_in(
            &mut s,
            vec![row("claude", "5h", "shared", "2026-12-09T03:00:00Z", 2)],
        );
        assert_eq!(s[0]["used_pct"], 1, "reason: older_replaced");
        keep_in(
            &mut s,
            vec![row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 3)],
        );
        assert_eq!(s[0]["used_pct"], 3, "reason: tie_not_taken");
        keep_in(
            &mut s,
            vec![row("claude", "7d", "shared", "2026-12-09T01:00:00Z", 4)],
        );
        assert_eq!(s.len(), 2, "reason: new_window_dropped");
        let mut full: Vec<Value> = (0..MAX_FILES)
            .map(|i| row(&format!("e{i}"), "5h", "shared", "2026-12-09T04:00:00Z", 1))
            .collect();
        keep_in(
            &mut full,
            vec![row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 1)],
        );
        assert_eq!(full.len(), MAX_FILES, "reason: store_unbounded");
    }

    /// AU8: the store reads back what it wrote, each row checked again; another format, a big
    /// file or a link is not read.
    #[test]
    fn the_store_reads_back_checked_rows() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(STORE_NAME);
        let mut bad = row("claude", "7d", "shared", "2026-12-09T04:00:00Z", 5);
        bad["evidence"] = json!("secret words");
        let rows = vec![
            row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 41),
            bad,
            row("claude", "1d", "shared", "2026-12-09T04:00:00Z", 5),
        ];
        save_store(&p, &rows).unwrap();
        let back = load_store(&p);
        assert_eq!(back.len(), 2, "reason: bad_row_read");
        assert_eq!(back[0]["fetched_at"], "2026-12-09T04:00:00Z");
        assert!(
            !serde_json::to_string(&back).unwrap().contains("secret"),
            "reason: unchecked_field_read"
        );
        std::fs::write(&p, json!({"schema": "other", "rows": rows}).to_string()).unwrap();
        assert!(load_store(&p).is_empty(), "reason: other_format_read");
        std::fs::write(&p, "x".repeat(MAX_STORE_BYTES as usize + 1)).unwrap();
        assert!(load_store(&p).is_empty(), "reason: big_file_read");
        // r9 N (001c4 VERIFY-pv19-r8): a link is refused on Windows too; making the link there
        // needs the symlink right (the Windows test machine and the CI runner have it), so a
        // failure to make it fails the test rather than skipping the check
        let real = d.path().join("real.json");
        save_store(&real, &rows).unwrap();
        assert_eq!(load_store(&real).len(), 2, "reason: plain_file_refused");
        let link = d.path().join("link.json");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&real, &link)
            .expect("making a file link needs the symlink right");
        assert!(load_store(&link).is_empty(), "reason: link_read");
    }

    /// AU9: once a minute a provider; the wait is whole seconds, at least 1.
    #[test]
    fn a_provider_is_refreshed_once_a_minute() {
        let p = Pace::default();
        let t = Instant::now();
        assert_eq!(p.take("claude", t), Ok(()));
        assert_eq!(p.take("claude", t), Err(60), "reason: no_wait");
        assert_eq!(
            p.take("claude", t + Duration::from_millis(59_500)),
            Err(1),
            "reason: wait_rounded_down"
        );
        assert_eq!(p.take("codex", t), Ok(()), "reason: one_pace_for_all");
        assert_eq!(
            p.take("claude", t + Duration::from_secs(REFRESH_SECS)),
            Ok(()),
            "reason: minute_not_enough"
        );
    }

    /// AU10: a refresh reads a line again only while the seat that said it runs.
    #[test]
    fn a_refresh_reads_only_a_running_seats_line() {
        let live = vec!["seat_a".to_owned()];
        let said = |s: Option<&str>| Some((claude_q(), s.map(str::to_owned)));
        assert_eq!(
            fresh_rows("claude", said(Some("seat_a")), &live, "t").len(),
            2,
            "reason: live_seat_not_read"
        );
        assert!(
            fresh_rows("claude", said(Some("seat_b")), &live, "t").is_empty(),
            "reason: gone_seat_read"
        );
        assert!(fresh_rows("claude", said(None), &live, "t").is_empty());
        assert!(fresh_rows("claude", None, &live, "t").is_empty());
    }

    /// AU11: `ok` says `seat_stream` and when; anything else is `no_open_seat`, `none`, no time,
    /// and the rows kept before.
    #[test]
    fn a_refresh_answer_says_where_its_numbers_came_from() {
        let fresh = rows_of_quota("claude", &claude_q(), "2026-12-09T04:00:00Z");
        let a = refresh_answer(
            "claude",
            None,
            &fresh,
            fresh.clone(),
            "2026-12-09T04:00:00Z",
        );
        assert_eq!(a["state"], "ok");
        assert_eq!(a["source"], "seat_stream");
        assert_eq!(a["fetched_at"], "2026-12-09T04:00:00Z");
        assert_eq!(a["provider"], "claude");
        assert_eq!(a["rows"].as_array().unwrap().len(), 2);
        let old = vec![row("claude", "5h", "shared", "2026-12-09T01:00:00Z", 9)];
        let b = refresh_answer("gemini", None, &[], old, "2026-12-09T04:00:00Z");
        assert_eq!(b["state"], "no_open_seat", "reason: no_seat_state");
        assert_eq!(b["source"], "none");
        assert!(b["fetched_at"].is_null(), "reason: no_seat_time");
        assert_eq!(b["rows"][0]["used_pct"], 9, "reason: old_rows_dropped");
        assert_eq!(b["rows"][0]["fetched_at"], "2026-12-09T01:00:00Z");
    }

    /// AU12: the page's keys only; gemini is kept as agy.
    #[test]
    fn only_the_page_keys_are_providers() {
        assert_eq!(engine_of("gemini"), Some("agy"));
        assert_eq!(engine_of("claude"), Some("claude"));
        assert_eq!(engine_of("agy"), None);
        assert_eq!(engine_of(""), None);
    }

    /// AU13 (afb95 REVIEW-usage-refresh N1): a seat's line with the same numbers does not write
    /// the store again within a minute; new numbers, a refresh, a minute on or a first write do.
    #[test]
    fn the_same_numbers_are_not_written_again_within_a_minute() {
        let a = vec![row("claude", "5h", "shared", "2026-12-09T04:00:00Z", 41)];
        let later = vec![row("claude", "5h", "shared", "2026-12-09T04:05:00Z", 41)];
        let other = vec![row("claude", "5h", "shared", "2026-12-09T04:05:00Z", 42)];
        assert_eq!(
            numbers_of(&a),
            numbers_of(&later),
            "reason: times_told_apart"
        );
        assert_ne!(numbers_of(&a), numbers_of(&other), "reason: numbers_same");
        let t = Instant::now();
        let w = (numbers_of(&a), t);
        let soon = t + Duration::from_secs(SAME_WRITE_SECS - 1);
        assert!(
            !should_write(Some(&w), &numbers_of(&later), soon, false),
            "reason: same_written"
        );
        assert!(
            should_write(Some(&w), &numbers_of(&other), soon, false),
            "reason: new_numbers_not_written"
        );
        assert!(
            should_write(Some(&w), &numbers_of(&later), soon, true),
            "reason: refresh_not_written"
        );
        assert!(
            should_write(
                Some(&w),
                &numbers_of(&later),
                t + Duration::from_secs(SAME_WRITE_SECS),
                false
            ),
            "reason: minute_not_written"
        );
        assert!(
            should_write(None, &numbers_of(&a), t, false),
            "reason: first_not_written"
        );
    }

    #[test]
    fn agy_usage_output_parses_windows_and_tiers() {
        let out = b"Quota:\nGemini Models          Weekly Limit Remaining     64%   2026-12-20 21:51 CST\nGemini Models          Five Hour Limit Remaining  65%   2026-12-14 20:33 CST\nClaude and GPT models  Weekly Limit Remaining     100%\nClaude and GPT models  Five Hour Limit Remaining  80%\n";
        let rows = parse_agy_usage(out, "2026-12-14T08:00:00Z");
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["engine"], "agy");
        assert_eq!(rows[0]["window"], "7d");
        assert_eq!(rows[0]["tier"], "shared");
        assert_eq!(rows[0]["used_pct"], 36);
        assert_eq!(rows[1]["window"], "5h");
        assert_eq!(rows[1]["used_pct"], 35);
        assert_eq!(rows[2]["tier"], "claude_gpt");
        assert_eq!(rows[2]["used_pct"], 0);
        assert_eq!(rows[3]["used_pct"], 20);
    }

    /// 9ad07 12-15 A: a stream reading is kept under its own account, apart from another
    /// account's of the same engine and window, and says when it was seen; an account id aibd
    /// would not give is never kept.
    #[test]
    fn a_reading_is_kept_under_its_own_account_with_when_it_was_seen() {
        let q = |pct: f64, seen: u64| {
            json!({"windows": [{"name": "seven_day", "used_pct": pct, "resets_at": 1_797_912_000}],
                "status": "allowed", "seen_at": seen})
        };
        let mine = |acct: &str, pct: f64, seen: u64| {
            let mut rows = rows_of_quota("claude", &q(pct, seen), "2026-12-15T09:00:00.000Z");
            for r in &mut rows {
                r["account"] = json!(acct);
            }
            rows
        };
        let mut kept = rows_of_quota("claude", &q(50.0, 1_797_300_000), "x");
        keep_in(&mut kept, mine("claude:first", 100.0, 1_797_300_000));
        keep_in(&mut kept, mine("claude:5f79", 14.0, 1_797_300_000));
        assert_eq!(kept.len(), 3, "reason: accounts_share_a_row");
        // a later reading of one account replaces only its own
        keep_in(&mut kept, mine("claude:5f79", 15.0, 1_797_300_600));
        let by = by_account(&kept, 1_797_300_700);
        assert_eq!(
            by["claude:first"][0]["used_pct"], 100,
            "reason: other_account_overwritten"
        );
        assert_eq!(by["claude:5f79"][0]["used_pct"], 15);
        assert_eq!(by["claude:5f79"][0]["name"], "seven_day");
        assert_eq!(by.len(), 2, "reason: engine_row_shown_as_account");
        // seen more than STALE_SECS ago: said so
        assert_eq!(by["claude:5f79"][0]["stale"], false);
        assert_eq!(by["claude:first"][0]["stale"], false);
        let later = by_account(&kept, 1_797_300_000 + STALE_SECS + 1);
        assert_eq!(
            later["claude:first"][0]["stale"], true,
            "reason: stale_not_said"
        );
        assert_eq!(later["claude:5f79"][0]["stale"], false);
        // a row naming an id aibd would not give is not a row
        let mut bad = mine("claude:first", 1.0, 1);
        bad[0]["account"] = json!("../x");
        bad[0]["schema"] = json!(FORMAT);
        assert!(record(&bad[0]).is_none(), "reason: odd_account_kept");
    }

    /// 9ad07 12-15 B: claude's own file has no renewal date: 「查不到」, never a date worked out.
    #[test]
    fn a_claude_accounts_renewal_is_said_not_known() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(".claude.json");
        std::fs::write(
            &f,
            r#"{"oauthAccount":{"planDisplayName":"Ultra","subscriptionCreatedAt":"2025-11-09T11:39:58Z"}}"#,
        )
        .unwrap();
        let p = read_claude_profile(&f).unwrap();
        assert_eq!(p["renews_said"], RENEWS_UNKNOWN, "reason: renewal_not_said");
        assert_eq!(p["renews_at"], Value::Null, "reason: renewal_guessed");
        assert_eq!(p["subscribed_at"], "2025-11-09");
    }

    #[test]
    fn profiles_read_only_non_secret_fields() {
        use base64::Engine as _;
        let d = tempfile::tempdir().unwrap();
        let h = d.path();

        // Claude
        std::fs::write(
            h.join(".claude.json"),
            r#"{"oauthAccount":{"emailAddress":"a@ex.com","planDisplayName":"Ultra","subscriptionCreatedAt":"2025-11-09T11:39:58Z","secretToken":"SHOULD_NOT_LEAK"}}"#,
        )
        .unwrap();

        // Codex JWT
        let hdr = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
        let pay = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            r#"{"email":"b@ex.com","https://api.openai.com/auth":{"chatgpt_plan_type":"plus","chatgpt_subscription_active_start":"2026-08-15T08:58:58+00:00","chatgpt_subscription_active_until":"2026-12-15T08:58:58+00:00"}}"#,
        );
        std::fs::create_dir_all(h.join(".codex")).unwrap();
        std::fs::write(
            h.join(".codex/auth.json"),
            format!(r#"{{"tokens":{{"id_token":"{hdr}.{pay}.sig","refresh_token":"SECRET_RT"}}}}"#),
        )
        .unwrap();

        // Antigravity
        std::fs::create_dir_all(h.join(".gemini/antigravity-cli")).unwrap();
        std::fs::write(
            h.join(".gemini/antigravity-cli/antigravity-oauth-token"),
            r#"{"id_token_email":"c@ex.com","token":"SECRET_AGY"}"#,
        )
        .unwrap();

        // Copilot
        std::fs::create_dir_all(h.join(".config/gh")).unwrap();
        std::fs::write(
            h.join(".config/gh/hosts.yml"),
            "github.com:\n    user: octocat\n    oauth_token: SECRET_GH\n",
        )
        .unwrap();

        // Grok
        let gpay = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"tier":1}"#);
        std::fs::create_dir_all(h.join(".grok")).unwrap();
        std::fs::write(
            h.join(".grok/auth.json"),
            format!(
                r#"{{"issuer":{{"email":"d@ex.com","coding_data_team":"personal","key":"{hdr}.{gpay}.sig","refresh_token":"SECRET_GRK"}}}}"#
            ),
        )
        .unwrap();

        let p = read_profiles(h);
        assert_eq!(p["claude"]["account"], "a@ex.com");
        assert_eq!(p["claude"]["plan"], "Ultra");
        assert_eq!(p["claude"]["subscribed_at"], "2025-11-09");
        assert_eq!(p["codex"]["account"], "b@ex.com");
        assert_eq!(p["codex"]["plan"], "Plus");
        assert_eq!(p["codex"]["subscribed_at"], "2026-08-15");
        assert_eq!(p["codex"]["renews_at"], "2026-12-15");
        assert_eq!(p["gemini"]["account"], "c@ex.com");
        assert_eq!(p["copilot"]["account"], "octocat");
        assert_eq!(p["grok"]["account"], "d@ex.com");
        assert_eq!(p["grok"]["plan"], "Personal · Tier 1");

        let serialized = serde_json::to_string(&p).unwrap();
        assert!(!serialized.contains("SECRET_"), "{serialized}");
        assert!(!serialized.contains("SHOULD_NOT_LEAK"), "{serialized}");
    }
}
