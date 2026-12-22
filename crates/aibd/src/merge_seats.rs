//! A second-brain merge and the seats bound to the merged brains (設計「三塊一起運作」 item 9):
//! they go to the kept brain at their next open, and the merge's undo puts them back.
//!
//! - Nothing here changes a running seat. The switch waits in `seat_next` (`brain_next`) and
//!   [`crate::seat_next_apply`] writes it into the seat's record when the seat next starts. So
//!   does the way back, for a seat that has started on the kept brain meanwhile: the answers say
//!   "next open", never "switched".
//! - Undo touches a seat's brain only while it is still what the merge made it. A brain chosen
//!   for the seat since, or another merge's switch, stays and is listed.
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

/// A step's `before`: the seat's row, and the brain in its record.
pub fn before(row: Option<&SeatNext>, meta: &SeatMeta) -> Value {
    json!({"row": row.map(row_json), "route": meta.brain_route})
}

pub fn row_json(r: &SeatNext) -> Value {
    json!({
        "persona_next": r.persona_next,
        "brain_next": r.brain_next,
        "batch_id": r.batch_id,
        "at": r.at,
    })
}

/// Which half of a seat's row a merge set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Persona,
    Brain,
}

/// Whether `row` holds what `batch_id` planned for `half`. A later merge of the other kind that
/// set the other half put its own batch id on the row; the value is then still this batch's.
pub fn is_ours(db: &MessageDb, row: &SeatNext, half: Half, batch_id: &str, planned: &str) -> bool {
    let (now, other_kind) = match half {
        Half::Persona => (&row.persona_next, "brain"),
        Half::Brain => (&row.brain_next, "persona"),
    };
    now.as_deref() == Some(planned)
        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, other_kind))
}

fn kind_is(db: &MessageDb, batch_id: &str, kind: &str) -> bool {
    matches!(db.merge_batch(batch_id), Ok(Some(b)) if b.kind == kind)
}

/// Put `half` of `row` back to what the step's `before` row had there; the other half stays.
/// `false` = the row changed meanwhile, or the store did not take it.
pub fn put_back(db: &MessageDb, row: &SeatNext, half: Half, batch_id: &str, was: &Value) -> bool {
    let mut to = row.clone();
    match half {
        Half::Persona => to.persona_next = was["persona_next"].as_str().map(str::to_string),
        Half::Brain => to.brain_next = was["brain_next"].as_str().map(str::to_string),
    }
    if let (true, Some(b), Some(at)) = (
        row.batch_id == batch_id,
        was["batch_id"].as_str(),
        was["at"].as_i64(),
    ) {
        to.batch_id = b.to_string();
        to.at = at;
    }
    let to = (to.persona_next.is_some() || to.brain_next.is_some()).then_some(to);
    matches!(db.seat_next_swap(&row.seat_id, Some(row), to), Ok(true))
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

/// What an undo did with one seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// The switch that waited is gone, or was never made: the seat keeps its brain.
    Back,
    /// The seat had started on the kept brain: it goes back at its next open.
    BackNextOpen,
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
    let (seat, was) = (step.target.as_str(), &before["row"]);
    let Some(kept) = after["brain_next"].as_str() else {
        return Undone::Changed;
    };
    let (Ok(row), Ok(meta)) = (db.seat_next(seat), store.seat_meta(seat)) else {
        return Undone::Failed;
    };
    if let Some(r) = row.as_ref().filter(|r| r.brain_next.is_some()) {
        if !is_ours(db, r, Half::Brain, &step.batch_id, kept) {
            return left_alone(state);
        }
        return if put_back(db, r, Half::Brain, &step.batch_id, was) {
            Undone::Back
        } else {
            Undone::Failed
        };
    }
    let Some(old) = was["brain_next"]
        .as_str()
        .or_else(|| before["route"].as_str())
    else {
        return Undone::Changed;
    };
    let Some(meta) = meta else {
        return Undone::Back;
    };
    if meta.brain_route.as_deref() == Some(old) {
        return Undone::Back;
    }
    if meta.brain_route.as_deref() != Some(kept) {
        return left_alone(state);
    }
    // the record names the kept brain: from this merge, or chosen by a person since?
    match last_switch(store, seat, Half::Brain) {
        Err(_) => return Undone::Failed,
        Ok(Some(b)) if b == step.batch_id || kind_is(db, &b, "persona") => {}
        Ok(_) => return left_alone(state),
    }
    let mut to = row.clone().unwrap_or(SeatNext {
        seat_id: seat.to_string(),
        persona_next: None,
        brain_next: None,
        batch_id: step.batch_id.clone(),
        at,
    });
    to.brain_next = Some(old.to_string());
    match db.seat_next_swap(seat, row.as_ref(), Some(to)) {
        Ok(true) => Undone::BackNextOpen,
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
            let b = before(self.row().as_ref(), &self.meta());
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
            is_ours(&self.db, &r, Half::Persona, "mb_p", "pppp02")
                && put_back(&self.db, &r, Half::Persona, "mb_p", was)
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
        let was = before(None, &x.meta());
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

    #[test]
    fn the_row_is_changed_only_when_it_is_still_the_one_read() {
        let x = t("claude");
        x.merge();
        let read = x.row().unwrap();
        x.db.seat_next_set("s1", None, Some("nine"), "by_hand", 7)
            .unwrap();
        assert!(
            !put_back(&x.db, &read, Half::Brain, "mb_b", &Value::Null),
            "reason: raced_row_written_over"
        );
        assert_eq!(x.waits().1.as_deref(), Some("nine"));
    }
}
