#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The timed sentences from the owner's yes to the end of the turn (Andy 12-22, 12-23): typed is
//! not done, a turn that fails on the account's limit waits and goes once more, missed rounds are
//! made up once, and with the plugin off nothing goes. The clock is the test's
//! ([`aibd::seat_tick::test_look`]); the owner's key is a made-up one that always says yes.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, read_log, seat_dir, Daemon};
use serde_json::{json, Value};
use std::sync::Arc;

struct Signs;
const PUB: [u8; aibd::touch::PUBLIC_KEY_LEN] = [7; aibd::touch::PUBLIC_KEY_LEN];

impl aibd::touch::Presence for Signs {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        Ok(())
    }
    fn ask_until_keep(
        &self,
        _reason: &str,
        msg: &[u8],
        _limit: std::time::Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        *keep = [&PUB[..], msg].concat();
        Ok(())
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        sig == [&PUB[..], msg].concat()
    }
    fn signs(&self) -> bool {
        true
    }
    fn public(&self) -> Option<[u8; aibd::touch::PUBLIC_KEY_LEN]> {
        Some(PUB)
    }
}

struct Open;
impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

async fn act(d: &Daemon, cred: &str, v: &Value) -> harness::Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&v.to_string()))
        .await
}

/// Set the sentence `v` with the owner's yes: asked, answered, and sent back with its ticket.
async fn set(d: &Daemon, cred: &str, mut v: Value) {
    if v["type"].is_null() {
        v["type"] = json!("seat_tick_set");
    }
    let r = act(d, cred, &v).await;
    assert_eq!(r.code, 202, "reason: owner_not_asked {}", r.body);
    v["ticket"] = r.json["ticket"].clone();
    for _ in 0..400 {
        let r = act(d, cred, &v).await;
        if r.code == 200 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: set_never_taken {v}");
}

/// `seat`'s row on the page's list.
async fn row(d: &Daemon, cred: &str, seat: &str) -> Value {
    let r = act(d, cred, &json!({"type": "seat_tick_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let rows = r.json["ticks"].as_array().cloned().unwrap_or_default();
    rows.into_iter()
        .find(|t| t["seat_id"] == seat)
        .unwrap_or_else(|| panic!("reason: not_listed {}", r.body))
}

async fn look(minutes: i64) {
    let rt = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || aibd::seat_tick::test_look(&rt, minutes * 60))
        .await
        .unwrap();
}

/// Looks at `minutes` until `seat`'s row has `key` = `want` (a turn takes a moment to end).
async fn look_until(d: &Daemon, cred: &str, minutes: i64, seat: &str, key: &str, want: &str) {
    let mut last = Value::Null;
    for _ in 0..400 {
        look(minutes).await;
        last = row(d, cred, seat).await;
        // (an end is this round's only once none is under way)
        if last[key] == want && (key != "last" || last["handed_at"].is_null()) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: {key}_never_{want} {last}");
}

fn times(cwd: &std::path::Path, words: &str) -> usize {
    read_log(cwd)
        .iter()
        .filter(|(_, l)| String::from_utf8_lossy(l).contains(words))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aibd::owner_ok::set_presence(Arc::new(Signs), Arc::new(Open));
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let switch = |on: bool| json!({"type": "plugin_set", "name": "aib-schedule", "on": on});
    let r = act(&d, &cred, &switch(true)).await;
    assert_eq!(r.code, 200, "{}", r.body);

    let (wa, wb) = (seat_dir(dir.path(), "a"), seat_dir(dir.path(), "b"));
    let (a, _) = d.open("safe", &wa).await;
    set(
        &d,
        &cred,
        json!({"seat_id": a, "every_min": 20, "text": "tick-plum"}),
    )
    .await;
    // not before its period; then once, and done only when its turn has ended
    look(10).await;
    look(10).await;
    assert_eq!(times(&wa, "tick-plum"), 0, "reason: before_its_time");
    look(21).await;
    log_with(&wa, 1);
    assert_eq!(times(&wa, "tick-plum"), 1, "reason: not_typed");
    assert_eq!(times(&wa, "[AIB 排程 "), 1, "reason: not_said_scheduled");
    assert_eq!(times(&wa, "這是補送的"), 0, "reason: said_made_up_in_time");
    look_until(&d, &cred, 22, &a, "last", "sent").await;
    assert_eq!(times(&wa, "tick-plum"), 1, "reason: typed_twice");
    // six hours with nobody looking: one, and it says how many it stands for
    look(22 + 360).await;
    look_until(&d, &cred, 22 + 361, &a, "last", "sent").await;
    look(22 + 362).await;
    let t = row(&d, &cred, &a).await;
    assert_eq!(times(&wa, "tick-plum"), 2, "reason: made_up_not_once {t}");
    assert_eq!(t["last_missed"], 18, "reason: missed_not_said {t}");
    assert_eq!(times(&wa, "錯過 18 次"), 1, "reason: the_seat_is_not_told");

    // the mark cannot be written: it is not typed, so that no restart types it again
    let rounds = dir.path().join("data").join("seat_ticks_rounds.json");
    std::fs::remove_file(&rounds).unwrap();
    std::fs::create_dir(&rounds).unwrap();
    look(22 + 390).await;
    let t = row(&d, &cred, &a).await;
    assert_eq!(times(&wa, "tick-plum"), 2, "reason: typed_with_no_mark {t}");
    assert_eq!(t["waits"], "round_not_written", "{t}");
    std::fs::remove_dir(&rounds).unwrap();
    look(22 + 391).await;
    look_until(&d, &cred, 22 + 392, &a, "last", "sent").await;
    log_with(&wa, 3);
    assert_eq!(times(&wa, "tick-plum"), 3, "reason: lost_after_a_full_disk");

    // off: nothing goes and no file is written; on again: what came meanwhile is not made up
    let r = act(&d, &cred, &switch(false)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let before = std::fs::read(&rounds).unwrap();
    look(900).await;
    assert_eq!(
        times(&wa, "tick-plum"),
        3,
        "reason: sent_with_the_plugin_off"
    );
    assert_eq!(
        std::fs::read(&rounds).unwrap(),
        before,
        "reason: written_with_the_plugin_off"
    );
    // on again with an entry left: it stands until its owner has seen it and lets it go; pressed a
    // second time, the switch holds nothing
    let list = dir.path().join("data").join("seat_ticks.json");
    let left = std::fs::read(&list).unwrap();
    std::fs::remove_file(&list).unwrap();
    std::fs::create_dir(&list).unwrap();
    let r = act(&d, &cred, &switch(true)).await;
    assert_eq!(r.code, 200, "reason: a_list_unread_stops_the_switch");
    assert!(list.is_dir(), "reason: a_list_unread_was_written");
    act(&d, &cred, &switch(false)).await;
    std::fs::remove_dir(&list).unwrap();
    std::fs::write(&list, left).unwrap();
    let r = act(&d, &cred, &switch(true)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    look(400).await;
    let stands = || async {
        let r = act(&d, &cred, &json!({"type": "seat_tick_list"})).await;
        (r.json["paused"].clone(), r.json["look"].clone())
    };
    assert_eq!(
        (times(&wa, "tick-plum"), stands().await),
        (3, (json!(true), json!(true))),
        "reason: sent_before_its_owner_looked"
    );
    let go = json!({"type": "seat_tick_pause", "on": false});
    let r = act(&d, &cred, &go).await;
    assert_eq!(r.code, 202, "reason: let_go_with_no_owner {}", r.body);
    set(&d, &cred, go).await;
    look(1).await;
    assert_eq!(times(&wa, "tick-plum"), 3, "reason: off_time_made_up");
    let r = act(&d, &cred, &switch(true)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        stands().await,
        (json!(false), json!(false)),
        "reason: held_a_second_time"
    );
    // stopped by itself, and let go again by its owner: what came meanwhile is not made up
    let pause = |on: bool| json!({"type": "seat_tick_pause", "seat_id": a, "on": on});
    let r = act(&d, &cred, &pause(true)).await;
    assert_eq!(r.json["ticks"][0]["off"], true, "{}", r.body);
    look(200).await;
    assert_eq!(times(&wa, "tick-plum"), 3, "reason: a_stopped_one_goes");
    let r = act(&d, &cred, &pause(false)).await;
    assert_eq!(r.code, 202, "reason: let_go_with_no_owner {}", r.body);
    set(&d, &cred, pause(false)).await;
    let t = row(&d, &cred, &a).await;
    assert_eq!((&t["off"], &t["last"]), (&json!(false), &json!("sent")));
    look(1).await;
    assert_eq!(times(&wa, "tick-plum"), 3, "reason: the_stop_made_up");
    // taken off the list with the plugin off
    let r = act(&d, &cred, &switch(false)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(&d, &cred, &json!({"type": "seat_tick_list"})).await;
    assert_eq!((r.code, &r.json["kept"]), (409, &json!(1)), "{}", r.body);
    let r = act(&d, &cred, &json!({"type": "seat_tick_clear", "all": true})).await;
    assert_eq!(
        r.code, 200,
        "reason: not_stopped_with_the_plugin_off {}",
        r.body
    );
    let r = act(&d, &cred, &switch(true)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(stands().await.0, json!(false), "reason: nothing_held");

    // its turn fails on the account's limit: it waits and is not called done, then goes once more
    let (b, _) = d.open_as("codex", "safe", &wb).await;
    set(
        &d,
        &cred,
        json!({"seat_id": b, "every_min": 60, "text": "used up"}),
    )
    .await;
    look(61).await;
    look_until(&d, &cred, 62, &b, "waits", "account_limit").await;
    let t = row(&d, &cred, &b).await;
    assert!(
        t["last"] != "sent" && !t["handed_at"].is_null(),
        "reason: called_done_at_the_limit {t}"
    );
    let first = times(&wb, "used up");
    look(70).await;
    assert_eq!(times(&wb, "used up"), first, "reason: again_at_once");
    look(80).await;
    assert_eq!(times(&wb, "used up"), first + 1, "reason: never_again");

    // the book has the account at its limit: it waits, also when a turn typed by hand goes well
    // meanwhile; free again, it goes once
    let book = home.join("state").join("accounts").join("book.json");
    let limit = |until: u64| {
        let mut b: Value = std::fs::read(&book)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| json!({}));
        b["limits"] = json!({"codex:first": {"until": until}});
        std::fs::create_dir_all(book.parent().unwrap()).unwrap();
        std::fs::write(&book, b.to_string()).unwrap();
    };
    set(
        &d,
        &cred,
        json!({"seat_id": b, "every_min": 60, "text": "tick-fig"}),
    )
    .await;
    limit(4_000_000_000);
    let r = act(
        &d,
        &cred,
        &json!({"type": "seat_input", "seat_id": b, "text": "by hand"}),
    )
    .await;
    assert!(r.code < 300, "{}", r.body);
    // the round of the words before is ended, once the turn typed by hand is: a slow machine sees
    // that turn still going on at the first look
    look_until(&d, &cred, 200, &b, "last", "went_on").await;
    for minute in 261..275 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        look(minute).await;
    }
    let t = row(&d, &cred, &b).await;
    assert_eq!(
        (times(&wb, "by hand"), times(&wb, "tick-fig")),
        (1, 0),
        "reason: typed_at_the_limit {t}"
    );
    assert_eq!(t["waits"], "account_limit", "{t}");
    assert_eq!(t["free_at"], 4_000_000_000_u64, "{t}");
    limit(1);
    look(500).await;
    look_until(&d, &cred, 501, &b, "last", "sent").await;
    assert_eq!(times(&wb, "tick-fig"), 1, "reason: not_once_when_free");
    // one that breaks is not called done
    set(
        &d,
        &cred,
        json!({"seat_id": b, "every_min": 60, "text": "broken"}),
    )
    .await;
    look(61).await;
    look_until(&d, &cred, 62, &b, "last", "turn_failed").await;

    // at the limit and let to use what is paid for: it goes
    limit(4_000_000_000);
    let mut paid = json!({"seat_id": b, "every_min": 60, "text": "tick-kiwi", "pay": true});
    set(&d, &cred, paid.clone()).await;
    look(61).await;
    look_until(&d, &cred, 62, &b, "last", "sent").await;
    assert_eq!(times(&wb, "tick-kiwi"), 1, "reason: held_though_let");

    // its owner puts the seat on an API key: nothing is typed to it, and that is said, also before
    // anything is set; let to spend, it goes
    let family = aibd::account_relay::family("codex").unwrap();
    let key = "codex:k1";
    let folder = aibd::account_relay::folder_of(&home, key).expect("reason: key_id");
    let first_folder = dir.path().join("codex-first");
    std::fs::create_dir_all(&first_folder).unwrap();
    std::env::set_var("CODEX_HOME", &first_folder);
    aibd::account_relay::make_folder(family, &folder, &first_folder).unwrap();
    let mut it: Value = serde_json::from_slice(&std::fs::read(&book).unwrap()).unwrap();
    it["accounts"] = json!([{"id": key, "family": "codex", "label": "K", "method": "api_key",
        "key_last4": "0000", "added_at": 1}]);
    it["limits"] = json!({});
    std::fs::write(&book, it.to_string()).unwrap();
    let on = json!({"type": "plugin_set", "name": "account-relay", "on": true});
    let r = act(&d, &cred, &on).await;
    assert_eq!(r.code, 200, "{}", r.body);
    paid["pay"] = json!(false);
    set(&d, &cred, paid.clone()).await;
    set(
        &d,
        &cred,
        json!({"type": "seat_acct_pin", "seat_id": b, "id": key, "now": true}),
    )
    .await;
    let r = act(&d, &cred, &json!({"type": "seat_tick_list"})).await;
    assert_eq!(r.json["key_seats"], json!([b]), "reason: key_not_said");
    look(61).await;
    let t = row(&d, &cred, &b).await;
    assert_eq!(
        t["waits"], "costs_not_ticked",
        "reason: a_key_used_unasked {t}"
    );
    assert_eq!(t["needs_you"], true, "{t}");
    assert_eq!(times(&wb, "tick-kiwi"), 1, "reason: a_key_used_unasked");
    paid["pay"] = json!(true);
    set(&d, &cred, paid).await;
    look(61).await;
    look_until(&d, &cred, 62, &b, "last", "sent").await;
    assert_eq!(times(&wb, "tick-kiwi"), 2, "reason: held_though_let");
    d.shutdown().await;
}
