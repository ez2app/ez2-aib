//! What a command a seat ran is, read before anything of it is masked (2.1.5 做法 r3 §1): a run
//! of the tests, a run of a knives script, or neither, and whether the exit code heard is that
//! run's own. The program really run is looked at, not the words in the text:
//! `echo cargo test` runs no test.
//!
//! Read as a POSIX shell splits it (or PowerShell / cmd, whose `\` is only a letter). What does
//! not split, or is wrapped more than [`DEPTH`] deep, is neither. It catches a test not run, or
//! red; not a writer set on fooling it.

use alloc::borrow::ToOwned;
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

/// A run of tests or knives, and whether its exit code is the one heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub kind: Kind,
    pub clear: bool,
}

/// What `command` runs; `windows`: PowerShell's or cmd's text, not a POSIX shell's.
pub fn read(command: &str, windows: bool) -> Option<Run> {
    read_at(command, windows, 0)
}

fn read_at(command: &str, windows: bool, depth: usize) -> Option<Run> {
    if depth > DEPTH {
        return None;
    }
    let lexed = lex(command.trim(), windows)?;
    let parts = &lexed.parts;
    let of = |words: &[String]| simple(words, depth);
    match parts.as_slice() {
        [one] if lexed.between.is_empty() => {
            let run = of(one)?;
            Some(Run {
                clear: run.clear && !lexed.tricky,
                ..run
            })
        }
        // 18992 r3 L2: `cd tree && cargo test`: 0 is both, and any other code is taken as red
        [cd, then] if lexed.between == ["&&"] && cd.len() == 2 && cd[0] == "cd" => {
            let run = of(then)?;
            Some(Run {
                clear: run.clear && !lexed.tricky,
                ..run
            })
        }
        // another program's code may be the one heard
        all => all.iter().find_map(|p| of(p)).map(|run| Run {
            clear: false,
            ..run
        }),
    }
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

/// What one command runs; what only goes before it (`env`, `timeout`, `nice`, `time`) is taken
/// off.
fn simple(words: &[String], depth: usize) -> Option<Run> {
    let mut left = words;
    let mut clear = true;
    loop {
        let (first, rest) = left.split_first()?;
        let name = program(first);
        left = match name.as_str() {
            _ if assigns(first) => rest,
            "env" => after_flags(rest, &["-u"]),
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
                return Some(Run {
                    clear: run.clear && clear,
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

fn run_of(name: &str, args: &[String], depth: usize) -> Option<Run> {
    let has = |all: &[&str]| args.iter().any(|a| all.contains(&a.as_str()));
    let knives = |args: &[String]| args.iter().any(|a| knives_file(a));
    let whole = |kind| Some(Run { kind, clear: true });
    match name {
        "cargo" => cargo(args),
        "bash" | "sh" | "zsh" | "dash" | "ksh" => shell(args, depth),
        "ssh" => ssh(args, depth),
        "powershell" | "pwsh" => {
            let at = args.iter().position(|a| {
                let a = a.to_ascii_lowercase();
                a == "-command" || a == "-c"
            })?;
            read_at(&args[at + 1..].join(" "), true, depth + 1)
        }
        "cmd" => {
            let at = args
                .iter()
                .position(|a| a.trim_start_matches('/').eq_ignore_ascii_case("c"))?;
            read_at(&args[at + 1..].join(" "), true, depth + 1)
        }
        // afb95 r3 L4: the knives' own runner; these two run none
        "aib-knife" if knives(args) && !has(&["--verify-parse", "--restore", "--help", "-h"]) => {
            whole(Kind::Knives)
        }
        n if knives_file(n) && !has(&["--list", "--help", "-h"]) => whole(Kind::Knives),
        _ => None,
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
        kind: Kind::Tests,
        // nextest told that no test at all is no failure
        clear: !rest.iter().any(|a| a.starts_with("--no-tests")),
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
        return read_at(first, false, depth + 1);
    }
    let shows = |a: &String| matches!(a.as_str(), "--list" | "--help" | "-h");
    (knives_file(first) && !rest.iter().any(shows)).then_some(Run {
        kind: Kind::Knives,
        clear: true,
    })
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
    let run = read_at(&args[i..].join(" "), false, depth + 1)?;
    Some(Run {
        clear: run.clear && clear,
        ..run
    })
}

/// Does what a test run printed say that not one test ran (afb95 r3 L1: a name typed wrong
/// ends with 0)? Only when it says so: some `test result:`, each of `0 passed` and `0 failed`,
/// no `running N tests`, and nothing of it left out.
pub fn none_ran(output: &str) -> bool {
    if output.contains("truncated") {
        return false;
    }
    let mut said = false;
    for line in output.lines().map(str::trim) {
        if let Some((_, n)) = line.split_once("test result: ") {
            if !n.contains(" 0 passed; 0 failed;") {
                return false;
            }
            said = true;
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
    use alloc::format;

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
            ],
        );
        all_are(
            "knives",
            &[
                "bash crates/aibd/knives/knives-a.sh",
                "./crates/aibd/knives/knives-a.sh X1",
                "sh -e knives-a.sh",
                "aib-knife --in-place crates/aibd/knives/knives-a.sh",
            ],
        );
        all_are(
            "none",
            &[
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
                "echo \"$(cargo test)\"",
                "ssh -N h",
                "ssh h",
                "",
            ],
        );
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
            ],
        );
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
    }

    #[test]
    fn a_kind_is_its_word() {
        for k in [Kind::Tests, Kind::Knives] {
            assert_eq!(Kind::of_word(k.as_str()), Some(k));
        }
        assert_eq!(Kind::of_word("x"), None);
    }
}
