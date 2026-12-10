#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(target_os = "macos")]

//! A copilot, a grok and an agy safe seat answer after 重開, and after aibd itself stopped and
//! started: each is started with the words it was opened with (its safe flags, none of claude's),
//! and its text is given in the same form. What it said before stays readable. The stand-ins end
//! on a flag they do not know and on a conversation id that is taken, as the real ones do.
//! macOS only: a copilot seat is refused elsewhere.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// `(args, text)` of each turn the stand-in took in `cwd`, once there are `n`.
fn turns(cwd: &Path, n: usize, when: &str) -> Vec<(Vec<String>, String)> {
    let mut got = Vec::new();
    for _ in 0..150 {
        got = std::fs::read_to_string(cwd.join("fake-turns.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .map(|v| {
                let args = serde_json::from_value(v["args"].clone()).unwrap();
                (args, v["text"].as_str().unwrap().to_owned())
            })
            .collect();
        if got.len() >= n {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(got.len(), n, "reason: no_turn_{when} {}", cwd.display());
    got
}

/// The args with what is new at each start (grok's conversation and prompt file) named only;
/// and that conversation.
fn words(args: &[String]) -> (Vec<String>, Option<String>) {
    let (mut out, mut conv) = (args.to_vec(), None);
    for i in 1..out.len() {
        match out[i - 1].as_str() {
            "-s" => conv = Some(std::mem::replace(&mut out[i], "<id>".into())),
            "--prompt-file" => out[i] = "<file>".into(),
            _ => {}
        }
    }
    (out, conv)
}

/// Say `text` to the seat once it takes it: just after a start it is starting, and just after
/// aibd's own start not running yet (aibd picks its seats up in the background).
async fn say(d: &Daemon, page: &str, seat: &str, text: &str, when: &str) {
    let mut last = String::new();
    for _ in 0..200 {
        let r = d.act(Some(page), seat, text).await;
        if r.code == 200 {
            return;
        }
        let code = r.json["code"].as_str().unwrap_or_default();
        assert!(
            ["seat_starting", "seat_not_running"].contains(&code),
            "reason: not_taken_{when} {}",
            r.body
        );
        last = r.body;
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("reason: seat_not_started_{when} {last}");
}

/// The seat's sessions, oldest first; each must have answered once.
async fn answered(d: &Daemon, seat: &str, n: usize, when: &str) {
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    let all = r.json["sessions"].as_array().unwrap().clone();
    assert_eq!(all.len(), n, "reason: sessions_{when} {}", r.body);
    for s in &all {
        let at = format!("/api/v1/sessions/{}/output", s["id"].as_str().unwrap());
        let mut said = String::new();
        for _ in 0..100 {
            said = d.call("GET", &at, None, None).await.body;
            if said.contains("REPLY-OK") {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            said.contains("REPLY-OK"),
            "reason: answer_gone_{when} {said}"
        );
    }
}

/// The user's own copilot, signed in, and the pinned package in its cache; nothing of copilot's
/// in the environment.
fn home(root: &Path) {
    let user = root.join("user");
    std::fs::create_dir_all(user.join(".copilot")).unwrap();
    std::fs::write(
        user.join(".copilot").join("config.json"),
        r#"{"loggedInUsers":[{"host":"https://github.com","login":"octo-cat"}]}"#,
    )
    .unwrap();
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let pin = user
        .join("Library/Caches/copilot/pkg")
        .join(format!("darwin-{arch}"))
        .join(aib_seatopen::COPILOT_PINNED);
    std::fs::create_dir_all(pin).unwrap();
    let names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
    for k in names {
        if ["COPILOT_", "XDG_", "GH_", "GITHUB_"]
            .iter()
            .any(|p| k.starts_with(p))
        {
            std::env::remove_var(k);
        }
    }
    std::env::set_var("HOME", &user);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_of_each_turn_brand_answers_after_it_is_started_again() {
    let dir = tempfile::tempdir().unwrap();
    home(dir.path());
    let mut d = Daemon::start_turn_brands(dir.path()).await;
    let page = d.page(true).await;
    let mut seats = Vec::new();
    for b in ["copilot", "grok", "agy"] {
        let cwd = seat_dir(dir.path(), b);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        let (seat, session) = d.open_as(b, "safe", &cwd).await;
        say(&d, &page, &seat, "one @first", &format!("at_open_{b}")).await;
        turns(&cwd, 1, &format!("at_open_{b}"));
        answered(&d, &seat, 1, &format!("at_open_{b}")).await;

        let r = d
            .call("DELETE", &format!("/api/v1/sessions/{session}"), None, None)
            .await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
        let key = format!("again-{b}");
        let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key}).to_string();
        let r = d
            .call("POST", "/api/v1/act", Some(&page), Some(&body))
            .await;
        assert_eq!(r.code, 200, "reason: not_restarted_{b} {}", r.body);
        say(
            &d,
            &page,
            &seat,
            "two @second",
            &format!("after_restart_{b}"),
        )
        .await;
        turns(&cwd, 2, &format!("after_restart_{b}"));
        answered(&d, &seat, 2, &format!("after_restart_{b}")).await;
        seats.push((b, seat, cwd));
    }

    // aibd stops and starts again, as for an update: the seats are picked up by themselves
    d.shutdown().await;
    let mut d = Daemon::start_turn_brands(dir.path()).await;
    let page = d.page(true).await;
    for (b, seat, cwd) in &seats {
        say(
            &d,
            &page,
            seat,
            "three @third",
            &format!("after_aibd_starts_again_{b}"),
        )
        .await;
        let all = turns(cwd, 3, &format!("after_aibd_starts_again_{b}"));
        answered(&d, seat, 3, &format!("after_aibd_starts_again_{b}")).await;
        let (opened, _) = words(&all[0].0);
        for (args, _) in &all {
            assert_eq!(words(args).0, opened, "reason: words_changed_{b}");
        }
        let mut convs: Vec<_> = all.iter().filter_map(|t| words(&t.0).1).collect();
        convs.sort();
        convs.dedup();
        let want = if *b == "grok" { 3 } else { 0 };
        assert_eq!(convs.len(), want, "reason: conversations_{b}");
        for ((_, text), word) in all.iter().zip(["first", "second", "third"]) {
            let given = if *b == "copilot" {
                format!("@ {word}")
            } else {
                format!("@{word}")
            };
            assert!(text.contains(&given), "reason: text_form_{b} {text}");
        }
    }
    d.shutdown().await;
}
