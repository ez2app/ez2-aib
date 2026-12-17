#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DESIGN-artifact-post-aibd r1 (afb95 knives art_other_seat_cannot_read, art_event_no_content,
//! art_seat_is_the_tokens): a seat's own token posts a file it wrote in pending; the built-in
//! page lists and views it; a seat's token and a user folder page read none; the event says the
//! seat, the id and how many, nothing else. Its own process: the user folder and the pending
//! folder are set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_posts_its_own_and_only_the_built_in_page_reads_them() {
    let dir = tempfile::tempdir().unwrap();
    let pending = dir.path().join("pending");
    std::fs::create_dir_all(&pending).unwrap();
    std::env::set_var("AIBD_PLAN_PENDING", &pending);
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("dgrs", &seat_dir(dir.path(), "seat")).await;
    let (safe, _) = d.open("safe", &seat_dir(dir.path(), "safe")).await;
    let page = d.page(true).await;
    let file = pending.join("REPORT-x.md");
    std::fs::write(&file, "# 報告\n全部過\n").unwrap();
    let path = file.to_string_lossy().into_owned();

    // afb95 (artifact MCP r1): a safe seat posts nothing (pending is not its)
    let safe_tok = aibd::seat_token::tokens().issue(&safe).unwrap();
    let r = act(
        &d,
        &safe_tok,
        json!({"type": "artifact_post", "paths": [path]}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: safe_seat_posted {}", r.body);
    assert_eq!(r.json["code"], "mode_not_allowed");
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    // the seat is the token's: a seat key is refused
    let r = act(
        &d,
        &tok,
        json!({"type": "artifact_post", "seat": "seat_other", "paths": [path]}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: seat_field_taken {}", r.body);
    let r = act(
        &d,
        &tok,
        json!({"type": "artifact_post", "paths": [path], "title": "驗收報告"}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: post_refused {}", r.body);
    let id = r.json["cards"][0]["id"].as_str().unwrap().to_owned();

    // a seat's token reads none
    for body in [
        json!({"type": "artifact_list", "scope": "all"}),
        json!({"type": "artifact_view", "id": id}),
        json!({"type": "file_view", "seat": seat, "path": path}),
    ] {
        let r = act(&d, &tok, body.clone()).await;
        assert_eq!(r.code, 403, "reason: seat_token_read {body} {}", r.body);
        assert_eq!(r.json["code"], "page_only", "{}", r.body);
    }
    // the page reads them
    let r = act(&d, &page, json!({"type": "artifact_list", "scope": "all"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["items"][0]["id"],
        id.as_str(),
        "reason: page_cannot_read"
    );
    assert_eq!(r.json["items"][0]["seat"], seat.as_str());
    assert_eq!(r.json["items"][0]["card"]["head"][0], "# 報告");
    let r = act(&d, &page, json!({"type": "artifact_view", "id": id})).await;
    assert_eq!(r.json["text"], "# 報告\n全部過", "{}", r.body);

    // the event: seat, id, n, nothing else
    let r = d.call("GET", "/api/v1/events?cursor=0", None, None).await;
    let ev: Vec<&Value> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "artifact.posted")
        .collect();
    assert_eq!(ev.len(), 1, "{}", r.body);
    let mut keys: Vec<&String> = ev[0]["payload"].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["id", "n", "seat"], "reason: event_has_content");
    assert_eq!(ev[0]["payload"]["n"], 1);
    assert!(!r.body.contains("驗收報告"), "reason: event_has_content");

    // a user folder page reads none
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, json!({"type": "artifact_list", "scope": "all"})).await;
    assert_eq!(r.code, 403, "reason: user_page_read {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    d.shutdown().await;
}
