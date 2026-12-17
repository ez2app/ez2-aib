#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! NR7–NR9 (18992 DESIGN-r46-msg-need-wake §1 A3 / A4; 1.x CLOSE_BY_REPLY_REFUSED_KINDS): a seat
//! names what its letter is; a work order is not closed by a reason alone (evidence is needed),
//! a plain letter still is; a kind not on the list is refused and nothing is sent.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

async fn act(d: &mut Daemon, tok: &str, body: Value) -> harness::Reply {
    d.call("POST", "/api/v1/act", Some(tok), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_work_order_is_closed_with_evidence_and_a_plain_letter_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (ta, tb) = (
        aibd::seat_token::tokens().issue(&a).unwrap(),
        aibd::seat_token::tokens().issue(&b).unwrap(),
    );
    let r = act(
        &mut d,
        &ta,
        json!({"type": "seat_send", "to": b, "text": "x", "kind": "chore"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: unknown_kind_sent {}", r.body);

    for (kind, needs) in [
        (Some("order"), true),
        (Some("pipeline"), true),
        (None, false),
        (Some("rule"), false),
    ] {
        let mut send = json!({"type": "seat_send", "to": b, "text": "請做"});
        if let Some(k) = kind {
            send["kind"] = json!(k);
        }
        let r = act(&mut d, &ta, send).await;
        assert!(r.code == 200 || r.code == 202, "{}", r.body);
        let id = r.json["message_id"].as_str().unwrap().to_string();
        // the turn the letter started ends in the harness; once it is handed to the seat (not
        // still queued behind the last letter's turn), close it
        let mut rev = None;
        for _ in 0..300 {
            let r = act(&mut d, &tb, json!({"type": "message_inbox"})).await;
            if let Some(m) = r.json["messages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["message_id"] == id.as_str())
                .filter(|m| matches!(m["status"].as_str(), Some("delivered" | "read")))
            {
                rev = m["revision"].as_i64();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let rev = rev.unwrap();
        let r = act(
            &mut d,
            &tb,
            json!({"type": "message_done", "message_id": id, "expected_revision": rev, "why": "做完了"}),
        )
        .await;
        if needs {
            assert_eq!(
                r.code, 400,
                "reason: order_closed_by_reason {kind:?} {}",
                r.body
            );
            assert_eq!(r.json["code"], "evidence_needed", "{}", r.body);
            // text that is no reply and no PR is not evidence
            let r = act(
                &mut d,
                &tb,
                json!({"type": "message_done", "message_id": id, "expected_revision": rev,
                    "evidence": "做完了"}),
            )
            .await;
            assert_eq!(
                r.code, 400,
                "reason: words_taken_as_evidence {kind:?} {}",
                r.body
            );
            let r = act(
                &mut d,
                &tb,
                json!({"type": "message_done", "message_id": id, "expected_revision": rev,
                    "evidence": "https://github.com/ez2app/ez2-aib/pull/1"}),
            )
            .await;
            assert_eq!(r.code, 200, "reason: evidence_refused {kind:?} {}", r.body);
        } else {
            assert_eq!(
                r.code, 200,
                "reason: plain_letter_needs_evidence {kind:?} {}",
                r.body
            );
        }
    }
    aibd::seat_token::tokens().revoke(&a);
    aibd::seat_token::tokens().revoke(&b);
    d.shutdown().await;
}
