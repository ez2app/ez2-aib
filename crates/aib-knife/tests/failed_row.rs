//! 9ad07 12-18: a page knife bites on any `reason:` that turns red, so a receipt must hold each
//! bite against the reason its knife expects. The real `aib-knife run` writes what the run said
//! failed into the knife's ledger row (`failed`), so that check needs no `.out` of the run.

#[cfg(unix)]
mod unix {
    use std::process::Command;

    const TEST: &str = r#"sh -c 'grep -q ok a.txt && echo "test t::a ... ok" || { echo "test t::a ... FAILED"; exit 1; }'"#;

    #[test]
    fn a_ledger_row_says_what_failed_in_its_run() {
        let t = tempfile::tempdir().expect("tempdir");
        let state = tempfile::tempdir().expect("state");
        let ledger = state.path().join("ledger.jsonl");
        std::fs::write(t.path().join("a.txt"), "ok\n").expect("a.txt");
        std::fs::write(
            t.path().join("k.sh"),
            format!("python3 -I scripts/knife.py a.txt 'ok' 'no' --expect-fail t::a -- {TEST}\n"),
        )
        .expect("k.sh");
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        c.current_dir(t.path())
            .args(["run", "--from-worktree", "k.sh"])
            .env("AIB_KNIFE_TREE_CACHE", "off")
            .env("AIB_KNIFE_LEDGER_FILE", &ledger)
            .env("AIB_KNIFE_BASELINE_ONCE", "off")
            .env("AIB_KNIFE_FAIL_FIRST", "off");
        for k in [
            "AIB_KNIFE_PROGRESS_FILE",
            "AIB_KNIFE_RUN_ID",
            "AIB_KNIFE_SHARD_TOTAL",
            "AIB_KNIFE_BASELINE_CACHE_FILE",
            "AIB_KNIFE_TTL_DAYS",
        ] {
            c.env_remove(k);
        }
        let o = c.output().expect("aib-knife");
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert_eq!(o.status.code(), Some(0), "rc\n{out}");
        let rows: Vec<serde_json::Value> = std::fs::read_to_string(&ledger)
            .expect("ledger")
            .lines()
            .map(|l| serde_json::from_str(l).expect("row"))
            .collect();
        assert_eq!(rows.len(), 1, "rows\n{out}");
        assert_eq!(rows[0]["status"], "BIT", "status\n{out}");
        assert_eq!(
            rows[0]["failed"],
            serde_json::json!(["t::a"]),
            "reason: failed_of_the_run_in_the_row\n{out}"
        );
    }
}
