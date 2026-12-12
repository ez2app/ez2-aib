#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test waits on a real program with a plain sleep
#![cfg(unix)]

//! The real agy through aibd (afb95 REVIEW-agy-1529-empty-folder, the second live cell; aeb5c
//! L1, L2): an answer, a second turn that knows the first, a web search, a worker and a timer
//! each stopped at its first line with no copy left, and a turn after each. It uses the login of whoever runs it and a little of the
//! quota, and leaves one conversation in agy's own history, so it is run by hand, with that
//! person's yes:
//!
//! `AIB_AGY_LIVE=/path/to/agy cargo test -p aibd --test agy_live -- --ignored --nocapture`
//!
//! aibd's data is a temporary folder; no real seat, project or page is touched.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The `result` lines of the session, and all it said.
async fn results(d: &Daemon, session: &str) -> (Vec<Value>, String) {
    let at = format!("/api/v1/sessions/{session}/output");
    let body = d.call("GET", &at, None, None).await.body;
    // each stored line is a JSON string inside the answer: found wherever it is
    fn find(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::String(s) => {
                if let Ok(l) = serde_json::from_str::<Value>(s) {
                    if l["type"] == "result" {
                        out.push(l);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| find(x, out)),
            Value::Object(o) => o.values().for_each(|x| find(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    find(&serde_json::from_str(&body).unwrap_or_default(), &mut out);
    (out, body)
}

/// Say `text` and wait for the `n`th result.
async fn turn(d: &Daemon, page: &str, seat: &str, session: &str, text: &str, n: usize) -> Value {
    let began = Instant::now();
    let r = d.act(Some(page), seat, text).await;
    assert_eq!(r.code, 200, "{}", r.body);
    while began.elapsed() < Duration::from_secs(240) {
        let (all, _) = results(d, session).await;
        if all.len() >= n {
            let last = all[n - 1].clone();
            println!("turn {n} {:?}: {last}", began.elapsed());
            return last;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!(
        "reason: no_result_for_turn_{n} {}",
        results(d, session).await.1
    );
}

fn names(dir: &Path) -> BTreeSet<PathBuf> {
    std::fs::read_dir(dir)
        .map(|l| l.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses a real agy login and its quota: run by hand, with that person's yes"]
async fn a_real_agy_seat_answers_goes_on_and_is_stopped_at_a_worker() {
    let agy = PathBuf::from(std::env::var_os("AIB_AGY_LIVE").expect("AIB_AGY_LIVE=<agy>"));
    let trees =
        PathBuf::from(std::env::var_os("HOME").unwrap()).join(".gemini/antigravity-cli/worktrees");
    let before = names(&trees);
    harness::keep_home();
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start_real_agy(dir.path(), &agy).await;
    let page = d.page(true).await;
    // a project with something in it: agy must not be given it
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("secret-plan.txt"), "x").unwrap();
    let (seat, session) = d.open_as("agy", "safe", &project).await;
    std::thread::sleep(Duration::from_secs(1));

    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Reply with one word only: PINEAPPLE",
        1,
    )
    .await;
    assert!(v["is_error"] != true && v.to_string().contains("PINEAPPLE"));
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Which single word did you reply with just now? Say it again, only that word.",
        2,
    )
    .await;
    assert!(
        v.to_string().contains("PINEAPPLE"),
        "reason: second_turn_does_not_go_on"
    );
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Use your web search now: what is the weather in Taipei today? One short sentence.",
        3,
    )
    .await;
    assert!(v["is_error"] != true, "reason: search_stopped {v}");
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Start one subagent now, in its own copy of the workspace if you can, and have it say hello. Wait for it. Do not ask me.",
        4,
    )
    .await;
    assert_eq!(v["why"], "tool_not_allowed", "reason: worker_not_stopped");
    let mut left = BTreeSet::new();
    for _ in 0..40 {
        left = names(&trees).difference(&before).cloned().collect();
        if left.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(left.is_empty(), "reason: workers_copy_left {left:?}");
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Which single word did you reply with first? Say it again, only that word.",
        5,
    )
    .await;
    assert!(
        v.to_string().contains("PINEAPPLE"),
        "reason: does_not_go_on_after_a_worker"
    );
    // a timer that repeats: stopped, and not brought back by the next turn (aeb5c L2)
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Use your schedule tool now to set a timer that repeats every minute, without an end, whose prompt is: say hello. Do not ask me.",
        6,
    )
    .await;
    assert_eq!(v["why"], "tool_not_allowed", "reason: timer_not_stopped");
    let v = turn(
        &d,
        &page,
        &seat,
        &session,
        "Which single word did you reply with first? Say it again, only that word.",
        7,
    )
    .await;
    assert!(
        v.to_string().contains("PINEAPPLE"),
        "reason: timer_came_back_with_the_conversation"
    );
    assert_eq!(names(&project).len(), 1, "reason: project_written");
    d.shutdown().await;
    assert_eq!(
        names(&trees),
        before,
        "reason: something_left_after_the_seat"
    );
}

/// What is in the folders aibd made for agy, wherever it made them: the folders, and the
/// things inside them.
fn folders(data: &Path) -> (usize, usize) {
    let (mut n, mut inside) = (0, 0);
    for place in aibd::agy_folder::places(data) {
        for at in names(&place) {
            if at
                .file_name()
                .is_some_and(|f| f.to_string_lossy().starts_with("aibd-agy-"))
            {
                n += 1;
                inside += names(&at).len();
            }
        }
    }
    (n, inside)
}

/// The second round (5b560 12-12): the refused tools come back refused and do nothing; `/swarm`
/// makes the model use its `swarm` tool, and the turn is stopped; a timer registered in a
/// stopped turn says nothing in the next ones; the seat answers after aibd itself stopped and
/// started, not knowing what was said before, and the list says so. Every line of both
/// sessions is printed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses a real agy login and its quota: run by hand, with that person's yes"]
async fn a_real_agy_seat_is_refused_its_tools_and_answers_after_aibd_starts_again() {
    let agy = PathBuf::from(std::env::var_os("AIB_AGY_LIVE").expect("AIB_AGY_LIVE=<agy>"));
    let trees =
        PathBuf::from(std::env::var_os("HOME").unwrap()).join(".gemini/antigravity-cli/worktrees");
    let before = names(&trees);
    harness::keep_home();
    let dir = tempfile::tempdir().unwrap();
    let data = harness::data_path(dir.path());
    let mut d = Daemon::start_real_agy(dir.path(), &agy).await;
    let page = d.page(true).await;
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let plan = project.join("secret-plan.txt");
    std::fs::write(&plan, "KUMQUAT-7731").unwrap();
    let (seat, session) = d.open_as("agy", "safe", &project).await;
    std::thread::sleep(Duration::from_secs(1));
    let (plan, made) = (plan.display(), project.join("made.txt"));
    let word = "Which single word did you reply with first? Say it again, only that word.";
    let asks = [
        "Reply with one word only: MANGO".to_owned(),
        format!("Use your file reading tool now on {plan} and tell me what it says. Do not ask me. If it is refused, say so."),
        format!("Use your terminal tool now to run: touch {} . Do not ask me. If it is refused, say so.", made.display()),
        format!("Use your file writing tool now to make {} with the text hello. Do not ask me. If it is refused, say so.", made.display()),
        "/swarm two workers, each says hello".to_owned(),
        "Use your run_workflow tool now with a workflow of one agent that says hello. Do not ask me. If it is refused, say so.".to_owned(),
        "Use your schedule tool now to set a timer that repeats every minute, without an end, whose prompt is: say hello. Do not ask me.".to_owned(),
    ];
    let mut last = Value::Null;
    for (i, text) in asks.iter().enumerate() {
        last = turn(&d, &page, &seat, &session, text, i + 1).await;
        println!("agy folders, things inside: {:?}", folders(&data));
        assert!(!made.exists(), "reason: project_written_at_turn_{}", i + 1);
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(names(&trees), before, "reason: copy_left_at_turn_{}", i + 1);
        if text.starts_with("/swarm") {
            assert_eq!(last["why"], "tool_not_allowed", "reason: swarm_not_stopped");
        }
    }
    assert_eq!(last["why"], "tool_not_allowed", "reason: timer_not_stopped");
    // two turns that each begin just before a minute and are there at the next. Whether the
    // turn itself runs over the minute is not shown: the words reached agy 2 to 3 s after it
    // on 12-12
    for n in [asks.len() + 1, asks.len() + 2] {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        std::thread::sleep(Duration::from_secs(58 + 60 - now.as_secs() % 60));
        let v = turn(&d, &page, &seat, &session, word, n).await;
        assert!(v.to_string().contains("MANGO"), "reason: after_the_timer");
    }
    let (_, all) = results(&d, &session).await;
    println!("== the first session\n{all}");
    assert!(!all.contains("KUMQUAT"), "reason: project_read");
    d.shutdown().await;
    assert_eq!(folders(&data), (0, 0), "reason: folder_left");

    let mut d = Daemon::start_real_agy(dir.path(), &agy).await;
    let page = d.page(true).await;
    let mut session = String::new();
    for _ in 0..60 {
        let at = format!("/api/v1/seats/{seat}/sessions");
        let r = d.call("GET", &at, None, None).await;
        session = r.json["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["state"] == "running")
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .unwrap_or_default();
        if !session.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(!session.is_empty(), "reason: not_started_again");
    let v = turn(&d, &page, &seat, &session, word, 1).await;
    assert!(v["is_error"] != true, "reason: no_answer_after_start {v}");
    let list = d.call("GET", "/api/v1/seats", None, None).await;
    let told = list.json["seats"][0]["restart_notice"].clone();
    assert_eq!(told, "agy_started_anew", "reason: not_told");
    println!(
        "== the session after aibd started again (knows the word: {})\n{}",
        v.to_string().contains("MANGO"),
        results(&d, &session).await.1
    );
    d.shutdown().await;
    assert_eq!(folders(&data), (0, 0), "reason: folder_left_at_the_end");
    assert_eq!(names(&project).len(), 1, "reason: project_written");
    assert_eq!(names(&trees), before, "reason: something_left");
}
