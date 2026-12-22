#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! Andy 12-22: a codex seat whose account is used up goes on by itself on the next account, end
//! to end on the fake `codex app-server`: the failed turn is heard, the move is shown and counted
//! down first (a codex conversation does not go along), then the seat runs on the other account.
//! Its own binary: it sets this process's AIB home with the account-relay plugin on. The clocks
//! are aibd's own (30 s each), so it takes up to two minutes.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{read_log, seat_dir, Daemon};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const NEXT: &str = "codex:a1";
/// In the line that tells a codex seat it runs on another account now.
const TOLD: &str = "這一席已換到另一個帳號";

/// How many threads codex was asked to start in `cwd` (one for each start of the seat).
fn threads(cwd: &std::path::Path) -> usize {
    read_log(cwd)
        .iter()
        .filter_map(|(_, l)| serde_json::from_slice::<Value>(l).ok())
        .filter(|v| v["method"] == "thread/start")
        .count()
}

/// The person's stop of `seat` once it was started again in `cwd`, while it is waited for (its
/// codex takes 25 s there): it is not told, and stays stopped. Either seat may be moved first,
/// and the other one waits for that. Whether it was started, and so stopped now.
async fn stopped_by_its_person(d: &Daemon, cred: &str, seat: &str, cwd: &std::path::Path) -> bool {
    if threads(cwd) < 2 {
        return false;
    }
    let path = format!("/api/v1/seats/{seat}/sessions");
    let r = d.call("GET", &path, None, None).await;
    let live = r.json["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["state"] == "running")
        .and_then(|s| s["id"].as_str())
        .unwrap_or_else(|| panic!("no session: {}", r.body))
        .to_owned();
    let ask = json!({"type": "session_stop", "session_id": live}).to_string();
    let r = d.call("POST", "/api/v1/act", Some(cred), Some(&ask)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    true
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_seat_goes_on_when_its_account_is_used_up() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let home = dir.path().join("aib-home");
    let accounts = home.join("state").join("accounts");
    let next = accounts.join(NEXT.replace(':', "-"));
    std::fs::create_dir_all(&next).unwrap();
    std::fs::write(next.join("auth.json"), "{}").unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "account-relay", true).unwrap();
    let book = json!({"accounts": [{"id": NEXT, "family": "codex", "label": "B", "method": "oauth",
            "key_last4": null, "added_at": 1_797_253_740}],
        "order": {"codex": ["codex:first", NEXT]}, "seats": {}});
    let file = accounts.join("book.json");
    std::fs::write(&file, book.to_string()).unwrap();
    let on = |seat: &str| {
        let b: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        b["seats"][seat].as_str().map(str::to_owned)
    };

    let mut d = Daemon::start(dir.path()).await;
    let cwd = seat_dir(dir.path(), "cx");
    std::fs::write(cwd.join("codex-slow-start"), "700").unwrap();
    let (seat, _) = d.open_as("codex", "safe", &cwd).await;
    let slow = seat_dir(dir.path(), "cx-slow");
    let (stopped, _) = d.open_as("codex", "safe", &slow).await;
    let cred = d.page(true).await;
    for one in [&seat, &stopped] {
        for _ in 0..100 {
            let r = d.act(Some(&cred), one, "used up").await;
            if r.code == 200 {
                break;
            }
            assert_eq!(r.json["code"], "seat_starting", "{}", r.body);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    std::fs::write(slow.join("codex-slow-start"), "25000").unwrap();

    let end = Instant::now() + Duration::from_secs(170);
    let mut shown = false;
    let mut gone = false;
    while on(&seat).as_deref() != Some(NEXT) || threads(&cwd) < 2 {
        let ask = json!({"type": "acct_list"}).to_string();
        let r = d.call("POST", "/api/v1/act", Some(&cred), Some(&ask)).await;
        let card = &r.json["relay_countdown"][&seat];
        shown |= card["to"] == "B";
        // nothing is moved before its countdown was shown
        assert!(
            shown || on(&seat).is_none(),
            "reason: moved_with_no_warning {}",
            r.body
        );
        assert!(
            Instant::now() < end,
            "reason: codex_seat_waits_in_vain {}",
            r.body
        );
        gone = gone || stopped_by_its_person(&d, &cred, &stopped, &slow).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert!(shown, "reason: moved_with_no_warning");

    // codex is slow to start here, as the real one is: what tells it to go on is typed once its
    // thread is there, one time
    let told = |cwd: &std::path::Path| {
        read_log(cwd)
            .iter()
            .filter_map(|(_, l)| serde_json::from_slice::<Value>(l).ok())
            .filter(|v| v["method"] == "turn/start")
            .filter(|v| v["params"]["input"].to_string().contains(TOLD))
            .count()
    };
    let end = Instant::now() + Duration::from_secs(20);
    while told(&cwd) == 0 && Instant::now() < end {
        gone = gone || stopped_by_its_person(&d, &cred, &stopped, &slow).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(told(&cwd), 1, "reason: not_told_to_go_on");

    let end = Instant::now() + Duration::from_secs(60);
    while !gone {
        assert!(Instant::now() < end, "reason: second_seat_waits_in_vain");
        gone = stopped_by_its_person(&d, &cred, &stopped, &slow).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(told(&slow), 0, "reason: told_after_its_person_stopped_it");
    assert_eq!(threads(&slow), 2, "reason: started_again");
    d.shutdown().await;
}
