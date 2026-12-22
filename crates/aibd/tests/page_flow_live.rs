#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! The six stations of the r40 flow page (`apps/web/dist/r40/r40-flow-live.js`): nothing is shown
//! or sent with the plugin off, an AI is invited where none is open, a finger's answer sends the
//! same key again. It runs under node on every system; without node it fails unless
//! `AIB_PAGE_TESTS_NO_NODE` is set, as `page_lamp` does. No browser: what it looks like is not seen.

use std::path::Path;
use std::process::Command;

#[test]
fn the_six_stations_work_without_a_browser() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web")
        .join("test/r40-flow-live.test.cjs");
    // --no-concurrent-sparkplug: node can deadlock on exit (see page_tree)
    let out = match Command::new("node")
        .arg("--no-concurrent-sparkplug")
        .arg(&script)
        .output()
    {
        Ok(o) => o,
        Err(e) if std::env::var_os("AIB_PAGE_TESTS_NO_NODE").is_some() => {
            eprintln!("skip: node not found ({e}); AIB_PAGE_TESTS_NO_NODE is set");
            return;
        }
        Err(e) => panic!(
            "node not found ({e}): the page test needs it; set AIB_PAGE_TESTS_NO_NODE=1 to skip"
        ),
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "the page test failed:\n{text}");
    assert!(text.contains("r40-flow-live: all ok"), "{text}");
}
