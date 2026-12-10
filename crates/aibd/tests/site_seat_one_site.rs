#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! A site seat opens only on one site the host lists for the page's own card. Two sites, no card, or a
//! card this computer does not have: each refused for its own reason before the owner is asked, and
//! no seat made. (An open that goes on needs a host that answers: not tried here.) Its own binary:
//! the owner is set once, before aibd starts.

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
async fn a_site_seat_is_refused_before_the_owner_is_asked() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    // a site seat is opened only where dgrs seats are on (dgrs_needs_switch otherwise)
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let open = |key: &str, more: Value| {
        let mut b = json!({"type": "seat_open", "provider": "claude", "mode": "site",
                           "persona_uid": "un0eba", "idem_key": key});
        for (k, v) in more.as_object().unwrap() {
            b[k] = v.clone();
        }
        b.to_string()
    };
    for (key, more, why) in [
        (
            "two",
            json!({"sites": ["abcd2345", "qrst6723"], "site_card": "z_a"}),
            "site_seat_one_site",
        ),
        (
            "no_card",
            json!({"sites": ["abcd2345"]}),
            "ez2_no_owner_card",
        ),
        (
            "other_card",
            json!({"sites": ["abcd2345"], "site_card": "z_a"}),
            "ez2_no_owner_card",
        ),
        ("no_site", json!({"site_card": "z_a"}), "sites"),
    ] {
        let b = open(key, more);
        let r = d.call("POST", "/api/v1/act", Some(&page), Some(&b)).await;
        assert!(
            (400..500).contains(&r.code) && r.json["reason"] == why,
            "reason: {key}_went_on {} {}",
            r.code,
            r.body
        );
        assert!(r.json["ticket"].is_null(), "reason: {key}_asked");
    }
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
    assert_eq!(n.load(Ordering::SeqCst), 0, "reason: window_for_a_refusal");
}
