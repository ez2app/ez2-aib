#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 分類夾 r2 (DESIGN-分類夾正式版-9ad07-1215 r2, two reviews passed): the built-in page reads
//! and changes its category folders through `POST /api/v1/act`; a change read at an old rev is
//! refused with the rev now; one press sent twice is one change; every done change journals one
//! `nav_folders.changed` with no name in it; a user folder page and a seat's token are refused;
//! the version lists every folder act, so a page of an older aibd falls back.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn the_page_keeps_its_folders_in_aibd_and_only_the_built_in_page_may() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let act = |v: serde_json::Value| v.to_string();

    // design 4: the version lists every act, so the page knows the folders are here
    let r = d.call("GET", "/api/v1/version", None, None).await;
    for a in aibd::nav_folders::ACTS {
        assert!(
            r.json["capabilities"]["acts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == a),
            "reason: act_not_listed {a} {}",
            r.body
        );
    }

    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&act(json!({"type": "folders_get", "tab": "ai"}))),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["rev"], 0);

    // design 1-2: a folder is added with aibd's id; the write is journaled
    let add = act(json!({"type": "folder_add", "tab": "ai", "if_rev": 0,
                         "idempotency_key": "pg-add-1", "name": "  工作 <img src=x onerror=alert(1)> "}));
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&add)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["rev"], 1);
    assert_eq!(
        r.json["journaled"], true,
        "reason: not_journaled {}",
        r.body
    );
    let fid = r.json["folder_id"].as_str().unwrap().to_owned();
    assert!(fid.starts_with("nf_"), "{}", r.body);

    // design 2: the same press again is the same answer, not a second folder
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&add)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        (r.json["folder_id"].as_str(), r.json["replayed"].as_bool()),
        (Some(fid.as_str()), Some(true)),
        "reason: resend_wrote_again {}",
        r.body
    );
    // the key with another body is refused
    let other = act(json!({"type": "folder_add", "tab": "ai", "if_rev": 1,
                           "idempotency_key": "pg-add-1", "name": "別的"}));
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&other))
        .await;
    assert_eq!(r.code, 409, "reason: key_reused {}", r.body);
    assert_eq!(r.json["code"], "idempotency_conflict");

    // design 3: a change read at an old rev is refused and says the rev now
    let stale = act(json!({"type": "folder_set", "tab": "ai", "if_rev": 0,
                           "idempotency_key": "pg-ren-1", "folder_id": fid, "name": "x"}));
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&stale))
        .await;
    assert_eq!(r.code, 409, "reason: lost_update {}", r.body);
    assert_eq!(
        (r.json["code"].as_str(), r.json["rev"].as_i64()),
        (Some("folder_rev_changed"), Some(1))
    );

    let put = act(json!({"type": "folder_put", "tab": "ai", "if_rev": 1,
                         "idempotency_key": "pg-put-1", "item_key": "prs_abc", "folder_id": fid}));
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&put)).await;
    assert_eq!(r.code, 200, "{}", r.body);

    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&act(json!({"type": "folders_get", "tab": "ai"}))),
        )
        .await;
    assert_eq!(r.json["rev"], 2, "{}", r.body);
    // the name is kept as the person wrote it, ends trimmed; the page escapes it when it draws
    assert_eq!(
        r.json["folders"][0]["name"],
        "工作 <img src=x onerror=alert(1)>"
    );
    assert_eq!(r.json["items"][0]["folder_id"], fid.as_str());
    // the other page has its own tree
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&act(json!({"type": "folders_get", "tab": "proj"}))),
        )
        .await;
    assert_eq!(
        (
            r.json["rev"].as_i64(),
            r.json["folders"].as_array().map(Vec::len)
        ),
        (Some(0), Some(0))
    );

    // design 3: one event per done write, the page and its rev, no name
    let r = d.call("GET", "/api/v1/events?limit=500", None, None).await;
    let ev: Vec<&serde_json::Value> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "nav_folders.changed")
        .collect();
    assert_eq!(ev.len(), 2, "reason: one_event_per_write {}", r.body);
    assert_eq!(ev[1]["payload"]["rev"], 2);
    assert_eq!(ev[1]["payload"]["tab"], "ai");
    assert!(
        !r.body.contains("onerror"),
        "reason: name_in_event {}",
        r.body
    );

    // design 2 (afb95 L2, F17): a user folder page neither reads nor writes them
    let user = d.page_form(true, "&to=user").await;
    for b in [
        act(json!({"type": "folders_get", "tab": "ai"})),
        act(
            json!({"type": "folder_add", "tab": "ai", "if_rev": 2, "idempotency_key": "u-1", "name": "u"}),
        ),
    ] {
        let r = d.call("POST", "/api/v1/act", Some(&user), Some(&b)).await;
        assert_eq!(r.code, 403, "reason: user_page_reaches {}", r.body);
        assert_eq!(r.json["code"], "folder_built_in_page_only");
    }
    // design 2 (18992 M3, F16): nor does a seat's token
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    for b in [
        act(json!({"type": "folders_get", "tab": "ai"})),
        act(
            json!({"type": "folder_del", "tab": "ai", "if_rev": 2, "idempotency_key": "s-1", "folder_id": fid}),
        ),
    ] {
        let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&b)).await;
        assert_eq!(r.code, 403, "reason: seat_token_reaches {}", r.body);
        assert_eq!(r.json["code"], "page_only");
    }
    // nothing of theirs was written
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&page),
            Some(&act(json!({"type": "folders_get", "tab": "ai"}))),
        )
        .await;
    assert_eq!(r.json["rev"], 2, "reason: refused_caller_wrote {}", r.body);
    d.shutdown().await;
}
