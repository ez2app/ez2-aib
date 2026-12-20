#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
//! A session's stdout / stderr on a real aibd, in its segment files (001c4 12-11): one record per
//! line, both streams closed at the end, read back after a restart, forwards and backwards; an
//! over-long line is cut, not split. POSIX only
//! (the test-only `aib-fixture-tree say`); the processes are tiny and end by
//! themselves.
#![cfg(unix)]
// test pacing / deadlines only, not daemon timers (ADR 0005 named exception)
#![allow(clippy::disallowed_methods)]

use aibd::allowlist::SessionPolicy;
use aibd::config::Config;
use aibd::server::{self, Started};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

mod common;

/// The program these tests start: only the fixture, no interpreter (S55).
fn policy() -> SessionPolicy {
    common::fx_policy()
}

struct Daemon {
    addr: SocketAddr,
    token: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    h: Option<tokio::task::JoinHandle<Result<(), server::StartError>>>,
}

async fn start(dir: &Path) -> Daemon {
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let (st_tx, st_rx) = tokio::sync::oneshot::channel::<Started>();
    let c = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        data_dir: dir.to_path_buf(),
        allowed_origins: vec![],
        max_sessions: 2,
        session_policy: policy(),
        persona_cards: None,
    };
    let h = tokio::spawn(async move {
        server::run(
            c,
            async {
                let _ = stop_rx.await;
            },
            move |s| {
                let _ = st_tx.send(s);
            },
        )
        .await
    });
    let st = match tokio::time::timeout(Duration::from_secs(20), st_rx)
        .await
        .unwrap()
    {
        Ok(st) => st,
        // the server ended before it said it started: show why instead of RecvError
        // bounded: a server that dropped the sender but still runs must not hang the test (ebb36 #683 N1)
        Err(_) => panic!(
            "aibd did not start: {:?}",
            tokio::time::timeout(Duration::from_secs(5), h).await
        ),
    };
    Daemon {
        addr: st.addr,
        token: std::fs::read_to_string(&st.token_path).unwrap(),
        stop: Some(stop_tx),
        h: Some(h),
    }
}

/// One raw HTTP/1.1 request (blocking).
fn raw(
    addr: SocketAddr,
    token: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> (u16, Value) {
    let port = addr.port();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Authorization: Bearer {token}\r\n"
    );
    match body {
        Some(b) => {
            req += &format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}",
                b.len()
            )
        }
        None => req += "Content-Length: 0\r\n\r\n",
    }
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let code: u16 = out.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    let json = out
        .split_once("\r\n\r\n")
        .and_then(|(_, b)| serde_json::from_str(b).ok())
        .unwrap_or(Value::Null);
    (code, json)
}

impl Daemon {
    async fn call(&self, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
        let (addr, token) = (self.addr, self.token.clone());
        let (m, p, b) = (
            method.to_string(),
            path.to_string(),
            body.map(str::to_string),
        );
        tokio::task::spawn_blocking(move || raw(addr, &token, &m, &p, b.as_deref()))
            .await
            .unwrap()
    }

    async fn shutdown(&mut self) {
        self.stop.take().unwrap().send(()).unwrap();
        self.h.take().unwrap().await.unwrap().unwrap();
    }
}

impl Daemon {
    /// Start `aib-fixture-tree say <items>` (`out:` / `err:` / `fill:`, see the fixture).
    async fn run(&self, items: &[&str]) -> String {
        let body = common::fx_body(&[&["say"], items].concat());
        let (code, s) = self.call("POST", "/api/v1/sessions", Some(&body)).await;
        assert_eq!(code, 201, "{s}");
        s["id"].as_str().unwrap().to_string()
    }

    /// Poll the output route until both streams are closed.
    async fn output(&self, id: &str) -> Vec<Value> {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let (code, v) = self
                .call("GET", &format!("/api/v1/sessions/{id}/output"), None)
                .await;
            assert_eq!(code, 200, "{v}");
            let items = v["output"].as_array().unwrap().clone();
            let closed = items
                .iter()
                .filter(|e| e["type"] == "session.output_closed")
                .count();
            if closed == 2 {
                return items;
            }
            assert!(Instant::now() < end, "streams not closed: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Poll the global events until session `id`'s segment is told closed; at most 30 s, then
    /// red (never skipped). Both streams' ends are told before the segment closes: the second
    /// end's event is written first, then the segment file is synced and its closing told
    /// (`SessionOutput::closed` → `output_seg::Writer::close`), so a reader can see both ends a
    /// moment before the segment's close (r42w 4b73f51e9a test host, under a full workspace).
    async fn segment_closed(&self, id: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let (code, ev) = self
                .call("GET", "/api/v1/events?cursor=0&limit=500", None)
                .await;
            assert_eq!(code, 200, "{ev}");
            let told = ev["events"].as_array().unwrap().iter().any(|e| {
                e["type"] == "session.output_segment"
                    && e["aggregate_id"] == format!("{id}/output_segments").as_str()
                    && e["payload"]["state"] == "closed"
            });
            if told {
                return ev;
            }
            assert!(Instant::now() < end, "reason: segment_not_told {ev}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

fn lines(items: &[Value], stream: &str) -> Vec<String> {
    items
        .iter()
        .filter(|e| e["type"] == "session.output" && e["payload"]["stream"] == stream)
        .map(|e| e["payload"]["line"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn output_lines_are_events_and_read_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = start(dir.path()).await;
    let id = d
        .run(&[
            r#"out:one\n{"type":"result","n":2}\n"#,
            r"err:oops\n",
            "out:no newline",
        ])
        .await;
    let items = d.output(&id).await;
    assert_eq!(
        lines(&items, "stdout"),
        vec!["one", r#"{"type":"result","n":2}"#, "no newline"],
        "{items:?}"
    );
    assert_eq!(lines(&items, "stderr"), vec!["oops"], "{items:?}");
    // one gap-free sequence across both streams
    let seqs: Vec<i64> = items
        .iter()
        .map(|e| e["sequence"].as_i64().unwrap())
        .collect();
    assert_eq!(
        seqs,
        (1..=seqs.len() as i64).collect::<Vec<_>>(),
        "{items:?}"
    );
    assert!(
        items.iter().all(|e| e["payload"]["cut"] != true),
        "{items:?}"
    );
    // paging: after= skips what was read
    let (_, page) = d
        .call(
            "GET",
            &format!("/api/v1/sessions/{id}/output?after=2&limit=1"),
            None,
        )
        .await;
    assert_eq!(page["output"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(page["output"][0]["sequence"], 3, "{page}");
    assert_eq!(page["next"], 3, "{page}");
    // backwards: before= gives the last ones before it, oldest first; both ⇒ 400
    let (_, page) = d
        .call(
            "GET",
            &format!("/api/v1/sessions/{id}/output?before=3&limit=1"),
            None,
        )
        .await;
    assert_eq!(page["output"][0]["n"], 2, "reason: before_not_read {page}");
    assert_eq!(
        (page["prev"].as_i64(), page["more_before"].as_bool()),
        (Some(2), Some(true)),
        "{page}"
    );
    let (_, page) = d
        .call(
            "GET",
            &format!("/api/v1/sessions/{id}/output?limit=2"),
            None,
        )
        .await;
    let last = items.len() as i64;
    assert_eq!(
        page["output"][1]["n"], last,
        "reason: newest_not_given {page}"
    );
    assert_eq!(page["prev"], last - 1, "{page}");
    let (code, _) = d
        .call(
            "GET",
            &format!("/api/v1/sessions/{id}/output?before=3&after=1"),
            None,
        )
        .await;
    assert_eq!(code, 400, "reason: before_and_after_taken");
    // the lines are in segment files, not on the global cursor: there, only where the segment is
    // and what the seat said (the result line, a copy for an older aibd)
    let ev = d.segment_closed(&id).await;
    let evs = ev["events"].as_array().unwrap();
    let said: Vec<&Value> = evs
        .iter()
        .filter(|e| e["type"] == "session.output")
        .collect();
    assert_eq!(said.len(), 1, "reason: every_line_an_event {ev}");
    assert_eq!(said[0]["payload"]["line"], r#"{"type":"result","n":2}"#);
    let (code, segs) = d
        .call(
            "GET",
            &format!("/api/v1/sessions/{id}/output/segments"),
            None,
        )
        .await;
    assert_eq!(code, 200, "{segs}");
    assert_eq!(segs["segments"][0]["state"], "closed", "{segs}");
    assert_eq!(segs["segments"][0]["first"], 1, "{segs}");
    assert_eq!(segs["last"], last, "{segs}");
    assert_eq!(segs["store"]["state"], "on", "{segs}");
    // the segment file: folder 0700, file 0600
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let sd = dir.path().join("output.noindex").join(&id);
        assert_eq!(mode(&sd), 0o700, "segment folder");
        assert_eq!(mode(&sd.join("seg-000001.jsonl")), 0o600, "segment file");
    }
    // the output lives in the store: folder 0700, database (and its WAL /
    // shared-memory files) 0600 (a63ab preview.3)
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(dir.path()), 0o700, "data dir");
        let db = dir.path().join("aibd.sqlite");
        assert_eq!(mode(&db), 0o600, "database");
        for ext in ["aibd.sqlite-wal", "aibd.sqlite-shm"] {
            let p = dir.path().join(ext);
            if p.exists() {
                assert_eq!(mode(&p), 0o600, "{ext}");
            }
        }
    }
    d.shutdown().await;

    let mut d = start(dir.path()).await;
    let (code, v) = d
        .call("GET", &format!("/api/v1/sessions/{id}/output"), None)
        .await;
    assert_eq!(code, 200, "a session of the previous run reads back: {v}");
    assert_eq!(v["output"].as_array().unwrap(), &items, "the same events");
    let (code, v) = d.call("GET", "/api/v1/sessions/s_nope/output", None).await;
    assert_eq!(
        (code, v["code"].as_str()),
        (404, Some("session_not_found")),
        "{v}"
    );
    d.shutdown().await;
}

/// T80: a key the program prints is masked before it is stored (both streams), so
/// neither the output API nor the database file has it. The key is put together in
/// pieces, so the whole key-shaped string is in neither this source nor argv.
#[tokio::test(flavor = "multi_thread")]
async fn a_printed_key_is_masked_before_it_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = start(dir.path()).await;
    let id = d
        .run(&[
            "out:GITHUB_TOKEN=ghp_",
            r"out:T80maskA9136x0123456789abcdefghij\n",
            r#"err:{"text":"sk-ant-"#,
            r#"err:api03-T80maskA9136x0123"}\n"#,
            r"out:msg_01AbCdEfGhIjKlMnOpQrStUv\n",
        ])
        .await;
    let items = d.output(&id).await;
    assert_eq!(
        lines(&items, "stdout"),
        vec!["GITHUB_TOKEN=ghp_***", "msg_01AbCdEfGhIjKlMnOpQrStUv"],
        "{items:?}"
    );
    assert_eq!(
        lines(&items, "stderr"),
        vec![r#"{"text":"sk-ant-***"}"#],
        "{items:?}"
    );
    d.shutdown().await;
    let seg = format!("output.noindex/{id}/seg-000001.jsonl");
    assert!(dir.path().join(&seg).exists(), "reason: no_segment");
    for f in ["aibd.sqlite", "aibd.sqlite-wal", seg.as_str()] {
        if let Ok(bytes) = std::fs::read(dir.path().join(f)) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("T80maskA9136"), "{f} holds the key");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_over_long_line_is_cut_and_the_next_line_still_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = start(dir.path()).await;
    let max = aibd::session_output::MAX_LINE;
    let id = d
        .run(&[&format!("fill:{}:a", max + 1000), r"out:\nafter\n"])
        .await;
    let items = d.output(&id).await;
    let out: Vec<&Value> = items
        .iter()
        .filter(|e| e["type"] == "session.output")
        .collect();
    assert_eq!(out.len(), 2, "cut, not split into two events");
    assert_eq!(out[0]["payload"]["cut"], true);
    assert_eq!(out[0]["payload"]["line"].as_str().unwrap().len(), max);
    assert_eq!(out[1]["payload"]["line"], "after");
    assert_eq!(out[1]["payload"]["cut"], false);
    d.shutdown().await;
}

/// 3e53b 11-29 06:10: `why` on a result line is aibd's word (a turn-by-turn seat's wire says a
/// provider's limit with it). A program whose stdout is kept as it prints it (a Claude seat)
/// cannot say it: its result line is stored, and read back, without the key; the rest of the
/// line and every other line are as printed.
#[tokio::test(flavor = "multi_thread")]
async fn a_programs_own_result_line_reaches_the_page_without_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = start(dir.path()).await;
    let id = d
        .run(&[
            r#"out:{"type":"result","is_error":true,"result":"x","why":"provider_quota"}\n"#,
            r#"out:{"type":"assistant","why":"provider_quota"}\n"#,
        ])
        .await;
    let items = d.output(&id).await;
    let got = lines(&items, "stdout");
    assert_eq!(got.len(), 2, "{items:?}");
    let v: Value = serde_json::from_str(&got[0]).unwrap();
    assert!(v.get("why").is_none(), "reason: programs_why_kept {v}");
    assert_eq!(v["type"], "result", "reason: result_changed {v}");
    assert_eq!(v["result"], "x", "reason: result_changed {v}");
    assert_eq!(v["is_error"], true, "reason: result_changed {v}");
    assert_eq!(
        got[1], r#"{"type":"assistant","why":"provider_quota"}"#,
        "reason: other_line_changed"
    );
    d.shutdown().await;
}

/// R2 (DESIGN-r2-output-bytes, b58db 12-15: a page drawn again after ⌘R waited on 0.9-1.9 MB per
/// seat): `max_bytes` gives what fits, newest first backwards and oldest first forwards; walking
/// `before=prev` / `after=next` gives every record once, none skipped; a line past it is cut at
/// a character's start, the whole still read without `max_bytes`; a read without it is as before;
/// out of range ⇒ 400; the version says it can.
#[tokio::test(flavor = "multi_thread")]
async fn an_output_read_with_max_bytes_gives_what_fits_and_goes_on_from_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = start(dir.path()).await;
    let mut say: Vec<String> = Vec::new();
    for _ in 0..12 {
        say.push("fill:300:a".into());
        say.push(r"out:\n".into());
    }
    say.push(format!(r"out:{}\n", "中".repeat(400)));
    let say: Vec<&str> = say.iter().map(String::as_str).collect();
    let id = d.run(&say).await;
    let items = d.output(&id).await;
    let last = items.len() as i64;
    let get = |q: String| {
        let path = format!("/api/v1/sessions/{id}/output?{q}");
        let d = &d;
        async move { d.call("GET", &path, None).await }
    };
    // a read without max_bytes is as before: no new keys
    let (_, plain) = get("limit=500".into()).await;
    assert!(
        plain.get("max_bytes").is_none() && plain.get("more_after").is_none(),
        "reason: plain_read_changed {plain}"
    );
    assert_eq!(plain["output"].as_array().unwrap().len() as i64, last);
    // backwards from the end: fewer than all, and walking before=prev reads each once
    let (code, page) = get("max_bytes=1024".into()).await;
    assert_eq!(code, 200, "{page}");
    assert!(page["bytes"].as_u64().unwrap() > 0, "{page}");
    assert_eq!(page["max_bytes"], 1024, "{page}");
    assert_eq!(
        page["more_before"], true,
        "reason: more_before_not_said {page}"
    );
    let mut seen: Vec<i64> = Vec::new();
    let mut page = page;
    for _ in 0..200 {
        let got = page["output"].as_array().unwrap();
        assert!(!got.is_empty(), "reason: none_given {page}");
        let ns: Vec<i64> = got.iter().map(|e| e["n"].as_i64().unwrap()).collect();
        assert_eq!(
            Some(ns[0]),
            page["prev"].as_i64(),
            "reason: prev_not_first_given {page}"
        );
        seen.splice(0..0, ns);
        if page["more_before"] != true {
            break;
        }
        page = get(format!("before={}&max_bytes=1024", ns_first(&page)))
            .await
            .1;
    }
    assert_eq!(
        seen,
        (1..=last).collect::<Vec<_>>(),
        "reason: skipped_backwards"
    );
    // forwards from the start: next goes on from the last given
    let mut seen: Vec<i64> = Vec::new();
    let mut after = 0;
    for _ in 0..200 {
        let (_, page) = get(format!("after={after}&max_bytes=1024")).await;
        let got = page["output"].as_array().unwrap();
        seen.extend(got.iter().map(|e| e["n"].as_i64().unwrap()));
        assert_eq!(
            page["next"].as_i64(),
            seen.last().copied().or(Some(after)),
            "reason: next_past_given {page}"
        );
        after = page["next"].as_i64().unwrap();
        if page["more_after"] != true {
            assert!(got.is_empty() || after == last, "{page}");
            if after == last {
                break;
            }
        }
    }
    assert_eq!(
        seen,
        (1..=last).collect::<Vec<_>>(),
        "reason: skipped_forwards"
    );
    // the wide line: cut at a character's start and said so; whole without max_bytes
    let wide = items
        .iter()
        .find(|e| {
            e["payload"]["line"]
                .as_str()
                .is_some_and(|l| l.starts_with('中'))
        })
        .unwrap()["n"]
        .as_i64()
        .unwrap();
    let (_, page) = get(format!("after={}&limit=1&max_bytes=1024", wide - 1)).await;
    let p = &page["output"][0]["payload"];
    assert_eq!(
        p["line"].as_str().unwrap().len(),
        1023,
        "reason: cut_mid_char {page}"
    );
    assert_eq!(
        (&p["truncated"], &p["line_bytes"]),
        (&Value::Bool(true), &Value::from(1200))
    );
    let (_, page) = get(format!("after={}&limit=1", wide - 1)).await;
    assert_eq!(
        page["output"][0]["payload"]["line"].as_str().unwrap().len(),
        1200
    );
    // out of range ⇒ 400
    for m in ["1023", "1048577", "0", "-1"] {
        let (code, v) = get(format!("max_bytes={m}")).await;
        assert_eq!(code, 400, "reason: range_not_checked {m} {v}");
    }
    let (_, v) = d.call("GET", "/api/v1/version", None).await;
    assert_eq!(
        v["capabilities"]["output_max_bytes"], true,
        "reason: not_said_in_version"
    );
    d.shutdown().await;
}

fn ns_first(page: &Value) -> i64 {
    page["prev"].as_i64().unwrap()
}
