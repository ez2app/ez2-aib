#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權, taken back in the middle of a turn (afb95 12-19 M2, L2): the person was told it goes
//! when the turn ends, so an aibd that closes or is killed before that takes it back at its next
//! start, for a raise with a time and for one kept for good; a page carried over the update is
//! told what to confirm, not only refused.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, Daemon};
use owner::{
    act, data_of, in_a_turn, keep_conversation, mode_of, perm_base, raise, rows, say, settled, sql,
    starts, until_mode, until_raise, Owner,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

/// The seats still to go down.
fn owed(data: &Path) -> i64 {
    let c = rusqlite::Connection::open(data.join("messages.sqlite")).unwrap();
    c.query_row("SELECT count(*) FROM perm_lower", [], |r| r.get(0))
        .unwrap()
}

/// `cred` is a pairing of the aibd before this one.
fn carried(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let at = aibd::pair_carry::now_unix() - 5;
    let doc = aibd::pair_carry::document(&list, &"0".repeat(64), &running, at);
    let path = aibd::pair_carry::path(&data_of(dir));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn taken_back_in_a_turn_is_taken_back_though_aibd_ends_first() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let wa = seat_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    let mut page = d.page(true).await;
    let (a, _) = d.open("safe", &wa).await;
    keep_conversation(&claude, &wa).await;
    let back = json!({"type": "perm_raise_back", "seat_id": a});
    let again = |k: &str| json!({"type": "seat_restart", "seat_id": a, "idem_key": k});

    for (n, (hold, killed, ends)) in [
        ("always", false, "kept"),
        ("always", true, "kept"),
        ("1h", false, "taken_back"),
        ("1h", true, "taken_back"),
    ]
    .into_iter()
    .enumerate()
    {
        let yes = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": hold});
        let r = raise(&d, &o, &page, &yes).await;
        assert_eq!(r.code, 200, "{}", r.body);
        until_mode(&d, &a, "dgrs", "not_raised").await;
        let open = if hold == "1h" { "on" } else { "none" };
        until_raise(&d, &page, &a, open).await;
        settled(&a).await;
        in_a_turn(&d, &page, &a, &wa).await;
        let r = act(&d, &page, back.clone()).await;
        assert_eq!(r.json["state"], "at_turn_end", "{}", r.body);
        assert!(
            r.json["back_by"].as_i64().is_some(),
            "reason: no_latest_time {}",
            r.body
        );
        assert_eq!(mode_of(&d, &a).await, "dgrs", "reason: cut_off_in_its_turn");
        assert_eq!(owed(&data), 1, "reason: promised_in_memory_only");
        let later = d.page(true).await;
        d.shutdown().await;
        assert_eq!(perm_base(&data, &a), "safe", "reason: left_high_{hold}");
        if killed {
            // as a kill leaves it: nothing written back
            sql(&data, "aibd.sqlite", "UPDATE seat_meta SET mode = 'dgrs'");
            sql(
                &data,
                "messages.sqlite",
                &format!(
                    "UPDATE seat_perm SET base = 'dgrs';
                     UPDATE perm_raise SET state = 'on' WHERE state = 'parked';
                     INSERT OR REPLACE INTO perm_lower SELECT seat_id, base, items, 'taken_back', 1
                       FROM (SELECT '{a}' AS seat_id, from_base AS base, from_items AS items
                             FROM perm_raise ORDER BY rowid DESC LIMIT 1);"
                ),
            );
        }
        carried(dir.path(), &later);
        let before = starts(&wa).len();
        d = Daemon::start(dir.path()).await;
        assert_eq!(
            mode_of(&d, &a).await,
            "safe",
            "reason: never_taken_back_{n}"
        );
        assert_eq!(perm_base(&data, &a), "safe", "reason: row_high_{n}");
        assert_eq!(rows(&data, &a).last().unwrap().1, ends, "reason: said_{n}");
        assert_eq!(owed(&data), 0, "reason: still_owed_{n}");

        // the page of before the update: what to confirm, for each of its acts
        for t in ["perm_raise_back", "perm_raise_refuse", "perm_raise_list"] {
            let r = act(&d, &later, json!({"type": t, "seat_id": a})).await;
            assert_eq!(
                (r.code, &r.json["reconfirm_act"]),
                (403, &Value::from("perm_raise")),
                "reason: only_refused_{t} {}",
                r.body
            );
        }
        page = d.page(true).await;
        let mut up = false;
        for i in 0..100 {
            // aibd starts it by itself where the stop was seen, else the person does
            if starts(&wa).len() > before
                || act(&d, &page, again(&format!("k-{n}-{i}"))).await.code == 200
            {
                up = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(up, "reason: not_started_low_{n}");
        settled(&a).await;
        say(&d, &page, &a, &wa, "回合做完").await;
    }
    d.shutdown().await;
}
