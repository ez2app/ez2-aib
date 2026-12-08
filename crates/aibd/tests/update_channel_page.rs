#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DECISION-update-lights-5b560-1208 A (ebab8 11-23 standing rule: a built-in-page gate has an
//! integration test and a knife): the update channel (`update_channel` / `update_channel_set`)
//! is read and set by the built-in page in this pairing only. A user folder page (and a built-in
//! credential while one serves `/`), a pairing carried over an update, a seat's token and no
//! credential are refused and write nothing. Its own test binary: the data folder is set once
//! per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use sha2::{Digest, Sha256};
use std::path::Path;

fn channel_file(dir: &Path) -> std::path::PathBuf {
    dir.join("data").join(aibd::update_check::CHANNEL_FILE)
}

/// The pairing carried over an update (S89-pair-carry), as tests/gh_view_page_carried.rs writes it.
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

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_reads_and_sets_the_update_channel() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    // the check itself stays off: nothing goes out from this test
    std::fs::write(data.join("bridge.json"), r#"{"update_check": false}"#).unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let built_in = d.page(true).await;
    let read = serde_json::json!({"type": "update_channel"}).to_string();
    let set = |c: &str| serde_json::json!({"type": "update_channel_set", "channel": c}).to_string();

    let web = data.join("web");
    std::fs::create_dir_all(&web).unwrap();
    let page = web.join("index.html");
    std::fs::write(&page, "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for (who, cred) in [
        ("user_page", &user),
        ("built_in_while_user_page", &built_in),
    ] {
        let r = d.call("POST", "/api/v1/act", Some(cred), Some(&read)).await;
        assert_eq!(r.code, 403, "reason: channel_told_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
        let r = d
            .call("POST", "/api/v1/act", Some(cred), Some(&set("preview")))
            .await;
        assert_eq!(r.code, 403, "reason: channel_set_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
        assert!(
            !channel_file(dir.path()).exists(),
            "reason: channel_written_{who}"
        );
    }
    std::fs::remove_file(&page).unwrap();

    // the built-in page: auto at first, then set, read back, and the file says so
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&read))
        .await;
    assert_eq!(r.code, 200, "reason: built_in_read_refused {}", r.body);
    assert_eq!(r.json["channel_set"], "auto", "{}", r.body);
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&set("stable")))
        .await;
    assert_eq!(r.code, 200, "reason: built_in_set_refused {}", r.body);
    assert_eq!(
        (r.json["done"].clone(), r.json["channel"].clone()),
        (serde_json::json!(true), serde_json::json!("stable")),
        "{}",
        r.body
    );
    let r = d
        .call("POST", "/api/v1/act", Some(&built_in), Some(&read))
        .await;
    assert_eq!(
        r.json["channel_set"], "stable",
        "reason: set_not_kept {}",
        r.body
    );
    let f: serde_json::Value =
        serde_json::from_slice(&std::fs::read(channel_file(dir.path())).unwrap()).unwrap();
    assert_eq!(
        (f["schema"].as_str(), f["channel"].as_str()),
        (Some("aib-update-channel/v1"), Some("stable"))
    );
    for bad in [
        set("beta"),
        serde_json::json!({"type": "update_channel_set", "channel": "preview", "x": 1}).to_string(),
        serde_json::json!({"type": "update_channel_set"}).to_string(),
    ] {
        let r = d
            .call("POST", "/api/v1/act", Some(&built_in), Some(&bad))
            .await;
        assert_eq!(r.code, 400, "reason: bad_body_taken {bad} {}", r.body);
    }

    // a seat's token: unknown act, nothing written
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&set("preview")))
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (400, Some("unknown_act_type")),
        "reason: channel_set_seat_token {}",
        r.body
    );
    let r = d
        .call("POST", "/api/v1/act", None, Some(&set("preview")))
        .await;
    assert!(
        r.code == 401 || r.code == 403,
        "reason: channel_set_no_credential {} {}",
        r.code,
        r.body
    );

    // a pairing carried over an update: refused, the file as it was
    let later = d.page(true).await;
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let st = d
        .call("GET", "/api/v1/pair/status", Some(&later), None)
        .await;
    assert_eq!(st.json["carried"], true, "{}", st.body);
    let r = d
        .call("POST", "/api/v1/act", Some(&later), Some(&set("preview")))
        .await;
    assert_eq!(
        r.code, 403,
        "reason: carried_pair_set_the_channel {}",
        r.body
    );
    let r = d
        .call("POST", "/api/v1/act", Some(&later), Some(&read))
        .await;
    assert_eq!(
        r.code, 403,
        "reason: carried_pair_read_the_channel {}",
        r.body
    );
    assert_eq!(
        aibd::update_check::read_channel(&data),
        aibd::update_check::Channel::Stable,
        "reason: channel_moved_by_a_refused_call"
    );
    d.shutdown().await;
}
