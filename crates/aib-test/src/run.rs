//! Running: one item, or many in the order given.

use crate::decide::{decide, Answer, Now};
use crate::item::{self, Item, Runner};
use crate::ledger::{self, Cells, Fail, Ledger, Row};
use crate::print::{sum_of, Tree};
use crate::trace::{self, Trace, Wrote};
use crate::{node, Error};
use aib_ledger::envelope::rfc3339_ms;
use aib_sys::run_group::{run_with_timeout, GroupRun};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    /// How many files the green stands on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<usize>,
    /// When it really ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The end of what a red one printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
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
    /// Every item really ran at release level and passed.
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
            release_ok: level == Level::Release && total > 0 && n(State::Bit) == total,
            exit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    State(Box<StateEvent>),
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
/// them empty, so they cannot have read them either.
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
/// Files that say which packages are there.
const LOCKS: [&str; 6] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];
/// Kept of what a red one printed.
const OUTPUT_TAIL: usize = 8 * 1024;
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
    ledgers: BTreeMap<&'static str, Ledger>,
    count: u32,
}

impl Project {
    /// `state` is aib's own folder for test records; each project gets a folder in it.
    pub fn open(root: &Path, state: &Path) -> Result<Self, Error> {
        let root = std::fs::canonicalize(root)
            .map_err(|e| Error::Usage(format!("{}: {e}", root.display())))?;
        let root = plain(root);
        let name = sum_of(&[root.to_string_lossy().as_bytes()]);
        std::fs::create_dir_all(state)
            .map_err(|e| Error::Ledger(format!("{}: {e}", state.display())))?;
        let state = plain(std::fs::canonicalize(state).map_err(|e| Error::Ledger(e.to_string()))?);
        if state.starts_with(&root) {
            return Err(Error::Usage(
                "the record has to be outside the project".into(),
            ));
        }
        let state = state.join(&name[..16]);
        aib_ledger::ensure_dir(&state).map_err(Error::Ledger)?;
        let salt = salt(&state).map_err(Error::Ledger)?;
        let env = env_print(&salt);
        Ok(Self {
            tree: Tree::new(&root),
            state,
            salt,
            env,
            node: None,
            ledgers: BTreeMap::new(),
            count: 0,
        })
    }

    pub fn root(&self) -> &Path {
        self.tree.root()
    }

    /// What there is to run: the files named, or every test found. Starts nothing.
    pub fn list(&self, files: &[String]) -> Result<Vec<Item>, Error> {
        if files.is_empty() {
            return item::list(self.root());
        }
        files
            .iter()
            .map(|f| {
                let f = match Path::new(f).strip_prefix(self.root()) {
                    Ok(r) => r.to_string_lossy().into_owned(),
                    Err(_) => f.clone(),
                };
                Item::new(self.root(), &f, item::runner_for(self.root(), &f)?)
            })
            .collect()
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
            self.node = Some(find_node(self.tree.root(), &self.state));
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

    /// Would it be run, and why? Runs none of the project's tests.
    pub fn why(&mut self, item: &Item, level: Level) -> Result<Answer, Error> {
        if level == Level::Release {
            return Ok(Answer::run("release")); // `decide` is never asked for a release
        }
        let history = self.ledger(level)?.history(item);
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
        let mut states = vec![State::Wait; items.len()];
        let mut asked = BTreeSet::new();
        for i in items {
            if !asked.insert((i.file.as_str(), i.runner.word())) {
                return Err(Error::Usage(format!("{} is named twice", i.file)));
            }
        }
        let mut todo: Vec<usize> = (0..items.len()).collect();
        'all: while !todo.is_empty() {
            for n in std::mem::take(&mut todo) {
                if aib_sys::stop::asked() {
                    break 'all;
                }
                states[n] = self.one(&items[n], opts, on)?.0;
                if states[n] == State::Miss && opts.stop == Stop::FirstRed {
                    break 'all;
                }
            }
            self.tree.forget();
            for (n, i) in items.iter().enumerate() {
                if states[n] == State::Reused && !self.why(i, opts.level)?.reuse {
                    states[n] = State::Wait;
                    todo.push(n);
                }
            }
        }
        let sum = Summary::of(&states, opts.level);
        on(&Event::Summary(sum.clone()));
        Ok(sum)
    }

    /// Run one item, or use its last green again.
    pub fn run_one(
        &mut self,
        item: &Item,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Row, Error> {
        Ok(self.one(item, opts, on)?.1)
    }

    fn one(
        &mut self,
        item: &Item,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<(State, Row), Error> {
        let answer = if opts.fresh && opts.level == Level::Dev {
            Answer::run("fresh")
        } else {
            self.why(item, opts.level)?
        };
        let base = StateEvent {
            id: item.id.clone(),
            file: item.file.clone(),
            ..StateEvent::default()
        };
        let mut say = |state: State, e: StateEvent| {
            on(&Event::State(Box::new(StateEvent {
                at: rfc3339_ms(now_ms()),
                state: state.code(),
                ..e
            })));
        };
        self.count += 1;
        let go = format!("{:x}-{:x}-{}", now_ms(), std::process::id(), self.count);
        if let Some(from) = &answer.from {
            let mut row = ledger::line("row", item, opts.level, &go, now_ms());
            row.state = State::Reused.code().into();
            row.why = answer.why.into();
            row.of = from.go.clone();
            self.ledger(opts.level)?
                .append(row.clone())
                .map_err(Error::Ledger)?;
            say(
                State::Reused,
                StateEvent {
                    why: Some(answer.why.into()),
                    read: Some(from.seen.count()),
                    from: Some(from.at.clone()),
                    cells: from.cells,
                    ..base
                },
            );
            return Ok((State::Reused, row));
        }
        say(
            State::Wait,
            StateEvent {
                why: Some(answer.why.into()),
                detail: answer.detail.iter().map(|d| node::clean(d)).collect(),
                ..base.clone()
            },
        );
        let usual_s = {
            let h = self.ledger(opts.level)?.history(item);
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
        self.ledger(opts.level)?
            .append(ledger::line("run", item, opts.level, &go, now_ms()))
            .map_err(Error::Ledger)?;
        say(
            State::Run,
            StateEvent {
                usual_s,
                ..base.clone()
            },
        );
        let (state, row, output) = self.really(item, opts, &go);
        self.tree.forget();
        self.ledger(opts.level)?
            .append(row.clone())
            .map_err(Error::Ledger)?;
        say(
            state,
            StateEvent {
                why: (!row.why.is_empty()).then(|| row.why.clone()),
                detail: row.cannot.clone(),
                seconds: Some(row.secs),
                cells: row.cells,
                fails: row.fails.clone(),
                output,
                ..base
            },
        );
        Ok((state, row))
    }

    /// Start it, wait for it, and say what came of it.
    fn really(&mut self, item: &Item, opts: &Opts, go: &str) -> (State, Row, Option<String>) {
        let mut row = ledger::line("row", item, opts.level, go, now_ms());
        let dir = self.state.join("go").join(go);
        let done = self.really_in(item, opts, &dir, &mut row);
        let _ = std::fs::remove_dir_all(&dir); // ours; one left behind is only room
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
        (state, row, output)
    }

    fn really_in(
        &mut self,
        item: &Item,
        opts: &Opts,
        dir: &Path,
        row: &mut Row,
    ) -> Result<(State, Option<String>), String> {
        let root = self.tree.root().to_path_buf();
        let (exe, tool, _) = self.tool(&item.runner)?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let (trace, tap) = (dir.join("trace.jsonl"), dir.join("report.tap"));
        let record = opts.level == Level::Dev && item.runner == Runner::Node;
        let mut env: Vec<(OsString, OsString)> = BLANK
            .iter()
            .filter(|n| std::env::var_os(n).is_some())
            .map(|n| ((*n).into(), OsString::new()))
            .collect();
        if record {
            let hook = self.hook()?;
            std::fs::write(&trace, "").map_err(|e| format!("trace: {e}"))?;
            let flag = node::require_flag(&hook);
            let mut all = std::env::var("NODE_OPTIONS").unwrap_or_default();
            if !all.is_empty() {
                all.push(' ');
            }
            all.push_str(&flag);
            env.push(("NODE_OPTIONS".into(), all.into()));
            env.push(("AIB_TEST_HOOK".into(), flag.into()));
            env.push(("AIB_TEST_TRACE".into(), trace.clone().into()));
            env.push(("AIB_TEST_KEEP".into(), dir.into()));
            env.push(("AIB_TEST_ROOT".into(), root.clone().into()));
        }
        let before = self.git_dirty();
        let start = Instant::now();
        let run = run_with_timeout(
            exe.as_os_str(),
            &args(item, &root, &tap),
            &root,
            &env,
            opts.timeout,
        )
        .map_err(|e| format!("{}: {e}", item.runner.word()))?;
        row.secs = round(start.elapsed().as_secs_f64());
        row.tool = tool;
        row.env.clone_from(&self.env);
        self.tree.forget();
        let mut t = if record {
            trace::read(
                &std::fs::read_to_string(&trace).unwrap_or_default(),
                &self.tree,
            )
        } else {
            Trace {
                cannot: BTreeSet::from(["no-recorder".to_owned()]),
                ..Trace::default()
            }
        };
        if record && trace::first_change(&t.seen, &self.tree).is_some() {
            t.cannot.insert("changed-while-running".into());
        }
        let report = (item.runner == Runner::Node)
            .then(|| node::report(&std::fs::read_to_string(&tap).unwrap_or_default(), &root))
            .flatten();
        let (cells, fails) = report.map_or((None, Vec::new()), |(c, f)| (Some(c), f));
        (row.cells, row.fails) = (cells, fails);
        let changed = self.put_back(&t.wrote, dir)?;
        row.cannot = t.cannot.into_iter().map(|c| node::clean(&c)).collect();
        row.seen = t.seen;
        let (state, why) = outcome(&run, cells);
        let state = if !changed.is_empty() && state != State::NoRun {
            row.why = "changed-project".into();
            row.fails.extend(changed.iter().map(|f| Fail {
                name: item.file.clone(),
                file: Some(f.clone()),
                message: Some("the test changed this file of the project; it was put back".into()),
                ..Fail::default()
            }));
            State::Miss
        } else {
            row.why = why.into();
            state
        };
        // what a program we cannot see into did to the project
        let blind = row
            .cannot
            .iter()
            .any(|c| c == "no-recorder" || c.starts_with("program:"));
        if blind && state == State::Bit && self.git_dirty() != before {
            row.why = "tree-changed".into();
            return Ok((State::NoRun, Some(tail(&run.output))));
        }
        let output = (state != State::Bit).then(|| tail(&run.output));
        Ok((state, output))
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

    /// The tracked files that are not as committed; `None` where git does not say.
    fn git_dirty(&self) -> Option<String> {
        if !self.root().ancestors().any(|d| d.join(".git").exists()) {
            return None;
        }
        self.git(&["status", "--porcelain=v1", "-z", "-uno"])
    }

    /// A test that changed a tracked file did not pass, and the file is put back as the recorder
    /// found it. What it had become is kept beside the record: somebody may have been at work on
    /// that very file. A file git does not follow is left as it is.
    fn put_back(&self, wrote: &[Wrote], dir: &Path) -> Result<Vec<String>, String> {
        let mut first: BTreeMap<&str, &Path> = BTreeMap::new();
        for w in wrote {
            first.entry(&w.file).or_insert(&w.kept);
        }
        let mut out = Vec::new();
        for (file, kept) in first {
            let at = self.tree.at(file);
            if !kept.starts_with(dir) {
                continue; // not a place the recorder writes to
            }
            let was = std::fs::read(kept).map_err(|e| format!("kept bytes of {file}: {e}"))?;
            let is = std::fs::read(&at).ok();
            if is.as_ref() == Some(&was) {
                continue;
            }
            if self
                .git(&["ls-files", "--error-unmatch", "--", file])
                .is_none()
            {
                continue;
            }
            if let Some(is) = is {
                let aside = self.state.join("aside");
                let name = format!("{}-{}", now_ms(), file.replace('/', "_"));
                std::fs::create_dir_all(&aside)
                    .and_then(|()| std::fs::write(aside.join(name), is))
                    .map_err(|e| format!("keep {file}: {e}"))?;
            }
            std::fs::copy(kept, &at).map_err(|e| format!("put {file} back: {e}"))?;
            out.push(file.to_owned());
        }
        Ok(out)
    }

    /// The salt the settings are summed with (tests only need it to compare).
    #[doc(hidden)]
    pub fn salt(&self) -> &str {
        &self.salt
    }
}

fn args(item: &Item, root: &Path, tap: &Path) -> Vec<OsString> {
    match &item.runner {
        Runner::Node => {
            let mut to = OsString::from("--test-reporter-destination=");
            to.push(tap);
            vec!["--test-reporter=tap".into(), to, item.file.clone().into()]
        }
        Runner::Python => {
            let text = std::fs::read(root.join(&item.file)).unwrap_or_default();
            if String::from_utf8_lossy(&text).contains("__main__") {
                vec![item.file.clone().into()]
            } else {
                vec![
                    "-m".into(),
                    "pytest".into(),
                    "-q".into(),
                    item.file.clone().into(),
                ]
            }
        }
        Runner::Command(words) => words
            .iter()
            .skip(1)
            .map(|w| w.replace("{file}", &item.file).into())
            .collect(),
    }
}

/// What the exit and the counts say together.
fn outcome(run: &GroupRun, cells: Option<Cells>) -> (State, &'static str) {
    if run.timed_out {
        return (State::NoRun, "timed-out");
    }
    match (run.rc, cells) {
        (None, _) if aib_sys::stop::asked() => (State::NoRun, "stopped"),
        (Some(0), Some(c)) if c.failed > 0 => (State::Miss, "failed"),
        (Some(0), Some(c)) if c.ran == 0 || c.ran == c.skipped => (State::NoRun, "nothing-ran"),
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

fn env_print(salt: &str) -> BTreeMap<String, String> {
    std::env::vars_os()
        .filter(|(k, _)| !BLANK.iter().any(|b| k == b))
        .map(|(k, v)| {
            let k = k.to_string_lossy().into_owned();
            let h = sum_of(&[salt.as_bytes(), k.as_bytes(), v.as_encoded_bytes()]);
            (k, h[..16].to_owned())
        })
        .collect()
}

fn find_node(root: &Path, cwd: &Path) -> Result<Node, String> {
    let exe = node::program("node", root).ok_or("node is not here")?;
    let probe = [OsString::from("-e"), node::PROBE.into()];
    // not in the project: nothing of it is loaded for this
    let env = [("NODE_OPTIONS".into(), OsString::new())];
    let r = run_with_timeout(exe.as_os_str(), &probe, cwd, &env, PROBE_WAIT)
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
        assert_eq!(outcome(&run(Some(0)), c(2, 0, 0)).0, State::Bit);
        assert_eq!(outcome(&run(Some(0)), c(0, 0, 0)).1, "nothing-ran");
        assert_eq!(outcome(&run(Some(0)), c(2, 0, 2)).1, "nothing-ran");
        assert_eq!(
            outcome(&run(Some(0)), c(2, 1, 0)).0,
            State::Miss,
            "exit 0 with a red case"
        );
        assert_eq!(outcome(&run(Some(1)), c(2, 0, 0)).0, State::Miss);
        assert_eq!(outcome(&run(Some(0)), None).0, State::Bit);
        assert_eq!(
            outcome(&run(None), None).0,
            State::Miss,
            "killed from outside"
        );
    }
}
