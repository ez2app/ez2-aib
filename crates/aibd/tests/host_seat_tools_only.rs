#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! C18 (LIST-host-seat-outbound-tools r1; 3e53b PREREAD r1 + 20:29 裁定 甲): a host seat's
//! token, sent straight to aibd (not through the seat-side `aibd mcp` relay), reaches its six
//! acts and nothing else. Two fences, one test each: the guard (a token issued host-only goes
//! to /act alone) and the act gate (every act outside the closed list is
//! `host_seat_tools_only`, the seat known as host by its token or by its record). Nothing a
//! refused act carried is written anywhere; a dgrs seat's same requests go on as before.
//! Its own binary: the owner is set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// Every act type a seat token can name today except the host seat's six (listed one by one,
/// not sampled; 3e53b 20:29 condition 3), and one nobody has named yet.
const REFUSED: [&str; 35] = [
    "seat_send",
    "message_send",
    "message_done",
    "message_outbox",
    "thread_open",
    "thread_send",
    "thread_read",
    "seat_now",
    "seat_now_check",
    "seat_now_mine",
    "seat_handoff",
    "seat_ask",
    "gh_view",
    "dm_waiting",
    "dm_show",
    "dm_done",
    "brain_note",
    "pending_list",
    "pending_read",
    "pending_write",
    "seat_fetch",
    "seat_now_all",
    "verify_seat",
    "verify_receipt",
    "verify_events",
    "verify_bundle",
    "verify_preview_get",
    "receipt_request",
    "receipt_read",
    "receipt_withdraw",
    "receipt_list",
    "persona_propose",
    "persona_propose_status",
    "persona_propose_withdraw",
    "a_new_act_nobody_named",
];

/// A body for `kind` carrying `words` in every free-text field an act of that kind takes.
fn body_for(kind: &str, to: &str, words: &str) -> Value {
    json!({
        "type": kind, "to": to, "seat_id": to, "text": words, "body": words, "title": words,
        "why": words, "evidence": words, "fact": words, "name": words, "card_text": words,
        "path": format!("/tmp/{words}.md"), "members": [format!("seat:{to}")],
    })
}

/// The files under `root` holding `words` anywhere (every store, journal, note, status line
/// and pending file aibd writes is under the test's folder; 3e53b REVIEW 2: not a list of
/// tables that a failed query would skip).
fn files_with(root: &Path, words: &[u8]) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(p),
                Ok(t) if t.is_file() => {
                    let b = std::fs::read(&p).unwrap_or_default();
                    if b.windows(words.len()).any(|w| w == words) {
                        found.push(p);
                    }
                }
                _ => {}
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_seats_token_reaches_its_six_acts_and_nothing_else() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_c18");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_c18").await;
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    // the token aibd's own start gives a host seat (seats.rs start_session → issue_mode)
    let th = aibd::seat_token::tokens().issue_mode(&h, "host").unwrap();
    let ta = aibd::seat_token::tokens().issue_mode(&a, "dgrs").unwrap();

    // fence 1, the guard: a host-only token reaches /act alone
    for (m, p) in [
        ("GET", "/api/v1/seats".to_owned()),
        ("POST", "/api/v1/nodes/plan".to_owned()),
        ("GET", format!("/api/v1/seats/{a}/tree")),
        ("GET", format!("/api/v1/seats/{a}/tree/log")),
    ] {
        let body =
            (m == "POST").then(|| json!({"id": "N-c18", "fact": "c18-words-plan"}).to_string());
        let r = d.call(m, &p, Some(&th), body.as_deref()).await;
        assert_eq!(r.code, 403, "reason: host_token_reached {m} {p} {}", r.body);
        let r = d.call("GET", "/api/v1/seats", Some(&ta), None).await;
        assert_eq!(r.code, 200, "reason: dgrs_token_refused_seats {}", r.body);
    }

    // fence 2, the act gate: every act outside the six, nothing written
    for (i, kind) in REFUSED.iter().enumerate() {
        let words = format!("c18-words-{i}");
        let r = act(&d, &th, body_for(kind, &a, &words)).await;
        assert_eq!(r.code, 403, "reason: host_act_let_by {kind} {}", r.body);
        assert_eq!(
            r.json["code"], "host_seat_tools_only",
            "reason: host_act_other_answer {kind} {}",
            r.body
        );
    }
    for (cred, path) in [(&page, "/api/v1/seats"), (&ta, "/api/v1/seats")] {
        let r = d.call("GET", path, Some(cred), None).await;
        assert!(
            !r.body.contains("c18-words"),
            "reason: refused_words_shown {}",
            r.body
        );
    }
    let r = act(&d, &ta, json!({"type": "message_inbox"})).await;
    assert!(
        !r.body.contains("c18-words"),
        "reason: refused_words_in_inbox {}",
        r.body
    );

    // the six go on (what each reads is the owner's words only: host_seat_person_only)
    for kind in ["host_list", "message_inbox", "thread_list"] {
        let r = act(&d, &th, json!({"type": kind})).await;
        assert_ne!(
            r.json["code"], "host_seat_tools_only",
            "reason: host_seat_refused_its_own {kind} {}",
            r.body
        );
        assert_eq!(r.code, 200, "reason: host_act_failed {kind} {}", r.body);
    }

    // the record alone is enough: a token issued without its mode, for a seat whose record
    // says host, is refused the same at the act gate (fail closed on either source)
    let plain = aibd::seat_token::tokens().issue(&h).unwrap();
    let r = act(&d, &plain, body_for("seat_send", &a, "c18-words-plain")).await;
    assert_eq!(
        r.json["code"], "host_seat_tools_only",
        "reason: record_ignored {}",
        r.body
    );

    // a mode the token was given that is not one aibd knows is host-only at the guard
    let odd = aibd::seat_token::tokens()
        .issue_mode(&a, "no-such-mode")
        .unwrap();
    let r = d.call("GET", "/api/v1/seats", Some(&odd), None).await;
    assert_eq!(r.code, 403, "reason: unknown_mode_let_by {}", r.body);
    // and the token alone is enough at the act gate: this seat's record says dgrs
    // (3e53b REVIEW 1: the token half of the gate, on its own)
    let r = act(&d, &odd, body_for("seat_send", &a, "c18-words-odd")).await;
    assert_eq!(
        r.json["code"], "host_seat_tools_only",
        "reason: token_ignored {}",
        r.body
    );

    // the dgrs seat's own send still goes (the control)
    let ta = aibd::seat_token::tokens().issue_mode(&a, "dgrs").unwrap();
    let r = act(&d, &ta, json!({"type": "seat_now", "text": "c18-control"})).await;
    assert_ne!(
        r.json["code"], "host_seat_tools_only",
        "reason: dgrs_gated {}",
        r.body
    );

    // nothing any refused act carried was written anywhere under the test's folder
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let found = files_with(dir.path(), b"c18-words");
    assert!(found.is_empty(), "reason: refused_words_written {found:?}");
    // the scan finds what was written: the dgrs seat's own status line is there (3e53b)
    assert!(
        !files_with(dir.path(), b"c18-control").is_empty(),
        "reason: the_scan_finds_nothing"
    );
}

/// C18 (3e53b PREREAD r1 point 1 a): the owner calls the host seat in a conversation another
/// seat is in; at the end of its turn aibd does not post its answer there (one fence, where
/// every post as a seat goes: threads::send_as), and puts its own fixed words instead.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_seats_answer_stays_in_its_own_window() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_c18b");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_c18b").await;
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "主機",
               "members": [{"seat": a, "role": "author"}, {"seat": h, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "to": [h], "body": "owner-words-c18"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"]
        .as_str()
        .or_else(|| r.json["post"]["id"].as_str())
        .unwrap_or_else(|| panic!("reason: no_post_id {}", r.body))
        .to_owned();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    aibd::reply_back::note(&h, &t, &pid, at - 1);
    aibd::reply_back::heard(
        &h,
        br#"{"type":"result","subtype":"success","is_error":false,"result":"host-secret-words"}"#,
    );
    let mut kept = false;
    let mut last = String::new();
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let v = d
            .call("GET", &format!("/api/v1/threads/{t}"), Some(&page), None)
            .await;
        assert_eq!(v.code, 200, "{}", v.body);
        let posts = v.json["posts"].as_array().cloned().unwrap_or_default();
        assert!(
            !v.body.contains("host-secret-words"),
            "reason: host_answer_posted {}",
            v.body
        );
        let from_h = format!("seat:{h}");
        assert!(
            !posts.iter().any(|p| p["from_seat"] == from_h.as_str()),
            "reason: a_post_as_the_host_seat {}",
            v.body
        );
        kept = posts.iter().any(|p| {
            p["auto"] == aibd::reply_back::HOST_KEPT_AUTO
                && p["body"] == aibd::reply_back::HOST_KEPT
        });
        last = v.body;
        if kept {
            break;
        }
    }
    assert!(kept, "reason: no_fixed_words {last}");
}

/// C18 (LIST §3b; 3e53b REVIEW F2): a seat that is the reviewer on an item a host seat is on
/// does not read the host seat's folder; the same reviewer reads a dgrs author's (the control).
#[tokio::test(flavor = "multi_thread")]
async fn no_seat_reads_a_host_seats_tree() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_c18t");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_c18t").await;
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "ra")).await;
    let (b, _) = d.open("dgrs", &seat_dir(dir.path(), "rb")).await;
    for (seat, role) in [(&h, "author"), (&b, "author"), (&a, "reviewer")] {
        let r = act(
            &d,
            &page,
            json!({"type": "assign_add", "node_id": "C18T", "seat_id": seat, "role": role}),
        )
        .await;
        assert_eq!(r.code, 200, "reason: assign {seat} {role} {}", r.body);
    }
    let ta = aibd::seat_token::tokens().issue_mode(&a, "dgrs").unwrap();
    for p in [
        format!("/api/v1/seats/{h}/tree"),
        format!("/api/v1/seats/{h}/tree/log"),
    ] {
        let r = d.call("GET", &p, Some(&ta), None).await;
        assert_eq!(r.code, 403, "reason: host_tree_read {p} {}", r.body);
        assert_eq!(r.json["code"], "not_reviewer", "{}", r.body);
    }
    let r = d
        .call("GET", &format!("/api/v1/seats/{b}/tree"), Some(&ta), None)
        .await;
    assert_ne!(
        r.json["code"], "not_reviewer",
        "reason: control_reviewer_refused {}",
        r.body
    );
}
