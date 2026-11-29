#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! n=62 site take-back, the approved half (3e53b REVIEW-siterevoke L3): on a temporary data
//! folder with every migration run, the steps answered in place of real ssh
//! ([`aibd::site_revoke::set_step_runner`]) with the client lines as OpenSSH prints them. A
//! take-back that held removes the row; one where the key still opens the container keeps it;
//! either way its seats lose it. A run started while the owner was asked does not throw the
//! ticket away (L1). Its own binary: the owner and the runner are set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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
async fn an_approved_site_take_back_removes_the_row_only_when_the_key_is_seen_shut() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    // the steps sent, by container; h_bad's key still opens it after the removal
    let sent: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let log = sent.clone();
    aibd::site_revoke::set_step_runner(Arc::new(move |p: &aibd::site_revoke::Plan, c: &str| {
        let mut l = log.lock().unwrap();
        l.push((p.target.id.clone(), c.to_owned()));
        let nth = l.iter().filter(|(id, _)| *id == p.target.id).count();
        let jump = format!(
            "Authenticated to {} ([{}]:{}) using \"publickey\".",
            p.h_ip, p.h_ip, p.hop.port
        );
        let open = format!(
            "Authenticated to {} (via proxy) using \"publickey\".",
            p.t_ip
        );
        let opens = nth < 3 || p.target.id == "h_bad";
        Ok(aibd::site_revoke::StepOut {
            stderr: if opens {
                format!("{jump}\n{open}\n")
            } else {
                format!(
                    "{jump}\naibpartner@{}: Permission denied (publickey).\n",
                    p.t_ip
                )
            },
            stdout: if nth == 2 {
                "LEFT 1\nLEFT 0\n".into()
            } else {
                String::new()
            },
        })
    }));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    let db = aib_store::MessageDb::open(&data.join("messages.sqlite")).unwrap();
    db.managed_host_add(&row("h_srv", "10.0.0.6", "server", None))
        .unwrap();
    db.managed_host_add(&row("h_ok", "10.0.0.5", "test_container", Some("h_srv")))
        .unwrap();
    db.managed_host_add(&row("h_bad", "10.0.0.8", "test_container", Some("h_srv")))
        .unwrap();
    db.seat_hosts_set("seat_a", &["h_ok".to_owned()], 1, "page:00")
        .unwrap();
    db.seat_hosts_set("seat_b", &["h_bad".to_owned()], 1, "page:00")
        .unwrap();
    let key = data.join("trusted/partner_test_ed25519");
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    let made = std::process::Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "aib-partner", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());

    let cred = d.page(true).await;
    let remove = |id: &str, ticket: Option<&str>| {
        let (d, cred) = (&d, cred.clone());
        let mut b = json!({"type": "managed_host_remove", "id": id});
        if let Some(t) = ticket {
            b["ticket"] = json!(t);
        }
        let b = b.to_string();
        async move { d.call("POST", "/api/v1/act", Some(&cred), Some(&b)).await }
    };

    // held: asked once; a run started on it while the owner was asked is stopped, not a refusal
    let r = remove("h_ok", None).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 1).await;
    let going = aibd::host_exec::Registered::try_new("seat_a").unwrap();
    going.set_host("h_ok");
    let r = remove("h_ok", Some(&ticket)).await;
    drop(going);
    assert_eq!(r.code, 200, "reason: held_take_back_refused {}", r.body);
    assert_eq!(r.json["verified"], true, "{}", r.body);
    assert_eq!(
        r.json["stopped"], 1,
        "reason: running_step_not_stopped {}",
        r.body
    );
    assert_eq!(
        r.json["account_said"],
        json!(["LEFT 1", "LEFT 0"]),
        "{}",
        r.body
    );
    assert!(
        db.managed_host_get("h_ok").unwrap().is_none(),
        "reason: held_row_kept"
    );
    assert!(
        db.seat_hosts_of("seat_a").unwrap().is_empty(),
        "reason: seat_kept_host"
    );
    let steps: Vec<String> = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|(id, _)| id == "h_ok")
        .map(|(_, c)| {
            if c == "true" {
                "true".into()
            } else {
                "remove".into()
            }
        })
        .collect();
    assert_eq!(
        steps,
        ["true", "remove", "true"],
        "reason: steps_out_of_order"
    );

    // the key still opens it after the removal: the row stays, its seat has lost it
    let r = remove("h_bad", None).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 2).await;
    let r = remove("h_bad", Some(&ticket)).await;
    assert_eq!(r.json["reason"], "site_key_still_opens", "{}", r.body);
    assert!(
        db.managed_host_get("h_bad").unwrap().is_some(),
        "reason: open_row_removed"
    );
    assert!(
        db.seat_hosts_of("seat_b").unwrap().is_empty(),
        "reason: seat_kept_open_host"
    );
    d.shutdown().await;
}
