//! A seat's handoff note, said the way the seat says it (`seat_handoff` with its own token), so a
//! 清對話 gets past the checks that need no person (3e53b FINDING-ask-before-precheck 2: those
//! are told before the owner is asked) and reaches the owner's window.

use super::harness::Daemon;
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
    panic!("reason: no_db under {}", dir.display());
}

/// Writes a note under the seat's folder, says it, and returns its `at` (the clear's `handoff_at`).
pub async fn said(d: &Daemon, root: &Path, seat: &str) -> String {
    let store = aib_store::Store::open(&find_db(root)).unwrap();
    let cwd = store.seat_meta(seat).unwrap().unwrap().cwd;
    let note = format!("{}/交接-{seat}.md", cwd.trim_end_matches('/'));
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(&note, "handoff").unwrap();
    let tok = aibd::seat_token::tokens().issue(seat).unwrap();
    let ask = serde_json::json!({"type": "seat_handoff", "path": note}).to_string();
    let r = d
        .call("POST", "/api/v1/act", Some(tok.as_str()), Some(&ask))
        .await;
    assert_eq!(r.code, 200, "reason: handoff_not_said {}", r.body);
    r.json["handoff"]["at"].as_str().unwrap().to_owned()
}
