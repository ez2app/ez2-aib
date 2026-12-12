//! AI Dev Flow 2.4.5 B (做法 r12b D): what a commit of a seat changed, read in the author's
//! repository for a seat that reviews it. Nothing here asks who may; `dev_flow_diff` does.
//!
//! - **Nothing hides** (afb95 r12a M1): a file's two contents are found by their own ids and
//!   compared as text whatever `.gitattributes` says of it, a submodule's move is listed whatever
//!   `.gitmodules` says, a commit is read as it is (`GIT_NO_REPLACE_OBJECTS`), and a character
//!   nobody sees is written out ([`seen`]).
//! - **No name is given to git**: files are found in the list by number, read by their ids.
//! - **Bounded**: every git here is run by [`Reads::ended`]: its output is counted as it comes and
//!   it is ended at the bound; [`AT_ONCE`] at a time, each for [`LONGEST`] at most, all it runs
//!   counted together. A file is given in [`PART`] bytes.
//! - The caller has read the repository's settings as files first (`repo_safe`).

use crate::dev_flow_tickets::unseen;
use crate::seat_worktree::{git_command, loads_as_settings, names_by};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

/// `git diff` that runs no program the repository names and hides nothing it would hide.
const DIFF_SAFE: &[&str] = &[
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--text",
    "--submodule=short",
    "--ignore-submodules=none",
];

/// The most read of a list of files, and of one file (or its diff), in bytes.
const LIST_BYTES: usize = 16 << 20;
const TEXT_BYTES: usize = 4 << 20;
/// Two contents are compared when neither is over this: git holds both whole.
const COMPARED: u64 = 64 << 20;
/// The most of a file in one answer, in bytes of JSON ([`said_in`]): with the rest of the answer it
/// is within what a seat is given at a time (`dev_flow_read::READ_MAX`, afb95 69d83763a L3).
pub(crate) const PART: usize = 26 << 10;
/// How many are read at a time on this computer.
const AT_ONCE: usize = 2;
/// How long one waits for its turn, and how long its reading takes, at most.
pub(crate) const LONGEST: Duration = Duration::from_secs(15);

const LINK: &str = "120000";
const RUNS: &str = "100755";
const SUBMODULE: &str = "160000";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoDiff {
    /// [`AT_ONCE`] others were being read all the while.
    Busy,
    /// Not read in [`LONGEST`].
    Slow,
    Git(String),
}

/// [`unseen`], and what else is drawn as nothing or a blank: the invisible operators, the old
/// format characters, the joiner, the hangul fillers and the interlinear ones (afb95 69d83763a N2).
fn hidden(c: char) -> bool {
    let more = matches!(
        c,
        '\u{34f}'
            | '\u{115f}'..='\u{1160}'
            | '\u{2061}'..='\u{2064}'
            | '\u{206a}'..='\u{206f}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{fff9}'..='\u{fffb}'
    );
    more || unseen(c)
}

impl From<String> for NoDiff {
    fn from(e: String) -> Self {
        NoDiff::Git(e)
    }
}

static READING: AtomicUsize = AtomicUsize::new(0);

/// One of the [`AT_ONCE`] places, given back when dropped.
struct Turn(&'static AtomicUsize);

impl Turn {
    fn take(of: &'static AtomicUsize) -> Option<Turn> {
        let more = |n: usize| (n < AT_ONCE).then_some(n + 1);
        let got = of.try_update(Ordering::AcqRel, Ordering::Acquire, more);
        got.is_ok().then(|| Turn(of))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A git being read: ended when dropped, whatever of it still runs.
struct Running {
    child: Child,
    #[cfg(windows)]
    job: aib_sys::job::Job,
}

impl Running {
    /// On Windows in a Job of its own: the `git` on the path there starts the real one.
    fn start(c: &mut Command) -> Result<Running, NoDiff> {
        let no = |e: String| NoDiff::Git(format!("git did not start: {e}"));
        #[cfg(windows)]
        {
            let job = aib_sys::job::Job::new().map_err(|e| no(e.to_string()))?;
            let child = job.spawn(c).map_err(|e| no(e.to_string()))?;
            Ok(Running { child, job })
        }
        #[cfg(not(windows))]
        {
            let child = c.spawn().map_err(|e| no(e.to_string()))?;
            Ok(Running { child })
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        #[cfg(windows)]
        let _ = self.job.terminate(1);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What git said; `cut`: there was more than was asked for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Out {
    bytes: Vec<u8>,
    cut: bool,
}

/// Reads of the repository `dir`, in their turn and time.
pub(crate) struct Reads<'a> {
    dir: &'a Path,
    hooks: &'a Path,
    time: crate::timers::Op,
    _turn: Turn,
}

impl<'a> Reads<'a> {
    pub(crate) fn begin(dir: &'a Path, hooks: &'a Path) -> Result<Reads<'a>, NoDiff> {
        let wait = crate::timers::DEV_FLOW_DIFF_WAIT.begin(None);
        let turn = loop {
            if let Some(t) = Turn::take(&READING) {
                break t;
            }
            if !wait.tick() {
                return Err(NoDiff::Busy);
            }
        };
        Ok(Reads {
            dir,
            hooks,
            time: crate::timers::DEV_FLOW_DIFF_WAIT.begin(None),
            _turn: turn,
        })
    }

    /// git's stdout, `most` bytes of it, of one that ended well.
    fn out(&self, args: &[&str], most: usize) -> Result<Out, NoDiff> {
        match self.ended(args, most)? {
            (got, 0) => Ok(got),
            (_, code) => Err(NoDiff::Git(format!("git said {code}"))),
        }
    }

    /// What git said, whole, and the code it ended with.
    fn said(&self, args: &[&str]) -> Result<(String, i32), NoDiff> {
        let (got, code) = self.ended(args, LIST_BYTES)?;
        if got.cut {
            return Err(NoDiff::Git("git said too much".to_owned()));
        }
        Ok((String::from_utf8_lossy(&got.bytes).into_owned(), code))
    }

    /// [`Reads::said`] of one that ended well, trimmed.
    fn line(&self, args: &[&str]) -> Result<String, NoDiff> {
        match self.said(args)? {
            (said, 0) => Ok(said.trim().to_owned()),
            (_, code) => Err(NoDiff::Git(format!("git said {code}"))),
        }
    }

    /// git's stdout, `most` bytes of it, and its code: one that says more is ended there.
    fn ended(&self, args: &[&str], most: usize) -> Result<(Out, i32), NoDiff> {
        let mut c = git_command(self.dir, self.hooks, args);
        c.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut run = Running::start(&mut c)?;
        let unread = || NoDiff::Git("git's output was not read".to_owned());
        let pipe = run.child.stdout.take().ok_or_else(unread)?;
        let one_more = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
        let (tx, rx) = mpsc::channel();
        let read = move || {
            let mut b = Vec::new();
            let ok = pipe.take(one_more).read_to_end(&mut b).is_ok();
            let _ = tx.send(ok.then_some(b));
        };
        let thread = std::thread::Builder::new().name("dev-flow-diff".into());
        thread.spawn(read).map_err(|e| e.to_string())?;
        let got = loop {
            match rx.try_recv() {
                Ok(b) => break b,
                Err(TryRecvError::Disconnected) => break None,
                Err(TryRecvError::Empty) if self.time.tick() => {}
                Err(TryRecvError::Empty) => return Err(NoDiff::Slow),
            }
        };
        let mut bytes = got.ok_or_else(unread)?;
        if bytes.len() > most {
            bytes.truncate(most);
            return Ok((Out { bytes, cut: true }, 0));
        }
        loop {
            match run.child.try_wait() {
                Ok(Some(s)) => {
                    let by_signal = || NoDiff::Git("git ended by a signal".to_owned());
                    let code = s.code().ok_or_else(by_signal)?;
                    return Ok((Out { bytes, cut: false }, code));
                }
                Ok(None) if self.time.tick() => {}
                Ok(None) => return Err(NoDiff::Slow),
                Err(e) => return Err(NoDiff::Git(e.to_string())),
            }
        }
    }

    /// The one commit `name` names now (a ref or a full id).
    pub(crate) fn commit(&self, name: &str) -> Result<String, NoDiff> {
        let of = format!("{name}^{{commit}}");
        self.line(&["rev-parse", "--verify", &of])
    }

    /// Whether the commit `sha` (a full id) is in the repository.
    pub(crate) fn has(&self, sha: &str) -> Result<bool, NoDiff> {
        match self.said(&["cat-file", "-e", sha])? {
            (_, 0) => Ok(true),
            (_, 1) => Ok(false),
            (_, code) => Err(NoDiff::Git(format!("cat-file said {code}"))),
        }
    }

    /// The files touched on the way to `head` since `since`, as 合回 counts them
    /// (`seat_worktree::names_between`).
    pub(crate) fn touched(&self, since: &str, head: &str) -> Result<Vec<String>, NoDiff> {
        names_by(&|args| self.line(args), head, &[since], None)
    }

    /// Every best commit both `a` and `b` stand on; none: they share no history.
    pub(crate) fn shared(&self, a: &str, b: &str) -> Result<Vec<String>, NoDiff> {
        match self.said(&["merge-base", "--all", a, b])? {
            (said, 0) => Ok(said.split_whitespace().map(str::to_owned).collect()),
            (_, 1) => Ok(Vec::new()),
            (_, c) => Err(NoDiff::Git(format!("merge-base said {c}"))),
        }
    }

    /// The parents of the commit `c`.
    pub(crate) fn parents(&self, c: &str) -> Result<Vec<String>, NoDiff> {
        let said = self.line(&["rev-list", "--parents", "--max-count=1", c])?;
        Ok(said.split_whitespace().skip(1).map(str::to_owned).collect())
    }

    /// The files that differ from `base` to `head`, [`File::first`] ones first.
    pub(crate) fn changed(&self, base: &str, head: &str) -> Result<Files, NoDiff> {
        let raw = ["--no-renames", "--raw", "-z", "--no-abbrev", base, head];
        let got = self.out(&[DIFF_SAFE, &raw].concat(), LIST_BYTES)?;
        Files::of(changed_rows(&got.bytes), got.cut)
    }

    /// Every file of `head`.
    pub(crate) fn whole_tree(&self, head: &str) -> Result<Files, NoDiff> {
        let args = ["ls-tree", "-r", "-z", "--full-tree", head];
        let got = self.out(&args, LIST_BYTES)?;
        Files::of(tree_rows(&got.bytes), got.cut)
    }

    /// The file as it is at the head: a link's text is where it leads, a submodule's its commit.
    pub(crate) fn whole(&self, f: &File) -> Result<Text, NoDiff> {
        match &f.new {
            Some(s) => self.content(s),
            None => Ok(Text::default()),
        }
    }

    fn content(&self, s: &Side) -> Result<Text, NoDiff> {
        if s.mode == SUBMODULE {
            let said = format!("Subproject commit {}\n", s.id);
            return Ok(Text::of(said.as_bytes(), false));
        }
        let got = self.out(&["cat-file", "blob", &s.id], TEXT_BYTES)?;
        Ok(Text::of(&got.bytes, got.cut))
    }

    /// How long the content `id` is, in bytes.
    fn size(&self, id: &str) -> Result<u64, NoDiff> {
        let said = self.line(&["cat-file", "-s", id])?;
        said.parse().map_err(|_| NoDiff::Git("no size".to_owned()))
    }

    /// What changed in the file: the lines of `git diff` of its two contents; one that is new or
    /// gone, or a submodule, has every line of its side.
    pub(crate) fn change(&self, f: &File) -> Result<Text, NoDiff> {
        match (&f.old, &f.new) {
            (Some(a), Some(b)) if a.id == b.id => Ok(Text::default()),
            (Some(a), Some(b)) if a.mode != SUBMODULE && b.mode != SUBMODULE => {
                if self.size(&a.id)?.max(self.size(&b.id)?) > COMPARED {
                    return Ok(Text::of(b"", true));
                }
                let got = self.out(&[DIFF_SAFE, &[a.id.as_str(), &b.id]].concat(), TEXT_BYTES)?;
                // before the first @@ are the two ids only, not the file's name
                let at = got.bytes.windows(3).position(|w| w == b"\n@@");
                let from = at.map_or(0, |n| n + 1);
                Ok(Text::of(&got.bytes[from..], got.cut))
            }
            (old, new) => {
                let mut all = Text::default();
                for (side, mark) in [(old, '-'), (new, '+')] {
                    if let Some(s) = side {
                        all.add(&self.content(s)?, mark);
                    }
                }
                Ok(all)
            }
        }
    }
}

/// One side of a file: its mode and the id of its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) mode: String,
    id: String,
}

impl Side {
    /// `mode` and `id` as git says them; all zeros: not there.
    fn of(mode: &str, id: &str) -> Option<Side> {
        (!id.bytes().all(|b| b == b'0')).then(|| Side {
            mode: mode.to_owned(),
            id: id.to_owned(),
        })
    }
}

/// A file of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    /// Its path, every character of it seen ([`seen`]).
    pub(crate) name: String,
    pub(crate) old: Option<Side>,
    pub(crate) new: Option<Side>,
    /// A file an AI loads as settings.
    pub(crate) settings: bool,
    /// One git hides changes by (`.gitattributes`, `.gitmodules`).
    pub(crate) hides: bool,
}

impl File {
    fn of(path: &[u8], old: Option<Side>, new: Option<Side>) -> File {
        let name = String::from_utf8_lossy(path);
        let last = name.rsplit('/').next().unwrap_or_default();
        let hides = [".gitattributes", ".gitmodules"];
        File {
            settings: loads_as_settings(&name),
            hides: hides.iter().any(|h| last.eq_ignore_ascii_case(h)),
            name: seen(path).0,
            old,
            new,
        }
    }

    /// Where it goes in the list: what can change what an AI does, or what git shows, first.
    fn first(&self) -> u8 {
        match (self.settings, self.hides) {
            (true, _) => 0,
            (_, true) => 1,
            _ => 2,
        }
    }

    pub(crate) fn status(&self) -> &'static str {
        match (&self.old, &self.new) {
            (None, _) => "added",
            (_, None) => "deleted",
            _ => "changed",
        }
    }

    /// What it is when not a plain file (one that runs is none), or how its mode changed.
    pub(crate) fn kind(&self) -> Option<String> {
        let mode = |s: &Option<Side>| s.as_ref().map(|s| s.mode.clone());
        let (old, new) = (mode(&self.old), mode(&self.new));
        match (&old, &new) {
            (Some(a), Some(b)) if a != b => Some(format!("{a} -> {b}")),
            _ => match new.or(old).as_deref() {
                Some(LINK) => Some("link".to_owned()),
                Some(SUBMODULE) => Some("submodule".to_owned()),
                Some(RUNS) => Some("executable".to_owned()),
                _ => None,
            },
        }
    }
}

/// A list of files; `cut`: it was longer than [`LIST_BYTES`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Files {
    pub(crate) all: Vec<File>,
    pub(crate) cut: bool,
}

impl Files {
    /// A cut list's last row, cut too, is left out; a row not read in a whole list is an error.
    fn of(rows: Option<Vec<File>>, cut: bool) -> Result<Files, NoDiff> {
        let unread = || NoDiff::Git("git's list was not read".to_owned());
        let mut all = rows.ok_or_else(unread)?;
        all.sort_by_key(File::first);
        Ok(Files { all, cut })
    }
}

/// The parts of `raw` each ended with a NUL; what is after the last one is of a cut row.
fn ended(raw: &[u8]) -> impl Iterator<Item = &[u8]> {
    let to = raw.iter().rposition(|b| *b == 0).map_or(0, |n| n + 1);
    raw[..to]
        .split_inclusive(|b| *b == 0)
        .map(|p| &p[..p.len() - 1])
}

/// `git diff --raw -z`: `:<old mode> <new mode> <old id> <new id> <letter>`, then the path.
fn changed_rows(raw: &[u8]) -> Option<Vec<File>> {
    let mut parts = ended(raw);
    let mut all = Vec::new();
    while let Some(head) = parts.next() {
        // a path with no row of its own after a cut
        let Some(path) = parts.next() else { break };
        let head = std::str::from_utf8(head).ok()?.strip_prefix(':')?;
        let w: Vec<&str> = head.split(' ').collect();
        let [a, b, old, new, _] = w[..] else {
            return None;
        };
        all.push(File::of(path, Side::of(a, old), Side::of(b, new)));
    }
    Some(all)
}

/// `git ls-tree -r -z`: `<mode> <type> <id>\t<path>`.
fn tree_rows(raw: &[u8]) -> Option<Vec<File>> {
    let one = |row: &[u8]| {
        let tab = row.iter().position(|b| *b == b'\t')?;
        let head = std::str::from_utf8(&row[..tab]).ok()?;
        let w: Vec<&str> = head.split(' ').collect();
        let [mode, _, id] = w[..] else { return None };
        let side = Side::of(mode, id);
        Some(File::of(&row[tab + 1..], side.clone(), side))
    };
    ended(raw).map(one).collect()
}

/// `bytes` as a text with nothing in it unseen: a character nobody sees is `⟨U+202E⟩`, a byte
/// that is no character `⟨0xFF⟩`; a new line, a tab and a `\r` stay (JSON says the last). How
/// many were written out so.
pub(crate) fn seen(bytes: &[u8]) -> (String, usize) {
    let mut s = String::with_capacity(bytes.len());
    let mut n = 0;
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if hidden(c) && c != '\r' {
                let _ = write!(s, "⟨U+{:04X}⟩", u32::from(c));
                n += 1;
            } else {
                s.push(c);
            }
        }
        for b in chunk.invalid() {
            let _ = write!(s, "⟨0x{b:02X}⟩");
            n += 1;
        }
    }
    (s, n)
}

/// A file's text, whole or its change, as it is given.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) text: String,
    /// It has a NUL or a byte that is no character.
    pub(crate) binary: bool,
    /// How many characters are written out ([`seen`]).
    pub(crate) written_out: usize,
    /// It was longer than [`TEXT_BYTES`].
    pub(crate) cut: bool,
}

impl Text {
    fn of(bytes: &[u8], cut: bool) -> Text {
        // a character the bound fell in is not a byte that is none
        let bytes = match std::str::from_utf8(bytes) {
            Err(e) if cut && e.error_len().is_none() => &bytes[..e.valid_up_to()],
            _ => bytes,
        };
        let (text, written_out) = seen(bytes);
        Text {
            text,
            binary: bytes.contains(&0) || std::str::from_utf8(bytes).is_err(),
            written_out,
            cut,
        }
    }

    /// `t`'s lines, each begun with `mark`.
    fn add(&mut self, t: &Text, mark: char) {
        for line in t.text.split_inclusive('\n') {
            self.text.push(mark);
            self.text.push_str(line);
        }
        if !t.text.is_empty() && !t.text.ends_with('\n') {
            self.text.push_str("\n\\ No newline at end of file\n");
        }
        self.binary |= t.binary;
        self.written_out += t.written_out;
        self.cut |= t.cut;
    }
}

/// One part of a text: which of how many, and whether it ends in the middle of a line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Part<'a> {
    pub(crate) text: &'a str,
    pub(crate) of: usize,
    pub(crate) mid_line: bool,
}

/// How many bytes `c` is in JSON (what is written out of [`seen`] has no other one to escape).
fn said_in(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' => 2,
        c => c.len_utf8(),
    }
}

/// The `n`th (from 1) part of `text`, each of `most` bytes of JSON at most and ended at a line's
/// end where there is one; none: there is no such part. An empty text has one.
pub(crate) fn part(text: &str, n: usize, most: usize) -> Option<Part<'_>> {
    let (mut from, mut of, mut got) = (0usize, 0usize, None);
    loop {
        let (mut to, mut line, mut used) = (text.len(), None, 0usize);
        for (i, c) in text[from..].char_indices() {
            used += said_in(c);
            if used > most && i > 0 {
                to = from + i;
                break;
            }
            if c == '\n' {
                line = Some(from + i + 1);
            }
        }
        let mut mid_line = false;
        if to < text.len() {
            match line {
                Some(end) => to = end,
                None => mid_line = true,
            }
        }
        of += 1;
        if of == n {
            got = Some((&text[from..to], mid_line));
        }
        if to >= text.len() {
            break;
        }
        from = to;
    }
    got.map(|(text, mid_line)| Part { text, of, mid_line })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Here {
        _d: tempfile::TempDir,
        dir: PathBuf,
        hooks: PathBuf,
    }

    impl Here {
        fn new() -> Here {
            let d = tempfile::tempdir().expect("tempdir");
            let (dir, hooks) = (d.path().join("author"), d.path().join("hooks"));
            for p in [&dir, &hooks] {
                std::fs::create_dir_all(p).expect("folder");
            }
            let h = Here { _d: d, dir, hooks };
            h.g(&["init", "-q"]);
            h
        }

        fn g(&self, args: &[&str]) -> String {
            let o = Command::new("git")
                .arg("-C")
                .arg(&self.dir)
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

        fn put(&self, files: &[(&str, &[u8])]) -> String {
            for (name, bytes) in files {
                let f = self.dir.join(name);
                std::fs::create_dir_all(f.parent().expect("parent")).expect("folder");
                std::fs::write(f, bytes).expect("write");
            }
            self.g(&["add", "-A", "-f"]);
            self.g(&["commit", "-q", "--allow-empty", "-m", "c"]);
            self.g(&["rev-parse", "HEAD"])
        }

        fn reads(&self) -> Reads<'_> {
            Reads::begin(&self.dir, &self.hooks).expect("reason: no_turn")
        }

        /// What the one file `name` changed between the two.
        fn change(&self, a: &str, b: &str, name: &str) -> Text {
            let r = self.reads();
            let files = r.changed(a, b).expect("list").all;
            let f = files.iter().find(|f| f.name == name);
            r.change(f.expect("reason: file_not_listed")).expect("read")
        }
    }

    // SDF1 (afb95 r12a M1) .gitattributes does not turn a file's change into 「Binary files differ」,
    // nor does a NUL in it: the word changed is read
    #[test]
    fn what_changed_is_read_whatever_the_repository_says_of_it() {
        let h = Here::new();
        let a = h.put(&[
            (".gitattributes", b"*.rs -diff\n* -diff\n"),
            ("a.rs", b"fn pear() {}\nsame\n"),
            ("b.rs", b"pear // \0\n"),
        ]);
        let b = h.put(&[("a.rs", b"fn plum() {}\nsame\n"), ("b.rs", b"plum // \0\n")]);
        let got = h.change(&a, &b, "a.rs");
        assert!(
            got.text.contains("-fn pear() {}\n+fn plum() {}\n same\n"),
            "reason: hidden {got:?}"
        );
        assert!(got.text.starts_with("@@"), "reason: ids_shown {got:?}");
        assert!(!got.binary && got.written_out == 0);
        let got = h.change(&a, &b, "b.rs");
        let nul = "+plum // ⟨U+0000⟩";
        assert!(got.text.contains(nul), "reason: hidden {got:?}");
        assert_eq!((got.binary, got.written_out), (true, 2));
    }

    // SDF2 (afb95 r12a M1) a submodule moved is listed, and its two commits said, when
    // .gitmodules says to ignore it
    #[test]
    fn a_submodule_moved_is_listed_whatever_gitmodules_says() {
        let h = Here::new();
        let says: &[u8] = b"[submodule \"m\"]\n\tpath = m\n\turl = ./m\n\tignore = all\n";
        let to = |id: &str| {
            let at = format!("160000,{id},m");
            h.g(&["update-index", "--add", "--cacheinfo", &at]);
            h.g(&["commit", "-qm", "m"]);
            h.g(&["rev-parse", "HEAD"])
        };
        let first = h.put(&[(".gitmodules", says)]);
        let a = to(&first);
        let b = to(&a);
        let got = h.change(&a, &b, "m");
        let want = format!("-Subproject commit {first}\n+Subproject commit {a}\n");
        assert_eq!(got.text, want, "reason: submodule_not_said");
    }

    // SDF3 a commit is read as it is, not as a refs/replace/ of the repository says
    #[test]
    fn a_replaced_commit_is_read_as_it_is() {
        let h = Here::new();
        let a = h.put(&[("a.txt", b"one\n")]);
        let b = h.put(&[("a.txt", b"two\n")]);
        h.g(&["replace", &b, &a]);
        let got = h.change(&a, &b, "a.txt").text;
        assert!(got.contains("+two"), "reason: replaced");
    }

    // SDF4 what an AI loads, and what git hides changes by, come first; a new file and one gone
    // have all their lines; a name is read whole, each character of it
    #[test]
    fn the_list_has_what_matters_first_and_every_file() {
        let h = Here::new();
        let a = h.put(&[("a.txt", b"gone\n")]);
        std::fs::remove_file(h.dir.join("a.txt")).expect("remove");
        let new: &[(&str, &[u8])] = &[
            (".gitattributes", b"x -diff\n"),
            ("b\u{202e}.txt", b"new"),
            ("z/CLAUDE.md", b"do\n"),
        ];
        let b = h.put(new);
        let r = h.reads();
        let got = r.changed(&a, &b).expect("list");
        let names: Vec<&str> = got.all.iter().map(|f| f.name.as_str()).collect();
        let want = ["z/CLAUDE.md", ".gitattributes", "a.txt", "b⟨U+202E⟩.txt"];
        assert_eq!(names, want, "reason: order_or_name");
        let said: Vec<&str> = got.all.iter().map(File::status).collect();
        assert_eq!(said, ["added", "added", "deleted", "added"]);
        assert!(got.all[0].settings && got.all[1].hides && !got.cut);
        assert_eq!(r.change(&got.all[2]).expect("read").text, "-gone\n");
        let new = r.change(&got.all[3]).expect("read").text;
        assert_eq!(new, "+new\n\\ No newline at end of file\n");
        // the whole tree of the head, one not changed too
        let tree = r.whole_tree(&b).expect("tree").all;
        assert_eq!(tree.len(), 3, "reason: tree_not_whole");
        assert_eq!(r.whole(&tree[0]).expect("read").text, "do\n");
    }

    // SDF5 what is over the bound is cut and said to be, git not waited for; a list cut in the
    // middle of a row leaves that row out
    #[test]
    fn more_than_the_bound_is_cut_and_said() {
        let h = Here::new();
        let a = h.put(&[("a.txt", "梨\n".repeat(1000).as_bytes()), ("b.txt", b"x")]);
        let r = h.reads();
        let of = format!("{a}:a.txt");
        let got = r.out(&["cat-file", "blob", &of], 10).expect("read");
        assert!(got.cut && got.bytes.len() == 10, "reason: not_cut");
        let t = Text::of(&got.bytes, true);
        assert_eq!((t.text.as_str(), t.binary), ("梨\n梨\n", false));
        let args = ["ls-tree", "-r", "-z", "--full-tree", a.as_str()];
        let all = r.out(&args, LIST_BYTES).expect("read");
        assert!(!all.cut, "reason: cut_for_nothing");
        let rows = |to: usize| tree_rows(&all.bytes[..to]).map(|r| r.len());
        let whole = all.bytes.len();
        assert_eq!([rows(whole), rows(whole - 1)], [Some(2), Some(1)]);
    }

    // SDF6 the parts of a text put together are the text; each ends at a line's end but where
    // one line is longer than a part
    #[test]
    fn the_parts_of_a_text_are_the_text() {
        let long = format!("a\n{}\nb\nc", "梨".repeat(40));
        let mut all = String::new();
        let mut mid = Vec::new();
        let of = part(&long, 1, 32).expect("a part").of;
        for n in 1..=of {
            let p = part(&long, n, 32).expect("a part");
            assert!(p.text.len() <= 32 && p.of == of, "reason: part_too_long");
            assert_eq!(p.mid_line, n < of && !p.text.ends_with('\n'));
            mid.push(p.mid_line);
            all.push_str(p.text);
        }
        assert_eq!(all, long, "reason: lost");
        assert!(mid.contains(&true) && !mid[0], "reason: line {mid:?}");
        assert_eq!(part(&long, of + 1, 32), None);
        assert_eq!(part("", 1, 32).map(|p| p.of), Some(1));
        assert_eq!(part("", 2, 32), None);
    }

    // SDF8 (afb95 69d83763a L2, 18992 L1) the time is of every git it runs, not of the lists alone
    #[test]
    fn every_git_is_held_to_the_time() {
        let h = Here::new();
        let a = h.put(&[("a.txt", b"one\n")]);
        let b = h.put(&[("a.txt", b"two\n")]);
        let mut r = h.reads();
        assert_eq!(r.touched(&a, &b), Ok(Vec::new()), "precondition: in_time");
        assert_eq!((r.has(&a), r.has(&"1".repeat(40))), (Ok(true), Ok(false)));
        let over = std::time::Instant::now();
        r.time = crate::timers::DEV_FLOW_DIFF_WAIT.begin(Some(over));
        let all = [
            r.commit("HEAD").map(drop),
            r.has(&a).map(drop),
            r.shared(&a, &b).map(drop),
            r.parents(&b).map(drop),
            r.touched(&a, &b).map(drop),
            r.size(&a).map(drop),
            r.changed(&a, &b).map(drop),
        ];
        for (n, got) in all.iter().enumerate() {
            assert_eq!(*got, Err(NoDiff::Slow), "reason: no_time_for {n}");
        }
    }

    // SDF9 (afb95 69d83763a N2 N3) what is drawn as nothing is written out; a file that runs is
    // said to
    #[test]
    fn what_is_drawn_as_nothing_and_what_runs_is_said() {
        for c in [
            '\u{2062}', '\u{206a}', '\u{34f}', '\u{1160}', '\u{3164}', '\u{fffa}',
        ] {
            let got = seen(c.to_string().as_bytes());
            let want = format!("⟨U+{:04X}⟩", u32::from(c));
            assert_eq!(got, (want, 1), "reason: unseen_given");
        }
        // a link is the words of where it leads, never what is there
        let h = Here::new();
        h.put(&[("a.txt", b"one\n"), ("to", b"a.txt")]);
        let id = h.g(&["rev-parse", "HEAD:to"]);
        let at = format!("{LINK},{id},l");
        h.g(&["update-index", "--add", "--cacheinfo", &at]);
        h.g(&["commit", "-qm", "l"]);
        let r = h.reads();
        let tree = r.whole_tree("HEAD").expect("tree").all;
        let link = tree.iter().find(|f| f.name == "l").expect("a link");
        assert_eq!(link.kind().as_deref(), Some("link"));
        let got = r.whole(link).expect("read").text;
        assert_eq!(got, "a.txt", "reason: link_followed");
        let side = Side::of(RUNS, "1");
        let f = File::of(b"a.sh", None, side);
        assert_eq!(f.kind().as_deref(), Some("executable"));
    }

    // SDF7 two at a time; the place is given back
    #[test]
    fn two_are_read_at_a_time() {
        static HERE: AtomicUsize = AtomicUsize::new(0);
        let (a, b) = (Turn::take(&HERE), Turn::take(&HERE));
        assert!(a.is_some() && b.is_some(), "reason: one_at_a_time");
        assert!(Turn::take(&HERE).is_none(), "reason: no_bound");
        drop(a);
        assert!(Turn::take(&HERE).is_some(), "reason: not_given_back");
    }
}
