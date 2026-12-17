#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DESIGN-artifact-post-aibd r2 (b58db 「🎨 進入設計」): `design_put` copies a picture the
//! built-in page kept into the shared `pending/design/` folder; a user folder page, a seat's
//! token and a picture a seat posted are refused. Its own process: the user folder and the
//! pending folder are set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_is_saved_for_design_from_the_built_in_page_only() {
    let dir = tempfile::tempdir().unwrap();
    let pending = dir.path().join("pending");
    std::fs::create_dir_all(&pending).unwrap();
    std::env::set_var("AIBD_PLAN_PENDING", &pending);
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "seat")).await;
    let page = d.page(true).await;
    let v = d.call("GET", "/api/v1/version", Some(&page), None).await;
    assert!(
        v.json["capabilities"]["acts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "design_put"),
        "reason: act_not_listed {}",
        v.body
    );
    let pic = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n1234");
    let r = act(&d, &page, json!({"type": "media_put", "png_base64": pic})).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let id = r.json["media_id"].as_str().unwrap().to_owned();
    let r = act(
        &d,
        &page,
        json!({"type": "design_put", "media_id": id, "name": "首頁 v2"}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: page_refused {}", r.body);
    assert_eq!(r.json["shared"], true, "{}", r.body);
    let file = r.json["file"].as_str().unwrap();
    assert!(
        pending.join("design").join(file).is_file(),
        "reason: not_in_design {}",
        r.body
    );

    // a seat's own token: never reaches the page's acts
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = act(&d, &tok, json!({"type": "design_put", "media_id": id})).await;
    assert!(r.code >= 400, "reason: seat_token_took {}", r.body);

    // a user folder page (one an AI can write)
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, json!({"type": "design_put", "media_id": id})).await;
    assert_eq!(r.code, 403, "reason: user_page_took {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    assert_eq!(
        std::fs::read_dir(pending.join("design")).unwrap().count(),
        1,
        "reason: user_page_took"
    );
    d.shutdown().await;
}
