#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權 whose way back cannot be written (001c4 12-19; a full disk): the seat does not start
//! and its row never says it is low. Its time over: shut and still counted (`unstopped`) until
//! the write goes through. aibd closing: the row stays `on`, so the roll-back sheet's count is
//! not 0, and the next start keeps the seat shut until it is written.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, raise, rows, starts, until, until_mode,
    until_raise, Owner,
};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn sql(data: &Path, file: &str, words: &str) {
    let c = rusqlite::Connection::open(data.join(file)).unwrap();
    c.busy_timeout(Duration::from_secs(10)).unwrap();
    c.execute_batch(words).unwrap();
}

/// From now on no seat's mode can be written lower.
fn break_it(data: &Path) {
    sql(
        data,
        "aibd.sqlite",
        "CREATE TRIGGER no_way_down BEFORE UPDATE OF mode ON seat_meta WHEN NEW.mode != 'dgrs'
         BEGIN SELECT RAISE(ABORT, 'full'); END;",
    );
}

fn mend(data: &Path) {
    sql(data, "aibd.sqlite", "DROP TRIGGER no_way_down;");
}

/// The roll-back sheet's question (001c4, r47).
fn counted(data: &Path) -> i64 {
    rusqlite::Connection::open(data.join(aib_store::MESSAGES_FILE))
        .unwrap()
        .query_row(
            "SELECT count(*) FROM perm_raise WHERE state IN ('on','waiting','unstopped')",
            [],
            |r| r.get(0),
        )
        .unwrap()
}

/// The seat's own start, asked by the person: its code and words.
async fn start_again(d: &Daemon, page: &str, seat: &str, key: &str) -> (u16, String) {
    let r = act(
        d,
        page,
        json!({"type": "seat_restart", "seat_id": seat, "idem_key": key}),
    )
    .await;
    (r.code, r.body)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_that_cannot_be_written_low_stays_shut_and_counted() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let wa = seat_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    keep_conversation(&claude, &wa).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});

    // its time is over and the write fails: stopped, shut, counted
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    until_raise(&d, &page, &a, "on").await;
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    break_it(&data);
    let n = starts(&wa).len();
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 2 * 3600);
    until_raise(&d, &page, &a, "unstopped").await;
    assert_eq!(counted(&data), 1, "reason: not_counted");
    let (code, body) = start_again(&d, &page, &a, "k-1").await;
    assert_ne!(code, 200, "reason: started_high {body}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(starts(&wa).len(), n, "reason: started_high");

    // a look later it still cannot: still counted; written at last, it is let go
    tokio::time::sleep(Duration::from_secs(32)).await;
    assert_eq!(counted(&data), 1, "reason: let_go_unwritten");
    mend(&data);
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: not_low");
    assert_eq!(
        rows(&data, &a),
        [("over".into(), "stopped_later".into())],
        "reason: another_end"
    );
    assert_eq!(counted(&data), 0);
    let (code, body) = start_again(&d, &page, &a, "k-2").await;
    assert_eq!(code, 200, "reason: shut_for_good {body}");
    until("not_started_again", || starts(&wa).len() > n).await;
    o.any.store(false, Ordering::SeqCst);

    // aibd closes and the write fails: the row does not say the seat is low
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_again").await;
    until_raise(&d, &page, &a, "on").await;
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    break_it(&data);
    d.shutdown().await;
    assert_eq!(
        rows(&data, &a).pop().unwrap().0,
        "on",
        "reason: said_low_and_was_not"
    );
    assert_eq!(counted(&data), 1, "reason: not_counted_after_a_close");

    // the next start cannot write it either: shut; written, let go
    let n = starts(&wa).len();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    until_raise(&d, &page, &a, "unstopped").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(starts(&wa).len(), n, "reason: started_high_at_boot");
    mend(&data);
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: not_low_after_boot");
    d.shutdown().await;
    assert_eq!(counted(&data), 0);
}
