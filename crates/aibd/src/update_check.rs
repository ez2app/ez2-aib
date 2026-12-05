//! Whether a newer aibd is out (DESIGN-update-notice-08de5-1130 r1, slice 2; Andy 11-30 09:5x:
//! the page's top-left 「AIB 多 AI 工作區」 shows the version on hover, and a mark when a newer one
//! is out). This only tells: nothing is downloaded or swapped here (slice 3 waits for signed
//! builds, Andy's choice A).
//!
//! - `update_check {force?}` from a confirmed built-in page (a user folder page is refused by the
//!   caller; a seat's token never reaches it). It writes nothing to disk.
//! - The one address is [`releases_url`], put together here; no token, no redirect, the system's
//!   curl by absolute path with a fixed argument list and an empty environment ([`curl_args`]),
//!   at most [`BODY_MAX`] bytes and [`TIME_MAX_S`] seconds.
//! - Of GitHub's answer only `tag_name`, `published_at`, `prerelease` and `draft` are read, each
//!   checked; the link the page opens is built from the tag ([`release_url`]), never taken from
//!   the answer; release text only goes out through `update_compare`, as plain text.
//! - The answer is kept in memory for [`FRESH_S`]; `force` asks again at most every
//!   [`FORCE_MIN_S`]. Nothing asks while no page asks (no timer, no file).
//! - `bridge.json` `"update_check": false` turns it off: no request, `{"disabled": true}`.
//! - `update_compare {}` (DESIGN r3–r5 U1, Andy 10:1x 「跳出所有升級的比對與應有的流程說明」): from
//!   the list the last `update_check` read (it never asks GitHub itself), each version newer
//!   than this one with its release text as plain text ([`clean_notes`], at most
//!   [`NOTE_MAX`] each and [`NOTES_MAX`] in all, marked unsigned), and the upgrade's steps as
//!   ids only ([`PLAN`]): the page words them, nothing in a release text is taken as a step.

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const KIND: &str = "update_check";
/// The repository the releases are read from.
pub const REPO: &str = "ez2app/ez2-aib";
/// Only tags of aibd's releases count.
pub const TAG_PREFIX: &str = "aibd-v";
/// The most of GitHub's answer read. Each release carries its whole notes: ten were 160 KB on
/// 11-30 (3e53b PREREAD-update-notice L1), so five are asked for and 1 MB leaves room to grow.
pub const BODY_MAX: u64 = 1024 * 1024;
/// How many of the newest releases are asked for.
pub const PER_PAGE: u32 = 5;
/// curl's exit code when the answer is bigger than `--max-filesize`.
const CURL_TOO_BIG: i32 = 63;
/// The most one ask may take.
pub const TIME_MAX_S: u64 = 20;
/// How long an answer is kept before the page's next ask goes out again (6 h).
pub const FRESH_S: u64 = 6 * 3600;
/// The shortest time between two forced asks (5 min).
pub const FORCE_MIN_S: u64 = 300;
/// How long a failed ask is kept, so a short outage does not hide a new release for 6 h
/// (3e53b REVIEW-updcheck L2).
pub const FAILED_S: u64 = 300;
/// The switch's name in `bridge.json`.
pub const SWITCH: &str = "update_check";

/// The running build's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// The page asks for the versions between this one and the newest, with their notes.
pub const COMPARE: &str = "update_compare";
/// The page says the person has seen the newer version's mark (Andy 11-30 11:0x 丙: the red
/// dot and its breathing stop once clicked, and light again only after AIB restarts).
pub const SEEN: &str = "update_seen";
/// One release text at most this many bytes after cleaning.
pub const NOTE_MAX: usize = 20 * 1024;
/// All release texts in one answer at most this many bytes.
pub const NOTES_MAX: usize = 100 * 1024;
/// The steps an upgrade from the page takes (DESIGN r4), in order; ids only.
pub const PLAN: &[&str] = &[
    "download",
    "verify",
    "approve",
    "backup",
    "swap",
    "restart",
    "confirm_or_roll_back",
];

/// The list of the repository's newest releases.
pub fn releases_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases?per_page={PER_PAGE}")
}

/// The release page the page may open, from a checked tag.
pub fn release_url(tag: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/{tag}")
}

/// A version this module can compare: `major.minor.patch`, then an optional `-preview.N`, then
/// an optional `-rc.M` on a preview (a candidate built before that preview is published, ebab8
/// 12-05 PLAN-fast-pv17 C). A release without a preview number is newer than any preview of the
/// same three numbers; a preview is newer than its own candidates and older than the next one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ver {
    nums: [u64; 3],
    /// `u64::MAX` for a release without `-preview.N`, so it sorts after its previews.
    pre: u64,
    /// `u64::MAX` for a preview without `-rc.M`, so it sorts after its candidates.
    rc: u64,
}

fn num(s: &str) -> Option<u64> {
    (!s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// `0.2.0-preview.12` / `0.2.0-preview.17-rc.1` / `0.3.0`; anything else (other words, a build
/// mark, spaces, an rc without a preview) is none.
pub fn parse(s: &str) -> Option<Ver> {
    let (core, pre, rc) = match s.split_once('-') {
        Some((c, p)) => {
            let p = p.strip_prefix("preview.")?;
            match p.split_once('-') {
                Some((n, r)) => (c, Some(num(n)?), Some(num(r.strip_prefix("rc.")?)?)),
                None => (c, Some(num(p)?), None),
            }
        }
        None => (s, None, None),
    };
    let mut it = core.split('.');
    let nums = [num(it.next()?)?, num(it.next()?)?, num(it.next()?)?];
    if it.next().is_some() {
        return None;
    }
    Some(Ver {
        nums,
        pre: pre.unwrap_or(u64::MAX),
        rc: rc.unwrap_or(u64::MAX),
    })
}

/// The newest published aibd release in GitHub's list: its tag's version, the tag and when it
/// was published. Drafts, other tags, and rows whose fields are not of the expected kind are
/// passed over.
pub fn newest(list: &Value) -> Option<(Ver, String, String)> {
    list.as_array()?
        .iter()
        .filter_map(published)
        .map(|(ver, tag, at)| (ver, tag.to_owned(), at.to_owned()))
        .max_by(|a, b| a.0.cmp(&b.0))
}

/// One row of GitHub's list when it is a published aibd release: its version, tag and when it
/// was published.
fn published(r: &Value) -> Option<(Ver, &str, &str)> {
    if r.get("draft").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    r.get("prerelease").and_then(Value::as_bool)?;
    let tag = r.get("tag_name").and_then(Value::as_str)?;
    let ver = parse(tag.strip_prefix(TAG_PREFIX)?)?;
    let at = r.get("published_at").and_then(Value::as_str)?;
    stamp_ok(at).then_some((ver, tag, at))
}

/// `2026-11-29T17:38:30Z` exactly.
fn stamp_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

/// What the page is told, from the running version and what was read (or why nothing was).
pub fn answer(current: &str, got: &Result<Value, String>, checked_at: u64) -> Value {
    let cur = parse(current);
    match got.as_ref().map(newest) {
        Ok(Some((ver, tag, at))) => json!({
            "current": current,
            "latest": tag.strip_prefix(TAG_PREFIX),
            "newer": cur.is_some_and(|c| ver > c),
            "published_at": at,
            "url": release_url(&tag),
            "checked_at": checked_at,
            "error": if cur.is_none() { Value::from("current_version_unreadable") } else { Value::Null },
        }),
        Ok(None) => json!({
            "current": current, "latest": null, "newer": false, "published_at": null,
            "url": null, "checked_at": checked_at, "error": "no_release_found",
        }),
        Err(why) => json!({
            "current": current, "latest": null, "newer": false, "published_at": null,
            "url": null, "checked_at": checked_at, "error": why,
        }),
    }
}

/// curl's whole argument list: no `.curlrc`, https only, TLS 1.2 or newer, an HTTP error is a
/// failure, no redirect, at most [`BODY_MAX`] bytes in [`TIME_MAX_S`] seconds, the answer on
/// standard output.
pub fn curl_args(url: &str) -> Vec<String> {
    let mut a: Vec<String> = [
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--connect-timeout",
        "10",
        "--max-time",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    a.push(TIME_MAX_S.to_string());
    // no redirect: one line, so a knife can name it (90856 10:23, knife-anchors)
    a.extend(["--max-redirs", "0"].map(str::to_owned));
    a.push("--max-filesize".into());
    a.push(BODY_MAX.to_string());
    a.push("--header".into());
    a.push("Accept: application/vnd.github+json".into());
    a.push("--user-agent".into());
    a.push(format!("aibd/{CURRENT}"));
    a.push("--url".into());
    a.push(url.to_owned());
    a
}

/// One ask, blocking: the list as JSON, or a short reason word.
pub fn fetch() -> Result<Value, String> {
    let Some(curl) = crate::provider_fetch::curl_path() else {
        return Err("no_curl".into());
    };
    // the shared launcher keeps Windows' SystemRoot, which curl.exe's TLS needs (3e53b
    // REVIEW-updcheck M1)
    let out = crate::provider_fetch::curl_command(&curl)
        .args(curl_args(&releases_url()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "curl_not_started".to_owned())?;
    if out.status.code() == Some(CURL_TOO_BIG) {
        return Err("answer_too_big".into());
    }
    if !out.status.success() {
        // curl's exit code only, never its words (3e53b REVIEW-updcheck L3)
        return Err(match out.status.code() {
            Some(c) => format!("fetch_failed:{c}"),
            None => "fetch_failed".into(),
        });
    }
    if out.stdout.len() as u64 > BODY_MAX {
        return Err("answer_too_big".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "answer_not_json".into())
}

struct Kept {
    at: Instant,
    answer: Value,
    failed: bool,
    /// GitHub's list as read, for `update_compare`; none when the ask failed.
    list: Option<Value>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// The newer version the person has seen the mark of; in memory only, so a restart of aibd
/// lights the mark again (no file).
static SEEN_VER: Mutex<Option<String>> = Mutex::new(None);
/// One ask at a time: a second page call waits for the first one's answer instead of starting
/// its own curl or slipping past the 5-minute floor (3e53b REVIEW-updcheck L1).
static ASKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Whether the kept answer is used: young enough, or forced too soon after it; a failed one
/// is kept for [`FAILED_S`] at most.
pub fn reuse(age: Duration, force: bool, failed: bool) -> bool {
    let limit = if force { FORCE_MIN_S } else { FRESH_S };
    let limit = if failed { limit.min(FAILED_S) } else { limit };
    age < Duration::from_secs(limit)
}

fn kept(force: bool) -> Option<Value> {
    let k = KEPT.lock().ok()?;
    k.as_ref()
        .filter(|k| reuse(k.at.elapsed(), force, k.failed))
        .map(|k| k.answer.clone())
}

/// `bridge.json` says `"update_check": false`.
fn switched_off() -> bool {
    crate::bridge_cfg::dir().is_some_and(|d| crate::bridge_cfg::switch_off(&d, SWITCH))
}

/// `answer` with `seen`: whether its newer version is the one the person has seen the mark of.
pub fn with_seen(mut a: Value, seen: Option<&str>) -> Value {
    let latest = a.get("latest").and_then(Value::as_str);
    let s = latest.is_some() && latest == seen;
    a["seen"] = json!(s);
    a
}

fn seen_now() -> Option<String> {
    SEEN_VER.lock().ok().and_then(|s| s.clone())
}

/// Whether `version` may be marked seen: exactly the newest version the last check kept.
pub fn seen_ok(version: &str, kept_latest: Option<&str>) -> bool {
    parse(version).is_some() && kept_latest == Some(version)
}

/// `{"type":"update_seen","version":…}`: remember in memory that the person saw the mark of
/// `version`, which must be the newest the last check kept (`not_the_latest` otherwise).
pub async fn seen_act(body: Value) -> Response {
    if switched_off() {
        return Json(json!({"current": CURRENT, "disabled": true})).into_response();
    }
    let version = body
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let latest = KEPT.lock().ok().and_then(|k| {
        k.as_ref().and_then(|k| {
            k.answer
                .get("latest")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
    });
    if !seen_ok(version, latest.as_deref()) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error": "not_the_latest"})),
        )
            .into_response();
    }
    if let Ok(mut s) = SEEN_VER.lock() {
        *s = Some(version.to_owned());
    }
    Json(json!({"seen": true, "version": version})).into_response()
}

/// `{"type":"update_check","force":bool?}`: read only.
pub async fn act(body: Value) -> Response {
    if switched_off() {
        return Json(json!({"current": CURRENT, "disabled": true})).into_response();
    }
    let force = body.get("force").and_then(Value::as_bool) == Some(true);
    if let Some(a) = kept(force) {
        return Json(with_seen(a, seen_now().as_deref())).into_response();
    }
    let _one = ASKING.lock().await;
    // a call that waited here finds what the one before it kept
    if let Some(a) = kept(force) {
        return Json(with_seen(a, seen_now().as_deref())).into_response();
    }
    let got = tokio::task::spawn_blocking(fetch)
        .await
        .unwrap_or_else(|_| Err("fetch_failed".into()));
    let a = answer(CURRENT, &got, now_s());
    if let Ok(mut k) = KEPT.lock() {
        *k = Some(Kept {
            at: Instant::now(),
            answer: a.clone(),
            failed: got.is_err(),
            list: got.ok(),
        });
    }
    Json(with_seen(a, seen_now().as_deref())).into_response()
}

/// Characters that change how text shows without showing themselves: bidi embeddings,
/// overrides and isolates, zero-width marks and joiners, the byte order mark.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// A release text as plain text: `\r` and control characters other than newline and tab
/// dropped, then cut at a character boundary to at most `max` bytes. The bool says it was cut.
pub fn clean_notes(s: &str, max: usize) -> (String, bool) {
    let mut out = String::new();
    for c in s
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .filter(|c| !hidden(*c))
    {
        if out.len() + c.len_utf8() > max {
            return (out, true);
        }
        out.push(c);
    }
    (out, false)
}

/// Every published aibd release in `list` newer than `current`, oldest first, with its notes.
/// `may_be_more`: the list was full and none of it is at or below `current`, so versions between
/// may not be shown.
pub fn compare(current: &str, list: &Value) -> Value {
    let Some(cur) = parse(current) else {
        return json!({"current": current, "error": "current_version_unreadable"});
    };
    let rows = list.as_array().map(Vec::as_slice).unwrap_or_default();
    let mut seen_older = false;
    let mut newer: Vec<(Ver, &str, &str, &str)> = rows
        .iter()
        .filter_map(|r| {
            let (ver, tag, at) = published(r)?;
            let v = tag.strip_prefix(TAG_PREFIX)?;
            if ver <= cur {
                seen_older = true;
                return None;
            }
            let body = r.get("body").and_then(Value::as_str).unwrap_or_default();
            Some((ver, v, at, body))
        })
        .collect();
    newer.sort_by_key(|a| a.0);
    let mut left = NOTES_MAX;
    let versions: Vec<Value> = newer
        .iter()
        .map(|(_, v, at, body)| {
            let (notes, cut) = clean_notes(body, NOTE_MAX.min(left));
            left -= notes.len();
            json!({"version": v, "published_at": at, "notes": notes,
                   "truncated": cut, "signed": false})
        })
        .collect();
    json!({
        "current": current,
        "versions": versions,
        "may_be_more": rows.len() >= PER_PAGE as usize && !seen_older && !newer.is_empty(),
        "releases": format!("https://github.com/{REPO}/releases"),
        "plan": PLAN,
    })
}

/// What an upgrade would stop (3e53b REVIEW-pv13-updnotice M2, ebab8 10:38): of the live
/// sessions (`running` / `pending`), how many, and how many are host seats. A seat whose record
/// could not be read (`None`) is counted as a host seat: the card says at most that many stop
/// and do not come back on their own.
pub fn seat_counts(rows: &[(&str, Option<bool>)]) -> (usize, usize) {
    let live: Vec<_> = rows
        .iter()
        .filter(|(state, _)| matches!(*state, "running" | "pending"))
        .collect();
    let hosts = live.iter().filter(|(_, host)| *host != Some(false)).count();
    (live.len(), hosts)
}

/// [`seat_counts`] of this aibd now: a host seat is one whose record says mode `host`.
async fn seats_now(st: &crate::api::AppState) -> (usize, usize) {
    let live: Vec<(&'static str, Option<String>)> = st
        .sessions
        .list()
        .into_iter()
        .map(|s| (s.state, s.seat_id))
        .collect();
    let store = st.store.clone();
    let rows = tokio::task::spawn_blocking(move || {
        live.into_iter()
            .map(|(state, seat)| {
                let host = match seat {
                    Some(id) => store
                        .seat_meta(&id)
                        .ok()
                        .map(|m| m.is_some_and(|m| m.mode.as_deref() == Some("host"))),
                    None => Some(false),
                };
                (state, host)
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    seat_counts(&rows)
}

/// `{"type":"update_compare"}`: read only, from the list the last `update_check` kept; asks
/// nothing itself. Adds `seats_running` / `host_seats` ([`seat_counts`]).
pub async fn compare_act(st: crate::api::AppState) -> Response {
    if switched_off() {
        return Json(json!({"current": CURRENT, "disabled": true})).into_response();
    }
    let list = KEPT
        .lock()
        .ok()
        .and_then(|k| k.as_ref().and_then(|k| k.list.clone()));
    match list {
        Some(l) => {
            let mut a = compare(CURRENT, &l);
            let (running, hosts) = seats_now(&st).await;
            a["seats_running"] = json!(running);
            a["host_seats"] = json!(hosts);
            Json(a).into_response()
        }
        None => Json(json!({"current": CURRENT, "error": "check_first"})).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool, draft: bool) -> Value {
        json!({"tag_name": tag, "prerelease": pre, "draft": draft,
               "published_at": "2026-11-29T17:38:30Z", "html_url": "https://evil.example/x",
               "body": "<img src=x onerror=alert(1)>"})
    }

    /// ebab8 12-05: a candidate `-preview.N-rc.M` sorts after preview N-1, before preview N.
    #[test]
    fn a_candidate_sorts_after_the_last_preview_and_before_its_own() {
        let v = |s: &str| parse(s).unwrap();
        assert!(v("0.2.0-preview.17-rc.1") > v("0.2.0-preview.16"));
        assert!(v("0.2.0-preview.17-rc.1") < v("0.2.0-preview.17"));
        assert!(v("0.2.0-preview.17-rc.2") > v("0.2.0-preview.17-rc.1"));
        assert!(v("0.2.0-preview.17-rc.9") < v("0.2.0-preview.18-rc.1"));
        for bad in [
            "0.2.0-rc.1",
            "0.2.0-preview.17-rc",
            "0.2.0-preview.17-rc.",
            "0.2.0-preview.17-beta.1",
            "0.2.0-preview.17-rc.1-x",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    /// UC1: previews compare by their number; a plain release is newer than its previews.
    #[test]
    fn versions_compare_by_numbers_then_preview() {
        let v = |s| parse(s).unwrap();
        assert!(v("0.2.0-preview.12") > v("0.2.0-preview.11"));
        assert!(v("0.2.0-preview.10") > v("0.2.0-preview.9"));
        assert!(v("0.2.0") > v("0.2.0-preview.99"));
        assert!(v("0.3.0-preview.1") > v("0.2.0"));
        assert!(v("0.2.1-preview.1") > v("0.2.0-preview.12"));
        assert_eq!(v("0.2.0-preview.12"), v("0.2.0-preview.12"));
    }

    /// UC2: anything that is not one of the two shapes is unreadable, never guessed.
    #[test]
    fn other_version_shapes_are_unreadable() {
        for s in [
            "",
            "0.2",
            "0.2.0.1", // ip-literal-ok: a four-part version string, not an address
            "0.2.0-beta.1",
            "0.2.0-preview.",
            "0.2.0-preview.x",
            "v0.2.0",
            " 0.2.0",
            "0.2.0+abc",
            "0.2.0-preview.1-x",
            "1234567890.0.0",
        ] {
            assert_eq!(parse(s), None, "{s}");
        }
    }

    /// UC3: the newest aibd release wins; drafts, other tags and bad rows are passed over.
    #[test]
    fn the_newest_published_aibd_release_is_picked() {
        let list = json!([
            rel("aibd-v0.2.0-preview.13", true, true),
            rel("cli-v9.9.9", false, false),
            rel("aibd-v0.2.0-preview.12", true, false),
            rel("aibd-v0.2.0-preview.11", true, false),
            {"tag_name": "aibd-v0.2.0-preview.20", "prerelease": true, "draft": false, "published_at": "yesterday"},
            {"tag_name": "aibd-v0.2.0-preview.21", "prerelease": "yes", "draft": false, "published_at": "2026-11-29T17:38:30Z"},
            {"tag_name": "aibd-v0.2.0-preview.22", "prerelease": true, "published_at": "2026-11-29T17:38:30Z"},
        ]);
        let (v, tag, _) = newest(&list).unwrap();
        assert_eq!(tag, "aibd-v0.2.0-preview.12");
        assert_eq!(v, parse("0.2.0-preview.12").unwrap());
        assert_eq!(newest(&json!({"message": "rate limited"})), None);
        // 3e53b PREREAD-update-notice §1a: only the whole tag shape aibd-v<x.y.z>[-preview.N]
        for tag in [
            "untagged-5238417fbad0be1e4df5",
            "aibd-v0.2.0-preview.99 ",
            "aibd-v0.2.0-preview.99/../x",
            "aibd-vjavascript:alert(1)",
            "aibd-v0.2.0-rc.1",
            "xaibd-v0.2.0",
        ] {
            assert_eq!(newest(&json!([rel(tag, true, false)])), None, "{tag}");
        }
    }

    /// UC4: the page gets the tag's version and a link built from the tag, never GitHub's link or
    /// release text; `newer` only when strictly newer than the running build.
    #[test]
    fn the_answer_has_checked_fields_and_a_built_link() {
        let list = Ok(json!([rel("aibd-v0.2.0-preview.13", true, false)]));
        let a = answer("0.2.0-preview.12", &list, 7);
        assert_eq!(a["latest"], "0.2.0-preview.13");
        assert_eq!(a["newer"], true);
        assert_eq!(
            a["url"],
            "https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.13"
        );
        assert_eq!(a["error"], Value::Null);
        let s = a.to_string();
        assert!(!s.contains("evil.example") && !s.contains("onerror"), "{s}");
        assert_eq!(answer("0.2.0-preview.13", &list, 7)["newer"], false);
        assert_eq!(answer("0.2.0-preview.14", &list, 7)["newer"], false);
    }

    /// UC5: a failed ask, an empty list and an unreadable running version say why and never
    /// claim a newer one.
    #[test]
    fn failures_say_why_and_claim_nothing() {
        let a = answer("0.2.0-preview.12", &Err("fetch_failed".into()), 7);
        assert_eq!(
            (a["newer"].clone(), a["error"].clone()),
            (json!(false), json!("fetch_failed"))
        );
        let a = answer("0.2.0-preview.12", &Ok(json!([])), 7);
        assert_eq!(
            (a["newer"].clone(), a["error"].clone()),
            (json!(false), json!("no_release_found"))
        );
        let list = Ok(json!([rel("aibd-v0.2.0-preview.13", true, false)]));
        let a = answer("dev", &list, 7);
        assert_eq!(
            (a["newer"].clone(), a["error"].clone()),
            (json!(false), json!("current_version_unreadable"))
        );
    }

    /// UC6: curl gets https only, no redirect, a size and time cap, and the one address last.
    #[test]
    fn curl_gets_a_fixed_argument_list() {
        let a = curl_args(&releases_url());
        let has = |w: &[&str]| {
            a.windows(w.len())
                .any(|x| x.iter().zip(w).all(|(p, q)| p == q))
        };
        assert_eq!(a[0], "-q");
        assert!(has(&["--proto", "=https"]) && has(&["--max-redirs", "0"]) && has(&["--fail"]));
        assert!(has(&["--max-filesize", &BODY_MAX.to_string()]));
        assert!(has(&["--max-time", &TIME_MAX_S.to_string()]));
        assert_eq!(
            &a[a.len() - 2..],
            [
                "--url",
                "https://api.github.com/repos/ez2app/ez2-aib/releases?per_page=5"
            ]
        );
        assert!(!a
            .iter()
            .any(|x| x.to_ascii_lowercase().contains("authorization")));
    }

    /// UC7: a kept answer serves for 6 h; a forced ask goes out only after 5 min; a failed one
    /// is kept 5 min at most.
    #[test]
    fn kept_answers_are_reused_until_their_time() {
        assert!(reuse(Duration::from_secs(FRESH_S - 1), false, false));
        assert!(!reuse(Duration::from_secs(FRESH_S), false, false));
        assert!(reuse(Duration::from_secs(FORCE_MIN_S - 1), true, false));
        assert!(!reuse(Duration::from_secs(FORCE_MIN_S), true, false));
        assert!(reuse(Duration::from_secs(FAILED_S - 1), false, true));
        assert!(!reuse(Duration::from_secs(FAILED_S), false, true));
    }

    /// UC9 (3e53b REVIEW-updcompare L1): an unsigned release text can not show differently from
    /// what it holds: control, bidi and zero-width characters are dropped.
    #[test]
    fn compare_lists_newer_versions_oldest_first_as_plain_text() {
        let mut a = rel("aibd-v0.2.0-preview.13", true, false);
        a["body"] =
            json!("one\r\n\u{1b}[31mtwo\u{7}\tthr\u{061C}\u{202E}e\u{200B}e\u{2066}\u{FEFF}");
        let mut b = rel("aibd-v0.2.0-preview.14", true, false);
        b["body"] = json!("x".repeat(NOTE_MAX + 10));
        let list = json!([
            b,
            rel("aibd-v0.2.0-preview.12", true, false),
            rel("aibd-v0.2.0-preview.15", true, true),
            rel("aib-slice-v9.9.9", true, false),
            a
        ]);
        let c = compare("0.2.0-preview.12", &list);
        let v = c["versions"].as_array().unwrap();
        assert_eq!(v.len(), 2, "{c}");
        assert_eq!(v[0]["version"], "0.2.0-preview.13");
        assert_eq!(v[0]["notes"], "one\n[31mtwo\tthree");
        assert_eq!(v[0]["truncated"], false);
        assert_eq!(v[1]["notes"].as_str().unwrap().len(), NOTE_MAX);
        assert_eq!(v[1]["truncated"], true);
        assert!(v.iter().all(|x| x["signed"] == false));
        assert_eq!(c["may_be_more"], false, "preview.12 is in the list");
        assert_eq!(c["plan"], json!(PLAN));
        assert_eq!(PLAN.first(), Some(&"download"));
        assert_eq!(PLAN.last(), Some(&"confirm_or_roll_back"));
    }

    /// UC10: what an upgrade would stop counts live sessions only, and a host seat or one whose
    /// record could not be read as a host seat.
    #[test]
    fn seats_an_upgrade_stops_are_counted() {
        let rows = [
            ("running", Some(false)),
            ("pending", Some(true)),
            ("running", None),
            ("exited", Some(true)),
            ("killed", None),
        ];
        assert_eq!(seat_counts(&rows), (3, 2));
        assert_eq!(seat_counts(&[]), (0, 0));
    }

    /// UC11 (Andy 11-30 丙): the mark is seen only for the very version clicked; a check that
    /// finds a newer one lights it again; only the newest kept version can be marked seen.
    #[test]
    fn a_seen_mark_is_for_one_version() {
        let a = json!({"latest": "0.2.0-preview.13"});
        assert_eq!(with_seen(a.clone(), Some("0.2.0-preview.13"))["seen"], true);
        assert_eq!(
            with_seen(a.clone(), Some("0.2.0-preview.12"))["seen"],
            false
        );
        assert_eq!(with_seen(a, None)["seen"], false);
        assert_eq!(with_seen(json!({"latest": null}), None)["seen"], false);
        assert!(seen_ok("0.2.0-preview.13", Some("0.2.0-preview.13")));
        assert!(!seen_ok("0.2.0-preview.12", Some("0.2.0-preview.13")));
        assert!(!seen_ok("0.2.0-preview.13", None));
        assert!(!seen_ok("x", Some("x")));
    }

    #[test]
    fn compare_says_when_versions_between_may_be_missing_and_caps_the_total() {
        let mut list = Vec::new();
        for n in 20..27 {
            let mut r = rel(&format!("aibd-v0.2.0-preview.{n}"), true, false);
            r["body"] = json!("y".repeat(NOTE_MAX));
            list.push(r);
        }
        let c = compare("0.2.0-preview.12", &json!(list));
        assert_eq!(c["may_be_more"], true, "{}", c["may_be_more"]);
        let total: usize = c["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["notes"].as_str().unwrap().len())
            .sum();
        assert!(total <= NOTES_MAX, "{total}");
        assert_eq!(
            compare("nope", &json!(list))["error"],
            "current_version_unreadable"
        );
        let (s, cut) = clean_notes("éé", 3);
        assert_eq!((s.as_str(), cut), ("é", true));
    }
}
