//! `aib-xtask knife-control`: a knife file's control (R18): a change that changes nothing (a word
//! after a comment, or lines a test must not mind) leaves every named test green. It took the
//! place of the inline Python each knife file carried (R1).
//!
//! ```text
//! aib-xtask knife-control --name DRS0 [--root DIR] [--timeout SECONDS]
//!     (--mark FILE TEXT)... | (--insert-before FILE LINE --text TEXT)...
//!     [--sum N]
//!     (--run PREFIX=N [--tail WORD])... | (--run PREFIX)... with --sum | (--named TEST)...
//!     -- COMMAND... [--then <the next command's --run / --named> -- COMMAND...]...
//! ```
//!
//! - `--mark`: TEXT is in FILE exactly once, in a comment line; ` (control)` goes in after it.
//! - `--insert-before`: LINE is in FILE exactly once; TEXT goes in before it. Not with `--mark`.
//! - `--run PREFIX=N`: at least N lines of the command's output start with PREFIX and end in `ok`,
//!   and it exits 0. `--sum N`: the lines of every command's prefixes together, each exiting 0.
//!   `--named TEST`: `test TEST ... ok` is there for each TEST.
//!
//! The files are changed once, every command runs, then they are put back and read back. What was
//! changed is noted first ([`Journal`]): a run that was killed is put back by the next one. Asked to
//! stop ([`aib_knife::stop`]), it ends the command's whole tree, puts the files back and says no
//! verdict (afb95, 18992 12-12). Run by `aib-knife`, both have 5 s from one stop: a command that does
//! not listen to `SIGTERM` can run that out, and `aib-knife` ends this program first. The files are
//! then put back by `aib-knife` from the note, but what did not listen may be left running;
//! `cargo test` listens (18992 79358520d N2).
//!
//! Exit: 0 every line GREEN; 1 one is RED; 2 no verdict (a bad call, a mark not there once, a
//! command that did not start, was killed, ran out of time or could not run its tests here, a file
//! not put back, asked to stop).

use aib_knife::anchor::apply;
use aib_knife::outcome::{not_run_in, Leftovers, Run};
use aib_knife::runner::{resolve_safe_target, run_plain, work_root, Journal, Noted};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "aib-xtask knife-control --name NAME [--root DIR] [--timeout SECONDS] (--mark FILE TEXT)... | (--insert-before FILE LINE --text TEXT)... [--sum N] (--run PREFIX=N [--tail WORD])... | (--run PREFIX)... | (--named TEST)... -- COMMAND... [--then ... -- COMMAND...]...";

/// A command's limit when `--timeout` is not given; the first one builds too.
const TIMEOUT_S: u64 = 3600;
/// What goes in after a mark.
const CONTROL: &str = " (control)";

/// One change: `old` is in `file` exactly once and becomes `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    file: String,
    old: String,
    new: String,
    /// `old` sits in a comment line (a `--mark`).
    comment: bool,
}

/// One `--run PREFIX=N`, and the word its line says after `control`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AtLeast {
    prefix: String,
    least: usize,
    tail: Option<String>,
}

/// What one command's output must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Want {
    Each(Vec<AtLeast>),
    /// Prefixes counted towards `--sum`.
    Sum(Vec<String>),
    Named(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    want: Want,
    cmd: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    name: String,
    root: PathBuf,
    timeout_s: u64,
    edits: Vec<Edit>,
    sum: Option<usize>,
    segments: Vec<Segment>,
}

/// A command's options as written, read once the whole call is known (`--sum` may come after).
#[derive(Debug, Default)]
struct Raw {
    runs: Vec<(String, Option<String>)>,
    named: Vec<String>,
    cmd: Vec<String>,
}

fn number(what: &str, s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("{what} takes a whole number from 1, got {s:?}")),
    }
}

fn parse(args: &[String]) -> Result<Call, String> {
    let (mut name, mut root, mut timeout_s, mut sum) = (None, None, TIMEOUT_S, None);
    let mut edits: Vec<Edit> = Vec::new();
    let mut inserts = false;
    let mut raws: Vec<Raw> = Vec::new();
    let mut raw = Raw::default();
    // a `--then` that no `-- COMMAND` came after yet
    let mut then = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--" {
            then = false;
            for w in it.by_ref() {
                if w == "--then" {
                    then = true;
                    break;
                }
                raw.cmd.push(w.clone());
            }
            raws.push(std::mem::take(&mut raw));
            if !then {
                break;
            }
            continue;
        }
        let mut val = || match it.next() {
            Some(v) if v != "--" => Ok(v.clone()),
            _ => Err(format!("{a} needs a value")),
        };
        match a.as_str() {
            "--name" => name = Some(val()?),
            "--root" => root = Some(val()?),
            "--timeout" => {
                let s = number("--timeout", &val()?)?;
                timeout_s = u64::try_from(s).map_err(|_| "--timeout is too long")?;
            }
            "--sum" => sum = Some(number("--sum", &val()?)?),
            "--mark" => {
                let (file, old) = (val()?, val()?);
                let new = format!("{old}{CONTROL}");
                edits.push(Edit {
                    file,
                    old,
                    new,
                    comment: true,
                });
            }
            "--insert-before" => {
                let (file, old) = (val()?, val()?);
                if val()? != "--text" {
                    return Err("--insert-before FILE LINE is followed by --text TEXT".into());
                }
                let new = format!("{}{old}", val()?);
                inserts = true;
                edits.push(Edit {
                    file,
                    old,
                    new,
                    comment: false,
                });
            }
            "--run" => raw.runs.push((val()?, None)),
            "--tail" => {
                let word = val()?;
                match raw.runs.last_mut() {
                    Some((_, t @ None)) if raw.named.is_empty() => *t = Some(word),
                    _ => return Err("--tail goes after one --run, once".into()),
                }
            }
            "--named" => raw.named.push(val()?),
            o => return Err(format!("unknown option {o}")),
        }
    }
    if !raw.runs.is_empty() || !raw.named.is_empty() {
        return Err("the last --run / --named has no -- COMMAND".into());
    }
    if then {
        return Err("nothing is run after the last --then".into());
    }
    if inserts && edits.iter().any(|e| e.comment) {
        return Err("--mark and --insert-before do not go together".into());
    }
    if edits.is_empty() {
        return Err("no --mark and no --insert-before: a control changes something".into());
    }
    if edits.iter().any(|e| e.old.is_empty()) {
        return Err("an empty text is nowhere exactly once".into());
    }
    if edits
        .iter()
        .any(|e| e.comment && e.old.contains(['\n', '\r']))
    {
        return Err("--mark is text of one line".into());
    }
    if edits.iter().any(|e| !e.comment && e.old == e.new) {
        return Err("--text is empty: a control changes something".into());
    }
    if raws.is_empty() {
        return Err("no -- COMMAND".into());
    }
    let segments = raws
        .into_iter()
        .map(|r| segment(r, sum.is_some()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Call {
        name: name
            .filter(|n: &String| !n.trim().is_empty())
            .ok_or("--name is missing")?,
        root: PathBuf::from(root.unwrap_or_else(|| ".".into())),
        timeout_s,
        edits,
        sum,
        segments,
    })
}

/// One command's options: `--run PREFIX=N`, `--run PREFIX` with `--sum`, or `--named`, not two.
fn segment(r: Raw, sum: bool) -> Result<Segment, String> {
    if r.cmd.is_empty() {
        return Err("a -- with no command after it".into());
    }
    let want = match (r.runs.is_empty(), r.named.is_empty()) {
        (true, true) => return Err(format!("nothing to look for in `{}`", r.cmd.join(" "))),
        (false, false) => return Err("--run and --named do not go together".into()),
        (true, false) if sum => return Err("--sum and --named do not go together".into()),
        (true, false) => {
            if r.named.iter().any(|n| n.trim().is_empty()) {
                return Err("--named takes a test's whole name".into());
            }
            Want::Named(r.named)
        }
        (false, true) if sum => {
            if r.runs.iter().any(|(_, t)| t.is_some()) {
                return Err("--sum prints one line: no --tail".into());
            }
            let all: Vec<String> = r.runs.into_iter().map(|(p, _)| p).collect();
            let counted = |p: &str| {
                p.rsplit_once('=')
                    .is_some_and(|(_, n)| n.parse::<u64>().is_ok())
            };
            if let Some(p) = all.iter().find(|p| p.trim().is_empty() || counted(p)) {
                return Err(format!("with --sum a --run is a prefix only, got {p:?}"));
            }
            Want::Sum(all)
        }
        (false, true) => {
            let mut all = Vec::with_capacity(r.runs.len());
            for (p, tail) in r.runs {
                let (prefix, n) = p
                    .rsplit_once('=')
                    .filter(|(p, _)| !p.trim().is_empty())
                    .ok_or_else(|| format!("--run takes PREFIX=N, got {p:?}"))?;
                all.push(AtLeast {
                    prefix: prefix.to_owned(),
                    least: number("--run PREFIX=N", n)?,
                    tail,
                });
            }
            Want::Each(all)
        }
    };
    Ok(Segment { want, cmd: r.cmd })
}

/// Asked to stop: an error, so no other command starts and no verdict is said.
fn go_on() -> Result<(), String> {
    if aib_knife::stop::asked() {
        return Err("asked to stop".into());
    }
    Ok(())
}

/// A file to change: its path as given and resolved, its own bytes, the changed ones.
struct Change {
    rel: String,
    path: PathBuf,
    orig: Vec<u8>,
    new: String,
}

/// Whether the line of `text` that `old` (there exactly once) sits in is a comment in `file`.
pub fn in_comment(file: &str, text: &str, old: &str) -> bool {
    let Some(at) = text.find(old) else {
        return false;
    };
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = text[start..].trim_start();
    let ext = Path::new(file).extension().and_then(|e| e.to_str());
    match ext {
        Some("rs" | "js" | "cjs" | "mjs" | "ts") => line.starts_with("//"),
        Some("sh" | "yml" | "yaml" | "toml") => line.starts_with('#'),
        _ => false,
    }
}

/// Every file changed, read and checked; nothing written.
fn changes(root: &Path, edits: &[Edit]) -> Result<Vec<Change>, String> {
    let mut out: Vec<Change> = Vec::new();
    for e in edits {
        let i = match out.iter().position(|c| c.rel == e.file) {
            Some(i) => i,
            None => {
                let path = resolve_safe_target(root, &e.file)?;
                let orig = std::fs::read(&path).map_err(|w| format!("{}: {w}", e.file))?;
                let new = String::from_utf8(orig.clone())
                    .map_err(|_| format!("{}: not UTF-8", e.file))?;
                out.push(Change {
                    rel: e.file.clone(),
                    path,
                    orig,
                    new,
                });
                out.len() - 1
            }
        };
        let c = &mut out[i];
        let new = apply(&c.new, &e.old, &e.new)
            .map_err(|n| format!("{}: {:?} is there {n} times, not once", e.file, e.old))?;
        if e.comment && !in_comment(&e.file, &c.new, &e.old) {
            return Err(format!("{}: {:?} is in no comment line", e.file, e.old));
        }
        c.new = new;
    }
    Ok(out)
}

/// A command's exit code and output; why there is no verdict otherwise.
fn finished(
    cmd: &[String],
    timeout_s: u64,
    r: std::io::Result<Run>,
) -> Result<(i32, String), String> {
    let cmd = cmd.join(" ");
    let r = r.map_err(|e| format!("`{cmd}` did not start: {e}"))?;
    if r.timed_out {
        return Err(format!("`{cmd}` ran past {timeout_s} s"));
    }
    if r.leftovers != Leftovers::NoneSeen {
        return Err(format!("`{cmd}` left processes: {:?}", r.leftovers));
    }
    let Some(out) = r.output else {
        return Err(format!("`{cmd}`: its output could not be read"));
    };
    let Some(rc) = r.rc else {
        return Err(format!("`{cmd}` was killed"));
    };
    let not = not_run_in(&out);
    if !not.is_empty() {
        return Err(format!("`{cmd}` could not run here: {}", not.join(", ")));
    }
    Ok((rc, out))
}

/// Lines that start with `prefix` and end in `ok`.
fn passed(out: &str, prefix: &str) -> usize {
    out.lines()
        .filter(|l| l.starts_with(prefix) && l.trim_end().ends_with("ok"))
        .count()
}

/// What the runs say: the lines to print, and whether each is GREEN.
#[derive(Debug, Default, PartialEq, Eq)]
struct Said {
    lines: Vec<String>,
    red: bool,
}

impl Said {
    fn say(&mut self, name: &str, tail: Option<&str>, ok: bool, rest: &str) {
        let tail = tail.map(|t| format!(" {t}")).unwrap_or_default();
        let word = if ok { "GREEN" } else { "RED" };
        self.lines
            .push(format!("KNIFE {name} control{tail}: {word} {rest}"));
        self.red |= !ok;
    }
}

fn judge(c: &Call, runs: &[(i32, String)]) -> Said {
    let mut said = Said::default();
    let mut total = 0;
    for (s, (rc, out)) in c.segments.iter().zip(runs) {
        match &s.want {
            Want::Each(all) => {
                for w in all {
                    let n = passed(out, &w.prefix);
                    let ok = *rc == 0 && n >= w.least;
                    let rest = format!("rc={rc} ran_ok={n}");
                    said.say(&c.name, w.tail.as_deref(), ok, &rest);
                }
            }
            Want::Sum(all) => total += all.iter().map(|p| passed(out, p)).sum::<usize>(),
            Want::Named(all) => {
                let there = |n: &str| {
                    let want = format!("test {n} ... ok");
                    out.lines().any(|l| l.trim_end() == want)
                };
                let missing: Vec<&String> = all.iter().filter(|n| !there(n)).collect();
                let n = all.len() - missing.len();
                let ok = *rc == 0 && missing.is_empty();
                said.say(&c.name, None, ok, &format!("rc={rc} ran_ok={n}"));
                for m in missing {
                    said.lines.push(format!("  not passed: {m}"));
                }
            }
        }
    }
    if let Some(least) = c.sum {
        let rcs: Vec<i32> = runs.iter().map(|r| r.0).collect();
        let ok = rcs.iter().all(|rc| *rc == 0) && total >= least;
        said.say(&c.name, None, ok, &format!("rcs={rcs:?} ran_ok={total}"));
    }
    said
}

/// The control itself. `before`: the lines about files an earlier run left changed.
fn control(c: &Call, before: &mut Vec<String>) -> Result<Said, String> {
    let root = work_root(&c.root)?;
    let (j, back) = Journal::open(&root)?;
    for rel in back {
        before.push(format!(
            "RESTORED {rel} (an earlier run was stopped with its change in)"
        ));
    }
    let files = changes(&root, &c.edits)?;
    let noted: Vec<Noted<'_>> = files
        .iter()
        .map(|f| Noted {
            rel: &f.rel,
            orig: &f.orig,
            new: f.new.as_bytes(),
        })
        .collect();
    j.note_all(&noted)?;
    let runs = change_and_run(c, &root, &files);
    let back = j.put_back().map(drop);
    match (runs, back) {
        (Ok(runs), Ok(())) => Ok(judge(c, &runs)),
        (Err(e), Ok(())) | (Ok(_), Err(e)) => Err(e),
        (Err(e), Err(b)) => Err(format!("{e}; {b}")),
    }
}

fn change_and_run(c: &Call, root: &Path, files: &[Change]) -> Result<Vec<(i32, String)>, String> {
    for f in files {
        std::fs::write(&f.path, &f.new).map_err(|e| format!("{}: {e}", f.rel))?;
    }
    let mut runs = Vec::with_capacity(c.segments.len());
    for s in &c.segments {
        go_on()?;
        let ran = run_plain(root, &s.cmd, c.timeout_s);
        // before what it printed is read: a command ended half way says nothing of its tests
        go_on()?;
        runs.push(finished(&s.cmd, c.timeout_s, ran)?);
    }
    Ok(runs)
}

pub fn run(args: &[String]) -> u8 {
    let c = match parse(args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("knife-control: {e}");
            eprintln!("usage: {USAGE}");
            return 2;
        }
    };
    // Ctrl-C, a closed window, a plain kill: the files are put back first, then the exit is 2
    if let Err(e) = aib_knife::stop::catch() {
        eprintln!("knife-control: a stop could not be listened for: {e}");
        return 2;
    }
    let mut before = Vec::new();
    let said = control(&c, &mut before);
    for l in before {
        println!("{l}");
    }
    match said {
        Ok(said) => {
            for l in &said.lines {
                println!("{l}");
            }
            u8::from(said.red)
        }
        Err(e) => {
            eprintln!("knife-control {}: no verdict: {e}", c.name);
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "src/a.rs";
    const B: &str = "src/b.js";
    const A_TEXT: &str = "fn a() {\n    // the mark ok\n    let one = 1;\r\n}\n";
    const B_TEXT: &str = "// page note ok\nlet x = 1;\n";

    /// A tree of its own with the two files, gone with the test.
    struct Tree(PathBuf);

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Tree {
        fn new(tag: &str) -> Tree {
            let at = format!("knife-control-{tag}-{}", std::process::id());
            let root = std::env::temp_dir().join(at);
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("src")).unwrap();
            std::fs::write(root.join(A), A_TEXT).unwrap();
            std::fs::write(root.join(B), B_TEXT).unwrap();
            Tree(root)
        }

        fn as_it_was(&self) -> bool {
            std::fs::read(self.0.join(A)).unwrap() == A_TEXT.as_bytes()
                && std::fs::read(self.0.join(B)).unwrap() == B_TEXT.as_bytes()
        }

        fn note(&self) -> PathBuf {
            self.0.join("target/aib-knife/restore")
        }

        /// Words of a command that prints `file` and exits `rc`.
        fn prints(&self, file: &str, rc: i32) -> Vec<String> {
            shell(&if cfg!(windows) {
                format!("type {} & exit {rc}", file.replace('/', "\\"))
            } else {
                format!("cat {file}; exit {rc}")
            })
        }

        /// The same for `lines`, kept in a file of the tree named `n`.
        fn says(&self, n: &str, lines: &[&str], rc: i32) -> Vec<String> {
            std::fs::write(self.0.join(n), format!("{}\n", lines.join("\n"))).unwrap();
            self.prints(n, rc)
        }

        /// The call on this tree: options, then the words each part gives.
        fn call(&self, parts: &[&[String]]) -> Result<Call, String> {
            let mut args = w(&["--name", "X0", "--root", self.0.to_str().unwrap()]);
            args.extend(parts.iter().flat_map(|p| p.iter().cloned()));
            parse(&args)
        }

        fn run(&self, parts: &[&[String]]) -> Result<Said, String> {
            control(&self.call(parts)?, &mut Vec::new())
        }
    }

    fn shell(line: &str) -> Vec<String> {
        if cfg!(windows) {
            w(&["cmd", "/C", line])
        } else {
            w(&["sh", "-c", line])
        }
    }

    fn w(ws: &[&str]) -> Vec<String> {
        ws.iter().map(|s| (*s).to_owned()).collect()
    }

    fn mark() -> Vec<String> {
        w(&["--mark", A, "// the mark"])
    }

    fn lines(s: &Said) -> Vec<&str> {
        s.lines.iter().map(String::as_str).collect()
    }

    const TWO_OK: &[&str] = &[
        "test m::a ... ok",
        "test m::b ... ok",
        "test n::c ... FAILED",
    ];

    // 1A 1C 1D 1E: one line a --run, the word given after `control` as it is, the file put back
    #[test]
    fn each_run_prints_its_own_line() {
        let t = Tree::new("each");
        let out = t.says("o1", TWO_OK, 0);
        let s = t.run(&[&mark(), &w(&["--run", "test m::=2", "--"]), &out]);
        let s = s.unwrap();
        assert_eq!(lines(&s), ["KNIFE X0 control: GREEN rc=0 ran_ok=2"]);
        assert!(!s.red);
        let two = w(&[
            "--run",
            "test m::=2",
            "--tail",
            "aib-store flow",
            "--run",
            "test n::=1",
            "--tail",
            "aibd",
            "--",
        ]);
        let s = t.run(&[&mark(), &two, &out]).unwrap();
        assert_eq!(
            lines(&s),
            [
                "KNIFE X0 control aib-store flow: GREEN rc=0 ran_ok=2",
                "KNIFE X0 control aibd: RED rc=0 ran_ok=0",
            ]
        );
        assert!(s.red, "reason: a_red_line_is_green");
        assert!(t.as_it_was() && !t.note().exists());
    }

    // 2 3: too few lines, or a red exit, is RED
    #[test]
    fn too_few_or_a_red_exit_is_red() {
        let t = Tree::new("red");
        let few = t.says("o1", TWO_OK, 0);
        let s = t.run(&[&mark(), &w(&["--run", "test m::=3", "--"]), &few]);
        assert_eq!(lines(&s.unwrap()), ["KNIFE X0 control: RED rc=0 ran_ok=2"]);
        let bad = t.says("o2", TWO_OK, 1);
        let s = t.run(&[&mark(), &w(&["--run", "test m::=2", "--"]), &bad]);
        assert_eq!(lines(&s.unwrap()), ["KNIFE X0 control: RED rc=1 ran_ok=2"]);
        assert!(t.as_it_was());
    }

    // 1B: one total for every command, each exiting 0
    #[test]
    fn a_sum_is_one_line_and_every_command_exits_green() {
        let t = Tree::new("sum");
        let first = t.says("o1", TWO_OK, 0);
        let none = t.says("o2", &["nothing"], 0);
        let run = w(&["--sum", "2", "--run", "test m::", "--"]);
        let then = w(&["--then", "--run", "test n::", "--"]);
        let s = t.run(&[&mark(), &run, &first, &then, &none]).unwrap();
        assert_eq!(lines(&s), ["KNIFE X0 control: GREEN rcs=[0, 0] ran_ok=2"]);
        let red = t.says("o3", &["nothing"], 1);
        let s = t.run(&[&mark(), &run, &first, &then, &red]).unwrap();
        assert_eq!(lines(&s), ["KNIFE X0 control: RED rcs=[0, 1] ran_ok=2"]);
    }

    // 1F 12: every name has its own passing line; another that starts alike or failed is not it
    #[test]
    fn every_name_is_there_by_itself() {
        let t = Tree::new("named");
        let out = t.says(
            "o1",
            &[
                "test m::a ... ok",
                "test m::bc ... ok",
                "test m::b ... FAILED",
            ],
            0,
        );
        let both = w(&["--named", "m::a", "--named", "m::b", "--"]);
        let s = t.run(&[&mark(), &both, &out]).unwrap();
        assert_eq!(
            lines(&s),
            ["KNIFE X0 control: RED rc=0 ran_ok=1", "  not passed: m::b",]
        );
        assert!(s.red);
        let two = w(&["--named", "m::a", "--named", "m::bc", "--"]);
        let s = t.run(&[&mark(), &two, &out]).unwrap();
        assert_eq!(lines(&s), ["KNIFE X0 control: GREEN rc=0 ran_ok=2"]);
    }

    // 1G: text goes in before a line that is no comment, and the file is put back
    #[test]
    fn text_goes_in_before_a_line() {
        let t = Tree::new("insert");
        let put = w(&[
            "--insert-before",
            A,
            "    let one = 1;",
            "--text",
            "put in ok\n",
        ]);
        let s = t.run(&[&put, &w(&["--run", "put in=1", "--"]), &t.prints(A, 0)]);
        assert_eq!(
            lines(&s.unwrap()),
            ["KNIFE X0 control: GREEN rc=0 ran_ok=1"]
        );
        assert!(t.as_it_was());
    }

    // 8: two files are changed once; the second command still sees both changes
    #[test]
    fn every_command_sees_every_change() {
        let t = Tree::new("then");
        let s = t.run(&[
            &mark(),
            &w(&["--mark", B, "// page note"]),
            &w(&["--run", "    // the mark (control)=1", "--"]),
            &t.prints(A, 0),
            &w(&["--then", "--run", "// page note (control)=1", "--"]),
            &t.prints(B, 0),
        ]);
        let want = "KNIFE X0 control: GREEN rc=0 ran_ok=1";
        assert_eq!(lines(&s.unwrap()), [want, want]);
        assert!(t.as_it_was() && !t.note().exists());
    }

    // 4 5 10: a mark not there once, or not in a comment, changes nothing
    #[test]
    fn a_mark_not_once_or_in_no_comment_changes_nothing() {
        let t = Tree::new("mark");
        let end = w(&["--run", "x=1", "--"]);
        for (text, why) in [
            ("// gone", "there 0 times"),
            ("ok\n", "one line"),
            ("let one", "no comment line"),
            ("a", "times, not once"),
        ] {
            let m = w(&["--mark", A, text]);
            let e = t.run(&[&m, &end, &shell("exit 0")]).unwrap_err();
            assert!(e.contains(why), "reason: {text:?} said {e}");
            assert!(t.as_it_was() && !t.note().exists());
        }
        // the first file is not changed for the second one's bad mark
        let m = w(&["--mark", B, "let x"]);
        let e = t.run(&[&mark(), &m, &end, &shell("exit 0")]).unwrap_err();
        assert!(e.contains("no comment line"), "{e}");
        assert!(t.as_it_was() && !t.note().exists());
    }

    // 6a 6b: what a killed run left in both files is put back before the next one, and said
    #[test]
    fn what_a_killed_run_left_is_put_back_first() {
        let t = Tree::new("killed");
        {
            let root = work_root(&t.0).unwrap();
            let (j, _) = Journal::open(&root).unwrap();
            let noted = |rel, orig: &'static str| Noted {
                rel,
                orig: orig.as_bytes(),
                new: b"changed, all of it",
            };
            j.note_all(&[noted(A, A_TEXT), noted(B, B_TEXT)]).unwrap();
            // one cut half way, one changed whole
            std::fs::write(t.0.join(A), "changed,").unwrap();
            std::fs::write(t.0.join(B), "changed, all of it").unwrap();
        }
        let c = t
            .call(&[
                &mark(),
                &w(&["--run", "    // the mark (control)=1", "--"]),
                &t.prints(A, 0),
            ])
            .unwrap();
        let mut before = Vec::new();
        let s = control(&c, &mut before).unwrap();
        assert!(!s.red, "reason: ran_on_the_cut_file {s:?}");
        assert_eq!(before.len(), 2, "reason: not_said {before:?}");
        assert!(before[0].starts_with(&format!("RESTORED {A} ")));
        assert!(t.as_it_was());
    }

    // 6e: another run in the tree: nothing is touched
    #[test]
    fn one_run_at_a_time() {
        let t = Tree::new("lock");
        let root = work_root(&t.0).unwrap();
        let _held = Journal::open(&root).unwrap();
        let e = t.run(&[&mark(), &w(&["--run", "x=1", "--"]), &shell("exit 0")]);
        assert!(e.unwrap_err().contains("another aib-knife"));
        assert!(t.as_it_was());
    }

    // 7 11 13: no verdict (exit 2) when a command does not start or runs past its time; put back
    #[test]
    fn a_command_that_does_not_finish_gives_no_verdict() {
        let t = Tree::new("time");
        let none = w(&["no-such-program-9ad07"]);
        let e = t.run(&[&mark(), &w(&["--run", "x=1", "--"]), &none]);
        assert!(e.unwrap_err().contains("did not start"));
        assert!(t.as_it_was() && !t.note().exists());
        let long = if cfg!(windows) {
            w(&["ping", "-n", "30", "127.0.0.1"])
        } else {
            w(&["sleep", "30"])
        };
        let limit = w(&["--timeout", "1", "--run", "x=1", "--"]);
        let e = t.run(&[&mark(), &limit, &long]).unwrap_err();
        assert!(e.contains("ran past 1 s"), "{e}");
        assert!(t.as_it_was() && !t.note().exists());
    }

    // a test the machine could not run (no node) is not a pass
    #[test]
    fn a_test_that_could_not_run_here_gives_no_verdict() {
        let t = Tree::new("node");
        let out = t.says("o1", &["node not found (x)", "test m::a ... ok"], 0);
        let e = t.run(&[&mark(), &w(&["--run", "test m::=1", "--"]), &out]);
        assert!(e.unwrap_err().contains("could not run here"));
    }

    // 14: a file that does not go back: no verdict, though every line was green, and the note stays
    #[test]
    fn a_file_not_put_back_keeps_the_note() {
        let t = Tree::new("stuck");
        // the command puts a folder where the file was
        let swap = shell(if cfg!(windows) {
            r"echo test m::a ... ok& del src\a.rs& mkdir src\a.rs"
        } else {
            "echo 'test m::a ... ok'; rm src/a.rs; mkdir src/a.rs"
        });
        let e = t.run(&[&mark(), &w(&["--run", "test m::=1", "--"]), &swap]);
        let e = e.unwrap_err();
        assert!(e.contains("in place: src/a.rs"), "{e}");
        assert!(t.note().exists(), "reason: note_dropped");
    }

    // 10 15 and the call's other rules: a bad call is refused before anything is read
    #[test]
    fn a_bad_call_is_refused() {
        let ok = ["--name", "X0", "--mark", A, "// m"];
        let cmd = ["--", "true"];
        let call = |more: &[&str], end: &[&str]| parse(&w(&[&ok[..], more, end].concat()));
        assert!(call(&["--run", "test a=b::=2"], &cmd).is_ok());
        let Ok(c) = call(&["--run", "test a=b::=2"], &cmd) else {
            panic!("reason: refused");
        };
        assert_eq!(
            c.segments[0].want,
            Want::Each(vec![AtLeast {
                prefix: "test a=b::".into(),
                least: 2,
                tail: None,
            }]),
            "reason: not_the_last_equals"
        );
        assert_eq!(c.timeout_s, TIMEOUT_S);
        let two = ["--", "true", "--then", "--run", "y=1", "--", "true"];
        let two = call(&["--run", "x=1"], &two).map(|c| c.segments.len());
        assert_eq!(two, Ok(2), "reason: a_second_command_refused");
        let refused: &[(&[&str], &[&str])] = &[
            (&["--run", "x=0"], &cmd),
            (&["--run", "x"], &cmd),
            (&["--run", "=1"], &cmd),
            (&["--run", "x=1", "--named", "a"], &cmd),
            (&["--named", ""], &cmd),
            (&["--sum", "0", "--run", "x"], &cmd),
            (&["--sum", "2", "--run", "x=1"], &cmd),
            (&["--sum", "2", "--named", "a"], &cmd),
            (&["--sum", "2", "--run", "x", "--tail", "t"], &cmd),
            (&["--tail", "t", "--run", "x=1"], &cmd),
            (&["--timeout", "0", "--run", "x=1"], &cmd),
            (&["--timeout", "soon", "--run", "x=1"], &cmd),
            (&["--run", "x=1"], &[]),
            (&["--run", "x=1"], &["--"]),
            (&["--run", "x=1"], &["--", "true", "--then"]),
            (
                &["--run", "x=1"],
                &["--", "true", "--then", "--timeout", "5"],
            ),
            (&[], &cmd),
            (&["--other"], &cmd),
            (
                &["--insert-before", A, "l", "--text", "t", "--run", "x=1"],
                &cmd,
            ),
        ];
        for (more, end) in refused {
            assert!(call(more, end).is_err(), "reason: taken {more:?} {end:?}");
        }
        let no_name = w(&["--mark", A, "// m", "--run", "x=1", "--", "true"]);
        assert!(parse(&no_name).is_err());
        let no_change = w(&["--name", "X0", "--run", "x=1", "--", "true"]);
        assert!(parse(&no_change).is_err());
    }
}
