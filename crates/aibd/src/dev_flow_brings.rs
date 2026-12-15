//! FLOW 2.4.5 B (做法 r8 §1; afb95 2de0bc92223ea8ad, 20ee79eb206bd8ad; 18992): 合回 merges the head
//! the reviews passed, and what that head brings with it is passed too.
//!
//! A merge of a head brings every commit under it the author's folder does not have, and a seat
//! stacks its tasks on one branch. So each of those commits is given to the tasks it can be of,
//! and every one of them has to be passed:
//!
//! - **Marks** ([`FlowDb::seat_marks`]): the heads kept at a seat's claims and dones, in the
//!   order written, of every project and whatever became of the item since (L3).
//! - **Segments** ([`segments`]): between two marks of a seat. The commits of one are of every
//!   task that was in the seat's hand at any time in it (claimed and not handed in, or sent back)
//!   and of the one handed in at its end: which commit is whose cannot be told (r8 §1 2, L1).
//! - A commit is held to the segments of **every** seat, not only of who wrote the task (L2).
//! - A task passed ([`Passed`]): 合回 is lit for it, and the head it is lit on is under the head
//!   merged or in the author's folder already (afb95 M1). That speaks for the commits under that
//!   head and no other (afb95 e7b362852c646b50 M1): the half a seat left of a task given to
//!   another, or a send-back's work rewritten since, is passed by nobody.
//! - What a seat rewrote between two marks can be of every task it ever claimed: merged once all
//!   of them are passed and each commit is under the lit head of one of them, after its first
//!   claim (L1).
//! - What a seat made with nothing in hand, or left of a task given to another, is merged only
//!   as shown (r10a): the next task it claimed is passed on a done of its own, and that done lists
//!   the commit itself ([`early`]: its reviewers were asked to read it too). The task it claimed
//!   given to another seat before it was handed in, the one after it lists them (aeb5c on
//!   28938b4e7 L3); listed on a done that only waits for its passes, they wait for that task (L4).
//! - What no segment holds is listed, not refused: it was there before the flow, or it is of a
//!   seat that took it up and has not handed it in (L3, a limit: no mark says whose it is).
//!
//! It only reads: the file, and git in the author's repository (`seat_worktree::graph_of`).

use crate::dev_flow_steps::merge_state;
use crate::dev_flow_tickets::early_of;
use crate::seat_worktree::{graph_of, Graph};
use aib_store::flow::marks::{MarkOf, SeatMark};
use aib_store::flow::FlowDb;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The most commits an answer names one by one.
const NAMED: usize = 20;

/// The most commits of no seat a done lists; those over it are said at the merge.
const UNMARKED_LISTED: usize = 200;

/// The work 合回 is asked for: AIB's own words, never a page's (afb95 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewed {
    pub item: String,
    /// The item's latest done.
    pub done: String,
    /// The head the passes are on: the one merged.
    pub head: String,
    /// The seat whose work it is.
    pub writer: String,
}

/// Why nothing is merged: the code of the answer, its words and more fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: &'static str,
    pub more: Value,
}

/// What a seat did between two marks of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub seat: String,
    /// None: from the seat's first work on.
    pub from: Option<String>,
    pub to: String,
    /// Every task its commits can be of.
    pub items: BTreeSet<String>,
    /// Every task the seat had claimed or handed in by its end.
    pub ever: BTreeSet<String>,
    /// Nothing was in the seat's hand but tasks given to another seat since, if any.
    pub loose: bool,
    /// The task claimed at its end; given to another seat before this one handed it in, the task
    /// of this seat whose done lists the commits in its place (`Hand::moved`).
    pub claim: Option<String>,
}

/// What a task stands passed on: the head 合回 is lit on, and the commits its done lists as
/// there before its claim ([`early`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lit {
    pub head: String,
    /// The seat whose done it is.
    pub writer: String,
    pub early: Vec<String>,
    /// Not passed yet: handed in, and 合回 is not lit for it.
    pub waits: bool,
}

/// A commit there before a task's claim that is of no task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Early {
    pub commit: String,
    /// The seat that made it; none: no mark says whose it is.
    pub seat: Option<String>,
}

/// The heads of the first claim of `item`, anybody's and `seat`'s (N2), what a move of the project
/// let go of left out ([`crate::dev_flow_folder::first_claim`]); none: one of the two has
/// no head kept, so where its work begins is not known.
fn first_heads<'a>(marks: &'a [SeatMark], item: &str, seat: &str) -> Option<[&'a str; 2]> {
    let mut claims = marks
        .iter()
        .filter(|m| m.of == MarkOf::Claim && m.item == item && !m.let_go);
    let first = claims.clone().next()?.head.as_deref()?;
    let own = claims.find(|m| m.seat == seat)?.head.as_deref()?;
    Some([first, own])
}

/// A seat as the marks are read: what it has in hand, what it had in hand since its last head.
#[derive(Default)]
struct Hand {
    last: Option<String>,
    now: BTreeSet<String>,
    since: BTreeSet<String>,
    ever: BTreeSet<String>,
    /// Of `since`: there only as a task given to another seat.
    away: BTreeSet<String>,
    /// The tasks it claimed and no other seat has claimed since, the last claimed last.
    claims: Vec<String>,
    /// The segments (by place) whose task at the end was given to another seat before this one
    /// handed it in: its next claim lists them, or its last task handed in again (aeb5c on
    /// 28938b4e7 L3).
    moved: Vec<usize>,
}

impl Hand {
    /// `item` is the task whose done lists what [`Self::moved`] holds.
    fn settle(&mut self, out: &mut [Segment], item: &str) {
        for n in self.moved.drain(..) {
            out[n].claim = Some(item.to_owned());
        }
    }

    /// `item`, claimed by another seat, is this one's (`seat`) no more.
    fn give_away(&mut self, out: &mut [Segment], seat: &str, item: &str) {
        self.claims.retain(|c| c != item);
        if !self.now.remove(item) {
            return;
        }
        // there already: a mark of it had no head, so what it changed is not known
        if self.since.insert(item.to_owned()) {
            self.away.insert(item.to_owned());
        }
        let ends = |s: &Segment| s.loose && s.seat == seat && s.claim.as_deref() == Some(item);
        let of = out.iter().enumerate().filter(|(_, s)| ends(s));
        self.moved.extend(of.map(|(n, _)| n));
        let open = self.claims.iter().rev().find(|c| self.now.contains(*c));
        if let Some(next) = open.cloned() {
            self.settle(out, &next);
        }
    }
}

/// The segments of every seat. Nothing in hand before its first mark: what is there is not the
/// flow's, so no segment. A mark with no head ends none: what it changed counts in the next.
pub fn segments(marks: &[SeatMark]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut seats: BTreeMap<&str, Hand> = BTreeMap::new();
    for m in marks {
        if m.of == MarkOf::Claim {
            // given to another seat: the one before has it in hand no more
            for (s, h) in seats.iter_mut().filter(|(s, _)| **s != m.seat) {
                h.give_away(&mut out, s, &m.item);
            }
        }
        let h = seats.entry(&m.seat).or_default();
        h.ever.insert(m.item.clone());
        h.away.remove(&m.item);
        if m.of != MarkOf::Claim {
            h.since.insert(m.item.clone());
        }
        if let Some(to) = &m.head {
            let items: BTreeSet<String> = h.now.union(&h.since).cloned().collect();
            if h.last.is_some() || !items.is_empty() {
                out.push(Segment {
                    loose: items.is_subset(&h.away),
                    claim: (m.of == MarkOf::Claim).then(|| m.item.clone()),
                    seat: m.seat.clone(),
                    from: h.last.replace(to.clone()),
                    to: to.clone(),
                    items,
                    ever: h.ever.clone(),
                });
            } else {
                h.last = Some(to.clone());
            }
            h.since.clear();
            h.away.clear();
        } else {
            h.since.insert(m.item.clone());
        }
        match m.of {
            MarkOf::Done => h.now.remove(&m.item),
            MarkOf::Claim | MarkOf::Back => h.now.insert(m.item.clone()),
        };
        if m.of == MarkOf::Claim {
            h.claims.retain(|c| *c != m.item);
            h.claims.push(m.item.clone());
        }
        if m.of != MarkOf::Back && h.claims.last() == Some(&m.item) {
            h.settle(&mut out, &m.item);
        }
    }
    for h in seats.values_mut() {
        if let Some(last) = h.claims.last().cloned() {
            h.settle(&mut out, &last);
        }
    }
    out
}

/// A task's commits under the head merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Of {
    /// The task's, or the seat's.
    pub id: String,
    pub commits: Vec<String>,
}

/// What a head brings that is not passed, and what it brings that is nobody's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Brings {
    /// Tasks not passed, with the commits of theirs.
    pub items: Vec<Of>,
    /// Commits a seat made with no task in its hand.
    pub nobody: Vec<Of>,
    /// Commits of a seat that rewrote what it had handed in: whose they are cannot be told.
    pub rewritten: Vec<Of>,
    /// Commits of no segment: no mark says whose they are. They are merged.
    pub unmarked: Vec<String>,
}

/// The first [`NAMED`] commits, ten characters each.
fn short(c: &[String]) -> Vec<String> {
    let of = |s: &String| s.get(..10).unwrap_or(s).to_owned();
    c.iter().take(NAMED).map(of).collect()
}

impl Brings {
    pub fn clean(&self) -> bool {
        self.items.is_empty() && self.nobody.is_empty() && self.rewritten.is_empty()
    }

    /// `writer`: the seat whose work is merged; a rewritten part says whether it is that one's
    /// (`own`), or another seat's that comes with it (aeb5c on 70a5719a7 L4).
    pub fn json(&self, writer: &str) -> Value {
        let list = |v: &[Of], key: &str| -> Vec<Value> {
            v.iter()
                .map(|o| json!({ key: o.id, "n": o.commits.len(), "commits": short(&o.commits) }))
                .collect()
        };
        let mut rewritten = list(&self.rewritten, "seat");
        for r in &mut rewritten {
            r["own"] = json!(r["seat"] == writer);
        }
        json!({
            "items": list(&self.items, "item"),
            "nobody": list(&self.nobody, "seat"),
            "rewritten": rewritten,
            "unmarked": self.unmarked_json(),
        })
    }

    /// [`Self::unmarked`] as the answer of a merge says it too (N1).
    pub fn unmarked_json(&self) -> Value {
        json!({ "n": self.unmarked.len(), "commits": short(&self.unmarked) })
    }
}

/// What the passes of a task stand on, or will ([`Lit::waits`]); none: no done with a head.
pub type Passed<'a> = &'a dyn Fn(&str) -> Result<Option<Lit>, String>;

/// `left` without the commits a passed task's done lists under the head it is passed on.
fn unlisted(
    marks: &[SeatMark],
    g: &Graph,
    under: &HashSet<&str>,
    passed: Passed<'_>,
    left: &mut Vec<&str>,
) -> Result<(), String> {
    let mut asked = BTreeSet::new();
    for m in marks.iter().filter(|m| m.of == MarkOf::Claim && !m.let_go) {
        if left.is_empty() {
            break;
        }
        // its first claim: nothing is there before one that brings nothing
        let first = asked.insert(m.item.as_str());
        let there = m.head.as_deref().is_some_and(|h| under.contains(h));
        if !(first && there) {
            continue;
        }
        if let Some(l) = passed(&m.item)?.filter(|l| !l.waits) {
            let seen = g.under(&l.head);
            left.retain(|c| !(seen.contains(c) && l.early.iter().any(|e| e == *c)));
        }
    }
    Ok(())
}

/// What a done of `item` by `writer` at `head` lists (r10a, r10b): what that seat made with
/// nothing in hand before it claimed the task, taken from another seat or not (afb95 on 44092c195
/// L3), and the commits under the head `claim` of the task's first claim that no mark holds, but
/// those another task's passed done lists already.
pub fn early(
    (item, writer): (&str, &str),
    claim: &str,
    head: &str,
    marks: &[SeatMark],
    g: &Graph,
    passed: Passed<'_>,
) -> Result<Vec<Early>, String> {
    if let Some(h) = [claim, head].iter().find(|h| !g.known(h)) {
        return Err(format!("the head {h} is not there"));
    }
    let (under, brought) = (g.under(claim), g.under(head));
    let mut out: BTreeMap<&str, Option<String>> = BTreeMap::new();
    let mut placed: HashSet<&str> = HashSet::new();
    let kept = segments(marks);
    for s in kept.iter().filter(|s| g.known(&s.to)) {
        let from = s.from.as_deref().map(|f| g.under(f)).unwrap_or_default();
        let all = g.under(&s.to);
        let of = all.intersection(&brought).filter(|c| !from.contains(*c));
        let of: Vec<&str> = of.copied().collect();
        placed.extend(of.iter().copied());
        let here = s.claim.as_deref() == Some(item) && s.seat == writer;
        if here && s.loose {
            out.extend(of.into_iter().map(|c| (c, Some(s.seat.clone()))));
        }
    }
    let mut left: Vec<&str> = under.iter().copied().collect();
    left.retain(|c| !placed.contains(c));
    // not its own: handed in again, its reviewers are shown them again (afb95 on 44092c195 L2)
    let other = |i: &str| if i == item { Ok(None) } else { passed(i) };
    unlisted(marks, g, &under, &other, &mut left)?;
    left.sort_unstable();
    left.truncate(UNMARKED_LISTED);
    out.extend(left.into_iter().map(|c| (c, None)));
    let all = out.into_iter().map(|(c, seat)| Early {
        commit: c.to_owned(),
        seat,
    });
    Ok(all.collect())
}

/// The commits found not passed, by whose they are.
type Found = BTreeMap<String, BTreeSet<String>>;

fn add<'a>(to: &mut Found, id: &str, commits: impl Iterator<Item = &'a str>) {
    let commits: BTreeSet<String> = commits.map(str::to_owned).collect();
    if !commits.is_empty() {
        to.entry(id.to_owned()).or_default().extend(commits);
    }
}

fn listed(m: Found) -> Vec<Of> {
    m.into_iter()
        .map(|(id, c)| Of {
            id,
            commits: c.into_iter().collect(),
        })
        .collect()
}

/// What merging `head`, the work of the seat `writer`, brings into the folder `g` was read of.
/// An error: something could not be read, and nothing is merged.
pub fn weigh(
    head: &str,
    writer: &str,
    marks: &[SeatMark],
    g: &Graph,
    passed: Passed<'_>,
) -> Result<Brings, String> {
    let segments = segments(marks);
    if !g.fresh(head) {
        return Err(format!("{head} is not a commit to merge"));
    }
    let brought = g.under(head);
    // the head a task is lit on, when it is under the head merged or in the author's folder
    let is = |h: &str| brought.contains(h) || (g.known(h) && !g.fresh(h));
    let there = |l: &Lit| is(&l.head);
    let handed = |item: &str| -> Result<Option<Lit>, String> { Ok(passed(item)?.filter(there)) };
    let lit = |item: &str| handed(item).map(|l| l.filter(|l| !l.waits));
    let mut placed: HashSet<&str> = HashSet::new();
    let (mut items, mut nobody, mut rewritten) = (Found::new(), Found::new(), Found::new());
    for s in &segments {
        if !g.known(&s.to) {
            if s.seat == writer {
                return Err(format!("the head {} of {} is not there", s.to, s.seat));
            }
            // not in the repository: nothing here can hold it
            continue;
        }
        let mut mine: HashSet<&str> = g.under(&s.to).intersection(&brought).copied().collect();
        let mut moved = false;
        if let Some(from) = &s.from {
            if !g.known(from) && s.seat == writer {
                return Err(format!("the head {from} of {} is not there", s.seat));
            }
            let had = g.under(from);
            mine.retain(|c| !had.contains(c));
            // what it stands on is not what the mark before was: the seat rewrote it
            moved = g.fresh(from) && !g.under(&s.to).contains(from.as_str());
        }
        if mine.is_empty() {
            continue;
        }
        placed.extend(mine.iter().copied());
        if s.loose && !moved {
            let to = s.claim.as_deref().map(handed).transpose()?.flatten();
            let shown = to.filter(|l| l.writer == s.seat).unwrap_or_default();
            let under = g.under(&shown.head);
            let of = |c: &&str| under.contains(c) && shown.early.iter().any(|e| e == *c);
            if let Some(i) = s.claim.as_ref().filter(|_| shown.waits) {
                // listed, and only its passes are missing: handed in again it would say no more
                // (aeb5c on 28938b4e7 L4)
                add(&mut items, i, mine.iter().copied().filter(of));
            }
            mine.retain(|c| !of(c));
        }
        // every commit under the head its task is lit on (afb95 e7b362852c646b50 M1)
        for i in &s.items {
            let h = lit(i)?;
            let seen = h.as_ref().map(|h| g.under(&h.head)).unwrap_or_default();
            // given to another seat and passed without these: no pass of it will hold them
            let (to, id) = if s.loose && h.is_some() {
                (&mut nobody, &s.seat)
            } else {
                (&mut items, i)
            };
            add(to, id, mine.iter().copied().filter(|c| !seen.contains(c)));
        }
        if moved {
            let (mut all, mut seen) = (true, HashSet::new());
            for i in &s.ever {
                let Some(h) = lit(i)? else {
                    all = false;
                    continue;
                };
                let first = first_heads(marks, i, &s.seat);
                let Some(first) = first.filter(|f| f.iter().all(|f| g.known(f))) else {
                    continue;
                };
                let had: HashSet<&str> = first.iter().flat_map(|f| g.under(f)).collect();
                let shown = g.under(&h.head);
                let of = mine.iter().copied();
                seen.extend(of.filter(|c| shown.contains(c) && !had.contains(c)));
            }
            let left = mine.iter().copied();
            add(
                &mut rewritten,
                &s.seat,
                left.filter(|c| !all || !seen.contains(c)),
            );
        } else if s.items.is_empty() {
            add(&mut nobody, &s.seat, mine.iter().copied());
        }
    }
    let mut unmarked: Vec<&str> = brought
        .iter()
        .filter(|c| !placed.contains(*c))
        .copied()
        .collect();
    unlisted(marks, g, &brought, &lit, &mut unmarked)?;
    unmarked.sort_unstable();
    let unmarked = unmarked.into_iter().map(str::to_owned).collect();
    Ok(Brings {
        items: listed(items),
        nobody: listed(nobody),
        rewritten: listed(rewritten),
        unmarked,
    })
}

/// The marks of the file and the [`Graph`] of their heads and of `also`.
fn read(
    db: &FlowDb,
    also: &[&str],
    base: &Path,
    hooks: &Path,
) -> Result<(Vec<SeatMark>, Graph), String> {
    let mut marks = db.seat_marks().map_err(|e| e.to_string())?;
    crate::dev_flow_folder::mark_let_go(db, &mut marks).map_err(|e| e.to_string())?;
    let mut heads: Vec<&str> = marks.iter().filter_map(|m| m.head.as_deref()).collect();
    heads.extend(also);
    heads.sort_unstable();
    heads.dedup();
    let g = graph_of(base, hooks, &heads)?;
    Ok((marks, g))
}

/// What each task stands passed on in the file, each read once.
fn passed_in(db: &FlowDb) -> impl Fn(&str) -> Result<Option<Lit>, String> + '_ {
    let seen = std::cell::RefCell::new(HashMap::<String, Option<Lit>>::new());
    move |item: &str| {
        if let Some(h) = seen.borrow().get(item) {
            return Ok(h.clone());
        }
        // an item no longer in the tree still answers by its tickets; none of them: not passed
        let m = merge_state(db, item, None).map_err(|e| e.to_string())?;
        let h = match (m.head, m.done, m.writer) {
            (Some(head), Some(done), Some(writer)) => {
                // that done's own list; one with none lists nothing
                let check = db.check(&done).map_err(|e| e.to_string())?;
                let early = check.and_then(|c| early_of(&c.checks)).unwrap_or_default();
                Some(Lit {
                    head,
                    writer,
                    early,
                    waits: !m.lit,
                })
            }
            _ => None,
        };
        seen.borrow_mut().insert(item.to_owned(), h.clone());
        Ok(h)
    }
}

/// [`weigh`] of `want` in the author's repository at `base` (after `repo_safe`), from the file
/// as it is now.
pub fn brings(db: &FlowDb, want: &Reviewed, base: &Path, hooks: &Path) -> Result<Brings, String> {
    let (marks, g) = read(db, &[&want.head], base, hooks)?;
    weigh(&want.head, &want.writer, &marks, &g, &passed_in(db))
}

/// [`early`] in the author's repository at `base` (after `repo_safe`), as it is now.
pub fn early_now(
    db: &FlowDb,
    of: (&str, &str),
    claim: &str,
    head: &str,
    base: &Path,
    hooks: &Path,
) -> Result<Vec<Early>, String> {
    let (marks, g) = read(db, &[claim, head], base, hooks)?;
    early(of, claim, head, &marks, &g, &passed_in(db))
}

/// Asked twice by 合回 while it holds the folder, the last time just before git merges (afb95 2,
/// L3): the same done is the item's latest, lit on the same head, no rollback of the project
/// runs, and all it brings is passed. What it brings: merge it.
pub fn check(
    db: &FlowDb,
    want: &Reviewed,
    base: &Path,
    hooks: &Path,
) -> Result<Result<Brings, Refusal>, String> {
    let text = |e: aib_store::StoreError| e.to_string();
    let m = merge_state(db, &want.item, None).map_err(text)?;
    let same = m.done.as_deref() == Some(&*want.done) && m.head.as_deref() == Some(&*want.head);
    if !(m.lit && same) {
        return Ok(Err(Refusal {
            code: "merge_not_ready",
            message: "合回 is lit only when enough other seats passed this head",
            more: json!({ "review": m.json() }),
        }));
    }
    let project = db.item(&want.item).map_err(text)?.map(|i| i.project);
    let Some(project) = project else {
        return Err(format!("{} is not in the tree", want.item));
    };
    if db.rollback_running(&project).map_err(text)?.is_some() {
        return Ok(Err(Refusal {
            code: "rollback_running",
            message: "a rollback of this project runs; nothing is merged until it ends",
            more: json!({}),
        }));
    }
    let b = brings(db, want, base, hooks)?;
    if b.clean() {
        return Ok(Ok(b));
    }
    Ok(Err(Refusal {
        code: "brings_unreviewed",
        message: "merging it would bring work nobody passed; nothing merged",
        more: json!({ "brings": b.json(&want.writer) }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "seat_w";
    const O: &str = "seat_o";

    fn m(of: MarkOf, item: &str, seat: &str, head: &str) -> SeatMark {
        SeatMark {
            of,
            item: item.into(),
            seat: seat.into(),
            head: (!head.is_empty()).then(|| head.to_owned()),
            let_go: false,
        }
    }

    fn claim(item: &str, head: &str) -> SeatMark {
        m(MarkOf::Claim, item, W, head)
    }

    fn done(item: &str, head: &str) -> SeatMark {
        m(MarkOf::Done, item, W, head)
    }

    fn back(item: &str) -> SeatMark {
        m(MarkOf::Back, item, W, "")
    }

    /// Commits as `child<parent parent`, the author's folder at `base`.
    fn graph(lines: &[&str]) -> Graph {
        let parents = lines.iter().map(|l| {
            let (c, p) = l.split_once('<').expect("child<parents");
            let p = p.split_whitespace().map(str::to_owned).collect();
            (c.to_owned(), p)
        });
        Graph::new(parents.collect(), ["base".to_owned()].into())
    }

    /// `head` of `W` weighed with `lit` (task, head its passes are on).
    fn of(head: &str, marks: &[SeatMark], g: &Graph, lit: &[(&str, &str)]) -> Brings {
        listing(head, marks, g, lit, &[])
    }

    /// [`of`], each task's done listing the commits `early` has for it.
    fn listing(
        head: &str,
        marks: &[SeatMark],
        g: &Graph,
        lit: &[(&str, &str)],
        early: &[(&str, &str)],
    ) -> Brings {
        weigh(head, W, marks, g, &stands(lit, early)).expect("weigh")
    }

    fn stands<'a>(
        lit: &'a [(&'a str, &'a str)],
        early: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Result<Option<Lit>, String> + 'a {
        move |i: &str| {
            let of = early.iter().filter(|(t, _)| *t == i);
            let early: Vec<String> = of.map(|(_, c)| (*c).to_owned()).collect();
            let h = lit.iter().find(|(t, _)| *t == i);
            Ok(h.map(|(_, h)| Lit {
                head: (*h).to_owned(),
                writer: W.to_owned(),
                early,
                waits: false,
            }))
        }
    }

    fn names(v: &[Of]) -> Vec<&str> {
        v.iter().map(|o| o.id.as_str()).collect()
    }

    // DNW-B1 (afb95 M1) task 1 sent back, 2 stacked on it and passed, 1 repaired after 2 and
    // passed: 合回 of 2 would bring the 1 that was sent back; 合回 of 1 brings both as passed
    #[test]
    fn a_task_passed_on_a_head_not_brought_is_not_passed() {
        let marks = [
            claim("1", "base"),
            done("1", "d1"),
            back("1"),
            claim("2", "d1"),
            done("2", "d2"),
            done("1", "e1"),
        ];
        let g = graph(&["d1<base", "d2<d1", "e1<d2"]);
        let lit = [("1", "e1"), ("2", "d2")];
        let two = of("d2", &marks, &g, &lit);
        assert_eq!(
            names(&two.items),
            ["1"],
            "reason: the_sent_back_work_merged"
        );
        assert!(of("e1", &marks, &g, &lit).clean(), "reason: stuck");
    }

    // DNW-B2 (18992 M1, afb95 M2) 1 handed in again with 2's commits in between: both have to be
    // passed; nothing committed for 2 before it: 1 alone
    #[test]
    fn a_segment_is_of_every_task_in_hand() {
        let marks = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "d1"),
            back("1"),
            done("1", "e1"),
        ];
        let g = graph(&["d1<base", "x<d1", "e1<x"]);
        let one = of("e1", &marks, &g, &[("1", "e1")]);
        assert_eq!(names(&one.items), ["2"], "reason: merged_with_one_passed");
        assert_eq!(one.items[0].commits, ["e1", "x"]);
        // handed in again with no commit since 2 was claimed
        let g = graph(&["d1<base"]);
        let marks = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "d1"),
            back("1"),
            done("1", "d1"),
        ];
        assert!(of("d1", &marks, &g, &[("1", "d1")]).clean());
    }

    // DNW-B3 (afb95 r8 L1) 1 merged, then sent back while the seat does 2: 2's commits can be a
    // half of 1's repair
    #[test]
    fn a_task_sent_back_in_the_middle_counts() {
        let marks = [
            claim("1", "base"),
            done("1", "base"),
            claim("2", "base"),
            back("1"),
            done("2", "d2"),
        ];
        let g = graph(&["d2<base"]);
        let two = of("d2", &marks, &g, &[("2", "d2")]);
        assert_eq!(names(&two.items), ["1"], "reason: a_half_repair_merged");
    }

    // DNW-B4 (afb95 r8 L2) another seat's work taken in after the claim is held to its task too
    #[test]
    fn another_seats_work_taken_in_is_held_to_its_task() {
        let marks = [
            m(MarkOf::Claim, "c", O, "base"),
            claim("1", "base"),
            m(MarkOf::Done, "c", O, "o2"),
            done("1", "w1"),
        ];
        // the writer merged o1, the other seat's work before it was handed in
        let g = graph(&["o1<base", "o2<o1", "w1<base o1"]);
        let one = of("w1", &marks, &g, &[("1", "w1")]);
        assert_eq!(names(&one.items), ["c"], "reason: anothers_work_merged");
        assert_eq!(one.items[0].commits, ["o1"]);
        // passed, but on a head that is not brought
        let lit = [("1", "w1"), ("c", "o2")];
        assert_eq!(names(&of("w1", &marks, &g, &lit).items), ["c"]);
    }

    // DNW-B5 (afb95 L1, N1) rewritten between two marks, and committed with nothing in hand: not
    // merged, and said apart; a branch taken back to the author's head brings nothing of before
    #[test]
    fn rewritten_work_and_work_of_no_task_are_not_merged() {
        let marks = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "d1"),
            done("2", "r2"),
        ];
        let g = graph(&["d1<base", "r1<base", "r2<r1"]);
        let two = of("r2", &marks, &g, &[("1", "d1"), ("2", "r2")]);
        assert_eq!(names(&two.rewritten), [W], "reason: rewritten_work_merged");
        let own = |writer: &str| two.json(writer)["rewritten"][0]["own"].clone();
        assert_eq!(own(W), json!(true));
        assert_eq!(own(O), json!(false), "reason: said_as_the_writers");
        assert!(!two.clean(), "reason: rewritten_work_let_through");
        let gap = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "g1"),
            done("2", "d2"),
        ];
        let g = graph(&["d1<base", "g1<d1", "d2<g1"]);
        let two = of("d2", &gap, &g, &[("1", "d1"), ("2", "d2")]);
        assert_eq!(names(&two.nobody), [W], "reason: nobodys_work_merged");
        assert_eq!(two.nobody[0].commits, ["g1"]);
        assert!(!two.clean(), "reason: nobodys_work_let_through");
        let first = [
            claim("1", "base"),
            done("1", "d1"),
            done("1", "g1"),
            claim("2", "g1"),
            done("2", "d2"),
        ];
        assert!(of("d2", &first, &g, &[("1", "g1"), ("2", "d2")]).clean());
        let reset = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "base"),
            done("2", "n1"),
        ];
        let g = graph(&["d1<base", "n1<base"]);
        assert!(
            of("n1", &reset, &g, &[("2", "n1")]).clean(),
            "reason: stuck"
        );
    }

    // DNW-B13 (afb95 e7b362852c646b50 M1) a task passed speaks for the commits under the head it
    // is passed on alone: not the half of a seat it was taken from, not work sent back and
    // rewritten since
    #[test]
    fn a_task_passed_speaks_for_the_commits_under_its_head_alone() {
        let given = [
            claim("1", "base"),
            m(MarkOf::Claim, "1", O, "base"),
            m(MarkOf::Done, "1", O, "o1"),
            claim("2", "w1"),
            done("2", "d2"),
        ];
        // o1 was merged: the author's folder has it
        let merged = |lines: &[&str], there: &str| graph(lines).with_known(there);
        let g = merged(&["w1<base", "d2<w1"], "o1");
        let two = of("d2", &given, &g, &[("1", "o1"), ("2", "d2")]);
        assert_eq!(names(&two.nobody), [W], "reason: a_half_left_behind_merged");
        assert_eq!(two.nobody[0].commits, ["w1"]);
        assert!(two.items.is_empty(), "reason: waits_for_a_pass_it_has");
        // not passed yet: it can still be passed with them
        let two = of("d2", &given, &g, &[("2", "d2")]);
        assert_eq!(names(&two.items), ["1"]);
        let back_c = m(MarkOf::Back, "c", O, "");
        let rewritten = [
            m(MarkOf::Claim, "c", O, "base"),
            m(MarkOf::Done, "c", O, "o1"),
            back_c,
            m(MarkOf::Done, "c", O, "o2"),
            claim("1", "base"),
            done("1", "w1"),
        ];
        let g = merged(&["o1<base", "w1<o1"], "o2");
        let one = of("w1", &rewritten, &g, &[("1", "w1"), ("c", "o2")]);
        assert_eq!(
            names(&one.items),
            ["c"],
            "reason: the_work_sent_back_merged"
        );
        assert_eq!(one.items[0].commits, ["o1"]);
    }

    // DNW-B14 (afb95 e7b362852c646b50 L1) sent back and amended, then passed: merged; not while
    // another task the seat ever claimed is not passed, nor what was there before the claim
    #[test]
    fn amended_work_is_merged_once_every_task_of_the_seat_is_passed() {
        let one = [
            claim("1", "base"),
            done("1", "d1"),
            back("1"),
            done("1", "e1"),
        ];
        let g = graph(&["d1<base", "e1<base"]);
        let lit = [("1", "e1")];
        assert!(of("e1", &one, &g, &lit).clean(), "reason: no_way_out");
        let two = [
            claim("2", "base"),
            done("2", "d2"),
            claim("1", "d2"),
            done("1", "d1"),
            back("1"),
            done("1", "e1"),
        ];
        let g = graph(&["d2<base", "d1<d2", "e1<d2"]);
        let got = of("e1", &two, &g, &lit);
        assert_eq!(
            names(&got.rewritten),
            [W],
            "reason: an_open_task_let_through"
        );
        assert!(of("e1", &two, &g, &[("1", "e1"), ("2", "d2")]).clean());
        // y was there before 1 was claimed: no reviewer of 1 was shown it
        let before = [claim("1", "y"), done("1", "d1"), back("1"), done("1", "e1")];
        let g = graph(&["y<base", "d1<base", "e1<y"]);
        let got = of("e1", &before, &g, &lit);
        assert_eq!(names(&got.rewritten), [W], "reason: work_not_shown_merged");
        assert_eq!(got.rewritten[0].commits, ["y"]);
    }

    // FOL12 (afb95 0701e3ec3 L1) claimed again after the project moved and the first claim's head
    // stayed behind, then amended: counted from the claim after the move, not refused for ever
    #[test]
    fn amended_work_is_counted_from_the_claim_after_a_move() {
        let mut marks = [
            m(MarkOf::Claim, "1", O, "left"),
            claim("1", "base"),
            done("1", "d1"),
            back("1"),
            done("1", "e1"),
        ];
        let g = graph(&["d1<base", "e1<base"]);
        let lit = [("1", "e1")];
        let got = of("e1", &marks, &g, &lit);
        assert_eq!(names(&got.rewritten), [W], "precondition: the old head");
        marks[0].let_go = true;
        let got = of("e1", &marks, &g, &lit);
        assert!(got.clean(), "reason: counted_from_what_stayed");
    }

    // DNW-B6 (afb95 L2) what was there before the flow is listed and not refused; a mark of the
    // writer git does not have is an error, another seat's is nothing here
    #[test]
    fn work_no_mark_holds_is_listed_and_an_unread_mark_is_an_error() {
        let g = graph(&["p<base", "d1<p"]);
        let marks = [claim("1", "p"), done("1", "d1")];
        let one = of("d1", &marks, &g, &[("1", "d1")]);
        assert!(one.clean() && one.unmarked == ["p"], "reason: not_listed");
        let lost = [claim("1", "gone"), done("1", "d1")];
        let lit = |_: &str| -> Result<Option<Lit>, String> {
            Ok(Some(Lit {
                head: "d1".to_owned(),
                writer: W.to_owned(),
                early: Vec::new(),
                waits: false,
            }))
        };
        let got = weigh("d1", W, &lost, &g, &lit);
        assert!(got.is_err(), "reason: an_unread_mark_taken_as_nothing");
        let lost = [marks.as_slice(), &[claim("2", "gone")]].concat();
        let got = weigh("d1", W, &lost, &g, &lit);
        assert!(got.is_err(), "reason: an_unread_end_taken_as_nothing");
        let other = [
            m(MarkOf::Claim, "z", O, "gone"),
            m(MarkOf::Done, "z", O, "gone2"),
        ];
        let both = [marks.as_slice(), &other].concat();
        assert!(weigh("d1", W, &both, &g, &lit).is_ok_and(|b| b.clean()));
        let unread = |_: &str| -> Result<Option<Lit>, String> { Err("no".to_owned()) };
        let got = weigh("d1", W, &marks, &g, &unread);
        assert!(got.is_err(), "reason: a_task_not_read_taken_as_passed");
    }

    // DNW-B15 (做法 r10a, r10b; afb95 d0851aa4db3f2a02) what a seat committed with nothing in
    // hand is merged once the task it claimed next is passed and that one's done lists the commit:
    // not listed, one left out, not passed, passed on another seat's done, or handed in again as
    // the task before, it is not
    #[test]
    fn work_of_no_task_is_merged_only_as_its_reviewers_were_shown_it() {
        let gap = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "g2"),
            done("2", "d2"),
        ];
        let g = graph(&["d1<base", "g1<d1", "g2<g1", "d2<g2"]);
        let lit = [("1", "d1"), ("2", "d2")];
        let both = [("2", "g1"), ("2", "g2")];
        assert!(
            listing("d2", &gap, &g, &lit, &both).clean(),
            "reason: no_way_out"
        );
        let left = |early: &[(&str, &str)]| listing("d2", &gap, &g, &lit, early).nobody;
        let want = |c: &[&str]| -> Vec<Of> {
            let commits = c.iter().map(|c| (*c).to_owned()).collect();
            vec![Of {
                id: W.to_owned(),
                commits,
            }]
        };
        assert_eq!(left(&[]), want(&["g1", "g2"]), "reason: not_listed_merged");
        assert_eq!(left(&both[..1]), want(&["g2"]), "reason: one_left_out");
        let other = [("1", "g1"), ("1", "g2")];
        assert_eq!(
            left(&other),
            want(&["g1", "g2"]),
            "reason: another_tasks_list_taken"
        );
        // 1 handed in again on it does not say it: the words name 2 all the same (aeb5c r10 L1)
        let again = [gap.as_slice(), &[done("1", "d2")]].concat();
        let lit_1 = [("1", "d2"), ("2", "d2")];
        let got = listing("d2", &again, &g, &lit_1, &[]);
        assert_eq!(names(&got.nobody), [W], "reason: passed_by_the_task_before");
        let open = listing("d2", &gap, &g, &lit[..1], &both);
        assert_eq!(names(&open.nobody), [W], "reason: not_passed_and_merged");
        // 2 was another seat's first (afb95 on 44092c195 L3): the same, but not on its done
        let theirs = [m(MarkOf::Claim, "2", O, "base")];
        let took = [theirs.as_slice(), gap.as_slice()].concat();
        let got = listing("d2", &took, &g, &lit, &both);
        assert!(got.clean(), "reason: taken_over_and_no_way_out");
        let got = listing("d2", &took, &g, &lit, &[]);
        assert_eq!(names(&got.nobody), [W], "reason: not_listed_merged");
        let by_o = |i: &str| -> Result<Option<Lit>, String> {
            let l = stands(&lit, &both)(i)?;
            Ok(l.map(|l| Lit {
                writer: O.to_owned(),
                ..l
            }))
        };
        let got = weigh("d2", W, &took, &g, &by_o).expect("weigh");
        assert_eq!(names(&got.nobody), [W], "reason: on_another_seats_done");
    }

    // DNW-B16 (afb95 d0851aa4db3f2a02 6) what is left of a task given to another seat goes the
    // same way; of one sent back and still in the seat's hand it does not
    #[test]
    fn what_is_left_of_a_task_given_away_goes_by_the_next_list() {
        let given = [
            claim("1", "base"),
            m(MarkOf::Claim, "1", O, "base"),
            m(MarkOf::Done, "1", O, "o1"),
            claim("2", "w1"),
            done("2", "d2"),
        ];
        let g = graph(&["w1<base", "d2<w1"]).with_known("o1");
        let lit = [("1", "o1"), ("2", "d2")];
        let list = [("2", "w1")];
        let got = listing("d2", &given, &g, &lit, &list);
        assert!(got.clean(), "reason: no_way_out");
        let mine = [
            claim("1", "base"),
            done("1", "base"),
            back("1"),
            claim("2", "w1"),
            done("2", "d2"),
        ];
        let got = listing("d2", &mine, &g, &[("2", "d2")], &list);
        assert_eq!(
            names(&got.items),
            ["1"],
            "reason: a_task_in_hand_let_through"
        );
        assert_eq!(
            got.items[0].commits,
            ["d2", "w1"],
            "reason: the_gap_let_through"
        );
    }

    // DNW-B18 (aeb5c on 28938b4e7 L3) claimed with nothing in hand, then given to another seat
    // before it was handed in: the next task the seat claims lists what was there before it; with
    // another one in its hand already, that one does; a task it handed in itself moves nothing
    #[test]
    fn what_was_there_before_a_task_given_away_goes_to_the_seats_next_one() {
        let g = graph(&["d1<base", "g1<d1", "d3<g1"]).with_known("o2");
        let took = m(MarkOf::Claim, "2", O, "base");
        let o2 = m(MarkOf::Done, "2", O, "o2");
        let lit = [("1", "d1"), ("2", "o2"), ("3", "d3")];
        let first = [claim("1", "base"), done("1", "d1"), claim("2", "g1")];
        let next = [took.clone(), o2.clone(), claim("3", "g1")];
        let both = [claim("3", "g1"), took.clone(), o2];
        let later = [first.as_slice(), &both, &[claim("4", "g1")]].concat();
        let s = segments(&later);
        assert_eq!(s[1].claim.as_deref(), Some("3"), "reason: not_the_open_one");
        for (rest, why) in [(next, "next"), (both, "in_hand")] {
            let open = [first.as_slice(), &rest].concat();
            let none = stands(&lit[..2], &[]);
            let got = early(("3", W), "g1", "d3", &open, &g, &none).expect("early");
            let of: Vec<&str> = got.iter().map(|e| e.commit.as_str()).collect();
            assert_eq!(of, ["g1"], "reason: not_listed_{why}");
            let marks = [open.as_slice(), &[done("3", "d3")]].concat();
            let got = listing("d3", &marks, &g, &lit, &[("3", "g1")]);
            // in hand together, d3 can be of 2 as well: that one is still held to 2's passes
            assert!(got.nobody.is_empty(), "reason: no_way_out_{why}");
            assert_eq!(got.clean(), why == "next", "{got:?}");
            let got = listing("d3", &marks, &g, &lit, &[]);
            assert_eq!(names(&got.nobody), [W], "reason: not_listed_merged");
        }
        let kept = [first.as_slice(), &[done("2", "g1"), took, claim("3", "g1")]].concat();
        let s = segments(&kept);
        assert_eq!(s[1].claim.as_deref(), Some("2"), "reason: moved_once_done");
    }

    // DNW-B19 (aeb5c on 28938b4e7 L4) listed by a done that only waits for its passes: said as
    // that task's, not as work of no task to hand in again; not merged either way
    #[test]
    fn work_listed_by_a_done_not_passed_yet_waits_for_that_task() {
        let marks = [
            claim("1", "base"),
            done("1", "d1"),
            claim("2", "g1"),
            done("2", "d2"),
            claim("3", "d2"),
            done("3", "d3"),
        ];
        let g = graph(&["d1<base", "g1<d1", "d2<g1", "d3<d2"]);
        let lit = [("1", "d1"), ("2", "d2"), ("3", "d3")];
        let weighed = |had: &[(&str, &str)]| {
            let waits = |i: &str| -> Result<Option<Lit>, String> {
                let l = stands(&lit, had)(i)?;
                Ok(l.map(|l| Lit {
                    waits: i == "2",
                    ..l
                }))
            };
            weigh("d3", W, &marks, &g, &waits).expect("weigh")
        };
        let got = weighed(&[("2", "g1")]);
        assert!(got.nobody.is_empty(), "reason: handed_in_again_for_nothing");
        assert_eq!(names(&got.items), ["2"], "reason: merged_before_its_passes");
        assert_eq!(got.items[0].commits, ["d2", "g1"], "reason: not_its_own");
        assert_eq!(names(&weighed(&[]).nobody), [W], "reason: said_as_listed");
    }

    // DNW-B17 (r10a 1, r10b afb95 L1) what a done lists: what was made with nothing in hand just
    // before its claim, with the seat, and what no mark holds; not what is of a task, nor what
    // another task's passed done lists already; listed, the merge does not say it again
    #[test]
    fn a_done_lists_what_was_there_before_its_claim_and_is_of_no_task() {
        let marks = [
            claim("1", "p"),
            done("1", "d1"),
            claim("2", "g1"),
            done("2", "d2"),
        ];
        let g = graph(&["p<base", "d1<p", "g1<d1", "d2<g1"]);
        let list = |item: &str, at: &str, lit: &[(&str, &str)], had: &[(&str, &str)]| {
            let head = format!("d{item}");
            let all = early((item, W), at, &head, &marks, &g, &stands(lit, had));
            let all = all.expect("early");
            let of = |e: Early| (e.commit, e.seat);
            all.into_iter().map(of).collect::<Vec<_>>()
        };
        let p = ("p".to_owned(), None::<String>);
        let g1 = ("g1".to_owned(), Some(W.to_owned()));
        let (only_p, only_g1) = (std::slice::from_ref(&p), std::slice::from_ref(&g1));
        assert_eq!(list("1", "p", &[], &[]), only_p, "reason: not_listed");
        let two = list("2", "g1", &[], &[]);
        assert_eq!(two, [g1.clone(), p.clone()], "reason: not_both");
        let lit = [("1", "d1"), ("2", "d2")];
        let had = [("1", "p")];
        assert_eq!(list("2", "g1", &lit, &had), only_g1, "reason: twice");
        // 1 handed in again: its new reviewers are shown p too (afb95 on 44092c195 L2)
        assert_eq!(list("1", "p", &lit, &had), only_p, "reason: own_lost");
        // 2 was another seat's first: its claim was before all of it
        assert_eq!(list("2", "base", &[], &[]), [g1], "reason: not_shown");
        let all = [("1", "p"), ("2", "g1")];
        let got = listing("d2", &marks, &g, &lit, &all);
        assert!(got.clean() && got.unmarked.is_empty(), "{got:?}");
        let none = stands(&[], &[]);
        assert!(early(("1", W), "gone", "d1", &marks, &g, &none).is_err());
    }

    // DNW-B20 (afb95 on fda665d43 L1) what no mark holds and another task's done lists is off
    // this one's list only once that done passed: until then nobody was shown it
    #[test]
    fn what_a_done_not_passed_yet_lists_is_listed_again() {
        let marks = [claim("2", "u1"), done("2", "d2"), claim("3", "d2")];
        let g = graph(&["u1<base", "d2<u1", "d3<d2"]);
        let listed = |waits: bool| {
            let of = |i: &str| -> Result<Option<Lit>, String> {
                let l = stands(&[("2", "d2")], &[("2", "u1")])(i)?;
                Ok(l.map(|l| Lit { waits, ..l }))
            };
            let got = early(("3", W), "d2", "d3", &marks, &g, &of).expect("early");
            got.into_iter().map(|e| e.commit).collect::<Vec<_>>()
        };
        assert_eq!(listed(true), ["u1"], "reason: shown_to_nobody");
        assert!(listed(false).is_empty(), "reason: twice");
    }

    // DNW-B7 a claim whose head was not read ends no segment, and its task counts in the next;
    // given to another seat, a task leaves the hand of the one before
    #[test]
    fn a_mark_with_no_head_and_a_task_given_away() {
        let s = segments(&[claim("1", ""), done("2", "d2")]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].items, ["1".to_owned(), "2".to_owned()].into());
        let given = segments(&[
            claim("1", "base"),
            m(MarkOf::Claim, "1", O, "base"),
            claim("2", "x"),
            done("2", "d2"),
        ]);
        assert_eq!(given[0].items, ["1".to_owned()].into(), "reason: lost");
        assert_eq!(given[1].items, ["2".to_owned()].into(), "reason: kept");
    }
}
