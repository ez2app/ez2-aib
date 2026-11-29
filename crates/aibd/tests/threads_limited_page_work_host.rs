#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! A page held to safe seats (a pairing carried over an update, a user folder page) reaches
//! safe seats only in a conversation too (fc7f9 11-29 12:04; 3e53b REVIEW-thread-send-carried M
//! and 6de29858cc L1: only the dgrs seat had a walk of "posted ⇒ the call's row refused ⇒ never
//! written"). One walk with a safe, a work and a host seat in one conversation: each such
//! page's post is written to the safe seat alone, the work and the host seat's calls are
//! refused with the seat box's own codes (a carried pairing's with the key its re-confirm is
//! for, by the seat's mode), and this run's built-in page reaches all three. Its own binary:
//! the owner is set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{read_log, seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The carry file an update to this build would leave for `cred` (as tests/pair_carry.rs).
fn put_carry(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let file = aibd::pair_carry::path(&dir.join("data"));
    aibd::platform::write_private_file(&file, doc.to_string().as_bytes()).unwrap();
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

/// Whether any line the fake provider read in `cwd` holds `words`.
fn read_words(cwd: &Path, words: &str) -> bool {
    read_log(cwd)
        .iter()
        .any(|(_, line)| String::from_utf8_lossy(line).contains(words))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_limited_pages_post_is_written_to_the_safe_seat_alone() {
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    // a pairing carried over an update: confirmed in the run before this one
    let mut d = Daemon::start(dir.path()).await;
    let carried = d.page(true).await;
    d.shutdown().await;
    put_carry(dir.path(), &carried);
    let mut d = Daemon::start(dir.path()).await;
    let st = d
        .call("GET", "/api/v1/pair/status", Some(&carried), None)
        .await;
    assert_eq!(st.json["carried"], true, "{}", st.body);
    // this run's built-in page, and a user folder page
    let page = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;

    let data = dir.path().join("data");
    host_seat::managed_host(&data, "mh_t1");
    let h = host_seat::open_host(&d, &page, &n, "mh_t1").await;
    let s_dir = seat_dir(dir.path(), "s");
    let (s, _) = d.open("safe", &s_dir).await;
    // a work seat's folder is under <data>/seat-work
    let w_dir = seat_dir(&data.join("seat-work"), "w");
    let (w, _) = d.open_as("claude", "work", &w_dir).await;

    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "三種席",
               "members": [{"seat": s, "role": "author"}, {"seat": w, "role": "reviewer"},
                           {"seat": h, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    let post = |cred: String, body: &'static str| {
        let (d, t, to) = (&d, t.clone(), json!([s, w, h]));
        async move {
            let r = act(
                d,
                &cred,
                json!({"type": "thread_send", "thread_id": t, "to": to, "body": body}),
            )
            .await;
            assert_eq!(r.code, 201, "reason: not_posted {body} {}", r.body);
            r
        }
    };

    // the carried pairing: the safe seat alone; each refusal names its seat's re-confirm key
    let r = post(carried.clone(), "carried-words-kiwi").await;
    let p = &r.json["post"];
    assert_ne!(call_of(p, &s)["state"], "failed", "{}", r.body);
    for (seat, key) in [(&w, "type_work"), (&h, "type_host")] {
        let c = call_of(p, seat);
        assert_eq!(
            c["state"], "failed",
            "reason: carried_pair_called_{key} {}",
            r.body
        );
        assert_eq!(
            c["failed_code"], "carried_pair_safe_seats_only",
            "{}",
            r.body
        );
        assert_eq!(
            c["reconfirm_act"], key,
            "reason: no_reconfirm_key {}",
            r.body
        );
    }

    // the user folder page: the safe seat alone
    let r = post(user.clone(), "userpage-words-plum").await;
    let p = &r.json["post"];
    assert_ne!(call_of(p, &s)["state"], "failed", "{}", r.body);
    for seat in [&w, &h] {
        let c = call_of(p, seat);
        assert_eq!(
            c["state"], "failed",
            "reason: user_page_called_{seat} {}",
            r.body
        );
        assert_eq!(c["failed_code"], "user_page_safe_seats_only", "{}", r.body);
        assert!(c.get("reconfirm_act").is_none(), "{}", r.body);
    }

    // this run's built-in page: all three
    let r = post(page.clone(), "owner-words-fig").await;
    for seat in [&s, &w, &h] {
        let c = call_of(&r.json["post"], seat);
        assert_ne!(
            c["state"], "failed",
            "reason: the_owner_refused_{seat} {}",
            r.body
        );
    }

    // what was written: the safe seat read all three posts, the work seat the owner's alone
    let all = [
        "carried-words-kiwi",
        "userpage-words-plum",
        "owner-words-fig",
    ];
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !(all.iter().all(|x| read_words(&s_dir, x)) && read_words(&w_dir, "owner-words-fig")) {
        assert!(
            std::time::Instant::now() < end,
            "reason: posts_never_written s={} w={}",
            read_log(&s_dir).len(),
            read_log(&w_dir).len()
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    for words in ["carried-words-kiwi", "userpage-words-plum"] {
        assert!(
            !read_words(&w_dir, words),
            "reason: work_seat_written {words}"
        );
    }
    // and nothing of theirs waits for the host seat, now or at its next start
    let th = aibd::seat_token::tokens().issue(&h).unwrap();
    let r = act(&d, &th, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        !r.body.contains("carried-words-kiwi") && !r.body.contains("userpage-words-plum"),
        "reason: a_limited_pages_words_wait_for_the_host_seat {}",
        r.body
    );
    let v = d
        .call("GET", &format!("/api/v1/threads/{t}"), Some(&page), None)
        .await;
    assert_eq!(v.code, 200, "{}", v.body);
    for p in v.json["posts"].as_array().cloned().unwrap_or_default() {
        let limited = p["body"] == "carried-words-kiwi" || p["body"] == "userpage-words-plum";
        if limited {
            for seat in [&w, &h] {
                assert_eq!(
                    call_of(&p, seat)["state"],
                    "failed",
                    "reason: refused_call_reopened {}",
                    v.body
                );
            }
        }
    }

    aibd::seat_token::tokens().revoke(&h);
    d.shutdown().await;
}
