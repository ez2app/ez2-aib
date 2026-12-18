#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! r46 DESIGN-conversation-reset-18992-1218 r5 (the person 12-18 via 9ad07: 「要確認之前有交接單，
//! 才清」; afb95 REVIEW-r46-gems-slash-reset Appendix 5): a `/clear` (`/reset`, `/new`) typed on
//! the page to a claude seat never reaches the CLI. With no handoff, or words after it, it is
//! refused and nothing is written to the seat; with the seat's own fresh handoff it is aibd's own
//! clear (a new conversation of aibd's id, the kept id swapped, the first line read); a codex
//! seat's `/new` is typed as it is.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, read_log, seat_dir, Daemon};
use serde_json::json;
use std::path::{Path, PathBuf};

fn find_db(dir: &Path) -> PathBuf {
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if p.file_name().is_some_and(|n| n == "aibd.sqlite") {
                return p;
            }
        }
    }
    panic!("reason: no_store");
}

/// Whether any line the fake provider read carries `text` as the person's words.
fn typed_in(cwd: &Path, text: &str) -> bool {
    let needle = format!("\"text\":{}", json!(text));
    read_log(cwd)
        .iter()
        .any(|(_, l)| String::from_utf8_lossy(l).contains(&needle))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_clear_is_aibds_own_clear_and_only_after_a_handoff() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let wb = seat_dir(dir.path(), "b");
    let mut d = Daemon::start(dir.path()).await;
    let (b, sb) = d.open("safe", &wb).await;
    let store = aib_store::Store::open(&find_db(dir.path())).unwrap();
    let meta = store.seat_meta(&b).unwrap().unwrap();
    let old_id = meta.resume_id.clone();
    let cred = d.page(true).await;
    let tok = aibd::seat_token::tokens().issue(&b).unwrap();

    let r = d.act(Some(&cred), &b, "hello").await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    log_with(&wb, 1);

    // no handoff: refused before anything is written (fail closed)
    let r = d.act(Some(&cred), &b, "/clear").await;
    assert_eq!(r.code, 409, "reason: cleared_without_handoff {}", r.body);
    assert_eq!(r.json["code"], "no_handoff", "{}", r.body);
    assert_eq!(
        r.json["hint"], "handoff_first",
        "reason: no_hint {}",
        r.body
    );
    assert!(!typed_in(&wb, "/clear"), "reason: clear_typed_into_seat");

    // the seat says where its note is
    let note = format!("{}/交接-typed.md", meta.cwd.trim_end_matches('/'));
    std::fs::write(&note, "handoff").unwrap();
    let ask = json!({"type": "seat_handoff", "path": note}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&ask)).await;
    assert_eq!(r.code, 200, "{}", r.body);

    // words after it: refused, nothing cleared, nothing typed (R7)
    let r = d.act(Some(&cred), &b, "/clear do X").await;
    assert_eq!(r.code, 409, "reason: words_dropped {}", r.body);
    assert_eq!(r.json["code"], "clear_takes_no_words", "{}", r.body);
    assert!(
        !typed_in(&wb, "/clear do X"),
        "reason: words_typed_into_seat"
    );
    assert_eq!(
        store.seat_meta(&b).unwrap().unwrap().resume_id,
        old_id,
        "reason: cleared_with_words"
    );

    // an alias, alone, with the handoff: aibd's own clear
    let mut r = d.act(Some(&cred), &b, "/RESET").await;
    for _ in 0..50 {
        if r.json["code"] != "seat_busy" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        r = d.act(Some(&cred), &b, "/RESET").await;
    }
    assert_eq!(r.code, 200, "reason: not_cleared {}", r.body);
    assert_eq!(r.json["by"], "typed", "{}", r.body);
    assert_eq!(
        r.json["handoff"]["name"], "交接-typed.md",
        "reason: handoff_not_named {}",
        r.body
    );
    assert!(r.json["handoff"]["at"].is_string(), "{}", r.body);
    assert_ne!(r.json["session_id"], sb.as_str(), "reason: same_session");
    let kept = store.seat_meta(&b).unwrap().unwrap().resume_id;
    assert_ne!(kept, old_id, "reason: resume_id_not_swapped");
    assert!(!typed_in(&wb, "/RESET"), "reason: clear_typed_into_seat");

    // the handoff is used: typing it again finds none, and clears nothing twice
    let r = d.act(Some(&cred), &b, "/clear").await;
    assert_eq!(r.code, 409, "reason: cleared_twice {}", r.body);
    assert_eq!(r.json["code"], "no_handoff", "{}", r.body);
    d.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_seats_new_is_typed_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "cx");
    let (seat, _) = d.open_as("codex", "safe", &cwd).await;
    log_with(&cwd, 4);
    let cred = d.page(true).await;
    let mut r = d.act(Some(&cred), &seat, "/new").await;
    for _ in 0..50 {
        if r.code == 200 {
            break;
        }
        assert_eq!(
            r.json["code"], "seat_starting",
            "reason: codex_new_taken {}",
            r.body
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
        r = d.act(Some(&cred), &seat, "/new").await;
    }
    assert_eq!(r.code, 200, "reason: codex_new_taken {}", r.body);
    let got = log_with(&cwd, 5);
    assert!(
        String::from_utf8_lossy(&got[4].1).contains("/new"),
        "reason: codex_new_not_typed"
    );
    d.shutdown().await;
}
