//! A site's container is given to no partner in this release (5b560 12-11, from the owner's rule
//! that an AI gets no command line of a host or a container), also one registered before and
//! still on a seat: the open and the restart are refused before any window, with one word.

#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

async fn running(d: &Daemon, seat: &str) -> Vec<String> {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    r.json["sessions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| {
                    s["seat_id"] == seat
                        && matches!(s["state"].as_str(), Some("running" | "pending"))
                })
                .filter_map(|s| s["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

async fn stop(d: &Daemon, seat: &str) {
    for sid in running(d, seat).await {
        let r = d
            .call("DELETE", &format!("/api/v1/sessions/{sid}"), None, None)
            .await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
    }
    for _ in 0..100 {
        if running(d, seat).await.is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: host_seat_never_stopped");
}

/// The row the open-a-site flow left: a container reached through a server with the jump user.
fn site_rows(data: &std::path::Path) -> aib_store::MessageDb {
    let db = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    let row = |id: &str, kind: &str, source: &str, via: Option<&str>| {
        aib_store::managed_test::ManagedHost {
            id: id.into(),
            name: id.into(),
            addr: "192.0.2.11".into(),
            port: 22,
            user: "aibpartner".into(),
            hostkey:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOk0dd0ZfQ9v0gHn2B4l6Sx3E8u3n9q5k1mZ1y8x2c3d"
                    .into(),
            kind: kind.into(),
            source: source.into(),
            key_path: data
                .join("trusted/partner_test_ed25519")
                .to_string_lossy()
                .into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: via.map(Into::into),
            hop_user: via.map(|_| "aibhop".into()),
        }
    };
    db.managed_host_add(&row("mh_srv", "server", "manual", None))
        .unwrap();
    db.managed_host_add(&row("mh_site", "test_container", "site", Some("mh_srv")))
        .unwrap();
    // a container from no page: nothing makes one, so it is not given either
    db.managed_host_add(&row("mh_manual", "test_container", "manual", None))
        .unwrap();
    db
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_s_container_opens_no_seat_and_one_on_a_seat_starts_it_no_more() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    host_seat::managed_host(&data, "mh_ok");
    let db = site_rows(&data);
    let page = d.page(true).await;
    let closed = aibd::managed_test::SITE_CLOSED;

    let asked = n.load(Ordering::SeqCst);
    for hosts in [vec!["mh_site"], vec!["mh_ok", "mh_site"]] {
        let r = act(
            &d,
            &page,
            json!({"type": "seat_open", "provider": "claude", "mode": "host",
                   "persona_uid": "un0eba", "idem_key": format!("sc-{}", hosts.len()),
                   "hosts": hosts}),
        )
        .await;
        assert!(
            r.code >= 400 && r.body.contains(closed),
            "reason: site_container_opened {} {}",
            r.code,
            r.body
        );
    }
    assert_eq!(
        n.load(Ordering::SeqCst),
        asked,
        "reason: window_for_a_site_container"
    );
    let r = act(
        &d,
        &page,
        json!({"type": "seat_open", "provider": "claude", "mode": "host",
               "persona_uid": "un0eba", "idem_key": "sc-manual", "hosts": ["mh_manual"]}),
    )
    .await;
    assert!(
        r.code >= 400 && r.body.contains(closed),
        "reason: manual_container_opened {} {}",
        r.code,
        r.body
    );

    // a container a person added still opens
    let h = host_seat::open_host(&d, &page, &n, "mh_ok").await;
    stop(&d, &h).await;
    // the row the seat is on becomes what a registration before this release left: a site's
    // container through a server with the jump user (a seat's hosts are written once, so the row
    // is put back under the same id)
    let mut was = db.managed_host_get("mh_ok").unwrap().unwrap();
    assert!(db.managed_host_remove("mh_ok").unwrap());
    was.source = "site".into();
    was.via = Some("mh_srv".into());
    was.hop_user = Some("aibhop".into());
    db.managed_host_add(&was).unwrap();
    let asked = n.load(Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_restart", "seat_id": h, "idem_key": "sr-1"}),
    )
    .await;
    assert!(
        r.code >= 400 && r.body.contains(closed),
        "reason: site_container_restarted {} {}",
        r.code,
        r.body
    );
    assert_eq!(
        n.load(Ordering::SeqCst),
        asked,
        "reason: window_for_a_site_container"
    );
    assert!(
        running(&d, &h).await.is_empty(),
        "reason: started_with_a_site_container"
    );
}
