#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout

//! r9-3 acct_use (afb95 OPINION-acct-use-and-logout-afb95-1209 A): the account a family's next
//! seats open with is chosen from the built-in page only, with the owner's fingerprint for that
//! family and that account. No ticket: asked, nothing changed; a ticket for another account:
//! not approved, nothing changed; an id not in the book: refused before any window; the one
//! already first: nothing to do. Its own binary: it sets this process's AIB home and the owner
//! (a fake presence that says yes and counts) once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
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

fn order(home: &std::path::Path) -> Value {
    let b: Value = serde_json::from_slice(
        &std::fs::read(home.join("state").join("accounts").join("book.json")).unwrap(),
    )
    .unwrap();
    b["order"]["codex"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_seats_account_changes_only_with_the_owners_ticket_for_it() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(home.join("state").join("accounts")).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", true).unwrap();
    let mut fixture: Value =
        serde_json::from_str(include_str!("fixtures/seat_acct_order.json")).unwrap();
    // b2 named like a1 here (the page refuses it, a hand-edited book may not): the window's words
    // are then the same for both, so only the ticket's bound id tells them apart (001c4 r9 AUK3)
    assert_eq!(fixture["book"]["accounts"][1]["id"], "codex:b2");
    fixture["book"]["accounts"][1]["label"] = fixture["book"]["accounts"][0]["label"].clone();
    // both subscriptions: a key with no cap is refused before any window (Andy 12-22)
    fixture["book"]["accounts"][1]["method"] = json!("oauth");
    std::fs::write(
        home.join("state").join("accounts").join("book.json"),
        serde_json::to_vec(&fixture["book"]).unwrap(),
    )
    .unwrap();
    let before = json!(["codex:first", "codex:a1", "codex:b2"]);
    assert_eq!(order(&home), before);

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let post = |cred: String, b: Value| {
        let d = &d;
        async move {
            d.call("POST", "/api/v1/act", Some(&cred), Some(&b.to_string()))
                .await
        }
    };
    let use_ = |id: &str, ticket: Option<&str>| {
        let mut b = json!({"type": "acct_use", "provider": "codex", "id": id});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b
    };

    // a user folder page cannot choose it
    let user = d.page_form(true, "&to=user").await;
    let r = post(user, use_("codex:b2", None)).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("page_only")),
        "reason: user_page_chose {}",
        r.body
    );

    // an id not in the book, or of another family: refused before any window
    for id in ["codex:zz", "claude:c3"] {
        let r = post(page.clone(), use_(id, None)).await;
        assert_eq!(
            (r.code, r.json["reason"].as_str()),
            (404, Some("no_account")),
            "reason: unknown_account_asked {id} {}",
            r.body
        );
    }
    // the one already first: nothing to do, no window
    let r = post(page.clone(), use_("codex:first", None)).await;
    assert_eq!(r.code, 200, "reason: first_asked {}", r.body);
    assert_eq!(
        r.json["nothing"],
        json!(true),
        "reason: first_asked {}",
        r.body
    );
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "reason: window_opened_for_nothing"
    );

    // no ticket: asked, nothing changed
    let r = post(page.clone(), use_("codex:a1", None)).await;
    assert_eq!(r.code, 202, "reason: use_not_asked {}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    assert_eq!(order(&home), before, "reason: used_unasked");
    answered(&n, 1).await;

    // that ticket for another account: not approved, nothing changed
    let r = post(page.clone(), use_("codex:b2", Some(&t))).await;
    assert_eq!(
        r.code, 403,
        "reason: ticket_for_other_account_passed {}",
        r.body
    );
    assert!(r.body.contains("owner_check_not_approved"), "{}", r.body);
    assert_eq!(order(&home), before, "reason: other_account_used");

    // the account it was given for goes first (a ticket is taken once: ask again)
    let r = post(page.clone(), use_("codex:b2", None)).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 2).await;
    let r = post(page.clone(), use_("codex:b2", Some(&t))).await;
    assert_eq!(r.code, 200, "reason: approved_use_refused {}", r.body);
    assert_eq!(
        order(&home),
        json!(["codex:b2", "codex:first", "codex:a1"]),
        "reason: approved_use_not_written"
    );
    d.shutdown().await;
}
