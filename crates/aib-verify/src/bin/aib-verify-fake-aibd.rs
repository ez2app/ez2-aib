//! A stand-in for aibd that tests/smoke.rs runs the two smokes on: it behaves like aibd (start-up
//! line, token file, run/aibd.json, 401 without the token, Host check, sessions), with one
//! `FAKE_MODE` for each way of being wrong. Never shipped, and it opens nothing but loopback.
//! Called with `smoke-tree <marker> <stop>` it is the program of a session, with one child.
//! It signals no pid: a tree that "was killed" ends on the smoke's own stop file, written early.
#![allow(clippy::disallowed_methods)] // a test program that waits by design (ADR 0005 is aibd's)

use serde_json::{json, Value};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

type R<T> = Result<T, Box<dyn std::error::Error>>;
const TOKEN: &str = "t0ken";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["smoke-tree", marker, stop] => tree(Path::new(marker), Path::new(stop)),
        ["smoke-wait", stop] => {
            wait_for(Path::new(stop));
            Ok(())
        }
        _ => serve(&std::env::var("FAKE_MODE").unwrap_or_default()),
    };
    if let Err(e) = done {
        eprintln!("fake: {e}");
        std::process::exit(2);
    }
}

fn wait_for(stop: &Path) {
    let end = Instant::now() + Duration::from_secs(120);
    while !stop.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn tree(marker: &Path, stop: &Path) -> R<()> {
    let late = std::env::var("FAKE_DELAY_MS")
        .ok()
        .and_then(|v| v.parse().ok());
    std::thread::sleep(Duration::from_millis(late.unwrap_or(0)));
    let mut child = Command::new(std::env::current_exe()?)
        .arg("smoke-wait")
        .arg(stop)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let tmp = marker.with_extension("tmp");
    std::fs::write(&tmp, format!("{} {}", std::process::id(), child.id()))?;
    std::fs::rename(&tmp, marker)?;
    wait_for(stop);
    child.wait()?;
    Ok(())
}

fn err(code: &str) -> Value {
    json!({ "code": code, "message": code, "request_id": "0123456789abcdef" })
}

fn serve(mode: &str) -> R<()> {
    eprintln!("fake: up");
    if mode == "no_start" {
        return Err("config error".into());
    }
    // as aibd: a listed program's path is whole and has no `..`
    if let Ok(p) = std::env::var("AIBD_SESSION_POLICY") {
        let list: Value = serde_json::from_str(&std::fs::read_to_string(p)?)?;
        let at = PathBuf::from(list["programs"][0]["path"].as_str().unwrap_or(""));
        if !at.is_absolute() || at.components().any(|c| c == Component::ParentDir) {
            return Err(format!("{}: path must be absolute without '..'", at.display()).into());
        }
    }
    if mode == "hang" {
        std::thread::sleep(Duration::from_secs(60));
    }
    let run = PathBuf::from(std::env::var("AIBD_DATA_DIR")?).join("run");
    std::fs::create_dir_all(&run)?;
    let srv = TcpListener::bind(std::env::var("AIBD_BIND")?)?;
    let port = srv.local_addr()?.port();
    let token_file = run.join("aibd.token");
    std::fs::write(&token_file, TOKEN)?;
    let pid = std::process::id() + u32::from(mode == "wrong_pid");
    std::fs::write(
        run.join("aibd.json"),
        json!({ "pid": pid, "port": port }).to_string(),
    )?;
    println!("not the line");
    println!(
        "{}",
        json!({ "listening": format!("127.0.0.1:{port}"), "token_file": token_file })
    );
    let mut session: Option<(Child, PathBuf)> = None;
    for s in srv.incoming() {
        // one question at a time is enough for the smokes, which ask one after the other
        let _ = answer(s?, mode, port, &mut session);
    }
    Ok(())
}

fn answer(s: TcpStream, mode: &str, port: u16, session: &mut Option<(Child, PathBuf)>) -> R<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut first = String::new();
    r.read_line(&mut first)?;
    let (mut host, mut auth, mut len) = (String::new(), String::new(), 0usize);
    loop {
        let mut l = String::new();
        r.read_line(&mut l)?;
        let Some((k, v)) = l.trim_end().split_once(": ") else {
            break;
        };
        match k.to_ascii_lowercase().as_str() {
            "host" => v.clone_into(&mut host),
            "authorization" => v.clone_into(&mut auth),
            "content-length" => len = v.parse()?,
            _ => {}
        }
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    let mut f = first.split(' ');
    let (method, path) = (f.next().unwrap_or(""), f.next().unwrap_or(""));
    if host != format!("127.0.0.1:{port}") && mode != "any_host" {
        let (code, body) = match mode {
            "bad_host_500" => (500, err("internal")),
            "bad_host_404" => (404, err("not_found")),
            "bad_host_401" => (401, err("unauthorized")),
            "bad_host_421" => (421, json!({})),
            "bad_host_wrong_code" => (403, err("origin_not_allowed")),
            "bad_host_no_body" => (403, Value::Null),
            "bad_host_500_right_code" => (500, err("host_not_allowed")),
            _ => (403, err("host_not_allowed")),
        };
        return say(s, code, &body);
    }
    if path == "/api/v1/health" {
        let word = if mode == "health_not_ok" {
            "not_ok"
        } else {
            "ok"
        };
        return say(s, 200, &json!({ "status": word }));
    }
    if mode == "open_metrics" && path == "/api/v1/metrics" {
        return say(s, 200, &json!({}));
    }
    if auth != format!("Bearer {TOKEN}") {
        let body = if mode == "noauth_no_code" {
            json!({})
        } else {
            err("unauthorized")
        };
        return say(s, 401, &body);
    }
    if !path.starts_with("/api/v1/sessions") {
        return say(s, 200, &json!({}));
    }
    if mode == "absent" {
        return say(s, 404, &err("not_found"));
    }
    match (method, session) {
        ("POST", slot) => {
            let v: Value = serde_json::from_slice(&body)?;
            let argv: Vec<&str> = v["argv"]
                .as_array()
                .ok_or("argv")?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let [program, rest @ ..] = &argv[..] else {
                return say(s, 400, &err("argv"));
            };
            let c = Command::new(program)
                .args(rest)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let pid = c.id();
            *slot = Some((c, PathBuf::from(rest.last().ok_or("stop file")?)));
            say(s, 201, &json!({ "id": "s1", "pid": pid }))
        }
        ("GET", Some((c, _))) => {
            let word = if c.try_wait()?.is_none() {
                "running"
            } else {
                "killed"
            };
            say(s, 200, &json!({ "state": word }))
        }
        ("DELETE", Some((c, stop))) => {
            if mode == "leaky" {
                c.kill()?; // its child stays
            } else {
                std::fs::write(stop, "")?;
            }
            c.wait()?;
            let (state, status, reason, left) = match mode {
                "clean" | "leaky" => ("killed", "clean", None, json!([])),
                "unconfirmed" => ("stop_unconfirmed", "tree_not_clean", None, json!([1])),
                "otherreason" => (
                    "stop_unconfirmed",
                    "unverified",
                    Some("lineage_unavailable"),
                    json!([]),
                ),
                "killedunv" => ("killed", "unverified", Some("observed_clean"), json!([])),
                _ => (
                    "stop_unconfirmed",
                    "unverified",
                    Some("observed_clean"),
                    json!([]),
                ),
            };
            let stop = json!({ "status": status, "reason": reason, "survivors": left });
            say(s, 200, &json!({ "state": state, "stop": stop }))
        }
        _ => say(s, 404, &err("not_found")),
    }
}

fn say(mut s: TcpStream, code: u16, body: &Value) -> R<()> {
    let b = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    write!(
        s,
        "HTTP/1.1 {code} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
        b.len()
    )?;
    Ok(())
}
