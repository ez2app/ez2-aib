#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 18992 2.1 碼審 r1 N1: `GET /api/v1/dev-flow/projects/{id}/settings` (a project's ai_lang,
//! FLOW 2.1) is a page's read like the other dev-flow reads: through the router, a seat's token
//! is 403 and the page's token is 200. Its own binary: it sets this process's AIB home
//! (EZ2_AIB_HOME) with the plugin switched on before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_settings_are_read_by_the_page_and_never_by_a_seat() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(home.join("state")).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "ai-dev-flow", true).unwrap();
    let d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let made = json!({ "type": "dev_flow_project_create", "name": "Kiwi", "idem_key": "p1" });
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&made.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: project_not_made {}", r.body);
    let id = r.json["project"]["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/dev-flow/projects/{id}/settings");
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = d.call("GET", &path, Some(&tok), None).await;
    assert_eq!(r.code, 403, "reason: a_seat_read_the_settings {}", r.body);
    let r = d.call("GET", &path, Some(&page), None).await;
    assert_eq!(r.code, 200, "reason: the_page_not_answered {}", r.body);
    assert_eq!(r.json["project"], id.as_str());
    assert_eq!(r.json["ai_lang"], "zh-TW");
}
