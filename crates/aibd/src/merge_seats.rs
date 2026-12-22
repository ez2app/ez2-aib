//! A second-brain merge and the seats bound to the merged brains (設計「三塊一起運作」 item 9):
//! they go to the kept brain at their next open, and the merge's undo puts them back.
//!
//! - Nothing here changes a running seat. The switch waits in `seat_next` (`brain_next`) and
//!   [`crate::seat_next_apply`] writes it into the seat's record when the seat next starts. So
//!   does the way back, for a seat that has started on the kept brain meanwhile: the answers say
//!   "next open", never "switched".
//! - Undo touches a seat's brain only while it is still what the merge made it. A brain chosen
//!   for the seat since, or another merge's switch, stays and is listed.
//! - One brain may be merged into the next and the next again. A step says whose switch gave the
//!   seat the brain it had (`from`), so the undos put it back to the first one in either order:
//!   an earlier merge undone while a later one holds the seat is made good by the later's undo.
//! - One row holds a seat's waiting persona and brain, from two merges perhaps: each undo puts
//!   back its own field only ([`put_back`]), in one write that takes only the row it read.
//! - A bot seat (Claude Duet) has no program that starts again, so a switch would wait for ever;
//!   it is left as it is, and the preview says so.

use crate::merge_plan::StepState;
use aib_store::registry_archive::{MergeStep, SeatNext};
use aib_store::{MessageDb, SeatMeta, Store};
use serde_json::{json, Value};
use std::collections::HashSet;

/// The step that sets a seat's brain for its next open.
pub const OP: &str = "seat_next_brain";

const SWITCHED: &str = "seat.identity_switched";

/// The route key a seat's next open uses: the switch that waits, else its own.
pub fn next_route(row: Option<&SeatNext>, meta: &SeatMeta) -> Option<String> {
    row.and_then(|r| r.brain_next.clone())
        .or_else(|| meta.brain_route.clone())
        .filter(|r| !r.is_empty())
}

/// The seats whose next open would use one of `routes`: those that follow to the kept brain, and
/// the bot seats that do not. Errors: `store`.
pub fn on_routes(
    db: &MessageDb,
    metas: &[SeatMeta],
    routes: &HashSet<String>,
) -> Result<(Vec<String>, Vec<String>), &'static str> {
    let (mut follow, mut stay) = (Vec::new(), Vec::new());
    for m in metas {
        let row = db.seat_next(&m.seat_id).map_err(|_| "store")?;
        if next_route(row.as_ref(), m).is_some_and(|r| routes.contains(&r)) {
            if crate::bot::caps::is_bot(&m.provider) {
                stay.push(m.seat_id.clone());
            } else {
                follow.push(m.seat_id.clone());
            }
        }
    }
    Ok((follow, stay))
}

/// The brain a step's seat opened with next, before the step.
fn opened_with(before: &Value) -> Option<&str> {
    before["row"]["brain_next"]
        .as_str()
        .or_else(|| before["route"].as_str())
}

pub fn row_json(r: &SeatNext) -> Value {
    json!({
        "persona_next": r.persona_next,
        "brain_next": r.brain_next,
        "batch_id": r.batch_id,
        "at": r.at,
    })
}

fn kind_is(db: &MessageDb, batch_id: &str, kind: &str) -> bool {
    matches!(db.merge_batch(batch_id), Ok(Some(b)) if b.kind == kind)
}

/// Whether `row` holds the persona `batch_id` planned. A brain merge that set the other half
/// later put its own batch id on the row; the persona is then still this batch's.
pub fn persona_is_ours(db: &MessageDb, row: &SeatNext, batch_id: &str, planned: &str) -> bool {
    row.persona_next.as_deref() == Some(planned)
        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, "brain"))
}

/// Put the persona of `row` back to what the step's `before` row had there; the brain stays.
/// `false` = the row changed meanwhile, or the store did not take it.
pub fn persona_put_back(db: &MessageDb, row: &SeatNext, batch_id: &str, was: &Value) -> bool {
    let mut to = row.clone();
    to.persona_next = was["persona_next"].as_str().map(str::to_string);
    if row.batch_id == batch_id {
        take_mark(&mut to, was);
    }
    swap(db, row, to)
}

/// The batch and time of an earlier row, when there was one.
fn take_mark(to: &mut SeatNext, was: &Value) {
    if let (Some(b), Some(at)) = (was["batch_id"].as_str(), was["at"].as_i64()) {
        to.batch_id = b.to_string();
        to.at = at;
    }
}

fn swap(db: &MessageDb, was: &SeatNext, to: SeatNext) -> bool {
    let to = (to.persona_next.is_some() || to.brain_next.is_some()).then_some(to);
    matches!(db.seat_next_swap(&was.seat_id, Some(was), to), Ok(true))
}

/// Which half of a seat's record a switch changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Half {
    Persona,
    Brain,
}

/// The batch whose switch the seat's record last took for `half`, if any. Errors: `store`.
fn last_switch(store: &Store, seat: &str, half: Half) -> Result<Option<String>, &'static str> {
    let types = [SWITCHED.to_string()];
    let ev = store
        .events_where(0, i64::MAX, 50, Some(seat), Some(&types), true)
        .map_err(|_| "store")?;
    Ok(ev
        .iter()
        .rev()
        .find(|e| match half {
            Half::Persona => !e.payload["persona_to"].is_null(),
            Half::Brain => e.payload["brain_switched"] == true,
        })
        .and_then(|e| e.payload["batch_id"].as_str().map(str::to_string)))
}

/// Whether the seat has started with the persona a step of `batch_id` planned.
pub fn persona_taken(store: &Store, seat: &str, batch_id: &str, planned: &str) -> bool {
    matches!(store.seat_meta(seat), Ok(Some(m)) if m.persona_uid.as_deref() == Some(planned))
        && matches!(last_switch(store, seat, Half::Persona), Ok(Some(b)) if b == batch_id)
}

/// The most merges of one brain into the next that are followed.
const CHAIN_MAX: usize = 16;
/// The most merges looked through for the one that gave a brain.
const LOOK_BACK: u32 = 200;

/// A brain merge's step for one seat, as the journal has it.
struct Made {
    undone: bool,
    before: Value,
    kept: String,
}

fn made(db: &MessageDb, batch_id: &str, seat: &str) -> Option<Made> {
    let steps = db.merge_steps(batch_id).ok()?;
    let s = steps.into_iter().find(|s| s.op == OP && s.target == seat)?;
    let after: Value = serde_json::from_str(&s.planned_after_json).ok()?;
    Some(Made {
        undone: s.state == "undone",
        before: serde_json::from_str(&s.before_json).ok()?,
        kept: after["brain_next"].as_str()?.to_string(),
    })
}

fn from_of(before: &Value) -> Option<String> {
    before["from"].as_str().map(str::to_string)
}

/// The batch whose switch gave the seat `now`, the brain it opens with next: the waiting row's,
/// else the last its record took. One row and one event hold both halves under one batch id, so
/// for a persona merge's the newest brain merge that planned `now` is meant. Errors: `store`.
fn holder(
    db: &MessageDb,
    store: &Store,
    row: Option<&SeatNext>,
    seat: &str,
    now: &str,
) -> Result<Option<String>, &'static str> {
    let by = match row.filter(|r| r.brain_next.is_some()) {
        Some(r) => Some(r.batch_id.clone()),
        None => last_switch(store, seat, Half::Brain)?,
    };
    if !by.as_deref().is_some_and(|b| kind_is(db, b, "persona")) {
        return Ok(by);
    }
    let all = db.merge_batches(None, LOOK_BACK).map_err(|_| "store")?;
    Ok(all
        .into_iter()
        .filter(|b| b.kind == "brain")
        .map(|b| b.batch_id)
        .find(|b| made(db, b, seat).is_some_and(|m| !m.undone && m.kept == now)))
}

/// Follow `holder` to the merge its value is of: one already undone put back the value of the
/// merge before it (`from`). One whose undo was tried while a later merge held the seat is over
/// too, though its step is not marked: the later's undo went past it ([`first_before`]).
/// `None` = no merge that still stands.
fn standing(db: &MessageDb, holder: Option<String>, seat: &str) -> Option<String> {
    let mut at = holder;
    for _ in 0..CHAIN_MAX {
        let id = at?;
        let m = made(db, &id, seat)?;
        if !m.undone && !undo_tried(db, &id) {
            return Some(id);
        }
        at = from_of(&m.before);
    }
    None
}

/// A step's `before`: the seat's row, the brain in its record, and the merge that gave it the one
/// it opens with, if one did. Errors: `store`.
pub fn before(
    db: &MessageDb,
    store: &Store,
    row: Option<&SeatNext>,
    meta: &SeatMeta,
) -> Result<Value, &'static str> {
    let seat = meta.seat_id.as_str();
    let from = match next_route(row, meta) {
        Some(now) => standing(db, holder(db, store, row, seat, &now)?, seat)
            .filter(|b| made(db, b, seat).is_some_and(|m| m.kept == now)),
        None => None,
    };
    Ok(json!({"row": row.map(row_json), "route": meta.brain_route, "from": from}))
}

/// Whether an undo of a batch went through its steps (one cut midway waits for its first).
fn undo_tried(db: &MessageDb, batch_id: &str) -> bool {
    matches!(db.merge_batch(batch_id), Ok(Some(b)) if matches!(b.state.as_str(), "undone" | "partial_undo"))
        && matches!(db.merge_steps(batch_id), Ok(s) if crate::merge_cut::left(&s).is_none())
}

/// The state to put a seat back to: this step's `before`, or an earlier merge's when that one
/// was undone while this one held the seat.
fn first_before(db: &MessageDb, before: &Value, seat: &str) -> Value {
    let mut b = before.clone();
    for _ in 0..CHAIN_MAX {
        let earlier = from_of(&b).filter(|f| undo_tried(db, f));
        let Some(m) = earlier.and_then(|f| made(db, &f, seat)) else {
            break;
        };
        b = m.before;
    }
    b
}

/// Whether a later merge that stands took the seat on from `batch_id`: its undo puts it back.
fn taken_on(db: &MessageDb, holder: Option<String>, batch_id: &str, seat: &str) -> bool {
    let mut at = standing(db, holder, seat);
    for _ in 0..CHAIN_MAX {
        let Some(m) = at.and_then(|id| made(db, &id, seat)) else {
            return false;
        };
        at = from_of(&m.before);
        if at.as_deref() == Some(batch_id) {
            return true;
        }
    }
    false
}

/// What an undo did with one seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// The switch that waited is gone, or was never made: the seat keeps its brain.
    Back,
    /// The seat had started on the kept brain: it goes back at its next open.
    BackNextOpen,
    /// A later merge took the seat on: that one's undo puts it back.
    TakenOn,
    /// Another brain was chosen for the seat since: left alone.
    Changed,
    /// The store did not answer or did not take it: may be tried again.
    Failed,
}

/// Undo one [`OP`] step (never one already `undone`).
pub fn undo(
    db: &MessageDb,
    store: &Store,
    step: &MergeStep,
    state: StepState,
    before: &Value,
    after: &Value,
    at: i64,
) -> Undone {
    let seat = step.target.as_str();
    let (Ok(row), Ok(meta)) = (db.seat_next(seat), store.seat_meta(seat)) else {
        return Undone::Failed;
    };
    let Some(meta) = meta else {
        return Undone::Back;
    };
    let was = first_before(db, before, seat);
    let (Some(kept), Some(old)) = (after["brain_next"].as_str(), opened_with(&was)) else {
        return Undone::Changed;
    };
    let on = meta.brain_route.as_deref();
    // `old` waited for the seat then as well, or the seat is on it: nothing is to come
    let waited = !was["row"]["brain_next"].is_null() && on == was["route"].as_str();
    let done = if waited || on == Some(old) {
        Undone::Back
    } else {
        Undone::BackNextOpen
    };
    let Some(now) = next_route(row.as_ref(), &meta) else {
        return left_alone(state);
    };
    // put back already: by an undo ended before its mark, or by hand
    if now == old {
        return done;
    }
    let Ok(by) = holder(db, store, row.as_ref(), seat, &now) else {
        return Undone::Failed;
    };
    if taken_on(db, by.clone(), &step.batch_id, seat) {
        return Undone::TakenOn;
    }
    if now != kept || standing(db, by, seat).as_deref() != Some(step.batch_id.as_str()) {
        return left_alone(state);
    }
    let mut to = row.clone().unwrap_or(SeatNext {
        seat_id: seat.to_string(),
        persona_next: None,
        brain_next: None,
        batch_id: step.batch_id.clone(),
        at,
    });
    to.brain_next = (on != Some(old)).then(|| old.to_string());
    if to.persona_next.is_none() {
        to.batch_id.clone_from(&step.batch_id);
        to.at = at;
        if !was["row"]["brain_next"].is_null() {
            take_mark(&mut to, &was["row"]);
        }
    } else if !kind_is(db, &to.batch_id, "persona") {
        take_mark(&mut to, &before["row"]);
    }
    let to = (to.persona_next.is_some() || to.brain_next.is_some()).then_some(to);
    match db.seat_next_swap(seat, row.as_ref(), to) {
        Ok(true) => done,
        _ => Undone::Failed,
    }
}

/// A step left `pending` whose switch is nowhere was never made: nothing to list.
fn left_alone(state: StepState) -> Undone {
    if state == StepState::Pending {
        Undone::Back
    } else {
        Undone::Changed
    }
}

/// The entry an undo lists for [`Undone::Changed`].
pub fn changed_entry(seat: &str) -> Value {
    json!({
        "target": seat,
        "kind": "seat_brain_changed",
        "why": "這位的第二大腦合併後又改過，或另外排了別的換法",
    })
}

/// The entry an undo lists for [`Undone::TakenOn`].
pub fn taken_on_entry(seat: &str) -> Value {
    json!({
        "target": seat,
        "kind": "seat_in_later_merge",
        "why": "這位後來又跟著另一次合併換了，還原那一次時會一起換回原來的",
    })
}

/// The `seats` part of an answer: how many seats, and that it takes effect at their next open.
/// `code` is `switch_next_open` (run) or `back_next_open` (undo).
pub fn part(code: &'static str, count: usize) -> Value {
    json!({"code": code, "count": count})
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_store::registry_archive::MergeBatch;
    use aib_store::{NewEvent, Seat};

    struct T {
        _d: tempfile::TempDir,
        db: MessageDb,
        store: Store,
        n: std::cell::Cell<i64>,
    }

    /// Seat `s1` of `provider` on brain `two`.
    fn t(provider: &str) -> T {
        let d = tempfile::tempdir().unwrap();
        let db = MessageDb::open(&d.path().join("m.db")).unwrap();
        let store = Store::open(&d.path().join("aibd.sqlite")).unwrap();
        let at = "2026-12-23T00:00:00.000Z";
        store
            .create_seat_with_meta(
                Seat {
                    seat_id: "s1".into(),
                    name: "s1".into(),
                    state: "CREATED".into(),
                    revision: 1,
                    created_at: at.into(),
                    updated_at: at.into(),
                },
                SeatMeta {
                    seat_id: "s1".into(),
                    provider: provider.into(),
                    role: None,
                    cwd: "/w".into(),
                    model: None,
                    model_pinned: false,
                    resume_id: None,
                    project_uid: None,
                    persona_uid: Some("pppp01".into()),
                    brain_route: Some("two".into()),
                    updated_at: at.into(),
                    mode: Some("safe".into()),
                    axis_id: None,
                    cabin: None,
                },
                NewEvent {
                    event_id: "ev_c".into(),
                    aggregate_type: "seat".into(),
                    aggregate_id: "s1".into(),
                    sequence: 1,
                    event_type: "seat.created".into(),
                    correlation_id: None,
                    occurred_at: at.into(),
                    payload: json!({}),
                },
                None,
                201,
                json!({}),
            )
            .unwrap();
        let t = T {
            _d: d,
            db,
            store,
            n: std::cell::Cell::new(1),
        };
        t.batch("mb_b", "brain");
        t.batch("mb_p", "persona");
        t
    }

    impl T {
        fn batch(&self, id: &str, kind: &str) {
            self.db
                .merge_batch_begin(MergeBatch {
                    batch_id: id.into(),
                    kind: kind.into(),
                    by_key: "page:test".into(),
                    at: 1,
                    state: "run".into(),
                    plan_json: "{}".into(),
                    plan_sha: "0".repeat(64),
                    keep_until: None,
                })
                .unwrap();
        }
        fn meta(&self) -> SeatMeta {
            self.store.seat_meta("s1").unwrap().unwrap()
        }
        fn row(&self) -> Option<SeatNext> {
            self.db.seat_next("s1").unwrap()
        }
        /// persona / brain waiting now
        fn waits(&self) -> (Option<String>, Option<String>) {
            self.row()
                .map_or((None, None), |r| (r.persona_next, r.brain_next))
        }
        /// The merge's step for the seat: two → one.
        fn merge(&self) -> Value {
            let row = self.row();
            let b = before(&self.db, &self.store, row.as_ref(), &self.meta()).unwrap();
            self.db
                .merge_step_pending(MergeStep {
                    batch_id: "mb_b".into(),
                    seq: 0,
                    op: OP.into(),
                    target: "s1".into(),
                    before_json: b.to_string(),
                    planned_after_json: json!({"brain_next": "one"}).to_string(),
                    state: "pending".into(),
                })
                .unwrap();
            self.db
                .seat_next_set("s1", None, Some("one"), "mb_b", 5)
                .unwrap();
            b
        }
        fn start(&self) {
            let n = self.n.get() + 1;
            self.n.set(n);
            crate::seat_next_apply::apply_next(
                &self.db,
                &self.store,
                "s1",
                &format!("ev_{n}"),
                "2026-12-23T01:00:00.000Z",
            )
            .unwrap();
        }
        fn undo(&self, state: StepState, before: &Value) -> Undone {
            let step = MergeStep {
                batch_id: "mb_b".into(),
                seq: 1,
                op: OP.into(),
                target: "s1".into(),
                before_json: String::new(),
                planned_after_json: String::new(),
                state: String::new(),
            };
            undo(
                &self.db,
                &self.store,
                &step,
                state,
                before,
                &json!({"brain_next": "one"}),
                9,
            )
        }
        fn persona_back(&self, was: &Value) -> bool {
            let r = self.row().unwrap();
            persona_is_ours(&self.db, &r, "mb_p", "pppp02")
                && persona_put_back(&self.db, &r, "mb_p", was)
        }
    }

    fn two() -> HashSet<String> {
        HashSet::from(["two".to_string()])
    }

    #[test]
    fn a_seat_follows_by_what_it_opens_with_next_and_a_bot_seat_is_named_apart() {
        let x = t("claude");
        let on = |r: &HashSet<String>| on_routes(&x.db, &[x.meta()], r).unwrap();
        assert_eq!(on(&two()), (vec!["s1".into()], vec![]));
        // already waiting for another brain: `two` is not its brain any more
        x.db.seat_next_set("s1", None, Some("nine"), "mb_x", 1)
            .unwrap();
        assert_eq!(on(&two()), (vec![], vec![]), "reason: by_the_record_only");
        let nine = HashSet::from(["nine".to_string()]);
        assert_eq!(on(&nine).0, vec!["s1"], "reason: waiting_brain_unseen");
        let x = t("codexbot");
        assert_eq!(
            on_routes(&x.db, &[x.meta()], &two()).unwrap(),
            (vec![], vec!["s1".into()]),
            "reason: bot_seat_waits_for_ever"
        );
    }

    #[test]
    fn undone_before_the_seat_started_again_nothing_waits_and_it_keeps_its_brain() {
        for state in [StepState::Done, StepState::Pending] {
            let x = t("claude");
            let was = x.merge();
            assert_eq!(x.meta().brain_route.as_deref(), Some("two"));
            assert_eq!(x.undo(state, &was), Undone::Back);
            assert_eq!(x.row(), None, "reason: switch_left_waiting");
        }
    }

    #[test]
    fn undone_after_the_seat_started_on_the_kept_brain_it_goes_back_at_its_next_open() {
        let x = t("claude");
        let was = x.merge();
        x.start();
        assert_eq!(x.meta().brain_route.as_deref(), Some("one"));
        assert_eq!(
            x.undo(StepState::Done, &was),
            Undone::BackNextOpen,
            "reason: said_back_already"
        );
        // the running seat is not changed under it
        assert_eq!(x.meta().brain_route.as_deref(), Some("one"));
        assert_eq!(x.waits(), (None, Some("two".into())));
        x.start();
        assert_eq!(x.meta().brain_route.as_deref(), Some("two"));
    }

    #[test]
    fn a_brain_chosen_since_is_never_written_over() {
        // waiting for one chosen by hand (no merge batch of that id), even the same one
        for b in ["nine", "one"] {
            let x = t("claude");
            let was = x.merge();
            x.db.seat_next_set("s1", None, Some(b), "by_hand", 7)
                .unwrap();
            assert_eq!(
                x.undo(StepState::Done, &was),
                Undone::Changed,
                "reason: choice_written_over"
            );
            assert_eq!(x.waits().1.as_deref(), Some(b));
        }
        // on one chosen by hand after the merge's switch
        for b in ["nine", "one"] {
            let x = t("claude");
            let was = x.merge();
            x.start();
            x.db.seat_next_set("s1", None, Some(b), "by_hand", 7)
                .unwrap();
            x.start();
            assert_eq!(
                x.undo(StepState::Done, &was),
                Undone::Changed,
                "reason: choice_written_over"
            );
            assert_eq!(x.row(), None, "reason: choice_written_over");
        }
        // a step cut before its mark whose switch is nowhere was never made: not listed
        let x = t("claude");
        let was = before(&x.db, &x.store, None, &x.meta()).unwrap();
        assert_eq!(x.undo(StepState::Pending, &was), Undone::Back);
        // and one that a restart applied before the undo goes back too
        let was = x.merge();
        x.start();
        assert_eq!(x.undo(StepState::Pending, &was), Undone::BackNextOpen);
    }

    #[test]
    fn a_persona_merge_and_a_brain_merge_on_one_seat_are_undone_apart() {
        let persona = |x: &T| {
            let was = x.row().as_ref().map(row_json).unwrap_or(Value::Null);
            x.db.seat_next_set("s1", Some("pppp02"), None, "mb_p", 4)
                .unwrap();
            was
        };
        // persona first, then brain; undone in either order
        for brain_first in [true, false] {
            let x = t("claude");
            let p = persona(&x);
            let b = x.merge();
            if brain_first {
                assert_eq!(x.undo(StepState::Done, &b), Undone::Back);
                assert_eq!(x.waits(), (Some("pppp02".into()), None));
                assert_eq!(x.row().unwrap().batch_id, "mb_p");
                assert!(x.persona_back(&p));
            } else {
                assert!(x.persona_back(&p), "reason: persona_undo_blocked");
                assert_eq!(x.waits(), (None, Some("one".into())));
                assert_eq!(x.undo(StepState::Done, &b), Undone::Back);
            }
            assert_eq!(x.row(), None, "reason: undone_switch_came_back");
        }
        // brain first, then persona
        for brain_first in [true, false] {
            let x = t("claude");
            let b = x.merge();
            let p = persona(&x);
            if brain_first {
                assert_eq!(x.undo(StepState::Done, &b), Undone::Back);
                assert_eq!(x.waits(), (Some("pppp02".into()), None));
                assert!(x.persona_back(&p));
            } else {
                assert!(x.persona_back(&p));
                assert_eq!(x.waits(), (None, Some("one".into())));
                assert_eq!(x.undo(StepState::Done, &b), Undone::Back);
            }
            assert_eq!(x.row(), None, "reason: undone_switch_came_back");
        }
        // both taken at one start (the event names the persona's batch): the brain goes back
        let x = t("claude");
        let b = x.merge();
        persona(&x);
        x.start();
        assert!(persona_taken(&x.store, "s1", "mb_p", "pppp02"));
        assert!(!persona_taken(&x.store, "s1", "mb_b", "pppp02"));
        assert_eq!(x.undo(StepState::Done, &b), Undone::BackNextOpen);
        // and a persona that waits is not lost by it
        let x = t("claude");
        let b = x.merge();
        x.start();
        persona(&x);
        assert_eq!(x.undo(StepState::Done, &b), Undone::BackNextOpen);
        assert_eq!(x.waits(), (Some("pppp02".into()), Some("two".into())));
    }

    /// Undo a whole batch of one step as `merge_acts` does, its marks with it.
    fn undo_batch(x: &T, id: &str) -> Undone {
        assert!(x.db.merge_batch_state(id, "undoing").unwrap());
        let s = x.db.merge_steps(id).unwrap().remove(0);
        let json = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        let (was, then) = (json(&s.before_json), json(&s.planned_after_json));
        let did = undo(&x.db, &x.store, &s, StepState::Done, &was, &then, 9);
        let back = matches!(did, Undone::Back | Undone::BackNextOpen);
        if back {
            assert!(x.db.merge_step_state(id, s.seq, "undone").unwrap());
        }
        let end = if back { "undone" } else { "partial_undo" };
        assert!(x.db.merge_batch_state(id, end).unwrap());
        did
    }

    /// Every order of `n` things.
    fn orders(n: usize) -> Vec<Vec<usize>> {
        let mut out = vec![vec![]];
        for i in 0..n {
            out = out
                .iter()
                .flat_map(|o| {
                    (0..=o.len()).map(move |at| {
                        let mut o = o.clone();
                        o.insert(at, i);
                        o
                    })
                })
                .collect();
        }
        out
    }

    /// Merges one into the next, undone in every order, the seat started again or not after each
    /// of them: it ends on the brain it had first, and nobody is told a person changed it.
    #[test]
    fn merges_one_into_the_next_undone_in_any_order_put_the_seat_back_on_its_first_brain() {
        let mut wrong = Vec::new();
        for n in [2, 3, 4] {
            for order in orders(n) {
                // a bit for each merge, then for each undo but the last; of four, all or none
                let all = 1_u32 << (2 * n - 1);
                for starts in (0..all).filter(|s| n < 4 || *s == 0 || *s == all - 1) {
                    let x = t("claude");
                    let start = |i: usize| {
                        if starts >> i & 1 == 1 {
                            x.start();
                        }
                    };
                    for i in 0..n {
                        let (id, to) = (format!("mb_c{i}"), format!("k{i}"));
                        x.batch(&id, "brain");
                        let was = before(&x.db, &x.store, x.row().as_ref(), &x.meta()).unwrap();
                        x.db.merge_step_pending(MergeStep {
                            batch_id: id.clone(),
                            seq: 0,
                            op: OP.into(),
                            target: "s1".into(),
                            before_json: was.to_string(),
                            planned_after_json: json!({"brain_next": to}).to_string(),
                            state: "pending".into(),
                        })
                        .unwrap();
                        x.db.seat_next_set("s1", None, Some(&to), &id, 5).unwrap();
                        assert!(x.db.merge_step_state(&id, 0, "done").unwrap());
                        assert!(x.db.merge_batch_state(&id, "done").unwrap());
                        start(i);
                    }
                    let mut said = Vec::new();
                    for (i, b) in order.iter().enumerate() {
                        said.push(undo_batch(&x, &format!("mb_c{b}")));
                        start(n + i);
                    }
                    x.start();
                    let on = x.meta().brain_route.unwrap();
                    if on != "two" || said.contains(&Undone::Changed) {
                        wrong.push(format!("{order:?} {starts:b} on {on} {said:?}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "reason: left_between {wrong:#?}");
    }

    #[test]
    fn the_row_is_changed_only_when_it_is_still_the_one_read() {
        let x = t("claude");
        x.merge();
        let read = x.row().unwrap();
        x.db.seat_next_set("s1", None, Some("nine"), "by_hand", 7)
            .unwrap();
        assert!(
            !persona_put_back(&x.db, &read, "mb_p", &Value::Null),
            "reason: raced_row_written_over"
        );
        assert_eq!(x.waits().1.as_deref(), Some("nine"));
    }

    #[test]
    fn an_undo_ended_before_its_mark_is_done_again_and_says_the_same() {
        let x = t("claude");
        let was = x.merge();
        x.start();
        for _ in 0..2 {
            assert_eq!(
                x.undo(StepState::Done, &was),
                Undone::BackNextOpen,
                "reason: says_a_person_changed_it"
            );
            assert_eq!(x.waits(), (None, Some("two".into())));
        }
    }
}
