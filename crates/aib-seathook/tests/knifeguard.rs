// SPDX-License-Identifier: Apache-2.0
//! knifeguard on the real binary (DESIGN-r45-knife-fleet-receipt §11.2; afb95 appendix 1 L1): a
//! fake state home, the switch file on, off, broken; knifeguard's own failure lets only its rule
//! through and is logged, sheetguard (its own hook) still refuses a sheet.
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_aib-seathook");

fn hook(home: &Path, sub: &str, cmd: &str) -> (i32, String) {
    let input =
        serde_json::json!({"tool_name": "Bash", "tool_input": {"command": cmd}, "session_id": "s"});
    let mut c = Command::new(BIN)
        .arg(sub)
        .env("AIB_SEATHOOK_HOME", home)
        .env_remove("AIB_SEAT_CODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let o = c.wait_with_output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn home_with(switches: Option<&str>) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    if let Some(s) = switches {
        let d = t.path().join("state").join("aib-plugin");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("switches.json"), s).unwrap();
    }
    t
}

fn events(home: &Path) -> String {
    std::fs::read_to_string(home.join("seathook").join("events.jsonl")).unwrap_or_default()
}

const KNIFE: &str = "timeout 600 bash crates/aibd/knives/knives-x.sh";

#[test]
fn on_refuses_with_the_designed_words_and_logs() {
    let h = home_with(Some(r#"{"timesave-fleet":"on"}"#));
    let (rc, err) = hook(h.path(), "knifeguard", KNIFE);
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("跑刀一律經 aib-xtask knife-fleet"), "{err}");
    assert!(events(h.path()).contains("\"verdict\":\"block\""));
    let (rc, _) = hook(
        h.path(),
        "knifeguard",
        "cargo run -p aib-xtask -- knife-fleet run --plan p",
    );
    assert_eq!(rc, 0, "the fleet itself passes");
}

#[test]
fn off_or_no_file_lets_every_run_through() {
    for sw in [None, Some(r#"{"timesave-fleet":"off"}"#), Some("{}")] {
        let h = home_with(sw);
        assert_eq!(hook(h.path(), "knifeguard", KNIFE).0, 0, "{sw:?}");
        assert_eq!(events(h.path()), "", "nothing logged when off: {sw:?}");
    }
}

#[test]
fn a_broken_switch_file_passes_this_rule_only() {
    // afb95 L1: knifeguard's own failure lets its rule through, logged; ls passes; sheetguard
    // still refuses a sheet
    let h = home_with(Some("{not json"));
    let (rc, err) = hook(h.path(), "knifeguard", KNIFE);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("not read"), "{err}");
    assert!(events(h.path()).contains("pass_not_read"));
    assert_eq!(hook(h.path(), "knifeguard", "ls -la").0, 0);
    assert_eq!(hook(h.path(), "sheetguard", "bash SIGN-x.sh").0, 2);
}
