//! `aib-xtask docs-only decide|check|rust-ci|md-tests|rust-tests` (Andy 12-22: Python that AIB 2.0
//! needs is rewritten in Rust; was `aib/tools/release/docs_only.py`). Same words, same exit codes.
//!
//! A pull request that changes only documents runs only the document checks (11-08 PROPOSAL-19), and
//! one that changes only Rust does not run the Python smoke cells (Andy 11-09): aibd.yml tests Rust.
//!
//! ```text
//! docs-only decide  --event E --base SHA --head SHA [--root DIR]   docs_only=… and rust_only=… (why: stderr)
//! docs-only rust-ci --event E --base SHA --head SHA [--root DIR]   rust_ci=…: do the Rust cells really run?
//! docs-only check   --base SHA --head SHA [--root DIR]             the changed .md: links, empty, line ends
//! docs-only md-tests | rust-tests                                  the 1.x tests ci.yml still runs then
//! ```
//!
//! Rules:
//! - an allow-list ([`crate::ci_scope::is_doc`], [`crate::ci_scope::is_rust`]); what is not on it is code;
//! - only a `pull_request` can be light: a main push always runs everything;
//! - **what cannot be told runs**: no base, git failed, no file at all;
//! - a rename is the old name gone and the new one there, both have to be on the list;
//! - `.github/**` never is light, even if the Rust range is widened one day.
//!
//! exit: 0 answered (`check`: nothing wrong), 1 `check` found something, 2 wrong use.

use crate::ci_scope::{is_doc, is_rust};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

/// Tests a main push runs over the .md files; a docs-only change runs the same ones, not a copy of
/// what they check (043dd #504 High).
pub const MD_SCAN_TESTS: [&str; 1] = ["aib/tests/test-invisible-chars-d07f9-1021.py"];
/// The paths that make aibd.yml's Rust cells really run: a whole file name or `dir/**`, no other form.
pub const RUST_CI_PATHS: [&str; 19] = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    "crates/**",
    "xtask/**",
    "migrations/**",
    "scripts/check-core-purity.sh",
    "scripts/check-sys-deps.sh",
    "scripts/check-win-job-knives.sh",
    "scripts/knife.py",
    "scripts/knives-web.sh",
    "scripts/knives-pairing.sh",
    "scripts/knives-static.sh",
    "scripts/knives-errorcode.sh",
    "scripts/knife-build.py",
    "scripts/knives-signlint.sh",
    "scripts/knives-approve.sh",
    ".github/workflows/aibd.yml",
];
const NEVER_LIGHT: &str = ".github/";
/// 1.x tests that read crates/ or Cargo.*: a Rust-only change runs them.
pub const RUST_READ_TESTS: [&str; 3] = [
    "aib/tests/test-aibd-release-1ced7-1108.py",
    "aib/tests/test-docs-only-ci-1ced7-1108.py",
    "tests/test_aib_prepr.py",
];

const USAGE: &str = "usage: aib-xtask docs-only decide --event E --base SHA --head SHA [--root DIR] | rust-ci --event E --base SHA --head SHA [--root DIR] | check --base SHA --head SHA [--root DIR] | md-tests | rust-tests";

/// A yes or no, and why.
type Said = (bool, String);

/// What makes any of the questions "run everything": `Err(why)`, otherwise the changed files.
fn told<'a>(event: &str, files: Option<&'a [String]>, all: &str) -> Result<Vec<&'a str>, String> {
    if event != "pull_request" {
        return Err(format!(
            "event {event} is not a pull_request (main pushes always run {})",
            if all == "everything" {
                "everything"
            } else {
                "the Rust cells"
            }
        ));
    }
    let Some(files) = files else {
        return Err(format!("could not list the changed files; running {all}"));
    };
    let files: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| !f.trim().is_empty())
        .collect();
    if files.is_empty() {
        return Err(format!("no changed files found; running {all}"));
    }
    Ok(files)
}

fn never_light<'a>(files: &[&'a str]) -> Option<&'a str> {
    files
        .iter()
        .copied()
        .find(|f| f.trim().starts_with(NEVER_LIGHT))
}

pub fn docs_only(event: &str, files: Option<&[String]>) -> Said {
    let files = match told(event, files, "everything") {
        Ok(f) => f,
        Err(why) => return (false, why),
    };
    let code: Vec<&&str> = files.iter().filter(|f| !is_doc(f)).collect();
    match code.first() {
        Some(first) => (
            false,
            format!(
                "{} of {} changed files are not docs (first: {first})",
                code.len(),
                files.len()
            ),
        ),
        None => (true, format!("all {} changed files are docs", files.len())),
    }
}

/// `rust` says what counts as Rust: the check that `.github/**` stays out whatever it says needs it.
pub fn rust_only_as(event: &str, files: Option<&[String]>, rust: fn(&str) -> bool) -> Said {
    let files = match told(event, files, "everything") {
        Ok(f) => f,
        Err(why) => return (false, why),
    };
    if let Some(f) = never_light(&files) {
        return (false, format!("touches {f}; running everything"));
    }
    let other: Vec<&&str> = files.iter().filter(|f| !rust(f) && !is_doc(f)).collect();
    if let Some(first) = other.first() {
        return (
            false,
            format!(
                "{} of {} changed files are neither Rust nor docs (first: {first})",
                other.len(),
                files.len()
            ),
        );
    }
    let n = files.iter().filter(|f| rust(f)).count();
    if n == 0 {
        return (false, "no Rust file changed".into());
    }
    (
        true,
        format!("all {} changed files are Rust ({n}) or docs", files.len()),
    )
}

pub fn rust_only(event: &str, files: Option<&[String]>) -> Said {
    rust_only_as(event, files, is_rust)
}

pub fn in_rust_ci(path: &str) -> bool {
    let p = path.trim();
    RUST_CI_PATHS
        .iter()
        .any(|pat| match pat.strip_suffix("**") {
            Some(dir) => p.starts_with(dir),
            None => p == *pat,
        })
}

/// True = the Rust cells really run. Only "surely no Rust path" says no.
pub fn rust_ci(event: &str, files: Option<&[String]>) -> Said {
    let files = match told(event, files, "the Rust cells") {
        Ok(f) => f,
        Err(why) => return (true, why),
    };
    if let Some(f) = never_light(&files) {
        return (true, format!("touches {f}; running the Rust cells"));
    }
    let rust: Vec<&&str> = files.iter().filter(|f| in_rust_ci(f)).collect();
    match rust.first() {
        Some(first) => (
            true,
            format!(
                "{} changed file(s) on Rust paths (first: {first})",
                rust.len()
            ),
        ),
        None => (
            false,
            format!(
                "none of the {} changed files is on a Rust path",
                files.len()
            ),
        ),
    }
}

/// RUST_READ_TESTS and MD_SCAN_TESTS, each once.
pub fn rust_tests() -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for t in RUST_READ_TESTS.into_iter().chain(MD_SCAN_TESTS) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8(o.stdout).ok())
        .flatten()
}

/// The files that `base...head` (from the merge base) changed; `None` = not known.
pub fn changed_files(root: &Path, base: &str, head: &str) -> Option<Vec<String>> {
    if base.is_empty() || head.is_empty() {
        return None;
    }
    let range = format!("{base}...{head}");
    // `-z`: else git puts a name with a letter that is not ASCII in quotes, and it starts with `"`
    let out = git(root, &["diff", "--no-renames", "--name-only", "-z", &range])?;
    let all: Vec<_> = out.split('\0').filter(|f| !f.is_empty()).collect();
    // the lists are read without the spaces round a name, and a problem is said on one line: a name
    // with those is not known
    let plain = |f: &&str| f.trim_matches(space) == *f && !f.contains(char::is_control);
    let plain = all.iter().all(plain);
    plain.then(|| all.into_iter().map(str::to_owned).collect())
}

/// What Python calls a space: one check must not depend on which of the two tools ran it.
fn space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Lines as Python's `splitlines` cuts them, so a line has the number it always had.
fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if !matches!(
            c,
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            continue;
        }
        out.push(&text[from..i]);
        from = i + c.len_utf8();
        if c == '\r' && it.next_if(|(_, n)| *n == '\n').is_some() {
            from += 1;
        }
    }
    if from < text.len() {
        out.push(&text[from..]);
    }
    out
}

/// Every `](target)` or `](target "title")` of a line.
fn targets(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = line[at..].find("](") {
        let from = at + i + 2;
        at = from;
        let rest = &line[from..];
        let end = rest
            .find(|c: char| c == ')' || space(c))
            .unwrap_or(rest.len());
        if end == 0 {
            continue;
        }
        let after = &rest[end..];
        let title = after.trim_start_matches(space);
        let close = if after.starts_with(')') {
            Some(end + 1)
        } else if let Some(t) = title.strip_prefix('"') {
            // the closing quote, then `)` at once
            t.find('"')
                .filter(|q| t[q + 1..].starts_with(')'))
                .map(|q| rest.len() - t.len() + q + 2)
        } else {
            None
        };
        if let Some(n) = close {
            out.push(&rest[..end]);
            at = from + n;
        }
    }
    out
}

/// `http:`, `mailto:` and the like.
fn has_scheme(t: &str) -> bool {
    t.starts_with(|c: char| c.is_ascii_alphabetic())
        && t.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "+.-".contains(c))
            .starts_with(':')
}

/// `a/./b/../c` as text, without asking the disk.
fn flat(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            Component::ParentDir if out.has_root() => {}
            c => out.push(c),
        }
    }
    if out.as_os_str().is_empty() {
        out.push("."); // the root itself: an empty path is nowhere
    }
    out
}

/// The relative links of an .md: line number, as written, and where each leads. Not looked at:
/// what is inside a code fence, links to the web, and links inside the page.
fn links<'a>(root: &Path, rel: &str, text: &'a str) -> Vec<(usize, &'a str, PathBuf)> {
    let here = root.join(rel);
    let here = here.parent().unwrap_or(root);
    let mut out = Vec::new();
    let mut fence = false;
    for (n, line) in lines(text).into_iter().enumerate() {
        if line.trim_start_matches(space).starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        for target in targets(line) {
            let t = target.trim_matches(['<', '>']);
            if has_scheme(t) || t.starts_with('#') {
                continue;
            }
            let t = t.split(['#', '?']).next().unwrap_or("");
            if t.is_empty() {
                continue;
            }
            let dest = if t.starts_with('/') {
                root.join(t.trim_start_matches('/'))
            } else {
                here.join(t)
            };
            out.push((n + 1, target, flat(&dest)));
        }
    }
    out
}

/// What is wrong with one changed .md; one that is gone has nothing wrong.
fn check_file(root: &Path, rel: &str) -> Vec<String> {
    let path = root.join(rel);
    if !path.exists() {
        return Vec::new();
    }
    let raw = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return vec![format!("{rel}: cannot be read ({e})")],
    };
    if raw.iter().all(|b| b.is_ascii_whitespace() || *b == 0x0b) {
        return vec![format!("{rel}: empty")];
    }
    let mut bad = Vec::new();
    if raw.contains(&b'\r') {
        bad.push(format!("{rel}: CR line endings (use LF)"));
    }
    match std::str::from_utf8(&raw) {
        Ok(text) => bad.extend(
            links(root, rel, text)
                .into_iter()
                .filter(|(_, _, dest)| !dest.exists())
                .map(|(n, t, _)| format!("{rel}:{n}: broken relative link {t}")),
        ),
        Err(e) => bad.push(format!("{rel}: not UTF-8 ({e})")),
    }
    bad
}

/// After a delete or a rename every document on the list is looked at again, and any other .md for
/// links to what is gone (those may have had a broken link before).
fn after_delete(root: &Path, gone: &[&str]) -> Vec<String> {
    if gone.is_empty() {
        return Vec::new();
    }
    let Some(all) = git(root, &["ls-files", "-z", "--", "*.md"]) else {
        return vec!["cannot list the tracked .md files to re-check links after a delete".into()];
    };
    let gone: BTreeSet<PathBuf> = gone.iter().map(|d| flat(&root.join(d))).collect();
    let mut bad = Vec::new();
    for rel in all.split('\0').filter(|f| !f.is_empty()) {
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        let whole = is_doc(rel);
        for (n, t, dest) in links(root, rel, &text) {
            if whole && !dest.exists() {
                bad.push(format!("{rel}:{n}: broken relative link {t}"));
            } else if !whole && gone.contains(&dest) {
                bad.push(format!("{rel}:{n}: links to deleted file {t}"));
            }
        }
    }
    bad
}

/// `check`: the lines to print, and whether all is well.
fn check(root: &Path, files: Option<&[String]>) -> (Vec<String>, bool) {
    let (docs, why) = docs_only("pull_request", files);
    let (rust, rust_why) = rust_only("pull_request", files);
    let files = files.unwrap_or_default();
    if !docs && !rust {
        let said = format!("::error::docs check asked for, but this change is neither docs-only nor Rust-only: {why} / {rust_why}");
        return (vec![said], false);
    }
    let docs: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| is_doc(f))
        .collect();
    let mut bad: Vec<String> = docs.iter().flat_map(|f| check_file(root, f)).collect();
    let gone: Vec<&str> = docs
        .into_iter()
        .filter(|f| !root.join(f).exists())
        .collect();
    for b in after_delete(root, &gone) {
        if !bad.contains(&b) {
            bad.push(b);
        }
    }
    let ok = bad.is_empty();
    let mut out: Vec<String> = bad.iter().map(|b| format!("::error::{b}")).collect();
    out.push(format!(
        "docs check: {} file(s), {} problem(s)",
        files.len(),
        bad.len()
    ));
    (out, ok)
}

#[derive(Default)]
struct Args {
    event: Option<String>,
    base: String,
    head: String,
    root: Option<String>,
}

fn args(rest: &[String]) -> Option<Args> {
    let mut a = Args::default();
    let mut it = rest.iter();
    while let Some(x) = it.next() {
        let (k, v) = match x.split_once('=') {
            Some((k, v)) => (k, v.to_owned()),
            None => (x.as_str(), it.next()?.clone()),
        };
        match k {
            "--event" => a.event = Some(v),
            "--base" => a.base = v,
            "--head" => a.head = v,
            "--root" => a.root = Some(v),
            _ => return None,
        }
    }
    Some(a)
}

pub fn run(all: &[String]) -> u8 {
    let usage = || {
        eprintln!("{USAGE}");
        2
    };
    let Some((cmd, rest)) = all.split_first() else {
        return usage();
    };
    match (cmd.as_str(), rest) {
        ("md-tests", []) => {
            println!("{}", MD_SCAN_TESTS.join("\n"));
            return 0;
        }
        ("rust-tests", []) => {
            println!("{}", rust_tests().join("\n"));
            return 0;
        }
        _ => {}
    }
    let Some(a) = args(rest) else { return usage() };
    let root = PathBuf::from(a.root.as_deref().unwrap_or("."));
    let files = |event: &str| match event {
        "pull_request" => changed_files(&root, &a.base, &a.head),
        _ => Some(Vec::new()),
    };
    match (cmd.as_str(), &a.event) {
        ("decide", Some(event)) => {
            let files = files(event);
            let (docs, why) = docs_only(event, files.as_deref());
            let (rust, rust_why) = if docs {
                (false, "docs-only already".into())
            } else {
                rust_only(event, files.as_deref())
            };
            println!("docs_only={docs}\nrust_only={rust}");
            eprintln!("docs_only: {why}\nrust_only: {rust_why}");
            0
        }
        ("rust-ci", Some(event)) => {
            let (run, why) = rust_ci(event, files(event).as_deref());
            println!("rust_ci={run}");
            eprintln!("rust_ci: {why}");
            0
        }
        ("check", None) => {
            let (said, ok) = check(&root, files("pull_request").as_deref());
            println!("{}", said.join("\n"));
            u8::from(!ok)
        }
        _ => usage(),
    }
}

/// A list by the name docs_only.py had for it: `docs-only-ci` asks both tools the same things.
pub fn list(name: &str) -> Option<Vec<String>> {
    let l: &[&str] = match name {
        "MD_SCAN_TESTS" => &MD_SCAN_TESTS,
        "RUST_READ_TESTS" => &RUST_READ_TESTS,
        "RUST_CI_PATHS" => &RUST_CI_PATHS,
        _ => return crate::ci_scope::list(name),
    };
    Some(l.iter().map(|s| (*s).to_owned()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_push_is_never_light() {
        let md = ["docs/a.md".to_owned()];
        assert!(docs_only("pull_request", Some(&md)).0);
        assert!(!docs_only("push", Some(&md)).0);
        assert!(rust_ci("push", Some(&md)).0);
    }

    /// Git puts such a name in quotes when it is asked for lines.
    #[test]
    fn a_name_that_is_not_ascii_is_what_it_is() {
        let t = tempfile::tempdir().unwrap();
        let g = |args: &[&str]| {
            let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
            let mut c = Command::new("git");
            let c = c.arg("-C").arg(t.path()).args(who).args(args);
            assert!(c.output().unwrap().status.success(), "{args:?}");
        };
        g(&["init", "-q"]);
        g(&["commit", "-q", "--allow-empty", "-m", "a"]);
        std::fs::create_dir_all(t.path().join("crates/a")).unwrap();
        std::fs::write(t.path().join("crates/a/é.rs"), "").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "b"]);
        let files = changed_files(t.path(), "HEAD~1", "HEAD").unwrap();
        assert_eq!(files, ["crates/a/é.rs"]);
        assert!(rust_ci("pull_request", Some(&files)).0);
        std::fs::create_dir(t.path().join("\u{3000}docs")).unwrap();
        std::fs::write(t.path().join("\u{3000}docs/x.md"), "x").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "c"]);
        assert_eq!(changed_files(t.path(), "HEAD~1", "HEAD"), None);
    }

    #[test]
    fn lines_have_python_s_numbers() {
        for (text, want) in [
            ("", vec![]),
            ("a", vec!["a"]),
            ("a\n", vec!["a"]),
            ("a\r\nb\rc\n\nd", vec!["a", "b", "c", "", "d"]),
            ("a\u{b}b\u{2028}c\u{85}", vec!["a", "b", "c"]),
        ] {
            assert_eq!(lines(text), want, "{text:?}");
        }
    }

    #[test]
    fn targets_of_links() {
        for (line, want) in [
            ("[a](b.md) [c](d.md#x)", vec!["b.md", "d.md#x"]),
            ("[a](b.md \"t (x)\") ]( ](c) ](", vec!["b.md", "c"]),
            ("[a](b.md 't') [c](<d.md>)", vec!["<d.md>"]),
            ("[a](b.md \"t\" ) [a]() (x)", vec![]),
            ("![i]([z](q.png)", vec!["[z](q.png"]),
        ] {
            assert_eq!(targets(line), want, "{line}");
        }
    }

    #[test]
    fn schemes_and_flat_paths() {
        assert!(has_scheme("https://x") && has_scheme("mailto:a") && has_scheme("a+b.c-1:x"));
        assert!(!has_scheme("a/b:c") && !has_scheme("1a:x") && !has_scheme(":x"));
        assert_eq!(flat(Path::new("/r/a/../b/./c")), Path::new("/r/b/c"));
        assert_eq!(flat(Path::new("a/../../b")), Path::new("../b"));
        assert_eq!(flat(Path::new("/../b")), Path::new("/b"));
        assert_eq!(flat(Path::new("./docs/..")), Path::new("."));
    }

    #[test]
    fn github_is_never_light_whatever_counts_as_rust() {
        let f = |l: &[&str]| -> Vec<String> { l.iter().map(|s| (*s).to_owned()).collect() };
        let any = |_: &str| true;
        assert!(rust_only_as("pull_request", Some(&f(&["x"])), any).0);
        for l in [&[".github/a"][..], &["crates/a.rs", ".github/a"]] {
            assert!(!rust_only_as("pull_request", Some(&f(l)), any).0, "{l:?}");
        }
    }
}
