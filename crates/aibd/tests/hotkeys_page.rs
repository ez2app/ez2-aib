#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The shortcuts over the real routes: only the built-in page reads and sets them, and a press of
//! a system-wide key goes to the one page used last, once, under the pairing that opened its
//! stream. It is never in the stored events, and a reconnect does not bring it back.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

fn open(addr: SocketAddr, token: &str, query: &str) -> TcpStream {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let req = format!(
        "GET /api/v1/events/stream{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).unwrap();
    s
}

/// What comes until `want` is in it, or `ms` passed.
fn read(s: &mut TcpStream, want: &str, ms: u64) -> String {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < end && !String::from_utf8_lossy(&got).contains(want) {
        if let Ok(n) = s.read(&mut buf) {
            got.extend_from_slice(&buf[..n]);
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// The field `k` of the last `event: hotkey` block that has it.
fn told(text: &str, k: &str) -> Option<String> {
    let mut lines = text.lines();
    let mut out = None;
    while let Some(l) = lines.next() {
        if l.trim() == "event: hotkey" {
            let d = lines.next().and_then(|d| d.strip_prefix("data: "))?;
            let v: Value = serde_json::from_str(d).ok()?;
            out = v[k].as_str().map(str::to_owned).or(out);
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_sets_the_shortcuts() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let act = |c: &str, b: Value| {
        let (d, c, b) = (&d, c.to_owned(), b.to_string());
        async move { d.call("POST", "/api/v1/act", Some(&c), Some(&b)).await }
    };
    let on = json!({"type": "hotkeys_set", "global": {"on": true, "keys": {"rail": "C-A-F9", "ask": "", "shot": ""}}});
    // the one folder of this process: the other test's aibd may have set it first
    let data = aibd::bridge_cfg::dir().unwrap();
    let file = data.join(aibd::hotkey_cfg::FILE);
    for b in [
        on.clone(),
        json!({"type": "hotkeys_get"}),
        json!({"type": "hotkey_used", "page": "hp_x", "ago_s": 0}),
        json!({"type": "hotkey_take", "page": "hp_x", "n": "hk_x"}),
    ] {
        for (c, why) in [(&tok, "seat"), (&user, "user_page")] {
            let r = act(c, b.clone()).await;
            assert!(
                r.code == 403 && r.body.contains("page_only"),
                "reason: {why}_reached_the_shortcuts {b} {} {}",
                r.code,
                r.body
            );
        }
    }
    assert!(!file.exists(), "reason: refused_set_written");
    let r = act(&cred, json!({"type": "hotkeys_get"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["global"]["on"], false, "reason: on_by_default");
    let r = act(&cred, on).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["global"]["keys"]["rail"], "C-A-F9", "{}", r.body);
    assert!(file.exists(), "reason: not_kept");
    let same = json!({"type": "hotkeys_set", "keys": {"shot": "C-A-F9", "rec": "", "pick": ""}});
    let r = act(&cred, same).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("hotkey_taken")),
        "reason: same_key_twice {}",
        r.body
    );
    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    for a in ["hotkeys_get", "hotkeys_set", "hotkey_used", "hotkey_take"] {
        assert!(
            v.body.contains(&format!("\"{a}\"")),
            "reason: act_not_listed {a}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_goes_once_to_the_page_used_last() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let (addr, start) = d.addr_token();
    let one = d.page(true).await;
    let two = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let yes = |c: &str, b: Value| {
        let (d, c, b) = (&d, c.to_owned(), b.to_string());
        async move {
            let r = d.call("POST", "/api/v1/act", Some(&c), Some(&b)).await;
            assert_eq!(r.code, 200, "{}", r.body);
            r.json["ok"] == true
        }
    };
    let used = |p: &str, ago: u32| json!({"type": "hotkey_used", "page": p, "ago_s": ago});
    let take = |p: &str, n: &str| json!({"type": "hotkey_take", "page": p, "n": n});
    // none of these is told of keys: not a page, a user folder page, one seat's stream, a page
    // that did not ask
    for (c, q, why) in [
        (&start, "?keys=1", "startup_token"),
        (&tok, "?keys=1", "seat"),
        (&user, "?keys=1", "user_page"),
        (&one, "?keys=1&aggregate_id=x", "one_seat_stream"),
        (&one, "", "not_asked"),
    ] {
        let t = read(&mut open(addr, c, q), "event: hotkey", 700);
        assert!(told(&t, "page").is_none(), "reason: {why}_joined {t}");
    }
    let mut a = open(addr, &one, "?keys=1");
    let mut b = open(addr, &two, "?keys=1");
    let pa = told(&read(&mut a, "hp_", 5000), "page").expect("reason: page_not_joined");
    let pb = told(&read(&mut b, "hp_", 5000), "page").expect("reason: page_not_joined");
    assert!(
        !yes(&two, used(&pa, 0)).await,
        "reason: other_pairing_spoke"
    );
    assert!(yes(&one, used(&pa, 60)).await && yes(&two, used(&pb, 5)).await);
    aibd::hotkeys::press(2);
    let t = read(&mut b, "\"n\"", 5000);
    assert_eq!(
        told(&t, "do").as_deref(),
        Some("ask"),
        "reason: not_told {t}"
    );
    let n = told(&t, "n").unwrap();
    let t = read(&mut a, "\"n\"", 500);
    assert!(told(&t, "n").is_none(), "reason: both_pages_told {t}");
    assert!(
        !yes(&one, take(&pb, &n)).await,
        "reason: other_pairing_took"
    );
    assert!(!yes(&one, take(&pa, &n)).await, "reason: other_page_took");
    assert!(yes(&two, take(&pb, &n)).await, "reason: not_given");
    assert!(!yes(&two, take(&pb, &n)).await, "reason: taken_twice");
    // nowhere in the stored events, and not told again on a new stream
    let r = d.call("GET", "/api/v1/events", Some(&one), None).await;
    assert!(
        r.code == 200 && !r.body.contains(&n) && !r.body.contains("hotkey"),
        "reason: press_stored {}",
        r.body
    );
    drop(b);
    let mut b = open(addr, &two, "?keys=1");
    let t = read(&mut b, "\"n\"", 700);
    assert!(told(&t, "n").is_none(), "reason: press_replayed {t}");
    let pb2 = told(&t, "page").expect("reason: page_not_joined");
    assert!(
        pb2 != pb && !yes(&two, used(&pb, 0)).await,
        "reason: old_number_lives"
    );
    // the new stream has not said it was used: the other page gets the key
    aibd::hotkeys::press(1);
    let t = read(&mut a, "\"n\"", 5000);
    assert_eq!(
        told(&t, "do").as_deref(),
        Some("rail"),
        "reason: not_told {t}"
    );
}
