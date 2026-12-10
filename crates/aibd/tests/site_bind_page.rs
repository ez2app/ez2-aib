#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! The page's acts on an AI that manages a site, through aibd's own door: the list, the check, a new
//! fingerprint, another persona, the end. This computer holds no host card here, so the host is never
//! reached: what a check finds is "no card", and no window may be raised for that. Its own binary: the
//! owner is set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::{NewEvent, Seat, SeatMeta, Store};
use harness::Daemon;
use serde_json::{json, Value};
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

const AT: &str = "2026-12-11T00:00:00.000Z";

fn seat(store: &Store, id: &str, mode: &str) {
    store
        .create_seat_with_meta(
            Seat {
                seat_id: id.into(),
                name: id.into(),
                state: "CREATED".into(),
                revision: 1,
                created_at: AT.into(),
                updated_at: AT.into(),
            },
            SeatMeta {
                seat_id: id.into(),
                provider: "claude".into(),
                role: None,
                cwd: "/w".into(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: Some("old0aa".into()),
                brain_route: None,
                updated_at: AT.into(),
                mode: Some(mode.into()),
                axis_id: None,
                cabin: None,
            },
            NewEvent {
                event_id: format!("ev_{id}"),
                aggregate_type: "seat".into(),
                aggregate_id: id.into(),
                sequence: 1,
                event_type: "seat.created".into(),
                correlation_id: None,
                occurred_at: AT.into(),
                payload: json!({}),
            },
            None,
            201,
            json!({}),
        )
        .unwrap();
}

/// A grant as a fingerprint leaves it; its signature is no key's.
fn bind(data: &Path, seat: &str) -> aibd::site_bind::Kept {
    let held = aibd::site_seat::Held {
        customer: "first".into(),
        site: "abcd2345".into(),
        domain: "shop.flower.example".into(),
    };
    let (grant, ask) =
        aibd::site_bind::offer(&held, "claude", Some(seat), "page:x".into(), 1).unwrap();
    let kept = aibd::site_bind::Kept {
        grant,
        ticket: "t1".into(),
        resource: ask.resource,
        by: ask.by,
        sig: vec![1],
    };
    aibd::site_seat::set_seat_held(data, seat, &held).unwrap();
    aibd::site_bind::keep(data, &kept).unwrap();
    kept
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_manages_a_bound_ai() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d0 = dir.path().join("data");
    std::fs::create_dir_all(&d0).unwrap();
    {
        let store = Store::open(&d0.join("aibd.sqlite")).unwrap();
        seat(&store, "seat_site1", "site");
        seat(&store, "seat_safe1", "safe");
    }
    let kept = bind(&d0, "seat_site1");
    let d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let act = |kind: &str, more: Value| {
        let mut b = json!({"type": kind});
        for (k, v) in more.as_object().unwrap() {
            b[k] = v.clone();
        }
        let (d, page) = (&d, page.clone());
        async move {
            d.call("POST", "/api/v1/act", Some(&page), Some(&b.to_string()))
                .await
        }
    };
    let one = json!({"seat": "seat_site1"});

    let r = act("site_bind_list", json!({})).await;
    let b = &r.json["binds"];
    assert_eq!(
        b.as_array().map(Vec::len),
        Some(1),
        "reason: list {}",
        r.body
    );
    assert_eq!(b[0]["domain"], "shop.flower.example");
    assert_eq!(b[0]["code"], Value::Null, "reason: bound_not_said");
    assert_eq!(b[0]["running"], false);

    // no card on this computer: no fingerprint mends that, so none is asked
    let r = act("site_bind_check", one.clone()).await;
    assert_eq!(
        (&r.json["state"], &r.json["code"]),
        (&json!("blocked"), &json!("ez2_no_owner_card")),
        "reason: check {}",
        r.body
    );
    let r = act("site_bind_renew", one.clone()).await;
    assert!(
        r.code == 400 && r.json["code"] == "ez2_no_owner_card",
        "reason: renewed_past_the_host {} {}",
        r.code,
        r.body
    );

    for kind in ["site_bind_check", "site_bind_renew", "site_bind_end"] {
        let r = act(kind, json!({"seat": "seat_safe1"})).await;
        assert!(
            r.code == 400 && r.json["code"] == "seat",
            "reason: safe_seat_taken {kind} {}",
            r.body
        );
    }

    let role = |p: &str| json!({"seat": "seat_site1", "persona": p});
    let r = act("site_bind_role", role("none00")).await;
    assert!(
        r.code == 400 && r.json["code"] == "persona",
        "reason: unknown_persona_given {}",
        r.body
    );
    let r = act("site_bind_role", role("un0eba")).await;
    assert_eq!(r.json["done"], true, "reason: role {}", r.body);
    let r = act("site_bind_list", json!({})).await;
    assert_eq!(
        r.json["binds"][0]["persona"], "un0eba",
        "reason: role_not_kept"
    );
    assert_eq!(
        r.json["binds"][0]["code"],
        Value::Null,
        "reason: role_ends_the_right"
    );

    let r = act("site_bind_end", one.clone()).await;
    assert_eq!(r.json["done"], true, "reason: end {}", r.body);
    // the old file put back by another program of this account
    aibd::site_bind::keep(&d0, &kept).unwrap();
    let r = act("site_bind_list", json!({})).await;
    assert_eq!(
        r.json["binds"][0]["code"], "site_not_bound",
        "reason: still_bound {}",
        r.body
    );
    let r = act("site_bind_renew", one).await;
    assert_eq!(
        r.json["code"], "site_not_bound",
        "reason: ended_renewed {}",
        r.body
    );
    assert_eq!(n.load(Ordering::SeqCst), 0, "reason: window_for_nothing");
}
