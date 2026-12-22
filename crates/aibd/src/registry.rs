//! N-ws-open-bind (SPEC-workspace-multiseat §22b, Andy 11-19 04:5x): the roles and second
//! brains a page picks when it adds a seat, each with a uid aibd makes, and the page's
//! `+ 新增` for each list. Persona cards stay where they are (`crate::personas`); a new
//! persona is asked here and needs the owner's fingerprint.
//!
//! Boundary (5d33a CHECK-ws-open-bind-5d33a-1119): only the built-in page in this pairing
//! adds (the caller checks); uids are made here, never taken from a page; a role the person
//! adds carries no permission (only the six built-in uids mean anything to aibd); adding a
//! persona's text or a second brain is a `Command` fingerprint ([`crate::owner_ok`]); a
//! brain's folder is never a string a page sends, only one of the candidates aibd lists.
//!
//! 能看 stage: the list lives in `<data>/registry.json`; brains have no candidates yet
//! (`demo: true`), and every fingerprinted add answers what the owner check answers.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::api::AppState;

pub const ROLE_ADD: &str = "role_add";
pub const PERSONA_ADD: &str = "persona_add";
pub const BRAIN_ADD: &str = "brain_add";
pub const RENAME: &str = "registry_rename";

/// The six built-in roles: their uid is the word the assignments already store
/// (`crate::assign::ROLES`), their names and one line each are the page's.
pub const BUILTIN_ROLES: [(&str, &str, &str); 6] = [
    ("author", "作者", "寫這一項的程式或文件"),
    ("reviewer", "審查", "看別人寫的,找出問題"),
    ("verifier", "驗收", "照步驟實際走一遍"),
    ("deployer", "換上", "把審過的版本換上去"),
    ("depends", "相依", "這一項要等他的東西"),
    ("observer", "旁聽", "只看不動手"),
];

pub const NAME_MAX: usize = 20;
pub const WHAT_MAX: usize = 80;
const LIST_MAX: usize = 200;
const QUERY_MAX: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub uid: String,
    pub name: String,
    #[serde(default)]
    pub what: String,
    /// A brain's route key in the 1.x route registry; never served to a page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_key: Option<String>,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    #[serde(default)]
    pub roles: Vec<Entry>,
    #[serde(default)]
    pub brains: Vec<Entry>,
}

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn file(data: &Path) -> PathBuf {
    data.join("registry.json")
}

fn data_dir(st: &AppState) -> PathBuf {
    let p = st.sessions.private_dir();
    p.parent().unwrap_or(p).to_path_buf()
}

pub fn load(data: &Path) -> Result<Registry, String> {
    match std::fs::read(file(data)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("registry.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(e) => Err(format!("registry.json: {e}")),
    }
}

fn save(data: &Path, r: &Registry) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?;
    let tmp = data.join("registry.json.tmp");
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file(data)).map_err(|e| e.to_string())
}

pub(crate) fn save_for_merge(data: &Path, r: &Registry) -> Result<(), String> {
    save(data, r)
}

/// `<prefix>` + 6 of a-z 0-9 from the OS's random source, not one of `taken`.
pub fn new_uid(
    prefix: &str,
    taken: &[&str],
    fill: impl Fn(&mut [u8]) -> Result<(), getrandom::Error>,
) -> Result<String, String> {
    const ABC: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    for _ in 0..16 {
        let mut b = [0u8; 6];
        fill(&mut b).map_err(|e| format!("uid: {e}"))?;
        let tail: String = b
            .iter()
            .map(|x| ABC[usize::from(*x) % ABC.len()] as char)
            .collect();
        let uid = format!("{prefix}{tail}");
        if !taken.contains(&uid.as_str()) {
            return Ok(uid);
        }
    }
    Err("uid: no free one in 16 draws".into())
}

/// A name or a line a page typed: control characters out, trimmed, length-checked.
pub fn clean(s: &str, max: usize) -> Option<String> {
    let t: String = s.chars().filter(|c| !c.is_control()).collect();
    let t = t.trim().to_string();
    (!t.is_empty() && t.chars().count() <= max).then_some(t)
}

/// Same names stay apart by a tail of the uid (§22b-3: 同名加尾碼區分).
fn shown(entries: &[(String, String)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(uid, name)| {
            let twins = entries.iter().filter(|(_, n)| n == name).count();
            let tail: String = uid
                .chars()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let label = if twins > 1 {
                format!("{name}·{tail}")
            } else {
                name.clone()
            };
            (uid.clone(), label)
        })
        .collect()
}

pub fn roles_body(r: &Registry) -> Value {
    let mut all: Vec<(String, String, String, bool)> = BUILTIN_ROLES
        .iter()
        .map(|(u, n, w)| ((*u).to_string(), (*n).to_string(), (*w).to_string(), true))
        .collect();
    all.extend(
        r.roles
            .iter()
            .map(|e| (e.uid.clone(), e.name.clone(), e.what.clone(), false)),
    );
    let names: Vec<(String, String)> = all
        .iter()
        .map(|(u, n, _, _)| (u.clone(), n.clone()))
        .collect();
    let labels = shown(&names);
    json!({"roles": all.iter().zip(labels).map(|((u, _, w, b), (_, l))| json!({
        "uid": u, "name": l, "what": w, "builtin": b
    })).collect::<Vec<_>>()})
}

/// §7-4 (SPEC-ai-partner-open-ebab8-1122 §7 4, CHECKLIST-aipartner-aibd-9918e-1122): the
/// second brain a persona is usually opened with, read from the seats aibd opened with it
/// (their meta keeps the brain's route key). Only registered brains count; a seat with no
/// brain or one no longer in the registry is not counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usual {
    /// The brain's uid (`brn_…`), never its route key.
    pub brain: String,
    /// How many of the persona's seats were opened with it.
    pub seats: usize,
}

/// Each persona's [`Usual`] brain: the one most of its seats were opened with; on a tie the
/// one used most recently (`updated_at`), then the smaller uid, so the answer never depends
/// on the order the seats are read in.
pub fn usual_brains(r: &Registry, metas: &[aib_store::SeatMeta]) -> BTreeMap<String, Usual> {
    let uid_of: HashMap<&str, &str> = r
        .brains
        .iter()
        .filter_map(|e| e.route_key.as_deref().map(|k| (k, e.uid.as_str())))
        .collect();
    // (persona, brain) -> (seats, newest updated_at)
    let mut tally: BTreeMap<(&str, &str), (usize, &str)> = BTreeMap::new();
    for m in metas {
        let (Some(p), Some(route)) = (m.persona_uid.as_deref(), m.brain_route.as_deref()) else {
            continue;
        };
        let Some(b) = uid_of.get(route) else {
            continue;
        };
        let t = tally.entry((p, b)).or_insert((0, ""));
        t.0 += 1;
        t.1 = t.1.max(utc_stamp(&m.updated_at));
    }
    let mut out: BTreeMap<String, (Usual, &str)> = BTreeMap::new();
    for ((p, b), (n, at)) in tally {
        let better = match out.get(p) {
            None => true,
            Some((u, uat)) => (n, at) > (u.seats, *uat),
        };
        if better {
            let u = Usual {
                brain: b.to_string(),
                seats: n,
            };
            out.insert(p.to_string(), (u, at));
        }
    }
    out.into_iter().map(|(p, (u, _))| (p, u)).collect()
}

/// f163c REVIEW-s4a N2: `updated_at` is compared as text, which is time order only for
/// aibd's own stamp (`sessions::now_rfc3339`: UTC, milliseconds, `Z`, 24 characters). Any
/// other shape (an offset, no fraction) counts as the oldest instead of being misordered.
fn utc_stamp(s: &str) -> &str {
    let b = s.as_bytes();
    let shaped = b.len() == 24 && b[10] == b'T' && b[19] == b'.' && b[23] == b'Z';
    if shaped {
        s
    } else {
        ""
    }
}

/// [`usual_brains`] from the registry file and the store; nothing when either cannot be
/// read (a list without suggestions still answers). Blocking.
pub fn usual_of(data: &Path, store: &aib_store::Store) -> BTreeMap<String, Usual> {
    let r = match load(data) {
        Ok(r) => with_library(r, &listing_now(data)),
        Err(e) => {
            tracing::warn!(why = %e, "usual brains: registry unreadable");
            return BTreeMap::new();
        }
    };
    let mut usual = match store.seat_metas() {
        Ok(m) => usual_brains(&r, &m),
        Err(e) => {
            tracing::warn!(error = %e, "usual brains: seats unreadable");
            BTreeMap::new()
        }
    };
    // r41 #9: a persona no 2.0 seat opened with a brain takes the one its 1.x cards named
    if let Some(home) = crate::plugins_page::home_now() {
        let old = route_keys_1x(&home.join("identity").join("agents"));
        with_1x(&mut usual, &r, &old);
    }
    usual
}

/// r41 #9 (9ad07 12-16, ledger #9): the 1.x cards' brains (`<ez2 home>/identity/agents/*.json`,
/// read only: R9) — each persona (`persona_card`) to the route key most of its cards name
/// (`brain_route_key`); on a tie the newest card's (`created_wall_ms`), then the smaller key.
/// A file that is a link, larger than [`OLD_CARD_MAX`] or not read is skipped; at most
/// [`OLD_CARDS_MAX`] files.
pub fn route_keys_1x(dir: &Path) -> BTreeMap<String, String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    // (persona, route) -> (cards, newest)
    let mut tally: BTreeMap<(String, String), (usize, i64)> = BTreeMap::new();
    for e in rd.flatten().take(OLD_CARDS_MAX) {
        let p = e.path();
        let plain =
            std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() <= OLD_CARD_MAX);
        if !plain || p.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let Some(v) = std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let (Some(who), Some(route)) = (
            v.get("persona_card").and_then(Value::as_str),
            v.get("brain_route_key").and_then(Value::as_str),
        ) else {
            continue;
        };
        if who.is_empty() || route.is_empty() {
            continue;
        }
        let at = v
            .get("created_wall_ms")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let t = tally
            .entry((who.to_string(), route.to_string()))
            .or_insert((0, 0));
        t.0 += 1;
        t.1 = t.1.max(at);
    }
    let mut best: BTreeMap<String, (String, usize, i64)> = BTreeMap::new();
    for ((who, route), (n, at)) in tally {
        let better = match best.get(&who) {
            None => true,
            Some((_, bn, bat)) => (n, at) > (*bn, *bat),
        };
        if better {
            best.insert(who, (route, n, at));
        }
    }
    best.into_iter().map(|(w, (r, _, _))| (w, r)).collect()
}

/// Personas with no [`Usual`] brain take their 1.x route key's brain, only when the library
/// (or the registry) has that route key: one it does not have preselects nothing (9ad07 12-16:
/// core.site_ops is not in the index; never another brain instead).
pub fn with_1x(usual: &mut BTreeMap<String, Usual>, r: &Registry, old: &BTreeMap<String, String>) {
    for (who, route) in old {
        if usual.contains_key(who) {
            continue;
        }
        if let Some(e) = r
            .brains
            .iter()
            .find(|e| e.route_key.as_deref() == Some(route.as_str()))
        {
            usual.insert(
                who.clone(),
                Usual {
                    brain: e.uid.clone(),
                    seats: 0,
                },
            );
        }
    }
}

/// At most this many 1.x card files are read.
pub const OLD_CARDS_MAX: usize = 2000;
/// A 1.x card file larger than this is skipped.
pub const OLD_CARD_MAX: u64 = 256 * 1024;

/// The uid a library brain is listed under: `brk_` + 8 hex of its route key's sha256 (stable
/// across starts and machines; the route key itself is never served).
pub fn library_uid(route_key: &str) -> String {
    let id = candidate_id(route_key);
    format!("brk_{}", id.trim_start_matches("cand_"))
}

/// The registry's brains, then one entry for each brain the listing names that the registry
/// does not have (r41 #9: the library's own index lists the brains; nothing is written).
pub fn with_library(mut r: Registry, l: &Listing) -> Registry {
    let clash = collided(&r, l);
    for c in l.list() {
        if r.brains
            .iter()
            .any(|e| e.route_key.as_deref() == Some(c.route_key.as_str()))
            || clash.contains(&library_uid(&c.route_key))
        {
            continue;
        }
        let name = if c.title.is_empty() {
            c.route_key.clone()
        } else {
            c.title.clone()
        };
        r.brains.push(Entry {
            uid: library_uid(&c.route_key),
            name,
            what: String::new(),
            route_key: Some(c.route_key.clone()),
            added_at: 0,
        });
    }
    r
}

/// afb95 REVIEW-r41-plans B3: the library uids two or more of the listing's route keys share
/// (8 hex of a sha256 can be made to clash) and the registry does not already have; none of
/// them is listed or opened (the binding keeps the whole route key, never the uid).
pub fn collided(r: &Registry, l: &Listing) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for c in l.list() {
        if r.brains
            .iter()
            .any(|e| e.route_key.as_deref() == Some(c.route_key.as_str()))
        {
            continue;
        }
        *seen.entry(library_uid(&c.route_key)).or_insert(0) += 1;
    }
    seen.into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(u, _)| u)
        .collect()
}

/// The listing as this aibd's environment finds it.
pub fn listing_now(data: &Path) -> Listing {
    listing(data, |k| std::env::var(k).ok())
}

/// `library` of `GET /api/v1/brains`: why the list may be short (the page says it).
pub fn library_word(l: &Listing) -> &'static str {
    match l {
        Listing::File(_) | Listing::Library(_) => "ok",
        Listing::Unset(_) => "unset",
        Listing::Unusable(_) => "unusable",
        Listing::IndexUnreadable => "index_unreadable",
    }
}

/// `library_why` beside [`library_word`]: the fixed word saying why there is no library
/// (`default_missing`, `root_is_link`, ...), never its path; none when there is one.
pub fn library_why(l: &Listing) -> Option<&'static str> {
    match l {
        Listing::Unset(w) | Listing::Unusable(w) => Some(*w),
        Listing::File(_) | Listing::Library(_) | Listing::IndexUnreadable => None,
    }
}

/// `GET /api/v1/brains`'s body. `suggested_for`: the personas whose [`usual_brains`] is
/// this brain (the page preselects it when one of them is picked).
pub fn brains_body(r: &Registry, q: Option<&str>, usual: &BTreeMap<String, Usual>) -> Value {
    let q = q.map(str::to_lowercase);
    let names: Vec<(String, String)> = r
        .brains
        .iter()
        .map(|e| (e.uid.clone(), e.name.clone()))
        .collect();
    let labels = shown(&names);
    let list: Vec<Value> = r
        .brains
        .iter()
        .zip(labels)
        .filter(|(e, _)| {
            q.as_deref()
                .is_none_or(|q| e.name.to_lowercase().contains(q) || e.uid.contains(q))
        })
        .take(QUERY_MAX)
        .map(|(e, (_, l))| {
            let for_: Vec<&str> = usual
                .iter()
                .filter(|(_, u)| u.brain == e.uid)
                .map(|(p, _)| p.as_str())
                .collect();
            json!({"uid": e.uid, "name": l, "what": e.what, "suggested_for": for_})
        })
        .collect();
    // 能看: no candidate roots yet, so an empty list is a stand-in the page marks 示意
    json!({"brains": list, "demo": r.brains.is_empty()})
}

fn internal(why: &str) -> Response {
    tracing::warn!(why, "registry");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(
            json!({"code": "internal", "message": "the registry could not be read or written",
            "request_id": crate::guard::request_id()}),
        ),
    )
        .into_response()
}

fn bad(reason: &str, message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(
            json!({"code": "invalid_request", "reason": reason, "message": message,
            "request_id": crate::guard::request_id()}),
        ),
    )
        .into_response()
}

/// `GET /api/v1/roles`
pub async fn roles(State(st): State<AppState>) -> Response {
    match load(&data_dir(&st)) {
        Ok(r) => {
            let Some(gone) = crate::persona_edit::archived_uids(&st.messages, "role") else {
                return internal("archived roles unreadable");
            };
            Json(split_archived(roles_body(&r), "roles", &gone)).into_response()
        }
        Err(e) => internal(&e),
    }
}

/// A1: `body[key]`'s rows whose uid is archived move to `body.archived`.
pub fn split_archived(
    mut body: Value,
    key: &str,
    gone: &std::collections::BTreeSet<String>,
) -> Value {
    let rows = body[key].as_array().cloned().unwrap_or_default();
    let (old, live): (Vec<Value>, Vec<Value>) = rows
        .into_iter()
        .partition(|r| r["uid"].as_str().is_some_and(|u| gone.contains(u)));
    body[key] = Value::Array(live);
    body["archived"] = Value::Array(old);
    body
}

#[derive(Deserialize)]
pub struct BrainQuery {
    q: Option<String>,
}

/// `GET /api/v1/brains?q=`
pub async fn brains(State(st): State<AppState>, Query(q): Query<BrainQuery>) -> Response {
    let (data, store, messages) = (data_dir(&st), st.store.clone(), st.messages.clone());
    let read = tokio::task::spawn_blocking(move || {
        load(&data).map(|r| {
            let l = listing_now(&data);
            let word = (library_word(&l), library_why(&l), collided(&r, &l));
            let r = with_library(r, &l);
            let u = usual_of(&data, &store);
            let gone = crate::persona_edit::archived_uids(&messages, "brain");
            (r, u, gone, word)
        })
    })
    .await;
    match read {
        Ok(Ok((r, u, Some(gone), word))) => {
            let mut b = brains_body(&r, q.q.as_deref(), &u);
            // r41 #9: why the list is short, never a stand-in; afb95 B3: the library brains
            // left out because two share a uid
            b["library"] = json!(word.0);
            b["library_why"] = json!(word.1);
            b["library_skipped"] = json!(word
                .2
                .iter()
                .map(|u| json!({"uid": u, "why": "uid_collision"}))
                .collect::<Vec<_>>());
            b["demo"] = json!(false);
            Json(split_archived(b, "brains", &gone)).into_response()
        }
        Ok(Ok((_, _, None, _))) => internal("archived brains unreadable"),
        Ok(Err(e)) => internal(&e),
        Err(_) => internal("brains read did not end"),
    }
}

/// A brain uid the page picked ⇒ its route key (what the seat's meta stores), or why not.
pub fn brain_route(data: &Path, uid: &str) -> Result<String, &'static str> {
    let r = load(data).map_err(|_| "registry_unreadable")?;
    let r = if uid.starts_with("brk_") {
        with_library(r, &listing_now(data))
    } else {
        r
    };
    r.brains
        .iter()
        .find(|e| e.uid == uid)
        .and_then(|e| e.route_key.clone())
        .ok_or("brain_unknown")
}

/// All brain uids registered for `route_key`.
pub fn brain_uids_for_route(data: &Path, route_key: &str) -> Result<Vec<String>, &'static str> {
    let r = load(data).map_err(|_| "registry_unreadable")?;
    let mut uids: Vec<String> = r
        .brains
        .into_iter()
        .filter(|e| e.route_key.as_deref() == Some(route_key))
        .map(|e| e.uid)
        .collect();
    // r41 #9: the uid a library brain is listed under is archived as any other
    uids.push(library_uid(route_key));
    Ok(uids)
}

/// One second brain a person may register (043dd 05:13: the add form picks one of these,
/// never types a path). Listed from `<data>/brain-candidates.json` when that file is there (a list
/// of `{route_key, title, notes?}`, kept for tests and fixed previews), else from the library
/// `brain_root` finds (c12: no path is written in, DECISION-brain-root-c12-7b81e-1120); the page
/// sees `cand_` + 8 hex of the route key's sha256 and the title, never the key or a folder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Candidate {
    pub route_key: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub notes: Option<u64>,
}

pub fn candidate_id(route_key: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(route_key.as_bytes());
    format!(
        "cand_{}",
        d[..4]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

/// Where the second-brain library is. Andy 12-16 23:3x (9ad07 q_8cf9226d4c11615a), replacing
/// 11-19's 「不寫死」: 「~/Ez2/Vault-uid 應該是我們自已的，是符合 obs 格式，但沒有要放在obs裡面，並且改
/// 預設成 ~/Ez2/Vault 這是所有的存放庫預設路徑，但之後可以讓用戶透過外掛(還沒寫)設定」. So the
/// default is written in ([`LIBRARY_DEFAULT`] under this aibd's own home, reviewed code) and
/// the owner may set another later through a plugin, fingerprinted ([`owner_set`]: r41 only
/// reserves it, always none). No environment variable and no `~/.ez2-aib/vault-dir` decides
/// it (afb95 REVIEW-r41-plans-8-9-10 B1 and q_6720c2a3765f85ed (a): any seat can write
/// those and point the library at `~/.ssh`). home = `HOME`, else `USERPROFILE`: this aibd's
/// own, never `AIBD_SEAT_HOME` (a preview's home holds the copy it is given, r41 #10). The
/// root is looked at without following a link: a real folder this user owns, else
/// [`BrainRoot::Unusable`] with why; the default not there is `default_missing`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrainRoot {
    /// No home to find the default under.
    Unset,
    Unusable(&'static str),
    At(&'static str, PathBuf),
}

/// The library's default place under this aibd's home (Andy 12-16).
pub const LIBRARY_DEFAULT: [&str; 2] = ["Ez2", "Vault"];
/// The owner operation the aib-brain-lib plugin sets the library with (r41 #13,
/// [`crate::brain_lib`]): on the owner's page, the full path in the window, signed.
pub const LIBRARY_SET_OP: &str = "brain.library_set";

/// The library the owner set through the plugin ([`crate::brain_lib::owner_set`]): none when
/// no row is there; a row that does not check out (its signature, this machine's key, the
/// places a library may not be) is why, never the default instead (afb95 #13 M2).
pub fn owner_set() -> Option<Result<PathBuf, &'static str>> {
    crate::brain_lib::owner_set()
}

pub fn brain_root(lookup: impl Fn(&str) -> Option<String>) -> BrainRoot {
    brain_root_from(owner_set(), lookup)
}

/// [`brain_root`] with the owner's setting given: that one first, else the default under home.
pub fn brain_root_from(
    set: Option<Result<PathBuf, &'static str>>,
    lookup: impl Fn(&str) -> Option<String>,
) -> BrainRoot {
    let (from, p) = match set {
        Some(Err(why)) => return BrainRoot::Unusable(why),
        Some(Ok(p)) => ("owner_set", p),
        None => {
            let abs = |h: &String| Path::new(h).is_absolute();
            let Some(home) = lookup("HOME")
                .filter(abs)
                .or_else(|| lookup("USERPROFILE").filter(abs))
            else {
                return BrainRoot::Unset;
            };
            let p = LIBRARY_DEFAULT
                .iter()
                .fold(PathBuf::from(home), |p, s| p.join(s));
            ("default", p)
        }
    };
    match root_checked(&p) {
        Ok(()) => BrainRoot::At(from, p),
        Err("root_missing") if from == "default" => BrainRoot::Unusable("default_missing"),
        Err(why) => BrainRoot::Unusable(why),
    }
}

/// `p` as a library's root: absolute, there, a folder and not a link (looked at without
/// following one), owned by this user (unix).
pub fn root_checked(p: &Path) -> Result<(), &'static str> {
    if !p.is_absolute() {
        return Err("root_not_absolute");
    }
    let m = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("root_missing"),
        Err(_) => return Err("root_unreadable"),
    };
    if m.file_type().is_symlink() {
        return Err("root_is_link");
    }
    if !m.is_dir() {
        return Err("root_not_folder");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.uid() != nix::unistd::geteuid().as_raw() {
            return Err("root_not_owned");
        }
    }
    Ok(())
}

/// The brains the library's own index lists (`<root>/.ez2/index/folder-id-index.json`): every
/// active folder with a route key (c12 Q1: a route key means it was registered; the kind does
/// not decide). `None` when the index cannot be read.
/// aibd §3 brain_note (DESIGN-brainnote-08de5-1123 §1b): the folder of the active brain whose
/// route key is `route_key`, as the library's index names it (`folderPath`, inside `root`), or
/// why not. The path is checked to stay inside the library: `/`-separated pieces, none empty,
/// `.` or `..`, no `\`, not absolute; the caller still walks it without following a link.
pub fn brain_folder(root: &Path, route_key: &str) -> Result<String, &'static str> {
    brain_place(root, route_key).map(|(folder, _)| folder)
}

/// [`brain_folder`], and the folder's 1.x id (`fld_…`; empty when the index has none).
pub fn brain_place(root: &Path, route_key: &str) -> Result<(String, String), &'static str> {
    let b = std::fs::read(root.join(".ez2").join("index").join("folder-id-index.json"))
        .map_err(|_| "brain_index_unreadable")?;
    let v: Value = serde_json::from_slice(&b).map_err(|_| "brain_index_unreadable")?;
    let items = v
        .get("items")
        .and_then(Value::as_array)
        .ok_or("brain_index_unreadable")?;
    let hit = items
        .iter()
        .find(|i| {
            i.get("status").and_then(Value::as_str) == Some("active")
                && i.get("routeKey").and_then(Value::as_str) == Some(route_key)
        })
        .ok_or("brain_unknown")?;
    let p = hit
        .get("folderPath")
        .and_then(Value::as_str)
        .ok_or("brain_unknown")?;
    if aib_store::brain_notes::rel_path_ok(p) {
        let id = hit.get("folderId").and_then(Value::as_str).unwrap_or("");
        Ok((p.to_string(), id.to_string()))
    } else {
        Err("brain_path_unsafe")
    }
}

pub fn index_candidates(root: &Path) -> Option<Vec<Candidate>> {
    // afb95 r42bc N2: read as the library card reads it (not through a link, size bounded)
    let b = crate::brain_lib::read_plain(
        &root.join(".ez2").join("index").join("folder-id-index.json"),
    )?;
    let v: Value = serde_json::from_slice(&b).ok()?;
    let mut out = index_brains(&v)?;
    out.truncate(LIST_MAX);
    Some(out)
}

/// The brains a library's index lists that aibd uses: active, with a route key, the first of
/// each route key, inside the library. The brain list and the library card
/// ([`crate::brain_lib::index_at`]) both count these (aeb5c L3 12-17: the card said 7 brains,
/// the list had 5). `None`: no `items` list.
pub fn index_brains(v: &Value) -> Option<Vec<Candidate>> {
    let mut out: Vec<Candidate> = Vec::new();
    for i in v.get("items")?.as_array()? {
        if i.get("status").and_then(Value::as_str) != Some("active") {
            continue;
        }
        let Some(key) = i
            .get("routeKey")
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
        else {
            continue;
        };
        if out.iter().any(|c| c.route_key == key) {
            continue;
        }
        // afb95 B2: a brain whose folder is not inside the library is not listed (brain_folder
        // refuses it again at each write)
        let inside = i
            .get("folderPath")
            .and_then(Value::as_str)
            .is_some_and(aib_store::brain_notes::rel_path_ok);
        if !inside {
            tracing::warn!("brain list: a folder outside the library left out");
            continue;
        }
        out.push(Candidate {
            route_key: key.to_string(),
            title: i
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            notes: None,
        });
    }
    Some(out)
}

/// What the candidates come from: the fixed file, the library, or why there are none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    File(Vec<Candidate>),
    Library(Vec<Candidate>),
    /// No library to read, and why (`default_missing`: the default place is not there).
    Unset(&'static str),
    /// The library's place is not one to read, and why ([`root_checked`]).
    Unusable(&'static str),
    /// r41 #9: the library is set and a folder, but its index cannot be read.
    IndexUnreadable,
}

pub fn listing(data: &Path, lookup: impl Fn(&str) -> Option<String>) -> Listing {
    if let Some(v) = candidates(data) {
        return Listing::File(v);
    }
    match brain_root(lookup) {
        BrainRoot::Unset => Listing::Unset("no_home"),
        BrainRoot::Unusable("default_missing") => Listing::Unset("default_missing"),
        BrainRoot::Unusable(why) => Listing::Unusable(why),
        BrainRoot::At(_, root) => {
            index_candidates(&root).map_or(Listing::IndexUnreadable, Listing::Library)
        }
    }
}

impl Listing {
    pub fn list(&self) -> &[Candidate] {
        match self {
            Listing::File(v) | Listing::Library(v) => v,
            Listing::Unset(_) | Listing::Unusable(_) | Listing::IndexUnreadable => &[],
        }
    }
}

pub fn candidates(data: &Path) -> Option<Vec<Candidate>> {
    let b = std::fs::read(data.join("brain-candidates.json")).ok()?;
    // a bad row is skipped and logged, not the whole file (043dd 05:59: a string `notes`
    // made every candidate vanish into demo)
    let rows: Vec<Value> = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "brain-candidates.json is not a list");
            return None;
        }
    };
    let mut v: Vec<Candidate> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(i, r)| match serde_json::from_value::<Candidate>(r) {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::warn!(row = i, error = %e, "brain-candidates.json row skipped");
                None
            }
        })
        .collect();
    v.retain(|c| !c.route_key.is_empty());
    v.truncate(LIST_MAX);
    Some(v)
}

pub fn candidates_body(c: Option<&[Candidate]>) -> Value {
    match c {
        None => json!({"candidates": [], "demo": true}),
        Some(c) => json!({"candidates": c.iter().map(|c| {
            let label = if c.title.is_empty() { candidate_id(&c.route_key) } else { c.title.clone() };
            json!({"id": candidate_id(&c.route_key), "label": label, "notes": c.notes})
        }).collect::<Vec<_>>(), "demo": false}),
    }
}

/// The body with where the list came from (`root`: file / library / unset / unusable), never the
/// library's path. Unset and unusable are no demo (c12 Q2): the page says the place is missing.
pub fn listing_body(l: &Listing) -> Value {
    let mut b = candidates_body(Some(l.list()));
    b["root"] = json!(match l {
        Listing::File(_) => "file",
        Listing::Library(_) => "library",
        Listing::Unset(_) => "unset",
        Listing::Unusable(_) => "unusable",
        Listing::IndexUnreadable => "index_unreadable",
    });
    b["why"] = json!(library_why(l));
    b
}

/// `GET /api/v1/brains/candidates`
pub async fn brain_candidates(State(st): State<AppState>) -> Response {
    Json(listing_body(&listing(&data_dir(&st), |k| {
        std::env::var(k).ok()
    })))
    .into_response()
}

/// `brain_add {candidate_id, name}`: the id must be one listed now; then the fingerprint.
pub async fn brain_add(st: AppState, body: Value, by: String) -> Response {
    let id = body
        .get("candidate_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let listed = listing(&data_dir(&st), |k| std::env::var(k).ok())
        .list()
        .iter()
        .any(|c| candidate_id(&c.route_key) == id);
    if !listed {
        return bad(
            "candidate",
            "candidate_id must be one GET /api/v1/brains/candidates lists",
        );
    }
    fingerprinted_add("brain.add", body, by).await
}

pub fn data_of(st: &AppState) -> PathBuf {
    data_dir(st)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `role_add {name, what}`: no fingerprint, and the role carries no permission.
pub async fn role_add(st: AppState, body: Value) -> Response {
    let Some(name) = body
        .get("name")
        .and_then(Value::as_str)
        .and_then(|s| clean(s, NAME_MAX))
    else {
        return bad("name", "name must be 1-20 characters");
    };
    let what = body
        .get("what")
        .and_then(Value::as_str)
        .and_then(|s| clean(s, WHAT_MAX))
        .unwrap_or_default();
    let data = data_dir(&st);
    let _g = LOCK.lock().await;
    let mut r = match load(&data) {
        Ok(r) => r,
        Err(e) => return internal(&e),
    };
    if r.roles.len() >= LIST_MAX {
        return bad("full", "the role list is full");
    }
    let mut taken: Vec<&str> = BUILTIN_ROLES.iter().map(|(u, _, _)| *u).collect();
    taken.extend(r.roles.iter().map(|e| e.uid.as_str()));
    let uid = match new_uid("rol_", &taken, getrandom::fill) {
        Ok(u) => u,
        Err(e) => return internal(&e),
    };
    r.roles.push(Entry {
        uid: uid.clone(),
        name,
        what,
        route_key: None,
        added_at: now(),
    });
    if let Err(e) = save(&data, &r) {
        return internal(&e);
    }
    Json(json!({"uid": uid})).into_response()
}

/// `persona_add` / `brain_add`: a `Command` fingerprint first (5d33a CHECK-ws-open-bind);
/// until the owner check is wired every one is refused with its reason.
pub async fn fingerprinted_add(kind: &'static str, body: Value, by: String) -> Response {
    let Some(name) = body
        .get("name")
        .and_then(Value::as_str)
        .and_then(|s| clean(s, NAME_MAX))
    else {
        return bad("name", "name must be 1-20 characters");
    };
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: kind,
        resource: name,
        params: serde_json::to_vec(&body).unwrap_or_default(),
        by,
    };
    match crate::owner_ok::ask(&ask) {
        crate::owner_ok::Asked::Ticket(t) => (
            StatusCode::ACCEPTED,
            Json(
                json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                "expires_at": crate::owner_ok::expires_at(&t, None)}),
            ),
        )
            .into_response(),
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
    }
}

/// A1: change registry.json under the one lock: load, `f`, save. `f` says why not as
/// `(reason, message)`; a load or save that fails is `("registry_io", …)`.
pub async fn edit(
    data: &Path,
    f: impl FnOnce(&mut Registry) -> Result<(), (&'static str, &'static str)>,
) -> Result<(), (&'static str, &'static str)> {
    const IO: (&str, &str) = ("registry_io", "the list could not be read or written");
    let _g = LOCK.lock().await;
    let mut r = load(data).map_err(|_| IO)?;
    f(&mut r)?;
    save(data, &r).map_err(|_| IO)
}

/// `registry_rename {kind: "role", uid, name}`: a role the person added; built-in ones keep
/// their names. Personas and brains are renamed with their fingerprinted add (能用 stage).
pub async fn rename(st: AppState, body: Value) -> Response {
    if body.get("kind").and_then(Value::as_str) != Some("role") {
        return bad("kind", "only a role the person added is renamed here");
    }
    let Some(uid) = body.get("uid").and_then(Value::as_str).map(str::to_owned) else {
        return bad("uid", "uid is required");
    };
    let Some(name) = body
        .get("name")
        .and_then(Value::as_str)
        .and_then(|s| clean(s, NAME_MAX))
    else {
        return bad("name", "name must be 1-20 characters");
    };
    let data = data_dir(&st);
    let _g = LOCK.lock().await;
    let mut r = match load(&data) {
        Ok(r) => r,
        Err(e) => return internal(&e),
    };
    let Some(e) = r.roles.iter_mut().find(|e| e.uid == uid) else {
        return bad(
            "uid",
            "no such role the person added (built-in roles keep their names)",
        );
    };
    e.name = name;
    if let Err(e) = save(&data, &r) {
        return internal(&e);
    }
    Json(json!({"uid": uid})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uid_has_its_prefix_six_characters_and_never_repeats_a_taken_one() {
        let u = new_uid("rol_", &[], getrandom::fill).unwrap();
        assert!(u.starts_with("rol_") && u.len() == 10, "{u}");
        assert!(u[4..]
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
        // a source that always gives the same bytes: the first draw is taken, so none is free
        let same = |b: &mut [u8]| {
            b.fill(0);
            Ok(())
        };
        let first = new_uid("brn_", &[], same).unwrap();
        assert_eq!(first, "brn_aaaaaa");
        assert!(new_uid("brn_", &[first.as_str()], same).is_err());
    }

    #[test]
    fn the_six_built_in_roles_come_first_and_twins_are_told_apart() {
        let r = Registry {
            roles: vec![
                Entry {
                    uid: "rol_aaaa11".into(),
                    name: "整合".into(),
                    ..Default::default()
                },
                Entry {
                    uid: "rol_bbbb22".into(),
                    name: "整合".into(),
                    ..Default::default()
                },
            ],
            brains: vec![],
        };
        let b = roles_body(&r);
        let roles = b["roles"].as_array().unwrap();
        assert_eq!(roles.len(), 8);
        assert_eq!(roles[0]["uid"], "author");
        assert_eq!(roles[0]["builtin"], true);
        assert_eq!(roles[6]["name"], "整合·aa11");
        assert_eq!(roles[7]["name"], "整合·bb22");
        assert_eq!(roles[7]["builtin"], false);
    }

    #[test]
    fn a_brain_list_never_shows_where_its_notes_are() {
        let r = Registry {
            roles: vec![],
            brains: vec![Entry {
                uid: "brn_x1y2z3".into(),
                name: "AIB 2.0 核心".into(),
                route_key: Some("proj.aib2-core".into()),
                ..Default::default()
            }],
        };
        let b = brains_body(&r, Some("核心"), &BTreeMap::new());
        assert_eq!(b["brains"][0]["uid"], "brn_x1y2z3");
        assert_eq!(b["demo"], false);
        assert!(!b.to_string().contains("proj.aib2-core"));
        assert_eq!(
            brains_body(&r, Some("nothing"), &BTreeMap::new())["brains"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            brains_body(&Registry::default(), None, &BTreeMap::new())["demo"],
            true
        );
    }

    fn meta(
        seat: &str,
        persona: Option<&str>,
        route: Option<&str>,
        at: &str,
    ) -> aib_store::SeatMeta {
        aib_store::SeatMeta {
            seat_id: seat.into(),
            provider: "claude".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: persona.map(Into::into),
            brain_route: route.map(Into::into),
            updated_at: at.into(),
            mode: None,
            axis_id: None,
            cabin: None,
        }
    }

    fn two_brains() -> Registry {
        let b = |uid: &str, key: &str| Entry {
            uid: uid.into(),
            name: uid.into(),
            route_key: Some(key.into()),
            ..Default::default()
        };
        Registry {
            roles: vec![],
            brains: vec![b("brn_aaaaaa", "proj.a"), b("brn_bbbbbb", "proj.b")],
        }
    }

    /// §7-4: a persona's usual brain is the one most of its seats were opened with; a tie
    /// goes to the newest, a seat with no brain or an unregistered one does not count.
    #[test]
    fn a_persona_s_usual_brain_is_the_one_its_seats_use_most() {
        let r = two_brains();
        let m = vec![
            meta("s1", Some("p1"), Some("proj.a"), "2026-11-20T00:00:00.000Z"),
            meta("s2", Some("p1"), Some("proj.b"), "2026-11-21T00:00:00.000Z"),
            meta("s3", Some("p1"), Some("proj.a"), "2026-11-19T00:00:00.000Z"),
            // a tie: one each, the newer wins whatever the order
            meta("s4", Some("p2"), Some("proj.b"), "2026-11-22T00:00:00.000Z"),
            meta("s5", Some("p2"), Some("proj.a"), "2026-11-18T00:00:00.000Z"),
            // not counted: no brain, a brain no longer registered, no persona
            meta("s6", Some("p3"), None, "2026-11-22T00:00:00.000Z"),
            meta(
                "s7",
                Some("p3"),
                Some("proj.gone"),
                "2026-11-22T00:00:00.000Z",
            ),
            meta("s8", None, Some("proj.a"), "2026-11-22T00:00:00.000Z"),
        ];
        let u = usual_brains(&r, &m);
        assert_eq!(
            u.get("p1"),
            Some(&Usual {
                brain: "brn_aaaaaa".into(),
                seats: 2
            }),
            "reason: most_used_not_picked"
        );
        assert_eq!(
            u.get("p2").map(|x| x.brain.as_str()),
            Some("brn_bbbbbb"),
            "reason: tie_not_newest"
        );
        let mut rev = m.clone();
        rev.reverse();
        assert_eq!(usual_brains(&r, &rev), u, "reason: depends_on_seat_order");
        assert!(!u.contains_key("p3"), "reason: unregistered_brain_counted");
        assert_eq!(u.len(), 2);
        // the brain list says whom each is usual for, never a route key
        let b = brains_body(&r, None, &u);
        assert_eq!(b["brains"][0]["suggested_for"], serde_json::json!(["p1"]));
        assert_eq!(b["brains"][1]["suggested_for"], serde_json::json!(["p2"]));
        assert!(!b.to_string().contains("proj."), "reason: route_key_shown");
        // and the persona list says each persona's, null when none
        let p = crate::workspace::personas_body([("p1", "一"), ("p3", "三")].into_iter(), &u);
        assert_eq!(p["personas"][0]["usual_brain"], "brn_aaaaaa");
        assert!(p["personas"][1]["usual_brain"].is_null());
        assert_eq!(p["personas"][1]["display_name"], "三");
    }

    /// f163c REVIEW-s4a N1 / N2: one seat each at the same moment goes to the smaller uid;
    /// a stamp not in aibd's own UTC shape never wins a tie by looking newer.
    #[test]
    fn a_tie_at_the_same_moment_is_the_smaller_uid_and_odd_stamps_are_oldest() {
        let r = two_brains();
        let at = "2026-11-22T00:00:00.000Z";
        let m = vec![
            meta("s1", Some("p1"), Some("proj.b"), at),
            meta("s2", Some("p1"), Some("proj.a"), at),
            // 09:00+08:00 is 01:00Z, older than 02:00Z, but as text it sorts after it
            meta("s3", Some("p2"), Some("proj.a"), "2026-11-22T02:00:00.000Z"),
            meta(
                "s4",
                Some("p2"),
                Some("proj.b"),
                "2026-11-22T09:00:00+08:00",
            ),
        ];
        let u = usual_brains(&r, &m);
        assert_eq!(
            u.get("p1").map(|x| x.brain.as_str()),
            Some("brn_aaaaaa"),
            "reason: same_moment_not_smaller_uid"
        );
        assert_eq!(
            u.get("p2").map(|x| x.brain.as_str()),
            Some("brn_aaaaaa"),
            "reason: odd_stamp_won"
        );
    }

    #[test]
    fn typed_names_lose_control_characters_and_their_length_is_checked() {
        assert_eq!(clean("  作者\u{0007}二 ", 20).as_deref(), Some("作者二"));
        assert_eq!(clean("   ", 20), None);
        assert_eq!(clean(&"字".repeat(21), 20), None);
    }

    #[test]
    fn a_picked_brain_is_its_route_key_and_an_unknown_one_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let r = Registry {
            roles: vec![],
            brains: vec![Entry {
                uid: "brn_x1y2z3".into(),
                name: "b".into(),
                route_key: Some("proj.aib2-core".into()),
                ..Default::default()
            }],
        };
        save(d.path(), &r).unwrap();
        assert_eq!(
            brain_route(d.path(), "brn_x1y2z3").as_deref(),
            Ok("proj.aib2-core")
        );
        assert_eq!(brain_route(d.path(), "brn_nope00"), Err("brain_unknown"));
        assert_eq!(load(d.path()).unwrap(), r);
    }

    #[test]
    fn candidates_show_an_id_and_a_title_never_the_route_key() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            candidates_body(candidates(d.path()).as_deref())["demo"],
            true
        );
        std::fs::write(
            d.path().join("brain-candidates.json"),
            br#"[{"route_key": "proj.aib2-core", "title": "AIB 2.0 core", "notes": 88},
                {"route_key": "", "title": "none"},
                {"route_key": "proj.bad", "title": "bad", "notes": "many"}]"#,
        )
        .unwrap();
        let b = candidates_body(candidates(d.path()).as_deref());
        assert_eq!(b["demo"], false);
        let c = b["candidates"].as_array().unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["id"], candidate_id("proj.aib2-core"));
        assert!(c[0]["id"].as_str().unwrap().starts_with("cand_"));
        assert_eq!(c[0]["label"], "AIB 2.0 core");
        assert!(!b.to_string().contains("proj.aib2-core"));
    }

    fn env_of(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<String> {
        move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
    }

    /// Andy 12-16 (9ad07 q_8cf9226d4c11615a; afb95 q_6720c2a3765f85ed (a)): the library is
    /// `<home>/Ez2/Vault` under this aibd's own HOME; no environment variable, no vault-dir
    /// line and not the seat home decide it; the root is a real folder, never a link; the
    /// owner's setting (reserved) comes first.
    #[test]
    fn the_brain_library_is_the_default_under_home_and_nothing_else_decides() {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let lib = home.path().join("Ez2").join("Vault");
        let elsewhere = other.path().join("Ez2").join("Vault");
        std::fs::create_dir_all(&elsewhere).unwrap();
        // no home: unset
        assert_eq!(brain_root(env_of(vec![])), BrainRoot::Unset);
        assert_eq!(
            brain_root(env_of(vec![("HOME", "rel".to_string())])),
            BrainRoot::Unset
        );
        // the default not there: default_missing; env vars, a vault-dir line and the seat
        // home (each naming a library that is there) never stand in
        std::fs::create_dir_all(home.path().join(".ez2-aib")).unwrap();
        std::fs::write(
            home.path().join(".ez2-aib").join("vault-dir"),
            s(&elsewhere),
        )
        .unwrap();
        let env = vec![
            ("HOME", s(home.path())),
            ("AIBD_BRAIN_ROOT", s(&elsewhere)),
            ("EZ2_VAULT_DIR", s(&elsewhere)),
            ("EZ2_VAULT_ROOT", s(&elsewhere)),
            ("AIBD_SEAT_HOME", s(other.path())),
        ];
        assert_eq!(
            brain_root(env_of(env.clone())),
            BrainRoot::Unusable("default_missing"),
            "reason: another_place_read"
        );
        let data = tempfile::tempdir().unwrap();
        let l = listing(data.path(), env_of(env.clone()));
        assert_eq!(
            (library_word(&l), library_why(&l)),
            ("unset", Some("default_missing"))
        );
        // the default there: that one
        std::fs::create_dir_all(&lib).unwrap();
        assert_eq!(
            brain_root(env_of(env.clone())),
            BrainRoot::At("default", lib.clone()),
            "reason: default_not_read"
        );
        assert_eq!(
            brain_root(env_of(vec![("USERPROFILE", s(home.path()))])),
            BrainRoot::At("default", lib.clone())
        );
        // the owner's setting first; it is checked the same way
        assert_eq!(
            brain_root_from(Some(Ok(elsewhere.clone())), env_of(env.clone())),
            BrainRoot::At("owner_set", elsewhere.clone())
        );
        assert_eq!(
            brain_root_from(Some(Ok(PathBuf::from("rel"))), env_of(env.clone())),
            BrainRoot::Unusable("root_not_absolute")
        );
        assert_eq!(
            brain_root_from(Some(Ok(other.path().join("none"))), env_of(env.clone())),
            BrainRoot::Unusable("root_missing")
        );
        // a row that does not check out is why, never the default (afb95 #13 M2)
        assert_eq!(
            brain_root_from(Some(Err("owner_set_unverified")), env_of(env.clone())),
            BrainRoot::Unusable("owner_set_unverified")
        );
        // a link as the root (to a real library) and a file: refused
        std::fs::remove_dir_all(&lib).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&elsewhere, &lib).unwrap();
            assert_eq!(
                brain_root(env_of(env.clone())),
                BrainRoot::Unusable("root_is_link"),
                "reason: root_link_followed"
            );
            std::fs::remove_file(&lib).unwrap();
        }
        std::fs::write(&lib, "x").unwrap();
        assert_eq!(
            brain_root(env_of(env)),
            BrainRoot::Unusable("root_not_folder"),
            "reason: file_root_taken"
        );
    }

    #[test]
    fn the_library_lists_active_routed_folders_and_never_shows_a_key() {
        let root = tempfile::tempdir().unwrap();
        let idx = root.path().join(".ez2").join("index");
        std::fs::create_dir_all(&idx).unwrap();
        std::fs::write(
            idx.join("folder-id-index.json"),
            br#"{"items": [
                {"routeKey": "proj.core", "title": "Core", "kind": "group", "status": "active", "folderPath": "f/core"},
                {"routeKey": "proj.sub", "title": "Sub", "kind": "sub", "status": "active", "folderPath": "f/sub"},
                {"routeKey": "proj.old", "title": "Old", "kind": "group", "status": "archived", "folderPath": "f/old"},
                {"routeKey": "", "title": "Plain", "kind": "sub", "status": "active", "folderPath": "f/plain"},
                {"routeKey": "proj.core", "title": "Core again", "kind": "route", "status": "active", "folderPath": "f/core2"},
                {"routeKey": "proj.out", "title": "Out", "kind": "sub", "status": "active", "folderPath": "../out"},
                {"routeKey": "proj.abs", "title": "Abs", "kind": "sub", "status": "active", "folderPath": "/etc"},
                {"routeKey": "proj.none", "title": "None", "kind": "sub", "status": "active"}
            ]}"#,
        )
        .unwrap();
        let keys: Vec<String> = index_candidates(root.path())
            .unwrap()
            .into_iter()
            .map(|c| c.route_key)
            .collect();
        assert_eq!(keys, vec!["proj.core", "proj.sub"], "reason: index_filter");
        // afb95 B2: a folder outside the library (../, absolute, none) is not listed
        assert!(
            !keys
                .iter()
                .any(|k| k == "proj.out" || k == "proj.abs" || k == "proj.none"),
            "reason: outside_listed"
        );
        let data = tempfile::tempdir().unwrap();
        let rs = root.path().to_string_lossy().into_owned();
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("Ez2")).unwrap();
        std::fs::rename(root.path(), home.path().join("Ez2").join("Vault")).unwrap();
        let hs = home.path().to_string_lossy().into_owned();
        let l = listing(data.path(), env_of(vec![("HOME", hs.clone())]));
        let b = listing_body(&l);
        assert_eq!(b["root"], "library");
        assert_eq!(b["demo"], false);
        assert_eq!(b["candidates"].as_array().unwrap().len(), 2);
        assert!(!b.to_string().contains("proj.core"));
        assert!(!b.to_string().contains(&rs), "reason: root_path_shown");
        // the fixed file still wins
        std::fs::write(
            data.path().join("brain-candidates.json"),
            br#"[{"route_key": "proj.fixed", "title": "Fixed"}]"#,
        )
        .unwrap();
        assert_eq!(
            listing_body(&listing(data.path(), env_of(vec![("HOME", hs)])))["root"],
            "file"
        );
        // none set / a bad one: no demo, says which
        let empty = tempfile::tempdir().unwrap();
        let u = listing_body(&listing(empty.path(), env_of(vec![])));
        assert_eq!(
            (u["root"].clone(), u["demo"].clone()),
            (json!("unset"), json!(false)),
            "reason: unset_is_demo"
        );
        let noidx = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(noidx.path().join("Ez2")).unwrap();
        std::fs::write(noidx.path().join("Ez2").join("Vault"), "x").unwrap();
        let nh = || vec![("HOME", noidx.path().to_string_lossy().into_owned())];
        let bad = listing_body(&listing(empty.path(), env_of(nh())));
        assert_eq!(
            (bad["root"].clone(), bad["why"].clone()),
            (json!("unusable"), json!("root_not_folder"))
        );
        // a library folder with no index says so (r41 #9), not empty
        std::fs::remove_file(noidx.path().join("Ez2").join("Vault")).unwrap();
        std::fs::create_dir_all(noidx.path().join("Ez2").join("Vault")).unwrap();
        assert_eq!(
            listing(empty.path(), env_of(nh())),
            Listing::IndexUnreadable
        );
    }

    /// persona.add / brain.add are not in owner_ok's WIRED, so the add is refused before any
    /// fingerprint window, with 403 owner_check_unavailable, never a 202 ticket (08de5
    /// FINDING-three-page-sends-08de5-1129). `fingerprinted_add` has no branch that takes a
    /// ticket back and creates anything: whoever wires these two names must add that branch
    /// (and the page's fingerAct) in the same change, and change this test with it.
    #[tokio::test]
    async fn persona_and_brain_adds_are_refused_until_their_ticket_branch_is_written() {
        for kind in ["persona.add", "brain.add"] {
            assert!(!crate::owner_ok::WIRED.contains(&kind), "{kind} is wired");
            let r = fingerprinted_add(kind, json!({"name": "n"}), "page".into()).await;
            assert_eq!(r.status(), StatusCode::FORBIDDEN, "{kind}");
            let b = axum::body::to_bytes(r.into_body(), 64 * 1024)
                .await
                .unwrap();
            let v: Value = serde_json::from_slice(&b).unwrap();
            assert_eq!(v["reason"], crate::owner_ok::UNAVAILABLE, "{kind}: {v}");
            assert!(v.get("ticket").is_none(), "{kind}: {v}");
        }
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;

    fn cand(route: &str, title: &str) -> Candidate {
        Candidate {
            route_key: route.into(),
            title: title.into(),
            notes: None,
        }
    }

    /// r41 #9: each persona's 1.x brain is the route key most of its cards name (the newest
    /// card's on a tie); a link or a non-json file is not read.
    #[test]
    fn a_personas_1x_brain_is_what_most_of_its_cards_name() {
        let d = tempfile::tempdir().expect("dir");
        let w = |f: &str, v: Value| std::fs::write(d.path().join(f), v.to_string()).expect("w");
        w(
            "a.json",
            json!({"persona_card": "p1", "brain_route_key": "proj.a", "created_wall_ms": 1}),
        );
        w(
            "b.json",
            json!({"persona_card": "p1", "brain_route_key": "proj.a", "created_wall_ms": 2}),
        );
        w(
            "c.json",
            json!({"persona_card": "p1", "brain_route_key": "core.x", "created_wall_ms": 9}),
        );
        w(
            "d.json",
            json!({"persona_card": "p2", "brain_route_key": "core.x", "created_wall_ms": 1}),
        );
        w(
            "e.json",
            json!({"persona_card": "p2", "brain_route_key": "core.y", "created_wall_ms": 5}),
        );
        w(
            "f.txt",
            json!({"persona_card": "p3", "brain_route_key": "core.z"}),
        );
        let old = route_keys_1x(d.path());
        assert_eq!(
            old.get("p1").map(String::as_str),
            Some("proj.a"),
            "reason: not_most"
        );
        assert_eq!(
            old.get("p2").map(String::as_str),
            Some("core.y"),
            "reason: tie_not_newest"
        );
        assert!(!old.contains_key("p3"), "reason: non_json_read");
        assert!(route_keys_1x(&d.path().join("none")).is_empty());
    }

    /// r41 #9 (9ad07 12-16): the library's brains are listed beside the registry's; a persona
    /// with no usual brain takes its 1.x one only when the library has it, never another.
    #[test]
    fn a_1x_brain_the_library_lacks_preselects_nothing() {
        let l = Listing::Library(vec![cand("proj.a", "A"), cand("core.handoff", "")]);
        let r = with_library(Registry::default(), &l);
        assert_eq!(r.brains.len(), 2);
        assert_eq!(r.brains[0].uid, library_uid("proj.a"));
        assert_eq!(r.brains[1].name, "core.handoff");
        let mut usual: BTreeMap<String, Usual> = BTreeMap::new();
        usual.insert(
            "p0".into(),
            Usual {
                brain: library_uid("core.handoff"),
                seats: 3,
            },
        );
        let old: BTreeMap<String, String> =
            [("p0", "proj.a"), ("p1", "proj.a"), ("p2", "core.site_ops")]
                .iter()
                .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                .collect();
        with_1x(&mut usual, &r, &old);
        assert_eq!(
            usual["p0"].brain,
            library_uid("core.handoff"),
            "reason: 2x_usual_replaced"
        );
        assert_eq!(
            usual["p1"].brain,
            library_uid("proj.a"),
            "reason: 1x_not_preselected"
        );
        assert!(
            !usual.contains_key("p2"),
            "reason: missing_route_preselected_another"
        );
    }

    #[test]
    fn the_list_says_why_it_is_short() {
        assert_eq!(library_word(&Listing::Library(vec![])), "ok");
        assert_eq!(library_word(&Listing::File(vec![])), "ok");
        assert_eq!(library_word(&Listing::Unset("default_missing")), "unset");
        assert_eq!(
            library_why(&Listing::Unset("default_missing")),
            Some("default_missing")
        );
        assert_eq!(library_word(&Listing::Unusable("root_is_link")), "unusable");
        assert_eq!(library_why(&Listing::Library(vec![])), None);
        assert_eq!(library_word(&Listing::IndexUnreadable), "index_unreadable");
        assert_ne!(library_uid("proj.a"), library_uid("proj.b"));
        assert_eq!(library_uid("proj.a").len(), 12);
    }

    /// afb95 B3: two route keys whose library uids clash (8 hex of a sha256) are both left
    /// out of the list and neither opens; a key the registry has is not a clash.
    #[test]
    fn two_library_brains_sharing_a_uid_are_both_left_out() {
        let (a, b) = ("proj.c100089", "proj.c111982");
        assert_eq!(library_uid(a), library_uid(b), "the test's pair clashes");
        let cand = |k: &str| Candidate {
            route_key: k.to_string(),
            title: k.to_string(),
            notes: None,
        };
        let l = Listing::Library(vec![cand(a), cand(b), cand("proj.ok")]);
        let r = with_library(Registry::default(), &l);
        let keys: Vec<_> = r
            .brains
            .iter()
            .filter_map(|e| e.route_key.clone())
            .collect();
        assert_eq!(keys, vec!["proj.ok".to_string()], "reason: clash_listed");
        assert_eq!(
            collided(&Registry::default(), &l)
                .into_iter()
                .collect::<Vec<_>>(),
            vec![library_uid(a)]
        );
        assert_eq!(
            collided(
                &Registry::default(),
                &Listing::Library(vec![cand(a), cand("proj.ok")])
            )
            .len(),
            0,
            "reason: no_clash_flagged"
        );
    }

    /// A library brain's uid opens it: brain_route finds its route key; one no brain has is
    /// refused.
    #[test]
    fn a_library_brains_uid_finds_its_route_key() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("brain-candidates.json"),
            json!([{"route_key": "proj.a", "title": "A"}]).to_string(),
        )
        .expect("w");
        assert_eq!(
            brain_route(d.path(), &library_uid("proj.a")).as_deref(),
            Ok("proj.a")
        );
        assert_eq!(brain_route(d.path(), "brk_00000000"), Err("brain_unknown"));
        assert!(brain_uids_for_route(d.path(), "proj.a")
            .expect("uids")
            .contains(&library_uid("proj.a")));
    }
}
