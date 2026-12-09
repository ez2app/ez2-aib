//! The built program: an unknown argument is 64, the read answers in its exit code only.
use std::process::{Command, Stdio};

fn run(args: &[&str]) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_aib-capture"))
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()
        .and_then(|s| s.code())
}

#[test]
fn the_built_program_takes_its_modes_only() {
    assert_eq!(run(&[]), Some(64), "reason: usage");
    assert_eq!(run(&["shoot"]), Some(64), "reason: usage");
    let pre = run(&["preflight"]);
    if cfg!(target_os = "macos") {
        assert!(matches!(pre, Some(0 | 3)), "reason: preflight_code {pre:?}");
        assert_eq!(run(&["select", "rel.png"]), Some(4), "reason: select_relative");
    } else {
        assert_eq!(pre, Some(2), "reason: preflight_code");
    }
}
