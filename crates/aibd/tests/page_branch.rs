#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! 從這裡分出新席 in a seat's settings window (`apps/web/dist/r40/r40-branch.js`): what goes along
//! is seen before anything is opened, the new seat starts lowest, and pressing again opens no
//! second. Runs under node; without node it fails unless AIB_PAGE_TESTS_NO_NODE is set, as
//! page_tree does.

use std::path::Path;
use std::process::Command;

#[test]
fn the_page_opens_what_it_showed_and_only_once() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web")
        .join("test/r40-branch.test.cjs");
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
    assert!(out.status.success(), "r40-branch test failed:\n{text}");
    assert!(text.contains("r40-branch: all ok"), "{text}");
}
