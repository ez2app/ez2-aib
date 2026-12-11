//! A user folder page (one an AI can write) keeps no file (afb95 REVIEW-spec-paste-any-file Q1).
//! Its own process: the user folder is set once per process.

#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use std::io::{Read, Write};
use std::net::TcpStream;

#[tokio::test(flavor = "multi_thread")]
async fn a_user_folder_page_keeps_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let web = dir.path().join("data").join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<p>mine</p>").unwrap();
    let user = d.page_form(true, "&to=user").await;
    let (addr, _) = d.addr_token();
    let out = tokio::task::spawn_blocking(move || {
        let req = format!(
            "POST /api/v1/file HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\
             Authorization: Bearer {user}\r\nX-AIB-File-Name: a.pdf\r\nContent-Length: 8\r\n\r\n%PDF-1.7",
            addr.port()
        );
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(30)))
            .unwrap();
        let _ = s.write_all(req.as_bytes());
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    })
    .await
    .unwrap();
    assert!(
        out.starts_with("HTTP/1.1 403") && out.contains("page_only"),
        "reason: user_page_keeps_a_file {out}"
    );
    let data = harness::data_path(dir.path());
    let kept: usize = ["media", "media.noindex"]
        .iter()
        .map(|m| {
            std::fs::read_dir(data.join(m).join("files"))
                .map(|r| r.count())
                .unwrap_or(0)
        })
        .sum();
    assert_eq!(kept, 0, "reason: user_page_file_written");
    d.shutdown().await;
}
