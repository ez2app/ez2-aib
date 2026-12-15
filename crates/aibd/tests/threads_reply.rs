#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! r40 回覆某一句 (DESIGN-r40-chat-backend-18992-1215 §1, afb95 REVIEW §1): `thread_send` takes
//! `reply_to`, a post of the same thread only; another thread's post or delivery row answers
//! exactly as an id that is not there (M1); a delivery row of this thread is 400; the form is
//! checked first (N1); it calls no one; aibd's own fields stay refused.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

/// An answer without its request id (each call has its own).
fn shape(r: &Reply) -> (u16, Value) {
    let mut j = r.json.clone();
    if let Some(m) = j.as_object_mut() {
        m.remove("request_id");
    }
    (r.code, j)
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_points_at_a_post_of_its_own_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (c, _) = d.open("safe", &seat_dir(dir.path(), "c")).await;
    let cred = d.page(true).await;
    let open = |title: &str, members: &[&str]| {
        json!({"type": "thread_open", "title": title,
               "members": members.iter().map(|m| json!({"seat": m, "role": "observer"})).collect::<Vec<_>>()})
    };
    let r = act(&d, &cred, open("共同對話", &[&a, &b])).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(&d, &cred, open("另一串", &[&a, &c])).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t2 = r.json["thread"]["thread_id"].as_str().unwrap().to_string();

    let send = |thread: &str, extra: Value| {
        let mut b = json!({"type": "thread_send", "thread_id": thread, "body": "回這一句"});
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    // the post answered, and its delivery row to a
    let r = act(&d, &cred, send(&t, json!({"to": [a]}))).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let did = r.json["post"]["calls"][0]["message_id"]
        .as_str()
        .unwrap()
        .to_string();
    // another thread's post and its delivery row
    let r = act(&d, &cred, send(&t2, json!({"to": [c]}))).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid2 = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let did2 = r.json["post"]["calls"][0]["message_id"]
        .as_str()
        .unwrap()
        .to_string();

    // the person replies: written, shown, and nobody is called by it
    let r = act(&d, &cred, send(&t, json!({"reply_to": pid}))).await;
    assert_eq!(r.code, 201, "reason: reply_same_thread_refused {}", r.body);
    assert_eq!(r.json["post"]["reply_to"], pid.as_str(), "{}", r.body);
    assert_eq!(
        r.json["post"]["calls"],
        json!([]),
        "reason: reply_called_someone {}",
        r.body
    );
    // a member seat replies too (the MCP tool sends the same body)
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let r = act(&d, &ta, send(&t, json!({"reply_to": pid, "to": [b]}))).await;
    assert_eq!(r.code, 201, "reason: reply_same_thread_refused {}", r.body);
    assert_eq!(r.json["post"]["reply_to"], pid.as_str());
    assert_eq!(r.json["post"]["to"], json!([format!("seat:{b}")]));

    // another thread's post or delivery row: the very answer of an id that is not there (M1)
    let none = act(
        &d,
        &cred,
        send(&t, json!({"reply_to": "q_0000000000000000"})),
    )
    .await;
    assert_eq!(none.code, 404, "{}", none.body);
    assert_eq!(none.json["code"], "reply_not_found", "{}", none.body);
    for other in [&pid2, &did2] {
        let r = act(&d, &cred, send(&t, json!({"reply_to": other}))).await;
        assert_eq!(
            shape(&r),
            shape(&none),
            "reason: reply_other_thread_told_apart {}",
            r.body
        );
    }
    // this thread's delivery row is not a post
    let r = act(&d, &cred, send(&t, json!({"reply_to": did}))).await;
    assert_eq!(r.code, 400, "reason: reply_to_a_delivery_row {}", r.body);
    assert_eq!(r.json["code"], "reply_not_a_post");
    // the form first (N1)
    for bad in [
        json!("x"),
        json!("Q_0123456789ABCDEF"),
        json!(7),
        json!(["q_0000000000000000"]),
    ] {
        let r = act(&d, &cred, send(&t, json!({"reply_to": bad}))).await;
        assert_eq!(r.code, 400, "reason: reply_id_form {}", r.body);
        assert_eq!(r.json["code"], "reply_not_a_post", "{}", r.body);
    }
    // a seat that is not a member learns nothing: the thread is gone, as without reply_to
    let tc = aibd::seat_token::tokens().issue(&c).unwrap();
    let plain = act(&d, &tc, send(&t, json!({}))).await;
    let r = act(&d, &tc, send(&t, json!({"reply_to": pid}))).await;
    assert_eq!(plain.code, 404, "{}", plain.body);
    assert_eq!(
        shape(&r),
        shape(&plain),
        "reason: reply_non_member {}",
        r.body
    );
    // what aibd writes stays aibd's (afb95 §1: auto above all, §4 leaves it out of the pace)
    for field in [
        json!({"auto": "turn_end"}),
        json!({"source": {"kind": "summary"}}),
    ] {
        let r = act(&d, &cred, send(&t, field.clone())).await;
        assert_eq!(r.code, 400, "reason: aibd_field_sent {field} {}", r.body);
        assert_eq!(r.json["code"], "field_not_allowed", "{}", r.body);
    }

    // the thread shows the reply's pointer
    let v = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&cred), None)
        .await;
    assert_eq!(v.code, 200, "{}", v.body);
    let replies = v.json["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["reply_to"] == pid.as_str())
        .count();
    assert_eq!(replies, 2, "reason: reply_not_kept {}", v.body);
    d.shutdown().await;
}
