//! What a command a seat ran is, read before anything of it is masked (2.1.5 做法 r3 §1): a run
//! of the tests, a run of a knives script, or neither, and whether the exit code heard is that
//! run's own. The program really run is looked at, not the words in the text:
//! `echo cargo test` runs no test.
//!
//! Read as a POSIX shell splits it (or PowerShell / cmd, whose `\` is only a letter). What does
//! not split, or is wrapped more than [`DEPTH`] deep, is neither. It catches a test not run, or
//! red; not a writer set on fooling it.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How deep a command given as another's text is read (`bash -lc '…'`, `ssh host '…'`).
pub const DEPTH: usize = 3;

/// What was run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tests,
    Knives,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Tests => "tests",
            Kind::Knives => "knives",
        }
    }

    pub fn of_word(w: &str) -> Option<Kind> {
        [Kind::Tests, Kind::Knives]
            .into_iter()
            .find(|k| k.as_str() == w)
    }
}

/// A run of tests or knives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub kind: Kind,
    /// Its exit code is the one heard.
    pub clear: bool,
    /// The command, the same for two that differ only in where what they print goes: one whose
    /// output was too long to hear is run again into a file (18992 on dd2055918 M1). It holds
    /// the command as it was typed, so it is not for a record.
    pub what: String,
}

/// Between the words, and between a command and the one it runs, of [`Run::what`].
const WORD: &str = "\u{1f}";
const INSIDE: &str = "\u{1e}";

/// What `command` runs; `windows`: PowerShell's or cmd's text, not a POSIX shell's.
pub fn read(command: &str, windows: bool) -> Option<Run> {
    read_at(command, windows, 0)
}

fn read_at(command: &str, windows: bool, depth: usize) -> Option<Run> {
    if depth > DEPTH {
        return None;
    }
    let text = command.trim();
    let lexed = lex(text, windows)?;
    let one = match lexed.parts.as_slice() {
        [one] => simple(one, depth),
        // 18992 r3 L2: `cd tree && cargo test`: 0 is both, and any other code is taken as red
        [cd, then] if lexed.between == ["&&"] && cd.len() == 2 && cd[0] == "cd" => {
            simple(then, depth).map(|run| Run {
                what: format!("{}{INSIDE}{}", cd.join(WORD), run.what),
                ..run
            })
        }
        _ => None,
    };
    if let Some(run) = one.filter(|_| !lexed.tricky) {
        return Some(run);
    }
    // another program's code may be the one heard
    let found = lexed.parts.iter().find_map(|p| simple(p, depth));
    let kind = found.map(|run| run.kind);
    let kind = kind.or_else(|| says_tests(text).filter(|_| lexed.tricky))?;
    Some(Run {
        kind,
        clear: false,
        what: text.to_owned(),
    })
}

/// The words of a test run somewhere in a command that runs one inside another (`$(…)`).
fn says_tests(text: &str) -> Option<Kind> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let said = words.join(" ");
    let runs = ["cargo test", "cargo nextest", "node --test"];
    runs.iter()
        .any(|r| said.contains(*r))
        .then_some(Kind::Tests)
}

/// A command line split: the words of each command, and what stands between them.
struct Lexed {
    parts: Vec<Vec<String>>,
    between: Vec<&'static str>,
    /// Something in it runs or feeds another command: `$(…)`, backquotes, `<(…)`, `<<`.
    tricky: bool,
}

/// The words being read.
#[derive(Default)]
struct Reading {
    parts: Vec<Vec<String>>,
    words: Vec<String>,
    word: Option<String>,
    /// The next word is a file a redirect names.
    file: bool,
}

impl Reading {
    fn push(&mut self, c: char) {
        self.word.get_or_insert_with(String::new).push(c);
    }

    fn end(&mut self) {
        if let Some(w) = self.word.take() {
            if !core::mem::take(&mut self.file) {
                self.words.push(w);
            }
        }
    }

    fn cut(&mut self) {
        self.end();
        self.file = false;
        self.parts.push(core::mem::take(&mut self.words));
    }
}

/// `None`: a quote is not closed.
fn lex(text: &str, windows: bool) -> Option<Lexed> {
    let mut r = Reading::default();
    let mut between = Vec::new();
    let mut tricky = false;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\n' | '\r' => {
                if c == '\r' && it.peek() == Some(&'\n') {
                    it.next();
                }
                r.cut();
                between.push("\n");
            }
            _ if c.is_whitespace() => r.end(),
            '\\' if !windows => match it.next() {
                Some('\n') | None => {}
                Some(n) => r.push(n),
            },
            '\'' => {
                r.word.get_or_insert_with(String::new);
                loop {
                    match it.next()? {
                        '\'' => break,
                        n => r.push(n),
                    }
                }
            }
            '"' => {
                r.word.get_or_insert_with(String::new);
                loop {
                    match it.next()? {
                        '"' => break,
                        '\\' if !windows => match it.next()? {
                            n @ ('"' | '\\' | '$' | '`') => r.push(n),
                            '\n' => {}
                            n => {
                                r.push('\\');
                                r.push(n);
                            }
                        },
                        n => {
                            tricky |= n == '`' || (n == '$' && it.peek() == Some(&'('));
                            r.push(n);
                        }
                    }
                }
            }
            '`' => {
                tricky = true;
                r.push(c);
            }
            '$' => {
                tricky |= it.peek() == Some(&'(');
                r.push(c);
            }
            '#' if r.word.is_none() => while it.next_if(|n| *n != '\n').is_some() {},
            ';' | '(' | ')' => {
                r.cut();
                between.push(";");
            }
            '|' => {
                let or = it.next_if_eq(&'|').is_some();
                if !or {
                    it.next_if_eq(&'&'); // `|&`
                }
                r.cut();
                between.push(if or { "||" } else { "|" });
            }
            '&' if it.peek() == Some(&'>') => {
                r.end();
                redirect(&mut it, &mut r, &mut tricky);
            }
            '&' => {
                let and = it.next_if_eq(&'&').is_some();
                r.cut();
                between.push(if and { "&&" } else { "&" });
            }
            '>' | '<' => {
                // `2>`: the number is the stream's
                if r.word.as_ref().is_some_and(|w| w.parse::<u8>().is_ok()) {
                    r.word = None;
                }
                r.end();
                tricky |= c == '<' && it.peek() == Some(&'<');
                redirect(&mut it, &mut r, &mut tricky);
            }
            _ => r.push(c),
        }
    }
    r.cut();
    Some(Lexed {
        parts: r.parts,
        between,
        tricky,
    })
}

/// After a `>` or `<`: the rest of its sign, and whose file the next word is.
fn redirect(
    it: &mut core::iter::Peekable<core::str::Chars<'_>>,
    r: &mut Reading,
    tricky: &mut bool,
) {
    while it.next_if(|n| matches!(n, '>' | '<' | '|')).is_some() {}
    if it.next_if_eq(&'&').is_some() {
        while it.next_if(|n| n.is_ascii_digit() || *n == '-').is_some() {}
        return;
    }
    // `<(…)`: another command feeds it
    *tricky |= it.peek() == Some(&'(');
    r.file = true;
}

/// A word's program: no folder, no `.exe`.
fn program(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let low = name.to_ascii_lowercase();
    let end = [".exe", ".cmd", ".bat"]
        .iter()
        .find_map(|e| low.strip_suffix(e));
    end.map_or(low.clone(), str::to_owned)
}

/// `NAME=value` before a command.
fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(n, _)| {
        !n.is_empty()
            && !n.starts_with(|c: char| c.is_ascii_digit())
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// What one command runs; what only goes before it (`env`, `timeout`, `nohup`, `caffeinate`, …)
/// is taken off (18992, afb95 on 26759c2bf M1).
fn simple(words: &[String], depth: usize) -> Option<Run> {
    let mut left = words;
    let mut clear = true;
    loop {
        let (first, rest) = left.split_first()?;
        let name = program(first);
        left = match name.as_str() {
            _ if assigns(first) => {
                // `NODE_OPTIONS=…`: what node is told there its words do not show
                clear &= !first.to_ascii_uppercase().starts_with("NODE_");
                rest
            }
            "env" => after_flags(rest, &["-u", "-C", "--unset", "--chdir"]),
            "nohup" => rest,
            "command" => {
                // `-v` only says where it is
                if rest.first().is_some_and(|a| a == "-v" || a == "-V") {
                    return None;
                }
                after_flags(rest, &[])
            }
            "exec" => after_flags(rest, &["-a"]),
            "caffeinate" => after_flags(rest, &["-t", "-w"]),
            "sudo" => after_flags(rest, &["-u", "-g", "-h", "-p", "-C", "-T", "-D", "-R"]),
            "stdbuf" => after_flags(rest, &["-i", "-o", "-e"]),
            "arch" => after_flags(rest, &["-e"]),
            "ionice" => after_flags(rest, &["-c", "-n"]),
            "taskpolicy" => after_flags(rest, &["-c", "-d", "-g", "-t", "-l"]),
            "setsid" => {
                // `-f`: gone to the background, 0 at once
                clear &= !rest.first().is_some_and(|a| a == "-f" || a == "--fork");
                after_flags(rest, &[])
            }
            "timeout" | "gtimeout" => after_flags(rest, &["-k", "-s"]).get(1..)?,
            "nice" => after_flags(rest, &["-n"]),
            "time" => after_flags(rest, &[]),
            // its code is turned, or it is a part of something longer
            "!" | "{" | "if" | "then" | "else" | "do" | "while" | "until" => {
                clear = false;
                rest
            }
            _ => {
                let run = run_of(&name, rest, depth)?;
                let before = words[..words.len() - left.len()].join(WORD);
                // two folders' scripts of one name are two (afb95 on 26759c2bf L1)
                let who = if knives_file(first) { first } else { &name };
                return Some(Run {
                    clear: run.clear && clear,
                    what: format!("{before}{INSIDE}{who}{WORD}{}", run.what),
                    ..run
                });
            }
        };
    }
}

/// What is left after the flags, `takes` naming those with a word after them.
fn after_flags<'a>(words: &'a [String], takes: &[&str]) -> &'a [String] {
    let mut i = 0;
    while words.get(i).is_some_and(|w| w.starts_with('-')) {
        i += if takes.contains(&words[i].as_str()) {
            2
        } else {
            1
        };
    }
    words.get(i..).unwrap_or(&[])
}

const SHELLS: [&str; 5] = ["bash", "sh", "zsh", "dash", "ksh"];

/// What the program `name` runs, told its words; its [`Run::what`] is of those.
fn run_of(name: &str, args: &[String], depth: usize) -> Option<Run> {
    let has = |all: &[&str]| args.iter().any(|a| all.contains(&a.as_str()));
    let whole = |kind| Some(alone(kind, args));
    // what comes after the flag at `at` is the text of a command
    let windows = |at: usize| {
        let run = read_at(&args[at + 1..].join(" "), true, depth + 1)?;
        Some(inside(&args[..=at], run))
    };
    match name {
        "cargo" => cargo(args),
        "node" => node(args),
        n if SHELLS.contains(&n) => shell(args, depth),
        "ssh" => ssh(args, depth),
        // with no quotes round it a POSIX reader leaves no `\` in its path (18992 L2)
        n if n.ends_with("powershell") || n.ends_with("pwsh") => {
            let at = args.iter().position(|a| {
                let a = a.to_ascii_lowercase();
                a == "-command" || a == "-c"
            });
            match at {
                Some(at) => windows(at),
                None => other(n, args, depth),
            }
        }
        "cmd" => {
            let mut all = args.iter();
            windows(all.position(|a| a.trim_start_matches('/').eq_ignore_ascii_case("c"))?)
        }
        // afb95 r3 L4: the knives' own runner; these two run none
        "aib-knife" => {
            let none = has(&["--verify-parse", "--restore", "--help", "-h"]);
            let run = whole(Kind::Knives);
            run.filter(|_| !none && args.iter().any(|a| knives_file(a)))
        }
        n if knives_file(n) => {
            let run = whole(Kind::Knives);
            run.filter(|_| !has(&["--list", "--help", "-h"]))
        }
        n => other(n, args, depth),
    }
}

/// The programs that only show, look through or keep the words given them.
const SHOWS: [&str; 16] = [
    "echo", "printf", "cat", "grep", "egrep", "fgrep", "rg", "ag", "sed", "awk", "git", "gh", "ls",
    "which", "type", "man",
];

/// A program not known here, whose words say a test or a knives script is run: it may be one, and
/// how it ended cannot be told. Left out, a red one would be seen by nobody (M1). `cargo` in its
/// words is read as [`cargo`] reads it alone (18992 on 7ce3fe60a L1), `node` as [`node`]; a knives
/// script only behind a shell's name: as a word by itself it may be a file moved or packed.
fn other(name: &str, args: &[String], depth: usize) -> Option<Run> {
    if SHOWS.contains(&name) {
        return None;
    }
    let a_shell = |a: &String| SHELLS.contains(&program(a).as_str());
    let mut each = args.iter().enumerate();
    let kind = if let Some(run) = each.find_map(|(at, a)| {
        let its = args.get(at + 1..)?;
        match program(a).as_str() {
            "cargo" => cargo(its),
            "node" => node(its),
            _ => None,
        }
    }) {
        run.kind
    } else {
        let at = args.iter().position(a_shell)?;
        shell(&args[at + 1..], depth)?.kind
    };
    Some(Run {
        clear: false,
        ..alone(kind, args)
    })
}

/// A run of `args` as they are.
fn alone(kind: Kind, args: &[String]) -> Run {
    Run {
        kind,
        clear: true,
        what: args.join(WORD),
    }
}

/// `run`, run by a command whose words are `outer`.
fn inside(outer: &[String], run: Run) -> Run {
    Run {
        what: format!("{}{INSIDE}{}", outer.join(WORD), run.what),
        ..run
    }
}

fn knives_file(word: &str) -> bool {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.contains("knives-") && name.ends_with(".sh")
}

fn cargo(args: &[String]) -> Option<Run> {
    let rest = args
        .split_first()
        .filter(|(v, _)| v.starts_with('+'))
        .map_or(args, |(_, r)| r);
    let rest = after_flags(rest, &["-C", "-Z", "--config", "--color"]);
    let (sub, rest) = rest.split_first()?;
    match sub.as_str() {
        "test" | "t" => {}
        // the knives' runner, built first
        "run" | "r" if rest.iter().any(|a| a == "aib-knife") => {
            return run_of("aib-knife", args, 0);
        }
        "nextest" => {
            let takes = ["--color", "--config-file", "--profile"];
            let run = after_flags(rest, &takes).first()?;
            if run != "run" && run != "r" {
                return None;
            }
        }
        _ => return None,
    }
    let none = ["--no-run", "--list", "--help", "-h", "--version", "-V"];
    if rest.iter().any(|a| none.contains(&a.as_str())) {
        return None;
    }
    Some(Run {
        // nextest told that no test at all is no failure
        clear: !rest.iter().any(|a| a.starts_with("--no-tests")),
        ..alone(Kind::Tests, args)
    })
}

/// The flags of `node --test` that change nothing in which tests run or in what is said of them.
const NODE_PLAIN: [&str; 6] = [
    "--test",
    "--test-concurrency",
    "--test-timeout",
    "--test-isolation",
    "--experimental-test-coverage",
    "--no-warnings",
];

/// With one of these before a file, node runs no test of it, or never ends.
const NODE_NONE: [&str; 13] = [
    "--help",
    "-h",
    "--version",
    "-v",
    "--v8-options",
    "--completion-bash",
    "--check",
    "-c",
    "--eval",
    "-e",
    "--print",
    "-p",
    "--watch",
];

/// `node --test …`. Its 0 is told only with no flag anywhere but [`NODE_PLAIN`]: with another (a
/// name typed wrong in `--test-name-pattern`, a module put in front) a file whose test is red ends
/// with 0 and is said to pass (afb95, 18992, tried on node 26). A 0 says that the files ran to
/// their end and none was red; one with no test in it counts as one that passed.
fn node(args: &[String]) -> Option<Run> {
    let at = args.iter().position(|a| a == "--test")?;
    let flag = |a: &str| a.starts_with('-');
    let plain = |a: &str| match a.split_once('=') {
        // `--test=false` runs the file as a script: its red tests may end with 0
        Some((n, _)) => n != "--test" && NODE_PLAIN.contains(&n),
        None => NODE_PLAIN.contains(&a),
    };
    // `node a.js --test`: the word is the script's own, unless the flag before it may take it
    let alone_is = ["--no-warnings", "--experimental-test-coverage"];
    let takes = |a: &str| flag(a) && !a.contains('=') && !alone_is.contains(&a);
    let script = (0..at).any(|i| !flag(&args[i]) && !(i > 0 && takes(&args[i - 1])));
    let mut own = args.iter().take_while(|a| flag(a));
    if script || own.any(|a| NODE_NONE.contains(&a.as_str())) {
        return None;
    }
    Some(Run {
        clear: args.iter().all(|a| !flag(a) || plain(a)),
        ..alone(Kind::Tests, args)
    })
}

/// `bash [flags] file …` or `bash -lc 'text'`.
fn shell(args: &[String], depth: usize) -> Option<Run> {
    let mut text = false;
    let mut i = 0;
    while let Some(a) = args.get(i).filter(|a| a.starts_with(['-', '+'])) {
        i += 1;
        if a.starts_with("--") {
            continue;
        }
        // `-n` reads it and runs nothing
        if a.contains('n') {
            return None;
        }
        text |= a.contains('c');
        if a.ends_with('o') {
            i += 1;
        }
    }
    let (first, rest) = args.get(i..)?.split_first()?;
    if text {
        let run = inside(&args[..i], read_at(first, false, depth + 1)?);
        // `-c '… "$1"' _ a`: the words the text is given (afb95 L1)
        return Some(Run {
            what: format!("{}{INSIDE}{}", run.what, rest.join(WORD)),
            ..run
        });
    }
    let shows = |a: &String| matches!(a.as_str(), "--list" | "--help" | "-h");
    (knives_file(first) && !rest.iter().any(shows)).then(|| alone(Kind::Knives, args))
}

/// `ssh [flags] host command…`; the far shell reads the words joined.
fn ssh(args: &[String], depth: usize) -> Option<Run> {
    const TAKES: &str = "BbcDEeFIiJLlmOopQRSWw";
    let mut clear = true;
    let mut host = false;
    let mut i = 0;
    loop {
        let a = args.get(i)?;
        if let Some(flags) = a.strip_prefix('-') {
            // the first that takes a value ends them: `-p22`, or the next word
            let at = flags.find(|c| TAKES.contains(c));
            let own = &flags[..at.unwrap_or(flags.len())];
            if own.contains(['N', 'G', 'V']) {
                return None;
            }
            // afb95 r3 N1: gone to the background, 0 at once
            clear &= !own.contains('f');
            i += if at.is_some_and(|n| n + 1 == flags.len()) {
                2
            } else {
                1
            };
        } else if host {
            break;
        } else {
            host = true;
            i += 1;
        }
    }
    let run = inside(&args[..i], read_at(&args[i..].join(" "), false, depth + 1)?);
    Some(Run {
        clear: run.clear && clear,
        ..run
    })
}

/// `line` without its colours (`ESC [ … m`): node puts them in front of its summary when told
/// to (`FORCE_COLOR`).
fn uncoloured(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("\u{1b}[") {
        out.push_str(before);
        let after = after.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        rest = after.strip_prefix('m').unwrap_or(after);
    }
    out.push_str(rest);
    out
}

/// Does what a test run printed say that not one test ran (afb95 r3 L1: a name typed wrong
/// ends with 0)? Only when it says so: some `test result:`, each of `0 passed` and `0 failed`,
/// no `running N tests`, and nothing of it left out. Node's says so with `pass 0` and `fail 0`,
/// whatever its `tests N`: those left out count there too.
pub fn none_ran(output: &str) -> bool {
    if output.contains("truncated") {
        return false;
    }
    let mut said = false;
    for line in output.lines().map(uncoloured) {
        let line = line.trim();
        if let Some((_, n)) = line.split_once("test result: ") {
            if !n.contains(" 0 passed; 0 failed;") {
                return false;
            }
            said = true;
        }
        let node = line.strip_prefix("\u{2139} ");
        let node = node.or_else(|| line.strip_prefix("# "));
        let node = node.and_then(|l| l.split_once(' '));
        if let Some((w @ ("pass" | "fail"), n)) = node {
            match n.parse::<u64>() {
                Ok(0) => said |= w == "pass",
                Ok(_) => return false,
                Err(_) => {}
            }
        }
        let n = line.strip_prefix("running ").and_then(|l| {
            let (n, rest) = l.split_once(' ')?;
            rest.starts_with("test").then(|| n.parse::<u64>().ok())?
        });
        if n.is_some_and(|n| n > 0) {
            return false;
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(command: &str) -> String {
        match read(command, false) {
            None => "none".to_owned(),
            Some(r) => format!("{}{}", r.kind.as_str(), if r.clear { "" } else { "?" }),
        }
    }

    fn all_are(want: &str, commands: &[&str]) {
        for c in commands {
            assert_eq!(word(c), want, "reason: command_read_wrong {c}");
        }
    }

    #[test]
    fn the_program_really_run_says_what_a_command_is() {
        all_are(
            "tests",
            &[
                "cargo test",
                "cargo test -p aibd",
                "cargo +1.90 test -p aibd -- a::b --nocapture",
                "cargo --locked test",
                "/opt/x/cargo t",
                "cargo nextest run -p aibd",
                "cargo test 2>&1",
                "cargo test > a.log 2>&1",
                "cargo test &> a.log",
                "cargo test < /dev/null",
                "A=1 B='x y' cargo test",
                "env -u X A=1 cargo test",
                "timeout 600 cargo test",
                "timeout -k 5 600 nice -n 5 cargo test",
                "time cargo test # all of it",
                "cargo test 'a | b; c && d'",
                "bash -lc 'cargo test'",
                "/bin/zsh -lc 'cargo test'",
                "bash -o pipefail -c \"cargo test 'a b'\"",
                "ssh -o BatchMode=yes -p22 -i k me@h cargo test",
                "ssh h 'cargo test -p aibd'",
                "pwsh -NoProfile -Command \"cargo test\"",
                "cmd /c cargo test",
                "cargo \\\n  test",
                "bash -c \"ssh h 'bash -lc \\\"cargo test\\\"'\"",
                "nohup cargo test",
                "caffeinate -dims cargo test -p b",
                "caffeinate -t 9 nice cargo test",
                "sudo -u bob A=1 cargo test",
                "command cargo test",
                "sh -c 'exec cargo test'",
                "stdbuf -oL cargo test",
                "env -C d cargo test",
                "arch -arm64 cargo test",
                "setsid cargo test",
            ],
        );
        all_are(
            "knives",
            &[
                "bash crates/aibd/knives/knives-a.sh",
                "./crates/aibd/knives/knives-a.sh X1",
                "sh -e knives-a.sh",
                "aib-knife --in-place crates/aibd/knives/knives-a.sh",
                "cargo run -p aib-knife -- crates/aibd/knives/knives-a.sh",
                "caffeinate -i bash knives-a.sh",
            ],
        );
        all_are(
            "none",
            &[
                "foo cargo test --no-run",
                "cargo test --no-run",
                "cargo test -- --list",
                "cargo test --help",
                "cargo nextest list",
                "cargo build",
                "cargo",
                "echo cargo test",
                "grep -rn \"cargo test\" .",
                "cat knives-a.sh",
                "shasum knives-a.sh",
                "bash -n knives-a.sh",
                "bash knives-a.sh --list",
                "aib-knife --verify-parse knives-a.sh",
                "aib-knife --restore knives-a.sh",
                "git commit -m 'cargo test'",
                "cargo test 'not closed",
                "ssh -N h",
                "ssh h",
                "command -v cargo test",
                "cargo run -p aib-knife -- --verify-parse knives-a.sh",
                "rg cargo test",
                "foo cargo build",
                "foo bash a.sh",
                "",
            ],
        );
    }

    /// What ended with 0 on node 26 with a red test in the file (afb95, 18992 12-13) is not told.
    #[test]
    fn a_run_of_nodes_tests_is_told_only_when_all_of_them_ran() {
        all_are(
            "tests",
            &[
                "node --test",
                "node --test red.js",
                "node --test a.js 'test/*.js' 2>&1",
                "node --test --test-timeout=500 --no-warnings a.js",
                "node --test --test-concurrency 1 a.js",
                "node --test-timeout 500 --test red.js",
                "node --no-warnings --test red.js",
                "/opt/homebrew/bin/node --test",
                "cd a && node --test",
                "A=1 node --test",
                "bash -lc 'node --test'",
            ],
        );
        all_are(
            "tests?",
            &[
                "node --test --test-name-pattern=zzz red.js",
                "node --test --test-name-pattern zzz red.js",
                "node --test --test-timeout 500 --test-name-pattern=zzz red.js",
                "node --test red.js --test-name-pattern=zzz",
                "node --test --test-timeout 500 --help",
                "node --test --test-skip-pattern=. red.js",
                "node --test --test-only red.js",
                "node --test --test-shard=2/9",
                "node --test --test-rerun-failures=a.json red.js",
                "node --test --test-reporter=dot",
                "node --test --test-reporter-destination=a.log",
                "node --test red.js --help",
                "node --env-file=.env --test red.js",
                "node --import ./bye.js --test red.js",
                "node --require ./bye.js --test red.js",
                "node -r ./bye.js --test red.js",
                "NODE_OPTIONS=--test-name-pattern=zzz node --test red.js",
                "NODE_TEST_CONTEXT=child-v8 node --test red.js",
                "env -u X NODE_OPTIONS=--test-only node --test red.js",
                "NODE_OPTIONS=--test-only bash -c 'node --test red.js'",
                "node --test --test=false red.js",
                "node --test && echo ok",
                "node --test | tail",
                "node --test; true",
                "node --test &",
                "! node --test",
                "echo \"$(node --test)\"",
                "xargs node --test",
            ],
        );
        all_are(
            "none",
            &[
                "node a.js --test",
                "node --no-warnings a.js --test",
                "node --import=./b.js a.js --test",
                "node --test=false red.js",
                "node --test --help",
                "node --test --watch",
                "node --test -v",
                "node -p 1 --test",
                "node --check a.js",
                "node a.js",
                "node",
                "echo node --test",
            ],
        );
        let win = read(r"C:\node\node.exe --test", true).map(|r| r.clear);
        assert_eq!(win, Some(true), "reason: node_exe_not_read");
    }

    #[test]
    fn a_code_that_may_be_anothers_is_not_told() {
        all_are(
            "tests?",
            &[
                "cargo test | tail",
                "cargo test |& tee a",
                "cargo test; echo done",
                "cargo test || true",
                "cargo test && echo ok",
                "cargo test &",
                "cargo test\necho ok",
                "! cargo test",
                "(cargo test)",
                "if cargo test; then echo ok; fi",
                "A=$(date) cargo test",
                "A=`date` cargo test",
                "cargo test <<< x",
                "cargo test > >(tee a)",
                "cd a; cargo test",
                "cd a && cargo test && echo ok",
                "cd a b && cargo test",
                "make x && cargo test",
                "ssh -f h cargo test",
                "ssh h 'cargo test | tail'",
                "bash -lc 'cargo test; true'",
                "cargo nextest run --no-tests=pass",
                "echo \"$(cargo test)\"",
                "echo `cargo  test`",
                "diff <(cargo test) want",
                "setsid -f cargo test",
                // a program not known here
                "foo -x cargo test -p a",
                "docker run x cargo +1.90 test",
                "foo cargo --locked test",
                "docker run --rm x sh -c 'cargo test'",
                "find . -name a -exec cargo test ;",
                "xargs cargo nextest run",
                r"C:\Windows\powershell.exe -File x cargo test | tail",
            ],
        );
        all_are(
            "knives?",
            &["docker run x bash knives-a.sh", "foo bash -e knives-a.sh 1"],
        );
        // codex's shell on Windows, its path in no quotes
        let shell = r"C:\Windows\System32\powershell.exe -NoProfile -Command 'cargo test'";
        assert_eq!(word(shell), "tests", "reason: windows_shell_not_read");
    }

    /// 18992 on dd2055918 M1: where the output goes is not what is run; all else is.
    #[test]
    fn one_run_again_into_a_file_is_the_same_command() {
        let what = |c: &str| read(c, false).map(|r| r.what);
        for (a, b) in [
            ("cargo test -p a", "cargo test -p a > a.log 2>&1"),
            ("cargo test -p a 2>&1", "cargo  test -p a &> '/x y/a.log'"),
            ("bash -lc 'cargo test'", "bash -lc 'cargo test > a.log'"),
            ("cd a && cargo test", "cd a && cargo test > a.log"),
            ("ssh h cargo test", "ssh h 'cargo test > a.log'"),
        ] {
            assert_eq!(what(a), what(b), "reason: another_command {b}");
        }
        let all = [
            "cargo test -p a",
            "cargo test -p b",
            "cargo test -p 'a b'",
            "cargo test -p a b",
            "A=1 cargo test -p a",
            "cd a && cargo test -p a",
            "cd b && cargo test -p a",
            "ssh h cargo test -p a",
            "ssh g cargo test -p a",
            "cargo test -p a | tail",
            "cargo test -p a | head",
            "a/knives-a.sh",
            "b/knives-a.sh",
            "bash a/knives-a.sh",
            "bash b/knives-a.sh",
            "bash -c 'cargo test -p \"$1\"' _ a",
            "bash -c 'cargo test -p \"$1\"' _ b",
        ];
        for (n, a) in all.iter().enumerate() {
            for b in &all[n + 1..] {
                assert_ne!(what(a), what(b), "reason: taken_as_one {a} {b}");
            }
        }
    }

    /// 18992 r3 L2: into the tree and then the test alone, at any depth
    #[test]
    fn into_a_folder_and_then_one_test_is_that_tests_code() {
        all_are(
            "tests",
            &[
                "cd a && cargo test",
                "cd '/x y/z' && A=1 cargo test -p b",
                "bash -lc 'cd a && cargo test'",
                "ssh h 'cd a && timeout 9 cargo test'",
            ],
        );
        all_are("knives", &["cd a && bash crates/aibd/knives/knives-a.sh"]);
    }

    #[test]
    fn a_command_is_read_three_texts_deep_and_no_deeper() {
        let mut c = "cargo test".to_owned();
        for n in 1..=4 {
            c = format!("ssh h{n} {c}");
            let want = if n <= DEPTH { "tests" } else { "none" };
            assert_eq!(word(&c), want, "reason: depth {n}");
        }
    }

    #[test]
    fn a_windows_path_is_read_in_a_windows_shells_text() {
        let c = r"C:\Users\x\.cargo\bin\cargo.exe test";
        let run = read(c, true);
        assert_eq!(run.map(|r| (r.kind, r.clear)), Some((Kind::Tests, true)));
        assert_eq!(read("& cargo test", true).map(|r| r.clear), Some(false));
    }

    #[test]
    fn a_test_run_that_ran_no_test_is_told_by_what_it_printed() {
        let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 9 filtered out";
        assert!(none_ran(none), "reason: none_taken_as_a_run");
        assert!(none_ran(&format!("{none}\n{none}")));
        let some = "running 2 tests\ntest result: ok. 2 passed; 0 failed; 0 ignored";
        let both = format!("{none}\n{some}\n{none}");
        assert!(!none_ran(&both), "reason: some_taken_as_none");
        assert!(!none_ran(&format!("running 9 tests\n{none}")));
        let cut = format!("[99 lines truncated]\n{none}");
        assert!(!none_ran(&cut), "reason: cut_output_told");
        assert!(!none_ran("10 passed"), "reason: not_said");
        assert!(!none_ran("test result: ok. 10 passed; 0 failed;"));
        assert!(!none_ran(""));
        // node: nothing found; all of it skipped or put off; one that passed
        for (tests, pass, fail, none) in [
            (0, 0, 0, true),
            (2, 0, 0, true),
            (2, 1, 0, false),
            (1, 0, 1, false),
        ] {
            for sign in ["\u{2139}", "#"] {
                let said = [("tests", tests), ("pass", pass), ("fail", fail)];
                let said = said.map(|(w, n)| format!("{sign} {w} {n}\n"));
                let out = said.concat();
                assert_eq!(none_ran(&out), none, "reason: node_told_wrong {out}");
                // beside cargo's that ran some
                let both = format!("{some}\n{out}");
                assert!(!none_ran(&both), "reason: some_taken_as_none");
                // FORCE_COLOR: node 26 colours each line of it
                let lines = out.lines().map(|l| format!("\u{1b}[34m{l}\u{1b}[39m\n"));
                let out: String = lines.collect();
                assert_eq!(none_ran(&out), none, "reason: colours_not_read {out}");
            }
        }
        assert!(!none_ran("# pass all of it\n# tests 0"), "reason: not_said");
    }

    #[test]
    fn a_kind_is_its_word() {
        for k in [Kind::Tests, Kind::Knives] {
            assert_eq!(Kind::of_word(k.as_str()), Some(k));
        }
        assert_eq!(Kind::of_word("x"), None);
    }
}
