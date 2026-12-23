//! Running: one item, or many in the order given.

use crate::decide::{decide, Answer, Now};
use crate::item::{self, Item, Runner};
use crate::ledger::{self, Cells, Fail, Ledger, Row};
use crate::print::{sum, sum_of, Tree};
use crate::trace::{self, Trace};
use crate::{node, Error};
use aib_ledger::envelope::rfc3339_ms;
use aib_sys::run_group::{run_with_timeout, GroupRun};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod lanes;

/// Where one item stands. The words are the per-knife design's, so one page shows both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Waiting to run; `why` says why the last green does not do.
    Wait,
    /// The last green stands.
    Reused,
    /// A knife's own: is it green before the change? A plain test never is here.
    Base,
    Run,
    /// Passed.
    Bit,
    /// Did not pass.
    Miss,
    /// A knife's own: red, but not where it should be.
    Wrong,
    /// No answer.
    NoRun,
}

impl State {
    pub const ALL: [Self; 8] = [
        Self::Wait,
        Self::Reused,
        Self::Base,
        Self::Run,
        Self::Bit,
        Self::Miss,
        Self::Wrong,
        Self::NoRun,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Wait => "wait",
            Self::Reused => "reused",
            Self::Base => "base",
            Self::Run => "run",
            Self::Bit => "bit",
            Self::Miss => "miss",
            Self::Wrong => "wrong",
            Self::NoRun => "norun",
        }
    }
}

/// What the answer is for. The caller says it; a word that is not known is a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Everyday work: a green may be used again.
    Dev,
    /// Everything really runs, with nothing of ours in the tests.
    Release,
}

impl Level {
    pub fn parse(word: &str) -> Self {
        if word == "dev" {
            Self::Dev
        } else {
            Self::Release
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Release => "release",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Never,
    FirstRed,
}

#[derive(Debug, Clone)]
pub struct Opts {
    pub level: Level,
    /// Run everything this once; it is recorded all the same.
    pub fresh: bool,
    pub stop: Stop,
    pub timeout: Duration,
}

impl Opts {
    pub fn new(level: Level) -> Self {
        Self {
            level,
            fresh: false,
            stop: Stop::Never,
            timeout: Duration::from_secs(1800),
        }
    }
}

/// One change of one item, as README.md has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StateEvent {
    pub at: String,
    pub id: String,
    pub file: String,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub detail: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<Cells>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fails: Vec<Fail>,
    /// With `wait`: everything the test read is as it was, and it is run all the same.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_record: bool,
    /// Whether that would have been right: `held` or `wrong`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forecast: Option<String>,
    /// How many files the green stands on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<usize>,
    /// When it really ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The end of what a red one printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// [`Row::together`]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub together: String,
}

/// The counts add up to `total`, always.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub at: String,
    pub level: &'static str,
    pub total: usize,
    pub wait: usize,
    pub reused: usize,
    pub base: usize,
    pub run: usize,
    pub bit: usize,
    pub miss: usize,
    pub wrong: usize,
    pub norun: usize,
    /// Cases left out inside items that passed.
    pub skipped_cells: u32,
    /// Items that passed by their exit alone: their program gave no counts we know.
    pub uncounted: usize,
    /// Runs that the record alone would have left out: right, and wrong.
    pub forecast_held: usize,
    pub forecast_wrong: usize,
    /// Every item really ran at release level and passed. Look at the two above beside it.
    pub release_ok: bool,
    pub exit: u8,
}

impl Summary {
    pub fn of(states: &[State], level: Level) -> Self {
        let n = |s: State| states.iter().filter(|x| **x == s).count();
        let total = states.len();
        let left = n(State::Wait) + n(State::Base) + n(State::Run) + n(State::NoRun);
        let exit = if n(State::Miss) + n(State::Wrong) > 0 {
            1
        } else if total == 0 {
            2
        } else if left > 0 {
            4
        } else {
            0
        };
        Self {
            at: rfc3339_ms(now_ms()),
            level: level.word(),
            total,
            wait: n(State::Wait),
            reused: n(State::Reused),
            base: n(State::Base),
            run: n(State::Run),
            bit: n(State::Bit),
            miss: n(State::Miss),
            wrong: n(State::Wrong),
            norun: n(State::NoRun),
            skipped_cells: 0,
            uncounted: 0,
            forecast_held: 0,
            forecast_wrong: 0,
            release_ok: level == Level::Release && total > 0 && n(State::Bit) == total,
            exit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    State(Box<StateEvent>),
    /// Something a person should hear that is no state of a test.
    Note {
        text: String,
    },
    Summary(Summary),
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Settings that are another value in every window and that no test has a use for. The tests get
/// them empty and the recorder takes them away, set here or not, so what they read is the same.
const BLANK: [&str; 13] = [
    "OLDPWD",
    "SHLVL",
    "TERM_SESSION_ID",
    "ITERM_SESSION_ID",
    "WINDOWID",
    "WT_SESSION",
    "TMUX",
    "TMUX_PANE",
    "SSH_TTY",
    "SSH_CLIENT",
    "SSH_CONNECTION",
    // set by `node --test` for the files it starts: ours are started by us
    "NODE_TEST_CONTEXT",
    "_",
];
/// Settings that name a door of this login: only whether there is one counts, since what goes
/// through it is another program's and is never used again anyway.
const DOORS: [&str; 6] = [
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
    "XDG_SESSION_ID",
    "DBUS_SESSION_BUS_ADDRESS",
    "INVOCATION_ID",
    "JOURNAL_STREAM",
];
/// Files that say which packages are there.
const LOCKS: [&str; 6] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];
/// What Node, or the library in it, reads of this machine without asking the test.
const READ_BY_ITSELF: [&str; 12] = [
    "/etc/hosts",
    "/etc/nsswitch.conf",
    "/etc/host.conf",
    "/etc/resolv.conf",
    "/etc/gai.conf",
    "/etc/ssl/openssl.cnf",
    "/usr/lib/ssl/openssl.cnf",
    "/usr/local/ssl/openssl.cnf",
    "/opt/homebrew/etc/openssl@3/openssl.cnf",
    "/usr/local/etc/openssl@3/openssl.cnf",
    r"C:\Program Files\Common Files\SSL\openssl.cnf",
    r"C:\Windows\System32\drivers\etc\hosts",
];
/// Settings that name files or folders of files that are no JavaScript and that Node, its library or
/// the system's loader reads before any test.
const NAMES_FILES: [&str; 11] = [
    "OPENSSL_MODULES",
    "OPENSSL_ENGINES",
    "SSL_CERT_DIR",
    "NODE_ICU_DATA",
    "ICU_DATA",
    "ICU_TIMEZONE_FILES_DIR",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
];
/// Kept of what a red one printed.
const OUTPUT_TAIL: usize = 8 * 1024;
/// A Node that has written nothing after this long never will.
const STARTING: Duration = Duration::from_secs(10 * 60);
const GIT_WAIT: Duration = Duration::from_secs(30);
const PROBE_WAIT: Duration = Duration::from_secs(30);

/// The Node that runs the tests, and what it said about itself.
#[derive(Debug, Clone)]
struct Node {
    exe: PathBuf,
    facts: BTreeMap<String, String>,
    offset_min: i64,
}

/// One project. It keeps its record in `state`, outside the project.
#[derive(Debug)]
pub struct Project {
    tree: Tree,
    state: PathBuf,
    salt: String,
    env: BTreeMap<String, String>,
    node: Option<Result<Node, String>>,
    /// What the whole project was when this round began; asked for once.
    whole: std::cell::OnceCell<Result<String, String>>,
    /// The top folder of its git project, as git says it.
    top: std::cell::OnceCell<Option<String>>,
    ledgers: BTreeMap<&'static str, Ledger>,
    count: u32,
    /// The first line that could not be written: the round goes on and says so at its end.
    lost: Option<String>,
    notes: Vec<String>,
    /// What the run that just ended has to say beside its state.
    said: Vec<String>,
}

impl Project {
    /// `state` is aib's own folder for test records; each project gets a folder in it.
    pub fn open(root: &Path, state: &Path) -> Result<Self, Error> {
        let root = std::fs::canonicalize(root)
            .map_err(|e| Error::Usage(format!("{}: {e}", root.display())))?;
        let root = plain(root);
        let name = sum_of(&[root.to_string_lossy().as_bytes()]);
        let outside = |at: &Path| {
            let inside = plain(at.to_path_buf()).starts_with(&root);
            (!inside)
                .then_some(())
                .ok_or_else(|| Error::Usage("the record has to be outside the project".into()))
        };
        // asked before anything is made: the nearest folder that is there says where it will be
        let whole = std::path::absolute(state).map_err(|e| Error::Ledger(e.to_string()))?;
        if let Some(near) = whole
            .ancestors()
            .find_map(|d| std::fs::canonicalize(d).ok())
        {
            outside(&near)?;
        }
        std::fs::create_dir_all(state)
            .map_err(|e| Error::Ledger(format!("{}: {e}", state.display())))?;
        let state = plain(std::fs::canonicalize(state).map_err(|e| Error::Ledger(e.to_string()))?);
        outside(&state)?;
        let state = state.join(&name[..16]);
        aib_ledger::ensure_dir(&state).map_err(Error::Ledger)?;
        let salt = salt(&state).map_err(Error::Ledger)?;
        let env = env_print(&salt);
        // the recorder of a process that outlives its round puts copies there itself
        aib_ledger::ensure_dir(&state.join(QUIET)).map_err(Error::Ledger)?;
        let mut p = Self {
            tree: Tree::new(&root),
            state,
            salt,
            env,
            node: None,
            whole: std::cell::OnceCell::new(),
            top: std::cell::OnceCell::new(),
            ledgers: BTreeMap::new(),
            count: 0,
            lost: None,
            notes: Vec::new(),
            said: Vec::new(),
        };
        p.clear_up();
        Ok(p)
    }

    /// What a round that was killed left: the first bytes of a file its test had changed are kept
    /// aside and said, and the rest goes. One that still runs holds its lock.
    fn clear_up(&mut self) {
        for e in std::fs::read_dir(self.state.join("go"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = e.path();
            let Ok(f) = std::fs::File::open(dir.join("lock")) else {
                continue; // just being made
            };
            if f.try_lock().is_err() {
                continue;
            }
            let trace = dir.join("trace.jsonl");
            let text = std::fs::read(&trace).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            let young = changed(&dir)
                .and_then(|t| t.elapsed().ok())
                .is_none_or(|a| a < STARTING);
            let (open, all_begun) = trace::open(&text);
            if (young && !all_begun) || open.iter().any(|p| still_runs(*p, changed(&trace))) {
                continue; // its test may write yet, and has to find its folder
            }
            let mut t = trace::read(&text, &self.tree);
            // its round ended and a process of its went on: what stood there then was told
            let late = std::fs::read_to_string(dir.join("told")).ok();
            let late = late.map(|n| n.parse().unwrap_or(0));
            t.wrote.retain(|w| late.is_none_or(|n| w.line >= n));
            let mut said = self.changed(&t, &dir, false);
            let went = self.trim_aside(&mut said);
            self.notes.extend(went);
            self.tree.forget();
            drop(f);
            let of = match late {
                Some(_) => "a program that a test left running",
                None => "a round that was stopped",
            };
            let words = |t: String| format!("{of}: {t}");
            self.notes.extend(told(&said).into_iter().map(words));
            if said.iter().all(|c| c.aside) {
                let _ = std::fs::remove_dir_all(&dir); // tried again next time
            }
        }
        let went = self.trim_aside(&mut []);
        self.notes.extend(went);
    }

    /// Copies older than two weeks go. When the rest is over 1 GiB together the oldest go too, big
    /// ones first: what somebody wrote by hand is small.
    ///
    /// `now`: what is about to be told, so that nobody is sent to a copy that went.
    fn trim_aside(&self, now: &mut [Changed]) -> Option<String> {
        const MB: u64 = 1024 * 1024;
        self.trim(QUIET, 256 * MB, &mut []);
        let went = self.trim("aside", 1024 * MB, now)?;
        (!went.is_empty()).then(|| {
            let some = went.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
            let more = if went.len() > 20 { ", …" } else { "" };
            let n = went.len();
            format!("what was kept of changed files came over 1 GiB: {n} copies went: {some}{more}")
        })
    }

    fn trim(&self, dir: &str, most: u64, now: &mut [Changed]) -> Option<Vec<String>> {
        const OLD: Duration = Duration::from_secs(14 * 86_400);
        // what somebody wrote by hand is small, and goes last
        const SMALL: [u64; 2] = [64 * 1024, 1024 * 1024];
        let mut all: Vec<(usize, Duration, u64, PathBuf)> = Vec::new();
        for e in std::fs::read_dir(self.state.join(dir)).ok()?.flatten() {
            // its name says since when: the file itself may be as old as what it is a copy of. When
            // the file is younger, it was met again.
            let name = e.file_name().to_string_lossy().into_owned();
            let since = name.split('-').next();
            let since = since.and_then(|t| i64::from_str_radix(t, 16).ok());
            let Some(age) = since.and_then(|t| u64::try_from(now_ms() - t).ok()) else {
                continue; // none of ours
            };
            let m = e.metadata().ok();
            let again = m.as_ref().and_then(|m| m.modified().ok()?.elapsed().ok());
            let age = Duration::from_millis(age).min(again.unwrap_or(Duration::MAX));
            let size = m.map_or(0, |m| m.len());
            if age > OLD {
                let _ = std::fs::remove_file(e.path()); // ours; one that stays is only room
            } else {
                all.push((
                    SMALL.iter().filter(|s| size > **s).count(),
                    age,
                    size,
                    e.path(),
                ));
            }
        }
        all.sort();
        let mut sum: u64 = all.iter().map(|a| a.2).sum();
        let mut went = Vec::new();
        while (sum > most || all.len() > MOST_COPIES) && all.len() > 1 {
            let (_, _, size, p) = all.pop()?;
            sum -= size;
            if std::fs::remove_file(&p).is_err() {
                continue;
            }
            let mut told = false;
            for c in now.iter_mut().filter(|c| c.place.as_ref() == Some(&p)) {
                (c.place, told) = (None, true);
            }
            if !told {
                went.push(p.file_name()?.to_string_lossy().into_owned());
            }
        }
        Some(went)
    }

    /// What the person should hear once: files that a stopped round's test had changed.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn root(&self) -> &Path {
        self.tree.root()
    }

    /// What there is to run: the files named, or every test found. Starts nothing.
    pub fn list(&self, files: &[String]) -> Result<Vec<Item>, Error> {
        if files.is_empty() {
            let args = ["ls-files", "-co", "--exclude-standard", "-z"];
            let files = self.in_git().then(|| self.git(&args)).flatten();
            let files = files.map(|t| {
                t.split('\0')
                    .filter(|f| !f.is_empty())
                    .map(str::to_owned)
                    .collect()
            });
            return item::list(self.root(), files);
        }
        files
            .iter()
            .map(|f| {
                let f = self.inside(f);
                Item::new(self.root(), &f, item::runner_for(self.root(), &f)?)
            })
            .collect()
    }

    /// A whole path as one of this project, also when it goes there through a link.
    fn inside(&self, f: &str) -> String {
        let p = Path::new(f);
        if !p.is_absolute() {
            return f.to_owned();
        }
        let real = p
            .parent()
            .and_then(|d| std::fs::canonicalize(d).ok())
            .zip(p.file_name())
            .map(|(d, n)| plain(d).join(n));
        let p = real.as_deref().unwrap_or(p);
        p.strip_prefix(self.root())
            .map_or_else(|_| f.to_owned(), |r| r.to_string_lossy().into_owned())
    }

    /// One item the caller names, with the runner the caller knows.
    pub fn item(&self, file: &str, runner: Runner) -> Result<Item, Error> {
        Item::new(self.root(), file, runner)
    }

    fn ledger(&mut self, level: Level) -> Result<&mut Ledger, Error> {
        match self.ledgers.entry(level.word()) {
            std::collections::btree_map::Entry::Occupied(e) => Ok(e.into_mut()),
            std::collections::btree_map::Entry::Vacant(e) => {
                let l = Ledger::open(&self.state, level, now_ms()).map_err(Error::Ledger)?;
                Ok(e.insert(l))
            }
        }
    }

    fn node(&mut self) -> Result<Node, String> {
        if self.node.is_none() {
            self.node = Some(find_node(self.tree.root()));
        }
        self.node.clone().unwrap_or_else(|| Err("node".into()))
    }

    /// What runs this item and what it is like here; `Err` = it cannot be started.
    fn tool(
        &mut self,
        runner: &Runner,
    ) -> Result<(PathBuf, BTreeMap<String, String>, i64), String> {
        let root = self.tree.root().to_path_buf();
        let (exe, mut tool, off) = match runner {
            Runner::Node => {
                let n = self.node()?;
                (n.exe, n.facts, n.offset_min)
            }
            Runner::Python => {
                let own = [
                    ".venv/bin/python",
                    "venv/bin/python",
                    ".venv/Scripts/python",
                    "venv/Scripts/python",
                ];
                let exe = own
                    .iter()
                    .chain(["python3", "python"].iter())
                    .find_map(|n| node::program(n, &root))
                    .ok_or("python3 is not here")?;
                (exe, BTreeMap::new(), 0)
            }
            Runner::Command(words) => {
                let first = words.first().ok_or("an empty command")?;
                let exe = node::program(first, &root).ok_or(format!("{first} is not here"))?;
                (exe, BTreeMap::new(), 0)
            }
        };
        tool.insert("recorder".into(), sum_of(&[node::HOOK.as_bytes()]));
        for l in LOCKS {
            if let Some(h) = self.tree.file(l) {
                tool.insert(l.into(), h);
            }
        }
        Ok((exe, tool, off))
    }

    /// Nothing that was looked at before counts any more: somebody may have been at work.
    fn look_again(&mut self) {
        self.tree.forget();
        self.node = None;
        self.whole = std::cell::OnceCell::new();
        self.top = std::cell::OnceCell::new();
        self.env = env_print(&self.salt);
    }

    fn whole(&self) -> Result<String, String> {
        let look = || crate::whole::sum(self.tree.root());
        self.whole.get_or_init(look).clone()
    }

    /// Would it be run, and why? Runs none of the project's tests. Looks at everything anew, so one
    /// project may stay open; for many items at one moment there is [`Project::why_all`].
    pub fn why(&mut self, item: &Item, level: Level) -> Result<Answer, Error> {
        self.look_again();
        self.ask(item, level)
    }

    /// [`Project::why`] for each of these, looking at each file once.
    pub fn why_all(&mut self, items: &[Item], level: Level) -> Result<Vec<Answer>, Error> {
        self.look_again();
        items.iter().map(|i| self.ask(i, level)).collect()
    }

    fn ask(&mut self, item: &Item, level: Level) -> Result<Answer, Error> {
        if level == Level::Release {
            return Ok(Answer::run("release")); // `decide` is never asked for a release
        }
        let release = self.ledger(Level::Release)?;
        release.refresh(now_ms()).map_err(Error::Ledger)?;
        let there = release.history(item);
        let ledger = self.ledger(level)?;
        ledger.refresh(now_ms()).map_err(Error::Ledger)?;
        let history = ledger.history(item);
        if let (Some(r), Some(here)) = (there.rows.last(), history.rows.last()) {
            // a release puts nothing in the test and leaves nothing out: its word is the better one
            if !r.passed() && r.at_ms() >= here.at_ms() {
                return Ok(Answer::run("last-not-green"));
            }
            // red there and green here on one and the same project: it is now this, now that, and a green
            // release after it changes nothing about that
            let same = |r: &Row| (&r.id, &r.whole, &r.env) == (&here.id, &here.whole, &here.env);
            let red = |r: &Row| r.answers() && !r.passed();
            if there
                .rows
                .iter()
                .any(|r| red(r) && r.whole.is_some() && same(r))
            {
                return Ok(Answer::run("unstable"));
            }
        }
        if history.rows.is_empty() && !history.interrupted && !item.always {
            return Ok(Answer::run("never-ran"));
        }
        let (tool, offset_min) = match self.tool(&item.runner) {
            Ok((_, t, o)) => (t, o),
            Err(e) => return Ok(Answer::about("tool-changed", vec![e])),
        };
        Ok(decide(
            &history,
            item,
            &Now {
                at_ms: now_ms(),
                tree: &self.tree,
                env: &self.env,
                tool: &tool,
                offset_min,
                whole: &|| self.whole(),
            },
        ))
    }

    /// Run or use again the items in the order given. Nothing is re-ordered here.
    ///
    /// Before it ends, every green that was used again is asked once more: a file may have been
    /// changed meanwhile, by a test or by somebody at work.
    pub fn run(
        &mut self,
        items: &[Item],
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Summary, Error> {
        self.run_lanes(items, 1, opts, on)
    }

    /// [`Project::run`] with up to `lanes` of them at once, as [`Round::many`] does it. With 1 it is
    /// `run`.
    pub fn run_lanes(
        &mut self,
        items: &[Item],
        lanes: usize,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Summary, Error> {
        let mut states = vec![State::Wait; items.len()];
        let mut cells = vec![None; items.len()];
        let (mut held, mut wrong) = (0, 0);
        no_twins(items)?;
        self.look_again();
        let mut todo: Vec<usize> = (0..items.len()).collect();
        let (mut round, mut whole_again) = (0, false);
        // one of them did not pass in its place, or it changed what git follows, which it does not when
        // it writes the same once more: the round is no green, and what they left could make them pass
        // now, so nothing is asked anew after that and every red is one
        let mut settled = false;
        let settles = |r: &Row, round: i32| {
            (round == 0 && !r.passed() && r.state != State::Reused.code() && r.why != "not-here")
                || ["changed-project", "tree-changed"].contains(&r.why.as_str())
        };
        let mut held_back: Vec<(usize, Event)> = Vec::new();
        let mut used: BTreeMap<usize, String> = BTreeMap::new();
        let mut ran = Vec::new();
        'all: while !todo.is_empty() {
            let mut out_of_order = false;
            let mut now = std::mem::take(&mut todo);
            if lanes > 1 && !whole_again {
                let these: Vec<Item> = now.iter().map(|n| items[*n].clone()).collect();
                let mut unsure = |e: &Event| match e {
                    Event::State(s) if round > 0 && s.state == State::Miss.code() => {
                        let n = items
                            .iter()
                            .position(|i| (&i.id, &i.file) == (&s.id, &s.file));
                        held_back.push((n.unwrap_or(0), e.clone()));
                    }
                    e => on(e),
                };
                let done = self.several(&these, lanes, opts, &mut unsure);
                let mut all_begun = true;
                settled |= done.iter().any(|d| settles(&d.1, round));
                let lost = done.iter().any(|d| d.1.why == lanes::OUT_OF_ORDER);
                for (n, (state, row)) in now.drain(..).zip(done) {
                    (states[n], cells[n]) = (state, row.cells);
                    if state == State::Reused {
                        used.insert(n, row.go.clone());
                    }
                    held += usize::from(row.forecast == "held");
                    wrong += usize::from(row.forecast == "wrong");
                    out_of_order |= state == State::Miss && round > 0 && !settled;
                    match state {
                        State::Wait => all_begun = false,
                        _ => ran.push((opts.level, row)),
                    }
                }
                let red = states.contains(&State::Miss) && opts.stop == Stop::FirstRed;
                // nobody knows what some are: asked now, they would find what the others left. What was used
                // again is looked at all the same, and not run
                if lost {
                    self.settle(&mut ran); // first: it goes by what the project was before them
                    self.look_again();
                    for (n, was) in std::mem::take(&mut used) {
                        let i = &items[n];
                        if states[n] == State::Reused
                            && !self.ask(i, opts.level).is_ok_and(|a| a.reuse)
                        {
                            states[n] = State::NoRun;
                            self.unsay(i, opts.level, &was, on);
                        }
                    }
                    break 'all; // nobody is asked after this
                }
                if !out_of_order && (red || !all_begun) {
                    break 'all;
                }
            }
            for n in now {
                if aib_sys::stop::asked() {
                    break 'all;
                }
                // red only because it ran out of its order? Then nobody hears of it as a red
                let mut unsure = |e: &Event| match e {
                    Event::State(s) if s.state == State::Miss.code() => {
                        held_back.push((n, e.clone()))
                    }
                    e => on(e),
                };
                let (state, row) = if round > 0 && !whole_again {
                    self.one(&items[n], opts, whole_again, &mut unsure)?
                } else {
                    held_back.retain(|(m, _)| *m != n); // it is asked anew
                    self.one(&items[n], opts, whole_again, on)?
                };
                (states[n], cells[n]) = (state, row.cells);
                held += usize::from(row.forecast == "held");
                wrong += usize::from(row.forecast == "wrong");
                settled |= settles(&row, round);
                ran.push((opts.level, row));
                if states[n] == State::Miss && round > 0 && !whole_again && !settled {
                    out_of_order = true;
                    break;
                }
                if states[n] == State::Miss && opts.stop == Stop::FirstRed {
                    break 'all;
                }
            }
            self.settle(&mut ran);
            round += 1;
            if out_of_order {
                // it ran after others it stands before: before it is called red, all of them once more,
                // in the order given
                whole_again = true;
                todo = (0..items.len()).collect();
                continue;
            }
            if states.contains(&State::Reused) {
                self.look_again();
            }
            for (n, i) in items.iter().enumerate() {
                if states[n] == State::Reused && !self.ask(i, opts.level).is_ok_and(|a| a.reuse) {
                    states[n] = State::Wait;
                    todo.push(n);
                }
            }
        }
        self.settle(&mut ran);
        for (_, e) in held_back {
            on(&e); // it could not be asked anew: it stays red
        }
        let mut sum = Summary::of(&states, opts.level);
        (sum.forecast_held, sum.forecast_wrong) = (held, wrong);
        for (_, c) in states.iter().zip(&cells).filter(|(s, _)| **s == State::Bit) {
            match c {
                Some(c) => sum.skipped_cells += c.skipped,
                None => sum.uncounted += 1,
            }
        }
        let lost = self.lost.take();
        if lost.is_some() {
            sum.exit = 3;
        }
        on(&Event::Summary(sum.clone()));
        lost.map_or(Ok(sum), |e| Err(Error::Ledger(e)))
    }

    /// Run one item, or use its last green again.
    pub fn run_one(
        &mut self,
        item: &Item,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Row, Error> {
        self.look_again();
        let row = self.one(item, opts, false, on)?.1;
        self.settle(&mut vec![(opts.level, row.clone())]);
        self.lost.take().map_or(Ok(row), |e| Err(Error::Ledger(e)))
    }

    /// The rows of a round say what the project was when it began. When it is another at the end nobody
    /// knows which of the two each test had, and a row without it is never used again.
    fn settle(&mut self, ran: &mut Vec<(Level, Row)>) {
        ran.retain(|(_, r)| r.whole.is_some() && r.passed());
        if ran.is_empty() {
            return;
        }
        let was = self.whole();
        self.whole = std::cell::OnceCell::new();
        let same = was.is_ok() && self.whole() == was;
        for (level, row) in ran.drain(..).filter(|_| !same) {
            self.write(level, Row { whole: None, ..row });
        }
    }

    /// Several items, one at a time, for a caller that sees each answer before it names the next.
    /// The project and the Node are looked at once, as in [`Project::run`], and not for each item.
    pub fn round(&mut self) -> Round<'_> {
        self.look_again();
        Round {
            project: self,
            used: Vec::new(),
            ran: Vec::new(),
            due: Vec::new(),
        }
    }

    /// Write one line. One that is lost does not lose the answers still to come.
    fn write(&mut self, level: Level, row: Row) {
        let done = match self.ledger(level) {
            Ok(l) => l.append(row),
            Err(Error::Ledger(e) | Error::Usage(e)) => Err(e),
        };
        if let Err(e) = done {
            self.lost.get_or_insert(e);
        }
    }

    fn one(
        &mut self,
        item: &Item,
        opts: &Opts,
        again: bool,
        on: &mut dyn FnMut(&Event),
    ) -> Result<(State, Row), Error> {
        let begun = match self.begin(item, opts, again, on) {
            Ok(begun) => begun,
            Err(done) => return Ok(*done),
        };
        let (state, row, output, _) = self.really(item, opts, &begun.go);
        let row = self.say_end(&begun, (state, row, output), on);
        self.write(opts.level, row.clone());
        Ok((state, row))
    }

    /// Everything before it runs. `Err`: it need not run, or cannot; that is said and written.
    fn begin(
        &mut self,
        item: &Item,
        opts: &Opts,
        again: bool,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Begun, Box<(State, Row)>> {
        let mut answer = self.ask(item, opts.level).unwrap_or_else(|e| {
            // no record is no reason to stop: it runs, and the end of the round says so
            let said = match e {
                Error::Ledger(s) | Error::Usage(s) => s,
            };
            self.lost.get_or_insert(said);
            Answer::run("record-bad")
        });
        if (opts.fresh || again) && opts.level == Level::Dev {
            answer = Answer {
                by_record: answer.by_record,
                ..Answer::run(if again { "in-order" } else { "fresh" })
            };
        }
        let base = StateEvent {
            id: item.id.clone(),
            file: item.file.clone(),
            ..StateEvent::default()
        };
        self.count += 1;
        let go = format!("{:x}-{:x}-{}", now_ms(), std::process::id(), self.count);
        if let Some(from) = &answer.from {
            let mut row = ledger::line("row", item, opts.level, &go, now_ms());
            row.state = State::Reused.code().into();
            row.why = answer.why.into();
            row.of = from.go.clone();
            row.cells = from.cells;
            say(
                on,
                State::Reused,
                StateEvent {
                    why: Some(answer.why.into()),
                    read: Some(from.seen.count()),
                    from: Some(from.at.clone()),
                    cells: from.cells,
                    ..base
                },
            );
            self.write(opts.level, row.clone());
            return Err(Box::new((State::Reused, row)));
        }
        say(
            on,
            State::Wait,
            StateEvent {
                why: Some(answer.why.into()),
                detail: answer.detail.iter().map(|d| node::clean(d)).collect(),
                by_record: answer.by_record,
                ..base.clone()
            },
        );
        if let Some(need) = &item.needs {
            let mut row = ledger::line("row", item, opts.level, &go, now_ms());
            row.state = State::NoRun.code().into();
            row.why = "not-here".into();
            say(
                on,
                State::NoRun,
                StateEvent {
                    why: Some(row.why.clone()),
                    detail: vec![node::clean(need)],
                    ..base
                },
            );
            self.write(opts.level, row.clone());
            return Err(Box::new((State::NoRun, row)));
        }
        let usual_s = {
            let h = self
                .ledger(opts.level)
                .map(|l| l.history(item))
                .unwrap_or_default();
            let last: Vec<f64> = h
                .rows
                .iter()
                .rev()
                .filter(|r| r.passed())
                .take(5)
                .map(|r| r.secs)
                .collect();
            #[allow(clippy::cast_precision_loss)] // at most 5
            (!last.is_empty()).then(|| round(last.iter().sum::<f64>() / last.len() as f64))
        };
        self.write(
            opts.level,
            ledger::line("run", item, opts.level, &go, now_ms()),
        );
        say(
            on,
            State::Run,
            StateEvent {
                usual_s,
                ..base.clone()
            },
        );
        if item.runner == Runner::Node {
            let _ = self.whole(); // before it runs: what it stands on
        }
        Ok(Begun {
            go,
            base,
            by_record: answer.by_record,
        })
    }

    /// Say how it ended. The line of it is still to be written.
    fn say_end(
        &mut self,
        begun: &Begun,
        (state, mut row, output): (State, Row, Option<String>),
        on: &mut dyn FnMut(&Event),
    ) -> Row {
        if begun.by_record {
            row.forecast = match state {
                State::Bit => "held",
                State::Miss => "wrong",
                _ => "",
            }
            .into();
        }
        self.tree.forget();
        for text in std::mem::take(&mut self.said) {
            on(&Event::Note { text });
        }
        let base = begun.base.clone();
        say(
            on,
            state,
            StateEvent {
                why: (!row.why.is_empty()).then(|| row.why.clone()),
                detail: row.cannot.clone(),
                seconds: Some(row.secs),
                cells: row.cells,
                forecast: (!row.forecast.is_empty()).then(|| row.forecast.clone()),
                fails: row.fails.clone(),
                output,
                together: row.together.clone(),
                ..base
            },
        );
        row
    }

    /// Start it, wait for it, and say what came of it.
    fn really(&mut self, item: &Item, opts: &Opts, go: &str) -> (State, Row, Option<String>, bool) {
        let place = Place::new(&self.state, go);
        let done = self.ready(item, opts, &place).and_then(|mut ready| {
            ready.before = Some(self.git_dirty());
            let ran = ready.run()?;
            Ok((ready, ran))
        });
        let (state, row, output, hints) = self.judge(item, opts, go, place, done);
        (state, row, output, hints.strays)
    }

    /// What came of it, and its folder goes. Beside others or alone, it is judged here.
    fn judge(
        &mut self,
        item: &Item,
        opts: &Opts,
        go: &str,
        place: Place,
        ran: Result<(Ready, (GroupRun, f64)), String>,
    ) -> (State, Row, Option<String>, Hints) {
        let mut row = ledger::line("row", item, opts.level, go, now_ms());
        let (mut needed, mut hints) = (false, Hints::default());
        let done = ran.and_then(|(ready, ran)| {
            self.judge_in(item, ready, ran, &mut row, &mut needed, &mut hints)
        });
        let dir = place.dir.clone();
        drop(place);
        if !needed {
            let _ = std::fs::remove_dir_all(&dir); // ours; one left behind is only room
        }
        let (state, output) = match done {
            Ok(x) => x,
            Err(e) => {
                row.why = "not-started".into();
                row.cannot.push(node::clean(&e));
                (State::NoRun, None)
            }
        };
        row.state = state.code().into();
        row.at = rfc3339_ms(now_ms());
        row.key = row.sum();
        let hide = Secrets::here();
        for f in &mut row.fails {
            for s in [&mut f.expected, &mut f.actual, &mut f.message]
                .into_iter()
                .flatten()
            {
                *s = hide.out_of(s);
            }
            f.name = hide.out_of(&f.name);
        }
        (state, row, output.map(|o| hide.out_of(&o)), hints)
    }

    /// Everything its program is started with.
    fn ready(&mut self, item: &Item, opts: &Opts, place: &Place) -> Result<Ready, String> {
        if let Some(e) = &place.bad {
            return Err(e.clone());
        }
        let dir = &place.dir;
        let root = self.tree.root().to_path_buf();
        let (exe, tool, _) = self.tool(&item.runner)?;

        let (trace, tap) = (dir.join("trace.jsonl"), dir.join("report.tap"));
        let record = opts.level == Level::Dev && item.runner == Runner::Node;
        // without a recorder nothing can take them away, so all but the one that would keep Node from
        // running the tests stay what they are
        let mut env: Vec<(OsString, OsString)> = BLANK
            .iter()
            .filter(|n| record || (**n == "NODE_TEST_CONTEXT" && std::env::var_os(n).is_some()))
            .map(|n| ((*n).into(), OsString::new()))
            .collect();
        if record {
            let hook = self.hook()?;
            std::fs::write(&trace, "").map_err(|e| format!("trace: {e}"))?;
            let flag = node::require_flag(&hook);
            // ours first: what the person's own ones load is read by the tests too
            let all = match std::env::var("NODE_OPTIONS") {
                Ok(own) if !own.is_empty() => format!("{flag} {own}"),
                _ => flag.clone(),
            };
            env.push(("NODE_OPTIONS".into(), all.into()));
            env.push(("AIB_TEST_HOOK".into(), flag.into()));
            env.push(("AIB_TEST_BLANK".into(), BLANK.join(",").into()));
            env.push(("AIB_TEST_TRACE".into(), trace.clone().into()));
            env.push(("AIB_TEST_KEEP".into(), dir.into()));
            env.push(("AIB_TEST_NEW".into(), self.new_names(&exe, &tool).into()));
            env.push(("AIB_TEST_ROOT".into(), root.clone().into()));
            let of = |n: &str| std::env::var_os(n).unwrap_or_default();
            let given: BTreeMap<_, _> = NAMES_FILES
                .iter()
                .map(|n| (n, of(n).to_string_lossy().into_owned()))
                .collect();
            let given = serde_json::to_string(&given).unwrap_or_default();
            env.push(("AIB_TEST_GIVEN".into(), given.into()));
        }
        Ok(Ready {
            args: args(item, &root, &tap),
            what: item.runner.word().to_owned(),
            timeout: opts.timeout,
            before: None,
            exe,
            tool,
            env,
            root,
            dir: dir.clone(),
            trace,
            tap,
            record,
        })
    }

    fn judge_in(
        &mut self,
        item: &Item,
        ready: Ready,
        (run, secs): (GroupRun, f64),
        row: &mut Row,
        needed: &mut bool,
        hints: &mut Hints,
    ) -> Result<(State, Option<String>), String> {
        let Ready {
            root,
            dir,
            trace,
            tap,
            record,
            before,
            ..
        } = ready;
        let dir = dir.as_path();
        row.secs = round(secs);
        row.tool = ready.tool;
        row.env.clone_from(&self.env);
        if item.runner == Runner::Node {
            row.whole = self.whole().ok();
        }
        self.tree.forget();
        let mut t = if record {
            let text = std::fs::read(&trace).unwrap_or_default();
            trace::read(&String::from_utf8_lossy(&text), &self.tree)
        } else {
            Trace {
                cannot: BTreeSet::from(["no-recorder".to_owned()]),
                ..Trace::default()
            }
        };
        if record {
            let known = row.tool.get("node").map(|v| v.trim_matches('"').to_owned());
            if t.nodes.iter().any(|n| Some(n) != known.as_ref()) {
                t.cannot.insert("other-node".into());
            }
        }
        let (cells, fails) = match &item.runner {
            Runner::Node => node::report(&std::fs::read_to_string(&tap).unwrap_or_default(), &root),
            _ => (node::counts(&run.output), Vec::new()),
        };
        (row.cells, row.fails) = (cells, fails);
        let mut changed = self.changed(&t, dir, true);
        let went = self.trim_aside(&mut changed);
        *needed = changed.iter().any(|c| !c.aside);
        if record {
            // one that goes on without the test, or has not begun, can write yet and has to find its
            // folder; and one may have written since the lines above were read
            let text = || {
                let all = std::fs::read(&trace).unwrap_or_default();
                String::from_utf8_lossy(&all).into_owned()
            };
            let at = std::fs::metadata(&trace).and_then(|m| m.modified()).ok();
            let (open, all_begun) = trace::open(&text());
            let on = !all_begun || open.iter().any(|p| still_runs(*p, at));
            if on || text().lines().count() > t.lines {
                *needed |= std::fs::write(dir.join("told"), t.lines.to_string()).is_ok();
            }
        }
        let (changed, beside): (Vec<_>, Vec<_>) = changed.into_iter().partition(|c| c.followed);
        self.said.extend(told(&beside));
        self.said.extend(went);
        let blind = sum(format!("recorder {}", item.file).as_bytes());
        let blind = self.state.join("output").join(blind);
        if t.cannot.contains("recorder") && !blind.exists() {
            let text = "the recorder could not see all of what this test did: what it wrote over since may not have been kept";
            self.said.push(format!("{}: {text} (said once)", item.file));
            let _ = std::fs::create_dir_all(self.state.join("output"))
                .and_then(|()| std::fs::write(&blind, ""));
        }
        // once for a project: a test of a command does it each time
        let apart = self.state.join("told-node-apart");
        if t.cannot.contains("node-apart") && !apart.exists() {
            let text = "a Node that this test starts gets settings without NODE_OPTIONS, so what it writes over is not kept";
            self.said.push(format!("{}: {text} (said once)", item.file));
            let _ = std::fs::write(&apart, "");
        }
        row.seen = t.seen;
        let (mut state, why) = outcome(&run, cells, !row.fails.is_empty());
        row.why = why.into();
        if state == State::Bit && cells.is_none() && item.runner == Runner::Node {
            // no report: a plain script says it with its exit alone; one with cases, or with
            // nothing in it, says nothing
            let text = std::fs::read(root.join(&item.file)).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            if text.trim().is_empty() || text.contains("node:test") {
                (state, row.why) = (State::NoRun, "nothing-ran".into());
            }
            t.cannot.insert("no-report".into());
        }
        // what is no word of the record (a folder outside the project that it found already there): it does
        // not keep to itself, and runs beside nobody the next time
        hints.strays = t.cannot.iter().any(|c| trace::strays(&row.why, c));
        if record && !hints.strays {
            let text = std::fs::read(&trace).unwrap_or_default();
            if trace::outside(&String::from_utf8_lossy(&text), dir, &root) {
                self.keep_alone(item);
                hints.strays = true;
            }
        }
        row.cannot = t.cannot.into_iter().map(|c| node::clean(&c)).collect();
        (hints.unsteady, hints.changed) = (t.unsteady, changed.len());
        hints.own = changed
            .iter()
            .filter(|c| c.own)
            .map(|c| c.file.clone())
            .collect();
        if !changed.is_empty() {
            if state == State::Bit {
                row.why = "changed-project".into();
            }
            row.fails.extend(changed.into_iter().map(|c| Fail {
                name: item.file.clone(),
                message: Some(c.said()),
                file: Some(c.file),
                ..Fail::default()
            }));
            state = State::Miss;
        }
        // what was done to the project in a way that cannot be seen: anything we could not tell may
        // have been a way to write, but these
        let blind = row
            .cannot
            .iter()
            .any(|c| !trace::HARMLESS.contains(&c.as_str()));
        if let (true, State::Bit, Some(before)) = (blind, state, before) {
            let after = self.git_dirty();
            if after != before {
                row.why = "tree-changed".into();
                let was = before.unwrap_or_default();
                let new = after.unwrap_or_default();
                let moved = |(f, h): &(&String, &String)| was.get(*f) != Some(*h);
                let gone = was.keys().filter(|f| !new.contains_key(*f));
                row.cannot = new
                    .iter()
                    .filter(moved)
                    .map(|(f, _)| f)
                    .chain(gone)
                    .cloned()
                    .collect();
                state = State::NoRun;
            }
        }
        let output = (state != State::Bit).then(|| tail(&run.output));
        Ok((state, output))
    }

    /// What this Node can do that nobody has looked at; asked once for each Node.
    fn new_names(&self, exe: &Path, tool: &BTreeMap<String, String>) -> String {
        let facts = format!("{:?} {}", tool.get("node"), node::HOOK.len());
        let which = tool.get("node-file").map_or("", String::as_str);
        let key = sum_of(&[facts.as_bytes(), which.as_bytes(), node::known().as_bytes()]);
        let at = self.state.join(format!("names-{}.txt", &key[..12]));
        if let Ok(had) = std::fs::read_to_string(&at) {
            return had;
        }
        let new = node::ask_new_names(exe, self.root());
        if new != "*" {
            let _ = std::fs::write(&at, &new); // asked again if it could not be kept
        }
        new
    }

    /// The recorder, where the tests can load it. Written again if it is not what it should be.
    fn hook(&self) -> Result<PathBuf, String> {
        let name = sum_of(&[node::HOOK.as_bytes()]);
        let p = self.state.join(format!("record-{}.cjs", &name[..12]));
        if std::fs::read(&p).ok().as_deref() != Some(node::HOOK.as_bytes()) {
            let new = self
                .state
                .join(format!("record-{}.new", std::process::id()));
            std::fs::write(&new, node::HOOK)
                .and_then(|()| std::fs::rename(&new, &p))
                .map_err(|e| format!("recorder: {e}"))?;
        }
        Ok(p)
    }

    fn git(&self, args: &[&str]) -> Option<String> {
        let git = node::program("git", self.root())?;
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let env = [("GIT_OPTIONAL_LOCKS".into(), "0".into())];
        let r = run_with_timeout(git.as_os_str(), &args, self.root(), &env, GIT_WAIT).ok()?;
        (r.rc == Some(0)).then_some(r.output)
    }

    fn in_git(&self) -> bool {
        self.root().ancestors().any(|d| d.join(".git").exists())
    }

    /// The tracked files that are not as committed, each with a sum of what it holds; `None`
    /// where git does not say.
    fn git_dirty(&self) -> Option<BTreeMap<String, String>> {
        if !self.in_git() {
            return None;
        }
        // --no-renames: one name an entry
        let text = self.git(&[
            "status",
            "--porcelain=v1",
            "-z",
            "-uno",
            "--no-renames",
            "--",
            ".",
        ])?;
        let top = self
            .top
            .get_or_init(|| self.git(&["rev-parse", "--show-toplevel"]))
            .as_deref()?;
        let top = Path::new(top.trim_end());
        let entry = |e: &str| {
            let (how, f) = (e.get(..2)?, e.get(3..)?);
            let is = std::fs::read(top.join(f))
                .map(|b| sum(&b))
                .unwrap_or_default();
            Some((f.to_owned(), format!("{how}{is}")))
        };
        Some(text.split('\0').filter_map(entry).collect())
    }

    /// The files that were there and that the test changed, each with words that say where its first
    /// bytes are. The project itself is never written to: what is there now may be somebody's work,
    /// and nothing we can see proves that it is not.
    ///
    /// One git does not follow is told too, since nothing else has it, unless a test had left it
    /// just so: what is built again and again is nobody's work.
    ///
    /// `ended`: the test has just ended. Later, nobody knows who wrote what is there.
    ///
    /// What other programs write is not seen, so nobody knows whose it is. What they are seen to leave
    /// behind twice running is output from then on.
    fn changed(&self, t: &Trace, dir: &Path, ended: bool) -> Vec<Changed> {
        let wrote = &t.wrote;
        let unseen = t.cannot.iter().any(|c| trace::unseen(c));
        // under each name a file had in this run, and `usize::MAX`: at the end of it
        let at_end: Vec<_> = wrote.iter().map(|w| t.names(&w.file, usize::MAX)).collect();
        let mut names: Vec<String> = wrote.iter().map(|w| w.file.clone()).collect();
        names.extend(wrote.iter().flat_map(|w| w.names.clone()));
        names.extend(at_end.iter().flatten().cloned());
        names.sort();
        names.dedup();
        let followed = self.followed(&names);
        let mark = |f: &str| self.state.join("output").join(sum(f.as_bytes()));
        let marks: BTreeMap<&str, String> = names
            .iter()
            .filter(|f| !followed.contains(*f))
            .filter_map(|f| Some((f.as_str(), std::fs::read_to_string(mark(f)).ok()?)))
            .collect();
        // `copy`: there is one, so that nothing need be said (what the test itself left needs none)
        let output = |f: &String, is: &str, copy: bool| {
            let had = marks.get(f.as_str());
            had.is_some_and(|h| h == is || (copy && *h == format!("{TWICE}{is}")))
        };
        // whose the bytes were that stood there, and which had a name of their own before the test
        let (mut theirs, mut before) = (BTreeSet::new(), BTreeSet::new());
        let mut had_of = Vec::new();
        for w in wrote {
            let had = marks.get(w.file.as_str()).cloned().unwrap_or_default();
            let was = w.sum_or_size();
            // what a program leaves and the test takes away, each time with something else in it
            // (only of what there is a copy of: nothing goes without a word and without a copy)
            let copy = w.kept.is_some() && w.sum().is_some();
            let went = (unseen || w.lent) && copy && had == format!("{TWICE}{GONE}");
            let once = was.as_ref().is_some_and(|w| had == format!("{ONCE}{w}"));
            let mut names = std::iter::once(&w.file).chain(&w.names);
            let ours = w.new
                || went
                || (!followed.contains(&w.file)
                    && was
                        .as_ref()
                        .is_some_and(|w| names.any(|f| output(f, w, copy))));
            if !ours {
                theirs.extend(was.clone());
                before.extend(was.clone().filter(|_| !w.born));
            }
            had_of.push((had, was, ours, once));
        }
        // and what was read before anybody wrote it: a copy of it may have been put back
        let read = |f: &str, now: &String| t.first.get(f).is_some_and(|s| s.contains(now));
        // from a file that has it no more: a program may have made that one of somebody's file
        let taken = |now: &String| {
            let of = t.first.iter().filter(|(_, s)| s.contains(now));
            let has = |f: &String| self.tree.file(f).as_ref() == Some(now);
            let of: Vec<_> = of.map(|(f, _)| f).collect();
            !of.is_empty() && !of.into_iter().any(has)
        };
        let kept_before = self.kept_before("aside");
        let quiet_before = self.kept_before(QUIET);
        let mut out: Vec<Changed> = Vec::new();
        for ((w, at_end), (had, was, ours, once)) in wrote.iter().zip(&at_end).zip(had_of) {
            let file = w.file.clone();
            let at = self.tree.at(&file);
            let its = self.tree.size_and_time(&file);
            let its = its.map(|(z, t)| (z.to_string(), t.to_string()));
            let is = match std::fs::symlink_metadata(&at) {
                Ok(m) if m.is_file() && m.len() > TOO_BIG => {
                    its.as_ref().map(|(z, t)| trace::big_sum(z, t))
                }
                Ok(m) if m.is_file() => std::fs::read(&at).ok().map(|b| sum(&b)),
                _ => None,
            };
            let followed = followed.contains(&file);
            if ended && !followed && is.is_none() && !w.new && (unseen || w.lent) {
                let n = if had.ends_with(GONE) { TWICE } else { ONCE };
                let _ = std::fs::create_dir_all(self.state.join("output"))
                    .and_then(|()| std::fs::write(mark(&file), format!("{n}{GONE}")));
            }
            // a mark says "this is output": never of bytes that were somebody's this very round
            if let (true, false, Some(now)) = (ended, followed, &is) {
                // only what the test itself wrote last: a person may have saved it since
                let left = its.as_ref().is_some_and(|i| w.left.contains(i));
                // (a program may have made it a moment ago: then it counts as what a program left)
                let dim = unseen || w.lent;
                let whose = theirs.contains(now);
                let own = |copy| at_end.iter().any(|f| output(f, now, copy));
                let now = if (whose && !dim) || (read(&file, now) && !output(&file, now, true)) {
                    None
                } else if (left && !whose && !taken(now)) || own(false) {
                    Some(now.clone())
                } else if own(true) {
                    Some(format!("{TWICE}{now}")) // no more than it said: a copy is still needed
                } else if (left || dim) && is != was {
                    let n = if ours || once { TWICE } else { ONCE };
                    Some(format!("{n}{now}"))
                } else {
                    None
                };
                if let Some(now) = now.filter(|n| *n != had) {
                    // one that could not be written: it is told once more
                    let at = mark(&file);
                    let _ = std::fs::create_dir_all(self.state.join("output"))
                        .and_then(|()| std::fs::write(at, now));
                }
            }
            // by size and time only when nobody has the bytes: two files can have them the same
            let sum_of_it = w.sum();
            if is.is_some() && (is == was || (sum_of_it.is_none() && its == w.was)) {
                continue;
            }
            let kept = w.kept.as_ref().filter(|k| k.starts_with(dir)); // where the recorder writes
            if ours && !w.unsure {
                // most likely output, and nobody can know: nothing is said, and the copy stays a while
                if let (Some(kept), Some(was)) = (kept, &sum_of_it) {
                    let had = quiet_before.get(&aside_mark(&file, was));
                    if !had.is_some_and(|p| keep_on(p)) {
                        self.quiet(&file, kept, was);
                    }
                }
                continue;
            }
            // a name in between, for bytes that are looked after under the one they had
            if w.born && is.is_none() && was.as_ref().is_some_and(|w| before.contains(w)) {
                continue;
            }
            if out.iter().any(|c| c.file == file && c.was == was) {
                continue;
            }
            let mut one = Changed {
                file,
                followed,
                own: is.is_none() || w.left.iter().any(|l| its.as_ref() == Some(l)),
                aside: true,
                what: if is.is_some() { "changed" } else { "removed" },
                place: None,
                was: was.clone(),
            };
            if let (Some(kept), Some(was)) = (kept, sum_of_it) {
                let had = kept_before.get(&aside_mark(&one.file, &was)).cloned();
                // somebody may have written in it, or its time may be nearly over
                let whole = |p: &PathBuf| std::fs::read(p).is_ok_and(|b| sum(&b) == was);
                let had = had.filter(|p| whole(p) && keep_on(p));
                if had.is_some() && !followed {
                    continue; // these very bytes are kept, and were told
                }
                let place = had.or_else(|| self.aside(&one.file, kept, &was));
                one.aside = place.is_some();
                one.place = Some(place.unwrap_or_else(|| kept.clone()));
            }
            out.push(one);
        }
        out
    }

    /// Those of these files that git follows.
    fn followed(&self, files: &[String]) -> BTreeSet<String> {
        if files.is_empty() || !self.in_git() {
            return BTreeSet::new();
        }
        let of = |t: String| -> BTreeSet<String> { t.split('\0').map(str::to_owned).collect() };
        // a few are asked for by name, and many looked up in the list of all
        if files.len() <= 20 {
            let args = ["--literal-pathspecs", "ls-files", "-z", "--"];
            let args: Vec<&str> = args
                .into_iter()
                .chain(files.iter().map(String::as_str))
                .collect();
            if let Some(t) = self.git(&args) {
                return of(t);
            }
        }
        let all = self.git(&["ls-files", "-z"]).map(of).unwrap_or_default();
        files.iter().filter(|f| all.contains(*f)).cloned().collect()
    }

    /// What was put aside before, by [`aside_mark`].
    fn kept_before(&self, dir: &str) -> BTreeMap<String, PathBuf> {
        let all = std::fs::read_dir(self.state.join(dir));
        all.into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let (_, rest) = name.split_once('-')?;
                Some((format!("-{}-", rest.get(..25)?), e.path()))
            })
            .collect()
    }

    /// Move what the recorder kept of a file beside the record, for two weeks. Moved and not
    /// written again: a full disk is no reason to lose it. `None`: it is still where it was.
    fn aside(&self, file: &str, kept: &Path, was: &str) -> Option<PathBuf> {
        self.move_to("aside", file, kept, was)
    }

    /// The same without a word, for what is most likely output, in a place of its own.
    fn quiet(&self, file: &str, kept: &Path, was: &str) {
        self.move_to(QUIET, file, kept, was);
    }

    fn move_to(&self, dir: &str, file: &str, kept: &Path, was: &str) -> Option<PathBuf> {
        let dir = self.state.join(dir);
        let name = file.rsplit('/').next().unwrap_or(file);
        let name: String = name.chars().take(45).collect(); // 180 bytes at most, with ours under 255
        let mark = aside_mark(file, was);
        let to = dir.join(format!("{:x}{mark}{name}", now_ms()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::rename(kept, &to).ok().map(|()| to)
    }

    /// The salt the settings are summed with (tests only need it to compare).
    #[doc(hidden)]
    pub fn salt(&self) -> &str {
        &self.salt
    }
}

fn aside_mark(file: &str, was: &str) -> String {
    format!("-{}-{}-", &sum(file.as_bytes())[..8], &was[..16])
}

/// And no more than so many: each is a file in one folder.
const MOST_COPIES: usize = 20_000;

/// Where copies go that nobody is told of.
const QUIET: &str = "output-before";

/// What the recorder does not copy, and nobody reads each time.
const TOO_BIG: u64 = 256 * 1024 * 1024;

/// In place of a sum: it was there and was taken away.
const GONE: &str = "gone";

/// Before the sum in a mark under `output/`: another program left it, seen so once, and more often.
const ONCE: &str = "1 ";
const TWICE: &str = "2 ";

/// One round over a project: see [`Project::round`].
#[must_use = "a `reused` of it holds only after `end`"]
pub struct Round<'a> {
    project: &'a mut Project,
    /// What a green was used again for.
    used: Vec<(Item, Level)>,
    /// What was really run since the project was looked at.
    ran: Vec<(Level, Row)>,
    /// What [`Round::end`] gave back and nobody has run yet.
    due: Vec<Item>,
}

impl Round<'_> {
    /// Run this one, or use its last green again.
    pub fn one(
        &mut self,
        item: &Item,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Row, Error> {
        let (state, row) = self.project.one(item, opts, false, on)?;
        self.due.retain(|d| d != item);
        match state {
            State::Reused => self.used.push((item.clone(), opts.level)),
            _ => self.ran.push((opts.level, row.clone())),
        }
        let lost = self.project.lost.take();
        lost.map_or(Ok(row), |e| Err(Error::Ledger(e)))
    }

    /// Look at everything once more. What comes back had its green used again and may not have: a
    /// file was changed while the round went on. The caller runs these with [`Round::one`] and asks
    /// again, since they can change files too. Until nothing comes back, no `reused` of the round holds.
    #[must_use = "these were not run, and their green does not hold"]
    pub fn end(&mut self) -> Vec<Item> {
        self.project.settle(&mut self.ran);
        let used = std::mem::take(&mut self.used);
        if used.is_empty() {
            return self.due.clone();
        }
        self.project.look_again();
        for (item, level) in used {
            if self.project.ask(&item, level).is_ok_and(|a| a.reuse) {
                self.used.push((item, level));
            } else {
                self.due.push(item);
            }
        }
        self.due.clone()
    }
}

/// The two weeks of this copy begin again. Its name stays, since somebody may have been told it.
fn keep_on(p: &Path) -> bool {
    let now = std::time::SystemTime::now();
    let file = std::fs::OpenOptions::new().write(true).open(p);
    file.or_else(|_| std::fs::File::open(p)) // one that nobody may write to
        .is_ok_and(|f| f.set_modified(now).is_ok())
}

/// A file of the project that a test changed.
struct Changed {
    file: String,
    /// Git follows it: the test did not pass.
    followed: bool,
    /// What stands there now is what this very test left, also when others ran beside it.
    own: bool,
    /// Its first bytes were moved to where they stay; `false` = they are still in the round's folder.
    aside: bool,
    what: &'static str,
    /// Where they are; `None` = nobody has them.
    place: Option<PathBuf>,
    was: Option<String>,
}

impl Changed {
    fn said(&self) -> String {
        let what = self.what;
        let mut s = format!(
            "the test {what} this file of the project; it was left like that. What it held before "
        );
        match &self.place {
            Some(p) => {
                let _ = write!(s, "is in {}", p.display());
            }
            None => s.push_str("could not be kept"),
        }
        s
    }
}

/// A line for each, and one for all that are over three: a whole folder is not told file by file.
fn told(all: &[Changed]) -> Vec<String> {
    let mut out: Vec<String> = all
        .iter()
        .take(3)
        .map(|c| format!("{}: {}", c.file, c.said()))
        .collect();
    if let Some(more) = all.get(3..).filter(|m| !m.is_empty()) {
        let lost = more.iter().filter(|c| c.place.is_none()).count();
        let mut t = format!("{} more like these, kept in the same place", more.len());
        if lost > 0 {
            let _ = write!(t, "; {lost} of them could not be kept");
        }
        out.push(t);
    }
    out
}

fn say(on: &mut dyn FnMut(&Event), state: State, e: StateEvent) {
    on(&Event::State(Box::new(StateEvent {
        at: rfc3339_ms(now_ms()),
        state: state.code(),
        ..e
    })));
}

/// One file twice in one go would be two runs under one name in the record.
fn no_twins(items: &[Item]) -> Result<(), Error> {
    for (n, i) in items.iter().enumerate() {
        if items[..n]
            .iter()
            .any(|b| (&b.file, &b.runner) == (&i.file, &i.runner))
        {
            return Err(Error::Usage(format!("{} is named twice", i.file)));
        }
    }
    Ok(())
}

/// One that was said to run and has not ended.
struct Begun {
    go: String,
    base: StateEvent,
    by_record: bool,
}

/// The folder of one run. Its lock says to other rounds that the run goes on.
struct Place {
    dir: PathBuf,
    bad: Option<String>,
    _lock: Option<std::fs::File>,
}

impl Place {
    fn new(state: &Path, go: &str) -> Self {
        let dir = state.join("go").join(go);
        let held = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::File::create(dir.join("lock")))
            .and_then(|f| f.lock().map(|()| f));
        let bad = held.as_ref().err();
        Self {
            bad: bad.map(|e| format!("{}: {e}", dir.display())),
            dir,
            _lock: held.ok(),
        }
    }
}

/// What a program is started with, and where it says what it did.
#[derive(Clone)]
struct Ready {
    what: String,
    exe: PathBuf,
    args: Vec<OsString>,
    root: PathBuf,
    env: Vec<(OsString, OsString)>,
    timeout: Duration,
    tool: BTreeMap<String, String>,
    dir: PathBuf,
    trace: PathBuf,
    tap: PathBuf,
    /// Our recorder is in it.
    record: bool,
    /// [`Project::git_dirty`] before it began. `None`: it runs beside others, and who started it
    /// watches the project ([`lanes`]).
    before: Option<Option<BTreeMap<String, String>>>,
}

impl Ready {
    /// Start it and wait for it: how it ended, and the seconds.
    fn run(&self) -> Result<(GroupRun, f64), String> {
        let start = Instant::now();
        let run = run_with_timeout(
            self.exe.as_os_str(),
            &self.args,
            &self.root,
            &self.env,
            self.timeout,
        )
        .map_err(|e| format!("{}: {e}", self.what))?;
        Ok((run, start.elapsed().as_secs_f64()))
    }
}

/// What a row does not say and [`lanes`] has to know.
#[derive(Default)]
struct Hints {
    /// What was not what it had read any more when it ended.
    unsteady: BTreeSet<String>,
    /// How many of the last `fails` are of followed files that it changed.
    changed: usize,
    /// Those of them that are still as it left them.
    own: BTreeSet<String>,
    /// It did not keep to itself.
    strays: bool,
}

fn args(item: &Item, root: &Path, tap: &Path) -> Vec<OsString> {
    // one that begins with `-` is no option
    let file = match item.file.starts_with('-') {
        true => format!("./{}", item.file),
        false => item.file.clone(),
    };
    match &item.runner {
        Runner::Node => {
            let mut to = OsString::from("--test-reporter-destination=");
            to.push(tap);
            vec!["--test-reporter=tap".into(), to, file.into()]
        }
        Runner::Python => {
            let text = std::fs::read(root.join(&item.file)).unwrap_or_default();
            if String::from_utf8_lossy(&text).contains("__main__") {
                vec![file.into()]
            } else {
                vec!["-m".into(), "pytest".into(), "-q".into(), file.into()]
            }
        }
        Runner::Command(words) => words
            .iter()
            .skip(1)
            .map(|w| w.replace("{file}", &file).into())
            .collect(),
    }
}

/// What the exit, the counts and the cases that failed say together.
fn outcome(run: &GroupRun, cells: Option<Cells>, red: bool) -> (State, &'static str) {
    if run.timed_out {
        return (if red { State::Miss } else { State::NoRun }, "timed-out");
    }
    match (run.rc, cells) {
        _ if red => (State::Miss, "failed"),
        (None, _) if aib_sys::stop::asked() => (State::NoRun, "stopped"),
        (Some(0), Some(c)) if c.failed > 0 => (State::Miss, "failed"),
        (Some(0 | 5), Some(c)) if c.ran == c.skipped => (State::NoRun, "nothing-ran"),
        (Some(0), _) => (State::Bit, ""),
        _ => (State::Miss, "failed"),
    }
}

fn round(s: f64) -> f64 {
    (s * 1000.0).round() / 1000.0
}

fn tail(s: &str) -> String {
    let mut from = s.len().saturating_sub(OUTPUT_TAIL);
    while !s.is_char_boundary(from) {
        from += 1;
    }
    s[from..].to_owned()
}

/// `\\?\C:\x` is `C:\x` to every program a test starts.
fn plain(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC") => PathBuf::from(s),
        _ => p,
    }
}

/// A salt of this project's record: the sums of the settings say nothing to who has only them.
fn salt(state: &Path) -> Result<String, String> {
    let p = state.join("salt");
    if let Ok(s) = std::fs::read_to_string(&p) {
        if s.len() == 64 {
            return Ok(s);
        }
    }
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let here = std::ptr::from_ref(&t) as usize;
    let s = sum_of(&[
        &t.as_nanos().to_le_bytes(),
        &std::process::id().to_le_bytes(),
        &here.to_le_bytes(),
        std::env::temp_dir().to_string_lossy().as_bytes(),
    ]);
    std::fs::write(&p, &s).map_err(|e| format!("salt: {e}"))?;
    Ok(s)
}

/// The values of settings whose names say they are secret, to be taken out of what a test said.
struct Secrets(Vec<(String, String)>);

impl Secrets {
    fn here() -> Self {
        const WORDS: [&str; 10] = [
            "KEY", "TOKEN", "SECRET", "PASS", "AUTH", "CRED", "COOKIE", "PRIVATE", "DSN", "_URL",
        ];
        let mut all: Vec<(String, String)> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .filter(|(k, v)| {
                let k = k.to_uppercase();
                v.len() >= 6 && WORDS.iter().any(|w| k.contains(w))
            })
            .collect();
        all.sort_by_key(|(_, v)| std::cmp::Reverse(v.len())); // one may hold another
        Self(all)
    }

    fn out_of(&self, s: &str) -> String {
        let mut s = s.to_owned();
        for (k, v) in &self.0 {
            if s.contains(v.as_str()) {
                s = s.replace(v.as_str(), &format!("[{k}]"));
            }
        }
        s
    }
}

/// Is the process that wrote a trace, `last` at that time, still there? One with its number that
/// began later is another.
fn still_runs(pid: u32, last: Option<SystemTime>) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};
    let pid = sysinfo::Pid::from_u32(pid);
    let Ok(mut s) = System::new() else {
        return true; // not known: nothing is touched
    };
    s.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let last = last
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(u64::MAX, |d| d.as_secs() + 1);
    s.process(pid)
        .is_some_and(|p| p.start_time() <= last && p.status() != ProcessStatus::Zombie)
}

fn env_print(salt: &str) -> BTreeMap<String, String> {
    std::env::vars_os()
        .filter(|(k, _)| !BLANK.iter().any(|b| k == b))
        // Windows keeps the folder of each drive in names no program sees
        .filter(|(k, _)| !k.to_string_lossy().starts_with('='))
        .map(|(k, v)| {
            let k = k.to_string_lossy().into_owned();
            if DOORS.contains(&k.as_str()) {
                return (k, "there".into());
            }
            let h = sum_of(&[salt.as_bytes(), k.as_bytes(), v.as_encoded_bytes()]);
            (k, h[..16].to_owned())
        })
        .collect()
}

/// What a setting names: each file, and each thing in a folder (with `code` only the libraries the
/// system's loader can take there), by its size and time.
fn files_named(value: &std::ffi::OsStr, root: &Path, code: bool) -> String {
    let look = |p: &Path| {
        let m = std::fs::metadata(p).ok()?;
        let at = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("{} {} {}", p.display(), m.len(), at.as_nanos()))
    };
    let mut all = Vec::new();
    for p in std::env::split_paths(value) {
        let p = root.join(p);
        let own = !(code && p.is_dir());
        all.push(own.then(|| look(&p)).flatten().unwrap_or_default());
        let inside = std::fs::read_dir(&p).into_iter().flatten().flatten();
        let fits = |n: &OsString| {
            let n = n.to_string_lossy();
            !code || n.contains(".so") || n.contains(".dylib")
        };
        let mut inside: Vec<_> = inside
            .filter(|e| fits(&e.file_name()))
            .filter_map(|e| look(&e.path()))
            .collect();
        inside.sort();
        all.append(&mut inside);
    }
    sum(all.join("\n").as_bytes())
}

fn find_node(root: &Path) -> Result<Node, String> {
    let exe = node::program("node", root).ok_or("node is not here")?;
    let probe = [OsString::from("-e"), node::PROBE.into()];
    // from the project: some machines have another Node for each folder
    let env = [("NODE_OPTIONS".into(), OsString::new())];
    let r = run_with_timeout(exe.as_os_str(), &probe, root, &env, PROBE_WAIT)
        .map_err(|e| format!("node: {e}"))?;
    let v: serde_json::Map<String, serde_json::Value> = r
        .output
        .lines()
        .find_map(|l| serde_json::from_str(l).ok())
        .ok_or("node did not say its version")?;
    let mut facts: BTreeMap<String, String> =
        v.iter().map(|(k, x)| (k.clone(), x.to_string())).collect();
    let real = std::fs::canonicalize(&exe).map_err(|e| format!("node: {e}"))?;
    let size = std::fs::metadata(&real).map_or(0, |m| m.len());
    facts.insert("node-file".into(), format!("{} {size}", real.display()));
    for n in NAMES_FILES {
        let of = std::env::var_os(n).filter(|v| !v.is_empty());
        let code = n.starts_with("LD_") || n.starts_with("DYLD_");
        facts.extend(of.map(|v| (n.into(), files_named(&v, root, code))));
    }
    for f in READ_BY_ITSELF {
        // which names are there, and which ways of summing and sealing
        if let Ok(b) = std::fs::read(f) {
            facts.insert(f.into(), sum(&b));
        }
    }
    let offset_min = v
        .get("jan")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    Ok(Node {
        exe,
        facts,
        offset_min,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_nobody_knows_is_a_release() {
        assert_eq!(Level::parse("dev"), Level::Dev);
        for w in ["release", "", "Dev", "prod", "development"] {
            assert_eq!(Level::parse(w), Level::Release, "{w}");
        }
    }

    #[test]
    fn the_eight_add_up_and_the_exit_follows() {
        let of = |s: &[State], l| Summary::of(s, l);
        let s = of(&State::ALL, Level::Dev);
        assert_eq!(
            s.wait + s.reused + s.base + s.run + s.bit + s.miss + s.wrong + s.norun,
            s.total
        );
        assert_eq!(s.exit, 1);
        assert_eq!(of(&[State::Bit, State::Reused], Level::Dev).exit, 0);
        assert_eq!(of(&[State::Bit, State::NoRun], Level::Dev).exit, 4);
        assert_eq!(of(&[State::Bit, State::Wait], Level::Dev).exit, 4);
        assert_eq!(of(&[], Level::Dev).exit, 2);
        assert!(!of(&[State::Bit], Level::Dev).release_ok);
        assert!(of(&[State::Bit], Level::Release).release_ok);
        assert!(!of(&[State::Bit, State::Reused], Level::Release).release_ok);
        assert!(!of(&[], Level::Release).release_ok);
    }

    #[test]
    fn green_with_nothing_run_is_no_green() {
        let run = |rc| GroupRun {
            rc,
            timed_out: false,
            output: String::new(),
        };
        let c = |ran, failed, skipped| {
            Some(Cells {
                ran,
                failed,
                skipped,
            })
        };
        assert_eq!(outcome(&run(Some(0)), c(2, 0, 0), false).0, State::Bit);
        assert_eq!(outcome(&run(Some(0)), c(0, 0, 0), false).1, "nothing-ran");
        assert_eq!(outcome(&run(Some(0)), c(2, 0, 2), false).1, "nothing-ran");
        assert_eq!(
            outcome(&run(Some(0)), c(2, 1, 0), false).0,
            State::Miss,
            "exit 0 with a red case"
        );
        assert_eq!(outcome(&run(Some(1)), c(2, 0, 0), false).0, State::Miss);
        assert_eq!(outcome(&run(Some(0)), None, false).0, State::Bit);
        assert_eq!(
            outcome(&run(None), None, false).0,
            State::Miss,
            "killed from outside"
        );
        assert_eq!(
            outcome(&run(Some(5)), c(0, 0, 0), false).1,
            "nothing-ran",
            "pytest"
        );
        assert_eq!(
            outcome(&run(Some(0)), None, true).0,
            State::Miss,
            "a red case is red"
        );
        let late = GroupRun {
            timed_out: true,
            ..run(None)
        };
        assert_eq!(outcome(&late, None, true), (State::Miss, "timed-out"));
        assert_eq!(outcome(&late, None, false), (State::NoRun, "timed-out"));
    }
}
