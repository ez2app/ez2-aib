#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DESIGN-seat-images r0 (9ad07 12-16, Andy 「AI 自己的截圖也要能點擊可看」): a seat puts its own
//! pictures on its thread post as bytes (`images`), never as a path aibd opens. PNG / JPEG / WebP
//! only, 1 to 4 (whatever the page's number), each at most 8 MB, kept as a page's are (place and
//! camera out), read back by the built-in page only; a member of the thread only, at most 12 in
//! 10 minutes; a page posts with `media` (at most the page's number, 8 by default), and a seat
//! cannot name a kept id.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// A GET whose answer may be a picture's bytes (the harness reads text only: a PNG back is no
/// UTF-8 and reads as code 0): its status and its body's bytes.
async fn get_bytes(d: &Daemon, path: &str, bearer: &str) -> (u16, Vec<u8>) {
    use std::io::{Read, Write};
    let (addr, _) = d.addr_token();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nAuthorization: Bearer {bearer}\r\n\r\n",
        addr.port()
    );
    tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&all[..at]).into_owned();
        let code = head.split(' ').nth(1).unwrap().parse().unwrap();
        (code, all[at + 4..].to_vec())
    })
    .await
    .unwrap()
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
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

/// A PNG of `n` bytes in all: IHDR 4 × 5, one IDAT, IEND.
fn png_sized(n: usize) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    let chunks: [(&[u8], Vec<u8>); 3] = [
        (b"IHDR", vec![0, 0, 0, 4, 0, 0, 0, 5, 8, 6, 0, 0, 0]),
        (b"IDAT", vec![7; n - 57]),
        (b"IEND", Vec::new()),
    ];
    for (kind, data) in chunks {
        b.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        b.extend_from_slice(kind);
        b.extend_from_slice(&data);
        b.extend_from_slice(&[0, 0, 0, 0]);
    }
    b
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "截圖",
               "members": [{"seat": a, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_owned();
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let png = png_with_place();
    let send = |images: Value, k: &str| {
        json!({"type": "thread_send", "thread_id": t, "body": "看這張", "images": images,
               "idem_key": k})
    };

    // the seat's own picture: kept, on the post as media, read back by the page without its place
    let r = act(&d, &ta, send(json!([b64(&png)]), "i1")).await;
    assert_eq!(r.code, 201, "reason: seat_picture_refused {}", r.body);
    let posts = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    let mine = posts.json["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["media"].is_array())
        .cloned()
        .unwrap_or(Value::Null);
    let id = mine["media"][0].as_str().unwrap_or_default().to_owned();
    assert!(
        id.starts_with("md_"),
        "reason: no_media_on_post {}",
        posts.body
    );
    assert!(
        mine["from_seat"]
            .as_str()
            .unwrap_or("")
            .contains(a.as_str()),
        "reason: not_from_the_seat {mine}"
    );
    // the same post again (its idem_key): one post, and no picture kept for it (afb95 r0 M3)
    let media_dir = aibd::media::media_dir(&data_path(dir.path()));
    let files = || {
        std::fs::read_dir(&media_dir)
            .map(|r| r.count())
            .unwrap_or(0)
    };
    let kept_once = files();
    let r = act(&d, &ta, send(json!([b64(&png)]), "i1")).await;
    assert!(r.code < 300, "{}", r.body);
    assert_eq!(files(), kept_once, "reason: resend_kept_a_picture");
    let (code, body) = get_bytes(&d, &format!("/api/v1/media/{id}"), &cred).await;
    assert_eq!(code, 200, "reason: page_cannot_read");
    assert!(body.starts_with(b"\x89PNG"), "reason: page_read_no_png");
    assert!(!body.windows(3).any(|w| w == b"GPS"), "reason: place_kept");
    let (code, body) = get_bytes(&d, &format!("/api/v1/media/{id}"), &ta).await;
    assert_eq!(
        code,
        403,
        "reason: seat_reads_media {}",
        String::from_utf8_lossy(&body)
    );

    // refused, and nothing posted
    let before = posts.json["posts"].as_array().unwrap().len();
    let gif = b"GIF89a\x04\x00\x05\x00\x00\x00\x00;".to_vec();
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
    let mut big = png.clone();
    big.resize(aibd::media::SEAT_IMAGE_MAX + 1, 0);
    for (images, status, code) in [
        (json!([b64(&gif)]), 415, "not_a_picture"),
        (json!([b64(&svg)]), 415, "not_a_picture"),
        (json!([b64(&big)]), 413, "image_too_large"),
        // a seat's own stay 4 whatever the page's number
        (json!(vec![b64(&png); 5]), 400, "images_invalid"),
        (json!([]), 400, "images_invalid"),
        (json!(["not base64!"]), 400, "images_invalid"),
        (json!(["/etc/hosts"]), 400, "images_invalid"),
    ] {
        let r = act(&d, &ta, send(images.clone(), "bad")).await;
        assert_eq!(
            r.code, status,
            "reason: bad_picture_taken {code} {}",
            r.body
        );
        assert_eq!(r.json["code"], code, "{}", r.body);
    }
    // a seat that is not a member of the thread
    let r = act(&d, &tb, send(json!([b64(&png)]), "nm")).await;
    assert!(r.code >= 400, "reason: non_member_posted {}", r.body);
    // a seat cannot name a kept id; a page posts with media, not images
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "body": "x", "media": [id], "idem_key": "m1"}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: seat_named_an_id {}", r.body);
    let r = act(&d, &cred, send(json!([b64(&png)]), "p1")).await;
    assert_eq!(r.code, 400, "reason: page_sent_images {}", r.body);
    assert_eq!(r.json["code"], "images_invalid", "{}", r.body);
    // the page's media: 8 by default, counted before any is read (DESIGN-attach8-drafts-18992):
    // names that are no picture, so eight are refused later and nothing is posted
    let page_media = |n: usize, k: &str| {
        json!({"type": "thread_send", "thread_id": t, "body": "x", "media": vec!["x"; n],
               "idem_key": k})
    };
    let r = act(&d, &cred, page_media(9, "pm9")).await;
    assert_eq!(r.code, 400, "reason: page_nine_taken {}", r.body);
    assert_eq!(r.json["code"], "too_many_attachments", "{}", r.body);
    assert_eq!(r.json["got"], 9, "{}", r.body);
    let r = act(&d, &cred, page_media(8, "pm8")).await;
    assert_ne!(
        r.json["code"], "too_many_attachments",
        "reason: page_eight_refused {}",
        r.body
    );
    let posts = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    assert_eq!(
        posts.json["posts"].as_array().unwrap().len(),
        before,
        "reason: refused_posted"
    );

    // afb95 r0 M3: the third of three does not read to its end: the post refused, no post, and
    // no picture kept for it
    let kept_before = files();
    let tailed = [png.as_slice(), b"<script>"].concat();
    let r = act(
        &d,
        &ta,
        send(json!([b64(&png), b64(&png), b64(&tailed)]), "t3"),
    )
    .await;
    assert_eq!(r.code, 415, "reason: tail_taken {}", r.body);
    assert_eq!(r.json["code"], "not_clean", "{}", r.body);
    assert_eq!(
        files(),
        kept_before,
        "reason: pictures_kept_for_refused_post"
    );
    let posts = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    assert_eq!(
        posts.json["posts"].as_array().unwrap().len(),
        before,
        "reason: refused_post_written"
    );

    // afb95 r0 N3: four pictures at the most in all and the longest words fit one act
    let quarter = png_sized(aibd::media::SEAT_IMAGES_TOTAL_MAX / 4);
    let longest = "\"".repeat(32 * 1024);
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "body": longest,
               "images": vec![b64(&quarter); 4], "idem_key": "full"}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: full_post_refused {}", r.body);

    // at most 12 in any 10 minutes: 1 + 4 above (the same post again counts none), then 4 + 3,
    // then one more is refused
    for (n, k) in [(4, "r1"), (3, "r2")] {
        let r = act(&d, &ta, send(json!(vec![b64(&png); n]), k)).await;
        assert_eq!(r.code, 201, "reason: under_rate_refused {k} {}", r.body);
    }
    let r = act(&d, &ta, send(json!([b64(&png)]), "r4")).await;
    assert_eq!(r.code, 429, "reason: rate_not_kept {}", r.body);
    assert_eq!(r.json["code"], "image_rate", "{}", r.body);
    d.shutdown().await;
}
