//! Node: how a file is started with the recorder in it, and what its own report says.

use crate::ledger::{Cells, Fail};
use aib_sys::run_group::run_with_timeout;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The recorder. It only writes down; everything is judged in Rust.
pub const HOOK: &str = include_str!("../hook/record.cjs");

/// What a Node says about itself: its version, and the zone and offsets it works with.
pub const PROBE: &str = "const o=m=>-new Date(2026,m,1).getTimezoneOffset();console.log(JSON.stringify(\
     {node:process.version,parts:Object.values(process.versions).join(),zone:String(Intl.DateTimeFormat().resolvedOptions().timeZone),jan:o(0),jul:o(6),\
     cores:require('os').cpus().length,umask:process.umask(),uid:process.getuid?[process.getuid(),process.getgid(),...process.getgroups()].join():0,host:require('os').hostname(),\
     os:process.platform+' '+process.arch+' '+require('os').release(),\
     hooks:typeof require('module').registerHooks==='function'}))";

/// Asks a Node for everything a test can call in it: `module: name Class#name …`, a line a module.
/// Run beside the tests, never in one.
const NAMES: &str = r"(() => {
const seen = new Map();
const note = (m, n) => { if (!seen.has(m)) seen.set(m, new Set()); seen.get(m).add(n); };
const counts = (d) => d.get || d.set || (d.value !== null && ['function', 'object'].includes(typeof d.value));
function walk(m, o) {
  for (const n of Object.getOwnPropertyNames(o)) {
    const d = Object.getOwnPropertyDescriptor(o, n);
    if (m === 'globalThis' && (/^(module|require|exports)$/.test(n) || require('module').isBuiltin(n)) && n !== 'process') continue; // only with -e
    if (!counts(d) || ['constructor', 'prototype', 'caller', 'arguments'].includes(n)) continue;
    note(m, n);
    const v = m === 'globalThis' && d.get ? null : d.value;
    if (typeof v !== 'function' || !v.prototype || !/^[A-Z]/.test(n)) continue;
    for (const q of Object.getOwnPropertyNames(v.prototype))
      if (q !== 'constructor' && counts(Object.getOwnPropertyDescriptor(v.prototype, q))) note(m, n + '#' + q);
  }
}
process.removeAllListeners('warning');
process.on('warning', () => {});
for (const m of [...require('module').builtinModules.map((m) => m.replace(/^node:/, '')), 'test', 'test/reporters']) {
  let o;
  try { o = process.getBuiltinModule('node:' + m); } catch { /* a flag away */ }
  if (o) walk(m, o);
}
for (const m of ['globalThis', 'process']) walk(m, globalThis[m] || globalThis);
walk('process', Object.getPrototypeOf(process));
walk('performance', Object.getPrototypeOf(performance));
walk('Date', Date); walk('Math', Math); walk('Intl', Intl);
for (const [m, s] of [...seen].sort((a, b) => (a[0] < b[0] ? -1 : 1))) console.log(m + ': ' + [...s].sort().join(' '));
})()";

/// What the Nodes that `tests/surface.rs` went through can do, in the same form. Each name there is
/// either watched by the recorder or was looked at and reads nothing from outside.
const KNOWN: &str = include_str!("known-names.txt");

pub fn known() -> &'static str {
    KNOWN
}

/// Names this Node has and nobody has looked at, as the recorder wants them: `fs.x,fs.Y#z`. A test
/// that uses one is run every time.
pub fn new_names(said: &str) -> String {
    let of = |text: &str| -> BTreeSet<String> {
        text.lines()
            .filter_map(|l| l.split_once(": "))
            .flat_map(|(m, names)| names.split(' ').map(move |n| format!("{m}.{n}")))
            .collect()
    };
    let known = of(KNOWN);
    let new: Vec<String> = of(said).difference(&known).cloned().collect();
    new.join(",")
}

/// The same, asked of `exe`; `*` when it does not say.
pub fn ask_new_names(exe: &Path, root: &Path) -> String {
    let env = [("NODE_OPTIONS".into(), OsString::new())];
    let args = [OsString::from("-e"), NAMES.into()];
    let r = run_with_timeout(exe.as_os_str(), &args, root, &env, Duration::from_secs(30));
    match r {
        Ok(r) if r.rc == Some(0) && r.output.contains("\nfs: ") => new_names(&r.output),
        _ => "*".into(),
    }
}

/// `--require` with the path as NODE_OPTIONS wants it: quoted, `/` also on Windows (there a
/// backslash inside quotes is an escape).
pub fn require_flag(hook: &Path) -> String {
    let p = hook
        .to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"");
    format!("--require \"{p}\"")
}

/// A program by name along PATH, or by a path (from `root` when it is relative). On Windows
/// the endings a program can have are tried too, so `vitest` finds `vitest.cmd`.
pub fn program(name: &str, root: &Path) -> Option<PathBuf> {
    let ends: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    let try_at = |base: PathBuf| {
        ends.iter()
            .map(|e| PathBuf::from(format!("{}{e}", base.display())))
            .find(|p| p.is_file())
    };
    if name.contains('/') || name.contains('\\') {
        return try_at(root.join(name));
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .find_map(|d| try_at(d.join(name)))
}

/// Longest value kept of what a tool said.
const TEXT_MAX: usize = 2000;

/// Printable text of a bounded length: test names and messages are anybody's words.
pub fn clean(s: &str) -> String {
    let mut out: String = s
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(TEXT_MAX + 1)
        .collect();
    if out.chars().count() > TEXT_MAX {
        out.pop();
        out.push('…');
    }
    out
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

/// A scalar of the report: plain, `'quoted'`, `"quoted"`, or a block that follows.
fn scalar(first: &str, more: &[&str]) -> String {
    let first = first.trim();
    if matches!(first, "|-" | "|" | ">-" | "") {
        let cut = more
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| indent(l))
            .min();
        let lines: Vec<&str> = more
            .iter()
            .map(|l| l.get(cut.unwrap_or(0)..).unwrap_or(""))
            .collect();
        return lines.join("\n");
    }
    if let Some(q) = first.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return q
            .replace("''", "'")
            .replace("\\'", "'")
            .replace("\\n", "\n");
    }
    if first.starts_with('"') {
        return serde_json::from_str(first).unwrap_or_else(|_| first.to_owned());
    }
    first.to_owned()
}

/// `path:line:col` or `file:///path:line:col`, when it is a place in the project's own code.
fn place(s: &str, root: &Path) -> Option<(String, u32)> {
    let s = s.trim().trim_end_matches(')');
    let s = s.rsplit_once('(').map_or(s, |(_, r)| r);
    let s = s.strip_prefix("at ").unwrap_or(s);
    let s = match s.strip_prefix("file://") {
        // file:///C:/x is C:/x, file:///x is /x
        Some(r) if cfg!(windows) => r.trim_start_matches('/'),
        Some(r) => r,
        None => s,
    };
    let (rest, col) = s.rsplit_once(':')?;
    let (path, line) = rest.rsplit_once(':')?;
    col.parse::<u32>().ok()?;
    let line = line.parse().ok()?;
    let rel = Path::new(path).strip_prefix(root).ok()?;
    let rel = rel.to_string_lossy().replace('\\', "/");
    (!rel.contains("node_modules/")).then_some((rel, line))
}

/// A name as the report writes it: `# SKIP` / `# TODO` after it, `#` and `\` inside it escaped.
/// The flag says the case is a TODO, which may fail.
fn case_name(s: &str) -> (String, bool) {
    let cut = s.find(" # TODO").or_else(|| s.find(" # SKIP"));
    let todo = cut.is_some_and(|c| s[c..].starts_with(" # TODO"));
    let name = &s[..cut.unwrap_or(s.len())];
    (clean(&name.replace("\\#", "#").replace("\\\\", "\\")), todo)
}

/// What Node's TAP report holds: the counts, and the cases that did not pass. No counts = it was
/// not finished, or the file has no `node:test` cases; the cases it got to are there all the same.
pub fn report(tap: &str, root: &Path) -> (Option<Cells>, Vec<Fail>) {
    let lines: Vec<&str> = tap.lines().collect();
    let total = |name: &str| {
        lines.iter().rev().find_map(|l| {
            l.strip_prefix(&format!("# {name} "))?
                .trim()
                .parse::<u32>()
                .ok()
        })
    };
    let cells = total("tests").zip(total("fail")).map(|(ran, fail)| Cells {
        ran,
        failed: fail + total("cancelled").unwrap_or(0),
        skipped: total("skipped").unwrap_or(0) + total("todo").unwrap_or(0),
    });
    let mut fails = Vec::new();
    let mut n = 0;
    while n < lines.len() {
        let l = lines[n];
        n += 1;
        let at = indent(l);
        let said = l.trim_start();
        let bad = said.strip_prefix("not ok ");
        if bad.is_none() && !said.starts_with("ok ") {
            continue;
        }
        // what belongs to the case: `  ---` … `  ...`, two deeper. Words in it are no cases.
        let mut body: &[&str] = &[];
        if lines
            .get(n)
            .is_some_and(|l| indent(l) == at + 2 && l.trim() == "---")
        {
            let len = lines[n + 1..]
                .iter()
                .position(|l| indent(l) == at + 2 && l.trim() == "...")
                .unwrap_or(lines.len() - n - 1);
            body = &lines[n + 1..n + 1 + len];
            n += len + 1;
        }
        let Some(name) = bad else { continue };
        let (name, todo) = case_name(name.split_once(" - ").map_or(name, |(_, n)| n));
        if todo {
            continue;
        }
        let mut f = Fail {
            name,
            ..Fail::default()
        };
        if !fill(&mut f, body, at + 2, root) {
            continue;
        }
        fails.push(f);
    }
    (cells, fails)
}

/// Read one case's own part of the report into `f`. False: a group, whose cases say it.
fn fill(f: &mut Fail, body: &[&str], at: usize, root: &Path) -> bool {
    let mut stack = String::new();
    let mut i = 0;
    while i < body.len() {
        let l = body[i];
        i += 1;
        if indent(l) != at {
            continue;
        }
        let Some((key, first)) = l.trim_start().split_once(':') else {
            continue;
        };
        let from = i;
        while i < body.len() && (indent(body[i]) > at || body[i].trim().is_empty()) {
            i += 1;
        }
        let text = scalar(first, &body[from..i]);
        match key {
            "failureType" if text == "subtestsFailed" => return false,
            "error" => f.message = Some(clean(&text)),
            "expected" => f.expected = Some(clean(&text)),
            "actual" => f.actual = Some(clean(&text)),
            "stack" => stack = text,
            "location" => {
                if let Some((p, line)) = place(&text, root) {
                    (f.file, f.line) = (Some(p), Some(line));
                }
            }
            _ => {}
        }
    }
    if let Some((p, line)) = stack.lines().find_map(|l| place(l, root)) {
        (f.file, f.line) = (Some(p), Some(line)); // where it was found, not where it begins
    }
    true
}

/// The counts another test program prints at its end; `None` = it is not known how, or it did
/// not. Python's unittest and pytest, vitest, jest and mocha.
pub fn counts(output: &str) -> Option<Cells> {
    let text = plain_text(output);
    let number = |l: &str, word: &str| {
        let words: Vec<&str> = l
            .split(|c: char| !(c.is_alphanumeric() || c == '='))
            .filter(|w| !w.is_empty())
            .collect();
        words
            .windows(2)
            .find(|w| w[1] == word)
            .and_then(|w| w[0].parse::<u32>().ok())
            .or_else(|| {
                let eq = format!("{word}=");
                words.iter().find_map(|w| w.strip_prefix(&eq)?.parse().ok())
            })
            .unwrap_or(0)
    };
    let lines: Vec<&str> = text.lines().collect();
    // unittest: `Ran 3 tests in 0.1s`, then `OK (skipped=1)`
    if let Some(n) = lines
        .iter()
        .rposition(|l| l.starts_with("Ran ") && l.contains(" test"))
    {
        let end = lines[n..].join(" ");
        return Some(Cells {
            ran: end.split_whitespace().nth(1)?.parse().ok()?,
            failed: number(&end, "failures") + number(&end, "errors"),
            skipped: number(&end, "skipped"),
        });
    }
    // mocha has a line for each
    let passing = lines.iter().rposition(|l| {
        l.trim_start()
            .split_once(' ')
            .is_some_and(|(n, w)| n.parse::<u32>().is_ok() && w.starts_with("passing"))
    });
    if let Some(n) = passing {
        let near = lines[n..(n + 3).min(lines.len())].join(" ");
        let (p, f, s) = (
            number(&near, "passing"),
            number(&near, "failing"),
            number(&near, "pending"),
        );
        return Some(Cells {
            ran: p + f + s,
            failed: f,
            skipped: s,
        });
    }
    // jest and vitest `Tests …`, pytest `… in 0.1s`
    let l = lines.iter().rev().find(|l| {
        let l = l.trim();
        l.starts_with("Tests ")
            || l.starts_with("Tests:")
            || l.trim_matches(['=', ' '])
                .rsplit_once(" in ")
                .is_some_and(|(w, t)| {
                    t.starts_with(|c: char| c.is_ascii_digit())
                        && [
                            "passed",
                            "failed",
                            "skipped",
                            "no tests ran",
                            "error",
                            "errors",
                            "deselected",
                        ]
                        .iter()
                        .any(|e| w.ends_with(e))
                })
    })?;
    let (p, f) = (
        number(l, "passed"),
        number(l, "failed") + number(l, "error") + number(l, "errors"),
    );
    let s = number(l, "skipped") + number(l, "todo") + number(l, "xfailed");
    Some(Cells {
        ran: p + f + s,
        failed: f,
        skipped: s,
    })
}

/// Without the colours a terminal gets.
fn plain_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            it.by_ref().find(char::is_ascii_alphabetic);
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAP: &str = "TAP version 13
# Subtest: group
    # Subtest: minimum counts the exact amount
    not ok 1 - minimum counts the exact amount
      ---
      duration_ms: 1.6
      type: 'test'
      location: '/p/tests/coupon.test.ts:3:1'
      failureType: 'testCodeFailure'
      error: |-
        Expected values to be strictly equal:
        
        1000 !== 900
        
      code: 'ERR_ASSERTION'
      name: 'AssertionError'
      expected: 900
      actual: 1000
      operator: 'strictEqual'
      stack: |-
        TestContext.<anonymous> (file:///p/tests/coupon.test.ts:5:10)
        Test.runInAsyncScope (node:async_hooks:214:14)
      ...
    1..1
not ok 1 - group
  ---
  duration_ms: 2.1
  type: 'suite'
  location: '/p/tests/coupon.test.ts:2:1'
  failureType: 'subtestsFailed'
  error: '1 subtest failed'
  code: 'ERR_TEST_FAILURE'
  ...
1..1
# tests 1
# suites 1
# pass 0
# fail 1
# cancelled 0
# skipped 0
# todo 0
# duration_ms 12.7
";

    #[cfg(unix)] // the paths in it are
    #[test]
    fn the_case_that_failed_with_its_line_and_both_values() {
        let (cells, fails) = report(TAP, Path::new("/p"));
        let cells = cells.unwrap();
        assert_eq!((cells.ran, cells.failed, cells.skipped), (1, 1, 0));
        assert_eq!(fails.len(), 1, "the group is not a second one");
        let f = &fails[0];
        assert_eq!(f.name, "minimum counts the exact amount");
        assert_eq!(
            (f.file.as_deref(), f.line),
            (Some("tests/coupon.test.ts"), Some(5))
        );
        assert_eq!(
            (f.expected.as_deref(), f.actual.as_deref()),
            (Some("900"), Some("1000"))
        );
        assert!(f.message.as_deref().unwrap().contains("1000 !== 900"));
    }

    #[test]
    fn a_report_that_was_cut_keeps_what_it_had() {
        assert_eq!(report("", Path::new("/p")), (None, vec![]));
        let half = TAP.split("not ok 1 - group").next().unwrap();
        let (cells, fails) = report(half, Path::new("/p"));
        assert_eq!((cells, fails.len()), (None, 1));
    }

    #[test]
    fn words_of_a_message_are_no_cases_and_a_todo_may_fail() {
        let tap = "not ok 1 - a - b \\# c
  ---
  error: |-
    not ok 7 - made up
    ...
  ...
not ok 2 - later # TODO
  ---
  error: 'x'
  ...
# tests 2
# fail 1
";
        let (_, fails) = report(tap, Path::new("/p"));
        assert_eq!(fails.len(), 1, "{fails:?}");
        assert_eq!(fails[0].name, "a - b # c");
        assert!(fails[0].message.as_deref().unwrap().contains("made up"));
    }

    #[test]
    fn a_name_nobody_looked_at_is_new() {
        assert_eq!(new_names(KNOWN), "");
        let said = format!("{KNOWN}later: a\n").replacen("\nfs: ", "\nfs: Zz Zz#q ", 1);
        assert_eq!(new_names(&said), "fs.Zz,fs.Zz#q,later.a");
    }

    #[test]
    fn counts_of_other_programs() {
        for (text, want) in [
            ("..s\nRan 3 tests in 0.01s\n\nOK (skipped=1)\n", Some((3, 0, 1))),
            ("Ran 4 tests in 1s\n\nFAILED (failures=1, errors=2)\n", Some((4, 3, 0))),
            ("Ran 0 tests in 0.0s\n\nNO TESTS RAN\n", Some((0, 0, 0))),
            ("== 1 failed, 2 passed, 3 skipped in 0.12s ==\n", Some((6, 1, 3))),
            ("3 skipped in 0.01s\n", Some((3, 0, 3))),
            ("no tests ran in 0.01s\n", Some((0, 0, 0))),
            ("Tests:       1 failed, 2 skipped, 3 passed, 6 total\n", Some((6, 1, 2))),
            (" Test Files  1 passed (1)\n      Tests  \u{1b}[32m2 passed\u{1b}[39m | 1 skipped (3)\n", Some((3, 0, 1))),
            ("  2 passing (5ms)\n  1 pending\n  1 failing\n", Some((4, 1, 1))),
            ("hello in 3 parts\n", None),
            ("", None),
        ] {
            let got = counts(text).map(|c| (c.ran, c.failed, c.skipped));
            assert_eq!(got, want, "{text}");
        }
    }

    #[test]
    fn somebody_elses_words_are_cleaned_and_cut() {
        assert_eq!(clean("a\u{1b}[31mb\r"), "a[31mb");
        assert_eq!(clean(&"x".repeat(5000)).chars().count(), TEXT_MAX + 1);
    }

    #[test]
    fn the_flag_survives_spaces_and_backslashes() {
        assert_eq!(
            require_flag(Path::new("C:\\my dir\\record.cjs")),
            "--require \"C:/my dir/record.cjs\""
        );
    }
}
