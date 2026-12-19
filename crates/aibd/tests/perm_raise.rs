#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 暫時提權 end to end (Andy 12-19, DESIGN-perm-four-18992-1219-r4 §一): a seat asks and nothing
//! is raised; the owner's yes for these very words raises it when its turn ends, in the same
//! conversation; another seat's letter waits meanwhile and its own inbox shows how many only; a
//! lower one in between does not end the raise; over, the seat is back where it was and the
//! letter goes in; one kept for good holds nothing and can still be taken back.
//!
//! One test in its own binary: the owner and the raises are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{work_dir, Daemon};
use owner::{
    act, data_of, earlier, keep_conversation, mode_of, open_raise, raise, resumed, rows, starts,
    texts, until, until_mode, until_raise, Owner,
};
use serde_json::json;
use std::sync::atomic::Ordering;

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_is_the_owners_waits_for_the_turn_and_goes_back_by_itself() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let (wa, wb) = (work_dir(dir.path(), "a"), work_dir(dir.path(), "b"));
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    aibd::seat_input::set_dgrs_input(true);
    let page = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (a, _) = d.open("safe", &wa).await;
    let (b, _) = d.open("safe", &wb).await;
    let conv = keep_conversation(&claude, &wa).await;
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();

    // a seat asks for itself only, and never twice at once
    let ask = |why: &str| json!({"type": "perm_raise_ask", "to": "dgrs", "why": why});
    let mut other = ask("要看外面的資料夾");
    other["seat_id"] = json!(b);
    let r = act(&d, &ta, other).await;
    assert_eq!(r.code, 400, "reason: asked_for_another_seat {}", r.body);
    let r = act(&d, &ta, ask("兩\n行")).await;
    assert_eq!(r.code, 400, "reason: reason_of_two_lines {}", r.body);
    let r = act(&d, &ta, ask("要看外面的資料夾")).await;
    assert_eq!(r.code, 202, "reason: ask_refused {}", r.body);
    let id = r.json["raise_id"].as_str().unwrap().to_owned();
    let r = act(&d, &ta, ask("再一次")).await;
    assert_eq!(r.code, 409, "reason: asked_twice {}", r.body);
    assert!(r.body.contains("raise_open"), "{}", r.body);
    assert_eq!(
        o.asked.load(Ordering::SeqCst),
        0,
        "reason: a_window_without_the_person"
    );
    let card = open_raise(&d, &page, &a).await;
    assert_eq!(card["state"], "asked", "{card}");
    assert_eq!(card["why"], "要看外面的資料夾", "reason: reason_not_shown");
    assert_eq!(card["letters"]["n"], 0, "{card}");

    // only the built-in page answers
    let yes = json!({"type": "perm_raise_answer", "seat_id": a, "raise_id": id, "hold": "30m"});
    for (who, cred) in [("seat", &ta), ("user_page", &user)] {
        let r = act(&d, cred, yes.clone()).await;
        assert_eq!(r.code, 403, "reason: answered_by_{who} {}", r.body);
        assert!(r.body.contains("page_only"), "{}", r.body);
    }
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: raised_unasked");

    // the window's yes is for these very words
    let first = act(&d, &page, yes.clone()).await;
    assert_eq!(first.code, 202, "reason: not_asked {}", first.body);
    o.answered(1).await;
    let said = o.said.lock().unwrap()[0].clone();
    assert!(
        said.contains("從討論提高到全開 30 分鐘"),
        "reason: window_words {said}"
    );
    let mut brought = yes.clone();
    brought["at"] = first.json["at"].clone();
    brought["ticket"] = first.json["ticket"].clone();
    let mut longer = brought.clone();
    longer["hold"] = json!("1h");
    let r = act(&d, &page, longer).await;
    assert_eq!(r.code, 403, "reason: other_time_taken {}", r.body);

    // pressed while the seat is in a turn: it waits for the turn's end
    let r = d.act(Some(&page), &a, "hold").await;
    assert_eq!(r.code, 200, "{}", r.body);
    until("not_in_a_turn", || {
        texts(&wa).iter().any(|t| t.contains("hold"))
    })
    .await;
    let r = act(&d, &page, brought).await;
    assert_eq!(r.code, 200, "reason: yes_refused {}", r.body);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(mode_of(&d, &a).await, "safe", "reason: raised_in_a_turn");
    assert_eq!(open_raise(&d, &page, &a).await["state"], "waiting");

    // another seat's letter waits from the press on
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let letter = json!({"type": "seat_send", "to": a, "text": "別席寫的一封"});
    let r = act(&d, &tb, letter).await;
    assert_eq!(r.code, 202, "reason: letter_refused {}", r.body);
    assert_eq!(r.json["waits_for"], "held_until_lowered", "{}", r.body);
    assert!(r.json["latest"].is_i64(), "reason: no_latest {}", r.body);

    // the turn ends: raised, in the same conversation, told so
    let n = starts(&wa).len();
    let r = d.act(Some(&page), &a, "好了").await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_at_the_turns_end").await;
    until("not_started_again", || starts(&wa).len() > n).await;
    assert!(resumed(&wa, &conv), "reason: another_conversation");
    until("not_told", || {
        texts(&wa).iter().any(|t| t.contains("已提高到全開"))
    })
    .await;
    let on = until_raise(&d, &page, &a, "on").await;
    assert!(on["until"].is_i64(), "{on}");

    // its own inbox: how many, and never a word of it
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let r = act(&d, &ta, json!({"type": "message_inbox"})).await;
    assert_eq!(r.json["held"], 1, "reason: held_not_counted {}", r.body);
    assert!(
        !r.body.contains("別席寫的一封"),
        "reason: held_letter_shown {}",
        r.body
    );

    // lowered to the middle: the raise goes on, and so does the holding
    let r = act(&d, &ta, json!({"type": "perm_lower", "to": "dgrs"})).await;
    assert_eq!(r.json["unchanged"], true, "{}", r.body);
    let r = act(&d, &ta, json!({"type": "perm_lower", "to": "work"})).await;
    assert_eq!(r.code, 202, "reason: lower_refused {}", r.body);
    until_mode(&d, &a, "work", "not_lowered").await;
    assert_eq!(
        open_raise(&d, &page, &a).await["state"],
        "on",
        "reason: raise_ended_by_a_lowering"
    );
    assert!(
        !texts(&wa).iter().any(|t| t.contains("別席寫的一封")),
        "reason: held_letter_written"
    );

    // its time is over: back to what it was, and the letter goes in
    o.any.store(true, Ordering::SeqCst);
    earlier(&data, &a, 3600);
    until_mode(&d, &a, "safe", "not_back").await;
    until_raise(&d, &page, &a, "none").await;
    until("letter_lost", || {
        texts(&wa).iter().any(|t| t.contains("別席寫的一封"))
    })
    .await;
    assert!(resumed(&wa, &conv), "reason: back_in_another_conversation");
    assert!(
        texts(&wa).iter().any(|t| t.contains("你現在的權限是討論")),
        "reason: not_told_it_is_back"
    );
    assert_eq!(rows(&data, &a), [("over".into(), "time_over".into())]);

    // for good: nothing is held and nothing is timed; taken back, it is where it was
    let always = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "always"});
    let r = raise(&d, &o, &page, &always).await;
    assert_eq!(r.code, 200, "reason: always_refused {}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised_for_good").await;
    until_raise(&d, &page, &a, "none").await;
    assert_eq!(
        aibd::perm_raise_do::holds(&a),
        None,
        "reason: held_for_good"
    );
    let list = act(&d, &page, json!({"type": "perm_raise_list"})).await;
    assert_eq!(
        (
            &list.json["kept"][0]["seat_id"],
            &list.json["kept"][0]["from"]
        ),
        (&json!(a), &json!("safe")),
        "reason: kept_not_listed {}",
        list.body
    );
    let r = act(
        &d,
        &page,
        json!({"type": "perm_raise_back", "seat_id": a, "now": true}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: not_taken_back {}", r.body);
    until_mode(&d, &a, "safe", "still_raised").await;
    let list = act(&d, &page, json!({"type": "perm_raise_list"})).await;
    assert_eq!(
        list.json["kept"],
        json!([]),
        "reason: kept_after_it_was_taken_back"
    );

    // a brand that begins a new conversation, and what is not above it
    let r = act(
        &d,
        &page,
        json!({"type": "perm_raise_answer", "seat_id": a, "to": "safe", "hold": "30m"}),
    )
    .await;
    assert_eq!(r.code, 409, "reason: raised_to_the_same {}", r.body);
    d.shutdown().await;
}
