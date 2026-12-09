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
        assert_eq!(
            run(&["select", "rel.png"]),
            Some(5),
            "reason: select_without_aibd"
        );
        let built_in = option_env!("AIB_CAPTURE_PARENT_CDHASH").is_some();
        assert_eq!(
            run(&["expect"]),
            Some(if built_in { 0 } else { 3 }),
            "reason: expect_code"
        );
    } else {
        assert_eq!(pre, Some(2), "reason: preflight_code");
    }
}

/// The build variable the release script sets is the one main.rs reads.
#[test]
fn main_reads_the_build_variable_the_script_sets() {
    let var = aib_sys::capture::PARENT_CDHASH_VAR;
    assert!(
        include_str!("../src/main.rs").contains(&format!("option_env!(\"{var}\")")),
        "reason: main_reads_another_variable"
    );
    assert!(
        include_str!("../../../scripts/release/aib-capture-mac.sh").contains(&format!("{var}=")),
        "reason: script_sets_another_variable"
    );
}
