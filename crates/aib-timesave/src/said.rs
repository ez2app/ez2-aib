//! Did a test command that ended really run a test? A tool that found none, or left every one
//! out, often ends with 0 like one whose tests all passed; so does a line that hides the tool's
//! own end (`jest || true`, `node --test | tee log`).
//!
//! Only sums the tools print themselves are read, each in its own form. One that is not known
//! here is [`Ran::Unknown`], and that is no pass ([`crate::decide`]).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// At least one test passed, and none is said to have failed.
    Some,
    /// The tool says that it ran none.
    None,
    /// The tool says that one failed.
    Failed,
    /// One passed, and another tool of the same line found no test at all.
    Part,
    /// It does not say.
    Unknown,
}

#[derive(Default)]
struct Sum<'a> {
    passed: bool,
    failed: bool,
    none: bool,
    /// A whole tool found nothing to run, not only one package of several.
    empty: bool,
    /// `No tests found, exiting with code 1` and the like: the tool ended badly for just that.
    ends_for_none: bool,
    /// Node says a sum of its own; then its `ok` lines are not counted.
    by_node: bool,
    /// Node: names of what passed. A file with no test in it is one, by its own name.
    names: Vec<&'a str>,
    /// Node: how many passed, files without a test among them.
    node_passed: u64,
    /// Python: how many ran, said two lines above how they ended.
    py: Option<u64>,
    /// Go: a package that is well; a test left out (`-v`).
    go_ok: bool,
    go_skip: bool,
    /// Gradle: per project, what became of its test tasks.
    gradle: Vec<(&'a str, &'a str)>,
}

impl Sum<'_> {
    fn count(&mut self, passed: u64) {
        if passed > 0 {
            self.passed = true;
        } else {
            self.none = true;
        }
    }
    fn nothing(&mut self) {
        (self.none, self.empty, self.ends_for_none) = (true, true, true);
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

fn tests(l: &str) -> Option<u64> {
    before(l, "tests").or(before(l, "test"))
}

/// Colours taken out: a tool may be told not to use them and do it all the same.
fn plain(out: &str) -> String {
    let mut s = String::with_capacity(out.len());
    let mut c = out.chars();
    while let Some(x) = c.next() {
        if x != '\u{1b}' {
            // a line written over and over (karma) is one line each time
            s.push(if x == '\r' { '\n' } else { x });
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

/// The line itself, where a tool runs others and puts their name in front of each line.
pub fn own_line(l: &str) -> &str {
    without_name(l).unwrap_or(l)
}

/// What the tests wrote to the screen while they ran is taken out, where the tool marks it (jest's
/// `● Console`, vitest's `stderr | …`): a test that passed may write of an error it was to meet.
pub fn without_logs(out: &str) -> String {
    let out = plain(out);
    let mut log = false;
    let mut kept = String::with_capacity(out.len());
    for l in out.lines() {
        let own = own_line(l).trim();
        let starts = |all: &[&str]| all.iter().any(|w| own.starts_with(w));
        if own == "● Console" || starts(&["stderr | ", "stdout | "]) {
            log = true;
        } else if starts(&[
            "● ",
            "PASS ",
            "FAIL ",
            "Test Suites:",
            "Test Files ",
            "✓ ",
            "× ",
            "❯ ",
            "⎯",
        ]) {
            log = false;
        }
        if !log {
            kept.push_str(l);
            kept.push('\n');
        }
    }
    kept
}

/// What stands before a line where a tool runs others: turbo `web:test: …`, pnpm
/// `packages/a test: …`.
fn without_name(l: &str) -> Option<&str> {
    let (a, rest) = l.split_once(' ')?;
    let named = |w: &str| w.ends_with(':') && w.trim_end_matches(':').contains("test");
    if named(a) && a.trim_end_matches(':').contains(':') {
        return Some(rest.trim());
    }
    let (b, rest) = rest.split_once(' ')?;
    (named(b) && b.starts_with("test") && !a.ends_with(':')).then(|| rest.trim())
}

/// Node's own sum: `ℹ pass 3`, `# pass 3`.
fn node(l: &str, word: &str) -> Option<u64> {
    let t = l.strip_prefix("ℹ ").or(l.strip_prefix("# "))?;
    t.strip_prefix(word)?.trim().parse().ok()
}

/// A name that is a file's: node counts a file that holds no test as one that passed.
fn is_file(name: &str) -> bool {
    let name = name.split(" (").next().unwrap_or(name).trim();
    let code = [".js", ".mjs", ".cjs", ".ts", ".mts", ".cts"];
    code.iter().any(|e| name.ends_with(e)) && (!name.contains(' ') || name.contains(['/', '\\']))
}

fn sum(out: &str) -> Sum<'_> {
    let mut s = Sum::default();
    let lines = out.lines().map(str::trim);
    s.by_node = lines.clone().any(|l| {
        node(l, "pass ")
            .or_else(|| node(without_name(l)?, "pass "))
            .is_some()
    });
    for l in lines {
        if !line(l, &mut s) {
            if let Some(l) = without_name(l) {
                line(l, &mut s);
            }
        }
    }
    let files = s.names.iter().filter(|n| is_file(n)).count() as u64;
    if s.node_passed > files {
        s.passed = true;
    } else {
        s.none |= s.node_passed > 0;
    }
    if s.go_ok && !s.passed {
        // without `-v` it says no more than "well"
        s.none = s.go_skip;
    }
    let idle = |said: &str| matches!(said, "NO-SOURCE" | "SKIPPED");
    s.none |= !s.gradle.is_empty() && s.gradle.iter().all(|(_, said)| idle(said));
    s
}

/// Does this line say something of a sum? Then it is in `s`.
fn line<'a>(l: &'a str, s: &mut Sum<'a>) -> bool {
    let mut w = l.split_whitespace();
    let (first, second) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    if let Some(n) = node(l, "pass ") {
        if n > 0 {
            s.node_passed += n;
        } else {
            s.none = true;
        }
    } else if node(l, "tests ") == Some(0) {
        (s.none, s.empty) = (true, true);
    } else if let Some(n) = node(l, "fail ").or(node(l, "cancelled ")) {
        s.failed |= n > 0;
    } else if let Some(n) = l.strip_prefix("✔ ") {
        s.names.push(n);
    } else if first == "1..0" {
        s.none = true;
    } else if l.starts_with("--- PASS: ") {
        s.passed = true;
    } else if l.starts_with("--- SKIP: ") {
        s.go_skip = true;
    } else if l.starts_with("--- FAIL: ") || l.starts_with("FAIL\t") || l == "FAIL" {
        // go: a test, or a package that does not build
        s.failed = true;
    } else if first == "ok" && l[2..].trim_start_matches(' ').starts_with('\t') {
        // go
        if l.contains("[no tests to run]") {
            s.none = true;
        } else {
            s.go_ok = true;
        }
    } else if first == "?" && l.ends_with("[no test files]") {
        s.none = true;
    } else if first == "ok" && second == "|" {
        // deno `ok | 3 passed | 0 failed (12ms)`
        s.count(before(l, "passed").unwrap_or(0));
    } else if (first == "ok" || l.starts_with("not ok ")) && tap(l, s) {
    } else if let Some(t) = l.strip_prefix("test result: ") {
        // cargo
        s.failed |= before(t, "failed") > Some(0);
        s.count(before(t, "passed").unwrap_or(0));
    } else if l.starts_with("Summary [") && l.contains(" run: ") {
        // nextest `Summary [   0.003s] 0 tests run: 0 passed, 1 skipped`
        s.failed |= before(l, "failed") > Some(0);
        s.count(before(l, "passed").unwrap_or(0));
    } else if first == "Executed" && l.contains(" of ") {
        // karma `Executed 1 of 3 (skipped 2) SUCCESS`
        s.failed |= before(l, "FAILED") > Some(0);
        s.count(second.parse().unwrap_or(0));
    } else if first == "TOTAL:" && before(l, "SUCCESS").or(before(l, "FAILED")).is_some() {
        // karma `TOTAL: 1 FAILED, 3 SUCCESS`
        s.failed |= before(l, "FAILED") > Some(0);
        s.count(before(l, "SUCCESS").unwrap_or(0));
    } else if l.starts_with("Test Suites:") || l.starts_with("Test Files  ") {
        // jest, vitest: a file that did not load has no test that failed
        s.failed |= before(l, "failed") > Some(0);
    } else if l.starts_with("Errors  ") && second.parse::<u64>().is_ok() {
        // vitest: one outside every test
        s.failed |= second != "0";
    } else if l == "There were failing tests" || l.starts_with("There were failing tests.") {
        // gradle that was told to go on
        s.failed = true;
    } else if let Some(n) = before(l, "specs")
        .or(before(l, "spec"))
        .filter(|_| spec_sum(l))
    {
        // jasmine `3 specs, 1 failure, 1 pending spec`
        s.failed |= before(l, "failures").or(before(l, "failure")) > Some(0);
        s.count(n.saturating_sub(before(l, "pending").unwrap_or(0)));
    } else if l.starts_with("Tests:") || l.starts_with("Tests  ") {
        // jest, vitest, pest `Tests: 1 skipped, 2 passed, 3 total`; PHPUnit `Tests: 5, …`
        if let Some(all) = after(l, "Tests:").filter(|_| l.contains("Assertions:")) {
            let out = after(l, "Skipped:").unwrap_or(0) + after(l, "Incomplete:").unwrap_or(0);
            s.failed |= l.contains("Failures:") || l.contains("Errors:");
            s.count(all.saturating_sub(out));
        } else if l.contains(" total") || l.contains('(') || l.ends_with("no tests") {
            s.failed |= before(l, "failed") > Some(0);
            s.count(before(l, "passed").unwrap_or(0));
        } else {
            return false;
        }
    } else if let Some(n) = l.strip_prefix("OK (").and_then(tests) {
        // PHPUnit `OK (5 tests, 7 assertions)`
        s.count(n);
    } else if let Some(n) = l.strip_prefix("Ran ").and_then(tests) {
        s.py = Some(n);
        s.empty |= n == 0;
    } else if let (Some(n), true) = (s.py, first == "OK") {
        s.count(n.saturating_sub(after(l, "skipped=").unwrap_or(0)));
        s.py = None;
    } else if first == "FAILED" && s.py.is_some() {
        s.failed = true;
    } else if let Some(t) = l.strip_prefix("> Task ") {
        gradle(t, s);
    } else if l.ends_with(": All tests passed!") {
        // flutter `00:01 +3 ~1: All tests passed!`
        let n = l.split_whitespace().find_map(|w| w.strip_prefix('+'));
        let n = n.and_then(|n| n.trim_end_matches(':').parse().ok());
        s.count(n.unwrap_or(0));
    } else if l.ends_with(": All tests skipped.")
        || [
            "No tests ran.",
            "No tests were found.",
            "No tests found related to files",
        ]
        .iter()
        .any(|p| l.starts_with(p))
    {
        (s.none, s.empty) = (true, true);
    } else if [
        "NO TESTS RAN",
        "No tests found, exiting with code",
        "No test files found, exiting with code",
        "No tests executed!",
        "Error: No tests found",
    ]
    .iter()
    .any(|p| l.starts_with(p))
        || (first == "INFO" && l.ends_with(" No tests found."))
    {
        s.nothing();
    } else {
        return counts(l, s);
    }
    true
}

/// `3 specs, 0 failures`: numbers and these words, nothing else.
fn spec_sum(l: &str) -> bool {
    let known = ["specs", "spec", "failures", "failure", "pending"];
    let mut w = l.split([' ', ',']).filter(|w| !w.is_empty());
    w.all(|w| w.parse::<u64>().is_ok() || known.contains(&w))
}

/// TAP: `ok 1 - it works`, `ok 2 - not yet # SKIP`, `not ok 3 - no`.
fn tap<'a>(l: &'a str, s: &mut Sum<'a>) -> bool {
    let bad = l.starts_with("not ");
    let t = l.trim_start_matches("not ").trim_start_matches("ok").trim();
    let digits = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    // `ok config loaded` is somebody's own word
    if digits == 0 {
        return false;
    }
    let low = t.to_ascii_lowercase();
    let out = low.contains("# skip") || low.contains("# todo");
    let name = t[digits..].trim_start_matches([' ', '-']);
    match (bad, out) {
        (true, false) => s.failed = true,
        (false, false) if s.by_node => s.names.push(name),
        (false, false) => s.passed = true,
        _ if s.by_node => {}
        _ => s.none = true,
    }
    true
}

/// `:app:testDebugUnitTest NO-SOURCE`
fn gradle<'a>(t: &'a str, s: &mut Sum<'a>) {
    let mut w = t.split_whitespace();
    let (task, said) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    let (project, name) = task.rsplit_once(':').unwrap_or(("", task));
    let whole = name == "test";
    if !whole && !(name.starts_with("test") && name.ends_with("UnitTest")) {
        return;
    }
    s.failed |= said == "FAILED";
    // Android's `test` only gathers `testDebugUnitTest` and its like
    if whole && s.gradle.iter().any(|(p, _)| *p == project) {
        return;
    }
    s.gradle.push((project, said));
}

/// A line that is a sum and nothing else: pytest `== 2 passed, 1 skipped in 0.01s ==`, mocha
/// `3 passing (12ms)`, bun `3 pass`, playwright `3 passed (1.2s)`, ava `3 tests passed`.
fn counts(l: &str, s: &mut Sum<'_>) -> bool {
    let t = l.trim_matches(['=', ' ']);
    if t.starts_with("no tests ran in ") || t == "no tests ran" {
        s.nothing();
        return true;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let Some(Ok(n)) = words.first().map(|w| w.parse::<u64>()) else {
        return false;
    };
    let word = |k: usize| words.get(k).map_or("", |w| w.trim_end_matches(','));
    // what follows is a time or nothing: a sentence of the project's own is no sum
    let end = |k: usize| words.len() <= k || (words.len() == k + 1 && words[k].starts_with('('));
    let timed = t.rsplit_once(" in ").map_or("", |(_, t)| t);
    let known = [
        "passed",
        "skipped",
        "failed",
        "deselected",
        "xfailed",
        "xpassed",
        "warning",
        "warnings",
        "error",
        "errors",
    ];
    if timed.starts_with(|c: char| c.is_ascii_digit()) && known.contains(&word(1)) {
        s.failed |=
            before(t, "failed") > Some(0) || before(t, "errors").or(before(t, "error")) > Some(0);
        // one that is known to fail and did ran as well
        let ran = ["passed", "xfailed", "xpassed"].map(|w| before(t, w).unwrap_or(0));
        s.count(ran.iter().sum());
        return true;
    }
    match (word(1), word(2)) {
        ("passing" | "pass" | "passed", _) if end(2) => {
            s.count(n);
            // mocha says so when it found none
            s.empty |= n == 0 && word(1) == "passing";
        }
        ("tests" | "test", "passed") if end(3) => s.count(n),
        ("tests" | "test", "skipped") if end(3) => s.none = true,
        ("tests" | "test", "failed") if end(3) => s.failed |= n > 0,
        ("skipped" | "pending", _) if end(2) => s.none = true,
        ("failing" | "fail" | "failed", _) if end(2) => s.failed |= n > 0,
        // bun: one outside every test; playwright: what a red one kept from running
        ("error" | "errors" | "interrupted", _) if end(2) => s.failed |= n > 0,
        ("did", "not") if t.ends_with(" did not run") => s.failed |= n > 0,
        // gradle `3 tests completed, 1 failed`
        ("tests" | "test", "completed") => {
            s.failed |= before(t, "failed") > Some(0);
            let out = before(t, "skipped").unwrap_or(0) + before(t, "failed").unwrap_or(0);
            s.count(n.saturating_sub(out));
        }
        _ => return false,
    }
    true
}

/// What a test command that ended with 0 says. `each`: it was told to name every test it runs
/// (`go test -v`), so a package that is well and names none ran none.
pub fn ran(out: &str, each: bool) -> Ran {
    let out = plain(out);
    let s = sum(&out);
    if s.failed {
        Ran::Failed
    } else if s.passed && s.empty {
        Ran::Part
    } else if s.passed {
        Ran::Some
    } else if s.none || (each && s.go_ok) {
        Ran::None
    } else {
        Ran::Unknown
    }
}

/// Is this line a sum of a test tool, or what a tool says when it closes? It says that something
/// went wrong and not what.
pub fn is_sum(l: &str) -> bool {
    let closing = [
        "FAIL",
        "Test Files",
        "Test Suites",
        "Snapshots:",
        "error: test failed",
        "error: could not compile",
        "npm error",
        "npm ERR!",
        "ELIFECYCLE",
        "Plugins have been disabled",
        "error during build",
        "error: 'test failed'",
        // where, not why
        "at ",
        "Script ",
        "code: ",
        "name: ",
        "failureType: ",
        "exitCode: ",
        "failures:",
        "! Interrupted",
    ];
    let l = l.trim().trim_matches(['=', '_', '-', ' ', '!']);
    // `error: '2 subtests failed'`
    if l.ends_with("subtest failed'") || l.ends_with("subtests failed'") {
        return true;
    }
    // `# tests 3`, not `# Error: Cannot find module`
    let counts = [
        "tests",
        "suites",
        "pass",
        "fail",
        "cancelled",
        "skipped",
        "todo",
        "duration_ms",
        "Subtest:",
    ];
    if let Some(l) = l.strip_prefix("# ").or(l.strip_prefix("ℹ ")) {
        // go names a package so: `# x/cart [x/cart.test]`
        return counts.contains(&l.split(' ').next().unwrap_or("")) || !l.contains(": ");
    }
    closing.iter().any(|c| l.starts_with(c)) || line(l, &mut Sum::default())
}

/// The names of the tests that failed, as their tool says them; at most five, each once.
pub fn failed(out: &str) -> Vec<String> {
    let out = plain(out);
    let lines: Vec<&str> = out.lines().map(|l| without_name(l).unwrap_or(l)).collect();
    let deep = |l: &str| l.len() - l.trim_start().len();
    // `1) name` is said in the tree and once more below, there with all it stands in
    let mut short: Vec<String> = Vec::new();
    let one = |at: usize| -> Option<(String, bool)> {
        let raw = lines[at];
        let l = raw.trim();
        let long = |s: &str| Some((s.trim().to_owned(), true));
        let until = |l: &str, end: &str| l.split(end).next().unwrap_or(l).to_owned();
        // node, in both its forms; one that is only planned is not wrong
        if let Some(r) = l.strip_prefix("not ok ") {
            let (n, name) = r.split_once(" - ")?;
            let left = name.contains(" # TODO") || name.contains(" # SKIP");
            return long(name).filter(|_| n.parse::<u32>().is_ok() && !left);
        }
        if let Some(r) = l.strip_prefix("✖ ") {
            let (name, ms) = r.rsplit_once(" (")?;
            return long(name).filter(|_| ms.ends_with("ms)"));
        }
        // jest, vitest
        if let Some(r) = l.strip_prefix("● ") {
            let other = [
                "Console",
                "Test suite",
                "Validation",
                "Deprecation",
                "Cannot log",
            ];
            return long(r).filter(|_| !other.iter().any(|o| r.starts_with(o)));
        }
        if let Some(r) = l.strip_prefix("FAIL ") {
            return long(r).filter(|_| r.contains(" > "));
        }
        // pytest; pest
        if let Some(r) = l.strip_prefix("FAILED ") {
            let own = r.contains("::") || r.contains(" > ");
            return long(&until(r, " - ")).filter(|_| own);
        }
        // go, cargo
        if let Some(r) = l.strip_prefix("--- FAIL: ") {
            return long(&until(r, " ("));
        }
        if let Some(r) = l.strip_suffix(" ... FAILED") {
            return long(r.strip_prefix("test ")?);
        }
        // Python's own: `FAIL: test_a (cart.tests.CartTest.test_a)`
        if let Some(r) = l.strip_prefix("FAIL: ").or(l.strip_prefix("ERROR: ")) {
            return long(r).filter(|_| r.starts_with("test") && r.contains(" ("));
        }
        // karma: `Chrome Headless 120.0 (Linux) Cart sums FAILED`
        if let Some(r) = l.strip_suffix(" FAILED") {
            return long(r.split_once(") ")?.1);
        }
        // PHPUnit, mocha, playwright: `1) …`
        let (n, r) = l.split_once(") ")?;
        n.parse::<u32>().ok()?;
        if r.contains("::") && !r.contains(' ') || r.contains(" › ") {
            return long(r.trim_end_matches(['─', ' ']));
        }
        // `1) cart` and below it, deeper each time, `sums two:`
        let (mut name, mut had) = (r.trim_end_matches(':').to_owned(), r.ends_with(':'));
        for next in lines.iter().skip(at + 1).take(8) {
            if had || deep(next) <= deep(raw) {
                break;
            }
            had = next.ends_with(':');
            name = format!("{name} {}", next.trim().trim_end_matches(':'));
        }
        Some(if had {
            (name, true)
        } else {
            (r.to_owned(), false)
        })
    };
    let mut all: Vec<String> = Vec::new();
    for (n, whole) in (0..lines.len()).filter_map(one) {
        let to = if whole { &mut all } else { &mut short };
        if !to.contains(&n) {
            to.push(n);
        }
    }
    if all.is_empty() {
        all = short;
    }
    // node names the file too
    if all.iter().any(|n| !is_file(n)) {
        all.retain(|n| !is_file(n));
    }
    all.truncate(5);
    all
}

/// A command that ended with 0, and in what it said a tool speaks of an error of its own: something
/// in it did not go well, and its end does not say so. `test`: it runs tests, and what those say
/// themselves (`npm ERR!` in the test of a command) is left out.
pub fn speaks_of_errors(out: &str, test: bool) -> bool {
    let out = plain(out);
    let some = |n: Option<u64>| n.is_some_and(|n| n > 0);
    let errors = |l: &str| {
        let l = l.trim_end_matches(['.', ':']);
        some(before(l, "errors").or(before(l, "error")))
    };
    // ` TS2322:`
    let types = |l: &str| {
        l.split(" TS").skip(1).any(|r| {
            let n = r.bytes().take_while(u8::is_ascii_digit).count();
            matches!(n, 4 | 5) && r[n..].starts_with(':')
        })
    };
    out.lines().map(str::trim).any(|l| {
        // eslint; tsc, biome, oxlint; webpack; esbuild, rollup
        l.starts_with("✖ ") && l.contains(" problem") && errors(l)
            || l.starts_with("Found ") && errors(l)
            || l.contains("compiled with ") && errors(l)
            || l.contains("Build failed with ") && errors(l)
            // a runner of the project's own, whose end does not say it
            || some(before(l, "failed")) && before(l, "passed").is_some()
            || l.starts_with("✘ [ERROR]")
            || l.starts_with("ERROR in ")
            || types(l)
            || !test
                && (some(after(l, "exited with code"))
                    || some(after(l, "exit code"))
                    || l.starts_with("npm ERR!")
                    || l.starts_with("npm error ")
                    || l.starts_with("Failed to compile"))
    })
}

/// How many tests were left out, as far as the tool says.
pub fn left_out(out: &str) -> u64 {
    let out = plain(out);
    let lines = out.lines().map(str::trim);
    let one = |l: &str| -> Option<u64> {
        if l.starts_with("--- SKIP: ") {
            return Some(1);
        }
        node(l, "skipped ").or_else(|| {
            // sums only: jest, vitest, pest; pytest; cargo; bun; PHPUnit; unittest; playwright
            let t = l.trim_matches(['=', ' ']);
            let sum = l.starts_with("Tests:")
                || l.starts_with("Tests  ")
                || l.starts_with("test result: ")
                || l.starts_with("OK (skipped=")
                || (t.starts_with(|c: char| c.is_ascii_digit())
                    && (t.contains(" in ") || t.split_whitespace().count() == 2));
            let words = ["skipped", "ignored", "skip", "pending"];
            let n = words.iter().find_map(|w| before(t, w));
            sum.then(|| n.or(after(l, "Skipped:")).or(after(l, "skipped=")))?
        })
    };
    let own = |l| one(l).or_else(|| one(without_name(l)?));
    lines.filter_map(own).sum()
}

/// It ended badly, and only because there was no test: nothing failed.
pub fn bad_for_none(out: &str) -> bool {
    let out = plain(out);
    let s = sum(&out);
    s.ends_for_none && !s.passed && !s.failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tests_that_failed_are_named_as_their_tool_names_them() {
        let one = |l: &str| failed(l).join("|");
        for (l, name) in [
            ("not ok 2 - sums two", "sums two"),
            ("    not ok 1 - it # TODO later", ""),
            ("✖ sums two (1.2ms)", "sums two"),
            ("✖ failing tests:", ""),
            ("✖ 3 problems (3 errors, 0 warnings)", ""),
            ("  ● cart › sums", "cart › sums"),
            ("  ● Console", ""),
            (
                " FAIL  src/a.test.ts > cart > sums",
                "src/a.test.ts > cart > sums",
            ),
            (" FAIL  src/a.test.ts", ""),
            (
                "FAILED tests/a.py::test_x - assert 1 == 2",
                "tests/a.py::test_x",
            ),
            ("FAILED (failures=1)", ""),
            ("--- FAIL: TestSum (0.00s)", "TestSum"),
            ("test cart::sums ... FAILED", "cart::sums"),
            ("1) Tests\\CartTest::testSum", "Tests\\CartTest::testSum"),
            ("1) call A::b first", "call A::b first"),
            ("not ok 1 - a.test.js\nnot ok 1 - x\nnot ok 1 - x", "x"),
            ("not ok 1 - a.test.js", "a.test.js"),
            ("packages/ui test: not ok 1 - sums", "sums"),
            ("@a/ui:test:   ● sums two", "sums two"),
            ("  ● Test suite failed to run", ""),
            (
                "  1) sums two\n\n  1) cart\n       sums two:\n     Error",
                "cart sums two",
            ),
            (
                "  1) cart\n       with tax\n         sums two:\n     Error",
                "cart with tax sums two",
            ),
            ("    1) sums two\n    ✓ b", "sums two"),
            (
                "  1) [chromium] › a.spec.ts:3:5 › sums ───",
                "[chromium] › a.spec.ts:3:5 › sums",
            ),
            (
                "   FAILED  Tests\\Unit\\CartTest > it sums",
                "Tests\\Unit\\CartTest > it sums",
            ),
            (
                "FAIL: test_a (cart.tests.T.test_a)",
                "test_a (cart.tests.T.test_a)",
            ),
            ("ERROR: no such file (x)", ""),
            (
                "Chrome Headless 120.0 (Linux) Cart sums FAILED",
                "Cart sums",
            ),
        ] {
            assert_eq!(one(l), name, "reason: failed_name {l}");
        }
        let many: String = (0..9).map(|n| format!("not ok 1 - t{n}\n")).collect();
        assert_eq!(failed(&many).len(), 5);
    }

    #[test]
    fn what_a_test_wrote_while_it_ran_is_no_reason() {
        let jest = "PASS a.test.js\n  ● Console\n\n    console.error\n      TypeError: x\n\n\
                    FAIL b.test.js\n  ● sums\n    no\nTests: 1 failed";
        assert_eq!(
            without_logs(jest),
            "PASS a.test.js\nFAIL b.test.js\n  ● sums\n    no\nTests: 1 failed\n",
            "reason: log_taken"
        );
        let vitest = "stderr | a.test.ts > x\nTypeError: x\n\n ❯ b.test.ts\n FAIL  b.test.ts > y";
        assert_eq!(without_logs(vitest), " ❯ b.test.ts\n FAIL  b.test.ts > y\n");
    }

    #[test]
    fn a_build_that_speaks_of_an_error_is_heard() {
        let both = "a.ts(1,1): error TS2322: no\nFound 2 errors in 1 file.\n\
                    ✖ 3 problems (2 errors, 1 warning)\n✖ 1 problem (1 error, 0 warnings)\n\
                    Found 2 warnings and 1 error.\n✘ [ERROR] No loader\nBuild failed with 1 error:\n\
                    1 passed, 1 failed\n\
                    ERROR in ./src/a.js\nwebpack 5.9 compiled with 1 error in 9 ms\n\
                    (!) [plugin typescript] a.ts (1:7): @rollup/plugin-typescript TS2322: no";
        for l in both.lines() {
            assert!(speaks_of_errors(l, false), "reason: error_not_heard {l}");
            assert!(speaks_of_errors(l, true), "reason: error_not_heard {l}");
        }
        let build = "web exited with code 1\nProcess exited (exit code 1), completed\n\
                     npm ERR! code 1\nnpm error Lifecycle\nFailed to compile.";
        for l in build.lines() {
            assert!(speaks_of_errors(l, false), "reason: error_not_heard {l}");
            assert!(
                !speaks_of_errors(l, true),
                "reason: words_of_a_test_taken {l}"
            );
        }
        let no = "1 passed, 0 failed\nFound 0 errors. Watching\nexited with code 0\n✖ 3 problems (0 errors, 3 warnings)\n\
                  dist/error-page.js 3 kB\n0 errors\nerror TS\nFound 3 pages\nexit code 0\n\
                  Found 2 warnings and 0 errors.\nwebpack 5.9 compiled with 2 warnings\nMade in TS5: x";
        for l in no.lines() {
            assert!(!speaks_of_errors(l, false), "reason: error_made_up {l}");
        }
    }

    #[test]
    fn a_green_end_with_no_test_passed_is_not_a_pass() {
        for out in [
            // node, also with the lines its TAP form prints for one left out
            "ℹ tests 0\nℹ pass 0\nℹ fail 0",
            "ok 1 - later # SKIP\n# tests 2\n# pass 0\n# skipped 2",
            // a group is an `ok` line of its own, also when all in it were left out
            "ok 1 - group\n# tests 1\n# suites 1\n# pass 0\n# skipped 1",
            // a file with no test in it is one that passed, by its own name
            "✔ a.test.js (40.1ms)\nℹ tests 1\nℹ suites 0\nℹ pass 1\nℹ fail 0",
            "ok 1 - /p/my site/a.test.mjs\n# tests 1\n# pass 1\n# fail 0",
            "1..0 # SKIP nothing here",
            "ok config loaded\n  0 passing (1ms)",
            "No tests found, exiting with code 0",
            "No tests found related to files changed since last commit.",
            "Tests:       3 skipped, 3 total",
            "\u{1b}[2m      Tests \u{1b}[22m 3 skipped (3)",
            "      Tests  no tests",
            "web:test: Tests:       3 skipped, 3 total",
            "packages/a test: ℹ pass 0",
            "===== 3 skipped in 0.01s =====",
            "3 skipped in 0.01s",
            "===== no tests ran in 0.01s =====",
            "?   \texample/x\t[no test files]",
            "=== RUN   TestA\n--- SKIP: TestA (0.00s)\nPASS\nok  \tb\t0.1s",
            "testing: warning: no tests to run\nPASS\nok  \tb\t0.1s [no tests to run]",
            "  0 passing (1ms)\n  2 pending",
            "test result: ok. 0 passed; 0 failed; 4 ignored; 0 measured",
            "     Summary [   0.003s] 0 tests run: 0 passed, 1 skipped",
            "No tests executed!",
            "OK, but some tests were skipped!\nTests: 2, Assertions: 0, Skipped: 2.",
            "   INFO  No tests found.",
            "Ran 0 tests in 0.000s\n\nOK",
            "Ran 2 tests in 0.000s\n\nOK (skipped=2)",
            " 0 pass\n 3 skip\n 0 fail",
            "  2 tests skipped",
            "Executed 0 of 0 SUCCESS (0.001 secs / 0 secs)",
            "> Task :app:testDebugUnitTest NO-SOURCE\n> Task :app:test UP-TO-DATE",
            "> Task :test NO-SOURCE",
            "> Task :test SKIPPED",
            "00:01 +0 ~2: All tests skipped.",
            // node: a file with no test in it, and a group whose tests were all left out
            "ok 1 - a.test.js\nok 2 - g\n# tests 2\n# pass 1\n# skipped 1",
            "0 specs, 0 failures",
            "2 specs, 0 failures, 2 pending specs",
            "No tests were found.",
        ] {
            assert_eq!(ran(out, false), Ran::None, "reason: taken_as_pass {out:?}");
        }
        for out in [
            "ok 1 - a\nℹ tests 3\nℹ pass 3",
            "✔ adds (1ms)\nℹ pass 1",
            "✔ a.test.js (1ms)\n✔ adds (1ms)\nℹ pass 2",
            "✔ reads a config.js (1ms)\nℹ pass 1",
            "ok 1 - a\nok 2 - b # SKIP",
            "ok 1 - a\nnot ok 2 - later # TODO",
            "Tests:       1 skipped, 2 passed, 3 total",
            "      Tests  2 passed | 1 skipped (3)",
            "web:test: Tests:       2 passed, 2 total",
            "packages/a test: ok 1 - a",
            "===== 2 passed, 1 skipped in 0.01s =====",
            "1 passed, 2 warnings in 0.02s",
            "?   \ta\t[no test files]\n--- PASS: TestB (0.00s)\nok  \tb\t0.1s",
            "  3 passing (1ms)",
            "OK (5 tests, 7 assertions)",
            "Tests: 5, Assertions: 7, Skipped: 1.",
            "Ran 2 tests in 0.000s\n\nOK (skipped=1)",
            "Ran 1 test in 0.000s\n\nOK",
            " 3 pass\n 0 fail",
            "  3 passed (1.2s)",
            "ok | 3 passed | 0 failed (12ms)",
            "Executed 0 of 2\rExecuted 2 of 2 SUCCESS (0.1 secs)",
            "00:01 +3: All tests passed!",
            "Test Suites: 2 passed, 2 total\nTests:       3 passed, 3 total",
            " Test Files  1 passed (1)\n      Tests  3 passed (3)",
            "3 specs, 0 failures",
            "TOTAL: 3 SUCCESS",
        ] {
            assert_eq!(ran(out, false), Ran::Some, "reason: pass_refused {out:?}");
        }
        for out in [
            "all good",
            "",
            "ok config loaded",
            "> Task :test",
            "> Task :a:test NO-SOURCE\n> Task :b:test",
            // without `-v` go says only that the package is well
            "?   \ta\t[no test files]\nok  \tb\t0.1s",
            // the project's own words are no sum
            "Tests: see the wiki",
            "3 passed the exam, no tests found in the drawer",
            "3 passed the exam in May",
            "FAILURES are part of life",
            "3 specs, written by hand",
            "1 error handler was added",
        ] {
            assert_eq!(ran(out, false), Ran::Unknown, "reason: made_up {out:?}");
        }
        // one tool of the line found nothing, another has some
        let two = "No tests found, exiting with code 0\nTests:       2 passed, 2 total";
        assert_eq!(ran(two, false), Ran::Part, "reason: empty_tool_hidden");
        for none in [
            "ℹ tests 0\nℹ pass 0",
            "  0 passing (1ms)",
            "Ran 0 tests in 0.0s\n\nOK",
        ] {
            let two = format!("{none}\nTests:       2 passed, 2 total");
            assert_eq!(ran(&two, false), Ran::Part, "reason: empty_tool_hidden");
        }
        // told to name each one, and it named none (a TestMain that just ends)
        assert_eq!(ran("ok  \tb\t0.1s", true), Ran::None);
    }

    /// The end of a line can hide the tool's own: what the tool says stands.
    #[test]
    fn a_failed_test_is_no_pass_whatever_the_line_ends_with() {
        for out in [
            "ℹ pass 2\nℹ fail 1",
            "ok 1 - a\nnot ok 2 - b",
            "Tests:       1 failed, 2 passed, 3 total",
            "===== 1 failed, 2 passed in 0.01s =====",
            "ERRORS!\nTests: 2, Assertions: 0, Errors: 2.",
            "--- PASS: TestA (0.00s)\n--- FAIL: TestB (0.00s)",
            "Ran 2 tests in 0.000s\n\nFAILED (failures=1)",
            "  3 passing (1ms)\n  1 failing",
            "web:test: Tests:       1 failed, 1 total",
            "test result: FAILED. 1 passed; 1 failed; 0 ignored",
            // a file that did not load, one that broke outside every test, one never reached
            "Test Suites: 1 failed, 1 passed, 2 total\nTests:       3 passed, 3 total",
            " Test Files  1 failed | 1 passed (2)\n      Tests  3 passed (3)",
            "      Tests  3 passed (3)\n     Errors  1 error",
            " 3 pass\n 0 fail\n 1 error",
            "  2 passed (1.2s)\n  1 did not run",
            "  2 passed (1.2s)\n  1 interrupted",
            "ok  \ta\t0.1s\nFAIL\tb [build failed]",
            "--- PASS: TestA (0.00s)\nFAIL",
            "TOTAL: 1 FAILED, 3 SUCCESS",
            "3 specs, 1 failure",
            "3 tests completed, 1 failed",
            "> Task :test\nThere were failing tests. See the report at: x",
        ] {
            assert_eq!(ran(out, false), Ran::Failed, "reason: red_hidden {out:?}");
        }
    }

    #[test]
    fn tests_that_were_left_out_are_counted() {
        for (out, n) in [
            ("ℹ pass 1\nℹ skipped 9", 9),
            ("      Tests  1 passed | 40 skipped (41)", 40),
            ("Tests:       3 skipped, 2 passed, 5 total", 3),
            ("web:test: Tests:       3 skipped, 2 passed, 5 total", 3),
            ("=== 2 passed, 4 skipped in 0.1s ===", 4),
            (
                "test result: ok. 2 passed; 0 failed; 5 ignored; 0 measured",
                5,
            ),
            ("OK (skipped=2)", 2),
            (
                "--- SKIP: TestA (0.0s)\n--- PASS: TestB (0.0s)\n--- SKIP: TestC (0.0s)",
                2,
            ),
            ("  3 passing (1ms)\n  2 pending", 2),
            ("we skipped 7 items; 7 skipped here by hand", 0),
            ("ℹ pass 1", 0),
        ] {
            assert_eq!(left_out(out), n, "reason: left_out_miscounted {out:?}");
        }
    }

    #[test]
    fn a_bad_end_for_no_test_is_told_from_a_test_that_failed() {
        for out in [
            "No tests found, exiting with code 1",
            "No test files found, exiting with code 1",
            "Error: No tests found",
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
