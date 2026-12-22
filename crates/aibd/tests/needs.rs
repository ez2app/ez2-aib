#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 待決收齊 (aibd::needs) on a real aibd: the owner's confirmed page reads one list of what waits
//! for the person and is told when it changed, on a stream that names `needs.changed` only; the
//! start-up token, a seat, an unconfirmed pairing and a user folder's page read nothing; what
//! is put off with 「晚點」 leaves it. And the ask-card hook, by the real program: off it lets a
//! turn end; on it holds back once a turn that says it waits with no card there.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

fn open(addr: std::net::SocketAddr, token: &str, query: &str) -> std::net::TcpStream {
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let req = format!(
        "GET /api/v1/events/stream{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n\r\n",
        addr.port()
    );
    s.write_all(req.as_bytes()).unwrap();
    s
}

/// What comes until `want` is in it, or `ms` passed.
fn read(s: &mut std::net::TcpStream, want: &str, ms: u64) -> String {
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

/// The payloads of the `needs.changed` notices in `text`.
fn told(text: &str) -> Vec<Value> {
    let data = text.lines().filter_map(|l| l.strip_prefix("data: "));
    let each = data.filter_map(|d| serde_json::from_str::<Value>(d).ok());
    each.filter(|v| v["type"] == "needs.changed")
        .map(|v| v["payload"].clone())
        .collect()
}

/// What `seat` asks the person to decide.
fn asked_by(body: &Value, seat: &str) -> Vec<Value> {
    let all = body["needs"].as_array().cloned().unwrap_or_default();
    all.into_iter()
        .filter(|n| n["kind"] == "decide" && n["seat_id"] == seat)
        .collect()
}

async fn act(d: &Daemon, cred: &str, body: Value) -> harness::Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The seats' lines are of this whole process: one test at a time.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const LIST: &str = "/api/v1/needs";
const EVENT: &str = "needs.changed";

#[tokio::test(flavor = "multi_thread")]
async fn the_owners_page_reads_what_waits_and_is_told_when_it_changed() {
    let _one = ONE.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let page = d.page(true).await;

    // who may read: the owner's page only
    let r = d.call("GET", LIST, Some(&page), None).await;
    assert_eq!(r.code, 200, "reason: owner_refused {}", r.body);
    assert!(asked_by(&r.json, &seat).is_empty(), "{}", r.body);
    let (rev, before) = (r.json["rev"].clone(), r.json["total"].as_u64().unwrap());
    assert!(rev.as_str().is_some_and(|x| x.len() == 16), "{}", r.body);
    // every kind is read, said unread or said not here: none is left out in silence
    for (k, kind) in [("unread", ""), ("not_here", "kind")] {
        let all = r.json[k].as_array().cloned().unwrap_or_default();
        for x in all {
            let name = if kind.is_empty() { &x } else { &x[kind] };
            assert!(
                aibd::needs::KINDS.iter().any(|n| name == n),
                "reason: unknown_kind {x}"
            );
        }
    }
    let unconfirmed = d.page(false).await;
    let user = d.page_form(true, "&to=user").await;
    for (who, cred) in [
        ("startup_token", None),
        ("seat", Some(tok.as_str())),
        ("unconfirmed", Some(unconfirmed.as_str())),
        ("user_page", Some(user.as_str())),
    ] {
        let r = d.call("GET", LIST, cred, None).await;
        assert_eq!(r.code, 403, "reason: {who}_reads {}", r.body);
        assert!(!r.body.contains("\"needs\""), "reason: {who}_reads");
    }

    // told on a stream that names it; one that takes every type, or another page's, is not
    let (addr, _) = d.addr_token();
    let named = format!("?types={EVENT}");
    let mut owner = open(addr, &page, &named);
    let mut all = open(addr, &page, "");
    let mut other = open(addr, &user, &named);
    // the look begins with the stream and says the list as it is, once
    let got = read(&mut owner, EVENT, 10_000);
    let first = told(&got);
    assert_eq!(first.len(), 1, "reason: not_told_at_start {got}");
    assert_eq!(first[0]["total"], before, "{got}");
    assert_eq!(
        aibd::needs::push::listeners(),
        1,
        "reason: other_stream_listens"
    );
    let line = json!({"type": "seat_now", "item": "要不要先合", "done": 1, "total": 2,
        "state": "decide", "why": "兩個做法", "options": ["先合", "先等"]});
    let r = act(&d, &tok, line).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let got = read(&mut owner, EVENT, 10_000);
    let new = told(&got);
    assert_eq!(new.len(), 1, "reason: change_not_pushed {got}");
    assert_eq!(new[0]["total"], before + 1, "{got}");
    assert!(!got.contains("要不要先合"), "reason: words_pushed {got}");

    let r = d.call("GET", LIST, Some(&page), None).await;
    let asks = asked_by(&r.json, &seat);
    assert_eq!(asks.len(), 1, "reason: decide_not_listed {}", r.body);
    assert_eq!(asks[0]["seat_id"], seat.as_str());
    assert_eq!(asks[0]["title"], "要不要先合");
    assert_eq!(asks[0]["answer"]["options"], json!(["先合", "先等"]));
    assert_eq!(asks[0]["answer"]["act"], "decision_answer");
    assert_eq!(r.json["rev"], new[0]["rev"], "reason: other_rev {}", r.body);
    assert_ne!(r.json["rev"], rev, "reason: same_rev");

    // something stored that is no change of the list is not told
    let busy = seat_dir(dir.path(), "b");
    let _ = d.open("safe", &busy).await;
    let got = read(&mut owner, EVENT, 3000);
    assert!(told(&got).is_empty(), "reason: told_for_nothing {got}");

    // 「晚點」 by the row's own id takes it off here too, and that is told
    let id = asks[0]["id"].as_str().unwrap();
    let r = act(&d, &page, json!({"type": "slot_dismiss", "card_id": id})).await;
    assert_eq!(r.code, 200, "reason: id_not_the_slots {}", r.body);
    let got = read(&mut owner, EVENT, 10_000);
    assert_eq!(
        told(&got).last().map(|p| p["total"].clone()),
        Some(json!(before)),
        "reason: put_off_not_told {got}"
    );
    let r = d.call("GET", LIST, Some(&page), None).await;
    assert!(
        asked_by(&r.json, &seat).is_empty(),
        "reason: put_off_still_listed {}",
        r.body
    );

    for (who, s) in [("all", &mut all), ("user_page", &mut other)] {
        let seen = read(s, EVENT, 500);
        assert!(told(&seen).is_empty(), "reason: {who}_stream_told {seen}");
    }

    // the pairing revoked: its open stream is told nothing more, and nothing keeps looking
    let r = d
        .call("POST", "/api/v1/pair/revoke", Some(&page), None)
        .await;
    assert_eq!(r.code, 204, "{}", r.body);
    let line = json!({"type": "seat_now", "item": "第二題", "state": "decide"});
    let r = act(&d, &tok, line).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let seen = read(&mut owner, EVENT, 3000);
    assert!(told(&seen).is_empty(), "reason: revoked_page_told {seen}");
    assert_eq!(aibd::needs::push::listeners(), 0, "reason: still_looking");
    drop((owner, all, other));
    d.shutdown().await;
}

/// `seat`'s newest start has the hook, in the only settings it has.
async fn hook_in_start(d: &Daemon, seat: &str) {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    let all = r.json["sessions"].as_array().cloned().unwrap_or_default();
    let mine = all.iter().filter(|s| s["seat_id"] == seat);
    let mine = mine.max_by_key(|s| s["state"] == "running").cloned();
    let argv: Vec<String> = mine
        .and_then(|s| serde_json::from_value(s["argv"].clone()).ok())
        .unwrap_or_default();
    let at: Vec<usize> = (0..argv.len())
        .filter(|i| argv[*i] == "--settings")
        .collect();
    assert_eq!(at.len(), 1, "reason: settings_of_{seat} {argv:?}");
    let named = &argv[at[0] + 1];
    let kept = std::fs::read_to_string(named).unwrap_or_else(|_| named.clone());
    assert!(kept.contains(" ctl ask-card "), "reason: no_hook {kept}");
}

/// The hook as Claude Code runs it: `(exit code, stderr)`.
fn hook(data: &std::path::Path, pass: &std::path::Path, say: &Value) -> (i32, String) {
    use std::process::{Command, Stdio};
    let mut c = Command::new(env!("CARGO_BIN_EXE_aibd"))
        .args(["ctl", "ask-card", "--data-dir"])
        .arg(data)
        .env(aibd::seat_token::ENV, pass)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut i = c.stdin.take().unwrap();
    i.write_all(say.to_string().as_bytes()).unwrap();
    drop(i);
    let o = c.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    (o.status.code().unwrap_or(-1), err)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_says_it_waits_is_held_once_only_when_on_and_with_no_card() {
    let _one = ONE.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, first) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let page = d.page(true).await;
    let data = harness::data_path(dir.path());
    // the seat's program has its token's file in its environment, never the token
    let pass = dir.path().join("pass");
    aibd::platform::write_private_file(&pass, tok.as_bytes()).unwrap();
    let tr = dir.path().join("t.jsonl");
    let rows = [
        json!({"type": "user", "timestamp": "2026-12-22T06:00:00.000Z",
            "message": {"content": "做這件事"}}),
        json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "兩個做法都可以,等你決定。"}]}}),
    ];
    std::fs::write(&tr, rows.map(|r| r.to_string()).join("\n")).unwrap();
    let say = json!({"hook_event_name": "Stop", "stop_hook_active": false,
        "transcript_path": tr});
    let run = |say: Value| {
        let (data, pass) = (data.clone(), pass.clone());
        async move {
            tokio::task::spawn_blocking(move || hook(&data, &pass, &say))
                .await
                .unwrap()
        }
    };

    // the check takes one more key, `card: true`, and no other value of it
    for (card, code) in [(json!(true), 200), (json!("x"), 400), (json!(false), 400)] {
        let ask = json!({"type": "seat_now_check", "since": "2026-12-22T06:00:00Z", "card": card});
        let r = act(&d, &tok, ask).await;
        assert_eq!(r.code, code, "reason: check_took_{card} {}", r.body);
        assert_eq!(
            r.json["card"],
            if code == 200 {
                json!({"on": false})
            } else {
                Value::Null
            }
        );
    }

    // off, as it is on a new machine
    let (code, err) = run(say.clone()).await;
    assert_eq!(code, 0, "reason: held_while_off {err}");

    let set = json!({"type": "prefs_set", "name": "ask_card", "expected_revision": 0,
        "value": {"on": true}});
    let r = act(&d, &page, set).await;
    assert_eq!(r.code, 200, "reason: switch_refused {}", r.body);
    let (code, err) = run(say.clone()).await;
    assert_eq!(code, 2, "reason: not_held {err}");
    assert!(err.contains("seat_now"), "reason: not_told_how {err}");

    // the turn that goes on because of it is let go
    let mut again = say.clone();
    again["stop_hook_active"] = json!(true);
    assert_eq!(run(again).await.0, 0, "reason: held_twice");

    // with a card there it is let go
    let line = json!({"type": "seat_now", "item": "選哪個", "state": "decide",
        "options": ["甲", "乙"]});
    let r = act(&d, &tok, line).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let (code, err) = run(say).await;
    assert_eq!(code, 0, "reason: held_with_a_card {err}");

    // a seat opened while it is on has the hook in its start, and one settings only; so has the
    // one that was open before, started again
    let (seat_b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    hook_in_start(&d, &seat_b).await;
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{first}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let again = json!({"type": "seat_restart", "seat_id": seat, "idem_key": "again"});
    let r = act(&d, &page, again).await;
    assert!(r.code < 300, "reason: not_started_again {}", r.body);
    hook_in_start(&d, &seat).await;
    d.shutdown().await;
}
