//! AI Dev Flow 2.4.5 B (做法 r5 §7): whom the flow calls, walked on the stand-ins (R27) by the
//! real acts. What can be handed in is asked of the step machine itself (`Steps::prepare`,
//! nothing filed), never of `dev_flow_now`, so the two are held against each other (aeb5c M1 4).

use super::*;
use crate::dev_flow_desk::{follows, NO_CALLS};
use crate::dev_flow_lookback::{Inbox, Letter, LOOKBACK_ID_PREFIX, SUBMIT};
use crate::dev_flow_split::{SplitAct, SplitCx, ITEM_DEFER, ITEM_UNDEFER, NEEDS_SET};
use crate::dev_flow_steps::{merge_state, writer_of_done};
use aib_store::flow::calls::CallKey;
use aib_store::flow::{DEFER, MARK_MERGED};
use aib_store::MessageDb;
use std::collections::{BTreeMap, BTreeSet};

const SEATS: [&str; 4] = [A, B, C, D];

/// An inbox with no letter in it.
struct Empty;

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

fn need(item: &str, needs: &str, active: bool, key: &str) -> Value {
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
    fn split(&self, msgs: &MessageDb, body: &Value) -> Said {
        let act = SplitAct::of(body).expect("reason: not_a_split_act");
        let tell = RefCell::new(Vec::new());
        let cx = SplitCx {
            on: true,
            opened: Ok(self.db.clone()),
            store: &self.store,
            msgs,
            window: &self.stand,
            keeper: None,
            tell: &tell,
        };
        let fresh = self.fresh_as(crate::dev_flow_split::id_prefix(act));
        let s = crate::dev_flow_split::page_answer(act, &cx, PAGE, BY, body, fresh);
        looked(&self.steps, None, body, s)
    }

    /// `seat`'s 回頭看單 on `task`.
    fn look_back(&self, seat: &str, task: &str, key: &str) -> Said {
        let body = sheet(task, key);
        let s = seat_answer(&self.cx(true), seat, &body, self.fresh_as(LOOKBACK_ID_PREFIX));
        looked(&self.steps, Some(seat), &body, s)
    }

    fn on(&self, seat: &str) -> Vec<CallKey> {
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

/// What a step did, for the count of what was walked.
const DID: [&str; 19] = [
    "claim", "done", "pass", "fail", "lookback", "refused", "replay", "assign", "unassign",
    "reviewer", "defer", "undefer", "needs", "needs_off", "rollback", "plugin", "restart",
    "moved_head", "put_back",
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

    /// A reviewer met another head than the done's: the done is handed in again first.
    fn met(&self, t: &str) -> bool {
        self.done_of(t).is_some_and(|(d, _, head)| {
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
                assert!(self.did("lookback", &s), "reason: called_to_a_lookback_not_taken");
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
        let gone = if on { Vec::new() } else { SEATS.map(str::to_owned).to_vec() };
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
                    let got = self.h.split(&self.msgs, &need(&p.item, &p.needs, false, &key));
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
                self.log.push(format!("not_ok {:?}", code(&got)));
            }
            _ => {
                let kept = self.h.steps.record_merged(&t).expect("merged");
                self.log.push(format!("merged {kept}"));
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
            all.map(|(id, _)| id.as_str()).filter(|id| !self.aside(id)).collect()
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
        let in_review = mine.iter().any(|m| {
            let cell = self.h.cell(m);
            let there = matches!(cell.as_deref(), Some(REVIEW | LOOKBACK));
            there && self.unit(m) != unit && !merge_state(&self.h.db, m, None).expect("lit").lit
        });
        if !(unmet || plan || in_review) {
            return Err(format!("{w} not called to claim {t}"));
        }
        let now = self.h.now(w);
        match now["waits"].as_str() {
            Some("needs") => Ok(()),
            Some("person") if now["why"].is_string() => Ok(()),
            Some("review") => {
                let called = |s: &&str| {
                    let on = self.h.on(s);
                    on.iter().any(|k| k.act == DO_REVIEW && mine.contains(&k.item.as_str()))
                };
                let one = SEATS.iter().any(|s| called(&s));
                one.then_some(()).ok_or(format!("{w} waits for a review nobody is called to"))
            }
            _ => Err(format!("{w} is told {now} with {t} to claim")),
        }
    }

    /// 做法 r5 §7 T6b: what is called can be handed in; what could be handed in is called, or
    /// what it waits for is somebody's.
    fn check(&self) -> Result<(), String> {
        let on: BTreeMap<&str, Vec<CallKey>> = SEATS.iter().map(|s| (*s, self.h.on(s))).collect();
        if self.off || self.rolling.is_some() {
            let none = on.values().all(Vec::is_empty);
            return none.then_some(()).ok_or(format!("called while nothing may be {on:?}"));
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
            if !matches!(cell.as_deref(), Some(REVIEW_PLAN | REVIEW)) || self.unseen(t) {
                continue;
            }
            let passed = merge_state(&self.h.db, t, None).expect("state").passed;
            for r in self.h.db.seats(t, Role::Review).expect("seats") {
                let again = cell.as_deref() == Some(REVIEW) && passed.contains(&r);
                if again || self.h.would_take(&r, t, TicketKind::Review).is_err() {
                    continue;
                }
                let called = on.get(r.as_str()).into_iter().flatten();
                if !called.into_iter().any(|k| k.act == DO_REVIEW && k.item == *t) {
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
            ok(self.h.split(&self.msgs, &need(&p.item, &p.needs, false, &key)));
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
            let writer = self.h.db.writer(&t).expect("writer").unwrap_or_else(|| A.to_owned());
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
            assert!(done && lit, "reason: {at}: {t} stays in {cell:?}, lit {lit}");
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
        assert_eq!(h.called(DO_CLAIM), [A], "reason: not_one_letter back={back}");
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
        ITEM_ADD, ITEM_EDIT, TICKET_FILE, ITEM_ASSIGN, ACCEPT, ITEM_MOVE, ITEM_SKIP, MERGE_BACK,
        RULEBOOK_EDIT, RULEBOOK_ASSIGN, SUBMIT, ITEM_DEFER, ITEM_UNDEFER, NEEDS_SET,
    ] {
        assert!(all.contains(a) && !none.contains(a), "reason: not_looked_after {a}");
    }
    let src = include_str!("../../seat_input.rs");
    assert!(
        src.contains("crate::dev_flow_desk::after_act("),
        "reason: acts_not_followed"
    );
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
    assert!(h.called(DO_CLAIM).is_empty(), "reason: told_of_what_is_gone");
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
    assert!(h.called(DO_CLAIM).iter().all(|s| s != A), "reason: called_to_unreviewed_work");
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
    let to_a: Vec<_> = h.letters(DO_CLAIM).into_iter().filter(|l| l.0 == A).collect();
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
    assert_eq!((&now["item"], &now["do"]), (&json!(y), &json!(DO_CLAIM)), "{now}");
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
    assert_eq!(h.cell(&item).as_deref(), Some(REVIEW), "precondition: not_moved");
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
    assert_eq!(now["why"], "assign_reviewers", "reason: waits_for_the_author {now}");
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
    assert_eq!(h.called(DO_REVIEW), [B, B], "reason: reviewer_not_called_again");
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
    assert_eq!(now["why"], "needs_empty", "reason: nothing_taken_as_walked {now}");
    ok(h.split(&msgs, &act(ITEM_UNDEFER, "u1")));
    assert_eq!(h.now(A)["item"], json!(x), "reason: not_called_back");
    ok(h.seat(A, &file(&x, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&x, "done", DONE_TEXT, "d2")));
    assert_eq!(h.now(A)["item"], Value::Null, "reason: begun_while_in_review");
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
