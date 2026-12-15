#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! r40 遇事不決 end to end (9ad07 12-16: Andy's ask is to see the AIs discuss and reach a
//! conclusion in the chat): the built-in page starts a council from a shared conversation with
//! no item named; its member seats answer with their own seat tokens and its summarizer
//! concludes with its own, as a live seat's MCP tools do; each comes back into the thread as an
//! `auto: council` post calling no one: the ask, each answer as its seat, the conclusion as the
//! summarizer with its verdict. Its own process: the AI Dev Flow plugin is switched on in a home
//! of this test's own (`EZ2_AIB_HOME`), and the flow file is opened once per process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

async fn council_posts(d: &Daemon, cred: &str, t: &str) -> Vec<Value> {
    let v = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(cred), None)
        .await;
    assert_eq!(v.code, 200, "{}", v.body);
    v.json["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["auto"] == "council")
        .cloned()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("aib-home");
    let switches = home.join("state").join("aib-plugin");
    std::fs::create_dir_all(&switches).unwrap();
    std::fs::write(switches.join("switches.json"), r#"{"ai-dev-flow":"on"}"#).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let (c, _) = d.open("safe", &seat_dir(dir.path(), "c")).await;
    let cred = d.page(true).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_open", "title": "共同對話",
               "members": [{"seat": a, "role": "observer"}, {"seat": b, "role": "observer"},
                           {"seat": c, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_owned();

    // the chat box: no item named, the thread's 「對話討論」 is made
    let r = act(
        &d,
        &cred,
        json!({"type": "thread_council", "thread_id": t, "question": "要不要照這樣開工?",
               "members": [a, b], "summarizer": c, "idem_key": "chat-k1"}),
    )
    .await;
    assert!(r.code < 300, "reason: council_not_opened {}", r.body);
    let council = r.json["council"].as_str().unwrap().to_owned();
    assert_eq!(
        r.json["item_made"], true,
        "reason: chat_item_not_made {}",
        r.body
    );
    let asked = council_posts(&d, &cred, &t).await;
    assert_eq!(asked.len(), 1, "reason: ask_not_posted {asked:?}");
    assert_eq!(asked[0]["council_kind"], "ask", "{asked:?}");
    assert_eq!(asked[0]["council"], council.as_str(), "{asked:?}");

    // the members answer with their own seat tokens (a live seat's MCP act)
    for (seat, words) in [(&a, "可以開工"), (&b, "先補測試再開工")] {
        let tok = aibd::seat_token::tokens().issue(seat).unwrap();
        let r = act(
            &d,
            &tok,
            json!({"type": "dev_flow_council_answer", "council": council, "text": words,
                   "idem_key": format!("ans-{seat}")}),
        )
        .await;
        assert!(r.code < 300, "reason: answer_refused {seat} {}", r.body);
    }
    // the summarizer concludes with its own (it is called once every member answered)
    let tc = aibd::seat_token::tokens().issue(&c).unwrap();
    let conclude = json!({"type": "dev_flow_council_conclude", "council": council,
        "verdict": "revise",
        "per_member": [{"member": a, "said": "可以開工"}, {"member": b, "said": "先補測試"}],
        "agreed": "方向可以", "changes": "先補測試再開工", "idem_key": "sum-1"});
    let mut last = String::new();
    let mut done = false;
    for _ in 0..100 {
        let r = act(&d, &tc, conclude.clone()).await;
        if r.code < 300 {
            done = true;
            break;
        }
        last = r.body;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(done, "reason: conclusion_refused {last}");

    let posts = council_posts(&d, &cred, &t).await;
    let kinds: Vec<&str> = posts
        .iter()
        .filter_map(|p| p["council_kind"].as_str())
        .collect();
    let answers: Vec<&Value> = posts
        .iter()
        .filter(|p| p["council_kind"] == "answer")
        .collect();
    assert_eq!(
        answers.len(),
        2,
        "reason: answers_not_back {kinds:?} {posts:?}"
    );
    for seat in [&a, &b] {
        assert!(
            answers.iter().any(|p| p["from_seat"]
                .as_str()
                .unwrap_or("")
                .contains(seat.as_str())),
            "reason: answer_not_as_its_seat {seat} {answers:?}"
        );
    }
    let sum: Vec<&Value> = posts
        .iter()
        .filter(|p| p["council_kind"] == "sum")
        .collect();
    assert_eq!(
        sum.len(),
        1,
        "reason: conclusion_not_back {kinds:?} {posts:?}"
    );
    assert_eq!(sum[0]["verdict"], "revise", "{}", sum[0]);
    assert!(
        sum[0]["from_seat"]
            .as_str()
            .unwrap_or("")
            .contains(c.as_str()),
        "reason: conclusion_not_as_summarizer {}",
        sum[0]
    );
    for p in &posts {
        assert_eq!(p["council"], council.as_str(), "{p}");
        assert_eq!(p["to"], json!([]), "reason: council_post_calls {p}");
    }
    d.shutdown().await;
}
