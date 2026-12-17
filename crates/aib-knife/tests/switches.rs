//! #31 (12-17): the run's own `AIB_KNIFE_*` switches never reach a knife's command. The real
//! `aib-knife run`, once with the switches on (a ledger, the tree cache, a run id, a switch no one
//! reads yet) and once with none: the knife's test goes red the moment it sees any `AIB_KNIFE_*`
//! name (or when git finds the root's repository from its temp folder, #24), so the script is
//! ALL-BIT both times, and the two verdicts are the same.

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::process::Command;

    /// Red when any AIB_KNIFE_* reaches it; else the plain test on a.txt.
    /// Also red when git, from the knife's temp folder, finds the root's own repository (#24:
    /// the root has a .git; GIT_CEILING_DIRECTORIES keeps it to the root itself).
    const TEST: &str = r#"sh -c 'if env | grep -q "^AIB_KNIFE_"; then echo "test t::a ... FAILED"; exit 1; fi; if git -C "$TMPDIR" rev-parse --git-dir >/dev/null 2>&1; then echo "test t::a ... FAILED"; exit 1; fi; grep -q ok a.txt && echo "test t::a ... ok" || { echo "test t::a ... FAILED"; exit 1; }'"#;

    fn run(root: &Path, sha: &str, on: Option<&Path>) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        c.current_dir(root)
            .args(["run", "--from-commit", sha, "k.sh"]);
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("AIB_KNIFE_") {
                c.env_remove(k);
            }
        }
        if let Some(ledger) = on {
            c.env("AIB_KNIFE_LEDGER_FILE", ledger)
                .env("AIB_KNIFE_TREE_CACHE", "off")
                .env("AIB_KNIFE_FAIL_FIRST", "on")
                .env("AIB_KNIFE_RUN_ID", "switches-test")
                .env("AIB_KNIFE_NOT_READ_BY_ANYONE_YET", "1");
        }
        let o = c.output().expect("aib-knife");
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), out)
    }

    fn verdict(out: &str) -> String {
        out.lines()
            .find(|l| l.starts_with("FILE k.sh "))
            .unwrap_or_else(|| panic!("no FILE line in:\n{out}"))
            .to_owned()
    }

    #[test]
    fn a_knifes_command_never_sees_the_runs_own_switches_on_or_off() {
        let t = tempfile::tempdir().expect("tempdir");
        let state = tempfile::tempdir().expect("state");
        std::fs::write(t.path().join("a.txt"), "ok\n").expect("a.txt");
        std::fs::write(
            t.path().join("k.sh"),
            format!("python3 -I scripts/knife.py a.txt 'ok' 'no' --expect-fail t::a -- {TEST}\n"),
        )
        .expect("k.sh");
        let git = |args: &[&str]| {
            let o = Command::new("git")
                .current_dir(t.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .expect("git");
            assert!(o.status.success(), "git {args:?}: {o:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "a.txt", "k.sh"]);
        git(&["commit", "-q", "-m", "one"]);
        let sha = git(&["rev-parse", "HEAD"]);
        let (rc_on, out_on) = run(t.path(), &sha, Some(&state.path().join("ledger.jsonl")));
        let (rc_off, out_off) = run(t.path(), &sha, None);
        assert_eq!(rc_on, 0, "reason: switches_on_seen\n{out_on}");
        assert_eq!(rc_off, 0, "reason: switches_off_red\n{out_off}");
        assert!(
            verdict(&out_on).contains(" verdict=ALL-BIT "),
            "reason: on_verdict\n{out_on}"
        );
        assert_eq!(verdict(&out_on), verdict(&out_off), "reason: on_off_differ");
    }
}
