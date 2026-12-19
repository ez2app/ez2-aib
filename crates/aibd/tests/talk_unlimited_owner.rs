#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 「全不設限」 through the owner (Andy 12-19, DESIGN-talk-open-18992-1219-r2): a start takes the
//! signed level its data folder keeps, also when the level was asked for before the owner check
//! was there; at it the same words, and a seat whose account is almost full, are what stops;
//! closing it asks no fingerprint; opening it needs the owner's yes for these very times.
//!
//! One test in its own binary: the level and the owner are the whole process's. It waits one
//! minute for the conversation's own pace.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Answers every window `yes`, counts them, and signs with the message itself.
struct Owner {
    asked: Arc<AtomicUsize>,
    yes: Arc<AtomicBool>,
}

impl Owner {
    fn answer(&self) -> Result<(), &'static str> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        if self.yes.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("touch_denied")
        }
    }
}

impl aibd::touch::Presence for Owner {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.answer()
    }
    fn ask_until_keep(
        &self,
        _reason: &str,
        msg: &[u8],
        _limit: Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        self.answer()?;
        *keep = msg.to_vec();
        Ok(())
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        !sig.is_empty() && sig == msg
    }
    fn signs(&self) -> bool {
        true
    }
}

/// Lets every window open.
struct Gate;

impl aibd::owner_ok::WindowGate for Gate {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

/// The window answers on its own thread: wait until `want` windows were answered.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            // the answer is written just after the presence returns
            tokio::time::sleep(Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn set(level: &str) -> Value {
    json!({"type": "talk_limit_set", "level": level})
}

fn back(first: &Value) -> Value {
    json!({"type": "talk_limit_set", "level": "unlimited",
        "at": first["at"], "until": first["until"], "ticket": first["ticket"]})
}

/// The cards of `kind` the page reads now.
async fn cards(d: &Daemon, page: &str, kind: &str) -> Vec<Value> {
    let r = d.call("GET", "/api/v1/slots", Some(page), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["slots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == kind)
        .cloned()
        .collect()
}

/// The account book: a key on the family's first account, its cap and what it spent.
fn book(home: &std::path::Path, spent: f64) {
    let b = json!({"accounts": [], "key_caps_usd": {"claude:first": 100.0},
        "key_spent_usd": {"claude:first": spent}});
    std::fs::write(
        home.join("state").join("accounts").join("book.json"),
        serde_json::to_vec(&b).unwrap(),
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_opens_it_and_only_the_same_words_or_a_full_account_stop() {
    let (asked, yes) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicBool::new(true)),
    );
    aibd::owner_ok::set_presence(
        Arc::new(Owner {
            asked: asked.clone(),
            yes: yes.clone(),
        }),
        Arc::new(Gate),
    );
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(home.join("state").join("accounts")).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);

    // the signed level a run before kept
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let (until, said) = aibd::touch::hour_of(now() + aibd::talk_limit::DAYS_7 - 3600);
    let at = until - aibd::talk_limit::DAYS_7 + 60;
    let words = aibd::talk_limit::words(&said);
    let signed = aibd::owner_ok::binding(
        "kept-1",
        &aibd::talk_limit::ask_of(at, until, &words, "page:00".into()),
    );
    let kept = aibd::talk_limit::Open {
        at,
        until,
        by: "page:00".into(),
        ticket: "kept-1".into(),
        words,
        sig: signed.iter().map(|b| format!("{b:02x}")).collect(),
    };
    let level = aibd::talk_limit::Level::Unlimited;
    aibd::talk_limit::write_as(&data, level, "page:00", at, None, Some(&kept)).unwrap();
    // TO9: asked for before the start has settled the owner check
    assert_eq!(
        aibd::seat_send::level(),
        aibd::talk_limit::Level::Standard,
        "reason: open_before_the_check"
    );

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &page, json!({"type": "talk_limit_status"})).await;
    assert_eq!(
        r.json["level"], "unlimited",
        "reason: signed_level_not_taken {}",
        r.body
    );
    assert_eq!(
        (r.json["since"].as_u64(), r.json["until"].as_u64()),
        (Some(at), Some(until)),
        "{}",
        r.body
    );
    assert_eq!(r.json["offered"], true, "{}", r.body);
    for k in [
        "seat_per_hour",
        "cabin_per_hour",
        "round_limit",
        "thread_quiet_limit",
        "dropped",
    ] {
        assert!(r.json[k].is_null(), "reason: {k}_said {}", r.body);
    }

    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (c, _) = d.open_as("codex", "safe", &seat_dir(dir.path(), "c")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let letter = |text: &str| json!({"type": "seat_send", "to": b, "text": text});
    let went = |r: &Reply| r.code == 200 || r.code == 202;

    // TO30: the same words a fourth time are not sent, and the seat reads why; others go
    for i in 0..3 {
        let r = act(&d, &ta, letter("我這邊看完了。")).await;
        assert!(went(&r), "reason: {i} {}", r.body);
    }
    let r = act(&d, &ta, letter(" 我這邊看完了")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (429, Some(aibd::talk_same::CODE)),
        "reason: same_words_sent {}",
        r.body
    );
    assert_eq!(r.json["message"], aibd::talk_same::WORDS, "{}", r.body);
    let r = act(&d, &ta, letter("第二份也看完了。")).await;
    assert!(went(&r), "reason: new_words_held {}", r.body);

    // a conversation: aibd's own mark is not a sender's to write
    let open = |title: &str| {
        json!({"type": "thread_open", "title": title, "members": [{"seat": a, "role": "author"},
            {"seat": b, "role": "reviewer"}, {"seat": c, "role": "reviewer"}]})
    };
    let r = act(&d, &page, open("長討論")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let long = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let post = |t: &str, body: &str| json!({"type": "thread_send", "thread_id": t, "body": body});
    let mut marked = post(&long, "帶記號");
    marked["words_sha"] = json!("00");
    let r = act(&d, &ta, marked).await;
    assert_eq!(r.code, 400, "reason: sender_wrote_the_mark {}", r.body);
    for i in 0..aibd::threads::QUIET_LIMIT {
        let r = act(&d, &ta, post(&long, &format!("第 {i} 點"))).await;
        assert_eq!(r.code, 201, "{i} {}", r.body);
    }
    let posted = Instant::now();

    // another conversation: the same words a fourth time
    let r = act(&d, &page, open("短討論")).await;
    let short = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    for i in 0..3 {
        let r = act(&d, &ta, post(&short, "同意。")).await;
        assert_eq!(r.code, 201, "reason: {i} {}", r.body);
    }
    let r = act(&d, &ta, post(&short, "同意")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (429, Some(aibd::talk_same::CODE)),
        "reason: same_words_posted {}",
        r.body
    );

    // TO40, TO47: the account of `b` at 96% of its cap, `c`'s of another brand not
    book(&home, 96.0);
    let r = act(&d, &ta, letter("第三份")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str(), r.json["why"].as_str()),
        (429, Some(aibd::talk_brim::CODE), Some("key")),
        "reason: sent_to_a_full_account {}",
        r.body
    );
    assert!(
        r.json["retry_after"].is_null(),
        "reason: time_made_up {}",
        r.body
    );
    let call = |to: Value, body: &str| json!({"type": "thread_send", "thread_id": short, "to": to, "body": body});
    let r = act(&d, &ta, call(json!([b, c]), "兩位看一下")).await;
    assert_eq!(r.code, 201, "reason: one_full_held_all {}", r.body);
    assert_eq!(
        r.json["not_woken"],
        json!([{"seat": b, "why": "key", "until": null}]),
        "reason: not_woken_not_said {}",
        r.body
    );
    let r = act(&d, &ta, call(json!([b]), "只叫這一位")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (429, Some(aibd::talk_brim::CODE)),
        "reason: posted_with_none_to_wake {}",
        r.body
    );
    // a person's call goes as ever
    let r = act(&d, &page, call(json!([b]), "我來叫")).await;
    assert_eq!(r.code, 201, "reason: person_held {}", r.body);
    assert!(r.json["not_woken"].is_null(), "{}", r.body);

    // TO46, TO20: 「照樣繼續」 on its card, the built-in page alone
    let up = cards(&d, &page, "talk.brimming").await;
    assert_eq!(up.len(), 1, "reason: no_card {up:?}");
    let press = json!({"type": "talk_go_on", "card_id": up[0]["card_id"]});
    for (who, cred) in [("seat", &ta), ("user_page", &user)] {
        let r = act(&d, cred, press.clone()).await;
        // a seat does not know the act at all; the page of a user folder is refused it
        assert!(
            matches!(r.code, 400 | 403),
            "reason: {who}_let_it_go_on {}",
            r.body
        );
    }
    let still = cards(&d, &page, "talk.brimming").await;
    assert_eq!(still.len(), 1, "reason: card_gone_without_a_press");
    let r = act(&d, &page, press.clone()).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(&d, &page, press).await;
    assert_eq!(r.code, 404, "reason: card_pressed_twice {}", r.body);
    let r = act(&d, &ta, letter("第三份")).await;
    assert!(went(&r), "reason: press_not_kept {}", r.body);
    // at its cap no press helps
    book(&home, 100.0);
    let r = act(&d, &ta, letter("第四份")).await;
    assert_eq!(r.code, 429, "reason: let_on_past_the_cap {}", r.body);
    let up = cards(&d, &page, "talk.brimming").await;
    assert_eq!(up[0]["actions"], json!(["later"]), "reason: dead_button");
    // the person sees to the account and no letter comes: the card goes as the page reads
    book(&home, 10.0);
    let up = cards(&d, &page, "talk.brimming").await;
    assert!(up.is_empty(), "reason: card_stays_with_room_again {up:?}");
    book(&home, 100.0);

    // TO14: past the conversation's twenty with no person, once its minute is over
    tokio::time::sleep(Duration::from_secs(61).saturating_sub(posted.elapsed())).await;
    let r = act(&d, &ta, post(&long, "第二十一點")).await;
    assert_eq!(
        r.code, 201,
        "reason: conversation_stopped_at_twenty {}",
        r.body
    );

    // TO4, TO17: a person closes it, no window; the conversations count from here
    let r = act(&d, &page, set("standard")).await;
    assert_eq!(
        (r.code, r.json["from"].as_str()),
        (200, Some("unlimited")),
        "reason: closing_asked {}",
        r.body
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    let r = act(&d, &ta, post(&long, "第二十二點")).await;
    assert_eq!(
        r.code, 201,
        "reason: closing_stopped_the_conversation {}",
        r.body
    );
    let file: Value = serde_json::from_slice(
        &std::fs::read(data_path(dir.path()).join(aibd::talk_limit::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(file["level"], "standard");
    assert!(
        file["quiet_from"].is_i64() && file["sig"].is_null(),
        "{file}"
    );
    // TO48: the same words and the full account stop nothing at the three other levels
    let r = act(&d, &ta, letter("我這邊看完了。")).await;
    assert!(went(&r), "reason: standard_held_it {}", r.body);

    // TO1, TO3: opening it asks; nothing moves before the yes, and only for these times
    for (who, cred) in [("seat", &ta), ("user_page", &user)] {
        let r = act(&d, cred, set("unlimited")).await;
        assert_eq!(r.code, 403, "reason: {who}_asked_for_it {}", r.body);
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "reason: window_for_another"
    );
    let first = act(&d, &page, set("unlimited")).await;
    assert_eq!(first.code, 202, "reason: no_window {}", first.body);
    answered(&asked, 1).await;
    assert_eq!(
        aibd::seat_send::level(),
        aibd::talk_limit::Level::Standard,
        "reason: open_without_the_ticket"
    );
    let mut longer = back(&first.json);
    longer["until"] = json!(first.json["until"].as_u64().unwrap() + 3600);
    let r = act(&d, &page, longer).await;
    assert_eq!(r.code, 400, "reason: longer_taken {}", r.body);
    let mut earlier = back(&first.json);
    earlier["at"] = json!(first.json["at"].as_u64().unwrap() - 1);
    let r = act(&d, &page, earlier).await;
    assert!(
        r.code == 400 || r.code == 403,
        "reason: other_times_taken {}",
        r.body
    );
    let r = act(&d, &page, back(&first.json)).await;
    assert_eq!(r.code, 200, "reason: yes_not_taken {}", r.body);
    assert_eq!(r.json["level"], "unlimited", "{}", r.body);
    assert_eq!(r.json["until"], first.json["until"]);
    let r = act(&d, &page, back(&first.json)).await;
    assert_eq!(r.code, 403, "reason: ticket_used_twice {}", r.body);

    // closing it counts though the file cannot be written, and says so
    let kept = data_path(dir.path()).join(aibd::talk_limit::FILE);
    std::fs::remove_file(&kept).unwrap();
    std::os::unix::fs::symlink(dir.path().join("elsewhere"), &kept).unwrap();
    let r = act(&d, &page, set("wide")).await;
    assert_eq!(
        (r.code, r.json["reason"].as_str()),
        (500, Some(aibd::talk_limit::CLOSED_NOT_KEPT)),
        "reason: not_kept_not_said {}",
        r.body
    );
    assert_eq!(
        aibd::seat_send::level(),
        aibd::talk_limit::Level::Wide,
        "reason: open_since_the_file_is_not_written"
    );
    std::fs::remove_file(&kept).unwrap();

    // TO50: a move waits for the one before it, from the level it reads to the file (afb95 L1)
    act(&d, &page, set("off")).await;
    let before = aibd::talk_limit::turn().await;
    {
        let press = act(&d, &page, set("wide"));
        tokio::pin!(press);
        let early = tokio::time::timeout(Duration::from_millis(700), &mut press).await;
        assert!(early.is_err(), "reason: moved_out_of_turn");
        assert_eq!(
            aibd::seat_send::level(),
            aibd::talk_limit::Level::Off,
            "reason: memory_moved_out_of_turn"
        );
        drop(before);
        let r = press.await;
        assert_eq!(r.code, 200, "reason: never_its_turn {}", r.body);
        assert_eq!(r.json["from"], "off", "{}", r.body);
    }

    // TO2: a no leaves it as it was (last: a no cools the next window)
    act(&d, &page, set("wide")).await;
    yes.store(false, Ordering::SeqCst);
    let first = act(&d, &page, set("unlimited")).await;
    assert_eq!(first.code, 202, "{}", first.body);
    answered(&asked, 2).await;
    let r = act(&d, &page, back(&first.json)).await;
    assert_eq!(r.code, 403, "reason: a_no_opened_it {}", r.body);
    assert_eq!(aibd::seat_send::level(), aibd::talk_limit::Level::Wide);

    aibd::seat_token::tokens().revoke(&a);
    d.shutdown().await;
}
