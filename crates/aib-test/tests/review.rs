//! The false greens a review found (2026-12-22), each kept as a question: the test passes, one
//! thing is changed, a real run would now be red (or do something else), and the answer has to
//! be "run". `tests/node.rs` has the ones asked from the start.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Level, Opts, Project, Runner};
use std::path::Path;
use Op::{Dir, Gone, Link, Put};

const HEAD: &str = "import { test, mock } from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs';
import path from 'node:path'; import os from 'node:os'; import cp from 'node:child_process'; import { createRequire } from 'node:module';
const R = path.dirname(import.meta.dirname); const require = createRequire(import.meta.url); const j = (...a) => path.join(R, ...a);
const child = (args, o = {}) => { const r = cp.spawnSync(process.execPath, args, { cwd: R, encoding: 'utf8', ...o }); assert.equal(r.status, 0, r.stderr); };
const no = (f) => { try { return f(); } catch { return 'none'; } };
";

/// One thing done to the project.
enum Op {
    Put(&'static str, &'static str),
    /// A link here, saying that. Whatever was there goes.
    Link(&'static str, &'static str),
    Dir(&'static str),
    Gone(&'static str),
}

fn put(root: &Path, f: &str, text: &str) {
    let p = root.join(f);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn gone(p: &Path) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p).unwrap(),
        Ok(_) => std::fs::remove_file(p).unwrap(),
        Err(_) => {}
    }
}

#[cfg(unix)]
fn link(to: &str, at: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[cfg(windows)]
fn link(to: &str, at: &Path) {
    // needs the developer mode every GitHub runner has
    let to = to.replace('/', "\\");
    let dir = at.parent().unwrap().join(&to).is_dir();
    let r = if dir {
        std::os::windows::fs::symlink_dir(&to, at)
    } else {
        std::os::windows::fs::symlink_file(&to, at)
    };
    r.unwrap();
}

fn act(root: &Path, ops: &[Op]) {
    for o in ops {
        match o {
            Put(f, t) => put(root, f, t),
            Link(f, to) => {
                let at = root.join(f);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                gone(&at);
                link(to, &at);
            }
            Dir(f) => std::fs::create_dir_all(root.join(f)).unwrap(),
            Gone(f) => gone(&root.join(f)),
        }
    }
}

type Case = (&'static str, &'static [Op], &'static str, &'static [Op]);

/// Name, what is there, the body of the one case, what is changed then.
fn ask(cases: &[Case]) {
    let mut wrong = Vec::new();
    for (name, there, body, change) in cases {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("p");
        put(&root, "data.txt", "one");
        put(&root, "d/x", "1");
        act(&root, there);
        put(
            &root,
            "tests/t.test.mjs",
            &format!("{HEAD}test('t', async (t) => {{ {body} }});\n"),
        );
        let state = d.path().join("state");
        let mut p = Project::open(&root, &state).unwrap();
        let i = p.item("tests/t.test.mjs", Runner::Node).unwrap();
        let r = p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
        if r.state != "bit" {
            wrong.push(format!("{name}: first {} {:?}", r.why, r.fails));
        }
        act(&root, change);
        let a = Project::open(&root, &state)
            .unwrap()
            .why(&i, Level::Dev)
            .unwrap();
        if a.reuse {
            wrong.push(format!("{name}: used again"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const V12: &[Op] = &[
    Put("v1/x.js", "module.exports=1"),
    Put("v2/x.js", "module.exports=2"),
    Put("v1/index.js", "module.exports=1"),
    Put("v2/index.js", "module.exports=2"),
    Link("cur", "v1"),
    Link("node_modules/pkg", "../v1"),
];

#[test]
fn what_a_thing_is_like() {
    ask(&[
        ("size", &[], "assert.equal(fs.statSync(j('data.txt')).size, 3);", &[Put("data.txt", "longer")]),
        ("kind of an entry", &[], "assert.ok(fs.readdirSync(j('d'), { withFileTypes: true })[0].isFile());", &[Gone("d/x"), Dir("d/x")]),
        ("kind by opendir", &[], "const o = fs.opendirSync(j('d')); assert.ok(o.readSync().isFile()); o.closeSync();", &[Gone("d/x"), Dir("d/x")]),
        ("a handle's stat", &[], "const h = await fs.promises.open(j('data.txt')); await h.stat(); await h.close();", &[]),
        ("free space", &[], "fs.statfsSync(R);", &[]),
        ("the time of its own scratch", &[], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.statSync(p).mtimeMs; fs.rmdirSync(p);", &[]),
    ]);
}

#[cfg(unix)]
#[test]
fn rights() {
    use std::os::unix::fs::PermissionsExt as _;
    for body in [
        "assert.equal(fs.statSync(j('data.txt')).mode & 0o111, 0);",
        "assert.throws(() => fs.accessSync(j('data.txt'), fs.constants.X_OK));",
    ] {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("p");
        put(&root, "data.txt", "one");
        put(
            &root,
            "tests/t.test.mjs",
            &format!("{HEAD}test('t', () => {{ {body} }});\n"),
        );
        let state = d.path().join("state");
        let mut p = Project::open(&root, &state).unwrap();
        let i = p.item("tests/t.test.mjs", Runner::Node).unwrap();
        let r = p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
        assert_eq!(r.state, "bit", "{r:#?}");
        assert!(p.why(&i, Level::Dev).unwrap().reuse, "{body}");
        let f = root.join("data.txt");
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!p.why(&i, Level::Dev).unwrap().reuse, "{body}");
    }
}

#[test]
fn links_that_say_something_else() {
    let to2: &[Op] = &[Link("cur", "v2"), Link("node_modules/pkg", "../v2")];
    ask(&[
        (
            "a file",
            &[Put("b", "two"), Link("l", "data.txt")],
            "assert.equal(fs.readFileSync(j('l'), 'utf8'), 'one');",
            &[Link("l", "b")],
        ),
        (
            "a module",
            &[
                Put("v1.mjs", "export default 1"),
                Put("v2.mjs", "export default 2"),
                Link("cur.mjs", "v1.mjs"),
            ],
            "assert.equal((await import('../cur.mjs')).default, 1);",
            &[Link("cur.mjs", "v2.mjs")],
        ),
        (
            "a folder on the way",
            V12,
            "assert.equal(require('../cur/x.js'), 1);",
            to2,
        ),
        (
            "a linked package",
            V12,
            "assert.equal(require('pkg'), 1);",
            to2,
        ),
        (
            "realpath",
            V12,
            "assert.equal(path.basename(fs.realpathSync(j('cur'))), 'v1');",
            to2,
        ),
        (
            "realpath.native",
            V12,
            "assert.equal(path.basename(fs.realpathSync.native(j('cur'))), 'v1');",
            to2,
        ),
        (
            "no link any more",
            &[Link("l", "data.txt")],
            "assert.ok(fs.lstatSync(j('l')).isSymbolicLink());",
            &[Gone("l"), Put("l", "one")],
        ),
        (
            "up from a link",
            &[
                Put("other/sub/z", ""),
                Put("other/v.txt", "1"),
                Put("v.txt", "9"),
                Link("l", "other/sub"),
            ],
            "fs.readFileSync(R + '/l/../v.txt', 'utf8');",
            &[Put("other/v.txt", "2")],
        ),
    ]);
}

const IMPORTS: Op = Put(
    "package.json",
    r##"{"imports":{"#x":"./x.mjs","#p":"pkg"}}"##,
);

#[test]
fn modules_that_were_not_there() {
    let pkg: &[Op] = &[Put("node_modules/pkg/index.js", "module.exports=1")];
    ask(&[
        (
            "#x",
            &[IMPORTS, Put("lib/a.mjs", "import '#x'")],
            "await assert.rejects(import('../lib/a.mjs'));",
            &[Put("x.mjs", "")],
        ),
        (
            "#x to a package",
            &[IMPORTS, Put("lib/a.mjs", "import '#p'")],
            "await assert.rejects(import('../lib/a.mjs'));",
            pkg,
        ),
        (
            "exports",
            &[Put(
                "node_modules/pkg/package.json",
                r#"{"exports":{"./s":"./dist/s.js"}}"#,
            )],
            "await assert.rejects(import('pkg/s'));",
            &[Put("node_modules/pkg/dist/s.js", "")],
        ),
        (
            "exports by require",
            &[Put(
                "node_modules/pkg/package.json",
                r#"{"exports":"./dist/s.js"}"#,
            )],
            "assert.throws(() => require('pkg'));",
            &[Put("node_modules/pkg/dist/s.js", "")],
        ),
        (
            "a package",
            &[],
            "assert.throws(() => require('pkg'));",
            pkg,
        ),
        (
            "a package that was empty",
            &[Put("node_modules/pkg/README", "")],
            "assert.throws(() => require('pkg'));",
            pkg,
        ),
        (
            "by a URL",
            &[],
            "await assert.rejects(import('../a%20b.mjs'));",
            &[Put("a b.mjs", "")],
        ),
        (
            "with a query",
            &[],
            "await assert.rejects(import('../ab.mjs?x=1'));",
            &[Put("ab.mjs", "")],
        ),
        (
            "a child's main",
            &[],
            "assert.equal(cp.spawnSync(process.execPath, ['nope.js'], { cwd: R }).status, 1);",
            &[Put("nope.js", "")],
        ),
    ]);
}

#[test]
fn modules_found_somewhere_nearer() {
    ask(&[
        (
            "an empty one nearer",
            &[
                Put("node_modules/pkg/index.js", "module.exports=1"),
                Put("lib/a.js", "module.exports=require('pkg')"),
                Put("lib/node_modules/pkg/README", ""),
            ],
            "assert.equal(require('../lib/a.js'), 1);",
            &[Put("lib/node_modules/pkg/index.js", "module.exports=2")],
        ),
        (
            "#p nearer",
            &[
                IMPORTS,
                Put("node_modules/pkg/index.js", "module.exports=1"),
                Put("lib/a.mjs", "export { default } from '#p'"),
            ],
            "assert.equal((await import('../lib/a.mjs')).default, 1);",
            &[Put("package.json", r##"{"imports":{"#p":"./x.mjs"}}"##)],
        ),
        (
            "another condition",
            &[
                Put(
                    "node_modules/pkg/package.json",
                    r#"{"exports":{"node":"./a.js"}}"#,
                ),
                Put("node_modules/pkg/a.js", "module.exports=1"),
            ],
            "assert.equal(require('pkg'), 1);",
            &[Put(
                "node_modules/pkg/package.json",
                r#"{"exports":"./b.js"}"#,
            )],
        ),
    ]);
}

#[test]
fn modules_asked_for_by_name_only() {
    ask(&[
        ("resolve", &[], "assert.equal(no(() => require.resolve('../x')), 'none');", &[Put("x.js", "")]),
        ("resolve, another ending", &[Put("x.json", "{}")], "assert.equal(path.basename(require.resolve('../x')), 'x.json');", &[Put("x.js", "")]),
        ("resolve a package", &[Put("node_modules/pkg/package.json", r#"{"main":"a.js"}"#), Put("node_modules/pkg/a.js", ""), Put("node_modules/pkg/b.js", "")], "assert.equal(path.basename(require.resolve('pkg')), 'a.js');", &[Put("node_modules/pkg/package.json", r#"{"main":"b.js"}"#)]),
        ("resolve elsewhere", &[], "assert.equal(no(() => require.resolve('pkg', { paths: [j('d')] })), 'none');", &[Put("d/node_modules/pkg/index.js", "")]),
        ("_findPath", &[], "assert.equal(require('module')._findPath('./zz', [j('d')]), false);", &[Put("d/zz.js", "")]),
        ("findPackageJSON", &[], "const m = await import('node:module'); no(() => m.findPackageJSON('pkg', import.meta.url));", &[Put("node_modules/pkg/package.json", "{}")]),
        ("import.meta.resolve", &[], "assert.equal(no(() => import.meta.resolve('pkg')), 'none');", &[Put("node_modules/pkg/index.js", "")]),
    ]);
}

#[test]
fn folders_that_were_there_before() {
    ask(&[
        ("a folder left by the last run", &[], "const p = path.join(R, '..', 'fixed'); fs.mkdirSync(p); fs.writeFileSync(path.join(p, 'a'), '1');", &[]),
        ("asked before it was made", &[], "const p = path.join(R, '..', 'fixed'); const had = fs.existsSync(path.join(p, 'c')); fs.mkdirSync(p, { recursive: true }); fs.writeFileSync(path.join(p, 'c'), '1'); assert.equal(had, false);", &[]),
        ("a mkdir that failed", &[], "assert.throws(() => fs.mkdirSync(j('d')), /EEXIST/);", &[Gone("d")]),
        ("a mkdir with no parent", &[], "assert.throws(() => fs.mkdirSync(j('no', 'x')), /ENOENT/);", &[Dir("no")]),
    ]);
}

#[test]
fn a_node_that_reads_more_than_its_script() {
    ask(&[
        ("--env-file", &[Put(".env", "A=1"), Put("c.js", "process.exit(process.env.A==='1'?0:1)")], "child(['--env-file=.env', 'c.js']);", &[Put(".env", "A=2")]),
        ("--test", &[Put("sub/a.test.js", "require('node:test')('x',()=>{})")], "child(['--test', 'sub/a.test.js']);", &[]),
        ("--check", &[Put("c.js", "1")], "child(['--check', 'c.js']);", &[Put("c.js", "(((")]),
        ("--run", &[Put("package.json", r#"{"scripts":{"x":"exit 0"}}"#)], "child(['--run', 'x']);", &[Put("package.json", r#"{"scripts":{"x":"exit 1"}}"#)]),
        ("-r", &[Put("pre.cjs", "globalThis.A=1"), Put("c.js", "process.exit(globalThis.A===1?0:1)")], "child(['-r', './pre.cjs', 'c.js']);", &[Put("pre.cjs", "")]),
        ("fork", &[Put("c.js", "process.exit(require('fs').readFileSync('data.txt','utf8')==='one'?0:1)")], "const c = cp.fork(j('c.js'), { cwd: R }); assert.equal(await new Promise((r) => c.on('exit', r)), 0);", &[Put("data.txt", "2")]),
        ("without our settings", &[Put("c.js", "process.exit(require('fs').readFileSync('data.txt','utf8')==='one'?0:1)")], "delete process.env.AIB_TEST_TRACE; child(['c.js']);", &[Put("data.txt", "2")]),
        ("node:test's run()", &[Put("sub/a.js", "require('node:test')('x',()=>{if(require('fs').readFileSync('data.txt','utf8')!=='one')throw 1})")], "const { run } = await import('node:test'); let n = 0; for await (const e of run({ files: [j('sub/a.js')], cwd: R })) if (e.type === 'test:pass') n++; assert.ok(n > 0);", &[Put("data.txt", "2")]),
    ]);
}

#[test]
fn the_clock_and_chance_by_another_door() {
    ask(&[
        ("mock Date.now", &[], "mock.method(Date, 'now'); Date.now();", &[]),
        ("mock Math.random", &[], "mock.method(Math, 'random'); Math.random();", &[]),
        ("mock.fn of it", &[], "mock.fn(Math.random)();", &[]),
        ("timeOrigin", &[], "performance.timeOrigin;", &[]),
        ("toJSON", &[], "performance.toJSON();", &[]),
        ("a mark", &[], "performance.mark('a');", &[]),
        ("an event", &[], "new Event('x').timeStamp;", &[]),
        ("the constructor of a date", &[], "new (Object.getPrototypeOf(new Date(0)).constructor)();", &[]),
        ("a fixed port", &[], "const net = await import('node:net'); const s = net.createServer(); await new Promise((r) => s.listen(45673, '127.0.0.1', r)); s.close();", &[]),
        ("a report", &[], "process.report.getReport();", &[]),
    ]);
}

#[test]
fn a_working_folder_that_is_made_up() {
    ask(&[(
        "mock cwd",
        &[],
        "mock.method(process, 'cwd', () => '/fake'); assert.equal(fs.readFileSync('data.txt', 'utf8'), 'one');",
        &[Put("data.txt", "2")],
    )]);
}

#[test]
fn a_person_s_own_setup_file_is_an_input() {
    // NODE_OPTIONS is asked of the whole program, so this one runs the command
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("p");
    put(&root, "setup.cjs", "globalThis.S = 1;");
    put(
        &root,
        "t.test.mjs",
        &format!("{HEAD}test('t', () => assert.equal(globalThis.S, 1));\n"),
    );
    let run = |act: &str| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_aib-test"))
            .args([act, "--json", "--root", "."])
            .current_dir(&root)
            .env("EZ2_AIB_STATE_ROOT", d.path().join("s"))
            .env("NODE_OPTIONS", "--require ./setup.cjs")
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    assert!(run("run").contains("\"bit\""));
    assert!(run("why").contains("\"reused\""));
    put(&root, "setup.cjs", "globalThis.S = 2;");
    let a = run("why");
    assert!(a.contains("file-changed") && a.contains("setup.cjs"), "{a}");
}
