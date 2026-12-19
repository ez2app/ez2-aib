#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, its time over and the higher program not seen to stop (DESIGN-perm-four-18992-1219-r4
//! §一 8): the permission reads low while the program still holds the higher one, so nothing goes
//! into it, its token is dead and nothing starts the seat; a row written over by hand does not
//! open it; over an aibd restart it stays shut as long as a program of it is left in its folder.
//!
//! One test in its own binary: the owner, the raises and the stop's test hook are the process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::Daemon;
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, open_raise, raise, rows, starts, texts,
    until_mode, until_raise, Owner,
};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

fn set_state(data: &Path, seat: &str, from: &str, to: &str) {
    let c = rusqlite::Connection::open(data.join("messages.sqlite")).unwrap();
    c.busy_timeout(Duration::from_secs(10)).unwrap();
    let n = c
        .execute(
            "UPDATE perm_raise SET state = ?3 WHERE seat_id = ?1 AND state = ?2",
            [seat, from, to],
        )
        .unwrap();
    assert_eq!(n, 1, "reason: no_row_{from}");
}

/// A program whose parent is gone, working in `cwd`: its pid.
fn left_in(cwd: &Path) -> i32 {
    let out = std::process::Command::new("/bin/sh")
        .args(["-c", "/bin/sleep 300 >/dev/null 2>&1 & echo $!"])
        .current_dir(cwd)
        .output()
        .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_not_seen_to_stop_keeps_the_seat_shut() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let page = d.page(true).await;
    // its own folder, the one aibd looks in for what a seat left
    let body = json!({"persona_uid": "un0eba", "provider": "claude", "mode": "safe"});
    let r = d
        .call("POST", "/api/v1/seats/open", None, Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let a = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let cwd = || {
        let s = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
        PathBuf::from(s.seat_meta(&a).unwrap().unwrap().cwd)
    };
    let wa = cwd();
    keep_conversation(&claude, &wa).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "reason: yes_refused {}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    until_raise(&d, &page, &a, "on").await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();

    // its time is over and its program does not stop: low is written, the seat is shut
    aibd::sessions::stops_leave_it_running_for_test(true);
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 2 * 3600);
    let shut = until_raise(&d, &page, &a, "unstopped").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: mode_left_high");
    assert!(
        shut["left"].as_array().is_some_and(|l| l.len() == 1),
        "reason: what_is_left_not_said {shut}"
    );
    let r = act(&d, &ta, json!({"type": "message_inbox"})).await;
    assert!(
        matches!(r.code, 401 | 403),
        "reason: token_still_works {} {}",
        r.code,
        r.body
    );
    let n = starts(&wa).len();
    let typed = |words: &'static str| d.act(Some(&page), &a, words);
    let r = typed("停不掉時打的字").await;
    assert_ne!(r.code, 200, "reason: typed_into_it {}", r.body);
    assert!(r.body.contains("seat_shut"), "reason: not_said {}", r.body);

    // another model is not said to it live either (PR38)
    let model = json!({"type": "seat_model_set", "seat_id": a, "model": "opus", "idem_key": "m-1"});
    act(&d, &page, model).await;
    assert!(
        !texts(&wa).iter().any(|t| t.contains("set_model")),
        "reason: model_said_to_it"
    );
    assert_eq!(starts(&wa).len(), n, "reason: model_started_it");

    // the row is in a file its program can write: what aibd itself knows still holds
    set_state(&data, &a, "unstopped", "over");
    let r = typed("改了那一列之後打的字").await;
    assert_ne!(r.code, 200, "reason: opened_by_the_row {}", r.body);
    set_state(&data, &a, "over", "unstopped");
    assert!(
        !texts(&wa).iter().any(|t| t.contains("打的字")),
        "reason: written_into_it"
    );
    assert_eq!(starts(&wa).len(), n, "reason: started_again");

    // aibd started again, a program of it still in its folder: shut until that is gone
    d.shutdown().await;
    aibd::sessions::stops_leave_it_running_for_test(false);
    assert_eq!(rows(&data, &a), [("unstopped".into(), String::new())]);
    let pid = left_in(&wa);
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let still = open_raise(&d, &page, &a).await;
    let started = starts(&wa).len();
    let r = d.act(Some(&page), &a, "重開後打的字").await;
    // the one program this test started itself
    let ended = std::process::Command::new("/bin/kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(ended.success(), "reason: the_left_program_was_gone");
    assert_eq!(still["state"], "unstopped", "reason: let_go {still}");
    assert_eq!(started, n, "reason: started_beside_it");
    assert_ne!(r.code, 200, "reason: typed_after_a_restart {}", r.body);
    assert!(
        r.body.contains("seat_shut"),
        "reason: shut_forgotten {}",
        r.body
    );

    until_raise(&d, &page, &a, "none").await;
    assert_eq!(rows(&data, &a), [("over".into(), "stopped_later".into())]);
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: back_too_high");
    d.shutdown().await;
}
