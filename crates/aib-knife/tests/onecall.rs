//! One knife from the command line ([`aib_knife::onecall`]): the real `aib-knife` on a small tree,
//! and the real Python scripts on the same one when there is a `python3`, which have to say the
//! same words and exit the same.

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

const OWN: &str = "one\ntwo\ntwo\n- three four\nfünf '6'\n";
const KNIFE: &str = "scripts/knife.py";
const BUILD: &str = "scripts/knife-build.py";

/// A tree with `f.txt`, and `out`: what the command says.
fn tree(text: &str, out: &str) -> tempfile::TempDir {
    let t = tempfile::tempdir().expect("tempdir");
    std::fs::write(t.path().join("f.txt"), text).expect("f.txt");
    std::fs::write(t.path().join("out"), out).expect("out");
    t
}

/// The command: says `out`, keeps `f.txt` as it is then in `seen`, exits with `code`.
fn says(code: i32) -> Vec<String> {
    let line = if cfg!(windows) {
        format!("type out & copy /y f.txt seen >nul & exit {code}")
    } else {
        format!("cat out; cp f.txt seen; exit {code}")
    };
    let shell = if cfg!(windows) {
        ["cmd", "/C"]
    } else {
        ["sh", "-c"]
    };
    [shell[0], shell[1], &line].map(str::to_owned).to_vec()
}

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap_or_default()
}

fn ours(root: &Path, script: &str, args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aib-knife"))
        .current_dir(root)
        .arg(script)
        .args(args)
        .output()
        .expect("aib-knife")
}

/// The real script, by its whole path; `None` where there is no `python3` that runs.
fn python(root: &Path, script: &str, args: &[String]) -> Option<Output> {
    let there = Command::new("python3").args(["-I", "-c", ""]).output();
    if !there.is_ok_and(|o| o.status.success()) {
        eprintln!("SKIP against {script}: no python3 here");
        return None;
    }
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
    let at = scripts.join(script.trim_start_matches("scripts/"));
    assert!(at.is_file(), "{script} is not there");
    let o = Command::new("python3")
        .current_dir(root)
        .args(["-X", "utf8", "-I"])
        .arg(at)
        .args(args)
        .output()
        .expect("python3");
    Some(o)
}

fn said(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// One call on `OWN`: (words before `--`, the command's own exit) and what has to come of it.
struct Case {
    script: &'static str,
    words: Vec<&'static str>,
    out: &'static str,
    code: i32,
    exit: i32,
    line: &'static str,
}

/// Runs `cases`, ours and Python's, and holds both to the same line and exit.
fn same_as_python(cases: Vec<Case>) {
    for c in cases {
        let words: Vec<String> = c.words.iter().map(|w| (*w).to_owned()).collect();
        let args = [words, vec!["--".to_owned()], says(c.code)].concat();
        let t = tree(OWN, c.out);
        let o = ours(t.path(), c.script, &args);
        let what = format!("{:?} {}", c.words, said(&o.stderr));
        assert_eq!(
            said(&o.stdout),
            format!("{}\n", c.line),
            "reason: line {what}"
        );
        assert_eq!(o.status.code(), Some(c.exit), "reason: exit {what}");
        assert_eq!(text(t.path(), "f.txt"), OWN, "reason: not_put_back {what}");
        let put_in = c.exit != 2;
        assert_eq!(t.path().join("seen").exists(), put_in, "reason: ran {what}");
        if put_in {
            assert_ne!(text(t.path(), "seen"), OWN, "reason: no_knife_in {what}");
        }
        let p = tree(OWN, c.out);
        let Some(py) = python(p.path(), c.script, &args) else {
            continue;
        };
        assert_eq!(
            said(&py.stdout),
            said(&o.stdout),
            "reason: python_says {what}"
        );
        assert_eq!(
            py.status.code(),
            o.status.code(),
            "reason: python_exits {what}"
        );
        if cfg!(unix) {
            assert_eq!(text(p.path(), "seen"), text(t.path(), "seen"), "{what}");
        }
    }
}

const RED: &str = "test a::t ... FAILED\ntest it's ... FAILED\ntest b ... ok\n";

#[test]
fn onecall_a_knife_says_and_exits_as_knife_py() {
    let case = |words: &[&'static str], out, code, exit, line| Case {
        script: KNIFE,
        words: words.to_vec(),
        out,
        code,
        exit,
        line,
    };
    same_as_python(vec![
        case(
            &["f.txt", "one", "KNIFE", "--expect-fail", "a::t"],
            RED,
            101,
            0,
            "KNIFE a::t: BITES rc=101 failed=['a::t', \"it's\"]",
        ),
        // red for another test, red with nothing named, named and yet exit 0, green
        case(
            &["f.txt", "one", "KNIFE", "--expect-fail", "b"],
            RED,
            1,
            1,
            "KNIFE b: MISSES rc=1 failed=['a::t', \"it's\"]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-fail", "t"],
            "error: could not compile `x`\n",
            101,
            1,
            "KNIFE t: MISSES rc=101 failed=[]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-fail", "t"],
            RED,
            0,
            1,
            "KNIFE t: MISSES rc=0 failed=['a::t', \"it's\"]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-fail", "b"],
            "test b ... ok\n",
            0,
            1,
            "KNIFE b: MISSES rc=0 failed=[]",
        ),
        // not there, there twice, an empty OLD
        case(
            &["f.txt", "ONE", "x", "--expect-fail", "t"],
            RED,
            1,
            2,
            "KNIFE t: pattern found 0 times in f.txt; nothing changed",
        ),
        case(
            &["./f.txt", "two", "x", "--expect-fail", "t"],
            RED,
            1,
            2,
            "KNIFE t: pattern found 2 times in ./f.txt; nothing changed",
        ),
        case(
            &["f.txt", "", "x", "--expect-fail", "t"],
            RED,
            1,
            2,
            "KNIFE t: pattern found 35 times in f.txt; nothing changed",
        ),
        // over two lines, taken out, letters outside ASCII
        case(
            &["f.txt", "one\ntwo\n", "", "--expect-fail", "t"],
            RED,
            1,
            0,
            "KNIFE t: BITES rc=1 failed=['a::t', \"it's\"]",
        ),
        case(
            &["f.txt", "fünf '6'", "刀", "--expect-fail", "測試"],
            "test 測試 ... FAILED\r\ntest a\u{200b}b ... FAILED  \n",
            1,
            0,
            "KNIFE 測試: BITES rc=1 failed=['a\\u200bb', '測試']",
        ),
        // the option first, joined, cut short, given twice; OLD that starts with a dash
        case(
            &["--expect-fail", "t", "f.txt", "- three four", "-1"],
            RED,
            1,
            0,
            "KNIFE t: BITES rc=1 failed=['a::t', \"it's\"]",
        ),
        case(
            &["f.txt", "--expect-f=x", "one", "--expect=t", "x"],
            RED,
            1,
            0,
            "KNIFE t: BITES rc=1 failed=['a::t', \"it's\"]",
        ),
    ]);
}

#[test]
fn onecall_a_build_knife_says_and_exits_as_knife_build_py() {
    let case = |words: &[&'static str], out, code, exit, line| Case {
        script: BUILD,
        words: words.to_vec(),
        out,
        code,
        exit,
        line,
    };
    const HIT: &str =
        "warning: x\n\u{1b}[1m\u{1b}[38;5;9merror[E0080]\u{1b}[0m: evaluation panicked: a 'b'\n";
    same_as_python(vec![
        case(
            &["f.txt", "one", "KNIFE", "--expect-error", "a 'b'"],
            HIT,
            101,
            0,
            "KNIFE-BUILD \"a 'b'\": BITES rc=101 const_panics=[\"a 'b'\"]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-error", "a"],
            HIT,
            101,
            1,
            "KNIFE-BUILD 'a': MISSES rc=101 const_panics=[\"a 'b'\"]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-error", "a"],
            "error[E0308]: mismatched types\n9 | const { assert!(N < 1, \"a\") };\n",
            101,
            1,
            "KNIFE-BUILD 'a': MISSES rc=101 const_panics=[]",
        ),
        case(
            &["f.txt", "one", "KNIFE", "--expect-error", "a, b"],
            "error[E0080]: it\n the evaluated program panicked at 'a, b', src/x.rs:9:5\n",
            0,
            1,
            "KNIFE-BUILD 'a, b': MISSES rc=0 const_panics=['a, b']",
        ),
        case(
            &["f.txt", "two", "KNIFE", "--expect-error", "a"],
            HIT,
            101,
            2,
            "KNIFE-BUILD 'a': pattern found 2 times in f.txt; nothing changed",
        ),
    ]);
    let t = tree(OWN, "");
    let test = ["--self-test".to_owned()];
    let o = ours(t.path(), BUILD, &test);
    assert_eq!(said(&o.stdout), "knife-build self-test: 3/3 ok\n");
    assert_eq!(o.status.code(), Some(0));
    if let Some(py) = python(t.path(), BUILD, &test) {
        assert_eq!(said(&py.stdout), said(&o.stdout), "reason: python_says");
    }
}

/// A call that does not read, a file or a command that is not there: nothing on stdout, the
/// script's exit, and argparse's last line word for word.
#[test]
fn onecall_a_call_that_does_not_read_exits_as_the_scripts() {
    let last = |b: &[u8]| said(b).lines().last().unwrap_or_default().to_owned();
    let full = ["f.txt", "one", "K", "--expect-fail", "t"];
    for (script, args, exit) in [
        (KNIFE, full.to_vec(), 1),
        (KNIFE, [&full[..], &["--"]].concat(), 1),
        (KNIFE, vec!["f.txt", "one", "--", "c"], 2),
        (
            KNIFE,
            vec!["f.txt", "one", "K", "--expect-fail", "--", "c"],
            2,
        ),
        (
            KNIFE,
            vec![
                "f.txt",
                "-one",
                "K",
                "-x=1",
                "--expect-fail",
                "t",
                "--",
                "c",
            ],
            2,
        ),
        (KNIFE, vec!["f.txt", "a", "b", "--=x", "--", "c"], 2),
        (KNIFE, [&full[..], &["more", "--", "c"]].concat(), 2),
        (
            KNIFE,
            [&full[..3], &["--expect-error", "t", "--", "c"]].concat(),
            2,
        ),
        (BUILD, [&full[..], &["--", "c"]].concat(), 2),
        (BUILD, vec!["--self-test", "x"], 1),
        (BUILD, vec![], 1),
    ] {
        let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
        let t = tree(OWN, "");
        let o = ours(t.path(), script, &args);
        assert_eq!(o.status.code(), Some(exit), "reason: exit {args:?} {o:?}");
        assert_eq!(said(&o.stdout), "", "reason: stdout {args:?}");
        assert_eq!(text(t.path(), "f.txt"), OWN);
        if let Some(py) = python(t.path(), script, &args) {
            assert_eq!(
                py.status.code(),
                Some(exit),
                "reason: python_exits {args:?}"
            );
            assert_eq!(last(&py.stderr), last(&o.stderr), "reason: words {args:?}");
        }
    }
    // Python shows a traceback for these two; the exit is the same
    for (file, cmd) in [("none.txt", "x"), ("f.txt", "no-such-program-here")] {
        let args = [file, "one", "K", "--expect-fail", "t", "--", cmd].map(str::to_owned);
        let t = tree(OWN, "");
        let o = ours(t.path(), KNIFE, &args);
        assert_eq!(o.status.code(), Some(1), "reason: exit {args:?} {o:?}");
        assert_eq!(said(&o.stdout), "", "reason: stdout {args:?}");
        assert_eq!(text(t.path(), "f.txt"), OWN, "reason: not_put_back");
        if let Some(py) = python(t.path(), KNIFE, &args) {
            assert_eq!(py.status.code(), Some(1), "reason: python_exits {args:?}");
        }
    }
    let t = tree(OWN, "");
    let o = ours(t.path(), KNIFE, &["-h".to_owned(), "--".to_owned()]);
    assert_eq!(o.status.code(), Some(0));
    assert!(said(&o.stdout).starts_with("usage: knife.py [-h] --expect-fail"));
}

/// A checkout with CR LF: a knife written with LF goes in, and every byte is there afterwards.
#[test]
fn onecall_a_crlf_file_takes_an_lf_knife_and_is_put_back_byte_for_byte() {
    let own = "\u{feff}one\r\ntwo\r\nodd\nend\r\n";
    let t = tree(own, "test t ... FAILED\n");
    let words = ["f.txt", "one\ntwo", "K\nL\nM", "--expect-fail", "t", "--"];
    let args = [words.map(str::to_owned).to_vec(), says(1)].concat();
    let o = ours(t.path(), KNIFE, &args);
    assert_eq!(
        said(&o.stdout),
        "KNIFE t: BITES rc=1 failed=['t']\n",
        "{o:?}"
    );
    let seen = text(t.path(), "seen");
    assert_eq!(
        seen, "\u{feff}K\r\nL\r\nM\r\nodd\nend\r\n",
        "reason: put_in"
    );
    assert_eq!(text(t.path(), "f.txt"), own, "reason: put_back");
}

/// cargo goes by the time of a file: it is new after the knife, never the one from before.
#[test]
fn onecall_the_file_put_back_has_a_new_time() {
    let t = tree(OWN, "");
    let f = t.path().join("f.txt");
    let old = SystemTime::now() - Duration::from_secs(3600);
    let set = |p: &Path| {
        let f = std::fs::File::options().write(true).open(p).expect("open");
        f.set_modified(old).expect("time");
    };
    set(&f);
    let words = ["f.txt", "one", "K", "--expect-fail", "t", "--"];
    let args = [words.map(str::to_owned).to_vec(), says(0)].concat();
    assert_eq!(ours(t.path(), KNIFE, &args).status.code(), Some(1));
    let now = std::fs::metadata(&f)
        .and_then(|m| m.modified())
        .expect("time");
    assert!(now > old + Duration::from_secs(1800), "reason: old_time");
}

/// What a killed run left in the file is put back before OLD is looked for, and said.
#[test]
fn onecall_what_a_killed_run_left_is_put_back_first() {
    let t = tree(OWN, "test t ... FAILED\n");
    let (j, _) = aib_knife::runner::Journal::open(t.path()).expect("journal");
    let left = OWN.replace("one", "LEFT");
    j.note_all(&[aib_knife::runner::Noted {
        rel: "f.txt",
        orig: OWN.as_bytes(),
        new: left.as_bytes(),
    }])
    .expect("note");
    std::fs::write(t.path().join("f.txt"), &left).expect("left");
    let words = ["f.txt", "one", "K", "--expect-fail", "t", "--"];
    let args = [words.map(str::to_owned).to_vec(), says(1)].concat();
    // the tree is still held by another: nothing is touched
    let o = ours(t.path(), KNIFE, &args);
    assert_eq!(o.status.code(), Some(2), "reason: not_held {o:?}");
    assert_eq!(text(t.path(), "f.txt"), left, "reason: touched");
    drop(j);
    let o = ours(t.path(), KNIFE, &args);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(said(&o.stderr).contains("RESTORED f.txt"), "{o:?}");
    assert_eq!(text(t.path(), "f.txt"), OWN);
}

/// By a whole path, from another folder, in a git tree or in none.
#[test]
fn onecall_a_file_outside_the_callers_folder_is_cut_and_put_back() {
    for git in [true, false] {
        let (t, at) = (tree(OWN, ""), tree("", "test t ... FAILED\n"));
        if git {
            std::fs::create_dir(t.path().join(".git")).expect(".git");
        }
        let file = t.path().join("f.txt").to_string_lossy().into_owned();
        let words = [file.as_str(), "one", "K", "--expect-fail", "t", "--"];
        let args = [words.map(str::to_owned).to_vec(), says(1)].concat();
        let o = ours(at.path(), KNIFE, &args);
        assert_eq!(o.status.code(), Some(0), "reason: git={git} {o:?}");
        assert_eq!(text(t.path(), "f.txt"), OWN, "reason: git={git}");
    }
}

/// The command ended by a signal: the exit is its number below zero, as Python gives it.
#[cfg(unix)]
#[test]
fn onecall_a_command_ended_by_a_signal_is_said_as_python_says_it() {
    let words = ["f.txt", "one", "K", "--expect-fail", "t", "--", "sh", "-c"];
    let last = "cat out; kill -ABRT $$".to_owned();
    let args = [words.map(str::to_owned).to_vec(), vec![last]].concat();
    let t = tree(OWN, "test t ... FAILED\n");
    let o = ours(t.path(), KNIFE, &args);
    assert_eq!(said(&o.stdout), "KNIFE t: BITES rc=-6 failed=['t']\n");
    assert_eq!(o.status.code(), Some(0));
    if let Some(py) = python(t.path(), KNIFE, &args) {
        assert_eq!(said(&py.stdout), said(&o.stdout), "reason: python_says");
    }
}

/// A limit from who calls: a command over it is ended and the knife did not bite, whatever was red
/// by then; one that is no number stops before the file is touched.
#[test]
fn onecall_a_command_over_its_limit_does_not_bite() {
    let t = tree(OWN, "test a::b ... FAILED\n");
    let hang = if cfg!(windows) {
        [
            "cmd",
            "/C",
            "type out & ping -n 120 127.0.0.1 >nul & exit 1",
        ]
    } else {
        ["sh", "-c", "cat out; sleep 120; exit 1"]
    };
    let mut args = ["f.txt", "one", "1", "--expect-fail", "a::b", "--"].to_vec();
    args.extend(hang);
    let call = |limit: &str| {
        Command::new(env!("CARGO_BIN_EXE_aib-knife"))
            .current_dir(t.path())
            .env("AIB_KNIFE_LIMIT_SECS", limit)
            .arg(KNIFE)
            .args(&args)
            .output()
            .expect("aib-knife")
    };
    let o = call("2");
    let line = said(&o.stdout);
    assert_eq!(line, "KNIFE a::b: MISSES not over after 2 s\n", "limit");
    assert_eq!(o.status.code(), Some(1), "limit_exit");
    assert_eq!(text(t.path(), "f.txt"), OWN, "limit_put_back");
    for bad in ["0", "x", ""] {
        let o = call(bad);
        assert_eq!(o.status.code(), Some(2), "limit_{bad}");
        assert!(o.stdout.is_empty(), "limit_ran {bad}");
    }
}
