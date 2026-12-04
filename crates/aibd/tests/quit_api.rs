#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // waits for aibd to be gone on a plain sleep
#![cfg(unix)]

//! 無終端機第 2 段 (3e53b REVIEW-win-no-console-plan-r0 M1 and 16:10): the page's 「結束 AIB」
//! is `{"type":"aib_quit"}` on `POST /api/v1/act`. A real aibd is asked by everyone who must
//! not end it (no credential, a wrong one, a foreign Origin, a foreign Host, a GET, a plain
//! text form, an unconfirmed page, a user folder page, a seat, the start-up token) and answers
//! each without stopping; then
//! the confirmed page asks and aibd ends. One test function: the ask wakes every aibd waiting
//! in this process.
//!
//! Keep it one test function: `aibd::quit::times_asked()` counts every ask in this process
//! (a process-global static), so a second test here that asks would move the count the first
//! one reads (3e53b / c2f0b N on 2aaf2af977). Another asking test goes in its own binary.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const QUIT: &str = r#"{"type":"aib_quit"}"#;

/// One request with exactly these headers (the harness's own always sends this aibd's Host).
fn send(addr: SocketAddr, method: &str, headers: &str, body: &str) -> (u16, String) {
    let req = format!(
        "{method} /api/v1/act HTTP/1.1\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let code = out.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, out)
}

/// The health answer's body when aibd answers 200, else none.
fn health_body(addr: SocketAddr) -> Option<String> {
    let mut s = TcpStream::connect(addr).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.starts_with("HTTP/1.1 200").then_some(out)
}

/// aibd answers its health check.
fn alive(addr: SocketAddr) -> bool {
    let Ok(mut s) = TcpStream::connect(addr) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        addr.port()
    );
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.starts_with("HTTP/1.1 200")
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let (addr, token) = d.addr_token();
    let unconfirmed = d.page(false).await;
    let cred = d.page(true).await;
    // a user folder page: HTML an AI can write (f163c seg2a M1)
    let user = d.page_form(true, "&to=user").await;
    // a seat: the AI on the same account (3e53b seg2a N1)
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let seat_tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let port = addr.port();
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let own = format!("Origin: http://127.0.0.1:{port}\r\n");
    let json = "Content-Type: application/json\r\n";
    let bearer = |t: &str| format!("Authorization: Bearer {t}\r\n");
    let cases: Vec<(&str, String, &str, &str)> = vec![
        ("no_credential", format!("{host}{own}{json}"), "POST", QUIT),
        (
            "wrong_credential",
            format!("{host}{own}{json}{}", bearer("not-a-credential")),
            "POST",
            QUIT,
        ),
        (
            "foreign_origin",
            format!(
                "{host}Origin: https://evil.example\r\n{json}{}",
                bearer(&cred)
            ),
            "POST",
            QUIT,
        ),
        (
            "foreign_host",
            format!("Host: evil.example:{port}\r\n{own}{json}{}", bearer(&cred)),
            "POST",
            QUIT,
        ),
        ("get", format!("{host}{own}{}", bearer(&cred)), "GET", ""),
        // what a cross-site form can send: text/plain and no header of its own. It carries no
        // credential, so the guard's 401 stops it first; text/plain itself is shown by the
        // next case, which has a valid one (f163c seg2a N3)
        (
            "plain_form",
            format!("{host}Origin: https://evil.example\r\nContent-Type: text/plain\r\n"),
            "POST",
            QUIT,
        ),
        (
            "plain_text_with_credential",
            format!("{host}{own}Content-Type: text/plain\r\n{}", bearer(&cred)),
            "POST",
            QUIT,
        ),
        (
            "unconfirmed_page",
            format!("{host}{own}{json}{}", bearer(&unconfirmed)),
            "POST",
            QUIT,
        ),
        (
            "user_folder_page",
            format!("{host}{own}{json}{}", bearer(&user)),
            "POST",
            QUIT,
        ),
        (
            "seat_token",
            format!("{host}{own}{json}{}", bearer(&seat_tok)),
            "POST",
            QUIT,
        ),
        (
            "startup_token",
            format!("{host}{own}{json}{}", bearer(&token)),
            "POST",
            QUIT,
        ),
    ];
    for (name, headers, method, body) in &cases {
        let (h, m, b) = (headers.clone(), method.to_string(), body.to_string());
        let (code, out) = tokio::task::spawn_blocking(move || send(addr, &m, &h, &b))
            .await
            .unwrap();
        assert!(
            (400..500).contains(&code),
            "reason: {name} refused ({code}): {out}"
        );
        assert!(!out.contains("\"quitting\""), "reason: {name} not quitting");
        // the seat's ask must reach the end of the seat path (seat_send's own refusal), past
        // every branch a seat act could take: refused earlier would leave QT5 unproven (90856,
        // f163c, ebab8 17:07)
        if *name == "seat_token" {
            assert!(
                code == 400 && out.contains("\"unknown_act_type\""),
                "reason: seat_token refused by the seat path itself ({code}): {out}"
            );
        }
        // aibd keeps answering while it stops its sessions: the ask itself is what must not happen
        assert_eq!(
            aibd::quit::times_asked(),
            0,
            "reason: {name} never asked aibd to quit"
        );
        assert!(
            tokio::task::spawn_blocking(move || alive(addr))
                .await
                .unwrap(),
            "reason: {name} aibd still running"
        );
        // f163c / ebab8 12-04 00:16: a refused ask leaves health saying it is not quitting
        let h = tokio::task::spawn_blocking(move || health_body(addr))
            .await
            .unwrap()
            .unwrap_or_default();
        assert!(
            h.contains("\"quitting\":false"),
            "reason: {name} health_not_quitting {h}"
        );
    }

    // the confirmed page: accepted, and aibd is gone
    let h = format!("{host}{own}{json}{}", bearer(&cred));
    let (code, out) = tokio::task::spawn_blocking(move || send(addr, "POST", &h, QUIT))
        .await
        .unwrap();
    assert_eq!(code, 202, "reason: page_accepted {out}");
    assert_eq!(aibd::quit::times_asked(), 1, "reason: the_page_asked_once");
    assert!(
        out.contains("\"quitting\":true"),
        "reason: page_answer {out}"
    );
    // while it winds down (if it still answers), health says quitting: other tabs keep waiting
    let h = tokio::task::spawn_blocking(move || health_body(addr))
        .await
        .unwrap();
    if let Some(h) = h {
        assert!(
            h.contains("\"quitting\":true"),
            "reason: health_quitting_while_winding_down {h}"
        );
    }
    let gone = tokio::task::spawn_blocking(move || {
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until {
            if !alive(addr) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    })
    .await
    .unwrap();
    assert!(gone, "reason: aibd_ended_after_the_page_asked");
    drop(d);
}
