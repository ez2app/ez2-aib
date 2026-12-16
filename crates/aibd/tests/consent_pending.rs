#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(target_os = "macos")]

//! 9ad07 12-16 C: `GET /api/v1/consent/pending` on a real aibd: the owner's confirmed page reads
//! each request waiting for the finger with its whole sheet, oldest first; a decided one is not
//! listed; nothing in the queue changes; the start-up token, an unconfirmed pairing and a user
//! folder's page are refused. Its own binary: it sets this process's HOME and queue once.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::{json, Value};
use std::path::Path;

const SHEET: &str = "#!/bin/bash\n# 目的: 換主機設定\n# 可丟環境: ct-900 收據: receipts/r1.json\nset -euo pipefail\nHOST=host-a.example\necho hi\n";

fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d)
        .map(|r| {
            r.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let home = dir.path().join("home");
    let q = home.join(".ez2-aib").join("consent");
    for d in ["inbox", "running", "done"] {
        std::fs::create_dir_all(q.join(d)).unwrap();
    }
    let pending = home.join(".ez2-aib").join("pending");
    std::fs::create_dir_all(&pending).unwrap();
    let sheet = pending.join("SIGN-host-18992-1216.sh");
    std::fs::write(&sheet, SHEET).unwrap();
    harness::keep_home();
    std::env::set_var("HOME", &home);
    std::env::remove_var("EZ2_AIB_STATE_ROOT");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let sign = |id: &str| {
        json!({"v": 1, "id": id, "t": now, "argv": ["bash", sheet], "strong": true,
               "summary": "換主機設定", "seat": "c477a"})
        .to_string()
    };
    std::fs::write(q.join("inbox").join("r1.json"), sign("r1")).unwrap();
    std::fs::write(
        q.join("inbox").join("r2.json"),
        json!({"v": 1, "t": now, "argv": ["aib", "now", "--clear"], "summary": "清狀態"})
            .to_string(),
    )
    .unwrap();
    // decided: its record is written, it is not waiting
    std::fs::write(q.join("running").join("r3.json"), sign("r3")).unwrap();
    std::fs::write(q.join("done").join("r3.json"), "{}").unwrap();
    // being asked now
    std::fs::write(q.join("running").join("r4.json"), sign("r4")).unwrap();
    std::fs::write(q.join("running").join("r4.state.json"), "{}").unwrap();
    let before: Vec<Vec<String>> = ["inbox", "running", "done"]
        .iter()
        .map(|d| names(&q.join(d)))
        .chain([names(&pending)])
        .collect();

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let r = d
        .call("GET", "/api/v1/consent/pending", Some(&page), None)
        .await;
    assert_eq!(r.code, 200, "reason: owner_refused {}", r.body);
    let list = r.json["pending"].as_array().cloned().unwrap_or_default();
    let ids: Vec<&str> = list.iter().filter_map(|x| x["id"].as_str()).collect();
    assert_eq!(ids, ["r1", "r2", "r4"], "reason: ids {}", r.body);
    let r1 = &list[0];
    assert_eq!(r1["stage"], "queued");
    assert_eq!(r1["kind"], "sign_script");
    assert_eq!(r1["name"], "SIGN-host-18992-1216.sh");
    assert_eq!(r1["text"], SHEET, "reason: text_not_whole");
    let sha = {
        use sha2::Digest;
        sha2::Sha256::digest(SHEET.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    assert_eq!(r1["sha256"], json!(sha));
    assert_eq!(r1["purpose"], "換主機設定");
    assert_eq!(r1["hosts"], json!(["host-a.example"]));
    assert_eq!(r1["lint"]["ok"], true, "{}", r1);
    assert_eq!(
        r1["rehearsal"],
        json!({"env": "ct-900", "receipt": "receipts/r1.json"})
    );
    assert_eq!(r1["summary"], "換主機設定");
    assert_eq!(list[1]["why"], "not_sign");
    assert_eq!(list[1]["text"], Value::Null);
    assert_eq!(list[2]["stage"], "deciding");
    assert_eq!(r.json["more"], 0);
    let after: Vec<Vec<String>> = ["inbox", "running", "done"]
        .iter()
        .map(|d| names(&q.join(d)))
        .chain([names(&pending)])
        .collect();
    assert_eq!(before, after, "reason: queue_changed");

    // not the owner's page: refused
    let r = d.call("GET", "/api/v1/consent/pending", None, None).await;
    assert_eq!(r.code, 403, "reason: startup_token_reads {}", r.body);
    assert_eq!(r.json["code"], "consent_owner_page_only");
    let unconfirmed = d.page(false).await;
    let r = d
        .call("GET", "/api/v1/consent/pending", Some(&unconfirmed), None)
        .await;
    assert_eq!(r.code, 403, "reason: unconfirmed_reads {}", r.body);
    let user = d.page_form(true, "&to=user").await;
    let r = d
        .call("GET", "/api/v1/consent/pending", Some(&user), None)
        .await;
    assert_eq!(r.code, 403, "reason: user_page_reads {}", r.body);
    assert_eq!(r.json["code"], "consent_owner_page_only");
    d.shutdown().await;
}
