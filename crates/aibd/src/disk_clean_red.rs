//! 紅級刪除 (DECISION-cleanup-catalog-ebab8-1128 r2, Andy 15:3x「紅線刪除的部份，一樣要能刪、但
//! 最後要多一道打字的」; DESIGN-cleanlog-6770f-1128 r3 / r3 補 / r4 補; 3e53b
//! PRE-READ-red-delete-3e53b-1128 CR1–CR10).
//!
//! - **Its own act** `clean_apply_red` (M2): never one batch with the green / blue / orange
//!   rows of `clean_apply`; an id of the scan's other levels in it refuses the whole ask
//!   (`mixed_levels`), never only that id.
//! - **What is red** is aibd's: the big items the scan found itself (VM images and backup folders,
//!   P1 P2), each with its level from [`aib_cleanlog::level_of`]; the page's word is not read.
//!   A VM image whose app runs (M3), one a running program uses, one not measured in time or not
//!   readable gets no id: it is listed with why.
//! - **The owner reads and types** in aibd's own window ([`crate::owner_ok::ask_typed`], M1):
//!   the risk text is aibd's table ([`risk_of`], L1), the phrase a constant ([`PHRASE`]); the page
//!   sends no typed field (`bad_clean_apply_red`), and the fingerprint follows on the same ticket.
//! - **At most [`RED_MAX`] items** an ask (r4 補): more is `too_many_red`, before any window.
//! - **Checked again** at the move (CR7): the very entry, no link, the same size, its app not
//!   running, no program in it; then into AIB's trash like every clean (seven days to undo).
//!
//! Not yet (next heads): the movies folder's items one by one (P3; the folder itself is the
//! system's), browser data (P4), unmerged work trees (W2, git metadata kept: L2 / N1), and
//! emptying red items from the trash with a second typed window (L3, CR8).

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::disk_clean::{self as dc, Done, Ident, Proc};
use crate::disk_clean_dev as dev;

/// The act: the page's 「送出紅級」.
pub const APPLY_RED: &str = "clean_apply_red";
/// The owner check's operation: not `clean.apply`, so a ticket of a green batch opens no red one.
pub const OP_APPLY_RED: &str = "clean.apply_red";
/// What the owner types in aibd's window, exactly.
pub const PHRASE: &str = "紅色刪除";
/// The most red items one ask moves (3e53b 16:10, f163c H12).
pub const RED_MAX: usize = 5;
/// The level a red row is.
pub const RED: u8 = 4;

/// One red item of the last scan: where, what, whose app, its size and the very entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Red {
    pub key: String,
    pub what: &'static str,
    pub app: Option<String>,
    pub path: PathBuf,
    pub bytes: u64,
    pub ident: Ident,
}

/// The red rows of one scan, by the scan's id.
#[derive(Clone, Debug, Default)]
pub struct RedScan {
    pub scan: String,
    pub at: u64,
    pub rows: Vec<(String, Red)>,
}

static LAST: std::sync::Mutex<Option<RedScan>> = std::sync::Mutex::new(None);

fn last() -> std::sync::MutexGuard<'static, Option<RedScan>> {
    LAST.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The `what` words a red row may be (the big items' words of level 4).
fn red_what(word: &str) -> Option<&'static str> {
    ["vm_image", "backup"]
        .into_iter()
        .find(|w| *w == word && aib_cleanlog::level_of(w) == RED)
}

/// The program names of an app that holds its image open (M3: an open image is not in a cwd).
pub fn app_names(app: &str) -> &'static [&'static str] {
    match app {
        "orbstack" => &["OrbStack", "OrbStack Helper", "vmgr"],
        "utm" => &["UTM", "QEMULauncher"],
        "wsl" => &["wsl", "wslhost", "wslservice", "vmmem", "vmmemWSL"],
        "docker" => &["Docker", "Docker Desktop", "com.docker.backend"],
        _ => &[],
    }
}

/// Why a red item cannot be picked now: its app runs, a program is in it, processes unreadable.
fn held(procs: Option<&[Proc]>, app: Option<&str>, path: &Path) -> Option<&'static str> {
    let Some(procs) = procs else {
        return Some("procs_unreadable");
    };
    if app.is_some_and(|a| dc::app_running(procs, app_names(a))) {
        return Some("app_running");
    }
    if dc::in_use(procs, path) {
        return Some("in_use");
    }
    None
}

/// What deleting one red item loses, whether it comes back, what to do first (L1: aibd's words).
pub fn risk_of(what: &str, app: Option<&str>) -> (&'static str, &'static str, &'static str) {
    let back = "進 AIB 垃圾桶，7 天內可搬回原處;清空垃圾桶後救不回來";
    match (what, app) {
        ("vm_image", Some("wsl")) => (
            "這個 WSL 發行版的系統、程式與資料全部消失，發行版會開不起來",
            back,
            "先 wsl --export 匯出一份，確認裡面沒有要留的服務",
        ),
        ("vm_image", _) => (
            "虛擬機裡的系統、程式與資料全部消失",
            back,
            "先確認沒有在跑的服務，要留的資料已拷出來",
        ),
        _ => (
            "這份備份裡的所有檔案(可能是唯一的一份)",
            back,
            "先確認別處還有同一份備份",
        ),
    }
}

/// The red rows of a scan from its `big` list (sizes measured there): each red item with an id,
/// or with no id and why it cannot be picked (`blocked`); the page's rows and the scan
/// `scan_id`'s red rows, which the scan keeps ([`remember`]).
pub fn scan_red(
    scan_id: &str,
    big: &[Value],
    procs: Option<&[Proc]>,
    now: SystemTime,
) -> (Value, RedScan) {
    let mut rows = Vec::new();
    let mut page = Vec::new();
    for b in big {
        let Some(what) = b["what"].as_str().and_then(red_what) else {
            continue;
        };
        let Some(path) = b["path"].as_str().map(PathBuf::from) else {
            continue;
        };
        let app = b["app"].as_str().map(str::to_string);
        let bytes = b["bytes"].as_u64().unwrap_or(0);
        let blocked = if b["measured"] != "ok" {
            Some("size_unknown")
        } else {
            held(procs, app.as_deref(), &path)
        };
        let ident = match path.symlink_metadata() {
            Ok(m) if !dev::is_link(&m) => dc::ident(&path),
            _ => None,
        };
        let blocked = blocked.or(ident.is_none().then_some("unreadable"));
        let id = match (blocked, ident) {
            (None, Some(ident)) => crate::sessions::new_id("r_").ok().inspect(|id| {
                rows.push((
                    id.clone(),
                    Red {
                        key: b["key"].as_str().unwrap_or_default().to_string(),
                        what,
                        app: app.clone(),
                        path: path.clone(),
                        bytes,
                        ident,
                    },
                ));
            }),
            _ => None,
        };
        let (lose, back, first) = risk_of(what, app.as_deref());
        page.push(json!({
            "id": id, "key": b["key"], "what": what, "app": app, "path": path, "bytes": bytes,
            "level": aib_cleanlog::level_of(what), "blocked": blocked,
            "risk": {"lose": lose, "back": back, "first": first},
        }));
    }
    let red = RedScan {
        scan: scan_id.to_string(),
        at: dc::secs(now),
        rows,
    };
    (Value::Array(page), red)
}

/// The scan's red rows kept for its `clean_apply_red`.
pub fn remember(red: RedScan) {
    *last() = Some(red);
}

/// The red rows of the last scan, when there is one.
pub fn last_red() -> Option<RedScan> {
    last().clone()
}

/// What `clean_apply_red` takes: the ids and the ticket, nothing else — a typed word, a phrase,
/// a path or a level from the page is `bad_clean_apply_red` (CR1); more than [`RED_MAX`] ids is
/// `too_many_red` (CR10).
pub fn asked_red(body: &Value) -> Result<(Vec<String>, Option<String>), &'static str> {
    const BAD: &str = "bad_clean_apply_red";
    let o = body.as_object().ok_or(BAD)?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket"))
    {
        return Err(BAD);
    }
    let ids: Vec<String> = o
        .get("ids")
        .and_then(Value::as_array)
        .ok_or(BAD)?
        .iter()
        .map(|v| v.as_str().map(str::to_string))
        .collect::<Option<_>>()
        .ok_or(BAD)?;
    if ids.is_empty() {
        return Err(BAD);
    }
    if ids.len() > RED_MAX {
        return Err("too_many_red");
    }
    let ticket = match o.get("ticket") {
        None => None,
        Some(t) => Some(t.as_str().ok_or(BAD)?.to_string()),
    };
    Ok((ids, ticket))
}

/// The ids against the scan (CR3): each one red, or the whole ask is `mixed_levels` — an id of
/// the scan's green / blue / orange rows, a repeated id, or one no row has; how many when all red.
pub fn red_ids(red: &RedScan, others: &[String], ids: &[String]) -> Result<usize, &'static str> {
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err("mixed_levels");
        }
        if others.contains(id) || !red.rows.iter().any(|(r, _)| r == id) {
            return Err("mixed_levels");
        }
    }
    Ok(ids.len())
}

fn rows_of<'a>(red: &'a RedScan, ids: &[String]) -> Vec<&'a Red> {
    ids.iter()
        .filter_map(|i| red.rows.iter().find(|(r, _)| r == i).map(|(_, c)| c))
        .collect()
}

/// The text of aibd's typing window: each item's path, size, what it loses, whether it comes back
/// and what to do first; the total; then what to type.
pub fn risk_body(rows: &[&Red]) -> String {
    let mut s = String::new();
    for (n, r) in rows.iter().enumerate() {
        let (lose, back, first) = risk_of(r.what, r.app.as_deref());
        s.push_str(&format!(
            "{}. {}\n   {}\n   刪了會失去:{lose}\n   能不能救回:{back}\n   建議先做:{first}\n\n",
            n + 1,
            r.path.display(),
            dc::mb(r.bytes)
        ));
    }
    let total: u64 = rows.iter().map(|r| r.bytes).sum();
    s.push_str(&format!(
        "合計 {} 項、{};搬進 AIB 垃圾桶 {} 天後才真的空出來，要立刻空出來另外清空垃圾桶(會再確認一次)。\n\n看完請在下面打「{PHRASE}」四個字(不能貼上)。",
        rows.len(),
        dc::mb(total),
        dc::PURGE_SECS / 86_400
    ));
    s
}

/// The owner check for moving `ids` of `red`: the fingerprint's ask (scan, ids, count, size,
/// level, the risk text's SHA-256) and the typing window before it.
pub fn red_ask(
    red: &RedScan,
    ids: &[String],
    by: String,
) -> (crate::owner_ok::Ask, crate::owner_ok::TypedAsk) {
    let rows = rows_of(red, ids);
    let body = risk_body(&rows);
    let total: u64 = rows.iter().map(|r| r.bytes).sum();
    let paths: Vec<String> = rows
        .iter()
        .map(|r| r.path.to_string_lossy().into_owned())
        .collect();
    let mut sorted = ids.to_vec();
    sorted.sort();
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_APPLY_RED,
        resource: format!(
            "紅色刪除 {} 項(個人資料),進 AIB 垃圾桶 {} 天可救:{}",
            rows.len(),
            dc::PURGE_SECS / 86_400,
            paths.join("、")
        ),
        params: serde_json::to_vec(&json!({
            "scan": red.scan, "ids": sorted, "count": rows.len(), "bytes": total, "level": RED,
            "body_sha256": crate::owner_ok::params_sha256(body.as_bytes()),
        }))
        .unwrap_or_default(),
        by,
    };
    let typed = crate::owner_ok::TypedAsk {
        title: format!("紅色刪除 {} 項個人資料", rows.len()),
        body,
        phrase: PHRASE,
    };
    (ask, typed)
}

/// The page's card lines for the red ask: count, total, each path, and where they go.
pub fn red_shown(red: &RedScan, ids: &[String]) -> Value {
    let rows = rows_of(red, ids);
    let total: u64 = rows.iter().map(|r| r.bytes).sum();
    let mut out = vec![
        json!({"k": "紅色刪除", "v": format!("{} 項", rows.len())}),
        json!({"k": "合計", "v": dc::mb(total), "up": true}),
    ];
    for r in &rows {
        out.push(json!({"k": "路徑", "v": r.path.to_string_lossy()}));
    }
    out.push(json!({"k": "", "v": "在 AIB 跳出的視窗看完風險、打字，再按指紋"}));
    Value::Array(out)
}

/// Moves each id of `red` into `trash`, each checked again first (CR5, CR7): no link, the very
/// entry, the same size, its app not running and no program in it now.
pub fn apply_red(
    red: &RedScan,
    ids: &[String],
    procs: Option<&[Proc]>,
    trash: &Path,
    now: SystemTime,
) -> Vec<Done> {
    let mut out = Vec::new();
    for (n, id) in ids.iter().enumerate() {
        let skipped = |reason| Done::Skipped {
            id: id.clone(),
            reason,
        };
        let Some((_, row)) = red.rows.iter().find(|(i, _)| i == id) else {
            out.push(skipped("unknown_id"));
            continue;
        };
        match row.path.symlink_metadata() {
            Ok(m) if dev::is_link(&m) => {
                out.push(skipped("link"));
                continue;
            }
            Ok(_) if dc::ident(&row.path) == Some(row.ident) => {}
            _ => {
                out.push(skipped("changed"));
                continue;
            }
        }
        if let Some(why) = held(procs, row.app.as_deref(), &row.path) {
            out.push(skipped(why));
            continue;
        }
        let got = dev::measure(&row.path, Instant::now() + dev::ROW_LIMIT);
        if !got.complete || got.bytes != row.bytes {
            out.push(skipped("changed"));
            continue;
        }
        let item_name = format!("{}-{}-{n}", dc::secs(now), id);
        let record = json!({
            "from": row.path, "rule": row.what, "bytes": row.bytes, "at": dc::secs(now),
            "level": RED, "confirmed": "typed+fingerprint",
        });
        match dc::move_into(trash, &item_name, &row.path, &record) {
            Ok(()) => out.push(Done::Moved {
                id: id.clone(),
                path: row.path.clone(),
                bytes: row.bytes,
                item: item_name,
            }),
            Err(why) => out.push(skipped(why)),
        }
    }
    out
}

/// The clean log lines of one red clean: each moved (`trashed`) and each left (`skipped`), its
/// `why` the item's word, so its level reads 4.
pub fn log_red(home: &Path, by: &str, red: &RedScan, done: &[Done], now: SystemTime) {
    let event = aib_cleanlog::event_id(now);
    let at = dc::secs(now);
    for d in done {
        let (Done::Moved { id, .. } | Done::Skipped { id, .. }) = d;
        let Some((_, r)) = red.rows.iter().find(|(i, _)| i == id) else {
            continue;
        };
        let path = match d {
            Done::Moved { path, .. } => path.clone(),
            Done::Skipped { .. } => r.path.clone(),
        };
        let mut l = dc::log_line(&event, at, "manual", by, &path, r.what);
        match d {
            Done::Moved { bytes, item, .. } => {
                l.result = "trashed".into();
                l.bytes.trashed = *bytes;
                l.trash_item = item.clone();
                l.restore = "trash".into();
            }
            Done::Skipped { reason, .. } => {
                l.result = "skipped".into();
                l.reason = (*reason).into();
                l.bytes.estimated = r.bytes;
            }
        }
        let _ = aib_cleanlog::append(home, &l);
    }
}

/// The typing window and the fingerprint asked: 202 with the ticket and the card's lines; 403
/// with why when the window cannot be drawn (`no_gui`, never the page's own typing box).
fn asked_red_shown(
    ask: &crate::owner_ok::Ask,
    typed: crate::owner_ok::TypedAsk,
    shown: Value,
) -> Response {
    match crate::owner_ok::ask_typed(ask, typed) {
        crate::owner_ok::Asked::Ticket(t) => {
            let sha = crate::owner_ok::params_sha256(&ask.params);
            let words = crate::owner_ok::plain_words(ask.operation, &ask.params)
                .unwrap_or_else(|| crate::owner_ok::action_words(ask.operation).to_string());
            (
                StatusCode::ACCEPTED,
                Json(
                    json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                    "sha8": sha.get(..8), "words": words, "shown": shown}),
                ),
            )
                .into_response()
        }
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
    }
}

/// `clean_apply_red`, for the built-in page `by`.
pub async fn apply_red_act(st: AppState, body: Value, by: String) -> Response {
    let (ids, ticket) = match asked_red(&body) {
        Ok(v) => v,
        Err(code) => return dc::refuse(StatusCode::BAD_REQUEST, code),
    };
    let Some((home, on)) = dc::plugin_on() else {
        return dc::refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    if !on {
        return dc::refuse(StatusCode::CONFLICT, "plugin_off");
    }
    let now = SystemTime::now();
    let scan = dc::last_scan();
    let red = last_red().filter(|r| {
        dc::secs(now).saturating_sub(r.at) < dc::SCAN_SECS
            && scan.as_ref().is_some_and(|s| s.id == r.scan)
    });
    let Some(red) = red else {
        return dc::refuse(StatusCode::CONFLICT, "scan_expired");
    };
    let others: Vec<String> = scan
        .map(|s| s.rows.into_iter().map(|(i, _)| i).collect())
        .unwrap_or_default();
    if let Err(code) = red_ids(&red, &others, &ids) {
        return dc::refuse(StatusCode::BAD_REQUEST, code);
    }
    let (ask, typed) = red_ask(&red, &ids, by);
    let Some(ticket) = ticket else {
        return asked_red_shown(&ask, typed, red_shown(&red, &ids));
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let log_by = ask.by.clone();
    let done = tokio::task::spawn_blocking(move || {
        let trash = dc::trash_dir(&home);
        let procs = dc::procs_now();
        let done = apply_red(&red, &ids, procs.as_deref(), &trash, SystemTime::now());
        log_red(&home, &log_by, &red, &done, SystemTime::now());
        (done, dc::trash_items(&trash).len())
    })
    .await;
    let Ok((done, in_trash)) = done else {
        return dc::refuse(StatusCode::INTERNAL_SERVER_ERROR, "clean_failed");
    };
    let mut moved = Vec::new();
    let mut skipped = Vec::new();
    let mut bytes = 0u64;
    for d in &done {
        match d {
            Done::Moved {
                id, path, bytes: b, ..
            } => {
                bytes += b;
                moved.push(json!({"id": id, "path": path, "bytes": b}));
            }
            Done::Skipped { id, reason } => skipped.push(json!({"id": id, "reason": reason})),
        }
    }
    crate::seats::side_event(
        &st,
        "disk_clean",
        "clean.applied_red",
        json!({"moved": moved.len(), "bytes": bytes}),
    )
    .await;
    Json(
        json!({"state": "ok", "moved": moved, "skipped": skipped, "moved_bytes": bytes,
        "level": RED, "trash_items": in_trash}),
    )
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    // the tests using it make links and folders (cfg(unix); andywin clippy --all-targets)
    #[cfg(unix)]
    fn put(p: &Path, n: usize) {
        std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        std::fs::write(p, vec![b'x'; n]).expect("file");
    }

    // the tests using it make links and folders (cfg(unix); andywin clippy --all-targets)
    #[cfg(unix)]
    fn proc_named(name: &str) -> Proc {
        Proc {
            name: name.into(),
            ..Proc::default()
        }
    }

    // the tests using it make links and folders (cfg(unix); andywin clippy --all-targets)
    #[cfg(unix)]
    /// The `big` list of `home` as the scan makes it.
    fn big_of(home: &Path) -> Vec<Value> {
        dev::big_list(
            dev::big_places_mac(home),
            None,
            std::time::Duration::from_secs(30),
        )
    }

    // the tests using it make links and folders (cfg(unix); andywin clippy --all-targets)
    #[cfg(unix)]
    fn red_of(home: &Path, procs: &[Proc]) -> (Value, RedScan) {
        scan_red("cs_t", &big_of(home), Some(procs), SystemTime::now())
    }

    /// CR1 (3e53b M1, r3 補): the page sends ids and the ticket only; a typed word, a phrase, a
    /// path or a level of its own refuses the ask. CR10: six ids is `too_many_red`, five is taken.
    #[test]
    fn the_red_clean_takes_ids_only_and_at_most_five() {
        for k in ["phrase", "typed", "path", "level"] {
            let b = json!({"type": APPLY_RED, "ids": ["r_1"], (k): PHRASE});
            assert_eq!(
                asked_red(&b),
                Err("bad_clean_apply_red"),
                "reason: took_{k}"
            );
        }
        let five: Vec<String> = (0..5).map(|n| format!("r_{n}")).collect();
        let six: Vec<String> = (0..6).map(|n| format!("r_{n}")).collect();
        assert_eq!(
            asked_red(&json!({"type": APPLY_RED, "ids": five})).map(|v| v.0.len()),
            Ok(5)
        );
        assert_eq!(
            asked_red(&json!({"type": APPLY_RED, "ids": six})),
            Err("too_many_red"),
            "reason: more_than_five_asked"
        );
        assert_eq!(
            asked_red(&json!({"type": APPLY_RED, "ids": []})),
            Err("bad_clean_apply_red")
        );
    }

    /// CR3 (M2): a green / blue / orange id among the red ones refuses the whole ask, as does an
    /// id no red row has or one sent twice; all red is how many.
    #[test]
    fn a_red_ask_with_any_other_level_is_refused_whole() {
        let row = |id: &str| {
            (
                id.to_string(),
                Red {
                    key: "orbstack".into(),
                    what: "vm_image",
                    app: None,
                    path: PathBuf::from("/x"),
                    bytes: 1,
                    ident: dc::ident(Path::new(".")).expect("ident"),
                },
            )
        };
        let red = RedScan {
            scan: "cs".into(),
            at: 0,
            rows: vec![row("r_a"), row("r_b")],
        };
        let others = vec!["c_green".to_string()];
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(red_ids(&red, &others, &ids(&["r_a", "r_b"])), Ok(2));
        assert_eq!(
            red_ids(&red, &others, &ids(&["r_a", "c_green"])),
            Err("mixed_levels"),
            "reason: mixed_batch_taken"
        );
        assert_eq!(
            red_ids(&red, &others, &ids(&["r_a", "r_zz"])),
            Err("mixed_levels")
        );
        assert_eq!(
            red_ids(&red, &others, &ids(&["r_a", "r_a"])),
            Err("mixed_levels")
        );
    }

    /// CR4: the red ask is its own operation (a green batch's ticket opens no red clean), wired,
    /// typed first, its words aibd's; the fingerprint binds the risk text the window shows.
    #[cfg(unix)]
    #[test]
    fn the_red_ask_is_its_own_operation_and_binds_the_risk_text() {
        let h = tempfile::tempdir().expect("tmp");
        put(&h.path().join(".orbstack").join("data.img"), 4096);
        let (_, red) = red_of(h.path(), &[]);
        let ids: Vec<String> = red.rows.iter().map(|(i, _)| i.clone()).collect();
        assert_eq!(ids.len(), 1);
        let (ask, typed) = red_ask(&red, &ids, "page:t".into());
        assert_eq!(ask.operation, OP_APPLY_RED);
        assert_ne!(
            OP_APPLY_RED,
            dc::OP_APPLY,
            "reason: a_green_ticket_opens_red"
        );
        assert!(crate::owner_ok::WIRED.contains(&OP_APPLY_RED));
        assert!(crate::owner_ok::TYPED_ONLY.contains(&OP_APPLY_RED));
        assert_eq!(typed.phrase, "紅色刪除");
        assert!(typed.body.contains("虛擬機裡的系統"));
        assert!(typed
            .body
            .contains(&h.path().join(".orbstack").display().to_string()));
        let p: Value = serde_json::from_slice(&ask.params).expect("params");
        assert_eq!(
            p["body_sha256"],
            crate::owner_ok::params_sha256(typed.body.as_bytes()),
            "reason: risk_text_not_bound"
        );
        assert_eq!(p["level"], 4);
        assert!(crate::owner_ok::plain_words(OP_APPLY_RED, &ask.params)
            .is_some_and(|w| w.contains("紅色刪除 1 項")));
    }

    /// CR5 (M3): a VM image whose app runs gets no id at the scan and is not moved when the app
    /// started after it; a backup folder a program works in is not moved either.
    #[cfg(unix)]
    #[test]
    fn a_vm_image_is_not_picked_or_moved_while_its_app_runs() {
        let h = tempfile::tempdir().expect("tmp");
        put(&h.path().join(".orbstack").join("data.img"), 4096);
        let (v, _) = red_of(h.path(), &[proc_named("OrbStack Helper")]);
        let row = v
            .as_array()
            .and_then(|a| a.iter().find(|r| r["key"] == "b_orbstack"))
            .cloned()
            .expect("row");
        assert!(row["id"].is_null(), "reason: running_app_image_picked");
        assert_eq!(row["blocked"], "app_running");
        assert_eq!(row["level"], 4);
        let (_, red) = red_of(h.path(), &[]);
        let ids: Vec<String> = red.rows.iter().map(|(i, _)| i.clone()).collect();
        let trash = h.path().join("trash");
        let done = apply_red(
            &red,
            &ids,
            Some(&[proc_named("vmgr")]),
            &trash,
            SystemTime::now(),
        );
        assert!(
            matches!(
                &done[..],
                [Done::Skipped {
                    reason: "app_running",
                    ..
                }]
            ),
            "reason: moved_while_app_runs {done:?}"
        );
        assert!(h.path().join(".orbstack").exists());
        let done = apply_red(&red, &ids, None, &trash, SystemTime::now());
        assert!(matches!(
            &done[..],
            [Done::Skipped {
                reason: "procs_unreadable",
                ..
            }]
        ));
    }

    /// CR7: an item whose size or entry changed since the scan is left (`changed`); the same one
    /// goes into AIB's trash with level 4 and how it was confirmed in its record.
    #[cfg(unix)]
    #[test]
    fn a_red_item_changed_since_the_scan_is_left_and_the_same_one_is_trashed() {
        let h = tempfile::tempdir().expect("tmp");
        let img = h.path().join(".orbstack").join("data.img");
        put(&img, 4096);
        let (_, red) = red_of(h.path(), &[]);
        let ids: Vec<String> = red.rows.iter().map(|(i, _)| i.clone()).collect();
        let trash = h.path().join("trash");
        put(&h.path().join(".orbstack").join("more.img"), 64 * 1024);
        let done = apply_red(&red, &ids, Some(&[]), &trash, SystemTime::now());
        assert!(
            matches!(
                &done[..],
                [Done::Skipped {
                    reason: "changed",
                    ..
                }]
            ),
            "reason: changed_size_moved {done:?}"
        );
        std::fs::remove_file(h.path().join(".orbstack").join("more.img")).expect("rm");
        let done = apply_red(&red, &ids, Some(&[]), &trash, SystemTime::now());
        let [Done::Moved { item, .. }] = &done[..] else {
            panic!("reason: not_moved {done:?}");
        };
        assert!(!h.path().join(".orbstack").exists());
        let rec: Value = serde_json::from_str(
            &std::fs::read_to_string(trash.join(item).join("item.json")).expect("record"),
        )
        .expect("json");
        assert_eq!(rec["level"], 4);
        assert_eq!(rec["confirmed"], "typed+fingerprint");
        assert!(trash.join(item).join("moved").join("data.img").exists());
        // 3e53b REVIEW-reddelete L1: the owner's empty leaves a red item, takes the others
        let green = trash.join("1-c_g-0");
        std::fs::create_dir_all(&green).expect("green");
        std::fs::write(green.join("item.json"), r#"{"from":"/x","rule":"log"}"#).expect("rec");
        let names = dc::emptied_items(&trash);
        assert!(
            !names.contains(item),
            "reason: red_item_emptied_with_one_fingerprint"
        );
        assert!(names.contains(&"1-c_g-0".to_string()));
        assert!(dc::trash_items(&trash).contains(item));
    }

    /// The red rows are only what aibd found itself: a backup folder by its name (never walked
    /// into), no video folder moved whole, every row level 4 with aibd's risk words.
    #[cfg(unix)]
    #[test]
    fn red_rows_are_aibd_s_own_with_its_risk_words() {
        let h = tempfile::tempdir().expect("tmp");
        put(&h.path().join("Ez2-backup").join("secret-name.db"), 10);
        put(&h.path().join("Movies").join("a.mov"), 100);
        let (v, red) = red_of(h.path(), &[]);
        let rows = v.as_array().expect("rows");
        assert!(rows.iter().all(|r| r["level"] == 4));
        assert!(
            rows.iter().all(|r| r["what"] != "video"),
            "reason: movies_folder_red"
        );
        let b = rows.iter().find(|r| r["what"] == "backup").expect("backup");
        assert!(b["id"].is_string());
        assert!(b["risk"]["lose"]
            .as_str()
            .is_some_and(|s| s.contains("備份")));
        assert!(!v.to_string().contains("secret-name"));
        assert_eq!(red.rows.len(), 1);
    }

    /// 預覽試跑 (3e53b PRE-READ-pvtry-rejoin M3): a red delete has no dry plan, so while dry its
    /// ask is `dry_run_unsupported` (owner_ok `ask_with`) and a ticket sent with it is never
    /// approved (`approved_for` reads the switch); what keeps the files is that nothing moves
    /// before that check: the act's only move (`apply_red`) is after it.
    #[test]
    fn a_red_delete_moves_nothing_before_the_owners_yes() {
        let src = include_str!("disk_clean_red.rs");
        let act = &src[src.find("pub async fn apply_red_act(").expect("act")..];
        let act = &act[..act.find("\n}\n").expect("end")];
        let yes = act
            // split, so the act's own line stays the only one of its kind (a knife's anchor)
            .find(concat!(
                "    if !crate::owner_ok::",
                "approved_for(&ticket, &ask) {"
            ))
            .expect("reason: red_act_without_the_owners_yes");
        for w in ["apply_red(", "spawn_blocking(", "trash_dir("] {
            let at = act.find(w).expect(w);
            assert!(yes < at, "reason: red_moves_before_the_yes {w}");
        }
        assert!(
            !crate::dryrun::PLANNED.contains(&OP_APPLY_RED),
            "reason: red_delete_has_a_dry_plan"
        );
    }
}
