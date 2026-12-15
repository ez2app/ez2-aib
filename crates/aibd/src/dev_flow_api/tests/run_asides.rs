//! FLOW 2.1.5 這一條不算 (做法 打錯的測試指令由人放行 r3 §8): one red run of a test command the
//! person sets aside, and from when a writer's runs are counted.

use super::testers::HEAD_3;
use super::*;
use crate::dev_flow_custom::is_page_act;
use crate::dev_flow_read::TASK_READ;
use crate::dev_flow_run_aside::{answer, PUT_ASIDE};
use crate::dev_flow_tickets as tk;

const GOOD: &str = "cargo test -p basket";
const PLUM: &str = "cargo test -p plum";
const TYPO: &str = "cargo test -p baskett";
const WHY: &str = "a typo, there is no baskett";
const SECOND: &str = "2026-12-11T10:00:00.000Z";
const THIRD: &str = "2026-12-11T11:00:00.000Z";
const FOURTH: &str = "2026-12-11T12:00:00.000Z";
const FIFTH: &str = "2026-12-11T13:00:00.000Z";
const SIXTH: &str = "2026-12-11T14:00:00.000Z";

/// The run `run` of `command`, as a record with its beginning and its key is read.
fn run(command: &str, run: &str, failed: bool) -> tk::Ran {
    tk::Ran {
        same: Some(format!("k:{command}")),
        run: Some(run.to_owned()),
        ..tk::Ran::new(command, failed)
    }
}

fn ran(h: &Here, runs: Vec<tk::Ran>) {
    *h.repo.runs.lock().expect("runs") = runs;
}

/// A task `A` hands in after `runs` were heard.
fn handed_in(h: &Here, runs: Vec<tk::Ran>) -> String {
    let item = h.another("Crates", &[A], &[B]);
    ran(h, runs);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    item
}

/// `B`'s pass on `item`: the code it is refused with, empty when taken.
fn pass(h: &Here, item: &str, key: &str) -> String {
    code(&h.seat(B, &file(item, "review", "fine", key))).1
}

fn body(item: &str, run: &str, key: &str) -> Value {
    json!({ "type": PUT_ASIDE, "item": item, "run": run, "why": WHY, "idem_key": key })
}

fn act(h: &Here, b: &Value) -> Said {
    answer(&h.db, &h.store, Some(&h.steps), PAGE, b, AT)
}

fn press(h: &Here, item: &str, run: &str, key: &str) -> Said {
    act(h, &body(item, run, key))
}

// RAU1 one red for good is not counted once the person says so: the review sent again passes, the
// done not handed in again, and the review names what it went by; the red one stays on the ticket
// for the page and the reviewer, with the person's why
#[test]
fn a_mistyped_command_set_aside_does_not_stop_the_review() {
    let h = here();
    let item = handed_in(&h, vec![run(TYPO, "r1", true), run(GOOD, "r2", false)]);
    assert_eq!(pass(&h, &item, "v1"), "no_test_record", "precondition");
    let said = ok(press(&h, &item, "r1", "a1"));
    assert_eq!(said["aside"]["command"], TYPO);
    assert_eq!(said["aside"]["result"], "red");
    let done = h.fields(&item, &h.done(&item));
    assert_eq!(done["test_runs"]["value"][0]["result"], "red");
    assert_eq!(done["test_runs"]["value"][0]["run"], "r1");
    assert_eq!(h.read(&item)["runs_aside"][0]["why"], WHY, "reason: page");
    let read = ok(h.seat(B, &json!({ "type": TASK_READ, "item": item })));
    assert_eq!(read["runs_aside"][0]["why"], WHY, "reason: reviewer");
    assert!(text(&read["runs_aside_says"]).contains("did not pass"));
    let v = ok(h.seat(B, &file(&item, "review", "fine", "v2")));
    let fields = h.fields(&item, &text(&v["ticket"]["id"]));
    let rows = h.db.run_asides(&item).expect("read");
    assert_eq!(fields["runs_aside"]["value"], json!([rows[0].id]));
    // (R32) the event has the item only
    let events = h.store.events_after(0, 10_000).expect("events");
    let told = |e: &&aib_store::StoredEvent| e.event_type == "dev_flow.run.aside";
    let told = events.iter().find(told).expect("reason: page_not_told");
    assert_eq!(told.payload["item"], item);
    let all = told.payload.to_string();
    assert!(!all.contains(WHY) && !all.contains(TYPO), "reason: {all}");
}

// RAU2 set aside is not passed: with no other test green the review is refused as before, and an
// earlier green of the same command does not stand for it
#[test]
fn set_aside_is_not_green() {
    let h = here();
    let runs = vec![run(GOOD, "r1", false), run(GOOD, "r2", true)];
    let item = handed_in(&h, runs);
    ok(press(&h, &item, "r2", "a1"));
    let said = pass(&h, &item, "v1");
    assert_eq!(said, "no_test_record", "reason: earlier_green_counted");
}

// RAU3 it is of one run: the same command red again is counted again
#[test]
fn the_same_command_run_again_is_counted_again() {
    let h = here();
    let item = handed_in(&h, vec![run(TYPO, "r1", true), run(GOOD, "r2", false)]);
    ok(press(&h, &item, "r1", "a1"));
    let since = run(TYPO, "r3", true);
    h.repo.runs.lock().expect("runs").push(since);
    h.repo.own_at(A, HEAD_3);
    ok(h.seat(A, &file(&item, "done", "again", "d2")));
    let said = pass(&h, &item, "v1");
    assert_eq!(said, "no_test_record", "reason: the_command_set_aside");
    ok(press(&h, &item, "r3", "a2"));
    assert_eq!(pass(&h, &item, "v2"), "");
}

// RAU4 only the person, and only the last run of a command of this task that is red or was not
// heard; said once
#[test]
fn only_a_short_last_run_of_the_task_is_set_aside() {
    let h = here();
    let going = tk::Ran {
        failed: None,
        running: true,
        ..run("cargo test -p plum", "r4", false)
    };
    let lost = tk::Ran {
        failed: None,
        unheard: Some("cut".to_owned()),
        ..run("cargo test -p fig", "r5", false)
    };
    let runs = vec![
        run(TYPO, "r1", true),
        run(TYPO, "r2", true),
        run(GOOD, "r3", false),
        going,
        lost,
    ];
    let item = handed_in(&h, runs);
    for (of, want) in [
        ("r0", "run_missing"),
        ("r1", "run_again_since"),
        ("r3", "run_not_short"),
        ("r4", "run_not_short"),
    ] {
        let said = code(&press(&h, &item, of, &format!("a-{of}"))).1;
        assert_eq!(said, want, "reason: another_answer {of}");
    }
    let b = body(&item, "r2", "b1");
    assert!(is_page_act(&b), "reason: a_seat_may");
    ok(act(&h, &b));
    ok(act(&h, &b));
    assert_eq!(code(&press(&h, &item, "r2", "b2")).1, "run_set_aside");
    ok(press(&h, &item, "r5", "b3"));
    let rows = h.db.run_asides(&item).expect("read").len();
    assert_eq!(rows, 2, "reason: kept_twice");
    let mut none = body(&item, "r2", "b4");
    none["why"] = json!("");
    assert_eq!(code(&act(&h, &none)).1, "why", "reason: no_why");
    let mut more = body(&item, "r2", "b5");
    more["all"] = json!(true);
    assert_eq!(code(&act(&h, &more)).1, "unknown_field");
    *h.repo.runs_unread.lock().expect("unread") = true;
    let unread = code(&press(&h, &item, "r2", "b6")).1;
    assert_eq!(unread, "cannot_check", "reason: unread_set_aside");
}

// RAU5 a done short still is handed in again once a command ran since, so that the person sees the
// run to set aside; with none since it is nothing new
#[test]
fn a_short_done_is_handed_in_again_for_a_run_since() {
    let h = here();
    let old = tk::Ran::new(TYPO, true);
    let item = handed_in(&h, vec![old, run(GOOD, "r1", false)]);
    let again = |key: &str| code(&h.seat(A, &file(&item, "done", "again", key))).1;
    assert_eq!(again("d2"), "nothing_new", "precondition");
    ran(&h, vec![run(GOOD, "r1", false), run(TYPO, "r2", true)]);
    assert_eq!(again("d3"), "", "reason: never_on_a_done");
    assert_eq!(again("d4"), "nothing_new", "reason: again_for_nothing");
    ok(press(&h, &item, "r2", "a1"));
    assert_eq!(again("d5"), "nothing_new", "reason: called_for_nothing");
    assert_eq!(pass(&h, &item, "v1"), "");
}

/// `seat`'s ticket at `at`.
fn file_at(h: &Here, seat: &str, b: &Value, at: &str) {
    let mut f = h.fresh_as(TICKET_ID_PREFIX);
    f.now = at.to_owned();
    let b = &h.naming(b);
    let s = seat_answer(&h.cx(true), seat, b, f);
    ok(looked(&h.steps, Some(seat), b, s));
}

/// From when the runs of the done filed by `b` at `at` were asked for.
fn counted_from(h: &Here, b: &Value, at: &str) -> String {
    h.repo.runs_of.lock().expect("runs of").clear();
    file_at(h, A, b, at);
    let asked = h.repo.runs_of.lock().expect("runs of").clone();
    let first = asked.into_iter().next();
    first.expect("reason: not_asked").1
}

// RAU6 (afb95 on 7ce3fe60a L1) a claim filed again hides no run before it; sent back by its review,
// the task's runs begin where the done it is about was filed: the reviewer saw those on it, and
// nobody saw one that ran since (18992 on 71c7e47d8 L1)
#[test]
fn a_claim_filed_again_hides_no_red_run() {
    let h = here();
    let item = h.another("Crates", &[A], &[B]);
    h.repo.ran(GOOD, false);
    file_at(&h, A, &file(&item, "claim", "mine", "c1"), AT);
    file_at(&h, A, &file(&item, "claim", "mine still", "c2"), SECOND);
    let from = counted_from(&h, &file(&item, "done", DONE_TEXT, "d1"), THIRD);
    assert_eq!(from, AT, "reason: washed");
    file_at(&h, B, &fail(&item, "v1"), FOURTH);
    h.repo.own_at(A, HEAD_3);
    let from = counted_from(&h, &file(&item, "done", "again", "d2"), FIFTH);
    assert_eq!(from, THIRD, "reason: not_from_the_done_sent_back");
}

/// A task `A` claims, and hands in at `THIRD` with `GOOD` going on since `SECOND` beside `runs`;
/// `B` sends it back.
fn sent_back_with_one_going(h: &Here, runs: &[tk::Ran]) -> (String, String) {
    let item = h.another("Crates", &[A], &[B]);
    file_at(h, A, &file(&item, "claim", "mine", "c1"), AT);
    let of = format!("{SECOND}/k");
    let going = tk::Ran {
        failed: None,
        running: true,
        ..run(GOOD, &of, false)
    };
    let mut all = vec![going];
    all.extend_from_slice(runs);
    ran(h, all);
    file_at(h, A, &file(&item, "done", DONE_TEXT, "d1"), THIRD);
    file_at(h, B, &fail(&item, "v1"), FOURTH);
    h.repo.own_at(A, HEAD_3);
    (item, of)
}

// RAU7 (afb95 on f23660334 L1) a test still going as the done was handed in, red later: sent back
// for something else, the next done has it, for its end is on no ticket; the person may set it
// aside, and the same command run again since counts in its place
#[test]
fn a_run_that_went_on_as_it_was_handed_in_counts_on_the_next() {
    let h = here();
    let (item, of) = sent_back_with_one_going(&h, &[]);
    let since = run(PLUM, &format!("{FOURTH}/p"), false);
    ran(&h, vec![run(GOOD, &of, true), since]);
    let from = counted_from(&h, &file(&item, "done", "again", "d2"), FIFTH);
    assert_eq!(from, THIRD, "reason: the_begin_moved");
    let said = pass(&h, &item, "v2");
    assert_eq!(said, "no_test_record", "reason: its_red_is_on_no_ticket");
    ok(press(&h, &item, &of, "a1"));
    assert_eq!(pass(&h, &item, "v3"), "", "reason: set_aside_and_counted");

    let h = here();
    let (item, of) = sent_back_with_one_going(&h, &[]);
    let again = run(GOOD, &format!("{FOURTH}/k"), false);
    ran(&h, vec![run(GOOD, &of, true), again]);
    file_at(&h, A, &file(&item, "done", "again", "d2"), FIFTH);
    assert_eq!(pass(&h, &item, "v2"), "", "reason: not_its_last_run");
}

// RAU8 (afb95 on b3f151afa6 M1) sent back, the work changed and no test run since: neither the one
// that went on and ended green, nor another green from before, says anything of it
#[test]
fn what_was_green_before_it_was_sent_back_passes_nothing() {
    let h = here();
    let before = run(PLUM, &format!("{SECOND}/p"), false);
    let (item, of) = sent_back_with_one_going(&h, std::slice::from_ref(&before));
    // its beginning stays on record beside its end
    let begun = tk::Ran {
        failed: None,
        running: true,
        ..run(GOOD, &of, false)
    };
    let old = vec![begun, run(GOOD, &of, false), before];
    ran(&h, old.clone());
    file_at(&h, A, &file(&item, "done", "again", "d2"), FIFTH);
    assert_eq!(pass(&h, &item, "v2"), "no_test_record", "reason: old_green");
    // one since then does
    let since = run(PLUM, &format!("{FOURTH}/p"), false);
    ran(&h, [old, vec![since]].concat());
    file_at(&h, A, &file(&item, "done", "once more", "d3"), SIXTH);
    assert_eq!(pass(&h, &item, "v3"), "", "reason: never_passes");
}
