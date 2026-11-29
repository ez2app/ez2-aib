#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! n=62 (DESIGN-site-host-revoke-c2f0b-1129 r4): the page's 收回 of a registered site container
//! goes the jump path, and what would fail anyway is refused before the owner is asked (3e53b:
//! no fingerprint window for a take-back that cannot happen). On a temporary data folder with
//! every migration run: the windows are counted, so a refusal is one that asked no one.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

const HOSTKEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOk0dd0ZfQ9v0gHn2B4l6Sx3E8u3n9q5k1mZ1y8x2c3d";

fn row(
    id: &str,
    addr: &str,
    kind: &str,
    via: Option<&str>,
) -> aib_store::managed_test::ManagedHost {
    aib_store::managed_test::ManagedHost {
        id: id.into(),
        name: id.into(),
        addr: addr.into(),
        port: 22,
        user: if via.is_some() {
            "aibpartner"
        } else {
            "aibhop"
        }
        .into(),
        hostkey: HOSTKEY.into(),
        kind: kind.into(),
        source: "site".into(),
        key_path: String::new(),
        added_at: 1,
        added_by: "test".into(),
        via: via.map(Into::into),
        hop_user: via.map(|_| "aibhop".into()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_take_back_that_cannot_happen_asks_no_one() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    let db = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    // a container whose jump is not on the list (the store adds one only under a server row,
    // so that jump is added and then taken off), one with its jump, the jump itself
    db.managed_host_add(&row("h_gone", "10.0.0.9", "server", None))
        .unwrap();
    db.managed_host_add(&row("h_lost", "10.0.0.7", "test_container", Some("h_gone")))
        .unwrap();
    assert!(db.managed_host_remove("h_gone").unwrap());
    db.managed_host_add(&row("h_srv", "10.0.0.6", "server", None))
        .unwrap();
    db.managed_host_add(&row("h_ct", "10.0.0.5", "test_container", Some("h_srv")))
        .unwrap();

    let cred = d.page(true).await;
    let remove = |id: &str| {
        let (d, cred) = (&d, cred.clone());
        let b = json!({"type": "managed_host_remove", "id": id}).to_string();
        async move { d.call("POST", "/api/v1/act", Some(&cred), Some(&b)).await }
    };

    // no jump on the list: refused, no window
    let r = remove("h_lost").await;
    assert_eq!(r.json["reason"], "site_no_jump", "{}", r.body);
    // no partner key here: nothing to take back, no window (and none is made for it)
    let r = remove("h_ct").await;
    assert_eq!(r.json["reason"], "no_partner_key", "{}", r.body);
    let key = data.join("trusted/partner_test_ed25519");
    assert!(!key.exists(), "reason: take_back_made_a_key");
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "reason: refused_take_back_asked"
    );

    // the partner key there (owner-only, this key's shape): the owner is asked for it, by the
    // jump path (its window names the jump), and nothing has run yet
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    let made = std::process::Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "aib-partner", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let r = remove("h_ct").await;
    assert_eq!(r.code, 202, "reason: site_take_back_not_asked {}", r.body);
    assert!(r.json["ticket"].is_string(), "{}", r.body);
    assert!(
        db.managed_host_get("h_ct").unwrap().is_some(),
        "reason: row_gone_before_approval"
    );
    d.shutdown().await;
}
