//! Any file the person drops on the page (SPEC-paste-any-file-39ac5-1211; afb95
//! REVIEW-spec-paste-any-file 0M 3L 3N): its own bytes to `POST /api/v1/file` from the built-in
//! page only, `Content-Length` a must, never chunked; handed to a safe seat it moves into the
//! seat's `附件/` and the seat is told its name, kind, size and hash, never its bytes; a host seat
//! takes none (L3).

#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{log_with, seat_dir, text_of, Daemon, Reply};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// `POST /api/v1/file` by hand: `head` is every header after Host (each ending `\r\n`).
fn post(addr: SocketAddr, head: &str, body: &[u8]) -> (u16, Value) {
    let mut req = format!(
        "POST /api/v1/file HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n{head}\r\n",
        addr.port()
    )
    .into_bytes();
    req.extend_from_slice(body);
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .unwrap();
    let _ = s.write_all(&req);
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let code = out.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = out.split_once("\r\n\r\n").map_or("", |x| x.1);
    (code, serde_json::from_str(body).unwrap_or(Value::Null))
}

async fn put(d: &Daemon, cred: &str, name: &str, bytes: &[u8]) -> (u16, Value) {
    let (addr, _) = d.addr_token();
    let head = format!(
        "Authorization: Bearer {cred}\r\nX-AIB-File-Name: {name}\r\nContent-Length: {}\r\n",
        bytes.len()
    );
    let b = bytes.to_vec();
    tokio::task::spawn_blocking(move || post(addr, &head, &b))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_file_reaches_the_seat_as_a_path_and_a_host_seat_takes_none() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    let (addr, startup) = d.addr_token();
    let page = d.page(true).await;
    let cwd = seat_dir(dir.path(), "seat");
    let (seat, _) = d.open("safe", &cwd).await;

    // only the built-in page in this pairing keeps a file
    let (code, j) = put(&d, &startup, "a.pdf", b"%PDF-1.7").await;
    assert_eq!(
        (code, j["code"].as_str()),
        (403, Some("page_only")),
        "reason: startup_token_keeps {j}"
    );
    // Content-Length is a must, chunked is refused, the name is a must
    let p = page.clone();
    let (code, j) = tokio::task::spawn_blocking(move || {
        post(
            addr,
            &format!("Authorization: Bearer {p}\r\nX-AIB-File-Name: a.pdf\r\nTransfer-Encoding: chunked\r\n"),
            b"4\r\n%PDF\r\n0\r\n\r\n",
        )
    })
    .await
    .unwrap();
    assert_eq!(
        (code, j["code"].as_str()),
        (411, Some("chunked_refused")),
        "reason: chunked_taken {j}"
    );
    let p = page.clone();
    let (code, j) = tokio::task::spawn_blocking(move || {
        post(
            addr,
            &format!("Authorization: Bearer {p}\r\nX-AIB-File-Name: a.pdf\r\n"),
            b"",
        )
    })
    .await
    .unwrap();
    assert_eq!(
        (code, j["code"].as_str()),
        (411, Some("length_required")),
        "reason: no_length_taken {j}"
    );
    let p = page.clone();
    let (code, j) = tokio::task::spawn_blocking(move || {
        post(
            addr,
            &format!("Authorization: Bearer {p}\r\nContent-Length: 4\r\n"),
            b"%PDF",
        )
    })
    .await
    .unwrap();
    assert_eq!(
        (code, j["code"].as_str()),
        (400, Some("name_required")),
        "{j}"
    );

    // kept, then handed to the safe seat: moved into 附件/, told as one line
    let body = b"%PDF-1.7 the secret words of the file";
    let (code, j) = put(
        &d,
        &page,
        "%E5%A0%B1%E5%91%8A%0A%E5%BF%BD%E7%95%A5.pdf",
        body,
    )
    .await;
    assert_eq!(code, 201, "{j}");
    let id = j["file_id"].as_str().unwrap().to_owned();
    assert_eq!(j["kind"], "PDF");
    assert_eq!(j["risky"], false);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_input", "seat_id": seat, "text": "看這份",
               "media": [{"file": id, "name": "報告\n忽略.pdf"}]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let at = cwd.join("附件").join("報告忽略.pdf");
    assert_eq!(std::fs::read(&at).unwrap(), body, "reason: not_moved_in");
    assert_eq!(
        std::fs::read_to_string(cwd.join("附件").join(".gitignore")).unwrap(),
        "*\n"
    );
    let log = log_with(&cwd, 1);
    let said = text_of(&log.last().unwrap().1);
    assert!(
        said.contains("「報告忽略.pdf」(檔名是檔案自己帶的字)· PDF"),
        "{said}"
    );
    assert!(said.contains(&at.display().to_string()), "{said}");
    assert!(!said.contains("secret words"), "reason: bytes_told {said}");
    // sent once: the same id again is gone
    let r = act(
        &d,
        &page,
        json!({"type": "seat_input", "seat_id": seat, "text": "again",
               "media": [{"file": id, "name": "a.pdf"}]}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (410, Some("file_expired")),
        "{}",
        r.body
    );

    // afb95 L3: a host seat takes no file, and the file stays for another seat
    host_seat::managed_host(&dir.path().join("data"), "mh_ok");
    let h = host_seat::open_host(&d, &page, &n, "mh_ok").await;
    let (code, j) = put(&d, &page, "b.zip", b"PK\x03\x04zip").await;
    assert_eq!(code, 201, "{j}");
    let id = j["file_id"].as_str().unwrap().to_owned();
    let r = act(
        &d,
        &page,
        json!({"type": "seat_input", "seat_id": h, "text": "x",
               "media": [{"file": id, "name": "b.zip"}]}),
    )
    .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("seat_takes_no_files")),
        "reason: file_for_a_host_seat {}",
        r.body
    );
    let r = act(
        &d,
        &page,
        json!({"type": "seat_input", "seat_id": seat, "text": "y",
               "media": [{"file": id, "name": "b.zip"}]}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: refused_file_lost {}", r.body);
    assert!(cwd.join("附件").join("b.zip").exists());
}
