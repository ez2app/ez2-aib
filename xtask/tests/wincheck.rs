//! `scripts/dev/wincheck.sh` (Andy 12-22: Python that AIB 2.0 needs is rewritten in Rust; was in
//! `tests/test_aib_prepr.py`): Windows clippy on another system never says more than it looked at.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const WINDOWS: &str = "x86_64-pc-windows-msvc";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn tool(dir: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let at = dir.join(name);
    std::fs::write(&at, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Exit, what it said, and what it said as an error; with these tools before the system's own.
fn check(repo: &Path, tools: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let o = Command::new("/bin/sh")
        .arg(repo.join("scripts/dev/wincheck.sh"))
        .args(args)
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (o.status.code(), text(o.stdout), text(o.stderr))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut c = Command::new("git");
    c.arg("-C").arg(dir);
    c.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let o = c.args(args).output().unwrap();
    assert!(o.status.success(), "{args:?}");
    String::from_utf8(o.stdout).unwrap().trim().to_owned()
}

#[test]
fn without_the_target_it_is_not_checked_and_never_green() {
    let dir = tempfile::tempdir().unwrap();
    let t = dir.path();
    tool(t, "cargo", "exit 0");
    tool(t, "rustup", "echo aarch64-apple-darwin");
    let (rc, out, err) = check(root(), t, &[]);
    assert_eq!(rc, Some(2), "{out}{err}");
    assert!(err.contains("沒驗") && err.contains(&format!("rustup target add {WINDOWS}")));
    assert!(!out.contains('綠') && !err.contains('綠'), "{out}{err}");
    // the target is there and clippy is red
    tool(t, "rustup", &format!("echo {WINDOWS}"));
    tool(t, "cargo", "exit 101");
    let (rc, out, err) = check(root(), t, &[]);
    assert_eq!(rc, Some(1), "{out}{err}");
    assert!(!out.contains('綠') && !err.contains('綠'), "{out}{err}");
}

/// A change to shared code alone (no "windows" in its name) is checked (a9136 #547).
#[test]
fn a_change_is_skipped_only_outside_what_aibd_builds() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, tools): (PathBuf, PathBuf) = (dir.path().join("repo"), dir.path().join("bin"));
    for n in ["wincheck.sh", "fakecc-msvc.sh"] {
        let to = repo.join("scripts/dev").join(n);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root().join("scripts/dev").join(n), to).unwrap();
    }
    tool(&tools, "cargo", "echo CARGO-RAN; exit 0");
    tool(&tools, "rustup", &format!("echo {WINDOWS}"));
    let main = repo.join("crates/aibd/src/main.rs");
    std::fs::create_dir_all(main.parent().unwrap()).unwrap();
    std::fs::write(&main, "fn main() {}\n").unwrap();
    std::fs::write(repo.join("a.md"), "a\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let base = git(&repo, &["rev-parse", "HEAD"]);
    let asked = ["--changed", &base];

    std::fs::write(repo.join("a.md"), "b\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "a document only"]);
    let (rc, out, err) = check(&repo, &tools, &asked);
    assert_eq!(rc, Some(0), "{out}{err}");
    assert!(out.contains("skip") && !out.contains("CARGO-RAN"), "{out}");

    std::fs::write(&main, "fn main() { let _ = 1; }\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "shared code"]);
    let (rc, out, err) = check(&repo, &tools, &asked);
    assert_eq!(rc, Some(0), "{out}{err}");
    assert!(!out.contains("skip") && out.contains("CARGO-RAN"), "{out}");
    assert!(out.contains("Windows clippy(fakecc)綠"), "{out}");

    let (rc, out, err) = check(&repo, &tools, &["--changed", "no-such-ref"]);
    assert_eq!(rc, Some(2), "{out}{err}");
    assert!(err.contains("沒驗"), "{err}");
}
