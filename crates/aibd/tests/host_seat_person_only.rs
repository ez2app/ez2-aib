#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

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
    // the timed sentences are a plugin, off until switched on: on here, so that what refuses one
    // for a host seat below is the rule on host seats
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "aib-schedule", true).unwrap();
    // a 1.x seat code with a folder in this machine's mail ledger (what a move asks for)
    let state = dir.path().join("state");
    std::fs::create_dir_all(state.join("dm-queue").join("7ebca")).unwrap();
    std::env::set_var("AIBD_IMPORT_STATE", &state);
    // this machine's dgrs input switch on: the widest a catch-up ever tells a seat that is not
    // safe (the owner's and a dgrs seat's posts), so "a host seat is told nothing" is not
    // passed by the switch being off
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let mut d = Daemon::start(dir.path()).await;
    aibd::seat_input::set_dgrs_input(true);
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
    let refused_id = c["message_id"].as_str().unwrap().to_owned();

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

    // what the host seat reads of the conversation with its own tool: the owner's post in
    // full, the other seat's as who and how long only (3e53b REVIEW-jia7 B)
    let v = act(&d, &th, json!({"type": "thread_view", "thread_id": t})).await;
    assert_eq!(v.code, 200, "{}", v.body);
    assert!(
        v.body.contains("owner-words-fig"),
        "reason: the_owners_post_hidden_from_the_host_seat {}",
        v.body
    );
    assert!(
        !v.body.contains("call-words-plum"),
        "reason: host_seat_reads_another_seats_post {}",
        v.body
    );
    let from_a = format!("seat:{a}");
    let hidden = v.json["posts"]
        .as_array()
        .and_then(|posts| posts.iter().find(|p| p["from_seat"] == from_a.as_str()))
        .cloned()
        .unwrap_or_else(|| panic!("reason: seats_post_not_listed {}", v.body));
    assert!(hidden.get("body").is_none(), "{}", v.body);
    assert!(hidden["len"].as_i64().unwrap_or(0) > 0, "{}", v.body);

    // nor by the id the view gives for the refused call (3e53b REVIEW-jia8 L2): no such
    // message for it; the owner's call is read by its id, with the text
    let r = act(
        &d,
        &th,
        json!({"type": "message_read", "thread_id": t, "message_id": refused_id}),
    )
    .await;
    assert_eq!(
        r.code, 404,
        "reason: host_seat_read_a_refused_call {}",
        r.body
    );
    assert!(!r.body.contains("call-words-plum"), "{}", r.body);
    let owners_id = call_of(owners, &h)["message_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = act(
        &d,
        &th,
        json!({"type": "message_read", "thread_id": t, "message_id": owners_id}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: the_owners_call_not_read {}", r.body);
    assert_eq!(r.json["message"]["body"], "owner-words-fig", "{}", r.body);

    // no timed sentence is set on it (Andy 11-29 13:0x): refused before the owner is asked
    let asked = n.load(std::sync::atomic::Ordering::SeqCst);
    let r = act(
        &d,
        &page,
        json!({"type": "seat_tick_set", "seat_id": h, "every_min": 20, "text": "tick-words-nashi"}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: a_tick_set_on_a_host_seat {}", r.body);
    assert_eq!(r.json["code"], "host_seat_no_tick", "{}", r.body);
    assert!(r.json.get("ticket").is_none(), "{}", r.body);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        n.load(std::sync::atomic::Ordering::SeqCst),
        asked,
        "reason: the_owner_was_asked_for_a_host_tick"
    );

    // no check and no fetch for it (3e53b REVIEW-jia9): since C18 a host seat's token is
    // refused before either act, by the closed list of its six acts (3e53b 20:29); the mode
    // checks inside each act stay as a second fence (unit tests in verify_run / seat_fetch)
    let r = act(&d, &th, json!({"type": "verify_seat", "seat_id": a})).await;
    assert_eq!(r.code, 403, "reason: host_seat_ran_a_check {}", r.body);
    assert_eq!(r.json["code"], "host_seat_tools_only", "{}", r.body);
    let r = act(
        &d,
        &th,
        json!({"type": "seat_fetch", "sha": "0".repeat(40)}),
    )
    .await;
    assert_eq!(r.code, 403, "reason: host_seat_fetched {}", r.body);
    assert_eq!(r.json["code"], "host_seat_tools_only", "{}", r.body);

    // a letter another seat queued before this rule (written straight into the library, as an
    // older aibd left it): open, not failed, and not in what the host seat's inbox shows
    {
        let lib =
            aib_store::MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
        let mut item = serde_json::Map::new();
        for (k, v) in [
            ("id", json!("q_00000000000000b1")),
            ("status", json!("queued")),
            ("talk_kind", json!("say")),
            ("sender_seat", json!(format!("seat:{a}"))),
            ("sender_kind", json!("seat")),
        ] {
            item.insert(k.into(), v);
        }
        lib.insert(aib_store::MessageRow {
            message_id: "q_00000000000000b1".into(),
            thread_id: format!("seat:{a}~seat:{h}"),
            from_key: format!("seat:{a}"),
            to_key: format!("seat:{h}"),
            created: "2027-01-01T00:00:01Z".into(),
            created_unix: 1_800_000_001,
            updated: "2027-01-01T00:00:01Z".into(),
            rev: 1,
            item,
            body: Some("old-letter-words-pear".into()),
            body_sha256: "0".repeat(64),
            len: 21,
            idem_owner: None,
            idem_key: None,
            journaled: true,
        })
        .unwrap();
        assert!(
            lib.open_to(&format!("seat:{h}"), aib_store::PAGE_MAX)
                .unwrap()
                .iter()
                .any(|r| r.message_id == "q_00000000000000b1"),
            "reason: the_old_letter_is_not_open"
        );
    }
    let r = act(&d, &th, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        !r.body.contains("old-letter-words-pear"),
        "reason: host_inbox_shows_an_old_letter {}",
        r.body
    );

    // the catch-up: the owner posts with nobody called, then types to the host seat; what the
    // host seat's provider reads is the typed words, with no block of the conversation in
    // front (3e53b REVIEW-jia7 A). Its folder is the one aibd kept for the seat.
    let r = act(
        &d,
        &page,
        json!({"type": "thread_send", "thread_id": t, "body": "background-words-lime"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let cwd = aib_store::Store::open(&dir.path().join("data").join("aibd.sqlite"))
        .unwrap()
        .seat_meta(&h)
        .unwrap()
        .expect("reason: no_seat_meta_row")
        .cwd;
    let h_dir = std::path::PathBuf::from(cwd);
    let typed = |words: &str| {
        harness::read_log(&h_dir)
            .iter()
            .any(|(_, line)| String::from_utf8_lossy(line).contains(words))
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        // a turn the owner's call started may still be on: typed again until it is taken
        let r = d.act(Some(&page), &h, "direct-words-yuzu").await;
        if r.code == 200 {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "reason: the_owner_never_typed_to_the_host_seat {}",
            r.body
        );
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !typed("direct-words-yuzu") {
        assert!(
            std::time::Instant::now() < end,
            "reason: typed_words_never_read {}",
            h_dir.display()
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    for words in [
        "background-words-lime",
        "call-words-plum",
        "letter-words-kiwi",
    ] {
        assert!(!typed(words), "reason: host_seat_was_told {words}");
    }

    aibd::seat_token::tokens().revoke(&a);
    aibd::seat_token::tokens().revoke(&h);
    d.shutdown().await;
}
