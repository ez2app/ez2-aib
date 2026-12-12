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
use std::path::{Path, PathBuf};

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
    /// `new` is in the middle of a merge.
    HalfMerged,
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

impl No {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            No::Same => "same_folder",
            No::OldUnread(_) => "old_folder_unread",
            No::NewUnsafe(_) => "new_folder_unsafe",
            No::OtherWork => "folder_has_other_work",
            No::HalfMerged => "merge_left_half",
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

fn head_of(dir: &Path, hooks: &Path) -> Result<String, No> {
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
    ours.then_some(true).ok_or(No::HalfMerged)
}

/// Nothing is in the folder `new` but its `.git` and what claude itself leaves in `.claude`.
fn bare(new: &Path) -> Result<bool, No> {
    let cannot = |e: std::io::Error| No::Git(e.to_string());
    for e in std::fs::read_dir(new).map_err(cannot)? {
        let name = e.map_err(cannot)?.file_name();
        if name != ".git" && name != crate::seats::PROJECT_DIR {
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

/// `new` can be written: no tracked file changed, nothing untracked where a file would go.
fn writable(two: &Two<'_>, seen: &Seen) -> Result<(), No> {
    let changed = dirty(two.new, two.hooks).map_err(halt)?;
    if !changed.is_empty() {
        return Err(No::Dirty(changed));
    }
    let from = match seen.how {
        How::Ahead => seen.was.as_str(),
        _ => EMPTY_TREE,
    };
    let main = seen.main.as_str();
    let mut diff = vec!["diff-tree", "-r", "-z", "--name-only"];
    diff.extend(["--no-renames", from, main]);
    let paths = lines(&says(two.old, two.hooks, &diff)?);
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

/// The work of `old` brought into `new` by `who` (name, mail), both held from before it is asked
/// till `then` is done (the flow's file: folders first, then the file). `between` runs after the
/// commits came and before they are asked about again (a test's way in).
pub(crate) fn carry<T>(
    two: &Two<'_>,
    who: (&str, &str),
    ask: Ask<'_>,
    between: &dyn Fn(),
    then: impl FnOnce(&Seen) -> T,
) -> Result<T, No> {
    // one way to take both, whichever goes to which: two at once do not wait for each other
    let mut dirs: Vec<PathBuf> = Vec::new();
    let real = |p: &Path| std::fs::canonicalize(p).map_err(|e| e.to_string());
    dirs.push(real(two.old).map_err(No::OldUnread)?);
    dirs.push(real(two.new).map_err(No::NewUnsafe)?);
    dirs.sort();
    if dirs[0] == dirs[1] {
        return Err(No::Same);
    }
    let first = base_lock(&dirs[0]).map_err(No::Git)?;
    let second = base_lock(&dirs[1]).map_err(No::Git)?;
    let _first = first.lock().unwrap_or_else(|e| e.into_inner());
    let _second = second.lock().unwrap_or_else(|e| e.into_inner());
    asked(ask)?;
    take_back(two)?;
    let seen = look(two)?;
    if seen.how != How::There {
        bring(two, who, ask, between, &seen)?;
    }
    Ok(then(&seen))
}

/// The merge a stop left half in `new`, taken back, when it is [`carry`]'s own of the same head.
fn take_back(two: &Two<'_>) -> Result<(), No> {
    plain(two)?;
    if half(two.new, &head_of(two.old, two.hooks)?)? {
        abort(two)?;
    }
    Ok(())
}

fn abort(two: &Two<'_>) -> Result<(), No> {
    let args = ["merge", "--abort"];
    git(two.new, two.hooks, &args).map_err(|_| No::HalfMerged)?;
    Ok(())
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
    asked(ask)?;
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
        args.push("--ff-only");
    } else {
        args.extend(["--no-ff", "--allow-unrelated-histories", "-m", &msg]);
    }
    args.push(main);
    if let Err(why) = says(new, hooks, &args) {
        // a merge git never began has nothing to take back
        if half(new, main)? {
            abort(two)?;
        }
        return Err(why);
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
            self.from_to("old", "new", ask, between)
        }

        fn from_to(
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
            carry(&two, ("AIB", "aib@example.com"), ask, between, |s| s.how)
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
        let back = h.from_to("new", "old", FREE, &|| {});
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
        let no = h.carry(&second, &|| {}).expect_err("reason: not_asked_again");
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
    }

    // CAR6 going ahead, a file git ignores where one goes stops it, and one changed
    #[test]
    fn a_file_in_the_way_is_never_written_over() {
        let h = Here::new();
        assert_eq!(h.code(), "carried");
        h.put("new", &[("c.rs", "c\n")]);
        h.write("old", ".git/info/exclude", "c.rs\n");
        h.write("old", "c.rs", "mine\n");
        let no = h.from_to("new", "old", FREE, &|| {});
        assert_eq!(no, Err(No::InWay(vec!["c.rs".to_owned()])));
        std::fs::remove_file(h.at("old").join("c.rs")).expect("away");
        h.write("old", "a.rs", "changed\n");
        let no = h.from_to("new", "old", FREE, &|| {});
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
        assert_eq!(h.code(), "carried", "reason: stays_half");
        assert_eq!(h.g("new", &["status", "--porcelain"]), "");
    }

    // CAR8 two at once, each the other way, do not wait for each other for ever
    #[test]
    fn two_moves_the_other_way_round_both_end() {
        let h = Here::new();
        assert_eq!(h.code(), "carried");
        std::thread::scope(|s| {
            let runs: Vec<_> = [("old", "new"), ("new", "old")]
                .into_iter()
                .map(|(a, b)| {
                    let h = &h;
                    s.spawn(move || (0..8).all(|_| h.from_to(a, b, &|| Ok(None), &|| {}).is_ok()))
                })
                .collect();
            for r in runs {
                assert!(r.join().expect("end"), "reason: one_refused");
            }
        });
    }
}
