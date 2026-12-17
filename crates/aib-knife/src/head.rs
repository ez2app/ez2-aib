//! `--head-file FILE`: the head a round ships, as its owner wrote it in FILE, must be the commit
//! the run is asked for; else nothing runs (time-saving precheck, 9ad07 12-17 (b): on 818's
//! `aib-knife run`, whose anchor check (ANCHOR-STOP) stays the only one). 12-17: a round started
//! on a0e5247014 while the head shipped was 12d0baf92a, and its receipt could not be used.
//!
//! Only says no: a head file that is not there, not read, too big or not in the form below is a
//! refusal, never a pass (9ad07 12-17: 「讀不到或格式不對要當不跑」).

use crate::runner::Source;
use std::path::Path;

/// The smallest commit prefix a head file may name.
pub const HEAD_PREFIX_MIN: usize = 10;
/// A head file is one line and a note or two; anything bigger is not one.
pub const HEAD_FILE_MAX: u64 = 4096;

/// `text` is a head file: its first line that is neither blank nor `#` holds the head (its first
/// word, hex, at least [`HEAD_PREFIX_MIN`] long). `Ok` when the full `commit` starts with it.
pub fn head_matches(text: &str, commit: &str) -> Result<(), String> {
    let head = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .and_then(|l| l.split_whitespace().next())
        .ok_or("the head file names no head")?;
    if head.len() < HEAD_PREFIX_MIN || !head.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "the head file's head {head:?} is not {HEAD_PREFIX_MIN}+ hex digits"
        ));
    }
    let c = commit.trim().to_ascii_lowercase();
    if c.len() < head.len() || !c.chars().all(|x| x.is_ascii_hexdigit()) {
        return Err(format!("commit {commit:?} is not a full hex commit"));
    }
    if !c.starts_with(&head.to_ascii_lowercase()) {
        return Err(format!(
            "the head shipped is {head}, the run asks for {commit}: nothing is run"
        ));
    }
    Ok(())
}

/// The whole check: `Ok(line)` to print, or `Err(why)` and nothing is run. The run must be
/// `--from-commit` (a worktree has no one commit to hold to the head), and the commit is the
/// full sha git resolves it to in `repo`.
pub fn check(repo: &Path, file: &Path, src: &Source) -> Result<String, String> {
    let Source::Commit(asked) = src else {
        return Err("--head-file needs --from-commit (a worktree is no one head)".into());
    };
    // a link is not followed: the head file is the file named, not where a link points (afb95 N1)
    let meta = std::fs::symlink_metadata(file)
        .map_err(|e| format!("the head file {} is not read: {e}", file.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("the head file {} is a link", file.display()));
    }
    if !meta.is_file() || meta.len() > HEAD_FILE_MAX {
        return Err(format!(
            "the head file {} is not a file of at most {HEAD_FILE_MAX} bytes",
            file.display()
        ));
    }
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("the head file {} is not read: {e}", file.display()))?;
    // a commit is never read as a flag (afb95 N2): refused here, and git is told options end
    if asked.is_empty() || asked.starts_with('-') {
        return Err(format!("commit {asked:?} is not a commit name"));
    }
    let full = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
        .arg(format!("{asked}^{{commit}}"))
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("commit {asked:?} is not a commit in {}", repo.display()))?;
    head_matches(&text, &full)?;
    Ok(format!("HEAD-OK {full} file={}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "12d0baf92a3fe90ff5121c900abe6f7c0ea3ec8e";

    #[test]
    fn the_head_file_must_name_the_commit_run() {
        assert!(head_matches("12d0baf92a\n", C).is_ok());
        assert!(head_matches(&format!("# r44 head\n\n{C}  integ/r44\n"), C).is_ok());
        assert!(
            head_matches("12D0BAF92A\n", C).is_ok(),
            "reason: case_refused"
        );
        let e = head_matches("a0e5247014\n", C).unwrap_err();
        assert!(e.contains("nothing is run"), "reason: other_head_run {e}");
        assert!(head_matches("", C).is_err(), "reason: empty_file_taken");
        assert!(head_matches("# only a comment\n", C).is_err());
        assert!(
            head_matches("12d0baf9\n", C).is_err(),
            "reason: short_prefix_taken"
        );
        assert!(head_matches("12d0baf92a\n", "12d0baf92a").is_ok());
        assert!(
            head_matches("12d0baf92a\n", "12d0").is_err(),
            "reason: short_commit_taken"
        );
        assert!(
            head_matches("12d0baf92azz\n", C).is_err(),
            "reason: not_hex_taken"
        );
    }

    #[test]
    fn a_head_file_not_read_or_a_worktree_run_is_refused() {
        let d = std::env::temp_dir().join(format!("aib-knife-head-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let gone = d.join("gone.txt");
        let src = Source::Commit(C.into());
        let e = check(&d, &gone, &src).unwrap_err();
        assert!(e.contains("not read"), "reason: missing_file_taken {e}");
        let big = d.join("big.txt");
        std::fs::write(&big, format!("{C}\n{}", "#".repeat(5000))).unwrap();
        let e = check(&d, &big, &src).unwrap_err();
        assert!(e.contains("at most"), "reason: big_file_taken {e}");
        let ok = d.join("head.txt");
        std::fs::write(&ok, format!("{C}\n")).unwrap();
        let e = check(&d, &ok, &Source::Worktree).unwrap_err();
        assert!(e.contains("--from-commit"), "reason: worktree_taken {e}");
        // not a git repo: the commit cannot be resolved, so it is a no
        let e = check(&d, &ok, &src).unwrap_err();
        assert!(e.contains("not a commit"), "reason: unresolved_taken {e}");
        let e = check(&d, &ok, &Source::Commit("--output=x".into())).unwrap_err();
        assert!(e.contains("not a commit name"), "reason: flag_taken {e}");
        #[cfg(unix)]
        {
            let link = d.join("link.txt");
            std::os::unix::fs::symlink(&ok, &link).unwrap();
            let e = check(&d, &link, &src).unwrap_err();
            assert!(e.contains("is a link"), "reason: link_followed {e}");
        }
        std::fs::remove_dir_all(&d).ok();
    }
}
