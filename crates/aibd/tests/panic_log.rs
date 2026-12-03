//! A panic of an aibd started with no window reaches its log (3e53b REVIEW-win-no-console-plan-r0
//! M2). Its own test binary: the panic hook is the whole process's.

#[test]
fn a_panic_is_written_to_the_log_and_still_said() {
    let d = tempfile::tempdir().unwrap();
    aibd::logfile::log_panics(d.path().to_path_buf());
    let r = std::panic::catch_unwind(|| panic!("boom-7f3a in the server"));
    assert!(r.is_err(), "reason: panicked");
    let log = std::fs::read_to_string(d.path().join(aibd::logfile::NAME)).unwrap();
    let line = log
        .lines()
        .find(|l| l.contains("boom-7f3a"))
        .unwrap_or_else(|| panic!("reason: panic_in_log {log:?}"));
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(v["level"], "ERROR", "reason: error_level");
    assert_eq!(v["fields"]["message"], "aibd panicked", "reason: message");
    assert!(
        v["fields"]["panic"]
            .as_str()
            .is_some_and(|p| p.contains("panic_log.rs")),
        "reason: place_kept {line}"
    );
}
