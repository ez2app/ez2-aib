#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! The owner's typing reaches every kind of seat the page opens, a 管理網站 seat too (5b560
//! 12-11: r20's site seat refused Andy's words with seat_mode_takes_no_input; aeb5c 12-11 (a)).
//! And a site seat takes the owner's words only, as a host seat (afb95
//! NOTE-site-seat-input-checklist 12-11): another seat's letter is a 403 with its words, that
//! seat's call in a conversation is refused the same, and neither is in the site seat's box or
//! its view of the conversation. A seat of each mode is opened as a safe seat and its mode
//! written in the store (a real site / host seat needs a host that answers): the gates read
//! the mode from the store at each call.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, log_with, seat_dir, text_of, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The call of `seat` in a post's answer.
fn call_of<'a>(post: &'a Value, seat: &str) -> &'a Value {
    post["calls"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|c| c["seat"] == format!("seat:{seat}").as_str())
        })
        .unwrap_or_else(|| panic!("reason: seat_not_called {seat} {post}"))
}

fn set_mode(dir: &std::path::Path, seat: &str, mode: &str) {
    let c = rusqlite::Connection::open(data_path(dir).join("aibd.sqlite")).unwrap();
    let n = c
        .execute(
            "UPDATE seat_meta SET mode = ?1 WHERE seat_id = ?2",
            [mode, seat],
        )
        .unwrap();
    assert_eq!(n, 1, "reason: mode_not_written {seat} {mode}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_types_to_every_seat_the_page_opens_and_a_site_seat_takes_no_other() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    // a dgrs seat takes input only with this switch: on, so every mode the page opens is asked
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let mut d = Daemon::start_max(dir.path(), 8).await;
    aibd::seat_input::set_dgrs_input(true);
    let page = d.page(true).await;

    // every mode the page can open (the dialog's list) takes the owner's typing: 200, written
    let mut site = String::new();
    for mode in aib_seatopen::SEAT_MODES {
        let cwd = seat_dir(dir.path(), &format!("m_{mode}"));
        let (seat, _) = d.open("safe", &cwd).await;
        set_mode(dir.path(), &seat, mode);
        let words = format!("owner-words-{mode}");
        let r = d.act(Some(&page), &seat, &words).await;
        assert_eq!(r.code, 200, "reason: owner_refused_{mode} {}", r.body);
        let log = log_with(&cwd, 1);
        assert!(
            log.iter().any(|(_, l)| text_of(l).contains(&words)),
            "reason: owner_words_not_written_{mode}"
        );
        if *mode == "site" {
            site = seat;
        }
    }
    assert!(!site.is_empty(), "reason: site_not_in_the_dialog_list");

    // another seat's letter to the site seat: refused, with the words for what to do next
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let ts = aibd::seat_token::tokens().issue(&site).unwrap();
    let words = aibd::seat_send::refusal_words(aibd::seat_send::SITE_PERSON_ONLY);

    // a letter that reached a seat while it was safe, the seat now a site seat: its box and
    // message_read give only the owner's rows, so the letter is not read (afb95 12-11 item 7)
    let cwd = seat_dir(dir.path(), "was_safe");
    let (w, _) = d.open("safe", &cwd).await;
    let r = act(
        &d,
        &ta,
        json!({"type": "seat_send", "to": w, "text": "early-words-pear"}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: letter_to_a_safe_seat {}", r.body);
    let early = r.json["message_id"].as_str().unwrap().to_owned();
    let tw = aibd::seat_token::tokens().issue(&w).unwrap();
    let r = act(&d, &tw, json!({"type": "message_inbox"})).await;
    assert!(
        r.body.contains("early-words-pear"),
        "reason: safe_seat_box_without_the_letter {}",
        r.body
    );
    set_mode(dir.path(), &w, "site");
    let r = act(&d, &tw, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        !r.body.contains("early-words-pear"),
        "reason: a_site_seats_box_lists_another_seats_letter {}",
        r.body
    );
    let r = act(
        &d,
        &tw,
        json!({"type": "message_read", "message_id": early}),
    )
    .await;
    assert!(
        !r.body.contains("early-words-pear"),
        "reason: a_site_seat_reads_another_seats_letter {} {}",
        r.code,
        r.body
    );

    let r = act(
        &d,
        &ta,
        json!({"type": "seat_send", "to": site, "text": "letter-words-kiwi"}),
    )
    .await;
    assert_eq!(
        r.code, 403,
        "reason: a_seat_wrote_to_a_site_seat {}",
        r.body
    );
    assert_eq!(r.json["code"], "site_seat_person_only", "{}", r.body);
    assert_eq!(r.json["message"], words, "{}", r.body);

    // a conversation the owner opened with both: the seat's call is refused the same
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "網站",
               "members": [{"seat": a, "role": "author"}, {"seat": site, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "to": [site], "body": "call-words-plum"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let c = call_of(&r.json["post"], &site);
    assert_eq!(
        c["state"], "failed",
        "reason: a_seat_called_a_site_seat {}",
        r.body
    );
    assert_eq!(c["failed_code"], "site_seat_person_only", "{}", r.body);

    // the owner's call from this run's page: not refused
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "to": [site], "body": "owner-words-fig"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let c = call_of(&r.json["post"], &site);
    assert_ne!(c["state"], "failed", "reason: the_owner_refused {}", r.body);

    // what the site seat reads: the seat's words nowhere in its box; in the conversation the
    // owner's post in full, the other seat's without its text
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let r = act(&d, &ts, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        !r.body.contains("letter-words-kiwi") && !r.body.contains("call-words-plum"),
        "reason: a_seats_words_wait_for_the_site_seat {}",
        r.body
    );
    let v = act(&d, &ts, json!({"type": "thread_view", "thread_id": t})).await;
    assert_eq!(v.code, 200, "{}", v.body);
    assert!(
        v.body.contains("owner-words-fig"),
        "reason: the_owners_post_hidden_from_the_site_seat {}",
        v.body
    );
    assert!(
        !v.body.contains("call-words-plum"),
        "reason: site_seat_reads_another_seats_post {}",
        v.body
    );
    d.shutdown().await;
}
