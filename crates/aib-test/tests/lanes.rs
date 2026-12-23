//! Several at once, as a caller and as the command have it. The tests that run beside each other wait
//! for each other through files; what no file can settle is asked in `src/run/lanes/tests.rs`.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Error, Event, Item, Level, Opts, Project, Row, Runner};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `at` = say that you have come this far, `till` = wait for another one: in a folder beside the project.
const HEAD: &str = "import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs';
import path from 'node:path'; import cp from 'node:child_process';
const R = import.meta.dirname; const j = (...a) => path.join(R, ...a); const S = path.join(R, '..', 'sync');
const at = (f, t = '') => fs.writeFileSync(path.join(S, f), t); const is = (f) => fs.existsSync(path.join(S, f));
const till = async (f) => { while (!is(f)) await new Promise((r) => setTimeout(r, 5)); };
";

struct Bench {
    dir: tempfile::TempDir,
    /// How many lines the ledger had when all was made ready.
    before: std::cell::Cell<usize>,
}

impl Bench {
    fn new(cases: &[(&str, &str)]) -> Self {
        let b = Self {
            dir: tempfile::tempdir().unwrap(),
            before: std::cell::Cell::new(0),
        };
        std::fs::create_dir_all(b.root()).unwrap();
        std::fs::create_dir_all(b.sync("")).unwrap();
        b.put("data.txt", "one\n");
        for (f, body) in cases {
            b.case(f, body);
        }
        b.git(&["init", "-q"]);
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b
    }

    /// Each file ran once and did nothing: so they are known to keep to themselves, and run beside each
    /// other now, and now they do what they do.
    fn known(self) -> Self {
        self.ready(false)
    }

    /// The same for the command, which has its ledger elsewhere.
    #[cfg(unix)]
    fn known_to_cmd(self) -> Self {
        self.ready(true)
    }

    fn ready(self, cmd: bool) -> Self {
        let mut p = self.open();
        let files = p.list(&[]).unwrap().into_iter().map(|i| i.file);
        for f in files.collect::<Vec<_>>() {
            let text = std::fs::read_to_string(self.root().join(&f)).unwrap();
            let not_yet = "async () => { if (!is('go')) return;";
            self.put(&f, &text.replace("async () => {", not_yet));
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "c"]);
        if cmd {
            assert!(self.cmd(&["run"]).output().unwrap().status.success());
        } else {
            let items = p.list(&[]).unwrap();
            let rows = p.round().many(&items, 1, &opts(), &mut |_| {}).unwrap();
            assert!(rows.iter().all(|r| r.passed() && r.cannot.is_empty()));
        }
        std::fs::write(self.sync("go"), "").unwrap();
        self.before.set(ledger(&self).len());
        self
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("p")
    }

    fn state(&self) -> PathBuf {
        self.dir.path().join("s")
    }

    fn sync(&self, f: &str) -> PathBuf {
        self.dir.path().join("sync").join(f)
    }

    fn put(&self, f: &str, text: &str) {
        std::fs::write(self.root().join(f), text).unwrap();
    }

    fn case(&self, f: &str, body: &str) {
        self.put(
            &format!("{f}.test.mjs"),
            &format!("{HEAD}test('x', async () => {{ {body} }});\n"),
        );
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

    fn open(&self) -> Project {
        Project::open(&self.root(), &self.state()).unwrap()
    }

    /// All there is, as [`aib_test::Round::many`] has it, with each event as a line.
    fn many(&self, lanes: usize, opts: &Opts) -> (Vec<Item>, Vec<Row>, Vec<Value>) {
        let mut p = self.open();
        let items = p.list(&[]).unwrap();
        let mut said = Vec::new();
        let mut on = |e: &Event| said.push(serde_json::to_value(e).unwrap());
        let mut r = p.round();
        let rows = r.many(&items, lanes, opts, &mut on).unwrap();
        let _ = r.end();
        (items, rows, said)
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aib-test"));
        c.args(args)
            .current_dir(self.root())
            .env("EZ2_AIB_STATE_ROOT", self.state());
        c
    }
}

fn opts() -> Opts {
    Opts::new(Level::Dev)
}

fn fresh() -> Opts {
    Opts {
        fresh: true,
        ..opts()
    }
}

fn ledger_at(d: &Path) -> PathBuf {
    let mut dirs = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path());
    dirs.find_map(|p| {
        let here = p.join("dev.jsonl");
        match here.exists() {
            true => Some(here),
            false => p.is_dir().then(|| ledger_at(&p)).filter(|p| p.exists()),
        }
    })
    .unwrap_or_default()
}

/// Every line of the ledger. One that is cut or mixed with another cannot be read.
fn ledger(b: &Bench) -> Vec<Value> {
    let text = std::fs::read_to_string(ledger_at(&b.state())).unwrap();
    assert!(text.ends_with('\n'));
    text.lines()
        .skip(b.before.get())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn word<'a>(v: &'a Value, of: &str) -> &'a str {
    v[of].as_str().unwrap_or("")
}

/// Every file has one `run` line and one `row` line after it, of one go.
fn one_pair_each(lines: &[Value], files: usize) {
    let ends = pairs(lines);
    assert_eq!(ends.len(), files);
    assert!(ends.values().all(|n| *n == 1), "one began twice {ends:?}");
}

/// How often each began and ended: always both, one after the other, of one go.
fn pairs(lines: &[Value]) -> BTreeMap<&str, usize> {
    let mut open: BTreeMap<&str, &str> = BTreeMap::new();
    let mut ended = BTreeMap::new();
    for l in lines {
        let (file, go) = (word(l, "file"), word(l, "go"));
        match word(l, "kind") {
            "run" => assert!(open.insert(file, go).is_none(), "{file} began twice"),
            "row" => {
                assert_eq!(open.remove(file), Some(go), "{file}");
                *ended.entry(file).or_default() += 1;
            }
            k => panic!("a line of the kind {k}"),
        }
    }
    assert!(open.is_empty(), "no end {open:?}");
    ended
}

/// 60 small files of every kind: four at once say what one after another says.
#[test]
fn sixty_files_say_the_same_on_four_lanes() {
    let plain = "import test from 'node:test'; test('x', () => {});\n";
    let b = Bench::new(&[]);
    for n in 0..60 {
        let text = match n % 20 {
            3 => "import test from 'node:test'; test('x', () => { throw 1 });\n",
            7 => "import test from 'node:test'; test.skip('x', () => {});\n",
            11 => "if (1 + 1 !== 2) throw 1; // a plain script\n",
            _ => plain,
        };
        b.put(&format!("t{n:02}.test.mjs"), text);
    }
    b.git(&["add", "-A"]);
    let words = |rows: &[Row]| -> Vec<[String; 3]> {
        let one = |r: &Row| [&r.file, &r.state, &r.why].map(Clone::clone);
        rows.iter().map(one).collect()
    };
    let (items, four, said) = b.many(4, &opts());
    let files: Vec<&String> = items.iter().map(|i| &i.file).collect();
    let got: Vec<&String> = four.iter().map(|r| &r.file).collect();
    assert_eq!(got, files, "the rows come in the order of the items");
    one_pair_each(&ledger(&b), 60);
    for i in &items {
        let of: Vec<&str> = said
            .iter()
            .filter(|e| word(e, "file") == i.file)
            .map(|e| word(e, "state"))
            .collect();
        assert_eq!(of[..2], ["wait", "run"], "{}", i.file);
        assert_eq!(of.len(), 3, "{}", i.file);
    }
    // what may be used again after it is what may be after the other
    let again = |p: &mut Project| -> Vec<(bool, &str)> {
        let all = p.why_all(&items, Level::Dev).unwrap();
        all.into_iter().map(|a| (a.reuse, a.why)).collect()
    };
    let after = again(&mut b.open());
    let (_, one, _) = b.many(1, &fresh());
    assert_eq!(words(&four), words(&one));
    assert_eq!(four.iter().filter(|r| r.passed()).count(), 54);
    assert_eq!(after, again(&mut b.open()));
    assert_eq!(after.iter().filter(|a| a.0).count(), 51);
    // and used again on four lanes
    let (_, rows, _) = b.many(4, &opts());
    assert_eq!(rows.iter().filter(|r| r.state == "reused").count(), 51);
}

/// On one lane it is `one` for each: the same lines and events, but for the times and the names of the runs.
#[test]
fn one_lane_is_one_after_another() {
    let b = Bench::new(&[
        ("a", "fs.readFileSync(j('data.txt'));"),
        ("b", "assert.equal(1, 2);"),
        ("c", "fs.writeFileSync(j('new.txt'), 'x');"),
    ]);
    let quiet = |mut v: Value| {
        for k in ["at", "go", "secs", "seconds", "usual_s", "output"] {
            if let Some(x) = v.get_mut(k) {
                *x = "".into();
            }
        }
        v.to_string()
    };
    let (_, rows, said) = b.many(1, &opts());
    let said: Vec<String> = said.into_iter().map(quiet).collect();
    let lines: Vec<String> = ledger(&b).into_iter().map(quiet).collect();
    std::fs::remove_file(ledger_at(&b.state())).unwrap();
    std::fs::remove_file(b.root().join("new.txt")).unwrap();

    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    let mut r = p.round();
    let mut plain = Vec::new();
    for (i, row) in items.iter().zip(&rows) {
        let mut on = |e: &Event| plain.push(quiet(serde_json::to_value(e).unwrap()));
        assert_eq!(r.one(i, &opts(), &mut on).unwrap().state, row.state);
    }
    let _ = r.end();
    assert_eq!(said, plain);
    let again: Vec<String> = ledger(&b).into_iter().map(quiet).collect();
    assert_eq!(lines, again);
    assert!(!lines.concat().contains("together"));
}

/// One writes a file git follows while the other runs, for the first time: that run of the other does not
/// count, and the one that wrote is no green.
#[test]
fn a_followed_file_written_beside_another_test() {
    let itself = "fs.writeFileSync(j('data.txt'), 'two');";
    let another = "cp.execFileSync(process.execPath, ['-e', 'fs.writeFileSync(`data.txt`, `two`)'], { cwd: R, env: {} });";
    for (write, want) in [
        (itself, ("miss", "changed-project")),
        (another, ("norun", "out-of-order")),
    ] {
        let write = format!("at('a'); await till('b'); {write} at('done');");
        let b = Bench::new(&[("a", &write), ("b", "at('b'); await till('done');")]).known();
        let (_, rows, _) = b.many(2, &opts());
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.state.as_str(), r.why.as_str()))
            .collect();
        assert_eq!(got, [want, ("norun", "out-of-order")]);
        one_pair_each(&ledger(&b), 2);
    }
}

/// Green only for a port that another one had: no file shows that. A server on both sides, or one that
/// asks it.
#[test]
fn a_port_of_another_test_is_no_green() {
    let net = "const net = (await import('node:net')).default;";
    for asks in [false, true] {
        let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let has = format!(
            "{net} const s = net.createServer((c) => c.end()); await new Promise((r) => s.listen({port}, '127.0.0.1', r));
            at('a'); await till('b'); await new Promise((r) => s.close(r));"
        );
        let wants = match asks {
            false => format!(
                "{net} await till('a'); const s = net.createServer();
                const e = await new Promise((r) => {{ s.on('error', r); s.listen({port}, '127.0.0.1', () => r(null)); }});
                s.close(); at('b'); assert.equal(e?.code, 'EADDRINUSE');"
            ),
            true => format!(
                "{net} await till('a'); const c = net.connect({port}, '127.0.0.1');
                const e = await new Promise((r) => {{ c.on('error', r); c.on('connect', () => r(null)); }});
                c.destroy(); at('b'); assert.equal(e, null);"
            ),
        };
        let b = Bench::new(&[("a", &has), ("b", &wants)]).known();
        let (_, rows, _) = b.many(2, &opts());
        assert!(
            !rows[1].passed(),
            "green_by_a_port asks={asks} {:?}",
            rows[1]
        );
        // the next time it is asked in its place
        let (_, rows, _) = b.many(2, &opts());
        assert_eq!(rows[1].state, "miss", "asks={asks} {:?}", rows[1]);
    }
}

/// A folder is there before the one that makes it hears of it.
#[test]
fn a_folder_another_test_is_making_was_met() {
    let makes = "fs.mkdir(path.join(S, 'out'), () => {}); const end = Date.now() + 1500; while (Date.now() < end);";
    let b = Bench::new(&[("a", "await till('out');"), ("b", makes)]).known();
    let (_, rows, _) = b.many(2, &opts());
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.passed(), r.together.as_str()))
        .collect();
    assert_eq!(got, [(false, ""); 2], "met_unseen");
    assert_eq!(rows[0].why, "out-of-order");
}

/// Both put a followed file back as it was, and one ends while the other has it changed: nothing is
/// left of that. Nobody knows what they are, and in their places they are green.
#[test]
fn two_that_put_a_file_back_are_no_red() {
    let put = |t: &str| format!("fs.writeFileSync(j('data.txt'), '{t}');");
    let a = format!(
        "{} at('a1'); await till('b1'); {} at('a2');",
        put("A"),
        put("one\\n")
    );
    let b = format!(
        "await till('a1'); at('b1'); await till('a2'); {} await new Promise((r) => setTimeout(r, 700)); {}",
        put("B"),
        put("one\\n")
    );
    let b = Bench::new(&[("a", &a), ("b", &b)]).known();
    for want in [("norun", "out-of-order"), ("bit", "")] {
        let (_, rows, _) = b.many(2, &fresh());
        let got = rows.iter().map(|r| (r.state.as_str(), r.why.as_str()));
        assert_eq!(got.collect::<Vec<_>>(), [want; 2], "put_back_is_red");
    }
    assert_eq!(
        std::fs::read_to_string(b.root().join("data.txt")).unwrap(),
        "one\n"
    );
}

/// What one took away for a moment shows in what the other one could do, and in no file that it read.
#[test]
fn what_a_write_met_is_no_green_either() {
    let away = |what: &str| {
        format!(
            "fs.renameSync(j('{what}'), j('{what}.gone')); at('a'); await till('b');
            fs.renameSync(j('{what}.gone'), j('{what}'));"
        )
    };
    let wants = [
        (
            "lock",
            "fs.closeSync(fs.openSync(j('lock'), 'wx')); fs.rmSync(j('lock'));",
        ),
        ("lock", "assert.throws(() => fs.unlinkSync(j('lock')));"),
        (
            "out",
            "assert.throws(() => fs.writeFileSync(j('out/x'), ''));",
        ),
    ];
    for (what, want) in wants {
        let want = format!("await till('a'); try {{ {want} }} finally {{ at('b'); }}");
        let b = Bench::new(&[("a", &away(what)), ("b", &want)]).known();
        b.put(".gitignore", "lock*\nout*\n");
        b.git(&["add", "-A"]);
        b.git(&["commit", "-q", "-m", "c"]);
        b.put("lock", "");
        std::fs::create_dir(b.root().join("out")).unwrap();
        let (_, rows, _) = b.many(2, &opts());
        assert!(!rows[1].passed(), "green_by_what_was_away {want}");
        // the next time it is known that they write
        let (_, _, said) = b.many(2, &fresh());
        let states: Vec<&str> = said.iter().map(|e| word(e, "state")).collect();
        let runs: Vec<usize> = (0..states.len()).filter(|n| states[*n] == "run").collect();
        assert_eq!(runs.len(), 2);
        assert!(
            runs[1] > runs[0] + 1,
            "writers beside each other {states:?}"
        );
    }
}

/// What writes without a word of where, or later by itself, says at least that it does.
#[test]
fn what_writes_by_another_door_says_so() {
    let v8 = "const v8 = (await import('node:v8')).default;";
    let read = "const h = await fs.promises.open(j('data.txt'), 'r');";
    let again = "cp.spawnSync(process.execPath, ['-e', '1'], { env: { ...process.env,";
    let doors = [
        ("process.report.directory = S; process.report.writeReport();".to_owned(), "writes-outside"),
        ("process.report.reportOnSignal = true; process.report.reportOnSignal = false;".into(), "writes-outside"),
        (format!("{read} await h.chmod(0o644); await h.close();"), "writes-outside"),
        (format!("{read} await h.utimes(1, 1); await h.close();"), "writes-outside"),
        (format!("{v8} v8.setFlagsFromString('--redirect-code-traces-to=x');"), "v8-flags"),
        (format!("{v8} process.chdir(S); v8.writeHeapSnapshot();"), "writes-outside"),
        (format!("{again} NODE_V8_COVERAGE: path.join(S, 'cov') }} }});"), "writes-outside"),
        (format!("{again} NODE_COMPILE_CACHE: path.join(S, 'cc') }} }});"), "writes-outside"),
        ("const env = { ...process.env, NODE_V8_COVERAGE: path.join(S, 'c2') }; cp.execFileSync(process.execPath, ['-e', `const t = require('fs').readFileSync(process.env.AIB_TEST_TRACE, 'utf8'); if (!t.includes('writes-outside')) process.exit(9)`], { env });".into(), "writes-outside"),
        ("process.env.NODE_COMPILE_CACHE = path.join(S, 'cc'); cp.spawnSync(process.execPath, ['-e', '1']);".into(), "writes-outside"),
        ("try { process._debugProcess(2 ** 22 + 1); } catch { /* nobody has that number */ }".into(), "signal"),
    ];
    for (door, word) in doors {
        let b = Bench::new(&[("a", &door)]);
        let (_, rows, _) = b.many(1, &opts());
        assert!(rows[0].passed(), "{door}: {:?}", rows[0]);
        let says = rows[0].cannot.iter().any(|c| c == word);
        assert!(says, "door_unseen {door} {:?}", rows[0].cannot);
    }
    // the same Node as ever, and a handle that writes says it by itself
    let b = Bench::new(&[(
        "a",
        "cp.spawnSync(process.execPath, ['-e', '1']); cp.spawnSync(process.execPath, ['-e', '1'], { env: { ...process.env, NODE_V8_COVERAGE: '' } }); const d = fs.mkdtempSync(path.join(S, 'x-')); const h = await fs.promises.open(path.join(d, 'f'), 'w'); await h.utimes(1, 1); await h.close();",
    )]);
    let (_, rows, _) = b.many(1, &opts());
    let says = rows[0].cannot.iter().any(|c| c == "writes-outside");
    assert!(rows[0].passed() && !says, "{:?}", rows[0]);
}

/// One makes what the next one reads, and maybe the last one takes it away again. However they run, each
/// finds what those before it left and nothing of those behind it.
#[test]
fn each_runs_in_its_place() {
    let build = "fs.mkdirSync(path.join(S, 'dist'), { recursive: true }); at('dist/v', fs.readFileSync(j('v.txt'), 'utf8'));";
    let is_new = "assert.equal(fs.readFileSync(path.join(S, 'dist/v'), 'utf8'), fs.readFileSync(j('v.txt'), 'utf8'));";
    let is_small = "assert.ok(Number(fs.readFileSync(path.join(S, 'dist/v'), 'utf8')) < 5);";
    let clean = "fs.rmSync(path.join(S, 'dist'), { recursive: true });";
    let states = |rows: &[Row]| rows.iter().map(|r| r.passed()).collect::<Vec<_>>();
    for last in [clean, ""] {
        let b = Bench::new(&[
            ("a", build),
            ("b", is_new),
            ("c", ""),
            ("d", ""),
            ("e", last),
        ]);
        for v in ["1", "2", "3"] {
            b.put("v.txt", v);
            let (_, rows, said) = b.many(4, &fresh());
            assert_eq!(states(&rows), [true; 5], "out_of_its_place {v} {last}");
            assert!(said.iter().all(|e| word(e, "state") != "miss"));
            assert!(rows.iter().all(|r| r.together.is_empty()), "{rows:#?}");
        }
    }
    let b = Bench::new(&[("a", build), ("b", is_small), ("c", ""), ("d", "")]);
    for (v, want) in [("1", true), ("2", true), ("7", false)] {
        b.put("v.txt", v);
        let (_, rows, _) = b.many(4, &opts());
        assert_eq!(rows[1].passed(), want, "green_by_what_was_there {v}");
    }
}

/// They kept to themselves until now, and now one makes what the next one reads and the last one takes it
/// away. Whoever may have met that too early or too late is no red and no green, and the next time all
/// of them are what they are.
#[test]
fn out_of_its_order_is_no_red_and_no_green() {
    let clean = "fs.rmSync(path.join(S, 'made'), { force: true });";
    for (body, healthy) in [
        (["at('made');", "assert.ok(is('made'));", clean, ""], true),
        (["", "assert.ok(is('made'));", "at('made');", ""], false),
        (["", "assert.ok(is('made'));", "", "at('made');"], false),
    ] {
        for lanes in [2, 3, 4] {
            for first in [false, true] {
                let opts = Opts {
                    stop: match first {
                        true => aib_test::Stop::FirstRed,
                        false => aib_test::Stop::Never,
                    },
                    ..fresh()
                };
                let names = ["a", "b", "c", "d"];
                let all: Vec<_> = names.into_iter().zip(body).collect();
                let b = Bench::new(&all).known();
                let (_, rows, said) = b.many(lanes, &opts);
                assert!(
                    healthy || !rows[1].passed(),
                    "green_by_a_later_one {rows:?}"
                );
                let red = said.iter().filter(|e| word(e, "state") == "miss");
                // (with the first red the last, nothing that came later was begun)
                let real = !healthy && first;
                assert!(real || red.count() == 0, "red_by_its_order");
                let lost = rows.iter().filter(|r| r.state == "norun");
                let mut why = lost.map(|r| r.why.as_str());
                assert!(why.all(|w| w == "out-of-order"), "{rows:?}");
                if healthy {
                    let (_, rows, _) = b.many(lanes, &opts);
                    assert!(rows.iter().all(Row::passed), "{rows:?}");
                }
            }
        }
    }
}

/// All of them write from now on, each what the next one needs. That costs one round, however many they
/// are: the next one asks all in their places, and after that nobody is lost.
#[test]
fn it_is_given_up_once() {
    let names = ["a", "b", "c", "d", "e", "f"];
    let all: Vec<String> = (0..names.len())
        .map(|n| match n {
            0 => "at('0');".to_owned(),
            n => format!("assert.ok(is('{}')); at('{n}');", n - 1),
        })
        .collect();
    let all: Vec<_> = names
        .into_iter()
        .zip(all.iter().map(String::as_str))
        .collect();
    let b = Bench::new(&all).known();
    let mut p = b.open();
    let (said, sum) = run_lanes(&b, &mut p, &fresh());
    assert!(said.iter().all(|s| !s.contains(" miss ")), "{said:?}");
    assert_eq!((sum.bit, sum.exit), (0, 4), "{said:?}");
    assert!(sum.wait > 0, "went_on_after_it {said:?}");
    for _ in 0..2 {
        // (one alone in between, that says nothing of the others)
        let one = [p.item("b.test.mjs", Runner::Node).unwrap()];
        p.run_lanes(&one, 2, &fresh(), &mut |_| {}).unwrap();
        let (_, sum) = run_lanes(&b, &mut p, &fresh());
        assert_eq!((sum.bit, sum.exit), (6, 0), "given_up_again");
    }
    // others that were given up, and are not in the next list, are nothing to those that are
    let b = Bench::new(&[("a", "at('x');"), ("b", ""), ("c", ""), ("d", "")]).known();
    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    assert_eq!(
        p.run_lanes(&items[..2], 2, &fresh(), &mut |_| {})
            .unwrap()
            .exit,
        4
    );
    let mut said = Vec::new();
    let mut on = |e: &Event| {
        if let Event::State(s) = e {
            said.push(s.state);
        }
    };
    p.run_lanes(&items[2..], 2, &fresh(), &mut on).unwrap();
    said.retain(|s| *s != "wait");
    assert_eq!(said[..2], ["run", "run"], "held_back_by_others");

    // one that was given up for nothing is asked beside others again
    let b = Bench::new(&[("a", "if (!is('off')) at('x');"), ("b", ""), ("c", "")]).known();
    assert!(b.many(3, &fresh()).1.iter().all(|r| !r.passed()));
    std::fs::write(b.sync("off"), "").unwrap();
    for want in ["bit", "run"] {
        let (_, rows, said) = b.many(3, &fresh());
        assert!(rows.iter().all(Row::passed));
        let said = said.iter().filter(|e| word(e, "state") != "wait");
        let second = said.map(|e| word(e, "state")).nth(1).unwrap();
        assert_eq!(second, want, "one_after_another_for_ever");
    }
}

/// One was used again, and one behind it then strayed and changed what it had read: asked now, it would
/// find that and be red. It is not asked, and the round is none.
#[test]
fn lost_ones_end_the_round() {
    let reads = "assert.equal(fs.readFileSync(path.join(S, 'n'), 'utf8'), '1');";
    let b = Bench::new(&[("b", reads), ("c", "if (is('go')) at('n', '2');")]);
    std::fs::write(b.sync("n"), "1").unwrap();
    let mut p = b.open();
    assert_eq!(run_lanes(&b, &mut p, &opts()).1.exit, 0);
    std::fs::write(b.sync("go"), "").unwrap();
    let (said, sum) = run_lanes(&b, &mut p, &opts());
    assert!(said.contains(&"b reused same".to_owned()), "{said:?}");
    assert!(
        said.contains(&"b norun out-of-order".to_owned()),
        "stale {said:?}"
    );
    assert_eq!((sum.reused, sum.miss, sum.exit), (0, 0, 4), "{said:?}");
}

/// Asked again beside each other, one is red and another one then does what it never did: that is no reason
/// to ask all once more, for what it left could make the red one pass.
#[test]
fn a_red_before_the_stray_is_not_asked_away() {
    let once =
        "if (is('one') && !process.env.AIB_TEST_KEEP.endsWith('-alone')) throw Error('red');";
    let n = "const n = fs.readFileSync(path.join(S, 'n'), 'utf8');";
    let b = Bench::new(&[
        ("a", &format!("{once} {n} assert.equal(n, '1');")),
        ("b", n),
        ("c", &format!("{n} if (n === '2') at('n', '1');")),
        ("d", "at('z'); if (is('go')) at('n', '2');"),
    ]);
    std::fs::write(b.sync("n"), "1").unwrap();
    let mut p = b.open();
    assert_eq!(run_lanes(&b, &mut p, &opts()).1.exit, 0);
    std::fs::write(b.sync("one"), "").unwrap();
    assert_eq!(run_lanes(&b, &mut p, &fresh()).1.exit, 0); // from now on it is run alone
    std::fs::remove_file(b.sync("one")).unwrap();
    assert_eq!(run_lanes(&b, &mut p, &opts()).1.exit, 0);
    std::fs::write(b.sync("go"), "").unwrap();
    let items = p.list(&[]).unwrap();
    let mut said = Vec::new();
    let mut on = |e: &Event| {
        if let Event::State(s) = e {
            said.push(format!("{} {}", s.file, s.state));
        }
    };
    let sum = p.run_lanes(&items, 2, &opts(), &mut on).unwrap();
    assert!(said.contains(&"c.test.mjs norun".to_owned()), "{said:?}");
    assert_eq!((sum.miss, sum.exit), (1, 1), "asked_away {said:?}");
}

/// A round that is given up says no more of the greens in it than another one: a file that one may have
/// read unseen was another one meanwhile, and is as before now.
#[test]
fn a_green_of_a_round_that_was_given_up_stands_on_what_was_there() {
    let b = Bench::new(&[("b", ""), ("c", ""), ("d", "if (is('go')) at('x');")]);
    let mut p = b.open();
    run_lanes(&b, &mut p, &opts());
    b.case("a", "");
    std::fs::write(b.sync("go"), "").unwrap();
    let items = p.list(&[]).unwrap();
    let mut on = |e: &Event| {
        if matches!(e, Event::State(s) if s.file.starts_with('a') && s.state == "bit") {
            b.put("note.txt", "x");
        }
    };
    let sum = p.run_lanes(&items, 2, &fresh(), &mut on).unwrap();
    assert_eq!(sum.exit, 4);
    std::fs::remove_file(b.root().join("note.txt")).unwrap();
    assert!(
        !p.why(&items[0], Level::Dev).unwrap().reuse,
        "green_by_chance"
    );
}

/// Used again while one before it runs, that then changes what it had read, or lets another one put it
/// back: the event before does not hold. And what one leaves that has nobody beside it is looked at too.
#[test]
fn used_again_too_early_is_taken_back() {
    let go = "if (!is('go')) return;";
    let reads = "assert.equal(fs.readFileSync(path.join(S, 'n'), 'utf8'), '1');";
    let writes = format!("{go} at('n', '2');");
    let waits = format!("{go} at('n', '2'); at('a'); await till('c');");
    let back = format!("{go} await till('a'); at('n', '1'); at('c'); await new Promise((r) => setTimeout(r, 700));");
    for (a, c) in [(&writes, ""), (&waits, back.as_str())] {
        let b = Bench::new(&[("a", a), ("b", reads), ("c", c)]);
        std::fs::write(b.sync("n"), "1").unwrap();
        let (_, rows, _) = b.many(1, &opts());
        assert!(rows.iter().all(Row::passed));
        std::fs::write(b.sync("go"), "").unwrap();
        let (_, rows, said) = b.many(2, &opts());
        let its = said.iter().filter(|e| word(e, "file").starts_with('b'));
        let its: Vec<&str> = its.map(|e| word(e, "state")).collect();
        assert_eq!(its, ["reused", "norun"], "used_too_early {c}");
        assert_eq!(rows[1].why, "out-of-order");
        let notes = said.iter().filter(|e| word(e, "kind") == "note");
        let why = notes.filter(|e| word(e, "text").contains("out-of-order"));
        assert_eq!(why.count(), 1);
    }
    let child = format!("{go} cp.execFileSync(process.execPath, ['-e', 'fs.writeFileSync(`data.txt`, `two`)'], {{ cwd: R, env: {{}} }});");
    let b = Bench::new(&[("a", ""), ("b", &child)]);
    b.many(1, &opts());
    std::fs::write(b.sync("go"), "").unwrap();
    let (_, rows, _) = b.many(2, &opts());
    assert_eq!(rows[0].state, "reused");
    assert!(!rows[1].passed(), "changed_unseen {:?}", rows[1]);
}

/// Alone, and only then, it writes: a green that was told before that is none.
#[test]
fn a_green_before_one_that_writes_alone_is_taken_back() {
    let a = "if (!process.env.AIB_TEST_KEEP.endsWith('-alone')) throw Error('red'); at('x');";
    let b = Bench::new(&[("a", a), ("b", "assert.ok(!is('x'));"), ("c", "")]).known();
    let (_, rows, _) = b.many(3, &opts());
    let got: Vec<&str> = rows.iter().map(|r| r.state.as_str()).collect();
    assert_eq!(got, ["norun"; 3], "green_before_it");
}

/// It ran alone in its place and was red. What one behind it left would make it green now, and does not.
#[test]
fn red_in_its_place_stays_red() {
    let b = Bench::new(&[
        ("b", "at('b'); await till('c');"),
        ("c", "at('c'); await till('b');"),
    ]);
    let b = b.known();
    b.case("a", "assert.ok(is('c'));"); // it never ran
    let (_, rows, said) = b.many(3, &opts());
    let got: Vec<bool> = rows.iter().map(Row::passed).collect();
    assert_eq!(got, [false; 3], "green_by_what_came_later");
    assert_eq!(rows[0].state, "miss");
    let red = said.iter().filter(|e| word(e, "state") == "miss");
    assert_eq!(red.count(), 1);

    // the same where the end of a round finds another red one
    let wants = "if (fs.readFileSync(j('note.txt'), 'utf8') === 'ok' || is('once')) return; at('once'); assert.fail();";
    let b = Bench::new(&[
        ("a", "assert.ok(is('d'));"),
        ("b", wants),
        ("d", "at('d'); fs.writeFileSync(j('note.txt'), 'no');"),
    ]);
    for lanes in [1, 3] {
        b.put("note.txt", "ok");
        for f in ["d", "once"] {
            let _ = std::fs::remove_file(b.sync(f));
        }
        let mut p = b.open();
        let items = p.list(&[]).unwrap();
        assert!(p
            .run_one(&items[1], &fresh(), &mut |_| {})
            .unwrap()
            .passed());
        let sum = p.run_lanes(&items, lanes, &opts(), &mut |_| {}).unwrap();
        assert_eq!(sum.exit, 1, "green_by_what_came_later {lanes}");
        assert!(b.sync("once").exists());
    }

    // one that does not run here says nothing of what the others are
    b.put("a.test.mjs", "// aib: needs tool:nobody-has-this\n");
    b.put("note.txt", "ok");
    let _ = std::fs::remove_file(b.sync("once"));
    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    assert!(p
        .run_one(&items[1], &fresh(), &mut |_| {})
        .unwrap()
        .passed());
    let sum = p.run_lanes(&items, 1, &opts(), &mut |_| {}).unwrap();
    assert_eq!((sum.miss, sum.exit), (0, 4), "red_by_one_not_here");
}

/// One waits for a signal that another one sends it.
#[cfg(unix)]
#[test]
fn a_signal_of_another_test_is_no_green() {
    let sends = "await till('pid'); try { process.kill(Number(fs.readFileSync(path.join(S, 'pid'), 'utf8')), 'SIGUSR2'); } catch { /* gone */ }";
    let waits = "const got = new Promise((r, no) => { process.on('SIGUSR2', r); setTimeout(() => no(Error('none')), 3000); });
        const p = path.join(S, 'pid'); fs.writeFileSync(p + '1', String(process.pid)); fs.renameSync(p + '1', p); await got;";
    let b = Bench::new(&[("a", sends), ("b", waits)]).known();
    let (_, rows, _) = b.many(2, &opts());
    assert!(rows[0].cannot.contains(&"signal".to_owned()), "{rows:?}");
    assert!(!rows[1].passed(), "green_by_a_signal");
}

/// It is seen to leave a followed file changed; then another one puts it back, and alone it does nothing.
#[test]
fn what_one_left_is_not_put_right_by_another_one() {
    let leaves = "if (is('done')) return; fs.writeFileSync(j('data.txt'), 'two'); at('done');";
    let back = "await till('done'); await new Promise((r) => setTimeout(r, 1500)); fs.writeFileSync(j('data.txt'), 'one\\n');";
    let b = Bench::new(&[("a", leaves), ("b", back)]).known();
    let (_, rows, _) = b.many(2, &fresh());
    let got = (rows[0].state.as_str(), rows[0].why.as_str());
    assert_eq!(got, ("miss", "changed-project"), "left_and_forgotten");
}

/// Both have put it back before either ends.
#[test]
fn two_that_both_put_a_file_back_are_no_red() {
    let put = |t: &str| format!("fs.writeFileSync(j('data.txt'), '{t}');");
    let one = put("one\\n");
    let a = format!(
        "{} at('a1'); await till('b1'); {one} at('a2'); await till('b2');",
        put("A")
    );
    let b = format!(
        "await till('a1'); {} at('b1'); await till('a2'); {one} at('b2'); await new Promise((r) => setTimeout(r, 300));",
        put("B")
    );
    let b = Bench::new(&[("a", &a), ("b", &b)]).known();
    for want in [("norun", "out-of-order"), ("bit", "")] {
        let (_, rows, _) = b.many(2, &fresh());
        let got = rows.iter().map(|r| (r.state.as_str(), r.why.as_str()));
        assert_eq!(got.collect::<Vec<_>>(), [want; 2], "both_put_back_is_red");
    }
}

/// Two want the same place for themselves at the same time. Who gets it first is chance, and that one
/// of them is red is not: it is not told, and from then on each has it for itself.
#[test]
fn two_that_fight_for_one_file_are_no_red_and_kept_apart() {
    let fight = |me: &str, other: &str| {
        format!(
            "at('{me}'); await till('{other}');
            let fd; try {{ fd = fs.openSync(path.join(S, 'mine'), 'wx'); }} catch (e) {{ at('lost', '{me}'); throw e; }}
            await till('lost'); fs.closeSync(fd); fs.rmSync(path.join(S, 'mine'));"
        )
    };
    let b = Bench::new(&[("a", &fight("a", "b")), ("b", &fight("b", "a")), ("c", "")]).known();
    let (items, rows, said) = b.many(3, &opts());
    let states: Vec<&str> = rows.iter().map(|r| r.state.as_str()).collect();
    assert_eq!(states[..2], ["norun"; 2]);
    assert!(said.iter().all(|e| word(e, "state") != "miss"));
    assert!(!b.open().why(&items[0], Level::Dev).unwrap().reuse);

    let (_, rows, said) = b.many(3, &fresh());
    assert!(rows.iter().all(|r| r.passed() && r.together.is_empty()));
    let ends: Vec<String> = said
        .iter()
        .filter(|e| word(e, "state") != "wait")
        .map(|e| format!("{} {}", &word(e, "file")[..1], word(e, "state")))
        .collect();
    assert_eq!(ends[..4], ["a run", "a bit", "b run", "b bit"]);
}

/// What the end of a round finds out goes for these too, and what was not begun is not among them.
#[test]
fn a_round_of_many_ends_like_any_other() {
    let b = Bench::new(&[("a", ""), ("b", ""), ("c", "")]);
    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    let two = [items[0].clone(), items[0].clone()];
    let mut r = p.round();
    let bad = r.many(&two, 2, &opts(), &mut |_| {});
    assert!(matches!(bad, Err(Error::Usage(_))), "one file twice");
    r.many(&items, 3, &opts(), &mut |_| {}).unwrap();
    assert!(r.end().is_empty());
    let mut r = p.round();
    let rows = r.many(&items, 3, &opts(), &mut |_| {}).unwrap();
    assert!(rows.iter().all(|r| r.state == "reused"));
    b.put("data.txt", "two\n");
    let due = r.end();
    assert_eq!(due, items);
    let rows = r.many(&due, 3, &opts(), &mut |_| {}).unwrap();
    assert!(rows.iter().all(|r| r.passed()));
    assert!(r.end().is_empty());
    drop(r);
    // they stand on the project as it was when the end had looked at it
    let all = p.why_all(&items, Level::Dev).unwrap();
    assert!(all.iter().all(|a| a.reuse));
    // and one that ran while it was changed on nothing
    b.case(
        "z",
        "const n = j('new.txt'); if (!fs.existsSync(n)) fs.writeFileSync(n, '');",
    );
    let items = p.list(&[]).unwrap();
    let mut r = p.round();
    r.many(&items, 3, &opts(), &mut |_| {}).unwrap();
    assert_eq!(r.end().len(), 0);
    std::fs::remove_file(b.root().join("new.txt")).unwrap(); // and now it is as before
    let all = p.why_all(&items[..3], Level::Dev).unwrap();
    assert!(all.iter().all(|a| !a.reuse));
}

/// The command: one that is used again and then may not be is run after all, and a red one is told once.
#[test]
fn the_command_on_many_lanes() {
    let b = Bench::new(&[
        ("a", "fs.readFileSync(j('data.txt'));"),
        ("b", ""),
        ("r", ""),
    ]);
    let run = |args: &[&str]| {
        let o = b.cmd(args).output().unwrap();
        (
            o.status.code().unwrap(),
            String::from_utf8(o.stdout).unwrap(),
        )
    };
    assert_eq!(run(&["run", "--lanes", "auto"]).0, 0);
    let (exit, said) = run(&["run", "--lanes", "3"]);
    assert_eq!(
        (exit, said.matches("files unchanged").count()),
        (0, 3),
        "{said}"
    );
    b.case("r", "assert.equal(1, 2);");
    let (exit, said) = run(&["run", "--lanes", "3"]);
    assert_eq!(exit, 1);
    assert_eq!(
        said.matches("r.test.mjs: RED (failed)").count(),
        1,
        "{said}"
    );
    assert!(said.contains("  a.test.mjs: passed in "), "{said}");
    assert!(
        said.contains("3 tests: 2 passed, 0 still green, 1 red, 0 not run, 0 left"),
        "{said}"
    );
    for bad in ["0", "x", "-1"] {
        assert_eq!(run(&["run", "--lanes", bad]).0, 2, "{bad}");
    }
    let help = b.cmd(&[]).output().unwrap().stderr;
    assert!(String::from_utf8(help).unwrap().contains("--lanes N"));
}

/// A command that nobody sees through runs in its place: beside it no green would count.
#[test]
fn any_other_command_runs_beside_nobody() {
    let b = Bench::new(&[("a", ""), ("b", ""), ("c", ""), ("d", "")]).known();
    let mut p = b.open();
    let how = Runner::Command(vec!["node".into(), "{file}".into()]);
    let items = [
        p.item("a.test.mjs", Runner::Node).unwrap(),
        p.item("b.test.mjs", how).unwrap(),
        p.item("c.test.mjs", Runner::Node).unwrap(),
        p.item("d.test.mjs", Runner::Node).unwrap(),
    ];
    for _ in 0..2 {
        let mut said = Vec::new();
        let mut on = |e: &Event| {
            if let Event::State(s) = e {
                said.push(format!("{} {}", &s.file[..1], s.state));
            }
        };
        let rows = p.round().many(&items, 3, &fresh(), &mut on).unwrap();
        assert!(rows.iter().all(|r| r.passed() && r.together.is_empty()));
        said.retain(|s| !s.ends_with("wait"));
        assert_eq!(said[..5], ["a run", "a bit", "b run", "b bit", "c run"]);
        assert_eq!(said[5], "d run");
    }
}

fn run_lanes(b: &Bench, p: &mut Project, opts: &Opts) -> (Vec<String>, aib_test::Summary) {
    let items = p.list(&[]).unwrap();
    let mut said = Vec::new();
    let mut on = |e: &Event| {
        if let Event::State(s) = e {
            let why = s.why.clone().unwrap_or_default();
            said.push(format!("{} {} {why}", &s.file[..1], s.state));
        }
    };
    let sum = p.run_lanes(&items, 2, opts, &mut on).unwrap();
    assert!(b.root().exists());
    (said, sum)
}

/// `a` was used again, and then `c` changed what it had read: it is run after all. Red then, it may
/// only be out of its order, and all are run once more, one after another.
#[test]
fn what_does_not_hold_at_the_end_is_run_on_many_lanes_too() {
    let b = Bench::new(&[
        (
            "a",
            "assert.equal(fs.readFileSync(j('note.txt'), 'utf8'), 'ok');",
        ),
        ("c", "fs.writeFileSync(j('note.txt'), 'no');"),
        ("d", "at('d'); assert.ok(!is('red'));"),
    ]);
    b.put("note.txt", "ok"); // git does not follow it
    let mut p = b.open();
    let a = p.item("a.test.mjs", Runner::Node).unwrap();
    assert!(p.run_one(&a, &opts(), &mut |_| {}).unwrap().passed());
    let (said, sum) = run_lanes(&b, &mut p, &opts());
    assert_eq!(said[0], "a reused same");
    let red: Vec<&String> = said.iter().filter(|l| l.contains(" miss ")).collect();
    assert_eq!(red, ["a miss failed"], "{said:?}");
    assert!(said.contains(&"a wait in-order".to_owned()), "{said:?}");
    assert_eq!((sum.total, sum.bit, sum.miss, sum.exit), (3, 2, 1, 1));

    // with "stop at the first red" the end does not look any further
    b.put("note.txt", "ok");
    assert!(p.run_one(&a, &opts(), &mut |_| {}).unwrap().passed());
    std::fs::write(b.sync("red"), "").unwrap();
    let first = Opts {
        stop: aib_test::Stop::FirstRed,
        ..opts()
    };
    let (said, sum) = run_lanes(&b, &mut p, &first);
    assert_eq!(said[0], "a reused same");
    assert_eq!(
        said.iter().filter(|l| l.starts_with('a')).count(),
        1,
        "{said:?}"
    );
    assert_eq!((sum.reused, sum.bit, sum.miss), (1, 1, 1));
}

/// Used again, and then not so any more: it is run after all, and changes what git follows. Once more it
/// would change nothing, so it is not asked once more. Also on one lane, and also with another red one.
#[test]
fn a_followed_file_changed_at_the_end_stays_red() {
    let note = "fs.readFileSync(j('note.txt'), 'utf8')";
    let writes = format!("if ({note} === 'no') fs.writeFileSync(j('data.txt'), 'two');");
    let wants = format!("assert.equal({note}, 'ok');");
    let b = Bench::new(&[
        ("a", &writes),
        ("b", &wants),
        ("c", "fs.writeFileSync(j('note.txt'), 'no');"),
        ("d", ""),
    ]);
    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    for lanes in [1, 4] {
        for of in [vec![0, 1, 2, 3], vec![1, 0, 2, 3], vec![0, 2]] {
            b.git(&["checkout", "-q", "data.txt"]);
            b.put("note.txt", "ok");
            for i in &items[..2] {
                assert!(p.run_one(i, &fresh(), &mut |_| {}).unwrap().passed());
            }
            let of: Vec<Item> = of.into_iter().map(|n| items[n].clone()).collect();
            let mut red = Vec::new();
            let mut on = |e: &Event| {
                if let Event::State(s) = e {
                    if s.state == "miss" {
                        red.push(s.why.clone().unwrap());
                    }
                }
            };
            let sum = p.run_lanes(&of, lanes, &opts(), &mut on).unwrap();
            assert_eq!((sum.exit, sum.wait), (1, 0), "changed_and_green {lanes}");
            assert!(red.contains(&"changed-project".to_owned()), "{red:?}");
        }
    }
}

/// Asked to stop while one that was red together runs alone: nobody knows, and the green it had is gone.
#[cfg(unix)]
#[test]
fn a_stop_in_the_run_that_counts_is_no_answer() {
    let a = "if (!process.env.AIB_TEST_KEEP.endsWith('-alone')) throw Error('red'); await new Promise(() => setInterval(() => {}, 1000));";
    let b = Bench::new(&[("a", a), ("b", "")]).known_to_cmd();
    let out = std::fs::File::create(b.sync("out")).unwrap();
    let mut c = b
        .cmd(&["run", "--lanes", "2", "--fresh", "--json"])
        .stdout(out)
        .spawn()
        .unwrap();
    fn alone(d: &Path) -> bool {
        let all = std::fs::read_dir(d).into_iter().flatten().flatten();
        all.map(|e| e.path())
            .any(|p| p.to_string_lossy().ends_with("-alone") || (p.is_dir() && alone(&p)))
    }
    until(&|| alone(&b.state()));
    ask_to_stop(&c);
    assert_eq!(c.wait().unwrap().code(), Some(4));
    let all = ledger(&b);
    let its = |l: &&Value| word(l, "file").starts_with('a');
    assert_eq!(pairs(&all)["a.test.mjs"], 1);
    let last = all.iter().rfind(its).unwrap();
    let words = ["file", "state", "why"].map(|k| word(last, k).to_owned());
    assert_eq!(words, ["a.test.mjs", "norun", "red-together"]);
    let said = b.cmd(&["why", "a.test.mjs"]).output().unwrap().stdout;
    let said = String::from_utf8(said).unwrap();
    assert!(said.contains("would run (last-not-green)"), "{said}");
}

#[cfg(unix)]
fn until(is: &dyn Fn() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !is() {
        assert!(std::time::Instant::now() < end, "it never came");
        #[allow(clippy::disallowed_methods)] // a test waits for a program
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Our own child, by its number alone.
#[cfg(unix)]
fn ask_to_stop(c: &std::process::Child) {
    let asked = Command::new("kill").arg(c.id().to_string()).status();
    assert!(asked.unwrap().success());
}

/// The same where nobody wrote or started anything.
#[cfg(unix)]
#[test]
fn a_stop_is_heard_before_the_next_one_begins() {
    let hang = "await new Promise(() => setInterval(() => {}, 1000));";
    let b = Bench::new(&["a", "b", "c", "d"].map(|n| (n, hang))).known_to_cmd();
    let out = std::fs::File::create(b.sync("out")).unwrap();
    let mut c = b
        .cmd(&["run", "--lanes", "2", "--json"])
        .stdout(out)
        .spawn()
        .unwrap();
    let said = || std::fs::read_to_string(b.sync("out")).unwrap();
    until(&|| said().matches(r#""state":"run""#).count() == 2);
    ask_to_stop(&c);
    assert_eq!(c.wait().unwrap().code(), Some(4));
    let begun = said().matches(r#""state":"run""#).count();
    assert_eq!(begun, 2, "begun_after_the_stop");
}

/// Asked to stop in the middle: what runs is ended with all it started, what was not begun is said to
/// be left, and every line is whole.
#[cfg(unix)]
#[test]
fn a_stop_in_the_middle_leaves_nothing_running() {
    let hang = |n: &str| {
        format!("const c = cp.spawn(process.execPath, ['-e', 'setInterval(() => {{}}, 1000)']); at('.{n}', process.pid + ' ' + c.pid);
        fs.renameSync(path.join(S, '.{n}'), path.join(S, '{n}')); await new Promise(() => setInterval(() => {{}}, 1000));")
    };
    let all = ["a", "b", "c", "d", "e"].map(|n| (n, hang(n)));
    let b = Bench::new(&all.each_ref().map(|(n, t)| (*n, t.as_str()))).known_to_cmd();
    let out = std::fs::File::create(b.sync("out")).unwrap();
    let mut c = b
        .cmd(&["run", "--lanes", "3", "--json"])
        .stdout(out)
        .spawn()
        .unwrap();
    until(&|| ["a", "b", "c"].iter().all(|n| b.sync(n).exists()));
    ask_to_stop(&c);
    assert_eq!(c.wait().unwrap().code(), Some(4));

    let said = std::fs::read_to_string(b.sync("out")).unwrap();
    let said: Vec<Value> = said
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let stopped = said.iter().filter(|e| word(e, "why") == "stopped");
    assert_eq!(stopped.filter(|e| word(e, "state") == "norun").count(), 3);
    let sum = said.last().unwrap();
    assert_eq!((&sum["norun"], &sum["wait"]), (&3.into(), &2.into()));
    assert!(!b.sync("d").exists() && !b.sync("e").exists());
    one_pair_each(&ledger(&b), 3);
    for n in ["a", "b", "c"] {
        for pid in std::fs::read_to_string(b.sync(n)).unwrap().split(' ') {
            let there = Command::new("ps").args(["-o", "stat=", "-p", pid]).output();
            let state = String::from_utf8(there.unwrap().stdout).unwrap();
            let state = state.trim();
            assert!(
                state.is_empty() || state.starts_with('Z'),
                "{n}: {pid} {state}"
            );
        }
    }
}
