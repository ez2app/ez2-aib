#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! A host seat opened from the built-in page is written into the real stores (ebab8 11-29
//! 10:19: Andy's approved open in preview deccb6cdfc was a 500, "CHECK constraint failed: mode
//! IS NULL OR mode IN ('dgrs', 'safe', 'work')"; the unit tests never reached the insert). One
//! walk on a temporary data folder with every migration run: a test container on the managed
//! host list, the page's open asked once, the ticket sent back, then `seat_meta` holds the seat
//! as `host` and `seat_hosts` its container. Its own binary: the owner (a fake presence that
//! says yes and counts) is set once, before aibd starts.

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

/// The window answers on its own thread: wait until `n` windows were answered.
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

#[tokio::test(flavor = "multi_thread")]
async fn an_approved_host_seat_is_written_as_host_with_its_container() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");

    // a test container on the managed host list, as the pairing flow keeps one
    let messages = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    messages
        .managed_host_add(&aib_store::managed_test::ManagedHost {
            id: "mh_t1".into(),
            name: "t1".into(),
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

    let cred = d.page(true).await;
    let open = |ticket: Option<&str>| {
        let mut b = json!({"type": "seat_open", "provider": "claude", "mode": "host",
                           "persona_uid": "un0eba", "idem_key": "host-1", "hosts": ["mh_t1"]});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        b.to_string()
    };
    let post = |b: String| {
        let (d, cred) = (&d, cred.clone());
        async move { d.call("POST", "/api/v1/act", Some(&cred), Some(&b)).await }
    };

    // asked once, nothing written yet
    let r = post(open(None)).await;
    assert_eq!(r.code, 202, "reason: host_opened_unasked {}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 1).await;

    // the ticket sent back: written, not a 500 on the store's CHECK
    let r = post(open(Some(&ticket))).await;
    assert_eq!(r.code, 201, "reason: approved_host_open_refused {}", r.body);
    assert_eq!(r.json["seat"]["mode"], "host", "{}", r.body);
    let seat_id = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();

    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
    let meta = store
        .seat_meta(&seat_id)
        .unwrap()
        .expect("reason: no_seat_meta_row");
    assert_eq!(meta.mode.as_deref(), Some("host"), "reason: mode_not_host");
    assert_eq!(meta.provider, "claude");
    assert_eq!(
        messages.seat_hosts_of(&seat_id).unwrap(),
        vec!["mh_t1".to_owned()],
        "reason: seat_hosts_not_kept"
    );
    let list: Value = d.call("GET", "/api/v1/seats", None, None).await.json;
    assert!(
        list["seats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["seat_id"] == seat_id.as_str() && s["mode"] == "host"),
        "reason: host_seat_not_listed {list}"
    );
    d.shutdown().await;
}

/// ebab8 11-29 10:19 第 4 點: the modes a seat may be opened in ([`aib_seatopen::SEAT_MODES`],
/// what `open_refused_early` lets past before the owner is asked) are each one the store
/// takes, so a mode the code knows is never refused by the database after the fingerprint
/// (0006 → 0007 was that gap). A new mode with no migration turns this red, not Andy's open.
#[test]
fn every_mode_an_open_lets_past_is_one_seat_meta_keeps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aibd.sqlite");
    drop(aib_store::Store::open(&path).unwrap());
    let c = rusqlite::Connection::open(&path).unwrap();
    for (i, mode) in aib_seatopen::SEAT_MODES.iter().enumerate() {
        let id = format!("seat_{i}");
        c.execute(
            "INSERT INTO seats (seat_id, name, state, created_at, updated_at)
                 VALUES (?1, ?1, 'CREATED', 't', 't')",
            [&id],
        )
        .unwrap();
        let r = c.execute(
            "INSERT INTO seat_meta (seat_id, provider, cwd, model_pinned, updated_at, mode)
                 VALUES (?1, 'claude', '/w', 0, 't', ?2)",
            [id.as_str(), mode],
        );
        assert!(r.is_ok(), "reason: store_refuses_mode {mode} {r:?}");
    }
    // the CHECK still refuses a word no open lets past (a row that exists, so only the CHECK
    // can refuse it)
    assert!(
        c.execute(
            "UPDATE seat_meta SET mode = 'root' WHERE seat_id = 'seat_0'",
            []
        )
        .is_err(),
        "reason: store_takes_any_mode"
    );
}
