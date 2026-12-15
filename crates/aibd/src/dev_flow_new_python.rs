//! FLOW 2.1.5 §2 (R1; afb95 r2): the Python a hand-in would bring. AIB reads it itself in the
//! author's repository at the head kept of the done, never the AI's word and never the seat's
//! folder.
//!
//! - **Which files**: what any commit of the done touched that the author's HEAD does not hold,
//!   made before the claim or after, all against the one HEAD read first (L2, L3).
//! - **What of them**: only as they stand at the done. One that is gone, or is the same as the
//!   author's, is let through; so a Python file taken away, or added and taken away again, is.
//! - **Not told is not passed** (R25): a name that is not UTF-8, too many files, too much to
//!   read, a `#!` line with no end: [`CannotCheck`].
//!
//! The time is looked at between one content and the next; the steps of git before them (the log,
//! the two trees) have none of their own, as every other git AIB runs.
//!
//! It catches what was missed, not a writer set on hiding it: a Python archive, a notebook or
//! Python inside a shell file is not seen.

use crate::seat_worktree::{full_sha, git_bytes, git_command, names_by, repo_safe, CannotCheck};
use aib_core::python::{first_line, is_python, link_refused, FirstLine};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// How much of a file is kept to read its first line, and the longest link read.
const LINE_MAX: u64 = 4096;

/// How much one look reads at most; over any of it the work is to be split.
#[derive(Debug, Clone, Copy)]
struct Limits {
    files: usize,
    bytes: u64,
    time: Duration,
}

const LIMITS: Limits = Limits {
    files: 5_000,
    bytes: 1 << 30,
    time: Duration::from_secs(60),
};

/// A file the hand-in may not bring, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub path: String,
    /// `python` (its name), `python_line` (its first line), `symlink`, `submodule` (what is in it
    /// cannot be read here).
    pub why: &'static str,
}

/// What `done` (a full head kept, in the author's repository at `base_dir`) brings: the files the
/// author's HEAD does not hold as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brought {
    /// Every file touched, gone or the same since or not.
    pub names: Vec<String>,
    pub refused: Vec<Refused>,
}

pub fn brought(base_dir: &Path, hooks: &Path, done: &str) -> Result<Brought, CannotCheck> {
    brought_in(base_dir, hooks, done, LIMITS)
}

fn failed(e: impl std::fmt::Display) -> CannotCheck {
    CannotCheck::Git(format!("git: {e}"))
}

fn brought_in(dir: &Path, hooks: &Path, done: &str, lim: Limits) -> Result<Brought, CannotCheck> {
    if !full_sha(done) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(dir).map_err(CannotCheck::RepoUnsafe)?;
    let run = |args: &[&str]| -> Result<String, CannotCheck> {
        let out = git_bytes(dir, hooks, args).map_err(CannotCheck::Git)?;
        String::from_utf8(out).map_err(|_| CannotCheck::BadName)
    };
    let head = run(&["rev-parse", "--verify", "HEAD^{commit}"])?;
    let head = head.trim();
    let names = names_by(&run, done, &[head], Some(head))?;
    if names.len() > lim.files {
        return Err(CannotCheck::TooBig);
    }
    let want: HashSet<&[u8]> = names.iter().map(|n| n.as_bytes()).collect();
    let tree = |commit: &str| -> Result<Tree, CannotCheck> {
        let args = ["ls-tree", "-r", "-z", "--full-tree", commit];
        let out = git_bytes(dir, hooks, &args).map_err(CannotCheck::Git)?;
        tree_of(&out, &want).ok_or_else(|| failed("a tree not read"))
    };
    let (now, had) = (tree(done)?, tree(head)?);
    let mut refused = Vec::new();
    let mut read: Vec<(&String, &Entry)> = Vec::new();
    for name in &names {
        let Some(e) = now.get(name.as_bytes()) else {
            continue;
        };
        if had.get(name.as_bytes()) == Some(e) {
            continue;
        }
        let why = match e.mode.as_str() {
            "160000" => "submodule",
            "120000" => {
                read.push((name, e));
                continue;
            }
            m if !m.starts_with("100") => return Err(failed("a file of no kind git has")),
            _ if is_python(name) => "python",
            _ => {
                read.push((name, e));
                continue;
            }
        };
        refused.push(Refused {
            path: name.clone(),
            why,
        });
    }
    let ids: Vec<&str> = read.iter().map(|(_, e)| e.id.as_str()).collect();
    let starts = starts_of(dir, hooks, &ids, lim)?;
    for ((name, e), start) in read.into_iter().zip(starts) {
        let whole = start.size <= LINE_MAX;
        let why = if e.mode == "120000" {
            if !whole {
                return Err(CannotCheck::LongLine);
            }
            let to = String::from_utf8(start.bytes).map_err(|_| CannotCheck::BadName)?;
            link_refused(name, &to).then_some("symlink")
        } else {
            match first_line(&start.bytes, whole) {
                FirstLine::CutShort => return Err(CannotCheck::LongLine),
                FirstLine::Python => Some("python_line"),
                FirstLine::Other => None,
            }
        };
        refused.extend(why.map(|why| Refused {
            path: name.clone(),
            why,
        }));
    }
    refused.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Brought { names, refused })
}

/// One file of a tree: its mode and the id of its content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    mode: String,
    id: String,
}

type Tree = HashMap<Vec<u8>, Entry>;

/// The files `want` of `ls-tree -r -z`'s answer, by their names as bytes; none: not read.
fn tree_of(out: &[u8], want: &HashSet<&[u8]>) -> Option<Tree> {
    let mut all = Tree::new();
    for one in out.split(|b| *b == 0).filter(|l| !l.is_empty()) {
        let tab = one.iter().position(|b| *b == b'\t')?;
        let (meta, name) = (std::str::from_utf8(&one[..tab]).ok()?, &one[tab + 1..]);
        let mut words = meta.split(' ');
        let (mode, _, id) = (words.next()?, words.next()?, words.next()?);
        if want.contains(name) {
            let (mode, id) = (mode.to_owned(), id.to_owned());
            all.insert(name.to_vec(), Entry { mode, id });
        }
    }
    Some(all)
}

/// The first [`LINE_MAX`] bytes of a content, and how long it is.
struct Start {
    bytes: Vec<u8>,
    size: u64,
}

/// The start of each content `ids`, in their order, by one `cat-file --batch` fed the ids the tree
/// gave (a name with a line end in it would be two). Its answer is read while it is fed: neither
/// side waits for the other (afb95 r2 L1).
fn starts_of(
    dir: &Path,
    hooks: &Path,
    ids: &[&str],
    lim: Limits,
) -> Result<Vec<Start>, CannotCheck> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut c = git_command(dir, hooks, &["cat-file", "--batch"]);
    c.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = c.stderr(Stdio::null()).spawn().map_err(failed)?;
    let pipes = (child.stdin.take(), child.stdout.take());
    let got = if let (Some(mut to), Some(from)) = pipes {
        let list = ids.join("\n") + "\n";
        let fed = std::thread::spawn(move || to.write_all(list.as_bytes()));
        let got = read_starts(BufReader::new(from), ids, lim);
        if got.is_err() {
            let _ = child.kill();
        }
        let _ = fed.join();
        got
    } else {
        Err(failed("no pipe"))
    };
    let _ = child.wait();
    got
}

fn read_starts(
    mut from: impl BufRead,
    ids: &[&str],
    lim: Limits,
) -> Result<Vec<Start>, CannotCheck> {
    let began = Instant::now();
    let mut all = Vec::with_capacity(ids.len());
    let mut total: u64 = 0;
    for id in ids {
        let mut line = String::new();
        from.read_line(&mut line).map_err(failed)?;
        let said: Vec<&str> = line.trim_end_matches('\n').split(' ').collect();
        let size = match said.as_slice() {
            [of, "blob", size] if of == id => size.parse::<u64>().map_err(failed)?,
            _ => return Err(failed("a content not there")),
        };
        total = total.saturating_add(size);
        if total > lim.bytes || began.elapsed() > lim.time {
            return Err(CannotCheck::TooBig);
        }
        let mut bytes = Vec::new();
        let mut start = from.by_ref().take(size.min(LINE_MAX));
        start.read_to_end(&mut bytes).map_err(failed)?;
        // the rest of it and the line end after it
        let rest = size - size.min(LINE_MAX) + 1;
        let past = std::io::copy(&mut from.by_ref().take(rest), &mut std::io::sink());
        if past.map_err(failed)? != rest {
            return Err(failed("a content cut short"));
        }
        all.push(Start { bytes, size });
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::path::PathBuf;

    const FILE: &str = "100644";
    const LINK: &str = "120000";

    /// The author's repository: commits made with no folder checked out, so a link, a submodule
    /// or an odd name is the same on every platform.
    struct Repo {
        dir: tempfile::TempDir,
        hooks: PathBuf,
    }

    impl Repo {
        /// With README at HEAD.
        fn new() -> (Repo, String) {
            let dir = tempfile::tempdir().unwrap();
            let hooks = dir.path().join("state/hooks");
            let r = Repo { dir, hooks };
            std::fs::create_dir_all(r.at()).unwrap();
            r.git(&["init", "-q"], b"");
            let first = r.commit(None, &[(b"README", FILE, b"r")]);
            r.author_at(&first);
            (r, first)
        }

        fn at(&self) -> PathBuf {
            self.dir.path().join("repo")
        }

        fn git(&self, args: &[&str], stdin: &[u8]) -> String {
            let mut c = std::process::Command::new("git");
            c.arg("-C").arg(self.at()).args(args);
            c.env("GIT_INDEX_FILE", self.dir.path().join("index"));
            for who in ["AUTHOR", "COMMITTER"] {
                c.env(format!("GIT_{who}_NAME"), "t");
                c.env(format!("GIT_{who}_EMAIL"), "t@example.invalid");
            }
            c.stdin(Stdio::piped()).stdout(Stdio::piped());
            let mut child = c.spawn().unwrap();
            child.stdin.take().unwrap().write_all(stdin).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        }

        fn author_at(&self, commit: &str) {
            self.git(&["update-ref", "HEAD", commit], b"");
        }

        /// A commit on `on` with the files `put` (name, mode, content; mode "0": taken away; a
        /// submodule's content is the commit it stands at).
        fn commit(&self, on: Option<&str>, put: &[(&[u8], &str, &[u8])]) -> String {
            match on {
                Some(p) => self.git(&["read-tree", p], b""),
                None => self.git(&["read-tree", "--empty"], b""),
            };
            for (name, mode, content) in put {
                let id = match *mode {
                    "0" => "0".repeat(40),
                    "160000" => String::from_utf8(content.to_vec()).unwrap(),
                    _ => self.git(&["hash-object", "-w", "--stdin"], content),
                };
                let mut line = format!("{mode} {id}\t").into_bytes();
                line.extend_from_slice(name);
                line.push(0);
                self.git(&["update-index", "-z", "--index-info"], &line);
            }
            let tree = self.git(&["write-tree"], b"");
            let mut args = vec!["commit-tree", &tree, "-m", "c"];
            args.extend(on.iter().flat_map(|p| ["-p", *p]));
            self.git(&args, b"")
        }

        fn refused(&self, done: &str) -> Vec<(String, &'static str)> {
            let got = brought(&self.at(), &self.hooks, done).unwrap();
            got.refused.into_iter().map(|r| (r.path, r.why)).collect()
        }

        fn let_through(&self, done: &str, or: &str) {
            let got = self.refused(done);
            assert!(got.is_empty(), "reason: {or} {got:?}");
        }
    }

    fn one(path: &str, why: &'static str) -> Vec<(String, &'static str)> {
        vec![(path.to_owned(), why)]
    }

    #[test]
    fn a_python_file_added_changed_or_renamed_is_refused() {
        let (r, first) = Repo::new();
        let put: [(&[u8], &str, &[u8]); 2] = [(b"old.PY", FILE, b"1"), (b"a.rs", FILE, b"1")];
        let had = r.commit(Some(&first), &put);
        r.author_at(&had);
        let added = r.commit(Some(&had), &[(b"x/new.pyw", FILE, b"1")]);
        assert_eq!(r.refused(&added), one("x/new.pyw", "python"));
        let changed = r.commit(Some(&had), &[(b"old.PY", FILE, b"2")]);
        assert_eq!(r.refused(&changed), one("old.PY", "python"));
        let renamed = r.commit(Some(&had), &[(b"a.rs", "0", b""), (b"a.pyi", FILE, b"1")]);
        assert_eq!(r.refused(&renamed), one("a.pyi", "python"));
        // the other side (R18): the author's own Python is there, and the work is not it
        let rust = r.commit(Some(&had), &[(b"b.rs", FILE, b"fn main() {}")]);
        r.let_through(&rust, "good_work_refused");
        let got = brought(&r.at(), &r.hooks, &rust).unwrap();
        assert_eq!(got.names, ["b.rs"], "reason: names_wrong");
    }

    #[test]
    fn python_taken_away_is_let_through() {
        let (r, first) = Repo::new();
        let had = r.commit(Some(&first), &[(b"old.py", FILE, b"1")]);
        r.author_at(&had);
        let gone = r.commit(Some(&had), &[(b"old.py", "0", b"")]);
        r.let_through(&gone, "delete_refused");
        let added = r.commit(Some(&had), &[(b"t.py", FILE, b"1")]);
        let back = r.commit(Some(&added), &[(b"t.py", "0", b"")]);
        r.let_through(&back, "added_and_gone_refused");
        // changed and put back as the author has it
        let changed = r.commit(Some(&had), &[(b"old.py", FILE, b"2")]);
        let same = r.commit(Some(&changed), &[(b"old.py", FILE, b"1")]);
        r.let_through(&same, "same_as_the_authors_refused");
    }

    /// What is refused is all 合回 would bring: a commit made before the claim is one of them,
    /// and what the author's folder has since is not.
    #[test]
    fn what_was_there_before_the_claim_is_looked_at_too() {
        let (r, first) = Repo::new();
        let before = r.commit(Some(&first), &[(b"early.py", FILE, b"1")]);
        let done = r.commit(Some(&before), &[(b"b.rs", FILE, b"1")]);
        let early = one("early.py", "python");
        assert_eq!(r.refused(&done), early, "reason: early_missed");
        r.author_at(&before);
        r.let_through(&done, "the_authors_refused");
    }

    #[test]
    fn a_submodule_and_a_link_to_python_are_refused() {
        let (r, first) = Repo::new();
        let sub = r.commit(Some(&first), &[(b"lib", "160000", first.as_bytes())]);
        assert_eq!(r.refused(&sub), one("lib", "submodule"));
        r.author_at(&sub);
        let rust = r.commit(Some(&sub), &[(b"b.rs", FILE, b"1")]);
        r.let_through(&rust, "untouched_submodule_refused");
        let moved = r.commit(Some(&sub), &[(b"lib", "160000", sub.as_bytes())]);
        let lib = one("lib", "submodule");
        assert_eq!(r.refused(&moved), lib, "reason: moved_missed");
        let to_py = r.commit(Some(&sub), &[(b"run", LINK, b"tools/x.py")]);
        assert_eq!(r.refused(&to_py), one("run", "symlink"));
        let to_rs = r.commit(Some(&sub), &[(b"a/run", LINK, b"../b.rs")]);
        r.let_through(&to_rs, "good_link_refused");
    }

    /// A name with a line end or a space at its end is itself, and so is its content.
    #[test]
    fn a_first_line_that_runs_python_is_refused() {
        let (r, first) = Repo::new();
        let long = [b"#!/usr/bin/env python3\n".as_slice(), &[b'x'; 9000]].concat();
        let put: [(&[u8], &str, &[u8]); 4] = [
            (b"a", FILE, b"#!/bin/sh\n"),
            (b"empty", FILE, b""),
            (b"run", "100755", &long),
            (b"z.txt", FILE, b"#!/usr/bin/env -S uv run\n"),
        ];
        let done = r.commit(Some(&first), &put);
        let want = [one("run", "python_line"), one("z.txt", "python_line")].concat();
        assert_eq!(r.refused(&done), want, "reason: python_line_missed");
        #[cfg(not(windows))]
        {
            let put: [(&[u8], &str, &[u8]); 2] = [
                (b"a\nb ", FILE, b"#!/usr/bin/python\n"),
                (b"x.py ", FILE, b"not by its name"),
            ];
            let done = r.commit(Some(&first), &put);
            let want = one("a\nb ", "python_line");
            assert_eq!(r.refused(&done), want, "reason: odd_name_missed");
        }
    }

    /// R25: what cannot be told is 沒辦法核, never let through.
    #[test]
    fn what_cannot_be_read_is_not_passed() {
        let (r, first) = Repo::new();
        let put: [(&[u8], &str, &[u8]); 2] = [(b"a.rs", FILE, b"1234"), (b"b.rs", FILE, b"5678")];
        let two = r.commit(Some(&first), &put);
        let of = |done: &str, lim: Limits| brought_in(&r.at(), &r.hooks, done, lim);
        assert!(of(&two, LIMITS).is_ok(), "reason: good_work_not_read");
        let big = Err(CannotCheck::TooBig);
        let few = Limits { files: 1, ..LIMITS };
        assert_eq!(of(&two, few), big, "reason: too_many_passed");
        let small = Limits { bytes: 7, ..LIMITS };
        assert_eq!(of(&two, small), big, "reason: too_much_passed");
        let late = Limits {
            time: Duration::ZERO,
            ..LIMITS
        };
        assert_eq!(of(&two, late), big, "reason: too_long_passed");
        let endless = [b"#!/bin/sh".as_slice(), &[b' '; 5000]].concat();
        let cut = r.commit(Some(&first), &[(b"run", FILE, &endless)]);
        let long = Err(CannotCheck::LongLine);
        assert_eq!(of(&cut, LIMITS), long, "reason: cut_line_passed");
        let far = r.commit(Some(&first), &[(b"to", LINK, &[b'x'; 5000])]);
        assert_eq!(of(&far, LIMITS), long, "reason: cut_link_passed");
        assert_eq!(of("HEAD", LIMITS), Err(CannotCheck::BadName));
        let absent = of(&"a".repeat(40), LIMITS);
        assert!(absent.is_err(), "reason: absent_head_passed");
        #[cfg(not(windows))]
        {
            let odd = r.commit(Some(&first), &[(b"\xff.rs", FILE, b"1")]);
            let not_told = Err(CannotCheck::BadName);
            assert_eq!(of(&odd, LIMITS), not_told, "reason: odd_name_passed");
        }
    }

    /// afb95 r2 L1: more ids than a pipe holds, with contents larger than it: no wait for ever.
    #[test]
    fn many_files_are_read_while_they_are_asked_for() {
        let (r, first) = Repo::new();
        let one_id = r.git(&["hash-object", "-w", "--stdin"], &[b'x'; 5000]);
        let ids = vec![one_id.as_str(); 4000];
        let got = starts_of(&r.at(), &r.hooks, &ids, LIMITS).unwrap();
        assert_eq!(got.len(), 4000, "reason: some_not_read");
        let whole = |s: &Start| s.size == 5000 && s.bytes.len() as u64 == LINE_MAX;
        assert!(got.iter().all(whole), "reason: start_wrong");
        assert!(starts_of(&r.at(), &r.hooks, &[&first], LIMITS).is_err());
    }
}
