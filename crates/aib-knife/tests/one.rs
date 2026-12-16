//! PV22 甲段 A1 (12-17): `aib-knife one` runs one knife alone and says which of Andy's four kinds
//! its red is. The real binary on a tree of plain files and `sh` tests: a knife that bites every
//! time, one that never bites (kind 2), one whose anchor is gone (kind 3), one whose test is red
//! with no knife in, before (kind 1) or only after the knife runs (kind 1), one that bites only
//! some times (kind 4), and a name that is not there.

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::process::Command;

    const PASS: &str = r#"echo "test t::a ... ok""#;
    const FAIL: &str = r#"{ echo "test t::a ... FAILED"; exit 1; }"#;

    fn one(root: &Path, script: &str, want: &str) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        c.current_dir(root)
            .args(["one", "--from-worktree", "--times", "3", script, want]);
        for k in [
            "AIB_KNIFE_TREE_CACHE",
            "AIB_KNIFE_LEDGER_FILE",
            "AIB_KNIFE_PROGRESS_FILE",
            "AIB_KNIFE_RUN_ID",
            "AIB_KNIFE_SHARD_TOTAL",
        ] {
            c.env_remove(k);
        }
        let o = c.output().expect("aib-knife");
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), out)
    }

    fn knife_line(old: &str, body: &str) -> String {
        format!(
            "python3 -I scripts/knife.py a.txt '{old}' 'no' --expect-fail t::a -- sh -c '{body}'\n"
        )
    }

    fn one_line(out: &str) -> &str {
        out.lines()
            .find(|l| l.starts_with("ONE "))
            .unwrap_or_else(|| panic!("no ONE line in:\n{out}"))
    }

    #[test]
    fn one_knife_alone_is_put_in_its_kind() {
        let t = tempfile::tempdir().expect("tempdir");
        let counters = tempfile::tempdir().expect("counters");
        let r = t.path();
        std::fs::write(r.join("a.txt"), "ok\n").expect("a.txt");
        let bites = format!("grep -q ok a.txt && {PASS} || {FAIL}");
        let scripts = [
            ("bites.sh", knife_line("ok", &bites)),
            ("never.sh", knife_line("ok", PASS)),
            ("moved.sh", knife_line("zzz", &bites)),
            ("red.sh", knife_line("ok", FAIL)),
        ];
        for (name, text) in &scripts {
            std::fs::write(r.join(name), text).expect("script");
        }
        // bites only on odd runs: n counts every run of the command (the baselines too)
        let c4 = counters.path().join("flaky");
        std::fs::write(&c4, "0\n").expect("counter");
        let flaky = format!(
            "n=$(( $(cat {c}) + 1 )); echo $n > {c}; grep -q ok a.txt && {PASS} || {{ [ $((n % 2)) = 1 ] && {PASS} || {FAIL}; }}",
            c = c4.display()
        );
        std::fs::write(r.join("flaky.sh"), knife_line("ok", &flaky)).expect("flaky.sh");
        // green before, bites three times, then red with no knife in (the 5th run)
        let c5 = counters.path().join("late");
        std::fs::write(&c5, "0\n").expect("counter");
        let late = format!(
            "n=$(( $(cat {c}) + 1 )); echo $n > {c}; [ $n -ge 5 ] && {FAIL}; grep -q ok a.txt && {PASS} || {FAIL}",
            c = c5.display()
        );
        std::fs::write(r.join("late.sh"), knife_line("ok", &late)).expect("late.sh");

        let (rc, out) = one(r, "bites.sh", "L1");
        assert_eq!(rc, 0, "bites_rc\n{out}");
        let l = one_line(&out);
        assert!(
            l.contains(" class=BITES-ALWAYS kind=- bit=3 ") && l.ends_with(" reused=0"),
            "bites {l}"
        );
        assert!(out.contains("BASELINE-AFTER Green"), "bites_after\n{out}");

        let (rc, out) = one(r, "never.sh", "k001@L1");
        assert_eq!(rc, 1, "never_rc\n{out}");
        assert!(
            one_line(&out).contains(" class=SURVIVES-ALWAYS kind=2 bit=0 survived=3 "),
            "never\n{out}"
        );
        assert!(out.contains("\nNEXT "), "never_next\n{out}");

        let (rc, out) = one(r, "moved.sh", "1");
        assert_eq!(rc, 1, "moved_rc\n{out}");
        assert!(
            one_line(&out).contains(" class=STALE-CHECK kind=3 bit=0 survived=0 "),
            "moved\n{out}"
        );
        assert!(out.contains("found 0 times"), "moved_why\n{out}");

        let (rc, out) = one(r, "red.sh", "L1");
        assert_eq!(rc, 1, "red_rc\n{out}");
        assert!(
            one_line(&out).contains(" class=BASELINE-RED kind=1 bit=0 survived=0 "),
            "red\n{out}"
        );

        let (rc, out) = one(r, "flaky.sh", "L1");
        assert_eq!(rc, 1, "flaky_rc\n{out}");
        let l = one_line(&out);
        assert!(l.contains(" class=FLAKY kind=4 "), "flaky {l}\n{out}");
        assert!(
            l.contains(" bit=") && !l.contains(" bit=0 ") && !l.contains(" bit=3 "),
            "flaky_mixed {l}"
        );

        let (rc, out) = one(r, "late.sh", "L1");
        assert_eq!(rc, 1, "late_rc\n{out}");
        assert!(
            one_line(&out).contains(" class=BASELINE-RED kind=1 bit=3 "),
            "late\n{out}"
        );
        assert!(out.contains("BASELINE-AFTER Red"), "late_after\n{out}");

        let (rc, out) = one(r, "bites.sh", "L9");
        assert_eq!(rc, 2, "missing_rc\n{out}");
        assert!(out.contains("no knife"), "missing\n{out}");
    }
}
