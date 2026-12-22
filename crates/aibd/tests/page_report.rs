#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! The settings page's problem report (`apps/web/dist/r40/r40-report.js`): what is saved is what
//! is on the screen, and nothing is made or saved until it is asked for. Runs under node; without
//! node it fails unless AIB_PAGE_TESTS_NO_NODE is set, as page_tree does.

use std::path::Path;
use std::process::Command;

#[test]
fn the_page_saves_only_the_report_it_shows() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web")
        .join("test/r40-report.test.cjs");
    // --no-concurrent-sparkplug: node can deadlock on exit (see page_tree)
    let out = match Command::new("node")
        .arg("--no-concurrent-sparkplug")
        .arg(script)
        .output()
    {
        Ok(o) => o,
        Err(e) if std::env::var_os("AIB_PAGE_TESTS_NO_NODE").is_some() => {
            eprintln!("skip: node not found ({e}); AIB_PAGE_TESTS_NO_NODE is set");
            return;
        }
        Err(e) => panic!(
            "node not found ({e}): the page's test needs it; set AIB_PAGE_TESTS_NO_NODE=1 to skip on purpose"
        ),
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "r40-report test failed:\n{text}");
    assert!(text.contains("r40-report: all ok"), "{text}");
}
