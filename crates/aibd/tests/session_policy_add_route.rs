#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

//! 補登加速 (08de5 11-28; ebab8 21:05, 3e53b PRE-READ-spadd-speed 第 2 點): a 補登's first
//! trip words the owner's window from kept signature answers, the resend with the ticket checks
//! every signature now, and writes only when what it finds now is the very text approved. Its
//! own test binary: the signature stand-in here answers by route, which no other test shares.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Gate;

impl aibd::owner_ok::WindowGate for Gate {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The window opens on its own thread after the 202 (owner_ok::ask): wait for it.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

/// A kept answer and one made now name different Team IDs: what a 補登 writes is the one made now.
fn by_route(_: &str, _: &std::path::Path) -> Result<Option<String>, String> {
    Ok(Some(
        if aibd::session_policy_setup::checks_now() {
            "NOWTEAM000"
        } else {
            "KEPTTEAM00"
        }
        .to_owned(),
    ))
}

fn now_only(_: &str, _: &std::path::Path) -> Result<Option<String>, String> {
    Ok(Some("NOWTEAM000".to_owned()))
}

/// A program file of this system: the name it has here, and bytes that read as native.
fn native(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

const NATIVE: &[u8] = if cfg!(windows) {
    b"MZ\x90\x00"
} else {
    b"\x7fELF\x02\x01\x01\0"
};

#[tokio::test(flavor = "multi_thread")]
async fn a_resend_writes_only_what_its_own_check_now_finds_as_approved() {
    let windows = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(windows.clone())), Arc::new(Gate));
    std::env::remove_var("AIBD_SESSION_POLICY");

    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let bin = dir.path().join("spadd-look");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join(native("claude")), NATIVE).unwrap();
    std::fs::write(bin.join(native("grok")), NATIVE).unwrap();
    aibd::session_policy_setup::test_search_dirs(Some(vec![bin.clone()]));
    aibd::session_policy_setup::test_signed(Some(by_route));

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let file = dir.path().join("data").join("session-policy.json");
    // a page-written file that names claude only: grok is the one 補登 adds
    let old = format!(
        "{{\"programs\": [\n  {{\"name\": \"claude\", \"path\": {}}}\n ],\n \"env\": [\"HOME\"]}}\n",
        json!(bin.join(native("claude")).to_str().unwrap())
    );
    std::fs::write(&file, &old).unwrap();

    // first trip: worded from kept answers, a ticket and one window, nothing written
    let r = act(&d, &page, json!({"type": "session_policy_add"})).await;
    assert_eq!(r.code, 202, "reason: written_unasked {}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&windows, 1).await;
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);

    // the resend checks now and finds another Team ID than the window said: not what was
    // approved, nothing written (a resend from kept answers, or one that lets a difference
    // pass, writes KEPTTEAM00 here)
    let r = act(
        &d,
        &page,
        json!({"type": "session_policy_add", "ticket": ticket}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: resend_not_checked_now {}", r.body);
    assert_eq!(r.json["reason"], "owner_check_not_approved", "{}", r.body);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        old,
        "reason: written_other_than_approved"
    );

    // kept and now agree: the window's text is what is written, signed as checked now
    aibd::session_policy_setup::test_signed(Some(now_only));
    let r = act(&d, &page, json!({"type": "session_policy_add"})).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&windows, 2).await;
    let r = act(
        &d,
        &page,
        json!({"type": "session_policy_add", "ticket": ticket}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["added"], json!(["grok"]), "{}", r.body);
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let grok: Vec<&Value> = written["programs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] == "grok")
        .collect();
    assert_eq!(grok.len(), 1, "{written}");
    assert_eq!(grok[0]["signer"], "NOWTEAM000", "{written}");

    // each provider's look was journalled as it began and ended, by name and fixed words only
    let r = d
        .call("GET", "/api/v1/events?limit=500", Some(&page), None)
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let steps: Vec<(String, String)> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "session_policy.checking")
        .map(|e| {
            (
                e["payload"]["name"].as_str().unwrap().to_owned(),
                e["payload"]["now"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    for n in ["claude", "codex", "grok", "agy", "copilot"] {
        for w in ["checking", "checked"] {
            // four trips: two asks, two resends
            let c = steps.iter().filter(|(a, b)| a == n && b == w).count();
            assert_eq!(c, 4, "reason: step_not_journalled {n} {w} {steps:?}");
        }
    }
    assert_eq!(steps.len(), 40, "{steps:?}");

    aibd::session_policy_setup::test_signed(None);
    aibd::session_policy_setup::test_search_dirs(None);
    d.shutdown().await;
}
