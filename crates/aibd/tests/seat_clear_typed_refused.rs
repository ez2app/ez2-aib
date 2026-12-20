#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout

//! r46 DESIGN-conversation-reset-18992-1218 r5 (afb95 REVIEW-r46-gems-slash-reset Appendix 6;
//! 9ad07 12-18: the refusals on every platform): a `/clear` typed on the page to a claude seat
//! with no handoff, or with words after it, is refused and nothing reaches the seat (fail closed);
//! a codex seat's `/new` is typed as it is. The clear itself runs on unix only
//! (tests/seat_clear_typed.rs; Windows not_yet_windows_verified).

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
async fn a_typed_clear_with_no_handoff_or_with_words_is_refused_and_not_typed() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let wb = seat_dir(dir.path(), "b");
    let mut d = Daemon::start(dir.path()).await;
    let (b, _) = d.open("safe", &wb).await;
    let cred = d.page(true).await;
    let tok = aibd::seat_token::tokens().issue(&b).unwrap();

    let r = d.act(Some(&cred), &b, "hello").await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    log_with(&wb, 1);

    // no handoff: refused before anything is written
    let r = d.act(Some(&cred), &b, "/clear").await;
    assert_eq!(r.code, 409, "reason: cleared_without_handoff {}", r.body);
    assert_eq!(r.json["code"], "no_handoff", "{}", r.body);
    assert_eq!(
        r.json["hint"], "handoff_first",
        "reason: no_hint {}",
        r.body
    );
    assert!(!typed_in(&wb, "/clear"), "reason: clear_typed_into_seat");

    // the seat says where its note is (the seat's own folder, as the platform writes it)
    let store = aib_store::Store::open(&find_db(dir.path())).unwrap();
    let cwd = store.seat_meta(&b).unwrap().unwrap().cwd;
    let note = Path::new(&cwd).join("交接-typed.md");
    std::fs::write(&note, "handoff").unwrap();
    let ask = json!({"type": "seat_handoff", "path": note.to_str().unwrap()}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(&tok), Some(&ask)).await;
    assert_eq!(r.code, 200, "{}", r.body);

    // words after it: refused even with a handoff, nothing typed (R7)
    let r = d.act(Some(&cred), &b, "/clear do X").await;
    assert_eq!(r.code, 409, "reason: words_dropped {}", r.body);
    assert_eq!(r.json["code"], "clear_takes_no_words", "{}", r.body);
    assert!(
        !typed_in(&wb, "/clear do X"),
        "reason: words_typed_into_seat"
    );
    assert_eq!(read_log(&wb).len(), 1, "reason: refused_clear_typed");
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
