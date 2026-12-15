//! Test code only: a small program written for a test and run at once.
//!
//! On Linux a file that any process holds open for writing cannot be run (`ETXTBSY`, "Text file
//! busy"). The tests run side by side in one process: a test that starts a program while another
//! has its script open hands that open file to the new process until it runs its own program,
//! and the script's own test then fails to start it, now and then. So the script is written by a
//! process of its own, which has ended before this returns: the test process never has it open.
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![cfg(test)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// `text` written to `path` (what was there is replaced), mode 0755, ready to run.
pub(crate) fn write(path: &Path, text: &str) {
    let mut sh = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    // taken and dropped here: `cat` ends at the end of its input
    sh.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "reason: script_not_written");
}
