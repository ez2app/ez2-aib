//! `aib-xtask release-wf [ROOT]` (18992 12-09, #996): the checks of the 1.x Python test
//! `aib/tests/test-aibd-release-1ced7-1108.py`, moved to Rust (Andy 11-13: no new or changed
//! Python; 5b560 12-09 chose the move over a new exception).
//!
//! What it guards (11-08 PLAN-rust-preview-today C1/C2 and everything since):
//! - `.github/workflows/aibd-release.yml`:
//!   - R1 only a tag `aibd-v*` releases; no pull_request_target, no manual dispatch.
//!   - R2 top-level `contents: read`; only draft / verify / publish write; every checkout without
//!     credentials; no PyPI, no self-hosted.
//!   - R3 the two build targets, `--version` compared exactly, selfcheck by `if`, the CPU checked.
//!   - R4 / R7 / R8 a draft first (by release id, never found by tag), verify all green, then
//!     publish; X.Y.Z a release and the latest, X.Y.Z-preview.N a pre-release, never latest.
//!   - R5 the meta step run on a fake Cargo.toml; R6 / R9 verify downloads from the draft, checks
//!     SHA256SUMS, runs the smokes without the token.
//!   - R10 the draft step run with a fake `gh` / `sleep` (listed late, never listed, two drafts,
//!     a list read failure, a wrong read-back), and three knives on its text.
//!   - R11 aib-capture (2.0.0): aibd signed with the runtime first, aib-capture built for it,
//!     shipped in SHA256SUMS, read back from the draft (runtime, no entitlements, its own
//!     Identifier, `expect` == the aibd CDHash, `select` refused from a shell); its build line in
//!     the notes (the draft step run with a good / wrong / missing line).
//!   - R12 cloud-host.yml: X.Y.Z a release but never latest.
//! - `docs/aibd/INSTALL*.md` and every `RELEASE-NOTES-*.md`:
//!   - D1 the checksum before running, unsigned and draft said.
//!   - D2 the macOS block run with a fake `curl` in a throwaway HOME (good, wrong, missing,
//!     stale files; aib-capture checked on its own line, mode 555).
//!   - D3 the Windows order; D4 no `#` comment in a macOS block; D5 an interactive zsh paste sets
//!     V and F; D6 INSTALL and the current notes follow the workspace version.
//!
//! exit: 0 every check passed, 1 a check failed, 2 bad usage.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const RELEASE_YML: &str = ".github/workflows/aibd-release.yml";
pub const CLOUD_HOST_YML: &str = ".github/workflows/cloud-host.yml";
/// The 1.x test this replaces. docs_only.py (frozen) still lists it in RUST_READ_TESTS; ci.yml's
/// Rust-only step skips it while it is gone.
pub const RETIRED: &str = "aib/tests/test-aibd-release-1ced7-1108.py";

/// Notes named literally (preview.1–7); later ones are read from docs/aibd/ (Andy 11-22).
const NOTES_LITERAL: [&str; 7] = [
    "RELEASE-NOTES-0.2.0-preview.1.md",
    "RELEASE-NOTES-0.2.0-preview.2.md",
    "RELEASE-NOTES-0.2.0-preview.3.md",
    "RELEASE-NOTES-0.2.0-preview.4.md",
    "RELEASE-NOTES-0.2.0-preview.5.md",
    "RELEASE-NOTES-0.2.0-preview.6.md",
    "RELEASE-NOTES-0.2.0-preview.7.md",
];
const INSTALLS: [&str; 2] = ["INSTALL.md", "INSTALL.zh-TW.md"];

type Res = Result<(), String>;

macro_rules! ensure {
    ($c:expr, $($m:tt)+) => {
        if !$c {
            return Err(format!($($m)+));
        }
    };
}

/// `a` before `b` in `s`, both present.
fn before(s: &str, a: &str, b: &str, why: &str) -> Res {
    let i = s.find(a).ok_or_else(|| format!("missing {a:?}"))?;
    let j = s.find(b).ok_or_else(|| format!("missing {b:?}"))?;
    ensure!(i < j, "{why}: {a:?} must come before {b:?}");
    Ok(())
}

fn has(s: &str, what: &str, why: &str) -> Res {
    ensure!(s.contains(what), "{why}: missing {what:?}");
    Ok(())
}

fn lacks(s: &str, what: &str, why: &str) -> Res {
    ensure!(!s.contains(what), "{why}: must not contain {what:?}");
    Ok(())
}

/// Checks that could not run here (a tool missing): counted and printed, never silent (afb95
/// REVIEW-PR996 port N1).
static SKIPPED: AtomicUsize = AtomicUsize::new(0);

/// `--no-skip` (ci.yml's docs job): a check that cannot run is red, not a quiet ok; the runner
/// installs what the checks need (zsh) first (9ad07 REVIEW-pr996-rust M1). `cargo test` keeps
/// skipping: a developer machine may lack a tool.
static NO_SKIP: AtomicBool = AtomicBool::new(false);

fn skipped(why: &str) -> Res {
    SKIPPED.fetch_add(1, Ordering::Relaxed);
    println!("skip {why}");
    ensure!(
        !NO_SKIP.load(Ordering::Relaxed),
        "{why} (--no-skip: a check that cannot run here is red)"
    );
    Ok(())
}

/// Longest any outside program here may run (9ad07 REVIEW-pr996-rust L2; the Python test gave
/// 30 / 60 s): a stuck one is killed and the check is red, not a job held to its time limit.
const RUN_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// `cmd` (stdout / stderr piped here) run with `input` on stdin, killed after RUN_LIMIT.
fn output_within(cmd: &mut Command, what: &str, input: Option<&[u8]>) -> Result<Output, String> {
    use std::io::{Read, Write};
    let mut c = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{what}: {e}"))?;
    let drain = |p: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut p) = p {
                let _ = p.read_to_end(&mut b);
            }
            b
        })
    };
    let out = drain(c.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = drain(c.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    if let (Some(data), Some(mut i)) = (input, c.stdin.take()) {
        // a child that exits without reading closes the pipe: its rc tells, not this write
        let _ = i.write_all(data);
    }
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = c.try_wait().map_err(|e| format!("{what}: {e}"))? {
            break s;
        }
        if start.elapsed() > RUN_LIMIT {
            let _ = c.kill();
            let _ = c.wait();
            return Err(format!(
                "{what}: still running after {}s, killed",
                RUN_LIMIT.as_secs()
            ));
        }
        // ADR 0005 names aibd's own waits; this is a build-tool check polling a child it started
        #[allow(clippy::disallowed_methods)]
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    Ok(Output {
        status,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

/// A temporary folder, removed on drop.
struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Result<Self, String> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("aib-release-wf-{}-{n}-{tag}", std::process::id()));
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

fn put(p: &Path, data: &[u8]) -> Res {
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(p, data).map_err(|e| format!("{}: {e}", p.display()))
}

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

#[cfg(unix)]
fn mode_of(p: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .ok()
        .map(|m| m.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(_: &Path) -> Option<u32> {
    None
}

/// A program on PATH (no `which` crate: walk PATH).
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// SHA-256 (lowercase hex) by `shasum -a 256`, as the macOS install block checks it.
fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let o = output_within(
        Command::new("shasum").args(["-a", "256"]),
        "shasum",
        Some(data),
    )?;
    let s = String::from_utf8_lossy(&o.stdout);
    let h = s.split_whitespace().next().unwrap_or_default();
    ensure!(
        o.status.success() && h.len() == 64,
        "shasum rc {:?}: {s}",
        o.status.code()
    );
    Ok(h.to_owned())
}

/// One job of a workflow: after `  NAME:` up to the next `  job_name-2:` line, the Python test's
/// `^  [a-z][\w-]*:` (docs-only-ci's `[a-z][a-z-]*` is narrower: 9ad07 REVIEW-pr996-rust L3).
fn job(yml: &str, name: &str) -> Result<String, String> {
    let head = format!("  {name}:\n");
    let mut lines = yml.split_inclusive('\n');
    lines
        .by_ref()
        .find(|l| *l == head)
        .ok_or_else(|| format!("no job {name}"))?;
    Ok(lines.take_while(|l| !is_job_line(l)).collect())
}

/// `^  [a-z][\w-]*:\n`
fn is_job_line(l: &str) -> bool {
    l.strip_prefix("  ")
        .and_then(|r| r.strip_suffix(":\n"))
        .is_some_and(|n| {
            let mut ch = n.chars();
            ch.next().is_some_and(|c| c.is_ascii_lowercase())
                && ch.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// The `run: |` script of the step with `id: <id>` in `job`, its indentation removed.
fn step_script(yml: &str, job_name: &str, id: &str) -> Result<String, String> {
    let blk = job(yml, job_name)?;
    let i = blk
        .find(&format!("id: {id}"))
        .ok_or_else(|| format!("{job_name}: no step id {id}"))?;
    let lines: Vec<&str> = blk[i..].lines().collect();
    let k = lines
        .iter()
        .position(|l| l.trim() == "run: |")
        .ok_or_else(|| format!("{job_name}/{id}: no run: |"))?;
    let first = lines.get(k + 1).ok_or("empty run")?;
    let ind = first.len() - first.trim_start().len();
    let mut out = Vec::new();
    for ln in &lines[k + 1..] {
        if !ln.trim().is_empty() && ln.len() - ln.trim_start().len() < ind {
            break;
        }
        out.push(ln.get(ind..).unwrap_or(""));
    }
    Ok(out.join("\n") + "\n")
}

/// The values of lines `<prefix><value>` (the whole rest of the line, no whitespace), in order.
fn line_values<'a>(s: &'a str, prefix: &str) -> Vec<&'a str> {
    s.lines()
        .filter_map(|l| l.strip_prefix(prefix))
        .filter(|v| !v.is_empty() && !v.contains(char::is_whitespace))
        .collect()
}

/// The first token after `<prefix>` on each line that starts with it (a comment may follow).
fn line_firsts<'a>(s: &'a str, prefix: &str) -> Vec<&'a str> {
    s.lines()
        .filter_map(|l| l.strip_prefix(prefix)?.split_whitespace().next())
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `s` starts with a run of chars matching `f`: (the run, the rest).
fn take(s: &str, f: impl Fn(char) -> bool) -> Option<(&str, &str)> {
    let n = s.find(|c: char| !f(c)).unwrap_or(s.len());
    (n > 0).then(|| s.split_at(n))
}

/// Matrix rows `target: <t>, exe: <e>, plat: <p>, arch: <a>` → (t, p, a).
fn matrix_rows(s: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("target: ") {
        rest = &rest[i + "target: ".len()..];
        let row = (|| {
            let (t, r) = take(rest, |c| is_word(c) || c == '-')?;
            let r = r.strip_prefix(", exe: ")?;
            // `exe: \S+, plat`: the value is everything up to `, plat: ` (it may end in a comma)
            let (e, r) = r.split_once(", plat: ")?;
            if e.is_empty() || e.contains(char::is_whitespace) {
                return None;
            }
            let (p, r) = take(r, |c| is_word(c) || c == '-')?;
            let r = r.strip_prefix(", arch: ")?;
            let (a, _) = take(r, is_word)?;
            Some((t.to_owned(), p.to_owned(), a.to_owned()))
        })();
        out.extend(row);
    }
    out
}

/// `target: <t>, exe` → t, in order.
fn matrix_targets(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("target: ") {
        rest = &rest[i + "target: ".len()..];
        if let Some((t, r)) = take(rest, |c| is_word(c) || c == '-') {
            if r.starts_with(", exe") {
                out.push(t.to_owned());
            }
        }
    }
    out
}

/// What a check reads: the repository root and its files.
pub struct Ctx {
    root: PathBuf,
}

impl Ctx {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }
    fn read(&self, rel: &str) -> Result<String, String> {
        std::fs::read_to_string(self.root.join(rel)).map_err(|e| format!("{rel}: {e}"))
    }
    fn wf(&self) -> Result<String, String> {
        self.read(RELEASE_YML)
    }
    fn docs(&self, f: &str) -> Result<String, String> {
        self.read(&format!("docs/aibd/{f}"))
    }
    /// The first fenced block of `lang` in docs/aibd/`f`.
    fn block(&self, f: &str, lang: &str) -> Result<String, String> {
        let t = self.docs(f)?;
        let open = format!("```{lang}\n");
        let i = t
            .find(&open)
            .ok_or_else(|| format!("{f}: no ```{lang} block"))?
            + open.len();
        let j = t[i..]
            .find("```")
            .ok_or_else(|| format!("{f}: ```{lang} not closed"))?;
        Ok(t[i..i + j].to_owned())
    }
    /// The workspace version (`^version = "..."` in Cargo.toml).
    fn cur(&self) -> Result<String, String> {
        let t = self.read("Cargo.toml")?;
        t.lines()
            .find_map(|l| {
                l.strip_prefix("version = \"")
                    .and_then(|r| r.split_once('"'))
                    .map(|(v, _)| v.to_owned())
            })
            .ok_or_else(|| "Cargo.toml: no version line".into())
    }
    /// NOTES_LITERAL, then every other RELEASE-NOTES-*.md of docs/aibd/, sorted.
    fn notes(&self) -> Result<Vec<String>, String> {
        let dir = self.root.join("docs/aibd");
        let mut more: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| {
                n.starts_with("RELEASE-NOTES-")
                    && n.ends_with(".md")
                    && !NOTES_LITERAL.contains(&n.as_str())
            })
            .collect();
        more.sort();
        let mut out: Vec<String> = NOTES_LITERAL.iter().map(|s| (*s).to_owned()).collect();
        out.extend(more);
        Ok(out)
    }
    /// INSTALL ×2 and every notes file.
    fn pasted(&self) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = INSTALLS.iter().map(|s| (*s).to_owned()).collect();
        out.extend(self.notes()?);
        Ok(out)
    }
    /// Andy 11-16: from preview.6 the notes install on Windows with cmd; preview.1–5 PowerShell.
    fn cmd_pasted(&self, f: &str) -> bool {
        !INSTALLS.contains(&f) && !NOTES_LITERAL[..5].contains(&f)
    }
    fn ver_of(&self, f: &str) -> Result<String, String> {
        match f
            .strip_prefix("RELEASE-NOTES-")
            .and_then(|r| r.strip_suffix(".md"))
        {
            Some(v) => Ok(v.to_owned()),
            None => self.cur(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// R: aibd-release.yml as text

fn r1_triggers(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    ensure!(
        t.lines().any(|l| l == "    tags: [\"aibd-v*\"]"),
        "R1: only tags aibd-v* (no `    tags: [\"aibd-v*\"]` line)"
    );
    lacks(&t, "pull_request_target", "R1")?;
    lacks(&t, "workflow_dispatch", "R1 a tag only, no manual release")?;
    has(
        &t,
        "- \".github/workflows/aibd-release.yml\"",
        "R1 a change to it runs it",
    )
}

fn r2_permissions(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let head = &t[..t.find("\njobs:").ok_or("no jobs:")?];
    ensure!(
        head.lines()
            .collect::<Vec<_>>()
            .windows(2)
            .any(|w| w[0] == "permissions:" && w[1] == "  contents: read"),
        "R2: top-level permissions must be contents: read"
    );
    let mut writes = Vec::new();
    for n in ["meta", "build", "draft", "verify", "publish"] {
        if job(&t, n)?.contains("contents: write") {
            writes.push(n);
        }
    }
    ensure!(
        writes == ["draft", "verify", "publish"],
        "R2: contents: write only in draft / verify / publish, got {writes:?}"
    );
    let key = "uses: actions/checkout@v4\n";
    let mut n = 0;
    for (i, _) in t.match_indices(key) {
        n += 1;
        let mut block = String::new();
        let mut it = t[i + key.len()..].lines();
        if it.next().is_some_and(|l| l.trim() == "with:") {
            block.extend(
                it.take_while(|l| l.get(..10).is_some_and(|h| h.trim().is_empty()))
                    .map(|l| format!("{l}\n")),
            );
        }
        ensure!(
            block.contains("persist-credentials: false"),
            "R2: a checkout without persist-credentials: false (checkout #{n})"
        );
    }
    ensure!(n >= 3, "R2: expected at least 3 checkouts, got {n}");
    let t2 = t.replace("aibd-release.yml", "");
    for bad in ["pypi", "twine", "self-hosted"] {
        lacks(&t2, bad, "R2")?;
    }
    lacks(
        &cx.read(".github/workflows/release.yml")?,
        "aibd-release",
        "R2 release.yml stays PyPI's",
    )
}

fn r3_build(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let b = job(&t, "build")?;
    let targets = line_values(&b, "          - target: ");
    ensure!(
        targets == ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"],
        "R3: build targets {targets:?} (11-08: no Intel Mac to verify on)"
    );
    lacks(&t, "macos-15-intel", "R3")?;
    has(
        &job(&t, "draft")?,
        &format!("EXPECTED_FILES: \"{}\"", targets.len()),
        "R3 draft's file count follows the matrix",
    )?;
    ensure!(
        matrix_targets(&job(&t, "verify")?) == targets,
        "R3: the verify matrix must follow build"
    );
    has(
        &b,
        "cargo build --release --locked -p aibd -p aib-fixture-tree --target \"$TARGET\"",
        "R3",
    )?;
    ensure!(
        line_firsts(&b, "            plat: ") == ["macos-aarch64", "windows-x86_64"],
        "R3: plat"
    );
    ensure!(
        line_firsts(&b, "            arch: ") == ["arm64", "x86_64"],
        "R3: arch"
    );
    has(
        &b,
        "[ \"$out\" = \"aibd $VERSION $PLAT\" ]",
        "R3 --version exactly",
    )?;
    lacks(
        &t,
        "*\"$VERSION\"*",
        "R3 --version is never a substring match",
    )?;
    has(&b, "[ \"$m\" = \"$ARCH\" ]", "R3")?;
    has(&b, "if \"$bin\" selfcheck; then", "R3 selfcheck by if")?;
    has(&b, "if-no-files-found: error", "R3")
}

fn r4_publish_guards(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    for n in ["draft", "verify", "publish"] {
        has(&job(&t, n)?, "if: needs.meta.outputs.publish == 'true'", n)?;
    }
    let d = job(&t, "draft")?;
    has(&d, "already exist", "R4")?;
    has(
        &d,
        "gh release create \"$TAG\" --draft \"${kind[@]}\" --latest=false --verify-tag",
        "R4",
    )?;
    has(
        &d,
        "if [ \"$STABLE\" = true ]; then kind=(); title=\"aibd $VERSION\"",
        "R4",
    )?;
    has(
        &d,
        "else kind=(--prerelease); title=\"aibd $VERSION (preview)\"; fi",
        "R4",
    )?;
    has(&d, "STABLE: ${{ needs.meta.outputs.stable }}", "R4")?;
    has(&d, "RELEASE-NOTES-${VERSION}.md", "R4")?;
    has(&d, "[ \"$n\" -eq \"$EXPECTED_FILES\" ]", "R4")
}

fn r6_verify(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let v = job(&t, "verify")?;
    has(&v, "needs: [meta, draft]", "R6")?;
    has(&v, "-c mine.sha", "R6")?;
    has(&v, "if \"./$NAME\" selfcheck; then", "R6")?;
    has(&v, "[ \"$out\" = \"aibd $VERSION $PLAT\" ]", "R6")?;
    has(&v, "[ \"$m\" = \"$ARCH\" ]", "R6")?;
    let parts: Vec<&str> = v.split("- name: run what was uploaded").collect();
    ensure!(parts.len() == 2, "R6: one `run what was uploaded` step");
    has(parts[0], "GH_TOKEN", "R6 the download step has the token")?;
    lacks(parts[1], "GH_TOKEN", "R6 the run step never gets the token")?;
    lacks(
        &v[..v.find("steps:").ok_or("verify: no steps")?],
        "GH_TOKEN",
        "R6 the token is not job env",
    )?;
    let rows = matrix_rows(&v);
    let want = [
        ("aarch64-apple-darwin", "macos-aarch64", "arm64"),
        ("x86_64-pc-windows-msvc", "windows-x86_64", "x86_64"),
    ];
    ensure!(
        rows.len() == 2
            && rows
                .iter()
                .zip(want)
                .all(|(r, w)| r.0 == w.0 && r.1 == w.1 && r.2 == w.2),
        "R6: verify matrix {rows:?}"
    );
    Ok(())
}

fn r7_order(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let p = job(&t, "publish")?;
    has(&p, "STABLE: ${{ needs.meta.outputs.stable }}", "R7")?;
    has(
        &p,
        "if [ \"$STABLE\" = true ]; then pre=false; latest=true; else pre=true; latest=false; fi",
        "R7 X.Y.Z a release and the latest, a preview never",
    )?;
    has(
        &p,
        "-X PATCH \"repos/$GH_REPO/releases/$RID\" -F draft=false -F prerelease=$pre -f make_latest=$latest",
        "R7",
    )?;
    has(
        &p,
        "[ \"$got\" = \"draft=false prerelease=$pre tag=$TAG\" ]",
        "R7",
    )?;
    has(
        &p,
        "[ \"$latest\" = \"$TAG\" ] || { echo \"::error::$TAG is a release but",
        "R7",
    )?;
    has(
        &p,
        "[ \"$latest\" != \"$TAG\" ] || { echo \"::error::$TAG became the repo's latest release\"",
        "R7",
    )?;
    has(&p, "releases/latest", "R7")?;
    lacks(
        &p,
        "|| true",
        "R7 an unreadable latest is never a confirmation",
    )?;
    has(&p, "*\"HTTP 404\"*) latest=\"\"", "R7")?;
    lacks(&p, "gh release create", "R7")?;
    lacks(
        &(job(&t, "draft")? + &job(&t, "verify")?),
        "PATCH",
        "R7 only publish patches",
    )?;
    has(
        &p,
        "needs: [meta, draft, verify]",
        "R7 verify all green first",
    )?;
    let mut at = Vec::new();
    for n in ["meta", "build", "draft", "verify", "publish"] {
        at.push(
            t.find(&format!("\n  {n}:\n"))
                .ok_or_else(|| format!("no job {n}"))?,
        );
    }
    ensure!(at.windows(2).all(|w| w[0] < w[1]), "R7: job order");
    Ok(())
}

fn r8_by_release_id(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    for bad in [
        "gh release view",
        "gh release download",
        "gh release edit",
        "releases/tags/",
    ] {
        lacks(&t, bad, "R8 a draft is never found by tag")?;
    }
    let d = job(&t, "draft")?;
    has(&d, "release_id: ${{ steps.mk.outputs.release_id }}", "R8")?;
    has(&d, "echo \"release_id=$ids\" >> \"$GITHUB_OUTPUT\"", "R8")?;
    has(&d, "rel_ids true", "R8")?;
    has(&d, "expected exactly one draft", "R8")?;
    for n in ["verify", "publish"] {
        let j = job(&t, n)?;
        has(&j, "RID: ${{ needs.draft.outputs.release_id }}", n)?;
        has(&j, "[ -n \"$RID\" ]", n)?;
    }
    let v = job(&t, "verify")?;
    has(&v, "repos/$GH_REPO/releases/$RID/assets", "R8")?;
    has(
        &v,
        "-H \"Accept: application/octet-stream\" \"repos/$GH_REPO/releases/assets/$aid\"",
        "R8",
    )
}

fn r9_smokes(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let (b, v) = (job(&t, "build")?, job(&t, "verify")?);
    // the smokes' program is built by itself, after aibd: never in one command with it (cargo
    // would join the features the two ask of a crate, and the shipped aibd would change)
    before(
        &b,
        "cargo build --release --locked -p aibd -p aib-fixture-tree --target \"$TARGET\"",
        "\n          cargo build --release --locked -p aib-verify --target \"$TARGET\"\n",
        "R9 the smokes' program after aibd",
    )?;
    let here = "if \"target/${TARGET}/release/aib-verify${EXE}\"";
    has(&b, &format!("{here} api-smoke \"dist/${{NAME}}\""), "R9")?;
    has(
        &b,
        &format!("{here} sessions-smoke --require --fixture \"target/${{TARGET}}/release/aib-fixture-tree${{EXE}}\" \"dist/${{NAME}}\""),
        "R9",
    )?;
    before(&b, "selfcheck rc 0", " api-smoke ", "R9")?;
    before(
        &b,
        " sessions-smoke ",
        "upload-artifact",
        "R9 no upload before the smokes",
    )?;
    let parts: Vec<&str> = v.split("- name: run what was uploaded").collect();
    ensure!(parts.len() == 2, "R9: one `run what was uploaded` step");
    has(
        parts[1],
        "if \"../fx/aib-verify${EXE}\" api-smoke \"./$NAME\"",
        "R9 the smoke runs the downloaded file",
    )?;
    has(
        parts[1],
        "if \"../fx/aib-verify${EXE}\" sessions-smoke --require --fixture \"../fx/aib-fixture-tree${EXE}\" \"./$NAME\"",
        "R9",
    )?;
    lacks(parts[1], "GH_TOKEN", "R9")?;
    before(
        &v,
        "uses: actions/checkout@v4",
        "gh api",
        "R9 checkout cleans the folder: before the download",
    )?;
    has(
        &t,
        "- \"crates/aib-verify/src/**\"",
        "R9 a change to a smoke runs this workflow",
    )?;
    has(
        &b,
        "path: |\n            target/${{ matrix.target }}/release/aib-fixture-tree${{ matrix.exe }}\n            target/${{ matrix.target }}/release/aib-verify${{ matrix.exe }}\n",
        "R9 verify gets the smokes' program with the fixture, as an artifact of this run",
    )?;
    lacks(&t, "-smoke.py", "R9 the smokes need no Python")?;
    ensure!(
        cx.root.join("crates/aib-verify/src/smoke.rs").is_file(),
        "R9: crates/aib-verify/src/smoke.rs is missing"
    );
    Ok(())
}

fn r11_aib_capture(cx: &Ctx) -> Res {
    let t = cx.wf()?;
    let (b, d, v) = (job(&t, "build")?, job(&t, "draft")?, job(&t, "verify")?);
    let sign = "/usr/bin/codesign -s - -f --options runtime --identifier app.Ez2.AIB.aibd \"dist/${NAME}\"";
    let cap = "AIB_CAPTURE_TARGET=\"$TARGET\" bash scripts/release/aib-capture-mac.sh \"dist/${NAME}\" \"dist/${cname}\"";
    before(
        &b,
        sign,
        cap,
        "R11 aibd signed first, aib-capture built for its CDHash",
    )?;
    before(
        &b,
        cap,
        "- name: smoke (--version, selfcheck)",
        "R11 the smoke runs the signed file",
    )?;
    has(
        &cx.read("scripts/release/aib-capture-mac.sh")?,
        "--entitlements",
        "R11",
    )?;
    lacks(
        &b,
        "--entitlements",
        "R11 aibd has no entitlement (aib-signlint C1)",
    )?;
    has(&b, "chmod 555 \"dist/${cname}\"", "R11")?;
    has(
        &b,
        "[ \"$rc\" = 5 ] || { echo \"::error::${cname} select from a shell exited $rc, want 5\"",
        "R11",
    )?;
    has(&b, "name: ${{ env.CAPTURE }}", "R11")?;
    has(&d, "CAPTURE_FILES: \"1\"", "R11")?;
    has(&d, "pattern: aib-capture-*", "R11")?;
    has(&d, "sha256sum aibd-* aib-capture-* > SHA256SUMS", "R11")?;
    has(&d, "dist/aibd-* dist/aib-capture-* dist/SHA256SUMS", "R11")?;
    ensure!(
        d.matches("CAPTURE_FILES + ").count() == 2,
        "R11: both draft read-backs count aib-capture"
    );
    has(
        &v,
        "[ \"$RUNNER_OS\" = macOS ] && wants=\"$wants $CAPTURE\"",
        "R11",
    )?;
    has(&v, "grep \" ${CAPTURE}\\$\" SHA256SUMS >> mine.sha", "R11")?;
    has(
        &v,
        "[ \"${#want}\" = 40 ] && [ \"$got\" = \"$want\" ]",
        "R11 the downloaded aib-capture is built for the downloaded aibd",
    )?;
    has(&v, "/usr/bin/codesign -v --strict \"$f\"", "R11")?;
    has(
        &v,
        "rc=0; \"./$CAPTURE\" select \"$RUNNER_TEMP/never.png\" || rc=$?",
        "R11 the downloaded aib-capture refuses select from a shell (aeb5c L2)",
    )?;
    has(
        &v,
        "[ \"$rc\" = 5 ] || { echo \"::error::$CAPTURE select from a shell exited $rc, want 5\"",
        "R11",
    )?;
    has(
        &v,
        "[ -z \"$ent\" ] || { echo \"::error::$f has entitlements: $ent\"",
        "R11 (afb95 L1)",
    )?;
    has(
        &v,
        "= app.Ez2.AIB.capture ] ||",
        "R11 aib-capture signed as itself (afb95 L1)",
    )?;
    has(
        &v,
        "= app.Ez2.AIB.aibd ] ||",
        "R11 aibd signed as itself (afb95 L1)",
    )
}

fn r12_cloud_host(cx: &Ctx) -> Res {
    let c = cx.read(CLOUD_HOST_YML)?;
    has(
        &c,
        "case \"$ver\" in *-preview.*) echo \"stable=false\" >> \"$GITHUB_OUTPUT\" ;; *) echo \"stable=true\" >> \"$GITHUB_OUTPUT\" ;; esac",
        "R12",
    )?;
    ensure!(
        c.matches("STABLE: ${{ needs.meta.outputs.stable }}")
            .count()
            == 2,
        "R12: draft and publish both read stable"
    );
    has(
        &c,
        "if [ \"$STABLE\" = true ]; then kind=(); else kind=(--prerelease); fi",
        "R12",
    )?;
    has(
        &c,
        "gh release create \"$TAG\" --draft \"${kind[@]}\" --latest=false",
        "R12",
    )?;
    lacks(&c, "--draft --prerelease", "R12")?;
    has(
        &c,
        "-F draft=false -F prerelease=$pre -f make_latest=false",
        "R12",
    )?;
    lacks(&c, "make_latest=true", "R12 latest stays aibd's")?;
    has(
        &c,
        "[ \"$got\" = \"draft=false prerelease=$pre tag=$TAG\" ]",
        "R12",
    )?;
    ensure!(
        c.matches("if [ \"$STABLE\" = true ]; then pre=false; else pre=true; fi")
            .count()
            == 2,
        "R12: the write and the read-back decide the same way"
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// R10 / R11b: the draft step run with a fake gh

const FAKE_GH: &str = r#"#!/bin/bash
# fake gh: list call N answers $FAKE/list.N (else list.default; 'FAIL' => rc 1); create is logged;
#   a read by id answers $FAKE/one. Every call is logged to $FAKE/calls.
echo "$*" >> "$FAKE/calls"
if [ "$1 $2" = "release create" ]; then touch "$FAKE/created"; exit 0; fi
case "$*" in
  *"--paginate repos/"*"/releases?per_page=100"*)
    n=$(( $(cat "$FAKE/n" 2>/dev/null || echo 0) + 1 )); echo $n > "$FAKE/n"
    f="$FAKE/list.$n"; [ -f "$f" ] || f="$FAKE/list.default"
    if [ "$(cat "$f")" = FAIL ]; then echo "HTTP 502" >&2; exit 1; fi
    cat "$f"; exit 0;;
  *"repos/"*"/releases/"*) cat "$FAKE/one"; exit 0;;
esac
echo "fake gh: unexpected $*" >&2; exit 9
"#;

const TAG9: &str = "aibd-v0.2.0-preview.9";
const LINE9: &str = "77\taibd-v0.2.0-preview.9\ttrue\n";
const ONE_OK: &str = "draft=true tag=aibd-v0.2.0-preview.9 assets=3";

/// One aib-capture in the draft: (file, build line or none, the sha SHA256SUMS gives).
struct Cap<'a> {
    line: Option<&'a str>,
    sha: &'a str,
}

struct DraftOut {
    rc: i32,
    got: String,
    sleeps: usize,
    log: String,
    notes: String,
    created: bool,
}

fn run_draft(
    script: &str,
    lists: &[(usize, &str)],
    one: &str,
    cap: Option<&Cap>,
) -> Result<DraftOut, String> {
    let d = Tmp::new("draft")?;
    let (fake, work, rt) = (d.0.join("fake"), d.0.join("work"), d.0.join("rt"));
    put(
        &work.join("docs/aibd/RELEASE-NOTES-0.2.0-preview.9.md"),
        b"notes\n",
    )?;
    put(&fake.join("gh"), FAKE_GH.as_bytes())?;
    put(
        &fake.join("sleep"),
        b"#!/bin/bash\necho \"$1\" >> \"$FAKE/sleeps\"\n",
    )?;
    make_exec(&fake.join("gh"))?;
    make_exec(&fake.join("sleep"))?;
    put(&fake.join("list.default"), b"")?;
    for (n, body) in lists {
        put(&fake.join(format!("list.{n}")), body.as_bytes())?;
    }
    put(&fake.join("one"), format!("{one}\n").as_bytes())?;
    std::fs::create_dir_all(&rt).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(work.join("dist")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(work.join("capture-lines")).map_err(|e| e.to_string())?;
    if let Some(c) = cap {
        let n = "aib-capture-0.2.0-preview.9-aarch64-apple-darwin";
        put(&work.join("dist").join(n), b"cap")?;
        put(
            &work.join("dist/SHA256SUMS"),
            format!("{}  {n}\n", c.sha).as_bytes(),
        )?;
        if let Some(l) = c.line {
            put(
                &work.join("capture-lines").join(format!("{n}.line")),
                format!("{l}\n").as_bytes(),
            )?;
        }
    }
    let out = d.0.join("out");
    let path = format!(
        "{}:{}",
        fake.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let p = output_within(
        Command::new("bash")
            .args(["--noprofile", "--norc", "-eo", "pipefail", "-c", script])
            .current_dir(&work)
            .env("FAKE", &fake)
            .env("PATH", path)
            .env("TAG", TAG9)
            .env("VERSION", "0.2.0-preview.9")
            .env("GH_REPO", "o/r")
            .env("EXPECTED_FILES", "2")
            .env("GITHUB_OUTPUT", &out)
            .env("RUNNER_TEMP", &rt)
            .env("CAPTURE_FILES", if cap.is_some() { "1" } else { "0" }),
        "bash",
        None,
    )?;
    let sleeps = std::fs::read_to_string(fake.join("sleeps"))
        .map(|s| s.split_whitespace().count())
        .unwrap_or(0);
    Ok(DraftOut {
        rc: p.status.code().unwrap_or(-1),
        got: std::fs::read_to_string(&out).unwrap_or_default(),
        sleeps,
        log: format!(
            "{}{}",
            String::from_utf8_lossy(&p.stdout),
            String::from_utf8_lossy(&p.stderr)
        ),
        notes: std::fs::read_to_string(rt.join("notes.md")).unwrap_or_default(),
        created: fake.join("created").exists(),
    })
}

fn draft_script(cx: &Ctx) -> Result<String, String> {
    step_script(&cx.wf()?, "draft", "mk")
}

fn r10_draft_step(cx: &Ctx) -> Res {
    let s = draft_script(cx)?;
    // R10a: listed late ⇒ retried, id passed on (call 1 = the look for an old one)
    let o = run_draft(&s, &[(2, ""), (3, ""), (4, LINE9)], ONE_OK, None)?;
    ensure!(o.rc == 0, "R10a rc {}\n{}", o.rc, o.log);
    has(&o.got, "release_id=77", "R10a")?;
    ensure!(o.sleeps == 2, "R10a: slept {}\n{}", o.sleeps, o.log);
    has(&o.log, "not listed yet (try 1/6", "R10a")?;
    // R10b: never listed ⇒ red after 6 tries, no id
    let o = run_draft(&s, &[], ONE_OK, None)?;
    ensure!(o.rc == 1, "R10b rc {}\n{}", o.rc, o.log);
    has(&o.log, "expected exactly one draft", "R10b")?;
    lacks(&o.got, "release_id", "R10b")?;
    ensure!(o.sleeps == 5, "R10b: 6 looks, 5 waits; slept {}", o.sleeps);
    // R10c: two drafts ⇒ stop at once
    let two = format!("{LINE9}78\taibd-v0.2.0-preview.9\ttrue\n");
    let o = run_draft(&s, &[(2, &two)], ONE_OK, None)?;
    ensure!(
        o.rc == 1 && o.sleeps == 0,
        "R10c rc {} sleeps {}\n{}",
        o.rc,
        o.sleeps,
        o.log
    );
    lacks(&o.got, "release_id", "R10c")?;
    // R10d: a list read failure is not retried as empty
    let o = run_draft(&s, &[(2, "FAIL")], ONE_OK, None)?;
    ensure!(
        o.rc != 0 && o.sleeps == 0,
        "R10d rc {} sleeps {}\n{}",
        o.rc,
        o.sleeps,
        o.log
    );
    lacks(&o.got, "release_id", "R10d")?;
    // R10e: the read-back by id must be a draft of this tag with every file
    for one in [
        "draft=false tag=aibd-v0.2.0-preview.9 assets=3",
        "draft=true tag=aibd-v0.2.0-preview.9 assets=2",
        "draft=true tag=aibd-v0.2.0-preview.8 assets=3",
    ] {
        let o = run_draft(&s, &[(2, LINE9)], one, None)?;
        ensure!(o.rc == 1, "R10e {one}: rc {}\n{}", o.rc, o.log);
        has(&o.log, "reads back as", one)?;
        lacks(&o.got, "release_id", one)?;
    }
    Ok(())
}

/// K1–K3 on the step text: each broken step lets through what its R10 case refuses.
fn r10_knives(cx: &Ctx) -> Res {
    let s = draft_script(cx)?;
    let k1 = {
        let a = s
            .find("ids=\"\"\nfor try in ")
            .ok_or("K1 anchor (ids=\"\" / for try in) not found")?;
        let e = s[a..].find("done\n").ok_or("K1: no done")? + a + "done\n".len();
        format!("{}ids=$(rel_ids true)\n{}", &s[..a], &s[e..])
    };
    let k2 = s.replace("[ \"$got\" = \"$want\" ] ||", "true ||");
    let k3 = s.replace(
        "[ -n \"$ids\" ] && break",
        "[ \"$(printf '%s\\n' \"$ids\" | grep -c .)\" = 1 ] && break",
    );
    for (tag, k) in [("K1", &k1), ("K2", &k2), ("K3", &k3)] {
        ensure!(*k != s, "{tag}: anchor missed, the knife did not land");
    }
    let o = run_draft(&k1, &[(2, ""), (3, LINE9)], ONE_OK, None)?;
    ensure!(
        o.rc == 1,
        "K1 without the retry must be red on listed-late\n{}",
        o.log
    );
    let o = run_draft(
        &k2,
        &[(2, LINE9)],
        "draft=false tag=aibd-v0.2.0-preview.9 assets=3",
        None,
    )?;
    ensure!(
        o.rc == 0,
        "K2 without the read-back lets draft=false through (R10e bites)\n{}",
        o.log
    );
    let two = format!("{LINE9}78\taibd-v0.2.0-preview.9\ttrue\n");
    let o = run_draft(&k3, &[(2, &two)], ONE_OK, None)?;
    ensure!(
        o.sleeps == 5,
        "K3 retrying on two sleeps more (R10c bites): {}",
        o.sleeps
    );
    Ok(())
}

fn r11b_build_line_in_notes(cx: &Ctx) -> Res {
    let s = draft_script(cx)?;
    let sha = "a".repeat(64);
    let cd = "b".repeat(40);
    let line = format!("aib-capture {sha} for aibd {cd}");
    let one4 = "draft=true tag=aibd-v0.2.0-preview.9 assets=4";
    let o = run_draft(
        &s,
        &[(2, LINE9)],
        one4,
        Some(&Cap {
            line: Some(&line),
            sha: &sha,
        }),
    )?;
    ensure!(o.rc == 0, "R11b rc {}\n{}", o.rc, o.log);
    has(&o.got, "release_id=77", "R11b")?;
    ensure!(o.notes.starts_with("notes\n"), "R11b notes: {}", o.notes);
    has(
        &o.notes,
        &format!("{line}  (aib-capture-0.2.0-preview.9-aarch64-apple-darwin)"),
        "R11b the build line in the notes",
    )?;
    let other = format!("aib-capture {} for aibd {cd}", "c".repeat(64));
    for (case, line, sha) in [
        ("another sha", Some(other.as_str()), sha.as_str()),
        ("no line", None, sha.as_str()),
        ("not in SHA256SUMS", Some(line.as_str()), ""),
    ] {
        let o = run_draft(&s, &[(2, LINE9)], one4, Some(&Cap { line, sha }))?;
        ensure!(o.rc == 1, "R11b {case}: rc {}\n{}", o.rc, o.log);
        ensure!(
            !o.created,
            "R11b {case}: no draft may be created\n{}",
            o.log
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// R5: the meta step on a fake Cargo.toml

fn run_meta(
    script: &str,
    version: &str,
    ref_type: &str,
    ref_name: &str,
) -> Result<(i32, String, String), String> {
    let d = Tmp::new("meta")?;
    // "" = a Cargo.toml whose [workspace.package] says none
    let version = match version {
        "" => String::new(),
        v => format!("version = \"{v}\"\n"),
    };
    put(
        &d.0.join("Cargo.toml"),
        // other versions around it: only the workspace's own is the release's
        format!(
            "[package]\nversion = \"9.9.9\"\n\n[workspace.package]\nedition = \"2021\"\n{version}\n\
             [workspace.dependencies]\nversion = \"8.8.8\"\n"
        )
        .as_bytes(),
    )?;
    let out = d.0.join("out");
    let p = output_within(
        Command::new("bash")
            .args(["-e", "-c", script])
            .current_dir(&d.0)
            .env("REF_TYPE", ref_type)
            .env("REF_NAME", ref_name)
            .env("GITHUB_OUTPUT", &out),
        "bash",
        None,
    )?;
    Ok((
        p.status.code().unwrap_or(-1),
        std::fs::read_to_string(&out).unwrap_or_default(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&p.stdout),
            String::from_utf8_lossy(&p.stderr)
        ),
    ))
}

fn r5_meta(cx: &Ctx) -> Res {
    let s = step_script(&cx.wf()?, "meta", "v")?;
    let (rc, got, log) = run_meta(&s, "0.2.0-preview.1", "tag", "aibd-v0.2.0-preview.1")?;
    ensure!(rc == 0, "R5 preview tag rc {rc}\n{log}");
    for w in ["publish=true", "version=0.2.0-preview.1", "stable=false"] {
        has(&got, w, "R5 preview tag")?;
    }
    let (rc, got, log) = run_meta(&s, "0.2.0-preview.1", "tag", "aibd-v0.2.0-preview.2")?;
    ensure!(
        rc == 1,
        "R5 a tag that does not match Cargo.toml: rc {rc}\n{log}"
    );
    lacks(&got, "publish=true", "R5 mismatch")?;
    let (rc, got, log) = run_meta(&s, "2.0.0", "tag", "aibd-v2.0.0")?;
    ensure!(rc == 0, "R5 2.0.0 rc {rc}\n{log}");
    has(&got, "publish=true", "R5 2.0.0")?;
    has(&got, "stable=true", "R5 X.Y.Z is a release from 2.0.0")?;
    for bad in [
        "0.2.0-rc.1",
        "0.2.0-preview",
        "0.2.0-preview.1-x",
        "0.2-preview.1",
        "0.2.0-preview.a",
    ] {
        let (rc, got, _) = run_meta(&s, bad, "tag", &format!("aibd-v{bad}"))?;
        ensure!(rc == 1, "R5 only X.Y.Z or X.Y.Z-preview.N: {bad} rc {rc}");
        lacks(&got, "publish=true", bad)?;
    }
    let (rc, _, log) = run_meta(&s, "1.12.30-preview.12", "tag", "aibd-v1.12.30-preview.12")?;
    ensure!(rc == 0, "R5 1.12.30-preview.12 rc {rc}\n{log}");
    let (rc, got, log) = run_meta(&s, "0.2.0-preview.1", "branch", "feat/x")?;
    ensure!(rc == 0, "R5 a branch rc {rc}\n{log}");
    has(&got, "publish=false", "R5 a branch never publishes")?;
    // no version is not an empty one; the cloud host's workflow reads it the same way
    let cloud = step_script(&cx.read(CLOUD_HOST_YML)?, "meta", "v")?;
    for (of, s) in [(RELEASE_YML, &s), (CLOUD_HOST_YML, &cloud)] {
        let (rc, got, _) = run_meta(s, "", "branch", "feat/x")?;
        ensure!(rc == 1, "R5 {of}: no version in Cargo.toml: rc {rc}");
        lacks(&got, "version=", of)?;
        let (rc, got, log) = run_meta(s, "0.2.0-preview.1", "branch", "feat/x")?;
        ensure!(rc == 0, "R5 {of} rc {rc}\n{log}");
        has(&got, "version=0.2.0-preview.1", of)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// D: INSTALL and the release notes

fn d1_install_notes(cx: &Ctx) -> Res {
    for f in INSTALLS {
        let t = cx.docs(f)?;
        for w in ["SHA256SUMS", "shasum -a 256 -c", "Get-FileHash"] {
            has(&t, w, f)?;
        }
        ensure!(
            t.contains("DRAFT") || t.contains("草稿"),
            "{f}: owner-facing text is marked draft (Andy reads it first)"
        );
        ensure!(
            t.contains("not signed") || t.contains("沒有簽章"),
            "{f}: says the files are not signed"
        );
        before(
            &t,
            "shasum -a 256 -c",
            "--version",
            &format!("{f}: the checksum before running"),
        )?;
    }
    Ok(())
}

fn d6_follow_the_version(cx: &Ctx) -> Res {
    let cur = cx.cur()?;
    let cur_notes = format!("RELEASE-NOTES-{cur}.md");
    ensure!(
        cx.root.join("docs/aibd").join(&cur_notes).exists(),
        "D6: docs/aibd/{cur_notes} is missing (aibd-release.yml drafts from it)"
    );
    ensure!(
        cx.notes()?.contains(&cur_notes),
        "D6: {cur_notes} is not read"
    );
    for f in [INSTALLS[0], INSTALLS[1], cur_notes.as_str()] {
        let sh = format!("\n{}", cx.block(f, "sh")?);
        has(
            &sh,
            &format!("\nV={cur}\n"),
            &format!("{f}: the macOS block's V= follows Cargo.toml"),
        )?;
        if cx.cmd_pasted(f) {
            let bat = format!("\n{}", cx.block(f, "bat")?);
            has(
                &bat,
                &format!("\nset V={cur}\n"),
                &format!("{f}: the Windows cmd block's V"),
            )?;
        } else {
            has(
                &cx.block(f, "powershell")?,
                &format!("$V = \"{cur}\""),
                &format!("{f}: the Windows block's $V"),
            )?;
        }
    }
    Ok(())
}

const FAKE_CURL: &str = r#"#!/bin/sh
# fake curl: `curl -fLO URL...` copies basename(URL) from $SRC; missing file => rc 22 like curl -f
for a in "$@"; do case "$a" in -*) ;; *) n=${a##*/}; [ -f "$SRC/$n" ] || exit 22; cp "$SRC/$n" "./$n" ;; esac; done
"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sums {
    Ok,
    NoBinary,
    Bad,
    Missing,
    CapBad,
    CapMissing,
}

struct BlockRun {
    rc: i32,
    installed: bool,
    ran: Vec<String>,
    log: String,
    /// aib-capture placed: (bytes, mode); none when the block fetches none or placed none.
    capture: Option<(Vec<u8>, Option<u32>)>,
}

/// The macOS block of `f` run by bash in a throwaway HOME (pasted in ~/Downloads), with a fake
/// curl serving the release files.
fn run_block(cx: &Ctx, f: &str, sums: Sums, stale: bool) -> Result<BlockRun, String> {
    let ver = cx.ver_of(f)?;
    let name = format!("aibd-{ver}-aarch64-apple-darwin");
    let sh = cx.block(f, "sh")?;
    let d = Tmp::new("block")?;
    let (home, src, fbin) = (d.0.join("home"), d.0.join("src"), d.0.join("fbin"));
    for p in [home.join("Downloads"), src.clone(), fbin.clone()] {
        std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let mark = d.0.join("ran.log");
    let quoted = format!("'{}'", mark.display().to_string().replace('\'', "'\\''"));
    if stale {
        // a last attempt left an old binary + old SHA256SUMS in ~/Downloads and an old install
        let old = format!("#!/bin/sh\necho \"stale $*\" >> {quoted}\n");
        put(&home.join("Downloads").join(&name), old.as_bytes())?;
        put(
            &home.join("Downloads/SHA256SUMS"),
            format!("{}  {name}\n", sha256_hex(old.as_bytes())?).as_bytes(),
        )?;
        put(&home.join(".local/bin/aibd"), b"old install\n")?;
    }
    // INSTALL and every notes file whose Mac block fetches it place aib-capture beside aibd,
    // checked on its own SHA256SUMS line (9ad07 REVIEW-pr996 M1)
    let cap = INSTALLS.contains(&f) || sh.contains("aib-capture-");
    let cname = format!("aib-capture-{ver}-aarch64-apple-darwin");
    if cap {
        put(&src.join(&cname), b"capture build")?;
    }
    let exe = src.join(&name);
    if sums != Sums::NoBinary {
        put(
            &exe,
            format!("#!/bin/sh\necho \"$*\" >> {quoted}\n").as_bytes(),
        )?;
    }
    let good = match std::fs::read(&exe) {
        Ok(b) => sha256_hex(&b)?,
        Err(_) => "0".repeat(64),
    };
    let mut lines = match sums {
        Sums::Bad => format!("{}  {name}\n", "f".repeat(64)),
        Sums::Missing => format!("{good}  aibd-other\n"),
        _ => format!("{good}  {name}\n"),
    };
    if cap && sums != Sums::CapMissing {
        let csum = if sums == Sums::CapBad {
            "f".repeat(64)
        } else {
            sha256_hex(b"capture build")?
        };
        lines.push_str(&format!("{csum}  {cname}\n"));
    }
    put(&src.join("SHA256SUMS"), lines.as_bytes())?;
    put(&fbin.join("curl"), FAKE_CURL.as_bytes())?;
    make_exec(&fbin.join("curl"))?;
    let here = list_dir(Path::new("."));
    let path = format!(
        "{}:{}",
        fbin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // run where a user pastes it (~/Downloads holds the stale files); never in the repo / cwd
    let p = output_within(
        Command::new("bash")
            .args(["-c", &sh])
            .current_dir(home.join("Downloads"))
            .env("HOME", &home)
            .env("SRC", &src)
            .env("PATH", path),
        "bash",
        None,
    )?;
    let leaked: Vec<String> = list_dir(Path::new("."))
        .into_iter()
        .filter(|n| !here.contains(n))
        .collect();
    ensure!(
        leaked.is_empty(),
        "{f}: the install block's downloads landed in the test's cwd: {leaked:?}"
    );
    let inst = home.join(".local/bin/aibd");
    let installed = std::fs::read(&inst).is_ok_and(|b| b != b"old install\n");
    let ran = std::fs::read_to_string(&mark)
        .map(|s| s.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    let c = home.join(".local/bin/aib-capture");
    let capture = if cap && c.exists() {
        Some((std::fs::read(&c).unwrap_or_default(), mode_of(&c)))
    } else {
        None
    };
    Ok(BlockRun {
        rc: p.status.code().unwrap_or(-1),
        installed,
        ran,
        log: format!(
            "{}{}",
            String::from_utf8_lossy(&p.stdout),
            String::from_utf8_lossy(&p.stderr)
        ),
        capture,
    })
}

fn list_dir(p: &Path) -> Vec<String> {
    std::fs::read_dir(p)
        .map(|it| {
            it.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn ran_twice(r: &BlockRun) -> bool {
    r.rc == 0 && r.installed && r.ran == ["--version", "selfcheck"]
}

fn refused(r: &BlockRun) -> bool {
    r.rc != 0 && !r.installed && r.ran.is_empty() && r.capture.is_none()
}

fn tools_for_blocks() -> bool {
    on_path("shasum") && on_path("bash")
}

fn d2_install_blocks(cx: &Ctx) -> Res {
    if !tools_for_blocks() {
        return skipped("D2: needs shasum + bash");
    }
    for f in INSTALLS {
        let r = run_block(cx, f, Sums::Ok, false)?;
        ensure!(
            ran_twice(&r),
            "D2 {f} ok: rc {} installed {} ran {:?}\n{}",
            r.rc,
            r.installed,
            r.ran,
            r.log
        );
        ensure!(
            r.capture
                .as_ref()
                .is_some_and(|(b, m)| b == b"capture build" && (m.is_none() || *m == Some(0o555))),
            "D2 {f}: aib-capture beside aibd, mode 555; got {:?}\n{}",
            r.capture.as_ref().map(|c| c.1),
            r.log
        );
        for case in [
            Sums::CapBad,
            Sums::CapMissing,
            Sums::Bad,
            Sums::Missing,
            Sums::NoBinary,
        ] {
            let r = run_block(cx, f, case, false)?;
            ensure!(
                refused(&r),
                "D2 {f} {case:?}: nothing installed, run or placed; rc {} installed {} ran {:?} capture {}\n{}",
                r.rc,
                r.installed,
                r.ran,
                r.capture.is_some(),
                r.log
            );
        }
        let r = run_block(cx, f, Sums::NoBinary, true)?;
        ensure!(
            r.rc != 0 && !r.installed && r.ran.is_empty(),
            "D2 {f} stale files, download fails: the old files are never installed or run\n{}",
            r.log
        );
    }
    Ok(())
}

fn d2_notes_blocks(cx: &Ctx) -> Res {
    if !tools_for_blocks() {
        return skipped("D2 notes: needs shasum + bash");
    }
    for f in cx.notes()? {
        let r = run_block(cx, &f, Sums::Ok, false)?;
        ensure!(
            ran_twice(&r),
            "D2 {f} ok: rc {} installed {} ran {:?}\n{}",
            r.rc,
            r.installed,
            r.ran,
            r.log
        );
        let mut cases = vec![Sums::Bad];
        if cx.block(&f, "sh")?.contains("aib-capture-") {
            cases.extend([Sums::CapBad, Sums::CapMissing]);
        }
        for case in cases {
            let r = run_block(cx, &f, case, false)?;
            ensure!(
                refused(&r),
                "D2 {f} {case:?}: rc {} installed {} ran {:?}\n{}",
                r.rc,
                r.installed,
                r.ran,
                r.log
            );
        }
    }
    Ok(())
}

/// A line with each closed `"…"` pair emptied, as the Python test's `re.sub(r'"[^"]*"', '""', ln)`:
/// a # inside double quotes does not count (e.g. a URL fragment); an unclosed `"` keeps the rest,
/// so a # after it still counts (9ad07 REVIEW-pr996-rust L1).
fn drop_quoted(ln: &str) -> String {
    let mut code = String::new();
    let mut rest = ln;
    while let Some(i) = rest.find('"') {
        let Some(j) = rest[i + 1..].find('"') else {
            break;
        };
        code.push_str(&rest[..i]);
        code.push_str("\"\"");
        rest = &rest[i + 1 + j + 1..];
    }
    code.push_str(rest);
    code
}

/// D4: macOS Terminal is an interactive zsh with interactivecomments off: `V=… # x` empties V.
fn d4_no_comments(cx: &Ctx) -> Res {
    for f in cx.pasted()? {
        for (n, ln) in cx.block(&f, "sh")?.lines().enumerate() {
            let code = drop_quoted(ln);
            ensure!(
                !code.contains('#'),
                "D4 {f} line {}: a # comment breaks an interactive zsh paste (V becomes empty)",
                n + 1
            );
        }
    }
    Ok(())
}

/// D5: an interactive zsh (-f, interactivecomments off) pasting the setting lines gets V and F.
fn d5_zsh_paste(cx: &Ctx) -> Res {
    if !on_path("zsh") {
        return skipped("D5: needs zsh (macOS Terminal's default shell)");
    }
    for f in cx.pasted()? {
        let sh = cx.block(&f, "sh")?;
        let setup: Vec<&str> = sh
            .lines()
            .take_while(|l| {
                let mut ch = l.chars();
                ch.next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && l.split_once('=').is_some_and(|(k, _)| {
                        k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    })
            })
            .collect();
        ensure!(
            setup.iter().any(|l| l.starts_with("V=")) && setup.iter().any(|l| l.starts_with("F=")),
            "D5 {f}: the block starts with V= and F= lines: {setup:?}"
        );
        let paste = format!(
            "unsetopt interactivecomments\nPS1=''\n{}\nprint -r -- \"@@V=[$V] F=[$F] C=[${{C-@unset}}]\"\nexit\n",
            setup.join("\n")
        );
        let home = Tmp::new("zsh")?;
        let o = output_within(
            Command::new("zsh")
                .args(["-f", "-i"])
                .env("HOME", &home.0)
                .env("ZDOTDIR", &home.0),
            "zsh",
            Some(paste.as_bytes()),
        )?;
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let got = out
            .split_once("@@V=[")
            .and_then(|(_, r)| r.split_once("] F=["))
            .and_then(|(v, r)| r.split_once("] C=[").map(|(f, r)| (v, f, r)))
            .and_then(|(v, f, r)| {
                r.split_once(']')
                    .map(|(c, _)| (v.to_owned(), f.to_owned(), c.to_owned()))
            })
            .ok_or_else(|| format!("D5 {f}: no @@ line\n{out}"))?;
        let ver = cx.ver_of(&f)?;
        ensure!(
            got.0 == ver,
            "D5 {f}: V is {:?}, want {ver:?} (a # read as a command)\n{out}",
            got.0
        );
        let name = format!("aibd-{ver}-aarch64-apple-darwin");
        ensure!(
            got.1 == name,
            "D5 {f}: F is {:?}, want {name:?}\n{out}",
            got.1
        );
        // aeb5c REVIEW-pr996-release-capture-r1 L1: C (aib-capture) has its value too; the INSTALL
        // pages must set it (older notes, from before aib-capture, have no C= line)
        let want_c = format!("aib-capture-{ver}-aarch64-apple-darwin");
        if setup.iter().any(|l| l.starts_with("C=")) {
            ensure!(
                got.2 == want_c,
                "D5 {f}: C is {:?}, want {want_c:?}\n{out}",
                got.2
            );
        } else {
            ensure!(
                !INSTALLS.contains(&f.as_str()),
                "D5 {f}: the block sets C= (aib-capture) next to V= and F="
            );
        }
        lacks(&out, "command not found", &f)?;
    }
    Ok(())
}

/// D3: the Windows order (PowerShell for INSTALL and preview.1–5, cmd from preview.6).
fn d3_windows_order(cx: &Ctx) -> Res {
    for f in cx.pasted()? {
        if cx.cmd_pasted(&f) {
            let b = cx.block(&f, "bat")?;
            lacks(&b.to_lowercase(), "powershell", &f)?;
            lacks(
                &b,
                "skip=",
                "D3 certutil's title line is already filtered by findstr /v; a skip would drop the hash line",
            )?;
            let at = |w: &str| b.find(w).ok_or_else(|| format!("D3 {f}: missing {w:?}"));
            let i_get = at("curl.exe -fL -o")?;
            let i_hash = at("certutil -hashfile")?;
            let i_cmp = at("findstr /b /i /c:\"%GOT%  %F%\"")?;
            let i_del = at("|| (del \"%D%\\aibd.exe\"")?;
            let i_run = at("--version")?;
            ensure!(
                i_get < i_hash && i_hash < i_cmp && i_cmp < i_del && i_del < i_run,
                "D3 {f}: download, hash, compare, delete-on-mismatch, run"
            );
            has(&b[i_del..i_run], "if exist \"%D%\\aibd.exe\"", &f)?;
            ensure!(at("set GOT=none")? < i_hash, "D3 {f}: GOT starts as none");
            continue;
        }
        let b = cx.block(&f, "powershell")?;
        let first = b.lines().map(str::trim).find(|l| !l.is_empty());
        ensure!(
            first == Some("$ErrorActionPreference = \"Stop\""),
            "D3 {f}: ErrorActionPreference Stop first"
        );
        let at = |w: &str| b.find(w).ok_or_else(|| format!("D3 {f}: missing {w:?}"));
        let i_none = at("if (-not $line) { Remove-Item")?;
        let i_cmp = at("if (-not $want -or $want -ne $got) { Remove-Item")?;
        let i_unblock = at("Unblock-File")?;
        let i_run = at("--version")?;
        ensure!(
            at("Get-FileHash")? < i_cmp && i_none < i_cmp && i_cmp < i_unblock && i_unblock < i_run,
            "D3 {f}: order"
        );
        ensure!(b.matches("throw").count() == 2, "D3 {f}: two throws");
    }
    Ok(())
}

/// ci.yml's docs job runs this on every pull request and main push; while the Python file is
/// gone its Rust-only step skips it (docs_only.py, frozen, still lists it).
fn ci_runs_release_wf(cx: &Ctx) -> Res {
    let ci = cx.read(".github/workflows/ci.yml")?;
    let docs = job(&ci, "docs")?;
    has(
        &docs,
        "\n          cargo run -q --locked -p aib-xtask -- release-wf --no-skip\n",
        "ci.yml docs job runs aib-xtask release-wf --no-skip (a check that cannot run is red)",
    )?;
    has(
        &docs,
        "command -v zsh >/dev/null || { sudo apt-get update -qq && sudo apt-get install -y -qq zsh; }\n",
        "ci.yml docs job installs zsh before release-wf (D5 runs, not skipped)",
    )?;
    ensure!(
        !cx.root.join(RETIRED).exists(),
        "{RETIRED} is back: it is aib-xtask release-wf now (no new or changed Python)"
    );
    has(
        &docs,
        &format!("if [ \"$t\" = {RETIRED} ] && [ ! -e \"$t\" ]; then"),
        "ci.yml's Rust-only step skips the retired file while it is gone",
    )
}

// ---------------------------------------------------------------------------------------------

pub type Check = (&'static str, fn(&Ctx) -> Res);

pub fn checks() -> Vec<Check> {
    vec![
        ("r1-triggers", r1_triggers),
        ("r2-permissions", r2_permissions),
        ("r3-build-and-smoke", r3_build),
        ("r4-publish-guards", r4_publish_guards),
        ("r5-meta-step", r5_meta),
        ("r6-verify", r6_verify),
        ("r7-draft-verify-publish", r7_order),
        ("r8-draft-by-release-id", r8_by_release_id),
        ("r9-api-and-sessions-smoke", r9_smokes),
        ("r10-draft-step", r10_draft_step),
        ("r10-knives", r10_knives),
        ("r11-aib-capture", r11_aib_capture),
        ("r11b-build-line-in-notes", r11b_build_line_in_notes),
        ("r12-cloud-host", r12_cloud_host),
        ("d1-install-notes", d1_install_notes),
        ("d2-install-blocks", d2_install_blocks),
        ("d2-notes-blocks", d2_notes_blocks),
        ("d3-windows-order", d3_windows_order),
        ("d4-no-comments", d4_no_comments),
        ("d5-zsh-paste", d5_zsh_paste),
        ("d6-follow-the-version", d6_follow_the_version),
        ("ci-runs-release-wf", ci_runs_release_wf),
    ]
}

pub fn run(args: &[String]) -> u8 {
    let (no_skip, args) = match args {
        [f, rest @ ..] if f == "--no-skip" => (true, rest),
        _ => (false, args),
    };
    let root = match args {
        [] => ".",
        [r] if !r.starts_with('-') => r.as_str(),
        _ => {
            eprintln!("usage: aib-xtask release-wf [--no-skip] [ROOT]");
            return 2;
        }
    };
    NO_SKIP.store(no_skip, Ordering::Relaxed);
    let cx = Ctx::new(Path::new(root));
    let mut bad = 0usize;
    let all = checks();
    for (name, f) in &all {
        match f(&cx) {
            Ok(()) => println!("ok   {name}"),
            Err(e) => {
                bad += 1;
                println!("::error::release-wf {name}: {e}");
            }
        }
    }
    let skip = SKIPPED.load(Ordering::Relaxed);
    println!(
        "release-wf: {} checks, {bad} failed, {skip} skipped (a tool missing here)",
        all.len()
    );
    u8::from(bad > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .to_path_buf()
    }

    /// The repository passes every check (the runs need bash; Windows runs them in the docs job).
    #[cfg(unix)]
    #[test]
    fn the_repo_passes_release_wf() {
        let cx = Ctx::new(&root());
        let bad: Vec<String> = checks()
            .into_iter()
            .filter_map(|(name, f)| f(&cx).err().map(|e| format!("{name}: {e}")))
            .collect();
        assert!(bad.is_empty(), "reason: release_wf_red\n{}", bad.join("\n"));
    }

    #[test]
    fn only_closed_quotes_hide_a_hash() {
        assert_eq!(
            drop_quoted(r#"U="https://x/#a" V=1"#),
            r#"U="" V=1"#,
            "reason: drop_quoted pair"
        );
        assert!(
            drop_quoted(r#"V="1 # x"#).contains('#'),
            "reason: drop_quoted unclosed"
        );
        assert!(
            drop_quoted(r#"A="" B="c" # x"#).contains('#'),
            "reason: drop_quoted after pairs"
        );
    }

    #[test]
    fn a_job_ends_at_a_name_with_digits_or_underscores() {
        let y = "jobs:\n  one:\n    a: 1\n  two_2:\n    b: 2\n  three-x:\n    c: 3\n";
        assert_eq!(
            job(y, "one").unwrap(),
            "    a: 1\n",
            "reason: job_end_underscore"
        );
        assert_eq!(
            job(y, "two_2").unwrap(),
            "    b: 2\n",
            "reason: job_end_hyphen"
        );
        assert!(
            !is_job_line("  Two:\n") && !is_job_line("    two:\n"),
            "reason: job_line_shape"
        );
    }

    #[test]
    fn matrix_rows_read_the_verify_matrix() {
        let v = "  - {os: macos-latest, target: aarch64-apple-darwin, exe: \"\", plat: macos-aarch64, arch: arm64}\n  - {os: windows-latest, target: x86_64-pc-windows-msvc, exe: \".exe\", plat: windows-x86_64, arch: x86_64}\n";
        let rows = matrix_rows(v);
        assert_eq!(rows.len(), 2, "reason: matrix_rows {rows:?}");
        assert_eq!(rows[1].1, "windows-x86_64", "reason: matrix_rows");
        assert_eq!(
            matrix_targets(v),
            ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"],
            "reason: matrix_targets"
        );
    }
}
