#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! A host seat takes the owner's words only (Andy 11-29 12:1x; 3e53b REVIEW-thread-send-carried
//! 30b3176e2a N2: the functions were right and the seams had not been walked). One walk with a
//! real host seat in the real stores: another seat's letter is a 403 with the words for what to
//! do next; that seat's post in a conversation calls it and the call is refused with the same
//! words; neither is in the host seat's box; the owner's own post from this run's built-in page
//! is not refused; and no 1.x seat is moved into it (3e53b 11-29 12:31). Its own binary: the
//! owner is set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon, Reply};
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

#[tokio::test(flavor = "multi_thread")]
async fn another_seats_words_do_not_reach_a_host_seat_and_the_owners_do() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    // a 1.x seat code with a folder in this machine's mail ledger (what a move asks for)
    let state = dir.path().join("state");
    std::fs::create_dir_all(state.join("dm-queue").join("7ebca")).unwrap();
    std::env::set_var("AIBD_IMPORT_STATE", &state);
    let mut d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&dir.path().join("data"), "mh_t1");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_t1").await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let th = aibd::seat_token::tokens().issue(&h).unwrap();
    let words = aibd::seat_send::refusal_words(aibd::seat_send::HOST_PERSON_ONLY);

    // a 1.x seat is not moved into it (its letters would be the host seat's to read): refused
    // before the owner is asked, and a safe seat is asked for as before
    let asked = n.load(std::sync::atomic::Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_move", "old_code": "7ebca", "seat_id": h}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: moved_into_a_host_seat {}", r.body);
    assert_eq!(
        r.json["reason"], "host_seat_not_a_move_target",
        "{}",
        r.body
    );
    assert!(r.json.get("ticket").is_none(), "{}", r.body);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        n.load(std::sync::atomic::Ordering::SeqCst),
        asked,
        "reason: the_owner_was_asked_for_a_host_move"
    );
    let r = act(
        &d,
        &page,
        json!({"type": "seat_move", "old_code": "7ebca", "seat_id": a}),
    )
    .await;
    assert_eq!(
        r.code, 202,
        "reason: a_safe_seats_move_not_asked {}",
        r.body
    );

    // a seat's letter: refused, with the words for what to do next
    let r = act(
        &d,
        &ta,
        json!({"type": "seat_send", "to": h, "text": "letter-words-kiwi"}),
    )
    .await;
    assert_eq!(
        r.code, 403,
        "reason: a_seat_wrote_to_a_host_seat {}",
        r.body
    );
    assert_eq!(r.json["code"], "host_seat_person_only", "{}", r.body);
    assert_eq!(
        r.json["message"], words,
        "reason: refusal_without_words {}",
        r.body
    );

    // a conversation the owner opened with both seats in it
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "主機",
               "members": [{"seat": a, "role": "author"}, {"seat": h, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();

    // the seat calls the host seat there: posted, the call refused, with the same words
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "to": [h], "body": "call-words-plum"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let c = call_of(&r.json["post"], &h);
    assert_eq!(
        c["state"], "failed",
        "reason: a_seat_called_a_host_seat {}",
        r.body
    );
    assert_eq!(c["failed_code"], "host_seat_person_only", "{}", r.body);
    assert_eq!(
        c["failed_message"], words,
        "reason: refused_call_without_words {}",
        r.body
    );

    // the owner calls it from this run's built-in page: not refused
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "to": [h], "body": "owner-words-fig"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let c = call_of(&r.json["post"], &h);
    assert_ne!(c["state"], "failed", "reason: the_owner_refused {}", r.body);
    assert!(
        c.get("failed_code").is_none(),
        "reason: the_owner_refused {}",
        r.body
    );

    // what waits for the host seat (or was written to it) is the owner's alone: after the
    // redeliver had its time, the owner's call is still not a failed one, and the seat's words
    // are nowhere in the host seat's box
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let v = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&page), None)
        .await;
    assert_eq!(v.code, 200, "{}", v.body);
    let posts = v.json["posts"].as_array().cloned().unwrap_or_default();
    let owners = posts
        .iter()
        .find(|p| p["body"] == "owner-words-fig")
        .unwrap_or_else(|| panic!("reason: owners_post_not_read {}", v.body));
    assert_ne!(
        call_of(owners, &h)["state"],
        "failed",
        "reason: the_owner_refused_when_written {}",
        v.body
    );
    let seats = posts
        .iter()
        .find(|p| p["body"] == "call-words-plum")
        .unwrap_or_else(|| panic!("reason: seats_post_not_read {}", v.body));
    assert_eq!(call_of(seats, &h)["state"], "failed", "{}", v.body);
    let r = act(&d, &th, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        !r.body.contains("letter-words-kiwi") && !r.body.contains("call-words-plum"),
        "reason: a_seats_words_wait_for_the_host_seat {}",
        r.body
    );

    aibd::seat_token::tokens().revoke(&a);
    aibd::seat_token::tokens().revoke(&h);
    d.shutdown().await;
}
