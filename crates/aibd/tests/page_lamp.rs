#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! aeb5c 12-16 (COUNCIL-r40-chat-next6, before-work items 5 and 6): the shared check lamp
//! `apps/web/dist/r40/r40-lamp.js` (a skip is never green) and the test bed
//! `apps/web/test/testbed/` (fake minute clock, replayed seat.watch@1, broken plugins caught).
//! Both run under node; without node it fails unless AIB_PAGE_TESTS_NO_NODE is set, as
//! page_tree does.

use std::path::{Path, PathBuf};
use std::process::Command;

fn web() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web")
}

fn run(script: &str, done: &str) {
    // --no-concurrent-sparkplug: node can deadlock on exit (see page_tree)
    let out = match Command::new("node")
        .arg("--no-concurrent-sparkplug")
        .arg(web().join(script))
        .output()
    {
        Ok(o) => o,
        Err(e) if std::env::var_os("AIB_PAGE_TESTS_NO_NODE").is_some() => {
            eprintln!("skip: node not found ({e}); AIB_PAGE_TESTS_NO_NODE is set");
            return;
        }
        Err(e) => panic!(
            "node not found ({e}): {script} needs it; set AIB_PAGE_TESTS_NO_NODE=1 to skip on purpose"
        ),
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{script} failed:\n{text}");
    assert!(text.contains(done), "{text}");
}

#[test]
fn the_shared_lamp_is_green_only_for_a_ledger_pass_of_this_sha() {
    run("test/r40-lamp.test.cjs", "r40-lamp: all ok");
}

#[test]
fn the_test_bed_replays_and_catches_broken_plugins() {
    run("test/testbed.test.cjs", "testbed: all ok");
}
