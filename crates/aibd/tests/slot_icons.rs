#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A custom slot's own icon (DESIGN-r40-ai-slots §6 / §9, 9ad07 12-16): `slot_icon_put` keeps the
//! cleaner's copy from the built-in page in this pairing only; `GET /api/v1/slot-icons/{id}`
//! gives it (and `-still`) to the built-in page and a carried pairing's page, as `image/svg+xml`
//! with nosniff, a CSP and `private, no-store`; a seat's token, the start-up token, a user folder
//! page: 403; `ai_slots` is set by the built-in page only. Its own process: aibd is restarted
//! with a carried pairing, and the user folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// A GET with `bearer` (none: no Authorization at all): its status, its head in lowercase, its
/// body's bytes.
async fn get(addr: SocketAddr, path: &str, bearer: Option<&str>) -> (u16, String, Vec<u8>) {
    let auth = bearer.map_or(String::new(), |t| format!("Authorization: Bearer {t}\r\n"));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n{auth}\r\n",
        addr.port()
    );
    tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&all[..at]).to_ascii_lowercase();
        let code = head.split(' ').nth(1).unwrap().parse().unwrap();
        (code, head, all[at + 4..].to_vec())
    })
    .await
    .unwrap()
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

const ICON: &str = r#"<svg viewBox="0 0 16 16"><rect width="16" height="16" onclick="x()"/><animate attributeName="opacity" values="1;0" dur="1s"/></svg>"#;

/// AJ1–AJ7: who keeps and reads a slot's icon, and what is kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_slots_icon_is_kept_cleaned_and_read_by_the_page_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let page = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below

    // AJ1 the built-in page keeps it: the cleaner's copy, under its SHA-256
    let r = act(&d, &page, json!({"type": "slot_icon_put", "svg": ICON})).await;
    assert_eq!(r.code, 201, "reason: page_refused {}", r.body);
    let icon = r.json["icon"].as_str().unwrap().to_string();
    let sha = icon.strip_prefix("h:").unwrap().to_string();
    assert_eq!(
        r.json["dropped"],
        json!(["attribute onclick of rect"]),
        "{}",
        r.body
    );
    // AJ2 a refused icon says why; another field is refused
    let r = act(
        &d,
        &page,
        json!({"type": "slot_icon_put", "svg": "<svg width=\"1\"></svg>"}),
    )
    .await;
    assert_eq!(
        (r.code, &r.json["code"], &r.json["reason"]),
        (400, &json!("svg_refused"), &json!("no_viewbox")),
        "{}",
        r.body
    );
    let r = act(
        &d,
        &page,
        json!({"type": "slot_icon_put", "svg": ICON, "name": "x"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: other_field {}", r.body);
    // ai_slots names it, set by the built-in page
    let slots = json!({"slots": [{"id": "s000001", "name": "跑腿", "icon": icon, "color": 3, "stay": false, "anim": "hover"}], "order": ["you", "s000001"], "home": {}});
    let r = act(
        &d,
        &page,
        json!({"type": "prefs_set", "name": "ai_slots", "expected_revision": 0, "value": slots}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: slots_refused {}", r.body);

    let (addr, startup) = d.addr_token();
    let path = format!("/api/v1/slot-icons/{sha}");
    // AJ3 the built-in page reads it: what was kept, the four headers; and its still copy
    let (code, head, body) = get(addr, &path, Some(&page)).await;
    assert_eq!(code, 200, "reason: page_refused {head}");
    for h in [
        "content-type: image/svg+xml",
        "x-content-type-options: nosniff",
        "content-security-policy: default-src 'none'",
        "cache-control: private, no-store",
    ] {
        assert!(
            head.contains(&format!("\r\n{h}")),
            "reason: header {h} {head}"
        );
    }
    assert_eq!(
        format!("{:x}", Sha256::digest(&body)),
        sha,
        "reason: not_its_sha"
    );
    let text = String::from_utf8(body).unwrap();
    assert!(
        !text.contains("onclick") && text.contains("<animate "),
        "reason: kept_as_given {text}"
    );
    let (code, _, still) = get(addr, &format!("{path}-still"), Some(&page)).await;
    assert_eq!(code, 200, "reason: still_refused");
    assert!(
        !String::from_utf8(still).unwrap().contains("<animate"),
        "reason: still_moves"
    );
    // AJ4 an id not kept, and one not of the form: 404
    for p in [
        format!("/api/v1/slot-icons/{}", "0".repeat(64)),
        "/api/v1/slot-icons/x".into(),
    ] {
        let (code, _, _) = get(addr, &p, Some(&page)).await;
        assert_eq!(code, 404, "reason: loose_read {p}");
    }
    // AJ5 a seat's token (refused by the guard before the route) and the start-up token: 403
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let (code, _, _) = get(addr, &path, Some(&tok)).await;
    assert_eq!(code, 403, "reason: seat_reads");
    {
        let (code, _, body) = get(addr, &path, Some(&startup)).await;
        assert_eq!(code, 403, "reason: startup_reads");
        assert!(
            String::from_utf8_lossy(&body).contains("slot_icon_page_only"),
            "reason: startup_code"
        );
    }

    // AJ6 a carried pairing reads it (it draws the slots) but keeps none and sets no ai_slots
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let (addr, _) = d.addr_token();
    let (code, head, _) = get(addr, &path, Some(&later)).await;
    assert_eq!(code, 200, "reason: carried_refused {head}");
    let r = act(&d, &later, json!({"type": "slot_icon_put", "svg": ICON})).await;
    assert_eq!(
        (r.code, &r.json["code"]),
        (403, &json!("page_only")),
        "reason: carried_keeps {}",
        r.body
    );
    let r = act(&d, &later, json!({"type": "prefs_set", "name": "ai_slots", "expected_revision": 1, "value": {"slots": [], "order": ["you"], "home": {}}})).await;
    assert_eq!(
        (r.code, &r.json["code"]),
        (403, &json!("page_only")),
        "reason: carried_sets {}",
        r.body
    );

    // AJ7 a user folder page neither reads nor keeps one
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let (code, _, _) = get(addr, &path, Some(&user)).await;
    assert_eq!(code, 403, "reason: user_page_reads");
    let r = act(&d, &user, json!({"type": "slot_icon_put", "svg": ICON})).await;
    assert_eq!(r.code, 403, "reason: user_page_keeps {}", r.body);
    d.shutdown().await;
}
