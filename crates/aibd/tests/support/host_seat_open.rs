//! A host seat opened the way the built-in page opens one (after c2f0b
//! seats_page_host_writes.rs): a test container on the managed host list, the open asked once,
//! the owner's window answered yes, the ticket sent back. A binary that uses this sets the
//! owner once ([`owner_says_yes`]) before aibd starts.

use super::harness::Daemon;
use serde_json::json;
use std::path::Path;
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

/// The owner of this process: every window is answered yes; the count of them.
pub fn owner_says_yes() -> Arc<AtomicUsize> {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    n
}

/// The window answers on its own thread: wait until `want` windows were answered.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            // the answer is written just after the presence returns
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

/// A test container on the managed host list of the aibd whose data folder is `data`.
pub fn managed_host(data: &Path, id: &str) {
    let messages = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    messages
        .managed_host_add(&aib_store::managed_test::ManagedHost {
            id: id.into(),
            name: id.into(),
            addr: "192.0.2.10".into(),
            port: 22,
            user: "aibhop".into(),
            hostkey:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOk0dd0ZfQ9v0gHn2B4l6Sx3E8u3n9q5k1mZ1y8x2c3d"
                    .into(),
            kind: "test_container".into(),
            source: "trusted".into(),
            key_path: data
                .join("trusted/partner_test_ed25519")
                .to_string_lossy()
                .into(),
            added_at: 1,
            added_by: "test".into(),
            via: None,
            hop_user: None,
        })
        .unwrap();
}

/// A host seat on `host`, opened by the built-in page `page` and approved by the owner (`n`:
/// [`owner_says_yes`]'s count): its seat id.
pub async fn open_host(d: &Daemon, page: &str, n: &AtomicUsize, host: &str) -> String {
    let before = n.load(Ordering::SeqCst);
    let open = |ticket: Option<&str>| {
        let mut b = json!({"type": "seat_open", "provider": "claude", "mode": "host",
                           "persona_uid": "un0eba", "idem_key": format!("host-{host}"),
                           "hosts": [host]});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b.to_string()
    };
    let r = d
        .call("POST", "/api/v1/act", Some(page), Some(&open(None)))
        .await;
    assert_eq!(r.code, 202, "reason: host_opened_unasked {}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(n, before + 1).await;
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(page),
            Some(&open(Some(&ticket))),
        )
        .await;
    assert_eq!(r.code, 201, "reason: approved_host_open_refused {}", r.body);
    assert_eq!(r.json["seat"]["mode"], "host", "{}", r.body);
    r.json["seat"]["seat_id"].as_str().unwrap().to_owned()
}
