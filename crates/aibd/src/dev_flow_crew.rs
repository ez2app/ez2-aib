//! AI Dev Flow 組隊 「同意，開始做」: which of a team's plan are opened, and what each still is
//! to be named for, so a second press opens only the ones the first did not (`opened` of
//! `GET /api/v1/dev-flow/projects/{id}/team`). Judged here, from who is named now: nothing is
//! kept of a press, so another page and a page read again are told the same.
//!
//! - **A place of the plan** is its part (writes, reviews), its brand and its persona, and which
//!   of those alike it is; not who was named first. Each is opened with a key of its own
//!   ([`key_of`]), so AIB's record of the open says whose seat it is, whatever page pressed, and a
//!   second open of the same place is the first one's seat, never another (`seats.rs`).
//! - A seat put away, or not there, stands for nobody: its place has a new key and is opened anew.
//! - One nobody opened from here (named by hand, or before places had keys): a writer's place is
//!   its who writes a task of its small items; a reviewer's its who reviews the plan's tasks, one
//!   of its own brand first, and nobody that writes one.
//! - `left`: the tasks nobody that is there writes yet (a reviewer's: those with fewer than
//!   two who review). One another seat has is not taken from it.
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
use std::collections::{HashMap, HashSet};

/// The reviewers of a plan, as it names them.
pub(crate) const REVIEWERS: [&str; 2] = ["reviewer", "reviewer2"];

/// Of a place of the plan: nobody is there for it yet.
const NOT_OPENED: &str = "not_opened";
/// It runs.
const RUNNING: &str = "running";
/// It has no task: all of its small items are empty or put aside.
const NO_TASK: &str = "no_task";
/// Every task of it is another seat's.
const TAKEN: &str = "taken";

/// The most opens of one place looked through: one put away after another.
const OPENS_MAX: usize = 200;

/// The key the `n`th open of a place is sent with: the project, what it does, its brand and
/// persona, and which of those alike it is.
fn key_of(project: &str, role: Role, s: &Value, nth: usize, n: usize) -> String {
    let what = json!([role.as_str(), s["brand"], s["persona"], nth]);
    let sha = crate::dev_flow_api::sha256_hex(&what.to_string());
    format!("dfteam:{project}:{}:{n}", &sha[..16])
}

/// One of the plan.
struct Place<'a> {
    who: String,
    role: Role,
    plan: &'a Value,
    /// Its own tasks, or the whole plan's for one that reviews.
    tasks: Vec<&'a str>,
    /// The seat there is for it.
    seat: Option<String>,
    /// The key to open it with; none: too many were put away.
    key: Option<String>,
}

struct Crew<'a> {
    named: &'a [NamedRow],
    store: &'a Store,
    places: &'a Places,
    /// The seats read: whether each is there.
    there: HashMap<String, bool>,
}

impl<'a> Crew<'a> {
    fn is_there(&mut self, seat: &str) -> aib_store::Result<bool> {
        if let Some(is) = self.there.get(seat) {
            return Ok(*is);
        }
        let row = self.store.seat(seat)?;
        let is = row.is_some_and(|r| r.state != aib_store::ARCHIVED);
        self.there.insert(seat.to_owned(), is);
        Ok(is)
    }

    /// Who that is there does `role` of `task`, in the order named.
    fn of(&self, role: Role, task: &str) -> Vec<&'a str> {
        let is = |n: &&NamedRow| n.role == role && n.item == task;
        let named = self.named.iter().filter(is).map(|n| n.seat.as_str());
        let mut out: Vec<&str> = Vec::new();
        for s in named.filter(|s| self.there.get(*s) == Some(&true)) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// The seat AIB opened for the place, and the key the next open of it is sent with.
    fn opened_as(&mut self, project: &str, p: &mut Place<'_>, nth: usize) -> aib_store::Result<()> {
        for n in 1..=OPENS_MAX {
            let key = key_of(project, p.role, p.plan, nth, n);
            let kept = crate::seats::opened_with(self.store, &key)?;
            p.key = Some(key);
            let Some(seat) = kept else { return Ok(()) };
            if self.is_there(&seat)? {
                p.seat = Some(seat);
                return Ok(());
            }
            p.key = None;
        }
        Ok(())
    }

    /// The brand and the persona `seat` was opened with.
    fn is_of(&self, seat: &str, plan: &Value, persona: bool) -> aib_store::Result<bool> {
        let Some(m) = self.store.seat_meta(seat)? else {
            return Ok(false);
        };
        let same = m.persona_uid.as_deref() == plan["persona"].as_str();
        Ok(plan["brand"] == json!(m.provider) && (same || !persona))
    }

    fn said(&self, p: &Place<'_>, left: &[&str]) -> Value {
        let state = match p.seat.as_deref() {
            Some(s) => self.places.idle(s).map_or(RUNNING, Idle::as_str),
            None if p.tasks.is_empty() => NO_TASK,
            None if left.is_empty() => TAKEN,
            None => NOT_OPENED,
        };
        let mut v = json!({ "who": p.who, "state": state, "seat": p.seat, "left": left });
        if let Some(s) = p.seat.as_deref() {
            v["brand"] = crate::dev_flow_board::ai_json(self.store, s)["brand"].clone();
        }
        if state == NOT_OPENED {
            v["key"] = json!(p.key);
        }
        v
    }
}

/// One line for each of `plan`, in its order: `{who, state, seat, brand?, key?, left}`. `who` is
/// the place of a writer in `seats` ("0" the first) or the reviewer's name in the plan; `key` the
/// one to open it with.
pub(crate) fn opened(
    db: &FlowDb,
    store: &Store,
    places: &Places,
    view: &SplitView,
    plan: &Value,
) -> aib_store::Result<Value> {
    let project = &view.project.id;
    let named = db.named_in(project)?;
    let mut crew = Crew {
        named: &named,
        store,
        places,
        there: HashMap::new(),
    };
    for n in &named {
        crew.is_there(&n.seat)?;
    }
    let aside = TreeNow::of(view).out.into_iter().collect();
    let layers = Layers::of(&view.items, &view.broken);
    let all = layers.counted(&aside);
    let under = |s: &Value| -> Vec<&str> {
        let minors = s["minors"].as_array().into_iter().flatten();
        let minors: HashSet<&str> = minors.filter_map(Value::as_str).collect();
        let is = |i: &&&_| layers.up(i).iter().any(|x| minors.contains(x.id.as_str()));
        all.iter().filter(is).map(|i| i.id.as_str()).collect()
    };
    let mut crowd: Vec<Place<'_>> = Vec::new();
    let mut tasks: Vec<&str> = Vec::new();
    for (n, s) in plan["seats"].as_array().into_iter().flatten().enumerate() {
        let own = under(s);
        tasks.extend(&own);
        crowd.push(Place {
            who: n.to_string(),
            role: Role::Write,
            plan: s,
            tasks: own,
            seat: None,
            key: None,
        });
    }
    for who in REVIEWERS.into_iter().filter(|k| plan[*k].is_object()) {
        crowd.push(Place {
            who: who.to_owned(),
            role: Role::Review,
            plan: &plan[who],
            tasks: tasks.clone(),
            seat: None,
            key: None,
        });
    }
    // first whose seat AIB says it is, then those it never opened from here
    let mut alike: HashMap<String, usize> = HashMap::new();
    for p in &mut crowd {
        let kind = key_of("", p.role, p.plan, 0, 0);
        let nth = alike.entry(kind).or_default();
        crew.opened_as(project, p, *nth)?;
        *nth += 1;
    }
    let mut used: HashSet<String> = crowd.iter().filter_map(|p| p.seat.clone()).collect();
    // whoever writes one of them reviews none for the team, though named to
    let writes = tasks.iter().flat_map(|t| crew.of(Role::Write, t));
    let writes: HashSet<&str> = writes.collect();
    for like in [Some(true), Some(false), None] {
        for p in crowd.iter_mut().filter(|p| p.seat.is_none()) {
            let may = p.tasks.iter().flat_map(|t| crew.of(p.role, t));
            let may = may.filter(|s| p.role == Role::Write || !writes.contains(s));
            for s in may.collect::<Vec<_>>() {
                let fits = match like {
                    Some(persona) => crew.is_of(s, p.plan, persona)?,
                    None => true,
                };
                if fits && used.insert(s.to_owned()) {
                    p.seat = Some(s.to_owned());
                    break;
                }
            }
        }
    }
    let said = |p: &Place<'_>| {
        let wants = |t: &&str| {
            let has = crew.of(p.role, t);
            match p.role {
                Role::Write => has.is_empty(),
                Role::Review => {
                    let mine = p.seat.as_deref().is_some_and(|s| has.contains(&s));
                    !mine && has.len() < REVIEWERS.len()
                }
            }
        };
        let left: Vec<&str> = p.tasks.iter().copied().filter(wants).collect();
        crew.said(p, &left)
    };
    Ok(json!(crowd.iter().map(said).collect::<Vec<_>>()))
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
