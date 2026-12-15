//! AI 資源規矩 L1 (DESIGN-resource-budget-001c4-1215 r4 §12.2 / §14): a seat started while L1
//! is on runs at nice 10; switched off, the next seat starts at normal priority, without
//! restarting aibd (the rules are read fresh at every start). Its own test binary: the rules'
//! folder is set once per process.
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![cfg(target_os = "macos")]

use std::time::Duration;

use aibd::platform::session::{Running, Spec};
use aibd::rules::{Level, Rules};

fn seat(id: &str, dir: &std::path::Path) -> Box<dyn Running> {
    let spec = Spec {
        id: id.into(),
        argv: vec!["/bin/sleep".into(), "30".into()],
        cwd: dir.to_path_buf(),
        env: vec![],
        pass: vec![],
        input: false,
    };
    aibd::platform::session_unix::spawn(&spec, None)
        .map_err(|f| f.tag)
        .unwrap()
}

fn nice(pid: u32) -> i32 {
    aib_sys::prio::nice_of(pid).unwrap()
}

#[test]
fn a_seat_follows_the_l1_switch_as_it_is_now() {
    let own = nice(std::process::id());
    assert!(own < 10, "the test needs to run below nice 10");
    let d = tempfile::tempdir().unwrap();
    aibd::rules::set_dir(d.path());

    // no file yet: the default is on / nice
    assert_eq!(aibd::rules::l1_spawn(), Some(Level::Nice));
    let mut on = seat("s_00000000000000a1", d.path());
    let on_nice = nice(on.pid());

    aibd::rules::save(&Rules {
        l1_on: false,
        ..Rules::default()
    })
    .unwrap();
    assert_eq!(aibd::rules::l1_spawn(), None);
    let mut off = seat("s_00000000000000a2", d.path());
    let off_nice = nice(off.pid());

    let _ = on.stop(Duration::from_secs(2));
    let _ = off.stop(Duration::from_secs(2));
    assert_eq!(on_nice, 10, "reason: started_while_on_not_lowered");
    assert_eq!(off_nice, own, "reason: started_while_off_lowered");
}
