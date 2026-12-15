#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! `after=` (DESIGN-page-perf-backend, 9ad07 12-15): a thread read with `after=<post id>` has
//! only the posts written after that post of the thread, oldest first, and says `after` back; the
//! last post gives `posts: []`. The id is checked as reply_to's is: another thread's or none is
//! 404 after_not_found, this thread's delivery row 400 after_not_a_post; `cursor` with it 400.
//! A seat's thread_view takes it too; the version names it in `capabilities.reads`.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

async fn read(d: &Daemon, cred: &str, t: &str, q: &str) -> Reply {
    d.call("GET", &format!("/api/v1/threads/{t}{q}"), Some(cred), None)
        .await
}

fn ids(r: &Reply) -> Vec<String> {
    r.json["posts"]
        .as_array()
        .unwrap_or_else(|| panic!("reason: no_posts {}", r.body))
        .iter()
        .map(|p| p["message_id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_after_a_post_has_only_the_newer_posts() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (c, _) = d.open("safe", &seat_dir(dir.path(), "c")).await;
    let cred = d.page(true).await;
    let open = |title: &str, members: &[&str]| {
        json!({"type": "thread_open", "title": title,
               "members": members.iter().map(|m| json!({"seat": m, "role": "observer"})).collect::<Vec<_>>()})
    };
    let r = act(&d, &cred, open("新的才讀", &[&a])).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(&d, &cred, open("另一串", &[&c])).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t2 = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let mut p = Vec::new();
    let mut delivery = String::new();
    for text in ["一", "二", "三"] {
        let r = act(
            &d,
            &cred,
            json!({"type": "thread_send", "thread_id": t, "body": text, "to": [a]}),
        )
        .await;
        assert_eq!(r.code, 201, "{}", r.body);
        p.push(r.json["post"]["message_id"].as_str().unwrap().to_string());
        delivery = r.json["post"]["calls"][0]["message_id"]
            .as_str()
            .unwrap()
            .to_string();
    }
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t2, "body": "別串", "to": [c]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let other = r.json["post"]["message_id"].as_str().unwrap().to_string();

    let whole = read(&d, &cred, &t, "").await;
    assert_eq!(whole.code, 200, "{}", whole.body);
    assert_eq!(ids(&whole), p, "reason: whole_read");
    assert!(
        whole.json.get("after").is_none(),
        "reason: after_said_unasked"
    );

    let r = read(&d, &cred, &t, &format!("?after={}", p[0])).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(ids(&r), p[1..], "reason: after_wrong");
    assert_eq!(r.json["after"], p[0], "reason: after_not_said");
    assert!(r.json.get("more_after").is_none() && r.json.get("next").is_none());
    assert_eq!(r.json["thread_id"], t);

    let r = read(&d, &cred, &t, &format!("?after={}", p[2])).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        ids(&r).is_empty(),
        "reason: after_last_not_empty {}",
        r.body
    );
    assert_eq!(r.json["after"], p[2]);

    let refused = |r: &Reply, code: u16, name: &str| {
        assert_eq!(r.code, code, "reason: {name} {}", r.body);
        assert_eq!(r.json["code"], name, "{}", r.body);
    };
    let r = read(&d, &cred, &t, &format!("?after={delivery}")).await;
    refused(&r, 400, "after_not_a_post");
    let r = read(&d, &cred, &t, &format!("?after={other}")).await;
    refused(&r, 404, "after_not_found");
    let r = read(&d, &cred, &t, "?after=q_ffffffffffffffff").await;
    refused(&r, 404, "after_not_found");
    let r = read(&d, &cred, &t, "?after=q_XYZ").await;
    refused(&r, 400, "after_not_a_post");
    let r = read(&d, &cred, &t, &format!("?after={}&cursor={}", p[0], p[2])).await;
    refused(&r, 400, "cursor_and_after");

    // a member seat's thread_view takes it too; a seat not in the thread is refused as before
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_view", "thread_id": t, "after": p[1]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(ids(&r), p[2..], "reason: seat_after_wrong");
    let tc = aibd::seat_token::tokens().issue(&c).unwrap();
    let plain = act(&d, &tc, json!({"type": "thread_view", "thread_id": t})).await;
    let with = act(
        &d,
        &tc,
        json!({"type": "thread_view", "thread_id": t, "after": p[1]}),
    )
    .await;
    assert_ne!(plain.code, 200, "{}", plain.body);
    assert_eq!(
        (with.code, &with.json["code"]),
        (plain.code, &plain.json["code"]),
        "reason: after_tells_a_non_member"
    );

    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    assert_eq!(v.code, 200, "{}", v.body);
    assert!(v.json["capabilities"]["reads"]
        .as_array()
        .is_some_and(|r| r.contains(&json!("thread_after"))));
}
