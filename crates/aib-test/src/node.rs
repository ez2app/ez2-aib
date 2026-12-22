//! Node: how a file is started with the recorder in it, and what its own report says.

use crate::ledger::{Cells, Fail};
use std::path::{Path, PathBuf};

/// The recorder. It only writes down; everything is judged in Rust.
pub const HOOK: &str = include_str!("../hook/record.cjs");

/// What a Node says about itself: its version, and the zone and offsets it works with.
pub const PROBE: &str = "const o=m=>-new Date(2026,m,1).getTimezoneOffset();console.log(JSON.stringify(\
     {node:process.version,zone:String(Intl.DateTimeFormat().resolvedOptions().timeZone),jan:o(0),jul:o(6),\
     cores:require('os').cpus().length,os:process.platform+' '+process.arch+' '+require('os').release(),\
     hooks:typeof require('module').registerHooks==='function'}))";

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
        return q.replace("''", "'").replace("\\'", "'");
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

/// What Node's TAP report holds: the counts and the cases that did not pass. `None` = no
/// report was written (the file has no `node:test` cases, or it never got that far).
pub fn report(tap: &str, root: &Path) -> Option<(Cells, Vec<Fail>)> {
    let lines: Vec<&str> = tap.lines().collect();
    let total = |name: &str| {
        lines.iter().rev().find_map(|l| {
            l.strip_prefix(&format!("# {name} "))?
                .trim()
                .parse::<u32>()
                .ok()
        })
    };
    let cells = Cells {
        ran: total("tests")?,
        failed: total("fail")? + total("cancelled").unwrap_or(0),
        skipped: total("skipped").unwrap_or(0) + total("todo").unwrap_or(0),
    };
    let mut fails = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let at = indent(l);
        let Some(name) = l.trim_start().strip_prefix("not ok ") else {
            continue;
        };
        let name = name.split_once(" - ").map_or(name, |(_, n)| n);
        let mut f = Fail {
            name: clean(name),
            ..Fail::default()
        };
        let mut parent = false;
        let mut stack = String::new();
        // `  ---` … `  ...` below it, two deeper
        let body: Vec<&str> = lines[n + 1..]
            .iter()
            .take_while(|l| !(indent(l) == at + 2 && l.trim() == "..."))
            .copied()
            .collect();
        let mut i = 0;
        while i < body.len() {
            let l = body[i];
            i += 1;
            if indent(l) != at + 2 {
                continue;
            }
            let Some((key, first)) = l.trim_start().split_once(':') else {
                continue;
            };
            let from = i;
            while i < body.len() && (indent(body[i]) > at + 2 || body[i].trim().is_empty()) {
                i += 1;
            }
            let text = scalar(first, &body[from..i]);
            match key {
                "failureType" => parent = text == "subtestsFailed",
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
        if parent {
            continue; // its own cases say it
        }
        if let Some((p, line)) = stack.lines().find_map(|l| place(l, root)) {
            (f.file, f.line) = (Some(p), Some(line)); // where it was found, not where it begins
        }
        fails.push(f);
    }
    Some((cells, fails))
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
        let (cells, fails) = report(TAP, Path::new("/p")).unwrap();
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
    fn no_counts_is_no_report() {
        assert_eq!(report("", Path::new("/p")), None);
        assert_eq!(report("TAP version 13\n", Path::new("/p")), None);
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
