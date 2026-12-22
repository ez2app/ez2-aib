//! One knife from the command line, as the two Python scripts take it:
//!
//! ```text
//! aib-knife scripts/knife.py FILE OLD NEW --expect-fail TEST_NAME -- CMD...
//! aib-knife scripts/knife-build.py FILE OLD NEW --expect-error TEXT -- CMD...
//! aib-knife scripts/knife-build.py --self-test
//! ```
//!
//! In a line that said `python3 -I scripts/knife.py ...` only the program changes. The script's
//! name stays, because the readers of workflows and knife files find a knife by it; the script
//! itself is never opened. The words taken, the lines said and the exit codes are the scripts'
//! own (`tests/onecall.rs` runs both side by side when there is a `python3`):
//!
//! - OLD has to be in FILE exactly once, else nothing is changed and the exit is 2;
//! - 0 only when CMD fails *and* names the expected test (or, for a compile-time knife, rustc
//!   gives the expected message of a const evaluation error); 1 when it does not; 2 for a call
//!   that does not read.
//!
//! What differs:
//! - the file is held by the restore note of a run in place ([`Journal`]): a stop puts it back, and
//!   after a hard kill the next aib-knife does. A tree another aib-knife is changing is refused;
//! - the file keeps its own line ends. OLD is looked for with CR LF read as LF, as Python's text
//!   mode does; NEW gets the line ends of the file, and every other byte stays;
//! - CMD gets no input, and what it leaves running ends with it;
//! - a CMD that changes the file itself is an error (exit 2): the file is left as CMD made it, and
//!   aib-knife refuses the tree until somebody has looked. The script wrote its own copy back;
//! - of each of CMD's two outputs the first 8 MiB are read: a test named only after that is not
//!   seen, so the knife says MISSES;
//! - `AIB_KNIFE_LIMIT_SECS` may give CMD a limit (none without it): over it the knife says MISSES.

use crate::runner::{go_on, work_root, Journal, Noted};
use aib_sys::run_group::{run_with_signal, GroupRun};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Which of the two scripts a call names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    /// `scripts/knife.py`: a test has to go red.
    Test,
    /// `scripts/knife-build.py`: the build has to fail at a compile-time check.
    Build,
}

impl Script {
    /// The script `word` names, by its last two parts: `scripts/knife.py`, `./scripts/knife.py`.
    pub fn of(word: &str) -> Option<Self> {
        let w = word.replace('\\', "/");
        let is = |name: &str| w == name || w.ends_with(&format!("/{name}"));
        if is("scripts/knife.py") {
            Some(Self::Test)
        } else if is("scripts/knife-build.py") {
            Some(Self::Build)
        } else {
            None
        }
    }

    /// Its name in its own messages.
    fn name(self) -> &'static str {
        match self {
            Self::Test => "knife",
            Self::Build => "knife-build",
        }
    }

    /// Its one option, and what usage calls the value.
    fn option(self) -> (&'static str, &'static str) {
        match self {
            Self::Test => ("--expect-fail", "EXPECT_FAIL"),
            Self::Build => ("--expect-error", "EXPECT_ERROR"),
        }
    }
}

/// A call that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub file: String,
    pub old: String,
    pub new: String,
    pub expect: String,
    pub cmd: Vec<String>,
}

/// What ends a call before the knife is in: the exit code, and the words for stderr (for stdout
/// when the exit is 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Early {
    pub code: u8,
    pub say: String,
}

fn usage(s: Script) -> String {
    let (opt, value) = s.option();
    format!("usage: {}.py [-h] {opt} {value} file old new", s.name())
}

/// One word before `--`, as argparse sees it.
enum Word<'a> {
    /// A positional argument, or an option's value.
    Plain,
    Help,
    /// The option, with the value of `--opt=value`.
    Opt(Option<&'a str>),
    /// Looks like an option and is none.
    Unknown,
}

/// argparse's own order of questions (`_parse_optional`): NEW may be empty, OLD may start with `-`
/// when it holds a blank or is a number, and an option may be cut short (`--expect-f`).
fn word<'a>(w: &'a str, opt: &str) -> Result<Word<'a>, String> {
    let explicit = |v: &str| {
        Err(format!(
            "argument -h/--help: ignored explicit argument {}",
            repr(v)
        ))
    };
    if !w.starts_with('-') || w == "-" {
        return Ok(Word::Plain);
    }
    if w == opt {
        return Ok(Word::Opt(None));
    }
    if w == "-h" || w == "--help" {
        return Ok(Word::Help);
    }
    if w.starts_with("--") {
        let (name, value) = match w.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (w, None),
        };
        match (opt.starts_with(name), "--help".starts_with(name)) {
            (true, true) => {
                return Err(format!("ambiguous option: {w} could match --help, {opt}"));
            }
            (true, false) => return Ok(Word::Opt(value)),
            (false, true) => return value.map_or(Ok(Word::Help), explicit),
            (false, false) => {}
        }
    } else if let Some(rest) = w.strip_prefix("-h") {
        return explicit(rest.strip_prefix('=').unwrap_or(rest));
    }
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let number = match w[1..].split_once('.') {
        Some((a, b)) => (a.is_empty() || digits(a)) && digits(b),
        None => digits(&w[1..]),
    };
    if number || w.contains(' ') {
        return Ok(Word::Plain);
    }
    Ok(Word::Unknown)
}

/// The words after the script's name.
pub fn read_call(s: Script, args: &[String]) -> Result<Call, Early> {
    let (me, (opt, _)) = (s.name(), s.option());
    let exit = |say: &str| Early {
        code: 1,
        say: format!("{me}: {say}"),
    };
    let bad = |say: String| Early {
        code: 2,
        say: format!("{}\n{me}.py: error: {say}", usage(s)),
    };
    let cut = args
        .iter()
        .position(|a| a == "--")
        .ok_or_else(|| exit("missing `-- CMD...`"))?;
    let (before, cmd) = (&args[..cut], &args[cut + 1..]);
    let words = before
        .iter()
        .map(|w| word(w, opt))
        .collect::<Result<Vec<_>, _>>()
        .map_err(bad)?;
    let (mut plain, mut more, mut expect) = (Vec::new(), Vec::new(), None);
    let mut i = 0;
    while i < words.len() {
        match &words[i] {
            Word::Plain if plain.len() < 3 => plain.push(before[i].clone()),
            Word::Plain | Word::Unknown => more.push(before[i].as_str()),
            Word::Help => {
                return Err(Early {
                    code: 0,
                    say: usage(s),
                });
            }
            Word::Opt(Some(v)) => expect = Some((*v).to_owned()),
            Word::Opt(None) => {
                i += 1;
                if !matches!(words.get(i), Some(Word::Plain)) {
                    return Err(bad(format!("argument {opt}: expected one argument")));
                }
                expect = Some(before[i].clone());
            }
        }
        i += 1;
    }
    let mut missing = ["file", "old", "new"][plain.len()..].to_vec();
    if expect.is_none() {
        missing.push(opt);
    }
    if !missing.is_empty() {
        return Err(bad(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    if !more.is_empty() {
        return Err(bad(format!("unrecognized arguments: {}", more.join(" "))));
    }
    if cmd.is_empty() {
        return Err(exit("missing command after --"));
    }
    let mut plain = plain.into_iter();
    let mut next = || plain.next().unwrap_or_default();
    Ok(Call {
        file: next(),
        old: next(),
        new: next(),
        expect: expect.unwrap_or_default(),
        cmd: cmd.to_vec(),
    })
}

/// `s` as Python prints it in a list (`repr`).
pub fn repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            // told by Rust's own table; after a letter, since a mark alone is escaped there too
            c if c != '\'' && c != '"' && format!("a{c}").escape_debug().count() != 2 => {
                let n = u32::from(c);
                out.push_str(&match n {
                    0..=0xff => format!("\\x{n:02x}"),
                    0x100..=0xffff => format!("\\u{n:04x}"),
                    _ => format!("\\U{n:08x}"),
                });
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn repr_list(v: &[String]) -> String {
    let v: Vec<String> = v.iter().map(|s| repr(s)).collect();
    format!("[{}]", v.join(", "))
}

/// CR LF and a CR alone read as LF, as Python's text mode reads a file and a command's output.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Where the byte `at` of [`lf`]`(text)` is in `text`.
fn own_at(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    let mut i = 0;
    for _ in 0..at {
        i += if b[i..].starts_with(b"\r\n") { 2 } else { 1 };
    }
    i
}

/// `text` with the one OLD in it made NEW, or how often OLD is there. Every byte outside OLD stays.
pub fn put_in(text: &str, old: &str, new: &str) -> Result<String, usize> {
    let read = lf(text);
    let n = read.matches(old).count();
    let Some(at) = read.find(old).filter(|_| n == 1) else {
        return Err(n);
    };
    let (from, to) = (own_at(text, at), own_at(text, at + old.len()));
    let first_end = text.find('\n').unwrap_or(0);
    let new = if text[..first_end].ends_with('\r') {
        lf(new).replace('\n', "\r\n")
    } else {
        new.to_owned()
    };
    Ok(format!("{}{new}{}", &text[..from], &text[to..]))
}

/// Python's idea of a blank: Rust's, and four old separators.
fn blank(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's `splitlines`.
fn line_end(c: char) -> bool {
    matches!(
        c,
        '\n' | '\u{b}'
            | '\u{c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// The tests a run names as failed, as `scripts/knife.py` reads them: only libtest's own line
/// `test NAME ... FAILED`. ([`crate::names::failed_names`] reads more forms.)
pub fn failed_tests(out: &str) -> Vec<String> {
    let out = lf(out);
    let failed: BTreeSet<&str> = out
        .split(line_end)
        .filter(|l| l.starts_with("test ") && l.trim_end_matches(blank).ends_with("FAILED"))
        .filter_map(|l| l.split(blank).filter(|w| !w.is_empty()).nth(1))
        .collect();
    failed.into_iter().map(str::to_owned).collect()
}

/// Colour codes taken out: `ESC [ digits and ; letter`. CI has cargo colour its output.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\u{1b}[") {
        out.push_str(&rest[..at]);
        let code = rest[at + 2..].trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        if code.starts_with(|c: char| c.is_ascii_alphabetic()) {
            rest = &code[1..];
        } else {
            out.push_str("\u{1b}[");
            rest = &rest[at + 2..];
        }
    }
    out + rest
}

/// `line` starts a rustc diagnostic: `error:`, `warning:`, `error[E0080]:`.
fn starts_diagnostic(line: &str) -> bool {
    let Some(rest) = ["error", "warning"]
        .iter()
        .find_map(|w| line.strip_prefix(w))
    else {
        return false;
    };
    let code = |c: &[u8]| {
        c.len() == 5 && c[0].is_ascii_uppercase() && c[1..].iter().all(u8::is_ascii_digit)
    };
    rest.starts_with(':')
        || rest
            .strip_prefix('[')
            .and_then(|r| r.split_once("]:"))
            .is_some_and(|(c, _)| code(c.as_bytes()))
}

/// `s` starts with a place, `PATH:LINE:COLUMN`: where it ends.
fn place(s: &str) -> Option<usize> {
    let word = &s[..s.find(blank).unwrap_or(s.len())];
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    word.rmatch_indices(':').find_map(|(at, _)| {
        let line = &word[at + 1..];
        let n = digits(line);
        let column = line[n..].strip_prefix(':')?;
        let m = digits(column);
        (at > 0 && n > 0 && m > 0).then_some(at + 1 + n + 1 + m)
    })
}

/// The panic messages one line of an E0080 gives, in both of rustc's wordings.
fn panics_of(line: &str) -> Vec<String> {
    const NOW: &str = "evaluation panicked: ";
    const OLD: &str = "panicked at '";
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        let now = rest.find(NOW);
        // the message ends at the first `', ` with a place after it
        let old = rest.match_indices(OLD).find_map(|(at, _)| {
            let said = &rest[at + OLD.len()..];
            said.match_indices("', ").find_map(|(end, sep)| {
                let after = end + sep.len();
                let stop = place(&said[after..])?;
                Some((at, &said[..end], at + OLD.len() + after + stop))
            })
        });
        match (now, old) {
            (n, Some((at, said, stop))) if n.is_none_or(|n| at < n) => {
                out.push(said.trim_matches(blank).to_owned());
                rest = &rest[stop..];
            }
            (Some(n), _) => {
                out.push(rest[n + NOW.len()..].trim_matches(blank).to_owned());
                return out;
            }
            (None, _) => return out,
        }
    }
}

/// The panic messages of the const evaluation errors (E0080) in rustc's output, as
/// `scripts/knife-build.py` reads them. The text of the check is on its source line too, which
/// rustc prints with any error there: only an E0080's own message counts.
pub fn const_panics(out: &str) -> Vec<String> {
    let out = plain(&lf(out));
    let mut inside = false;
    let mut found = Vec::new();
    for (i, line) in out.split('\n').enumerate() {
        if i == 0 || starts_diagnostic(line) {
            inside = line.starts_with("error[E0080]");
        }
        if inside {
            found.extend(panics_of(line));
        }
    }
    found
}

/// `--self-test`: the reader on rustc's output as a terminal shows it, as CI prints it (in
/// colour), and on an error that only shows the check's source line.
fn self_test() -> u8 {
    let msg = "ErrorCode ordinal is outside ALL";
    let plain = format!(
        "error[E0080]: evaluation panicked: {msg}\n  --> src/error.rs:9:5\nerror: could not compile `aib-core`\n"
    );
    let coloured = format!(
        "\u{1b}[0m\u{1b}[1m\u{1b}[38;5;9merror[E0080]\u{1b}[0m\u{1b}[0m\u{1b}[1m: evaluation panicked: {msg}\u{1b}[0m\n\u{1b}[0m\u{1b}[1m\u{1b}[38;5;9merror\u{1b}[0m\u{1b}[1m: could not compile `aib-core`\u{1b}[0m\n"
    );
    let other = format!(
        "error[E0308]: mismatched types\n9 |     const {{ assert!(N < 1u8, \"{msg}\") }};\n"
    );
    let checks = [(plain, vec![msg]), (coloured, vec![msg]), (other, vec![])];
    let bad: Vec<String> = checks
        .iter()
        .enumerate()
        .filter(|(_, (out, want))| const_panics(out) != *want)
        .map(|(i, _)| i.to_string())
        .collect();
    let (n, all) = (checks.len() - bad.len(), checks.len());
    if bad.is_empty() {
        println!("knife-build self-test: {n}/{all} ok");
        return 0;
    }
    println!(
        "knife-build self-test: {n}/{all} ok, bad=[{}]",
        bad.join(", ")
    );
    1
}

/// The tree a file belongs to, for the restore note, and its path there: the caller's folder, else
/// the git tree the file is in, else its own folder. The path is the real one, links followed.
fn tree_of(file: &str, here: &Path) -> Result<(PathBuf, String), String> {
    let say = |e: std::io::Error| format!("{file}: {e}");
    let real = std::fs::canonicalize(file).map_err(say)?;
    let up = real.parent().unwrap_or(Path::new("/"));
    let real_here = std::fs::canonicalize(here).map_err(say)?;
    let (root, inside) = match real.strip_prefix(&real_here) {
        Ok(rel) => (here.to_path_buf(), rel),
        Err(_) => {
            let git = up.ancestors().find(|d| d.join(".git").exists());
            let root = git.unwrap_or(up);
            (root.to_path_buf(), real.strip_prefix(root).unwrap_or(&real))
        }
    };
    let parts: Vec<&str> = inside.iter().filter_map(|p| p.to_str()).collect();
    if parts.len() != inside.iter().count() {
        return Err(format!("{file}: a path that is not Unicode"));
    }
    Ok((root, parts.join("/")))
}

/// Python's `returncode`: a signal is its number below zero, a Windows code has no sign.
fn returncode(run: &GroupRun, signal: Option<i32>) -> i64 {
    match run.rc {
        Some(rc) if cfg!(windows) => i64::from(rc as u32),
        Some(rc) => i64::from(rc),
        // not ended by itself and by no signal: nothing Python would call 0
        None => -i64::from(signal.unwrap_or(1)),
    }
}

/// The scripts have no limit of their own; who calls them does, or says one here in seconds.
const LIMIT: &str = "AIB_KNIFE_LIMIT_SECS";
const NO_LIMIT: Duration = Duration::from_secs(10 * 365 * 24 * 3600);

fn limit() -> Result<Duration, String> {
    match std::env::var_os(LIMIT) {
        None => Ok(NO_LIMIT),
        Some(v) => match v.to_str().and_then(|s| s.parse().ok()) {
            Some(n @ 1..=86_400) => Ok(Duration::from_secs(n)),
            _ => Err(format!(
                "{LIMIT} is not a number of seconds from 1 to 86400"
            )),
        },
    }
}

/// How a knife that was put in ended: what to say on stdout, and the exit.
type Said = (String, u8);

/// Put the knife in, run the command, put the file back. `Err` = (exit, words for stderr).
fn cut(s: Script, c: &Call) -> Result<Said, (u8, String)> {
    let io = |e: String| (1, e);
    let held = |e: String| (2, e);
    let limit = limit().map_err(held)?;
    let here = work_root(Path::new(".")).map_err(io)?;
    let (root, rel) = tree_of(&c.file, &here).map_err(io)?;
    // first: a run that was killed may have left its knife in this very file
    let (journal, back) = Journal::open(&root).map_err(held)?;
    for rel in back {
        eprintln!("RESTORED {rel} (an earlier run was stopped with its knife in)");
    }
    let orig = std::fs::read(&c.file).map_err(|e| io(format!("{}: {e}", c.file)))?;
    let text = std::str::from_utf8(&orig).map_err(|e| io(format!("{}: {e}", c.file)))?;
    let head = match s {
        Script::Test => format!("KNIFE {}", c.expect),
        Script::Build => format!("KNIFE-BUILD {}", repr(&c.expect)),
    };
    let new = match put_in(text, &c.old, &c.new) {
        Ok(new) => new,
        Err(n) => {
            let say = format!(
                "{head}: pattern found {n} times in {}; nothing changed",
                c.file
            );
            return Ok((say, 2));
        }
    };
    go_on().map_err(held)?;
    let noted = Noted {
        rel: &rel,
        orig: &orig,
        new: new.as_bytes(),
    };
    journal.note_all(&[noted]).map_err(held)?;
    let args: Vec<OsString> = c.cmd[1..].iter().map(OsString::from).collect();
    let ran = std::fs::write(&c.file, new.as_bytes()).and_then(|()| {
        let program = OsString::from(&c.cmd[0]);
        run_with_signal(&program, &args, &here, &[], limit)
    });
    journal.put_back().map_err(held)?;
    go_on().map_err(held)?;
    let (run, signal) = ran.map_err(|e| io(format!("{}: {e}", c.cmd[0])))?;
    if run.timed_out {
        // whatever was red by then: nobody knows what the rest would have said
        let secs = limit.as_secs();
        return Ok((format!("{head}: MISSES not over after {secs} s"), 1));
    }
    let rc = returncode(&run, signal);
    let (hit, seen) = match s {
        Script::Test => {
            let failed = failed_tests(&run.output);
            let hit = failed.iter().any(|t| t.contains(&c.expect));
            (hit, format!("failed={}", repr_list(&failed)))
        }
        Script::Build => {
            let panics = const_panics(&run.output);
            let hit = panics.contains(&c.expect);
            (hit, format!("const_panics={}", repr_list(&panics)))
        }
    };
    let (verdict, exit) = if rc != 0 && hit {
        ("BITES", 0)
    } else {
        ("MISSES", 1)
    };
    Ok((format!("{head}: {verdict} rc={rc} {seen}"), exit))
}

/// The whole program for a call whose first word names one of the two scripts; `None` for any
/// other. `aib_sys::stop::catch` has to be on before.
pub fn run(args: &[String]) -> Option<u8> {
    let (first, rest) = args.split_first()?;
    let s = Script::of(first)?;
    if s == Script::Build && rest.len() == 1 && rest[0] == "--self-test" {
        return Some(self_test());
    }
    let call = match read_call(s, rest) {
        Ok(c) => c,
        Err(Early { code: 0, say }) => {
            println!("{say}");
            return Some(0);
        }
        Err(Early { code, say }) => {
            eprintln!("{say}");
            return Some(code);
        }
    };
    Some(match cut(s, &call) {
        Ok((say, code)) => {
            println!("{say}");
            code
        }
        Err((code, e)) => {
            eprintln!("{}: {e}", s.name());
            code
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(s: Script, words: &[&str]) -> Result<Call, Early> {
        let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        read_call(s, &words)
    }

    #[test]
    fn onecall_only_the_two_scripts_are_taken() {
        for w in [
            "scripts/knife.py",
            "./scripts/knife.py",
            "r\\scripts\\knife.py",
        ] {
            assert_eq!(Script::of(w), Some(Script::Test), "reason: {w}");
        }
        assert_eq!(Script::of("scripts/knife-build.py"), Some(Script::Build));
        for w in [
            "knife.py",
            "scripts/knife.python",
            "xscripts/knife.py",
            "--in-place",
            "",
        ] {
            assert_eq!(Script::of(w), None, "reason: taken {w}");
        }
        assert_eq!(run(&["k.sh".to_owned()]), None);
    }

    /// Each word argparse would take, and what it says of the others (`tests/onecall.rs` asks the
    /// real one).
    #[test]
    fn onecall_words_are_read_as_argparse_reads_them() {
        let want = |old: &str, new: &str| {
            let owned = |w: &str| w.to_owned();
            Ok(Call {
                file: owned("f"),
                old: owned(old),
                new: owned(new),
                expect: owned("t"),
                cmd: vec![owned("c"), owned("--"), owned("d")],
            })
        };
        for (words, old, new) in [
            (vec!["f", "o", "n", "--expect-fail", "t"], "o", "n"),
            (vec!["--expect-fail", "t", "f", "o", ""], "o", ""),
            (vec!["f", "--expect-fail=t", "- a b", "-1"], "- a b", "-1"),
            (vec!["f", "o", "--expect-f", "t", "-"], "o", "-"),
            (vec!["--e", "x", "f", "o", "n", "--e=t"], "o", "n"),
        ] {
            let all = [words.as_slice(), &["--", "c", "--", "d"]].concat();
            assert_eq!(
                call(Script::Test, &all),
                want(old, new),
                "reason: {words:?}"
            );
        }
        for (words, code, say) in [
            (
                vec!["f", "o", "n", "--expect-fail", "t"],
                1,
                "knife: missing `-- CMD...`",
            ),
            (
                vec!["f", "o", "n", "--expect-fail", "t", "--"],
                1,
                "knife: missing command after --",
            ),
            (vec!["f", "o", "--", "c"], 2, "required: new, --expect-fail"),
            (
                vec!["f", "-o", "n", "x", "--expect-fail", "t", "--", "c"],
                2,
                "unrecognized arguments: -o",
            ),
            (
                vec!["f", "o", "n", "--expect-fail", "--", "c"],
                2,
                "expected one argument",
            ),
            (
                vec!["f", "o", "n", "--expect-fail", "-t", "--", "c"],
                2,
                "expected one argument",
            ),
            // Pythons differ here (help and 0, or this): a knife that does not go in is not 0
            (
                vec!["f", "-host is", "n", "--expect-fail", "t", "--", "c"],
                2,
                "ignored explicit argument 'ost is'",
            ),
            (
                vec!["f", "--help", "--", "c"],
                0,
                "usage: knife.py [-h] --expect-fail EXPECT_FAIL file old new",
            ),
        ] {
            let e = call(Script::Test, &words).expect_err("reason: taken");
            assert_eq!(e.code, code, "reason: exit {words:?}");
            assert!(e.say.contains(say), "reason: said {words:?}: {}", e.say);
        }
    }

    #[test]
    fn onecall_the_old_text_is_found_over_both_line_ends_and_the_rest_stays() {
        let crlf = "\u{feff}a\r\nb\r\nc\nd\r\n";
        // NEW gets the file's own line ends, the odd line keeps its own
        let new = put_in(crlf, "a\nb", "x\ny");
        assert_eq!(
            new.as_deref(),
            Ok("\u{feff}x\r\ny\r\nc\nd\r\n"),
            "reason: crlf"
        );
        assert_eq!(
            put_in("a\nb\n", "b\n", "x\ny\n").as_deref(),
            Ok("a\nx\ny\n")
        );
        assert_eq!(put_in("é\r\nü\r\n", "ü", "").as_deref(), Ok("é\r\n\r\n"));
        assert_eq!(put_in("a\na\n", "a", "b"), Err(2));
        assert_eq!(put_in("aaaa", "aa", "b"), Err(2));
        assert_eq!(put_in("a\r\n", "a\r\n", "b"), Err(0));
        assert_eq!(put_in("ab", "", "x"), Err(3));
    }

    #[test]
    fn onecall_only_a_libtest_line_names_a_failed_test() {
        let out = "test b::two ... FAILED \r\ntest a ... ok\ntest a::one - should panic ... FAILED\n\
                   test b::two ... FAILED\n  test c ... FAILED\nfailures:\n    d\ntest e\u{b}test f FAILED";
        assert_eq!(failed_tests(out), ["a::one", "b::two", "f"]);
    }

    /// Both wordings of rustc, in colour or not; the check's own source line in another error, and
    /// a message in an error that is no E0080, do not count.
    #[test]
    fn onecall_only_a_const_evaluation_error_gives_a_message() {
        let now = "error[E0080]: evaluation panicked: a b \n  --> x.rs:1:1\n";
        assert_eq!(const_panics(now), ["a b"]);
        let col = "warning: x\n\u{1b}[1m\u{1b}[38;5;9merror[E0080]\u{1b}[0m: evaluation panicked: a b\u{1b}[0m\r\n";
        assert_eq!(const_panics(col), ["a b"], "reason: colour");
        let old = "error[E0080]: it\n | the evaluated program panicked at 'it's, a', b', src/x.rs:9:5, y\n";
        assert_eq!(const_panics(old), ["it's, a', b"], "reason: old_wording");
        for other in [
            "error[E0308]: x\n9 | const { assert!(N < 1, \"a b\") };\n",
            "error[E0308]: x\n evaluation panicked: a b\n",
            "error[E0080]: x\nerror: y\n evaluation panicked: a b\n",
            "error[E0080]: x\nwarning[E0001]: y\n evaluation panicked: a b\n",
            "error[E0080]: panicked at 'a b', src/x.rs:9\n",
        ] {
            assert!(const_panics(other).is_empty(), "reason: counted {other:?}");
        }
        assert_eq!(self_test(), 0);
    }

    #[test]
    fn onecall_a_name_is_printed_as_python_prints_it() {
        for (s, want) in [
            ("a::b", "'a::b'"),
            ("it's", "\"it's\""),
            ("'\"", "'\\'\"'"),
            ("a\\\n\t\u{1b}", "'a\\\\\\n\\t\\x1b'"),
            (
                "é字\u{301}\u{200b}\u{1f600}\u{e0001}",
                "'é字\u{301}\\u200b\u{1f600}\\U000e0001'",
            ),
        ] {
            assert_eq!(repr(s), want);
        }
        assert_eq!(repr_list(&["a".to_owned(), "b".to_owned()]), "['a', 'b']");
    }
}
