//! `aib-xtask docs-only-ci [ROOT]` (ebab8 12-05): the checks of the 1.x Python test
//! `aib/tests/test-docs-only-ci-1ced7-1108.py`, moved to Rust (Andy 11-13: no new or changed Python).
//!
//! What it guards (11-08 PROPOSAL-19 and 11-09, 1ced7 / a63ab):
//! - `aib/tools/release/docs_only.py` (frozen 1.x tool; still run by ci.yml `docs` and aibd.yml
//!   `changes`): the docs whitelist, `decide` / `check` / `rust-ci` / `md-tests` / `rust-tests`.
//!   The tool is run as a process (`python3 -I docs_only.py ...`) on throwaway git repositories,
//!   never imported or rewritten here; its lists are read as text.
//! - no code or test names a whitelisted doc (such a doc would not be "docs only");
//! - every Python test that reads crates/ / Cargo.* or scans .md files is on the tool's lists;
//! - every scripts/* path aibd.yml runs (and what those scripts call) is on RUST_CI_PATHS;
//! - aibd.yml: no paths filter; the `changes` job and the `rust` job's cells (a draft pull
//!   request's macOS cell takes the no-op path on ubuntu, ebab8 12-05); every real step gated on RUN;
//! - ci.yml: the `docs` job, its decision snippet and its two list-and-run steps (run with bash),
//!   and the smoke / fresh-machine cells that depend on it.
//!
//! exit: 0 every check passed, 1 a check failed, 2 bad usage.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const TOOL: &str = "aib/tools/release/docs_only.py";
pub const AIBD_YML: &str = ".github/workflows/aibd.yml";
pub const CI_YML: &str = ".github/workflows/ci.yml";
/// This file: it names whitelisted docs on purpose, so the guard skips it.
const SELF_PATH: &str = "xtask/src/docs_only_ci.rs";
/// The 1.x test this replaces. docs_only.py (frozen) still lists it in RUST_READ_TESTS; ci.yml's
/// Rust-only step skips it while it is gone, and this check allows that one stale entry.
pub const RETIRED: &str = "aib/tests/test-docs-only-ci-1ced7-1108.py";

/// Where the guard looks for code / tests naming a whitelisted doc (the .md files themselves
/// are not scanned).
const SCAN_ROOTS: [&str; 14] = [
    "tests/",
    "aib/tests/",
    "aib/src/",
    "aib/tools/",
    "aib/policy/",
    "aib/i18n/",
    "crates/",
    "xtask/",
    "scripts/",
    "bin/",
    "extensions/",
    ".github/",
    "install.sh",
    "pyproject.toml",
];
/// Mentions already read and known not to read the file (a comment pointing at it). A new
/// entry needs its reason.
const SCAN_ALLOW: [(&str, &str, &str); 1] = [(
    "aib/src/cockpit/se_vault.py",
    "CF-GRANT.md",
    "a docstring says see docs/CF-GRANT.md; the file is not read",
)];
const SCAN_SKIP: [&str; 2] = [TOOL, SELF_PATH];

/// The `rust` job's runs-on must start with this (whitespace collapsed): no Rust path, or the
/// macOS cell of a draft pull request ⇒ ubuntu, before any self-hosted / macOS choice.
pub const RUST_RUNS_ON_START: &str = "${{ (needs.changes.outputs.run == 'false' || (matrix.os == 'macos-latest' && needs.changes.outputs.mac == 'false')) && 'ubuntu-latest' ||";
/// The `rust` job's RUN line (job env): the same condition as runs-on, the other way round.
pub const RUST_RUN_LINE: &str = "      RUN: ${{ needs.changes.outputs.run != 'false' && (matrix.os != 'macos-latest' || needs.changes.outputs.mac != 'false') }}";
/// The `changes` job's `mac` output: 'false' only on a draft pull request.
pub const MAC_OUTPUT_LINE: &str = "      mac: ${{ (github.event_name == 'pull_request' && github.event.pull_request.draft) && 'false' || 'true' }}";

type Res = Result<(), String>;

macro_rules! ensure {
    ($c:expr, $($m:tt)+) => {
        if !$c {
            return Err(format!($($m)+));
        }
    };
}

#[cfg(windows)]
const DEVNULL: &str = "nul";
#[cfg(not(windows))]
const DEVNULL: &str = "/dev/null";

fn git_env(cmd: &mut Command) -> &mut Command {
    cmd.env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_CONFIG_GLOBAL", DEVNULL)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
}

fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let o = git_env(Command::new("git").arg("-C").arg(cwd).args(args))
        .output()
        .map_err(|e| format!("git {args:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git {args:?} in {}: rc {:?}: {}",
            cwd.display(),
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// `git ls-files` of the repository (NUL-separated, so no quoted names).
fn ls_files(root: &Path) -> Result<Vec<String>, String> {
    let o = git_env(
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["ls-files", "-z"]),
    )
    .output()
    .map_err(|e| format!("git ls-files: {e}"))?;
    ensure!(
        o.status.success(),
        "git ls-files in {} failed",
        root.display()
    );
    Ok(String::from_utf8_lossy(&o.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect())
}

/// One run of the tool.
#[derive(Debug)]
struct Cli {
    rc: i32,
    out: String,
    err: String,
}

impl Cli {
    fn lines(&self) -> Vec<&str> {
        self.out.lines().collect()
    }
}

fn cli(tool: &Path, args: &[&str]) -> Result<Cli, String> {
    let o = git_env(Command::new("python3").arg("-I").arg(tool).args(args))
        .output()
        .map_err(|e| format!("python3 -I {} {args:?}: {e}", tool.display()))?;
    Ok(Cli {
        rc: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    })
}

/// A temporary folder, removed on drop.
struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Result<Self, String> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("aib-docs-only-ci-{}-{n}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Self(p))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(dir: &Path, rel: &str, data: &[u8]) -> Res {
    let p = dir.join(rel);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))
}

/// A throwaway git repository at `<tmp>/r` (not yet initialised).
struct Repo {
    _t: Tmp,
    r: PathBuf,
}

impl Repo {
    fn new(tag: &str) -> Result<Self, String> {
        let t = Tmp::new(tag)?;
        let r = t.0.join("r");
        std::fs::create_dir_all(&r).map_err(|e| format!("{}: {e}", r.display()))?;
        Ok(Self { _t: t, r })
    }
    fn git(&self, args: &[&str]) -> Result<String, String> {
        git(&self.r, args)
    }
    fn init(&self) -> Res {
        self.git(&["init", "-q", "-b", "main"]).map(drop)
    }
    fn put(&self, rel: &str, data: &[u8]) -> Res {
        put(&self.r, rel, data)
    }
    fn mkdir(&self, rel: &str) -> Res {
        let p = self.r.join(rel);
        std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))
    }
    fn commit_all(&self, msg: &str) -> Result<String, String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "-qm", msg])?;
        self.git(&["rev-parse", "HEAD"])
    }
    fn root(&self) -> &str {
        self.r.to_str().unwrap_or("")
    }
}

/// Paths a check needs: the repository and the tool to run.
pub struct Ctx {
    pub root: PathBuf,
    pub tool: PathBuf,
}

impl Ctx {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            tool: root.join(TOOL),
        }
    }
    fn read(&self, rel: &str) -> Result<String, String> {
        std::fs::read_to_string(self.root.join(rel)).map_err(|e| format!("{rel}: {e}"))
    }
    fn py(&self) -> Result<String, String> {
        self.read(TOOL)
    }
    fn list(&self, name: &str) -> Result<Vec<String>, String> {
        py_tuple(&self.py()?, name).ok_or_else(|| format!("{name} = (...) not found in {TOOL}"))
    }
}

/// `decide` output as (docs_only, rust_only); anything but rc 0 and exactly the two lines is an error.
fn parse_decide(c: &Cli) -> Result<(bool, bool), String> {
    let l = c.lines();
    let b = |line: &str, key: &str| match line.strip_prefix(key) {
        Some("=true") => Some(true),
        Some("=false") => Some(false),
        _ => None,
    };
    match (c.rc, l.as_slice()) {
        (0, [d, r]) => match (b(d, "docs_only"), b(r, "rust_only")) {
            (Some(d), Some(r)) => Ok((d, r)),
            _ => Err(format!("decide printed {:?}", c.out)),
        },
        _ => Err(format!(
            "decide rc {} printed {:?} ({})",
            c.rc,
            c.out,
            c.err.trim()
        )),
    }
}

fn parse_rust_ci(c: &Cli) -> Result<bool, String> {
    match (c.rc, c.out.trim()) {
        (0, "rust_ci=true") => Ok(true),
        (0, "rust_ci=false") => Ok(false),
        _ => Err(format!(
            "rust-ci rc {} printed {:?} ({})",
            c.rc,
            c.out,
            c.err.trim()
        )),
    }
}

const UNREADABLE: &str = "0000000000000000000000000000000000000000";

/// One repository with a base commit; each probe commits a set of files on top of the base.
struct Probe {
    repo: Repo,
    base: String,
}

impl Probe {
    fn new() -> Result<Self, String> {
        let repo = Repo::new("probe")?;
        repo.init()?;
        repo.put("seed.txt", b"seed\n")?;
        let base = repo.commit_all("base")?;
        Ok(Self { repo, base })
    }
    fn head(&self, files: &[&str]) -> Result<String, String> {
        self.repo.git(&["checkout", "-q", "--detach", &self.base])?;
        for f in files {
            self.repo.put(f, b"x\n")?;
        }
        self.repo.git(&["add", "-A"])?;
        self.repo
            .git(&["commit", "-q", "--allow-empty", "-m", "c"])?;
        let head = self.repo.git(&["rev-parse", "HEAD"])?;
        let listed = self
            .repo
            .git(&["diff", "--no-renames", "--name-only", &self.base, &head])?;
        let mut want: Vec<&str> = files.to_vec();
        want.sort_unstable();
        want.dedup();
        let mut got: Vec<&str> = listed.lines().collect();
        got.sort_unstable();
        ensure!(got == want, "probe commit lists {got:?}, wanted {want:?}");
        Ok(head)
    }
    /// `decide` on a change of exactly these files.
    fn decide(&self, tool: &Path, event: &str, files: &[&str]) -> Result<(bool, bool), String> {
        let head = self.head(files)?;
        self.decide_at(tool, event, &self.base.clone(), &head)
    }
    fn decide_at(
        &self,
        tool: &Path,
        event: &str,
        base: &str,
        head: &str,
    ) -> Result<(bool, bool), String> {
        let c = cli(
            tool,
            &[
                "decide",
                "--event",
                event,
                "--base",
                base,
                "--head",
                head,
                "--root",
                self.repo.root(),
            ],
        )?;
        parse_decide(&c).map_err(|e| format!("{event} {base}..{head}: {e}"))
    }
    fn rust_ci(&self, tool: &Path, event: &str, files: &[&str]) -> Result<bool, String> {
        let head = self.head(files)?;
        self.rust_ci_at(tool, event, &self.base.clone(), &head)
    }
    fn rust_ci_at(&self, tool: &Path, event: &str, base: &str, head: &str) -> Result<bool, String> {
        let c = cli(
            tool,
            &[
                "rust-ci",
                "--event",
                event,
                "--base",
                base,
                "--head",
                head,
                "--root",
                self.repo.root(),
            ],
        )?;
        parse_rust_ci(&c)
    }
}

// ---------------------------------------------------------------------------------------------
// Text helpers (pure; unit tested below)

/// The quoted strings of one top-level `NAME = (…)` tuple in a Python file.
pub fn py_tuple(py: &str, name: &str) -> Option<Vec<String>> {
    let start = py.find(&format!("\n{name} = ("))?;
    let body = &py[start + 1..];
    // one-line `NAME = ("a", "b")` ends on its own line; a multi-line one at the first `\n)`
    let first = body.lines().next().unwrap_or("");
    let end = if first
        .split('#')
        .next()
        .unwrap_or("")
        .trim_end()
        .ends_with(')')
    {
        first.len()
    } else {
        body.find("\n)")?
    };
    let mut out = Vec::new();
    for line in body[..end].lines() {
        let code = line.split('#').next().unwrap_or("");
        let mut rest = code;
        while let Some(a) = rest.find('"') {
            let after = &rest[a + 1..];
            let Some(b) = after.find('"') else { break };
            out.push(after[..b].to_owned());
            rest = &after[b + 1..];
        }
    }
    Some(out)
}

/// The whitelisted file names `text` mentions (by the bare file name, which catches
/// `"docs/X.md"`, `ROOT / "docs" / "X.md"` and `join("docs", "X.md")` alike), sorted.
pub fn mentions<'a>(text: &str, names: &BTreeSet<&'a str>) -> Vec<&'a str> {
    names.iter().copied().filter(|n| text.contains(n)).collect()
}

/// The message of a red guard: the line to paste for each hit, both ways to fix it.
pub fn fix_lines(hits: &[(String, String)], docs: &[String]) -> String {
    let mut out = vec![format!(
        "these files are named by code / tests. The code really reads it => add the DOC_EXCLUDE line to {TOOL} \
         (frozen Python: needs Andy's exception); only a comment names it => add the SCAN_ALLOW line to {SELF_PATH}."
    )];
    for (f, n) in hits {
        out.push(format!("- {f} mentions {n}"));
        let mut ds: Vec<&String> = docs
            .iter()
            .filter(|d| d.rsplit('/').next() == Some(n.as_str()))
            .collect();
        ds.sort();
        for d in ds {
            out.push(format!(
                "    DOC_EXCLUDE:  \"{d}\",  # {f} <how it reads it>"
            ));
        }
        out.push(format!(
            "    SCAN_ALLOW:   (\"{f}\", \"{n}\", \"<why it is only a comment>\"),"
        ));
    }
    out.join("\n")
}

fn quoted(text: &str, word: &str) -> bool {
    ['"', '\''].iter().any(|a| {
        ['"', '\'']
            .iter()
            .any(|b| text.contains(&format!("{a}{word}{b}")))
    })
}

/// The Python test's `RUST_MENTION`: `crates/`, `"crates"`, `Cargo.toml` / `Cargo.lock`, `".rs"`.
pub fn rust_mention(text: &str) -> bool {
    text.contains("crates/")
        || quoted(text, "crates")
        || text.contains("Cargo.toml")
        || text.contains("Cargo.lock")
        || quoted(text, ".rs")
}

/// A test that scans the repository's .md files: reads `ls-files` and names `".md"`.
pub fn md_scan(text: &str) -> bool {
    text.contains("ls-files") && quoted(text, ".md")
}

fn wordish(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-')
}

fn seg1(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
}

fn segn(c: char) -> bool {
    seg1(c) || c == '*'
}

/// The `scripts/…` paths `text` names: `(?<![\w./-])(?:\./)?(scripts/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.*-]+)*)`,
/// trailing `/` and `.` stripped.
pub fn script_refs(text: &str) -> BTreeSet<String> {
    let c: Vec<char> = text.chars().collect();
    let pre: Vec<char> = "scripts/".chars().collect();
    let free = |i: usize| i == 0 || !wordish(c[i - 1]);
    let mut out = BTreeSet::new();
    let mut last_end = 0usize;
    let mut k = 0usize;
    while k + pre.len() <= c.len() {
        if c[k..k + pre.len()] != pre[..] {
            k += 1;
            continue;
        }
        let start = if free(k) {
            Some(k)
        } else if k >= 2 && c[k - 2] == '.' && c[k - 1] == '/' && free(k - 2) {
            Some(k - 2)
        } else {
            None
        };
        let mut e = k + pre.len();
        let s1 = e;
        while e < c.len() && seg1(c[e]) {
            e += 1;
        }
        match start {
            Some(s) if s >= last_end && e > s1 => {
                while e + 1 < c.len() && c[e] == '/' && segn(c[e + 1]) {
                    e += 1;
                    while e < c.len() && segn(c[e]) {
                        e += 1;
                    }
                }
                let m: String = c[k..e].iter().collect();
                out.insert(m.trim_end_matches(['/', '.']).to_owned());
                last_end = e;
                k = e;
            }
            _ => k += 1,
        }
    }
    out
}

/// One job of a workflow: the text after `  NAME:` up to the next `  job-name:` line (or the end).
pub fn job(yml: &str, name: &str) -> Option<String> {
    let head = format!("  {name}:\n");
    let mut lines = yml.split_inclusive('\n');
    lines.by_ref().find(|l| *l == head)?;
    let mut body = String::new();
    for l in lines {
        if is_job_line(l) {
            break;
        }
        body.push_str(l);
    }
    Some(body)
}

/// `^  [a-z][a-z-]*:\n`
fn is_job_line(l: &str) -> bool {
    let Some(rest) = l.strip_prefix("  ") else {
        return false;
    };
    let Some(name) = rest.strip_suffix(":\n") else {
        return false;
    };
    let mut ch = name.chars();
    ch.next().is_some_and(|c| c.is_ascii_lowercase())
        && ch.all(|c| c.is_ascii_lowercase() || c == '-')
}

/// The `on:` block: the lines after `on:` up to the next line that starts with a non-space.
fn on_block(yml: &str) -> Option<String> {
    let mut it = yml.split_inclusive('\n');
    it.by_ref().find(|l| *l == "on:\n")?;
    let mut body = String::new();
    for l in it {
        if l.chars().next().is_some_and(|c| !c.is_whitespace()) {
            return Some(body);
        }
        body.push_str(l);
    }
    None
}

/// `^    runs-on: (\$\{\{.*?\}\})\n`, whitespace collapsed.
pub fn runs_on_expr(job: &str) -> Option<String> {
    let key = "    runs-on: ${{";
    let at = if job.starts_with(key) {
        0
    } else {
        job.find(&format!("\n{key}"))? + 1
    };
    let s = at + "    runs-on: ".len();
    let end = job[s + 3..].find("}}\n")? + s + 3 + 2;
    Some(job[s..end].split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The steps of a job: after the first `    steps:\n`, cut at every line that starts `      - `.
pub fn steps(job: &str) -> Option<Vec<String>> {
    let at = job.find("    steps:\n")?;
    let mut out: Vec<String> = Vec::new();
    for l in job[at + "    steps:\n".len()..].split_inclusive('\n') {
        if let Some(rest) = l.strip_prefix("      - ") {
            out.push(rest.to_owned());
        } else if let Some(cur) = out.last_mut() {
            cur.push_str(l);
        }
    }
    Some(out)
}

/// The shell lines from `from` through the end of `| tee -a "$GITHUB_OUTPUT"`, each trimmed.
fn snippet(job: &str, from: &str) -> Option<String> {
    let tee = "| tee -a \"$GITHUB_OUTPUT\"";
    let i = job.find(from)?;
    let j = job[i..].find(tee)? + i + tee.len();
    Some(
        job[i..j]
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// The `run: |` script of the step of `job` that contains `marker`, indentation (10) removed.
pub fn step_script(job: &str, marker: &str) -> Option<String> {
    let i = job.find(marker)?;
    let j = job[i..].find("run: |\n")? + i + "run: |\n".len();
    let mut lines = Vec::new();
    for ln in job[j..].lines() {
        if !ln.trim().is_empty() && !ln.starts_with("          ") {
            break;
        }
        lines.push(ln.get(10..).unwrap_or(""));
    }
    Some(lines.join("\n") + "\n")
}

/// Run a GITHUB_OUTPUT snippet with `out` set; what it wrote.
fn run_snippet(snip: &str, out: &str) -> Result<String, String> {
    let t = Tmp::new("gho")?;
    let gho = t.0.join("gho");
    std::fs::write(&gho, "").map_err(|e| format!("{}: {e}", gho.display()))?;
    let p = Command::new("bash")
        .args(["-eo", "pipefail", "-c", snip])
        .env("out", out)
        .env("GITHUB_OUTPUT", &gho)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("bash: {e}"))?;
    ensure!(
        p.status.success(),
        "snippet rc {:?} for out={out:?}: {}",
        p.status.code(),
        String::from_utf8_lossy(&p.stderr)
    );
    std::fs::read_to_string(&gho)
        .map(|s| s.trim().to_owned())
        .map_err(|e| format!("{}: {e}", gho.display()))
}

// ---------------------------------------------------------------------------------------------
// Workflow checks over text (so a unit test can feed a broken copy)

/// aibd.yml `on:`: no paths filter; every pull request and every main push.
pub fn aibd_on(yml: &str) -> Res {
    let on = on_block(yml).ok_or("aibd.yml: no on: block")?;
    ensure!(
        !on.contains("paths"),
        "aibd.yml on: has paths / paths-ignore (a required cell that never starts waits forever)"
    );
    ensure!(
        on.lines().any(|l| l
            .strip_prefix("  pull_request:")
            .is_some_and(|r| r.trim().is_empty())),
        "aibd.yml on: lacks `  pull_request:`"
    );
    let lines: Vec<&str> = on.lines().collect();
    ensure!(
        lines
            .windows(2)
            .any(|w| w[0] == "  push:" && w[1] == "    branches: [main]"),
        "aibd.yml on: lacks `  push:` / `    branches: [main]`"
    );
    Ok(())
}

/// aibd.yml `changes` job and the `rust` job's cells.
pub fn aibd_cells(yml: &str) -> Res {
    let c = job(yml, "changes").ok_or("aibd.yml: no changes job")?;
    ensure!(
        c.contains("git show \"$BASE:$tool\""),
        "changes: the decision script must come from the base first"
    );
    ensure!(
        c.contains("rust-ci --event"),
        "changes: no `rust-ci --event`"
    );
    ensure!(
        c.contains("|| out=rust_ci=true"),
        "changes: a failing script must mean a real run (`|| out=rust_ci=true`)"
    );
    ensure!(
        c.lines().any(|l| l == MAC_OUTPUT_LINE),
        "changes: the mac output line changed; want {MAC_OUTPUT_LINE:?}"
    );
    let r = job(yml, "rust").ok_or("aibd.yml: no rust job")?;
    ensure!(
        r.lines().any(|l| l == "    needs: changes"),
        "rust: `    needs: changes`"
    );
    ensure!(
        r.lines().any(|l| l == "    if: ${{ !cancelled() }}"),
        "rust: `    if: ${{{{ !cancelled() }}}}`"
    );
    ensure!(
        r.contains("os: [macos-latest, windows-latest]"),
        "rust: the cell names rust (macos-latest) / rust (windows-latest) must not change"
    );
    let ro = runs_on_expr(&r).ok_or("rust: no `    runs-on: ${{ ... }}`")?;
    ensure!(
        ro.starts_with(RUST_RUNS_ON_START),
        "rust runs-on must start with {RUST_RUNS_ON_START:?} (no Rust path, or a draft's macOS cell => ubuntu); got {ro:?}"
    );
    ensure!(
        ro.ends_with("|| matrix.os }}"),
        "rust runs-on must end with `|| matrix.os }}}}`: {ro:?}"
    );
    for part in [
        "matrix.os == 'macos-latest' && vars.AIB_MAC_SELFHOSTED == 'on'",
        "github.event_name == 'pull_request'",
        "github.event.pull_request.head.repo.full_name == github.repository",
        "\"ez2-aib-mac\"",
    ] {
        ensure!(ro.contains(part), "rust runs-on lacks {part:?}: {ro:?}");
    }
    ensure!(
        r.contains("key: aibd-${{ matrix.os }}-${{ runner.environment }}-"),
        "rust: the cache key must keep runner.environment (a self-hosted target never feeds GitHub's image)"
    );
    ensure!(
        r.lines().any(|l| l == RUST_RUN_LINE),
        "rust: the RUN line must be {RUST_RUN_LINE:?}"
    );
    ensure!(
        r.contains("if: needs.changes.result != 'success'"),
        "rust: no `if: needs.changes.result != 'success'`"
    );
    let st = steps(&r).ok_or("rust: no `    steps:`")?;
    ensure!(st.len() > 8, "rust: only {} steps", st.len());
    ensure!(
        st[0].contains("exit 1"),
        "rust: the first step must turn the cell red (exit 1)"
    );
    ensure!(
        st[1].contains("if: env.RUN != 'true'"),
        "rust: the second step must be the no-op note (`if: env.RUN != 'true'`)"
    );
    for s in &st[2..] {
        ensure!(
            s.lines().any(|l| l
                .strip_prefix("        if: env.RUN == 'true'")
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(" &&"))),
            "rust: a real step is not gated on `if: env.RUN == 'true'`: {}",
            s.lines().next().unwrap_or("")
        );
    }
    Ok(())
}

/// aibd.yml `changes` decision snippet, run with bash: only a whole `rust_ci=false` line skips.
pub fn aibd_snippet(yml: &str) -> Res {
    let c = job(yml, "changes").ok_or("aibd.yml: no changes job")?;
    let snip =
        snippet(&c, "run=true").ok_or("changes: no `run=true ... | tee -a \"$GITHUB_OUTPUT\"`")?;
    for (out, want) in [
        ("rust_ci=false", "run=false"),
        ("rust_ci=true", "run=true"),
        ("", "run=true"),
        ("rust_ci=falsey", "run=true"),
        (" rust_ci=false", "run=true"),
        ("usage: docs_only ...", "run=true"),
        ("x\nrust_ci=false\n", "run=false"),
    ] {
        let got = run_snippet(&snip, out)?;
        ensure!(
            got == want,
            "changes snippet: out={out:?} gave {got:?}, want {want:?}"
        );
    }
    Ok(())
}

/// ci.yml `docs` decision snippet, run with bash.
pub fn ci_decide_snippet(ci: &str) -> Res {
    let t = job(ci, "docs").ok_or("ci.yml: no docs job")?;
    let snip = snippet(&t, "docs=false; rust=false")
        .ok_or("docs: no `docs=false; rust=false ... | tee -a \"$GITHUB_OUTPUT\"`")?;
    let m = |d: &str, r: &str, l: &str| {
        BTreeMap::from([
            ("docs_only".to_owned(), d.to_owned()),
            ("rust_only".to_owned(), r.to_owned()),
            ("light".to_owned(), l.to_owned()),
        ])
    };
    let f = m("false", "false", "false");
    for (out, want) in [
        (
            "docs_only=false\nrust_only=true",
            m("false", "true", "true"),
        ),
        (
            "docs_only=true\nrust_only=false",
            m("true", "false", "true"),
        ),
        ("docs_only=true\nrust_only=true", m("true", "false", "true")),
        ("docs_only=false", f.clone()),
        ("docs_only=false\nrust_only=truex", f.clone()),
        ("docs_only=false\n rust_only=true", f.clone()),
        ("rust_only=true\n", m("false", "true", "true")),
        ("", f.clone()),
        ("garbage", f.clone()),
    ] {
        let got = run_snippet(&snip, out)?;
        let mut map = BTreeMap::new();
        for l in got.lines() {
            let (k, v) = l
                .split_once('=')
                .ok_or_else(|| format!("docs snippet wrote {l:?}"))?;
            map.insert(k.to_owned(), v.to_owned());
        }
        ensure!(
            map == want,
            "docs snippet: out={out:?} gave {map:?}, want {want:?}"
        );
    }
    Ok(())
}

/// A fake `python3`: `docs_only.py <list>` acts per $LIST_MODE; any other call is a test run
/// (logged, exit $TEST_RC).
const FAKE_PY: &str = r#"#!/bin/sh
# fake python3: `docs_only.py <list>` acts per $LIST_MODE; any other call is a test run (logged, exit $TEST_RC)
case "$1" in
  *docs_only.py)
    case "$LIST_MODE" in
      fail) echo boom >&2; exit 1 ;;
      empty) exit 0 ;;
      missing) echo "no/such/test.py" ;;
      partial) echo "$T1"; exit 1 ;;
      blank) printf ' \t \n\t\n' ;;
      retired) echo "$RETIRED"; echo "$T1" ;;
      *) echo "$T1"; echo "$T2" ;;
    esac ;;
  *) echo "$1" >> "$RAN"; exit "${TEST_RC:-0}" ;;
esac
"#;

#[cfg(unix)]
fn make_exec(p: &Path) -> Res {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(not(unix))]
fn make_exec(_: &Path) -> Res {
    Ok(())
}

/// Run one list-and-run step of ci.yml's docs job with the fake python3: (rc, tests run, log).
fn run_list_step(
    ci: &str,
    marker: &str,
    mode: &str,
    test_rc: i32,
    shell: &[&str],
    retired_present: bool,
) -> Result<(i32, Vec<String>, String), String> {
    let t = job(ci, "docs").ok_or("ci.yml: no docs job")?;
    let script = step_script(&t, marker).ok_or_else(|| format!("docs: no step {marker:?}"))?;
    let td = Tmp::new("steps")?;
    let fb = td.0.join("bin");
    put(&fb, "python3", FAKE_PY.as_bytes())?;
    make_exec(&fb.join("python3"))?;
    put(&td.0, TOOL, b"")?;
    put(&td.0, "t1.py", b"")?;
    put(&td.0, "t2.py", b"")?;
    if retired_present {
        put(&td.0, RETIRED, b"")?;
    }
    let ran = td.0.join("ran.log");
    let path = format!(
        "{}:{}",
        fb.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let p = Command::new(shell[0])
        .args(&shell[1..])
        .arg("-c")
        .arg(&script)
        .current_dir(&td.0)
        .env("PATH", path)
        .env("LIST_MODE", mode)
        .env("TEST_RC", test_rc.to_string())
        .env("RAN", &ran)
        .env("T1", "t1.py")
        .env("T2", "t2.py")
        .env("RETIRED", RETIRED)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{shell:?}: {e}"))?;
    let got = std::fs::read_to_string(&ran)
        .map(|s| s.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&p.stdout),
        String::from_utf8_lossy(&p.stderr)
    );
    Ok((p.status.code().unwrap_or(-1), got, log))
}

const MD_STEP: &str = "name: tests main runs over .md files";
const RUST_STEP: &str = "name: Python tests that read crates/ or Cargo.*";

/// bb7dc #538 High: a list command that fails / prints nothing / names a missing file turns the
/// step red, with or without `bash -e`; one red test still lets the others run.
pub fn ci_list_steps(ci: &str) -> Res {
    for marker in [MD_STEP, RUST_STEP] {
        let (rc, got, log) = run_list_step(ci, marker, "ok", 0, &["bash", "-e"], false)?;
        ensure!(
            rc == 0 && got == ["t1.py", "t2.py"],
            "{marker} ok: rc {rc}, ran {got:?}\n{log}"
        );
        let (rc, got, log) = run_list_step(ci, marker, "ok", 1, &["bash", "-e"], false)?;
        ensure!(
            rc != 0,
            "{marker}: a red test must turn the step red\n{log}"
        );
        ensure!(
            got == ["t1.py", "t2.py"],
            "{marker}: one red test must still run the others: ran {got:?}\n{log}"
        );
        for shell in [&["bash", "-e"][..], &["bash"][..]] {
            for mode in ["fail", "empty", "missing", "partial", "blank"] {
                let (rc, got, log) = run_list_step(ci, marker, mode, 0, shell, false)?;
                ensure!(
                    rc != 0,
                    "{marker} {shell:?}: list {mode} must be red, not green with nothing run\n{log}"
                );
                ensure!(got.is_empty(), "{marker} {mode}: ran {got:?}\n{log}");
            }
        }
    }
    // the retired 1.x test: skipped only by the Rust-only step and only while it is gone
    let (rc, got, log) = run_list_step(ci, RUST_STEP, "retired", 0, &["bash"], false)?;
    ensure!(
        rc == 0 && got == ["t1.py"],
        "Rust-only step must skip the retired {RETIRED} while it is gone: rc {rc}, ran {got:?}\n{log}"
    );
    let (rc, got, log) = run_list_step(ci, RUST_STEP, "retired", 0, &["bash"], true)?;
    ensure!(
        rc == 0 && got == [RETIRED, "t1.py"],
        "Rust-only step must run {RETIRED} when it exists: rc {rc}, ran {got:?}\n{log}"
    );
    let (rc, _, log) = run_list_step(ci, MD_STEP, "retired", 0, &["bash"], false)?;
    ensure!(
        rc != 0,
        "the .md step must not skip a missing {RETIRED}\n{log}"
    );
    Ok(())
}

/// ci.yml `docs` job text.
pub fn ci_docs_job(ci: &str) -> Res {
    let t = job(ci, "docs").ok_or("ci.yml: no docs job")?;
    for (s, why) in [
        ("runs-on: ubuntu-latest", ""),
        ("fetch-depth: 0", ""),
        (
            "git show \"$BASE:$tool\"",
            "the decision script must come from the base first",
        ),
        ("|| out=docs_only=false", "a failing script means false"),
        ("docs=false; rust=false", "no whole =true line means false"),
        ("docs_only.py check", ""),
        ("if: steps.d.outputs.light == 'true'", ""),
        ("if: steps.d.outputs.docs_only == 'true'", ""),
        (
            "docs_only.py rust-tests",
            "a Rust-only change runs the tests that read crates/",
        ),
        ("if: steps.d.outputs.rust_only == 'true'", ""),
        ("light: ${{ steps.d.outputs.light }}", ""),
        (
            "docs_only.py md-tests",
            "a docs-only change runs main's .md scanning tests",
        ),
        ("python3 \"$t\" || {", ""),
        (
            "cargo run -q --locked -p aib-xtask -- docs-only-ci",
            "these checks run in the docs job",
        ),
    ] {
        ensure!(t.contains(s), "ci.yml docs job lacks {s:?} {why}");
    }
    // the docs-only-ci step runs on every event: no `if:` between its name and its run line
    let i = t
        .find("aib-xtask docs-only-ci;")
        .ok_or("ci.yml docs job: no docs-only-ci step")?;
    let j = t[i..]
        .find("cargo run -q --locked -p aib-xtask -- docs-only-ci")
        .ok_or("ci.yml docs job: the docs-only-ci step does not run it")?;
    ensure!(
        !t[i..i + j].contains("if:"),
        "ci.yml: the docs-only-ci step must run on every pull request and push (no if:)"
    );
    Ok(())
}

/// ci.yml smoke / fresh-machine depend on docs and turn red when it is not green.
pub fn ci_required_cells(ci: &str) -> Res {
    for name in ["smoke", "fresh-machine"] {
        let t = job(ci, name).ok_or_else(|| format!("ci.yml: no {name} job"))?;
        ensure!(
            t.lines().any(|l| l == "    needs: [tip, docs]"),
            "{name}: `    needs: [tip, docs]`"
        );
        ensure!(
            t.lines().any(|l| l == "    if: ${{ !cancelled() }}"),
            "{name}: `    if: ${{{{ !cancelled() }}}}` (reach the red step when docs is red)"
        );
        ensure!(
            t.contains("if: needs.tip.result != 'success' || needs.docs.result != 'success'"),
            "{name}: no red step for tip / docs"
        );
        ensure!(t.contains("exit 1"), "{name}: no exit 1");
        let runs_on = t
            .lines()
            .find_map(|l| l.strip_prefix("    runs-on: "))
            .ok_or_else(|| format!("{name}: no runs-on"))?;
        let run_cell = t
            .lines()
            .find_map(|l| l.strip_prefix("      RUN_CELL: "))
            .ok_or_else(|| format!("{name}: no RUN_CELL"))?;
        ensure!(
            runs_on.contains("needs.docs.outputs.light"),
            "{name}: runs-on must read needs.docs.outputs.light"
        );
        ensure!(
            run_cell.contains("needs.docs.outputs.light != 'true'"),
            "{name}: RUN_CELL must read needs.docs.outputs.light != 'true'"
        );
        ensure!(
            !t.contains("needs.docs.outputs.docs_only ==")
                && !t.contains("needs.docs.outputs.docs_only !="),
            "{name}: the condition reads light only (docs_only or rust_only)"
        );
        ensure!(
            t.contains("docs-only or Rust-only change"),
            "{name}: no note line"
        );
    }
    Ok(())
}

/// 12-08 DECISION-17 extended (9ad07): the aibd.yml macOS knife cells a stale main push moves to
/// ubuntu (`tip` job, the same script as ci.yml's). rust (macos-latest) is not one of them: its
/// needs / runs-on / RUN lines are pinned by [`aibd_cells`].
pub const AIBD_TIP_JOBS: [&str; 3] = ["cloud-knives", "crate-knives-macos", "cloud-host-knives"];
/// The step a stale cell runs. mainline-green.sh refuses a run where this step ran, so a stale
/// (macos_unverified) run never reads as a releasable all-green run: the name must not change.
const NOOP_STEP: &str = "name: no Rust path changed, nothing else to run\n";

/// The top-level `concurrency:` block of a workflow (its indented lines).
fn top_concurrency(yml: &str) -> Option<String> {
    let mut it = yml.split_inclusive('\n');
    it.by_ref().find(|l| *l == "concurrency:\n")?;
    Some(it.take_while(|l| l.starts_with("  ")).collect())
}

/// The `run: |` script of a workflow's `tip` job.
pub fn tip_script(yml: &str) -> Option<String> {
    step_script(&job(yml, "tip")?, "      - id: t\n")
}

/// aibd.yml `tip` job and the macOS knife cells that read it; the top-level concurrency
/// (11-08 DECISION-8 item 3) stays the same as ci.yml's.
pub fn aibd_tip_gate(aibd: &str, ci: &str) -> Res {
    let ca = top_concurrency(aibd).ok_or("aibd.yml: no top-level concurrency")?;
    ensure!(
        Some(&ca) == top_concurrency(ci).as_ref(),
        "aibd.yml top-level concurrency differs from ci.yml's (DECISION-8: one rule for both)"
    );
    ensure!(
        ca.contains("|| github.sha }}")
            && ca.contains("  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n"),
        "aibd.yml top-level concurrency: main by github.sha, only pull requests cancel; got {ca:?}"
    );
    let t = job(aibd, "tip").ok_or("aibd.yml: no tip job")?;
    for s in [
        "    runs-on: ubuntu-latest\n",
        "      stale: ${{ steps.t.outputs.stale }}\n",
        "      head: ${{ steps.t.outputs.head }}\n",
        "          GH_TOKEN: ${{ github.token }}\n",
    ] {
        ensure!(t.contains(s), "aibd.yml tip job lacks {s:?}");
    }
    let mine = tip_script(aibd).ok_or("aibd.yml tip: no `- id: t` run script")?;
    let theirs = tip_script(ci).ok_or("ci.yml tip: no `- id: t` run script")?;
    ensure!(
        mine == theirs,
        "aibd.yml tip script differs from ci.yml's (one script, change both):\n{mine}\n---\n{theirs}"
    );
    for name in AIBD_TIP_JOBS {
        let j = job(aibd, name).ok_or_else(|| format!("aibd.yml: no {name} job"))?;
        ensure!(
            j.lines().any(|l| l == "    needs: [changes, tip]"),
            "{name}: `    needs: [changes, tip]`"
        );
        ensure!(
            j.lines().any(|l| l == "    if: ${{ !cancelled() }}"),
            "{name}: `    if: ${{{{ !cancelled() }}}}` (reach the red step when tip / changes is red)"
        );
        let ro =
            runs_on_expr(&j).ok_or_else(|| format!("{name}: no `    runs-on: ${{{{ ... }}}}`"))?;
        let ubuntu = ro
            .split("&& 'ubuntu-latest'")
            .next()
            .filter(|h| h.len() < ro.len())
            .ok_or_else(|| format!("{name} runs-on: no `&& 'ubuntu-latest'` branch: {ro:?}"))?;
        ensure!(
            ubuntu.contains("|| needs.tip.outputs.stale == 'true')"),
            "{name} runs-on: a stale main push must take the ubuntu branch first: {ro:?}"
        );
        let run = j
            .lines()
            .find_map(|l| l.strip_prefix("      RUN: "))
            .ok_or_else(|| format!("{name}: no RUN line"))?;
        ensure!(
            run.ends_with(" && needs.tip.outputs.stale != 'true' }}"),
            "{name}: RUN must end with `&& needs.tip.outputs.stale != 'true' }}}}`: {run:?}"
        );
        ensure!(
            j.contains("if: needs.changes.result != 'success' || needs.tip.result != 'success'"),
            "{name}: no red step for changes / tip"
        );
        let st = steps(&j).ok_or_else(|| format!("{name}: no steps"))?;
        let noop = st
            .iter()
            .find(|s| s.starts_with(NOOP_STEP))
            .ok_or_else(|| format!("{name}: no step {NOOP_STEP:?}"))?;
        ensure!(
            noop.contains("        if: env.RUN != 'true'\n")
                || noop.contains("|| needs.tip.outputs.stale == 'true'\n"),
            "{name}: the no-op step must run when stale (mainline-green.sh reads it): {noop:?}"
        );
        ensure!(
            noop.contains("STALE: ${{ needs.tip.outputs.stale }}")
                && noop.contains("::warning::macos_unverified"),
            "{name}: a stale cell must print macos_unverified"
        );
    }
    // aeb5c L1: the eight `crate knives (macOS, N/8)` names do not end in "knives (macOS)", so
    // mainline-green.sh reads only the aggregate cell; on a stale run it must run the no-op step
    let g = job(aibd, "crate-knives-gate").ok_or("aibd.yml: no crate-knives-gate job")?;
    ensure!(
        g.lines()
            .any(|l| l == "    needs: [changes, crate-knives, crate-knives-macos, tip]"),
        "crate-knives-gate: `    needs: [changes, crate-knives, crate-knives-macos, tip]`"
    );
    let st = steps(&g).ok_or("crate-knives-gate: no steps")?;
    let noop = st
        .iter()
        .find(|s| s.starts_with(NOOP_STEP))
        .ok_or_else(|| {
            format!("crate-knives-gate: no step {NOOP_STEP:?} (mainline-green.sh reads it)")
        })?;
    ensure!(
        noop.contains("        if: needs.tip.outputs.stale == 'true'\n")
            && noop.contains("::warning::macos_unverified"),
        "crate-knives-gate: the no-op step must run and print macos_unverified when stale: {noop:?}"
    );
    Ok(())
}

/// Run a `tip` script with a fake `gh` that prints `head` (empty = cannot read): (rc, GITHUB_OUTPUT).
fn run_tip(
    script: &str,
    event: &str,
    sha: &str,
    head: &str,
) -> Result<(i32, BTreeMap<String, String>), String> {
    let td = Tmp::new("tip")?;
    let fb = td.0.join("bin");
    put(
        &fb,
        "gh",
        b"#!/bin/sh\n[ -n \"$FAKE_HEAD\" ] || exit 1\nprintf '%s\\n' \"$FAKE_HEAD\"\n",
    )?;
    make_exec(&fb.join("gh"))?;
    let gho = td.0.join("gho");
    std::fs::write(&gho, "").map_err(|e| format!("{}: {e}", gho.display()))?;
    let path = format!(
        "{}:{}",
        fb.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let p = Command::new("bash")
        .args(["-eo", "pipefail", "-c", script])
        .env("PATH", path)
        .env("GITHUB_EVENT_NAME", event)
        .env("GITHUB_SHA", sha)
        .env("GITHUB_REF_NAME", "main")
        .env("GITHUB_REPOSITORY", "o/r")
        .env("GITHUB_OUTPUT", &gho)
        .env("FAKE_HEAD", head)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("bash: {e}"))?;
    let kv = std::fs::read_to_string(&gho)
        .map_err(|e| format!("{}: {e}", gho.display()))?
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    Ok((p.status.code().unwrap_or(-1), kv))
}

/// aibd.yml `tip` script, run with bash: only an older main push is stale; a pull request and an
/// unreadable head are not.
pub fn aibd_tip_runs(aibd: &str) -> Res {
    let script = tip_script(aibd).ok_or("aibd.yml tip: no `- id: t` run script")?;
    let (a, b) = ("a".repeat(40), "b".repeat(40));
    let kv = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    for (event, head, want, why) in [
        (
            "push",
            a.as_str(),
            kv(&[("head", &a), ("stale", "false")]),
            "main push of the head",
        ),
        (
            "push",
            b.as_str(),
            kv(&[("head", &b), ("stale", "true")]),
            "main moved on",
        ),
        (
            "pull_request",
            b.as_str(),
            kv(&[("stale", "false")]),
            "a pull request is never stale",
        ),
        (
            "push",
            "",
            kv(&[("stale", "false")]),
            "head unreadable => newest, macOS runs",
        ),
    ] {
        let got = run_tip(&script, event, &a, head)?;
        ensure!(
            got == (0, want.clone()),
            "tip {why} (event {event}, head {head:?}): want (0, {want:?}), got {got:?}"
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Checks that run the tool or read the repository

fn in_rust_ci(paths: &[String], p: &str) -> bool {
    let p = p.trim();
    paths.iter().any(|pat| match pat.strip_suffix("**") {
        Some(dir) if pat.ends_with("/**") => p.starts_with(dir),
        _ => p == pat,
    })
}

const WHITELIST_DOCS: [&str; 6] = [
    "docs/RELEASE-OPERATIONS.md",
    "docs/adr/0007-pty-conpty.md",
    "docs/migration/x.md",
    "SECURITY.md",
    "SECURITY.ja.md",
    "CODE_OF_CONDUCT.md",
];
/// Not docs. `docs/../README.md`, `/docs/x.md` and the empty path are only checked against the
/// Rust copy of the rule (ci_scope::is_doc): git never lists such a path, so the tool's CLI
/// cannot be handed one.
const WHITELIST_NOT_DOCS: [&str; 20] = [
    "README.md",
    "README.zh-TW.md",
    "CHANGELOG.md",
    "CHANGELOG.ja.md",
    "CONTRIBUTING.md",
    "aib/docs/CTX-THRESHOLDS.md",
    "aib/docs/templates/SEAT-ONBOARD.md",
    "aib/docs/tmux-hook-indexes.md",
    "aib/skills/x/SKILL.md",
    "aib/src/cockpit/README.md",
    ".github/workflows/ci.yml",
    "docs/x.json",
    "docs/img.png",
    "aib/i18n/en.json",
    "sub/SECURITY.md",
    "docsx/a.md",
    "tests/docs/a.md",
    "docs/../README.md",
    "/docs/x.md",
    "",
];

fn creatable(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.split('/').any(|s| s == "..")
}

/// Whitelist: each path alone is docs-only (or not), per the tool.
fn whitelist(cx: &Ctx) -> Res {
    let pr = Probe::new()?;
    for p in WHITELIST_DOCS {
        ensure!(
            pr.decide(&cx.tool, "pull_request", &[p])?.0,
            "{p} must be a doc"
        );
        ensure!(
            crate::ci_scope::is_doc(p),
            "ci_scope::is_doc({p:?}) disagrees"
        );
    }
    for p in WHITELIST_NOT_DOCS {
        ensure!(
            !crate::ci_scope::is_doc(p),
            "ci_scope::is_doc({p:?}) says doc"
        );
        if creatable(p) {
            ensure!(
                !pr.decide(&cx.tool, "pull_request", &[p])?.0,
                "{p} must not be a doc"
            );
        }
    }
    Ok(())
}

fn decide_rules(cx: &Ctx) -> Res {
    let pr = Probe::new()?;
    let t = &cx.tool;
    ensure!(
        !pr.decide(t, "push", &["docs/a.md"])?.0,
        "a main push is never docs-only"
    );
    let head = pr.head(&["docs/a.md"])?;
    ensure!(
        !pr.decide_at(t, "pull_request", UNREADABLE, &head)?.0,
        "unreadable change list => false"
    );
    ensure!(!pr.decide(t, "pull_request", &[])?.0, "0 files => false");
    ensure!(
        !pr.decide(t, "pull_request", &["docs/a.md", "aib/x.py"])?.0,
        "mixed => false"
    );
    ensure!(
        pr.decide(t, "pull_request", &["docs/a.md", "SECURITY.md"])?
            .0,
        "docs + SECURITY.md => true"
    );
    Ok(())
}

fn decide_repo() -> Result<(Repo, String), String> {
    let r = Repo::new("decide")?;
    r.init()?;
    r.put("docs/a.md", b"# a\n")?;
    r.put("aib/docs/t.md", b"# t\n")?;
    r.put("x.py", b"x = 1\n")?;
    let base = r.commit_all("base")?;
    Ok((r, base))
}

fn decide_cli(cx: &Ctx, r: &Repo, ev: &str, base: &str, head: &str) -> Result<Cli, String> {
    cli(
        &cx.tool,
        &[
            "decide",
            "--event",
            ev,
            "--base",
            base,
            "--head",
            head,
            "--root",
            r.root(),
        ],
    )
}

fn decide_cli_repo(cx: &Ctx) -> Res {
    let (r, base) = decide_repo()?;
    r.git(&["checkout", "-qb", "b"])?;
    r.put("docs/a.md", b"# a\n\nmore\n")?;
    r.git(&["commit", "-qam", "docs"])?;
    let head = r.git(&["rev-parse", "HEAD"])?;
    let c = decide_cli(cx, &r, "pull_request", &base, &head)?;
    ensure!(
        c.rc == 0 && c.lines() == ["docs_only=true", "rust_only=false"],
        "docs change: {c:?}"
    );
    let c = decide_cli(cx, &r, "push", &base, &head)?;
    ensure!(c.lines().first() == Some(&"docs_only=false"), "push: {c:?}");
    let c = decide_cli(cx, &r, "pull_request", UNREADABLE, &head)?;
    ensure!(
        c.rc == 0 && c.lines() == ["docs_only=false", "rust_only=false"],
        "unknown base: {c:?}"
    );
    ensure!(
        c.err.contains("could not list"),
        "unknown base, stderr: {c:?}"
    );
    let c = decide_cli(cx, &r, "pull_request", "", &head)?;
    ensure!(
        c.lines().first() == Some(&"docs_only=false"),
        "empty base: {c:?}"
    );
    r.put("x.py", b"x = 2\n")?;
    r.git(&["commit", "-qam", "code"])?;
    let c = decide_cli(cx, &r, "pull_request", &base, "HEAD")?;
    ensure!(
        c.lines().first() == Some(&"docs_only=false"),
        "mixed: {c:?}"
    );
    Ok(())
}

fn decide_rename(cx: &Ctx) -> Res {
    let (r, base) = decide_repo()?;
    r.git(&["mv", "aib/docs/t.md", "docs/t.md"])?;
    r.git(&["commit", "-qm", "mv"])?;
    let c = decide_cli(cx, &r, "pull_request", &base, "HEAD")?;
    ensure!(
        c.lines().first() == Some(&"docs_only=false"),
        "a rename counts its old path too (--no-renames): {c:?}"
    );
    Ok(())
}

fn check_run(cx: &Ctx, files: &[(&str, &[u8])]) -> Result<Cli, String> {
    let r = Repo::new("check")?;
    r.mkdir("docs/sub")?;
    r.put("docs/here.md", b"# here\n")?;
    r.init()?;
    let base = r.commit_all("base")?;
    for (rel, data) in files {
        r.put(rel, data)?;
    }
    r.commit_all("change")?;
    cli(
        &cx.tool,
        &[
            "check",
            "--base",
            &base,
            "--head",
            "HEAD",
            "--root",
            r.root(),
        ],
    )
}

fn check_good(cx: &Ctx) -> Res {
    let body: &[u8] = b"# ok\n\n[here](here.md) [up](../docs/here.md#x) [web](https://example.com) [anchor](#top)\n```\n[not a link](missing.md)\n```\n";
    let c = check_run(cx, &[("docs/sub/../ok.md", body)])?;
    ensure!(c.rc == 0, "a good file must pass: {c:?}");
    Ok(())
}

fn check_each_problem(cx: &Ctx) -> Res {
    for (want, data) in [
        ("broken relative link", &b"# x\n\n[gone](nope.md)\n"[..]),
        ("CR line endings", &b"# x\r\n\r\nline\r\n"[..]),
        ("empty", &b"\n\n"[..]),
    ] {
        let c = check_run(cx, &[("docs/bad.md", data)])?;
        ensure!(c.rc == 1 && c.out.contains(want), "{want}: {c:?}");
    }
    Ok(())
}

/// Test files the lists are about: aib/tests/test-*.py then tests/test_*.py, each sorted.
fn py_tests(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (dir, pre) in [("aib/tests", "test-"), ("tests", "test_")] {
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
            .map_err(|e| format!("{dir}: {e}"))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(pre) && n.ends_with(".py"))
            .collect();
        names.sort();
        for n in names {
            let rel = format!("{dir}/{n}");
            let text =
                std::fs::read_to_string(root.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
            out.push((rel, text));
        }
    }
    Ok(out)
}

/// 043dd #504 High / a63ab: every test that reads `git ls-files` and looks at `.md` is on
/// MD_SCAN_TESTS (a docs-only change runs those, not a rewrite).
fn md_scan_list(cx: &Ctx) -> Res {
    let found: Vec<String> = py_tests(&cx.root)?
        .into_iter()
        .filter(|(rel, t)| rel != RETIRED && md_scan(t))
        .map(|(rel, _)| rel)
        .collect();
    let mut listed = cx.list("MD_SCAN_TESTS")?;
    listed.sort();
    ensure!(
        listed == found,
        "MD_SCAN_TESTS {listed:?} != tests that scan .md {found:?} ({TOOL} is frozen: a new such test needs Andy's exception)"
    );
    for t in &listed {
        ensure!(cx.root.join(t).is_file(), "{t} is listed but missing");
    }
    let c = cli(&cx.tool, &["md-tests"])?;
    let raw = cx.list("MD_SCAN_TESTS")?;
    ensure!(
        c.rc == 0 && c.out.split_whitespace().collect::<Vec<_>>() == raw,
        "md-tests: {c:?}, want {raw:?}"
    );
    Ok(())
}

fn delete_rechecks_every_doc(cx: &Ctx) -> Res {
    let r = Repo::new("del")?;
    r.put("docs/gone.md", b"# gone\n")?;
    r.put("docs/other.md", b"# other\n\n[x](missing.md)\n")?;
    r.init()?;
    let base = r.commit_all("base")?;
    r.git(&["rm", "-q", "docs/gone.md"])?;
    r.git(&["commit", "-qm", "rm"])?;
    let c = cli(
        &cx.tool,
        &[
            "check",
            "--base",
            &base,
            "--head",
            "HEAD",
            "--root",
            r.root(),
        ],
    )?;
    ensure!(
        c.rc == 1
            && c.out
                .contains("docs/other.md:3: broken relative link missing.md"),
        "a delete re-checks every whitelisted doc: {c:?}"
    );
    Ok(())
}

fn delete_linked_doc(cx: &Ctx) -> Res {
    let r = Repo::new("dellink")?;
    r.put("docs/gone.md", b"# gone\n")?;
    r.put("docs/keep.md", b"# keep\n\n[g](gone.md#x)\n")?;
    r.put(
        "README.md",
        b"# r\n\n[g](docs/gone.md)\n[already broken](nope.md)\n",
    )?;
    r.init()?;
    let base = r.commit_all("base")?;
    r.git(&["rm", "-q", "docs/gone.md"])?;
    r.git(&["commit", "-qm", "rm"])?;
    let c = cli(
        &cx.tool,
        &[
            "check",
            "--base",
            &base,
            "--head",
            "HEAD",
            "--root",
            r.root(),
        ],
    )?;
    ensure!(c.rc == 1, "deleting a linked doc must be red: {c:?}");
    ensure!(
        c.out
            .contains("docs/keep.md:3: broken relative link gone.md#x"),
        "keep.md: {c:?}"
    );
    ensure!(
        c.out
            .contains("README.md:3: links to deleted file docs/gone.md"),
        "README.md: {c:?}"
    );
    ensure!(
        !c.out.contains("nope.md"),
        "an .md outside the whitelist reports only links to the deleted file: {c:?}"
    );
    Ok(())
}

fn check_refuses_code(cx: &Ctx) -> Res {
    let c = check_run(cx, &[("docs/ok.md", b"# ok\n"), ("x.py", b"x = 1\n")])?;
    ensure!(
        c.rc == 1 && c.out.contains("neither docs-only nor Rust-only"),
        "check on a code change: {c:?}"
    );
    Ok(())
}

/// The whitelisted docs of the repository: the Rust copy of the rule, confirmed by the tool
/// (all of them together are docs-only; every .md the copy leaves out under docs/ or at the
/// root is, alone, not docs-only).
fn repo_docs(cx: &Ctx, files: &[String]) -> Result<Vec<String>, String> {
    let docs: Vec<String> = files
        .iter()
        .filter(|f| crate::ci_scope::is_doc(f))
        .cloned()
        .collect();
    ensure!(
        !docs.is_empty(),
        "no whitelisted doc at all: the whitelist or ls-files is broken"
    );
    let pr = Probe::new()?;
    let all: Vec<&str> = docs.iter().map(String::as_str).collect();
    ensure!(
        pr.decide(&cx.tool, "pull_request", &all)?.0,
        "the tool does not take every doc ci_scope::is_doc takes"
    );
    for f in files.iter().filter(|f| {
        f.ends_with(".md")
            && (f.starts_with("docs/") || !f.contains('/'))
            && !crate::ci_scope::is_doc(f)
    }) {
        ensure!(
            !pr.decide(&cx.tool, "pull_request", &[f])?.0,
            "the tool takes {f} as a doc, ci_scope::is_doc does not"
        );
    }
    Ok(docs)
}

fn scanned(f: &str) -> bool {
    SCAN_ROOTS.iter().any(|r| f.starts_with(r)) && !f.ends_with(".md") && !SCAN_SKIP.contains(&f)
}

/// Guard: no code or test names a whitelisted doc.
fn guard_no_reader(cx: &Ctx) -> Res {
    let files = ls_files(&cx.root)?;
    let docs = repo_docs(cx, &files)?;
    let names: BTreeSet<&str> = docs.iter().filter_map(|d| d.rsplit('/').next()).collect();
    let mut hits = Vec::new();
    for f in files.iter().filter(|f| scanned(f)) {
        let Ok(text) = std::fs::read_to_string(cx.root.join(f)) else {
            continue;
        };
        for n in mentions(&text, &names) {
            if !SCAN_ALLOW.iter().any(|(af, an, _)| af == f && *an == n) {
                hits.push((f.clone(), n.to_owned()));
            }
        }
    }
    ensure!(hits.is_empty(), "{}", fix_lines(&hits, &docs));
    Ok(())
}

/// a63ab #510: a doc that code reads is excluded, and every exclusion is still read.
fn guard_exclusions(cx: &Ctx) -> Res {
    let pr = Probe::new()?;
    let timers = "docs/perf/timers.md";
    ensure!(
        !pr.decide(&cx.tool, "pull_request", &[timers])?.0,
        "{timers} is read by code: not docs-only"
    );
    ensure!(
        pr.decide(&cx.tool, "pull_request", &["docs/perf/other.md"])?
            .0,
        "docs/perf/other.md is a doc"
    );
    let files = ls_files(&cx.root)?;
    let ex = cx.list("DOC_EXCLUDE")?;
    ensure!(ex.iter().any(|e| e == timers), "{timers} left DOC_EXCLUDE");
    for e in &ex {
        ensure!(
            files.contains(e),
            "DOC_EXCLUDE {e} is not in the repository: drop it"
        );
        let name = e.rsplit('/').next().unwrap_or(e);
        let mut read = false;
        for f in files.iter().filter(|f| scanned(f)) {
            let b = std::fs::read(cx.root.join(f)).map_err(|err| format!("{f}: {err}"))?;
            if String::from_utf8_lossy(&b).contains(name) {
                read = true;
                break;
            }
        }
        ensure!(
            read,
            "no code reads {e} any more: move it back to the whitelist"
        );
    }
    Ok(())
}

fn guard_allow_entries(cx: &Ctx) -> Res {
    for (f, n, why) in SCAN_ALLOW {
        ensure!(!why.is_empty(), "SCAN_ALLOW {f}: no reason");
        ensure!(
            cx.read(f)?.contains(n),
            "SCAN_ALLOW ({f}, {n}) is gone: drop the entry"
        );
    }
    Ok(())
}

fn rust_only_rules(cx: &Ctx) -> Res {
    let pr = Probe::new()?;
    let t = &cx.tool;
    let ro = |f: &[&str]| pr.decide(t, "pull_request", f).map(|d| d.1);
    ensure!(
        !pr.decide(t, "push", &["crates/aibd/src/main.rs"])?.1,
        "a main push always runs everything"
    );
    let head = pr.head(&["crates/aibd/src/main.rs"])?;
    ensure!(
        !pr.decide_at(t, "pull_request", UNREADABLE, &head)?.1,
        "unreadable => false"
    );
    ensure!(!ro(&[])?, "0 files => false");
    ensure!(ro(&["crates/aibd/src/main.rs"])?, "crates/ alone => true");
    ensure!(
        ro(&["Cargo.toml", "Cargo.lock", "crates/x/Cargo.toml"])?,
        "Cargo.* => true"
    );
    ensure!(
        ro(&["crates/aibd/src/main.rs", "docs/adr/0009.md"])?,
        "Rust plus a whitelisted doc => true"
    );
    ensure!(
        !ro(&["docs/a.md"])?,
        "docs alone is docs_only, not rust_only"
    );
    // `crates/../aib/x.py` and `/crates/a.rs` cannot come out of git diff (not handed to the CLI)
    for other in [
        "aib/x.py",
        "README.md",
        "xtask/src/main.rs",
        "clippy.toml",
        "rust-toolchain.toml",
        "sub/Cargo.toml",
        "scripts/check-sys-deps.sh",
        "docs/perf/timers.md",
        ".github/workflows/aibd.yml",
        ".github/workflows/ci.yml",
        "cratesx/a.rs",
    ] {
        ensure!(
            !ro(&["crates/aibd/src/main.rs", other])?,
            "crates/ + {other} => false"
        );
    }
    ensure!(
        !crate::ci_scope::is_rust("crates/../aib/x.py")
            && !crate::ci_scope::is_rust("/crates/a.rs"),
        "ci_scope::is_rust takes a .. or / path"
    );
    Ok(())
}

/// Even with the Rust range widened to .github/ (docs_only.py's RUST_PREFIXES patched in a copy),
/// .github/** is never light.
fn github_never_light(cx: &Ctx) -> Res {
    let py = cx.py()?;
    let line = "\nRUST_PREFIXES = (\"crates/\",)\n";
    ensure!(
        py.matches(line).count() == 1,
        "{TOOL}: the RUST_PREFIXES line changed; update this check"
    );
    let t = Tmp::new("widened")?;
    let copy = t.0.join("docs_only.py");
    std::fs::write(
        &copy,
        py.replace(line, "\nRUST_PREFIXES = (\"crates/\",) + (\".github/\",)\n"),
    )
    .map_err(|e| format!("{}: {e}", copy.display()))?;
    let pr = Probe::new()?;
    ensure!(
        pr.decide(&copy, "pull_request", &["crates/a.rs"])?.1,
        "the widened copy does not run"
    );
    ensure!(
        !pr.decide(
            &copy,
            "pull_request",
            &["crates/a.rs", ".github/workflows/aibd.yml"]
        )?
        .1,
        ".github/** is never light, even with a widened Rust range"
    );
    ensure!(
        !pr.decide(&copy, "pull_request", &[".github/workflows/ci.yml"])?
            .1,
        ".github/** alone is never light"
    );
    Ok(())
}

fn rust_only_cli_repo(cx: &Ctx) -> Res {
    let r = Repo::new("rustonly")?;
    r.put("crates/c/src/lib.rs", b"pub fn f() {}\n")?;
    r.put("docs/a.md", b"# a\n")?;
    r.init()?;
    let base = r.commit_all("base")?;
    r.put("crates/c/src/lib.rs", b"pub fn f() -> u8 { 1 }\n")?;
    r.put("docs/a.md", b"# a\n\n[ok](a.md)\n")?;
    r.git(&["commit", "-qam", "rust"])?;
    let c = decide_cli(cx, &r, "pull_request", &base, "HEAD")?;
    ensure!(
        c.rc == 0 && c.lines() == ["docs_only=false", "rust_only=true"],
        "Rust + docs: {c:?}"
    );
    let c = decide_cli(cx, &r, "push", &base, "HEAD")?;
    ensure!(
        c.lines() == ["docs_only=false", "rust_only=false"],
        "push: {c:?}"
    );
    let c = decide_cli(cx, &r, "pull_request", UNREADABLE, "HEAD")?;
    ensure!(
        c.lines() == ["docs_only=false", "rust_only=false"],
        "unknown base: {c:?}"
    );
    let check = |r: &Repo| {
        cli(
            &cx.tool,
            &[
                "check",
                "--base",
                &base,
                "--head",
                "HEAD",
                "--root",
                r.root(),
            ],
        )
    };
    let c = check(&r)?;
    ensure!(c.rc == 0, "the docs of a Rust-only change pass: {c:?}");
    r.put("docs/a.md", b"# a\n\n[gone](nope.md)\n")?;
    r.git(&["commit", "-qam", "bad link"])?;
    let c = check(&r)?;
    ensure!(
        c.rc == 1 && c.out.contains("broken relative link nope.md"),
        "a broken link in a Rust-only change: {c:?}"
    );
    r.put(".github/x.yml", b"x: 1\n")?;
    r.put("docs/a.md", b"# a\n")?;
    r.commit_all("gh")?;
    let c = decide_cli(cx, &r, "pull_request", &base, "HEAD")?;
    ensure!(
        c.lines() == ["docs_only=false", "rust_only=false"],
        "+ .github: {c:?}"
    );
    let c = check(&r)?;
    ensure!(c.rc == 1, "check refuses a change with .github: {c:?}");
    Ok(())
}

/// Every test that reads crates/ or Cargo.* is on RUST_READ_TESTS (a Rust-only change runs them).
/// RUST_READ_TESTS may still name the retired 1.x test while it is gone (docs_only.py is frozen;
/// ci.yml's Rust-only step skips it, checked by ci_list_steps).
fn rust_read_list(cx: &Ctx) -> Res {
    let found: Vec<String> = py_tests(&cx.root)?
        .into_iter()
        .filter(|(_, t)| rust_mention(t))
        .map(|(rel, _)| rel)
        .collect();
    let raw = cx.list("RUST_READ_TESTS")?;
    let retired_gone = !cx.root.join(RETIRED).exists();
    let mut listed: Vec<String> = raw
        .iter()
        .filter(|t| !(retired_gone && t.as_str() == RETIRED))
        .cloned()
        .collect();
    listed.sort();
    ensure!(
        listed == found,
        "RUST_READ_TESTS {listed:?} != tests that read crates/ or Cargo.* {found:?} \
         (list them in {TOOL}, frozen: needs Andy's exception)"
    );
    for t in &listed {
        ensure!(cx.root.join(t).is_file(), "{t} is listed but missing");
    }
    let md = cx.list("MD_SCAN_TESTS")?;
    let mut want = raw.clone();
    want.extend(md.iter().filter(|t| !raw.contains(t)).cloned());
    let c = cli(&cx.tool, &["rust-tests"])?;
    ensure!(
        c.rc == 0 && c.out.split_whitespace().collect::<Vec<_>>() == want,
        "rust-tests: {c:?}, want {want:?}"
    );
    Ok(())
}

/// rust_only skips Python only because these paths always run aibd.yml's Rust cells.
fn aibd_covers_rust_range(cx: &Ctx) -> Res {
    let paths = cx.list("RUST_CI_PATHS")?;
    let pr = Probe::new()?;
    for f in cx.list("RUST_FILES")? {
        ensure!(
            pr.rust_ci(&cx.tool, "pull_request", &[&f])?,
            "{f}: rust_ci false"
        );
        ensure!(paths.contains(&f), "{f} not on RUST_CI_PATHS");
    }
    for pre in cx.list("RUST_PREFIXES")? {
        ensure!(
            paths.contains(&format!("{pre}**")),
            "{pre}** not on RUST_CI_PATHS"
        );
        let f = format!("{pre}a/b.rs");
        ensure!(
            pr.rust_ci(&cx.tool, "pull_request", &[&f])?,
            "{f}: rust_ci false"
        );
    }
    Ok(())
}

fn rust_ci_rules(cx: &Ctx) -> Res {
    let pr = Probe::new()?;
    let t = &cx.tool;
    let paths = cx.list("RUST_CI_PATHS")?;
    ensure!(
        pr.rust_ci(t, "push", &["aib/x.py"])?,
        "a main push always runs"
    );
    let head = pr.head(&["aib/x.py"])?;
    ensure!(
        pr.rust_ci_at(t, "pull_request", UNREADABLE, &head)?,
        "cannot tell => run"
    );
    ensure!(pr.rust_ci(t, "pull_request", &[])?, "0 files => run");
    for f in [
        ".github/workflows/ci.yml",
        ".github/CODEOWNERS",
        ".github/workflows/aibd.yml",
    ] {
        ensure!(
            pr.rust_ci(t, "pull_request", &[f])?,
            "{f} (.github/**) => run"
        );
        ensure!(
            pr.rust_ci(t, "pull_request", &["aib/x.py", f])?,
            "aib/x.py + {f} => run"
        );
    }
    for p in &paths {
        let f = p.replace("**", "a/b");
        ensure!(
            pr.rust_ci(t, "pull_request", &["aib/x.py", &f])?,
            "aib/x.py + {f} => run"
        );
        ensure!(pr.rust_ci(t, "pull_request", &[&f])?, "{f} alone => run");
        ensure!(
            in_rust_ci(&paths, &f),
            "in_rust_ci({f}) disagrees with the tool"
        );
    }
    for f in [
        "aib/x.py",
        "docs/a.md",
        "README.md",
        "scripts/aibd-api-smoke.py",
        "cratesx/a.rs",
        "sub/Cargo.toml",
        "tests/test_x.py",
    ] {
        ensure!(
            !pr.rust_ci(t, "pull_request", &[f])?,
            "{f}: no Rust path => ubuntu, one line"
        );
        ensure!(
            !in_rust_ci(&paths, f),
            "in_rust_ci({f}) disagrees with the tool"
        );
    }
    Ok(())
}

fn rust_ci_path_forms(cx: &Ctx) -> Res {
    let paths = cx.list("RUST_CI_PATHS")?;
    let set: BTreeSet<&String> = paths.iter().collect();
    ensure!(set.len() == paths.len(), "RUST_CI_PATHS has a duplicate");
    for pat in &paths {
        let body = pat.strip_suffix("/**").unwrap_or(pat);
        ensure!(
            !body.is_empty() && !body.chars().any(|c| "*?[]!{}".contains(c)),
            "RUST_CI_PATHS {pat}: only a whole file name or `dir/**`"
        );
    }
    let files = ls_files(&cx.root)?;
    for pat in &paths {
        let hit: Vec<&String> = files
            .iter()
            .filter(|f| {
                *f == pat
                    || pat
                        .strip_suffix("**")
                        .is_some_and(|d| pat.ends_with("/**") && f.starts_with(d))
            })
            .collect();
        ensure!(
            !hit.is_empty(),
            "RUST_CI_PATHS {pat}: nothing in the repository"
        );
        ensure!(
            hit.iter().all(|f| in_rust_ci(&paths, f)),
            "{pat}: a hit is not in_rust_ci"
        );
    }
    Ok(())
}

fn rust_ci_cli(cx: &Ctx) -> Res {
    let r = Repo::new("rustci")?;
    r.put("crates/a.rs", b"x\n")?;
    r.put("x.py", b"x = 1\n")?;
    r.init()?;
    let base = r.commit_all("base")?;
    r.put("x.py", b"x = 2\n")?;
    r.git(&["commit", "-qam", "py"])?;
    let run = |ev: &str, b: &str| {
        cli(
            &cx.tool,
            &[
                "rust-ci",
                "--event",
                ev,
                "--base",
                b,
                "--head",
                "HEAD",
                "--root",
                r.root(),
            ],
        )
    };
    let c = run("pull_request", &base)?;
    ensure!(
        c.rc == 0 && c.out.trim() == "rust_ci=false",
        "py only: {c:?}"
    );
    let c = run("push", &base)?;
    ensure!(c.out.trim() == "rust_ci=true", "push: {c:?}");
    let c = run("pull_request", UNREADABLE)?;
    ensure!(c.out.trim() == "rust_ci=true", "unknown base: {c:?}");
    r.put("crates/a.rs", b"y\n")?;
    r.git(&["commit", "-qam", "rs"])?;
    let c = run("pull_request", &base)?;
    ensure!(c.out.trim() == "rust_ci=true", "rs: {c:?}");
    Ok(())
}

/// 1ced7 11-09: every scripts/* aibd.yml runs (and what those scripts call) is on RUST_CI_PATHS,
/// so a pull request that changes only a knife tool still runs the Rust cells.
fn scripts_covered(cx: &Ctx) -> Res {
    let paths = cx.list("RUST_CI_PATHS")?;
    let mut seen = BTreeSet::new();
    let mut todo = script_refs(&cx.read(AIBD_YML)?);
    while let Some(p) = todo.pop_first() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let f = cx.root.join(&p);
        let ext = f.extension().map(|e| e.to_string_lossy().into_owned());
        if f.is_file() && matches!(ext.as_deref(), None | Some("sh") | Some("py")) {
            let b = std::fs::read(&f).map_err(|e| format!("{p}: {e}"))?;
            todo.extend(script_refs(&String::from_utf8_lossy(&b)));
        }
    }
    ensure!(
        !seen.is_empty(),
        "aibd.yml names no scripts/ path: this scan is broken"
    );
    for p in &seen {
        ensure!(
            in_rust_ci(&paths, p),
            "{p} is used by aibd.yml but not on RUST_CI_PATHS"
        );
    }
    let pr = Probe::new()?;
    let knife = "scripts/knife.py";
    ensure!(in_rust_ci(&paths, knife), "{knife} not on RUST_CI_PATHS");
    ensure!(
        pr.rust_ci(&cx.tool, "pull_request", &[knife])?,
        "only a knife tool changed => run the Rust cells"
    );
    Ok(())
}

fn text_check(cx: &Ctx, rel: &str, f: fn(&str) -> Res) -> Res {
    f(&cx.read(rel)?)
}

/// A named check.
pub type Check = (&'static str, fn(&Ctx) -> Res);

/// Every check, by name.
pub fn checks() -> Vec<Check> {
    vec![
        ("whitelist", whitelist),
        ("decide-rules", decide_rules),
        ("decide-cli-repo", decide_cli_repo),
        ("decide-rename", decide_rename),
        ("check-good-file", check_good),
        ("check-each-problem", check_each_problem),
        ("md-scan-tests-list", md_scan_list),
        ("check-delete-rechecks-docs", delete_rechecks_every_doc),
        ("check-delete-linked-doc", delete_linked_doc),
        ("check-refuses-code", check_refuses_code),
        ("guard-no-code-reads-a-doc", guard_no_reader),
        ("guard-exclusions-still-read", guard_exclusions),
        ("guard-allow-entries", guard_allow_entries),
        ("rust-only-rules", rust_only_rules),
        ("rust-only-github-never-light", github_never_light),
        ("rust-only-cli-repo", rust_only_cli_repo),
        ("rust-read-tests-list", rust_read_list),
        ("aibd-covers-rust-range", aibd_covers_rust_range),
        ("rust-ci-rules", rust_ci_rules),
        ("rust-ci-path-forms", rust_ci_path_forms),
        ("rust-ci-cli", rust_ci_cli),
        ("scripts-in-rust-ci-paths", scripts_covered),
        ("aibd-on", |cx| text_check(cx, AIBD_YML, aibd_on)),
        ("aibd-cells", |cx| text_check(cx, AIBD_YML, aibd_cells)),
        ("aibd-snippet", |cx| text_check(cx, AIBD_YML, aibd_snippet)),
        ("aibd-tip-gate", |cx| {
            aibd_tip_gate(&cx.read(AIBD_YML)?, &cx.read(CI_YML)?)
        }),
        ("aibd-tip-runs", |cx| {
            text_check(cx, AIBD_YML, aibd_tip_runs)
        }),
        ("ci-decide-snippet", |cx| {
            text_check(cx, CI_YML, ci_decide_snippet)
        }),
        ("ci-list-steps", |cx| text_check(cx, CI_YML, ci_list_steps)),
        ("ci-docs-job", |cx| text_check(cx, CI_YML, ci_docs_job)),
        ("ci-required-cells", |cx| {
            text_check(cx, CI_YML, ci_required_cells)
        }),
    ]
}

/// Run every check on `root`; the failures as `name: message`.
#[cfg(all(test, unix))]
pub fn failures(root: &Path) -> Vec<String> {
    let cx = Ctx::new(root);
    checks()
        .into_iter()
        .filter_map(|(name, f)| f(&cx).err().map(|e| format!("{name}: {e}")))
        .collect()
}

pub fn run(args: &[String]) -> u8 {
    let root = match args {
        [] => ".",
        [r] if !r.starts_with('-') => r.as_str(),
        _ => {
            eprintln!("usage: aib-xtask docs-only-ci [ROOT]");
            return 2;
        }
    };
    let root = Path::new(root);
    let cx = Ctx::new(root);
    let mut bad = 0usize;
    let all = checks();
    for (name, f) in &all {
        match f(&cx) {
            Ok(()) => println!("ok   {name}"),
            Err(e) => {
                bad += 1;
                println!("::error::docs-only-ci {name}: {e}");
            }
        }
    }
    println!("docs-only-ci: {} checks, {bad} failed", all.len());
    u8::from(bad > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .to_path_buf()
    }

    fn aibd() -> String {
        std::fs::read_to_string(root().join(AIBD_YML)).unwrap()
    }

    fn ci() -> String {
        std::fs::read_to_string(root().join(CI_YML)).unwrap()
    }

    fn swap(text: &str, old: &str, new: &str) -> String {
        assert_eq!(text.matches(old).count(), 1, "{old:?}");
        text.replace(old, new)
    }

    #[test]
    fn a_red_guard_prints_the_lines_to_paste() {
        let n = concat!("RELEASE-OPERATIONS", ".md");
        let msg = fix_lines(
            &[("aib/tools/x.py".into(), n.into())],
            &[
                format!("docs/{n}"),
                concat!("docs/aibd/other", ".md").into(),
            ],
        );
        assert!(
            msg.contains(&format!("DOC_EXCLUDE:  \"docs/{n}\",  # aib/tools/x.py")),
            "{msg}"
        );
        assert!(
            msg.contains(&format!("SCAN_ALLOW:   (\"aib/tools/x.py\", \"{n}\",")),
            "{msg}"
        );
        assert!(!msg.contains("other.md"), "{msg}");
    }

    #[test]
    fn the_scanner_catches_the_three_path_forms() {
        let n = concat!("RELEASE-OPERATIONS", ".md");
        let names = BTreeSet::from([n]);
        for text in [
            format!("open(\"docs/{n}\")"),
            format!("ROOT / \"docs\" / \"{n}\""),
            format!("os.path.join(ROOT, \"docs\", \"{n}\")"),
        ] {
            assert_eq!(mentions(&text, &names), vec![n], "{text}");
        }
        assert!(mentions("nothing here", &names).is_empty());
    }

    #[test]
    fn rust_mention_catches_the_path_forms() {
        for text in [
            "ROOT / \"crates\" / \"aibd\"",
            "open(\"crates/aibd/Cargo.toml\")",
            "read('Cargo.lock')",
            "p.endswith(\".rs\")",
        ] {
            assert!(rust_mention(text), "{text}");
        }
        for text in ["cratesx", "Cargo", "x.rs", "a.rsx"] {
            assert!(!rust_mention(text), "{text}");
        }
        assert!(md_scan("git ls-files; f.endswith('.md')"));
        assert!(!md_scan("f.endswith('.md')") && !md_scan("ls-files x.md"));
    }

    #[test]
    fn the_scan_sees_a_knife_call() {
        let r = script_refs("python3 -I scripts/knife.py --spec scripts/knives/win-job.json");
        assert!(r.contains("scripts/knives/win-job.json"), "{r:?}");
        assert!(r.contains("scripts/knife.py"), "{r:?}");
        let r =
            script_refs("k() { python3 -I scripts/knife.py crates/x.rs \"$1\" -- cargo test; }");
        assert!(r.contains("scripts/knife.py"), "{r:?}");
        let r = script_refs("          ./scripts/check-sys-deps.sh --self-test");
        assert!(r.contains("scripts/check-sys-deps.sh"), "{r:?}");
        // not after a word, a dot, a slash or a dash; trailing / and . dropped
        assert!(script_refs("crates/x/scripts/a.sh xscripts/b x./scripts/c").is_empty());
        assert_eq!(
            script_refs("see scripts/dir/. and scripts/a/*.sh"),
            BTreeSet::from(["scripts/a/*.sh".to_owned(), "scripts/dir".to_owned()])
        );
        assert!(script_refs("scripts/ alone").is_empty());
    }

    #[test]
    fn py_tuple_reads_one_and_many_line_tuples() {
        let py =
            "x = 1\nA = (\"crates/\",)\nB = (\n    \"a\",  # one\n    # \"no\"\n    \"b\",\n)\n";
        assert_eq!(py_tuple(py, "A").unwrap(), ["crates/"]);
        assert_eq!(py_tuple(py, "B").unwrap(), ["a", "b"]);
        assert!(py_tuple(py, "C").is_none());
    }

    #[test]
    fn job_cuts_at_the_next_job() {
        let y = "jobs:\n  a:\n    x: 1\n  b-c:\n    y: 2\n  # c:\n";
        assert_eq!(job(y, "a").unwrap(), "    x: 1\n");
        assert_eq!(job(y, "b-c").unwrap(), "    y: 2\n  # c:\n");
        assert!(job(y, "c").is_none());
    }

    #[test]
    fn the_workflows_pass_the_text_checks() {
        aibd_on(&aibd()).unwrap();
        aibd_cells(&aibd()).unwrap();
        ci_docs_job(&ci()).unwrap();
        ci_required_cells(&ci()).unwrap();
        aibd_tip_gate(&aibd(), &ci()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_aibd_tip_script_marks_only_an_older_main_push_stale() {
        aibd_tip_runs(&aibd()).unwrap();
        let s = tip_script(&aibd()).unwrap();
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let kv = |p: &[(&str, &str)]| -> BTreeMap<String, String> {
            p.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
        };
        assert_eq!(
            run_tip(&s, "push", &a, &a).unwrap(),
            (0, kv(&[("head", &a), ("stale", "false")]))
        );
        assert_eq!(
            run_tip(&s, "push", &a, &b).unwrap(),
            (0, kv(&[("head", &b), ("stale", "true")]))
        );
        assert_eq!(
            run_tip(&s, "pull_request", &a, &b).unwrap(),
            (0, kv(&[("stale", "false")]))
        );
        assert_eq!(
            run_tip(&s, "push", &a, "").unwrap(),
            (0, kv(&[("stale", "false")]))
        );
    }

    // Positive controls for the tip gate: each problem, written into a copy of the real text, is red.

    #[cfg(unix)]
    #[test]
    fn a_tip_script_that_judges_a_pull_request_is_red() {
        let y = swap(
            &aibd(),
            "          if [ \"$GITHUB_EVENT_NAME\" != push ]; then echo \"stale=false\" >> \"$GITHUB_OUTPUT\"; exit 0; fi\n          head=",
            "          head=",
        );
        assert!(aibd_tip_runs(&y).unwrap_err().contains("never stale"));
        assert!(aibd_tip_gate(&y, &ci())
            .unwrap_err()
            .contains("differs from ci.yml"));
        // a gh that cannot read the head must not mark the run stale
        let y = swap(
            &aibd(),
            "            echo \"stale=false\" >> \"$GITHUB_OUTPUT\"; exit 0\n          fi\n          echo \"head=$head\"",
            "            echo \"stale=true\" >> \"$GITHUB_OUTPUT\"; exit 0\n          fi\n          echo \"head=$head\"",
        );
        assert!(aibd_tip_runs(&y).unwrap_err().contains("unreadable"));
    }

    #[test]
    fn an_ungated_macos_knife_cell_is_red() {
        let y = aibd();
        let gate = |t: &str| aibd_tip_gate(t, &ci()).unwrap_err();
        // cloud-knives without tip in needs
        let cut = |old: &str, new: &str, job_name: &str| {
            let j = job(&y, job_name).unwrap();
            let nj = swap(&j, old, new);
            swap(&y, &j, &nj)
        };
        for name in AIBD_TIP_JOBS {
            assert!(gate(&cut(
                "    needs: [changes, tip]\n",
                "    needs: changes\n",
                name
            ))
            .contains("needs: [changes, tip]"));
            assert!(gate(&cut(
                " || needs.tip.outputs.stale == 'true') && 'ubuntu-latest'",
                ") && 'ubuntu-latest'",
                name
            ))
            .contains("ubuntu branch first"));
            assert!(gate(&cut(
                " && needs.tip.outputs.stale != 'true' }}",
                " }}",
                name
            ))
            .contains("RUN must end"));
            assert!(gate(&cut(" || needs.tip.result != 'success'", "", name)).contains("red step"));
            assert!(gate(&cut(
                "::warning::macos_unverified",
                "::notice::skipped",
                name
            ))
            .contains("macos_unverified"));
        }
        // cloud-host's no-op step only on run=false: a stale cell would print nothing and skip
        // the step mainline-green.sh reads
        assert!(gate(&cut(
            "        if: needs.changes.outputs.run == 'false' || needs.tip.outputs.stale == 'true'\n",
            "        if: needs.changes.outputs.run == 'false'\n",
            "cloud-host-knives"
        ))
        .contains("must run when stale"));
        // the step renamed: mainline-green.sh would no longer see a stale run as not run
        assert!(gate(&cut(
            "      - name: no Rust path changed, nothing else to run\n",
            "      - name: macOS cell skipped\n",
            "cloud-knives"
        ))
        .contains("no step"));
        // aeb5c L1: the crate aggregate without tip, or without the no-op step on stale ⇒ a stale
        // run's crate line would read as really run to mainline-green.sh
        assert!(gate(&cut(
            "    needs: [changes, crate-knives, crate-knives-macos, tip]\n",
            "    needs: [changes, crate-knives, crate-knives-macos]\n",
            "crate-knives-gate"
        ))
        .contains("crate-knives-gate: `"));
        assert!(gate(&cut(
            "      - name: no Rust path changed, nothing else to run\n        if: needs.tip.outputs.stale == 'true'\n",
            "      - name: crate cells skipped\n        if: needs.tip.outputs.stale == 'true'\n",
            "crate-knives-gate"
        ))
        .contains("no step"));
        assert!(gate(&cut(
            "        if: needs.tip.outputs.stale == 'true'\n",
            "        if: false\n",
            "crate-knives-gate"
        ))
        .contains("must run"));
        // DECISION-8: main must not share a group (github.ref) or cancel
        let bad = swap(
            &y,
            "|| github.sha }}\n  cancel-in-progress",
            "|| github.ref }}\n  cancel-in-progress",
        );
        assert!(gate(&bad).contains("concurrency"));
        let bad = swap(
            &y,
            "  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\njobs:",
            "  cancel-in-progress: true\njobs:",
        );
        assert!(gate(&bad).contains("concurrency"));
    }

    // Positive controls: each guarded problem, written into a copy of the real text, is red.

    #[test]
    fn the_old_rust_runs_on_and_run_lines_are_red() {
        let y = aibd();
        let old_ro = swap(
            &y,
            "runs-on: ${{ (needs.changes.outputs.run == 'false' || (matrix.os == 'macos-latest' && needs.changes.outputs.mac == 'false')) && 'ubuntu-latest'",
            "runs-on: ${{ needs.changes.outputs.run == 'false' && 'ubuntu-latest'",
        );
        assert!(aibd_cells(&old_ro)
            .unwrap_err()
            .contains("runs-on must start"));
        let old_run = swap(
            &y,
            RUST_RUN_LINE,
            "      RUN: ${{ needs.changes.outputs.run != 'false' }}",
        );
        assert!(aibd_cells(&old_run).unwrap_err().contains("RUN line"));
        // the self-hosted choice first: a run=false macOS cell could land on the Mac
        let mac_first = swap(
            &y,
            "runs-on: ${{ (needs.changes.outputs.run == 'false' || (matrix.os",
            "runs-on: ${{ (matrix.os == 'macos-latest' && fromJSON('[\"self-hosted\"]')) || (needs.changes.outputs.run == 'false' || (matrix.os",
        );
        assert!(aibd_cells(&mac_first)
            .unwrap_err()
            .contains("runs-on must start"));
        let no_mac_out = swap(&y, MAC_OUTPUT_LINE, "      mac: 'true'");
        assert!(aibd_cells(&no_mac_out).unwrap_err().contains("mac output"));
    }

    #[test]
    fn an_ungated_rust_step_is_red() {
        let y = aibd();
        let bad = swap(
            &y,
            "      - name: fmt\n        if: env.RUN == 'true'\n",
            "      - name: fmt\n",
        );
        assert!(aibd_cells(&bad).unwrap_err().contains("not gated"));
        let bad = swap(
            &y,
            "os: [macos-latest, windows-latest]",
            "os: [macos-14, windows-latest]",
        );
        assert!(aibd_cells(&bad).is_err());
    }

    #[test]
    fn a_paths_filter_is_red() {
        let y = aibd();
        let bad = swap(
            &y,
            "\n  push:\n    branches: [main]\n",
            "\n  push:\n    branches: [main]\n    paths: ['crates/**']\n",
        );
        assert!(aibd_on(&bad).unwrap_err().contains("paths"));
    }

    #[test]
    fn a_docs_job_without_the_rust_check_is_red() {
        let c = ci();
        let bad = swap(
            &c,
            "        run: cargo run -q --locked -p aib-xtask -- docs-only-ci\n",
            "        if: steps.d.outputs.light == 'true'\n        run: cargo run -q --locked -p aib-xtask -- docs-only-ci\n",
        );
        assert!(ci_docs_job(&bad)
            .unwrap_err()
            .contains("every pull request"));
        let bad = swap(&c, "      - name: docs-only CI rules (aib-xtask docs-only-ci; was aib/tests/test-docs-only-ci-1ced7-1108.py)\n        run: cargo run -q --locked -p aib-xtask -- docs-only-ci\n", "");
        assert!(ci_docs_job(&bad).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_snippets_and_list_steps_run() {
        aibd_snippet(&aibd()).unwrap();
        ci_decide_snippet(&ci()).unwrap();
        ci_list_steps(&ci()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn broken_snippets_and_list_steps_are_red() {
        let y = aibd();
        let bad = swap(
            &y,
            "*$'\\n'rust_ci=false$'\\n'*) run=false",
            "*rust_ci=false*) run=false",
        );
        assert!(aibd_snippet(&bad).unwrap_err().contains("rust_ci=falsey"));
        let c = ci();
        let bad = swap(&c, "if [ \"$docs\" = true ]; then rust=false; fi", "");
        assert!(ci_decide_snippet(&bad).is_err());
        // drop the "at least one test ran" line of the Rust-only step: a blank list turns green
        let i = c.find(RUST_STEP).unwrap();
        let tail = &c[i..];
        let guard = "          [ \"$n\" -gt 0 ] || { echo \"::error::no listed test ran (the list was blank or every file was missing)\"; exit 1; }\n";
        let j = tail.find(guard).unwrap() + i;
        let bad = format!("{}{}", &c[..j], &c[j + guard.len()..]);
        assert!(ci_list_steps(&bad).unwrap_err().contains("blank"));
        // the retired skip without the "while gone" test runs nothing for an existing file
        let bad = swap(
            &c,
            "[ \"$t\" = aib/tests/test-docs-only-ci-1ced7-1108.py ] && [ ! -e \"$t\" ]",
            "[ \"$t\" = aib/tests/test-docs-only-ci-1ced7-1108.py ]",
        );
        assert!(ci_list_steps(&bad).unwrap_err().contains("when it exists"));
    }

    /// Everything, on this repository (runs the tool with python3 and git, like CI's docs job).
    #[cfg(unix)]
    #[test]
    fn every_check_passes_on_this_repository() {
        let f = failures(&root());
        assert!(f.is_empty(), "{}", f.join("\n"));
    }

    #[cfg(unix)]
    #[test]
    fn a_widened_whitelist_or_a_stale_list_is_red() {
        // a copy of the tool whose whitelist takes README.md: the whitelist check goes red
        let r = root();
        let py = std::fs::read_to_string(r.join(TOOL)).unwrap();
        let t = Tmp::new("bad-tool").unwrap();
        let copy = t.0.join("docs_only.py");
        std::fs::write(
            &copy,
            swap(
                &py,
                "DOC_ROOT_GLOBS = (\"SECURITY*.md\",",
                "DOC_ROOT_GLOBS = (\"README*.md\", \"SECURITY*.md\",",
            ),
        )
        .unwrap();
        let cx = Ctx {
            root: r.clone(),
            tool: copy.clone(),
        };
        assert!(whitelist(&cx).unwrap_err().contains("README.md"));
        // a copy whose rust-ci always says false: the rules go red
        std::fs::write(
            &copy,
            swap(
                &py,
                "print(\"rust_ci=%s\" % (\"true\" if run else \"false\"))",
                "print(\"rust_ci=false\")",
            ),
        )
        .unwrap();
        let cx = Ctx {
            root: r,
            tool: copy,
        };
        assert!(rust_ci_rules(&cx).is_err());
        assert!(rust_ci_cli(&cx).is_err());
    }
}
