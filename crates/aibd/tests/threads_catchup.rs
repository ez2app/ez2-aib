#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! N-workspace catch-up (SPEC-workspace-multiseat §8, b4297): a seat not called in a shared
//! conversation still learns what was said. The next text that starts a turn of the seat
//! carries, as its own first block, the posts it has not seen (not its own, not those that
//! called it); then its read mark moves, so the next turn carries nothing again.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{log_with, read_log, seat_dir, Daemon, Reply};
use serde_json::{json, Value};

/// A test's data folder, kept for as long as this binary runs: the assignments' table of the
/// process (`assign::wire`) stays in the folder of the test that started first, and the tests of
/// this file run at once. A `TempDir` dropped at its end took the file from the others, and the
/// seat just assigned was answered 400 `to_not_a_member` (aeb5c on r3; #869 was the same).
fn kept_dir() -> &'static tempfile::TempDir {
    Box::leak(Box::new(tempfile::tempdir().unwrap()))
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn blocks(line: &[u8]) -> Vec<String> {
    let v: Value = serde_json::from_slice(line).unwrap();
    match &v["message"]["content"] {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .map(|b| b["text"].as_str().unwrap_or_default().to_owned())
            .collect(),
        _ => Vec::new(),
    }
}

/// Wait until aibd has read the end of `seat`'s turn: only a text that starts a turn carries a
/// block, and the fake logs a text before it prints the result that ends its turn.
async fn turn_over(d: &Daemon, cred: &str, seat: &str) {
    for _ in 0..200 {
        let r = d.call("GET", "/api/v1/usage", Some(cred), None).await;
        let rows = r.json["usage"].as_array().cloned().unwrap_or_default();
        if rows
            .iter()
            .any(|u| u["seat_id"] == seat && u["turn_started_at"].is_null())
        {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: turn_never_ended");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_not_called_reads_the_conversation_at_its_next_turn() {
    let dir = kept_dir();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let b_dir = seat_dir(dir.path(), "b");
    let (b, _) = d.open("safe", &b_dir).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "對話框",
               "members": [{"seat": a, "role": "author"}, {"seat": b, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    for (body, to) in [("大家先看進度", Value::Null), ("請 @b 審這片", json!([b]))] {
        let r = act(
            &d,
            &cred,
            json!({"type": "thread_send", "thread_id": t, "body": body, "to": to}),
        )
        .await;
        assert_eq!(r.code, 201, "{}", r.body);
    }
    // b was called by the second post: that one arrives as its own delivery, the first rides
    // in front of it (b was not in a turn), told only
    let got = log_with(&b_dir, 1);
    let first = blocks(&got[0].1);
    assert!(
        first[0].contains("沒被點名") && first[0].contains("大家先看進度"),
        "reason: catch_up_missing {first:?}"
    );
    assert!(
        !first[0].contains("審這片"),
        "reason: called_post_in_catch_up {first:?}"
    );
    assert_eq!(first.last().unwrap(), "請 @b 審這片");

    // the read mark moved: the person's next text to b, a turn of its own, carries no block
    turn_over(&d, &cred, &b).await;
    let r = d.act(Some(&cred), &b, "下一句").await;
    assert_eq!(r.code, 200, "{}", r.body);
    let got = log_with(&b_dir, 2);
    let second = blocks(&got[1].1);
    assert_eq!(
        second,
        vec!["下一句".to_string()],
        "reason: told_twice {second:?}"
    );
    d.shutdown().await;
}

/// What the person types to one seat is not background (a trial run on preview.25, 12-23: a seat
/// told 「只回收到兩個字」 answered that nobody had called it). The posts it has not seen ride in
/// front of that text; the block says where it ends and that what follows is for the seat, so
/// 「不必回」 is said of the posts alone. Told so to the brands whose blocks are joined into one
/// text too ([`aibd::turn_wire::user_text`]).
#[tokio::test(flavor = "multi_thread")]
async fn what_is_typed_to_one_seat_is_set_apart_from_the_background() {
    let dir = kept_dir();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "direct-a")).await;
    let b_dir = seat_dir(dir.path(), "direct-b");
    let (b, _) = d.open("safe", &b_dir).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "大廳",
               "members": [{"seat": a, "role": "author"}, {"seat": b, "role": "reviewer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    for body in ["大家先看進度", "今天先到這裡"] {
        let r = act(
            &d,
            &cred,
            json!({"type": "thread_send", "thread_id": t, "body": body, "to": Value::Null}),
        )
        .await;
        assert_eq!(r.code, 201, "{}", r.body);
    }
    let r = d.act(Some(&cred), &b, "只回收到兩個字").await;
    assert_eq!(r.code, 200, "{}", r.body);
    let line = log_with(&b_dir, 1)[0].1.clone();
    let got = blocks(&line);
    let joined = aibd::turn_wire::user_text(&line).unwrap();
    println!("claude blocks: {got:#?}\njoined (grok / copilot / agy):\n{joined}");
    assert_eq!(
        got.last().unwrap(),
        "只回收到兩個字",
        "reason: typed_words_changed"
    );
    assert!(
        got[0].contains("今天先到這裡"),
        "reason: catch_up_missing {got:?}"
    );
    let end = got[0].lines().last().unwrap();
    assert!(
        end.starts_with("[aibd] 背景到這裡結束") && end.contains("直接給你的話"),
        "reason: background_has_no_end {got:?}"
    );
    assert!(
        joined.ends_with(&format!("{end}\n只回收到兩個字")),
        "reason: joined_text_not_set_apart {joined}"
    );
    d.shutdown().await;
}

/// a9136 b1a39a86 / 5d33a PREREAD 7bfb32ab N1: a tree item's thread is caught up on by the
/// seats assigned on the item now, not by a seat named in the list sent at open.
#[tokio::test(flavor = "multi_thread")]
async fn an_items_thread_is_caught_up_on_by_its_assigned_seats_only() {
    let dir = kept_dir();
    let mut d = Daemon::start(dir.path()).await;
    let a_dir = seat_dir(dir.path(), "a");
    let c_dir = seat_dir(dir.path(), "c");
    let (a, _) = d.open("safe", &a_dir).await;
    let (c, _) = d.open("safe", &c_dir).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "assign_add", "node_id": "N-item", "seat_id": a, "role": "author"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "node": "N-item", "title": "項目",
               "members": [{"seat": c, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "項目上的話"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    assert_eq!(d.act(Some(&cred), &a, "a 開工").await.code, 200);
    assert_eq!(d.act(Some(&cred), &c, "c 開工").await.code, 200);
    let ga = log_with(&a_dir, 1);
    assert!(
        blocks(&ga[0].1)[0].contains("項目上的話"),
        "reason: assigned_seat_not_told {:?}",
        blocks(&ga[0].1)
    );
    let gc = log_with(&c_dir, 1);
    assert!(
        !blocks(&gc[0].1).iter().any(|x| x.contains("項目上的話")),
        "reason: unassigned_seat_caught_up {:?}",
        blocks(&gc[0].1)
    );
    d.shutdown().await;
}

/// 5d33a 7bfb32ab N2 (a9136 b1a39a86; b4297 redeliver): a call queued for a seat that waits
/// for a slot, whose assignment is removed before it starts, is not written when it starts:
/// it is settled failed `not_a_member`.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_queued_before_the_assignment_was_removed_is_not_written() {
    let dir = kept_dir();
    let mut d = Daemon::start(dir.path()).await;
    let (_, b_session) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    for i in 0..3 {
        let _ = d
            .open("safe", &seat_dir(dir.path(), &format!("run{i}")))
            .await;
    }
    let e_dir = seat_dir(dir.path(), "e");
    let body = json!({"persona_uid": "un0eba", "provider": "claude", "mode": "safe",
                      "cwd": e_dir.to_str().unwrap()})
    .to_string();
    let r = d
        .call("POST", "/api/v1/seats/open", None, Some(&body))
        .await;
    assert_eq!(r.json["session"]["state"], "pending", "{}", r.body);
    let e = r.json["seat"]["seat_id"].as_str().unwrap().to_string();
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "assign_add", "node_id": "N-gone", "seat_id": e, "role": "author"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "node": "N-gone", "title": "項目",
               "members": [{"seat": e, "role": "author"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "還沒開的席", "to": [e]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let r = act(
        &d,
        &cred,
        json!({"type": "assign_remove", "node_id": "N-gone", "seat_id": e, "role": "author"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    // a slot frees: e starts, and its start's redeliver judges the call again
    let r = d
        .call(
            "DELETE",
            &format!("/api/v1/sessions/{b_session}"),
            None,
            None,
        )
        .await;
    assert!(r.code < 300, "{}", r.body);
    let mut state = Value::Null;
    for _ in 0..50 {
        let v = d
            .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
            .await;
        state = v.json["posts"][0]["calls"][0].clone();
        if state["state"] != "queued" && !state["state"].is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        state["failed_code"], "not_a_member",
        "reason: removed_member_redelivered {state}"
    );
    assert!(
        !read_log(&e_dir)
            .iter()
            .any(|(_, l)| String::from_utf8_lossy(l).contains("還沒開的席")),
        "reason: written_after_removal"
    );
    d.shutdown().await;
}
