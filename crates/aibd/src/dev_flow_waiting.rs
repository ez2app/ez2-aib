//! What of a project waits for the person, each thing once (FLOW 3.3.5 做法 r3 M2, r3a, r3b;
//! aeb5c, 18992): [`of_project`] is the one answer the board counts and
//! `GET /api/v1/dev-flow/projects/{id}/waiting` lists.
//!
//! Where each kind is read, and nowhere else:
//!
//! | kind | from |
//! |---|---|
//! | `accept`, `guard` | the step a running item stands at |
//! | `agree` | a proposal estimated and not taken |
//! | [`aib_store::flow::WAIT_KINDS`] | a row of `waits`, open; of another kind `of_a_later_aib` |
//! | [`Why`]'s words | [`Project::for_person`], the judgement the seats are called by |
//! | `assign_tester` | [`Project::testers_missing`]: one a small item, with its `tasks` |
//! | `space` | an item's last resource mark, of the cell it is in, once the person alone looks |
//! | `custom_proposal` | a cell proposed by a seat: in the one project [`home`] says |
//! | `not_told` | a call whose letter did not go ([`FlowDb::calls_untold`]): with `seat` and `why` |
//! | `no_place`, `not_running` | a seat called to a task here that does not run ([`Idle`]): one a seat |
//! | `how_to_test` | the small items whose 怎麼試 is not confirmed: one a project, with its `tasks` |
//! | `draft` | the last one not confirmed, made after the first step or with none taken |
//! | `summary` | the last one not begun with, no step taken at all |
//!
//! **No folder and no git is read**: which folder a seat's copy came off is what aibd wrote when it
//! opened the seat. Work of a seat it wrote too little of, or whose copy is gone, is listed as
//! `merge` though it may never be: the item's own card, which reads the folder, is right. A
//! cleanup list is none of these: the person asks for it and answers it in one go. A breakdown is
//! none either: the work goes on without a press on it; its 怎麼試 is, for the AIs may change it
//! until the person confirms it. What cannot be read is the kind's name, never 0 (R25).

use crate::dev_flow_board::{Row, STATE_CANCELLED, STATE_RUNNING};
use crate::dev_flow_folder::Not;
use crate::dev_flow_now::{Folders, NoTester, Project, Why};
use crate::dev_flow_rulebook::names_cell;
use crate::dev_flow_seats::{Idle, Places};
use crate::dev_flow_steps::CLAIM;
use aib_store::flow::layers::Layers;
use aib_store::flow::{FlowDb, ItemRow, ProjectRow, Snapshot, TicketKind, TicketRow};
use aib_store::flow::{ProposalRow, StepRow, MARK_ASKED};
use aib_store::{Store, StoreError};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) const ACCEPT: &str = "accept";
pub(crate) const AGREE: &str = "agree";
pub(crate) const GUARD: &str = "guard";
const SPACE: &str = "space";
const CUSTOM: &str = "custom_proposal";
const NOT_TOLD: &str = "not_told";
const IDLE: &str = "not_running";
const DRAFT: &str = "draft";
const HOW_TO_TEST: &str = "how_to_test";
const SUMMARY: &str = "summary";
/// What [`Unread`] names when a table of several kinds is not read.
const WAITS: &str = "waits";
const WORK: &str = "work";

/// The page's stations a thing is done at (3.3.5 r1), and one a project may stand at.
const AT_TALK: &str = "talk";
const AT_DRAFT: &str = "draft";
const AT_SPLIT: &str = "split";
const AT_TEAM: &str = "team";
const AT_DEV: &str = crate::dev_flow_board::STATION_DEV;
/// 流程規章: no station of the line, the button beside it.
const AT_RULES: &str = "rules";

/// One thing the person is to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) kind: &'static str,
    station: &'static str,
    item: Option<String>,
    /// The row it is answered by: a wait's, a proposal's, a draft's, a summary's id.
    id: Option<String>,
    since: Option<String>,
    more: Option<More>,
}

/// What a kind says besides.
#[derive(Debug, Clone, PartialEq, Eq)]
enum More {
    /// The tasks with no seat to test them (`assign_tester`).
    Tester(NoTester),
    /// The seat that was not told of its task, and why (`not_told`).
    Untold { seat: String, why: &'static str },
    /// The seat that does not begin (`no_place`, `not_running`).
    Idle { seat: String },
    /// The small items to confirm (`how_to_test`).
    Unsure(Vec<String>),
}

impl Waiting {
    fn json(&self) -> Value {
        let mut v = json!({
            "kind": self.kind,
            "station": self.station,
            "item": self.item,
            "id": self.id,
            "since": self.since,
        });
        match &self.more {
            None => {}
            Some(More::Tester(n)) => {
                v["tasks"] = json!(n.tasks);
                v["cell"] = json!(n.cell);
                v["holds_writer"] = json!(n.holds_writer);
            }
            Some(More::Untold { seat, why }) => {
                v["seat"] = json!(seat);
                v["why"] = json!(why);
            }
            Some(More::Idle { seat }) => v["seat"] = json!(seat),
            Some(More::Unsure(items)) => v["tasks"] = json!(items),
        }
        v
    }
}

/// The kind that was not read.
#[derive(Debug)]
pub(crate) struct Unread {
    pub(crate) kind: &'static str,
    error: StoreError,
}

impl Unread {
    pub(crate) fn log(&self) {
        tracing::warn!(error = %self.error, kind = self.kind, "dev-flow: what waits not read");
    }
}

fn unread(kind: &'static str) -> impl Fn(StoreError) -> Unread {
    move |error| Unread { kind, error }
}

/// How many of each kind: the three the board always had, 0 too, and each other one there is.
pub(crate) fn counts(all: &[Waiting]) -> Value {
    let always = [ACCEPT, AGREE, GUARD].map(|k| (k.to_owned(), json!(0)));
    let mut out: Map<String, Value> = always.into_iter().collect();
    for k in all.iter().map(|w| w.kind) {
        let n = out.get(k).and_then(Value::as_u64).unwrap_or(0);
        out.insert(k.to_owned(), json!(n + 1));
    }
    Value::Object(out)
}

/// `{"waiting", "n", "total"}`: the list and how many each station has.
pub(crate) fn list_json(all: &[Waiting]) -> Value {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    for w in all {
        *n.entry(w.station).or_default() += 1;
    }
    let rows: Vec<Value> = all.iter().map(Waiting::json).collect();
    json!({ "waiting": rows, "n": n, "total": all.len() })
}

/// What several projects' lists share: the file as it is now, and which seat's folder each copy
/// came off.
pub(crate) struct Reads<'a> {
    pub(crate) db: &'a FlowDb,
    pub(crate) store: &'a Store,
    places: Places,
    snap: Snapshot,
    copies: RefCell<HashMap<String, Result<String, Not>>>,
    /// [`home`] of each seat asked for.
    homes: RefCell<HashMap<String, Option<String>>>,
}

impl<'a> Reads<'a> {
    pub(crate) fn new(
        db: &'a FlowDb,
        store: &'a Store,
        places: &Places,
    ) -> aib_store::Result<Reads<'a>> {
        Ok(Reads {
            db,
            store,
            places: places.clone(),
            snap: db.snapshot()?,
            copies: RefCell::default(),
            homes: RefCell::default(),
        })
    }

    fn came_off(&self, seat: &str) -> aib_store::Result<Result<String, Not>> {
        if let Some(of) = self.copies.borrow().get(seat) {
            return Ok(of.clone());
        }
        let of = crate::dev_flow_folder::source_read(self.store, seat)?;
        let mut kept = self.copies.borrow_mut();
        kept.insert(seat.to_owned(), of.clone());
        Ok(of)
    }
}

/// Everything of `p` that waits for the person, the items in the order of `rows`.
pub(crate) fn of_project(
    r: &Reads<'_>,
    p: &ProjectRow,
    rows: &[Row<'_>],
) -> Result<Vec<Waiting>, Unread> {
    let db = r.db;
    let mut out = Vec::new();
    let one = |kind, station, item: &str, since: Option<String>| Waiting {
        kind,
        station,
        item: Some(item.to_owned()),
        id: None,
        since,
        more: None,
    };
    // after what is to be merged: pressed in the list's order, nothing is accepted and left behind
    let mut accepts = Vec::new();
    for i in rows.iter().filter(|r| r.state == STATE_RUNNING) {
        let item = i.item;
        let Some(step) = db.last_step(&item.id).map_err(unread(ACCEPT))? else {
            continue;
        };
        // 2.4.6: at the 問你 and waiting for its tester, its yes is asked when its turn comes
        let queued = db.tester_wait(&item.id).map_err(unread(GUARD))?.is_some();
        if !queued && awaits_yes(db, &step).map_err(unread(GUARD))? {
            out.push(one(GUARD, AT_DEV, &item.id, Some(step.at.clone())));
        }
        if awaits_acceptance(r, item, &step).map_err(unread(ACCEPT))? {
            accepts.push(one(ACCEPT, AT_DEV, &item.id, Some(step.at)));
        }
    }
    for q in to_agree(db, p, rows).map_err(unread(AGREE))? {
        out.push(Waiting {
            id: Some(q.id),
            ..one(AGREE, AT_DEV, &q.parent, Some(q.at))
        });
    }
    // one under an item put aside is answered by nobody now
    let state = |id: &str| rows.iter().find(|r| r.item.id == id).map(|r| r.state);
    let waits = db.waits_of(&p.id).map_err(unread(WAITS))?;
    for w in waits.into_iter().filter(|w| w.open()).map(|w| w.wait) {
        let of = w.item.as_deref().map(state);
        if of.is_some_and(|s| s.is_none_or(|s| s == STATE_CANCELLED)) {
            continue;
        }
        let mut kinds = aib_store::flow::WAIT_KINDS.into_iter();
        let kind = kinds.find(|k| *k == w.kind);
        out.push(Waiting {
            kind: kind.unwrap_or(Why::Later.as_str()),
            station: AT_DEV,
            item: w.item,
            id: Some(w.id),
            since: Some(w.made_at),
            more: None,
        });
    }
    let InWork { work, no_tester } = in_the_work(r, p).map_err(unread(WORK))?;
    for (why, item) in work {
        let step = db.last_step(&item).map_err(unread(WORK))?;
        out.push(one(why.as_str(), AT_DEV, &item, step.map(|s| s.at)));
    }
    out.extend(accepts);
    for n in no_tester {
        out.push(Waiting {
            more: Some(More::Tester(n.clone())),
            ..one(Why::Tester.as_str(), AT_DEV, &n.unit, None)
        });
    }
    for i in rows.iter().filter(|r| r.task && r.state == STATE_RUNNING) {
        let mark = db.last_mark(&i.item.id).map_err(unread(SPACE))?;
        let Some(m) = mark.filter(|m| m.state == MARK_ASKED) else {
            continue;
        };
        // of a cell it left it is no more: the rule the seats are called by
        let step = db.last_step(&i.item.id).map_err(unread(SPACE))?;
        if step.map_or(CLAIM.to_owned(), |s| s.to_cell) == m.from_cell {
            out.push(one(SPACE, AT_DEV, &i.item.id, Some(m.at)));
        }
    }
    let mut said = std::collections::BTreeSet::new();
    for (c, why) in db.calls_untold().map_err(unread(NOT_TOLD))? {
        let runs = state(&c.key.item) == Some(STATE_RUNNING);
        if runs {
            let seat = c.seat;
            said.insert(seat.clone());
            out.push(Waiting {
                id: Some(c.id),
                more: Some(More::Untold { seat, why }),
                ..one(NOT_TOLD, AT_DEV, &c.key.item, Some(c.at))
            });
        }
    }
    let runs = |id: &str| state(id) == Some(STATE_RUNNING);
    for (seat, idle) in not_begun(r, p).map_err(unread(IDLE))? {
        // one not told is on the list already, with what to press
        if said.contains(&seat) {
            continue;
        }
        let calls = db.calls_on(&seat).map_err(unread(IDLE))?;
        // one row a seat, of the first task here it is called to; one put away waits for another
        let Some(c) = calls.into_iter().find(|c| runs(&c.key.item)) else {
            continue;
        };
        // a project nothing moves in any more is not brought back by its stopped seats: a start of
        // AIB leaves them all stopped. Their own rows of `…/seats` say it still
        let moved = db.project_moved_at(&c.key.item).map_err(unread(IDLE))?;
        let old = |at: &str| crate::dev_flow_desk::old(Some(at), &r.places.now);
        if !old(&c.at) || !old(moved.as_deref().unwrap_or(&c.at)) {
            out.push(Waiting {
                id: Some(seat.clone()),
                more: Some(More::Idle { seat }),
                ..one(idle.as_str(), AT_DEV, &c.key.item, Some(c.at))
            });
        }
    }
    let ours: HashSet<&str> = rows.iter().map(|r| r.item.id.as_str()).collect();
    for q in db.proposals_open().map_err(unread(CUSTOM))? {
        let of = home(r, &q.seat).map_err(unread(CUSTOM))?;
        if of.is_some_and(|i| ours.contains(i.as_str())) {
            out.push(Waiting {
                kind: CUSTOM,
                station: AT_RULES,
                item: None,
                id: Some(q.id),
                since: Some(q.at),
                more: None,
            });
        }
    }
    out.extend(to_confirm(r, p, rows)?);
    out.extend(before_the_work(db, p)?);
    Ok(out)
}

/// The small items still going whose 怎麼試 is not confirmed: one row, however many. Work begun and
/// nothing moved for a day, it is no news.
fn to_confirm(r: &Reads<'_>, p: &ProjectRow, rows: &[Row<'_>]) -> Result<Option<Waiting>, Unread> {
    let of = unread(HOW_TO_TEST);
    let Some(v) = r.db.split_view(&p.id).map_err(&of)? else {
        return Ok(None);
    };
    let going = |id: &&str| {
        let row = rows.iter().find(|r| r.item.id == *id);
        row.is_some_and(|r| r.state == STATE_RUNNING)
    };
    let left = crate::dev_flow_split::tests_unconfirmed(&v);
    let left: Vec<String> = left.into_iter().filter(going).map(str::to_owned).collect();
    let (Some(first), Some(b)) = (left.first(), v.breakdown.as_ref()) else {
        return Ok(None);
    };
    let moved = r.db.project_moved_at(first).map_err(&of)?;
    let old = |at: &str| crate::dev_flow_desk::old(Some(at), &r.places.now);
    if r.places.read() && v.started && moved.as_deref().is_none_or(old) && old(&b.at) {
        return Ok(None);
    }
    Ok(Some(Waiting {
        kind: HOW_TO_TEST,
        station: AT_SPLIT,
        item: Some(first.clone()),
        id: Some(b.id.clone()),
        since: Some(b.at.clone()),
        more: Some(More::Unsure(left)),
    }))
}

/// The seats named in `p` now that are open and do not run, each with why, in their order.
fn not_begun(r: &Reads<'_>, p: &ProjectRow) -> aib_store::Result<Vec<(String, Idle)>> {
    let named = r.db.named_in(&p.id)?;
    let seats: std::collections::BTreeSet<String> = named.into_iter().map(|n| n.seat).collect();
    let mut out = Vec::new();
    for seat in seats {
        let Some(idle) = r.places.idle(&seat) else {
            continue;
        };
        if !crate::dev_flow_steps::archived(r.store, &seat) {
            out.push((seat, idle));
        }
    }
    Ok(out)
}

/// The item a seat's proposal is listed with, so that it waits in one project alone: of those it
/// is named on in the projects' trees as they are now, one still running before one accepted, one
/// put aside last of all (18992 on b21db0038 L1); of these the one that moved last, with none
/// moved the one it was named on last.
fn home(r: &Reads<'_>, seat: &str) -> aib_store::Result<Option<String>> {
    if let Some(of) = r.homes.borrow().get(seat) {
        return Ok(of.clone());
    }
    let named = r.db.items_named(seat)?;
    let mut trees = HashMap::new();
    let mut best = None;
    for (n, id) in named.iter().enumerate() {
        let Some(of) = r.snap.items.iter().find(|i| i.id == *id) else {
            continue;
        };
        let t = match trees.entry(of.project.clone()) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(r.db.tree(&of.project)?),
        };
        let Some(t) = t else { continue };
        // of an older breakdown: in no project's list
        let Some(i) = t.items.iter().find(|i| i.id == *id) else {
            continue;
        };
        let going = if Layers::of(&t.items, &t.broken).out(i, &r.snap.aside) {
            0
        } else if r.db.done(id)? {
            1
        } else {
            2
        };
        let moved = r.snap.moves.iter().rposition(|m| m.item == *id);
        best = best.max(Some((going, moved, n)));
    }
    let home = best.and_then(|(_, _, n)| named.get(n).cloned());
    let mut kept = r.homes.borrow_mut();
    kept.insert(seat.to_owned(), home.clone());
    Ok(home)
}

/// The last draft while it is not confirmed, unless the work was begun without it, and the last
/// summary while nobody began with it and no work is begun.
fn before_the_work(db: &FlowDb, p: &ProjectRow) -> Result<Vec<Waiting>, Unread> {
    let mut out = Vec::new();
    let mut add = |kind, station, id, since| {
        out.push(Waiting {
            kind,
            station,
            item: None,
            id: Some(id),
            since: Some(since),
            more: None,
        });
    };
    let last = db.drafts(&p.id).map_err(unread(DRAFT))?.pop();
    // the first step, not the last: one made since the work began is not yet seen (aeb5c L1)
    let begun = db.first_step_at(&p.id).map_err(unread(DRAFT))?;
    let passed = |at: &str| begun.as_deref().is_some_and(|b| b > at);
    if let Some(d) = last.filter(|d| d.lock.is_none() && !passed(&d.made_at)) {
        add(DRAFT, AT_DRAFT, d.id, d.made_at);
    }
    let Some(mut v) = db.summary_view(&p.id).map_err(unread(SUMMARY))? else {
        return Ok(out);
    };
    if let Some(s) = v.summaries.pop() {
        // work begun without the press is begun all the same
        if begun.is_none() && v.goes.iter().all(|g| g.summary != s.id) {
            add(SUMMARY, AT_TEAM, s.id, s.at);
        }
    }
    Ok(out)
}

/// The station the page stops at when a project not begun is opened (3.3.5 r1, r3a): the talk, its
/// draft until it is confirmed, the breakdown until there is something to do, then the team.
/// `items`: whether it has any. One made by hand with no draft is at its items.
pub(crate) fn before_dev(
    db: &FlowDb,
    p: &ProjectRow,
    items: bool,
) -> aib_store::Result<&'static str> {
    let last = db.drafts(&p.id)?.pop();
    Ok(match last {
        None if items => AT_SPLIT,
        None => AT_TALK,
        Some(d) if d.lock.is_none() => AT_DRAFT,
        Some(_) if items => AT_TEAM,
        Some(_) => AT_SPLIT,
    })
}

/// The stations before 開發 `project` has been through, in their order: the page marks these done
/// and no other, on the board as in the project.
pub(crate) fn walked(db: &FlowDb, project: &str) -> aib_store::Result<Vec<&'static str>> {
    let w = db.walked(project)?;
    let all = [
        (w.talk, AT_TALK),
        (w.draft, AT_DRAFT),
        (w.split, AT_SPLIT),
        (w.team, AT_TEAM),
    ];
    Ok(all.into_iter().filter(|a| a.0).map(|a| a.1).collect())
}

/// What the work of a project waits for the person with.
#[derive(Default)]
struct InWork {
    /// [`Project::for_person`].
    work: Vec<(Why, String)>,
    /// [`Project::testers_missing`].
    no_tester: Vec<NoTester>,
}

/// [`InWork`] of `p`, of one reading.
fn in_the_work(r: &Reads<'_>, p: &ProjectRow) -> aib_store::Result<InWork> {
    let Some(mut read) = Project::read(r.db, &r.snap, &p.id)? else {
        return Ok(InWork::default());
    };
    let mut gone: HashSet<String> = r.db.testers_now()?.into_iter().collect();
    gone.retain(|s| crate::dev_flow_steps::archived(r.store, s));
    read.with_folders(&Folders {
        gone,
        ..Folders::default()
    });
    Ok(InWork {
        work: read.for_person(&|seat| r.came_off(seat))?,
        no_tester: read.testers_missing()?,
    })
}

/// The proposals estimated and not taken. One under an item put aside, or of an older breakdown,
/// can be accepted by nobody now.
fn to_agree(db: &FlowDb, p: &ProjectRow, rows: &[Row<'_>]) -> aib_store::Result<Vec<ProposalRow>> {
    let running = rows.iter().filter(|r| r.state == STATE_RUNNING);
    let running: HashSet<&str> = running.map(|r| r.item.id.as_str()).collect();
    let mut all = db.proposals_of(&p.id)?;
    all.retain(|q| running.contains(q.parent.as_str()) && q.accepted.is_none() && q.estimated());
    Ok(all)
}

/// Whether the person is waited for to accept `item` (等驗收), which stands at `step`: in
/// `lookback` with its reviews in (合回 lit; a task that only waits there for its siblings to hand
/// in is not yet; in a rulebook with no 審成果, once they all have), its latest done ticket with no
/// verdict after it; and once the act takes it (`dev_flow_api::not_waiting`). A 你審 cell's
/// verdict names its `cell` and is not the 驗收 (afb95 2.2 L1, the rule
/// `dev_flow_rulebook::accepted` reads).
fn awaits_acceptance(r: &Reads<'_>, item: &ItemRow, step: &StepRow) -> aib_store::Result<bool> {
    let db = r.db;
    if step.to_cell != crate::dev_flow_steps::LOOKBACK {
        return Ok(false);
    }
    let review = crate::dev_flow_steps::review_view(db, &item.id)?;
    let lit = review["lit"] == json!(true);
    if !lit && !crate::dev_flow_steps::walked_unreviewed(db, &r.snap, &item.id)? {
        return Ok(false);
    }
    let tickets = db.tickets_of(&item.id)?;
    let done = TicketKind::Done.as_str();
    let Some(last_done) = tickets.iter().rposition(|t| t.kind == done) else {
        return Ok(false);
    };
    let verdict = TicketKind::Verdict.as_str();
    let accepting = |t: &TicketRow| t.kind == verdict && !names_cell(&t.body);
    if tickets[last_done..].iter().any(accepting) {
        return Ok(false);
    }
    // not yet while a review of another task of its small item is out: the act refuses it
    let gate = crate::dev_flow_steps::MINOR_ACCEPT;
    Ok(crate::dev_flow_api::not_waiting(db, item, gate, false)?.is_none())
}

/// Whether an item at `step` waits at the 問你 before the person's own cell (2.4.4 §2A): the step
/// entered one, in the version it was taken under.
fn awaits_yes(db: &FlowDb, step: &StepRow) -> aib_store::Result<bool> {
    let cells = db
        .rulebook_version(&step.ruleset, Some(step.ruleset_version))?
        .and_then(|v| aib_store::flow::cells_of_json(&v.cells_json))
        .unwrap_or_default();
    let at = cells.iter().position(|c| c.key == step.to_cell);
    Ok(at.is_some_and(|i| aib_store::flow::custom::guarded_at(&cells, i).is_some()))
}
