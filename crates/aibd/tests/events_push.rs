#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! S89-events-push (ADR 0003; ORDER-workspace-519d0-1118 第三波 2): `GET /api/v1/events/stream`
//! gives the stored events, then each new one as it is written, with no asking again; a
//! reconnect with `Last-Event-ID` starts after it; an open stream does not hold up aibd's stop.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

fn open(addr: SocketAddr, token: &str, last: Option<i64>) -> TcpStream {
    open_q(addr, token, "", last)
}

fn open_q(addr: SocketAddr, token: &str, query: &str, last: Option<i64>) -> TcpStream {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let extra = last.map_or(String::new(), |n| format!("Last-Event-ID: {n}\r\n"));
    let req = format!(
        "GET /api/v1/events/stream{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n{extra}\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).unwrap();
    s
}

/// Read until `want(text so far)` or 10 s; returns the text.
fn read_until(s: &mut TcpStream, want: impl Fn(&str) -> bool) -> String {
    let end = Instant::now() + Duration::from_secs(10);
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < end {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
        if want(&String::from_utf8_lossy(&got)) {
            break;
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

fn ids(text: &str) -> Vec<i64> {
    text.lines()
        .filter_map(|l| l.strip_prefix("id:"))
        .map(|v| v.trim().parse().unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_gets_new_events_pushed_and_resumes_after_its_last_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (addr, token) = d.addr_token();
    let _ = d.open("safe", &seat_dir(dir.path(), "a")).await;

    let t2 = token.clone();
    let first = tokio::task::spawn_blocking(move || {
        let mut s = open(addr, &t2, None);
        let head = read_until(&mut s, |t| t.contains("seat.opened"));
        (s, head)
    })
    .await
    .unwrap();
    let (mut s, head) = first;
    assert!(head.contains("text/event-stream"), "{head}");
    assert!(
        head.contains("seat.opened"),
        "reason: stored_events_not_sent {head}"
    );
    let before = *ids(&head).last().unwrap();

    // a new event is pushed on the same stream, no new request
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let pushed = tokio::task::spawn_blocking(move || {
        let t = read_until(&mut s, |t| t.contains(&b));
        (s, t)
    })
    .await
    .unwrap();
    let (s, more) = pushed;
    assert!(
        more.contains("seat.opened"),
        "reason: new_event_not_pushed {more}"
    );
    assert!(ids(&more).iter().all(|n| *n > before), "{more}");

    // a reconnect with the last id seen gets only what came after it
    let last = *ids(&more).last().unwrap();
    let t3 = token.clone();
    let again = tokio::task::spawn_blocking(move || {
        let mut s = open(addr, &t3, Some(last));
        read_until(&mut s, |t| t.contains("id:"))
    })
    .await
    .unwrap();
    assert!(
        ids(&again).iter().all(|n| *n > last),
        "reason: replay_before_last_id {again}"
    );

    // an open stream does not hold up the stop
    let stop = tokio::time::timeout(Duration::from_secs(15), d.shutdown()).await;
    assert!(stop.is_ok(), "reason: stop_waits_on_stream");
    drop(s);
}

/// b58db 12-16: `?types=…&from=now` sends only the types named and nothing stored before the
/// stream opened; a types, from or cursor-with-from it does not take is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_from_now_sends_only_the_types_it_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (addr, token) = d.addr_token();
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;

    let t2 = token.clone();
    let (s, head) = tokio::task::spawn_blocking(move || {
        let mut s = open_q(addr, &t2, "?types=seat.opened&from=now", None);
        // the answer's head: where it starts was read before it
        let head = read_until(&mut s, |t| t.contains("text/event-stream"));
        (s, head)
    })
    .await
    .unwrap();
    assert!(head.contains("text/event-stream"), "{head}");
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let b2 = b.clone();
    let got = tokio::task::spawn_blocking(move || {
        let mut s = s;
        read_until(&mut s, |t| t.contains(&b2))
    })
    .await
    .unwrap();
    let got = format!("{head}{got}");
    assert!(got.contains(&b), "reason: named_type_not_pushed {got}");
    assert!(!got.contains(&a), "reason: replayed_before_now {got}");
    let data: Vec<&str> = got
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .collect();
    assert!(!data.is_empty());
    assert!(
        data.iter().all(|l| l.contains(r#""type":"seat.opened""#)),
        "reason: other_type_sent {got}"
    );

    // b58db / 9ad07 12-16: a parameter the stream does not take, or one that does not read
    for q in [
        "?types=Seat.Opened",
        "?from=then",
        "?from=now&cursor=1",
        "?typez=seat.opened",
        "?cursor=1&since=now",
        "?cursor=abc",
    ] {
        let t3 = token.clone();
        let said = tokio::task::spawn_blocking(move || {
            let mut s = open_q(addr, &t3, q, None);
            read_until(&mut s, |t| t.contains("\r\n\r\n"))
        })
        .await
        .unwrap();
        assert!(
            said.starts_with("HTTP/1.1 400"),
            "reason: bad_query_taken {q} {said}"
        );
    }
    let _ = tokio::time::timeout(Duration::from_secs(15), d.shutdown()).await;
}

/// What comes until the chunked body's end, the connection's end, or `ms`: (text, ended).
fn read_to_end(s: &mut TcpStream, ms: u64) -> (String, bool) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < end {
        match s.read(&mut buf) {
            Ok(0) => return (String::from_utf8_lossy(&got).into_owned(), true),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
        let t = String::from_utf8_lossy(&got).into_owned();
        if t.contains("0\r\n\r\n") {
            return (t, true);
        }
    }
    (String::from_utf8_lossy(&got).into_owned(), false)
}

/// afb95 REVIEW-r45-relogin appendix 1 (M-backend): a page that revokes its pairing has its open
/// stream ended at once, not when the page goes away; another page's stream goes on receiving.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_pages_stream_ends_and_another_pages_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (addr, _) = d.addr_token();
    let (gone, kept) = (d.page(true).await, d.page(true).await);
    let q = "?types=seat.opened&from=now";
    let (g2, k2) = (gone.clone(), kept.clone());
    let (mut sg, mut sk) = tokio::task::spawn_blocking(move || {
        let mut sg = open_q(addr, &g2, q, None);
        let mut sk = open_q(addr, &k2, q, None);
        let hg = read_until(&mut sg, |t| t.contains("text/event-stream"));
        let hk = read_until(&mut sk, |t| t.contains("text/event-stream"));
        assert!(hg.contains("text/event-stream"), "{hg}");
        assert!(hk.contains("text/event-stream"), "{hk}");
        (sg, sk)
    })
    .await
    .unwrap();

    let t0 = Instant::now();
    let r = d
        .call("POST", "/api/v1/pair/revoke", Some(&gone), None)
        .await;
    assert_eq!(r.code, 204, "{}", r.body);
    let (sg, (said, ended)) = tokio::task::spawn_blocking(move || {
        let e = read_to_end(&mut sg, 8_000);
        (sg, e)
    })
    .await
    .unwrap();
    assert!(ended, "reason: revoked_stream_open {said}");
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "reason: revoked_stream_slow {:?}",
        t0.elapsed()
    );

    // the page not revoked is still told of a new seat
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let b2 = b.clone();
    let (sk, got) = tokio::task::spawn_blocking(move || {
        let t = read_until(&mut sk, |t| t.contains(&b2));
        (sk, t)
    })
    .await
    .unwrap();
    assert!(got.contains(&b), "reason: other_stream_ended {got}");
    drop((sg, sk));
    let _ = tokio::time::timeout(Duration::from_secs(15), d.shutdown()).await;
}

/// A read-only preview token from the confirmed page `page` (「看改好的」).
async fn preview_of(d: &Daemon, page: &str) -> String {
    let body = serde_json::json!({"type": "web_preview"}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(page), Some(&body)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let code = r.json["code"].as_str().unwrap().to_owned();
    let r = d
        .form("/api/v1/web/preview/redeem", &format!("code={code}"), None)
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["token"].as_str().unwrap().to_owned()
}

/// 9ad07 on cd5707e4b5: a preview's open stream ends when the pairing that made it is revoked;
/// a preview another pairing made goes on receiving.
#[tokio::test(flavor = "multi_thread")]
async fn a_previews_stream_ends_with_its_parent_pairing_and_anothers_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (addr, _) = d.addr_token();
    let (gone, kept) = (d.page(true).await, d.page(true).await);
    let (pg, pk) = (preview_of(&d, &gone).await, preview_of(&d, &kept).await);
    let q = "?types=seat.opened&from=now";
    let (mut sg, mut sk) = tokio::task::spawn_blocking(move || {
        let mut sg = open_q(addr, &pg, q, None);
        let mut sk = open_q(addr, &pk, q, None);
        let hg = read_until(&mut sg, |t| t.contains("text/event-stream"));
        let hk = read_until(&mut sk, |t| t.contains("text/event-stream"));
        assert!(hg.contains("text/event-stream"), "{hg}");
        assert!(hk.contains("text/event-stream"), "{hk}");
        (sg, sk)
    })
    .await
    .unwrap();

    let t0 = Instant::now();
    let r = d
        .call("POST", "/api/v1/pair/revoke", Some(&gone), None)
        .await;
    assert_eq!(r.code, 204, "{}", r.body);
    let (sg, (said, ended)) = tokio::task::spawn_blocking(move || {
        let e = read_to_end(&mut sg, 8_000);
        (sg, e)
    })
    .await
    .unwrap();
    assert!(ended, "reason: preview_stream_open {said}");
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "reason: preview_stream_slow {:?}",
        t0.elapsed()
    );

    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let b2 = b.clone();
    let (sk, got) = tokio::task::spawn_blocking(move || {
        let t = read_until(&mut sk, |t| t.contains(&b2));
        (sk, t)
    })
    .await
    .unwrap();
    assert!(got.contains(&b), "reason: other_preview_ended {got}");
    drop((sg, sk));
    let _ = tokio::time::timeout(Duration::from_secs(15), d.shutdown()).await;
}
