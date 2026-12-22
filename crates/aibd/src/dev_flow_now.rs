//! AI Dev Flow 2.4.5 B 誰該動就叫誰 (做法 r5; 18992 r2c/r3/r4b, aeb5c r3/r4, afb95 r3): what a
//! seat is to do now, judged from the flow's file alone ([`judge`]); nothing is written here.
//!
//! - **The seat that writes** is called to one thing at a time, over every project ([`pick`]):
//!   1. a task it works and has not handed in (寫程式, an own cell before it, or a done to hand
//!      in again because a reviewer found the work changed), the one it reached first;
//!   2. a task sent back, the one sent back first;
//!   3. its 自查, an own cell after the hand-in, its 回頭看, the one it reached first;
//!   4. nothing, while a task not handed in waits for somebody else;
//!   5. a task to claim, in the tree's order, once what it needs is walked ([`Project::unmet`]);
//!      not one of another small item while a done this seat wrote is in review, named to write
//!      it still or not (aeb5c r5 M1, 18992 碼 L2: the seat has one tree, so its next commit
//!      would turn that review away, again and again).
//!
//!   In 2 and 5 the one it is called to now stays while it can still be handed in, so naming
//!   twenty tasks one by one calls it once.
//! - **The seat that reviews** is called to every ticket that waits for it ([`reviews`]).
//! - **The seat that tests** (2.4.6) is called to the one task that stands in its cell
//!   ([`Project::tests`]). Handed in, waiting for its tester, at the 問你 before that cell or in it,
//!   a task is to its writer as one in review ([`Project::testing`]): nothing new is begun. Said
//!   not ok, it is the writer's to hand in again. A cell that asks for a receipt
//!   ([`crate::dev_flow_receipt`]) calls its writer to ask for one first, and its tester once
//!   there is one to name.
//! - What can be handed in is what [`crate::dev_flow_steps`] takes: the same cells, the same
//!   上一個走完 rule. Letters not closed and the writer's repository are not read here.
//! - 「要先有 X」 (18992): every task under X not put aside stands in 回頭看 now; X has a task to
//!   do; what another seat wrote passed its review (a rulebook with 審成果) and has its own
//!   `merged` mark since it was handed in last. A task not called because of it can still be
//!   claimed: the claim is not held to it. A task alone in 回頭看 before its small item is all
//!   handed in counts: the same seat goes on with its own work unreviewed.

use crate::dev_flow_folder::Not;
use crate::dev_flow_receipt::Stand as Receipt;
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_steps::{
    merge_state, settled, spot_of, writer_of_done, Spot, CLAIM, CODE, LOOKBACK, PLAN, REVIEW,
    REVIEW_PLAN, REVIEW_SELF,
};
use crate::dev_flow_summary::TreeNow;
use aib_store::flow::calls::CallKey;
use aib_store::flow::custom::{KIND_ASK, KIND_CUSTOM};
use aib_store::flow::folders::FolderRow;
use aib_store::flow::layers::Layers;
use aib_store::flow::testers::{Room, Stand, Standing, TesterWait, Works, WAIT_AGAIN};
use aib_store::flow::{
    needs_round, AfterMarkRow, FlowDb, ItemRow, Role, Snapshot, SplitView, TicketKind, WaitView,
    MARK_ASKED, MARK_MERGED, MARK_WAITING,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The `do`s of the tool a call names ([`crate::dev_flow_tool::DOS`]).
pub const DO_CLAIM: &str = crate::dev_flow_tool::CLAIM;
pub const DO_DONE: &str = crate::dev_flow_tool::DONE;
pub const DO_REVIEW: &str = crate::dev_flow_tool::REVIEW;
pub const DO_LOOKBACK: &str = "lookback";
pub const DO_REPORT: &str = "cell_report";
/// The one that is no `do` of the flow's tool: the writer asks for a receipt of its own head with
/// `seat_receipt` (2.4.6 §3).
pub const DO_RECEIPT: &str = "receipt_ask";

/// What the person is to do, when a seat waits for the person: a fixed word for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// The cell, or the question of 等你, is of a kind this build does not know: a later AIB does
    /// (afb95 on b21db0038 L1). Nothing on this page answers it.
    Later,
    /// 等你 asks something (變大就停, a limit), or the cell is the person's (你審, 問你).
    Answer,
    /// A task in 寫程式, or sent back to 寫做法, is put aside and holds the next claim: add it back.
    Aside,
    /// A rollback of the project runs.
    Rollback,
    /// The 要先有 go round: take one off.
    Round,
    /// What is needed has no task to do under it.
    Empty,
    /// What is needed has a task no seat writes.
    Writer,
    /// Fewer seats review it than have to pass it.
    Reviewers,
    /// It is to be tested and no seat is named to ([`Project::testers_missing`]), or the one named
    /// said not ok as often as one seat may.
    Tester,
    /// The receipt it is tested by waits for the person's fingerprint (2.4.6 §3).
    ReceiptOwner,
    /// That receipt did not come, or cannot be used: ask for it once more, or not.
    Receipt,
    /// A task in 寫程式 this seat is still named to write, another named after it: it holds the
    /// next claim; take this seat off it.
    TakeOff,
    /// What another seat wrote is to be merged.
    Merge,
    /// What another seat wrote is passed and 合回 can never take it here: take the 要先有 off, or
    /// have that seat write this one too. Also when it is merged into another folder than the one
    /// this seat's copy comes off, and when its rulebook has no 審成果 and it did not pass: nobody
    /// is called to review it, so 合回 is never lit.
    MergeNotHere,
    /// What is passed can never be merged here, and no seat is known to wait for it: another seat
    /// is to write it. Said of the list alone, a seat is told [`Why::MergeNotHere`].
    CannotMerge,
    /// The project moved to another folder than the one this seat's copy came off (r12c §4):
    /// another seat is to write it.
    OldFolder,
    /// The seat has no copy of its own: what it hands in is neither checked nor merged. Another
    /// seat is to write it.
    NoCopy,
}

impl Why {
    /// What a task in a cell of this kind, of which no seat has the next step, waits for.
    fn of_cell(kind: &str) -> Why {
        if crate::dev_flow_steps::known_kind(kind) {
            Why::Answer
        } else {
            Why::Later
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Why::Later => "of_a_later_aib",
            Why::Answer => "answer",
            Why::Aside => "put_aside",
            Why::Rollback => "rollback_running",
            Why::Round => "needs_round",
            Why::Empty => "needs_empty",
            Why::Writer => "assign_writer",
            Why::Reviewers => "assign_reviewers",
            Why::Tester => "assign_tester",
            Why::ReceiptOwner => "receipt_owner",
            Why::Receipt => "receipt",
            Why::TakeOff => "take_off_writer",
            Why::Merge => "merge",
            Why::MergeNotHere => "merge_not_here",
            Why::CannotMerge => "cannot_merge",
            Why::OldFolder => "copy_off_old_folder",
            Why::NoCopy => "no_copy_of_its_own",
        }
    }
}

/// What a seat with nothing to do waits for. The order is the rule: of several, the greatest is
/// the one said (`max`), the person's before another seat's, and in [`Why`] likewise. A new one
/// goes where it belongs in that order, not at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Waits {
    /// Nothing of it is open.
    Nothing,
    /// What its next task needs is not walked yet.
    Needs,
    /// Another seat's review.
    Review,
    /// The seat that tests it (2.4.6).
    Tester,
    /// The receipt that seat needs (2.4.6): it runs, or as many of its writer's run as may.
    Receipt,
    /// Room on the disk.
    Space,
    /// The person, and for what.
    Person(Why),
}

impl Waits {
    pub fn as_str(self) -> &'static str {
        match self {
            Waits::Nothing => "nothing",
            Waits::Needs => "needs",
            Waits::Review => "review",
            Waits::Tester => "tester",
            Waits::Receipt => "receipt",
            Waits::Space => "space",
            Waits::Person(_) => "person",
        }
    }

    /// What the person is to do; none: it does not wait for the person.
    pub fn why(self) -> Option<&'static str> {
        match self {
            Waits::Person(w) => Some(w.as_str()),
            _ => None,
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
    /// Its small item (itself with none above it).
    pub unit: String,
    /// Its last step (none: not claimed) and that step's place among all.
    pub step: Option<String>,
    pub moved: usize,
    pub ask: Ask,
    /// In 寫程式 or in the person's own cell: no other task of the project is claimed (the claim's
    /// own rule, whatever else the task waits for). Not one to be claimed again
    /// ([`Project::let_go`]).
    pub in_code: bool,
    /// Sent back to 寫做法: no new task of the project is claimed.
    pub in_plan: bool,
    /// Another seat was named to write it after this one: that one is called, not this.
    pub passed_on: bool,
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

/// A done the seat wrote that is in review ([`Project::in_review`]): its small item, and who is
/// waited for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InReview {
    pub unit: String,
    pub waits: Waits,
    /// Before its small item is all handed in ([`Project::early`]): no other task of that small
    /// item is begun either, the head under review being the same tree's.
    pub early: bool,
}

/// What the writer is called to: one call or none, and then what it waits for.
pub fn pick(mine: &[Mine], on: &[CallKey], review: &[InReview]) -> Result<CallKey, Waits> {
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
    // one tree a seat, whatever the project: another small item's work moves the head under review
    let under_review = |m: &Mine| {
        let others = review.iter().filter(|o| o.early || o.unit != m.unit);
        others.map(|o| o.waits).max()
    };
    let open: Vec<CallKey> = mine
        .iter()
        .filter(|m| m.ask == Ask::Claim { unmet: None } && free(m) && under_review(m).is_none())
        .map(|m| m.key(DO_CLAIM, None))
        .collect();
    if let Some(k) = open.iter().find(|k| on.contains(k)).or(open.first()) {
        return Ok(k.clone());
    }
    // a task put aside in 寫程式 still holds the others' claims: the person adds it back
    if mine.iter().filter(new).any(|m| !free(&m)) {
        let passed_on = mine.iter().any(|m| m.passed_on && (m.in_code || m.in_plan));
        let why = if passed_on { Why::TakeOff } else { Why::Aside };
        return Err(Waits::Person(why));
    }
    let ready = |m: &&Mine| m.ask == Ask::Claim { unmet: None };
    if let Some(w) = mine.iter().filter(ready).filter_map(under_review).max() {
        return Err(w);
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

/// What a judgement is told of the seats' folders ([`crate::dev_flow_desk::Desk`] reads them). A
/// folder not read is in none of it: nothing is said of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    /// The seats whose work 合回 can never take here.
    pub away: HashSet<String>,
    /// The seats whose copy comes off another folder than this seat's: what is merged there is not
    /// what this seat can bring in (做法 r9 §3).
    pub apart: HashSet<String>,
    /// This seat has no copy of its own (做法 r10 §6).
    pub no_copy: bool,
    /// The projects worked in another folder than the one this seat's copy came off (r12c §4).
    pub old: HashSet<String>,
    /// The seats named to test that were put away: nobody tests for them (2.4.6).
    pub gone: HashSet<String>,
}

/// The seat whose folder a seat's copy came off, as aibd wrote it; `Not::Another`: none's (a
/// shared folder, a registered repository), `Not::Unread`: too little was written.
pub(crate) type CameOff<'a> = &'a dyn Fn(&str) -> aib_store::Result<Result<String, Not>>;

/// Whether 合回 never takes what `by` wrote into the folder `kept` for the project (none: none is
/// said). Of a seat aibd wrote too little of, nothing is said (afb95 on 91bba8274 L1).
fn never_here(
    by: &str,
    kept: Option<&FolderRow>,
    came_off: CameOff<'_>,
) -> aib_store::Result<bool> {
    Ok(match (came_off(by)?, kept) {
        (Err(not), _) => not == Not::Another,
        (Ok(of), Some(k)) => of != k.owner,
        (Ok(_), None) => false,
    })
}

/// Whether two copies came off two folders, both read.
fn apart_of(a: &Result<String, Not>, b: &Result<String, Not>) -> bool {
    matches!((a, b), (Ok(a), Ok(b)) if a != b)
}

/// The items a judgement of one seat is of: those it is named to write and to review now, and
/// those it wrote.
pub(crate) struct Named {
    writes: Vec<String>,
    reads: Vec<String>,
    wrote: Vec<String>,
    tests: Vec<String>,
}

impl Named {
    pub(crate) fn of(db: &FlowDb, seat: &str) -> aib_store::Result<Named> {
        let writes = db.items_of_seat(seat, Role::Write)?;
        let reads = db.items_of_seat(seat, Role::Review)?;
        let wrote = if writes.is_empty() {
            Vec::new()
        } else {
            db.items_done_by(seat)?
        };
        Ok(Named {
            writes,
            reads,
            wrote,
            tests: db.tested_by(seat)?,
        })
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = &str> {
        let all = self.writes.iter().chain(&self.reads).chain(&self.wrote);
        all.chain(&self.tests).map(String::as_str)
    }

    /// Named on nothing now.
    fn none(&self) -> bool {
        self.writes.is_empty() && self.reads.is_empty() && self.tests.is_empty()
    }
}

/// What `seat` is called to now; `on` what it is called to so far. Anything not read is the error,
/// and nothing is judged (R25).
pub fn judge(
    db: &FlowDb,
    seat: &str,
    on: &[CallKey],
    folders: &Folders,
) -> aib_store::Result<Judged> {
    let named = Named::of(db, seat)?;
    if named.none() {
        return Ok(Judged {
            want: Vec::new(),
            waits: Waits::Nothing,
        });
    }
    let snap = db.snapshot()?;
    let projects = projects_of(db, &snap, &named.ids().collect(), folders)?;
    judge_on(&projects, seat, on, &named, folders)
}

/// [`judge`] on projects read before, each told `folders` ([`Project::with_folders`]): several
/// seats are judged on the one reading of them (3.3.7 L3).
pub(crate) fn judge_on(
    projects: &[Project<'_>],
    seat: &str,
    on: &[CallKey],
    named: &Named,
    folders: &Folders,
) -> aib_store::Result<Judged> {
    let Named {
        writes,
        reads,
        wrote,
        tests,
    } = named;
    let mut mine = Vec::new();
    let mut want = Vec::new();
    for p in projects {
        for id in p.tasks() {
            if writes.iter().any(|w| w == id) {
                mine.push(p.mine(seat, id)?);
            }
        }
    }
    let mut review = Vec::new();
    if mine.iter().any(|m| matches!(m.ask, Ask::Claim { .. })) {
        for p in projects {
            for id in p.tasks() {
                if wrote.iter().any(|w| w == id) {
                    review.extend(p.in_review(id)?);
                }
            }
        }
    }
    // what it wrote before is looked back on all the same; nothing more is begun or handed in
    let to_write = |m: &Mine| match m.ask {
        Ask::Claim { .. } | Ask::Own(..) | Ask::Back(_) => true,
        Ask::Held { before, .. } => before,
        Ask::After(..) | Ask::Rest => false,
    };
    // what it is still named to write of a project that moved on is another's; the rest goes on
    let named_of = mine.len();
    mine.retain(|m| !(folders.old.contains(&m.project) && to_write(m)));
    let moved_on = mine.len() < named_of;
    let picked = if folders.no_copy && mine.iter().any(to_write) {
        // aeb5c on b6d2093fd L4: first what is left to do on what it handed in
        mine.retain(|m| matches!(m.ask, Ask::After(..)));
        pick(&mine, on, &[]).map_err(|_| Waits::Person(Why::NoCopy))
    } else {
        pick(&mine, on, &review)
    };
    let waits = match picked {
        Ok(k) => {
            want.push(k);
            Waits::Nothing
        }
        Err(w) if moved_on => w.max(Waits::Person(Why::OldFolder)),
        Err(w) => w,
    };
    for p in projects {
        for id in p.tasks() {
            if reads.iter().any(|r| r == id) && !writes.iter().any(|w| w == id) {
                want.extend(p.review(seat, id)?);
            }
            if tests.iter().any(|t| t == id) {
                want.extend(p.tests(seat, id)?);
            }
        }
    }
    Ok(Judged { want, waits })
}

/// The projects with one of the items `named` in them.
pub(crate) fn projects_of<'a>(
    db: &'a FlowDb,
    snap: &'a Snapshot,
    named: &HashSet<&str>,
    folders: &Folders,
) -> aib_store::Result<Vec<Project<'a>>> {
    let mut out = Vec::new();
    for p in &snap.projects {
        let here = |i: &ItemRow| i.project == p.id && named.contains(i.id.as_str());
        if snap.items.iter().any(here) {
            if let Some(mut read) = Project::read(db, snap, &p.id)? {
                read.folders.clone_from(folders);
                out.push(read);
            }
        }
    }
    Ok(out)
}

/// Another seat's work a seat may bring into its own copy (做法 r10 §1, §2): the head of the done
/// that passed, merged into the folder the copy comes off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bring {
    /// The seat's task that needs it, and the head kept at its claim (none: it was not read).
    pub item: String,
    pub claim: Option<String>,
    /// The task it was written for.
    pub needs: String,
    pub head: String,
}

/// What `seat` may bring into its copy now, the one answer its letter, `task_read` and `seat_fetch`
/// go by: for each task it is the one to write and has claimed, not put aside and no rollback
/// running, the work of every task that one or an item above it needs, once it is there for it
/// ([`Project::there_for`]). Anything not read is the error.
pub fn brings(db: &FlowDb, seat: &str, folders: &Folders) -> aib_store::Result<Vec<Bring>> {
    let writes = db.items_of_seat(seat, Role::Write)?;
    if writes.is_empty() {
        return Ok(Vec::new());
    }
    let snap = db.snapshot()?;
    let named: HashSet<&str> = writes.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for p in projects_of(db, &snap, &named, folders)? {
        for id in p.tasks() {
            if named.contains(id.as_str()) {
                out.extend(p.brings(seat, id)?);
            }
        }
    }
    Ok(out)
}

/// What a seat may be shown of a task's work now (2.4.5 B 做法 r12b D).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The task's latest done, and whose work it is.
    Done(String, String),
    /// What is in review is the claim's plan.
    Plan,
    /// Nothing of it is in review: put aside, being rolled back, or not there yet.
    NotNow,
    /// The seat is not named to review it, or the work is its own.
    NotYours,
}

/// [`Shown`] for `seat` of `item`, by its review list and its cell as they are now.
pub(crate) fn shown_to(
    db: &FlowDb,
    snap: &Snapshot,
    seat: &str,
    item: &ItemRow,
) -> aib_store::Result<Shown> {
    let named = |role| -> aib_store::Result<bool> {
        Ok(db.seats(&item.id, role)?.iter().any(|s| s == seat))
    };
    let tests = db.tester(&item.id)?.as_deref() == Some(seat);
    // one that writes it is not let on the review list: this is the second door
    if !(tests || named(Role::Review)?) || named(Role::Write)? {
        return Ok(Shown::NotYours);
    }
    let Some(p) = Project::read(db, snap, &item.project)? else {
        return Ok(Shown::NotYours);
    };
    if p.rolling || p.aside(&item.id) {
        return Ok(Shown::NotNow);
    }
    let s = spot_of(db, snap, &item.id)?;
    match s.kind.as_deref() {
        // 2.4.6: the one that tests it, while it stands in the tester's cell only
        _ if tests => {
            if p.testing(&item.id, &s)? != Some(Testing::In) {
                return Ok(Shown::NotNow);
            }
        }
        Some(REVIEW_PLAN) => return Ok(Shown::Plan),
        Some(REVIEW | LOOKBACK) => {}
        _ => return Ok(Shown::NotNow),
    }
    let Some(done) = db.latest_done(&item.id)? else {
        return Ok(Shown::NotNow);
    };
    let check = db.check(&done.id)?;
    let writer = writer_of_done(&done, check.as_ref().map(|c| c.checks.as_str()));
    if writer == seat || done.who == seat {
        return Ok(Shown::NotYours);
    }
    Ok(Shown::Done(done.id, writer))
}

/// What holds the step the ticket of the task `id`, in `cell`, asked for: room on the disk, or the
/// person. `waits`: its project's.
pub(crate) fn held_in(
    db: &FlowDb,
    waits: &[WaitView],
    id: &str,
    cell: &str,
) -> aib_store::Result<Option<Waits>> {
    let asked = waits.iter().filter(|w| w.open()).find(|w| {
        w.wait.item.as_deref() == Some(id)
            && crate::dev_flow_four::step_of(&w.wait).is_some_and(|s| s.from == cell)
    });
    if let Some(w) = asked {
        let known = aib_store::flow::WAIT_KINDS.contains(&w.wait.kind.as_str());
        let why = if known { Why::Answer } else { Why::Later };
        return Ok(Some(Waits::Person(why)));
    }
    let waiting = [MARK_WAITING, MARK_ASKED];
    let mark = db.last_mark(id)?;
    let here = mark.filter(|m| waiting.contains(&m.state.as_str()) && m.from_cell == cell);
    Ok(here.map(|_| Waits::Space))
}

/// A task handed in, on its way through a cell its tester works (2.4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Testing {
    /// It waits for its turn, or stands at the 問你 before the cell: for whom.
    Waits(Waits),
    /// In the cell, its tester at work.
    In,
    /// In the cell, and its writer is to ask for the receipt first.
    Ask,
    /// Said not ok there on its latest done: its writer hands it in again.
    Failed,
}

/// Tasks of one small item with no seat to test them (做法 r9 §1): one thing to do, one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoTester {
    pub(crate) unit: String,
    pub(crate) tasks: Vec<String>,
    /// The first of its cells that is to be tested, by the first of the tasks.
    pub(crate) cell: String,
    /// One of them waits for it now, so its writer begins nothing new.
    pub(crate) holds_writer: bool,
}

/// A project as a judgement reads it.
pub(crate) struct Project<'a> {
    db: &'a FlowDb,
    snap: &'a Snapshot,
    view: SplitView,
    tree: TreeNow,
    waits: Vec<WaitView>,
    /// The tasks that wait for their tester, of every project.
    queue: Vec<TesterWait>,
    merged: Vec<AfterMarkRow>,
    rolling: bool,
    folders: Folders,
    /// The 要先有 go round among the tasks (a file from before that was looked for).
    round: bool,
    /// The tasks ([`Layers`]), in the tree's order.
    tasks: Vec<String>,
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
        let tree = TreeNow::of(&view);
        let layers = Layers::of(&view.items, &view.broken);
        let is: HashSet<&str> = layers.tasks().map(|i| i.id.as_str()).collect();
        let mut tasks = tree.order.clone();
        tasks.retain(|id| is.contains(id.as_str()));
        Ok(Some(Project {
            db,
            snap,
            tree,
            tasks,
            waits: db.waits_of(project)?,
            queue: db.tester_waits_open()?,
            merged,
            rolling: db.rollback_running(project)?.is_some(),
            folders: Folders::default(),
            round: needs_round(&items, &edges).is_some(),
            view,
        }))
    }

    pub(crate) fn id(&self) -> &str {
        &self.view.project.id
    }

    /// The folders the next judgement is told of.
    pub(crate) fn with_folders(&mut self, folders: &Folders) {
        self.folders.clone_from(folders);
    }

    /// The tasks ([`Layers::is_task`]), in the tree's order.
    pub(crate) fn tasks(&self) -> Vec<&String> {
        self.tasks.iter().collect()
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
    pub(crate) fn aside(&self, id: &str) -> bool {
        self.tree.out.contains(id) || self.up(id).iter().any(|i| i.skip_at.is_some())
    }

    /// [`held_in`], of this project's waits.
    fn held(&self, id: &str, cell: &str) -> aib_store::Result<Option<Waits>> {
        held_in(self.db, &self.waits, id, cell)
    }

    /// Nobody tests `id`: no seat is named, or the one that is was put away (做法 r9 §3).
    fn nobody_tests(&self, id: &str) -> aib_store::Result<bool> {
        let tester = self.db.tester(id)?;
        Ok(tester.is_none_or(|t| self.folders.gone.contains(&t)))
    }

    /// A review `id` waits for: another seat's, or the person is to name one. Who wrote the
    /// latest done does not review it, also when no longer named to write.
    fn review_waits(&self, id: &str, need: usize) -> aib_store::Result<Waits> {
        let writers = self.db.seats(id, Role::Write)?;
        let named = self.db.seats(id, Role::Review)?;
        let mut not = writers;
        if need > 1 {
            not.extend(self.done_by(id)?.map(|(w, _)| w));
            not.extend(self.db.latest_done(id)?.map(|d| d.who));
        }
        let others = named.iter().filter(|s| !not.contains(s)).count();
        Ok(if others < need {
            Waits::Person(Why::Reviewers)
        } else {
            Waits::Review
        })
    }

    /// The small item of the task `id` (itself with none above it).
    fn unit(&self, id: &str) -> String {
        let above = self.row(id).and_then(|i| i.parent.clone());
        above.unwrap_or_else(|| id.to_owned())
    }

    /// The task `id` as the seat that writes it is asked of it.
    fn mine(&self, seat: &str, id: &str) -> aib_store::Result<Mine> {
        let s = spot_of(self.db, self.snap, id)?;
        let kind = s.kind.clone().unwrap_or_default();
        // the seat named last writes it (甲段其餘 §E); one named before is asked nothing
        let passed_on = self.db.writer(id)?.is_some_and(|w| w != seat);
        let testing = self.testing(id, &s)?;
        let ask = if passed_on {
            Ask::Rest
        } else {
            self.ask(seat, id, &s, testing)?
        };
        Ok(Mine {
            item: id.to_owned(),
            project: self.view.project.id.clone(),
            unit: self.unit(id),
            ask,
            step: s.step,
            moved: s.moved,
            in_code: self.in_code(id, &kind, testing)?,
            in_plan: kind == PLAN,
            passed_on,
        })
    }

    /// [`Mine::in_code`], `id` in a cell of `kind`; with its tester, or on its way there, it is
    /// not in its writer's hand.
    fn in_code(&self, id: &str, kind: &str, testing: Option<Testing>) -> aib_store::Result<bool> {
        if matches!(testing, Some(t) if t != Testing::Failed) {
            return Ok(false);
        }
        Ok(match kind {
            CODE => !self.let_go(id)?,
            k => k == KIND_CUSTOM,
        })
    }

    /// Where `id`, at `s`, is on its way through its tester's cell; none: nowhere of it.
    fn testing(&self, id: &str, s: &Spot) -> aib_store::Result<Option<Testing>> {
        if let Some(w) = self.queued(id, s) {
            let (book, _) = crate::dev_flow_steps::book_in(self.snap, id);
            return Ok(Some(match self.db.tester_room(id, &book, &w.to)? {
                Room::Failed => Testing::Failed,
                Room::NoTester | Room::TooMany => Testing::Waits(Waits::Person(Why::Tester)),
                _ if self.nobody_tests(id)? => Testing::Waits(Waits::Person(Why::Tester)),
                Room::Busy | Room::Free => Testing::Waits(Waits::Tester),
            }));
        }
        if !s.kind.as_deref().is_some_and(rb::is_own) {
            return Ok(None);
        }
        let at = match self.db.standing(id)? {
            Standing::Own(at) if at.works == Works::Tester => at,
            // one that does not read is as before: nothing is reported of it (R25)
            Standing::Own(_) | Standing::Elsewhere | Standing::Unread => return Ok(None),
        };
        Ok(Some(if self.db.said_no(&at.step)? {
            Testing::Failed
        } else if self.nobody_tests(id)? {
            Testing::Waits(Waits::Person(Why::Tester))
        } else if at.asked {
            Testing::Waits(Waits::Person(Why::Answer))
        } else {
            self.receipt(id, &at)?
        }))
    }

    /// `id` in its tester's cell: whether the receipt the cell asks for is there.
    fn receipt(&self, id: &str, at: &Stand) -> aib_store::Result<Testing> {
        let stand = crate::dev_flow_receipt::stand_of(self.db, id, &at.cell, at.version)?;
        Ok(match stand {
            Receipt::Ready => Testing::In,
            Receipt::Ask => Testing::Ask,
            Receipt::Full | Receipt::Running => Testing::Waits(Waits::Receipt),
            Receipt::Owner => Testing::Waits(Waits::Person(Why::ReceiptOwner)),
            Receipt::Person(_) => Testing::Waits(Waits::Person(Why::Receipt)),
            Receipt::Later => Testing::Waits(Waits::Person(Why::Later)),
            Receipt::Moved => Testing::Failed,
        })
    }

    /// The wait of `id` for its tester, at the step it stands at.
    fn queued(&self, id: &str, s: &Spot) -> Option<&TesterWait> {
        let mut of = self.queue.iter();
        of.find(|w| w.item == id && s.step.as_deref() == Some(w.step.as_str()))
    }

    /// The report `seat` is to make of `id`: it tests it, and it stands in its cell.
    fn tests(&self, seat: &str, id: &str) -> aib_store::Result<Option<CallKey>> {
        if self.aside(id) || self.rolling {
            return Ok(None);
        }
        let s = spot_of(self.db, self.snap, id)?;
        if self.testing(id, &s)? != Some(Testing::In)
            || self.db.tester(id)?.as_deref() != Some(seat)
            || self.held(id, s.key.as_deref().unwrap_or(CLAIM))?.is_some()
        {
            return Ok(None);
        }
        Ok(Some(CallKey {
            item: id.to_owned(),
            act: DO_REPORT.to_owned(),
            about: self.db.latest_done(id)?.map(|d| d.id),
            step: s.step,
        }))
    }

    /// The tasks that are to be tested and have no seat for it, one row a small item: said once
    /// the project is begun, not only when a task comes to the cell (做法 r9 §1). One whose tester
    /// said not ok as often as it may is among them once it waits.
    pub(crate) fn testers_missing(&self) -> aib_store::Result<Vec<NoTester>> {
        let mut out: Vec<NoTester> = Vec::new();
        if self.rolling {
            return Ok(out);
        }
        let mut books: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut begun = false;
        for id in self.tasks() {
            let (book, _) = crate::dev_flow_steps::book_in(self.snap, id);
            let tested = match books.entry(book.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let keys = self.db.tested_cells(e.key())?;
                    e.insert(keys)
                }
            };
            if tested.is_empty() && self.queue.iter().all(|w| w.item != *id) {
                continue;
            }
            let s = spot_of(self.db, self.snap, id)?;
            begun |= s.step.is_some();
            if self.aside(id) || self.db.done(id)? {
                continue;
            }
            let now = self.testing(id, &s)? == Some(Testing::Waits(Waits::Person(Why::Tester)));
            let ahead = !s.handed || matches!(s.kind.as_deref(), Some(REVIEW_SELF));
            if !now && !(ahead && self.nobody_tests(id)?) {
                continue;
            }
            // a task none of whose cells is run needs nobody (§5)
            let left_out = self.db.not_runs(id, &book, !s.handed)?;
            let runs = |key: &&String| left_out.iter().all(|n| n.cell != **key);
            let to = self.queued(id, &s).map(|w| &w.to).filter(runs);
            let Some(cell) = to.or_else(|| tested.iter().find(runs)).cloned() else {
                continue;
            };
            let unit = self.unit(id);
            match out.iter_mut().find(|n| n.unit == unit) {
                Some(n) => {
                    n.tasks.push(id.clone());
                    n.holds_writer |= now;
                }
                None => out.push(NoTester {
                    unit,
                    tasks: vec![id.clone()],
                    cell,
                    holds_writer: now,
                }),
            }
        }
        out.retain(|n| begun || n.holds_writer);
        Ok(out)
    }

    /// `id` was let go of when the project moved to another folder, and not claimed since.
    fn let_go(&self, id: &str) -> aib_store::Result<bool> {
        Ok(crate::dev_flow_folder::first_claim(self.db, id)?.is_none())
    }

    fn ask(
        &self,
        seat: &str,
        id: &str,
        s: &Spot,
        testing: Option<Testing>,
    ) -> aib_store::Result<Ask> {
        if self.aside(id) {
            return Ok(Ask::Rest);
        }
        if self.rolling {
            let before = !s.handed;
            return Ok(Ask::Held {
                waits: Waits::Person(Why::Rollback),
                before,
            });
        }
        let cell = s.key.as_deref().unwrap_or(CLAIM);
        if let Some(waits) = self.held(id, cell)? {
            let before = !s.handed;
            return Ok(Ask::Held { waits, before });
        }
        let done = self.db.latest_done(id)?.map(|d| d.id);
        let kind = s.kind.as_deref().unwrap_or(CLAIM);
        if s.handed && self.head_moved(id, kind, done.as_deref())? {
            return Ok(Ask::Own(DO_DONE, done));
        }
        match testing {
            Some(Testing::Failed) => return Ok(Ask::Back(DO_DONE)),
            Some(Testing::In | Testing::Ask | Testing::Waits(_))
                if self.db.sent_back_now(id)? =>
            {
                return Ok(Ask::Back(DO_DONE));
            }
            Some(Testing::Ask) => return Ok(Ask::After(DO_RECEIPT, done)),
            Some(Testing::In) => {
                let (waits, before) = (Waits::Tester, false);
                return Ok(Ask::Held { waits, before });
            }
            Some(Testing::Waits(waits)) => {
                let before = false;
                return Ok(Ask::Held { waits, before });
            }
            None => {}
        }
        Ok(match kind {
            CLAIM => Ask::Claim {
                unmet: self.unmet(seat, id)?,
            },
            PLAN => Ask::Back(DO_CLAIM),
            CODE if self.let_go(id)? => Ask::Back(DO_CLAIM),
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
                waits: Waits::Person(Why::of_cell(kind)),
                before: !s.handed,
            },
        })
    }

    /// A reviewer found the work changed after the done `done` of `id`, in a cell of `kind`, and
    /// it is not put back; one that passed and moved on is not asked for again ([`settled`]).
    fn head_moved(&self, id: &str, kind: &str, done: Option<&str>) -> aib_store::Result<bool> {
        let Some(done) = done else {
            return Ok(false);
        };
        let Some(seen) = self.db.head_seen_of(done)? else {
            return Ok(false);
        };
        let head = self.db.check(done)?.and_then(|c| c.head);
        Ok(head.as_deref() != Some(seen.as_str()) && !settled(self.db, id, kind)?)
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
        Ok(worst.map(|w| {
            if self.round {
                Waits::Person(Why::Round)
            } else {
                w
            }
        }))
    }

    /// The tasks at or under `needs`, not put aside.
    fn under(&self, needs: &str) -> Vec<&String> {
        let mut all = self.tasks();
        all.retain(|t| !self.aside(t) && self.up(t).iter().any(|i| i.id == needs));
        all
    }

    /// [`brings`] for the one task `id`, each head once.
    fn brings(&self, seat: &str, id: &str) -> aib_store::Result<Vec<Bring>> {
        let mut out: Vec<Bring> = Vec::new();
        if self.rolling || self.aside(id) || self.db.writer(id)?.as_deref() != Some(seat) {
            return Ok(out);
        }
        let claim = TicketKind::Claim.as_str();
        let tickets = self.db.tickets_of(id)?;
        let last = tickets.iter().rev().find(|t| t.kind == claim);
        let Some(claim) = last.filter(|t| t.who == seat) else {
            return Ok(out);
        };
        if self.let_go(id)? {
            return Ok(out);
        }
        let claim = self.db.check(&claim.id)?.and_then(|c| c.head);
        let up: Vec<&str> = self.up(id).iter().map(|i| i.id.as_str()).collect();
        for p in &self.view.prereqs {
            if !p.active || !up.contains(&p.item.as_str()) {
                continue;
            }
            for t in self.under(&p.needs) {
                let s = spot_of(self.db, self.snap, t)?;
                let own = self.done_by(t)?.is_none_or(|(by, _)| by == seat);
                let walked = s.kind.as_deref() == Some(LOOKBACK);
                let there = walked && self.there_for(seat, t, &s)?.is_none();
                if own || !there {
                    continue;
                }
                let Some(head) = merge_state(self.db, t, None)?.head else {
                    continue;
                };
                if out.iter().all(|b| b.head != head) {
                    out.push(Bring {
                        item: id.to_owned(),
                        claim: claim.clone(),
                        needs: t.clone(),
                        head,
                    });
                }
            }
        }
        Ok(out)
    }

    /// 「要先有 `needs`」 for `seat`; none: it is there.
    fn walked(&self, seat: &str, needs: &str) -> aib_store::Result<Option<Waits>> {
        let mut worst = None;
        let mut any = false;
        for t in self.under(needs) {
            let s = spot_of(self.db, self.snap, t)?;
            any = true;
            let writer = self.db.writer(t)?;
            let w = if s.kind.as_deref() != Some(LOOKBACK) {
                Some(writer.map_or(Waits::Person(Why::Writer), |_| Waits::Needs))
            } else {
                self.there_for(seat, t, &s)?
            };
            worst = worst.max(w);
        }
        Ok(if any {
            worst
        } else {
            Some(Waits::Person(Why::Empty))
        })
    }

    /// What keeps the work of the task `id`, in 回頭看, from `seat`; none: it is there. Its own
    /// is; another's once its latest done passed (a rulebook with no 審成果 asks for none) and
    /// the task has its own `merged` mark after it (18992 碼 M1: a merge of another task of that
    /// seat says nothing of this one; what it did bring gets its mark by
    /// `dev_flow_steps::Steps::record_merged`).
    fn there_for(&self, seat: &str, id: &str, s: &Spot) -> aib_store::Result<Option<Waits>> {
        let Some((by, at)) = self.done_by(id)? else {
            return Ok(Some(Waits::Needs));
        };
        if by == seat {
            return Ok(None);
        }
        let lit = merge_state(self.db, id, None)?.lit;
        if s.reviewed && !lit {
            let need = crate::dev_flow_steps::REVIEWS_NEEDED;
            let w = self.review_waits(id, need)?;
            // nobody is called to it while its small item is not all handed in: that is waited for
            if w == Waits::Review && !self.came_to_review(id)? && !self.early(id)? {
                return Ok(Some(Waits::Needs));
            }
            return Ok(Some(w));
        }
        let apart = self.folders.apart.contains(&by);
        if !apart && self.merged_after(id, &at) {
            return Ok(None);
        }
        // with no 審成果 nobody is called to review it, and 合回 is lit by reviews alone
        let never = !lit || apart || self.folders.away.contains(&by);
        let why = if never { Why::MergeNotHere } else { Why::Merge };
        Ok(Some(Waits::Person(why)))
    }

    /// What the person is to do about the tasks, each with the item it is done on (3.3.5 r3 M2).
    /// A step held by a question of 等你 or for the disk is not among it: those have rows of
    /// their own. A seat told to wait for the person finds here what for (aeb5c on 91bba8274 M1).
    /// Once the project is begun, a task nobody is named to write is the person's though nobody
    /// waits for it, the first of them alone (18992 on 91bba8274 M1).
    pub(crate) fn for_person(
        &self,
        came_off: CameOff<'_>,
    ) -> aib_store::Result<Vec<(Why, String)>> {
        let mut out: BTreeSet<(Why, String)> = BTreeSet::new();
        if self.rolling {
            return Ok(Vec::new());
        }
        let kept = self.db.project_folder(&self.view.project.id)?;
        let kept = kept.as_ref();
        let mut begun = false;
        let mut nobodys: Option<&String> = None;
        // a seat keeps its other claims waiting by a task the person took out of its hands
        let mut holds: Vec<(Why, &String, Vec<String>)> = Vec::new();
        let mut claims: HashSet<String> = HashSet::new();
        for id in self.tasks() {
            let s = spot_of(self.db, self.snap, id)?;
            begun |= s.step.is_some();
            let kind = s.kind.as_deref().unwrap_or(CLAIM);
            let writer = self.db.writer(id)?;
            let aside = self.aside(id);
            let testing = self.testing(id, &s)?;
            let in_hand = kind == PLAN || self.in_code(id, kind, testing)?;
            if in_hand {
                let mut named = self.db.seats(id, Role::Write)?;
                let why = if aside { Why::Aside } else { Why::TakeOff };
                named.retain(|w| aside || Some(w) != writer.as_ref());
                holds.push((why, id, named));
            }
            let cell = s.key.as_deref().unwrap_or(CLAIM);
            if aside || self.held(id, cell)?.is_some() {
                continue;
            }
            // its 問你 is the board's `guard`, a tester that is missing a row of its own
            if matches!(testing, Some(t) if t != Testing::Failed) {
                if let Some(Testing::Waits(Waits::Person(why))) = testing {
                    if matches!(why, Why::Receipt | Why::ReceiptOwner | Why::Later) {
                        out.insert((why, id.clone()));
                    }
                }
                // what is tested is compared with its writer's copy: no report without one
                if writer.is_none() {
                    nobodys = nobodys.or(Some(id));
                }
                continue;
            }
            let failed = testing == Some(Testing::Failed);
            let to_write = failed || in_hand && !s.handed || matches!(kind, CLAIM | PLAN | CODE);
            // in 審做法 too: its plan is reviewed for who writes it (see `review`)
            if (to_write || kind == REVIEW_PLAN) && writer.is_none() {
                nobodys = nobodys.or(Some(id));
            }
            let off = match writer.as_deref() {
                Some(w) if to_write && kept.is_some() => never_here(w, kept, came_off)?,
                _ => false,
            };
            if off {
                out.insert((Why::OldFolder, id.clone()));
                continue;
            }
            match kind {
                CLAIM => {
                    let Some(w) = writer else { continue };
                    out.extend(self.needs_of(&w, id, (kept, came_off))?);
                    claims.insert(w);
                }
                REVIEW_PLAN => {
                    if let Waits::Person(why) = self.review_waits(id, 1)? {
                        out.insert((why, id.clone()));
                    }
                }
                REVIEW | LOOKBACK => {
                    let waits = self.in_review(id)?.map(|r| r.waits);
                    if let Some(Waits::Person(why)) = waits {
                        out.insert((why, id.clone()));
                    }
                    if let Some(by) = self.to_merge(id)? {
                        let never = never_here(&by, kept, came_off)?;
                        let why = if never { Why::CannotMerge } else { Why::Merge };
                        // accepted, and never to be merged here: another writer changes nothing of it
                        if !never || !self.db.done(id)? {
                            out.insert((why, id.clone()));
                        }
                    }
                }
                // the writer is called; the 問你 before an own cell is the board's `guard`
                PLAN | CODE | REVIEW_SELF | KIND_CUSTOM | KIND_ASK => {}
                // 你審, its 對 the person's, and a cell this build does not know (R25), as `ask`
                _ => {
                    out.insert((Why::of_cell(kind), id.clone()));
                }
            }
        }
        let named = out.iter().any(|(why, _)| *why == Why::Writer);
        if let Some(id) = nobodys.filter(|_| begun && !named) {
            out.insert((Why::Writer, id.clone()));
        }
        for (why, id, named) in holds {
            if named.iter().any(|w| claims.contains(w)) {
                out.insert((why, id.clone()));
            }
        }
        // a seat waits for it: said as that seat is told, once
        let all: Vec<(Why, String)> = out.iter().cloned().collect();
        for (_, id) in all.iter().filter(|(why, _)| *why == Why::MergeNotHere) {
            out.remove(&(Why::CannotMerge, id.clone()));
        }
        if all.iter().any(|(why, _)| *why == Why::Merge) {
            let open = self.not_passed()?;
            for (why, id) in all.iter().filter(|(why, _)| *why == Why::Merge) {
                let Some((by, at)) = self.done_by(id)? else {
                    continue;
                };
                if open.iter().any(|(t, w, a)| t != id && *w == by && *a <= at) {
                    out.remove(&(*why, id.clone()));
                }
            }
        }
        Ok(out.into_iter().collect())
    }

    /// The tasks handed in and not passed now, each with who handed it in and when, once a done.
    /// 合回 of a later task of the same seat brings that work with it, for one branch holds both,
    /// and is refused (`brings_unreviewed`) until it is passed: nobody is asked to press it before.
    /// One accepted or put aside is no longer waited for: the refusal says whose work it is.
    fn not_passed(&self) -> aib_store::Result<Vec<(String, String, String)>> {
        let mut out = Vec::new();
        for t in self.tasks.iter().filter(|t| !self.aside(t)) {
            if self.db.done(t)? || merge_state(self.db, t, None)?.lit {
                continue;
            }
            let tickets = self.db.tickets_of(t)?;
            let done = TicketKind::Done.as_str();
            for d in tickets.into_iter().filter(|d| d.kind == done) {
                let checks = self.db.check(&d.id)?.map(|c| c.checks);
                out.push((t.clone(), writer_of_done(&d, checks.as_deref()), d.at));
            }
        }
        Ok(out)
    }

    /// What the person is to do before `seat` can claim `id`: the round, something to do under
    /// what it needs, somebody to write or to review it, its merge or what is done in place of one.
    /// `from`: the folder kept for the project, and where the seats' copies came off.
    fn needs_of(
        &self,
        seat: &str,
        id: &str,
        from: (Option<&FolderRow>, CameOff<'_>),
    ) -> aib_store::Result<Vec<(Why, String)>> {
        let (kept, came_off) = from;
        let up: Vec<&str> = self.up(id).iter().map(|i| i.id.as_str()).collect();
        let mut out = Vec::new();
        for p in self.view.prereqs.iter().filter(|p| p.active) {
            if !up.contains(&p.item.as_str()) {
                continue;
            }
            if self.round {
                return Ok(vec![(Why::Round, p.item.clone())]);
            }
            let under = self.under(&p.needs);
            if under.is_empty() {
                out.push((Why::Empty, p.needs.clone()));
            }
            for t in under {
                let s = spot_of(self.db, self.snap, t)?;
                if s.kind.as_deref() != Some(LOOKBACK) {
                    if self.db.writer(t)?.is_none() {
                        out.push((Why::Writer, t.clone()));
                    }
                    continue;
                }
                let by = self.done_by(t)?.map(|(by, _)| by).filter(|by| by != seat);
                let Some(by) = by else { continue };
                let waits = self.there_for(seat, t, &s)?;
                // merged, or to be, into another folder than the one this seat's copy came off
                let passed = matches!(waits, None | Some(Waits::Person(Why::Merge)));
                if passed && apart_of(&came_off(&by)?, &came_off(seat)?) {
                    out.push((Why::MergeNotHere, t.clone()));
                } else if let Some(Waits::Person(why)) = waits {
                    let never = why == Why::Merge && never_here(&by, kept, came_off)?;
                    let why = if never { Why::MergeNotHere } else { why };
                    out.push((why, t.clone()));
                }
            }
        }
        Ok(out)
    }

    /// Who wrote what 合回 is lit for and has not merged. Accepted or not: until it is merged the
    /// work is in its writer's own copy, and nobody else has it.
    fn to_merge(&self, id: &str) -> aib_store::Result<Option<String>> {
        let Some((by, at)) = self.done_by(id)? else {
            return Ok(None);
        };
        if self.merged_after(id, &at) || !merge_state(self.db, id, None)?.lit {
            return Ok(None);
        }
        Ok(Some(by))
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
        // this done is tested first (`dev_flow_steps::to_be_tested`)
        if self.queued(id, &s).is_some_and(|w| w.why == WAIT_AGAIN) {
            return Ok(None);
        }
        if self.held(id, cell)?.is_some() {
            return Ok(None);
        }
        let about = match kind {
            // nobody writes it now: no review of its plan is taken until somebody does
            REVIEW_PLAN if self.db.writer(id)?.is_none() => None,
            REVIEW_PLAN => {
                let claim = TicketKind::Claim.as_str();
                let all = self.db.tickets_of(id)?;
                all.into_iter()
                    .rev()
                    .find(|t| t.kind == claim)
                    .map(|t| t.id)
            }
            REVIEW | LOOKBACK if self.came_to_review(id)? || self.early(id)? => {
                self.done_waits(seat, id, kind)?
            }
            _ => None,
        };
        Ok(about.map(|about| CallKey {
            item: id.to_owned(),
            act: DO_REVIEW.to_owned(),
            about: Some(about),
            step: s.step,
        }))
    }

    /// Who the review of `id`'s latest done waits for, while its small item's review began and
    /// 合回 is not lit; none: nothing of it is in review. One with its tester, or on its way
    /// there, is in review too (2.4.6 做法 r9 §3): the head under test is the same tree's.
    fn in_review(&self, id: &str) -> aib_store::Result<Option<InReview>> {
        let s = spot_of(self.db, self.snap, id)?;
        if !self.aside(id) {
            let waits = match self.testing(id, &s)? {
                Some(Testing::In) => Some(Waits::Tester),
                Some(Testing::Ask) => Some(Waits::Receipt),
                Some(Testing::Waits(waits)) => Some(waits),
                Some(Testing::Failed) | None => None,
            };
            if let Some(waits) = waits {
                return Ok(Some(InReview {
                    unit: self.unit(id),
                    waits,
                    early: true,
                }));
            }
        }
        let kind = s.kind;
        let there = matches!(kind.as_deref(), Some(REVIEW | LOOKBACK));
        if !there || self.aside(id) || merge_state(self.db, id, None)?.lit {
            return Ok(None);
        }
        let early = !self.came_to_review(id)?;
        if early && !self.early(id)? {
            return Ok(None);
        }
        let need = crate::dev_flow_steps::REVIEWS_NEEDED;
        Ok(Some(InReview {
            unit: self.unit(id),
            waits: self.review_waits(id, need)?,
            early,
        }))
    }

    /// 2.4.5 B 做法 r9 §1: the done of `id`, in 回頭看, is reviewed before its small item is all
    /// handed in. Somebody waits for it ([`Project::waited_for`]); or the same seat wrote it and a
    /// done somebody waits for, having claimed it before that one was handed in: 合回 of that one
    /// may bring this one's commits, and is refused while nobody passed them. Read from the file
    /// of the flow alone: no git, and a busy seat changes nothing. Wider than what 合回 will find
    /// it brings: a review too many, never one too few.
    fn early(&self, id: &str) -> aib_store::Result<bool> {
        let s = spot_of(self.db, self.snap, id)?;
        if s.kind.as_deref() != Some(LOOKBACK) || !s.reviewed {
            return Ok(false);
        }
        if self.waited_for(id)? {
            return Ok(true);
        }
        let Some((by, at)) = self.done_by(id)? else {
            return Ok(false);
        };
        if self.merged_after(id, &at) {
            return Ok(false);
        }
        let claim = Some(TicketKind::Claim.as_str());
        let mut moves = self.snap.moves.iter();
        let first = moves.position(|m| m.item == id && m.ticket_kind.as_deref() == claim);
        let Some(claimed) = first else {
            return Ok(false);
        };
        let done = Some(TicketKind::Done.as_str());
        let active = self.view.prereqs.iter().filter(|p| p.active);
        let needed: HashSet<&str> = active.map(|p| p.needs.as_str()).collect();
        for x in needed.into_iter().filter(|x| *x != id) {
            let mut moves = self.snap.moves.iter();
            let handed = moves.rposition(|m| m.item == x && m.ticket_kind.as_deref() == done);
            if handed.is_some_and(|h| claimed < h)
                && self.done_by(x)?.is_some_and(|(w, _)| w == by)
                && self.waited_for(x)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether another seat waits for the done of the task `id` (做法 r7 §3): it is handed in and
    /// not merged since, and a task nobody claimed yet, or an item above that one, needs this very
    /// task (not its small item); that task is not put aside and another seat than the done's
    /// is named to write it.
    fn waited_for(&self, id: &str) -> aib_store::Result<bool> {
        let needs = |p: &&aib_store::flow::PrereqRow| p.active && p.needs == id;
        let of: Vec<&str> = self
            .view
            .prereqs
            .iter()
            .filter(needs)
            .map(|p| p.item.as_str())
            .collect();
        if of.is_empty() || self.aside(id) {
            return Ok(false);
        }
        let kind = spot_of(self.db, self.snap, id)?.kind;
        if !matches!(kind.as_deref(), Some(REVIEW | LOOKBACK)) {
            return Ok(false);
        }
        let Some((by, at)) = self.done_by(id)? else {
            return Ok(false);
        };
        if self.merged_after(id, &at) {
            return Ok(false);
        }
        for t in self.tasks() {
            let under = self.up(t).iter().any(|i| of.contains(&i.id.as_str()));
            if !under || t == id || self.aside(t) {
                continue;
            }
            if spot_of(self.db, self.snap, t)?.step.is_none()
                && self.db.writer(t)?.is_some_and(|w| w != by)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether `id` has its own `merged` mark since `at`.
    pub(crate) fn merged_after(&self, id: &str, at: &str) -> bool {
        let mut of = self.merged.iter().filter(|m| m.item == id);
        of.any(|m| m.at.as_str() >= at)
    }

    /// The latest done of `id`, in a cell of `kind`, while it waits for `seat`'s review. Lit in
    /// 審成果 by a change of the review list (a seat that passed it named again), no
    /// ticket moved it: the seat that passed it last reviews it once more, which does.
    fn done_waits(&self, seat: &str, id: &str, kind: &str) -> aib_store::Result<Option<String>> {
        let Some(done) = self.db.latest_done(id)? else {
            return Ok(None);
        };
        if done.who == seat || self.head_moved(id, kind, Some(&done.id))? {
            return Ok(None);
        }
        let m = merge_state(self.db, id, None)?;
        if m.lit {
            let last = m.passed.last().is_some_and(|s| s == seat);
            return Ok((kind == REVIEW && last).then_some(done.id));
        }
        let waits = m.writer.as_deref() != Some(seat);
        Ok((waits && m.waiting.iter().any(|w| w == seat)).then_some(done.id))
    }

    /// A task of the small item came to 審成果 with this one's latest hand-in or after it, or was
    /// there at that hand-in (handed in again, or added or brought back meanwhile): every done of
    /// the small item is in that review (2.2 r3).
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
        // the tasks in 審成果 as the steps go
        let mut there: HashSet<&str> = HashSet::new();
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
                there.insert(&m.item);
            } else {
                there.remove(m.item.as_str());
            }
            if handed == Some(i) && !there.is_empty() {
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
            unit: "u1".to_owned(),
            step: (moved > 0).then(|| format!("s{moved}")),
            moved,
            ask,
            in_code,
            in_plan,
            passed_on: false,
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
        pick(mine, on, &[]).map(|k| (k.item, k.act))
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
        assert_eq!(
            picked(&all, &[]),
            call("a", DO_DONE),
            "reason: not_in_hand_first"
        );
        assert_eq!(
            picked(&all[..3], &[]),
            call("b", DO_DONE),
            "reason: not_back_first"
        );
        assert_eq!(picked(&all[..2], &[]), call("l", DO_LOOKBACK));
        assert_eq!(picked(&all[..1], &[]), call("n", DO_CLAIM));
        let two = [look("l2", 9), look("l1", 4)];
        assert_eq!(
            picked(&two, &[]),
            call("l1", DO_LOOKBACK),
            "reason: not_the_first_reached"
        );
        assert_eq!(picked(&[], &[]), Err(Waits::Nothing));
    }

    // DNW2 (T14, aeb5c r2) a claim called stays called when one before it is named; and the one
    // sent back it works on stays when another comes back
    #[test]
    fn what_it_is_called_to_stays_while_it_can_be_handed_in() {
        let on = pick(&[new("b")], &[], &[]).expect("b");
        let both = [new("a"), new("b")];
        assert_eq!(picked(&both, &[]), call("a", DO_CLAIM));
        let on = [on];
        assert_eq!(
            picked(&both, &on),
            call("b", DO_CLAIM),
            "reason: called_to_another"
        );
        // not to be claimed any more: the first one again
        let gone = [new("a"), at("b", 0, Ask::Rest)];
        assert_eq!(picked(&gone, &on), call("a", DO_CLAIM));
        let later = at("c", 7, Ask::Back(DO_DONE));
        let on = [pick(std::slice::from_ref(&later), &[], &[]).expect("c")];
        let backs = [at("d", 3, Ask::Back(DO_DONE)), later];
        assert_eq!(picked(&backs, &[]), call("d", DO_DONE));
        assert_eq!(
            picked(&backs, &on),
            call("c", DO_DONE),
            "reason: pulled_off_its_work"
        );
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
        assert_eq!(
            picked(&[aside.clone(), new("n")], &[]),
            Err(Waits::Person(Why::Aside))
        );
        aside.passed_on = true;
        let off = Waits::Person(Why::TakeOff);
        assert_eq!(
            picked(&[aside.clone(), new("n")], &[]),
            Err(off),
            "reason: add_back_asked"
        );
        aside.project = "p2".to_owned();
        assert_eq!(picked(&[aside, new("n")], &[]), call("n", DO_CLAIM));
    }

    // DNW5 (T14b, r5 §2) a claim whose 要先有 is not there is not called, the next one is; none
    // left: what is waited for, the person before another seat's work
    #[test]
    fn a_claim_waits_for_what_it_needs() {
        let needs = |i: &str, w| at(i, 0, Ask::Claim { unmet: Some(w) });
        let some = [needs("a", Waits::Needs), new("b")];
        assert_eq!(
            picked(&some, &[]),
            call("b", DO_CLAIM),
            "reason: needs_not_looked_at"
        );
        assert_eq!(picked(&some[..1], &[]), Err(Waits::Needs));
        let merge = Waits::Person(Why::Merge);
        let two = [needs("a", Waits::Needs), needs("b", merge)];
        assert_eq!(picked(&two, &[]), Err(merge));
        assert_eq!((merge.as_str(), merge.why()), ("person", Some("merge")));
    }

    // DNW7 (aeb5c r5 M1) a done in review: no task of another small item is claimed, in any
    // project (one tree a seat); one of the same small item is; reviewed, the next is called
    #[test]
    fn another_small_item_is_not_begun_while_a_done_is_in_review() {
        let sent = held("a", 4, Waits::Review, false);
        let of = |mine: &[Mine], waits| {
            let unit = "u1".to_owned();
            let early = false;
            pick(mine, &[], &[InReview { unit, waits, early }]).map(|k| (k.item, k.act))
        };
        let mut next = new("n");
        next.unit = "u2".to_owned();
        let two = [sent.clone(), next.clone()];
        assert_eq!(
            of(&two, Waits::Review),
            Err(Waits::Review),
            "reason: the_head_moves_on"
        );
        next.project = "p2".to_owned();
        let two = [sent.clone(), next.clone()];
        assert_eq!(of(&two, Waits::Review), Err(Waits::Review));
        assert_eq!(of(&[sent, new("b")], Waits::Review), call("b", DO_CLAIM));
        // the seat that wrote it is named to write it no more: its tree is the same one
        assert_eq!(of(&[next], Waits::Review), Err(Waits::Review));
        // nobody to review it: the person is waited for, not a seat
        let nobody = Waits::Person(Why::Reviewers);
        assert_eq!(of(&two, nobody), Err(nobody));
        assert_eq!(picked(&two, &[]), call("n", DO_CLAIM));
    }

    // DNW6 (§4) every act a call names is a `do` of the seat's tool
    #[test]
    fn every_act_called_is_a_do_of_the_tool() {
        for act in [DO_CLAIM, DO_DONE, DO_REVIEW, DO_LOOKBACK, DO_REPORT] {
            let known = crate::dev_flow_tool::DOS.iter().any(|d| d.name == act);
            assert!(known, "reason: {act} is no do");
        }
        // asked for with another tool, which its words name
        let mut dos = crate::dev_flow_tool::DOS.iter();
        assert!(dos.all(|d| d.name != DO_RECEIPT));
    }
}
