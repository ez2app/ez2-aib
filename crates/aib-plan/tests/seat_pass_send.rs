//! 席的通行碼改放檔案 (afb95 12-15 1, 5): while aibd holds the tree, `aib-plan note` run in a
//! seat speaks with that seat's own token; when the pass file it is pointed at is gone or wrong it
//! says so and sends nothing (rc 3), never aibd's start-up token in its place. Out of a seat (no
//! pass file named) the start-up token goes as before. A stand-in aibd on loopback records what
//! came in; the real `aib-plan` program runs.
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ENV: &str = aib_plan::via_aibd::SEAT_PASS_ENV;
const BOOT: &str = "boot-token-0f3a";
const SEAT_TOK: &str = "seat-token-7c21";
/// What the stand-in reads when nothing but the test's own knock came in.
const KNOCK: &str = "KNOCK";

struct Aibd {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    listener: TcpListener,
}

fn aibd() -> Aibd {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let run = root.join("run");
    std::fs::create_dir_all(&run).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(
        run.join("aibd.json"),
        format!(r#"{{"ip":"127.0.0.1","port":{port}}}"#),
    )
    .unwrap();
    std::fs::write(run.join("aibd.token"), BOOT).unwrap();
    let data = root.join("data.json");
    std::fs::write(&data, r#"{"nodes":[]}"#).unwrap();
    let mark = serde_json::json!({"pid": std::process::id(), "run": run});
    std::fs::write(root.join("data.json.aibd"), mark.to_string()).unwrap();
    Aibd {
        _dir: dir,
        data,
        root,
        listener,
    }
}

/// One request off `l` (headers and the body its length says), answered 200.
fn serve_one(l: TcpListener) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let text = String::from_utf8_lossy(&got).to_string();
            if text == KNOCK {
                return text;
            }
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if body.len() >= len {
                    let answer = r#"{"id":"X1","fact":"ok"}"#;
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
                            answer.len()
                        )
                        .as_bytes(),
                    );
                    return text;
                }
            }
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return text,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
    })
}

fn note(a: &Aibd, pass: Option<&Path>) -> (Output, String) {
    let port = a.listener.local_addr().unwrap().port();
    let server = serve_one(a.listener.try_clone().unwrap());
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-plan"));
    c.args(["note", "X1", "hello", "--by", "a1b2c", "--data"])
        .arg(&a.data)
        .env_remove(ENV)
        .env_remove("AIB_SEAT");
    if let Some(p) = pass {
        c.env(ENV, p);
    }
    let out = c.output().unwrap();
    // let the stand-in go if nothing came: the knock is then the first thing it reads
    let knocked = match TcpStream::connect(("127.0.0.1", port)) {
        Ok(mut k) => {
            let _ = k.write_all(KNOCK.as_bytes());
            true
        }
        Err(_) => false,
    };
    let got = server.join().unwrap();
    // aib-plan's request came first: the knock still waits in the queue, take it off so the
    // next call's stand-in reads that call's request and not this knock (linmini 12-15:
    // `no_seat_no_boot "KNOCK"`, aib-plan left waiting its 30 s)
    if knocked && got != KNOCK {
        let _ = a.listener.accept();
    }
    (out, got)
}

fn pass_file(root: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
    let p = root.join(name);
    std::fs::write(&p, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    let _ = mode;
    p
}

#[test]
fn a_seat_speaks_with_its_own_pass_and_a_bad_pass_sends_nothing() {
    let a = aibd();
    // in a seat, a good pass: the seat's own token, never the start-up one
    let good = pass_file(&a.root, "seat_a1b2c", SEAT_TOK, 0o600);
    let (out, got) = note(&a, Some(&good));
    assert!(
        got.contains(&format!("Bearer {SEAT_TOK}")) && !got.contains(BOOT),
        "reason: own_pass_not_sent {got:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // out of a seat: the start-up token as before
    let (_, got) = note(&a, None);
    assert!(
        got.contains(&format!("Bearer {BOOT}")),
        "reason: no_seat_no_boot {got:?}"
    );
    // in a seat, the pass file gone / open to others: says so, sends nothing (rc 3)
    let gone = a.root.join("seat_gone");
    let mut bad = vec![gone];
    #[cfg(unix)]
    bad.push(pass_file(&a.root, "seat_open", SEAT_TOK, 0o644));
    for p in bad {
        let (out, got) = note(&a, Some(&p));
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(
            got,
            KNOCK,
            "reason: bad_pass_fell_back {} {got:?}",
            p.display()
        );
        assert_eq!(out.status.code(), Some(3), "reason: bad_pass_rc {err}");
        assert!(err.contains(ENV), "reason: bad_pass_unsaid {err}");
    }
}
