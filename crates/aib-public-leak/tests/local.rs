// SPDX-License-Identifier: Apache-2.0
//! Local mode (建議表 #12) on throwaway repositories: the private denylist file is required and
//! read strictly, pre-push input is checked commit by commit for every ref, a PR text draft is
//! checked, and no output ever carries a denylist word. Only made-up words.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const WORD: &str = "examplehost";
const CODE: &str = "zq01";
const Z: &str = "0000000000000000000000000000000000000000";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(o.status.success(), "git {args:?}");
    String::from_utf8(o.stdout)
        .expect("utf8")
        .trim()
        .to_string()
}

fn tmp(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let d = std::env::temp_dir().join(format!(
        "aib-public-leak-local-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).expect("mkdir");
    d
}

/// A repository whose `main` is also `origin/main` (as after a fetch), plus a denylist file.
fn repo(name: &str) -> (PathBuf, PathBuf) {
    let d = tmp(name);
    git(&d, &["init", "-q", "-b", "main"]);
    std::fs::write(d.join("keep.txt"), "kept\n").expect("write");
    git(&d, &["add", "keep.txt"]);
    git(&d, &["commit", "-q", "-m", "base"]);
    git(&d, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    // a named remote, as a pre-push hook gets it in `$1` (never fetched from: nothing there)
    git(
        &d,
        &["remote", "add", "origin", "https://example.invalid/r.git"],
    );
    let deny = d.join(".deny");
    std::fs::write(&deny, format!("# private\n{WORD}\nword:{CODE}\n")).expect("write");
    (d, deny)
}

fn commit(d: &Path, file: &str, body: &str, msg: &str) -> String {
    std::fs::write(d.join(file), body).expect("write");
    git(d, &["add", file]);
    git(d, &["commit", "-q", "-m", msg]);
    git(d, &["rev-parse", "HEAD"])
}

fn run(d: &Path, deny: &Path, args: &[&str], stdin: &str) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-public-leak"));
    c.arg("--repo")
        .arg(d)
        .arg("--local-sources")
        .arg("--denylist-file")
        .arg(deny)
        .arg("--hosts-json")
        .arg(d.join("no-hosts.json"))
        .args(args)
        // the hook passes the remote it pushes to (`$1`); these tests push to origin
        .args(
            if args.contains(&"--pre-push") && !args.contains(&"--remote") {
                &["--remote", "origin"][..]
            } else {
                &[][..]
            },
        )
        .env_remove("AIB_PUBLIC_DENYLIST")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut ch = c.spawn().expect("runs");
    use std::io::Write;
    ch.stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("write stdin");
    ch.wait_with_output().expect("waits")
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn assert_no_leak(out: &str) {
    let low = out.to_lowercase();
    assert!(
        !low.contains(WORD) && !low.contains(CODE),
        "word printed: {out}"
    );
}

fn push_line(local: &str, remote: &str) -> String {
    format!("refs/heads/x {local} refs/heads/x {remote}\n")
}

#[test]
fn a_new_branch_is_checked_commit_by_commit_even_if_the_word_is_removed_again() {
    let (d, deny) = repo("addremove");
    git(&d, &["switch", "-q", "-c", "x"]);
    commit(&d, "a.txt", "on ExampleHost now\n", "add");
    let head = commit(&d, "a.txt", "clean now\n", "remove again");
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, Z));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("denylist entry #1"), "{out}");
    assert!(out.contains("2 commit(s) one by one"), "{out}");
    assert_no_leak(&out);
}

#[test]
fn only_the_commit_message_is_enough_to_stop_a_push() {
    let (d, deny) = repo("msg");
    let base = git(&d, &["rev-parse", "HEAD"]);
    let head = commit(
        &d,
        "b.txt",
        "fine\n",
        &format!("moved to {}", CODE.to_uppercase()),
    );
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, &base));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("message line 1: denylist entry #2"), "{out}");
    assert_no_leak(&out);
}

#[test]
fn every_ref_is_checked_not_only_head() {
    let (d, deny) = repo("multiref");
    let base = git(&d, &["rev-parse", "HEAD"]);
    let clean = commit(&d, "c.txt", "fine\n", "clean");
    git(&d, &["switch", "-q", "-c", "other", &base]);
    let dirty = commit(&d, "d.txt", &format!("到{CODE}機\n"), "other");
    git(&d, &["switch", "-q", "main"]);
    let input = format!("{}{}", push_line(&clean, &base), push_line(&dirty, Z));
    let o = run(&d, &deny, &["--pre-push"], &input);
    let out = text(&o);
    assert_eq!(
        o.status.code(),
        Some(1),
        "a short code next to Chinese still hits: {out}"
    );
    assert!(out.contains(&dirty[..12]), "{out}");
    assert_no_leak(&out);
}

/// A pushed branch, then main moves on with a word in a line and in a message (already public:
/// it is on origin/main), then main is merged into the branch. Returns (repo, denylist, the
/// branch head the remote has, the merge commit or the branch left mid-merge).
fn merged_main(name: &str, commit_merge: bool) -> (PathBuf, PathBuf, String) {
    let (d, deny) = repo(name);
    git(&d, &["switch", "-q", "-c", "x"]);
    let pushed = commit(&d, "x.txt", "branch work\n", "branch work");
    git(&d, &["update-ref", "refs/remotes/origin/x", &pushed]);
    git(&d, &["switch", "-q", "main"]);
    commit(
        &d,
        "m.txt",
        &format!("main says {WORD}\n"),
        &format!("main on {}", CODE.to_uppercase()),
    );
    git(&d, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&d, &["switch", "-q", "x"]);
    let mut m = vec!["merge", "-q", "--no-ff", "-m", "merge main"];
    if !commit_merge {
        m.push("--no-commit");
    }
    m.push("origin/main");
    git(&d, &m);
    (d, deny, pushed)
}

/// 7b81e (review of 86ea06b9 M1 + M2): merging main into a pushed branch and pushing again
/// must not be stopped by main's own words; the old `<remote>..<local>` range and the merge's
/// diff against its first parent both brought them in (a real push like this, #666, would
/// have been stopped by 4 messages and 5 lines from main while CI found nothing).
#[test]
fn pushing_a_branch_again_after_merging_main_checks_only_its_own_lines() {
    let (d, deny, pushed) = merged_main("mergemain", true);
    let head = git(&d, &["rev-parse", "HEAD"]);
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, &pushed));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(
        out.contains("1 commit(s) one by one"),
        "only the merge: {out}"
    );
    assert!(out.contains("0 finding(s)"), "{out}");
    // the same merge on a branch pushed for the first time
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, Z));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

/// …but a word written by hand while merging is this push's own and is stopped.
#[test]
fn a_word_written_by_hand_in_a_merge_is_still_stopped() {
    let (d, deny, pushed) = merged_main("mergehand", false);
    std::fs::write(d.join("x.txt"), format!("branch work\nfixed on {CODE}\n")).expect("write");
    git(&d, &["add", "x.txt"]);
    git(&d, &["commit", "-q", "-m", "merge main"]);
    let head = git(&d, &["rev-parse", "HEAD"]);
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, &pushed));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("x.txt") || out.contains("file 1"), "{out}");
    assert!(out.contains("denylist entry #2"), "{out}");
    assert!(
        out.contains("1 finding(s)"),
        "only the hand-written line: {out}"
    );
    assert_no_leak(&out);
}

/// 043dd (review of 173f0651 M1): only the refs of the remote pushed to count as public. A
/// commit under another refs/remotes/<name>/ (a seat's bundle fetched by hand, never on
/// origin) is checked when a branch on it goes to origin.
#[test]
fn a_commit_only_under_another_remote_is_still_checked() {
    let (d, deny) = repo("otherremote");
    git(&d, &["switch", "-q", "-c", "x"]);
    let theirs = commit(&d, "b.txt", &format!("on {WORD}\n"), "from a bundle");
    git(&d, &["update-ref", "refs/remotes/b2240e/x", &theirs]);
    let head = commit(&d, "c.txt", "mine\n", "mine");
    let o = run(&d, &deny, &["--pre-push"], &push_line(&head, Z));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("2 commit(s) one by one"), "{out}");
    assert!(out.contains(&theirs[..12]), "{out}");
    assert_no_leak(&out);
}

/// A push to a URL names no remote: a new branch has nothing to stand on (refused, rc 2,
/// instead of reading all history); an update leaves out only what that ref already has.
#[test]
fn a_push_to_a_url_takes_no_remote_refs_as_public() {
    let (d, deny) = repo("url");
    let base = git(&d, &["rev-parse", "HEAD"]);
    let head = commit(&d, "d.txt", "fine\n", "fine");
    let url = ["--pre-push", "--remote", "https://example.invalid/r.git"];
    let o = run(&d, &deny, &url, &push_line(&head, Z));
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("push to a named remote"), "{}", text(&o));
    let o = run(&d, &deny, &url, &push_line(&head, &base));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("1 commit(s) one by one"), "{out}");
}

/// The way aibd's push asks (crates/aibd/src/repo_push.rs, the_scan_is_asked_the_way_it_answers):
/// a URL, the remote's main as what the branch had before, and `--full-read`, so attributes in
/// the repository itself cannot turn a file into "Binary files differ".
#[test]
fn a_push_to_a_url_is_read_from_the_remotes_main() {
    let (d, deny) = repo("urlmain");
    let main = git(&d, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(d.join(".git/info")).expect("mkdir");
    std::fs::write(d.join(".git/info/attributes"), "* -diff\n").expect("write");
    git(&d, &["switch", "-q", "-c", "x"]);
    let clean = commit(&d, "c.txt", "fine too\n", "fine too");
    let ask = [
        "--pre-push",
        "--full-read",
        "--remote",
        "git@example.invalid:own/r.git",
    ];
    // a clean branch goes: the scan answers the very words aibd sends, never "not checked"
    let o = run(&d, &deny, &ask, &push_line(&clean, &main));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "reason: clean_branch_held {out}");
    assert!(out.contains("1 commit(s) one by one"), "{out}");
    commit(&d, "a.txt", "on ExampleHost now\n", "add");
    let head = commit(&d, "b.txt", "fine\n", "fine");
    let o = run(&d, &deny, &ask, &push_line(&head, &main));
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "reason: word_not_seen {out}");
    assert!(out.contains("3 commit(s) one by one"), "{out}");
}

#[test]
fn a_short_code_inside_a_longer_word_and_deletions_pass() {
    let (d, deny) = repo("boundary");
    let base = git(&d, &["rev-parse", "HEAD"]);
    let head = commit(&d, "e.txt", &format!("s{CODE}x and {CODE}0\n"), "fine");
    let input = format!(
        "{}(delete) {Z} refs/heads/gone {base}\n",
        push_line(&head, &base)
    );
    let o = run(&d, &deny, &["--pre-push"], &input);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

#[test]
fn a_pr_text_draft_is_checked() {
    let (d, deny) = repo("text");
    let f = d.join("pr.md");
    std::fs::write(&f, "title\n\nruns on EXAMPLEHOST\n").expect("write");
    let o = run(&d, &deny, &["--text-file", f.to_str().expect("path")], "");
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("text file line 3"), "{out}");
    assert_no_leak(&out);
    std::fs::write(&f, "title\n\nall clean\n").expect("write");
    let o = run(&d, &deny, &["--text-file", f.to_str().expect("path")], "");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

#[test]
fn a_missing_empty_or_unknown_denylist_is_exit_3() {
    let (d, _) = repo("deny");
    let f = d.join("pr.md");
    std::fs::write(&f, "clean\n").expect("write");
    let fa = f.to_str().expect("path");
    let missing = d.join("absent");
    let o = run(&d, &missing, &["--text-file", fa], "");
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    for body in [
        "# only a comment\n\n",
        "ok\nre:secret.*name\n",
        "word:a-b\n",
    ] {
        let p = d.join(".deny2");
        std::fs::write(&p, body).expect("write");
        let o = run(&d, &p, &["--text-file", fa], "");
        let out = text(&o);
        assert_eq!(o.status.code(), Some(3), "{body:?}: {out}");
        assert!(!out.contains("secret") && !out.contains("a-b"), "{out}");
    }
}

#[test]
fn hosts_json_names_are_added_and_a_bad_file_is_exit_3() {
    let (d, deny) = repo("hosts");
    let h = d.join("hosts.json");
    std::fs::write(
        &h,
        r#"{"servers":[{"name":"boxnine","ssh":"root@boxnine"}]}"#,
    )
    .expect("write");
    let f = d.join("pr.md");
    std::fs::write(&f, "ran on BoxNine\n").expect("write");
    let args = |hj: &Path| -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-public-leak"));
        c.args(["--local-sources", "--text-file"])
            .arg(&f)
            .arg("--denylist-file")
            .arg(&deny)
            .arg("--hosts-json")
            .arg(hj)
            .env_remove("AIB_PUBLIC_DENYLIST");
        c.output().expect("runs")
    };
    let o = args(&h);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(!out.to_lowercase().contains("boxnine"), "{out}");
    std::fs::write(&h, "[]").expect("write");
    assert_eq!(args(&h).status.code(), Some(3));
}

#[test]
fn local_options_need_local_sources_and_one_mode() {
    let bin = env!("CARGO_BIN_EXE_aib-public-leak");
    for args in [
        vec!["--pre-push"],
        vec!["--local-sources"],
        vec!["--local-sources", "--pre-push", "--base", "main"],
        vec!["--local-sources", "--base", "main", "--remote", "origin"],
    ] {
        let o = Command::new(bin).args(&args).output().expect("runs");
        assert_eq!(o.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn install_hook_writes_a_shim_once_per_clone_and_leaves_a_foreign_hook_alone() {
    let (d, _) = repo("hook");
    let bin = env!("CARGO_BIN_EXE_aib-public-leak");
    let install = || {
        Command::new(bin)
            .args(["--install-hook", "--repo"])
            .arg(&d)
            .output()
            .expect("runs")
    };
    let o = install();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let hook = d.join(".git/hooks/pre-push");
    let body = std::fs::read_to_string(&hook).expect("hook written");
    assert!(body.contains(bin) && body.contains("--pre-push"), "{body}");
    assert!(
        body.contains("--remote \"$1\""),
        "the hook passes the remote: {body}"
    );
    assert_eq!(install().status.code(), Some(0), "ours is replaced");
    // a worktree of the clone uses the same hook
    let wt = d.with_extension("wt");
    git(
        &d,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "w",
            wt.to_str().expect("path"),
        ],
    );
    let p = git(
        &wt,
        &["rev-parse", "--path-format=absolute", "--git-path", "hooks"],
    );
    // macOS temp dirs sit behind /var -> /private/var: compare real paths
    assert_eq!(
        PathBuf::from(p)
            .join("pre-push")
            .canonicalize()
            .expect("real"),
        hook.canonicalize().expect("real")
    );
    std::fs::write(&hook, "#!/bin/sh\nexit 0\n").expect("write");
    let o = install();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert_eq!(
        std::fs::read_to_string(&hook).expect("read"),
        "#!/bin/sh\nexit 0\n"
    );
}

/// S23 (Andy 11-12 23:0x): every test Mac has a new git, so the old-git path (no
/// `--attr-source`, Apple Git 2.39 on macOS 15) is checked with a stand-in `git` that reports
/// 2.39.5 and passes every other call to the real one. A file the base's attributes call binary
/// must then be read as text and still stop the push.
#[cfg(unix)]
#[test]
fn an_old_git_reads_every_file_as_text_and_still_stops_the_push() {
    use std::os::unix::fs::PermissionsExt;
    let (d, deny) = repo("oldgit");
    std::fs::write(d.join(".gitattributes"), "*.dat binary\n").expect("write");
    git(&d, &["add", ".gitattributes"]);
    git(&d, &["commit", "-q", "-m", "attrs"]);
    git(&d, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let base = git(&d, &["rev-parse", "HEAD"]);
    let head = commit(&d, "x.dat", "moved to ExampleHost\n", "data");
    let real = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .expect("sh")
            .stdout,
    )
    .expect("utf8");
    let bin = tmp("fakegit");
    let fake = bin.join("git");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n# the binary calls `git -C DIR -c ... version`: look at every argument\nfor a in \"$@\"; do [ \"$a\" = version ] && {{ echo 'git version 2.39.5 (Apple Git-154)'; exit 0; }}; done\nexec '{}' \"$@\"\n",
            real.trim()
        ),
    )
    .expect("write");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let go = |p: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-public-leak"));
        c.arg("--repo")
            .arg(&d)
            .args(["--local-sources", "--pre-push", "--denylist-file"])
            .arg(&deny)
            .arg("--hosts-json")
            .arg(d.join("no-hosts.json"))
            .env("PATH", p)
            .env_remove("AIB_PUBLIC_DENYLIST")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut ch = c.spawn().expect("runs");
        use std::io::Write;
        ch.stdin
            .take()
            .expect("stdin")
            .write_all(push_line(&head, &base).as_bytes())
            .expect("stdin");
        ch.wait_with_output().expect("waits")
    };
    let o = go(&path);
    let out = text(&o);
    assert_eq!(
        o.status.code(),
        Some(1),
        "old git: read as text, so it hits: {out}"
    );
    assert!(out.contains("full_read"), "{out}");
    assert_no_leak(&out);
    // the real (new) git keeps the base's attribute: the file is binary and not read
    let o = go(&std::env::var("PATH").unwrap_or_default());
    let out = text(&o);
    if !out.contains("full_read") {
        assert_eq!(o.status.code(), Some(0), "{out}");
        assert!(out.contains("1 binary file(s) not read"), "{out}");
    }
}
