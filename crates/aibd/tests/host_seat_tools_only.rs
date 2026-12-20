#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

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
const REFUSED: [&str; 36] = [
    "seat_send",
    "message_send",
    "message_done",
    "message_outbox",
    "thread_open",
    "thread_send",
    "thread_read",
    "thread_react",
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
    // (3e53b: a control asserts it worked; seat_now takes item / done / total, not text)
    let r = act(
        &d,
        &ta,
        json!({"type": "seat_now", "item": "c18-control", "done": 0, "total": 1}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: dgrs_control_failed {}", r.body);

    // nothing any refused act carried was written anywhere under the test's folder
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let found = files_with(dir.path(), b"c18-words");
    assert!(found.is_empty(), "reason: refused_words_written {found:?}");
    // the scan finds what was written (3e53b): a conversation the owner opened, its title
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "c18-control-title",
               "members": [{"seat": a, "role": "author"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: control_not_written {}", r.body);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !files_with(dir.path(), b"c18-control-title").is_empty(),
        "reason: the_scan_finds_nothing"
    );
}
