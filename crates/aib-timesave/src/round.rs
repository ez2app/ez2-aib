//! One round: list, ask, order, run, write down, say. Every item listed runs or is said not to
//! have run.
//!
//! **In this version no opinion makes anything run less.** What ② would hold back and what ③
//! would not run again are marked on the item, it runs all the same, and the two are compared
//! ([`Summary::cannot_wrong`], [`Summary::same_wrong`]). That is how the code is written, not a
//! setting: there is no switch for it (r3 §1).

use crate::ask::{Area, Heard, Opinions};
use crate::decide::without_command;
use crate::item::{twice, Item, State, What, STATES};
use crate::ledger::{history, lock, now_ms, Head, Ledger, Past, Round, GO_ON_MS};
use crate::said::{is_sum, own_line, without_logs};
use crate::saved::{sooner, tell, usual, Day, Job, Red, Saved, Told};
use crate::tree::{look, look_again, Mark};
use crate::wrong::{spots, Spot};
use aib_timesave_api as api;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What an engine says of one item, the moment it changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub state: State,
    pub why: Option<String>,
    pub secs: Option<f64>,
    /// The names of the tests that went red.
    pub failed: Vec<String>,
    pub output: Option<String>,
    /// Tests that were left out, as the tool says.
    pub left_out: u64,
}

impl Now {
    pub fn at(state: State) -> Now {
        Now {
            state,
            why: None,
            secs: None,
            failed: Vec::new(),
            output: None,
            left_out: 0,
        }
    }
}

pub type Tell<'a> = &'a (dyn Fn(&str, Now) + Sync);

/// What runs items. It is given them in the order to run, and tells every one an end.
pub trait Engine {
    /// `stop_at_red`: once one is red no other is started; those are told nothing.
    fn run(&self, items: &[&Item], stop_at_red: bool, tell: Tell<'_>) -> Result<(), String>;
    /// It is quick to start: given one at a time, so the round can stop after any of them.
    fn one_by_one(&self) -> bool;
    /// How many of a batch run at the same time.
    fn at_once(&self) -> usize {
        1
    }
    /// Does it start what it is given in the order given?
    fn in_order(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Default)]
pub struct Opts {
    /// ② and ③ are not asked, and nothing of a dev round is gone on with.
    pub release: bool,
    pub stop_at_red: bool,
    /// Go on with the round that broke off, when nothing at all changed since.
    pub go_on: bool,
    /// This machine first.
    pub hosts: Vec<api::Host>,
}

/// The project as it is at the start.
#[derive(Debug, Clone, Default)]
pub struct Here {
    pub tree: Option<String>,
    pub env: Option<String>,
    pub changed: Vec<String>,
    /// What runs is a commit (`tree` is its), not the folder as it lies.
    pub of_commit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub state: State,
    pub why: Option<String>,
    pub secs: Option<f64>,
    pub spots: Vec<Spot>,
    pub failed: Vec<String>,
    /// ② would hold it back: the need that is missing.
    pub cannot: Option<String>,
    /// ③ would not run it again.
    pub same: bool,
    /// Nothing changed since its last run.
    pub again: bool,
    /// ④ would run it there.
    pub host: Option<String>,
    /// Of what it printed, the last lines that speak of what went wrong.
    pub last_lines: Vec<String>,
    /// Tests that were left out, as the tool says.
    pub left_out: u64,
}

/// One change, for whoever shows it.
#[derive(Debug, Clone)]
pub struct Event<'a> {
    pub item: &'a Item,
    pub row: &'a Row,
    pub counts: [usize; 9],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub round: String,
    pub release: bool,
    pub total: usize,
    /// In the order of [`STATES`].
    pub counts: [usize; 9],
    /// Every item came to an end.
    pub complete: bool,
    /// Stopped before the end, after this many.
    pub stopped_at: Option<usize>,
    /// The engine broke, whatever the items say.
    pub failed: Option<String>,
    /// It was to go on with the round that broke off and could not: a fixed word.
    pub not_gone_on: Option<&'static str>,
    /// The project's own files that changed while it ran: its results are of no one version.
    pub moved: Vec<String>,
    /// The project could not be looked at, so nobody knows whether files changed.
    pub unwatched: bool,
    /// Taken over from the same round, broken off earlier: they really ran in it.
    pub kept: usize,
    pub heard: Vec<(&'static str, Heard)>,
    /// ② said it could not run, and it did.
    pub cannot_wrong: usize,
    /// ③ said it would pass again, and it did not.
    pub same_wrong: usize,
    /// The names of those two.
    pub wrong: Vec<String>,
    pub bad_rows: usize,
    /// How many computers there are to share out over.
    pub hosts: usize,
    /// What each plugin that was asked would save and what it cost: only written down.
    pub saved: Vec<Saved>,
    /// Why this round is none to judge a plugin by, if so: a fixed word.
    pub not_counted: Option<&'static str>,
    /// Whole outputs, one file per item.
    pub out: PathBuf,
}

impl Summary {
    pub fn count(&self, s: State) -> usize {
        STATES
            .iter()
            .position(|x| *x == s)
            .map_or(0, |n| self.counts[n])
    }
    /// 0 every one passed, on one version of the project; 1 something red; 4 nothing red, and
    /// something did not run or is not sure.
    pub fn exit(&self) -> u8 {
        if self.count(State::Miss) + self.count(State::Wrong) > 0 {
            1
        } else if self.failed.is_none()
            && self.moved.is_empty()
            && self.total > 0
            && self.count(State::Bit) == self.total
        {
            0
        } else {
            4
        }
    }
    pub fn json(&self) -> Value {
        let mut o = json!({
            "v": 1, "kind": "summary", "round": self.round,
            "level": if self.release { "release" } else { "dev" },
            "total": self.total, "complete": self.complete, "stopped_at": self.stopped_at,
            "kept": self.kept, "cannot_wrong": self.cannot_wrong, "same_wrong": self.same_wrong,
            "wrong_guesses": self.wrong, "engine_failed": self.failed,
            "not_gone_on": self.not_gone_on, "moved": self.moved,
            "unwatched": self.unwatched,
            "bad_rows": self.bad_rows,
            // this version runs in the folder as it is, never in a clean copy
            "release_ok": false,
            "exit": self.exit(),
            "saved": self.saved.iter().map(Saved::json).collect::<Vec<_>>(),
            "not_counted": self.not_counted,
            "plugins": self.heard.iter()
                .map(|(n, h)| json!({"name": n, "said": h.word(), "detail": h.detail()}))
                .collect::<Vec<_>>(),
        });
        for (s, n) in STATES.iter().zip(self.counts) {
            o[s.word()] = json!(n);
        }
        o
    }
}

pub fn counts(rows: &[Row]) -> [usize; 9] {
    let mut c = [0; 9];
    for r in rows {
        if let Some(n) = STATES.iter().position(|s| *s == r.state) {
            c[n] += 1;
        }
    }
    c
}

/// Why it waits, that is, why its last run does not stand for it. `same`: it could, and it runs
/// all the same.
fn why_wait(last: Option<&Past>, here: &Here) -> &'static str {
    let differs = |a: &Option<String>, b: &Option<String>| a.is_none() || b.is_none() || a != b;
    match last {
        None => "never-ran",
        Some(p)
            if matches!(
                p.why.as_deref(),
                Some("interrupted" | "stopped" | "engine-stopped")
            ) =>
        {
            "interrupted"
        }
        Some(p) if p.state == State::Unsure => "last-unsure",
        Some(p) if p.state != State::Bit => "last-not-green",
        Some(_) if here.tree.is_none() || here.env.is_none() => "cannot-tell",
        Some(p) if differs(&p.env, &here.env) => "env-changed",
        Some(p) if differs(&p.tree, &here.tree) => "file-changed",
        Some(_) => "same",
    }
}

/// The order to run in, as places in `items`: by stage; inside a stage those red last time, then
/// the ranked ones by rank **in the places ranked ones had**; one without a rank stays where it
/// was.
pub fn order(items: &[Item], o: &Opinions) -> Vec<usize> {
    let mut by_stage: Vec<usize> = (0..items.len()).collect();
    by_stage.sort_by_key(|n| items[*n].ask.stage);
    let mut out = Vec::with_capacity(items.len());
    for stage in by_stage.chunk_by(|a, b| items[*a].ask.stage == items[*b].ask.stage) {
        let rank = |n: &usize| o.rank.get(items[*n].id()).copied();
        let mut ranked: Vec<usize> = stage
            .iter()
            .copied()
            .filter(|n| rank(n).is_some())
            .collect();
        ranked.sort_by_key(|n| rank(n));
        let mut ranked = ranked.into_iter();
        let at = out.len();
        out.extend(stage.iter().map(|n| match rank(n) {
            Some(_) => ranked.next().unwrap_or(*n),
            None => *n,
        }));
        // the base's own, with or without a plugin; together, so that they can be one batch
        out[at..].sort_by_key(|n| !items[*n].red_before());
    }
    out
}

/// What a command is about, for ①: the changed files in its folder, and not those in a folder
/// further down that has commands of its own.
fn touch(items: &mut [Item], changed: &[String]) {
    let below = |file: &str, dir: &str| {
        dir.is_empty() || file.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
    };
    let dir_of = |i: &Item| match &i.what {
        What::Command { dir, .. } => Some(dir.clone()),
        _ => None,
    };
    let dirs: std::collections::BTreeSet<String> = items.iter().filter_map(dir_of).collect();
    for file in changed {
        let near = dirs.iter().filter(|d| below(file, d));
        let near = near.max_by_key(|d| d.len());
        for i in items
            .iter_mut()
            .filter(|i| dir_of(i).as_ref() == near && near.is_some())
        {
            i.ask.files.push(file.clone());
        }
    }
}

struct Going<'a> {
    rows: Vec<Row>,
    ledger: Ledger,
    /// The first thing that could not be written: the round ends as "not written".
    broken: Option<String>,
    show: &'a mut (dyn FnMut(&Event<'_>) + Send),
}

/// Can the round `r`, which broke off, be gone on with? What passed in it still stands only when
/// the list, the settings and the project's own files are what they were all through it (what was
/// built is asked of each item); the fixed word says why not.
fn goes_on(
    r: Option<&Round>,
    head: &Head,
    here: &Here,
    now: Option<&Mark>,
) -> Result<(), &'static str> {
    let r = r.ok_or("no-round-yet")?;
    if r.closed {
        return Err("no-open-round");
    }
    if (r.head.release, &r.head.items, r.head.count) != (head.release, &head.items, head.count) {
        return Err("other-checks");
    }
    if r.holes > 0 {
        return Err("record-damaged");
    }
    if now_ms() - r.at_ms >= GO_ON_MS {
        return Err("too-old");
    }
    if head.env.is_none() {
        return Err("cannot-tell");
    }
    if r.head.env != head.env {
        return Err("env-changed");
    }
    if here.of_commit {
        return match (&r.head.tree, &head.tree) {
            (Some(a), Some(b)) if a == b => Ok(()),
            _ => Err("file-changed"),
        };
    }
    let now = now.ok_or("cannot-tell")?;
    let marks: Vec<&Mark> = r
        .marks
        .iter()
        .map(Option::as_ref)
        .collect::<Option<_>>()
        .ok_or("cannot-tell")?;
    if marks.is_empty() {
        return Err("cannot-tell");
    }
    if !now.whole || marks.iter().any(|m| !m.whole) {
        return Err("cannot-tell");
    }
    if marks.iter().any(|m| m.source != now.source) {
        return Err("file-changed");
    }
    Ok(())
}

/// Runs one round of `items` of the project at `root`, whose own folder of ours is `dir`.
#[allow(clippy::too_many_arguments)]
pub fn run(
    root: &Path,
    dir: &Path,
    mut items: Vec<Item>,
    here: &Here,
    area: &mut Area,
    engine: &dyn Engine,
    opts: &Opts,
    show: &mut (dyn FnMut(&Event<'_>) + Send),
) -> Result<Summary, String> {
    if let Some((a, b)) = twice(&items) {
        return Err(format!("{} and {} are the same check", a.label, b.label));
    }
    touch(&mut items, &here.changed);
    let held = lock(dir)?;
    let past = history(dir, now_ms());
    for i in &mut items {
        let last = past.last.get(i.id());
        i.ask.secs = last.and_then(|p| p.secs);
        i.ask.last = last.map(|p| api::Last {
            state: p.state.word().into(),
            row: p.row.clone(),
            tree: p.tree.clone(),
            env: p.env.clone(),
        });
    }
    let (ids, count) = Head::items_of(items.iter().map(|i| i.id().to_owned()));
    let head = Head {
        release: opts.release,
        tree: here.tree.clone(),
        env: here.env.clone(),
        of_commit: here.of_commit,
        items: ids,
        count,
    };
    let first = if here.of_commit { None } else { look(root) };
    let now = first.as_ref().map(|l| &l.mark);
    let go_on = opts
        .go_on
        .then(|| goes_on(past.newest.as_ref(), &head, here, now));
    let not_gone_on = go_on.and_then(Result::err);
    // the very same project as the last time: what is saved now is no measure of a day's work
    let known = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
    let again = past
        .newest
        .as_ref()
        .is_some_and(|r| known(&r.head.tree, &here.tree) && known(&r.head.env, &here.env));
    let (mut ledger, really) = match past.newest.filter(|_| go_on == Some(Ok(()))) {
        Some(r) => (Ledger::go_on(dir, held, &r.name)?, r.items),
        None => {
            let listed: Vec<(String, String)> = items
                .iter()
                .map(|i| (i.id().into(), aib_ledger::events::clean_text(&i.label)))
                .collect();
            let listed: Vec<(&str, &str)> = listed
                .iter()
                .map(|(i, l)| (i.as_str(), l.as_str()))
                .collect();
            (Ledger::open(dir, held, &head, &listed)?, Default::default())
        }
    };
    if !here.of_commit {
        ledger.mark(now)?;
    }
    let round = ledger.round.clone();
    let out = dir.join("out").join(&round);

    let ask = api::Ask {
        v: api::V,
        root: root.to_string_lossy().into_owned(),
        items: items.iter().map(|i| i.ask.clone()).collect(),
        changed: here.changed.clone(),
        hosts: opts.hosts.clone(),
        tree: here.tree.clone(),
        env: here.env.clone(),
    };
    let (said, heard) = area.ask_all(&ask, &items, opts.release);
    ledger.row(
        "asked",
        json!({"plugins": heard.iter().map(|(n, h)| json!([n, h.word()])).collect::<Vec<_>>()}),
    )?;

    let rows: Vec<Row> = items
        .iter()
        .map(|i| {
            // only one that passed in this very round is not run a second time in it
            // and only when what was built is as it was right after it
            let same = |p: &&Past| here.of_commit || p.built.as_ref() == now.map(|m| &m.built);
            let kept = really
                .get(i.id())
                .filter(|p| p.state == State::Bit)
                .filter(same);
            Row {
                state: kept.map_or(State::Wait, |p| p.state),
                why: Some(match kept {
                    Some(_) => "this-round".into(),
                    None => why_wait(past.last.get(i.id()), here).into(),
                }),
                secs: kept.and_then(|p| p.secs),
                spots: Vec::new(),
                failed: Vec::new(),
                cannot: said.cannot.get(i.id()).map(|n| need(&i.ask.needs[*n])),
                same: kept.is_none() && said.same.contains_key(i.id()),
                again: matches!(past.last.get(i.id()), Some(p)
                    if known(&p.tree, &here.tree) && known(&p.env, &here.env)),
                last_lines: Vec::new(),
                left_out: 0,
                host: said.host.get(i.id()).cloned(),
            }
        })
        .collect();
    let kept = rows.iter().filter(|r| r.state == State::Bit).count();
    let start = counts(&rows);
    for (item, row) in items.iter().zip(&rows) {
        show(&Event {
            item,
            row,
            counts: start,
        });
    }

    let going = Mutex::new(Going {
        rows,
        ledger,
        broken: None,
        show,
    });
    let index: std::collections::HashMap<&str, usize> =
        items.iter().enumerate().map(|(n, i)| (i.id(), n)).collect();
    let tell = |id: &str, now: Now| {
        let Some(&n) = index.get(id) else {
            return;
        };
        let mut g = going.lock().unwrap_or_else(|e| e.into_inner());
        // one end each: the first word stands
        if g.rows[n].state.ended() {
            return;
        }
        change(&mut g, &items[n], n, now, root, &out);
    };
    let state = |n: usize| going.lock().unwrap_or_else(|e| e.into_inner()).rows[n].state;

    let run_order: Vec<usize> = order(&items, &said)
        .into_iter()
        .filter(|n| state(*n) == State::Wait)
        .collect();
    let planned = batches(&items, &run_order, engine.one_by_one());
    let mut failed: Option<String> = None;
    let mut moved: Vec<String> = Vec::new();
    // what a link leads to outside is not looked at: whether it changed is not known
    let mut unwatched = !here.of_commit && !now.is_some_and(|m| m.whole);
    for batch in &planned {
        for n in batch {
            if let What::Cannot { why, text } = &items[*n].what {
                let mut now = Now::at(without_command(why));
                now.why = Some((*why).into());
                now.output = Some(text.clone());
                tell(items[*n].id(), now);
            }
        }
        let run: Vec<&Item> = batch
            .iter()
            .map(|n| &items[*n])
            .filter(|i| !matches!(i.what, What::Cannot { .. }))
            .collect();
        if !run.is_empty() {
            if let Err(e) = engine.run(&run, opts.stop_at_red, &tell) {
                failed = Some(e);
            }
        }
        // what cannot run at all is said, and is no reason to leave the rest
        let ran = |n: &&usize| !matches!(items[**n].what, What::Cannot { .. });
        let red = opts.stop_at_red && batch.iter().filter(ran).any(|n| state(*n).red());
        let stop = aib_sys::stop::asked();
        for n in batch {
            // not started because it was to stop: it still waits
            if state(*n) == State::Wait && failed.is_none() && (red || stop) {
                continue;
            }
            // the engine had it and said no end
            if !state(*n).ended() {
                let mut now = Now::at(State::NoRun);
                now.why = Some("engine-stopped".into());
                now.output = failed.clone();
                tell(items[*n].id(), now);
            }
        }
        let mut g = going.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = &g.broken {
            return Err(e.clone());
        }
        if !here.of_commit && !run.is_empty() {
            let now = first.as_ref().and_then(|a| look_again(root, a));
            match (&first, &now) {
                (Some(a), Some(b)) => moved.extend(b.moved_since(a)),
                _ => unwatched = true,
            }
            unwatched |= now.as_ref().is_some_and(|l| !l.mark.whole);
            g.ledger.mark(now.as_ref().map(|l| &l.mark))?;
        }
        if failed.is_some() || stop || red {
            break;
        }
    }

    moved.sort();
    moved.dedup();
    let mut g = going.into_inner().unwrap_or_else(|e| e.into_inner());
    let complete = g.rows.iter().all(|r| r.state.ended());
    let counts = counts(&g.rows);
    if complete && failed.is_none() && !aib_sys::stop::asked() {
        g.ledger.row("close", json!({"counts": counts}))?;
    }
    let of = Over {
        items: &items,
        rows: &g.rows,
        planned: &planned,
        said: &said,
        heard: &heard,
        past: &past.took,
        engine,
        hosts: opts.hosts.len(),
        again,
    };
    let saved = of.saved();
    let not_counted = if opts.release {
        Some("release")
    } else if failed.is_some() || aib_sys::stop::asked() {
        Some("broken-off")
    } else if !moved.is_empty() || unwatched {
        Some("files-moved")
    } else if past.bad_rows > 0 {
        Some("record-damaged")
    } else if past.last.is_empty() {
        Some("first")
    } else if again {
        Some("again")
    } else if !complete {
        // counted together with the round that comes to its end
        Some("stopped-at-red")
    } else {
        None
    };
    if !saved.is_empty() {
        let v: Vec<Value> = saved.iter().map(Saved::json).collect();
        // the round is written and over: that this could not be is no trouble of it
        let row = json!({"plugins": v, "at_once": engine.at_once(), "not_counted": not_counted});
        let _ = g.ledger.row("saved", row);
    }
    let ran = |r: &Row| r.state.ended() && r.why.as_deref() != Some("this-round");
    // it went red: for want of just that, as likely as not
    let cannot_wrong = |r: &Row| ran(r) && r.cannot.is_some() && r.state == State::Bit;
    let same_wrong = |r: &Row| ran(r) && r.same && r.state != State::Bit;
    Ok(Summary {
        round,
        release: opts.release,
        total: items.len(),
        counts,
        complete,
        stopped_at: (!complete).then(|| g.rows.iter().filter(|r| r.state.ended()).count()),
        failed,
        not_gone_on,
        moved,
        unwatched,
        kept,
        heard,
        cannot_wrong: g.rows.iter().filter(|r| cannot_wrong(r)).count(),
        same_wrong: g.rows.iter().filter(|r| same_wrong(r)).count(),
        wrong: items
            .iter()
            .zip(&g.rows)
            .filter(|(_, r)| cannot_wrong(r) || same_wrong(r))
            .map(|(i, _)| i.label.clone())
            .collect(),
        bad_rows: past.bad_rows,
        hosts: opts.hosts.len(),
        saved,
        not_counted,
        out,
    })
}

/// A round that is over, for [`crate::saved`].
struct Over<'a> {
    items: &'a [Item],
    rows: &'a [Row],
    planned: &'a [Vec<usize>],
    said: &'a Opinions,
    heard: &'a [(&'static str, Heard)],
    past: &'a std::collections::BTreeMap<String, Vec<(f64, bool)>>,
    engine: &'a dyn Engine,
    hosts: usize,
    again: bool,
}

impl Over<'_> {
    fn saved(&self) -> Vec<Saved> {
        let asked: Vec<(&'static str, f64, bool)> = self
            .heard
            .iter()
            .filter_map(|(n, h)| {
                let cost = self.said.spent.get(n)?.as_secs_f64();
                Some((*n, cost, matches!(h, Heard::Taken(_))))
            })
            .collect();
        if asked.is_empty() {
            return Vec::new();
        }
        let runs = |n: &&usize| !matches!(self.items[**n].what, What::Cannot { .. });
        let ran = |n: usize| self.rows[n].state.ended();
        // never measured: None, nothing is made up. `cached`: what a tool keeps is no merit of ③
        let usually = |n: usize, cached: bool| {
            let past = self.past.get(self.items[n].id());
            usual(past.map_or(&[][..], Vec::as_slice), cached)
        };
        let secs = |n: usize| self.rows[n].secs.unwrap_or(0.0);
        // where a round stops at a red one, it stops there with and without them
        let day = |secs: &dyn Fn(usize) -> f64| Day {
            batches: self
                .planned
                .iter()
                .map(|b| {
                    let b = b.iter().filter(runs).filter(|n| ran(**n));
                    b.map(|&n| {
                        let r = &self.rows[n];
                        let bit = r.state == State::Bit;
                        Job {
                            n,
                            secs: secs(n),
                            // a guess that was wrong saves nothing
                            same: r.same && bit,
                            cannot: r.cannot.is_some() && !bit,
                        }
                    })
                    .collect()
                })
                .collect(),
            lanes: self.engine.at_once(),
            // nothing went to another computer yet, so its times there are not known
            spread: None,
        };
        let laid = |b: &[Vec<usize>]| -> Vec<Vec<(usize, f64)>> {
            let long = |n: usize| match ran(n) {
                true => secs(n),
                false => usually(n, false).unwrap_or(0.0),
            };
            let one = |n: &usize| (*n, long(*n));
            let of = |b: &Vec<usize>| b.iter().filter(runs).map(one).collect();
            b.iter().map(of).collect()
        };
        let had: std::collections::HashSet<usize> =
            self.planned.iter().flatten().copied().collect();
        let own: Vec<usize> = order(self.items, &Opinions::default())
            .into_iter()
            // not those taken over from before it broke off
            .filter(|n| had.contains(n))
            .collect();
        let own = batches(self.items, &own, self.engine.one_by_one());
        let red = |n: usize| match self.rows[n].state {
            // red already the last time: the base runs those first by itself
            _ if self.items[n].red_before() => Red::No,
            State::Miss | State::Wrong => Red::New,
            s if !s.ended() => Red::Unknown,
            _ => Red::No,
        };
        // one that ③ would leave out needs a time of its own; the others may take this round's
        let then = |n: usize| usually(n, self.items[n].cached);
        let known = had
            .iter()
            .all(|&n| !(self.rows[n].same && ran(n)) || then(n).is_some());
        let usual = known.then(|| day(&|n| then(n).unwrap_or(secs(n))));
        let timed = |n: usize| usually(n, false).is_some();
        let (with, without) = (laid(self.planned), laid(&own));
        let told = Told {
            day: &day(&secs),
            usual: usual.as_ref(),
            in_order: self.engine.in_order(),
            sooner: sooner(&with, &without, self.engine.at_once(), &red, &timed),
            // it can only tell when nothing at all changed
            knows: self.again || self.rows.iter().any(|r| r.same),
            hosts: self.hosts,
        };
        tell(&asked, &told)
    }
}

/// The order cut into what the engine is given at once. Those
/// red last time are a batch of their own at the front of their stage; a stage is never mixed
/// with the next.
fn batches(items: &[Item], order: &[usize], single: bool) -> Vec<Vec<usize>> {
    let key = |n: usize| (items[n].ask.stage, items[n].red_before());
    let mut out: Vec<Vec<usize>> = Vec::new();
    for n in order {
        match out.last_mut() {
            Some(b) if !single && key(b[0]) == key(*n) => b.push(*n),
            _ => out.push(vec![*n]),
        }
    }
    out
}

fn need(n: &api::Need) -> String {
    match n {
        api::Need::Program { name } => format!("program {name}"),
        api::Need::Path { path } => format!("path {path}"),
        api::Need::Once { file, .. } => format!("text-once {file}"),
    }
}

fn change(g: &mut Going<'_>, item: &Item, n: usize, now: Now, root: &Path, out: &Path) {
    let mut places = Vec::new();
    let mut last_lines = Vec::new();
    // where to look first: a knife nothing noticed, at the line it changes
    if let (What::Knife(k), State::Miss | State::NoRun) = (&item.what, now.state) {
        places.extend(knife_spot(root, k));
    }
    if now.state.ended() {
        if let Some(text) = &now.output {
            let dir = match &item.what {
                What::Command { dir, .. } => dir.as_str(),
                _ => "",
            };
            // one that passed has no place to look at
            let quiet = without_logs(text);
            let said = if now.state.red() {
                spots(&quiet, root, dir)
            } else {
                Vec::new()
            };
            for s in said {
                if !places.contains(&s) {
                    places.push(s);
                }
            }
            // what is missing says it in one line; the marks of a part are in its name already
            let own =
                !matches!(&item.what, What::Cannot { why, .. } if *why != "tests-not-reached");
            // one that found no test has said all there is to say
            let own = own && now.why.as_deref() != Some("nothing-ran");
            let own = own && !matches!(item.what, What::Knife(_));
            if let (
                What::Command {
                    hidden: Some(l), ..
                },
                Some("end-hidden"),
            ) = (&item.what, now.why.as_deref())
            {
                // which one it is, not what the tool said
                last_lines.push(no_password(&aib_ledger::events::clean_text(l)));
            } else if own && now.state != State::Bit {
                last_lines = end_of(&quiet);
            }
            keep_output(out, item.id(), text);
        }
    }
    let r = &mut g.rows[n];
    r.state = now.state;
    r.why = now.why;
    r.last_lines = last_lines;
    r.left_out = now.left_out;
    r.secs = now.secs;
    r.spots = places;
    r.failed = now
        .failed
        .iter()
        .take(8)
        .map(|f| aib_ledger::events::clean_text(f))
        .collect();
    let written = g.ledger.row(
        "state",
        json!({
            "id": item.id(), "state": r.state.word(), "why": r.why, "seconds": r.secs,
            "label": aib_ledger::events::clean_text(&item.label),
            "failed": r.failed, "left_out": r.left_out, "last_lines": r.last_lines,
            "at_line": r.spots.iter().map(|s| json!([s.file, s.line])).collect::<Vec<_>>(),
            "again": r.again, "would_same": r.same, "would_not_run": r.cannot,
        }),
    );
    if let (Err(e), None) = (written, &g.broken) {
        g.broken = Some(e);
    }
    let counts = counts(&g.rows);
    (g.show)(&Event {
        item,
        row: &g.rows[n],
        counts,
    });
}

/// `postgres://name:secret@host`: a line for a screen does not carry the secret, nor a lone key in
/// its place. The whole output in its file is as the tool said it.
pub fn no_password(l: &str) -> String {
    let word = |w: &str| -> String {
        let mut parts = w.split("://");
        let mut out = parts.next().unwrap_or("").to_owned();
        // `DB_PASSWORD=…`
        if let Some((name, value)) = out.split_once('=') {
            let secret = [
                "PASSWORD",
                "PASSWD",
                "SECRET",
                "TOKEN",
                "API_KEY",
                "PRIVATE_KEY",
            ];
            let up = name.to_ascii_uppercase();
            if !value.is_empty() && secret.iter().any(|s| up.ends_with(s)) {
                return format!("{name}=***");
            }
        }
        for p in parts {
            out.push_str("://");
            match p.rsplit_once('@') {
                Some((own, host)) => {
                    let name = own.split_once(':').map_or("", |(n, _)| n);
                    out.push_str(&format!("{name}:***@{host}"));
                }
                None => out.push_str(p),
            }
        }
        out
    };
    l.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// Two lines that say what went wrong: the first ones that name it (`expected 2 to be 3`), else the
/// last ones that speak of it, else the last two that say anything. Sums are left out.
fn end_of(text: &str) -> Vec<String> {
    let lines: Vec<String> = text
        .lines()
        .map(aib_ledger::events::clean_text)
        .map(|l| {
            no_password(own_line(&l).trim())
                .chars()
                .take(200)
                .collect::<String>()
        })
        .filter(|l| l.chars().any(char::is_alphanumeric) && !l.starts_with("> "))
        .collect();
    let has = |l: &str, words: &[&str]| {
        let l = l.to_lowercase();
        words.iter().any(|w| l.contains(w))
    };
    let mut told: Vec<&String> = Vec::new();
    for l in lines.iter().filter(|l| !is_sum(l)) {
        // jest says the two values in words of its own below it
        let call = l.starts_with("expect(") && l.contains("// ");
        if !call && !told.contains(&l) {
            told.push(l);
        }
    }
    // node's own form: what the test itself said comes before the two values
    let first = |l: &&&String| l.starts_with("error: '");
    let own = told.iter().find(first).map(|l| (**l).clone());
    let names = [
        "expected",
        "received",
        "actual:",
        "assert",
        ", want",
        "left:",
        "right:",
        "error ts",
        "cannot find",
        "no module named",
        " !== ",
        "is not defined",
        "undefined is not",
        "of undefined",
        "error[",
        "is not exported by",
        "could not resolve",
        "failed to resolve",
        "failed asserting",
        "parse error",
        "syntaxerror",
        "typeerror",
        "referenceerror",
    ];
    let weak = [
        "error",
        "fail",
        "not found",
        "cannot",
        "could not",
        "denied",
    ];
    let pick = |words: &[&str], first: bool| -> Vec<String> {
        let mut all = told.iter().filter(|l| has(l, words)).map(|l| (**l).clone());
        if first {
            return own.clone().into_iter().chain(all).take(2).collect();
        }
        let mut v = Vec::new();
        while let Some(l) = all.next_back() {
            v.insert(0, l);
            if v.len() == 2 {
                break;
            }
        }
        v
    };
    for v in [pick(&names, true), pick(&weak, false)] {
        if !v.is_empty() {
            return v;
        }
    }
    let from = told.len().saturating_sub(2);
    told[from..].iter().map(|l| (**l).clone()).collect()
}

/// The line a knife's text starts on, when it is there once.
fn knife_spot(root: &Path, k: &aib_knife::spec::Knife) -> Option<Spot> {
    let text = crate::ask::own_text(root, &k.file)?;
    let at = text.find(&k.old)?;
    if text.matches(k.old.as_str()).count() != 1 {
        return None;
    }
    let line = text[..at].matches('\n').count() + 1;
    Some(Spot {
        file: k.file.replace('\\', "/"),
        line: u32::try_from(line).ok()?,
    })
}

pub fn output_file(out: &Path, id: &str) -> PathBuf {
    out.join(format!("{}.txt", id.get(..16).unwrap_or(id)))
}

/// The whole output beside the ledger (the folder is this user's alone). Losing it loses no
/// verdict, so a failure here is no failure of the round.
fn keep_output(out: &Path, id: &str, text: &str) {
    if aib_ledger::ensure_dir(out).is_ok() {
        let _ = std::fs::write(output_file(out, id), text);
    }
}

/// What git says, when it is here, is quick and says yes. Its settings may name programs to run:
/// the one it would start by itself for these questions (`core.fsmonitor`) is switched off.
fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let exe = crate::ask::program("git", root)?;
    let mut all: Vec<std::ffi::OsString> = ["-c", "core.fsmonitor=false"].map(Into::into).into();
    all.extend(args.iter().map(Into::into));
    let env: Vec<_> = std::env::vars_os()
        .filter(|(k, _)| !k.to_string_lossy().starts_with("GIT_"))
        .chain([("GIT_OPTIONAL_LOCKS".into(), "0".into())])
        .collect();
    let r = aib_sys::filter::run_filter(
        &aib_sys::filter::Filter {
            program: &exe,
            args: &all,
            cwd: root,
            env: &env,
            limit: std::time::Duration::from_secs(5),
            out_cap: 4 << 20,
        },
        Vec::new(),
    )
    .ok()?;
    (r.ended == aib_sys::filter::Ended::Exit(Some(0))).then_some(r.out)
}

/// What git was told to leave out (`.gitignore`), relative to `root`; a folder ends with `/`.
/// Empty when git is not here or this is none of its projects.
pub fn ignored(root: &Path) -> std::collections::BTreeSet<String> {
    let args = [
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
    ];
    let list = git(root, &args).unwrap_or_default();
    let text = String::from_utf8_lossy(&list).into_owned();
    let names = text.split('\0').filter(|p| !p.is_empty());
    names.map(str::to_owned).collect()
}

/// The whole name of a commit; none when git does not know it.
pub fn commit(root: &Path, name: &str) -> Option<String> {
    let what = format!("{name}^{{commit}}");
    let out = git(root, &["rev-parse", "--verify", "--end-of-options", &what])?;
    let id = String::from_utf8(out).ok()?.trim().to_owned();
    (id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// Files git says are not as committed, relative to `root`. Empty when git is not here, takes
/// long or says no: then nothing counts as touched.
pub fn changed(root: &Path) -> Vec<String> {
    let Some(prefix) = git(root, &["rev-parse", "--show-prefix"]) else {
        return Vec::new();
    };
    let prefix = String::from_utf8_lossy(&prefix).trim_end().to_owned();
    let args = [
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
        "--",
        ".",
    ];
    let Some(list) = git(root, &args) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&list).into_owned();
    let mut out = Vec::new();
    let mut parts = text.split('\0');
    while let Some(p) = parts.next() {
        let Some((kind, path)) = p.get(..2).zip(p.get(3..)) else {
            continue;
        };
        // a rename has its old name in the next part
        if kind.starts_with('R') || kind.starts_with('C') {
            parts.next();
        }
        out.extend(path.strip_prefix(prefix.as_str()).map(str::to_owned));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Past;

    fn item(name: &str, stage: u32) -> Item {
        Item::command(stage, name.into(), vec![name.into()], String::new(), false)
    }
    fn red_last_time(i: &mut Item) {
        i.ask.last = Some(api::Last {
            state: "miss".into(),
            row: "r:1".into(),
            tree: None,
            env: None,
        });
    }

    #[test]
    fn a_rank_never_takes_a_test_ahead_of_its_build_and_one_without_stays() {
        let items = [
            item("t1", 2),
            item("build", 1),
            item("t2", 2),
            item("t3", 2),
        ];
        let names = |o: &Opinions| -> Vec<&str> {
            order(&items, o)
                .into_iter()
                .map(|n| items[n].label.as_str())
                .collect()
        };
        let mut o = Opinions::default();
        assert_eq!(names(&o), ["build", "t1", "t2", "t3"]);
        // the plugin wants every test first
        for (n, r) in [(0, 2), (2, 1), (3, 0), (1, 9)] {
            o.rank.insert(items[n].id().into(), r);
        }
        assert_eq!(names(&o), ["build", "t3", "t2", "t1"]);
        // t2 has no rank: it stays second of its stage
        o.rank.remove(items[2].id());
        assert_eq!(names(&o), ["build", "t3", "t2", "t1"]);
        o.rank.remove(items[3].id());
        assert_eq!(names(&o), ["build", "t1", "t2", "t3"]);
    }

    #[test]
    fn a_command_is_about_the_changed_files_nearest_to_it() {
        let at = |dir: &str| Item::command(2, dir.into(), vec!["x".into()], dir.into(), true);
        let mut items = [
            at(""),
            at("web"),
            at("web/ui"),
            Item::cannot("k".into(), "x", "".into()),
        ];
        let changed = ["a.js", "web/b.js", "web/ui/c.js", "website/d.js"].map(str::to_owned);
        touch(&mut items, &changed);
        let files = items.map(|i| i.ask.files);
        assert_eq!(files[0], ["a.js", "website/d.js"]);
        assert_eq!(files[1], ["web/b.js"]);
        assert_eq!(files[2], ["web/ui/c.js"]);
        assert!(files[3].is_empty());
    }

    #[test]
    fn what_was_red_is_one_batch_at_the_front_of_its_stage() {
        let mut items = [item("a", 0), item("b", 0), item("c", 0), item("d", 0)];
        for n in [1, 3] {
            red_last_time(&mut items[n]);
        }
        // with no plugin at all, and whatever ranks one gave
        let own = order(&items, &Opinions::default());
        assert_eq!(batches(&items, &own, false)[0], [1, 3]);
        let mut o = Opinions::default();
        o.rank.insert(items[0].id().into(), 0);
        o.rank.insert(items[3].id().into(), 9);
        let order = order(&items, &o);
        assert_eq!(batches(&items, &order, false)[0], [1, 3]);
    }

    #[test]
    fn the_end_of_what_it_said_speaks_of_what_went_wrong() {
        let vitest =
            "> vitest run\nAssertionError: expected 2 to be 3\n Test Files  1 failed (1)\n\
                      Tests  1 failed (1)";
        assert_eq!(end_of(vitest), ["AssertionError: expected 2 to be 3"]);
        let go =
            "    a_test.go:5: Add(1,2) = -1, want 3\n--- FAIL: TestA (0.00s)\nFAIL\nFAIL\tx\t0.1s";
        assert_eq!(end_of(go), ["a_test.go:5: Add(1,2) = -1, want 3"]);
        let cargo = "assertion `left == right` failed\n  left: 1\n right: 2\n\
                     test result: FAILED. 0 passed; 1 failed;\nerror: test failed, to rerun pass `--lib`";
        assert_eq!(end_of(cargo).len(), 2);
        let text = "a\nError: no such module\nb\n===\nsee the log";
        assert_eq!(end_of(text), ["Error: no such module"]);
        // node: a line of its own marks is a sum only when it counts
        let node =
            "# Error [X]: Cannot find package 'a'\nnot ok 1 - a\n  name: 'undefined is not'\n\
                    # tests 1\n# fail 1";
        assert_eq!(end_of(node), ["# Error [X]: Cannot find package 'a'"]);
        assert_eq!(
            end_of("# x/cart [x/cart.test]\na.go:2:3: invalid operation: a"),
            ["a.go:2:3: invalid operation: a"]
        );
        // what the test says itself first, then the two values; each once, without the part's name
        let own = "packages/a test:   error: 'it must be 3'\npackages/a test:   expected: 3\n\
                   packages/a test:   actual: 2\n    at f (a.js:1:2)";
        assert_eq!(end_of(own), ["error: 'it must be 3'", "expected: 3"]);
        let jest =
            "expect(received).toBe(expected) // Object.is\nExpected: 3\nExpected: 3\nReceived: 4";
        assert_eq!(end_of(jest), ["Expected: 3", "Received: 4"]);
        assert_eq!(end_of("a\nwhy\n\n1 !== 2\nx is undefined\nb"), ["1 !== 2"]);
        assert_eq!(end_of("a\nb\n===\nc\n"), ["b", "c"]);
        // the sums at the end are no reason
        let sums = "boom at the door\n Tests  1 failed (1)\n Test Files  1 failed (1)";
        assert_eq!(end_of(sums), ["boom at the door"]);
        assert!(end_of("").is_empty());
        assert_eq!(
            end_of("error at db://me:s3cret@host/x a@b:c http://h/@x"),
            ["error at db://me:***@host/x a@b:c http://:***@x"]
        );
        assert_eq!(
            no_password("DB_PASSWORD=a KEY=b my_token=c X=DB_PASSWORD="),
            "DB_PASSWORD=*** KEY=b my_token=*** X=DB_PASSWORD="
        );
        let node =
            "error: '1 subtest failed'\n  error: |-\n Expected values to be equal:\n\n  4 !== 3";
        assert_eq!(end_of(node), ["Expected values to be equal:", "4 !== 3"]);
        assert_eq!(
            no_password("db://u:p/s1@h/d ?u=db://u:s2@h https://TOKEN@h http://h/a"),
            "db://u:***@h/d ?u=db://u:***@h https://:***@h http://h/a"
        );
    }

    /// Why it runs, word by word: the first that holds is the one said.
    #[test]
    fn the_reason_it_runs_again_is_the_right_one() {
        let here = |tree: Option<&str>, env: &str| Here {
            tree: tree.map(Into::into),
            env: Some(env.into()),
            ..Here::default()
        };
        let past = |state, why: Option<&str>, tree: Option<&str>| Past {
            state,
            why: why.map(Into::into),
            secs: None,
            at_ms: 0,
            row: String::new(),
            tree: tree.map(Into::into),
            env: Some("e".into()),
            label: String::new(),
            failed: Vec::new(),
            last_lines: Vec::new(),
            spots: Vec::new(),
            built: None,
            again: false,
        };
        let now = here(Some("t"), "e");
        let green = past(State::Bit, None, Some("t"));
        assert_eq!(why_wait(None, &now), "never-ran");
        assert_eq!(why_wait(Some(&green), &now), "same");
        assert_eq!(
            why_wait(Some(&green), &here(Some("u"), "e")),
            "file-changed"
        );
        assert_eq!(why_wait(Some(&green), &here(Some("t"), "f")), "env-changed");
        assert_eq!(why_wait(Some(&green), &here(None, "e")), "cannot-tell");
        let moved = past(State::Bit, None, None);
        assert_eq!(why_wait(Some(&moved), &now), "file-changed");
        let red = past(State::Miss, None, Some("t"));
        assert_eq!(why_wait(Some(&red), &now), "last-not-green");
        let cut = past(State::NoRun, Some("stopped"), Some("t"));
        assert_eq!(why_wait(Some(&cut), &now), "interrupted");
    }

    #[test]
    fn git_says_what_is_touched_below_this_folder_and_which_commit_a_name_is() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let run = |args: &[&str]| {
            let mut c = std::process::Command::new("git");
            c.current_dir(r)
                .args(["-c", "user.name=a", "-c", "user.email=a@example.com"]);
            assert!(c.args(args).output().unwrap().status.success(), "{args:?}");
        };
        std::fs::create_dir_all(r.join("sub")).unwrap();
        for f in ["top.txt", "sub/a.txt", "sub/名 b.txt", "sub/old.txt"] {
            std::fs::write(r.join(f), f).unwrap();
        }
        run(&["init", "-q"]);
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "x"]);
        assert!(changed(&r.join("sub")).is_empty());
        assert_eq!(commit(r, "HEAD").unwrap().len(), 40);
        assert_eq!(commit(r, "--help"), None, "reason: name_taken_as_option");
        std::fs::write(r.join("top.txt"), "2").unwrap();
        std::fs::write(r.join("sub/名 b.txt"), "2").unwrap();
        std::fs::write(r.join("sub/new.txt"), "2").unwrap();
        run(&["mv", "sub/old.txt", "sub/moved.txt"]);
        let mut got = changed(&r.join("sub"));
        got.sort();
        assert_eq!(got, ["moved.txt", "new.txt", "名 b.txt"]);
        assert!(changed(&d.path().join("sub/none")).is_empty());
    }

    #[test]
    fn a_batch_never_mixes_stages_nor_red_first_with_the_rest() {
        let mut items = [item("a", 0), item("b", 0), item("c", 0), item("d", 1)];
        red_last_time(&mut items[0]);
        let b = batches(&items, &[0, 1, 2, 3], false);
        assert_eq!(b, [vec![0], vec![1, 2], vec![3]]);
        assert_eq!(batches(&items, &[0, 1, 2, 3], true).len(), 4);
    }
}
