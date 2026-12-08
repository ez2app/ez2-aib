#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! A long text pasted on the page reaches a seat as a file (B42; the B42 design r0, afb95 on
//! it; 5b560 12-08: the page has asked for `text_put` since r3,
//! aibd never had it). A real aibd, seats on the fake provider, a confirmed built-in page:
//! `text_put` keeps the text, `seat_input` with its id copies it into the seat's own 附件/ and
//! types the seat its length, SHA-256 and path, never a word of it.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::{log_with, read_log, seat_dir, text_of, Daemon, Reply};
use serde_json::{json, Value};

const SECRET: &str = "TOKEN-長文-不該出現-7f3a";

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn sha(b: &[u8]) -> String {
    aibd::media::sha_hex(b)
}

async fn put_text(d: &Daemon, cred: &str, text: &str) -> String {
    let r = act(d, cred, json!({"type": "text_put", "text": text})).await;
    assert_eq!(r.code, 201, "{}", r.code);
    r.json["media_id"].as_str().unwrap().to_string()
}

/// TP1: the page is told text_put is there (its ctHas), keeps a long text, and a seat is typed
/// one line for it with the path of its copy in the seat's own 附件/; the copy is the same
/// bytes, git is kept out, and the words typed carry none of the text. With a picture too.
#[tokio::test(flavor = "multi_thread")]
async fn a_pasted_long_text_is_kept_and_handed_to_the_seat_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let cred = d.page(true).await;

    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    let acts = v.json["capabilities"]["acts"].as_array().unwrap();
    assert!(
        acts.iter().any(|a| a == "text_put"),
        "reason: not_listed {}",
        v.body
    );

    // about 30 000 characters over many lines, as pasted (a page's source)
    let text = format!(
        "{SECRET}\n{}\n最後一行\r\n",
        "長文第幾行 <div class=\"x\">\n".repeat(1800)
    );
    let r = act(&d, &cred, json!({"type": "text_put", "text": text})).await;
    assert_eq!(r.code, 201, "{}", r.code);
    assert_eq!(r.json["kind"], "text");
    assert_eq!(r.json["bytes"], text.len());
    assert_eq!(r.json["chars"], text.chars().count());
    assert_eq!(r.json["lines"], text.lines().count());
    assert_eq!(r.json["sha256"], sha(text.as_bytes()));
    assert!(!r.body.contains("TOKEN"), "reason: answer_has_words");
    let id = r.json["media_id"].as_str().unwrap().to_string();
    assert!(id.starts_with("md_") && id.len() == 19, "{id}");

    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "看這份", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let copy = cwd.join("附件").join(format!("{id}.txt"));
    let log = log_with(&cwd, 1);
    assert_eq!(log.len(), 1);
    let typed = text_of(&log[0].1);
    assert_eq!(
        typed,
        format!(
            "看這份\n\n[附件] 長文 {} 字 · sha {}\n{}",
            text.chars().count(),
            &sha(text.as_bytes())[..16],
            copy.display()
        ),
        "reason: line_not_typed"
    );
    assert!(
        !typed.contains("TOKEN") && !typed.contains("長文第幾行"),
        "reason: words_typed"
    );
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        text,
        "reason: copy_differs"
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("附件").join(".gitignore")).unwrap(),
        "*\n",
        "reason: git_not_kept_out"
    );
    assert!(!cwd.join("附圖").exists(), "reason: text_in_pictures");

    // a long text and a picture in one: the text's line, then the picture's
    let pic = b"\x89PNG\r\n\x1a\n12345678".to_vec();
    let r = act(
        &d,
        &cred,
        json!({"type": "media_put",
               "png_base64": base64::engine::general_purpose::STANDARD.encode(&pic)}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["media_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &cred,
        json!({"type": "seat_input", "seat_id": seat, "text": "(附件)", "media": [id, pid]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let log = log_with(&cwd, 2);
    assert_eq!(
        text_of(&log[1].1),
        format!(
            "(附件)\n\n[附件] 長文 {} 字 · sha {}\n{}\n[附圖]\n{}",
            text.chars().count(),
            &sha(text.as_bytes())[..16],
            copy.display(),
            cwd.join("附圖").join(format!("{pid}.png")).display()
        )
    );
    d.shutdown().await;
}

/// TP2: up to 2 MiB of text (even one whose every character JSON writes six-fold) arrives and
/// is kept; one byte more, a NUL, another field or no text keeps nothing; no answer and no
/// event says a word of the text.
#[tokio::test(flavor = "multi_thread")]
async fn the_act_route_keeps_a_long_text_up_to_two_mib_without_nul_and_says_none_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let max = aibd::media::TEXT_MAX;

    put_text(&d, &cred, &"a".repeat(max)).await;
    // every character a control one: 12 MiB of JSON for 2 MiB of text, past axum's 2 MB
    put_text(&d, &cred, &"\u{1}".repeat(max)).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "text_put", "text": "a".repeat(max + 1)}),
    )
    .await;
    assert_eq!(r.code, 413, "{}", r.code);
    assert_eq!(r.json["code"], "text_too_long");

    let mut said = Vec::new();
    for body in [
        json!({"type": "text_put", "text": format!("{SECRET}\u{0}")}),
        json!({"type": "text_put", "text": SECRET, "name": "x.txt"}),
        json!({"type": "text_put", "text": ""}),
        json!({"type": "text_put", "text": [SECRET]}),
        json!({"type": "text_put"}),
    ] {
        let r = act(&d, &cred, body.clone()).await;
        assert_eq!(r.code, 400, "{}", r.code);
        said.push(r.body);
    }
    assert_eq!(
        serde_json::from_str::<Value>(&said[0]).unwrap()["code"],
        "text_has_nul"
    );
    let ev = d.call("GET", "/api/v1/events", Some(&cred), None).await;
    said.push(ev.body);
    for s in &said {
        assert!(!s.contains("TOKEN"), "reason: words_said {s}");
    }
    // only aibd's names in its media folder: the two kept, nothing for the refused
    let data = harness::data_path(dir.path());
    let media = ["media.noindex", "media"]
        .iter()
        .map(|n| data.join(n))
        .find(|p| p.is_dir())
        .unwrap();
    let kept: Vec<String> = std::fs::read_dir(&media)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .filter(|n| !n.starts_with('.'))
        .collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    for n in &kept {
        let (id, ext) = n.split_once('.').unwrap();
        assert!(
            aibd::media::id_ok(id) && ext == "txt",
            "reason: foreign_name {n}"
        );
    }
    d.shutdown().await;
}

/// TP3: a long text goes to one seat only: a thread post naming it posts nothing (the B42
/// design r0 Q2); a seat folder whose 附件 is a link gets nothing through it and is typed nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_text_goes_to_one_seat_never_through_a_link_nor_to_a_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;
    let cred = d.page(true).await;
    let id = put_text(&d, &cred, "一份長文\n").await;

    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "共同對話", "members": [{"seat": seat, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "@seat", "to": [seat], "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 404, "reason: thread_took_text {}", r.body);
    assert!(!cwd.join("附件").exists(), "reason: thread_copied");
    assert!(read_log(&cwd).is_empty(), "reason: thread_typed");

    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, cwd.join("附件")).unwrap();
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

/// TP4 (afb95 on the B42 design, M1 / Q4): a seat's own token and a user folder page keep no
/// long text and hand none on; the built-in page's text reaches no seat through them.
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_token_and_a_user_folder_page_keep_and_hand_no_long_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("dgrs", &cwd).await;
    let built_in = d.page(true).await;
    let id = put_text(&d, &built_in, SECRET).await;

    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    for body in [
        json!({"type": "text_put", "text": "x"}),
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    ] {
        let r = act(&d, &tok, body.clone()).await;
        assert!(r.code >= 400, "reason: seat_token_took {body}: {}", r.body);
    }
    let r = act(
        &d,
        &tok,
        json!({"type": "seat_send", "to": seat, "text": "x", "media": [id]}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: seat_send_took_media {}", r.body);

    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    for body in [
        json!({"type": "text_put", "text": "x"}),
        json!({"type": "seat_input", "seat_id": seat, "text": "x", "media": [id]}),
    ] {
        let r = act(&d, &user, body.clone()).await;
        assert_eq!(r.code, 403, "{body}: {}", r.body);
        assert_eq!(r.json["code"], "page_only", "{body}: {}", r.body);
    }
    assert!(!cwd.join("附件").exists(), "reason: copied_for_another");
    d.shutdown().await;
}
