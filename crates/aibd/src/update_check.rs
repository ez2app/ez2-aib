//! Whether a newer aibd is out (DESIGN-update-notice-08de5-1130 r1, slice 2; Andy 11-30 09:5x:
//! the page's top-left 「AIB 多 AI 工作區」 shows the version on hover, and a mark when a newer one
//! is out). This only tells: nothing is downloaded or swapped here (slice 3 waits for signed
//! builds, Andy's choice A).
//!
//! - `update_check {force?}` from a confirmed built-in page (a user folder page is refused by the
//!   caller; a seat's token never reaches it). It writes nothing to disk.
//! - The address is [`releases_url`] (then [`wide_url`] once, only when the first list holds no
//!   aibd release: [`needs_wider`]), put together here; no token, no redirect, the system's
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
//! - The light (DECISION-update-lights-5b560-1208 A, Andy 12-08 19:0x 「主版本是綠色 / 已上傳的
//!   預覽版是黃燈」): aibd works out one `light` and the page only draws it ([`answer`]):
//!   `green` = a release newer than this one; `yellow` = a preview newer than this one, shown only
//!   on the preview channel; `none` otherwise. Green wins over yellow, and the old `latest` /
//!   `newer` / `url` fields name the version the light names. A release is a tag without
//!   `-preview.N` that GitHub calls no prerelease; a preview is a `-preview.N` tag; a candidate
//!   (`-rc.M`) or a plain tag GitHub calls a prerelease lights nothing ([`kind_of`]).
//! - The channel ([`Channel`]): `<data>/update-channel.json` (`aib-update-channel/v1`), set from
//!   the built-in page in this pairing only (`update_channel_set {channel}`, read with
//!   `update_channel {}`); `auto` (no file, or anything unreadable) is the preview channel when
//!   this build is itself a preview, else the release channel. It is read on every answer, so a
//!   change is in force at once; the list kept from GitHub does not depend on it.
//! - Seen (DECISION A 「看過正式 / 預覽分開記」): a release and a preview are marked seen apart
//!   ([`Seen`]); in memory only, as before.
//! - No red here (DECISION Q2: red waits for the signed release manifest, U5).

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::Path;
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

/// The page reads the channel / sets it.
pub const CHANNEL: &str = "update_channel";
pub const CHANNEL_SET: &str = "update_channel_set";
pub const CHANNEL_FILE: &str = "update-channel.json";
pub const CHANNEL_SCHEMA: &str = "aib-update-channel/v1";
/// The largest channel file read.
const CHANNEL_MAX: u64 = 4096;

/// The list of the repository's newest releases.
pub fn releases_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases?per_page={PER_PAGE}")
}

/// How many releases the wider list holds. Measured 12-08: 20 rows were 457 KB, under
/// [`BODY_MAX`].
pub const PER_PAGE_WIDE: u32 = 20;

/// The newest [`PER_PAGE_WIDE`] releases, asked only when the newest [`PER_PAGE`] hold no aibd
/// release ([`needs_wider`]): previews and other products' releases (cloud-host) would otherwise
/// hide a newer one. GitHub's own `releases/latest` is no use here: it is the 1.x line's
/// (`v0.1.69` on 12-08), never an `aibd-v` tag.
pub fn wide_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases?per_page={PER_PAGE_WIDE}")
}

/// Which versions light the mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The preview channel when this build is a preview, else the release channel.
    Auto,
    Stable,
    Preview,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Auto => "auto",
            Channel::Stable => "stable",
            Channel::Preview => "preview",
        }
    }

    pub fn from_word(s: &str) -> Option<Channel> {
        match s {
            "auto" => Some(Channel::Auto),
            "stable" => Some(Channel::Stable),
            "preview" => Some(Channel::Preview),
            _ => None,
        }
    }

    /// The channel in force for a build of version `current` (`Stable` or `Preview`).
    pub fn effective(self, current: Option<Ver>) -> Channel {
        match self {
            Channel::Auto if current.is_some_and(|c| c.pre != u64::MAX) => Channel::Preview,
            Channel::Auto => Channel::Stable,
            c => c,
        }
    }
}

/// What a published row is: a release (green) or a preview (yellow).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Stable,
    Preview,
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

/// A published row's kind: a tag without `-preview.N` that GitHub calls no prerelease is a
/// release; a `-preview.N` tag (no `-rc.M`) is a preview; a candidate, or a plain tag GitHub
/// calls a prerelease (the two disagree), is neither and lights nothing.
pub fn kind_of(r: &Value) -> Option<(Ver, &str, &str, Kind)> {
    let (ver, tag, at) = published(r)?;
    let pre = r.get("prerelease").and_then(Value::as_bool)?;
    match (ver.pre != u64::MAX, ver.rc != u64::MAX, pre) {
        (false, _, false) => Some((ver, tag, at, Kind::Stable)),
        (true, false, _) => Some((ver, tag, at, Kind::Preview)),
        _ => None,
    }
}

/// The newest published row of `kind` in `list`: version, tag, when published.
pub fn newest_of(list: &Value, kind: Kind) -> Option<(Ver, String, String)> {
    list.as_array()?
        .iter()
        .filter_map(kind_of)
        .filter(|r| r.3 == kind)
        .map(|(ver, tag, at, _)| (ver, tag.to_owned(), at.to_owned()))
        .max_by(|a, b| a.0.cmp(&b.0))
}

/// Whether the list may hide a newer release: it is full and holds none.
pub fn needs_wider(list: &Value) -> bool {
    list.as_array()
        .is_some_and(|a| a.len() >= PER_PAGE as usize)
        && newest_of(list, Kind::Stable).is_none()
}

/// What the light names for a build of `current` on channel `set`: green for a newer release,
/// else yellow for a newer preview on the preview channel, else none.
pub fn target(current: &str, list: &Value, set: Channel) -> Option<(Ver, String, String, Kind)> {
    let cur = parse(current)?;
    let newer = |k| newest_of(list, k).filter(|(v, _, _)| *v > cur);
    if let Some((v, t, at)) = newer(Kind::Stable) {
        return Some((v, t, at, Kind::Stable));
    }
    if set.effective(Some(cur)) == Channel::Preview {
        if let Some((v, t, at)) = newer(Kind::Preview) {
            return Some((v, t, at, Kind::Preview));
        }
    }
    None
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

/// One kind's newest version for the hover card, or null.
fn part(row: Option<(Ver, String, String)>, cur: Option<Ver>) -> Value {
    match row {
        Some((ver, tag, at)) => json!({
            "latest": tag.strip_prefix(TAG_PREFIX),
            "newer": cur.is_some_and(|c| ver > c),
            "published_at": at,
            "url": release_url(&tag),
        }),
        None => Value::Null,
    }
}

/// What the page is told, from the running version, what was read (or why nothing was) and
/// the channel set. `light` is `green` / `yellow` / `none` ([`target`]); `latest` / `newer` /
/// `published_at` / `url` name the version the light names, else the newest one on the channel
/// (not newer). `preview` is null off the preview channel: a preview is never told there.
pub fn answer(current: &str, got: &Result<Value, String>, checked_at: u64, set: Channel) -> Value {
    let cur = parse(current);
    let eff = set.effective(cur);
    let mut a = json!({
        "current": current, "latest": null, "newer": false, "published_at": null, "url": null,
        "checked_at": checked_at, "error": null,
        "channel": eff.as_str(), "channel_set": set.as_str(),
        "light": "none", "light_version": null, "stable": null, "preview": null,
    });
    let list = match got {
        Ok(l) => l,
        Err(why) => {
            a["error"] = json!(why);
            return a;
        }
    };
    let st = newest_of(list, Kind::Stable);
    let pv = (eff == Channel::Preview)
        .then(|| newest_of(list, Kind::Preview))
        .flatten();
    let on_channel = [st.clone(), pv.clone()]
        .into_iter()
        .flatten()
        .max_by(|x, y| x.0.cmp(&y.0));
    a["stable"] = part(st, cur);
    a["preview"] = part(pv, cur);
    let named = match target(current, list, set) {
        Some((ver, tag, at, kind)) => {
            a["light"] = json!(match kind {
                Kind::Stable => "green",
                Kind::Preview => "yellow",
            });
            a["light_version"] = json!(tag.strip_prefix(TAG_PREFIX));
            Some((ver, tag, at))
        }
        None => on_channel,
    };
    match named {
        Some((ver, tag, at)) => {
            a["latest"] = json!(tag.strip_prefix(TAG_PREFIX));
            a["newer"] = json!(cur.is_some_and(|c| ver > c));
            a["published_at"] = json!(at);
            a["url"] = json!(release_url(&tag));
        }
        None => a["error"] = json!("no_release_found"),
    }
    if cur.is_none() {
        a["error"] = json!("current_version_unreadable");
    }
    a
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

/// One check, blocking: the list as JSON, or a short reason word. When the list may hide a
/// newer release ([`needs_wider`]), the wider list is asked once and used instead; that second
/// ask failing (or not a list) leaves the first list.
pub fn fetch() -> Result<Value, String> {
    let list = ask(&releases_url())?;
    if needs_wider(&list) {
        if let Ok(wide) = ask(&wide_url()) {
            if wide.is_array() {
                return Ok(wide);
            }
        }
    }
    Ok(list)
}

/// One ask, blocking: the answer as JSON, or a short reason word.
fn ask(url: &str) -> Result<Value, String> {
    let Some(curl) = crate::provider_fetch::curl_path() else {
        return Err("no_curl".into());
    };
    // the shared launcher keeps Windows' SystemRoot, which curl.exe's TLS needs (3e53b
    // REVIEW-updcheck M1)
    let out = crate::provider_fetch::curl_command(&curl)
        .args(curl_args(url))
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
    /// When the ask went out (unix seconds), told to the page as `checked_at`.
    checked_at: u64,
    /// GitHub's list as read, or why there is none. The answer is worked out from it on every
    /// call, with the channel in force then.
    got: Result<Value, String>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// The release and the preview the person has seen the mark of, apart; in memory only, so a
/// restart of aibd lights the mark again (no file).
static SEEN_MARKS: Mutex<Seen> = Mutex::new(Seen {
    stable: None,
    preview: None,
});
/// One ask at a time: a second page call waits for the first one's answer instead of starting
/// its own curl or slipping past the 5-minute floor (3e53b REVIEW-updcheck L1).
static ASKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The versions whose mark the person has seen, one per kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub stable: Option<String>,
    pub preview: Option<String>,
}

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

/// The kept answer for the channel set now, when it is still used.
fn kept(force: bool, set: Channel) -> Option<Value> {
    let k = KEPT.lock().ok()?;
    k.as_ref()
        .filter(|k| reuse(k.at.elapsed(), force, k.got.is_err()))
        .map(|k| answer(CURRENT, &k.got, k.checked_at, set))
}

/// `bridge.json` says `"update_check": false`.
fn switched_off() -> bool {
    crate::bridge_cfg::dir().is_some_and(|d| crate::bridge_cfg::switch_off(&d, SWITCH))
}

/// The channel written in `data`: no file, a link, a file over 4096 bytes, another shape or
/// another word is [`Channel::Auto`].
pub fn read_channel(data: &Path) -> Channel {
    let file = data.join(CHANNEL_FILE);
    let Ok(m) = std::fs::symlink_metadata(&file) else {
        return Channel::Auto;
    };
    if !m.is_file() || m.len() > CHANNEL_MAX {
        return Channel::Auto;
    }
    std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["schema"] == CHANNEL_SCHEMA)
        .and_then(|v| v["channel"].as_str().and_then(Channel::from_word))
        .unwrap_or(Channel::Auto)
}

/// Write the channel in `data` (not through a link).
pub fn write_channel(data: &Path, ch: Channel, by: &str, at: u64) -> Result<(), &'static str> {
    let file = data.join(CHANNEL_FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| !m.is_file()) {
        return Err("update_channel_store");
    }
    let body = serde_json::to_vec(
        &json!({"schema": CHANNEL_SCHEMA, "channel": ch.as_str(), "by": by, "at": at}),
    )
    .map_err(|_| "update_channel_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "update_channel_store")
}

/// The channel set now (auto before aibd's data folder is known).
fn channel_now() -> Channel {
    crate::bridge_cfg::dir().map_or(Channel::Auto, |d| read_channel(&d))
}

/// `{type, channel}` of a set body: one of the three words, nothing else taken.
pub fn parse_channel(body: &Value) -> Option<Channel> {
    let o = body.as_object()?;
    if o.keys().any(|k| !matches!(k.as_str(), "type" | "channel")) {
        return None;
    }
    Channel::from_word(o.get("channel")?.as_str()?)
}

/// `answer` with `seen` per kind: `stable.seen` / `preview.seen` say whether that version is
/// the one the person has seen the mark of; the top `seen` is the one the light names (false
/// with no light).
pub fn with_seen(mut a: Value, seen: &Seen) -> Value {
    for (k, s) in [("stable", &seen.stable), ("preview", &seen.preview)] {
        if a[k].is_object() {
            let latest = a[k]["latest"].as_str();
            a[k]["seen"] = json!(latest.is_some() && latest == s.as_deref());
        }
    }
    let top = match a["light"].as_str() {
        Some("green") => a["stable"]["seen"] == true,
        Some("yellow") => a["preview"]["seen"] == true,
        _ => false,
    };
    a["seen"] = json!(top);
    a
}

fn seen_now() -> Seen {
    SEEN_MARKS.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Which mark `version` is, when it may be marked seen: exactly the newest release or the
/// newest preview the answer `a` names.
pub fn seen_kind(version: &str, a: &Value) -> Option<Kind> {
    parse(version)?;
    if a["stable"]["latest"].as_str() == Some(version) {
        return Some(Kind::Stable);
    }
    if a["preview"]["latest"].as_str() == Some(version) {
        return Some(Kind::Preview);
    }
    None
}

/// `{"type":"update_seen","version":…}`: remember in memory that the person saw the mark of
/// `version`, which must be the newest release or preview the last check kept, on the channel
/// in force (`not_the_latest` otherwise); a release and a preview are kept apart.
pub async fn seen_act(body: Value) -> Response {
    if switched_off() {
        return Json(json!({"current": CURRENT, "disabled": true})).into_response();
    }
    let version = body
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let set = channel_now();
    let a = KEPT.lock().ok().and_then(|k| {
        k.as_ref()
            .map(|k| answer(CURRENT, &k.got, k.checked_at, set))
    });
    let Some(kind) = a.as_ref().and_then(|a| seen_kind(version, a)) else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error": "not_the_latest"})),
        )
            .into_response();
    };
    if let Ok(mut s) = SEEN_MARKS.lock() {
        let slot = match kind {
            Kind::Stable => &mut s.stable,
            Kind::Preview => &mut s.preview,
        };
        *slot = Some(version.to_owned());
    }
    Json(json!({"seen": true, "version": version})).into_response()
}

/// Keep `list` as the last check's answer, read now (no network): for the tests of the page's
/// acts in their own process (aeb5c REVIEW-pr960 L1). Nothing in aibd calls it.
#[doc(hidden)]
pub fn keep_list(list: Value) {
    if let Ok(mut k) = KEPT.lock() {
        *k = Some(Kept {
            at: Instant::now(),
            checked_at: now_s(),
            got: Ok(list),
        });
    }
}

/// `{"type":"update_check","force":bool?}`: read only.
pub async fn act(body: Value) -> Response {
    if switched_off() {
        return Json(json!({"current": CURRENT, "disabled": true})).into_response();
    }
    let force = body.get("force").and_then(Value::as_bool) == Some(true);
    // the channel written now, read on every answer (aeb5c REVIEW-pr960 L1: knife UL-K20)
    let in_force = channel_now();
    if let Some(a) = kept(force, in_force) {
        return Json(with_seen(a, &seen_now())).into_response();
    }
    let _one = ASKING.lock().await;
    // a call that waited here finds what the one before it kept
    if let Some(a) = kept(force, in_force) {
        return Json(with_seen(a, &seen_now())).into_response();
    }
    let got = tokio::task::spawn_blocking(fetch)
        .await
        .unwrap_or_else(|_| Err("fetch_failed".into()));
    let checked_at = now_s();
    let a = answer(CURRENT, &got, checked_at, in_force);
    if let Ok(mut k) = KEPT.lock() {
        *k = Some(Kept {
            at: Instant::now(),
            checked_at,
            got,
        });
    }
    Json(with_seen(a, &seen_now())).into_response()
}

/// `{"type":"update_channel"}` reads the channel; `{"type":"update_channel_set","channel":…}`
/// writes it (`auto` / `stable` / `preview`). The caller lets only the built-in page in this
/// pairing reach it; `by` names that page.
pub async fn channel_act(kind: &str, body: Value, by: String) -> Response {
    let cur = parse(CURRENT);
    let say = |set: Channel| {
        json!({"channel_set": set.as_str(), "channel": set.effective(cur).as_str(),
               "choices": ["auto", "stable", "preview"]})
    };
    if kind == CHANNEL {
        return Json(say(channel_now())).into_response();
    }
    let Some(ch) = parse_channel(&body) else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_request",
                        "message": "body must be {type, channel: auto | stable | preview}"})),
        )
            .into_response();
    };
    let Some(data) = crate::bridge_cfg::dir() else {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(json!({"error": "update_channel_off",
                        "message": "aibd has no data folder for the channel here"})),
        )
            .into_response();
    };
    let at = now_s();
    let wrote = tokio::task::spawn_blocking(move || write_channel(&data, ch, &by, at)).await;
    if !matches!(wrote, Ok(Ok(()))) {
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "internal", "message": "the channel could not be written"})),
        )
            .into_response();
    }
    let mut a = say(ch);
    a["done"] = json!(true);
    Json(a).into_response()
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

/// Every published aibd release in `list` newer than `current` that the channel `set` tells
/// ([`kind_of`]: no candidate; a preview on the preview channel only), oldest first, with its
/// notes. `may_be_more`: the list was full and none of it is at or below `current`, so versions
/// between may not be shown.
pub fn compare(current: &str, list: &Value, set: Channel) -> Value {
    let Some(cur) = parse(current) else {
        return json!({"current": current, "error": "current_version_unreadable"});
    };
    let previews = set.effective(Some(cur)) == Channel::Preview;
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
            match kind_of(r)?.3 {
                Kind::Stable => {}
                Kind::Preview if previews => {}
                Kind::Preview => return None,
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
        .and_then(|k| k.as_ref().and_then(|k| k.got.clone().ok()));
    match list {
        Some(l) => {
            let mut a = compare(CURRENT, &l, channel_now());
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
        let a = answer("0.2.0-preview.12", &list, 7, Channel::Auto);
        assert_eq!(a["latest"], "0.2.0-preview.13");
        assert_eq!(a["newer"], true);
        assert_eq!(
            a["url"],
            "https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.13"
        );
        assert_eq!(a["error"], Value::Null);
        let s = a.to_string();
        assert!(!s.contains("evil.example") && !s.contains("onerror"), "{s}");
        assert_eq!(
            answer("0.2.0-preview.13", &list, 7, Channel::Auto)["newer"],
            false
        );
        assert_eq!(
            answer("0.2.0-preview.14", &list, 7, Channel::Auto)["newer"],
            false
        );
    }

    /// UC5: a failed ask, an empty list and an unreadable running version say why and never
    /// claim a newer one.
    #[test]
    fn failures_say_why_and_claim_nothing() {
        let a = answer(
            "0.2.0-preview.12",
            &Err("fetch_failed".into()),
            7,
            Channel::Auto,
        );
        assert_eq!(
            (a["newer"].clone(), a["error"].clone()),
            (json!(false), json!("fetch_failed"))
        );
        let a = answer("0.2.0-preview.12", &Ok(json!([])), 7, Channel::Auto);
        assert_eq!(
            (a["newer"].clone(), a["error"].clone()),
            (json!(false), json!("no_release_found"))
        );
        let list = Ok(json!([rel("aibd-v0.2.0-preview.13", true, false)]));
        let a = answer("dev", &list, 7, Channel::Auto);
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
        let c = compare("0.2.0-preview.12", &list, Channel::Auto);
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

    /// UC11 (Andy 11-30 丙, DECISION-update-lights A): a mark is seen only for the very version
    /// clicked, a release and a preview apart; only the newest release / preview the answer
    /// names can be marked seen.
    #[test]
    fn a_seen_mark_is_for_one_version_per_kind() {
        let list = Ok(json!([
            rel("aibd-v0.2.0", false, false),
            rel("aibd-v0.3.0-preview.2", true, false),
        ]));
        let a = answer("0.2.0-preview.19", &list, 7, Channel::Auto);
        assert_eq!(
            (a["light"].as_str(), a["latest"].as_str()),
            (Some("green"), Some("0.2.0"))
        );
        let none = Seen::default();
        let st = Seen {
            stable: Some("0.2.0".into()),
            preview: None,
        };
        let pv = Seen {
            stable: None,
            preview: Some("0.3.0-preview.2".into()),
        };
        let w = with_seen(a.clone(), &none);
        assert_eq!(
            (
                w["seen"].clone(),
                w["stable"]["seen"].clone(),
                w["preview"]["seen"].clone()
            ),
            (json!(false), json!(false), json!(false))
        );
        let w = with_seen(a.clone(), &pv);
        assert_eq!(
            (w["seen"].clone(), w["preview"]["seen"].clone()),
            (json!(false), json!(true)),
            "seeing the preview does not put out the green light"
        );
        let w = with_seen(a.clone(), &st);
        assert_eq!(
            (w["seen"].clone(), w["stable"]["seen"].clone()),
            (json!(true), json!(true))
        );
        // a newer release than the one seen lights it again
        let old = Seen {
            stable: Some("0.1.9".into()),
            preview: None,
        };
        assert_eq!(with_seen(a.clone(), &old)["seen"], false);
        assert_eq!(
            with_seen(
                json!({"light": "none", "stable": null, "preview": null}),
                &st
            )["seen"],
            false
        );
        assert_eq!(seen_kind("0.2.0", &a), Some(Kind::Stable));
        assert_eq!(seen_kind("0.3.0-preview.2", &a), Some(Kind::Preview));
        assert_eq!(seen_kind("0.3.0-preview.1", &a), None);
        assert_eq!(seen_kind("x", &json!({"stable": {"latest": "x"}})), None);
        // off the preview channel a preview is not told, so it can not be marked either
        let a = answer("0.1.0", &list, 7, Channel::Auto);
        assert_eq!(a["preview"], Value::Null);
        assert_eq!(seen_kind("0.3.0-preview.2", &a), None);
    }

    #[test]
    fn compare_says_when_versions_between_may_be_missing_and_caps_the_total() {
        let mut list = Vec::new();
        for n in 20..27 {
            let mut r = rel(&format!("aibd-v0.2.0-preview.{n}"), true, false);
            r["body"] = json!("y".repeat(NOTE_MAX));
            list.push(r);
        }
        let c = compare("0.2.0-preview.12", &json!(list), Channel::Auto);
        assert_eq!(c["may_be_more"], true, "{}", c["may_be_more"]);
        let total: usize = c["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["notes"].as_str().unwrap().len())
            .sum();
        assert!(total <= NOTES_MAX, "{total}");
        assert_eq!(
            compare("nope", &json!(list), Channel::Auto)["error"],
            "current_version_unreadable"
        );
        let (s, cut) = clean_notes("éé", 3);
        assert_eq!((s.as_str(), cut), ("é", true));
    }

    fn ans(cur: &str, list: &Value, set: Channel) -> (String, Value, Value) {
        let a = answer(cur, &Ok(list.clone()), 7, set);
        (
            a["light"].as_str().unwrap().to_owned(),
            a["light_version"].clone(),
            a,
        )
    }

    /// UL1 (DECISION-update-lights A): green for a newer release, yellow for a newer preview on
    /// the preview channel, green wins; the old fields name what the light names.
    #[test]
    fn the_light_is_green_for_a_release_yellow_for_a_preview() {
        let list = json!([
            rel("aibd-v0.2.0", false, false),
            rel("aibd-v0.2.1-preview.3", true, false),
        ]);
        let (l, v, a) = ans("0.1.0", &list, Channel::Auto);
        assert_eq!((l.as_str(), v), ("green", json!("0.2.0")));
        assert_eq!(
            (a["latest"].clone(), a["newer"].clone()),
            (json!("0.2.0"), json!(true))
        );
        assert_eq!(
            a["url"],
            "https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0"
        );
        assert_eq!(
            (a["channel"].clone(), a["channel_set"].clone()),
            (json!("stable"), json!("auto"))
        );
        // a preview build: the release caught up with it is green (Andy's pv19 → 0.2.0)
        let (l, v, _) = ans("0.2.0-preview.19", &list, Channel::Auto);
        assert_eq!((l.as_str(), v), ("green", json!("0.2.0")));
        // past the release, only the preview is newer: yellow on the preview channel only
        let (l, v, a) = ans("0.2.0", &list, Channel::Preview);
        assert_eq!((l.as_str(), v), ("yellow", json!("0.2.1-preview.3")));
        assert_eq!(a["latest"], "0.2.1-preview.3");
        // the hover card: this very release is not newer, the preview is
        assert_eq!(
            (a["stable"]["newer"].clone(), a["preview"]["newer"].clone()),
            (json!(false), json!(true))
        );
        // both newer on the preview channel: green first
        let (l, v, _) = ans("0.1.0", &list, Channel::Preview);
        assert_eq!((l.as_str(), v), ("green", json!("0.2.0")));
        let (l, _, a) = ans("0.2.0", &list, Channel::Auto);
        assert_eq!(l, "none");
        assert_eq!(
            (
                a["latest"].clone(),
                a["newer"].clone(),
                a["preview"].clone()
            ),
            (json!("0.2.0"), json!(false), Value::Null)
        );
        let (l, _, _) = ans("0.2.1-preview.3", &list, Channel::Preview);
        assert_eq!(l, "none");
    }

    /// UL2: auto is the preview channel on a preview build (Andy's machine sees yellow with no
    /// setting), the release channel on a release; a set channel wins either way.
    #[test]
    fn auto_follows_the_build_and_a_set_channel_wins() {
        let list = json!([rel("aibd-v0.2.0-preview.20", true, false)]);
        assert_eq!(ans("0.2.0-preview.19", &list, Channel::Auto).0, "yellow");
        assert_eq!(ans("0.2.0-preview.19", &list, Channel::Stable).0, "none");
        assert_eq!(ans("0.1.9", &list, Channel::Auto).0, "none");
        assert_eq!(ans("0.1.9", &list, Channel::Preview).0, "yellow");
        let a = ans("0.1.9", &list, Channel::Stable).2;
        assert_eq!(
            (a["error"].clone(), a["preview"].clone()),
            (json!("no_release_found"), Value::Null)
        );
        assert!(!a.to_string().contains("preview.20"), "{a}");
        // a candidate build is on the preview channel too
        assert_eq!(
            Channel::Auto.effective(parse("0.2.0-preview.20-rc.1")),
            Channel::Preview
        );
        assert_eq!(Channel::Auto.effective(None), Channel::Stable);
    }

    /// UL3: a candidate (-rc.M) never lights; a plain tag GitHub calls a prerelease, or a
    /// preview tag GitHub calls a release, is told by its tag (a preview), never as green.
    #[test]
    fn candidates_and_mixed_rows_never_light_green() {
        let rc = json!([rel("aibd-v0.3.0-preview.1-rc.1", true, false)]);
        assert_eq!(ans("0.2.0", &rc, Channel::Preview).0, "none");
        let plain_pre = json!([rel("aibd-v0.3.0", true, false)]);
        assert_eq!(ans("0.2.0", &plain_pre, Channel::Preview).0, "none");
        assert_eq!(kind_of(&plain_pre[0]), None);
        let pv_rel = json!([rel("aibd-v0.3.0-preview.1", false, false)]);
        assert_eq!(ans("0.2.0", &pv_rel, Channel::Stable).0, "none");
        assert_eq!(ans("0.2.0", &pv_rel, Channel::Preview).0, "yellow");
        let bad = json!([{"tag_name": "aibd-v0.3.0", "draft": false, "published_at": "2026-11-29T17:38:30Z"}]);
        assert_eq!(ans("0.2.0", &bad, Channel::Preview).0, "none");
    }

    /// UL4: a failed ask, or an unreadable running version, lights nothing.
    #[test]
    fn no_light_without_an_answer() {
        let a = answer("0.1.0", &Err("fetch_failed:6".into()), 7, Channel::Preview);
        assert_eq!(
            (a["light"].clone(), a["newer"].clone(), a["error"].clone()),
            (json!("none"), json!(false), json!("fetch_failed:6"))
        );
        let list = json!([rel("aibd-v0.2.0", false, false)]);
        let (l, _, a) = ans("dev", &list, Channel::Preview);
        assert_eq!(
            (l.as_str(), a["error"].clone()),
            ("none", json!("current_version_unreadable"))
        );
    }

    /// UL5: a full list without an aibd release asks for the wider list.
    #[test]
    fn a_full_list_without_a_release_asks_for_more() {
        let pv: Vec<Value> = (1..=PER_PAGE)
            .map(|n| rel(&format!("aibd-v0.3.0-preview.{n}"), true, false))
            .collect();
        assert!(needs_wider(&json!(pv)));
        assert!(!needs_wider(&json!(pv[..PER_PAGE as usize - 1])));
        let mut with = pv.clone();
        with[0] = rel("aibd-v0.2.0", false, false);
        assert!(!needs_wider(&json!(with)));
        // a 1.x release (v0.1.x) is not an aibd release: still asks
        with[0] = rel("v0.1.69", false, false);
        assert!(needs_wider(&json!(with)));
        assert!(!needs_wider(&json!({"message": "x"})));
        assert_eq!(
            wide_url(),
            "https://api.github.com/repos/ez2app/ez2-aib/releases?per_page=20"
        );
    }

    /// UL9: GitHub's answer of 12-08 19:4x (tags, prerelease, draft, published_at as read; the
    /// wider list's three 1.x rows): pv17 sees yellow pv18 on auto; pv18 sees nothing; a release
    /// build sees nothing and is told no preview; cloud-host and 1.x tags never count.
    #[test]
    fn the_real_list_of_12_08() {
        let row = |t: &str, pre: bool, at: &str| json!({"tag_name": t, "prerelease": pre, "draft": false, "published_at": at});
        let list = json!([
            row("aibd-v0.2.0-preview.18", true, "2026-12-08T05:53:11Z"),
            row("cloud-host-v0.2.0-preview.17", true, "2026-12-06T14:15:27Z"),
            row("aibd-v0.2.0-preview.17", true, "2026-12-05T22:03:21Z"),
            row("aibd-v0.2.0-preview.16", true, "2026-12-05T12:29:15Z"),
            row("aibd-v0.2.0-preview.15", true, "2026-12-04T02:07:50Z"),
        ]);
        assert!(needs_wider(&list));
        let (l, v, a) = ans("0.2.0-preview.17", &list, Channel::Auto);
        assert_eq!((l.as_str(), v), ("yellow", json!("0.2.0-preview.18")));
        assert_eq!(a["published_at"], "2026-12-08T05:53:11Z");
        assert_eq!(a["stable"], Value::Null);
        assert_eq!(ans("0.2.0-preview.18", &list, Channel::Auto).0, "none");
        let mut wide = list.as_array().unwrap().clone();
        wide.push(row("v0.1.69", false, "2026-11-08T01:47:01Z"));
        wide.push(row("v0.1.68", false, "2026-11-07T00:00:00Z"));
        let (l, _, a) = ans("0.2.0", &json!(wide), Channel::Auto);
        assert_eq!(l, "none");
        assert_eq!(
            (
                a["stable"].clone(),
                a["preview"].clone(),
                a["error"].clone()
            ),
            (Value::Null, Value::Null, json!("no_release_found"))
        );
    }

    /// UL6: the channel file: three words; no file, a link, an oversize file, another shape or
    /// word is auto; a set body takes `type` and `channel` only.
    #[test]
    fn the_channel_file_and_body() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_channel(d.path()), Channel::Auto);
        for ch in [Channel::Stable, Channel::Preview, Channel::Auto] {
            write_channel(d.path(), ch, "page:x", 1).unwrap();
            assert_eq!(read_channel(d.path()), ch);
        }
        let f = d.path().join(CHANNEL_FILE);
        std::fs::write(
            &f,
            br#"{"schema":"aib-update-channel/v1","channel":"beta"}"#,
        )
        .unwrap();
        assert_eq!(read_channel(d.path()), Channel::Auto);
        std::fs::write(&f, br#"{"schema":"x","channel":"preview"}"#).unwrap();
        assert_eq!(read_channel(d.path()), Channel::Auto);
        let mut big = br#"{"schema":"aib-update-channel/v1","channel":"preview","pad":""#.to_vec();
        big.extend(std::iter::repeat_n(b'x', CHANNEL_MAX as usize));
        big.extend(br#""}"#);
        std::fs::write(&f, &big).unwrap();
        assert_eq!(read_channel(d.path()), Channel::Auto);
        std::fs::write(
            &f,
            br#"{"schema":"aib-update-channel/v1","channel":"preview"}"#,
        )
        .unwrap();
        assert_eq!(read_channel(d.path()), Channel::Preview);
        assert_eq!(
            parse_channel(&json!({"type": "update_channel_set", "channel": "stable"})),
            Some(Channel::Stable)
        );
        assert_eq!(parse_channel(&json!({"channel": "beta"})), None);
        assert_eq!(parse_channel(&json!({"channel": "stable", "x": 1})), None);
        assert_eq!(parse_channel(&json!({"channel": 1})), None);
        #[cfg(unix)]
        {
            let real = d.path().join("real.json");
            std::fs::write(
                &real,
                br#"{"schema":"aib-update-channel/v1","channel":"preview"}"#,
            )
            .unwrap();
            std::fs::remove_file(&f).unwrap();
            std::os::unix::fs::symlink(&real, &f).unwrap();
            assert_eq!(read_channel(d.path()), Channel::Auto);
        }
    }

    /// UL8: the compare card shows what the channel tells: no preview off the preview channel.
    #[test]
    fn compare_follows_the_channel() {
        let list = json!([
            rel("aibd-v0.2.0", false, false),
            rel("aibd-v0.2.1-preview.1", true, false),
            rel("aibd-v0.2.1-preview.1-rc.1", true, false),
        ]);
        let vs = |set| {
            compare("0.1.0", &list, set)["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["version"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(vs(Channel::Auto), ["0.2.0"]);
        assert_eq!(vs(Channel::Preview), ["0.2.0", "0.2.1-preview.1"]);
    }
}
