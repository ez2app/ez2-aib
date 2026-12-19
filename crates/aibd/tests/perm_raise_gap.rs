#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權 never outlives its row (aeb5c 12-19 M1, L1, L7): ended between its row and its
//! writing, it is written low again; a look in that gap does not end it; a row whose signature is
//! gone, whose seat changed before it took effect, that does not read or that another aibd left
//! changed leaves the seat low; while the raises cannot be read no seat starts.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, keep_conversation, mode_of, perm_base, raise, rows, sql, starts, texts, until,
    until_mode, until_raise, Owner,
};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

const ROWS: &str = "messages.sqlite";
const SEATS: &str = "aibd.sqlite";

fn last(data: &Path, seat: &str) -> (String, String) {
    rows(data, seat).pop().unwrap()
}

async fn until_last(data: &Path, seat: &str, why: &str) {
    for _ in 0..900 {
        if last(data, seat) == ("over".into(), why.into()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: not_over_for_{why} {:?}", last(data, seat));
}

/// No start of the seat is under way.
async fn settled(seat: &str) {
    until("seat_still_held", || aibd::revive::hold(seat).is_some()).await;
}

/// Typed by the person once the seat takes words.
async fn say(d: &Daemon, page: &str, seat: &str, cwd: &Path, words: &str) {
    for _ in 0..200 {
        let n = texts(cwd).len();
        if d.act(Some(page), seat, words).await.code == 200 {
            until("words_lost", || texts(cwd).len() > n).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: seat_takes_no_words {words}");
}

/// In a turn that does not end by itself (said twice: the end of the one before may come late).
async fn in_a_turn(d: &Daemon, page: &str, seat: &str, cwd: &Path) {
    say(d, page, seat, cwd, "hold").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    say(d, page, seat, cwd, "hold").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_never_outlives_its_row() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let wa = seat_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let mut page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    keep_conversation(&claude, &wa).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});

    // no window that signs: not given
    o.unsigned.store(true, Ordering::SeqCst);
    let r = act(&d, &page, hour.clone()).await;
    assert!(
        r.body.contains("owner_window_none"),
        "reason: given_unsigned {}",
        r.body
    );
    o.unsigned.store(false, Ordering::SeqCst);

    // its row ends just as the higher one is written: the seat is written low again
    let gap = |ev: &str| {
        format!(
            "CREATE TRIGGER gap_{ev} AFTER {ev} ON seat_perm WHEN NEW.base = 'dgrs'
             BEGIN UPDATE perm_raise SET state = 'over', over_why = 'lowered', over_at = 1
                   WHERE seat_id = NEW.seat_id AND state = 'on'; END;"
        )
    };
    sql(&data, ROWS, &(gap("INSERT") + &gap("UPDATE")));
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_last(&data, &a, "lowered").await;
    settled(&a).await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: high_with_no_end");
    assert_eq!(perm_base(&data, &a), "safe", "reason: row_high_with_no_end");
    sql(
        &data,
        ROWS,
        "DROP TRIGGER gap_INSERT; DROP TRIGGER gap_UPDATE;",
    );

    // a look while a start has the seat, its row on and the seat still low: the row stays
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    let start = aibd::revive::hold(&a).expect("reason: seat_still_held");
    let to = |base: &str| {
        sql(
            &data,
            SEATS,
            &format!("UPDATE seat_meta SET mode = '{base}'"),
        );
        sql(
            &data,
            ROWS,
            &format!("UPDATE seat_perm SET base = '{base}'"),
        );
    };
    to("safe");
    tokio::time::sleep(Duration::from_secs(33)).await;
    assert_eq!(last(&data, &a).0, "on", "reason: ended_in_the_gap");
    to("dgrs");
    drop(start);

    // its signature is gone: low at the next look
    let n = starts(&wa).len();
    sql(
        &data,
        ROWS,
        "UPDATE perm_raise SET sig = NULL WHERE state = 'on'",
    );
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: on_unsigned");
    until("not_started_low", || starts(&wa).len() > n).await;
    settled(&a).await;

    // the seat changed between the press and the turn's end: nothing is raised (PR5)
    for (file, change, undo, why) in [
        (
            SEATS,
            "UPDATE seat_meta SET persona_uid = 'un_other'",
            "UPDATE seat_meta SET persona_uid = 'un0eba'",
            "seat_changed",
        ),
        (
            SEATS,
            "UPDATE seat_meta SET mode = 'work'",
            "UPDATE seat_meta SET mode = 'safe'",
            "perm_changed",
        ),
    ] {
        in_a_turn(&d, &page, &a, &wa).await;
        let r = raise(&d, &o, &page, &hour).await;
        assert_eq!(r.code, 200, "{}", r.body);
        until_raise(&d, &page, &a, "waiting").await;
        sql(&data, file, change);
        say(&d, &page, &a, &wa, "回合做完").await;
        until_last(&data, &a, why).await;
        assert_ne!(mode_of(&d, &a).await, "dgrs", "reason: raised_{why}");
        sql(&data, file, undo);
        settled(&a).await;
    }

    // closed while it is on; what another aibd left of it does not read, or is higher than before
    for (change, why) in [
        (
            "UPDATE perm_raise SET now_base = NULL WHERE state = 'parked'",
            "row_bad",
        ),
        (
            "UPDATE perm_raise SET why = why WHERE state = 'parked'",
            "perm_changed",
        ),
    ] {
        let r = raise(&d, &o, &page, &hour).await;
        assert_eq!(r.code, 200, "{}", r.body);
        until_mode(&d, &a, "dgrs", "not_raised_again").await;
        until_raise(&d, &page, &a, "on").await;
        settled(&a).await;
        d.shutdown().await;
        assert_eq!(last(&data, &a).0, "parked");
        sql(&data, ROWS, change);
        sql(&data, SEATS, "UPDATE seat_meta SET mode = 'work'");
        sql(&data, ROWS, "UPDATE seat_perm SET base = 'work'");
        d = Daemon::start(dir.path()).await;
        page = d.page(true).await;
        assert_eq!(last(&data, &a), ("over".into(), why.into()));
        assert_eq!(mode_of(&d, &a).await, "safe", "reason: left_high_{why}");
    }

    // a crash left it on and the raises cannot be read: no seat starts until they can (PR31)
    let again = |k: &str| json!({"type": "seat_restart", "seat_id": a, "idem_key": k});
    for i in 0..100 {
        if act(&d, &page, again(&format!("k-{i}"))).await.code == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_at_last").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    d.shutdown().await;
    sql(
        &data,
        ROWS,
        "UPDATE perm_raise SET state = 'on' WHERE state = 'parked';
         UPDATE seat_perm SET base = 'dgrs';
         ALTER TABLE perm_raise RENAME COLUMN words TO words_gone;",
    );
    sql(&data, SEATS, "UPDATE seat_meta SET mode = 'dgrs'");
    let n = starts(&wa).len();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let r = act(&d, &page, again("r-1")).await;
    assert_ne!(r.code, 200, "reason: started_unread {}", r.body);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(starts(&wa).len(), n, "reason: started_unread");
    sql(
        &data,
        ROWS,
        "ALTER TABLE perm_raise RENAME COLUMN words_gone TO words;",
    );
    let r = act(&d, &page, again("r-2")).await;
    assert_eq!(r.code, 200, "reason: shut_though_read {}", r.body);
    assert_eq!(last(&data, &a), ("over".into(), "interrupted".into()));
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: crash_left_it_high");
    d.shutdown().await;
}
