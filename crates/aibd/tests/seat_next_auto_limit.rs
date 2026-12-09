#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-08 16:5x 「要的就是讓 AI 一直持續開發，設了五次就要能設開關可以關閉」 (afb95
//! REVIEW-pr947 L2): the whole machine's `next_auto_limit`. 0 = off (the default): aibd sends a
//! seat its own steps however many in a row. n: after n in a row with no person typing to that
//! seat the card waits (「已連續自動 n 次，等你按」) until a person types. The built-in page moves
//! it (`next_auto_set`) and the new value is in force for the very next send and `/now`; a set
//! counts from then on (every seat's row starts at 0, 5b560 12-08).
//!
//! One test in its own binary: the limit is the whole process's, as it is the whole machine's.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use sha2::{Digest, Sha256};

fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn send(seat: &str, h: &str) -> String {
    serde_json::json!({"type": "seat_next_send", "seat_id": seat, "next_sha256": h}).to_string()
}

fn now(state: &str, next: &str) -> String {
    serde_json::json!({"type": "seat_now", "item": "階段做完", "done": 2, "total": 2,
        "state": state, "track": 80, "why": "w", "idea": "給人看的點子", "next": next})
    .to_string()
}

fn set(n: serde_json::Value) -> String {
    serde_json::json!({"type": "next_auto_set", "limit": n}).to_string()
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

/// The seat writes `step` as its next and the page sends it: the reply.
async fn step(d: &Daemon, tok: &str, cred: &str, seat: &str, step: &str) -> harness::Reply {
    let r = d
        .call("POST", "/api/v1/act", Some(tok), Some(&now("reply", step)))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    d.call(
        "POST",
        "/api/v1/act",
        Some(cred),
        Some(&send(seat, &sha(step))),
    )
    .await
}

/// Five steps in a row all sent, each answered again for a second tab (not one more).
async fn five(d: &Daemon, tok: &str, cred: &str, seat: &str, tag: &str) {
    for i in 1..=5 {
        let st = format!("{tag}第 {i} 步:跑全套");
        let r = step(d, tok, cred, seat, &st).await;
        assert_eq!(r.code, 200, "reason: {tag}_step_{i}_not_sent {}", r.body);
        assert_eq!(r.json["again"], false, "{}", r.body);
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(cred),
                Some(&send(seat, &sha(&st))),
            )
            .await;
        assert_eq!(
            (r.code, r.json["again"].as_bool()),
            (200, Some(true)),
            "reason: {tag}_second_tab_step_{i} {}",
            r.body
        );
    }
}

async fn set_to(d: &Daemon, cred: &str, n: u32) {
    let r = d
        .call("POST", "/api/v1/act", Some(cred), Some(&set(n.into())))
        .await;
    assert_eq!(
        (r.code, r.json["limit"].as_u64()),
        (200, Some(u64::from(n))),
        "reason: set_{n}_refused {}",
        r.body
    );
}

async fn status(d: &Daemon, cred: &str) -> serde_json::Value {
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(cred),
            Some(&serde_json::json!({"type": "next_auto_status"}).to_string()),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limit_is_off_by_default_five_holds_the_sixth_and_a_change_is_in_force_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "autorun");
    let (seat, _session) = d.open("safe", &cwd).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let cred = d.page(true).await;

    // 0 = off, the default: eight in a row all go, the card is never held
    let s = status(&d, &cred).await;
    assert_eq!(
        (s["limit"].as_u64(), s["on"].as_bool()),
        (Some(0), Some(false)),
        "reason: default_not_off {s}"
    );
    for i in 1..=8 {
        let r = step(&d, &tok, &cred, &seat, &format!("關著第 {i} 步:跑全套")).await;
        assert_eq!(r.code, 200, "reason: off_step_{i}_held {}", r.body);
        assert_eq!(
            mine(&d, &cred, &seat).await["now"]["next_auto_held"],
            false,
            "reason: off_board_held_{i}"
        );
    }

    // set 5 (5b560 12-08: counted from now): every seat's count starts at 0, so the seat
    // eight in a row is not held; five more (a second tab counting the same card is the first
    // message again, not one more), the sixth waits
    set_to(&d, &cred, 5).await;
    assert_eq!(
        mine(&d, &cred, &seat).await["now"]["next_auto_held"],
        false,
        "reason: set_did_not_start_from_zero"
    );
    five(&d, &tok, &cred, &seat, "設了 5").await;
    let held = "設了 5 第 6 步:跑全套";
    let r = step(&d, &tok, &cred, &seat, held).await;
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
    assert_eq!(
        mine(&d, &cred, &seat).await["now"]["next_auto_held"],
        true,
        "reason: board_not_held"
    );

    // back to 0: the same card goes at once (no restart)
    set_to(&d, &cred, 0).await;
    assert_eq!(
        mine(&d, &cred, &seat).await["now"]["next_auto_held"],
        false,
        "reason: off_again_still_held"
    );
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&send(&seat, &sha(held))),
        )
        .await;
    assert_eq!(r.code, 200, "reason: off_again_not_sent {}", r.body);

    // 5 as before (afb95 L2): five in a row, the sixth waits until a person types anything
    set_to(&d, &cred, 5).await;
    five(&d, &tok, &cred, &seat, "連續").await;
    let held = "連續第 6 步:跑全套";
    let r = step(&d, &tok, &cred, &seat, held).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("next_auto_limit")),
        "reason: sixth_again_sent {}",
        r.body
    );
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

    // afb95 REVIEW-pr947 L1: a user folder page neither moves nor reads it
    let user = d.page_form(true, "&to=user").await;
    for body in [
        set(0.into()),
        serde_json::json!({"type": "next_auto_status"}).to_string(),
    ] {
        let r = d
            .call("POST", "/api/v1/act", Some(&user), Some(&body))
            .await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("page_only")),
            "reason: user_page_reached_the_limit {body} {}",
            r.body
        );
    }
    // a bad value is refused and changes nothing; a seat token does not move it
    for bad in [
        serde_json::json!(100),
        serde_json::json!(-1),
        serde_json::json!("0"),
    ] {
        let r = d
            .call("POST", "/api/v1/act", Some(&cred), Some(&set(bad.clone())))
            .await;
        assert_eq!(r.code, 400, "reason: bad_limit_taken {bad} {}", r.body);
    }
    let r = d
        .call("POST", "/api/v1/act", Some(&tok), Some(&set(0.into())))
        .await;
    assert_ne!(r.code, 200, "reason: seat_token_set_it {}", r.body);
    assert_eq!(
        status(&d, &cred).await["limit"].as_u64(),
        Some(5),
        "reason: refused_set_changed_it"
    );

    // kept in aibd's data folder: a restarted aibd reads it
    let file = dir
        .path()
        .join("Application Support")
        .join("aibd")
        .join("next-auto-limit.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        (v["schema"].as_str(), v["limit"].as_u64()),
        (Some("aib-next-auto-limit/v1"), Some(5)),
        "reason: not_kept {v}"
    );
    d.shutdown().await;
    std::fs::write(
        &file,
        serde_json::json!({"schema": "aib-next-auto-limit/v1", "limit": 3}).to_string(),
    )
    .unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    assert_eq!(
        status(&d, &cred).await["limit"].as_u64(),
        Some(3),
        "reason: restart_did_not_read_it"
    );
    d.shutdown().await;
}
