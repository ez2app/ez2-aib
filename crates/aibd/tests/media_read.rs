#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! `GET /api/v1/media/{id}` (afb95 TABLE-chat-access-afb95-1216 §5; 9ad07 12-16 condition E):
//! a picture on a post goes back to the built-in page and a carried pairing's page, with its
//! kind by its bytes, nosniff, `default-src 'none'` and `private, no-store`, its place and camera
//! taken out; a seat's token, the start-up token, a user folder page: 403; no credential: 401;
//! an id no post carries: 404. Its own process: aibd is restarted with a carried pairing, and
//! the user folder is set once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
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

/// A PNG (IHDR 4 × 5) with a text chunk that says where it was taken.
fn png_with_place() -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    let chunks: [(&[u8], &[u8]); 4] = [
        (b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 5, 8, 6, 0, 0, 0]),
        (b"tEXt", b"GPS\0 25.03N 121.56E"),
        (b"IDAT", b"pixels"),
        (b"IEND", b""),
    ];
    for (kind, data) in chunks {
        b.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        b.extend_from_slice(kind);
        b.extend_from_slice(data);
        b.extend_from_slice(&[0, 0, 0, 0]);
    }
    b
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

/// MR1–MR7: who reads a picture on a post back, and how it is answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_on_a_post_is_read_back_by_the_page_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let page = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let pic = png_with_place();
    let r = act(
        &d,
        &page,
        json!({"type": "media_put", "png_base64": b64(&pic)}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let id = r.json["media_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &page,
        json!({"type": "media_put", "png_base64": b64(&pic)}),
    )
    .await;
    let loose = r.json["media_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "看圖", "members": [{"seat": seat, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "body": "看這張", "to": [seat], "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    // the post says each picture's kind, length and size (b58db 12-16), its ids as before
    let meta = r.json["post"]["media_meta"][0].clone();
    assert_eq!(
        r.json["post"]["media"],
        json!([id]),
        "reason: ids_changed {}",
        r.body
    );
    assert_eq!(
        (&meta["id"], &meta["mime"], &meta["w"], &meta["h"]),
        (&json!(id), &json!("image/png"), &json!(4), &json!(5)),
        "reason: no_meta {}",
        r.body
    );

    let (addr, startup) = d.addr_token();
    let path = format!("/api/v1/media/{id}");
    // MR1 the built-in page: the picture, its kind by its bytes, the four headers
    let (code, head, body) = get(addr, &path, Some(&page)).await;
    assert_eq!(code, 200, "reason: page_refused {head}");
    assert!(
        head.contains("\r\ncontent-type: image/png"),
        "reason: kind {head}"
    );
    assert!(
        head.contains("\r\nx-content-type-options: nosniff"),
        "reason: no_nosniff {head}"
    );
    assert!(
        head.contains("\r\ncontent-security-policy: default-src 'none'"),
        "reason: no_csp {head}"
    );
    assert!(
        head.contains("\r\ncache-control: private, no-store"),
        "reason: kept_in_cache {head}"
    );
    // MR2 its place taken out, its pixels kept; the same as the seat's copy
    assert!(!body.windows(3).any(|w| w == b"GPS"), "reason: place_kept");
    assert!(
        body.windows(6).any(|w| w == b"pixels"),
        "reason: pixels_gone"
    );
    let copy = std::fs::read(cwd.join("附圖").join(format!("{id}.png"))).unwrap();
    assert_eq!(body, copy, "reason: not_the_seats_copy");
    assert_eq!(meta["bytes"], json!(body.len()), "reason: meta_bytes");

    // MR3 an id no post carries, and one not of aibd's form: 404, the same answer
    for p in [
        format!("/api/v1/media/{loose}"),
        "/api/v1/media/md_xyz".into(),
    ] {
        let (code, _, body) = get(addr, &p, Some(&page)).await;
        assert_eq!(code, 404, "reason: loose_read {p}");
        assert!(
            String::from_utf8_lossy(&body).contains("media_not_found"),
            "reason: loose_code {p}"
        );
    }
    // MR4 a seat's token (even the seat the picture was handed to) and the start-up token: 403
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let (code, _, _) = get(addr, &path, Some(&tok)).await;
    assert_eq!(code, 403, "reason: seat_reads");
    let (code, _, body) = get(addr, &path, Some(&startup)).await;
    assert_eq!(code, 403, "reason: startup_reads");
    assert!(
        String::from_utf8_lossy(&body).contains("media_page_only"),
        "reason: startup_code"
    );
    // MR5 no credential: 401
    let (code, _, _) = get(addr, &path, None).await;
    assert_eq!(code, 401, "reason: anonymous_reads");

    // MR6 a pairing carried over an update reads every post's words, so its pictures too; a
    // picture on a post outlives the restart
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let (addr, _) = d.addr_token();
    let (code, head, _) = get(addr, &path, Some(&later)).await;
    assert_eq!(code, 200, "reason: carried_refused {head}");

    // MR7 a user folder page (it reads a post's length and SHA-256 only): 403
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let (code, _, body) = get(addr, &path, Some(&user)).await;
    assert_eq!(code, 403, "reason: user_page_reads");
    assert!(
        String::from_utf8_lossy(&body).contains("media_page_only"),
        "reason: user_page_code"
    );
    d.shutdown().await;
}
