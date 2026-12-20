#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! r46 reply-once (DESIGN-r46-reply-once-18992-1218 r2, afb95 REVIEW c3ba46d928a6cc79 + appendix
//! 4ec15e2aa4cd4363): a safe seat answers a dgrs seat's letter once, to that seat only; the
//! answer waits in the dgrs seat's inbox and only a line with none of its words is typed there.
//! Its own process: the dgrs input switch is process-wide.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, read_log, seat_dir, Daemon};

#[tokio::test(flavor = "multi_thread")]
async fn a_safe_seat_answers_a_full_permission_seats_letter_once_and_only_to_it() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    aibd::seat_input::set_dgrs_input(true);
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (c, _) = d.open("dgrs", &seat_dir(dir.path(), "c")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let send = |to: &str, text: &str, reply_to: Option<&str>| {
        let mut v = serde_json::json!({"type": "seat_send", "to": to, "text": text});
        if let Some(r) = reply_to {
            v["reply_to"] = serde_json::json!(r);
        }
        v.to_string()
    };
    // a writes to b: once
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&ta),
            Some(&send(&b, "請查一下", None)),
        )
        .await;
    assert!(r.code == 200 || r.code == 202, "{}", r.body);
    assert_eq!(
        r.json["reply_path"], "once",
        "reason: once_not_said {}",
        r.body
    );
    let letter = r.json["message_id"].as_str().unwrap().to_owned();
    // without reply_to, b still cannot write to a
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&send(&a, "hi", None)),
        )
        .await;
    assert_eq!(r.code, 403, "reason: free_letter_to_dgrs {}", r.body);
    // M2: answering a's letter but to c
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&send(&c, "hi", Some(&letter))),
        )
        .await;
    assert_eq!(r.code, 403, "reason: answer_to_another {}", r.body);
    assert_eq!(r.json["code"], "reply_not_allowed", "{}", r.body);
    // too long
    let long = "x".repeat(4097);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&send(&a, &long, Some(&letter))),
        )
        .await;
    assert_eq!(
        r.json["code"], "reply_too_long",
        "reason: long_taken {}",
        r.body
    );
    // the answer: long, distinctive, several scripts, full width (afb95 appendix 1)
    let answer =
        "回覆ＡＢＣ：検証の結果は良好です。결과는 좋습니다 DISTINCT-ANSWER-7f3e 全形テキスト１２３";
    let before = read_log(&seat_dir(dir.path(), "a")).len();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&send(&a, answer, Some(&letter))),
        )
        .await;
    assert!(
        r.code == 200 || r.code == 202,
        "reason: answer_refused {}",
        r.body
    );
    // once only
    let r2 = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&tb),
            Some(&send(&a, "again", Some(&letter))),
        )
        .await;
    assert_eq!(
        r2.json["code"], "reply_used",
        "reason: twice_taken {}",
        r2.body
    );
    // what a's terminal got: the notice, none of the answer's words
    let log = log_with(&seat_dir(dir.path(), "a"), before + 1);
    assert!(log.len() > before, "reason: notice_not_typed");
    let typed: Vec<u8> = log[before..].iter().flat_map(|(_, l)| l.clone()).collect();
    let typed = String::from_utf8_lossy(&typed).into_owned();
    for w in answer.split_whitespace().chain(["DISTINCT-ANSWER-7f3e"]) {
        assert!(!typed.contains(w), "reason: answer_typed {w} {typed}");
    }
    assert!(
        typed.contains("message_read"),
        "reason: notice_missing {typed}"
    );
    assert!(typed.contains(&letter), "reason: letter_id_missing {typed}");
    aibd::seat_token::tokens().revoke(&a);
    aibd::seat_token::tokens().revoke(&b);
    d.shutdown().await;
}
