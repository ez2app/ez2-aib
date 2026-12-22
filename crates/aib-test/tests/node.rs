//! The twelve questions every way of recording has to answer (1.x docs/SPEC-shadow-adapter-1004.md
//! §5, `test-verify-adapter-conformance-1004.py`), the three ways 1.x called a red one green, and
//! what was found hard since. Each really runs a test, changes one thing and asks again.
//!
//! They need a Node with `module.registerHooks` (22.15 and up). An older one is told apart: with
//! it every answer is "run", which is safe and not what is asked here.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Answer, Item, Level, Opts, Project, Row, Runner, State, Stop};
use std::path::Path;

const HEAD: &str =
    "import test from 'node:test'; import assert from 'node:assert'; import fs from 'node:fs';
import path from 'node:path'; import os from 'node:os'; import net from 'node:net';
import cp from 'node:child_process'; import { fileURLToPath } from 'node:url';
const R = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
";

struct Bench {
    dir: tempfile::TempDir,
}

fn git(at: &Path, args: &[&str]) {
    let o = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(at)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

impl Bench {
    /// A project of one commit with the files the questions use.
    fn new() -> Self {
        let b = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        for (f, text) in [
            ("data.txt", "ok\n"),
            ("other.txt", "o\n"),
            ("x.txt", "x\n"),
            ("d/one", "1"),
            ("package.json", "{\"name\":\"p\"}\n"),
        ] {
            b.put(f, text);
        }
        git(&b.root(), &["init", "-q"]);
        b.commit();
        b
    }

    fn root(&self) -> std::path::PathBuf {
        self.dir.path().join("p")
    }

    fn put(&self, f: &str, text: &str) {
        let p = self.root().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn commit(&self) {
        git(&self.root(), &["add", "-A"]);
        git(&self.root(), &["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn open(&self) -> Project {
        Project::open(&self.root(), &self.dir.path().join("state")).unwrap()
    }

    /// `tests/t.test.mjs` with this body in one case.
    fn case(&self, body: &str) -> Item {
        self.file(&format!("{HEAD}test('x', async () => {{\n{body}\n}});\n"))
    }

    fn file(&self, text: &str) -> Item {
        self.put("tests/t.test.mjs", text);
        self.item()
    }

    fn item(&self) -> Item {
        self.open().item("tests/t.test.mjs", Runner::Node).unwrap()
    }

    fn run(&self) -> Row {
        self.open()
            .run_one(&self.item(), &Opts::new(Level::Dev), &mut |_| {})
            .unwrap()
    }

    /// Run it and it is green.
    fn first(&self) -> Row {
        let r = self.run();
        assert_eq!(r.state, "bit", "{r:#?}");
        r
    }

    fn why(&self) -> Answer {
        self.open().why(&self.item(), Level::Dev).unwrap()
    }

    fn same(&self) {
        let a = self.why();
        assert!(a.reuse, "{} {:?}", a.why, a.detail);
    }

    /// It has to run again, for this reason, about this.
    fn runs(&self, why: &str, about: &str) {
        let a = self.why();
        assert_eq!(a.why, why, "{:?}", a.detail);
        assert!(
            a.detail.iter().any(|d| d.contains(about)),
            "{:?} has no {about}",
            a.detail
        );
    }
}

#[test]
fn a1_a_file_it_read_changed() {
    let b = Bench::new();
    b.case("assert.ok(fs.readFileSync(path.join(R, 'data.txt'), 'utf8'));");
    b.first();
    b.same();
    b.put("data.txt", "ok\nmore\n");
    b.runs("file-changed", "data.txt");
}

#[test]
fn a2_a_file_it_did_not_read_changed() {
    let b = Bench::new();
    b.case("assert.ok(fs.readFileSync(path.join(R, 'data.txt'), 'utf8'));");
    b.first();
    b.put("other.txt", "changed\n");
    b.same();
}

#[test]
fn a3_a_file_it_asked_for_is_there_now() {
    let b = Bench::new();
    b.case("fs.existsSync(path.join(R, 'later.txt'));");
    b.first();
    b.same();
    b.put("later.txt", "now\n");
    b.runs("new-file", "later.txt");
}

#[test]
fn a4_a_folder_it_listed_grew() {
    let b = Bench::new();
    b.case("assert.ok(Array.isArray(fs.readdirSync(path.join(R, 'd'))));");
    b.first();
    b.same();
    b.put("d/two", "2");
    b.runs("folder-changed", "d");
}

#[test]
fn a5_what_a_node_it_started_read_changed() {
    let b = Bench::new();
    b.case(
        "const r = cp.spawnSync(process.execPath, ['-e', \"require('fs').readFileSync(process.argv[1])\", \
         path.join(R, 'x.txt')], { stdio: 'ignore' }); assert.equal(r.status, 0);",
    );
    b.first();
    b.same();
    b.put("x.txt", "y\n");
    b.runs("file-changed", "x.txt");
}

#[test]
fn a6_a_program_that_cannot_be_followed() {
    let b = Bench::new();
    b.case("assert.equal(cp.spawnSync('git', ['--version']).status, 0);");
    b.first();
    b.runs("cannot-tell", "program:git");
}

#[test]
fn a7_a_node_it_started_was_killed() {
    let b = Bench::new();
    b.case("cp.spawnSync(process.execPath, ['-e', \"process.kill(process.pid, 'SIGKILL')\"]);");
    b.first();
    b.runs("cannot-tell", "ended-early");
}

#[test]
fn a8_the_network() {
    let b = Bench::new();
    // the port of another process on this machine
    b.case(
        "const srv = cp.spawn(process.execPath, ['-e', \"const s = require('net').createServer((k) => { k.on('error', () => {}); \"
          + \"k.resume(); k.on('end', () => process.exit(0)); }); s.listen(0, '127.0.0.1', () => console.log(s.address().port));\"],
          { stdio: ['ignore', 'pipe', 'inherit'] });
        const exited = new Promise((res) => srv.on('exit', res));
        const port = await new Promise((res) => srv.stdout.once('data', (d) => res(Number(String(d).trim()))));
        await new Promise((res) => { const c = net.connect(port, '127.0.0.1', () => c.end()); c.on('error', () => {}); c.on('close', res); });
        await exited;",
    );
    b.first();
    b.runs("cannot-tell", "network");
}

#[test]
fn a8b_a_server_of_its_own_is_not_the_network() {
    let b = Bench::new();
    b.case(
        "const s = net.createServer((k) => k.end('hi')); await new Promise((r) => s.listen(0, '127.0.0.1', r));
        await new Promise((r) => { const c = net.connect(s.address().port, '127.0.0.1'); c.resume(); c.on('close', r); }); s.close();",
    );
    b.first();
    b.same();
}

#[test]
fn a9_its_own_scratch() {
    let b = Bench::new();
    b.case(
        "const d = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.writeFileSync(path.join(d, 'w.txt'), 'hi');
        assert.equal(fs.readFileSync(path.join(d, 'w.txt'), 'utf8'), 'hi'); fs.rmSync(d, { recursive: true });",
    );
    b.first();
    b.same();
}

#[test]
fn a10_a_tracked_file_it_changed_is_red_and_put_back() {
    let b = Bench::new();
    b.case("fs.writeFileSync(path.join(R, 'data.txt'), 'changed by test\\n');");
    b.commit();
    let r = b.run();
    assert_eq!(
        (r.state.as_str(), r.why.as_str()),
        ("miss", "changed-project")
    );
    assert_eq!(r.fails[0].file.as_deref(), Some("data.txt"));
    assert_eq!(
        std::fs::read_to_string(b.root().join("data.txt")).unwrap(),
        "ok\n"
    );
    b.runs_again_red();
}

impl Bench {
    fn runs_again_red(&self) {
        assert_eq!(self.why().why, "last-not-green");
    }
}

#[test]
fn a10b_work_not_yet_committed_is_put_back_as_it_was() {
    let b = Bench::new();
    b.case("fs.rmSync(path.join(R, 'data.txt'));");
    b.commit();
    b.put("data.txt", "half done\n");
    assert_eq!(b.run().why, "changed-project");
    assert_eq!(
        std::fs::read_to_string(b.root().join("data.txt")).unwrap(),
        "half done\n"
    );
}

#[test]
fn a11_a_red_one_runs_again() {
    let b = Bench::new();
    b.case("assert.equal(1, 2);");
    let r = b.run();
    assert_eq!((r.state.as_str(), r.why.as_str()), ("miss", "failed"));
    let f = &r.fails[0];
    assert_eq!(
        (f.file.as_deref(), f.line),
        (Some("tests/t.test.mjs"), Some(6))
    );
    assert_eq!(
        (f.expected.as_deref(), f.actual.as_deref()),
        (Some("2"), Some("1"))
    );
    b.runs_again_red();
}

/// The green of `b` as if it had run two days before now.
fn two_days_ago(b: &Bench) {
    let mut rows = 0;
    for f in walk(&b.dir.path().join("state")) {
        if f.extension().is_some_and(|e| e == "jsonl") {
            let mut out = String::new();
            for l in std::fs::read_to_string(&f).unwrap().lines() {
                let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
                let at = aib_ledger::envelope::parse_rfc3339_ms(v["at"].as_str().unwrap()).unwrap();
                v["at"] = aib_ledger::envelope::rfc3339_ms(at - 50 * 3_600_000).into();
                out += &format!("{v}\n");
                rows += 1;
            }
            std::fs::write(&f, out).unwrap();
        }
    }
    assert!(rows > 0);
}

fn walk(d: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p))
        } else {
            out.push(p)
        }
    }
    out
}

#[test]
fn a12_a_day_in_a_file_it_read_went_by() {
    let b = Bench::new();
    let now = i64::try_from(std::time::UNIX_EPOCH.elapsed().unwrap().as_millis()).unwrap();
    let yesterday = aib_ledger::envelope::rfc3339_ms(now - 86_400_000);
    b.put(
        "due.json",
        &format!("{{\"expires_at\":\"{}\"}}\n", &yesterday[..10]),
    );
    b.case("assert.ok(fs.readFileSync(path.join(R, 'due.json'), 'utf8'));");
    b.first();
    b.same();
    two_days_ago(&b);
    b.runs("date-passed", "due.json");
}

// ── the three that deceived 1.x ──

#[test]
fn h1_a_database_read_through_node_sqlite() {
    let b = Bench::new();
    b.case(
        "const { DatabaseSync } = await import('node:sqlite'); const db = new DatabaseSync(path.join(R, 'x.db'), { readOnly: true });
        assert.equal(db.prepare('select n from t').get().n, 1);",
    );
    let set = |n: u8| {
        let js = format!(
            "const {{DatabaseSync}}=require('node:sqlite');const d=new DatabaseSync('x.db');\
             d.exec('drop table if exists t;create table t(n);insert into t values({n})')"
        );
        let o = std::process::Command::new("node")
            .args(["-e", &js])
            .current_dir(b.root())
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    set(1);
    b.first();
    b.runs("cannot-tell", "builtin:sqlite");
    set(2);
    assert_eq!(b.run().state, "miss");
}

#[test]
fn h2_a_file_that_is_loaded_first() {
    let b = Bench::new();
    b.put("src/foo/index.js", "module.exports = 1;\n");
    b.put("src/use.js", "module.exports = require('./foo');\n");
    b.file(&format!(
        "{HEAD}import n from '../src/use.js';\ntest('x', () => assert.equal(n, 1));\n"
    ));
    b.first();
    b.same();
    b.put("src/foo.js", "module.exports = 2;\n");
    b.runs("new-file", "src/foo");
    assert_eq!(b.run().state, "miss");
}

#[test]
fn h3_a_nearer_node_modules() {
    let b = Bench::new();
    b.put("node_modules/dep/index.js", "module.exports = 1;\n");
    b.put("src/use.js", "module.exports = require('dep');\n");
    b.file(&format!(
        "{HEAD}import n from '../src/use.js';\ntest('x', () => assert.equal(n, 1));\n"
    ));
    b.first();
    b.same();
    b.put("src/node_modules/dep/index.js", "module.exports = 2;\n");
    b.runs("new-file", "src/node_modules/dep");
    assert_eq!(b.run().state, "miss");
}

// ── modules, further ──

/// The files there, what loads one of them, and the one that is written then.
type Found<'a> = (&'a [(&'a str, &'a str)], &'a str, (&'a str, &'a str));

#[test]
fn every_way_a_module_is_found_can_change() {
    // what is there, what loads it, what is changed then, and what it is about
    let cases: [Found; 7] = [
        (
            &[
                ("node_modules/dep/package.json", "{\"main\":\"lib\"}"),
                ("node_modules/dep/lib/index.js", "module.exports=1"),
            ],
            "require('dep')",
            ("node_modules/dep/lib.js", "module.exports=2"),
        ),
        (
            &[
                ("node_modules/dep/package.json", "{\"main\":\"gone.js\"}"),
                ("node_modules/dep/index.js", "module.exports=1"),
            ],
            "require('dep')",
            ("node_modules/dep/gone.js", "module.exports=2"),
        ),
        (
            &[("node_modules/dep/index.js", "module.exports=1")],
            "require('dep')",
            ("node_modules/dep/package.json", "{\"main\":\"other.js\"}"),
        ),
        (
            &[
                ("node_modules/dep/package.json", "{\"exports\":\"./a.js\"}"),
                ("node_modules/dep/a.js", "module.exports=1"),
                ("node_modules/dep/b.js", "module.exports=2"),
            ],
            "require('dep')",
            ("node_modules/dep/package.json", "{\"exports\":\"./b.js\"}"),
        ),
        (
            &[
                ("node_modules/dep/index.js", ""),
                ("node_modules/dep/sub/index.js", "module.exports=1"),
            ],
            "require('dep/sub')",
            ("node_modules/dep/sub.js", "module.exports=2"),
        ),
        (
            &[("src/a.json", "1")],
            "require('./a')",
            ("src/a.js", "module.exports=2"),
        ),
        (
            &[("src/a.js", "module.exports=1")],
            "require('./a.js')",
            ("src/package.json", "{\"type\":\"module\"}"),
        ),
    ];
    for (there, load, (f, text)) in cases {
        let b = Bench::new();
        for (f, text) in there {
            b.put(f, text);
        }
        b.put("src/use.js", &format!("module.exports = {load};\n"));
        b.file(&format!(
            "{HEAD}import n from '../src/use.js';\ntest('x', () => assert.equal(n, 1));\n"
        ));
        b.first();
        b.same();
        b.put(f, text);
        assert!(!b.why().reuse, "{load} then {f}");
    }
}

#[test]
fn a_typescript_test_and_what_it_imports() {
    let b = Bench::new();
    b.put(
        "src/cart.ts",
        "export const total = (n: number): number => n * 2;\n",
    );
    b.put(
        "tests/cart.test.ts",
        "import test from 'node:test'; import assert from 'node:assert';\nimport { total } from '../src/cart.ts';\n\
         test('doubles', () => { const n: number = 2; assert.equal(total(n), 4); });\n",
    );
    let mut p = b.open();
    let i = p.item("tests/cart.test.ts", Runner::Node).unwrap();
    let r = p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
    assert_eq!(r.state, "bit", "{r:#?}");
    assert!(p.why(&i, Level::Dev).unwrap().reuse);
    b.put(
        "src/cart.ts",
        "export const total = (n: number): number => n * 3;\n",
    );
    assert_eq!(b.open().why(&i, Level::Dev).unwrap().why, "file-changed");
}

// ── what cannot be told ──

#[test]
fn everything_that_is_not_seen_through_is_said() {
    for (body, about) in [
        ("Date.now();", "clock"),
        ("new Date();", "clock"),
        ("Date();", "clock"),
        ("performance.now();", "clock"),
        ("process.hrtime.bigint();", "clock"),
        ("process.hrtime();", "clock"),
        ("new Intl.DateTimeFormat('en').format();", "clock"),
        ("Math.random();", "random"),
        ("(await import('node:crypto')).randomUUID();", "random"),
        ("crypto.getRandomValues(new Uint8Array(4));", "random"),
        ("(await import('node:crypto')).getRandomValues(new Uint8Array(4));", "random"),
        ("os.hostname();", "machine"),
        ("await fetch('http://127.0.0.1:4999/').catch(() => {});", "network"),
        ("(await import('node:dns')).lookup('example.invalid', () => {});", "network"),
        ("cp.execSync('echo hi');", "program:sh"),
        ("cp.execFileSync('git', ['--version']);", "program:git"),
        ("await new Promise((r) => cp.exec('echo hi', r));", "program:"),
        ("cp.spawnSync(process.execPath, ['-e', '0'], { env: {} });", "program:node"),
        ("cp.spawnSync('git --version', { shell: true });", "program:sh"),
        ("const { Worker } = await import('node:worker_threads'); await new Promise((r) => new Worker('0', { eval: true }).on('exit', r));", "worker"),
        ("(await import('node:vm')).runInNewContext('Date.now()');", "vm-context"),
        ("await import('node:wasi').catch(() => {});", "builtin:wasi"),
        ("process.getBuiltinModule('node:sqlite');", "builtin:sqlite"),
        ("fs.linkSync(path.join(R, 'data.txt'), path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'w-')), 'l'));", "fs.linkSync"),
        ("fs.writeFileSync(path.join(R, 'made.txt'), 'x');", "writes-outside"),
        ("fs.mkdirSync(path.join(R, 'made'));", "writes-outside"),
        ("process.loadEnvFile(path.join(R, 'x.txt'));", "process.loadEnvFile"),
    ] {
        let b = Bench::new();
        b.case(body);
        b.first();
        let a = b.why();
        assert_eq!(a.why, "cannot-tell", "{body}");
        assert!(a.detail.iter().any(|d| d.contains(about)), "{body}: {:?} has no {about}", a.detail);
    }
}

#[test]
fn what_reads_nothing_new_is_used_again() {
    for body in [
        "new Date(0).toISOString(); new Date(2020, 1, 1); Date.UTC(2020, 1); Date.parse('2020-01-01');",
        "assert.ok(new Date(0) instanceof Date); assert.equal(new Date(0).constructor, Date);",
        "class D extends Date {} assert.ok(new D(0) instanceof D);",
        "await fs.promises.readFile(path.join(R, 'data.txt')); await fs.promises.readdir(path.join(R, 'd'));",
        "await new Promise((r) => fs.readFile(path.join(R, 'data.txt'), r));",
        "await new Promise((r) => fs.createReadStream(path.join(R, 'data.txt')).resume().on('close', r));",
        "const h = await fs.promises.open(path.join(R, 'data.txt')); await h.readFile(); await h.close();",
        "const { promisify } = await import('node:util'); await promisify(fs.readFile)(path.join(R, 'data.txt'));",
        "assert.equal(await (await import('node:util')).promisify(fs.exists)(path.join(R, 'data.txt')), true);",
        "await new Promise((r) => cp.spawn(process.execPath, ['-e', '0']).on('exit', r));",
        "await new Promise((r) => setTimeout(r, 5));",
        "process.exitCode = 0;",
        "const d = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.mkdirSync(path.join(d, 'a/b'), { recursive: true });
         fs.writeFileSync(path.join(d, 'a/b/c'), '1'); fs.renameSync(path.join(d, 'a/b/c'), path.join(d, 'z')); fs.rmSync(d, { recursive: true });",
    ] {
        let b = Bench::new();
        b.case(body);
        b.first();
        let a = b.why();
        assert!(a.reuse, "{body}: {} {:?}", a.why, a.detail);
    }
}

#[test]
fn what_it_reads_while_it_ends_counts_too() {
    let b = Bench::new();
    b.case("process.on('exit', () => fs.readFileSync(path.join(R, 'data.txt')));");
    b.first();
    b.same();
    b.put("data.txt", "2");
    b.runs("file-changed", "data.txt");
}

#[test]
fn a_file_changed_while_it_ran_is_no_record() {
    let b = Bench::new();
    // through a program we cannot follow it would be said anyway: here the same Node does it
    b.case(
        "const d = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.readFileSync(path.join(R, 'x.txt'));
        fs.writeFileSync(path.join(R, 'x.txt'), 'z'); fs.readFileSync(path.join(R, 'x.txt')); fs.writeFileSync(path.join(R, 'x.txt'), 'x\\n');",
    );
    b.commit();
    b.first();
    b.runs("cannot-tell", "changed-while-running");
}

// ── many at once ──

fn three(b: &Bench) {
    let t = |n: &str| {
        format!("{HEAD}test('x', () => {{ assert.equal(fs.readFileSync(path.join(R, '{n}'), 'utf8'), 'ok\\n'); }});\n")
    };
    b.put("tests/a.test.mjs", &t("data.txt"));
    b.put("tests/b.test.mjs", &t("x.txt")); // red: it holds x
    b.put("tests/c.test.mjs", &t("data.txt"));
}

fn states(b: &Bench, opts: &Opts, order: &[&str]) -> (Vec<String>, aib_test::Summary) {
    let mut p = b.open();
    let items: Vec<Item> = order
        .iter()
        .map(|f| {
            p.item(&format!("tests/{f}.test.mjs"), Runner::Node)
                .unwrap()
        })
        .collect();
    let mut said = Vec::new();
    let sum = p
        .run(&items, opts, &mut |e| {
            if let aib_test::Event::State(s) = e {
                said.push(format!("{} {}", &s.file[6..7], s.state));
            }
        })
        .unwrap();
    (said, sum)
}

#[test]
fn the_order_is_the_callers_and_every_change_is_said_once() {
    let b = Bench::new();
    three(&b);
    let (said, sum) = states(&b, &Opts::new(Level::Dev), &["b", "a", "c"]);
    assert_eq!(
        said,
        ["b wait", "b run", "b miss", "a wait", "a run", "a bit", "c wait", "c run", "c bit"]
    );
    assert_eq!((sum.total, sum.bit, sum.miss, sum.exit), (3, 2, 1, 1));
    let (said, _) = states(&b, &Opts::new(Level::Dev), &["a", "b", "c"]);
    assert_eq!(said, ["a reused", "b wait", "b run", "b miss", "c reused"]);
}

#[test]
fn it_can_stop_at_the_first_red_and_says_what_is_left() {
    let b = Bench::new();
    three(&b);
    let opts = Opts {
        stop: Stop::FirstRed,
        ..Opts::new(Level::Dev)
    };
    let (said, sum) = states(&b, &opts, &["b", "a", "c"]);
    assert_eq!(said, ["b wait", "b run", "b miss"]);
    assert_eq!((sum.wait, sum.miss, sum.exit), (2, 1, 1));
}

#[test]
fn a_release_runs_everything_and_puts_nothing_in_the_tests() {
    let b = Bench::new();
    b.put(
        "tests/a.test.mjs",
        &format!(
            "{HEAD}test('x', () => {{ assert.equal(process.env.AIB_TEST_TRACE, undefined); }});\n"
        ),
    );
    let (_, sum) = states(&b, &Opts::new(Level::Release), &["a"]);
    assert_eq!((sum.bit, sum.release_ok, sum.exit), (1, true, 0));
    let (said, sum) = states(&b, &Opts::new(Level::Release), &["a"]);
    assert_eq!(said, ["a wait", "a run", "a bit"]);
    assert!(sum.release_ok);
    // and an everyday run does not stand on it
    let p = &mut b.open();
    let i = p.item("tests/a.test.mjs", Runner::Node).unwrap();
    assert_eq!(
        p.why(&i, Level::Release).unwrap().why,
        "release",
        "it is not even asked"
    );
    assert_eq!(p.why(&i, Level::Dev).unwrap().why, "never-ran");
}

#[test]
fn fresh_runs_everything_once() {
    let b = Bench::new();
    b.put(
        "tests/a.test.mjs",
        &format!("{HEAD}test('x', () => {{}});\n"),
    );
    states(&b, &Opts::new(Level::Dev), &["a"]);
    let opts = Opts {
        fresh: true,
        ..Opts::new(Level::Dev)
    };
    assert_eq!(states(&b, &opts, &["a"]).0, ["a wait", "a run", "a bit"]);
    assert_eq!(states(&b, &Opts::new(Level::Dev), &["a"]).0, ["a reused"]);
}

#[test]
fn a_green_that_stopped_standing_during_the_round_is_run_after_all() {
    let b = Bench::new();
    let read = "assert.equal(fs.readFileSync(path.join(R, 'note'), 'utf8'), 'ok');";
    b.put("note", "ok"); // git does not follow it
    b.put(
        "tests/a.test.mjs",
        &format!("{HEAD}test('x', () => {{ {read} }});\n"),
    );
    states(&b, &Opts::new(Level::Dev), &["a"]);
    // c changes what a read
    b.put(
        "tests/c.test.mjs",
        &format!("{HEAD}test('x', () => {{ fs.writeFileSync(path.join(R, 'note'), 'no'); }});\n"),
    );
    let (said, sum) = states(&b, &Opts::new(Level::Dev), &["a", "c"]);
    assert_eq!(
        said,
        ["a reused", "c wait", "c run", "c bit", "a wait", "a run", "a miss"]
    );
    assert_eq!((sum.total, sum.bit, sum.miss), (2, 1, 1));
}

#[test]
fn too_long_is_stopped_and_is_no_answer() {
    let b = Bench::new();
    let i = b.case("await new Promise((r) => setTimeout(r, 60_000));");
    let opts = Opts {
        timeout: std::time::Duration::from_secs(1),
        ..Opts::new(Level::Dev)
    };
    let r = b.open().run_one(&i, &opts, &mut |_| {}).unwrap();
    assert_eq!(
        (r.state.as_str(), r.why.as_str()),
        (State::NoRun.code(), "timed-out")
    );
    b.runs_again_red();
}

#[test]
fn a_command_is_run_every_time() {
    let b = Bench::new();
    let mut p = b.open();
    let i = p
        .item(
            "data.txt",
            Runner::Command(vec![
                "node".into(),
                "-e".into(),
                "0".into(),
                "{file}".into(),
            ]),
        )
        .unwrap();
    let r = p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
    assert_eq!(r.state, "bit", "{r:#?}");
    let a = p.why(&i, Level::Dev).unwrap();
    assert_eq!(
        (a.why, a.detail),
        ("cannot-tell", vec!["no-recorder".to_owned()])
    );
}

#[test]
fn settings_are_kept_as_names_only() {
    let b = Bench::new();
    b.case("assert.ok(process.env.PATH);");
    b.first();
    let path = std::env::var("PATH").unwrap();
    for f in walk(&b.dir.path().join("state")) {
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).into_owned();
        assert!(!text.contains(&path), "{}", f.display());
    }
}

/// Ordinary things that were run again for no reason (second review, 2026-12-22).
#[test]
fn ordinary_tests_are_used_again() {
    const S: &str = "const http = await import('node:http'); const s = http.createServer((q, r) => r.end('{\"a\":1}')); await new Promise((r) => s.listen(0, r)); const P = s.address().port;";
    for body in [
        &*format!("{S} const r = await fetch('http://localhost:' + P); assert.deepEqual(await r.json(), {{ a: 1 }}); s.close(); s.closeAllConnections();"),
        "assert.equal(cp.execFileSync(process.execPath, ['-p', '1'], { encoding: 'utf8' }), '1\\n');",
        "assert.throws(() => cp.execFileSync(process.execPath, ['-e', 'process.exit(1)']));",
        "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.cpSync(path.join(R, 'd'), path.join(p, 'c'), { recursive: true }); assert.ok(fs.existsSync(path.join(p, 'c/one'))); fs.rmSync(p, { recursive: true });",
        "assert.equal(fs.readdirSync(path.join(R, 'd'), { recursive: true }).length, 1);",
        "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.writeFileSync(path.join(p, 'a'), ''); fs.symlinkSync('a', path.join(p, 'b')); fs.rmSync(p, { recursive: true });",
        "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); assert.ok(fs.statSync(p).isDirectory()); fs.rmdirSync(p);",
        "assert.deepEqual(await new Response('{\"a\":1}').json(), { a: 1 });",
    ] {
        let b = Bench::new();
        b.case(body);
        b.first();
        let a = b.why();
        assert!(a.reuse, "{body}: {} {:?}", a.why, a.detail);
    }
    // what a thing is, asked without its size or time, does not change with what is in it
    let b = Bench::new();
    b.case("assert.ok(fs.statSync(path.join(R, 'd')).isDirectory()); assert.ok(fs.statSync(path.join(R, 'data.txt')).isFile());");
    b.first();
    b.put("d/two", "2");
    b.put("data.txt", "other\n");
    b.same();
}
