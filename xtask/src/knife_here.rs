//! Which lines of a knife file bash runs on a given system (DESIGN-knife-count-18992-1213 r3 §4):
//! `if [ "$(uname -s)" = X ]` and `case "$(uname -s)" in X | Y)` are read for the system asked for,
//! not the one this program runs on. What decides any other `if`, `case` or loop is not in the
//! file: a knife inside one is an error, never a guess; one with no knife in it is passed over.
//!
//! Written apart from `aib_knife::read_sh` on purpose: the two counts are held against each other.

use crate::knife_anchors::{controls_in, heads, knives_os, lf, logical_lines, scan_text, Head};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "aib-xtask knife-count list --os linux|macos|windows [--root DIR]";

/// A system by what its `uname -s` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Macos,
    Windows,
}

impl Os {
    pub fn parse(s: &str) -> Option<Os> {
        match s {
            "linux" => Some(Os::Linux),
            "macos" => Some(Os::Macos),
            "windows" => Some(Os::Windows),
            _ => None,
        }
    }

    /// Whether `uname -s` says `name` here; `None`: a name this reader does not tell apart (Git
    /// Bash's own has its version in it).
    fn says(self, name: &str) -> Option<bool> {
        match name {
            "Linux" => Some(self == Os::Linux),
            "Darwin" => Some(self == Os::Macos),
            _ => None,
        }
    }

    /// Whether a knife file of header `os=` is run here at all.
    pub fn takes(self, header: &str) -> bool {
        match header {
            "any" => true,
            "unix" => self != Os::Windows,
            "linux" => self == Os::Linux,
            "macos" => self == Os::Macos,
            "windows" => self == Os::Windows,
            _ => false,
        }
    }
}

/// What a knife file does on one system.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Here {
    pub knives: usize,
    pub controls: usize,
    /// It leaves on this system before its first knife (`SKIP`).
    pub left: bool,
    /// `file:line: why`: not read, so the counts are not to be believed.
    pub unread: Vec<String>,
}

/// An open block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    /// On the system: whether the lines now read are run; the word that closes it.
    Asked { runs: bool, end: &'static str },
    /// Decided by something not in the file.
    Other { end: &'static str },
}

/// `if [ "$(uname -s)" = X ]; then REST` / `case "$(uname -s)" in X | Y)REST`: whether the first arm is
/// run, the word that closes it, REST. `Err` = it asks the system in a way not read.
fn asked(t: &str, os: Os) -> Option<Result<(bool, &'static str, &str), String>> {
    let not_read = || Some(Err("asks uname in a way not read".to_owned()));
    if let Some(r) = t.strip_prefix(r#"if [ "$(uname -s)" "#) {
        let Some((cond, rest)) = r.split_once(" ]; then") else {
            return not_read();
        };
        let (same, name) = match cond.split_once(' ') {
            Some(("=", x)) => (true, x),
            Some(("!=", x)) => (false, x),
            _ => return not_read(),
        };
        return match os.says(name.trim_matches('"')) {
            Some(is) => Some(Ok((is == same, "fi", rest))),
            None => not_read(),
        };
    }
    if let Some(r) = t.strip_prefix(r#"case "$(uname -s)" in "#) {
        let Some((arm, rest)) = r.split_once(')') else {
            return not_read();
        };
        let says: Option<Vec<bool>> = arm.split('|').map(|n| os.says(n.trim())).collect();
        return match says {
            Some(s) => Some(Ok((s.contains(&true), "esac", rest))),
            None => not_read(),
        };
    }
    None
}

/// A line that does not split into words (`$(...)`): what opens or closes a block, and an `exit`.
fn rough(t: &str) -> Vec<Head> {
    let word = |w: &str| Head::Word(w.to_owned());
    let all: Vec<&str> = t
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|w| !w.is_empty())
        .collect();
    let mut out: Vec<Head> = all.first().map(|w| word(w)).into_iter().collect();
    let more = all.get(1..).unwrap_or_default();
    if more.contains(&"exit") {
        out.extend([Head::Chain, word("exit")]);
    }
    out.extend(more.last().filter(|w| CLOSES.contains(w)).map(|w| word(w)));
    out
}

/// A quote that is open: `'`, `$'` or `"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    Plain,
    Ansi,
    Double,
}

/// Where the text after the closing quote begins, when `q` is open at the start of `line`.
fn closed_at(q: Quote, line: &str) -> Option<usize> {
    let mut all = line.char_indices();
    while let Some((i, c)) = all.next() {
        match (q, c) {
            (Quote::Ansi | Quote::Double, '\\') => {
                all.next();
            }
            (Quote::Plain | Quote::Ansi, '\'') | (Quote::Double, '"') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// The quote still open at the end of `line`, which starts outside one. A comment opens none.
fn left_open(line: &str) -> Option<Quote> {
    let mut rest = line;
    loop {
        let mut all = rest.char_indices();
        let mut last = ' ';
        let (q, at) = loop {
            let (i, c) = all.next()?;
            match c {
                '\\' => {
                    all.next();
                }
                '#' if last.is_whitespace() => return None,
                '\'' if last == '$' => break (Quote::Ansi, i + 1),
                '\'' => break (Quote::Plain, i + 1),
                '"' => break (Quote::Double, i + 1),
                _ => {}
            }
            last = c;
        };
        let inside = rest.get(at..)?;
        match closed_at(q, inside) {
            Some(end) => rest = inside.get(end..)?,
            None => return Some(q),
        }
        // what stands right after a quote goes on with its word: a `#` there is no comment
        if let Some(more) = rest.strip_prefix('#') {
            rest = more;
        }
    }
}

/// Whether every `exit` on the line says a number that is not 0: the file is red then whatever its
/// count, so the knives after it are not lost without a word.
fn ends_red(t: &str) -> bool {
    let red = |n: &str| n.parse::<u8>().is_ok_and(|n| n > 0);
    let mut words = t
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|w| !w.is_empty());
    while let Some(w) = words.next() {
        if w == "exit" && !words.next().is_some_and(red) {
            return false;
        }
    }
    true
}

const OPENS: [(&str, &str); 6] = [
    ("if", "fi"),
    ("case", "esac"),
    ("for", "done"),
    ("while", "done"),
    ("until", "done"),
    ("select", "done"),
];
const CLOSES: [&str; 3] = ["fi", "esac", "done"];

/// What a line that runs one knife starts with: `python3 -I scripts/knife.py …`, or the same call
/// by the Rust program.
const KNIFE_PROGRAMS: [&str; 2] = ["python3", "aib-knife"];

/// Follows the blocks of a knife file, line by line.
struct Reader {
    os: Os,
    blocks: Vec<Block>,
    /// Functions the file defines: a line that starts with one, or with one of [`KNIFE_PROGRAMS`],
    /// runs it for sure.
    funcs: BTreeSet<String>,
    /// Those that run a knife.
    knives: BTreeSet<String>,
    /// How many times a line calls one of them, by line.
    calls: Vec<(usize, usize)>,
    /// The first line that may end the file, decided by something not in it.
    may_end: Option<usize>,
    ended: bool,
}

impl Reader {
    /// Whether the lines now read are run, and whether the file itself says so.
    fn now(&self) -> (bool, bool) {
        let runs = |b: &Block| !matches!(b, Block::Asked { runs: false, .. });
        let sure = |b: &Block| matches!(b, Block::Asked { .. });
        (self.blocks.iter().all(runs), self.blocks.iter().all(sure))
    }

    /// Reads one logical line; whether a knife on it is run, as the file itself says. `Err`: from
    /// here on it is not known which lines are run.
    fn line(&mut self, n: usize, line: &str) -> Result<bool, String> {
        let before = self.now();
        let mut t = line.trim();
        let on_uname = match asked(t, self.os) {
            Some(Ok((runs, end, rest))) => {
                self.blocks.push(Block::Asked { runs, end });
                t = rest.trim();
                true
            }
            Some(Err(why)) => return Err(why),
            None => false,
        };
        let (def, heads) = heads(t).unwrap_or_else(|_| (None, rough(t)));
        let is_def = def.is_some();
        let calls = heads
            .iter()
            .filter(|h| matches!(h, Head::Word(w) if self.knives.contains(w)))
            .count();
        if let Some(name) = def {
            if calls > 0 || t.contains("scripts/knife.py") {
                self.knives.insert(name.clone());
            }
            self.funcs.insert(name);
        } else if before.0 && calls > 0 {
            self.calls.push((n, calls));
        }
        let first = match heads.first() {
            Some(Head::Word(w)) => w.clone(),
            _ => String::new(),
        };
        let (mut opened, mut chained) = (false, false);
        for (i, h) in heads.iter().enumerate() {
            let w = match h {
                Head::Word(w) => w.as_str(),
                Head::Chain => {
                    chained = true;
                    continue;
                }
                Head::Arm => {
                    let closes = heads.get(i + 1) == Some(&Head::Word("esac".to_owned()));
                    if !closes && matches!(self.blocks.last(), Some(Block::Asked { .. })) {
                        return Err("a second arm on uname is not read".into());
                    }
                    continue;
                }
            };
            if let Some((_, end)) = OPENS.iter().find(|(o, _)| *o == w) {
                self.blocks.push(Block::Other { end });
                opened = true;
            } else if CLOSES.contains(&w) {
                let end = match self.blocks.pop() {
                    Some(Block::Asked { end, .. } | Block::Other { end }) => end,
                    None => "",
                };
                if end != w {
                    return Err(format!("`{w}` closes no block that is open"));
                }
            } else if w == "else" || w == "elif" {
                if let Some(Block::Asked { runs, .. }) = self.blocks.last_mut() {
                    if w == "elif" {
                        return Err("an elif on uname is not read".into());
                    }
                    *runs = !*runs;
                }
            } else if w == "exit" && !is_def && self.now().0 {
                if self.now().1 && !chained {
                    self.ended = true;
                    break;
                }
                if !ends_red(t) {
                    self.may_end.get_or_insert(n);
                }
            }
        }
        let starts = KNIFE_PROGRAMS.contains(&first.as_str()) || self.funcs.contains(&first);
        Ok(before.1 && !on_uname && !opened && (!chained || starts))
    }
}

/// The knives and controls of `text` that bash runs on `os`. `name` stands in what is said.
pub fn here(name: &str, text: &str, os: Os) -> Here {
    let mut out = Here::default();
    let mut r = Reader {
        os,
        blocks: Vec::new(),
        funcs: BTreeSet::new(),
        knives: BTreeSet::new(),
        calls: Vec::new(),
        may_end: None,
        ended: false,
    };
    // the lines that are run, the others empty: the numbers stay
    let mut run = vec![String::new(); text.lines().count()];
    let mut unsure = BTreeSet::new();
    let mut quote = None;
    for (n, line) in logical_lines(text) {
        // the lines of a word that goes on over them (a small python program) are no commands; what
        // stands after its quote is
        let rest = match quote {
            None => line.as_str(),
            Some(q) => {
                if let (true, Some(l)) = (r.now().0, run.get_mut(n - 1)) {
                    l.clone_from(&line);
                }
                let Some(after) = closed_at(q, &line).and_then(|i| line.get(i..)) else {
                    continue;
                };
                quote = None;
                after
            }
        };
        let t = rest.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        quote = left_open(rest);
        let runs = r.now().0;
        match r.line(n, rest) {
            Err(why) => {
                out.unread.push(format!("{name}:{n}: {why}"));
                return out;
            }
            Ok(sure) if runs => {
                if !sure {
                    unsure.insert(n);
                    // a function's own body: its calls are on other lines
                    if t.contains("() {") && t.contains("scripts/knife.py") {
                        out.unread.push(format!(
                            "{name}:{n}: a function that may run no knife, or many"
                        ));
                    }
                }
                if let Some(l) = run.get_mut(n - 1) {
                    l.clone_from(&line);
                }
            }
            Ok(_) => {}
        }
        if r.ended {
            break;
        }
    }
    if !r.ended && quote.is_some() {
        out.unread
            .push(format!("{name}: the file ends inside a quoted word"));
    }
    if !r.ended && !r.blocks.is_empty() {
        out.unread
            .push(format!("{name}: the file ends inside a block"));
    }
    let run = run.join("\n");
    let scan = scan_text(name, &run);
    out.unread.extend(scan.unresolved);
    for k in &scan.knives {
        let n = k.at.rsplit_once(':').and_then(|(_, n)| n.parse().ok());
        let n: usize = n.unwrap_or_default();
        if unsure.contains(&n) {
            out.unread.push(format!(
                "{}: a knife only run when something not in the file says so",
                k.at
            ));
        } else if r.may_end.is_some_and(|e| e < n) {
            out.unread.push(format!(
                "{}: a knife after a line that may end the file",
                k.at
            ));
        }
    }
    for (n, calls) in r.calls {
        let here = format!("{name}:{n}");
        if scan.knives.iter().filter(|k| k.at == here).count() < calls {
            out.unread
                .push(format!("{here}: a call of a knife that is not read as one"));
        }
    }
    out.knives = scan.knives.len();
    out.controls = controls_in(&run);
    out.left = r.ended && out.knives == 0;
    out
}

/// `crates/*/knives/*.sh` under `root` in byte order: (path from the root with `/`, text).
fn crate_files(root: &Path) -> Result<Vec<(String, String)>, String> {
    let dir = |p: PathBuf| -> Result<Vec<PathBuf>, String> {
        let rd = std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        rd.map(|e| {
            e.map(|e| e.path())
                .map_err(|e| format!("{}: {e}", p.display()))
        })
        .collect()
    };
    let mut out = Vec::new();
    for c in dir(root.join("crates"))? {
        let knives = c.join("knives");
        if !knives.is_dir() {
            continue;
        }
        for f in dir(knives)? {
            if f.extension().is_some_and(|x| x == "sh") {
                let rel = f.strip_prefix(root).unwrap_or(&f).display().to_string();
                let t = std::fs::read_to_string(&f).map_err(|e| format!("{rel}: {e}"))?;
                out.push((rel.replace('\\', "/"), lf(&t)));
            }
        }
    }
    if out.is_empty() {
        return Err("no crates/*/knives/*.sh (the scan is broken, not clean)".into());
    }
    out.sort();
    Ok(out)
}

/// `knife-count list --os OS [--root DIR]`: each crate knife file that system runs, with how many
/// knives and controls. rc 0; 1 a file is not read; 2 a bad call or nothing to read.
pub fn run(args: &[String]) -> u8 {
    let (mut os, mut root) = (None, PathBuf::from("."));
    let mut it = args.iter().map(String::as_str);
    let mut good = it.next() == Some("list");
    while let Some(a) = it.next() {
        match (a, it.next()) {
            ("--os", Some(v)) => os = Os::parse(v),
            ("--root", Some(v)) => root = PathBuf::from(v),
            _ => good = false,
        }
    }
    let (true, Some(os)) = (good, os) else {
        eprintln!("usage: {USAGE}");
        return 2;
    };
    let files = match crate_files(&root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("knife-count: {e}");
            return 2;
        }
    };
    let (mut n, mut knives, mut unread) = (0, 0, 0);
    for (f, t) in files.iter().filter(|(_, t)| os.takes(&knives_os(t))) {
        let h = here(f, t, os);
        n += 1;
        knives += h.knives;
        unread += h.unread.len();
        println!("{f}\tknives={}\tcontrols={}", h.knives, h.controls);
        for u in &h.unread {
            println!("UNREAD  {u}");
        }
    }
    println!("knife-count: os={os:?} files={n} knives={knives} unread={unread}");
    u8::from(unread > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: &str = "k() { python3 -I scripts/knife.py a.rs \"$1\" \"$2\" --expect-fail \"$3\" -- cargo test \"$3\"; }";
    const ALL: [Os; 3] = [Os::Linux, Os::Macos, Os::Windows];

    /// How many knives each of [`ALL`] runs, `None` where the file is not read.
    fn on_each(lines: &str) -> [Option<usize>; 3] {
        ALL.map(|os| {
            let h = here("k.sh", &format!("set -eu\n{K}\n{lines}"), os);
            h.unread.is_empty().then_some(h.knives)
        })
    }

    #[test]
    fn uname_is_the_one_asked_for() {
        let two = "then\nk a b c\nelse\nk a b c\nk a b c\nfi\n";
        let mac = format!("if [ \"$(uname -s)\" = Darwin ]; {two}k d e f\n");
        assert_eq!(on_each(&mac), [Some(3), Some(2), Some(3)], "is");
        let not = format!("if [ \"$(uname -s)\" != Darwin ]; {two}");
        assert_eq!(on_each(&not), [Some(1), Some(2), Some(1)], "is_not");
        let leaves =
            "k a b c\nif [ \"$(uname -s)\" != Linux ]; then echo \"SKIP\"; exit 0; fi\nk d e f\n";
        assert_eq!(on_each(leaves), [Some(2), Some(1), Some(1)], "leaves");
        let first = leaves.trim_start_matches("k a b c\n");
        let left = ALL.map(|os| here("k.sh", &format!("{K}\n{first}"), os).left);
        assert_eq!(left, [false, true, true], "leaves_before_the_first");
        let arm = "case \"$(uname -s)\" in Darwin | Linux)\nk a b c\n;; esac\nk d e f\n";
        assert_eq!(on_each(arm), [Some(2), Some(2), Some(1)], "case");
    }

    #[test]
    fn what_asks_uname_another_way_is_not_guessed() {
        for lines in [
            "if [ \"$(uname -s)\" = MINGW ]; then\nk a b c\nfi\n",
            "if [ \"$(uname -s)\" = Linux ] || true; then\nk a b c\nfi\n",
            "case \"$(uname -s)\" in MINGW*)\nk a b c\n;; esac\n",
            "case \"$(uname -s)\" in Linux)\nk a b c\n;;\nDarwin)\nk a b c\n;; esac\n",
            "if [ \"$(uname -s)\" = Linux ]; then\nk a b c\nelif true; then\nk a b c\nfi\n",
            "if [ \"$(uname -s)\" = Linux ]; then\nk a b c\n",
        ] {
            assert_eq!(on_each(lines), [None; 3], "guessed {lines}");
        }
    }

    #[test]
    fn a_knife_in_a_block_nobody_can_read_is_said() {
        for lines in [
            "for f in a b; do k $f b c; done\n",
            "for f in a b; do\nk a b c\ndone\n",
            "while read -r f; do\nk a b c\ndone < list\n",
            "if [ -n \"$X\" ]; then\nk a b c\nfi\n",
            "if [ -n \"$(cat x)\" ]; then\nk a b c\nfi\n",
            "[ -n \"$X\" ] && k a b c\n",
            "[ -n \"$X\" ] || exit 0\nk a b c\n",
            "[ -n \"$X\" ] || exit \"$rc\"\nk a b c\n",
            "[ -n \"$X\" ] || { echo exit 1; exit; }\nk a b c\n",
            "if [ -n \"$X\" ]; then exit 0; fi\nk a b c\n",
            "if [ -z \"$(cat x)\" ]; then exit 0; fi\nk a b c\n",
            "m() { for f in a b; do python3 -I scripts/knife.py a.rs x y --expect-fail t -- cargo test; done; }\nm\n",
        ] {
            assert_eq!(on_each(lines), [None; 3], "reason: read {lines}");
        }
    }

    /// A knife with something after it on its line is run for sure, whichever program runs it.
    #[test]
    fn a_line_that_starts_with_either_knife_program_is_run() {
        let rest = "scripts/knife.py a.rs x y --expect-fail t -- cargo test || exit 1";
        for (program, want) in [
            ("python3 -I", Some(1)),
            ("aib-knife", Some(1)),
            ("no", None),
        ] {
            let got = on_each(&format!("{program} {rest}\n"));
            assert_eq!(got, [want; 3], "reason: program {program}");
        }
    }

    /// A word over more lines (scripts/knives-errorcode.sh has small python programs): its lines
    /// open no block and end nothing; what comes after it is read again.
    #[test]
    fn the_lines_of_a_quoted_word_are_no_commands() {
        for lines in [
            "X=$(python3 -I -c '\nif not a or not b:\n    exit 0\nfor x in y' \"$1\")\nk a b c\n",
            "echo \"one\nif two\nexit 0\"\nk a b c # it's\n",
            "echo $'it\\'s\nif so'\nk 'a#b' b c\n",
        ] {
            assert_eq!(on_each(lines), [Some(1); 3], "reason: text_read {lines}");
        }
        // after the closing quote there are commands again, and a quote never closed is said
        let after = "echo 'one\ntwo'; if [ -n \"$X\" ]; then\nk a b c\nfi\n";
        assert_eq!(on_each(after), [None; 3], "reason: after_it_not_read");
        let leaves = "echo 'one\ntwo'; exit 0\nk a b c\n";
        assert_eq!(on_each(leaves), [Some(0); 3], "reason: exit_after_it");
        let open = "k a b c\necho 'one\nk a b c\n";
        assert_eq!(on_each(open), [None; 3], "reason: open_not_said");
    }

    /// What ends the file red is no quiet loss of the knives after it.
    #[test]
    fn a_file_that_ends_red_loses_nothing_quietly() {
        for lines in [
            "cd \"$(git rev-parse --show-toplevel)\" || exit 2\nk a b c\n",
            "if [ -n \"$X\" ]; then echo \"x\" >&2; exit 1; fi\nk a b c\n",
        ] {
            assert_eq!(on_each(lines), [Some(1); 3], "reason: not_read {lines}");
        }
    }

    #[test]
    fn a_block_with_no_knife_in_it_is_passed_over() {
        let ends = "if [ -n \"$KNIFE_MISS\" ]; then echo \"x: ${#KNIFE_MISS}\" >&2; exit 1; fi\n[ -z \"${KNIFE_MISS}\" ] || { echo \"x\" >&2; exit 1; }\n";
        for (lines, n, why) in [
            (format!("k a b c\n{ends}"), 1, "ends"),
            (
                "for f in a b; do echo \"$f\"; done\nk a b c\n".into(),
                1,
                "loop",
            ),
            (
                "if [ -n \"$(cat x)\" ]; then echo y; fi\nk a b c\n".into(),
                1,
                "rough",
            ),
            (
                "k a b c || X=1\nk 'for x in y {' 'if a; then' c\n".into(),
                2,
                "words",
            ),
            (
                "die() { echo no; exit 1; }\nk a b c\n".into(),
                1,
                "function",
            ),
            ("k a b c\nexit 0\nk a b c\n".into(), 1, "exit"),
            ("# for f in a; do\nk a b c # if x\n".into(), 1, "comment"),
        ] {
            assert_eq!(on_each(&lines), [Some(n); 3], "reason: {why}");
        }
        let control = "cargo run -q --locked -p aib-xtask -- knife-control --name X0 --mark a.rs '// m' --run 'test a=1' -- true\n";
        let h = here("k.sh", control, Os::Linux);
        assert_eq!((h.knives, h.controls, h.unread.len()), (0, 1, 0));
    }

    /// Every crate knife file reads on each system that runs it, and on this one `aib-knife` counts
    /// the same in each file `run-knives.sh` gives it.
    #[test]
    fn the_repo_knife_files_read_and_both_readers_count_the_same() {
        use aib_knife::read_sh::{parse_sh, ShItem};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let files = crate_files(&root).unwrap();
        let this = match std::env::consts::OS {
            "macos" => Os::Macos,
            "windows" => Os::Windows,
            _ => Os::Linux,
        };
        let (mut wrong, mut compared) = (Vec::new(), 0);
        for (f, t) in &files {
            for os in ALL.into_iter().filter(|os| os.takes(&knives_os(t))) {
                let h = here(f, t, os);
                wrong.extend(h.unread.iter().map(|u| format!("{os:?} {u}")));
                let ours = matches!(
                    crate::knife_anchors::knives_job(t).as_deref(),
                    Ok("rust" | "rust-windows")
                );
                if os != this || !ours {
                    continue;
                }
                compared += 1;
                let (mut knives, mut controls) = (0, 0);
                for i in parse_sh(t) {
                    match i {
                        ShItem::Knife(_) => knives += 1,
                        ShItem::Control { .. } => controls += 1,
                        ShItem::EndsHere { .. } => {}
                        other => wrong.push(format!("{f}: aib-knife does not read {other:?}")),
                    }
                }
                if (knives, controls) != (h.knives, h.controls) {
                    wrong.push(format!(
                        "{f}: aib-knife {knives}+{controls}, here {}+{}",
                        h.knives, h.controls
                    ));
                }
            }
        }
        assert!(compared > 0, "reason: nothing_compared");
        assert!(
            wrong.is_empty(),
            "reason: not_the_same\n{}",
            wrong.join("\n")
        );
    }
}
