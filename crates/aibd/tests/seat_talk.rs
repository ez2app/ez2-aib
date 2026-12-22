#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared helpers poll the fake provider's log
#![cfg(unix)]

//! 重開 with a choice (crate::seat_talk), through every brand's seat: 全新開 begins a conversation
//! that is told its mode and persona again; 接回舊席 goes on in the one left last (claude), or is
//! refused with why, and a refusal starts nothing and changes nothing. End to end on the fake
//! provider: no account, no usage. A copilot seat is refused off macOS: looked at there only.
//!
//! PENDING SECURITY REVIEW.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/brand_words.rs"]
mod words;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::json;
use std::path::Path;
use words::{card, given, home, say, stop_all, Given, BODY};

/// The seat stopped, then 重開 with `talk` (none: as a plain one).
async fn again(d: &Daemon, page: &str, seat: &str, talk: Option<&str>, key: &str) -> Reply {
    stop_all(d).await;
    let mut body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    if let Some(t) = talk {
        body["talk"] = json!(t);
    }
    d.call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await
}

/// Refused with `why`: no program was started, and the seat keeps the conversation `conv`.
async fn refused(
    (d, root): (&Daemon, &Path),
    r: &Reply,
    why: &str,
    seat: &str,
    conv: &Option<String>,
) {
    assert_eq!(r.code, 409, "reason: not_refused_{why} {}", r.body);
    assert_eq!(r.json["code"], "restart_refused", "{}", r.body);
    assert!(r.body.contains(why), "reason: not_said_{why} {}", r.body);
    let all = d.call("GET", "/api/v1/sessions", None, None).await;
    let runs = |s: &serde_json::Value| s["state"] == "running" || s["state"] == "pending";
    assert!(
        !all.json["sessions"].as_array().unwrap().iter().any(runs),
        "reason: started_all_the_same_{why}"
    );
    assert_eq!(&kept(root, seat), conv, "reason: refused_but_changed_{why}");
}

/// The conversation the seat keeps.
fn kept(root: &Path, seat: &str) -> Option<String> {
    let store = aib_store::Store::open(&data_path(root).join("aibd.sqlite")).unwrap();
    store.seat_meta(seat).unwrap().unwrap().resume_id
}

/// It was told its mode and persona, before `words` or beside them.
fn told(g: &Given, words: &str) {
    let rules = g.rules.as_deref().unwrap_or(&g.message);
    assert!(
        rules.contains("你這一席是【安全】模式"),
        "reason: mode {g:?}"
    );
    assert!(rules.contains(BODY.trim()), "reason: persona {g:?}");
    assert!(g.message.trim_end().ends_with(words), "{g:?}");
}

/// The word after `flag` at claude's last start.
fn last_flag(cwd: &Path, flag: &str) -> Option<String> {
    let log = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap();
    let l = log.lines().last().unwrap().split_once(' ').unwrap().1;
    let a: Vec<String> = serde_json::from_str(l).unwrap();
    a.iter().position(|w| w == flag).map(|i| a[i + 1].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn every_brand_begins_anew_and_goes_back_or_says_why_not() {
    let dir = tempfile::tempdir().unwrap();
    let user = home(dir.path());
    let root = dir.path();
    let mut d = Daemon::start_turn_brands(dir.path()).await;
    card(dir.path());
    let page = d.page(true).await;
    let with = (&d, page.as_str(), user.as_path());
    for b in ["codex", "grok", "copilot", "agy", "claude"] {
        if b == "copilot" && !cfg!(target_os = "macos") {
            continue;
        }
        stop_all(&d).await;
        let cwd = seat_dir(dir.path(), b);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        let (seat, _) = d.open_as(b, "safe", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        say(with, b, at, "one-first", 1).await;
        let first = kept(root, &seat);

        // 全新開: told everything again, in another conversation
        let r = again(&d, &page, &seat, Some("new"), &format!("{b}-new")).await;
        assert_eq!(r.code, 200, "reason: not_begun_anew_{b} {}", r.body);
        assert_eq!(r.json["kept"], true, "{}", r.body);
        let (got, _) = say(with, b, at, "two-second", 2).await;
        told(&got[1], "two-second");
        let second = kept(root, &seat);
        assert!(second.is_some() && second != first, "reason: the_same_{b}");

        // 接回舊席: only claude's is there to go back to
        if b != "claude" {
            let r = again(&d, &page, &seat, Some("back"), &format!("{b}-back")).await;
            refused((&d, root), &r, "brand_begins_anew", &seat, &second).await;
            // and the seat is not left unusable by it
            let r = again(&d, &page, &seat, None, &format!("{b}-plain")).await;
            assert_eq!(r.code, 200, "reason: stuck_after_a_refusal_{b} {}", r.body);
            let (got, _) = say(with, b, at, "three-third", 3).await;
            told(&got[2], "three-third");
            continue;
        }

        let first = first.unwrap();
        // the conversation is not on this machine any more: said, no other in its place
        let r = again(&d, &page, &seat, Some("back"), "gone").await;
        refused((&d, root), &r, "conversation_gone", &seat, &second).await;
        // which it was cannot be read: said, and not as if there had been none
        let rec = data_path(dir.path())
            .join("sessions")
            .join(format!("persona-of-{seat}.json"));
        let was = std::fs::read(&rec).unwrap();
        std::fs::write(&rec, "{").unwrap();
        let r = again(&d, &page, &seat, Some("back"), "unread").await;
        refused((&d, root), &r, "conversations_unreadable", &seat, &second).await;
        std::fs::remove_file(&rec).unwrap();
        let r = again(&d, &page, &seat, Some("back"), "none").await;
        refused(
            (&d, root),
            &r,
            "no_conversation_to_go_back_to",
            &seat,
            &second,
        )
        .await;
        std::fs::write(&rec, &was).unwrap();

        // it is there: gone on with, and back again to the one begun anew
        let talks = aib_seatopen::claude_project_dir(&user.join(".claude"), cwd.to_str().unwrap());
        std::fs::create_dir_all(&talks).unwrap();
        for conv in [&first, second.as_ref().unwrap()] {
            std::fs::write(talks.join(format!("{conv}.jsonl")), "{}\n").unwrap();
        }
        for (n, conv) in [&first, second.as_ref().unwrap()].into_iter().enumerate() {
            let r = again(&d, &page, &seat, Some("back"), &format!("back-{n}")).await;
            assert_eq!(r.code, 200, "reason: not_gone_back_{n} {}", r.body);
            say(with, b, at, &format!("back-{n}"), 3 + n).await;
            assert_eq!(last_flag(&cwd, "--resume").as_ref(), Some(conv));
            assert_eq!(kept(root, &seat).as_ref(), Some(conv));
        }

        // 全新開 twice with not a word said in between: what was talked about last is still the
        // one gone back to, and the list counts only what is there
        for n in 0..2 {
            let r = again(&d, &page, &seat, Some("new"), &format!("quiet-{n}")).await;
            assert_eq!(r.code, 200, "{}", r.body);
        }
        let l = d.call("GET", "/api/v1/seats", None, None).await;
        let rows = l.json["seats"].as_array().unwrap();
        let used = &rows.iter().find(|s| s["seat_id"] == seat).unwrap()["persona_used"];
        assert_eq!(used["can_go_back"], 2, "reason: quiet_ones_counted {used}");
        assert!(
            used["back_to"]["last_said"].is_string(),
            "reason: which_not_said {used}"
        );
        // not started (no persona to give it): refused, and the seat keeps the one it had
        let quiet = kept(root, &seat);
        let list = std::fs::read(root.join("cards.json")).unwrap();
        let own = data_path(root).join("sessions");
        let copy = aibd::personas::kept_text_path(&own, used["sha"].as_str().unwrap());
        let text = std::fs::read(&copy).unwrap();
        std::fs::write(root.join("cards.json"), "{").unwrap();
        std::fs::remove_file(&copy).unwrap();
        let r = again(&d, &page, &seat, Some("back"), "no-start").await;
        refused((&d, root), &r, "persona_missing", &seat, &quiet).await;
        std::fs::write(root.join("cards.json"), list).unwrap();
        std::fs::write(&copy, text).unwrap();

        let r = again(&d, &page, &seat, Some("back"), "past-quiet").await;
        assert_eq!(r.code, 200, "reason: a_quiet_one_in_the_way {}", r.body);
        assert_eq!(kept(root, &seat), second, "reason: another_one");
        say(with, b, at, "past-quiet", 5).await;
        assert_eq!(last_flag(&cwd, "--resume"), second);

        // a seat from before the conversations were remembered: 全新開, and back all the same
        std::fs::remove_file(&rec).unwrap();
        let r = again(&d, &page, &seat, Some("new"), "old-new").await;
        assert_eq!(r.code, 200, "{}", r.body);
        say(with, b, at, "old-new", 6).await;
        let r = again(&d, &page, &seat, Some("back"), "old-back").await;
        assert_eq!(r.code, 200, "reason: an_older_seat_cannot {}", r.body);
        say(with, b, at, "old-back", 7).await;
        assert_eq!(last_flag(&cwd, "--resume"), second);
        assert_eq!(given(b, &cwd, &user).0.len(), 7);
    }
    // to who reads the journal it is a restart, and says who asked
    let ev = d.call("GET", "/api/v1/events?cursor=0", None, None).await;
    let of = |e: &&serde_json::Value| e["payload"]["talk"] == "new";
    let evs = ev.json["events"].as_array().expect("reason: no_events");
    let anew: Vec<_> = evs.iter().filter(of).collect();
    assert!(!anew.is_empty(), "reason: not_in_the_journal");
    for e in anew {
        assert_eq!(e["type"], "seat.restarted", "{e}");
        assert_eq!(
            e["payload"]["by"]["page"], "built_in",
            "reason: by_whom {e}"
        );
    }
    d.shutdown().await;
}
