//! The bots' output cards (shared bot core plan §11, batch 6): what a bot made (a picture, a
//! page, a design) is first looked at in its own app; only what the person likes comes down.
//!
//! - **The card.** A bot reply lists its outputs in a fixed block ([`OPEN`] … [`CLOSE`], one
//!   per line: `title | https://…` or the address alone, at most [`LINKS_MAX`]). The page draws
//!   the block as a card ([`parse`] here and its twin in `ws.js` read it the same way).
//! - **The allow list.** Only an `https` address on one of the bot's
//!   [`super::caps::Cap::artifact_hosts`] becomes a button ([`allowed`]); any other address
//!   stays plain text. aibd reads the post again for every press, so the page never hands it
//!   an address to open.
//! - **「在 Claude 打開」.** aibd checks the address and gives it back; the page opens it, so
//!   the system hands it to the native app where one is installed.
//! - **「下載成 html」.** Only on a press: aibd writes the bot a letter (through its usual
//!   queue and limits, [`ask_text`]) asking for one standalone `.html` at
//!   `artifacts/<name>` on the seat's branch of the private sync repository (§10). The text
//!   sync's pass brings it down ([`pull`], only names asked for, at most [`FILE_MAX`]) into
//!   the seat's folder under 「Bot 成品」, beside the library, and never writes over a file.
//! - **After it is down.** 「在 aib 預覽」: a ticket ([`ticket_for`], [`TICKET_SECS`]) for
//!   [`read`], which serves the file with a policy that sandboxes it (no same origin, no
//!   script, nothing loaded from the network: [`PREVIEW_CSP`]); 「用瀏覽器打開」 and
//!   「在 Finder 顯示」 run on this computer ([`open_file`], [`reveal`]).
//!
//! Acts, from the built-in page in this pairing only ([`crate::seat_input`] checks):
//! `bot_artifacts {seat}` (what was asked and what is down) and
//! `bot_artifact_go {seat, post, n, how}`, `how` one of [`HOWS`].

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest as _;

use crate::api::AppState;
use crate::pr_api::{Request, Token, Wire, API};

/// The block a reply lists its outputs in.
pub const OPEN: &str = "【成品】";
pub const CLOSE: &str = "【/成品】";
/// The most outputs read from one reply.
pub const LINKS_MAX: usize = 8;
/// The longest address taken.
pub const URL_MAX: usize = 300;
/// The longest title kept (characters).
pub const TITLE_MAX: usize = 80;

/// What the page asks: what was asked and what is down.
pub const LIST: &str = "bot_artifacts";
/// A press on a card.
pub const GO: &str = "bot_artifact_go";
/// The presses: open in the bot's app, ask for the html, preview it, open it in the browser,
/// show it in the file manager.
pub const HOWS: [&str; 5] = ["open", "html", "preview", "browser", "reveal"];

/// The folder beside the library the downloads land in, one folder per seat.
pub const FOLDER_NAME: &str = "Bot 成品";
/// Where the bot puts the html on its branch.
pub const REPO_DIR: &str = "artifacts/";
/// The largest html taken.
pub const FILE_MAX: u64 = 8 * 1024 * 1024;
/// `<data>/bot-artifacts.json`: what was asked.
pub const STATE_FILE: &str = "bot-artifacts.json";
/// A request still looked for this long (7 days).
pub const ASK_KEEP_SECS: i64 = 7 * 24 * 3600;
/// A second letter for the same output only after this long.
pub const ASK_AGAIN_SECS: i64 = 30 * 60;
/// The most requests kept per seat (the oldest go).
pub const ASKS_MAX: usize = 200;
/// How long a preview ticket opens its file (once).
pub const TICKET_SECS: u64 = 10 * 60;
/// The preview's policy: a sandbox (an opaque origin, no script, no form, no popup), nothing
/// fetched from anywhere, its own styles and inlined pictures only; framed by aibd's pages only.
pub const PREVIEW_CSP: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline' data:; \
img-src data:; font-src data:; media-src data:; base-uri 'none'; form-action 'none'; \
frame-ancestors 'self'";
/// The route the preview is read from.
pub const ROUTE_PREFIX: &str = "/api/v1/bot-art/";

/// One output listed in a reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub title: String,
    pub url: String,
}

fn clean_title(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control())
        .take(TITLE_MAX)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The outputs a reply lists, in order: every [`OPEN`] … [`CLOSE`] block, one per line
/// (`title | address`, `title ｜ address` or the address alone). A line with no `https://`
/// address is skipped; at most [`LINKS_MAX`].
pub fn parse(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find(OPEN) {
        let after = &rest[a + OPEN.len()..];
        let Some(b) = after.find(CLOSE) else {
            break;
        };
        for line in after[..b].lines() {
            let line = line.trim();
            let (title, url) = match line.rfind(['|', '｜']) {
                Some(i) => {
                    let sep = line[i..].chars().next().map_or(1, char::len_utf8);
                    (line[..i].trim(), line[i + sep..].trim())
                }
                None => ("", line),
            };
            if !url.starts_with("https://") || url.contains(char::is_whitespace) {
                continue;
            }
            out.push(Link {
                title: clean_title(title),
                url: url.to_owned(),
            });
            if out.len() >= LINKS_MAX {
                return out;
            }
        }
        rest = &after[b + CLOSE.len()..];
    }
    out
}

/// Whether `url` may become a button for a bot whose allow list is `hosts`: `https`, plain
/// letters only (no `@`, port, `%`, `\`, `..`, quote or space), its host one of the list's
/// and its path under that entry's path.
pub fn allowed(url: &str, hosts: &[&str]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if url.len() > URL_MAX
        || !url.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'/' | b'.' | b'-' | b'_' | b'~' | b'?' | b'=' | b'&' | b'#' | b':'
                )
        })
        || url.contains("..")
    {
        return false;
    }
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    if host.contains(':') {
        return false;
    }
    hosts.iter().any(|entry| {
        let (h, p) = entry.split_once('/').unwrap_or((entry, ""));
        host.eq_ignore_ascii_case(h) && path.starts_with(p) && path.len() > p.len()
    })
}

/// The file name an output's html is kept as: the first 12 hex of its address's SHA-256.
pub fn name_of(url: &str) -> String {
    let d = sha2::Sha256::digest(url.as_bytes());
    let hex: String = d.iter().take(6).map(|x| format!("{x:02x}")).collect();
    format!("{hex}.html")
}

/// Whether `name` is one [`name_of`] makes.
pub fn name_ok(name: &str) -> bool {
    name.strip_suffix(".html").is_some_and(|h| {
        h.len() == 12
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The letter that asks the bot for the html of `link` (the seat's branch is `branch`).
pub fn ask_text(link: &Link, name: &str, branch: &str) -> String {
    let what = if link.title.is_empty() {
        link.url.clone()
    } else {
        format!("{} {}", link.title, link.url)
    };
    format!(
        "【aibd 請求：下載成 html】\n請把這份成品交成一個獨立的 .html 檔：\n成品：{what}\n\
         - 樣式、圖片盡量內嵌在檔案裡（或用同資料夾的相對路徑），不要綁任何網站的子網域\n\
         - 放進第二大腦同步用的私人 repo，分支 {branch}，路徑 {REPO_DIR}{name}\n\
         - 檔案最大 8 MB\n\
         - 放好之後回一句「已放好 {name}」"
    )
}

/// One request: which reply asked for it and when it was asked and taken.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub url: String,
    pub post: String,
    pub n: usize,
    pub asked: i64,
    /// When it came down (0 = not yet).
    #[serde(default)]
    pub got: i64,
}

/// `<data>/bot-artifacts.json`: seat → name → request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)]
    pub seats: BTreeMap<String, BTreeMap<String, Asked>>,
}

static STATE_LOCK: Mutex<()> = Mutex::new(());

impl State {
    pub fn load(data_dir: &Path) -> State {
        std::fs::read(data_dir.join(STATE_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let f = data_dir.join(STATE_FILE);
        let tmp = data_dir.join(format!("{STATE_FILE}.tmp"));
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &f).map_err(|e| e.to_string())
    }

    /// Requests not taken yet and asked within [`ASK_KEEP_SECS`]: (seat, name).
    pub fn wanted(&self, now: i64) -> Vec<(String, String)> {
        self.seats
            .iter()
            .flat_map(|(seat, m)| {
                m.iter()
                    .filter(|(_, a)| a.got == 0 && now - a.asked < ASK_KEEP_SECS)
                    .map(move |(name, _)| (seat.clone(), name.clone()))
            })
            .collect()
    }

    /// Keeps `a` as `name`'s request for `seat`; past [`ASKS_MAX`] the oldest go.
    pub fn put(&mut self, seat: &str, name: &str, a: Asked) {
        let m = self.seats.entry(seat.to_owned()).or_default();
        m.insert(name.to_owned(), a);
        while m.len() > ASKS_MAX {
            let Some(oldest) = m
                .iter()
                .min_by_key(|(_, a)| a.asked)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            m.remove(&oldest);
        }
    }
}

/// Whether any request waits (the sync's pass runs for it even with no brain bound).
pub fn any_wanted(data_dir: &Path, now: i64) -> bool {
    !State::load(data_dir).wanted(now).is_empty()
}

/// The downloads' folder: beside the library; none when there is no library.
pub fn root() -> Option<PathBuf> {
    crate::brain_note::library()
        .ok()?
        .parent()
        .map(|p| p.join(FOLDER_NAME))
}

/// A seat's folder under `root`, made (private) when missing; none for a seat id that is no
/// plain name or a link or file in the way.
pub fn seat_folder(root: &Path, seat: &str) -> Option<PathBuf> {
    crate::duet_attach::folder_under(root, seat)
}

/// Whether `bytes` look like an html page (a `<` first, after a byte order mark and spaces).
pub fn looks_html(bytes: &[u8]) -> bool {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    b.iter()
        .find(|c| !c.is_ascii_whitespace())
        .is_some_and(|c| *c == b'<')
}

fn get(url: String) -> Request {
    Request {
        method: "GET",
        url,
        body: None,
    }
}

fn b64(text: &str) -> Option<Vec<u8>> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(t).ok()
}

/// One file from the seat's branch: `Ok(None)` when it is not there yet.
fn fetch(
    wire: &dyn Wire,
    token: &Token,
    slug: &str,
    seat: &str,
    name: &str,
) -> Result<Option<Vec<u8>>, &'static str> {
    let branch = super::sync::branch_of(seat);
    let (status, body) = wire.send(
        &get(format!(
            "{API}/repos/{slug}/contents/{REPO_DIR}{name}?ref={branch}"
        )),
        token,
    )?;
    match status {
        200 => {}
        404 => return Ok(None),
        401 => return Err(crate::pr_api::REFUSED),
        403 => return Err(crate::pr_api::NO_ACCESS),
        _ => return Err(crate::pr_api::OTHER),
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| crate::pr_api::OTHER)?;
    if v["type"] != "file" {
        return Ok(None);
    }
    if v["size"].as_u64().is_some_and(|n| n > FILE_MAX) {
        return Err("too_big");
    }
    let inline = v["content"].as_str().unwrap_or("");
    if !inline.is_empty() {
        return b64(inline).map(Some).ok_or(crate::pr_api::OTHER);
    }
    // over 1 MB the contents answer leaves the text out: the blob carries it
    let sha = v["sha"].as_str().ok_or(crate::pr_api::OTHER)?;
    if !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(crate::pr_api::OTHER);
    }
    let (status, body) = wire.send(&get(format!("{API}/repos/{slug}/git/blobs/{sha}")), token)?;
    if status != 200 {
        return Err(crate::pr_api::OTHER);
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| crate::pr_api::OTHER)?;
    if v["size"].as_u64().is_some_and(|n| n > FILE_MAX) {
        return Err("too_big");
    }
    b64(v["content"].as_str().unwrap_or(""))
        .map(Some)
        .ok_or(crate::pr_api::OTHER)
}

/// Writes `bytes` as `name` in `folder` unless a file is there already (never written over).
fn keep(folder: &Path, name: &str, bytes: &[u8]) -> bool {
    let f = folder.join(name);
    if std::fs::symlink_metadata(&f).is_ok() {
        return std::fs::read(&f).is_ok_and(|b| b == bytes);
    }
    std::fs::write(&f, bytes).is_ok()
}

/// Brings down every asked html that is on its seat's branch now, into `root/<seat>/<name>`
/// (the repository was checked to be private by the caller). How many came down.
pub fn pull(
    wire: &dyn Wire,
    token: &Token,
    slug: &str,
    data_dir: &Path,
    root: Option<&Path>,
    now: i64,
) -> usize {
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut state = State::load(data_dir);
    let wanted = state.wanted(now);
    let Some(root) = root.filter(|_| !wanted.is_empty()) else {
        return 0;
    };
    let mut got = 0;
    for (seat, name) in wanted {
        let Ok(Some(bytes)) = fetch(wire, token, slug, &seat, &name) else {
            continue;
        };
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > FILE_MAX || !looks_html(&bytes) {
            continue;
        }
        let Some(folder) = seat_folder(root, &seat) else {
            continue;
        };
        if keep(&folder, &name, &bytes) {
            if let Some(a) = state.seats.get_mut(&seat).and_then(|m| m.get_mut(&name)) {
                a.got = now;
                got += 1;
            }
        }
    }
    if got > 0 {
        let _ = state.save(data_dir);
    }
    got
}

/// The page's list for `seat`: each request, its reply and place, and whether it is down
/// (its file is there).
pub fn list(data_dir: &Path, root: Option<&Path>, seat: &str) -> Value {
    let state = State::load(data_dir);
    let items: Vec<Value> = state
        .seats
        .get(seat)
        .into_iter()
        .flatten()
        .map(|(name, a)| {
            let there = root.is_some_and(|r| r.join(seat).join(name).is_file());
            json!({
                "post": a.post,
                "n": a.n,
                "name": name,
                "asked": a.asked,
                "state": if a.got > 0 && there { "ready" } else if a.got > 0 { "gone" } else { "asked" },
            })
        })
        .collect();
    json!({ "seat": seat, "folder": FOLDER_NAME, "items": items })
}

/// The preview tickets: ticket → (file, until).
static TICKETS: Mutex<Option<HashMap<String, (PathBuf, std::time::Instant)>>> = Mutex::new(None);

/// A ticket that opens `file` through [`read`] for [`TICKET_SECS`].
pub fn ticket_for(file: PathBuf) -> Option<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).ok()?;
    let t: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let now = std::time::Instant::now();
    let mut g = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|_, (_, until)| *until > now);
    m.insert(
        t.clone(),
        (file, now + std::time::Duration::from_secs(TICKET_SECS)),
    );
    Some(t)
}

/// 32 lowercase hex digits.
pub fn ticket_ok(t: &str) -> bool {
    t.len() == 32
        && t.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The file a ticket opens, while it is good; a ticket opens once (taken here), so one seen
/// in a history or a log later opens nothing.
pub fn file_of(ticket: &str) -> Option<PathBuf> {
    take(ticket, std::time::Instant::now())
}

/// [`file_of`] at `now`.
fn take(ticket: &str, now: std::time::Instant) -> Option<PathBuf> {
    if !ticket_ok(ticket) {
        return None;
    }
    let mut g = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    let (f, until) = g.as_mut()?.remove(ticket)?;
    (until > now).then_some(f)
}

/// `GET /api/v1/bot-art/{ticket}`: the html a ticket opens, sandboxed ([`PREVIEW_CSP`]). No
/// bearer (a frame cannot send one): the ticket is the key, random, short-lived and bound to
/// one file. Anything else: 404, the same.
pub async fn read(axum::extract::Path(ticket): axum::extract::Path<String>) -> Response {
    let gone = || {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "bot_art_not_found", "request_id": crate::guard::request_id()})),
        )
            .into_response()
    };
    let Some(file) = file_of(&ticket) else {
        return gone();
    };
    let bytes = tokio::task::spawn_blocking(move || {
        let m = std::fs::symlink_metadata(&file).ok()?;
        (m.is_file() && m.len() <= FILE_MAX)
            .then(|| std::fs::read(&file).ok())
            .flatten()
    })
    .await
    .ok()
    .flatten();
    let Some(bytes) = bytes else {
        return gone();
    };
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(PREVIEW_CSP),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    r
}

/// Opens a downloaded file with this computer's default app for it (a browser for html).
pub fn open_file(f: &Path) -> std::io::Result<()> {
    crate::platform::open_in_browser(&f.to_string_lossy())
}

/// Shows a downloaded file in the file manager: Finder (macOS), Explorer (Windows), its folder
/// (Linux, whichever file manager opens folders).
pub fn reveal(f: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg("-R").arg(f);
        c
    };
    #[cfg(windows)]
    let mut c = {
        let mut c = std::process::Command::new("explorer");
        let mut a = std::ffi::OsString::from("/select,");
        a.push(f.as_os_str());
        c.arg(a);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(f.parent().unwrap_or(f));
        c
    };
    // Explorer answers 1 even when it showed the file: started is enough
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut child| {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        })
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

/// Whether the text sync has a repository (its settings file, or the page's 私人同步 repo).
fn sync_set(st: &AppState, data: &Path) -> bool {
    if matches!(super::sync::Settings::load(data), Ok(Some(_))) {
        return true;
    }
    let dir = crate::registry::data_of(st);
    let Some(table) = crate::plugin_settings::table_of(crate::plugin_settings::BOT_CONNECT) else {
        return false;
    };
    crate::plugin_settings::get(&dir, crate::plugin_settings::BOT_CONNECT, table)
        .ok()
        .and_then(|v| {
            v["values"]["sync_repo"]
                .as_str()
                .map(|r| super::sync::Settings::from_page(Some(r)).is_some())
        })
        .unwrap_or(false)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListBody {
    #[serde(rename = "type")]
    _kind: String,
    seat: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoBody {
    #[serde(rename = "type")]
    _kind: String,
    seat: String,
    post: String,
    n: usize,
    how: String,
}

/// The bot seat `seat` and its row, when it is one.
fn bot_seat(st: &AppState, seat: &str) -> Option<&'static super::caps::Cap> {
    let meta = st.store.seat_meta(seat).ok().flatten()?;
    super::caps::of(&meta.provider).filter(|c| c.wired)
}

/// The `n`th output of the bot's own reply `post` in seat `seat`, with the thread it is in.
fn link_of(st: &AppState, seat: &str, post: &str, n: usize) -> Option<(String, Link)> {
    let row = st.messages.get(post).ok().flatten()?;
    if row.from_key != format!("seat:{seat}") {
        return None;
    }
    let link = parse(row.body.as_deref()?).into_iter().nth(n)?;
    Some((row.thread_id, link))
}

/// The press's output when the bot's allow list has it, read again for every press: an address
/// off the list is text, never a button.
pub fn checked(cap: &super::caps::Cap, link: Link) -> Option<Link> {
    allowed(&link.url, cap.artifact_hosts).then_some(link)
}

/// One of the page's acts (`kind` [`LIST`] or [`GO`]); `sender` is the built-in page's, for the
/// letter 「下載成 html」 writes.
pub async fn act(
    kind: &str,
    st: AppState,
    sender: crate::threads::Sender,
    body: Value,
) -> Response {
    if !plugin_on() {
        return refuse(StatusCode::FORBIDDEN, "plugin_off");
    }
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "bot_unavailable");
    };
    if kind == LIST {
        let Ok(b) = serde_json::from_value::<ListBody>(body) else {
            return refuse(StatusCode::BAD_REQUEST, "body");
        };
        let st2 = st.clone();
        let r = tokio::task::spawn_blocking(move || {
            bot_seat(&st2, &b.seat)?;
            Some(list(&data, root().as_deref(), &b.seat))
        })
        .await;
        return match r {
            Ok(Some(v)) => Json(v).into_response(),
            Ok(None) => refuse(StatusCode::NOT_FOUND, "bot_seat_unknown"),
            Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
    }
    let Ok(b) = serde_json::from_value::<GoBody>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "body");
    };
    if !HOWS.contains(&b.how.as_str()) {
        return refuse(StatusCode::BAD_REQUEST, "body");
    }
    let (st2, seat, post, n) = (st.clone(), b.seat.clone(), b.post.clone(), b.n);
    let found = tokio::task::spawn_blocking(move || {
        let cap = bot_seat(&st2, &seat)?;
        let (thread, link) = link_of(&st2, &seat, &post, n)?;
        Some((cap, thread, link))
    })
    .await
    .ok()
    .flatten();
    let Some((cap, thread, link)) = found else {
        return refuse(StatusCode::NOT_FOUND, "bot_art_not_found");
    };
    let Some(link) = checked(cap, link) else {
        return refuse(StatusCode::FORBIDDEN, "bot_art_not_allowed");
    };
    let name = name_of(&link.url);
    match b.how.as_str() {
        "open" => Json(json!({"url": link.url, "app": cap.app})).into_response(),
        "html" => ask_html(st, sender, data, &b, &thread, &link, &name).await,
        how @ ("preview" | "browser" | "reveal") => {
            let Some(file) = root().map(|r| r.join(&b.seat).join(&name)) else {
                return refuse(StatusCode::NOT_FOUND, "bot_art_not_down");
            };
            let how = how.to_owned();
            let r = tokio::task::spawn_blocking(move || {
                if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
                    return Err("bot_art_not_down");
                }
                match how.as_str() {
                    "preview" => ticket_for(file)
                        .map(|t| json!({"src": format!("{ROUTE_PREFIX}{t}"), "secs": TICKET_SECS}))
                        .ok_or("internal"),
                    "browser" => open_file(&file)
                        .map(|()| json!({"done": true}))
                        .map_err(|_| "bot_art_open_failed"),
                    "reveal" => reveal(&file)
                        .map(|()| json!({"done": true}))
                        .map_err(|_| "bot_art_open_failed"),
                    _ => Err("body"),
                }
            })
            .await;
            match r {
                Ok(Ok(v)) => Json(v).into_response(),
                Ok(Err("bot_art_not_down")) => refuse(StatusCode::NOT_FOUND, "bot_art_not_down"),
                Ok(Err("bot_art_open_failed")) => {
                    refuse(StatusCode::INTERNAL_SERVER_ERROR, "bot_art_open_failed")
                }
                Ok(Err("body")) => refuse(StatusCode::BAD_REQUEST, "body"),
                Ok(Err(_)) | Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            }
        }
        _ => refuse(StatusCode::BAD_REQUEST, "body"),
    }
}

/// 「下載成 html」: the letter to the bot, once per output (again only after
/// [`ASK_AGAIN_SECS`]), through the thread like any line to it.
async fn ask_html(
    st: AppState,
    sender: crate::threads::Sender,
    data: PathBuf,
    b: &GoBody,
    thread: &str,
    link: &Link,
    name: &str,
) -> Response {
    if !super::caps::of(
        &st.store
            .seat_meta(&b.seat)
            .ok()
            .flatten()
            .map(|m| m.provider)
            .unwrap_or_default(),
    )
    .is_some_and(|c| c.via == super::caps::Via::GithubMailbox)
    {
        // only the mailbox bots have a branch in the sync repository
        return refuse(StatusCode::CONFLICT, "bot_art_no_repo");
    }
    let (st2, data2) = (st.clone(), data.clone());
    if !tokio::task::spawn_blocking(move || sync_set(&st2, &data2))
        .await
        .unwrap_or(false)
    {
        return refuse(StatusCode::CONFLICT, "sync_not_set");
    }
    let now = unix_now();
    let before = {
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        State::load(&data)
            .seats
            .get(&b.seat)
            .and_then(|m| m.get(name).cloned())
    };
    if let Some(a) = &before {
        if a.got > 0 && root().is_some_and(|r| r.join(&b.seat).join(name).is_file()) {
            return Json(json!({"state": "ready", "name": name})).into_response();
        }
        if a.got == 0 && now - a.asked < ASK_AGAIN_SECS {
            return Json(json!({"state": "asked", "name": name, "asked": a.asked})).into_response();
        }
    }
    let text = ask_text(link, name, &super::sync::branch_of(&b.seat));
    let letter = json!({
        "type": crate::threads::SEND,
        "thread_id": thread,
        "body": text,
        "to": [b.seat],
        "idem_key": format!("bot-art:{}:{}:{}", b.post, b.n, now / ASK_AGAIN_SECS),
    });
    let r = crate::threads::send_as(st, sender, letter).await;
    if !r.status().is_success() {
        return r;
    }
    let (seat, post, n, url, name2) = (
        b.seat.clone(),
        b.post.clone(),
        b.n,
        link.url.clone(),
        name.to_owned(),
    );
    let kept = tokio::task::spawn_blocking(move || {
        let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = State::load(&data);
        s.put(
            &seat,
            &name2,
            Asked {
                url,
                post,
                n,
                asked: now,
                got: 0,
            },
        );
        s.save(&data).is_ok()
    })
    .await
    .unwrap_or(false);
    if !kept {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "bot_art_state");
    }
    Json(json!({"state": "asked", "name": name, "asked": now})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: &[&str] = &["claude.ai/artifact/", "claude.ai/public/artifacts/"];

    #[test]
    fn a_reply_lists_its_outputs_in_the_block() {
        let t = "看這兩份：\n【成品】\n首頁設計 | https://claude.ai/artifact/abc123\n\
                 https://claude.ai/public/artifacts/def\n不是網址的一行\nhttp://x.example/a\n【/成品】\n結尾";
        let l = parse(t);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].title, "首頁設計");
        assert_eq!(l[0].url, "https://claude.ai/artifact/abc123");
        assert_eq!(l[1].title, "");
        // full-width bar, two blocks, an unclosed block ignored
        let t2 = "【成品】海報 ｜ https://claude.ai/artifact/p1【/成品】中間【成品】\nhttps://claude.ai/artifact/p2\n【/成品】【成品】https://claude.ai/artifact/p3";
        let l2 = parse(t2);
        assert_eq!(
            l2.iter().map(|x| x.url.as_str()).collect::<Vec<_>>(),
            [
                "https://claude.ai/artifact/p1",
                "https://claude.ai/artifact/p2"
            ]
        );
        assert_eq!(l2[0].title, "海報");
        assert!(parse("no block https://claude.ai/artifact/x").is_empty());
    }

    #[test]
    fn at_most_eight_outputs_and_titles_are_cut() {
        let lines: String = (0..12)
            .map(|i| format!("{} | https://claude.ai/artifact/a{i}\n", "長".repeat(200)))
            .collect();
        let l = parse(&format!("{OPEN}\n{lines}{CLOSE}"));
        assert_eq!(l.len(), LINKS_MAX);
        assert_eq!(l[0].title.chars().count(), TITLE_MAX);
    }

    #[test]
    fn only_allow_listed_https_addresses_become_buttons() {
        assert!(allowed("https://claude.ai/artifact/abc-123_X", HOSTS));
        assert!(allowed("https://CLAUDE.ai/public/artifacts/abc", HOSTS));
        for bad in [
            "http://claude.ai/artifact/abc",
            "https://claude.ai/artifact/",
            "https://claude.ai/chat/abc",
            "https://evil.claude.ai/artifact/abc",
            "https://claude.ai.evil.example/artifact/abc",
            "https://claude.ai@evil.example/artifact/abc",
            "https://claude.ai:8443/artifact/abc",
            "https://claude.ai/artifact/../chat/x",
            "https://claude.ai/artifact/%2e%2e/x",
            "https://claude.ai/artifact/a\"onmouseover=x",
            "https://claude.ai/artifact/a b",
            "https://claude.ai/artifact/日本",
            "javascript:alert(1)",
        ] {
            assert!(!allowed(bad, HOSTS), "{bad}");
        }
        assert!(!allowed(
            &format!("https://claude.ai/artifact/{}", "a".repeat(URL_MAX)),
            HOSTS
        ));
        assert!(
            !allowed("https://claude.ai/artifact/abc", &[]),
            "reason: empty_list"
        );
    }

    #[test]
    fn a_press_is_checked_against_its_own_bots_list() {
        let duet = crate::bot::caps::of(crate::bot::DUET).unwrap();
        let grok = crate::bot::caps::of("grokapi").unwrap();
        let ok = Link {
            title: String::new(),
            url: "https://claude.ai/artifact/abc".into(),
        };
        let off = Link {
            title: String::new(),
            url: "https://claude.ai/chat/abc".into(),
        };
        assert_eq!(checked(duet, ok.clone()), Some(ok.clone()));
        assert_eq!(checked(duet, off), None);
        assert_eq!(checked(grok, ok), None, "reason: another_bots_list");
    }

    #[test]
    fn the_preview_path_is_one_ticket_only() {
        let t = "0123456789abcdef0123456789abcdef";
        assert!(crate::guard::bot_art_path(&format!("{ROUTE_PREFIX}{t}")));
        for bad in [
            format!("{ROUTE_PREFIX}{t}/x"),
            format!("{ROUTE_PREFIX}{}", &t[1..]),
            format!("{ROUTE_PREFIX}{t}0"),
            format!("{ROUTE_PREFIX}../act"),
            format!("{ROUTE_PREFIX}"),
            "/api/v1/act".to_owned(),
            format!("/api/v1/bot-arts/{t}"),
        ] {
            assert!(!crate::guard::bot_art_path(&bad), "{bad}");
        }
    }

    #[test]
    fn names_are_twelve_hex_and_html() {
        let n = name_of("https://claude.ai/artifact/abc");
        assert!(name_ok(&n), "{n}");
        assert_eq!(n, name_of("https://claude.ai/artifact/abc"));
        assert_ne!(n, name_of("https://claude.ai/artifact/abd"));
        for bad in [
            "../x.html",
            "ABCDEF012345.html",
            "abc.html",
            "abcdef012345.htm",
        ] {
            assert!(!name_ok(bad), "{bad}");
        }
    }

    #[test]
    fn the_letter_names_the_branch_and_path_only() {
        let link = Link {
            title: "首頁".into(),
            url: "https://claude.ai/artifact/abc".into(),
        };
        let name = name_of(&link.url);
        let t = ask_text(&link, &name, "bot/seat_x");
        assert!(t.contains("分支 bot/seat_x") && t.contains(&format!("artifacts/{name}")));
        assert!(t.contains("首頁 https://claude.ai/artifact/abc") && t.contains("8 MB"));
    }

    #[test]
    fn requests_are_kept_and_the_oldest_go() {
        let mut s = State::default();
        for i in 0..(ASKS_MAX + 5) {
            s.put(
                "seat_a",
                &format!("{i:012x}.html"),
                Asked {
                    asked: i64::try_from(i).unwrap() + 100,
                    ..Asked::default()
                },
            );
        }
        let m = &s.seats["seat_a"];
        assert_eq!(m.len(), ASKS_MAX);
        assert!(!m.contains_key(&format!("{:012x}.html", 0)));
        assert_eq!(s.wanted(200).len(), ASKS_MAX);
        assert!(
            s.wanted(100 + ASK_KEEP_SECS + 1_000).is_empty(),
            "reason: too_old"
        );
    }

    #[test]
    fn html_is_looked_for() {
        assert!(looks_html(b"\xEF\xBB\xBF  \n<!doctype html><p>x"));
        assert!(!looks_html(b"%PDF-1.7"));
        assert!(!looks_html(b""));
    }

    /// GitHub's contents answers, in memory.
    struct Hub(BTreeMap<String, (u16, Vec<u8>)>, Mutex<Vec<String>>);

    impl Wire for Hub {
        fn send(&self, req: &Request, _t: &Token) -> Result<(u16, Vec<u8>), &'static str> {
            self.1.lock().unwrap().push(req.url.clone());
            Ok(self
                .0
                .get(&req.url)
                .cloned()
                .unwrap_or((404, b"{}".to_vec())))
        }
    }

    fn token() -> Token {
        Token::new(b"t0k3n".to_vec()).unwrap()
    }

    #[test]
    fn pull_takes_only_asked_html_and_never_writes_over() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let url = "https://claude.ai/artifact/abc";
        let name = name_of(url);
        let other = name_of("https://claude.ai/artifact/zzz");
        let mut s = State::default();
        for (nm, n) in [(&name, 0), (&other, 1)] {
            s.put(
                "seat_a",
                nm,
                Asked {
                    url: url.into(),
                    post: "p1".into(),
                    n,
                    asked: 1000,
                    got: 0,
                },
            );
        }
        s.save(data.path()).unwrap();
        let html = b"<!doctype html><title>x</title>";
        let enc = base64::engine::general_purpose::STANDARD.encode(html);
        let at = |nm: &str| format!("{API}/repos/o/r/contents/artifacts/{nm}?ref=bot/seat_a");
        let mut m = BTreeMap::new();
        m.insert(
            at(&name),
            (
                200,
                json!({"type": "file", "size": html.len(), "content": enc})
                    .to_string()
                    .into_bytes(),
            ),
        );
        // not html: left there
        let pdf = base64::engine::general_purpose::STANDARD.encode(b"%PDF");
        m.insert(
            at(&other),
            (
                200,
                json!({"type": "file", "size": 4, "content": pdf})
                    .to_string()
                    .into_bytes(),
            ),
        );
        let hub = Hub(m, Mutex::new(Vec::new()));
        assert_eq!(
            pull(&hub, &token(), "o/r", data.path(), Some(root.path()), 2000),
            1
        );
        let f = root.path().join("seat_a").join(&name);
        assert_eq!(std::fs::read(&f).unwrap(), html);
        assert!(!root.path().join("seat_a").join(&other).exists());
        let l = list(data.path(), Some(root.path()), "seat_a");
        let ready: Vec<_> = l["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["state"] == "ready")
            .collect();
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0]["post"], "p1");
        // taken once: the next pass asks only for the one still wanted
        hub.1.lock().unwrap().clear();
        assert_eq!(
            pull(&hub, &token(), "o/r", data.path(), Some(root.path()), 3000),
            0
        );
        assert_eq!(hub.1.lock().unwrap().as_slice(), [at(&other)]);
        // nothing asked: no call at all
        let empty = tempfile::tempdir().unwrap();
        hub.1.lock().unwrap().clear();
        assert_eq!(
            pull(&hub, &token(), "o/r", empty.path(), Some(root.path()), 3000),
            0
        );
        assert!(hub.1.lock().unwrap().is_empty());
    }

    #[test]
    fn a_file_already_there_is_not_written_over() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.html"), b"mine").unwrap();
        assert!(!keep(d.path(), "a.html", b"theirs"));
        assert_eq!(std::fs::read(d.path().join("a.html")).unwrap(), b"mine");
        assert!(keep(d.path(), "a.html", b"mine"));
    }

    #[test]
    fn a_big_file_comes_from_its_blob_and_too_big_is_refused() {
        let html = b"<html>big</html>";
        let enc = base64::engine::general_purpose::STANDARD.encode(html);
        let mut m = BTreeMap::new();
        let at = format!("{API}/repos/o/r/contents/artifacts/x.html?ref=bot/s");
        m.insert(
            at.clone(),
            (
                200,
                json!({"type": "file", "size": 2_000_000, "content": "", "sha": "ab12"})
                    .to_string()
                    .into_bytes(),
            ),
        );
        m.insert(
            format!("{API}/repos/o/r/git/blobs/ab12"),
            (
                200,
                json!({"size": 2_000_000, "content": enc})
                    .to_string()
                    .into_bytes(),
            ),
        );
        let hub = Hub(m, Mutex::new(Vec::new()));
        assert_eq!(
            fetch(&hub, &token(), "o/r", "s", "x.html")
                .unwrap()
                .unwrap(),
            html
        );
        let mut m2 = BTreeMap::new();
        m2.insert(
            at,
            (
                200,
                json!({"type": "file", "size": FILE_MAX + 1, "content": ""})
                    .to_string()
                    .into_bytes(),
            ),
        );
        assert_eq!(
            fetch(
                &Hub(m2, Mutex::new(Vec::new())),
                &token(),
                "o/r",
                "s",
                "x.html"
            ),
            Err("too_big")
        );
    }

    #[test]
    fn a_ticket_opens_one_file_for_a_while() {
        let t = ticket_for(PathBuf::from("/x/y.html")).unwrap();
        assert!(ticket_ok(&t));
        assert_eq!(file_of(&t), Some(PathBuf::from("/x/y.html")));
        assert_eq!(file_of(&t), None, "reason: a_ticket_opens_once");
        assert_eq!(file_of("0".repeat(32).as_str()), None);
        assert_eq!(file_of("../etc"), None);
        assert_ne!(t, ticket_for(PathBuf::from("/x/y.html")).unwrap());
        // past its time it opens nothing
        let late = ticket_for(PathBuf::from("/x/z.html")).unwrap();
        let after = std::time::Instant::now() + std::time::Duration::from_secs(TICKET_SECS + 1);
        assert_eq!(take(&late, after), None, "reason: a_ticket_runs_out");
    }

    #[test]
    fn the_preview_is_sandboxed_and_loads_nothing() {
        assert!(PREVIEW_CSP.starts_with("sandbox;"));
        assert!(PREVIEW_CSP.contains("default-src 'none'"));
        assert!(
            !PREVIEW_CSP.contains("allow-same-origin") && !PREVIEW_CSP.contains("allow-scripts")
        );
        assert!(!PREVIEW_CSP.contains("script-src") && !PREVIEW_CSP.contains("connect-src"));
        assert!(PREVIEW_CSP.contains("frame-ancestors 'self'"));
    }
}
