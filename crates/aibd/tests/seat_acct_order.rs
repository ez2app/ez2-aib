#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! IFACE-seat-account-order-08de5-1128 r2, retired by 9ad07 12-15 (乙): a seat's own account is
//! whose money it spends, so it is chosen only with the owner's fingerprint (seat_acct_pin,
//! tests/seat_acct_pin.rs). An order a book already keeps is still read and listed; an open that
//! sends `account_order` still opens, on the family's order, and says the order was not taken;
//! the act without a fingerprint is gone; an archived seat's kept order goes with it. Its own
//! binary: it sets this process's AIB home (EZ2_AIB_HOME) with the account-relay plugin on and
//! the shared fixture's book.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn book(home: &std::path::Path) -> Value {
    serde_json::from_slice(
        &std::fs::read(home.join("state").join("accounts").join("book.json")).unwrap(),
    )
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_s_kept_order_is_read_and_an_open_with_one_says_it_was_not_taken() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(home.join("state").join("accounts")).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", true).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/seat_acct_order.json")).unwrap();
    std::fs::write(
        home.join("state").join("accounts").join("book.json"),
        serde_json::to_vec(&fixture["book"]).unwrap(),
    )
    .unwrap();

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    // the list says each seat's own order, as used
    let r = act(&d, &page, json!({"type": "acct_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["seat_orders"]["s_custom"]["order"],
        json!(["codex:b2", "codex:first", "codex:a1"]),
        "reason: seat_orders_not_listed {}",
        r.body
    );

    // an open that sends an order: it opens on the family's order, the order not taken, said
    let open = |order: Value, key: &str| {
        json!({"type": "seat_open", "provider": "claude", "mode": "safe",
               "persona_uid": "un0eba", "idem_key": key, "account_order": order})
    };
    let r = act(&d, &page, open(json!(["claude:c3"]), "so-1")).await;
    assert_eq!(r.code, 201, "reason: retired_order_refused_open {}", r.body);
    assert_eq!(
        r.json["warn"], "account_order_retired",
        "reason: retired_order_not_said {}",
        r.body
    );
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let session = r.json["session"]["id"].as_str().map(str::to_owned);
    let b = book(&home);
    assert!(
        b["seat_order"].get(&seat).is_none(),
        "reason: retired_order_taken {b}"
    );
    // on the family's order: its first account, which the book keeps as no entry
    // (account_relay::assign_in writes only an account other than the first)
    assert!(
        b["seats"].get(&seat).is_none(),
        "reason: retired_order_taken {b}"
    );
    // an order naming no account: the same, no refusal
    let r = act(&d, &page, open(json!(["claude:zz"]), "so-2")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    assert_eq!(r.json["warn"], "account_order_retired", "{}", r.body);
    let other = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    if let Some(s) = r.json["session"]["id"].as_str() {
        let _ = d
            .call("DELETE", &format!("/api/v1/sessions/{s}"), None, None)
            .await;
    }
    // the act without a fingerprint is gone; nothing written
    let before = book(&home);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_acct_order", "seat_id": seat, "ids": ["claude:c3"]}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (400, Some("unknown_act_type")),
        "reason: unfingerprinted_order_act_kept {}",
        r.body
    );
    assert_eq!(book(&home), before, "reason: retired_act_wrote");

    // an order a book kept from before: still read, and it goes with the seat when archived
    let mut b = book(&home);
    b["seat_order"][&seat] = json!(["claude:c3"]);
    b["seat_order"][&other] = json!(["claude:c3"]);
    std::fs::write(
        home.join("state").join("accounts").join("book.json"),
        serde_json::to_vec(&b).unwrap(),
    )
    .unwrap();
    let r = act(&d, &page, json!({"type": "acct_list"})).await;
    assert_eq!(
        r.json["seat_orders"][&seat]["order"],
        json!(["claude:c3", "claude:first"]),
        "reason: kept_order_not_read {}",
        r.body
    );
    if let Some(s) = session {
        let _ = d
            .call("DELETE", &format!("/api/v1/sessions/{s}"), None, None)
            .await;
    }
    let r = act(
        &d,
        &page,
        json!({"type": "seat_archive", "seat_id": seat, "idem_key": "so-arch"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let b = book(&home);
    assert!(
        b["seat_order"].get(&seat).is_none(),
        "reason: archived_order_kept {b}"
    );
    assert!(
        b["seat_order"].get(&other).is_some(),
        "reason: other_seat_cleared {b}"
    );
    d.shutdown().await;
}
