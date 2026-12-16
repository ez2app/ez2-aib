//! PV22 甲段 A8 (12-17): `aib-knife run --secs-tsv` writes the seconds of each script that ran
//! green this time into the table, and nothing else: a script that is red keeps its number, a
//! run whose bites came from the resume ledger says nothing, the other lines stay as they were.

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::process::Command;

    const BITES: &str = r#"sh -c 'grep -q ok a.txt && echo "test t::a ... ok" || { echo "test t::a ... FAILED"; exit 1; }'"#;
    const NEVER: &str = r#"sh -c 'echo "test t::a ... ok"'"#;

    fn run(root: &Path, table: &Path, ledger: &Path, cache: &str, files: &[&str]) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        c.current_dir(root)
            .args(["run", "--from-worktree", "--secs-tsv"])
            .arg(table)
            .args(files)
            .env("AIB_KNIFE_TREE_CACHE", cache)
            .env("AIB_KNIFE_LEDGER_FILE", ledger)
            .env("AIB_KNIFE_BASELINE_ONCE", "off")
            .env("AIB_KNIFE_FAIL_FIRST", "off");
        for k in [
            "AIB_KNIFE_PROGRESS_FILE",
            "AIB_KNIFE_RUN_ID",
            "AIB_KNIFE_SHARD_TOTAL",
            "AIB_KNIFE_TTL_DAYS",
        ] {
            c.env_remove(k);
        }
        let o = c.output().expect("aib-knife");
        let out = format!(
            "{}{}",
            // stderr first, so the last lines are stdout's own last lines
            String::from_utf8_lossy(&o.stderr),
            String::from_utf8_lossy(&o.stdout)
        );
        (o.status.code().unwrap_or(-1), out)
    }

    #[test]
    fn only_a_green_run_of_its_own_writes_its_seconds() {
        let t = tempfile::tempdir().expect("tempdir");
        let state = tempfile::tempdir().expect("state");
        let ledger = state.path().join("ledger.jsonl");
        // the table is outside the tree: a table in it would make each run another tree
        let tsv = state.path().join("table.tsv");
        let r = t.path();
        std::fs::write(r.join("a.txt"), "ok\n").expect("a.txt");
        let line = |cmd: &str| {
            format!("python3 -I scripts/knife.py a.txt 'ok' 'no' --expect-fail t::a -- {cmd}\n")
        };
        std::fs::write(r.join("k.sh"), line(BITES)).expect("k.sh");
        std::fs::write(r.join("red.sh"), line(NEVER)).expect("red.sh");
        let table = "# seconds\tscript\n500\tk.sh\n900\tred.sh\n";
        std::fs::write(&tsv, table).expect("table");

        // k.sh bit (its number becomes what it took), red.sh survived (its number stays)
        let (rc, out) = run(r, &tsv, &ledger, "on", &["k.sh", "red.sh"]);
        assert_eq!(rc, 1, "first_rc\n{out}");
        let after = std::fs::read_to_string(&tsv).expect("table");
        let k_line = after.lines().find(|l| l.ends_with("\tk.sh")).unwrap_or("");
        let k_secs: u64 = k_line.split('\t').next().unwrap_or("").parse().unwrap_or(0);
        assert!((1..500).contains(&k_secs), "green_written {after:?}\n{out}");
        assert!(after.contains("\n900\tred.sh\n"), "red_kept {after:?}");
        assert!(
            after.starts_with("# seconds\tscript\n"),
            "comment_kept {after:?}"
        );
        assert!(out.contains("SECS k.sh 500->"), "said\n{out}");
        assert!(out.contains(" changed=1 measured=1"), "summary\n{out}");
        // the table's lines go above the RUN line (the RUN line, its RED list and the REUSED note
        // close the output; red.sh is red here, so a RED line follows the RUN line)
        let at = |p: &str| out.lines().position(|l| l.starts_with(p));
        assert!(
            at("SECS-TSV ").is_some() && at("SECS-TSV ") < at("RUN "),
            "secs_above_run\n{out}"
        );

        // the same tree again with the cache on: k.sh's bite comes from the ledger, so it says
        // nothing about how long k.sh takes, and the table is not touched
        std::fs::write(&tsv, "7\tk.sh\n").expect("table");
        let (rc, out) = run(r, &tsv, &ledger, "on", &["k.sh"]);
        assert_eq!(rc, 0, "second_rc\n{out}");
        assert!(out.contains("reused=1"), "second_reused\n{out}");
        assert_eq!(
            std::fs::read_to_string(&tsv).expect("table"),
            "7\tk.sh\n",
            "reused_not_written\n{out}"
        );
        assert!(out.contains("measured=0"), "second_measured\n{out}");
        // the table's lines go above: the REUSED note is the last line (R21 readers read the
        // last three lines)
        assert!(
            out.lines().last().unwrap_or("").starts_with("REUSED 1 "),
            "second_note_last\n{out}"
        );

        // a table that cannot be read is said and left as it was; the run's exit code is its own
        std::fs::write(&tsv, "7 k.sh\n").expect("table");
        let (rc, out) = run(r, &tsv, &ledger, "off", &["k.sh"]);
        assert_eq!(rc, 0, "bad_table_rc\n{out}");
        assert!(
            out.contains("SECS-TSV not written"),
            "bad_table_said\n{out}"
        );
        assert_eq!(
            std::fs::read_to_string(&tsv).expect("table"),
            "7 k.sh\n",
            "bad_table_kept"
        );
    }
}
