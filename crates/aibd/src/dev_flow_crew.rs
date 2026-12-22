//! AI Dev Flow 組隊 「同意，開始做」: which of a team's plan are opened, and what each still is
//! to be named for, so a second press opens only the ones the first did not (`opened` of
//! `GET /api/v1/dev-flow/projects/{id}/team`). Judged here, from who is named now: nothing is
//! kept of a press, so another page and a page read again are told the same.
//!
//! - **A writer** is opened when a seat that is there writes a task of its small items; **the
//!   reviewers** are the seats that review the plan's tasks, in the order named, and none that
//!   writes one. A seat stands for one of the plan only.
//! - A seat put away, or not there, stands for nobody: that one is opened anew.
//! - `left`: the tasks nobody that is there writes yet (a reviewer's: those with fewer than
//!   two who review). One another seat has is not taken from it.
//! - Which brand the seat is of is said, not judged: whoever has the task has it.
//!
//! [`finished`]: who may be closed when there is no place for them all.
//!
//! What cannot be read is the error, never one that is not opened (R25): it would be opened twice.

use crate::dev_flow_seats::{Idle, Places};
use crate::dev_flow_summary::TreeNow;
use aib_store::flow::calls::NamedRow;
use aib_store::flow::layers::Layers;
use aib_store::flow::{FlowDb, Role, SplitView};
use aib_store::Store;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The reviewers of a plan, as it names them.
pub(crate) const REVIEWERS: [&str; 2] = ["reviewer", "reviewer2"];

/// Of one of the plan: nobody is there for it yet.
const NOT_OPENED: &str = "not_opened";
/// It runs.
const RUNNING: &str = "running";
/// It has no task: all of its small items are empty or put aside.
const NO_TASK: &str = "no_task";
/// Every task of it is another seat's.
const TAKEN: &str = "taken";

struct Crew<'a> {
    named: &'a [NamedRow],
    /// The seats that are there.
    there: HashSet<&'a str>,
    places: &'a Places,
    /// Those that stand for one of the plan already.
    used: HashSet<&'a str>,
}

impl<'a> Crew<'a> {
    fn of(&self, role: Role, task: &str) -> impl Iterator<Item = &'a str> + '_ {
        let task = task.to_owned();
        let is = move |n: &&'a NamedRow| n.role == role && n.item == task;
        let named = self.named.iter().filter(is).map(|n| n.seat.as_str());
        named.filter(|s| self.there.contains(s))
    }

    /// The first seat, in the order named, that has one of `tasks` as `role`, stands for nobody
    /// yet and is none of `not`.
    fn first(&mut self, role: Role, tasks: &[&str], not: &HashSet<&str>) -> Option<&'a str> {
        let free = |n: &&NamedRow| {
            let s = n.seat.as_str();
            self.there.contains(s) && !self.used.contains(s) && !not.contains(s)
        };
        let has = |n: &&NamedRow| n.role == role && tasks.contains(&n.item.as_str());
        let one = self.named.iter().filter(has).find(free)?;
        self.used.insert(one.seat.as_str());
        Some(one.seat.as_str())
    }

    fn said(&self, store: &Store, who: &str, seat: Option<&str>, left: &[&str]) -> Value {
        let state = match seat {
            None => NOT_OPENED,
            Some(s) => self.places.idle(s).map_or(RUNNING, Idle::as_str),
        };
        let mut v = json!({ "who": who, "state": state, "seat": seat, "left": left });
        if let Some(s) = seat {
            v["brand"] = crate::dev_flow_board::ai_json(store, s)["brand"].clone();
        }
        v
    }
}

/// One line for each of `plan`, in its order: `{who, state, seat, brand?, left}`. `who` is the
/// place of a writer in `seats` ("0" the first) or the reviewer's name in the plan.
pub(crate) fn opened(
    db: &FlowDb,
    store: &Store,
    places: &Places,
    view: &SplitView,
    plan: &Value,
) -> aib_store::Result<Value> {
    let named = db.named_in(&view.project.id)?;
    let mut there = HashSet::new();
    for n in &named {
        let s = n.seat.as_str();
        if !there.contains(s)
            && store
                .seat(s)?
                .is_some_and(|r| r.state != aib_store::ARCHIVED)
        {
            there.insert(s);
        }
    }
    let mut crew = Crew {
        named: &named,
        there,
        places,
        used: HashSet::new(),
    };
    let aside = TreeNow::of(view).out.into_iter().collect();
    let layers = Layers::of(&view.items, &view.broken);
    let all = layers.counted(&aside);
    let under = |minors: &HashSet<&str>| -> Vec<&str> {
        let is = |i: &&&_| layers.up(i).iter().any(|x| minors.contains(x.id.as_str()));
        all.iter().filter(is).map(|i| i.id.as_str()).collect()
    };
    let texts = |v: &'_ Value| -> Vec<String> {
        let l = v.as_array().into_iter().flatten();
        l.filter_map(|m| m.as_str().map(str::to_owned)).collect()
    };
    let mut out = Vec::new();
    let mut tasks: Vec<&str> = Vec::new();
    for (n, s) in plan["seats"].as_array().into_iter().flatten().enumerate() {
        let minors = texts(&s["minors"]);
        let own = under(&minors.iter().map(String::as_str).collect());
        let seat = crew.first(Role::Write, &own, &HashSet::new());
        let free = |t: &&str| crew.of(Role::Write, t).next().is_none();
        let left: Vec<&str> = own.iter().copied().filter(free).collect();
        let mut v = crew.said(store, &n.to_string(), seat, &left);
        if seat.is_none() && left.is_empty() {
            v["state"] = json!(if own.is_empty() { NO_TASK } else { TAKEN });
        }
        out.push(v);
        tasks.extend(own);
    }
    // whoever writes one of them reviews none for the team, though named to
    let writes = tasks.iter().flat_map(|t| crew.of(Role::Write, t));
    let writes: HashSet<&str> = writes.collect();
    for who in REVIEWERS.into_iter().filter(|k| plan[*k].is_object()) {
        let seat = crew.first(Role::Review, &tasks, &writes);
        let wants = |t: &&str| {
            let mine = seat.is_some_and(|s| crew.of(Role::Review, t).any(|x| x == s));
            !mine && crew.of(Role::Review, t).count() < REVIEWERS.len()
        };
        let left: Vec<&str> = tasks.iter().copied().filter(wants).collect();
        let mut v = crew.said(store, who, seat, &left);
        if seat.is_none() && tasks.is_empty() {
            v["state"] = json!(NO_TASK);
        }
        out.push(v);
    }
    Ok(json!(out))
}

/// The seats that run and have nothing left to do in the flow: every item they are named for, in
/// every project, is done or put aside. The person may close one to give its place to another;
/// AIB closes none by itself.
pub(crate) fn finished(
    db: &FlowDb,
    store: &Store,
    places: &Places,
) -> aib_store::Result<Vec<Value>> {
    let aside = db.aside_now()?;
    let mut out = Vec::new();
    for seat in places.running() {
        let mut items = Vec::new();
        for role in Role::ALL {
            items.extend(db.items_of_seat(seat, role)?);
        }
        let mut left = false;
        for i in items.iter().filter(|i| !aside.contains(*i)) {
            left = left || !db.done(i)?;
        }
        if !items.is_empty() && !left {
            out.push(crate::dev_flow_board::ai_json(store, seat));
        }
    }
    Ok(out)
}
