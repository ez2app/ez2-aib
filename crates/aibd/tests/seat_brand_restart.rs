#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(target_os = "macos")]

//! A copilot, a grok and an agy safe seat answer after 重開, and after aibd itself stopped and
//! started: each is started with the words it was opened with (its safe flags, none of claude's),
//! and its text is given in the same form. What it said before stays readable. The stand-ins end
//! on a flag they do not know and on a conversation id that is taken, as the real ones do.
//! The agy seat's turns run in empty folders of aibd's, not in the seat's; one that calls a
//! worker is stopped there and the worker's copy of the folder goes.
//! macOS only: a copilot seat is refused elsewhere.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// Where the stand-in for a seat with `cwd` writes its turns: in that folder, but agy's in its
/// HOME (it is not given that folder).
fn log_of(cwd: &Path) -> std::path::PathBuf {
    if cwd.ends_with("agy") {
        cwd.with_file_name("user").join("fake-agy-turns.log")
    } else {
        cwd.join("fake-turns.log")
    }
}

/// `(args, text)` of each turn the stand-in took in `cwd`, once there are `n`.
fn turns(cwd: &Path, n: usize, when: &str) -> Vec<(Vec<String>, String)> {
    let mut got = Vec::new();
    for _ in 0..150 {
        got = std::fs::read_to_string(log_of(cwd))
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

/// What the seat list says of `seat` in `restart_notice`.
async fn notice(d: &Daemon, seat: &str) -> Value {
    let r = d.call("GET", "/api/v1/seats", None, None).await;
    r.json["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["seat_id"] == seat)
        .unwrap()["restart_notice"]
        .clone()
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
        assert_eq!(
            notice(&d, &seat).await,
            Value::Null,
            "reason: told_at_open_{b}"
        );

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
        // an agy seat does not know the first two: the page is told, and of no other brand
        let want = if *b == "agy" {
            json!("agy_started_anew")
        } else {
            Value::Null
        };
        assert_eq!(
            notice(&d, seat).await,
            want,
            "reason: not_told_it_starts_anew_{b}"
        );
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
    let (_, seat, cwd) = &seats[2];
    let log = std::fs::read_to_string(log_of(cwd)).unwrap();
    let mut folders = std::collections::BTreeSet::new();
    for v in log
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
    {
        let at = v["cwd"].as_str().unwrap();
        assert!(
            at.contains("/aibd-agy-") && !Path::new(at).starts_with(cwd),
            "reason: agy_ran_in_the_project {at}"
        );
        assert_eq!(v["inside"], 0, "reason: agy_folder_not_empty");
        folders.insert(at.to_owned());
    }
    assert_eq!(folders.len(), 3, "one for each start of the seat");

    // a second turn of the same start goes on with agy's conversation (refused until 12-12)
    say(&d, &page, seat, "four @again", "at_second_turn").await;
    let all = turns(cwd, 4, "at_second_turn");
    assert!(
        all[3].0.iter().any(|w| w.starts_with("--conversation=")),
        "reason: second_turn_starts_anew {:?}",
        all[3].0
    );

    // a worker: the turn's program is stopped there, its copy of the folder goes, the page is told
    say(&d, &page, seat, "five @worker", "at_worker").await;
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    let ids: Vec<String> = r.json["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect();
    turns(cwd, 5, "at_worker");
    let trees = cwd
        .with_file_name("user")
        .join(".gemini/antigravity-cli/worktrees");
    let (mut told, mut left) = (false, true);
    for _ in 0..200 {
        told = false;
        for id in &ids {
            let at = format!("/api/v1/sessions/{id}/output");
            let said = d.call("GET", &at, None, None).await.body;
            told |= said.contains("tool_not_allowed");
        }
        // not made yet counts as left: the turn has only just begun
        left = std::fs::read_dir(&trees).map_or(true, |mut l| l.next().is_some());
        if told && !left {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(told, "reason: worker_turn_not_stopped");
    assert!(!left, "reason: workers_copy_left");
    let log = std::fs::read_to_string(log_of(cwd)).unwrap();
    let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let pid = last["pid"].to_string();
    let seen = std::process::Command::new("/bin/ps")
        .args(["-p", &pid])
        .output()
        .unwrap();
    assert!(!seen.status.success(), "reason: worker_turn_still_runs");
    d.shutdown().await;
    for at in folders {
        assert!(!Path::new(&at).exists(), "reason: agy_folder_left {at}");
    }
}
