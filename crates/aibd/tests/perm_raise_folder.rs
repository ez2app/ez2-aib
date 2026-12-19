#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, what a raised seat leaves in its folder (afb95 REVIEW-DESIGN-raise-manage-r2 L1): a
//! settings file there would be loaded when the seat starts again at its old level, and the
//! commands in it would run outside that level. The seat goes down, is not started, and the
//! page's list names what is in the way; moved away, the person starts it again.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, keep_conversation, mode_of, perm_base, raise, rows, settled, starts, until,
    until_mode, until_raise, Owner,
};
use serde_json::{json, Value};
use std::time::Duration;

/// What the page's list says is in the way of `seat`.
async fn in_the_way(d: &Daemon, page: &str, seat: &str) -> Value {
    let r = act(d, page, json!({"type": "perm_raise_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["lately"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["seat_id"] == seat && v["over_why"] == "not_started")
        .unwrap_or_else(|| panic!("reason: not_said_on_the_page {}", r.body))["folder_has"]
        .clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_raised_seat_left_in_its_folder_is_not_started_at_its_old_level() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    aibd::seat_input::set_dgrs_input(true);
    let page = d.page(true).await;
    for (n, to, file, says) in [
        ("a", "work", ".claude/settings.local.json", ".claude"),
        ("b", "dgrs", ".claude/settings.local.json", ".claude"),
        ("c", "dgrs", "CLAUDE.md", "CLAUDE.md"),
    ] {
        let cwd = seat_dir(dir.path(), n);
        let (seat, _) = d.open("safe", &cwd).await;
        keep_conversation(&claude, &cwd).await;
        let body = json!({"type": "perm_raise_answer", "seat_id": seat, "to": to, "hold": "1h"});
        let r = raise(&d, &o, &page, &body).await;
        assert_eq!(r.code, 200, "{n} {}", r.body);
        until_mode(&d, &seat, to, "not_raised").await;
        until_raise(&d, &page, &seat, "on").await;
        settled(&seat).await;
        let before = starts(&cwd).len();
        let left = cwd.join(file);
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, "{}").unwrap();

        let back = json!({"type": "perm_raise_back", "seat_id": seat, "now": true});
        let r = act(&d, &page, back).await;
        assert_eq!(r.code, 200, "{n} {}", r.body);
        until_raise(&d, &page, &seat, "none").await;
        until("not_ended_as_not_started", || {
            starts(&cwd).len() > before
                || rows(&data, &seat).pop() == Some(("over".into(), "not_started".into()))
        })
        .await;
        assert_eq!(
            starts(&cwd).len(),
            before,
            "reason: started_with_what_it_left {n}"
        );
        assert_eq!(mode_of(&d, &seat).await, "safe", "reason: not_low {n}");
        assert_eq!(perm_base(&data, &seat), "safe", "reason: row_not_low {n}");
        let said = in_the_way(&d, &page, &seat).await;
        assert_eq!(said, says, "reason: not_named {n}");
        assert!(left.exists(), "reason: taken_away {n}");

        // moved away by the person, it starts, low
        std::fs::remove_file(&left).unwrap();
        if says == ".claude" {
            std::fs::remove_dir(cwd.join(".claude")).unwrap();
        }
        let said = in_the_way(&d, &page, &seat).await;
        assert_eq!(said, Value::Null, "reason: still_named {n}");
        let again = json!({"type": "seat_restart", "seat_id": seat, "idem_key": format!("k-{n}")});
        let mut r = act(&d, &page, again.clone()).await;
        for _ in 0..100 {
            if r.code == 200 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            r = act(&d, &page, again.clone()).await;
        }
        assert_eq!(r.code, 200, "reason: not_started_again {n} {}", r.body);
        assert_eq!(mode_of(&d, &seat).await, "safe", "reason: started_high {n}");
    }
    d.shutdown().await;
}
