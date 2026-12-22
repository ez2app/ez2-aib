//! Did a test command that ended really run a test? A tool that found none, or left every one
//! out, often ends with 0 like one whose tests all passed.
//!
//! Only sums the tools print themselves are read, each in its own form. One that is not known
//! here is [`Ran::Unknown`]: it stands by its exit code, and people are told that nobody counted.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// At least one test passed.
    Some,
    /// The tool says that it ran none.
    None,
    /// It does not say.
    Unknown,
}

#[derive(Default)]
struct Sum {
    passed: bool,
    failed: bool,
    none: bool,
    /// `No tests found, exiting with code 1` and the like: the tool ended badly for just that.
    ends_for_none: bool,
}

impl Sum {
    fn count(&mut self, passed: u64) {
        if passed > 0 {
            self.passed = true;
        } else {
            self.none = true;
        }
    }
}

/// `3 passed`, `1 skipped`, in any order, between any marks: the number before `word`.
fn before(l: &str, word: &str) -> Option<u64> {
    let mut last = None;
    for w in l.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '|' | '(' | ')')) {
        if w.is_empty() {
            continue;
        }
        if w == word {
            return last;
        }
        last = w.parse().ok();
    }
    None
}

/// `Skipped: 5.`, `skipped=5`: the number after `word`.
fn after(l: &str, word: &str) -> Option<u64> {
    let t = l.split_once(word)?.1.trim_start_matches([':', '=', ' ']);
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    t[..end].parse().ok()
}

/// Colours taken out: a tool may be told not to use them and do it all the same.
fn plain(out: &str) -> String {
    let mut s = String::with_capacity(out.len());
    let mut c = out.chars();
    while let Some(x) = c.next() {
        if x != '\u{1b}' {
            s.push(x);
            continue;
        }
        if c.next() == Some('[') {
            for y in c.by_ref() {
                if y.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    s
}

fn sum(out: &str) -> Sum {
    let out = plain(out);
    let mut s = Sum::default();
    // node prints TAP lines and its own sum, and there a test left out is an `ok` line too
    let node = |l: &str, w: &str| {
        let t = l.strip_prefix("ℹ ").or(l.strip_prefix("# "))?;
        t.strip_prefix(w)?.trim().parse::<u64>().ok()
    };
    let by_node = out.lines().any(|l| node(l.trim(), "pass ").is_some());
    // python: how many ran, said two lines above how they ended
    let mut py: Option<u64> = None;
    // go: a package that is well, and what its tests said (`-v`)
    let (mut go_ok, mut go_skip) = (false, false);
    // gradle: per project, whether its test tasks had anything to run
    let mut gradle: Vec<(&str, &str)> = Vec::new();
    for l in out.lines().map(str::trim) {
        let first = l.split_whitespace().next().unwrap_or("");
        if let Some(n) = node(l, "pass ") {
            s.count(n);
        } else if node(l, "fail ").is_some_and(|n| n > 0) || l.starts_with("not ok ") {
            s.failed = true;
        } else if first == "1..0" {
            s.none = true;
        } else if l.starts_with("--- PASS: ") {
            s.passed = true;
        } else if l.starts_with("--- SKIP: ") {
            go_skip = true;
        } else if l.starts_with("--- FAIL: ") {
            s.failed = true;
        } else if first == "ok" && l[2..].trim_start_matches(' ').starts_with('\t') {
            if l.contains("[no tests to run]") {
                s.none = true;
            } else {
                go_ok = true;
            }
        } else if first == "?" && l.ends_with("[no test files]") {
            s.none = true;
        } else if first == "ok" && l.contains('|') {
            // deno `ok | 3 passed | 0 failed (12ms)`
            if let Some(n) = before(l, "passed") {
                s.count(n);
            }
        } else if first == "ok" && !by_node {
            // TAP: `ok 1 - it works`, `ok 2 - not yet # SKIP`
            let low = l.to_ascii_lowercase();
            if !low.contains("# skip") && !low.contains("# todo") {
                s.passed = true;
            } else {
                s.none = true;
            }
        } else if let Some(t) = l.strip_prefix("test result: ") {
            // cargo
            s.failed |= before(t, "failed") > Some(0);
            s.count(before(t, "passed").unwrap_or(0));
        } else if l.starts_with("Tests:") || l.starts_with("Tests  ") {
            // jest, vitest, pest `Tests: 1 skipped, 2 passed, 3 total`; PHPUnit `Tests: 5, …`
            if let Some(all) = l
                .contains("Assertions:")
                .then(|| after(l, "Tests:"))
                .flatten()
            {
                let out = after(l, "Skipped:").unwrap_or(0) + after(l, "Incomplete:").unwrap_or(0);
                s.failed |= l.contains("Failures:") || l.contains("Errors:");
                s.count(all.saturating_sub(out));
            } else if l.contains(" total") || l.contains('(') {
                s.failed |= before(l, "failed") > Some(0);
                s.count(before(l, "passed").unwrap_or(0));
            }
        } else if let Some(n) = l
            .strip_prefix("OK (")
            .and_then(|t| before(t, "tests").or(before(t, "test")))
        {
            // PHPUnit `OK (5 tests, 7 assertions)`
            s.count(n);
        } else if let Some(n) = l
            .strip_prefix("Ran ")
            .and_then(|t| before(t, "tests").or(before(t, "test")))
        {
            py = Some(n);
        } else if let (Some(n), true) = (py, first == "OK") {
            s.count(n.saturating_sub(after(l, "skipped=").unwrap_or(0)));
            py = None;
        } else if first == "FAILED" && py.is_some() {
            s.failed = true;
        } else if l == "NO TESTS RAN" {
            (s.none, s.ends_for_none) = (true, true);
        } else if let Some(t) = l.strip_prefix("> Task ") {
            let mut w = t.split_whitespace();
            let (task, said) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
            let (project, name) = task.rsplit_once(':').unwrap_or(("", task));
            // Android's `test` only gathers `testDebugUnitTest` and its like
            if name == "test" || name.starts_with("test") && name.ends_with("UnitTest") {
                if name != "test" {
                    gradle.retain(|(p, s)| *p != project || *s != "UP-TO-DATE");
                }
                if name != "test" || !gradle.iter().any(|(p, _)| *p == project) {
                    gradle.push((project, said));
                }
                s.failed |= said == "FAILED";
            }
        } else if l.ends_with(": All tests passed!") {
            // flutter `00:01 +3 ~1: All tests passed!`
            let n = l.split_whitespace().find_map(|w| w.strip_prefix('+'));
            let n = n.and_then(|n| n.trim_end_matches(':').parse().ok());
            s.count(n.unwrap_or(0));
        } else if l.ends_with(": All tests skipped.") || l.starts_with("No tests ran.") {
            s.none = true;
        } else if l.starts_with("No tests found, exiting with code")
            || l.starts_with("No test files found, exiting with code")
            || l.starts_with("No tests executed!")
        {
            (s.none, s.ends_for_none) = (true, true);
        } else {
            sum_of_counts(l, &mut s);
        }
    }
    if go_ok && !s.passed && !s.failed {
        s.count(u64::from(!go_skip));
    }
    s.none |= !gradle.is_empty() && gradle.iter().all(|(_, said)| *said == "NO-SOURCE");
    s
}

/// A line that is a sum and nothing else: pytest `== 2 passed, 1 skipped in 0.01s ==`, mocha
/// `3 passing (12ms)`, bun `3 pass`, playwright `3 passed (1.2s)`, ava `3 tests passed`.
fn sum_of_counts(l: &str, s: &mut Sum) {
    let t = l.trim_matches(['=', ' ']);
    if t.starts_with("no tests ran in ") || t == "no tests ran" {
        (s.none, s.ends_for_none) = (true, true);
        return;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let Some(Ok(n)) = words.first().map(|w| w.parse::<u64>()) else {
        return;
    };
    let word = |k: usize| words.get(k).map_or("", |w| w.trim_end_matches(','));
    // what follows a time or nothing: a sentence of the project's own is no sum
    let end = |k: usize| words.len() <= k || (words.len() == k + 1 && words[k].starts_with('('));
    let timed = t.rsplit_once(" in ").map_or("", |(_, t)| t);
    if timed.starts_with(|c: char| c.is_ascii_digit())
        && matches!(
            word(1),
            "passed"
                | "skipped"
                | "failed"
                | "deselected"
                | "xfailed"
                | "xpassed"
                | "warning"
                | "warnings"
                | "error"
                | "errors"
        )
    {
        s.failed |=
            before(t, "failed") > Some(0) || before(t, "errors").or(before(t, "error")) > Some(0);
        // one that is known to fail and did ran as well
        let ran = ["passed", "xfailed", "xpassed"].map(|w| before(t, w).unwrap_or(0));
        s.count(ran.iter().sum());
        return;
    }
    match word(1) {
        "passing" | "pass" | "passed" if end(2) => s.count(n),
        "tests" | "test" if word(2) == "passed" && end(3) => s.count(n),
        "skipped" | "pending" if end(2) => s.none = true,
        "failing" | "fail" | "failed" if end(2) => s.failed |= n > 0,
        _ => {}
    }
}

/// What a test command that ended with 0 says.
pub fn ran(out: &str) -> Ran {
    let s = sum(out);
    match (s.passed, s.none) {
        (true, _) => Ran::Some,
        (_, true) => Ran::None,
        _ => Ran::Unknown,
    }
}

/// It ended badly, and only because there was no test: nothing failed.
pub fn bad_for_none(out: &str) -> bool {
    let s = sum(out);
    s.ends_for_none && !s.passed && !s.failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_green_end_with_no_test_passed_is_not_a_pass() {
        for out in [
            // node, also with the lines its TAP form prints for one left out
            "ℹ tests 0\nℹ pass 0\nℹ fail 0",
            "ok 1 - later # SKIP\n# tests 2\n# pass 0\n# skipped 2",
            // a group is an `ok` line of its own, also when all in it were left out
            "ok 1 - group\n# tests 1\n# suites 1\n# pass 0\n# skipped 1",
            "1..0 # SKIP nothing here",
            "No tests found, exiting with code 0",
            "Tests:       3 skipped, 3 total",
            "\u{1b}[2m      Tests \u{1b}[22m 3 skipped (3)",
            "===== 3 skipped in 0.01s =====",
            "3 skipped in 0.01s",
            "===== no tests ran in 0.01s =====",
            "?   \texample/x\t[no test files]",
            "=== RUN   TestA\n--- SKIP: TestA (0.00s)\nPASS\nok  \tb\t0.1s",
            "testing: warning: no tests to run\nPASS\nok  \tb\t0.1s [no tests to run]",
            "  0 passing (1ms)\n  2 pending",
            "test result: ok. 0 passed; 0 failed; 4 ignored; 0 measured",
            "No tests executed!",
            "OK, but some tests were skipped!\nTests: 2, Assertions: 0, Skipped: 2.",
            "Ran 0 tests in 0.000s\n\nOK",
            "Ran 2 tests in 0.000s\n\nOK (skipped=2)",
            " 0 pass\n 3 skip\n 0 fail",
            "> Task :app:testDebugUnitTest NO-SOURCE\n> Task :app:test UP-TO-DATE",
            "> Task :test NO-SOURCE",
            "00:01 +0 ~2: All tests skipped.",
        ] {
            assert_eq!(ran(out), Ran::None, "reason: taken_as_pass {out:?}");
        }
        for out in [
            "ok 1 - a\nℹ tests 3\nℹ pass 3",
            "ok 1 - a\nok 2 - b # SKIP",
            "Tests:       1 skipped, 2 passed, 3 total",
            "      Tests  2 passed | 1 skipped (3)",
            "===== 2 passed, 1 skipped in 0.01s =====",
            "1 passed, 2 warnings in 0.02s",
            "?   \ta\t[no test files]\n--- PASS: TestB (0.00s)\nok  \tb\t0.1s",
            "?   \ta\t[no test files]\nok  \tb\t0.1s",
            "  3 passing (1ms)",
            "OK (5 tests, 7 assertions)",
            "Tests: 5, Assertions: 7, Skipped: 1.",
            "Ran 2 tests in 0.000s\n\nOK (skipped=1)",
            "Ran 1 test in 0.000s\n\nOK",
            " 3 pass\n 0 fail",
            "  3 passed (1.2s)",
            "ok | 3 passed | 0 failed (12ms)",
            "00:01 +3: All tests passed!",
            // one part of the project has none, another has some
            "No tests found, exiting with code 0\nTests:       2 passed, 2 total",
        ] {
            assert_eq!(ran(out), Ran::Some, "reason: pass_refused {out:?}");
        }
        for out in [
            "all good",
            "",
            "> Task :test",
            "> Task :a:test NO-SOURCE\n> Task :b:test",
            // the project's own words are no sum
            "Tests: see the wiki",
            "3 passed the exam, no tests found in the drawer",
            "3 passed the exam in May",
        ] {
            assert_eq!(ran(out), Ran::Unknown, "reason: made_up {out:?}");
        }
    }

    #[test]
    fn a_bad_end_for_no_test_is_told_from_a_test_that_failed() {
        for out in [
            "No tests found, exiting with code 1",
            "No test files found, exiting with code 1",
            "============ no tests ran in 0.01s ============",
            "Ran 0 tests in 0.000s\n\nNO TESTS RAN",
        ] {
            assert!(bad_for_none(out), "reason: called_failed {out:?}");
        }
        for out in [
            "Tests:       1 failed, 1 total\nNo tests found, exiting with code 1",
            "FAIL a says No tests found",
            "No tests found, exiting with code 1\n 1 fail",
            "Error: cannot find module",
            "?   \ta\t[no test files]\nb.go:1:1: expected 'package'",
            "",
        ] {
            assert!(!bad_for_none(out), "reason: red_hidden {out:?}");
        }
    }
}
