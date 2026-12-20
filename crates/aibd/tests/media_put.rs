#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! Pictures pasted on the page reach a seat (5b560 12-08, Andy 「截圖還是無法貼到對話框中」;
//! aeb5c RECEIPT-paste-image-repro-aeb5c-1208: main had no media_put, the page fell back to a
//! download). A real aibd, seats on the fake provider, a confirmed built-in page:
//! `media_put` keeps a picture, `seat_input` and `thread_send` with `media` copy it into the
//! called seat's own folder and type its path under the words.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{log_with, read_log, seat_dir, text_of, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// A PNG's first bytes and `n` more.
fn png(n: usize, fill: u8) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.resize(8 + n, fill);
    b
}

async fn put(d: &Daemon, cred: &str, bytes: &[u8]) -> String {
    let r = act(
        d,
        cred,
        json!({"type": "media_put", "png_base64": b64(bytes)}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    r.json["media_id"].as_str().unwrap().to_string()
}

/// MP1: the page is told media_put is there (its ctHas), keeps a picture, and a seat is typed
/// the words with the picture's path in its own folder; the copy is the same bytes and the
/// folder keeps git out.
#[tokio::test(flavor = "multi_thread")]
async fn a_pasted_picture_is_kept_and_handed_to_the_seat_with_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let cred = d.page(true).await;

    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    let acts = v.json["capabilities"]["acts"].as_array().unwrap();
    assert!(
        acts.iter().any(|a| a == "media_put"),
        "reason: not_listed {}",
        v.body
    );

    let pic = png(64, 7);
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "png_base64": b64(&pic)}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    assert_eq!(r.json["mime"], "image/png");
    assert_eq!(r.json["bytes"], pic.len());
    let id = r.json["media_id"].as_str().unwrap().to_string();
    assert!(id.starts_with("md_") && id.len() == 19, "{id}");

    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "看這張", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let copy = cwd.join("附圖").join(format!("{id}.png"));
    let log = log_with(&cwd, 1);
    assert_eq!(log.len(), 1);
    assert_eq!(
        text_of(&log[0].1),
        format!("看這張\n\n[附圖]\n{}", copy.display()),
        "reason: path_not_typed"
    );
    assert_eq!(std::fs::read(&copy).unwrap(), pic, "reason: copy_differs");
    assert_eq!(
        std::fs::read_to_string(cwd.join("附圖").join(".gitignore")).unwrap(),
        "*\n",
        "reason: git_not_kept_out"
    );
    // the same picture again: the file already there, typed again
    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "再一次", "media": [id, id]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let log = log_with(&cwd, 2);
    assert_eq!(
        text_of(&log[1].1),
        format!("再一次\n\n[附圖]\n{0}\n{0}", copy.display())
    );
    d.shutdown().await;
}

/// MP2: the act route takes one picture past axum's 2 MB default, not one past 12 MB; only
/// PNG / JPEG / WebP / GIF by their bytes, and `mime` must say the same; only the fields named.
#[tokio::test(flavor = "multi_thread")]
async fn the_act_route_takes_a_picture_up_to_twelve_mb_of_the_four_kinds_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;

    // 3 MB (4 MB in base64): past axum's 2 MB default
    let big = png(3 * 1024 * 1024, 1);
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "png_base64": b64(&big)}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: big_refused {}", r.code);
    // exactly 12 MB: kept; one byte more: not
    let edge = png(aibd::media::PUT_MAX - 8, 2);
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "png_base64": b64(&edge)}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: edge_refused {}", r.code);
    let over = png(aibd::media::PUT_MAX - 7, 3);
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "png_base64": b64(&over)}),
    )
    .await;
    assert_eq!(r.code, 413, "{}", r.body);
    assert_eq!(r.json["code"], "too_large");

    // the four kinds by their bytes, through data_base64 with and without mime
    let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
    webp.resize(40, 0);
    for (bytes, mime) in [
        (vec![0xff, 0xd8, 0xff, 0xe0, 0, 0], "image/jpeg"),
        (b"GIF89a\x01\x00\x01\x00".to_vec(), "image/gif"),
        (webp, "image/webp"),
    ] {
        let r = act(
            &d,
            &cred,
            json!({"type": "media_put", "data_base64": b64(&bytes), "mime": mime}),
        )
        .await;
        assert_eq!(r.code, 201, "{mime}: {}", r.body);
        assert_eq!(r.json["mime"], mime);
        let r = act(
            &d,
            &cred,
            json!({"type": "media_put", "data_base64": b64(&bytes)}),
        )
        .await;
        assert_eq!(r.json["mime"], mime, "{}", r.body);
    }
    // a JPEG said to be a PNG, or sent as png_base64: refused
    let jpg = [0xff, 0xd8, 0xff, 0xe0, 0, 0];
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "data_base64": b64(&jpg), "mime": "image/png"}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (415, Some("type_mismatch")),
        "{}",
        r.body
    );
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put", "png_base64": b64(&jpg)}),
    )
    .await;
    assert_eq!(r.json["code"], "type_mismatch", "{}", r.body);
    // not a picture at all; an SVG (script) is not a picture here
    for bad in [&b"hello"[..], b"<svg onload=alert(1)>", b""] {
        let r = act(
            &d,
            &cred,
            json!({"type": "media_put", "data_base64": b64(bad)}),
        )
        .await;
        assert_eq!(r.code, 415, "{}", r.body);
        assert_eq!(r.json["code"], "not_a_picture");
    }
    // fields: another one, both bodies, mime with png_base64, not base64
    for body in [
        json!({"type": "media_put", "png_base64": b64(&png(4, 0)), "path": "/etc/passwd"}),
        json!({"type": "media_put", "png_base64": b64(&png(4, 0)), "data_base64": b64(&png(4, 0))}),
        json!({"type": "media_put", "png_base64": b64(&png(4, 0)), "mime": "image/png"}),
        json!({"type": "media_put", "data_base64": "%%%"}),
        json!({"type": "media_put"}),
    ] {
        let r = act(&d, &cred, body.clone()).await;
        assert_eq!(r.code, 400, "{body}: {}", r.body);
    }
    // kept in aibd's own media folder under aibd's names only
    let media = harness::data_path(dir.path());
    let media = ["media.noindex", "media"]
        .iter()
        .map(|n| media.join(n))
        .find(|p| p.is_dir())
        .unwrap();
    for e in std::fs::read_dir(&media).unwrap().flatten() {
        let n = e.file_name().into_string().unwrap();
        let (id, _) = n.split_once('.').unwrap_or((&n, ""));
        assert!(
            aibd::media::id_ok(id) || n.starts_with('.'),
            "reason: foreign_name {n}"
        );
    }
    d.shutdown().await;
}

/// MP3: a picture that is not there, or a body that names more than the page's number (8 by
/// default, `attach_limit`) or a name not aibd's, sends nothing to the seat.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_that_is_not_there_sends_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let cred = d.page(true).await;
    let id = put(&d, &cred, &png(8, 1)).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id, "md_0000000000000000"]}),
    )
    .await;
    assert_eq!(r.code, 404, "{}", r.body);
    assert_eq!(r.json["code"], "not_found");
    for media in [
        json!([]),
        // one past the number: 9 where it is 8
        json!(vec![id.as_str(); aibd::attach_limit::DEFAULT + 1]),
        json!(["../../etc/passwd"]),
        json!(["md_0000000000000000.png"]),
        json!([id.to_uppercase()]),
        json!(id),
    ] {
        let r = act(
            &d,
            &cred,
            json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": media}),
        )
        .await;
        assert_eq!(r.code, 400, "{media}: {}", r.body);
    }
    // a seat folder whose 附圖 is a link: nothing copied through it, nothing typed
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, cwd.join("附圖")).unwrap();
    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 409, "{}", r.body);
    assert_eq!(r.json["code"], "attach_failed");
    assert_eq!(
        std::fs::read_dir(&elsewhere).unwrap().count(),
        0,
        "reason: through_link"
    );
    assert!(read_log(&cwd).is_empty(), "reason: typed_anyway");
    d.shutdown().await;
}

/// MP4: a thread post with pictures copies them to each called seat only, types each its own
/// paths, keeps the ids on the post, and a missing one posts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_thread_post_hands_the_pictures_to_each_called_seat_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (ca, cb, cc) = (
        seat_dir(dir.path(), "a"),
        seat_dir(dir.path(), "b"),
        seat_dir(dir.path(), "c"),
    );
    let (a, _) = d.open("safe", &ca).await;
    let (b, _) = d.open("safe", &cb).await;
    let (c, _) = d.open("safe", &cc).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "共同對話",
               "members": [{"seat": a, "role": "observer"}, {"seat": b, "role": "observer"},
                           {"seat": c, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let id = put(&d, &cred, &png(16, 9)).await;

    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "@a @b 看圖", "to": [a, b], "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    assert_eq!(
        r.json["post"]["media"],
        json!([id]),
        "reason: ids_not_kept {}",
        r.body
    );
    for cwd in [&ca, &cb] {
        let copy = cwd.join("附圖").join(format!("{id}.png"));
        let log = log_with(cwd, 1);
        assert_eq!(log.len(), 1, "{}", cwd.display());
        // a thread's call is the header, then the words as typed (seat_send::thread_line)
        let v: Value = serde_json::from_slice(&log[0].1).unwrap();
        let typed = v["message"]["content"][1]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            typed == format!("@a @b 看圖\n\n[附圖]\n{}", copy.display()),
            "reason: own_path_not_typed {typed}"
        );
        assert_eq!(std::fs::read(&copy).unwrap(), png(16, 9));
    }
    assert!(!cc.join("附圖").exists(), "reason: cc_got_pictures");

    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "@c", "to": [c], "media": ["md_0000000000000000"]}),
    )
    .await;
    assert_eq!(r.code, 404, "{}", r.body);
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "@c", "to": [c], "media": []}),
    )
    .await;
    assert_eq!(r.code, 400, "{}", r.body);
    assert!(read_log(&cc).is_empty(), "reason: posted_anyway");
    d.shutdown().await;
}
