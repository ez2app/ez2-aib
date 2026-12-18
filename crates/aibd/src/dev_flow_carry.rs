//! FLOW 2.4.5 B (做法 r12c §2 §3, r12d §3; 18992, afb95, aeb5c): the work done in a project's folder
//! (`old`) brought into another seat's (`new`) when the project moves there. Git only: who may,
//! and what the flow's file says of it, is the caller's ([`crate::dev_flow_folder`]).
//!
//! - Both folders are written by seats: no git runs in either before its settings are plain
//!   (`seat_worktree::read_plain`), asked again once both are held.
//! - `new`'s own branch only goes on from where it is: never reset, cleaned or stashed. The head
//!   is named by its sha, and no ref is left.
//! - What was asked before the heads came is asked again before they are merged.

use crate::dev_flow_brings::Refusal;
use crate::dev_flow_folder::same_folder;
use crate::dev_flow_rollback::{dirty, in_way, Halt};
use crate::seat_worktree::{self as wt, base_lock, git, git_code, read_plain};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most names an answer says.
const NAMES: usize = 50;
/// The tree with nothing in it, which git knows without keeping it.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// The folder the work is in and the one it goes to.
pub(crate) struct Two<'a> {
    pub old: &'a Path,
    pub new: &'a Path,
    pub hooks: &'a Path,
}

/// How `new` takes the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// It has it already.
    There,
    /// Its head is under the work's: it goes ahead.
    Ahead,
    /// Nothing was ever done in it: one merge of the two beginnings.
    Empty,
}

/// What [`look`] saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    /// The head of `old`: what is brought.
    pub main: String,
    /// The head of `new` before.
    pub was: String,
    pub how: How,
    /// How many commits come.
    pub commits: usize,
    /// The files among them GitHub runs once they are pushed: said, not refused (aeb5c).
    pub on_push: Vec<String>,
}

/// Why nothing is brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum No {
    Same,
    OldUnread(String),
    NewUnsafe(String),
    /// `new` has work of its own.
    OtherWork,
    /// `new` is in the middle of a merge; which check said so ([`Half`]).
    HalfMerged(Half),
    /// Tracked files of `new` with changes not committed.
    Dirty(Vec<String>),
    /// Files of `new` git does not track, where the work would be written.
    InWay(Vec<String>),
    /// A commit to bring adds, changes or removes a file a provider loads as settings.
    Settings(Vec<String>),
    Refused(Refusal),
    /// One of the folders moved while it was asked.
    Moved,
    Git(String),
}

/// Which check found `new` in the middle of a merge (r46, 9ad07 12-18: a red on pro13's git
/// 2.39.5 that said only `merge_left_half`). The page's code stays `merge_left_half`; this word
/// goes beside it and into aibd's log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Half {
    /// before anything: a `MERGE_HEAD` is there ([`ready`])
    MergeHead,
    /// a `MERGE_HEAD` that is not this carry's own merge ([`half`])
    NotOurs,
    /// this carry's own merge, but `new` holds more than it put there ([`abort`])
    MoreThanMerged,
    /// `merge --abort` itself failed
    AbortFailed,
    /// the merge failed and `new` is not as it was (an index lock, HEAD moved, files changed)
    NotAsItWas,
    /// r46 (9ad07 on ef765dabb): another git holds `new`'s index (its `index.lock`) where
    /// [`drop_merge_marks`] would take an empty half merge back: the marks may be that git's
    IndexLocked,
}

impl Half {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Half::MergeHead => "merge_head",
            Half::NotOurs => "not_ours",
            Half::MoreThanMerged => "more_than_merged",
            Half::AbortFailed => "abort_failed",
            Half::NotAsItWas => "not_as_it_was",
            Half::IndexLocked => "index_locked",
        }
    }
}

impl No {
    /// [`Half`]'s word when this is [`No::HalfMerged`].
    pub(crate) fn half(&self) -> Option<&'static str> {
        match self {
            No::HalfMerged(h) => Some(h.word()),
            _ => None,
        }
    }

    pub(crate) fn code(&self) -> &'static str {
        match self {
            No::Same => "same_folder",
            No::OldUnread(_) => "old_folder_unread",
            No::NewUnsafe(_) => "new_folder_unsafe",
            No::OtherWork => "folder_has_other_work",
            No::HalfMerged(_) => "merge_left_half",
            No::Dirty(_) => "new_folder_dirty",
            No::InWay(_) => "would_overwrite",
            No::Settings(_) => "settings_touched",
            No::Refused(r) => r.code,
            No::Moved => "list_changed",
            No::Git(_) => "git_failed",
        }
    }

    /// The files it names, as the repository has them; no path of this computer.
    pub(crate) fn files(&self) -> &[String] {
        match self {
            No::Dirty(f) | No::InWay(f) | No::Settings(f) => &f[..f.len().min(NAMES)],
            _ => &[],
        }
    }
}

fn halt(h: Halt) -> No {
    match h {
        Halt::Unsafe(why) => No::NewUnsafe(why),
        other => No::Git(other.code().to_owned()),
    }
}

fn says(dir: &Path, hooks: &Path, args: &[&str]) -> Result<String, No> {
    git(dir, hooks, args).map_err(No::Git)
}

fn lines(out: &str) -> Vec<String> {
    let names = out.split('\0').filter(|p| !p.is_empty());
    names.map(str::to_owned).collect()
}

/// git's yes (0) or no (1) to `args`; anything else is neither.
fn asks(dir: &Path, hooks: &Path, args: &[&str]) -> Result<bool, No> {
    match git_code(dir, hooks, args).map_err(No::Git)?.0 {
        0 => Ok(true),
        1 => Ok(false),
        c => Err(No::Git(format!("{} said {c}", args[0]))),
    }
}

/// Whether `dir` (after [`read_plain`]) has the commit `head` at or under `top`; one it does not
/// have at all is not.
pub(crate) fn holds(dir: &Path, hooks: &Path, head: &str, top: &str) -> Result<bool, No> {
    if !wt::full_sha(head) || !wt::full_sha(top) {
        return Err(No::Git("not a full head".to_owned()));
    }
    Ok(asks(dir, hooks, &["cat-file", "-e", head])?
        && asks(dir, hooks, &["cat-file", "-e", top])?
        && asks(dir, hooks, &["merge-base", "--is-ancestor", head, top])?)
}

/// The head of `dir` (after [`read_plain`]).
pub(crate) fn head_of(dir: &Path, hooks: &Path) -> Result<String, No> {
    says(dir, hooks, &["rev-parse", "--verify", "HEAD^{commit}"])
}

/// Git may run in both.
fn plain(two: &Two<'_>) -> Result<(), No> {
    read_plain(two.old).map_err(No::OldUnread)?;
    read_plain(two.new).map_err(No::NewUnsafe)
}

/// The words of the merge [`carry`] makes of `main`: a merge left half by a stop is known by them.
fn words(main: &str) -> String {
    format!("專案換資料夾:帶過來 {main}")
}

/// Whether `new` is in the middle of [`carry`]'s own merge of `main`, as a stop leaves it; of any
/// other merge, or one not read, it is refused.
fn half(new: &Path, main: &str) -> Result<bool, No> {
    let dot = new.join(".git");
    if std::fs::symlink_metadata(dot.join("MERGE_HEAD")).is_err() {
        return Ok(false);
    }
    let read = |f| wt::plain_read(&dot, f, 4096).unwrap_or_default();
    let ours = read("MERGE_HEAD").trim() == main && read("MERGE_MSG").starts_with(&words(main));
    ours.then_some(true).ok_or(No::HalfMerged(Half::NotOurs))
}

/// What a folder window of the system leaves in a folder it was opened in (18992 N2).
const LEFT_BY_A_WINDOW: [&str; 3] = [".DS_Store", "desktop.ini", "Thumbs.db"];

/// Nothing is in the folder `new` but its `.git`, what claude itself leaves in `.claude` and
/// [`LEFT_BY_A_WINDOW`].
fn bare(new: &Path) -> Result<bool, No> {
    let cannot = |e: std::io::Error| No::Git(e.to_string());
    for e in std::fs::read_dir(new).map_err(cannot)? {
        let name = e.map_err(cannot)?.file_name();
        let nobodys = LEFT_BY_A_WINDOW.iter().any(|n| name == *n);
        if name != ".git" && name != crate::seats::PROJECT_DIR && !nobodys {
            return Ok(false);
        }
    }
    Ok(!crate::seats::project_dir_loads(new))
}

/// No commit of `new` has anything in it: its head `was` is the only one, of an empty tree, and
/// the folder has nothing ([`bare`]; `begun`: but what [`carry`]'s own merge left).
fn empty(two: &Two<'_>, was: &str, begun: bool) -> Result<bool, No> {
    let (new, hooks) = (two.new, two.hooks);
    // every ref: other branches, tags, a stash, aibd's own
    let all = says(new, hooks, &["rev-list", "--all", "HEAD"])?;
    let tree = says(new, hooks, &["rev-parse", "HEAD^{tree}"])?;
    Ok(all == was && tree == EMPTY_TREE && (begun || bare(new)?))
}

/// How `new` can take the work of `old`, and what comes; nothing is written. Asked for the page,
/// and again by [`carry`] while both are held.
pub(crate) fn look(two: &Two<'_>) -> Result<Seen, No> {
    let (old, new, hooks) = (two.old, two.new, two.hooks);
    if same_folder(old, new) == Some(true) {
        return Err(No::Same);
    }
    plain(two)?;
    let main = head_of(old, hooks)?;
    // on no branch: what is merged would be nobody's
    let on_branch = asks(new, hooks, &["symbolic-ref", "-q", "HEAD"])?;
    let Some(was) = head_of(new, hooks).ok().filter(|_| on_branch) else {
        return Err(No::OtherWork);
    };
    let begun = half(new, &main)?;
    let how = if holds(new, hooks, &main, &was)? {
        How::There
    } else if holds(old, hooks, &was, &main)? {
        How::Ahead
    } else if empty(two, &was, begun)? {
        How::Empty
    } else {
        return Err(No::OtherWork);
    };
    let mut seen = Seen {
        main,
        was,
        how,
        commits: 0,
        on_push: Vec::new(),
    };
    if how == How::There {
        return Ok(seen);
    }
    comes(two, &mut seen)?;
    if !begun {
        writable(two, &seen)?;
    }
    Ok(seen)
}

/// What comes, every commit read: a settings file added and taken away again is still in a history
/// a seat could be opened at.
fn comes(two: &Two<'_>, seen: &mut Seen) -> Result<(), No> {
    let (old, hooks, main) = (two.old, two.hooks, seen.main.as_str());
    let had = match seen.how {
        How::Ahead => Some(seen.was.as_str()),
        _ => None,
    };
    let not = had.map(|h| format!("^{h}"));
    let mut args = vec!["rev-list", "--count", main];
    args.extend(not.as_deref());
    let n = says(old, hooks, &args)?;
    seen.commits = n.parse().map_err(|_| No::Git(format!("rev-list: {n}")))?;
    let names = wt::names_over(old, hooks, main, had, EMPTY_TREE).map_err(No::Git)?;
    let (loads, rest): (Vec<_>, Vec<_>) = names.into_iter().partition(|p| wt::loads_here(p));
    if !loads.is_empty() {
        return Err(No::Settings(loads));
    }
    seen.on_push = rest.into_iter().filter(|p| wt::runs_on_push(p)).collect();
    Ok(())
}

/// The files git writes in `new` as it takes the work.
fn writes(two: &Two<'_>, seen: &Seen) -> Result<Vec<String>, No> {
    let from = match seen.how {
        How::Ahead => seen.was.as_str(),
        _ => EMPTY_TREE,
    };
    let main = seen.main.as_str();
    let mut diff = vec!["diff-tree", "-r", "-z", "--name-only"];
    diff.extend(["--no-renames", from, main]);
    wt::names_z(two.old, two.hooks, &diff).map_err(No::Git)
}

/// `new` can be written: no tracked file changed, nothing untracked where a file would go.
fn writable(two: &Two<'_>, seen: &Seen) -> Result<(), No> {
    let changed = dirty(two.new, two.hooks).map_err(halt)?;
    if !changed.is_empty() {
        return Err(No::Dirty(changed));
    }
    let paths = writes(two, seen)?;
    let there = in_way(two.new, two.hooks, &seen.was, &paths).map_err(halt)?;
    if !there.is_empty() {
        return Err(No::InWay(there));
    }
    Ok(())
}

/// What [`carry`] asks while it holds both folders, before anything is fetched and again before
/// git merges: whose turn it is, a rollback. None: go on.
pub(crate) type Ask<'a> = &'a dyn Fn() -> Result<Option<Refusal>, String>;

fn asked(ask: Ask<'_>) -> Result<(), No> {
    match ask().map_err(No::Git)? {
        Some(no) => Err(No::Refused(no)),
        None => Ok(()),
    }
}

fn real(p: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(p).map_err(|e| e.to_string())
}

type Lock = Arc<Mutex<()>>;

/// The locks of the folders `dirs`, real paths: one way to take them, whichever the work goes to,
/// so that two at once do not wait for each other.
fn locks_of(mut dirs: Vec<PathBuf>) -> Result<Vec<Lock>, No> {
    dirs.sort();
    dirs.dedup();
    let all = dirs.iter().map(|d| base_lock(d));
    all.collect::<Result<_, _>>().map_err(No::Git)
}

fn take(locks: &[Lock]) -> Vec<MutexGuard<'_, ()>> {
    let all = locks.iter().map(|l| l.lock());
    all.map(|g| g.unwrap_or_else(PoisonError::into_inner))
        .collect()
}

/// Work can go on in the folder `new`: git may run there, it has a commit, is on a branch and in
/// no merge.
pub(crate) fn ready(new: &Path, hooks: &Path) -> Result<(), No> {
    read_plain(new).map_err(No::NewUnsafe)?;
    if std::fs::symlink_metadata(new.join(".git").join("MERGE_HEAD")).is_ok() {
        return Err(No::HalfMerged(Half::MergeHead));
    }
    let on_branch = asks(new, hooks, &["symbolic-ref", "-q", "HEAD"])?;
    let begun = on_branch && head_of(new, hooks).is_ok();
    begun.then_some(()).ok_or(No::OtherWork)
}

/// `then` with both folders held and nothing brought: a project said to be in `new` for the first
/// time (no `old`), or one whose `old` folder stays behind, still there or not.
pub(crate) fn hold<T>(
    old: Option<&Path>,
    new: &Path,
    hooks: &Path,
    ask: Ask<'_>,
    then: impl FnOnce() -> T,
) -> Result<T, No> {
    let mut dirs = vec![real(new).map_err(No::NewUnsafe)?];
    dirs.extend(old.and_then(|o| real(o).ok()));
    let locks = locks_of(dirs)?;
    let _held = take(&locks);
    asked(ask)?;
    ready(new, hooks)?;
    Ok(then())
}

/// How many of the commits [`look`] saw coming are of no task: in none of `of`, what each claim
/// and done put on the one before it. An error when one of them does not say where it began. Git
/// is asked of those that are among what comes only, and of none once all are found (18992 L2).
pub(crate) fn loose(
    two: &Two<'_>,
    seen: &Seen,
    of: &[(Option<String>, String)],
) -> Result<usize, No> {
    let (old, hooks) = (two.old, two.hooks);
    let list = |to: &str, from: Option<&str>, merges: &str| -> Result<BTreeSet<String>, No> {
        let not = from.map(|f| format!("^{f}"));
        let mut args = vec!["rev-list", merges, to];
        args.extend(not.as_deref());
        let out = says(old, hooks, &args)?;
        Ok(out.lines().map(str::to_owned).collect())
    };
    if seen.how == How::There {
        return Ok(0);
    }
    let had = (seen.how == How::Ahead).then_some(seen.was.as_str());
    let comes = list(&seen.main, had, "--min-parents=0")?;
    let mut rest = list(&seen.main, had, "--no-merges")?;
    for (from, to) in of.iter().filter(|(_, to)| comes.contains(to)) {
        if rest.is_empty() {
            break;
        }
        let from = from.as_deref();
        let from = from.ok_or_else(|| No::Git("a claim with no head".to_owned()))?;
        for c in list(to, Some(from), "--no-merges")? {
            rest.remove(&c);
        }
    }
    Ok(rest.len())
}

/// Whether `old` has files changed or added and not committed, claude's own trail not counted:
/// they stay there.
pub(crate) fn uncommitted(two: &Two<'_>) -> Result<bool, No> {
    if !dirty(two.old, two.hooks).map_err(halt)?.is_empty() {
        return Ok(true);
    }
    let args = ["ls-files", "-z", "--others", "--exclude-standard"];
    let names = lines(&says(two.old, two.hooks, &args)?);
    Ok(names.iter().any(|n| !trail(n)))
}

/// The work of `old` brought into `new` by `who` (name, mail), both held from before it is asked
/// till `then` is done (the flow's file: folders first, then the file). `between` runs after the
/// commits came and before they are asked about again (a test's way in). `agreed`: what the
/// person was shown: the folder is waited for, and another project's work may be merged into it
/// meanwhile, which nobody agreed to (afb95 L1, 18992 L1 on 647360b20).
pub(crate) fn carry<T>(
    two: &Two<'_>,
    who: (&str, &str),
    (ask, agreed): (Ask<'_>, Option<&Seen>),
    between: &dyn Fn(),
    then: impl FnOnce(&Seen) -> T,
) -> Result<T, No> {
    let old = real(two.old).map_err(No::OldUnread)?;
    let locks = locks_of(vec![old, real(two.new).map_err(No::NewUnsafe)?])?;
    if locks.len() < 2 {
        return Err(No::Same);
    }
    let _held = take(&locks);
    asked(ask)?;
    take_back(two)?;
    let seen = look(two)?;
    if agreed.is_some_and(|a| a.main != seen.main || a.how != seen.how) {
        return Err(No::Moved);
    }
    if seen.how != How::There {
        bring(two, who, ask, between, &seen)?;
    }
    Ok(then(&seen))
}

/// The merge a stop left half in `new`, taken back, when it is [`carry`]'s own of the same head.
fn take_back(two: &Two<'_>) -> Result<(), No> {
    plain(two)?;
    let main = head_of(two.old, two.hooks)?;
    if half(two.new, &main)? {
        abort(two, &main)?;
    }
    Ok(())
}

/// `merge --abort`, only while `new` holds what the merge of `main` put there and nothing else:
/// it would take a file added to the index since along with the merge, and say nothing (afb95 L1,
/// 18992 M2 on 22b11e414). Only an empty folder is ever in that merge, so all of it is `main`'s.
fn abort(two: &Two<'_>, main: &str) -> Result<(), No> {
    let (new, hooks) = (two.new, two.hooks);
    // what the files are is read again first: one only touched is not changed
    let _ = git_code(new, hooks, &["update-index", "-q", "--refresh"]);
    let Looked {
        files_clean,
        as_put,
        untracked,
    } = looked(two, main)?;
    if !untracked && files_clean && !as_put && empty_half(new, hooks)? {
        return drop_merge_marks(two, main);
    }
    if !as_put || untracked {
        return Err(No::HalfMerged(Half::MoreThanMerged));
    }
    let args = ["merge", "--abort"];
    git(new, hooks, &args).map_err(|_| No::HalfMerged(Half::AbortFailed))?;
    Ok(())
}

/// What [`abort`] reads of `new` against the merge of `main`.
struct Looked {
    /// no tracked file differs from the index
    files_clean: bool,
    /// the index is `main`'s and the files clean: the merge put it all there
    as_put: bool,
    /// a file nobody added is there (not [`trail`])
    untracked: bool,
}

fn looked(two: &Two<'_>, main: &str) -> Result<Looked, No> {
    let (new, hooks) = (two.new, two.hooks);
    let index = ["diff-index", "--cached", "--quiet", "--no-ext-diff", main];
    let not_inside = crate::seat_worktree::NOT_INSIDE;
    let files = ["diff-files", "--quiet", "--no-ext-diff", not_inside];
    let others = ["ls-files", "-z", "--others", "--exclude-standard"];
    let files_clean = asks(new, hooks, &files)?;
    let as_put = asks(new, hooks, &index)? && files_clean;
    let more = says(new, hooks, &others)?;
    let untracked = lines(&more).iter().any(|n| !trail(n));
    Ok(Looked {
        files_clean,
        as_put,
        untracked,
    })
}

/// r46 (9ad07 q_27d488e9, 001c4 RCPT-carry-746-001c4-pro13): git 2.39.5, what older Macs get from
/// Apple, stopped by an index lock as it begins [`carry`]'s merge, leaves `MERGE_HEAD`, `MERGE_MSG`
/// and `ORIG_HEAD` and nothing merged: HEAD where it was (`ORIG_HEAD`) and the index HEAD's. The
/// caller has seen the merge is ours ([`half`]) and the files clean, nothing new beside them.
fn empty_half(new: &Path, hooks: &Path) -> Result<bool, No> {
    let orig = wt::plain_read(&new.join(".git"), "ORIG_HEAD", 4096).unwrap_or_default();
    let head = head_of(new, hooks)?;
    if orig.trim() != head {
        return Ok(false);
    }
    asks(
        new,
        hooks,
        &["diff-index", "--cached", "--quiet", "--no-ext-diff", "HEAD"],
    )
}

/// [`empty_half`]'s merge taken back: what `merge --abort` does there, with nothing to put back,
/// is take away the merge's own marks, by hand (git 2.39.5's own abort is what the stop broke).
///
/// 9ad07 on ef765dabb: the marks must still be ours when they go.
/// - Everything [`abort`] saw is looked at again right before: the merge is ours ([`half`]),
///   nothing changed or added, HEAD where it was and the index HEAD's ([`empty_half`]). Anything
///   else now: `not_as_it_was`, nothing taken.
/// - Another git at work in the folder (its `index.lock`, a person's own `git merge` just
///   begun): `index_locked`, nothing taken. Looked at last, nearest the removal. Left open on
///   purpose (9ad07 12-18): a git that takes the lock in the few microseconds between that look
///   and the removal; no git command runs in between, and aibd cannot take git's own lock for it
///   (the stop being undone may have left one).
/// - `MERGE_HEAD` goes first: git itself says "a merge is under way" by `MERGE_HEAD` alone
///   (status, commit, `merge --abort`; `commit` reads `MERGE_MSG` only beside a `MERGE_HEAD`). A
///   stop after it leaves a folder git reads as no merge, the other two only stale words the next
///   merge writes over; the other order could leave a merge with its words gone.
fn drop_merge_marks(two: &Two<'_>, main: &str) -> Result<(), No> {
    let new = two.new;
    let again = looked(two, main)?;
    let still = matches!(half(new, main), Ok(true))
        && again.files_clean
        && !again.as_put
        && !again.untracked
        && empty_half(new, two.hooks)?;
    if !still {
        return Err(No::HalfMerged(Half::NotAsItWas));
    }
    if std::fs::symlink_metadata(new.join(".git").join("index.lock")).is_ok() {
        return Err(No::HalfMerged(Half::IndexLocked));
    }
    for f in ["MERGE_HEAD", "MERGE_MSG", "MERGE_MODE"] {
        match std::fs::remove_file(new.join(".git").join(f)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(No::HalfMerged(Half::AbortFailed)),
        }
    }
    tracing::info!("dev-flow: a carry's own empty merge (old git) taken back");
    Ok(())
}

/// A file nobody wrote as work: claude's own trail, or [`LEFT_BY_A_WINDOW`].
fn trail(name: &str) -> bool {
    let (top, last) = (name.split('/').next(), name.rsplit('/').next());
    top == Some(crate::seats::PROJECT_DIR) || last.is_some_and(|n| LEFT_BY_A_WINDOW.contains(&n))
}

fn bring(
    two: &Two<'_>,
    (name, mail): (&str, &str),
    ask: Ask<'_>,
    between: &dyn Fn(),
    seen: &Seen,
) -> Result<(), No> {
    let (new, hooks, main) = (two.new, two.hooks, seen.main.as_str());
    let from = two.old.to_string_lossy().into_owned();
    let mut args = vec!["-c", "protocol.file.allow=always", "fetch", "-q"];
    args.extend(["--no-tags", "--no-recurse-submodules", &from, main]);
    says(new, hooks, &args)?;
    between();
    let again = asked(ask);
    again?;
    if look(two)? != *seen {
        return Err(No::Moved);
    }
    let who_name = format!("user.name={name}");
    let who_mail = format!("user.email={mail}");
    let msg = words(main);
    let mut args = vec!["-c", &who_name, "-c", &who_mail];
    args.extend(["-c", "commit.gpgsign=false"]);
    args.extend(["-c", "merge.verifySignatures=false"]);
    args.extend(["-c", "gpg.program=false", "merge"]);
    if seen.how == How::Ahead {
        // what comes between the look and this: git refuses, where it would write over it
        args.extend(["--ff-only", "--no-overwrite-ignore"]);
    } else {
        args.extend(["--no-ff", "--allow-unrelated-histories", "-m", &msg]);
    }
    args.push(main);
    let paths = writes(two, seen)?;
    // only a fast-forward goes into no submodule ([`wt::has_submodule`])
    if seen.how != How::Ahead && wt::has_submodule(new, hooks).map_err(No::Git)? {
        return Err(No::Refused(Refusal {
            code: "has_submodule",
            message: "the folder has a submodule",
            more: serde_json::json!({}),
        }));
    }
    if let Err(why) = says(new, hooks, &args) {
        if half(new, main)? {
            abort(two, main)?;
        }
        // git stopped as it writes leaves no MERGE_HEAD, and files (afb95 L2): said, not cleared
        let as_it_was = wt::untouched(new, hooks, &seen.was, &paths);
        if !as_it_was {
            tracing::info!(
                code = why.code(),
                "dev-flow: a carry's merge failed and left the folder changed"
            );
        }
        let left = No::HalfMerged(Half::NotAsItWas);
        return Err(if as_it_was { why } else { left });
    }
    let now = head_of(new, hooks)?;
    let got = holds(new, hooks, main, &now)?;
    got.then_some(())
        .ok_or_else(|| No::Git("merged, and not there".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    struct Here {
        d: tempfile::TempDir,
    }

    const FREE: Ask<'static> = &|| Ok(None);

    impl Here {
        /// `old` with two commits; `new` as aibd makes a seat's own folder: one empty commit.
        fn new() -> Here {
            let d = tempfile::tempdir().expect("tempdir");
            let h = Here { d };
            std::fs::create_dir_all(h.at("hooks")).expect("hooks");
            for f in ["old", "new"] {
                std::fs::create_dir_all(h.at(f)).expect("folder");
                h.g(f, &["init", "-q"]);
                // in the folder, not only on `g`'s own argv: aibd's git on Windows goes by what
                // the person's git says there (seat_worktree::author_autocrlf)
                h.g(f, &["config", "core.autocrlf", "false"]);
            }
            h.put("old", &[("a.rs", "one\n")]);
            h.put("old", &[("a.rs", "two\n"), ("src/b.rs", "b\n")]);
            h.g("new", &["commit", "-q", "--allow-empty", "-m", "begun"]);
            h
        }

        fn at(&self, f: &str) -> PathBuf {
            self.d.path().join(f)
        }

        fn g(&self, f: &str, args: &[&str]) -> String {
            let o = Command::new("git")
                .arg("-C")
                .arg(self.at(f))
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .expect("git");
            let err = String::from_utf8_lossy(&o.stderr);
            assert!(o.status.success(), "{args:?} {err}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        }

        fn write(&self, f: &str, name: &str, words: &str) {
            let p = self.at(f).join(name);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("folder");
            std::fs::write(p, words).expect("write");
        }

        fn put(&self, f: &str, files: &[(&str, &str)]) -> String {
            for (name, words) in files {
                self.write(f, name, words);
            }
            self.g(f, &["add", "-A", "-f"]);
            self.g(f, &["commit", "-q", "--allow-empty", "-m", "c"]);
            self.head(f)
        }

        fn head(&self, f: &str) -> String {
            self.g(f, &["rev-parse", "HEAD"])
        }

        fn carry(&self, ask: Ask<'_>, between: &dyn Fn()) -> Result<How, No> {
            self.between("old", "new", ask, between)
        }

        fn between(
            &self,
            old: &str,
            new: &str,
            ask: Ask<'_>,
            between: &dyn Fn(),
        ) -> Result<How, No> {
            let (old, new, hooks) = (self.at(old), self.at(new), self.at("hooks"));
            let two = Two {
                old: &old,
                new: &new,
                hooks: &hooks,
            };
            carry(
                &two,
                ("AIB", "aib@example.com"),
                (ask, None),
                between,
                |s| s.how,
            )
        }

        fn code(&self) -> &'static str {
            match self.carry(FREE, &|| {}) {
                Ok(_) => "carried",
                Err(no) => no.code(),
            }
        }
    }

    // CAR1 an empty folder takes the work and keeps its own beginning, so a copy off it still
    // merges back; work done there goes back ahead; asked again there is nothing to do
    #[test]
    fn the_work_goes_along_and_comes_back() {
        let h = Here::new();
        let begun = h.head("new");
        assert_eq!(h.carry(FREE, &|| {}), Ok(How::Empty));
        let there = std::fs::read_to_string(h.at("new").join("src/b.rs"));
        assert_eq!(there.expect("read"), "b\n", "reason: not_brought");
        for under in [&begun, &h.head("old")] {
            h.g("new", &["merge-base", "--is-ancestor", under, "HEAD"]);
        }
        let refs = h.g("new", &["for-each-ref", "--format=%(refname)"]);
        assert_eq!(refs, "refs/heads/main", "reason: a_ref_left");
        assert_eq!(h.carry(FREE, &|| {}), Ok(How::There));
        let head = h.put("new", &[("c.rs", "c\n")]);
        let back = h.between("new", "old", FREE, &|| {});
        assert_eq!(back, Ok(How::Ahead), "reason: not_ahead");
        assert_eq!(h.head("old"), head);
    }

    // CAR2 a folder with work of its own is not used: a commit, another branch, a stash, a file
    // no commit has, a head on no branch; claude's own trail is no work
    #[test]
    fn a_folder_with_other_work_is_not_used() {
        let other = |put: &dyn Fn(&Here)| {
            let h = Here::new();
            put(&h);
            h.code()
        };
        let no = "folder_has_other_work";
        let commit = other(&|h| drop(h.put("new", &[("x.rs", "x\n")])));
        assert_eq!(commit, no, "reason: a_commit");
        let branch = other(&|h| {
            h.g("new", &["checkout", "-q", "-b", "other"]);
            h.put("new", &[("x.rs", "x\n")]);
            h.g("new", &["checkout", "-q", "main"]);
        });
        assert_eq!(branch, no, "reason: another_branch");
        let stash = other(&|h| {
            h.write("new", "x.rs", "x\n");
            h.g("new", &["stash", "-q", "-u"]);
        });
        assert_eq!(stash, no, "reason: a_stash");
        let file = other(&|h| h.write("new", "notes.txt", "x\n"));
        assert_eq!(file, no, "reason: a_file");
        let off = other(&|h| drop(h.g("new", &["checkout", "-q", "--detach"])));
        assert_eq!(off, no, "reason: on_no_branch");
        let trail = other(&|h| h.write("new", ".claude/.cc-writes", ""));
        assert_eq!(trail, "carried", "reason: claudes_own_trail");
        let window = other(&|h| h.write("new", ".DS_Store", "x"));
        assert_eq!(window, "carried", "reason: left_by_a_window");
        let loads = other(&|h| h.write("new", ".claude/settings.json", "{}"));
        assert_eq!(loads, no, "reason: settings_there");
    }

    // CAR3 a settings file in any commit, added and taken away again too, is not brought; what
    // GitHub runs is said
    #[test]
    fn settings_in_any_commit_are_not_brought() {
        let h = Here::new();
        h.put("old", &[(".github/workflows/ci.yml", "on: push\n")]);
        let (old, new, hooks) = (h.at("old"), h.at("new"), h.at("hooks"));
        let two = Two {
            old: &old,
            new: &new,
            hooks: &hooks,
        };
        let seen = look(&two).expect("look");
        assert_eq!(seen.on_push, [".github/workflows/ci.yml"]);
        assert_eq!(seen.commits, 3);
        h.put("old", &[("CLAUDE.md", "x\n")]);
        h.g("old", &["rm", "-q", "CLAUDE.md"]);
        h.put("old", &[]);
        let no = look(&two).expect_err("reason: brought_settings");
        assert_eq!(no, No::Settings(vec!["CLAUDE.md".to_owned()]));
        assert_eq!(h.code(), "settings_touched");
        assert_eq!(h.g("new", &["rev-list", "--all", "--count"]), "1");
    }

    // CAR4 a folder whose settings would run a program is not read and not written, the new one
    // as the old one; one gone is not read
    #[test]
    fn neither_folder_is_used_unless_its_settings_are_plain() {
        for (f, want) in [("old", "old_folder_unread"), ("new", "new_folder_unsafe")] {
            let h = Here::new();
            let ran = h.at("ran");
            let cmd = format!("touch '{}'", ran.display());
            h.g(f, &["config", "filter.x.smudge", &cmd]);
            h.g(f, &["config", "merge.x.driver", &cmd]);
            assert_eq!(h.code(), want);
            assert!(!ran.exists(), "reason: ran_it {f}");
            std::fs::remove_dir_all(h.at(f)).expect("gone");
            assert_eq!(h.code(), want, "reason: gone");
        }
        // one that has the work already: nothing else reads it after (aeb5c M3)
        let h = Here::new();
        assert_eq!(h.code(), "carried");
        h.g("new", &["config", "filter.x.smudge", "true"]);
        assert_eq!(h.code(), "new_folder_unsafe", "reason: there_and_unread");
    }

    // CAR5 asked again once the commits came: a turn begun, a file put where one goes, the head
    // moved; nothing is merged and nothing is lost
    #[test]
    fn it_is_asked_again_before_it_is_merged() {
        let h = Here::new();
        let begun = h.head("new");
        let times = std::cell::Cell::new(0usize);
        let second = || {
            times.set(times.get() + 1);
            let no = crate::dev_flow_folder::busy("seat_aaaaa1111");
            Ok((times.get() > 1).then_some(no))
        };
        let no = h.carry(&second, &|| {});
        let no = no.expect_err("reason: not_asked_again");
        assert_eq!(no.code(), "author_busy");
        let put = || h.write("new", "a.rs", "mine\n");
        let no = h.carry(FREE, &put).expect_err("reason: merged_over_it");
        assert_eq!(no, No::OtherWork);
        let mine = std::fs::read_to_string(h.at("new").join("a.rs"));
        assert_eq!(mine.expect("read"), "mine\n", "reason: lost");
        std::fs::remove_file(h.at("new").join("a.rs")).expect("away");
        let more = || drop(h.put("old", &[("z.rs", "z\n")]));
        let no = h.carry(FREE, &more).expect_err("reason: another_head");
        assert_eq!(no, No::Moved);
        assert_eq!(h.head("new"), begun, "reason: merged");
        // git does not begin, and the index is another git's, or of one stopped as it wrote:
        // never said to be as it was (afb95 L2)
        let lock = || h.write("new", ".git/index.lock", "");
        let no = h.carry(FREE, &lock);
        // a newer git refuses before it begins (not as it was); an old one (2.39.5) leaves its
        // empty half, and the lock keeps aibd from taking the half back (IndexLocked, 9ad07
        // 12-18): its marks stay where git left them
        assert!(
            matches!(
                no,
                Err(No::HalfMerged(Half::NotAsItWas | Half::IndexLocked))
            ),
            "reason: called_unchanged {no:?}"
        );
        if no == Err(No::HalfMerged(Half::IndexLocked)) {
            assert!(
                h.at("new").join(".git/MERGE_HEAD").exists(),
                "reason: marks_taken_under_a_lock"
            );
            // (not written as the code's own list: knife XH8 anchors on that line)
            for f in ["MERGE_MODE", "MERGE_MSG", "MERGE_HEAD"] {
                let _ = std::fs::remove_file(h.at("new").join(".git").join(f));
            }
        }
        std::fs::remove_file(h.at("new").join(".git/index.lock")).expect("away");
        assert_eq!(h.code(), "carried");
    }

    // r46: the code stays merge_left_half; which check said it goes beside it
    #[test]
    fn a_half_merge_says_which_check_found_it() {
        let words: Vec<&str> = [
            Half::MergeHead,
            Half::NotOurs,
            Half::MoreThanMerged,
            Half::AbortFailed,
            Half::NotAsItWas,
            Half::IndexLocked,
        ]
        .iter()
        .map(|h| {
            assert_eq!(
                No::HalfMerged(*h).code(),
                "merge_left_half",
                "reason: code_changed"
            );
            No::HalfMerged(*h).half().expect("reason: half_not_said")
        })
        .collect();
        let mut all = words.clone();
        all.sort_unstable();
        all.dedup();
        assert_eq!(
            all.len(),
            words.len(),
            "reason: two_checks_one_word {words:?}"
        );
        assert_eq!(No::OtherWork.half(), None, "reason: half_on_another");
    }

    // CAR6 going ahead, a file git ignores where one goes stops it, and one changed
    #[test]
    fn a_file_in_the_way_is_never_written_over() {
        let h = Here::new();
        assert_eq!(h.code(), "carried");
        h.put("new", &[("c.rs", "c\n")]);
        h.write("old", ".git/info/exclude", "c.rs\n");
        h.write("old", "c.rs", "mine\n");
        let no = h.between("new", "old", FREE, &|| {});
        assert_eq!(no, Err(No::InWay(vec!["c.rs".to_owned()])));
        std::fs::remove_file(h.at("old").join("c.rs")).expect("away");
        // one where the folder of a file goes (afb95, 18992, aeb5c M1)
        h.put("new", &[("lib/x.rs", "x\n")]);
        h.write("old", ".git/info/exclude", "lib\n");
        h.write("old", "lib", "mine\n");
        let no = h.between("new", "old", FREE, &|| {});
        assert_eq!(no, Err(No::InWay(vec!["lib".to_owned()])));
        let mine = std::fs::read_to_string(h.at("old").join("lib"));
        assert_eq!(mine.expect("read"), "mine\n", "reason: lost");
        std::fs::remove_file(h.at("old").join("lib")).expect("away");
        h.write("old", "a.rs", "changed\n");
        let no = h.between("new", "old", FREE, &|| {});
        assert_eq!(no, Err(No::Dirty(vec!["a.rs".to_owned()])));
    }

    // CAR7 a stop in the middle of it: asked again it goes through; another merge left half is
    // the seat's to end
    #[test]
    fn its_own_merge_left_half_is_taken_back_and_no_other() {
        let h = Here::new();
        let main = h.head("old");
        let stopped = |words: &str| {
            let from = h.at("old").to_string_lossy().into_owned();
            h.g("new", &["fetch", "-q", "--no-tags", &from, &main]);
            let mut args = vec!["merge", "--no-ff", "--no-commit"];
            args.extend(["--allow-unrelated-histories", "-m", words, &main]);
            h.g("new", &args);
        };
        stopped("mine");
        assert_eq!(h.code(), "merge_left_half", "reason: took_back_another");
        h.g("new", &["merge", "--abort"]);
        stopped(&words(&main));
        // work put there since is not taken away with it (afb95 L1, 18992 M2): added, or not yet
        h.write("new", "mine.rs", "mine\n");
        assert_eq!(h.code(), "merge_left_half", "reason: a_file_unseen");
        h.g("new", &["add", "mine.rs"]);
        assert_eq!(h.code(), "merge_left_half", "reason: an_added_file_unseen");
        let mine = std::fs::read_to_string(h.at("new").join("mine.rs"));
        assert_eq!(mine.expect("read"), "mine\n", "reason: lost");
        h.g("new", &["rm", "-q", "-f", "mine.rs"]);
        h.write("new", "a.rs", "mine\n");
        assert_eq!(h.code(), "merge_left_half", "reason: a_change_unseen");
        h.g("new", &["checkout", "-q", "--", "a.rs"]);
        assert_eq!(h.code(), "carried", "reason: stays_half");
        assert_eq!(h.g("new", &["status", "--porcelain"]), "");
    }

    // r46 (9ad07 q_27d488e9): old git stopped by an index lock leaves its marks and nothing merged;
    // planted as it leaves them, so this runs on any git. Taken back only when the merge is ours
    // (MERGE_HEAD, MERGE_MSG), HEAD has not moved and nothing is changed or added.
    #[test]
    fn an_empty_half_merge_of_old_git_is_taken_back_only_when_it_is_ours_and_clean() {
        let h = Here::new();
        let main = h.head("old");
        let begun = h.head("new");
        let from = h.at("old").to_string_lossy().into_owned();
        h.g("new", &["fetch", "-q", "--no-tags", &from, &main]);
        let plant = |head: &str, msg: &str, orig: &str| {
            h.write("new", ".git/MERGE_HEAD", &format!("{head}\n"));
            h.write("new", ".git/MERGE_MSG", &format!("{msg}\n"));
            h.write("new", ".git/MERGE_MODE", "no-ff");
            h.write("new", ".git/ORIG_HEAD", &format!("{orig}\n"));
        };
        let ours = words(&main);
        // another head's merge
        plant(&begun, &ours, &begun);
        assert_eq!(h.code(), "merge_left_half", "reason: another_head_taken");
        // another merge's words
        plant(&main, "mine", &begun);
        assert_eq!(h.code(), "merge_left_half", "reason: other_words_taken");
        // HEAD moved since the merge began
        plant(&main, &ours, &main);
        assert_eq!(h.code(), "merge_left_half", "reason: moved_head_taken");
        // a file put there, then added to the index
        plant(&main, &ours, &begun);
        h.write("new", "mine.rs", "mine\n");
        assert_eq!(h.code(), "merge_left_half", "reason: new_file_taken");
        // said by the first look itself, not only by the one right before the marks go
        let first = h.carry(FREE, &|| {}).err().and_then(|n| n.half());
        assert_eq!(
            first,
            Some("more_than_merged"),
            "reason: first_look_let_it_by"
        );
        h.g("new", &["add", "mine.rs"]);
        assert_eq!(h.code(), "merge_left_half", "reason: added_file_taken");
        h.g("new", &["rm", "-q", "--cached", "mine.rs"]);
        std::fs::remove_file(h.at("new").join("mine.rs")).expect("away");
        // 9ad07 on ef765dabb: another git's index lock beside it: its marks may be what we see
        h.write("new", ".git/index.lock", "");
        let no = h
            .carry(FREE, &|| {})
            .expect_err("reason: taken_under_a_lock");
        assert_eq!(no.half(), Some("index_locked"), "reason: lock_not_said");
        assert!(
            h.at("new").join(".git/MERGE_HEAD").exists(),
            "reason: marks_taken_under_a_lock"
        );
        std::fs::remove_file(h.at("new").join(".git/index.lock")).expect("away");
        // ours, unmoved, clean: taken back and carried
        assert_eq!(h.code(), "carried", "reason: stays_half");
        assert!(!h.at("new").join(".git/MERGE_HEAD").exists());
        assert_eq!(h.g("new", &["status", "--porcelain"]), "");
    }

    // 9ad07 on ef765dabb: the marks are looked at again right before they go, and MERGE_HEAD
    // goes first, so a stop halfway leaves what git reads as no merge
    #[test]
    fn the_empty_half_is_looked_at_again_and_merge_head_goes_first() {
        let h = Here::new();
        let main = h.head("old");
        let begun = h.head("new");
        let (old, new, hooks) = (h.at("old"), h.at("new"), h.at("hooks"));
        let two = Two {
            old: &old,
            new: &new,
            hooks: &hooks,
        };
        let from = old.to_string_lossy().into_owned();
        h.g("new", &["fetch", "-q", "--no-tags", &from, &main]);
        h.write("new", ".git/MERGE_HEAD", &format!("{main}\n"));
        h.write("new", ".git/MERGE_MSG", &format!("{}\n", words(&main)));
        h.write("new", ".git/ORIG_HEAD", &format!("{begun}\n"));
        // something came after the first look: the second one sees it, nothing goes
        h.write("new", "late.rs", "late\n");
        let no = drop_merge_marks(&two, &main).expect_err("reason: not_looked_again");
        assert_eq!(no.half(), Some("not_as_it_was"));
        assert!(
            new.join(".git/MERGE_HEAD").exists(),
            "reason: taken_unlooked"
        );
        std::fs::remove_file(new.join("late.rs")).expect("away");
        // a stop halfway (MERGE_MODE cannot go): MERGE_HEAD is gone already, git sees no merge
        std::fs::create_dir_all(new.join(".git/MERGE_MODE/x")).expect("a folder");
        let no = drop_merge_marks(&two, &main).expect_err("reason: mode_went");
        assert_eq!(no.half(), Some("abort_failed"));
        assert!(
            !new.join(".git/MERGE_HEAD").exists(),
            "reason: merge_head_not_first"
        );
        assert_eq!(h.g("new", &["status", "--porcelain"]), "");
    }

    // CAR9 (afb95 L1, 18992 L1 on 647360b20) while the folder was waited for another project's
    // work was merged into it: what the person saw is not what would come, and nothing does
    #[test]
    fn work_merged_while_it_waited_is_not_brought_unseen() {
        let h = Here::new();
        let (old, new, hooks) = (h.at("old"), h.at("new"), h.at("hooks"));
        let two = Two {
            old: &old,
            new: &new,
            hooks: &hooks,
        };
        let begun = h.head("new");
        let agreed = look(&two).expect("look");
        // once: a second one would be found by the look before the merge too
        let put = std::cell::Cell::new(false);
        let late = || {
            if !put.replace(true) {
                h.put("old", &[("late.rs", "late\n")]);
            }
            Ok(None)
        };
        let who = ("AIB", "aib@example.com");
        let got = carry(&two, who, (&late, Some(&agreed)), &|| {}, |s| s.how);
        assert_eq!(got, Err(No::Moved), "reason: brought_unseen");
        assert_eq!(h.head("new"), begun);
        let now = look(&two).expect("look");
        let got = carry(&two, who, (FREE, Some(&now)), &|| {}, |s| s.how);
        assert_eq!(got, Ok(How::Empty));
    }

    // CAR8 two at once, each the other way, do not wait for each other for ever
    #[test]
    fn two_moves_the_other_way_round_both_end() {
        let h = Here::new();
        assert_eq!(h.code(), "carried");
        // the same one first, whichever the work goes to: what the runs below seldom meet
        let order = |a: &str, b: &str| {
            let dirs = vec![real(&h.at(a)).expect("a"), real(&h.at(b)).expect("b")];
            locks_of(dirs).expect("locks")
        };
        let (there, back) = (order("old", "new"), order("new", "old"));
        let same = there.len() == 2 && Arc::ptr_eq(&there[0], &back[0]);
        assert!(same, "reason: taken_in_another_order");
        std::thread::scope(|s| {
            let runs: Vec<_> = [("old", "new"), ("new", "old")]
                .into_iter()
                .map(|(a, b)| {
                    let h = &h;
                    s.spawn(move || (0..8).all(|_| h.between(a, b, &|| Ok(None), &|| {}).is_ok()))
                })
                .collect();
            for r in runs {
                assert!(r.join().expect("end"), "reason: one_refused");
            }
        });
    }
}
