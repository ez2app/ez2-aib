//! `aib-xtask knife-baseline [--root ROOT] [--limit-min N] [--list] SCRIPT...`: before a knife script's
//! knives are run, run each of their own commands once on the tree as it is, with no knife in it
//! (ebab8 12-03 16:33). A knife "bites" when its command fails with the knife in; that says nothing
//! when the command fails without it too. On 12-03 a receipt read "logtail 7/7 bite" while the
//! test three of them cut was red on its own (the same lie as a knife that does not compile).
//!
//! A bridge until `aib-knife` runs the knives in CI (#911 L1-L4; ebab8 16:47): the run and the
//! verdict are aib-knife's own ([`aib_knife::runner::run_plain`], [`decide_noop`]), so the two
//! never judge a baseline two ways.
//!
//! - **Which commands**: every knife written in the named scripts (`knife-anchors`' own scan),
//!   its command after `--`, each distinct command once, under `umask 022` as the scripts set
//!   (their own `export` / `cd` lines are not applied: said on a line of its own).
//! - **Green** = aib-knife's noop verdict: exit 0 within the limit, and every test its knives
//!   expect to fail seen on a `test <name> ... ok` line, one test per name (a filter that matched
//!   nothing exits 0 too; a short name two tests end in is not "seen").
//! - **Refused before running** (exit 2): a script with no knife found, a knife whose words cannot
//!   be read (the knife cannot be run either), or a file a knife cuts that has changes in the
//!   working tree (a knife left in by a run killed halfway is not a baseline).
//!
//! Output: `KNIFE-BASELINE green|red <command>` per command (red: why, and the knives on it;
//! under a red one its output's last [`RED_TAIL`] lines as `KNIFE-BASELINE tail | <line>`),
//! then `KNIFE-BASELINE scripts=<n> knives=<n> commands=<n> red=<n>`.
//! Exit: 0 every command green, 1 a command red (the scripts' knife results mean nothing),
//! 2 a bad call or a refusal above. A receipt stops its knives on anything but 0.

use crate::knife_anchors::Knife;
use aib_knife::outcome::{decide_noop, Noop, Run};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::Command;

/// How many of a red command's last output lines are printed under it (001c4 12-16: a
/// page_static baseline red at 3cbb5e9e2f said only "rc 101"; it did not come back, and its
/// cause could not be read afterwards).
pub const RED_TAIL: usize = 30;
/// A tail line is cut to this many characters (a built page file can be one long line).
pub const RED_TAIL_WIDTH: usize = 300;

/// A command's limit when `--limit-min` is not given.
pub const LIMIT_MIN: u64 = 30;

/// One distinct command and what its knives need from it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Need {
    /// The tests the knives on it expect to fail (each must be seen passing).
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

/// Why a run is not a baseline (aib-knife's noop verdict), or `None` when it is green.
pub fn verdict(r: &Run, tests: &[String]) -> Option<String> {
    match decide_noop(r, Some(tests)) {
        Noop::Green => None,
        Noop::Red => Some(format!("it fails with no knife in (rc {:?})", r.rc)),
        Noop::Dirty(why) => Some(format!("it did not end cleanly: {why:?}")),
        Noop::NotSeenPassing(m) => Some(format!("not seen passing: {}", m.join(", "))),
    }
}

/// The lines printed under a red command: the last [`RED_TAIL`] lines of its output, each cut to
/// [`RED_TAIL_WIDTH`] characters, as `KNIFE-BASELINE tail | <line>`; one line saying so when no
/// output was kept.
pub fn red_tail(r: &Run) -> Vec<String> {
    let Some(out) = r.output.as_deref() else {
        return vec!["KNIFE-BASELINE tail | (no output kept)".to_string()];
    };
    let lines: Vec<&str> = out.lines().collect();
    let from = lines.len().saturating_sub(RED_TAIL);
    lines[from..]
        .iter()
        .map(|l| {
            let cut: String = l.chars().take(RED_TAIL_WIDTH).collect();
            format!("KNIFE-BASELINE tail | {cut}")
        })
        .collect()
}

/// The paths of `git status --porcelain -z` output (a rename gives both of its paths).
pub fn status_paths(z: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut parts = z.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(e) = parts.next() {
        let Some(path) = e.get(3..) else { continue };
        out.push(String::from_utf8_lossy(path).into_owned());
        // `R` / `C`: the next entry is the path it came from
        if matches!(e.first(), Some(b'R' | b'C')) {
            if let Some(from) = parts.next() {
                out.push(String::from_utf8_lossy(from).into_owned());
            }
        }
    }
    out
}

/// Paths among `cut` with changes in the working tree; Err = not read.
fn dirty(root: &Path, cut: &[String]) -> Result<Vec<String>, String> {
    if cut.is_empty() {
        return Ok(Vec::new());
    }
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain", "-z", "--"])
        .args(cut)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(status_paths(&o.stdout))
}

/// The knife scripts start with `umask 022` (S88: self-hosted runners start at 077); the
/// baseline runs under the same mode (3e53b N2).
pub fn wrapped(cmd: &[String]) -> Vec<String> {
    let mut w = Vec::new();
    if cfg!(unix) {
        w.extend(["sh", "-c", "umask 022 && exec \"$0\" \"$@\""].map(String::from));
    }
    w.extend(cmd.iter().cloned());
    w
}

fn usage() -> u8 {
    eprintln!("usage: aib-xtask knife-baseline [--root ROOT] [--limit-min N] [--list] SCRIPT...");
    2
}

fn refused(what: &str, why: &str) -> u8 {
    println!("KNIFE-BASELINE refused: {what}: {why}");
    2
}

pub fn run(args: &[String]) -> u8 {
    let mut root = Path::new(".");
    let mut limit = LIMIT_MIN * 60;
    let mut list = false;
    let mut rest = args;
    loop {
        match rest {
            [f, more @ ..] if f == "--list" => {
                list = true;
                rest = more;
            }
            [f, r, more @ ..] if f == "--root" => {
                root = Path::new(r);
                rest = more;
            }
            [f, n, more @ ..] if f == "--limit-min" => {
                let Some(m) = n.parse::<u64>().ok().filter(|m| *m > 0) else {
                    return usage();
                };
                limit = m * 60;
                rest = more;
            }
            _ => break,
        }
    }
    if rest.is_empty() || rest.iter().any(|s| s.starts_with('-')) {
        return usage();
    }
    let scripts: Vec<String> = rest.iter().map(|s| s.replace('\\', "/")).collect();
    if list {
        return list_in(root, &scripts);
    }
    run_in(root, &scripts, limit)
}

/// `--list`: each script's distinct commands, nothing run (what a receipt would run, e.g. to find
/// commands that print no `test X ... ok` line before they are judged red; 3e53b r3 N).
pub fn list_in(root: &Path, scripts: &[String]) -> u8 {
    let (_, all, _) = crate::knife_anchors::collect(root);
    let mut bad = 0;
    for s in scripts {
        match plan(&all, std::slice::from_ref(s)) {
            Ok(p) => {
                for (cmd, need) in &p.commands {
                    println!(
                        "KNIFE-BASELINE plan {s}\t{}\t{}",
                        need.knives.len(),
                        cmd.join(" ")
                    );
                }
            }
            Err(e) => {
                bad += 1;
                println!("KNIFE-BASELINE refused: {e}");
            }
        }
    }
    if bad > 0 {
        2
    } else {
        0
    }
}

/// [`run`] once its words are read: `limit` is each command's in seconds.
pub fn run_in(root: &Path, scripts: &[String], limit: u64) -> u8 {
    run_to(root, scripts, limit, &mut std::io::stdout().lock())
}

/// [`run_in`], its run lines written to `out` (a refusal before running is printed as before).
pub fn run_to(root: &Path, scripts: &[String], limit: u64, out: &mut dyn Write) -> u8 {
    let (_, all, _) = crate::knife_anchors::collect(root);
    let p = match plan(&all, scripts) {
        Ok(p) => p,
        Err(e) => return refused("the scripts", &e),
    };
    match dirty(root, &p.cut) {
        Ok(d) if d.is_empty() => {}
        Ok(d) => return refused("a file a knife cuts has changes", &d.join(", ")),
        Err(e) => return refused("the tree cannot be read", &e),
    }
    let _ = writeln!(
        out,
        "KNIFE-BASELINE note: umask 022 as the scripts set; their own export / cd lines are not applied; limit {limit} s a command"
    );
    let mut red = 0;
    for (cmd, need) in &p.commands {
        let line = cmd.join(" ");
        let (why, tail) = match aib_knife::runner::run_plain(root, &wrapped(cmd), limit) {
            Ok(r) => {
                let why = verdict(&r, &need.tests);
                let tail = if why.is_some() {
                    red_tail(&r)
                } else {
                    Vec::new()
                };
                (why, tail)
            }
            Err(e) => (Some(format!("it did not start: {e}")), Vec::new()),
        };
        match why {
            None => {
                let _ = writeln!(out, "KNIFE-BASELINE green {line}");
            }
            Some(why) => {
                red += 1;
                let _ = writeln!(
                    out,
                    "KNIFE-BASELINE red {line}: {why} (knives {})",
                    need.knives.join(" ")
                );
                for t in &tail {
                    let _ = writeln!(out, "{t}");
                }
            }
        }
    }
    let _ = writeln!(
        out,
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

    fn run_of(rc: Option<i32>, timed_out: bool, output: &str) -> Run {
        Run {
            rc,
            timed_out,
            leftovers: aib_knife::outcome::Leftovers::NoneSeen,
            output: Some(output.into()),
        }
    }

    #[test]
    fn red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline() {
        let t = vec!["log_tail::tests::a".to_string()];
        let ok = "test log_tail::tests::a ... ok\n";
        assert_eq!(
            verdict(&run_of(Some(0), false, ok), &t),
            None,
            "reason: green"
        );
        assert!(
            verdict(&run_of(Some(101), false, ok), &t).is_some(),
            "reason: red"
        );
        assert!(
            verdict(&run_of(Some(0), true, ok), &t).is_some(),
            "reason: past_the_limit"
        );
        // a filter that matched nothing: exit 0, `0 passed`
        assert!(
            verdict(
                &run_of(Some(0), false, "running 0 tests\ntest result: ok. 0 passed"),
                &t
            )
            .is_some(),
            "reason: never_ran"
        );
        // the name only in other text, or only as the start of another test's name (f163c L2)
        let near = "error: log_tail::tests::a\ntest log_tail::tests::ab ... ok\n";
        assert!(
            verdict(&run_of(Some(0), false, near), &t).is_some(),
            "reason: not_a_pass_line"
        );
    }

    #[test]
    fn a_red_commands_last_lines_are_kept_to_read() {
        let forty: String = (1..=40).map(|i| format!("l{i}\n")).collect();
        let t = red_tail(&run_of(Some(101), false, &forty));
        assert_eq!(t.len(), RED_TAIL, "reason: only_the_last_lines");
        assert_eq!(
            t[0], "KNIFE-BASELINE tail | l11",
            "reason: from_the_right_line"
        );
        assert_eq!(
            t[RED_TAIL - 1],
            "KNIFE-BASELINE tail | l40",
            "reason: to_the_end"
        );
        // fewer lines than the tail: every one of them
        let t = red_tail(&run_of(Some(101), false, "a\nb\n"));
        assert_eq!(
            t,
            vec!["KNIFE-BASELINE tail | a", "KNIFE-BASELINE tail | b"],
            "reason: all_of_a_short_output"
        );
        // one long line is cut, not printed whole
        let long = "x".repeat(RED_TAIL_WIDTH + 50);
        let t = red_tail(&run_of(Some(101), false, &long));
        assert_eq!(
            t[0].chars().count(),
            "KNIFE-BASELINE tail | ".len() + RED_TAIL_WIDTH,
            "reason: a_long_line_is_cut"
        );
        let mut none = run_of(Some(101), false, "");
        none.output = None;
        assert_eq!(
            red_tail(&none),
            vec!["KNIFE-BASELINE tail | (no output kept)"],
            "reason: no_output_said"
        );
    }

    #[test]
    fn a_rename_and_a_path_with_spaces_are_read_whole() {
        let z = b" M a.rs\0R  new.rs\0old.rs\0?? a b.rs\0";
        assert_eq!(status_paths(z), vec!["a.rs", "new.rs", "old.rs", "a b.rs"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_baseline_runs_under_the_scripts_umask() {
        let cmd: Vec<String> = ["sh", "-c", "umask"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let r = aib_knife::runner::run_plain(Path::new("."), &wrapped(&cmd), 30).unwrap();
        assert_eq!(
            r.output.unwrap_or_default().trim(),
            "0022",
            "reason: umask_022"
        );
    }

    /// A git tree for `run_in`: `src/a.rs` committed, the knife scripts in `xtask/knives`.
    #[cfg(unix)]
    fn tree(tag: &str, scripts: &[(&str, &str)]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("aib-xtask-kb-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("xtask/knives")).unwrap();
        let g = |a: &[&str]| {
            let o = Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(a)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        g(&["init", "-q"]);
        std::fs::write(d.join("src/a.rs"), "fn a() {}\n").unwrap();
        for (name, body) in scripts {
            std::fs::write(d.join("xtask/knives").join(name), body).unwrap();
        }
        g(&["add", "."]);
        g(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "0",
        ]);
        d
    }

    /// One knife on `src/a.rs` expecting `t::a`, its command `sh -c <shell>`.
    #[cfg(unix)]
    fn script(shell: &str) -> String {
        format!(
            "#!/usr/bin/env bash\npython3 -I scripts/knife.py src/a.rs 'fn a' 'fn b' --expect-fail t::a -- sh -c '{shell}'\n"
        )
    }

    #[cfg(unix)]
    #[test]
    fn the_exit_code_says_green_red_or_refused() {
        let green = script(r#"echo "test t::a ... ok""#);
        let d = tree(
            "run",
            &[
                ("green.sh", green.as_str()),
                ("red.sh", &script(r#"echo "test t::a ... ok"; exit 1"#)),
                ("never.sh", &script("echo running 0 tests")),
                ("slow.sh", &script("sleep 30")),
                ("empty.sh", "#!/usr/bin/env bash\necho nothing\n"),
            ],
        );
        let one = |s: &str, limit: u64| run_in(&d, &[format!("xtask/knives/{s}")], limit);
        assert_eq!(one("green.sh", 60), 0, "reason: green");
        assert_eq!(one("red.sh", 60), 1, "reason: red");
        assert_eq!(one("never.sh", 60), 1, "reason: never_ran");
        let t = std::time::Instant::now();
        assert_eq!(one("slow.sh", 1), 1, "reason: past_the_limit");
        assert!(t.elapsed().as_secs() < 20, "reason: stopped_at_the_limit");
        assert_eq!(one("empty.sh", 60), 2, "reason: no_knife");
        // --list reads the same plan and runs nothing: the slow one answers at once
        let t = std::time::Instant::now();
        assert_eq!(
            list_in(&d, &["xtask/knives/slow.sh".into()]),
            0,
            "reason: list_reads"
        );
        assert!(t.elapsed().as_secs() < 5, "reason: list_runs_nothing");
        assert_eq!(
            list_in(&d, &["xtask/knives/empty.sh".into()]),
            2,
            "reason: list_refuses_no_knife"
        );
        // a knife left in the file it cuts: not a baseline, nothing is run
        std::fs::write(d.join("src/a.rs"), "fn b() {} // knife\n").unwrap();
        assert_eq!(one("green.sh", 60), 2, "reason: knife_left_in");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_red_command_shows_why_under_it_and_a_green_one_does_not() {
        let d = tree(
            "tail",
            &[
                ("green.sh", &script(r#"echo "test t::a ... ok""#)),
                ("red.sh", &script(r#"echo "it broke here"; exit 1"#)),
            ],
        );
        let out = |s: &str| {
            let mut w: Vec<u8> = Vec::new();
            let rc = run_to(&d, &[format!("xtask/knives/{s}")], 60, &mut w);
            (rc, String::from_utf8_lossy(&w).into_owned())
        };
        let (rc, red) = out("red.sh");
        assert_eq!(rc, 1, "reason: red");
        assert!(
            red.lines()
                .any(|l| l == "KNIFE-BASELINE tail | it broke here"),
            "reason: red_shows_its_output: {red}"
        );
        let (rc, green) = out("green.sh");
        assert_eq!(rc, 0, "reason: green");
        assert!(
            !green.contains("KNIFE-BASELINE tail |"),
            "reason: green_shows_no_tail: {green}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
