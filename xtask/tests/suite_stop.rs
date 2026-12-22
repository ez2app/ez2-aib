//! `suite-run` asked to stop half way: the real `aib-xtask` is started on a small workspace, a test of it
//! is running, the stop is sent. cargo and that test are gone, and nothing is settled. Unix only: on
//! Windows the program that lists the other programs cannot be stood in for.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[allow(clippy::disallowed_methods)] // a test's own short wait
fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn git(root: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false", "-c", "init.defaultBranch=m"])
        .args(args)
        .output()
        .expect("git");
    assert!(o.status.success(), "git {args:?}");
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[test]
fn a_stop_ends_the_cargo_it_started_and_settles_nothing() {
    let d = tempfile::tempdir().expect("tempdir");
    let root = d.path().join("ws");
    let beat = d.path().join("beat");
    std::fs::create_dir_all(root.join("src")).expect("dirs");
    let beats = format!(
        "#[test] fn beats() {{ use std::io::Write; for _ in 0..900 {{ \
         std::fs::OpenOptions::new().create(true).append(true).open({beat:?}).unwrap().write_all(b\"x\").unwrap(); \
         std::thread::sleep(std::time::Duration::from_millis(100)); }} }}\n"
    );
    for (name, text) in [
        (".gitignore", "/target\n"),
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n",
        ),
        (
            "Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", beats.as_str()),
    ] {
        std::fs::write(root.join(name), text).expect("write");
    }
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "x"]);
    let commit = git(&root, &["rev-parse", "HEAD"]);
    // a `ps` that names nobody: the cargo of another seat is not what this is about
    let bin = d.path().join("bin");
    std::fs::create_dir(&bin).expect("bin");
    std::fs::write(bin.join("ps"), "#!/bin/sh\nexit 0\n").expect("ps");
    std::fs::set_permissions(bin.join("ps"), std::fs::Permissions::from_mode(0o755)).expect("ps");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths([bin].into_iter().chain(std::env::split_paths(&path)));
    let out = d.path().join("out");
    let said = std::fs::File::create(d.path().join("said")).expect("said");
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-xtask"))
        .args(["suite-run", "--early", "--commit", &commit])
        .arg("--root")
        .arg(&root)
        .arg("--out")
        .arg(&out)
        .env("PATH", path.expect("PATH"))
        .env("AIB_HOST_LEASE_FILE", d.path().join("no-lease.json"))
        .env_remove("CARGO_TARGET_DIR")
        .stdin(Stdio::null())
        .stdout(said)
        .spawn()
        .expect("aib-xtask");
    let text = || std::fs::read_to_string(d.path().join("said")).unwrap_or_default();
    let end = Instant::now() + Duration::from_secs(80);
    while !beat.exists() {
        let gone = c.try_wait().expect("wait");
        assert!(
            gone.is_none() && Instant::now() < end,
            "never began: {}",
            text()
        );
        nap(50);
    }
    let sent = Command::new("kill")
        .args(["-TERM", &c.id().to_string()])
        .status();
    assert!(sent.expect("kill").success(), "not_sent");
    let code = c.wait().expect("wait").code();
    let size = || std::fs::metadata(&beat).map_or(0, |m| m.len());
    let was = size();
    nap(1500);
    assert_eq!(size(), was, "its test runs on");
    assert_eq!(code, Some(1), "exit: {}", text());
    assert!(text().contains("NOT-EVIDENCE asked to stop"), "{}", text());
    assert!(!out.join("SUITE.json").exists(), "settled");
}
