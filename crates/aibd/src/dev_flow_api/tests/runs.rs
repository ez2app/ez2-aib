//! 2.1.5 (afb95 on 36c1f4131 L1): a test that went on in the background and has not ended, one
//! whose result was not heard, and the same work handed in again once its test is run.

use super::*;
use crate::dev_flow_tickets as tk;

const TEST: &str = "cargo test -p basket";

/// `B`'s pass on `item`.
fn pass(h: &Here, item: &str, key: &str) -> Said {
    h.seat(B, &file(item, "review", "fine", key))
}

/// A task `A` hands in after `runs` were heard.
fn handed_in(h: &Here, runs: Vec<tk::Ran>) -> String {
    let item = h.another("Crates", &[A], &[B]);
    *h.repo.runs.lock().expect("runs") = runs;
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    item
}

// RUN1 another test's green does not pass one that has not ended, and the refusal names it; run
// again in the foreground, the same work is handed in again and passed
#[test]
fn a_test_still_running_is_not_passed_on_anothers_green() {
    let h = here();
    let going = tk::Ran {
        command: TEST.to_owned(),
        failed: None,
        running: true,
        unheard: false,
    };
    let quick = tk::Ran::new("cargo test -p basket count", false);
    let item = handed_in(&h, vec![going, quick]);
    let f = h.fields(&item, &h.done(&item));
    assert_eq!(f["test_runs"]["value"][0]["result"], "running");
    match pass(&h, &item, "v1") {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["code"], "no_test_record", "reason: running_passed");
            assert_eq!(v["running"], json!([TEST]), "reason: running_not_named");
        }
        other => panic!("reason: running_passed {:?}", code(&other)),
    }
    h.repo.ran(TEST, false);
    ok(h.seat(A, &file(&item, "done", "again", "d2")));
    ok(pass(&h, &item, "v2"));
}

// RUN3 (afb95 r3 M1, 18992 r3 L1) nor does it pass one whose result was not heard
#[test]
fn a_test_whose_result_was_not_heard_is_not_passed_on_anothers_green() {
    let h = here();
    let lost = tk::Ran {
        command: TEST.to_owned(),
        failed: None,
        running: false,
        unheard: true,
    };
    let quick = tk::Ran::new("cargo test -p basket count", false);
    let item = handed_in(&h, vec![lost, quick]);
    let f = h.fields(&item, &h.done(&item));
    assert_eq!(f["test_runs"]["value"][0]["result"], "unheard");
    match pass(&h, &item, "v1") {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["code"], "no_test_record", "reason: unheard_passed");
            assert_eq!(v["unheard"], json!([TEST]), "reason: unheard_not_named");
        }
        other => panic!("reason: unheard_passed {:?}", code(&other)),
    }
    h.repo.ran(TEST, false);
    ok(h.seat(A, &file(&item, "done", "again", "d2")));
    ok(pass(&h, &item, "v2"));
}

// RUN2 the same work with no better test record is nothing new, and so is one that had a good one
#[test]
fn the_same_work_is_handed_in_again_only_for_a_test_record_it_had_not() {
    let h = here();
    let item = handed_in(&h, vec![tk::Ran::new(TEST, true)]);
    let again = |key: &str| h.seat(A, &file(&item, "done", "again", key));
    assert_eq!(code(&again("d2")).1, "nothing_new", "reason: still_red");
    h.repo.ran(TEST, false);
    ok(again("d3"));
    assert_eq!(code(&again("d4")).1, "nothing_new", "reason: good_already");
}
