#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A plugin's settings (9ad07 12-16; DESIGN-plugin-settings-18992-1216-r1 §4): act
//! `plugin_settings_get / set` answer the built-in page in this pairing; a plugin with no settings
//! is 404; a pairing carried over an update and a user folder page are refused before anything is
//! read. Its own process: aibd is restarted with a carried pairing, and the user folder is set
//! once per process.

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

fn get(id: &str) -> Value {
    json!({"type": "plugin_settings_get", "id": id})
}

fn set(id: &str) -> Value {
    json!({"type": "plugin_settings_set", "id": id, "expected_revision": 0, "patch": {"k": 1}})
}

/// PS1–PS5: the built-in page reaches the settings (a plugin with none is 404; the stuck alert's
/// minutes set and kept over a restart, past its bound not written); a carried pairing and a user
/// folder page are 403 page_only, for the read and the write.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugins_settings_answer_the_built_in_page_in_this_pairing_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below

    // PS1 the built-in page: the act is known, a plugin without settings is 404
    for body in [get("no-such-plugin"), set("no-such-plugin")] {
        let r = act(&d, &page, body).await;
        assert_eq!(r.code, 404, "reason: page_not_answered {}", r.body);
        assert_eq!(r.json["code"], "plugin_settings_unknown");
    }

    // PS4 the stuck alert's minutes: default 20, set, a value past 240 writes nothing
    let r = act(&d, &page, get("stuck-alert")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        (&r.json["values"]["minutes"], &r.json["revision"]),
        (&json!(20), &json!(0)),
        "reason: default_not_given {}",
        r.body
    );
    let minutes = |rev: u64, m: Value| {
        json!({"type": "plugin_settings_set", "id": "stuck-alert", "expected_revision": rev,
            "patch": {"minutes": m}})
    };
    let r = act(&d, &page, minutes(0, json!(241))).await;
    assert_eq!(r.code, 400, "reason: past_bound_written {}", r.body);
    assert_eq!(r.json["code"], "bad_plugin_setting");
    let r = act(&d, &page, minutes(0, json!(240))).await;
    assert_eq!(r.code, 200, "reason: page_refused {}", r.body);
    assert_eq!(r.json["revision"], 1);

    // PS2 a carried pairing: refused
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    for body in [get("no-such-plugin"), set("no-such-plugin")] {
        let r = act(&d, &later, body).await;
        assert_eq!(r.code, 403, "reason: carried_reaches {}", r.body);
        assert_eq!(r.json["code"], "page_only");
    }

    // PS5 kept over the restart
    let page2 = d.page(true).await;
    let r = act(&d, &page2, get("stuck-alert")).await;
    assert_eq!(
        (&r.json["values"]["minutes"], &r.json["revision"]),
        (&json!(240), &json!(1)),
        "reason: not_kept {}",
        r.body
    );

    // PS3 a user folder page: refused
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for body in [get("no-such-plugin"), set("no-such-plugin")] {
        let r = act(&d, &user, body).await;
        assert_eq!(r.code, 403, "reason: user_page_reaches {}", r.body);
        assert_eq!(r.json["code"], "page_only");
    }
    d.shutdown().await;
}
