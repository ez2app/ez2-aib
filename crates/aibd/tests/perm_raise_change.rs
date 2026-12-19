#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, changed on the page while it is on (DESIGN-perm-four-18992-1219-r4 §一 7, PR18):
//! one item switched off leaves the raise on and its time still brings the seat back to what it
//! held before; signed for good meanwhile, nothing starts again and no time takes it back.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, open_raise, raise, rows, starts, until,
    until_mode, until_raise, Owner,
};
use serde_json::{json, Map};
use std::sync::atomic::Ordering;

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_changed_while_it_is_on_ends_as_the_person_left_it() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let wa = seat_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    aibd::seat_input::set_dgrs_input(true);
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    keep_conversation(&claude, &wa).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});

    // one item off: nobody is asked, the raise goes on, its time still comes
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    let on = until_raise(&d, &page, &a, "on").await;
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    let full = aibd::perm_apply::mode_items("dgrs");
    let off = *full.keys_on().last().unwrap();
    let mut items = Map::new();
    for (k, _) in aibd::perm_tpl::ITEMS {
        items.insert(k.to_owned(), json!(full.on(k) && k != off));
    }
    let asked = o.asked.load(Ordering::SeqCst);
    let set = json!({"type": "seat_perm_set", "seat_id": a, "items": items, "idem_key": "k-off"});
    let mut r = act(&d, &page, set.clone()).await;
    for _ in 0..100 {
        if r.code == 200 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        r = act(&d, &page, set.clone()).await;
    }
    assert_eq!(r.code, 200, "reason: {off}_not_switched_off {}", r.body);
    assert_eq!(o.asked.load(Ordering::SeqCst), asked, "reason: asked");
    let now = open_raise(&d, &page, &a).await;
    assert_eq!(now["state"], "on", "reason: ended_by_one_item {now}");
    assert_eq!(now["until"], on["until"], "reason: time_moved {now}");
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 2 * 3600);
    until_raise(&d, &page, &a, "none").await;
    until_mode(&d, &a, "safe", "not_back_after_a_change").await;
    assert_eq!(rows(&data, &a), [("over".into(), "time_over".into())]);
    o.any.store(false, Ordering::SeqCst);

    // signed for good while it is on: no new start, no time, and the way back is kept
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_again").await;
    until_raise(&d, &page, &a, "on").await;
    until("seat_still_held", || aibd::revive::hold(&a).is_some()).await;
    let (n, asked) = (starts(&wa).len(), o.asked.load(Ordering::SeqCst));
    let always = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "always"});
    let r = raise(&d, &o, &page, &always).await;
    assert_eq!(r.code, 200, "reason: always_refused {}", r.body);
    assert_eq!(o.asked.load(Ordering::SeqCst), asked + 1);
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(
        rows(&data, &a)[1..],
        [
            ("over".into(), "kept_after".into()),
            ("over".into(), "kept".into())
        ]
    );
    assert_eq!(aibd::perm_raise_do::holds(&a), None, "reason: still_timed");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert_eq!(starts(&wa).len(), n, "reason: started_again");
    assert_eq!(mode_of(&d, &a).await, "dgrs", "reason: for_good_lost");
    let back = json!({"type": "perm_raise_back", "seat_id": a, "now": true});
    let r = act(&d, &page, back).await;
    assert_eq!(r.code, 200, "reason: no_way_back {}", r.body);
    until_mode(&d, &a, "safe", "back_to_what_it_held_raised").await;
    d.shutdown().await;
}
