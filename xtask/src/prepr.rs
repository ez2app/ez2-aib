//! `aib-xtask prepr [--repo DIR] [--base REF] [--run-tests] [--json]`: the checklist before a pull
//! request (DECISION-7 A, 11-08), called by hand (Andy 12-22: Python that AIB 2.0 needs is
//! rewritten in Rust; was `aib/tools/verify/prepr.py`).
//!
//! Each item says pass, fail or `not_run`, with the reason, the scope, the tool's version and the
//! real exit code. `not_run` is never green. The tests are long and need the machine lease, so
//! without `--run-tests` they are not run. What only a person can check is listed with what to do.
//! Nothing is installed: a tool or target that is missing is `not_run`.
//!
//! Not as in the Python one:
//! - which files are Rust is asked of this workspace's own list (`docs_only`), so it answers for
//!   this repo only;
//! - item 10 looked for a new `subprocess` call with its own timeout. Python may only go away now
//!   (R1), so it asks for that instead: any added or changed Python file is a fail.
//!
//! exit: 1 an item failed, 2 wrong use, else 0.

use crate::{ci_scope, docs_only, no_new_python};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const WINDOWS: &str = "x86_64-pc-windows-msvc";
/// Characters of output kept for one item.
const TAIL: usize = 600;
/// `aib test`: every selected test was skipped, and: somebody else has the machine to himself.
const ALL_SKIPPED: i32 = 4;
const EXCLUSIVE: i32 = 5;
/// `aib test` stops a test that hangs by itself; the time for the whole run is only a last resort
/// (3600 s stopped healthy ones, #494 L7).
const ONE_TEST_S: &str = "900";
const ALL_TESTS_S: u64 = 6 * 3600;
const COMMAND_S: u64 = 3600;

const BY_HAND: [(u8, &str); 7] = [
    (3, "time / concurrency / async / random tests: rerun each new one >= 5 times and record every result"),
    (4, "knives: cargo --no-fail-fast, one knife at a time, the target assertion really red (not timeout), restore and keep the real exit code; a positive flow too"),
    (5, "locks / claims / do-once: dead, alive and well, alive but slow, unknown; pid reuse; hand-over between check and action; multi-process barrier test; fail closed"),
    (6, "metrics / threshold formulas: miss 1, extra 1, miss 1 + extra 1, merged, duplicate counterexamples; identity coverage apart from the count proxy"),
    (7, "PR text: compare with the old behaviour item by item, write only what was verified, mark UNVERIFIED"),
    (8, "dm: read RESULT stage (sort-queued is queued, not delivered); close with evidence for the right PR + head"),
    (9, "background watchers: pid, last output, real exit code, timeout class; empty output is not done"),
];

/// A command and its limit in seconds to its exit and what it said. No exit: it could not start or
/// was stopped, and what it said is why. Tests put another in its place.
type Runner<'a> = &'a mut dyn FnMut(&[String], u64) -> (Option<i32>, String);

fn words(cmd: &[&str]) -> Vec<String> {
    cmd.iter().map(|s| (*s).to_owned()).collect()
}

/// In a process group of its own; over the limit the whole tree is stopped.
fn run_in(repo: &Path, cmd: &[String], limit: u64) -> (Option<i32>, String) {
    match aib_knife::runner::run_plain(repo, cmd, limit) {
        Err(e) => (None, format!("not found: {} ({e})", cmd[0])),
        Ok(r) => {
            let out = r.output.unwrap_or_default();
            if r.timed_out {
                (None, format!("timed out after {limit}s\n{out}"))
            } else if r.rc.is_none() {
                (None, format!("stopped before it ended\n{out}"))
            } else {
                (r.rc, out)
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Item {
    item: u8,
    name: String,
    status: &'static str,
    reason: String,
    scope: String,
    version: String,
    rc: Option<i32>,
    cmd: String,
    tail: String,
}

impl Item {
    fn new(item: u8, name: &str, status: &'static str, reason: impl Into<String>) -> Self {
        Self {
            item,
            name: name.to_owned(),
            status,
            reason: reason.into(),
            ..Self::default()
        }
    }

    /// A command that ran: only its exit 0 is a pass.
    fn ran(item: u8, name: &str, cmd: &[String], (rc, out): (Option<i32>, String)) -> Self {
        let (status, reason) = match rc {
            Some(0) => ("pass", String::new()),
            Some(_) => ("fail", String::new()),
            None => ("not_run", out.clone()),
        };
        let from = out.chars().count().saturating_sub(TAIL);
        Self {
            rc,
            cmd: cmd.join(" "),
            tail: out.chars().skip(from).collect(),
            ..Self::new(item, name, status, reason)
        }
    }

    fn json(&self) -> Value {
        json!({"item": self.item, "name": self.name, "status": self.status, "reason": self.reason,
            "scope": self.scope, "version": self.version, "rc": self.rc, "cmd": self.cmd, "tail": self.tail})
    }

    fn text(&self) -> String {
        use std::fmt::Write as _;
        let status = self.status.to_uppercase();
        let mut s = format!(
            "[{status:<7}] {} {:<34} {}",
            self.item, self.name, self.reason
        );
        if let Some(rc) = self.rc {
            let _ = write!(s, "  rc={rc}");
        }
        s.truncate(s.trim_end().len());
        for (key, v) in [
            ("scope", &self.scope),
            ("version", &self.version),
            ("cmd", &self.cmd),
        ] {
            if !v.is_empty() {
                let _ = write!(s, "\n            {key}: {v}");
            }
        }
        let shown = self.status == "fail" || (self.status == "not_run" && self.rc.is_some());
        if shown && !self.tail.is_empty() {
            let _ = write!(
                s,
                "\n            {}",
                self.tail.trim().replace('\n', "\n            ")
            );
        }
        s
    }
}

/// What differs from the merge base with `base`: committed, uncommitted and new files.
fn changed(repo: &Path, base: &str) -> Result<BTreeSet<String>, String> {
    let range = format!("{base}...HEAD");
    let mut all = BTreeSet::new();
    for args in [
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "-z",
            "--name-only",
            &range,
        ][..],
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "-z",
            "--name-only",
            "HEAD",
        ],
        &["ls-files", "-z", "--others", "--exclude-standard"],
    ] {
        let out = no_new_python::git(repo, args)?;
        let names = out.split(|b| *b == 0).filter(|n| !n.is_empty());
        all.extend(names.map(|n| String::from_utf8_lossy(n).into_owned()));
    }
    Ok(all)
}

fn is_rust(path: &str) -> bool {
    docs_only::in_rust_ci(path) || ci_scope::is_rust(path)
}

/// The members that build without C, and those that do not with the C packages they pull in.
type Split = (Vec<String>, BTreeMap<String, BTreeSet<String>>);

/// A package that declares `links` builds C. From `cargo metadata` for the Windows target.
fn windows_split(meta: &Value) -> Option<Split> {
    let list = |v: &Value| v.as_array().cloned();
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let (mut names, mut deps) = (BTreeMap::new(), BTreeMap::new());
    for p in list(&meta["packages"])? {
        names.insert(text(&p["id"])?, (text(&p["name"])?, !p["links"].is_null()));
    }
    for n in list(&meta["resolve"]["nodes"])? {
        let of: Option<Vec<String>> = list(&n["deps"])?.iter().map(|d| text(&d["pkg"])).collect();
        deps.insert(text(&n["id"])?, of?);
    }
    let (mut pure, mut with_c) = (Vec::new(), BTreeMap::new());
    for m in list(&meta["workspace_members"])? {
        let member = text(&m)?;
        let (mut seen, mut next, mut c) = (BTreeSet::new(), vec![member.clone()], BTreeSet::new());
        while let Some(id) = next.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            match names.get(&id) {
                Some((name, true)) if id != member => {
                    c.insert(name.clone());
                }
                _ => {}
            }
            next.extend(deps.get(&id).into_iter().flatten().cloned());
        }
        let name = names.get(&member)?.0.clone();
        if c.is_empty() {
            pure.push(name);
        } else {
            with_c.insert(name, c);
        }
    }
    pure.sort();
    Some((pure, with_c))
}

fn clippy(front: &[String], members: &[&String]) -> Vec<String> {
    let mut cmd = words(&["cargo"]);
    cmd.extend(front.iter().cloned());
    cmd.push("clippy".to_owned());
    for m in members {
        cmd.extend(["-p".to_owned(), (*m).clone()]);
    }
    cmd.extend(words(&["--target", WINDOWS, "--all-targets", "--locked"]));
    cmd
}

fn rust_items(repo: &Path, tests: bool, run: Runner<'_>) -> Vec<Item> {
    let windows = format!("rust clippy ({WINDOWS})");
    let version = words(&["cargo", "--version"]);
    let (rc, ver) = run(&version, COMMAND_S);
    let ver = ver.trim().to_owned();
    if rc != Some(0) {
        let why = format!("cargo not available ({ver})");
        let names = ["rust fmt", "rust clippy (host)", &windows, "cargo test"];
        return names
            .map(|n| Item::new(1, n, "not_run", why.clone()))
            .to_vec();
    }
    let mut out = Vec::new();
    let one = |name: &str, scope: &str, cmd: &[String], run: Runner<'_>| Item {
        scope: scope.to_owned(),
        version: ver.clone(),
        ..Item::ran(1, name, cmd, run(cmd, COMMAND_S))
    };
    let strict = words(&["--", "-D", "warnings"]);
    out.push(one(
        "rust fmt",
        "workspace",
        &words(&["cargo", "fmt", "--all", "--check"]),
        run,
    ));
    let mut host = words(&[
        "cargo",
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
    ]);
    host.extend(strict.clone());
    out.push(one("rust clippy (host)", "workspace", &host, run));
    let (rc, targets) = run(
        &words(&["rustup", "target", "list", "--installed"]),
        COMMAND_S,
    );
    if rc != Some(0) || !targets.split_whitespace().any(|t| t == WINDOWS) {
        let why = format!("target {WINDOWS} not installed (not installed for you)");
        out.push(Item::new(1, &windows, "not_run", why));
    } else {
        let ask = [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            WINDOWS,
        ];
        let (rc, meta) = run(&words(&ask), COMMAND_S);
        // what cargo says beside it on the way (a lock it waits for) stands on lines of its own
        let meta = meta
            .lines()
            .find(|l| l.starts_with('{'))
            .unwrap_or_default();
        let split = serde_json::from_str(meta)
            .ok()
            .and_then(|m| windows_split(&m));
        match split.filter(|_| rc == Some(0)) {
            Some((pure, with_c)) if !pure.is_empty() => {
                let mut scope = format!("only {}", pure.join(", "));
                if !with_c.is_empty() {
                    let of = |(m, c): (&String, &BTreeSet<String>)| {
                        format!("{m} ({})", c.iter().cloned().collect::<Vec<_>>().join("+"))
                    };
                    let of: Vec<String> = with_c.iter().map(of).collect();
                    scope += "; members that build C are covered by the fakecc item: ";
                    scope += &of.join(", ");
                }
                let mut cmd = clippy(&[], &pure.iter().collect::<Vec<_>>());
                cmd.extend(strict.clone());
                out.push(one(&windows, &scope, &cmd, run));
                if !with_c.is_empty() {
                    let members: Vec<&String> = with_c.keys().collect();
                    out.push(fake_cc(repo, &members, &ver, &strict, run));
                }
            }
            _ => {
                let rc = rc.map_or("none".to_owned(), |n| n.to_string());
                let why = format!("cargo metadata rc {rc} / not to be read / no member without C");
                out.push(Item::new(1, &windows, "not_run", why));
            }
        }
    }
    let test = words(&["cargo", "test", "--workspace", "--locked", "--no-fail-fast"]);
    out.push(if tests {
        one("cargo test", "workspace", &test, run)
    } else {
        Item::new(
            1,
            "cargo test",
            "not_run",
            "needs --run-tests (take the lease first)",
        )
    });
    out
}

/// Clippy for Windows of the members that build C, with a compiler that writes empty files. Nothing
/// is linked or run, so its pass never says more than that.
fn fake_cc(
    repo: &Path,
    members: &[&String],
    ver: &str,
    strict: &[String],
    run: Runner<'_>,
) -> Item {
    let name = format!("rust clippy ({WINDOWS}, fakecc)");
    let fake = repo.join("scripts/dev/fakecc-msvc.sh");
    if !fake.is_file() {
        let why = format!("{} is missing", fake.display());
        return Item::new(1, &name, "not_run", why);
    }
    let names: Vec<&str> = members.iter().map(|m| m.as_str()).collect();
    let mut front = Vec::new();
    for tool in ["CC", "AR"] {
        let at = Value::from(fake.to_string_lossy()); // a JSON text is a TOML text
        let key = format!("env.{tool}_{}", WINDOWS.replace('-', "_"));
        // each in words of its own: cargo takes no `{...}` here
        for set in [format!("{key}.value={at}"), format!("{key}.force=true")] {
            front.extend(["--config".to_owned(), set]);
        }
    }
    let mut cmd = clippy(&front, members);
    let target = repo.join("target-wincheck.noindex");
    cmd.extend([
        "--target-dir".to_owned(),
        target.to_string_lossy().into_owned(),
    ]);
    cmd.extend(strict.iter().cloned());
    Item {
        scope: format!(
            "only {}; type check + clippy with a fake C compiler, tests still need CI Windows",
            names.join(", ")
        ),
        version: ver.to_owned(),
        ..Item::ran(1, &name, &cmd, run(&cmd, COMMAND_S))
    }
}

/// The 1.x tests a change selects, by `aib test` as long as it is here.
fn aib_test(repo: &Path, base: &str, tests: bool, run: Runner<'_>) -> Item {
    let name = "aib test --changed";
    if !repo.join("bin/aib").is_file() {
        return Item::new(2, name, "not_run", "no bin/aib in this repo");
    }
    if !tests {
        return Item::new(
            2,
            name,
            "not_run",
            "needs --run-tests (take the lease first)",
        );
    }
    // its words are read below, so in one language
    let front = [
        "env",
        "EZ2_AIB_LOCALE=en",
        "python3",
        "bin/aib",
        "test",
        "--repo",
        ".",
    ];
    let mut cmd = words(&front);
    cmd.extend(words(&[
        "--changed",
        "--base",
        base,
        "--timeout",
        ONE_TEST_S,
    ]));
    let (rc, out) = run(&cmd, ALL_TESTS_S);
    let why = match rc {
        Some(0) if out.contains("Nothing was run") => "the changes select no tests (not green)",
        Some(ALL_SKIPPED) => "every selected test was skipped (aib test rc 4): nothing verified",
        Some(EXCLUSIVE) => {
            "machine held exclusively by someone else (aib test rc 5); run again later"
        }
        _ => return Item::ran(2, name, &cmd, (rc, out)),
    };
    Item {
        status: "not_run",
        reason: why.to_owned(),
        ..Item::ran(2, name, &cmd, (rc, out))
    }
}

/// Python may only go away: nothing added or changed in the commits (but for what the list of
/// `base` allows), nor beside them.
fn python(repo: &Path, base: &str, files: &BTreeSet<String>) -> Item {
    let name = "no new Python";
    let said = no_new_python::list_at(repo, base)
        .and_then(|list| no_new_python::refused(repo, base, "HEAD", &list))
        .and_then(|mut bad| {
            let mut now = no_new_python::git(
                repo,
                &["diff", "--no-ext-diff", "-z", "--name-only", "HEAD"],
            )?;
            now.extend(no_new_python::git(
                repo,
                &["ls-files", "-z", "--others", "--exclude-standard"],
            )?);
            for f in now.split(|b| *b == 0) {
                let f = String::from_utf8_lossy(f).into_owned();
                if no_new_python::is_python(&f) && repo.join(&f).exists() {
                    bad.push(format!("{f}: not committed yet"));
                }
            }
            Ok(bad)
        });
    match said {
        Err(e) => Item::new(10, name, "not_run", format!("could not check: {e}")),
        Ok(bad) if !bad.is_empty() => Item::new(10, name, "fail", bad.join("; ")),
        Ok(_) if files.iter().any(|f| no_new_python::is_python(f)) => {
            Item::new(10, name, "pass", "Python only goes away, or is on the list")
        }
        Ok(_) => Item::new(10, name, "not_run", "not applicable: no Python change"),
    }
}

fn collect(
    repo: &Path,
    base: &str,
    tests: bool,
    run: Runner<'_>,
) -> (Option<BTreeSet<String>>, Vec<Item>) {
    let files = match changed(repo, base) {
        Ok(f) => f,
        Err(e) => return (None, vec![Item::new(0, "changed files", "fail", e)]),
    };
    let mut items = if files.iter().any(|f| is_rust(f)) {
        rust_items(repo, tests, run)
    } else {
        vec![Item::new(
            1,
            "rust",
            "not_run",
            "not applicable: no Rust change",
        )]
    };
    let other = |f: &String| !is_rust(f) && !f.ends_with(".md");
    items.push(if files.iter().any(other) {
        aib_test(repo, base, tests, run)
    } else if !files.is_empty() && !files.iter().any(|f| is_rust(f)) {
        Item::new(
            2,
            "docs",
            "not_run",
            "not applicable: docs only; run the doc's own check",
        )
    } else {
        Item::new(
            2,
            "aib test --changed",
            "not_run",
            "not applicable: no change outside Rust",
        )
    });
    items.push(python(repo, base, &files));
    for (n, what) in BY_HAND {
        items.push(Item::new(
            n,
            "manual",
            "not_run",
            format!("by hand: {what}"),
        ));
    }
    (Some(files), items)
}

pub fn run(args: &[String]) -> u8 {
    let (mut repo, mut base) = (".", "origin/main");
    let (mut tests, mut as_json) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--run-tests" => tests = true,
            "--json" => as_json = true,
            "--repo" | "--base" => match it.next() {
                Some(v) if !v.starts_with('-') && a == "--repo" => repo = v,
                Some(v) if !v.starts_with('-') => base = v,
                _ => return usage(),
            },
            _ => return usage(),
        }
    }
    let root = match std::path::absolute(repo) {
        Ok(r) if r.is_dir() => r,
        _ => return usage(),
    };
    let (files, items) = collect(&root, base, tests, &mut |cmd, s| run_in(&root, cmd, s));
    let failed = items.iter().any(|i| i.status == "fail");
    if as_json {
        let items: Vec<Value> = items.iter().map(Item::json).collect();
        println!(
            "{:#}",
            json!({"repo": root.to_string_lossy(), "base": base, "files": files, "items": items, "failed": failed})
        );
    } else {
        let n = files.map_or("?".to_owned(), |f| f.len().to_string());
        println!(
            "aib prepr  repo={}  base={base}  changed files={n}",
            root.display()
        );
        for i in &items {
            println!("{}", i.text());
        }
        let word = if failed { "FAILED" } else { "no failures" };
        println!("not_run is not green. {word}");
    }
    u8::from(failed)
}

fn usage() -> u8 {
    eprintln!("usage: aib-xtask prepr [--repo DIR] [--base REF] [--run-tests] [--json]");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    type Answers<'a> = Vec<(&'a str, (Option<i32>, &'a str))>;

    /// Answers by how the command begins (the last one that fits), and keeps what was asked.
    fn fake<'a>(
        answers: Answers<'static>,
        asked: &'a mut Vec<String>,
    ) -> impl FnMut(&[String], u64) -> (Option<i32>, String) + 'a {
        move |cmd, _| {
            let cmd = cmd.join(" ");
            let is = answers.iter().rev().find(|(k, _)| cmd.starts_with(k));
            asked.push(cmd.clone());
            is.map_or((Some(0), String::new()), |(_, (rc, out))| {
                (*rc, (*out).to_owned())
            })
        }
    }

    const META: &str = r#"    Blocking waiting for file lock
{"packages":[{"id":"core","name":"core","links":null},{"id":"store","name":"store","links":null},
{"id":"daemon","name":"daemon","links":null},{"id":"lite","name":"libsqlite3-sys","links":"sqlite3"},{"id":"libc","name":"libc","links":null}],
"workspace_members":["core","store","daemon"],"resolve":{"nodes":[{"id":"core","deps":[{"pkg":"libc"}]},{"id":"store","deps":[{"pkg":"lite"}]},
{"id":"daemon","deps":[{"pkg":"store"},{"pkg":"core"}]},{"id":"lite","deps":[]},{"id":"libc","deps":[]}]}}"#;

    fn fine(more: Answers<'static>) -> Answers<'static> {
        let meta: &'static str = Box::leak(
            META.replace("},\n{", "},{")
                .replace("],\n\"", "],\"")
                .into_boxed_str(),
        );
        let mut a = vec![
            ("cargo --version", (Some(0), "cargo 1.99.1\n")),
            (
                "rustup target",
                (Some(0), "aarch64-apple-darwin\nx86_64-pc-windows-msvc\n"),
            ),
            ("cargo metadata", (Some(0), meta)),
        ];
        a.extend(more);
        a
    }

    fn rust(more: Answers<'static>, tests: bool) -> (Vec<Item>, Vec<String>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut asked = Vec::new();
        let items = rust_items(root, tests, &mut fake(fine(more), &mut asked));
        (items, asked)
    }

    fn named<'a>(items: &'a [Item], name: &str) -> &'a Item {
        items.iter().find(|i| i.name == name).unwrap()
    }

    const WIN: &str = "rust clippy (x86_64-pc-windows-msvc)";
    const FAKE: &str = "rust clippy (x86_64-pc-windows-msvc, fakecc)";

    #[test]
    fn windows_clippy_says_which_members_it_leaves_to_the_fake_compiler() {
        let (items, asked) = rust(vec![], false);
        let w = named(&items, WIN);
        assert_eq!((w.status, w.rc), ("pass", Some(0)));
        assert_eq!(
            w.scope,
            "only core; members that build C are covered by the fakecc item: daemon (libsqlite3-sys), store (libsqlite3-sys)"
        );
        assert!(asked
            .iter()
            .any(|c| c.starts_with("cargo clippy -p core --target")));
        let f = named(&items, FAKE);
        assert_eq!(f.status, "pass");
        assert_eq!(
            f.scope,
            "only daemon, store; type check + clippy with a fake C compiler, tests still need CI Windows"
        );
        for part in [
            "--config env.CC_x86_64_pc_windows_msvc.value=",
            "--config env.AR_x86_64_pc_windows_msvc.force=true",
            "fakecc-msvc.sh",
            "clippy -p daemon -p store --target",
            "target-wincheck.noindex -- -D warnings",
        ] {
            assert!(f.cmd.contains(part), "{part}: {}", f.cmd);
        }
        let red = "clippy";
        let (items, _) = rust(vec![("cargo --config", (Some(101), red))], false);
        let f = named(&items, FAKE);
        assert_eq!((f.status, f.rc, f.tail.as_str()), ("fail", Some(101), red));
        let mut none = Vec::new();
        let items = rust_items(
            Path::new("/nowhere"),
            false,
            &mut fake(fine(vec![]), &mut none),
        );
        assert_eq!(named(&items, FAKE).status, "not_run");
    }

    #[test]
    fn a_missing_tool_or_target_is_not_run_and_nothing_is_installed() {
        let (items, asked) = rust(vec![("cargo --version", (None, "not found: cargo"))], true);
        assert_eq!(items.len(), 4);
        assert!(items
            .iter()
            .all(|i| i.status == "not_run" && i.reason.contains("not found")));
        assert_eq!(asked.len(), 1);
        for (how, answer) in [
            ("rustup target", (Some(0), "aarch64-apple-darwin\n")),
            ("rustup target", (None, "not found: rustup")),
            ("cargo metadata", (Some(101), "")),
            ("cargo metadata", (Some(0), "{}")),
            ("cargo metadata", (Some(0), "no json")),
        ] {
            let (items, asked) = rust(vec![(how, answer)], false);
            assert_eq!(named(&items, WIN).status, "not_run", "{how} {answer:?}");
            let puts = |c: &String| c.contains(" add") || c.contains("install ");
            assert!(!asked.iter().any(puts), "{asked:?}");
        }
    }

    #[test]
    fn a_red_check_fails_with_its_own_exit_code_and_no_answer_is_not_run() {
        let (items, _) = rust(vec![("cargo fmt", (Some(1), "Diff in src/x.rs"))], false);
        let fmt = named(&items, "rust fmt");
        assert_eq!((fmt.status, fmt.rc), ("fail", Some(1)));
        assert!(fmt.text().contains("[FAIL   ] 1 rust fmt") && fmt.text().contains("Diff in"));
        let (items, _) = rust(vec![("cargo fmt", (None, "timed out after 1s"))], false);
        let fmt = named(&items, "rust fmt");
        assert_eq!((fmt.status, fmt.rc), ("not_run", None));
        assert!(fmt.reason.contains("timed out"));
    }

    #[test]
    fn tests_are_run_only_when_asked_for_and_to_the_end() {
        let (items, asked) = rust(vec![], false);
        assert_eq!(named(&items, "cargo test").status, "not_run");
        assert!(!asked.iter().any(|c| c.starts_with("cargo test")));
        let (items, _) = rust(
            vec![("cargo test", (Some(101), "test result: FAILED"))],
            true,
        );
        let t = named(&items, "cargo test");
        assert_eq!((t.status, t.rc), ("fail", Some(101)));
        assert!(t.cmd.contains("--no-fail-fast"));
    }

    #[test]
    fn aib_test_that_ran_nothing_is_not_green() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for (rc, out, status) in [
            (Some(0), "4 passed", "pass"),
            (Some(1), "1 failed", "fail"),
            (
                Some(0),
                "Your changes select no tests. Nothing was run",
                "not_run",
            ),
            (Some(5), "machine held exclusively by bb7dc", "not_run"),
            (Some(4), "3 skipped", "not_run"),
            (None, "not found: python3", "not_run"),
        ] {
            let mut limit = 0;
            let i = aib_test(root, "origin/main", true, &mut |cmd, s| {
                assert!(cmd
                    .join(" ")
                    .contains("--changed --base origin/main --timeout 900"));
                limit = s;
                (rc, out.to_owned())
            });
            assert_eq!((i.status, i.rc), (status, rc), "{out}");
            assert!(i.tail.contains(out));
            assert!(limit > 3685, "aib test stops a hung test itself");
        }
        let mut never = |_: &[String], _| panic!("nothing is run");
        assert_eq!(aib_test(root, "b", false, &mut never).status, "not_run");
    }

    /// A repo with one commit called `base` that holds these files.
    fn repo(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(&dir, &["init", "-q"]);
        for f in files {
            put(&dir, f, "1\n");
        }
        commit(&dir);
        git(&dir, &["branch", "base"]);
        dir
    }

    fn put(dir: &tempfile::TempDir, f: &str, text: &str) {
        let at = dir.path().join(f);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    fn git(dir: &tempfile::TempDir, args: &[&str]) {
        let mut c = std::process::Command::new("git");
        c.arg("-C").arg(dir.path());
        c.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
        assert!(c.args(args).status().unwrap().success());
    }

    fn commit(dir: &tempfile::TempDir) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn status(dir: &tempfile::TempDir) -> Vec<(u8, &'static str, String)> {
        let mut asked = Vec::new();
        let items = collect(
            dir.path(),
            "base",
            false,
            &mut fake(fine(vec![]), &mut asked),
        )
        .1;
        let of = items.into_iter().filter(|i| i.name != "manual");
        of.map(|i| (i.item, i.status, i.reason)).collect()
    }

    #[test]
    fn which_checks_apply() {
        let old = [no_new_python::LIST, "docs/a.md", "old.py", "bin/aib"];
        let not = |s: &str| format!("not applicable: {s}");
        for (file, rust, second) in [
            (
                "docs/a.md",
                false,
                not("docs only; run the doc's own check"),
            ),
            ("crates/x/src/a.rs", true, not("no change outside Rust")),
            ("Cargo.lock", true, not("no change outside Rust")),
            (
                "apps/web/x.js",
                false,
                "needs --run-tests (take the lease first)".into(),
            ),
        ] {
            for committed in [true, false] {
                let dir = repo(&old);
                put(&dir, file, "2\n");
                if committed {
                    commit(&dir);
                }
                let s = status(&dir);
                let first = s.iter().find(|i| i.0 == 1).unwrap();
                assert_eq!(first.2 != not("no Rust change"), rust, "{file} {s:?}");
                assert_eq!(s.iter().find(|i| i.0 == 2).unwrap().2, second, "{file}");
            }
        }
        // a base that is not there is a fail, and nothing else is said
        let dir = repo(&["a"]);
        let (files, items) = collect(dir.path(), "gone", false, &mut |_, _| {
            panic!("nothing is run")
        });
        assert!(files.is_none());
        assert_eq!((items.len(), items[0].status), (1, "fail"));
    }

    #[test]
    fn python_may_only_go_away() {
        let ten = |dir: &tempfile::TempDir| {
            let s = status(dir);
            let i = s.iter().find(|i| i.0 == 10).unwrap();
            (i.1, i.2.clone())
        };
        let new = || {
            let dir = repo(&["old.py", "a.txt"]);
            put(&dir, no_new_python::LIST, "# none\n");
            commit(&dir);
            git(&dir, &["branch", "-f", "base"]);
            dir
        };
        let dir = new();
        assert_eq!(ten(&dir).0, "not_run", "nothing changed");
        put(&dir, "a.pyi", "x\n");
        assert_eq!(ten(&dir), ("fail", "a.pyi: not committed yet".into()));
        commit(&dir);
        assert_eq!(ten(&dir).0, "fail");
        let dir = new();
        put(&dir, "old.py", "2\n");
        assert_eq!(ten(&dir).0, "fail", "changed and not committed");
        std::fs::remove_file(dir.path().join("old.py")).unwrap();
        assert_eq!(ten(&dir).0, "pass", "it goes");
        commit(&dir);
        assert_eq!(ten(&dir).0, "pass");
        let dir = repo(&["old.py"]); // no list to ask
        put(&dir, "a.txt", "1");
        assert_eq!(ten(&dir).0, "not_run");
    }

    #[test]
    fn a_command_over_its_limit_or_not_there_has_no_exit() {
        let here = Path::new(".");
        let (rc, out) = run_in(here, &words(&["no-such-program-ed7"]), 5);
        assert!(
            rc.is_none() && out.starts_with("not found: no-such-program-ed7"),
            "{out}"
        );
        let (rc, out) = run_in(here, &words(&["git", "--version"]), 30);
        assert!(rc == Some(0) && out.starts_with("git version"), "{out}");
        // it waits for more to come on its own input: a port nobody writes to
        let wait = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("git://{}/x", wait.local_addr().unwrap());
        let (rc, out) = run_in(here, &words(&["git", "ls-remote", &at]), 1);
        assert!(
            rc.is_none() && out.starts_with("timed out after 1s"),
            "{rc:?} {out}"
        );
    }

    #[test]
    fn wrong_use() {
        for bad in [
            &["--base"][..],
            &["--repo", "/no/such/folder"],
            &["x"],
            &["--base", "--json"],
        ] {
            assert_eq!(run(&words(bad)), 2, "{bad:?}");
        }
    }
}
