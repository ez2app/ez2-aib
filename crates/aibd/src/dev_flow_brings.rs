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
//!   merged or in the author's folder already (afb95 M1).
//! - What nobody had in hand is merged only under a passed task of the same seat that took it in
//!   when it was handed in again (its reviewers were shown all since its first claim); what a
//!   seat rewrote between two marks is not merged (R25).
//!   What no segment holds was there before the flow: listed, not refused.
//!
//! It only reads: the file, and git in the author's repository (`seat_worktree::graph_of`).

use crate::dev_flow_steps::merge_state;
use crate::seat_worktree::{graph_of, Graph};
use aib_store::flow::marks::{MarkOf, SeatMark};
use aib_store::flow::FlowDb;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The most commits an answer names one by one.
const NAMED: usize = 20;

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
}

/// The head of the first claim of each task, by seat: what its reviewers were shown starts there.
fn first_claims(marks: &[SeatMark]) -> Vec<(&str, &str, &str)> {
    let mut out: Vec<(&str, &str, &str)> = Vec::new();
    for m in marks.iter().filter(|m| m.of == MarkOf::Claim) {
        let had = out.iter().any(|(s, i, _)| *s == m.seat && *i == m.item);
        if let (false, Some(h)) = (had, &m.head) {
            out.push((m.seat.as_str(), m.item.as_str(), h.as_str()));
        }
    }
    out
}

/// A seat as the marks are read: what it has in hand, what it had in hand since its last head.
#[derive(Default)]
struct Hand {
    last: Option<String>,
    now: BTreeSet<String>,
    since: BTreeSet<String>,
}

/// The segments of every seat. Nothing in hand before its first mark: what is there is not the
/// flow's, so no segment. A mark with no head ends none: what it changed counts in the next.
pub fn segments(marks: &[SeatMark]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut seats: BTreeMap<&str, Hand> = BTreeMap::new();
    for m in marks {
        if m.of == MarkOf::Claim {
            // given to another seat: the one before has it in hand no more
            for (_, h) in seats.iter_mut().filter(|(s, _)| **s != m.seat) {
                if h.now.remove(&m.item) {
                    h.since.insert(m.item.clone());
                }
            }
        }
        let h = seats.entry(&m.seat).or_default();
        if m.of != MarkOf::Claim {
            h.since.insert(m.item.clone());
        }
        if let Some(to) = &m.head {
            let items: BTreeSet<String> = h.now.union(&h.since).cloned().collect();
            if h.last.is_some() || !items.is_empty() {
                out.push(Segment {
                    seat: m.seat.clone(),
                    from: h.last.replace(to.clone()),
                    to: to.clone(),
                    items,
                });
            } else {
                h.last = Some(to.clone());
            }
            h.since.clear();
        } else {
            h.since.insert(m.item.clone());
        }
        match m.of {
            MarkOf::Done => h.now.remove(&m.item),
            MarkOf::Claim | MarkOf::Back => h.now.insert(m.item.clone()),
        };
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
    /// Commits of no segment: there before the flow. They are merged.
    pub before: Vec<String>,
}

impl Brings {
    pub fn clean(&self) -> bool {
        self.items.is_empty() && self.nobody.is_empty() && self.rewritten.is_empty()
    }

    pub fn json(&self) -> Value {
        let short = |c: &[String]| -> Vec<String> {
            let of = |s: &String| s.get(..10).unwrap_or(s).to_owned();
            c.iter().take(NAMED).map(of).collect()
        };
        let list = |v: &[Of], key: &str| -> Vec<Value> {
            v.iter()
                .map(|o| json!({ key: o.id, "n": o.commits.len(), "commits": short(&o.commits) }))
                .collect()
        };
        json!({
            "items": list(&self.items, "item"),
            "nobody": list(&self.nobody, "seat"),
            "rewritten": list(&self.rewritten, "seat"),
            "before": { "n": self.before.len(), "commits": short(&self.before) },
        })
    }
}

/// What the passes of a task stand on: the head 合回 is lit on for it; none: it is not lit.
pub type Passed<'a> = &'a dyn Fn(&str) -> Result<Option<String>, String>;

fn add(to: &mut BTreeMap<String, BTreeSet<String>>, id: &str, commits: &HashSet<&str>) {
    let all = to.entry(id.to_owned()).or_default();
    all.extend(commits.iter().map(|c| (*c).to_owned()));
}

fn listed(m: BTreeMap<String, BTreeSet<String>>) -> Vec<Of> {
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
    let mut out = Brings::default();
    if !g.fresh(head) {
        return Err(format!("{head} is not a commit to merge"));
    }
    let brought = g.under(head);
    let first = first_claims(marks);
    // under the head merged, or in the author's folder already
    let there = |h: &str| brought.contains(h) || (g.known(h) && !g.fresh(h));
    let mut placed: HashSet<&str> = HashSet::new();
    let (mut items, mut nobody, mut rewritten) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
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
        if moved {
            add(&mut rewritten, &s.seat, &mine);
        } else if s.items.is_empty() {
            for (_, i, from) in first.iter().filter(|(seat, _, _)| *seat == s.seat) {
                let Some(h) = passed(i)?.filter(|h| g.known(from) && there(h)) else {
                    continue;
                };
                let shown = g.under(&h);
                let had = g.under(from);
                mine.retain(|c| !shown.contains(c) || had.contains(c));
            }
            if !mine.is_empty() {
                add(&mut nobody, &s.seat, &mine);
            }
        }
        for i in &s.items {
            add(&mut items, i, &mine);
        }
    }
    let mut bad = BTreeMap::new();
    for (item, commits) in items {
        if !passed(&item)?.is_some_and(|h| there(&h)) {
            bad.insert(item, commits);
        }
    }
    out.items = listed(bad);
    out.nobody = listed(nobody);
    out.rewritten = listed(rewritten);
    out.before = brought
        .iter()
        .filter(|c| !placed.contains(*c))
        .map(|c| (*c).to_owned())
        .collect();
    out.before.sort_unstable();
    Ok(out)
}

/// [`weigh`] of `want` in the author's repository at `base` (after `repo_safe`), from the file
/// as it is now.
pub fn brings(db: &FlowDb, want: &Reviewed, base: &Path, hooks: &Path) -> Result<Brings, String> {
    let marks = db.seat_marks().map_err(|e| e.to_string())?;
    let mut heads: Vec<&str> = marks.iter().filter_map(|m| m.head.as_deref()).collect();
    heads.push(&want.head);
    heads.sort_unstable();
    heads.dedup();
    let g = graph_of(base, hooks, &heads)?;
    let seen = std::cell::RefCell::new(HashMap::<String, Option<String>>::new());
    let passed = |item: &str| -> Result<Option<String>, String> {
        if let Some(h) = seen.borrow().get(item) {
            return Ok(h.clone());
        }
        // an item no longer in the tree still answers by its tickets; none of them: not passed
        let m = merge_state(db, item, None).map_err(|e| e.to_string())?;
        let h = m.head.filter(|_| m.lit);
        seen.borrow_mut().insert(item.to_owned(), h.clone());
        Ok(h)
    };
    weigh(&want.head, &want.writer, &marks, &g, &passed)
}

/// Asked twice by 合回 while it holds the folder, the last time just before git merges (afb95 2,
/// L3): the same done is the item's latest, lit on the same head, no rollback of the project
/// runs, and all it brings is passed. None: merge it.
pub fn check(
    db: &FlowDb,
    want: &Reviewed,
    base: &Path,
    hooks: &Path,
) -> Result<Option<Refusal>, String> {
    let text = |e: aib_store::StoreError| e.to_string();
    let m = merge_state(db, &want.item, None).map_err(text)?;
    let same = m.done.as_deref() == Some(&*want.done) && m.head.as_deref() == Some(&*want.head);
    if !(m.lit && same) {
        return Ok(Some(Refusal {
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
        return Ok(Some(Refusal {
            code: "rollback_running",
            message: "a rollback of this project runs; nothing is merged until it ends",
            more: json!({}),
        }));
    }
    let b = brings(db, want, base, hooks)?;
    if b.clean() {
        return Ok(None);
    }
    Ok(Some(Refusal {
        code: "brings_unreviewed",
        message: "merging it would bring work nobody passed; nothing merged",
        more: json!({ "brings": b.json() }),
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
        let passed = |i: &str| -> Result<Option<String>, String> {
            let h = lit.iter().find(|(t, _)| *t == i);
            Ok(h.map(|(_, h)| (*h).to_owned()))
        };
        weigh(head, W, marks, g, &passed).expect("weigh")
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
        assert_eq!(names(&two.items), ["1"], "reason: the_sent_back_work_merged");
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
        // handed in again, 1 takes it in
        let again = [gap.as_slice(), &[back("1"), done("1", "d2")]].concat();
        assert!(of("d2", &again, &g, &[("1", "d2"), ("2", "d2")]).clean(), "reason: no_way_out");
        let not_yet = of("d2", &again, &g, &[("2", "d2")]);
        assert_eq!(names(&not_yet.nobody), [W], "reason: taken_in_before_it_passed");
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
        assert!(of("n1", &reset, &g, &[("2", "n1")]).clean(), "reason: stuck");
    }

    // DNW-B6 (afb95 L2) what was there before the flow is listed and not refused; a mark of the
    // writer git does not have is an error, another seat's is nothing here
    #[test]
    fn work_of_before_the_flow_is_listed_and_an_unread_mark_is_an_error() {
        let g = graph(&["p<base", "d1<p"]);
        let marks = [claim("1", "p"), done("1", "d1")];
        let one = of("d1", &marks, &g, &[("1", "d1")]);
        assert!(one.clean() && one.before == ["p"], "reason: not_listed");
        let lost = [claim("1", "gone"), done("1", "d1")];
        let lit = |_: &str| -> Result<Option<String>, String> { Ok(Some("d1".to_owned())) };
        let got = weigh("d1", W, &lost, &g, &lit);
        assert!(got.is_err(), "reason: an_unread_mark_taken_as_nothing");
        let lost = [marks.as_slice(), &[claim("2", "gone")]].concat();
        let got = weigh("d1", W, &lost, &g, &lit);
        assert!(got.is_err(), "reason: an_unread_end_taken_as_nothing");
        let other = [m(MarkOf::Claim, "z", O, "gone"), m(MarkOf::Done, "z", O, "gone2")];
        let both = [marks.as_slice(), &other].concat();
        assert!(weigh("d1", W, &both, &g, &lit).is_ok_and(|b| b.clean()));
        let unread = |_: &str| -> Result<Option<String>, String> { Err("no".to_owned()) };
        let got = weigh("d1", W, &marks, &g, &unread);
        assert!(got.is_err(), "reason: a_task_not_read_taken_as_passed");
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
