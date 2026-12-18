//! Single-worker knife executor (DESIGN-swift-knife-08de5-1129 r4, slice 1).
//!
//! Runs knives in an isolated temporary root (`--from-commit <sha>` or `--from-worktree`),
//! never mutating the caller's working tree. Supports both Cargo knives and direct Node
//! page knives (`apps/web/...` -> `node apps/web/test/ws-static.test.cjs`).

use crate::anchor::{apply, count, line_ends, restored};
use crate::names::panic_lines;
use crate::outcome::{
    decide, decide_noop, not_run_in, Leftovers, Noop, Outcome, Run, Verdict, Why,
};
use crate::read_sh::{parse_sh, ShItem};
use crate::resume::{
    crate_key_for, hash_whole_tree, knife_uid, ResumeConfig, ResumeLedger, ResumeState,
};
use crate::spec::{parse as parse_spec, Knife};
use aib_sys::run_group::run_with_timeout_dropping;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MARKER_FILE: &str = ".aib-knife-root";
const PAGE_TIMEOUT_S: u64 = 60;

/// Source tree mode for the temporary root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Commit(String),
    Worktree,
    /// The caller's tree itself, as `scripts/knife.py` did: one line changed, the command run
    /// with the caller's environment and build folder, the file put back. One worker. A run that
    /// was killed half way is put back by the next one (see [`Journal`]).
    InPlace,
}

/// Four-category summary counts (DESIGN-swift-knife-08de5-1129 r4 §2 / §10.5).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    pub bit: usize,
    pub survived: usize,
    pub not_fallen: usize,
    pub not_run: usize,
    /// The file left on this system before its first knife (an [`ShItem::EndsHere`]), as bash
    /// does: nothing ran and nothing is wrong. Said on a line of its own, never as BIT.
    pub left_here: bool,
    /// The file's controls ([`ShItem::Control`]), green and red; one with no verdict is in
    /// `not_run`.
    pub control_green: usize,
    pub control_red: usize,
    /// Of `not_run`: knives not judged because the command with no knife in was not green
    /// (PV22 A2, 001c4 12-15: ws-static red on its own after 23:00 made every page knife "bite").
    pub baseline_red: usize,
    /// Of `bit`: taken from the resume ledger, not run this time (afb95 N1, 12-16). The ledger
    /// saves time, it is not evidence: a receipt for a merge or a swap counts only with 0 here.
    pub reused: usize,
}

impl Summary {
    /// Every knife of the file, whatever became of it, and each control with no verdict.
    pub fn total(&self) -> usize {
        self.bit + self.survived + self.not_fallen + self.not_run
    }

    /// Exit code aligned with `outcome::exit_code`:
    /// 0 = all BIT and noop ran; 4 = all BIT and noop skipped; 1 = any red / not-run / empty.
    pub fn exit_code(&self, noop_ran: bool, total: usize) -> i32 {
        if self.control_red > 0 {
            return 1;
        }
        if total == 0 && self.left_here {
            return 0;
        }
        // a file of controls only, every one green (one with no verdict is in `total`)
        if total == 0 && self.control_green > 0 {
            return 0;
        }
        if total == 0 || self.not_run > 0 || self.survived > 0 || self.not_fallen > 0 {
            return 1;
        }
        if noop_ran {
            0
        } else {
            4
        }
    }
}

/// An isolated temporary root guarded by a random-token marker file and `Drop`.
pub struct TempRoot {
    pub path: PathBuf,
    token: String,
}

impl TempRoot {
    pub fn create(prefix: &str) -> std::io::Result<Self> {
        let mut rnd = [0u8; 8];
        getrandom::fill(&mut rnd).map_err(|e| std::io::Error::other(format!("getrandom: {e}")))?;
        let token: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let path = std::env::temp_dir().join(format!("{prefix}-{token}"));
        fs::create_dir_all(&path)?;
        fs::write(path.join(MARKER_FILE), &token)?;
        let r = Self { path, token };
        let _ = fs::create_dir_all(r.worker_home());
        let _ = fs::create_dir_all(r.worker_tmp());
        Ok(r)
    }

    pub fn target_dir(&self) -> PathBuf {
        self.path.join("target")
    }

    pub fn worker_home(&self) -> PathBuf {
        self.path.join(".worker-home")
    }

    pub fn worker_tmp(&self) -> PathBuf {
        self.path.join(".worker-tmp")
    }

    /// Remove only if the marker file inside `self.path` still holds `self.token`.
    pub fn cleanup(self) {
        drop(self);
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let marker = self.path.join(MARKER_FILE);
        if fs::read_to_string(&marker).ok().as_deref() == Some(self.token.as_str()) {
            make_writable(&self.path);
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Give the owner back write (and, on folders, read and enter) on everything under `root`, never
/// following a link: a test that leaves a read-only folder in `.worker-tmp` made `remove_dir_all`
/// stop half way and left about 9 GB a root behind (9ad07 12-17, ledger row ①). Only for the
/// engine's own temp root (its marker checked by the caller); a link is left as it is, so nothing
/// outside the root changes mode. Errors are skipped: removal says what is left.
pub fn make_writable(root: &Path) {
    let mut todo = vec![root.to_path_buf()];
    while let Some(p) = todo.pop() {
        let Ok(md) = fs::symlink_metadata(&p) else {
            continue;
        };
        if md.file_type().is_symlink() {
            continue;
        }
        let perm = md.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perm = perm;
            let want = perm.mode() | if md.is_dir() { 0o700 } else { 0o200 };
            if want != perm.mode() {
                perm.set_mode(want);
                let _ = fs::set_permissions(&p, perm);
            }
        }
        #[cfg(not(unix))]
        if perm.readonly() {
            clear_read_only(&p, perm);
        }
        if md.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                todo.extend(rd.flatten().map(|e| e.path()));
            }
        }
    }
}

/// Windows: a read-only file cannot be removed; the attribute is all there is to clear (the file
/// is one of the engine's own temp root, so "writable by everyone" is not a question here).
#[cfg(not(unix))]
#[allow(clippy::permissions_set_readonly_false)]
fn clear_read_only(p: &Path, mut perm: fs::Permissions) {
    perm.set_readonly(false);
    let _ = fs::set_permissions(p, perm);
}

/// The first line of a restore note: its form. A note of an older form has no bytes put there.
const NOTE_HEAD: &[u8] = b"aib-knife restore 3\n";

/// One file changed in place: its path in the tree, its own bytes, and the bytes put there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noted<'a> {
    pub rel: &'a str,
    pub orig: &'a [u8],
    pub new: &'a [u8],
}

/// What a noted file holds now.
#[derive(Debug, PartialEq, Eq)]
enum Now {
    /// Its own bytes.
    Own,
    /// What was put there, or the start of either text (nothing included): a write cut short.
    Ours,
    /// Anything else: somebody changed it since. It is not ours to write.
    Changed,
}

fn now_is(cur: &[u8], f: &Noted<'_>) -> Now {
    if cur == f.orig {
        Now::Own
    } else if f.new.starts_with(cur) || f.orig.starts_with(cur) {
        Now::Ours
    } else {
        Now::Changed
    }
}

/// The files changed in place, kept beside the build (`<root>/target/aib-knife/`) while the change
/// is in. They are put back by the run itself, also when it is asked to stop ([`aib_sys::stop`]),
/// and by the next one (or `aib-knife --restore`) after a run that was killed; always by looking
/// at what each file holds now first ([`Now`]): a text written there since is never lost (afb95
/// 12-12 M1). One run at a time: the folder is locked, and the lock goes with the process. This
/// guards against a mistake, not against another program of the same account.
pub struct Journal {
    root: PathBuf,
    path: PathBuf,
    lock: fs::File,
}

impl Drop for Journal {
    /// Let go of the lock by name: a child another thread is starting holds every open file of this
    /// process until it runs its program, so closing ours alone leaves the tree locked a moment more.
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}

impl Journal {
    /// Lock the tree for this run and put back what an earlier run left changed (their paths).
    pub fn open(root: &Path) -> Result<(Self, Vec<String>), String> {
        let dir = root.join("target").join("aib-knife");
        fs::create_dir_all(&dir).map_err(|e| format!("in place: {}: {e}", dir.display()))?;
        let lock = fs::File::create(dir.join("lock")).map_err(|e| format!("in place: {e}"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                return Err("in place: another aib-knife runs in this tree".into());
            }
            Err(fs::TryLockError::Error(e)) => return Err(format!("in place: lock: {e}")),
        }
        let j = Self {
            root: root.to_path_buf(),
            path: dir.join("restore"),
            lock,
        };
        let back = j.put_back()?;
        Ok((j, back))
    }

    /// Put every noted file back and take the note away: the paths written. No note: none. The
    /// whole note is read and every file looked at before the first one is written; one that
    /// somebody changed since stops all of it, with the note kept and its own text beside it.
    pub fn put_back(&self) -> Result<Vec<String>, String> {
        let note = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("in place: {}: {e}", self.path.display())),
        };
        let files = read_note(&note).map_err(|e| self.with_note(&e))?;
        let (mut seen, mut ours, mut changed) = (Vec::new(), Vec::new(), Vec::new());
        for f in &files {
            let file = resolve_safe_target(&self.root, f.rel).map_err(|e| self.with_note(&e))?;
            if seen.contains(&file) {
                return Err(format!("in place: {} is in the restore note twice", f.rel));
            }
            let cur = fs::read(&file)
                .map_err(|e| self.with_note(&format!("in place: {}: {e}", f.rel)))?;
            match now_is(&cur, f) {
                Now::Own => {}
                Now::Ours => ours.push((file.clone(), f)),
                Now::Changed => changed.push(f),
            }
            seen.push(file);
        }
        if !changed.is_empty() {
            return Err(self.not_ours(&changed));
        }
        for (file, f) in &ours {
            // on the disk before the note goes: a power cut between the two leaves one of them
            fs::File::create(file)
                .and_then(|mut w| w.write_all(f.orig).and_then(|()| w.sync_all()))
                .map_err(|e| format!("in place: {}: {e}", f.rel))?;
            let b = fs::read(file).map_err(|e| format!("in place: {}: {e}", f.rel))?;
            if !restored(f.orig, &b) {
                return Err(format!("in place: {} does not read back as it was", f.rel));
            }
        }
        fs::remove_file(&self.path)
            .map_err(|e| format!("in place: {}: {e}", self.path.display()))?;
        Ok(ours.iter().map(|(_, f)| f.rel.to_owned()).collect())
    }

    /// `said`, and where the note is: it holds each file's own text (afb95 12-12 N2).
    fn with_note(&self, said: &str) -> String {
        format!(
            "{said}\n  nothing was written; each file's text before the knife is in {}",
            self.path.display()
        )
    }

    /// The words for files somebody changed since, each one's own text written beside the note.
    fn not_ours(&self, changed: &[&Noted<'_>]) -> String {
        let mut said = String::from(
            "in place: changed by somebody since the knife went in, so nothing was written:",
        );
        for (i, f) in changed.iter().enumerate() {
            let kept = self.path.with_extension(format!("own-{i}"));
            let at = match fs::write(&kept, f.orig) {
                Ok(()) => kept.display().to_string(),
                Err(e) => format!("not written ({e}); it is in the note"),
            };
            said.push_str(&format!("\n  {}: its text before the knife: {at}", f.rel));
        }
        said.push_str(&format!(
            "\n  look for the knife's line in each, then delete {}",
            self.path.display()
        ));
        said
    }

    /// Before the first of `files` is changed: all of them in one note, flushed and moved into
    /// place whole. A file named twice is refused (its second bytes could be changed ones), and
    /// so is a path the note could not hold on a line.
    pub fn note_all(&self, files: &[Noted<'_>]) -> Result<(), String> {
        if files.is_empty() {
            return Err("in place: no file to note".into());
        }
        let mut seen: Vec<PathBuf> = Vec::with_capacity(files.len());
        let mut b = NOTE_HEAD.to_vec();
        for f in files {
            if f.rel.contains('\n') {
                return Err(format!("in place: a path with a line break: {:?}", f.rel));
            }
            let file = resolve_safe_target(&self.root, f.rel)?;
            if seen.contains(&file) {
                return Err(format!("in place: {} is named twice", f.rel));
            }
            seen.push(file);
            let lens = format!("{}\n{}\n{}\n", f.rel, f.orig.len(), f.new.len());
            b.extend_from_slice(lens.as_bytes());
            b.extend_from_slice(f.orig);
            b.extend_from_slice(f.new);
        }
        let tmp = self.path.with_extension("new");
        fs::write(&tmp, &b)
            .and_then(|()| aib_sys::durable::replace(&tmp, &self.path))
            .map(drop)
            .map_err(|e| format!("in place: {}: {e}", self.path.display()))
    }
}

/// One line of a restore note, and what comes after it.
fn note_line(b: &[u8]) -> Result<(&str, &[u8]), String> {
    let cut = b
        .iter()
        .position(|c| *c == b'\n')
        .ok_or("in place: the restore note is cut short; put the files back by hand")?;
    let line = std::str::from_utf8(&b[..cut])
        .map_err(|_| "in place: a line of the restore note is not UTF-8")?;
    Ok((line, &b[cut + 1..]))
}

/// The next `len` bytes of a restore note, and what comes after them.
fn note_bytes(b: &[u8], len: usize) -> Result<(&[u8], &[u8]), String> {
    if b.len() < len {
        return Err("in place: the restore note is cut short; put the files back by hand".into());
    }
    Ok(b.split_at(len))
}

/// The files a restore note holds. A note with another head is another aib-knife's: it does not
/// say what was put there, so it is for a person.
fn read_note(note: &[u8]) -> Result<Vec<Noted<'_>>, String> {
    let mut rest = note
        .strip_prefix(NOTE_HEAD)
        .ok_or("in place: the restore note is of another aib-knife; put the files back by hand")?;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (rel, after) = note_line(rest)?;
        let (orig, after) = note_line(after)?;
        let (new, after) = note_line(after)?;
        let len = |s: &str| {
            s.parse::<usize>()
                .map_err(|_| format!("in place: the restore note's length of {rel} does not read"))
        };
        let (orig, new) = (len(orig)?, len(new)?);
        let (orig, after) = note_bytes(after, orig)?;
        let (new, after) = note_bytes(after, new)?;
        out.push(Noted { rel, orig, new });
        rest = after;
    }
    if out.is_empty() {
        return Err("in place: the restore note names no file".into());
    }
    Ok(out)
}

/// `aib-knife --restore`: put back what a killed run left in this tree, and run nothing.
pub fn restore(repo: &Path) -> Result<Vec<String>, String> {
    Journal::open(&work_root(repo)?).map(|(_, back)| back)
}

/// What a run says when it was asked to stop: every file is as it was.
const STOPPED: &str = "asked to stop; no file is left changed";

/// Asked to stop: an error, so nothing more is started and the exit is not 0.
pub fn go_on() -> Result<(), String> {
    let stop = aib_sys::stop::asked();
    if stop {
        return Err(STOPPED.into());
    }
    Ok(())
}

/// The caller's tree as the folder commands run in: a whole path, never the `\\?\C:\...` form
/// `canonicalize` gives on Windows (cmd.exe refuses it as its folder, and a `..` in it is not
/// followed). [`resolve_safe_target`] still checks each file by its real path.
pub fn work_root(repo: &Path) -> Result<PathBuf, String> {
    let root = std::path::absolute(repo).map_err(|e| format!("{}: {e}", repo.display()))?;
    if !root.is_dir() {
        return Err(format!("{}: not a folder", repo.display()));
    }
    Ok(root)
}

/// Where a batch runs: a root of its own, or the caller's tree.
enum Place {
    Temp(TempRoot),
    Here(PathBuf, Journal),
}

impl Place {
    fn open(repo: &Path, src: &Source) -> Result<Self, String> {
        if *src == Source::InPlace {
            let root = work_root(repo)?;
            let (j, back) = Journal::open(&root)?;
            for rel in back {
                println!("RESTORED {rel} (an earlier run was stopped with its knife in)");
            }
            return Ok(Place::Here(root, j));
        }
        let root = TempRoot::create("aib-knife-root").map_err(|e| format!("temp root: {e}"))?;
        populate_root(repo, src, &root)?;
        let _ = fs::create_dir_all(root.worker_home());
        let _ = fs::create_dir_all(root.worker_tmp());
        Ok(Place::Temp(root))
    }

    fn root(&self) -> &Path {
        match self {
            Place::Temp(r) => &r.path,
            Place::Here(p, _) => p,
        }
    }

    fn run(&self, cmd: &[String], timeout_s: u64) -> std::io::Result<Run> {
        match self {
            Place::Temp(r) => run_cmd_in(
                &r.path,
                cmd,
                timeout_s,
                Some(&r.target_dir()),
                Some(&r.worker_home()),
                Some(&r.worker_tmp()),
            ),
            Place::Here(p, _) => run_cmd_in(p, cmd, timeout_s, None, None, None),
        }
    }
}

fn sha256_bytes(b: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().into()
}

/// Validate a knife target path is strictly relative, inside `root`, and not a symlink.
pub fn resolve_safe_target(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("absolute path refused: {rel}"));
    }
    for c in p.components() {
        if matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!("path escapes root: {rel}"));
        }
    }
    let joined = root.join(p);
    let meta = fs::symlink_metadata(&joined).map_err(|e| format!("missing {rel}: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!("symlink target refused: {rel}"));
    }
    let canon_root = fs::canonicalize(root).map_err(|e| format!("canonicalize root: {e}"))?;
    let canon_file = fs::canonicalize(&joined).map_err(|e| format!("canonicalize {rel}: {e}"))?;
    if !canon_file.starts_with(&canon_root) {
        return Err(format!("canonical path escapes root: {rel}"));
    }
    Ok(canon_file)
}

/// Copy worktree files into `dst`, skipping `.git`, `target*`, and symlinks.
/// Returns the count of skipped symlinks.
pub fn copy_worktree(src: &Path, dst: &Path) -> std::io::Result<usize> {
    let mut skipped_links = 0usize;
    copy_dir_rec(src, dst, &mut skipped_links)?;
    Ok(skipped_links)
}

fn copy_dir_rec(src: &Path, dst: &Path, skipped_links: &mut usize) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let n = name.to_string_lossy();
        if n == ".git" || n == "target" || n.starts_with("target-") || n == MARKER_FILE {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            *skipped_links += 1;
            continue;
        }
        let sp = entry.path();
        let dp = dst.join(&name);
        if ft.is_dir() {
            copy_dir_rec(&sp, &dp, skipped_links)?;
        } else if ft.is_file() {
            fs::copy(&sp, &dp)?;
        }
    }
    Ok(())
}

/// Populate a fresh [`TempRoot`] from either `git archive -- <sha>` or worktree copy.
pub fn populate_root(repo: &Path, src: &Source, root: &TempRoot) -> Result<(), String> {
    match src {
        Source::Commit(sha) => {
            if sha.is_empty() || sha.starts_with('-') {
                return Err(format!("invalid commit sha: {sha}"));
            }
            let tar_out = std::process::Command::new("git")
                .args(["-C", &repo.to_string_lossy(), "archive", "--", sha])
                .output()
                .map_err(|e| format!("git archive spawn: {e}"))?;
            if !tar_out.status.success() {
                return Err(format!(
                    "git archive {sha} failed: {}",
                    String::from_utf8_lossy(&tar_out.stderr)
                ));
            }
            let mut untar = std::process::Command::new("tar")
                .args(["-x", "-f", "-", "-C", &root.path.to_string_lossy()])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("tar spawn: {e}"))?;
            if let Some(mut stdin) = untar.stdin.take() {
                stdin
                    .write_all(&tar_out.stdout)
                    .map_err(|e| format!("tar write: {e}"))?;
            }
            let st = untar.wait().map_err(|e| format!("tar wait: {e}"))?;
            if !st.success() {
                return Err(format!("tar extract failed: {st}"));
            }
            index_root(repo, sha, &root.path)
        }
        Source::Worktree => {
            let skipped =
                copy_worktree(repo, &root.path).map_err(|e| format!("copy worktree: {e}"))?;
            if skipped > 0 {
                eprintln!("note: skipped {skipped} symlink(s) while copying worktree");
            }
            Ok(())
        }
        Source::InPlace => Err("in place: there is no root to fill".into()),
    }
}

/// git with no system, global or template setting and none of the caller's GIT_* locations
/// (afb95 12-17 N3 condition 1).
fn clean_git() -> std::process::Command {
    let mut c = std::process::Command::new("git");
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
        "GIT_TEMPLATE_DIR",
        "GIT_CEILING_DIRECTORIES",
    ] {
        c.env_remove(k);
    }
    c.env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args(["-c", "init.templateDir="]);
    c
}

/// A root made from a commit gets a `.git` whose index is that commit's tree (#24, afb95 12-17
/// N3): tests that ask git which files there are (`git ls-files`, docs_only_ci) see the commit's
/// own list. `git init` without templates, the objects borrowed from `repo` by an absolute
/// alternates path, then `read-tree <commit>`: nothing is hashed or committed. Only `ls-files`
/// is promised; `git status` may list every file as changed. The engine runs no other git there.
pub fn index_root(repo: &Path, sha: &str, root: &Path) -> Result<(), String> {
    let run = |c: &mut std::process::Command, what: &str| -> Result<String, String> {
        let o = c.output().map_err(|e| format!("{what}: {e}"))?;
        if !o.status.success() {
            return Err(format!(
                "{what}: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let objects = run(
        clean_git().arg("-C").arg(repo).args([
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ]),
        "git rev-parse objects",
    )?;
    if !Path::new(&objects).is_absolute() {
        return Err(format!("objects path {objects:?} is not absolute"));
    }
    run(
        clean_git().args(["init", "-q", "--template="]).arg(root),
        "git init root",
    )?;
    let alt = root.join(".git").join("objects").join("info");
    fs::create_dir_all(&alt).map_err(|e| format!("alternates: {e}"))?;
    fs::write(alt.join("alternates"), format!("{objects}\n"))
        .map_err(|e| format!("alternates: {e}"))?;
    run(
        clean_git()
            .arg("-C")
            .arg(root)
            .args(["read-tree", "--end-of-options", sha]),
        "git read-tree",
    )?;
    Ok(())
}

/// Page knives on `apps/web/...` run `node apps/web/test/ws-static.test.cjs` directly.
pub fn is_page_knife(k: &Knife) -> bool {
    k.file.starts_with("apps/web/") && k.expect_fail == "the_page_is_checked_without_a_browser"
}

/// How a page knife's test is started, as `crates/aibd/tests/page_static.rs` starts it: without
/// the flag node can deadlock on exit after a failed assertion (#907; aeb5c 12-12 M2).
const PAGE_CMD: [&str; 3] = [
    "node",
    "--no-concurrent-sparkplug",
    "apps/web/test/ws-static.test.cjs",
];

/// What ws-static says when every check ran and passed; exit 0 alone is no pass (`page_static.rs`
/// asks for it too; aeb5c 12-12 L3).
const PAGE_PASSED: &str = "項全部通過";

/// What ws-static says when its own deadline ended it: no check said no.
const PAGE_TIMEOUT: &str = "ws-static: TIMEOUT";

/// [`decide_noop`] for the command of `k`: a page's is green only when it says all passed.
fn baseline(k: &Knife, r: &Run) -> Noop {
    let said = |w: &str| r.output.as_deref().unwrap_or("").contains(w);
    match decide_noop(r, None) {
        Noop::Green if is_page_knife(k) && !said(PAGE_PASSED) => Noop::Red,
        n => n,
    }
}

pub fn effective_cmd(k: &Knife) -> (Vec<String>, u64) {
    if is_page_knife(k) {
        return (
            PAGE_CMD.map(str::to_owned).to_vec(),
            k.timeout_s.min(PAGE_TIMEOUT_S),
        );
    }
    (k.cmd.clone(), k.timeout_s)
}

/// Judge a Node page-knife run (`ws-static.test.cjs`):
/// `AssertionError` with `reason:` => `Bit`; other non-zero exit (SyntaxError, etc.) => `NotFallen`.
pub fn decide_node_page(
    anchor: usize,
    restored: Option<bool>,
    run: Option<&Run>,
) -> crate::outcome::Verdict {
    if anchor != 1 || restored != Some(true) {
        return decide(
            anchor,
            restored,
            run,
            "the_page_is_checked_without_a_browser",
        );
    }
    let Some(r) = run else {
        return decide(
            anchor,
            restored,
            None,
            "the_page_is_checked_without_a_browser",
        );
    };
    let said = |w: &str| r.output.as_deref().unwrap_or("").contains(w);
    if r.timed_out || r.output.is_none() || said(PAGE_TIMEOUT) {
        let r = Run {
            timed_out: r.timed_out || said(PAGE_TIMEOUT),
            ..r.clone()
        };
        return decide(
            anchor,
            restored,
            Some(&r),
            "the_page_is_checked_without_a_browser",
        );
    }
    // a page knife too: what could not run here is no verdict (afb95 12-12 L5)
    if !not_run_in(r.output.as_deref().unwrap_or("")).is_empty() {
        return crate::outcome::Verdict {
            outcome: Outcome::Undecided(Why::NotRunHere),
            stop: false,
            failed: Vec::new(),
        };
    }
    if r.rc == Some(0) && said(PAGE_PASSED) {
        return crate::outcome::Verdict {
            outcome: Outcome::Survived,
            stop: false,
            failed: Vec::new(),
        };
    }
    let out = r.output.as_deref().unwrap_or("");
    if out.contains("AssertionError") && out.contains("reason:") {
        let reasons: Vec<String> = out
            .lines()
            .filter_map(|l| l.split("reason:").nth(1))
            .filter_map(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
            .collect();
        return crate::outcome::Verdict {
            outcome: Outcome::Bit,
            stop: false,
            failed: reasons,
        };
    }
    crate::outcome::Verdict {
        outcome: Outcome::NotFallen,
        stop: false,
        failed: Vec::new(),
    }
}

/// Every variable of the run whose name starts with this is kept from a knife's command (#31,
/// 12-17): the run's resume switches (`AIB_KNIFE_LEDGER_FILE`, `AIB_KNIFE_TREE_CACHE` …) and any
/// switch added later, by prefix, never by a list. Under a knife, aib-knife's own tests wrote
/// their rows into the run's ledger and read its tree cache.
pub const KEPT_FROM_KNIVES: &str = "AIB_KNIFE_";

/// What a knife's command gets on top of the caller's environment.
fn knife_env(
    target_dir: Option<&Path>,
    worker_home: Option<&Path>,
    worker_tmp: Option<&Path>,
) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = Vec::new();
    if let Some(t) = target_dir {
        env.push((OsString::from("CARGO_TARGET_DIR"), t.as_os_str().to_owned()));
    }
    if let Some(h) = worker_home {
        // DESIGN-swift-knife-08de5-1129 r4 §99: with the worker's own HOME, cargo and rustup are
        // pointed back at the real ones (read only), or they download again / find no toolchain.
        env.extend(real_tool_homes());
        env.push((OsString::from("HOME"), h.as_os_str().to_owned()));
        env.push((OsString::from("USERPROFILE"), h.as_os_str().to_owned()));
    }
    if let Some(t) = worker_tmp {
        // the root has a .git now (#24, index_root): a test's temp folder sits below it, and a
        // test that runs git there must not find the root's repository (it never did before);
        // git run in the root itself still finds it
        if let Some(root) = t.parent() {
            env.push((
                OsString::from("GIT_CEILING_DIRECTORIES"),
                root.as_os_str().to_owned(),
            ));
        }
        env.push((OsString::from("TMPDIR"), t.as_os_str().to_owned()));
        env.push((OsString::from("TEMP"), t.as_os_str().to_owned()));
        env.push((OsString::from("TMP"), t.as_os_str().to_owned()));
    }
    env
}

fn run_cmd_in(
    root: &Path,
    cmd: &[String],
    timeout_s: u64,
    target_dir: Option<&Path>,
    worker_home: Option<&Path>,
    worker_tmp: Option<&Path>,
) -> std::io::Result<Run> {
    let prog = OsString::from(&cmd[0]);
    let args: Vec<OsString> = cmd[1..].iter().map(OsString::from).collect();
    let env = knife_env(target_dir, worker_home, worker_tmp);
    let g = run_with_timeout_dropping(
        &prog,
        &args,
        root,
        &env,
        Some(KEPT_FROM_KNIVES),
        Duration::from_secs(timeout_s),
    )?;
    Ok(Run {
        rc: g.rc,
        timed_out: g.timed_out,
        leftovers: Leftovers::NoneSeen,
        output: Some(g.output),
    })
}

/// `CARGO_HOME` / `RUSTUP_HOME` of the caller: the variable when set, else `<HOME>/.cargo` /
/// `<HOME>/.rustup` when that folder is there; nothing when neither (then cargo is as before).
pub fn real_tool_homes() -> Vec<(OsString, OsString)> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let mut v = Vec::new();
    for (var, dir) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if let Some(x) = std::env::var_os(var) {
            v.push((OsString::from(var), x));
        } else if let Some(h) = &home {
            let p = Path::new(h).join(dir);
            if p.is_dir() {
                v.push((OsString::from(var), p.into_os_string()));
            }
        }
    }
    v
}

/// `cmd` in `root` with no knife in, under the same process-group runner and limit as a knife
/// (`aib-xtask knife-baseline`, ebab8 12-03 16:33): the caller's environment, no worker folders.
pub fn run_plain(root: &Path, cmd: &[String], timeout_s: u64) -> std::io::Result<Run> {
    if cmd.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "no command",
        ));
    }
    run_cmd_in(root, cmd, timeout_s, None, None, None)
}

fn tail_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

/// What is under test, for the resume ledger (9ad07 M1): a commit is its git tree (what `git
/// archive` gives), a working tree every file of it ([`hash_whole_tree`]). Empty when it cannot
/// be told; then nothing is reused. A commit with a symlink that points outside the tree (or
/// whose target cannot be read) is not known either (afb95 N2): what it points at is not in
/// the git tree and can change while the tree id stays.
pub fn tree_id_of(repo: &Path, src: &Source) -> String {
    match src {
        Source::Commit(sha) => {
            let t = git_tree_sha(repo, sha);
            if t.len() >= 40
                && t.bytes().all(|b| b.is_ascii_hexdigit())
                && git_tree_links_stay_inside(repo, &t)
            {
                format!("git-tree:{t}")
            } else {
                String::new()
            }
        }
        Source::Worktree | Source::InPlace => hash_whole_tree(repo),
    }
}

/// One command and its knives (uid, knife), in the order they came.
type CmdBlock = (Vec<String>, Vec<(String, Knife)>);

/// The order the knives of one run go in (9ad07 L1). Knives of one command stay together (the
/// same test binary back to back keeps the incremental target warm, DESIGN §5.2), so its
/// baseline runs once; with fail-first the ones that failed, timed out or changed go first,
/// and the same command stays together inside each of those groups. Sorting by rank alone
/// split the commands and ran a baseline again at every switch.
pub fn order_knives(ledger: &ResumeLedger, tagged: Vec<(String, Knife)>) -> Vec<(String, Knife)> {
    let mut by_cmd: Vec<CmdBlock> = Vec::new();
    for pair in tagged {
        let cmd = effective_cmd(&pair.1).0;
        match by_cmd.iter_mut().find(|(c, _)| *c == cmd) {
            Some((_, grp)) => grp.push(pair),
            None => by_cmd.push((cmd, vec![pair])),
        }
    }
    let mut out: Vec<(String, Knife)> = by_cmd.into_iter().flat_map(|(_, g)| g).collect();
    if ledger.cfg.fail_first_on && ledger.cfg.is_active() {
        // stable: the command groups above keep their order inside each rank
        out.sort_by_key(|(uid, k)| {
            ledger
                .classify(uid, &ledger.knife_tree_hash(k))
                .priority_rank()
        });
    }
    out
}

fn rustc_version_line() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}

/// Every symlink of git tree `tree` (mode 120000) points inside the tree: its target is
/// relative and, taken from the link's folder, never climbs above the root. False when git
/// cannot list the tree or read a target (then the tree is not known; afb95 N2).
fn git_tree_links_stay_inside(repo: &Path, tree: &str) -> bool {
    let git = |args: &[&str]| -> Option<Vec<u8>> {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()?;
        o.status.success().then_some(o.stdout)
    };
    let Some(list) = git(&["ls-tree", "-r", "-z", "--full-tree", tree]) else {
        return false;
    };
    for entry in list.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        // "<mode> <type> <object>\t<path>"
        let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
            return false;
        };
        let (head, path) = (&entry[..tab], &entry[tab + 1..]);
        if !head.starts_with(b"120000 ") {
            continue;
        }
        let Some(obj) = std::str::from_utf8(head)
            .ok()
            .and_then(|h| h.split(' ').nth(2))
        else {
            return false;
        };
        let Some(target) = git(&["cat-file", "blob", obj]) else {
            return false;
        };
        if !link_target_stays_inside(path, &target) {
            return false;
        }
    }
    true
}

/// A link at `link_path` (relative to the root, `/`-separated) pointing at `target` stays inside
/// the root: the target is relative, and walking it from the link's folder never goes above the
/// root. Only the words are read (a commit is not on disk); `\` is a separator too.
fn link_target_stays_inside(link_path: &[u8], target: &[u8]) -> bool {
    let t = String::from_utf8_lossy(target).replace('\\', "/");
    if t.is_empty() || t.starts_with('/') || t.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    let lp = String::from_utf8_lossy(link_path).replace('\\', "/");
    // the link's own folder, as a depth below the root
    let mut depth: i64 = lp.split('/').filter(|s| !s.is_empty()).count() as i64 - 1;
    for part in t.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => depth += 1,
        }
    }
    true
}

fn git_tree_sha(repo: &Path, sha: &str) -> String {
    std::process::Command::new("git")
        .args([
            "-C",
            &repo.to_string_lossy(),
            "rev-parse",
            &format!("{sha}^{{tree}}"),
        ])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}

/// What the tree in place is, for who reads the run as evidence (afb95 12-12 N1).
fn tree_line(repo: &Path) -> String {
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let (head, tree) = (
        git(&["rev-parse", "--verify", "HEAD"]),
        git(&["rev-parse", "--verify", "HEAD^{tree}"]),
    );
    match (head, tree, git(&["status", "--porcelain"])) {
        (Some(h), Some(t), Some(s)) => format!(
            "TREE head={} tree={} not_committed={}",
            h.trim(),
            t.trim(),
            s.lines().count()
        ),
        _ => {
            "TREE no git head here: as evidence it needs the sha256 of the tar it came from".into()
        }
    }
}

fn print_evidence_header(repo: &Path, src: &Source, input_path: &Path, input_bytes: &[u8]) {
    let sha_hex: String = sha256_bytes(input_bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    match src {
        Source::Commit(sha) => {
            println!(
                "SOURCE commit={sha} tree={} (evidence-eligible)",
                git_tree_sha(repo, sha)
            );
        }
        Source::Worktree => {
            println!("SOURCE worktree (NOT for evidence / 不可當證據)");
        }
        Source::InPlace => {
            println!("SOURCE in place {} (the tree as it is)", repo.display());
            println!("{}", tree_line(repo));
        }
    }
    println!("INPUT path={} sha256={sha_hex}", input_path.display());
    println!("TOOLCHAIN {}", rustc_version_line());
    println!("NOTE: AI self-run is not a release gate / AI 自己跑的結果不算放行");
}

/// The knife's text into the file; in place, a write that stops half way (a full disk) is undone
/// at once.
fn put_in(place: &Place, file: &Path, new: &[u8]) -> Result<(), String> {
    let Err(e) = fs::write(file, new) else {
        return Ok(());
    };
    match place {
        Place::Temp(_) => Err(e.to_string()),
        Place::Here(_, j) => match j.put_back() {
            Ok(_) => Err(format!("{e}; the file is as it was")),
            Err(b) => Err(format!("{e}; {b}")),
        },
    }
}

fn run_worker_batch(
    repo: &Path,
    src: &Source,
    knives: Vec<(String, Knife)>,
    run_noop: bool,
    out_lock: Arc<Mutex<Summary>>,
    ledger: Arc<ResumeLedger>,
) -> Result<(), String> {
    let mut place = Place::open(repo, src)?;
    run_batch_in(repo, src, &mut place, knives, run_noop, out_lock, ledger)?;
    Ok(())
}

/// After a knife that leaves the place in doubt: a fresh root in place of `place` (the old one is
/// cleaned up once the new one is there); in place there is none, so the run stops (the restore
/// note stays for the next run when the file did not read back).
fn renew(place: &mut Place, repo: &Path, src: &Source) -> Result<(), String> {
    if let Place::Here(..) = place {
        return Err("in place: the tree is in doubt after that knife, stopped".into());
    }
    let fresh = Place::open(repo, src)?;
    if let Place::Temp(r) = std::mem::replace(place, fresh) {
        r.cleanup();
    }
    Ok(())
}

/// The knives, in order, in `place` (pristine when this returns, or renewed): one batch of
/// [`run_worker_batch`], or one script of [`run_files`] in the tree they all share.
fn run_batch_in(
    repo: &Path,
    src: &Source,
    place: &mut Place,
    knives: Vec<(String, Knife)>,
    run_noop: bool,
    out_lock: Arc<Mutex<Summary>>,
    ledger: Arc<ResumeLedger>,
) -> Result<(), String> {
    let mut baseline_ok: Option<Vec<String>> = None;
    // the last command whose baseline was not green: its other knives are not judged and the
    // baseline is not run again for each of them (PV22 A2, 001c4 12-15: ws-static red on its
    // own after 23:00 made every page knife "bite")
    let mut baseline_bad: Option<Vec<String>> = None;

    for (uid, k) in &knives {
        let tree_hash = if ledger.cfg.is_active() {
            ledger.knife_tree_hash(k)
        } else {
            String::new()
        };
        let state = if ledger.cfg.is_active() {
            ledger.classify(uid, &tree_hash)
        } else {
            ResumeState::NewKnife
        };
        if let ResumeState::BitReusable { prev_secs } = state {
            {
                let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                g.bit += 1;
                g.reused += 1;
                println!(
                    "BIT {} secs=0.0 reused=1 state=BIT_REUSABLE prev_secs={prev_secs:.1} failed=[]",
                    k.name
                );
            }
            ledger.record_reused(uid, &k.name, prev_secs);
            continue;
        }

        let (cmd, timeout_s) = effective_cmd(k);
        let mut baseline_secs = 0.0f64;
        if run_noop && baseline_bad.as_ref() == Some(&cmd) {
            let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
            g.not_run += 1;
            g.baseline_red += 1;
            println!(
                "NOT-RUN {} reason=baseline(same command, red above)",
                k.name
            );
            drop(g);
            // ledger v2: its baseline is not run again and the knife not at all
            ledger.record_stop(
                uid,
                &k.name,
                crate::ledger::StopReason::BaselineRed,
                ledger.prev_secs(uid),
                None,
            );
            continue;
        }
        if run_noop && baseline_ok.as_ref() != Some(&cmd) {
            let bkey = if ledger.cfg.baseline_once_on {
                ledger.baseline_key(&cmd)
            } else {
                String::new()
            };
            if ledger.cfg.baseline_once_on && ledger.is_baseline_cached(&bkey) {
                baseline_ok = Some(cmd.clone());
                let mut s = ledger.stats.lock().unwrap_or_else(|e| e.into_inner());
                s.baseline_saved += 1;
            } else {
                let tb0 = Instant::now();
                let base = match place.run(&cmd, timeout_s) {
                    Ok(r) => r,
                    // a program that is not here: each knife of it is counted, and the rest go on
                    Err(e) => {
                        go_on()?;
                        let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                        g.not_run += 1; // not here
                        println!(
                            "NOT-RUN {} reason=baseline_spawn_error({}: {e})",
                            k.name, cmd[0]
                        );
                        continue;
                    }
                };
                baseline_secs = tb0.elapsed().as_secs_f64();
                go_on()?;
                let noop = baseline(k, &base);
                if noop != Noop::Green {
                    let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                    g.not_run += 1;
                    g.baseline_red += 1;
                    println!(
                        "NOT-RUN {} reason=baseline({noop:?}) rc={:?}",
                        k.name, base.rc
                    );
                    if let Some(out) = &base.output {
                        println!("--- baseline tail 8 lines ---\n{}", tail_lines(out, 8));
                    }
                    baseline_bad = Some(cmd.clone());
                    drop(g);
                    ledger.record_stop(
                        uid,
                        &k.name,
                        crate::ledger::StopReason::BaselineRed,
                        ledger.prev_secs(uid).map(|p| (p - baseline_secs).max(0.0)),
                        None,
                    );
                    continue;
                }
                baseline_ok = Some(cmd.clone());
                if ledger.cfg.baseline_once_on {
                    ledger.mark_baseline_ok(&bkey);
                }
            }
        }

        let target_path = match resolve_safe_target(place.root(), &k.file) {
            Ok(p) => p,
            Err(why) => {
                let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                g.not_run += 1;
                println!("NOT-RUN {} reason=unsafe_path({why})", k.name);
                continue;
            }
        };
        let orig =
            fs::read_to_string(&target_path).map_err(|e| format!("read target {}: {e}", k.file))?;
        let orig_sha = sha256_bytes(orig.as_bytes());
        let mutated = match apply(&orig, &k.old, &k.new) {
            Ok(m) => m,
            Err(n) => {
                let v = decide(n, None, None, &k.expect_fail);
                let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                g.not_run += 1;
                let why = line_ends(&orig, &k.old);
                println!("NOT-RUN {} {}{why}", k.name, v.outcome);
                drop(g);
                ledger.record_stop(
                    uid,
                    &k.name,
                    crate::ledger::StopReason::Anchor,
                    ledger.prev_secs(uid),
                    None,
                );
                continue;
            }
        };
        if let Place::Here(_, j) = &*place {
            j.note_all(&[Noted {
                rel: &k.file,
                orig: orig.as_bytes(),
                new: mutated.as_bytes(),
            }])?;
        }
        put_in(place, &target_path, mutated.as_bytes())
            .map_err(|e| format!("write mutated {}: {e}", k.file))?;

        let ckey_for_flight = crate_key_for(&k.file);
        if ledger.cfg.is_active() {
            ledger.set_in_flight(uid, &k.name, &ckey_for_flight, &tree_hash);
        }
        let t0 = Instant::now();
        let run_res = place.run(&cmd, timeout_s);
        let (held, restore_ok) = match &*place {
            // looked at first: what somebody wrote there while the knife ran stops the run here
            Place::Here(_, j) => (!j.put_back()?.is_empty(), true),
            Place::Temp(_) => {
                let held = fs::read(&target_path).is_ok_and(|b| b == mutated.as_bytes());
                let back = fs::write(&target_path, orig.as_bytes()).is_ok()
                    && fs::read(&target_path).ok().is_some_and(|b| {
                        restored(orig.as_bytes(), &b) && sha256_bytes(&b) == orig_sha
                    });
                (held, back)
            }
        };
        if let Err(e) = go_on() {
            if ledger.cfg.is_active() {
                ledger.record_in_flight_timeout(t0.elapsed().as_secs_f64());
            }
            return Err(e);
        }
        if ledger.cfg.is_active() {
            ledger.clear_in_flight();
        }

        let run = match run_res {
            Ok(r) => r,
            Err(e) => {
                {
                    let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
                    g.not_run += 1;
                    println!("NOT-RUN {} reason=spawn_error({e})", k.name);
                }
                if !restore_ok {
                    renew(place, repo, src)?;
                    baseline_ok = None;
                }
                continue;
            }
        };
        let secs = t0.elapsed().as_secs_f64();
        let v = if restore_ok && !held {
            Verdict {
                outcome: Outcome::Undecided(Why::KnifeGone),
                stop: false,
                failed: Vec::new(),
            }
        } else if is_page_knife(k) {
            decide_node_page(1, Some(restore_ok), Some(&run))
        } else {
            decide(1, Some(restore_ok), Some(&run), &k.expect_fail)
        };
        let status_label = match &v.outcome {
            Outcome::Bit => "BIT",
            Outcome::Survived => "SURVIVED",
            Outcome::NotFallen => "NOT-FALLEN",
            Outcome::AnchorMissing(_) | Outcome::Undecided(_) if run.timed_out => "TIMEOUT",
            Outcome::AnchorMissing(_) | Outcome::Undecided(_) => "NOT-RUN",
        };
        if ledger.cfg.is_active() {
            let ckey = crate_key_for(&k.file);
            ledger.record_result_failed(
                uid,
                &k.name,
                &ckey,
                baseline_secs,
                secs,
                status_label,
                &tree_hash,
                &v.failed,
            );
        }
        {
            let mut g = out_lock.lock().unwrap_or_else(|e| e.into_inner());
            match &v.outcome {
                Outcome::Bit => {
                    g.bit += 1;
                    println!(
                        "BIT {} secs={secs:.1} state={} failed={:?}",
                        k.name,
                        state.label(),
                        v.failed
                    );
                    for (at, why) in panic_lines(run.output.as_deref().unwrap_or("")) {
                        println!("  PANIC {at}");
                        if let Some(why) = why {
                            println!("  REASON {why}");
                        }
                    }
                }
                Outcome::Survived => {
                    g.survived += 1;
                    println!(
                        "SURVIVED {} secs={secs:.1} rc={:?} failed={:?}",
                        k.name, run.rc, v.failed
                    );
                }
                Outcome::NotFallen => {
                    g.not_fallen += 1;
                    println!("NOT-FALLEN {} secs={secs:.1} rc={:?}", k.name, run.rc);
                    // ledger v2: the build stopped it before the tests; what that saved is
                    // known only against an earlier timing of the same knife
                    ledger.record_stop(
                        uid,
                        &k.name,
                        crate::ledger::StopReason::MutantNoBuild,
                        ledger
                            .prev_secs(uid)
                            .map(|p| (p - baseline_secs - secs).max(0.0)),
                        None,
                    );
                    if let Some(out) = &run.output {
                        println!("--- tail 20 lines ---\n{}", tail_lines(out, 20));
                    }
                }
                Outcome::AnchorMissing(_) | Outcome::Undecided(_) => {
                    g.not_run += 1;
                    println!("NOT-RUN {} secs={secs:.1} {}", k.name, v.outcome);
                }
            }
        }
        if v.stop {
            renew(place, repo, src)?;
            baseline_ok = None;
        }
    }

    Ok(())
}

/// Run a list of knives across `workers` isolated temporary roots.
pub fn run_knives_with_workers(
    repo: &Path,
    src: &Source,
    knives: Vec<Knife>,
    run_noop: bool,
    workers: usize,
    pre_not_run: usize,
) -> Result<Summary, String> {
    run_knives_with_workers_for_script(repo, src, knives, run_noop, workers, pre_not_run, "knives")
}

pub fn run_knives_with_workers_for_script(
    repo: &Path,
    src: &Source,
    knives: Vec<Knife>,
    run_noop: bool,
    workers: usize,
    pre_not_run: usize,
    script_label: &str,
) -> Result<Summary, String> {
    run_knives_with_config(
        repo,
        src,
        knives,
        run_noop,
        workers,
        pre_not_run,
        script_label,
        ResumeConfig::from_env(),
    )
}

/// [`run_knives_with_workers_for_script`] with the resume settings given, not read from the
/// environment (r45 knife-fleet: the caller decides the ledger, the run id and the switches).
#[allow(clippy::too_many_arguments)]
pub fn run_knives_with_config(
    repo: &Path,
    src: &Source,
    knives: Vec<Knife>,
    run_noop: bool,
    workers: usize,
    pre_not_run: usize,
    script_label: &str,
    cfg: ResumeConfig,
) -> Result<Summary, String> {
    if *src == Source::InPlace && workers > 1 {
        return Err("in place: one worker (they would share the tree)".into());
    }
    println!("{}", cfg.describe());
    let tree_id = if cfg.is_active() {
        tree_id_of(repo, src)
    } else {
        String::new()
    };
    let ledger = Arc::new(ResumeLedger::open(cfg, script_label.to_owned()).on_tree(tree_id));
    let total = knives.len() + pre_not_run;
    {
        let mut s = ledger.stats.lock().unwrap_or_else(|e| e.into_inner());
        s.total = knives.len();
    }
    let tagged = order_knives(
        &ledger,
        knives
            .into_iter()
            .enumerate()
            .map(|(idx, k)| (knife_uid(script_label, &k, idx), k))
            .collect(),
    );
    let w = workers.max(1).min(tagged.len().max(1));
    let summary = Arc::new(Mutex::new(Summary {
        not_run: pre_not_run,
        ..Summary::default()
    }));

    if w == 1 {
        run_worker_batch(repo, src, tagged, run_noop, summary.clone(), ledger.clone())?;
    } else {
        let mut shards: Vec<Vec<(String, Knife)>> = vec![Vec::new(); w];
        for (idx, pair) in tagged.into_iter().enumerate() {
            shards[idx % w].push(pair);
        }
        let mut handles = Vec::with_capacity(w);
        for shard in shards {
            let repo_p = repo.to_path_buf();
            let src_c = src.clone();
            let sum_c = summary.clone();
            let led_c = ledger.clone();
            handles.push(std::thread::spawn(move || {
                run_worker_batch(&repo_p, &src_c, shard, run_noop, sum_c, led_c)
            }));
        }
        for h in handles {
            h.join()
                .map_err(|_| "worker thread panicked".to_owned())??;
        }
    }

    let out = summary.lock().unwrap_or_else(|e| e.into_inner()).clone();
    ledger.print_summary();
    println!(
        "SUMMARY bit={} survived={} not_fallen={} not_run={} baseline_red={} reused={} total={total}",
        out.bit, out.survived, out.not_fallen, out.not_run, out.baseline_red, out.reused
    );
    if out.reused > 0 {
        println!("{}", reused_note(out.reused));
    }
    Ok(out)
}

/// A control builds and runs a file's whole list of tests; its own limit a command is inside.
const CONTROL_TIMEOUT_S: u64 = 4 * 3600;

/// The lines `aib-xtask knife-control` says its verdicts on.
fn control_lines(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|l| l.starts_with("KNIFE ") && l.contains(" control"))
        .collect()
}

/// Green only when it exits 0 and every verdict line says GREEN, at least one; red when it exits 1
/// with a RED one; no verdict for anything else.
fn decide_control(r: &Run) -> Option<bool> {
    let out = r.output.as_deref()?;
    let lines = control_lines(out);
    let red = lines.iter().any(|l| l.contains(": RED "));
    let green = !lines.is_empty() && lines.iter().all(|l| l.contains(": GREEN "));
    match r.rc {
        _ if r.timed_out => None,
        Some(0) if green => Some(true),
        Some(1) if red => Some(false),
        _ => None,
    }
}

/// Each control, before the first knife and with the tree not held: in place it takes the tree's
/// lock ([`Journal`]) itself. How many are green, red and without a verdict.
fn run_controls(
    repo: &Path,
    src: &Source,
    controls: &[(usize, Vec<String>)],
) -> Result<(usize, usize, usize), String> {
    let (mut green, mut red, mut not_run) = (0, 0, 0);
    if controls.is_empty() {
        return Ok((green, red, not_run));
    }
    let place = match src {
        Source::InPlace => None,
        _ => Some(Place::open(repo, src)?),
    };
    for (line, cmd) in controls {
        let run = match &place {
            Some(p) => p.run(cmd, CONTROL_TIMEOUT_S),
            None => run_plain(&work_root(repo)?, cmd, CONTROL_TIMEOUT_S),
        };
        let run = match run {
            Ok(r) => r,
            Err(e) => {
                not_run += 1;
                println!("NOT-RUN line={line} reason=control_spawn_error({e})");
                continue;
            }
        };
        if aib_sys::stop::asked() {
            // a control stopped too hard to undo its own change left its note in the tree
            if place.is_none() {
                restore(repo)?;
            }
            return Err(STOPPED.into());
        }
        let out = run.output.as_deref().unwrap_or("");
        match decide_control(&run) {
            Some(true) => {
                green += 1;
                println!("CONTROL-GREEN line={line}");
            }
            Some(false) => {
                red += 1;
                println!("CONTROL-RED line={line}");
            }
            None => {
                not_run += 1;
                println!("NOT-RUN line={line} reason=control rc={:?}", run.rc);
                println!("--- tail 20 lines ---\n{}", tail_lines(out, 20));
            }
        }
        for l in control_lines(out) {
            println!("  {l}");
        }
    }
    println!("CONTROLS green={green} red={red} not_run={not_run}");
    Ok((green, red, not_run))
}

/// Run one `.sh` knife script across `workers` isolated temporary roots.
pub fn run_sh_file(
    repo: &Path,
    sh_path: &Path,
    src: &Source,
    workers: usize,
) -> Result<Summary, String> {
    let sh_text =
        fs::read_to_string(sh_path).map_err(|e| format!("read {}: {e}", sh_path.display()))?;
    print_evidence_header(repo, src, sh_path, sh_text.as_bytes());
    let items = parse_sh(&sh_text);
    let mut knives = Vec::new();
    let mut controls = Vec::new();
    let mut pre_not_run = 0usize;
    let mut left_here = false;
    for item in items {
        match item {
            ShItem::Knife(k) => knives.push(k),
            ShItem::Control { line, cmd } => controls.push((line, cmd)),
            ShItem::Unparseable { line, raw, why } => {
                pre_not_run += 1;
                println!("NOT-RUN line={line} reason=unparseable({why}) raw={raw}");
            }
            ShItem::NonKnifeAction { line, raw } => {
                pre_not_run += 1;
                println!("NOT-RUN line={line} reason=non_knife_action raw={raw}");
            }
            ShItem::EndsHere { line, raw } => {
                println!("ENDS-HERE line={line} raw={raw}");
                left_here = true;
            }
        }
    }
    let (control_green, control_red, undecided) = run_controls(repo, src, &controls)?;
    pre_not_run += undecided;
    if left_here && knives.is_empty() && pre_not_run == 0 {
        println!("NO-KNIVES-HERE file={}", sh_path.display());
        return Ok(Summary {
            left_here,
            control_green,
            control_red,
            ..Summary::default()
        });
    }
    let script_rel = sh_path
        .strip_prefix(repo)
        .unwrap_or(sh_path)
        .to_string_lossy()
        .replace('\\', "/");
    let sum = run_knives_with_workers_for_script(
        repo,
        src,
        knives,
        true,
        workers,
        pre_not_run,
        &script_rel,
    )?;
    Ok(Summary {
        control_green,
        control_red,
        ..sum
    })
}

/// Run a JSON knife spec across `workers` isolated temporary roots.
/// Returns `(Summary, noop_ran)`.
pub fn run_spec_file(
    repo: &Path,
    spec_path: &Path,
    src: &Source,
    workers: usize,
) -> Result<(Summary, bool), String> {
    let spec_text =
        fs::read_to_string(spec_path).map_err(|e| format!("read {}: {e}", spec_path.display()))?;
    print_evidence_header(repo, src, spec_path, spec_text.as_bytes());
    let spec = parse_spec(&spec_text).map_err(|e| e.to_string())?;
    let noop_ran = spec.noop;
    let sum = run_knives_with_workers(repo, src, spec.knives, spec.noop, workers, 0)?;
    Ok((sum, noop_ran))
}

/// How one script came out of [`run_files`] (`aib-knife run`, PV22 甲段 step 0, 001c4 12-15).
/// Only `AllBit` is good; every other verdict says why the script's knives prove nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileVerdict {
    /// Every knife ran with a green baseline and bit.
    AllBit,
    /// A command was red with no knife in: its knives are not judged (基準紅、不判), never bites.
    BaselineRed,
    /// A knife did not bite (SURVIVED / NOT-FALLEN / UNDECIDED / not run).
    Red,
    /// Before anything ran: an anchor is not in its file exactly once. Nothing of it ran.
    AnchorStop(Vec<String>),
    /// The script could not be read, or holds a knife / an action aib-knife cannot read.
    Unreadable(Vec<String>),
    /// The script leaves on this system before its first knife (an [`ShItem::EndsHere`]), as
    /// bash does: nothing of it is for here, and nothing is wrong.
    NotHere,
    /// `--precheck-only`: read, every anchor there once; nothing ran.
    Ready,
}

impl FileVerdict {
    pub fn tag(&self) -> &'static str {
        match self {
            FileVerdict::AllBit => "ALL-BIT",
            FileVerdict::BaselineRed => "BASELINE-RED",
            FileVerdict::Red => "RED",
            FileVerdict::AnchorStop(_) => "ANCHOR-STOP",
            FileVerdict::Unreadable(_) => "UNREADABLE",
            FileVerdict::NotHere => "NOT-HERE",
            FileVerdict::Ready => "READY",
        }
    }
}

/// The verdict of a script whose knives ran: a red baseline wins (nothing else in it can be
/// trusted), then anything but a bite or a control that is not green; an empty script is red,
/// never "all bit", unless it leaves before its first knife on this system.
pub fn verdict_of(sum: &Summary) -> FileVerdict {
    let total = sum.bit + sum.survived + sum.not_fallen + sum.not_run;
    if sum.baseline_red > 0 {
        FileVerdict::BaselineRed
    } else if total == 0 && sum.left_here && sum.control_red == 0 {
        FileVerdict::NotHere
    } else if total > 0 && sum.bit == total && sum.control_red == 0 {
        FileVerdict::AllBit
    } else {
        FileVerdict::Red
    }
}

/// What a script's verdict line says (afb95 N1): `ALL-BIT(reused n)` when some of its bites were
/// taken from the ledger, so that whoever reads only that line still sees it; the tag otherwise.
pub fn verdict_said(v: &FileVerdict, reused: usize) -> String {
    match v {
        FileVerdict::AllBit if reused > 0 => format!("ALL-BIT(reused {reused})"),
        _ => v.tag().to_owned(),
    }
}

/// The line said after a run in which bites were taken from the ledger (afb95 N1).
pub fn reused_note(reused: usize) -> String {
    format!(
        "REUSED {reused} bite(s) taken from the resume ledger, not run now: saves time, not evidence; \
a receipt for a merge or a swap needs reused=0 (or AIB_KNIFE_TREE_CACHE=off)"
    )
}

/// Every knife whose anchor is not in its file (read in `root`) exactly once, counted as
/// [`apply`] counts (non-overlapping; an empty anchor is 0). One line per knife.
pub fn anchor_problems(root: &Path, knives: &[Knife]) -> Vec<String> {
    let mut texts: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for k in knives {
        let text = texts.entry(k.file.clone()).or_insert_with(|| {
            resolve_safe_target(root, &k.file)
                .ok()
                .and_then(|p| fs::read_to_string(p).ok())
        });
        match text {
            None => out.push(format!("{} {}: file not readable", k.name, k.file)),
            Some(t) => {
                // the repo's one count (anchor::count, as apply and knife-anchors count; r45)
                let n = count(t, &k.old);
                if n != 1 {
                    out.push(format!("{} {}: found {n} times", k.name, k.file));
                }
            }
        }
    }
    out
}

/// One script of [`run_files`] and what came of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRun {
    pub path: String,
    pub verdict: FileVerdict,
    pub summary: Summary,
}

/// A script that passed its precheck: its index in the runs, knives, controls (line, words), and
/// whether it leaves before its first knife on this system.
type ReadyScript = (usize, Vec<Knife>, Vec<(usize, Vec<String>)>, bool);

/// `aib-knife run`: many knife scripts in one pass over one isolated tree (one warm build).
/// 1. every script is read from the tree itself (the same source as the code it cuts);
/// 2. every anchor of every script is counted first; a script with one anchor not there exactly
///    once does not run at all (ANCHOR-STOP), and all of those are printed before anything runs;
/// 3. the other scripts run in the order given, each command's baseline first; one red script
///    never stops the others (one pass finds every red).
///
/// With `precheck_only` steps 1 and 2 only: a script that would run is READY.
///
/// `Err` only when the tree cannot be made or a process cannot be started.
pub fn run_files(
    repo: &Path,
    files: &[String],
    src: &Source,
    precheck_only: bool,
) -> Result<Vec<FileRun>, String> {
    if *src == Source::InPlace {
        return Err("aib-knife run: from a commit or the worktree, not in place".into());
    }
    let mut place = Place::open(repo, src)?;
    let mut runs: Vec<FileRun> = Vec::new();
    let mut ready: Vec<ReadyScript> = Vec::new();
    for f in files {
        let text = resolve_safe_target(place.root(), f)
            .map_err(|e| e.to_string())
            .and_then(|p| fs::read_to_string(p).map_err(|e| e.to_string()));
        let t = match text {
            Err(e) => {
                runs.push(FileRun {
                    path: f.clone(),
                    verdict: FileVerdict::Unreadable(vec![format!(
                        "not readable in the tree: {e}"
                    )]),
                    summary: Summary::default(),
                });
                continue;
            }
            Ok(t) => t,
        };
        print_evidence_header(repo, src, Path::new(f), t.as_bytes());
        let (mut knives, mut controls, mut bad, mut left_here) =
            (Vec::new(), Vec::new(), Vec::new(), false);
        for item in parse_sh(&t) {
            match item {
                ShItem::Knife(k) => knives.push(k),
                ShItem::Control { line, cmd } => controls.push((line, cmd)),
                ShItem::EndsHere { line, raw } => {
                    println!("ENDS-HERE {f} line={line} raw={raw}");
                    left_here = true;
                }
                ShItem::Unparseable { line, why, .. } => {
                    bad.push(format!("line {line}: unparseable ({why})"))
                }
                ShItem::NonKnifeAction { line, raw } => {
                    bad.push(format!("line {line}: not a knife: {raw}"))
                }
            }
        }
        if knives.is_empty() && bad.is_empty() && !left_here {
            bad.push("no knife found".to_owned());
        }
        let verdict = if !bad.is_empty() {
            Some(FileVerdict::Unreadable(bad))
        } else {
            let p = anchor_problems(place.root(), &knives);
            (!p.is_empty()).then_some(FileVerdict::AnchorStop(p))
        };
        match verdict {
            Some(v) => runs.push(FileRun {
                path: f.clone(),
                verdict: v,
                summary: Summary::default(),
            }),
            None => {
                ready.push((runs.len(), knives, controls, left_here));
                runs.push(FileRun {
                    path: f.clone(),
                    verdict: if precheck_only {
                        FileVerdict::Ready
                    } else {
                        FileVerdict::Red
                    },
                    summary: Summary::default(),
                });
            }
        }
    }
    for r in &runs {
        if let FileVerdict::AnchorStop(lines) | FileVerdict::Unreadable(lines) = &r.verdict {
            for l in lines {
                println!("PRECHECK {} {}: {l}", r.verdict.tag(), r.path);
            }
        }
    }
    if precheck_only {
        ready.clear();
    }
    // one run: the switches printed once, the tree named once, green baselines shared by its
    // scripts and by nothing after it (9ad07 M2)
    let cfg = ResumeConfig::from_env();
    if !ready.is_empty() {
        println!("{}", cfg.describe());
    }
    let tree_id = if cfg.is_active() && !ready.is_empty() {
        tree_id_of(repo, src)
    } else {
        String::new()
    };
    let mut first_ledger: Option<Arc<ResumeLedger>> = None;
    for (i, knives, controls, left_here) in ready {
        let path = runs[i].path.clone();
        println!("FILE-START {path}");
        let (control_green, control_red, undecided) = run_controls(repo, src, &controls)?;
        // one ledger per script, as run_sh_file keys it (the script's path in the tree)
        let mut ledger = ResumeLedger::open(cfg.clone(), path.clone()).on_tree(tree_id.clone());
        if let Some(first) = &first_ledger {
            ledger = ledger.sharing_baselines(first);
        }
        let ledger = Arc::new(ledger);
        first_ledger.get_or_insert_with(|| ledger.clone());
        // the uid by the knife's place in its script, as run_sh_file keys it, then ordered
        let tagged = order_knives(
            &ledger,
            knives
                .into_iter()
                .enumerate()
                .map(|(idx, k)| (knife_uid(&path, &k, idx), k))
                .collect(),
        );
        // the resume summary counts the script's knives (it said total=0)
        ledger.stats.lock().unwrap_or_else(|e| e.into_inner()).total = tagged.len();
        let sum = Arc::new(Mutex::new(Summary {
            not_run: undecided,
            left_here,
            control_green,
            control_red,
            ..Summary::default()
        }));
        run_batch_in(
            repo,
            src,
            &mut place,
            tagged,
            true,
            sum.clone(),
            ledger.clone(),
        )?;
        ledger.print_summary();
        let s = sum.lock().unwrap_or_else(|e| e.into_inner()).clone();
        runs[i].verdict = verdict_of(&s);
        runs[i].summary = s;
        let r = &runs[i];
        println!(
            "FILE {} verdict={} bit={} survived={} not_fallen={} not_run={} baseline_red={} control_green={} control_red={} reused={}",
            r.path,
            verdict_said(&r.verdict, r.summary.reused),
            r.summary.bit,
            r.summary.survived,
            r.summary.not_fallen,
            r.summary.not_run,
            r.summary.baseline_red,
            r.summary.control_green,
            r.summary.control_red,
            r.summary.reused
        );
    }
    Ok(runs)
}

/// The closing lines of `aib-knife run` and its exit code: 0 only when every script is
/// ALL-BIT or NOT-HERE with at least one ALL-BIT (or, with `--precheck-only`, READY); 1
/// otherwise. Each other kind is listed by name.
pub fn report_files(runs: &[FileRun]) -> i32 {
    let mut by: BTreeMap<&'static str, Vec<&str>> = BTreeMap::new();
    for r in runs {
        by.entry(r.verdict.tag()).or_default().push(r.path.as_str());
    }
    let n = |t: &str| by.get(t).map_or(0, Vec::len);
    let reused: usize = runs.iter().map(|r| r.summary.reused).sum();
    println!(
        "RUN files={} all_bit={} not_here={} ready={} red={} baseline_red={} anchor_stop={} unreadable={} reused={reused}",
        runs.len(),
        n("ALL-BIT"),
        n("NOT-HERE"),
        n("READY"),
        n("RED"),
        n("BASELINE-RED"),
        n("ANCHOR-STOP"),
        n("UNREADABLE")
    );
    for t in ["RED", "BASELINE-RED", "ANCHOR-STOP", "UNREADABLE"] {
        if let Some(v) = by.get(t) {
            println!("{t}: {}", v.join(" "));
        }
    }
    if reused > 0 {
        println!("{}", reused_note(reused));
    }
    let all_bit = n("ALL-BIT") > 0 && n("ALL-BIT") + n("NOT-HERE") == runs.len();
    if all_bit || (!runs.is_empty() && n("READY") == runs.len()) {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    /// The lock goes with the run, also while a second handle of it is open: what a child started by
    /// another thread holds for a moment.
    #[test]
    fn the_lock_goes_with_the_run() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let (j, _) = Journal::open(&t.path).unwrap();
        let _copy = j.lock.try_clone().unwrap();
        assert!(Journal::open(&t.path).is_err(), "reason: not_locked");
        drop(j);
        let next = Journal::open(&t.path).err();
        assert!(next.is_none(), "reason: still_locked {next:?}");
    }

    /// The shell of this system starts in the caller's tree and finds its file there (Windows:
    /// cmd.exe goes to another folder when given a `\\?\` one); a folder not there is refused, not made.
    #[test]
    fn a_command_runs_in_the_callers_tree() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("here.txt"), "found it\n").unwrap();
        let root = work_root(&t.path).unwrap();
        assert!(root.is_absolute() && !root.to_string_lossy().starts_with(r"\\?\"));
        let show = if cfg!(windows) {
            ["cmd", "/C", "type here.txt"]
        } else {
            ["sh", "-c", "cat here.txt"]
        };
        let r = run_plain(&root, &show.map(str::to_owned), 60).unwrap();
        assert_eq!(r.rc, Some(0), "{r:?}");
        assert!(r.output.unwrap().contains("found it"), "ran_elsewhere");
        let gone = t.path.join("gone");
        assert!(work_root(&gone).is_err(), "taken");
        assert!(!gone.exists(), "made");
    }

    /// A root a test left read-only folders in is still removed whole (9ad07 12-17 ①).
    #[cfg(unix)]
    #[test]
    fn temp_root_with_read_only_folders_is_removed_whole() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempRoot::create("aib-knife-test").unwrap();
        let path = t.path.clone();
        let deep = t.worker_tmp().join("ro").join("inner");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("f"), "x").unwrap();
        fs::set_permissions(deep.join("f"), fs::Permissions::from_mode(0o400)).unwrap();
        fs::set_permissions(&deep, fs::Permissions::from_mode(0o500)).unwrap();
        fs::set_permissions(t.worker_tmp().join("ro"), fs::Permissions::from_mode(0o500)).unwrap();
        drop(t);
        assert!(!path.exists(), "left_behind");
    }

    /// A link in the root to a read-only folder outside: the root goes, the folder outside keeps its
    /// mode and its file (the walk never follows a link).
    #[cfg(unix)]
    #[test]
    fn temp_root_link_out_is_not_followed() {
        use std::os::unix::fs::PermissionsExt;
        let outside = TempRoot::create("aib-knife-test-out").unwrap();
        let keep = outside.path.join("keep");
        fs::create_dir_all(&keep).unwrap();
        fs::write(keep.join("f"), "x").unwrap();
        fs::set_permissions(&keep, fs::Permissions::from_mode(0o500)).unwrap();
        let t = TempRoot::create("aib-knife-test").unwrap();
        let path = t.path.clone();
        std::os::unix::fs::symlink(&keep, t.worker_tmp().join("out")).unwrap();
        drop(t);
        assert!(!path.exists(), "left_behind");
        let mode = fs::metadata(&keep).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o500, "followed_the_link");
        assert!(keep.join("f").exists(), "removed_outside");
        fs::set_permissions(&keep, fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// The bytes of `name` under `root`.
    fn at(root: &Path, name: &str) -> String {
        fs::read_to_string(root.join(name)).unwrap_or_default()
    }

    fn noted<'a>(rel: &'a str, orig: &'a str, new: &'a str) -> Noted<'a> {
        Noted {
            rel,
            orig: orig.as_bytes(),
            new: new.as_bytes(),
        }
    }

    #[test]
    fn a_killed_in_place_run_is_put_back_by_the_next() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let (own, knifed) = ("one\ntwo\n", "one\nKNIFE\n");
        fs::write(t.path.join("a.rs"), own).unwrap();
        let (j, back) = Journal::open(&t.path).unwrap();
        assert!(back.is_empty(), "first_open");
        j.note_all(&[noted("a.rs", own, knifed)]).unwrap();
        fs::write(t.path.join("a.rs"), knifed).unwrap();
        // another run in the same tree meanwhile is refused, and touches nothing
        let again = Journal::open(&t.path).err().unwrap_or_default();
        assert!(again.contains("another aib-knife"), "second_run: {again}");
        // killed here: the lock goes, the note stays
        drop(j);
        let (j, back) = Journal::open(&t.path).unwrap();
        assert_eq!(back, ["a.rs"], "put_back_path");
        assert_eq!(at(&t.path, "a.rs"), own, "put_back_bytes");
        drop(j);
        assert!(Journal::open(&t.path).unwrap().1.is_empty(), "note_gone");
    }

    /// afb95 12-12 M1: what the file holds when the next run looks. A write cut short is ours;
    /// its own text again only takes the note away; anything else is somebody's, and stays.
    #[test]
    fn a_file_somebody_changed_since_is_not_written_over() {
        let (own, knifed) = ("one\ntwo\nthree\n", "one\nKNIFE\nthree\n");
        for (now, want, why) in [
            (knifed, Ok(1), "knifed"),
            (own, Ok(0), "own_again"),
            ("", Ok(1), "empty"),
            ("one\nKNI", Ok(1), "cut_going_in"),
            ("one\ntwo\nth", Ok(1), "cut_going_back"),
            ("one\nKNIFE\nthree\nmine\n", Err(()), "more_after_the_knife"),
            ("another branch\n", Err(()), "another_branch"),
        ] {
            let t = TempRoot::create("aib-knife-test").unwrap();
            fs::write(t.path.join("a.rs"), own).unwrap();
            let (j, _) = Journal::open(&t.path).unwrap();
            j.note_all(&[noted("a.rs", own, knifed)]).unwrap();
            fs::write(t.path.join("a.rs"), now).unwrap();
            let note = t.path.join("target/aib-knife/restore");
            let got = j.put_back();
            assert_eq!(
                got.as_ref().map(Vec::len).map_err(drop),
                want,
                "{why}: {got:?}"
            );
            if let Err(said) = got {
                assert_eq!(at(&t.path, "a.rs"), now, "written_over {why}");
                assert!(note.exists(), "note_lost {why}");
                let kept = "target/aib-knife/restore.own-0";
                assert_eq!(at(&t.path, kept), own, "own_text_lost {why}");
                assert!(said.contains("own-0"), "where_not_said {said}");
                drop(j);
                assert!(restore(&t.path).is_err(), "taken_next_time {why}");
            } else {
                assert_eq!(at(&t.path, "a.rs"), own, "not_put_back {why}");
                assert!(!note.exists(), "note_left {why}");
            }
        }
    }

    /// Two files noted at once: killed with only the first changed, or both, each is as it was
    /// (bytes with no line break at the end, and a length's digits as bytes, included). One
    /// changed by somebody: neither is written.
    #[test]
    fn several_files_are_put_back_together() {
        let (a, b) = ("one\n7\nb.rs", "\n\r\ntwo");
        for (first, second, want) in [
            ("knife a", b, Some(vec!["a.rs"])),
            ("knife a", "knife b", Some(vec!["a.rs", "b.rs"])),
            ("knife a", "mine", None),
        ] {
            let t = TempRoot::create("aib-knife-test").unwrap();
            fs::write(t.path.join("a.rs"), a).unwrap();
            fs::write(t.path.join("b.rs"), b).unwrap();
            let (j, _) = Journal::open(&t.path).unwrap();
            j.note_all(&[noted("a.rs", a, "knife a"), noted("b.rs", b, "knife b")])
                .unwrap();
            fs::write(t.path.join("a.rs"), first).unwrap();
            fs::write(t.path.join("b.rs"), second).unwrap();
            let back = j.put_back();
            let now = (at(&t.path, "a.rs"), at(&t.path, "b.rs"));
            match want {
                Some(w) => {
                    assert_eq!(back.unwrap(), w, "put_back_paths");
                    assert_eq!(now, (a.to_owned(), b.to_owned()), "bytes");
                }
                None => {
                    assert!(back.is_err(), "taken");
                    assert_eq!(now, (first.to_owned(), second.to_owned()), "written_first");
                }
            }
        }
    }

    /// A note with one bad entry writes no file at all and stays: a path out of the tree, an
    /// entry cut short, a length that does not read, a file named twice, a file that is a folder
    /// now, no entry, and a note of an older form.
    #[test]
    fn a_note_is_read_whole_before_the_first_file_is_written() {
        let head = "aib-knife restore 3\n";
        let a = "a.rs\n3\n7\noneCHANGED";
        for (name, note) in [
            ("out", format!("{head}{a}../outside\n4\n5\nmineother")),
            ("short", format!("{head}{a}b.rs\n3\n9\ntwoCHANGED")),
            ("length", format!("{head}{a}b.rs\n3\nx\ntwoCHANGED")),
            ("twice", format!("{head}{a}./a.rs\n3\n7\ntwoCHANGED")),
            ("folder", format!("{head}{a}dir\n3\n7\ntwoCHANGED")),
            ("none", head.to_owned()),
            ("older", "a.rs\none".to_owned()),
            ("older_2", "aib-knife restore 2\na.rs\n3\none".to_owned()),
        ] {
            let t = TempRoot::create("aib-knife-test").unwrap();
            let root = t.path.join("repo");
            fs::create_dir_all(root.join("target/aib-knife")).unwrap();
            fs::create_dir_all(root.join("dir")).unwrap();
            fs::write(t.path.join("outside"), "other").unwrap();
            fs::write(root.join("a.rs"), "CHANGED").unwrap();
            fs::write(root.join("b.rs"), "CHANGED").unwrap();
            let at_note = root.join("target/aib-knife/restore");
            fs::write(&at_note, note).unwrap();
            let said = Journal::open(&root).err().expect("taken");
            if name != "twice" {
                let at = "text before the knife is in";
                assert!(said.contains(at), "no_note_path {name}: {said}");
            }
            assert_eq!(at(&root, "a.rs"), "CHANGED", "written_first: {name}");
            assert_eq!(at(&t.path, "outside"), "other", "outside: {name}");
            assert!(at_note.exists(), "note_lost: {name}");
        }
    }

    /// What a note could not put back is refused before anything is changed.
    #[test]
    fn a_note_refuses_a_file_named_twice_and_a_path_of_two_lines() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("a.rs"), "one").unwrap();
        let (j, _) = Journal::open(&t.path).unwrap();
        let twice = j.note_all(&[noted("a.rs", "one", "x"), noted("./a.rs", "x", "y")]);
        assert!(twice.is_err_and(|e| e.contains("twice")), "named_twice");
        let two_lines = j.note_all(&[noted("a.rs\nb", "one", "x")]);
        assert!(
            two_lines.is_err_and(|e| e.contains("line break")),
            "two_lines"
        );
        assert!(j.note_all(&[]).is_err(), "no_file");
        assert!(!t.path.join("target/aib-knife/restore").exists(), "noted");
    }

    /// The file changed by somebody while the knife ran: the run stops, the text stays.
    #[cfg(unix)]
    #[test]
    fn a_file_changed_while_the_knife_runs_stops_the_run() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("f.txt"), "one\n").unwrap();
        let sh = "grep -q one f.txt && exit 0; echo mine > f.txt; exit 1";
        let k = Knife {
            name: "edited".into(),
            file: "f.txt".into(),
            old: "one".into(),
            new: "cut".into(),
            expect_fail: "t".into(),
            cmd: vec!["sh".into(), "-c".into(), sh.into()],
            timeout_s: 60,
        };
        let r = run_knives_with_workers(&t.path, &Source::InPlace, vec![k], true, 1, 0);
        assert!(
            r.is_err_and(|e| e.contains("changed by somebody")),
            "went_on"
        );
        assert_eq!(at(&t.path, "f.txt"), "mine\n", "written_over");
    }

    /// afb95 12-12 5330ea214e L3: a command that puts the file back itself bites nothing, however
    /// red it is; the next knife goes on.
    #[test]
    fn a_knife_the_command_put_back_is_no_bite() {
        // the file is as the shell's own `echo one` writes it
        let (own, sh) = if cfg!(windows) {
            (
                "one\r\n",
                [
                    "cmd",
                    "/C",
                    "findstr one f.txt >nul && exit 0 || (findstr cut f.txt >nul && echo one> f.txt\
                     & echo test m::t ... FAILED& exit 1)",
                ],
            )
        } else {
            (
                "one\n",
                [
                    "sh",
                    "-c",
                    "grep -q one f.txt && exit 0; grep -q cut f.txt && echo one > f.txt; \
                     echo 'test m::t ... FAILED'; exit 1",
                ],
            )
        };
        for src in [Source::InPlace, Source::Worktree] {
            let t = TempRoot::create("aib-knife-test").unwrap();
            fs::write(t.path.join("f.txt"), own).unwrap();
            let knife = |new: &str| Knife {
                name: new.into(),
                file: "f.txt".into(),
                old: "one".into(),
                new: new.into(),
                expect_fail: "t".into(),
                cmd: sh.map(String::from).to_vec(),
                timeout_s: 60,
            };
            let knives = vec![knife("cut"), knife("stays")];
            let sum = run_knives_with_workers(&t.path, &src, knives, true, 1, 0).unwrap();
            assert_eq!((sum.bit, sum.not_run), (1, 1), "put_back_and_bit {src:?}");
            assert_eq!(at(&t.path, "f.txt"), own, "{src:?}");
        }
    }

    /// aeb5c 12-12 5330ea214e L1: a program that is not on this machine leaves every knife of it
    /// NOT-RUN and counted, and the knives of another program still run.
    #[test]
    fn a_program_not_here_is_each_knifes_not_run() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("f.txt"), "one\n").unwrap();
        let knife = |name: &str, cmd: &[&str]| Knife {
            name: name.into(),
            file: "f.txt".into(),
            old: "one".into(),
            new: "cut".into(),
            expect_fail: "t".into(),
            cmd: cmd.iter().map(|c| (*c).to_owned()).collect(),
            timeout_s: 60,
        };
        let here: &[&str] = if cfg!(windows) {
            &["cmd", "/C", "exit 0"]
        } else {
            &["sh", "-c", "exit 0"]
        };
        let gone: &[&str] = &["aib-no-such-program"];
        let knives = vec![knife("a", gone), knife("b", gone), knife("c", here)];
        let sum = run_knives_with_workers(&t.path, &Source::InPlace, knives, true, 1, 0)
            .expect("stopped_whole");
        assert_eq!((sum.not_run, sum.survived), (2, 1), "not_counted");
        assert_eq!(at(&t.path, "f.txt"), "one\n");
    }

    /// The knife's text could not be written: said, and the file is as it was with no note left.
    #[test]
    fn a_knife_not_written_is_undone_at_once() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("a.rs"), "one").unwrap();
        let (j, _) = Journal::open(&t.path).unwrap();
        j.note_all(&[noted("a.rs", "one", "knife")]).unwrap();
        // half of it went in, then the write failed: a folder stands for the full disk
        fs::write(t.path.join("a.rs"), "kni").unwrap();
        let place = Place::Here(t.path.clone(), j);
        let said = put_in(&place, &t.path, b"knife").unwrap_err();
        assert!(said.contains("the file is as it was"), "{said}");
        assert_eq!(at(&t.path, "a.rs"), "one", "left_half");
        assert!(
            !t.path.join("target/aib-knife/restore").exists(),
            "note_left"
        );
    }

    #[test]
    fn a_restore_note_that_leaves_the_tree_writes_nothing() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let root = t.path.join("repo");
        fs::create_dir_all(root.join("target/aib-knife")).unwrap();
        fs::write(t.path.join("outside"), "mine").unwrap();
        let note = "aib-knife restore 3\n../outside\n5\n4\nothermine";
        fs::write(root.join("target/aib-knife/restore"), note).unwrap();
        assert!(Journal::open(&root).is_err(), "escape_refused");
        assert_eq!(fs::read_to_string(t.path.join("outside")).unwrap(), "mine");
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_leaves_before_its_first_knife_is_no_failure_and_no_bite() {
        // a system no test runs on, so the file leaves on every one of them
        let leave = "if [ \"$(uname -s)\" != Plan9 ]; then echo \"SKIP\"; exit 0; fi\n";
        let t = TempRoot::create("aib-knife-leave").unwrap();
        for (sh, code, why) in [
            (leave.to_owned(), 0, "left_at_once"),
            (format!("cp a b\n{leave}"), 1, "a_line_not_read_before"),
            ("set -eu\n".to_owned(), 1, "no_knife_and_no_leave"),
        ] {
            let f = t.path.join("k.sh");
            fs::write(&f, sh).unwrap();
            let sum = run_sh_file(&t.path, &f, &Source::InPlace, 1).unwrap();
            assert_eq!((sum.bit, sum.exit_code(true, 0)), (0, code), "{why}");
        }
    }

    /// In place: the note is there while the knife is in, the file is as it was afterwards, and a
    /// knife nothing notices is not a bite.
    #[test]
    fn in_place_bites_survives_and_puts_the_file_back() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        fs::write(t.path.join("f.txt"), "one\nspare\n").unwrap();
        // each system's own shell: no `sh` on a Windows PATH (aeb5c 2f4687f93e L1)
        let cmd = if cfg!(windows) {
            [
                "cmd",
                "/C",
                r"findstr one f.txt >nul && exit 0 & (if exist target\aib-knife\restore echo test m::t ... FAILED) & exit 1",
            ]
        } else {
            [
                "sh",
                "-c",
                "grep -q one f.txt && exit 0; test -f target/aib-knife/restore \
                 && echo 'test m::t ... FAILED'; exit 1",
            ]
        };
        let knife = |name: &str, old: &str| Knife {
            name: name.into(),
            file: "f.txt".into(),
            old: old.into(),
            new: "cut".into(),
            expect_fail: "t".into(),
            cmd: cmd.map(str::to_owned).into(),
            timeout_s: 60,
        };
        let knives = vec![knife("bites", "one"), knife("survives", "spare")];
        let s = run_knives_with_workers(&t.path, &Source::InPlace, knives, true, 1, 0).unwrap();
        assert_eq!((s.bit, s.survived, s.not_run), (1, 1, 0), "in_place_counts");
        assert_eq!(
            fs::read_to_string(t.path.join("f.txt")).unwrap(),
            "one\nspare\n"
        );
        assert!(!t.path.join("target/aib-knife/restore").exists());
        let two = run_knives_with_workers(&t.path, &Source::InPlace, Vec::new(), true, 2, 0);
        assert!(two.is_err(), "one_worker");
    }

    #[test]
    fn a_control_is_green_only_by_its_own_words_and_its_exit() {
        let said = |rc: Option<i32>, timed_out: bool, out: &str| {
            decide_control(&Run {
                rc,
                timed_out,
                leftovers: Leftovers::NoneSeen,
                output: Some(out.to_owned()),
            })
        };
        let (g, r) = (
            "KNIFE X0 control: GREEN rc=0 ran_ok=3\n",
            "KNIFE X0 control t::: RED rc=0 ran_ok=1\n",
        );
        assert_eq!(said(Some(0), false, g), Some(true), "green");
        assert_eq!(said(Some(1), false, &format!("{g}{r}")), Some(false), "red");
        // a RED line with exit 0, no line at all, no verdict (2), the limit, killed
        assert_eq!(
            said(Some(0), false, &format!("{g}{r}")),
            None,
            "red_exits_0"
        );
        assert_eq!(said(Some(0), false, "done\n"), None, "said_nothing");
        assert_eq!(said(Some(2), false, g), None, "no_verdict");
        assert_eq!(said(Some(0), true, g), None, "past_its_limit");
        assert_eq!(said(None, false, g), None, "killed");
    }

    #[test]
    fn a_control_not_green_is_never_a_pass() {
        let sum = |green, red, not_run, bit| Summary {
            control_green: green,
            control_red: red,
            not_run,
            bit,
            ..Summary::default()
        };
        assert_eq!(sum(1, 0, 0, 2).exit_code(true, 2), 0, "all_good");
        assert_eq!(sum(1, 0, 0, 0).exit_code(true, 0), 0, "controls_only");
        assert_eq!(sum(1, 1, 0, 2).exit_code(true, 2), 1, "red_control");
        assert_eq!(sum(1, 0, 1, 2).exit_code(true, 3), 1, "no_verdict");
        assert_eq!(sum(0, 0, 0, 0).exit_code(true, 0), 1, "nothing_ran");
        let left = Summary {
            left_here: true,
            ..sum(0, 1, 0, 0)
        };
        assert_eq!(left.exit_code(true, 0), 1, "red_then_left");
    }

    /// In place the control finds the tree not held: it takes the same lock itself.
    #[cfg(unix)]
    #[test]
    fn a_control_runs_with_the_tree_free() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let cmd = |say: &str| {
            let sh = format!("test ! -e target/aib-knife && echo 'KNIFE X0 control: {say} rc=0'");
            vec!["sh".to_owned(), "-c".to_owned(), sh]
        };
        let one = |say| run_controls(&t.path, &Source::InPlace, &[(3, cmd(say))]).unwrap();
        assert_eq!(one("GREEN"), (1, 0, 0), "tree_held");
        assert_eq!(one("RED"), (0, 0, 1), "red_with_exit_0");
    }

    #[test]
    fn refuses_parent_dir_and_absolute_paths() {
        let root = TempRoot::create("aib-knife-test").unwrap();
        assert!(resolve_safe_target(&root.path, "/etc/passwd").is_err());
        assert!(resolve_safe_target(&root.path, "../outside").is_err());
        fs::write(root.path.join("ok.txt"), "hello").unwrap();
        assert!(resolve_safe_target(&root.path, "ok.txt").is_ok());
        let p = root.path.clone();
        root.cleanup();
        assert!(!p.exists());
    }

    #[test]
    fn a_page_that_could_not_run_here_is_no_bite() {
        let said = |out: &str| {
            let r = Run {
                rc: Some(1),
                timed_out: false,
                leftovers: Leftovers::NoneSeen,
                output: Some(out.to_owned()),
            };
            decide_node_page(1, Some(true), Some(&r)).outcome
        };
        let red = "AssertionError: reason: word_gone\n";
        assert_eq!(said(red), Outcome::Bit);
        let not = format!("{red}{} here\n", crate::outcome::NOT_RUN[0]);
        assert_eq!(said(&not), Outcome::Undecided(Why::NotRunHere), "bit");
        let late = format!("{red}ws-static: TIMEOUT after 90 s\n");
        assert_eq!(said(&late), Outcome::Undecided(Why::Timeout), "late_bit");
    }

    /// aeb5c 12-12 L3: exit 0 without its own word is neither a green start nor a knife nobody
    /// noticed.
    #[test]
    fn a_page_passes_only_when_it_says_so() {
        let run = |out: &str| Run {
            rc: Some(0),
            timed_out: false,
            leftovers: Leftovers::NoneSeen,
            output: Some(out.to_owned()),
        };
        let mut k = Knife {
            name: "page".into(),
            file: "apps/web/a.js".into(),
            old: "a".into(),
            new: "b".into(),
            expect_fail: "the_page_is_checked_without_a_browser".into(),
            cmd: vec!["cargo".into()],
            timeout_s: 60,
        };
        let (all, cut) = (run("ws-static: 9 項全部通過\n"), run("ws-static: 9\n"));
        assert_eq!(baseline(&k, &all), Noop::Green);
        assert_eq!(baseline(&k, &cut), Noop::Red, "green_start");
        let judged = |r: &Run| decide_node_page(1, Some(true), Some(r)).outcome;
        assert_eq!(judged(&all), Outcome::Survived);
        assert_eq!(judged(&cut), Outcome::NotFallen, "said_nobody_noticed");
        // another command's own words are not asked for that
        k.file = "crates/a.rs".into();
        assert_eq!(baseline(&k, &cut), Noop::Green);
    }

    #[test]
    fn a_red_baseline_wins_and_only_all_bites_is_all_bit() {
        let s = |bit, survived, not_run, baseline_red| Summary {
            bit,
            survived,
            not_run,
            baseline_red,
            ..Summary::default()
        };
        assert_eq!(verdict_of(&s(3, 0, 0, 0)), FileVerdict::AllBit);
        assert_eq!(verdict_of(&s(2, 1, 0, 0)), FileVerdict::Red);
        assert_eq!(verdict_of(&s(2, 0, 1, 0)), FileVerdict::Red);
        // a red baseline is never "red because a knife missed" and never "all bit"
        assert_eq!(verdict_of(&s(2, 0, 1, 1)), FileVerdict::BaselineRed);
        assert_eq!(verdict_of(&s(0, 1, 2, 2)), FileVerdict::BaselineRed);
        assert_eq!(verdict_of(&s(0, 0, 0, 0)), FileVerdict::Red);
        // a control that is not green is never "all bit"; a file for another system is no red
        let ctl = Summary {
            control_red: 1,
            ..s(3, 0, 0, 0)
        };
        assert_eq!(verdict_of(&ctl), FileVerdict::Red);
        let away = Summary {
            left_here: true,
            ..s(0, 0, 0, 0)
        };
        assert_eq!(verdict_of(&away), FileVerdict::NotHere);
    }

    #[test]
    fn every_anchor_not_there_once_is_named_before_anything_runs() {
        let root = TempRoot::create("aib-knife-test").unwrap();
        fs::write(root.path.join("a.txt"), "one two two\n").unwrap();
        let k = |name: &str, file: &str, old: &str| Knife {
            name: name.into(),
            file: file.into(),
            old: old.into(),
            new: "x".into(),
            expect_fail: "t::a".into(),
            cmd: vec!["true".into()],
            timeout_s: 10,
        };
        let p = anchor_problems(
            &root.path,
            &[
                k("K1", "a.txt", "one"),
                k("K2", "a.txt", "two"),
                k("K3", "a.txt", "three"),
                k("K4", "a.txt", ""),
                k("K5", "gone.txt", "one"),
            ],
        );
        assert_eq!(
            p,
            vec![
                "K2 a.txt: found 2 times",
                "K3 a.txt: found 0 times",
                "K4 a.txt: found 0 times",
                "K5 gone.txt: file not readable",
            ]
        );
        root.cleanup();
    }

    /// One pass over four scripts: one bites, one has a red baseline (its "bite" is not one),
    /// one has an anchor that is gone (nothing of it runs), one does not bite. Run for real.
    #[cfg(unix)]
    #[test]
    fn run_files_judges_each_script_and_never_counts_a_red_baseline_as_a_bite() {
        let repo = tempfile::tempdir().unwrap();
        let d = repo.path();
        fs::write(d.join("a.txt"), "ok\n").unwrap();
        let test_cmd = r#"sh -c 'grep -q ok a.txt && echo "test t::a ... ok" || { echo "test t::a ... FAILED"; exit 1; }'"#;
        let always_red = r#"sh -c 'echo "test t::a ... FAILED"; exit 1'"#;
        let line = |old: &str, new: &str, cmd: &str| {
            format!(
                "python3 -I scripts/knife.py a.txt '{old}' '{new}' --expect-fail t::a -- {cmd}\n"
            )
        };
        fs::write(d.join("k-bit.sh"), line("ok", "no", test_cmd)).unwrap();
        fs::write(d.join("k-base.sh"), line("ok", "no", always_red)).unwrap();
        fs::write(d.join("k-anchor.sh"), line("zzz", "no", test_cmd)).unwrap();
        fs::write(d.join("k-survive.sh"), line("ok", "okay", test_cmd)).unwrap();
        let files: Vec<String> = ["k-bit.sh", "k-base.sh", "k-anchor.sh", "k-survive.sh"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let pre = run_files(d, &files, &Source::Worktree, true).unwrap();
        let v: Vec<&str> = pre.iter().map(|r| r.verdict.tag()).collect();
        assert_eq!(v, ["READY", "READY", "ANCHOR-STOP", "READY"], "{pre:?}");
        assert_eq!(report_files(&pre), 1);
        assert_eq!(report_files(&pre[..2]), 0);
        let runs = run_files(d, &files, &Source::Worktree, false).unwrap();
        let v: Vec<&str> = runs.iter().map(|r| r.verdict.tag()).collect();
        assert_eq!(
            v,
            ["ALL-BIT", "BASELINE-RED", "ANCHOR-STOP", "RED"],
            "{runs:?}"
        );
        assert_eq!(runs[0].summary.bit, 1);
        assert_eq!((runs[1].summary.bit, runs[1].summary.baseline_red), (0, 1));
        assert_eq!(runs[2].summary, Summary::default());
        assert_eq!(runs[3].summary.survived, 1);
        assert_eq!(report_files(&runs), 1);
        assert_eq!(report_files(&runs[..1]), 0);
        assert_eq!(report_files(&[]), 1);
        // the caller's tree is never cut
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "ok\n");
    }

    #[test]
    fn page_knives_route_to_node_directly() {
        let k = Knife {
            name: "EZ1".into(),
            file: "apps/web/dist/ws.js".into(),
            old: "a".into(),
            new: "b".into(),
            expect_fail: "the_page_is_checked_without_a_browser".into(),
            cmd: vec!["cargo".into(), "test".into()],
            timeout_s: 900,
        };
        let (cmd, t) = effective_cmd(&k);
        let want = "node --no-concurrent-sparkplug apps/web/test/ws-static.test.cjs";
        assert_eq!(cmd.join(" "), want, "flag_off");
        assert_eq!(t, 60);
    }

    /// 9ad07 12-16 L1: knives of one command stay together, with fail-first too, so a baseline
    /// runs once per command (in each rank), not at every switch.
    #[test]
    fn knives_of_one_command_stay_together_inside_each_fail_first_rank() {
        let state = tempfile::tempdir().unwrap();
        let cfg = ResumeConfig {
            tree_cache_on: false,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(state.path().join("ledger.jsonl")),
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 86_400,
        };
        let k = |name: &str, test: &str| Knife {
            name: name.into(),
            file: "crates/demo/src/lib.rs".into(),
            old: "a".into(),
            new: "b".into(),
            expect_fail: "t::a".into(),
            cmd: vec!["cargo".into(), "test".into(), test.into()],
            timeout_s: 10,
        };
        let knives = [
            k("A", "one"),
            k("B", "two"),
            k("C", "one"),
            k("D", "two"),
            k("E", "one"),
        ];
        let tagged = |l: &ResumeLedger| -> Vec<(String, Knife)> {
            assert!(
                l.cfg.is_active(),
                "fail-first only orders a run with a ledger"
            );
            knives
                .iter()
                .enumerate()
                .map(|(i, kn)| (knife_uid("s.sh", kn, i), kn.clone()))
                .collect()
        };
        let names =
            |v: &[(String, Knife)]| v.iter().map(|(_, k)| k.name.clone()).collect::<Vec<_>>();
        let switches =
            |v: &[(String, Knife)]| 1 + v.windows(2).filter(|w| w[0].1.cmd != w[1].1.cmd).count();
        // all new: one block per command, so two baselines for two commands
        let l1 = ResumeLedger::open(cfg.clone(), "s.sh".into()).on_tree("git-tree:t".into());
        let o = order_knives(&l1, tagged(&l1));
        assert_eq!(names(&o), ["A", "C", "E", "B", "D"]);
        assert_eq!(switches(&o), 2);
        // B and C failed last time: they go first, and each rank keeps its commands together
        for (uid, kn) in tagged(&l1) {
            if kn.name == "B" || kn.name == "C" {
                l1.record_result(
                    &uid,
                    &kn.name,
                    "crates/demo",
                    0.0,
                    1.0,
                    "SURVIVED",
                    &l1.knife_tree_hash(&kn),
                );
            }
        }
        let l2 = ResumeLedger::open(cfg.clone(), "s.sh".into()).on_tree("git-tree:t".into());
        let o = order_knives(&l2, tagged(&l2));
        assert_eq!(names(&o), ["C", "B", "A", "E", "D"]);
        // fail-first off: the same blocks, in the order the script has them
        let off = ResumeLedger::open(
            ResumeConfig {
                fail_first_on: false,
                ..cfg
            },
            "s.sh".into(),
        )
        .on_tree("git-tree:t".into());
        assert_eq!(
            names(&order_knives(&off, tagged(&off))),
            ["A", "C", "E", "B", "D"]
        );
    }

    /// 9ad07 12-16 M1: a commit is named by its own git tree, whatever is checked out; a working
    /// tree by every file in it; what cannot be told is empty (and then nothing is reused).
    #[cfg(unix)]
    /// #24 / afb95 N3: a root made from a commit answers `git ls-files` with the commit's files,
    /// and its .git has no hooks (no template is copied in).
    #[cfg(unix)]
    #[test]
    fn a_root_from_a_commit_lists_its_files_and_has_no_hooks() {
        let repo = tempfile::tempdir().unwrap();
        let d = repo.path();
        let git = |dir: &Path, args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        git(d, &["init", "-q"]);
        fs::create_dir_all(d.join("d")).unwrap();
        fs::write(d.join("a.txt"), "a\n").unwrap();
        fs::write(d.join("d/b.txt"), "b\n").unwrap();
        git(d, &["add", "-A"]);
        git(d, &["commit", "-qm", "one"]);
        let sha = git(d, &["rev-parse", "HEAD"]);
        fs::write(d.join("not-committed.txt"), "x\n").unwrap();
        let root = TempRoot::create("aib-knife-test-root").unwrap();
        populate_root(d, &Source::Commit(sha), &root).unwrap();
        let listed = git(&root.path, &["ls-files"]);
        assert_eq!(listed, "a.txt\nd/b.txt", "reason: ls_files_not_the_commit");
        let hooks = root.path.join(".git").join("hooks");
        let n = fs::read_dir(&hooks).map(|r| r.count()).unwrap_or(0);
        assert_eq!(n, 0, "reason: template_hooks_copied");
    }

    #[test]
    fn a_commit_is_named_by_its_own_tree_not_by_the_checkout() {
        let repo = tempfile::tempdir().unwrap();
        let d = repo.path();
        let git = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(d)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        fs::create_dir_all(d.join("crates/aibd/src")).unwrap();
        fs::write(
            d.join("crates/aibd/src/lib.rs"),
            "pub fn page() -> u8 { 1 }\n",
        )
        .unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "one"]);
        let sha1 = git(&["rev-parse", "HEAD"]);
        let id1 = tree_id_of(d, &Source::Commit(sha1.clone()));
        assert!(
            id1.starts_with("git-tree:") && id1.len() == "git-tree:".len() + sha1.len(),
            "{id1}"
        );
        let wt1 = tree_id_of(d, &Source::Worktree);
        // an edit not committed: the commit is the same tree, the working tree is not
        fs::write(
            d.join("crates/aibd/src/lib.rs"),
            "pub fn page() -> u8 { 2 }\n",
        )
        .unwrap();
        assert_eq!(tree_id_of(d, &Source::Commit(sha1.clone())), id1);
        let wt2 = tree_id_of(d, &Source::Worktree);
        assert_ne!(wt1, wt2);
        assert_eq!(tree_id_of(d, &Source::InPlace), wt2);
        // committed: another tree
        git(&["commit", "-qam", "two"]);
        let sha2 = git(&["rev-parse", "HEAD"]);
        assert_ne!(tree_id_of(d, &Source::Commit(sha2)), id1);
        assert_eq!(tree_id_of(d, &Source::Commit(sha1)), id1);
        // not a commit here
        assert_eq!(tree_id_of(d, &Source::Commit("0".repeat(40))), "");
    }

    /// afb95 N2 (12-16): a link in a commit is read by its words; it stays inside when it is
    /// relative and never climbs above the root from its own folder. Both sides of each rule.
    #[test]
    fn a_link_target_is_inside_only_when_it_never_climbs_out() {
        let inside = |l: &str, t: &str| link_target_stays_inside(l.as_bytes(), t.as_bytes());
        assert!(inside("a/b/l", "../x"), "up_one_from_b");
        assert!(inside("a/b/l", "../../x"), "up_to_root");
        assert!(!inside("a/b/l", "../../../x"), "above_root");
        assert!(inside("l", "x/y"), "down_from_root");
        assert!(!inside("l", "../x"), "above_root_from_root");
        assert!(!inside("l", "x/../../y"), "down_then_out");
        assert!(inside("l", "./x/./y"), "dots");
        assert!(!inside("l", "/etc/passwd"), "absolute");
        assert!(!inside("l", r"C:\x"), "drive");
        assert!(!inside("a/l", r"..\..\x"), "backslash_out");
        assert!(inside("a/l", r"..\x"), "backslash_in");
        assert!(!inside("l", ""), "empty");
    }

    /// afb95 N2 (12-16): a commit holding a link that points out of the tree is not known (no
    /// reuse); one whose links stay inside is.
    #[cfg(unix)]
    #[test]
    fn a_commit_with_a_link_out_of_its_tree_is_not_known() {
        let repo = tempfile::tempdir().unwrap();
        let d = repo.path();
        let git = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(d)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        fs::create_dir_all(d.join("crates/a")).unwrap();
        fs::write(d.join("crates/a/f.txt"), "one\n").unwrap();
        std::os::unix::fs::symlink("f.txt", d.join("crates/a/in")).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "inside"]);
        let ok = git(&["rev-parse", "HEAD"]);
        assert!(
            tree_id_of(d, &Source::Commit(ok.clone())).starts_with("git-tree:"),
            "inside_link"
        );
        std::os::unix::fs::symlink("../../../outside.txt", d.join("crates/a/out")).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "outside"]);
        let bad = git(&["rev-parse", "HEAD"]);
        assert_eq!(tree_id_of(d, &Source::Commit(bad)), "", "outside_link");
        // the earlier commit is still known: it is its own tree that counts
        assert!(
            tree_id_of(d, &Source::Commit(ok)).starts_with("git-tree:"),
            "earlier_commit"
        );
    }

    /// afb95 N1 (12-16): a script all bit with some bites from the ledger says so on its verdict;
    /// one with none, or not all bit, says only its tag.
    #[test]
    fn a_verdict_says_when_bites_came_from_the_ledger() {
        assert_eq!(
            verdict_said(&FileVerdict::AllBit, 0),
            "ALL-BIT",
            "none_reused"
        );
        assert_eq!(
            verdict_said(&FileVerdict::AllBit, 2),
            "ALL-BIT(reused 2)",
            "two_reused"
        );
        assert_eq!(verdict_said(&FileVerdict::Red, 2), "RED", "red_stays_red");
        assert_eq!(
            verdict_said(&FileVerdict::BaselineRed, 1),
            "BASELINE-RED",
            "baseline_red"
        );
        let n = reused_note(3);
        assert!(
            n.starts_with("REUSED 3 ") && n.contains("not evidence") && n.contains("reused=0"),
            "{n}"
        );
    }
}
