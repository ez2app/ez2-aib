//! The real aibd, started as launchd starts it (256 open files at most, the hard limit higher),
//! with more connections open than that: it still answers a new one.
#![cfg(unix)]
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// More than the 256 a launchd job starts with.
const HELD: usize = 320;

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn answer(addr: &str) -> std::io::Result<String> {
    let mut c = TcpStream::connect(addr)?;
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        c,
        "GET /api/v1/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    let mut got = String::new();
    c.read_to_string(&mut got)?;
    Ok(got.lines().next().unwrap_or_default().to_owned())
}

#[test]
fn an_aibd_started_with_256_open_files_answers_with_more_than_that_open() {
    // this test holds the other end of each connection
    let mine = aibd::open_files::raise().unwrap();
    assert!(
        mine > HELD as u64 + 64,
        "this machine's hard limit is too low to try: {mine}"
    );
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new("/bin/sh")
        .args(["-c", "ulimit -Sn 256 && exec \"$0\""])
        .arg(env!("CARGO_BIN_EXE_aibd"))
        .env("HOME", dir.path())
        .env("AIBD_DATA_DIR", dir.path().join("data"))
        .env("AIBD_BIND", "127.0.0.1:0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let _server = Server(child);
    let mut line = String::new();
    BufReader::new(out).read_line(&mut line).unwrap();
    let started: serde_json::Value = serde_json::from_str(&line).unwrap();
    let addr = started["listening"].as_str().unwrap().to_owned();
    let first = answer(&addr).unwrap();
    assert!(first.starts_with("HTTP/1.1 "), "{first}");

    let held: Vec<TcpStream> = (0..HELD)
        .map(|_| TcpStream::connect(&addr).unwrap())
        .collect();
    let then = answer(&addr);
    assert!(
        then.as_ref().is_ok_and(|l| *l == first),
        "reason: no_answer_past_256 {then:?}"
    );
    drop(held);
}
