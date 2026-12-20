//! afb95 REVIEW-rules-l1-cc3675ea8a M1 + N4: a seat started under L1's `nice` level runs with
//! its disk IO throttled (the hook sees THROTTLE at its start), and aib-seathook, which a seat
//! runs as its PreToolUse guard with 10 s, takes its own IO back before anything else; started
//! at normal priority, it never saw THROTTLE (both sides of the rule).
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![cfg(target_os = "macos")]

use std::process::Command;

use aib_sys::background::{low_child, Low, IO_THROTTLE};

fn policy(low: bool) -> (i32, i32) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-seathook"));
    c.arg("io-policy");
    if low {
        low_child(&mut c, Low::Nice);
    }
    let out = c.output().unwrap();
    assert!(out.status.success(), "reason: io_policy_failed {out:?}");
    let s = String::from_utf8(out.stdout).unwrap();
    let n = |k: &str| -> i32 {
        s.split_whitespace()
            .find_map(|w| w.strip_prefix(k))
            .unwrap()
            .parse()
            .unwrap()
    };
    (n("start="), n("now="))
}

#[test]
fn sheetguard_takes_its_disk_io_back_when_its_seat_is_throttled() {
    let (start, now) = policy(true);
    assert_eq!(start, IO_THROTTLE, "reason: seat_not_throttled");
    assert_ne!(now, IO_THROTTLE, "reason: guard_still_throttled");
    let (start, now) = policy(false);
    assert_ne!(start, IO_THROTTLE, "reason: throttled_without_l1");
    assert_ne!(now, IO_THROTTLE);
}
