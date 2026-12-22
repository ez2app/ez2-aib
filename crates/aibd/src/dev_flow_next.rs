//! What the person does next in one project, and who may be chosen for it:
//! `GET /api/v1/dev-flow/projects/{id}/next`. The page only shows it (r40/r40-flow-live.js) and
//! judges nothing itself; a read, nothing is written or kept for it. The page's and the start-up
//! token's (a seat's token is refused by the guard). With the plugin off it is 409 `plugin_off`,
//! as every read of the flow is.
//!
//! | key | what |
//! |---|---|
//! | `at` | the station the project is at, as `…/waiting` says it |
//! | `next` | `{"kind", "station", "item"?, "n"?, "version"?, "seat"?, "elsewhere"?}`: the one next thing ([`Next`]) |
//! | `outdated` | what is broken down is of a draft before the one confirmed last: nothing begins on it |
//! | `collect` | the seats that are not put away: `can` keep the notes of a talk, or `why` not; of a stopped one `elsewhere`, the other projects it goes on with once started |
//! | `collector` | the seat that keeps them now, the same way; null: no talk |
//! | `breaker` | the seat that breaks the draft down, the same way; null: none |
//! | `open` | the brands: `can` one be opened that works the flow, or `why` not |
//! | `review` | `need`, the `seats` that review here, the `tasks` with too few, and the brands |
//! | `queued`, `limit` | this project's seats that wait for a place to run, and how many places |
//!
//! Which seat may keep notes and which brand may review is said by the functions the acts refuse
//! by: `dev_flow_brand::works_the_flow` and `dev_flow_brand::no_review`.

use crate::api::AppState;
use crate::dev_flow::{gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::Said;
use crate::dev_flow_board::{said, waiting_answer_at};
use crate::dev_flow_brand::no_review;
use crate::dev_flow_seats::{Idle, Places};
use crate::dev_flow_split::{outdated, view_json};
use crate::dev_flow_steps::{spot_of, waits_for_another, REVIEWS_NEEDED};
use aib_store::flow::calls::NamedRow;
use aib_store::flow::{AfterMarkRow, FlowDb, Role, MARK_MERGED};
use aib_store::{SeatMeta, Store, ARCHIVED};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// The seat has no tool of the flow, or is read-only (or not known): the code its act is refused by.
pub const CANNOT_NOTE: &str = "collector_cannot_collect";
/// The seat was put away, or is not there any more.
pub const GONE: &str = "gone";
/// The seat is there and does not run, nor waits to: what is sent to it nobody answers.
pub const STOPPED: &str = "stopped";
/// This machine opens no seat that works from the page (`dgrs_needs_switch` of `seat_open`).
pub const WORK_OFF: &str = "work_seats_off";

/// Why the seat opened so cannot keep the notes of a talk; none: it can.
fn no_collect(meta: Option<&SeatMeta>) -> Option<&'static str> {
    (!meta.is_some_and(crate::dev_flow_brand::works_the_flow)).then_some(CANNOT_NOTE)
}

/// The one next thing, in the order they are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// No talk and nothing made by hand: ask an AI in.
    Invite,
    /// A talk with nothing agreed yet.
    Talk,
    /// Something is agreed and no draft was made of it.
    MakeDraft,
    /// The last draft (`version`) waits for the person's own yes.
    ConfirmDraft,
    /// The draft is confirmed; the breaker is at work now.
    Breaking,
    /// The draft is confirmed, nothing is broken down and the breaker is not at work: it did not
    /// get the letter, or did nothing with it. It can be asked again.
    AskBreaker,
    /// The breaker waits for a place to run: it has its letter, and asked again it has two.
    BreakerQueued,
    /// The breaker does not run, or is not there: asked, it would not answer.
    BreakerOff,
    /// `n` small items whose 怎麼試 is not confirmed, the first of them `item`.
    ConfirmTests,
    /// No team was made for this breakdown.
    MakeTeam,
    /// There is a team, and nobody writes yet.
    AgreeTeam,
    /// Made by hand, `n` tasks, and nobody writes yet: named on the items, `item` the first.
    AssignWriter,
    /// `n` tasks with fewer reviewers than are needed.
    Reviewers,
    /// `n` things wait for the person (`…/waiting`).
    ForYou,
    /// `n` seats are called to a task here and are stopped, the first of them `seat` on `item`:
    /// it does nothing until the person starts it.
    SeatOff,
    /// `n` tasks have to go on by a writer that was put away, the first of them `item`: another
    /// is named.
    WriterGone,
    /// Nothing for the person, and `n` of this project's seats wait for a place to run.
    Queued,
    /// The AIs are at it.
    Working,
    /// All is done, and `n` tasks that passed were never merged, the first of them `item`: once
    /// accepted no list asks for it (`dev_flow_now::to_merge`), and the work would stay in its
    /// writer's copy.
    MergeLeft,
    Done,
}

impl Next {
    pub fn as_str(self) -> &'static str {
        match self {
            Next::Invite => "invite",
            Next::Talk => "talk",
            Next::MakeDraft => "make_draft",
            Next::ConfirmDraft => "confirm_draft",
            Next::Breaking => "breaking",
            Next::AskBreaker => "ask_breaker",
            Next::BreakerQueued => "breaker_queued",
            Next::BreakerOff => "breaker_off",
            Next::ConfirmTests => "confirm_tests",
            Next::MakeTeam => "make_team",
            Next::AgreeTeam => "agree_team",
            Next::AssignWriter => "assign_writer",
            Next::Reviewers => "reviewers",
            Next::ForYou => "for_you",
            Next::SeatOff => "seat_off",
            Next::WriterGone => "writer_gone",
            Next::Queued => "queued",
            Next::Working => "working",
            Next::MergeLeft => "merge_left",
            Next::Done => "done",
        }
    }

    /// The page's station it is done at.
    pub fn station(self) -> &'static str {
        match self {
            Next::Invite | Next::Talk => "talk",
            Next::MakeDraft | Next::ConfirmDraft => "draft",
            Next::Breaking
            | Next::AskBreaker
            | Next::BreakerQueued
            | Next::BreakerOff
            | Next::ConfirmTests => "split",
            Next::MakeTeam | Next::AgreeTeam | Next::Reviewers => "team",
            Next::AssignWriter
            | Next::ForYou
            | Next::SeatOff
            | Next::WriterGone
            | Next::Queued
            | Next::Working => "dev",
            Next::MergeLeft | Next::Done => "done",
        }
    }
}

/// What the seat that breaks the draft down does now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Breaker {
    AtWork,
    #[default]
    Idle,
    /// It waits for a place to run.
    Queued,
    Off,
}

/// What [`next_of`] judges by: read once, no words of anyone in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub talk: bool,
    pub points: bool,
    /// The last draft: its version, and whether it is confirmed.
    pub draft: Option<(i64, bool)>,
    pub items: bool,
    /// They are of an older draft than the one confirmed last, and nobody began: they are broken
    /// down again first (`dev_flow_split::outdated`).
    pub outdated: bool,
    pub breaker: Breaker,
    /// The small items of a breakdown to do whose 怎麼試 is not confirmed, in the tree's order. A
    /// tree made by hand has none: its 怎麼試 is confirmed nowhere (`not_minor`).
    pub tests_open: Vec<String>,
    pub tasks: usize,
    /// The draft was broken down: a team is made for a breakdown only.
    pub broken: bool,
    pub plan: bool,
    pub written: bool,
    /// The tasks not done, of a rulebook with a 審成果, with fewer reviewers than
    /// [`REVIEWS_NEEDED`].
    pub short: usize,
    /// What waits for the person, unless it is only seats that do not run.
    pub waiting: usize,
    /// The seats called to a task here that are stopped.
    pub stopped: usize,
    /// The tasks whose next step is their writer's, and it was put away.
    pub writer_gone: usize,
    /// This project's seats that wait for a place to run: opened, and not at work.
    pub queued: usize,
    /// A step moved (`station_now` is `dev`), or all is done.
    pub begun: bool,
    pub done: bool,
    /// The tasks that passed and were not merged into the project's folder.
    pub merge_left: usize,
}

/// The next thing and how many of it there are.
pub fn next_of(f: &Facts) -> (Next, Option<usize>) {
    if f.done && f.merge_left > 0 {
        return (Next::MergeLeft, Some(f.merge_left));
    }
    if f.done {
        return (Next::Done, None);
    }
    if !f.begun {
        // one made by hand has items and no draft: it is at its items
        match f.draft {
            None if !f.items && !f.talk => return (Next::Invite, None),
            None if !f.items && !f.points => return (Next::Talk, None),
            None if !f.items => return (Next::MakeDraft, None),
            Some((_, false)) => return (Next::ConfirmDraft, None),
            Some((_, true)) if !f.items || f.outdated => {
                let how = match f.breaker {
                    Breaker::AtWork => Next::Breaking,
                    Breaker::Idle => Next::AskBreaker,
                    Breaker::Queued => Next::BreakerQueued,
                    Breaker::Off => Next::BreakerOff,
                };
                return (how, None);
            }
            _ => {}
        }
    }
    if !f.tests_open.is_empty() {
        return (Next::ConfirmTests, Some(f.tests_open.len()));
    }
    if !f.begun && !f.written {
        // items made by hand have no team page: who writes is set on each item, one by one
        return match (f.broken, f.plan, f.waiting) {
            (true, true, _) => (Next::AgreeTeam, None),
            (true, false, _) => (Next::MakeTeam, None),
            (false, _, 0) if f.tasks > 0 => (Next::AssignWriter, Some(f.tasks)),
            (false, _, 0) => (Next::Working, None),
            (false, _, n) => (Next::ForYou, Some(n)),
        };
    }
    if f.waiting > 0 {
        return (Next::ForYou, Some(f.waiting));
    }
    if f.short > 0 {
        return (Next::Reviewers, Some(f.short));
    }
    if f.writer_gone > 0 {
        return (Next::WriterGone, Some(f.writer_gone));
    }
    if f.stopped > 0 {
        return (Next::SeatOff, Some(f.stopped));
    }
    if f.queued > 0 {
        return (Next::Queued, Some(f.queued));
    }
    (Next::Working, None)
}

/// What aibd knows of the machine and its seats, read by the route.
#[derive(Debug, Clone, Default)]
pub(crate) struct Around {
    /// (brand, why it cannot be opened to work the flow, why it cannot review).
    pub(crate) brands: Vec<(String, Option<String>, Option<&'static str>)>,
    pub(crate) queued: Vec<(String, usize)>,
    /// The seats that run now, and those of them in a turn.
    pub(crate) live: Vec<String>,
    pub(crate) busy: Vec<String>,
    pub(crate) limit: usize,
    /// Who runs and who waits, as `…/waiting` judges it (a test's: not known).
    pub(crate) places: Places,
}

impl Around {
    /// It runs, or waits for a place to: what is sent to it is read some time.
    fn up(&self, seat: &str) -> bool {
        self.live.iter().any(|s| s == seat) || self.queues(seat)
    }

    fn queues(&self, seat: &str) -> bool {
        self.queued.iter().any(|(s, _)| s == seat)
    }
}

/// `{"seat", "can", "why"}` of a seat for the notes.
fn collect_json(seat: &str, there: bool, up: bool, meta: Option<&SeatMeta>) -> Value {
    let why = match (there, up) {
        (false, _) => Some(GONE),
        // first: a read-only one could at least talk, a stopped one answers nothing
        (true, false) => Some(STOPPED),
        (true, true) => no_collect(meta),
    };
    json!({ "seat": seat, "can": why.is_none(), "why": why })
}

/// The tasks of `tasks` whose latest done passed (合回 is lit) and was not merged after it. None
/// where the project says no folder: its work is where it was made.
fn not_merged<'a>(
    db: &FlowDb,
    project: &str,
    tasks: &[&'a str],
) -> aib_store::Result<Vec<&'a str>> {
    let mut out = Vec::new();
    let Some(folder) = db.project_folder(project)? else {
        return Ok(out);
    };
    let marks = db.after_marks()?;
    for t in tasks {
        let m = crate::dev_flow_steps::merge_state(db, t, None)?;
        let Some(done) = db.latest_done(t)?.filter(|_| m.lit) else {
            continue;
        };
        let merged = |k: &AfterMarkRow| k.item == *t && k.kind == MARK_MERGED && k.at >= done.at;
        // one that worked in the project's own folder has nothing to bring
        if m.writer.as_deref() != Some(folder.owner.as_str()) && !marks.iter().any(merged) {
            out.push(*t);
        }
    }
    Ok(out)
}

/// The route's answer, or 404 and the refusals of every read of the flow.
pub(crate) fn next_answer(
    on: bool,
    opened: impl Fn() -> Opened,
    store: &Store,
    around: &Around,
    id: &str,
) -> Said {
    // the gate first, and the project: the same answers `…/waiting` gives
    let (_, wait) = waiting_answer_at(on, opened(), store, &around.places, id)?;
    let db = gate(on, opened())?;
    let Some(view) = db.split_view(id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let mut split = view_json(&view, None);
    let rows: Vec<Value> = match split["items"].take() {
        Value::Array(rows) => rows,
        _ => Vec::new(),
    };
    let by_id: HashMap<&str, &Value> = rows
        .iter()
        .filter_map(|r| r["id"].as_str().map(|i| (i, r)))
        .collect();
    // put aside itself, or under one that is
    let out = |r: &Value| {
        let mut at = Some(r);
        for _ in 0..=rows.len() {
            let Some(x) = at else { return false };
            if !x["deferred"].is_null() {
                return true;
            }
            at = x["parent"].as_str().and_then(|p| by_id.get(p).copied());
        }
        true
    };
    let to_do = |layer: &str| -> Vec<&str> {
        rows.iter()
            .filter(|r| r["layer"] == layer && !out(r))
            .filter_map(|r| r["id"].as_str())
            .collect()
    };
    let locked = |i: &&str| by_id.get(i).is_some_and(|r| r["tests_locked"] == true);
    // nothing to try is nothing to confirm
    let tried = |i: &&str| {
        by_id
            .get(i)
            .is_some_and(|r| r["how_to_test"].as_str().is_some_and(|t| !t.is_empty()))
    };
    // only what a breakdown made is confirmed; one made by hand has no such button
    let broken = view.breakdown.is_some();
    let tests_open: Vec<String> = to_do("minor")
        .into_iter()
        .filter(|i| broken && tried(i) && !locked(i))
        .map(str::to_owned)
        .collect();
    // by hand a small item with nothing under it is worked itself: it is a task too
    let layers = aib_store::flow::layers::Layers::of(&view.items, &view.broken);
    let tasks: Vec<&str> = layers
        .tasks()
        .map(|i| i.id.as_str())
        .filter(|i| by_id.get(i).is_some_and(|r| !out(r)))
        .collect();

    let named = db.named_in(id).map_err(read_failed)?;
    let of = |role: Role, item: &str| {
        named
            .iter()
            .filter(|n| n.role == role && n.item == item)
            .map(|n| n.seat.as_str())
            .collect::<Vec<_>>()
    };
    let seats = store.seats().map_err(read_failed)?;
    let metas = store.seat_metas().map_err(read_failed)?;
    let there = |s: &str| seats.iter().any(|x| x.seat_id == s && x.state != ARCHIVED);
    let meta = |s: &str| metas.iter().find(|m| m.seat_id == s);
    let mut reviewers: Vec<&str> = Vec::new();
    for n in named.iter().filter(|n| n.role == Role::Review) {
        if there(&n.seat) && !reviewers.contains(&n.seat.as_str()) {
            reviewers.push(&n.seat);
        }
    }
    let snap = db.snapshot().map_err(read_failed)?;
    let mut to_review: Vec<&str> = Vec::new();
    let mut no_writer: Vec<&str> = Vec::new();
    for t in &tasks {
        if db.done(t).map_err(read_failed)? {
            continue;
        }
        let spot = spot_of(&db, &snap, t).map_err(read_failed)?;
        if spot.reviewed {
            to_review.push(t);
        }
        // one put away while another reviews is needed again only when it is sent back
        let writes = of(Role::Write, t);
        if !writes.is_empty() && !writes.iter().any(|s| there(s)) && !waits_for_another(&spot) {
            no_writer.push(t);
        }
    }
    let short: Vec<&str> = to_review
        .into_iter()
        .filter(|t| {
            let writes = of(Role::Write, t);
            let reads = of(Role::Review, t)
                .into_iter()
                .filter(|s| there(s) && !writes.contains(s))
                .count();
            reads < REVIEWS_NEEDED
        })
        .collect();

    let done = wait["station_now"] == crate::dev_flow_board::STATION_DONE;
    let left = if done {
        not_merged(&db, id, &tasks).map_err(read_failed)?
    } else {
        Vec::new()
    };

    let talk = db.talk(id).map_err(read_failed)?;
    let drafts = db.drafts(id).map_err(read_failed)?;
    let last = drafts.last();
    let station = wait["station_now"].as_str().unwrap_or_default();
    let of_plan = view.breakdown.as_ref().map(|b| b.version);
    let plans = db.team_plans(id).map_err(read_failed)?;
    let talked = talk.is_some();
    // the breaker: the one named, else the one that keeps the notes
    let named_breaker = db.breaker(id).map_err(read_failed)?.map(|b| b.breaker);
    let breaker = named_breaker
        .or_else(|| talk.as_ref().map(|t| t.collector.clone()))
        .map(|s| s.strip_prefix("seat:").unwrap_or(&s).to_owned());
    let at_it = match &breaker {
        Some(s) if !there(s) || !around.up(s) => Breaker::Off,
        Some(s) if around.queues(s) => Breaker::Queued,
        Some(s) if around.busy.contains(s) => Breaker::AtWork,
        Some(_) => Breaker::Idle,
        None => Breaker::Off,
    };
    let collector = talk.map(|t| {
        let s = t.collector.strip_prefix("seat:").unwrap_or(&t.collector);
        collect_json(s, there(s), around.up(s), meta(s))
    });
    let queued: Vec<Value> = around
        .queued
        .iter()
        .filter(|(s, _)| named.iter().any(|n| &n.seat == s) || collector_is(&collector, s))
        .map(|(s, at)| json!({ "seat": s, "position": at }))
        .collect();
    // a seat that does not run is on 等你 too; alone there it is said by its name
    let rows_wait = wait["waiting"].as_array().map_or(&[][..], Vec::as_slice);
    let listed = rows_wait
        .iter()
        .filter(|w| w["kind"] == Idle::Stopped.as_str())
        .count();
    let no_place = rows_wait
        .iter()
        .filter(|w| w["kind"] == Idle::Queued.as_str())
        .count();
    let others = rows_wait.len() - listed - no_place;
    let stopped = called_stopped(&db, &around.places, &named, there, &tasks);
    let stopped = stopped.map_err(read_failed)?;
    let facts = Facts {
        talk: talked,
        points: !db.points(id).map_err(read_failed)?.is_empty(),
        draft: last.map(|d| (d.version, d.lock.is_some())),
        items: !rows.is_empty(),
        outdated: outdated(&db, id).map_err(read_failed)?.is_some(),
        breaker: at_it,
        tests_open,
        tasks: tasks.len(),
        broken: of_plan.is_some(),
        plan: plans.iter().any(|p| Some(p.breakdown_version) == of_plan),
        written: tasks.iter().any(|t| !of(Role::Write, t).is_empty()),
        short: short.len(),
        waiting: if others > 0 { rows_wait.len() } else { 0 },
        stopped: stopped.len(),
        writer_gone: no_writer.len(),
        queued: queued.len(),
        begun: station == crate::dev_flow_board::STATION_DEV,
        done,
        merge_left: left.len(),
    };
    let (kind, n) = next_of(&facts);
    let mut next = json!({ "kind": kind.as_str(), "station": kind.station() });
    if let Some(n) = n {
        next["n"] = json!(n);
    }
    if kind == Next::ConfirmTests {
        next["item"] = json!(facts.tests_open.first());
    }
    if kind == Next::AssignWriter {
        next["item"] = json!(tasks.first());
    }
    if kind == Next::WriterGone {
        next["item"] = json!(no_writer.first());
    }
    if kind == Next::MergeLeft {
        next["item"] = json!(left.first());
    }
    if let Some((seat, item)) = stopped.first().filter(|_| kind == Next::SeatOff) {
        next["item"] = json!(item);
        next["seat"] = json!(seat);
        next["elsewhere"] = json!(stopped_at(&db, seat, id)?);
    }
    if kind == Next::ConfirmDraft {
        next["version"] = json!(facts.draft.map(|d| d.0));
    }

    let mut collect: Vec<Value> = Vec::new();
    for s in seats.iter().filter(|s| s.state != ARCHIVED) {
        let up = around.up(&s.seat_id);
        let mut v = collect_json(&s.seat_id, true, up, meta(&s.seat_id));
        if !up {
            v["elsewhere"] = json!(stopped_at(&db, &s.seat_id, id)?);
        }
        collect.push(v);
    }
    let open: Vec<Value> = around
        .brands
        .iter()
        .map(|(b, no, _)| json!({ "brand": b, "can": no.is_none(), "why": no }))
        .collect();
    let brands: Vec<Value> = around
        .brands
        .iter()
        .map(|(b, _, no)| json!({ "brand": b, "can": no.is_none(), "why": no }))
        .collect();
    Ok((
        StatusCode::OK,
        json!({
            "project": id,
            "at": wait["at"],
            "next": next,
            "outdated": facts.outdated,
            "collect": collect,
            "collector": collector,
            "breaker": breaker.map(|s| {
                let why = if !there(&s) { Some(GONE) } else { (!around.up(&s)).then_some(STOPPED) };
                json!({ "seat": s, "can": why.is_none(), "why": why })
            }),
            "open": open,
            "review": {
                "need": REVIEWS_NEEDED,
                "seats": reviewers,
                // the second one is opened once the first is there: 同意,開始做 opens the first;
                // made by hand there is no such button, and somebody has to write first
                "can_add": !short.is_empty()
                    && (!reviewers.is_empty() || (!facts.broken && facts.written)),
                "tasks": short,
                "brands": brands,
            },
            "queued": queued,
            "limit": around.limit,
        }),
    ))
}

/// The seats named here that do not run and are called to one of `tasks` not done, each with the
/// first of them. Judged from who runs, not from the rows of `…/waiting`: those leave out a
/// project nothing moved in for a day, and here the person looks at it.
fn called_stopped(
    db: &FlowDb,
    places: &Places,
    named: &[NamedRow],
    there: impl Fn(&str) -> bool,
    tasks: &[&str],
) -> aib_store::Result<Vec<(String, String)>> {
    let seats: BTreeSet<&str> = named.iter().map(|n| n.seat.as_str()).collect();
    let mut out = Vec::new();
    for seat in seats {
        if places.idle(seat) != Some(Idle::Stopped) || !there(seat) {
            continue;
        }
        for c in db.calls_on(seat)? {
            if tasks.contains(&c.key.item.as_str()) && !db.done(&c.key.item)? {
                out.push((seat.to_owned(), c.key.item));
                break;
            }
        }
    }
    Ok(out)
}

/// The names of the other projects where `seat`, stopped, is called to a task: started, it goes
/// on with those too, and the person is told before pressing.
fn stopped_at(db: &FlowDb, seat: &str, here: &str) -> Result<Vec<String>, Refused> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in db.calls_on(seat).map_err(read_failed)? {
        let Some(item) = db.item(&c.key.item).map_err(read_failed)? else {
            continue;
        };
        if item.project == here || out.iter().any(|(id, _)| *id == item.project) {
            continue;
        }
        if let Some(p) = db.project(&item.project).map_err(read_failed)? {
            out.push((p.id, p.name));
        }
    }
    Ok(out.into_iter().map(|(_, name)| name).collect())
}

fn collector_is(c: &Option<Value>, seat: &str) -> bool {
    c.as_ref().is_some_and(|c| c["seat"] == seat)
}

/// Why a seat of `brand` that works the flow cannot be opened here now; none: it can.
fn no_open(
    brand: &str,
    fence: Option<&'static str>,
    policy: &crate::config::SessionPolicy,
) -> Option<String> {
    if !aib_seatopen::pipe_modes(brand).contains(&"work") {
        return Some(crate::dev_flow_brand::READ_ONLY_HERE.to_owned());
    }
    if !crate::dev_flow_brand::has_flow_tool(brand) {
        return Some(crate::dev_flow_brand::NO_FLOW_TOOL.to_owned());
    }
    // with no sandbox it is opened, does not come up, and is left there dead (丁線 12-23)
    if let Some(why) = fence {
        return Some(why.to_owned());
    }
    // the same switch seat_open refuses by: said before it is pressed, never turned on here
    if !crate::seat_input::dgrs_input_on() && !crate::preview::is_preview() {
        return Some(WORK_OFF.to_owned());
    }
    if let Err(why) = crate::workspace::brand_ready(brand, policy) {
        return Some(why.to_owned());
    }
    (!crate::workspace::login_now(brand)).then(|| "not_logged_in".to_owned())
}

/// `GET /api/v1/dev-flow/projects/{id}/next`.
pub async fn next(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let (store, policy) = (st.store.clone(), st.policy());
    let (queued, limit) = (st.sessions.queued_seats(), st.sessions.max_running());
    let live = st.sessions.live_seats();
    let places = Places::now(&st.sessions);
    let turns = live.iter().filter(|s| st.sessions.in_turn(s));
    let busy: Vec<String> = turns.cloned().collect();
    let read = move || {
        let on = plugin_on();
        // the plugin off: no program is looked at
        let fence = on.then(crate::dev_flow_try::no_fence).flatten();
        let brands = aib_seatopen::AIB2_BRANDS.iter().filter(|_| on);
        let around = Around {
            brands: brands
                .map(|b| {
                    let has = crate::dev_flow_brand::has_now(b, &policy);
                    let review = no_review(b, has).or(fence);
                    ((*b).to_owned(), no_open(b, fence, &policy), review)
                })
                .collect(),
            queued,
            live,
            busy,
            limit,
            places,
        };
        next_answer(on, opened, &store, &around, &id)
    };
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(f: &Facts) -> (&'static str, Option<usize>) {
        let (k, n) = next_of(f);
        (k.as_str(), n)
    }

    /// The way through, from nothing to done: each thing is asked for once the one before is there.
    #[test]
    fn the_next_thing_goes_from_nothing_to_done() {
        let mut f = Facts::default();
        assert_eq!(kind(&f), ("invite", None), "reason: nothing_yet");
        f.talk = true;
        assert_eq!(kind(&f), ("talk", None), "reason: nothing_agreed");
        f.points = true;
        assert_eq!(kind(&f), ("make_draft", None), "reason: no_draft");
        f.draft = Some((1, false));
        assert_eq!(kind(&f), ("confirm_draft", None), "reason: draft_open");
        f.draft = Some((1, true));
        assert_eq!(kind(&f), ("ask_breaker", None), "reason: said_to_be_at_it");
        f.breaker = Breaker::Off;
        assert_eq!(kind(&f), ("breaker_off", None), "reason: off_said_as_at_it");
        f.breaker = Breaker::Queued;
        assert_eq!(kind(&f), ("breaker_queued", None), "reason: asked_twice");
        f.breaker = Breaker::AtWork;
        assert_eq!(kind(&f), ("breaking", None), "reason: no_items");
        f.items = true;
        f.tasks = 2;
        f.tests_open = vec!["a".to_owned(), "b".to_owned()];
        f.short = 2;
        assert_eq!(
            kind(&f),
            ("confirm_tests", Some(2)),
            "reason: how_to_test_easily_missed"
        );
        f.tests_open.clear();
        f.broken = true;
        assert_eq!(kind(&f), ("make_team", None), "reason: no_team");
        f.plan = true;
        assert_eq!(kind(&f), ("agree_team", None), "reason: nobody_writes");
        f.written = true;
        assert_eq!(
            kind(&f),
            ("reviewers", Some(2)),
            "reason: one_reviewer_is_not_two"
        );
        f.waiting = 1;
        assert_eq!(
            kind(&f),
            ("for_you", Some(1)),
            "reason: hidden_by_reviewers"
        );
        f.waiting = 0;
        f.short = 0;
        f.begun = true;
        assert_eq!(kind(&f), ("working", None), "reason: nothing_for_you");
        f.queued = 1;
        assert_eq!(
            kind(&f),
            ("queued", Some(1)),
            "reason: queued_said_as_at_it"
        );
        f.waiting = 3;
        assert_eq!(kind(&f), ("for_you", Some(3)), "reason: things_wait");
        f.done = true;
        assert_eq!(kind(&f), ("done", None), "reason: done");
        // accepted before it was merged: no list asks for the merge any more
        f.merge_left = 1;
        assert_eq!(
            kind(&f),
            ("merge_left", Some(1)),
            "reason: work_left_in_its_writers_copy"
        );
    }

    /// A project made by hand has items and no talk: who writes is asked for on the items.
    #[test]
    fn a_project_made_by_hand_is_at_its_items() {
        let f = Facts {
            items: true,
            tasks: 1,
            waiting: 1,
            ..Facts::default()
        };
        assert_eq!(
            kind(&f),
            ("for_you", Some(1)),
            "reason: sent_to_the_talk_or_an_empty_team_page"
        );
        let f = Facts { waiting: 0, ..f };
        assert_eq!(
            kind(&f),
            ("assign_writer", Some(1)),
            "reason: nobody_writes_said_as_at_it"
        );
    }

    /// A draft made while the work goes on does not take the person off the work.
    #[test]
    fn a_later_draft_does_not_stop_the_work() {
        let f = Facts {
            talk: true,
            draft: Some((2, false)),
            items: true,
            begun: true,
            written: true,
            waiting: 1,
            ..Facts::default()
        };
        assert_eq!(
            kind(&f),
            ("for_you", Some(1)),
            "reason: work_left_for_a_draft"
        );
    }

    #[test]
    fn a_seat_that_cannot_collect_keeps_no_notes() {
        let seat = |provider: &str, mode: Option<&str>| SeatMeta {
            seat_id: "seat_a".to_owned(),
            provider: provider.to_owned(),
            role: None,
            cwd: String::new(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: String::new(),
            mode: mode.map(str::to_owned),
            axis_id: None,
            cabin: None,
        };
        for m in [Some("safe"), Some("host"), None] {
            let got = collect_json("seat_a", true, true, Some(&seat("claude", m)));
            assert_eq!(got["why"], CANNOT_NOTE, "reason: {m:?}");
        }
        let work = seat("claude", Some("work"));
        let got = collect_json("seat_a", true, true, Some(&work));
        assert_eq!(got["can"], true, "reason: it_can");
        // a brand with no tool of the flow, whatever its mode
        let got = collect_json("seat_a", true, true, Some(&seat("grok", Some("work"))));
        assert_eq!(got["why"], CANNOT_NOTE, "reason: no_tool");
        let got = collect_json("seat_a", true, true, None);
        assert_eq!(got["can"], false, "reason: not_known_said_as_can");
        let gone = collect_json("seat_a", false, false, Some(&work));
        assert_eq!(gone["why"], GONE, "reason: gone_not_said");
        let off = collect_json("seat_a", true, false, Some(&work));
        assert_eq!(off["why"], STOPPED, "reason: stopped_said_as_open");
    }

    /// The plugin off: nothing of the project is said, not even that there is one.
    #[test]
    fn nothing_is_said_with_the_plugin_off() {
        let dir = tempfile::tempdir().expect("dir");
        let store = Store::open(&dir.path().join("aibd.db")).expect("store");
        let unread = || Err("not opened".to_owned());
        let off = next_answer(false, unread, &store, &Around::default(), "dfp_x");
        let off = off.expect_err("reason: read_with_the_plugin_off");
        assert_eq!(off.code, crate::account_relay::PLUGIN_OFF);
        let on = next_answer(true, unread, &store, &Around::default(), "dfp_x");
        let on = on.expect_err("reason: not_opened_said_as_read");
        assert_ne!(on.code, crate::account_relay::PLUGIN_OFF);
    }
}
