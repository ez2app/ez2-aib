#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 自訂畫面 甲 (DECISION-custom-screen-5b560-1211): the style's four acts are the built-in
//! page's in this pairing only (a user folder page, a seat's token and the start-up token are
//! refused); `/user.css` and `/user-draft.css` are served read each time, empty when there is
//! none or it has `@import` / `@font-face`; a style alone never makes `web_source` `user`;
//! `/__builtin/` never names the user's style; going back to the built-in look keeps the style.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: Option<&str>, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", cred, Some(&body.to_string()))
        .await
}

fn put(dir: &std::path::Path, s: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("user.css"), s).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_style_is_the_built_in_pages_and_served_only_as_a_style() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    let data = data_path(dir.path());
    let page = d.page(true).await;

    // nothing yet: the built-in look, an empty style
    let r = act(&d, Some(&page), json!({"type": "web_state"})).await;
    assert_eq!(r.code, 200, "reason: state_refused {}", r.body);
    assert_eq!(r.json["current"], "builtin", "reason: not_builtin {}", r.body);
    let r = d.call("GET", "/user.css", None, None).await;
    assert_eq!(r.code, 200, "reason: style_route {}", r.body);
    assert!(r.body.is_empty(), "reason: style_not_empty");

    // a draft, seen at its own name and not at the style in use
    put(&data.join("web-draft"), "body{--bg:#012}");
    assert_eq!(d.call("GET", "/user-draft.css", None, None).await.body, "body{--bg:#012}");
    assert!(d.call("GET", "/user.css", None, None).await.body.is_empty(), "reason: draft_in_use");

    // a user folder page, a seat and the start-up token may not apply it
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let ts = aibd::seat_token::tokens().issue(&seat).unwrap();
    for (who, cred) in [("user_page", Some(user.as_str())), ("seat", Some(ts.as_str())), ("startup", None)] {
        for kind in ["web_state", "web_apply", "web_discard"] {
            let r = act(&d, cred, json!({"type": kind})).await;
            assert_eq!(r.code, 403, "reason: {who}_{kind}_not_refused {}", r.body);
        }
        let r = act(&d, cred, json!({"type": "web_restore", "to": "builtin"})).await;
        assert_eq!(r.code, 403, "reason: {who}_restore_not_refused {}", r.body);
    }
    assert!(d.call("GET", "/user.css", None, None).await.body.is_empty(), "reason: applied_by_other");

    // the built-in page applies it: in use, kept, and web_source stays builtin
    let r = act(&d, Some(&page), json!({"type": "web_apply"})).await;
    assert_eq!(r.code, 200, "reason: apply_refused {}", r.body);
    assert_eq!(d.call("GET", "/user.css", None, None).await.body, "body{--bg:#012}");
    let h = d.call("GET", "/api/v1/health", None, None).await;
    assert_ne!(h.json["web_source"], "user", "reason: style_made_user_page {}", h.body);

    // /__builtin/ never names the user's style
    let b = d.call("GET", "/__builtin/", None, None).await;
    assert!(!b.body.contains("user.css"), "reason: builtin_loads_user_style");

    // a style with an import is not served; the built-in look
    put(&data.join("web"), "@import url(/x.css); body{}");
    assert!(d.call("GET", "/user.css", None, None).await.body.is_empty(), "reason: import_served");
    put(&data.join("web"), "body{--bg:#012}");

    // back to the built-in look: the style is moved aside, not removed, and can come back
    let r = act(&d, Some(&page), json!({"type": "web_restore", "to": "builtin"})).await;
    assert_eq!(r.code, 200, "reason: builtin_refused {}", r.body);
    assert!(!data.join("web/user.css").exists(), "reason: still_in_use");
    let v = r.json["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["kind"] == "applied")
        .unwrap_or_else(|| panic!("reason: not_kept {}", r.body))["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = act(&d, Some(&page), json!({"type": "web_restore", "to": v})).await;
    assert_eq!(r.code, 200, "reason: restore_refused {}", r.body);
    assert_eq!(d.call("GET", "/user.css", None, None).await.body, "body{--bg:#012}");
    let r = act(&d, Some(&page), json!({"type": "web_restore", "to": "../web"})).await;
    assert_eq!(r.code, 404, "reason: path_taken {}", r.body);
}
