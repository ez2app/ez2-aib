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
        failed: None,
        running: true,
        ..tk::Ran::new(TEST, false)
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
        failed: None,
        unheard: Some("cut".to_owned()),
        ..tk::Ran::new(TEST, false)
    };
    let quick = tk::Ran::new("cargo test -p basket count", false);
    let item = handed_in(&h, vec![lost, quick]);
    let f = h.fields(&item, &h.done(&item));
    assert_eq!(f["test_runs"]["value"][0]["result"], "unheard");
    match pass(&h, &item, "v1") {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["code"], "no_test_record", "reason: unheard_passed");
            assert_eq!(v["unheard"], json!([TEST]), "reason: unheard_not_named");
            assert_eq!(v["too_long"], json!([TEST]), "reason: too_long_not_named");
        }
        other => panic!("reason: unheard_passed {:?}", code(&other)),
    }
    h.repo.ran(TEST, false);
    ok(h.seat(A, &file(&item, "done", "again", "d2")));
    ok(pass(&h, &item, "v2"));
}

// RUN4 (afb95 r3 L1) a run of no test at all is no green, and the ticket says so
#[test]
fn a_run_of_no_test_is_not_a_green_one() {
    let h = here();
    let none = tk::Ran {
        none_ran: true,
        ..tk::Ran::new("cargo test -p basket not_there", false)
    };
    let item = handed_in(&h, vec![none]);
    let f = h.fields(&item, &h.done(&item));
    assert_eq!(f["test_runs"]["value"][0]["result"], "none_ran");
    let said = pass(&h, &item, "v1");
    assert_eq!(code(&said).1, "no_test_record", "reason: none_ran_passed");
}

// RUN5 (18992, afb95 on 26759c2bf M1) a red test inside another program is a red test, and one
// inside a program AIB does not know is on the ticket
#[test]
fn a_red_test_inside_another_program_is_not_passed_on_anothers_green() {
    let h = here();
    let wrapped = "caffeinate -i cargo test -p b";
    let odd = "foo cargo test -p c";
    let runs = [(wrapped, true), (odd, true), (TEST, false)];
    let item = handed_in(&h, runs.map(|(c, red)| tk::Ran::new(c, red)).to_vec());
    match pass(&h, &item, "v1") {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["red"], json!([wrapped]), "reason: red_not_seen");
            assert_eq!(v["unclear"], json!([odd]), "reason: odd_not_seen");
        }
        other => panic!("reason: red_passed {:?}", code(&other)),
    }
}

// RUN6 (afb95 on 26759c2bf L3) commands that cannot be read: the done is not taken, its writer is
// told that running them again does not help, and the person sees it on the card
#[test]
fn a_done_whose_commands_are_not_read_says_so() {
    let h = here();
    let item = h.another("Crates", &[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    *h.repo.runs_unread.lock().expect("unread") = true;
    match h.seat(A, &file(&item, "done", DONE_TEXT, "d1")) {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["code"], "cannot_check");
            assert_eq!(v["fields"]["test_runs"], "runs_key_missing");
            let says = text(&v["says"]);
            assert!(says.contains("does not help"), "reason: run_again {says}");
        }
        other => panic!("reason: unread_taken {:?}", code(&other)),
    }
    let db = Ok(h.db.clone());
    let v = crate::dev_flow_timeline::timeline_answer(true, db, &h.store, &item, &HashMap::new());
    let v = ok(v);
    let lines = v["lines"].as_array().expect("reason: no_lines");
    let told = lines.iter().any(|l| l["why"] == "runs_not_read");
    assert!(told, "reason: not_on_the_card");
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
