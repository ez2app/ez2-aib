//! Single-worker knife executor (DESIGN-swift-knife-08de5-1129 r4, slice 1).
//!
//! Runs knives in an isolated temporary root (`--from-commit <sha>` or `--from-worktree`),
//! never mutating the caller's working tree. Supports both Cargo knives and direct Node
//! page knives (`apps/web/...` -> `node apps/web/test/ws-static.test.cjs`).

use crate::anchor::{apply, restored};
use crate::outcome::{decide, Leftovers, Outcome, Run};
use crate::read_sh::{parse_sh, ShItem};
use crate::spec::Knife;
use aib_sys::run_group::run_with_timeout;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const MARKER_FILE: &str = ".aib-knife-root";
const PAGE_TIMEOUT_S: u64 = 60;

/// Source tree mode for the temporary root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Commit(String),
    Worktree,
}

/// Four-category summary counts (DESIGN-swift-knife-08de5-1129 r4 §2 / §10.5).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    pub bit: usize,
    pub survived: usize,
    pub not_fallen: usize,
    pub not_run: usize,
}

impl Summary {
    pub fn exit_code(&self, total: usize) -> i32 {
        if total == 0 || self.not_run > 0 {
            return 2;
        }
        if self.survived > 0 || self.not_fallen > 0 {
            return 1;
        }
        0
    }
}

/// An isolated temporary root guarded by a random-token marker file.
pub struct TempRoot {
    pub path: PathBuf,
    token: String,
}

impl TempRoot {
    pub fn create(prefix: &str) -> std::io::Result<Self> {
        let mut rnd = [0u8; 8];
        getrandom::fill(&mut rnd).map_err(|e| std::io::Error::other(format!("getrandom: {e}")))?;
        let token: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let path = std::env::temp_dir().join(format!("{prefix}-{token}"));
        fs::create_dir_all(&path)?;
        fs::write(path.join(MARKER_FILE), &token)?;
        Ok(Self { path, token })
    }

    /// Remove only if the marker file inside `self.path` still holds `self.token`.
    pub fn cleanup(self) {
        let marker = self.path.join(MARKER_FILE);
        if fs::read_to_string(&marker).ok().as_deref() == Some(self.token.as_str()) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn sha256_bytes(b: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().into()
}

/// Validate a knife target path is strictly relative, inside `root`, and not a symlink.
pub fn resolve_safe_target(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("absolute path refused: {rel}"));
    }
    for c in p.components() {
        if matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!("path escapes root: {rel}"));
        }
    }
    let joined = root.join(p);
    let meta = fs::symlink_metadata(&joined).map_err(|e| format!("missing {rel}: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!("symlink target refused: {rel}"));
    }
    let canon_root = fs::canonicalize(root).map_err(|e| format!("canonicalize root: {e}"))?;
    let canon_file = fs::canonicalize(&joined).map_err(|e| format!("canonicalize {rel}: {e}"))?;
    if !canon_file.starts_with(&canon_root) {
        return Err(format!("canonical path escapes root: {rel}"));
    }
    Ok(canon_file)
}

/// Copy worktree files into `dst`, skipping `.git`, `target*`, and symlinks.
/// Returns the count of skipped symlinks.
pub fn copy_worktree(src: &Path, dst: &Path) -> std::io::Result<usize> {
    let mut skipped_links = 0usize;
    copy_dir_rec(src, dst, &mut skipped_links)?;
    Ok(skipped_links)
}

fn copy_dir_rec(src: &Path, dst: &Path, skipped_links: &mut usize) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let n = name.to_string_lossy();
        if n == ".git" || n == "target" || n.starts_with("target-") || n == MARKER_FILE {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            *skipped_links += 1;
            continue;
        }
        let sp = entry.path();
        let dp = dst.join(&name);
        if ft.is_dir() {
            copy_dir_rec(&sp, &dp, skipped_links)?;
        } else if ft.is_file() {
            fs::copy(&sp, &dp)?;
        }
    }
    Ok(())
}

/// Populate a fresh [`TempRoot`] from either `git archive <sha>` or worktree copy.
pub fn populate_root(repo: &Path, src: &Source, root: &TempRoot) -> Result<(), String> {
    match src {
        Source::Commit(sha) => {
            let tar_out = std::process::Command::new("git")
                .args(["-C", &repo.to_string_lossy(), "archive", sha])
                .output()
                .map_err(|e| format!("git archive spawn: {e}"))?;
            if !tar_out.status.success() {
                return Err(format!(
                    "git archive {sha} failed: {}",
                    String::from_utf8_lossy(&tar_out.stderr)
                ));
            }
            let mut untar = std::process::Command::new("tar")
                .args(["-x", "-C", &root.path.to_string_lossy()])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("tar spawn: {e}"))?;
            if let Some(mut stdin) = untar.stdin.take() {
                use std::io::Write;
                stdin
                    .write_all(&tar_out.stdout)
                    .map_err(|e| format!("tar write: {e}"))?;
            }
            let st = untar.wait().map_err(|e| format!("tar wait: {e}"))?;
            if !st.success() {
                return Err(format!("tar extract failed: {st}"));
            }
            Ok(())
        }
        Source::Worktree => {
            let skipped =
                copy_worktree(repo, &root.path).map_err(|e| format!("copy worktree: {e}"))?;
            if skipped > 0 {
                eprintln!("note: skipped {skipped} symlink(s) while copying worktree");
            }
            Ok(())
        }
    }
}

/// Page knives on `apps/web/...` run `node apps/web/test/ws-static.test.cjs` directly.
pub fn is_page_knife(k: &Knife) -> bool {
    k.file.starts_with("apps/web/") && k.expect_fail == "the_page_is_checked_without_a_browser"
}

pub fn effective_cmd(k: &Knife) -> (Vec<String>, u64) {
    if is_page_knife(k) {
        return (
            vec!["node".into(), "apps/web/test/ws-static.test.cjs".into()],
            k.timeout_s.min(PAGE_TIMEOUT_S),
        );
    }
    (k.cmd.clone(), k.timeout_s)
}

/// Judge a Node page-knife run (`ws-static.test.cjs`):
/// `AssertionError` with `reason:` => `Bit`; other non-zero exit (SyntaxError, etc.) => `NotFallen`.
pub fn decide_node_page(
    anchor: usize,
    restored: Option<bool>,
    run: Option<&Run>,
) -> crate::outcome::Verdict {
    if anchor != 1 || restored != Some(true) {
        return decide(
            anchor,
            restored,
            run,
            "the_page_is_checked_without_a_browser",
        );
    }
    let Some(r) = run else {
        return decide(
            anchor,
            restored,
            None,
            "the_page_is_checked_without_a_browser",
        );
    };
    if r.timed_out || r.output.is_none() {
        return decide(
            anchor,
            restored,
            Some(r),
            "the_page_is_checked_without_a_browser",
        );
    }
    if r.rc == Some(0) {
        return crate::outcome::Verdict {
            outcome: Outcome::Survived,
            stop: false,
            failed: Vec::new(),
        };
    }
    let out = r.output.as_deref().unwrap_or("");
    if out.contains("AssertionError") && out.contains("reason:") {
        let reasons: Vec<String> = out
            .lines()
            .filter_map(|l| l.split("reason:").nth(1))
            .filter_map(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
            .collect();
        return crate::outcome::Verdict {
            outcome: Outcome::Bit,
            stop: false,
            failed: reasons,
        };
    }
    crate::outcome::Verdict {
        outcome: Outcome::NotFallen,
        stop: false,
        failed: Vec::new(),
    }
}

fn run_cmd_in(
    root: &Path,
    cmd: &[String],
    timeout_s: u64,
    target_dir: Option<&Path>,
) -> std::io::Result<Run> {
    let prog = OsString::from(&cmd[0]);
    let args: Vec<OsString> = cmd[1..].iter().map(OsString::from).collect();
    let mut env = Vec::new();
    if let Some(t) = target_dir {
        env.push((OsString::from("CARGO_TARGET_DIR"), t.as_os_str().to_owned()));
    }
    let g = run_with_timeout(&prog, &args, root, &env, Duration::from_secs(timeout_s))?;
    Ok(Run {
        rc: g.rc,
        timed_out: g.timed_out,
        leftovers: Leftovers::NoneSeen,
        output: Some(g.output),
    })
}

fn tail_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

/// Run one `.sh` knife script in an isolated temporary root.
pub fn run_sh_file(repo: &Path, sh_path: &Path, src: &Source) -> Result<Summary, String> {
    let sh_text =
        fs::read_to_string(sh_path).map_err(|e| format!("read {}: {e}", sh_path.display()))?;
    let items = parse_sh(&sh_text);

    match src {
        Source::Commit(sha) => println!("SOURCE commit={sha} (evidence-eligible)"),
        Source::Worktree => println!("SOURCE worktree (NOT for evidence / 不可當證據)"),
    }
    println!("NOTE: AI self-run is not a release gate / AI 自己跑的結果不算放行");

    let mut summary = Summary::default();
    let mut root = TempRoot::create("aib-knife-root").map_err(|e| format!("temp root: {e}"))?;
    if let Err(e) = populate_root(repo, src, &root) {
        root.cleanup();
        return Err(e);
    }
    let cargo_target = root.path.join("target");
    let mut baseline_ok: Option<Vec<String>> = None;

    for item in &items {
        match item {
            ShItem::Unparseable { line, raw, why } => {
                summary.not_run += 1;
                println!("NOT-RUN line={line} reason=unparseable({why}) raw={raw}");
            }
            ShItem::NonKnifeAction { line, raw } => {
                summary.not_run += 1;
                println!("NOT-RUN line={line} reason=non_knife_action raw={raw}");
            }
            ShItem::Knife(k) => {
                let (cmd, timeout_s) = effective_cmd(k);
                if baseline_ok.as_ref() != Some(&cmd) {
                    let base = run_cmd_in(&root.path, &cmd, timeout_s, Some(&cargo_target))
                        .map_err(|e| format!("baseline spawn: {e}"))?;
                    if base.timed_out || base.rc != Some(0) {
                        summary.not_run += 1;
                        println!(
                            "NOT-RUN {} reason=baseline_red rc={:?} timed_out={}",
                            k.name, base.rc, base.timed_out
                        );
                        continue;
                    }
                    baseline_ok = Some(cmd.clone());
                }

                let target_path = match resolve_safe_target(&root.path, &k.file) {
                    Ok(p) => p,
                    Err(why) => {
                        summary.not_run += 1;
                        println!("NOT-RUN {} reason=unsafe_path({why})", k.name);
                        continue;
                    }
                };
                let orig = fs::read_to_string(&target_path)
                    .map_err(|e| format!("read target {}: {e}", k.file))?;
                let orig_sha = sha256_bytes(orig.as_bytes());
                let mutated = match apply(&orig, &k.old, &k.new) {
                    Ok(m) => m,
                    Err(n) => {
                        let v = decide(n, None, None, &k.expect_fail);
                        summary.not_run += 1;
                        println!("NOT-RUN {} {}", k.name, v.outcome);
                        continue;
                    }
                };
                fs::write(&target_path, mutated.as_bytes())
                    .map_err(|e| format!("write mutated {}: {e}", k.file))?;

                let t0 = Instant::now();
                let run_res = run_cmd_in(&root.path, &cmd, timeout_s, Some(&cargo_target));
                // Always restore original file
                let restore_ok = fs::write(&target_path, orig.as_bytes()).is_ok()
                    && fs::read(&target_path).ok().is_some_and(|b| {
                        restored(orig.as_bytes(), &b) && sha256_bytes(&b) == orig_sha
                    });

                let run = match run_res {
                    Ok(r) => r,
                    Err(e) => {
                        summary.not_run += 1;
                        println!("NOT-RUN {} reason=spawn_error({e})", k.name);
                        if !restore_ok {
                            root.cleanup();
                            root = TempRoot::create("aib-knife-root").map_err(|e| e.to_string())?;
                            populate_root(repo, src, &root)?;
                            baseline_ok = None;
                        }
                        continue;
                    }
                };
                let secs = t0.elapsed().as_secs_f64();
                let v = if is_page_knife(k) {
                    decide_node_page(1, Some(restore_ok), Some(&run))
                } else {
                    decide(1, Some(restore_ok), Some(&run), &k.expect_fail)
                };
                match &v.outcome {
                    Outcome::Bit => {
                        summary.bit += 1;
                        println!("BIT {} secs={secs:.1} failed={:?}", k.name, v.failed);
                    }
                    Outcome::Survived => {
                        summary.survived += 1;
                        println!(
                            "SURVIVED {} secs={secs:.1} rc={:?} failed={:?}",
                            k.name, run.rc, v.failed
                        );
                    }
                    Outcome::NotFallen => {
                        summary.not_fallen += 1;
                        println!("NOT-FALLEN {} secs={secs:.1} rc={:?}", k.name, run.rc);
                        if let Some(out) = &run.output {
                            println!("--- tail 20 lines ---\n{}", tail_lines(out, 20));
                        }
                    }
                    Outcome::AnchorMissing(_) | Outcome::Undecided(_) => {
                        summary.not_run += 1;
                        println!("NOT-RUN {} secs={secs:.1} {}", k.name, v.outcome);
                    }
                }
                if v.stop {
                    // Dirty root (restore mismatch / timeout): discard & recreate fresh root
                    root.cleanup();
                    root = TempRoot::create("aib-knife-root").map_err(|e| e.to_string())?;
                    populate_root(repo, src, &root)?;
                    baseline_ok = None;
                }
            }
        }
    }

    root.cleanup();
    println!(
        "SUMMARY bit={} survived={} not_fallen={} not_run={} total={}",
        summary.bit,
        summary.survived,
        summary.not_fallen,
        summary.not_run,
        items.len()
    );
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_parent_dir_and_absolute_paths() {
        let root = TempRoot::create("aib-knife-test").unwrap();
        assert!(resolve_safe_target(&root.path, "/etc/passwd").is_err());
        assert!(resolve_safe_target(&root.path, "../outside").is_err());
        fs::write(root.path.join("ok.txt"), "hello").unwrap();
        assert!(resolve_safe_target(&root.path, "ok.txt").is_ok());
        let p = root.path.clone();
        root.cleanup();
        assert!(!p.exists());
    }

    #[test]
    fn page_knives_route_to_node_directly() {
        let k = Knife {
            name: "EZ1".into(),
            file: "apps/web/dist/ws.js".into(),
            old: "a".into(),
            new: "b".into(),
            expect_fail: "the_page_is_checked_without_a_browser".into(),
            cmd: vec!["cargo".into(), "test".into()],
            timeout_s: 900,
        };
        let (cmd, t) = effective_cmd(&k);
        assert_eq!(cmd, vec!["node", "apps/web/test/ws-static.test.cjs"]);
        assert_eq!(t, 60);
    }
}
