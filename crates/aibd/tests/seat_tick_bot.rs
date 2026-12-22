//! A timed sentence to a bot ([`aibd::seat_tick`]): while the bot is paused, or its last letter has not
//! gone out, no other is put behind it; when it goes on there is one, for all that was missed. A real
//! aibd, looked at with the clock moved ahead; the bot has no key here, so no letter leaves.

#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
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
    for _ in 0..100 {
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

#[tokio::test(flavor = "multi_thread")]
async fn eight_rounds_to_a_paused_bot_are_one_letter_when_it_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aibd::owner_ok::set_presence(Arc::new(Signs), Arc::new(Open));
    for on in ["aib-schedule", aibd::duet_mailbox::PLUGIN] {
        aib_plugin::set_switch(&aib_plugin::switches_file(&home), on, true).unwrap();
    }
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let talk =
        json!({"type": "thread_open", "title": "t", "members": [{"seat": a, "role": "author"}]});
    let r = act(&d, &cred, &talk).await;
    assert!(r.code < 300, "{}", r.body);
    // a bot paid by use, with no key set: its letters stay in its queue
    let data = dir.path().join("data");
    let db = rusqlite::Connection::open(data.join("aibd.sqlite")).unwrap();
    let set_to = "UPDATE seat_meta SET provider = 'grokapi' WHERE seat_id = ?1";
    assert_eq!(db.execute(set_to, [&a]).unwrap(), 1);
    let letters = || {
        let c = rusqlite::Connection::open(data.join(aib_store::MESSAGES_FILE)).unwrap();
        let q = "SELECT coalesce(body, '') || item FROM messages WHERE
            json_extract(item, '$.auto') = 'timed_sentence'
            AND json_extract(item, '$.post_id') IS NOT NULL";
        let mut q = c.prepare(q).unwrap();
        let rows = q.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap()
    };
    let pause = |on: bool| {
        let seats = if on {
            json!({ (a.clone()): {"bot": "grokapi", "since": 1} })
        } else {
            json!({})
        };
        let to = data.join(aibd::bot::loop_guard::FILE);
        std::fs::write(to, json!({ "seats": seats }).to_string()).unwrap();
    };
    let words = json!({"seat_id": a, "every_min": 60, "text": "tick-pear", "pay": true});
    set(&d, &cred, words).await;
    pause(true);
    for hour in 1..=8 {
        look(hour * 60 + 1).await;
    }
    let t = row(&d, &cred, &a).await;
    assert_eq!(letters().len(), 0, "reason: put_in_a_paused_bots_queue {t}");
    assert_eq!(t["waits"], "bot_paused", "{t}");
    // it goes on: one, and it says how many it stands for
    pause(false);
    look(8 * 60 + 2).await;
    let l = letters();
    assert_eq!(l.len(), 1, "reason: not_one_letter {l:?}");
    assert!(l[0].contains("錯過 8 次"), "reason: missed_not_said {l:?}");
    // that one does not go out, for whatever reason: none is put behind it, also by a sentence set
    // after this one was stopped
    for hour in 9..=17 {
        look(hour * 60 + 5).await;
    }
    let t = row(&d, &cred, &a).await;
    assert_eq!(letters().len(), 1, "reason: letters_pile_up {t}");
    assert_eq!(t["waits"], "letter_queued", "{t}");
    let r = act(&d, &cred, &json!({"type": "seat_tick_clear", "seat_id": a})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let words = json!({"seat_id": a, "every_min": 60, "text": "tick-fig", "pay": true});
    set(&d, &cred, words).await;
    look(61).await;
    assert_eq!(letters().len(), 1, "reason: put_behind_another");
    d.shutdown().await;
}
