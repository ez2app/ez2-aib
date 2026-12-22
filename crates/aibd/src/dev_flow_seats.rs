//! AI Dev Flow 3.3.7 每個 AI 走到哪 (做法 r3 甲; afb95, 18992, aeb5c): how far every AI of a
//! project is, `GET /api/v1/dev-flow/projects/{id}/seats`. The page's and the start-up token's
//! (a seat's token is refused by the guard); nothing is written or kept for it.
//!
//! - **Who**: the seats named to write or to review an item of the project now, in the order
//!   named. One taken off whose work span still runs, or that was cut off and waits to be called
//!   back, is there too (`removed`), so both are as many here as `…/waiting` counts. One put
//!   away, or not there any more, is said to be `gone`.
//! - **Three things, each said apart**: what it is doing (`state`, the card's own judgement,
//!   [`crate::dev_flow_resume::progress`], of this seat's spans: a seat that stopped, or one an
//!   aibd that ended left open, is not `working`); what it is to do (`do`, the one judgement
//!   the seats are called by, [`crate::dev_flow_now`]) or what it waits for (`waits`, `why`);
//!   how many reviews wait for it (`reviews`). Never what a seat says of itself.
//! - **Of another project** only `elsewhere` is said: no name, no id, no cell, no time of it.
//! - **One reading**: the snapshot and the projects are read once for all the seats (L3).
//!
//! What cannot be read is the error, never a row with nothing in it (R25).

use crate::api::AppState;
use crate::dev_flow::{gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{Said, RUN_PREFIX};
use crate::dev_flow_board::{ai_json, said};
use crate::dev_flow_card::standing;
use crate::dev_flow_desk::Desk;
use crate::dev_flow_now::{projects_of, Folders, Project, Waits, DO_REVIEW};
use crate::dev_flow_resume::{marks, progress, TaskState};
use crate::dev_flow_time::kind_of;
use aib_core::flowrec::SpanKind;
use aib_store::flow::calls::{CallKey, CallRow, NamedRow};
use aib_store::flow::{FlowDb, ItemRow, Role, SpanRow};
use aib_store::Store;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// The seat a span is of; none: the person's.
fn seat_of(s: &SpanRow) -> Option<&str> {
    s.who.strip_prefix("seat:")
}

/// What the seat of the running span `s` of the task `item` is doing: the card's judgement, of
/// that seat's own spans.
fn state_of(db: &FlowDb, item: &str, s: &SpanRow) -> aib_store::Result<TaskState> {
    let mut spans = db.spans_of(&s.run)?;
    spans.retain(|x| x.who == s.who);
    let steps = db.steps_of(item)?;
    Ok(progress(&steps, &spans, |id| marks().waits_call(id)).state)
}

/// How many AIs of `project` were cut off and wait for the person to call them back.
pub(crate) fn called_back(
    db: &FlowDb,
    project: &str,
    open: &[SpanRow],
) -> aib_store::Result<usize> {
    let mut n = 0;
    for s in open.iter().filter(|s| kind_of(&s.kind) == SpanKind::Wait) {
        let Some(id) = s.run.strip_prefix(RUN_PREFIX) else {
            continue;
        };
        let ours = db.item(id)?.is_some_and(|i| i.project == project);
        if ours && seat_of(s).is_some() && state_of(db, id, s)? == TaskState::WaitingCallback {
            n += 1;
        }
    }
    Ok(n)
}

/// Where the machine's seats are now: who runs or is on the way to it, who waits for a place,
/// and how many places there are. Not known (a test's machine): nothing is said of it.
#[derive(Debug, Clone, Default)]
pub struct Places {
    known: bool,
    up: HashSet<String>,
    queued: HashSet<String>,
    /// Those that run and are in no turn: the last text given to it is answered.
    rest: HashSet<String>,
    max: usize,
    used: usize,
    /// When this was read.
    pub(crate) now: String,
}

/// Why a seat with something to do does not begin it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idle {
    /// Every place is taken: it begins once one stops.
    Queued,
    /// It is not running: the person starts it.
    Stopped,
}

impl Idle {
    /// The kind of `…/waiting`, and what a row of `…/seats` says.
    pub const fn as_str(self) -> &'static str {
        match self {
            Idle::Queued => "no_place",
            Idle::Stopped => "not_running",
        }
    }
}

impl Places {
    pub fn now(s: &crate::sessions::Sessions) -> Places {
        let up = s.seats_up();
        // one nothing was written to in this run of AIB is not known to rest
        let rests = |x: &&String| !s.in_turn(x) && s.last_input_at(x).is_some();
        Places {
            known: true,
            rest: up.iter().filter(rests).cloned().collect(),
            up: up.into_iter().collect(),
            queued: s.seats_queued().into_iter().collect(),
            max: s.max_running(),
            used: s.slots_in_use(),
            now: crate::sessions::now_rfc3339(),
        }
    }

    /// A machine with `max` places, where `up` run and `queued` wait (a test's).
    #[cfg(test)]
    pub(crate) fn of(max: usize, up: &[&str], queued: &[&str]) -> Places {
        let set = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<HashSet<_>>();
        Places {
            known: true,
            up: set(up),
            queued: set(queued),
            rest: HashSet::new(),
            max,
            used: up.len(),
            now: "2026-12-11T10:00:00.000Z".to_owned(),
        }
    }

    /// Why `seat` begins nothing now; none: it runs, or it is not known.
    pub fn idle(&self, seat: &str) -> Option<Idle> {
        if !self.known {
            return None;
        }
        if self.queued.contains(seat) {
            return Some(Idle::Queued);
        }
        (!self.up.contains(seat)).then_some(Idle::Stopped)
    }

    /// A machine where `seat` is in no turn (a test's).
    #[cfg(test)]
    pub(crate) fn resting(mut self, seat: &str) -> Places {
        self.rest.insert(seat.to_owned());
        self
    }

    /// Whether `seat` runs and does nothing now: its turn is over and it waits for a word.
    pub(crate) fn rests(&self, seat: &str) -> bool {
        self.rest.contains(seat) && !self.queued.contains(seat)
    }

    /// Whether the machine was read, and so [`Places::now`] is a time.
    pub(crate) fn read(&self) -> bool {
        self.known
    }

    /// The seats that run now, or are on the way to it, by id.
    pub(crate) fn running(&self) -> Vec<&str> {
        let mut up: Vec<&str> = self.up.iter().map(String::as_str).collect();
        up.sort_unstable();
        up
    }

    pub(crate) fn json(&self) -> Value {
        json!({ "max": self.max, "used": self.used, "queued": self.queued.len() })
    }
}

/// What the rows of one answer share.
struct Reads<'a> {
    db: &'a FlowDb,
    store: &'a Store,
    desk: &'a Desk,
    project: &'a str,
    items: HashMap<&'a str, &'a ItemRow>,
    named: &'a [NamedRow],
    open: &'a [SpanRow],
    /// The calls whose letter did not go, and why.
    untold: &'a [(CallRow, &'static str)],
    places: &'a Places,
}

impl Reads<'_> {
    fn named(&self, seat: &str, role: Role, item: &str) -> bool {
        let is = |n: &NamedRow| n.seat == seat && n.role == role && n.item == item;
        self.named.iter().any(is)
    }

    /// The task and the cell `v` is about, how long the task took so far, and how long of it was
    /// worked: what the estimate is of, no wait and no stop in it (aeb5c on 5c8671b1b L2).
    fn about(&self, v: &mut Map<String, Value>, item: &str) -> aib_store::Result<()> {
        let Some(i) = self.items.get(item) else {
            return Ok(());
        };
        v.insert("item".to_owned(), json!(i.id));
        v.insert("item_name".to_owned(), json!(i.name));
        if let Some(cell) = standing(self.db, item)? {
            v.insert("cell".to_owned(), json!(cell));
        }
        let spans = self.db.spans_of(&format!("{RUN_PREFIX}{item}"))?;
        let ms: i64 = spans.iter().filter_map(|s| s.ms).sum();
        if ms > 0 {
            v.insert("task_ms".to_owned(), json!(ms));
        }
        let work = spans.iter().filter(|s| kind_of(&s.kind) == SpanKind::Work);
        let worked: i64 = work.filter_map(|s| s.ms).sum();
        if worked > 0 {
            v.insert("worked_ms".to_owned(), json!(worked));
        }
        if let Some(est) = i.est_min {
            v.insert("est_min".to_owned(), json!(est));
        }
        Ok(())
    }

    /// Whether what `s` runs is only waited for (a review, the person): not worked, nor cut off.
    fn only_waits(&self, s: &SpanRow) -> aib_store::Result<bool> {
        let Some(item) = s.run.strip_prefix(RUN_PREFIX) else {
            return Ok(false);
        };
        Ok(state_of(self.db, item, s)? == TaskState::Waiting)
    }

    fn row(&self, seat: &str, projects: &mut [Project<'_>]) -> aib_store::Result<Value> {
        let mut v = Map::new();
        let ai = ai_json(self.store, seat);
        v.insert("seat".to_owned(), ai["seat"].clone());
        v.insert("brand".to_owned(), ai["brand"].clone());
        let is = |role: Role| self.named.iter().any(|n| n.seat == seat && n.role == role);
        let roles = Role::ALL.into_iter().filter(|r| is(*r));
        let roles: Vec<&str> = roles.map(Role::as_str).collect();
        if roles.is_empty() {
            v.insert("removed".to_owned(), json!(true));
        }
        v.insert("roles".to_owned(), json!(roles));
        let there = self.store.seat(seat)?;
        let gone = there.is_none_or(|s| s.state == aib_store::ARCHIVED);
        if gone {
            v.insert("gone".to_owned(), json!(true));
        }
        let span = self.open.iter().find(|s| seat_of(s) == Some(seat));
        let on = span.and_then(|s| s.run.strip_prefix(RUN_PREFIX));
        let here = on.filter(|i| self.items.contains_key(i));
        let state = match (span, here) {
            (Some(s), Some(item)) => Some(state_of(self.db, item, s)?),
            _ => None,
        };
        let judged = if gone {
            None
        } else {
            self.desk.judged_in(seat, projects, self.project)?
        };
        let (want, all, alone, waits) = match judged {
            Some((j, here)) => (j.want, j.waits, here.want, here.waits),
            None => (Vec::new(), Waits::Nothing, Vec::new(), Waits::Nothing),
        };
        let (reviews, own): (Vec<CallKey>, Vec<CallKey>) = want
            .into_iter()
            .partition(|k| k.act == DO_REVIEW && self.reads(seat, &k.item));
        let reviews: Vec<String> = reviews.into_iter().map(|k| k.item).collect();
        if !reviews.is_empty() {
            let n = reviews.len();
            v.insert("reviews".to_owned(), json!({ "n": n, "items": reviews }));
        }
        // a review of another project's is none of this one's, and so is the seat's own next task
        let mut own = own.into_iter();
        let to_write = |k: &CallKey| k.act != DO_REVIEW || self.writes(seat, &k.item);
        let own = own.find(to_write);
        // it does not know what it is to do: a letter to a task here did not go
        let of_here = |c: &CallRow| c.seat == seat && self.items.contains_key(&*c.key.item);
        if let Some((_, why)) = self.untold.iter().find(|(c, _)| of_here(c)) {
            v.insert("untold".to_owned(), json!(why));
        }
        // it has something to do and does not begin: no place, or it is stopped
        let to_begin = own.is_some() || v.contains_key("reviews");
        if let Some(i) = self.places.idle(seat).filter(|_| to_begin && !gone) {
            v.insert("idle".to_owned(), json!(i.as_str()));
        }
        let ours = |k: &&CallKey| self.items.contains_key(k.item.as_str());
        let own_here = own.as_ref().filter(ours);
        // there is something for it here, and what it waits for in another project comes first
        // (18992 on 8c3270d6e L2)
        let held_there = own.is_none() && all != Waits::Nothing && alone.iter().any(to_write);
        // the open span first (18992 r3 L2): at work here and called elsewhere next, it is here, as
        // `…/waiting` counts it; one that only waits there gives way to what is to do here (afb95
        // on 8c3270d6e L1)
        let elsewhere = match (span, here) {
            (Some(_), Some(_)) => false,
            (Some(s), None) => own_here.is_none() || !self.only_waits(s)?,
            (None, _) => own.is_some() && own_here.is_none() || held_there,
        };
        if elsewhere {
            v.insert("elsewhere".to_owned(), json!(true));
            return Ok(Value::Object(v));
        }
        // at work on one task and called to another: the one at hand is said; one that only waits
        // gives way to what the seat is called to
        let waits_only = state == Some(TaskState::Waiting) && own_here.is_some();
        let at = here.filter(|_| !waits_only);
        if let (Some(state), Some(s), Some(_)) = (state, span, at) {
            v.insert("state".to_owned(), json!(state.as_str()));
            v.insert("since".to_owned(), json!(s.start_at));
            // its task is under way and nobody works: no letter comes for it by itself
            if state == TaskState::Working && self.places.rests(seat) {
                v.insert("resting".to_owned(), json!(true));
            }
        }
        let to_do = own_here.filter(|k| at.is_none_or(|i| i == k.item));
        if let Some(k) = to_do {
            v.insert("do".to_owned(), json!(k.act));
        }
        if let Some(item) = at.or(to_do.map(|k| k.item.as_str())) {
            self.about(&mut v, item)?;
        }
        if own.is_none() && state != Some(TaskState::Working) && waits != Waits::Nothing {
            v.insert("waits".to_owned(), json!(waits.as_str()));
            if let Some(why) = waits.why() {
                v.insert("why".to_owned(), json!(why));
            }
        }
        Ok(Value::Object(v))
    }

    /// `item` is of this project and `seat` reviews it, not its own.
    fn reads(&self, seat: &str, item: &str) -> bool {
        self.named(seat, Role::Review, item) && !self.writes(seat, item)
    }

    fn writes(&self, seat: &str, item: &str) -> bool {
        self.named(seat, Role::Write, item)
    }
}

/// `GET /api/v1/dev-flow/projects/{id}/seats`'s answer, or 404.
pub(crate) fn seats_answer(
    on: bool,
    opened: Opened,
    store: &Store,
    desk: Option<&Desk>,
    places: &Places,
    id: &str,
) -> Said {
    let db = gate(on, opened)?;
    let snap = db.snapshot().map_err(read_failed)?;
    if !snap.projects.iter().any(|p| p.id == id) {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    }
    let Some(desk) = desk else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "who is to do what could not be judged; see the log",
        ));
    };
    let named = db.named_in(id).map_err(read_failed)?;
    let open = db.open_spans().map_err(read_failed)?;
    let ours = snap.items.iter().filter(|i| i.project == id);
    let items: HashMap<&str, &ItemRow> = ours.map(|i| (i.id.as_str(), i)).collect();
    let mut seats: Vec<&str> = Vec::new();
    for s in named.iter().map(|n| n.seat.as_str()) {
        if !seats.contains(&s) {
            seats.push(s);
        }
    }
    for s in &open {
        let item = s.run.strip_prefix(RUN_PREFIX);
        let here = item.filter(|i| items.contains_key(i));
        if let (Some(seat), Some(i)) = (seat_of(s), here) {
            if seats.contains(&seat) {
                continue;
            }
            let cut_off = state_of(&db, i, s).map_err(read_failed)? == TaskState::WaitingCallback;
            let left = cut_off || kind_of(&s.kind) == SpanKind::Work;
            if left {
                seats.push(seat);
            }
        }
    }
    let mut of: HashSet<String> = HashSet::new();
    for s in &seats {
        for role in Role::ALL {
            of.extend(db.items_of_seat(s, role).map_err(read_failed)?);
        }
        of.extend(db.items_done_by(s).map_err(read_failed)?);
    }
    let of: HashSet<&str> = of.iter().map(String::as_str).collect();
    let read = projects_of(&db, &snap, &of, &Folders::default());
    let mut projects = read.map_err(read_failed)?;
    let untold = db.calls_untold().map_err(read_failed)?;
    let r = Reads {
        untold: &untold,
        places,
        db: &db,
        store,
        desk,
        project: id,
        items,
        named: &named,
        open: &open,
    };
    let mut out = Vec::with_capacity(seats.len());
    for s in seats {
        out.push(r.row(s, &mut projects).map_err(read_failed)?);
    }
    let mut said = json!({ "project": id, "seats": Value::Null });
    if places.known {
        said["places"] = places.json();
    }
    let at_work = |v: &&Value| v["state"] == json!(TaskState::Working.as_str());
    let working = out.iter().filter(at_work).count();
    said["working"] = json!(working);
    said["seats"] = json!(out);
    Ok((StatusCode::OK, said))
}

/// `GET /api/v1/dev-flow/projects/{id}/seats`.
pub async fn seats(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let (store, places) = (st.store.clone(), Places::now(&st.sessions));
    let read = move || {
        let steps = crate::dev_flow_steps::steps();
        let desk = steps.as_ref().map(|s| s.desk().as_ref());
        seats_answer(plugin_on(), opened(), &store, desk, &places, &id)
    };
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}
