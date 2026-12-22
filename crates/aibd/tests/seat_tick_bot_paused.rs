#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A timed sentence to a bot whose letters stand still: paused by the loop guard until the
//! person's 「繼續」, or with nothing set up to carry them. However many rounds come meanwhile,
//! one letter at most lies there: all of them would go at once after, and a bot paid by use costs
//! for each. The clock is the test's ([`aibd::seat_tick::test_look`]); the owner's key is a made-up
//! one that always says yes; no bot is asked anything.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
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
    v["type"] = json!("seat_tick_set");
    let r = act(d, cred, &v).await;
    assert_eq!(r.code, 202, "reason: owner_not_asked {}", r.body);
    v["ticket"] = r.json["ticket"].clone();
    for _ in 0..100 {
        if act(d, cred, &v).await.code == 200 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: set_never_taken {v}");
}

async fn look(minutes: i64) {
    let rt = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || aibd::seat_tick::test_look(&rt, minutes * 60))
        .await
        .unwrap();
}

/// A bot's seat as `seats.rs` `bot_open` writes it: a record, and nothing that runs.
fn bot_seat(store: &aib_store::Store, id: &str, provider: &str, cwd: &std::path::Path) {
    let now = aibd::sessions::now_rfc3339();
    let seat = aib_store::Seat {
        seat_id: id.into(),
        name: "bot".into(),
        state: "CREATED".into(),
        revision: 1,
        created_at: now.clone(),
        updated_at: now.clone(),
    };
    let meta = aib_store::SeatMeta {
        seat_id: id.into(),
        provider: provider.into(),
        role: None,
        cwd: cwd.to_str().unwrap().into(),
        model: None,
        model_pinned: false,
        resume_id: None,
        project_uid: None,
        persona_uid: Some("un0eba".into()),
        brain_route: None,
        updated_at: now.clone(),
        mode: Some("safe".into()),
        axis_id: None,
        cabin: None,
    };
    let event = aib_store::NewEvent {
        event_id: format!("ev_{id}"),
        aggregate_type: "seat".into(),
        aggregate_id: id.into(),
        sequence: 1,
        event_type: "seat.opened".into(),
        correlation_id: None,
        occurred_at: now,
        payload: json!({"seat_id": id, "provider": provider, "bot": true}),
    };
    store
        .create_seat_with_meta(seat, meta, event, None, 201, json!({}))
        .unwrap();
}

/// The timed letters that lie there for `seat`, not sent yet.
fn lying(db: &aib_store::MessageDb, seat: &str) -> usize {
    let rows = db.open_to(&format!("seat:{seat}"), 100).unwrap();
    rows.iter()
        .filter(|r| r.item["auto"] == aibd::seat_tick::AUTO_TICK && r.item["status"] == "queued")
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn rounds_of_a_bot_whose_letters_stand_still_do_not_pile_up() {
    const PAUSED: &str = "seat_1111111111111111";
    const UNSET: &str = "seat_2222222222222222";
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aibd::owner_ok::set_presence(Arc::new(Signs), Arc::new(Open));
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    for name in ["aib-schedule", aibd::duet_mailbox::PLUGIN] {
        let r = act(
            &d,
            &cred,
            &json!({"type": "plugin_set", "name": name, "on": true}),
        )
        .await;
        assert_eq!(r.code, 200, "{}", r.body);
    }
    let data = harness::data_path(dir.path());
    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
    let db = aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap();
    // one paid by use and paused by the loop guard; one with no mailbox set up to carry its letters
    bot_seat(&store, PAUSED, "grokapi", dir.path());
    bot_seat(&store, UNSET, aibd::bot::DUET, dir.path());
    let mut p = aibd::bot::loop_guard::Paused::default();
    let since = aibd::bot::loop_guard::Pause {
        bot: "grokapi".into(),
        since: 1,
    };
    p.seats.insert(PAUSED.into(), since);
    p.save(&data).unwrap();
    for (seat, pay) in [(PAUSED, true), (UNSET, false)] {
        let r = act(
            &d,
            &cred,
            &json!({"type": "thread_open", "title": "排程",
                "members": [{"seat": seat, "role": "author"}]}),
        )
        .await;
        assert_eq!(r.code, 201, "{}", r.body);
        set(
            &d,
            &cred,
            json!({"seat_id": seat, "every_min": 30, "text": "tick-plum", "pay": pay}),
        )
        .await;
    }

    // the first round puts one letter in the box of a bot that is not paused
    look(1).await;
    look(31).await;
    assert_eq!(lying(&db, UNSET), 1, "reason: no_letter_at_all");

    // a night of it
    for m in (35..=8 * 60).step_by(5) {
        look(m).await;
    }
    let (paused, unset) = (lying(&db, PAUSED), lying(&db, UNSET));
    assert!(
        paused <= 1 && unset <= 1,
        "reason: letters_pile_up paused={paused} not_set_up={unset}"
    );

    // 「繼續」: its sentence goes on, one letter for all that was missed
    aibd::bot::loop_guard::resume(&data, PAUSED).unwrap();
    look(8 * 60 + 1).await;
    look(8 * 60 + 32).await;
    let said = db.open_to(&format!("seat:{PAUSED}"), 100).unwrap();
    let said = said
        .iter()
        .filter(|r| r.item["auto"] == aibd::seat_tick::AUTO_TICK);
    assert_eq!(said.count(), 1, "reason: not_one_after_the_pause");
    d.shutdown().await;
}
