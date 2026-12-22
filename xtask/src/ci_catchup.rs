//! `aib-xtask ci-catchup --repo OWNER/NAME [--branch main] [--workflow-path P] [--max-reruns 2]`
//! (Andy 12-22: Python that AIB 2.0 needs is rewritten in Rust; was
//! `aib/tools/release/ci_catchup.py`). Same words, same exit codes.
//!
//! main's newest ci run can be pushed out of the queue by an older one that comes late (11-08
//! DECISION-17). `.github/workflows/ci-catchup.yml` calls this after every ci run of main:
//!
//! - the head of the branch is **read again** each time; which run woke us says nothing;
//! - only the run of that head counts: a push, of this workflow file (its path, not its name);
//! - only `cancelled` is run again: `failure` is a real red, one that waits or runs is left alone;
//! - at most `--max-reruns` times for one commit (`run_attempt` begins at 1);
//! - before it reruns it looks once more: changed meanwhile = left alone, not to be read = an alert;
//! - what cannot be read, a rerun that fails and no tries left are `::error::` and exit 1, with
//!   `macos_unverified`, never silence.
//!
//! A run somebody cancelled by hand is run again too: that cannot be told from here.
//!
//! exit: 0 done or nothing to do, 1 alert, 2 wrong use.

use serde_json::Value;
use std::process::{Command, Stdio};

/// Arguments of `gh` to its exit and what it said. Tests put another in its place.
type Gh<'a> = &'a mut dyn FnMut(&[&str]) -> (i32, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Rerun,
    Nothing,
    Alert,
}

struct Ask<'a> {
    repo: &'a str,
    branch: &'a str,
    workflow: &'a str,
    max_reruns: i64,
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("None")
}

fn attempt_of(run: &Value) -> i64 {
    run["run_attempt"].as_i64().filter(|n| *n != 0).unwrap_or(1)
}

fn cancelled(run: &Value) -> bool {
    text(run, "status") == "completed" && text(run, "conclusion") == "cancelled"
}

impl Ask<'_> {
    /// The 40 letters of the commit the branch is at now.
    fn head(&self, gh: Gh<'_>) -> Option<String> {
        let at = format!("repos/{}/commits/{}", self.repo, self.branch);
        let (rc, out) = gh(&["api", &at, "--jq", ".sha"]);
        let sha = out.trim();
        (rc == 0 && sha.chars().count() == 40).then(|| sha.to_owned())
    }

    /// The newest run of this workflow for that commit. `Err` = cannot be read.
    fn run_of(&self, sha: &str, gh: Gh<'_>) -> Result<Option<Value>, ()> {
        let at = format!(
            "repos/{}/actions/runs?head_sha={sha}&event=push&per_page=20",
            self.repo
        );
        let (rc, out) = gh(&["api", &at]);
        if rc != 0 {
            return Err(());
        }
        let all: Value = serde_json::from_str(&out).map_err(drop)?;
        let runs = match &all["workflow_runs"] {
            Value::Null if all.is_object() => &Vec::new(),
            Value::Array(a) => a,
            _ => return Err(()),
        };
        let ours = runs
            .iter()
            .filter(|r| r["path"] == self.workflow && r["head_sha"] == sha);
        let when = |r: &&Value| {
            let at = r["created_at"].as_str().unwrap_or("").to_owned();
            (at, r["id"].as_i64().unwrap_or(0))
        };
        Ok(ours.max_by_key(when).cloned())
    }

    fn decide(&self, gh: Gh<'_>, say: &mut dyn FnMut(String)) -> Act {
        let Some(sha) = self.head(gh) else {
            say(format!(
                "::error::ci-catchup: cannot read the head of {}; macos_unverified for whatever is newest",
                self.branch
            ));
            return Act::Alert;
        };
        let run = match self.run_of(&sha, gh) {
            Ok(Some(r)) => r,
            Ok(None) => {
                say(format!(
                    "ci-catchup: no {} push run for {sha} yet; nothing to do",
                    self.workflow
                ));
                return Act::Nothing;
            }
            Err(()) => {
                say(format!(
                    "::error::ci-catchup: cannot list the {} runs for {sha}; macos_unverified {sha}",
                    self.workflow
                ));
                return Act::Alert;
            }
        };
        let id = &run["id"];
        if text(&run, "status") != "completed" {
            say(format!(
                "ci-catchup: the run for {sha} ({id}) is {}; nothing to do",
                text(&run, "status")
            ));
            return Act::Nothing;
        }
        if !cancelled(&run) {
            say(format!(
                "ci-catchup: the run for {sha} ({id}) ended {}; nothing to rerun",
                text(&run, "conclusion")
            ));
            return Act::Nothing;
        }
        let attempt = attempt_of(&run);
        if attempt > self.max_reruns {
            say(format!(
                "::error::ci-catchup: the run for {sha} ({id}) was cancelled again after {} reruns; giving up — macos_unverified {sha}",
                attempt - 1
            ));
            return Act::Alert;
        }
        // another one may have been at it since
        let Some(now) = self.head(gh) else {
            say(format!(
                "::error::ci-catchup: cannot re-read the head of {} before rerunning {id}; not rerunning — macos_unverified {sha}",
                self.branch
            ));
            return Act::Alert;
        };
        if now != sha {
            say(format!(
                "ci-catchup: {} moved on while checking; the run for the new head decides",
                self.branch
            ));
            return Act::Nothing;
        }
        let (rc, out) = gh(&["api", &format!("repos/{}/actions/runs/{id}", self.repo)]);
        let again = (rc == 0)
            .then(|| serde_json::from_str::<Value>(&out).ok())
            .flatten()
            .filter(|r| !r.is_null());
        let Some(again) = again else {
            say(format!(
                "::error::ci-catchup: cannot re-read run {id} before rerunning it; not rerunning — macos_unverified {sha}"
            ));
            return Act::Alert;
        };
        if !cancelled(&again) || attempt_of(&again) != attempt {
            say(format!(
                "ci-catchup: the run for {sha} ({id}) changed while checking; leaving it"
            ));
            return Act::Nothing;
        }
        let (rc, out) = gh(&["run", "rerun", &id.to_string(), "--repo", self.repo]);
        if rc != 0 {
            let out: Vec<char> = out.trim().chars().collect();
            let end: String = out[out.len().saturating_sub(200)..].iter().collect();
            say(format!(
                "::error::ci-catchup: rerun of {id} for {sha} failed (rc {rc}): {end} — macos_unverified {sha}"
            ));
            return Act::Alert;
        }
        say(format!(
            "::notice::ci-catchup: reran {id} for {sha} (attempt {attempt} → {} of at most {})",
            attempt + 1,
            self.max_reruns + 1
        ));
        Act::Rerun
    }
}

/// The real one. The job it runs in has its own time limit.
fn gh(args: &[&str]) -> (i32, String) {
    let out = Command::new("gh")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match out {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        ),
        Err(e) => (1, e.to_string()),
    }
}

fn parse(args: &[String]) -> Option<Ask<'_>> {
    let mut ask = Ask {
        repo: "",
        branch: "main",
        workflow: ".github/workflows/ci.yml",
        max_reruns: 2,
    };
    for pair in args.chunks(2) {
        let [name, value] = pair else {
            return None;
        };
        match name.as_str() {
            "--repo" => ask.repo = value,
            "--branch" => ask.branch = value,
            "--workflow-path" => ask.workflow = value,
            "--max-reruns" => ask.max_reruns = value.parse().ok().filter(|n| *n >= 0)?,
            _ => return None,
        }
    }
    ask.repo.contains('/').then_some(ask)
}

pub fn run(args: &[String]) -> u8 {
    let Some(ask) = parse(args) else {
        eprintln!("ci-catchup: --repo OWNER/NAME [--branch B] [--workflow-path P] [--max-reruns N, 0 or more]");
        return 2;
    };
    match ask.decide(&mut gh, &mut |s| println!("{s}")) {
        Act::Alert => 1,
        Act::Rerun | Act::Nothing => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    const CI: &str = ".github/workflows/ci.yml";

    fn sha(c: char) -> String {
        c.to_string().repeat(40)
    }

    /// `heads` and each list of `states` are given one after the other, the last one again and again.
    #[derive(Default)]
    struct Fake {
        heads: Vec<String>,
        runs: BTreeMap<String, Vec<Value>>,
        states: BTreeMap<i64, Vec<Value>>,
        list_rc: i32,
        rerun_rc: i32,
        reruns: Vec<String>,
    }

    fn next<T: Clone>(all: &mut Vec<T>) -> T {
        if all.len() > 1 {
            all.remove(0)
        } else {
            all[0].clone()
        }
    }

    impl Fake {
        fn call(&mut self, a: &[&str]) -> (i32, String) {
            if a[0] == "run" {
                assert_eq!((a[1], a[3], a[4]), ("rerun", "--repo", "o/r"));
                self.reruns.push(a[2].into());
                return (self.rerun_rc, "HTTP 403".into());
            }
            assert_eq!(a[0], "api");
            if a[1].contains("/commits/") {
                let h = next(&mut self.heads);
                return (i32::from(h.is_empty()), h + "\n");
            }
            if let Some((_, q)) = a[1].split_once("head_sha=") {
                let runs = self.runs.get(&q[..40]).cloned().unwrap_or_default();
                return (self.list_rc, json!({"workflow_runs": runs}).to_string());
            }
            let id = a[1].rsplit('/').next().unwrap().parse().unwrap();
            match self.states.get_mut(&id) {
                Some(s) => (0, next(s).to_string()),
                None => (1, String::new()),
            }
        }

        fn ask(&mut self) -> (Act, String) {
            let ask = Ask {
                repo: "o/r",
                branch: "main",
                workflow: CI,
                max_reruns: 2,
            };
            let mut said = Vec::new();
            let act = ask.decide(&mut |a| self.call(a), &mut |s| said.push(s));
            (act, said.join("\n"))
        }
    }

    fn a_run(id: i64, sha: &str) -> Value {
        json!({"id": id, "head_sha": sha, "status": "completed", "conclusion": "cancelled",
            "run_attempt": 1, "path": CI, "name": "ci", "created_at": "2026-11-08T03:00:00Z"})
    }

    fn with(mut r: Value, key: &str, v: Value) -> Value {
        r[key] = v;
        r
    }

    /// The head is `a`, its run is `r`, and asked again it is `then`.
    fn fake(r: &Value, then: &Value) -> Fake {
        Fake {
            heads: vec![sha('a')],
            runs: BTreeMap::from([(sha('a'), vec![r.clone()])]),
            states: BTreeMap::from([(11, vec![then.clone()])]),
            ..Fake::default()
        }
    }

    #[test]
    fn only_the_cancelled_run_of_the_head_is_run_again() {
        let r = a_run(11, &sha('a'));
        let mut f = fake(&r, &r);
        let (act, said) = f.ask();
        assert_eq!(act, Act::Rerun);
        assert_eq!(f.reruns, ["11"]);
        assert!(said.contains("attempt 1 → 2 of at most 3"), "{said}");
    }

    #[test]
    fn the_head_is_read_again_and_an_older_commit_is_nobody_s() {
        let mut f = fake(&a_run(11, &sha('a')), &a_run(11, &sha('a')));
        f.heads = vec![sha('b')];
        let green = with(a_run(12, &sha('b')), "conclusion", json!("success"));
        f.runs.insert(sha('b'), vec![green]);
        assert_eq!((f.ask().0, f.reruns.len()), (Act::Nothing, 0));
    }

    #[test]
    fn red_waiting_running_and_other_runs_are_left_alone() {
        let r = || a_run(11, &sha('a'));
        for r in [
            with(r(), "conclusion", json!("failure")),
            with(
                with(r(), "status", json!("queued")),
                "conclusion",
                json!(null),
            ),
            with(
                with(r(), "status", json!("in_progress")),
                "conclusion",
                json!(null),
            ),
            with(r(), "path", json!(".github/workflows/aibd.yml")), // by its path, not its name
            // the last try, and not cancelled: no alarm
            with(
                with(r(), "conclusion", json!("failure")),
                "run_attempt",
                json!(3),
            ),
            with(
                with(r(), "conclusion", json!("success")),
                "run_attempt",
                json!(3),
            ),
        ] {
            let mut f = fake(&r, &r);
            assert_eq!((f.ask().0, f.reruns.len()), (Act::Nothing, 0), "{r}");
        }
    }

    #[test]
    fn the_newest_run_of_the_commit_decides() {
        let old = a_run(11, &sha('a'));
        let new = with(a_run(12, &sha('a')), "conclusion", json!("success"));
        let new = with(new, "created_at", json!("2026-11-08T03:05:00Z"));
        for all in [vec![old.clone(), new.clone()], vec![new, old.clone()]] {
            let mut f = fake(&old, &old);
            f.runs.insert(sha('a'), all);
            assert_eq!(f.ask().0, Act::Nothing);
        }
    }

    #[test]
    fn twice_for_one_commit_and_then_an_alert() {
        for (attempt, want) in [(1, Act::Rerun), (2, Act::Rerun), (3, Act::Alert)] {
            let r = with(a_run(11, &sha('a')), "run_attempt", json!(attempt));
            let mut f = fake(&r, &r);
            let (act, said) = f.ask();
            assert_eq!(act, want, "{attempt}");
            if want == Act::Alert {
                assert!(f.reruns.is_empty());
                assert!(said.starts_with("::error::"), "{said}");
                assert!(said.contains(&format!("macos_unverified {}", sha('a'))));
            }
        }
    }

    #[test]
    fn what_changed_while_it_looked_is_left_alone() {
        let r = a_run(11, &sha('a'));
        let mut f = fake(&r, &r);
        f.heads = vec![sha('a'), sha('b')];
        assert_eq!((f.ask().0, f.reruns.len()), (Act::Nothing, 0), "the head");
        for then in [
            with(r.clone(), "run_attempt", json!(2)),
            with(r.clone(), "status", json!("queued")),
            with(r.clone(), "conclusion", json!("success")),
        ] {
            let mut f = fake(&r, &then);
            assert_eq!((f.ask().0, f.reruns.len()), (Act::Nothing, 0), "{then}");
        }
    }

    #[test]
    fn what_cannot_be_read_or_run_again_is_an_alert() {
        let r = a_run(11, &sha('a'));
        let f = || fake(&r, &r);
        let bad: [(&str, Fake); 6] = [
            (
                "cannot read the head",
                Fake {
                    heads: vec![String::new()],
                    ..f()
                },
            ),
            ("cannot list", Fake { list_rc: 1, ..f() }),
            ("rerun of 11", Fake { rerun_rc: 1, ..f() }),
            (
                "cannot re-read the head",
                Fake {
                    heads: vec![sha('a'), String::new()],
                    ..f()
                },
            ),
            (
                "cannot re-read run 11",
                Fake {
                    states: BTreeMap::new(),
                    ..f()
                },
            ),
            (
                "cannot read the head",
                Fake {
                    heads: vec!["abc".into()],
                    ..f()
                },
            ),
        ];
        for (want, mut f) in bad {
            let (act, said) = f.ask();
            assert_eq!(act, Act::Alert, "{want}");
            assert!(
                said.starts_with("::error::") && said.contains(want),
                "{said}"
            );
            assert!(said.contains("macos_unverified"), "{said}");
            assert_eq!(f.reruns.len(), usize::from(f.rerun_rc != 0), "{want}");
        }
    }

    #[test]
    fn wrong_use_is_2() {
        let of = |a: &[&str]| run(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        for a in [
            &["--repo", "noslash"][..],
            &["--repo", "o/r", "--max-reruns", "-1"],
            &["--repo", "o/r", "--max-reruns"],
            &["--repo", "o/r", "--other", "1"],
            &[],
        ] {
            assert_eq!(of(a), 2, "{a:?}");
        }
        let args = ["--repo", "o/r"].map(str::to_owned);
        let a = parse(&args).unwrap();
        assert_eq!((a.branch, a.workflow, a.max_reruns), ("main", CI, 2));
    }

    /// The workflow: who wakes it, what it may do, and that it never stops one that is looking.
    #[test]
    fn the_workflow_is_what_this_needs() {
        let at = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../.github/workflows/ci-catchup.yml"
        );
        let t = std::fs::read_to_string(at).unwrap().replace('\r', "");
        for want in [
            "workflows: [ci]",
            "branches: [main]",
            "types: [completed]",
            "\n  actions: write",
            "\n  contents: read",
            "\nconcurrency:\n  group: ci-catchup\n  cancel-in-progress: false\n",
            "workflow_run.event == 'push'",
            "head_branch == 'main'",
            "head_repository.full_name == github.repository",
            "cargo build -q --locked -p aib-xtask || {",
            "timeout-minutes: 3 ",
            "target/debug/aib-xtask ci-catchup --repo",
            "--max-reruns 2",
            "--workflow-path .github/workflows/ci.yml",
            // what judges is the default branch's, not the one of the run that woke it
            "ref: ${{ github.event.repository.default_branch }}",
        ] {
            assert!(t.contains(want), "{want}");
        }
    }
}
