//! The false greens a review found (2026-12-22), each kept as a question: the test passes, one
//! thing is changed, a real run would now be red (or do something else), and the answer has to
//! be "run". `tests/node.rs` has the ones asked from the start.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Level, Opts, Project, Runner};
use std::path::Path;
use Op::{Dir, Gone, Link, Mode, Pipe, Put, Socket};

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
    /// The other rights: a program, or no longer one.
    Mode(&'static str),
    /// A pipe here (Unix). Whatever was there goes.
    #[cfg_attr(windows, allow(dead_code))]
    Pipe(&'static str),
    /// A socket here (Unix).
    #[cfg_attr(windows, allow(dead_code))]
    Socket(&'static str),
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

#[cfg(unix)]
fn other_rights(p: &mut std::fs::Permissions) {
    use std::os::unix::fs::PermissionsExt as _;
    p.set_mode(p.mode() ^ 0o111);
}

#[cfg(windows)]
fn other_rights(p: &mut std::fs::Permissions) {
    p.set_readonly(!p.readonly());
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
            Mode(f) => {
                let at = root.join(f);
                let mut m = std::fs::metadata(&at).unwrap().permissions();
                other_rights(&mut m);
                std::fs::set_permissions(at, m).unwrap();
            }
            Pipe(f) => {
                let at = root.join(f);
                gone(&at);
                let made = std::process::Command::new("mkfifo").arg(at).status();
                assert!(made.unwrap().success());
            }
            #[cfg(unix)]
            Socket(f) => drop(std::os::unix::net::UnixListener::bind(root.join(f)).unwrap()),
            #[cfg(not(unix))]
            Socket(_) => unreachable!(),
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
        if a.by_record {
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
        assert!(p.why(&i, Level::Dev).unwrap().by_record, "{body}");
        let f = root.join("data.txt");
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!p.why(&i, Level::Dev).unwrap().by_record, "{body}");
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

// ── a second look, the same day: rarer ones ──

#[test]
fn a_plain_place_that_became_a_link() {
    ask(&[
        (
            "a folder",
            &[],
            "assert.equal(fs.realpathSync(j('d/x')), j('d/x'));",
            &[Gone("d"), Put("e/x", "1"), Link("d", "e")],
        ),
        (
            "a file",
            &[],
            "assert.equal(fs.realpathSync(j('data.txt')), j('data.txt'));",
            &[Put("e", "one"), Link("data.txt", "e")],
        ),
        (
            "what a module takes for its folder",
            &[Put("lib/a.cjs", "module.exports=__dirname")],
            "assert.equal(require('../lib/a.cjs'), j('lib'));",
            &[
                Gone("lib"),
                Put("e/a.cjs", "module.exports=__dirname"),
                Link("lib", "e"),
            ],
        ),
        (
            "up from a folder",
            &[],
            "assert.equal(fs.existsSync(j('d') + '/../data.txt'), true);",
            &[Gone("d"), Dir("q/r"), Link("d", "q/r")],
        ),
        (
            "lstat",
            &[],
            "assert.equal(fs.lstatSync(j('d')).isSymbolicLink(), false);",
            &[Gone("d"), Put("e/x", "1"), Link("d", "e")],
        ),
        (
            "readlink of nothing",
            &[],
            "assert.throws(() => fs.readlinkSync(j('nx')));",
            &[Link("nx", "zz")],
        ),
        (
            "mkdir where nothing was",
            &[],
            "const p = path.join(R, '..', 'fresh'); fs.mkdirSync(p); fs.rmdirSync(p);",
            &[Link("../fresh", "zz")],
        ),
        (
            "why it could not be read",
            &[],
            "assert.throws(() => fs.readFileSync(j('nx')), { code: 'ENOENT' });",
            &[Link("nx", "nx")],
        ),
    ]);
}

#[cfg(unix)] // Windows has one word for both
#[test]
fn why_it_could_not_be_read() {
    ask(&[(
        "a file on the way",
        &[],
        "assert.throws(() => fs.readFileSync(j('a/b')), { code: 'ENOENT' });",
        &[Put("a", "")],
    )]);
}

#[test]
fn modules_found_along_paths_of_its_own() {
    const V: &[Op] = &[Put("v2/x.js", "module.exports=1")];
    const L: &[Op] = &[
        Put("v2/x.js", "module.exports=1"),
        Put(
            "lib.cjs",
            "module.paths.unshift(__dirname+'/v1',__dirname+'/v2');module.exports=require('x')",
        ),
    ];
    ask(&[
        ("module.paths", L, "assert.equal(require('../lib.cjs'), 1);", &[Put("v1/x.js", "module.exports=2")]),
        ("module.paths, not found", &[Put("lib.cjs", "module.paths.unshift(__dirname+'/v1');try{module.exports=require('x')}catch{module.exports=0}")],
            "assert.equal(require('../lib.cjs'), 0);", &[Put("v1/x.js", "module.exports=2")]),
        ("paths of a module it made", V, "const M = require('module'); const m = new M(j('zz.js')); m.filename = j('zz.js'); m.paths = [j('v1'), j('v2')]; assert.equal(m.require('x'), 1);",
            &[Put("v1/x.js", "module.exports=2")]),
        ("_nodeModulePaths", &[Put("v2/x.js", "module.exports=1"), Put("lib.cjs", "module.exports=require('x')")],
            "const M = require('module'); const o = M._nodeModulePaths; M._nodeModulePaths = (f) => [j('v1'), j('v2'), ...o(f)]; assert.equal(require('../lib.cjs'), 1);",
            &[Put("v1/x.js", "module.exports=2")]),
        ("node, a folder whose main is an ES module", &[Put("cli/package.json", r#"{"main":"../a.mjs"}"#), Put("a.mjs", ""), Put("b.mjs", "process.exit(1)")],
            "child(['cli']);", &[Put("cli/package.json", r#"{"main":"../b.mjs"}"#)]),
    ]);
}

#[test]
fn files_node_reads_by_itself() {
    const M: &[Op] = &[
        Put("a.cjs", "throw new Error('x')\n//# sourceMappingURL=a.map"),
        Put(
            "a.map",
            r#"{"version":3,"sources":["one.ts"],"names":[],"mappings":"AAAA"}"#,
        ),
    ];
    const N: &[Op] = &[Put(
        "a.map",
        r#"{"version":3,"sources":["two.ts"],"names":[],"mappings":"AAAA"}"#,
    )];
    ask(&[
        ("source maps by flag", M, "const r = cp.spawnSync(process.execPath, ['--enable-source-maps', 'a.cjs'], { cwd: R, encoding: 'utf8' }); assert.match(r.stderr, /one\\.ts/);", N),
        ("source maps by call", M, "process.setSourceMapsEnabled(true); try { require('../a.cjs'); } catch (e) { assert.match(e.stack, /one\\.ts/); }", N),
        ("OPENSSL_CONF", &[Put("o.cnf", "")], "child(['-p', '1'], { env: { ...process.env, OPENSSL_CONF: 'o.cnf' } });", &[Put("o.cnf", "zz")]),
        ("a file OPENSSL_CONF's file names", &[Put("o.cnf", ".include b.cnf\n"), Put("b.cnf", "")], "child(['-p', '1'], { env: { ...process.env, OPENSSL_CONF: 'o.cnf' } });", &[Put("b.cnf", "zz")]),
        ("NODE_EXTRA_CA_CERTS", &[Put("ca.pem", "")], "child(['-p', '1'], { env: { ...process.env, NODE_EXTRA_CA_CERTS: 'ca.pem' } });", &[Put("ca.pem", "zz")]),
        ("a snapshot", &[Put("tests/t.test.mjs.snapshot", "exports[`t 1`] = `\n1\n`;\n")], "t.assert.snapshot(1);", &[Put("tests/t.test.mjs.snapshot", "exports[`t 1`] = `\n2\n`;\n")]),
    ]);
}

#[test]
fn this_machine_by_another_door() {
    ask(&[
        ("a certificate has a last day", &[], "const tls = await import('node:tls'); const s = tls.createServer().on('tlsClientError', () => {}); await new Promise((r) => s.listen(0, r)); await new Promise((r) => tls.connect({ port: s.address().port }).on('error', r)); s.close();", &[]),
        ("the machine's own certificates", &[], "(await import('node:tls')).getCACertificates('system');", &[]),
        ("a process that may be gone", &[], "process.kill(process.ppid, 0);", &[]),
        ("memoryUsage.rss", &[], "process.memoryUsage.rss();", &[]),
        ("nodeTiming", &[], "performance.nodeTiming.duration;", &[]),
        ("the delay of the loop", &[], "(await import('node:perf_hooks')).monitorEventLoopDelay();", &[]),
        ("an observer", &[], "new PerformanceObserver(() => {}).observe({ entryTypes: ['gc'] });", &[]),
        ("an observer from its module", &[], "const p = await import('node:perf_hooks'); new p.PerformanceObserver(() => {});", &[]),
    ]);
}

#[cfg(unix)]
#[test]
fn doors_that_are_files() {
    const LISTEN: &str = "const net = await import('node:net'); const s = net.createServer(); await new Promise((r, x) => { s.on('error', x); s.listen(@, r); }); s.close();";
    for p in [
        "path.join(R, '..', 's.sock')",
        "{ path: path.join(R, '..', 's.sock') }",
    ] {
        let body: &'static str = Box::leak(LISTEN.replace('@', p).into_boxed_str());
        ask(&[("a socket at a place", &[], body, &[Put("../s.sock", "")])]);
    }
}

#[cfg(unix)]
#[test]
fn another_node_nearer_on_the_path() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("p");
    put(&root, "bin/.keep", "");
    put(&root, "t.test.mjs", &format!("{HEAD}test('t', () => {{ const r = cp.spawnSync('node', ['-p', '1'], {{ encoding: 'utf8', env: {{ ...process.env, PATH: path.join(import.meta.dirname, 'bin') + ':' + process.env.PATH }} }}); assert.equal(r.stdout, '1\\n'); }});\n"));
    let mut p = Project::open(&root, &d.path().join("s")).unwrap();
    let i = p.item("t.test.mjs", Runner::Node).unwrap();
    let r = p.run_one(&i, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
    assert_eq!(
        (r.state.as_str(), r.cannot.len()),
        ("bit", 0),
        "{:?}",
        r.cannot
    );
    put(&root, "bin/node", "#!/bin/sh\necho 2\n");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(root.join("bin/node"), mode).unwrap();
    let mut p = Project::open(&root, &d.path().join("s")).unwrap();
    assert!(!p.why(&i, Level::Dev).unwrap().by_record);
}

/// What the shorter ways to "used again" must not let by.
#[test]
fn whole_folders_and_links_of_its_own() {
    ask(&[
        ("a copied folder, a file in it", &[], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.cpSync(j('d'), path.join(p, 'c'), { recursive: true }); assert.equal(fs.readFileSync(path.join(p, 'c/x'), 'utf8'), '1');", &[Put("d/x", "2")]),
        ("a copied folder, one more", &[], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); await fs.promises.cp(j('d'), path.join(p, 'c'), { recursive: true }); assert.equal(fs.readdirSync(path.join(p, 'c')).length, 1);", &[Put("d/y", "2")]),
        ("a copied folder, deeper", &[Put("d/e/f/g", "1")], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.cpSync(j('d'), path.join(p, 'c'), { recursive: true }); assert.equal(fs.readFileSync(path.join(p, 'c/e/f/g'), 'utf8'), '1');", &[Put("d/e/f/g", "2")]),
        ("a copied link", &[Link("d/l", "../data.txt")], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.cpSync(j('d'), path.join(p, 'c'), { recursive: true }); assert.equal(fs.readFileSync(path.join(p, 'c/l'), 'utf8'), 'one');", &[Put("data.txt", "2")]),
        ("a deep list", &[Put("d/e/f", "1")], "assert.equal(fs.readdirSync(j('d'), { recursive: true }).length, 3);", &[Put("d/e/g", "")]),
        ("a deep list through a link", &[Put("o/a", "1"), Link("d/l", "../o")], "fs.readdirSync(j('d'), { recursive: true });", &[Put("o/b", "")]),
        ("a link of its own to the project", &[], "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-')); fs.symlinkSync(j('d'), path.join(p, 'l'), 'junction'); assert.equal(fs.readFileSync(path.join(p, 'l/x'), 'utf8'), '1');", &[Put("d/x", "2")]),
        ("execFileSync, what it read", &[Put("c.js", "require('fs').readFileSync('data.txt','utf8')==='one'||process.exit(1)")], "cp.execFileSync(process.execPath, ['c.js'], { cwd: R });", &[Put("data.txt", "2")]),
        ("execFileSync of another program", &[], "cp.execFileSync('git', ['--version']);", &[]),
        ("size of a folder's file by lstat", &[], "assert.equal(fs.lstatSync(j('data.txt')).size, 3);", &[Put("data.txt", "longer")]),
        ("time by its date", &[], "fs.statSync(j('data.txt')).mtime.getTime();", &[Put("data.txt", "one"), Put("d/x", "1")]),
        ("all of a stat", &[], "JSON.stringify(fs.statSync(j('data.txt')));", &[Put("data.txt", "longer")]),
        ("a printed stat", &[], "(await import('node:util')).inspect(fs.statSync(j('data.txt')));", &[Put("data.txt", "longer")]),
    ]);
}

// ── a third look (2026-12-22): what the shorter ways let by, and more ──

const TMP: &str = "const p = fs.mkdtempSync(path.join(os.tmpdir(), 'w-'));";

/// A body that begins with a scratch folder `p`.
fn in_tmp(body: &str) -> &'static str {
    Box::leak(format!("{TMP} {body}").into_boxed_str())
}

#[test]
fn a_stat_by_callback() {
    const LONGER: &[Op] = &[Put("data.txt", "longer")];
    ask(&[
        ("stat", &[], "const s = await new Promise((r, x) => fs.stat(j('data.txt'), (e, s) => (e ? x(e) : r(s)))); assert.equal(s.size, 3);", LONGER),
        ("lstat, with options", &[], "const s = await new Promise((r, x) => fs.lstat(j('data.txt'), { bigint: true }, (e, s) => (e ? x(e) : r(s)))); assert.equal(s.size, 3n);", LONGER),
        ("promisify", &[], "const s = await (await import('node:util')).promisify(fs.stat)(j('data.txt')); assert.equal(s.size, 3);", LONGER),
        ("the time of its own scratch", &[], in_tmp("await new Promise((r) => fs.stat(p, (e, s) => r(s.mtimeMs)));"), &[]),
    ]);
}

#[test]
fn a_working_folder_it_goes_to() {
    ask(&[
        ("through a link", &[Put("v1/x", "1"), Put("v2/x", "2"), Link("cur", "v1")], "process.chdir(j('cur')); assert.equal(fs.readFileSync('x', 'utf8'), '1'); process.chdir(R);", &[Link("cur", "v2")]),
        ("that is not there", &[], "assert.throws(() => process.chdir(j('nope')));", &[Dir("nope")]),
        ("that goes", &[], "process.chdir(j('d')); process.chdir(R);", &[Gone("d")]),
        ("its name", &[], "process.chdir(j('d')); assert.equal(process.cwd(), j('d')); process.chdir(R);", &[Gone("d"), Dir("e"), Link("d", "e")]),
    ]);
}

#[test]
fn a_link_behind_a_linked_folder() {
    ask(&[
        (
            "require",
            &[
                Link("current", "rel/1"),
                Link("rel/1/conf.js", "../../shared/conf.js"),
                Put("shared/v1.js", "module.exports=1"),
                Put("shared/v2.js", "module.exports=2"),
                Link("shared/conf.js", "v1.js"),
            ],
            "assert.equal(require(j('current/conf.js')), 1);",
            &[Link("shared/conf.js", "v2.js")],
        ),
        (
            "node_modules itself",
            &[
                Dir("ws/nm"),
                Link("node_modules", "ws/nm"),
                Link("ws/nm/pkg", "../../libs/pkg"),
                Put("libs/pkg1/index.js", "module.exports=1"),
                Put("libs/pkg2/index.js", "module.exports=2"),
                Link("libs/pkg", "pkg1"),
            ],
            "assert.equal(require('pkg'), 1);",
            &[Link("libs/pkg", "pkg2")],
        ),
        (
            "a link that goes up from a link",
            &[
                Put("a/b/f", "1"),
                Put("c/f", "2"),
                Link("s", "a/b"),
                Link("l", "s/../b/f"),
                Put("c/b/f", "2"),
                Dir("c/x"),
            ],
            "assert.equal(fs.readFileSync(j('l'), 'utf8'), '1');",
            &[Link("s", "c/x")],
        ),
    ]);
}

#[test]
fn settings_that_make_node_read_more() {
    ask(&[
        ("a loader", &[Put("v.mjs", "export default 1"), Put("c.mjs", "import v from './v.mjs'; process.exit(v === 1 ? 0 : 1);"), Put("l.mjs", "export async function load(u, c, n) { return n(u, c); }")],
            "child(['c.mjs'], { env: { ...process.env, NODE_OPTIONS: process.env.NODE_OPTIONS + ' --no-warnings --experimental-loader ./l.mjs' } });",
            &[Put("l.mjs", "export async function load(u, c, n) { return u.endsWith('v.mjs') ? { format: 'module', source: 'export default 2', shortCircuit: true } : n(u, c); }")]),
        ("a store", &[], "child(['-p', '1'], { env: { ...process.env, NODE_OPTIONS: process.env.NODE_OPTIONS + ' --experimental-webstorage --localstorage-file=./ls.db' } });", &[]),
        ("a flag nobody knows", &[], "child(['-p', '1'], { env: { ...process.env, NODE_OPTIONS: process.env.NODE_OPTIONS + ' --icu-data-dir=./icu' } });", &[]),
        ("other libraries", &[], "child(['-p', '1'], { env: { ...process.env, ICU_DATA: R } });", &[]),
        ("the folder itself on the PATH", &[], "const r = cp.spawnSync('node', ['-p', '1'], { cwd: R, encoding: 'utf8', env: { ...process.env, PATH: path.delimiter + process.env.PATH } }); assert.equal(r.status, 0);", &[Put("node", "")]),
        ("_readPackage", &[Put("q/package.json", r#"{"name":"one"}"#)], "const M = require('module'); assert.ok(M._readPackage(j('q')));", &[Put("q/package.json", r#"{"name":"two"}"#)]),
        ("_stat", &[], "assert.ok(require('module')._stat(j('zz')) < 0);", &[Put("zz", "")]),
    ]);
}

#[test]
fn the_clock_by_a_third_door() {
    ask(&[
        ("waitFor", &[], "await t.waitFor(Date.now);", &[]),
        ("an assertion of its own", &[], "const { assert: A } = await import('node:test'); A.register('now', Date.now); t.assert.now();", &[]),
        ("a file's last change", &[], "new File(['x'], 'a').lastModified;", &[]),
        ("a new world through a mock", &[], "const vm = require('vm'); vm.runInContext('Date.now()', t.mock.fn(vm.createContext)({}));", &[]),
        ("a new world through a stream", &[], "const vm = require('vm'); const { Readable } = await import('node:stream'); await Readable.from([{}]).map(vm.createContext).toArray();", &[]),
        ("a mark's time", &[], "new PerformanceMark('a').startTime;", &[]),
        ("how many can run at once", &[], "navigator.hardwareConcurrency;", &[]),
        ("who answers names", &[], "require('dns').getServers();", &[]),
    ]);
}

#[test]
fn links_that_move_in_its_own_scratch() {
    ask(&[
        ("a link that is moved", &[], in_tmp("fs.mkdirSync(p + '/a/b', { recursive: true }); fs.symlinkSync('../..' + j('data.txt'), p + '/a/b/l'); fs.renameSync(p + '/a/b/l', p + '/l'); fs.rmSync(p, { recursive: true });"), &[]),
        ("a link through a link", &[], in_tmp("fs.mkdirSync(p + '/a/b/c', { recursive: true }); fs.writeFileSync(p + '/x', ''); fs.symlinkSync('../../../x', p + '/a/b/c/s'); fs.symlinkSync('a/b/c/s/../../..', p + '/l'); fs.rmSync(p, { recursive: true });"), &[]),
        ("the rights of a copy", &[Put("cli", "")], in_tmp("fs.copyFileSync(j('cli'), p + '/cli'); fs.statSync(p + '/cli').mode; fs.rmSync(p, { recursive: true });"), &[Mode("cli")]),
    ]);
}

#[cfg(unix)]
#[test]
fn neither_file_nor_folder() {
    ask(&[
        (
            "isFile",
            &[],
            "assert.ok(fs.statSync(j('data.txt')).isFile());",
            &[Pipe("data.txt")],
        ),
        (
            "isFIFO",
            &[Pipe("s")],
            "assert.ok(fs.statSync(j('s')).isFIFO());",
            &[Gone("s"), Put("s", "")],
        ),
        (
            "an entry",
            &[],
            "assert.ok(fs.readdirSync(j('d'), { withFileTypes: true })[0].isFile());",
            &[Pipe("d/x")],
        ),
        (
            "a file it read",
            &[],
            "fs.readFileSync(j('data.txt'));",
            &[Pipe("data.txt")],
        ),
        (
            "the link's own time",
            &[Link("l", "data.txt")],
            "fs.lstatSync(j('l')).mtimeMs;",
            &[Link("l", "data.txt")],
        ),
        (
            "a dead link that is a ring now",
            &[Link("l", "m")],
            "assert.throws(() => fs.readFileSync(j('l')), { code: 'ENOENT' });",
            &[Link("m", "l")],
        ),
    ]);
}

#[test]
fn a_recorder_the_test_breaks() {
    ask(&[
        ("Buffer.from", &[], "const m = t.mock.method(Buffer, 'from', () => Buffer.alloc(0)); const v = fs.readFileSync(R + '/data.txt', 'utf8'); m.mock.restore(); assert.equal(v, 'one');", &[Put("data.txt", "2")]),
        ("toJSON", &[], "Object.prototype.toJSON = function () { return { pid: this.pid, e: 'x' }; }; const v = fs.readFileSync(R + '/data.txt', 'utf8'); delete Object.prototype.toJSON; assert.equal(v, 'one');", &[Put("data.txt", "2")]),
    ]);
}

// ── a fourth look (2026-12-22) ──

#[test]
fn a_name_of_its_own_for_another_package() {
    const MADE: &[Op] = &[
        Put(
            "pk/a/package.json",
            r##"{"imports":{"#x":"dep","#own":"./own.js"}}"##,
        ),
        Put("pk/a/m.js", "module.exports = require('#x');"),
        Put("pk/a/r.js", "module.exports = require.resolve('#x');"),
        Put("node_modules/dep/index.js", "module.exports = 1;"),
        Put("node_modules/dep/package.json", "{}"),
    ];
    const NEARER: &[Op] = &[Put("pk/node_modules/dep/index.js", "module.exports = 2;")];
    ask(&[
        (
            "require",
            MADE,
            "assert.equal(require(j('pk/a/m.js')), 1);",
            NEARER,
        ),
        (
            "resolve",
            MADE,
            "assert.equal(require(j('pk/a/r.js')), j('node_modules/dep/index.js'));",
            NEARER,
        ),
    ]);
}

#[test]
fn the_clock_chance_and_the_machine_by_a_fourth_door() {
    ask(&[
        ("os.uptime as a text", &[], "`${os.uptime}`;", &[]),
        ("os.freemem as a number", &[], "+os.freemem;", &[]),
        ("a file that is printed", &[], "(await import('node:util')).inspect(new File([], 'x'));", &[]),
        ("a file in a form", &[], "const f = new FormData(); f.append('a', new Blob([])); (await import('node:util')).inspect(f.get('a'));", &[]),
        ("an address for a blob", &[], "URL.revokeObjectURL(URL.createObjectURL(new Blob([])));", &[]),
        ("the order of a folder", &[], "const d = fs.opendirSync(j('d')); d.readSync(); d.closeSync();", &[]),
        ("the order, by a promise", &[], "for await (const x of await fs.promises.opendir(j('d'))) x.name;", &[]),
        ("a number that was handed on", &[], "try { fs.readFileSync(0); } catch { /* closed */ }", &[]),
        ("a number that was handed on, read in parts", &[], "try { fs.readSync(0, Buffer.alloc(1)); } catch { /* closed */ }", &[]),
        ("a home nobody set", &[], "const h = process.env.HOME; delete process.env.HOME; delete process.env.USERPROFILE; os.homedir(); process.env.HOME = h;", &[]),
        ("keys of a server", &[], "const s = require('tls').createServer(); s.getTicketKeys(); s.close();", &[]),
    ]);
}

#[test]
fn a_callback_that_is_not_the_last() {
    ask(&[
        ("stat", &[], "const s = await new Promise((r, x) => fs.stat(j('data.txt'), (e, s) => (e ? x(e) : r(s)), undefined)); assert.equal(s.size, 3);", &[Put("data.txt", "longer")]),
        ("mkdir that failed", &[], "await new Promise((r) => fs.mkdir(j('d'), r, undefined)); fs.readFileSync(j('d/x'));", &[Put("d/x", "other")]),
    ]);
}

#[cfg(unix)]
#[test]
fn a_pipe_that_became_a_socket() {
    ask(&[(
        "isFIFO",
        &[Pipe("s")],
        "assert.ok(fs.statSync(j('s')).isFIFO());",
        &[Gone("s"), Socket("s")],
    )]);
}
