//! The four hands tools (`look`, `change`, `run`, `save`) and path/git-config guards for an
//! agy work seat (`DESIGN-agy-work-001c4-1214-r2c` §E, §G).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Maximum bytes read by `look` from one file.
pub const MAX_LOOK_BYTES: usize = 512 * 1024;

/// Maximum bytes returned in a tool reply (keeps head and tail, §E).
pub const MAX_REPLY_BYTES: usize = 16 * 1024;

/// Maximum seconds `run` / `save` waits before returning a handle to `agy` (which times out at 180 s, §D).
pub const WAIT_CAP_SECS: u64 = 150;

/// Maximum seconds a single `run` command may run before being stopped with no result (§D).
pub const MAX_RUN_SECS: u64 = 1200;

/// Outcome of waiting for a `run` / `save` job (§D).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// Still running after the wait window; caller should call `run` again with `wait: id`.
    StillRunning { id: u64 },
    /// Finished with real exit code and head/tail-truncated output.
    Finished { code: i32, output: String },
    /// Stopped after exceeding [`MAX_RUN_SECS`]; neither red nor green (§D).
    StoppedNoResult,
}

impl RunOutcome {
    /// Format as the plain-text reply returned to `agy` (§D).
    pub fn into_reply(self) -> String {
        match self {
            RunOutcome::StillRunning { id } => {
                format!("還在跑，編號 {id}，請再叫 run 並給 wait: {id}")
            }
            RunOutcome::Finished { code, output } => {
                format!("exit={code}\n{output}")
            }
            RunOutcome::StoppedNoResult => "被停、沒有結果（超過 20 分鐘上限）".to_owned(),
        }
    }
}

/// Directory names (case-insensitive) that `change` refuses at any depth (L3).
const CLOSED_DIRS: &[&str] = &[
    ".git", ".claude", ".codex", ".gemini", ".agents", ".cursor", ".grok",
];

/// Truncate `text` to at most `max_bytes`, keeping both head and tail (§E).
pub fn truncate_head_tail(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    if max_bytes < 64 {
        let mut end = max_bytes;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        return text[..end].to_owned();
    }
    let half = (max_bytes - 32) / 2;
    let mut head_end = half;
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len().saturating_sub(half);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    format!(
        "{}\n... [truncated {} bytes] ...\n{}",
        &text[..head_end],
        text.len() - head_end - (text.len() - tail_start),
        &text[tail_start..]
    )
}

/// Resolve `rel` strictly inside `work`, refusing `..`, root/prefix, symlinks on any
/// existing component, and (when `for_write`) `.git` or AI settings dirs at any depth (L3, L7).
pub fn safe_project_path(work: &Path, rel: &str, for_write: bool) -> Result<PathBuf, String> {
    if rel.is_empty() {
        return Err("empty path".to_owned());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err("path must be relative to the project folder".to_owned());
    }
    let work_real = fs::canonicalize(work).map_err(|e| format!("project folder error: {e}"))?;
    let mut cur = work_real.clone();
    for comp in rel_path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if for_write && CLOSED_DIRS.iter().any(|d| s.eq_ignore_ascii_case(d)) {
                    return Err(format!("refused closed folder component: {s}"));
                }
                cur.push(seg);
                if let Ok(meta) = fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return Err(format!("refused symlink: {}", cur.display()));
                    }
                }
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("path escapes project folder".to_owned());
            }
        }
    }
    Ok(cur)
}

/// `look`: read a regular file (or list a directory) inside `work`, never following symlinks (L7).
pub fn look(
    work: &Path,
    rel: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> Result<String, String> {
    let target = safe_project_path(work, rel, false)?;
    let meta = fs::symlink_metadata(&target).map_err(|e| format!("look failed: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("refused symlink".to_owned());
    }
    if meta.is_dir() {
        let mut entries = Vec::new();
        let rd = fs::read_dir(&target).map_err(|e| format!("read_dir failed: {e}"))?;
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let suffix = if item.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                "/"
            } else {
                ""
            };
            entries.push(format!("{name}{suffix}"));
        }
        entries.sort();
        return Ok(truncate_head_tail(&entries.join("\n"), MAX_REPLY_BYTES));
    }
    if !meta.is_file() {
        return Err("refused non-regular file".to_owned());
    }
    if meta.len() > MAX_LOOK_BYTES as u64 {
        return Err(format!(
            "file too large ({} bytes > {MAX_LOOK_BYTES})",
            meta.len()
        ));
    }
    let content = fs::read_to_string(&target).map_err(|e| format!("read failed: {e}"))?;
    let sliced = match (start_line, end_line) {
        (None, None) => content,
        _ => {
            let s = start_line.unwrap_or(1).max(1);
            let e = end_line.unwrap_or(usize::MAX);
            content
                .lines()
                .enumerate()
                .filter_map(|(idx, line)| {
                    let ln = idx + 1;
                    (ln >= s && ln <= e).then_some(line)
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    Ok(truncate_head_tail(&sliced, MAX_REPLY_BYTES))
}

/// `change`: replace `old_text` with `new_text` in `rel` inside `work` only when `old_text`
/// matches **exactly once** (§G); refuses symlinks, non-regular files, and closed dirs (L3, L7).
pub fn change(work: &Path, rel: &str, old_text: &str, new_text: &str) -> Result<String, String> {
    if old_text.is_empty() {
        return Err("old_text must not be empty".to_owned());
    }
    let target = safe_project_path(work, rel, true)?;
    let meta = fs::symlink_metadata(&target).map_err(|e| format!("change failed: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("refused symlink or non-regular file".to_owned());
    }
    let content = fs::read_to_string(&target).map_err(|e| format!("read failed: {e}"))?;
    let count = content.matches(old_text).count();
    if count != 1 {
        return Err(format!(
            "old_text matched {count} times in {rel} (must match exactly 1 time)"
        ));
    }
    let updated = content.replacen(old_text, new_text, 1);
    let mut f = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&target)
        .map_err(|e| format!("write failed: {e}"))?;
    f.write_all(updated.as_bytes())
        .map_err(|e| format!("write failed: {e}"))?;
    Ok(format!("changed {rel}"))
}

/// Forbidden git config keys / sections that can run arbitrary programs during `save` (§G).
const FORBIDDEN_GIT_KEYS: &[&str] = &[
    "filter.",
    "hookspath",
    "fsmonitor",
    "diff.external",
    "merge.",
    "sshcommand",
    "credential.helper",
    "uploadpack",
    "receivepack",
];

/// Check that `work` has no nested `.git` directories (case-insensitive) below root (§G).
pub fn has_nested_git(work: &Path) -> Result<(), String> {
    fn walk(dir: &Path, is_root: bool) -> Result<(), String> {
        let rd = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
        for entry in rd.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let path = entry.path();
            let meta =
                fs::symlink_metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?;
            if name_str.eq_ignore_ascii_case(".git") {
                if is_root {
                    continue;
                }
                return Err(format!("refused nested git folder: {}", path.display()));
            }
            if meta.is_dir() && !meta.file_type().is_symlink() {
                walk(&path, false)?;
            }
        }
        Ok(())
    }
    walk(work, true)
}

/// Check that `work`'s `.git/config` has no command-executing keys and `work` has no
/// `.gitmodules` or nested `.git` folders (§G).
pub fn check_git_save_safe(work: &Path) -> Result<(), String> {
    if work.join(".gitmodules").exists() {
        return Err("refused: .gitmodules (submodules not allowed)".to_owned());
    }
    has_nested_git(work)?;
    let cfg_path = work.join(".git").join("config");
    let cfg = fs::read_to_string(&cfg_path).map_err(|e| format!("cannot read .git/config: {e}"))?;
    let mut section = String::new();
    for raw_line in cfg.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = inner.to_ascii_lowercase();
            if section.starts_with("filter ") || section.starts_with("merge ") {
                return Err(format!("refused git config section: [{inner}]"));
            }
            continue;
        }
        if let Some((k, _)) = line.split_once('=') {
            let full = format!("{}.{}", section, k.trim().to_ascii_lowercase());
            for bad in FORBIDDEN_GIT_KEYS {
                if full.contains(bad) {
                    return Err(format!("refused git config key: {full}"));
                }
            }
        }
    }
    Ok(())
}

/// Remove `<work>/.git/index.lock` after confirming 0 git processes are running (§D).
pub fn clear_stale_index_lock(work: &Path) -> Result<(), String> {
    let lock = work.join(".git").join("index.lock");
    match fs::symlink_metadata(&lock) {
        Ok(m) if m.file_type().is_file() && !m.file_type().is_symlink() => {
            fs::remove_file(&lock).map_err(|e| format!("remove index.lock: {e}"))
        }
        Ok(_) => Err("index.lock is not a regular file".to_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("stat index.lock: {e}")),
    }
}

/// Safe `git` flags for `save` (§G): global/system config off, hooks off, fsmonitor/gpgsign/external-diff off.
const SAFE_GIT_FLAGS: &[&str] = &[
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "diff.external=",
];

fn run_git_boxed(
    prefix: &[std::ffi::OsString],
    work: &Path,
    seat_name: &str,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
) -> Result<(i32, String), String> {
    let mut cmd = if let Some((prog, rest)) = prefix.split_first() {
        let mut c = Command::new(prog);
        c.args(rest);
        c.arg("/usr/bin/git");
        c
    } else {
        Command::new("/usr/bin/git")
    };
    cmd.current_dir(work)
        .args(SAFE_GIT_FLAGS)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", seat_name)
        .env("GIT_AUTHOR_EMAIL", "")
        .env("GIT_COMMITTER_NAME", seat_name)
        .env("GIT_COMMITTER_EMAIL", "")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().map_err(|e| format!("spawn git: {e}"))?;
    if let Some(bytes) = stdin_bytes {
        if let Some(mut sin) = child.stdin.take() {
            sin.write_all(bytes)
                .map_err(|e| format!("write git stdin: {e}"))?;
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("wait git: {e}"))?;
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.stderr.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&String::from_utf8_lossy(&out.stderr));
    }
    Ok((code, text))
}

/// `save` in the third sandbox (§G): checks `.git/config` + nested `.git` + `.gitmodules`,
/// stages all changes, commits with `message` via stdin as `seat_name` (no email),
/// and verifies the new `HEAD` commit + changed files.
pub fn save_in_box(
    work: &Path,
    tmp: &Path,
    user_home: &Path,
    macos: Option<&str>,
    seat_name: &str,
    message: &str,
) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("commit message must not be empty".to_owned());
    }
    check_git_save_safe(work)?;
    let work_real = fs::canonicalize(work).map_err(|e| format!("work path: {e}"))?;
    let git_dir = work_real.join(".git");
    let prefix = crate::agy_box::git_words(
        &crate::agy_box::GitBox {
            work: &work_real,
            git_dir: &git_dir,
            tmp,
            user_home,
        },
        macos,
    )?;
    let (add_code, add_out) = run_git_boxed(&prefix, &work_real, seat_name, &["add", "-A"], None)?;
    if add_code != 0 {
        return Err(format!("git add failed (exit={add_code}): {add_out}"));
    }
    let (c_code, c_out) = run_git_boxed(
        &prefix,
        &work_real,
        seat_name,
        &["commit", "-F", "-"],
        Some(message.as_bytes()),
    )?;
    if c_code != 0 {
        return Err(format!("git commit failed (exit={c_code}): {c_out}"));
    }
    let (r_code, rev) = run_git_boxed(
        &prefix,
        &work_real,
        seat_name,
        &["rev-parse", "--short", "HEAD"],
        None,
    )?;
    let (s_code, files) = run_git_boxed(
        &prefix,
        &work_real,
        seat_name,
        &["show", "--name-only", "--format=", "HEAD"],
        None,
    )?;
    if r_code != 0 || s_code != 0 {
        return Err("saved commit, but HEAD verification failed".to_owned());
    }
    Ok(truncate_head_tail(
        &format!("saved {}\n{}", rev.trim(), files.trim()),
        MAX_REPLY_BYTES,
    ))
}

struct ActiveJob {
    pid: u32,
    started: Instant,
    output: Arc<Mutex<Vec<u8>>>,
    done_rx: mpsc::Receiver<std::io::Result<ExitStatus>>,
    waiter: Option<std::thread::JoinHandle<()>>,
    reader_handles: Vec<std::thread::JoinHandle<()>>,
}

/// Serialized per-seat `run` / `save` queue with 150 s wait cap and 20 min max runtime (§D, §G).
pub struct HandsQueue {
    next_id: u64,
    jobs: BTreeMap<u64, ActiveJob>,
    wait_cap: Duration,
    max_run: Duration,
}

impl Default for HandsQueue {
    fn default() -> Self {
        Self::new(
            Duration::from_secs(WAIT_CAP_SECS),
            Duration::from_secs(MAX_RUN_SECS),
        )
    }
}

impl HandsQueue {
    pub fn new(wait_cap: Duration, max_run: Duration) -> Self {
        Self {
            next_id: 1,
            jobs: BTreeMap::new(),
            wait_cap,
            max_run,
        }
    }

    pub fn has_running(&mut self) -> bool {
        self.reap_expired();
        !self.jobs.is_empty()
    }

    fn kill_pid(pid: u32) {
        #[cfg(unix)]
        if let Ok(raw) = i32::try_from(pid) {
            let _ = nix::sys::signal::kill(
                nix::unistd::Pid::from_raw(raw),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
        #[cfg(not(unix))]
        let _ = pid;
    }

    fn finish_job(mut job: ActiveJob) -> Vec<u8> {
        if let Some(w) = job.waiter.take() {
            let _ = w.join();
        }
        for h in job.reader_handles {
            let _ = h.join();
        }
        job.output.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn reap_expired(&mut self) {
        let now = Instant::now();
        let expired: Vec<u64> = self
            .jobs
            .iter()
            .filter_map(|(&id, j)| {
                (now.saturating_duration_since(j.started) >= self.max_run).then_some(id)
            })
            .collect();
        for id in expired {
            if let Some(j) = self.jobs.remove(&id) {
                Self::kill_pid(j.pid);
                let _ = Self::finish_job(j);
            }
        }
    }

    fn spawn_reader<R: Read + Send + 'static>(
        mut r: R,
        buf: Arc<Mutex<Vec<u8>>>,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            loop {
                match r.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut g) = buf.lock() {
                            if g.len() < 1024 * 1024 {
                                g.extend_from_slice(&chunk[..n]);
                            }
                        }
                    }
                }
            }
        })
    }

    /// Start a boxed command in `work`, wait up to `wait_cap`, and return [`RunOutcome`].
    pub fn start_and_wait(
        &mut self,
        prefix: &[std::ffi::OsString],
        work: &Path,
        tmp: &Path,
        command: &str,
    ) -> Result<RunOutcome, String> {
        if self.has_running() {
            return Err("another hands command is still running; wait for it first".to_owned());
        }
        let mut cmd = if let Some((prog, rest)) = prefix.split_first() {
            let mut c = Command::new(prog);
            c.args(rest);
            c.arg("/bin/bash");
            c
        } else {
            Command::new("/bin/bash")
        };
        cmd.current_dir(work)
            .arg("-c")
            .arg(command)
            .env("TMPDIR", tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("spawn run: {e}"))?;
        let pid = child.id();
        let output = Arc::new(Mutex::new(Vec::new()));
        let mut reader_handles = Vec::new();
        if let Some(out) = child.stdout.take() {
            reader_handles.push(Self::spawn_reader(out, output.clone()));
        }
        if let Some(err) = child.stderr.take() {
            reader_handles.push(Self::spawn_reader(err, output.clone()));
        }
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let _ = done_tx.send(child.wait());
        });
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.insert(
            id,
            ActiveJob {
                pid,
                started: Instant::now(),
                output,
                done_rx,
                waiter: Some(waiter),
                reader_handles,
            },
        );
        self.wait_job(id)
    }

    /// Wait up to `wait_cap` on an existing `id` (`run` with `wait: id`, §D).
    #[allow(clippy::disallowed_methods)] // ADR 0005: synchronous aibd mcp stdio loop; 150s per-tool wait cap
    pub fn wait_job(&mut self, id: u64) -> Result<RunOutcome, String> {
        let Some(job) = self.jobs.get(&id) else {
            return Err(format!("unknown or expired run id {id}"));
        };
        let remaining_max = self.max_run.saturating_sub(job.started.elapsed());
        if remaining_max.is_zero() {
            if let Some(j) = self.jobs.remove(&id) {
                Self::kill_pid(j.pid);
                let _ = Self::finish_job(j);
            }
            return Ok(RunOutcome::StoppedNoResult);
        }
        let timeout = self.wait_cap.min(remaining_max);
        match job.done_rx.recv_timeout(timeout) {
            Ok(Ok(status)) => {
                let raw = self
                    .jobs
                    .remove(&id)
                    .map(Self::finish_job)
                    .unwrap_or_default();
                let text = String::from_utf8_lossy(&raw);
                Ok(RunOutcome::Finished {
                    code: status.code().unwrap_or(-1),
                    output: truncate_head_tail(&text, MAX_REPLY_BYTES),
                })
            }
            Ok(Err(e)) => {
                if let Some(j) = self.jobs.remove(&id) {
                    let _ = Self::finish_job(j);
                }
                Err(format!("wait failed: {e}"))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if job.started.elapsed() >= self.max_run {
                    if let Some(j) = self.jobs.remove(&id) {
                        Self::kill_pid(j.pid);
                        let _ = Self::finish_job(j);
                    }
                    Ok(RunOutcome::StoppedNoResult)
                } else {
                    Ok(RunOutcome::StillRunning { id })
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(j) = self.jobs.remove(&id) {
                    let _ = Self::finish_job(j);
                }
                Err("wait channel disconnected".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn change_requires_exactly_one_match_and_refuses_closed_dirs() {
        let d = tempdir().unwrap();
        let f = d.path().join("a.txt");
        fs::write(&f, "one\ntwo\none\n").unwrap();

        assert!(change(d.path(), "a.txt", "missing", "x")
            .unwrap_err()
            .contains("matched 0 times"));
        assert!(change(d.path(), "a.txt", "one", "x")
            .unwrap_err()
            .contains("matched 2 times"));
        assert!(change(d.path(), "a.txt", "two", "TWO").is_ok());
        assert_eq!(fs::read_to_string(&f).unwrap(), "one\nTWO\none\n");

        fs::create_dir_all(d.path().join("sub/.GIT")).unwrap();
        fs::write(d.path().join("sub/.GIT/config"), "x").unwrap();
        assert!(change(d.path(), "sub/.GIT/config", "x", "y").is_err());
        assert!(change(d.path(), "../outside", "x", "y").is_err());
    }

    #[test]
    fn git_save_safe_refuses_filter_and_hooks_and_submodules() {
        let d = tempdir().unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        fs::write(
            d.path().join(".git/config"),
            "[core]\n\tbare = false\n[filter \"evil\"]\n\tsmudge = id\n",
        )
        .unwrap();
        assert!(check_git_save_safe(d.path())
            .unwrap_err()
            .contains("filter"));

        fs::write(
            d.path().join(".git/config"),
            "[core]\n\thooksPath = /tmp/hooks\n",
        )
        .unwrap();
        assert!(check_git_save_safe(d.path())
            .unwrap_err()
            .contains("hookspath"));

        fs::write(d.path().join(".git/config"), "[core]\n\tbare = false\n").unwrap();
        assert!(check_git_save_safe(d.path()).is_ok());

        fs::write(d.path().join(".gitmodules"), "").unwrap();
        assert!(check_git_save_safe(d.path())
            .unwrap_err()
            .contains(".gitmodules"));
    }

    #[test]
    fn truncate_keeps_head_and_tail() {
        let s = format!("{}MIDDLE{}", "A".repeat(200), "Z".repeat(200));
        let t = truncate_head_tail(&s, 120);
        assert!(t.starts_with("AAAA"));
        assert!(t.ends_with("ZZZZ"));
        assert!(t.contains("truncated"));
    }

    #[test]
    fn run_outcome_replies_match_design() {
        assert!(RunOutcome::StillRunning { id: 7 }
            .into_reply()
            .contains("wait: 7"));
        assert_eq!(
            RunOutcome::StoppedNoResult.into_reply(),
            "被停、沒有結果（超過 20 分鐘上限）"
        );
        assert_eq!(
            RunOutcome::Finished {
                code: 0,
                output: "ok".to_owned()
            }
            .into_reply(),
            "exit=0\nok"
        );
    }

    #[test]
    fn nested_git_and_stale_index_lock_handled() {
        let d = tempdir().unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        assert!(has_nested_git(d.path()).is_ok());
        fs::create_dir_all(d.path().join("sub/.GIT")).unwrap();
        assert!(has_nested_git(d.path()).is_err());

        let lock = d.path().join(".git/index.lock");
        fs::write(&lock, "pid").unwrap();
        assert!(clear_stale_index_lock(d.path()).is_ok());
        assert!(!lock.exists());
    }

    // r44 (R16): runs /bin/bash; aibd only reaches start_and_wait after agy_box::hands_words,
    // which refuses without a measured macOS sandbox, so off Unix the path does not exist
    #[cfg(unix)]
    #[test]
    fn hands_queue_wait_cap_and_resume() {
        let d = tempdir().unwrap();
        let mut q = HandsQueue::new(Duration::from_millis(80), Duration::from_secs(5));
        let first = q
            .start_and_wait(&[], d.path(), d.path(), "sleep 0.25; echo done")
            .unwrap();
        let RunOutcome::StillRunning { id } = first else {
            panic!("expected StillRunning, got {first:?}");
        };
        let mut final_out = None;
        for _ in 0..10 {
            match q.wait_job(id).unwrap() {
                RunOutcome::StillRunning { .. } => continue,
                other => {
                    final_out = Some(other);
                    break;
                }
            }
        }
        match final_out {
            Some(RunOutcome::Finished { code: 0, output }) => {
                assert!(output.contains("done"), "{output}");
            }
            other => panic!("expected Finished(0, done), got {other:?}"),
        }
    }
}
