#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, what goes wrong on the way (DESIGN-perm-four-18992-1219-r4 §一 5, 7, 10): a raise whose
//! stop is not seen or whose start fails leaves the seat what it was; its time over in a turn, the
//! turn ends first; over while another start has the seat, it is shut and low at once; a start that
//! fails on the way back leaves it low and says so; what was said in a conversation meanwhile is
//! read once it is back.
//!
//! One test in its own binary: the owner, the raises and the stop's test hook are the process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{work_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, perm_base, raise, rows, starts, texts,
    until, until_mode, until_raise, Owner,
};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Started again from the page, as a person would.
async fn again(d: &Daemon, page: &str, seat: &str, key: &str) {
    let b = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    let mut said = String::new();
    for _ in 0..100 {
        let r = act(d, page, b.clone()).await;
        // or aibd's own start at the lower one took, once its folder was usable again
        if r.code == 200 || r.json["code"] == "seat_running" {
            return;
        }
        said = r.body;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: not_started_again {said}");
}

/// Typed by the person once the seat takes words.
async fn say(d: &Daemon, page: &str, seat: &str, cwd: &Path, words: &str) {
    for _ in 0..200 {
        if d.act(Some(page), seat, words).await.code == 200 {
            until("words_lost", || {
                texts(cwd).iter().any(|t| t.contains(words))
            })
            .await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: seat_takes_no_words {words}");
}

/// No seat starts in `cwd` (settings of a project came into it; a folder that is gone is refused
/// before the owner is asked: `work_cwd_gone`), or it is as before.
fn shut_folder(cwd: &Path, shut: bool) {
    let settings = cwd.join(".claude");
    if shut {
        std::fs::create_dir(&settings).unwrap();
        std::fs::write(settings.join("settings.json"), "{}").unwrap();
    } else {
        std::fs::remove_dir_all(&settings).unwrap();
    }
}

/// The row says `on` before the raise's own start has let the seat go: wait for that.
async fn settled(seat: &str) {
    until("seat_still_held", || aibd::revive::hold(seat).is_some()).await;
}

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

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_that_goes_wrong_leaves_the_seat_low() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let (wa, wb) = (work_dir(dir.path(), "a"), work_dir(dir.path(), "b"));
    let away = dir.path().join("a-away");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    let (b, _) = d.open("safe", &wb).await;
    keep_conversation(&claude, &wa).await;
    keep_conversation(&claude, &wb).await;
    let hour = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});
    o.any.store(true, Ordering::SeqCst);

    // PR35: stopped, and it cannot start at the higher one: what it was is written back
    shut_folder(&wa, true);
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_last(&data, &a, "start_failed").await;
    shut_folder(&wa, false);
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: mode_left_high");
    assert_eq!(perm_base(&data, &a), "safe", "reason: row_left_high");
    again(&d, &page, &a, "k-1").await;
    say(&d, &page, &a, &wa, "第一次沒換成").await;

    // raised; its time over in the middle of a turn: the turn ends first
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    // PR40: said meanwhile in a conversation, calling nobody
    let open = json!({"type": "thread_open", "title": "討論",
        "members": [{"seat": a, "role": "author"}, {"seat": b, "role": "reviewer"}]});
    let r = act(&d, &page, open).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_owned();
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let post = json!({"type": "thread_send", "thread_id": t, "body": "沒點名誰的一句"});
    let r = act(&d, &tb, post).await;
    assert_eq!(r.code, 201, "{}", r.body);
    say(&d, &page, &a, &wa, "hold").await;
    assert!(
        !texts(&wa).iter().any(|t| t.contains("沒點名誰的一句")),
        "reason: read_while_raised"
    );
    let n = starts(&wa).len();
    earlier(&data, &a, 2 * 3600);
    tokio::time::sleep(Duration::from_secs(33)).await;
    assert_eq!(
        (mode_of(&d, &a).await, starts(&wa).len()),
        ("dgrs".to_owned(), n),
        "reason: cut_off_in_its_turn"
    );
    say(&d, &page, &a, &wa, "這回合做完").await;
    until_mode(&d, &a, "safe", "not_back_at_the_turns_end").await;
    until("not_started_low", || starts(&wa).len() > n).await;
    say(&d, &page, &a, &wa, "降回後第一句").await;
    assert!(
        texts(&wa).iter().any(|t| t.contains("沒點名誰的一句")),
        "reason: never_told_what_was_said"
    );

    // PR24: over while another start has the seat: low and shut at once, whoever has it
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_again").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let other = aibd::revive::hold(&a).expect("reason: seat_still_held");
    earlier(&data, &a, 2 * 3600);
    until_raise(&d, &page, &a, "unstopped").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: high_while_held");
    let r = d.act(Some(&page), &a, "別人佔著時打的字").await;
    assert!(r.body.contains("seat_shut"), "reason: typed_in {}", r.body);
    let r = act(&d, &ta, json!({"type": "message_inbox"})).await;
    assert!(
        matches!(r.code, 401 | 403),
        "reason: token_still_works {}",
        r.body
    );
    drop(other);
    until_last(&data, &a, "stopped_later").await;
    again(&d, &page, &a, "k-2").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: started_high");
    say(&d, &page, &a, &wa, "放開之後").await;

    // PR30: on the way back its start fails: low, and the page's list says it did not start
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_third").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    std::fs::rename(&wa, &away).unwrap();
    earlier(&data, &a, 2 * 3600);
    until_last(&data, &a, "not_started").await;
    std::fs::rename(&away, &wa).unwrap();
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: not_low");
    let r = act(&d, &page, json!({"type": "perm_raise_list"})).await;
    let said = |v: &Value| v["seat_id"] == a && v["over_why"] == "not_started";
    assert!(
        r.json["lately"].as_array().unwrap().iter().any(said),
        "reason: not_said_on_the_page {}",
        r.body
    );
    again(&d, &page, &a, "k-3").await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: started_high_again");

    // PR35: the stop before it is not seen: nothing is raised
    say(&d, &page, &a, &wa, "再來一次").await;
    aibd::sessions::stops_leave_it_running_for_test(true);
    let r = raise(&d, &o, &page, &hour).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_last(&data, &a, "stop_unconfirmed").await;
    aibd::sessions::stops_leave_it_running_for_test(false);
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: raised_beside_it");
    assert_eq!(perm_base(&data, &a), "safe", "reason: row_raised_beside_it");
    d.shutdown().await;
}
