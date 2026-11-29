#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! IFACE-seat-account-order-08de5-1128 r2 (council seatacct; Andy 21:27 / 21:50): the built-in
//! page opens a seat with its own account order, changes it later, and the seat's order goes when
//! the seat is archived; a user folder page may not, an order naming no account is refused before
//! a seat is made. Its own binary: it sets this process's AIB home (EZ2_AIB_HOME) with the
//! account-relay plugin on and the shared fixture's book.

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
async fn a_seat_s_own_account_order_is_set_by_the_page_and_goes_with_the_seat() {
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

    // an order naming no account of the brand: refused before a seat is made
    let seats_before = d.call("GET", "/api/v1/seats", None, None).await.json["seats"]
        .as_array()
        .map_or(0, Vec::len);
    let open = |order: Value, key: &str| {
        json!({"type": "seat_open", "provider": "claude", "mode": "safe",
               "persona_uid": "un0eba", "idem_key": key, "account_order": order})
    };
    let r = act(&d, &page, open(json!(["claude:zz"]), "so-bad")).await;
    assert_eq!(
        (r.code, r.json["reason"].as_str()),
        (400, Some("order_changed")),
        "reason: unknown_account_opened {}",
        r.body
    );
    let seats_after = d.call("GET", "/api/v1/seats", None, None).await.json["seats"]
        .as_array()
        .map_or(0, Vec::len);
    assert_eq!(
        seats_before, seats_after,
        "reason: refused_open_made_a_seat"
    );

    // opened with its own order: kept, and its first account is the one it uses
    let r = act(&d, &page, open(json!(["claude:c3"]), "so-1")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let session = r.json["session"]["id"].as_str().map(str::to_owned);
    let b = book(&home);
    assert_eq!(
        b["seats"][&seat], "claude:c3",
        "reason: open_ignores_seat_order {b}"
    );
    assert_eq!(b["seat_order"][&seat], json!(["claude:c3"]), "{b}");

    // a user folder page may not change it; an unknown seat is 404
    let user = d.page_form(true, "&to=user").await;
    let set = |ids: Value| json!({"type": "seat_acct_order", "seat_id": seat, "ids": ids});
    let r = act(&d, &user, set(json!(["claude:first"]))).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("page_only")),
        "reason: user_page_set_seat_order {}",
        r.body
    );
    let r = act(
        &d,
        &page,
        json!({"type": "seat_acct_order", "seat_id": "nope", "ids": ["claude:first"]}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["reason"].as_str()),
        (404, Some("seat_not_found")),
        "{}",
        r.body
    );

    // the built-in page changes it (no fingerprint), said as an event; null goes back
    let r = act(&d, &page, set(json!(["claude:first"]))).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["order"],
        json!(["claude:first", "claude:c3"]),
        "{}",
        r.body
    );
    let ev = d
        .call("GET", "/api/v1/events?limit=500", Some(&page), None)
        .await;
    assert!(
        ev.json["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["type"] == "account.seat_ordered"),
        "reason: seat_order_not_journalled {}",
        ev.body
    );
    let r = act(&d, &page, set(Value::Null)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        book(&home)["seat_order"].get(&seat).is_none(),
        "reason: not_cleared"
    );

    // archived: its order goes with it
    let r = act(&d, &page, set(json!(["claude:c3"]))).await;
    assert_eq!(r.code, 200, "{}", r.body);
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
    assert!(
        book(&home)["seat_order"].get(&seat).is_none(),
        "reason: archived_order_kept {}",
        book(&home)
    );
    d.shutdown().await;
}
