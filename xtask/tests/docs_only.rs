//! `aib-xtask docs-only` answers what `aib/tools/release/docs_only.py` answers: the checks written for
//! that one (`docs-only-ci`), asked of the Rust one.

#![cfg(unix)] // the checks run bash with stand-in programs
#![allow(clippy::unwrap_used)] // no answer is a failed test

use std::process::Command;

#[test]
fn the_rust_one_passes_every_check() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let o = Command::new(env!("CARGO_BIN_EXE_aib-xtask"))
        .args(["docs-only-ci", "--rust", root])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{said}\n{err}");
}
