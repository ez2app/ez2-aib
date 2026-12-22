//! No knife on GitHub needs Python (12-23): every job whose steps start `aib-knife` has put it on PATH
//! before (`xtask/ci/knife-tools.sh`), nothing a workflow runs calls the Python scripts any more, and
//! that script leaves a program that works, out of the tree, or stops the job.

#![allow(clippy::unwrap_used)] // a file that does not read as expected is a failed test

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The files of a folder that end in `end`: (name, text).
fn files(dir: &str, end: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root().join(dir)).unwrap().flatten() {
        let name = format!("{dir}/{}", e.file_name().to_string_lossy());
        if name.ends_with(end) {
            let text = std::fs::read_to_string(e.path()).unwrap();
            out.push((name, text.replace('\r', "")));
        }
    }
    out
}

/// Lines that are no comment, with their number.
fn code(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let lines = text.lines().enumerate().map(|(i, l)| (i + 1, l));
    lines.filter(|(_, l)| !l.trim_start().starts_with('#'))
}

/// `aib-knife` as a command by itself (not `-p aib-knife`, not a path), or a script of ours that starts it.
fn starts_it(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let by_name = |i: usize| words[i] == "aib-knife" && (i == 0 || words[i - 1] != "-p");
    let script =
        |w: &&str| w.starts_with("./scripts/knives-") || *w == "./scripts/check-win-job-knives.sh";
    (0..words.len()).any(by_name) || words.iter().any(script)
}

/// How many lines of a workflow start it, and those of a job that did not get it before.
fn starts(name: &str, text: &str) -> (usize, Vec<String>) {
    let (mut n, mut without, mut ready) = (0, Vec::new(), false);
    for (at, l) in code(text) {
        let key = l.strip_prefix("  ").filter(|k| !k.starts_with(' '));
        if key.is_some_and(|k| k.trim_end().ends_with(':')) {
            ready = false;
        }
        if l.trim().trim_start_matches("- ") == "run: bash xtask/ci/knife-tools.sh" {
            ready = true;
        } else if starts_it(l) {
            n += 1;
            if !ready {
                without.push(format!("{name}:{at}: {}", l.trim()));
            }
        }
    }
    (n, without)
}

#[test]
fn a_job_that_starts_aib_knife_has_it_on_path_before() {
    let sample = "jobs:\n  a:\n    steps:\n      - run: bash xtask/ci/knife-tools.sh\n      - run: |\n          k() { aib-knife scripts/knife.py x \"$1\"; }\n  b:\n    steps:\n      - run: cargo build -p aib-knife\n      - run: umask 022; ./scripts/knives-x.sh\n";
    let (n, without) = starts("w", sample);
    assert_eq!(n, 2, "reason: scan");
    assert_eq!(without, ["w:10: - run: umask 022; ./scripts/knives-x.sh"]);
    let (mut all, mut wrong) = (0, Vec::new());
    for (name, text) in files(".github/workflows", ".yml") {
        let (n, without) = starts(&name, &text);
        all += n;
        wrong.extend(without);
    }
    assert!(all > 100, "only {all}: the scan is broken");
    assert!(
        wrong.is_empty(),
        "reason: not_on_path; add a step `run: bash xtask/ci/knife-tools.sh` to the job {wrong:#?}"
    );
}

/// The knife files under `crates/*/knives` and `xtask/knives` keep the old words: aib-knife reads them.
#[test]
fn nothing_a_workflow_runs_knives_with_is_python() {
    let mut wrong = Vec::new();
    let all = [
        files(".github/workflows", ".yml"),
        files("scripts", ".sh"),
        files("xtask/ci", ".sh"),
    ];
    for (name, text) in all.concat() {
        for (at, l) in code(&text) {
            let script = l
                .find("scripts/knife.py")
                .or(l.find("scripts/knife-build.py"));
            if script.is_some_and(|s| l[..s].contains("python")) {
                wrong.push(format!("{name}:{at}: {}", l.trim()));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "reason: python; write `aib-knife` for `python3 -I` {wrong:#?}"
    );
}

/// The script itself, with a stand-in for cargo that builds a stand-in for aib-knife.
#[cfg(unix)]
#[test]
fn the_tools_step_leaves_a_program_that_works_or_stops_the_job() {
    use std::os::unix::fs::PermissionsExt;
    let script = root().join("xtask/ci/knife-tools.sh");
    let script = script.canonicalize().unwrap();
    for (how, works) in [("good", true), ("broken", false), ("not_built", false)] {
        let t = tempfile::tempdir().unwrap();
        let dir = |name: &str| {
            let d = t.path().join(name);
            std::fs::create_dir(&d).unwrap();
            d
        };
        let (tree, tmp, bin) = (dir("tree"), dir("tmp"), dir("bin"));
        let knife = if how == "good" {
            "echo \"ASKED $*\""
        } else {
            "exit 1"
        };
        let cargo = if how == "not_built" {
            "#!/bin/sh\nexit 101\n".to_owned()
        } else {
            format!("#!/bin/sh\nmkdir -p target/debug && printf '#!/bin/sh\\n%s\\n' '{knife}' > target/debug/aib-knife && chmod +x target/debug/aib-knife\n")
        };
        let at = bin.join("cargo");
        std::fs::write(&at, cargo).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = t.path().join("github_path");
        std::fs::write(&path, "/before\n").unwrap();
        let system = std::env::var("PATH").unwrap_or_default();
        let o = std::process::Command::new("bash")
            .arg(&script)
            .current_dir(&tree)
            .env("PATH", format!("{}:{system}", bin.display()))
            .env("CARGO_TARGET_DIR", "")
            .env("RUNNER_TEMP", &tmp)
            .env("GITHUB_PATH", &path)
            .output()
            .unwrap();
        assert_eq!(o.status.success(), works, "reason: exit {how} {o:?}");
        let tools = tmp.join("knife-tools");
        let want = if works {
            format!("/before\n{}\n", tools.display())
        } else {
            "/before\n".to_owned()
        };
        let got = std::fs::read_to_string(&path).unwrap();
        assert_eq!(got, want, "reason: path {how}");
        assert_eq!(
            tools.join("aib-knife").exists(),
            how != "not_built",
            "{how}"
        );
        let said = String::from_utf8_lossy(&o.stdout).into_owned();
        assert_eq!(
            said.contains("ASKED scripts/knife-build.py --self-test"),
            works,
            "{how}"
        );
    }
}
