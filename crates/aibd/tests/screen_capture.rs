#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! `screen_capture` (5b560 12-08: the 📸 crosshair first). A real aibd, a confirmed
//! built-in page. Every test here sets `AIBD_TEST_SCREEN_DENY=1` before aibd starts, so no
//! crosshair is ever shown on a test machine (with or without the permission): what is tested
//! is who may ask and what the page is told. The crosshair itself needs a person
//! (unverified_interactive); the gate and the kept picture are aibd's unit tests.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn deny() {
    std::env::set_var(aibd::screen_capture::DENY_ENV, "1");
}

/// Every file under `dir` whose name ends in `.png` (no picture is kept on a refusal).
fn pngs(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push(p);
            } else if p.extension().is_some_and(|x| x == "png") {
                out.push(p.display().to_string());
            }
        }
    }
    out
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

/// SCI1: the page is told `screen_capture` on macOS only (elsewhere it keeps getDisplayMedia);
/// asked without the permission it is `screen_permission_needed` on macOS, `not_supported`
/// elsewhere; a body with more than `type` is refused; nothing is kept.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_is_told_the_crosshair_on_macos_only_and_without_permission_why() {
    deny();
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;

    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    let acts = v.json["capabilities"]["acts"].as_array().unwrap();
    assert_eq!(
        acts.iter().any(|a| a == "screen_capture"),
        cfg!(target_os = "macos"),
        "reason: listed_on_the_wrong_platform {}",
        v.body
    );
    assert!(
        acts.iter().any(|a| a == "media_put"),
        "reason: list_lost_others"
    );

    let r = act(&d, &cred, json!({"type": "screen_capture"})).await;
    if cfg!(target_os = "macos") {
        assert_eq!(r.code, 403, "{}", r.body);
        assert_eq!(r.json["code"], "screen_permission_needed", "{}", r.body);
    } else {
        assert_eq!(r.code, 501, "{}", r.body);
        assert_eq!(r.json["code"], "not_supported", "{}", r.body);
    }
    // refused before the gate: seven in a row are each told the same, never capture_rate
    for k in 0..7 {
        let r = act(&d, &cred, json!({"type": "screen_capture"})).await;
        assert_ne!(
            r.json["code"], "capture_rate",
            "reason: refusal_counted {k}"
        );
    }
    for body in [
        json!({"type": "screen_capture", "path": "/tmp/x.png"}),
        json!({"type": "screen_capture", "args": ["-x"]}),
    ] {
        let r = act(&d, &cred, body.clone()).await;
        assert_eq!(r.code, 400, "{body}: {}", r.body);
        assert_eq!(r.json["code"], "invalid_request", "{body}: {}", r.body);
    }
    assert!(
        !data_path(dir.path()).join("capture").exists()
            && !data_path(dir.path()).join("capture.noindex").exists(),
        "reason: capture_folder_made_without_a_capture"
    );
    assert_eq!(pngs(dir.path()), Vec::<String>::new(), "reason: kept");
    d.shutdown().await;
}

/// SCI2: a seat's own token and a pairing carried over an update never start the crosshair.
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_token_and_a_carried_pairing_never_capture_the_screen() {
    deny();
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("dgrs", &cwd).await;
    let later = d.page(true).await; // carried over the restart below

    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = act(&d, &tok, json!({"type": "screen_capture"})).await;
    assert!(r.code >= 400, "reason: seat_token_took {}", r.body);
    assert_ne!(
        r.json["code"], "screen_permission_needed",
        "reason: seat_token_reached_the_act {}",
        r.body
    );
    assert_ne!(
        r.json["code"], "not_supported",
        "reason: seat_token_reached_the_act {}",
        r.body
    );

    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let r = act(&d, &later, json!({"type": "screen_capture"})).await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    assert_eq!(pngs(dir.path()), Vec::<String>::new(), "reason: kept");
    d.shutdown().await;
}

/// SCI3 (5b560 12-09, the owner: 按一下就自動跳出 Mac 設定): 「打開螢幕錄製設定」 is listed on macOS
/// only; the built-in page is answered `settings_opened` there (DENY: the system is never asked
/// on a test machine), `not_supported` elsewhere; a body with more than `type`, a seat token and a
/// pairing carried over an update are refused.
#[tokio::test(flavor = "multi_thread")]
async fn the_settings_button_is_the_built_in_pages_only_and_macos_only() {
    deny();
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("dgrs", &cwd).await;
    let cred = d.page(true).await;
    let later = d.page(true).await; // carried over the restart below

    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    let acts = v.json["capabilities"]["acts"].as_array().unwrap();
    assert_eq!(
        acts.iter().any(|a| a == "screen_permission_open"),
        cfg!(target_os = "macos"),
        "reason: settings_listed_on_the_wrong_platform {}",
        v.body
    );
    let r = act(&d, &cred, json!({"type": "screen_permission_open"})).await;
    if cfg!(target_os = "macos") {
        assert_eq!(r.code, 200, "{}", r.body);
        assert_eq!(r.json["result"], "settings_opened", "{}", r.body);
        assert_eq!(r.json["allowed"], false, "{}", r.body);
    } else {
        assert_eq!(r.code, 501, "{}", r.body);
        assert_eq!(r.json["code"], "not_supported", "{}", r.body);
    }
    let r = act(
        &d,
        &cred,
        json!({"type": "screen_permission_open", "url": "x-apple.systempreferences:x"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: settings_took_more {}", r.body);

    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = act(&d, &tok, json!({"type": "screen_permission_open"})).await;
    assert!(r.code >= 400, "reason: seat_token_opened {}", r.body);
    assert_ne!(r.json["result"], "settings_opened", "{}", r.body);

    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let r = act(&d, &later, json!({"type": "screen_permission_open"})).await;
    assert_eq!(r.code, 403, "reason: carried_opened {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    d.shutdown().await;
}

/// 5b560 12-09: `aibd screen-preflight` only reads the permission and says it in its exit code
/// (macOS: 0 allowed / 3 not; elsewhere 2), with no output.
#[test]
fn the_hidden_preflight_argument_only_answers_in_its_exit_code() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_aibd"))
        .arg(aib_sys::capture::PREFLIGHT_ARG)
        .env_clear()
        .output()
        .unwrap();
    let code = out.status.code();
    if cfg!(target_os = "macos") {
        assert!(
            code == Some(0) || code == Some(3),
            "reason: preflight_code {code:?}"
        );
    } else {
        assert_eq!(code, Some(2), "reason: preflight_code");
    }
    assert!(
        out.stdout.is_empty() && out.stderr.is_empty(),
        "reason: preflight_said_more"
    );
}
