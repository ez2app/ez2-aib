//! A seat's handoff note, on the board as `seat_handoff` leaves it, so a
//! 清對話 gets past the checks that need no person (3e53b FINDING-ask-before-precheck 2: those
//! are told before the owner is asked) and reaches the owner's window.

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

/// Writes a note under the seat's folder, puts it on the board, and returns its `at` (the clear's `handoff_at`).
pub fn said(root: &Path, seat: &str) -> String {
    let store = aib_store::Store::open(&find_db(root)).unwrap();
    let cwd = store.seat_meta(seat).unwrap().unwrap().cwd;
    // joined, not written with a '/': Windows takes none in a `\\?\` path
    let note = Path::new(&cwd)
        .join(format!("交接-{seat}.md"))
        .to_str()
        .unwrap()
        .to_owned();
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(&note, "handoff").unwrap();
    // set as seat_handoff sets it: a host seat may not call the act itself (host_seat_tools_only)
    let at = aibd::sessions::now_rfc3339();
    aibd::seat_now::board().set_handoff(
        seat,
        aibd::seat_now::Handoff {
            path: note,
            sha256: None,
            at: at.clone(),
        },
    );
    at
}
