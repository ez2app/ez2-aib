#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! r40 表情 (DESIGN-r40-chat-backend-18992-1215 §2, afb95 REVIEW §2): `thread_react` puts one of
//! the eight emoji on a post of the thread, once per sender, post and emoji; `on: false` takes it
//! back. The post is checked as reply_to's is (afb95 M1: not there and another thread's are one
//! 404; this thread's delivery row is 400). A user folder page and a non-member are refused; the
//! 31st in a minute is 429. It is no post and calls no one: the posts, the calls and a member's
//! inbox are the same before and after (afb95 N1: the pace of posts does not see it).

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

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

fn react(t: &str, m: &str, emoji: &str, on: bool) -> Value {
    json!({"type": "thread_react", "thread_id": t, "message_id": m, "emoji": emoji, "on": on})
}

/// The thread's posts as the page reads them.
async fn posts(d: &Daemon, cred: &str, t: &str) -> Vec<Value> {
    let v = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(cred), None)
        .await;
    assert_eq!(v.code, 200, "{}", v.body);
    v.json["posts"].as_array().unwrap().clone()
}

fn rx_of(posts: &[Value], id: &str) -> Value {
    posts
        .iter()
        .find(|p| p["message_id"] == id)
        .map(|p| p.get("rx").cloned().unwrap_or(Value::Null))
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_emoji_on_a_post_of_its_own_thread_once_and_calling_no_one() {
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
    let send = |thread: &str, to: &str| json!({"type": "thread_send", "thread_id": thread, "body": "按這一句", "to": [to]});
    let r = act(&d, &cred, send(&t, &a)).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let did = r.json["post"]["calls"][0]["message_id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = act(&d, &cred, send(&t2, &c)).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid2 = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let did2 = r.json["post"]["calls"][0]["message_id"]
        .as_str()
        .unwrap()
        .to_string();

    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let before_posts = posts(&d, &cred, &t).await;
    let before_inbox = shape(&act(&d, &tb, json!({"type": "message_inbox"})).await);

    // the person and a member seat; ❤️ with its U+FE0F
    let heart = "\u{2764}\u{FE0F}";
    let r = act(&d, &cred, react(&t, &pid, "\u{1F44D}", true)).await;
    assert_eq!(r.code, 200, "reason: react_refused {}", r.body);
    assert_eq!(r.json["changed"], true);
    let r = act(&d, &ta, react(&t, &pid, heart, true)).await;
    assert_eq!(r.code, 200, "reason: react_refused {}", r.body);
    // the same again: one row still (afb95 X5: two emoji of one sender are two rows)
    let r = act(&d, &ta, react(&t, &pid, heart, true)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["changed"], false, "reason: put_twice {}", r.body);
    let r = act(&d, &ta, react(&t, &pid, "\u{1F389}", true)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let after = posts(&d, &cred, &t).await;
    let rx = rx_of(&after, &pid);
    let got: Vec<(String, String)> = rx
        .as_array()
        .unwrap_or_else(|| panic!("reason: rx_not_read {rx}"))
        .iter()
        .map(|x| {
            assert!(x["at"].as_str().is_some_and(|s| !s.is_empty()));
            (
                x["emoji"].as_str().unwrap().to_owned(),
                x["by"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(got.len(), 3, "reason: rx_count {rx}");
    assert!(got.contains(&(heart.to_owned(), format!("seat:{a}"))));
    assert!(got.contains(&("\u{1F389}".to_owned(), format!("seat:{a}"))));
    assert!(got
        .iter()
        .any(|(e, by)| e == "\u{1F44D}" && by.starts_with("human:")));

    // taken back; taking back one that is not there is fine too
    let r = act(&d, &ta, react(&t, &pid, "\u{1F389}", false)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["changed"], true);
    let r = act(&d, &ta, react(&t, &pid, "\u{1F389}", false)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["changed"], false);
    let after = posts(&d, &cred, &t).await;
    assert_eq!(
        rx_of(&after, &pid).as_array().unwrap().len(),
        2,
        "reason: off_kept"
    );

    // no post, no call, nothing in a member's inbox (afb95 N1, X7)
    assert_eq!(after.len(), before_posts.len(), "reason: react_posted");
    // the same calls, to the same seats: a call made before may have been delivered since,
    // so its status and revision are not compared
    let called = |p: &Value| -> Vec<(Value, Value)> {
        p["calls"]
            .as_array()
            .map(|c| {
                c.iter()
                    .map(|x| (x["message_id"].clone(), x["seat"].clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    for (x, y) in after.iter().zip(&before_posts) {
        assert_eq!(called(x), called(y), "reason: react_called");
    }
    let inbox = shape(&act(&d, &tb, json!({"type": "message_inbox"})).await);
    assert_eq!(inbox, before_inbox, "reason: react_delivered");

    // the emoji: the eight only, as whole strings (afb95 N3: ❤ without U+FE0F is not ❤️)
    for bad in ["\u{2764}", "x", "\u{1F44D}\u{1F44D}", ""] {
        let r = act(&d, &ta, react(&t, &pid, bad, true)).await;
        assert_eq!(r.code, 400, "reason: emoji_list {bad:?} {}", r.body);
        assert_eq!(r.json["code"], "emoji_not_allowed", "{}", r.body);
    }

    // the post: reply_to's very order (afb95 M1)
    let none = act(&d, &cred, react(&t, "q_0000000000000000", heart, true)).await;
    assert_eq!(none.code, 404, "{}", none.body);
    assert_eq!(none.json["code"], "message_not_found");
    for other in [&pid2, &did2] {
        let r = act(&d, &cred, react(&t, other, heart, true)).await;
        assert_eq!(
            shape(&r),
            shape(&none),
            "reason: react_other_thread_told_apart {}",
            r.body
        );
    }
    let r = act(&d, &cred, react(&t, &did, heart, true)).await;
    assert_eq!(r.code, 400, "reason: react_on_a_delivery_row {}", r.body);
    assert_eq!(r.json["code"], "not_a_post");

    // a non-member seat: the thread is gone for it, as for a post
    let tc = aibd::seat_token::tokens().issue(&c).unwrap();
    let plain = act(
        &d,
        &tc,
        json!({"type": "thread_send", "thread_id": t, "body": "x"}),
    )
    .await;
    let r = act(&d, &tc, react(&t, &pid, heart, true)).await;
    assert_eq!(r.code, 404, "reason: non_member_reacts {}", r.body);
    assert_eq!(
        shape(&r),
        shape(&plain),
        "reason: non_member_told {}",
        r.body
    );

    // a user folder page's acts are not the person's
    let user = d.page_form(true, "&to=user").await;
    let r = act(&d, &user, react(&t, &pid, heart, true)).await;
    assert_eq!(r.code, 403, "reason: user_page_reacts {}", r.body);
    assert_eq!(r.json["code"], "react_built_in_page_only", "{}", r.body);

    // thirty a minute, one sender in one thread: a's five above count (the refused emoji do
    // not: they are refused before the pace)
    let mut last = 0;
    for i in 0..40 {
        let r = act(&d, &ta, react(&t, &pid, "\u{1F914}", i % 2 == 0)).await;
        last = r.code;
        if r.code == 429 {
            assert_eq!(r.json["code"], "too_many_reactions", "{}", r.body);
            assert_eq!(i + 5, 30, "reason: react_pace_at {i}");
            break;
        }
        assert_eq!(r.code, 200, "{}", r.body);
    }
    assert_eq!(last, 429, "reason: react_never_paced");
    // another sender is not slowed by a's
    let r = act(&d, &tb, react(&t, &pid, "\u{1F914}", true)).await;
    assert_eq!(r.code, 200, "reason: pace_shared {}", r.body);
    d.shutdown().await;
}

/// r40 情緒 (DESIGN-r40-chat-backend §3, afb95 §3 M1): a post's `mood` is kept as written and
/// read back on the post; a hidden character in it (a Tag character after the why) is 400
/// before anything is written; a joined emoji (U+200D) is taken.
#[tokio::test(flavor = "multi_thread")]
async fn a_mood_is_kept_as_written_and_a_hidden_one_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "情緒",
               "members": [{"seat": a, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let mood = json!([
        ["\u{1F468}\u{200D}\u{1F4BB}", "專注", "在寫刀"],
        ["\u{1FAE0}", "累", ""]
    ]);
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "body": "好了", "mood": mood}),
    )
    .await;
    assert_eq!(r.code, 201, "reason: mood_refused {}", r.body);
    assert_eq!(r.json["post"]["mood"], mood, "reason: mood_not_answered");
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let before = posts(&d, &cred, &t).await;
    let p = before
        .iter()
        .find(|p| p["message_id"] == pid.as_str())
        .unwrap();
    assert_eq!(p["mood"], mood, "reason: mood_not_kept");

    for bad in [
        json!([["\u{1F624}", "不服", "看\u{E0041}\u{E0042}"]]),
        json!([["\u{1F624}", "不\n服", ""]]),
        json!([
            ["\u{1F624}", "a", ""],
            ["\u{1F624}", "b", ""],
            ["\u{1F624}", "c", ""],
            ["\u{1F624}", "d", ""]
        ]),
    ] {
        let r = act(
            &d,
            &ta,
            json!({"type": "thread_send", "thread_id": t, "body": "x", "mood": bad}),
        )
        .await;
        assert_eq!(r.code, 400, "reason: mood_taken {bad} {}", r.body);
        assert_eq!(r.json["code"], "mood_invalid", "{}", r.body);
    }
    assert_eq!(
        posts(&d, &cred, &t).await.len(),
        before.len(),
        "reason: refused_mood_posted"
    );
    d.shutdown().await;
}

/// r40 已讀時間 (DESIGN-r40-chat-backend §5): the person reads up to the 2nd post, then the
/// 5th, then the 2nd again: posts 1–2 name the first move's time, 3–5 the second's (never
/// earlier), the read back moves nothing, and `read_by` stays a list of names.
#[tokio::test(flavor = "multi_thread")]
async fn a_readers_time_is_when_it_first_read_up_to_the_post() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "已讀",
               "members": [{"seat": a, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let mut ids = Vec::new();
    for i in 0..5 {
        let r = act(
            &d,
            &cred,
            json!({"type": "thread_send", "thread_id": t, "body": format!("第 {i} 句")}),
        )
        .await;
        assert_eq!(r.code, 201, "{}", r.body);
        ids.push(r.json["post"]["message_id"].as_str().unwrap().to_string());
    }
    let read = |id: &str| json!({"type": "thread_read", "thread_id": t, "message_id": id});
    // the third read is back: the mark stays at the 5th
    for (id, upto) in [(&ids[1], &ids[1]), (&ids[4], &ids[4]), (&ids[1], &ids[4])] {
        let r = act(&d, &cred, read(id)).await;
        assert_eq!(r.code, 200, "{}", r.body);
        assert_eq!(
            r.json["read_upto"],
            upto.as_str(),
            "reason: mark_moved_back"
        );
    }
    let ps = posts(&d, &cred, &t).await;
    let by = |i: usize| {
        ps.iter()
            .find(|p| p["message_id"] == ids[i].as_str())
            .unwrap()
    };
    let me = by(4)["read_by"][0]
        .as_str()
        .unwrap_or_else(|| panic!("reason: read_back_moved_the_mark {}", by(4)))
        .to_string();
    assert!(by(4)["read_by"].is_array(), "reason: read_by_shape");
    let time = |i: usize| {
        by(i)["read_at"][&me]
            .as_str()
            .unwrap_or_else(|| panic!("reason: move_not_kept {}", by(i)))
            .to_string()
    };
    let (first, second) = (time(0), time(4));
    assert_eq!(time(1), first, "reason: not_the_first_move");
    assert_eq!(time(2), second, "reason: an_earlier_move_named");
    assert_eq!(time(3), second);
    assert!(
        first <= second,
        "reason: times_out_of_order {first} {second}"
    );
    // a member seat reads that the person read it, not when (9ad07 / afb95 §5 M1)
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let v = act(&d, &ta, json!({"type": "thread_view", "thread_id": t})).await;
    assert_eq!(v.code, 200, "{}", v.body);
    let seen = v.json["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["message_id"] == ids[4].as_str())
        .unwrap()
        .clone();
    assert_eq!(
        seen["read_by"],
        json!([me]),
        "reason: read_by_hidden_from_seat"
    );
    assert!(
        seen.get("read_at").and_then(|r| r.get(&me)).is_none(),
        "reason: person_time_to_a_seat {seen}"
    );
    d.shutdown().await;
}

/// b58db r41 (Andy 02:4x): 認同 is its own reaction, `agree`: put and taken back as the emoji
/// are, shown in rx; never on one's own post (the person's or a seat's); the version names it.
#[tokio::test(flavor = "multi_thread")]
async fn agree_is_someone_elses_and_named_in_the_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "認同",
               "members": [{"seat": a, "role": "observer"}, {"seat": b, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_send", "thread_id": t, "body": "同意嗎", "to": [a]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let mine = r.json["post"]["message_id"].as_str().unwrap().to_string();
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let tb = aibd::seat_token::tokens().issue(&b).unwrap();
    let r = act(
        &d,
        &ta,
        json!({"type": "thread_send", "thread_id": t, "body": "我覺得可以"}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let theirs = r.json["post"]["message_id"].as_str().unwrap().to_string();

    // one's own post: refused, the person's and a seat's
    let r = act(&d, &cred, react(&t, &mine, "agree", true)).await;
    assert_eq!(r.code, 400, "reason: own_agree_taken {}", r.body);
    assert_eq!(r.json["code"], "agree_own_post", "{}", r.body);
    let r = act(&d, &ta, react(&t, &theirs, "agree", true)).await;
    assert_eq!(r.code, 400, "reason: own_agree_taken {}", r.body);
    assert_eq!(r.json["code"], "agree_own_post", "{}", r.body);
    // someone else's: put, shown, taken back
    let r = act(&d, &cred, react(&t, &theirs, "agree", true)).await;
    assert_eq!(r.code, 200, "reason: agree_refused {}", r.body);
    let r = act(&d, &tb, react(&t, &theirs, "agree", true)).await;
    assert_eq!(r.code, 200, "reason: agree_refused {}", r.body);
    let r = act(&d, &ta, react(&t, &mine, "agree", true)).await;
    assert_eq!(r.code, 200, "reason: agree_refused {}", r.body);
    let after = posts(&d, &cred, &t).await;
    let by_of = |id: &str| -> Vec<String> {
        rx_of(&after, id)
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["emoji"] == "agree")
            .map(|x| x["by"].as_str().unwrap().to_owned())
            .collect()
    };
    let on_theirs = by_of(&theirs);
    assert_eq!(on_theirs.len(), 2, "reason: agree_count {on_theirs:?}");
    assert!(on_theirs.contains(&format!("seat:{b}")));
    assert!(on_theirs.iter().any(|x| x.starts_with("human:")));
    assert_eq!(by_of(&mine), [format!("seat:{a}")]);
    let r = act(&d, &tb, react(&t, &theirs, "agree", false)).await;
    assert_eq!(r.json["changed"], true, "{}", r.body);
    // the word as written only
    for bad in ["Agree", "認同", "agree "] {
        let r = act(&d, &tb, react(&t, &theirs, bad, true)).await;
        assert_eq!(
            r.json["code"], "emoji_not_allowed",
            "reason: {bad:?} {}",
            r.body
        );
    }
    let v = d.call("GET", "/api/v1/version", None, None).await;
    let kinds = v.json["capabilities"]["thread_react"].as_array().unwrap();
    assert_eq!(kinds.len(), 9, "{}", v.body);
    assert_eq!(kinds[8], "agree", "reason: agree_not_named {}", v.body);
    assert!(
        v.json["capabilities"]["prefs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "lang"),
        "{}",
        v.body
    );
    d.shutdown().await;
}
