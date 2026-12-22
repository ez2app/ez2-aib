//! `aib-xtask suite-run`: the whole test suite of one commit, with the environment checked in
//! this process, every test accounted for, and the disk looked after (DESIGN-disk-batch r2).
//!
//! - **Enough room (60 GB)**: one `cargo test --workspace --locked --no-fail-fast`.
//! - **Less, or `--batched`**: the same command in groups of targets (`--lib`, `--bin …`,
//!   `--test …`, `--doc`), never `-p`: a package tested alone is compiled with other features
//!   and is another program. After a group its test programs are deleted, nothing else is. Until
//!   the maintainer says otherwise a run in groups is an early look, never evidence.
//! - **Nothing goes missing**: the targets come from `cargo metadata` before anything is built
//!   and each is in exactly one group; each test program is asked for its list and the list is
//!   compared, name by name, with what ran.
//! - **A full disk**: what ended while the disk was below the floor did not run, green or red. The
//!   group is split and run again; both runs stay in the record, a red of the first one by name.
//! - **What a machine lacks**: a test of `docs/policy/test-needs.tsv` (read from the commit) whose
//!   need is not there counts as not run, green or red; so the run is no evidence.
//!
//! - **Never beside another run**: somebody else's cargo, a lease that is not ours or has run out: it
//!   does not start, `--early` or not.
//! - **Asked to stop, or short of disk on the way**: the cargo it started is stopped with all its
//!   children, and nothing else is.
//!
//! Exit: 0 all green and fit as evidence, 1 a red, a test that did not run, or a count that does
//! not add up, 2 a bad call, 3 nothing red but no evidence (`NOT-EVIDENCE` says why), 4 the
//! environment does not fit and nothing ran, 5 stopped for lack of disk. Asked to stop: 1, and no
//! `SUITE.json`.

use crate::env_check::{self, For, Report};
use aib_knife::{needs, room, run_watched, stop, Watched};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const USAGE: &str = "aib-xtask suite-run --commit SHA40 --out DIR [--root DIR] [--lease RUN_ID] [--early] [--batched] [--floor-gb N] [--budget-gb N]";

/// The most targets of one group.
const GROUP_MAX: usize = 40;
/// How often the disk is looked at while cargo works.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// What a run that was asked to stop says.
const ASKED: &str = "asked to stop: what it started was stopped, nothing is settled";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Lib,
    Bin,
    Test,
    Doc,
}

impl Kind {
    /// As `aib_knife::needs::KINDS` writes it.
    fn word(self) -> &'static str {
        match self {
            Kind::Lib => "lib",
            Kind::Bin => "bin",
            Kind::Test => "test",
            Kind::Doc => "doc",
        }
    }
}

/// One thing `cargo test` runs tests of.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    pub package: String,
    pub kind: Kind,
    pub name: String,
}

impl Target {
    fn id(&self) -> String {
        format!("{}::{}::{}", self.package, self.kind.word(), self.name)
    }
}

/// Every target the whole suite runs, from `cargo metadata --no-deps`. What this does not know
/// how to account for is an error, never left out without a word. With them, the targets whose
/// manifest switches their tests off, to be said.
pub fn targets(
    meta: &Value,
    manifest_text: impl Fn(&str) -> Option<String>,
) -> Result<(Vec<Target>, Vec<String>), String> {
    let mut out = Vec::new();
    let mut off = Vec::new();
    for p in meta["packages"]
        .as_array()
        .ok_or("cargo metadata: no packages")?
    {
        let package = p["name"]
            .as_str()
            .ok_or("cargo metadata: a package with no name")?;
        let manifest = p["manifest_path"].as_str().unwrap_or("");
        let text =
            manifest_text(manifest).ok_or(format!("{package}: its Cargo.toml was not read"))?;
        if text
            .lines()
            .any(|l| l.replace(' ', "").starts_with("harness=false"))
        {
            return Err(format!(
                "{package}: harness = false: its tests cannot be listed"
            ));
        }
        for t in p["targets"].as_array().into_iter().flatten() {
            let name = t["name"].as_str().unwrap_or("").to_owned();
            let at = format!("{package}: target {name}");
            let kinds: Vec<&str> = t["kind"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let runs = t["test"]
                .as_bool()
                .ok_or(format!("{at}: cargo does not say whether it has tests"))?;
            if runs
                && t["required-features"]
                    .as_array()
                    .is_some_and(|f| !f.is_empty())
            {
                return Err(format!(
                    "{at}: needs a feature, cargo leaves it out without a word"
                ));
            }
            let mut add = |kind| {
                out.push(Target {
                    package: package.to_owned(),
                    kind,
                    name: name.clone(),
                });
            };
            let kind = match kinds.first().copied() {
                Some("custom-build") => continue,
                Some("lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro") => Kind::Lib,
                Some("bin") => Kind::Bin,
                Some("test") => Kind::Test,
                other => return Err(format!("{at}: kind {other:?} is not one this accounts for")),
            };
            if runs {
                add(kind);
            } else {
                off.push(at);
            }
            if kind == Kind::Lib && t["doctest"].as_bool().unwrap_or(false) {
                add(Kind::Doc);
            }
        }
    }
    out.sort();
    let n = out.len();
    out.dedup();
    if n != out.len() || out.is_empty() {
        return Err("cargo metadata: the same target twice, or none".into());
    }
    Ok((out, off))
}

/// What one cargo call runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Whole,
    Lib,
    Bins(Vec<String>),
    Tests(Vec<String>),
    Doc,
}

impl Pick {
    pub fn args(&self) -> Vec<String> {
        let each = |flag: &str, names: &[String]| {
            names
                .iter()
                .flat_map(|n| [flag.to_owned(), n.clone()])
                .collect()
        };
        match self {
            Pick::Whole => vec![],
            Pick::Lib => vec!["--lib".into()],
            Pick::Bins(n) => each("--bin", n),
            Pick::Tests(n) => each("--test", n),
            Pick::Doc => vec!["--doc".into()],
        }
    }

    /// `--test cli` runs the target `cli` of every package that has one.
    fn has(&self, t: &Target) -> bool {
        match self {
            Pick::Whole => true,
            Pick::Lib => t.kind == Kind::Lib,
            Pick::Bins(n) => t.kind == Kind::Bin && n.contains(&t.name),
            Pick::Tests(n) => t.kind == Kind::Test && n.contains(&t.name),
            Pick::Doc => t.kind == Kind::Doc,
        }
    }

    pub fn of<'a>(&self, all: &'a [Target]) -> Vec<&'a Target> {
        all.iter().filter(|t| self.has(t)).collect()
    }

    /// Two smaller picks, when it can be split.
    pub fn halves(&self) -> Option<(Pick, Pick)> {
        let cut = |n: &[String]| {
            (n.len() > 1).then(|| {
                let (a, b) = n.split_at(n.len() / 2);
                (a.to_vec(), b.to_vec())
            })
        };
        match self {
            Pick::Bins(n) => cut(n).map(|(a, b)| (Pick::Bins(a), Pick::Bins(b))),
            Pick::Tests(n) => cut(n).map(|(a, b)| (Pick::Tests(a), Pick::Tests(b))),
            _ => None,
        }
    }

    /// How many target names it asks for.
    fn names(&self) -> usize {
        match self {
            Pick::Bins(n) | Pick::Tests(n) => n.len(),
            Pick::Whole | Pick::Lib | Pick::Doc => 1,
        }
    }

    fn word(&self) -> String {
        match self {
            Pick::Whole => "whole".into(),
            Pick::Lib => "lib".into(),
            Pick::Bins(n) => format!("bin({})", n.len()),
            Pick::Tests(n) => format!("test({})", n.len()),
            Pick::Doc => "doc".into(),
        }
    }
}

/// How much a group may still add: every program it links, each as large as the largest seen and
/// half again. The tests in the docs are linked in rustdoc's own temp dir and deleted one by one:
/// room for one (found 2026-12-22: 51 times one stopped a run with 40 GB free).
fn will_grow(largest: Option<u64>, pick: &Pick, targets: usize) -> u64 {
    let one = largest.map_or(0, |l| l + l / 2);
    match pick {
        Pick::Doc => one,
        _ => one.saturating_mul(targets as u64),
    }
}

/// How many target names the next group takes. Nothing measured yet: one. Then what fits in half
/// of the room above the floor, a program counted at one and a half times the largest seen, and at
/// most twice `last`, the names of the last group that ran: one small program first says little
/// about the next forty.
pub fn next_size(free: Option<u64>, floor: u64, largest: Option<u64>, last: usize) -> usize {
    let (Some(free), Some(largest)) = (free, largest) else {
        return 1;
    };
    let one = (largest + largest / 2).max(1);
    let n = free.saturating_sub(floor) / 2 / one;
    let most = GROUP_MAX.min(last.saturating_mul(2)).max(1);
    usize::try_from(n).unwrap_or(most).clamp(1, most)
}

/// What a test did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Did {
    Ok,
    Failed,
    Ignored,
}

/// What one test program printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Printed {
    pub did: BTreeMap<String, Did>,
    /// Names that ran more than once with no run inside the run to say why.
    pub twice: BTreeSet<String>,
    /// Results after the first of a name.
    pub more: Vec<(String, Did)>,
    /// How many tests the runs inside this one had: a test may start its own program again as a
    /// child, which prints `running 1 test` and its result to the same place (aib-ledger's
    /// `writer_child`, found 2026-12-22).
    pub inner: usize,
    /// passed, failed, ignored, measured, filtered out
    pub counts: Option<[usize; 5]>,
    /// Green tests that said they skipped.
    pub skipped: BTreeSet<String>,
    /// Results in the middle of a line: this program's when the name is on its list, else some
    /// child's own words (found 2026-12-22: `… green sh -c echo "test t::a ... ok"`).
    pub aside: BTreeMap<String, Did>,
    /// Tests whose line was cut by something else written at the same moment.
    pub broken: BTreeSet<String>,
}

/// A name as `--list` and a run both know it: a run adds what kind of test it is.
pub fn plain(name: &str) -> &str {
    let mut n = name.trim_end();
    for tail in [" - should panic", " - compile fail", " - compile"] {
        n = n.strip_suffix(tail).unwrap_or(n);
    }
    n
}

/// A doc test is named after its file. The list of needs names a test once for three systems, so the
/// name has `/` on Windows too. Takes a name, or all a doc test run printed: only names are read there.
fn doc_name(text: &str) -> String {
    text.replace('\\', "/")
}

/// `test NAME ... ok`, and whether the line starts with it: other text may stand before it when a
/// child wrote to the same output.
fn result_line(l: &str) -> Option<(&str, Did, bool)> {
    let (head, tail) = l.rsplit_once(" ... ")?;
    let did = match tail.trim_end() {
        "ok" => Did::Ok,
        "FAILED" => Did::Failed,
        t if t == "ignored" || t.starts_with("ignored, ") => Did::Ignored,
        t if t.starts_with("ok <") => Did::Ok,
        t if t.starts_with("FAILED <") => Did::Failed,
        _ => return None,
    };
    Some(match head.strip_prefix("test ") {
        Some(n) if !n.contains(" ... ") => (plain(n), did, true),
        _ => (plain(&head[head.rfind("test ")? + 5..]), did, false),
    })
}

/// `test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in …`
fn counts(l: &str) -> Option<[usize; 5]> {
    let rest = l.strip_prefix("test result: ")?;
    let rest = &rest[rest.find(". ")? + 2..];
    let mut out = [0; 5];
    let words = ["passed", "failed", "ignored", "measured", "filtered out"];
    let mut parts = rest.split("; ");
    for (i, w) in words.iter().enumerate() {
        let (n, what) = parts.next()?.split_once(' ')?;
        if what.trim_end() != *w {
            return None;
        }
        out[i] = n.parse().ok()?;
    }
    Some(out)
}

/// Read what one test program printed with `--show-output`. Only the lines before the output of
/// the tests are results: a test may itself print `test x ... ok` or a result line of its own.
pub fn read_printed(text: &str) -> Printed {
    let mut p = Printed::default();
    let lines: Vec<&str> = text.lines().collect();
    let shown = lines
        .iter()
        .position(|l| *l == "successes:" || *l == "failures:")
        .unwrap_or(lines.len());
    p.inner = lines[..shown]
        .iter()
        .filter_map(|l| {
            let n = l.strip_prefix("running ")?;
            n.strip_suffix(" tests")
                .or_else(|| n.strip_suffix(" test"))?
                .parse::<usize>()
                .ok()
        })
        .skip(1)
        .sum();
    for l in &lines[..shown] {
        if let Some((name, did, first)) = result_line(l) {
            if !first {
                p.aside.insert(name.to_owned(), did);
                // `test a ... test b ... ok`: two that wrote at once; the first one's end is lost
                if let Some((cut, _)) = l.strip_prefix("test ").and_then(|r| r.split_once(" ... "))
                {
                    p.broken.insert(plain(cut).to_owned());
                }
            } else if p.did.contains_key(name) {
                p.more.push((name.to_owned(), did));
            } else {
                p.did.insert(name.to_owned(), did);
            }
        } else if let Some((name, _)) = l.strip_prefix("test ").and_then(|r| r.split_once(" ... "))
        {
            p.broken.insert(plain(name).to_owned());
        }
    }
    p.counts = lines.iter().rev().find_map(|l| counts(l));
    let mut of: Option<&str> = None;
    for l in &lines[shown..] {
        if *l == "successes:" || *l == "failures:" {
            // the names listed at the end are nobody's output
            of = None;
        }
        if let Some(n) = l
            .strip_prefix("---- ")
            .and_then(|r| r.strip_suffix(" stdout ----"))
        {
            of = Some(plain(n));
            continue;
        }
        let said = says_it_did_not_run(l);
        let green = |n: &str| {
            [p.did.get(n), p.aside.get(n)].contains(&Some(&Did::Ok)) || p.broken.contains(n)
        };
        if let Some(n) = of.filter(|n| said && green(n)) {
            p.skipped.insert(n.to_owned());
        }
    }
    p
}

/// A green test's own words that it did not really test (R46). Wide on purpose: a wrong hit is one
/// more line to look at, a missed one is a false green.
fn says_it_did_not_run(line: &str) -> bool {
    let l = line.trim_start().to_ascii_lowercase();
    // `not run` and not `not running`
    let words = |w: &str| {
        l.match_indices(w)
            .any(|(i, _)| !l[i + w.len()..].starts_with(|c: char| c.is_alphanumeric()))
    };
    l.starts_with("skip")
        || [" skipped", "not installed", "not run", "unverified"]
            .into_iter()
            .any(words)
}

/// The targets cargo itself says failed: `error: test failed, to rerun pass `-p a --test cli``, and
/// the list at the end.
fn cargo_says_failed(text: &str) -> BTreeSet<Target> {
    let mut out = BTreeSet::new();
    for l in text.lines() {
        let l = l.trim();
        if !(l.starts_with("error: test failed, to rerun pass `")
            || l.starts_with("error: doctest failed, to rerun pass `")
            || l.starts_with("`-p "))
        {
            continue;
        }
        let Some(cmd) = l.split('`').nth(1) else {
            continue;
        };
        let w: Vec<&str> = cmd.split_whitespace().collect();
        let (kind, name) = match w.as_slice() {
            ["-p", p, "--lib"] => (Kind::Lib, *p),
            ["-p", p, "--doc"] => (Kind::Doc, *p),
            ["-p", _, "--bin", n] => (Kind::Bin, *n),
            ["-p", _, "--test", n] => (Kind::Test, *n),
            _ => continue,
        };
        out.insert(Target {
            package: w[1].split('@').next().unwrap_or("").to_owned(),
            kind,
            name: name.to_owned(),
        });
    }
    out
}

/// `NAME: test` lines of `--list`.
pub fn read_list(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| l.strip_suffix(": test"))
        .map(|n| plain(n).to_owned())
        .collect()
}

/// The state of one test after the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Ok,
    Failed,
    Ignored,
    NotRun,
    /// The machine lacks what it needs; what it printed is kept beside it.
    Env(String, Option<Did>),
    SaidSkip,
}

/// Put what a child wrote on the same lines apart from the results. A result in the middle of a
/// line is taken when its name is on the list and has no line of its own; the program's own count
/// is compared afterwards. A second result of a name is a child's when there are runs inside this
/// run to hold them all and it says the same. A line cut in two is read as green only when that count says so:
/// nothing failed, and exactly as many more passed as lines are cut.
fn mend(p: &mut Printed, listed: &BTreeSet<String>, ignored: &BTreeSet<String>) {
    let more = std::mem::take(&mut p.more);
    let inside = more.len() <= p.inner;
    for (name, did) in more {
        let own = p.did.get(&name).copied();
        if inside && ignored.contains(&name) {
            // ours to leave out, a child's to run
            p.did.insert(name, Did::Ignored);
        } else if !inside || own != Some(did) {
            p.twice.insert(name);
        }
    }
    for (name, did) in std::mem::take(&mut p.aside) {
        if listed.contains(&name) {
            p.did.entry(name).or_insert(did);
        }
    }
    let cut: Vec<String> = p
        .broken
        .iter()
        .filter(|n| listed.contains(*n) && !p.did.contains_key(*n))
        .cloned()
        .collect();
    let ok = p.did.values().filter(|d| **d == Did::Ok).count();
    if let Some([passed, 0, _, _, 0]) = p.counts {
        if !cut.is_empty() && passed == ok + cut.len() && listed.len() == p.did.len() + cut.len() {
            p.did.extend(cut.into_iter().map(|n| (n, Did::Ok)));
        }
    }
}

/// Compare a program's list with what it printed. `(test, end)` for every test of the list, and
/// what does not add up.
pub fn settle(
    target: &str,
    listed: &BTreeSet<String>,
    ignored: &BTreeSet<String>,
    printed: Option<&Printed>,
    list: &needs::List,
    have: &needs::Have,
) -> (Vec<(String, End)>, Vec<String>) {
    let mut rows = Vec::new();
    let mut wrong = Vec::new();
    let mut mended = printed.cloned().unwrap_or_default();
    mend(&mut mended, listed, ignored);
    let p = &mended;
    for name in listed {
        let id = format!("{target}::{name}");
        let did = p.did.get(name).copied();
        if did.is_some() && (did == Some(Did::Ignored)) != ignored.contains(name) {
            wrong.push(format!(
                "{id}: marked to be ignored and run, or the other way"
            ));
        }
        let end = match (list.lacks(&id, have), did) {
            (Some(n), d) => End::Env(n.to_owned(), d),
            (None, None) => End::NotRun,
            (None, Some(Did::Failed)) => End::Failed,
            (None, Some(Did::Ignored)) => End::Ignored,
            (None, Some(Did::Ok)) if p.skipped.contains(name) => End::SaidSkip,
            (None, Some(Did::Ok)) => End::Ok,
        };
        rows.push((id, end));
    }
    for name in p.did.keys().filter(|n| !listed.contains(*n)) {
        wrong.push(format!("{target}::{name}: ran and is not on the list"));
    }
    for name in &p.twice {
        wrong.push(format!("{target}::{name}: ran twice"));
    }
    if printed.is_some() {
        let n = |d| p.did.values().filter(|v| **v == d).count();
        match p.counts {
            None => wrong.push(format!("{target}: ended without its result line")),
            Some([_, _, _, _, out]) if out != 0 => {
                wrong.push(format!("{target}: {out} filtered out"));
            }
            Some([ok, failed, ign, _, _])
                if [ok, failed, ign] != [n(Did::Ok), n(Did::Failed), n(Did::Ignored)] =>
            {
                wrong.push(format!(
                    "{target}: its own count is not that of the names read"
                ));
            }
            Some(_) => {}
        }
    }
    (rows, wrong)
}

/// All of it added up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    pub ok: usize,
    pub failed: usize,
    pub ignored: usize,
    pub not_run: usize,
    pub env: usize,
    pub said_skip: usize,
    pub wrong: usize,
    /// Reds of groups that did not count (the disk was full), run again since.
    pub void_red: usize,
    /// Stopped because the disk had no room.
    pub no_room: bool,
    /// Why this run is no evidence, whatever the tests did.
    pub not_evidence: Vec<String>,
}

impl Tally {
    pub fn add(&mut self, e: &End) {
        *match e {
            End::Ok => &mut self.ok,
            End::Failed => &mut self.failed,
            End::Ignored => &mut self.ignored,
            End::NotRun => &mut self.not_run,
            End::Env(..) => &mut self.env,
            End::SaidSkip => &mut self.said_skip,
        } += 1;
    }

    /// Every reason this is no evidence.
    pub fn why_not(&self) -> Vec<String> {
        let mut v = self.not_evidence.clone();
        let mut n = |c: usize, what: &str| {
            if c > 0 {
                v.push(format!("{what}={c}"));
            }
        };
        n(self.failed, "failed");
        n(self.not_run, "not_run");
        n(self.wrong, "does_not_add_up");
        n(self.env, "env");
        n(self.said_skip, "said_skip");
        n(self.void_red, "red_on_a_full_disk");
        if self.no_room {
            v.push("no_room".into());
        }
        if self.ok == 0 {
            v.push("no_green_test".into());
        }
        v
    }

    pub fn exit(&self) -> u8 {
        if self.failed > 0 || self.wrong > 0 {
            1
        } else if self.no_room {
            5
        } else if self.not_run > 0 {
            1
        } else {
            3 * u8::from(!self.why_not().is_empty())
        }
    }
}

/// What a group's cargo call left in its log.
struct Log {
    /// Test program ⇒ its target.
    programs: BTreeMap<PathBuf, Target>,
    /// Those of them this call built.
    built: BTreeSet<PathBuf>,
    /// Target ⇒ what it printed.
    printed: BTreeMap<Target, Printed>,
}

/// Read a log: cargo's JSON names the test programs, its `Running … (path)` / `Doc-tests name`
/// lines part the output. `by_manifest`: manifest path ⇒ package.
fn read_log(
    text: &str,
    root: &Path,
    by_manifest: &BTreeMap<String, String>,
    all: &[Target],
) -> Log {
    let mut programs = BTreeMap::new();
    let mut built = BTreeSet::new();
    for l in text.lines().filter(|l| l.starts_with("{\"reason\":")) {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        if v["reason"] != "compiler-artifact" || v["profile"]["test"] != true {
            continue;
        }
        let (Some(exe), Some(package)) = (
            v["executable"].as_str(),
            v["manifest_path"].as_str().and_then(|m| by_manifest.get(m)),
        ) else {
            continue;
        };
        let kind = match v["target"]["kind"][0].as_str() {
            Some("bin") => Kind::Bin,
            Some("test") => Kind::Test,
            _ => Kind::Lib,
        };
        if v["fresh"] == false {
            built.insert(PathBuf::from(exe));
        }
        programs.insert(
            PathBuf::from(exe),
            Target {
                package: package.clone(),
                kind,
                name: v["target"]["name"].as_str().unwrap_or("").to_owned(),
            },
        );
    }
    let begins = |l: &str| -> Option<Target> {
        let t = l.trim_start();
        if let Some(name) = t.strip_prefix("Doc-tests ") {
            // cargo prints the crate name, `-` written `_`
            return all
                .iter()
                .find(|x| x.kind == Kind::Doc && x.name.replace('-', "_") == name.trim_end())
                .cloned();
        }
        let path = t
            .strip_prefix("Running ")?
            .trim_end()
            .strip_suffix(')')?
            .rsplit_once('(')?
            .1;
        programs.get(&root.join(path)).cloned()
    };
    let mut printed: BTreeMap<Target, Printed> = BTreeMap::new();
    let mut now: Option<Target> = None;
    let mut part = String::new();
    let mut close = |now: &mut Option<Target>, part: &mut String| {
        if let Some(t) = now.take() {
            let mut p = if t.kind == Kind::Doc {
                read_printed(&doc_name(part))
            } else {
                read_printed(part)
            };
            if let Some(before) = printed.get(&t) {
                // the same program twice in one call: every name of it ran twice
                p.twice.extend(before.did.keys().cloned());
            }
            printed.insert(t, p);
        }
        part.clear();
    };
    for l in text.lines() {
        if let Some(t) = begins(l) {
            close(&mut now, &mut part);
            now = Some(t);
        } else if now.is_some() && !l.starts_with("{\"reason\":") {
            part.push_str(l);
            part.push('\n');
        }
    }
    close(&mut now, &mut part);
    Log {
        programs,
        built,
        printed,
    }
}

/// May this file be deleted: a plain file (no link), in `deps` of this tree's own build folder.
/// The answer is the real path.
fn deletable(program: &Path, target_dir: &Path, root: &Path) -> Option<PathBuf> {
    let m = std::fs::symlink_metadata(program).ok()?;
    if !m.is_file() {
        return None;
    }
    let real = std::fs::canonicalize(program).ok()?;
    let target = std::fs::canonicalize(target_dir).ok()?;
    let tree = std::fs::canonicalize(root).ok()?;
    let in_deps = real.parent()?.file_name()? == "deps";
    (target.starts_with(&tree) && target != tree && real.starts_with(&target) && in_deps)
        .then_some(real)
}

fn cargo(root: &Path, pick: &Pick) -> Command {
    let mut c = Command::new("cargo");
    c.current_dir(root)
        .args(["test", "--workspace", "--locked", "--no-fail-fast"])
        .args(["--color", "never"])
        .args(pick.args())
        .stdin(Stdio::null());
    c
}

fn listed(program: &Path, ignored: bool) -> Option<BTreeSet<String>> {
    let mut c = Command::new(program);
    c.arg("--list").stdin(Stdio::null()).stderr(Stdio::null());
    if ignored {
        c.arg("--ignored");
    }
    let o = c.output().ok()?;
    o.status
        .success()
        .then(|| read_list(&String::from_utf8_lossy(&o.stdout)))
}

/// Doc tests have no program to ask: cargo is asked, for all of them.
fn doc_lists(
    root: &Path,
    all: &[Target],
    ignored: bool,
    log: &Path,
    stopped: fn() -> bool,
) -> Option<BTreeMap<Target, BTreeSet<String>>> {
    let mut c = cargo(root, &Pick::Doc);
    c.args(["--", "--list"]);
    if ignored {
        c.arg("--ignored");
    }
    let f = std::fs::OpenOptions::new()
        .create_new(true)
        .append(true)
        .open(log)
        .ok()?;
    c.stdout(f.try_clone().ok()?).stderr(f);
    let st = run_watched(&mut c, || stopped().then_some(())).ok()?;
    let text = std::fs::read_to_string(log).ok()?;
    if st != Watched::Ended(Some(0)) {
        return None;
    }
    let mut out: BTreeMap<Target, BTreeSet<String>> = BTreeMap::new();
    let mut now: Option<Target> = None;
    for l in text.lines() {
        if let Some(name) = l.trim_start().strip_prefix("Doc-tests ") {
            now = all
                .iter()
                .find(|x| x.kind == Kind::Doc && x.name.replace('-', "_") == name.trim_end())
                .cloned();
            if let Some(t) = &now {
                out.entry(t.clone()).or_default();
            }
        } else if let (Some(t), Some(n)) = (&now, l.strip_suffix(": test")) {
            out.entry(t.clone()).or_default().insert(doc_name(plain(n)));
        }
    }
    Some(out)
}

/// The free space for a build folder; `None` = not measured.
type Free = Box<dyn Fn(&Path) -> Option<u64>>;

struct Args {
    root: PathBuf,
    /// Where this machine's run lease is.
    leases: aib_lease::Paths,
    commit: String,
    out: PathBuf,
    lease: Option<String>,
    early: bool,
    batched: bool,
    /// The free space from which the suite runs at once.
    start: u64,
    floor: u64,
    budget: Option<u64>,
    /// [`env_check::nobody_else`]. A test gives its own: other tests run cargo beside it.
    alone: fn(&env_check::Facts) -> Result<(), String>,
    /// [`env_check::free`].
    free: Free,
    /// [`stop::asked`].
    stopped: fn() -> bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let (mut commit, mut out, mut lease, mut budget) = (None, None, None, None);
    let (mut early, mut batched, mut floor) = (false, false, room::FLOOR);
    let mut root = PathBuf::from(".");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--early" => {
                early = true;
                continue;
            }
            "--batched" => {
                batched = true;
                continue;
            }
            _ => {}
        }
        let v = it.next().ok_or(format!("{a} needs a value"))?;
        let gb = || v.parse::<u64>().map_err(|_| format!("{a} is a number"));
        match a.as_str() {
            "--commit" if env_check::is_sha40(v) => commit = Some(v.clone()),
            "--commit" => return Err("--commit is a full commit id, 40 characters".into()),
            "--out" => out = Some(PathBuf::from(v)),
            "--root" => root = PathBuf::from(v),
            "--lease" => lease = Some(v.clone()),
            // only up: a lower floor would let a full disk pass for a red test
            "--floor-gb" => floor = room::FLOOR.max(gb()?.saturating_mul(room::GIB)),
            "--budget-gb" => budget = Some(gb()?),
            _ => return Err(format!("unknown option {a}")),
        }
    }
    let root = real_root(&root).ok_or("--root is not there")?;
    Ok(Args {
        root,
        leases: aib_lease::Paths::from_env(),
        commit: commit.ok_or("--commit is missing")?,
        out: out.ok_or("--out is missing")?,
        lease,
        early,
        batched,
        start: room::SUITE_START,
        floor,
        budget,
        alone: env_check::nobody_else,
        free: Box::new(env_check::free),
        stopped: stop::asked,
    })
}

/// A real Windows path as cargo writes it: without the `\\?\` in front. A network path keeps it, what
/// is left would name another place.
fn as_cargo_writes(path: &str) -> &str {
    path.strip_prefix(r"\\?\")
        .filter(|p| !p.starts_with(r"UNC\"))
        .unwrap_or(path)
}

/// The tree's real path, in the words cargo uses for it: a test program is known by its path.
fn real_root(root: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(root).ok()?;
    if cfg!(windows) {
        if let Some(p) = real.to_str() {
            return Some(PathBuf::from(as_cargo_writes(p)));
        }
    }
    Some(real)
}

/// The record folder: new, and outside the tree it tests.
fn make_out(out: &Path, root: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir(out).map_err(|e| format!("--out: a new folder is needed: {}", e.kind()))?;
    let real = std::fs::canonicalize(out).map_err(|e| format!("--out: {}", e.kind()))?;
    let tree = std::fs::canonicalize(root).map_err(|e| format!("--root: {}", e.kind()))?;
    if real.starts_with(tree) {
        let _ = std::fs::remove_dir(&real);
        return Err("--out is inside the tree it tests".into());
    }
    Ok(real)
}

fn append(path: &Path, v: &Value) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("record: {}", e.kind()))?;
    writeln!(f, "{v}").map_err(|e| format!("record: {}", e.kind()))
}

pub fn run(args: &[String]) -> u8 {
    match parse_args(args).and_then(|a| {
        // the suite compiles this program again and would write over it while it runs
        let me = std::env::current_exe()
            .ok()
            .and_then(|p| std::fs::canonicalize(p).ok());
        let target = std::fs::canonicalize(env_check::target_dir(&a.root)).ok();
        if let (Some(me), Some(t)) = (me, target) {
            if me.starts_with(t) {
                return Err(
                    "copy this program out of the build folder first, the suite writes over it"
                        .into(),
                );
            }
        }
        stop::catch().map_err(|e| format!("a stop could not be listened for: {e}"))?;
        let out = make_out(&a.out, &a.root)?;
        Ok((a, out))
    }) {
        Err(e) => {
            eprintln!("suite-run: {e}\nusage: {USAGE}");
            2
        }
        Ok((a, out)) => match suite(&a, &out) {
            Ok(code) => code,
            Err(e) => {
                println!("NOT-EVIDENCE {e}");
                eprintln!("suite-run: {e}");
                1
            }
        },
    }
}

/// The list of needs as the commit has it. No list in the commit: nothing is excused.
fn needs_of(a: &Args) -> Result<(needs::List, String), String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(&a.root)
        .args(["ls-tree", "--name-only", &a.commit, "--", needs::LIST])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "git could not be started")?;
    if !o.status.success() {
        return Err("the commit's files could not be listed".into());
    }
    if o.stdout.is_empty() {
        return Ok((needs::List::default(), "none".into()));
    }
    let o = Command::new("git")
        .arg("-C")
        .arg(&a.root)
        .args(["show", &format!("{}:{}", a.commit, needs::LIST)])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "git could not be started")?;
    if !o.status.success() {
        return Err(format!("{}: not read from the commit", needs::LIST));
    }
    let text = String::from_utf8(o.stdout).map_err(|_| "the list of needs is not text")?;
    let list = needs::parse(&text).map_err(|e| format!("{}: {e}", needs::LIST))?;
    Ok((list, env_check::sha16(text.as_bytes())))
}

/// What is known before the start to make this run no evidence.
fn unfit_as_evidence(f: &env_check::Facts, failed: &[&str]) -> Vec<String> {
    let mut why = Vec::new();
    if !failed.is_empty() {
        why.push(format!("environment({})", failed.join(",")));
    }
    let missing = env_check::tools_missing(f);
    if !missing.is_empty() {
        why.push(format!("tools_missing({})", missing.join(",")));
    }
    why
}

fn suite(a: &Args, out: &Path) -> Result<u8, String> {
    let begun = Instant::now();
    let target = env_check::target_dir(&a.root);
    let look = |out: &Path| {
        let budget = env_check::budget(a.budget, &target, Some(out));
        let f = env_check::measure(&a.root, &target, &a.leases, a.lease.as_deref(), budget);
        Report::make(f, For::Suite, Some(&a.commit))
    };
    let before = look(out);
    before.no_private_name()?;
    for l in before.lines() {
        println!("{l}");
    }
    println!("{}", before.last_line());
    before.write(&out.join("ENV-before.json"))?;
    if let Err(who) = (a.alone)(&before.facts) {
        println!(
            "SUITE did not start: this machine is not ours alone ({who}). --early does not change that"
        );
        return Ok(4);
    }
    let failed = before.failed();
    if !failed.is_empty() && !a.early {
        println!(
            "SUITE did not start: the environment does not fit ({}). --early runs it as an early look, never as evidence",
            failed.join(",")
        );
        return Ok(4);
    }
    let (list, list_sha) = match needs_of(a) {
        Ok(l) => l,
        Err(e) => {
            println!("SUITE did not start: {e}");
            return Ok(4);
        }
    };
    let have = env_check::have(&before.facts);
    let o = Command::new("cargo")
        .current_dir(&a.root)
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "cargo could not be started")?;
    let meta: Value =
        serde_json::from_slice(&o.stdout).map_err(|_| "cargo metadata could not be read")?;
    let (all, off) = targets(&meta, |m| std::fs::read_to_string(m).ok())?;
    for t in off {
        println!("SUITE-SWITCHED-OFF {t}: its manifest says test = false");
    }
    let by_manifest: BTreeMap<String, String> = meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p["manifest_path"].as_str()?.to_owned(),
                p["name"].as_str()?.to_owned(),
            ))
        })
        .collect();

    let mut tally = Tally {
        not_evidence: unfit_as_evidence(&before.facts, &failed),
        ..Tally::default()
    };
    let room_now = room::available(before.facts.free, before.facts.budget);
    let whole = !a.batched && room_now.is_some_and(|r| r >= a.start);
    if !whole {
        tally.not_evidence.push("in_groups".into());
    }
    println!(
        "SUITE start commit={} how={} targets={} needs_list={} rows={}",
        a.commit,
        if whole { "whole" } else { "groups" },
        all.len(),
        list_sha,
        list.len()
    );
    if !tally.not_evidence.is_empty() {
        println!("NOT-EVIDENCE {}", tally.not_evidence.join(" "));
    }
    println!(
        "SUITE-NOT-COVERED clippy; page tests; aibd --no-default-features --test static_files"
    );

    if list.is_empty() {
        println!(
            "SUITE-NEEDS-LIST is empty: a test that goes green for want of a tool is found only when it says so"
        );
    }

    let mut s = Suite {
        a,
        target: &target,
        tree: before.facts.state.clone(),
        out,
        all: &all,
        by_manifest: &by_manifest,
        list: &list,
        have: &have,
        tally,
        seen: BTreeSet::new(),
        known: BTreeSet::new(),
        zero: 0,
        groups: 0,
        largest: None,
        last: 0,
        problems: Vec::new(),
    };
    if whole {
        s.go(VecDeque::from([Pick::Whole]))?;
    } else {
        let names = |k| -> Vec<String> {
            let n: BTreeSet<&str> = all
                .iter()
                .filter(|t| t.kind == k)
                .map(|t| t.name.as_str())
                .collect();
            n.into_iter().map(str::to_owned).collect()
        };
        let mut first = VecDeque::new();
        if all.iter().any(|t| t.kind == Kind::Lib) {
            first.push_back(Pick::Lib);
        }
        let go_on = s.go(first)?
            && s.in_groups(names(Kind::Bin), Pick::Bins)?
            && s.in_groups(names(Kind::Test), Pick::Tests)?;
        if go_on && all.iter().any(|t| t.kind == Kind::Doc) {
            s.go(VecDeque::from([Pick::Doc]))?;
        }
    }
    s.end(&before, &look(out), &list_sha, begun)
}

/// Why cargo was stopped before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Asked,
    Disk,
}

/// A run under way.
struct Suite<'a> {
    a: &'a Args,
    target: &'a Path,
    /// The tree this began with ([`env_check::tree_state`]).
    tree: Option<String>,
    out: &'a Path,
    all: &'a [Target],
    by_manifest: &'a BTreeMap<String, String>,
    list: &'a needs::List,
    have: &'a needs::Have,
    tally: Tally,
    /// Targets settled.
    seen: BTreeSet<Target>,
    /// Every test id met.
    known: BTreeSet<String>,
    zero: usize,
    groups: usize,
    /// The largest test program seen.
    largest: Option<u64>,
    /// How many target names the last group took that ran with room left.
    last: usize,
    /// What did not add up, in words.
    problems: Vec<String>,
}

impl Suite<'_> {
    fn free(&self) -> Option<u64> {
        room::available(
            (self.a.free)(self.target),
            env_check::budget(self.a.budget, self.target, Some(self.out)),
        )
    }

    fn record(&self, v: &Value) -> Result<(), String> {
        append(&self.out.join("groups.jsonl"), v)
    }

    fn wrong(&mut self, what: &str) {
        self.tally.wrong += 1;
        self.problems.push(what.to_owned());
        println!("SUITE-PROBLEM {what}");
    }

    /// All of `names`, each group as large as the disk allows then. `false` = stopped.
    fn in_groups(
        &mut self,
        names: Vec<String>,
        make: fn(Vec<String>) -> Pick,
    ) -> Result<bool, String> {
        let mut left = names.as_slice();
        // another kind of target, of another size: from one again
        self.last = 0;
        while !left.is_empty() {
            let n = next_size(self.free(), self.a.floor, self.largest, self.last).min(left.len());
            let (now, rest) = left.split_at(n);
            left = rest;
            if !self.go(VecDeque::from([make(now.to_vec())]))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Run the picks in order; one that met a full disk is split and its halves go first.
    /// `false` = no room even for the smallest, or the tree is another one now.
    fn go(&mut self, mut todo: VecDeque<Pick>) -> Result<bool, String> {
        while let Some(pick) = todo.pop_front() {
            if (self.a.stopped)() {
                return Err(ASKED.into());
            }
            let tree = env_check::tree_state(&self.a.root);
            if tree.is_none() || tree != self.tree {
                self.wrong("the tree is not the one this began with: stopped");
                return Ok(false);
            }
            let grows = will_grow(self.largest, &pick, pick.of(self.all).len());
            let free = self.free();
            let full = match room::before(free, self.a.floor, grows) {
                Ok(()) => self.group(&pick, free)?,
                Err(why) => {
                    self.record(&json!({"pick": pick.word(), "not_started": why}))?;
                    println!("SUITE-GROUP pick={} not started: {why}", pick.word());
                    true
                }
            };
            if !full {
                continue;
            }
            let Some((a, b)) = pick.halves() else {
                self.tally.no_room = true;
                println!("SUITE stopped: no room for pick={}", pick.word());
                return Ok(false);
            };
            todo.push_front(b);
            todo.push_front(a);
        }
        Ok(true)
    }

    /// Run cargo, looking at the disk meanwhile: how it ended, and the least free space seen. Below
    /// the floor, or not measured, it is stopped with all it started; nothing of it counts then.
    fn watch(&self, cargo: &mut Command) -> Result<(Watched<Why>, Option<u64>), String> {
        let mut least = (self.a.free)(self.target);
        let mut looked = Instant::now();
        let how = run_watched(cargo, || {
            if (self.a.stopped)() {
                return Some(Why::Asked);
            }
            if looked.elapsed() < LOOK_EVERY {
                return None;
            }
            looked = Instant::now();
            least = least.zip((self.a.free)(self.target)).map(|(a, b)| a.min(b));
            room::after(least, self.a.floor, "").map(|_| Why::Disk)
        })
        .map_err(|_| "cargo could not be started, or was lost")?;
        Ok((how, least))
    }

    /// One cargo call. `true` = the disk was full: nothing of it counts.
    fn group(&mut self, pick: &Pick, free: Option<u64>) -> Result<bool, String> {
        self.groups += 1;
        let n = self.groups;
        let mine: Vec<Target> = pick.of(self.all).into_iter().cloned().collect();
        println!(
            "SUITE-GROUP {n} start pick={} targets={} free={}",
            pick.word(),
            mine.len(),
            free.map_or("unknown".into(), room::gib)
        );
        let begun = Instant::now();
        let log = self.out.join(format!("group-{n:03}.log"));
        let f = std::fs::OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(&log)
            .map_err(|e| format!("record: {}", e.kind()))?;
        // both streams into one file, in the order written: cargo names a program on one, the
        // program prints on the other. A file, not a pipe: a child a test left behind would hold
        // a pipe open for ever.
        let mut call = cargo(&self.a.root, pick);
        call.args(["--message-format=json", "--", "--show-output"])
            .stdout(f.try_clone().map_err(|e| format!("record: {}", e.kind()))?)
            .stderr(f);
        let (how, least) = self.watch(&mut call)?;
        if how == Watched::Stopped(Why::Asked) {
            self.record(&json!({"group": n, "pick": pick.args(), "stopped": "asked"}))?;
            return Err(ASKED.into());
        }
        let cargo_ok = how == Watched::Ended(Some(0));
        let text = String::from_utf8_lossy(
            &std::fs::read(&log).map_err(|e| format!("record: {}", e.kind()))?,
        )
        .into_owned();
        let left = self.free();
        // the words of a full disk alone do not make it one: with room left all through, a red
        // that prints them is a red, and running it again would be hoping for green
        let full = room::after(left.zip(least).map(|(a, b)| a.min(b)), self.a.floor, "");
        let read = read_log(&text, &self.a.root, self.by_manifest, self.all);
        let mut sizes = 0;
        for p in read.programs.keys() {
            let size = std::fs::metadata(p).map_or(0, |m| m.len());
            sizes += size;
            self.largest = self.largest.max(Some(size));
        }
        if full.is_none() {
            self.settle_group(&mine, &read, cargo_ok, &text)?;
            self.last = pick.names();
            if let Some(w) = room::full_mark(&outside_green(&text)) {
                self.wrong(&format!(
                    "group {n}: something printed {w:?} with room left"
                ));
            }
        } else {
            for (t, p) in &read.printed {
                for (name, _) in p.did.iter().filter(|(_, d)| **d == Did::Failed) {
                    self.tally.void_red += 1;
                    println!("SUITE-VOID-RED {}::{name} (group {n}, disk full)", t.id());
                }
            }
        }
        let mut deleted = 0;
        // all at once: they stay, unless the disk ran short, then what this call built goes
        let whole = *pick == Pick::Whole;
        if !whole || full.is_some() {
            let target = self.target;
            let gone = |p: &&PathBuf| !whole || read.built.contains(*p);
            for p in read.programs.keys().filter(gone) {
                if let Some(real) = deletable(p, target, &self.a.root) {
                    deleted += usize::from(std::fs::remove_file(&real).is_ok());
                    if cfg!(windows) {
                        if let Some(pdb) =
                            deletable(&real.with_extension("pdb"), target, &self.a.root)
                        {
                            let _ = std::fs::remove_file(pdb);
                        }
                    }
                }
            }
        }
        let secs = begun.elapsed().as_secs();
        let freed = self.free();
        let g = |v: Option<u64>| v.map_or("unknown".into(), room::gib);
        println!(
            "SUITE-GROUP {n} end secs={secs} cargo_ok={} programs={} size={} deleted={deleted} free={} then={}{}",
            cargo_ok,
            read.programs.len(),
            room::gib(sizes),
            g(left),
            g(freed),
            full.as_ref().map_or(String::new(), |w| format!(" VOID {w}: nothing of this group counts"))
        );
        self.record(
            &json!({"group": n, "pick": pick.args(), "targets": mine.len(),
            "secs": secs, "cargo_ok": cargo_ok, "stopped": how == Watched::Stopped(Why::Disk), "least_free": least, "programs": read.programs.len(),
            "program_bytes": sizes, "deleted": deleted, "free_before": free, "free_after": left,
            "free_then": freed, "void": full}),
        )?;
        Ok(full.is_some())
    }

    fn settle_group(
        &mut self,
        mine: &[Target],
        read: &Log,
        cargo_ok: bool,
        text: &str,
    ) -> Result<(), String> {
        let wrong_before = self.tally.wrong;
        let docs = if mine.iter().any(|t| t.kind == Kind::Doc) {
            let ask = |ignored: bool| {
                let log = format!("group-{:03}-list-{ignored}.log", self.groups);
                let log = self.out.join(log);
                doc_lists(&self.a.root, self.all, ignored, &log, self.a.stopped)
            };
            ask(false).zip(ask(true))
        } else {
            None
        };
        if (self.a.stopped)() {
            return Err(ASKED.into());
        }
        // targets with a red of their own, or something said about them
        let mut told: BTreeSet<&Target> = BTreeSet::new();
        for t in mine {
            let so_far = self.tally.wrong;
            if !self.seen.insert(t.clone()) {
                self.wrong(&format!("{}: in two groups", t.id()));
                told.insert(t);
                continue;
            }
            let lists = if t.kind == Kind::Doc {
                docs.as_ref()
                    .and_then(|(l, i)| Some((l.get(t)?.clone(), i.get(t)?.clone())))
            } else {
                read.programs
                    .iter()
                    .find(|(_, x)| *x == t)
                    .and_then(|(p, _)| listed(p, false).zip(listed(p, true)))
            };
            let Some((names, ignored)) = lists else {
                self.wrong(&format!(
                    "{}: did not build or gave no list, none of its tests ran",
                    t.id()
                ));
                told.insert(t);
                continue;
            };
            self.zero += usize::from(names.is_empty());
            let p = read.printed.get(t);
            if p.is_none() && !names.is_empty() {
                self.wrong(&format!("{}: was not started", t.id()));
            }
            let (rows, wrong) = settle(&t.id(), &names, &ignored, p, self.list, self.have);
            for w in wrong {
                self.wrong(&w);
            }
            for (id, end) in rows {
                self.tally.add(&end);
                let (word, need, was) = match &end {
                    End::Ok => ("ok", None, None),
                    End::Failed => ("FAILED", None, None),
                    End::Ignored => ("ignored", None, None),
                    End::NotRun => ("NOT-RUN", None, None),
                    End::SaidSkip => ("SAID-SKIP", None, None),
                    End::Env(n, d) => ("ENV", Some(n.as_str()), *d),
                };
                let was = was.map(|d| match d {
                    Did::Ok => "ok",
                    Did::Failed => "FAILED",
                    Did::Ignored => "ignored",
                });
                if end == End::Failed || was == Some("FAILED") {
                    told.insert(t);
                }
                if end != End::Ok {
                    println!(
                        "SUITE-{word} {id}{}{}",
                        need.map_or(String::new(), |n| format!(" needs={n}")),
                        was.map_or(String::new(), |w| format!(" printed={w}"))
                    );
                }
                append(
                    &self.out.join("results.jsonl"),
                    &json!({"test": id, "end": word, "needs": need, "printed": was,
                        "group": self.groups}),
                )?;
                self.known.insert(id);
            }
            if self.tally.wrong > so_far {
                told.insert(t);
            }
        }
        // cargo says a target failed and nothing here says why (a program that ends badly after
        // its green result line): it is not to be passed over, whatever else is red
        let named: Vec<Target> = cargo_says_failed(text).into_iter().collect();
        for f in &named {
            // cargo names a library by its package
            let one = mine.iter().find(|t| {
                t.package == f.package
                    && t.kind == f.kind
                    && (t.name == f.name || matches!(t.kind, Kind::Lib | Kind::Doc))
            });
            if !one.is_some_and(|t| told.contains(t)) {
                self.wrong(&format!(
                    "{}: cargo says it failed, no red test says why",
                    f.id()
                ));
            }
        }
        if !cargo_ok && named.is_empty() && self.tally.wrong == wrong_before {
            self.wrong(&format!(
                "group {}: cargo failed and does not say where",
                self.groups
            ));
        }
        Ok(())
    }

    fn end(
        mut self,
        before: &Report,
        after: &Report,
        list_sha: &str,
        begun: Instant,
    ) -> Result<u8, String> {
        after.write(&self.out.join("ENV-after.json"))?;
        println!("ENV-AFTER {}", after.last_line());
        let turned = env_check::turned_unfit(&before.rows, &after.rows);
        if !turned.is_empty() {
            self.tally
                .not_evidence
                .push(format!("no_longer_fit({})", turned.join(",")));
        }
        let missing: Vec<String> = self
            .all
            .iter()
            .filter(|t| !self.seen.contains(*t))
            .map(Target::id)
            .collect();
        for m in &missing {
            println!("SUITE-NOT-RUN {m} (the whole target)");
        }
        self.tally.not_run += missing.len();
        let moved = env_check::moved(&before.facts, &after.facts);
        if !moved.is_empty() {
            self.tally
                .not_evidence
                .push(format!("moved_while_running({})", moved.join(",")));
        }
        let stale = self.list.not_among(&self.known);
        for t in &stale {
            println!("SUITE-NEEDS-LIST {t}: no such test in this run");
        }
        if !stale.is_empty() {
            self.tally
                .not_evidence
                .push(format!("needs_list_names_no_test={}", stale.len()));
        }
        let t = &self.tally;
        let (why, exit) = (t.why_not(), t.exit());
        let secs = begun.elapsed().as_secs();
        println!(
            "SUITE end groups={} targets={} tests={} ok={} failed={} ignored={} env={} said_skip={} not_run={} problems={} targets_with_no_test={} secs={secs}",
            self.groups, self.all.len(), self.known.len(), t.ok, t.failed, t.ignored, t.env,
            t.said_skip, t.not_run, t.wrong, self.zero
        );
        if !why.is_empty() {
            println!("NOT-EVIDENCE {}", why.join(" "));
        }
        println!("SUITE exit={exit} {}", after.first_line());
        let v = json!({"schema": "aib-suite-run/v1", "commit": self.a.commit,
            "tree": before.facts.tree, "env_before": env_check::sha16(before.json().as_bytes()),
            "env_after": env_check::sha16(after.json().as_bytes()), "needs_list": list_sha,
            "groups": self.groups, "targets": self.all.len(), "tests": self.known.len(),
            "ok": t.ok, "failed": t.failed, "ignored": t.ignored, "env": t.env,
            "said_skip": t.said_skip, "void_red": t.void_red, "not_run": t.not_run, "problems": self.problems,
            "targets_with_no_test": self.zero, "not_evidence": why, "exit": exit, "secs": secs,
            "not_covered": ["clippy", "page tests", "aibd --no-default-features --test static_files"]});
        std::fs::write(self.out.join("SUITE.json"), format!("{v}\n"))
            .map_err(|e| format!("record: {}", e.kind()))?;
        Ok(exit)
    }
}

/// cargo's own line before a program: `     Running tests/a.rs (target/debug/deps/a-1)`. A test may
/// print `Running the cleaner`.
fn another_begins(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("Doc-tests ")
        || (t.starts_with("Running ") && t.ends_with(')') && t.contains(" ("))
}

/// The log without what green tests printed: a test may print the words of a full disk on
/// purpose and be right.
fn outside_green(text: &str) -> String {
    let mut out = String::new();
    let mut green = false;
    for l in text.lines() {
        if l == "successes:" {
            green = true;
        } else if l == "failures:" || another_begins(l) {
            green = false;
        }
        if !green {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn t(package: &str, kind: Kind, name: &str) -> Target {
        Target {
            package: package.into(),
            kind,
            name: name.into(),
        }
    }

    fn meta(target: Value) -> Value {
        json!({"packages": [{"name": "a", "manifest_path": "/a/Cargo.toml", "targets": [target]}]})
    }

    #[test]
    fn every_target_is_counted_or_refused() {
        let read = |v: Value| targets(&meta(v), |_| Some(String::new()));
        let lib = json!({"name": "a", "kind": ["lib"], "test": true, "doctest": true});
        assert_eq!(
            read(lib.clone()),
            Ok((vec![t("a", Kind::Lib, "a"), t("a", Kind::Doc, "a")], vec![])),
            "lib_and_its_docs"
        );
        let mac = json!({"name": "m", "kind": ["proc-macro"], "test": true, "doctest": false});
        assert_eq!(
            read(mac),
            Ok((vec![t("a", Kind::Lib, "m")], vec![])),
            "proc_macro"
        );
        // beside a library, so that "no target at all" is not what refuses it
        let beside = |other: Value| {
            let mut v = meta(lib.clone());
            v["packages"][0]["targets"]
                .as_array_mut()
                .expect("targets")
                .push(other);
            targets(&v, |_| Some(String::new()))
        };
        for kind in ["example", "bench", "new-kind"] {
            assert!(
                beside(json!({"name": "e", "kind": [kind], "test": true})).is_err(),
                "refused_{kind}"
            );
        }
        assert!(
            beside(json!({"name": "e", "kind": ["test"]})).is_err(),
            "not_said"
        );
        let off = beside(json!({"name": "e", "kind": ["bin"], "test": false})).expect("off");
        assert_eq!(off.1, ["a: target e"], "switched_off_is_said");
        assert!(
            beside(
                json!({"name": "e", "kind": ["test"], "test": true, "required-features": ["x"]})
            )
            .is_err(),
            "needs_a_feature"
        );
        assert!(
            targets(&meta(lib.clone()), |_| Some(
                "[[test]]\nharness = false\n".into()
            ))
            .is_err(),
            "no_harness"
        );
        assert!(targets(&meta(lib), |_| None).is_err(), "manifest_not_read");
    }

    #[test]
    fn a_group_is_the_whole_workspace_and_a_name_is_every_target_of_it() {
        let c = cargo(Path::new("."), &Pick::Tests(vec!["cli".into()]));
        let args: Vec<String> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--workspace".to_owned()), "whole_workspace");
        assert!(!args.contains(&"-p".to_owned()), "no_single_package");
        let all = [
            t("a", Kind::Test, "cli"),
            t("b", Kind::Test, "cli"),
            t("b", Kind::Bin, "cli"),
            t("b", Kind::Test, "other"),
        ];
        assert_eq!(
            Pick::Tests(vec!["cli".into()]).of(&all),
            vec![&all[0], &all[1]],
            "same_name_twice"
        );
    }

    #[test]
    fn a_group_grows_only_with_what_was_measured() {
        let g = room::GIB;
        let f = room::FLOOR;
        // DB11: nothing measured is the smallest group, not "enough"
        assert_eq!(next_size(Some(900 * g), f, None, 40), 1, "not_measured");
        assert_eq!(next_size(None, f, Some(g), 40), 1, "free_not_measured");
        // 12 GB above the floor, half is 6, a program counts 1.5
        assert_eq!(next_size(Some(f + 12 * g), f, Some(g), 40), 4, "fits");
        assert_eq!(next_size(Some(f), f, Some(g), 40), 1, "no_room");
        assert_eq!(next_size(Some(9000 * g), f, Some(1), 40), GROUP_MAX, "most");
        // one small program was measured: all the room there is does not make the next group forty
        let after = |last| next_size(Some(9000 * g), f, Some(1), last);
        assert_eq!(
            [after(0), after(1), after(2), after(16)],
            [1, 2, 4, 32],
            "twice_the_last"
        );
        // a large one measured: the room decides, whatever the last was
        assert_eq!(next_size(Some(f + 12 * g), f, Some(g), 3), 4, "room_first");
        assert_eq!(
            Pick::Tests(vec!["a".into(), "b".into()]).names(),
            2,
            "names"
        );
        let (a, b) = Pick::Tests(vec!["a".into(), "b".into(), "c".into()])
            .halves()
            .expect("halves");
        assert_eq!(a, Pick::Tests(vec!["a".into()]));
        assert_eq!(b, Pick::Tests(vec!["b".into(), "c".into()]));
        assert_eq!(Pick::Tests(vec!["a".into()]).halves(), None, "smallest");
        assert_eq!(Pick::Lib.halves(), None, "lib");
        let bins = Pick::Bins(vec!["a".into()]);
        assert_eq!(will_grow(Some(10), &bins, 51), 765, "each_program");
        assert_eq!(will_grow(Some(10), &Pick::Doc, 51), 15, "docs_one_by_one");
    }

    const OUT: &str = "\nrunning 5 tests\n\
test m::a ... ok\n\
noise of a childtest m::b - should panic ... ok\n\
test m::c ... ignored, needs a key\n\
test m::d ... FAILED\n\
test m::e ... ok\n\
\n\
successes:\n\
\n\
---- m::a stdout ----\n\
test m::z ... ok\n\
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\
\n\
---- m::e stdout ----\n\
skip: node not found\n\
\n\
failures:\n\
\n\
---- m::d stdout ----\n\
skip this\n\
\n\
test result: FAILED. 3 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";

    #[test]
    fn results_are_read_before_the_tests_own_output() {
        let p = read_printed(OUT);
        let names: Vec<&str> = p.did.keys().map(String::as_str).collect();
        assert_eq!(names, ["m::a", "m::c", "m::d", "m::e"]);
        assert_eq!(p.aside["m::b"], Did::Ok, "after_noise");
        assert_eq!(p.did["m::c"], Did::Ignored);
        assert_eq!(p.did["m::d"], Did::Failed);
        assert_eq!(p.counts, Some([3, 1, 1, 0, 0]), "the_last_result_line");
        assert_eq!(p.skipped, set(&["m::e"]), "a_red_one_is_red_not_skipped");
        // the names listed at the end are nobody's output
        let named = OUT.replace(
            "\nfailures:\n",
            "\nsuccesses:\n    m::a\n    skips_nothing\n\nfailures:\n",
        );
        assert_eq!(read_printed(&named).skipped, set(&["m::e"]), "the_list");
    }

    #[test]
    fn a_green_test_that_says_it_did_not_run_is_heard_in_its_own_words() {
        for said in [
            "php not installed: php -l skipped",
            "php not installed: the filter was not run, only read",
            "  SKIP -HUP: ignored",
            "php not installed",
            "UNVERIFIED on this machine",
            "the 1.x check did not run",
        ] {
            assert!(says_it_did_not_run(said), "{said}");
        }
        assert!(!says_it_did_not_run("ran all 3"));
        let waits = "aibd was not running; asking launchd to start it ...";
        assert!(!says_it_did_not_run(waits), "not_running");
    }

    #[test]
    fn a_result_line_cut_by_a_child_counts_only_by_the_programs_own_count() {
        let cut = OUT
            .replace("test m::e ... ok\n", "test m::e ... warn: x\nok\n")
            .replace("test m::d ... FAILED\n", "test m::d ... ok\n")
            .replace("3 passed; 1 failed", "4 passed; 0 failed");
        let (r, w) = ends(&ALL, &["m::c"], Some(&cut), "", false);
        assert_eq!(r[4], End::SaidSkip, "read");
        assert!(w.is_empty(), "{w:?}");
        // a child's whole line behind the start of ours
        let whole = cut.replace(
            "test m::e ... warn: x\nok\n",
            "test m::e ... test m::a ... ok\nok\n",
        );
        let (r, w) = ends(&ALL, &["m::c"], Some(&whole), "", false);
        assert_eq!(r[4], End::SaidSkip, "read_too");
        assert!(w.is_empty(), "{w:?}");
        // something failed: which one is not known, so it did not run
        let red = cut.replace("4 passed; 0 failed", "3 passed; 1 failed");
        let (r, w) = ends(&ALL, &["m::c"], Some(&red), "", false);
        assert_eq!(r[4], End::NotRun, "not_guessed");
        // nothing failed, and one fewer passed than lines are there
        let less = cut.replace("4 passed; 0 failed", "3 passed; 0 failed");
        let (r, _) = ends(&ALL, &["m::c"], Some(&less), "", false);
        assert_eq!(r[4], End::NotRun, "the_count_says_otherwise");
        assert!(!w.is_empty(), "and_said");
    }

    #[test]
    fn cargos_own_list_of_failures_is_read() {
        let text = "error: test failed, to rerun pass `-p a --test cli`\n\
error: 2 targets failed:\n    `-p a --test cli`\n    `-p b-c --lib`\n    `-p b-c --doc`\n\
note: `-p x --lib` is not one\n";
        assert_eq!(
            cargo_says_failed(text).into_iter().collect::<Vec<_>>(),
            [
                t("a", Kind::Test, "cli"),
                t("b-c", Kind::Lib, "b-c"),
                t("b-c", Kind::Doc, "b-c")
            ]
        );
    }

    fn ends(
        listed: &[&str],
        ignored: &[&str],
        out: Option<&str>,
        rows: &str,
        root: bool,
    ) -> (Vec<End>, Vec<String>) {
        let list = needs::parse(rows).expect("list");
        let have = needs::Have::from([("not-root", Some(!root))]);
        let p = out.map(read_printed);
        let (r, w) = settle(
            "a::lib::a",
            &set(listed),
            &set(ignored),
            p.as_ref(),
            &list,
            &have,
        );
        (r.into_iter().map(|(_, e)| e).collect(), w)
    }

    const ALL: [&str; 5] = ["m::a", "m::b", "m::c", "m::d", "m::e"];

    #[test]
    fn the_list_and_the_run_are_the_same_names() {
        let (r, w) = ends(&ALL, &["m::c"], Some(OUT), "", false);
        assert_eq!(
            r,
            [End::Ok, End::Ok, End::Ignored, End::Failed, End::SaidSkip]
        );
        assert!(w.is_empty(), "{w:?}");
        // a child's own words in the middle of a line are nobody's result
        let echo = OUT.replace(
            "noise of a",
            "GREEN sh -c echo \"test t::a ... ok\nnoise of a",
        );
        assert!(echo.contains("t::a"));
        let (r, w) = ends(&ALL, &["m::c"], Some(&echo), "", false);
        assert_eq!((r[1].clone(), w), (End::Ok, vec![]), "a_childs_words");
        // DB4: one on the list did not run
        let more = ["m::a", "m::b", "m::c", "m::d", "m::e", "m::lost"];
        let (r, _) = ends(&more, &["m::c"], Some(OUT), "", false);
        assert_eq!(r[5], End::NotRun, "lost");
        // one ran that is not on the list
        let (_, w) = ends(&ALL[..4], &["m::c"], Some(OUT), "", false);
        assert_eq!(w.len(), 1, "not_on_the_list {w:?}");
        // DB3: the same test twice
        let twice = OUT.replace("test m::a ... ok\n", "test m::a ... ok\ntest m::a ... ok\n");
        let (_, w) = ends(&ALL, &["m::c"], Some(&twice), "", false);
        assert!(w.iter().any(|w| w.contains("twice")), "twice {w:?}");
        // the same, by a child that is this program again
        let child = "test m::a ... ok\nrunning 1 test\ntest m::a ... \nrunning 1 test\ntest m::a ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s\n";
        let inside = OUT.replace("test m::a ... ok\n", child);
        let (r, w) = ends(&ALL, &["m::c"], Some(&inside), "", false);
        assert_eq!((r[0].clone(), w), (End::Ok, vec![]), "a_child_of_its_own");
        // two children that wrote at once
        let at_once = "test m::a ... ok\nrunning 1 test\nrunning 1 test\ntest m::a ... test m::a ... ok\nok\n";
        let at_once = OUT.replace("test m::a ... ok\n", at_once);
        let (r, w) = ends(&ALL, &["m::c"], Some(&at_once), "", false);
        assert_eq!((r[0].clone(), w), (End::Ok, vec![]), "two_at_once");
        // of two that wrote at once the red one is red, and the one whose end is lost is not green
        let red = OUT.replace("test m::a ... ok\n", "test m::a ... test m::e ... FAILED\n");
        let red = red.replacen("test m::e ... ok\n", "", 1);
        let (r, w) = ends(&ALL, &["m::c"], Some(&red), "", false);
        assert_eq!(r[4], End::Failed, "at_once_red {r:?}");
        assert!(r[0] != End::Ok && !w.is_empty(), "at_once_lost {r:?} {w:?}");
        let other = inside.replacen("test m::a ... ok\n\n", "test m::a ... FAILED\n\n", 1);
        let (_, w) = ends(&ALL, &["m::c"], Some(&other), "", false);
        assert!(w.iter().any(|w| w.contains("twice")), "child_differs {w:?}");
        // ignored and not marked so
        let (_, w) = ends(&ALL, &[], Some(OUT), "", false);
        assert_eq!(w.len(), 1, "ignored_without_a_mark {w:?}");
    }

    #[test]
    fn a_program_that_ended_early_or_left_some_out_does_not_add_up() {
        let cut = OUT.rsplit_once("test result:").expect("line").0.replace(
            "test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
            "",
        );
        let (_, w) = ends(&ALL, &["m::c"], Some(&cut), "", false);
        assert!(w[0].contains("without its result line"), "{w:?}");
        let less = OUT.replace(
            "measured; 0 filtered out; finished in 0.01s",
            "measured; 2 filtered out; finished in 0.01s",
        );
        let (_, w) = ends(&ALL, &["m::c"], Some(&less), "", false);
        assert!(w[0].contains("2 filtered out"), "{w:?}");
        let other = OUT.replace("3 passed; 1 failed", "4 passed; 1 failed");
        let (_, w) = ends(&ALL, &["m::c"], Some(&other), "", false);
        assert!(w[0].contains("its own count"), "{w:?}");
        let (r, _) = ends(&ALL, &["m::c"], None, "", false);
        assert!(r.iter().all(|e| *e == End::NotRun), "never_started");
    }

    #[test]
    fn a_need_that_is_not_there_takes_green_and_red_alike() {
        let rows = "a::lib::a::m::a\tnot-root\twhy\tseat\na::lib::a::m::d\tnot-root\twhy\tseat";
        let (r, _) = ends(&ALL, &["m::c"], Some(OUT), rows, true);
        assert_eq!(
            r[0],
            End::Env("not-root".into(), Some(Did::Ok)),
            "green_is_not_run"
        );
        assert_eq!(
            r[3],
            End::Env("not-root".into(), Some(Did::Failed)),
            "red_is_kept_beside"
        );
        assert_eq!(r[1], End::Ok, "not_on_the_list_is_left");
        // the need is there: the red is red
        let (r, _) = ends(&ALL, &["m::c"], Some(OUT), rows, false);
        assert_eq!(r[3], End::Failed, "red_where_the_need_is");
    }

    #[test]
    fn nothing_but_an_all_green_fit_run_exits_0() {
        let green = Tally {
            ok: 5,
            ignored: 2,
            ..Tally::default()
        };
        assert_eq!(green.exit(), 0, "all_green");
        let with = |f: fn(&mut Tally)| {
            let mut t = green.clone();
            f(&mut t);
            (t.exit(), !t.why_not().is_empty())
        };
        assert_eq!(with(|t| t.failed = 1), (1, true), "red");
        assert_eq!(with(|t| t.not_run = 1), (1, true), "not_run");
        assert_eq!(with(|t| t.wrong = 1), (1, true), "does_not_add_up");
        assert_eq!(with(|t| t.env = 1), (3, true), "env");
        assert_eq!(with(|t| t.said_skip = 1), (3, true), "said_skip");
        assert_eq!(
            with(|t| t.not_evidence = vec!["in_groups".into()]),
            (3, true),
            "in_groups"
        );
        assert_eq!(
            with(|t| {
                t.no_room = true;
                t.not_run = 9;
            }),
            (5, true),
            "no_room"
        );
        assert_eq!(with(|t| t.ok = 0), (3, true), "nothing_green");
    }

    #[test]
    fn a_green_test_may_print_a_full_disk_and_a_red_one_may_not() {
        let green = "test a ... ok\nsuccesses:\n---- a stdout ----\nx (os error 28)\ntest result: ok. 1 passed\n";
        assert_eq!(room::full_mark(&outside_green(green)), None, "green");
        let talks = green.replace("x (os", "Running the cleaner\nx (os");
        assert_eq!(room::full_mark(&outside_green(&talks)), None, "it talks");
        let red = green.replace("successes:", "failures:");
        assert!(room::full_mark(&outside_green(&red)).is_some(), "red");
        let link = "error: linking failed: No space left on device\n";
        assert!(room::full_mark(&outside_green(link)).is_some(), "link");
    }

    #[test]
    fn only_a_plain_test_program_of_this_tree_may_be_deleted() {
        let d = tempfile::tempdir().expect("tempdir");
        let root = d.path().join("tree");
        let deps = root.join("target/debug/deps");
        std::fs::create_dir_all(&deps).expect("dirs");
        let elsewhere = d.path().join("shared/debug/deps");
        std::fs::create_dir_all(&elsewhere).expect("dirs");
        let w = |p: PathBuf| {
            std::fs::write(&p, "x").expect("write");
            p
        };
        let target = root.join("target");
        assert!(
            deletable(&w(deps.join("a-1")), &target, &root).is_some(),
            "its_own"
        );
        assert!(
            deletable(&w(root.join("target/debug/a")), &target, &root).is_none(),
            "not_in_deps"
        );
        assert!(
            deletable(&w(root.join("a.rs")), &target, &root).is_none(),
            "source"
        );
        // CARGO_TARGET_DIR shared with other work
        let shared = w(elsewhere.join("a-1"));
        assert!(
            deletable(&shared, &d.path().join("shared"), &root).is_none(),
            "shared_target"
        );
        #[cfg(unix)]
        {
            let link = deps.join("l-1");
            std::os::unix::fs::symlink(&shared, &link).expect("link");
            assert!(deletable(&link, &target, &root).is_none(), "link");
            let door = root.join("target/debug/door");
            std::os::unix::fs::symlink(&elsewhere, &door).expect("link");
            assert!(
                deletable(&door.join("a-1"), &target, &root).is_none(),
                "through_a_link"
            );
        }
    }

    // ── a small real workspace, run for real ──

    fn put(root: &Path, files: &[(&str, &str)]) {
        for (p, text) in files {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dirs");
            std::fs::write(p, text).expect("write");
        }
    }

    /// Two packages that both have a test target `cli`; `a::KIT` is on only when the whole
    /// workspace is chosen, because `b`'s tests ask for it.
    fn workspace(extra: &[(&str, &str)]) -> (tempfile::TempDir, Args) {
        let d = tempfile::tempdir().expect("tempdir");
        let root = d.path().join("ws");
        put(
            &root,
            &[
                (".gitignore", "/target\n"),
                (
                    "Cargo.toml",
                    "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
                ),
                (
                    "Cargo.lock",
                    "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"b\"\nversion = \"0.1.0\"\ndependencies = [\n \"a\",\n]\n",
                ),
                (
                    "a/Cargo.toml",
                    "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[features]\nkit = []\n",
                ),
                (
                    "a/src/lib.rs",
                    "/// ```\n/// assert_eq!(a::one(), 1);\n/// ```\npub fn one() -> u8 { 1 }\npub const KIT: bool = cfg!(feature = \"kit\");\n#[cfg(test)]\nmod tests { #[test] fn unit() {} #[test] #[ignore] fn left() {} }\n",
                ),
                (
                    "a/tests/cli.rs",
                    "#[test] fn kit_is_on() { assert!(a::KIT); }\n",
                ),
                (
                    "b/Cargo.toml",
                    "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dev-dependencies]\na = { path = \"../a\", features = [\"kit\"] }\n",
                ),
                (
                    "b/src/main.rs",
                    "fn main() {}\n#[test] #[should_panic] fn falls() { panic!() }\n",
                ),
                ("b/tests/cli.rs", "#[test] fn same_target_name() {}\n"),
                ("b/tests/other.rs", "#[test] fn alone() {}\n"),
            ],
        );
        put(&root, extra);
        let git = |args: &[&str]| {
            let o = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(["-c", "commit.gpgsign=false", "-c", "init.defaultBranch=m"])
                .args(args)
                .output()
                .expect("git");
            assert!(o.status.success(), "git {args:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        git(&["commit", "-qm", "x"]);
        let commit = git(&["rev-parse", "HEAD"]);
        let a = Args {
            root: real_root(&root).expect("root"),
            leases: aib_lease::Paths {
                lease: d.path().join("lease.json"),
            },
            commit,
            out: d.path().join("out"),
            lease: None,
            early: true,
            batched: true,
            start: room::SUITE_START,
            floor: 0,
            budget: None,
            // other tests run cargo beside this one
            alone: |_| Ok(()),
            free: Box::new(env_check::free),
            stopped: || false,
        };
        (d, a)
    }

    fn ran(a: &Args) -> (u8, BTreeMap<String, String>, Value) {
        let out = make_out(&a.out, &a.root).expect("out");
        let code = suite(a, &out).expect("suite");
        let rows = std::fs::read_to_string(out.join("results.jsonl")).unwrap_or_default();
        let rows = rows
            .lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).expect("row");
                let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
                (s("test"), s("end"))
            })
            .collect();
        let end = std::fs::read_to_string(out.join("SUITE.json")).unwrap_or("null".into());
        (code, rows, serde_json::from_str(&end).expect("end"))
    }

    const EVERY: [(&str, &str); 8] = [
        ("a::doc::a::a/src/lib.rs - one (line 1)", "ok"),
        ("a::lib::a::tests::left", "ignored"),
        ("a::lib::a::tests::unit", "ok"),
        ("a::test::cli::kit_is_on", "ok"),
        ("b::bin::b::falls", "ok"),
        ("b::test::cli::same_target_name", "ok"),
        ("b::test::other::alone", "ok"),
        ("", ""),
    ];

    fn every() -> BTreeMap<String, String> {
        EVERY
            .iter()
            .filter(|(n, _)| !n.is_empty())
            .map(|(n, e)| ((*n).to_owned(), (*e).to_owned()))
            .collect()
    }

    #[test]
    fn a_windows_path_is_written_as_cargo_writes_it() {
        assert_eq!(as_cargo_writes(r"\\?\C:\ws"), r"C:\ws", "no_prefix");
        assert_eq!(as_cargo_writes(r"C:\ws"), r"C:\ws", "as_it_is");
        let net = r"\\?\UNC\host\ws";
        assert_eq!(as_cargo_writes(net), net, "a_network_path_stays");
    }

    #[test]
    fn a_doc_test_has_one_name_on_three_systems() {
        let said = "running 1 test\ntest a\\src\\lib.rs - one (line 1) ... ok\n\nsuccesses:\n\n---- a\\src\\lib.rs - one (line 1) stdout ----\nskipped: C:\\x\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
        let p = read_printed(&doc_name(said));
        let name = "a/src/lib.rs - one (line 1)";
        assert_eq!(p.did.get(name), Some(&Did::Ok), "one_name");
        assert!(p.skipped.contains(name), "its_output_is_found");
    }

    #[test]
    fn in_groups_every_test_runs_once_and_it_is_no_evidence() {
        let (_d, a) = workspace(&[]);
        let (code, rows, end) = ran(&a);
        assert_eq!(rows, every(), "every_test_once");
        assert_eq!(code, 3, "never_0_in_groups");
        let why = end["not_evidence"].as_array().expect("reasons");
        assert!(why.contains(&json!("in_groups")), "said_why {why:?}");
        assert_eq!(end["problems"], json!([]));
        assert!(end["groups"].as_u64() > Some(3), "really in groups");
        // the test programs are gone, the build is not
        let deps = a.root.join("target/debug/deps");
        let left = |start: &str| {
            std::fs::read_dir(&deps)
                .expect("deps")
                .flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.starts_with(start) && (n.ends_with(".exe") || !n.contains('.'))
                })
                .count()
        };
        assert_eq!(left("cli-"), 0, "test programs deleted");
        assert!(deps.read_dir().expect("deps").count() > 0, "build kept");
    }

    #[test]
    fn groups_of_a_kind_begin_with_one_and_double_at_most() {
        let more = ["x", "y", "z"].map(|n| format!("a/tests/{n}.rs"));
        let more: Vec<_> = more
            .iter()
            .map(|p| (p.as_str(), "#[test] fn t() {}\n"))
            .collect();
        let (_d, a) = workspace(&more);
        let (_, rows, _) = ran(&a);
        assert_eq!(rows.len(), every().len() + 3, "every_test_once");
        let said = std::fs::read_to_string(a.out.join("groups.jsonl")).expect("groups");
        let sizes = |flag: &str| -> Vec<usize> {
            said.lines()
                .map(|l| serde_json::from_str::<Value>(l).expect("row"))
                .filter_map(|v| v["pick"].as_array().cloned())
                .map(|p| p.iter().filter(|w| *w == flag).count())
                .filter(|n| *n > 0)
                .collect()
        };
        // five names: one, two, and the two that are left
        assert_eq!(sizes("--test"), [1, 2, 2], "one_then_double");
        assert_eq!(sizes("--bin"), [1], "bins");
    }

    #[test]
    fn at_once_it_is_the_same_tests() {
        let (_d, mut a) = workspace(&[]);
        a.batched = false;
        a.start = 0;
        let (code, rows, end) = ran(&a);
        assert_eq!(rows, every(), "every_test_once");
        assert_eq!(end["groups"], 1, "at_once");
        let why = end["not_evidence"].to_string();
        assert!(!why.contains("in_groups"), "{why}");
        // --early on a machine that does not fit (no lease for this) is never 0
        assert_eq!(code, 3, "never_0_when_early");
    }

    #[test]
    fn a_red_a_skip_and_a_program_that_dies_are_each_said() {
        let (_d, a) = workspace(&[
            (
                "b/tests/other.rs",
                "#[test] fn alone() { panic!(\"no\") }\n#[test] fn quiet() { eprintln!(\"skip: nothing here\"); }\n",
            ),
            (
                "b/tests/dies.rs",
                "#[test] fn dies() { std::process::exit(3) }\n",
            ),
        ]);
        let (code, rows, end) = ran(&a);
        assert_eq!(rows["b::test::other::alone"], "FAILED");
        assert_eq!(rows["b::test::other::quiet"], "SAID-SKIP");
        assert_eq!(rows["b::test::dies::dies"], "NOT-RUN");
        assert_eq!(rows["a::test::cli::kit_is_on"], "ok", "the rest still ran");
        assert_eq!(code, 1);
        assert_eq!(end["failed"], 1);
    }

    #[test]
    fn a_program_that_ends_badly_after_its_green_line_is_said_beside_another_red() {
        let late = "extern \"C\" { fn atexit(f: extern \"C\" fn()) -> i32; fn _exit(c: i32) -> !; }\nextern \"C\" fn late() { unsafe { _exit(9) } }\n#[test] fn fine() { unsafe { atexit(late); } }\n";
        let (_d, mut a) = workspace(&[
            ("b/tests/late.rs", late),
            (
                "b/tests/other.rs",
                "#[test] fn alone() { panic!(\"no\") }\n",
            ),
        ]);
        a.batched = false;
        a.start = 0;
        let (code, rows, end) = ran(&a);
        assert_eq!(rows["b::test::other::alone"], "FAILED");
        assert_eq!(rows["b::test::late::fine"], "ok", "green by its own line");
        assert_eq!(
            end["problems"],
            json!(["b::test::late: cargo says it failed, no red test says why"])
        );
        assert_eq!(code, 1);
    }

    #[test]
    fn a_red_that_prints_a_full_disk_is_not_run_again() {
        let (_d, a) = workspace(&[(
            "b/tests/other.rs",
            "#[test] fn alone() { panic!(\"x (os error 28)\") }\n",
        )]);
        let (code, rows, end) = ran(&a);
        assert_eq!(rows["b::test::other::alone"], "FAILED", "a red is a red");
        assert_eq!(end["failed"], 1);
        assert_eq!(code, 1);
    }

    #[test]
    fn a_tree_that_changed_on_the_way_stops_it() {
        // the first group's test writes into the tree, as another seat might
        let (_d, a) = workspace(&[(
            "a/src/lib.rs",
            "pub const KIT: bool = cfg!(feature = \"kit\");\n#[test] fn writes() { std::fs::write(\"../new.txt\", \"x\").unwrap() }\n",
        )]);
        let (code, rows, end) = ran(&a);
        assert_eq!(rows.len(), 1, "nothing after the first group {rows:?}");
        assert!(end["not_run"].as_u64() > Some(3), "the rest is said");
        assert_eq!(code, 1);
    }

    #[test]
    fn a_target_that_does_not_build_has_run_nothing() {
        let (_d, a) = workspace(&[("b/tests/other.rs", "#[test] fn alone() { nothing }\n")]);
        let (code, rows, end) = ran(&a);
        assert!(!rows.contains_key("b::test::other::alone"));
        let said = end["problems"].to_string();
        assert!(
            said.contains("b::test::other: did not build"),
            "named {said}"
        );
        assert_eq!(code, 1);
    }

    #[test]
    fn an_unfit_environment_does_not_start_without_early() {
        let (_d, mut a) = workspace(&[]);
        a.early = false;
        // no lease was taken for this run
        let (code, rows, _) = ran(&a);
        assert_eq!(code, 4, "did_not_start");
        assert!(rows.is_empty(), "nothing_ran");
    }

    #[test]
    fn beside_another_run_it_does_not_start_early_or_not() {
        let (_d, mut a) = workspace(&[]);
        a.alone = |f| {
            // the other tests' cargo is not what this one is about
            let mut f = f.clone();
            f.others = Some(vec![]);
            env_check::nobody_else(&f)
        };
        let theirs = json!({"run_id": "theirs", "expiry_epoch": 1e12});
        std::fs::write(&a.leases.lease, theirs.to_string()).expect("lease");
        assert!(a.early, "early");
        let (code, rows, _) = ran(&a);
        assert_eq!(code, 4, "did_not_start");
        assert!(rows.is_empty(), "nothing_ran");
        assert!(!a.root.join("target").exists(), "nothing_built");
    }

    /// A test target that writes a little into `at` over and over for a minute.
    fn beating(at: &Path) -> String {
        format!(
            "use std::io::Write;\n#[test] fn beats() {{ for _ in 0..600 {{ \
             std::fs::OpenOptions::new().create(true).append(true).open({at:?}).unwrap().write_all(b\"x\").unwrap(); \
             std::thread::sleep(std::time::Duration::from_millis(100)); }} }}\n"
        )
    }

    #[allow(clippy::disallowed_methods)] // as a test may: whether a file still grows
    fn still_beats(at: &Path) -> bool {
        let size = || std::fs::metadata(at).map_or(0, |m| m.len());
        let was = size();
        assert!(was > 0, "it never began");
        std::thread::sleep(Duration::from_millis(1500));
        size() != was
    }

    #[test]
    fn short_of_disk_on_the_way_cargo_is_stopped_and_what_it_built_is_gone() {
        let beat = tempfile::tempdir().expect("tempdir");
        let at = beat.path().join("beat");
        let (_d, mut a) = workspace(&[("b/tests/other.rs", &beating(&at))]);
        a.batched = false;
        a.start = 0;
        a.floor = 100;
        let seen = at.clone();
        a.free = Box::new(move |_| Some(if seen.exists() { 99 } else { room::SUITE_START }));
        let begun = Instant::now();
        let (code, rows, end) = ran(&a);
        assert!(!still_beats(&at), "its test still runs");
        assert!(begun.elapsed() < Duration::from_secs(50), "waited for it");
        assert_eq!(code, 5, "stopped");
        assert!(rows.is_empty(), "nothing_counted");
        assert_eq!(end["not_run"], 6, "every target is said");
        let said = std::fs::read_to_string(a.out.join("groups.jsonl")).expect("groups");
        let group: Value = serde_json::from_str(said.lines().next().expect("row")).expect("row");
        assert_eq!(group["deleted"], 5, "what it built is deleted {group}");
    }

    #[test]
    fn asked_to_stop_it_takes_its_cargo_along_and_settles_nothing() {
        static BEAT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        let beat = tempfile::tempdir().expect("tempdir");
        let at = BEAT.get_or_init(|| beat.path().join("beat"));
        let (_d, mut a) = workspace(&[("b/tests/other.rs", &beating(at))]);
        a.batched = false;
        a.start = 0;
        a.stopped = || BEAT.get().is_some_and(|p| p.exists());
        let out = make_out(&a.out, &a.root).expect("out");
        let begun = Instant::now();
        let said = suite(&a, &out);
        assert!(!still_beats(at), "its test still runs");
        assert!(begun.elapsed() < Duration::from_secs(50), "waited for it");
        assert_eq!(said, Err(ASKED.to_owned()), "said");
        assert!(!out.join("SUITE.json").exists(), "nothing_settled");
    }

    #[test]
    fn a_tool_that_is_not_there_makes_it_no_evidence() {
        let mut f = env_check::tests::fit();
        assert_eq!(unfit_as_evidence(&f, &[]), Vec::<String>::new(), "fit");
        f.tools.remove("ssh");
        assert_eq!(unfit_as_evidence(&f, &[]), ["tools_missing(ssh)"]);
        let t = Tally {
            ok: 5,
            not_evidence: unfit_as_evidence(&f, &[]),
            ..Tally::default()
        };
        assert_eq!(t.exit(), 3, "never_0");
    }

    #[test]
    fn no_room_stops_and_says_what_did_not_run() {
        let (_d, mut a) = workspace(&[]);
        a.floor = u64::MAX;
        let (code, rows, end) = ran(&a);
        assert_eq!(code, 5, "stopped");
        assert!(rows.is_empty(), "nothing_counted");
        assert_eq!(end["not_run"], 6, "every target is said");
    }

    #[test]
    fn a_wrong_list_of_needs_stops_the_start() {
        let (_d, a) = workspace(&[(needs::LIST, "a::lib::a::tests::*\tgit\twhy\tseat\n")]);
        assert_eq!(ran(&a).0, 4);
    }

    #[test]
    fn the_floor_goes_only_up_and_the_record_is_outside_the_tree() {
        let c = env_check::tests::HEAD;
        let args = |v: &[&str]| {
            let mut a: Vec<String> = ["--commit", c, "--out", "x"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            a.extend(v.iter().map(|s| (*s).to_owned()));
            parse_args(&a)
        };
        let floor = |v: &[&str]| args(v).ok().map(|a| a.floor);
        assert_eq!(floor(&["--floor-gb", "1"]), Some(room::FLOOR), "not_down");
        assert_eq!(floor(&["--floor-gb", "20"]), Some(20 * room::GIB), "up");
        assert!(args(&["--skip", "x"]).is_err(), "no_other_switch");
        let d = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(d.path()).expect("root");
        assert!(make_out(&root.join("out"), &root).is_err(), "inside");
        assert!(!root.join("out").exists(), "and_not_left_there");
        assert!(make_out(&root, &root).is_err(), "not_new");
    }
}
