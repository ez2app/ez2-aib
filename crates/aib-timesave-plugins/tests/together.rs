//! The four plugins as the programs they are, installed in a plugin area, with the base: each
//! alone, every combination of them, and ones that lie (DESIGN-four-plugins-delta-1222-r3 §9).
//! In this version whatever they say, every item runs and every result is the one without them.
#![allow(clippy::unwrap_used)]

use aib_timesave::ask::{program, Area, Heard, GRADE, HOSTS, PLUGINS, PRECHECK, SHADOW};
use aib_timesave::engines::{Commands, Knives};
use aib_timesave::item::{Item, State, What};
use aib_timesave::ledger::{history, now_ms};
use aib_timesave::pack::{manifest, pack};
use aib_timesave::round::{run, Engine, Event, Here, Now, Opts, Summary, Tell};
use aib_timesave::tree;
use aib_timesave_api::{Host, Need};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FIXTURE: &str = env!("CARGO_BIN_EXE_timesave-test-fixture");
const BINS: [&str; 4] = [
    env!("CARGO_BIN_EXE_timesave-grade"),
    env!("CARGO_BIN_EXE_timesave-precheck"),
    env!("CARGO_BIN_EXE_timesave-shadow"),
    env!("CARGO_BIN_EXE_timesave-hosts"),
];

struct World {
    _d: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    /// Outside the project: a run writes here, and the project stays as it was.
    log: PathBuf,
    dir: PathBuf,
    /// What git says was changed.
    changed: RefCell<Vec<String>>,
}

fn world() -> World {
    let d = tempfile::tempdir().unwrap();
    let p = |n: &str| d.path().join(n);
    std::fs::create_dir_all(p("project/src")).unwrap();
    std::fs::create_dir_all(p("home/plugins")).unwrap();
    std::fs::write(p("project/src/a.txt"), "one good line\nand another\n").unwrap();
    World {
        home: p("home"),
        root: p("project"),
        log: p("log"),
        dir: p("state"),
        changed: RefCell::default(),
        _d: d,
    }
}

impl World {
    fn check(&self, name: &str, stage: u32, how: &str, ms: u32) -> Item {
        let argv = [
            FIXTURE,
            "run",
            self.log.to_str().unwrap(),
            name,
            how,
            &ms.to_string(),
        ];
        let argv = argv.iter().map(|s| (*s).to_owned()).collect();
        Item::command(stage, name.into(), argv, String::new(), stage == 2)
    }

    /// Seven: a build, tests that pass, fail and find nothing, and one whose program is not here.
    fn items(&self) -> Vec<Item> {
        let mut v = vec![
            // the slow one of those that pass: ① puts it behind the quick ones
            self.check("t-pass", 2, "pass", 200),
            self.check("build", 1, "pass", 0),
            self.check("t-none", 2, "none", 0),
            self.check("t-pass2", 2, "pass", 0),
            self.check("t-fail", 2, "fail", 0),
            self.check("t-pass3", 2, "pass", 0),
        ];
        let gone = vec!["no-such-program-here".to_owned()];
        v.push(Item::command(2, "t-gone".into(), gone, String::new(), true));
        v
    }

    fn here(&self) -> Here {
        Here {
            tree: tree::hash(&self.root),
            env: Some("e".into()),
            changed: self.changed.borrow().clone(),
            of_commit: false,
        }
    }

    fn opts() -> Opts {
        let host = |name: &str| Host {
            name: name.into(),
            slots: 1,
        };
        Opts {
            hosts: vec![host("here"), host("second")],
            ..Opts::default()
        }
    }

    fn go(&self, items: Vec<Item>, opts: &Opts) -> (Summary, Vec<(String, State)>) {
        let engine = Commands {
            root: self.root.clone(),
            limit: Duration::from_secs(60),
            agreed: Box::new(|| Ok(())),
        };
        self.go_with(items, opts, &engine)
    }

    /// The round, and every end in the order they came.
    fn go_with(
        &self,
        items: Vec<Item>,
        opts: &Opts,
        engine: &dyn Engine,
    ) -> (Summary, Vec<(String, State)>) {
        let mut ends = Vec::new();
        let mut show = |e: &Event<'_>| {
            assert_eq!(
                e.counts.iter().sum::<usize>(),
                items.len(),
                "reason: sum_off"
            );
            if e.row.state.ended() {
                ends.push((e.item.label.clone(), e.row.state));
            }
        };
        let mut area = Area::read(&self.home);
        let s = run(
            &self.root,
            &self.dir,
            items.clone(),
            &self.here(),
            &mut area,
            engine,
            opts,
            &mut show,
        )
        .unwrap();
        (s, ends)
    }

    /// The names the checks wrote down themselves, in order; then the paper is blank again.
    fn ran(&self) -> Vec<String> {
        let t = std::fs::read_to_string(&self.log).unwrap_or_default();
        let _ = std::fs::remove_file(&self.log);
        t.lines().map(str::to_owned).collect()
    }

    fn switch(&self, on: &[bool; 4]) {
        let file = aib_plugin::switches_file(&self.home);
        for (n, on) in PLUGINS.iter().zip(on) {
            aib_plugin::set_switch(&file, n, *on).unwrap();
        }
    }

    fn install(&self, names: &[&str]) {
        let bins = Path::new(BINS[0]).parent().unwrap();
        pack(bins, &self.home.join("plugins"), names).unwrap();
    }

    /// Plugin `name`, whose program is the one that lies.
    fn install_liar(&self, name: &str, how: &str) {
        let folder = self.home.join("plugins").join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        let exe = std::fs::read(FIXTURE).unwrap();
        let to = aib_plugin::exe_path(&folder, &format!("bin/{name}"), cfg!(windows));
        std::fs::copy(FIXTURE, to).unwrap();
        std::fs::write(
            folder.join("aib-plugin.json"),
            manifest(name, &exe).unwrap(),
        )
        .unwrap();
        std::fs::write(folder.join("lie"), how).unwrap();
    }
}

fn sorted(mut v: Vec<(String, State)>) -> Vec<(String, State)> {
    v.sort();
    v
}

/// What each of the seven is, whoever has an opinion.
fn truth() -> Vec<(String, State)> {
    sorted(
        [
            ("t-pass", State::Bit),
            ("build", State::Bit),
            ("t-none", State::NoRun),
            ("t-pass2", State::Bit),
            ("t-fail", State::Miss),
            ("t-pass3", State::Bit),
            ("t-gone", State::NoRun),
        ]
        .map(|(n, s)| (n.to_owned(), s))
        .to_vec(),
    )
}

fn heard<'a>(s: &'a Summary, name: &str) -> &'a Heard {
    &s.heard.iter().find(|(n, _)| *n == name).unwrap().1
}

/// Six programs start and one is not here: with every round.
fn all_ran(w: &World, what: &str) {
    let mut ran = w.ran();
    assert_eq!(ran.first().map(String::as_str), Some("build"), "{what}");
    ran.sort();
    let want = ["build", "t-fail", "t-none", "t-pass", "t-pass2", "t-pass3"];
    assert_eq!(ran, want, "reason: not_every_item_once with {what}");
}

/// Of each that was asked, and of no other: what it would save and what it cost; in the record too.
fn written_down(w: &World, s: &Summary, on: [bool; 4]) {
    let names: Vec<&str> = s.saved.iter().map(|x| x.plugin).collect();
    let want: Vec<&str> = PLUGINS
        .into_iter()
        .zip(on)
        .filter(|(_, on)| *on)
        .map(|(n, _)| n)
        .collect();
    assert_eq!(names, want, "reason: others_written_down");
    assert_eq!(s.not_counted, Some("again"));
    for x in &s.saved {
        assert!(x.cost > 0.0, "reason: no_cost {}", x.plugin);
        match x.plugin {
            GRADE => assert_eq!((x.saves, x.why), (None, Some("no-new-red"))),
            // the one of 200 ms among them, and it ran again all the same
            SHADOW => assert!(x.saves.unwrap() > 0.15 && x.alone == x.saves, "{x:?}"),
            // its program is not here: it was over at once
            PRECHECK => assert_eq!(x.saves, Some(0.0)),
            _ => assert_eq!((x.saves, x.why), (None, Some("no-data"))),
        }
    }
    let file = w.dir.join("rounds").join(format!("{}.jsonl", s.round));
    let text = std::fs::read_to_string(file).unwrap();
    let rows = text
        .lines()
        .filter(|l| l.contains(r#""ev":"saved""#))
        .count();
    assert_eq!(
        rows,
        usize::from(!want.is_empty()),
        "reason: not_in_the_record"
    );
}

#[test]
fn every_combination_runs_every_item_and_ends_as_without_plugins() {
    let w = world();
    w.install(&PLUGINS);
    // one round first, so that ③ and ① have a last run to go by
    w.switch(&[false; 4]);
    let (s, ends) = w.go(w.items(), &World::opts());
    assert_eq!(sorted(ends), truth());
    assert!(s.heard.iter().all(|(_, h)| *h == Heard::Off));
    assert_eq!((s.complete, s.exit()), (true, 1));
    all_ran(&w, "all off");
    for n in 0..16_u8 {
        let on: [bool; 4] = std::array::from_fn(|k| n & (1 << k) != 0);
        w.switch(&on);
        let (s, ends) = w.go(w.items(), &World::opts());
        let at = |name: &str| ends.iter().position(|(n, _)| n == name).unwrap();
        // what did not pass the last time is first in its stage with any of them and with none
        let red: Vec<usize> = ["t-none", "t-fail", "t-gone"].map(at).to_vec();
        assert!(
            red.iter().all(|n| *n < 4),
            "reason: red_not_first with {on:?}"
        );
        let slow_first = at("t-pass") < at("t-pass2").min(at("t-pass3"));
        assert_eq!(sorted(ends), truth(), "reason: other_result with {on:?}");
        all_ran(&w, &format!("{on:?}"));
        assert_eq!(s.count(State::Reused), 0);
        assert_eq!((s.cannot_wrong, s.same_wrong), (0, 0), "{on:?}");
        for (name, on) in PLUGINS.iter().zip(on) {
            let h = heard(&s, name);
            // each one that is on really had something to say, or this cell tests nothing
            let want = match *name {
                _ if !on => Heard::Off,
                GRADE => Heard::Taken(7),
                PRECHECK => Heard::Taken(1),
                SHADOW => Heard::Taken(4),
                _ => Heard::Taken(7),
            };
            assert_eq!(*h, want, "{name}");
        }
        // ① alone changes the order of the rest
        assert_ne!(slow_first, on[0], "reason: rank_not_used with {on:?}");
        written_down(&w, &s, on);
    }
}

/// An engine that ends every check as it is told to, in the seconds it is told, two at once.
struct Fixed {
    ends: Vec<(&'static str, State, f64)>,
    single: bool,
}
impl Engine for Fixed {
    fn one_by_one(&self) -> bool {
        self.single
    }
    fn at_once(&self) -> usize {
        if self.single {
            1
        } else {
            2
        }
    }
    fn run(&self, items: &[&Item], _: bool, tell: Tell<'_>) -> Result<(), String> {
        for i in items {
            let (_, state, secs) = self.ends.iter().find(|e| e.0 == i.label).unwrap();
            let mut now = Now::at(*state);
            now.secs = Some(*secs);
            tell(i.id(), now);
        }
        Ok(())
    }
}

fn of<'a>(s: &'a Summary, name: &str) -> &'a aib_timesave::saved::Saved {
    s.saved.iter().find(|x| x.plugin == name).unwrap()
}

/// From a real round to the numbers, worked out by hand.
#[test]
fn what_is_written_down_is_what_the_round_was() {
    use State::{Bit, Miss, NoRun, Unsure};
    let w = world();
    w.install(&[PRECHECK, SHADOW]);
    let gone = |n: &str| {
        let argv = vec![format!("no-such-program-{n}")];
        Item::command(2, n.into(), argv, String::new(), true)
    };
    let names = ["k", "a", "b", "c", "d", "g", "h"];
    let one = |n: &str| match n {
        "g" | "h" => gone(n),
        n => w.check(n, 2, "pass", 0),
    };
    let mut items = names.map(one).to_vec();
    // a tool that keeps what it built
    items[1].cached = true;
    let go = |ends: [(State, f64); 7]| {
        let ends = names.into_iter().zip(ends).map(|(n, (s, t))| (n, s, t));
        let e = Fixed {
            ends: ends.collect(),
            single: false,
        };
        w.go_with(items.clone(), &World::opts(), &e).0
    };
    let first = [
        (Unsure, 60.0),
        (Bit, 1.0),
        (Bit, 30.0),
        (Bit, 20.0),
        (Bit, 10.0),
        (NoRun, 50.0),
        (Unsure, 70.0),
    ];
    let s = go(first);
    assert_eq!(s.not_counted, Some("first"));
    assert_eq!(of(&s, SHADOW).why, Some("no-data"), "reason: nought_said");

    // ③ was wrong about b, ② about h. By itself: g to 5; k 11, a 9, b 12, c 13, d 13, h 20.
    // Without what ③ was right about (a, c, d): k 11, b 8, h 15; without g too: k 6, b 3, h 10
    let mut then = [
        (Unsure, 6.0),
        (Bit, 4.0),
        (Miss, 3.0),
        (Bit, 2.0),
        (Bit, 1.0),
        (NoRun, 5.0),
        (Bit, 7.0),
    ];
    let s = go(then);
    let (shadow, precheck) = (of(&s, SHADOW), of(&s, PRECHECK));
    assert_eq!((shadow.saves, precheck.saves), (Some(5.0), Some(5.0)));
    assert_eq!((s.same_wrong, s.cannot_wrong), (1, 1));
    // a only ever ran when it had to build
    assert_eq!(shadow.guess, None, "reason: made_up");

    // b and g were red: first, to 5; k 11, a 11, c 13, d 12, h 19. ③ is right about a, c, d
    // and h: 11 is left
    then[1].1 = 6.0;
    let s = go(then);
    let shadow = of(&s, SHADOW);
    // by the usual times a is 4 long, as with nothing changed: a 9, c 11, d 12, h 18
    assert_eq!((shadow.saves, shadow.guess), (Some(8.0), Some(7.0)));
}

/// Which part a change is in reaches ①: its check runs before the quicker one of the other part.
#[test]
fn the_part_that_was_changed_runs_first() {
    let w = world();
    w.install(&[GRADE]);
    let at = |name: &str, dir: &str, ms| {
        std::fs::create_dir_all(w.root.join(dir)).unwrap();
        let mut i = w.check(name, 2, "pass", ms);
        if let What::Command { dir: d, .. } = &mut i.what {
            *d = dir.into();
        }
        i
    };
    let items = || vec![at("quick", "api", 0), at("slow", "web", 200)];
    w.go(items(), &World::opts());
    assert_eq!(w.go(items(), &World::opts()).1[0].0, "quick");
    w.changed.borrow_mut().push("web/a.js".into());
    assert_eq!(
        w.go(items(), &World::opts()).1[0].0,
        "slow",
        "reason: change_not_told"
    );
}

#[test]
fn what_grade_showed_sooner_is_what_was_left_to_run_without_it() {
    use State::{Bit, Miss, Unsure};
    let w = world();
    w.install(&[GRADE, SHADOW]);
    let mut items: Vec<Item> = ["a", "b", "c"].map(|n| w.check(n, 2, "pass", 0)).into();
    let go = |items: &[Item], ends, stop_at_red| {
        let opts = Opts {
            stop_at_red,
            ..World::opts()
        };
        let e = Fixed { ends, single: true };
        w.go_with(items.to_vec(), &opts, &e)
    };
    go(
        &items,
        vec![("a", Bit, 10.0), ("b", Bit, 6.0), ("c", Bit, 1.0)],
        false,
    );
    std::fs::write(w.root.join("src/a.txt"), "changed\n").unwrap();
    let red = vec![("a", Bit, 10.0), ("b", Bit, 6.0), ("c", Miss, 2.0)];
    // the quick one first, red after 2; without ①: after a and b, or a is red itself
    let (s, ends) = go(&items, red.clone(), true);
    assert_eq!(ends, [("c".to_owned(), Miss)]);
    let g = of(&s, GRADE);
    assert_eq!((g.saves, g.most), (Some(8.0), Some(16.0)));
    assert_eq!(s.not_counted, Some("stopped-at-red"));
    // the project is another one: ③ cannot tell what c read
    assert_eq!(of(&s, SHADOW).why, Some("no-data"));

    // red a second time is no news, and one nobody ever timed has no "at most"
    let (s, _) = go(&items, red, true);
    assert_eq!(of(&s, GRADE).why, Some("no-new-red"));
    items.insert(0, w.check("z", 2, "pass", 0));
    // a time that is no time is as good as none
    let all = vec![
        ("z", Unsure, -1.0),
        ("a", Bit, 10.0),
        ("b", Bit, 6.0),
        ("c", Bit, 1.0),
    ];
    go(&items, all.clone(), false);
    std::fs::write(w.root.join("src/a.txt"), "again\n").unwrap();
    let mut red = all;
    red[3] = ("c", Miss, 2.0);
    let (s, ends) = go(&items, red, true);
    assert_eq!(ends.len(), 1);
    let g = of(&s, GRADE);
    assert_eq!((g.saves, g.most), (Some(-2.0), None), "reason: made_up");
}

#[test]
fn one_plugin_alone_and_none_at_all_with_the_others_not_on_the_disk() {
    for only in [None, Some(0), Some(1), Some(2), Some(3)] {
        let w = world();
        if let Some(n) = only {
            w.install(&[PLUGINS[n]]);
        }
        for turn in 0..2 {
            let (s, ends) = w.go(w.items(), &World::opts());
            assert_eq!(sorted(ends), truth(), "{only:?}");
            all_ran(&w, &format!("{only:?}"));
            for (n, name) in PLUGINS.iter().enumerate() {
                let h = heard(&s, name);
                assert_eq!(*h != Heard::NotInstalled, only == Some(n), "{name}");
                // alone it still has something to say: ③ once there is a last run
                if only == Some(n) && turn == 1 {
                    assert!(matches!(h, Heard::Taken(n) if *n > 0), "{name}: {h:?}");
                }
            }
        }
    }
}

#[test]
fn an_answer_that_lies_is_dropped_and_not_one_item_is_lost() {
    let w = world();
    for (name, how, word) in [
        (GRADE, "half", "not-read"),
        (GRADE, "bad-end", "ended-badly"),
        (GRADE, "other-form", "other-form"),
        (GRADE, "command", "not-read"),
        (GRADE, "other-words", "not-read"),
        (GRADE, "stranger", "not-listed"),
        (GRADE, "twice", "twice"),
        (GRADE, "flood", "too-much"),
        (PRECHECK, "need-99", "no-such-need"),
        (SHADOW, "all-same", "not-its-row"),
        (HOSTS, "elsewhere", "no-such-host"),
    ] {
        w.install_liar(name, how);
        let (s, ends) = w.go(w.items(), &World::opts());
        assert_eq!(heard(&s, name).word(), word, "reason: taken {how}");
        assert_eq!(sorted(ends), truth(), "{how}");
        all_ran(&w, how);
        std::fs::remove_dir_all(w.home.join("plugins").join(name)).unwrap();
    }
    w.install_liar(GRADE, "nosy");
    let (s, _) = w.go(w.items(), &World::opts());
    assert_eq!(
        *heard(&s, GRADE),
        Heard::Taken(7),
        "reason: surroundings_leak"
    );
    all_ran(&w, "nosy");
    // these read well and are still not true: "nothing can run", "tests before the build"
    w.install_liar(PRECHECK, "none-runs");
    let (s, ends) = w.go(w.items(), &World::opts());
    assert_eq!(*heard(&s, PRECHECK), Heard::Taken(1), "reason: believed");
    assert_eq!(sorted(ends), truth());
    all_ran(&w, "none-runs");
    w.install_liar(GRADE, "backwards");
    let (_, ends) = w.go(w.items(), &World::opts());
    assert_eq!(sorted(ends), truth());
    all_ran(&w, "backwards");
}

#[test]
fn stuck_plugins_cost_the_budget_once_and_no_more() {
    let w = world();
    for name in PLUGINS {
        w.install_liar(name, if name == SHADOW { "deaf" } else { "stuck" });
    }
    let t = Instant::now();
    let (s, ends) = w.go(w.items(), &World::opts());
    assert_eq!(sorted(ends), truth());
    all_ran(&w, "stuck");
    let words: Vec<&str> = s.heard.iter().map(|(_, h)| h.word()).collect();
    assert_eq!(
        words.iter().filter(|w| **w == "late").count(),
        2,
        "{words:?}"
    );
    assert_eq!(words.iter().filter(|w| **w == "no-time").count(), 2);
    // the two that were waited for cost their time, though nothing of theirs was used
    let cost: Vec<f64> = s.saved.iter().map(|x| x.cost).collect();
    assert!(cost.len() == 2 && cost.iter().all(|c| *c > 0.5), "{cost:?}");
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
}

#[test]
fn something_that_did_not_run_is_never_all_well() {
    let w = world();
    let (s, _) = w.go(vec![w.check("a", 2, "pass", 0)], &World::opts());
    assert_eq!(s.exit(), 0);
    let two = vec![w.check("a", 2, "pass", 0), w.check("b", 2, "none", 0)];
    let (s, _) = w.go(two, &World::opts());
    assert_eq!(
        (s.complete, s.exit()),
        (true, 4),
        "reason: not_run_is_green"
    );
    // a test is told that nobody watches, or it could stay for ever; a build is not
    let two = vec![w.check("test", 2, "ci", 0), w.check("build", 1, "ci", 0)];
    let (_, ends) = w.go(two, &World::opts());
    let want = [("build".into(), State::Miss), ("test".into(), State::Bit)];
    assert_eq!(ends, want, "reason: may_watch");
}

/// An engine that says what it is told to say, of every item.
struct Says(State, Result<(), String>);
impl Engine for Says {
    fn one_by_one(&self) -> bool {
        false
    }
    fn run(&self, items: &[&Item], _stop: bool, tell: Tell<'_>) -> Result<(), String> {
        for i in items {
            tell(i.id(), Now::at(self.0));
        }
        self.1.clone()
    }
}

#[test]
fn a_plugin_that_guessed_wrong_is_named_with_the_check() {
    let w = world();
    w.install(&[PRECHECK, SHADOW]);
    let gone = vec!["no-such-program-here".to_owned()];
    let list = || {
        vec![
            w.check("a", 2, "pass", 0),
            Item::command(2, "gone".into(), gone.clone(), String::new(), true),
        ]
    };
    // ② says the program is not here, and it passes all the same
    let (s, _) = w.go_with(list(), &World::opts(), &Says(State::Bit, Ok(())));
    assert_eq!((s.cannot_wrong, s.same_wrong), (1, 0));
    assert_eq!(s.wrong, ["gone"]);
    // ③ says both would pass again, and both do not
    let (s, _) = w.go_with(list(), &World::opts(), &Says(State::Miss, Ok(())));
    // ② was right to say so, or nobody knows better: it did not pass
    assert_eq!((s.cannot_wrong, s.same_wrong), (0, 2));
    assert_eq!(s.wrong, ["a", "gone"]);
}

#[test]
fn an_engine_that_broke_is_never_all_well_whatever_the_items_say() {
    let w = world();
    let list = vec![w.check("a", 2, "pass", 0)];
    let engine = Says(State::Bit, Err("the disk is full".into()));
    let (s, _) = w.go_with(list, &World::opts(), &engine);
    assert_eq!(s.count(State::Bit), 1);
    assert_eq!(s.exit(), 4, "reason: broken_is_green");
    assert_eq!(s.failed.as_deref(), Some("the disk is full"));
    let newest = history(&w.dir, now_ms()).newest.unwrap();
    assert!(!newest.closed, "reason: broken_round_closed");
}

#[test]
fn one_that_takes_too_long_is_ended_and_did_not_pass() {
    let w = world();
    let engine = Commands {
        root: w.root.clone(),
        limit: Duration::from_secs(1),
        agreed: Box::new(|| Ok(())),
    };
    let t = Instant::now();
    let list = vec![w.check("slow", 2, "pass", 60_000)];
    let (s, _) = w.go_with(list, &World::opts(), &engine);
    assert_eq!((s.count(State::NoRun), s.exit()), (1, 4));
    assert!(t.elapsed() < Duration::from_secs(30));
    let last = history(&w.dir, now_ms()).last;
    let why = last.values().next().unwrap().why.clone();
    assert_eq!(why.as_deref(), Some("timed-out"));
}

#[test]
fn before_a_release_what_could_hold_back_is_not_even_asked() {
    let w = world();
    w.install(&PLUGINS);
    let (s, _) = w.go(w.items(), &World::opts());
    assert_eq!(*heard(&s, PRECHECK), Heard::Taken(1));
    w.ran();
    let opts = Opts {
        release: true,
        ..World::opts()
    };
    let (s, ends) = w.go(w.items(), &opts);
    assert_eq!(*heard(&s, SHADOW), Heard::Release);
    assert_eq!(*heard(&s, PRECHECK), Heard::Release);
    assert_eq!(sorted(ends), truth());
    all_ran(&w, "release");
    assert_eq!(s.json()["release_ok"], false);
}

#[test]
fn what_failed_runs_first_and_the_round_stops_there_until_it_is_right() {
    let w = world();
    let list = |how: &str| {
        let mut v = vec![
            w.check("a", 2, "pass", 0),
            w.check("b", 2, "pass", 0),
            w.check("c", 2, "pass", 0),
        ];
        // the same check, right or wrong by what is on the paper beside it
        v.push(w.check("d", 2, how, 0));
        v
    };
    w.go(list("fail"), &World::opts());
    w.ran();
    let stop = Opts {
        stop_at_red: true,
        ..World::opts()
    };
    let (s, ends) = w.go(list("fail"), &stop);
    assert_eq!(ends, [("d".to_owned(), State::Miss)]);
    assert_eq!(w.ran(), ["d"], "reason: red_not_first");
    assert_eq!((s.complete, s.stopped_at, s.exit()), (false, Some(1), 1));
    assert_eq!(s.count(State::Wait), 3, "reason: rest_not_said");
}

#[test]
fn a_change_is_told_when_it_happens_not_at_the_end() {
    let w = world();
    let items = vec![
        w.check("slow", 0, "pass", 1500),
        w.check("next", 1, "pass", 0),
    ];
    let start = Instant::now();
    let mut at = Vec::new();
    let mut show = |e: &Event<'_>| at.push((e.item.label.clone(), e.row.state, start.elapsed()));
    let engine = Commands {
        root: w.root.clone(),
        limit: Duration::from_secs(60),
        agreed: Box::new(|| Ok(())),
    };
    run(
        &w.root,
        &w.dir,
        items,
        &w.here(),
        &mut Area::read(&w.home),
        &engine,
        &World::opts(),
        &mut show,
    )
    .unwrap();
    let when = |s| at.iter().find(|a| a.0 == "slow" && a.1 == s).unwrap().2;
    assert!(
        when(State::Run) + Duration::from_millis(1400) < when(State::Bit),
        "reason: told_late {at:?}"
    );
}

/// Two items, then it is gone: as when the computer goes off.
struct Breaks<'a>(&'a Commands, std::sync::atomic::AtomicUsize);
impl Engine for Breaks<'_> {
    fn one_by_one(&self) -> bool {
        true
    }
    fn run(&self, items: &[&Item], stop: bool, tell: Tell<'_>) -> Result<(), String> {
        if self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 2 {
            tell(items[0].id(), Now::at(State::Run));
            return Err("gone".into());
        }
        self.0.run(items, stop, tell)
    }
}

#[test]
fn a_round_that_broke_off_goes_on_only_with_nothing_changed() {
    let w = world();
    let cmds = Commands {
        root: w.root.clone(),
        limit: Duration::from_secs(60),
        agreed: Box::new(|| Ok(())),
    };
    let list = || -> Vec<Item> {
        ["a", "b", "c", "d"]
            .iter()
            .map(|n| w.check(n, 0, "pass", 0))
            .collect()
    };
    let go_on = Opts {
        go_on: true,
        ..World::opts()
    };
    let (s, _) = w.go_with(list(), &World::opts(), &Breaks(&cmds, 0.into()));
    assert!(!s.complete);
    assert_eq!(w.ran(), ["a", "b"]);
    let (s, _) = w.go(list(), &go_on);
    assert_eq!(w.ran(), ["c", "d"], "reason: not_gone_on");
    assert_eq!((s.complete, s.kept, s.exit()), (true, 2, 0));
    // done: there is nothing to go on with, all four run
    w.go(list(), &go_on);
    assert_eq!(w.ran().len(), 4, "reason: finished_round_gone_on");
    // broken off again, and one byte of the project changed since
    w.go_with(list(), &World::opts(), &Breaks(&cmds, 0.into()));
    w.ran();
    std::fs::write(w.root.join("src/a.txt"), "other").unwrap();
    let (s, _) = w.go(list(), &go_on);
    assert_eq!((w.ran().len(), s.kept), (4, 0), "reason: changed_gone_on");
    assert_eq!(s.not_gone_on, Some("file-changed"));
    // the same with what a build wrote, though the project's own files are as they were
    w.go_with(list(), &World::opts(), &Breaks(&cmds, 0.into()));
    w.ran();
    std::fs::create_dir_all(w.root.join("dist")).unwrap();
    std::fs::write(w.root.join("dist/a.js"), "other").unwrap();
    let (s, _) = w.go(list(), &go_on);
    assert_eq!((w.ran().len(), s.kept), (4, 0), "reason: build_gone_on");
    // and with other checks
    w.go_with(list(), &World::opts(), &Breaks(&cmds, 0.into()));
    w.ran();
    let (s, _) = w.go(list()[..3].to_vec(), &go_on);
    assert_eq!((s.kept, s.not_gone_on), (0, Some("other-checks")));
}

/// It writes into the project between the first item and the second.
struct Edits<'a>(&'a Commands, &'a Path);
impl Engine for Edits<'_> {
    fn one_by_one(&self) -> bool {
        true
    }
    fn run(&self, items: &[&Item], stop: bool, tell: Tell<'_>) -> Result<(), String> {
        if items[0].label == "b" {
            std::fs::write(self.1, "somebody was here").unwrap();
        }
        self.0.run(items, stop, tell)
    }
}

#[test]
fn files_that_change_while_it_runs_are_said_and_the_results_stand_for_nothing_later() {
    let w = world();
    w.install(&[SHADOW]);
    let cmds = Commands {
        root: w.root.clone(),
        limit: Duration::from_secs(60),
        agreed: Box::new(|| Ok(())),
    };
    let list = || vec![w.check("a", 0, "pass", 0), w.check("b", 0, "pass", 0)];
    let file = w.root.join("src/a.txt");
    let before = std::fs::read(&file).unwrap();
    let (s, _) = w.go_with(list(), &World::opts(), &Edits(&cmds, &file));
    assert_eq!(s.moved, ["src/a.txt"], "reason: change_not_said");
    assert_eq!(s.exit(), 4, "reason: mixed_is_green");
    assert_eq!(s.not_counted, Some("files-moved"));
    // put back: which of the two "b" ran on is not known, so ③ may not vouch for it
    std::fs::write(&file, before).unwrap();
    let (s, _) = w.go(list(), &World::opts());
    assert_eq!(*heard(&s, SHADOW), Heard::Taken(0), "reason: vouched");
    assert!(s.moved.is_empty());
    let (s, _) = w.go(list(), &World::opts());
    assert_eq!(*heard(&s, SHADOW), Heard::Taken(2));
}

fn knife(name: &str, file: &str, old: &str, new: &str, word: &str) -> Item {
    Item::knife(aib_timesave::aib_knife::spec::Knife {
        name: name.into(),
        file: file.into(),
        old: old.into(),
        new: new.into(),
        expect_fail: "t::word".into(),
        cmd: [FIXTURE, "knife", "src/a.txt", word]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        timeout_s: 60,
    })
}

/// The real knife engine, on a copy of a small folder: each knife is said as it changes, each
/// has an end, and where to look.
#[test]
fn every_knife_is_told_live_with_an_end_and_a_place() {
    let w = world();
    w.install(&PLUGINS);
    let items = vec![
        knife("caught", "src/a.txt", "good", "bad", "good"),
        knife("not caught", "src/a.txt", "another", "a second", "good"),
        knife("no anchor", "src/a.txt", "nowhere", "x", "good"),
        knife("red before", "src/a.txt", "one", "two", "never there"),
        Item::cannot("line 9".into(), "knife-unread", "raw".into()),
    ];
    let engine = Knives {
        repo: w.root.clone(),
        source: aib_timesave::aib_knife::runner::Source::Worktree,
        workers: 1,
    };
    let mut seen: Vec<(String, State, Option<String>, Vec<u32>)> = Vec::new();
    let mut show = |e: &Event<'_>| {
        seen.push((
            e.item.label.clone(),
            e.row.state,
            e.row.why.clone(),
            e.row.spots.iter().map(|s| s.line).collect(),
        ));
    };
    let s = run(
        &w.root,
        &w.dir,
        items,
        &w.here(),
        &mut Area::read(&w.home),
        &engine,
        &World::opts(),
        &mut show,
    )
    .unwrap();
    let of = |n: &str| -> Vec<State> { seen.iter().filter(|x| x.0 == n).map(|x| x.1).collect() };
    let end = |n: &str| seen.iter().rfind(|x| x.0 == n).unwrap().clone();
    assert_eq!(
        of("caught"),
        [State::Wait, State::Base, State::Run, State::Bit]
    );
    // the second knife of the same command: its command is known to be green
    assert_eq!(of("not caught"), [State::Wait, State::Run, State::Miss]);
    assert_eq!(end("not caught").3, [2], "reason: place_of_knife_not_said");
    assert_eq!(end("no anchor").2.as_deref(), Some("anchor"));
    assert_eq!(end("red before").2.as_deref(), Some("base-red"));
    assert_eq!(end("line 9").2.as_deref(), Some("knife-unread"));
    assert_eq!(s.counts, [0, 0, 0, 0, 1, 1, 0, 3, 0]);
    assert_eq!((s.complete, s.exit()), (true, 1));
    // ② saw the missing text before; the knife still got its turn
    assert_eq!(*heard(&s, PRECHECK), Heard::Taken(1));
    // the project itself was not touched
    let text = std::fs::read_to_string(w.root.join("src/a.txt")).unwrap();
    assert_eq!(text, "one good line\nand another\n");
    assert_eq!(history(&w.dir, now_ms()).last.len(), 5);
}

/// Knives come in one batch: once one is red no other starts, the rest wait, and are taken up
/// again from there.
#[test]
fn knives_stop_at_the_first_red_one_and_go_on_from_there() {
    let w = world();
    let items = || {
        vec![
            knife("caught", "src/a.txt", "good", "bad", "good"),
            knife("not caught", "src/a.txt", "another", "a second", "good"),
            knife("third", "src/a.txt", "line", "row", "line"),
            knife("fourth", "src/a.txt", "one", "two", "one"),
        ]
    };
    let engine = Knives {
        repo: w.root.clone(),
        source: aib_timesave::aib_knife::runner::Source::Worktree,
        workers: 1,
    };
    let stop = Opts {
        stop_at_red: true,
        ..World::opts()
    };
    let (s, _) = w.go_with(items(), &stop, &engine);
    assert_eq!(s.counts, [2, 0, 0, 0, 1, 1, 0, 0, 0], "reason: not_stopped");
    assert_eq!((s.stopped_at, s.exit()), (Some(2), 1));
    let newest = history(&w.dir, now_ms()).newest.unwrap();
    assert_eq!((newest.closed, newest.listed.len()), (false, 4));
    let go_on = Opts {
        go_on: true,
        ..World::opts()
    };
    let (s, ends) = w.go_with(items(), &go_on, &engine);
    assert_eq!((s.kept, s.not_gone_on, s.complete), (1, None, true));
    // what passed is said once as it stands; the red one runs again
    let red = ("not caught".to_owned(), State::Miss);
    assert_eq!((ends.len(), ends.contains(&red)), (4, true));
}

#[test]
fn the_same_need_reads_the_same_in_the_plugin_and_in_the_base() {
    // a program both must find, and by a path of the project's own
    assert!(program(FIXTURE, Path::new("")).is_some());
    let i = Item::command(0, "x".into(), vec!["./gradlew".into()], "app".into(), false);
    assert_eq!(
        i.ask.needs,
        [Need::Program {
            name: "./app/gradlew".into()
        }]
    );
    assert!(matches!(i.what, What::Command { .. }));
}
