//! AI Dev Flow 6.2.2, 一鍵退回 with the whole thing kept first (FLOW 乙段 6.2 做法 r2 §2; afb95
//! r1/r2, aeb5c r1/r2, 18992 r1/r2). Names: the **author's repository** is the one the writer's
//! copy came off ([`crate::seat_worktree::base_of`]), its **folder** the one it works in; **B**
//! the task's first claim head, **H** the done head its 驗收 對 bound, **C** the author's head
//! now (the branch 3.1 合回 merged into).
//!
//! - `dev_flow_rollback {item, dry_run, list_sha256?, b?, h?, c?, ticket?, idem_key}` (the
//!   page): `dry_run` lists what goes back (`rev-list B..H`, the files between B and H, the
//!   tasks that need it to look again, what cannot be undone: none in this flow) and its
//!   SHA-256; nothing is locked. The send names that list's SHA-256 and the three heads: aibd
//!   makes the list again (another: 409 `list_changed`, the list now) and asks the owner's
//!   window (`dev_flow.rollback`, R24; it binds the list's SHA-256 and B, H, C). 等你 never
//!   stands for it (afb95 N1).
//! - Approved: the project is locked ([`FlowDb::begin_rollback`]: no ticket, no seat named, no
//!   merge back until it ends), AIB's own sessions in the author's folder are stopped (R12);
//!   a program AIB cannot name still there: not rolled back. Then, in the author's repository
//!   only, [`repo_safe`] before every git: the tracked files clean (else 等你, never a stash or
//!   a reset, aeb5c M1); **留底**: aibd reads the folder as files itself (no link followed, a
//!   link kept as a link, plain files only, 20 MiB a file, 1 GiB, 20 000 files), each written
//!   with `hash-object -w --no-filters --stdin`, a temporary index in aibd's own folder
//!   (removed on every path, afb95 N2), `commit-tree -p C` as AIB, kept as
//!   `…/snapshot/<n>`. Any of it failing: not rolled back.
//! - **The new version that undoes it**: `merge-tree --write-tree --merge-base=H C B` (a
//!   conflict: nothing changed, the files named in 等你), `commit-tree -p C` (R; history is
//!   never rewritten), kept as `…/rollback/<n>`. Before it is applied (18992 L1): the head is
//!   still C, the tracked files still clean, every file kept unchanged since (size, time,
//!   inode), and no path R changes that C does not track has anything there (an ignored file
//!   `merge --ff-only` would overwrite silently: 等你 with the names). Applied with
//!   `merge --ff-only R` in the author's folder; never reset, clean or stash. No seat's copy is
//!   changed. Pushed never: R goes to main by a pull request (R4), and no kept head is ever
//!   pushed (afb95 N1, sent_trail).
//! - `dev_flow_rollback_undo {rollback, …}`: the same, from a rollback done: base R, theirs
//!   the C it was made on (`dev_flow.rollback_undo`).
//! - `dev_flow_snapshot_restore {rollback, idem_key}`: a snapshot's files written as plain
//!   files into a new folder of aibd's (`dev-flow/restore/<item>-<n>/`; there already: 409;
//!   each file `create_new`, a name met twice stops; a link written as `<name>.link`); no ref,
//!   nothing in the author's folder; the page shows S for a branch made by hand (18992 N1).
//! - `GET /api/v1/dev-flow/projects/{id}/rollbacks`: every rollback and its end.
//! - git 2.40 or later (`merge-tree --merge-base`); older: 409 `git_too_old` (R25).
//! - aibd started again with a rollback that has no end ([`start`]): the last fast-forward had
//!   been applied (R kept, made on C, and in the head): ended `done` with its R, so it is undone
//!   like any other (aeb5c 6.2 L1); else `interrupted`. Either way with its snapshot when one
//!   was kept. The author's folder not read: `interrupted`, with nothing said of it.
//! - A task whose head is not in the author's head (accepted, not merged back): 409
//!   `not_merged_back`, nothing to take back (aeb5c 6.2 L3).

use crate::api::AppState;
use crate::dev_flow::{body_sha, gate, journal_new, not_finished, opened, plugin_on, read_failed};
use crate::dev_flow::{Opened, Refused};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, item_of, kept_text, key_of, parse, refusal_of, replayed, said,
    window_said, with_request_id, AibdWindow, Fresh, OwnerWindow, Said, WindowSaid, VERDICT_OK,
};
use crate::dev_flow_folder::same_folder;
use crate::owner_ok::Ask;
use crate::seat_worktree::{
    self as wt, base_of, git, git_bytes, git_code, git_in, keep_head, repo_safe, FlowHead,
    AIB_MAIL, AIB_NAME, FLOW_REF,
};
use aib_approve::category::Category;
use aib_store::flow::{
    sha256_hex, FlowDb, FlowRefused, FlowTable, ItemRow, NewRollback, ReqKey, RollbackEndRow,
    RollbackRow, TicketKind, Wrote, ROLLBACK_DONE, ROLLBACK_INTERRUPTED, ROLLBACK_STOPPED,
    WAIT_ROLLBACK,
};
use aib_store::Store;
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// 一鍵退回 (dry_run: the list only).
pub const ROLLBACK: &str = "dev_flow_rollback";
/// 取消退回.
pub const ROLLBACK_UNDO: &str = "dev_flow_rollback_undo";
/// 取回留底成檔案.
pub const SNAPSHOT_RESTORE: &str = "dev_flow_snapshot_restore";
/// The owner check's operations (on [`crate::owner_ok::WIRED`]).
pub const OP_ROLLBACK: &str = "dev_flow.rollback";
pub const OP_ROLLBACK_UNDO: &str = "dev_flow.rollback_undo";

pub const ROLLBACK_ID_PREFIX: &str = "dfj_";
/// 留底's limits (afb95 L1): a file, all of them, how many.
pub const FILE_MAX: u64 = 20 << 20;
pub const TOTAL_MAX: u64 = 1 << 30;
pub const FILES_MAX: usize = 20_000;
/// The most names a stop says.
pub const NAMES_SHOWN: usize = 50;
/// git with `merge-tree --write-tree --merge-base`.
pub const GIT_MIN: (u32, u32) = (2, 40);
/// The window's object: the item's name cut to this.
pub const OBJECT_NAME_SHOWN: usize = 20;
/// Who stopped the sessions (the log's word).
pub const STOPPED_BY: &str = "dev_flow_rollback";

const ROLLBACK_WORDS: &str = "退回";
const UNDO_WORDS: &str = "取消退回";

// ---- why a rollback does not go on ----

/// Why the rollback stopped (each one leaves the author's folder as it was).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Halt {
    /// The author's repository is not one aibd runs git in.
    Unsafe(String),
    /// Tracked files not committed (aeb5c M1): never stashed, reset or saved for the person.
    Dirty(Vec<String>),
    /// A program AIB did not start works in the folder, or a session would not stop.
    Busy(Vec<String>),
    /// 留底 over a limit: which, and the file.
    Limit(&'static str, String),
    /// A file of the folder not read.
    Unreadable(String),
    /// git said no.
    Git(String),
    /// The undo meets later work on these files.
    Conflict(Vec<String>),
    /// The author's head is not the one listed.
    HeadMoved { want: String, now: String },
    /// Files changed since they were kept.
    Changed(Vec<String>),
    /// A path R brings has something there C does not track (18992 L1).
    WouldOverwrite(Vec<String>),
    /// `merge --ff-only` refused.
    NotFastForward(String),
}

impl Halt {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Halt::Unsafe(_) => "repo_unsafe",
            Halt::Dirty(_) => "author_dirty",
            Halt::Busy(_) => "author_busy",
            Halt::Limit(..) => "snapshot_limit",
            Halt::Unreadable(_) => "snapshot_unreadable",
            Halt::Git(_) => "git_failed",
            Halt::Conflict(_) => "rollback_conflict",
            Halt::HeadMoved { .. } => "head_moved",
            Halt::Changed(_) => "files_changed",
            Halt::WouldOverwrite(_) => "would_overwrite",
            Halt::NotFastForward(_) => "not_fast_forward",
        }
    }

    fn json(&self) -> Value {
        let names = |v: &[String]| v.iter().take(NAMES_SHOWN).cloned().collect::<Vec<_>>();
        let detail = match self {
            Halt::Unsafe(w) | Halt::Unreadable(w) | Halt::Git(w) | Halt::NotFastForward(w) => {
                json!({ "why": w })
            }
            Halt::Dirty(v)
            | Halt::Busy(v)
            | Halt::Conflict(v)
            | Halt::Changed(v)
            | Halt::WouldOverwrite(v) => {
                json!({ "files": names(v), "more": v.len() > NAMES_SHOWN })
            }
            Halt::Limit(which, file) => json!({ "limit": which, "file": file }),
            Halt::HeadMoved { want, now } => json!({ "want": want, "now": now }),
        };
        json!({ "code": self.code(), "detail": detail })
    }
}

fn git_halt(e: String) -> Halt {
    Halt::Git(e)
}

fn safe(base: &Path) -> Result<(), Halt> {
    repo_safe(base).map_err(Halt::Unsafe)
}

fn full_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn nul_split(out: &str) -> Vec<String> {
    out.split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

// ---- what goes back ----

/// The list the person confirms: `y..x` taken back from `c` (a rollback: y = B, x = H; its
/// undo: y = the C it was made on, x = R).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) y: String,
    pub(crate) x: String,
    pub(crate) c: String,
    pub(crate) commits: Vec<String>,
    pub(crate) files: Vec<String>,
    pub(crate) recheck: Vec<String>,
}

impl Listing {
    pub(crate) fn json(&self) -> Value {
        json!({
            "b": self.y,
            "h": self.x,
            "c": self.c,
            "commits": self.commits,
            "files": self.files,
            "recheck": self.recheck,
            // 退不回的: nothing of this flow writes a database, publishes, sends or pays
            "cannot_undo": [],
        })
    }

    pub(crate) fn sha256(&self) -> String {
        sha256_hex(&self.json().to_string())
    }
}

/// The author's head now (after [`repo_safe`]).
pub(crate) fn head_of(base: &Path, hooks: &Path) -> Result<String, Halt> {
    safe(base)?;
    git(base, hooks, &["rev-parse", "--verify", "HEAD"]).map_err(git_halt)
}

/// The list of `y..x` in the author's repository, with `c` its head now.
pub(crate) fn listing(
    base: &Path,
    hooks: &Path,
    y: &str,
    x: &str,
    recheck: Vec<String>,
) -> Result<Listing, Halt> {
    if !full_sha(y) || !full_sha(x) {
        return Err(Halt::Git("a head is not 40 lower-case hex".to_owned()));
    }
    let c = head_of(base, hooks)?;
    safe(base)?;
    let range = format!("{y}..{x}");
    let commits = git(base, hooks, &["rev-list", &range]).map_err(git_halt)?;
    let commits: Vec<String> = commits.lines().map(str::to_owned).collect();
    safe(base)?;
    let diff = [
        "diff",
        "--no-renames",
        "--no-ext-diff",
        "--name-only",
        "-z",
        y,
        x,
    ];
    let files = wt::names_z(base, hooks, &diff).map_err(git_halt)?;
    Ok(Listing {
        y: y.to_owned(),
        x: x.to_owned(),
        c,
        commits,
        files,
        recheck,
    })
}

/// git's version is at least [`GIT_MIN`].
pub(crate) fn git_new_enough(base: &Path, hooks: &Path) -> bool {
    wt::git_at_least(base, hooks, GIT_MIN)
}

// ---- 留底 ----

/// What a file kept looked like (size, modified, inode or on Windows its file id): it is
/// compared before R is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Print {
    len: u64,
    modified: Option<std::time::SystemTime>,
    ino: u128,
}

/// `full` as `m` says it is; on Windows its id is read from the file itself (0: not read, a
/// link).
fn print_of(full: &Path, m: &std::fs::Metadata) -> Print {
    #[cfg(unix)]
    let ino = {
        let _ = full;
        u128::from(std::os::unix::fs::MetadataExt::ino(m))
    };
    #[cfg(windows)]
    let ino = aib_sys::fileid::of(full, false).map_or(0, |f| f.id);
    Print {
        len: m.len(),
        modified: m.modified().ok(),
        ino,
    }
}

/// The snapshot made: S, each file's print, what was not kept (neither a file nor a link).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snap {
    pub(crate) sha: String,
    pub(crate) prints: Vec<(String, Print)>,
    pub(crate) skipped: Vec<String>,
}

/// One entry of the temporary index.
struct Entry {
    mode: &'static str,
    sha: String,
    path: String,
}

/// The temporary index: removed when it goes out of scope, whatever happened (afb95 N2).
struct TempIndex(PathBuf);

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The tracked files with changes not committed (`status --porcelain --untracked-files=no`), each
/// by the name it has: `--null`, so one with a space or not in ASCII is not put in quotes (aeb5c).
pub(crate) fn dirty(base: &Path, hooks: &Path) -> Result<Vec<String>, Halt> {
    safe(base)?;
    // aeb5c 6.2 N3: never rewrites the author's index to refresh what it knows of the files
    let args = [
        "--no-optional-locks",
        "status",
        "--porcelain",
        "--null",
        "--no-renames",
        "--untracked-files=no",
        wt::NOT_INSIDE,
    ];
    let out = git_bytes(base, hooks, &args).map_err(git_halt)?;
    let out = String::from_utf8_lossy(&out);
    // two letters of its state, a space, the name
    let name = |l: &str| l.get(3..).map(str::to_owned);
    Ok(out.split('\0').filter_map(name).collect())
}

/// A path as git lists it, inside the folder: no `..`, not absolute, no empty part; on Windows
/// each part names itself only (no stream, no drive).
fn rel_ok(rel: &str) -> bool {
    let p = Path::new(rel);
    !rel.is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && (!cfg!(windows) || rel.split('/').all(aib_sys::winhold::name_ok))
}

/// Each folder above `rel` is a real folder, not a link (nothing is read through a link).
fn parents_real(base: &Path, rel: &str) -> bool {
    let mut at = base.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
            _ => return false,
        }
    }
    true
}

#[cfg(unix)]
fn link_bytes(target: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    target.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn link_bytes(target: &Path) -> Vec<u8> {
    target.to_string_lossy().replace('\\', "/").into_bytes()
}

#[cfg(unix)]
fn mode_of(m: &std::fs::Metadata) -> &'static str {
    use std::os::unix::fs::PermissionsExt;
    if m.permissions().mode() & 0o111 != 0 {
        "100755"
    } else {
        "100644"
    }
}

/// The modes the index holds (`ls-files -s -z`: `<mode> <sha> <stage>\t<path>`): Windows keeps
/// no executable bit on a file, and may check a link out as a plain file with its target in it,
/// so a file kept there takes its mode from here (a file not tracked is `100644`).
#[cfg(any(windows, test))]
fn index_modes(out: &str) -> std::collections::BTreeMap<String, &'static str> {
    nul_split(out)
        .into_iter()
        .filter_map(|l| {
            let (head, rel) = l.split_once('\t')?;
            let mode = match head.split(' ').next()? {
                "100755" => "100755",
                "120000" => "120000",
                _ => "100644",
            };
            Some((rel.to_owned(), mode))
        })
        .collect()
}

/// One plain file read without following a link (the handle's own kind and size), at most
/// [`FILE_MAX`].
fn read_plain(full: &Path, rel: &str) -> Result<(Vec<u8>, std::fs::Metadata), Halt> {
    let f = crate::send_back::open_nofollow(full)
        .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
    let m = f
        .metadata()
        .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
    if !m.is_file() {
        return Err(Halt::Unreadable(format!("{rel}: not a plain file")));
    }
    if m.len() > FILE_MAX {
        return Err(Halt::Limit("file", rel.to_owned()));
    }
    let mut bytes = Vec::new();
    f.take(FILE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
    if bytes.len() as u64 > FILE_MAX {
        return Err(Halt::Limit("file", rel.to_owned()));
    }
    Ok((bytes, m))
}

/// 留底 (§2.3): the folder's tracked and not-ignored files as aibd reads them, written into the
/// author's repository as objects and a commit on C, kept as `…/snapshot/<n>`. The folder, its
/// index and its refs are not touched; the temporary index is removed on every path.
pub(crate) fn snapshot(
    base: &Path,
    hooks: &Path,
    index_dir: &Path,
    item: &str,
    n: u16,
    c: &str,
) -> Result<Snap, Halt> {
    let changed = dirty(base, hooks)?;
    if !changed.is_empty() {
        return Err(Halt::Dirty(changed));
    }
    safe(base)?;
    let ls = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let listed = wt::names_z(base, hooks, &ls).map_err(git_halt)?;
    let listed: BTreeSet<String> = listed.into_iter().collect();
    if listed.len() > FILES_MAX {
        return Err(Halt::Limit("files", listed.len().to_string()));
    }
    #[cfg(windows)]
    let modes = {
        safe(base)?;
        let ls = ["ls-files", "-s", "-z"];
        index_modes(&git(base, hooks, &ls).map_err(git_halt)?)
    };
    let mut entries: Vec<Entry> = Vec::new();
    let mut prints = Vec::new();
    let mut skipped = Vec::new();
    let mut total: u64 = 0;
    for rel in &listed {
        if !rel_ok(rel) || !parents_real(base, rel) {
            return Err(Halt::Unreadable(format!(
                "{rel}: not a path inside the folder"
            )));
        }
        let full = base.join(rel);
        let m = std::fs::symlink_metadata(&full)
            .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
        let (mode, bytes, m) = if m.file_type().is_symlink() {
            // afb95 L1: a link is kept as itself, never followed
            let target =
                std::fs::read_link(&full).map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
            ("120000", link_bytes(&target), m)
        } else if m.is_file() {
            let (bytes, m) = read_plain(&full, rel)?;
            #[cfg(unix)]
            let mode = mode_of(&m);
            #[cfg(windows)]
            let mode = modes.get(rel).copied().unwrap_or("100644");
            (mode, bytes, m)
        } else {
            skipped.push(rel.clone());
            continue;
        };
        total = total.saturating_add(bytes.len() as u64);
        if total > TOTAL_MAX {
            return Err(Halt::Limit("total", rel.clone()));
        }
        safe(base)?;
        // aeb5c N1: the bytes on stdin, git reads no file of the folder, and no filter runs
        let hash = ["hash-object", "-w", "--no-filters", "--stdin"];
        let sha = git_in(base, hooks, &hash, Some(&bytes), None).map_err(git_halt)?;
        prints.push((rel.clone(), print_of(&full, &m)));
        entries.push(Entry {
            mode,
            sha,
            path: rel.clone(),
        });
    }
    std::fs::create_dir_all(index_dir).map_err(|e| Halt::Git(format!("index folder: {e}")))?;
    let index = TempIndex(index_dir.join(format!("{item}-{n}.index")));
    let _ = std::fs::remove_file(&index.0);
    let mut info = Vec::new();
    for e in &entries {
        info.extend_from_slice(format!("{} {}\t{}\0", e.mode, e.sha, e.path).as_bytes());
    }
    safe(base)?;
    let update = ["update-index", "-z", "--index-info"];
    git_in(base, hooks, &update, Some(&info), Some(&index.0)).map_err(git_halt)?;
    safe(base)?;
    let tree = git_in(base, hooks, &["write-tree"], None, Some(&index.0)).map_err(git_halt)?;
    let msg = format!("留底 {item} {n}");
    let sha = commit_as_aib(base, hooks, &tree, c, &msg)?;
    let sha = keep_head(base, hooks, item, FlowHead::Snapshot { n, sha })
        .map_err(|e| Halt::Git(format!("{e:?}")))?;
    Ok(Snap {
        sha,
        prints,
        skipped,
    })
}

/// `commit-tree` as AIB (18992 L2: the identity is fixed, a repository with no `user.*` too),
/// never signed, one parent.
fn commit_as_aib(
    base: &Path,
    hooks: &Path,
    tree: &str,
    parent: &str,
    msg: &str,
) -> Result<String, Halt> {
    safe(base)?;
    let name = format!("user.name={AIB_NAME}");
    let mail = format!("user.email={AIB_MAIL}");
    let args = [
        "-c",
        &name,
        "-c",
        &mail,
        "-c",
        "commit.gpgsign=false",
        "commit-tree",
        "--no-gpg-sign",
        "-p",
        parent,
        "-m",
        msg,
        tree,
    ];
    git_in(base, hooks, &args, None, None).map_err(git_halt)
}

// ---- the new version that undoes it, and applying it ----

/// `merge-tree --write-tree -z --name-only --merge-base=x c y`: x's changes against y taken
/// off c. The tree, or the files in conflict (nothing written but objects).
pub(crate) fn undo_tree(base: &Path, hooks: &Path, l: &Listing) -> Result<String, Halt> {
    safe(base)?;
    let merge_base = format!("--merge-base={}", l.x);
    let args = [
        "merge-tree",
        "--write-tree",
        "-z",
        "--name-only",
        &merge_base,
        &l.c,
        &l.y,
    ];
    let (code, out) = git_code(base, hooks, &args).map_err(git_halt)?;
    let mut parts = out.split('\0');
    let tree = parts.next().unwrap_or_default().trim().to_owned();
    match code {
        0 if full_sha(&tree) => Ok(tree),
        1 => {
            let files: Vec<String> = parts
                .take_while(|p| !p.is_empty())
                .map(str::to_owned)
                .collect();
            Err(Halt::Conflict(files))
        }
        _ => Err(Halt::Git(format!("merge-tree ended {code}"))),
    }
}

/// The checks just before R is applied (18992 L1): the head still C, the tracked files still
/// clean, every kept file as it was, and nothing in the way of a path R changes that C does not
/// track.
pub(crate) fn recheck(
    base: &Path,
    hooks: &Path,
    c: &str,
    r: &str,
    prints: &[(String, Print)],
) -> Result<(), Halt> {
    let now = head_of(base, hooks)?;
    if now != c {
        return Err(Halt::HeadMoved {
            want: c.to_owned(),
            now,
        });
    }
    let changed = dirty(base, hooks)?;
    if !changed.is_empty() {
        return Err(Halt::Dirty(changed));
    }
    let moved: Vec<String> = prints
        .iter()
        .filter(|(rel, p)| {
            let full = base.join(rel);
            std::fs::symlink_metadata(&full)
                .map(|m| print_of(&full, &m) != *p)
                .unwrap_or(true)
        })
        .map(|(rel, _)| rel.clone())
        .collect();
    if !moved.is_empty() {
        return Err(Halt::Changed(moved));
    }
    safe(base)?;
    let diff = ["diff-tree", "-r", "-z", "--name-only", "--no-renames", c, r];
    let paths = wt::names_z(base, hooks, &diff).map_err(git_halt)?;
    let in_way = in_way(base, hooks, c, &paths)?;
    if !in_way.is_empty() {
        return Err(Halt::WouldOverwrite(in_way));
    }
    Ok(())
}

/// What the folder `base` has in the way of `paths` that its commit `c` does not track
/// ([`crate::seat_worktree::in_way`]), its settings asked again before each git run.
pub(crate) fn in_way(
    base: &Path,
    hooks: &Path,
    c: &str,
    paths: &[String],
) -> Result<Vec<String>, Halt> {
    let mut in_way = Vec::new();
    for chunk in paths.chunks(200) {
        safe(base)?;
        in_way.extend(wt::in_way(base, hooks, c, chunk).map_err(git_halt)?);
    }
    // one folder above two paths is one
    in_way.sort();
    in_way.dedup();
    Ok(in_way)
}

/// R applied: `merge --ff-only R` in the author's folder (as 3.1 合回 writes it); git refuses
/// anything that is not a fast-forward and nothing changes then. Never reset, clean or stash.
pub(crate) fn apply(base: &Path, hooks: &Path, r: &str) -> Result<(), Halt> {
    safe(base)?;
    let args = [
        "-c",
        "merge.verifySignatures=false",
        "-c",
        "gpg.program=false",
        "merge",
        "--ff-only",
        // what comes between the checks and this: git refuses, where it would write over it
        "--no-overwrite-ignore",
        r,
    ];
    git(base, hooks, &args)
        .map(|_| ())
        .map_err(Halt::NotFastForward)
}

/// What one locked run left: S when kept, R when made, the stop when one came.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Outcome {
    pub(crate) snapshot: Option<String>,
    pub(crate) made: Option<String>,
    pub(crate) skipped: Vec<String>,
    pub(crate) halt: Option<Halt>,
}

/// The rollback itself, once locked and the sessions stopped: 留底, the undo, R, the checks,
/// the fast-forward (§2.3-2.5). `before_apply` runs after the checks are made ready and before
/// they run (a test's way in).
pub(crate) fn run_locked(
    base: &Path,
    hooks: &Path,
    index_dir: &Path,
    item: &str,
    n: u16,
    l: &Listing,
    before_apply: &dyn Fn(),
) -> Outcome {
    let mut out = Outcome::default();
    // a 合回 into the folder is done before its HEAD is read here, or waits for the end of this
    let lock = match crate::seat_worktree::base_lock(base) {
        Ok(l) => l,
        Err(e) => {
            out.halt = Some(Halt::Git(e));
            return out;
        }
    };
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    match head_of(base, hooks) {
        Ok(now) if now == l.c => {}
        Ok(now) => {
            out.halt = Some(Halt::HeadMoved {
                want: l.c.clone(),
                now,
            });
            return out;
        }
        Err(h) => {
            out.halt = Some(h);
            return out;
        }
    }
    let snap = match snapshot(base, hooks, index_dir, item, n, &l.c) {
        Ok(s) => s,
        Err(h) => {
            out.halt = Some(h);
            return out;
        }
    };
    out.snapshot = Some(snap.sha.clone());
    out.skipped = snap.skipped.clone();
    let made = undo_tree(base, hooks, l).and_then(|tree| {
        let msg = format!(
            "退回 {item}:反做 {}..{},共 {} 個 commit",
            short(&l.y),
            short(&l.x),
            l.commits.len()
        );
        let r = commit_as_aib(base, hooks, &tree, &l.c, &msg)?;
        keep_head(base, hooks, item, FlowHead::Rollback { n, sha: r.clone() })
            .map_err(|e| Halt::Git(format!("{e:?}")))?;
        Ok(r)
    });
    let r = match made {
        Ok(r) => r,
        Err(h) => {
            out.halt = Some(h);
            return out;
        }
    };
    out.made = Some(r.clone());
    before_apply();
    let applied =
        recheck(base, hooks, &l.c, &r, &snap.prints).and_then(|()| apply(base, hooks, &r));
    if let Err(h) = applied {
        out.halt = Some(h);
    }
    out
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

// ---- 取回留底 ----

/// What a restore wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Restored {
    pub(crate) folder: PathBuf,
    pub(crate) files: usize,
    pub(crate) links: usize,
    pub(crate) skipped: Vec<String>,
}

/// 取回留底成檔案 (§2.6, 18992 N1, afb95 N2): S's files as plain files under `to` (a folder
/// that must not be there yet); `..` or an absolute name refused, a link written as
/// `<name>.link`, each file made new (a name met twice stops). No ref, nothing in the folder.
pub(crate) fn restore(base: &Path, hooks: &Path, s: &str, to: &Path) -> Result<Restored, Halt> {
    if !full_sha(s) {
        return Err(Halt::Git(
            "the snapshot is not 40 lower-case hex".to_owned(),
        ));
    }
    safe(base)?;
    let listed = git(base, hooks, &["ls-tree", "-r", "-z", "--full-tree", s]).map_err(git_halt)?;
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Halt::Unreadable(e.to_string()))?;
    }
    std::fs::create_dir(to).map_err(|e| Halt::Unreadable(format!("restore folder: {e}")))?;
    let done = restore_into(base, hooks, &listed, to);
    if done.is_err() {
        // the folder is this call's own, made above: half of it left would refuse every next one
        // (`restore_exists`, aeb5c 6.2 N4)
        if let Err(e) = std::fs::remove_dir_all(to) {
            tracing::warn!(error = %e, "dev-flow: a restore not finished was not removed");
        }
    }
    done
}

/// The files of `listed` (`ls-tree -r -z`) written under `to`, which is new and empty.
fn restore_into(base: &Path, hooks: &Path, listed: &str, to: &Path) -> Result<Restored, Halt> {
    let mut done = Restored {
        folder: to.to_path_buf(),
        files: 0,
        links: 0,
        skipped: Vec::new(),
    };
    for line in nul_split(listed) {
        let Some((head, rel)) = line.split_once('\t') else {
            continue;
        };
        let mut f = head.split(' ');
        let (mode, kind, oid) = (f.next(), f.next(), f.next());
        let (Some(mode), Some("blob"), Some(oid)) = (mode, kind, oid) else {
            done.skipped.push(rel.to_owned());
            continue;
        };
        if !rel_ok(rel) || !full_sha(oid) {
            return Err(Halt::Unreadable(format!(
                "{rel}: not a name inside the folder"
            )));
        }
        let link = mode == "120000";
        let name = if link {
            format!("{rel}.link")
        } else {
            rel.to_owned()
        };
        let dest = to.join(&name);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;
        }
        safe(base)?;
        // cat-file blob: the content as kept, no smudge filter
        let bytes = git_bytes(base, hooks, &["cat-file", "blob", oid]).map_err(git_halt)?;
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(|e| Halt::Unreadable(format!("{name}: {e}")))?;
        std::io::Write::write_all(&mut out, &bytes)
            .map_err(|e| Halt::Unreadable(format!("{name}: {e}")))?;
        if link {
            done.links += 1;
        } else {
            done.files += 1;
        }
    }
    Ok(done)
}

// ---- the acts ----

/// Stops AIB's own sessions working in a folder (R12); a program in it AIB did not start
/// stops the rollback.
pub(crate) trait Stopper {
    fn stop_in(&self, base: &Path) -> Result<Vec<String>, Halt>;
}

/// aibd's: its sessions whose folder is the author's or a copy off it; then every running
/// program's paths read (none may be in the folder; not readable: not rolled back, R25).
pub(crate) struct AibdStopper {
    pub(crate) sessions: Arc<crate::sessions::Sessions>,
}

fn under(p: &Path, base: &Path, real: Option<&Path>) -> bool {
    p.starts_with(base) || real.is_some_and(|r| p.starts_with(r))
}

impl Stopper for AibdStopper {
    fn stop_in(&self, base: &Path) -> Result<Vec<String>, Halt> {
        let real = std::fs::canonicalize(base).ok();
        let mut stopped = Vec::new();
        let mut not = Vec::new();
        for s in self.sessions.list() {
            if !matches!(s.state, "pending" | "running") {
                continue;
            }
            let cwd = PathBuf::from(&s.cwd);
            let off_it = base_of(&cwd).is_some_and(|(b, _)| under(&b, base, real.as_deref()));
            if !under(&cwd, base, real.as_deref()) && !off_it {
                continue;
            }
            match self.sessions.stop(&s.id, std::time::Duration::from_secs(5)) {
                Ok(_) => stopped.push(s.seat_id.unwrap_or(s.id)),
                Err(_) => not.push(s.seat_id.unwrap_or(s.id)),
            }
        }
        if !not.is_empty() {
            return Err(Halt::Busy(not));
        }
        let Some(paths) = crate::dev_flow_clean::procs_now() else {
            return Err(Halt::Busy(vec![
                "(the running programs could not be read)".to_owned()
            ]));
        };
        let left: Vec<String> = paths
            .iter()
            // a path shown another way (another letter case, a link, on Windows with `\\?\`)
            // is read as its real path too, as 3.4.4's
            .filter(|p| {
                under(p, base, real.as_deref())
                    || p.canonicalize()
                        .is_ok_and(|r| under(&r, base, real.as_deref()))
            })
            .map(|p| p.display().to_string())
            .collect();
        if !left.is_empty() {
            return Err(Halt::Busy(left));
        }
        Ok(stopped)
    }
}

pub(crate) struct RbCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) window: &'a dyn OwnerWindow,
    pub(crate) stopper: &'a dyn Stopper,
    pub(crate) hooks: PathBuf,
    /// aibd's own folder: `rollback/` (temporary indexes) and `restore/` under it.
    pub(crate) state: PathBuf,
    /// A test's way in just before R is applied.
    pub(crate) before_apply: &'a dyn Fn(),
    /// What is done once the rollback's end is written and its lock gone ([`walk_backfills`]).
    pub(crate) after_end: &'a dyn Fn(),
}

impl RbCx<'_> {
    fn db(&self) -> Result<Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RollbackBody {
    #[serde(rename = "type")]
    _kind: String,
    #[serde(default)]
    item: Option<String>,
    #[serde(default)]
    rollback: Option<String>,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    list_sha256: Option<String>,
    #[serde(default)]
    b: Option<String>,
    #[serde(default)]
    h: Option<String>,
    #[serde(default)]
    c: Option<String>,
    #[serde(default)]
    ticket: Option<String>,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreBody {
    #[serde(rename = "type")]
    _kind: String,
    rollback: String,
    idem_key: String,
}

const ROLLBACK_TAKES: &str = "type, item, dry_run, list_sha256, b, h, c, ticket, idem_key";
const UNDO_TAKES: &str = "type, rollback, dry_run, list_sha256, b, h, c, ticket, idem_key";
const RESTORE_TAKES: &str = "type, rollback, idem_key";

/// What a rollback or its undo works on, read from the file and the author's repository.
struct Target {
    item: ItemRow,
    base: PathBuf,
    /// The rollback undone (its undo only).
    undo_of: Option<String>,
    y: String,
    x: String,
}

fn conflict(code: &'static str, message: &str) -> Said {
    Ok(with_request_id(
        StatusCode::CONFLICT,
        json!({ "code": code, "message": message }),
    ))
}

fn refused_as(r: FlowRefused) -> Said {
    let (status, v) = refusal_of(&r);
    Ok(with_request_id(status, v))
}

/// The done head the item's latest 驗收 對 bound (H), and the writer whose copy it came off.
fn accepted_of(db: &FlowDb, item: &str) -> aib_store::Result<Option<(String, String)>> {
    let tickets = db.tickets_of(item)?;
    let verdict = tickets.iter().rev().find(|t| {
        let v: Value = serde_json::from_str(&t.body).unwrap_or(Value::Null);
        t.kind == TicketKind::Verdict.as_str() && v["verdict"] == VERDICT_OK
    });
    let Some(v) = verdict else {
        return Ok(None);
    };
    let body: Value = serde_json::from_str(&v.body).unwrap_or(Value::Null);
    let Some(done_id) = body["done_ticket"].as_str() else {
        return Ok(None);
    };
    let Some(done) = tickets.iter().find(|t| t.id == done_id) else {
        return Ok(None);
    };
    let check = db.check(&done.id)?;
    let checks = check.as_ref().map(|c| c.checks.as_str());
    let writer = crate::dev_flow_steps::writer_of_done(done, checks);
    Ok(check.and_then(|c| c.head).map(|h| (h, writer)))
}

/// The author's repository of the writer's copy.
fn author_repo(store: &Store, writer: &str) -> Option<PathBuf> {
    let meta = store.seat_meta(writer).ok().flatten()?;
    base_of(Path::new(&meta.cwd)).map(|(b, _)| b)
}

/// The repository the work of `project`, `writer`'s, is in: the folder kept for the project, else
/// the one the writer's copy came off (afb95 0701e3ec3 L3). `at`: as it was then (what a rollback
/// kept stays in the folder it ran in); none: now.
fn work_repo(
    db: &FlowDb,
    store: &Store,
    (project, writer): (&str, &str),
    at: Option<&str>,
) -> aib_store::Result<Option<PathBuf>> {
    let mut kept = db.folders_of(project)?;
    kept.retain(|k| at.is_none_or(|at| k.at.as_str() <= at));
    let kept = kept.pop().map(|k| PathBuf::from(k.folder));
    Ok(kept.or_else(|| author_repo(store, writer)))
}

/// A rollback runs in the repository `base` (aeb5c 6.2 M1): one not ended whose work is in it
/// ([`work_repo`]); one whose repository cannot be told counts (R25).
pub(crate) fn rolling_in(db: &FlowDb, store: &Store, base: &Path) -> aib_store::Result<bool> {
    for r in db.rollbacks_unended()? {
        let writer = accepted_of(db, &r.item)?.map(|(_, w)| w);
        let on = match writer {
            Some(w) => work_repo(db, store, (&r.project, &w), Some(&r.at))?,
            None => None,
        };
        if on.is_none_or(|f| same_folder(&f, base) != Some(false)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether merging the copy `tree` back waits: a rollback runs in the folder it came off. The
/// flow's file not open: no rollback could have begun.
pub(crate) fn holds_merge(store: &Store, tree: &Path) -> aib_store::Result<bool> {
    let (Ok(db), Some((base, _))) = (opened(), base_of(tree)) else {
        return Ok(false);
    };
    rolling_in(&db, store, &base)
}

/// The minor items that need this one (5.1 要先有): they look again after it goes back.
fn needing(db: &FlowDb, item: &ItemRow) -> aib_store::Result<Vec<String>> {
    let Some(view) = db.split_view(&item.project)? else {
        return Ok(Vec::new());
    };
    let mine: Vec<&str> = [Some(item.id.as_str()), item.parent.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    let mut out: Vec<String> = view
        .prereqs
        .iter()
        .filter(|p| p.active && mine.contains(&p.needs.as_str()))
        .map(|p| p.item.clone())
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// A read that failed, as the answer of a step that answers early.
fn rf(e: aib_store::StoreError) -> Said {
    Err(read_failed(e))
}

fn target_of(cx: &RbCx<'_>, db: &FlowDb, b: &RollbackBody, undo: bool) -> Result<Target, Said> {
    if undo {
        let id = b.rollback.as_deref().unwrap_or_default();
        let Some(row) = db.rollback_by_id(id).map_err(rf)? else {
            return Err(conflict("rollback_not_found", "no such rollback"));
        };
        let end = db.rollback_end_by_id(&format!("{id}:end")).map_err(rf)?;
        let made = end
            .filter(|e| e.result == ROLLBACK_DONE)
            .and_then(|e| e.made);
        let Some(r) = made else {
            return Err(conflict(
                "rollback_not_done",
                "only a rollback that was applied is undone",
            ));
        };
        let item = item_of(db, &row.item).map_err(Err)?;
        let base = base_from(cx, db, &item, None)?;
        return Ok(Target {
            item,
            base,
            undo_of: Some(row.id),
            y: row.c,
            x: r,
        });
    }
    let id = b.item.as_deref().unwrap_or_default();
    let item = item_of(db, id).map_err(Err)?;
    let Some(claim) = crate::dev_flow_four::first_claim_head(db, &item.id).map_err(rf)? else {
        return Err(conflict("no_head", "the task has no claim head AIB kept"));
    };
    let Some((done, _)) = accepted_of(db, &item.id).map_err(rf)? else {
        return Err(conflict(
            "not_accepted",
            "only a task whose 驗收 passed is rolled back",
        ));
    };
    let base = base_from(cx, db, &item, None)?;
    Ok(Target {
        item,
        base,
        undo_of: None,
        y: claim,
        x: done,
    })
}

/// [`work_repo`] of the task `item`, accepted.
fn base_from(
    cx: &RbCx<'_>,
    db: &FlowDb,
    item: &ItemRow,
    at: Option<&str>,
) -> Result<PathBuf, Said> {
    let base = match accepted_of(db, &item.id).map_err(rf)? {
        Some((_, w)) => work_repo(db, cx.store, (&item.project, &w), at).map_err(rf)?,
        None => None,
    };
    match base {
        Some(b) => Ok(b),
        None => Err(conflict(
            "no_author_repo",
            "the writer's copy and the author's repository were not found",
        )),
    }
}

fn halt_said(status: StatusCode, h: &Halt) -> Said {
    let mut v = h.json();
    v["message"] = json!("not rolled back; nothing in the author's folder changed");
    Ok(with_request_id(status, v))
}

/// The body's hash without `ticket`: the send with the ticket is the same request.
fn sha_without_ticket(body: &Value) -> String {
    let mut b = body.clone();
    if let Some(o) = b.as_object_mut() {
        o.remove("ticket");
    }
    body_sha(&b)
}

/// What the owner approves: the list whole (its SHA-256 and the three heads) and which run of the
/// item it is (`n`, afb95 6.2 r2 N1): a run that stopped used its yes; the next asks again.
fn rollback_ask(
    project: &str,
    item: &ItemRow,
    l: &Listing,
    undo: Option<&str>,
    n: usize,
    by: &str,
) -> Ask {
    let (op, words) = match undo {
        Some(_) => (OP_ROLLBACK_UNDO, UNDO_WORDS),
        None => (OP_ROLLBACK, ROLLBACK_WORDS),
    };
    let sha = l.sha256();
    let commits = format!(
        "反做 {} 個 commit、動 {} 個檔",
        l.commits.len(),
        l.files.len()
    );
    let list = format!("清單 {}", sha.get(..16).unwrap_or(&sha));
    let name = crate::owner_ok::object_shown(&format!("{project} · {}", item.name));
    let fixed = [words, commits.as_str(), list.as_str()];
    let resource = crate::owner_ok::fixed_then_cut(&fixed, &name, OBJECT_NAME_SHOWN);
    let params = json!({
        "item": item.id,
        "undo_of": undo,
        "n": n,
        "list_sha256": sha,
        "b": l.y,
        "h": l.x,
        "c": l.c,
    });
    Ask {
        category: Category::ProjectRuling,
        operation: op,
        resource,
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by: by.to_owned(),
    }
}

fn window_end(said: &WindowSaid, ask: &Ask, l: &Listing) -> (StatusCode, Value) {
    let no = |status: StatusCode, code: &str, message: &str| {
        (status, json!({ "code": code, "message": message }))
    };
    match said {
        WindowSaid::Asked(t) | WindowSaid::Pending(t) => (
            StatusCode::ACCEPTED,
            json!({
                "ticket": t,
                "operation": ask.operation,
                "object": ask.resource,
                "list": l.json(),
                "list_sha256": l.sha256(),
            }),
        ),
        WindowSaid::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["code"] = json!(why);
            (StatusCode::FORBIDDEN, v)
        }
        WindowSaid::Denied => no(
            StatusCode::FORBIDDEN,
            "denied",
            "the owner said no; nothing changed",
        ),
        WindowSaid::Expired => no(
            StatusCode::FORBIDDEN,
            "expired",
            "the ticket is out of time or not this page's; press again",
        ),
        WindowSaid::ContentChanged => no(
            StatusCode::CONFLICT,
            "list_changed",
            "the list changed since the window was asked; read it again",
        ),
        WindowSaid::Approved => no(StatusCode::OK, "approved", "approved"),
    }
}

pub(crate) fn seen(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(crate::dev_flow_api::idem_conflict()),
    }
}

/// The answer kept under the key (a rollback that ran, either end, is never run again by it).
pub(crate) fn keep(db: &FlowDb, key: ReqKey, status: StatusCode, v: Value) -> Said {
    let w = db
        .keep_answer(key, kept_text(status, &v))
        .map_err(read_failed)?;
    match w {
        Wrote::Replayed(first) => replayed(&first),
        Wrote::New(()) | Wrote::Conflict | Wrote::Refused(_) => Ok(with_request_id(status, v)),
    }
}

fn rollback_json(r: &RollbackRow, end: Option<&RollbackEndRow>) -> Value {
    json!({
        "id": r.id,
        "item": r.item,
        "n": r.n,
        "undo_of": r.undo_of,
        "b": r.b,
        "h": r.h,
        "c": r.c,
        "list_sha256": r.list_sha256,
        "who": r.who,
        "at": r.at,
        "end": end.map(|e| json!({
            "result": e.result,
            "snapshot": e.snapshot,
            "made": e.made,
            "reason": e.reason.as_deref().and_then(|t| serde_json::from_str::<Value>(t).ok()),
            "at": e.at,
        })),
    })
}

fn guard_heads(b: &RollbackBody, l: &Listing) -> bool {
    b.list_sha256.as_deref() == Some(l.sha256().as_str())
        && b.b.as_deref() == Some(l.y.as_str())
        && b.h.as_deref() == Some(l.x.as_str())
        && b.c.as_deref() == Some(l.c.as_str())
}

/// `dev_flow_rollback` and `dev_flow_rollback_undo` (the page; see the module text).
pub(crate) fn rollback_answer(
    cx: &RbCx<'_>,
    who: &str,
    by: &str,
    body: &Value,
    fresh: Fresh,
    undo: bool,
) -> Said {
    let db = cx.db()?;
    let takes = if undo { UNDO_TAKES } else { ROLLBACK_TAKES };
    let b: RollbackBody = parse(body, takes)?;
    check_idem(&b.idem_key)?;
    let named = if undo { &b.rollback } else { &b.item };
    let other = if undo { &b.item } else { &b.rollback };
    let ticket_bad = matches!(&b.ticket, Some(t) if !crate::owner_ok::ticket_ok(t));
    if !named.as_deref().is_some_and(id_ok) || other.is_some() || ticket_bad {
        return Err(bad(
            "invalid_request",
            "item (or rollback for its undo) is an id, ticket a ticket",
        ));
    }
    let key = key_of(
        who,
        b.idem_key.clone(),
        sha_without_ticket(body),
        &fresh.now,
    );
    if !b.dry_run {
        if let Some(first) = seen(&db, &key)? {
            return first;
        }
    }
    let t = match target_of(cx, &db, &b, undo) {
        Ok(t) => t,
        Err(s) => return s,
    };
    if db
        .rollback_running(&t.item.project)
        .map_err(read_failed)?
        .is_some()
    {
        return refused_as(FlowRefused::RollbackRunning);
    }
    if !git_new_enough(&t.base, &cx.hooks) {
        return conflict("git_too_old", "退回 needs git 2.40 or later");
    }
    let recheck = needing(&db, &t.item).map_err(read_failed)?;
    let l = match listing(&t.base, &cx.hooks, &t.y, &t.x, recheck) {
        Ok(l) => l,
        Err(h) => return halt_said(StatusCode::CONFLICT, &h),
    };
    // aeb5c 6.2 L3: what is taken back is in the author's head (its undo: R is)
    if let Err(h) = safe(&t.base) {
        return halt_said(StatusCode::CONFLICT, &h);
    }
    let within = ["merge-base", "--is-ancestor", l.x.as_str(), l.c.as_str()];
    match git_code(&t.base, &cx.hooks, &within) {
        Ok((0, _)) => {}
        Ok((1, _)) => {
            return conflict(
                "not_merged_back",
                "the task's work is not in the author's folder; there is nothing to take back",
            );
        }
        Ok((n, _)) => {
            let h = Halt::Git(format!("merge-base said {n}"));
            return halt_said(StatusCode::CONFLICT, &h);
        }
        Err(e) => return halt_said(StatusCode::CONFLICT, &Halt::Git(e)),
    }
    if b.dry_run {
        let v = json!({ "list": l.json(), "list_sha256": l.sha256() });
        return Ok((StatusCode::OK, v));
    }
    if !guard_heads(&b, &l) {
        let v = json!({
            "code": "list_changed",
            "message": "the list changed since it was read; read it again",
            "list": l.json(),
            "list_sha256": l.sha256(),
        });
        return Ok(with_request_id(StatusCode::CONFLICT, v));
    }
    let project = db
        .project(&t.item.project)
        .map_err(read_failed)?
        .map(|p| p.name)
        .unwrap_or_default();
    let begun = db.rollbacks_of(&t.item.project).map_err(read_failed)?;
    let n = begun.iter().filter(|(r, _)| r.item == t.item.id).count() + 1;
    let ask = rollback_ask(&project, &t.item, &l, t.undo_of.as_deref(), n, by);
    let said = window_said(cx.window, b.ticket.as_deref(), &ask);
    if said != WindowSaid::Approved {
        let (status, v) = window_end(&said, &ask, &l);
        return Ok(with_request_id(status, v));
    }
    let row = NewRollback {
        id: fresh.id,
        project: t.item.project.clone(),
        item: t.item.id.clone(),
        undo_of: t.undo_of.clone(),
        b: l.y.clone(),
        h: l.x.clone(),
        c: l.c.clone(),
        list_sha256: l.sha256(),
        who: by.to_owned(),
        at: fresh.now.clone(),
        nth: i64::try_from(n).ok(),
    };
    let row = match db.begin_rollback(row).map_err(read_failed)? {
        Ok(row) => row,
        // afb95 int6 N3: the window's yes was for the n-th; another began and ended since
        Err(FlowRefused::StepMoved) => {
            return conflict(
                "list_changed",
                "another rollback of this task ran since the window was shown; read it again",
            );
        }
        Err(r) => return refused_as(r),
    };
    journal_new(&db, cx.store, FlowTable::Rollbacks, &row.id);
    // 2.4.5 B: the project may have moved since the window; from the row above on it does not
    let there = match base_from(cx, &db, &t.item, None) {
        Ok(now) if same_folder(&now, &t.base) == Some(true) => Ok(()),
        _ => Err(Halt::Git("the project's folder is another now".to_owned())),
    };
    let out = match there.and_then(|()| cx.stopper.stop_in(&t.base)) {
        Ok(_) => match u16::try_from(row.n) {
            Ok(n) => {
                let index_dir = cx.state.join("rollback");
                run_locked(
                    &t.base,
                    &cx.hooks,
                    &index_dir,
                    &t.item.id,
                    n,
                    &l,
                    cx.before_apply,
                )
            }
            Err(_) => Outcome {
                halt: Some(Halt::Git(
                    "the rollback's number is out of range".to_owned(),
                )),
                ..Outcome::default()
            },
        },
        Err(h) => Outcome {
            halt: Some(h),
            ..Outcome::default()
        },
    };
    let (status, v) = end_with(cx, &db, &t.item, &row, &out);
    (cx.after_end)();
    keep(&db, key, status, v)
}

/// aeb5c int6 L1: a 補審 asked for while the lock held every step had nothing to walk it; the
/// ones still to walk are looked at once the lock is gone.
pub fn walk_backfills() {
    walk_if(plugin_on(), crate::dev_flow_steps::steps().as_deref());
}

/// [`walk_backfills`]; the plugin off: no task is moved and no seat called (aeb5c int7 M1), the
/// 補審 waits for the switch (`Steps::made_again`).
pub(crate) fn walk_if(on: bool, steps: Option<&crate::dev_flow_steps::Steps>) {
    if let (true, Some(s)) = (on, steps) {
        // the calls a rollback took back are made again too, however it answers (afb95 2.4.5 B N2)
        s.made_again();
    }
}

/// The rollback's end written (the lock goes with it), a stop put in 等你, and the answer.
fn end_with(
    cx: &RbCx<'_>,
    db: &FlowDb,
    item: &ItemRow,
    row: &RollbackRow,
    out: &Outcome,
) -> (StatusCode, Value) {
    let now = crate::sessions::now_rfc3339();
    let reason = out.halt.as_ref().map(Halt::json);
    let result = match out.halt {
        None => ROLLBACK_DONE,
        Some(_) => ROLLBACK_STOPPED,
    };
    let end = RollbackEndRow {
        id: format!("{}:end", row.id),
        rollback: row.id.clone(),
        result: result.to_owned(),
        snapshot: out.snapshot.clone(),
        made: out.made.clone(),
        reason: reason.as_ref().map(Value::to_string),
        at: now.clone(),
    };
    let end_id = end.id.clone();
    // aeb5c 6.2 L2: the end and the question it leaves are one write
    let wait = out.halt.as_ref().and_then(|h| {
        let content = json!({
            "rollback": row.id,
            "item": item.id,
            "undo_of": row.undo_of,
            "snapshot": out.snapshot,
            "stop": h.json(),
        });
        let key = format!("{WAIT_ROLLBACK}:{}", row.id);
        crate::dev_flow_four::wait_row(item, WAIT_ROLLBACK, key, &content, None, &now)
            .inspect_err(|e| tracing::warn!(error = %e, "dev-flow: a rollback's stop has no 等你"))
            .ok()
    });
    match db.end_rollback_asking(end, wait) {
        Ok((true, put)) => {
            journal_new(db, cx.store, FlowTable::RollbackEnds, &end_id);
            if let Some((w, true)) = put {
                journal_new(db, cx.store, FlowTable::Waits, &w.id);
            }
        }
        Ok((false, _)) => tracing::warn!(rollback = %row.id, "dev-flow: the rollback had an end"),
        Err(e) => tracing::warn!(error = %e, "dev-flow: the rollback's end not written"),
    }
    if let Some(h) = &out.halt {
        let mut v = h.json();
        v["message"] = json!("not rolled back; it waits for you (等你)");
        v["rollback"] = json!(row.id);
        v["snapshot"] = json!(out.snapshot);
        return (StatusCode::CONFLICT, v);
    }
    let v = json!({
        "rolled_back": true,
        "rollback": row.id,
        "n": row.n,
        "snapshot": out.snapshot,
        "made": out.made,
        "skipped": out.skipped,
    });
    (StatusCode::OK, v)
}

/// `dev_flow_snapshot_restore` (the page): a rollback's snapshot as files in aibd's folder.
pub(crate) fn restore_answer(cx: &RbCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: RestoreBody = parse(body, RESTORE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.rollback) {
        return Err(bad("invalid_request", "rollback is an id"));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(row) = db.rollback_by_id(&b.rollback).map_err(read_failed)? else {
        return conflict("rollback_not_found", "no such rollback");
    };
    let end = db
        .rollback_end_by_id(&format!("{}:end", row.id))
        .map_err(read_failed)?;
    let Some(s) = end.and_then(|e| e.snapshot) else {
        return conflict("no_snapshot", "this rollback kept no snapshot");
    };
    let item = item_of(&db, &row.item)?;
    let base = match base_from(cx, &db, &item, Some(&row.at)) {
        Ok(b) => b,
        Err(s) => return s,
    };
    let to = cx
        .state
        .join("restore")
        .join(format!("{}-{}", row.item, row.n));
    if std::fs::symlink_metadata(&to).is_ok() {
        return conflict(
            "restore_exists",
            "the snapshot was restored to its folder already",
        );
    }
    match restore(&base, &cx.hooks, &s, &to) {
        Ok(r) => {
            let v = json!({
                "folder": r.folder.display().to_string(),
                "snapshot": s,
                "files": r.files,
                "links": r.links,
                "skipped": r.skipped,
            });
            keep(&db, key, StatusCode::OK, v)
        }
        Err(h) => halt_said(StatusCode::CONFLICT, &h),
    }
}

/// `GET /api/v1/dev-flow/projects/{id}/rollbacks`.
fn read_answer(cx: &RbCx<'_>, project: &str) -> Said {
    let db = cx.db()?;
    if db.project(project).map_err(read_failed)?.is_none() {
        return refused_as(FlowRefused::ProjectMissing);
    }
    let all = db.rollbacks_of(project).map_err(read_failed)?;
    let running = db.rollback_running(project).map_err(read_failed)?;
    let list: Vec<Value> = all
        .iter()
        .map(|(r, e)| rollback_json(r, e.as_ref()))
        .collect();
    let v = json!({
        "project": project,
        "rollbacks": list,
        "running": running.map(|r| r.id),
    });
    Ok((StatusCode::OK, v))
}

/// What a run cut short left in the author's repository: its snapshot when kept, and R when it
/// was applied (R kept, made on the rollback's C, in the head now). Read only.
fn left_by(base: &Path, hooks: &Path, r: &RollbackRow) -> (Option<String>, Option<String>) {
    let kept = |word: &str| {
        safe(base).ok()?;
        let name = format!("{FLOW_REF}{}/{word}/{}", r.item, r.n);
        git(base, hooks, &["rev-parse", "--verify", "--quiet", &name])
            .ok()
            .filter(|s| full_sha(s))
    };
    let made = kept("rollback").filter(|made| {
        let parent = format!("{made}^");
        let on_c = git(base, hooks, &["rev-parse", "--verify", "--quiet", &parent]);
        let within = ["merge-base", "--is-ancestor", made.as_str(), "HEAD"];
        on_c.is_ok_and(|p| p == r.c) && git_code(base, hooks, &within).is_ok_and(|(n, _)| n == 0)
    });
    (kept("snapshot"), made)
}

/// The rollbacks a stop left with no end, read before any page or seat may ask for one (afb95
/// int7 L2): one asked after this is running, not left.
pub fn left(db: &FlowDb) -> Vec<RollbackRow> {
    db.rollbacks_unended().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "dev-flow: the rollbacks not read at start");
        Vec::new()
    })
}

/// At start: each rollback of [`left`] is ended (its lock goes with it): `done` when it had been
/// applied, else `interrupted` (see the module text). No other is touched. `after`: once all are
/// ended ([`walk_backfills`]).
pub fn start(db: &FlowDb, store: &Store, hooks: &Path, left: Vec<RollbackRow>, after: &dyn Fn()) {
    for r in left {
        let writer = accepted_of(db, &r.item).ok().flatten().map(|(_, w)| w);
        let (snapshot, made) = writer
            .and_then(|w| work_repo(db, store, (&r.project, &w), Some(&r.at)).ok()?)
            .map_or((None, None), |base| left_by(&base, hooks, &r));
        let result = if made.is_some() {
            ROLLBACK_DONE
        } else {
            ROLLBACK_INTERRUPTED
        };
        let end = RollbackEndRow {
            id: format!("{}:end", r.id),
            rollback: r.id.clone(),
            result: result.to_owned(),
            snapshot,
            made,
            reason: Some(json!({ "code": "aibd_restarted" }).to_string()),
            at: crate::sessions::now_rfc3339(),
        };
        let id = end.id.clone();
        match db.end_rollback(end) {
            Ok(true) => journal_new(db, store, FlowTable::RollbackEnds, &id),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "dev-flow: an interrupted rollback not ended"),
        }
    }
    after();
}

// ---- routing ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollbackAct {
    Rollback,
    Undo,
    Restore,
}

impl RollbackAct {
    pub const ALL: [RollbackAct; 3] = [
        RollbackAct::Rollback,
        RollbackAct::Undo,
        RollbackAct::Restore,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RollbackAct::Rollback => ROLLBACK,
            RollbackAct::Undo => ROLLBACK_UNDO,
            RollbackAct::Restore => SNAPSHOT_RESTORE,
        }
    }

    pub fn of(body: &Value) -> Option<RollbackAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        RollbackAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Every act here is the person's, from the built-in page (R24): a seat's token is 403.
pub fn is_rollback_act(body: &Value) -> bool {
    RollbackAct::of(body).is_some()
}

pub(crate) fn page_answer(
    act: RollbackAct,
    cx: &RbCx<'_>,
    who: &str,
    by: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        RollbackAct::Rollback => rollback_answer(cx, who, by, body, fresh, false),
        RollbackAct::Undo => rollback_answer(cx, who, by, body, fresh, true),
        RollbackAct::Restore => restore_answer(cx, who, body, fresh),
    }
}

fn state_of(st: &AppState) -> PathBuf {
    st.sessions.private_dir().join("dev-flow")
}

async fn with_cx(st: &AppState, f: impl FnOnce(&RbCx<'_>) -> Said + Send + 'static) -> Said {
    let store = st.store.clone();
    let hooks = crate::seats::seat_git_hooks(st.sessions.private_dir());
    let state = state_of(st);
    let stopper = AibdStopper {
        sessions: st.sessions.clone(),
    };
    let got = tokio::task::spawn_blocking(move || {
        let cx = RbCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            window: &AibdWindow,
            stopper: &stopper,
            hooks,
            state,
            before_apply: &|| {},
            after_end: &walk_backfills,
        };
        f(&cx)
    })
    .await;
    got.unwrap_or_else(|_| Err(not_finished()))
}

/// The page's key in `requests` and `by` for the owner's window, as the other acts make them.
pub(crate) fn page_who(page: &crate::pairing::PageAccess) -> Option<(String, String)> {
    let by = format!(
        "page:{}",
        page.digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let key = crate::contacts_api::page_key(&crate::guard::Caller::Page(*page))?;
    Some((key, by))
}

/// A page's act of 一鍵退回.
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some((key, by)) = page_who(&page) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = RollbackAct::of(&body) else {
        return bad("invalid_request", "not an act of 一鍵退回").into_response();
    };
    let Ok(id) = crate::sessions::new_id(ROLLBACK_ID_PREFIX) else {
        return not_finished().into_response();
    };
    let fresh = Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    };
    said(with_cx(&st, move |cx| page_answer(act, cx, &key, &by, &body, fresh)).await)
}

/// `GET /api/v1/dev-flow/projects/{id}/rollbacks`.
pub async fn rollbacks(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if !id_ok(&id) {
        return bad("invalid_request", "project is an id").into_response();
    }
    said(with_cx(&st, move |cx| read_answer(cx, &id)).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner_ok::{Asked, State};
    use aib_store::flow::{
        Filer, NewCheck, NewItem, NewProject, NewTicket, Request, StepRow, StepWrite, TicketExtra,
        RULEBOOK_GENERAL,
    };
    use std::cell::{Cell, RefCell};
    use std::process::Command;

    const ITEM: &str = "dfi_00000000000000aa";

    /// The test's own git, as a person would run it (their identity, never aibd's).
    fn g(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .status()
            .expect("git")
            .success();
        assert!(ok, "git {args:?}");
    }

    struct Repo {
        _d: tempfile::TempDir,
        base: PathBuf,
        hooks: PathBuf,
        state: PathBuf,
    }

    impl Repo {
        fn put(&self, rel: &str, body: &[u8]) {
            let f = self.base.join(rel);
            std::fs::create_dir_all(f.parent().expect("parent")).expect("dir");
            std::fs::write(f, body).expect("write");
        }

        /// The file's text. On Windows aibd's git now writes the person's line ends (r45 CRLF:
        /// core.autocrlf, true in a default Git for Windows), so a checkout there is CRLF, as
        /// the person's own git makes it; the text is compared with LF line ends.
        fn read(&self, rel: &str) -> Option<Vec<u8>> {
            let b = std::fs::read(self.base.join(rel)).ok()?;
            Some(if cfg!(windows) {
                String::from_utf8_lossy(&b)
                    .replace("\r\n", "\n")
                    .into_bytes()
            } else {
                b
            })
        }

        fn commit(&self, msg: &str) -> String {
            g(&self.base, &["add", "-A"]);
            g(&self.base, &["commit", "-q", "-m", msg]);
            self.head()
        }

        fn head(&self) -> String {
            git(&self.base, &self.hooks, &["rev-parse", "HEAD"]).expect("head")
        }

        fn git(&self, args: &[&str]) -> Result<String, String> {
            git(&self.base, &self.hooks, args)
        }

        fn index_dir(&self) -> PathBuf {
            self.state.join("rollback")
        }

        fn run(&self, l: &Listing, n: u16, before: &dyn Fn()) -> Outcome {
            run_locked(
                &self.base,
                &self.hooks,
                &self.index_dir(),
                ITEM,
                n,
                l,
                before,
            )
        }

        fn list(&self, y: &str, x: &str) -> Listing {
            listing(&self.base, &self.hooks, y, x, Vec::new()).expect("listing")
        }
    }

    fn repo() -> Repo {
        let d = tempfile::tempdir().expect("tempdir");
        let base = d.path().join("author");
        let hooks = d.path().join("aibd").join("no-hooks");
        let state = d.path().join("aibd").join("dev-flow");
        std::fs::create_dir_all(&base).expect("base");
        std::fs::create_dir_all(&hooks).expect("hooks");
        g(&base, &["init", "-q"]);
        Repo {
            _d: d,
            base,
            hooks,
            state,
        }
    }

    /// B: the base; H: two commits of the task; C: a later commit of other work; then a file
    /// not tracked and one ignored in the folder. `None` on a git before 2.40.
    fn task() -> Option<(Repo, String, String, String)> {
        let r = repo();
        if !git_new_enough(&r.base, &r.hooks) {
            // aeb5c 6.2 L5: where the checks run, a git too old is a red, not a green that tested
            // nothing
            assert!(
                std::env::var_os("CI").is_none(),
                "reason: git_too_old_to_test"
            );
            eprintln!("git older than 2.40: 退回 is not offered, nothing to test");
            return None;
        }
        r.put(".gitignore", b".env\n");
        r.put("a.txt", b"one\n");
        r.put("c.txt", b"c0\n");
        let b = r.commit("base");
        r.put("a.txt", b"two\n");
        r.commit("task 1");
        r.put("a2.txt", b"x\n");
        let h = r.commit("task 2");
        r.put("c.txt", b"c1\n");
        let c = r.commit("other");
        r.put("new.txt", b"not tracked\n");
        r.put(".env", b"SECRET=1\n");
        Some((r, b, h, c))
    }

    fn no_index_left(r: &Repo) -> bool {
        std::fs::read_dir(r.index_dir())
            .map(|d| d.flatten().next().is_none())
            .unwrap_or(true)
    }

    // DFF-R1 (§2.8 1) the undo is one new commit R on C; history, the file not tracked and the
    // ignored one stay; S and R are kept under their own names; no temporary index is left
    #[test]
    fn a_rollback_is_one_new_commit_on_the_head_and_keeps_the_rest() {
        let Some((r, b, h, c)) = task() else {
            return;
        };
        let l = r.list(&b, &h);
        assert_eq!(l.commits.len(), 2, "reason: commits_not_listed");
        assert_eq!(l.files, ["a.txt", "a2.txt"]);
        let out = r.run(&l, 1, &|| {});
        assert_eq!(out.halt, None, "reason: not_rolled_back");
        let made = out.made.expect("R");
        assert_eq!(r.head(), made, "reason: not_applied");
        let parent = r.git(&["rev-parse", "HEAD^"]).expect("parent");
        assert_eq!(parent, c, "reason: r_not_on_c");
        assert!(r.git(&["merge-base", "--is-ancestor", &h, "HEAD"]).is_ok());
        assert_eq!(r.read("a.txt").as_deref(), Some(&b"one\n"[..]));
        // afb95 CRLF code review L3: what aibd's git commits is the blob the person's git made
        // (LF inside, whatever the checkout's line ends), on every platform
        assert_eq!(
            r.git(&["rev-parse", "HEAD:a.txt"]),
            r.git(&["rev-parse", &format!("{b}:a.txt")]),
            "reason: blob_not_the_persons"
        );
        assert_eq!(r.read("a2.txt"), None, "reason: task_file_left");
        assert_eq!(
            r.read("c.txt").as_deref(),
            Some(&b"c1\n"[..]),
            "reason: other_work_lost",
        );
        assert_eq!(r.read("new.txt").as_deref(), Some(&b"not tracked\n"[..]));
        assert_eq!(r.read(".env").as_deref(), Some(&b"SECRET=1\n"[..]));
        let kept_as = format!("refs/aibd/dev-flow/{ITEM}/rollback/1");
        let kept = r.git(&["rev-parse", &kept_as]);
        assert_eq!(kept.as_deref(), Ok(made.as_str()));
        let snap_as = format!("refs/aibd/dev-flow/{ITEM}/snapshot/1");
        let snap = r.git(&["rev-parse", &snap_as]);
        assert_eq!(snap.as_deref().ok(), out.snapshot.as_deref());
        assert!(no_index_left(&r), "reason: temporary_index_left");
    }

    // DFF-R2 (§2.8 2) S holds the file not tracked, not the ignored one; restored as plain files
    // byte for byte, into a new folder only; a link as `<name>.link`
    #[test]
    fn the_snapshot_holds_what_is_not_tracked_and_comes_back_byte_for_byte() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let bin: Vec<u8> = (0..=255).collect();
        r.put("bin/all.bytes", &bin);
        #[cfg(unix)]
        std::os::unix::fs::symlink("new.txt", r.base.join("ln")).expect("link");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        let s = out.snapshot.expect("S");
        let names = r
            .git(&["ls-tree", "-r", "--name-only", &s])
            .expect("ls-tree");
        assert!(
            names.lines().any(|n| n == "new.txt"),
            "reason: untracked_not_kept"
        );
        assert!(!names.lines().any(|n| n == ".env"), "reason: ignored_kept");
        let to = r.state.join("restore").join("t-1");
        let done = restore(&r.base, &r.hooks, &s, &to).expect("restore");
        assert!(done.files >= 3, "reason: files_not_restored");
        let back = std::fs::read(to.join("bin/all.bytes")).expect("bytes");
        assert_eq!(back, bin, "reason: restored_bytes_differ");
        let text = std::fs::read(to.join("new.txt")).expect("new");
        assert_eq!(text, b"not tracked\n");
        #[cfg(unix)]
        {
            assert_eq!(done.links, 1);
            let link = std::fs::read(to.join("ln.link")).expect("link text");
            assert_eq!(link, b"new.txt", "reason: link_not_kept_as_itself");
        }
        let again = restore(&r.base, &r.hooks, &s, &to);
        assert!(again.is_err(), "reason: restored_over_a_folder");
        let refs = r.git(&["for-each-ref", "refs/heads"]).expect("refs");
        assert_eq!(refs.lines().count(), 1, "reason: restore_wrote_a_ref");
    }

    // DFF-R3 (§2.8 3) tracked changes not committed: no S, no R, the folder as it was
    #[test]
    fn tracked_changes_stop_it_and_nothing_is_made() {
        let Some((r, b, h, c)) = task() else {
            return;
        };
        r.put("c.txt", b"mine, not saved\n");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        assert!(
            matches!(out.halt, Some(Halt::Dirty(_))),
            "reason: dirty_rolled_back"
        );
        assert_eq!((out.snapshot, out.made), (None, None));
        assert_eq!(r.head(), c);
        assert_eq!(r.read("c.txt").as_deref(), Some(&b"mine, not saved\n"[..]));
        let kept = r.git(&["for-each-ref", "refs/aibd"]).expect("refs");
        assert_eq!(kept, "", "reason: something_kept");
    }

    // DFF-R4 (§2.8 4) a conflict: S stays, no R, the head and the folder as they were
    #[test]
    fn a_conflict_makes_no_new_version() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        r.put("a.txt", b"three\n");
        let c = r.commit("later work on the same line");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        match &out.halt {
            Some(Halt::Conflict(files)) => assert_eq!(files, &["a.txt"]),
            other => panic!("reason: conflict_not_stopped {other:?}"),
        }
        assert!(out.snapshot.is_some(), "reason: snapshot_dropped");
        assert_eq!(out.made, None, "reason: r_made_on_conflict");
        assert_eq!(r.head(), c);
        assert_eq!(r.read("a.txt").as_deref(), Some(&b"three\n"[..]));
    }

    // DFF-R5 (§2.8 5) a file over 20 MiB: the snapshot fails and nothing is rolled back
    #[test]
    fn a_snapshot_over_its_limit_rolls_nothing_back() {
        let Some((r, b, h, c)) = task() else {
            return;
        };
        let big = vec![b'x'; usize::try_from(FILE_MAX + 1).expect("size")];
        r.put("big.bin", &big);
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        assert_eq!(out.halt, Some(Halt::Limit("file", "big.bin".to_owned())));
        assert_eq!(out.made, None, "reason: rolled_back_without_snapshot");
        assert_eq!(r.head(), c);
        assert!(no_index_left(&r));
    }

    // DNW-B15 (afb95 e7b362852c646b50 N4) a 合回 has the folder: the rollback waits, and reads the
    // head only after it, so one moved meanwhile stops it
    #[test]
    fn a_rollback_waits_for_the_folder_before_it_reads_its_head() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let l = r.list(&b, &h);
        let held = crate::seat_worktree::base_lock(&r.base).expect("lock");
        std::thread::scope(|s| {
            let one = held.lock().expect("held");
            let (base, hooks, index) = (r.base.clone(), r.hooks.clone(), r.index_dir());
            let l = &l;
            let back = s.spawn(move || run_locked(&base, &hooks, &index, ITEM, 1, l, &|| {}));
            // that it does not go on is no event to wait for: it is given time to
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let early = back.is_finished();
            r.put("late.txt", b"late\n");
            g(&r.base, &["add", "late.txt"]);
            g(&r.base, &["commit", "-q", "-m", "late"]);
            drop(one);
            let out = back.join().expect("join");
            assert!(!early, "reason: did_not_wait");
            assert!(
                matches!(out.halt, Some(Halt::HeadMoved { .. })) && out.snapshot.is_none(),
                "reason: read_before_it_waited {:?}",
                out.halt
            );
        });
    }

    // DFF-R7 (§2.8 7, 18992 L1) after S and R, before applying: a head moved, a kept file
    // changed, or an ignored file where R puts one: not applied, bytes as they were
    #[test]
    fn the_checks_before_applying_stop_it() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let l = r.list(&b, &h);
        let moved = r.run(&l, 1, &|| {
            r.put("late.txt", b"late\n");
            g(&r.base, &["add", "late.txt"]);
            g(&r.base, &["commit", "-q", "-m", "late"]);
        });
        assert!(
            matches!(moved.halt, Some(Halt::HeadMoved { .. })),
            "reason: applied_on_a_moved_head {:?}",
            moved.halt
        );
        let Some((r, b, h, c)) = task() else {
            return;
        };
        let changed = r.run(&r.list(&b, &h), 1, &|| r.put("new.txt", b"changed after\n"));
        assert_eq!(
            changed.halt,
            Some(Halt::Changed(vec!["new.txt".to_owned()]))
        );
        assert_eq!(r.head(), c, "reason: applied_after_a_change");
        // 18992 L1: the task took keep.txt away and ignored it; an ignored keep.txt is there now
        let r2 = repo();
        r2.put("keep.txt", b"kept\n");
        let b2 = r2.commit("base");
        g(&r2.base, &["rm", "-q", "keep.txt"]);
        r2.put(".gitignore", b"keep.txt\n");
        let h2 = r2.commit("task");
        r2.put("keep.txt", b"mine, ignored\n");
        let out = r2.run(&r2.list(&b2, &h2), 1, &|| {});
        assert_eq!(
            out.halt,
            Some(Halt::WouldOverwrite(vec!["keep.txt".to_owned()]))
        );
        assert_eq!(r2.head(), h2);
        assert_eq!(
            r2.read("keep.txt").as_deref(),
            Some(&b"mine, ignored\n"[..])
        );
        // afb95, 18992, aeb5c (22b11e414): an ignored file where the folder of a path was
        let r3 = repo();
        r3.put("build/y.txt", b"kept\n");
        let b3 = r3.commit("base");
        g(&r3.base, &["rm", "-q", "-r", "build"]);
        r3.put(".gitignore", b"build\n");
        let h3 = r3.commit("task");
        r3.put("build", b"mine, ignored\n");
        let out = r3.run(&r3.list(&b3, &h3), 1, &|| {});
        let want = Halt::WouldOverwrite(vec!["build".to_owned()]);
        assert_eq!(out.halt, Some(want), "reason: folder_above_not_seen");
        let mine = r3.read("build");
        assert_eq!(mine.as_deref(), Some(&b"mine, ignored\n"[..]));
    }

    // DFF-R7b (aeb5c on 1fadf591b L1) a changed file is named as it is, a space in it or not ASCII
    #[test]
    fn a_changed_file_is_named_as_it_is() {
        let r = repo();
        let names = ["a b.txt", "k.txt", "中文.txt"];
        names.iter().for_each(|n| r.put(n, b"1\n"));
        r.commit("names");
        names.iter().for_each(|n| r.put(n, b"2\n"));
        let hooks = r.base.join("no-hooks");
        // not added, then one in the middle added, then the first one too (18992, aeb5c L2)
        for add in [None, Some("k.txt"), Some("a b.txt")] {
            if let Some(n) = add {
                g(&r.base, &["add", n]);
            }
            let got = dirty(&r.base, &hooks).expect("dirty");
            assert_eq!(got, names, "reason: not_its_name {add:?}");
        }
    }

    // DFF-R8 (§2.8 8) the rollback undone: the content as before it, one more commit
    #[test]
    fn a_rollback_undone_brings_the_work_back() {
        let Some((r, b, h, c)) = task() else {
            return;
        };
        let made = r.run(&r.list(&b, &h), 1, &|| {}).made.expect("R");
        let undo = r.list(&c, &made);
        assert_eq!(undo.commits, std::slice::from_ref(&made));
        let out = r.run(&undo, 2, &|| {});
        assert_eq!(out.halt, None, "reason: undo_failed");
        assert_eq!(r.git(&["rev-parse", "HEAD^"]).as_deref(), Ok(made.as_str()));
        assert_eq!(r.read("a.txt").as_deref(), Some(&b"two\n"[..]));
        assert_eq!(r.read("a2.txt").as_deref(), Some(&b"x\n"[..]));
    }

    // DFF-R9 (§2.8 9, R34) attributes naming a filter and a merge driver, and the author's
    // hooks: nothing runs (no config names them; aibd's hooks are empty); with the config
    // naming them the repository is refused and still nothing runs
    #[test]
    fn nothing_of_the_authors_repository_runs() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let mark = r.base.parent().expect("parent").join("marker");
        let make = format!("touch {}", mark.display());
        r.put(".gitattributes", b"* filter=x merge=y\n");
        let c = r.commit("attributes");
        let hooks = r.base.join(".git").join("hooks");
        let names = [
            "pre-commit",
            "post-merge",
            "post-commit",
            "reference-transaction",
        ];
        for hook in names {
            let p = hooks.join(hook);
            std::fs::write(&p, format!("#!/bin/sh\n{make}\n")).expect("hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(&p, mode).expect("mode");
            }
        }
        let l = r.list(&b, &h);
        assert_eq!(l.c, c);
        let out = r.run(&l, 1, &|| {});
        assert_eq!(out.halt, None, "reason: attributes_alone_stopped_it");
        assert!(!mark.exists(), "reason: the_authors_program_ran");
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let mark = r.base.parent().expect("parent").join("marker");
        let clean = format!("sh -c 'touch {}; cat'", mark.display());
        g(&r.base, &["config", "filter.x.clean", &clean]);
        r.put(".gitattributes", b"* filter=x\n");
        let l = listing(&r.base, &r.hooks, &b, &h, Vec::new());
        assert!(
            matches!(l, Err(Halt::Unsafe(_))),
            "reason: unsafe_repository_listed"
        );
        assert!(!mark.exists(), "reason: the_filter_ran");
    }

    // DFF-R10 (§2.8 10, afb95 L1) a link to a file outside the folder that cannot be read: S
    // holds the link itself and the file is never opened
    #[cfg(unix)]
    #[test]
    fn a_link_is_kept_as_itself_and_never_followed() {
        use std::os::unix::fs::PermissionsExt;
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let outside = r.base.parent().expect("parent").join("secret.txt");
        std::fs::write(&outside, b"never read").expect("outside");
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o000)).expect("0");
        std::os::unix::fs::symlink(&outside, r.base.join("to-secret")).expect("link");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        let s = out.snapshot.expect("reason: a_link_stopped_the_snapshot");
        let entry = r.git(&["ls-tree", &s, "to-secret"]).expect("entry");
        assert!(
            entry.starts_with("120000 "),
            "reason: link_followed {entry}"
        );
        let oid = entry.split_whitespace().nth(2).expect("oid");
        let blob = r.git(&["cat-file", "blob", oid]).expect("blob");
        assert_eq!(blob, outside.display().to_string());
    }

    // DFF-R13 (§2.8 13, aeb5c L2) a merge commit in the range: one R all the same
    #[test]
    fn a_merge_in_the_range_is_undone_by_one_commit() {
        let Some((r, b, _, _)) = task() else {
            return;
        };
        g(&r.base, &["config", "core.autocrlf", "false"]);
        g(&r.base, &["checkout", "-q", "-b", "side", &b]);
        r.put("side.txt", b"side\n");
        r.commit("side");
        g(&r.base, &["checkout", "-q", "main"]);
        g(
            &r.base,
            &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
        );
        let h = r.head();
        let l = r.list(&b, &h);
        assert!(l.commits.len() >= 2, "reason: merge_not_listed");
        let out = r.run(&l, 1, &|| {});
        assert_eq!(out.halt, None);
        assert_eq!(r.git(&["rev-parse", "HEAD^"]).as_deref(), Ok(h.as_str()));
        assert_eq!(r.read("side.txt"), None, "reason: merged_work_left");
    }

    // DFF-R14 (18992 r2 N2, L2) aibd's git reads no .gitconfig of the person's HOME and needs
    // no user.* of the repository: a HOME whose filter would leave a mark leaves none
    #[test]
    fn aibds_git_reads_no_home_of_the_person() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let home = r.base.parent().expect("parent").join("person-home");
        std::fs::create_dir_all(&home).expect("home");
        let mark = home.join("marker");
        let cfg = format!(
            "[filter \"x\"]\n\tclean = \"sh -c 'touch {}; cat'\"\n",
            mark.display().to_string().replace('\\', "/")
        );
        std::fs::write(home.join(".gitconfig"), cfg).expect("gitconfig");
        // control: a git that reads that HOME runs the filter
        let ctl = tempfile::tempdir().expect("ctl");
        let ok = Command::new("git")
            .env("HOME", &home)
            .arg("-C")
            .arg(ctl.path())
            .args(["init", "-q"])
            .status()
            .expect("git")
            .success();
        assert!(ok);
        std::fs::write(ctl.path().join(".gitattributes"), "* filter=x\n").expect("attr");
        std::fs::write(ctl.path().join("f"), "f").expect("f");
        let ran = Command::new("git")
            .env("HOME", &home)
            .arg("-C")
            .arg(ctl.path())
            .args(["add", "f"])
            .status()
            .expect("git");
        assert!(
            ran.success() && mark.exists(),
            "precondition: the filter leaves its mark",
        );
        std::fs::remove_file(&mark).expect("rm");
        r.put(".gitattributes", b"* filter=x\n");
        r.commit("attributes");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        assert_eq!(out.halt, None);
        assert!(!mark.exists(), "reason: aibd_read_the_persons_home");
        let who = r.git(&["log", "-1", "--format=%an <%ae>"]).expect("log");
        assert_eq!(
            who,
            format!("{AIB_NAME} <{AIB_MAIL}>"),
            "reason: identity_not_fixed"
        );
    }

    // DFF-R15 (§2.2, R24) the window binds the list's SHA-256 and the three heads; a list that
    // changes (one more commit on the head) is another SHA-256; an approval for another is 409
    #[test]
    fn the_window_binds_the_list_and_its_heads() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        let l = r.list(&b, &h);
        let item = ItemRow {
            id: ITEM.to_owned(),
            project: "dfp_x".to_owned(),
            parent: None,
            level: 4,
            ord: 1,
            name: "改一個字".to_owned(),
            how_to_test: "1. 看".to_owned(),
            est_min: None,
            skip_at: None,
            skip_why: None,
            ruleset: None,
            extra_rules: None,
            rev: 1,
            tests: Vec::new(),
        };
        let ask = rollback_ask("Kiwi", &item, &l, None, 1, "page:00");
        assert_eq!(ask.operation, OP_ROLLBACK);
        let p: Value = serde_json::from_slice(&ask.params).expect("params");
        assert_eq!(p["list_sha256"], json!(l.sha256()));
        assert_eq!(
            (&p["b"], &p["h"], &p["c"]),
            (&json!(b), &json!(h), &json!(l.c))
        );
        r.put("more.txt", b"more\n");
        r.commit("one more");
        let again = r.list(&b, &h);
        assert_ne!(again.sha256(), l.sha256(), "reason: list_sha_blind_to_head");
        let (status, v) = window_end(&WindowSaid::ContentChanged, &ask, &l);
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("list_changed")),
        );
        let undo = rollback_ask("Kiwi", &item, &l, Some("dfj_1"), 2, "page:00");
        assert_eq!(undo.operation, OP_ROLLBACK_UNDO);
    }

    // DFF-R17 (§2.2-2.5, R24, R34) one rollback in its order: the list's SHA-256 and heads
    // compared, the window approved, then the lock, the stop and the run; the folder's bytes
    // given on stdin with no filter; applied by fast-forward only, never reset, clean or stash
    #[test]
    fn the_rollback_runs_only_after_its_window_and_lock() {
        let src = include_str!("dev_flow_rollback.rs");
        let code = src
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default();
        let at = |s: &str| {
            code.find(s)
                .unwrap_or_else(|| panic!("reason: step_missing {s}"))
        };
        let order = [
            "    if !guard_heads(&b, &l) {",
            "    let said = window_said(cx.window, b.ticket.as_deref(), &ask);",
            "    if said != WindowSaid::Approved {",
            "    let row = match db.begin_rollback(row).map_err(read_failed)? {",
            "    let out = match there.and_then(|()| cx.stopper.stop_in(&t.base)) {",
        ];
        let places: Vec<usize> = order.iter().map(|s| at(s)).collect();
        assert!(
            places.windows(2).all(|w| w[0] < w[1]),
            "reason: steps_out_of_order"
        );
        let hash = "let hash = [\"hash-object\", \"-w\", \"--no-filters\", \"--stdin\"];";
        assert!(code.contains(hash), "reason: git_reads_the_folder");
        // fast-forward only, and nothing ignored in the folder is written over
        let ff = "        \"--ff-only\",\n";
        assert!(code.contains(ff), "reason: not_a_fast_forward");
        let kept = "        \"--no-overwrite-ignore\",\n        r,\n";
        assert!(code.contains(kept), "reason: an_ignored_file_written_over");
        let other = [
            "\"reset\"",
            "\"clean\"",
            "\"stash\"",
            "\"add\"",
            "--stdin-paths",
            "\"checkout\"",
        ];
        for word in other {
            assert!(
                !code.contains(word),
                "reason: the_folder_changed_another_way {word}"
            );
        }
    }

    // ---- the act itself, its window, lock and stop stood in (aeb5c 6.2 M2, R27) ----

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PROJECT: &str = "dfp_rb";
    const WRITER: &str = "seat_w1";

    /// The owner's window by hand: what was asked, and what the owner says of every ticket. A
    /// ticket is good for the very ask it was made for, as owner_ok's is.
    struct Window {
        asked: RefCell<Vec<Vec<u8>>>,
        says: RefCell<State>,
        /// Done once as the yes is read: after the list, before the rollback begins.
        late: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl Window {
        fn new() -> Window {
            Window {
                asked: RefCell::default(),
                says: RefCell::new(State::Pending),
                late: RefCell::default(),
            }
        }

        fn yes(&self) {
            *self.says.borrow_mut() = State::Approved {
                at: 0,
                digest: String::new(),
            };
        }
    }

    impl OwnerWindow for Window {
        fn ask(&self, ask: &Ask) -> Asked {
            self.asked.borrow_mut().push(ask.params.clone());
            Asked::Ticket(format!("{:032x}", self.asked.borrow().len()))
        }

        fn state(&self, _ticket: &str, _by: &str) -> State {
            self.says.borrow().clone()
        }

        fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
            if let Some(late) = self.late.borrow_mut().take() {
                late();
            }
            let n = usize::from_str_radix(ticket, 16).unwrap_or(0);
            let asked = self.asked.borrow();
            n.checked_sub(1).and_then(|i| asked.get(i)) == Some(&ask.params)
        }
    }

    /// Counts the times the sessions were stopped; `busy`: a program would not stop.
    #[derive(Default)]
    struct Stops {
        n: Cell<usize>,
        busy: Cell<bool>,
    }

    impl Stopper for Stops {
        fn stop_in(&self, _: &Path) -> Result<Vec<String>, Halt> {
            self.n.set(self.n.get() + 1);
            if self.busy.get() {
                return Err(Halt::Busy(vec!["vim".to_owned()]));
            }
            Ok(Vec::new())
        }
    }

    /// A task accepted, its writer's copy off the author's repository `repo`.
    struct Flow {
        repo: Repo,
        db: Arc<FlowDb>,
        store: Store,
        window: Window,
        stops: Stops,
        /// C: the author's head.
        c: String,
        n: Cell<usize>,
        /// How many times what waited for the lock was looked at with no rollback running.
        free: Cell<usize>,
    }

    fn a_key(k: &str) -> ReqKey {
        ReqKey {
            who: "t".to_owned(),
            req_key: k.to_owned(),
            body_sha: k.to_owned(),
            at: AT.to_owned(),
        }
    }

    fn filed(db: &FlowDb, id: &str, kind: TicketKind, head: &str) {
        let t = NewTicket {
            id: id.to_owned(),
            item: ITEM.to_owned(),
            kind,
            body: "{}".to_owned(),
            at: AT.to_owned(),
        };
        let extra = TicketExtra {
            check: Some(NewCheck {
                head: Some(head.to_owned()),
                about: None,
                verdict: None,
                checks: json!({ "writer": { "value": WRITER } }).to_string(),
            }),
            ..TicketExtra::default()
        };
        let w = db
            .file_ticket_with(t, Filer::Person, extra, a_key(id), |_| None, |_| "x".into())
            .expect("file");
        assert!(matches!(w, Wrote::New(_)), "precondition: {id} filed");
    }

    fn writers_copy(store: &Store, d: &Path, base: &Path) {
        let tree = d.join("copies").join("w1").join("tree");
        std::fs::create_dir_all(&tree).expect("copy");
        let named = json!({ "base": base.display().to_string(), "author": "seat_author" });
        let beside = tree
            .parent()
            .expect("parent")
            .join(crate::seat_worktree::BASE_FILE);
        std::fs::write(beside, named.to_string()).expect("base file");
        let seat = aib_store::Seat {
            seat_id: WRITER.to_owned(),
            name: WRITER.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let meta = aib_store::SeatMeta {
            seat_id: WRITER.to_owned(),
            provider: "claude".to_owned(),
            role: None,
            cwd: tree.display().to_string(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: Some("aib000".to_owned()),
            brain_route: None,
            updated_at: AT.to_owned(),
            mode: Some("work".to_owned()),
            axis_id: None,
            cabin: None,
        };
        let event = aib_store::NewEvent {
            event_id: format!("ev_{WRITER}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: WRITER.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let made = store.create_seat_with_meta(seat, meta, event, None, 201, json!({}));
        assert!(made.is_ok(), "precondition: writer's seat");
    }

    fn flow() -> Option<Flow> {
        let (repo, b, h, c) = task()?;
        let d = repo.base.parent().expect("parent").to_path_buf();
        let db = crate::dev_flow::open_at(&d.join(aib_store::flow::FLOW_FILE)).expect("flow");
        let store = Store::open(&d.join("aibd.sqlite")).expect("store");
        let p = NewProject {
            id: PROJECT.to_owned(),
            name: "Kiwi".to_owned(),
            station: "draft".to_owned(),
            budget_milli: None,
            ruleset: RULEBOOK_GENERAL.to_owned(),
            created_at: AT.to_owned(),
        };
        let req = Request {
            who: "t".to_owned(),
            req_key: "p".to_owned(),
            body_sha: "p".to_owned(),
            answer: "{}".to_owned(),
            at: AT.to_owned(),
        };
        db.create_project(p, req).expect("project");
        let it = NewItem {
            id: ITEM.to_owned(),
            project: PROJECT.to_owned(),
            parent: None,
            name: "改一個字".to_owned(),
            how_to_test: "1. 看".to_owned(),
            est_min: None,
        };
        let w = db
            .add_item(it, a_key("item"), |_| None, |_| "x".into())
            .expect("item");
        assert!(matches!(w, Wrote::New(_)), "precondition: item");
        filed(&db, "dft_claim", TicketKind::Claim, &b);
        filed(&db, "dft_done", TicketKind::Done, &h);
        let ok = NewTicket {
            id: "dft_ok".to_owned(),
            item: ITEM.to_owned(),
            kind: TicketKind::Verdict,
            body: json!({ "verdict": VERDICT_OK, "done_ticket": "dft_done" }).to_string(),
            at: AT.to_owned(),
        };
        let w = db
            .verdict(
                ok,
                "dft_done".to_owned(),
                a_key("ok"),
                |_| None,
                |_| "x".into(),
            )
            .expect("verdict");
        assert!(matches!(w, Wrote::New(_)), "precondition: accepted");
        writers_copy(&store, &d, &repo.base);
        Some(Flow {
            repo,
            db,
            store,
            window: Window::new(),
            stops: Stops::default(),
            c,
            n: Cell::new(0),
            free: Cell::new(0),
        })
    }

    impl Flow {
        fn freed(&self) {
            let running = self.db.rollback_running(PROJECT).expect("read");
            assert!(running.is_none(), "reason: looked_at_while_locked");
            self.free.set(self.free.get() + 1);
        }

        fn send_with(&self, body: &Value, before: &dyn Fn()) -> (StatusCode, Value) {
            let n = self.n.get() + 1;
            self.n.set(n);
            let cx = RbCx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                window: &self.window,
                stopper: &self.stops,
                hooks: self.repo.hooks.clone(),
                state: self.repo.state.clone(),
                before_apply: before,
                after_end: &|| self.freed(),
            };
            let fresh = Fresh {
                id: format!("dfj_{n}"),
                now: AT.to_owned(),
            };
            match rollback_answer(&cx, "page", "page:00", body, fresh, false) {
                Ok(v) => v,
                Err(r) => (r.status, json!({ "code": r.code })),
            }
        }

        fn send(&self, body: &Value) -> (StatusCode, Value) {
            self.send_with(body, &|| {})
        }

        /// The list read, and the body that sends it on.
        fn read_list(&self, k: &str) -> Value {
            let (status, v) = self.send(&json!({
                "type": ROLLBACK, "item": ITEM, "dry_run": true, "idem_key": format!("{k}-dry"),
            }));
            assert_eq!(status, StatusCode::OK, "precondition: list {v}");
            json!({
                "type": ROLLBACK, "item": ITEM, "list_sha256": v["list_sha256"],
                "b": v["list"]["b"], "h": v["list"]["h"], "c": v["list"]["c"], "idem_key": k,
            })
        }

        /// Sent without a ticket: the window is asked; the body with its ticket.
        fn asked(&self, body: &Value) -> Value {
            let (status, v) = self.send(body);
            assert_eq!(status, StatusCode::ACCEPTED, "reason: window_not_asked {v}");
            let mut again = body.clone();
            again["ticket"] = v["ticket"].clone();
            again
        }

        fn begun(&self) -> usize {
            self.db.rollbacks_of(PROJECT).expect("read").len()
        }

        /// Nothing was rolled back: no row, no session stopped, the head where it was.
        fn untouched(&self) -> bool {
            self.begun() == 0 && self.stops.n.get() == 0 && self.repo.head() == self.c
        }
    }

    // DFF-R19 (§2.2, R24; §2.8 6, aeb5c 6.2 M2) the act with no yes: the list read changes
    // nothing; sent on, the window is asked and nothing runs; waiting, refused or out of time,
    // nothing runs
    #[test]
    fn no_yes_of_the_owner_rolls_nothing_back() {
        let Some(f) = flow() else {
            return;
        };
        let with = f.asked(&f.read_list("k1"));
        assert!(f.untouched(), "reason: ran_before_the_window");
        let ends = [
            (State::Pending, StatusCode::ACCEPTED),
            (State::Refused(String::new()), StatusCode::FORBIDDEN),
            (State::Expired, StatusCode::FORBIDDEN),
        ];
        for (says, want) in ends {
            *f.window.says.borrow_mut() = says;
            let (status, v) = f.send(&with);
            assert_eq!(status, want, "{v}");
            assert!(f.untouched(), "reason: ran_without_a_yes {v}");
        }
        assert_eq!(f.window.asked.borrow().len(), 1, "reason: asked_twice");
    }

    // DFF-R20 (§2.2, §2.8 7, aeb5c 6.2 M2) the folder moved since the list was read (or since
    // the window was answered): 409 list_changed with the list now, nothing runs; before the
    // window is asked at all when the body's own list is old
    #[test]
    fn a_list_that_changed_rolls_nothing_back() {
        let Some(mut f) = flow() else {
            return;
        };
        let with = f.asked(&f.read_list("k1"));
        f.window.yes();
        g(
            &f.repo.base,
            &["commit", "-q", "--allow-empty", "-m", "more"],
        );
        f.c = f.repo.head();
        let (status, v) = f.send(&with);
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("list_changed")),
            "reason: an_old_list_ran"
        );
        assert_eq!(
            v["list"]["c"].as_str(),
            Some(f.c.as_str()),
            "reason: list_now_not_shown"
        );
        // the list now with the yes of the old one: the yes is not for it
        let mut sly = f.read_list("k2");
        sly["ticket"] = with["ticket"].clone();
        let (status, v) = f.send(&sly);
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("list_changed"))
        );
        assert!(f.untouched(), "reason: ran_on_another_lists_yes");
    }

    // DFF-R21 (§2.1-2.5, aeb5c 6.2 M1, M2) with the yes it runs once, from end to end: the
    // sessions stopped, the folder at R, the end written, the lock gone; while it runs no step
    // moves, no ticket is taken, no other rollback begins and nothing is merged into the folder;
    // the same request sent again is answered again and runs nothing
    #[test]
    fn a_yes_rolls_back_once_and_holds_the_project_while_it_runs() {
        let Some(f) = flow() else {
            return;
        };
        let with = f.asked(&f.read_list("k1"));
        f.window.yes();
        let held = Cell::new(false);
        let while_it_runs = || {
            let step = StepWrite {
                after: None,
                step: StepRow {
                    id: "dfs_1".to_owned(),
                    item: ITEM.to_owned(),
                    from_cell: "claim".to_owned(),
                    to_cell: "code".to_owned(),
                    ruleset: RULEBOOK_GENERAL.to_owned(),
                    ruleset_version: 1,
                    ticket: None,
                    prompt: String::new(),
                    at: AT.to_owned(),
                },
                close: Vec::new(),
                open: Vec::new(),
                lang: None,
                own: None,
                backfill: None,
                gate: None,
                tested: None,
                over: Vec::new(),
            };
            let moved = f.db.move_step(step).expect("move");
            assert!(!moved, "reason: a_step_moved_meanwhile");
            assert!(
                crate::dev_flow_four::not_rolling_back(&f.db, ITEM).is_err(),
                "reason: a_seat_named_meanwhile"
            );
            let merge = rolling_in(&f.db, &f.store, &f.repo.base).expect("read");
            assert!(merge, "reason: merged_into_meanwhile");
            let mut other = with.clone();
            other["idem_key"] = json!("k-other");
            let (status, v) = f.send(&other);
            assert_eq!(
                (status, v["code"].as_str()),
                (StatusCode::CONFLICT, Some("rollback_running")),
                "reason: two_at_once"
            );
            held.set(true);
        };
        let (status, v) = f.send_with(&with, &while_it_runs);
        assert_eq!(status, StatusCode::OK, "reason: not_rolled_back {v}");
        assert!(held.get(), "precondition: looked at while it ran");
        assert_eq!(f.stops.n.get(), 1, "reason: sessions_not_stopped");
        assert_eq!(v["made"].as_str(), Some(f.repo.head().as_str()));
        assert_eq!(f.repo.read("a.txt").as_deref(), Some(&b"one\n"[..]));
        assert!(f.db.rollback_running(PROJECT).expect("read").is_none());
        assert!(!rolling_in(&f.db, &f.store, &f.repo.base).expect("read"));
        let (status, again) = f.send(&with);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(again["made"], v["made"], "reason: another_answer");
        assert_eq!((f.begun(), f.stops.n.get()), (1, 1), "reason: ran_twice");
    }

    // DFF-R22 (afb95 6.2 r2 N1) a run that stopped used its yes: the same ticket sent again
    // under another key runs nothing, the window is asked anew
    #[test]
    fn a_run_that_stopped_used_its_yes() {
        let Some(f) = flow() else {
            return;
        };
        let with = f.asked(&f.read_list("k1"));
        f.window.yes();
        f.stops.busy.set(true);
        let (status, v) = f.send(&with);
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some(Halt::Busy(Vec::new()).code()))
        );
        assert_eq!(f.begun(), 1);
        // aeb5c int7 L1: the 補審 that waited for the lock are looked at once it is gone
        assert_eq!(f.free.get(), 1, "reason: backfills_not_looked_at");
        f.stops.busy.set(false);
        let mut again = with.clone();
        again["idem_key"] = json!("k2");
        let (status, _) = f.send(&again);
        assert_eq!(status, StatusCode::CONFLICT, "reason: one_yes_ran_twice");
        assert_eq!((f.begun(), f.stops.n.get()), (1, 1));
        assert_eq!(f.repo.head(), f.c);
        let anew = f.asked(&f.read_list("k3"));
        let (status, v) = f.send(&anew);
        assert_eq!(status, StatusCode::OK, "reason: cannot_try_again {v}");
        assert_eq!(f.free.get(), 2, "reason: backfills_not_looked_at");
    }

    // DFF-R24 (aeb5c 6.2 L1) aibd cut after the folder was rolled back: its start says it is
    // done, with R and the snapshot, so it can be undone; cut before: interrupted, the snapshot
    // named; the lock is gone both times
    #[test]
    fn a_run_cut_short_is_ended_as_the_folder_is() {
        for applied in [true, false] {
            let Some(f) = flow() else {
                return;
            };
            let body = f.read_list("k1");
            let word = |k: &str| body[k].as_str().expect("head").to_owned();
            let l = f.repo.list(&word("b"), &word("h"));
            let row = NewRollback {
                id: "dfj_cut".to_owned(),
                project: PROJECT.to_owned(),
                item: ITEM.to_owned(),
                undo_of: None,
                b: l.y.clone(),
                h: l.x.clone(),
                c: l.c.clone(),
                list_sha256: l.sha256(),
                who: "page:00".to_owned(),
                at: AT.to_owned(),
                nth: None,
            };
            let begun = f.db.begin_rollback(row).expect("write");
            assert!(begun.is_ok(), "precondition: begun");
            // not applied: a file put where R would write stops the last step
            let in_the_way = || {
                if !applied {
                    f.repo.put("a.txt", b"mine\n");
                }
            };
            let out = f.repo.run(&l, 1, &in_the_way);
            assert_eq!(out.halt.is_none(), applied, "precondition: applied");
            let cut = left(&f.db);
            start(&f.db, &f.store, &f.repo.hooks, cut, &|| f.freed());
            assert_eq!(f.free.get(), 1, "reason: backfills_not_looked_at");
            let end = f.db.rollback_end_by_id("dfj_cut:end").expect("read");
            let end = end.expect("reason: no_end");
            let (want, made) = if applied {
                (ROLLBACK_DONE, out.made.clone())
            } else {
                (ROLLBACK_INTERRUPTED, None)
            };
            assert_eq!(end.result, want, "reason: not_as_the_folder_is");
            assert_eq!(end.made, made);
            assert_eq!(end.snapshot, out.snapshot, "reason: snapshot_not_named");
            assert!(f.db.rollback_running(PROJECT).expect("read").is_none());
        }
    }

    // DFF-R27 (afb95 int7 L2) aibd's start ends only what a stop left: a rollback asked for after
    // that list was read is running, and keeps its lock
    #[test]
    fn a_rollback_asked_after_the_start_is_not_ended() {
        let Some(f) = flow() else {
            return;
        };
        let of_before = left(&f.db);
        assert!(of_before.is_empty());
        let row = NewRollback {
            id: "dfj_new".to_owned(),
            project: PROJECT.to_owned(),
            item: ITEM.to_owned(),
            undo_of: None,
            b: "b".to_owned(),
            h: "h".to_owned(),
            c: "c".to_owned(),
            list_sha256: "0".repeat(64),
            who: "page:00".to_owned(),
            at: AT.to_owned(),
            nth: None,
        };
        let begun = f.db.begin_rollback(row).expect("write");
        assert!(begun.is_ok(), "precondition: begun");
        start(&f.db, &f.store, &f.repo.hooks, of_before, &|| {});
        assert!(
            f.db.rollback_running(PROJECT).expect("read").is_some(),
            "reason: a_running_one_ended"
        );
    }

    // DFF-R25 (aeb5c 6.2 L3) a task accepted whose work is not in the author's head is not
    // rolled back, and no window is asked
    #[test]
    fn a_task_not_merged_back_is_not_rolled_back() {
        let Some(mut f) = flow() else {
            return;
        };
        g(
            &f.repo.base,
            &["checkout", "-q", "-b", "without-it", "HEAD~3"],
        );
        f.c = f.repo.head();
        let body = json!({ "type": ROLLBACK, "item": ITEM, "dry_run": true, "idem_key": "k1" });
        let (status, v) = f.send(&body);
        assert_eq!(
            (status, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("not_merged_back")),
            "reason: listed_all_the_same"
        );
        assert!(f.untouched());
    }

    // DFF-R18 (§2.6, afb95 N2) a name met twice (a link and a file named as its `.link`) stops
    // the restore; nothing is written over
    #[cfg(unix)]
    #[test]
    fn a_name_met_twice_stops_the_restore() {
        let Some((r, b, h, _)) = task() else {
            return;
        };
        std::os::unix::fs::symlink("a.txt", r.base.join("ln")).expect("link");
        r.put("ln.link", b"a file of the same name\n");
        let out = r.run(&r.list(&b, &h), 1, &|| {});
        let s = out.snapshot.expect("S");
        let to = r.state.join("restore").join("t-2");
        let got = restore(&r.base, &r.hooks, &s, &to);
        assert!(
            matches!(got, Err(Halt::Unreadable(_))),
            "reason: written_over {got:?}"
        );
        assert!(!to.exists(), "reason: half_a_restore_left");
    }

    // DFF-R26 (Andy 12-12: Windows too) the modes of the index: an executable and a link kept as
    // themselves where the disk does not say them
    #[test]
    fn the_index_says_the_mode_where_the_disk_does_not() {
        let sha = "a".repeat(40);
        let out = format!("100755 {sha} 0\trun.sh\0120000 {sha} 0\tln\0100644 {sha} 0\ta b.txt\0");
        let modes = index_modes(&out);
        assert_eq!(modes.get("run.sh"), Some(&"100755"), "reason: not_run");
        assert_eq!(modes.get("ln"), Some(&"120000"), "reason: link_lost");
        assert_eq!(modes.get("a b.txt"), Some(&"100644"));
        assert_eq!(modes.len(), 3);
    }

    // DFF-R16 every act here is the page's, listed, with its read route
    #[test]
    fn every_rollback_act_is_the_pages() {
        for act in RollbackAct::ALL {
            assert!(is_rollback_act(&json!({ "type": act.name() })));
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
        }
        assert!(crate::dev_flow_api::READS.contains(&crate::guard::DEV_FLOW_PROJECT_ROLLBACKS),);
        for op in [OP_ROLLBACK, OP_ROLLBACK_UNDO] {
            assert!(
                crate::owner_ok::WIRED.contains(&op),
                "reason: window_not_wired {op}"
            );
            assert!(
                !crate::owner_ok::UNCOUNTED.contains(&op),
                "reason: window_not_counted",
            );
        }
    }

    // FOL13 (afb95 0701e3ec3 L3) the project moved since it was accepted: 退回 is of the folder it
    // is in now; what was kept before the move is in the one it was in then
    #[test]
    fn a_rollback_is_of_the_folder_the_project_is_in() {
        let Some(f) = flow() else {
            return;
        };
        let moved = f.repo.base.parent().expect("parent").join("moved");
        let to = moved.display().to_string();
        g(&f.repo.base, &["clone", "-q", ".", &to]);
        g(&moved, &["commit", "-q", "--allow-empty", "-m", "after"]);
        let row = aib_store::flow::folders::FolderRow {
            id: "f1".to_owned(),
            project: PROJECT.to_owned(),
            folder: to,
            owner: "seat_new".to_owned(),
            by: "page:00".to_owned(),
            at: "2099-01-01T00:00:00.000Z".to_owned(),
            left: "[]".to_owned(),
        };
        let now = f.db.folder_moment(PROJECT).expect("read");
        assert!(f.db.folder_put(row, None, &now).expect("put"));
        let head = git(&moved, &f.repo.hooks, &["rev-parse", "HEAD"]).expect("head");
        let list = f.read_list("r1");
        assert_eq!(list["c"], json!(head), "reason: the_old_folder");
        let of = (PROJECT, WRITER);
        let then = work_repo(&f.db, &f.store, of, Some(AT)).expect("read");
        let then = then.expect("folder");
        assert_eq!(
            same_folder(&then, &f.repo.base),
            Some(true),
            "reason: what_was_kept_looked_for_elsewhere"
        );
    }

    // FOL14 (r12c §3) the project moved between the yes and the rollback: nothing is taken back
    // in the folder it left
    #[test]
    fn a_rollback_does_not_run_in_the_folder_the_project_left() {
        let Some(f) = flow() else {
            return;
        };
        let with = f.asked(&f.read_list("k1"));
        f.window.yes();
        let moved = f.repo.base.parent().expect("parent").join("moved");
        std::fs::create_dir_all(&moved).expect("folder");
        let db = f.db.clone();
        let moves = move || {
            let row = aib_store::flow::folders::FolderRow {
                id: "f1".to_owned(),
                project: PROJECT.to_owned(),
                folder: moved.display().to_string(),
                owner: "seat_new".to_owned(),
                by: "page:00".to_owned(),
                at: AT.to_owned(),
                left: "[]".to_owned(),
            };
            let now = db.folder_moment(PROJECT).expect("read");
            assert!(db.folder_put(row, None, &now).expect("put"));
        };
        *f.window.late.borrow_mut() = Some(Box::new(moves));
        f.send(&with);
        assert_eq!(f.begun(), 1, "precondition: begun");
        let running = f.db.rollback_running(PROJECT).expect("read");
        assert!(running.is_none(), "reason: holds_it_for_ever");
        assert_eq!(f.stops.n.get(), 0, "reason: sessions_stopped");
        assert_eq!(f.repo.head(), f.c, "reason: ran_in_the_old_folder");
    }
}
