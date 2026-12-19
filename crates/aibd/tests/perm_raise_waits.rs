#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, the ways a raise comes to nothing or ends early (DESIGN-perm-four-18992-1219-r4 §一
//! 5, 7, 9): taken back or aibd closed while it waits, it never takes effect later and the held
//! letter goes in; lowered to the middle meanwhile, the next aibd goes on at the middle; one for
//! good stays over an aibd restart with no row left open and can still be taken back; its time
//! over while the person has the seat stopped, it is written low and not started.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, open_raise, raise, rows, starts, texts,
    until, until_mode, until_raise, Owner,
};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// In a turn that does not end by itself. Said twice: the end of the turn before may be read
/// after the first.
async fn in_a_turn(d: &Daemon, page: &str, seat: &str, cwd: &Path) {
    held_open(d, page, seat, cwd).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    held_open(d, page, seat, cwd).await;
}

async fn held_open(d: &Daemon, page: &str, seat: &str, cwd: &Path) {
    let n = texts(cwd).len();
    for _ in 0..200 {
        let r = d.act(Some(page), seat, "hold").await;
        if r.code == 200 {
            until("not_in_a_turn", || texts(cwd).len() > n).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: seat_takes_no_words");
}

/// Typed by the person; a letter let go at the same moment may be going in first.
async fn typed(d: &Daemon, page: &str, seat: &str, words: &str) {
    for _ in 0..100 {
        let r = d.act(Some(page), seat, words).await;
        if r.code == 200 {
            return;
        }
        assert!(r.body.contains("seat_input_busy"), "{}", r.body);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: seat_stays_busy");
}

async fn letter(d: &Daemon, from: &str, to: &str, text: &str) {
    let t = aibd::seat_token::tokens().issue(from).unwrap();
    let r = act(d, &t, json!({"type": "seat_send", "to": to, "text": text})).await;
    assert_eq!(r.code, 202, "reason: letter_refused {}", r.body);
    assert_eq!(
        r.json["waits_for"], "held_until_lowered",
        "reason: not_held {}",
        r.body
    );
}

/// The seat's running session: a raise's row says `on` before its start is through.
async fn running(d: &Daemon, seat: &str) -> serde_json::Value {
    for _ in 0..300 {
        let r = d
            .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
            .await;
        let mine = r.json["sessions"].as_array().unwrap();
        if let Some(s) = mine.iter().find(|s| s["state"] == "running") {
            return s["id"].clone();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: never_ran_again");
}

fn last(data: &Path, seat: &str) -> (String, String) {
    rows(data, seat).pop().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_that_does_not_come_about_is_never_taken_later() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let (wa, wb) = (seat_dir(dir.path(), "a"), seat_dir(dir.path(), "b"));
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    let (b, _) = d.open("safe", &wb).await;
    keep_conversation(&claude, &wa).await;
    keep_conversation(&claude, &wb).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});

    // the person thinks better of it while the seat is still in its turn
    in_a_turn(&d, &page, &a, &wa).await;
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let waits = until_raise(&d, &page, &a, "waiting").await;
    letter(&d, &b, &a, "等著的第一封").await;
    let r = act(
        &d,
        &page,
        json!({"type": "perm_raise_refuse", "raise_id": waits["raise_id"]}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: not_taken_back {}", r.body);
    typed(&d, &page, &a, "好了一").await;
    until("letter_lost_one", || {
        texts(&wa).iter().any(|t| t.contains("等著的第一封"))
    })
    .await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: raised_after_a_no");
    assert_eq!(last(&data, &a).0, "over");

    // aibd closes while it waits
    in_a_turn(&d, &page, &a, &wa).await;
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_raise(&d, &page, &a, "waiting").await;
    letter(&d, &b, &a, "等著的第二封").await;
    d.shutdown().await;
    assert_eq!(last(&data, &a), ("over".into(), "aibd_stopped".into()));
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    in_a_turn(&d, &page, &a, &wa).await;
    typed(&d, &page, &a, "好了二").await;
    until("letter_lost_two", || {
        texts(&wa).iter().any(|t| t.contains("等著的第二封"))
    })
    .await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: raised_after_all");

    // lowered to the middle, then aibd started again: the middle
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    let on = until_raise(&d, &page, &a, "on").await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let r = act(&d, &ta, json!({"type": "perm_lower", "to": "work"})).await;
    assert_eq!(r.code, 202, "{}", r.body);
    until_mode(&d, &a, "work", "not_lowered").await;
    d.shutdown().await;
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    assert_eq!(mode_of(&d, &a).await, "work", "reason: up_again");
    let again = open_raise(&d, &page, &a).await;
    assert_eq!(again["state"], "on", "{again}");
    assert_eq!(again["until"], on["until"], "reason: time_began_again");
    let back = json!({"type": "perm_raise_back", "seat_id": a, "now": true});
    let r = act(&d, &page, back.clone()).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "safe", "not_taken_back").await;

    // for good: no row left open, over a restart too, and the way back is kept
    let always = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "always"});
    let r = raise(&d, &o, &page, &always).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_for_good").await;
    until_raise(&d, &page, &a, "none").await;
    d.shutdown().await;
    assert!(
        rows(&data, &a).iter().all(|(s, _)| s == "over"),
        "reason: a_row_left_open"
    );
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    assert_eq!(mode_of(&d, &a).await, "dgrs", "reason: for_good_lost");
    let r = act(&d, &page, back).await;
    assert_eq!(r.code, 200, "reason: no_way_back {}", r.body);
    until_mode(&d, &a, "safe", "still_raised").await;

    // the person stopped the seat: its time over, it is written low and left stopped
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_again").await;
    until_raise(&d, &page, &a, "on").await;
    running(&d, &a).await;
    in_a_turn(&d, &page, &a, &wa).await;
    let run = running(&d, &a).await;
    let r = act(
        &d,
        &page,
        json!({"type": "session_stop", "session_id": run}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let n = starts(&wa).len();
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 2 * 3600);
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: not_written_low");
    assert_eq!(last(&data, &a), ("over".into(), "time_over".into()));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(starts(&wa).len(), n, "reason: woken_by_its_end");
    d.shutdown().await;
}
