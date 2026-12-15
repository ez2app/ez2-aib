#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! r40 遇事不決 (DESIGN-r40-chat-backend-18992-1215 §4, afb95 REVIEW §4): `thread_council` is the
//! person's built-in page's alone (a user folder page 403 `page_only`; a seat's token has no such
//! act), and its members and summarizer are seats of the thread (400 `not_a_member`) before any
//! council is opened: the thread is as it was.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_council_is_the_built_in_pages_with_the_threads_seats() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let a = a.as_str();
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let b = b.as_str();
    let (c, _) = d.open("safe", &seat_dir(dir.path(), "c")).await;
    let c = c.as_str();
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "遇事不決",
               "members": [{"seat": a, "role": "observer"}, {"seat": b, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let ask = |members: Vec<&str>, summarizer: &str| {
        json!({"type": "thread_council", "thread_id": t, "item": "dfi_0123456789abcdef",
               "question": "要不要照這樣開工?", "members": members, "summarizer": summarizer,
               "idem_key": "k1"})
    };
    let posts = |v: &Reply| v.json["posts"].as_array().map_or(0, Vec::len);
    let view = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    let before = posts(&view);

    // a user folder page
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, ask(vec![a, b], a)).await;
    assert_eq!(r.code, 403, "reason: user_page_opens_a_council {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    // no item named (DESIGN-r40-council-autoitem r4): refused the same, before anything is found
    // or made (a made one would be item_made false at the page's first opening, unit tested)
    let mut bare = ask(vec![a, b], a);
    bare.as_object_mut().unwrap().remove("item");
    let r = act(&d, &user, bare.clone()).await;
    assert_eq!(r.code, 403, "reason: user_page_opens_a_council {}", r.body);
    assert_eq!(r.json["code"], "page_only", "{}", r.body);
    bare["item"] = json!(7);
    let r = act(&d, &cred, bare).await;
    assert_eq!(r.code, 400, "reason: item_not_an_id_taken {}", r.body);
    // a seat's token: no such act for it
    let ta = aibd::seat_token::tokens().issue(a).unwrap();
    let r = act(&d, &ta, ask(vec![a, b], b)).await;
    assert!(r.code >= 400, "reason: seat_opens_a_council {}", r.body);
    // a member or the summarizer not of this thread
    for (members, summarizer) in [(vec![a, c], a), (vec![a, b], c)] {
        let r = act(&d, &cred, ask(members, summarizer)).await;
        assert_eq!(r.code, 400, "reason: not_a_member_taken {}", r.body);
        assert_eq!(r.json["code"], "not_a_member", "{}", r.body);
    }
    // the form
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_council", "thread_id": t, "item": "x", "question": "",
               "members": [a], "summarizer": a, "idem_key": "k2"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: empty_question {}", r.body);
    let view = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    assert_eq!(posts(&view), before, "reason: refused_council_posted");
    d.shutdown().await;
}
