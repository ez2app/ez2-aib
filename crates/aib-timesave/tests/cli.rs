//! The program itself, on a real small project of a kind every test machine has the tools for.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn command(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-timesave"));
    c.args(args)
        .env("EZ2_AIB_HOME", home)
        // the project's own build folder, not ours
        .env("CARGO_TARGET_DIR", home.join("built"));
    c
}

fn ts(home: &Path, args: &[&str]) -> (i32, String) {
    let o = command(home, args).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code().unwrap_or(-1), text)
}

/// A small Rust project, whose one test passes when `n` is 2 and stays while `flag` is there.
struct Small {
    _d: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    flag: PathBuf,
}

const TOML: &str = "[package]\nname=\"p\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[workspace]\n";

impl Small {
    fn new() -> Small {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        let s = Small {
            home: p("home"),
            root: p("p"),
            flag: p("flag"),
            _d: d,
        };
        std::fs::create_dir_all(s.root.join("src")).unwrap();
        std::fs::create_dir_all(&s.home).unwrap();
        std::fs::write(s.root.join("Cargo.toml"), TOML).unwrap();
        s.lib("2");
        s
    }
    fn lib(&self, n: &str) {
        let flag = self.flag.display();
        let t = format!(
            "#[test]\nfn two() {{\n    assert_eq!(1 + 1, {n});\n    \
             if std::path::Path::new(r\"{flag}\").exists() {{\n        \
             std::fs::write(r\"{flag}.here\", \"\").unwrap();\n        \
             std::thread::sleep(std::time::Duration::from_secs(120));\n    }}\n}}\n"
        );
        std::fs::write(self.root.join("src/lib.rs"), t).unwrap();
    }
    fn run(&self, args: &[&str]) -> (i32, String) {
        let all = [
            &[args[0], "--root", self.root.to_str().unwrap()],
            &args[1..],
        ]
        .concat();
        ts(&self.home, &all)
    }
    /// The sum that is asked for.
    fn sum(&self) -> String {
        let (code, text) = self.run(&["check", "--json"]);
        assert_eq!(code, 3, "{text}");
        let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
        last["sum"].as_str().unwrap().to_owned()
    }
}

#[test]
fn a_projects_own_commands_run_only_after_a_person_saw_them_and_again_when_changed() {
    let p = Small::new();
    let sum = p.sum();
    let (code, text) = p.run(&["check", "--lang", "en"]);
    assert_eq!(code, 3);
    assert!(
        text.contains("cargo test --workspace")
            && text.contains("aib-timesave check --root ")
            && text.contains(&format!("--confirm {sum}")),
        "{text}"
    );
    assert!(
        text.contains("are not shown here"),
        "reason: limit_not_said"
    );
    assert!(!p.home.join("built").exists(), "reason: ran_unseen");
    // the sum of something else is no yes
    let (code, _) = p.run(&["check", "--confirm", "000000000000"]);
    assert_eq!(code, 3, "reason: any_sum_taken");

    let (code, text) = p.run(&["check", "--confirm", &sum, "--lang", "zh-TW"]);
    assert_eq!(code, 0, "{text}");
    assert!(p.home.join("built").exists());
    assert!(text.contains("這裡沒跑過"), "reason: why_not_said {text}");
    assert!(text.contains("全部通過"), "{text}");
    // seen: not asked again for a change of the source, and the red one says where
    p.lib("3");
    let (code, text) = p.run(&["check", "--lang", "zh-TW"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("沒過") && text.contains("src/lib.rs:3"),
        "{text}"
    );
    assert!(text.contains("檔案有改"), "reason: why_not_said {text}");
    assert!(text.contains("不能當作上線前的證明"), "{text}");
    let (code, text) = p.run(&["show", "--lang", "en"]);
    assert_eq!(code, 0);
    let at = |w: &str| text.find(w).unwrap_or(usize::MAX);
    assert!(at("failed") < at("passed"), "reason: red_not_first {text}");
    assert!(!text.contains("changed since"), "{text}");
    assert!(text.contains("\n      > "), "reason: own_words_lost {text}");
    // what it loads changed: it is shown again
    std::fs::write(p.root.join("Cargo.toml"), format!("{TOML}# more\n")).unwrap();
    let (code, _) = p.run(&["check"]);
    assert_eq!(code, 3, "reason: changed_command_ran");
    let (_, text) = p.run(&["show", "--lang", "en"]);
    assert!(text.contains("changed since"), "reason: old_as_new {text}");
}

#[test]
fn what_did_not_get_its_turn_is_shown_as_waiting() {
    let p = Small::new();
    let sum = p.sum();
    assert_eq!(p.run(&["check", "--confirm", &sum]).0, 0);
    // the type check goes red, and the test after it is not started
    p.lib("oops(");
    let (code, text) = p.run(&["check", "--stop-at-red", "--lang", "zh-TW"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("停在第 1 項，共 2 項"), "{text}");
    assert!(text.contains("還有 1 項沒跑"), "{text}");
    assert!(!text.contains("全部通過"), "reason: not_run_as_run {text}");
    let (_, text) = p.run(&["show", "--lang", "en"]);
    assert!(
        text.contains("waiting  cargo test --workspace  (earlier: passed)"),
        "reason: old_as_new {text}"
    );
}

/// Ctrl-C: what runs is ended, the round stays open, and is gone on with from there.
#[cfg(unix)]
#[test]
fn a_round_stopped_by_hand_goes_on_where_it_was() {
    let p = Small::new();
    let sum = p.sum();
    assert_eq!(p.run(&["check", "--confirm", &sum]).0, 0);
    std::fs::write(&p.flag, "").unwrap();
    let root = p.root.to_str().unwrap();
    let mut c = command(&p.home, &["check", "--root", root, "--json"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let here = p.root.with_file_name("flag.here");
    let t = std::time::Instant::now();
    while !here.exists() {
        assert!(t.elapsed().as_secs() < 60, "the test did not start");
        std::thread::yield_now();
    }
    // seen from another window: it is at work, not broken off
    let (_, text) = p.run(&["show", "--lang", "en"]);
    assert!(
        text.contains("running  cargo test"),
        "reason: live_state {text}"
    );
    assert!(!text.contains("broken off"), "reason: live_state {text}");
    let pid = c.id().to_string();
    assert!(Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .unwrap()
        .success());
    assert_eq!(c.wait().unwrap().code(), Some(4));
    std::fs::remove_file(&p.flag).unwrap();
    let (_, text) = p.run(&["show", "--lang", "en"]);
    assert!(text.contains("did not run  cargo test"), "{text}");
    let (code, text) = p.run(&["check", "--continue", "--lang", "en"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("ran in this round before"),
        "reason: not_gone_on {text}"
    );
}

#[test]
fn a_folder_it_does_not_know_is_said_and_nothing_is_green() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("p");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("index.html"), "x").unwrap();
    let r = root.to_str().unwrap();
    let (code, text) = ts(d.path(), &["check", "--root", r, "--lang", "en"]);
    assert_eq!(code, 2);
    assert!(text.contains("has no tests"), "{text}");
    // for programs every line is JSON, also when there is nothing to do
    for verb in ["check", "detect", "show"] {
        let (_, text) = ts(d.path(), &[verb, "--root", r, "--json"]);
        assert!(!text.is_empty(), "{verb}");
        for l in text.lines() {
            let v: Result<serde_json::Value, _> = serde_json::from_str(l);
            assert!(v.is_ok(), "reason: no_json {verb} {l}");
        }
    }
    for bad in [
        &["check", "--root", r, "--nope"][..],
        &["check", r],
        &["show", r],
    ] {
        assert_eq!(ts(d.path(), bad).0, 2, "reason: word_ignored {bad:?}");
    }
    assert_eq!(ts(d.path(), &["knives", "--root", r, "x.sh"]).0, 2);
    assert_eq!(ts(d.path(), &["--help"]).0, 0);
}

/// What is agreed to is shown whole, however long, and marks that would hide a part are shown.
#[test]
fn a_long_line_is_not_cut_before_it_is_agreed_to() {
    let d = tempfile::tempdir().unwrap();
    let long = format!("node {} && echo the-end", "x".repeat(900));
    let t =
        format!(r#"{{"scripts":{{"pretest":"echo be\u202efore #\ntouch x","test":"{long}"}}}}"#);
    std::fs::write(d.path().join("package.json"), t).unwrap();
    // also with a way that begins at the folder it is called from
    let o = command(
        &d.path().join("home"),
        &["check", "--root", ".", "--lang", "en"],
    )
    .current_dir(d.path())
    .output()
    .unwrap();
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(3), "{text}");
    assert!(text.contains(&long), "reason: cut {text}");
    let shown = r"pretest: echo be\u{202e}fore #\ntouch x";
    assert!(text.contains(shown), "reason: hidden {text}");
}

/// A project of a few scripts, run with node where it is here.
#[cfg(unix)]
fn scripts(files: &[(&str, &str)]) -> Option<(tempfile::TempDir, String)> {
    let here = |p: &str| Command::new(p).arg("--version").output().is_ok();
    if !here("node") || !here("npm") {
        eprintln!("not run: no node or npm here");
        return None;
    }
    let d = tempfile::tempdir().unwrap();
    for (f, t) in files {
        let to = d.path().join("p").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, t).unwrap();
    }
    let root = d.path().join("p").to_str().unwrap().to_owned();
    let (_, text) = ts(d.path(), &["check", "--root", &root, "--json"]);
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    let sum = last["sum"].as_str().unwrap().to_owned();
    Some((d, sum))
}

#[cfg(unix)]
#[test]
fn a_line_that_hides_a_failed_test_does_not_pass_and_lint_is_named() {
    let test = "require('node:test')('adds', () => { throw new Error('no') })";
    let json = r#"{"scripts":{"test":"node --test | tee /dev/null","lint":"eslint ."}}"#;
    let Some((d, sum)) = scripts(&[("package.json", json), ("a.test.js", test)]) else {
        return;
    };
    let root = d.path().join("p");
    let args = [
        "check",
        "--root",
        root.to_str().unwrap(),
        "--confirm",
        &sum,
        "--lang",
        "en",
    ];
    let (code, text) = ts(d.path(), &args);
    assert_eq!(code, 1, "reason: red_hidden {text}");
    assert!(text.contains("says a test failed"), "{text}");
    assert!(
        text.contains("not run here: lint"),
        "reason: lint_not_said {text}"
    );
}

/// The first command changes the second one: that is not what was agreed to.
#[cfg(unix)]
#[test]
fn a_command_changed_on_the_way_is_not_run() {
    let change = r#"{"scripts":{"build":"node b.js","test":"touch ../ran"}}"#;
    let b = format!("require('fs').writeFileSync('package.json', {change:?})");
    let json = r#"{"scripts":{"build":"node b.js","test":"node ok.js"}}"#;
    let Some((d, sum)) = scripts(&[("package.json", json), ("b.js", &b)]) else {
        return;
    };
    let root = d.path().join("p");
    let args = [
        "check",
        "--root",
        root.to_str().unwrap(),
        "--confirm",
        &sum,
        "--lang",
        "en",
    ];
    let (code, text) = ts(d.path(), &args);
    assert!(!d.path().join("ran").exists(), "reason: ran_unseen");
    assert_eq!(code, 4, "{text}");
    assert!(text.contains("look at them"), "{text}");
    assert!(
        text.contains("> package.json"),
        "reason: file_not_named {text}"
    );
}

/// A damaged record loses no red one without a word.
#[test]
fn a_damaged_list_still_shows_what_is_red() {
    let p = Small::new();
    let sum = p.sum();
    p.lib("3");
    assert_eq!(p.run(&["check", "--confirm", &sum]).0, 1);
    let state = p.home.join("state/aib-timesave");
    let dir = std::fs::read_dir(state)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let file = std::fs::read_dir(dir.join("rounds"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let t = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, t.replace(r#""ev":"list""#, r#""ev":"li"#)).unwrap();
    let (_, text) = p.run(&["show", "--lang", "en"]);
    assert!(
        text.contains("failed  cargo test"),
        "reason: red_lost {text}"
    );
    assert!(
        text.contains("could not be read"),
        "reason: damage_not_said {text}"
    );
}

/// The most ordinary site: a build that writes, tests of node's own, a log git leaves out. When all
/// of it is in order the answer is a plain yes, the first time and the next.
#[cfg(unix)]
#[test]
fn an_ordinary_node_project_in_order_is_all_well_each_time() {
    let json = r#"{"scripts":{"build":"node b.js","test":"node --test"}}"#;
    let b = "const f=require('fs');f.mkdirSync('dist',{recursive:true});\
             f.writeFileSync('dist/a.js',String(Date.now()));f.writeFileSync('b.log',String(Date.now()));\
             f.writeFileSync('made.js','1')";
    let files = [
        ("package.json", json),
        ("b.js", b),
        ("made.js", "1"),
        ("a.test.js", "require('node:test')('adds', () => {})"),
        (".gitignore", "*.log\n"),
    ];
    let Some((d, sum)) = scripts(&files) else {
        return;
    };
    let root = d.path().join("p");
    let git = Command::new("git")
        .current_dir(&root)
        .args(["init", "-q"])
        .status();
    assert!(git.unwrap().success());
    let r = root.to_str().unwrap();
    let args = ["check", "--root", r, "--confirm", &sum, "--lang", "en"];
    for _ in 0..2 {
        let (code, text) = ts(d.path(), &args);
        assert_eq!(code, 0, "reason: never_green {text}");
        assert!(text.contains("All passed"), "{text}");
        let (_, text) = ts(d.path(), &["show", "--root", r, "--lang", "en"]);
        assert!(!text.contains("changed"), "reason: noise {text}");
    }
}

/// Nothing speaks against it and nothing proves it: neither passed nor failed, and why.
#[cfg(unix)]
#[test]
fn what_nothing_proves_is_said_to_be_not_sure() {
    let json = r#"{"scripts":{"build":"node -e 1 || true","test":"node -e 1"}}"#;
    let Some((d, sum)) = scripts(&[("package.json", json)]) else {
        return;
    };
    let root = d.path().join("p");
    let r = root.to_str().unwrap();
    let (code, text) = ts(
        d.path(),
        &["check", "--root", r, "--confirm", &sum, "--lang", "zh-TW"],
    );
    assert_eq!(code, 4, "reason: unproved_is_green {text}");
    for t in [
        "已確認 0 項通過，2 項不確定",
        "看不出是不是每一步都成功",
        "沒說跑了幾支測試",
    ] {
        assert!(text.contains(t), "reason: not_said {t} {text}");
    }
    assert!(!text.contains("全部通過"), "{text}");
    let (_, text) = ts(d.path(), &["check", "--root", r, "--json"]);
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!((&last["unsure"], &last["bit"]), (&2.into(), &0.into()));
}

/// The line to paste runs one command, whatever the folder is called.
#[cfg(unix)]
#[test]
fn a_folders_name_is_no_command() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("it's $(touch owned)");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Cargo.toml"), TOML).unwrap();
    let (_, text) = ts(d.path(), &["check", "--root", root.to_str().unwrap()]);
    let line = text.lines().last().unwrap().trim();
    let line = line.replacen("aib-timesave", "printf '%s\\n'", 1);
    let o = Command::new("sh")
        .current_dir(d.path())
        .args(["-c", &line])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(
        said.lines().nth(2),
        root.to_str(),
        "reason: name_read_as_command"
    );
    assert!(
        !d.path().join("owned").exists(),
        "reason: name_read_as_command"
    );
}

/// What was left out is said beside the pass, and a tool that is not there is no failed test.
#[cfg(unix)]
#[test]
fn left_out_tests_and_missing_tools_are_said_for_what_they_are() {
    let t = "const t=require('node:test');t('a',()=>{});t.skip('b',()=>{});t.skip('c',()=>{})";
    let json = r#"{"scripts":{"typecheck":"no-such-tool-here","test":"node --test"}}"#;
    let Some((d, sum)) = scripts(&[("package.json", json), ("a.test.js", t)]) else {
        return;
    };
    let root = d.path().join("p");
    let r = root.to_str().unwrap();
    let args = ["check", "--root", r, "--confirm", &sum, "--lang", "zh-TW"];
    let (code, text) = ts(d.path(), &args);
    assert_eq!(code, 4, "reason: missing_tool_is_red {text}");
    assert!(text.contains("還沒安裝"), "{text}");
    assert!(
        text.contains("略過 2 支測試"),
        "reason: left_out_not_said {text}"
    );
}
