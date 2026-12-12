//! AI Dev Flow 2.4.5 B 誰該動就叫誰 (做法 r5; 18992 r2c/r3/r4b, aeb5c r3/r4, afb95 r3): what a
//! seat is to do now, judged from the flow's file alone ([`judge`]); nothing is written here.
//!
//! - **The seat that writes** is called to one thing at a time, over every project ([`pick`]):
//!   1. a task it works and has not handed in (寫程式, an own cell before it, or a done to hand
//!      in again because a reviewer found the work changed), the one it reached first;
//!   2. a task sent back, the one sent back first;
//!   3. its 自查, an own cell after the hand-in, its 回頭看, the one it reached first;
//!   4. nothing, while a task not handed in waits for somebody else;
//!   5. a task to claim, in the tree's order, once what it needs is walked ([`Project::unmet`]).
//!
//!   In 2 and 5 the one it is called to now stays while it can still be handed in, so naming
//!   twenty tasks one by one calls it once.
//! - **The seat that reviews** is called to every ticket that waits for it ([`reviews`]).
//! - What can be handed in is what [`crate::dev_flow_steps`] takes: the same cells, the same
//!   上一個走完 rule. Letters not closed and the writer's repository are not read here.
//! - 「要先有 X」 (18992): every task under X not put aside stands in 回頭看 now; X has a task to
//!   do; what another seat wrote is merged since it was handed in last. A task not called because
//!   of it can still be claimed: the claim is not held to it.

use crate::dev_flow_rulebook as rb;
use crate::dev_flow_steps::{
    merge_state, spot_of, writer_of_done, Spot, CLAIM, CODE, LOOKBACK, PLAN, REVIEW, REVIEW_PLAN,
    REVIEW_SELF,
};
use crate::dev_flow_summary::TreeNow;
use aib_store::flow::calls::CallKey;
use aib_store::flow::custom::KIND_CUSTOM;
use aib_store::flow::{
    needs_round, AfterMarkRow, FlowDb, ItemRow, Role, Snapshot, SplitView, TicketKind, WaitView,
    LEVEL_TASK, MARK_ASKED, MARK_MERGED, MARK_WAITING,
};
use std::collections::{BTreeMap, HashSet};

/// The `do`s of the tool a call names ([`crate::dev_flow_tool::DOS`]).
pub const DO_CLAIM: &str = crate::dev_flow_tool::CLAIM;
pub const DO_DONE: &str = crate::dev_flow_tool::DONE;
pub const DO_REVIEW: &str = crate::dev_flow_tool::REVIEW;
pub const DO_LOOKBACK: &str = "lookback";
pub const DO_REPORT: &str = "cell_report";

/// What a seat with nothing to do waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Waits {
    /// Nothing of it is open.
    Nothing,
    /// What its next task needs is not walked yet.
    Needs,
    /// Another seat's review.
    Review,
    /// Room on the disk.
    Space,
    /// The person.
    Person,
}

impl Waits {
    pub fn as_str(self) -> &'static str {
        match self {
            Waits::Nothing => "nothing",
            Waits::Needs => "needs",
            Waits::Review => "review",
            Waits::Space => "space",
            Waits::Person => "person",
        }
    }
}

/// What a task asks of the seat that writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Not claimed: the claim, once what it needs is walked (`unmet`: what it waits for).
    Claim { unmet: Option<Waits> },
    /// Worked and not handed in (1).
    Own(&'static str, Option<String>),
    /// Sent back (2).
    Back(&'static str),
    /// After the hand-in (3).
    After(&'static str, Option<String>),
    /// Somebody else is to do something; `before` the task is not handed in (4).
    Held { waits: Waits, before: bool },
    /// Nothing more.
    Rest,
}

/// A task the seat writes, as [`pick`] reads it. Given in the order of the projects and of each
/// one's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mine {
    pub item: String,
    pub project: String,
    /// Its last step (none: not claimed) and that step's place among all.
    pub step: Option<String>,
    pub moved: usize,
    pub ask: Ask,
    /// In 寫程式 or in the person's own cell: no other task of the project is claimed (the claim's
    /// own rule, whatever else the task waits for).
    pub in_code: bool,
    /// Sent back to 寫做法: no new task of the project is claimed.
    pub in_plan: bool,
}

impl Mine {
    fn key(&self, act: &str, about: Option<&String>) -> CallKey {
        CallKey {
            item: self.item.clone(),
            act: act.to_owned(),
            about: about.cloned(),
            step: self.step.clone(),
        }
    }
}

/// What the writer is called to: one call or none, and then what it waits for.
pub fn pick(mine: &[Mine], on: &[CallKey]) -> Result<CallKey, Waits> {
    let first = |keys: Vec<(usize, CallKey)>| keys.into_iter().min_by_key(|(m, _)| *m);
    let own = mine.iter().filter_map(|m| match &m.ask {
        Ask::Own(act, about) => Some((m.moved, m.key(act, about.as_ref()))),
        _ => None,
    });
    if let Some((_, k)) = first(own.collect()) {
        return Ok(k);
    }
    let other = |m: &Mine, held: fn(&Mine) -> bool| {
        mine.iter()
            .any(|o| o.item != m.item && o.project == m.project && held(o))
    };
    let back = mine.iter().filter_map(|m| match m.ask {
        Ask::Back(act) if act != DO_CLAIM || !other(m, |o| o.in_code) => {
            Some((m.moved, m.key(act, None)))
        }
        _ => None,
    });
    let back: Vec<(usize, CallKey)> = back.collect();
    if let Some((_, k)) = back.iter().find(|(_, k)| on.contains(k)) {
        return Ok(k.clone());
    }
    if let Some((_, k)) = first(back) {
        return Ok(k);
    }
    let after = mine.iter().filter_map(|m| match &m.ask {
        Ask::After(act, about) => Some((m.moved, m.key(act, about.as_ref()))),
        _ => None,
    });
    if let Some((_, k)) = first(after.collect()) {
        return Ok(k);
    }
    let held = |early: bool| {
        mine.iter().find_map(|m| match m.ask {
            Ask::Held { waits, before } if before || !early => Some(waits),
            _ => None,
        })
    };
    if let Some(w) = held(true) {
        return Err(w);
    }
    let new = |m: &&Mine| matches!(m.ask, Ask::Claim { .. });
    let free = |m: &&Mine| !other(m, |o| o.in_code || o.in_plan);
    let open: Vec<CallKey> = mine
        .iter()
        .filter(|m| m.ask == Ask::Claim { unmet: None } && free(m))
        .map(|m| m.key(DO_CLAIM, None))
        .collect();
    if let Some(k) = open.iter().find(|k| on.contains(k)).or(open.first()) {
        return Ok(k.clone());
    }
    // a task put aside in 寫程式 still holds the others' claims: the person adds it back
    if mine.iter().filter(new).any(|m| !free(&m)) {
        return Err(Waits::Person);
    }
    let unmet = mine.iter().filter_map(|m| match m.ask {
        Ask::Claim { unmet } => unmet,
        _ => None,
    });
    Err(unmet
        .max()
        .or_else(|| held(false))
        .unwrap_or(Waits::Nothing))
}

/// What a seat is called to now, and what it waits for as a writer when that is nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub want: Vec<CallKey>,
    pub waits: Waits,
}

/// What `seat` is called to now; `on` what it is called to so far. Anything not read is the
/// error, and nothing is judged (R25).
pub fn judge(db: &FlowDb, seat: &str, on: &[CallKey]) -> aib_store::Result<Judged> {
    let writes = db.items_of_seat(seat, Role::Write)?;
    let reads = db.items_of_seat(seat, Role::Review)?;
    if writes.is_empty() && reads.is_empty() {
        return Ok(Judged {
            want: Vec::new(),
            waits: Waits::Nothing,
        });
    }
    let snap = db.snapshot()?;
    let named: HashSet<&str> = writes.iter().chain(&reads).map(String::as_str).collect();
    let mut projects = Vec::new();
    for p in &snap.projects {
        let here = |i: &&ItemRow| i.project == p.id && named.contains(i.id.as_str());
        if snap.items.iter().any(|i| here(&i)) {
            projects.extend(Project::read(db, &snap, &p.id)?);
        }
    }
    let mut mine = Vec::new();
    let mut want = Vec::new();
    for p in &projects {
        for id in p.tasks() {
            if writes.iter().any(|w| w == id) {
                mine.push(p.mine(seat, id)?);
            }
        }
    }
    let waits = match pick(&mine, on) {
        Ok(k) => {
            want.push(k);
            Waits::Nothing
        }
        Err(w) => w,
    };
    for p in &projects {
        for id in p.tasks() {
            if reads.iter().any(|r| r == id) && !writes.iter().any(|w| w == id) {
                want.extend(p.review(seat, id)?);
            }
        }
    }
    Ok(Judged { want, waits })
}

/// A project as a judgement reads it.
pub(crate) struct Project<'a> {
    db: &'a FlowDb,
    snap: &'a Snapshot,
    view: SplitView,
    tree: TreeNow,
    waits: Vec<WaitView>,
    merged: Vec<AfterMarkRow>,
    rolling: bool,
    /// The 要先有 go round among the tasks (a file from before that was looked for).
    round: bool,
}

impl<'a> Project<'a> {
    pub(crate) fn read(
        db: &'a FlowDb,
        snap: &'a Snapshot,
        project: &str,
    ) -> aib_store::Result<Option<Project<'a>>> {
        let Some(view) = db.split_view(project)? else {
            return Ok(None);
        };
        let items: Vec<(String, Option<String>)> = view
            .items
            .iter()
            .map(|i| (i.id.clone(), i.parent.clone()))
            .collect();
        let edges: Vec<(String, String)> = view
            .prereqs
            .iter()
            .map(|p| (p.item.clone(), p.needs.clone()))
            .collect();
        let mut merged = db.after_marks()?;
        merged.retain(|m| m.kind == MARK_MERGED);
        Ok(Some(Project {
            db,
            snap,
            tree: TreeNow::of(&view),
            waits: db.waits_of(project)?,
            merged,
            rolling: db.rollback_running(project)?.is_some(),
            round: needs_round(&items, &edges).is_some(),
            view,
        }))
    }

    /// The items with nothing under them, in the tree's order.
    pub(crate) fn tasks(&self) -> Vec<&String> {
        let all = self.tree.order.iter();
        all.filter(|id| self.is_task(id)).collect()
    }

    fn is_task(&self, id: &str) -> bool {
        !self
            .view
            .items
            .iter()
            .any(|i| i.parent.as_deref() == Some(id))
    }

    fn row(&self, id: &str) -> Option<&ItemRow> {
        self.view.items.iter().find(|i| i.id == id)
    }

    /// `id` and every item above it, nearest first.
    fn up(&self, id: &str) -> Vec<&ItemRow> {
        let mut out: Vec<&ItemRow> = Vec::new();
        let mut at = self.row(id);
        while let Some(i) = at.filter(|_| out.len() <= self.view.items.len()) {
            out.push(i);
            at = i.parent.as_deref().and_then(|p| self.row(p));
        }
        out
    }

    /// Put aside, itself or an item above it.
    fn aside(&self, id: &str) -> bool {
        self.tree.out.contains(id) || self.up(id).iter().any(|i| i.skip_at.is_some())
    }

    /// What holds the step the task's ticket asked for: room on the disk, or the person.
    fn held(&self, id: &str, cell: &str) -> aib_store::Result<Option<Waits>> {
        let asked = self.waits.iter().filter(|w| w.open()).any(|w| {
            w.wait.item.as_deref() == Some(id)
                && crate::dev_flow_four::step_of(&w.wait).is_some_and(|s| s.from == cell)
        });
        if asked {
            return Ok(Some(Waits::Person));
        }
        let waiting = [MARK_WAITING, MARK_ASKED];
        let mark = self.db.last_mark(id)?;
        let here = mark.filter(|m| waiting.contains(&m.state.as_str()) && m.from_cell == cell);
        Ok(here.map(|_| Waits::Space))
    }

    /// A review `id` waits for: another seat's, or the person is to name one.
    fn review_waits(&self, id: &str, need: usize) -> aib_store::Result<Waits> {
        let writers = self.db.seats(id, Role::Write)?;
        let named = self.db.seats(id, Role::Review)?;
        let others = named.iter().filter(|s| !writers.contains(s)).count();
        Ok(if others < need {
            Waits::Person
        } else {
            Waits::Review
        })
    }

    /// The task `id` as the seat that writes it is asked of it.
    fn mine(&self, seat: &str, id: &str) -> aib_store::Result<Mine> {
        let s = spot_of(self.db, self.snap, id)?;
        let kind = s.kind.clone().unwrap_or_default();
        Ok(Mine {
            item: id.to_owned(),
            project: self.view.project.id.clone(),
            ask: self.ask(seat, id, &s)?,
            step: s.step,
            moved: s.moved,
            in_code: matches!(kind.as_str(), CODE | KIND_CUSTOM),
            in_plan: kind == PLAN,
        })
    }

    fn ask(&self, seat: &str, id: &str, s: &Spot) -> aib_store::Result<Ask> {
        if self.aside(id) {
            return Ok(Ask::Rest);
        }
        if self.rolling {
            let before = !s.handed;
            return Ok(Ask::Held {
                waits: Waits::Person,
                before,
            });
        }
        let cell = s.key.as_deref().unwrap_or(CLAIM);
        if let Some(waits) = self.held(id, cell)? {
            let before = !s.handed;
            return Ok(Ask::Held { waits, before });
        }
        let done = self.db.latest_done(id)?.map(|d| d.id);
        if s.handed && self.head_moved(done.as_deref())? {
            return Ok(Ask::Own(DO_DONE, done));
        }
        let kind = s.kind.as_deref().unwrap_or(CLAIM);
        Ok(match kind {
            CLAIM => Ask::Claim {
                unmet: self.unmet(seat, id)?,
            },
            PLAN => Ask::Back(DO_CLAIM),
            CODE if s.back => Ask::Back(DO_DONE),
            CODE => Ask::Own(DO_DONE, None),
            KIND_CUSTOM if s.handed => Ask::After(DO_REPORT, done),
            KIND_CUSTOM => Ask::Own(DO_REPORT, None),
            REVIEW_SELF => Ask::After(DO_REVIEW, done),
            LOOKBACK if crate::dev_flow_lookback::task_done(self.db, id)? => Ask::Rest,
            LOOKBACK => Ask::After(DO_LOOKBACK, None),
            REVIEW_PLAN => Ask::Held {
                waits: self.review_waits(id, 1)?,
                before: true,
            },
            REVIEW => Ask::Held {
                waits: self.review_waits(id, crate::dev_flow_steps::REVIEWS_NEEDED)?,
                before: false,
            },
            // 你審, the 問你 before an own cell, and a cell this build does not know (R25)
            _ => Ask::Held {
                waits: Waits::Person,
                before: !s.handed,
            },
        })
    }

    /// A reviewer found the work changed after the done `done`, and it is not put back.
    fn head_moved(&self, done: Option<&str>) -> aib_store::Result<bool> {
        let Some(done) = done else {
            return Ok(false);
        };
        let Some(seen) = self.db.head_seen_of(done)? else {
            return Ok(false);
        };
        let head = self.db.check(done)?.and_then(|c| c.head);
        Ok(head.as_deref() != Some(seen.as_str()))
    }

    /// What the claim of `id` by `seat` waits for; none: everything it and the items above it
    /// need is walked.
    fn unmet(&self, seat: &str, id: &str) -> aib_store::Result<Option<Waits>> {
        let up: Vec<&str> = self.up(id).iter().map(|i| i.id.as_str()).collect();
        let mut worst = None;
        for p in &self.view.prereqs {
            if p.active && up.contains(&p.item.as_str()) {
                worst = worst.max(self.walked(seat, &p.needs)?);
            }
        }
        // a round ends by the person's hand only
        Ok(worst.map(|w| if self.round { Waits::Person } else { w }))
    }

    /// 「要先有 `needs`」 for `seat`; none: it is there.
    fn walked(&self, seat: &str, needs: &str) -> aib_store::Result<Option<Waits>> {
        let under: Vec<&String> = self
            .tasks()
            .into_iter()
            .filter(|t| self.up(t).iter().any(|i| i.id == needs))
            .filter(|t| !self.aside(t))
            .collect();
        let mut worst = None;
        let mut any = false;
        for t in under {
            let s = spot_of(self.db, self.snap, t)?;
            let level = self.row(t).map(|i| i.level);
            // a main or small item with no task in it: nothing under it to do
            if s.kind.is_none() && level != Some(LEVEL_TASK) {
                continue;
            }
            any = true;
            let writer = self.db.writer(t)?;
            let w = if s.kind.as_deref() != Some(LOOKBACK) {
                Some(writer.map_or(Waits::Person, |_| Waits::Needs))
            } else if self.there_for(seat, t)? {
                None
            } else {
                Some(Waits::Person)
            };
            worst = worst.max(w);
        }
        Ok(if any { worst } else { Some(Waits::Person) })
    }

    /// The work of the task `id`, handed in, is there for `seat`: its own, or merged after its
    /// latest done by the seat that wrote it.
    fn there_for(&self, seat: &str, id: &str) -> aib_store::Result<bool> {
        let Some((by, at)) = self.done_by(id)? else {
            return Ok(false);
        };
        if by == seat {
            return Ok(true);
        }
        for m in self.merged.iter().filter(|m| m.at >= at) {
            if self.done_by(&m.item)?.is_some_and(|(w, _)| w == by) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Who wrote the latest done of `id`, and when it was filed.
    fn done_by(&self, id: &str) -> aib_store::Result<Option<(String, String)>> {
        let Some(done) = self.db.latest_done(id)? else {
            return Ok(None);
        };
        let checks = self.db.check(&done.id)?.map(|c| c.checks);
        Ok(Some((writer_of_done(&done, checks.as_deref()), done.at)))
    }

    /// The review of `id` that waits for `seat` (named to review it): its claim while it is in
    /// 審做法; its latest done once the small item came to 審成果 after it, until 合回 is lit.
    fn review(&self, seat: &str, id: &str) -> aib_store::Result<Option<CallKey>> {
        if self.aside(id) || self.rolling {
            return Ok(None);
        }
        let s = spot_of(self.db, self.snap, id)?;
        let (Some(cell), Some(kind)) = (s.key.as_deref(), s.kind.as_deref()) else {
            return Ok(None);
        };
        if self.held(id, cell)?.is_some() {
            return Ok(None);
        }
        let about = match kind {
            REVIEW_PLAN => {
                let claim = TicketKind::Claim.as_str();
                let all = self.db.tickets_of(id)?;
                all.into_iter().rev().find(|t| t.kind == claim).map(|t| t.id)
            }
            REVIEW | LOOKBACK if self.came_to_review(id)? => self.done_waits(seat, id)?,
            _ => None,
        };
        Ok(about.map(|about| CallKey {
            item: id.to_owned(),
            act: DO_REVIEW.to_owned(),
            about: Some(about),
            step: s.step,
        }))
    }

    /// The latest done of `id` while it waits for `seat`'s review.
    fn done_waits(&self, seat: &str, id: &str) -> aib_store::Result<Option<String>> {
        let Some(done) = self.db.latest_done(id)? else {
            return Ok(None);
        };
        if done.who == seat || self.head_moved(Some(&done.id))? {
            return Ok(None);
        }
        let m = merge_state(self.db, id, None)?;
        let waits = !m.lit && m.writer.as_deref() != Some(seat);
        Ok((waits && m.waiting.iter().any(|w| w == seat)).then_some(done.id))
    }

    /// A task of the small item came to 審成果 with this one's latest hand-in or after it: every
    /// done of the small item is in that review (2.2 r3).
    fn came_to_review(&self, id: &str) -> aib_store::Result<bool> {
        let parent = self.row(id).and_then(|i| i.parent.clone());
        let unit: Vec<&str> = match &parent {
            None => vec![id],
            Some(_) => {
                let sibs = self.view.items.iter().filter(|i| i.parent == parent);
                sibs.map(|i| i.id.as_str()).collect()
            }
        };
        let mut kinds: BTreeMap<(&str, i64), Vec<aib_store::flow::Cell>> = BTreeMap::new();
        let (mut handed, mut came) = (None, None);
        for (i, m) in self.snap.moves.iter().enumerate() {
            if !unit.contains(&m.item.as_str()) {
                continue;
            }
            if m.item == id && m.ticket_kind.as_deref() == Some(TicketKind::Done.as_str()) {
                handed = Some(i);
            }
            let book = (m.ruleset.as_str(), m.version);
            if let std::collections::btree_map::Entry::Vacant(e) = kinds.entry(book) {
                let v = self.db.rulebook_version(book.0, Some(book.1))?;
                let cells = v.and_then(|v| aib_store::flow::cells_of_json(&v.cells_json));
                e.insert(cells.unwrap_or_default());
            }
            let cells = kinds.get(&book).map(Vec::as_slice).unwrap_or_default();
            if rb::kind_in(&m.to, &[cells]) == REVIEW {
                came = Some(i);
            }
        }
        Ok(matches!((handed, came), (Some(h), Some(c)) if c >= h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A task of project `p1` at its step `s<moved>` (none moved: not claimed).
    fn at(item: &str, moved: usize, ask: Ask) -> Mine {
        let in_code = matches!(ask, Ask::Own(..) | Ask::Back(DO_DONE));
        let in_plan = ask == Ask::Back(DO_CLAIM);
        Mine {
            item: item.to_owned(),
            project: "p1".to_owned(),
            step: (moved > 0).then(|| format!("s{moved}")),
            moved,
            ask,
            in_code,
            in_plan,
        }
    }

    fn new(item: &str) -> Mine {
        at(item, 0, Ask::Claim { unmet: None })
    }

    fn held(item: &str, moved: usize, waits: Waits, before: bool) -> Mine {
        at(item, moved, Ask::Held { waits, before })
    }

    /// The item and act picked, or what is waited for.
    fn picked(mine: &[Mine], on: &[CallKey]) -> Result<(String, String), Waits> {
        pick(mine, on).map(|k| (k.item, k.act))
    }

    fn call(item: &str, act: &str) -> Result<(String, String), Waits> {
        Ok((item.to_owned(), act.to_owned()))
    }

    // DNW1 (T14, r5 §2) the order: in hand, sent back, after the hand-in, then a claim; in each,
    // the one it reached first
    #[test]
    fn a_writer_is_called_in_the_order_of_what_it_has_in_hand() {
        let own = || at("a", 5, Ask::Own(DO_DONE, None));
        let back = |i: &str, n| at(i, n, Ask::Back(DO_DONE));
        let look = |i: &str, n| at(i, n, Ask::After(DO_LOOKBACK, None));
        let all = [new("n"), look("l", 1), back("b", 2), own()];
        assert_eq!(picked(&all, &[]), call("a", DO_DONE), "reason: not_in_hand_first");
        assert_eq!(picked(&all[..3], &[]), call("b", DO_DONE), "reason: not_back_first");
        assert_eq!(picked(&all[..2], &[]), call("l", DO_LOOKBACK));
        assert_eq!(picked(&all[..1], &[]), call("n", DO_CLAIM));
        let two = [look("l2", 9), look("l1", 4)];
        assert_eq!(picked(&two, &[]), call("l1", DO_LOOKBACK), "reason: not_the_first_reached");
        assert_eq!(picked(&[], &[]), Err(Waits::Nothing));
    }

    // DNW2 (T14, aeb5c r2) a claim called stays called when one before it is named; and the one
    // sent back it works on stays when another comes back
    #[test]
    fn what_it_is_called_to_stays_while_it_can_be_handed_in() {
        let on = pick(&[new("b")], &[]).expect("b");
        let both = [new("a"), new("b")];
        assert_eq!(picked(&both, &[]), call("a", DO_CLAIM));
        let on = [on];
        assert_eq!(picked(&both, &on), call("b", DO_CLAIM), "reason: called_to_another");
        // not to be claimed any more: the first one again
        let gone = [new("a"), at("b", 0, Ask::Rest)];
        assert_eq!(picked(&gone, &on), call("a", DO_CLAIM));
        let later = at("c", 7, Ask::Back(DO_DONE));
        let on = [pick(std::slice::from_ref(&later), &[]).expect("c")];
        let backs = [at("d", 3, Ask::Back(DO_DONE)), later];
        assert_eq!(picked(&backs, &[]), call("d", DO_DONE));
        assert_eq!(picked(&backs, &on), call("c", DO_DONE), "reason: pulled_off_its_work");
    }

    // DNW3 (T14) while a task not handed in waits for somebody, no new one is claimed; one that
    // waits after its hand-in holds nothing
    #[test]
    fn a_task_that_waits_before_its_hand_in_holds_the_next_claim() {
        let plan = held("a", 2, Waits::Review, true);
        assert_eq!(picked(&[plan.clone(), new("b")], &[]), Err(Waits::Review));
        let sent = at("c", 1, Ask::Back(DO_DONE));
        assert_eq!(picked(&[plan, new("b"), sent], &[]), call("c", DO_DONE));
        let after = held("a", 2, Waits::Review, false);
        assert_eq!(picked(&[after.clone(), new("b")], &[]), call("b", DO_CLAIM));
        assert_eq!(picked(&[after], &[]), Err(Waits::Review));
    }

    // DNW4 (T6b, the claim's own rule) a claim that would be refused is not called: another task
    // of the project in 寫程式 or sent back to 寫做法; another project's holds nothing
    #[test]
    fn a_claim_that_would_be_refused_is_not_called() {
        let plan = |n| at("p", n, Ask::Back(DO_CLAIM));
        let code = at("c", 9, Ask::Back(DO_DONE));
        assert_eq!(picked(&[plan(1), code.clone()], &[]), call("c", DO_DONE));
        assert_eq!(picked(&[plan(1), new("n")], &[]), call("p", DO_CLAIM));
        // put aside while in 寫程式: it still holds the claims, and the person is waited for
        let mut aside = at("c", 9, Ask::Rest);
        aside.in_code = true;
        assert_eq!(picked(&[aside.clone(), new("n")], &[]), Err(Waits::Person));
        aside.project = "p2".to_owned();
        assert_eq!(picked(&[aside, new("n")], &[]), call("n", DO_CLAIM));
    }

    // DNW5 (T14b, r5 §2) a claim whose 要先有 is not there is not called, the next one is; none
    // left: what is waited for, the person before another seat's work
    #[test]
    fn a_claim_waits_for_what_it_needs() {
        let needs = |i: &str, w| at(i, 0, Ask::Claim { unmet: Some(w) });
        let some = [needs("a", Waits::Needs), new("b")];
        assert_eq!(picked(&some, &[]), call("b", DO_CLAIM), "reason: needs_not_looked_at");
        assert_eq!(picked(&some[..1], &[]), Err(Waits::Needs));
        let two = [needs("a", Waits::Needs), needs("b", Waits::Person)];
        assert_eq!(picked(&two, &[]), Err(Waits::Person));
    }

    // DNW6 (§4) every act a call names is a `do` of the seat's tool
    #[test]
    fn every_act_called_is_a_do_of_the_tool() {
        for act in [DO_CLAIM, DO_DONE, DO_REVIEW, DO_LOOKBACK, DO_REPORT] {
            let known = crate::dev_flow_tool::DOS.iter().any(|d| d.name == act);
            assert!(known, "reason: {act} is no do");
        }
    }
}
