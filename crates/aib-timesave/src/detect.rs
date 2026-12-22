//! What a folder is, and how its own files say it is checked, built and looked at
//! (DESIGN-five-for-users-1222-r3 §5).
//!
//! **Only reading.** Nothing is started, nothing is written, no link is followed out of the
//! folder, and a file over [`READ_MAX`] is not read. Every kind that is there is said, none is
//! picked for the others. An answer is one of three: known, half known (and what is missing), or
//! nothing known. Saying the wrong thing is worse than saying "not known".

use crate::item::{Item, What};
use crate::shell::{commands, hides_end, own_file, Project};
use aib_timesave_api::Need;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const READ_MAX: u64 = 2 << 20;
/// Folders looked in, the project's own and all below it.
const DIRS_MAX: usize = 5_000;
/// The same, for the test files of one part.
const TEST_DIRS_MAX: usize = 1_000;
/// Folders of a project's tests that hold projects to test with, not parts of it.
const MATERIAL: &[&str] = &["fixtures", "__fixtures__", "testdata", "test-fixtures"];
/// Entries of one folder that are looked at.
const ENTRIES_MAX: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Node,
    Php,
    WordPress,
    Python,
    Rust,
    Go,
    Flutter,
    Android,
    Gradle,
    Apple,
    Static,
    /// A kind that is known to be one and cannot be checked here (Maven, .NET, Swift, …).
    Other,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Node => "node",
            Kind::Php => "php",
            Kind::WordPress => "wordpress",
            Kind::Python => "python",
            Kind::Rust => "rust",
            Kind::Go => "go",
            Kind::Flutter => "flutter",
            Kind::Android => "android",
            Kind::Gradle => "gradle",
            Kind::Apple => "apple",
            Kind::Static => "static",
            Kind::Other => "other",
        }
    }
    /// A name people know it by; the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Node => "Node.js (JavaScript / TypeScript)",
            Kind::Php => "PHP",
            Kind::WordPress => "WordPress",
            Kind::Python => "Python",
            Kind::Rust => "Rust",
            Kind::Go => "Go",
            Kind::Flutter => "Flutter",
            Kind::Android => "Android",
            Kind::Gradle => "Java / Kotlin (Gradle)",
            Kind::Apple => "iPhone / Mac (Xcode)",
            Kind::Static => "HTML",
            Kind::Other => "?",
        }
    }
}

/// What a check is for; a lower one is over before a higher one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Job {
    Types,
    Build,
    Test,
}

impl Job {
    pub fn word(self) -> &'static str {
        match self {
            Job::Types => "types",
            Job::Build => "build",
            Job::Test => "test",
        }
    }
    pub fn stage(self) -> u32 {
        match self {
            Job::Types => 0,
            Job::Build => 1,
            Job::Test => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub job: Job,
    pub argv: Vec<String>,
    /// The project's own line behind it (a `package.json` script), word for word: what is shown
    /// before it runs for the first time.
    pub script: Option<String>,
    /// Lines the tool runs before and after it by itself: `pretest: …`.
    pub around: Vec<String>,
    /// The line of it that may end well though a part of it did not (`test: jest || true`).
    pub hidden: Option<String>,
}

/// Something that is not there; a fixed word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    /// No test is set up: the time-saving plugins have nothing to help with there.
    Tests,
    /// There are test files, and no command of the project runs them.
    Unwired,
    /// The same, and the project has a test command by another name (`test:e2e`).
    Elsewhere,
    /// Its test command cannot find some of its test files.
    Unreached,
    /// It has tests and no command for them, and the command of the project above may run them.
    Above,
    /// Its test command stays and watches: it would never end.
    Watches,
    /// Its type check goes over several parts (`references`) and has no command of its own.
    TypeParts,
    /// Xcode wants a scheme's name.
    Scheme,
    /// The marker file is there and does not read.
    Unread,
    /// This version cannot check this kind.
    Kind,
}

impl Lack {
    pub fn word(self) -> &'static str {
        match self {
            Lack::Tests => "no-tests",
            Lack::Unwired => "tests-not-wired",
            Lack::Elsewhere => "tests-elsewhere",
            Lack::Unreached => "tests-not-reached",
            Lack::Above => "tests-above",
            Lack::Watches => "test-watches",
            Lack::TypeParts => "types-in-parts",
            Lack::Scheme => "no-scheme",
            Lack::Unread => "marker-unread",
            Lack::Kind => "kind-not-checked",
        }
    }
}

/// A setting of the project's own tools that would make them quicker. Only said: nothing here
/// changes a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tip {
    /// `"incremental": true` in tsconfig.json.
    TscIncremental,
    /// `"skipLibCheck": true`; type errors inside packages are no longer said.
    TscSkipLib,
    /// `eslint --cache`.
    EslintCache,
}

impl Tip {
    pub fn word(self) -> &'static str {
        match self {
            Tip::TscIncremental => "tsc-incremental",
            Tip::TscSkipLib => "tsc-skip-lib",
            Tip::EslintCache => "eslint-cache",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its folder, relative with `/`; empty = the project's own.
    pub dir: String,
    pub kind: Kind,
    /// The files that say so.
    pub marks: Vec<String>,
    pub checks: Vec<Check>,
    pub lacks: Vec<Lack>,
    pub tips: Vec<Tip>,
    /// Folders of installed packages the checks need, below `dir`.
    pub wants: Vec<String>,
    /// How it is looked at, as the project says (shown, never started here).
    pub preview: Option<String>,
    /// A part below another of its kind that has tests: having none itself is said, and is not
    /// one more thing that did not run.
    pub part: bool,
    /// Checks the project has and that are not run here (`lint`, `test:e2e`).
    pub others: Vec<String>,
    /// Test files its command cannot find.
    pub unreached: Vec<String>,
    /// It holds others as its parts (a workspace): its own folder need not be tested.
    holds: bool,
    /// Not every folder was looked through for its tests.
    cut: bool,
}

/// What was seen in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub found: Vec<Found>,
    /// Not all of it was looked at (too many folders, or one that does not open): there may be
    /// more.
    pub cut: bool,
    /// Folders passed over: they hold projects to test with, or a link to them leads to a project
    /// outside this one.
    pub over: Vec<String>,
    /// Parts with something to build and no tests whose checks the project above runs.
    bare: Vec<String>,
    /// Every settings file that was there, relative with `/`: see [`sum`].
    loaded: Vec<String>,
}

impl Found {
    pub fn known(&self) -> bool {
        self.lacks.is_empty()
    }
    /// A name people know it by.
    pub fn name(&self) -> String {
        match self.kind {
            Kind::Other => self.marks.join(", "),
            k => k.name().to_owned(),
        }
    }
    fn new(dir: &str, kind: Kind, marks: Vec<String>) -> Found {
        Found {
            dir: dir.to_owned(),
            kind,
            marks,
            checks: Vec::new(),
            lacks: Vec::new(),
            tips: Vec::new(),
            wants: Vec::new(),
            preview: None,
            part: false,
            others: Vec::new(),
            unreached: Vec::new(),
            holds: false,
            cut: false,
        }
    }
    fn tested(&self) -> bool {
        self.checks.iter().any(|c| c.job == Job::Test)
    }
}

struct Dir {
    path: PathBuf,
    names: BTreeSet<String>,
    cut: bool,
}

impl Dir {
    fn read(path: &Path) -> Dir {
        let mut d = Dir {
            path: path.to_path_buf(),
            names: BTreeSet::new(),
            cut: false,
        };
        let Ok(all) = std::fs::read_dir(path) else {
            d.cut = true;
            return d;
        };
        for (n, e) in all.enumerate() {
            match e.map(|e| e.file_name().into_string()) {
                Ok(Ok(name)) if n < ENTRIES_MAX => {
                    d.names.insert(name);
                }
                // too many, one that does not read, or a name that is no text
                _ => d.cut = true,
            }
        }
        d
    }
    /// A plain file of this folder itself, never a link.
    fn has(&self, name: &str) -> bool {
        self.names.contains(name) && plain(&self.path.join(name))
    }
    fn has_dir(&self, name: &str) -> bool {
        self.names.contains(name)
            && self
                .path
                .join(name)
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir())
    }
    fn first(&self, names: &[&str]) -> Option<String> {
        names.iter().find(|n| self.has(n)).map(|n| (*n).to_owned())
    }
    fn ending(&self, end: &str) -> Vec<&String> {
        self.names.iter().filter(|n| n.ends_with(end)).collect()
    }
    fn text(&self, name: &str) -> Option<String> {
        read(&self.path.join(name))
    }
    fn has_file(dir: &Path, name: &str) -> bool {
        plain(&dir.join(name))
    }
    /// A file by the way a line names it.
    fn own(&self, name: &str) -> Option<String> {
        read(&own_file(&self.path, name)?)
    }
}

fn plain(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_file())
}

/// A plain file's text, when it is not too long.
fn read(p: &Path) -> Option<String> {
    let m = p.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > READ_MAX {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

fn check(job: Job, words: &[&str]) -> Check {
    Check {
        job,
        argv: argv(words),
        script: None,
        around: Vec::new(),
        hidden: None,
    }
}

fn below(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_owned()
    } else {
        format!("{rel}/{name}")
    }
}

/// Everything `root` holds, the project's own folder first.
pub fn detect(root: &Path) -> Seen {
    let mut out = Seen {
        found: Vec::new(),
        cut: false,
        over: Vec::new(),
        bare: Vec::new(),
        loaded: Vec::new(),
    };
    // what each found one says of what lies below it, by its place in `out.found`
    let mut below_it: Vec<Below> = Vec::new();
    let mut at = std::collections::VecDeque::from([(root.to_path_buf(), String::new())]);
    let mut seen = 0;
    while let Some((path, rel)) = at.pop_front() {
        seen += 1;
        if seen > DIRS_MAX {
            out.cut = true;
            break;
        }
        let d = Dir::read(&path);
        out.cut |= d.cut;
        load(&mut out.loaded, &d, &rel);
        for mut f in here(&d, &rel) {
            let mut hide = false;
            out.cut |= f.cut;
            let builds = !f.checks.is_empty();
            for (o, b) in out.found.iter_mut().zip(&below_it) {
                let Some(inner) = inside(&rel, &o.dir) else {
                    continue;
                };
                f.part |= f.kind == o.kind && o.tested();
                hide |= b.covers(o, inner, &mut f, &d);
            }
            if hide && builds && f.lacks.contains(&Lack::Tests) {
                out.bare.push(rel.clone());
            }
            if !hide {
                below_it.push(Below::of(&d, &f));
                out.found.push(f);
            }
        }
        // tests in Python and nothing that says how they are run
        let loose = |n: &&String| {
            (n.starts_with("test_") && n.ends_with(".py") || n.ends_with("_test.py")) && d.has(n)
        };
        let kept =
            |f: &Found| f.kind == Kind::Python && (f.dir == rel || inside(&rel, &f.dir).is_some());
        if let Some(n) = d.names.iter().find(loose) {
            if !out.found.iter().any(kept) {
                let mut f = Found::new(&rel, Kind::Python, vec![n.clone()]);
                f.lacks.push(Lack::Unwired);
                below_it.push(Below::nothing());
                out.found.push(f);
            }
        }
        let site = d.has_dir("wp-content");
        if site {
            for f in site_parts(&d, &rel, &mut out) {
                // the site as a whole is not without tests
                for site in out.found.iter_mut().filter(|o| o.dir == rel) {
                    site.lacks.retain(|l| *l != Lack::Tests);
                }
                below_it.push(Below::nothing());
                out.found.push(f);
            }
        }
        for n in &d.names {
            if n.starts_with('.') {
                continue;
            }
            if crate::tree::not_source(n) {
                // `packages/build` is a part when the project names it one
                let way = below(&rel, n);
                let one = path.join(n).join("package.json").is_file()
                    && out.found.iter().zip(&below_it).any(|(o, b)| {
                        let inner = if o.dir.is_empty() {
                            Some(way.as_str())
                        } else {
                            inside(&way, &o.dir)
                        };
                        inner.is_some_and(|i| b.names(i))
                    });
                if !one || n == "node_modules" {
                    continue;
                }
            }
            if !d.has_dir(n) {
                if leads_to_a_project(root, &path.join(n)) {
                    out.over.push(below(&rel, n));
                }
                continue;
            }
            // WordPress itself, and what `site_parts` looked at
            if site && n.starts_with("wp-") {
                continue;
            }
            let rel = below(&rel, n);
            if MATERIAL.contains(&n.as_str()) {
                out.over.push(rel);
                continue;
            }
            at.push_back((path.join(n), rel));
        }
    }
    out
}

fn load(loaded: &mut Vec<String>, d: &Dir, rel: &str) {
    let settings = d.names.iter().filter(|n| is_settings(n));
    loaded.extend(settings.map(|n| below(rel, n)));
    // cargo and yarn look for theirs in every folder above the one they start in
    let there = |n: &&&str| {
        let first = n.split('/').next().unwrap_or("");
        d.names.contains(first) && d.path.join(n).symlink_metadata().is_ok()
    };
    loaded.extend(LOADED_BELOW.iter().filter(there).map(|n| below(rel, n)));
}

/// A link to a folder outside `root` that holds a project: nobody looks into it, and that is said.
fn leads_to_a_project(root: &Path, p: &Path) -> bool {
    let link = p.symlink_metadata().is_ok_and(|m| m.is_symlink());
    if !link || !p.is_dir() {
        return false;
    }
    let inside = |r: PathBuf| p.canonicalize().is_ok_and(|p| p.starts_with(r));
    let marks = [
        "package.json",
        "composer.json",
        "pyproject.toml",
        "setup.py",
        "Cargo.toml",
        "go.mod",
        "pubspec.yaml",
    ];
    !root.canonicalize().is_ok_and(inside) && marks.iter().any(|m| p.join(m).is_file())
}

/// The way from `dir` down to `rel`, when `rel` is below it.
fn inside<'a>(rel: &'a str, dir: &str) -> Option<&'a str> {
    if dir.is_empty() {
        return (!rel.is_empty()).then_some(rel);
    }
    rel.strip_prefix(dir)?.strip_prefix('/')
}

/// A WordPress site's own plugins and themes: those with tests are parts of their own. The others
/// are somebody else's as a rule, and nobody checks them here.
fn site_parts(d: &Dir, rel: &str, out: &mut Seen) -> Vec<Found> {
    let mut parts = Vec::new();
    for kind in ["plugins", "themes", "mu-plugins"] {
        let path = d.path.join("wp-content").join(kind);
        if !path.is_dir() {
            continue;
        }
        let area = Dir::read(&path);
        out.cut |= area.cut;
        for n in area.names.iter().filter(|n| area.has_dir(n)) {
            let one = Dir::read(&area.path.join(n));
            let rel = below(rel, &format!("wp-content/{kind}/{n}"));
            out.cut |= one.cut;
            load(&mut out.loaded, &one, &rel);
            let mine = |f: &Found| f.tested() || f.lacks.contains(&Lack::Unwired);
            parts.extend(here(&one, &rel).into_iter().filter(mine));
        }
    }
    parts
}

/// What a project says, in its own words, of the folders below it.
struct Below {
    parts: Parts,
    /// Its `android/` and `ios/` are made from it (React Native, Flutter, …).
    native: bool,
    /// Scripts that its test, build and type lines run in every part (`turbo test`,
    /// `npm test -ws`).
    goes_over: Vec<String>,
    /// Its test line may run tests of a part that has no script for them.
    runs_below: bool,
}

/// Which folders below a project belong to it.
enum Parts {
    None,
    /// Everything below: Xcode's.
    All,
    /// Gradle: what its settings file says, when it has one.
    Gradle(Option<String>),
    /// Those these patterns name (`packages/*`), and those left out of them (`!…`).
    Named(Vec<String>, Vec<String>),
    /// Cargo: the same, and any crate it names by its path.
    Cargo(Vec<String>, Vec<String>, String),
}

impl Below {
    fn nothing() -> Below {
        Below {
            parts: Parts::None,
            native: false,
            goes_over: Vec::new(),
            runs_below: false,
        }
    }

    fn of(d: &Dir, f: &Found) -> Below {
        let mut b = Below::nothing();
        match f.kind {
            Kind::Gradle | Kind::Android => {
                let file = d.first(&["settings.gradle", "settings.gradle.kts"]);
                b.parts = Parts::Gradle(file.and_then(|n| d.text(&n)));
            }
            Kind::Apple | Kind::Other => b.parts = Parts::All,
            Kind::Flutter => b.native = true,
            Kind::Rust => {
                let t = d.text("Cargo.toml").unwrap_or_default();
                if t.lines().any(|l| l.trim_start().starts_with("[workspace")) {
                    b.parts =
                        Parts::Cargo(quoted_list(&t, "members"), quoted_list(&t, "exclude"), t);
                }
            }
            Kind::Node => {
                let p = object(d, "package.json").unwrap_or_default();
                let made = [
                    "react-native",
                    "expo",
                    "@capacitor/core",
                    "cordova-android",
                    "cordova-ios",
                    "@nativescript/core",
                ];
                b.native = made.iter().any(|n| dep(&p, n));
                for c in &f.checks {
                    let line = expand(&p, c.script.as_deref().unwrap_or(""));
                    b.goes_over.extend(over_all(&line));
                    b.runs_below |= c.job == Job::Test && may_run_below(&line);
                }
                let yaml = d.text("pnpm-workspace.yaml");
                let (named, out) = workspaces(&p, yaml.as_deref());
                b.parts = Parts::Named(named, out);
            }
            _ => {}
        }
        b
    }

    /// Does it name the folder `inner` as a part of it?
    fn names(&self, inner: &str) -> bool {
        let any = |l: &[String]| l.iter().any(|p| fits(p.trim_start_matches('!'), inner));
        matches!(&self.parts, Parts::Named(named, out) if any(named) && !any(out))
    }

    /// Is `f`, at `inner` below the project `o` and in the folder `d`, no part of its own? What
    /// `o`'s own commands do for it is taken out of its list.
    fn covers(&self, o: &Found, inner: &str, f: &mut Found, d: &Dir) -> bool {
        // HTML in a project of another kind is that project's
        if f.kind == Kind::Static {
            return true;
        }
        let first = inner.split('/').next().unwrap_or("");
        let app = matches!(
            f.kind,
            Kind::Android | Kind::Gradle | Kind::Apple | Kind::Other
        );
        if self.native && app && matches!(first, "android" | "ios" | "macos" | "windows" | "linux")
        {
            return true;
        }
        let same = f.kind == o.kind
            || matches!(
                (f.kind, o.kind),
                (Kind::Gradle, Kind::Android)
                    | (Kind::Android, Kind::Gradle)
                    | (Kind::Php, Kind::WordPress)
                    | (Kind::Other, Kind::Apple)
            );
        if !same {
            return false;
        }
        if self.runs_below && f.kind == Kind::Node {
            let l = f.lacks.iter_mut().filter(|l| **l == Lack::Unwired);
            l.for_each(|l| *l = Lack::Above);
        }
        let any = |l: &[String]| l.iter().any(|p| fits(p.trim_start_matches('!'), inner));
        match &self.parts {
            Parts::None => false,
            Parts::All => true,
            Parts::Gradle(settings) => {
                // one with settings of its own is a build of its own
                let own = d.first(&["settings.gradle", "settings.gradle.kts"]);
                if own.is_some() {
                    return false;
                }
                let tests = d.path.join("src/test").is_dir();
                if !tests || settings.as_ref().is_none_or(|t| names(t, inner)) {
                    return true;
                }
                // no build names it: its tests are nobody's
                f.checks.clear();
                f.lacks = vec![Lack::Unwired];
                false
            }
            Parts::Named(named, out) => {
                if !any(named) || any(out) {
                    return false;
                }
                // only what the bigger one's command runs by its very name
                let over = |n: &str| self.goes_over.iter().any(|o| o == n);
                f.checks.retain(|c| match c.argv.as_slice() {
                    [_, run, n] if run == "run" => !over(n),
                    // a part with no script of that name is gone past
                    _ => true,
                });
                f.others.retain(|n| !over(n));
                // what it goes past: a part with tests and no line for them, and other checks
                let missed = |l: &Lack| *l != Lack::Tests || !f.part;
                f.checks.is_empty() && f.others.is_empty() && !f.lacks.iter().any(missed)
            }
            Parts::Cargo(named, out, text) => {
                !any(out) && (any(named) || text.contains(&format!("path = \"{inner}\"")))
            }
        }
    }
}

/// The words of a command from its tool on: `pnpm exec turbo test` is `turbo test`.
fn from_tool<'a, 'b>(w: &'a [&'b str]) -> &'a [&'b str] {
    let tools = [
        "turbo", "nx", "lerna", "wsrun", "moon", "vitest", "jest", "ava",
    ];
    let before = [
        "npx", "bunx", "pnpm", "yarn", "npm", "bun", "exec", "dlx", "x", "--",
    ];
    let n = w.iter().take_while(|x| before.contains(x)).count();
    if w.get(n).is_some_and(|t| tools.contains(t)) {
        &w[n..]
    } else {
        w
    }
}

/// The scripts this line runs in every part of the project. One that picks some of the parts
/// (`turbo test --filter=web`) goes over none.
fn over_all(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in commands(line) {
        let w = from_tool(&w);
        let keeps = matches!(w[0], "npm" | "pnpm" | "yarn" | "bun");
        let all = keeps && w.iter().any(|x| ALL_PARTS.contains(x));
        if !all && !matches!(w[0], "turbo" | "nx" | "lerna" | "wsrun" | "moon") {
            continue;
        }
        let picks = |x: &&str| {
            let name = x.split('=').next().unwrap_or(x);
            PICKS.contains(&name) || x.starts_with('[')
        };
        let one = w[0] == "nx" && !w.contains(&"run-many");
        if one || w.iter().any(picks) {
            continue;
        }
        let words = w[1..].iter().take_while(|x| **x != "--");
        for x in words {
            let x = match x.split_once('=') {
                Some(("--target" | "--targets", x)) => x,
                _ if x.starts_with('-') => continue,
                _ => x,
            };
            let x = x
                .split(',')
                .map(|x| if matches!(x, "t" | "tst") { "test" } else { x });
            out.extend(x.map(str::to_owned));
        }
    }
    out
}

/// Flags of npm, pnpm, yarn and bun that mean every part.
const ALL_PARTS: &[&str] = &["-ws", "--workspaces", "-r", "--recursive", "foreach"];
/// Flags that mean some of them.
const PICKS: &[&str] = &[
    "--filter",
    "-F",
    "--scope",
    "-p",
    "--project",
    "--projects",
    "--exclude",
    "--ignore",
    "--since",
    "--affected",
    "-w",
    "--workspace",
    "--include",
    "--from",
];

/// May this test line run tests in folders below that have no script for them? nx knows its parts
/// by other files; one runner over the whole folder finds the test files itself.
fn may_run_below(line: &str) -> bool {
    commands(line).any(|w| {
        let w = from_tool(&w);
        matches!(
            w,
            ["nx" | "lerna" | "vitest" | "jest" | "ava", ..] | ["bun", "test", ..]
        ) || (w[0] == "node" && w.contains(&"--test"))
    })
}

/// Does a Gradle settings file name the project in the folder `inner`? One that makes its list
/// with a loop may.
fn names(settings: &str, inner: &str) -> bool {
    let way = inner.replace('/', ":");
    let named = |x: &str| {
        let mut q = ['"', '\''].iter();
        q.any(|q| settings.contains(&format!("{q}{x}{q}")))
    };
    let loops = ["each", "listFiles", "walk", "fileTree", "forEach"];
    inner == "buildSrc"
        || loops.iter().any(|l| settings.contains(l))
        || named(&way)
        || named(&format!(":{way}"))
        || named(inner)
}

/// `packages/*`, `apps/**`, `tools/cli`: a star stands for one name, two for any way down.
fn fits(pattern: &str, path: &str) -> bool {
    fn go(p: &[&str], w: &[&str]) -> bool {
        match (p, w) {
            ([], []) => true,
            (["**", rest @ ..], _) => go(rest, w) || (!w.is_empty() && go(p, &w[1..])),
            ([a, p @ ..], [b, w @ ..]) => {
                let ok = match a.split_once('*') {
                    Some((x, y)) => {
                        b.len() >= x.len() + y.len() && b.starts_with(x) && b.ends_with(y)
                    }
                    None => a == b,
                };
                ok && go(p, w)
            }
            _ => false,
        }
    }
    let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
    let p: Vec<&str> = pattern.split('/').collect();
    let w: Vec<&str> = path.split('/').collect();
    go(&p, &w)
}

/// The words in quotes of `name = [ … ]` in a toml file.
fn quoted_list(t: &str, name: &str) -> Vec<String> {
    let starts = |l: &&str| {
        let l = l.trim_start().strip_prefix(name);
        l.is_some_and(|r| r.trim_start().starts_with('='))
    };
    let mut text = String::new();
    for l in t.lines().skip_while(|l| !starts(l)) {
        let l = l.split('#').next().unwrap_or("");
        text.push_str(l);
        if l.contains(']') {
            break;
        }
    }
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn here(d: &Dir, rel: &str) -> Vec<Found> {
    let new = |kind, marks: Vec<String>| Found::new(rel, kind, marks);
    let mut out = Vec::new();
    if d.has("package.json") {
        out.push(node(d, new(Kind::Node, vec!["package.json".into()])));
    }
    if let Some(mark) = wordpress(d) {
        let mut f = new(Kind::WordPress, vec![mark]);
        php_tests(d, &mut f);
        out.push(f);
    } else if d.has("composer.json") {
        let mut f = new(Kind::Php, vec!["composer.json".into()]);
        php_tests(d, &mut f);
        out.push(f);
    }
    if let Some(mark) = d.first(&[
        "pyproject.toml",
        "setup.py",
        "setup.cfg",
        "requirements.txt",
        "manage.py",
        "Pipfile",
        "poetry.lock",
        "pytest.ini",
        "tox.ini",
        "conftest.py",
    ]) {
        out.push(python(d, new(Kind::Python, vec![mark])));
    }
    if d.has("Cargo.toml") {
        let mut f = new(Kind::Rust, vec!["Cargo.toml".into()]);
        let whole = d
            .text("Cargo.toml")
            .is_some_and(|t| t.lines().any(|l| l.trim_start().starts_with("[workspace")));
        let all: &[&str] = if whole { &["--workspace"] } else { &[] };
        f.checks = vec![
            check(Job::Types, &[&["cargo", "check"], all].concat()),
            check(Job::Test, &[&["cargo", "test"], all].concat()),
        ];
        out.push(f);
    }
    if d.has("go.mod") {
        let mut f = new(Kind::Go, vec!["go.mod".into()]);
        f.checks = vec![
            check(Job::Types, &["go", "vet", "./..."]),
            // told to keep nothing: else a project of one program would find it in its folder
            check(Job::Build, &["go", "build", "-o", NOTHING, "./..."]),
            // `-v`: without it a package whose tests were all left out reads like one that passed
            check(Job::Test, &["go", "test", "-v", "./..."]),
        ];
        out.push(f);
    }
    if d.has("pubspec.yaml") {
        let flutter = d
            .text("pubspec.yaml")
            .is_some_and(|t| t.lines().any(|l| l.trim() == "sdk: flutter"));
        // a Dart package that is no Flutter one is not said to be one
        if !flutter {
            let mut f = new(Kind::Other, vec!["pubspec.yaml".into()]);
            f.lacks.push(Lack::Kind);
            out.push(f);
        } else {
            let mut f = new(Kind::Flutter, vec!["pubspec.yaml".into()]);
            f.checks.push(check(Job::Types, &["flutter", "analyze"]));
            if d.has_dir("test") {
                f.checks.push(check(Job::Test, &["flutter", "test"]));
            } else {
                f.lacks.push(Lack::Tests);
            }
            if d.has_dir("integration_test") {
                f.others.push("integration_test".into());
            }
            f.preview = Some("flutter run".into());
            out.push(f);
        }
    }
    if let Some(mark) = d.first(&["build.gradle", "build.gradle.kts"]) {
        out.push(gradle(d, mark, &new));
    } else if let Some(mark) = d.first(&["settings.gradle", "settings.gradle.kts"]) {
        out.push(gradle(d, mark, &new));
    }
    let xcode: Vec<&String> = [d.ending(".xcworkspace"), d.ending(".xcodeproj")].concat();
    if let Some(first) = xcode.iter().find(|n| d.has_dir(n)) {
        let mut f = new(Kind::Apple, vec![(**first).clone()]);
        f.lacks.push(Lack::Scheme);
        out.push(f);
    }
    let mut other: Vec<String> = [
        "pom.xml",
        "build.sbt",
        "mix.exs",
        "Package.swift",
        "deno.json",
        "deno.jsonc",
    ]
    .iter()
    .filter(|n| d.has(n))
    .map(|n| (*n).to_owned())
    .collect();
    for end in [".sln", ".csproj", ".fsproj"] {
        other.extend(d.ending(end).into_iter().filter(|n| d.has(n)).cloned());
    }
    // a Gemfile alone is often there for a tool only
    if d.has("Gemfile") && (d.has_dir("spec") || d.has("config.ru")) {
        other.push("Gemfile".into());
    }
    if !other.is_empty() {
        let mut f = new(Kind::Other, other);
        f.lacks.push(Lack::Kind);
        out.push(f);
    }
    if out.is_empty() && d.has("index.html") {
        let mut f = new(Kind::Static, vec!["index.html".into()]);
        f.lacks.push(Lack::Tests);
        f.preview = Some("index.html".into());
        out.push(f);
    }
    out
}

/// Where what is not wanted goes.
const NOTHING: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

fn gradle(d: &Dir, mark: String, new: &dyn Fn(Kind, Vec<String>) -> Found) -> Found {
    let says = |t: Option<String>| {
        t.is_some_and(|t| t.contains("com.android.") || t.contains("libs.plugins.android"))
    };
    let app = ["build.gradle", "build.gradle.kts"]
        .iter()
        .any(|n| says(d.text(n)) || says(read(&d.path.join("app").join(n))))
        || plain(&d.path.join("app/src/main/AndroidManifest.xml"))
        || plain(&d.path.join("src/main/AndroidManifest.xml"));
    let mut f = new(if app { Kind::Android } else { Kind::Gradle }, vec![mark]);
    let own = d.has("gradlew");
    let program = match (own, cfg!(windows)) {
        (true, false) => "./gradlew",
        (true, true) => "./gradlew.bat",
        (false, _) => "gradle",
    };
    f.checks = vec![check(Job::Test, &[program, "test"])];
    f
}

/// The file that says WordPress: a plugin's or a theme's own header, or a whole site.
fn wordpress(d: &Dir) -> Option<String> {
    if d.has_dir("wp-content") {
        return Some("wp-content/".into());
    }
    let head = |n: &str, word: &str| {
        d.text(n).is_some_and(|t| {
            t.lines().take(60).any(|l| {
                l.trim_start_matches([' ', '*', '/', '#', '\t'])
                    .starts_with(word)
            })
        })
    };
    if d.has("style.css") && head("style.css", "Theme Name:") {
        return Some("style.css".into());
    }
    d.ending(".php")
        .into_iter()
        .take(40)
        .find(|n| d.has(n) && head(n, "Plugin Name:"))
        .cloned()
}

fn php_tests(d: &Dir, f: &mut Found) {
    let json = d.has("composer.json").then(|| object(d, "composer.json"));
    if json == Some(None) {
        f.lacks.push(Lack::Unread);
        return;
    }
    let json = json.flatten().unwrap_or_default();
    // a line, or several that run one after another
    let lines = |n: &str| -> Option<Vec<String>> {
        match json.get("scripts")?.get(n)? {
            Value::String(s) => Some(vec![s.clone()]),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect(),
            ),
            _ => None,
        }
    };
    let packages = ["require", "require-dev"].iter().any(|k| {
        let o = json.get(*k).and_then(Value::as_object);
        // the others are PHP itself and what is built into it
        o.is_some_and(|o| o.keys().any(|n| n.contains('/')))
    });
    let mut used = vec!["test".to_owned()];
    if let Some(all) = lines("test") {
        // `@lint`: another script of its own
        let mut at = 0;
        while let Some(n) = used.get(at).cloned() {
            for l in lines(&n).into_iter().flatten() {
                let l = l.strip_prefix('@').map(|l| {
                    let l = l.strip_prefix("composer ").unwrap_or(l);
                    l.strip_prefix("run-script ")
                        .or(l.strip_prefix("run "))
                        .unwrap_or(l)
                });
                let name = l.and_then(|l| l.split(' ').next());
                used.extend(
                    name.filter(|n| !used.iter().any(|u| u == n))
                        .map(str::to_owned),
                );
            }
            at += 1;
        }
        let of = Scripts::new(d, &f.dir, "composer.json");
        f.checks.push(Check {
            script: Some(all.join(" && ")),
            hidden: hides_end("test", &of),
            ..check(Job::Test, &["composer", "run-script", "test"])
        });
        if packages {
            f.wants.push("vendor".into());
        }
    } else if d
        .first(&["phpunit.xml", "phpunit.xml.dist", "phpunit.dist.xml"])
        .is_some()
    {
        // Symfony has one of its own
        if d.has_dir("bin") && plain(&d.path.join("bin/phpunit")) {
            f.checks.push(check(Job::Test, &["php", "bin/phpunit"]));
        } else {
            f.checks
                .push(check(Job::Test, &["php", "vendor/bin/phpunit"]));
        }
        f.wants.push("vendor".into());
    } else if !d.has_dir("wp-content") // a site's plugins say it themselves
        && !test_files(d, "composer.json", |n| n.ends_with("Test.php"), &mut f.cut).is_empty()
    {
        f.lacks.push(Lack::Unwired);
    } else {
        f.lacks.push(Lack::Tests);
    }
    let names = json.get("scripts").and_then(Value::as_object);
    let names = names.into_iter().flat_map(|o| o.keys());
    f.others = names
        .filter(|n| looks_like_a_check(n, "") && !used.contains(n))
        .cloned()
        .collect();
}

fn python(d: &Dir, mut f: Found) -> Found {
    let says = |n: &str| d.text(n).is_some_and(|t| t.contains("pytest"));
    let marks = [
        "pyproject.toml",
        "setup.cfg",
        "tox.ini",
        "requirements.txt",
        "requirements-dev.txt",
    ];
    // the project's own environment has its packages; the machine's Python may not. It is a link
    // to the machine's as a rule, so a link is well here
    let own = if cfg!(windows) {
        ["./.venv/Scripts/python.exe", "./venv/Scripts/python.exe"]
    } else {
        ["./.venv/bin/python", "./venv/bin/python"]
    };
    let program = own
        .into_iter()
        .find(|p| d.path.join(p.trim_start_matches("./")).is_file())
        .unwrap_or(if cfg!(windows) { "python" } else { "python3" });
    let is_test =
        |n: &str| (n.starts_with("test") && n.ends_with(".py")) || n.ends_with("_test.py");
    let named = |n: &String| is_test(n);
    let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_owned();
    let tests = test_files(d, "pyproject.toml", |p| is_test(&name(p)), &mut f.cut);
    let for_pytest = || {
        let says = |t: &String| t.contains("import pytest") || t.contains("from pytest");
        let mut some = tests.iter().take(50);
        some.any(|n| read(&d.path.join(n)).as_ref().is_some_and(says))
    };
    // unittest finds a file by the beginning of its name, below where it starts, and only when
    // every folder on the way to it is a package
    let finds = |from: &str, n: &str| {
        let inner = if from.is_empty() {
            Some(n)
        } else {
            inside(n, from)
        };
        let Some(inner) = inner.filter(|_| name(n).starts_with("test")) else {
            return false;
        };
        let mut at = Path::new(inner).parent();
        while let Some(dir) = at.filter(|p| !p.as_os_str().is_empty()) {
            if !plain(&d.path.join(from).join(dir).join("__init__.py")) {
                return false;
            }
            at = dir.parent();
        }
        true
    };
    let folder = ["tests", "test"]
        .into_iter()
        .filter(|n| d.has_dir(n))
        .map(|n| (n, Dir::read(&d.path.join(n))))
        .find(|(_, d)| d.names.iter().any(named));
    let mut from = None;
    let mut run = |words: &[&str]| {
        f.checks
            .push(check(Job::Test, &[&[program], words].concat()))
    };
    if d.has("pytest.ini") || d.has("conftest.py") || marks.iter().any(|n| says(n)) || for_pytest()
    {
        run(&["-m", "pytest"]);
    } else if d.has("manage.py") {
        run(&["manage.py", "test"]);
        from = Some("");
    } else if let Some((n, inner)) = &folder {
        // unittest looks only into folders that are packages, unless it is told where
        if inner.has("__init__.py") {
            run(&["-m", "unittest", "discover"]);
            from = Some("");
        } else {
            run(&["-m", "unittest", "discover", "-s", n]);
            from = Some(*n);
        }
    } else if tests.iter().any(|n| finds("", n)) {
        run(&["-m", "unittest", "discover"]);
        from = Some("");
    } else if !tests.is_empty() {
        f.lacks.push(Lack::Unwired);
    } else {
        f.lacks.push(Lack::Tests);
    }
    if let Some(from) = from {
        f.unreached = tests.into_iter().filter(|n| !finds(from, n)).collect();
        if !f.unreached.is_empty() {
            f.lacks.push(Lack::Unreached);
        }
    }
    // tools it is set up for that nobody runs here
    let settings = d.text("pyproject.toml").unwrap_or_default();
    for (tool, files) in [
        ("mypy", &["mypy.ini", ".mypy.ini"][..]),
        ("ruff", &["ruff.toml", ".ruff.toml"]),
        ("flake8", &[".flake8"]),
        ("pyright", &["pyrightconfig.json"]),
    ] {
        let said = settings.lines().any(|l| {
            let l = l.trim().strip_prefix(&format!("[tool.{tool}"));
            l.is_some_and(|l| l.starts_with([']', '.']))
        });
        if said || d.first(files).is_some() {
            f.others.push(tool.into());
        }
    }
    f
}

fn object(d: &Dir, name: &str) -> Option<Map<String, Value>> {
    let t = d.text(name)?;
    let t = t.strip_prefix('\u{feff}').unwrap_or(&t).to_owned();
    match serde_json::from_str(&t) {
        Ok(Value::Object(o)) => Some(o),
        _ => None,
    }
}

fn node(d: &Dir, mut f: Found) -> Found {
    let rel = f.dir.clone();
    let Some(p) = object(d, "package.json") else {
        f.lacks.push(Lack::Unread);
        return f;
    };
    let script = |n: &str| {
        p.get("scripts")
            .and_then(|s| s.get(n))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let named = p
        .get("packageManager")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tool = if named.starts_with("pnpm@") || d.has("pnpm-lock.yaml") {
        "pnpm"
    } else if named.starts_with("yarn@") || d.has("yarn.lock") {
        "yarn"
    } else if named.starts_with("bun@") || d.has("bun.lockb") || d.has("bun.lock") {
        "bun"
    } else {
        "npm"
    };
    let mut of = Scripts::new(d, &rel, "package.json");
    let (left_out, shell) = npm_settings(&of.up(""), tool == "pnpm");
    of.left_out = left_out;
    // yarn 2 and later do not run them either
    let berry = tool == "yarn"
        && (d.has(".yarnrc.yml") || named.starts_with("yarn@") && !named.starts_with("yarn@1"));
    of.around = !berry;
    of.berry = berry;
    let mut used: Vec<String> = Vec::new();
    let mut run = |job, n: &str, s: String| Check {
        job,
        argv: argv(&[tool, "run", n]),
        hidden: {
            let names = reached(&p, n, !berry);
            let hidden = hides_end(n, &of);
            let hidden = hidden.or(shell.as_ref().map(|s| format!(".npmrc: {s}")));
            // `turbo lint` in the test line is all there is to `"lint": "turbo lint"`
            let same = |n: &String| script(n).is_some_and(|s| over_all(&s).contains(n));
            used.extend(over_all(&expand(&p, &s)).into_iter().filter(same));
            used.extend(names);
            hidden
        },
        script: Some(s),
        around: [format!("pre{n}"), format!("post{n}")]
            .iter()
            .filter(|_| !berry)
            .filter_map(|n| script(n).map(|s| format!("{n}: {s}")))
            .collect(),
    };
    let types_of_its_own = TYPES
        .iter()
        .filter_map(|n| script(n).map(|s| (n, expand(&p, &s), s)))
        .filter(|(n, all, _)| !watches(all) && (!matches!(**n, "check" | "types") || types(all)))
        // `echo no types yet` checks none
        .filter(|(_, all, _)| !only_talks(all))
        .map(|(n, _, s)| run(Job::Types, n, s))
        .next();
    let tsconfig = d
        .has("tsconfig.json")
        .then(|| no_comments(&d.text("tsconfig.json").unwrap_or_default()));
    // `tsc --noEmit` on one that only names its parts looks at nothing and ends well
    let in_parts = tsconfig
        .as_ref()
        .is_some_and(|t| t.contains("\"references\""));
    let build = script("build");
    // `tsc -b && vite build` checks them on its way
    let goes_in = |line: &str| {
        let line = expand(&p, line);
        types_in_parts(&line) || (types(&line) && !commands(&line).any(|w| is_tsc(&w)))
    };
    let own_line = types_of_its_own.as_ref().and_then(|c| c.script.clone());
    let well = [&own_line, &build]
        .into_iter()
        .flatten()
        .any(|s| goes_in(s));
    if in_parts && !well {
        f.lacks.push(Lack::TypeParts);
    }
    if let Some(c) = types_of_its_own {
        f.checks.push(c);
    } else if in_parts {
    } else if tsconfig.is_some() && dep(&p, "typescript") {
        // by its own file: `npx` could fetch one that is not installed
        f.checks.push(check(
            Job::Types,
            &["node", "node_modules/typescript/bin/tsc", "--noEmit"],
        ));
    }
    // `echo nothing to build` builds nothing
    if let Some(s) = build.filter(|s| !only_talks(&expand(&p, s))) {
        f.checks.push(run(Job::Build, "build", s));
    }
    let tests: Vec<(&str, String, String)> = ["test", "test:ci", "test:run", "test:unit", "unit"]
        .into_iter()
        .filter_map(|n| script(n).map(|s| (n, expand(&p, &s), s)))
        .filter(|(_, all, _)| !only_talks(all))
        .collect();
    let mut files = || test_files(d, "package.json", js_test, &mut f.cut);
    if let Some((n, _, s)) = tests.iter().find(|(_, all, _)| !watches(all)) {
        f.checks.push(run(Job::Test, n, s.clone()));
        // a line that only goes to the parts leaves the tests beside them
        let line = expand(&p, s);
        let parts = |w: &Vec<&str>| !over_all(&w.join(" ")).is_empty();
        if commands(&line).all(|w| parts(&w)) {
            f.unreached = files();
            if commands(&line).any(|w| w[0] == "nx") {
                let names = over_all(&line);
                let guesses = object(d, "nx.json").is_some_and(|n| {
                    let p = n.get("plugins").and_then(Value::as_array);
                    p.is_some_and(|p| !p.is_empty())
                });
                f.unreached
                    .retain(|n| !nx_reaches(d, Path::new(n), &names, guesses));
            }
            if !f.unreached.is_empty() {
                f.lacks.push(Lack::Unreached);
            }
        }
    } else if !tests.is_empty() {
        f.lacks.push(Lack::Watches);
    } else if files().is_empty() {
        f.lacks.push(Lack::Tests);
    } else if tool == "bun" {
        // bun finds test files with no line of the project's
        f.checks.push(check(Job::Test, &["bun", "test"]));
    } else {
        f.lacks.push(Lack::Unwired);
    }
    // other checks it has: not run here, and that is said
    let scripts = p.get("scripts").and_then(Value::as_object);
    let scripts = scripts.into_iter().flatten();
    f.others = scripts
        .filter(|(n, s)| looks_like_a_check(n, s.as_str().unwrap_or("")) && !used.contains(n))
        .filter(|(n, s)| *n != "test" || !only_talks(s.as_str().unwrap_or("")))
        .map(|(n, _)| n.clone())
        .collect();
    if berry {
        // what a reader of the file would take to run
        let beside = |c: &Check| {
            let n = c.argv.last().cloned().unwrap_or_default();
            [format!("pre{n}"), format!("post{n}")]
        };
        let all = f.checks.iter().filter(|c| c.script.is_some());
        let all: Vec<String> = all.flat_map(beside).collect();
        let more = all.into_iter().filter(|n| script(n).is_some());
        let more: Vec<String> = more.filter(|n| !f.others.contains(n)).collect();
        f.others.extend(more);
    }
    // set up, and no script of the project starts it here
    for tool in ["playwright", "cypress"] {
        let set = d
            .names
            .iter()
            .any(|n| n.starts_with(&format!("{tool}.config.")));
        let calls = |n: &String| script(n).is_some_and(|s| s.contains(tool));
        if set && !used.iter().chain(&f.others).any(calls) {
            f.others.push(tool.into());
        }
    }
    if f.lacks.contains(&Lack::Watches) {
        // that is what is said of it already
        f.others.retain(|n| n != "test");
    }
    // it has a way to run them, by a name that is not looked for
    let test = |n: &String| n.contains("test") || n.contains("e2e") || n.contains("cy");
    if f.others.iter().any(test) {
        let l = f.lacks.iter_mut().filter(|l| **l == Lack::Unwired);
        l.for_each(|l| *l = Lack::Elsewhere);
    }
    f.holds = p.get("workspaces").is_some() || d.has("pnpm-workspace.yaml");
    let any = ["dependencies", "devDependencies"].iter().any(|k| {
        p.get(*k)
            .and_then(Value::as_object)
            .is_some_and(|o| !o.is_empty())
    });
    // yarn may keep the packages in one file of its own instead
    if any && !d.has(".pnp.cjs") {
        f.wants.push("node_modules".into());
    }
    f.preview = ["preview", "dev", "start"]
        .into_iter()
        .find(|n| script(n).is_some())
        .map(|n| format!("{tool} run {n}"));
    if let Some(t) = tsconfig {
        // one that takes its settings from other files may have it there: nothing is said
        if !in_parts && !t.contains("\"extends\"") {
            if !t.contains("\"incremental\"") && !t.contains("\"composite\"") {
                f.tips.push(Tip::TscIncremental);
            }
            if !t.contains("\"skipLibCheck\"") {
                f.tips.push(Tip::TscSkipLib);
            }
        }
    }
    let lint = script("lint").unwrap_or_default();
    if lint.split_whitespace().next() == Some("eslint") && !lint.contains("--cache") {
        f.tips.push(Tip::EslintCache);
    }
    f
}

/// Does a part of nx above this test file have a target of one of these names? It has it in its
/// `project.json`, or a plugin of nx makes it from the settings of a tool (`guesses`).
fn nx_reaches(d: &Dir, file: &Path, names: &[String], guesses: bool) -> bool {
    let mut up = file.ancestors().skip(1);
    up.any(|p| {
        if p == Path::new("") {
            return false;
        }
        let part = Dir::read(&d.path.join(p));
        let Some(o) = object(&part, "project.json") else {
            return false;
        };
        let has = |n: &String| o.get("targets").is_some_and(|t| t.get(n).is_some());
        let tools = [
            "vite.config.",
            "vitest.config.",
            "jest.config.",
            "playwright.config.",
        ];
        let set = |t: &str| part.names.iter().any(|n| n.starts_with(t));
        names.iter().any(has) || guesses && tools.iter().any(|t| set(t))
    })
}

fn dep(p: &Map<String, Value>, n: &str) -> bool {
    ["dependencies", "devDependencies"]
        .iter()
        .any(|k| p.get(*k).and_then(|d| d.get(n)).is_some())
}

/// Scripts that check types, when they do not stay; the last two only when their line says so.
const TYPES: &[&str] = &[
    "typecheck",
    "type-check",
    "check-types",
    "type:check",
    "check:types",
    "types:check",
    "tsc",
    "check",
    "types",
];

/// Does a command of this line check types?
fn types(line: &str) -> bool {
    commands(line).any(|w| {
        let n = w
            .iter()
            .take_while(|x| matches!(**x, "npx" | "bunx"))
            .count();
        match &w[n..] {
            ["svelte-check" | "vue-tsc", ..] | ["astro", "check", ..] => true,
            ["tsc", rest @ ..] => {
                let b = ["-b", "--build", "--noEmit", "-noEmit"];
                rest.iter().any(|x| b.contains(x))
            }
            _ => false,
        }
    })
}

fn is_tsc(w: &[&str]) -> bool {
    let n = w
        .iter()
        .take_while(|x| matches!(**x, "npx" | "bunx"))
        .count();
    matches!(w.get(n), Some(&("tsc" | "vue-tsc")))
}

/// Does this line look into the parts a tsconfig names? Without `-b` or a file of its own `tsc`
/// looks at nothing there and ends well.
fn types_in_parts(line: &str) -> bool {
    let file = |w: &Vec<&str>| {
        let at = w.iter().position(|x| matches!(*x, "-p" | "--project"));
        let f = at.and_then(|n| w.get(n + 1));
        f.is_some_and(|f| !matches!(f.trim_start_matches("./"), "" | "." | "tsconfig.json"))
    };
    commands(line)
        .any(|w| is_tsc(&w) && (w.iter().any(|x| matches!(*x, "-b" | "--build")) || file(&w)))
}

/// By its name, a script that checks something and ends (`lint`, `test:e2e`, `phpstan`).
fn looks_like_a_check(name: &str, line: &str) -> bool {
    let checks = [
        "test",
        "tests",
        "lint",
        "e2e",
        "unit",
        "integration",
        "check",
        "types",
        "typecheck",
        "tsc",
        "eslint",
        "stylelint",
        "prettier",
        "biome",
        "validate",
        "verify",
        "cypress",
        "cy",
        "playwright",
        "phpstan",
        "phpcs",
        "psalm",
        "phpunit",
        "pest",
        "analyse",
        "analyze",
        "spec",
        "a11y",
        "jest",
        "vitest",
        "mocha",
        "ava",
    ];
    let ways = [
        "watch", "cov", "coverage", "debug", "update", "dev", "headed", "fix", "open", "write",
        "install", "report", "updates", "setup", "prepare", "gen", "generate",
    ];
    // `testE2E` is `test-e2e`; `test:ui` may open a window, or test the look
    let mut low = String::new();
    for (n, c) in name.char_indices() {
        let after = name[..n].ends_with(|c: char| c.is_ascii_lowercase());
        if after && c.is_ascii_uppercase() {
            low.push('-');
        }
        low.push(c.to_ascii_lowercase());
    }
    if line.contains("--ui") {
        return false;
    }
    let words: Vec<&str> = low.split([':', '-', '_', '.', '/']).collect();
    words.iter().any(|w| checks.contains(w)) && !words.iter().any(|w| ways.contains(w))
}

/// The scripts a command calls, when it is one that calls the project's own here (not in its
/// parts), and what else stands on it.
fn calls(p: &Map<String, Value>, w: &[&str]) -> (Vec<String>, Vec<String>) {
    let none = (Vec::new(), Vec::new());
    let keeps = matches!(w[0], "npm" | "pnpm" | "yarn" | "bun");
    let there = |x: &&str| {
        let elsewhere = ["-C", "--prefix", "--cwd"];
        ALL_PARTS.contains(x)
            || PICKS.contains(x)
            || elsewhere.contains(x)
            || x.starts_with("--filter")
    };
    if keeps && w.iter().any(there) {
        return none;
    }
    let past = |w: &[&str]| w.iter().take_while(|x| x.starts_with('-')).count();
    let after = &w[1 + past(&w[1..])..];
    let (names, rest): (Vec<&str>, &[&str]) = match (w[0], after) {
        (_, ["run" | "run-script", rest @ ..]) if keeps => match &rest[past(rest)..] {
            [n, rest @ ..] => (vec![n], rest),
            [] => return none,
        },
        (_, ["t" | "tst", rest @ ..]) if keeps => (vec!["test"], rest),
        (_, [n, rest @ ..]) if keeps => (vec![n], rest),
        ("node", [n, rest @ ..]) if w[1] == "--run" => (vec![n], rest),
        ("npm-run-all" | "run-s" | "run-p", _) => (w[1..].to_vec(), &[]),
        // `concurrently npm:lint "npm run test"`
        ("concurrently" | "conc", _) => {
            let mut all = Vec::new();
            for x in &w[1..] {
                let short = ["npm:", "yarn:", "pnpm:", "bun:"];
                match short.iter().find_map(|k| x.strip_prefix(k)) {
                    Some(n) => all.push(n.split(' ').next().unwrap_or(n).to_owned()),
                    None => {
                        let inner = commands(x).filter(|c| c.len() > 1 && c[0] != w[0]);
                        all.extend(inner.flat_map(|c| calls(p, &c).0));
                    }
                }
            }
            return (own(p, all.iter().map(String::as_str)), Vec::new());
        }
        _ => return none,
    };
    let rest = rest.iter().map(|x| (*x).to_owned()).collect();
    (own(p, names.into_iter()), rest)
}

/// Of these names, those that are scripts of the project; `test:*` is each that begins so.
fn own<'a>(p: &Map<String, Value>, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut all = Vec::new();
    for n in names {
        match n
            .trim_end_matches("*)")
            .strip_suffix('*')
            .or(n.strip_suffix("(*)"))
        {
            Some(first) => {
                let o = p.get("scripts").and_then(Value::as_object);
                let same = o.into_iter().flat_map(|o| o.keys());
                all.extend(same.filter(|k| k.starts_with(first)).cloned());
            }
            None => all.push(n.to_owned()),
        }
    }
    all.retain(|n| line_of(p, n).is_some());
    all
}

type Held = Option<std::rc::Rc<Map<String, Value>>>;

/// The files and scripts of one part, for [`hides_end`]. `rel`: where it lies in the project.
/// `file`: whose scripts, `package.json` or `composer.json`.
struct Scripts<'a> {
    d: &'a Dir,
    rel: &'a str,
    file: &'static str,
    /// Why npm leaves out what stands before and after a script ([`left_out`]).
    left_out: Option<String>,
    /// The tool runs what stands before and after a script at all.
    around: bool,
    /// Yarn 2 or later: it does not.
    berry: bool,
    /// Those that were read already, by their folder.
    read: RefCell<BTreeMap<PathBuf, Held>>,
    /// The folders named as parts, found already.
    parts: RefCell<BTreeMap<String, Option<Vec<String>>>>,
}

impl<'a> Scripts<'a> {
    fn new(d: &'a Dir, rel: &'a str, file: &'static str) -> Scripts<'a> {
        Scripts {
            d,
            rel,
            file,
            left_out: None,
            around: file == "package.json",
            berry: false,
            read: RefCell::default(),
            parts: RefCell::default(),
        }
    }
    fn at(&self, dir: &Path) -> Held {
        if let Some(p) = self.read.borrow().get(dir) {
            return p.clone();
        }
        let t = read(&dir.join(self.file));
        let t = t.as_deref().map(|t| t.trim_start_matches('\u{feff}'));
        let p: Held = t.and_then(|t| serde_json::from_str(t).ok().map(std::rc::Rc::new));
        self.read.borrow_mut().insert(dir.to_path_buf(), p.clone());
        p
    }
    fn settings(&self, dir: &str) -> Held {
        self.at(&own_file(&self.d.path, dir)?)
    }
    /// This folder and those above it, up to the project's own: a package may be got in any.
    fn up(&self, dir: &str) -> Vec<PathBuf> {
        let at = below(self.rel, dir);
        let depth = at.split('/').filter(|x| !x.is_empty()).count();
        let from = self.d.path.join(dir);
        let from: PathBuf = from.components().collect();
        let all = from.ancestors().take(depth + 1);
        all.map(Path::to_path_buf).collect()
    }
    /// The folders these patterns name, seen from `dir`. None: not all of it was seen, or a form
    /// or a link that is not gone into.
    fn named(&self, dir: &str, patterns: &[String]) -> Option<Vec<String>> {
        let mut out = BTreeSet::new();
        let mut looked = 0;
        for p in patterns {
            let p = p.trim_start_matches("./").trim_end_matches('/');
            if p.contains(['{', '}', '#', '?', '[', ']', '(', '\\', '$']) {
                return None;
            }
            let mut at = BTreeSet::from([dir.to_owned()]);
            for part in p.split('/').filter(|x| !matches!(*x, "" | ".")) {
                let mut next = BTreeSet::new();
                let deep = part == "**";
                let ends = match part.split_once('*') {
                    _ if part == ".." => return None,
                    _ if deep => None,
                    Some((_, b)) if b.contains('*') => return None,
                    x => x,
                };
                let mut way: Vec<String> = at.into_iter().collect();
                while let Some(rel) = way.pop() {
                    looked += 1;
                    if looked > PARTS_MAX {
                        return None;
                    }
                    let d = Dir::read(&self.d.path.join(&rel));
                    if d.cut {
                        return None;
                    }
                    if deep {
                        next.insert(rel.clone());
                    }
                    for n in d.names.iter().filter(|n| *n != "node_modules") {
                        let fits = match ends {
                            _ if deep => !n.starts_with('.'),
                            Some((a, b)) => {
                                let hidden = n.starts_with('.') && !a.starts_with('.');
                                let long = n.len() >= a.len() + b.len();
                                !hidden && long && n.starts_with(a) && n.ends_with(b)
                            }
                            None => n == part,
                        };
                        if !fits || d.has(n) {
                            continue;
                        }
                        // a link: what it leads to is not looked at, unless that is a file
                        if !d.has_dir(n) {
                            if d.path.join(n).is_dir() {
                                return None;
                            }
                            continue;
                        }
                        let n = below(&rel, n);
                        if deep {
                            way.push(n);
                        } else {
                            next.insert(n);
                        }
                    }
                }
                at = next;
            }
            out.extend(at);
        }
        out.remove(dir);
        out.retain(|d| Dir::has_file(&self.d.path.join(d), self.file));
        Some(out.into_iter().collect())
    }
}

/// How many folders are looked through for parts of a project.
const PARTS_MAX: usize = 2_000;

impl Project for Scripts<'_> {
    fn text(&self, name: &str) -> Option<String> {
        self.d.own(name)
    }
    fn lines(&self, dir: &str, name: &str) -> Option<Vec<(String, String)>> {
        let p = self.settings(dir)?;
        let of = |n: &str| -> Option<Vec<(String, String)>> {
            let all = match p.get("scripts")?.get(n)? {
                Value::String(s) => vec![s.clone()],
                // composer: several, one after another
                Value::Array(a) => a
                    .iter()
                    .map(|s| s.as_str().map(str::to_owned))
                    .collect::<Option<_>>()?,
                _ => return None,
            };
            Some(all.into_iter().map(|l| (n.to_owned(), l)).collect())
        };
        let mut all = of(name)?;
        if self.around || self.berry && !dir.is_empty() {
            for n in [format!("pre{name}"), format!("post{name}")] {
                all.extend(of(&n).into_iter().flatten());
            }
        }
        Some(all)
    }
    fn names(&self, dir: &str) -> Vec<String> {
        let p = self.settings(dir).unwrap_or_default();
        let all = p.get("scripts").and_then(Value::as_object);
        all.into_iter().flat_map(|o| o.keys().cloned()).collect()
    }
    fn parts(&self, dir: &str) -> Option<Vec<String>> {
        if let Some(all) = self.parts.borrow().get(dir) {
            return all.clone();
        }
        let p = self.settings(dir)?;
        let yaml = self
            .d
            .own(&format!("./{dir}/pnpm-workspace.yaml").replace("//", "/"));
        // those it leaves out are looked at too: which of them it means is not read
        let all = self.named(dir, &workspaces(&p, yaml.as_deref()).0);
        self.parts.borrow_mut().insert(dir.to_owned(), all.clone());
        all
    }
    fn holding(&self, dir: &str, file: &str) -> Option<Vec<String>> {
        let mut out = Vec::new();
        let mut at = std::collections::VecDeque::from([dir.to_owned()]);
        let mut seen = 0;
        while let Some(rel) = at.pop_front() {
            seen += 1;
            if seen > PARTS_MAX {
                return None;
            }
            let d = Dir::read(&self.d.path.join(&rel));
            if d.cut {
                return None;
            }
            if rel != dir && d.has(file) {
                out.push(rel.clone());
            }
            let not = ["node_modules", "vendor", "dist", "coverage", "tmp"];
            for n in d.names.iter().filter(|n| d.has_dir(n)) {
                if !n.starts_with('.') && !not.contains(&n.as_str()) {
                    at.push_back(below(&rel, n));
                }
            }
        }
        Some(out)
    }
    fn package(&self, dir: &str, name: &str) -> bool {
        let php = name.strip_prefix("vendor/bin/");
        let bins = if self.composer() || php.is_some() {
            "vendor/bin"
        } else {
            "node_modules/.bin"
        };
        let name = php.unwrap_or(name);
        let up = self.up(dir);
        let top = up.last().and_then(|p| p.canonicalize().ok());
        // it leads to a file among the packages got for this project
        let far = |p: &Path| {
            let real = p.canonicalize().ok();
            let real = real.zip(top.as_ref()).filter(|(r, _)| r.is_file());
            real.map(|(r, top)| {
                r.strip_prefix(top).is_ok_and(|r| {
                    let mut c = r.components();
                    c.any(|c| matches!(c.as_os_str().to_str(), Some("node_modules" | "vendor")))
                })
            })
        };
        for p in &up {
            let bins = p.join(bins);
            let one = |n: String| {
                let bin = bins.join(n);
                let m = bin.symlink_metadata().ok()?;
                if m.is_symlink() {
                    return Some(far(&bin).unwrap_or(false));
                }
                // pnpm, Windows and composer write a small file that starts the real one
                let to: Vec<bool> = starts_file(&read(&bin)?)
                    .iter()
                    .filter_map(|to| far(&bins.join(to)))
                    .collect();
                (!to.is_empty()).then(|| to.iter().all(|x| *x))
            };
            if let Some(real) = one(name.to_owned()).or_else(|| one(format!("{name}.cmd"))) {
                return real;
            }
            let settings = self.at(p).unwrap_or_default();
            let asked = ["dependencies", "devDependencies"].iter().find_map(|k| {
                let v = settings.get(*k)?.get(name)?;
                Some(v.as_str().unwrap_or("").to_owned())
            });
            if let Some(v) = asked {
                let own = ["workspace:", "file:", "link:", "portal:", ".", "/"];
                return !own.iter().any(|o| v.starts_with(o));
            }
        }
        false
    }
    fn composer(&self) -> bool {
        self.file == "composer.json"
    }
    fn leaves_out(&self, dir: &str) -> Option<String> {
        // of the project itself it is said beside its checks
        let berry = (self.berry && !dir.is_empty()).then(|| "yarn 2+".to_owned());
        self.left_out.clone().or(berry)
    }
}

/// What a small file in `.bin` starts, seen from there: `"$basedir/../jest/bin/jest.js"`,
/// `"%~dp0\..\jest\bin\jest.js"`, composer's `__DIR__ . '/..'.'/phpunit/phpunit/phpunit'`.
fn starts_file(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (mark, end) in [
        ("$basedir/", '"'),
        ("%~dp0\\", '"'),
        ("%dp0%\\", '"'),
        ("__DIR__ . '/..'.'/", '\''),
    ] {
        for at in t.split(mark).skip(1) {
            let to = at.split([end, '\n']).next().unwrap_or("");
            let to = to.replace('\\', "/");
            if !matches!(to.as_str(), "node" | "node.exe") {
                out.push(if end == '"' { to } else { format!("../{to}") });
            }
        }
    }
    out
}

/// The setting that has npm or pnpm leave out what stands before and after a script, and the one
/// that has another shell read them; from the project's folders (`up`), the user's own and the
/// environment.
fn npm_settings(up: &[PathBuf], pnpm: bool) -> (Option<String>, Option<String>) {
    // `NPM_CONFIG_IGNORE_SCRIPTS` is the same as `npm_config_ignore_scripts`
    let var = |n: &str| {
        let n = format!("npm_config_{}", n.replace('-', "_"));
        let mut all = std::env::vars_os();
        let own = all.find(|(k, v)| k.to_string_lossy().to_lowercase() == n && !v.is_empty());
        own.map(|(_, v)| v.to_string_lossy().into_owned())
    };
    let own = var("userconfig").map(PathBuf::from).or_else(|| {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        Some(Path::new(&home).join(".npmrc"))
    });
    let files = up.iter().map(|p| p.join(".npmrc")).chain(own);
    let mut text: String = files
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|t| [t, "\n".into()])
        .collect();
    if pnpm {
        // the same in its own file: `enablePrePostScripts: false`
        let yaml = up.iter().map(|p| p.join("pnpm-workspace.yaml"));
        for t in yaml.filter_map(|p| std::fs::read_to_string(p).ok()) {
            for (word, name) in [
                ("ignoreScripts", "ignore-scripts"),
                ("enablePrePostScripts", "enable-pre-post-scripts"),
                ("scriptShell", "script-shell"),
            ] {
                let v = t
                    .lines()
                    .find_map(|l| l.strip_prefix(word)?.strip_prefix(':'));
                let v = v.map(|v| v.split(" #").next().unwrap_or(v));
                text.extend(v.map(|v| format!("{name}={}\n", v.trim())));
            }
        }
    }
    let find = |name: &str| {
        // one with no `=` is on
        let mut lines = text
            .lines()
            .map(|l| l.split_once('=').unwrap_or((l, "true")));
        let bare = |w: &str| w.trim().trim_matches(['"', '\'']).to_owned();
        let own = || lines.find(|(n, _)| bare(n) == name).map(|(_, v)| bare(v));
        // what the environment says goes before every file
        var(name).or_else(own)
    };
    let ignore = find("ignore-scripts").filter(|v| v != "false");
    let ignore = ignore.map(|v| format!("ignore-scripts={v}"));
    let before = find("enable-pre-post-scripts").filter(|v| pnpm && v == "false");
    let before = before.map(|v| format!("enable-pre-post-scripts={v}"));
    (
        ignore.or(before),
        find("script-shell").map(|_| "script-shell".into()),
    )
}

/// The folders a `package.json` or `pnpm-workspace.yaml` names as parts, and those it leaves out.
fn workspaces(p: &Map<String, Value>, yaml: Option<&str>) -> (Vec<String>, Vec<String>) {
    let w = p.get("workspaces");
    let w = w.and_then(|w| w.get("packages")).or(w);
    let mut all: Vec<String> = w
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(str::to_owned))
        .collect();
    if let Some(t) = yaml {
        let mut lines = t.lines().skip_while(|l| !l.starts_with("packages:"));
        // `packages: ["a", "b"]` in one line is not read
        let first = lines.next().and_then(|l| l.split_once(':'));
        let first = first.map(|(_, l)| l.trim()).unwrap_or("");
        if !first.is_empty() && !first.starts_with('#') {
            all.push("[".into());
        }
        let word = |l: &str| {
            let l = l.trim_start_matches('-').trim();
            match l.chars().next().filter(|q| matches!(q, '"' | '\'')) {
                Some(q) => l[1..].split(q).next().unwrap_or("").to_owned(),
                None => l.split(" #").next().unwrap_or("").trim().to_owned(),
            }
        };
        all.extend(
            lines
                .map(str::trim)
                .take_while(|l| l.is_empty() || l.starts_with(['-', '#']))
                .filter(|l| l.starts_with('-'))
                .map(word),
        );
    }
    let (out, named) = all.into_iter().partition(|p| p.starts_with('!'));
    (named, out)
}

fn line_of<'a>(p: &'a Map<String, Value>, n: &str) -> Option<&'a str> {
    p.get("scripts")?.get(n)?.as_str()
}

/// A script and every other of the project's own that runs with it, by name: those it calls, and
/// those that npm runs before and after each.
fn reached(p: &Map<String, Value>, first: &str, around: bool) -> Vec<String> {
    let mut out = vec![first.to_owned()];
    let mut at = 0;
    while let Some(n) = out.get(at).cloned() {
        let line = line_of(p, &n).unwrap_or("");
        let mut more: Vec<String> = [format!("pre{n}"), format!("post{n}")].into();
        more.retain(|n| around && line_of(p, n).is_some());
        for w in commands(line) {
            more.extend(calls(p, &w).0);
        }
        for n in more {
            if !out.contains(&n) {
                out.push(n);
            }
        }
        at += 1;
    }
    out
}

/// A script's line with the scripts it calls in their places (`npm run test:unit`).
fn expand(p: &Map<String, Value>, line: &str) -> String {
    // a script that is on its way already is not gone into again
    // scripts that call each other many times over: what is said of them stays short
    let left = std::cell::Cell::new(1_000_usize);
    fn go(
        p: &Map<String, Value>,
        line: &str,
        way: &mut Vec<String>,
        left: &std::cell::Cell<usize>,
    ) -> String {
        let mut out: Vec<String> = Vec::new();
        for w in commands(line) {
            if left.get() == 0 {
                break;
            }
            left.set(left.get() - 1);
            let (names, rest) = calls(p, &w);
            if names.is_empty() || way.len() > 8 {
                out.push(w.join(" "));
                continue;
            }
            for n in names {
                if way.contains(&n) {
                    continue;
                }
                let line = line_of(p, &n).unwrap_or("");
                way.push(n);
                out.push(format!("{} {}", go(p, line, way, left), rest.join(" ")));
                way.pop();
            }
        }
        out.join(" & ")
    }
    go(p, line, &mut Vec::new(), &left)
}

/// A line that only says something (`echo no tests`, what `npm init` writes) tests nothing.
fn only_talks(line: &str) -> bool {
    commands(line).all(|w| matches!(w[0], "echo" | "exit" | "true" | ":"))
}

/// Does a part of this line stay and watch? `CI=true` is set for tests, so one that watches only
/// at a terminal (`vitest`, `react-scripts test`) does not.
fn watches(line: &str) -> bool {
    commands(line).any(|w| {
        let has = |x: &str| w.contains(&x);
        let pair = |a: &str, b: &str| w.windows(2).any(|p| p == [a, b]);
        if has("--watch=false")
            || has("--no-watch")
            || has("--watchAll=false")
            || pair("--watch", "false")
        {
            return false;
        }
        // there `-w` names a workspace
        let short = has("-w") && !matches!(w[0], "npm" | "pnpm" | "yarn");
        short
            || ["--watch", "--watch=true", "--watchAll", "--watchAll=true"]
                .iter()
                .any(|x| has(x))
            || pair("ng", "test")
            || pair("vitest", "watch")
            || pair("vitest", "dev")
    })
}

/// By its way: `cart.test.ts`, `login.cy.js`, `__tests__/cart.js`.
fn js_test(p: &str) -> bool {
    let (dir, n) = p.rsplit_once('/').unwrap_or(("", p));
    let own = dir.split('/').any(|d| d == "__tests__");
    let code = [
        ".js", ".ts", ".jsx", ".tsx", ".mjs", ".cjs", ".mts", ".cts", ".vue",
    ];
    code.iter().any(|e| n.ends_with(e))
        && (own || [".test.", ".spec.", ".cy."].iter().any(|m| n.contains(m)))
}

/// Files named as tests in this folder and below, relative to it; not in a part with a `mark` of
/// its own. `cut`: not every folder was looked at.
fn test_files(d: &Dir, mark: &str, named: impl Fn(&str) -> bool, cut: &mut bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = std::collections::VecDeque::from([(d.path.clone(), String::new())]);
    let mut seen = 0;
    while let Some((path, rel)) = at.pop_front() {
        seen += 1;
        if seen > TEST_DIRS_MAX {
            *cut |= out.is_empty();
            break;
        }
        let d = Dir::read(&path);
        *cut |= d.cut;
        if !rel.is_empty() && d.has(mark) {
            continue;
        }
        for n in &d.names {
            if d.has_dir(n) {
                let skip = n.starts_with('.')
                    || crate::tree::not_source(n)
                    || MATERIAL.contains(&n.as_str());
                if !skip {
                    at.push_back((path.join(n), below(&rel, n)));
                }
            } else if named(&below(&rel, n)) && d.has(n) {
                out.push(below(&rel, n));
            }
        }
    }
    out
}

/// tsconfig.json may hold `//` and `/* */`; a setting inside one is no setting.
pub(crate) fn no_comments(t: &str) -> String {
    let mut out = String::new();
    let mut c = t.chars().peekable();
    let mut quoted = false;
    while let Some(x) = c.next() {
        if quoted {
            out.push(x);
            if x == '\\' {
                out.extend(c.next());
            } else if x == '"' {
                quoted = false;
            }
        } else if x == '/' && c.peek() == Some(&'/') {
            for y in c.by_ref() {
                if y == '\n' {
                    break;
                }
            }
        } else if x == '/' && c.peek() == Some(&'*') {
            c.next();
            let mut last = ' ';
            for y in c.by_ref() {
                if last == '*' && y == '/' {
                    break;
                }
                last = y;
            }
        } else {
            quoted = x == '"';
            out.push(x);
        }
    }
    out
}

/// Files that run code when a check starts, besides the commands themselves.
const LOADED: &[&str] = &[
    "package.json",
    "composer.json",
    "phpunit.xml",
    "phpunit.xml.dist",
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "pytest.ini",
    "conftest.py",
    "Cargo.toml",
    "build.rs",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "gradlew",
    "gradlew.bat",
    "gradle.properties",
    "Makefile",
    "tox.ini",
    "manage.py",
    "artisan",
    "pnpm-workspace.yaml",
    "pubspec.yaml",
    "go.mod",
    ".npmrc",
    ".yarnrc.yml",
    ".pnpmfile.cjs",
    ".pnp.cjs",
    ".pnp.loader.mjs",
    ".yarnrc",
    "bunfig.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    "phpunit.dist.xml",
    "karma.conf.js",
    "karma.conf.ts",
    "go.work",
    "turbo.json",
    "nx.json",
    "lerna.json",
    ".env.test",
];
/// The same, by how their names begin: `vite.config.ts`, `vite.config.mjs`.
const LOADED_AS: &[&str] = &[
    "vite.config.",
    "vitest.config.",
    "vitest.workspace.",
    "jest.config.",
    "webpack.config.",
    "next.config.",
    "nuxt.config.",
    "svelte.config.",
    "astro.config.",
    "playwright.config.",
    "cypress.config.",
    "ava.config.",
    "babel.config.",
    ".babelrc",
    ".mocharc.",
];
/// The same, in folders that are not looked through otherwise.
const LOADED_BELOW: &[&str] = &[
    ".cargo/config.toml",
    ".cargo/config",
    "gradle/wrapper/gradle-wrapper.properties",
    "gradle/wrapper/gradle-wrapper.jar",
    "gradle/libs.versions.toml",
];
/// Folders whose every file is one: yarn keeps the yarn it runs there.
const LOADED_WHOLE: &[&str] = &[".yarn/releases", ".yarn/plugins"];
/// A settings file longer than this is known by its size and time.
const SUM_MAX: u64 = 4 << 20;

fn is_settings(name: &str) -> bool {
    LOADED.contains(&name) || LOADED_AS.iter().any(|p| name.starts_with(p))
}

/// What a file is, for the sum. Never waits: what is no plain file is not opened.
fn as_it_is(p: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    if let Ok(to) = std::fs::read_link(p) {
        out.extend(b"link ");
        out.extend(to.as_os_str().as_encoded_bytes());
    }
    match p.metadata() {
        Ok(m) if m.is_file() && m.len() <= SUM_MAX => {
            out.extend(b"file ");
            out.extend(std::fs::read(p).unwrap_or_else(|_| b"not read".to_vec()));
        }
        Ok(m) if m.is_file() => out.extend(format!("long {} {:?}", m.len(), m.modified()).bytes()),
        _ => out.extend(b"no file"),
    }
    out
}

/// Every settings file that was there, by name, each with its sum.
pub fn settings(root: &Path, seen: &Seen) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut put = |n: String| {
        let is = as_it_is(&root.join(&n));
        out.insert(n, crate::tree::hash_parts([is.as_slice()]));
    };
    for f in &seen.found {
        for n in LOADED_WHOLE {
            let dir = below(&f.dir, n);
            let d = Dir::read(&root.join(&dir));
            d.names.iter().for_each(|n| put(below(&dir, n)));
        }
    }
    seen.loaded.iter().for_each(|n| put(n.clone()));
    out
}

/// The sum of what will run: every command, the project's own lines behind them, and the
/// settings files that were there. The person looked at it once under this sum; anything of it
/// changed ⇒ look again. **What a script starts in turn (`node tools/run.js`) is not in it.**
pub fn sum(root: &Path, seen: &Seen) -> String {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for f in &seen.found {
        parts.push(f.dir.clone().into_bytes());
        for c in &f.checks {
            parts.push(c.job.word().into());
            parts.extend(c.argv.iter().map(|a| a.clone().into_bytes()));
            parts.push(c.script.clone().unwrap_or_default().into_bytes());
            parts.extend(c.around.iter().map(|a| a.clone().into_bytes()));
        }
    }
    for (n, is) in settings(root, seen) {
        parts.push(n.into_bytes());
        parts.push(is.into_bytes());
    }
    crate::tree::hash_parts(parts.iter().map(Vec::as_slice))
}

/// The list: one item for each check, and one that cannot run for each thing that is missing, so
/// that a part nobody checked is never "all well". Beside something that is tested, a part with no
/// tests of its own is only said ([`untested`]): there is nothing there that could be wrong.
pub fn items(seen: &Seen) -> Vec<Item> {
    let mut out = Vec::new();
    let any = seen.found.iter().any(Found::tested);
    for (n, f) in seen.found.iter().enumerate() {
        let at = if f.dir.is_empty() {
            String::new()
        } else {
            format!("{}: ", f.dir)
        };
        for c in &f.checks {
            let mut i = Item::command(
                c.job.stage(),
                format!("{at}{}", c.argv.join(" ")),
                c.argv.clone(),
                f.dir.clone(),
                c.job == Job::Test,
            );
            if let What::Command { hidden, .. } = &mut i.what {
                hidden.clone_from(&c.hidden);
            }
            let mut lines = c.script.iter().chain(&c.around);
            i.cached |= lines.any(|l| crate::item::keeps(l));
            i.ask.needs.extend(f.wants.iter().map(|w| Need::Path {
                path: below(&f.dir, w),
            }));
            out.push(i);
        }
        // pages have nothing to test with; one folder of two kinds is said once
        let same = |o: &Found| o.dir == f.dir && o.lacks.contains(&Lack::Tests);
        let quiet = any || f.kind == Kind::Static || seen.found[..n].iter().any(same);
        for l in f.lacks.iter().filter(|l| **l != Lack::Tests || !quiet) {
            let what = match l {
                Lack::Unreached => f.unreached.join(", "),
                _ => f.marks.join(", "),
            };
            out.push(Item::cannot(format!("{at}{}", f.name()), l.word(), what));
        }
    }
    if seen.cut {
        out.push(Item::cannot("…".into(), "not-all-seen", String::new()));
    }
    out
}

/// Parts with no tests in a project that is tested, by folder. One beside what is tested
/// (Laravel's package.json) and one that only holds others (a workspace's own) are none.
pub fn untested(seen: &Seen) -> Vec<String> {
    if !seen.found.iter().any(Found::tested) {
        return Vec::new();
    }
    let near = |f: &Found, o: &Found| {
        let holds = f.holds && o.kind == f.kind && inside(&o.dir, &f.dir).is_some();
        o.tested() && (o.dir == f.dir || holds)
    };
    let found = seen.found.iter();
    let mut v: Vec<String> = found
        .filter(|f| f.lacks.contains(&Lack::Tests) && f.kind != Kind::Static)
        .filter(|f| !seen.found.iter().any(|o| near(f, o)))
        // a folder that only starts the others has nothing of its own
        .filter(|f| !f.dir.is_empty() || !f.checks.is_empty())
        .map(|f| {
            if f.dir.is_empty() {
                f.name()
            } else {
                f.dir.clone()
            }
        })
        .chain(seen.bare.iter().cloned())
        .collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (f, t) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        d
    }
    fn said(files: &[(&str, &str)]) -> Vec<(String, &'static str, Vec<String>, Vec<&'static str>)> {
        detect(project(files).path())
            .found
            .into_iter()
            .map(|f| {
                (
                    f.dir.clone(),
                    f.kind.word(),
                    f.checks.iter().map(|c| c.argv.join(" ")).collect(),
                    f.lacks.iter().map(|l| l.word()).collect(),
                )
            })
            .collect()
    }
    fn one(files: &[(&str, &str)]) -> (&'static str, String, Vec<&'static str>) {
        let s = said(files);
        assert_eq!(s.len(), 1, "{s:?}");
        (s[0].1, s[0].2.join("; "), s[0].3.clone())
    }

    fn test(line: &str) -> String {
        format!(r#"{{"scripts":{{"test":"{line}"}}}}"#)
    }

    /// The plan's gate for this step: ten kinds of project, none of them called something else.
    #[test]
    fn ten_projects_are_each_known_for_what_they_are() {
        let py = if cfg!(windows) { "python" } else { "python3" };
        let own = if cfg!(windows) {
            "./gradlew.bat"
        } else {
            "./gradlew"
        };
        // 1 a site in TypeScript
        let (k, c, l) = one(&[
            (
                "package.json",
                r#"{"scripts":{"build":"vite build","test":"vitest","dev":"vite"},"devDependencies":{"typescript":"5"}}"#,
            ),
            ("tsconfig.json", "{}"),
            ("index.html", ""),
            ("node_modules/x/package.json", "{}"),
        ]);
        assert_eq!((k, l.len()), ("node", 0));
        assert_eq!(
            c,
            "node node_modules/typescript/bin/tsc --noEmit; npm run build; npm run test"
        );
        // 2 plain JavaScript with node's own tests, kept by pnpm
        let (k, c, _) = one(&[
            ("package.json", r#"{"scripts":{"test":"node --test"}}"#),
            ("pnpm-lock.yaml", ""),
        ]);
        assert_eq!((k, c.as_str()), ("node", "pnpm run test"));
        // 3 a WordPress plugin
        let (k, c, _) = one(&[
            ("shop.php", "<?php\n/**\n * Plugin Name: Shop\n */"),
            ("composer.json", "{}"),
            ("phpunit.xml.dist", ""),
        ]);
        assert_eq!((k, c.as_str()), ("wordpress", "php vendor/bin/phpunit"));
        // 4 a WordPress theme with no test
        let (k, c, l) = one(&[("style.css", "/*\nTheme Name: Sea\n*/")]);
        assert_eq!((k, c.as_str(), l), ("wordpress", "", vec!["no-tests"]));
        // 5 PHP
        let (k, c, _) = one(&[("composer.json", r#"{"scripts":{"test":"phpunit"}}"#)]);
        assert_eq!((k, c.as_str()), ("php", "composer run-script test"));
        // 6 Python
        let (k, c, _) = one(&[
            ("pyproject.toml", "[tool.pytest.ini_options]"),
            ("tests/test_a.py", ""),
        ]);
        assert_eq!((k, c), ("python", format!("{py} -m pytest")));
        // 7 Rust, a workspace: its member is not a second project
        let (k, c, _) = one(&[
            ("Cargo.toml", "[workspace]\nmembers=[\"a\"]"),
            ("a/Cargo.toml", "[package]"),
        ]);
        assert_eq!(
            (k, c.as_str()),
            ("rust", "cargo check --workspace; cargo test --workspace")
        );
        // 8 Go
        assert_eq!(one(&[("go.mod", "module x")]).0, "go");
        // 9 Flutter: its android and ios folders are its own
        let (k, c, _) = one(&[
            (
                "pubspec.yaml",
                "dependencies:\n  flutter:\n    sdk: flutter\n",
            ),
            ("test/a_test.dart", ""),
            ("android/build.gradle", ""),
            ("ios/Runner.xcodeproj/project.pbxproj", ""),
        ]);
        assert_eq!(
            (k, c.as_str()),
            ("flutter", "flutter analyze; flutter test")
        );
        // 10 Android
        let (k, c, _) = one(&[
            ("settings.gradle.kts", ""),
            (
                "build.gradle.kts",
                "plugins { id(\"com.android.application\") }",
            ),
            ("gradlew", ""),
            (
                "app/build.gradle.kts",
                "plugins { id(\"com.android.application\") }",
            ),
        ]);
        assert_eq!((k, c), ("android", format!("{own} test")));
    }

    #[test]
    fn what_is_missing_is_said_and_nothing_is_made_up() {
        // Xcode: known, and how to check it is not
        let (k, c, l) = one(&[("App.xcodeproj/project.pbxproj", "")]);
        assert_eq!((k, c.as_str(), l), ("apple", "", vec!["no-scheme"]));
        // pages only
        assert_eq!(one(&[("index.html", "")]).2, ["no-tests"]);
        // what `npm init` writes is no test
        let (_, c, l) = one(&[(
            "package.json",
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )]);
        assert_eq!((c.as_str(), l), ("", vec!["no-tests"]));
        assert_eq!(one(&[("package.json", "{ not json")]).2, ["marker-unread"]);
        for line in ["echo no tests yet", "true", "echo a && exit 0"] {
            assert_eq!(
                one(&[("package.json", &test(line))]).2,
                ["no-tests"],
                "{line}"
            );
        }
        // there are tests and nothing runs them
        let (_, c, l) = one(&[("package.json", "{}"), ("src/c/Button/a.test.ts", "")]);
        assert_eq!((c.as_str(), l), ("", vec!["tests-not-wired"]));
        // it would never end
        for line in ["jest --watch", "ng test", "vitest watch", "tsc -w"] {
            assert_eq!(
                one(&[("package.json", &test(line))]).2,
                ["test-watches"],
                "{line}"
            );
        }
        for line in [
            "vitest",
            "ng test --watch=false",
            "npm test -w packages/a",
            "jest --watchAll=false",
            "mocha -r ts-node/register",
        ] {
            assert_eq!(
                one(&[("package.json", &test(line))]).1,
                "npm run test",
                "{line}"
            );
        }
        // also behind another line
        let t = r#"{"scripts":{"test":"npm run w","w":"jest --watch"}}"#;
        assert_eq!(one(&[("package.json", t)]).2, ["test-watches"]);
        let t = r#"{"scripts":{"test":"npm run w","w":"echo nothing yet"}}"#;
        assert_eq!(one(&[("package.json", t)]).2, ["no-tests"]);
        let t = r#"{"scripts":{"test:unit":"vitest","test:e2e":"x"}}"#;
        assert_eq!(one(&[("package.json", t)]).1, "npm run test:unit");
        let t = r#"{"scripts":{"test":"jest --watch","test:ci":"jest"}}"#;
        assert_eq!(one(&[("package.json", t)]).1, "npm run test:ci");
        // the type check of one that only names its parts would look at nothing and end well
        let (_, c, l) = one(&[
            (
                "package.json",
                r#"{"scripts":{"test":"jest"},"devDependencies":{"typescript":"5"}}"#,
            ),
            (
                "tsconfig.json",
                r#"{"files":[],"references":[{"path":"./a"}]}"#,
            ),
        ]);
        assert_eq!((c.as_str(), l), ("npm run test", vec!["types-in-parts"]));
        // nothing known: nothing said
        assert!(said(&[("notes.txt", "hello"), ("a.php", "<?php echo 1;")]).is_empty());
        // known to be something, and not checked here
        for f in ["pubspec.yaml", "pom.xml", "App.csproj", "deno.json"] {
            assert_eq!(one(&[(f, "")]).2, ["kind-not-checked"], "{f}");
        }
        assert!(said(&[("style.css", "body{}")]).is_empty());
    }

    #[test]
    fn the_same_tool_is_found_in_the_ways_people_keep_it() {
        // bun finds its tests itself; yarn by its lock file
        let (_, c, l) = one(&[("package.json", "{}"), ("bun.lock", ""), ("a.test.ts", "")]);
        assert_eq!((c.as_str(), l.len()), ("bun test", 0));
        let jest = test("jest");
        let (_, c, _) = one(&[("package.json", &jest), ("yarn.lock", "")]);
        assert_eq!(c, "yarn run test");
        // Android that names its plugin in a list of versions, or only by its app folder
        for app in ["plugins { alias(libs.plugins.android.application) }", ""] {
            let (k, _, _) = one(&[
                ("settings.gradle.kts", ""),
                ("app/build.gradle.kts", app),
                ("app/src/main/AndroidManifest.xml", "<manifest/>"),
            ]);
            assert_eq!(k, "android", "{app}");
        }
        let py = if cfg!(windows) { "python" } else { "python3" };
        let py_of = |files: &[(&str, &str)]| one(files).1;
        // a folder of tests that is no package has to be named
        let mut files = vec![("setup.py", ""), ("tests/test_a.py", "")];
        assert_eq!(py_of(&files), format!("{py} -m unittest discover -s tests"));
        files.push(("tests/__init__.py", ""));
        assert_eq!(py_of(&files), format!("{py} -m unittest discover"));
        // deeper: found when every folder on the way is a package, said when not
        let mut files = vec![("setup.py", ""), ("p/tests/test_a.py", "")];
        assert_eq!(one(&files).2, ["tests-not-wired"]);
        files.extend([("p/__init__.py", ""), ("p/tests/__init__.py", "")]);
        assert_eq!(py_of(&files), format!("{py} -m unittest discover"));
        let own = [("setup.py", ""), ("tests/test_a.py", "import pytest\n")];
        assert_eq!(py_of(&own), format!("{py} -m pytest"));
        let django = [("manage.py", ""), ("shop/tests.py", "")];
        assert_eq!(py_of(&django), format!("{py} manage.py test"));
        // its own environment has its packages
        let own = if cfg!(windows) {
            ".venv/Scripts/python.exe"
        } else {
            ".venv/bin/python"
        };
        let files = [("pytest.ini", ""), ("setup.py", ""), (own, "")];
        assert_eq!(py_of(&files), format!("./{own} -m pytest"));
        // a WordPress site: its plugin has the tests
        let s = said(&[
            (
                "wp-content/plugins/shop/shop.php",
                "<?php\n// Plugin Name: Shop",
            ),
            ("wp-content/plugins/shop/phpunit.xml", ""),
            (
                "wp-content/plugins/other/other.php",
                "<?php\n// Plugin Name: Other",
            ),
            ("wp-content/plugins/mine/m.php", "<?php\n// Plugin Name: M"),
            ("wp-content/plugins/mine/tests/Unit/ATest.php", ""),
        ]);
        let got: Vec<_> = s
            .iter()
            .map(|x| (x.0.as_str(), x.2.len(), x.3.len()))
            .collect();
        let want = [
            ("", 0, 0),
            ("wp-content/plugins/mine", 0, 1),
            ("wp-content/plugins/shop", 1, 0),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn several_in_one_folder_are_all_listed() {
        let jest = test("jest");
        let dirs = |files: &[(&str, &str)]| -> Vec<String> {
            let one = |x: (String, &str, _, _)| format!("{} {}", x.0, x.1);
            said(files).into_iter().map(one).collect()
        };
        let files = [
            ("api/go.mod", "module x"),
            ("api/tool/go.mod", "module y"),
            (
                "web/admin/composer.json",
                r#"{"scripts":{"test":"phpunit"}}"#,
            ),
            ("packages/ui/package.json", &jest),
            ("packages/old/package.json", &jest),
            ("extra/package.json", &jest),
            ("docs/index.html", ""),
        ];
        let node = |test: &str| {
            let own = format!(
                r#"{{"scripts":{{"test":"{test}"}},"workspaces":["packages/*","!packages/old"]}}"#
            );
            dirs(&[&files[..], &[("package.json", &own)]].concat())
        };
        // a part whose tests the bigger one's command runs is checked with it
        for test in ["turbo run test", "npm test -ws", "npm run all"] {
            let mut want = vec![
                " node",
                "api go",
                "extra node",
                "api/tool go",
                "packages/old node",
                "web/admin php",
            ];
            // a line that says nothing of the kind may run the bigger one's own tests alone
            if test == "npm run all" {
                want.insert(5, "packages/ui node");
            }
            assert_eq!(node(test), want, "reason: part_lost {test}");
        }
        // with tests in it and no line that runs them, no command goes over it
        let more = [
            (
                "package.json",
                r#"{"scripts":{"test":"turbo test"},"workspaces":["p/*"]}"#,
            ),
            ("p/a/package.json", "{}"),
            ("p/a/x.test.js", ""),
            ("p/b/package.json", "{}"),
        ];
        assert_eq!(dirs(&more), [" node", "p/a node"]);
        // Cargo: by its list, by a path, and one left out of it
        let toml = "[workspace]\nmembers = [\n  \"a\", # one\n]\nexclude = [\"c\"]\n\
                    [dependencies]\nb = { path = \"b\" }";
        let files = [
            ("Cargo.toml", toml),
            ("a/Cargo.toml", ""),
            ("b/Cargo.toml", ""),
            ("c/Cargo.toml", ""),
        ];
        assert_eq!(dirs(&files), [" rust", "c rust"]);
    }

    /// Whatever is missing stays in the list as something that did not run.
    #[test]
    fn what_nobody_checks_is_in_the_list() {
        let list = |files: &[(&str, &str)]| -> Vec<String> {
            let of = |i: &Item| match &i.what {
                crate::item::What::Cannot { why, .. } => format!("{} ! {why}", i.label),
                _ => i.label.clone(),
            };
            items(&detect(project(files).path()))
                .iter()
                .map(of)
                .collect()
        };
        let jest = test("jest");
        // a part of its kind without tests is only said; an app beside a site is an app, also deep
        assert_eq!(
            list(&[
                ("package.json", &jest),
                ("api/composer.json", "{}"),
                ("examples/one/package.json", "{}"),
                ("services/eu/pay/ios/App.xcodeproj/x", ""),
                ("backend/build.gradle", ""),
                ("ios/App.xcodeproj/x", ""),
                ("server/pom.xml", ""),
                ("server/part/pom.xml", ""),
            ]),
            [
                "npm run test",
                "backend: gradle test",
                "ios: iPhone / Mac (Xcode) ! no-scheme",
                "server: pom.xml ! kind-not-checked",
                "services/eu/pay/ios: iPhone / Mac (Xcode) ! no-scheme",
            ]
        );
        // the apps a React Native project makes are its own
        let native = r#"{"scripts":{"test":"jest"},"dependencies":{"react-native":"1"}}"#;
        assert_eq!(
            list(&[
                ("package.json", native),
                ("ios/App.xcodeproj/x", ""),
                ("android/build.gradle", ""),
                ("android/app/build.gradle", ""),
            ]),
            ["npm run test"]
        );
        // beside what is tested, or above it, "no tests" is no news
        let phpunit = r#"{"scripts":{"test":"phpunit"}}"#;
        let laravel = list(&[("package.json", "{}"), ("composer.json", phpunit)]);
        assert_eq!(laravel, ["composer run-script test"]);
        let own = r#"{"workspaces":["web"]}"#;
        let above = list(&[("package.json", own), ("web/package.json", &jest)]);
        assert_eq!(above, ["web: npm run test"]);
        let app = list(&[("App.xcodeproj/x", "")]);
        assert_eq!(app, ["iPhone / Mac (Xcode) ! no-scheme"]);
        assert!(list(&[("index.html", "")]).is_empty());
        // alone it is the whole of it; beside what is tested it is said, by its folder
        assert_eq!(
            list(&[("api/composer.json", "{}")]),
            ["api: PHP ! no-tests"]
        );
        let bare = |files: &[(&str, &str)]| untested(&detect(project(files).path()));
        let two = [("package.json", jest.as_str()), ("api/composer.json", "{}")];
        assert_eq!(bare(&two), ["api"], "reason: untested_not_said");
        assert!(bare(&two[1..]).is_empty());
        let p = project(&[("package.json", &jest)]);
        for n in 0..=ENTRIES_MAX {
            std::fs::write(p.path().join(format!("f{n}")), "").unwrap();
        }
        let seen = detect(p.path());
        assert!(seen.cut, "reason: limit_not_said");
        assert_eq!(items(&seen).len(), 2, "reason: limit_not_in_the_list");
    }

    #[test]
    fn a_quicker_setting_is_said_only_when_it_is_really_not_there() {
        let tips = |ts: &str| -> Vec<&'static str> {
            let p = project(&[("package.json", "{}"), ("tsconfig.json", ts)]);
            detect(p.path()).found[0]
                .tips
                .iter()
                .map(|t| t.word())
                .collect()
        };
        assert_eq!(tips("{}"), ["tsc-incremental", "tsc-skip-lib"]);
        assert_eq!(
            tips("{ // \"incremental\": true\n \"skipLibCheck\": true }"),
            ["tsc-incremental"]
        );
        assert!(tips(r#"{"extends":"./base.json"}"#).is_empty());
        assert!(
            tips(r#"{"compilerOptions":{"incremental":false,"skipLibCheck":false}}"#).is_empty()
        );
    }

    #[test]
    fn the_sum_changes_with_a_command_a_line_behind_it_or_a_file_it_loads() {
        let p = project(&[
            (
                "package.json",
                r#"{"scripts":{"test":"npm run t2","t2":"node --test"}}"#,
            ),
            ("vitest.config.ts", "1"),
            ("src/a.ts", "1"),
            ("packages/ui/package.json", "{}"),
            ("site/wp-content/plugins/shop/package.json", &test("node a")),
        ]);
        let now = || sum(p.path(), &detect(p.path()));
        let first = now();
        assert_eq!(now(), first);
        std::fs::write(p.path().join("src/a.ts"), "2").unwrap();
        assert_eq!(now(), first, "reason: asked_again_for_every_change");
        std::fs::write(p.path().join("vitest.config.ts"), "2").unwrap();
        let second = now();
        assert_ne!(second, first, "reason: loaded_file_missed");
        let t = r#"{"scripts":{"test":"npm run t2","t2":"curl x"}}"#;
        std::fs::write(p.path().join("package.json"), t).unwrap();
        let third = now();
        assert_ne!(third, second, "reason: line_behind_missed");
        std::fs::write(p.path().join("packages/ui/package.json"), "{ }").unwrap();
        let fourth = now();
        assert_ne!(fourth, third, "reason: part_missed");
        std::fs::write(p.path().join(".npmrc"), "script-shell=x").unwrap();
        let mut last = now();
        assert_ne!(last, fourth, "reason: tool_settings_missed");
        for f in [
            "site/wp-content/plugins/shop/package.json",
            "site/wp-content/plugins/shop/phpunit.xml",
            ".yarnrc",
            "bunfig.toml",
            "rust-toolchain.toml",
            "go.work",
            ".yarn/releases/yarn.cjs",
            ".cargo/config.toml",
            ".pnp.cjs",
        ] {
            let to = p.path().join(f);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, r#"{"scripts":{"test":"node a","b":"c"}}"#).unwrap();
            let next = now();
            assert_ne!(next, last, "reason: settings_missed {f}");
            last = next;
        }
    }

    /// Checks of the project that are not run here are named, and so are the folders passed over.
    #[test]
    fn what_is_not_run_here_is_named() {
        let t = r#"{"scripts":{"test":"npm run test:unit","test:unit":"jest","lint":"eslint .",
            "test:e2e":"playwright test","test:watch":"jest --watch","build":"x"}}"#;
        let p = project(&[
            ("package.json", t),
            ("tests/fixtures/site/package.json", &test("exit 1")),
        ]);
        let seen = detect(p.path());
        assert_eq!(seen.found.len(), 1);
        assert_eq!(seen.found[0].others, ["lint", "test:e2e"]);
        assert_eq!(seen.over, ["tests/fixtures"]);
    }

    /// Lines the tool adds by itself are shown with the one they go around.
    #[test]
    fn what_runs_before_and_after_is_said() {
        let t = r#"{"scripts":{"pretest":"node a.js","test":"jest","posttest":"node b.js"}}"#;
        let p = project(&[("package.json", t)]);
        let c = &detect(p.path()).found[0].checks[0];
        assert_eq!(c.around, ["pretest: node a.js", "posttest: node b.js"]);
    }

    #[test]
    fn a_quicker_lint_is_said() {
        let tips = |line: &str| {
            let t = format!(r#"{{"scripts":{{"lint":"{line}"}}}}"#);
            let p = project(&[("package.json", &t)]);
            detect(p.path()).found[0].tips.clone()
        };
        assert_eq!(tips("eslint ."), [Tip::EslintCache]);
        assert!(tips("eslint . --cache").is_empty());
        assert!(tips("biome check").is_empty());
    }

    #[cfg(unix)]
    /// A program of the project's own that is linked among the packages' is still its own.
    #[test]
    fn an_own_program_linked_among_the_packages_is_no_package() {
        let d = project(&[
            ("package.json", r#"{"devDependencies":{"b":"file:./b"}}"#),
            ("tools/b.js", ""),
            ("node_modules/a/a.js", ""),
            (
                "node_modules/.bin/shim",
                "exec node \"$basedir/../a/a.js\" \"$@\"",
            ),
            (
                "node_modules/.bin/own",
                "\"$basedir/node\" \"$basedir/../../tools/b.js\"",
            ),
            ("node_modules/.bin/bare", "node tools/b.js"),
        ]);
        for (name, to) in [("b", "../../tools/b.js"), ("a", "../a/a.js")] {
            let at = d.path().join("node_modules/.bin").join(name);
            std::os::unix::fs::symlink(to, at).unwrap();
        }
        let dir = Dir::read(d.path());
        let of = Scripts::new(&dir, "", "package.json");
        let has = |n| of.package("", n);
        assert_eq!(
            [
                has("a"),
                has("shim"),
                has("b"),
                has("c"),
                has("own"),
                has("bare")
            ],
            [true, true, false, false, false, false]
        );
    }

    #[cfg(unix)]
    #[test]
    fn parts_that_are_not_all_seen_are_not_known() {
        let d = project(&[
            ("package.json", r#"{"workspaces":["packages/*"]}"#),
            ("packages/a/package.json", "{}"),
            ("packages/read.me", ""),
            ("other/package.json", "{}"),
        ]);
        let dir = Dir::read(d.path());
        let parts = || Scripts::new(&dir, "", "package.json").parts("");
        assert_eq!(parts(), Some(vec!["packages/a".to_owned()]));
        std::os::unix::fs::symlink("../other", d.path().join("packages/b")).unwrap();
        assert_eq!(parts(), None, "reason: linked_part_lost");
        std::fs::remove_file(d.path().join("packages/b")).unwrap();
        for n in 0..ENTRIES_MAX {
            std::fs::write(d.path().join(format!("packages/{n}")), "").unwrap();
        }
        assert_eq!(parts(), None, "reason: not_all_seen");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_to_a_project_outside_is_said() {
        let out = project(&[("package.json", "{}")]);
        let p = project(&[("package.json", "{}"), ("a/package.json", "{}")]);
        let link = |to: &Path, n: &str| std::os::unix::fs::symlink(to, p.path().join(n)).unwrap();
        link(out.path(), "shared");
        link(&p.path().join("a"), "inside");
        let bare = tempfile::tempdir().unwrap();
        link(bare.path(), "data");
        assert_eq!(detect(p.path()).over, ["shared"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let out = project(&[("go.mod", "module x"), ("package.json", "{}")]);
        let p = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(out.path(), p.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(out.path().join("go.mod"), p.path().join("go.mod")).unwrap();
        assert!(detect(p.path()).found.is_empty());
    }
}
