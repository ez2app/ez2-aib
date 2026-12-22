#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
use super::*;
use aib_store::flow::folders::FolderRow;
use aib_store::flow::{DeferAct, DeferAt, FlowDb, NewItem, NewProject, ReqKey, Request, Wrote};
use std::cell::RefCell;
use std::sync::Arc;

const AT: &str = "2026-12-23T01:00:00.000Z";
const PAGE: &str = "human:0011223344556677";
const P: &str = "dfp_plum";

fn body() -> Value {
    json!({ "type": TRY, "project": P })
}

/// The programs a find has; every other one is not there.
fn has(names: &'static [&'static str]) -> impl Fn(&str) -> Option<PathBuf> {
    move |n| names.contains(&n).then(|| Path::new("/opt/x").join(n))
}

fn db(dir: &Path) -> Arc<FlowDb> {
    let db = crate::dev_flow::open_at(&dir.join(aib_store::flow::FLOW_FILE)).unwrap();
    let p = NewProject {
        id: P.to_owned(),
        name: "Plum".to_owned(),
        station: "team".to_owned(),
        budget_milli: None,
        ruleset: "builtin:general".to_owned(),
        created_at: AT.to_owned(),
    };
    let req = Request {
        who: PAGE.to_owned(),
        req_key: "p".to_owned(),
        body_sha: "p".to_owned(),
        answer: "{}".to_owned(),
        at: AT.to_owned(),
    };
    db.create_project(p, req).unwrap();
    db
}

/// A command is read where one is written, and a name in a sentence is none.
#[test]
fn what_is_tried_is_the_command_the_tests_name() {
    let f = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let says = |t: &str| wanted(&f(&["Cargo.toml"]), None, &[t]);
    for (text, programs) in [
        ("在資料夾跑 node --test,全部通過", &["node"][..]),
        ("`node --test tests/a.mjs`全綠", &["node"]),
        ("跑npm test全過", &["npm"]),
        ("npm run test:unit, 再 npx vitest", &["npm", "npx"]),
        ("pnpm test; yarn jest", &["pnpm", "yarn"]),
        ("跑 cargo test 全過", &["cargo"]),
        ("python3 -m pytest 或 python run.py", &["python3", "pytest"]),
        ("用pytest跑,再 node --test", &["pytest", "node"]),
    ] {
        let w = says(text);
        assert_eq!(w.programs, programs, "reason: command_not_read {text}");
        assert!(w.known);
    }
    // no command of a test: what the folder says stands
    for text in [
        "不用裝 Python 也能開",
        "不用裝 python 也能開",
        "npm install 之後打開網頁看",
        "有 node 就能開",
        "node server.js 開起來看",
        "cargos excargo",
    ] {
        assert_eq!(says(text).programs, ["cargo"], "reason: a_word_run {text}");
    }
    let folder = |files: &[&str], test| wanted(&f(files), test, &["打開來看"]).programs;
    assert_eq!(
        folder(&["package.json"], Some("node --test tests")),
        ["node"]
    );
    assert_eq!(folder(&["package.json"], Some("vitest run")), ["npm"]);
    assert_eq!(
        folder(&["pyproject.toml", "Cargo.toml"], None),
        ["cargo", "pytest"]
    );
    // nothing says so: node, which a work seat would have to use, and it is told so
    for files in [&[][..], &["go.mod"], &["package.json"], &["Makefile"]] {
        let w = wanted(&f(files), None, &["make test 全過"]);
        assert_eq!(
            (w.programs, w.known),
            (vec!["node"], false),
            "reason: guessed {files:?}"
        );
    }
}

/// Every system has an answer of its own, and none is taken for tried where nothing can be.
#[test]
fn every_system_says_what_sandbox_it_has() {
    let all = has(&["bwrap", "socat", "/usr/bin/sandbox-exec"]);
    assert_eq!(
        fence("macos", &all),
        Ok(Fence::Mac("/usr/bin/sandbox-exec".into()))
    );
    assert_eq!(
        fence("linux", &all),
        Ok(Fence::Linux("/opt/x/bwrap".into()))
    );
    assert_eq!(fence("linux", &has(&["bwrap"])), Err(TOOLS_MISSING));
    assert_eq!(fence("linux", &has(&["socat"])), Err(TOOLS_MISSING));
    assert_eq!(fence("macos", &has(&[])), Err(NO_SANDBOX));
    assert_eq!(fence("windows", &all), Err(NOT_ON_WINDOWS));
    assert_eq!(fence("freebsd", &all), Err(NO_SANDBOX));
}

#[test]
fn a_program_that_does_not_start_is_said_with_its_code() {
    let node = Path::new("/usr/bin/node");
    let home = Some(Path::new("/home/me"));
    let ran = RefCell::new(Vec::new());
    let ends = |open: Ran, denied: Ran| {
        ran.borrow_mut().clear();
        let ran = &ran;
        move |_: &Path, o: Out| {
            ran.borrow_mut().push(o);
            match o {
                Out::Open => open,
                Out::Denied => denied,
            }
        }
    };
    let ok = Ok(0);
    assert_eq!(
        judged(Some(node), home, true, &ends(ok, ok)),
        (STARTS, None)
    );
    assert_eq!(*ran.borrow(), [Out::Open, Out::Denied]);
    assert_eq!(
        judged(Some(node), home, true, &ends(ok, Ok(134))),
        (MAY_NOT_START, Some(134)),
        "reason: its_own_output_not_tried"
    );
    assert_eq!(
        judged(Some(node), home, false, &ends(ok, Ok(134))),
        (STARTS, None),
        "reason: tried_where_no_output_is_denied"
    );
    assert_eq!(
        judged(Some(node), home, true, &ends(Ok(134), ok)),
        (NO_START, Some(134))
    );
    // not ended in time, or not run at all: not known, never told as one that does not start
    for why in [TOO_SLOW, NOT_TRIED] {
        for (open, denied) in [(Err(why), ok), (ok, Err(why))] {
            assert_eq!(
                judged(Some(node), home, true, &ends(open, denied)),
                (why, None),
                "reason: told_as_not_starting"
            );
        }
    }
    assert_eq!(
        judged(None, home, true, &ends(ok, ok)),
        (NOT_FOUND, None),
        "reason: one_not_there"
    );
    let own = Path::new("/home/me/.nvm/node");
    assert_eq!(
        judged(Some(own), home, true, &ends(ok, ok)),
        (IN_HOME, None)
    );
    assert!(ran.borrow().is_empty(), "reason: run_from_home");
}

/// One that starts is enough for a green run, and so is asked for; none, or a project that does
/// not say what its tests are run with, is told first.
#[test]
fn it_goes_on_unasked_only_when_a_test_can_run() {
    for said in [
        NO_START,
        MAY_NOT_START,
        NOT_FOUND,
        NOT_ALLOWED,
        IN_HOME,
        TOO_SLOW,
        NOT_TRIED,
    ] {
        let v = answer_of(None, true, &[("cargo", said, Some(134))]);
        assert_eq!(v["go"], false, "reason: went_on {said}");
        assert_eq!(
            v["tools"][0],
            json!({ "tool": "cargo", "said": said, "exit": 134 })
        );
        let v = answer_of(None, true, &[("cargo", said, None), ("node", STARTS, None)]);
        assert_eq!(v["go"], true, "reason: one_that_starts_is_enough {said}");
    }
    let v = answer_of(None, false, &[("node", STARTS, None)]);
    assert_eq!((&v["go"], &v["known"]), (&json!(false), &json!(false)));
    let v = answer_of(Some(NOT_ON_WINDOWS), true, &[("node", STARTS, None)]);
    assert_eq!(v["go"], false);
    assert_eq!(
        answer_of(Some(NOT_ON_WINDOWS), true, &[]),
        json!({ "go": false, "known": true, "sandbox": "sandbox_not_on_windows", "tools": [] })
    );
}

/// The rules are a work seat's own: what its settings read-deny is denied here, whatever they are,
/// after the read of everything else and never undone.
#[test]
fn the_rules_deny_what_a_work_seat_is_denied() {
    let denied = read_denied(&aib_seatopen::work_settings(Some(501)));
    assert_eq!(denied, ["/var/folders", "/private/tmp/claude-501"]);
    assert!(output_denied(&denied));
    assert!(!output_denied(&read_denied(&aib_seatopen::work_settings(
        None
    ))));
    assert!(read_denied("{}").is_empty() && read_denied("no").is_empty());
    let room = "/private/tmp/aib-try-1";
    let r = mac_rules(room, &denied).unwrap();
    let all = r.find("(allow file-read*)").unwrap();
    for d in &denied {
        let at = r.find(&format!("(deny file-read* (subpath \"{d}\"))"));
        assert!(at.unwrap() > all, "reason: read_after_all {d}");
    }
    assert_eq!(
        r.matches("(allow file-read*").count(),
        1,
        "reason: opened_again"
    );
    assert!(r.contains(&format!("(allow file-write* (subpath \"{room}\")")));
    assert!(r.starts_with("(version 1)\n(deny default)\n") && !r.contains("network"));
    let flat = r.split('"').step_by(2).collect::<String>();
    assert_eq!(flat.matches('(').count(), flat.matches(')').count());
    for bad in ["/a\"b", "/a\\b", "/a\nb", ""] {
        assert_eq!(mac_rules(bad, &denied), None, "reason: ends_its_string");
        assert_eq!(mac_rules(room, &[bad.to_owned()]), None);
    }
}

#[test]
fn a_run_is_behind_the_fence() {
    let room = tempfile::tempdir().unwrap();
    let hide = room.path().join("denied");
    std::fs::create_dir(&hide).unwrap();
    let denied = ["/not/there".to_owned(), hide.to_string_lossy().into_owned()];
    let line = |f: &Fence| -> Vec<String> {
        argv(
            f,
            Path::new("/usr/bin/node"),
            &["--version"],
            room.path(),
            &denied,
        )
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect()
    };
    let r = room.path().to_string_lossy().into_owned();
    let mac = line(&Fence::Mac("/usr/bin/sandbox-exec".into()));
    let rules = room.path().join(RULES).to_string_lossy().into_owned();
    assert_eq!(
        mac,
        [
            "/usr/bin/sandbox-exec",
            "-f",
            &rules,
            "/usr/bin/node",
            "--version"
        ]
    );
    let l = line(&Fence::Linux("/usr/bin/bwrap".into()));
    let at = |w: &str| l.iter().position(|a| a == w);
    assert_eq!(l[0], "/usr/bin/bwrap");
    assert!(at("--unshare-all") < at("--") && at("--die-with-parent") < at("--"));
    assert_eq!(
        l[at("--ro-bind").unwrap()..][..3],
        ["--ro-bind", "/", "/"],
        "reason: writes_outside"
    );
    // a folder that is not there cannot be hidden: bwrap would refuse the whole run
    assert!(!l.contains(&"/not/there".to_owned()));
    let hid = at("--tmpfs").unwrap();
    assert_eq!(l[hid + 1], denied[1]);
    assert_eq!(l[at("--bind").unwrap()..][..3], ["--bind", &r, &r]);
    assert_eq!(l[at("--").unwrap()..], ["--", "/usr/bin/node", "--version"]);
}

/// How a run ended is told as a shell tells it, and one that does not end is ended.
#[cfg(unix)]
#[test]
fn a_runs_end_is_read_as_a_shell_reads_it() {
    let d = tempfile::tempdir().unwrap();
    let sh = |words: &str| {
        let line: Vec<OsString> = ["/bin/sh", "-c", words].iter().map(Into::into).collect();
        run_line(&line, d.path(), &d.path().join("out"))
    };
    assert_eq!(sh("exit 0"), Ok(0));
    assert_eq!(sh("exit 13"), Ok(13));
    assert_eq!(sh("kill -ABRT $$"), Ok(134));
    assert_eq!(sh("printf said; printf err >&2"), Ok(0));
    assert_eq!(
        std::fs::read_to_string(d.path().join("out")).unwrap(),
        "saiderr"
    );
    // nothing of aibd's own environment but where programs and the home are
    assert_eq!(
        sh("test -z \"$CARGO_MANIFEST_DIR\" && test -n \"$PATH\""),
        Ok(0)
    );
    let none = run_line(&["/not/there".into()], d.path(), &d.path().join("out"));
    assert_eq!(none, Err(NOT_TRIED));
}

/// A name outside the home folder that leads into it is one inside it.
#[cfg(unix)]
#[test]
fn a_program_a_link_leads_home_to_is_not_run() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path().canonicalize().unwrap();
    let (home, bin) = (top.join("home"), top.join("bin"));
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(home.join("node"), "").unwrap();
    std::os::unix::fs::symlink(home.join("node"), bin.join("node")).unwrap();
    let ran = RefCell::new(0);
    let run = |_: &Path, _: Out| {
        *ran.borrow_mut() += 1;
        Ok(0)
    };
    let got = judged(Some(&bin.join("node")), Some(&home), false, &run);
    assert_eq!(
        (got.0, *ran.borrow()),
        (IN_HOME, 0),
        "reason: run_from_home"
    );
}

/// A trial's folder is made new, read by this account alone, and gone after.
#[cfg(unix)]
#[test]
fn a_trials_folder_goes_with_it() {
    use std::os::unix::fs::PermissionsExt;
    let room = Room::new().unwrap();
    let p = room.0.clone();
    let mode = std::fs::metadata(&p).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(p.join(OPEN_DIR).is_dir() && p.join(DENIED_DIR).is_dir());
    drop(room);
    assert!(!p.exists(), "reason: left_behind");
}

#[test]
fn a_work_seat_may_run_node_and_no_other_of_them() {
    assert!(allowed("node"));
    for p in [
        "npm", "npx", "pnpm", "yarn", "cargo", "python3", "pytest", "nod",
    ] {
        assert!(!allowed(p), "reason: said_to_run {p}");
    }
}

#[test]
fn the_plugin_off_runs_nothing_and_the_project_says_what_is_tried() {
    let d = tempfile::tempdir().unwrap();
    let db = db(d.path());
    let tried = RefCell::new(Vec::new());
    let try_them = |f: &Fence, p: &[&'static str]| {
        tried.borrow_mut().push((f.clone(), p.to_vec()));
        p.iter().map(|x| (*x, STARTS, None)).collect::<Vec<_>>()
    };
    let find = has(&["bwrap", "socat"]);
    let ask = |on: bool, os: &str, b: &Value| answer(on, Ok(db.clone()), os, b, &find, &try_them);
    let off = ask(false, "linux", &body()).unwrap_err();
    assert_eq!(off.code, "plugin_off");
    let win = ask(true, "windows", &body()).unwrap().1;
    assert_eq!(win["sandbox"], NOT_ON_WINDOWS);
    let gone = ask(
        true,
        "linux",
        &json!({ "type": TRY, "project": "dfp_none" }),
    );
    assert_eq!(gone.unwrap_err().status, StatusCode::NOT_FOUND);
    let more = json!({ "type": TRY, "project": P, "program": "/bin/sh" });
    assert_eq!(
        ask(true, "linux", &more).unwrap_err().code,
        "unknown_field",
        "reason: a_program_of_the_callers"
    );
    assert!(tried.borrow().is_empty(), "reason: ran_all_the_same");

    let empty = ask(true, "linux", &body()).unwrap().1;
    assert_eq!(
        (&empty["go"], &empty["known"]),
        (&json!(false), &json!(false))
    );
    let item = |id: &str, how_to_test: &str| NewItem {
        id: id.to_owned(),
        project: P.to_owned(),
        parent: None,
        name: "加法".to_owned(),
        how_to_test: how_to_test.to_owned(),
        est_min: None,
    };
    let key = |k: &str| ReqKey {
        who: PAGE.to_owned(),
        req_key: k.to_owned(),
        body_sha: k.to_owned(),
        at: AT.to_owned(),
    };
    let kept = crate::dev_flow_api::kept;
    for (id, how) in [("dfi_1", "cargo test 全過"), ("dfi_2", "打開來看")] {
        let made = db.add_item(item(id, how), key(id), kept, |i| i.id.clone());
        assert!(matches!(made, Ok(Wrote::New(_))));
    }
    ask(true, "linux", &body()).unwrap();
    let folder = d.path().join("work");
    std::fs::create_dir(&folder).unwrap();
    let package = r#"{"scripts":{"test":"node --test"}}"#;
    std::fs::write(folder.join("package.json"), package).unwrap();
    let row = FolderRow {
        id: "dff_1".to_owned(),
        project: P.to_owned(),
        folder: folder.to_string_lossy().into_owned(),
        owner: "seat_a".to_owned(),
        by: PAGE.to_owned(),
        at: AT.to_owned(),
        left: "[]".to_owned(),
    };
    let now = db.folder_moment(P).unwrap();
    assert!(db.folder_put(row, None, &now).unwrap());
    let v = ask(true, "linux", &body()).unwrap().1;
    // put aside, what it says is nobody's work: the folder's own word stands
    let aside = DeferAct {
        id: "dfx_1".to_owned(),
        item: "dfi_1".to_owned(),
        reason: None,
        at: DeferAt::Tree(db.project(P).unwrap().unwrap().tree_rev),
        who: PAGE.to_owned(),
        close: Vec::new(),
        runs: Vec::new(),
    };
    let put = db.defer_item(aside, key("x"), kept, |_| String::new(), |_| Vec::new());
    assert!(matches!(put, Ok(Wrote::New(_))));
    ask(true, "linux", &body()).unwrap();
    let asked: Vec<Vec<&str>> = tried.borrow().iter().map(|t| t.1.clone()).collect();
    assert_eq!(
        asked,
        [vec!["node"], vec!["cargo"], vec!["cargo"], vec!["node"]],
        "reason: not_what_the_project_names"
    );
    // no path of this machine in the answer
    assert!(!v.to_string().contains('/'), "reason: a_path_said");
}
