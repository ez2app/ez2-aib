//! No child of aibd opens a window of its own (Andy 12-03 14:5x「不要再開任何的 終端機」;
//! 3e53b REVIEW-win-nowindow-security S4; PLAN-win-no-console-08de5-1203 r1 + 15:03 change).
//!
//! aibd is started with no window (`winstart::FLAGS`): it has a console nobody sees, and a child
//! started without console flags shares it, so it shows nothing either. Seats must share it: they
//! are stopped with CTRL_BREAK to their group (aib_sys::job), which only reaches a process on the
//! same console. So the rule here is about the flags that break that:
//! - `CREATE_NEW_CONSOLE` (0x10) gives a child a new, visible console window;
//! - `DETACHED_PROCESS` (0x08) leaves a child with no console, and any console program it starts
//!   then opens a window of its own.
//!
//! Neither is named in the non-test source of aibd, aib-sys, aib-seatopen or aib-start, and every
//! `creation_flags(` there uses one of the known values.

use std::path::{Path, PathBuf};

/// The crates whose code runs in or under aibd.
const CRATES: &[&str] = &["aibd", "aib-sys", "aib-seatopen", "aib-start"];

/// The values `creation_flags(` may be given in non-test source, as written there.
const KNOWN: &[&str] = &[
    // aib_sys::job: CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP (a seat in its Job)
    "creation_flags(SPAWN_FLAGS)",
    // the setup's own start of aibd (ctl.rs): CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    "creation_flags(0x0800_0000 | 0x0000_0200)",
    // aib-start (crates/aib-start): the same value under its name
    ".creation_flags(FLAGS)",
];

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The source before the file's own `#[cfg(test)]` module (tests may use anything).
fn non_test(src: &str) -> &str {
    src.find("\n#[cfg(test)]\nmod tests")
        .map_or(src, |i| &src[..i])
}

/// A line that is only a comment.
fn comment(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("//")
}

#[test]
fn no_child_of_aibd_gets_a_console_window_or_loses_the_shared_one() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut seen = 0usize;
    let mut bad = Vec::new();
    for c in CRATES {
        let mut files = Vec::new();
        rs_files(&crates.join(c).join("src"), &mut files);
        assert!(!files.is_empty(), "reason: crate_found {c}");
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            for (n, l) in non_test(&src).lines().enumerate() {
                if comment(l) {
                    continue;
                }
                let at = format!("{}:{}", f.display(), n + 1);
                if l.contains("CREATE_NEW_CONSOLE") || l.contains("DETACHED_PROCESS") {
                    bad.push(format!("{at}: {}", l.trim()));
                }
                if l.contains("creation_flags(") {
                    seen += 1;
                    if !KNOWN.iter().any(|k| l.contains(k)) {
                        bad.push(format!("{at}: unknown flags: {}", l.trim()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "reason: window_flags {bad:#?}");
    // the three known places are still there (a rename would make this test look at nothing)
    assert!(seen >= KNOWN.len(), "reason: known_places_seen {seen}");
}

#[test]
fn the_rule_catches_what_it_is_for() {
    let src = "fn a() {\n    c.creation_flags(0x0000_0010);\n    let f = DETACHED_PROCESS;\n    // CREATE_NEW_CONSOLE in a comment is fine\n}\n#[cfg(test)]\nmod tests {\n    CREATE_NEW_CONSOLE\n}\n";
    let body = non_test(src);
    assert!(!body.contains("mod tests"), "reason: tests_cut");
    let flagged: Vec<&str> = body
        .lines()
        .filter(|l| !comment(l))
        .filter(|l| {
            l.contains("CREATE_NEW_CONSOLE")
                || l.contains("DETACHED_PROCESS")
                || (l.contains("creation_flags(") && !KNOWN.iter().any(|k| l.contains(k)))
        })
        .collect();
    assert_eq!(flagged.len(), 2, "reason: both_caught {flagged:?}");
}
