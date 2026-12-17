//! Artifacts a seat hands in (DESIGN-artifact-post-aibd-18992-1217 r0–r2; afb95 REVIEW r0 M1 L1
//! N1, r1 cleared; 9ad07 DESIGN-artifact-post r0): a seat posts files it wrote in the shared
//! pending folder, the page shows them as cards under the reply they came with.
//!
//! - `artifact_post {paths[1..8], title?, kind?}` (a seat's own token; the seat is the token's,
//!   never a field: a `seat` key is refused): each path is checked, read without following a link
//!   ([`crate::fs_plain`]) and kept as a row (path, name, kind, bytes, sha256) in
//!   `<data>/artifacts.json`; nothing is copied. Posting the same path again updates its row.
//!   One refusal per path inside the answer's cards: `kind_not_allowed`, `out_of_scope`,
//!   `not_plain`, `missing`, `too_big`.
//! - Scope: `<home>/.ez2-aib/pending` only (afb95 qa L2); a path is absolute or `~/…`, with no
//!   `.` / `..` part, and inside it by parts.
//! - Extensions on an allow list ([`ALLOWED`], afb95 r1 L1); each card says who posted it.
//! - `artifact_list`, `artifact_view`, `file_cards`, `file_view`: the built-in page only.
//! - No thumbnails in this step: html and svg are type cards on every platform (afb95 r1 M1);
//!   pdf too until the listener measurement; a picture is shown by `artifact_view` (checked to
//!   read to its end and its metadata taken out, as a seat's posted picture is).
//! - md / txt: the card's first lines, and `artifact_view`'s text, are withheld when they look
//!   like a secret (`chat_keep::secretish`).
//! - Event `artifact.posted {seat, id, n}`: nothing else (no path, no title).
//!
//! No platform code here: the reads are [`crate::fs_plain`]'s.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const POST: &str = "artifact_post";
pub const LIST: &str = "artifact_list";
pub const VIEW: &str = "artifact_view";
pub const CARDS: &str = "file_cards";
pub const FILE_VIEW: &str = "file_view";
/// The page's acts of this module.
pub const PAGE: [&str; 4] = [LIST, VIEW, CARDS, FILE_VIEW];
/// The event a post writes.
pub const EVENT: &str = "artifact.posted";
/// The file, in aibd's data folder.
pub const FILE: &str = "artifacts.json";
/// Rows a seat may have; one more is refused (`artifacts_full`), none dropped.
pub const SEAT_MAX: usize = 500;
/// Rows in all.
pub const ALL_MAX: usize = 5000;
/// Paths one post names at most.
pub const PATHS_MAX: usize = 8;
/// A title at most (characters).
pub const TITLE_MAX: usize = 80;
/// A file read at post (for its sha256) at most.
pub const READ_MAX: u64 = 64 * 1024 * 1024;
/// A picture `artifact_view` shows at most.
pub const VIEW_IMAGE_MAX: u64 = 4 * 1024 * 1024;
/// A text `artifact_view` shows at most: bytes and lines.
pub const VIEW_TEXT_MAX: u64 = 256 * 1024;
pub const VIEW_LINES: usize = 200;
/// A picture's first bytes read for its width and height.
pub const SIZE_HEAD: u64 = 256 * 1024;
/// A text card's first lines.
pub const HEAD_LINES: usize = 6;
/// A list's items at most, and when not said.
pub const LIST_MAX: usize = 50;
pub const LIST_DEFAULT: usize = 20;
/// The extensions taken (afb95 r1 L1); anything else: `kind_not_allowed`.
pub const ALLOWED: [&str; 11] = [
    "png", "jpg", "jpeg", "webp", "gif", "svg", "html", "htm", "pdf", "md", "txt",
];
const IMAGE: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const TEXT: [&str; 5] = ["md", "txt", "html", "htm", "svg"];
/// What a post may call itself.
pub const KINDS: [&str; 5] = ["screenshot", "page", "doc", "design", "other"];

/// Why an act was refused: status, code, message (never quoting a path, a title or a text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub u16, pub &'static str, pub &'static str);

fn bad(m: &'static str) -> Refused {
    Refused(400, "invalid_request", m)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Doc {
    version: u32,
    /// newest first
    #[serde(default)]
    items: Vec<Row>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Row {
    id: String,
    seat: String,
    at: String,
    title: Option<String>,
    kind: String,
    /// as the seat wrote it (`~/…` or absolute)
    path: String,
    name: String,
    ext: String,
    bytes: u64,
    sha256: String,
    session_id: Option<String>,
    after_n: Option<i64>,
}

/// What the list reads of aibd: a seat's name and whether it is archived; a seat's live session
/// and the n of its last output record.
pub trait Look {
    fn seat(&self, seat: &str) -> Option<(String, bool)>;
    fn session(&self, seat: &str) -> Option<(String, Option<i64>)>;
}

/// Where the reads are: aibd's data folder, the shared pending folder, the home `~/` means.
pub struct Places {
    pub data: PathBuf,
    pub pending: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn load(data: &Path) -> Result<Doc, Refused> {
    let unreadable = Refused(
        500,
        "artifacts_unreadable",
        "the artifacts file cannot be read",
    );
    match crate::fs_plain::read(&data.join(FILE), 64 * 1024 * 1024) {
        Ok(b) => match serde_json::from_slice::<Doc>(&b) {
            Ok(d) if d.version == 1 => Ok(d),
            _ => Err(unreadable),
        },
        Err(_) if !data.join(FILE).exists() => Ok(Doc {
            version: 1,
            items: Vec::new(),
        }),
        Err(_) => Err(unreadable),
    }
}

fn save(data: &Path, d: &Doc) -> Result<(), Refused> {
    let bytes = serde_json::to_vec(d).map_err(|_| Refused(500, "internal", "not written"))?;
    crate::platform::write_private_file(&data.join(FILE), &bytes)
        .map_err(|_| Refused(500, "internal", "the artifacts file was not written"))
}

fn only(body: &Value, keys: &[&str]) -> Result<(), Refused> {
    let o = body.as_object().ok_or(bad("body must be a JSON object"))?;
    if o.keys().all(|k| k == "type" || keys.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(bad("a key this act does not take"))
    }
}

/// A seat id as aibd writes them.
fn id_like(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A path as a seat writes one: absolute or `~/…`, no `.` / `..` part, a file name.
pub fn path_of(tok: &str, home: Option<&Path>) -> Option<PathBuf> {
    let p = if let Some(rest) = tok.strip_prefix("~/") {
        home?.join(rest)
    } else if Path::new(tok).is_absolute() {
        PathBuf::from(tok)
    } else {
        return None;
    };
    let plain = p.components().all(|c| {
        !matches!(
            c,
            std::path::Component::CurDir | std::path::Component::ParentDir
        )
    });
    (plain && p.file_name().is_some() && !tok.contains('\0')).then_some(p)
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// A path as the page shows it: under the home, `~/…`.
fn shown(p: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| p.strip_prefix(h).ok()) {
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => p.to_string_lossy().into_owned(),
    }
}

/// What is at `p`: a plain file and its length, missing, or not a plain file (a link, a folder).
enum There {
    Plain(u64),
    Missing,
    NotPlain,
}

fn there(p: &Path) -> There {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_file() && !m.file_type().is_symlink() => There::Plain(m.len()),
        Ok(_) => There::NotPlain,
        Err(_) => There::Missing,
    }
}

/// A text's first lines, or withheld when anything in them looks like a secret.
fn head_of(p: &Path) -> (Vec<String>, bool) {
    let Ok((b, _)) = crate::fs_plain::read_head(p, 16 * 1024) else {
        return (Vec::new(), false);
    };
    let t = String::from_utf8_lossy(&b);
    let lines: Vec<String> = t.lines().take(HEAD_LINES).map(str::to_owned).collect();
    if lines.iter().any(|l| crate::chat_keep::secretish(l)) {
        (Vec::new(), true)
    } else {
        (lines, false)
    }
}

/// One card, the same shape as 問答's (QA-FIXTURE card.image / card.file) plus `posted_by`.
/// `sha` is the row's when known (a list), else read now (≤ [`READ_MAX`]).
fn card(
    path: &Path,
    as_written: &str,
    places: &Places,
    posted_by: &str,
    from: &str,
    known_sha: Option<&str>,
) -> Value {
    let name = name_of(path);
    let ext = ext_of(path);
    let in_scope = places
        .pending
        .as_deref()
        .is_some_and(|r| crate::fs_plain::plain_under(r, path));
    let shown = if as_written.is_empty() {
        shown(path, places.home.as_deref())
    } else {
        as_written.to_owned()
    };
    if !in_scope {
        return json!({"kind": "file", "path": shown, "name": name, "ext": ext, "bytes": null,
            "in_scope": false, "thumb_sha": null, "missing": null, "posted_by": posted_by,
            "from": from});
    }
    let (bytes, missing) = match there(path) {
        There::Plain(n) => (Some(n), false),
        There::Missing => (None, true),
        There::NotPlain => {
            return json!({"kind": "file", "path": shown, "name": name, "ext": ext,
                "refused": "not_plain", "posted_by": posted_by, "from": from});
        }
    };
    if IMAGE.contains(&ext.as_str()) && !missing {
        // its size from its first bytes only, its sha the row's (afb95 REVIEW-r45 L1): a list
        // or a reply's cards never read whole pictures
        let (w, h) = crate::fs_plain::read_head(path, SIZE_HEAD)
            .ok()
            .and_then(|(b, _)| crate::media::size_of(&b))
            .map_or((None, None), |(w, h)| (Some(w), Some(h)));
        let sha = known_sha.map(str::to_owned);
        return json!({"kind": "image", "sha": sha, "name": name, "w": w, "h": h,
            "bytes": bytes, "in_scope": true, "posted_by": posted_by, "from": from});
    }
    let mut c = json!({"kind": "file", "path": shown, "name": name, "ext": ext, "bytes": bytes,
        "in_scope": true, "thumb_sha": null, "missing": missing, "posted_by": posted_by,
        "from": from});
    if matches!(ext.as_str(), "md" | "txt") && !missing {
        let (head, withheld) = head_of(path);
        c["head"] = json!(head);
        c["secret_withheld"] = json!(withheld);
    }
    c
}

/// One path of a post: its row, or why not (the refusal word).
fn checked(tok: &str, places: &Places) -> Result<(PathBuf, String, u64), &'static str> {
    let p = path_of(tok, places.home.as_deref()).ok_or("out_of_scope")?;
    if !ALLOWED.contains(&ext_of(&p).as_str()) {
        return Err("kind_not_allowed");
    }
    if !places
        .pending
        .as_deref()
        .is_some_and(|r| crate::fs_plain::plain_under(r, &p))
    {
        return Err("out_of_scope");
    }
    match there(&p) {
        There::Missing => return Err("missing"),
        There::NotPlain => return Err("not_plain"),
        There::Plain(_) => {}
    }
    let b = crate::fs_plain::read(&p, READ_MAX).map_err(|e| match e {
        crate::fs_plain::Plain::TooBig => "too_big",
        crate::fs_plain::Plain::Unsafe => "not_plain",
    })?;
    Ok((p, crate::media::sha_hex(&b), b.len() as u64))
}

fn kind_for(ext: &str) -> &'static str {
    match ext {
        "png" | "jpg" | "jpeg" | "webp" | "gif" => "screenshot",
        "html" | "htm" => "page",
        "svg" => "design",
        _ => "doc",
    }
}

/// A post's answer and, when anything was kept, the event's `(first id, n)`.
pub type Posted = (Value, Option<(String, usize)>);

/// `artifact_post` from `seat` (the token's).
pub fn post(places: &Places, seat: &str, body: &Value, look: &dyn Look) -> Result<Posted, Refused> {
    only(body, &["paths", "title", "kind"])?;
    let paths: Vec<&str> = body
        .get("paths")
        .and_then(Value::as_array)
        .filter(|a| (1..=PATHS_MAX).contains(&a.len()))
        .ok_or(bad("paths is a list of 1 to 8 paths"))?
        .iter()
        .map(|v| v.as_str().ok_or(bad("each path is text")))
        .collect::<Result<_, _>>()?;
    let title = match body.get("title") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => {
            let t = t.trim().to_owned();
            if t.chars().count() > TITLE_MAX || t.chars().any(char::is_control) {
                return Err(bad("title is one line of at most 80 characters"));
            }
            (!t.is_empty()).then_some(t)
        }
        Some(_) => return Err(bad("title is text")),
    };
    let kind = match body.get("kind") {
        None | Some(Value::Null) => None,
        Some(Value::String(k)) if KINDS.contains(&k.as_str()) => Some(k.clone()),
        Some(_) => return Err(bad("kind is screenshot, page, doc, design or other")),
    };
    let _g = lock();
    let mut d = load(&places.data)?;
    let (session_id, after_n) = match look.session(seat) {
        Some((s, n)) => (Some(s), n),
        None => (None, None),
    };
    let at = crate::sessions::now_rfc3339();
    let mut cards = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    for tok in paths {
        let (p, sha, bytes) = match checked(tok, places) {
            Ok(x) => x,
            Err(why) => {
                cards.push(json!({"card": {"kind": "file", "path": tok,
                    "name": path_of(tok, places.home.as_deref()).map(|p| name_of(&p)),
                    "refused": why, "posted_by": seat, "from": "post"}}));
                continue;
            }
        };
        let ext = ext_of(&p);
        let row_kind = kind.clone().unwrap_or_else(|| kind_for(&ext).to_owned());
        let same = d.items.iter().position(|r| r.seat == seat && r.path == tok);
        let id = match same {
            Some(i) => d.items.remove(i).id,
            None => {
                let mine = d.items.iter().filter(|r| r.seat == seat).count();
                if mine >= SEAT_MAX || d.items.len() >= ALL_MAX {
                    return Err(Refused(
                        409,
                        "artifacts_full",
                        "500 artifacts a seat and 5000 in all are kept",
                    ));
                }
                crate::sessions::new_id("art_").map_err(|_| Refused(500, "internal", "no id"))?
            }
        };
        d.items.insert(
            0,
            Row {
                id: id.clone(),
                seat: seat.to_owned(),
                at: at.clone(),
                title: title.clone(),
                kind: row_kind,
                path: tok.to_owned(),
                name: name_of(&p),
                ext,
                bytes,
                sha256: sha.clone(),
                session_id: session_id.clone(),
                after_n,
            },
        );
        cards.push(json!({"id": id, "card": card(&p, tok, places, seat, "post", Some(&sha))}));
        kept.push(id);
    }
    if !kept.is_empty() {
        save(&places.data, &d)?;
    }
    let event = kept.first().map(|id| (id.clone(), kept.len()));
    Ok((json!({"ok": !kept.is_empty(), "cards": cards}), event))
}

/// A row as the list gives it.
fn item(r: &Row, places: &Places, look: &dyn Look) -> Value {
    let (seat_name, archived) = look.seat(&r.seat).unwrap_or_default();
    let p = path_of(&r.path, places.home.as_deref()).unwrap_or_default();
    json!({"id": r.id, "seat": r.seat, "seat_name": seat_name, "archived": archived,
        "at": r.at, "title": r.title, "kind": r.kind, "session_id": r.session_id,
        "after_n": r.after_n,
        "card": card(&p, &r.path, places, &r.seat, "post", Some(&r.sha256))})
}

/// `artifact_list {scope: "seat"|"all", seat?, before?, limit?}`, newest first.
pub fn list(places: &Places, body: &Value, look: &dyn Look) -> Result<Value, Refused> {
    only(body, &["scope", "seat", "before", "limit"])?;
    let seat = match (body.get("scope").and_then(Value::as_str), body.get("seat")) {
        (Some("all"), None) => None,
        (Some("seat"), Some(Value::String(s))) if id_like(s) => Some(s.clone()),
        _ => return Err(bad("scope is \"all\", or \"seat\" with a seat")),
    };
    let before = match body.get("before") {
        None | Some(Value::Null) => None,
        Some(Value::String(b)) if (10..=40).contains(&b.len()) => Some(b.clone()),
        Some(_) => return Err(bad("before is an RFC 3339 time")),
    };
    let limit = match body.get("limit") {
        None | Some(Value::Null) => LIST_DEFAULT,
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (1..=LIST_MAX).contains(n))
            .ok_or(bad("limit is 1 to 50"))?,
    };
    let d = {
        let _g = lock();
        load(&places.data)?
    };
    let mine = |r: &&Row| seat.as_deref().is_none_or(|s| r.seat == s);
    let wanted: Vec<&Row> = d
        .items
        .iter()
        .filter(mine)
        .filter(|r| before.as_deref().is_none_or(|b| r.at.as_str() < b))
        .collect();
    let items: Vec<Value> = wanted
        .iter()
        .take(limit)
        .map(|r| item(r, places, look))
        .collect();
    let seat_count = seat
        .as_deref()
        .map(|s| d.items.iter().filter(|r| r.seat == s).count());
    Ok(json!({
        "items": items,
        "more": wanted.len() > limit,
        "count": {"seat": seat_count, "all": d.items.len()},
        "full": {"seat": seat_count.map(|n| n >= SEAT_MAX), "all": d.items.len() >= ALL_MAX},
    }))
}

/// What a file shows: a picture (checked to read to its end, metadata out), a text's first lines,
/// or a pdf's `too_big`.
fn view_of(p: &Path) -> Value {
    let ext = ext_of(p);
    match there(p) {
        There::Missing => return json!({"missing": true}),
        There::NotPlain => return json!({"refused": "not_plain"}),
        There::Plain(_) => {}
    }
    if IMAGE.contains(&ext.as_str()) {
        let Ok(b) = crate::fs_plain::read(p, VIEW_IMAGE_MAX) else {
            return json!({"too_big": true});
        };
        let Some(mime) = crate::media::sniff(&b) else {
            return json!({"refused": "not_a_picture"});
        };
        if crate::media::seat_clean(&b).is_err() || crate::media::too_big(&b) {
            return json!({"refused": "not_clean"});
        }
        let kept = crate::media::without_meta(&b);
        return json!({"mime": mime,
            "b64": base64::engine::general_purpose::STANDARD.encode(kept.as_ref())});
    }
    if TEXT.contains(&ext.as_str()) {
        let Ok((b, more)) = crate::fs_plain::read_head(p, VIEW_TEXT_MAX) else {
            return json!({"refused": "not_plain"});
        };
        let t = String::from_utf8_lossy(&b);
        let lines: Vec<&str> = t.lines().collect();
        let truncated = more || lines.len() > VIEW_LINES;
        let text = lines
            .iter()
            .take(VIEW_LINES)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        if crate::chat_keep::secretish(&text) {
            return json!({"secret_withheld": true});
        }
        return json!({"text": text, "truncated": truncated});
    }
    json!({"too_big": true})
}

/// `artifact_view {id}`.
pub fn view(places: &Places, body: &Value) -> Result<Value, Refused> {
    only(body, &["id"])?;
    let id = body
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| id_like(s))
        .ok_or(bad("id is an artifact's id"))?;
    let d = {
        let _g = lock();
        load(&places.data)?
    };
    let r =
        d.items
            .iter()
            .find(|r| r.id == id)
            .ok_or(Refused(404, "not_found", "no such artifact"))?;
    let p = path_of(&r.path, places.home.as_deref())
        .filter(|p| {
            places
                .pending
                .as_deref()
                .is_some_and(|root| crate::fs_plain::plain_under(root, p))
        })
        .ok_or(Refused(
            403,
            "out_of_scope",
            "not in the shared pending folder",
        ))?;
    Ok(view_of(&p))
}

/// `file_cards {seat, paths[..8]}`: the cards of paths found in a reply's text; nothing kept.
pub fn file_cards(places: &Places, body: &Value) -> Result<Value, Refused> {
    only(body, &["seat", "paths"])?;
    let seat = body
        .get("seat")
        .and_then(Value::as_str)
        .filter(|s| id_like(s))
        .ok_or(bad("seat is a seat id"))?;
    let paths = body
        .get("paths")
        .and_then(Value::as_array)
        .filter(|a| a.len() <= PATHS_MAX)
        .ok_or(bad("paths is a list of at most 8 paths"))?;
    let mut cards = Vec::new();
    for v in paths {
        let tok = v.as_str().ok_or(bad("each path is text"))?;
        let Some(p) = path_of(tok, places.home.as_deref()) else {
            cards.push(
                json!({"kind": "file", "path": tok, "refused": "out_of_scope",
                "posted_by": seat, "from": "reply"}),
            );
            continue;
        };
        cards.push(card(&p, tok, places, seat, "reply", None));
    }
    Ok(json!({ "cards": cards }))
}

/// `file_view {seat, path}`: as `artifact_view`, by path; in scope only.
pub fn file_view(places: &Places, body: &Value) -> Result<Value, Refused> {
    only(body, &["seat", "path"])?;
    body.get("seat")
        .and_then(Value::as_str)
        .filter(|s| id_like(s))
        .ok_or(bad("seat is a seat id"))?;
    let tok = body
        .get("path")
        .and_then(Value::as_str)
        .ok_or(bad("path is text"))?;
    let out = Refused(403, "out_of_scope", "not in the shared pending folder");
    let p = path_of(tok, places.home.as_deref()).ok_or(out.clone())?;
    // a reply's path: inside pending with no link at any level (afb95 REVIEW-r45 M1)
    let inside = places
        .pending
        .as_deref()
        .is_some_and(|root| crate::fs_plain::plain_under(root, &p));
    if !inside {
        return Err(out);
    }
    if !ALLOWED.contains(&ext_of(&p).as_str()) {
        return Err(Refused(403, "kind_not_allowed", "not a kind shown here"));
    }
    Ok(view_of(&p))
}

/// A seat's `artifact_post` (its own token).
pub fn is_post(body: &Value) -> bool {
    body.get("type").and_then(Value::as_str) == Some(POST)
}

/// One of the page's acts of this module (a seat's token is refused them: page_only).
pub fn is_page_act(body: &Value) -> bool {
    body.get("type")
        .and_then(Value::as_str)
        .is_some_and(|k| PAGE.contains(&k))
}

/// The page's act `kind` on `places`.
pub fn page_act(
    places: &Places,
    kind: &str,
    body: &Value,
    look: &dyn Look,
) -> Result<Value, Refused> {
    match kind {
        LIST => list(places, body, look),
        VIEW => view(places, body),
        CARDS => file_cards(places, body),
        FILE_VIEW => file_view(places, body),
        _ => Err(bad("not an artifact act")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    struct L;
    impl Look for L {
        fn seat(&self, seat: &str) -> Option<(String, bool)> {
            Some((format!("名-{seat}"), false))
        }
        fn session(&self, _: &str) -> Option<(String, Option<i64>)> {
            Some(("s_0000000000000001".to_owned(), Some(41)))
        }
    }

    struct T {
        _t: tempfile::TempDir,
        places: Places,
        home: PathBuf,
    }

    fn places() -> T {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let pending = home.join(".ez2-aib").join("pending");
        let data = t.path().join("data");
        std::fs::create_dir_all(&pending).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        T {
            places: Places {
                data,
                pending: Some(pending),
                home: Some(home.clone()),
            },
            home,
            _t: t,
        }
    }

    fn pending(t: &T) -> PathBuf {
        t.places.pending.clone().unwrap()
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0123456789";

    /// art_scope_pending_only / art_ext_allow_list: a file in pending is kept; one outside is
    /// not read (out_of_scope); a .env or .json is refused; a png goes; a `..` part is refused.
    #[test]
    fn only_allowed_files_in_pending_are_kept() {
        let t = places();
        std::fs::write(pending(&t).join("a.md"), "# 標題\n內容\n").unwrap();
        std::fs::write(pending(&t).join("b.png"), PNG).unwrap();
        std::fs::write(pending(&t).join("c.env"), "X=1").unwrap();
        std::fs::write(pending(&t).join("d.json"), "{}").unwrap();
        std::fs::write(t.home.join("out.md"), "outside").unwrap();
        let body = json!({"type": POST, "paths": [
            "~/.ez2-aib/pending/a.md", "~/.ez2-aib/pending/b.png", "~/.ez2-aib/pending/c.env",
            "~/.ez2-aib/pending/d.json", "~/out.md", "~/.ez2-aib/pending/../out.md"]});
        let (v, ev) = post(&t.places, "seat_a", &body, &L).unwrap();
        let cards = v["cards"].as_array().unwrap();
        let refused: Vec<&str> = cards
            .iter()
            .map(|c| c["card"]["refused"].as_str().unwrap_or("-"))
            .collect();
        assert_eq!(
            refused,
            [
                "-",
                "-",
                "kind_not_allowed",
                "kind_not_allowed",
                "out_of_scope",
                "out_of_scope"
            ],
            "reason: scope_or_kind {v}"
        );
        assert_eq!(cards[0]["card"]["head"][0], "# 標題");
        assert_eq!(cards[1]["card"]["kind"], "image");
        assert_eq!(ev.unwrap().1, 2, "reason: event_n");
        let file = std::fs::read_to_string(t.places.data.join(FILE)).unwrap();
        assert!(!file.contains("outside"), "reason: outside_read");
    }

    /// art_no_follow: a link in pending pointing outside is refused not_plain; nothing is read.
    #[cfg(unix)]
    #[test]
    fn a_link_in_pending_is_refused() {
        let t = places();
        std::fs::write(t.home.join("secret.md"), "outside").unwrap();
        std::os::unix::fs::symlink(t.home.join("secret.md"), pending(&t).join("l.md")).unwrap();
        let (v, ev) = post(
            &t.places,
            "seat_a",
            &json!({"type": POST, "paths": ["~/.ez2-aib/pending/l.md"]}),
            &L,
        )
        .unwrap();
        assert_eq!(
            v["cards"][0]["card"]["refused"], "not_plain",
            "reason: link_followed {v}"
        );
        assert!(ev.is_none());
        let fv = file_view(
            &t.places,
            &json!({"type": FILE_VIEW, "seat": "seat_a", "path": "~/.ez2-aib/pending/l.md"}),
        )
        .unwrap();
        assert_eq!(fv["refused"], "not_plain", "reason: link_followed {fv}");
    }

    /// afb95 REVIEW-r45 M1: a folder in pending that is a link elsewhere: a post through it is
    /// refused and no row is kept; file_view and file_cards do not read through it.
    #[cfg(unix)]
    #[test]
    fn a_folder_link_in_pending_is_not_inside() {
        let t = places();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::write(elsewhere.path().join("notes.md"), "outside words").unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), pending(&t).join("x")).unwrap();
        let path = "~/.ez2-aib/pending/x/notes.md";
        let (v, ev) = post(
            &t.places,
            "seat_a",
            &json!({"type": POST, "paths": [path]}),
            &L,
        )
        .unwrap();
        assert_eq!(
            v["cards"][0]["card"]["refused"], "out_of_scope",
            "reason: folder_link_taken {v}"
        );
        assert!(ev.is_none(), "reason: folder_link_taken");
        assert!(
            load(&t.places.data).unwrap().items.is_empty(),
            "reason: folder_link_taken"
        );
        let fv = file_view(
            &t.places,
            &json!({"type": FILE_VIEW, "seat": "seat_a", "path": path}),
        );
        assert_eq!(fv.unwrap_err().0, 403, "reason: folder_link_read");
        let c = file_cards(
            &t.places,
            &json!({"type": CARDS, "seat": "seat_a", "paths": [path]}),
        )
        .unwrap();
        assert_eq!(c["cards"][0]["in_scope"], false, "reason: folder_link_read");
        assert!(
            !c.to_string().contains("outside words"),
            "reason: folder_link_read"
        );
    }

    /// art_seat_is_the_tokens: a `seat` key is refused; the row's seat is the poster's.
    #[test]
    fn the_seat_is_the_tokens() {
        let t = places();
        std::fs::write(pending(&t).join("a.txt"), "x").unwrap();
        let e = post(
            &t.places,
            "seat_a",
            &json!({"type": POST, "seat": "seat_b", "paths": ["~/.ez2-aib/pending/a.txt"]}),
            &L,
        )
        .unwrap_err();
        assert_eq!(e.0, 400, "reason: seat_field_taken");
        post(
            &t.places,
            "seat_a",
            &json!({"type": POST, "paths": ["~/.ez2-aib/pending/a.txt"]}),
            &L,
        )
        .unwrap();
        let l = list(&t.places, &json!({"type": LIST, "scope": "all"}), &L).unwrap();
        assert_eq!(l["items"][0]["seat"], "seat_a");
        assert_eq!(
            l["items"][0]["card"]["posted_by"], "seat_a",
            "reason: poster_not_said"
        );
        assert_eq!(l["items"][0]["session_id"], "s_0000000000000001");
        assert_eq!(l["items"][0]["after_n"], 41);
    }

    /// Posting the same path again updates its row (same id); the list is newest first, by seat
    /// or all, with its counts.
    #[test]
    fn the_same_path_again_is_one_row() {
        let t = places();
        std::fs::write(pending(&t).join("a.txt"), "one").unwrap();
        std::fs::write(pending(&t).join("b.txt"), "b").unwrap();
        let p = |path: &str| json!({"type": POST, "paths": [path], "title": "第一版"});
        let (v1, _) = post(&t.places, "seat_a", &p("~/.ez2-aib/pending/a.txt"), &L).unwrap();
        post(&t.places, "seat_b", &p("~/.ez2-aib/pending/b.txt"), &L).unwrap();
        std::fs::write(pending(&t).join("a.txt"), "two!").unwrap();
        let (v2, _) = post(&t.places, "seat_a", &p("~/.ez2-aib/pending/a.txt"), &L).unwrap();
        assert_eq!(
            v1["cards"][0]["id"], v2["cards"][0]["id"],
            "reason: same_path_new_row"
        );
        let all = list(&t.places, &json!({"type": LIST, "scope": "all"}), &L).unwrap();
        assert_eq!(all["count"]["all"], 2, "reason: same_path_new_row");
        assert_eq!(all["items"][0]["card"]["bytes"], 4);
        let mine = list(
            &t.places,
            &json!({"type": LIST, "scope": "seat", "seat": "seat_b"}),
            &L,
        )
        .unwrap();
        assert_eq!(mine["items"].as_array().unwrap().len(), 1);
        assert_eq!(mine["count"]["seat"], 1);
        assert_eq!(mine["items"][0]["title"], "第一版");
        assert_eq!(mine["items"][0]["seat_name"], "名-seat_b");
    }

    /// art_full_refuses: the 501st of a seat is refused and none is dropped.
    #[test]
    fn a_full_seat_is_refused_and_nothing_dropped() {
        let t = places();
        let mut d = Doc {
            version: 1,
            items: Vec::new(),
        };
        for i in 0..SEAT_MAX {
            d.items.push(Row {
                id: format!("art_{i:016}"),
                seat: "seat_a".into(),
                at: "2026-12-17T00:00:00Z".into(),
                title: None,
                kind: "doc".into(),
                path: format!("~/.ez2-aib/pending/{i}.txt"),
                name: format!("{i}.txt"),
                ext: "txt".into(),
                bytes: 1,
                sha256: String::new(),
                session_id: None,
                after_n: None,
            });
        }
        save(&t.places.data, &d).unwrap();
        std::fs::write(pending(&t).join("new.txt"), "x").unwrap();
        let e = post(
            &t.places,
            "seat_a",
            &json!({"type": POST, "paths": ["~/.ez2-aib/pending/new.txt"]}),
            &L,
        )
        .unwrap_err();
        assert_eq!(e.1, "artifacts_full", "reason: full_not_refused");
        assert_eq!(
            load(&t.places.data).unwrap().items.len(),
            SEAT_MAX,
            "reason: dropped"
        );
        // another seat still posts
        assert!(post(
            &t.places,
            "seat_b",
            &json!({"type": POST, "paths": ["~/.ez2-aib/pending/new.txt"]}),
            &L
        )
        .is_ok());
    }

    /// N3 final rule (9ad07 / afb95): a key that starts with `/` and has `/` inside, on a line of
    /// its own, is withheld in the card's head and in the view (the first rule cut it into parts
    /// and showed it).
    #[test]
    fn a_key_that_starts_with_a_slash_is_withheld_in_card_and_view() {
        let t = places();
        std::fs::write(
            pending(&t).join("s.md"),
            "# 金鑰\n/DiGwFEz8hqForyH/rOxzyd/x+E+CY3p7xf2ztMaKJy4=\n",
        )
        .unwrap();
        let v = file_view(
            &t.places,
            &json!({"type": FILE_VIEW, "seat": "seat_a", "path": "~/.ez2-aib/pending/s.md"}),
        )
        .unwrap();
        assert_eq!(v["secret_withheld"], true, "reason: slash_key_in_view");
        let c = file_cards(
            &t.places,
            &json!({"type": CARDS, "seat": "seat_a", "paths": ["~/.ez2-aib/pending/s.md"]}),
        )
        .unwrap();
        assert_eq!(
            c["cards"][0]["head"],
            json!([]),
            "reason: slash_key_in_card"
        );
        assert_eq!(c["cards"][0]["secret_withheld"], true);
    }

    /// A text looking like a secret is withheld in the card and the view; a picture's view is
    /// the picture checked; a pdf is too_big; html is its source text.
    #[test]
    fn views_withhold_secrets_and_show_source_only() {
        let t = places();
        std::fs::write(
            pending(&t).join("k.md"),
            "token ghp_abcdefghijklmnopqrstuvwxyz0123\n",
        )
        .unwrap();
        std::fs::write(pending(&t).join("p.html"), "<script>x</script>\n<p>頁</p>").unwrap();
        std::fs::write(pending(&t).join("d.pdf"), "%PDF-1.4").unwrap();
        let fv = |p: &str| {
            file_view(
                &t.places,
                &json!({"type": FILE_VIEW, "seat": "seat_a", "path": format!("~/.ez2-aib/pending/{p}")}),
            )
            .unwrap()
        };
        assert_eq!(fv("k.md")["secret_withheld"], true, "reason: secret_shown");
        assert_eq!(fv("p.html")["text"], "<script>x</script>\n<p>頁</p>");
        assert_eq!(fv("d.pdf")["too_big"], true);
        let c = file_cards(
            &t.places,
            &json!({"type": CARDS, "seat": "seat_a", "paths": ["~/.ez2-aib/pending/k.md", "~/x.md"]}),
        )
        .unwrap();
        assert_eq!(
            c["cards"][0]["secret_withheld"], true,
            "reason: secret_shown"
        );
        assert_eq!(c["cards"][0]["head"], json!([]), "reason: secret_shown");
        assert_eq!(c["cards"][1]["in_scope"], false);
        assert_eq!(c["cards"][1]["bytes"], Value::Null, "reason: outside_read");
        let out = file_view(
            &t.places,
            &json!({"type": FILE_VIEW, "seat": "seat_a", "path": "~/x.md"}),
        );
        assert_eq!(out.unwrap_err().1, "out_of_scope", "reason: outside_read");
    }
}
