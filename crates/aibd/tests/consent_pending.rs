#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(target_os = "macos")]

//! 9ad07 12-16 C: `GET /api/v1/consent/pending` on a real aibd: the owner's confirmed page reads
//! each request waiting for the finger with its whole sheet, oldest first; a decided one is not
//! listed; nothing in the queue changes; the start-up token, an unconfirmed pairing and a user
//! folder's page are refused; a request that comes and goes is pushed to the owner's page's event
//! stream (`consent.pending` / `consent.done`) and to no other page. Its own binary: it sets this
//! process's HOME and queue once.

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
    // approved and running: not waiting for the finger any more
    std::fs::write(q.join("running").join("r4.json"), sign("r4")).unwrap();
    std::fs::write(q.join("running").join("r4.state.json"), "{}").unwrap();
    // being asked now
    std::fs::write(q.join("running").join("r5.json"), sign("r5")).unwrap();
    // 001c4 / b58db: a purpose over what the finger window takes; the window's own refusal
    let long = pending.join("SIGN-long-18992-1216.sh");
    std::fs::write(&long, SHEET.replace("換主機設定", &"長".repeat(81))).unwrap();
    std::fs::write(
        q.join("inbox").join("r6.json"),
        json!({"v": 1, "id": "r6", "t": now, "argv": ["bash", long], "strong": true,
               "summary": "太長", "seat": "seat_0123456789abcdef"})
        .to_string(),
    )
    .unwrap();
    // b58db / aeb5c M2: a request aibd cannot classify says why
    std::fs::write(
        q.join("inbox").join("r7.json"),
        json!({"v": 1, "id": "r7", "t": now, "argv": ["rm", "-rf", "x"], "summary": "不認得"})
            .to_string(),
    )
    .unwrap();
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
    assert_eq!(
        ids,
        ["r1", "r2", "r5", "r6", "r7"],
        "reason: ids {}",
        r.body
    );
    assert_eq!(
        list[0]["too_long"],
        Value::Null,
        "reason: short_sheet_too_long"
    );
    assert_eq!(list[1]["too_long"], Value::Null);
    assert_eq!(
        list[3]["too_long"],
        json!({"field": "purpose", "max": 80}),
        "reason: too_long_not_said {}",
        list[3]
    );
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
    assert_eq!(r1["seat"], "c477a");
    // b58db 12-16 walk: a request from a 2.0 seat names it by its seat id
    assert_eq!(
        list[3]["seat"], "seat_0123456789abcdef",
        "reason: seat_id_not_read {}",
        list[3]
    );
    assert_eq!(list[1]["why"], "not_sign");
    // b58db / aeb5c M2: what a request that is no sheet asks, and why one is not taken
    assert_eq!(list[1]["kind"], "aib");
    assert_eq!(
        list[1]["cmd"], "aib now --clear",
        "reason: cmd_not_said {}",
        list[1]
    );
    assert_eq!(list[1]["kind_why"], Value::Null);
    assert!(
        list[0]["cmd"]
            .as_str()
            .is_some_and(|c| c.starts_with("bash ")),
        "{}",
        list[0]
    );
    assert_eq!(list[4]["kind"], Value::Null);
    assert_eq!(
        list[4]["cmd"],
        Value::Null,
        "reason: unclassified_cmd {}",
        list[4]
    );
    assert_eq!(
        list[4]["kind_why"], "not_allowed",
        "reason: kind_why_not_said {}",
        list[4]
    );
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

    // 9ad07 12-16: pushed to the owner's page as a request comes and goes; never to another page
    let (addr, _) = d.addr_token();
    let types = "?types=consent.pending,consent.done";
    let mut owner = open(addr, &page, types);
    let mut other = open(addr, &user, types);
    // the listing starts with the stream: give it its first look before the request comes
    let _ = read(&mut owner, "(only waits)", 2000);
    // only the owner's stream keeps the queue's listing running
    assert_eq!(
        aibd::consent_pending::listeners(),
        1,
        "reason: other_page_listens"
    );
    std::fs::write(q.join("inbox").join("r9.json"), sign("r9")).unwrap();
    let got = read(&mut owner, "\"r9\"", 10_000);
    assert!(
        told(&got).contains(&json!({"type": "consent.pending", "payload": {"id": "r9"}})),
        "reason: pending_not_pushed {got}"
    );
    std::fs::write(q.join("done").join("r9.json"), r#"{"result":"denied"}"#).unwrap();
    std::fs::remove_file(q.join("inbox").join("r9.json")).unwrap();
    let got = read(&mut owner, "consent.done", 10_000);
    assert!(
        told(&got)
            .contains(&json!({"type": "consent.done", "payload": {"id": "r9", "how": "denied"}})),
        "reason: done_not_pushed {got}"
    );
    let seen = read(&mut other, "consent.", 1000);
    assert!(
        !seen.contains("consent."),
        "reason: other_page_pushed {seen}"
    );

    // afb95 N2-b: the same request moved on, or its sheet edited in place, is told again
    let edit = pending.join("SIGN-edit-18992-1216.sh");
    std::fs::write(&edit, SHEET).unwrap();
    let r11 = json!({"v": 1, "id": "r11", "t": now, "argv": ["bash", edit], "strong": true,
                     "summary": "改單", "seat": "c477a"})
    .to_string();
    std::fs::write(q.join("inbox").join("r11.json"), &r11).unwrap();
    let pending_r11 = json!({"type": "consent.pending", "payload": {"id": "r11"}});
    let got = read(&mut owner, "\"r11\"", 10_000);
    assert!(
        told(&got).contains(&pending_r11),
        "reason: pending_not_pushed {got}"
    );
    std::fs::write(&edit, format!("{SHEET}echo more\n")).unwrap();
    let got = read(&mut owner, "\"r11\"", 10_000);
    assert!(
        told(&got).contains(&pending_r11),
        "reason: edited_sheet_not_pushed {got}"
    );
    std::fs::rename(
        q.join("inbox").join("r11.json"),
        q.join("running").join("r11.json"),
    )
    .unwrap();
    let got = read(&mut owner, "\"r11\"", 10_000);
    assert!(
        told(&got).contains(&pending_r11),
        "reason: stage_change_not_pushed {got}"
    );

    // afb95 N2-a: the owner's pairing revoked: its open stream is told nothing more
    let r = d
        .call("POST", "/api/v1/pair/revoke", Some(&page), None)
        .await;
    assert_eq!(r.code, 204, "{}", r.body);
    std::fs::write(q.join("inbox").join("r12.json"), sign("r12")).unwrap();
    let seen = read(&mut owner, "\"r12\"", 6_000);
    assert!(
        !seen.contains("\"r12\""),
        "reason: revoked_page_pushed {seen}"
    );
    drop((owner, other));
    d.shutdown().await;
}

fn open(addr: std::net::SocketAddr, token: &str, query: &str) -> std::net::TcpStream {
    use std::io::Write;
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_millis(50)))
        .unwrap();
    let req = format!(
        "GET /api/v1/events/stream{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).unwrap();
    s
}

/// The JSON of each `data:` line.
fn told(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str(d).ok())
        .collect()
}

/// What comes until `want` is in it, or `ms` passed.
fn read(s: &mut std::net::TcpStream, want: &str, ms: u64) -> String {
    use std::io::Read;
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while std::time::Instant::now() < end && !String::from_utf8_lossy(&got).contains(want) {
        if let Ok(n) = s.read(&mut buf) {
            got.extend_from_slice(&buf[..n]);
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}
