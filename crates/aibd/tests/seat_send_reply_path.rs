#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! NR1 (18992 DESIGN-r46-msg-need-wake r2 §3; 9ad07 q_56fa06f3 2): a dgrs seat's letter to a
//! seat that may not write back to it (a safe seat: safe_cannot_send_to_dgrs) is sent, and the
//! answer says no letter can come back; to another dgrs seat it says nothing of the kind. Its
//! own process: the dgrs input switch is process-wide.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};

#[tokio::test(flavor = "multi_thread")]
async fn a_letter_to_a_seat_that_cannot_write_back_says_so() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    aibd::seat_input::set_dgrs_input(true);
    let (a, _) = d.open("dgrs", &seat_dir(dir.path(), "a")).await;
    let (safe, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (dgrs, _) = d.open("dgrs", &seat_dir(dir.path(), "c")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    for (to, none) in [(&safe, true), (&dgrs, false)] {
        let send =
            serde_json::json!({"type": "seat_send", "to": to, "text": "收到請回"}).to_string();
        let r = d.call("POST", "/api/v1/act", Some(&ta), Some(&send)).await;
        assert!(r.code == 200 || r.code == 202, "{}", r.body);
        if none {
            assert_eq!(
                r.json["reply_path"], "none",
                "reason: reply_path_missing {}",
                r.body
            );
            assert_eq!(
                r.json["reply_words"],
                aibd::seat_send::REPLY_NONE_WORDS,
                "{}",
                r.body
            );
        } else {
            assert!(
                r.json.get("reply_path").is_none() && r.json.get("reply_words").is_none(),
                "reason: reply_path_on_a_seat_that_can_answer {}",
                r.body
            );
        }
    }
    aibd::seat_token::tokens().revoke(&a);
    d.shutdown().await;
}
