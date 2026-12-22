#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! SPEC-host-plugin-seat-source A (Andy 12-15): a seat's own 算力來源 is whose money it
//! spends, so it is chosen from the built-in page only, with the owner's fingerprint for that
//! seat and that account. No ticket: asked, nothing changed; a ticket for another account: not
//! approved, nothing changed; an id not in the book: refused before any window; the one it has
//! already: nothing to do; back to the family's order the same way. The list says which one and
//! how it stands. Its own binary: it sets this process's AIB home and the owner (a fake presence
//! that says yes and counts) once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Says yes to every window, and counts them.
struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Lets every window open.
struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

/// The window answers on its own thread: wait until `n` windows were answered.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            // the answer is written just after the presence returns
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn pinned(home: &std::path::Path, seat: &str) -> Value {
    let b: Value = serde_json::from_slice(
        &std::fs::read(home.join("state").join("accounts").join("book.json")).unwrap(),
    )
    .unwrap();
    b["seat_order"][seat].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_s_own_account_changes_only_with_the_owners_ticket_for_it() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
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
    let r = act(
        &d,
        &page,
        json!({"type": "seat_open", "provider": "claude", "mode": "safe",
               "persona_uid": "un0eba", "idem_key": "pin-1"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let pin = |id: Value, ticket: Option<&str>| {
        let mut b = json!({"type": "seat_acct_pin", "seat_id": seat, "id": id});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b
    };

    // a user folder page cannot choose it
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, pin(json!("claude:c3"), None)).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("page_only")),
        "reason: user_page_pinned {}",
        r.body
    );
    // an id not in the book, or of another family: refused before any window
    for id in ["claude:zz", "codex:a1"] {
        let r = act(&d, &page, pin(json!(id), None)).await;
        assert_eq!(
            (r.code, r.json["reason"].as_str()),
            (404, Some("no_account")),
            "reason: unknown_account_asked {id} {}",
            r.body
        );
    }
    // none pinned, back to the order asked: nothing to do, no window
    let r = act(&d, &page, pin(Value::Null, None)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["nothing"],
        json!(true),
        "reason: nothing_asked {}",
        r.body
    );
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "reason: window_opened_for_nothing"
    );

    // no ticket: asked, nothing changed
    let r = act(&d, &page, pin(json!("claude:c3"), None)).await;
    assert_eq!(r.code, 202, "reason: pin_not_asked {}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    assert_eq!(pinned(&home, &seat), Value::Null, "reason: pinned_unasked");
    answered(&n, 1).await;
    // that ticket for another account: not approved, nothing changed
    let r = act(&d, &page, pin(json!("claude:first"), Some(&t))).await;
    assert_eq!(
        r.code, 403,
        "reason: ticket_for_other_account_passed {}",
        r.body
    );
    assert!(r.body.contains("owner_check_not_approved"), "{}", r.body);
    assert_eq!(
        pinned(&home, &seat),
        Value::Null,
        "reason: other_account_pinned"
    );

    // the account it was given for: pinned, the list says it waits for the next start
    let r = act(&d, &page, pin(json!("claude:c3"), None)).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 2).await;
    let r = act(&d, &page, pin(json!("claude:c3"), Some(&t))).await;
    assert_eq!(r.code, 200, "reason: approved_pin_refused {}", r.body);
    assert_eq!(
        pinned(&home, &seat),
        json!(["claude:c3"]),
        "reason: approved_pin_not_written"
    );
    let r = act(&d, &page, json!({"type": "acct_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let p = &r.json["seat_pinned"][&seat];
    assert_eq!(
        (p["id"].as_str(), p["label"].as_str(), p["state"].as_str()),
        (Some("claude:c3"), Some("第二"), Some("pin_next_start")),
        "reason: pin_not_listed {}",
        r.body
    );
    // the same again: nothing to do, no window
    let r = act(&d, &page, pin(json!("claude:c3"), None)).await;
    assert_eq!(r.json["nothing"], json!(true), "{}", r.body);
    assert_eq!(
        n.load(Ordering::SeqCst),
        2,
        "reason: window_opened_for_nothing"
    );

    // back to the family's order: the same fingerprint
    let r = act(&d, &page, pin(Value::Null, None)).await;
    assert_eq!(r.code, 202, "reason: unpin_not_asked {}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 3).await;
    let r = act(&d, &page, pin(Value::Null, Some(&t))).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        pinned(&home, &seat),
        Value::Null,
        "reason: unpin_not_written"
    );

    // Andy 12-22, its own order by dragging: the fingerprint is for the whole order
    let order = |ids: &[&str], now: bool, ticket: Option<&str>| {
        let mut b = json!({"type": "seat_acct_pin", "seat_id": seat, "ids": ids});
        if now {
            b["now"] = json!(true);
        }
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b
    };
    let asked = ["claude:c3", "claude:first"];
    // (a ticket of its own for each: one shown for another change is used up)
    for (at, ids, now) in [
        (4, ["claude:first", "claude:c3"], false),
        (5, ["claude:c3", "claude:first"], true),
    ] {
        let r = act(&d, &page, order(&asked, false, None)).await;
        assert_eq!(r.code, 202, "reason: order_not_asked {}", r.body);
        assert!(
            r.body.contains("第二 → 主帳號"),
            "reason: order_not_shown {}",
            r.body
        );
        let t = r.json["ticket"].as_str().unwrap().to_owned();
        answered(&n, at).await;
        let r = act(&d, &page, order(&ids, now, Some(&t))).await;
        assert_eq!(
            r.code, 403,
            "reason: ticket_for_other_order_passed {ids:?} {now} {}",
            r.body
        );
    }
    assert_eq!(
        pinned(&home, &seat),
        Value::Null,
        "reason: other_order_kept"
    );
    let r = act(&d, &page, order(&asked, false, None)).await;
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 6).await;
    let r = act(&d, &page, order(&asked, false, Some(&t))).await;
    assert_eq!(r.code, 200, "reason: approved_order_refused {}", r.body);
    assert_eq!(
        pinned(&home, &seat),
        json!(asked),
        "reason: order_not_written"
    );
    let r = act(&d, &page, json!({"type": "acct_list"})).await;
    assert_eq!(
        (
            &r.json["seat_orders"][&seat]["order"][0],
            &r.json["seat_pinned"][&seat]["id"]
        ),
        (&json!("claude:c3"), &json!("claude:c3")),
        "reason: order_not_listed {}",
        r.body
    );

    // Andy 12-22 「現在就換」: the window names what is stopped, and only its yes stops it; the same
    // conversation goes on, on the account chosen
    let runs = |r: &Reply| {
        r.json["seat_running"]
            .get(&seat)
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(runs(&r), json!("claude:first"), "the case {}", r.body);
    let sessions = format!("/api/v1/seats/{seat}/sessions");
    let running = |r: &Reply| {
        r.json["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["state"] == "running")
            .map(|s| s["id"].clone())
            .collect::<Vec<_>>()
    };
    let was = running(&d.call("GET", &sessions, None, None).await);
    let r = act(&d, &page, order(&asked, true, None)).await;
    assert_eq!(r.code, 202, "reason: switch_not_asked {}", r.body);
    assert!(
        r.body.contains("手上的工作"),
        "reason: stopped_work_not_said {}",
        r.body
    );
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 7).await;
    assert_eq!(
        running(&d.call("GET", &sessions, None, None).await),
        was,
        "reason: stopped_before_the_yes"
    );
    let r = act(&d, &page, order(&asked, true, Some(&t))).await;
    assert_eq!(
        (r.code, r.json["switched"].as_bool()),
        (200, Some(true)),
        "reason: not_switched {}",
        r.body
    );
    let now = running(&d.call("GET", &sessions, None, None).await);
    assert!(
        now.len() == 1 && now != was,
        "reason: seat_left_stopped {now:?} {was:?}"
    );
    let r = act(&d, &page, json!({"type": "acct_list"})).await;
    assert_eq!(
        runs(&r),
        json!("claude:c3"),
        "reason: not_on_the_chosen_account {}",
        r.body
    );

    // 「沒開只能用主帳號」: off, nothing is chosen or ordered, said why before any window, and what
    // was chosen stays for when it is on
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", false).unwrap();
    let before = n.load(Ordering::SeqCst);
    let fam = r.json["providers"][0]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|a| a["id"].clone())
        .collect::<Vec<_>>();
    for b in [
        order(&["claude:first"], false, None),
        order(&["claude:first"], true, None),
        pin(Value::Null, None),
        json!({"type": "acct_order", "provider": "claude", "ids": fam}),
        json!({"type": "acct_use", "provider": "claude", "id": "claude:c3"}),
    ] {
        let r = act(&d, &page, b.clone()).await;
        assert_eq!(
            (r.code, r.json["reason"].as_str()),
            (409, Some("plugin_off")),
            "reason: taken_while_off {b} {}",
            r.body
        );
    }
    assert_eq!(n.load(Ordering::SeqCst), before, "reason: window_while_off");
    assert_eq!(
        pinned(&home, &seat),
        json!(asked),
        "reason: choice_lost_while_off"
    );
    d.shutdown().await;
}
