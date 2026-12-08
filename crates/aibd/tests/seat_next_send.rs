#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 5b560 12-08 浮動訊息, aibd side end to end: a seat writes its own `next` with its token; the
//! built-in page names it by hash (`seat_next_send`); aibd reads the line now, sends `派工:<next>`
//! to that seat as the system once per `send_key`, and refuses a changed / busy / person step.
//! A seat token cannot ask for a send. The journal keeps the hash, never the words.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, read_log, seat_dir, Daemon};
use sha2::{Digest, Sha256};
use std::path::Path;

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

/// How many lines the seat read carry `step` in the next step's own voice (aeb5c L1: never the
/// 自動推進's work order marker).
fn got(cwd: &Path, step: &str) -> usize {
    read_log(cwd)
        .iter()
        .map(|(_, l)| all_text(l))
        .filter(|t| t.contains(step))
        .inspect(|t| {
            assert!(
                t.contains("浮動訊息") && !t.contains("來自 自動推進"),
                "reason: next_in_the_drives_voice {t}"
            );
        })
        .count()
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
    assert!(
        r.body.contains("\"next_person\":false"),
        "reason: seat_step_flagged_for_the_person {}",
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

    // aeb5c M1: a user folder page reads the next as {len, sha256} and so holds the hash; it
    // still sends nothing
    let user = d.page_form(true, "&to=user").await;
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&user),
            Some(&send(&seat, &sha(step))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("seat_next_send_built_in_page_only")),
        "reason: user_page_sent {}",
        r.body
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(got(&cwd, step), 0, "reason: user_page_reached_the_seat");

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
        let _ = log_with(&cwd, 1);
        assert_eq!(got(&cwd, step), 1, "reason: seat_did_not_get_it_once");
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
    // 39ac5: the board says so, the page does not count down for it
    let r = d.call("GET", "/api/v1/now", Some(&cred), None).await;
    let mine = r.json["now"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["seat_id"] == seat.as_str())
        .cloned()
        .unwrap();
    assert_eq!(
        mine["now"]["next_person"], true,
        "reason: person_step_not_flagged {}",
        r.body
    );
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
    // aeb5c N3: the same words written again later (another second) are a new step
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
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
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["again"], false,
        "reason: same_words_later_not_sent {}",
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

/// The pairing carried over an update (S89-pair-carry), as tests/gh_view_page_carried.rs writes it.
fn put_carry(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let path = aibd::pair_carry::path(&dir.join("data"));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

/// aeb5c REVIEW-nextsend M1: a pairing carried over an update sends no next step, and the seat
/// gets nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_carried_over_an_update_sends_no_next_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let later = d.page(true).await;
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    let st = d
        .call("GET", "/api/v1/pair/status", Some(&later), None)
        .await;
    assert_eq!(st.json["carried"], true, "{}", st.body);
    let cwd = seat_dir(dir.path(), "carried");
    let (seat, _session) = d.open("safe", &cwd).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let step = "帶過來的配對不能送的一步";
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&now("reply", step)))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&later),
            Some(&send(&seat, &sha(step))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("carried_pair_read_and_safe_only")),
        "reason: carried_pair_sent {}",
        r.body
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(got(&cwd, step), 0, "reason: carried_pair_reached_the_seat");
    d.shutdown().await;
}

/// aeb5c REVIEW-pr947 L1: a step sent while the seat is in a turn is queued, and written after
/// the turn in the next step's own voice (redeliver), never the 自動推進's.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_sent_during_a_turn_is_written_after_it_in_its_own_voice() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "inturn");
    let (seat, _session) = d.open("safe", &cwd).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let cred = d.page(true).await;
    // the person starts a turn that does not end yet (the fake prints no result for `hold`)
    let r = d.act(Some(&cred), &seat, "hold").await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(log_with(&cwd, 1).len(), 1);
    let step = "回合中送的下一步";
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&now("reply", step)))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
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
        r.json["state"], "queued",
        "reason: written_in_a_turn {}",
        r.body
    );
    assert_eq!(got(&cwd, step), 0, "reason: written_in_a_turn");
    // the result of this text ends the turn; the queued step is written after it
    let r = d.act(Some(&cred), &seat, "go").await;
    assert_eq!(r.code, 200, "{}", r.body);
    let _ = log_with(&cwd, 3);
    assert_eq!(got(&cwd, step), 1, "reason: queued_step_not_written_once");
    d.shutdown().await;
}

/// One seat's line on the board as the built-in page reads it.
async fn mine(d: &Daemon, cred: &str, seat: &str) -> serde_json::Value {
    let r = d.call("GET", "/api/v1/now", Some(cred), None).await;
    r.json["now"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["seat_id"] == seat)
        .cloned()
        .unwrap()
}

/// afb95 REVIEW-pr947 L2 (5b560 12-08): aibd sends a seat its own steps 5 times in a row with no
/// person typing to it, then holds the 6th on the card (「已連續自動 5 次，等你按」) until a person
/// types anything to that seat. The same step answered again (two tabs) is not counted.
#[tokio::test(flavor = "multi_thread")]
async fn five_steps_in_a_row_then_the_card_waits_for_a_person() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "autorun");
    let (seat, _session) = d.open("safe", &cwd).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let cred = d.page(true).await;
    for i in 1..=5 {
        let step = format!("連續第 {i} 步:跑全套");
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(&tok),
                Some(&now("reply", &step)),
            )
            .await;
        assert_eq!(r.code, 200, "{}", r.body);
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(&cred),
                Some(&send(&seat, &sha(&step))),
            )
            .await;
        assert_eq!(r.code, 200, "reason: step_{i}_not_sent {}", r.body);
        assert_eq!(r.json["again"], false, "{}", r.body);
        // a second tab counting the same card: the first message again, not one more in the row
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(&cred),
                Some(&send(&seat, &sha(&step))),
            )
            .await;
        assert_eq!(
            (r.code, r.json["again"].as_bool()),
            (200, Some(true)),
            "reason: second_tab_step_{i} {}",
            r.body
        );
    }
    let held = "連續第 6 步:跑全套";
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&now("reply", held)))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        mine(&d, &cred, &seat).await["now"]["next_auto_held"],
        true,
        "reason: board_not_held"
    );
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(held))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("next_auto_limit")),
        "reason: sixth_in_a_row_sent {}",
        r.body
    );
    assert!(
        r.body.contains("已連續自動 5 次，等你按"),
        "reason: card_words {}",
        r.body
    );
    assert_eq!(got(&cwd, held), 0, "reason: sixth_reached_the_seat");
    // a person types anything to that seat: it counts from 0 again
    let r = d.act(Some(&cred), &seat, "好").await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        mine(&d, &cred, &seat).await["now"]["next_auto_held"],
        false,
        "reason: person_did_not_free_it"
    );
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(held))),
        )
        .await;
    assert_eq!(r.code, 200, "reason: not_sent_after_the_person {}", r.body);
    assert_eq!(r.json["again"], false, "{}", r.body);
    d.shutdown().await;
}
