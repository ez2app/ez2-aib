//! What comes out: the command and its events, a project's files that a test changed, and rounds
//! that went wrong half way.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Event, Level, Opts, Project, Row, Runner};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const HEAD: &str = "import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs';
import path from 'node:path'; import cp from 'node:child_process';
const R = import.meta.dirname; const j = (...a) => path.join(R, ...a);
";

struct Bench {
    dir: tempfile::TempDir,
}

impl Bench {
    fn new() -> Self {
        let b = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        b.put("data.txt", "one\n");
        b.put("src/a.txt", "a\n");
        b.git(&["init", "-q"]);
        b
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("p")
    }

    fn state(&self) -> PathBuf {
        self.dir.path().join("s")
    }

    fn put(&self, f: &str, text: &str) {
        let p = self.root().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn text(&self, f: &str) -> String {
        std::fs::read_to_string(self.root().join(f)).unwrap()
    }

    fn git(&self, args: &[&str]) {
        let o = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    fn case(&self, f: &str, body: &str) {
        self.put(f, &format!("{HEAD}test('x', async () => {{ {body} }});\n"));
    }

    /// Everything committed, then this file run.
    fn run(&self, f: &str) -> Row {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
        self.go(f, Runner::Node)
    }

    fn go(&self, f: &str, how: Runner) -> Row {
        self.go_in(f, how, &self.state())
    }

    fn go_in(&self, f: &str, how: Runner, state: &Path) -> Row {
        let mut p = Project::open(&self.root(), state).unwrap();
        let i = p.item(f, how).unwrap();
        p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap()
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-test"));
        c.args(args)
            .current_dir(self.root())
            .env("EZ2_AIB_STATE_ROOT", self.state());
        c
    }

    /// The exit and the lines of `--json`.
    fn json(&self, args: &[&str]) -> (i32, Vec<Value>) {
        let o = self.cmd(args).arg("--json").output().unwrap();
        let text = String::from_utf8(o.stdout).unwrap();
        let lines = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (o.status.code().unwrap(), lines)
    }
}

fn first_said(r: &Row) -> &str {
    r.fails[0].message.as_deref().unwrap()
}

// ── the project's own files ──

#[test]
fn a_file_the_test_changed_is_left_and_its_first_bytes_are_kept() {
    for (body, left) in [
        ("fs.writeFileSync(j('data.txt'), 'two'); fs.appendFileSync(j('data.txt'), '!');", Some("two!")),
        ("await fs.promises.writeFile(j('data.txt'), 'two');", Some("two")),
        ("await new Promise((r) => fs.writeFile(j('data.txt'), 'two', r));", Some("two")),
        ("await new Promise((r) => fs.createWriteStream(j('data.txt')).end('two').on('close', r));", Some("two")),
        ("const h = await fs.promises.open(j('data.txt'), 'w'); await h.writeFile('two'); await h.close();", Some("two")),
        ("fs.unlinkSync(j('data.txt'));", None),
        ("fs.truncateSync(j('data.txt'), 1);", Some("o")),
        ("fs.copyFileSync(j('src/a.txt'), j('data.txt'));", Some("a\n")),
        ("fs.writeFileSync(j('new'), 'two'); fs.renameSync(j('new'), j('data.txt'));", Some("two")),
        // what another program wrote after it may be anybody's
        ("fs.writeFileSync(j('data.txt'), ''); cp.execFileSync('git', ['config', '-f', 'data.txt', 'a.b', 'c'], { cwd: R });", Some("[a]\n\tb = c\n")),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("data.txt", "one, and my own work\n"); // not in git: nothing else has it
        let r = b.run("t.test.mjs");
        assert_eq!((r.state.as_str(), r.why.as_str()), ("miss", "changed-project"), "{body}");
        let is = std::fs::read_to_string(b.root().join("data.txt")).ok();
        assert_eq!(is.as_deref(), left, "{body}: left as the test left it");
        let aside = first_said(&r).rsplit(" is in ").next().unwrap();
        assert_eq!(std::fs::read_to_string(aside).unwrap(), "one, and my own work\n", "{body}");
    }
}

/// Node removes a folder file by file, or in one go we only see the start of.
#[test]
fn a_folder_it_removed_is_no_green() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.rmSync(j('src'), { recursive: true });");
    let r = b.run("t.test.mjs");
    assert!(
        ["changed-project", "tree-changed"].contains(&r.why.as_str()),
        "{}",
        r.why
    );
}

#[test]
fn a_change_nobody_saw_made_is_no_green() {
    for (body, how) in [
        (
            "cp.execFileSync(process.execPath, ['-e', 'fs.writeFileSync(`data.txt`, `z`)'], { cwd: R, env: {} });",
            Runner::Node,
        ),
        (
            "fs.writeFileSync(j('data.txt'), 'two');",
            Runner::Command(vec!["node".into(), "{file}".into()]),
        ),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("data.txt", "half done\n"); // already not as committed: its bytes are compared too
        let r = b.go("t.test.mjs", how);
        assert_eq!(
            (r.state.as_str(), r.why.as_str()),
            ("norun", "tree-changed"),
            "{body}"
        );
        assert!(!r.cannot.is_empty(), "{body}");
    }
}

/// Wait until it is so, and fail when it never is.
fn until(is: &dyn Fn() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !is() {
        assert!(std::time::Instant::now() < end, "it never came");
        #[allow(clippy::disallowed_methods)] // a test waits for a program
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

/// A round killed in the middle: its test had changed a file. The next round touches nothing of the
/// project, keeps the first bytes and says so once; not while that test still runs.
#[test]
fn a_round_that_was_killed_loses_nobodys_work() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "fs.writeFileSync(j('data.txt'), 'BROKEN'); fs.writeFileSync(j('there'), '');
        while (!fs.existsSync(j('go'))) await new Promise((r) => setTimeout(r, 20)); fs.writeFileSync(j('data.txt'), 'AGAIN');",
    );
    b.git(&["add", "-A"]);
    b.git(&["commit", "-q", "-m", "c"]);
    b.put("data.txt", "MY WORK");
    let traces = || {
        walk(&b.state())
            .into_iter()
            .filter(|p| p.ends_with("trace.jsonl"))
            .count()
    };
    let open = || Project::open(&b.root(), &b.state().join("aib2-test")).unwrap();
    let mut c = b.cmd(&["run", "t.test.mjs"]).spawn().unwrap();
    until(&|| b.root().join("there").exists());
    c.kill().unwrap(); // our own child, by its handle
    c.wait().unwrap();
    assert!(open().notes().is_empty(), "its test still runs");
    assert_eq!(traces(), 1, "what it kept is still needed");

    b.put("go", "");
    until(&|| b.text("data.txt") == "AGAIN");
    // the person goes on, and that is nobody else's to touch
    b.put("data.txt", "MORE OF MY WORK");
    let notes = std::cell::RefCell::new(Vec::new());
    until(&|| {
        notes.borrow_mut().extend(open().notes().to_vec());
        traces() == 0
    });
    assert_eq!(b.text("data.txt"), "MORE OF MY WORK");
    let notes = notes.into_inner();
    assert_eq!(notes.len(), 1, "said once: {notes:?}");
    let aside = notes[0].rsplit(" is in ").next().unwrap();
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "MY WORK");
    let mut p = open();
    let i = p.item("t.test.mjs", Runner::Node).unwrap();
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "interrupted");
}

/// Killed before its Node wrote a line: the folder that Node will keep the first bytes in stays.
#[test]
fn a_round_killed_at_its_very_start_keeps_its_folder() {
    let b = Bench::new();
    drop(Project::open(&b.root(), &b.state().join("aib2-test")).unwrap());
    let go = walk_dirs(&b.state().join("aib2-test"))[0].join("go/1-1");
    std::fs::create_dir_all(&go).unwrap();
    for text in ["", "{\"e\":\"begin\",\"pid\":1}\n{\"e\":\"end\",\"pid\":1}\n{\"e\":\"child\",\"pid\":1,\"of\":2}\n"] {
        std::fs::write(go.join("lock"), "").unwrap();
        std::fs::write(go.join("trace.jsonl"), text).unwrap();
        drop(Project::open(&b.root(), &b.state().join("aib2-test")).unwrap());
        assert!(go.exists(), "{text}");
    }
}

fn walk_dirs(d: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(d).unwrap();
    all.map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect()
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p))
        } else {
            out.push(p)
        }
    }
    out
}

// ── is it an answer at all ──

#[test]
fn a_file_with_nothing_run_is_no_green() {
    for (text, state, why) in [
        ("", "norun", "nothing-ran"),
        ("import 'node:test';\n", "norun", "nothing-ran"),
        ("import test from 'node:test'; test('x', () => { throw 1 }); process.exit(0);\n", "norun", "nothing-ran"),
        ("import test from 'node:test'; test.skip('x', () => {});\n", "norun", "nothing-ran"),
        ("let a = ;\n// node:test", "miss", "failed"),
        ("if (1 + 1 !== 2) throw 1; // a plain script\n", "bit", ""),
        ("import test from 'node:test'; test('x', () => { throw 1 }); setInterval(() => {}, 9);\n", "miss", "timed-out"),
    ] {
        let b = Bench::new();
        b.put("t.test.mjs", text);
        let mut p = Project::open(&b.root(), &b.state()).unwrap();
        let i = p.item("t.test.mjs", Runner::Node).unwrap();
        let opts = Opts {
            timeout: std::time::Duration::from_secs(3),
            ..Opts::new(Level::Dev)
        };
        let r = p.run_one(&i, &opts, &mut |_| {}).unwrap();
        assert_eq!((r.state.as_str(), r.why.as_str()), (state, why), "{text}");
        assert!(!p.why(&i, Level::Dev).unwrap().reuse, "{text}");
    }
}

#[test]
fn a_secret_of_the_settings_does_not_get_out() {
    let b = Bench::new();
    b.case("t.test.mjs", "console.log(process.env.MY_TOKEN); assert.deepEqual({ a: process.env.MY_TOKEN }, { a: 1 });");
    let o = b
        .cmd(&["run", "--json"])
        .env("MY_TOKEN", "hunter2hunter2")
        .output()
        .unwrap();
    let said = String::from_utf8(o.stdout).unwrap();
    assert!(said.contains("[MY_TOKEN]"), "{said}");
    assert!(!said.contains("hunter2"), "{said}");
    for f in walk(&b.state()) {
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).into_owned();
        assert!(!text.contains("hunter2"), "{}", f.display());
    }
}

// ── the command ──

#[test]
fn the_command_says_what_the_readme_says() {
    let b = Bench::new();
    b.case("a.test.mjs", "fs.readFileSync(j('data.txt'));");
    b.case("b.test.mjs", "assert.equal(1, 2);");
    let (exit, items) = b.json(&["list"]);
    assert_eq!((exit, items.len()), (0, 2));
    assert_eq!(
        (&items[0]["v"], &items[0]["kind"], &items[0]["file"]),
        (&1.into(), &"item".into(), &"a.test.mjs".into())
    );
    let (exit, said) = b.json(&["run"]);
    assert_eq!(exit, 1);
    let states: Vec<&str> = said.iter().filter_map(|l| l["state"].as_str()).collect();
    assert_eq!(states, ["wait", "run", "bit", "wait", "run", "miss"]);
    let red = &said[5];
    assert_eq!(
        (&red["fails"][0]["expected"], &red["fails"][0]["actual"]),
        (&"2".into(), &"1".into())
    );
    let sum = said.last().unwrap();
    assert_eq!(
        (
            &sum["kind"],
            &sum["total"],
            &sum["bit"],
            &sum["miss"],
            &sum["exit"]
        ),
        (
            &"summary".into(),
            &2.into(),
            &1.into(),
            &1.into(),
            &1.into()
        )
    );
    assert_eq!(sum["release_ok"], false);
    let (exit, why) = b.json(&["why"]);
    assert_eq!(
        (exit, &why[0]["state"], &why[1]["why"]),
        (0, &"reused".into(), &"last-not-green".into())
    );
    assert!(why[0]["at"].is_string());
}

#[test]
fn ids_give_the_order_and_a_strange_one_is_refused() {
    let b = Bench::new();
    b.case("a.test.mjs", "");
    b.case("b.test.mjs", "");
    let (_, items) = b.json(&["list"]);
    let ids = b.dir.path().join("ids");
    let id = |n: usize| items[n]["id"].as_str().unwrap();
    std::fs::write(&ids, format!("{}\n{}\n", id(1), id(0))).unwrap();
    let (exit, said) = b.json(&["run", "--ids", ids.to_str().unwrap()]);
    let done: Vec<&str> = said
        .iter()
        .filter(|l| l["state"] == "bit")
        .filter_map(|l| l["file"].as_str())
        .collect();
    assert_eq!((exit, done), (0, vec!["b.test.mjs", "a.test.mjs"]));
    std::fs::write(&ids, "nope\n").unwrap();
    assert_eq!(b.json(&["run", "--ids", ids.to_str().unwrap()]).0, 2);
}

#[test]
fn wrong_use_is_2_and_an_unknown_level_reuses_nothing() {
    let b = Bench::new();
    assert_eq!(b.json(&["run"]).0, 2, "no test");
    b.case("a.test.mjs", "");
    for args in [
        &["go"][..],
        &["run", "--nope"],
        &["run", "--timeout", "0"],
        &["run", "none.test.mjs"],
        &["run", "../x.test.mjs"],
    ] {
        assert_eq!(b.json(args).0, 2, "{args:?}");
    }
    assert_eq!(b.json(&["run"]).0, 0);
    let (_, said) = b.json(&["run", "--level", "production"]);
    assert_eq!(
        (&said[0]["why"], &said.last().unwrap()["release_ok"]),
        (&"release".into(), &true.into())
    );
}

/// The record cannot be written: the answers are still given, all of them, and the exit says it.
#[test]
fn a_record_that_cannot_be_written_loses_no_answer() {
    let b = Bench::new();
    b.case("a.test.mjs", "assert.equal(1, 2);");
    b.case("b.test.mjs", "");
    b.json(&["why"]);
    let ledger = walk(&b.state())
        .into_iter()
        .find(|p| p.ends_with("salt"))
        .unwrap()
        .with_file_name("dev.jsonl");
    std::fs::create_dir(&ledger).unwrap(); // a folder where the file should be
    let (exit, said) = b.json(&["run"]);
    let last = |f: &str| {
        let mut all = said.iter().filter(|l| l["file"] == f);
        all.next_back().unwrap()["state"].clone()
    };
    assert_eq!(
        (exit, last("a.test.mjs"), last("b.test.mjs")),
        (3, "miss".into(), "bit".into())
    );
    assert_eq!(said.last().unwrap()["exit"], 3);
}

#[test]
fn from_a_folder_inside_the_project_it_is_the_same_project() {
    let b = Bench::new();
    b.case("a.test.mjs", "");
    let o = b
        .cmd(&["run", "--json", "../a.test.mjs"])
        .current_dir(b.root().join("src"))
        .output()
        .unwrap();
    let said = String::from_utf8(o.stdout).unwrap();
    assert!(
        said.contains("\"file\":\"a.test.mjs\""),
        "{said}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(b.json(&["why"]).1[0]["state"] == "reused");
}

#[test]
fn what_is_missing_here_is_said_and_is_no_green() {
    let b = Bench::new();
    b.put(
        "a.test.mjs",
        &format!("// aib: needs tool:no-such-program\n{HEAD}test('x', () => {{}});\n"),
    );
    let (exit, said) = b.json(&["run"]);
    assert_eq!(
        (exit, &said[1]["state"], &said[1]["why"]),
        (4, &"norun".into(), &"not-here".into())
    );
}

#[test]
fn a_red_of_another_round_counts() {
    let b = Bench::new();
    b.case("a.test.mjs", "assert.ok(!fs.existsSync(j('../red')));");
    let mut one = Project::open(&b.root(), &b.state()).unwrap();
    let i = one.item("a.test.mjs", Runner::Node).unwrap();
    let opts = Opts::new(Level::Dev);
    one.run_one(&i, &opts, &mut |_| {}).unwrap();
    assert!(one.why(&i, Level::Dev).unwrap().reuse);
    std::fs::write(b.dir.path().join("red"), "").unwrap();
    assert_eq!(b.go("a.test.mjs", Runner::Node).state, "miss");
    std::fs::remove_file(b.dir.path().join("red")).unwrap();
    assert_eq!(one.why(&i, Level::Dev).unwrap().why, "last-not-green");
}

/// With the recorder in it a test sees what it sees without: at both levels these pass.
#[test]
fn a_test_does_not_see_the_recorder() {
    for body in [
        "try { fs.readFileSync('/nope'); } catch (e) { assert.doesNotMatch(e.stack, /record-/); assert.match(e.stack, /t\\.test\\.mjs/); }",
        "let e; const deep = (n) => (n ? deep(n - 1) : fs.readFileSync('/nope')); try { deep(5); } catch (x) { e = x; } assert.equal(e.stack.split('\\n').filter((l) => l.includes('deep')).length, 6);",
        "try { require('./nope.cjs'); } catch (e) { assert.doesNotMatch(e.stack, /record-/); }",
        "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); assert.match(util.inspect(fs.statSync(p)), /mtimeMs: \\d/); fs.rmdirSync(p);",
        "/a(b)/.exec('ab'); fs.existsSync('x/../y'); assert.equal(RegExp.$1, 'b');",
        "const f = new Intl.DateTimeFormat('en', { timeZone: 'UTC' }); assert.equal(f.format, f.format); assert.equal(f.format(new Date(0)), '1/1/1970');",
        "const s = fs.createReadStream(j('data.txt')); assert.equal(s.constructor, fs.ReadStream); assert.equal(s.listenerCount('close'), 0); s.destroy();",
        "const net = await import('node:net'); const s = net.createServer(); s.listen(0); assert.equal(s.listenerCount('listening'), 0); await new Promise((r) => s.once('listening', r)); s.close();",
        "assert.equal(Object.hasOwn(process, 'emit'), false); assert.deepEqual(Object.getOwnPropertySymbols(globalThis).filter((s) => /aib/.test(String(s))), []);",
        "delete Error.stackTraceLimit; performance.now(); assert.equal(Object.hasOwn(Error, 'stackTraceLimit'), false);",
    ] {
        let b = Bench::new();
        b.case(
            "t.test.mjs",
            &format!("const util = await import('node:util'); const os = await import('node:os'); const {{ createRequire }} = await import('node:module'); const require = createRequire(import.meta.url); {body}"),
        );
        for level in [Level::Dev, Level::Release] {
            let mut p = Project::open(&b.root(), &b.state().join("aib2-test")).unwrap();
            let i = p.item("t.test.mjs", Runner::Node).unwrap();
            let r = p.run_one(&i, &Opts::new(level), &mut |_| {}).unwrap();
            assert_eq!(r.state, "bit", "{level:?} {body}: {:?}", r.fails);
        }
    }
}

// ── a fourth look (2026-12-22): what is said, and what is kept ──

/// One that stays open sees what somebody at work changed since it last looked.
#[test]
fn asked_twice_it_looks_twice() {
    let b = Bench::new();
    b.case(
        "a.test.mjs",
        "assert.equal(fs.readFileSync(j('data.txt'), 'utf8'), 'one\\n');",
    );
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let opts = Opts::new(Level::Dev);
    assert_eq!(p.run_one(&i, &opts, &mut |_| {}).unwrap().state, "bit");
    assert!(p.why(&i, Level::Dev).unwrap().reuse);
    b.put("data.txt", "two\n");
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "file-changed");
    b.put("data.txt", "one\n");
    assert!(p.why(&i, Level::Dev).unwrap().reuse);
    b.put("data.txt", "two\n");
    assert_eq!(p.run_one(&i, &opts, &mut |_| {}).unwrap().state, "miss");
}

#[test]
fn a_red_release_takes_the_green_away() {
    let b = Bench::new();
    // red only where no recorder is in it
    b.case("a.test.mjs", "assert.ok(process.env.AIB_TEST_TRACE);");
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let dev = Opts::new(Level::Dev);
    p.run_one(&i, &dev, &mut |_| {}).unwrap();
    assert!(p.why(&i, Level::Dev).unwrap().reuse);
    let r = p
        .run_one(&i, &Opts::new(Level::Release), &mut |_| {})
        .unwrap();
    assert_eq!(r.state, "miss");
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "last-not-green");
    assert_eq!(p.run_one(&i, &dev, &mut |_| {}).unwrap().state, "bit");
    // green after it, and nothing changed in between: now this, now that
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "unstable");
    b.put("src/a.txt", "b\n");
    assert_eq!(p.run_one(&i, &dev, &mut |_| {}).unwrap().state, "bit");
    assert!(p.why(&i, Level::Dev).unwrap().reuse, "another project");
}

/// It ran, and it was no green: what stood before does not stand any more.
#[test]
fn a_run_that_was_no_green_takes_the_green_away() {
    let b = Bench::new();
    b.put(
        "a.test.mjs",
        &format!("{HEAD}if (!fs.existsSync(j('../stop'))) test('x', () => {{}});\n"),
    );
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let mut opts = Opts::new(Level::Dev);
    assert_eq!(p.run_one(&i, &opts, &mut |_| {}).unwrap().state, "bit");
    let stop = b.dir.path().join("stop");
    std::fs::write(&stop, "").unwrap();
    opts.fresh = true;
    let r = p.run_one(&i, &opts, &mut |_| {}).unwrap();
    assert_eq!((r.state.as_str(), r.why.as_str()), ("norun", "nothing-ran"));
    std::fs::remove_file(&stop).unwrap();
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "last-not-green");
}

#[test]
fn a_file_changed_by_another_door_is_no_green() {
    for (body, why) in [
        ("const { Worker } = await import('node:worker_threads'); await new Promise((r) => new Worker(`require('fs').writeFileSync(${JSON.stringify(j('data.txt'))}, 'LOST')`, { eval: true }).on('exit', r));", "tree-changed"),
        ("(await import('node:v8')).writeHeapSnapshot(j('data.txt'));", "changed-project"),
        ("process.report.writeReport(path.relative(process.cwd(), j('data.txt')));", "changed-project"),
        ("await fs.promises.readFile(j('data.txt'), { flag: 'w+' });", "changed-project"),
        ("fs.readFileSync(j('data.txt'), { flag: 'w+' });", "changed-project"),
        ("await new Promise((r) => fs.createReadStream(j('data.txt'), { flags: 'w+' }).on('close', r).resume());", "changed-project"),
        ("fs.readFileSync(j('data.txt'), { flag: fs.constants.O_RDWR | fs.constants.O_TRUNC });", "changed-project"),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("data.txt", "MY WORK");
        let r = b.go("t.test.mjs", Runner::Node);
        assert_eq!(r.why, why, "{body}: {:?}", r.cannot);
        assert_ne!(r.state, "bit", "{body}");
    }
}

/// Everything said beside the states of a run, and the row.
fn heard(b: &Bench, f: &str) -> (Row, Vec<String>) {
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let i = p.item(f, Runner::Node).unwrap();
    let mut said = Vec::new();
    let r = p
        .run_one(&i, &Opts::new(Level::Dev), &mut |e| {
            if let Event::Note { text } = e {
                said.push(text.clone());
            }
        })
        .unwrap();
    (r, said)
}

fn in_aside(said: &str) -> String {
    std::fs::read_to_string(said.rsplit(" is in ").next().unwrap()).unwrap()
}

/// Git does not have it either, so it is kept and said; the test stays what it was.
#[test]
fn a_file_git_does_not_follow_is_kept_and_said() {
    for git in [true, false] {
        let b = Bench::new();
        b.case("t.test.mjs", "fs.writeFileSync(j('new.js'), 'LOST');");
        if git {
            b.git(&["add", "-A"]);
            b.git(&["commit", "-q", "-m", "c"]);
        } else {
            std::fs::remove_dir_all(b.root().join(".git")).unwrap();
        }
        b.put("new.js", "MY WORK");
        let (r, said) = heard(&b, "t.test.mjs");
        assert_eq!(r.state, "bit", "{r:#?}");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("new.js: "), "{said:?}");
        assert_eq!(in_aside(&said[0]), "MY WORK");
        assert_eq!(b.text("new.js"), "LOST");
        // what a test itself left there is nobody's work: nothing is said again and again
        let mut p = Project::open(&b.root(), &b.state()).unwrap();
        let i = p.item("t.test.mjs", Runner::Node).unwrap();
        b.case(
            "u.test.mjs",
            "fs.writeFileSync(j('new.js'), String(process.pid));",
        );
        drop((p.why(&i, Level::Dev), p));
        assert!(heard(&b, "u.test.mjs").1.is_empty());
        assert!(heard(&b, "u.test.mjs").1.is_empty());
        b.put("new.js", "MORE WORK");
        let said = heard(&b, "u.test.mjs").1;
        assert_eq!(in_aside(&said[0]), "MORE WORK");
    }
}

/// A name too long to be put beside the record costs nobody the only copy.
#[test]
fn a_very_long_name_is_kept_too() {
    let b = Bench::new();
    let name = "n".repeat(245);
    b.case(
        "t.test.mjs",
        "fs.writeFileSync(j('n'.repeat(245)), 'LOST');",
    );
    b.put(&name, "one");
    b.git(&["add", "-A"]);
    b.git(&["commit", "-q", "-m", "c"]);
    b.put(&name, "MY WORK");
    let r = b.go("t.test.mjs", Runner::Node);
    assert_eq!(r.why, "changed-project");
    assert_eq!(in_aside(first_said(&r)), "MY WORK");
}

/// Where nothing can be put aside, the copy the recorder made is not thrown away.
#[test]
fn what_cannot_be_put_aside_stays_where_it_was_kept() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('data.txt'), 'LOST');");
    b.git(&["add", "-A"]);
    b.git(&["commit", "-q", "-m", "c"]);
    b.put("data.txt", "MY WORK");
    drop(Project::open(&b.root(), &b.state()).unwrap());
    let own = walk_dirs(&b.state()).remove(0);
    std::fs::write(own.join("aside"), "in the way").unwrap();
    let r = b.go("t.test.mjs", Runner::Node);
    assert_eq!(r.why, "changed-project");
    assert_eq!(in_aside(first_said(&r)), "MY WORK");
    drop(Project::open(&b.root(), &b.state()).unwrap());
    assert_eq!(in_aside(first_said(&r)), "MY WORK", "nor by the next round");
}

#[cfg(unix)]
#[test]
fn a_file_reached_through_a_linked_folder_is_kept() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('lk/a.txt'), 'LOST');");
    std::os::unix::fs::symlink("src", b.root().join("lk")).unwrap();
    b.git(&["add", "-A"]);
    b.git(&["commit", "-q", "-m", "c"]);
    b.put("src/a.txt", "MY WORK");
    let r = b.go("t.test.mjs", Runner::Node);
    assert_eq!(r.why, "changed-project");
    assert_eq!(in_aside(first_said(&r)), "MY WORK");
}

#[test]
fn a_state_folder_in_the_project_is_refused_before_it_is_made() {
    let b = Bench::new();
    let at = b.root().join("deep/er");
    assert!(Project::open(&b.root(), &at).is_err());
    assert!(!b.root().join("deep").exists());
}

// ── narrowed (2026-12-22): only when the whole project is what it was ──

#[test]
fn a_change_the_test_did_not_read_makes_it_run_and_the_record_is_checked() {
    let b = Bench::new();
    b.case(
        "a.test.mjs",
        "assert.equal(fs.readFileSync(j('data.txt'), 'utf8'), 'one\\n');",
    );
    for (f, git) in [("src/a.txt", true), ("node_modules/x/index.js", false)] {
        b.put(".gitignore", "node_modules\n");
        b.put(f, "before\n");
        assert_eq!(b.json(&["run"]).0, 0);
        let (_, said) = b.json(&["run"]);
        assert_eq!(said[0]["state"], "reused", "{f}: {said:?}");
        b.put(f, "after!\n");
        let why = &b.json(&["why"]).1[0];
        assert_eq!(why["why"], "project-changed", "{f}, git {git}");
        assert_eq!(why["by_record"], true);
        let (exit, said) = b.json(&["run"]);
        assert_eq!(exit, 0);
        assert_eq!(said[0]["by_record"], true);
        assert_eq!(said[2]["forecast"], "held");
        let sum = said.last().unwrap();
        assert_eq!(
            (&sum["forecast_held"], &sum["forecast_wrong"]),
            (&1.into(), &0.into())
        );
        assert_eq!(b.json(&["run"]).1[0]["state"], "reused");
    }
}

/// What the record did not see is found out by running, and said.
#[test]
fn a_record_that_would_have_been_wrong_is_counted() {
    let b = Bench::new();
    b.case("a.test.mjs", "assert.ok(!process.env.AIB_TEST_NEVER);");
    b.json(&["run"]);
    let state = b.state();
    let ledger = walk(&state).into_iter().find(|p| p.ends_with("dev.jsonl"));
    let ledger = ledger.unwrap();
    let text = std::fs::read_to_string(&ledger).unwrap();
    // as if it had been this very file, green, that is red now
    b.case("a.test.mjs", "assert.ok(process.env.AIB_TEST_NEVER);");
    let p = Project::open(&b.root(), &state.join("aib2-test")).unwrap();
    let id = p.list(&[]).unwrap()[0].id.clone();
    let was: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    let text = text.replace(was["id"].as_str().unwrap(), &id);
    let own = |v: &Value| {
        v["seen"]["files"]["a.test.mjs"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let new = b.go_in("a.test.mjs", Runner::Node, &b.dir.path().join("other"));
    let text = text.replace(&own(&was), new.seen.files["a.test.mjs"].as_deref().unwrap());
    std::fs::write(&ledger, text).unwrap();
    let (exit, said) = b.json(&["run"]);
    assert_eq!(exit, 1);
    assert_eq!(said[0]["why"], "project-changed", "{said:?}");
    assert_eq!(said[2]["forecast"], "wrong");
    assert_eq!(said.last().unwrap()["forecast_wrong"], 1);
}

/// A green stands on what was there before it ran, not on what it left.
#[test]
fn what_the_project_was_is_asked_before_the_test_runs() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "fs.appendFileSync(j('new'), 'x'); fs.writeFileSync(j('new'), 'y');",
    );
    b.put("new", "before");
    let one = b.go("t.test.mjs", Runner::Node).whole.unwrap();
    let two = b.go("t.test.mjs", Runner::Node).whole.unwrap();
    let three = b.go("t.test.mjs", Runner::Node).whole.unwrap();
    assert_ne!(one, two, "it left something else");
    assert_eq!(two, three, "and then the same again");
}

// ── a fifth look (2026-12-22) ──

/// Whatever takes a person's file away, its first bytes are kept and it is told.
#[test]
fn whole_folders_copies_and_links_lose_nothing() {
    for body in [
        "fs.cpSync(j('src'), j('out'), { recursive: true });",
        "fs.cpSync(j('src/a.txt'), j('out/a.txt'));",
        "await fs.promises.cp(j('src'), j('out'), { recursive: true });",
        "fs.rmSync(j('out'), { recursive: true });",
        "await fs.promises.rm(j('out/a.txt'), { recursive: true });",
        "await new Promise((r) => fs.rm(j('out'), { recursive: true, force: true }, r));",
        "fs.renameSync(j('out'), j('gone')); fs.rmSync(j('gone'), { recursive: true });",
        #[cfg(unix)]
        "fs.symlinkSync('out/a.txt', j('lnk')); fs.writeFileSync(j('lnk'), 'LOST');",
        #[cfg(unix)]
        "fs.symlinkSync('out/a.txt', j('lnk')); fs.appendFileSync(j('lnk'), 'LOST');",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("out/a.txt", "MY WORK");
        let (r, said) = heard(&b, "t.test.mjs");
        assert_eq!(r.state, "bit", "{body}: {r:?}");
        assert_eq!(said.len(), 1, "{body}: {said:?}");
        assert_eq!(in_aside(&said[0]), "MY WORK", "{body}");
        // and one that git follows, with work in it that is not committed yet
        b.put("out/a.txt", "one");
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("out/a.txt", "MORE WORK");
        let _ = std::fs::remove_file(b.root().join("lnk"));
        let (r, mut said) = heard(&b, "t.test.mjs");
        assert_ne!(r.state, "bit", "{body}");
        said.extend(r.fails.iter().filter_map(|f| f.message.clone()));
        let of = said.iter().find(|t| t.contains(" is in ")).unwrap();
        assert_eq!(in_aside(of), "MORE WORK", "{body}");
    }
}

/// What a test makes and takes away again is output: silent. Many at once are one line.
#[test]
fn what_tests_make_themselves_is_not_told() {
    let b = Bench::new();
    b.case("a.test.mjs", "fs.mkdirSync(j('out')); for (let i = 0; i < 9; i++) fs.writeFileSync(j('out', String(i)), String(i));");
    b.case("z.test.mjs", "fs.rmSync(j('out'), { recursive: true });");
    assert!(heard(&b, "a.test.mjs").1.is_empty());
    assert!(heard(&b, "z.test.mjs").1.is_empty());
    for i in 0..9 {
        b.put(&format!("out/{i}"), "work");
    }
    let said = heard(&b, "z.test.mjs").1;
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(said[3].starts_with("6 more"), "{said:?}");
    for i in 0..9 {
        b.put(&format!("out/{i}"), "work");
    }
    let said = heard(&b, "z.test.mjs").1;
    assert!(said.is_empty(), "these bytes are kept already: {said:?}");
}

#[cfg(unix)]
#[test]
fn what_could_not_be_kept_is_told() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('big'), 'LOST');");
    b.put("big", &"x".repeat(3_000_000));
    // no file may grow over 1 MiB: a full disk for the copy, room for all the rest
    let o = Command::new("bash")
        .args([
            "-c",
            "ulimit -f 1024; trap '' XFSZ; exec \"$0\" run t.test.mjs --json",
            env!("CARGO_BIN_EXE_aib-test"),
        ])
        .current_dir(b.root())
        .env("EZ2_AIB_STATE_ROOT", b.state())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(said.contains("could not be kept"), "{said}");
}

/// Reused in the middle of a round and then run alone at its end, it stands after others it should
/// come before: that is no red of its own.
#[test]
fn a_suite_that_needs_its_order_stays_green() {
    let b = Bench::new();
    b.case(
        "a.test.mjs",
        "fs.mkdirSync(j('../dist'), { recursive: true }); fs.writeFileSync(j('../dist/x'), 'x');",
    );
    b.case(
        "b.test.mjs",
        "assert.equal(fs.readFileSync(j('../dist/x'), 'utf8'), 'x');",
    );
    b.case(
        "c.test.mjs",
        "fs.rmSync(j('../dist'), { recursive: true });",
    );
    for n in 0..4 {
        let (exit, said) = b.json(&["run"]);
        assert_eq!(exit, 0, "round {n}: {said:?}");
        assert_eq!(said.last().unwrap()["total"], 3);
        let miss = said.iter().any(|e| e["state"] == "miss");
        assert!(!miss, "nobody hears of a red that is none: {said:?}");
    }
    // a red that is one in the right order too stays red
    b.case("c.test.mjs", "fs.writeFileSync(j('../dist/x'), 'y');");
    b.case(
        "d.test.mjs",
        "assert.equal(fs.readFileSync(j('../dist/x'), 'utf8'), 'x');",
    );
    assert_eq!(b.json(&["run"]).0, 1);
}

/// At release level a test sees the window it is in, as it would without us.
#[test]
fn a_release_takes_no_setting_away() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "assert.equal(process.env.SSH_CONNECTION, 'x');",
    );
    let run = |level: &str| {
        let mut c = b.cmd(&["run", "--level", level]);
        c.env("SSH_CONNECTION", "x").output().unwrap().status.code()
    };
    assert_eq!(run("release"), Some(0));
    assert_eq!(run("dev"), Some(1), "there it is gone, for all tests alike");
}

/// Everyday code the recorder has to see through, or nothing is ever saved.
#[test]
fn everyday_code_can_be_told() {
    let b = Bench::new();
    for (n, (head, body)) in [
        ("import * as p from 'node:process';", "assert.ok(p.version);"),
        ("import http from 'node:http';", "const s = http.createServer((q, r) => { let t = ''; q.on('data', (d) => (t += d)); q.on('end', () => r.end(t)); });
            await new Promise((r) => s.listen(0, r));
            const r = await fetch(`http://localhost:${s.address().port}/`, { method: 'POST', body: JSON.stringify({ a: 1 }) });
            assert.deepEqual(await r.json(), { a: 1 }); s.closeAllConnections(); await new Promise((r) => s.close(r));"),
        ("", "fs.closeSync(fs.openSync(j('data.txt'), 'r')); const f = fs.openSync(j('data.txt'), 'r'); fs.readSync(f, Buffer.alloc(1)); fs.readFileSync(f); fs.closeSync(f);"),
        ("import { spawnSync } from 'node:child_process';", "const r = spawnSync(process.execPath, ['-e', `process.stdout.write(require('fs').readFileSync(0))`], { input: 'hi', encoding: 'utf8' }); assert.equal(r.stdout, 'hi');"),
    ].into_iter().enumerate() {
        let f = format!("t{n}.test.mjs");
        b.put(&f, &format!("{head}\n{HEAD}test('x', async () => {{ {body} }});\n"));
        let r = b.go(&f, Runner::Node);
        assert_eq!((r.state.as_str(), &r.cannot[..]), ("bit", &[][..]), "{body}: {:?}", r.fails);
    }
}

// ── a sixth look (2026-12-22) ──

#[test]
fn a_red_release_is_not_forgotten_after_a_green_one() {
    let b = Bench::new();
    b.case("a.test.mjs", "assert.ok(!fs.existsSync(j('../red')));");
    let red = b.dir.path().join("red");
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let mut run = |level| p.run_one(&i, &Opts::new(level), &mut |_| {}).unwrap().state;
    std::fs::write(&red, "").unwrap();
    assert_eq!(run(Level::Release), "miss");
    std::fs::remove_file(&red).unwrap();
    assert_eq!(run(Level::Release), "bit");
    assert_eq!(run(Level::Dev), "bit");
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "unstable");
}

/// The test wrote it, a person saved it after that, and the next round's test writes it again.
#[test]
fn what_a_person_saved_after_the_test_is_theirs() {
    for killed in [false, true] {
        let b = Bench::new();
        b.case(
            "t.test.mjs",
            "cp.execFileSync('git', ['--version']); fs.writeFileSync(j('db.json'), String(process.pid)); fs.writeFileSync(j('../there'), '');
            while (!fs.existsSync(j('../go'))) await new Promise((r) => setTimeout(r, 20));",
        );
        b.put("db.json", "FIRST");
        let (there, go) = (b.dir.path().join("there"), b.dir.path().join("go"));
        let start = || {
            let c = b.cmd(&["run", "t.test.mjs"]).spawn().unwrap();
            until(&|| there.exists());
            c
        };
        let mut c = start();
        if killed {
            c.kill().unwrap(); // our own child, by its handle
            c.wait().unwrap();
            b.put("db.json", "SAVED EARLIER");
            std::fs::write(&go, "").unwrap(); // its test ends too
            #[allow(clippy::disallowed_methods)] // a test waits for a program
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::fs::remove_file(&go).unwrap();
            std::fs::remove_file(&there).unwrap();
            c = start();
            c.kill().unwrap();
            c.wait().unwrap();
        }
        b.put("db.json", "SAVED BY A PERSON");
        std::fs::write(&go, "").unwrap();
        c.wait().unwrap();
        let mut all = Vec::new();
        for _ in 0..2 {
            // a killed round is looked at once its test has gone
            #[allow(clippy::disallowed_methods)] // a test waits for a program
            std::thread::sleep(std::time::Duration::from_millis(300));
            let o = b.cmd(&["run", "t.test.mjs", "--fresh"]).output().unwrap();
            all.push(String::from_utf8_lossy(&o.stdout).into_owned());
            all.push(String::from_utf8_lossy(&o.stderr).into_owned());
        }
        let kept: Vec<String> = walk(&b.state())
            .into_iter()
            .filter(|p| p.to_string_lossy().contains("aside"))
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        for want in ["FIRST", "SAVED BY A PERSON"] {
            assert!(
                kept.iter().any(|k| k == want),
                "killed {killed}: {kept:?} {all:?}"
            );
        }
    }
}

/// One file too big to be copied does not take the others with it.
#[test]
fn beside_a_file_that_is_too_big_the_others_are_kept() {
    for body in [
        "fs.rmSync(j('data'), { recursive: true });",
        "await fs.promises.rm(j('data'), { recursive: true });",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.put("data/a-video.bin", "");
        let big = std::fs::File::create(b.root().join("data/a-video.bin")).unwrap();
        big.set_len(300 * 1024 * 1024).unwrap(); // a hole: no room is taken
        b.put("data/notes.txt", "NOTES");
        b.put("data/z/plan.md", "PLAN");
        let said = heard(&b, "t.test.mjs").1;
        let of = |f: &str| said.iter().find(|t| t.starts_with(f)).unwrap();
        assert!(
            of("data/a-video.bin").ends_with("could not be kept"),
            "{said:?}"
        );
        assert_eq!(in_aside(of("data/notes.txt")), "NOTES");
        assert_eq!(in_aside(of("data/z/plan.md")), "PLAN");
    }
}

#[test]
fn more_files_than_can_be_kept_are_told() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "await fs.promises.rm(j('data'), { recursive: true });",
    );
    for i in 0..5100 {
        b.put(&format!("data/{i}"), "");
    }
    let r = heard(&b, "t.test.mjs").1;
    assert!(r.iter().any(|t| t.contains("could not be kept")), "{r:?}");
}

#[cfg(unix)]
#[test]
fn what_is_copied_through_a_linked_folder_is_kept() {
    let b = Bench::new();
    b.put("fix/s/n", "NEW");
    b.put("real/n", "MY WORK");
    std::fs::create_dir(b.root().join("out")).unwrap();
    std::os::unix::fs::symlink("../real", b.root().join("out/s")).unwrap();
    b.case(
        "t.test.mjs",
        "fs.cpSync(j('fix'), j('out'), { recursive: true });",
    );
    let (r, said) = heard(&b, "t.test.mjs");
    if b.text("real/n") != "MY WORK" {
        assert!(
            said.iter().any(|t| in_aside(t) == "MY WORK"),
            "{r:?} {said:?}"
        );
    }
}

/// A folder this very test made in the project holds nobody's work, whoever filled it.
#[test]
fn its_own_folder_in_the_project_is_not_told() {
    let b = Bench::new();
    b.case("t.test.mjs", "const p = fs.mkdtempSync(j('tmp-')); cp.execFileSync('git', ['init', '-q', p]); fs.rmSync(p, { recursive: true });");
    let said = heard(&b, "t.test.mjs").1;
    assert!(said.is_empty(), "{said:?}");
}

/// The aside folder: a copy that is met again lives on where it was told to be, and when there is
/// too much the big ones go first.
#[test]
fn copies_live_on_and_the_biggest_oldest_go() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('f'), 'LOST');");
    b.put("f", "MY WORK");
    let said = heard(&b, "t.test.mjs").1;
    let at = PathBuf::from(said[0].rsplit(" is in ").next().unwrap());
    let name = at.file_name().unwrap().to_str().unwrap();
    let (since, rest) = name.split_once('-').unwrap();
    let since = i64::from_str_radix(since, 16).unwrap();
    let old =
        |days: u32| at.with_file_name(format!("{:x}-{rest}", since - i64::from(days) * 86_400_000));
    // as old as its name says
    let aged = |p: &std::path::Path, days: u32| {
        let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
        let day = std::time::Duration::from_secs(86_400);
        f.set_modified(std::time::SystemTime::now() - day * days)
            .unwrap();
    };
    std::fs::rename(&at, old(20)).unwrap();
    aged(&old(20), 13);
    b.put("f", "MY WORK");
    assert!(heard(&b, "t.test.mjs").1.is_empty(), "kept and told before");
    drop(Project::open(&b.root(), &b.state()).unwrap());
    assert_eq!(
        std::fs::read_to_string(old(20)).unwrap(),
        "MY WORK",
        "met again"
    );
    let met = std::fs::metadata(old(20)).unwrap().modified().unwrap();
    let day = std::time::Duration::from_secs(86_400);
    assert!(met.elapsed().unwrap() < day, "its two weeks began again");
    aged(&old(20), 15);
    drop(Project::open(&b.root(), &b.state()).unwrap());
    assert!(!old(20).exists(), "over two weeks");
    std::fs::write(old(9), "small").unwrap();
    aged(&old(9), 9);
    for n in 0..3 {
        let big = std::fs::File::create(old(n)).unwrap();
        big.set_len(600 * 1024 * 1024).unwrap(); // a hole: no room is taken
        aged(&old(n), n);
    }
    let p = Project::open(&b.root(), &b.state()).unwrap();
    let gone = old(2).file_name().unwrap().to_str().unwrap().to_owned();
    let told = &p.notes()[0];
    assert!(
        told.contains("2 copies went: ") && told.contains(&gone),
        "{told}"
    );
    assert!(old(0).exists() && !old(1).exists() && !old(2).exists());
    assert!(old(9).exists(), "what is small stays");
}

/// What was somebody's work stays that in a folder the test made, moved there or reached by a link.
#[test]
fn work_that_gets_into_its_own_folder_is_kept() {
    let away = std::env::temp_dir().join(format!("aib-test-away-{}", std::process::id()));
    let away = away.to_str().unwrap().replace('\\', "/");
    let gone =
        format!("fs.renameSync(j('conf'), '{away}'); fs.rmSync('{away}', {{ recursive: true }});");
    for body in [
        "fs.mkdirSync(j('bak')); fs.renameSync(j('conf'), j('bak/conf')); fs.rmSync(j('bak'), { recursive: true });",
        "fs.mkdirSync(j('bak')); fs.renameSync(j('conf'), j('bak/c')); await fs.promises.rename(j('bak'), j('b2')); fs.writeFileSync(j('b2/c/n'), 'LOST');",
        &gone,
        #[cfg(unix)]
        "const d = fs.mkdtempSync(j('t-')); fs.symlinkSync(j('conf'), d + '/c'); fs.writeFileSync(d + '/c/n', 'LOST');",
        #[cfg(unix)]
        "const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); fs.symlinkSync(j('conf'), d + '/c'); fs.writeFileSync(d + '/c/n', 'LOST'); fs.rmSync(d, { recursive: true });",
    ] {
        let b = Bench::new();
        // with another program at work, what is in a folder of its own is taken for output
        let git = "cp.execFileSync('git', ['--version']);";
        b.case("t.test.mjs", &format!("{git} {body}"));
        b.put("conf/n", "MY WORK");
        let (r, said) = heard(&b, "t.test.mjs");
        assert_eq!(r.state, "bit", "{body}: {r:?}");
        assert!(said.iter().any(|t| in_aside(t) == "MY WORK"), "{body}: {said:?}");
    }
    // its own folder with another name is still its own
    let b = Bench::new();
    b.case("t.test.mjs", "fs.mkdirSync(j('new')); cp.execFileSync('git', ['init', '-q', j('new')]); fs.renameSync(j('new'), j('out')); fs.rmSync(j('out'), { recursive: true });");
    assert!(heard(&b, "t.test.mjs").1.is_empty());
}

/// Output is not told, by whatever door it was written; by another program, twice at most.
#[test]
fn output_is_not_told_each_time() {
    for (body, most) in [
        ("const h = await fs.promises.open(j('out'), 'w'); await h.write(NOW); await h.close();", 0),
        ("const h = await fs.promises.open(j('out'), 'a'); await h[Symbol.asyncDispose](await h.write(NOW));", 0),
        ("const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); fs.writeFileSync(d + '/out', NOW); fs.cpSync(d, j('.'), { recursive: true }); fs.rmSync(d, { recursive: true });", 0),
        ("fs.writeFileSync(j('out'), NOW); fs.utimesSync(j('out'), 5, 5);", 0),
        ("fs.writeFileSync(j('out'), NOW); cp.execFileSync(process.execPath, ['-e', `fs.appendFileSync('out', 'c')`], { cwd: j('.') });", 0),
        ("fs.rmSync(j('d'), { recursive: true, force: true }); fs.mkdirSync(j('new')); fs.writeFileSync(j('new/out'), NOW); fs.renameSync(j('new'), j('d'));", 0),
        ("fs.appendFileSync(j('out'), NOW); fs.createWriteStream(j('out'), { flags: 'a' }).write(NOW); await new Promise((r) => setTimeout(r, 50));", 0),
        ("fs.appendFileSync(j('out'), NOW); fs.writeSync(fs.openSync(j('out'), 'a'), NOW);", 0),
        ("const d = fs.mkdtempSync(j('t-')); cp.execFileSync(process.execPath, ['-e', `fs.writeFileSync('out', '${NOW}')`], { cwd: d }); fs.rmSync(j('d'), { recursive: true, force: true }); fs.renameSync(d, j('d'));", 0),
        ("const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); fs.writeFileSync(d + '/out', NOW); fs.rmSync(j('d'), { recursive: true, force: true }); fs.cpSync(d, j('d'), { recursive: true });", 0),
        ("fs.rmSync(j('out'), { force: true }); cp.execFileSync('git', ['config', '-f', 'out', 'a.b', NOW], { cwd: j('.') });", 2),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("const NOW = String(process.hrtime.bigint()); {body}"));
        let told: Vec<usize> = (0..5).map(|_| heard(&b, "t.test.mjs").1.len()).collect();
        assert!(told.iter().sum::<usize>() <= most, "{body}: {told:?}");
        // and what a person puts there is told all the same
        let at = if body.contains("j('d')") { "d/out" } else { "out" };
        b.put(at, "MY WORK");
        let (r, said) = heard(&b, "t.test.mjs");
        assert_eq!(r.state, "bit", "{body}: {r:?}");
        assert_eq!(said.len(), 1, "{body}: {said:?}");
        assert_eq!(in_aside(&said[0]), "MY WORK", "{body}");
    }
}

// ── only how people's files are kept, looked at once more (2026-12-22) ──

/// Run it twice, the second time with `../second` there, and say what each round told.
fn twice(b: &Bench) -> [Vec<String>; 2] {
    let one = heard(b, "t.test.mjs").1;
    std::fs::write(b.dir.path().join("second"), "").unwrap();
    [one, heard(b, "t.test.mjs").1]
}

/// A test that puts the person's file back as it was has not made it its own output.
#[test]
fn what_is_put_back_is_still_theirs() {
    let red = "if (fs.existsSync(j('../second'))) throw Error('red');";
    for body in [
        format!("const o = fs.readFileSync(j('.env')); fs.writeFileSync(j('.env'), 'T'); {red} fs.writeFileSync(j('.env'), o);"),
        format!("const o = await fs.promises.readFile(j('.env')); await fs.promises.writeFile(j('.env'), 'T'); {red} await fs.promises.writeFile(j('.env'), o);"),
        format!("fs.copyFileSync(j('.env'), j('.b')); fs.writeFileSync(j('.env'), 'T'); if (fs.existsSync(j('../second'))) fs.rmSync(j('.b')); {red} fs.copyFileSync(j('.b'), j('.env')); fs.rmSync(j('.b'));"),
        "fs.renameSync(j('.env'), j('.b')); fs.writeFileSync(j('.env'), 'T'); if (fs.existsSync(j('../second'))) fs.rmSync(j('.b')); else fs.renameSync(j('.b'), j('.env'));".to_owned(),
        "const o = fs.readFileSync(j('.env')); fs.writeFileSync(j('.env'), 'T'); if (fs.existsSync(j('../second'))) process.kill(process.pid, 'SIGKILL'); fs.writeFileSync(j('.env'), o);".to_owned(),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &body);
        b.put(".env", "MY WORK");
        let [one, two] = twice(&b);
        assert!(one.is_empty(), "{body}: {one:?}");
        assert!(two.iter().any(|t| in_aside(t) == "MY WORK"), "{body}: {two:?}");
    }
}

/// Moved away, something else put in its place, moved back, and only then changed.
#[test]
fn what_was_swapped_away_and_back_is_still_theirs() {
    let swap = "fs.renameSync(j('d'), j('d2')); fs.mkdirSync(j('d')); fs.writeFileSync(j('d/n'), 'X'); fs.rmSync(j('d'), { recursive: true }); fs.renameSync(j('d2'), j('d'));";
    for end in [
        "fs.writeFileSync(j('d/n'), 'Y');",
        "fs.rmSync(j('d'), { recursive: true });",
        "cp.execFileSync(process.execPath, ['-e', `fs.rmSync('d', { recursive: true })`], { cwd: j('.') });",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("{swap} {end}"));
        b.put("d/n", "MY WORK");
        let said = heard(&b, "t.test.mjs").1;
        assert!(said.iter().any(|t| in_aside(t) == "MY WORK"), "{end}: {said:?}");
    }
}

/// The test writes, somebody saves, the test writes again.
#[test]
fn what_is_saved_between_two_writes_is_kept() {
    let b = Bench::new();
    // another program saves it, which is what an editor is
    b.case("t.test.mjs", "fs.writeFileSync(j('a.b'), 'X'); cp.execFileSync('git', ['config', '-f', 'a.b', 'my.work', '1'], { cwd: j('.') }); fs.writeFileSync(j('a.b'), 'Y');");
    heard(&b, "t.test.mjs");
    assert!(in_copies(&b, "[my]"));
}

/// A program that a test left running writes after the round is over.
#[test]
fn what_goes_on_after_the_test_is_kept_too() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('f'), 'X'); cp.spawn(process.execPath, ['-e', `setTimeout(() => fs.writeFileSync('.env', 'T'), 900)`], { cwd: j('.'), detached: true, stdio: 'ignore' }).unref(); await new Promise((r) => setTimeout(r, 300));");
    b.put(".env", "MY WORK");
    b.put("f", "MORE WORK");
    let said = heard(&b, "t.test.mjs").1;
    assert_eq!(said.len(), 1, "{said:?}");
    until(&|| b.text(".env") == "T");
    until(&|| {
        let p = Project::open(&b.root(), &b.state()).unwrap();
        let n = p.notes();
        assert!(n.iter().all(|t| !t.contains(" f: ")), "told already: {n:?}");
        n.iter()
            .any(|t| t.contains("left running") && in_aside(t) == "MY WORK")
    });
}

/// Nobody is sent to a copy that is not there, or that is not what stood there.
#[test]
fn a_place_that_is_told_holds_what_it_says() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "for (const f of fs.readdirSync(j('.'))) if (f.startsWith('big')) fs.rmSync(j(f));",
    );
    for n in 0..6 {
        let big = std::fs::File::create(b.root().join(format!("big{n}"))).unwrap();
        big.set_len(250 * 1024 * 1024 + n).unwrap(); // a hole: no room is taken
    }
    let said = heard(&b, "t.test.mjs").1;
    for t in said.iter().filter(|t| t.contains(" is in ")) {
        assert!(
            Path::new(t.rsplit(" is in ").next().unwrap()).exists(),
            "{t}"
        );
    }
    assert!(
        said.iter().any(|t| t.contains("could not be kept")),
        "{said:?}"
    );
    // somebody wrote in the copy
    let b = Bench::new();
    b.case("t.test.mjs", "fs.writeFileSync(j('f'), 'LOST');");
    b.put("f", "MY WORK");
    let said = heard(&b, "t.test.mjs").1;
    std::fs::write(said[0].rsplit(" is in ").next().unwrap(), "NOTES").unwrap();
    b.put("f", "MY WORK");
    let said = heard(&b, "t.test.mjs").1;
    assert_eq!(in_aside(&said[0]), "MY WORK");
}

/// Somebody saves this file when the test asks for it by making `../ask`; the `rounds` after that
/// they only say yes. What each round said.
fn saved_while(b: &Bench, file: &str, rounds: usize) -> Vec<Vec<String>> {
    let (ask, over) = (b.dir.path().join("ask"), b.dir.path().join("over"));
    let first = std::sync::atomic::AtomicBool::new(true);
    std::thread::scope(|s| {
        s.spawn(|| {
            while !over.exists() {
                if ask.exists() {
                    if first.load(std::sync::atomic::Ordering::SeqCst) {
                        b.put(file, "MY WORK");
                    }
                    std::fs::remove_file(&ask).unwrap();
                }
                #[allow(clippy::disallowed_methods)] // a person is slower than this
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        let mut all = Vec::new();
        for _ in 0..=rounds {
            all.push(heard(b, "t.test.mjs").1);
            first.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        std::fs::write(&over, "").unwrap();
        all
    })
}

fn heard_while_saving(b: &Bench, file: &str) -> Vec<String> {
    saved_while(b, file, 0).remove(0)
}

/// A person works on while the test runs: what they save in the middle of it is theirs.
#[test]
fn what_a_person_saves_while_the_test_runs_is_kept() {
    let ask = "const ask = () => { fs.writeFileSync(j('../ask'), ''); while (fs.existsSync(j('../ask'))); };";
    for body in [
        "fs.rmSync(j('d/n')); ask(); fs.writeFileSync(j('d/n'), 'T');",
        "fs.rmSync(j('d'), { recursive: true }); ask(); fs.rmSync(j('d'), { recursive: true });",
        "const s = fs.createWriteStream(j('d/n'), { flags: 'a' }); await new Promise((r) => s.write('1', r)); ask(); await new Promise((r) => s.write('2', r)); await new Promise((r) => s.end(r)); fs.rmSync(j('d/n'));",
        "const h = await fs.promises.open(j('d/n'), 'a'); await h.write('1'); ask(); await h.close(); fs.rmSync(j('d/n'));",
        "await fs.promises.writeFile(j('d/n'), 'T', { flag: 'wx' }).catch(() => {}); ask(); fs.rmSync(j('d/n'));",
        "const h = await fs.promises.open(j('d/n'), 'r+'); ask(); fs.ftruncateSync(h.fd); fs.writeSync(h.fd, 'T'); await h.close();",
        "const h = await fs.promises.open(j('d/n'), 'r+'); ask(); await fs.promises.writeFile(h, 'TTTTTTTTTT'); await h.close();",
        "fs.writeFileSync(j('d/n'), 'TTTTTTT'); fs.utimesSync(j('d/n'), 5, 5); ask(); fs.utimesSync(j('d/n'), 5, 5); fs.rmSync(j('d/n'));",
        "const h = fs.openSync(j('d/m'), 'w'); fs.writeSync(h, '1'); fs.renameSync(j('d/m'), j('d/n')); ask(); fs.ftruncateSync(h); fs.closeSync(h);",
        "const h = fs.openSync(j('d/n'), 'w'); fs.writeSync(h, '1'); fs.rmSync(j('d/n')); ask(); fs.writeSync(h, '2'); fs.closeSync(h); fs.rmSync(j('d/n'));",
        // while another name of the same file goes
        "fs.writeFileSync(j('m'), 'T'); fs.rmSync(j('d/n')); fs.linkSync(j('m'), j('d/n')); const q = fs.promises.unlink(j('m')); ask(); await q; fs.writeFileSync(j('d/n'), 'T');",
        // in a folder that the test itself made
        "fs.rmSync(j('d'), { recursive: true }); fs.mkdirSync(j('d')); ask(); fs.rmSync(j('d'), { recursive: true });",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("{ask} {body}"));
        b.put("d/n", "OLD");
        let said = heard_while_saving(&b, "d/n");
        let mine = said.iter().map(|t| in_aside(t));
        assert!(mine.clone().any(|t| t.starts_with("MY WORK")), "{body}: {said:?}");
    }
    // and what is saved while a file is open is not taken for the test's own the next time
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        &format!("{ask} const h = fs.openSync(j('d/n'), 'a'); ask(); fs.closeSync(h);"),
    );
    b.put("d/n", "OLD");
    heard_while_saving(&b, "d/n");
    b.case("t.test.mjs", "fs.rmSync(j('d/n'));");
    let said = heard(&b, "t.test.mjs").1;
    assert_eq!(in_aside(&said[0]), "MY WORK", "{said:?}");
}

/// Two files can have one size and one time.
#[test]
fn another_file_of_the_same_size_and_time_is_another_file() {
    for body in [
        "const s = fs.statSync(j('a.t')); fs.writeFileSync(j('a.t'), 'x'.repeat(s.size)); fs.utimesSync(j('a.t'), s.atime, s.mtime);",
        "fs.writeFileSync(j('b.t'), 'NO WORK'); fs.utimesSync(j('b.t'), 5, 5); fs.renameSync(j('b.t'), j('a.t'));",
        "fs.writeFileSync(j('b.t'), 'NO WORK'); fs.utimesSync(j('b.t'), 5, 5); fs.cpSync(j('b.t'), j('a.t'), { preserveTimestamps: true });",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", body);
        b.put("a.t", "MY WORK");
        let f = std::fs::File::options().write(true).open(b.root().join("a.t")).unwrap();
        let five = std::time::UNIX_EPOCH + std::time::Duration::from_secs(5);
        f.set_modified(five).unwrap();
        let said = heard(&b, "t.test.mjs").1;
        assert_eq!(said.len(), 1, "{body}: {said:?}");
        assert_eq!(in_aside(&said[0]), "MY WORK", "{body}");
    }
}

/// Kept somewhere, changed by a program, put back: it is as much theirs as before.
#[test]
fn what_is_put_back_after_a_program_changed_it_is_still_theirs() {
    let git = "cp.execFileSync('git', ['config', '-f', 'a.t', 'x.y', '1'], { cwd: j('.') });";
    for body in [
        format!("const o = fs.readFileSync(j('a.t')); {git} fs.writeFileSync(j('a.t'), o);"),
        format!("fs.copyFileSync(j('a.t'), j('b.t')); {git} fs.copyFileSync(j('b.t'), j('a.t')); fs.rmSync(j('b.t'));"),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &body);
        b.put("a.t", "[my]\n\twork = 1\n");
        heard(&b, "t.test.mjs");
        assert_eq!(b.text("a.t"), "[my]\n\twork = 1\n", "{body}");
        b.case("t.test.mjs", "fs.rmSync(j('a.t'));");
        let said = heard(&b, "t.test.mjs").1;
        assert_eq!(in_aside(&said[0]), "[my]\n\twork = 1\n", "{body}: {said:?}");
    }
}

/// A program the test started has not even begun when the test is over.
#[test]
fn what_begins_after_the_test_finds_its_folder() {
    let b = Bench::new();
    b.case("t.test.mjs", "cp.spawn(process.execPath, ['-e', `fs.writeFileSync('.env', 'T')`], { cwd: j('.'), detached: true, stdio: 'ignore' }).unref();");
    b.put(".env", "MY WORK");
    let mut said = heard(&b, "t.test.mjs").1;
    until(&|| b.text(".env") == "T");
    if said.is_empty() {
        said = Project::open(&b.root(), &b.state())
            .unwrap()
            .notes()
            .to_vec();
    }
    assert!(said.iter().any(|t| in_aside(t) == "MY WORK"), "{said:?}");
}

/// What is one file by two names is changed under both.
#[test]
fn a_file_with_two_names_is_kept() {
    let b = Bench::new();
    b.case("t.test.mjs", "fs.mkdirSync(j('o')); fs.linkSync(j('a.t'), j('o/a.t')); fs.writeFileSync(j('o/a.t'), 'T');");
    b.put("a.t", "MY WORK");
    let said = heard(&b, "t.test.mjs").1;
    assert!(said.iter().any(|t| in_aside(t) == "MY WORK"), "{said:?}");
}

/// What a test wrote is its output under every name it gives it.
#[test]
fn output_that_moves_on_is_not_told() {
    for body in [
        "if (fs.existsSync(j('out'))) fs.renameSync(j('out'), j('out.1')); fs.writeFileSync(j('out'), NOW);",
        "for (const i of [2, 1]) if (fs.existsSync(j('out.' + i))) fs.renameSync(j('out.' + i), j('out.' + (i + 1))); if (fs.existsSync(j('out'))) fs.renameSync(j('out'), j('out.1')); fs.writeFileSync(j('out'), NOW);",
        "fs.rmSync(j('n'), { recursive: true, force: true }); fs.mkdirSync(j('n')); fs.writeFileSync(j('n/f'), NOW); if (fs.existsSync(j('d'))) fs.renameSync(j('d'), j('old')); fs.renameSync(j('n'), j('d')); fs.rmSync(j('old'), { recursive: true, force: true });",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("const NOW = String(process.hrtime.bigint()); {body}"));
        for n in 0..6 {
            let said = heard(&b, "t.test.mjs").1;
            assert!(said.is_empty(), "{body}: round {n}: {said:?}");
        }
        let at = if body.contains("j('d')") { "d/f" } else { "out.1" };
        b.put(at, "MY WORK");
        let said = heard(&b, "t.test.mjs").1;
        let moved = b.root().join("out.2").exists() && b.text("out.2") == "MY WORK";
        assert!(moved || said.iter().any(|t| in_aside(t) == "MY WORK"), "{body}: {said:?}");
    }
}

/// Names a command line or another system would take for something else.
#[test]
fn a_strange_name_is_run_like_any_other() {
    let b = Bench::new();
    let mut names = vec!["-a.test.mjs", "--eval.test.mjs"];
    if cfg!(unix) {
        names.push("tests/b\\c.test.cjs"); // Node itself takes no module of such a name
    }
    for f in &names {
        b.put(
            f,
            "import('node:test').then((t) => t.test('x', () => {}));\n",
        );
    }
    b.git(&["add", "-A"]);
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    // (these temporary folders can be in a git project of somebody: then it is one always)
    let above = Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(b.dir.path())
        .output();
    let above = above.is_ok_and(|o| o.status.success());
    for git in [true, false] {
        if !git {
            if above {
                break;
            }
            std::fs::remove_dir_all(b.root().join(".git")).unwrap();
        }
        let all = p.list(&[]).unwrap();
        let found: Vec<&str> = all.iter().map(|i| i.file.as_str()).collect();
        for f in &names {
            assert!(found.contains(f), "{f}: {found:?}");
        }
        let sum = p.run(&all, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
        assert_eq!((sum.exit, sum.total), (0, names.len()), "{sum:?}");
    }
    let bin = |a: &[&str]| {
        let c = Command::new(env!("CARGO_BIN_EXE_aib-test"))
            .args(a)
            .current_dir(b.root())
            .env("EZ2_AIB_STATE_ROOT", b.dir.path().join("s2"))
            .output()
            .unwrap();
        c.status.code()
    };
    // (without git the root is looked for above it, and that can be somebody's project)
    assert_eq!(bin(&["run", "--root", ".", "./-a.test.mjs"]), Some(0));
    assert_eq!(bin(&["run", "--root", ".", "--", "-a.test.mjs"]), Some(0));
    assert_eq!(bin(&["run", "--root", ".", "-a.test.mjs"]), Some(2));
}

/// In a round the project is looked at once, and what changed meanwhile is found at its end.
#[test]
fn a_round_looks_once_and_once_more_at_its_end() {
    let b = Bench::new();
    for f in ["a.test.mjs", "b.test.mjs", "c.test.mjs"] {
        b.put(f, "import test from 'node:test'; test('x', () => {});\n");
    }
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let all = p.list(&[]).unwrap();
    let opts = Opts::new(Level::Dev);
    let mut states = |change: bool| {
        let mut r = p.round();
        let mut out = Vec::new();
        for (n, i) in all.iter().enumerate() {
            if change && n == 1 {
                b.put("data.txt", "two\n");
            }
            out.push(r.one(i, &opts, &mut |_| {}).unwrap().state);
        }
        (out, r.end().into_iter().map(|i| i.file).collect::<Vec<_>>())
    };
    assert_eq!(states(false), (vec!["bit".to_owned(); 3], vec![]));
    assert_eq!(states(false), (vec!["reused".to_owned(); 3], vec![]));
    let (said, wrong) = states(true);
    assert_eq!(said, ["reused"; 3], "it was looked at for each");
    assert_eq!(wrong, ["a.test.mjs", "b.test.mjs", "c.test.mjs"]);
    assert_eq!(states(false).0, ["bit"; 3], "none of those greens holds");
}

/// Is this in one of the copies, told or not?
fn in_copies(b: &Bench, what: &str) -> bool {
    walk(&b.state()).iter().any(|p| {
        let at = p.to_string_lossy();
        (at.contains("aside") || at.contains("output-before"))
            && String::from_utf8_lossy(&std::fs::read(p).unwrap()).contains(what)
    })
}

/// What looks like output may be somebody's work after all: a copy stays, though nothing is said.
#[test]
fn what_is_taken_for_output_is_kept_without_a_word() {
    let ask = "const ask = () => { fs.writeFileSync(j('../ask'), ''); while (fs.existsSync(j('../ask'))); };";
    // a program nobody sees through: without the recorder
    let sh = "const sh = (code) => cp.execFileSync(process.execPath, ['-e', code], { cwd: j('.'), env: { ...process.env, NODE_OPTIONS: '' } });";
    for body in [
        // a copy is made, a program changes it, red before it is put back; and so again
        "fs.copyFileSync(j('a.t'), j('b.t')); if (fs.readFileSync(j('b.t'), 'utf8') !== 'P') ask(); fs.copyFileSync(j('a.t'), j('b.t')); sh(`fs.writeFileSync('a.t', 'P')`); throw Error('red');",
        // the test makes it, a program runs, somebody saves it, and the next round writes it again
        "fs.rmSync(j('a.t'), { force: true }); fs.writeFileSync(j('a.t'), 'T'); sh(''); ask();",
        // the same in a folder of its own
        "fs.rmSync(j('d'), { recursive: true, force: true }); fs.mkdirSync(j('d')); sh(''); ask(); fs.copyFileSync(j('a.t'), j('d/a.t')); fs.rmSync(j('a.t')); fs.rmSync(j('d'), { recursive: true }); fs.writeFileSync(j('a.t'), 'T');",
        // it is heard late that a write is over
        "const h = await fs.promises.open(j('a.t'), 'w'); const p = h.write('T'); const end = performance.now() + 300; while (performance.now() < end); ask(); await p; await h.close(); fs.rmSync(j('a.t')); fs.writeFileSync(j('a.t'), 'T');",
        "process.chdir(j('.')); fs.mkdirSync('w', { recursive: true }); const h = fs.openSync('a.t', 'w'); process.chdir('w'); fs.writeSync(h, 'T'); fs.closeSync(h); process.chdir('..'); ask(); fs.rmSync('a.t'); fs.writeFileSync('a.t', 'T');",
        // a copy that leaves it alone does not make it the test's
        "fs.writeFileSync(j('a.t'), 'T'); fs.mkdirSync(j('n'), { recursive: true }); fs.writeFileSync(j('n/a.t'), 'N'); ask(); fs.cpSync(j('n'), j('.'), { recursive: true, force: false }); fs.rmSync(j('a.t')); fs.writeFileSync(j('a.t'), 'T');",
        "ask(); process.report.writeReport('a.t');",
        "ask(); (await import('node:v8')).writeHeapSnapshot('a.t');",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("{ask} {sh} {body}"));
        b.put("a.t", "OLD");
        saved_while(&b, "a.t", 2);
        let now = std::fs::read(b.root().join("a.t")).unwrap();
        assert!(!String::from_utf8_lossy(&now).contains("MY WORK"), "{body}");
        assert!(in_copies(&b, "MY WORK"), "{body}");
    }
}

/// What a link leads to is what is written, also when the test made that link a moment ago.
#[cfg(unix)]
#[test]
fn what_is_written_through_a_link_is_kept() {
    let again = "fs.rmSync(j('l'), { force: true }); fs.symlinkSync('a.t', j('l'));";
    for body in [
        format!("{again} fs.writeFileSync(j('l'), 'T');"),
        format!("{again} fs.truncateSync(j('l'));"),
        "fs.rmSync(j('o'), { recursive: true, force: true }); fs.mkdirSync(j('o')); fs.symlinkSync(j('a.t'), j('o/a.t')); fs.writeFileSync(j('o/a.t'), 'T');".to_owned(),
        // the system goes through the link first, and text does not
        "fs.writeFileSync(R + '/far/../a.t', 'T');".to_owned(),
        "fs.rmSync(R + '/far/../a.t');".to_owned(),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &body);
        b.put("d/e/f", "");
        std::os::unix::fs::symlink("a.t", b.root().join("l")).unwrap();
        std::os::unix::fs::symlink("d/e", b.root().join("far")).unwrap();
        let at = if body.contains("far") { "d/a.t" } else { "a.t" };
        for work in ["MY WORK", "MORE WORK"] {
            b.put(at, work);
            let said = heard(&b, "t.test.mjs").1;
            assert!(said.iter().any(|t| in_aside(t) == work), "{body}: {said:?}");
        }
    }
}

/// Through a link in a folder outside, a copy ends in the project.
#[cfg(unix)]
#[test]
fn a_copy_that_comes_back_through_a_link_is_looked_after() {
    let b = Bench::new();
    b.case("t.test.mjs", "const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); fs.symlinkSync(j('app'), d + '/app'); fs.symlinkSync(j('one'), d + '/one'); fs.cpSync(j('from'), d, { recursive: true }); fs.rmSync(d, { recursive: true });");
    b.put("from/app/a", "T");
    b.put("from/one", "T");
    b.put("app/a", "MY WORK");
    b.put("one", "MORE WORK");
    let said = heard(&b, "t.test.mjs").1;
    assert_eq!(b.text("app/a"), "T");
    for work in ["MY WORK", "MORE WORK"] {
        assert!(said.iter().any(|t| in_aside(t) == work), "{said:?}");
    }
}

/// What a test puts in the place of a global is nothing the recorder stands on.
#[test]
fn a_global_that_is_gone_stops_nothing() {
    for gone in [
        "globalThis.URL = { createObjectURL: () => '' };",
        "delete globalThis.URL;",
        "delete globalThis.process;",
        "delete globalThis.Buffer;",
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("const at = j('f'); const was = globalThis.process; {gone} fs.writeFileSync(at, 'T'); globalThis.process = was;"));
        b.put("f", "MY WORK");
        let said = heard(&b, "t.test.mjs").1;
        assert!(
            said.iter().any(|t| in_aside(t) == "MY WORK"),
            "{gone}: {said:?}"
        );
    }
}

/// Asked for what is no path, Node says so and the recorder is not in doubt.
#[test]
fn what_is_no_path_is_no_fault_of_the_recorder() {
    let b = Bench::new();
    b.case("t.test.mjs", "assert.throws(() => fs.readFileSync(new URL('https://a.b/c'))); const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); process.chdir(d); fs.rmdirSync(d); fs.existsSync('x'); process.chdir(j('.'));");
    let (r, said) = heard(&b, "t.test.mjs");
    assert!(
        said.is_empty() && !r.cannot.contains(&"recorder".to_owned()),
        "{said:?} {:?}",
        r.cannot
    );
}

/// Moved away to another disk and back: the next round, which ends red half way, tells whose it is.
#[test]
fn what_was_away_on_another_disk_is_still_theirs() {
    let b = Bench::new();
    let copy = "const over = (a, c) => { fs.cpSync(a, c); fs.rmSync(a); };";
    b.case("t.test.mjs", &format!("{copy} const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); try {{ fs.renameSync(j('f'), d + '/no/f'); }} catch {{ over(j('f'), d + '/f'); }} fs.writeFileSync(j('f'), 'T'); if (fs.existsSync(j('../second'))) throw Error('red'); fs.rmSync(j('f')); over(d + '/f', j('f'));"));
    b.put("f", "MY WORK");
    let [one, two] = twice(&b);
    assert!(one.is_empty(), "{one:?}");
    assert!(two.iter().any(|t| in_aside(t) == "MY WORK"), "{two:?}");
}

/// A Node that is started without the recorder is told, once.
#[test]
fn a_node_that_nobody_sees_is_told_once() {
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "cp.execFileSync(process.execPath, ['-e', ''], { env: { PATH: process.env.PATH } });",
    );
    let told: Vec<_> = (0..3).map(|_| heard(&b, "t.test.mjs").1.len()).collect();
    assert_eq!(told, [1, 0, 0]);
}

/// A folder that cannot be read keeps nothing else from being kept.
#[cfg(unix)]
#[test]
fn a_folder_nobody_can_read_hides_no_other() {
    use std::os::unix::fs::PermissionsExt as _;
    let b = Bench::new();
    b.case(
        "t.test.mjs",
        "fs.cpSync(j('from'), j('to'), { recursive: true, filter: (f) => !f.endsWith('shut') });",
    );
    b.put("from/a", "T");
    b.put("from/shut/b", "T");
    b.put("to/a", "MY WORK");
    let mode = |m| {
        std::fs::set_permissions(
            b.root().join("from/shut"),
            std::fs::Permissions::from_mode(m),
        )
        .unwrap()
    };
    mode(0o000);
    let said = heard(&b, "t.test.mjs").1;
    mode(0o755);
    assert!(said.iter().any(|t| in_aside(t) == "MY WORK"), "{said:?}");
}

/// A lot of output does not push out what somebody wrote by hand.
#[test]
fn a_flood_of_output_leaves_the_small_ones() {
    let b = Bench::new();
    b.case("t.test.mjs", "const n = String(process.hrtime.bigint()); fs.rmSync(j('d'), { recursive: true, force: true }); fs.mkdirSync(j('d')); cp.execFileSync('git', ['config', '-f', 'd/a', 'my.work', '1'], { cwd: j('.') }); fs.rmSync(j('d/a')); fs.mkdirSync(j('o'), { recursive: true }); for (let i = 0; i < 300; i++) fs.writeFileSync(j('o/' + i), Buffer.alloc(950 * 1024, n + i));");
    for _ in 0..2 {
        heard(&b, "t.test.mjs");
    }
    let size: u64 = walk(&b.state())
        .iter()
        .map(|p| p.metadata().unwrap().len())
        .sum();
    assert!(size > 100 << 20 && size < 300 << 20, "{size}");
    assert!(in_copies(&b, "[my]"));
}

/// Output that other processes of a test make is not told each time either.
#[test]
fn output_of_what_a_test_starts_is_not_told_each_time() {
    for (body, most) in [
        // an atomic write by a link: the name it was made under goes
        ("fs.writeFileSync(j('tmp'), NOW); fs.rmSync(j('out'), { force: true }); fs.linkSync(j('tmp'), j('out')); fs.unlinkSync(j('tmp'));", 0),
        ("fs.writeFileSync(j('tmp'), NOW); fs.rmSync(j('out'), { force: true }); fs.linkSync(j('tmp'), j('out')); fs.unlinkSync(j('tmp')); fs.appendFileSync(j('out'), NOW); fs.rmSync(j('out'));", 0),
        // closed before we hear that it was written
        ("const h = await fs.promises.open(j('out'), 'w'); const p = h.writeFile(NOW); await h.close(); await p;", 0),
        ("const h = fs.openSync(j('out'), 'w'); await new Promise((r) => { fs.write(h, NOW, r); fs.close(h, () => {}); });", 0),
        // a program builds beside, and that takes its place
        ("cp.execFileSync('git', ['config', '-f', 'tmp', 'a.b', NOW], { cwd: j('.') }); fs.renameSync(j('tmp'), j('out'));", 3),
        // a folder that was not there, made by a program and removed again
        ("fs.rmSync(j('g'), { recursive: true, force: true }); cp.execFileSync('git', ['init', '-q', 'g'], { cwd: j('.') }); cp.execFileSync('git', ['config', '-f', 'g/new', 'a.b', NOW], { cwd: j('.') }); fs.rmSync(j('g'), { recursive: true });", 0),
        // a log that a server writes to by a number it was given
        ("const h = fs.openSync(j('out'), 'w'); const c = cp.spawn(process.execPath, ['-e', `console.log('${NOW}')`], { stdio: ['ignore', h, h] }); fs.closeSync(h); await new Promise((r) => c.once('exit', r));", 1),
        // one that is killed says no last word
        ("const c = cp.spawn(process.execPath, ['-e', `require('fs').writeFileSync('out', '${NOW}'); process.stdout.write('up'); setInterval(() => {}, 1e3)`], { cwd: j('.') }); await new Promise((r) => c.stdout.once('data', r)); c.kill(); await new Promise((r) => c.once('exit', r)); fs.rmSync(j('out'));", 0),
        // built beside, by another process, and put in its place
        ("const d = fs.mkdtempSync((await import('node:os')).tmpdir() + '/aib-test-'); cp.execFileSync(process.execPath, ['-e', `require('fs').writeFileSync('out', '${NOW}')`], { cwd: d }); fs.rmSync(j('d'), { recursive: true, force: true }); fs.renameSync(d, j('d'));", 0),
        ("fs.rmSync(j('d'), { recursive: true, force: true }); fs.mkdirSync(j('d')); cp.execFileSync('git', ['config', '-f', 'd/out', 'a.b', NOW], { cwd: j('.') }); fs.rmSync(j('d'), { recursive: true });", 0),
        ("fs.rmSync(j('out'), { force: true }); cp.execFileSync('git', ['config', '-f', 'out', 'a.b', NOW], { cwd: j('.') }); fs.rmSync(j('out'));", 0),
    ] {
        let b = Bench::new();
        b.case("t.test.mjs", &format!("const NOW = String(process.hrtime.bigint()); {body}"));
        let told: Vec<usize> = (0..5).map(|_| heard(&b, "t.test.mjs").1.len()).collect();
        assert!(told.iter().sum::<usize>() <= most, "{body}: {told:?}");
    }
}

/// Written beside, linked to its place and the first name removed: it is still the test's own, and
/// as the file ends as git has it there is nothing to say.
#[cfg(unix)]
#[test]
fn a_followed_file_put_back_through_a_link_is_no_red() {
    for go in [
        "fs.unlinkSync(j('tmp'))",
        "await fs.promises.unlink(j('tmp'))",
        "fs.rmSync(j('tmp'))",
    ] {
        // a busy machine is slow to hear that the name went, and then there is a copy: not each time
        let mut copies = Vec::new();
        while copies.len() < 5 && !copies.contains(&0) {
            let b = Bench::new();
            b.put("a.t", "OURS");
            b.case(
            "t.test.mjs",
            &format!("const was = fs.readFileSync(j('a.t')); fs.rmSync(j('a.t')); fs.writeFileSync(j('tmp'), 'T'); fs.linkSync(j('tmp'), j('a.t')); {go}; fs.writeFileSync(j('a.t'), 'TT'); fs.writeFileSync(j('a.t'), was);"),
        );
            b.git(&["add", "-A"]);
            let (r, said) = heard(&b, "t.test.mjs");
            assert_eq!(
                (r.state, said.len()),
                ("bit".to_owned(), 0),
                "{go}: {said:?} {:?}",
                r.fails
            );
            let all = walk(&b.state()).into_iter();
            copies.push(
                all.filter(|p| p.to_string_lossy().contains("output-before"))
                    .count(),
            );
        }
        assert!(
            copies.contains(&0),
            "{go}: the test's own was copied: {copies:?}"
        );
    }
}

/// Taken away by a test with a program in it, round after round: of what there is no copy, it is
/// told each time.
#[test]
fn what_there_is_no_copy_of_is_told_each_time() {
    let ask = "fs.writeFileSync(j('../ask'), ''); while (fs.existsSync(j('../ask')));";
    // the second time it is there again before the round ends
    for again in [false, true] {
        let b = Bench::new();
        let ask = if again { ask } else { "" };
        b.case(
            "t.test.mjs",
            &format!("cp.spawnSync('git', ['--version']); fs.rmSync(j('big'));{ask}"),
        );
        let put = |n: u64| {
            let big = std::fs::File::create(b.root().join("big")).unwrap();
            big.set_len(300 * 1024 * 1024 + n).unwrap();
        };
        put(0);
        for n in 1..5 {
            let said = std::thread::scope(|s| {
                let round = s.spawn(|| heard(&b, "t.test.mjs").1);
                let asked = b.root().join("../ask");
                while again && !asked.exists() && !round.is_finished() {
                    std::thread::yield_now();
                }
                if again {
                    put(n);
                    std::fs::remove_file(asked).unwrap();
                }
                round.join().unwrap()
            });
            if !again {
                put(n);
            }
            let told = |t: &String| t.contains("big") && t.contains("could not be kept");
            assert!(said.iter().any(told), "{again} {n}: {said:?}");
        }
    }
}

/// Left by a program and moved by a test, it says no more of whose it is than before.
#[cfg(unix)]
#[test]
fn what_a_program_left_is_not_the_tests_own_when_it_moves() {
    let b = Bench::new();
    let build = "fs.rmSync(j('big'), { force: true }); cp.execFileSync('dd', ['if=/dev/zero', 'of=big', 'bs=1', 'count=1', 'seek=314572800'], { cwd: j('.'), stdio: 'ignore' });";
    let ask = "fs.writeFileSync(j('../ask'), ''); while (fs.existsSync(j('../ask')));";
    let put = |n: u64| {
        let big = std::fs::File::create(b.root().join("big")).unwrap();
        big.set_len(300 * 1024 * 1024 + n).unwrap();
    };
    put(5);
    b.case("t.test.mjs", build);
    heard(&b, "t.test.mjs");
    b.case("t.test.mjs", &format!("{build} {ask}"));
    std::thread::scope(|s| {
        let round = s.spawn(|| heard(&b, "t.test.mjs"));
        let asked = b.root().join("../ask");
        while !asked.exists() && !round.is_finished() {
            std::thread::yield_now();
        }
        put(7);
        std::fs::remove_file(asked).unwrap();
        round.join().unwrap();
    });
    b.case(
        "t.test.mjs",
        "fs.renameSync(j('big'), j('x')); cp.execFileSync('true'); fs.renameSync(j('x'), j('big'));",
    );
    heard(&b, "t.test.mjs");
    b.case("t.test.mjs", "fs.rmSync(j('big'));");
    let said = heard(&b, "t.test.mjs").1;
    assert!(
        said.iter().any(|t| t.contains("could not be kept")),
        "{said:?}"
    );
}

/// One that is run at the end of a round can change what another was used again on.
#[test]
fn the_end_of_a_round_is_asked_until_nothing_comes_back() {
    let b = Bench::new();
    let far = b.dir.path().join("far.txt");
    std::fs::write(&far, "1").unwrap();
    let head = "import test from 'node:test'; import fs from 'node:fs';";
    let reads = "const far = fs.readFileSync('../far.txt', 'utf8');";
    b.put("a.test.mjs", &format!("{head}\ntest('a', () => {{ {reads} if (far === '2') fs.writeFileSync('data.txt', 'other'); }});\n"));
    b.put("b.test.mjs", &format!("{head}\ntest('b', () => {{ if (fs.readFileSync('data.txt', 'utf8') === 'other') throw Error('red'); }});\n"));
    b.put(
        "c.test.mjs",
        &format!("{head}\ntest('c', () => {{ {reads} }});\n"),
    );
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let all = p.list(&[]).unwrap();
    let opts = Opts::new(Level::Dev);
    let mut names = Vec::new();
    for round in 0..2 {
        let mut r = p.round();
        for i in &all {
            let s = r.one(i, &opts, &mut |_| {}).unwrap().state;
            assert_eq!(s, if round == 0 { "bit" } else { "reused" });
        }
        if round == 1 {
            std::fs::write(&far, "2").unwrap();
        }
        loop {
            let again = r.end();
            assert_eq!(r.end(), again, "asked twice, and none was run");
            let Some(i) = again.first() else { break };
            let state = r.one(i, &opts, &mut |_| {}).unwrap().state;
            names.push(format!("{} {state}", i.file));
        }
    }
    assert_eq!(
        names,
        ["a.test.mjs bit", "c.test.mjs bit", "b.test.mjs miss"]
    );
}

/// Nobody knows which project a test had that ran while it was changed.
#[test]
fn a_project_that_changed_in_the_round_is_not_what_it_was() {
    let b = Bench::new();
    for f in ["a.test.mjs", "z.test.mjs"] {
        b.put(f, "import test from 'node:test'; test('x', () => {});\n");
    }
    let mut p = Project::open(&b.root(), &b.state()).unwrap();
    let z = p.item("z.test.mjs", Runner::Node).unwrap();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let opts = Opts::new(Level::Dev);
    for change in [true, false] {
        let mut r = p.round();
        r.one(&z, &opts, &mut |_| {}).unwrap();
        if change {
            b.put("data.txt", "in between\n");
        }
        assert_eq!(r.one(&i, &opts, &mut |_| {}).unwrap().state, "bit");
        assert!(r.end().is_empty());
        b.put("data.txt", "one\n");
        let a = p.why(&i, Level::Dev).unwrap();
        assert_eq!(a.reuse, !change, "{a:?}");
    }
}
