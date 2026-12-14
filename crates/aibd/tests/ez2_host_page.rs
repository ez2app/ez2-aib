#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 「＋ 加入 Ez2 主機」(IFACE-ez2-host-card-aibd-c2f0b-1130) through a real daemon: a test code
//! that cannot be taken asks no one; one that can is taken only with the owner's fingerprint;
//! the card has no address, account or host key; actions need the sheet's endpoint file.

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

struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

/// This machine's Ez2 key in the test (a throwaway key's public half).
const MINE: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEV+PisvFnustWmiXZdV2zd9U7vif8Mg1v6xiTNaOQWZ aib-ez2host";
const MINE_FP: &str = "SHA256:XFKoVwZTeBxbkNeMxsKNcHZceVPRcTXaovPEXjQDPjg";
/// `ssh-keygen -s <throwaway CA> -I ez2s-00112233445566aa-it -n ez2:acmetrade:owner
/// -V 20261101:20361101 -O clear` over MINE (the CA was deleted after signing).
const CODE: &str = "ssh-ed25519-cert-v01@openssh.com AAAAIHNzaC1lZDI1NTE5LWNlcnQtdjAxQG9wZW5zc2guY29tAAAAII8liE94hyCkMa3qRK1p3TJUfF2DAmTenm7WKH+S3TJ5AAAAIEV+PisvFnustWmiXZdV2zd9U7vif8Mg1v6xiTNaOQWZAAAAAAAAAAAAAAABAAAAGGV6MnMtMDAxMTIyMzM0NDU1NjZhYS1pdAAAABcAAAATZXoyOmFjbWV0cmFkZTpvd25lcgAAAABq5hCAAAAAAH22CAAAAAAAAAAAAAAAAAAAAAAzAAAAC3NzaC1lZDI1NTE5AAAAIA7aMEi2KLTi4k5CB6/gXmLA3RywWjnKIeBPUm/dm/QcAAAAUwAAAAtzc2gtZWQyNTUxOQAAAEAXzMpviLzEbRCLvFSbolx8hGQ95le9p0iZWMxsUX8Y4vgBwVSt1er8Ke6YJY9uqLU01ys5KWGVCr4WAyTucwAH";
const HOSTKEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOk0dd0ZfQ9v0gHn2B4l6Sx3E8u3n9q5k1mZ1y8x2c3d";

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// `POST /api/v1/act` with the start-up token (as `aibd ctl act` sends it).
async fn token_act(d: &Daemon, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", None, Some(&body.to_string()))
        .await
}

/// The window opens on its own thread after the 202: wait for it.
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

#[tokio::test(flavor = "multi_thread")]
async fn a_test_code_becomes_a_card_only_with_the_owners_fingerprint() {
    use std::os::unix::fs::PermissionsExt;
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    // this machine's Ez2 key already there (only its public half matters to these checks)
    let trusted = data.join("trusted");
    std::fs::create_dir_all(&trusted).unwrap();
    let key = trusted.join("ez2host_ed25519");
    std::fs::write(&key, "not a key\n").unwrap();
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::write(trusted.join("ez2host_ed25519.pub"), format!("{MINE}\n")).unwrap();
    let cred = d.page(true).await;

    let r = act(&d, &cred, json!({"type": "ez2_host_key"})).await;
    assert_eq!(
        r.json["fingerprint"], MINE_FP,
        "reason: key_fingerprint {}",
        r.body
    );
    assert!(!r.body.contains("AAAA"), "reason: key_text_sent");

    // what cannot be taken asks no one
    for (code, why) in [("hello", "ez2_code_shape"), (MINE, "ez2_code_shape")] {
        let r = act(&d, &cred, json!({"type": "ez2_host_add", "code": code})).await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (400, Some(why)),
            "{}",
            r.body
        );
    }
    let r = act(
        &d,
        &cred,
        json!({"type": "ez2_host_add", "code": CODE, "x": 1}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (400, Some("ez2_body")),
        "reason: unknown_field_taken {}",
        r.body
    );
    assert_eq!(n.load(Ordering::SeqCst), 0, "reason: refusal_asked");

    // a customer with no card here yet: its code must be for its own key, never the shared one
    let r = act(&d, &cred, json!({"type": "ez2_host_add", "code": CODE})).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("ez2_key_need_own")),
        "reason: new_customer_on_the_shared_key {}",
        r.body
    );
    assert_eq!(n.load(Ordering::SeqCst), 0, "reason: need_own_asked");
    // one that has always used the shared key renews on it (PLAN-onekey-per-customer §4)
    let old = json!([{"id": "z_ffeeddccbbaa9988", "code": "ffeeddccbbaa9988", "customer": "acmetrade",
        "role": "owner", "key_id": "ez2s-ffeeddccbbaa9988-it", "expires_at": 2_109_081_600u64, "ca_fp": ""}]);
    std::fs::create_dir_all(data.join("ez2host")).unwrap();
    std::fs::write(data.join("ez2host/hosts.json"), old.to_string()).unwrap();

    // the owner is asked first; nothing is kept before the answer
    let r = act(&d, &cred, json!({"type": "ez2_host_add", "code": CODE})).await;
    assert_eq!(r.code, 202, "reason: taken_unasked {}", r.body);
    let ticket = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 1).await;
    let r = act(&d, &cred, json!({"type": "ez2_host_list"})).await;
    let ids = |r: &Reply| -> Vec<String> {
        let hosts = r.json["hosts"].as_array().unwrap();
        let id = |h: &Value| h["id"].as_str().unwrap().to_owned();
        hosts.iter().map(id).collect()
    };
    assert_eq!(
        ids(&r),
        ["z_ffeeddccbbaa9988"],
        "reason: kept_before_answer"
    );
    let r = act(
        &d,
        &cred,
        json!({"type": "ez2_host_add", "code": CODE, "ticket": ticket}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let card = json!({"id": "z_00112233445566aa", "kind": "ez2", "code": "00112233", "customer": "acmetrade", "role": "owner", "expires_at": 2_109_081_600u64, "state": "no_endpoint"});
    assert_eq!(r.json["host"], card, "reason: card_fields");
    // the old card goes, the renewed one stays
    let gone = json!({"type": "ez2_host_remove", "id": "z_ffeeddccbbaa9988"});
    let r = act(&d, &cred, gone).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(&d, &cred, json!({"type": "ez2_host_list"})).await;
    // H6 甲 (7db6f39259): the list also carries the card's group; no plan answer read yet here
    let card = json!({"group": {"key": "acmetrade", "name": null, "name_state": "unread"}, "id": "z_00112233445566aa", "kind": "ez2", "code": "00112233", "customer": "acmetrade", "role": "owner", "expires_at": 2_109_081_600u64, "state": "no_endpoint"});
    assert_eq!(r.json["hosts"], json!([card]), "reason: listed");
    // DECISION-council-ez2scope 0b: the page draws the card's buttons from aibd's table
    assert_eq!(
        r.json["actions"].as_array().map(Vec::len),
        Some(aibd::ez2_host::ACTIONS.len()),
        "reason: table_not_listed {}",
        r.body
    );
    for word in ["addr", "user", "port", "hostkey", "100.", "AAAA"] {
        assert!(!r.body.contains(word), "reason: card_says_{word}");
    }
    let r = act(&d, &cred, json!({"type": "ez2_host_add", "code": CODE})).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("ez2_code_known")),
        "{}",
        r.body
    );
    assert_eq!(n.load(Ordering::SeqCst), 1, "reason: known_code_asked");

    // actions: only the three, only with the sheet's endpoint file
    let run = |action: &str| json!({"type": "ez2_host_run", "id": "z_00112233445566aa", "action": action});
    let r = act(&d, &cred, run("restart")).await;
    assert_eq!(r.json["code"], "ez2_action", "{}", r.body);
    let r = act(&d, &cred, run("status")).await;
    assert_eq!(r.json["code"], "ez2_no_endpoint", "{}", r.body);
    // a host that answers nothing (nothing listens there): unreachable, no ssh words sent back
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    std::fs::write(
        data.join("ez2host/endpoint"),
        format!("addr 127.0.0.1\nport {port}\nhostkey {HOSTKEY}\n"),
    )
    .unwrap();
    let r = act(&d, &cred, run("status")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("ez2_unreachable")),
        "{}",
        r.body
    );
    let r = act(&d, &cred, json!({"type": "ez2_host_list"})).await;
    assert_eq!(r.json["hosts"][0]["state"], "ok", "{}", r.body);

    // 0d (3e53b REVIEW-ctlread 甲): the start-up token (`bearer: None`) reads the two listed
    // acts and nothing else; refused before the body is read, an unknown type alike (403)
    for other in [
        json!({"type": "ez2_host_add", "code": CODE}),
        json!({"type": "ez2_host_remove", "id": "z_00112233445566aa"}),
        json!({"type": "ez2_host_key"}),
        json!({"type": "managed_host_list"}),
        json!({"type": "managed_host_candidates"}),
        json!({"type": "managed_host_add"}),
        json!({"type": "managed_host_remove"}),
        json!({"type": "test_host_add"}),
        json!({"type": "seat_input", "seat_id": "seat_x", "text": "hi"}),
        json!({"type": "no_such_act"}),
        json!({"no_type": 1}),
    ] {
        let r = token_act(&d, other.clone()).await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("ctl_not_read")),
            "reason: token_not_refused {other} {}",
            r.body
        );
    }
    // the same answer as the page's, byte for byte
    let page = act(&d, &cred, json!({"type": "ez2_host_list"})).await;
    let ctl = token_act(&d, json!({"type": "ez2_host_list"})).await;
    assert_eq!(
        (ctl.code, &ctl.body),
        (200, &page.body),
        "reason: ctl_answer_differs"
    );
    // a run asks through command(): a name off the table is refused as on the page
    let r = token_act(&d, run("restart")).await;
    assert_eq!(
        r.json["code"], "ez2_action",
        "reason: token_run_unlisted {}",
        r.body
    );
    // one card's gate at most once a second, the page and the token alike (6)
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let r = token_act(&d, run("status")).await;
    assert_eq!(r.json["code"], "ez2_unreachable", "{}", r.body);
    let r = act(&d, &cred, run("status")).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (429, Some("ez2_too_fast")),
        "reason: gate_asked_twice_a_second {}",
        r.body
    );
    // one event per answered call: its type, status and caller kind, never the body or answer (5)
    let r = d.call("GET", "/api/v1/events?cursor=0", None, None).await;
    let mine: Vec<&Value> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "act.ctl_read")
        .collect();
    assert_eq!(mine.len(), 3, "reason: ctl_read_not_journaled {mine:?}");
    for e in &mine {
        let mut keys: Vec<&str> = e["payload"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["caller", "status", "type"],
            "reason: ctl_read_journals_more {e}"
        );
    }
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    // taken away here: card and certificate gone
    let r = act(
        &d,
        &cred,
        json!({"type": "ez2_host_remove", "id": "z_00112233445566aa"}),
    )
    .await;
    assert_eq!(r.json["done"], true, "{}", r.body);
    assert!(
        !data.join("ez2host/z_00112233445566aa-cert.pub").exists(),
        "reason: certificate_left"
    );
    let r = act(&d, &cred, json!({"type": "ez2_host_list"})).await;
    assert_eq!(r.json["hosts"], json!([]), "{}", r.body);
    d.shutdown().await;
}
