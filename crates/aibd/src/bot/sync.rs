//! Text sync through a private GitHub repository (shared bot core plan §10, batch 3): each bot
//! seat's second-brain notes go up to a branch of their own, and what the bot writes there
//! comes back into the seat's brain, added and never written over.
//!
//! - Settings: `<data>/bot-sync.json` ([`SETTINGS_FILE`], unknown fields refused): the
//!   repository (`owner/name`) and optionally a token file. Nothing about any account,
//!   repository or token is written in this file's code.
//! - Token: the settings' token file, else the keychain item of that repository, else the Duet
//!   mailbox's (one token with both repositories ticked, Andy 12-20 decision 1). It goes to
//!   curl on its standard input only ([`crate::pr_api::Curl`]).
//! - Private only: before anything is written the repository is read and must say
//!   `"private": true`; otherwise nothing is sent ([`NOT_PRIVATE`]).
//! - Up: the seat's `.md` files (no hidden file or folder, no link, at most [`FILE_MAX`] each)
//!   go to `brain/<path>` on branch `bot/<seat>`; after the first time only what changed.
//!   A file deleted here is deleted there.
//! - Down: what the bot added or changed on the branch comes back. A file under `from-bot/`
//!   lands in the seat's brain under [`NOTES_DIR`]; a change the bot made to one of the
//!   seat's own files lands beside it as a new file ([`EDITED_MARK`]). Nothing is ever written
//!   over, and a path that leaves the brain folder is refused.
//!
//! It works through GitHub's REST API (blobs, trees, commits, refs), so it runs the same on
//! macOS, Windows and Linux and needs no git program (plan §10 said system git; changed
//! 12-20 19:12 because the token reaches git only on macOS today).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest as _;

use crate::pr_api::{Request, Token, Wire, API};

/// `<data>/bot-sync.json`: the private repository.
pub const SETTINGS_FILE: &str = "bot-sync.json";
/// `<data>/bot-sync-state.json`: what was sent and read.
pub const STATE_FILE: &str = "bot-sync-state.json";
/// Branches are `bot/<seat id>`.
pub const BRANCH_PREFIX: &str = "bot/";
/// The seat's own notes, mirrored.
pub const MIRROR: &str = "brain/";
/// Where the bot puts new notes.
pub const FROM_BOT: &str = "from-bot/";
/// The folder in the seat's brain that the bot's new notes land in.
pub const NOTES_DIR: &str = "Bot 筆記";
/// What a file the bot changed is saved beside the original as.
pub const EDITED_MARK: &str = "（bot 改過）";
/// The largest file sent or taken.
pub const FILE_MAX: u64 = 1024 * 1024;
/// At most this many files per seat (a brain bigger than this is not mirrored past it).
pub const FILES_MAX: usize = 5000;
const DEPTH_MAX: usize = 8;

/// A stop: the repository is not private.
pub const NOT_PRIVATE: &str = "repo_not_private";
/// A stop: the repository has no commit yet (a branch needs one to start from).
pub const EMPTY_REPO: &str = "repo_empty";

/// What `bot-sync.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// `owner/name` of the private repository.
    pub repo: String,
    /// A file holding the token only (Windows, Linux, or by choice).
    #[serde(default)]
    pub token_file: Option<PathBuf>,
}

impl Settings {
    /// The plugin page's 私人同步 repo (`sync_repo`), when it names one.
    pub fn from_page(repo: Option<&str>) -> Option<Settings> {
        let repo = repo?.trim();
        crate::gh_view::repo_ok(repo).then(|| Settings {
            repo: repo.to_owned(),
            token_file: None,
        })
    }

    /// None when the file is not there; an error when it does not read or names no repository.
    pub fn load(data_dir: &Path) -> Result<Option<Settings>, String> {
        let b = match std::fs::read(data_dir.join(SETTINGS_FILE)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{SETTINGS_FILE}: {e}")),
        };
        let s: Settings =
            serde_json::from_slice(&b).map_err(|e| format!("{SETTINGS_FILE}: {e}"))?;
        if !crate::gh_view::repo_ok(&s.repo) {
            return Err(format!("{SETTINGS_FILE}: repo"));
        }
        Ok(Some(s))
    }
}

/// One file's marks: the content's SHA-256 here (empty for a file only the bot has) and the
/// blob's id there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    #[serde(default)]
    pub local: String,
    #[serde(default)]
    pub remote: String,
    /// Its size and change time here when it was last read (a file unchanged since is not
    /// read again).
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: i64,
}

/// One seat's branch as last seen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatSync {
    /// The branch's last commit.
    #[serde(default)]
    pub head: String,
    /// Repository path → marks.
    #[serde(default)]
    pub files: BTreeMap<String, Mark>,
    /// When the last sync finished (unix seconds), the page's 上次同步.
    #[serde(default)]
    pub at: i64,
}

/// What the sync has done, kept between passes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// The repository this state is for; another one starts afresh.
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub seats: BTreeMap<String, SeatSync>,
}

impl State {
    pub fn load(data_dir: &Path) -> Result<State, String> {
        match std::fs::read(data_dir.join(STATE_FILE)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{STATE_FILE}: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(format!("{STATE_FILE}: {e}")),
        }
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let f = data_dir.join(STATE_FILE);
        let tmp = data_dir.join(format!("{STATE_FILE}.tmp"));
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &f).map_err(|e| e.to_string())
    }

    /// The state for `repo`: this one when it is for the same repository, else a new one.
    pub fn for_repo(&mut self, repo: &str) {
        let key = repo.to_ascii_lowercase();
        if self.repo != key {
            *self = State {
                repo: key,
                ..State::default()
            };
        }
    }
}

/// What one seat's sync did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Done {
    pub sent: usize,
    pub taken: usize,
}

fn sha256_hex(b: &[u8]) -> String {
    let d = sha2::Sha256::digest(b);
    d.iter().map(|x| format!("{x:02x}")).collect()
}

/// A path piece that may be written: not empty, not `.`/`..`, not hidden, no separator or
/// control character.
fn piece_ok(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('.')
        && !p
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// A repository path that may become a file under the brain folder: pieces that are all
/// [`piece_ok`], at most [`DEPTH_MAX`] deep, ending in `.md`.
pub fn rel_ok(rel: &str) -> bool {
    let pieces: Vec<&str> = rel.split('/').collect();
    pieces.len() <= DEPTH_MAX + 1
        && pieces.iter().all(|p| piece_ok(p))
        && rel.to_ascii_lowercase().ends_with(".md")
}

/// One local file as listed: where it is, its size and when it was last changed (seconds), so
/// a file that did not change is not read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
}

/// The seat's `.md` files, by `/`-joined path under `folder`: no hidden file or folder, no
/// link, none bigger than [`FILE_MAX`], at most [`FILES_MAX`]. Only listed, not read.
pub fn local_list(folder: &Path) -> BTreeMap<String, Seen> {
    let mut out = BTreeMap::new();
    let mut todo = vec![(folder.to_path_buf(), String::new(), 0usize)];
    while let Some((dir, prefix, depth)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut items: Vec<_> = rd.flatten().collect();
        items.sort_by_key(std::fs::DirEntry::file_name);
        for e in items {
            let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !piece_ok(&name) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            let rel = format!("{prefix}{name}");
            if meta.is_dir() {
                if depth < DEPTH_MAX {
                    todo.push((e.path(), format!("{rel}/"), depth + 1));
                }
            } else if meta.is_file()
                && meta.len() <= FILE_MAX
                && rel_ok(&rel)
                && out.len() < FILES_MAX
            {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                out.insert(
                    rel,
                    Seen {
                        path: e.path(),
                        size: meta.len(),
                        mtime,
                    },
                );
            }
        }
    }
    out
}

/// Write `bytes` at `rel` under `folder` without writing over anything: the same content
/// already there is nothing to do; other content there takes a new name (`name 2.md`, …).
/// None when the path is refused or nothing could be written.
pub fn keep_new(folder: &Path, rel: &str, bytes: &[u8]) -> Option<PathBuf> {
    if !rel_ok(rel) {
        return None;
    }
    let target = rel.split('/').fold(folder.to_path_buf(), |p, x| p.join(x));
    let stem = rel
        .strip_suffix(".md")
        .or_else(|| rel.strip_suffix(".MD"))?;
    for n in 1..=50u32 {
        let candidate = if n == 1 {
            target.clone()
        } else {
            let name = format!("{stem} {n}.md");
            name.split('/').fold(folder.to_path_buf(), |p, x| p.join(x))
        };
        match std::fs::symlink_metadata(&candidate) {
            Ok(m) if m.is_file() => {
                if std::fs::read(&candidate).is_ok_and(|b| b == bytes) {
                    return Some(candidate);
                }
            }
            Ok(_) => {}
            Err(_) => {
                std::fs::create_dir_all(candidate.parent()?).ok()?;
                std::fs::write(&candidate, bytes).ok()?;
                return Some(candidate);
            }
        }
    }
    None
}

/// Where a file the bot wrote at repository path `path` lands in the seat's brain, by its
/// `/`-joined path; none for a path outside [`MIRROR`] and [`FROM_BOT`] or not allowed.
pub fn landing(path: &str) -> Option<String> {
    let rel = if let Some(r) = path.strip_prefix(FROM_BOT) {
        format!("{NOTES_DIR}/{r}")
    } else {
        let r = path.strip_prefix(MIRROR)?;
        let stem = r.strip_suffix(".md")?;
        format!("{stem}{EDITED_MARK}.md")
    };
    rel_ok(&rel).then_some(rel)
}

fn get(url: String) -> Request {
    Request {
        method: "GET",
        url,
        body: None,
    }
}

fn with_body(method: &'static str, url: String, body: Value) -> Request {
    Request {
        method,
        url,
        body: Some(body.to_string()),
    }
}

/// The branch of a seat.
pub fn branch_of(seat: &str) -> String {
    format!("{BRANCH_PREFIX}{seat}")
}

/// One request out; the answer when its status is `ok`.
fn call(wire: &dyn Wire, token: &Token, req: &Request, ok: u16) -> Result<Value, &'static str> {
    let (status, body) = wire.send(req, token).map_err(|_| crate::pr_api::OTHER)?;
    match status {
        s if s == ok => serde_json::from_slice(&body).map_err(|_| crate::pr_api::OTHER),
        401 => Err(crate::pr_api::REFUSED),
        403 | 404 => Err(crate::pr_api::NO_ACCESS),
        _ => Err(crate::pr_api::OTHER),
    }
}

/// The repository must say it is private; its default branch.
pub fn private_check(wire: &dyn Wire, token: &Token, slug: &str) -> Result<String, &'static str> {
    let v = call(wire, token, &get(format!("{API}/repos/{slug}")), 200)?;
    if v["private"].as_bool() != Some(true) {
        return Err(NOT_PRIVATE);
    }
    Ok(v["default_branch"].as_str().unwrap_or("main").to_owned())
}

/// The branch's commit; made from the default branch's when it is not there yet.
fn head_of(
    wire: &dyn Wire,
    token: &Token,
    slug: &str,
    branch: &str,
    default: &str,
) -> Result<String, &'static str> {
    let (status, body) = wire
        .send(
            &get(format!("{API}/repos/{slug}/git/ref/heads/{branch}")),
            token,
        )
        .map_err(|_| crate::pr_api::OTHER)?;
    if status == 200 {
        let v: Value = serde_json::from_slice(&body).map_err(|_| crate::pr_api::OTHER)?;
        return v["object"]["sha"]
            .as_str()
            .map(str::to_owned)
            .ok_or(crate::pr_api::OTHER);
    }
    match status {
        404 => {}
        // GitHub answers 409 for a repository with no commit yet
        409 => return Err(EMPTY_REPO),
        _ => return Err(crate::pr_api::OTHER),
    }
    let (status, body) = wire
        .send(
            &get(format!("{API}/repos/{slug}/git/ref/heads/{default}")),
            token,
        )
        .map_err(|_| crate::pr_api::OTHER)?;
    if status != 200 {
        // 409 (and 404) on a repository with no commit yet
        return Err(EMPTY_REPO);
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| crate::pr_api::OTHER)?;
    let base = v["object"]["sha"].as_str().ok_or(crate::pr_api::OTHER)?;
    call(
        wire,
        token,
        &with_body(
            "POST",
            format!("{API}/repos/{slug}/git/refs"),
            json!({"ref": format!("refs/heads/{branch}"), "sha": base}),
        ),
        201,
    )?;
    Ok(base.to_owned())
}

/// The blobs on the branch: path → blob id (only [`MIRROR`] and [`FROM_BOT`] paths).
fn remote_files(
    wire: &dyn Wire,
    token: &Token,
    slug: &str,
    head: &str,
) -> Result<BTreeMap<String, String>, &'static str> {
    let v = call(
        wire,
        token,
        &get(format!("{API}/repos/{slug}/git/trees/{head}?recursive=1")),
        200,
    )?;
    let mut out = BTreeMap::new();
    for e in v["tree"].as_array().into_iter().flatten() {
        let (Some(path), Some(sha)) = (e["path"].as_str(), e["sha"].as_str()) else {
            continue;
        };
        if e["type"] == "blob" && (path.starts_with(MIRROR) || path.starts_with(FROM_BOT)) {
            out.insert(path.to_owned(), sha.to_owned());
        }
    }
    Ok(out)
}

fn blob(wire: &dyn Wire, token: &Token, slug: &str, sha: &str) -> Result<Vec<u8>, &'static str> {
    let v = call(
        wire,
        token,
        &get(format!("{API}/repos/{slug}/git/blobs/{sha}")),
        200,
    )?;
    if v["size"].as_u64().is_some_and(|n| n > FILE_MAX) {
        return Err("too_big");
    }
    let text: String = v["content"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| crate::pr_api::OTHER)
}

/// The repository a pass works on: the wire, the token read for the pass, `owner/name` and
/// its default branch (a new seat's branch starts there).
pub struct Repo<'a> {
    pub wire: &'a dyn Wire,
    pub token: &'a Token,
    pub slug: &'a str,
    pub default: &'a str,
}

/// One seat: take what the bot wrote (only when `take`: the seat was opened with 「可寫回」),
/// then send what changed here. `folder` is the seat's brain folder.
pub fn sync_seat(
    repo: &Repo<'_>,
    seat: &str,
    folder: &Path,
    take: bool,
    state: &mut SeatSync,
    now: i64,
) -> Result<Done, &'static str> {
    let Repo {
        wire,
        token,
        slug,
        default,
    } = *repo;
    let branch = branch_of(seat);
    let head = head_of(wire, token, slug, &branch, default)?;
    let remote = remote_files(wire, token, slug, &head)?;
    let mut done = Done::default();
    // down: what the bot added or changed, never written over; only for a seat opened with
    // 「可寫回」 (`take`), else left there for when it is
    for (path, sha) in remote.iter().filter(|_| take) {
        let known = state.files.get(path).map(|m| m.remote.as_str());
        if known == Some(sha.as_str()) {
            continue;
        }
        let Some(rel) = landing(path) else {
            continue;
        };
        let bytes = blob(wire, token, slug, sha)?;
        if keep_new(folder, &rel, &bytes).is_some() {
            done.taken += 1;
        }
        let m = state.files.entry(path.clone()).or_default();
        m.remote = sha.clone();
    }
    // a file the bot deleted there is forgotten (it is sent again if it is still here)
    state
        .files
        .retain(|path, _| remote.contains_key(path) || path.starts_with(MIRROR));
    // up: what changed here since it was last sent
    let local = local_list(folder);
    let mut entries = Vec::new();
    let mut sent: Vec<(String, Mark)> = Vec::new();
    for (rel, seen) in &local {
        let path = format!("{MIRROR}{rel}");
        let mark = state.files.get(&path).cloned().unwrap_or_default();
        let there = remote.get(&path) == Some(&mark.remote);
        if there && mark.size == seen.size && mark.mtime == seen.mtime && !mark.local.is_empty() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&seen.path) else {
            continue;
        };
        let hash = sha256_hex(&bytes);
        if there && mark.local == hash {
            // touched, not changed: only the marks
            let m = state.files.entry(path).or_default();
            m.size = seen.size;
            m.mtime = seen.mtime;
            continue;
        }
        let v = call(
            wire,
            token,
            &with_body(
                "POST",
                format!("{API}/repos/{slug}/git/blobs"),
                json!({"content": base64::engine::general_purpose::STANDARD.encode(&bytes), "encoding": "base64"}),
            ),
            201,
        )?;
        let sha = v["sha"].as_str().ok_or(crate::pr_api::OTHER)?.to_owned();
        entries.push(json!({"path": path, "mode": "100644", "type": "blob", "sha": sha}));
        sent.push((
            path,
            Mark {
                local: hash,
                remote: sha,
                size: seen.size,
                mtime: seen.mtime,
            },
        ));
    }
    let gone: Vec<String> = state
        .files
        .iter()
        .filter(|(p, m)| {
            !m.local.is_empty()
                && p.strip_prefix(MIRROR)
                    .is_some_and(|rel| !local.contains_key(rel))
                && remote.contains_key(*p)
        })
        .map(|(p, _)| p.clone())
        .collect();
    for p in &gone {
        entries.push(json!({"path": p, "mode": "100644", "type": "blob", "sha": Value::Null}));
    }
    if !entries.is_empty() {
        let commit = call(
            wire,
            token,
            &get(format!("{API}/repos/{slug}/git/commits/{head}")),
            200,
        )?;
        let base_tree = commit["tree"]["sha"].as_str().ok_or(crate::pr_api::OTHER)?;
        let tree = call(
            wire,
            token,
            &with_body(
                "POST",
                format!("{API}/repos/{slug}/git/trees"),
                json!({"base_tree": base_tree, "tree": entries}),
            ),
            201,
        )?;
        let tree_sha = tree["sha"].as_str().ok_or(crate::pr_api::OTHER)?;
        let made = call(
            wire,
            token,
            &with_body(
                "POST",
                format!("{API}/repos/{slug}/git/commits"),
                json!({"message": format!("aibd: {seat} 第二大腦同步"), "tree": tree_sha, "parents": [head]}),
            ),
            201,
        )?;
        let new_head = made["sha"].as_str().ok_or(crate::pr_api::OTHER)?.to_owned();
        // no force: a branch the bot moved meanwhile refuses, and the next pass reads it first
        call(
            wire,
            token,
            &with_body(
                "PATCH",
                format!("{API}/repos/{slug}/git/refs/heads/{branch}"),
                json!({"sha": new_head, "force": false}),
            ),
            200,
        )?;
        for (path, mark) in sent {
            state.files.insert(path, mark);
            done.sent += 1;
        }
        for p in gone {
            state.files.remove(&p);
            done.sent += 1;
        }
        state.head = new_head;
    } else {
        state.head = head;
    }
    state.at = now;
    Ok(done)
}

/// The token for the sync: the settings' token file, else the keychain item of its repository,
/// else the Duet mailbox's (one token with both repositories ticked).
pub fn token_for(
    s: &Settings,
    secrets: &dyn crate::pr_api::Secrets,
    data_dir: &Path,
) -> Option<Token> {
    if let Some(f) = &s.token_file {
        return crate::duet_mailbox::token_from_file(f);
    }
    if let Some((service, account)) = crate::pr_api::item_of(&s.repo) {
        if let Some(t) = secrets.get(&service, &account) {
            return Some(t);
        }
    }
    let mailbox = crate::duet_mailbox::Settings::load(data_dir).ok()??;
    crate::duet_mailbox::token_of(&mailbox, secrets)
}

/// One pass over the bot seats (`seats`: seat id, its brain folder, and whether it may write
/// back): the repository is
/// checked to be private, then each seat synced. Nothing at all without settings.
pub fn pass(
    data_dir: &Path,
    seats: &[(String, PathBuf, bool)],
    page_repo: Option<&str>,
    secrets: &dyn crate::pr_api::Secrets,
    wire: &dyn Wire,
    now: i64,
) -> Result<Done, &'static str> {
    let file = Settings::load(data_dir).map_err(|_| "sync_settings")?;
    // the settings file first; else the plugin page's 私人同步 repo
    let Some(s) = file.or_else(|| Settings::from_page(page_repo)) else {
        return Ok(Done::default());
    };
    // batch 6: an asked-for html (「下載成 html」) is looked for even with no brain bound
    let arts = super::artifacts::any_wanted(data_dir, now);
    if seats.is_empty() && !arts {
        return Ok(Done::default());
    }
    let token = token_for(&s, secrets, data_dir).ok_or(crate::pr_api::NO_TOKEN)?;
    let default = private_check(wire, &token, &s.repo)?;
    if arts {
        let root = super::artifacts::root();
        let got = super::artifacts::pull(wire, &token, &s.repo, data_dir, root.as_deref(), now);
        if got > 0 {
            tracing::info!(got, "bot sync: outputs down");
        }
    }
    let mut state = State::load(data_dir).map_err(|_| "sync_state")?;
    state.for_repo(&s.repo);
    let mut all = Done::default();
    let mut stop = None;
    for (seat, folder, take) in seats {
        let one = state.seats.entry(seat.clone()).or_default();
        let repo = Repo {
            wire,
            token: &token,
            slug: &s.repo,
            default: &default,
        };
        match sync_seat(&repo, seat, folder, *take, one, now) {
            Ok(d) => {
                all.sent += d.sent;
                all.taken += d.taken;
            }
            Err(e) => stop = Some(e),
        }
    }
    state.save(data_dir).map_err(|_| "sync_state")?;
    stop.map_or(Ok(all), Err)
}

/// The last sync of each seat (unix seconds), the page's 上次同步.
pub fn synced_at(data_dir: &Path) -> BTreeMap<String, i64> {
    State::load(data_dir)
        .map(|s| s.seats.into_iter().map(|(k, v)| (k, v.at)).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// GitHub's git data played in memory: one repository, its branches and blobs.
    #[derive(Default)]
    struct Hub {
        private: bool,
        empty: bool,
        refs: Mutex<BTreeMap<String, String>>,
        /// commit → (tree id, files path → blob id)
        commits: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
        trees: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
        blobs: Mutex<BTreeMap<String, Vec<u8>>>,
        n: Mutex<u64>,
        log: Mutex<Vec<String>>,
    }

    impl Hub {
        fn id(&self) -> String {
            let mut n = self.n.lock().unwrap();
            *n += 1;
            format!("{:040x}", *n)
        }
        fn new(private: bool) -> Hub {
            let h = Hub {
                private,
                ..Hub::default()
            };
            let c = h.id();
            h.commits.lock().unwrap().insert(c.clone(), BTreeMap::new());
            h.refs.lock().unwrap().insert("main".into(), c);
            h
        }
        /// The bot writes a file on a branch.
        fn bot_writes(&self, branch: &str, path: &str, text: &str) {
            let b = self.id();
            self.blobs
                .lock()
                .unwrap()
                .insert(b.clone(), text.as_bytes().to_vec());
            let head = self.refs.lock().unwrap()[branch].clone();
            let mut files = self.commits.lock().unwrap()[&head].clone();
            files.insert(path.into(), b);
            let c = self.id();
            self.commits.lock().unwrap().insert(c.clone(), files);
            self.refs.lock().unwrap().insert(branch.into(), c);
        }
        fn files_on(&self, branch: &str) -> BTreeMap<String, Vec<u8>> {
            let head = self.refs.lock().unwrap()[branch].clone();
            let blobs = self.blobs.lock().unwrap();
            self.commits.lock().unwrap()[&head]
                .iter()
                .map(|(p, b)| (p.clone(), blobs[b].clone()))
                .collect()
        }
    }

    fn ok(status: u16, v: Value) -> Result<(u16, Vec<u8>), &'static str> {
        Ok((status, v.to_string().into_bytes()))
    }

    impl Wire for Hub {
        fn send(&self, req: &Request, _t: &Token) -> Result<(u16, Vec<u8>), &'static str> {
            self.log
                .lock()
                .unwrap()
                .push(format!("{} {}", req.method, req.url));
            let path = req.url.strip_prefix(&format!("{API}/repos/o/r")).unwrap();
            let body: Value = req
                .body
                .as_deref()
                .map(|b| serde_json::from_str(b).unwrap())
                .unwrap_or(Value::Null);
            match (req.method, path) {
                ("GET", "") => ok(
                    200,
                    json!({"private": self.private, "default_branch": "main"}),
                ),
                ("GET", p) if p.starts_with("/git/ref/heads/") => {
                    if self.empty {
                        return ok(409, json!({}));
                    }
                    let b = &p["/git/ref/heads/".len()..];
                    match self.refs.lock().unwrap().get(b) {
                        Some(c) => ok(200, json!({"object": {"sha": c}})),
                        None => ok(404, json!({})),
                    }
                }
                ("POST", "/git/refs") => {
                    let r = body["ref"]
                        .as_str()
                        .unwrap()
                        .trim_start_matches("refs/heads/");
                    self.refs
                        .lock()
                        .unwrap()
                        .insert(r.into(), body["sha"].as_str().unwrap().into());
                    ok(201, json!({}))
                }
                ("GET", p) if p.starts_with("/git/trees/") => {
                    let c = p["/git/trees/".len()..].trim_end_matches("?recursive=1");
                    let files = self.commits.lock().unwrap()[c].clone();
                    let tree: Vec<Value> = files
                        .iter()
                        .map(|(p, s)| json!({"path": p, "sha": s, "type": "blob"}))
                        .collect();
                    ok(200, json!({"tree": tree}))
                }
                ("GET", p) if p.starts_with("/git/blobs/") => {
                    let b = self.blobs.lock().unwrap()[&p["/git/blobs/".len()..]].clone();
                    ok(
                        200,
                        json!({"size": b.len(), "content": base64::engine::general_purpose::STANDARD.encode(&b)}),
                    )
                }
                ("POST", "/git/blobs") => {
                    let b = base64::engine::general_purpose::STANDARD
                        .decode(body["content"].as_str().unwrap())
                        .unwrap();
                    let id = self.id();
                    self.blobs.lock().unwrap().insert(id.clone(), b);
                    ok(201, json!({"sha": id}))
                }
                ("GET", p) if p.starts_with("/git/commits/") => {
                    let c = &p["/git/commits/".len()..];
                    let t = self.id();
                    let files = self.commits.lock().unwrap()[c].clone();
                    self.trees.lock().unwrap().insert(t.clone(), files);
                    ok(200, json!({"tree": {"sha": t}}))
                }
                ("POST", "/git/trees") => {
                    let mut files =
                        self.trees.lock().unwrap()[body["base_tree"].as_str().unwrap()].clone();
                    for e in body["tree"].as_array().unwrap() {
                        let p = e["path"].as_str().unwrap().to_owned();
                        match e["sha"].as_str() {
                            Some(s) => files.insert(p, s.into()),
                            None => files.remove(&p),
                        };
                    }
                    let t = self.id();
                    self.trees.lock().unwrap().insert(t.clone(), files);
                    ok(201, json!({"sha": t}))
                }
                ("POST", "/git/commits") => {
                    let files = self.trees.lock().unwrap()[body["tree"].as_str().unwrap()].clone();
                    let c = self.id();
                    self.commits.lock().unwrap().insert(c.clone(), files);
                    ok(201, json!({"sha": c}))
                }
                ("PATCH", p) if p.starts_with("/git/refs/heads/") => {
                    assert_eq!(body["force"], false, "reason: forced_push");
                    let b = &p["/git/refs/heads/".len()..];
                    self.refs
                        .lock()
                        .unwrap()
                        .insert(b.into(), body["sha"].as_str().unwrap().into());
                    ok(200, json!({}))
                }
                other => panic!("unplayed {other:?}"),
            }
        }
    }

    fn tok() -> Token {
        Token::new(b"tok".to_vec()).unwrap()
    }

    fn repo<'a>(hub: &'a Hub, t: &'a Token) -> Repo<'a> {
        Repo {
            wire: hub,
            token: t,
            slug: "o/r",
            default: "main",
        }
    }

    fn brain() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("專案")).unwrap();
        std::fs::write(d.path().join("專案/計畫.md"), "第一版").unwrap();
        std::fs::write(d.path().join("筆記.md"), "嗨").unwrap();
        std::fs::write(d.path().join("圖.png"), "png").unwrap();
        std::fs::write(d.path().join(".hidden.md"), "x").unwrap();
        std::fs::create_dir_all(d.path().join(".obsidian")).unwrap();
        std::fs::write(d.path().join(".obsidian/a.md"), "x").unwrap();
        d
    }

    #[test]
    fn only_md_files_that_are_not_hidden_go_up() {
        let d = brain();
        let f = local_list(d.path());
        assert_eq!(
            f.keys().cloned().collect::<Vec<_>>(),
            vec!["專案/計畫.md".to_owned(), "筆記.md".to_owned()]
        );
    }

    #[test]
    fn the_first_sync_sends_all_then_only_what_changed() {
        let hub = Hub::new(true);
        let d = brain();
        let mut st = SeatSync::default();
        let t = tok();
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 1).unwrap();
        assert_eq!(done, Done { sent: 2, taken: 0 });
        let up = hub.files_on("bot/seat_b1");
        assert_eq!(up["brain/筆記.md"], "嗨".as_bytes());
        assert_eq!(up.len(), 2);
        // nothing changed: nothing sent
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 2).unwrap();
        assert_eq!(done, Done::default(), "reason: resent_unchanged");
        // one changed, one deleted
        std::fs::write(d.path().join("筆記.md"), "嗨嗨").unwrap();
        std::fs::remove_file(d.path().join("專案/計畫.md")).unwrap();
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 3).unwrap();
        assert_eq!(done.sent, 2);
        let up = hub.files_on("bot/seat_b1");
        assert_eq!(up.len(), 1);
        assert_eq!(up["brain/筆記.md"], "嗨嗨".as_bytes());
        assert!(
            hub.files_on("main").is_empty(),
            "reason: default_branch_touched"
        );
    }

    #[test]
    fn what_the_bot_writes_comes_back_and_never_writes_over() {
        let hub = Hub::new(true);
        let d = brain();
        let mut st = SeatSync::default();
        let t = tok();
        sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 1).unwrap();
        hub.bot_writes("bot/seat_b1", "from-bot/會議重點.md", "三件事");
        hub.bot_writes("bot/seat_b1", "brain/筆記.md", "bot 改了");
        hub.bot_writes("bot/seat_b1", "from-bot/../../逃出去.md", "x");
        hub.bot_writes("bot/seat_b1", "from-bot/.藏.md", "x");
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 2).unwrap();
        assert_eq!(done.taken, 2);
        assert_eq!(
            std::fs::read_to_string(d.path().join("Bot 筆記/會議重點.md")).unwrap(),
            "三件事"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("筆記.md")).unwrap(),
            "嗨",
            "reason: original_written_over"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("筆記（bot 改過）.md")).unwrap(),
            "bot 改了"
        );
        assert!(!d.path().parent().unwrap().join("逃出去.md").exists());
        // taken once only
        let again = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 3).unwrap();
        assert_eq!(again.taken, 0, "reason: taken_twice");
    }

    #[test]
    fn a_seat_without_write_back_takes_nothing_back() {
        let hub = Hub::new(true);
        let d = brain();
        let mut st = SeatSync::default();
        let t = tok();
        sync_seat(&repo(&hub, &t), "seat_b1", d.path(), false, &mut st, 1).unwrap();
        hub.bot_writes("bot/seat_b1", "from-bot/新.md", "x");
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), false, &mut st, 2).unwrap();
        assert_eq!(done.taken, 0);
        assert!(
            !d.path().join("Bot 筆記").exists(),
            "reason: read_only_seat_written"
        );
        // once it may write back, the note comes
        let done = sync_seat(&repo(&hub, &t), "seat_b1", d.path(), true, &mut st, 3).unwrap();
        assert_eq!(done.taken, 1);
    }

    #[test]
    fn a_public_repository_gets_nothing() {
        let hub = Hub::new(false);
        let t = tok();
        assert_eq!(private_check(&hub, &t, "o/r"), Err(NOT_PRIVATE));
        let hub = Hub::new(true);
        assert_eq!(private_check(&hub, &t, "o/r").as_deref(), Ok("main"));
    }

    #[test]
    fn an_empty_repository_says_so() {
        let hub = Hub {
            empty: true,
            ..Hub::new(true)
        };
        let d = brain();
        let mut st = SeatSync::default();
        assert_eq!(
            sync_seat(&repo(&hub, &tok()), "seat_b1", d.path(), true, &mut st, 1),
            Err(EMPTY_REPO)
        );
    }

    #[test]
    fn keep_new_never_writes_over() {
        let d = tempfile::tempdir().unwrap();
        let a = keep_new(d.path(), "x.md", b"1").unwrap();
        assert_eq!(keep_new(d.path(), "x.md", b"1").unwrap(), a);
        let b = keep_new(d.path(), "x.md", b"2").unwrap();
        assert_eq!(b, d.path().join("x 2.md"));
        assert_eq!(std::fs::read(&a).unwrap(), b"1");
        assert!(keep_new(d.path(), "../y.md", b"1").is_none());
        assert!(keep_new(d.path(), "y.txt", b"1").is_none());
        assert_eq!(
            landing("brain/a/b.md").as_deref(),
            Some("a/b（bot 改過）.md")
        );
        assert_eq!(landing("from-bot/c.md").as_deref(), Some("Bot 筆記/c.md"));
        assert_eq!(landing("other/c.md"), None);
    }

    #[test]
    fn the_settings_name_a_repository_and_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(d.path()), Ok(None));
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"repo":"o/r"}"#).unwrap();
        assert_eq!(Settings::load(d.path()).unwrap().unwrap().repo, "o/r");
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"repo":"o/r","x":1}"#).unwrap();
        assert!(Settings::load(d.path()).is_err());
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"repo":"no slash"}"#).unwrap();
        assert!(Settings::load(d.path()).is_err());
        assert_eq!(Settings::from_page(Some(" o/r ")).unwrap().repo, "o/r");
        assert!(Settings::from_page(Some("")).is_none() && Settings::from_page(None).is_none());
    }
}
