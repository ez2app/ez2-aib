//! AI Dev Flow 乙段 6.3 合版後清理 (做法 r2; aeb5c r1 M1 L1 L2 N1, r2 L3 N1; afb95 r1 L1 L2 N1,
//! r2 N1-N3): what a seat leaves in its copy while it works a small item, listed once the item is
//! merged in, accepted and 24 hours passed without a 不對, and cleaned when the person confirms.
//!
//! - **Where git runs** (§0, R34): never in a seat's copy. Its branches (`.git/refs/heads/**`,
//!   `.git/packed-refs`), what its index tracks (`.git/index`, versions 2 to 4) and its upstreams
//!   (`.git/config` `branch.*.merge`) are read as plain files, no link followed, each within a
//!   size bound; anything not read as written is 沒辦法核 and nothing is listed or deleted (R25).
//!   git runs only in the author's repository, through `seat_worktree::git` after `repo_safe`
//!   every time ([`GitAuthor`]).
//! - **What is listed** (§1): the copy is listed when a ticket is claimed and when it is handed
//!   in (files no index names, the copy's branches; the build folders of 3.4.4 as one entry
//!   each); what the done has and the claim had not is what this work left. A tracked file is
//!   never listed (aeb5c L2): it is the work. The AI may name more in `extra_left` (only its own
//!   copy, only branches it made after the claim, `why` at most [`WHY_MAX`] characters); what it
//!   names that AIB did not see is listed as AI 說的 and never deleted.
//! - **When** (§2): merged (the head 合回 left, aeb5c N1), accepted, and [`WATCH_MS`] after the
//!   accept on the wall clock (AIB closed counts) with no 不對 since. The registered timer
//!   `dev_flow.clean_due` wakes at the earliest of those and of the trash's seven days, and runs
//!   only while one is waiting (R2, R13); at start it works the due ones out again from the file.
//! - **The confirm** (§2): the person's, through 3.4's `dev_flow_cleanup_confirm` with the list's
//!   id (a seat is 403). Each entry is checked again then: still there, not a link, still not
//!   tracked, no program in the folder and no work open for the seat. A build folder is deleted
//!   with 3.4.4's way (no link followed); a file is moved into AIB's own trash under a name aibd
//!   makes (`<unix>-flow-<item>-<end of the list id>-<n>`, afb95 L2), from the copy's open folder down, never by path
//!   (afb95 L1), never replacing anything (a link then an unlink of the old name: the new name
//!   is refused when there, afb95 r2 N1), never across disks (R25). A branch only waits.
//! - **Seven days** (§3): the trash's own `purge_some` with only the names aibd made; a branch is
//!   checked again in full (the author's repository safe again; the head the same as when
//!   confirmed, afb95 r2 N2; an ancestor of the 主線 head; no copy on it, no work open on it, no
//!   upstream to it) and its loose ref file is unlinked; a branch also in `packed-refs` is never
//!   deleted here (aeb5c r2 L3): it is listed for the person.
//! - **Where the moves are** (aeb5c N2): 做法 §4 put them in aib-sys; they are the `at` module
//!   here, as 3.4's are in `dev_flow_clean`, because aib-sys has no nix and would have to
//!   make the same calls by hand.
//! - **Windows**: the same, by handle ([`aib_sys::winhold`]): each folder on the way held, a
//!   reparse point refused on it, the file renamed or deleted by the handle that was looked at.
//!   Not run on a person's Windows machine yet: the answers there say [`NOT_YET_WINDOWS`] (R19).

use crate::dev_flow::{body_sha, gate, not_finished, opened, plugin_on, read_failed, Refused};
use crate::dev_flow_api::{bad, check_idem, id_ok, key_of, parse, Said};
use crate::dev_flow_clean::NOT_YET_WINDOWS;
use aib_core::flowrec::event::{AFTERCLEAN_CHANGED, AFTERCLEAN_DUE};
use aib_store::flow::{
    AfterConfirm, AfterMarkRow, BranchTrashRow, CleanListRow, CleanupRow, FileTrashRow, FlowDb,
    TrashEndRow, WorktreeListRow, MARK_CONFIRMED, MARK_LISTED, MARK_MERGED,
};
use aib_store::{NewEvent, Store};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// An after-merge list's id in 3.4's `cleanup_lists` (3.4's own lists are `dfl_`).
pub const LIST_PREFIX: &str = "dfal_";
/// Ids of the marks, the listings, the trash rows and their ends.
pub const MARK_PREFIX: &str = "dfam_";
pub const LISTING_PREFIX: &str = "dfaw_";
pub const FILE_PREFIX: &str = "dfaf_";
pub const BRANCH_PREFIX: &str = "dfab_";
pub const END_PREFIX: &str = "dfae_";
pub const LOG_PREFIX: &str = "dfax_";
/// After the accept, this long on the wall clock with no 不對 (§2).
pub const WATCH_MS: i64 = 24 * 3600 * 1000;
/// A file in the trash, a branch waiting: this long (the trash's own seven days).
pub const TRASH_MS: i64 = 7 * 86_400 * 1000;
/// The most paths one listing takes; more is 太多，沒辦法核 (§1).
pub const PATHS_MAX: usize = 50_000;
/// The longest `why` of an `extra_left`, in characters (afb95 r1 N1).
pub const WHY_MAX: usize = 300;
/// The most entries of `extra_left`.
pub const EXTRA_MAX: usize = 200;
/// The most `.git/index` read (afb95 r2 N3).
pub const INDEX_MAX: u64 = 64 << 20;
/// The most `.git/config` read.
pub const CONFIG_MAX: u64 = 1 << 20;
/// The most loose branch refs read.
pub const REFS_MAX: usize = 10_000;
/// Folders deeper than this in a copy are not walked (the listing is 沒辦法核).
pub const DEPTH_MAX: usize = 64;
/// A file larger than this is moved without its SHA-256 (`file_trash.sha256` empty).
pub const HASH_MAX: u64 = 64 << 20;
/// The most names tried for one move or restore before giving up.
pub const NAME_TRIES: u32 = 100;

/// The kinds of an entry: a file (or a link, as itself), a build folder of 3.4.4, a branch.
pub const KIND_FILE: &str = "file";
pub const KIND_LINK: &str = "link";
pub const KIND_BUILD: &str = "build";
pub const KIND_BRANCH: &str = "branch";
/// A list's only entry when its seat's copy or listings could not be read (沒辦法核, R25): its
/// `why` says which; nothing of that copy is cleaned.
pub const KIND_CANNOT: &str = "cannot";
/// What AIB says of an entry: seen by AIB and named by the AI, seen by AIB only (AI 沒報), named
/// by the AI only (AI 說的: listed, never deleted).
pub const SEEN: &str = "checked";
pub const AI_MISSED: &str = "ai_missed";
pub const AI_SAID: &str = "ai_said";

/// The results a cleanup log line and an end say.
pub const TRASHED: &str = "trashed";
pub const BRANCH_WAITS: &str = "branch_waits";
pub const RESTORED: &str = "restored";
pub const PURGED: &str = "purged";
pub const BRANCH_DELETED: &str = "branch_deleted";
pub const BRANCH_RESTORED: &str = "branch_restored";
pub const KEPT: &str = "kept";
pub const LEFT: &str = "left";

/// Why an entry is not cleaned (each a code the page words, R22).
pub const WHY_TRACKED: &str = "tracked";
pub const WHY_GONE: &str = "gone";
pub const WHY_LINK_ABOVE: &str = "link_above";
pub const WHY_BUSY: &str = "busy";
pub const WHY_WORK_OPEN: &str = "work_open";
pub const WHY_OTHER_DISK: &str = "other_disk";
pub const WHY_MOVE_FAILED: &str = "move_failed";
pub const WHY_TRASH_NOT_REAL: &str = "trash_not_real";
pub const WHY_CANNOT_CHECK: &str = "cannot_check";
pub const WHY_REPO_UNSAFE: &str = "repo_unsafe";
pub const WHY_NOT_ANCESTOR: &str = "not_on_mainline";
pub const WHY_COPY_ON_IT: &str = "copy_on_it";
pub const WHY_AUTHOR_ON_IT: &str = "author_on_it";
pub const WHY_UPSTREAM: &str = "upstream_of_another";
pub const WHY_HEAD_MOVED: &str = "head_moved";
pub const WHY_PACKED: &str = "packed_refs_delete_by_hand";
pub const WHY_AI_SAID: &str = "ai_said_only";

/// What could not be read of a copy (沒辦法核, R25): nothing is listed or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cannot {
    /// More than [`PATHS_MAX`] paths, or deeper than [`DEPTH_MAX`].
    TooMany,
    /// `.git/index` not a plain file within [`INDEX_MAX`], or not read as versions 2 to 4.
    Index,
    /// A branch ref or `packed-refs` not read as written.
    Refs,
    /// `.git/config` not read, or it includes another file (aeb5c r2 N1).
    Config,
    /// The copy, or its `.git`, is not a real folder; or a name is not text.
    Folder,
}

impl Cannot {
    pub fn code(self) -> &'static str {
        match self {
            Cannot::TooMany => "too_many",
            Cannot::Index => "index_unreadable",
            Cannot::Refs => "refs_unreadable",
            Cannot::Config => "config_unreadable",
            Cannot::Folder => "folder_unreadable",
        }
    }
}

/// One path of a copy as listed: `/`-separated under the copy, its size, its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
    pub kind: String,
}

/// What the AI says it left (`extra_left` of a done, AI 說的): a path in its own copy or a
/// branch it made, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extra {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    pub why: String,
}

/// One listing of a seat's copy (kept as `worktree_lists.list_json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub files: Vec<Entry>,
    pub branches: BTreeMap<String, String>,
    #[serde(default)]
    pub extra: Vec<Extra>,
}

/// One entry of an after-merge list (kept as `cleanup_lists.entries`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub kind: String,
    pub name: String,
    pub bytes: u64,
    /// A branch's head as read when listed.
    #[serde(default)]
    pub sha: Option<String>,
    /// [`SEEN`], [`AI_MISSED`] or [`AI_SAID`].
    pub mark: String,
    /// Whether the confirm may clean it.
    pub can: bool,
    /// Why not, a code.
    #[serde(default)]
    pub why: Option<String>,
    /// What the AI said of it (AI 說的, shown as text only).
    #[serde(default)]
    pub said: Option<String>,
}

// ---- a seat's copy, read as plain files (§0) ----

/// A branch name aibd reads: `refs/heads/` stripped, letters, digits and `-_./`, no `..`.
pub fn branch_ok(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 200
        && !b.contains("..")
        && !b.starts_with('/')
        && !b.ends_with('/')
        && !b.contains("//")
        && b.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c))
}

/// 40 hex.
pub fn sha_ok(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The copy's `.git` is a real folder (not a link, not a `gitdir:` file).
fn dot_git(tree: &Path) -> Result<PathBuf, Cannot> {
    let dot = tree.join(".git");
    let md = std::fs::symlink_metadata(&dot).map_err(|_| Cannot::Folder)?;
    if md.file_type().is_dir() {
        Ok(dot)
    } else {
        Err(Cannot::Folder)
    }
}

/// A plain file under `.git` within `max` bytes, as bytes; `Ok(None)` when it is not there.
fn read_dot(dot: &Path, rel: &str, max: u64, why: Cannot) -> Result<Option<Vec<u8>>, Cannot> {
    use std::io::Read;
    let p = dot.join(rel);
    if std::fs::symlink_metadata(&p).is_err() {
        return Ok(None);
    }
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(why);
        }
    }
    let mut q = dot.to_path_buf();
    for part in rel.split('/') {
        q.push(part);
        let md = std::fs::symlink_metadata(&q).map_err(|_| why)?;
        if md.file_type().is_symlink() {
            return Err(why);
        }
    }
    let f = crate::model_list::open_plain(&p).map_err(|_| why)?;
    let md = f.metadata().map_err(|_| why)?;
    if !crate::model_list::plain(&md) || md.len() > max {
        return Err(why);
    }
    let mut out = Vec::new();
    f.take(max.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|_| why)?;
    if !u64::try_from(out.len()).is_ok_and(|n| n <= max) {
        return Err(why);
    }
    Ok(Some(out))
}

fn be32(b: &[u8], at: usize) -> Result<u32, Cannot> {
    let end = at.checked_add(4).ok_or(Cannot::Index)?;
    let s = b.get(at..end).ok_or(Cannot::Index)?;
    Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be16(b: &[u8], at: usize) -> Result<u16, Cannot> {
    let end = at.checked_add(2).ok_or(Cannot::Index)?;
    let s = b.get(at..end).ok_or(Cannot::Index)?;
    Ok(u16::from_be_bytes([s[0], s[1]]))
}

/// Index version 4's prefix length (git's `decode_varint`); none past the end or too long.
fn varint(b: &[u8], at: usize) -> Result<(usize, usize), Cannot> {
    let mut i = at;
    let mut c = *b.get(i).ok_or(Cannot::Index)?;
    i += 1;
    let mut val = usize::from(c & 127);
    while c & 128 != 0 {
        if i - at >= 9 {
            return Err(Cannot::Index);
        }
        val = val.checked_add(1).ok_or(Cannot::Index)?;
        c = *b.get(i).ok_or(Cannot::Index)?;
        i += 1;
        val = val
            .checked_mul(128)
            .and_then(|v| v.checked_add(usize::from(c & 127)))
            .ok_or(Cannot::Index)?;
    }
    Ok((val, i - at))
}

/// The paths `.git/index` names (afb95 r2 N3): versions 2 to 4 of the SHA-1 format only; any
/// length that points past the end, a split or sparse index (`link`, `sdir`), a name that is
/// not text: [`Cannot::Index`], never a panic, never a guess.
pub fn index_paths(b: &[u8]) -> Result<BTreeSet<String>, Cannot> {
    const OID: usize = 20;
    if b.get(0..4) != Some(b"DIRC".as_slice()) {
        return Err(Cannot::Index);
    }
    let ver = be32(b, 4)?;
    if !(2..=4).contains(&ver) {
        return Err(Cannot::Index);
    }
    let n = usize::try_from(be32(b, 8)?).map_err(|_| Cannot::Index)?;
    let tail = b.len().checked_sub(OID).ok_or(Cannot::Index)?;
    // an entry takes 62 bytes at least: a count past that is a lie
    if n > tail / 62 {
        return Err(Cannot::Index);
    }
    let (mut at, mut prev, mut out) = (12usize, Vec::<u8>::new(), BTreeSet::new());
    for _ in 0..n {
        let start = at;
        let flags = be16(b, start.checked_add(40 + OID).ok_or(Cannot::Index)?)?;
        let mut name_at = start + 40 + OID + 2;
        if flags & 0x4000 != 0 {
            if ver < 3 {
                return Err(Cannot::Index);
            }
            name_at += 2;
        }
        let rest = b.get(name_at..tail).ok_or(Cannot::Index)?;
        let name = if ver == 4 {
            let (strip, used) = varint(b, name_at)?;
            let from = name_at.checked_add(used).ok_or(Cannot::Index)?;
            let rest = b.get(from..tail).ok_or(Cannot::Index)?;
            let end = rest.iter().position(|c| *c == 0).ok_or(Cannot::Index)?;
            let keep = prev.len().checked_sub(strip).ok_or(Cannot::Index)?;
            let mut name = prev[..keep].to_vec();
            name.extend_from_slice(&rest[..end]);
            at = from + end + 1;
            name
        } else {
            let end = rest.iter().position(|c| *c == 0).ok_or(Cannot::Index)?;
            let len = name_at + end - start;
            at = start.checked_add((len + 8) & !7).ok_or(Cannot::Index)?;
            if at > tail {
                return Err(Cannot::Index);
            }
            rest[..end].to_vec()
        };
        let text = String::from_utf8(name.clone()).map_err(|_| Cannot::Index)?;
        if text.is_empty() {
            return Err(Cannot::Index);
        }
        out.insert(text);
        prev = name;
    }
    // the extensions: a split index or a sparse one names paths this does not read
    while at < tail {
        let sig = b.get(at..at + 4).ok_or(Cannot::Index)?;
        if sig == b"link" || sig == b"sdir" {
            return Err(Cannot::Index);
        }
        let size = usize::try_from(be32(b, at + 4)?).map_err(|_| Cannot::Index)?;
        at = at
            .checked_add(8)
            .and_then(|a| a.checked_add(size))
            .ok_or(Cannot::Index)?;
        if at > tail {
            return Err(Cannot::Index);
        }
    }
    Ok(out)
}

/// The paths the copy's index tracks now. No index (a copy with nothing added): none.
pub fn tracked(tree: &Path) -> Result<BTreeSet<String>, Cannot> {
    let dot = dot_git(tree)?;
    // a SHA-256 repository writes 32-byte names this does not read
    if let Some(cfg) = read_dot(&dot, "config", CONFIG_MAX, Cannot::Config)? {
        let text = String::from_utf8(cfg).map_err(|_| Cannot::Config)?;
        // aeb5c N3: a config that includes another may say it there
        upstreams(&text)?;
        if config_says(&text, "extensions", "objectformat").is_some_and(|v| v != "sha1") {
            return Err(Cannot::Index);
        }
    }
    match read_dot(&dot, "index", INDEX_MAX, Cannot::Index)? {
        Some(b) => index_paths(&b),
        None => Ok(BTreeSet::new()),
    }
}

/// The value of `section.key` in a git settings text (the last one), lower-cased names.
fn config_says(text: &str, section: &str, key: &str) -> Option<String> {
    let mut sect = String::new();
    let mut found = None;
    for raw in text.lines() {
        let l = raw.trim();
        if let Some(h) = l.strip_prefix('[') {
            let head = h.split(']').next().unwrap_or(h).trim();
            sect = head.to_ascii_lowercase();
            continue;
        }
        if sect != section {
            continue;
        }
        let (k, v) = l.split_once('=').unwrap_or((l, ""));
        if k.trim().eq_ignore_ascii_case(key) {
            found = Some(v.trim().trim_matches('"').to_ascii_lowercase());
        }
    }
    found
}

/// The branches some `branch.*.merge` of a settings text names (`refs/heads/<b>` as `b`). An
/// `[include]` or `[includeIf …]` (aeb5c r2 N1), a value continued on the next line, or a
/// section header with more after it: [`Cannot::Config`] (the upstream may be elsewhere).
pub fn upstreams(text: &str) -> Result<BTreeSet<String>, Cannot> {
    let mut out = BTreeSet::new();
    let mut in_branch = false;
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if l.ends_with('\\') {
            return Err(Cannot::Config);
        }
        if let Some(h) = l.strip_prefix('[') {
            let (head, rest) = h.split_once(']').ok_or(Cannot::Config)?;
            let rest = rest.trim();
            if !(rest.is_empty() || rest.starts_with('#') || rest.starts_with(';')) {
                return Err(Cannot::Config);
            }
            let name = head.trim();
            let cut = name.find([' ', '"', '.']).unwrap_or(name.len());
            let sect = name[..cut].to_ascii_lowercase();
            if sect == "include" || sect == "includeif" {
                return Err(Cannot::Config);
            }
            in_branch = sect == "branch";
            continue;
        }
        if !in_branch {
            continue;
        }
        let (k, v) = l.split_once('=').unwrap_or((l, ""));
        if k.trim().eq_ignore_ascii_case("merge") {
            let v = v.trim().trim_matches('"');
            if let Some(b) = v.strip_prefix("refs/heads/") {
                out.insert(b.to_owned());
            }
        }
    }
    Ok(out)
}

/// The upstreams the copy's own settings name.
pub fn copy_upstreams(tree: &Path) -> Result<BTreeSet<String>, Cannot> {
    let dot = dot_git(tree)?;
    match read_dot(&dot, "config", CONFIG_MAX, Cannot::Config)? {
        Some(b) => upstreams(&String::from_utf8(b).map_err(|_| Cannot::Config)?),
        None => Ok(BTreeSet::new()),
    }
}

/// `refs/heads/<b>` lines of a `packed-refs` text, as `b` and its head.
pub fn packed_heads(text: &str) -> Result<BTreeMap<String, String>, Cannot> {
    let mut out = BTreeMap::new();
    for l in text.lines() {
        if l.is_empty() || l.starts_with('#') || l.starts_with('^') {
            continue;
        }
        let (sha, name) = l.split_once(' ').ok_or(Cannot::Refs)?;
        let Some(b) = name.trim().strip_prefix("refs/heads/") else {
            continue;
        };
        if !sha_ok(sha) || !branch_ok(b) {
            return Err(Cannot::Refs);
        }
        out.insert(b.to_owned(), sha.to_owned());
    }
    Ok(out)
}

fn packed_of(dot: &Path) -> Result<BTreeMap<String, String>, Cannot> {
    let max = crate::seat_worktree::PACKED_REFS_MAX;
    match read_dot(dot, "packed-refs", max, Cannot::Refs)? {
        Some(b) => packed_heads(&String::from_utf8(b).map_err(|_| Cannot::Refs)?),
        None => Ok(BTreeMap::new()),
    }
}

/// The copy's branches and their heads: each loose ref under `.git/refs/heads` (a link, a
/// folder that is one, a file not one head: [`Cannot::Refs`]), then `packed-refs` for the names
/// with no loose file.
pub fn copy_branches(tree: &Path) -> Result<BTreeMap<String, String>, Cannot> {
    let dot = dot_git(tree)?;
    let mut out = BTreeMap::new();
    let heads = dot.join("refs").join("heads");
    let mut todo = vec![(heads, String::new(), 0usize)];
    while let Some((dir, rel, depth)) = todo.pop() {
        let md = match std::fs::symlink_metadata(&dir) {
            Ok(md) => md,
            Err(_) if rel.is_empty() => continue,
            Err(_) => return Err(Cannot::Refs),
        };
        if !md.file_type().is_dir() || depth > DEPTH_MAX {
            return Err(Cannot::Refs);
        }
        let rd = std::fs::read_dir(&dir).map_err(|_| Cannot::Refs)?;
        for e in rd {
            let e = e.map_err(|_| Cannot::Refs)?;
            let name = e.file_name().into_string().map_err(|_| Cannot::Refs)?;
            let r = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let ft = e.file_type().map_err(|_| Cannot::Refs)?;
            if ft.is_dir() {
                todo.push((e.path(), r, depth + 1));
                continue;
            }
            let max = crate::seat_worktree::HEAD_NOW_MAX;
            let at = format!("refs/heads/{r}");
            let b = read_dot(&dot, &at, max, Cannot::Refs)?.ok_or(Cannot::Refs)?;
            let sha = String::from_utf8(b).map_err(|_| Cannot::Refs)?;
            let sha = sha.trim();
            if !sha_ok(sha) || !branch_ok(&r) {
                return Err(Cannot::Refs);
            }
            out.insert(r, sha.to_owned());
            if out.len() > REFS_MAX {
                return Err(Cannot::Refs);
            }
        }
    }
    for (b, sha) in packed_of(&dot)? {
        out.entry(b).or_insert(sha);
    }
    Ok(out)
}

/// A folder name 3.4.4 cleans as a whole (`target`, `node_modules/.cache`): listed as one entry.
fn build_name(rel: &str) -> bool {
    crate::dev_flow_clean::NAMES.contains(&rel)
}

/// The copy's files no index names, each as itself (a link is listed as a link, never followed;
/// a folder the index names, as a submodule, is not walked), and its branches (§1). More than
/// [`PATHS_MAX`]: [`Cannot::TooMany`].
pub fn list_copy(tree: &Path) -> Result<Listing, Cannot> {
    let md = std::fs::symlink_metadata(tree).map_err(|_| Cannot::Folder)?;
    if !md.file_type().is_dir() {
        return Err(Cannot::Folder);
    }
    let known = tracked(tree)?;
    let branches = copy_branches(tree)?;
    let mut files = Vec::new();
    let mut seen = 0usize;
    let mut todo = vec![(tree.to_path_buf(), String::new(), 0usize)];
    while let Some((dir, rel, depth)) = todo.pop() {
        if depth > DEPTH_MAX {
            return Err(Cannot::TooMany);
        }
        let rd = std::fs::read_dir(&dir).map_err(|_| Cannot::Folder)?;
        for e in rd {
            let e = e.map_err(|_| Cannot::Folder)?;
            let name = e.file_name().into_string().map_err(|_| Cannot::Folder)?;
            if rel.is_empty() && name == ".git" {
                continue;
            }
            let r = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            seen += 1;
            if seen > PATHS_MAX {
                return Err(Cannot::TooMany);
            }
            let ft = e.file_type().map_err(|_| Cannot::Folder)?;
            if ft.is_symlink() {
                if !known.contains(&r) {
                    files.push(Entry {
                        path: r,
                        bytes: 0,
                        kind: KIND_LINK.to_owned(),
                    });
                }
            } else if ft.is_dir() {
                if known.contains(&r) {
                    continue;
                }
                if build_name(&r) {
                    let bytes = crate::disk_clean::size_of(&e.path());
                    files.push(Entry {
                        path: r,
                        bytes,
                        kind: KIND_BUILD.to_owned(),
                    });
                    continue;
                }
                todo.push((e.path(), r, depth + 1));
            } else if !known.contains(&r) {
                let bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
                files.push(Entry {
                    path: r,
                    bytes,
                    kind: KIND_FILE.to_owned(),
                });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Listing {
        files,
        branches,
        extra: Vec::new(),
    })
}

// ---- §1: what the AI may add, and the subtraction ----

/// The copy's own folder name (`<seat-work>/<tree id>/repo`: the tree id), its branches being
/// `seat/<tree id>-<MMDD>` ([`crate::seat_worktree::branch_name`]).
fn tree_id(tree: &Path) -> Option<String> {
    let n = tree.parent()?.file_name()?.to_str()?;
    Some(n.to_owned())
}

/// A branch this seat made: `seat/<its tree id>-<MMDD>`.
pub fn own_branch(tree: &Path, b: &str) -> bool {
    let Some(id) = tree_id(tree) else {
        return false;
    };
    let Some(rest) = b.strip_prefix(&format!("seat/{id}-")) else {
        return false;
    };
    rest.len() == 4 && rest.bytes().all(|c| c.is_ascii_digit())
}

/// A Windows path with `/` between its parts and no `\\?\` before it.
fn way_said(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).replace('\\', "/")
}

/// A path the AI names, under its copy: relative (or the copy's own absolute path before it),
/// no `.`, `..` or empty part, no `\`, not in `.git`; no part on the way a link (not followed).
/// On Windows `\` is a separator and the copy's own path may be said with `\\?\` or without;
/// a part must name itself only ([`aib_sys::winhold::name_ok`]). `None` when it is outside.
pub fn path_in(tree: &Path, p: &str) -> Option<String> {
    let (t, p) = if cfg!(windows) {
        (way_said(&tree.to_string_lossy()), way_said(p))
    } else {
        (tree.to_string_lossy().into_owned(), p.to_owned())
    };
    let rel = match p.strip_prefix(t.as_str()) {
        Some(r) => r.strip_prefix('/')?,
        None if p.starts_with('/') => return None,
        None => p.as_str(),
    };
    if rel.is_empty() || rel.contains('\\') || rel.contains('\0') {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts
        .iter()
        .any(|x| x.is_empty() || *x == "." || *x == "..")
        || parts[0].eq_ignore_ascii_case(".git")
        || (cfg!(windows) && !parts.iter().all(|x| aib_sys::winhold::name_ok(x)))
    {
        return None;
    }
    let mut q = tree.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        q.push(part);
        match std::fs::symlink_metadata(&q) {
            Ok(md) if md.file_type().is_symlink() && i + 1 < parts.len() => return None,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Some(rel.to_owned())
}

/// `why`: 1 to [`WHY_MAX`] characters, no control character.
fn why_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=WHY_MAX).contains(&n) && !s.chars().any(char::is_control)
}

/// The `extra_left` of a done, checked (§1): `Err` is 400 `extra_out_of_scope` (a path outside
/// the seat's own copy, a branch not its own or there before the claim) or `extra_left` (the
/// shape, `why`). Paths come back as they are kept: relative to the copy.
pub fn extra_check(
    tree: &Path,
    extra: &[Extra],
    claim: &Listing,
    done: &Listing,
) -> Result<Vec<Extra>, &'static str> {
    if extra.len() > EXTRA_MAX {
        return Err("extra_left");
    }
    let mut out = Vec::new();
    for x in extra {
        if !why_ok(&x.why) {
            return Err("extra_left");
        }
        match (&x.path, &x.branch) {
            (Some(p), None) => {
                let rel = path_in(tree, p).ok_or("extra_out_of_scope")?;
                out.push(Extra {
                    path: Some(rel),
                    branch: None,
                    why: x.why.clone(),
                });
            }
            (None, Some(b)) => {
                let after = done.branches.contains_key(b) && !claim.branches.contains_key(b);
                if !branch_ok(b) || !own_branch(tree, b) || !after {
                    return Err("extra_out_of_scope");
                }
                out.push(x.clone());
            }
            _ => return Err("extra_left"),
        }
    }
    Ok(out)
}

/// What this work left (§1): what the done has and the claim had not, files (no index names
/// them in either listing) and branches. Each AIB saw is [`SEEN`] when the AI named it, else
/// [`AI_MISSED`] (listed all the same); what the AI named that AIB did not see is [`AI_SAID`]
/// and never cleaned.
pub fn left_of(claim: &Listing, done: &Listing) -> Vec<Left> {
    let had: BTreeSet<&str> = claim.files.iter().map(|e| e.path.as_str()).collect();
    let said_path: BTreeMap<&str, &str> = done
        .extra
        .iter()
        .filter_map(|x| Some((x.path.as_deref()?, x.why.as_str())))
        .collect();
    let said_branch: BTreeMap<&str, &str> = done
        .extra
        .iter()
        .filter_map(|x| Some((x.branch.as_deref()?, x.why.as_str())))
        .collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for e in done.files.iter().filter(|e| !had.contains(e.path.as_str())) {
        let said = said_path.get(e.path.as_str()).map(|w| (*w).to_owned());
        seen.insert(e.path.clone());
        out.push(Left {
            kind: e.kind.clone(),
            name: e.path.clone(),
            bytes: e.bytes,
            sha: None,
            mark: (if said.is_some() { SEEN } else { AI_MISSED }).to_owned(),
            can: true,
            why: None,
            said,
        });
    }
    for (b, sha) in &done.branches {
        if claim.branches.contains_key(b) {
            continue;
        }
        let said = said_branch.get(b.as_str()).map(|w| (*w).to_owned());
        seen.insert(format!("branch:{b}"));
        out.push(Left {
            kind: KIND_BRANCH.to_owned(),
            name: b.clone(),
            bytes: 0,
            sha: Some(sha.clone()),
            mark: (if said.is_some() { SEEN } else { AI_MISSED }).to_owned(),
            can: true,
            why: None,
            said,
        });
    }
    for x in &done.extra {
        let (kind, name, key) = match (&x.path, &x.branch) {
            (Some(p), _) => (KIND_FILE, p.clone(), p.clone()),
            (None, Some(b)) => (KIND_BRANCH, b.clone(), format!("branch:{b}")),
            (None, None) => continue,
        };
        if seen.contains(&key) {
            continue;
        }
        out.push(Left {
            kind: kind.to_owned(),
            name,
            bytes: 0,
            sha: None,
            mark: AI_SAID.to_owned(),
            can: false,
            why: Some(WHY_AI_SAID.to_owned()),
            said: Some(x.why.clone()),
        });
    }
    out
}

/// The SHA-256 of a listing as kept.
fn sha_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ---- §2: when ----

/// `YYYY-MM-DDTHH:MM:SS[.mmm]Z` (what aibd writes) as Unix milliseconds; none for anything else.
pub fn ms_of(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !s.ends_with('Z') {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse::<i64>().ok() };
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hh, mm, ss) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let ms = match s.get(19..s.len() - 1)? {
        "" => 0,
        f => f.strip_prefix('.')?.get(0..3)?.parse::<i64>().ok()?,
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    // days_from_civil (H. Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + hh * 3600 + mm * 60 + ss) * 1000) + ms)
}

/// When an item's list is due (§2): merged, accepted, and [`WATCH_MS`] after the accept; never
/// before the merge. Either missing: not due.
pub fn due_at(merged_ms: Option<i64>, accepted_ms: Option<i64>) -> Option<i64> {
    let (m, a) = (merged_ms?, accepted_ms?);
    Some(m.max(a.saturating_add(WATCH_MS)))
}

/// What the timer has to do and when: the items whose list is due (with when), the trash rows
/// at their seven days.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Work {
    pub items: Vec<(String, i64)>,
    pub files: Vec<(String, i64)>,
    pub branches: Vec<(String, i64)>,
}

impl Work {
    /// The earliest of them; none: nothing waits, no timer (R13).
    pub fn first(&self) -> Option<i64> {
        let all = self.items.iter().chain(&self.files).chain(&self.branches);
        all.map(|(_, at)| *at).min()
    }
}

/// What waits, read from the file (§2): an item merged and not listed since its last merge, its
/// accept time read now (a 不對 since: not accepted, not due); every trash row with no end.
pub fn work_of(db: &FlowDb) -> aib_store::Result<Work> {
    let marks = db.after_marks()?;
    let mut merged: BTreeMap<String, (i64, bool)> = BTreeMap::new();
    for m in &marks {
        match m.kind.as_str() {
            MARK_MERGED => {
                merged.insert(m.item.clone(), (m.at_ms, false));
            }
            MARK_LISTED | MARK_CONFIRMED => {
                if let Some(e) = merged.get_mut(&m.item) {
                    e.1 = true;
                }
            }
            _ => {}
        }
    }
    let mut w = Work::default();
    for (item, (merged_ms, listed)) in merged {
        if listed {
            continue;
        }
        let accepted = db.accepted_at(&item)?.as_deref().and_then(ms_of);
        if let Some(at) = due_at(Some(merged_ms), accepted) {
            w.items.push((item, at));
        }
    }
    let (files, branches) = db.trash_waiting()?;
    w.files = files
        .into_iter()
        .map(|f| (f.id, f.at_ms.saturating_add(TRASH_MS)))
        .collect();
    w.branches = branches
        .into_iter()
        .map(|b| (b.id, b.at_ms.saturating_add(TRASH_MS)))
        .collect();
    Ok(w)
}

// ---- the author's repository (git only there, repo_safe each time) ----

/// What the author's repository says, git run there only ([`GitAuthor`]); a stand-in in tests.
pub trait Author: Send + Sync {
    /// `sha` is an ancestor of `main` (`merge-base --is-ancestor`); `Err` when either is not
    /// there or git failed (沒辦法核).
    fn is_ancestor(&self, base: &Path, sha: &str, main: &str) -> Result<bool, String>;
    /// The branches checked out in the author's worktrees (`worktree list --porcelain`).
    fn checked_out(&self, base: &Path) -> Result<BTreeSet<String>, String>;
    /// The branches the author's local branches name as upstream (`branch.*.merge`).
    fn upstreams(&self, base: &Path) -> Result<BTreeSet<String>, String>;
}

/// aibd's [`Author`]: `seat_worktree::git` (clean environment, aibd's empty hooks) in the
/// author's repository, after `repo_safe` every call.
pub struct GitAuthor {
    pub hooks: PathBuf,
}

impl Author for GitAuthor {
    fn is_ancestor(&self, base: &Path, sha: &str, main: &str) -> Result<bool, String> {
        crate::seat_worktree::repo_safe(base)?;
        if !sha_ok(sha) || !sha_ok(main) {
            return Err("not_a_head".to_owned());
        }
        let have = format!("{sha}^{{commit}}");
        crate::seat_worktree::git(base, &self.hooks, &["cat-file", "-e", &have])?;
        let args = ["merge-base", "--is-ancestor", sha, main];
        match crate::seat_worktree::git_code(base, &self.hooks, &args)? {
            (0, _) => Ok(true),
            (1, _) => Ok(false),
            (c, _) => Err(format!("merge-base said {c}")),
        }
    }

    fn checked_out(&self, base: &Path) -> Result<BTreeSet<String>, String> {
        crate::seat_worktree::repo_safe(base)?;
        let args = ["worktree", "list", "--porcelain"];
        let out = crate::seat_worktree::git(base, &self.hooks, &args)?;
        Ok(out
            .lines()
            .filter_map(|l| l.strip_prefix("branch refs/heads/"))
            .map(str::to_owned)
            .collect())
    }

    fn upstreams(&self, base: &Path) -> Result<BTreeSet<String>, String> {
        crate::seat_worktree::repo_safe(base)?;
        let args = ["config", "--get-regexp", r"^branch\..*\.merge$"];
        let (code, out) = crate::seat_worktree::git_code(base, &self.hooks, &args)?;
        match code {
            0 => Ok(out
                .lines()
                .filter_map(|l| l.split_once(' ').map(|(_, v)| v.trim()))
                .filter_map(|v| v.strip_prefix("refs/heads/"))
                .map(str::to_owned)
                .collect()),
            // none set
            1 => Ok(BTreeSet::new()),
            c => Err(format!("git config said {c}")),
        }
    }
}

/// Everything a branch is held by now (§2, aeb5c M1, afb95 補充), read once for a sweep.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InUse {
    /// The branch each seat's copy is on (`clone_head`, read as files); a copy not read: the
    /// whole read is 沒辦法核.
    pub copies_on: BTreeSet<String>,
    /// The seats with work open now.
    pub working: BTreeSet<String>,
}

/// Why `branch` of `seat`'s copy at `tree` may not be deleted now, a code; none: it may (§2).
/// The order: its head as listed still the one read now (afb95 r2 N2); the author's repository
/// safe; an ancestor of the 主線 head `main` (3.1's merge, never a local `main`: aeb5c N1); no
/// copy on it and no worktree of the author's on it (a); no work open for the seat (b); no
/// upstream to it, in the copy or the author's repository (c). Anything not read: held (R25).
#[allow(clippy::too_many_arguments)]
pub fn branch_hold(
    author: &dyn Author,
    tree: &Path,
    seat: &str,
    branch: &str,
    sha: &str,
    main: &str,
    using: &Result<InUse, String>,
) -> Option<&'static str> {
    let Ok(now) = copy_branches(tree) else {
        return Some(WHY_CANNOT_CHECK);
    };
    match now.get(branch) {
        Some(s) if s == sha => {}
        Some(_) => return Some(WHY_HEAD_MOVED),
        None => return Some(WHY_GONE),
    }
    let Some((base, _)) = crate::seat_worktree::base_of(tree) else {
        return Some(WHY_CANNOT_CHECK);
    };
    if crate::seat_worktree::repo_safe(&base).is_err() {
        return Some(WHY_REPO_UNSAFE);
    }
    match author.is_ancestor(&base, sha, main) {
        Ok(true) => {}
        Ok(false) => return Some(WHY_NOT_ANCESTOR),
        Err(_) => return Some(WHY_CANNOT_CHECK),
    }
    let Ok(using) = using else {
        return Some(WHY_CANNOT_CHECK);
    };
    if using.copies_on.contains(branch) {
        return Some(WHY_COPY_ON_IT);
    }
    match author.checked_out(&base) {
        Ok(on) if on.contains(branch) => return Some(WHY_AUTHOR_ON_IT),
        Ok(_) => {}
        Err(_) => return Some(WHY_CANNOT_CHECK),
    }
    if using.working.contains(seat) {
        return Some(WHY_WORK_OPEN);
    }
    match copy_upstreams(tree) {
        Ok(up) if up.contains(branch) => return Some(WHY_UPSTREAM),
        Ok(_) => {}
        Err(_) => return Some(WHY_CANNOT_CHECK),
    }
    match author.upstreams(&base) {
        Ok(up) if up.contains(branch) => Some(WHY_UPSTREAM),
        Ok(_) => None,
        Err(_) => Some(WHY_CANNOT_CHECK),
    }
}

/// The seats with work open now: a work span with no end, its `who` `seat:<id>`.
pub fn working(db: &FlowDb) -> Result<BTreeSet<String>, String> {
    let open = db.open_spans().map_err(|e| e.to_string())?;
    Ok(open
        .into_iter()
        .filter(|s| s.kind == "work")
        .filter_map(|s| s.who.strip_prefix("seat:").map(str::to_owned))
        .collect())
}

/// The branch every copy is on now (`clone_head`); a copy whose `.git` reads no head is not
/// read, and the whole answer is `Err` (held).
pub fn copies_on(copies: &[PathBuf]) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    for c in copies {
        if std::fs::symlink_metadata(c.join(".git")).is_err() {
            continue;
        }
        let (b, _) = crate::seat_worktree::clone_head(c).ok_or("copy head unreadable")?;
        out.insert(b);
    }
    Ok(out)
}

// ---- files: moved into the trash, put back, a branch's ref unlinked (no link followed) ----

/// Why a move, a restore or an unlink did nothing, a code.
pub type FsWhy = &'static str;

/// The trash item's name (afb95 L2): `<unix>-flow-<item>-<n>` (`item` with the end of the list's
/// id, so two lists of one second do not meet), whatever the file was called
/// (the trash's purge reads the time from its start).
pub fn trash_name(unix: u64, item: &str, n: u32) -> String {
    format!("{unix}-flow-{item}-{n}")
}

#[cfg(unix)]
mod at {
    use super::{FsWhy, NAME_TRIES, WHY_GONE, WHY_LINK_ABOVE, WHY_MOVE_FAILED, WHY_OTHER_DISK};
    use nix::errno::Errno;
    use nix::fcntl::{openat, AtFlags, OFlag};
    use nix::sys::stat::{fstat, fstatat, mkdirat, FileStat, Mode, SFlag};
    use nix::unistd::{linkat, unlinkat, UnlinkatFlags};
    use std::ffi::CString;
    use std::io::Read;
    use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
    use std::path::Path;

    fn dir_flags() -> OFlag {
        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC
    }

    fn c(s: &str) -> Result<CString, FsWhy> {
        CString::new(s).map_err(|_| WHY_MOVE_FAILED)
    }

    /// One step of a way down: a name, never empty, `.` or `..` (nothing climbs out).
    fn step_ok(p: &str) -> Result<(), FsWhy> {
        if p.is_empty() || p == "." || p == ".." {
            return Err(WHY_LINK_ABOVE);
        }
        Ok(())
    }

    /// The folder `p` itself, a link at its last step refused.
    pub fn open_root(p: &Path) -> Result<OwnedFd, FsWhy> {
        nix::fcntl::open(p, dir_flags(), Mode::empty()).map_err(|_| WHY_LINK_ABOVE)
    }

    /// From `root` down `parts`, one folder at a time, never through a link (afb95 L1).
    pub fn walk(root: &OwnedFd, parts: &[&str]) -> Result<OwnedFd, FsWhy> {
        let mut here = root.try_clone().map_err(|_| WHY_MOVE_FAILED)?;
        for p in parts {
            step_ok(p)?;
            here = match openat(here.as_fd(), c(p)?.as_c_str(), dir_flags(), Mode::empty()) {
                Ok(fd) => fd,
                Err(Errno::ENOENT) => return Err(WHY_GONE),
                Err(_) => return Err(WHY_LINK_ABOVE),
            };
        }
        Ok(here)
    }

    fn stat_in(dir: BorrowedFd<'_>, name: &str) -> Result<FileStat, Errno> {
        let n = CString::new(name).map_err(|_| Errno::EINVAL)?;
        fstatat(dir, n.as_c_str(), AtFlags::AT_SYMLINK_NOFOLLOW)
    }

    /// `name` in `from` becomes `to_name` in `to`, never replacing what is there (a link to the
    /// same file refused when the name is taken, then the old name unlinked once it is still
    /// the same file; afb95 r2 N1). Across disks: refused, never copied (R25).
    pub fn move_no_replace(
        from: BorrowedFd<'_>,
        name: &str,
        to: BorrowedFd<'_>,
        to_name: &str,
    ) -> Result<(), Errno> {
        let before = stat_in(from, name)?;
        let (src, dst) = (
            CString::new(name).map_err(|_| Errno::EINVAL)?,
            CString::new(to_name).map_err(|_| Errno::EINVAL)?,
        );
        linkat(from, src.as_c_str(), to, dst.as_c_str(), AtFlags::empty())?;
        let still = stat_in(from, name);
        let same = still.is_ok_and(|s| s.st_dev == before.st_dev && s.st_ino == before.st_ino);
        if !same {
            // the old name changed between: the link made is taken back, nothing moved
            let _ = unlinkat(to, dst.as_c_str(), UnlinkatFlags::NoRemoveDir);
            return Err(Errno::EAGAIN);
        }
        match unlinkat(from, src.as_c_str(), UnlinkatFlags::NoRemoveDir) {
            // gone meanwhile: the link made is the only one left, and it is the move
            Ok(()) | Err(Errno::ENOENT) => Ok(()),
            Err(e) => {
                // afb95 N2: the old name stays, so the link made is taken back
                let _ = unlinkat(to, dst.as_c_str(), UnlinkatFlags::NoRemoveDir);
                Err(e)
            }
        }
    }

    /// Two open folders on one device (a link across disks cannot be made: refused first).
    pub fn same_dev(a: &OwnedFd, b: &OwnedFd) -> bool {
        match (fstat(a), fstat(b)) {
            (Ok(x), Ok(y)) => x.st_dev == y.st_dev,
            _ => false,
        }
    }

    /// Move `rel` of the copy into the trash item `item` (made here, empty) as `moved`, with
    /// `record` beside it as `item.json`. The bytes moved and the hex SHA-256 when the file is
    /// at most `hash_max`.
    pub fn to_trash(
        copy: &Path,
        rel: &str,
        trash: &Path,
        item: &str,
        record: &str,
        hash_max: u64,
    ) -> Result<(u64, String), FsWhy> {
        let root = open_root(copy)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        step_ok(last)?;
        let parent = walk(&root, up)?;
        let st = stat_in(parent.as_fd(), last).map_err(|_| WHY_GONE)?;
        let size = u64::try_from(st.st_size).unwrap_or(0);
        let sha = hash_in(parent.as_fd(), last, size, hash_max);
        let tfd = open_root(trash)?;
        let n = c(item)?;
        mkdirat(tfd.as_fd(), n.as_c_str(), Mode::from_bits_truncate(0o700))
            .map_err(|_| WHY_MOVE_FAILED)?;
        let ifd = openat(tfd.as_fd(), n.as_c_str(), dir_flags(), Mode::empty())
            .map_err(|_| WHY_MOVE_FAILED)?;
        let drop_item = || {
            let _ = unlinkat(tfd.as_fd(), n.as_c_str(), UnlinkatFlags::RemoveDir);
        };
        if !same_dev(&ifd, &parent) {
            drop_item();
            return Err(WHY_OTHER_DISK);
        }
        match move_no_replace(parent.as_fd(), last, ifd.as_fd(), "moved") {
            Ok(()) => {}
            Err(Errno::EXDEV) => {
                drop_item();
                return Err(WHY_OTHER_DISK);
            }
            Err(Errno::ENOENT) => {
                drop_item();
                return Err(WHY_GONE);
            }
            Err(_) => {
                drop_item();
                return Err(WHY_MOVE_FAILED);
            }
        }
        // the record is aibd's own, in aibd's own trash folder
        let _ = std::fs::write(trash.join(item).join("item.json"), format!("{record}\n"));
        Ok((size, sha))
    }

    /// The hex SHA-256 of a plain file `name` in `dir` of `size` bytes, when at most `max`;
    /// empty otherwise (a link, too large, not read).
    fn hash_in(dir: BorrowedFd<'_>, name: &str, size: u64, max: u64) -> String {
        use sha2::{Digest, Sha256};
        if size > max {
            return String::new();
        }
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
        let Ok(n) = CString::new(name) else {
            return String::new();
        };
        let Ok(fd) = openat(dir, n.as_c_str(), flags, Mode::empty()) else {
            return String::new();
        };
        let mut f = std::fs::File::from(fd);
        let mut h = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut read = 0u64;
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(k) => {
                    read += k as u64;
                    if read > max {
                        return String::new();
                    }
                    h.update(&buf[..k]);
                }
                Err(_) => return String::new(),
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Put the trash item `item`'s file back at `rel` of the copy (afb95 L1): down from the
    /// copy's open folder, never through a link; the way not there or a link: at the copy's top
    /// as `<name>.restored-<n>`; the name taken: beside it with the same suffix. Never replaces.
    /// Where it went, relative to the copy.
    pub fn restore(copy: &Path, rel: &str, trash: &Path, item: &str) -> Result<String, FsWhy> {
        let root = open_root(copy)?;
        let tfd = open_root(trash)?;
        let ifd = openat(tfd.as_fd(), c(item)?.as_c_str(), dir_flags(), Mode::empty())
            .map_err(|_| WHY_GONE)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        step_ok(last)?;
        let (dir, prefix) = match walk(&root, up) {
            Ok(fd) => (fd, up.join("/")),
            Err(_) => (
                root.try_clone().map_err(|_| WHY_MOVE_FAILED)?,
                String::new(),
            ),
        };
        let at_top = prefix.is_empty() && !up.is_empty();
        let base = if last.len() > 200 { "flow" } else { last };
        let mut tries = Vec::new();
        if !at_top {
            tries.push((*last).to_owned());
        }
        tries.extend((1..=NAME_TRIES).map(|n| format!("{base}.restored-{n}")));
        for name in tries {
            match move_no_replace(ifd.as_fd(), "moved", dir.as_fd(), &name) {
                Ok(()) => {
                    let _ = std::fs::remove_file(trash.join(item).join("item.json"));
                    let _ = unlinkat(tfd.as_fd(), c(item)?.as_c_str(), UnlinkatFlags::RemoveDir);
                    return Ok(if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    });
                }
                Err(Errno::EEXIST) => continue,
                Err(Errno::EXDEV) => return Err(WHY_OTHER_DISK),
                Err(Errno::ENOENT) => return Err(WHY_GONE),
                Err(_) => return Err(WHY_MOVE_FAILED),
            }
        }
        Err(WHY_MOVE_FAILED)
    }

    /// The loose ref file of `branch` in the copy's `.git/refs/heads`, read down from the
    /// copy's open folder: its head when it is one plain file (none: not there or not one).
    fn loose_in(dir: BorrowedFd<'_>, name: &str) -> Option<String> {
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
        let n = CString::new(name).ok()?;
        let fd = openat(dir, n.as_c_str(), flags, Mode::empty()).ok()?;
        let st = fstat(&fd).ok()?;
        let kind = SFlag::from_bits_truncate(st.st_mode) & SFlag::S_IFMT;
        if kind != SFlag::S_IFREG || st.st_size > 4096 {
            return None;
        }
        let mut s = String::new();
        std::fs::File::from(fd)
            .take(4097)
            .read_to_string(&mut s)
            .ok()?;
        Some(s.trim().to_owned())
    }

    /// Unlink `.git/refs/heads/<branch>` of the copy when it still names `sha` (afb95 r2 N2):
    /// down from the copy's open folder, never through a link (3.4's way); `packed` says the
    /// name is also in `packed-refs` and nothing is unlinked (aeb5c r2 L3).
    pub fn unlink_branch(copy: &Path, branch: &str, sha: &str) -> Result<(), FsWhy> {
        let root = open_root(copy)?;
        let mut parts = vec![".git", "refs", "heads"];
        parts.extend(branch.split('/'));
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        step_ok(last)?;
        let dir = walk(&root, up)?;
        match loose_in(dir.as_fd(), last) {
            Some(s) if s == sha => {}
            Some(_) => return Err(super::WHY_HEAD_MOVED),
            None => return Err(WHY_GONE),
        }
        unlinkat(dir.as_fd(), c(last)?.as_c_str(), UnlinkatFlags::NoRemoveDir)
            .map_err(|_| WHY_MOVE_FAILED)
    }
}

/// Windows: every folder on the way held, every file moved or removed by its own handle
/// ([`aib_sys::winhold`]); the same rules and the same words as the unix way.
#[cfg(windows)]
mod at {
    use super::{FsWhy, NAME_TRIES, WHY_GONE, WHY_LINK_ABOVE, WHY_MOVE_FAILED, WHY_OTHER_DISK};
    use aib_sys::winhold::{name_ok, plain_dir, plain_file, Held, READ, REMOVE};
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io::{Error, ErrorKind, Read};
    use std::path::Path;

    /// One step of a way down: a name that names itself only (nothing climbs out).
    fn step(p: &str) -> Result<&OsStr, FsWhy> {
        if name_ok(p) {
            Ok(OsStr::new(p))
        } else {
            Err(WHY_LINK_ABOVE)
        }
    }

    fn root(p: &Path) -> Result<Held, FsWhy> {
        Held::root(p).map_err(|_| WHY_LINK_ABOVE)
    }

    fn gone_or(e: &Error, other: FsWhy) -> FsWhy {
        if e.kind() == ErrorKind::NotFound {
            WHY_GONE
        } else {
            other
        }
    }

    /// From `root` down `parts`, each folder held until the answer is dropped; a link refused.
    fn walk(root: &Held, parts: &[&str]) -> Result<Vec<Held>, FsWhy> {
        let mut way: Vec<Held> = Vec::new();
        for p in parts {
            let here = way.last().unwrap_or(root);
            let next = here.down(step(p)?);
            way.push(next.map_err(|e| gone_or(&e, WHY_LINK_ABOVE))?);
        }
        Ok(way)
    }

    /// The hex SHA-256 of an open file of `size` bytes, when at most `max`; empty otherwise.
    fn hash(f: &mut File, size: u64, max: u64) -> String {
        use sha2::{Digest, Sha256};
        if size > max {
            return String::new();
        }
        let mut h = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut read = 0u64;
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(k) => {
                    read += k as u64;
                    if read > max {
                        return String::new();
                    }
                    h.update(&buf[..k]);
                }
                Err(_) => return String::new(),
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn to_trash(
        copy: &Path,
        rel: &str,
        trash: &Path,
        item: &str,
        record: &str,
        hash_max: u64,
    ) -> Result<(u64, String), FsWhy> {
        let top = root(copy)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        let last = step(last)?;
        let way = walk(&top, up)?;
        let dir = way.last().unwrap_or(&top);
        let (mut f, m) = dir
            .entry(last, READ | REMOVE)
            .map_err(|e| gone_or(&e, WHY_MOVE_FAILED))?;
        if plain_dir(&m) {
            return Err(WHY_MOVE_FAILED);
        }
        let size = m.len();
        let sha = if plain_file(&m) {
            hash(&mut f, size, hash_max)
        } else {
            String::new()
        };
        let bin = root(trash)?;
        let name = step(item)?;
        let made = trash.join(name);
        std::fs::create_dir(&made).map_err(|_| WHY_MOVE_FAILED)?;
        // held until the record is written beside it (afb95 int7 N1)
        let Ok(into) = bin.down(name) else {
            let _ = std::fs::remove_dir(&made);
            return Err(WHY_MOVE_FAILED);
        };
        if let Err(e) = into.take(&f, dir, last, OsStr::new("moved")) {
            tracing::warn!(error = %e, "dev-flow: a file not moved to the trash");
            if std::fs::symlink_metadata(made.join("moved")).is_ok() {
                // it could not be given its place back: the record says whose it is (afb95 int8 N1)
                let _ = std::fs::write(made.join("item.json"), format!("{record}\n"));
                return Err(WHY_MOVE_FAILED);
            }
            drop(into);
            let _ = std::fs::remove_dir(&made);
            return Err(match e.kind() {
                ErrorKind::CrossesDevices => WHY_OTHER_DISK,
                _ => WHY_MOVE_FAILED,
            });
        }
        // the record is aibd's own, in aibd's own trash folder
        let _ = std::fs::write(made.join("item.json"), format!("{record}\n"));
        drop(into);
        Ok((size, sha))
    }

    pub fn restore(copy: &Path, rel: &str, trash: &Path, item: &str) -> Result<String, FsWhy> {
        let top = root(copy)?;
        let bin = root(trash)?;
        let name = step(item)?;
        let from = bin.down(name).map_err(|_| WHY_GONE)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        step(last)?;
        let (way, prefix) = match walk(&top, up) {
            Ok(way) => (way, up.join("/")),
            Err(_) => (Vec::new(), String::new()),
        };
        let dir = way.last().unwrap_or(&top);
        let way_there = up.is_empty() || !prefix.is_empty();
        let base = if last.len() > 200 { "flow" } else { last };
        let mut tries = Vec::new();
        if way_there {
            tries.push((*last).to_owned());
        }
        tries.extend((1..=NAME_TRIES).map(|n| format!("{base}.restored-{n}")));
        let moved = OsStr::new("moved");
        let (f, _) = from
            .entry(moved, REMOVE)
            .map_err(|e| gone_or(&e, WHY_MOVE_FAILED))?;
        for to in tries {
            match dir.take(&f, &from, moved, OsStr::new(&to)) {
                Ok(()) => {
                    drop(f);
                    drop(from);
                    let _ = std::fs::remove_file(trash.join(name).join("item.json"));
                    let _ = std::fs::remove_dir(trash.join(name));
                    return Ok(if prefix.is_empty() {
                        to
                    } else {
                        format!("{prefix}/{to}")
                    });
                }
                Err(e) => match e.kind() {
                    ErrorKind::AlreadyExists => continue,
                    ErrorKind::CrossesDevices => return Err(WHY_OTHER_DISK),
                    _ => {
                        tracing::warn!(error = %e, "dev-flow: a file not put back");
                        return Err(WHY_MOVE_FAILED);
                    }
                },
            }
        }
        Err(WHY_MOVE_FAILED)
    }

    /// The head is read and the file removed by one handle: the file that still names `sha` is
    /// the one that goes.
    pub fn unlink_branch(copy: &Path, branch: &str, sha: &str) -> Result<(), FsWhy> {
        let top = root(copy)?;
        let mut parts = vec![".git", "refs", "heads"];
        parts.extend(branch.split('/'));
        let Some((last, up)) = parts.split_last() else {
            return Err(WHY_GONE);
        };
        let last = step(last)?;
        let way = walk(&top, up)?;
        let dir = way.last().unwrap_or(&top);
        let (f, m) = dir.entry(last, READ | REMOVE).map_err(|_| WHY_GONE)?;
        if !plain_file(&m) || m.len() > 4096 {
            return Err(WHY_GONE);
        }
        let mut text = String::new();
        (&f).take(4097)
            .read_to_string(&mut text)
            .map_err(|_| WHY_GONE)?;
        if text.trim() != sha {
            return Err(super::WHY_HEAD_MOVED);
        }
        aib_sys::fileid::remove_now(&f).map_err(|_| WHY_MOVE_FAILED)
    }
}

/// Move `rel` of the copy into the trash item `item` (§3).
pub fn to_trash(
    copy: &Path,
    rel: &str,
    trash: &Path,
    item: &str,
    record: &str,
) -> Result<(u64, String), FsWhy> {
    if !crate::disk_clean::trash_is_real(trash) {
        return Err(WHY_TRASH_NOT_REAL);
    }
    at::to_trash(copy, rel, trash, item, record, HASH_MAX)
}

/// Put a trash item back (§3 救回).
pub fn restore(copy: &Path, rel: &str, trash: &Path, item: &str) -> Result<String, FsWhy> {
    if !crate::disk_clean::trash_is_real(trash) {
        return Err(WHY_TRASH_NOT_REAL);
    }
    at::restore(copy, rel, trash, item)
}

/// Delete a copy's branch at seven days (§3): never one in `packed-refs` too (aeb5c r2 L3), the
/// head still `sha` (afb95 r2 N2), its loose file unlinked.
pub fn delete_branch(copy: &Path, branch: &str, sha: &str) -> Result<(), FsWhy> {
    if !branch_ok(branch) || !sha_ok(sha) {
        return Err(WHY_CANNOT_CHECK);
    }
    let Ok(dot) = dot_git(copy) else {
        return Err(WHY_CANNOT_CHECK);
    };
    match packed_of(&dot) {
        Ok(p) if p.contains_key(branch) => return Err(WHY_PACKED),
        Ok(_) => {}
        Err(_) => return Err(WHY_CANNOT_CHECK),
    }
    at::unlink_branch(copy, branch, sha)
}

// ---- what aibd does: the hands, the listings, the list, the confirm, the sweep ----

/// A seat's copy: none when it has none, the reason when it was not read.
pub type CopyOf = dyn Fn(&str) -> Result<Option<PathBuf>, String> + Send + Sync;
/// An event written: its aggregate, its type, its payload.
pub type EventOf = dyn Fn(String, &str, Value) + Send + Sync;

/// What this module reads and does besides the file: the copies (the main database's seats),
/// the running programs, the author's repository, AIB's trash, the clock, the events.
pub struct Hands {
    /// A seat's copy (its folder as aibd keeps it, checked as 3.4.4 checks it).
    pub copy_of: Arc<CopyOf>,
    /// Every seat's copy.
    pub copies: Arc<dyn Fn() -> Result<Vec<PathBuf>, String> + Send + Sync>,
    pub procs: Arc<dyn Fn() -> Option<Vec<PathBuf>> + Send + Sync>,
    pub author: Arc<dyn Author>,
    pub trash: PathBuf,
    pub wall: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub event: Arc<EventOf>,
}

static HANDS: OnceLock<Arc<Hands>> = OnceLock::new();

/// aibd's, once started.
pub fn hands() -> Option<Arc<Hands>> {
    HANDS.get().cloned()
}

fn new_id(prefix: &str) -> Result<String, Refused> {
    crate::sessions::new_id(prefix).map_err(|_| not_finished())
}

fn now_text(ms: i64) -> String {
    aib_core::flowrec::utc_ms(ms).unwrap_or_else(crate::sessions::now_rfc3339)
}

/// §1: a ticket was filed (claim or done) by `seat` on `item`: its copy listed and kept. A
/// listing not made is kept as its reason (R25: that item's list is 沒辦法核 later).
#[allow(clippy::too_many_arguments)]
pub fn register(
    db: &FlowDb,
    copy: Option<&Path>,
    item: &str,
    ticket: &str,
    seat: &str,
    kind: &str,
    listing: Result<Listing, Cannot>,
    at: &str,
) {
    let list_json = match (&listing, copy) {
        (Ok(l), Some(_)) => serde_json::to_string(l).unwrap_or_default(),
        (Err(c), _) => json!({ "cannot": c.code() }).to_string(),
        (Ok(_), None) => json!({ "cannot": Cannot::Folder.code() }).to_string(),
    };
    let Ok(id) = crate::sessions::new_id(LISTING_PREFIX) else {
        return;
    };
    let row = WorktreeListRow {
        id,
        item: item.to_owned(),
        ticket: ticket.to_owned(),
        seat: seat.to_owned(),
        kind: kind.to_owned(),
        sha256: sha_hex(&list_json),
        list_json,
        at: at.to_owned(),
    };
    if let Err(e) = db.add_worktree_list(row) {
        tracing::warn!(error = %e, "dev-flow: a copy's listing not kept");
    }
}

/// §1: a done's `extra_left` checked against the copy now and the claim's listing, before the
/// done is filed: the listing to keep, or the refusal (400, nothing filed).
pub fn done_listing(
    db: &FlowDb,
    copy: &Path,
    item: &str,
    seat: &str,
    extra: &[Extra],
) -> Result<Result<Listing, Cannot>, Refused> {
    // the copy not read: kept as 沒辦法核, whatever the AI named (nothing to hold it to, R25)
    let mut done = match list_copy(copy) {
        Ok(l) => l,
        Err(c) => return Ok(Err(c)),
    };
    let rows = db.worktree_lists(&[item.to_owned()]).map_err(read_failed)?;
    let claim = rows
        .iter()
        .find(|r| r.seat == seat && r.kind == "claim")
        .and_then(|r| serde_json::from_str::<Listing>(&r.list_json).ok())
        .unwrap_or_default();
    done.extra = extra_check(copy, extra, &claim, &done).map_err(|code| {
        bad(
            code,
            "extra_left names only the seat's own copy and branches",
        )
    })?;
    Ok(Ok(done))
}

/// A seat's copy as listed when it files a claim or a done, kept once the ticket is filed.
pub struct Listed {
    copy: Option<PathBuf>,
    seat: String,
    kind: &'static str,
    listing: Result<Listing, Cannot>,
}

/// §1, before a seat's claim or done is filed (`kind` `claim` or `done`): its copy listed now,
/// a done's `extra_left` checked (out of scope: 400 and nothing is filed). `None` when there is
/// nothing to keep: the after-merge cleanup not started (a test's aibd).
pub fn ticket_listing(
    db: &FlowDb,
    seat: &str,
    kind: &'static str,
    item: &str,
    body: &str,
) -> Result<Option<Listed>, Refused> {
    let Some(h) = hands() else {
        return Ok(None);
    };
    let extra = match serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("extra_left").cloned())
    {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => serde_json::from_value::<Vec<Extra>>(v)
            .map_err(|_| bad("extra_left", "extra_left is [{path or branch, why}]"))?,
    };
    if kind != "done" && !extra.is_empty() {
        return Err(bad("extra_left", "extra_left goes on a done ticket only"));
    }
    let copy = (h.copy_of)(seat).ok().flatten();
    let listing = match (&copy, kind) {
        (None, _) => Err(Cannot::Folder),
        (Some(c), "done") => done_listing(db, c, item, seat, &extra)?,
        (Some(c), _) => list_copy(c),
    };
    Ok(Some(Listed {
        copy,
        seat: seat.to_owned(),
        kind,
        listing,
    }))
}

/// §1, the ticket filed: its listing kept.
pub fn ticket_filed(db: &FlowDb, l: Listed, item: &str, ticket: &str, at: &str) {
    let Listed {
        copy,
        seat,
        kind,
        listing,
    } = l;
    register(db, copy.as_deref(), item, ticket, &seat, kind, listing, at);
}

/// The items an item's lists are kept under: itself and its own tasks.
fn unit(db: &FlowDb, item: &str) -> aib_store::Result<Vec<String>> {
    let mut out = vec![item.to_owned()];
    if let Some(i) = db.item(item)? {
        if let Some(tree) = db.tree(&i.project)? {
            for t in tree.items {
                if t.parent.as_deref() == Some(item) {
                    out.push(t.id);
                }
            }
        }
    }
    Ok(out)
}

/// A listing as kept: its SHA-256 still the one written, and not a 沒辦法核 (the reason then).
fn read_listing(r: &WorktreeListRow) -> Result<Listing, String> {
    if sha_hex(&r.list_json) != r.sha256 {
        return Err(WHY_CANNOT_CHECK.to_owned());
    }
    let v: Value = serde_json::from_str(&r.list_json).map_err(|_| WHY_CANNOT_CHECK.to_owned())?;
    if let Some(c) = v.get("cannot").and_then(Value::as_str) {
        return Err(c.to_owned());
    }
    serde_json::from_value(v).map_err(|_| WHY_CANNOT_CHECK.to_owned())
}

/// A seat's two listings: its first claim's and its last done's.
type Pair = Result<(Listing, Listing), String>;

/// For each seat of `item` with a done: its first claim's listing and its last done's (§1); one
/// not kept as written, or no claim: `Err` (that seat's list is 沒辦法核).
fn pairs(db: &FlowDb, item: &str) -> aib_store::Result<BTreeMap<String, Pair>> {
    let rows = db.worktree_lists(&unit(db, item)?)?;
    let mut claim: BTreeMap<&str, &WorktreeListRow> = BTreeMap::new();
    let mut done: BTreeMap<&str, &WorktreeListRow> = BTreeMap::new();
    for r in &rows {
        match r.kind.as_str() {
            "claim" => {
                claim.entry(r.seat.as_str()).or_insert(r);
            }
            "done" => {
                done.insert(r.seat.as_str(), r);
            }
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    for (seat, d) in done {
        let got = match claim.get(seat) {
            Some(c) => read_listing(c).and_then(|c| Ok((c, read_listing(d)?))),
            None => Err(WHY_CANNOT_CHECK.to_owned()),
        };
        out.insert(seat.to_owned(), got);
    }
    Ok(out)
}

/// The head 合回 left for `item` last (the 主線 a branch is held to, aeb5c N1).
fn mainline(db: &FlowDb, item: &str) -> aib_store::Result<Option<String>> {
    let marks = db.after_marks()?;
    Ok(marks
        .into_iter()
        .rev()
        .find(|m| m.item == item && m.kind == MARK_MERGED)
        .map(|m| m.r#ref))
}

/// What holds every branch now: every copy's branch, the seats working.
fn in_use(db: &FlowDb, h: &Hands) -> Result<InUse, String> {
    let copies = (h.copies)()?;
    Ok(InUse {
        copies_on: copies_on(&copies)?,
        working: working(db)?,
    })
}

/// Every entry checked now (§2): a file still there, under the copy with no link on the way,
/// still not tracked; a branch not held ([`branch_hold`]). An entry that does not pass says
/// why and is not cleaned.
fn check_now(
    db: &FlowDb,
    h: &Hands,
    copy: &Path,
    seat: &str,
    main: Option<&str>,
    entries: &mut [Left],
) {
    let known = tracked(copy).map(Known::of);
    let using = in_use(db, h);
    for e in entries.iter_mut().filter(|e| e.can) {
        let why = match e.kind.as_str() {
            KIND_BRANCH => match (main, e.sha.as_deref()) {
                (Some(m), Some(sha)) => {
                    branch_hold(&*h.author, copy, seat, &e.name, sha, m, &using)
                }
                _ => Some(WHY_CANNOT_CHECK),
            },
            _ => match (&known, path_in(copy, &e.name)) {
                (Err(_), _) => Some(WHY_CANNOT_CHECK),
                (_, None) => Some(WHY_LINK_ABOVE),
                (Ok(k), Some(rel)) => tracked_as(k, &rel).or_else(|| {
                    std::fs::symlink_metadata(copy.join(&e.name))
                        .is_err()
                        .then_some(WHY_GONE)
                }),
            },
        };
        if let Some(w) = why {
            e.can = false;
            e.why = Some(w.to_owned());
        }
    }
}

/// §2: `item`'s lists made now (one a seat's copy, kept in 3.4's `cleanup_lists` with the
/// copy's device and inode, the item marked `listed`); nothing deleted. A seat whose copy or
/// listings are not read gets a list with nothing to clean and the reason (R25).
pub fn make_lists(db: &FlowDb, h: &Hands, item: &str) -> Result<Vec<Value>, Refused> {
    let at_ms = (h.wall)();
    let at = now_text(at_ms);
    let main = mainline(db, item).map_err(read_failed)?;
    let mut out = Vec::new();
    let all = pairs(db, item).map_err(read_failed)?;
    if all.is_empty() {
        // no seat listed its copy (filed by the person, or before 6.3): nothing to list, and
        // marked so, or the timer would find it due again each round
        let mark = AfterMarkRow {
            id: new_id(MARK_PREFIX)?,
            item: item.to_owned(),
            kind: MARK_LISTED.to_owned(),
            r#ref: String::new(),
            at_ms,
            at: at.clone(),
        };
        db.add_after_mark(mark).map_err(read_failed)?;
    }
    for (seat, pair) in all {
        let copy = (h.copy_of)(&seat).ok().flatten();
        let id_of = copy.as_deref().map(crate::dev_flow_clean::root_id);
        let (mut entries, cannot) = match (&pair, &copy, &id_of) {
            (Ok((c, d)), Some(_), Some(Ok(_))) => (left_of(c, d), None),
            (Err(w), _, _) => (Vec::new(), Some(w.clone())),
            _ => (Vec::new(), Some(WHY_CANNOT_CHECK.to_owned())),
        };
        let (root, (dev, ino)) = match (&copy, id_of) {
            (Some(c), Some(Ok(id))) => {
                check_now(db, h, c, &seat, main.as_deref(), &mut entries);
                (c.to_string_lossy().into_owned(), id)
            }
            _ => (String::new(), (String::new(), String::new())),
        };
        if let Some(why) = &cannot {
            entries = vec![Left {
                kind: KIND_CANNOT.to_owned(),
                name: String::new(),
                bytes: 0,
                sha: None,
                mark: String::new(),
                can: false,
                why: Some(why.clone()),
                said: None,
            }];
        }
        let id = new_id(LIST_PREFIX)?;
        let row = CleanListRow {
            id: id.clone(),
            seat: seat.clone(),
            root,
            root_dev: dev,
            root_ino: ino,
            entries: serde_json::to_string(&entries).map_err(|_| not_finished())?,
            at_ms,
            at: at.clone(),
        };
        db.add_clean_list(row).map_err(read_failed)?;
        let mark = AfterMarkRow {
            id: new_id(MARK_PREFIX)?,
            item: item.to_owned(),
            kind: MARK_LISTED.to_owned(),
            r#ref: id.clone(),
            at_ms,
            at: at.clone(),
        };
        db.add_after_mark(mark).map_err(read_failed)?;
        let can = entries.iter().filter(|e| e.can).count();
        (h.event)(
            format!("dev-flow:afterclean-due:{id}"),
            AFTERCLEAN_DUE,
            json!({ "item_id": item, "list_id": id, "entries": entries.len(), "can": can,
                    "at": at }),
        );
        out.push(json!({
            "list_id": id,
            "item_id": item,
            "seat_id": seat,
            "entries": entries,
            "cannot": cannot,
            "expires_min": crate::dev_flow_clean::LIST_TTL_MS / 60_000,
            "windows": cfg!(windows).then_some(NOT_YET_WINDOWS),
        }));
    }
    Ok(out)
}

/// The item an after-merge list was made for (its `listed` mark).
fn item_of_list(db: &FlowDb, list: &str) -> Result<Option<String>, Refused> {
    let marks = db.after_marks().map_err(read_failed)?;
    Ok(marks
        .into_iter()
        .find(|m| m.kind == MARK_LISTED && m.r#ref == list)
        .map(|m| m.item))
}

fn conflict(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::CONFLICT, code, message)
}

/// The files a confirm moved into the trash, put back when it ends with their rows not written
/// (afb95 L1, aeb5c L2, R25: a refused confirm says nothing moved, so nothing stays moved). A
/// file not put back, or put back beside its name, is named in the log.
struct PutBack<'a> {
    copy: &'a Path,
    trash: &'a Path,
    /// The trash item and the path it was at.
    moved: Vec<(String, String)>,
}

impl Drop for PutBack<'_> {
    fn drop(&mut self) {
        for (name, from) in self.moved.drain(..) {
            match restore(self.copy, &from, self.trash, &name) {
                Ok(at) if at == from => {}
                Ok(at) => {
                    tracing::warn!(%from, %at, "dev-flow: a file of a confirm not kept was put back beside its name");
                }
                Err(why) => {
                    tracing::warn!(why, trash = %name, %from, "dev-flow: a file of a confirm not kept stays in AIB's trash");
                }
            }
        }
    }
}

/// One confirm at a time in this aibd (the file's own check is the other half).
fn confirming() -> &'static Mutex<()> {
    static ONE: OnceLock<Mutex<()>> = OnceLock::new();
    ONE.get_or_init(|| Mutex::new(()))
}

/// §2, §3: the person confirmed the after-merge list `list` (through 3.4's
/// `dev_flow_cleanup_confirm`). Checked again first: the list young enough, not confirmed
/// before, the copy the one listed, the index read. Then each entry that may be cleaned: a
/// build folder deleted (3.4.4's way), a file moved into the trash, a branch put to wait; the
/// rest left with why. One transaction keeps the rows and the `confirmed` mark.
pub fn confirm(db: &FlowDb, h: &Hands, list: &CleanListRow) -> Result<Value, Refused> {
    let now_ms = (h.wall)();
    let now = now_text(now_ms);
    if now_ms.saturating_sub(list.at_ms) > crate::dev_flow_clean::LIST_TTL_MS {
        return Err(conflict("list_expired", "the list is too old; list again"));
    }
    let Some(item) = item_of_list(db, &list.id)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such list",
        ));
    };
    // R25: a list not read as written is refused, never guessed
    let entries: Vec<Left> = serde_json::from_str(&list.entries).map_err(|_| not_finished())?;
    let _one = confirming()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let used = !db.cleanups_of(&list.id).map_err(read_failed)?.is_empty()
        || db
            .after_marks()
            .map_err(read_failed)?
            .iter()
            .any(|m| m.kind == MARK_CONFIRMED && m.r#ref == list.id);
    if used {
        return Err(conflict("list_used", "this list was confirmed; list again"));
    }
    let changed = || conflict("workdir_changed", "the folder is another one; list again");
    let copy = match (h.copy_of)(&list.seat) {
        Ok(Some(c)) if c.to_string_lossy() == list.root.as_str() => c,
        _ => return Err(changed()),
    };
    let id = (list.root_dev.clone(), list.root_ino.clone());
    if !crate::dev_flow_clean::root_id(&copy).is_ok_and(|r| r == id) {
        return Err(changed());
    }
    let Ok(known) = tracked(&copy) else {
        return Err(conflict(
            WHY_CANNOT_CHECK,
            "the copy's index could not be read",
        ));
    };
    let known = Known::of(known);
    let procs = (h.procs)();
    let work = working(db).map_err(|_| not_finished())?;
    let busy = crate::dev_flow_clean::busy(&copy, procs.as_deref());
    let held = if busy {
        Some(WHY_BUSY)
    } else if work.contains(&list.seat) {
        Some(WHY_WORK_OPEN)
    } else {
        None
    };
    let unix = u64::try_from(now_ms / 1000).unwrap_or(0);
    let mut w = AfterConfirm {
        files: Vec::new(),
        branches: Vec::new(),
        cleanups: Vec::new(),
        mark: AfterMarkRow {
            id: new_id(MARK_PREFIX)?,
            item: item.clone(),
            kind: MARK_CONFIRMED.to_owned(),
            r#ref: list.id.clone(),
            at_ms: now_ms,
            at: now.clone(),
        },
    };
    let mut out = Vec::new();
    let mut back = PutBack {
        copy: &copy,
        trash: &h.trash,
        moved: Vec::new(),
    };
    // afb95 N4: two lists of one item confirmed in one second name their trash items apart
    let tail = list.id.len().saturating_sub(8);
    let of = format!("{item}-{}", list.id.get(tail..).unwrap_or_default());
    let mut n = 0u32;
    for e in &entries {
        let (result, bytes): (&str, u64) = if !e.can {
            (e.why.as_deref().unwrap_or(LEFT), 0)
        } else if e.kind == KIND_BRANCH {
            let Some(sha) = e.sha.clone() else {
                continue;
            };
            w.branches.push(BranchTrashRow {
                id: new_id(BRANCH_PREFIX)?,
                item: item.clone(),
                list: list.id.clone(),
                seat: list.seat.clone(),
                branch: e.name.clone(),
                sha,
                at_ms: now_ms,
                at: now.clone(),
            });
            (BRANCH_WAITS, 0)
        } else if let Some(why) = held {
            (why, 0)
        } else {
            match file_now(&copy, &known, e) {
                Some(why) => (why, 0),
                None if e.kind == KIND_BUILD => {
                    let bytes = crate::disk_clean::size_of(&copy.join(&e.name));
                    match crate::dev_flow_clean::clean(&copy, &id, &e.name) {
                        Ok(t) if t.removed > 0 => (t.word(), bytes),
                        Ok(_) => (WHY_GONE, 0),
                        Err(_) => (WHY_MOVE_FAILED, 0),
                    }
                }
                None => {
                    n += 1;
                    let name = trash_name(unix, &of, n);
                    let record = json!({ "from": e.name, "rule": "dev_flow_afterclean",
                                         "item": item })
                    .to_string();
                    match to_trash(&copy, &e.name, &h.trash, &name, &record) {
                        Ok((size, sha)) => {
                            back.moved.push((name.clone(), e.name.clone()));
                            w.files.push(FileTrashRow {
                                id: new_id(FILE_PREFIX)?,
                                item: item.clone(),
                                list: list.id.clone(),
                                seat: list.seat.clone(),
                                trash_name: name,
                                orig_path: e.name.clone(),
                                size: i64::try_from(size).unwrap_or(i64::MAX),
                                sha256: sha,
                                at_ms: now_ms,
                                at: now.clone(),
                            });
                            (TRASHED, size)
                        }
                        Err(why) => (why, 0),
                    }
                }
            }
        };
        w.cleanups.push(CleanupRow {
            id: new_id(LOG_PREFIX)?,
            list: list.id.clone(),
            seat: list.seat.clone(),
            name: e.name.clone(),
            bytes: i64::try_from(bytes).unwrap_or(i64::MAX),
            result: result.to_owned(),
            at: now.clone(),
        });
        out.push(
            json!({ "kind": e.kind, "name": e.name, "bytes": bytes, "result": result,
                         "why": e.why }),
        );
    }
    let (trashed, waiting) = (w.files.len(), w.branches.len());
    if !db.after_confirm(&list.id, w).map_err(read_failed)? {
        tracing::warn!(list = %list.id, "dev-flow: an after-merge list was confirmed twice");
        return Err(conflict("list_used", "this list was confirmed; list again"));
    }
    // their rows are written: they stay in the trash, the page puts them back
    back.moved.clear();
    (h.event)(
        format!("dev-flow:afterclean:{}", list.id),
        AFTERCLEAN_CHANGED,
        json!({ "item_id": item, "list_id": list.id, "result": MARK_CONFIRMED,
                "trashed": trashed, "branches": waiting, "at": now }),
    );
    kick();
    Ok(json!({
        "list_id": list.id,
        "item_id": item,
        "entries": out,
        "trash_days": TRASH_MS / 86_400_000,
        "windows": cfg!(windows).then_some(NOT_YET_WINDOWS),
    }))
}

/// What an index tracks, and the same names in small letters, made once (aeb5c int6 L4: a large
/// index was made small again for every file looked at).
struct Known {
    names: BTreeSet<String>,
    small: BTreeSet<String>,
}

impl Known {
    fn of(names: BTreeSet<String>) -> Known {
        let small = names.iter().map(|k| k.to_lowercase()).collect();
        Known { names, small }
    }
}

/// Why `rel` is not cleaned for its name (afb95 N1): the index tracks it, or tracks it in other
/// letter cases (a disk that takes both for one), or its name has a combining mark, which the
/// index may keep composed: not compared here, so not cleaned (R25).
fn tracked_as(known: &Known, rel: &str) -> Option<&'static str> {
    if known.names.contains(rel) {
        return Some(WHY_TRACKED);
    }
    let marks = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}' | '\u{1100}'..='\u{11ff}');
    if rel.chars().any(marks) {
        return Some(WHY_CANNOT_CHECK);
    }
    known
        .small
        .contains(&rel.to_lowercase())
        .then_some(WHY_TRACKED)
}

/// A file entry checked at the confirm: under the copy with no link on the way, not tracked,
/// still there, and not a link turned folder. `None`: it may go.
fn file_now(copy: &Path, known: &Known, e: &Left) -> Option<&'static str> {
    let Some(rel) = path_in(copy, &e.name) else {
        return Some(WHY_LINK_ABOVE);
    };
    if let Some(why) = tracked_as(known, &rel) {
        return Some(why);
    }
    let Ok(md) = std::fs::symlink_metadata(copy.join(&rel)) else {
        return Some(WHY_GONE);
    };
    let ok = match e.kind.as_str() {
        KIND_BUILD => md.file_type().is_dir() && build_name(&rel),
        KIND_LINK => md.file_type().is_symlink(),
        _ => md.file_type().is_file(),
    };
    (!ok).then_some(WHY_GONE)
}

/// A trash row ended now, with its line in the cleanup log and its event; `false`: it had
/// ended before.
#[allow(clippy::too_many_arguments)]
fn end_row(
    db: &FlowDb,
    h: &Hands,
    row: &str,
    item: &str,
    list: &str,
    seat: &str,
    name: &str,
    bytes: i64,
    result: &str,
    why: Option<&str>,
) -> Result<bool, Refused> {
    let at = now_text((h.wall)());
    let end = TrashEndRow {
        id: new_id(END_PREFIX)?,
        row: row.to_owned(),
        result: result.to_owned(),
        why: why.map(str::to_owned),
        at: at.clone(),
    };
    let log = CleanupRow {
        id: new_id(LOG_PREFIX)?,
        list: list.to_owned(),
        seat: seat.to_owned(),
        name: name.to_owned(),
        bytes,
        result: why.map_or_else(|| result.to_owned(), |w| format!("{result}:{w}")),
        at: at.clone(),
    };
    let ended = db.end_trash(end, log).map_err(read_failed)?;
    if ended {
        (h.event)(
            format!("dev-flow:afterclean-end:{row}"),
            AFTERCLEAN_CHANGED,
            json!({ "item_id": item, "list_id": list, "row": row, "result": result,
                    "why": why, "at": at }),
        );
    }
    Ok(ended)
}

/// What one sweep did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Swept {
    pub listed: usize,
    pub purged: usize,
    pub branches: usize,
}

/// The timer's round (§2, §3): the items due get their lists; the files at seven days leave
/// the trash (`purge_some` with only their names); the branches at seven days are checked again
/// in full and deleted, or kept with why. Each due row ends here whatever happens, so a round
/// never finds the same one due again.
pub fn sweep(db: &FlowDb, h: &Hands) -> Swept {
    let now = (h.wall)();
    let mut s = Swept::default();
    let Ok(w) = work_of(db) else {
        return s;
    };
    for (item, at) in &w.items {
        if *at <= now && make_lists(db, h, item).is_ok() {
            s.listed += 1;
        }
    }
    for (id, at) in &w.files {
        if *at > now {
            continue;
        }
        let Ok(Some(f)) = db.file_trash(id) else {
            continue;
        };
        let only = [f.trash_name.clone()];
        let (gone, _) =
            crate::disk_clean::purge_some(&h.trash, 0, std::time::SystemTime::now(), Some(&only));
        let there = std::fs::symlink_metadata(h.trash.join(&f.trash_name)).is_ok();
        let (result, why) = match (gone, there) {
            (1.., _) | (0, false) => (PURGED, None),
            (0, true) => (LEFT, Some(WHY_MOVE_FAILED)),
        };
        let name = &f.orig_path;
        let ended = end_row(
            db, h, &f.id, &f.item, &f.list, &f.seat, name, f.size, result, why,
        );
        if ended.is_ok_and(|e| e) && result == PURGED {
            s.purged += 1;
        }
    }
    let using = in_use(db, h);
    for (id, at) in &w.branches {
        if *at > now {
            continue;
        }
        let Ok(Some(b)) = db.branch_trash(id) else {
            continue;
        };
        let main = mainline(db, &b.item).ok().flatten();
        let copy = (h.copy_of)(&b.seat).ok().flatten();
        let why = match (&copy, &main) {
            (Some(c), Some(m)) => {
                match branch_hold(&*h.author, c, &b.seat, &b.branch, &b.sha, m, &using) {
                    Some(w) => Some(w),
                    None => delete_branch(c, &b.branch, &b.sha).err(),
                }
            }
            _ => Some(WHY_CANNOT_CHECK),
        };
        let result = if why.is_none() { BRANCH_DELETED } else { KEPT };
        let ended = end_row(
            db, h, &b.id, &b.item, &b.list, &b.seat, &b.branch, 0, result, why,
        );
        if ended.is_ok_and(|e| e) && why.is_none() {
            s.branches += 1;
        }
    }
    s
}

/// §3 救回 (7 days at most): a file back where it was (or at the copy's top, see [`restore`]),
/// or a branch taken off the wait. Once a row: a second is 409 `already_ended`.
pub fn restore_one(db: &FlowDb, h: &Hands, id: &str) -> Result<Value, Refused> {
    let ended = db.trash_ends().map_err(read_failed)?;
    if ended.iter().any(|e| e.row == id) {
        return Err(conflict(
            "already_ended",
            "this one was restored or deleted already",
        ));
    }
    if id.starts_with(BRANCH_PREFIX) {
        let Some(b) = db.branch_trash(id).map_err(read_failed)? else {
            return Err(Refused::new(
                StatusCode::NOT_FOUND,
                "not_found",
                "no such entry",
            ));
        };
        let (item, list, seat, br) = (&b.item, &b.list, &b.seat, &b.branch);
        if !end_row(db, h, &b.id, item, list, seat, br, 0, BRANCH_RESTORED, None)? {
            return Err(conflict(
                "already_ended",
                "this one was restored or deleted already",
            ));
        }
        kick();
        return Ok(json!({ "id": id, "result": BRANCH_RESTORED, "branch": b.branch }));
    }
    let Some(f) = db.file_trash(id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such entry",
        ));
    };
    let Ok(Some(copy)) = (h.copy_of)(&f.seat) else {
        return Err(conflict("no_workdir", "the seat's copy is not there"));
    };
    // afb95 N3: the copy the list was made of, as at the confirm (a copy made anew is another)
    let first = db.clean_list(&f.list).map_err(read_failed)?;
    let same = first.is_some_and(|l| {
        crate::dev_flow_clean::root_id(&copy).is_ok_and(|r| r == (l.root_dev, l.root_ino))
    });
    if !same {
        return Err(conflict(
            "workdir_changed",
            "the folder is another one; the file stays in the trash",
        ));
    }
    let put = restore(&copy, &f.orig_path, &h.trash, &f.trash_name)
        .map_err(|why| conflict(why, "not put back; see the reason"))?;
    let (item, list, seat, size) = (&f.item, &f.list, &f.seat, f.size);
    end_row(db, h, &f.id, item, list, seat, &put, size, RESTORED, None)?;
    kick();
    Ok(json!({ "id": id, "result": RESTORED, "path": put,
               "moved_aside": put != f.orig_path }))
}

/// `GET /api/v1/dev-flow/afterclean`: the lists made (newest first, with what each entry
/// is), the files and branches waiting with when they go, how each ended. Words are the page's
/// (codes here, R22); a path or a branch is the copy's own.
pub fn view(db: &FlowDb, h: Option<&Hands>) -> Result<Value, Refused> {
    let marks = db.after_marks().map_err(read_failed)?;
    let now = h.map_or_else(crate::dev_flow_resource::wall_now, |h| (h.wall)());
    let mut lists = Vec::new();
    for m in marks
        .iter()
        .rev()
        .filter(|m| m.kind == MARK_LISTED)
        .take(50)
    {
        let Some(l) = db.clean_list(&m.r#ref).map_err(read_failed)? else {
            continue;
        };
        let entries: Vec<Left> = serde_json::from_str(&l.entries).unwrap_or_default();
        let done = marks
            .iter()
            .any(|x| x.kind == MARK_CONFIRMED && x.r#ref == l.id);
        let young = now.saturating_sub(l.at_ms) <= crate::dev_flow_clean::LIST_TTL_MS;
        lists.push(json!({
            "list_id": l.id, "item_id": m.item, "seat_id": l.seat, "at": l.at,
            "entries": entries, "confirmed": done, "expired": !young && !done,
        }));
    }
    let (files, branches) = db.trash_waiting().map_err(read_failed)?;
    let files: Vec<Value> = files
        .iter()
        .map(|f| {
            json!({ "id": f.id, "item_id": f.item, "seat_id": f.seat, "path": f.orig_path,
                    "bytes": f.size, "until_ms": f.at_ms.saturating_add(TRASH_MS) })
        })
        .collect();
    let branches: Vec<Value> = branches
        .iter()
        .map(|b| {
            json!({ "id": b.id, "item_id": b.item, "seat_id": b.seat, "branch": b.branch,
                    "until_ms": b.at_ms.saturating_add(TRASH_MS) })
        })
        .collect();
    let ends: Vec<Value> = db
        .trash_ends()
        .map_err(read_failed)?
        .iter()
        .rev()
        .take(100)
        .map(|e| json!({ "row": e.row, "result": e.result, "why": e.why, "at": e.at }))
        .collect();
    Ok(json!({
        "lists": lists,
        "waiting": { "files": files, "branches": branches },
        "ended": ends,
        "watch_hours": WATCH_MS / 3_600_000,
        "trash_days": TRASH_MS / 86_400_000,
        "windows": cfg!(windows).then_some(NOT_YET_WINDOWS),
    }))
}

// ---- 3.1's 合回: the 主線 head kept ----

/// 3.1's 合回 merged `item`'s work and left the author's branch at `head` (aeb5c N1: the 主線 a
/// branch is held to is this head, never a local `main`): kept as the item's `merged` mark, and
/// the timer looks again.
pub fn merged(item: &str, head: &str) {
    if !sha_ok(head) {
        return;
    }
    let Ok(db) = gate(plugin_on(), opened()) else {
        return;
    };
    let since = match db.latest_done(item) {
        Ok(d) => d.map(|d| d.at).unwrap_or_default(),
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: a 合回 not kept for the after-merge cleanup");
            return;
        }
    };
    if keep_merged(&db, item, head, &since) == Some(true) {
        kick();
    }
}

/// The `merged` mark of `item`, 合回 having left the author's branch at `head`, once since
/// `since` (its latest done's hand-in): `true` written now, `false` there already; none: not
/// kept.
pub(crate) fn keep_merged(db: &FlowDb, item: &str, head: &str, since: &str) -> Option<bool> {
    let at_ms = crate::dev_flow_resource::wall_now();
    let id = crate::sessions::new_id(MARK_PREFIX).ok()?;
    let m = AfterMarkRow {
        id,
        item: item.to_owned(),
        kind: MARK_MERGED.to_owned(),
        r#ref: head.to_owned(),
        at_ms,
        at: now_text(at_ms),
    };
    db.add_after_mark_once(m, since)
        .inspect_err(|e| {
            tracing::warn!(error = %e, "dev-flow: a 合回 not kept for the after-merge cleanup");
        })
        .ok()
}

// ---- the timer: dev_flow.clean_due (R2, R13) ----

/// What the timer's thread does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing waits: the thread ends, no timer (R13).
    Stop,
    /// Something is due now: a sweep.
    Sweep,
    /// The earliest is this many milliseconds away: one operation of the timer to it.
    Wait(i64),
}

/// [`Next`] from what waits and the wall clock now.
pub fn next(work: &Work, now: i64) -> Next {
    match work.first() {
        None => Next::Stop,
        Some(at) if at <= now => Next::Sweep,
        Some(at) => Next::Wait(at - now),
    }
}

fn woke() -> &'static (Mutex<u64>, Condvar) {
    static WOKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();
    WOKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

fn running() -> &'static Mutex<bool> {
    static RUNNING: OnceLock<Mutex<bool>> = OnceLock::new();
    RUNNING.get_or_init(|| Mutex::new(false))
}

/// Something changed (a 合回, a verdict, a confirm, a restore): the thread looks again, and
/// starts when it was not running.
pub fn kick() {
    let (m, cv) = woke();
    *m.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
    cv.notify_all();
    let Some(h) = hands() else {
        return;
    };
    let mut r = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *r {
        return;
    }
    *r = true;
    let spawned = std::thread::Builder::new()
        .name("dev-flow-clean-due".into())
        .spawn(move || run(&h));
    if let Err(e) = spawned {
        *r = false;
        tracing::warn!(error = %e, "dev-flow: the after-merge timer did not start");
    }
}

/// The thread: works out what waits from the file each round; nothing, or the plugin off: it
/// ends, unless a kick came while it decided (18992 L2). A file not read: once more a minute
/// later.
fn run(h: &Hands) {
    let (m, cv) = woke();
    let mut seen = *m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut last: Option<Swept> = None;
    loop {
        let db = gate(plugin_on(), opened()).ok();
        let step = match db.as_ref().map(|db| work_of(db)) {
            // the plugin off, or the file not open
            None => Next::Stop,
            Some(Err(_)) => Next::Wait(crate::dev_flow_council::AGAIN_MS),
            Some(Ok(work)) => match next(&work, (h.wall)()) {
                // a sweep that did nothing: wait one period of the timer, or the next kick (a
                // 合回, a verdict, a confirm, a restore), rather than spin
                Next::Sweep if last == Some(Swept::default()) => Next::Wait(i64::MAX),
                n => n,
            },
        };
        match (step, &db) {
            (Next::Sweep, Some(db)) => last = Some(sweep(db, h)),
            (Next::Stop | Next::Sweep, _) => {
                last = None;
                if crate::dev_flow_council::may_stop(m, running(), &mut seen) {
                    return;
                }
            }
            (Next::Wait(ms), _) => {
                last = None;
                let ms = u64::try_from(ms).unwrap_or(u64::MAX);
                let end =
                    std::time::Instant::now().checked_add(std::time::Duration::from_millis(ms));
                let op = crate::timers::DEV_FLOW_CLEAN_DUE.begin(end);
                let _ = op.tick_or_wake(m, cv, &mut seen);
            }
        }
    }
}

/// At start, once the file is open: the hands set, and what waits worked out again (missed
/// while AIB was closed: done at once).
pub fn start(st: &crate::api::AppState) {
    let sessions = st.sessions.private_dir();
    let work_root = crate::seats::seat_work_root(sessions);
    let hooks = crate::seats::seat_git_hooks(sessions);
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    let (store, store2, store3) = (st.store.clone(), st.store.clone(), st.store.clone());
    let root = work_root.clone();
    let copy_of = move |seat: &str| -> Result<Option<PathBuf>, String> {
        let meta = store.seat_meta(seat).map_err(|e| e.to_string())?;
        let Some(m) = meta else {
            return Ok(None);
        };
        let home = std::env::home_dir();
        Ok(crate::dev_flow_clean::folder_ok(&m.cwd, &root, home.as_deref()).ok())
    };
    let copies = move || -> Result<Vec<PathBuf>, String> {
        let metas = store2.seat_metas().map_err(|e| e.to_string())?;
        Ok(metas
            .into_iter()
            .map(|m| PathBuf::from(m.cwd))
            .filter(|p| p.starts_with(&work_root))
            .collect())
    };
    let h = Hands {
        copy_of: Arc::new(copy_of),
        copies: Arc::new(copies),
        procs: Arc::new(crate::dev_flow_clean::procs_now),
        author: Arc::new(GitAuthor { hooks }),
        trash: crate::disk_clean::trash_dir(&home),
        wall: Arc::new(crate::dev_flow_resource::wall_now),
        event: Arc::new(move |id: String, kind: &str, payload: Value| {
            append(&store3, id, kind, payload);
        }),
    };
    if HANDS.set(Arc::new(h)).is_err() {
        return;
    }
    kick();
}

/// One event on the after-merge aggregate (ids, counts and codes only, R32).
fn append(store: &Store, event_id: String, kind: &str, payload: Value) {
    let at = payload["at"]
        .as_str()
        .map_or_else(crate::sessions::now_rfc3339, str::to_owned);
    let ev = NewEvent {
        event_id,
        aggregate_type: AGGREGATE.into(),
        aggregate_id: AGGREGATE.into(),
        sequence: 1,
        event_type: kind.to_owned(),
        correlation_id: None,
        occurred_at: at,
        payload,
    };
    match store.append_next(ev) {
        Ok(_) => {}
        Err(e) if e.is_event_id_taken() => {}
        Err(e) => tracing::warn!(error = %e, "dev-flow: an after-merge event not written"),
    }
}

/// The aggregate the after-merge events are on.
pub const AGGREGATE: &str = "dev_flow_afterclean";

// ---- the acts (3.4's queue acts carry them: page only) ----

/// `dev_flow_afterclean_list`: the item's lists made again now (one expired, or never made).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListBody {
    #[serde(rename = "type")]
    _kind: String,
    pub item: String,
    pub idem_key: String,
}

/// `dev_flow_afterclean_restore`: a file or a branch back, by its row's id.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RestoreBody {
    #[serde(rename = "type")]
    _kind: String,
    pub id: String,
    pub idem_key: String,
}

pub(crate) const LIST_TAKES: &str = "type, item, idem_key";
pub(crate) const RESTORE_TAKES: &str = "type, id, idem_key";

pub(crate) fn no_hands() -> Refused {
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "the after-merge cleanup is not running; see the log",
    )
}

/// The list act: only an item merged and accepted [`WATCH_MS`] ago (else 409 `not_due`).
pub(crate) fn list_answer(
    db: &FlowDb,
    h: Option<&Hands>,
    page: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: ListBody = parse(body, LIST_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = crate::dev_flow_queue::answered_before(db, &key)? {
        return first;
    }
    let h = h.ok_or_else(no_hands)?;
    let marks = db.after_marks().map_err(read_failed)?;
    let merged_ms = marks
        .iter()
        .rev()
        .find(|m| m.item == b.item && m.kind == MARK_MERGED)
        .map(|m| m.at_ms);
    let accepted = db.accepted_at(&b.item).map_err(read_failed)?;
    let due = due_at(merged_ms, accepted.as_deref().and_then(ms_of));
    if !due.is_some_and(|d| d <= (h.wall)()) {
        return Err(conflict(
            "not_due",
            "not merged, accepted and 24 hours past yet",
        ));
    }
    let lists = make_lists(db, h, &b.item)?;
    crate::dev_flow_queue::keep(db, key, json!({ "item_id": b.item, "lists": lists }))
}

/// The restore act.
pub(crate) fn restore_answer(
    db: &FlowDb,
    h: Option<&Hands>,
    page: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: RestoreBody = parse(body, RESTORE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.id) || !(b.id.starts_with(FILE_PREFIX) || b.id.starts_with(BRANCH_PREFIX)) {
        return Err(bad(
            "invalid_request",
            "id is a file's or a branch's in the trash",
        ));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = crate::dev_flow_queue::answered_before(db, &key)? {
        return first;
    }
    let h = h.ok_or_else(no_hands)?;
    let v = restore_one(db, h, &b.id)?;
    crate::dev_flow_queue::keep(db, key, v)
}

/// `GET /api/v1/dev-flow/afterclean`.
pub async fn afterclean(
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
) -> axum::response::Response {
    use crate::guard::Caller;
    // the lists name a seat's paths: the page and the start-up token read them, a seat not
    let reader_ok = matches!(c, Caller::Page(_) | Caller::StartupToken);
    let got = tokio::task::spawn_blocking(move || -> Said {
        if !reader_ok {
            return Err(Refused::new(
                StatusCode::FORBIDDEN,
                "page_only",
                "the after-merge cleanup is read from the built-in page",
            ));
        }
        let db = gate(plugin_on(), opened())?;
        Ok((StatusCode::OK, view(&db, hands().as_deref())?))
    })
    .await;
    crate::dev_flow_api::said(got.unwrap_or_else(|_| Err(not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(c: char) -> String {
        std::iter::repeat_n(c, 40).collect()
    }

    /// A version 2 index naming `paths` (git's layout: 62 bytes, the name, NULs to 8).
    fn index_v2(paths: &[&str]) -> Vec<u8> {
        let mut b = b"DIRC".to_vec();
        b.extend_from_slice(&2u32.to_be_bytes());
        let n = u32::try_from(paths.len()).expect("count");
        b.extend_from_slice(&n.to_be_bytes());
        for p in paths {
            let start = b.len();
            b.extend_from_slice(&[0u8; 60]);
            let len = u16::try_from(p.len()).expect("len");
            b.extend_from_slice(&len.to_be_bytes());
            b.extend_from_slice(p.as_bytes());
            b.resize(start + ((62 + p.len() + 8) & !7), 0);
        }
        b.extend_from_slice(&[0u8; 20]);
        b
    }

    fn put(p: &Path, text: &str) {
        if let Some(up) = p.parent() {
            std::fs::create_dir_all(up).expect("dirs");
        }
        std::fs::write(p, text).expect("write");
    }

    /// A seat's copy `<root>/<id>/repo` as files only (no git run): its own branch at `a…`,
    /// an index naming `tracked`, beside it the base file naming `<root>/author`.
    fn copy(root: &Path, id: &str, tracked: &[&str]) -> PathBuf {
        let tree = root.join(id).join("repo");
        let dot = tree.join(".git");
        put(
            &dot.join("HEAD"),
            &format!("ref: refs/heads/seat/{id}-1212\n"),
        );
        put(
            &dot.join(format!("refs/heads/seat/{id}-1212")),
            &format!("{}\n", sha('a')),
        );
        std::fs::write(dot.join("index"), index_v2(tracked)).expect("index");
        for t in tracked {
            put(&tree.join(t), "kept\n");
        }
        let author = root.join("author");
        std::fs::create_dir_all(author.join(".git")).expect("author");
        let base = json!({ "base": author, "author": "seat_author" }).to_string();
        put(&root.join(id).join(crate::seat_worktree::BASE_FILE), &base);
        tree
    }

    fn branch(tree: &Path, name: &str, head: &str) {
        put(
            &tree.join(".git/refs/heads").join(name),
            &format!("{head}\n"),
        );
    }

    fn here() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().expect("tempdir");
        // macOS: /var is a link; the trash and the walks are held to real paths
        let root = std::fs::canonicalize(d.path()).expect("real");
        (d, root)
    }

    /// A link to a folder: a symlink, on Windows a junction (it needs no privilege).
    fn link_dir(to: &Path, link: &Path) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(to, link)
        }
        #[cfg(windows)]
        {
            aib_sys::winlink::junction(link, &to.canonicalize()?)
        }
    }

    fn extra(path: Option<&str>, branch: Option<&str>, why: &str) -> Extra {
        Extra {
            path: path.map(str::to_owned),
            branch: branch.map(str::to_owned),
            why: why.to_owned(),
        }
    }

    // DAC-1 (§1, aeb5c L2): what the done has and the claim had not; a tracked file never
    #[test]
    fn the_left_over_is_the_done_minus_the_claim() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &["a.txt"]);
        put(&tree.join("old.log"), "there before the claim");
        let claim = list_copy(&tree).expect("claim");
        let before: Vec<&str> = claim.files.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(before, ["old.log"], "reason: tracked_listed");
        put(&tree.join("b.txt"), "scratch");
        put(&tree.join("c/d.txt"), "log");
        put(&tree.join("target/debug/x"), "build");
        put(&tree.join("a.txt"), "changed, still tracked");
        branch(&tree, "seat/t1-1213", &sha('b'));
        let mut done = list_copy(&tree).expect("done");
        let paths: Vec<&str> = done.files.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["b.txt", "c/d.txt", "old.log", "target"]);
        assert_eq!(done.files[3].kind, KIND_BUILD);
        let said = [
            extra(Some("b.txt"), None, "a scratch file"),
            extra(Some("ghost.txt"), None, "made and gone"),
        ];
        done.extra = extra_check(&tree, &said, &claim, &done).expect("in scope");
        let left = left_of(&claim, &done);
        let seen: Vec<(&str, &str)> = left
            .iter()
            .map(|e| (e.name.as_str(), e.mark.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("b.txt", SEEN),
                ("c/d.txt", AI_MISSED),
                ("target", AI_MISSED),
                ("seat/t1-1213", AI_MISSED),
                ("ghost.txt", AI_SAID),
            ]
        );
        assert_eq!(left.iter().filter(|e| e.can).count(), 4, "reason: not_four");
        let ghost = &left[4];
        assert!(!ghost.can && ghost.why.as_deref() == Some(WHY_AI_SAID));
        assert!(
            !left.iter().any(|e| e.name == "a.txt"),
            "reason: tracked_left"
        );
        assert!(
            !left.iter().any(|e| e.name == "old.log"),
            "reason: claim_not_taken_away"
        );
    }

    // DAC-2 (§1): extra_left is the seat's own copy and its own new branches only
    #[test]
    fn extra_left_outside_the_copy_or_another_seats_branch_is_out_of_scope() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let claim = list_copy(&tree).expect("claim");
        branch(&tree, "seat/t1-1213", &sha('b'));
        branch(&tree, "seat/t9-1213", &sha('c'));
        let done = list_copy(&tree).expect("done");
        std::fs::create_dir_all(root.join("outside")).expect("outside");
        link_dir(&root.join("outside"), &tree.join("ln")).expect("link");
        let check = |x: Extra| extra_check(&tree, &[x], &claim, &done);
        let out = Err("extra_out_of_scope");
        assert_eq!(check(extra(Some("/tmp/x"), None, "w")), out);
        assert_eq!(check(extra(Some("../x"), None, "w")), out);
        assert_eq!(check(extra(Some(".git/config"), None, "w")), out);
        assert_eq!(
            check(extra(Some("ln/f"), None, "w")),
            out,
            "reason: through_a_link"
        );
        assert_eq!(check(extra(None, Some("seat/t9-1213"), "w")), out);
        assert_eq!(
            check(extra(None, Some("seat/t1-1212"), "w")),
            out,
            "reason: before_claim"
        );
        let long: String = "字".repeat(WHY_MAX + 1);
        assert_eq!(check(extra(Some("b.txt"), None, &long)), Err("extra_left"));
        assert_eq!(
            check(extra(Some("b"), Some("seat/t1-1213"), "w")),
            Err("extra_left")
        );
        let many = vec![extra(Some("b.txt"), None, "w"); EXTRA_MAX + 1];
        assert_eq!(extra_check(&tree, &many, &claim, &done), Err("extra_left"));
        let own = tree.to_string_lossy().into_owned() + "/b.txt";
        let fine = check(extra(Some(&own), None, &"字".repeat(WHY_MAX))).expect("own path");
        assert_eq!(fine[0].path.as_deref(), Some("b.txt"));
        assert!(check(extra(None, Some("seat/t1-1213"), "w")).is_ok());
    }

    // DAC-18 (Windows; Andy 12-12) a path said the Windows way is the same path in the copy; a
    // stream, a drive or a name Windows reads as another is outside
    #[test]
    fn a_windows_path_is_read_as_the_copys_own() {
        assert_eq!(
            way_said(r"\\?\C:\w\t1\repo\a\b.txt"),
            "C:/w/t1/repo/a/b.txt"
        );
        assert_eq!(way_said("a/b.txt"), "a/b.txt");
        #[cfg(windows)]
        {
            let (_d, root) = here();
            let tree = copy(&root, "t1", &[]);
            let own = tree.join("a").join("b.txt");
            let own = own.to_string_lossy();
            let plain = own.strip_prefix(r"\\?\").unwrap_or(&own);
            assert_eq!(path_in(&tree, &own).as_deref(), Some("a/b.txt"));
            assert_eq!(path_in(&tree, plain).as_deref(), Some("a/b.txt"));
            assert_eq!(path_in(&tree, r"a\b.txt").as_deref(), Some("a/b.txt"));
            for out in [r"C:\Windows\x", r"..\x", "a.txt:s", ".GIT/config", "a./b"] {
                assert_eq!(path_in(&tree, out), None, "reason: taken {out}");
            }
        }
    }

    // DAC-3 (afb95 r2 N3): an index not read as written is 沒辦法核, never a panic
    #[test]
    fn a_broken_index_is_cannot_check_never_a_panic() {
        let good = index_v2(&["a.txt", "b/c.txt"]);
        let paths = index_paths(&good).expect("good");
        assert_eq!(paths.into_iter().collect::<Vec<_>>(), ["a.txt", "b/c.txt"]);
        assert_eq!(index_paths(b""), Err(Cannot::Index));
        assert_eq!(index_paths(b"DIRC"), Err(Cannot::Index));
        let mut v5 = good.clone();
        v5[4..8].copy_from_slice(&5u32.to_be_bytes());
        assert_eq!(index_paths(&v5), Err(Cannot::Index), "reason: version_5");
        let mut lie = good.clone();
        lie[8..12].copy_from_slice(&1000u32.to_be_bytes());
        assert_eq!(index_paths(&lie), Err(Cannot::Index), "reason: count_lie");
        for cut in [13, 40, 70, good.len() - 21] {
            assert_eq!(
                index_paths(&good[..cut]),
                Err(Cannot::Index),
                "reason: cut {cut}"
            );
        }
        let mut wide = good.clone();
        wide[12 + 60] |= 0x40;
        assert_eq!(
            index_paths(&wide),
            Err(Cannot::Index),
            "reason: extended_in_v2"
        );
        let mut split = index_v2(&["a.txt"]);
        let tail = split.split_off(split.len() - 20);
        split.extend_from_slice(b"link");
        split.extend_from_slice(&0u32.to_be_bytes());
        split.extend_from_slice(&tail);
        assert_eq!(
            index_paths(&split),
            Err(Cannot::Index),
            "reason: split_index"
        );
        let mut past = index_v2(&["a.txt"]);
        let tail = past.split_off(past.len() - 20);
        past.extend_from_slice(b"TREE");
        past.extend_from_slice(&u32::MAX.to_be_bytes());
        past.extend_from_slice(&tail);
        assert_eq!(
            index_paths(&past),
            Err(Cannot::Index),
            "reason: extension_past_end"
        );
        let mut v4 = b"DIRC".to_vec();
        v4.extend_from_slice(&4u32.to_be_bytes());
        v4.extend_from_slice(&1u32.to_be_bytes());
        v4.extend_from_slice(&[0u8; 62]);
        v4.extend_from_slice(&[5, b'x', 0]);
        v4.extend_from_slice(&[0u8; 20]);
        assert_eq!(
            index_paths(&v4),
            Err(Cannot::Index),
            "reason: v4_strip_past_prev"
        );
    }

    // DAC-4 (afb95 r2 N3): two broken index files in a copy: nothing listed
    #[test]
    fn a_copy_whose_index_file_is_broken_lists_nothing() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &["a.txt"]);
        let idx = tree.join(".git/index");
        let good = std::fs::read(&idx).expect("read");
        std::fs::write(&idx, &good[..good.len() / 2]).expect("cut");
        assert_eq!(list_copy(&tree), Err(Cannot::Index), "reason: cut_file");
        let f = std::fs::File::create(&idx).expect("big");
        f.set_len(INDEX_MAX + 1).expect("sparse");
        assert_eq!(
            list_copy(&tree),
            Err(Cannot::Index),
            "reason: over_the_bound"
        );
        std::fs::remove_file(&idx).expect("rm");
        std::fs::create_dir(root.join("elsewhere")).expect("elsewhere");
        link_dir(&root.join("elsewhere"), &idx).expect("link");
        assert_eq!(list_copy(&tree), Err(Cannot::Index), "reason: a_link_read");
    }

    // DAC-5 (aeb5c r2 N1): a config that includes another, or that the reader cannot follow
    #[test]
    fn a_config_with_include_is_cannot_check() {
        let plain = "[branch \"x\"]\n\tremote = .\n\tmerge = refs/heads/seat/t1-1213\n";
        let up = upstreams(plain).expect("plain");
        assert!(up.contains("seat/t1-1213"));
        for bad in [
            "[include]\n\tpath = other\n",
            "[includeIf \"gitdir:/x/\"]\n\tpath = other\n",
            "[branch \"x\"]\n\tmerge = refs/heads/\\\nseat/t1-1213\n",
            "[branch \"x\"] merge = refs/heads/seat/t1-1213\n",
        ] {
            assert_eq!(upstreams(bad), Err(Cannot::Config), "reason: read {bad:?}");
        }
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        put(&tree.join(".git/config"), "[include]\n\tpath = ../../x\n");
        assert_eq!(copy_upstreams(&tree), Err(Cannot::Config));
        put(
            &tree.join(".git/config"),
            "[extensions]\n\tobjectformat = sha256\n",
        );
        assert_eq!(tracked(&tree), Err(Cannot::Index), "reason: sha256_read");
    }

    // DAC-6 (§2): due once merged, accepted and 24 hours after the accept; nothing waits: stop
    #[test]
    fn due_is_merged_accepted_and_24_hours_after() {
        assert_eq!(due_at(None, Some(0)), None, "reason: not_merged");
        assert_eq!(due_at(Some(0), None), None, "reason: not_accepted");
        assert_eq!(due_at(Some(5), Some(10)), Some(10 + WATCH_MS));
        assert_eq!(due_at(Some(WATCH_MS * 3), Some(0)), Some(WATCH_MS * 3));
        assert_eq!(
            next(&Work::default(), 0),
            Next::Stop,
            "reason: a_timer_with_nothing"
        );
        let w = Work {
            items: vec![("i1".into(), 100)],
            ..Work::default()
        };
        assert_eq!(next(&w, 40), Next::Wait(60));
        assert_eq!(next(&w, 100), Next::Sweep);
        assert_eq!(ms_of("2026-12-12T00:00:01.500Z"), Some(1_797_033_601_500));
        assert_eq!(ms_of("yesterday"), None);
    }

    struct Fake {
        ancestor: Result<bool, String>,
        on: BTreeSet<String>,
        up: BTreeSet<String>,
    }

    impl Author for Fake {
        fn is_ancestor(&self, _: &Path, _: &str, _: &str) -> Result<bool, String> {
            self.ancestor.clone()
        }
        fn checked_out(&self, _: &Path) -> Result<BTreeSet<String>, String> {
            Ok(self.on.clone())
        }
        fn upstreams(&self, _: &Path) -> Result<BTreeSet<String>, String> {
            Ok(self.up.clone())
        }
    }

    fn fake() -> Fake {
        Fake {
            ancestor: Ok(true),
            on: BTreeSet::new(),
            up: BTreeSet::new(),
        }
    }

    // DAC-7 (§2, aeb5c M1 N1, afb95 r2 N2): each rule holds a branch; anything not read holds it
    #[test]
    fn a_branch_is_held_by_each_rule() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let b = "seat/t1-1213";
        branch(&tree, b, &sha('b'));
        let main = sha('f');
        let free: Result<InUse, String> = Ok(InUse::default());
        let hold = |a: &Fake, using: &Result<InUse, String>| {
            branch_hold(a, &tree, "seat_w", b, &sha('b'), &main, using)
        };
        assert_eq!(hold(&fake(), &free), None, "reason: a_free_branch_held");
        let moved = branch_hold(&fake(), &tree, "seat_w", b, &sha('c'), &main, &free);
        assert_eq!(moved, Some(WHY_HEAD_MOVED));
        let not_in = Fake {
            ancestor: Ok(false),
            ..fake()
        };
        assert_eq!(hold(&not_in, &free), Some(WHY_NOT_ANCESTOR));
        let broke = Fake {
            ancestor: Err("git".into()),
            ..fake()
        };
        assert_eq!(hold(&broke, &free), Some(WHY_CANNOT_CHECK));
        let copy_on = Ok(InUse {
            copies_on: [b.to_owned()].into(),
            ..InUse::default()
        });
        assert_eq!(hold(&fake(), &copy_on), Some(WHY_COPY_ON_IT));
        let author_on = Fake {
            on: [b.to_owned()].into(),
            ..fake()
        };
        assert_eq!(hold(&author_on, &free), Some(WHY_AUTHOR_ON_IT));
        let busy = Ok(InUse {
            working: ["seat_w".to_owned()].into(),
            ..InUse::default()
        });
        assert_eq!(hold(&fake(), &busy), Some(WHY_WORK_OPEN));
        assert_eq!(hold(&fake(), &Err("unread".into())), Some(WHY_CANNOT_CHECK));
        let author_up = Fake {
            up: [b.to_owned()].into(),
            ..fake()
        };
        assert_eq!(hold(&author_up, &free), Some(WHY_UPSTREAM));
        put(
            &tree.join(".git/config"),
            &format!("[branch \"x\"]\n\tmerge = refs/heads/{b}\n"),
        );
        assert_eq!(
            hold(&fake(), &free),
            Some(WHY_UPSTREAM),
            "reason: copy_upstream"
        );
        std::fs::remove_file(tree.join(".git/config")).expect("rm");
        put(&root.join("author/.git/commondir"), "../..\n");
        assert_eq!(hold(&fake(), &free), Some(WHY_REPO_UNSAFE));
        std::fs::remove_file(root.join("author/.git/commondir")).expect("rm");
        std::fs::remove_file(tree.join(".git/refs/heads").join(b)).expect("rm");
        assert_eq!(hold(&fake(), &free), Some(WHY_GONE));
    }

    // DAC-8 (aeb5c r2 L3, afb95 r2 N2): a branch also in packed-refs is left for the person;
    // a head moved is left; the same head: its loose file goes, nothing else
    #[test]
    fn a_branch_in_packed_refs_or_moved_is_never_deleted() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let b = "seat/t1-1213";
        let loose = tree.join(".git/refs/heads").join(b);
        branch(&tree, b, &sha('b'));
        put(
            &tree.join(".git/packed-refs"),
            &format!("# pack-refs with: peeled\n{} refs/heads/{b}\n", sha('b')),
        );
        assert_eq!(delete_branch(&tree, b, &sha('b')), Err(WHY_PACKED));
        assert!(loose.exists(), "reason: packed_deleted");
        std::fs::remove_file(tree.join(".git/packed-refs")).expect("rm");
        assert_eq!(delete_branch(&tree, b, &sha('c')), Err(WHY_HEAD_MOVED));
        assert!(loose.exists(), "reason: moved_deleted");
        assert_eq!(delete_branch(&tree, b, &sha('b')), Ok(()));
        assert!(!loose.exists());
        assert!(tree.join(".git/refs/heads/seat/t1-1212").exists());
    }

    fn trash(root: &Path) -> PathBuf {
        let t = root.join("home/state/disk-clean/trash");
        std::fs::create_dir_all(&t).expect("trash");
        t
    }

    // DAC-9 (afb95 L1 L2, r2 N1): a file goes under aibd's name, from the open folder down,
    // and nothing is ever replaced
    #[test]
    fn a_file_goes_to_the_trash_under_aibds_name_and_never_replaces() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let t = trash(&root);
        let odd = if cfg!(windows) {
            "a name with .. and 字"
        } else {
            "a\nname with .. and 字"
        };
        put(&tree.join(odd), "left");
        let name = trash_name(1_800_000_000, "i1", 1);
        assert_eq!(name, "1800000000-flow-i1-1");
        let (size, hash) = to_trash(&tree, odd, &t, &name, "{}").expect("moved");
        assert_eq!(size, 4);
        assert_eq!(hash.len(), 64);
        assert!(!tree.join(odd).exists());
        let moved = std::fs::read_to_string(t.join(&name).join("moved")).expect("in trash");
        assert_eq!(moved, "left");
        assert!(t.join(&name).join("item.json").exists());
        put(&tree.join("b.txt"), "second");
        let again = to_trash(&tree, "b.txt", &t, &name, "{}");
        assert_eq!(again, Err(WHY_MOVE_FAILED), "reason: an_item_replaced");
        assert!(tree.join("b.txt").exists());
        assert_eq!(
            to_trash(&tree, "../x", &t, "1-flow-i1-2", "{}"),
            Err(WHY_LINK_ABOVE)
        );
        let long = "n".repeat(300);
        assert!(to_trash(&tree, &long, &t, "1-flow-i1-3", "{}").is_err());
    }

    // DAC-10 (afb95 L1): a link on the way moves nothing and reads nothing past it
    #[test]
    fn a_link_on_the_way_moves_nothing() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let t = trash(&root);
        put(&root.join("outside/f.txt"), "not the seat's");
        link_dir(&root.join("outside"), &tree.join("sub")).expect("link");
        let got = to_trash(&tree, "sub/f.txt", &t, "1-flow-i1-1", "{}");
        assert_eq!(got, Err(WHY_LINK_ABOVE));
        assert!(
            root.join("outside/f.txt").exists(),
            "reason: followed_a_link"
        );
        assert!(!t.join("1-flow-i1-1").exists());
    }

    // DAC-11 (§3 救回, afb95 L1, r2 N1): back where it was, never over a file there; the way a
    // link: at the copy's top
    #[test]
    fn a_restore_never_replaces_and_goes_to_the_top_past_a_link() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let t = trash(&root);
        put(&tree.join("b.txt"), "mine");
        to_trash(&tree, "b.txt", &t, "1-flow-i1-1", "{}").expect("moved");
        put(&tree.join("b.txt"), "new since");
        let back = restore(&tree, "b.txt", &t, "1-flow-i1-1").expect("back");
        assert_eq!(back, "b.txt.restored-1");
        let now = std::fs::read_to_string(tree.join("b.txt")).expect("read");
        assert_eq!(now, "new since", "reason: replaced");
        assert!(!t.join("1-flow-i1-1").exists());
        put(&tree.join("c/d.txt"), "deep");
        to_trash(&tree, "c/d.txt", &t, "1-flow-i1-2", "{}").expect("moved");
        std::fs::remove_dir(tree.join("c")).expect("rmdir");
        std::fs::create_dir_all(root.join("outside")).expect("outside");
        link_dir(&root.join("outside"), &tree.join("c")).expect("link");
        let top = restore(&tree, "c/d.txt", &t, "1-flow-i1-2").expect("top");
        assert_eq!(top, "d.txt.restored-1");
        assert!(tree.join("d.txt.restored-1").exists());
        assert!(
            !root.join("outside/d.txt").exists(),
            "reason: followed_a_link"
        );
    }

    /// A list of `tree` with `names` as files to clean, filed for `i1`.
    fn filed(db: &FlowDb, tree: &Path, id: &str, names: &[&str]) -> CleanListRow {
        let entries: Vec<Left> = names
            .iter()
            .map(|n| Left {
                kind: "file".to_owned(),
                name: (*n).to_owned(),
                bytes: 4,
                sha: None,
                mark: SEEN.to_owned(),
                can: true,
                why: None,
                said: None,
            })
            .collect();
        let (root_dev, root_ino) = crate::dev_flow_clean::root_id(tree).expect("root id");
        let row = CleanListRow {
            id: id.to_owned(),
            seat: "t1".to_owned(),
            root: tree.to_string_lossy().into_owned(),
            root_dev,
            root_ino,
            entries: serde_json::to_string(&entries).expect("entries"),
            at_ms: 1_800_000_000_000,
            at: "2027-01-15T08:00:00.000Z".to_owned(),
        };
        db.add_clean_list(row.clone()).expect("list");
        db.add_after_mark(a_mark(id, MARK_LISTED)).expect("mark");
        row
    }

    fn a_mark(list: &str, kind: &str) -> AfterMarkRow {
        AfterMarkRow {
            id: format!("dfam_{kind}_{list}"),
            item: "i1".to_owned(),
            kind: kind.to_owned(),
            r#ref: list.to_owned(),
            at_ms: 1_800_000_000_000,
            at: "2027-01-15T08:00:00.000Z".to_owned(),
        }
    }

    /// The hands on one copy; `at_procs` runs when the programs are read, which is after the
    /// confirm's own checks and before anything moves.
    fn hands_on(root: &Path, tree: &Path, at_procs: Arc<dyn Fn() + Send + Sync>) -> Hands {
        let (one, all) = (tree.to_owned(), tree.to_owned());
        Hands {
            copy_of: Arc::new(move |_| Ok(Some(one.clone()))),
            copies: Arc::new(move || Ok(vec![all.clone()])),
            procs: Arc::new(move || {
                at_procs();
                Some(Vec::new())
            }),
            author: Arc::new(fake()),
            trash: trash(root),
            wall: Arc::new(|| 1_800_000_001_000),
            event: Arc::new(|_, _, _| {}),
        }
    }

    fn flow_file(root: &Path) -> Arc<FlowDb> {
        crate::dev_flow::open_at(&root.join("dev-flow.sqlite")).expect("flow file")
    }

    // DAC-15 (afb95 L1, aeb5c L2, R25): a confirm whose rows are not written leaves every file
    // where it was; one whose rows are written leaves them in the trash, each with its row
    #[test]
    fn a_confirm_not_written_puts_its_files_back() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let db = flow_file(&root);
        put(&tree.join("a.txt"), "aaaa");
        put(&tree.join("sub/b.txt"), "bbbb");
        let names = ["a.txt", "sub/b.txt"];
        let list = filed(&db, &tree, "dfal_00000001", &names);
        // the same list confirmed by another hand between the check and the write
        let other = Arc::clone(&db);
        let h = hands_on(
            &root,
            &tree,
            Arc::new(move || {
                let w = AfterConfirm {
                    files: Vec::new(),
                    branches: Vec::new(),
                    cleanups: Vec::new(),
                    mark: a_mark("dfal_00000001", MARK_CONFIRMED),
                };
                assert!(other.after_confirm("dfal_00000001", w).expect("other"));
            }),
        );
        assert!(confirm(&db, &h, &list).is_err(), "reason: confirmed_twice");
        for (n, text) in [("a.txt", "aaaa"), ("sub/b.txt", "bbbb")] {
            let now = std::fs::read_to_string(tree.join(n)).unwrap_or_default();
            assert_eq!(now, text, "reason: left_in_the_trash {n}");
        }
        let left = std::fs::read_dir(&h.trash).expect("trash").count();
        assert_eq!(left, 0, "reason: an_item_left");

        let list = filed(&db, &tree, "dfal_00000002", &names);
        let h = hands_on(&root, &tree, Arc::new(|| {}));
        assert!(confirm(&db, &h, &list).is_ok());
        assert!(!tree.join("a.txt").exists(), "reason: put_back_though_kept");
        let (files, _) = db.trash_waiting().expect("waiting");
        assert_eq!(files.len(), 2);
    }

    // DAC-16 (afb95 N3): a file is put back into the copy it came from, never one made anew
    #[test]
    fn a_file_is_not_put_back_into_another_copy() {
        let (_d, root) = here();
        let tree = copy(&root, "t1", &[]);
        let db = flow_file(&root);
        put(&tree.join("a.txt"), "aaaa");
        let list = filed(&db, &tree, "dfal_00000003", &["a.txt"]);
        let h = hands_on(&root, &tree, Arc::new(|| {}));
        assert!(confirm(&db, &h, &list).is_ok());
        let (files, _) = db.trash_waiting().expect("waiting");
        let id = files.first().expect("a row").id.clone();
        // the old one kept beside, so the new one has another inode
        std::fs::rename(&tree, root.join("old")).expect("aside");
        std::fs::create_dir_all(&tree).expect("anew");
        assert!(restore_one(&db, &h, &id).is_err(), "reason: another_copy");
        assert!(!tree.join("a.txt").exists());
        std::fs::remove_dir(&tree).expect("rmdir");
        std::fs::rename(root.join("old"), &tree).expect("again");
        assert!(restore_one(&db, &h, &id).is_ok());
        assert!(tree.join("a.txt").exists());
    }

    // DAC-17 (afb95 N1): a tracked file under another case, or a name with a combining mark,
    // is not cleaned
    #[test]
    fn a_tracked_name_written_another_way_is_not_cleaned() {
        let known = Known::of(["src/Foo.txt".to_owned()].into());
        assert_eq!(tracked_as(&known, "src/Foo.txt"), Some(WHY_TRACKED));
        assert_eq!(
            tracked_as(&known, "src/foo.txt"),
            Some(WHY_TRACKED),
            "reason: another_case"
        );
        assert_eq!(
            tracked_as(&known, "cafe\u{301}.txt"),
            Some(WHY_CANNOT_CHECK),
            "reason: a_combining_mark"
        );
        assert_eq!(tracked_as(&known, "src/new 字.txt"), None);
    }

    // DAC-14 (R2, R15, R16, R24): the page reads on the after-merge events only, confirms in two
    // steps through 3.4's act, and shows AI 說的 as text
    #[test]
    fn the_page_reads_on_events_and_confirms_in_two_steps() {
        let js = include_str!("../../../apps/web/dist/dev-flow-afterclean.js");
        let html = include_str!("../../../apps/web/dist/dev-flow.html");
        assert!(html.contains("<script src=\"dev-flow-afterclean.js\" defer></script>"));
        for poll in [
            "setInterval",
            "setTimeout",
            "Date.now()",
            "window.confirm",
            "innerHTML",
        ] {
            assert!(!js.contains(poll), "reason: page_polls_or_confirms {poll}");
        }
        let prefix = AFTERCLEAN_DUE.trim_end_matches("due");
        assert_eq!(prefix, AFTERCLEAN_CHANGED.trim_end_matches("changed"));
        assert!(
            js.contains(&format!("const EV_PREFIX = '{prefix}';")),
            "reason: event_name"
        );
        assert!(js.contains("{ type: 'dev_flow_cleanup_confirm', list_id: l.list_id }"));
        assert!(
            js.contains("else if (S.sure === l.list_id) {"),
            "reason: one_step_confirm"
        );
        assert!(
            js.contains("fill(W.said, { text: e.said })"),
            "reason: ai_said_not_text"
        );
    }

    // DAC-12 (§0, R34): git runs in the author's repository only, after repo_safe; never a
    // process of its own in a copy
    #[test]
    fn git_runs_only_in_the_author_repository() {
        let src = include_str!("dev_flow_afterclean.rs");
        let body = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
        assert!(
            !body.contains(concat!("Command", "::new")),
            "reason: own_process"
        );
        let calls = body.matches("crate::seat_worktree::git(").count()
            + body.matches("crate::seat_worktree::git_code(").count();
        let on_base = body
            .matches("crate::seat_worktree::git(base, &self.hooks")
            .count()
            + body
                .matches("crate::seat_worktree::git_code(base, &self.hooks")
                .count();
        assert_eq!(calls, 4, "reason: git_calls_counted");
        assert_eq!(on_base, calls, "reason: git_not_in_the_author_repository");
        let safe = body
            .matches("crate::seat_worktree::repo_safe(base)?;")
            .count();
        assert_eq!(safe, 3, "reason: repo_safe_not_each_time");
    }
}
