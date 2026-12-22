#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! What each brand's program is really given, from the open to the person's words and again after
//! 重開: aibd's rules (what the seat may do), then the persona card, each time a conversation
//! begins, and once. End to end on the fake provider, which writes down what it was given: no
//! account and no usage. Every brand is looked at before the test fails, so the failure names
//! each brand that is wrong.
//!
//! PENDING SECURITY REVIEW (R17): the card's text goes to three more brands (crate::seat_pack).
//! A copilot seat is refused off macOS, so it is looked at there only.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/brand_words.rs"]
mod words;
use harness::{seat_dir, Daemon};
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use words::{card, home, say, stop_all, Given, BODY};

/// What is wrong with the first message of a conversation, by name; `words` is what was typed.
fn wrong(g: &Given, words: &str) -> Vec<&'static str> {
    wrong_in("安全", g, words)
}

/// The same for a seat in the mode a page calls `name`.
fn wrong_in(name: &str, g: &Given, words: &str) -> Vec<&'static str> {
    let mut bad = Vec::new();
    // a brand with no place for rules has them in front of the words, in the message
    let rules = g.rules.as_deref().unwrap_or(&g.message);
    let mode = rules.find(&format!("你這一席是【{name}】模式"));
    let body = rules.find(BODY.trim());
    if mode.is_none() {
        bad.push("mode_not_told");
    }
    if rules.matches("你這一席是【").count() > 1 {
        bad.push("another_mode_told");
    }
    if !rules.contains("前面的贏後面的") {
        bad.push("order_not_told");
    }
    if body.is_none() {
        bad.push("persona_not_given");
    }
    if matches!((mode, body), (Some(m), Some(b)) if m > b) {
        bad.push("persona_before_mode");
    }
    if rules.contains("model: auto") || rules.contains("tools: []") {
        bad.push("attributes_given");
    }
    if rules.matches(BODY.trim()).count() > 1 {
        bad.push("persona_given_twice");
    }
    if !g.message.trim_end().ends_with(words) {
        bad.push("words_not_last");
    }
    if g.rules.is_some() && g.message.contains("你是「網站企劃」") {
        bad.push("persona_in_the_message_too");
    }
    bad
}

/// What aibd put its marks around in a message, marks and all.
fn g_marks(g: &Given) -> String {
    let from = g.message.split("【AIB").nth(1);
    from.unwrap_or_default().chars().take(16).collect()
}

/// The seat stopped and started again in `mode` (written as another permission would write it:
/// which switches are allowed is tests/perm_switch.rs's).
async fn again_in(d: &Daemon, page: &str, root: &Path, seat: &str, mode: &str, key: &str) {
    stop_all(d).await;
    let db = rusqlite::Connection::open(harness::data_path(root).join("aibd.sqlite")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    let set = "UPDATE seat_meta SET mode = ?1 WHERE seat_id = ?2";
    assert_eq!(db.execute(set, [mode, seat]).unwrap(), 1);
    let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    let r = d
        .call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_restarted {}", r.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_brand_is_given_its_mode_and_persona_when_a_conversation_begins() {
    let dir = tempfile::tempdir().unwrap();
    let user = home(dir.path());
    let mut d = Daemon::start_turn_brands(dir.path()).await;
    card(dir.path());
    let page = d.page(true).await;
    let with = (&d, page.as_str(), user.as_path());
    let mut bad: Vec<String> = Vec::new();
    for b in ["claude", "codex", "grok", "copilot", "agy"] {
        if b == "copilot" && !cfg!(target_os = "macos") {
            continue;
        }
        let cwd = seat_dir(dir.path(), b);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        // what the page is told before it opens: never 「已套用」 of a brand that has it later
        let body = json!({"persona_uid": "un0eba", "provider": b, "mode": "safe",
            "cwd": cwd.to_str().unwrap(), "dry_run": true});
        let r = d
            .call("POST", "/api/v1/seats/open", None, Some(&body.to_string()))
            .await;
        let (applied, by) = match b {
            "claude" => (true, "system_prompt"),
            "codex" => (true, "developer_instructions"),
            _ => (false, "first_message"),
        };
        let told = &r.json["plan"]["persona"];
        if told["applied"] != applied || told["by"] != by {
            bad.push(format!("{b}/plan: wrongly_told {told}"));
        }
        let none = body.to_string().replace("un0eba", "un0ebb");
        let r = d
            .call("POST", "/api/v1/seats/open", None, Some(&none))
            .await;
        let told = &r.json["plan"]["persona"];
        if told["applied"] != false || !told["by"].is_null() {
            bad.push(format!("{b}/plan: told_of_no_words {told}"));
        }
        let (seat, session) = d.open_as(b, "safe", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        let mut find = |when: &str, what: Vec<&'static str>| {
            bad.extend(what.iter().map(|w| format!("{b}/{when}: {w}")));
        };

        let (got, _) = say(with, b, at, "one-first", 1).await;
        find("open", wrong(&got[0], "one-first"));

        let (got, _) = say(with, b, at, "two-second", 2).await;
        if got[1].message.contains("你是「網站企劃」") {
            find("second", vec!["persona_given_again"]);
        }

        // 重開 is every later start's way (rejoin_with): another account, model or brand, 清對話,
        // aibd's own start
        let r = d
            .call("DELETE", &format!("/api/v1/sessions/{session}"), None, None)
            .await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
        let body =
            json!({"type": "seat_restart", "seat_id": seat, "idem_key": format!("again-{b}")});
        let r = d
            .call("POST", "/api/v1/act", Some(&page), Some(&body.to_string()))
            .await;
        assert_eq!(r.code, 200, "reason: not_restarted_{b} {}", r.body);
        let (got, args) = say(with, b, at, "three-third", 3).await;
        find("restart", wrong(&got[2], "three-third"));
        // the same words both times: one place makes them
        // (but for the marks around them, new each time)
        let rules = |g: &Given, w: &str| match &g.rules {
            Some(r) => r.clone(),
            None => {
                let code = g
                    .message
                    .split_once("【AIB 開席說明 ")
                    .and_then(|(_, r)| r.get(..6));
                g.message.replace(w, "").replace(code.unwrap_or("?"), "")
            }
        };
        if g_marks(&got[0]) == g_marks(&got[2]) && b != "claude" && b != "codex" {
            find("restart", vec!["the_same_marks"]);
        }
        if rules(&got[0], "one-first") != rules(&got[2], "three-third") {
            find("restart", vec!["not_what_the_open_gave"]);
        }
        // `ps` shows arguments to everyone on the machine
        if args.contains("網站企劃") || args.contains("價格不自己編") {
            find("args", vec!["persona_in_an_argument"]);
        }
    }
    // the rules said are the mode's the seat has now, at its open and after each switch. Work
    // seats of the three brands with a first message start a Mac's sandbox: looked at in
    // crate::seat_pack only
    for b in ["claude", "codex"] {
        if !aib_seatopen::pipe_modes(b).contains(&"work") {
            continue;
        }
        stop_all(&d).await;
        let cwd = harness::work_dir(dir.path(), &format!("mode-{b}"));
        let (seat, _) = d.open_as(b, "work", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        for (n, (mode, name)) in [("work", "工作"), ("safe", "安全"), ("work", "工作")]
            .into_iter()
            .enumerate()
        {
            if n > 0 {
                again_in(&d, &page, dir.path(), &seat, mode, &format!("mode-{b}-{n}")).await;
            }
            let words = format!("words-{n}");
            let (got, _) = say(with, b, at, &words, n + 1).await;
            let what = wrong_in(name, &got[n], &words);
            bad.extend(what.iter().map(|w| format!("{b}/start {n} in {mode}: {w}")));
        }
    }
    d.shutdown().await;
    assert!(bad.is_empty(), "reason: first_words\n{}", bad.join("\n"));
}
