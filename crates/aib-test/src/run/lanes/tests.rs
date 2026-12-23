//! What runs beside what is settled here by the thread that starts a program, never by time: it waits
//! until another one has come as far as the question needs.

use super::*;
use crate::run::{Level, StateEvent};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const HEAD_JS: &str = "import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs';
import path from 'node:path'; import cp from 'node:child_process';
const R = import.meta.dirname; const j = (...a) => path.join(R, ...a);
const alone = String(process.env.AIB_TEST_KEEP).endsWith('-alone');
";

struct Bench {
    dir: tempfile::TempDir,
}

impl Bench {
    /// A project with these cases, all of it committed but `note.txt`.
    fn new(cases: &[(&str, &str)]) -> Self {
        let b = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        b.put("data.txt", "one\n");
        for (f, body) in cases {
            b.put(
                &format!("{f}.test.mjs"),
                &format!("{HEAD_JS}test('x', async () => {{ {body} }});\n"),
            );
        }
        b.git(&["init", "-q"]);
        b.commit();
        b.put("note.txt", "one\n");
        b
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("p")
    }

    fn put(&self, f: &str, text: &str) {
        std::fs::create_dir_all(self.root()).unwrap();
        std::fs::write(self.root().join(f), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let o = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn open(&self) -> Project {
        Project::open(&self.root(), &self.dir.path().join("s")).unwrap()
    }
}

fn opts() -> Opts {
    Opts::new(Level::Dev)
}

/// Wait until it is so, and fail when it never is.
fn until(is: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !is() {
        assert!(Instant::now() < end, "it never came");
        #[allow(clippy::disallowed_methods)] // a test waits for a thread
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Which of the files it is, by its name before the first dot.
fn name(r: &Ready) -> String {
    let file = r.args.last().unwrap().to_string_lossy().into_owned();
    file.split('.').next().unwrap().to_owned()
}

/// The folders of those that are started side by side, and what has come to pass.
#[derive(Default)]
struct Stage {
    dirs: std::sync::Mutex<BTreeMap<String, PathBuf>>,
    said: std::sync::Mutex<Vec<StateEvent>>,
}

impl Stage {
    fn enter(&self, r: &Ready) -> String {
        let n = name(r);
        self.dirs.lock().unwrap().insert(n.clone(), r.dir.clone());
        n
    }

    fn begun(&self, n: &str) -> bool {
        self.dirs.lock().unwrap().contains_key(n)
    }

    /// Its run beside others was judged: its folder is gone.
    fn judged(&self, n: &str) -> bool {
        let dir = self.dirs.lock().unwrap().get(n).cloned();
        dir.is_some_and(|d| !d.exists())
    }

    fn told(&self, n: &str, state: &str) -> bool {
        let all = self.said.lock().unwrap();
        all.iter()
            .any(|s| s.file.starts_with(n) && s.state == state)
    }

    /// It was told that something this one may have read changed beside it.
    fn was_again(&self, n: &str) -> bool {
        let all = self.said.lock().unwrap();
        all.iter()
            .any(|s| s.file.starts_with(n) && s.together == CHANGED_TOGETHER)
    }

    /// Run all of them on as many lanes, each as `start` says.
    fn go(
        &self,
        p: &mut Project,
        files: &[&str],
        opts: &Opts,
        start: &Start<'_>,
    ) -> (Vec<Row>, Vec<String>) {
        let items: Vec<Item> = files
            .iter()
            .map(|f| p.item(&format!("{f}.test.mjs"), Runner::Node).unwrap())
            .collect();
        p.look_again();
        let mut notes = Vec::new();
        let mut on = |e: &Event| match e {
            Event::State(s) => self.said.lock().unwrap().push((**s).clone()),
            Event::Note { text } => notes.push(text.clone()),
            Event::Summary(_) => {}
        };
        let done = p.several_by(&items, 2, opts, &mut on, start, true);
        (done.into_iter().map(|d| d.1).collect(), notes)
    }
}

fn words(r: &Row) -> [&str; 3] {
    [&r.state, &r.why, &r.together]
}

const GREEN: [&str; 3] = ["bit", "", ""];
const AGAIN: [&str; 3] = ["bit", "", CHANGED_TOGETHER];
const BESIDE: [&str; 3] = ["bit", "", RAN_BESIDE];
const LOST: [&str; 3] = ["norun", OUT_OF_ORDER, ""];
const NOBODYS: [&str; 3] = ["norun", "tree-changed", ""];
/// Starts another program, and changes nothing.
const BLIND: &str = "cp.execFileSync('git', ['--version']);";

/// Two that only look at themselves, both there at once: greens like any other.
#[test]
fn quiet_ones_beside_each_other_are_used_again() {
    let b = Bench::new(&[("a", ""), ("b", "fs.readFileSync(j('data.txt'));")]);
    let s = Stage::default();
    let mut p = b.open();
    let (rows, notes) = s.go(&mut p, &["a", "b"], &opts(), &|r| {
        s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        r.run()
    });
    assert_eq!([words(&rows[0]), words(&rows[1])], [GREEN; 2]);
    assert!(notes.is_empty(), "{notes:?}");
    for r in &rows {
        assert!(r.cannot.is_empty(), "{:?}", r.cannot);
        let i = p.item(&r.file, Runner::Node).unwrap();
        assert!(p.why(&i, Level::Dev).unwrap().reuse);
    }
}

/// A file git follows changes and nobody saw by whom: all that ran then are run alone.
#[test]
fn a_followed_file_that_moves_sends_all_that_run_back() {
    let b = Bench::new(&[("a", ""), ("b", "")]);
    let s = Stage::default();
    let starts = AtomicUsize::new(0);
    let (rows, notes) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        starts.fetch_add(1, Ordering::SeqCst);
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        if n == "a" {
            b.put("data.txt", "two\n");
        } else {
            until(|| s.judged("a"));
            b.put("data.txt", "one\n"); // as it was: `b` alone would find nothing
        }
        r.run()
    });
    assert_eq!([words(&rows[0]), words(&rows[1])], [AGAIN; 2]);
    assert_eq!(starts.into_inner(), 2, "the second time they are alone");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("data.txt: changed"), "{notes:?}");
}

/// A followed file is another at the end, and nothing changes it again when it runs alone: it can have been
/// the one that starts a program, and that one is no green. Where there is none, it is none of them.
#[test]
fn a_followed_file_that_nobody_changed_is_no_green() {
    let once = "if (fs.readFileSync(j('data.txt'), 'utf8') === 'one\\n') cp.execFileSync(process.execPath, ['-e', 'fs.writeFileSync(`data.txt`, `z`)'], { cwd: R, env: {} });";
    for (a, want) in [(once, [LOST; 2]), ("", [NOBODYS, NOBODYS])] {
        let b = Bench::new(&[("a", a), ("b", "")]);
        let s = Stage::default();
        let (rows, notes) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
            let n = s.enter(r);
            until(|| s.begun("a") && s.begun("b"));
            until(|| n == "a" || s.judged("a"));
            let ran = r.run();
            if a.is_empty() && n == "a" {
                b.put("data.txt", "z");
            }
            ran
        });
        assert_eq!([words(&rows[0]), words(&rows[1])], want, "{a}");
        if a.is_empty() {
            assert_eq!(rows[0].cannot, ["data.txt"]);
        }
        let blame = notes.iter().filter(|n| n.contains("none of them"));
        assert_eq!(blame.count(), 1, "{notes:?}");
        assert!(s.told("a", "norun") && !s.told("a", "bit"));
        let text = std::fs::read_to_string(b.root().join("data.txt")).unwrap();
        assert_eq!(text, "z", "it is nobody's to put back");
    }
}

/// The project is a folder in a git project: the one that changes a file of it is found all the same,
/// and nobody else is blamed.
#[test]
fn who_changed_a_file_is_found_in_a_folder_of_a_git_project_too() {
    let b = Bench::new(&[("a", "fs.writeFileSync(j('data.txt'), 'z');"), ("b", "")]);
    std::fs::rename(b.root().join(".git"), b.dir.path().join(".git")).unwrap();
    b.commit();
    let s = Stage::default();
    let (rows, notes) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        until(|| n == "a" || s.judged("a"));
        r.run()
    });
    assert_eq!(rows[0].why, "changed-project");
    assert_eq!(words(&rows[1]), LOST);
    let blame = notes.iter().find(|n| n.contains("none of them"));
    assert_eq!(blame, None);
}

/// Another commit under the tests, with nothing left that is not as committed.
#[test]
fn another_commit_is_no_green_for_those_that_ran_then() {
    let b = Bench::new(&[("a", ""), ("b", "")]);
    let s = Stage::default();
    let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        if n == "a" {
            b.put("data.txt", "two\n");
            b.commit();
        } else {
            until(|| s.judged("a"));
        }
        r.run()
    });
    assert_eq!([words(&rows[0]), words(&rows[1])], [NOBODYS; 2]);
    assert_eq!(rows[0].cannot, [HEAD]);
}

/// One writes a file git does not know and puts it back; the other one read it. The one that wrote
/// has ended, or goes on still.
#[test]
fn what_another_one_wrote_was_read_beside_it() {
    let writes = "const was = fs.readFileSync(j('note.txt')); fs.writeFileSync(j('note.txt'), 'x'); fs.writeFileSync(j('note.txt'), was);";
    for goes_on in [false, true] {
        let b = Bench::new(&[
            ("a", writes),
            ("b", "fs.readFileSync(j('note.txt'));"),
            ("c", ""),
        ]);
        let s = Stage::default();
        let wrote = AtomicBool::new(false);
        let (rows, _) = s.go(&mut b.open(), &["a", "b", "c"], &opts(), &|r| {
            let n = s.enter(r);
            until(|| n == "c" || (s.begun("a") && s.begun("b")));
            if n == "b" {
                until(|| wrote.load(Ordering::SeqCst) && (goes_on || s.judged("a")));
            }
            let ran = r.run();
            if n == "a" {
                wrote.store(true, Ordering::SeqCst);
                until(|| !goes_on || (s.judged("b") && s.begun("c")));
            }
            ran
        });
        let got: Vec<_> = rows.iter().map(words).collect();
        // (the third one began beside the first one, or not at all)
        let third = if goes_on {
            LOST
        } else {
            ["wait", OUT_OF_ORDER, ""]
        };
        assert_eq!(got, [LOST, LOST, third], "goes on: {goes_on}");
    }
}

/// What it had read is not so any more, and nobody was seen to write it.
#[test]
fn what_it_read_changed_beside_it() {
    let b = Bench::new(&[
        ("a", "fs.readFileSync(j('note.txt'));"),
        ("b", "const n = path.join(fs.mkdtempSync(path.join((await import('node:os')).tmpdir(), 'x-')), 'f'); fs.writeFileSync(n, '1'); fs.readFileSync(n); fs.writeFileSync(n, '22');"),
    ]);
    let s = Stage::default();
    let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        let ran = r.run();
        if n == "a" {
            b.put("note.txt", "two\n");
        }
        ran
    });
    assert!(s.was_again("a"));
    assert_eq!(words(&rows[0]), AGAIN);
    assert_eq!(words(&rows[1]), GREEN, "it did that itself");
}

/// Nobody can say what one read that starts another program; its neighbour wrote in the project.
#[test]
fn one_that_nobody_sees_through_may_have_read_it() {
    let b = Bench::new(&[("a", "fs.writeFileSync(j('new.txt'), 'x');"), ("b", BLIND)]);
    let s = Stage::default();
    let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        until(|| n == "a" || s.judged("a"));
        r.run()
    });
    assert_eq!([words(&rows[0]), words(&rows[1])], [LOST; 2]);
}

/// Its neighbour starts a program, long after this one has ended or before it: what that did nobody
/// knows, so this green is no answer, and it is not told.
#[test]
fn a_green_beside_one_that_nobody_sees_through_is_none() {
    for before in [false, true] {
        let b = Bench::new(&[("a", BLIND), ("b", "")]);
        let s = Stage::default();
        let mut p = b.open();
        let (rows, _) = s.go(&mut p, &["a", "b"], &opts(), &|r| {
            let n = s.enter(r);
            until(|| s.begun("a") && s.begun("b"));
            let first = if before { "a" } else { "b" };
            until(|| n == first || s.judged(first));
            assert!(!s.told("b", "bit"), "too soon");
            r.run()
        });
        assert_eq!([words(&rows[0]), words(&rows[1])], [LOST; 2]);
        let all = s.said.lock().unwrap();
        let of_b: Vec<_> = all.iter().filter(|e| e.file.starts_with('b')).collect();
        assert_eq!(of_b.len(), 3, "it begins and ends once");
        let i = p.item("b.test.mjs", Runner::Node).unwrap();
        assert!(!p.why(&i, Level::Dev).unwrap().reuse);
    }
}

/// What nobody saw is known only when its whole record is read: a Node it started never came to its end.
#[test]
fn one_whose_record_has_no_end_was_not_seen_through() {
    let kills = "const c = cp.spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)']); c.kill('SIGKILL'); await new Promise((r) => c.on('close', r));";
    let b = Bench::new(&[("a", kills), ("b", "")]);
    let s = Stage::default();
    let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
        s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        r.run()
    });
    assert_eq!([words(&rows[0]), words(&rows[1])], [LOST; 2]);
    assert_eq!(rows[0].cannot, ["ended-early"]);
}

/// The one that started a program is known the next time: it runs beside nobody,
/// in its place, and the others pay no second time. The same for what has no recorder.
#[test]
fn what_nobody_sees_through_runs_beside_nobody_the_next_time() {
    // (others make theirs in the folder above; and a port has one owner)
    let port = "const s = (await import('node:net')).default.createServer(); await new Promise((r) => { s.on('error', r); s.listen(38917, '127.0.0.1', r); }); s.close();";
    let writes = "fs.writeFileSync(j('new.txt'), 'x');";
    for body in [BLIND, writes, "fs.readdirSync(j('..'));", port] {
        the_next_time(body);
    }
}

fn the_next_time(body: &str) {
    let b = Bench::new(&[("a", body), ("b", ""), ("c", "")]);
    let s = Stage::default();
    let mut p = b.open();
    s.go(&mut p, &["a", "b"], &opts(), &Ready::run);
    // (not for this alone)
    std::fs::remove_file(p.state.join("alone").join("all")).unwrap();
    let order = |s: &Stage| -> Vec<String> {
        let all = s.said.lock().unwrap();
        let some = all.iter().filter(|e| e.state != "wait");
        some.map(|e| format!("{} {}", &e.file[..1], e.state))
            .collect()
    };
    let fresh = Opts {
        fresh: true,
        ..opts()
    };
    let s = Stage::default();
    let (rows, _) = s.go(&mut p, &["a", "b", "c"], &fresh, &|r| {
        assert_ne!(name(r), "a", "it was begun beside others");
        r.run()
    });
    assert!(rows.iter().all(|r| words(r) == GREEN), "{rows:?}");
    assert_eq!(order(&s)[..2], ["a run", "a bit"]);

    let release = Opts::new(Level::Release);
    let never = |r: &Ready| -> Ran { panic!("{} runs beside others", name(r)) };
    let s = Stage::default();
    let (rows, _) = s.go(&mut p, &["b", "c"], &release, &never);
    assert!(rows.iter().all(Row::passed));
    assert_eq!(order(&s), ["b run", "b bit", "c run", "c bit"]);
}

/// A test that changes a followed file to the same bytes each time changes nothing the second time.
/// It is known all the same, and the one beside it is not blamed.
#[test]
fn one_that_writes_the_same_once_more_is_no_green() {
    let by_node = "cp.execFileSync(process.execPath, ['-e', 'fs.writeFileSync(`data.txt`, `z`)'], { cwd: R, env: {} });";
    for (body, want) in [
        ("fs.writeFileSync(j('data.txt'), 'z');", "changed-project"),
        (
            "fs.rmSync(j('data.txt'), { force: true });",
            "changed-project",
        ),
        (by_node, OUT_OF_ORDER),
        // the second time it changes it again: the first bytes are still the ones that are told first
        ("fs.appendFileSync(j('data.txt'), 'z');", "changed-project"),
    ] {
        let b = Bench::new(&[("a", body), ("b", "")]);
        let s = Stage::default();
        let (rows, notes) = s.go(&mut b.open(), &["a", "b"], &opts(), &|r| {
            let n = s.enter(r);
            until(|| s.begun("a") && s.begun("b"));
            until(|| n == "a" || s.judged("a"));
            r.run()
        });
        assert_eq!(rows[0].why, want, "{body}");
        assert!(!rows[0].passed());
        if want == "changed-project" {
            assert_eq!(words(&rows[1]), LOST, "{body}");
            let blamed = notes.iter().any(|n| n.contains("none of them"));
            assert!(!blamed, "{notes:?}");
            let said = rows[0].fails[0].message.clone().unwrap();
            let kept = said.rsplit(" is in ").next().unwrap();
            assert_eq!(std::fs::read_to_string(kept).unwrap(), "one\n");
        }
    }
}

const NOT_BESIDE: &str = "assert.ok(alone);";

/// Red beside others and green alone: said, kept, run alone from then on, until its file changes.
#[test]
fn red_together_and_green_alone_is_said_and_kept() {
    let b = Bench::new(&[
        ("a", NOT_BESIDE),
        ("b", ""),
        ("c", "assert.ok(false);"),
        ("d", ""),
    ]);
    let s = Stage::default();
    let mut p = b.open();
    let (rows, notes) = s.go(&mut p, &["a", "b", "c"], &opts(), &Ready::run);
    assert_eq!(words(&rows[0]), ["bit", "", RED_TOGETHER]);
    assert_eq!(words(&rows[1]), GREEN);
    assert_eq!(words(&rows[2]), ["miss", "failed", ""], "red alone is red");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("a.test.mjs: not green while"),
        "{notes:?}"
    );
    let last = |f: &str| {
        let all = s.said.lock().unwrap();
        all.iter().rfind(|e| e.file.starts_with(f)).unwrap().clone()
    };
    assert_eq!(last("a").together, RED_TOGETHER);
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    let a = p.why(&i, Level::Dev).unwrap();
    assert!(!a.reuse, "now red, now green: {a:?}");
    assert_eq!(a.detail, [RED_TOGETHER]);

    // the next round, also of another program: the others wait until it is done
    let order = |rows: &Stage| -> Vec<String> {
        let all = rows.said.lock().unwrap();
        let some = all.iter().filter(|e| e.state != "wait");
        some.map(|e| format!("{} {}", &e.file[..1], e.state))
            .collect()
    };
    let fresh = Opts {
        fresh: true,
        ..opts()
    };
    let s = Stage::default();
    let starts = |r: &Ready| {
        assert_ne!(name(r), "a", "it was begun beside others");
        r.run()
    };
    let (rows, _) = s.go(&mut b.open(), &["a", "b", "d"], &fresh, &starts);
    assert_eq!(rows[0].together, "", "it is run once");
    assert_eq!(order(&s)[..2], ["a run", "a miss"]); // (it wants its second run)

    // another text, another test: in its place the first time, and then beside others again
    b.put("a.test.mjs", &format!("{HEAD_JS}test('x', () => {{}});\n"));
    for want in [["a run", "a bit"], ["a run", "b run"]] {
        let s = Stage::default();
        s.go(&mut b.open(), &["a", "b"], &fresh, &Ready::run);
        assert_eq!(order(&s)[..2], want);
    }
}

/// Out of time beside others is no answer either: it is asked alone, with a limit of its own.
#[test]
fn out_of_time_beside_others_is_asked_alone() {
    let hang = "await new Promise((r) => setTimeout(r, 60_000));";
    for last in [false, true] {
        let b = Bench::new(&[("a", &format!("if (!alone) {hang}")), ("b", "")]);
        let s = Stage::default();
        let opts = Opts {
            timeout: Duration::from_secs(3),
            ..opts()
        };
        let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts, &|r| {
            let n = s.enter(r);
            until(|| s.begun("a") && s.begun("b"));
            until(|| n == "a" || !last || s.judged("a"));
            r.run()
        });
        assert_eq!(words(&rows[0]), ["bit", "", RED_TOGETHER]);
        assert_eq!(words(&rows[1]), BESIDE, "last={last}");
    }
    let b = Bench::new(&[("a", hang), ("b", "")]);
    let opts = Opts {
        timeout: Duration::from_secs(2),
        ..opts()
    };
    let (rows, _) = Stage::default().go(&mut b.open(), &["a", "b"], &opts, &Ready::run);
    assert_eq!(words(&rows[0]), ["norun", "timed-out", ""]);
}

/// With "stop at the first red" nothing new begins until it is known whether a red one is red.
#[test]
fn the_first_red_counts_when_it_is_red_alone() {
    let first = Opts {
        stop: Stop::FirstRed,
        ..opts()
    };
    for red in [true, false] {
        let a = if red { "assert.ok(false);" } else { NOT_BESIDE };
        let b = Bench::new(&[("a", a), ("b", ""), ("c", ""), ("d", "")]);
        let s = Stage::default();
        let (rows, _) = s.go(&mut b.open(), &["a", "b", "c", "d"], &first, &|r| {
            let n = s.enter(r);
            // `b` ends only after `a` was found red, so that a lane is free in between
            until(|| n != "b" || s.judged("a"));
            assert!(
                n < "c".into() || s.told("a", "bit"),
                "{n} was begun too soon"
            );
            r.run()
        });
        let got: Vec<_> = rows.iter().map(words).collect();
        let left = ["wait", "first-red", ""];
        if red {
            assert_eq!(got, [["miss", "failed", ""], GREEN, left, left]);
            assert!(!s.told("c", "wait") && !s.told("d", "wait"));
        } else {
            assert_eq!(got, [["bit", "", RED_TOGETHER], GREEN, GREEN, GREEN]);
        }
    }
}

/// A thread breaks: what runs beside it comes to its end, nothing more is begun, and nothing goes on.
#[test]
fn a_lane_that_breaks_leaves_nothing_behind() {
    let b = Bench::new(&[("a", ""), ("b", ""), ("c", ""), ("d", "")]);
    let mut p = b.open();
    let i = p.item("a.test.mjs", Runner::Node).unwrap();
    p.run_one(&i, &opts(), &mut |_| {}).unwrap();
    let s = Stage::default();
    let on = AtomicUsize::new(0);
    let fresh = Opts {
        fresh: true,
        ..opts()
    };
    let (rows, _) = s.go(&mut p, &["a", "b", "c", "d"], &fresh, &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        if n == "a" {
            panic!("this lane is meant to break");
        }
        on.fetch_add(1, Ordering::SeqCst);
        until(|| s.told("a", "norun"));
        let ran = r.run();
        on.fetch_sub(1, Ordering::SeqCst);
        ran
    });
    let got: Vec<_> = rows.iter().map(words).collect();
    let left = ["wait", LANE_LOST, ""];
    // (nobody knows what `a` did beside `b`, and nothing more is begun)
    assert_eq!(got, [["norun", LANE_LOST, ""], LOST, left, left]);
    assert!(!s.judged("a"), "first bytes may be in its folder");
    assert_eq!(on.into_inner(), 0);
    assert!(
        !p.why(&i, Level::Dev).unwrap().reuse,
        "it may have half run"
    );
}

/// The caller breaks while it is told something: it hears of it only when what runs has ended.
#[test]
fn a_caller_that_breaks_waits_for_what_runs() {
    let b = Bench::new(&[("a", ""), ("b", "")]);
    let (on, told) = (AtomicUsize::new(0), AtomicBool::new(false));
    let mut p = b.open();
    let items = p.list(&[]).unwrap();
    let start = |r: &Ready| {
        on.fetch_add(1, Ordering::SeqCst);
        until(|| told.load(Ordering::SeqCst));
        let ran = r.run();
        on.fetch_sub(1, Ordering::SeqCst);
        ran
    };
    let broke = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut say = |e: &Event| {
            if matches!(e, Event::State(s) if s.state == "run" && s.file.starts_with('b')) {
                told.store(true, Ordering::SeqCst);
                panic!("this caller is meant to break");
            }
        };
        p.several_by(&items, 2, &opts(), &mut say, &start, true)
    }));
    assert!(broke.is_err());
    assert_eq!(on.into_inner(), 0, "a program went on");
    for i in &items {
        assert!(!b.open().why(i, Level::Dev).unwrap().reuse);
    }
}

/// While others are used again, or the next one is got ready, which takes its time, one that runs may
/// end: it is judged before the next one begins, that could put back what it left.
#[test]
fn nobody_begins_before_what_has_ended_is_judged() {
    ends_meanwhile("m", "reused");
    ends_meanwhile("z", "run");
}

/// `a` ends while it is told that `file` is `state`.
fn ends_meanwhile(file: &str, state: &str) {
    let b = Bench::new(&[("a", ""), ("m", ""), ("z", "")]);
    let mut p = b.open();
    let i = p.item("m.test.mjs", Runner::Node).unwrap();
    assert!(p.run_one(&i, &opts(), &mut |_| {}).unwrap().passed());
    let names = ["a.test.mjs", "m.test.mjs", "z.test.mjs"];
    let items: Vec<Item> = names
        .iter()
        .map(|f| p.item(f, Runner::Node).unwrap())
        .collect();
    let s = Stage::default();
    let a_ended = AtomicBool::new(false);
    let mut used = false;
    let mut on = |e: &Event| {
        if matches!(e, Event::State(e) if e.state == state && e.file.starts_with(file)) {
            used = true;
            until(|| a_ended.load(Ordering::SeqCst));
            #[allow(clippy::disallowed_methods)] // its thread has one more line to go
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    let begun_early = AtomicBool::new(false);
    let start = |r: &Ready| {
        let n = s.enter(r);
        if n == "z" && !s.judged("a") {
            begun_early.store(true, Ordering::SeqCst);
        }
        let ran = r.run();
        if n == "a" {
            a_ended.store(true, Ordering::SeqCst);
        }
        ran
    };
    let done = p.several_by(&items, 2, &opts(), &mut on, &start, true);
    assert!(used && done.iter().all(|d| d.0 != State::Miss));
    assert!(
        !begun_early.into_inner(),
        "begun_before_it_was_judged {file}"
    );
}

/// Git says nothing any more: then nobody watches, and what ran in that time is run alone; and nobody can
/// say that nothing changed while the first of them ran. Where it says nothing from the start, they are
/// run one after another.
#[test]
fn without_an_answer_of_git_nobody_runs_beside_another() {
    let b = Bench::new(&[("a", ""), ("b", ""), ("c", ""), ("d", "")]);
    let s = Stage::default();
    let head = b.root().join(".git/HEAD");
    let (rows, _) = s.go(&mut b.open(), &["a", "b", "c", "d"], &opts(), &|r| {
        let n = s.enter(r);
        until(|| n > "b".into() || (s.begun("a") && s.begun("b")));
        if n == "a" {
            std::fs::remove_file(&head).unwrap();
        }
        // `b` goes on until git was asked in vain, and the others begin after that
        until(|| n != "b" || s.judged("a"));
        until(|| n != "c" || s.begun("d"));
        r.run()
    });
    let got: Vec<_> = rows.iter().map(words).collect();
    assert_eq!(got, [NOBODYS, NOBODYS, AGAIN, AGAIN]);
    let b = Bench::new(&[("a", ""), ("b", "")]);
    std::fs::remove_file(b.root().join(".git/HEAD")).unwrap();
    let never = |r: &Ready| -> Ran { panic!("{} runs beside others", name(r)) };
    let (rows, _) = s.go(&mut b.open(), &["a", "b"], &opts(), &never);
    assert_eq!([words(&rows[0]), words(&rows[1])], [GREEN; 2]);
}

/// Red together, and the round is over before it could be asked alone: no red, and no green either.
#[test]
fn one_that_is_not_asked_alone_any_more_is_no_answer() {
    let red = "assert.ok(false);";
    let b = Bench::new(&[("a", red), ("b", ""), ("c", "")]);
    let mut p = b.open();
    let i = p.item("b.test.mjs", Runner::Node).unwrap();
    p.run_one(&i, &opts(), &mut |_| {}).unwrap();
    let s = Stage::default();
    let first = Opts {
        stop: Stop::FirstRed,
        fresh: true,
        ..opts()
    };
    let (rows, _) = s.go(&mut p, &["a", "b", "c"], &first, &|r| {
        let n = s.enter(r);
        until(|| s.begun("a") && s.begun("b"));
        let mut ran = r.run();
        if let (true, Ok((run, _))) = (n == "b", &mut ran) {
            run.rc = Some(1); // as if it had failed beside `a`
        }
        ran
    });
    let got: Vec<_> = rows.iter().map(words).collect();
    let left = ["wait", "first-red", ""];
    assert_eq!(
        got,
        [["miss", "failed", ""], ["norun", RED_TOGETHER, ""], left]
    );
    assert!(s.told("b", "norun"));
    let a = b.open().why(&i, Level::Dev).unwrap();
    assert_eq!(
        a.why, "last-not-green",
        "the green before it does not stand"
    );
}
