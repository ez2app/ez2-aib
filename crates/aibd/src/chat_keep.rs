//! The chat tools' sent history and favourites (IFACE-chat-tools-aibd-a9136-1121 rows 14–20;
//! 5b560 12-09: 「收藏只要升級或重開就不見」, the page had them only in its memory because aibd had
//! none of these acts). One JSON file in the data folder, owner only, written whole and put in
//! place by a rename ([`crate::platform::write_private_file`]); no database table, so an update
//! carries no migration. The built-in page in this pairing only. Text that looks like a
//! password or a token is never kept (the page's `SECRETISH`, checked here too). Neither the
//! texts nor the tags are logged.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const FAV_ADD: &str = "fav_add";
pub const FAV_LIST: &str = "fav_list";
pub const FAV_TAG: &str = "fav_tag";
pub const FAV_DELETE: &str = "fav_delete";
pub const FAV_EDIT: &str = "fav_edit";
pub const FAV_MOVE: &str = "fav_move";
pub const FAV_CATS_GET: &str = "fav_cats_get";
pub const FAV_CATS_SET: &str = "fav_cats_set";
/// r9-2 (aeb5c MOCK-cmdbar ②④⑥, 18992 12-09): the pinned favourites' order, whole.
pub const FAV_PIN_ORDER: &str = "fav_pin_order";
/// 9ad07 12-15: the 「/」 menu's 最近使用, kept across a reload (the page keeps nothing in the
/// browser): the whole list, newest first.
pub const SLASH_RECENT_GET: &str = "slash_recent_get";
pub const SLASH_RECENT_SET: &str = "slash_recent_set";
/// Names kept in 最近使用 at most; more is refused, none dropped unasked.
pub const SLASH_RECENT_MAX: usize = 10;
pub const HISTORY_LIST: &str = "send_history_list";
pub const HISTORY_DELETE: &str = "send_history_delete";

/// The file, in aibd's data folder.
pub const FILE: &str = "chat-keep.json";
/// Sent history kept (and listed), newest first.
pub const HISTORY_MAX: usize = 100;
/// Favourites one `fav_list` gives, newest first.
pub const FAV_LIST_MAX: usize = 50;
/// Favourites kept at most; one more is refused (`favorites_full`), none is dropped unasked.
pub const FAV_KEEP_MAX: usize = 1000;
/// A favourite's or a sent text's length at most (bytes); a longer sent text is not kept.
pub const TEXT_MAX: usize = 64 * 1024;
/// A tag's length at most (characters).
pub const TAG_MAX: usize = 40;
/// A search's length at most (characters).
pub const Q_MAX: usize = 100;
/// The person's own categories at most (5b560 12-09 point 4); each name at most [`TAG_MAX`].
pub const CATS_MAX: usize = 50;
/// A favourite's abbreviation at most (characters, after trimming); unique, any case.
pub const ABBR_MAX: usize = 8;
/// Favourites pinned to the command bar at most; one more is refused (`pin_full`).
pub const PIN_MAX: usize = 24;
/// DESIGN-sent-count-autofav r1: the shape the history is merged into once.
pub const SHAPE: u32 = 2;
/// Counts kept of sentences pushed out of the history (§2-8).
pub const COUNTS_MAX: usize = 1000;
/// idem_keys remembered as counted.
pub const IDEM_MAX: usize = 200;
/// A sentence is made a favourite on its own when sent more than this many times (§2-4).
pub const AUTO_FAV_AFTER: u64 = 5;
/// The category an automatic favourite goes in.
pub const AUTO_TAG: &str = "常用";
/// The key's file, beside the chat-keep file (32 random bytes, owner only).
pub const KEY_FILE: &str = "chat-keep.key";
/// The folder the older file is copied to before it is merged (owner-only copies).
pub const BACKUP_DIR: &str = "chat-keep-backup";

/// Why an act was refused: status, code, message (the message never quotes the text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub u16, pub &'static str, pub &'static str);

fn bad(m: &'static str) -> Refused {
    Refused(400, "invalid_request", m)
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
struct Doc {
    version: u32,
    #[serde(default)]
    next_n: u64,
    #[serde(default)]
    history: Vec<Sent>,
    /// In the order the page shows them (a new one first; `fav_move` reorders).
    #[serde(default)]
    favorites: Vec<Fav>,
    /// The person's own categories, in their order.
    #[serde(default)]
    cats: Vec<String>,
    /// The 「/」 menu's 最近使用, newest first ([`SLASH_RECENT_SET`]).
    #[serde(default)]
    slash_recent: Vec<String>,
    /// DESIGN-sent-count-autofav r1: the shape of the sent history ([`SHAPE`]); older files are
    /// merged once ([`merge_old`]). Not `version` (an older aibd refuses a file whose `version`
    /// is not 1).
    #[serde(default)]
    v: u32,
    /// The counts of sentences pushed out of the history: keyed by an HMAC of the sentence (afb95
    /// L1), no text, at most [`COUNTS_MAX`], the least recently used dropped first.
    #[serde(default)]
    counts: Vec<Counted>,
    /// Sentences whose automatic favourite the person took off (by the same HMAC): never added
    /// automatically again (§2-5).
    #[serde(default)]
    auto_off: Vec<String>,
    /// The idem_keys already counted, newest last (afb95 L3), at most [`IDEM_MAX`].
    #[serde(default)]
    idem_seen: Vec<String>,
}

/// One sentence's count when it is no longer in the history (no text, its HMAC only).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Counted {
    h: String,
    count: u64,
    at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Sent {
    n: u64,
    text: String,
    at: String,
    /// How many times the person sent this sentence (§2-2).
    #[serde(default = "one")]
    count: u64,
    /// The seat it went to last (a seat id; never in an event or a log: afb95 N1).
    #[serde(default)]
    to: String,
}

fn one() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Fav {
    fav_id: String,
    message_id: String,
    seat_id: String,
    text: String,
    tag: String,
    at: String,
    /// r9-2: the command bar's short name ("" none)
    #[serde(default)]
    abbr: String,
    /// r9-2: on the command bar
    #[serde(default)]
    pinned: bool,
    /// r9-2: its place there, smallest first; `None` when not pinned
    #[serde(default)]
    pin_order: Option<u64>,
    /// How many times its sentence was sent (0: never sent through the page since).
    #[serde(default)]
    count: u64,
    /// Added on its own on the 6th send (§2-4), not by the person.
    #[serde(default)]
    auto: bool,
}

/// The page's `SECRETISH` (ws.js), the same rule: an API key, a GitHub / Slack / AWS token, a
/// JWT, or any run of 40 or more base64 / hex-like characters. A word that starts as a path
/// (`/`, `~/`, `./` or `X:\`, after any opening quote or bracket) is cut at `/` and `\`, and
/// only a part holding such a run counts, so a long path of short parts is kept (aeb5c N3, afb95
/// REVIEW-r44c 附錄 4). The five prefixed tokens count anywhere, inside a path too.
pub fn secretish(t: &str) -> bool {
    static RE: OnceLock<Option<[regex::Regex; 3]>> = OnceLock::new();
    let Some([pre, long, path]) = RE
        .get_or_init(|| {
            Some([
                regex::Regex::new(
                    r"(sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|xox[abpr]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,})",
                )
                .ok()?,
                regex::Regex::new(r"[A-Za-z0-9+/_-]{40,}").ok()?,
                regex::Regex::new(r#"^["'`(<\[]*(/|~/|\./|[A-Za-z]:\\)"#).ok()?,
            ])
        })
        .as_ref()
    else {
        // a rule failed to build: keep nothing rather than keep a token
        return true;
    };
    pre.is_match(t)
        || t.split_whitespace().any(|w| {
            if is_path(path, w) {
                w.split(['/', '\\']).any(|g| long.is_match(g) || mixed(g))
            } else {
                long.is_match(w)
            }
        })
}

/// 9ad07 / afb95 final rule (q_5618bcf8e5b7c916): a word is a path only when it starts as one
/// and, with its opening and closing quotes and brackets taken off, holds a character outside
/// `[A-Za-z0-9+/=]`; standard base64 that starts with `/` is judged whole. The page's `isPath`.
fn is_path(path: &regex::Regex, w: &str) -> bool {
    path.is_match(w)
        && w.trim_start_matches(['"', '\'', '`', '(', '<', '['])
            .trim_end_matches(['"', '\'', '`', ')', '>', ']'])
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')))
}

/// A part of a path that looks like a key: 16 characters or more, no `.`, and upper case, lower
/// case and digits all in it (the page's `MIXED`). A long path with spaces is still not kept:
/// what follows a space does not start as a path.
fn mixed(g: &str) -> bool {
    g.chars().count() >= 16
        && !g.contains('.')
        && g.chars().any(|c| c.is_ascii_uppercase())
        && g.chars().any(|c| c.is_ascii_lowercase())
        && g.chars().any(|c| c.is_ascii_digit())
}

/// One writer at a time in this process (the file is read, changed and written whole).
fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The file as it is; none yet = empty. One that is not this version's JSON is left as it is
/// and every act on it refused (nothing overwrites what the person kept).
fn load(dir: &Path) -> Result<Doc, Refused> {
    let unreadable = Refused(
        500,
        "chat_keep_unreadable",
        "the kept history / favourites file cannot be read; it was left as it is",
    );
    let bytes = match std::fs::read(path(dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Doc {
                version: 1,
                ..Doc::default()
            })
        }
        Err(e) => {
            // one line, the file's name and why only, never what it holds (9ad07 REVIEW-pr976 N3)
            tracing::warn!(file = FILE, error = %e.kind(), "chat-keep unreadable: left as it is");
            return Err(unreadable);
        }
    };
    match serde_json::from_slice::<Doc>(&bytes) {
        Ok(d) if d.version == 1 => Ok(d),
        Ok(d) => {
            tracing::warn!(
                file = FILE,
                version = d.version,
                "chat-keep of another version: left as it is"
            );
            Err(unreadable)
        }
        Err(e) => Err(not_format(&e, unreadable)),
    }
}

/// A file that is not this format: one line in aibd.log (where it broke, never what it holds),
/// and the refusal.
fn not_format(e: &serde_json::Error, unreadable: Refused) -> Refused {
    tracing::warn!(
        file = FILE,
        line = e.line(),
        "chat-keep not this format: left as it is"
    );
    unreadable
}

fn save(dir: &Path, d: &Doc) -> Result<(), Refused> {
    let bytes = serde_json::to_vec(d).map_err(|_| Refused(500, "internal", "not written"))?;
    crate::platform::write_private_file(&path(dir), &bytes).map_err(|_| {
        Refused(
            500,
            "internal",
            "the kept history / favourites file was not written",
        )
    })
}

fn now() -> String {
    crate::sessions::now_rfc3339()
}

/// Only the keys of the act's row in the IFACE (and `type`).
fn only(body: &Value, keys: &[&str]) -> Result<(), Refused> {
    let o = body.as_object().ok_or(bad("body must be a JSON object"))?;
    if o.keys().all(|k| k == "type" || keys.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(bad("a key this act does not take"))
    }
}

/// A seat id / message id as aibd writes them: 1–64 of `[A-Za-z0-9_-]`.
fn id_like(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn tag_of(body: &Value) -> Result<String, Refused> {
    let t = match body.get("tag") {
        None | Some(Value::Null) => return Ok(String::new()),
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(_) => return Err(bad("tag must be text")),
    };
    if t.chars().count() > TAG_MAX {
        return Err(bad("tag is longer than 40 characters"));
    }
    if t.chars().any(char::is_control) {
        return Err(bad("tag has a control character"));
    }
    if secretish(&t) {
        return Err(Refused(
            400,
            "looks_like_secret",
            "this looks like a password or a token; it is not kept",
        ));
    }
    Ok(t)
}

/// A sentence as one (§2-1): trimmed, every run of white space one space.
pub fn normal(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// HMAC-SHA256 (RFC 2104) of `msg` under `key`, its first 16 bytes in hex (afb95 L1).
pub fn mac(key: &[u8], msg: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let pad = |b: u8| k.iter().map(|x| x ^ b).collect::<Vec<u8>>();
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(msg.as_bytes())
        .finalize();
    let outer = Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize();
    outer[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Why the counts by hash are off (afb95 L2, 9ad07 12-17: said, never silent; the key file is
/// never replaced by aibd).
pub const KEY_WRONG_LENGTH: &str = "key_wrong_length";
/// The key file is there and could not be read.
pub const KEY_UNREADABLE: &str = "key_unreadable";
/// No key file, and one could not be made.
pub const KEY_NOT_MADE: &str = "key_not_made";

/// The key the counts are kept under: made once (32 random bytes, owner only), or why there is
/// none: then nothing is counted by hash (the history's own counts go on).
fn key_of(dir: &Path) -> Result<Vec<u8>, &'static str> {
    let p = dir.join(KEY_FILE);
    match std::fs::read(&p) {
        Ok(k) if k.len() == 32 => return Ok(k),
        Ok(_) => return Err(KEY_WRONG_LENGTH),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(KEY_UNREADABLE),
        Err(_) => {}
    }
    let mut k = vec![0u8; 32];
    getrandom::fill(&mut k).map_err(|_| KEY_NOT_MADE)?;
    crate::platform::write_private_file(&p, &k).map_err(|_| KEY_NOT_MADE)?;
    Ok(k)
}

fn key(dir: &Path) -> Option<Vec<u8>> {
    key_of(dir).ok()
}

/// Whether sends are counted by hash, as the page reads it: `{on: true}`, or `{on: false, why}`
/// (read only: no key is made here).
pub fn counting(dir: &Path) -> Value {
    match std::fs::read(dir.join(KEY_FILE)) {
        Ok(k) if k.len() != 32 => json!({"on": false, "why": KEY_WRONG_LENGTH}),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            json!({"on": false, "why": KEY_UNREADABLE})
        }
        _ => json!({"on": true}),
    }
}

/// The event's type when counting by hash is off (said once per aibd run, [`say_off_once`]).
pub const EVENT_COUNTING_OFF: &str = "chat_keep.counting_off";

/// `true` the first time in this run: the caller writes [`EVENT_COUNTING_OFF`] then.
pub fn say_off_once() -> bool {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    !SAID.swap(true, std::sync::atomic::Ordering::SeqCst)
}

/// Clearing all (9ad07 12-17 on afb95 L1: when the history is cleared the words are gone): the
/// backups of older files go too. `cleared`, `none` (there was none) or `not_cleared` (one is
/// left: the answer says so). Plain files only; a link is removed as a link, never followed.
fn clear_backups(dir: &Path) -> &'static str {
    let folder = dir.join(BACKUP_DIR);
    match std::fs::symlink_metadata(&folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "none",
        // afb95 REVIEW-r45-18992-top M1: a link (or anything but a plain folder) is never
        // followed: nothing elsewhere is deleted, and the answer says the backup is left
        _ if !crate::fs_plain::is_plain_dir(&folder) => return "not_cleared",
        _ => {}
    }
    let Ok(rd) = std::fs::read_dir(&folder) else {
        return "not_cleared";
    };
    let (mut seen, mut left) = (0, 0);
    for e in rd {
        let Ok(e) = e else {
            left += 1;
            continue;
        };
        seen += 1;
        let plain_or_link = std::fs::symlink_metadata(e.path())
            .map(|m| !m.is_dir())
            .unwrap_or(false);
        if !plain_or_link || std::fs::remove_file(e.path()).is_err() {
            left += 1;
        }
    }
    match (seen, left) {
        (0, 0) => "none",
        (_, 0) => "cleared",
        _ => "not_cleared",
    }
}

/// What one send did to the history: `{n, count, auto_fav_added}` for the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub n: u64,
    pub count: u64,
    pub auto_fav_added: bool,
    /// Counting by hash is off, and why ([`KEY_WRONG_LENGTH`] …; afb95 L2).
    pub off: Option<&'static str>,
}

/// The file in the shape it is merged into (§3; afb95 L2): an older one is copied to a dated
/// backup first (never over another), then the same sentences made one entry each with their
/// count and the newest time, once (`v` set); a merged file is never merged again.
fn load_merged(dir: &Path) -> Result<Doc, Refused> {
    let mut d = load(dir)?;
    if d.v >= SHAPE {
        return Ok(d);
    }
    if !path(dir).exists() {
        // nothing kept yet: nothing to merge, and a read writes no file
        d.v = SHAPE;
        return Ok(d);
    }
    let stamp = now().replace([':', '-', '.'], "");
    let bytes = std::fs::read(path(dir)).map_err(|_| Refused(500, "internal", "not read"))?;
    let not_backed_up = || Refused(500, "internal", "the backup was not written");
    // afb95 REVIEW-r45-18992-top M1: the backup folder a plain folder, made here, never through
    // a link; the file a new one, never over another backup (two merges in one second: the
    // second is refused)
    let folder = crate::fs_plain::dir_in(dir, BACKUP_DIR).map_err(|_| not_backed_up())?;
    let backup = folder.join(format!("{FILE}-{stamp}"));
    crate::fs_plain::write_new(&backup, &bytes).map_err(|_| not_backed_up())?;
    merge_old(&mut d);
    save(dir, &d)?;
    Ok(d)
}

/// §3: the same sentences one entry each (the newest kept, its count the number of entries).
fn merge_old(d: &mut Doc) {
    let mut out: Vec<Sent> = Vec::new();
    for h in d.history.drain(..) {
        let k = normal(&h.text);
        match out.iter_mut().find(|o| normal(&o.text) == k) {
            Some(o) => o.count += h.count.max(1),
            None => out.push(h),
        }
    }
    d.history = out;
    d.v = SHAPE;
}

/// The built-in page's `seat_input` was written to `to` (the caller has checked it is the
/// person's own send from the built-in page in this pairing, written, not queued): counted
/// (§2). A text that looks like a secret is skipped before anything (afb95 ③); one `idem_key`
/// counts once (L3). `None`: not kept (empty, too long, a secret, a retry, the file unreadable).
pub fn history_add(dir: &Path, text: &str, to: &str, idem: Option<&str>) -> Option<Added> {
    let t = text.trim();
    if t.is_empty() || t.len() > TEXT_MAX || secretish(t) {
        return None;
    }
    let _g = lock();
    let mut d = load_merged(dir).ok()?;
    if let Some(k) = idem.filter(|k| !k.is_empty()) {
        if d.idem_seen.iter().any(|x| x == k) {
            return None;
        }
        d.idem_seen.push(k.to_owned());
        if d.idem_seen.len() > IDEM_MAX {
            d.idem_seen.remove(0);
        }
    }
    let key = key_of(dir);
    let off = key.as_ref().err().copied();
    let k = normal(t);
    let h = key.as_deref().ok().map(|key| mac(key, &k));
    let at = now();
    // the same sentence again: its count, from the history or from the counts kept by hash
    let earlier = d.history.iter().position(|e| normal(&e.text) == k);
    let before = match earlier {
        Some(i) => d.history.remove(i).count,
        None => match &h {
            Some(h) => match d.counts.iter().position(|c| &c.h == h) {
                Some(i) => d.counts.remove(i).count,
                None => 0,
            },
            None => 0,
        },
    };
    // a favourite keeps its count when the history was cleared around it (§2-7)
    let starred = d
        .favorites
        .iter()
        .filter(|f| normal(&f.text) == k)
        .map(|f| f.count)
        .max()
        .unwrap_or(0);
    let count = before.max(starred) + 1;
    d.next_n += 1;
    let n = d.next_n;
    d.history.insert(
        0,
        Sent {
            n,
            text: t.to_owned(),
            at: at.clone(),
            count,
            to: to.to_owned(),
        },
    );
    // pushed out of the history: its count kept by hash, no text
    while d.history.len() > HISTORY_MAX {
        if let (Some(old), Some(key)) = (d.history.pop(), key.as_deref().ok()) {
            d.counts.push(Counted {
                h: mac(key, &normal(&old.text)),
                count: old.count,
                at: old.at,
            });
        }
    }
    if d.counts.len() > COUNTS_MAX {
        d.counts.sort_by(|a, b| b.at.cmp(&a.at));
        d.counts.truncate(COUNTS_MAX);
    }
    // a favourite of the same sentence counts too
    for f in d.favorites.iter_mut().filter(|f| normal(&f.text) == k) {
        f.count = count;
    }
    // no key, no automatic favourite: one the person took off is known by its hash only (afb95 M2)
    let auto_off = h.as_ref().is_none_or(|h| d.auto_off.contains(h));
    let is_fav = d.favorites.iter().any(|f| normal(&f.text) == k);
    let mut auto_fav_added = false;
    if count > AUTO_FAV_AFTER && !is_fav && !auto_off && d.favorites.len() < FAV_KEEP_MAX {
        if let Ok(fav_id) = crate::sessions::new_id("fv_") {
            auto_fav_added = true;
            d.favorites.insert(
                0,
                Fav {
                    fav_id,
                    message_id: String::new(),
                    seat_id: String::new(),
                    text: t.to_owned(),
                    tag: AUTO_TAG.to_owned(),
                    at,
                    abbr: String::new(),
                    pinned: false,
                    pin_order: None,
                    count,
                    auto: true,
                },
            );
        }
    }
    save(dir, &d).ok()?;
    Some(Added {
        n,
        count,
        auto_fav_added,
        off,
    })
}

/// One act of this module on `dir` (aibd's data folder). The caller has checked the page.
pub fn act(dir: &Path, kind: &str, body: &Value) -> Result<Value, Refused> {
    let _g = lock();
    // an older file is merged once, whatever act comes first (afb95 L2)
    load_merged(dir)?;
    match kind {
        HISTORY_LIST => {
            only(body, &[])?;
            let d = load(dir)?;
            let rows: Vec<Value> = d
                .history
                .iter()
                .take(HISTORY_MAX)
                .map(|h| {
                    let k = normal(&h.text);
                    let auto_fav = d.favorites.iter().any(|f| f.auto && normal(&f.text) == k);
                    json!({"n": h.n, "text": h.text, "at": h.at, "count": h.count,
                        "to": h.to, "auto_fav": auto_fav})
                })
                .collect();
            Ok(json!({ "history": rows, "counting": counting(dir) }))
        }
        HISTORY_DELETE => history_delete(dir, body),
        FAV_ADD => fav_add(dir, body),
        FAV_LIST => fav_list(dir, body),
        FAV_TAG => fav_tag(dir, body),
        FAV_DELETE => fav_delete(dir, body),
        FAV_EDIT => fav_edit(dir, body),
        FAV_MOVE => fav_move(dir, body),
        FAV_CATS_GET => {
            only(body, &[])?;
            Ok(json!({ "cats": load(dir)?.cats }))
        }
        FAV_CATS_SET => cats_set(dir, body),
        FAV_PIN_ORDER => pin_order(dir, body),
        SLASH_RECENT_GET => {
            only(body, &[])?;
            Ok(json!({ "names": load(dir)?.slash_recent }))
        }
        SLASH_RECENT_SET => slash_recent_set(dir, body),
        _ => Err(bad("not an act of the chat tools")),
    }
}

/// `send_history_delete {n}` one, `{all: true}` every one; `{all: true, keep_starred: true}`
/// (Andy via 9ad07 12-15: 「清空只刪沒加星的」) every one but those starred: whose text is a
/// favourite's text, as the page shows the star. Answers `{deleted, kept}` (kept: what is left).
fn history_delete(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["n", "all", "keep_starred"])?;
    let all = match body.get("all") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad("all must be true or false")),
    };
    let keep_starred = match body.get("keep_starred") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad("keep_starred must be true or false")),
    };
    if keep_starred && !all {
        return Err(bad("keep_starred goes with all: true"));
    }
    let n = match body.get("n") {
        None => None,
        Some(v) => Some(v.as_u64().ok_or(bad("n must be a whole number"))?),
    };
    let mut d = load(dir)?;
    let before = d.history.len();
    match (all, n) {
        (true, None) if keep_starred => {
            let favs = &d.favorites;
            d.history.retain(|h| favs.iter().any(|f| f.text == h.text));
            // §2-7: the counts of the sentences not starred go with them
            d.counts.clear();
        }
        (true, None) => {
            d.history.clear();
            d.counts.clear();
        }
        (false, Some(n)) => d.history.retain(|h| h.n != n),
        _ => return Err(bad("give n, or all: true")),
    }
    let deleted = before - d.history.len();
    if deleted > 0 {
        save(dir, &d)?;
    }
    if all {
        let backup = clear_backups(dir);
        return Ok(json!({ "deleted": deleted, "kept": d.history.len(), "backup": backup }));
    }
    Ok(json!({ "deleted": deleted, "kept": d.history.len() }))
}

fn fav_add(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["message_id", "seat_id", "text", "tag"])?;
    // 5b560 12-09 point 1: both may be left out (the person's own words, a paste, a sent text)
    let id = |k: &str| -> Result<String, Refused> {
        match body.get(k) {
            None | Some(Value::Null) => Ok(String::new()),
            Some(Value::String(s)) if id_like(s) => Ok(s.clone()),
            _ => Err(bad("message_id and seat_id are ids")),
        }
    };
    let (message_id, seat_id) = (id("message_id")?, id("seat_id")?);
    let text = text_of(body)?.ok_or(bad("text is missing"))?;
    let tag = tag_of(body)?;
    let mut d = load(dir)?;
    // kept again: the one already kept (the same message, or the same words with no message)
    if let Some(f) = d.favorites.iter().find(|f| {
        if message_id.is_empty() {
            f.message_id.is_empty() && f.text == text
        } else {
            f.message_id == message_id && f.seat_id == seat_id
        }
    }) {
        return Ok(json!({ "fav_id": f.fav_id }));
    }
    if d.favorites.len() >= FAV_KEEP_MAX {
        return Err(Refused(
            409,
            "favorites_full",
            "1000 favourites are kept; delete some first",
        ));
    }
    let fav_id = crate::sessions::new_id("fv_").map_err(|_| Refused(500, "internal", "no id"))?;
    let k = normal(&text);
    let count = d
        .history
        .iter()
        .find(|h| normal(&h.text) == k)
        .map_or(0, |h| h.count);
    d.favorites.insert(
        0,
        Fav {
            fav_id: fav_id.clone(),
            message_id,
            seat_id,
            text,
            tag,
            at: now(),
            abbr: String::new(),
            pinned: false,
            pin_order: None,
            count,
            auto: false,
        },
    );
    save(dir, &d)?;
    Ok(json!({ "fav_id": fav_id }))
}

/// A favourite's text when given: not empty, at most [`TEXT_MAX`], not one that looks like a token.
fn text_of(body: &Value) -> Result<Option<String>, Refused> {
    let text = match body.get("text") {
        None => return Ok(None),
        Some(Value::String(s)) => s,
        Some(_) => return Err(bad("text must be text")),
    };
    if text.trim().is_empty() {
        return Err(bad("text is empty"));
    }
    if text.len() > TEXT_MAX {
        return Err(bad("text is longer than 64 KB"));
    }
    if secretish(text) {
        return Err(Refused(
            400,
            "looks_like_secret",
            "this looks like a password or a token; it is not kept",
        ));
    }
    Ok(Some(text.clone()))
}

/// r9-2: an abbreviation when given (`""` takes it off): trimmed, at most [`ABBR_MAX`]
/// characters, no line break or control character (`abbr_bad`).
fn abbr_of(body: &Value) -> Result<Option<String>, Refused> {
    let a = match body.get("abbr") {
        None => return Ok(None),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(_) => return Err(bad("abbr must be text")),
    };
    let too_long = a.chars().count() > ABBR_MAX;
    if too_long || a.chars().any(char::is_control) {
        return Err(Refused(
            400,
            "abbr_bad",
            "an abbreviation is at most 8 characters on one line",
        ));
    }
    Ok(Some(a))
}

/// r9-2: `pinned` when given.
fn pinned_of(body: &Value) -> Result<Option<bool>, Refused> {
    match body.get("pinned") {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(bad("pinned must be true or false")),
    }
}

/// r9-2: `abbr` and `pinned` of `fav_edit` on the favourite at `i`: an abbreviation another
/// favourite has (any case) is `abbr_taken`; pinning puts it last ([`PIN_MAX`] at most,
/// `pin_full`), unpinning drops its place. Whether anything changed.
fn abbr_and_pin(
    d: &mut Doc,
    i: usize,
    abbr: Option<String>,
    pinned: Option<bool>,
) -> Result<bool, Refused> {
    let mut changed = false;
    if let Some(a) = abbr {
        let key = a.to_lowercase();
        let taken = !a.is_empty()
            && d.favorites
                .iter()
                .enumerate()
                .any(|(j, f)| j != i && f.abbr.to_lowercase() == key);
        if taken {
            return Err(Refused(
                409,
                "abbr_taken",
                "another favourite has this abbreviation",
            ));
        }
        if d.favorites[i].abbr != a {
            d.favorites[i].abbr = a;
            changed = true;
        }
    }
    match pinned {
        Some(true) if !d.favorites[i].pinned => {
            let on = d.favorites.iter().filter(|f| f.pinned).count();
            if on >= PIN_MAX {
                return Err(Refused(
                    409,
                    "pin_full",
                    "24 favourites are pinned; unpin one first",
                ));
            }
            let last = d.favorites.iter().filter_map(|f| f.pin_order).max();
            d.favorites[i].pinned = true;
            d.favorites[i].pin_order = Some(last.map_or(1, |n| n + 1));
            changed = true;
        }
        Some(false) if d.favorites[i].pinned => {
            d.favorites[i].pinned = false;
            d.favorites[i].pin_order = None;
            changed = true;
        }
        Some(_) | None => {}
    }
    Ok(changed)
}

/// `fav_edit` (5b560 12-09 point 2): a new text and / or tag; r9-2 an abbreviation and / or
/// pinned; the id and the time stay.
fn fav_edit(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["fav_id", "text", "tag", "abbr", "pinned"])?;
    let text = text_of(body)?;
    let tag = if body.get("tag").is_some() {
        Some(tag_of(body)?)
    } else {
        None
    };
    let (abbr, pinned) = (abbr_of(body)?, pinned_of(body)?);
    if text.is_none() && tag.is_none() && abbr.is_none() && pinned.is_none() {
        return Err(bad("give text, tag, abbr or pinned"));
    }
    let mut d = load(dir)?;
    let id = fav_of(&mut d, body)?.fav_id.clone();
    let i = d
        .favorites
        .iter()
        .position(|f| f.fav_id == id)
        .ok_or(Refused(404, "not_found", "no favourite has this id"))?;
    let mut changed = abbr_and_pin(&mut d, i, abbr, pinned)?;
    let f = &mut d.favorites[i];
    if let Some(t) = text.filter(|t| *t != f.text) {
        f.text = t;
        changed = true;
    }
    if let Some(t) = tag.filter(|t| *t != f.tag) {
        f.tag = t;
        changed = true;
    }
    if changed {
        save(dir, &d)?;
    }
    Ok(json!({ "done": true }))
}

/// `fav_move` (5b560 12-09 point 3): put a favourite before another (`before`), or last when
/// `before` is left out; the order is kept in the file.
fn fav_move(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["fav_id", "before"])?;
    let before = match body.get("before") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if id_like(s) => Some(s.clone()),
        Some(_) => return Err(bad("before is a fav_id")),
    };
    let mut d = load(dir)?;
    let id = fav_of(&mut d, body)?.fav_id.clone();
    if before.as_deref() == Some(id.as_str()) {
        return Err(bad("a favourite is not moved before itself"));
    }
    if let Some(b) = &before {
        if !d.favorites.iter().any(|f| &f.fav_id == b) {
            return Err(Refused(
                404,
                "not_found",
                "no favourite has the id in before",
            ));
        }
    }
    let from = d
        .favorites
        .iter()
        .position(|f| f.fav_id == id)
        .ok_or(Refused(404, "not_found", "no favourite has this id"))?;
    let f = d.favorites.remove(from);
    let to = match &before {
        Some(b) => d
            .favorites
            .iter()
            .position(|x| &x.fav_id == b)
            .unwrap_or(d.favorites.len()),
        None => d.favorites.len(),
    };
    d.favorites.insert(to, f);
    save(dir, &d)?;
    Ok(json!({ "done": true }))
}

/// `fav_pin_order` (r9-2): the pinned favourites in their new order, every one once; a list that
/// is not exactly the pinned ones now (one left out, one more, one twice) is `pin_set_changed`
/// and nothing moves (the page reads the list again).
fn pin_order(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["order"])?;
    let list = body
        .get("order")
        .and_then(Value::as_array)
        .ok_or(bad("order is a list of fav_id"))?;
    let mut order: Vec<String> = Vec::with_capacity(list.len());
    for v in list.iter().take(PIN_MAX + 1) {
        let id = v
            .as_str()
            .filter(|s| id_like(s))
            .ok_or(bad("order is a list of fav_id"))?;
        order.push(id.to_owned());
    }
    let mut d = load(dir)?;
    let mut now_on: Vec<&str> = d
        .favorites
        .iter()
        .filter(|f| f.pinned)
        .map(|f| f.fav_id.as_str())
        .collect();
    now_on.sort_unstable();
    let mut asked: Vec<&str> = order.iter().map(String::as_str).collect();
    asked.sort_unstable();
    let same_set = list.len() == order.len() && asked == now_on;
    if !same_set {
        return Err(Refused(
            409,
            "pin_set_changed",
            "the pinned favourites changed; read the list again",
        ));
    }
    for f in d.favorites.iter_mut().filter(|f| f.pinned) {
        let at = order.iter().position(|o| *o == f.fav_id);
        f.pin_order = at.map(|n| n as u64 + 1);
    }
    save(dir, &d)?;
    let pinned: Vec<Value> = order
        .iter()
        .enumerate()
        .map(|(n, id)| json!({ "fav_id": id, "pin_order": n + 1 }))
        .collect();
    Ok(json!({ "pinned": pinned }))
}

/// `fav_cats_set` (5b560 12-09 point 4): the person's own categories, whole, in order.
/// A 「/」 name as a seat says it: a skill's name ([`crate::skills_page::name_ok`]), or a
/// plugin's `<plugin>:<name>`, both parts such a name (FACTS-claude-initialize-commands:
/// `aib:aib-handoff`).
pub fn slash_name_ok(n: &str) -> bool {
    match n.split_once(':') {
        Some((p, s)) => {
            crate::skills_page::name_ok(p) && crate::skills_page::name_ok(s) && !s.contains(':')
        }
        None => crate::skills_page::name_ok(n),
    }
}

/// `slash_recent_set {names}`: the whole list, newest first; at most [`SLASH_RECENT_MAX`], each
/// a [`slash_name_ok`] name (one twice is kept once, at its first place).
fn slash_recent_set(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["names"])?;
    let list = body
        .get("names")
        .and_then(Value::as_array)
        .ok_or(bad("names is a list"))?;
    if list.len() > SLASH_RECENT_MAX {
        return Err(bad("at most 10 names"));
    }
    let mut names: Vec<String> = Vec::with_capacity(list.len());
    for n in list {
        let n = n
            .as_str()
            .filter(|n| slash_name_ok(n))
            .ok_or(bad("a name is not a command's name"))?;
        if !names.iter().any(|x| x == n) {
            names.push(n.to_owned());
        }
    }
    let mut d = load(dir)?;
    if d.slash_recent != names {
        d.slash_recent = names;
        save(dir, &d)?;
    }
    Ok(json!({ "done": true }))
}

fn cats_set(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["cats"])?;
    let list = body
        .get("cats")
        .and_then(Value::as_array)
        .ok_or(bad("cats is a list"))?;
    if list.len() > CATS_MAX {
        return Err(bad("at most 50 categories"));
    }
    let mut cats: Vec<String> = Vec::with_capacity(list.len());
    for c in list {
        let name = tag_of(&json!({ "tag": c }))?;
        if name.is_empty() {
            return Err(bad("a category has no name"));
        }
        if !cats.contains(&name) {
            cats.push(name);
        }
    }
    let mut d = load(dir)?;
    if d.cats != cats {
        d.cats = cats;
        save(dir, &d)?;
    }
    Ok(json!({ "done": true }))
}

fn fav_list(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["q", "all"])?;
    // 5b560 12-09: `all: true` gives every kept one (up to FAV_KEEP_MAX), for the page's own
    // list and categories; without it the IFACE's 50
    let most = match body.get("all") {
        None | Some(Value::Bool(false)) => FAV_LIST_MAX,
        Some(Value::Bool(true)) => FAV_KEEP_MAX,
        Some(_) => return Err(bad("all must be true or false")),
    };
    let q = match body.get("q") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) if s.chars().count() <= Q_MAX => s.trim().to_lowercase(),
        Some(_) => return Err(bad("q is text of at most 100 characters")),
    };
    let d = load(dir)?;
    let found: Vec<&Fav> = d
        .favorites
        .iter()
        .filter(|f| {
            q.is_empty() || f.text.to_lowercase().contains(&q) || f.tag.to_lowercase().contains(&q)
        })
        .take(most)
        .collect();
    Ok(json!({ "favorites": found }))
}

fn fav_of<'a>(d: &'a mut Doc, body: &Value) -> Result<&'a mut Fav, Refused> {
    let id = body
        .get("fav_id")
        .and_then(Value::as_str)
        .filter(|s| id_like(s))
        .ok_or(bad("fav_id is missing"))?;
    d.favorites
        .iter_mut()
        .find(|f| f.fav_id == id)
        .ok_or(Refused(404, "not_found", "no favourite has this id"))
}

fn fav_tag(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["fav_id", "tag"])?;
    if !body.get("tag").is_some_and(Value::is_string) {
        return Err(bad("tag is missing (an empty tag takes it off)"));
    }
    let tag = tag_of(body)?;
    let mut d = load(dir)?;
    let f = fav_of(&mut d, body)?;
    if f.tag != tag {
        f.tag = tag;
        save(dir, &d)?;
    }
    Ok(json!({ "done": true }))
}

fn fav_delete(dir: &Path, body: &Value) -> Result<Value, Refused> {
    only(body, &["fav_id"])?;
    let mut d = load(dir)?;
    let f = fav_of(&mut d, body)?;
    let (id, auto, text) = (f.fav_id.clone(), f.auto, f.text.clone());
    // §2-5: an automatic favourite the person took off is never added on its own again
    if auto {
        if let Some(key) = key(dir) {
            let h = mac(&key, &normal(&text));
            if !d.auto_off.contains(&h) {
                d.auto_off.push(h);
            }
        }
    }
    d.favorites.retain(|f| f.fav_id != id);
    save(dir, &d)?;
    Ok(json!({ "done": true }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn a(dir: &Path, kind: &str, body: Value) -> Result<Value, Refused> {
        act(dir, kind, &body)
    }

    /// One send, kept or not (no seat, no idem_key).
    fn add(dir: &Path, t: &str) -> bool {
        history_add(dir, t, "", None).is_some()
    }

    /// Andy via 9ad07 12-15 (「清空只刪沒加星的」): clearing all with keep_starred leaves the sent
    /// texts that are a favourite's text and deletes the rest; plain all still clears them all;
    /// keep_starred alone is refused.
    #[test]
    fn clearing_the_history_can_keep_the_starred() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for t in ["甲", "乙", "丙", "丁"] {
            assert!(add(d, t));
        }
        for t in ["乙", "丁"] {
            a(d, FAV_ADD, json!({"type": FAV_ADD, "text": t})).unwrap();
        }
        let r = a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true, "keep_starred": true}),
        )
        .unwrap();
        assert_eq!(
            (r["deleted"].as_u64(), r["kept"].as_u64()),
            (Some(2), Some(2)),
            "reason: counts {r}"
        );
        let l = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        let mut left: Vec<&str> = l["history"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|h| h["text"].as_str())
            .collect();
        left.sort_unstable();
        assert_eq!(left, vec!["丁", "乙"], "reason: starred_not_kept");
        // the favourites themselves are untouched
        let f = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap();
        assert_eq!(
            f["favorites"].as_array().unwrap().len(),
            2,
            "reason: favourites_touched"
        );
        assert_eq!(
            a(
                d,
                HISTORY_DELETE,
                json!({"type": HISTORY_DELETE, "n": 1, "keep_starred": true})
            )
            .unwrap_err()
            .1,
            "invalid_request",
            "reason: keep_starred_without_all"
        );
        // plain all: every one, starred or not
        let r = a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true}),
        )
        .unwrap();
        assert_eq!(
            (r["deleted"].as_u64(), r["kept"].as_u64()),
            (Some(2), Some(0)),
            "reason: all_kept_some"
        );
    }

    /// 9ad07 12-15: the 「/」 menu's 最近使用 is kept in the file, read back after a reload;
    /// names only (a skill's, or a plugin's `<plugin>:<name>`), at most ten, the rest of the
    /// file untouched.
    #[test]
    fn the_slash_menus_recent_names_are_kept_and_read_back() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let get = |d: &Path| a(d, SLASH_RECENT_GET, json!({"type": SLASH_RECENT_GET})).unwrap();
        assert_eq!(get(d)["names"], json!([]), "reason: none_yet_not_empty");
        a(
            d,
            FAV_CATS_SET,
            json!({"type": FAV_CATS_SET, "cats": ["工作"]}),
        )
        .unwrap();
        let set = |d: &Path, names: Value| {
            a(
                d,
                SLASH_RECENT_SET,
                json!({"type": SLASH_RECENT_SET, "names": names}),
            )
        };
        set(
            d,
            json!(["compact", "aib:aib-handoff", "compact", "add-dir"]),
        )
        .unwrap();
        assert_eq!(
            get(d)["names"],
            json!(["compact", "aib:aib-handoff", "add-dir"]),
            "reason: not_kept"
        );
        assert_eq!(
            a(d, FAV_CATS_GET, json!({"type": FAV_CATS_GET})).unwrap()["cats"],
            json!(["工作"]),
            "reason: rest_of_file_changed"
        );
        let ten: Vec<String> = (0..10).map(|i| format!("c{i}")).collect();
        set(d, json!(ten)).unwrap();
        let eleven: Vec<String> = (0..11).map(|i| format!("c{i}")).collect();
        assert_eq!(
            set(d, json!(eleven)).unwrap_err().1,
            "invalid_request",
            "reason: past_ten_kept"
        );
        assert_eq!(get(d)["names"].as_array().unwrap().len(), 10);
        for bad_name in [
            json!("Compact"),
            json!("a b"),
            json!("x:y:z"),
            json!(":x"),
            json!("../x"),
            json!(7),
            json!(""),
        ] {
            assert_eq!(
                set(d, json!([bad_name])).unwrap_err().1,
                "invalid_request",
                "reason: bad_name_kept {bad_name}"
            );
        }
        assert_eq!(
            get(d)["names"].as_array().unwrap().len(),
            10,
            "reason: refused_set_wrote"
        );
        assert!(
            set(d, json!(["compact"]))
                .and(a(
                    d,
                    SLASH_RECENT_SET,
                    json!({"type": SLASH_RECENT_SET, "names": [], "x": 1})
                ))
                .is_err(),
            "reason: other_key_taken"
        );
        // the page's list in seat_input: the built-in page only, as the favourites
        let input = include_str!("seat_input.rs");
        assert!(input.contains("    crate::chat_keep::SLASH_RECENT_SET,\n"));
        assert!(input.contains("            | crate::chat_keep::SLASH_RECENT_SET,\n"));
    }

    const TOKENS: [&str; 6] = [
        "用這個 sk-abcdefghijklmnopqrstu 試",
        "ghp_abcdefghijklmnopqrstuvwxyz",
        "xoxb-1234567890-abc",
        "AKIAABCDEFGHIJKLMNOP",
        "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0In0",
        "0123456789abcdef0123456789abcdef01234567",
    ];

    /// aeb5c N3 (afb95 REVIEW-r44c 附錄 4): the page's ws-static runs `SECRETISH` on these same
    /// two lists. A token in a path, a long run right after a path start, and base64 with `/`
    /// in the middle are still refused ...
    const PATH_SECRETS: [&str; 12] = [
        "/tmp/QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWZn",
        // a word only counts as a path when it starts like one: slashes and dashes in the
        // middle of a 40+ long word do not make it a path (knife SX3 bites on this one)
        "src-gen/out-dir/abc-def/ghi-jkl/mno-pqr/stu",
        // final rule (9ad07 / afb95 q_5618bcf8e5b7c916): standard base64 that starts with `/` and
        // has `/` inside is judged whole, quoted or not; base64url cut into path parts is refused
        // by the mixed-part check. The three keys below (and SLASH_KEY, also used by artifact,
        // design_put and qa_pairs tests) are random 32 bytes made for these tests (b58db 12-18,
        // from the OS random source, base64 / base64url), not taken from any file or setting.
        // The base64url one keeps a - or _ in each part, so only the mixed-part check refuses it
        // (with none, it is plain base64 and the whole-word check takes it: knife SX10 survived)
        "/VFkjVygPE7JZvsT2uPcx7M0mc/EzqMwVt2VoKfZkFg=",
        "'/VFkjVygPE7JZvsT2uPcx7M0mc/EzqMwVt2VoKfZkFg='",
        "/a/b/Gq4JtjuU4E-Q6h7eRe_O7/QQFPiovqTn_4OA8VwuKgtg",
        // every part shorter than 16: only "base64 characters only = judged whole" refuses it
        "/0ieFWY2iZxlA6/d337+JqW78OlvpP/AnVjEUu5Sr/Q=",
        "/a/sk-abcdefghijklmnopqrst",
        "金鑰 QUJDREVGR0hJSktM/TU5PUFFSU1RVVldYWVphYmNkZWZnaGlq 給你",
        "~/keys/QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWZn.txt",
        "\"/tmp/QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWZn\"",
        "C:\\keys\\QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWZn",
        "./ghp_abcdefghijklmnopqrstuvwxyz/x",
    ];
    /// ... and a long path whose parts are all short is kept (each of these the old rule refused).
    const PATHS_KEPT: [&str; 4] = [
        "/private/tmp/build-r5-1217-224300/home/ez2-aib/pending/notes.md",
        "看一下 ~/wt.noindex/r44-builds-f4bd1cb375/aibd-aarch64-apple-darwin/bin/aibd 對不對",
        "./apps/web/dist/r40/r40-i18n-and-more-words/and-more-parts/x.js",
        "C:\\Users\\someone/AppData/Local/AIB-previews/r44-builds-f4bd1cb375/aibd.exe",
    ];

    #[test]
    fn a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for (i, t) in PATH_SECRETS.iter().enumerate() {
            assert!(secretish(t), "reason: path_secret_kept {i}");
            assert!(!add(d, t), "reason: path_secret_in_history {i}");
        }
        for (i, t) in PATHS_KEPT.iter().enumerate() {
            assert!(
                t.chars().count() >= 60,
                "reason: path_too_short_to_test {i}"
            );
            assert!(!secretish(t), "reason: long_path_refused {i}");
            assert!(add(d, t), "reason: long_path_not_kept {i}");
        }
    }

    /// Final rule receipt (afb95 q_221ae9221f977c82): one fixed corpus (xorshift32, seed
    /// 0x9E3779B9, 12000 texts: standard base64 that starts with `/` in three placements,
    /// base64url in three, made-up paths starting `/` `~/` `./` `C:\`, some quoted or bracketed
    /// inside a sentence). The page's ws-static (r45_secretish_corpus_same) runs `SECRETISH` on the
    /// same corpus and checks these same three numbers: the count refused and the FNV-1a of every
    /// result in order, so the two rules agree text by text. No real path of any machine is here.
    const CORPUS_N: usize = 12000;
    const CORPUS_BLOCKED: usize = 10870;
    const CORPUS_FNV: u32 = 3428301203;

    struct Xs(u32);
    impl Xs {
        fn next(&mut self) -> u32 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.0 = x;
            x
        }
        fn pick(&mut self, n: usize) -> usize {
            (self.next() % n as u32) as usize
        }
        fn rand(&mut self, a: &str, n: usize) -> String {
            let b = a.as_bytes();
            (0..n).map(|_| b[self.pick(b.len())] as char).collect()
        }
    }

    fn corpus(n: usize) -> Vec<String> {
        const AZ: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let b64 = format!("{AZ}+/");
        let url = format!("{AZ}-_");
        let seg = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.";
        let low = "abcdefghijklmnopqrstuvwxyz0123456789-_.";
        let cut = |k: &str, i: usize| format!("{}/{}", &k[..i], &k[i..]);
        let mut r = Xs(0x9E37_79B9);
        let one = |r: &mut Xs, k: usize| -> String {
            match k {
                0 => format!("/tmp/{}=", r.rand(&b64, 43)),
                1 => {
                    let key = format!("{}=", r.rand(&b64, 43));
                    let i = 5 + r.pick(35);
                    format!("/{}", cut(&key, i))
                }
                2 => format!("/a/b/{}", cut(&format!("{}=", r.rand(&b64, 43)), 22)),
                3 => format!("/tmp/{}", r.rand(&url, 43)),
                4 => {
                    let key = r.rand(&url, 43);
                    let i = 5 + r.pick(34);
                    format!("/{}", cut(&key, i))
                }
                5 => format!("/a/b/{}", cut(&r.rand(&url, 43), 21)),
                _ => {
                    let st = r.pick(4);
                    let al = if r.pick(2) == 0 { seg } else { low };
                    let lead = ["/", "~/", "./", "C:\\"][st];
                    let sep = if st == 3 { "\\" } else { "/" };
                    let m = 2 + r.pick(7);
                    let mut g = Vec::new();
                    for _ in 0..m {
                        let len = 1 + r.pick(24);
                        g.push(r.rand(al, len));
                    }
                    format!("{lead}{}", g.join(sep))
                }
            }
        };
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let k = r.pick(8);
            if k < 7 {
                out.push(one(&mut r, k));
                continue;
            }
            let q = r.pick(4);
            let k2 = r.pick(7);
            let inner = one(&mut r, k2);
            out.push(format!(
                "看 {}{}{} 好",
                ["\"", "'", "(", ""][q],
                inner,
                ["\"", "'", ")", ""][q]
            ));
        }
        out
    }

    #[test]
    fn secretish_corpus_is_the_same_on_both_sides() {
        let c = corpus(CORPUS_N);
        let (mut h, mut n) = (2_166_136_261u32, 0usize);
        for t in &c {
            let b = secretish(t);
            n += usize::from(b);
            h ^= u32::from(b);
            h = h.wrapping_mul(16_777_619);
        }
        assert_eq!(
            (c.len(), n, h),
            (CORPUS_N, CORPUS_BLOCKED, CORPUS_FNV),
            "reason: corpus_not_same_as_page"
        );
    }

    /// 5b560 12-09 (6): what is kept is still there when aibd starts again (read from the file,
    /// nothing kept in memory): sent history, a favourite, its tag.
    #[test]
    fn what_is_kept_is_read_back_from_the_file_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(add(d, "第一句"));
        assert!(add(d, "第二句"));
        assert_eq!(
            history_add(d, "第二句", "", None).map(|x| x.count),
            Some(2),
            "reason: same_sentence_not_counted"
        );
        let id = a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": "q_00000000000000a1", "seat_id": "seat_0000000000000001", "text": "常用指令", "tag": "工作"})).unwrap()["fav_id"].as_str().unwrap().to_owned();
        // nothing held in memory: a new read of the file is all a restarted aibd has
        let raw: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(raw["version"], 1);
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        let texts: Vec<&str> = h["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["第二句", "第一句"], "reason: history_not_kept");
        let f = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap();
        assert_eq!(
            f["favorites"][0]["fav_id"],
            id.as_str(),
            "reason: favourite_not_kept"
        );
        assert_eq!(f["favorites"][0]["text"], "常用指令");
        assert_eq!(f["favorites"][0]["tag"], "工作");
        assert_eq!(f["favorites"][0]["seat_id"], "seat_0000000000000001");
        assert_eq!(f["favorites"][0]["message_id"], "q_00000000000000a1");
        assert!(f["favorites"][0]["at"].is_string());
        // the same message again: the one kept, not a second
        let again = a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": "q_00000000000000a1", "seat_id": "seat_0000000000000001", "text": "常用指令"})).unwrap();
        assert_eq!(
            again["fav_id"],
            id.as_str(),
            "reason: same_message_kept_twice"
        );
    }

    /// 5b560 12-09 (3): text that looks like a password or a token is never written to the file,
    /// as history, as a favourite or as a tag; text next to the rule's edge is kept.
    #[test]
    fn text_that_looks_like_a_token_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for (i, t) in TOKENS.iter().enumerate() {
            assert!(secretish(t), "reason: rule_misses {i}");
            assert!(!add(d, t), "reason: token_kept_in_history {i}");
            let r = a(
                d,
                FAV_ADD,
                json!({"type": FAV_ADD, "message_id": format!("q_{i}"), "seat_id": "seat_1", "text": t}),
            );
            assert_eq!(
                r.unwrap_err().1,
                "looks_like_secret",
                "reason: token_kept_as_favourite {i}"
            );
        }
        // the other side of the rule: short runs, plain words and paths are kept
        for t in [
            "sk-short",
            "0123456789abcdef0123456789abcdef0123456",
            "請把 ~/a/b 改成 c",
            "ghp_short",
        ] {
            assert!(!secretish(t), "reason: rule_too_wide {t}");
            assert!(add(d, t), "reason: plain_text_not_kept {t}");
        }
        let id = a(
            d,
            FAV_ADD,
            json!({"type": FAV_ADD, "message_id": "q_9", "seat_id": "seat_1", "text": "ok"}),
        )
        .unwrap()["fav_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let r = a(
            d,
            FAV_TAG,
            json!({"type": FAV_TAG, "fav_id": id, "tag": TOKENS[3]}),
        );
        assert_eq!(
            r.unwrap_err().1,
            "looks_like_secret",
            "reason: token_kept_as_tag"
        );
        let file = std::fs::read_to_string(d.join(FILE)).unwrap();
        for t in TOKENS {
            assert!(!file.contains(t), "reason: token_in_file");
        }
    }

    /// N3 final rule (9ad07 / afb95): standard base64 that starts with `/` and has `/` inside is
    /// refused at every door of this file: sent history, a favourite's text, a tag (at most 40
    /// characters, so the tag gets its first 40). The first rule (path parts only) kept all three.
    // random 32 bytes made for this test (see PATH_SECRETS), not from any real file
    const SLASH_KEY: &str = "/VFkjVygPE7JZvsT2uPcx7M0mc/EzqMwVt2VoKfZkFg=";

    #[test]
    fn a_key_that_starts_with_a_slash_is_refused_at_every_door() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(!add(d, SLASH_KEY), "reason: slash_key_in_history");
        let r = a(
            d,
            FAV_ADD,
            json!({"type": FAV_ADD, "message_id": "q_1", "seat_id": "seat_1", "text": SLASH_KEY}),
        );
        assert_eq!(
            r.unwrap_err().1,
            "looks_like_secret",
            "reason: slash_key_as_favourite"
        );
        let id = a(
            d,
            FAV_ADD,
            json!({"type": FAV_ADD, "message_id": "q_2", "seat_id": "seat_1", "text": "ok"}),
        )
        .unwrap()["fav_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let tag: String = SLASH_KEY.chars().take(TAG_MAX).collect();
        let r = a(
            d,
            FAV_TAG,
            json!({"type": FAV_TAG, "fav_id": id, "tag": tag}),
        );
        assert_eq!(
            r.unwrap_err().1,
            "looks_like_secret",
            "reason: slash_key_as_tag"
        );
        let file = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(!file.contains(&tag), "reason: slash_key_in_file");
    }

    /// IFACE rows 15–20: at most 100 kept / listed, 50 favourites listed newest first; delete
    /// by n or all; tag set and taken off; a search reads text and tag; only the row's keys.
    #[test]
    fn the_acts_keep_their_limits_and_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for i in 0..(HISTORY_MAX + 5) {
            assert!(add(d, &format!("第 {i} 句")));
        }
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        let l = h["history"].as_array().unwrap();
        assert_eq!(l.len(), HISTORY_MAX, "reason: history_over_100");
        assert_eq!(
            l[0]["text"],
            format!("第 {} 句", HISTORY_MAX + 4),
            "reason: history_not_newest_first"
        );
        let n = l[0]["n"].as_u64().unwrap();
        assert_eq!(
            a(d, HISTORY_DELETE, json!({"type": HISTORY_DELETE, "n": n})).unwrap()["deleted"],
            1
        );
        assert_eq!(
            a(d, HISTORY_DELETE, json!({"type": HISTORY_DELETE, "n": n})).unwrap()["deleted"],
            0
        );
        assert_eq!(
            a(
                d,
                HISTORY_DELETE,
                json!({"type": HISTORY_DELETE, "all": true})
            )
            .unwrap()["deleted"],
            HISTORY_MAX - 1
        );
        assert_eq!(
            a(d, HISTORY_DELETE, json!({"type": HISTORY_DELETE}))
                .unwrap_err()
                .1,
            "invalid_request"
        );
        for i in 0..(FAV_LIST_MAX + 3) {
            a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": format!("q_{i}"), "seat_id": "seat_1", "text": format!("收藏 {i}")})).unwrap();
        }
        let f = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap();
        let l = f["favorites"].as_array().unwrap();
        assert_eq!(l.len(), FAV_LIST_MAX, "reason: favourites_over_50");
        assert_eq!(
            l[0]["text"],
            format!("收藏 {}", FAV_LIST_MAX + 2),
            "reason: favourites_not_newest_first"
        );
        let every = a(d, FAV_LIST, json!({"type": FAV_LIST, "all": true})).unwrap();
        assert_eq!(
            every["favorites"].as_array().unwrap().len(),
            FAV_LIST_MAX + 3,
            "reason: all_not_given"
        );
        assert_eq!(
            a(d, FAV_LIST, json!({"type": FAV_LIST, "all": false})).unwrap()["favorites"]
                .as_array()
                .unwrap()
                .len(),
            FAV_LIST_MAX,
            "reason: favourites_over_50"
        );
        assert_eq!(
            a(d, FAV_LIST, json!({"type": FAV_LIST, "all": 1}))
                .unwrap_err()
                .1,
            "invalid_request"
        );
        let id = l[0]["fav_id"].as_str().unwrap().to_owned();
        a(
            d,
            FAV_TAG,
            json!({"type": FAV_TAG, "fav_id": id, "tag": "常用"}),
        )
        .unwrap();
        let q = a(d, FAV_LIST, json!({"type": FAV_LIST, "q": "常用"})).unwrap();
        assert_eq!(
            q["favorites"].as_array().unwrap().len(),
            1,
            "reason: search_misses_tag"
        );
        let q = a(d, FAV_LIST, json!({"type": FAV_LIST, "q": "收藏 1"})).unwrap();
        assert!(
            q["favorites"].as_array().unwrap().len() > 1,
            "reason: search_misses_text"
        );
        a(
            d,
            FAV_TAG,
            json!({"type": FAV_TAG, "fav_id": id, "tag": ""}),
        )
        .unwrap();
        assert_eq!(
            a(d, FAV_LIST, json!({"type": FAV_LIST, "q": "常用"})).unwrap()["favorites"]
                .as_array()
                .unwrap()
                .len(),
            0,
            "reason: tag_not_taken_off"
        );
        assert_eq!(
            a(d, FAV_DELETE, json!({"type": FAV_DELETE, "fav_id": id})).unwrap()["done"],
            true
        );
        assert_eq!(
            a(d, FAV_DELETE, json!({"type": FAV_DELETE, "fav_id": id}))
                .unwrap_err()
                .1,
            "not_found"
        );
        // only the keys of the row
        assert_eq!(
            a(d, FAV_LIST, json!({"type": FAV_LIST, "seat_id": "x"}))
                .unwrap_err()
                .1,
            "invalid_request"
        );
        assert_eq!(a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": "q_1", "seat_id": "seat_1", "text": "x", "from": "y"})).unwrap_err().1, "invalid_request");
        assert_eq!(
            a(
                d,
                FAV_ADD,
                json!({"type": FAV_ADD, "message_id": "q 1", "seat_id": "seat_1", "text": "x"})
            )
            .unwrap_err()
            .1,
            "invalid_request"
        );
        assert_eq!(a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": "q_1", "seat_id": "seat_1", "text": "x", "tag": "字".repeat(TAG_MAX + 1)})).unwrap_err().1, "invalid_request");
        assert_eq!(a(d, FAV_ADD, json!({"type": FAV_ADD, "message_id": "q_1", "seat_id": "seat_1", "text": "x".repeat(TEXT_MAX + 1)})).unwrap_err().1, "invalid_request");
    }

    /// 5b560 12-09 points 1–4: a favourite with no message, edited (same id and time), moved
    /// (the order kept), and the person's categories: all read back from the file.
    #[test]
    fn edits_moves_and_categories_are_kept_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let add = |t: &str| {
            a(d, FAV_ADD, json!({"type": FAV_ADD, "text": t})).unwrap()["fav_id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let (x, y, z) = (add("甲"), add("乙"), add("丙"));
        assert_eq!(add("乙"), y, "reason: same_words_kept_twice");
        let ids = |q: Value| -> Vec<String> {
            a(d, FAV_LIST, q).unwrap()["favorites"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["fav_id"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            ids(json!({"type": FAV_LIST})),
            [z.clone(), y.clone(), x.clone()],
            "reason: no_id_favourite_not_kept"
        );
        let at0 = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap()["favorites"][2]["at"].clone();
        a(
            d,
            FAV_EDIT,
            json!({"type": FAV_EDIT, "fav_id": x, "text": "甲改", "tag": "常用"}),
        )
        .unwrap();
        let f = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap()["favorites"][2].clone();
        assert_eq!(
            (f["fav_id"].as_str(), f["text"].as_str(), f["tag"].as_str()),
            (Some(x.as_str()), Some("甲改"), Some("常用")),
            "reason: edit_not_kept"
        );
        assert_eq!(f["at"], at0, "reason: edit_changed_time");
        assert_eq!(
            a(
                d,
                FAV_EDIT,
                json!({"type": FAV_EDIT, "fav_id": x, "text": TOKENS[1]})
            )
            .unwrap_err()
            .1,
            "looks_like_secret",
            "reason: token_kept_by_edit"
        );
        assert_eq!(
            a(d, FAV_EDIT, json!({"type": FAV_EDIT, "fav_id": x}))
                .unwrap_err()
                .1,
            "invalid_request"
        );
        // x before z: x z y; then y last stays; z with no before goes last: x y z
        a(
            d,
            FAV_MOVE,
            json!({"type": FAV_MOVE, "fav_id": x, "before": z}),
        )
        .unwrap();
        assert_eq!(
            ids(json!({"type": FAV_LIST})),
            [x.clone(), z.clone(), y.clone()],
            "reason: move_not_kept"
        );
        a(d, FAV_MOVE, json!({"type": FAV_MOVE, "fav_id": z})).unwrap();
        assert_eq!(
            ids(json!({"type": FAV_LIST})),
            [x.clone(), y.clone(), z.clone()],
            "reason: move_last_not_kept"
        );
        assert_eq!(
            a(
                d,
                FAV_MOVE,
                json!({"type": FAV_MOVE, "fav_id": z, "before": z})
            )
            .unwrap_err()
            .1,
            "invalid_request"
        );
        assert_eq!(
            a(
                d,
                FAV_MOVE,
                json!({"type": FAV_MOVE, "fav_id": z, "before": "fv_0"})
            )
            .unwrap_err()
            .1,
            "not_found"
        );
        // categories: whole list, in order, kept; 50 at most, 40 characters each, no token
        a(
            d,
            FAV_CATS_SET,
            json!({"type": FAV_CATS_SET, "cats": ["工作", "常用", "工作"]}),
        )
        .unwrap();
        assert_eq!(
            a(d, FAV_CATS_GET, json!({"type": FAV_CATS_GET})).unwrap()["cats"],
            json!(["工作", "常用"]),
            "reason: cats_not_kept"
        );
        let many: Vec<String> = (0..=CATS_MAX).map(|i| format!("c{i}")).collect();
        assert_eq!(
            a(d, FAV_CATS_SET, json!({"type": FAV_CATS_SET, "cats": many}))
                .unwrap_err()
                .1,
            "invalid_request",
            "reason: cats_over_50"
        );
        let fifty: Vec<String> = (0..CATS_MAX).map(|i| format!("c{i}")).collect();
        a(
            d,
            FAV_CATS_SET,
            json!({"type": FAV_CATS_SET, "cats": fifty}),
        )
        .unwrap();
        assert_eq!(
            a(
                d,
                FAV_CATS_SET,
                json!({"type": FAV_CATS_SET, "cats": ["字".repeat(TAG_MAX + 1)]})
            )
            .unwrap_err()
            .1,
            "invalid_request",
            "reason: cat_name_over_40"
        );
        assert_eq!(
            a(
                d,
                FAV_CATS_SET,
                json!({"type": FAV_CATS_SET, "cats": [TOKENS[3]]})
            )
            .unwrap_err()
            .1,
            "looks_like_secret"
        );
        // all of it is in the file (what a restarted aibd reads)
        let raw: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            raw["cats"].as_array().unwrap().len(),
            CATS_MAX,
            "reason: cats_not_in_file"
        );
        let order: Vec<&str> = raw["favorites"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["fav_id"].as_str().unwrap())
            .collect();
        assert_eq!(
            order,
            [x.as_str(), y.as_str(), z.as_str()],
            "reason: order_not_in_file"
        );
    }

    /// A file that is not this version's JSON is left as it is and nothing is written over it.
    #[test]
    fn a_file_that_cannot_be_read_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join(FILE), b"{not json").unwrap();
        assert!(!add(d, "一句"), "reason: unreadable_file_overwritten");
        assert_eq!(
            a(
                d,
                FAV_ADD,
                json!({"type": FAV_ADD, "message_id": "q_1", "seat_id": "seat_1", "text": "x"})
            )
            .unwrap_err()
            .1,
            "chat_keep_unreadable"
        );
        assert_eq!(
            std::fs::read(d.join(FILE)).unwrap(),
            b"{not json",
            "reason: unreadable_file_overwritten"
        );
    }

    /// The file is the owner's only (0600 on unix; on Windows write_private_file's owner ACL).
    #[cfg(unix)]
    #[test]
    fn the_file_is_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        assert!(add(dir.path(), "一句"));
        let mode = std::fs::metadata(dir.path().join(FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "reason: file_not_owner_only");
    }

    /// r9-2 (aeb5c MOCK-cmdbar ②④⑥): an abbreviation is trimmed, at most 8 characters on one
    /// line and unique in any case; pinning puts a favourite last, at most 24; unpinning drops
    /// its place; the pinned order is set whole, and only as the pinned ones are now.
    #[test]
    fn abbreviations_and_pins_are_kept_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let add = |t: &str| {
            a(d, FAV_ADD, json!({"type": FAV_ADD, "text": t})).unwrap()["fav_id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let edit = |id: &str, more: Value| {
            let mut b = json!({"type": FAV_EDIT, "fav_id": id});
            for (k, v) in more.as_object().unwrap() {
                b[k] = v.clone();
            }
            a(d, FAV_EDIT, b)
        };
        let code = |r: Result<Value, Refused>| r.err().map(|e| e.1);
        let (x, y, z) = (add("一"), add("二"), add("三"));
        assert!(edit(&x, json!({"abbr": "  部署  "})).is_ok());
        let list = |d: &Path| a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap();
        let of = |l: &Value, id: &str| {
            l["favorites"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["fav_id"] == id)
                .unwrap()
                .clone()
        };
        assert_eq!(of(&list(d), &x)["abbr"], "部署", "reason: abbr_not_trimmed");
        assert_eq!(
            code(edit(&y, json!({"abbr": "123456789"}))),
            Some("abbr_bad"),
            "reason: abbr_too_long"
        );
        assert!(
            edit(&y, json!({"abbr": "12345678"})).is_ok(),
            "reason: abbr_8_refused"
        );
        assert_eq!(
            code(edit(&z, json!({"abbr": "a\nb"}))),
            Some("abbr_bad"),
            "reason: abbr_line_break"
        );
        assert!(edit(&z, json!({"abbr": "Go"})).is_ok());
        assert_eq!(
            code(edit(&y, json!({"abbr": "gO"}))),
            Some("abbr_taken"),
            "reason: abbr_case_taken"
        );
        assert!(
            edit(&z, json!({"abbr": "GO"})).is_ok(),
            "reason: own_abbr_taken"
        );
        assert!(edit(&z, json!({"abbr": ""})).is_ok());
        assert!(
            edit(&y, json!({"abbr": "go"})).is_ok(),
            "reason: cleared_still_taken"
        );
        // pinning: last each time; unpinning drops the place
        assert!(edit(&z, json!({"pinned": true})).is_ok());
        assert!(edit(&x, json!({"pinned": true})).is_ok());
        let l = list(d);
        assert_eq!(
            (
                of(&l, &z)["pin_order"].as_u64(),
                of(&l, &x)["pin_order"].as_u64()
            ),
            (Some(1), Some(2)),
            "reason: pin_not_last"
        );
        assert!(edit(&z, json!({"pinned": false})).is_ok());
        let l = list(d);
        assert!(
            of(&l, &z)["pin_order"].is_null() && of(&l, &z)["pinned"] == false,
            "reason: unpin_kept_place"
        );
        assert_eq!(of(&l, &y)["pinned"], false, "reason: unasked_pinned");
        // the order: exactly the pinned ones, each once
        assert!(edit(&y, json!({"pinned": true})).is_ok());
        let r = a(
            d,
            FAV_PIN_ORDER,
            json!({"type": FAV_PIN_ORDER, "order": [y, x]}),
        )
        .unwrap();
        assert_eq!(
            r["pinned"],
            json!([{"fav_id": y, "pin_order": 1}, {"fav_id": x, "pin_order": 2}]),
            "reason: order_answer"
        );
        let l = list(d);
        assert_eq!(
            (
                of(&l, &y)["pin_order"].as_u64(),
                of(&l, &x)["pin_order"].as_u64()
            ),
            (Some(1), Some(2)),
            "reason: order_not_kept"
        );
        for order in [
            json!([y]),
            json!([y, x, z]),
            json!([y, x, x]),
            json!([y, y]),
        ] {
            let r = a(
                d,
                FAV_PIN_ORDER,
                json!({"type": FAV_PIN_ORDER, "order": order}),
            );
            assert_eq!(
                code(r),
                Some("pin_set_changed"),
                "reason: order_not_the_pinned {order}"
            );
        }
        assert_eq!(
            of(&list(d), &y)["pin_order"].as_u64(),
            Some(1),
            "reason: refused_order_moved"
        );
        // at most 24 pinned
        let more: Vec<String> = (0..PIN_MAX).map(|i| add(&format!("p{i}"))).collect();
        let mut n = 2;
        for id in &more {
            let r = edit(id, json!({"pinned": true}));
            if n < PIN_MAX {
                assert!(r.is_ok(), "reason: pin_refused_under_24 {n}");
                n += 1;
            } else {
                assert_eq!(code(r), Some("pin_full"), "reason: pin_over_24");
            }
        }
        // only the keys of the act
        assert!(a(
            d,
            FAV_PIN_ORDER,
            json!({"type": FAV_PIN_ORDER, "order": [], "x": 1})
        )
        .is_err());
    }

    // ---- DESIGN-sent-count-autofav r1 (9ad07 12-17) ----

    fn count_of(dir: &Path, t: &str) -> Option<u64> {
        history_add(dir, t, "seat_1", None).map(|x| x.count)
    }

    /// §2-1/2: the same sentence (white space aside) is one entry, counted, moved first.
    #[test]
    fn sends_of_one_sentence_are_counted_on_one_entry() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(count_of(d, "甲 句"), Some(1));
        assert_eq!(count_of(d, "乙"), Some(1));
        assert_eq!(
            count_of(d, "  甲\n 句 "),
            Some(2),
            "reason: same_sentence_not_counted"
        );
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        let l = h["history"].as_array().unwrap();
        assert_eq!(l.len(), 2, "reason: same_sentence_two_entries");
        assert_eq!(
            (l[0]["count"].as_u64(), l[1]["count"].as_u64()),
            (Some(2), Some(1))
        );
        assert_eq!(l[0]["to"], "seat_1", "reason: to_not_kept");
        assert_eq!(l[0]["auto_fav"], false);
    }

    /// §2-4/5: the 6th send makes an automatic favourite (5 do not), once; taken off, it is
    /// never added on its own again.
    #[test]
    fn the_sixth_send_makes_a_favourite_once_and_not_after_it_is_taken_off() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for i in 1..=AUTO_FAV_AFTER {
            let x = history_add(d, "部署到測試機", "", None).unwrap();
            assert!(!x.auto_fav_added, "reason: auto_fav_too_early {i}");
        }
        let favs =
            |d: &Path| a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap()["favorites"].clone();
        assert!(
            favs(d).as_array().unwrap().is_empty(),
            "reason: auto_fav_too_early"
        );
        let x = history_add(d, "部署到測試機", "", None).unwrap();
        assert_eq!(
            (x.count, x.auto_fav_added),
            (6, true),
            "reason: no_auto_fav_on_sixth"
        );
        let f = favs(d);
        assert_eq!(f.as_array().unwrap().len(), 1);
        assert_eq!(f[0]["auto"], true, "reason: auto_not_said");
        assert_eq!(f[0]["tag"], AUTO_TAG);
        assert_eq!(f[0]["count"], 6, "reason: fav_count_not_kept");
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        assert_eq!(h["history"][0]["auto_fav"], true);
        let x = history_add(d, "部署到測試機", "", None).unwrap();
        assert!(!x.auto_fav_added, "reason: auto_fav_twice");
        assert_eq!(favs(d)[0]["count"], 7, "reason: fav_count_not_kept");
        let id = favs(d)[0]["fav_id"].as_str().unwrap().to_owned();
        a(d, FAV_DELETE, json!({"type": FAV_DELETE, "fav_id": id})).unwrap();
        for _ in 0..3 {
            let x = history_add(d, "部署到測試機", "", None).unwrap();
            assert!(!x.auto_fav_added, "reason: auto_fav_after_taken_off");
        }
        assert!(
            favs(d).as_array().unwrap().is_empty(),
            "reason: auto_fav_after_taken_off"
        );
        // another sentence's taking off does not hold this one back
        for _ in 0..6 {
            history_add(d, "看收據", "", None).unwrap();
        }
        assert_eq!(
            favs(d).as_array().unwrap().len(),
            1,
            "reason: no_auto_fav_on_sixth"
        );
    }

    /// §2-8, afb95 L1: a sentence pushed out of the 100 keeps its count, by an HMAC only; the
    /// file holds no copy of its text.
    #[test]
    fn a_sentence_pushed_out_keeps_counting_by_hash_only() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(count_of(d, "很少用的一句話"), Some(1));
        assert_eq!(count_of(d, "很少用的一句話"), Some(2));
        for i in 0..HISTORY_MAX {
            assert!(add(d, &format!("第 {i} 句")));
        }
        let file = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(
            !file.contains("很少用的一句話"),
            "reason: text_kept_after_push_out"
        );
        let raw: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(
            raw["counts"].as_array().unwrap().len(),
            1,
            "reason: count_dropped"
        );
        let pushed = raw["counts"][0]["h"].clone();
        assert_eq!(
            count_of(d, "很少用的一句話"),
            Some(3),
            "reason: count_dropped"
        );
        // back in the history: its hashed count goes (第 0 句 was pushed out in its place)
        let raw: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert!(
            raw["counts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["h"] != pushed),
            "reason: count_kept_twice"
        );
    }

    /// afb95 L1: the same sentence the same hash under one key; another key another hash; RFC
    /// 4231 case 2 (first 16 bytes); the key file is the owner's only.
    #[test]
    fn the_hash_is_an_hmac_under_this_folders_key() {
        assert_eq!(
            mac(b"Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c7",
            "reason: not_hmac"
        );
        let (k1, k2) = ([1u8; 32], [2u8; 32]);
        assert_eq!(mac(&k1, "一句"), mac(&k1, "一句"));
        assert_ne!(
            mac(&k1, "一句"),
            mac(&k2, "一句"),
            "reason: same_hash_any_key"
        );
        assert_ne!(mac(&k1, "一句"), mac(&k1, "二句"));
        let (x, y) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (kx, ky) = (key(x.path()).unwrap(), key(y.path()).unwrap());
        assert_eq!(kx.len(), 32);
        assert_ne!(kx, ky, "reason: key_not_random");
        assert_eq!(key(x.path()).unwrap(), kx, "reason: key_not_kept");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(x.path().join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "reason: key_not_owner_only");
        }
    }

    /// afb95 ③: a text that looks like a secret is not counted, kept or made a favourite.
    #[test]
    fn a_secret_is_never_counted() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for _ in 0..7 {
            assert_eq!(
                history_add(d, TOKENS[0], "", None),
                None,
                "reason: secret_counted"
            );
        }
        let file = std::fs::read_to_string(d.join(FILE)).unwrap_or_default();
        assert!(!file.contains(TOKENS[0]), "reason: secret_counted");
        assert!(!file.contains("\"h\""), "reason: secret_counted");
    }

    /// afb95 L3: one idem_key counts once.
    #[test]
    fn one_idem_key_counts_once() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(history_add(d, "一句", "", Some("k1")).is_some());
        assert_eq!(
            history_add(d, "一句", "", Some("k1")),
            None,
            "reason: idem_counted_twice"
        );
        assert_eq!(
            history_add(d, "一句", "", Some("k2")).map(|x| x.count),
            Some(2)
        );
    }

    /// afb95 L1, 9ad07 12-17: clearing all (stars kept or not) deletes the older file's backup,
    /// so no cleared words stay on the disk; one deleted by n keeps it.
    #[test]
    fn a_clear_leaves_no_old_text_in_the_backup() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let old = json!({"version": 1, "next_n": 1, "history": [
            {"n": 1, "text": "舊的一句", "at": "2026-12-17T01:00:01Z"}],
            "favorites": [], "cats": []});
        std::fs::write(d.join(FILE), serde_json::to_vec(&old).unwrap()).unwrap();
        a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        let files = |d: &Path| std::fs::read_dir(d.join(BACKUP_DIR)).unwrap().count();
        assert_eq!(files(d), 1, "precondition: a backup");
        // one deleted by n keeps the backup and says nothing of it
        let one = a(d, HISTORY_DELETE, json!({"type": HISTORY_DELETE, "n": 1})).unwrap();
        assert!(one.get("backup").is_none());
        assert_eq!(files(d), 1);
        let r = a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true, "keep_starred": true}),
        )
        .unwrap();
        assert_eq!(r["backup"], "cleared", "reason: backup_kept_after_clear");
        assert_eq!(files(d), 0, "reason: old_text_left_in_backup");
        let again = a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true}),
        )
        .unwrap();
        assert_eq!(again["backup"], "none");
    }

    /// afb95 REVIEW-r45-18992-top M1: a backup folder that is a link is never followed: clearing
    /// deletes nothing where it points (and says not_cleared), a merge writes nothing there.
    #[cfg(unix)]
    #[test]
    fn a_linked_backup_folder_is_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("data");
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("keep.txt"), "not the backup's").unwrap();
        std::os::unix::fs::symlink(&elsewhere, d.join(BACKUP_DIR)).unwrap();
        let old = json!({"version": 1, "next_n": 1, "history": [
            {"n": 1, "text": "舊的一句", "at": "2026-12-17T01:00:01Z"}],
            "favorites": [], "cats": []});
        std::fs::write(d.join(FILE), serde_json::to_vec(&old).unwrap()).unwrap();
        let there = |p: &Path| std::fs::read_dir(p).unwrap().count();
        assert!(
            a(&d, HISTORY_LIST, json!({"type": HISTORY_LIST})).is_err(),
            "reason: merged_without_backup"
        );
        assert_eq!(there(&elsewhere), 1, "reason: backup_written_through_link");
        std::fs::remove_file(d.join(FILE)).unwrap();
        let r = a(
            &d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true}),
        )
        .unwrap();
        assert_eq!(
            r["backup"], "not_cleared",
            "reason: linked_backup_said_cleared"
        );
        assert!(
            elsewhere.join("keep.txt").exists(),
            "reason: clear_followed_link"
        );
    }

    /// afb95 L2, 9ad07 12-17: a key file of the wrong length stops counting by hash, says so
    /// (the send's answer and the page's read), and is never replaced by aibd.
    #[test]
    fn a_key_of_the_wrong_length_is_said_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(add(d, "第一句"));
        assert_eq!(history_add(d, "第二句", "", None).unwrap().off, None);
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        assert_eq!(h["counting"], json!({"on": true}));
        std::fs::write(d.join(KEY_FILE), b"short").unwrap();
        let got = history_add(d, "第三句", "", None).unwrap();
        assert_eq!(
            got.off,
            Some(KEY_WRONG_LENGTH),
            "reason: counting_off_silent"
        );
        assert_eq!(
            std::fs::read(d.join(KEY_FILE)).unwrap(),
            b"short",
            "reason: key_replaced"
        );
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        assert_eq!(
            h["counting"],
            json!({"on": false, "why": KEY_WRONG_LENGTH}),
            "reason: read_says_counting_on"
        );
    }

    /// afb95 M2 (REVIEW-r45-18992-top): with the key unreadable, a taken-off automatic
    /// favourite cannot be known, so the 6th send makes none.
    #[test]
    fn no_automatic_favourite_while_the_key_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(add(d, "第一句"));
        std::fs::write(d.join(KEY_FILE), b"short").unwrap();
        for i in 1..=AUTO_FAV_AFTER + 1 {
            let x = history_add(d, "部署到測試機", "", None).unwrap();
            assert_eq!(x.count, i, "reason: not_counted_without_key");
            assert!(!x.auto_fav_added, "reason: auto_fav_without_key {i}");
        }
        assert!(
            a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap()["favorites"]
                .as_array()
                .unwrap()
                .is_empty(),
            "reason: auto_fav_without_key"
        );
    }

    /// §3, afb95 L2: an older file is merged once into one entry a sentence, after a backup
    /// equal to it; read again, nothing is counted twice and no second backup is made; an older
    /// aibd still reads the merged file (version 1).
    #[test]
    fn an_older_file_is_merged_once_after_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let old = json!({"version": 1, "next_n": 3, "history": [
            {"n": 3, "text": "甲", "at": "2026-12-17T01:00:03Z"},
            {"n": 2, "text": "乙", "at": "2026-12-17T01:00:02Z"},
            {"n": 1, "text": " 甲 ", "at": "2026-12-17T01:00:01Z"}],
            "favorites": [], "cats": []});
        let bytes = serde_json::to_vec(&old).unwrap();
        std::fs::write(d.join(FILE), &bytes).unwrap();
        let backups = |d: &Path| -> Vec<PathBuf> {
            std::fs::read_dir(d.join(BACKUP_DIR))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.to_string_lossy().contains(FILE))
                .collect()
        };
        for _ in 0..2 {
            let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
            let l = h["history"].as_array().unwrap();
            assert_eq!(l.len(), 2, "reason: not_merged");
            assert_eq!(
                (l[0]["text"].as_str(), l[0]["count"].as_u64()),
                (Some("甲"), Some(2)),
                "reason: merged_twice"
            );
        }
        let b = backups(d);
        assert_eq!(b.len(), 1, "reason: backup_not_once");
        assert_eq!(
            std::fs::read(&b[0]).unwrap(),
            bytes,
            "reason: backup_not_the_file"
        );
        // an older aibd's reading: version 1, the fields it knows
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct OldSent {
            n: u64,
            text: String,
            at: String,
        }
        #[derive(Deserialize)]
        struct OldDoc {
            version: u32,
            history: Vec<OldSent>,
        }
        let o: OldDoc = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            (o.version, o.history.len()),
            (1, 2),
            "reason: older_aibd_refuses"
        );
        // nothing kept yet: a read writes no file
        let e = tempfile::tempdir().unwrap();
        a(e.path(), HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        assert!(!e.path().join(FILE).exists(), "reason: read_wrote_file");
    }

    /// §2-7: clearing all but the starred keeps the starred sentences' counts, and a favourite
    /// keeps its count when the history was cleared around it.
    #[test]
    fn clearing_keeps_the_starred_counts() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for _ in 0..3 {
            add(d, "甲");
        }
        add(d, "乙");
        a(d, FAV_ADD, json!({"type": FAV_ADD, "text": "甲"})).unwrap();
        let f = a(d, FAV_LIST, json!({"type": FAV_LIST})).unwrap();
        assert_eq!(
            f["favorites"][0]["count"], 3,
            "reason: fav_count_not_from_history"
        );
        a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true, "keep_starred": true}),
        )
        .unwrap();
        let h = a(d, HISTORY_LIST, json!({"type": HISTORY_LIST})).unwrap();
        assert_eq!(h["history"][0]["count"], 3, "reason: starred_count_lost");
        a(
            d,
            HISTORY_DELETE,
            json!({"type": HISTORY_DELETE, "all": true}),
        )
        .unwrap();
        assert_eq!(count_of(d, "甲"), Some(4), "reason: starred_count_lost");
        assert_eq!(count_of(d, "乙"), Some(1), "reason: cleared_count_kept");
    }
}
