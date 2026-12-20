//! r41 #13 the aib-brain-lib plugin: where the second-brain library is, chosen by the owner.
//! Andy 12-16 23:5x (9ad07): 「關於 ~/Ez2/Vault 應該要有個外掛，他啟用時要自動掃有沒有 ~/Ez2/Vault
//! 如果沒有可以選擇 1、全電腦掃出適當的、或2、自定新開」. Plan PLAN-r41-13-brain-lib-18992-1217
//! as afb95 passed it (REVIEW-r41-13-brain-lib-plan and appendices 1–3, P1–P4).
//!
//! - Acts, the built-in page in this pairing only, never a preview (403
//!   `preview_no_library_change`), the plugin on: [`STATUS`], [`SCAN`], [`SCAN_STATE`],
//!   [`SCAN_STOP`], [`USE`], [`CREATE`].
//! - A library set or made is the owner's fingerprint, the whole path in the window (80
//!   characters at most, else refused whole), signed: the row in the message library keeps the
//!   signed message ([`message`]) and the key's signature of the ticket's binding. Every read
//!   ([`owner_set`]) checks it again field by field ([`row_verified`]) against the key this aibd
//!   checked at start (never the pin file read again): a row that does not check out is
//!   `owner_set_unverified`, never the default instead.
//! - Places ([`in_range`]): inside this aibd's home, not home itself, not one of (or above)
//!   `~/.ssh`, `~/.gnupg`, `~/Library`, `~/.ez2-aib` and aibd's data folder; at use and create
//!   also not over a folder a seat, a persona or a repo works in. No link on the way from home
//!   (looked at piece by piece from home, home resolved once).
//! - A machine whose owner window signs nothing: only the default; a row that does not check
//!   out is cleared with the password window, or with no window where there is none
//!   (appendix 3), said in the event.
//! - Residual (afb95, written as it is): a seat runs as the same user and can write the row
//!   back to one the owner signed before, or delete it (the default again); both are checked
//!   against the places again. The signature is as strong as owner_ok's pin chain.

use crate::api::AppState;
use crate::owner_ok::Ask;
use aib_store::brain_library::BrainLibraryRow;
use aib_store::MessageDb;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The built-in plugin's name (its switch; b58db's card).
pub const PLUGIN: &str = "aib-brain-lib";
pub const STATUS: &str = "brain_lib_status";
pub const SCAN: &str = "brain_lib_scan";
pub const SCAN_STATE: &str = "brain_lib_scan_state";
pub const SCAN_STOP: &str = "brain_lib_scan_stop";
pub const USE: &str = "brain_lib_use";
pub const CREATE: &str = "brain_lib_create";
/// The owner operation for every change of the library (use, create, back to the default).
pub const OP_SET: &str = "brain.library_set";
/// The signed message's first line.
pub const MSG_PREFIX: &str = "ez2-brain-lib-v1";
pub const PREVIEW_REFUSED: &str = "preview_no_library_change";
/// The window's words: a library chosen, made, or the default again.
pub const WINDOW_USE: &str = "第二大腦庫改成 ";
pub const WINDOW_CREATE: &str = "新開第二大腦庫 ";
pub const WINDOW_DEFAULT: &str = "第二大腦庫回到預設 ~/Ez2/Vault";
pub const WINDOW_CLEAR_UNVERIFIED: &str = "清除這台驗不過的第二大腦庫設定，回到預設 ~/Ez2/Vault";
/// The folders under home a library is never in nor above (with aibd's data folder).
pub const FIXED_UNDER_HOME: [&str; 4] = [".ssh", ".gnupg", "Library", ".ez2-aib"];
/// An index file read at most this long.
pub const INDEX_MAX: u64 = 16 * 1024 * 1024;
pub const INDEX_FILES: [&str; 2] = ["folder-id-index.json", "route-key-index.json"];
/// Requests asked and not yet done, kept at most.
const PENDING_MAX: usize = 8;

/// The message library and aibd's data folder, set at start ([`init`]; the last start wins, as
/// a test may start more than one aibd in a process).
static HELD: Mutex<Option<(Arc<MessageDb>, PathBuf)>> = Mutex::new(None);

/// At start: where the row is read from, and aibd's data folder.
pub fn init(db: Arc<MessageDb>, data: PathBuf) {
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some((db, data));
}

fn held() -> Option<(Arc<MessageDb>, PathBuf)> {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// This aibd's own home (`HOME`, else `USERPROFILE`; never a seat's), as the library's
/// default is found ([`crate::registry::brain_root`]).
pub fn home_of(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let abs = |h: &String| Path::new(h).is_absolute();
    lookup("HOME")
        .filter(abs)
        .or_else(|| lookup("USERPROFILE").filter(abs))
        .map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    home_of(|k| std::env::var(k).ok())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Lower-case hex only, whole bytes.
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2)
        || !s
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// What the owner signs for a library: the path's own bytes (hex), when, the event, and the
/// key this aibd signs with (afb95 appendix 1).
pub fn message(path: &[u8], set_at: i64, event_id: &str, aibd_id: &str) -> Vec<u8> {
    format!(
        "{MSG_PREFIX}\n{OP_SET}\n{}\n{set_at}\n{event_id}\n{aibd_id}\n",
        hex(path)
    )
    .into_bytes()
}

/// The window's one line for `path`.
pub fn window(words: &str, path: &str) -> String {
    format!("{words}{path}")
}

pub fn ask_of(resource: String, params: Vec<u8>, by: String) -> Ask {
    Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_SET,
        resource,
        params,
        by,
    }
}

/// Whether the row is the owner's, here and now (afb95 appendix 1 V1): the message's first
/// line and operation as written, the path it names the row's own bytes, the time and the
/// event the row's, the key the one this aibd signs with (`key_sha`), the window one of the two
/// a library is set with for that path, and `verify` saying the key signed the ticket's binding
/// of all that. Anything else: no.
pub fn row_verified(
    row: &BrainLibraryRow,
    key_sha: Option<&str>,
    verify: &dyn Fn(&[u8], &[u8]) -> bool,
) -> bool {
    let Some(key) = key_sha else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&row.params) else {
        return false;
    };
    let l: Vec<&str> = text.split('\n').collect();
    if l.len() != 7 || !l[6].is_empty() {
        return false;
    }
    if l[0] != MSG_PREFIX || l[1] != OP_SET {
        return false;
    }
    if row.path.is_empty() || unhex(l[2]).as_deref() != Some(row.path.as_slice()) {
        return false;
    }
    if l[3] != row.set_at.to_string() || l[4] != row.event_id || l[5] != key {
        return false;
    }
    let Ok(p) = std::str::from_utf8(&row.path) else {
        return false;
    };
    if row.resource != window(WINDOW_USE, p) && row.resource != window(WINDOW_CREATE, p) {
        return false;
    }
    let ask = ask_of(row.resource.clone(), row.params.clone(), row.by_key.clone());
    verify(&crate::owner_ok::binding(&row.ticket, &ask), &row.sig)
}

/// Whether `a` is `b` or inside it, piece by piece (letters of either case alike on Windows).
fn same_or_inside(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        low(a).starts_with(low(b))
    }
    #[cfg(not(windows))]
    {
        a.starts_with(b)
    }
}

/// The places a library may be (afb95 M1, P3): `p` absolute with no `.` or `..`, inside
/// `home` (resolved) and not home itself, not one of [`FIXED_UNDER_HOME`] or aibd's `data`
/// folder nor above one, and not over (or under) any of `more` (the folders seats, personas
/// and repos work in, given at use and create only).
pub fn in_range(home: &Path, data: &Path, p: &Path, more: &[PathBuf]) -> Result<(), &'static str> {
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
    {
        return Err("library_path_bad");
    }
    if !same_or_inside(p, home) {
        return Err("library_outside_home");
    }
    if same_or_inside(home, p) {
        return Err("library_is_home");
    }
    let fixed = FIXED_UNDER_HOME.iter().map(|n| home.join(n));
    let data_too = [data.to_path_buf(), resolved(data)];
    for q in fixed.chain(data_too).chain(more.iter().cloned()) {
        if same_or_inside(p, &q) || same_or_inside(&q, p) {
            return Err("library_protected");
        }
    }
    Ok(())
}

fn resolved(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// What the last piece must be ([`walked`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// A folder this user owns (use).
    Folder,
    /// Nothing yet (create); folders above it may be missing too.
    Absent,
}

/// `p` looked at piece by piece from `home` (P4: home resolved once by the caller, nothing above
/// it looked at), no piece a link: `library_path_link`; the last piece as `last` says.
pub fn walked(home: &Path, p: &Path, last: Last) -> Result<(), &'static str> {
    let rel = p.strip_prefix(home).map_err(|_| "library_outside_home")?;
    let pieces: Vec<Component> = rel.components().collect();
    let mut at = home.to_path_buf();
    for (i, c) in pieces.iter().enumerate() {
        let Component::Normal(name) = c else {
            return Err("library_path_bad");
        };
        at.push(name);
        let is_last = i + 1 == pieces.len();
        let m = match std::fs::symlink_metadata(&at) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return match last {
                    Last::Absent => Ok(()),
                    Last::Folder => Err("library_missing"),
                };
            }
            Err(_) => return Err("library_unreadable"),
        };
        if m.file_type().is_symlink() {
            return Err("library_path_link");
        }
        if is_last && last == Last::Absent {
            return Err("library_exists");
        }
        if !m.is_dir() {
            return Err("library_not_folder");
        }
    }
    if last == Last::Folder {
        crate::registry::root_checked(p).map_err(|w| match w {
            "root_not_owned" => "library_not_owned",
            "root_is_link" => "library_path_link",
            _ => "library_unreadable",
        })?;
    }
    Ok(())
}

/// The path the page typed as the library would be: `~` or `~/…` under home, else absolute; a
/// path under home as typed is put under home resolved (so a home reached through a link, as
/// `/var` on macOS, compares), and is what the window shows and the owner signs.
pub fn resolve(home_raw: &Path, typed: &str) -> Result<PathBuf, &'static str> {
    let home = std::fs::canonicalize(home_raw).map_err(|_| "library_home_unreadable")?;
    let p = if typed == "~" {
        home.clone()
    } else if let Some(rest) = typed.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(typed)
    };
    if !p.is_absolute() {
        return Err("library_path_bad");
    }
    for h in [home_raw, home.as_path()] {
        if let Ok(rest) = p.strip_prefix(h) {
            return Ok(home.join(rest));
        }
    }
    Ok(p)
}

/// The window can say `path` as it is (afb95 #13 extras): no character the window drops, no
/// piece it would hide as a sha; else refused (`library_path_unshowable`), never changed.
pub fn showable(path: &str) -> bool {
    crate::owner_ok::clean_resource(path) == path && crate::sha_hide::no_sha(path) == path
}

fn path_of(bytes: &[u8]) -> Result<PathBuf, &'static str> {
    std::str::from_utf8(bytes)
        .map(PathBuf::from)
        .map_err(|_| "owner_set_unverified")
}

/// The library the owner set, checked again at each read: none without a row; else the path,
/// or why not (the row unreadable, not the owner's here, or not a place a library may be).
pub fn owner_set() -> Option<Result<PathBuf, &'static str>> {
    let (db, data) = held()?;
    let row = match db.brain_library() {
        Ok(Some(r)) => r,
        Ok(None) => return None,
        Err(_) => return Some(Err("owner_set_unreadable")),
    };
    Some(row_checked(&row, &data))
}

fn row_checked(row: &BrainLibraryRow, data: &Path) -> Result<PathBuf, &'static str> {
    let key = crate::owner_ok::key_sha();
    if !row_verified(row, key.as_deref(), &crate::owner_ok::verify) {
        return Err("owner_set_unverified");
    }
    let p = path_of(&row.path)?;
    let h = home().ok_or("no_home")?;
    let h = std::fs::canonicalize(&h).map_err(|_| "library_home_unreadable")?;
    // P3: read with the fixed places only; a seat working in the library does not unset it
    in_range(&h, data, &p, &[])?;
    walked(&h, &p, Last::Folder)?;
    Ok(p)
}

/// How the owner is asked on this machine: the key's window, a window with no key (a
/// password), or nothing.
pub fn confirm_word() -> &'static str {
    if crate::owner_ok::can_sign() {
        "fingerprint"
    } else if crate::owner_ok::available() {
        "password"
    } else {
        "none"
    }
}

/// An index under `root` (`.ez2/index`), read without following a link: how many brains the
/// brain list would use ([`crate::registry::index_brains`]: active, with a route key, once per
/// route key, inside the library), its `generatedAt`, the two files' bytes. `None`: not a library.
pub fn index_at(root: &Path) -> Option<(usize, Option<String>, u64)> {
    let dir = root.join(".ez2").join("index");
    let mut bytes = 0u64;
    let mut v: Option<Value> = None;
    for (i, name) in INDEX_FILES.iter().enumerate() {
        let Some(b) = read_plain(&dir.join(name)) else {
            continue;
        };
        bytes += b.len() as u64;
        if i == 0 {
            v = serde_json::from_slice(&b).ok();
        }
    }
    let v = v?;
    let brains = crate::registry::index_brains(&v)?.len();
    let at = v
        .get("generatedAt")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some((brains, at, bytes))
}

/// A plain file's bytes (not a link, at most [`INDEX_MAX`]), every piece below `.ez2` checked
/// not to be a link first.
pub(crate) fn read_plain(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    for a in [p.parent()?.parent()?, p.parent()?, p] {
        if std::fs::symlink_metadata(a).ok()?.file_type().is_symlink() {
            return None;
        }
    }
    let f = open_nofollow(p)?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    f.take(INDEX_MAX + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= INDEX_MAX).then_some(b)
}

#[cfg(unix)]
fn open_nofollow(p: &Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(p)
        .ok()
}

#[cfg(not(unix))]
fn open_nofollow(p: &Path) -> Option<std::fs::File> {
    std::fs::File::open(p).ok()
}

/// The status the page shows (V3): the path in use, where it came from, when it was set,
/// whether it checks out, and how the owner is asked here.
pub fn status_now() -> Value {
    let row = held().map(|(db, data)| (db.brain_library(), data));
    let (source, set_at, row_path, verdict) = match &row {
        Some((Ok(Some(r)), data)) => (
            "owner_set",
            Some(r.set_at),
            Some(String::from_utf8_lossy(&r.path).into_owned()),
            Some(row_checked(r, data)),
        ),
        Some((Err(_), _)) => ("owner_set", None, None, Some(Err("owner_set_unreadable"))),
        _ => ("default", None, None, None),
    };
    let root = crate::registry::brain_root_from(verdict.clone(), |k| std::env::var(k).ok());
    let default_path = home().map(|h| {
        crate::registry::LIBRARY_DEFAULT
            .iter()
            .fold(h, |p, s| p.join(s))
            .to_string_lossy()
            .into_owned()
    });
    let (ok, why, path, brains, updated_at) = match &root {
        crate::registry::BrainRoot::At(_, p) => match index_at(p) {
            Some((n, at, _)) => (
                true,
                None,
                Some(p.to_string_lossy().into_owned()),
                Some(n),
                at,
            ),
            None => (
                false,
                Some("not_vault"),
                Some(p.to_string_lossy().into_owned()),
                None,
                None,
            ),
        },
        crate::registry::BrainRoot::Unset => (false, Some("no_home"), None, None, None),
        crate::registry::BrainRoot::Unusable(w) => (
            false,
            Some(status_why(w)),
            row_path.clone().or_else(|| default_path.clone()),
            None,
            None,
        ),
    };
    let verified = !matches!(
        &verdict,
        Some(Err("owner_set_unverified" | "owner_set_unreadable"))
    );
    json!({
        "path": path, "source": source, "ok": ok, "why": why, "brains": brains,
        "updated_at": updated_at, "set_at": set_at, "verified": verified,
        "can_sign": crate::owner_ok::can_sign(), "confirm": confirm_word(),
        "default_path": default_path,
    })
}

/// The page's words for why a library is not one to use.
fn status_why(w: &'static str) -> &'static str {
    match w {
        "default_missing" | "root_missing" | "library_missing" => "missing",
        "root_is_link" | "library_path_link" => "link",
        "root_not_folder" | "library_not_folder" => "not_dir",
        "root_not_owned" | "library_not_owned" => "not_owner",
        "root_unreadable" | "library_unreadable" => "unreadable",
        other => other,
    }
}

fn refuse(status: StatusCode, code: &'static str, message: &str) -> Response {
    let mut r = (
        status,
        Json(json!({ "code": code, "reason": code, "message": message,
            "request_id": crate::guard::request_id() })),
    )
        .into_response();
    r.extensions_mut().insert(crate::guard::LoggedCode(code));
    r
}

fn refused(code: &'static str) -> Response {
    let status = match code {
        "library_exists" | "window_too_long" | "request_unknown" | "library_set_verified" => {
            StatusCode::CONFLICT
        }
        "owner_cannot_sign" | "plugin_off" | PREVIEW_REFUSED => StatusCode::FORBIDDEN,
        "internal" | "owner_set_unreadable" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    refuse(status, code, "the library was not changed")
}

/// Whether the plugin is on (its switch in this aibd's home).
pub fn plugin_on() -> bool {
    crate::plugins_page::home_now().is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN))
}

/// What every act checks first: not a preview, the plugin on.
fn gate() -> Result<(), &'static str> {
    if crate::preview::is_preview() {
        return Err(PREVIEW_REFUSED);
    }
    if !plugin_on() {
        return Err("plugin_off");
    }
    Ok(())
}

/// One of the plugin's acts (`kind` from the page's match), for the built-in page `by`.
pub async fn act(kind: &str, st: AppState, body: Value, by: String) -> Response {
    match kind {
        STATUS => status_act().await,
        SCAN => scan_act(st, body).await,
        SCAN_STATE => scan_state_act(body).await,
        SCAN_STOP => scan_stop_act(body).await,
        USE => use_act(st, body, by).await,
        CREATE => create_act(st, body, by).await,
        _ => refused("body"),
    }
}

/// `brain_lib_status {}`.
pub async fn status_act() -> Response {
    if !plugin_on() {
        return refused("plugin_off");
    }
    match tokio::task::spawn_blocking(status_now).await {
        Ok(v) => Json(v).into_response(),
        Err(_) => refused("internal"),
    }
}

/// A library request asked and not yet done: what the window was asked for, so the act sent
/// again with its ticket is the very same ask.
#[derive(Clone)]
struct Pending {
    ticket: String,
    kind: &'static str,
    path: String,
    resource: String,
    params: Vec<u8>,
    set_at: i64,
    event_id: String,
    by: String,
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn pending_take(ticket: &str, kind: &str, path: &str) -> Option<Pending> {
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|p| p.ticket == ticket && p.kind == kind && p.path == path)
        .cloned()
}

fn pending_done(ticket: &str) {
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| p.ticket != ticket);
}

fn pending_add(p: Pending) {
    let mut v = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    v.push(p);
    let over = v.len().saturating_sub(PENDING_MAX);
    v.drain(..over);
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The body of `brain_lib_use` / `brain_lib_create`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SetBody {
    #[serde(rename = "type")]
    _kind: String,
    path: Option<String>,
    #[serde(default)]
    ticket: Option<String>,
}

/// `brain_lib_use {path|null, ticket?}` for the built-in page `by`.
pub async fn use_act(st: AppState, body: Value, by: String) -> Response {
    set_act(st, body, by, USE).await
}

/// `brain_lib_create {path, ticket?}` for the built-in page `by`.
pub async fn create_act(st: AppState, body: Value, by: String) -> Response {
    set_act(st, body, by, CREATE).await
}

async fn set_act(st: AppState, body: Value, by: String, kind: &'static str) -> Response {
    if let Err(w) = gate() {
        return refused(w);
    }
    let Ok(req) = serde_json::from_value::<SetBody>(body) else {
        return refused("body");
    };
    let Some(typed) = req.path else {
        if kind == CREATE {
            return refused("body");
        }
        return clear(st, req.ticket, by).await;
    };
    if !crate::owner_ok::can_sign() {
        return refused("owner_cannot_sign");
    }
    let Some(h) = home() else {
        return refused("no_home");
    };
    let last = if kind == CREATE {
        Last::Absent
    } else {
        Last::Folder
    };
    let st2 = st.clone();
    let checked = tokio::task::spawn_blocking(move || -> Result<PathBuf, &'static str> {
        let p = resolve(&h, &typed)?;
        let more = crate::brain_note::protected_paths(&st2)?;
        let home_c = std::fs::canonicalize(&h).map_err(|_| "library_home_unreadable")?;
        in_range(&home_c, &data_of(&st2), &p, &more)?;
        walked(&home_c, &p, last)?;
        if last == Last::Folder && index_at(&p).is_none() {
            return Err("not_vault");
        }
        Ok(p)
    })
    .await
    .unwrap_or(Err("internal"));
    let p = match checked {
        Ok(p) => p,
        Err(w) => return refused(w),
    };
    let Some(path) = p.to_str().map(str::to_owned) else {
        return refused("library_path_unshowable");
    };
    // the library already in use and checking out: nothing to ask (Idle::Checked)
    if kind == USE && req.ticket.is_none() {
        let p2 = p.clone();
        let same = tokio::task::spawn_blocking(move || owner_set() == Some(Ok(p2)))
            .await
            .unwrap_or(false);
        if same {
            return match tokio::task::spawn_blocking(status_now).await {
                Ok(mut v) => {
                    v["unchanged"] = json!(true);
                    Json(v).into_response()
                }
                Err(_) => refused("internal"),
            };
        }
    }
    if !showable(&path) {
        return refused("library_path_unshowable");
    }
    let words = if kind == CREATE {
        WINDOW_CREATE
    } else {
        WINDOW_USE
    };
    let resource = window(words, &path);
    if resource.chars().count() > crate::owner_ok::RESOURCE_MAX {
        return refused("window_too_long");
    }
    let Some(t) = req.ticket else {
        let Some(key) = crate::owner_ok::key_sha() else {
            return refused("owner_cannot_sign");
        };
        let Ok(event_id) = crate::sessions::new_id("ev_") else {
            return refused("internal");
        };
        let set_at = unix_now();
        let params = message(path.as_bytes(), set_at, &event_id, &key);
        let ask = ask_of(resource.clone(), params.clone(), by.clone());
        let got = crate::owner_ok::ask(&ask);
        if let crate::owner_ok::Asked::Ticket(t) = &got {
            pending_add(Pending {
                ticket: t.clone(),
                kind,
                path,
                resource,
                params,
                set_at,
                event_id,
                by,
            });
        }
        return crate::repos::asked_as(got);
    };
    let Some(p0) = pending_take(&t, kind, &path) else {
        return refused("request_unknown");
    };
    let ask = ask_of(p0.resource.clone(), p0.params.clone(), p0.by.clone());
    let Some(sig) = crate::owner_ok::approved_signed_for(&t, &ask) else {
        return crate::repos::not_approved();
    };
    pending_done(&t);
    // looked at again after the window (it may have changed meanwhile), then made / written
    let (st2, pp) = (st.clone(), PathBuf::from(&p0.path));
    let done = tokio::task::spawn_blocking(move || -> Result<(), &'static str> {
        let h = home().ok_or("no_home")?;
        let home_c = std::fs::canonicalize(&h).map_err(|_| "library_home_unreadable")?;
        let more = crate::brain_note::protected_paths(&st2)?;
        in_range(&home_c, &data_of(&st2), &pp, &more)?;
        walked(&home_c, &pp, last)?;
        if last == Last::Absent {
            make_library(&home_c, &pp)?;
        } else if index_at(&pp).is_none() {
            return Err("not_vault");
        }
        Ok(())
    })
    .await
    .unwrap_or(Err("internal"));
    if let Err(w) = done {
        return refused(w);
    }
    let Some((db, _)) = held() else {
        return refused("internal");
    };
    let before = db.brain_library().ok().flatten();
    let row = BrainLibraryRow {
        path: p0.path.as_bytes().to_vec(),
        set_at: p0.set_at,
        event_id: p0.event_id.clone(),
        ticket: t,
        by_key: p0.by.clone(),
        resource: p0.resource,
        params: p0.params,
        sig,
    };
    if db.brain_library_set(row).is_err() {
        return refused("internal");
    }
    crate::seats::side_event(
        &st,
        "brain",
        "brain.library_set",
        json!({"from": before.map(|r| String::from_utf8_lossy(&r.path).into_owned()),
            "to": p0.path, "made": kind == CREATE, "confirm": "fingerprint",
            "set_event": p0.event_id, "by": p0.by}),
    )
    .await;
    status_answer().await
}

async fn status_answer() -> Response {
    match tokio::task::spawn_blocking(status_now).await {
        Ok(v) => Json(v).into_response(),
        Err(_) => refused("internal"),
    }
}

fn data_of(st: &AppState) -> PathBuf {
    crate::registry::data_of(st)
}

/// `brain_lib_use {path: null}`: the row taken away, the default again (appendix 3). With the
/// key's window: always, a fingerprint. Without a key: only a row that does not check out,
/// with the password window, or with no window where there is none (said so).
async fn clear(st: AppState, ticket: Option<String>, by: String) -> Response {
    let Some((db, data)) = held() else {
        return refused("internal");
    };
    let row = match db.brain_library() {
        Ok(Some(r)) => r,
        Ok(None) => return status_answer().await,
        Err(_) => return refused("owner_set_unreadable"),
    };
    let r2 = row.clone();
    let verified = tokio::task::spawn_blocking(move || row_checked(&r2, &data).is_ok())
        .await
        .unwrap_or(false);
    let confirm = confirm_word();
    let way = match clear_way(confirm, verified) {
        Ok(w) => w,
        Err(why) => return refused(why),
    };
    if let Some(words) = way {
        let params = format!(
            "{MSG_PREFIX}\nclear\n{}\n{}\n",
            hex(&row.path),
            row.event_id
        );
        let ask = ask_of(words.to_owned(), params.into_bytes(), by.clone());
        let Some(t) = ticket else {
            return crate::repos::asked(&ask);
        };
        if !crate::owner_ok::approved_for(&t, &ask) {
            return crate::repos::not_approved();
        }
    }
    if db.brain_library_clear().is_err() {
        return refused("internal");
    }
    crate::seats::side_event(
        &st,
        "brain",
        "brain.library_set",
        json!({"from": String::from_utf8_lossy(&row.path), "to": null,
            "confirm": confirm, "was_verified": verified, "by": by}),
    )
    .await;
    status_answer().await
}

/// How a row is cleared (appendix 3): the window's words, none (no window here), or refused.
/// With the key's window always (BL26); without a key only a row that does not check out
/// (BL28), with the password window where there is one (BL27).
pub fn clear_way(confirm: &str, verified: bool) -> Result<Option<&'static str>, &'static str> {
    match (confirm, verified) {
        ("fingerprint", _) => Ok(Some(WINDOW_DEFAULT)),
        ("password", false) => Ok(Some(WINDOW_CLEAR_UNVERIFIED)),
        ("none", false) => Ok(None),
        _ => Err("library_set_verified"),
    }
}

/// A new library at `p` (unix): every folder from home down opened without following a link,
/// the missing ones made, the last one made new (there already: `library_exists`), the two
/// index files written new in `.ez2/index`.
#[cfg(unix)]
fn make_library(home: &Path, p: &Path) -> Result<(), &'static str> {
    use crate::seat_carry::at;
    use nix::errno::Errno;
    use nix::fcntl::{openat, OFlag};
    use nix::sys::stat::{mkdirat, Mode};
    let rel = p.strip_prefix(home).map_err(|_| "library_outside_home")?;
    let names: Vec<String> = rel
        .components()
        .map(|c| match c {
            Component::Normal(n) => n.to_str().map(str::to_owned).ok_or("library_path_bad"),
            _ => Err("library_path_bad"),
        })
        .collect::<Result<_, _>>()?;
    let Some((last, above)) = names.split_last() else {
        return Err("library_is_home");
    };
    let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let mut d = nix::fcntl::open(home, flags, Mode::empty()).map_err(|_| "library_unreadable")?;
    for n in above {
        d = at::dir(&d, n, true).map_err(|_| "library_path_link")?;
    }
    let m = Mode::S_IRWXU | Mode::S_IRGRP | Mode::S_IXGRP | Mode::S_IROTH | Mode::S_IXOTH;
    match mkdirat(&d, last.as_str(), m) {
        Ok(()) => {}
        Err(Errno::EEXIST) => return Err("library_exists"),
        Err(_) => return Err("library_unreadable"),
    }
    let lib = openat(&d, last.as_str(), flags, Mode::empty()).map_err(|_| "library_path_link")?;
    let ez2 = at::dir(&lib, ".ez2", true).map_err(|_| "library_path_link")?;
    let idx = at::dir(&ez2, "index", true).map_err(|_| "library_path_link")?;
    let now = crate::sessions::now_rfc3339();
    for (name, kind) in [
        (INDEX_FILES[0], "folder-id-index"),
        (INDEX_FILES[1], "route-key-index"),
    ] {
        let body = json!({"schema_version": format!("2026-10-05.ez2-{kind}"),
            "generatedAt": now, "items": []});
        let bytes = serde_json::to_vec_pretty(&body).map_err(|_| "internal")?;
        at::write_new(&idx, name, &bytes, at::file_mode()).map_err(|_| "library_unreadable")?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_library(home: &Path, p: &Path) -> Result<(), &'static str> {
    // not_yet_windows_verified: plain calls, each piece looked at again first ([`walked`])
    walked(home, p, Last::Absent)?;
    if let Some(up) = p.parent() {
        std::fs::create_dir_all(up).map_err(|_| "library_unreadable")?;
    }
    std::fs::create_dir(p).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "library_exists"
        } else {
            "library_unreadable"
        }
    })?;
    let idx = p.join(".ez2").join("index");
    std::fs::create_dir_all(&idx).map_err(|_| "library_unreadable")?;
    let now = crate::sessions::now_rfc3339();
    for (name, kind) in [
        (INDEX_FILES[0], "folder-id-index"),
        (INDEX_FILES[1], "route-key-index"),
    ] {
        let body = json!({"schema_version": format!("2026-10-05.ez2-{kind}"),
            "generatedAt": now, "items": []});
        let bytes = serde_json::to_vec_pretty(&body).map_err(|_| "internal")?;
        std::fs::write(idx.join(name), bytes).map_err(|_| "library_unreadable")?;
    }
    Ok(())
}

pub use scan::{scan_act, scan_state_act, scan_stop_act};

/// The scan for libraries already there (「全電腦掃出適當的」, home only).
mod scan {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Condvar;

    /// Depth below a root, entries, seconds (plan §3). Only the Unix walk reads them (the scan
    /// answers `scan_not_on_windows` elsewhere), so off Unix they are not built (r44, R16).
    #[cfg(unix)]
    pub const DEPTH: usize = 8;
    #[cfg(unix)]
    pub const ITEMS: u64 = 200_000;
    #[cfg(unix)]
    pub const SECS: u64 = 120;
    /// Folder names never gone into (P2): the trash, package and git stores, folders made not
    /// to be indexed, and cloud folders.
    #[cfg(unix)]
    pub const SKIP_NAMES: [&str; 8] = [
        ".Trash",
        "node_modules",
        ".git",
        "Library",
        "Dropbox",
        "OneDrive",
        "Google Drive",
        "Mobile Documents",
    ];

    #[derive(Clone)]
    pub struct Run {
        pub id: String,
        pub seq: u64,
        pub state: &'static str,
        pub done: u64,
        pub found: Vec<Value>,
        pub why: Option<&'static str>,
        stop: Arc<AtomicBool>,
    }

    static NOW: Mutex<Option<Run>> = Mutex::new(None);
    static BUMP: Mutex<u64> = Mutex::new(0);
    static WAKE: Condvar = Condvar::new();

    fn bump() {
        let mut g = BUMP.lock().unwrap_or_else(|e| e.into_inner());
        *g += 1;
        WAKE.notify_all();
    }

    fn with_run(id: &str, f: impl FnOnce(&mut Run)) {
        let mut g = NOW.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = g.as_mut().filter(|r| r.id == id) {
            f(r);
            r.seq += 1;
        }
        drop(g);
        bump();
    }

    /// Whether `name` (in `parent`) is a folder the scan does not go into.
    #[cfg(unix)]
    pub fn skipped(name: &str, at: &Path, skip: &[PathBuf]) -> bool {
        SKIP_NAMES.contains(&name)
            || name.ends_with(".noindex")
            || skip.iter().any(|s| same_or_inside(at, s))
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Body {
        #[serde(rename = "type")]
        _kind: String,
        #[serde(default)]
        roots: Option<Vec<String>>,
    }

    /// `brain_lib_scan {roots?}` → `{scan_id}`: read only; an earlier scan is stopped.
    pub async fn scan_act(st: AppState, body: Value) -> Response {
        if let Err(w) = gate() {
            return refused(w);
        }
        if cfg!(not(unix)) {
            return refused("scan_not_on_windows");
        }
        let Ok(b) = serde_json::from_value::<Body>(body) else {
            return refused("body");
        };
        let Some(h) = home() else {
            return refused("no_home");
        };
        let st2 = st.clone();
        let prepared = tokio::task::spawn_blocking(move || -> Result<_, &'static str> {
            let home_c = std::fs::canonicalize(&h).map_err(|_| "library_home_unreadable")?;
            let data = data_of(&st2);
            let more = crate::brain_note::protected_paths(&st2)?;
            let mut roots = Vec::new();
            for r in b.roots.unwrap_or_default() {
                let p = resolve(&h, &r)?;
                // a root is a place a library may be in (the same checks), not home itself
                in_range(&home_c, &data, &p, &more)?;
                walked(&home_c, &p, Last::Folder)?;
                roots.push(p);
            }
            if roots.is_empty() {
                roots.push(home_c.clone());
            }
            let mut skip: Vec<PathBuf> = FIXED_UNDER_HOME.iter().map(|n| home_c.join(n)).collect();
            skip.push(data.clone());
            skip.push(resolved(&data));
            skip.extend(more);
            Ok((home_c, roots, skip))
        })
        .await
        .unwrap_or(Err("internal"));
        let (home_c, roots, skip) = match prepared {
            Ok(v) => v,
            Err(w) => return refused(w),
        };
        let Ok(id) = crate::sessions::new_id("scan_") else {
            return refused("internal");
        };
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut g = NOW.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(old) = g.as_ref() {
                old.stop.store(true, Ordering::SeqCst);
            }
            *g = Some(Run {
                id: id.clone(),
                seq: 0,
                state: "running",
                done: 0,
                found: Vec::new(),
                why: None,
                stop: stop.clone(),
            });
        }
        bump();
        let id2 = id.clone();
        drop(tokio::task::spawn_blocking(move || {
            walk_all(&id2, &home_c, &roots, &skip, &stop);
        }));
        Json(json!({ "scan_id": id })).into_response()
    }

    #[cfg(unix)]
    fn walk_all(id: &str, _home: &Path, roots: &[PathBuf], skip: &[PathBuf], stop: &AtomicBool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(SECS);
        let mut left = ITEMS;
        let mut why: Option<&'static str> = None;
        for r in roots {
            if let Err(w) = walk_unix(id, r, skip, stop, end, &mut left) {
                why = Some(w);
                break;
            }
        }
        let state = match why {
            None => "done",
            Some("stopped") => "stopped",
            Some("limit_items" | "limit_time") => "done",
            Some(_) => "failed",
        };
        with_run(id, |r| {
            r.state = state;
            r.why = why.filter(|w| *w != "stopped");
        });
    }

    #[cfg(not(unix))]
    fn walk_all(id: &str, _home: &Path, _roots: &[PathBuf], _skip: &[PathBuf], _stop: &AtomicBool) {
        with_run(id, |r| {
            r.state = "failed";
            r.why = Some("scan_not_on_windows");
        });
    }

    /// One root, folder by folder through open handles (openat O_NOFOLLOW): a link is never
    /// gone through; a link that leads to a library is listed as one (`link: true`, not to be
    /// chosen).
    #[cfg(unix)]
    fn walk_unix(
        id: &str,
        root: &Path,
        skip: &[PathBuf],
        stop: &AtomicBool,
        end: std::time::Instant,
        left: &mut u64,
    ) -> Result<(), &'static str> {
        use nix::dir::{Dir, Type};
        use nix::fcntl::{openat, OFlag};
        use nix::sys::stat::Mode;
        use std::os::fd::{AsFd, OwnedFd};
        let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let first: OwnedFd =
            nix::fcntl::open(root, flags, Mode::empty()).map_err(|_| "scan_root_unreadable")?;
        let mut queue: std::collections::VecDeque<(OwnedFd, PathBuf, usize)> =
            std::collections::VecDeque::new();
        queue.push_back((first, root.to_path_buf(), 0));
        while let Some((fd, at, depth)) = queue.pop_front() {
            if stop.load(Ordering::SeqCst) {
                return Err("stopped");
            }
            if std::time::Instant::now() >= end {
                return Err("limit_time");
            }
            if index_at(&at).is_some() {
                let (brains, upd, bytes) = index_at(&at).unwrap_or((0, None, 0));
                let row = json!({"path": at.to_string_lossy(), "brains": brains,
                    "updated_at": upd, "bytes": bytes, "link": false});
                with_run(id, |r| r.found.push(row));
                // a library's own folders are its own: not gone into
                continue;
            }
            let Ok(mut dir) = Dir::from_fd(fd) else {
                continue;
            };
            let mut subs: Vec<(String, bool)> = Vec::new();
            for e in dir.iter().filter_map(Result::ok) {
                let Ok(name) = e.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if name == "." || name == ".." {
                    continue;
                }
                if *left == 0 {
                    return Err("limit_items");
                }
                *left -= 1;
                match e.file_type() {
                    Some(Type::Directory) => subs.push((name, false)),
                    Some(Type::Symlink) => subs.push((name, true)),
                    _ => {}
                }
            }
            let n_done = ITEMS - *left;
            with_run(id, |r| r.done = n_done);
            for (name, link) in subs {
                let p = at.join(&name);
                if skipped(&name, &p, skip) {
                    continue;
                }
                if link {
                    // looked at, never gone through
                    if std::fs::metadata(p.join(".ez2").join("index").join(INDEX_FILES[0]))
                        .is_ok_and(|m| m.is_file())
                    {
                        let row = json!({"path": p.to_string_lossy(), "brains": null,
                            "updated_at": null, "bytes": null, "link": true});
                        with_run(id, |r| r.found.push(row));
                    }
                    continue;
                }
                if depth + 1 > DEPTH {
                    continue;
                }
                let Ok(child) = openat(dir.as_fd(), name.as_str(), flags, Mode::empty()) else {
                    continue;
                };
                queue.push_back((child, p, depth + 1));
            }
        }
        Ok(())
    }

    fn view(r: &Run) -> Value {
        json!({"scan_id": r.id, "seq": r.seq, "state": r.state, "done": r.done,
            "found": r.found, "why": r.why})
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StateBody {
        #[serde(rename = "type")]
        _kind: String,
        scan_id: String,
        #[serde(default)]
        after: Option<u64>,
    }

    /// `brain_lib_scan_state {scan_id, after?}`: answers when the scan has a step after
    /// `after`, or has ended, or 20 s passed (one long wait on its own timer).
    pub async fn scan_state_act(body: Value) -> Response {
        if let Err(w) = gate() {
            return refused(w);
        }
        let Ok(b) = serde_json::from_value::<StateBody>(body) else {
            return refused("body");
        };
        let got = tokio::task::spawn_blocking(move || {
            let read = || {
                NOW.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .filter(|r| r.id == b.scan_id)
                    .cloned()
            };
            let op = crate::timers::BRAIN_LIB_SCAN_WAIT.begin(None);
            let mut seen = *BUMP.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let r = read()?;
                let ready = r.state != "running" || b.after.is_none_or(|a| r.seq > a);
                if ready || !op.tick_or_wake(&BUMP, &WAKE, &mut seen) {
                    return Some(r);
                }
            }
        })
        .await;
        match got {
            Ok(Some(r)) => Json(view(&r)).into_response(),
            Ok(None) => refused("scan_unknown"),
            Err(_) => refused("internal"),
        }
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StopBody {
        #[serde(rename = "type")]
        _kind: String,
        scan_id: String,
    }

    /// `brain_lib_scan_stop {scan_id}`.
    pub async fn scan_stop_act(body: Value) -> Response {
        if let Err(w) = gate() {
            return refused(w);
        }
        let Ok(b) = serde_json::from_value::<StopBody>(body) else {
            return refused("body");
        };
        let g = NOW.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref().filter(|r| r.id == b.scan_id) {
            Some(r) => {
                r.stop.store(true, Ordering::SeqCst);
                Json(json!({"scan_id": r.id, "state": "stopped"})).into_response()
            }
            None => refused("scan_unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `p` ("/x/…") as an absolute path on this platform: Windows needs a drive (r44, R16).
    fn abs(p: &str) -> String {
        if cfg!(windows) {
            format!("C:{p}")
        } else {
            p.to_owned()
        }
    }

    #[test]
    fn the_operation_is_the_one_the_registry_reserved() {
        assert_eq!(OP_SET, crate::registry::LIBRARY_SET_OP);
    }

    const KEY: &str = "k1";

    fn sign(msg: &[u8]) -> Vec<u8> {
        [b"sig:".as_slice(), msg].concat()
    }

    fn verify(msg: &[u8], sig: &[u8]) -> bool {
        sig == sign(msg).as_slice()
    }

    /// A row as a use writes it, signed by the fake key.
    fn row(path: &str) -> BrainLibraryRow {
        let params = message(path.as_bytes(), 1_765_000_000, "ev_1", KEY);
        let resource = window(WINDOW_USE, path);
        let ask = ask_of(resource.clone(), params.clone(), "page:ab".into());
        let sig = sign(&crate::owner_ok::binding("tk_1", &ask));
        BrainLibraryRow {
            path: path.as_bytes().to_vec(),
            set_at: 1_765_000_000,
            event_id: "ev_1".into(),
            ticket: "tk_1".into(),
            by_key: "page:ab".into(),
            resource,
            params,
            sig,
        }
    }

    #[test]
    fn a_library_row_checks_out_only_as_the_owner_signed_it_here() {
        let good = row("/h/Ez2/Lib");
        assert!(
            row_verified(&good, Some(KEY), &verify),
            "reason: own_row_refused"
        );
        // created rows too
        let mut made = good.clone();
        made.resource = window(WINDOW_CREATE, "/h/Ez2/Lib");
        let ask = ask_of(
            made.resource.clone(),
            made.params.clone(),
            made.by_key.clone(),
        );
        made.sig = sign(&crate::owner_ok::binding("tk_1", &ask));
        assert!(
            row_verified(&made, Some(KEY), &verify),
            "reason: made_row_refused"
        );
        // the path changed in the row (BL6)
        let mut moved = good.clone();
        moved.path = b"/h/.ssh".to_vec();
        assert!(
            !row_verified(&moved, Some(KEY), &verify),
            "reason: path_edit_taken"
        );
        // the path and its window changed and signed, the message left naming the old path
        let mut renamed = good.clone();
        renamed.path = b"/h/Other".to_vec();
        renamed.resource = window(WINDOW_USE, "/h/Other");
        let ask = ask_of(
            renamed.resource.clone(),
            renamed.params.clone(),
            renamed.by_key.clone(),
        );
        renamed.sig = sign(&crate::owner_ok::binding("tk_1", &ask));
        assert!(
            !row_verified(&renamed, Some(KEY), &verify),
            "reason: path_not_in_message_taken"
        );
        // another machine's or a replaced key (BL8)
        assert!(
            !row_verified(&good, Some("k2"), &verify),
            "reason: other_key_taken"
        );
        assert!(!row_verified(&good, None, &verify), "reason: no_key_taken");
        // the time or the event changed
        let mut later = good.clone();
        later.set_at += 1;
        assert!(
            !row_verified(&later, Some(KEY), &verify),
            "reason: time_edit_taken"
        );
        let mut ev = good.clone();
        ev.event_id = "ev_2".into();
        assert!(
            !row_verified(&ev, Some(KEY), &verify),
            "reason: event_edit_taken"
        );
        // the signature itself
        let mut forged = good.clone();
        forged.sig = b"sig:other".to_vec();
        assert!(
            !row_verified(&forged, Some(KEY), &verify),
            "reason: forged_taken"
        );
        // the window said something else
        let mut other_words = good.clone();
        other_words.resource = "x".into();
        let ask = ask_of(
            other_words.resource.clone(),
            other_words.params.clone(),
            "page:ab".into(),
        );
        other_words.sig = sign(&crate::owner_ok::binding("tk_1", &ask));
        assert!(
            !row_verified(&other_words, Some(KEY), &verify),
            "reason: window_edit_taken"
        );
    }

    #[test]
    fn another_operations_approval_is_not_a_library() {
        // a site op's or a login's own signed approval put in the row (BL7)
        for (prefix, op) in [("ez2-site-op-v1", OP_SET), (MSG_PREFIX, "site.op")] {
            let path = "/h/Ez2/Lib";
            let params = format!(
                "{prefix}\n{op}\n{}\n1765000000\nev_1\n{KEY}\n",
                hex(path.as_bytes())
            )
            .into_bytes();
            let mut r = row(path);
            r.params = params.clone();
            let ask = ask_of(r.resource.clone(), params, r.by_key.clone());
            r.sig = sign(&crate::owner_ok::binding("tk_1", &ask));
            assert!(
                !row_verified(&r, Some(KEY), &verify),
                "reason: {prefix} {op} taken"
            );
        }
        let site = Ask {
            category: aib_approve::category::Category::Command,
            operation: "site.op",
            resource: window(WINDOW_USE, "/h/Ez2/Lib"),
            params: row("/h/Ez2/Lib").params,
            by: "page:ab".into(),
        };
        let mut r = row("/h/Ez2/Lib");
        r.sig = sign(&crate::owner_ok::binding("tk_1", &site));
        assert!(
            !row_verified(&r, Some(KEY), &verify),
            "reason: site_op_signature_taken"
        );
    }

    #[test]
    fn the_window_bytes_are_the_signed_bytes_never_normalised() {
        // V2: an NFD path and its NFC twin are two messages, two windows
        let nfd = "/h/Cafe\u{301}";
        let nfc = "/h/Caf\u{e9}";
        let a = message(nfd.as_bytes(), 1, "ev", KEY);
        let b = message(nfc.as_bytes(), 1, "ev", KEY);
        assert_ne!(a, b, "reason: normalised");
        let r = row(nfd);
        assert_eq!(r.path, nfd.as_bytes());
        assert!(row_verified(&r, Some(KEY), &verify));
        let mut twin = r.clone();
        twin.path = nfc.as_bytes().to_vec();
        assert!(
            !row_verified(&twin, Some(KEY), &verify),
            "reason: twin_taken"
        );
        // a path the window would show otherwise is refused, not changed
        assert!(showable("/h/Ez2/Vault"));
        assert!(!showable("/h/a\u{202e}b"), "reason: bad_char_shown");
        // longer than the window shows: it would be cut (no sha in it, so only the cut tells)
        let long = format!("/h/{}", "x".repeat(crate::owner_ok::RESOURCE_MAX));
        assert!(!showable(&long), "reason: cut_shown");
        assert!(!showable("/h/0123456789abcdef0123"), "reason: sha_shown");
    }

    #[test]
    fn a_library_is_only_inside_home_away_from_the_protected_folders() {
        // r44 (R16): every path absolute on this platform (Windows: a drive), same checks
        let (hs, ds) = (abs("/h"), abs("/h/Library/Application Support/app.Ez2.AIB"));
        let (h, data) = (Path::new(&hs), Path::new(&ds));
        let ok = |p: &str| in_range(h, data, Path::new(&abs(p)), &[]);
        assert_eq!(ok("/h/Ez2/Vault"), Ok(()), "reason: plain_folder_refused");
        assert_eq!(ok("/h/Notes"), Ok(()), "reason: plain_folder_refused");
        assert_eq!(ok("/h"), Err("library_is_home"));
        assert_eq!(ok("/other/Vault"), Err("library_outside_home"));
        assert_eq!(ok("/h/../h/x"), Err("library_path_bad"));
        assert_eq!(
            in_range(h, data, Path::new("rel"), &[]),
            Err("library_path_bad")
        );
        for p in [
            "/h/.ssh",
            "/h/.ssh/x",
            "/h/.gnupg",
            "/h/Library/V",
            "/h/.ez2-aib/v",
        ] {
            assert_eq!(ok(p), Err("library_protected"), "reason: {p} taken");
        }
        // a seat's folder (given at use and create): neither over it nor in it
        let seat = [PathBuf::from(abs("/h/work/seat1"))];
        let at = |p: &str| in_range(h, data, Path::new(&abs(p)), &seat);
        assert_eq!(at("/h/work"), Err("library_protected"));
        assert_eq!(at("/h/work/seat1/v"), Err("library_protected"));
        assert_eq!(at("/h/work2"), Ok(()));
        // aibd's own folder wherever it is, and nothing above it
        let owns = abs("/h/aibd-data");
        let own = Path::new(&owns);
        for p in ["/h/aibd-data", "/h/aibd-data/v"] {
            assert_eq!(
                in_range(h, own, Path::new(&abs(p)), &[]),
                Err("library_protected"),
                "reason: data_taken {p}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_way_from_home_has_no_link_and_create_never_writes_over() {
        let t = tempfile::tempdir().unwrap();
        // P4: home reached through a link (as /var on macOS) is resolved once, then accepted
        let home = std::fs::canonicalize(t.path()).unwrap();
        std::fs::create_dir_all(home.join("a/b")).unwrap();
        assert_eq!(walked(&home, &home.join("a/b"), Last::Folder), Ok(()));
        assert_eq!(walked(&home, &home.join("a/new/x"), Last::Absent), Ok(()));
        assert_eq!(
            walked(&home, &home.join("a/b"), Last::Absent),
            Err("library_exists")
        );
        assert_eq!(
            walked(&home, &home.join("a/none"), Last::Folder),
            Err("library_missing")
        );
        std::os::unix::fs::symlink(home.join("a"), home.join("l")).unwrap();
        assert_eq!(
            walked(&home, &home.join("l/b"), Last::Folder),
            Err("library_path_link")
        );
        assert_eq!(
            walked(&home, &home.join("l"), Last::Folder),
            Err("library_path_link")
        );
        assert_eq!(resolve(t.path(), "~/a/b"), Ok(home.join("a/b")));
        let typed = t.path().join("a/b");
        assert_eq!(
            resolve(t.path(), typed.to_str().unwrap()),
            Ok(home.join("a/b"))
        );
        // made: folders above made, the index there; a second time: refused
        make_library(&home, &home.join("x/Vault")).unwrap();
        assert_eq!(index_at(&home.join("x/Vault")).map(|v| v.0), Some(0));
        assert_eq!(
            make_library(&home, &home.join("x/Vault")),
            Err("library_exists"),
            "reason: made_over"
        );
        // an index reached through a link is not read
        std::os::unix::fs::symlink(home.join("x/Vault/.ez2"), home.join("a/b/.ez2")).unwrap();
        assert_eq!(
            index_at(&home.join("a/b")),
            None,
            "reason: index_through_link"
        );
        // afb95 r42bc N2: the brain list reads it the same way (not through the link)
        assert!(
            crate::registry::index_candidates(&home.join("x/Vault")).is_some(),
            "reason: plain_index_unread"
        );
        assert_eq!(
            crate::registry::index_candidates(&home.join("a/b")),
            None,
            "reason: list_index_through_link"
        );
    }

    /// aeb5c L3 (12-17): the library card counts the brains the brain list uses, not every
    /// active row: a route key listed again and a folder outside the library are not counted.
    #[cfg(unix)]
    #[test]
    fn the_library_card_counts_the_brains_the_list_uses() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join(".ez2").join("index");
        std::fs::create_dir_all(&dir).unwrap();
        let row = |k: &str, f: &str, s: &str| serde_json::json!({"routeKey": k, "folderPath": f, "status": s, "title": k});
        let items = vec![
            row("a", "A", "active"),
            row("b", "B", "active"),
            row("c", "C", "active"),
            row("d", "D", "active"),
            row("e", "E", "active"),
            row("a", "A2", "active"),
            row("f", "../F", "active"),
            row("g", "G", "archived"),
            row("", "H", "active"),
        ];
        let index = serde_json::json!({"items": items, "generatedAt": "2026-12-17T00:00:00Z"});
        std::fs::write(dir.join(INDEX_FILES[0]), index.to_string()).unwrap();
        let listed = crate::registry::index_candidates(t.path()).expect("reason: list_unread");
        assert_eq!(listed.len(), 5, "reason: list_count {listed:?}");
        assert_eq!(
            index_at(t.path()).map(|v| v.0),
            Some(5),
            "reason: card_counts_what_the_list_leaves_out"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_scan_skips_what_it_must_not_go_into() {
        let skip = [PathBuf::from("/h/.ez2-aib")];
        for n in [
            ".Trash",
            "node_modules",
            ".git",
            "x.noindex",
            "Library",
            "Mobile Documents",
        ] {
            assert!(
                scan::skipped(n, &Path::new("/h").join(n), &skip),
                "reason: {n} gone into"
            );
        }
        assert!(scan::skipped(".ez2-aib", Path::new("/h/.ez2-aib"), &skip));
        assert!(
            !scan::skipped("Notes", Path::new("/h/Notes"), &skip),
            "reason: plain_skipped"
        );
    }

    #[test]
    fn a_row_is_cleared_with_the_owners_window_wherever_there_is_one() {
        assert_eq!(clear_way("fingerprint", true), Ok(Some(WINDOW_DEFAULT)));
        assert_eq!(
            clear_way("fingerprint", false),
            Ok(Some(WINDOW_DEFAULT)),
            "reason: key_machine_cleared_without_window"
        );
        assert_eq!(
            clear_way("password", false),
            Ok(Some(WINDOW_CLEAR_UNVERIFIED)),
            "reason: password_skipped"
        );
        assert_eq!(clear_way("none", false), Ok(None));
        for c in ["password", "none"] {
            assert_eq!(
                clear_way(c, true),
                Err("library_set_verified"),
                "reason: verified_row_cleared_by_the_unsigned_way {c}"
            );
        }
        assert!(WINDOW_CLEAR_UNVERIFIED.chars().count() <= crate::owner_ok::RESOURCE_MAX);
    }

    #[test]
    fn hex_reads_back_only_what_it_wrote() {
        let b = "/h/Café".as_bytes();
        assert_eq!(unhex(&hex(b)).as_deref(), Some(b));
        assert_eq!(unhex("A0"), None, "reason: upper_taken");
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("zz"), None);
    }
}
