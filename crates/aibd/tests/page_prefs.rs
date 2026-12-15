#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The pick pages' pins are kept by aibd (9ad07 DESIGN-r40-pick-recent-9ad07-1216; plugin spec
//! r4 §3.4 / §4: no browser storage): `prefs_set pins_ai / pins_project` from the built-in page,
//! read back with `GET /api/v1/prefs/{name}` after a restart; a pairing carried over an update
//! and a user folder page set none (afb95). Its own process: aibd is restarted with a carried
//! pairing, and the user folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn put_carry(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let path = aibd::pair_carry::path(&dir.join("data"));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

fn pins(name: &str, rev: u64, value: Value) -> Value {
    json!({"type": "prefs_set", "name": name, "expected_revision": rev, "value": value})
}

/// PP1–PP5: the built-in page sets each list and reads it back after a restart; a carried
/// pairing and a user folder page are refused and change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn the_pins_are_kept_by_aibd_and_set_by_the_built_in_page_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below

    // PP1 never set: empty at revision 0
    let r = d
        .call("GET", "/api/v1/prefs/pins_ai", Some(&page), None)
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        (&r.json["value"], &r.json["revision"]),
        (&json!([]), &json!(0))
    );
    // PP2 the built-in page sets both, in its order
    let r = act(&d, &page, pins("pins_ai", 0, json!(["un0eba", "p-2"]))).await;
    assert_eq!(r.code, 200, "reason: page_refused {}", r.body);
    assert_eq!(r.json["revision"], 1);
    let r = act(&d, &page, pins("pins_project", 0, json!(["proj.a"]))).await;
    assert_eq!(r.code, 200, "{}", r.body);
    // PP6 (b58db 12-16) the page's own rows: never set is {} at 0, set by the built-in page
    let r = d.call("GET", "/api/v1/prefs/wx", Some(&page), None).await;
    assert_eq!(
        (&r.json["value"], &r.json["revision"]),
        (&json!({}), &json!(0)),
        "{}",
        r.body
    );
    let bar = json!({"fix": ["g:mem"], "line": ["nixie-clock"], "open": true});
    let r = act(&d, &page, pins("chatbar", 0, bar.clone())).await;
    assert_eq!(r.code, 200, "reason: page_refused {}", r.body);
    // a stale revision: 409
    let r = act(&d, &page, pins("pins_ai", 0, json!([]))).await;
    assert_eq!(r.code, 409, "reason: stale_written {}", r.body);

    // PP3 after a restart: read back; a carried pairing sets none
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let r = d
        .call("GET", "/api/v1/prefs/pins_ai", Some(&later), None)
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["value"],
        json!(["un0eba", "p-2"]),
        "reason: not_kept {}",
        r.body
    );
    assert_eq!(r.json["revision"], 1);
    let r = d
        .call("GET", "/api/v1/prefs/pins_project", Some(&later), None)
        .await;
    assert_eq!(
        r.json["value"],
        json!(["proj.a"]),
        "reason: lists_mixed {}",
        r.body
    );
    let r = act(&d, &later, pins("pins_ai", 1, json!([]))).await;
    assert_eq!(r.code, 403, "reason: carried_sets {}", r.body);
    assert_eq!(r.json["code"], "page_only");
    // afb95 REVIEW-rv1216 2②: a carried pairing writes no name of NAMES (chatbar here)
    let r = act(
        &d,
        &later,
        pins("chatbar", 1, json!({"fix": [], "line": [], "open": false})),
    )
    .await;
    assert_eq!(r.code, 403, "reason: carried_sets {}", r.body);
    assert_eq!(r.json["code"], "page_only");

    // PP4 a user folder page sets none
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, pins("pins_ai", 1, json!([]))).await;
    assert_eq!(r.code, 403, "reason: user_page_sets {}", r.body);
    assert_eq!(r.json["code"], "page_only");
    let r = act(
        &d,
        &user,
        pins(
            "hostbar",
            0,
            json!({"open": true, "fix": null, "order": [], "style": "v"}),
        ),
    )
    .await;
    assert_eq!(r.code, 403, "reason: user_page_sets {}", r.body);

    // PP5 neither changed them
    let r = d
        .call("GET", "/api/v1/prefs/pins_ai", Some(&later), None)
        .await;
    assert_eq!(
        r.json["value"],
        json!(["un0eba", "p-2"]),
        "reason: changed {}",
        r.body
    );
    assert_eq!(r.json["revision"], 1);
    let r = d
        .call("GET", "/api/v1/prefs/chatbar", Some(&later), None)
        .await;
    assert_eq!(
        (&r.json["value"], &r.json["revision"]),
        (&bar, &json!(1)),
        "reason: changed {}",
        r.body
    );
    d.shutdown().await;
}
