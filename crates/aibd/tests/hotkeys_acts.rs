#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Only the built-in page reads and sets the shortcuts, over the real routes: not a seat, not a
//! page from the user folder. What it sets is kept in aibd's folder.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_sets_the_shortcuts() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let act = |c: &str, b: Value| {
        let (d, c, b) = (&d, c.to_owned(), b.to_string());
        async move { d.call("POST", "/api/v1/act", Some(&c), Some(&b)).await }
    };
    let on = json!({"type": "hotkeys_set", "global": {"on": true, "keys": {"rail": "C-A-F9", "ask": "", "shot": ""}}});
    // the one folder of this process (tests/hotkeys_page.rs is another process)
    let data = aibd::bridge_cfg::dir().unwrap();
    let file = data.join(aibd::hotkey_cfg::FILE);
    for b in [
        on.clone(),
        json!({"type": "hotkeys_get"}),
        json!({"type": "hotkey_used", "page": "hp_x", "ago_s": 0}),
        json!({"type": "hotkey_take", "page": "hp_x", "n": "hk_x"}),
    ] {
        for (c, why) in [(&tok, "seat"), (&user, "user_page")] {
            let r = act(c, b.clone()).await;
            assert!(
                r.code == 403 && r.body.contains("page_only"),
                "reason: {why}_reached_the_shortcuts {b} {} {}",
                r.code,
                r.body
            );
        }
    }
    assert!(!file.exists(), "reason: refused_set_written");
    let r = act(&cred, json!({"type": "hotkeys_get"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["global"]["on"], false, "reason: on_by_default");
    let r = act(&cred, on).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["global"]["keys"]["rail"], "C-A-F9", "{}", r.body);
    assert!(file.exists(), "reason: not_kept");
    let same = json!({"type": "hotkeys_set", "keys": {"shot": "C-A-F9", "rec": "", "pick": ""}});
    let r = act(&cred, same).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("hotkey_taken")),
        "reason: same_key_twice {}",
        r.body
    );
    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    for a in ["hotkeys_get", "hotkeys_set", "hotkey_used", "hotkey_take"] {
        assert!(
            v.body.contains(&format!("\"{a}\"")),
            "reason: act_not_listed {a}"
        );
    }
}
