#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! A site seat opens on one site: the page's open with two is refused before the owner is asked,
//! and makes no seat; the same open with one is asked. Its own binary: the owner is set once,
//! before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Says yes to every window, and counts them.
struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Lets every window open.
struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

#[tokio::test(flavor = "multi_thread")]
async fn several_sites_are_refused_before_the_owner_is_asked() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let open = |key: &str, sites: Value| {
        json!({"type": "seat_open", "provider": "claude", "mode": "site",
               "persona_uid": "un0eba", "idem_key": key, "sites": sites})
        .to_string()
    };
    let b = open("two", json!(["s-a1", "s-b2"]));
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&b)).await;
    assert!(
        (400..500).contains(&r.code) && r.body.contains("site_seat_one_site"),
        "reason: two_sites_went_on {} {}",
        r.code,
        r.body
    );
    assert!(r.json["ticket"].is_null(), "reason: refusal_asked");
    let s = d.call("GET", "/api/v1/seats", None, None).await;
    assert!(
        !s.json["seats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["mode"] == "site"),
        "reason: refused_seat_made {}",
        s.body
    );
    // the control: one site, the same open, is asked
    let b = open("one", json!(["s-a1"]));
    let r = d.call("POST", "/api/v1/act", Some(&page), Some(&b)).await;
    assert_eq!(r.code, 202, "reason: one_site_not_asked {}", r.body);
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(n.load(Ordering::SeqCst), 1, "reason: windows_asked");
}
