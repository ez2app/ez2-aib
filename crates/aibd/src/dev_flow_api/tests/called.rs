//! AI Dev Flow 2.4.5 B (做法 r5 §7): whom the flow calls, walked on the stand-ins (R27) by the
//! real acts. What can be handed in is asked of the step machine itself (`Steps::prepare`,
//! nothing filed), never of `dev_flow_now`, so the two are held against each other (aeb5c M1 4).

use super::*;
use crate::dev_flow_brings::{Brings, Early, Of};
use crate::dev_flow_desk::{follows, NO_CALLS};
use crate::dev_flow_lookback::{Inbox, Letter, LOOKBACK_ID_PREFIX, SUBMIT};
use crate::dev_flow_split::{SplitAct, SplitCx, ITEM_DEFER, ITEM_UNDEFER, NEEDS_SET};
use crate::dev_flow_steps::{merge_state, writer_of_done, SeatCopy};
use aib_store::flow::calls::{CallKey, CallWant, CALL_LETTER};
use aib_store::flow::{DEFER, MARK_MERGED};
use aib_store::MessageDb;
use std::collections::{BTreeMap, BTreeSet};

const SEATS: [&str; 4] = [A, B, C, D];

/// An inbox with no letter in it.
pub(super) struct Empty;

impl Inbox for Empty {
    fn open(&self, _: &str) -> Result<Vec<Letter>, String> {
        Ok(Vec::new())
    }

    fn ready(&self, _: &str, _: &str) -> Result<i64, String> {
        Ok(0)
    }

    fn close(&self, _: &str, _: &str, _: i64, _: &str) -> Result<(), String> {
        Ok(())
    }
}

pub(super) fn need(item: &str, needs: &str, active: bool, key: &str) -> Value {
    json!({
        "type": NEEDS_SET, "item": item, "needs": needs, "active": active, "idem_key": key,
    })
}

fn sheet(task: &str, key: &str) -> Value {
    json!({
        "type": SUBMIT,
        "task": task,
        "adjust": "不用改,因為別席沒有動到這一塊",
        "no_suggestions": true,
        "read": [],
        "summary": "這一格做完了,下一個任務照原計畫接著做,不偏離主項目",
        "idem_key": key,
    })
}

impl Here {
    /// The page's act on the breakdown (先不做, 加回來, 要先有), the calls looked at after.
    pub(super) fn split(&self, msgs: &MessageDb, body: &Value) -> Said {
        self.split_on(true, None, msgs, body)
    }

    /// [`Here::split`] with the plugin `on` or off, and the spans' keeper.
    pub(super) fn split_on(
        &self,
        on: bool,
        keeper: Option<Arc<Keeper>>,
        msgs: &MessageDb,
        body: &Value,
    ) -> Said {
        let act = SplitAct::of(body).expect("reason: not_a_split_act");
        let tell = RefCell::new(Vec::new());
        let cx = SplitCx {
            on,
            opened: Ok(self.db.clone()),
            store: &self.store,
            msgs,
            window: &self.stand,
            keeper,
            tell: &tell,
        };
        let fresh = self.fresh_as(crate::dev_flow_split::id_prefix(act));
        let s = crate::dev_flow_split::page_answer(act, &cx, PAGE, BY, body, fresh);
        if on {
            looked(&self.steps, None, body, s)
        } else {
            s
        }
    }

    /// `seat`'s 回頭看單 on `task`.
    pub(super) fn look_back(&self, seat: &str, task: &str, key: &str) -> Said {
        let body = sheet(task, key);
        let s = seat_answer(
            &self.cx(true),
            seat,
            &body,
            self.fresh_as(LOOKBACK_ID_PREFIX),
        );
        looked(&self.steps, Some(seat), &body, s)
    }

    pub(super) fn on(&self, seat: &str) -> Vec<CallKey> {
        let on = self.db.calls_on(seat).expect("calls");
        on.into_iter().map(|c| c.key).collect()
    }

    /// Whether `seat`'s ticket of `kind` on `task` would be taken now; the code when not.
    fn would_take(&self, seat: &str, task: &str, kind: TicketKind) -> Result<(), String> {
        let item = self.db.item(task).expect("read").expect("item");
        let filer = Filer::Seat(seat.to_owned());
        let body = form(task, kind.as_str(), "fine");
        let about = match kind {
            TicketKind::Review => self.steps.review_about(task).expect("about"),
            _ => None,
        };
        let f = Filing {
            item: &item,
            kind,
            filer: &filer,
            id: "dft_would",
            body: &body,
            about: about.as_deref(),
            now: AT,
        };
        match self.steps.prepare(&f) {
            Ok(_) => Ok(()),
            Err(Stop::Flow(r)) => Err(text_or_empty(&refusal_of(&r).1["code"])),
            Err(Stop::Answer(_, v)) => Err(text_or_empty(&v["code"])),
            Err(Stop::Failed(r)) => Err(r.code.to_owned()),
        }
    }

    /// How many marks say `task` is merged.
    fn merged(&self, task: &str) -> usize {
        let marks = self.db.after_marks().expect("marks");
        let of = |m: &&aib_store::flow::AfterMarkRow| m.item == task && m.kind == MARK_MERGED;
        marks.iter().filter(of).count()
    }
}

// ---- T6b: 20 seeds, 200 steps each ----
//
// Not walked here, and each has its own test: the person's own cells and their 問你
// (`dev_flow_api` a_lost_call_to_an_own_cell_is_made_again_once and the tests beside it), 自查
// (a_rulebook_with_self_review_walks_to_it), the wait for space (`dev_flow_resource`) and 變大就停
// (`dev_flow_four`).

/// What a step did, for the count of what was walked.
const DID: [&str; 21] = [
    "claim",
    "done",
    "pass",
    "fail",
    "lookback",
    "refused",
    "replay",
    "assign",
    "unassign",
    "reviewer",
    "defer",
    "undefer",
    "needs",
    "needs_off",
    "rollback",
    "plugin",
    "restart",
    "moved_head",
    "put_back",
    "not_ok",
    "merged",
];

struct Walk {
    h: Here,
    msgs: Arc<MessageDb>,
    p: String,
    /// Each task and its small item.
    tasks: Vec<(String, String)>,
    rng: u64,
    n: usize,
    heads: usize,
    rolling: Option<String>,
    off: bool,
    did: BTreeMap<&'static str, usize>,
    log: Vec<String>,
}

impl Walk {
    fn new(seed: u64) -> Walk {
        let h = here();
        h.steps.set_inbox(Arc::new(Empty));
        let p = h.project();
        let mut tasks = Vec::new();
        for (name, writers) in [
            ("Fruit", &[A, C][..]),
            ("Nuts", &[A][..]),
            ("Roots", &[A, D][..]),
        ] {
            let (minor, t) = h.minor(name, writers);
            for (t, w) in t.into_iter().zip(writers) {
                let second = if *w == A { C } else { A };
                ok(h.page(&assign(&t, "review", second, &format!("second-{t}"))));
                tasks.push((t, minor.clone()));
            }
        }
        h.quiet_book(&p, GENERAL);
        *h.repo.merged.lock().expect("merged") = true;
        let mut w = Walk {
            h,
            msgs: crate::messages::scratch_db(),
            p,
            tasks,
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            n: 0,
            heads: 0,
            rolling: None,
            off: false,
            did: BTreeMap::new(),
            log: Vec::new(),
        };
        for s in SEATS {
            w.commit(s);
        }
        w
    }

    fn below(&mut self, n: usize) -> usize {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        usize::try_from(self.rng % n as u64).expect("small")
    }

    fn key(&mut self) -> String {
        self.n += 1;
        format!("k{}", self.n)
    }

    fn task(&mut self) -> String {
        let i = self.below(self.tasks.len());
        self.tasks[i].0.clone()
    }

    fn seat(&mut self) -> &'static str {
        let i = self.below(SEATS.len());
        SEATS[i]
    }

    /// The seat commits: its copy is at a head of its own nobody saw before.
    fn commit(&mut self, seat: &str) {
        self.heads += 1;
        self.h.repo.own_at(seat, &format!("{:040x}", self.heads));
    }

    fn did(&mut self, what: &'static str, s: &Said) -> bool {
        let (status, why) = code(s);
        self.log.push(format!("{what} {status} {why}"));
        assert!(!status.is_server_error(), "reason: {what} {status} {why}");
        let ok = status == StatusCode::OK;
        if ok {
            *self.did.entry(what).or_default() += 1;
        }
        ok
    }

    fn done_of(&self, t: &str) -> Option<(TicketRow, String, Option<String>)> {
        let d = self.h.db.latest_done(t).expect("done")?;
        let c = self.h.db.check(&d.id).expect("check")?;
        let w = writer_of_done(&d, Some(&c.checks));
        Some((d, w, c.head))
    }

    fn head_now(&self, seat: &str) -> String {
        let own = self.h.repo.own.lock().expect("own");
        own.get(seat).cloned().expect("a head of its own")
    }

    /// The done's writer committed since and no reviewer met it yet: the next review does.
    fn unseen(&self, t: &str) -> bool {
        self.done_of(t).is_some_and(|(d, w, head)| {
            let seen = self.h.db.head_seen_of(&d.id).expect("seen");
            let now = Some(self.head_now(&w));
            now != head && seen != now
        })
    }

    /// A reviewer met another head than the done's: the done is handed in again first, unless it
    /// passed and the task is in 回頭看.
    fn met(&self, t: &str) -> bool {
        let lit = merge_state(&self.h.db, t, None).expect("state").lit;
        let passed = lit && self.h.cell(t).as_deref() == Some(LOOKBACK);
        !passed
            && self.done_of(t).is_some_and(|(d, _, head)| {
                let seen = self.h.db.head_seen_of(&d.id).expect("seen");
                seen.is_some() && seen != head
            })
    }

    /// [`Walk::met`], and the copy is at the done's head again: handed in, `nothing_new` says so
    /// and the reviewers are called again. Asked of `prepare` it would be kept, so it is not.
    fn put_back(&self, t: &str) -> bool {
        let same = |(_, w, head): (TicketRow, String, Option<String>)| {
            let writer = self.h.db.writer(t).expect("writer");
            writer.as_ref() == Some(&w) && head == Some(self.head_now(&w))
        };
        self.met(t) && self.done_of(t).is_some_and(same)
    }

    /// Put aside, the task or its small item.
    fn aside(&self, t: &str) -> bool {
        let view = self.h.db.split_view(&self.p).expect("view").expect("there");
        let up = self.unit(t);
        [t, up.as_str()].iter().any(|id| {
            let last = view.defers.iter().rev().find(|d| d.item == *id);
            last.is_some_and(|d| d.action == DEFER)
        })
    }

    fn unit(&self, t: &str) -> String {
        let of = self.tasks.iter().find(|(id, _)| id == t);
        of.expect("a task").1.clone()
    }

    /// `seat` does what it is called to by `k`, as the letter says it.
    fn does(&mut self, seat: &str, k: &CallKey, may_fail: bool) {
        let key = self.key();
        self.log.push(format!("{seat} {} {}", k.act, k.item));
        match k.act.as_str() {
            DO_CLAIM => {
                let s = self.h.seat(seat, &file(&k.item, "claim", "mine", &key));
                assert!(self.did("claim", &s), "reason: called_to_a_claim_not_taken");
            }
            DO_DONE => {
                if k.about.is_none() {
                    self.commit(seat);
                }
                let back = self.put_back(&k.item);
                let s = self.h.seat(seat, &file(&k.item, "done", DONE_TEXT, &key));
                let taken = self.did("done", &s);
                let same = back && code(&s).1 == "nothing_new";
                assert!(taken || same, "reason: called_to_a_done_not_taken");
            }
            DO_LOOKBACK => {
                let s = self.h.look_back(seat, &k.item, &key);
                assert!(
                    self.did("lookback", &s),
                    "reason: called_to_a_lookback_not_taken"
                );
            }
            DO_REVIEW => {
                let moved = self.unseen(&k.item);
                let fails = may_fail && self.below(4) == 0;
                let (what, body) = if fails {
                    ("fail", fail(&k.item, &key))
                } else {
                    ("pass", file(&k.item, "review", "fine", &key))
                };
                let s = self.h.seat(seat, &body);
                let taken = self.did(what, &s);
                let met = moved && code(&s).1 == "head_moved";
                assert!(taken || met, "reason: called_to_a_review_not_taken");
            }
            other => panic!("reason: called_to {other}"),
        }
    }

    fn end_rollback(&mut self) {
        let Some(id) = self.rolling.take() else {
            return;
        };
        let end = aib_store::flow::RollbackEndRow {
            id: format!("{id}:end"),
            rollback: id,
            result: aib_store::flow::ROLLBACK_STOPPED.to_owned(),
            snapshot: None,
            made: None,
            reason: None,
            at: AT.to_owned(),
        };
        assert!(self.h.db.end_rollback(end).expect("end"));
        self.h.steps.desk().everyone();
    }

    fn begin_rollback(&mut self) {
        let id = format!("dfj_{}", self.key());
        let roll = aib_store::flow::NewRollback {
            id: id.clone(),
            project: self.p.clone(),
            item: self.task(),
            undo_of: None,
            b: "b".repeat(40),
            h: "c".repeat(40),
            c: "d".repeat(40),
            list_sha256: "e".repeat(64),
            who: PAGE.to_owned(),
            at: AT.to_owned(),
            nth: None,
        };
        if self.h.db.begin_rollback(roll).expect("begin").is_ok() {
            *self.did.entry("rollback").or_default() += 1;
            self.rolling = Some(id);
            self.h.steps.desk().everyone();
        }
    }

    fn plugin(&mut self, on: bool) {
        self.off = !on;
        let gone = if on {
            Vec::new()
        } else {
            SEATS.map(str::to_owned).to_vec()
        };
        *self.h.notes.gone.lock().expect("gone") = gone;
        if on {
            self.h.steps.made_again();
        } else {
            *self.did.entry("plugin").or_default() += 1;
            self.h.steps.desk().plugin_off();
        }
    }

    fn step(&mut self) {
        if self.off {
            if self.below(2) == 0 {
                self.plugin(true);
            }
            return;
        }
        if self.rolling.is_some() && self.below(3) == 0 {
            self.log.push("rollback ends".to_owned());
            self.end_rollback();
            return;
        }
        let (t, s) = (self.task(), self.seat());
        let key = self.key();
        let roll = self.below(100);
        self.log.push(format!("{roll} {t} {s}"));
        match roll {
            0..=49 => {
                let on = self.h.on(s);
                if !on.is_empty() {
                    let i = self.below(on.len());
                    let k = on[i].clone();
                    self.does(s, &k, true);
                }
            }
            50..=54 => {
                // whatever it is called to: most are refused, and a refusal moves nobody wrongly
                let i = self.below(3);
                let kind = ["claim", "done", "review"][i];
                let got = self.h.seat(s, &file(&t, kind, "fine", &key));
                if code(&got).0 != StatusCode::OK {
                    *self.did.entry("refused").or_default() += 1;
                }
            }
            55..=57 => {
                // the answer is lost: the same ticket is sent again
                let call = self.h.on(s).into_iter().find(|k| k.act == DO_CLAIM);
                if let Some(k) = call {
                    let body = file(&k.item, "claim", "mine", &key);
                    let first = self.h.seat(s, &body);
                    self.did("claim", &first);
                    let again = self.h.seat(s, &body);
                    self.did("replay", &again);
                }
            }
            58..=62 => {
                for w in self.h.db.seats(&t, Role::Write).expect("seats") {
                    let key = self.key();
                    let s = self.h.page(&cancel(&t, "write", &w, &key));
                    self.did("unassign", &s);
                }
                let got = self.h.page(&assign(&t, "write", s, &key));
                self.did("assign", &got);
            }
            63..=64 => {
                let got = self.h.page(&cancel(&t, "write", s, &key));
                self.did("unassign", &got);
            }
            65..=67 => {
                let got = self.h.page(&assign(&t, "review", s, &key));
                self.did("reviewer", &got);
            }
            68..=69 => {
                let got = self.h.page(&cancel(&t, "review", s, &key));
                self.did("reviewer", &got);
            }
            70..=76 => {
                let aside = self.aside(&t);
                let (what, act) = if aside {
                    ("undefer", ITEM_UNDEFER)
                } else {
                    ("defer", ITEM_DEFER)
                };
                let rev = tree_rev_of(&self.h, &self.p);
                let body = json!({ "type": act, "item": t, "tree_rev": rev, "idem_key": key });
                let got = self.h.split(&self.msgs, &body);
                self.did(what, &got);
            }
            77..=80 => {
                // a task needs another, or another's small item
                let i = self.below(self.tasks.len());
                let (other, unit) = self.tasks[i].clone();
                let needs = if self.below(2) == 0 { other } else { unit };
                let got = self.h.split(&self.msgs, &need(&t, &needs, true, &key));
                self.did("needs", &got);
            }
            81..=84 => {
                let view = self.h.db.split_view(&self.p).expect("view").expect("there");
                let on = view.prereqs.into_iter().find(|p| p.active);
                if let Some(p) = on {
                    let got = self
                        .h
                        .split(&self.msgs, &need(&p.item, &p.needs, false, &key));
                    self.did("needs_off", &got);
                }
            }
            85 => self.begin_rollback(),
            86 => self.plugin(false),
            87..=88 => {
                *self.did.entry("restart").or_default() += 1;
                let steps = self.h.machine(None);
                steps.set_inbox(Arc::new(Empty));
                self.h.steps = steps;
                self.h.steps.made_again();
            }
            89 => {
                let muted = *self.h.notes.mute.lock().expect("mute");
                *self.h.notes.mute.lock().expect("mute") = !muted;
            }
            90..=92 => {
                *self.did.entry("moved_head").or_default() += 1;
                self.commit(s);
            }
            93..=94 => {
                // a head met by a reviewer is put back as it was handed in
                let back = self.done_of(&t).filter(|_| self.met(&t));
                let writer = self.h.db.writer(&t).expect("writer");
                if let Some((_, w, Some(head))) = back.filter(|b| Some(&b.1) == writer.as_ref()) {
                    self.h.repo.own_at(&w, &head);
                    let got = self.h.seat(&w, &file(&t, "done", DONE_TEXT, &key));
                    if code(&got).1 == "nothing_new" {
                        *self.did.entry("put_back").or_default() += 1;
                    }
                }
            }
            95..=96 => {
                let got = self.h.page(&accept(&t, VERDICT_NOT_OK, &key));
                self.did("not_ok", &got);
            }
            _ => {
                let kept = self.h.steps.record_merged(&t).expect("merged");
                self.log.push(format!("merged {kept}"));
                if kept {
                    *self.did.entry("merged").or_default() += 1;
                }
                self.h.steps.desk().everyone();
            }
        }
    }

    /// What the seat that writes `t` could hand in now that moves it on; none: nothing.
    fn could(&self, w: &str, t: &str) -> Option<&'static str> {
        let take = |kind| self.h.would_take(w, t, kind).is_ok();
        match self.h.cell(t).as_deref() {
            None => take(TicketKind::Claim).then_some("first"),
            Some(PLAN) => take(TicketKind::Claim).then_some(DO_CLAIM),
            Some(CODE) => take(TicketKind::Done).then_some(DO_DONE),
            Some(REVIEW | LOOKBACK) if self.put_back(t) => Some(DO_DONE),
            Some(REVIEW | LOOKBACK) if self.met(t) && take(TicketKind::Done) => Some(DO_DONE),
            Some(LOOKBACK) => {
                let done = crate::dev_flow_lookback::task_done(&self.h.db, t).expect("read");
                (!done).then_some(DO_LOOKBACK)
            }
            _ => None,
        }
    }

    /// A first claim that could be filed and is not called: why, by what can be seen.
    fn excused(&self, w: &str, t: &str) -> Result<(), String> {
        // every task it is named to write, one that another seat writes since too
        let named = |id: &str| {
            let writers = self.h.db.seats(id, Role::Write).expect("seats");
            writers.iter().any(|s| s == w) && !self.aside(id)
        };
        let mine = self.tasks.iter().map(|(id, _)| id.as_str());
        let mine: Vec<&str> = mine.filter(|id| named(id)).collect();
        let unit = self.unit(t);
        let view = self.h.db.split_view(&self.p).expect("view").expect("there");
        let needs = view.prereqs.iter().filter(|p| p.active);
        let needed: Vec<&String> = needs
            .filter(|p| p.item == t || p.item == unit)
            .map(|p| &p.needs)
            .collect();
        let under = |n: &str| -> Vec<&str> {
            let all = self.tasks.iter().filter(|(id, u)| id == n || u == n);
            all.map(|(id, _)| id.as_str())
                .filter(|id| !self.aside(id))
                .collect()
        };
        let own_and_walked = |id: &str| {
            self.h.cell(id).as_deref() == Some(LOOKBACK)
                && self.done_of(id).is_some_and(|(_, by, _)| by == w)
        };
        let unmet = needed.iter().any(|n| {
            let under = under(n);
            under.is_empty() || !under.iter().all(|id| own_and_walked(id))
        });
        let plan = mine
            .iter()
            .any(|m| self.h.cell(m).as_deref() == Some(REVIEW_PLAN));
        // what it handed in, named to write it still or not: its tree is the one under review
        let reviewed: Vec<&str> = self
            .tasks
            .iter()
            .map(|(m, _)| m.as_str())
            .filter(|m| !self.aside(m) && (self.unit(m) != unit || self.alone(m)))
            .filter(|m| matches!(self.h.cell(m).as_deref(), Some(REVIEW | LOOKBACK)))
            .filter(|m| self.done_of(m).is_some_and(|(_, by, _)| by == w))
            .filter(|m| !merge_state(&self.h.db, m, None).expect("lit").lit)
            .collect();
        let in_review = !reviewed.is_empty();
        // a task of its in 寫做法 or 寫程式 that the person put aside or gave to another holds its
        // other claims (the long walk's seed 17)
        let why = ["put_aside", "take_off_writer"];
        let held = why.iter().any(|y| self.person_holds(w, y, &[], &[], &[]));
        if !(unmet || plan || in_review || held) {
            return Err(format!("{w} not called to claim {t}"));
        }
        let now = self.h.now(w);
        // every claim of it that waits can be the one spoken of
        let all: Vec<&str> = mine
            .iter()
            .copied()
            .filter(|m| self.h.cell(m).is_none())
            .flat_map(|m| {
                let u = self.unit(m);
                let of = view
                    .prereqs
                    .iter()
                    .filter(move |p| p.item == m || p.item == u);
                of.filter(|p| p.active)
                    .map(|p| p.needs.as_str())
                    .collect::<Vec<_>>()
            })
            .flat_map(&under)
            .collect();
        // called to a review meanwhile: that is said, and what its claim waits for (found above)
        // once it has none; that the review is there to give is `check`'s
        if now["do"] == DO_REVIEW {
            return Ok(());
        }
        match now["waits"].as_str() {
            Some("needs") => {
                // one under it not walked yet, and somebody writes it
                let one = all.iter().any(|id| {
                    self.h.cell(id).as_deref() != Some(LOOKBACK)
                        && self.h.db.writer(id).expect("writer").is_some()
                });
                one.then_some(())
                    .ok_or(format!("{w} waits for work that is there"))
            }
            Some("person") => {
                let why = now["why"].as_str().unwrap_or_default();
                let holds = self.person_holds(w, why, &mine, &all, &reviewed);
                holds
                    .then_some(())
                    .ok_or(format!("{w} is told {why}, and it is not so"))
            }
            Some("review") => {
                let waited = [&mine[..], &all[..], &reviewed[..]].concat();
                let called = |s: &&str| {
                    let on = self.h.on(s);
                    on.iter()
                        .any(|k| k.act == DO_REVIEW && waited.contains(&k.item.as_str()))
                };
                // or its writer is, to hand in again what a reviewer found changed
                let again = waited.iter().any(|id| self.met(id));
                let one = SEATS.iter().any(called) || again;
                one.then_some(())
                    .ok_or(format!("{w} waits for a review nobody is called to"))
            }
            _ => Err(format!("{w} is told {now} with {t} to claim")),
        }
    }

    /// Whether what `w` is told the person is to do is there to do, by what can be seen: `mine`
    /// the tasks it is named to write, `needed` what its claims need, `reviewed` its own done in
    /// review.
    fn person_holds(
        &self,
        w: &str,
        why: &str,
        mine: &[&str],
        needed: &[&str],
        reviewed: &[&str],
    ) -> bool {
        let state = |id: &str| merge_state(&self.h.db, id, None).expect("state");
        let others = |id: &&&str| self.done_of(id).is_some_and(|(_, by, _)| by != w);
        // fewer than two seats that did not write it are named to review it
        let short = |id: &str| {
            let writers = self.h.db.seats(id, Role::Write).expect("seats");
            let by = self.done_of(id).map(|(_, by, _)| by);
            let named = self.h.db.seats(id, Role::Review).expect("seats");
            let can = |s: &&String| !writers.contains(s) && Some(*s) != by.as_ref();
            named.iter().filter(can).count() < 2
        };
        // its plan waits for a review and nobody is named to give one
        let no_reader = |id: &str| {
            let named = self.h.db.seats(id, Role::Review).expect("seats");
            let writers = self.h.db.seats(id, Role::Write).expect("seats");
            self.h.cell(id).as_deref() == Some(REVIEW_PLAN)
                && named.iter().all(|s| writers.contains(s))
        };
        let last = |id: &str| self.h.db.writer(id).expect("writer");
        match why {
            "merge" => needed
                .iter()
                .filter(others)
                .any(|id| state(id).lit && self.merged_since(id) == 0),
            "assign_reviewers" => {
                let waits = needed.iter().filter(others).chain(reviewed);
                waits.into_iter().any(|id| !state(id).lit && short(id))
                    || mine.iter().any(|id| no_reader(id))
            }
            "assign_writer" => needed.iter().any(|id| last(id).is_none()),
            "needs_empty" => {
                let view = self.h.db.split_view(&self.p).expect("view").expect("there");
                let empty = |n: &str| {
                    let all = self.tasks.iter().filter(|(id, u)| id == n || u == n);
                    all.into_iter().all(|(id, _)| self.aside(id))
                };
                view.prereqs.iter().any(|p| p.active && empty(&p.needs))
            }
            // set by the person's act alone, which refuses one: never in this walk
            "needs_round" => false,
            "take_off_writer" | "put_aside" => self.tasks.iter().any(|(id, _)| {
                let cell = self.h.cell(id);
                let named = self.h.db.seats(id, Role::Write).expect("seats");
                let holds = matches!(cell.as_deref(), Some(CODE | PLAN));
                let gone = if why == "put_aside" {
                    self.aside(id)
                } else {
                    last(id).is_some_and(|s| s != w)
                };
                holds && gone && named.iter().any(|s| s == w)
            }),
            _ => false,
        }
    }

    /// Whether another seat's task, not claimed yet, needs this very task, handed in and not
    /// merged (做法 r7 §3), by what can be seen.
    fn waited(&self, t: &str) -> bool {
        let handed = matches!(self.h.cell(t).as_deref(), Some(REVIEW | LOOKBACK));
        if !handed || self.aside(t) || self.merged_since(t) > 0 {
            return false;
        }
        let Some((_, by, _)) = self.done_of(t) else {
            return false;
        };
        let view = self.h.db.split_view(&self.p).expect("view").expect("there");
        let mut needs = view.prereqs.iter().filter(|p| p.active && p.needs == t);
        needs.any(|p| {
            let mut of = self.tasks.iter().map(|(id, _)| id);
            of.any(|id| {
                let under = *id == p.item || self.unit(id) == p.item;
                let open = id != t && !self.aside(id) && self.h.cell(id).is_none();
                let writer = self.h.db.writer(id).expect("writer");
                under && open && writer.is_some_and(|w| w != by)
            })
        })
    }

    /// Whether `t`'s done is reviewed by itself (做法 r9 §1): waited for, or its seat's and
    /// claimed before one that is was handed in.
    fn alone(&self, t: &str) -> bool {
        if self.waited(t) {
            return true;
        }
        let here = self.h.cell(t).as_deref() == Some(LOOKBACK) && self.merged_since(t) == 0;
        let Some((_, by, _)) = self.done_of(t).filter(|_| here) else {
            return false;
        };
        let moves = self.h.db.snapshot().expect("snapshot").moves;
        let of = |id: &str, kind: TicketKind| {
            let all = moves.iter().enumerate();
            let is = all.filter(|(_, m)| m.item == id);
            let is = is.filter(|(_, m)| m.ticket_kind.as_deref() == Some(kind.as_str()));
            is.map(|(i, _)| i).collect::<Vec<usize>>()
        };
        let Some(claimed) = of(t, TicketKind::Claim).first().copied() else {
            return false;
        };
        let mut others = self.tasks.iter().map(|(x, _)| x.as_str());
        others.any(|x| {
            let same = self.done_of(x).is_some_and(|(_, w, _)| w == by);
            let later = of(x, TicketKind::Done).last().is_some_and(|d| *d > claimed);
            x != t && same && later && self.waited(x)
        })
    }

    /// How many `merged` marks `t` has since its latest done was handed in.
    fn merged_since(&self, t: &str) -> usize {
        let at = self.done_of(t).map(|(d, _, _)| d.at).unwrap_or_default();
        let marks = self.h.db.after_marks().expect("marks");
        let of =
            |m: &&aib_store::flow::AfterMarkRow| m.item == t && m.kind == MARK_MERGED && m.at >= at;
        marks.iter().filter(of).count()
    }

    /// 做法 r5 §7 T6b: what is called can be handed in; what could be handed in is called, or
    /// what it waits for is somebody's.
    fn check(&self) -> Result<(), String> {
        let on: BTreeMap<&str, Vec<CallKey>> = SEATS.iter().map(|s| (*s, self.h.on(s))).collect();
        if self.off || self.rolling.is_some() {
            let none = on.values().all(Vec::is_empty);
            return none
                .then_some(())
                .ok_or(format!("called while nothing may be {on:?}"));
        }
        for (s, on) in &on {
            let writes: Vec<&CallKey> = on.iter().filter(|k| k.act != DO_REVIEW).collect();
            if writes.len() > 1 {
                return Err(format!("{s} called to write two {writes:?}"));
            }
            for k in on {
                let take = match k.act.as_str() {
                    DO_CLAIM => self.h.would_take(s, &k.item, TicketKind::Claim),
                    DO_DONE if self.put_back(&k.item) => Ok(()),
                    DO_DONE => self.h.would_take(s, &k.item, TicketKind::Done),
                    DO_REVIEW if self.unseen(&k.item) => Ok(()),
                    DO_REVIEW => self.h.would_take(s, &k.item, TicketKind::Review),
                    _ if self.h.cell(&k.item).as_deref() == Some(LOOKBACK) => Ok(()),
                    _ => Err("not_at_lookback".to_owned()),
                };
                take.map_err(|why| format!("{s} called to {k:?}, refused {why}"))?;
            }
        }
        let mut mine: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (t, _) in self.tasks.iter().filter(|(t, _)| !self.aside(t)) {
            if let Some(w) = self.h.db.writer(t).expect("writer") {
                mine.entry(w).or_default().push(t);
            }
            let cell = self.h.cell(t);
            // 回頭看 too, once every task of its small item was handed in and one is in 審成果
            let unit = self.unit(t);
            let in_unit = |c: &str| {
                let all = self.tasks.iter().filter(|(_, u)| *u == unit);
                all.into_iter()
                    .any(|(id, _)| self.h.cell(id).as_deref() == Some(c))
            };
            let begun = in_unit(REVIEW) || self.alone(t);
            let early = cell.as_deref() == Some(LOOKBACK) && begun && !self.met(t);
            let at_review = matches!(cell.as_deref(), Some(REVIEW_PLAN | REVIEW));
            if !(at_review || early) || self.unseen(t) {
                continue;
            }
            let state = merge_state(&self.h.db, t, None).expect("state");
            if early && state.lit {
                continue;
            }
            let passed = state.passed;
            for r in self.h.db.seats(t, Role::Review).expect("seats") {
                let again = cell.as_deref() != Some(REVIEW_PLAN) && passed.contains(&r);
                if again || self.h.would_take(&r, t, TicketKind::Review).is_err() {
                    continue;
                }
                let called = on.get(r.as_str()).into_iter().flatten();
                if !called
                    .into_iter()
                    .any(|k| k.act == DO_REVIEW && k.item == *t)
                {
                    return Err(format!("{r} not called to review {t}"));
                }
            }
        }
        for (w, mine) in &mine {
            if on[w.as_str()].iter().any(|k| k.act != DO_REVIEW) {
                continue;
            }
            for t in mine {
                match self.could(w, t) {
                    None => {}
                    Some("first") => self.excused(w, t)?,
                    Some(act) => return Err(format!("{w} could {act} {t}, called to nothing")),
                }
            }
        }
        Ok(())
    }

    fn checked(&self, at: &str) {
        if let Err(why) = self.check() {
            let from = self.log.len().saturating_sub(25);
            panic!("reason: {at}: {why}\n{}", self.log[from..].join("\n"));
        }
    }

    /// Everything in the way is put right by the person, and the seats do what they are called
    /// to, writers committing before each hand-in: every task is walked in a bounded number.
    fn finishes(&mut self, at: &str) {
        self.plugin(true);
        self.end_rollback();
        *self.h.notes.mute.lock().expect("mute") = false;
        let view = self.h.db.split_view(&self.p).expect("view").expect("there");
        for p in view.prereqs.into_iter().filter(|p| p.active) {
            let key = self.key();
            ok(self
                .h
                .split(&self.msgs, &need(&p.item, &p.needs, false, &key)));
        }
        for (t, unit) in self.tasks.clone() {
            for id in [&unit, &t] {
                let rev = tree_rev_of(&self.h, &self.p);
                let key = self.key();
                let body =
                    json!({ "type": ITEM_UNDEFER, "item": id, "tree_rev": rev, "idem_key": key });
                let _ = self.h.split(&self.msgs, &body);
            }
            assert!(!self.aside(&t), "precondition: added_back");
            let writer = self
                .h
                .db
                .writer(&t)
                .expect("writer")
                .unwrap_or_else(|| A.to_owned());
            for s in SEATS {
                let (one, two) = (self.key(), self.key());
                if s == writer {
                    // a seat reviewing it is not named to write it
                    let _ = self.h.page(&cancel(&t, "review", s, &two));
                    ok(self.h.page(&assign(&t, "write", s, &one)));
                    continue;
                }
                let _ = self.h.page(&cancel(&t, "write", s, &one));
                ok(self.h.page(&assign(&t, "review", s, &two)));
            }
        }
        for n in 0.. {
            self.checked(&format!("{at} finishing {n}"));
            let next = SEATS
                .iter()
                .find_map(|s| Some((*s, self.h.on(s).into_iter().next()?)));
            let Some((s, k)) = next else {
                break;
            };
            assert!(n < 300, "reason: {at}: never finishes {s} {k:?}");
            self.does(s, &k, false);
        }
        for (t, _) in &self.tasks {
            let done = crate::dev_flow_lookback::task_done(&self.h.db, t).expect("read");
            let lit = merge_state(&self.h.db, t, None).expect("state").lit;
            let cell = self.h.cell(t);
            assert!(
                done && lit,
                "reason: {at}: {t} stays in {cell:?}, lit {lit}"
            );
        }
    }
}

// DNW10 (T6b) no seat is left with work it could hand in and no call, and none is called to what
// is refused: 20 seeds of 200 steps, then every task is finished
#[test]
fn a_walk_never_leaves_a_seat_with_nothing_to_do_and_work_to_hand_in() {
    let mut did: BTreeMap<&str, usize> = BTreeMap::new();
    for seed in 1..=20 {
        let mut w = Walk::new(seed);
        w.checked(&format!("seed {seed} at the start"));
        for n in 0..200 {
            w.step();
            w.checked(&format!("seed {seed} step {n}"));
        }
        w.finishes(&format!("seed {seed}"));
        for (what, n) in w.did {
            *did.entry(what).or_default() += n;
        }
    }
    for what in DID {
        let n = did.get(what).copied().unwrap_or(0);
        assert!(n > 0, "reason: never_walked {what} {did:?}");
    }
}

// ---- the rest of §7 ----

// DNW11 (T14, aeb5c r2) twenty items named in order and from the last back: one letter, and the
// call stays on the one it was for
#[test]
fn twenty_tasks_named_one_after_another_are_one_letter() {
    for back in [false, true] {
        let h = here();
        let p = h.project();
        let mut all: Vec<String> = (0..20)
            .map(|n| id_of(h.page(&add(&p, &format!("Pear {n}"), &format!("i{n}")))))
            .collect();
        if back {
            all.reverse();
        }
        for (n, t) in all.iter().enumerate() {
            ok(h.page(&assign(t, "write", A, &format!("w{n}"))));
        }
        assert_eq!(
            h.called(DO_CLAIM),
            [A],
            "reason: not_one_letter back={back}"
        );
        assert_eq!(h.now(A)["item"], json!(all[0]), "reason: pulled_to_another");
    }
}

// DNW12 (T15) A, then C, then A again: two letters to A, one to C
#[test]
fn a_seat_named_again_is_called_again() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.page(&cancel(&item, "write", A, "x1")));
    assert_eq!(h.now(A)["waits"], "nothing", "reason: still_called");
    ok(h.page(&assign(&item, "write", C, "x2")));
    ok(h.page(&cancel(&item, "write", C, "x3")));
    ok(h.page(&assign(&item, "write", A, "x4")));
    assert_eq!(h.called(DO_CLAIM), [A, C, A]);
}

// DNW13 (T17) every act of AI Dev Flow is looked at after or says why not; a new one is added
// here by hand, so it is asked which it is
#[test]
fn every_act_changes_the_calls_or_says_why_not() {
    let mut all: BTreeSet<&str> = ACTS.into_iter().collect();
    let pages = crate::seat_input::PAGE_ACTS.iter().copied();
    all.extend(pages.filter(|a| a.starts_with("dev_flow_")));
    all.insert(crate::dev_flow_queue::QUEUE_JOIN);
    all.insert(crate::dev_flow_queue::QUEUE_LEAVE);
    let none: BTreeSet<&str> = NO_CALLS.iter().map(|(a, _)| *a).collect();
    assert_eq!(none.len(), NO_CALLS.len(), "reason: an_act_twice");
    for (a, why) in NO_CALLS {
        assert!(all.contains(a), "reason: no_such_act {a}");
        assert!(!why.is_empty(), "reason: no_why {a}");
    }
    for a in &all {
        assert!(follows(a), "reason: not_handed_to_the_desk {a}");
    }
    for a in [
        ITEM_ADD,
        ITEM_EDIT,
        TICKET_FILE,
        ITEM_ASSIGN,
        ACCEPT,
        ITEM_MOVE,
        ITEM_SKIP,
        MERGE_BACK,
        RULEBOOK_EDIT,
        RULEBOOK_ASSIGN,
        SUBMIT,
        ITEM_DEFER,
        ITEM_UNDEFER,
        NEEDS_SET,
    ] {
        assert!(
            all.contains(a) && !none.contains(a),
            "reason: not_looked_after {a}"
        );
    }
    // the act's answer goes by dev_flow_notes::answered, and that looks at the seats after it
    let asked = include_str!("../../seat_input.rs").contains("crate::dev_flow_notes::answered(");
    let notes = include_str!("../../dev_flow_notes.rs");
    let after = notes.contains("crate::dev_flow_desk::after_act(");
    assert!(asked && after, "reason: acts_not_followed");
}

// DNW14 (T18) a letter that did not go, its call taken back before the next start: none is sent
#[test]
fn a_letter_not_sent_of_a_call_taken_back_never_goes() {
    let h = here();
    *h.notes.mute.lock().expect("mute") = true;
    let item = h.item(&[A], &[B]);
    ok(h.page(&cancel(&item, "write", A, "x1")));
    *h.notes.mute.lock().expect("mute") = false;
    h.machine(None).made_again();
    assert!(
        h.called(DO_CLAIM).is_empty(),
        "reason: told_of_what_is_gone"
    );
    ok(h.page(&assign(&item, "write", A, "x2")));
    assert_eq!(h.called(DO_CLAIM), [A]);
}

/// The other seat's work `Y` needs: `C` writes `Z` and `X1`, `A` writes `Y`, which needs `X1`.
fn two_writers() -> (Here, String, String, String) {
    let h = here();
    *h.repo.merged.lock().expect("merged") = true;
    let p = h.project();
    let z = h.another("Zest", &[C], &[B, D]);
    let x1 = h.another("Xigua", &[C], &[B, D]);
    let y = id_of(h.page(&add(&p, "Yam", "y")));
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&y, &x1, true, "n1")));
    ok(h.page(&assign(&y, "write", A, "wy")));
    (h, z, x1, y)
}

// DNW15 (18992 on 8b2d282f9 (a) (b) (c)) a merge of C's Z brings its X1 nobody reviewed: no merged
// mark, and A is not called to what needs it; passed and merged, one letter; 合回 pressed again
// keeps no second mark
#[test]
fn anothers_work_is_there_once_it_is_passed_and_merged() {
    let (h, z, x1, y) = two_writers();
    for t in [&z, &x1] {
        ok(h.seat(C, &file(t, "claim", "mine", &format!("c-{t}"))));
        ok(h.seat(C, &file(t, "done", DONE_TEXT, &format!("d-{t}"))));
    }
    for (s, k) in [(B, "z1"), (D, "z2")] {
        ok(h.seat(s, &file(&z, "review", "fine", k)));
    }
    assert!(h.lit(&z) && !h.lit(&x1));
    assert!(h.steps.record_merged(&z).expect("merged"));
    h.steps.desk().everyone();
    assert_eq!(h.merged(&z), 1);
    assert_eq!(h.merged(&x1), 0, "reason: a_mark_for_work_nobody_reviewed");
    assert!(
        h.called(DO_CLAIM).iter().all(|s| s != A),
        "reason: called_to_unreviewed_work"
    );
    for (s, k) in [(B, "x1"), (D, "x2")] {
        ok(h.seat(s, &file(&x1, "review", "fine", k)));
    }
    let waits = h.now(A);
    assert_eq!(
        (&waits["waits"], &waits["why"]),
        (&json!("person"), &json!("merge")),
        "reason: merge_not_asked"
    );
    assert!(h.steps.record_merged(&x1).expect("merged"));
    assert!(h.steps.record_merged(&x1).expect("again"));
    h.steps.desk().everyone();
    h.steps.desk().everyone();
    assert_eq!(h.merged(&x1), 1, "reason: two_marks");
    let to_a: Vec<_> = h
        .letters(DO_CLAIM)
        .into_iter()
        .filter(|l| l.0 == A)
        .collect();
    assert_eq!(to_a.len(), 1, "reason: not_one_letter");
    assert!(to_a[0].1.contains(&y));
}

// DNW16 (aeb5c r5 L3) the seat's own task alone in 回頭看, its small item not all handed in:
// what needs it is the same seat's to go on with
#[test]
fn a_seat_goes_on_with_its_own_work_before_the_review() {
    let h = here();
    h.steps.set_inbox(Arc::new(Empty));
    let (_, t) = h.minor("Fruit", &[A, C]);
    let y = id_of(h.page(&add(&h.project(), "Yam", "y")));
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&y, &t[0], true, "n1")));
    ok(h.page(&assign(&y, "write", A, "wy")));
    ok(h.seat(A, &file(&t[0], "claim", "mine", "c1")));
    ok(h.seat(A, &file(&t[0], "done", DONE_TEXT, "d1")));
    assert_eq!(h.now(A)["do"], DO_LOOKBACK);
    ok(h.look_back(A, &t[0], "l1"));
    let now = h.now(A);
    assert_eq!(
        (&now["item"], &now["do"]),
        (&json!(y), &json!(DO_CLAIM)),
        "{now}"
    );
}

// DNW61 (001c4 on 3f0f43e0c, the long walk's seed 5) the claim needs a small item not all handed
// in: the one that is stands in 回頭看 and nobody is called to review it yet, so the seat waits
// for the work, not for a review; all handed in, the review is called
#[test]
fn a_small_item_half_handed_in_is_waited_for_as_work() {
    let h = here();
    let (fruit, t) = h.minor("Fruit", &[A, C]);
    let (_, yam) = h.minor("Yam", &[D]);
    for x in &t {
        ok(h.page(&assign(x, "review", D, &format!("rd-{x}"))));
    }
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&yam[0], &fruit, true, "n1")));
    hands_in(&h, A, &t[0]);
    assert_eq!(h.cell(&t[0]).as_deref(), Some(LOOKBACK));
    assert!(!called_to_review(&h, B, &t[0]), "precondition: called");
    let now = h.now(D);
    assert_eq!(now["waits"], "needs", "reason: a_review_nobody_gives {now}");
    hands_in(&h, C, &t[1]);
    for s in [B, D] {
        assert!(called_to_review(&h, s, &t[0]), "reason: not_called {s}");
    }
}

// DNW17 合回 lit by the review list alone (a seat that passed it is named again): no ticket moved
// the task, so that seat is called once more, and its pass does
#[test]
fn a_review_lit_by_the_list_alone_does_not_stay_there() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "v1")));
    ok(h.page(&cancel(&item, "review", B, "x1")));
    ok(h.seat(C, &file(&item, "review", "fine", "v2")));
    ok(h.page(&assign(&item, "review", B, "x2")));
    assert_eq!(
        h.cell(&item).as_deref(),
        Some(REVIEW),
        "precondition: not_moved"
    );
    assert!(h.lit(&item));
    let s = [B, C].into_iter().find(|s| h.now(s)["do"] == DO_REVIEW);
    let s = s.expect("reason: nobody_called");
    ok(h.seat(s, &file(&item, "review", "fine", "v3")));
    assert_eq!(h.cell(&item).as_deref(), Some(LOOKBACK));
}

// DNW18 who wrote the done and is named to review it since is not waited for: the person is to
// name another
#[test]
fn who_wrote_the_work_is_not_waited_for_as_its_reviewer() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.page(&cancel(&item, "write", A, "x1")));
    ok(h.page(&assign(&item, "write", C, "x2")));
    ok(h.page(&assign(&item, "review", A, "x3")));
    let now = h.now(C);
    assert_eq!(
        now["why"], "assign_reviewers",
        "reason: waits_for_the_author {now}"
    );
    ok(h.page(&assign(&item, "review", D, "x4")));
    assert_eq!(h.now(C)["waits"], "review");
}

// DNW19 (§4, T16) a seat's answer says what it is to do now, its own ticket's and task_read's; a
// refusal, the person's answer and an act that changes no call do not
#[test]
fn a_seats_answer_says_what_it_is_to_do_now() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let after = |act: &str, seat: Option<&str>, status: StatusCode| {
        let mut v = json!({});
        h.steps.desk().after(act, seat, status, &mut v);
        v["now"].clone()
    };
    for act in [TICKET_FILE, crate::dev_flow_read::TASK_READ] {
        let now = after(act, Some(A), StatusCode::OK);
        assert_eq!(now["item"], json!(item), "reason: no_now {act}");
        assert_eq!(now["do"], DO_CLAIM);
    }
    assert!(after(TICKET_FILE, Some(A), StatusCode::CONFLICT).is_null());
    assert!(after(ITEM_ASSIGN, None, StatusCode::OK).is_null());
    assert!(after(crate::dev_flow_queue::QUEUE_JOIN, Some(A), StatusCode::OK).is_null());
}

// DNW20 (r5 §3) a reviewer meets another head than the done's: the writer is called to hand it in
// again, the reviewers are not called until it is
#[test]
fn a_head_that_moved_calls_the_writer_and_not_the_reviewers() {
    let h = here();
    let item = h.done_item();
    let first = h.done(&item);
    h.repo.moved(HEAD_2);
    let met = h.seat(B, &file(&item, "review", "fine", "v1"));
    assert_eq!(code(&met).1, "head_moved");
    assert_eq!(h.called(DO_DONE), [A], "reason: writer_not_called");
    assert!(h.last_letter(DO_DONE).contains(&first));
    assert!(h.on(B).is_empty(), "reason: reviewer_called_to_old_work");
    h.repo.commit(HEAD_2);
    ok(h.seat(A, &file(&item, "done", "again", "d2")));
    assert_eq!(
        h.called(DO_REVIEW),
        [B, B],
        "reason: reviewer_not_called_again"
    );
    assert!(h.on(A).is_empty());
}

// DNW21 (T14b) a small item needs another whose tasks are all put aside: nothing there to walk, so
// its task is not called and the person is told; one added back, walked, calls it
#[test]
fn what_needs_an_item_with_nothing_to_do_waits_for_the_person() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let major = id_of(h.page(&add(&p, "Orchard", "o")));
    let x = id_of(h.page(&add_under(&p, &major, "Xigua", "x")));
    let _other = id_of(h.page(&add_under(&p, &major, "Quince", "q")));
    let y = id_of(h.page(&add(&p, "Yam", "y")));
    let under = id_of(h.page(&add_under(&p, &y, "Yam one", "y1")));
    ok(h.page(&assign(&x, "write", A, "wx")));
    ok(h.split(&msgs, &need(&y, &x, true, "n1")));
    let act = |act: &str, k: &str| {
        let rev = tree_rev_of(&h, &p);
        json!({ "type": act, "item": x, "tree_rev": rev, "idem_key": k })
    };
    ok(h.split(&msgs, &act(ITEM_DEFER, "d1")));
    ok(h.page(&assign(&under, "write", A, "wu")));
    let now = h.now(A);
    assert_eq!(
        now["why"], "needs_empty",
        "reason: nothing_taken_as_walked {now}"
    );
    ok(h.split(&msgs, &act(ITEM_UNDEFER, "u1")));
    assert_eq!(h.now(A)["item"], json!(x), "reason: not_called_back");
    ok(h.seat(A, &file(&x, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&x, "done", DONE_TEXT, "d2")));
    // its own look back, and not yet what needs it
    assert_eq!(h.now(A)["item"], json!(x), "reason: begun_while_in_review");
}

// DNW59 (3.3.6, 做法 r1 §6) by hand a task sits on the second layer: one needed and not begun is
// waited for, the item it is under is not taken as empty
#[test]
fn a_needed_task_by_hand_not_begun_is_waited_for() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let orchard = id_of(h.page(&add(&p, "Orchard", "o")));
    let x = id_of(h.page(&add_under(&p, &orchard, "Xigua", "x")));
    let field = id_of(h.page(&add(&p, "Field", "f")));
    let yam = id_of(h.page(&add_under(&p, &field, "Yam", "y")));
    ok(h.page(&assign(&x, "write", A, "wx")));
    ok(h.page(&assign(&yam, "write", B, "wy")));
    ok(h.split(&msgs, &need(&field, &orchard, true, "n1")));
    let now = h.now(B);
    assert_eq!(now["item"], Value::Null, "reason: begun_before_it");
    assert_eq!(now["waits"], "needs", "reason: taken_as_empty {now}");
    assert_eq!(h.now(A)["item"], json!(x), "reason: not_called");
}

// DNW22 (T18) the seat's mode not read: its calls stay as they are, nothing is told twice
#[test]
fn a_mode_not_read_takes_no_call_back() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let on = h.on(A);
    *h.notes.unread.lock().expect("unread") = true;
    for _ in 0..2 {
        h.steps.desk().everyone();
        assert_eq!(h.on(A), on, "reason: taken_back_unread");
    }
    *h.notes.unread.lock().expect("unread") = false;
    h.steps.desk().everyone();
    assert_eq!(h.called(DO_CLAIM), [A], "reason: told_twice {item}");
}

// DNW23 (18992 碼 M2, aeb5c 碼 M1) three seats review it, two passed, its writer commits the next
// thing: the third's review is refused and calls nobody back, and 合回 stays lit
#[test]
fn a_review_that_comes_late_does_not_call_passed_work_back() {
    let h = here();
    let item = h.item(&[A], &[B, C, D]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "v1")));
    ok(h.seat(C, &file(&item, "review", "fine", "v2")));
    assert_eq!(
        h.cell(&item).as_deref(),
        Some(LOOKBACK),
        "precondition: passed"
    );
    h.repo.moved(HEAD_2);
    let late = h.seat(D, &file(&item, "review", "fine", "v3"));
    assert_eq!(code(&late), (StatusCode::CONFLICT, "head_moved".to_owned()));
    assert_eq!(
        h.now(A)["do"],
        DO_LOOKBACK,
        "reason: called_back_to_passed_work"
    );
    let done = h.done(&item);
    assert!(
        h.db.head_seen_of(&done).expect("seen").is_none(),
        "reason: kept"
    );
    // kept all the same, by an aibd from before this one
    let seen = aib_store::flow::calls::HeadSeenRow {
        id: "dfh_old".to_owned(),
        done,
        head: HEAD_2.to_owned(),
        at: AT.to_owned(),
    };
    assert!(h.db.head_seen(seen).expect("write"));
    assert_eq!(
        h.now(A)["do"],
        DO_LOOKBACK,
        "reason: an_old_row_calls_it_back"
    );
    assert!(h.lit(&item));
}

// DNW24 (18992, the edge of M2) lit by the review list alone and still in 審成果: the head that
// moved calls the writer, or the seat called to pass it once more is refused for ever; held for
// space, the wait for it comes first
#[test]
fn lit_but_still_in_review_a_moved_head_calls_the_writer() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "v1")));
    ok(h.page(&cancel(&item, "review", B, "x1")));
    ok(h.seat(C, &file(&item, "review", "fine", "v2")));
    ok(h.page(&assign(&item, "review", B, "x2")));
    assert!(
        h.lit(&item) && h.cell(&item).as_deref() == Some(REVIEW),
        "precondition: lit_there"
    );
    let last = [B, C].into_iter().find(|s| h.now(s)["do"] == DO_REVIEW);
    let last = last.expect("reason: nobody_called");
    h.repo.moved(HEAD_2);
    let met = h.seat(last, &file(&item, "review", "fine", "v3"));
    assert_eq!(code(&met).1, "head_moved");
    assert_eq!(h.now(A)["do"], DO_DONE, "reason: writer_not_called");
    assert!(h.on(last).is_empty(), "reason: called_to_what_is_refused");
    let mark = aib_store::flow::ResourceMark {
        id: "dfm_held".to_owned(),
        item: item.clone(),
        state: aib_store::flow::MARK_WAITING.to_owned(),
        from_cell: REVIEW.to_owned(),
        to_cell: LOOKBACK.to_owned(),
        who: format!("seat:{A}"),
        need: 2,
        free: Some(1),
        since_ms: 0,
        at: AT.to_owned(),
    };
    assert!(h.db.add_mark(mark, None).expect("mark"));
    assert_eq!(h.now(A)["waits"], "space", "reason: not_held_first");
}

// DNW25 (18992 碼 M3) one ticket calls its seat to two things: the answer says one, the other gets
// its letter
#[test]
fn what_the_answer_does_not_say_gets_its_letter() {
    let h = here();
    h.steps.set_inbox(Arc::new(Empty));
    let (_, t) = h.minor("Fruit", &[A, C, D]);
    for other in &t[1..] {
        ok(h.page(&assign(other, "review", A, &format!("a-{other}"))));
    }
    for (s, n) in [(C, 1), (D, 2), (A, 0)] {
        ok(h.seat(s, &file(&t[n], "claim", "mine", &format!("c{n}"))));
        ok(h.seat(s, &file(&t[n], "done", DONE_TEXT, &format!("d{n}"))));
    }
    let on: Vec<String> = h.on(A).into_iter().map(|k| k.item).collect();
    assert_eq!(
        on,
        [t[1].clone(), t[2].clone()],
        "precondition: two_reviews"
    );
    let all = h.letters(DO_REVIEW).into_iter().filter(|l| l.0 == A);
    let all: Vec<String> = all.map(|l| l.1).collect();
    assert_eq!(all.len(), 1, "reason: not_one_letter {all:?}");
    assert!(
        all[0].contains(&t[2]),
        "reason: the_one_said_is_sent {all:?}"
    );
}

// DNW26 (afb95 L1) the task is sent back before the letter of its 回頭看 goes: none goes, and what
// the step back says (a person's lines) is in no letter and in no answer
#[test]
fn a_lookback_letter_never_carries_another_steps_words() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "v1")));
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.seat(C, &file(&item, "review", "fine", "v2")));
    let on = h.on(A);
    assert_eq!(on.len(), 1, "precondition: called");
    assert_eq!(on[0].act, DO_LOOKBACK, "precondition: to_look_back");
    // the 不對 is written and no round has looked at the seats yet
    let body = accept(&item, VERDICT_NOT_OK, "n1");
    let who = PageWho {
        key: PAGE.to_owned(),
        by: BY.to_owned(),
    };
    let act = FlowAct::of(&body).expect("act");
    let fresh = h.fresh_as(id_prefix(act));
    ok(page_answer(act, &h.cx(true), &who, &body, fresh));
    let back = h.db.last_step(&item).expect("read").expect("a step");
    assert_eq!(
        (back.to_cell.as_str(), h.on(A)),
        (CODE, on),
        "precondition: not_looked_at"
    );
    *h.notes.mute.lock().expect("mute") = false;
    let before = h.notes.texts().len();
    assert_eq!(
        h.steps.desk().send_due(A).expect("send"),
        0,
        "reason: a_letter_went"
    );
    assert_eq!(h.notes.texts().len(), before);
    let now = h.now(A);
    assert_eq!(
        (&now["do"], &now["words"]),
        (&json!(DO_DONE), &Value::Null),
        "{now}"
    );
    assert!(
        !now.to_string().contains(&back.prompt),
        "reason: the_lines_are_said"
    );
}

// DNW35 (afb95 L1) a review's letter waits while the other reviewer sends the task back: it does not
// go for the cell the task has left
#[test]
fn a_letter_waits_for_no_task_that_has_moved_on() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    let body = h.naming(&fail(&item, "v1"));
    let fresh = h.fresh_as(TICKET_ID_PREFIX);
    // no round has looked at the seats yet
    ok(seat_answer(&h.cx(true), C, &body, fresh));
    assert_eq!(
        h.cell(&item).as_deref(),
        Some(CODE),
        "precondition: sent_back"
    );
    assert_eq!(h.on(B).len(), 1, "precondition: not_looked_at");
    *h.notes.mute.lock().expect("mute") = false;
    assert_eq!(
        h.steps.desk().send_due(B).expect("send"),
        0,
        "reason: a_letter_went"
    );
}

// DNW27 (afb95 L2) two letters wait and the first has gone when the second call is taken back: the
// second does not go; and one that did not go is not marked sent
#[test]
fn a_call_taken_back_between_two_letters_is_not_sent() {
    let h = here();
    *h.notes.mute.lock().expect("mute") = true;
    for (n, s) in [("Xigua", A), ("Yam", C)] {
        let t = h.another(n, &[s], &[B]);
        ok(h.seat(s, &file(&t, "claim", "mine", &format!("c-{n}"))));
        ok(h.seat(s, &file(&t, "done", DONE_TEXT, &format!("d-{n}"))));
    }
    assert_eq!(h.on(B).len(), 2, "precondition: two_reviews");
    *h.notes.mute.lock().expect("mute") = false;
    let db = h.db.clone();
    *h.notes.after_one.lock().expect("after") = Some(Box::new(move || {
        db.calls_end(Some(B), "test", AT).expect("end");
    }));
    let n = h.steps.desk().send_due(B).expect("send");
    assert_eq!(n, 1, "reason: sent_after_it_was_taken_back");
    assert_eq!(h.called(DO_REVIEW), [B]);
}

// DNW28 (afb95 L2, §4) the ticket and the lines of a send-back go to the seat that writes it alone:
// a reviewer's letter has neither, whatever row there is
#[test]
fn a_reviewers_letter_has_no_lines_of_a_send_back() {
    let h = here();
    let item = h.item(&[A], &[B, C]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &fail(&item, "v1")));
    let back = h.db.last_step(&item).expect("read").expect("a step");
    assert_eq!(back.to_cell, CODE, "precondition: sent_back");
    let ticket = back.ticket.expect("a ticket");
    assert!(
        h.last_letter(DO_DONE).contains(&ticket),
        "precondition: the_writer_is_told"
    );
    let key = CallKey {
        item,
        act: DO_REVIEW.to_owned(),
        about: None,
        step: Some(back.id),
    };
    let want = CallWant {
        id: "dfw_forged".to_owned(),
        key,
        how: CALL_LETTER.to_owned(),
        why: "turn".to_owned(),
    };
    let turn = h.db.calls_turn(D, AT, |_| Ok(Some(vec![want])));
    assert!(turn.expect("turn").is_some());
    assert_eq!(h.steps.desk().send_due(D).expect("send"), 1);
    let text = h.last_letter(DO_REVIEW);
    let says = text.contains(&ticket) || text.contains("條沒過");
    assert!(!says, "reason: a_reviewer_told_of_the_lines {text}");
}

// DNW29 (18992 碼 L2) whose tree is under review: the seat that handed it in begins no other small
// item, named to write it still or not; the seat named after it does
#[test]
fn the_seat_that_handed_it_in_waits_for_its_review() {
    let h = here();
    let x = h.another("Xigua", &[A], &[B, D]);
    ok(h.seat(A, &file(&x, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&x, "done", DONE_TEXT, "d1")));
    let _y = h.another("Yam", &[A], &[B]);
    let z = h.another("Zest", &[C], &[B]);
    assert_eq!(h.now(A)["waits"], "review", "precondition: in_review");
    ok(h.page(&cancel(&x, "write", A, "x1")));
    ok(h.page(&assign(&x, "write", C, "x2")));
    assert_eq!(h.now(A)["waits"], "review", "reason: its_tree_moves_on");
    let now = h.now(C);
    assert_eq!(
        (&now["item"], &now["do"]),
        (&json!(z), &json!(DO_CLAIM)),
        "reason: held {now}"
    );
}

// DNW30 (aeb5c L5; r41 9ad07 / afb95 M2 12-17) a seat's mode is written when the seat is made
// and changed only by the permission switch: Store::set_mode, its one compare-and-set UPDATE,
// called from perm_switch (an approved switch, its way back) and perm_apply (a raise past its
// time, the lowest after a conflict) and from no other file of any crate. A switch stops the seat,
// writes, and starts it again holding it all the while (revive::hold, which aibd's own start, the
// page's 重開, a clear and a relay take too); the rest is written while it does not run, before
// its start. So a running seat runs the mode it was started with, and no act of it has to be
// followed: every reader of the mode reads seat_meta when it decides (each checked, 18992
// MODE-READERS-r41 12-17) and no flow table keeps a seat's mode.
#[test]
fn a_seats_mode_is_changed_only_by_the_permission_switch() {
    let src = include_str!("../../../../aib-store/src/seat_meta.rs");
    let sets: Vec<&str> = src
        .lines()
        .filter(|l| l.contains("UPDATE seat_meta SET") && l.contains("mode ="))
        .collect();
    assert_eq!(
        sets,
        vec![
            "                \"UPDATE seat_meta SET mode = ?2, updated_at = ?4 WHERE seat_id = ?1 AND mode = ?3\","
        ],
        "reason: a_mode_is_changed_and_nobody_looks"
    );
    // who calls it, anywhere in the workspace: the three permission files only (tests' own
    // sources left out; afb95 r41 M2: one more caller in any crate is red)
    let needle = [".set", "_mode("].concat();
    let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
    let mut callers = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if !matches!(name, "tests" | "target" | "knives" | "node_modules") {
                    dirs.push(p);
                }
            } else if name.ends_with(".rs")
                && std::fs::read_to_string(&p)
                    .unwrap_or_default()
                    .contains(&needle)
            {
                let rel = p.strip_prefix(&root).unwrap_or(p.as_path());
                callers.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    callers.sort();
    assert_eq!(
        callers,
        vec![
            "aibd/src/perm_apply.rs".to_owned(),
            "aibd/src/perm_raise_do.rs".to_owned(),
            "aibd/src/perm_switch.rs".to_owned()
        ],
        "reason: a_mode_is_changed_and_nobody_looks"
    );
}

/// A small item `name` with a task of each of `writers`, two seats (B, D) reviewing each.
pub(super) fn read_by_two(h: &Here, name: &str, writers: &[&str]) -> Vec<String> {
    let (_, tasks) = h.minor(name, writers);
    for t in &tasks {
        ok(h.page(&assign(t, "review", D, &format!("rd-{t}"))));
    }
    tasks
}

/// `seat` claims `t` and hands it in.
pub(super) fn hands_in(h: &Here, seat: &str, t: &str) {
    ok(h.seat(seat, &file(t, "claim", "mine", &format!("c-{t}"))));
    ok(h.seat(seat, &file(t, "done", DONE_TEXT, &format!("d-{t}"))));
}

fn called_to_review(h: &Here, seat: &str, t: &str) -> bool {
    let on = h.on(seat);
    on.iter().any(|k| k.act == DO_REVIEW && k.item == t)
}

pub(super) fn put(h: &Here, msgs: &MessageDb, act: &str, t: &str, key: &str) {
    let rev = tree_rev_of(h, &h.project());
    let body = json!({ "type": act, "item": t, "tree_rev": rev, "idem_key": key });
    ok(h.split(msgs, &body));
}

// DNW36 (做法 r7 §3, r9 §1) one small item, two seats, the second task needs the first: the first
// is reviewed by itself, merged, the second is called; then that one is reviewed and the first is
// not again
#[test]
fn a_task_another_seat_waits_for_is_reviewed_by_itself() {
    let h = here();
    *h.repo.merged.lock().expect("merged") = true;
    let t = read_by_two(&h, "Fruit", &[C, A]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, C, &t[0]);
    assert!(
        !called_to_review(&h, B, &t[0]),
        "precondition: nobody_waits_for_it"
    );
    ok(h.split(&msgs, &need(&t[1], &t[0], true, "n1")));
    for s in [B, D] {
        assert!(
            called_to_review(&h, s, &t[0]),
            "reason: the_one_waited_for_is_not_reviewed"
        );
    }
    assert_eq!(h.cell(&t[0]).as_deref(), Some(LOOKBACK));
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert!(h.lit(&t[0]));
    assert_eq!(h.now(A)["why"], "merge", "reason: merge_not_asked");
    assert!(h.steps.record_merged(&t[0]).expect("merged"));
    h.steps.desk().everyone();
    assert_eq!(h.now(A)["item"], json!(t[1]), "reason: not_called_after");
    hands_in(&h, A, &t[1]);
    assert_eq!(h.cell(&t[1]).as_deref(), Some(REVIEW));
    assert!(called_to_review(&h, B, &t[1]));
    assert!(
        !called_to_review(&h, B, &t[0]),
        "reason: reviewed_a_second_time"
    );
}

// DNW77 (second review E2) the first merged after a weekend: the one that waited for it is told by
// itself
#[test]
fn a_merge_after_days_gives_the_next_its_turn() {
    let h = here();
    *h.repo.merged.lock().expect("merged") = true;
    let t = read_by_two(&h, "Fruit", &[C, A]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, C, &t[0]);
    ok(h.split(&msgs, &need(&t[1], &t[0], true, "n1")));
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let told = || {
        let all = h.letters(DO_CLAIM).into_iter();
        all.filter(|(s, x, _)| s == A && x.contains(&t[1])).count()
    };
    let before = told();
    let monday = "2026-12-14T09:00:00.000Z".to_owned();
    *h.notes.clock.lock().expect("clock") = Some(monday);
    assert!(h.steps.record_merged(&t[0]).expect("merged"));
    h.steps.desk().everyone();
    assert_eq!(told(), before + 1, "reason: held_as_old");
}

// DNW37 the calls go when nobody waits any more: the waiting task is the same seat's, put aside,
// not named to a seat, or claimed; a review already written is taken all the same
#[test]
fn nobody_waiting_takes_the_early_review_back() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[C, A]);
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&t[1], &t[0], true, "n1")));
    hands_in(&h, C, &t[0]);
    let called = || called_to_review(&h, B, &t[0]);
    assert!(called(), "precondition: waited_for");
    ok(h.page(&cancel(&t[1], "write", A, "x1")));
    assert!(!called(), "reason: nobody_is_named_to_wait");
    ok(h.page(&assign(&t[1], "write", C, "x2")));
    assert!(!called(), "reason: the_same_seat_waits_for_no_merge");
    assert!(h.would_take(B, &t[0], TicketKind::Review).is_ok());
    ok(h.page(&assign(&t[1], "write", A, "x3")));
    assert!(called());
    ok(h.split(&msgs, &need(&t[1], &t[0], false, "n2")));
    assert!(!called(), "reason: the_need_is_gone");
}

// DNW38 (aeb5c r7 M1, r9 §1) the same seat's other done, claimed before the one waited for was
// handed in, is reviewed too, of another small item all the same; and until both are passed that
// seat begins no other task, of the same small item either
#[test]
fn what_the_merge_may_bring_is_reviewed_with_it() {
    let h = here();
    h.steps.set_inbox(Arc::new(Empty));
    let t = read_by_two(&h, "Fruit", &[C, A, C]);
    let z = read_by_two(&h, "Zest", &[C, A]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, C, &z[0]);
    hands_in(&h, C, &t[0]);
    for (x, k) in [(&z[0], "l1"), (&t[0], "l2")] {
        ok(h.look_back(C, x, k));
    }
    assert_eq!(
        h.now(C)["item"],
        json!(t[2]),
        "precondition: the_next_is_called"
    );
    ok(h.split(&msgs, &need(&t[1], &t[0], true, "n1")));
    assert!(called_to_review(&h, B, &t[0]));
    assert!(
        called_to_review(&h, B, &z[0]),
        "reason: what_comes_with_it_is_not_reviewed"
    );
    assert_eq!(
        h.now(C)["waits"],
        "review",
        "reason: the_head_under_review_moves_on"
    );
    // the other small item's review over, the early one of its own is left: the next still waits
    for x in [&z[0], &t[0]] {
        assert_eq!(
            h.now(C)["waits"],
            "review",
            "reason: begun_under_the_early_review"
        );
        for s in [B, D] {
            ok(h.seat(s, &file(x, "review", "fine", &format!("r-{x}-{s}"))));
        }
    }
    assert_eq!(h.now(C)["item"], json!(t[2]), "reason: not_called_again");
}

// DNW39 (做法 r8 §3) the last task not handed in is put aside: the rest goes to its review, once;
// with another still open it does not; brought back and handed in meanwhile, it is reviewed too
#[test]
fn the_last_open_task_put_aside_begins_the_review() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C, C]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    assert_eq!(
        h.cell(&t[0]).as_deref(),
        Some(LOOKBACK),
        "reason: one_is_still_open"
    );
    put(&h, &msgs, ITEM_DEFER, &t[2], "d2");
    assert_eq!(
        h.cell(&t[0]).as_deref(),
        Some(REVIEW),
        "reason: never_reviewed"
    );
    assert!(called_to_review(&h, B, &t[0]));
    let steps = h.db.steps_of(&t[0]).expect("steps").len();
    h.steps.made_again();
    assert_eq!(h.db.steps_of(&t[0]).expect("steps").len(), steps);
    put(&h, &msgs, ITEM_UNDEFER, &t[1], "u1");
    hands_in(&h, C, &t[1]);
    assert!(
        called_to_review(&h, B, &t[1]),
        "reason: handed_in_during_the_review_and_not_in_it"
    );
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let steps = h.db.steps_of(&t[0]).expect("steps").len();
    h.steps.made_again();
    assert_eq!(
        h.db.steps_of(&t[0]).expect("steps").len(),
        steps,
        "reason: reviewed_for_good_and_taken_back"
    );
}

// DNW40 a task put aside before the others hand in is not waited for
#[test]
fn a_task_put_aside_is_no_part_of_the_hand_in() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let msgs = crate::messages::scratch_db();
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    hands_in(&h, A, &t[0]);
    assert_eq!(
        h.cell(&t[0]).as_deref(),
        Some(REVIEW),
        "reason: waits_for_what_is_put_aside"
    );
}

// DNW41 the small item is done once every task of it not put aside on the page is accepted
#[test]
fn a_small_item_is_done_without_what_is_put_aside() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let minor = h.db.item(&t[0]).expect("read").expect("item").parent;
    let minor = minor.expect("reason: no_small_item");
    assert!(!h.db.done(&minor).expect("done"));
    h.accepted(&t[0], "v1");
    assert!(
        h.db.done(&minor).expect("done"),
        "reason: waits_for_what_is_put_aside"
    );
}

/// The small item `t` is under.
pub(super) fn above(h: &Here, t: &str) -> String {
    let item = h.db.item(t).expect("read").expect("item");
    item.parent.expect("reason: no_small_item")
}

/// The small item `minor` follows a rulebook of its own: 快速通道's cells and `cell`, after the
/// cell `after`. With work in it already, what that puts before the work is confirmed.
pub(super) fn follows_with(h: &Here, minor: &str, after: &str, cell: Value) {
    let mut cells = h.cells();
    cells.remove(place(&cells, "review_plan"));
    let at = place(&cells, after) + 1;
    cells.insert(at, cell);
    let book = h.created("Mine", "n1");
    ok(h.page(&book_edit(&book, &cells, "n2")));
    let count = ok(h.page(&dry(on_item(minor, Some(book.as_str()), "n3"))));
    let named = confirmed(on_item(minor, Some(book.as_str()), "n4"), &count);
    ok(h.page(&named));
}

// DNW43 (aeb5c on e031c9f89 M1) 審成果 then 你審: while one task is in 審成果, the other, in
// 回頭看, is not taken to 你審, at a start, after a 先不做 of another small item, or handed in
// again; once it passed, 你審 is walked, once
#[test]
fn the_persons_review_waits_for_the_seats_review() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let z = read_by_two(&h, "Zest", &[A, A]);
    let minor = above(&h, &t[0]);
    let by_me = review_cell("by_me", REVIEW_PERSON);
    follows_with(&h, &minor, "review_other", by_me);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    hands_in(&h, C, &t[1]);
    let first = || (h.cell(&t[0]), h.calls(&minor));
    let still = (Some(LOOKBACK.to_owned()), vec![REVIEW.to_owned()]);
    assert_eq!(first(), still, "precondition: one_review");
    h.steps.made_again();
    assert_eq!(first(), still, "reason: the_person_asked_at_a_start");
    put(&h, &msgs, ITEM_DEFER, &z[0], "d1");
    assert_eq!(first(), still, "reason: the_person_asked_by_a_put_aside");
    h.repo.own_at(A, HEAD_2);
    ok(h.seat(A, &file(&t[0], "done", "again", "d2")));
    assert_eq!(first(), still, "reason: the_person_asked_by_a_hand_in");
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[1], "review", "fine", k)));
    }
    assert_eq!(
        (h.cell(&t[1]).as_deref(), h.calls(&minor)),
        (Some("by_me"), vec![REVIEW.to_owned(), "by_me".to_owned()]),
        "reason: the_person_never_asked"
    );
}

// DNW44 (aeb5c on e031c9f89 L2) the open task is taken out while its small item is put aside:
// brought back, the small item goes to its review
#[test]
fn a_small_item_brought_back_goes_to_its_review() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let z = read_by_two(&h, "Zest", &[A]);
    let (minor, other) = (above(&h, &t[0]), above(&h, &z[0]));
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    put(&h, &msgs, ITEM_DEFER, &minor, "d1");
    let rev = tree_rev_of(&h, &h.project());
    ok(h.page(&move_to(&t[1], Some(other.as_str()), 1, rev, "m1")));
    assert_eq!(h.cell(&t[0]).as_deref(), Some(LOOKBACK));
    put(&h, &msgs, ITEM_UNDEFER, &minor, "u1");
    assert_eq!(
        h.cell(&t[0]).as_deref(),
        Some(REVIEW),
        "reason: never_reviewed"
    );
}

// DNW45 (aeb5c on e031c9f89 L3) a review put before work done, asked of a task put aside too: the
// small item is accepted without that one's; brought back, it is walked
#[test]
fn a_review_owed_by_what_is_put_aside_holds_no_accept() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    hands_in(&h, C, &t[1]);
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[1], "review", "fine", k)));
    }
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    // the round that passed was the one put aside's: what is left has its own (DNW39)
    for (s, k) in [(B, "r3"), (D, "r4")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let minor = above(&h, &t[0]);
    follows_with(&h, &minor, "hand_in", review_cell("look", REVIEW_SELF));
    assert_eq!(h.cell(&t[0]).as_deref(), Some("look"));
    ok(h.seat(A, &file(&t[0], "review", "checked", "s1")));
    assert_eq!(h.cell(&t[0]).as_deref(), Some(LOOKBACK));
    let snap = h.db.snapshot().expect("snapshot");
    assert!(
        rb::pending_backfills(&snap, &minor).is_empty(),
        "reason: pending_for_what_is_put_aside"
    );
    h.accepted(&t[0], "v1");
    put(&h, &msgs, ITEM_UNDEFER, &t[1], "u1");
    assert_eq!(
        h.cell(&t[1]).as_deref(),
        Some("look"),
        "reason: back_and_never_checked"
    );
}

// DNW52 (aeb5c on 2f6c9fa01 L2) the rest is accepted, then a review is put before work done: what
// is put aside still owes its own, brought back it is walked; what is accepted is asked nothing
#[test]
fn what_is_put_aside_owes_its_review_when_the_rest_is_accepted() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let msgs = crate::messages::scratch_db();
    hands_in(&h, A, &t[0]);
    hands_in(&h, C, &t[1]);
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[1], "review", "fine", k)));
    }
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    // a review begun by a 先不做 holds the 驗收 as one begun by a hand-in does
    let early = h.page(&accept(&t[0], VERDICT_OK, "v0"));
    let out = (StatusCode::CONFLICT, "not_waiting_on_this".to_owned());
    assert_eq!(code(&early), out, "reason: accepted_while_in_review");
    for (s, k) in [(B, "r3"), (D, "r4")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    h.accepted(&t[0], "v1");
    let minor = above(&h, &t[0]);
    follows_with(&h, &minor, "hand_in", review_cell("look", REVIEW_SELF));
    assert_ne!(
        h.cell(&t[0]).as_deref(),
        Some("look"),
        "reason: accepted_work_asked_again"
    );
    put(&h, &msgs, ITEM_UNDEFER, &t[1], "u1");
    assert_eq!(
        h.cell(&t[1]).as_deref(),
        Some("look"),
        "reason: back_and_never_checked"
    );
}

// DNW53 (afb95 on f89aa58c6 M1) put aside before 3.3.8 (`skip_at`) while a seat writes it:
// nothing is taken, the seat waits for the person; 加回來 on that same row and it hands in, then goes on
#[test]
fn what_the_card_puts_aside_while_it_is_written_comes_back() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let p = h.project();
    let pear = h.another("Pear", &[A], &[B, D]);
    let fig = h.another("Fig", &[A], &[B, D]);
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    skip_the_older_way(&h.db, &pear, "later");
    let no = h.seat(A, &file(&pear, "done", DONE_TEXT, "d1"));
    assert_eq!(code(&no).1, "item_deferred", "reason: taken_while_aside");
    assert_eq!(h.now(A)["why"], "put_aside", "reason: person_not_asked");
    // the part where things come back has it, with the words it was put aside with
    let view = h.db.split_view(&p).expect("read").expect("view");
    let said = crate::dev_flow_split::view_json(&view, None);
    let rows = said["items"].as_array().expect("items");
    let row = rows.iter().find(|r| r["id"] == json!(pear)).expect("row");
    assert_eq!(row["deferred"]["reason"], "later", "reason: not_listed");
    put(&h, &msgs, ITEM_UNDEFER, &pear, "u1");
    let row = h.db.item(&pear).expect("read").expect("pear");
    assert_eq!((row.skip_at, row.skip_why), (None, None));
    assert_eq!(h.now(A)["item"], json!(pear), "reason: not_called_back");
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d2")));
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&pear, "review", "fine", k)));
    }
    h.accepted(&pear, "v1");
    ok(h.seat(A, &file(&fig, "claim", "mine", "c2")));
}

// DNW46 (aeb5c on e031c9f89 L4) the fifth cell counts and names no task put aside; what is put
// aside is read the same from the whole file and from one project's tree
#[test]
fn a_look_back_names_nothing_put_aside() {
    use crate::dev_flow_lookback::{next_task, reckon};
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, A, A]);
    let z = read_by_two(&h, "Zest", &[C]);
    let msgs = crate::messages::scratch_db();
    put(&h, &msgs, ITEM_DEFER, &t[1], "d1");
    let item = h.db.item(&t[0]).expect("read").expect("item");
    assert_eq!(
        next_task(&h.db, &item, A).expect("read"),
        Some(t[2].clone()),
        "reason: called_next_to_what_is_put_aside"
    );
    let of_a = reckon(&h.db, &item, C).expect("read").others_now;
    assert_eq!(of_a[0]["total"], 2, "reason: counted_though_put_aside");
    put(&h, &msgs, ITEM_DEFER, &above(&h, &z[0]), "d2");
    let view = h.db.split_view(&h.project()).expect("view").expect("there");
    let tree = crate::dev_flow_summary::TreeNow::of(&view).out;
    let tree: BTreeSet<String> = tree.into_iter().collect();
    let out = h.db.aside_now().expect("aside");
    assert!(out.contains(&z[0]), "reason: under_a_put_aside_not_out");
    assert_eq!(out, tree);
}

/// [`two_writers`], C's Xigua handed in at [`HEAD_2`], passed and merged.
pub(super) fn xigua_merged() -> (Here, String, String) {
    let (h, _, x1, y) = two_writers();
    h.repo.own_at(C, HEAD_2);
    hands_in(&h, C, &x1);
    for (s, k) in [(B, "x1"), (D, "x2")] {
        ok(h.seat(s, &file(&x1, "review", "fine", k)));
    }
    assert!(h.steps.record_merged(&x1).expect("merged"));
    h.steps.desk().everyone();
    (h, x1, y)
}

/// The heads `seat` may bring into its copy now.
fn heads(h: &Here, seat: &str) -> Vec<String> {
    let all = h.steps.desk().brings(seat).expect("brings").expect("read");
    all.into_iter().map(|b| b.head).collect()
}

// DNW47 (做法 r10 §1, §2, §3) what a seat may bring into its copy: the head that passed and was
// merged, of what its own claimed task needs; its answer, its task's read and the fetch say the
// same. Not before its claim, not another seat, not put aside, with the need off, given to another
// seat, handed in again since, in a rollback, or with the plugin off
#[test]
fn a_seat_brings_in_what_its_claimed_task_needs_and_nothing_else() {
    let (h, x1, y) = xigua_merged();
    let msgs = crate::messages::scratch_db();
    let none = Vec::<String>::new();
    assert_eq!(heads(&h, A), none, "reason: before_the_claim");
    ok(h.seat(A, &file(&y, "claim", "mine", "cy")));
    let all = h.steps.desk().brings(A).expect("brings").expect("read");
    let want = crate::dev_flow_now::Bring {
        item: y.clone(),
        claim: Some(HEAD_1.to_owned()),
        needs: x1.clone(),
        head: HEAD_2.to_owned(),
    };
    assert_eq!(all, [want], "reason: not_the_passed_head");
    assert_eq!(h.now(A)["bring"], json!([HEAD_2]), "reason: not_told");
    let read = json!({ "type": crate::dev_flow_read::TASK_READ, "item": y });
    let read = ok(h.seat(A, &read));
    let want = json!([{ "task": x1, "head": HEAD_2, "cannot": null }]);
    assert_eq!(read["bring"], want);
    for s in [B, C, D] {
        assert_eq!(heads(&h, s), none, "reason: another_seat {s}");
    }
    h.notes.gone.lock().expect("gone").push(A.to_owned());
    assert_eq!(heads(&h, A), none, "reason: may_not_work_the_flow");
    h.notes.gone.lock().expect("gone").clear();
    *h.notes.unread.lock().expect("unread") = true;
    let unread = h.steps.desk().brings(A).expect("brings");
    assert_eq!(unread, None, "reason: not_read_taken_as_nothing");
    *h.notes.unread.lock().expect("unread") = false;
    put(&h, &msgs, ITEM_DEFER, &y, "d1");
    assert_eq!(heads(&h, A), none, "reason: put_aside");
    put(&h, &msgs, ITEM_UNDEFER, &y, "u1");
    assert_eq!(heads(&h, A), [HEAD_2], "precondition: back");
    ok(h.split(&msgs, &need(&y, &x1, false, "n2")));
    assert_eq!(heads(&h, A), none, "reason: not_needed");
    ok(h.split(&msgs, &need(&y, &x1, true, "n3")));
    h.repo.own_at(C, &"3".repeat(40));
    ok(h.seat(C, &file(&x1, "done", "again", "dx2")));
    assert_eq!(heads(&h, A), none, "reason: an_older_head_or_not_passed");
}

// DNW48 the same, the task given to another seat: neither the one before nor, unclaimed, the one
// after; and nothing while a rollback of the project runs
#[test]
fn a_task_given_away_or_rolled_back_brings_nothing_in() {
    let (h, _, y) = xigua_merged();
    ok(h.seat(A, &file(&y, "claim", "mine", "cy")));
    assert_eq!(heads(&h, A), [HEAD_2], "precondition: may_bring");
    ok(h.page(&assign(&y, "write", D, "w2")));
    for s in [A, D] {
        assert!(heads(&h, s).is_empty(), "reason: given_away {s}");
    }
    ok(h.page(&cancel(&y, "write", D, "w3")));
    assert_eq!(heads(&h, A), [HEAD_2], "precondition: its_again");
    let roll = aib_store::flow::NewRollback {
        id: "dfj_bring".to_owned(),
        project: h.project(),
        item: y,
        undo_of: None,
        b: "b".repeat(40),
        h: "c".repeat(40),
        c: "d".repeat(40),
        list_sha256: "e".repeat(64),
        who: PAGE.to_owned(),
        at: AT.to_owned(),
        nth: None,
    };
    assert!(h.db.begin_rollback(roll).expect("begin").is_ok());
    assert!(heads(&h, A).is_empty(), "reason: in_a_rollback");
}

// DNW49 (做法 r10 §6) a seat with no copy of its own is called to write nothing, named or half way
// through, and the person is told; not read, it is called as any; what it handed in before it
// looks back on
#[test]
fn a_seat_with_no_copy_of_its_own_is_not_called_to_write() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let says = |c: SeatCopy| {
        *h.notes.copies.lock().expect("copies") = vec![(A.to_owned(), c)];
        h.steps.desk().everyone();
    };
    let told = |why: &str| {
        let now = h.now(A);
        assert_eq!(now["why"], "no_copy_of_its_own", "reason: {why}");
        assert!(h.on(A).is_empty(), "reason: called_all_the_same {why}");
    };
    says(SeatCopy::No);
    told("named");
    says(SeatCopy::Unread);
    assert_eq!(h.now(A)["item"], json!(t[0]), "reason: not_called");
    ok(h.seat(A, &file(&t[0], "claim", "mine", "c1")));
    says(SeatCopy::No);
    told("half_way");
    says(SeatCopy::Of("/one".into()));
    ok(h.seat(A, &file(&t[0], "done", DONE_TEXT, "d1")));
    says(SeatCopy::No);
    assert_eq!(h.now(A)["do"], DO_LOOKBACK, "reason: not_looked_back_on");
}

// DNW56 (aeb5c on b6d2093fd L4) with no copy of its own, what a seat handed in is still looked
// back on, whatever else it is named to write; then the person is told
#[test]
fn a_seat_with_no_copy_looks_back_on_what_it_handed_in() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, A]);
    hands_in(&h, A, &t[0]);
    let no = vec![(A.to_owned(), SeatCopy::No)];
    *h.notes.copies.lock().expect("copies") = no;
    h.steps.desk().everyone();
    let now = h.now(A);
    assert_eq!(now["do"], DO_LOOKBACK, "reason: not_looked_back_on");
    assert_eq!(now["item"], json!(t[0]));
    h.steps.set_inbox(Arc::new(Empty));
    ok(h.look_back(A, &t[0], "l1"));
    assert_eq!(h.now(A)["why"], "no_copy_of_its_own", "reason: not_said");
}

// DNW57 (aeb5c on b6d2093fd L6) pressed again to keep the mark and still not kept: the same
// answer, and it says so
#[tokio::test]
async fn a_merge_still_not_kept_says_so() {
    let body = json!({ "code": "nothing_to_merge", "message": "m", "request_id": "r" });
    let no = (StatusCode::CONFLICT, axum::Json(body)).into_response();
    let r = merged_mark(Some("dfi_none".to_owned()), no).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let bytes = axum::body::to_bytes(r.into_body(), 64 * 1024).await;
    let v: Value = serde_json::from_slice(&bytes.expect("body")).expect("json");
    assert_eq!(v["code"], "nothing_to_merge");
    assert_eq!(v["recorded"], json!(false), "reason: not_kept_unsaid");
}

// DNW53 (做法 r10a 1) the reviewers are told of the commits there before the claim, and read them
// with the rest AIB checked; none there, nothing is said
#[test]
fn what_was_there_before_the_claim_is_shown_to_the_reviewers() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A, C]);
    let commit = "9".repeat(40);
    let seat = Some(A.to_owned());
    *h.repo.early.lock().expect("early") = vec![Early { commit, seat }];
    hands_in(&h, A, &t[0]);
    h.repo.early.lock().expect("early").clear();
    hands_in(&h, C, &t[1]);
    let read = |task: &str| {
        let act = json!({ "type": crate::dev_flow_read::TASK_READ, "item": task });
        ok(h.seat(B, &act))["done"].clone()
    };
    let (one, two) = (read(&t[0]), read(&t[1]));
    let want = json!([{ "commit": "9".repeat(40), "by": "writer" }]);
    let got = &one["checked"];
    assert_eq!(got["before_commits"], want, "reason: not_shown");
    assert_eq!(got["claim_head"], HEAD_1);
    assert!(got["files"].is_array() && one["before_says"].is_string());
    assert_eq!(two["checked"]["before_commits"], json!([]));
    assert!(two["before_says"].is_null(), "reason: said_of_nothing");
    let told = h.letters(DO_REVIEW);
    let says = |task: &str| {
        let of = |(_, x, _): &&(String, String, String)| x.contains(task);
        let l = told.iter().find(of).expect("a letter");
        l.1.contains("有 1 顆提交領取前就有")
    };
    assert!(says(&t[0]), "reason: the_reviewer_not_told");
    assert!(!says(&t[1]), "reason: told_of_nothing");
}

// DNW54 (做法 r10b, aeb5c r10 L2) a done filed before there was a list is handed in again on the
// same head; what was passed without the list does not count on it, and is asked anew
#[test]
fn a_done_with_no_list_is_handed_in_again_and_reviewed_again() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A]);
    hands_in(&h, A, &t[0]);
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert!(h.lit(&t[0]), "precondition: lit");
    let again = |k: &str| h.seat(A, &file(&t[0], "done", "again", k));
    assert_eq!(code(&again("d2")).1, "nothing_new");
    let raw = rusqlite::Connection::open(h.db.path()).expect("raw");
    let wait = std::time::Duration::from_secs(5);
    raw.busy_timeout(wait).expect("busy");
    raw.execute_batch("DROP TRIGGER ticket_checks_no_update")
        .expect("drop");
    let sql = "UPDATE ticket_checks SET checks = json_remove(checks, '$.before_commits')
               WHERE ticket = ?1";
    let n = raw.execute(sql, [h.done(&t[0])]).expect("update");
    assert_eq!((n, h.lit(&t[0])), (1, true), "precondition: an_old_done");
    ok(again("d3"));
    assert!(!h.lit(&t[0]), "reason: passed_without_the_list");
    for (s, k) in [(B, "r3"), (D, "r4")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert!(h.lit(&t[0]), "reason: never_passed_again");
}

// DNW58 (afb95 on 44092c195 L1) the list of a done handed in grew, its head the same: handed in
// again, and what was passed without the new one is asked anew; the list the same, it is not taken
#[test]
fn a_done_whose_list_grew_is_handed_in_and_reviewed_again() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A]);
    let list = |n: &[&str]| {
        let of = |c: &&str| Early {
            commit: c.repeat(40),
            seat: None,
        };
        *h.repo.early.lock().expect("early") = n.iter().map(of).collect();
    };
    list(&["8"]);
    hands_in(&h, A, &t[0]);
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert!(h.lit(&t[0]), "precondition: lit");
    let again = |k: &str| h.seat(A, &file(&t[0], "done", "again", k));
    assert_eq!(code(&again("d2")).1, "nothing_new");
    list(&["8", "9"]);
    ok(again("d3"));
    assert!(!h.lit(&t[0]), "reason: passed_without_the_new_one");
    for (s, k) in [(B, "r3"), (D, "r4")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert!(h.lit(&t[0]), "reason: never_passed_again");
}

// DNW55 (做法 r10b, aeb5c r10 L3, afb95 L1) what 合回 would bring that is not passed is there
// before it is pressed; not read, nothing is said and 合回 is as it was; merged, nothing is
#[test]
fn what_merging_would_bring_is_said_before_it_is_pressed() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[A]);
    hands_in(&h, A, &t[0]);
    let brings = || h.review_read(&t[0])["brings"].clone();
    let of = Of {
        id: "dfi_other".to_owned(),
        commits: vec!["8".repeat(40)],
    };
    let b = Brings {
        items: vec![of],
        unmarked: vec!["7".repeat(40)],
        ..Brings::default()
    };
    *h.repo.brings.lock().expect("brings") = Some(b);
    assert!(brings().is_null(), "reason: said_of_what_is_not_passed");
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    let got = brings();
    assert_eq!(got["items"][0]["item"], "dfi_other", "reason: not_said");
    assert_eq!(got["unmarked"]["n"], 1, "reason: unmarked_not_said");
    *h.repo.brings.lock().expect("brings") = None;
    let read = h.review_read(&t[0]);
    assert!(read["brings"].is_null() && read["lit"] == true);
}

// DNW50 (做法 r9 §3) what was merged into another folder than the one a seat's copy comes off is
// not there for it: the person is told, it is not called; the same folder, it is
#[test]
fn work_merged_into_another_folder_is_not_there() {
    let (h, _, y) = xigua_merged();
    let off = |a: &str, c: &str| {
        let of = |p: &str| SeatCopy::Of(p.into());
        let both = vec![(A.to_owned(), of(a)), (C.to_owned(), of(c))];
        *h.notes.copies.lock().expect("copies") = both;
    };
    off("/one", "/two");
    assert_eq!(h.now(A)["why"], "merge_not_here", "reason: not_said");
    off("/one", "/one");
    assert_eq!(h.now(A)["item"], json!(y), "reason: not_called");
    ok(h.seat(A, &file(&y, "claim", "mine", "cy")));
    assert_eq!(heads(&h, A), [HEAD_2], "precondition: may_bring");
    off("/one", "/two");
    assert!(heads(&h, A).is_empty(), "reason: from_another_folder");
}

// DNW42 (做法 r6 §2, r7 §2) what is needed was written where 合回 never goes: its review first, as
// any; passed, the person is told it is not merged here; not read, 合回 is asked for as any; the
// same seat writing both, as the page says, it is called with no merge
#[test]
fn work_that_is_never_merged_here_is_said_so() {
    let h = here();
    let t = read_by_two(&h, "Fruit", &[C, A]);
    let msgs = crate::messages::scratch_db();
    ok(h.split(&msgs, &need(&t[1], &t[0], true, "n1")));
    let says = |m: Option<bool>| {
        *h.notes.merges.lock().expect("merges") = vec![(C.to_owned(), m)];
    };
    says(Some(false));
    hands_in(&h, C, &t[0]);
    assert_eq!(h.now(A)["waits"], "review", "reason: not_reviewed_first");
    for (s, k) in [(B, "r1"), (D, "r2")] {
        ok(h.seat(s, &file(&t[0], "review", "fine", k)));
    }
    assert_eq!(
        h.now(A)["why"],
        "merge_not_here",
        "reason: told_to_press_what_never_works"
    );
    let page = || {
        let read = item_answer_on(true, Ok(h.db.clone()), &t[0], Some(&*h.steps));
        let v = ok(read);
        (v["review"]["lit"].clone(), v["review"]["not_here"].clone())
    };
    assert_eq!(page(), (json!(false), json!(true)), "reason: lit");
    // the folder is gone, so its head is not read either: still said to be gone
    *h.repo.unreadable.lock().expect("unreadable") = true;
    assert_eq!(page(), (json!(false), json!(true)), "reason: gone_unsaid");
    *h.repo.unreadable.lock().expect("unreadable") = false;
    says(None);
    assert_eq!(h.now(A)["why"], "merge", "reason: not_read_taken_as_never");
    assert_eq!(page(), (json!(true), json!(false)));
    says(Some(false));
    ok(h.page(&assign(&t[1], "write", C, "x1")));
    h.steps.set_inbox(Arc::new(Empty));
    ok(h.look_back(C, &t[0], "l1"));
    let now = h.now(C);
    assert_eq!(
        (&now["item"], &now["do"]),
        (&json!(t[1]), &json!(DO_CLAIM)),
        "{now}"
    );
}
