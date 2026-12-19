#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權 over an aibd restart (DESIGN-perm-four-18992-1219-r4 §一 9): aibd closing writes what
//! the seat was before in both places its permission is kept, so an older aibd finds it low; the
//! next start goes on with the raise at what the seat really held, its time unchanged; over
//! meanwhile, or left `on` by a crash, the seat starts low; what waited is not taken later.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, open_raise, perm_base, raise, rows,
    until_mode, until_raise, Owner,
};
use serde_json::json;
use std::sync::atomic::Ordering;

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_is_low_on_the_disk_and_goes_on_only_when_all_of_it_holds() {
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
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "reason: yes_refused {}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    let on = until_raise(&d, &page, &a, "on").await;

    // closed: low in both places, the raise parked
    d.shutdown().await;
    assert_eq!(rows(&data, &a), [("parked".into(), String::new())]);
    assert_eq!(perm_base(&data, &a), "safe", "reason: row_left_high");
    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
    assert_eq!(
        store.seat_meta(&a).unwrap().unwrap().mode.as_deref(),
        Some("safe"),
        "reason: mode_left_high"
    );
    drop(store);

    // started again: on, until the same time
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    assert_eq!(mode_of(&d, &a).await, "dgrs", "reason: raise_lost");
    let again = open_raise(&d, &page, &a).await;
    assert_eq!(again["state"], "on", "{again}");
    assert_eq!(again["until"], on["until"], "reason: time_began_again");
    assert!(
        aibd::perm_raise_do::holds(&a).is_some(),
        "reason: letters_not_held"
    );

    // over while aibd was closed: low
    d.shutdown().await;
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 2 * 3600);
    let mut d = Daemon::start(dir.path()).await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: over_and_still_high");
    assert_eq!(rows(&data, &a), [("over".into(), "time_over".into())]);

    // left `on` by a crash, its time not over: low
    o.any.store(false, Ordering::SeqCst);
    let page = d.page(true).await;
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_again").await;
    until_raise(&d, &page, &a, "on").await;
    d.shutdown().await;
    {
        let c = rusqlite::Connection::open(data.join("messages.sqlite")).unwrap();
        c.execute(
            "UPDATE perm_raise SET state = 'on' WHERE state = 'parked'",
            [],
        )
        .unwrap();
        c.execute("UPDATE seat_perm SET base = 'dgrs'", []).unwrap();
    }
    let mut d = Daemon::start(dir.path()).await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: crash_left_it_high");
    assert_eq!(
        rows(&data, &a).last().unwrap().1,
        "interrupted",
        "reason: not_said_interrupted"
    );
    d.shutdown().await;
}
