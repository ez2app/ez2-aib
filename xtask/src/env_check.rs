//! `aib-xtask env-check`: is this machine, and **this process**, fit for a whole test suite, a
//! knife round or a build (DESIGN-env-check r2; suite-env 2c, R36, R47). It only measures: no
//! setting is changed, nothing is installed, no network.
//!
//! What a suite needs belongs to the process that starts cargo (its limits, its priority, its
//! environment), so `suite-run` calls [`measure`] in itself right before it starts, and a
//! reading of another process or of two minutes ago is never used for it. The command by itself
//! answers "may I start here".
//!
//! - Every item is `ok`, `bad`, `missing`, `unknown` or `n/a`; on a required item everything but
//!   `ok` and `n/a` fails the check (R25). There is no switch to go on anyway.
//! - Nothing private is printed (R28): a value is a number, a version, a fixed word or the
//!   **name** of an environment variable. What git says in its own words is never copied.
//!
//! Exit: 0 every required item fits, 1 one does not (or could not be measured, or the file was
//! not written), 2 a bad call.

use crate::date_scan;
use aib_knife::{needs, room};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

pub const USAGE: &str = "aib-xtask env-check --for suite|knife|build [--commit SHA40] [--root DIR] [--lease RUN_ID] [--budget-gb N] [--out ENV.json]";

/// What the machine is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Suite,
    Knife,
    Build,
}

impl For {
    pub fn word(self) -> &'static str {
        match self {
            For::Suite => "suite",
            For::Knife => "knife",
            For::Build => "build",
        }
    }

    /// The free space to start with.
    fn start(self) -> u64 {
        match self {
            For::Suite => room::SUITE_START,
            For::Knife => room::FLOOR + room::KNIFE_ROOT,
            For::Build => room::FLOOR,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Bad,
    Missing,
    Unknown,
    NotHere,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Bad => "bad",
            State::Missing => "missing",
            State::Unknown => "unknown",
            State::NotHere => "n/a",
        }
    }

    /// `Some(true)` fits, `Some(false)` does not, `None` was not measured.
    fn of(fits: Option<bool>) -> State {
        match fits {
            Some(true) => State::Ok,
            Some(false) => State::Bad,
            None => State::Unknown,
        }
    }
}

/// The run lease of this machine, as this run sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lease {
    /// Held by the run named with `--lease`, not run out.
    Ours,
    /// Held by another run.
    Other,
    /// Ours, and its time is over.
    RanOut,
    /// No lease file: nobody took one, or this machine has no such record.
    None,
    Unreadable,
}

impl Lease {
    fn word(self) -> &'static str {
        match self {
            Lease::Ours => "ours",
            Lease::Other => "another-run",
            Lease::RanOut => "ran-out",
            Lease::None => "none-recorded",
            Lease::Unreadable => "unreadable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub epoch: i64,
    /// Seconds east of UTC.
    pub offset: i64,
}

/// Everything measured, before anything is judged. Tests make one by hand.
#[derive(Debug, Clone)]
pub struct Facts {
    pub os: &'static str,
    /// `--show-toplevel` is the root asked about.
    pub top_is_root: Option<bool>,
    pub head: Option<String>,
    pub tree: Option<String>,
    pub changed: Option<usize>,
    /// Files git was told not to look at (assume-unchanged, skip-worktree).
    pub hidden: Option<usize>,
    /// [`tree_state`]
    pub state: Option<String>,
    pub terminal: Option<bool>,
    pub hup_ignored: Option<bool>,
    pub int_ignored: Option<bool>,
    pub orphan: Option<bool>,
    /// Soft, hard; `u64::MAX` = unlimited.
    pub files: Option<(u64, u64)>,
    pub nice: Option<i64>,
    /// Every environment variable's name that this check knows or lists.
    pub env: BTreeSet<String>,
    pub incremental: &'static str,
    /// Other programs running that must not, by their fixed names.
    pub others: Option<Vec<&'static str>>,
    pub lease: Lease,
    pub root_user: Option<bool>,
    /// A file with no permissions could still be read.
    pub reads_locked: Option<bool>,
    /// Can git read the repository, with the person's settings and without them.
    pub git_reads: [Result<(), &'static str>; 2],
    /// Where each git is (`system`, `home`, `other`) and its version.
    pub gits: Vec<(&'static str, Option<[u64; 3]>)>,
    /// The first git on `PATH` is git itself and not a script put before it. A sandbox's script may
    /// leave out hooks and programs a test is about (found 2026-12-22: 4 reds on a cloud machine).
    pub plain_git: Option<bool>,
    /// Tools found, with a version when one is asked.
    pub tools: BTreeMap<&'static str, String>,
    pub clock: Option<Clock>,
    pub zone: Option<String>,
    pub free: Option<u64>,
    /// `(budget, used)`.
    pub budget: Option<(u64, u64)>,
    pub pipe: Option<bool>,
    pub rustc: Option<String>,
    pub rustc_wanted: Option<String>,
    pub cargo: Option<String>,
    pub session: Option<String>,
    pub desktop: Option<bool>,
    pub load: Option<String>,
    pub cargo_configs: usize,
    pub dates: date_scan::Found,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: &'static str,
    pub what: &'static str,
    pub state: State,
    pub required: bool,
    pub value: String,
}

impl Row {
    pub fn fails(&self) -> bool {
        self.required && !matches!(self.state, State::Ok | State::NotHere)
    }
}

/// Variables that change what is compiled or which tests really run.
const CHANGES_RESULTS: [&str; 11] = [
    "AIBD_REAL_CLAUDE",
    "AIB_FIXTURE_PREBUILT",
    "AIB_PAGE_TESTS_NO_NODE",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTDOC",
    "RUSTDOCFLAGS",
    "RUSTFLAGS",
    "RUST_TEST_THREADS",
];

fn changes_results(name: &str) -> bool {
    // only how many at once and where to: the same programs, the same tests
    let only_where = [
        "CARGO_BUILD_JOBS",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_BUILD_BUILD_DIR",
        "CARGO_TARGET_DIR",
    ];
    CHANGES_RESULTS.contains(&name)
        || ([
            "RUST_TEST_",
            "CARGO_PROFILE_",
            "CARGO_BUILD_",
            "CARGO_TARGET_",
        ]
        .iter()
        .any(|p| name.starts_with(p))
            && !only_where.contains(&name))
}

/// The names worth listing at all.
fn listed(name: &str) -> bool {
    ["GIT_", "CARGO", "RUST", "AIB_", "AIBD_", "EZ2_"]
        .iter()
        .any(|p| name.starts_with(p))
}

/// Programs a suite or a knife round does not share a machine with.
const ALONE_FROM: [&str; 17] = [
    "cargo",
    "rustc",
    "rustdoc",
    "clippy-driver",
    "cargo-clippy",
    "aib-knife",
    "aib-xtask",
    "chrome",
    "chromium",
    // as Linux cuts `chrome-headless-shell`, and whole
    "chrome-headless",
    "chrome-headless-shell",
    "headless_shell",
    "google-chrome",
    "Google Chrome",
    "Google Chrome for Testing",
    "Microsoft Edge",
    "msedge",
];

/// Minutes to the next local midnight.
fn to_midnight(c: Clock) -> i64 {
    (86_400 - (c.epoch + c.offset).rem_euclid(86_400)) / 60
}

fn names(f: &Facts, pick: impl Fn(&str) -> bool) -> Vec<&str> {
    f.env
        .iter()
        .map(String::as_str)
        .filter(|n| pick(n))
        .collect()
}

fn list(v: &[&str]) -> String {
    if v.is_empty() {
        "none".into()
    } else {
        v.join(",")
    }
}

fn yes_no(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }
}

/// The tools this machine lacks (E11b). A test may go green for want of one without a word (R46).
pub fn tools_missing(f: &Facts) -> Vec<&'static str> {
    TOOLS
        .iter()
        .map(|(t, _)| *t)
        .filter(|t| !f.tools.contains_key(t))
        .collect()
}

/// Whether anything may be started here at all, `--early` or not: a build beside somebody else's
/// deletes and overwrites what that one still needs. Only a lease nobody wrote down may be passed
/// over; what was not measured is not "nobody" (R25).
pub fn nobody_else(f: &Facts) -> Result<(), String> {
    let others = match &f.others {
        None => "not-measured".into(),
        Some(o) => list(o),
    };
    match f.lease {
        Lease::Ours | Lease::None if others == "none" => Ok(()),
        l => Err(format!("others={others} lease={}", l.word())),
    }
}

/// Judge what was measured. Pure.
pub fn judge(f: &Facts, want: For, commit: Option<&str>) -> Vec<Row> {
    let (s, k, b) = (want == For::Suite, want == For::Knife, want == For::Build);
    let mut rows = Vec::new();
    let mut row = |id, what, state, required, value: String| {
        rows.push(Row {
            id,
            what,
            state,
            required,
            value,
        });
    };
    let windows = f.os == "windows";

    let same = match (commit, &f.head) {
        (Some(c), Some(h)) => Some(c == h),
        _ => None,
    };
    let clean = match (f.changed, f.hidden) {
        (Some(c), Some(h)) => Some(c == 0 && h == 0),
        _ => None,
    };
    let mut all = vec![f.top_is_root, same, f.tree.as_ref().map(|_| true)];
    if s {
        all.push(clean);
    }
    let repo = if all.contains(&Some(false)) {
        State::Bad
    } else if all.contains(&None) {
        State::Unknown
    } else {
        State::Ok
    };
    row(
        "E1",
        "repository",
        repo,
        s || k,
        format!(
            "head={} tree={} is_root={} as_asked={} changed={} hidden={}",
            f.head.as_deref().unwrap_or("unknown"),
            f.tree.as_deref().unwrap_or("unknown"),
            yes_no(f.top_is_root),
            yes_no(same),
            f.changed.map_or("unknown".into(), |n| n.to_string()),
            f.hidden.map_or("unknown".into(), |n| n.to_string()),
        ),
    );
    row(
        "E2",
        "no-terminal",
        State::of(f.terminal.map(|t| !t)),
        s,
        format!("terminal={}", yes_no(f.terminal)),
    );
    let background = [f.hup_ignored, f.int_ignored, f.orphan];
    row(
        "E3",
        "not-in-background",
        if background.contains(&Some(true)) {
            State::Bad
        } else if background.contains(&None) {
            State::Unknown
        } else {
            State::Ok
        },
        s || k,
        format!(
            "hup_ignored={} int_ignored={} orphan={}",
            yes_no(f.hup_ignored),
            yes_no(f.int_ignored),
            yes_no(f.orphan)
        ),
    );
    row(
        "E4",
        "open-files",
        if windows {
            State::NotHere
        } else {
            State::of(f.files.map(|(soft, _)| soft >= 4096))
        },
        s,
        f.files.map_or("unknown".into(), |(soft, hard)| {
            let n = |v: u64| {
                if v == u64::MAX {
                    "unlimited".into()
                } else {
                    v.to_string()
                }
            };
            format!("soft={} hard={}", n(soft), n(hard))
        }),
    );
    row(
        "E5",
        "priority",
        State::of(f.nice.map(|n| n == 0)),
        s || k,
        f.nice.map_or("unknown".into(), |n| format!("nice={n}")),
    );
    let git = names(f, |n| n.starts_with("GIT_"));
    row(
        "E6",
        "git-variables",
        State::of(Some(git.is_empty())),
        true,
        list(&git),
    );
    row(
        "E7",
        "cargo-variables",
        State::Ok,
        false,
        format!(
            "{} incremental={}",
            list(&names(f, |n| n.starts_with("CARGO"))),
            f.incremental
        ),
    );
    row(
        "E8",
        "machine-to-itself",
        match (&f.others, f.lease) {
            (Some(o), _) if !o.is_empty() => State::Bad,
            (_, Lease::Other | Lease::RanOut) => State::Bad,
            (Some(_), Lease::Ours) => State::Ok,
            _ => State::Unknown,
        },
        s || k,
        format!(
            "others={} lease={}",
            f.others.as_ref().map_or("unknown".into(), |o| list(o)),
            f.lease.word()
        ),
    );
    row(
        "E9",
        "not-root",
        State::of(not_root(f)),
        s,
        format!(
            "root={} reads_locked_file={}",
            yes_no(f.root_user),
            yes_no(f.reads_locked)
        ),
    );
    let say = |r: &Result<(), &'static str>| match r {
        Ok(()) => "ok",
        Err(why) => why,
    };
    row(
        "E10",
        "git-reads-it",
        State::of(Some(f.git_reads.iter().all(Result::is_ok))),
        false,
        format!(
            "as_is={} without_settings={}",
            say(&f.git_reads[0]),
            say(&f.git_reads[1])
        ),
    );
    row(
        "E11",
        "git-version",
        if f.gits.is_empty() {
            State::Missing
        } else if f.plain_git == Some(false) {
            State::Bad
        } else if f.plain_git.is_none() || f.gits.iter().any(|(_, v)| v.is_none()) {
            State::Unknown
        } else {
            State::of(Some(
                f.gits
                    .iter()
                    .all(|(_, v)| v.is_some_and(|v| v >= [2, 40, 0])),
            ))
        },
        s || k,
        list(
            &f.gits
                .iter()
                .map(|(at, v)| match v {
                    Some([a, b, c]) => format!("{at}:{a}.{b}.{c}"),
                    None => format!("{at}:unknown"),
                })
                .chain([format!("first_is_a_program:{}", yes_no(f.plain_git))])
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ),
    );
    let absent = tools_missing(f);
    row(
        "E11b",
        "tools",
        if absent.is_empty() {
            State::Ok
        } else {
            State::Missing
        },
        false,
        format!(
            "found={} missing={}",
            list(
                &f.tools
                    .iter()
                    .map(|(t, v)| format!("{t}:{v}"))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            ),
            list(&absent)
        ),
    );
    row(
        "E12",
        "time",
        match (f.clock, &f.zone) {
            (Some(c), _) if to_midnight(c) < 30 => State::Bad,
            (Some(_), Some(_)) => State::Ok,
            _ => State::Unknown,
        },
        false,
        format!(
            "zone={} minutes_to_midnight={}",
            f.zone.as_deref().unwrap_or("unknown"),
            f.clock
                .map_or("unknown".into(), |c| to_midnight(c).to_string())
        ),
    );
    let free = room::available(f.free, f.budget);
    row(
        "E13",
        "disk",
        State::of(free.map(|a| a >= want.start())),
        true,
        format!(
            "free={} needs={} budget={}",
            free.map_or("unknown".into(), room::gib),
            room::gib(want.start()),
            f.budget.map_or("unknown".into(), |(b, used)| format!(
                "{}/used={}",
                room::gib(b),
                room::gib(used)
            ))
        ),
    );
    row(
        "E14",
        "pipe",
        State::of(f.pipe),
        false,
        format!("child_reads_and_answers={}", yes_no(f.pipe)),
    );
    let pinned = match (&f.rustc, &f.rustc_wanted) {
        (Some(a), Some(b)) => Some(a == b),
        _ => None,
    };
    row(
        "E15",
        "toolchain",
        match (State::of(pinned), &f.cargo) {
            (State::Ok, None) => State::Unknown,
            (st, _) => st,
        },
        s || k,
        format!(
            "rustc={} pinned={} cargo={}",
            f.rustc.as_deref().unwrap_or("unknown"),
            f.rustc_wanted.as_deref().unwrap_or("unknown"),
            f.cargo.as_deref().unwrap_or("unknown")
        ),
    );
    let odd = names(f, changes_results);
    let rest = names(f, |n| {
        !changes_results(n) && !n.starts_with("GIT_") && !n.starts_with("CARGO")
    });
    row(
        "E16",
        "variables-that-change-results",
        State::of(Some(odd.is_empty())),
        !b,
        format!(
            "{} listed_only={} cargo_config_files={}",
            list(&odd),
            list(&rest),
            f.cargo_configs
        ),
    );
    row(
        "E17",
        "login-session",
        if f.os == "macos" {
            State::of(f.session.as_ref().map(|v| v == "Aqua"))
        } else {
            State::Unknown
        },
        k && f.os == "macos",
        f.session.clone().unwrap_or_else(|| "not-measured".into()),
    );
    row(
        "E18",
        "load",
        if f.load.is_some() {
            State::Ok
        } else {
            State::Unknown
        },
        false,
        f.load.clone().unwrap_or_else(|| "unknown".into()),
    );
    row(
        "E19",
        "dates-written-in-tests",
        if f.clock.is_none() || f.dates.unread > 0 {
            State::Unknown
        } else {
            State::of(Some(f.dates.near.is_empty()))
        },
        false,
        format!(
            "near={} not_checked_which_clock dates={} unread_files={} reads=2026-01-02,Jan-2",
            f.dates.near.len(),
            f.dates.dates,
            f.dates.unread
        ),
    );
    rows
}

/// Permission tests mean something here: not root, and a locked file is really locked.
fn not_root(f: &Facts) -> Option<bool> {
    match (f.root_user, f.reads_locked) {
        (Some(true), _) | (_, Some(true)) => Some(false),
        (Some(false), Some(false)) => Some(true),
        // no such file mode on Windows: the elevation answers alone
        (Some(false), None) if f.os == "windows" => Some(true),
        _ => None,
    }
}

/// What this machine has of the words of `test-needs.tsv`.
pub fn have(f: &Facts) -> needs::Have {
    let tool = |t: &str| Some(f.tools.contains_key(t));
    needs::Have::from([
        (
            "browser",
            Some(f.tools.contains_key("chrome")).filter(|b| *b),
        ),
        ("desktop", f.desktop),
        ("git", Some(!f.gits.is_empty())),
        ("macos", Some(f.os == "macos")),
        ("node", tool("node")),
        (
            "not-nohup",
            match (f.hup_ignored, f.int_ignored) {
                (Some(a), Some(b)) => Some(!a && !b),
                _ => None,
            },
        ),
        ("not-root", not_root(f)),
        ("plain-git", f.plain_git),
        ("php", tool("php")),
        ("python3", tool("python3")),
        ("ssh", tool("ssh")),
        ("ssh-keygen", tool("ssh-keygen")),
        ("stdin-pipe", f.pipe),
        ("windows", Some(f.os == "windows")),
    ])
}

/// What two runs must share before their results may be compared: a fixed list of fields, none
/// of them a time or a size. `None` when one was not measured. Printed only; nothing uses it to
/// run less.
pub fn key(f: &Facts) -> Option<String> {
    if f.gits.is_empty() || f.gits.iter().any(|(_, v)| v.is_none()) {
        return None;
    }
    let v = json!({
        "os": f.os, "arch": std::env::consts::ARCH,
        "rustc": f.rustc.as_ref()?, "cargo": f.cargo.as_ref()?,
        "git": f.gits.iter().map(|(at, v)| json!([at, v])).collect::<Vec<_>>(),
        "not_root": not_root(f)?,
        "background": [f.hup_ignored?, f.int_ignored?, f.orphan?],
        "terminal": f.terminal?, "pipe": f.pipe?, "zone": f.zone.as_ref()?,
        "plain_git": f.plain_git?, "tools": f.tools, "env": f.env, "incremental": f.incremental,
        "cargo_configs": f.cargo_configs,
    });
    Some(sha16(v.to_string().as_bytes()))
}

pub fn sha16(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A checked environment: what was measured and what came of it.
pub struct Report {
    pub want: For,
    pub facts: Facts,
    pub rows: Vec<Row>,
}

impl Report {
    pub fn make(facts: Facts, want: For, commit: Option<&str>) -> Report {
        let rows = judge(&facts, want, commit);
        Report { want, facts, rows }
    }

    pub fn failed(&self) -> Vec<&'static str> {
        self.rows
            .iter()
            .filter(|r| r.fails())
            .map(|r| r.id)
            .collect()
    }

    /// `ENV-CHECK v2 …`: the time every report of this run is copied from.
    pub fn first_line(&self) -> String {
        let (at, utc) = match self.facts.clock {
            Some(c) => (stamp(c.epoch, c.offset), stamp(c.epoch, 0)),
            None => ("unknown".into(), "unknown".into()),
        };
        format!(
            "ENV-CHECK v2 for={} at={at} utc={utc} os={}",
            self.want.word(),
            self.facts.os
        )
    }

    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![self.first_line()];
        for r in &self.rows {
            out.push(format!(
                "ENV {} {} {} {} {}",
                r.id,
                r.state.word(),
                if r.required { "required" } else { "recorded" },
                r.what,
                r.value
            ));
        }
        // one line a file here, every place in the file written with --out
        let mut files: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
        for h in &self.facts.dates.near {
            let (file, line) = h.at.rsplit_once(':').unwrap_or((&h.at, ""));
            files.entry(file).or_insert((0, line)).0 += 1;
        }
        for (file, (n, first)) in files {
            out.push(format!("ENV-DATES {file} near={n} first_line={first}"));
        }
        out
    }

    pub fn json(&self) -> String {
        let rows: Vec<serde_json::Value> = self
            .rows
            .iter()
            .map(|r| {
                json!({"id": r.id, "what": r.what, "state": r.state.word(),
                    "required": r.required, "value": r.value})
            })
            .collect();
        let near: Vec<String> = self
            .facts
            .dates
            .near
            .iter()
            .map(|h| format!("{} {}", h.date, h.at))
            .collect();
        json!({"schema": "aib-env-check/v2", "for": self.want.word(), "first": self.first_line(),
            "env_key": key(&self.facts), "failed": self.failed(), "rows": rows, "dates": near})
        .to_string()
            + "\n"
    }

    pub fn last_line(&self) -> String {
        let recorded = self
            .rows
            .iter()
            .filter(|r| !r.required && !matches!(r.state, State::Ok | State::NotHere))
            .count();
        format!(
            "ENV-CHECK required_bad={} ({}) recorded_not_ok={recorded} env_key={} env_file_sha16={}",
            self.failed().len(),
            list(&self.failed()),
            key(&self.facts).unwrap_or_else(|| "none".into()),
            sha16(self.json().as_bytes())
        )
    }

    /// The second look at what is about to be printed or written: no value measured here holds a
    /// name of this machine or person. The error does not say which.
    pub fn no_private_name(&self) -> Result<(), String> {
        let words = private_words();
        match self.rows.iter().any(|r| private(&r.value, &words)) {
            true => Err("a private name is in it: nothing is printed or written".into()),
            false => Ok(()),
        }
    }

    /// Write the file, unless it holds a private name.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        self.no_private_name()?;
        std::fs::write(path, self.json()).map_err(|e| format!("not written: {}", e.kind()))
    }
}

/// What belongs to a process and must be the same before and after a run.
pub fn moved(before: &Facts, after: &Facts) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut same = |what, s: bool| {
        if !s {
            out.push(what);
        }
    };
    same(
        "head",
        before.head == after.head && before.tree == after.tree,
    );
    same(
        "work-tree",
        before.state == after.state && before.hidden == after.hidden,
    );
    same("open-files", before.files == after.files);
    same("priority", before.nice == after.nice);
    same("variables", before.env == after.env);
    same("lease", before.lease == after.lease);
    same(
        "toolchain",
        before.rustc == after.rustc && before.cargo == after.cargo && before.gits == after.gits,
    );
    out
}

/// Required items that fit before a run and do not after it: the connection that started it is
/// gone, another cargo came by. Not the disk: the build is on it now.
pub fn turned_unfit(before: &[Row], after: &[Row]) -> Vec<&'static str> {
    after
        .iter()
        .filter(|a| a.fails() && a.id != "E13")
        .filter(|a| before.iter().any(|b| b.id == a.id && !b.fails()))
        .map(|a| a.id)
        .collect()
}

/// The commit and every change on top of it, as one word: the same word is the same tree. git is
/// told not to write its index, which a build script of ours watches.
pub fn tree_state(root: &Path) -> Option<String> {
    let g = |args: &[&str]| {
        let mut all = vec!["--no-optional-locks"];
        all.extend(args);
        git(root, &all, false).ok()
    };
    let head = g(&["rev-parse", "HEAD"])?;
    let names = g(&["status", "--porcelain", "--untracked-files=all"])?;
    let lines = g(&["diff", "HEAD", "--no-ext-diff", "--no-textconv"])?;
    Some(sha16(format!("{head}\n{names}\n{lines}").as_bytes()))
}

fn stamp(epoch: i64, offset: i64) -> String {
    let t = epoch + offset;
    let (y, m, d) = date_scan::civil(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    let (sign, o) = if offset < 0 {
        ('-', -offset)
    } else {
        ('+', offset)
    };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        o / 3600,
        o / 60 % 60
    )
}

/// A path anywhere in the text, or a name standing by itself in it.
fn private(text: &str, words: &[String]) -> bool {
    let alone = |w: &str| {
        text.split(|c: char| !(c.is_alphanumeric() || "._-".contains(c)))
            .any(|t| t.eq_ignore_ascii_case(w))
    };
    words.iter().any(|w| {
        if w.contains(['/', '\\', ' ']) {
            text.contains(w.as_str())
        } else {
            alone(w)
        }
    })
}

/// This machine's and this person's names, those long enough to mean something. Words this
/// check prints itself are not private.
fn private_words() -> Vec<String> {
    let mut v: Vec<String> = [
        "HOME",
        "USERPROFILE",
        "USER",
        "LOGNAME",
        "USERNAME",
        "HOSTNAME",
        "COMPUTERNAME",
    ]
    .iter()
    .filter_map(|n| std::env::var(n).ok())
    .collect();
    v.extend(said("uname", &["-n"], None));
    v.retain(|w| w.chars().count() >= 4);
    // a person called `node` gives nothing away: the word is printed for the tool everywhere
    let ours = |w: &str| {
        ["root", "linux", "macos", "windows", "localhost", "/root"].contains(&w)
            || ["home", "system", "other", "none", "unknown"].contains(&w)
            || TOOLS.iter().any(|(t, _)| *t == w)
            || ALONE_FROM.contains(&w)
    };
    v.retain(|w| !ours(w));
    v
}

// ── measuring ─────────────────────────────────────────────────────────────────────────

/// What a program prints on stdout, trimmed; `None` when it is not there or ends badly.
fn said(program: &str, args: &[&str], dir: Option<&Path>) -> Option<String> {
    let mut c = Command::new(program);
    c.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    if let Some(d) = dir {
        c.current_dir(d);
    }
    let o = c.output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// Tools that are recorded, and how each says its version (`None` = only looked for, never
/// started: `ssh-keygen` with no argument asks questions).
const TOOLS: [(&str, Option<&str>); 6] = [
    ("chrome", None),
    ("node", Some("--version")),
    ("php", Some("--version")),
    ("python3", Some("--version")),
    ("ssh", None),
    ("ssh-keygen", None),
];

/// The first `a.b[.c]` in `text`.
pub fn version_in(text: &str) -> Option<[u64; 3]> {
    for word in text.split(|c: char| c.is_whitespace() || c == '(' || c == 'v') {
        let mut parts = word.split('.').map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u64>()
                .ok()
        });
        if let (Some(Some(a)), Some(Some(b))) = (parts.next(), parts.next()) {
            return Some([a, b, parts.next().flatten().unwrap_or(0)]);
        }
    }
    None
}

fn dotted(v: [u64; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// Does this file start with `#!`: a script, not a program.
fn is_script(p: &Path) -> Option<bool> {
    use std::io::Read;
    let mut two = [0; 2];
    let n = std::fs::File::open(p).ok()?.read(&mut two).ok()?;
    Some(n == 2 && two == *b"#!")
}

/// Where a program is on `PATH`.
fn on_path(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

fn class(p: &Path) -> &'static str {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if home.is_some_and(|h| !h.is_empty() && p.starts_with(h)) {
        return "home";
    }
    let system = [
        "/usr",
        "/bin",
        "/opt",
        "/Library",
        r"C:\Program Files",
        r"C:\Windows",
    ];
    if system.iter().any(|s| p.starts_with(s)) {
        "system"
    } else {
        "other"
    }
}

/// `git` in `root`; its own words are turned into a fixed one.
fn git(root: &Path, args: &[&str], bare: bool) -> Result<String, &'static str> {
    let mut c = Command::new("git");
    c.arg("-C").arg(root).args(args).stdin(Stdio::null());
    if bare {
        // as docs_only_ci runs it: without the person's or the system's settings
        c.env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1");
    }
    let o = c.output().map_err(|_| "no-git")?;
    if o.status.success() {
        return Ok(String::from_utf8_lossy(&o.stdout).into_owned());
    }
    let e = String::from_utf8_lossy(&o.stderr);
    Err(if e.contains("dubious ownership") {
        "dubious-ownership"
    } else if e.contains("not a git repository") {
        "not-a-repo"
    } else {
        "other"
    })
}

/// The nice value in `/proc/<pid>/stat`: the 19th field, counted from the last `)` (a program's
/// name may hold spaces and brackets).
#[cfg(any(target_os = "linux", test))]
pub fn nice_in_stat(stat: &str) -> Option<i64> {
    stat[stat.rfind(')')? + 1..]
        .split_whitespace()
        .nth(16)?
        .parse()
        .ok()
}

/// HUP and INT ignored, from `/proc/self/status`.
#[cfg(any(target_os = "linux", test))]
pub fn ignored_in_status(status: &str) -> Option<(bool, bool)> {
    let hex = status.lines().find_map(|l| l.strip_prefix("SigIgn:"))?;
    let mask = u64::from_str_radix(hex.trim(), 16).ok()?;
    Some((mask & 1 != 0, mask & 2 != 0))
}

/// Does a signal sent to a shell of ours do nothing: it is ignored by what started us.
#[cfg(all(unix, not(target_os = "linux")))]
fn shell_ignores(signal: &str) -> Option<bool> {
    let c = Command::new("sh")
        .args(["-c", &format!("kill -{signal} $$; exit 7")])
        .status()
        .ok()?;
    Some(c.code() == Some(7))
}

#[cfg(target_os = "linux")]
fn background() -> (Option<bool>, Option<bool>, Option<bool>) {
    let got = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| ignored_in_status(&s));
    let orphan = std::os::unix::process::parent_id() == 1;
    (got.map(|g| g.0), got.map(|g| g.1), Some(orphan))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn background() -> (Option<bool>, Option<bool>, Option<bool>) {
    let orphan = std::os::unix::process::parent_id() == 1;
    (shell_ignores("HUP"), shell_ignores("INT"), Some(orphan))
}

/// not_yet_windows_verified: no way to measure it was settled, so it stays not measured.
#[cfg(not(unix))]
fn background() -> (Option<bool>, Option<bool>, Option<bool>) {
    (None, None, None)
}

#[cfg(target_os = "linux")]
fn nice() -> Option<i64> {
    nice_in_stat(&std::fs::read_to_string("/proc/self/stat").ok()?)
}

#[cfg(target_os = "macos")]
fn nice() -> Option<i64> {
    aib_knife::prio::nice_of(std::process::id())
        .ok()
        .map(i64::from)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn nice() -> Option<i64> {
    None
}

/// A terminal this process can reach. Standard input alone does not say: `ssh -tt … </dev/null`
/// still has one, and a shell started by a test would wait on it.
fn terminal() -> Option<bool> {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        return Some(true);
    }
    #[cfg(unix)]
    {
        Some(std::fs::File::open("/dev/tty").is_ok())
    }
    #[cfg(not(unix))]
    {
        Some(std::io::stdout().is_terminal() || std::io::stderr().is_terminal())
    }
}

pub fn limits_in(text: &str) -> Option<(u64, u64)> {
    let one = |s: &str| {
        if s == "unlimited" {
            Some(u64::MAX)
        } else {
            s.parse().ok()
        }
    };
    let mut l = text.lines().map(str::trim);
    Some((one(l.next()?)?, one(l.next()?)?))
}

/// uid 0 (or elevated), and whether a file nobody may read could be read.
#[cfg(unix)]
fn root_user() -> (Option<bool>, Option<bool>) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let p = std::env::temp_dir().join(format!("aib-env-check-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p);
    let Ok(file) = made else {
        return (None, None);
    };
    let uid = file.metadata().ok().map(|m| m.uid() == 0);
    let locked = file
        .set_permissions(std::fs::Permissions::from_mode(0o000))
        .is_ok();
    drop(file);
    let read = locked.then(|| std::fs::File::open(&p).is_ok());
    let _ = std::fs::remove_file(&p);
    (uid, read)
}

#[cfg(not(unix))]
fn root_user() -> (Option<bool>, Option<bool>) {
    (aib_knife::elevated().ok(), None)
}

/// Names of [`ALONE_FROM`] among `pid ppid name` rows that are not this process or one it was
/// started by (`cargo run` is its parent).
#[cfg(any(unix, test))]
pub fn others_in(ps: &str, me: u32) -> Vec<&'static str> {
    let mut of: BTreeMap<u32, (u32, &str)> = BTreeMap::new();
    for l in ps.lines() {
        let mut w = l.trim_start().splitn(2, char::is_whitespace);
        let (Some(pid), Some(rest)) = (w.next().and_then(|p| p.parse().ok()), w.next()) else {
            continue;
        };
        let mut w = rest.trim_start().splitn(2, char::is_whitespace);
        let (Some(up), Some(name)) = (w.next().and_then(|p| p.parse().ok()), w.next()) else {
            continue;
        };
        of.insert(pid, (up, name.trim()));
    }
    let mut own = BTreeSet::from([me]);
    let mut at = me;
    while let Some((up, _)) = of.get(&at) {
        if !own.insert(*up) {
            break;
        }
        at = *up;
    }
    let mut out: Vec<&'static str> = of
        .iter()
        .filter(|(pid, _)| !own.contains(pid))
        .filter_map(|(_, (_, name))| known_program(name))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// `/a/b/Google Chrome` or `cargo.exe` as the fixed name on the list, if it is one.
fn known_program(name: &str) -> Option<&'static str> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    ALONE_FROM
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(base))
}

#[cfg(unix)]
fn others() -> Option<Vec<&'static str>> {
    let ps = said("ps", &["-A", "-o", "pid=,ppid=,comm="], None)?;
    Some(others_in(&ps, std::process::id()))
}

/// not_yet_windows_verified. `tasklist` has no parent column: a `cargo run` that started this
/// counts as another one, so the program is started by itself.
#[cfg(not(unix))]
fn others() -> Option<Vec<&'static str>> {
    let me = std::process::id().to_string();
    let t = said("tasklist", &["/fo", "csv", "/nh"], None)?;
    let mut out: Vec<&'static str> = t
        .lines()
        .filter_map(|l| {
            let mut c = l.split("\",\"").map(|c| c.trim_matches('"'));
            let (name, pid) = (c.next()?, c.next()?);
            (pid != me).then(|| known_program(name)).flatten()
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// The run lease (R37), read the way `aib-lease` reads it.
pub fn lease_of(paths: &aib_lease::Paths, ours: Option<&str>, now: f64) -> Lease {
    match aib_lease::read_lease(paths) {
        Err(_) => Lease::Unreadable,
        Ok(None) => Lease::None,
        Ok(Some(r)) => {
            let run = r.get("run_id").and_then(serde_json::Value::as_str);
            if ours.is_none() || run != ours {
                return Lease::Other;
            }
            match r.get("expiry_epoch").and_then(serde_json::Value::as_f64) {
                Some(end) if now < end => Lease::Ours,
                _ => Lease::RanOut,
            }
        }
    }
}

/// Local time from one `date '+%s %z'`: `1767000000 +0800`.
#[cfg(any(unix, test))]
pub fn clock_in(text: &str) -> Option<Clock> {
    let (epoch, z) = text.trim().split_once(' ')?;
    let (sign, d) = match z.split_at_checked(1)? {
        ("+", d) => (1, d),
        ("-", d) => (-1, d),
        _ => return None,
    };
    if d.len() != 4 || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (i64, i64) = (d[..2].parse().ok()?, d[2..].parse().ok()?);
    Some(Clock {
        epoch: epoch.parse().ok()?,
        offset: sign * (h * 3600 + m * 60),
    })
}

/// A zone name with only what zone names are made of.
#[cfg(any(unix, test))]
fn zone_name(z: &str) -> Option<String> {
    let ok = !z.is_empty()
        && z.len() <= 40
        && !z.contains("..")
        && !z.starts_with('/')
        && z.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c));
    ok.then(|| z.to_owned())
}

#[cfg(unix)]
fn time() -> (Option<Clock>, Option<String>) {
    const ZONES: [&str; 2] = ["/usr/share/zoneinfo", "/var/db/timezone/zoneinfo"];
    let zone = match std::env::var("TZ") {
        // a name no zone file answers to is silently UTC: the time it gives is not to be believed
        Ok(tz) if !tz.is_empty() => {
            let name = zone_name(tz.trim_start_matches(':'));
            match name.filter(|n| ZONES.iter().any(|d| Path::new(d).join(n).is_file())) {
                Some(n) => Some(n),
                None => return (None, None),
            }
        }
        _ => std::fs::read_link("/etc/localtime").ok().and_then(|p| {
            let p = p.to_string_lossy().into_owned();
            zone_name(p.split_once("zoneinfo/")?.1)
        }),
    };
    (
        said("date", &["+%s %z"], None).and_then(|t| clock_in(&t)),
        zone,
    )
}

/// not_yet_windows_verified.
#[cfg(not(unix))]
fn time() -> (Option<Clock>, Option<String>) {
    let zone = said("tzutil", &["/g"], None)
        .filter(|z| {
            z.len() <= 60
                && z.chars()
                    .all(|c| c.is_ascii_alphanumeric() || " .+-()".contains(c))
        })
        .map(|z| z.replace(' ', "_"));
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let clock = aib_knife::localclock::at(now).and_then(|l| {
        let day = date_scan::days(l.year.into(), l.month.into(), l.day.into());
        let local = day * 86_400
            + i64::from(l.hour) * 3600
            + i64::from(l.minute) * 60
            + i64::from(l.second);
        let epoch = i64::try_from(now).ok()?;
        Some(Clock {
            epoch,
            offset: local - epoch,
        })
    });
    (clock, zone)
}

/// The size of everything under `dir`; links are not followed, what is not there is 0.
pub fn size_of(dir: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(dir) else {
        return 0;
    };
    if !m.is_dir() {
        return if m.is_file() { m.len() } else { 0 };
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries.flatten().map(|e| size_of(&e.path())).sum()
}

/// Where cargo builds for `root`: cargo's own answer (a variable or a settings file may move it),
/// or the usual place when it has none.
pub fn target_dir(root: &Path) -> PathBuf {
    let args = ["metadata", "--format-version", "1", "--no-deps"];
    said("cargo", &args, Some(root))
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| Some(PathBuf::from(v["target_directory"].as_str()?)))
        .unwrap_or_else(|| root.join("target"))
}

/// The least free space among the disks the work writes to: the build folder's and the
/// temporary folder's.
pub fn free(target: &Path) -> Option<u64> {
    let there = |p: &Path| {
        p.ancestors()
            .find(|a| a.exists())
            .map_or_else(|| p.to_path_buf(), Path::to_path_buf)
    };
    let a = aib_slice::gc::free_bytes(&there(target))?;
    let b = aib_slice::gc::free_bytes(&there(&std::env::temp_dir()))?;
    Some(a.min(b))
}

/// `(budget, used)` for a budget in GB: what the build, the temporary folder and `more` hold.
pub fn budget(gb: Option<u64>, target: &Path, more: Option<&Path>) -> Option<(u64, u64)> {
    let used = || size_of(target) + size_of(&std::env::temp_dir()) + more.map_or(0, size_of);
    gb.map(|g| (g.saturating_mul(room::GIB), used()))
}

/// Start this program again and have it send one line back: a stand-in AI in a test is spoken to
/// the same way, and on some machines its input never arrives.
fn pipe_works() -> Option<bool> {
    use std::io::{Read, Write};
    let me = std::env::current_exe().ok()?;
    let mut c = Command::new(me)
        .args(["env-check", "--echo"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let word = format!("line-{}", std::process::id());
    let sent = c
        .stdin
        .take()
        .is_some_and(|mut i| writeln!(i, "{word}").is_ok());
    let start = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                // ADR 0005 names aibd's own waits; this is a developer check waiting on a child
                // it started, 5 seconds at most
                #[allow(clippy::disallowed_methods)]
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return Some(false);
            }
        }
    }
    let mut got = String::new();
    c.stdout.take()?.read_to_string(&mut got).ok()?;
    Some(sent && got.trim() == word)
}

fn session() -> (Option<String>, Option<bool>) {
    match std::env::consts::OS {
        "macos" => {
            let s = said("launchctl", &["managername"], None)
                .filter(|s| s.len() <= 30 && s.chars().all(|c| c.is_ascii_alphanumeric()));
            let aqua = s.as_ref().map(|s| s == "Aqua");
            (s, aqua)
        }
        "linux" => {
            let set = |n| std::env::var_os(n).is_some_and(|v| !v.is_empty());
            (None, Some(set("DISPLAY") || set("WAYLAND_DISPLAY")))
        }
        _ => (None, None),
    }
}

fn chrome_there() -> bool {
    [
        "google-chrome",
        "chromium",
        "chrome",
        "chrome-headless-shell",
    ]
    .iter()
    .any(|n| on_path(n).is_some())
        || Path::new("/Applications/Google Chrome.app").is_dir()
}

/// The `channel` of a `rust-toolchain.toml`.
pub fn channel_in(toml: &str) -> Option<String> {
    let v = toml.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "channel").then(|| v.trim().trim_matches('"').to_owned())
    })?;
    version_in(&v).map(dotted)
}

/// Measure this machine and this process. `leases`: where this machine's run lease is.
pub fn measure(
    root: &Path,
    target: &Path,
    leases: &aib_lease::Paths,
    lease: Option<&str>,
    budget: Option<(u64, u64)>,
) -> Facts {
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let g = |args: &[&str]| git(root, args, false).ok();
    let top_is_root = g(&["rev-parse", "--show-toplevel"])
        .and_then(|t| Some(real(Path::new(t.trim_end()))? == real(root)?));
    let hex40 = |s: String| {
        let s = s.trim().to_owned();
        is_sha40(&s).then_some(s)
    };
    let mut env = BTreeSet::new();
    // vars_os: vars() stops the program at a name that is not UTF-8
    for (n, _) in std::env::vars_os() {
        let n = n.to_string_lossy();
        if listed(&n) {
            let plain = n.len() <= 60 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            // the listed prefix still says which check it is for
            env.insert(if plain {
                n.into_owned()
            } else {
                format!(
                    "{}OTHER_NAME",
                    n.split('_').next().unwrap_or("").to_owned() + "_"
                )
            });
        }
    }
    let version = |p: &str, a: &str| said(p, &[a], Some(root)).as_deref().and_then(version_in);
    let mut gits = Vec::new();
    let mut paths: Vec<PathBuf> = on_path("git").into_iter().collect();
    let usual = PathBuf::from("/usr/bin/git");
    if cfg!(unix) && usual.is_file() && !paths.contains(&usual) {
        paths.push(usual);
    }
    for p in paths {
        gits.push((class(&p), version(&p.to_string_lossy(), "--version")));
    }
    let mut tools = BTreeMap::new();
    for (t, ask) in TOOLS {
        let there = if t == "chrome" {
            chrome_there()
        } else {
            on_path(t).is_some()
        };
        if there {
            let v = ask.and_then(|a| version(t, a)).map(dotted);
            tools.insert(t, v.unwrap_or_else(|| "there".into()));
        }
    }
    let (hup_ignored, int_ignored, orphan) = background();
    let (root_user, reads_locked) = root_user();
    let (clock, zone) = time();
    let (session, desktop) = session();
    let configs = |d: &Path| {
        ["config.toml", "config"]
            .iter()
            .any(|n| d.join(n).is_file())
    };
    let above = real(root).map_or(0, |r| {
        // the person's own settings are read too, wherever the tree is
        let own = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo")));
        let dirs: BTreeSet<PathBuf> = r.ancestors().map(|a| a.join(".cargo")).chain(own).collect();
        dirs.iter().filter(|d| configs(d)).count()
    });
    let today = clock.map(|c| (c.epoch + c.offset).div_euclid(86_400));
    Facts {
        os: std::env::consts::OS,
        top_is_root,
        head: g(&["rev-parse", "HEAD"]).and_then(hex40),
        tree: g(&["rev-parse", "HEAD^{tree}"]).and_then(hex40),
        changed: g(&[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ])
        .map(|t| t.lines().count()),
        hidden: g(&["ls-files", "-v"]).map(|t| {
            t.lines()
                .filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase() || c == 'S'))
                .count()
        }),
        state: tree_state(root),
        terminal: terminal(),
        hup_ignored,
        int_ignored,
        orphan,
        files: if cfg!(unix) {
            said("sh", &["-c", "ulimit -Sn; ulimit -Hn"], None).and_then(|t| limits_in(&t))
        } else {
            None
        },
        nice: nice(),
        env,
        incremental: match std::env::var("CARGO_INCREMENTAL").as_deref() {
            Ok("0") => "0",
            Ok("1") => "1",
            Err(std::env::VarError::NotPresent) => "not-set",
            _ => "other",
        },
        others: others(),
        lease: lease_of(
            leases,
            lease,
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(f64::MAX, |d| d.as_secs_f64()),
        ),
        root_user,
        reads_locked,
        git_reads: [
            git(root, &["rev-parse", "--git-dir"], false).map(|_| ()),
            git(root, &["rev-parse", "--git-dir"], true).map(|_| ()),
        ],
        plain_git: on_path("git").and_then(|p| is_script(&p)).map(|s| !s),
        gits,
        tools,
        clock,
        zone,
        free: free(target),
        budget,
        pipe: pipe_works(),
        rustc: version("rustc", "--version").map(dotted),
        rustc_wanted: std::fs::read_to_string(root.join("rust-toolchain.toml"))
            .ok()
            .and_then(|t| channel_in(&t)),
        cargo: version("cargo", "--version").map(dotted),
        session,
        desktop,
        load: load(),
        cargo_configs: above,
        dates: today.map_or_else(date_scan::Found::default, |t| date_scan::scan(root, t)),
    }
}

fn load() -> Option<String> {
    let t = match std::env::consts::OS {
        "linux" => std::fs::read_to_string("/proc/loadavg").ok()?,
        "macos" => said("sysctl", &["-n", "vm.loadavg"], None)?,
        _ => return None,
    };
    let v: Vec<&str> = t
        .split_whitespace()
        .filter(|w| w.contains('.') && w.parse::<f64>().is_ok())
        .take(3)
        .collect();
    (v.len() == 3).then(|| v.join(","))
}

pub fn is_sha40(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

struct Args {
    want: For,
    commit: Option<String>,
    root: PathBuf,
    lease: Option<String>,
    budget: Option<u64>,
    out: Option<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let (mut want, mut commit, mut lease, mut budget, mut out) = (None, None, None, None, None);
    let mut root = PathBuf::from(".");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = it.next().ok_or(format!("{a} needs a value"))?;
        match a.as_str() {
            "--for" => {
                want = Some(match v.as_str() {
                    "suite" => For::Suite,
                    "knife" => For::Knife,
                    "build" => For::Build,
                    _ => return Err("--for is suite, knife or build".into()),
                });
            }
            "--commit" if is_sha40(v) => commit = Some(v.clone()),
            "--commit" => return Err("--commit is a full commit id, 40 characters".into()),
            "--root" => root = PathBuf::from(v),
            "--lease" => lease = Some(v.clone()),
            "--budget-gb" => {
                budget = Some(
                    v.parse()
                        .map_err(|_| "--budget-gb is a number".to_owned())?,
                );
            }
            "--out" => out = Some(PathBuf::from(v)),
            _ => return Err(format!("unknown option {a}")),
        }
    }
    let want = want.ok_or("--for is missing")?;
    if commit.is_none() && want != For::Build {
        return Err("--commit is missing: which commit should be here".into());
    }
    Ok(Args {
        want,
        commit,
        root,
        lease,
        budget,
        out,
    })
}

pub fn run(args: &[String]) -> u8 {
    if let [a] = args {
        if a == "--echo" {
            return echo();
        }
    }
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("env-check: {e}\nusage: {USAGE}");
            return 2;
        }
    };
    let target = target_dir(&a.root);
    let facts = measure(
        &a.root,
        &target,
        &aib_lease::Paths::from_env(),
        a.lease.as_deref(),
        budget(a.budget, &target, None),
    );
    let r = Report::make(facts, a.want, a.commit.as_deref());
    if let Err(e) = r.no_private_name() {
        eprintln!("env-check: {e}");
        return 1;
    }
    for l in r.lines() {
        println!("{l}");
    }
    println!("{}", r.last_line());
    if let Some(out) = &a.out {
        if let Err(e) = r.write(out) {
            eprintln!("env-check: --out: {e}");
            return 1;
        }
    }
    u8::from(!r.failed().is_empty())
}

/// The other end of [`pipe_works`].
fn echo() -> u8 {
    let mut l = String::new();
    if std::io::stdin().read_line(&mut l).is_err() {
        return 1;
    }
    print!("{l}");
    0
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    /// A machine and a process with nothing wrong.
    pub fn fit() -> Facts {
        Facts {
            os: "linux",
            top_is_root: Some(true),
            head: Some(HEAD.into()),
            tree: Some(HEAD.into()),
            changed: Some(0),
            hidden: Some(0),
            state: Some("s".into()),
            terminal: Some(false),
            hup_ignored: Some(false),
            int_ignored: Some(false),
            orphan: Some(false),
            files: Some((4096, u64::MAX)),
            nice: Some(0),
            env: BTreeSet::new(),
            incremental: "not-set",
            others: Some(vec![]),
            lease: Lease::Ours,
            root_user: Some(false),
            reads_locked: Some(false),
            git_reads: [Ok(()), Ok(())],
            gits: vec![("system", Some([2, 40, 0]))],
            plain_git: Some(true),
            tools: TOOLS
                .iter()
                .map(|(t, _)| (*t, "1.0.0".to_owned()))
                .collect(),
            clock: Some(Clock {
                epoch: 1_900_000_000,
                offset: 28_800,
            }),
            zone: Some("Asia/Taipei".into()),
            free: Some(room::SUITE_START),
            budget: None,
            pipe: Some(true),
            rustc: Some("1.99.1".into()),
            rustc_wanted: Some("1.99.1".into()),
            cargo: Some("1.99.1".into()),
            session: None,
            desktop: Some(false),
            load: Some("0.1,0.1,0.1".into()),
            cargo_configs: 0,
            dates: date_scan::Found::default(),
        }
    }

    fn fails(f: &Facts, want: For) -> Vec<&'static str> {
        Report::make(f.clone(), want, Some(HEAD)).failed()
    }

    fn with(change: impl FnOnce(&mut Facts)) -> Facts {
        let mut f = fit();
        change(&mut f);
        f
    }

    #[test]
    fn a_fit_machine_passes_for_everything() {
        for w in [For::Suite, For::Knife, For::Build] {
            assert_eq!(fails(&fit(), w), Vec::<&str>::new(), "fit {}", w.word());
        }
    }

    #[test]
    fn the_repository_is_the_commit_asked_for_and_clean() {
        let other = with(|f| f.head = Some(HEAD.replace('0', "9")));
        assert_eq!(fails(&other, For::Suite), ["E1"], "other_commit");
        assert_eq!(fails(&other, For::Knife), ["E1"], "other_commit_knife");
        // an unpacked tree inside another repository: git answers for that one
        let inside = with(|f| f.top_is_root = Some(false));
        assert_eq!(fails(&inside, For::Suite), ["E1"], "outer_repository");
        for (n, f) in [
            ("changed", with(|f| f.changed = Some(1))),
            ("hidden", with(|f| f.hidden = Some(1))),
            ("not_read", with(|f| f.changed = None)),
        ] {
            assert_eq!(fails(&f, For::Suite), ["E1"], "{n}");
            assert_eq!(fails(&f, For::Knife), Vec::<&str>::new(), "knife_{n}");
        }
        // no commit to compare with is not "the same"
        assert_eq!(
            Report::make(fit(), For::Suite, None).failed(),
            ["E1"],
            "nothing_asked"
        );
    }

    #[test]
    fn a_terminal_or_a_run_in_the_background_does_not_start() {
        assert_eq!(
            fails(&with(|f| f.terminal = Some(true)), For::Suite),
            ["E2"],
            "terminal"
        );
        for (n, f) in [
            ("hup", with(|f| f.hup_ignored = Some(true))),
            ("int", with(|f| f.int_ignored = Some(true))),
            ("orphan", with(|f| f.orphan = Some(true))),
            ("not_measured", with(|f| f.hup_ignored = None)),
        ] {
            assert_eq!(fails(&f, For::Suite), ["E3"], "suite_{n}");
            assert_eq!(fails(&f, For::Knife), ["E3"], "knife_{n}");
        }
    }

    #[test]
    fn open_files_and_priority_stand_on_their_line() {
        let files = |n| with(|f| f.files = Some((n, u64::MAX)));
        assert_eq!(fails(&files(4095), For::Suite), ["E4"], "4095");
        assert_eq!(fails(&files(256), For::Suite), ["E4"], "256");
        assert_eq!(fails(&files(4096), For::Suite), Vec::<&str>::new(), "4096");
        assert_eq!(
            fails(&with(|f| f.files = None), For::Suite),
            ["E4"],
            "files_not_measured"
        );
        for n in [Some(10), Some(-5), None] {
            assert_eq!(
                fails(&with(|f| f.nice = n), For::Suite),
                ["E5"],
                "nice_{n:?}"
            );
        }
    }

    #[test]
    fn a_git_variable_stops_every_use_and_only_its_name_is_said() {
        let f = with(|f| {
            f.env.insert("GIT_CONFIG_COUNT".into());
        });
        for w in [For::Suite, For::Knife, For::Build] {
            assert_eq!(fails(&f, w), ["E6"], "git_variable {}", w.word());
        }
        let said = Report::make(f, For::Suite, Some(HEAD)).lines().join("\n");
        assert!(said.contains("E6 bad required git-variables GIT_CONFIG_COUNT\n"));
        // CARGO_* are named, they do not stop it
        let c = with(|f| {
            f.env.insert("CARGO_HOME".into());
        });
        assert_eq!(
            fails(&c, For::Suite),
            Vec::<&str>::new(),
            "cargo_home_is_listed"
        );
    }

    #[test]
    fn a_variable_that_changes_results_stops_a_suite_and_a_knife_round() {
        for n in [
            "RUSTFLAGS",
            "AIB_PAGE_TESTS_NO_NODE",
            "RUST_TEST_SHUFFLE",
            "CARGO_PROFILE_DEV_DEBUG_ASSERTIONS",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
            "CARGO_BUILD_TARGET",
        ] {
            let f = with(|f| {
                f.env.insert(n.into());
            });
            assert_eq!(fails(&f, For::Suite), ["E16"], "suite_{n}");
            assert_eq!(fails(&f, For::Knife), ["E16"], "knife_{n}");
            assert_eq!(fails(&f, For::Build), Vec::<&str>::new(), "build_{n}");
        }
        let other = with(|f| {
            for n in ["AIB_SOMETHING", "CARGO_TARGET_DIR", "CARGO_BUILD_JOBS"] {
                f.env.insert(n.into());
            }
        });
        assert_eq!(fails(&other, For::Suite), Vec::<&str>::new(), "listed_only");
    }

    #[test]
    fn the_machine_is_ours_alone_and_we_hold_its_lease() {
        assert_eq!(
            fails(&with(|f| f.others = Some(vec!["cargo"])), For::Suite),
            ["E8"],
            "another_cargo"
        );
        for l in [Lease::Other, Lease::RanOut, Lease::None, Lease::Unreadable] {
            let f = with(|f| f.lease = l);
            assert_eq!(fails(&f, For::Suite), ["E8"], "suite_{l:?}");
            assert_eq!(fails(&f, For::Knife), ["E8"], "knife_{l:?}");
        }
    }

    #[test]
    fn only_a_lease_nobody_wrote_down_may_be_passed_over() {
        assert_eq!(nobody_else(&fit()), Ok(()), "ours");
        let none = with(|f| f.lease = Lease::None);
        assert_eq!(nobody_else(&none), Ok(()), "none_recorded");
        for l in [Lease::Other, Lease::RanOut, Lease::Unreadable] {
            assert!(nobody_else(&with(|f| f.lease = l)).is_err(), "{l:?}");
        }
        for o in [Some(vec!["cargo"]), None] {
            let f = with(|f| {
                f.others = o;
                f.lease = Lease::None;
            });
            assert!(nobody_else(&f).is_err(), "others {:?}", f.others);
        }
    }

    #[test]
    fn root_does_not_pass_by_its_number_or_by_what_it_can_read() {
        let by_id = with(|f| f.root_user = Some(true));
        assert_eq!(fails(&by_id, For::Suite), ["E9"], "uid_0");
        // a container user with CAP_DAC_OVERRIDE is not uid 0 and reads everything
        let by_reading = with(|f| f.reads_locked = Some(true));
        assert_eq!(fails(&by_reading, For::Suite), ["E9"], "reads_locked");
        assert_eq!(have(&by_reading)["not-root"], Some(false), "need_not_root");
        assert_eq!(have(&fit())["not-root"], Some(true), "need_there");
        assert_eq!(
            have(&with(|f| f.root_user = None))["not-root"],
            None,
            "need_not_measured"
        );
    }

    #[test]
    fn both_gits_and_the_pinned_rust_are_needed() {
        let old = with(|f| f.gits.push(("system", Some([2, 39, 5]))));
        assert_eq!(fails(&old, For::Suite), ["E11"], "one_old_git");
        assert_eq!(
            fails(&with(|f| f.gits.clear()), For::Suite),
            ["E11"],
            "no_git"
        );
        // a script in front of git answers for it and leaves some of it out
        let wrapped = with(|f| f.plain_git = Some(false));
        assert_eq!(fails(&wrapped, For::Suite), ["E11"], "wrapped_git");
        assert_eq!(have(&wrapped)["plain-git"], Some(false), "need_plain_git");
        let d = tempfile::tempdir().expect("tempdir");
        let file = |n: &str, b: &[u8]| {
            let p = d.path().join(n);
            std::fs::write(&p, b).expect("write");
            is_script(&p)
        };
        assert_eq!(file("s", b"#!/bin/sh\n"), Some(true), "a_script");
        assert_eq!(file("b", b"\x7fELF"), Some(false), "a_program");
        assert_eq!(file("e", b""), Some(false), "empty");
        assert_eq!(
            fails(&with(|f| f.rustc = Some("1.99.0".into())), For::Suite),
            ["E15"],
            "other_rust"
        );
        assert_eq!(
            fails(&with(|f| f.rustc_wanted = None), For::Knife),
            ["E15"],
            "pin_not_read"
        );
    }

    #[test]
    fn a_suite_starts_with_60_gb() {
        let short = with(|f| f.free = Some(room::SUITE_START - 1));
        assert_eq!(fails(&short, For::Suite), ["E13"], "one_byte_short");
        assert_eq!(fails(&short, For::Knife), Vec::<&str>::new(), "knife_32");
        assert_eq!(
            fails(&with(|f| f.free = None), For::Build),
            ["E13"],
            "free_not_measured"
        );
        // DB2: the system says enough, the budget does not
        let spent = with(|f| f.budget = Some((60 * room::GIB, room::GIB)));
        assert_eq!(fails(&spent, For::Suite), ["E13"], "budget_spent");
    }

    #[test]
    fn the_time_is_the_systems_and_midnight_is_warned_30_minutes_before() {
        // 2030-03-17T17:46:40Z is 01:46:40 the next day in Taipei
        let l = Report::make(fit(), For::Suite, Some(HEAD)).first_line();
        assert!(
            l.contains("at=2030-03-18T01:46:40+08:00 utc=2030-03-17T17:46:40+00:00"),
            "{l}"
        );
        let state = |minutes: i64| {
            let f = with(|f| {
                let day = 21_990 * 86_400;
                f.clock = Some(Clock {
                    epoch: day + 86_400 - 28_800 - minutes * 60,
                    offset: 28_800,
                });
            });
            judge(&f, For::Suite, Some(HEAD))
                .into_iter()
                .find(|r| r.id == "E12")
                .map(|r| (r.state, r.required))
        };
        assert_eq!(state(29), Some((State::Bad, false)), "29_minutes");
        assert_eq!(state(31), Some((State::Ok, false)), "31_minutes");
        let west = stamp(0, -12_600);
        assert_eq!(west, "1969-12-31T20:30:00-03:30", "west_of_utc");
    }

    #[test]
    fn what_the_system_prints_is_read_as_it_is() {
        assert_eq!(
            clock_in("1900000000 -0330\n"),
            Some(Clock {
                epoch: 1_900_000_000,
                offset: -12_600
            })
        );
        assert_eq!(clock_in("1900000000 CST"), None, "a_name_is_no_offset");
        assert_eq!(limits_in("256\nunlimited\n"), Some((256, u64::MAX)));
        assert_eq!(limits_in("256\n"), None, "one_line");
        // a program may be called `p q) x`
        let stat = "12 (p q) x) S 1 12 12 0 -1 4194304 1 0 0 0 0 0 0 0 30 10 1 0 5 6 7";
        assert_eq!(nice_in_stat(stat), Some(10), "after_the_last_bracket");
        assert_eq!(
            ignored_in_status("Name:\tx\nSigIgn:\t0000000000001001\n"),
            Some((true, false)),
            "nohup"
        );
        assert_eq!(
            ignored_in_status("SigIgn:\t0000000000001006\n"),
            Some((false, true)),
            "int"
        );
        assert_eq!(version_in("git version 2.43.0"), Some([2, 43, 0]));
        assert_eq!(version_in("v22.1.3"), Some([22, 1, 3]));
        assert_eq!(version_in("Python 3.11"), Some([3, 11, 0]));
        assert_eq!(version_in("no number"), None);
        assert_eq!(
            channel_in("[toolchain]\nchannel = \"1.99.1\"\n").as_deref(),
            Some("1.99.1")
        );
    }

    #[test]
    fn a_zone_is_a_zone_name_and_no_path_of_a_person() {
        assert_eq!(zone_name("Asia/Taipei").as_deref(), Some("Asia/Taipei"));
        assert_eq!(zone_name("Etc/GMT+8").as_deref(), Some("Etc/GMT+8"));
        for bad in ["", "/home/somebody/zone", "../x", "a b", "UTC;x"] {
            assert_eq!(zone_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn our_own_cargo_is_not_another_one() {
        let ps = "    1     0 init\n   10     1 cargo\n   11    10 aib-xtask\n   12    11 ps\n";
        assert_eq!(others_in(ps, 11), Vec::<&str>::new(), "our_parent");
        let two =
            format!("{ps}   20     1 /opt/x/Google Chrome\n   21     1 cargo\n   22 1 my-cargo\n   23 1 /x/Chromium\n");
        assert_eq!(
            others_in(&two, 11),
            ["Google Chrome", "cargo", "chromium"],
            "others"
        );
    }

    #[test]
    fn a_lease_counts_only_when_it_is_ours_and_in_time() {
        let d = tempfile::tempdir().expect("tempdir");
        let paths = aib_lease::Paths {
            lease: d.path().join("lease.json"),
        };
        assert_eq!(lease_of(&paths, Some("r1"), 10.0), Lease::None, "no_file");
        let w = |s: &str| std::fs::write(&paths.lease, s).expect("write");
        w(&format!(
            r#"{{"schema":"{}","run_id":"r1","expiry_epoch":100}}"#,
            aib_lease::SCHEMA
        ));
        assert_eq!(lease_of(&paths, Some("r1"), 99.0), Lease::Ours, "ours");
        assert_eq!(lease_of(&paths, Some("r1"), 100.0), Lease::RanOut, "over");
        assert_eq!(lease_of(&paths, Some("r2"), 99.0), Lease::Other, "other");
        assert_eq!(lease_of(&paths, None, 99.0), Lease::Other, "not_said_whose");
        w("{");
        assert_eq!(
            lease_of(&paths, Some("r1"), 99.0),
            Lease::Unreadable,
            "broken"
        );
    }

    #[test]
    fn the_key_leaves_out_times_and_sizes_and_keeps_what_changes_results() {
        let k = key(&fit()).expect("key");
        let later = with(|f| {
            f.clock = Some(Clock {
                epoch: 1_900_009_999,
                offset: 28_800,
            });
            f.free = Some(1);
            f.load = None;
        });
        assert_eq!(key(&later).as_ref(), Some(&k), "time_and_space");
        for (n, f) in [
            ("rust", with(|f| f.rustc = Some("1.98.0".into()))),
            (
                "variable",
                with(|f| {
                    f.env.insert("RUSTFLAGS".into());
                }),
            ),
            ("root", with(|f| f.root_user = Some(true))),
            ("git", with(|f| f.gits[0].1 = Some([2, 41, 0]))),
        ] {
            assert_ne!(key(&f).as_ref(), Some(&k), "changes_with_{n}");
        }
        assert_eq!(key(&with(|f| f.pipe = None)), None, "unknown_gives_no_key");
    }

    #[test]
    fn a_change_while_it_ran_is_said() {
        assert_eq!(moved(&fit(), &fit()), Vec::<&str>::new(), "nothing_moved");
        let f = with(|f| {
            f.nice = Some(10);
            f.state = Some("t".into());
        });
        assert_eq!(moved(&fit(), &f), ["work-tree", "priority"], "moved");
        // the connection that started it is gone; another cargo came by
        let rows = |f: &Facts| judge(f, For::Suite, Some(HEAD));
        let gone = with(|f| f.orphan = Some(true));
        assert_eq!(turned_unfit(&rows(&fit()), &rows(&gone)), ["E3"], "orphan");
        let busy = with(|f| f.others = Some(vec!["cargo"]));
        assert_eq!(turned_unfit(&rows(&fit()), &rows(&busy)), ["E8"], "busy");
        // what did not fit before is said before; the build itself is on the disk now
        assert!(turned_unfit(&rows(&gone), &rows(&gone)).is_empty(), "known");
        let full = with(|f| f.free = Some(0));
        assert!(turned_unfit(&rows(&fit()), &rows(&full)).is_empty(), "disk");
    }

    #[test]
    fn a_private_name_is_not_written() {
        let w = vec!["somebody-s-mac".to_owned()];
        assert!(private("others=none at=somebody-s-mac", &w));
        assert!(!private("x somebody-s-machine", &w), "another_word");
        let home = vec!["/home/somebody".to_owned()];
        assert!(private("at=/home/somebody/x", &home), "a_path_in_a_path");
        assert!(!private_words().contains(&"node".to_owned()));
    }

    #[test]
    fn the_real_measure_prints_no_private_name() {
        let d = tempfile::tempdir().expect("tempdir");
        let leases = aib_lease::Paths {
            lease: d.path().join("lease.json"),
        };
        let f = measure(d.path(), &d.path().join("target"), &leases, None, None);
        let r = Report::make(f, For::Suite, Some(HEAD));
        assert_eq!(r.no_private_name(), Ok(()));
        // an empty folder is no clone of anything
        assert!(r.failed().contains(&"E1"), "no_repository");
        assert!(
            r.facts.git_reads[0].is_err(),
            "git says why in a fixed word"
        );
    }

    #[test]
    fn a_call_without_its_commit_is_a_bad_call() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert!(a(&["--for", "suite"]).is_err(), "suite_needs_a_commit");
        assert!(
            a(&["--for", "suite", "--commit", "abc"]).is_err(),
            "short_commit"
        );
        assert!(a(&["--for", "suite", "--commit", HEAD]).is_ok(), "whole");
        assert!(a(&["--for", "build"]).is_ok(), "build_needs_none");
        assert!(
            a(&["--for", "build", "--skip", "E9"]).is_err(),
            "no_switch_to_go_on"
        );
    }
}
