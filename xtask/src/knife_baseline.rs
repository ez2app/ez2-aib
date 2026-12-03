//! `aib-xtask knife-baseline [--root ROOT] SCRIPT...`: before a knife script's knives are run,
//! run each of their own commands once on the tree as it is, with no knife in it (ebab8 12-03
//! 16:33). A knife "bites" when its command fails with the knife in; that says nothing when the
//! command fails without it too. On 12-03 a receipt read "logtail 7/7 bite" while the test three
//! of them cut was red on its own (the same lie as a knife that does not compile).
//!
//! - **Which commands**: every knife written in the named scripts (`knife-anchors`' own scan),
//!   its command after `--`, each distinct command once.
//! - **Green** = the command exits 0 and its output names every test its knives expect to fail
//!   (a filter that matches no test exits 0 too, and every knife on it would then "bite" for
//!   nothing it checks).
//! - **Refused before running** (exit 2): a script with no knife found, a knife whose words cannot
//!   be read (the knife cannot be run either), or a file a knife cuts that has changes in the
//!   working tree (a knife left in by a run killed halfway is not a baseline).
//!
//! Output: `KNIFE-BASELINE green|red <command>` per command (red: why, and the knives on it),
//! then `KNIFE-BASELINE scripts=<n> knives=<n> commands=<n> red=<n>`.
//! Exit: 0 every command green, 1 a command red (the scripts' knife results mean nothing),
//! 2 a bad call or a refusal above.

use crate::knife_anchors::Knife;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// One distinct command and what its knives need from it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Need {
    /// The tests the knives on it expect to fail (each must show in its output).
    pub tests: Vec<String>,
    /// Where those knives are written (`<file>:<line>`).
    pub knives: Vec<String>,
}

/// What the scan gives for the named scripts.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub commands: BTreeMap<Vec<String>, Need>,
    /// Files the knives cut.
    pub cut: Vec<String>,
    pub knives: usize,
}

/// The knives written in `scripts`, grouped by command; Err = a refusal (exit 2).
pub fn plan(all: &[Knife], scripts: &[String]) -> Result<Plan, String> {
    let mut p = Plan::default();
    for s in scripts {
        let mine: Vec<&Knife> = all
            .iter()
            .filter(|k| crate::knife_precheck::written_in(&k.at) == s)
            .collect();
        if mine.is_empty() {
            return Err(format!("{s}: no knife found in it"));
        }
        for k in mine {
            let argv = k
                .argv
                .as_ref()
                .map_err(|e| format!("{}: a word is not known: {e}", k.at))?;
            let call = crate::knife_spec::parse_argv(argv).map_err(|e| format!("{}: {e}", k.at))?;
            let need = p.commands.entry(call.cmd).or_default();
            if !need.tests.contains(&call.expect_fail) {
                need.tests.push(call.expect_fail);
            }
            need.knives.push(k.at.clone());
            let file = call.file.replace('\\', "/");
            if !p.cut.contains(&file) {
                p.cut.push(file);
            }
            p.knives += 1;
        }
    }
    Ok(p)
}

/// Why a command's run is not a baseline, or `None` when it is green.
pub fn judge(ok: bool, output: &str, tests: &[String]) -> Option<String> {
    if !ok {
        return Some("it fails with no knife in".into());
    }
    let missing: Vec<&str> = tests
        .iter()
        .filter(|t| !output.contains(t.as_str()))
        .map(String::as_str)
        .collect();
    (!missing.is_empty()).then(|| format!("these tests did not run: {}", missing.join(", ")))
}

/// Paths among `cut` with changes in the working tree (`git status --porcelain`); Err = not read.
fn dirty(root: &Path, cut: &[String]) -> Result<Vec<String>, String> {
    if cut.is_empty() {
        return Ok(Vec::new());
    }
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain", "--"])
        .args(cut)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| l.get(3..).map(str::to_string))
        .collect())
}

/// The knife scripts start with `umask 022` (S88: self-hosted runners start at 077); the
/// baseline runs under the same mode (3e53b N2). The rest of a script's preamble (`export`, `cd`)
/// is not applied: [`run`] says so.
pub fn command(cmd: &[String]) -> Command {
    if cfg!(unix) {
        let mut c = Command::new("sh");
        c.args(["-c", "umask 022 && exec \"$0\" \"$@\""]).args(cmd);
        c
    } else {
        let mut c = Command::new(&cmd[0]);
        c.args(&cmd[1..]);
        c
    }
}

fn usage() -> u8 {
    eprintln!("usage: aib-xtask knife-baseline [--root ROOT] SCRIPT...");
    2
}

pub fn run(args: &[String]) -> u8 {
    let (root, scripts) = match args {
        [f, root, rest @ ..] if f == "--root" => (Path::new(root), rest),
        rest => (Path::new("."), rest),
    };
    if scripts.is_empty() || scripts.iter().any(|s| s.starts_with('-')) {
        return usage();
    }
    let scripts: Vec<String> = scripts.iter().map(|s| s.replace('\\', "/")).collect();
    let (_, all, _) = crate::knife_anchors::collect(root);
    let p = match plan(&all, &scripts) {
        Ok(p) => p,
        Err(e) => {
            println!("KNIFE-BASELINE refused: {e}");
            return 2;
        }
    };
    match dirty(root, &p.cut) {
        Ok(d) if d.is_empty() => {}
        Ok(d) => {
            println!(
                "KNIFE-BASELINE refused: a file a knife cuts has changes: {}",
                d.join(", ")
            );
            return 2;
        }
        Err(e) => {
            println!("KNIFE-BASELINE refused: the tree cannot be read: {e}");
            return 2;
        }
    }
    println!("KNIFE-BASELINE note: umask 022 as the scripts set; their own export / cd lines are not applied");
    let mut red = 0;
    for (cmd, need) in &p.commands {
        let line = cmd.join(" ");
        if cmd.is_empty() {
            continue;
        }
        let why = match command(cmd).current_dir(root).output() {
            Ok(o) => {
                let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&o.stderr));
                judge(o.status.success(), &text, &need.tests)
            }
            Err(e) => Some(format!("it did not start: {e}")),
        };
        match why {
            None => println!("KNIFE-BASELINE green {line}"),
            Some(why) => {
                red += 1;
                println!(
                    "KNIFE-BASELINE red {line}: {why} (knives {})",
                    need.knives.join(" ")
                );
            }
        }
    }
    println!(
        "KNIFE-BASELINE scripts={} knives={} commands={} red={red}",
        scripts.len(),
        p.knives,
        p.commands.len()
    );
    u8::from(red > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knife(at: &str, file: &str, test: &str, cmd: &[&str]) -> Knife {
        let mut argv: Vec<String> = vec![
            file.into(),
            "old".into(),
            "new".into(),
            "--expect-fail".into(),
            test.into(),
            "--".into(),
        ];
        argv.extend(cmd.iter().map(|s| (*s).to_string()));
        Knife {
            at: at.into(),
            file: file.into(),
            old: "old".into(),
            job: String::new(),
            step: String::new(),
            argv: Ok(argv),
        }
    }

    const LIB: &[&str] = &["cargo", "test", "-p", "aibd", "--lib", "log_tail::tests::a"];

    #[test]
    fn knives_on_one_command_are_run_once_and_each_test_is_needed() {
        let all = vec![
            knife("k/a.sh:3", "src/l.rs", "log_tail::tests::a", LIB),
            knife("k/a.sh:4", "src/l.rs", "log_tail::tests::a", LIB),
            knife("k/a.sh:5", "src/m.rs", "m::b", &["cargo", "test", "m::b"]),
            knife("k/other.sh:3", "src/x.rs", "x", &["cargo", "test", "x"]),
        ];
        let p = plan(&all, &["k/a.sh".into()]).unwrap();
        assert_eq!(p.knives, 3, "reason: only_the_named_script");
        assert_eq!(p.commands.len(), 2, "reason: one_run_per_command");
        let lib: Vec<String> = LIB.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(p.commands[&lib].knives, vec!["k/a.sh:3", "k/a.sh:4"]);
        assert_eq!(p.commands[&lib].tests, vec!["log_tail::tests::a"]);
        assert_eq!(p.cut, vec!["src/l.rs", "src/m.rs"]);
    }

    #[test]
    fn a_script_with_no_knife_or_an_unknown_word_is_refused() {
        let mut k = knife("k/a.sh:3", "src/l.rs", "t", LIB);
        assert!(
            plan(std::slice::from_ref(&k), &["k/b.sh".into()]).is_err(),
            "reason: none_found"
        );
        k.argv = Err("$D".into());
        assert!(
            plan(&[k], &["k/a.sh".into()]).is_err(),
            "reason: unknown_word"
        );
    }

    #[test]
    fn red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline() {
        let t = vec!["log_tail::tests::a".to_string()];
        assert_eq!(
            judge(true, "test log_tail::tests::a ... ok", &t),
            None,
            "reason: green"
        );
        assert!(
            judge(false, "test log_tail::tests::a ... FAILED", &t).is_some(),
            "reason: red"
        );
        // a filter that matched nothing: exit 0, `0 passed`
        assert!(
            judge(true, "running 0 tests\ntest result: ok. 0 passed", &t).is_some(),
            "reason: never_ran"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_baseline_runs_under_the_scripts_umask() {
        let cmd: Vec<String> = ["sh", "-c", "umask"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let o = command(&cmd).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&o.stdout).trim(),
            "0022",
            "reason: umask_022"
        );
    }

    #[test]
    fn a_file_a_knife_cuts_with_changes_is_seen() {
        let d = std::env::temp_dir().join(format!("aib-xtask-kb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| {
            assert!(Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(a)
                .output()
                .unwrap()
                .status
                .success());
        };
        g(&["init", "-q"]);
        g(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "0",
        ]);
        std::fs::write(d.join("cut.rs"), "fn a() {}\n").unwrap();
        g(&["add", "cut.rs"]);
        g(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "1",
        ]);
        assert!(
            dirty(&d, &["cut.rs".into()]).unwrap().is_empty(),
            "reason: clean"
        );
        std::fs::write(d.join("cut.rs"), "fn a() {} // knife\n").unwrap();
        assert_eq!(
            dirty(&d, &["cut.rs".into()]).unwrap(),
            vec!["cut.rs"],
            "reason: knife_left_in"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
