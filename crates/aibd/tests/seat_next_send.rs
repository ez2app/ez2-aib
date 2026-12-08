#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 5b560 12-08 浮動訊息, aibd side end to end: a seat writes its own `next` with its token; the
//! built-in page names it by hash (`seat_next_send`); aibd reads the line now, sends `派工:<next>`
//! to that seat as the system once per `send_key`, and refuses a changed / busy / person step.
//! A seat token cannot ask for a send. The journal keeps the hash, never the words.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, seat_dir, Daemon};
use sha2::{Digest, Sha256};

fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every text block of one line the seat read (the system's line is the marker, then the text).
fn all_text(line: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(line).unwrap();
    v["message"]["content"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| c["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn send(seat: &str, h: &str) -> String {
    serde_json::json!({"type": "seat_next_send", "seat_id": seat, "next_sha256": h}).to_string()
}

fn now(state: &str, next: &str) -> String {
    serde_json::json!({"type": "seat_now", "item": "階段做完", "done": 2, "total": 2,
        "state": state, "track": 80, "why": "w", "idea": "給人看的點子", "next": next})
    .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_sends_a_seats_own_next_step_once_and_never_a_changed_busy_or_person_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "nextsend");
    let (seat, _session) = d.open("safe", &cwd).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let cred = d.page(true).await;
    let step = "跑秘密全套再送審";

    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&now("reply", step)))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["now"]["next"], step,
        "reason: next_not_kept {}",
        r.body
    );

    // the page sees it on the board
    let r = d.call("GET", "/api/v1/now", Some(&cred), None).await;
    assert!(
        r.body.contains(step),
        "reason: next_not_on_board {}",
        r.body
    );

    // a seat token cannot make aibd send anything
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tok),
            Some(&send(&seat, &sha(step))),
        )
        .await;
    assert_ne!(r.code, 200, "reason: seat_token_sent {}", r.body);

    // a hash of another text: nothing sent
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha("別的"))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("next_changed")),
        "{}",
        r.body
    );
    // the idea is never sent
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha("給人看的點子"))),
        )
        .await;
    assert_eq!(r.code, 409, "reason: idea_sent {}", r.body);
    // a field more is refused
    let more = serde_json::json!({"type": "seat_next_send", "seat_id": seat, "next_sha256": sha(step), "text": "x"}).to_string();
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&more))
        .await;
    assert_eq!(r.code, 400, "reason: extra_field_taken {}", r.body);

    // the step the page saw: sent, once
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(step))),
        )
        .await;
    assert_eq!(r.code, 200, "reason: step_not_sent {}", r.body);
    let id = r.json["message_id"].as_str().unwrap().to_string();
    let state = r.json["state"].as_str().unwrap().to_string();
    assert!(
        matches!(state.as_str(), "delivered" | "pending" | "queued"),
        "{}",
        r.body
    );
    assert_eq!(r.json["again"], false);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(step))),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        (r.json["message_id"].as_str(), r.json["again"].as_bool()),
        (Some(id.as_str()), Some(true)),
        "reason: sent_twice {}",
        r.body
    );
    if state == "delivered" {
        let log = log_with(&cwd, 1);
        let texts: Vec<String> = log.iter().map(|(_, l)| all_text(l)).collect();
        assert_eq!(
            texts
                .iter()
                .filter(|t| t.contains(&format!("派工:{step}")))
                .count(),
            1,
            "reason: seat_did_not_get_it_once {texts:?}"
        );
    }

    // busy (it moved on) and decide (it waits for the person): not sent
    for s in ["busy", "decide"] {
        let next = format!("{s} 時的下一步");
        let r = d
            .call("POST", "/api/v1/act", Some(&tok), Some(&now(s, &next)))
            .await;
        assert_eq!(r.code, 200, "{}", r.body);
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(&cred),
                Some(&send(&seat, &sha(&next))),
            )
            .await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (409, Some("seat_not_waiting")),
            "reason: sent_while_{s} {}",
            r.body
        );
    }
    // a step for the person stays on the card
    let person = "請 Andy 按接續單";
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tok),
            Some(&now("reply", person)),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(person))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (422, Some("next_needs_person")),
        "reason: person_step_sent {}",
        r.body
    );
    // a new step of the seat's: a new message (the key is the step's, not only the seat's)
    let step2 = "第二步:收據綠了就推側分支";
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tok),
            Some(&now("reply", step2)),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(step2))),
        )
        .await;
    assert_eq!(r.code, 200, "reason: second_step_not_sent {}", r.body);
    assert_eq!(
        r.json["again"], false,
        "reason: second_step_taken_for_the_first {}",
        r.body
    );
    assert_ne!(
        r.json["message_id"].as_str(),
        Some(id.as_str()),
        "{}",
        r.body
    );

    // the act is listed for the page
    let r = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    assert!(
        r.body.contains("\"seat_next_send\""),
        "reason: act_not_listed {}",
        r.body
    );

    let r = d.call("GET", "/api/v1/events?limit=500", None, None).await;
    assert!(
        r.body.contains("seat.next_sent"),
        "reason: not_journaled {}",
        r.body
    );
    // this act's events and the status line's: hashes only (the fake provider echoes what it
    // read as its own output, which is journaled as any seat's output)
    let ours: Vec<String> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| {
            matches!(
                e["type"].as_str(),
                Some("seat.now" | "seat.next_sent" | "seat.message")
            )
        })
        .map(ToString::to_string)
        .collect();
    assert!(ours.len() >= 4, "reason: events_missing {ours:?}");
    let ours = ours.join("\n");
    assert!(
        !ours.contains("秘密全套") && !ours.contains("按接續單"),
        "reason: words_in_journal {}",
        r.body
    );
    d.shutdown().await;
}
