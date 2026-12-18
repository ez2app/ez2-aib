#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! MN2 / MN10 (r46 DESIGN-msg-need-wake r2 §1 A1, afb95 REVIEW §5-1 M1): a letter on hold is sent
//! again only by the person's page, never by a seat's token; sent on to another seat it is judged
//! as its original sender: a safe seat's letter does not go to a dgrs seat and stays on hold, to
//! another safe seat it goes, its sender unchanged. Its own process: the dgrs input switch is
//! process-wide.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::MessageDb;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

fn held_row(from: &str, to: &str) -> aib_store::MessageRow {
    let mut r = aibd::seat_send::queued_row(from, to, Some("safe"), "請做這件", "s").unwrap();
    for (k, v) in [
        ("status", json!("hold_human")),
        ("failed", json!(true)),
        ("failed_code", json!("seat_input_closed")),
        ("hold_why", json!("seat_input_closed")),
        ("delivery", json!("refused")),
    ] {
        r.item.insert(k.into(), v);
    }
    r
}

fn status(db: &MessageDb, id: &str) -> Value {
    db.get(id).unwrap().unwrap().item["status"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_letter_is_sent_again_by_the_page_only_and_never_past_its_senders_rules() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    aibd::seat_input::set_dgrs_input(true);
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (c, _) = d.open("dgrs", &seat_dir(dir.path(), "c")).await;
    let (e, _) = d.open("safe", &seat_dir(dir.path(), "e")).await;
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let page = d.page(true).await;
    let db = MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
    let release = |id: &str, to: Option<&str>| {
        let mut v = json!({"type": "message_release", "message_id": id});
        if let Some(t) = to {
            v["to"] = json!(t);
        }
        v.to_string()
    };

    // MN2: a seat's token does not send a held letter again
    let one = held_row(&a, &b);
    let one_id = one.message_id.clone();
    db.insert(one).unwrap();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&release(&one_id, None)),
        )
        .await;
    assert!(r.code >= 400, "reason: seat_released {}", r.body);
    assert_eq!(status(&db, &one_id), "hold_human", "reason: seat_released");

    // MN10 / M1: a safe seat's letter is not sent on to a dgrs seat; it stays on hold
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&release(&one_id, Some(&c))),
        )
        .await;
    assert_eq!(r.code, 403, "reason: sent_on_to_dgrs {}", r.body);
    assert_eq!(r.json["code"], "release_refused", "{}", r.body);
    assert_eq!(r.json["why"], "safe_cannot_send_to_dgrs", "{}", r.body);
    assert_eq!(
        status(&db, &one_id),
        "hold_human",
        "reason: sent_on_to_dgrs"
    );

    // the page sends it again to its own seat: out of hold
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&release(&one_id, None)),
        )
        .await;
    assert_eq!(r.code, 200, "reason: page_not_released {}", r.body);
    assert_ne!(
        status(&db, &one_id),
        "hold_human",
        "reason: page_not_released"
    );
    // a letter not on hold is not released again
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&release(&one_id, None)),
        )
        .await;
    assert_eq!(r.code, 409, "reason: released_twice {}", r.body);

    // sent on to another safe seat: a new letter from the same sender; the old one superseded
    let two = held_row(&a, &b);
    let two_id = two.message_id.clone();
    db.insert(two).unwrap();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&release(&two_id, Some(&e))),
        )
        .await;
    assert_eq!(r.code, 200, "reason: not_sent_on {}", r.body);
    let new_id = r.json["message_id"].as_str().unwrap().to_owned();
    assert_ne!(new_id, two_id);
    let new = db.get(&new_id).unwrap().unwrap();
    assert_eq!(new.from_key, format!("seat:{a}"), "reason: sender_changed");
    assert_eq!(new.to_key, format!("seat:{e}"));
    assert_eq!(new.item["forwarded_from"], json!(two_id));
    let old = db.get(&two_id).unwrap().unwrap();
    assert_eq!(old.item["status"], "archived");
    assert_eq!(old.item["superseded_by"], json!(new_id));
    d.shutdown().await;
}
