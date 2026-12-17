//! `--head-file` (9ad07 12-17 (b)): the real `aib-knife`, on a repo made here, refuses with
//! HEAD-STOP (exit 4) before anything runs when the head shipped is another commit, or the head
//! file is not there or not in form; and says HEAD-OK with the full sha when it is the commit.

use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .expect("git");
    assert!(o.status.success(), "git {args:?}: {o:?}");
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

fn knife(root: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_aib-knife"))
        .current_dir(root)
        .args(args)
        .env("AIB_KNIFE_TREE_CACHE", "off")
        .output()
        .expect("aib-knife");
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code().unwrap_or(-1), out)
}

#[test]
fn a_run_on_a_head_not_shipped_or_without_a_good_head_file_runs_nothing() {
    let t = tempfile::tempdir().expect("tempdir");
    let r = t.path();
    std::fs::write(r.join("a.txt"), "ok\n").expect("a.txt");
    std::fs::write(
        r.join("k.sh"),
        "python3 -I scripts/knife.py a.txt 'ok' 'no' --expect-fail t::a -- false\n",
    )
    .expect("k.sh");
    git(r, &["init", "-q"]);
    git(r, &["add", "a.txt", "k.sh"]);
    git(r, &["commit", "-q", "-m", "one"]);
    let one = git(r, &["rev-parse", "HEAD"]);
    std::fs::write(r.join("a.txt"), "ok\nok2\n").expect("a.txt 2");
    git(r, &["commit", "-q", "-am", "two"]);
    let two = git(r, &["rev-parse", "HEAD"]);

    let state = tempfile::tempdir().expect("state");
    let hf = state.path().join("HEAD.txt");
    let hfs = hf.to_string_lossy().into_owned();
    let pre = |commit: &str| {
        knife(
            r,
            &[
                "run",
                "--precheck-only",
                "--head-file",
                &hfs,
                "--from-commit",
                commit,
                "k.sh",
            ],
        )
    };

    // the head shipped is `two`: asking for `one` is refused before any script is read
    std::fs::write(&hf, format!("{two}\n")).expect("hf");
    let (rc, out) = pre(&one);
    assert_eq!(rc, 4, "reason: other_head_rc\n{out}");
    assert!(out.contains("HEAD-STOP "), "reason: other_head_line\n{out}");
    assert!(
        !out.contains("FILE k.sh"),
        "reason: other_head_read_scripts\n{out}"
    );

    // the same commit, asked by its short form: HEAD-OK with the full sha, then the precheck
    let (rc, out) = pre(&two[..12]);
    assert_ne!(rc, 4, "reason: right_head_refused\n{out}");
    assert!(
        out.contains(&format!("HEAD-OK {two} ")),
        "reason: right_head_line\n{out}"
    );
    assert!(!out.contains("HEAD-STOP"), "reason: right_head_stop\n{out}");

    // a head file not there, empty or not hex is a no, never a pass
    for (what, body) in [
        ("empty", Some("")),
        ("not_hex", Some("main\n")),
        ("gone", None),
    ] {
        match body {
            Some(b) => std::fs::write(&hf, b).expect("hf"),
            None => std::fs::remove_file(&hf).expect("rm hf"),
        }
        let (rc, out) = pre(&two);
        assert_eq!(rc, 4, "reason: {what}_rc\n{out}");
        assert!(out.contains("HEAD-STOP "), "reason: {what}_line\n{out}");
    }

    // the one-script form holds to it too
    std::fs::write(&hf, format!("{two}\n")).expect("hf");
    let (rc, out) = knife(r, &["--head-file", &hfs, "--from-commit", &one, "k.sh"]);
    assert_eq!(rc, 4, "reason: one_script_rc\n{out}");
    assert!(out.contains("HEAD-STOP "), "reason: one_script_line\n{out}");
}
