//! afb95 N1 (12-16): a bite taken from the resume ledger is said apart from one that ran. The
//! real `aib-knife run` twice on the same tree with the tree cache on: the first run bit
//! (`reused=0`), the second took it from the ledger and every line a receipt is read from says
//! so (`verdict=ALL-BIT(reused 1)`, `reused=1`, a `REUSED` line); with the cache off nothing is
//! reused. The ledger saves time, it is not evidence.

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::process::Command;

    const TEST: &str = r#"sh -c 'grep -q ok a.txt && echo "test t::a ... ok" || { echo "test t::a ... FAILED"; exit 1; }'"#;

    fn run(root: &Path, ledger: &Path, cache: &str) -> (i32, String) {
        knife(root, ledger, cache, &["run", "--from-worktree", "k.sh"])
    }

    /// `aib-knife <args>` with only the resume switches this test sets.
    fn knife(root: &Path, ledger: &Path, cache: &str, args: &[&str]) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        c.current_dir(root)
            .args(args)
            .env("AIB_KNIFE_TREE_CACHE", cache)
            .env("AIB_KNIFE_LEDGER_FILE", ledger)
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
            // stderr first, so the last lines are stdout's own last lines
            String::from_utf8_lossy(&o.stderr),
            String::from_utf8_lossy(&o.stdout)
        );
        (o.status.code().unwrap_or(-1), out)
    }

    fn last_three(out: &str) -> Vec<&str> {
        let v: Vec<&str> = out.lines().collect();
        v[v.len().saturating_sub(3)..].to_vec()
    }

    fn line<'a>(out: &'a str, start: &str) -> &'a str {
        out.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line {start:?} in:\n{out}"))
    }

    #[test]
    fn a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit() {
        let t = tempfile::tempdir().expect("tempdir");
        let state = tempfile::tempdir().expect("state");
        let ledger = state.path().join("ledger.jsonl");
        std::fs::write(t.path().join("a.txt"), "ok\n").expect("a.txt");
        std::fs::write(
            t.path().join("k.sh"),
            format!("python3 -I scripts/knife.py a.txt 'ok' 'no' --expect-fail t::a -- {TEST}\n"),
        )
        .expect("k.sh");

        // first run: it ran and bit
        let (rc, out) = run(t.path(), &ledger, "on");
        assert_eq!(rc, 0, "first_rc\n{out}");
        let file = line(&out, "FILE k.sh ");
        assert!(file.contains(" verdict=ALL-BIT "), "first_verdict {file}");
        assert!(file.ends_with(" reused=0"), "first_reused {file}");
        assert!(line(&out, "RUN ").ends_with(" reused=0"), "first_run_line");
        assert!(!out.contains("\nREUSED "), "first_no_note\n{out}");

        // second run, same tree: taken from the ledger, and said so on every line
        let (rc, out) = run(t.path(), &ledger, "on");
        assert_eq!(rc, 0, "second_rc\n{out}");
        assert!(
            out.contains("state=BIT_REUSABLE"),
            "second_reused_knife\n{out}"
        );
        let file = line(&out, "FILE k.sh ");
        assert!(
            file.contains(" verdict=ALL-BIT(reused 1) "),
            "second_verdict {file}"
        );
        assert!(file.ends_with(" reused=1"), "second_reused {file}");
        assert!(line(&out, "RUN ").ends_with(" reused=1"), "second_run_line");
        let note = line(&out, "REUSED ");
        assert!(
            note.contains("not evidence") && note.contains("reused=0"),
            "note {note}"
        );
        assert!(
            out.lines()
                .skip_while(|l| !l.starts_with("RUN "))
                .any(|l| l.starts_with("REUSED 1 ")),
            "run_note\n{out}"
        );
        assert!(
            last_three(&out).iter().any(|l| l.starts_with("REUSED 1 ")),
            "run_note_in_last_three\n{out}"
        );

        // one script without `run` (its SUMMARY line), on a ledger of its own: first it bites,
        // then the bite comes from the ledger and the SUMMARY line and the note under it say so
        let plain = ["--from-worktree", "k.sh"];
        let ledger2 = state.path().join("ledger2.jsonl");
        let (rc, out) = knife(t.path(), &ledger2, "on", &plain);
        assert_eq!(rc, 0, "script_first_rc\n{out}");
        assert!(
            line(&out, "SUMMARY ").contains(" reused=0 "),
            "summary_first\n{out}"
        );
        assert!(!out.contains("\nREUSED "), "summary_first_no_note\n{out}");
        let (rc, out) = knife(t.path(), &ledger2, "on", &plain);
        assert_eq!(rc, 0, "script_rc\n{out}");
        let sum = line(&out, "SUMMARY ");
        assert!(sum.contains(" reused=1 "), "summary_reused {sum}");
        let next = out
            .lines()
            .skip_while(|l| !l.starts_with("SUMMARY "))
            .nth(1)
            .unwrap_or("");
        assert!(next.starts_with("REUSED 1 "), "summary_note\n{out}");
        assert!(
            last_three(&out).iter().any(|l| l.starts_with("REUSED 1 ")),
            "summary_note_in_last_three\n{out}"
        );

        // the cache off: nothing taken, it runs again
        let (rc, out) = run(t.path(), &ledger, "off");
        assert_eq!(rc, 0, "off_rc\n{out}");
        let file = line(&out, "FILE k.sh ");
        assert!(file.contains(" verdict=ALL-BIT "), "off_verdict {file}");
        assert!(file.ends_with(" reused=0"), "off_reused {file}");
        assert!(
            !out.contains("state=BIT_REUSABLE"),
            "off_nothing_taken\n{out}"
        );
    }
}
