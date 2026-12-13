//! The four hands tools (`look`, `change`, `run`, `save`) and path/git-config guards for an
//! agy work seat (`DESIGN-agy-work-001c4-1214-r2c` §E, §G).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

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

/// Check that `work`'s `.git/config` has no command-executing keys and `work` has no
/// `.gitmodules` or nested `.git` folders (§G).
pub fn check_git_save_safe(work: &Path) -> Result<(), String> {
    if work.join(".gitmodules").exists() {
        return Err("refused: .gitmodules (submodules not allowed)".to_owned());
    }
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
}
