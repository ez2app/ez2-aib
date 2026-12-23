//! Several items at once. A lane is a thread that starts one program and waits for it; everything
//! else (asking, judging, writing, telling) stays with the caller's thread, one after another, so no
//! line and no event is ever cut by another one, and no lock is held while a test runs.
//!
//! Beside others run only those that are known, from their last run, to keep to themselves. All others
//! run alone, each in its place: what stands before one has ended by then, and what stands after it
//! begins when it has ended, so whoever needs what it leaves finds it as one after another.
//!
//! A run beside others counts when it is green and nothing says that it was disturbed. Every other one
//! is made again, alone, when no other runs any more, and that one is judged as [`Project::one`] does.
//! That is all there is to it as long as each keeps to itself: what it reads nobody beside it changes.
//!
//! Where one did not keep to itself for once ([`trace::strays`]), nobody can say what those that stand
//! before it met of it, nor what those behind it missed, nor what they would have done then for each
//! other. A second run would only find what the first one left. So all that were not done when it began
//! and all behind it are no red and no green ([`OUT_OF_ORDER`]), and nothing more is begun. The next
//! time all run in their places, and after that those that then kept to themselves beside each other.
//!
//! What `one` looks at around a run, and what stands for it here:
//! - followed files, the index and the commit: looked at before the first start and after every end
//!   ([`Watch`]). Something moved = every one that ran in that time is made again alone.
//! - what this one read is not so any more: it is made again alone.
//! - the whole project: summed before the first start and at the end of the round, as with `one`.
//! - the first bytes of a changed file: each recorder keeps its own copy, as with `one`.
//!
//! A followed file that changed while several ran that all kept to themselves, and that is not as it was
//! at the end, somebody else changed, and none of them is a green ([`Project::blame`]).

use super::{
    no_twins, now_ms, Begun, Event, Level, Opts, Place, Project, Ready, Round, State, Stop,
};
use crate::ledger::{self, Fail, Row};
use crate::print::{sum, sum_of};
use crate::trace;
use crate::{Error, Item, Runner};
use aib_sys::run_group::GroupRun;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

/// Not green beside others, green alone.
pub const RED_TOGETHER: &str = "red-together";
/// Something that it may have read changed while others ran beside it.
pub const CHANGED_TOGETHER: &str = "changed-together";
/// One before or behind it did for once what it never did, or it did so itself: what it would be in its
/// place nobody knows.
pub const OUT_OF_ORDER: &str = "out-of-order";
/// Beside it ran one that hung and was ended: that can have left something half done.
pub const RAN_BESIDE: &str = "ran-beside";
/// The thread that waited for it broke.
const LANE_LOST: &str = "lane-lost";

type Ran = Result<(GroupRun, f64), String>;
/// How a program is started and waited for: [`Ready::run`], but in the test of a thread that breaks.
type Start<'a> = dyn Fn(&Ready) -> Ran + Sync + 'a;

/// One that runs beside others.
struct Lane {
    begun: Begun,
    place: Place,
    ready: Arc<Ready>,
    /// One that ran beside it was ended before its end.
    cut_short: bool,
    /// Something git follows moved while it ran.
    moved: bool,
    /// Its thread is done, and it is still to be judged.
    end: Option<End>,
}

/// How it ended. `None`: its thread broke.
type End = Option<Ran>;

/// Green. It is told when all that ran beside it have ended and nothing speaks against it.
struct Held {
    n: usize,
    begun: Begun,
    row: Row,
    waits: BTreeSet<usize>,
}

/// One that is to be made again alone.
struct Again {
    n: usize,
    begun: Begun,
    why: &'static str,
    /// It was red: with [`Stop::FirstRed`] it is asked before any other begins.
    red: bool,
    row: Row,
}

/// How one came out: its state, its line and what it printed.
type Done = (State, Row, Option<String>);

/// Green alone, but a followed file moved while it ran beside others: it is told when it is known who
/// did that.
struct Due {
    n: usize,
    begun: Begun,
    done: Done,
    said: Vec<String>,
}

/// How it stands while several run.
#[derive(Default)]
struct Now {
    running: BTreeMap<usize, Lane>,
    held: Vec<Held>,
    again: Vec<Again>,
}

impl Now {
    /// How many programs run.
    fn on(&self) -> usize {
        self.running.values().filter(|l| l.end.is_none()).count()
    }

    /// Is there one that has ended and is not judged yet?
    fn ended(&self) -> bool {
        self.running.values().any(|l| l.end.is_some())
    }

    /// These have ended.
    fn take(&mut self, go: &mut Go<'_>, ends: impl Iterator<Item = (usize, End)>) {
        for (n, end) in ends {
            if end.is_none() {
                go.halt.get_or_insert(LANE_LOST);
            }
            if let Some(l) = self.running.get_mut(&n) {
                l.end = Some(end);
            }
        }
    }
}

/// One go over some items.
struct Go<'a> {
    items: &'a [Item],
    lanes: usize,
    opts: &'a Opts,
    out: Vec<Option<(State, Row)>>,
    todo: VecDeque<usize>,
    /// Nothing more is begun, and why.
    halt: Option<&'static str>,
    watch: Watch,
    /// One did not keep to itself while others ran beside it.
    strange: bool,
    /// It was said that some are not counted.
    told: bool,
}

impl Go<'_> {
    fn may_begin(&mut self) -> bool {
        if self.halt.is_none() && aib_sys::stop::asked() {
            self.halt = Some("stopped");
        }
        self.halt.is_none()
    }

    /// One did not keep to itself.
    fn give_up(&mut self) {
        self.strange = true;
        self.halt.get_or_insert(OUT_OF_ORDER);
    }

    fn done(&mut self, n: usize, (state, row): (State, Row)) {
        if state == State::Miss && self.opts.stop == Stop::FirstRed {
            self.halt.get_or_insert("first-red");
        }
        self.out[n] = Some((state, row));
    }
}

/// What [`Project::git_now`] says.
type Files = Option<BTreeMap<String, String>>;

/// What git follows, looked at again and again.
#[derive(Default)]
struct Watch {
    /// Before the first of them began.
    first: Files,
    last: Files,
    /// All that ever moved while several ran, and which ran then.
    moved: BTreeMap<String, BTreeSet<usize>>,
    /// Those of which it is known who did it.
    known: BTreeSet<String>,
}

/// The name under which the commit stands beside the files.
const HEAD: &str = "HEAD";

impl Watch {
    fn new(now: Option<BTreeMap<String, String>>) -> Self {
        Self {
            first: now.clone(),
            last: now,
            ..Self::default()
        }
    }

    /// Is anything another than the last time? `on`: those that ran since then.
    fn moves(&mut self, now: Option<BTreeMap<String, String>>, on: &BTreeSet<usize>) -> bool {
        if now == self.last {
            return false;
        }
        let none = BTreeMap::new();
        let (was, is) = (self.last.as_ref(), now.as_ref());
        let (was, is) = (was.unwrap_or(&none), is.unwrap_or(&none));
        let other = |k: &&String| was.get(*k) != is.get(*k);
        for f in was.keys().chain(is.keys()).filter(other) {
            self.moved.entry(f.clone()).or_default().extend(on);
        }
        self.last = now;
        true
    }
}

impl Round<'_> {
    /// Run these, or use their last greens again, with up to `lanes` programs at once. The rows come in
    /// the order of `items`, the events of different files between each other. With `lanes` 1 it is
    /// [`Round::one`] for each.
    ///
    /// One that was not green beside others, or that they may have disturbed, is run again alone after
    /// them, and that run counts ([`Row::together`]). One that was red together and green alone is run
    /// alone from then on, until its file changes. One that was never run, that wrote elsewhere than in a
    /// folder of its own or started a program the last time, that is another test than the last time, or
    /// that has no recorder (another command, a release), is run alone in its place: after all that stand
    /// before it, before all that stand after it. Where one does so for the first time beside others,
    /// those that may have met that are `norun` with [`OUT_OF_ORDER`]: the next time they are asked anew.
    ///
    /// After a stop, or the first red with [`Stop::FirstRed`], nothing more is begun: the rows of those
    /// are `wait`, with `stopped` or `first-red`, and nothing is written or told of them.
    pub fn many(
        &mut self,
        items: &[Item],
        lanes: usize,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Row>, Error> {
        no_twins(items)?;
        let done = self.project.several(items, lanes, opts, on);
        let mut rows = Vec::new();
        for (item, (state, row)) in items.iter().zip(done) {
            if state != State::Wait {
                self.due.retain(|d| d != item);
            }
            match state {
                State::Wait => {}
                State::Reused => self.used.push((item.clone(), opts.level)),
                _ => self.ran.push((opts.level, row.clone())),
            }
            rows.push(row);
        }
        let lost = self.project.lost.take();
        lost.map_or(Ok(rows), |e| Err(Error::Ledger(e)))
    }
}

impl Project {
    pub(super) fn several(
        &mut self,
        items: &[Item],
        lanes: usize,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
    ) -> Vec<(State, Row)> {
        self.several_by(items, lanes, opts, on, &Ready::run, false)
    }

    fn several_by(
        &mut self,
        items: &[Item],
        lanes: usize,
        opts: &Opts,
        on: &mut dyn FnMut(&Event),
        start: &Start<'_>,
        new_ones: bool, // those that were never run run beside others: in a test
    ) -> Vec<(State, Row)> {
        let mut go = Go {
            items,
            lanes,
            opts,
            out: vec![None; items.len()],
            todo: VecDeque::new(),
            halt: None,
            watch: Watch::default(),
            strange: false,
            told: false,
        };
        // those of a round that was given up, where more may have changed: each in its place once
        let given_up = self.state.join("alone").join("all");
        let left = std::fs::read_to_string(&given_up).unwrap_or_default();
        let mut left: BTreeSet<&str> = left.lines().filter(|l| !l.is_empty()).collect();
        let once = |i: &Item| left.contains(i.file.as_str());
        let quiet = |i: &Item| lanes > 1 && !once(i) && !self.apart(i, opts, new_ones);
        let quiet: Vec<bool> = items.iter().map(quiet).collect();
        let mut n = 0;
        while n < items.len() && go.may_begin() {
            let to = n + quiet[n..].iter().take_while(|q| **q).count();
            // (one is beside nobody; and where git does not answer nobody could watch)
            let now = (to - n > 1).then(|| self.git_now()).flatten();
            if now.is_some() {
                go.watch = Watch::new(now);
                go.todo = (n..to).collect();
                let _ = self.whole(); // before any of them runs
                self.side_by_side(&mut go, on, start);
                n = to;
            } else {
                for n in n..to.max(n + 1) {
                    self.by_itself(&mut go, n, on);
                }
                n = to.max(n + 1);
            }
        }
        let files = items.iter().map(|i| i.file.as_str());
        let was = left.len();
        if go.strange {
            left.extend(files);
        } else if go.halt.is_none() {
            for f in files {
                left.remove(f);
            }
        }
        if left.len() != was {
            let text = Vec::from_iter(left).join("\n");
            let _ = std::fs::create_dir_all(self.state.join("alone"))
                .and_then(|()| std::fs::write(&given_up, text));
        }
        let why = go.halt.unwrap_or("stopped");
        let not_begun = |(n, done): (usize, Option<(State, Row)>)| {
            done.unwrap_or_else(|| {
                let mut row = ledger::line("row", &items[n], opts.level, "", now_ms());
                (row.state, row.why) = (State::Wait.code().into(), why.into());
                (State::Wait, row)
            })
        };
        go.out.into_iter().enumerate().map(not_begun).collect()
    }

    fn by_itself(&mut self, go: &mut Go<'_>, n: usize, on: &mut dyn FnMut(&Event)) {
        // (it never fails: what is lost of the record is told at the end)
        let item = &go.items[n];
        if let Some(Ok(done)) = go.may_begin().then(|| self.one(item, go.opts, false, on)) {
            go.done(n, done);
        }
    }

    /// Those that stand one behind the other and keep to themselves.
    fn side_by_side(&mut self, go: &mut Go<'_>, on: &mut dyn FnMut(&Event), start: &Start<'_>) {
        while !go.todo.is_empty() && go.may_begin() {
            let mut again = self.beside(go, on, start);
            again.sort_by_key(|a| a.n); // in their order
            let mut due = Vec::new();
            for a in again {
                match go.strange {
                    true => self.lose(go, a.n, &a.begun, a.row, on),
                    false => due.extend(self.alone(go, a, on)),
                }
            }
            self.blame(go, due, on);
            if !go.todo.is_empty() {
                go.watch = Watch::new(self.git_now()); // what they did alone is theirs
            }
        }
    }

    /// Run what there is to do, side by side, until all of it has ended. With [`Stop::FirstRed`] a red one
    /// ends it early: whether it is red has to be known before another begins.
    fn beside(&mut self, go: &mut Go<'_>, on: &mut dyn FnMut(&Event), start: &Start) -> Vec<Again> {
        let mut now = Now::default();
        let (tx, rx) = mpsc::channel();
        // the next one, begun and told, while another one that has ended is judged first
        let mut ready: Option<(usize, Option<Lane>)> = None;
        // whatever happens in here, also when `on` breaks: it is left only when every thread has ended,
        // and a thread ends only after its program
        std::thread::scope(|s| loop {
            // what has ended is judged before the next one begins: that one could put back what this one
            // left, and a red one can be the last (`FirstRed`)
            let red = go.opts.stop == Stop::FirstRed && now.again.iter().any(|a| a.red);
            while now.on() < go.lanes && !now.ended() {
                let next = ready.take().or_else(|| {
                    let more = !red && go.may_begin();
                    let n = more.then(|| go.todo.pop_front()).flatten()?;
                    Some((n, self.lane(go, n, on)))
                });
                let Some((n, lane)) = next else { break };
                let Some(lane) = lane else { continue };
                // (it took time to come here: files are read, others were used again)
                now.take(go, rx.try_iter());
                if now.ended() {
                    ready = Some((n, Some(lane)));
                    break;
                }
                let (its, its_tx) = (lane.ready.clone(), tx.clone());
                now.running.insert(n, lane);
                let work = move || {
                    let run = std::panic::AssertUnwindSafe(|| start(&its));
                    let ran = std::panic::catch_unwind(run).ok();
                    drop(its);
                    let _ = its_tx.send((n, ran));
                };
                if let Err(e) = std::thread::Builder::new().spawn_scoped(s, work) {
                    let _ = tx.send((n, Some(Err(format!("no thread: {e}")))));
                }
            }
            let ended = now.running.iter().filter(|(_, l)| l.end.is_some());
            let ended: Vec<usize> = ended.map(|(n, _)| *n).collect();
            if !ended.is_empty() {
                self.tree.forget(); // what the next one is asked by
                                    // one look for all that have ended by now
                let files = self.git_now();
                let dumb = files.is_none() && self.in_git();
                let on_now = now.running.keys().copied().collect();
                let moved = go.watch.moves(files, &on_now) || dumb;
                for l in now.running.values_mut() {
                    l.moved |= moved;
                }
                for n in ended {
                    self.ended(go, &mut now, n, on);
                }
                continue;
            }
            if now.running.is_empty() {
                break;
            }
            let Ok(one) = rx.recv() else { break };
            now.take(go, std::iter::once(one));
        });
        now.again
    }

    /// Everything before its thread begins. `None`: it was used again, or cannot run; all is said.
    fn lane(&mut self, go: &mut Go<'_>, n: usize, on: &mut dyn FnMut(&Event)) -> Option<Lane> {
        let item = &go.items[n];
        let begun = match self.begin(item, go.opts, false, on) {
            Ok(begun) => begun,
            Err(done) => {
                go.done(n, *done);
                return None;
            }
        };
        let place = Place::new(&self.state, &begun.go);
        match self.ready(item, go.opts, &place) {
            Ok(ready) => Some(Lane {
                begun,
                place,
                ready: Arc::new(ready),
                cut_short: false,
                moved: false,
                end: None,
            }),
            Err(e) => {
                let (state, row, out, _) = self.judge(item, go.opts, &begun.go, place, Err(e));
                self.end(go, n, &begun, (state, row, out), on);
                None
            }
        }
    }

    /// One of them has ended: it stands, or it is to be made again alone.
    fn ended(&mut self, go: &mut Go<'_>, now: &mut Now, n: usize, on: &mut dyn FnMut(&Event)) {
        let item = &go.items[n];
        let Some(mut lane) = now.running.remove(&n) else {
            return;
        };
        let ran = lane.end.take().flatten();
        // all that run now ran beside it: none begins before what has ended is judged
        let near: Vec<usize> = now.running.keys().copied().collect();
        let Some(ran) = ran else {
            self.astray(go, now, n, on);
            // its folder stays, as after a round that was killed: first bytes may be in it. It may have
            // done half of what it does, so the last green does not stand
            let mut row = ledger::line("row", item, go.opts.level, &lane.begun.go, now_ms());
            (row.state, row.why) = (State::NoRun.code().into(), LANE_LOST.into());
            self.end(go, n, &lane.begun, (State::NoRun, row, None), on);
            return;
        };
        let ran = ran.map(|r| (Arc::unwrap_or_clone(lane.ready), r));
        let (state, mut row, output, hints) =
            self.judge(item, go.opts, &lane.begun.go, lane.place, ran);
        let own = self::own_left(&go.watch, hints.own);
        if hints.strays {
            self.astray(go, now, n, on);
        }
        // it can have left something half done
        let short = ["timed-out", "stopped"].contains(&row.why.as_str());
        if short {
            now.running.values_mut().for_each(|l| l.cut_short = true);
        }
        self.let_go(go, now, n, short, on);

        for text in std::mem::take(&mut self.said) {
            on(&Event::Note { text });
        }
        let begun = lane.begun;
        let again = |begun, row, why| Again {
            n,
            begun,
            why,
            red: state == State::Miss,
            row,
        };
        match state {
            _ if row.why == "stopped" => self.end(go, n, &begun, (state, row, output), on),
            // it was seen to do it, whoever ran beside it
            _ if !own.is_empty() => {
                go.watch.known.extend(own);
                self.end(go, n, &begun, (state, row, output), on);
            }
            _ if go.strange => {
                let told = row.fails.split_off(row.fails.len() - hints.changed);
                self.said.extend(told.iter().map(as_note));
                self.lose(go, n, &begun, row, on);
            }
            State::Bit if lane.moved || !hints.unsteady.is_empty() => {
                now.again.push(again(begun, row, CHANGED_TOGETHER))
            }
            State::Bit if lane.cut_short => now.again.push(again(begun, row, RAN_BESIDE)),
            State::Bit => {
                let waits = near.into_iter().collect();
                now.held.push(Held {
                    n,
                    begun,
                    row,
                    waits,
                });
                self.let_go(go, now, n, false, on);
            }
            _ => now.again.push(again(begun, row, RED_TOGETHER)),
        }
    }

    /// This one did not keep to itself. Those that ran beside it and wait are lost; those behind it that
    /// were told already ran, or were used again, before it had done this; and nothing more is begun.
    fn astray(&mut self, go: &mut Go<'_>, now: &mut Now, n: usize, on: &mut dyn FnMut(&Event)) {
        go.give_up();
        for h in std::mem::take(&mut now.held) {
            match h.waits.contains(&n) {
                true => self.lose(go, h.n, &h.begun, h.row, on),
                false => now.held.push(h),
            }
        }
        self.take_back(go, n, on);
    }

    /// Said once: why some are not counted, and what helps.
    fn tell_why(go: &mut Go<'_>, on: &mut dyn FnMut(&Event)) {
        if !std::mem::replace(&mut go.told, true) {
            let text = "a test that had kept to itself wrote outside a folder of its own, or started a program, while others ran beside it: what stands beside or behind it is not counted (out-of-order) or not begun. The next run asks all of them one after another, so run them again";
            on(&Event::Note { text: text.into() });
        }
    }

    /// Nobody knows what it is in its place.
    fn lose(
        &mut self,
        go: &mut Go<'_>,
        n: usize,
        begun: &Begun,
        mut row: Row,
        on: &mut dyn FnMut(&Event),
    ) {
        (row.state, row.why) = (State::NoRun.code().into(), OUT_OF_ORDER.into());
        (row.cells, row.together) = (None, String::new());
        row.fails.clear();
        Self::tell_why(go, on);
        self.end(go, n, begun, (State::NoRun, row, None), on);
    }

    /// All behind this one that were told already that they are green: nobody knows that any more.
    fn take_back(&mut self, go: &mut Go<'_>, n: usize, on: &mut dyn FnMut(&Event)) {
        for m in n + 1..go.items.len() {
            let green = matches!(&go.out[m], Some((State::Bit | State::Reused, _)));
            let Some((_, was)) = go.out[m].take_if(|_| green) else {
                continue;
            };
            Self::tell_why(go, on);
            let row = self.unsay(&go.items[m], go.opts.level, &was.go, on);
            go.done(m, (State::NoRun, row));
        }
    }

    /// It was told that this one is green, and it is not known.
    pub(super) fn unsay(
        &mut self,
        item: &Item,
        level: Level,
        was: &str,
        on: &mut dyn FnMut(&Event),
    ) -> Row {
        let mut row = ledger::line("row", item, level, was, now_ms());
        (row.state, row.why) = (State::NoRun.code().into(), OUT_OF_ORDER.into());
        super::say(
            on,
            State::NoRun,
            super::StateEvent {
                id: item.id.clone(),
                file: item.file.clone(),
                why: Some(OUT_OF_ORDER.into()),
                ..super::StateEvent::default()
            },
        );
        self.write(level, row.clone());
        row
    }

    /// The one with this number has ended: a green that waited for no other any more stands. Beside
    /// one that was cut short it is asked again.
    fn let_go(
        &mut self,
        go: &mut Go<'_>,
        now: &mut Now,
        n: usize,
        short: bool,
        on: &mut dyn FnMut(&Event),
    ) {
        for mut h in std::mem::take(&mut now.held) {
            if h.waits.remove(&n) && short {
                now.again.push(Again {
                    n: h.n,
                    begun: h.begun,
                    why: RAN_BESIDE,
                    red: false,
                    row: h.row,
                });
            } else if h.waits.is_empty() {
                self.end(go, h.n, &h.begun, (State::Bit, h.row, None), on);
            } else {
                now.held.push(h);
            }
        }
    }

    /// This is how it came out: told, written and done.
    fn end(
        &mut self,
        go: &mut Go<'_>,
        n: usize,
        begun: &Begun,
        done: Done,
        on: &mut dyn FnMut(&Event),
    ) {
        let state = done.0;
        if done.1.together == RED_TOGETHER {
            let text = "not green while others ran beside it, green alone: that counts, and it is run alone from now on, until its file changes";
            self.said.push(format!("{}: {text}", done.1.file));
        }
        let row = self.say_end(begun, done, on);
        self.write(go.opts.level, row.clone());
        go.done(n, (state, row));
    }

    /// The run that counts: nothing else runs now. What comes back is green and still to be told.
    fn alone(&mut self, go: &mut Go<'_>, a: Again, on: &mut dyn FnMut(&Event)) -> Option<Due> {
        let item = &go.items[a.n];
        let (done, strays) = if go.may_begin() {
            self.alone_in(go, item, &a)
        } else {
            let mut row = ledger::line("row", item, go.opts.level, &a.begun.go, now_ms());
            (row.state, row.why) = (State::NoRun.code().into(), a.why.into());
            ((State::NoRun, row, None), false)
        };
        let (n, begun) = (a.n, a.begun);
        if strays && done.1.why != "changed-project" {
            go.give_up();
            self.lose(go, n, &begun, done.1, on);
            self.take_back(go, n, on);
            return None;
        }
        let row = &done.1;
        if row.why == "changed-project" {
            let files = row.fails.iter().filter_map(|f| f.file.clone());
            go.watch.known.extend(files);
        }
        if done.0 == State::Bit && go.watch.moved.values().any(|on| on.contains(&n)) {
            let said = std::mem::take(&mut self.said);
            return Some(Due {
                n,
                begun,
                done,
                said,
            });
        }
        self.end(go, n, &begun, done, on);
        None
    }

    /// Everything has run alone that had to. What git follows and still is not as it was before they
    /// began was changed by somebody else, since all of them kept to themselves. So none that ran at that
    /// time is a green. The files stay as they are: nobody knows whose work that is.
    fn blame(&mut self, go: &mut Go<'_>, due: Vec<Due>, on: &mut dyn FnMut(&Event)) {
        let watch = &go.watch;
        let open = watch.moved.iter().filter(|m| !watch.known.contains(m.0));
        let open: Vec<_> = open.collect();
        let (mut files, mut who) = (Vec::new(), BTreeSet::new());
        if !open.is_empty() {
            let some: Vec<&str> = open.iter().take(20).map(|m| m.0.as_str()).collect();
            let text = format!("{}: changed or committed while tests ran beside each other, and none of them was seen to do it: it was another program or a person", some.join(", "));
            on(&Event::Note { text });
            let now = self.git_now();
            for (f, ran) in open {
                let was = watch.first.as_ref().and_then(|w| w.get(f));
                if now.as_ref().is_some_and(|now| now.get(f) == was) {
                    continue; // as it was: what ran alone had the right one
                }
                who.extend(ran.iter().copied());
                files.push(f.clone());
            }
        }
        for mut d in due {
            let row = &mut d.done.1;
            self.said = d.said;
            if who.contains(&d.n) {
                d.done.0 = State::NoRun;
                (row.state, row.why) = (State::NoRun.code().into(), "tree-changed".into());
                row.together.clear();
                row.cannot.clone_from(&files);
            }
            self.end(go, d.n, &d.begun, d.done, on);
        }
    }

    fn alone_in(&mut self, go: &Go<'_>, item: &Item, a: &Again) -> (Done, bool) {
        let its = format!("{}-alone", a.begun.go);
        let (state, mut row, output, strange) = self.really(item, go.opts, &its);
        row.go.clone_from(&a.begun.go);
        if state != State::Bit && row.why == "stopped" {
            row.why = a.why.into(); // nobody knows what it is: the last green does not stand
        }
        if state == State::Bit {
            row.together = a.why.into();
            if a.why == RED_TOGETHER {
                // now red, now green: this green is not used again, the next one alone can be
                row.cannot.push(RED_TOGETHER.into());
                self.keep_alone(item);
            }
        }
        ((state, row, output), strange)
    }

    /// Where it stands that this one is run alone.
    fn alone_mark(&self, item: &Item) -> PathBuf {
        let mut parts = vec![item.runner.word().as_bytes(), item.file.as_bytes()];
        if let Runner::Command(words) = &item.runner {
            parts.extend(words.iter().map(String::as_bytes));
        }
        self.state.join("alone").join(sum_of(&parts))
    }

    /// It runs beside nobody: it has no recorder, or its last run did not keep to itself, or it is another
    /// test since then, or there is none.
    /// A wrong guess costs time, and no result stands on it.
    fn apart(&mut self, item: &Item, opts: &Opts, new_ones: bool) -> bool {
        if opts.level == Level::Release || self.runs_alone(item) {
            return true;
        }
        let history = self.ledger(opts.level).map(|l| l.history(item));
        let rows = history.unwrap_or_default().rows;
        // (one that did not come to its end says nothing of it)
        let last = rows.iter().rfind(|r| r.answers() || !r.cannot.is_empty());
        last.map_or(!new_ones, |r| {
            r.id != item.id || r.cannot.iter().any(|c| trace::strays("", c))
        })
    }

    /// It was red beside others and green alone, and is the same file still.
    fn runs_alone(&self, item: &Item) -> bool {
        let at = self.alone_mark(item);
        let Ok(id) = std::fs::read_to_string(&at) else {
            return false;
        };
        id == item.id
    }

    pub(super) fn keep_alone(&self, item: &Item) {
        // one that cannot be kept, or only half, is found out once more
        let _ = std::fs::create_dir_all(self.state.join("alone"))
            .and_then(|()| std::fs::write(self.alone_mark(item), &item.id));
    }

    /// The commit, and what git follows that is not as committed: each with what git says of it and
    /// a sum of what it holds. Empty without git, `None` where git does not say.
    fn git_now(&self) -> Option<BTreeMap<String, String>> {
        if !self.in_git() {
            return Some(BTreeMap::new());
        }
        let args = [
            "status",
            "--porcelain=v2",
            "--branch",
            "--no-ahead-behind",
            "-z",
            "-uno",
            "--no-renames",
            "--",
            ".",
        ];
        let text = self.git(&args)?;
        let mut out = BTreeMap::new();
        for e in text.split('\0') {
            if let Some(id) = e.strip_prefix("# branch.oid ") {
                out.insert(HEAD.to_owned(), id.to_owned());
            }
            // the name comes last: after 8 words, or 10 where two sides of a merge stand open
            let words = match e.get(..2) {
                Some("1 ") => 9,
                Some("u ") => 11,
                _ => continue,
            };
            let f = e.splitn(words, ' ').last()?;
            let name = self.name_here(f)?;
            let holds = self.tree.at(&name);
            let holds = std::fs::read(holds).map(|b| sum(&b)).unwrap_or_default();
            let how = e.strip_suffix(f)?;
            out.insert(name, format!("{how}{holds}"));
        }
        Some(out)
    }

    /// The name in this project of a file as git has it, from the top of the git project.
    fn name_here(&self, f: &str) -> Option<String> {
        let top = self
            .top
            .get_or_init(|| self.git(&["rev-parse", "--show-toplevel"]))
            .as_deref()?;
        let at = Path::new(top.trim_end()).join(f);
        Some(self.tree.name(&at.to_string_lossy()))
    }
}

/// What one has said until now. (Of one without a recorder that is nothing, and its row says so.)
/// Is this file another than it was? Yes where git does not say.
fn other(was: &Files, is: &Files, f: &str) -> bool {
    match (was, is) {
        (Some(was), Some(is)) => was.get(f) != is.get(f),
        _ => true,
    }
}

/// Of what one left at its end (it was looked at right after that) all that is not as it was before the
/// first of them began. One that puts back what stood there has left nothing.
fn own_left(watch: &Watch, mut own: BTreeSet<String>) -> BTreeSet<String> {
    own.retain(|f| other(&watch.first, &watch.last, f));
    own
}

fn as_note(f: &Fail) -> String {
    let of = |s: &Option<String>| s.clone().unwrap_or_default();
    format!("{}: {}", of(&f.file), of(&f.message))
}

#[cfg(test)]
mod tests;
