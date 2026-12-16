#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 39ac5 12-16 (「接受了又死掉」): a seat started again from the page whose program ends at once
//! saying, on stderr, `Error: Session ID <id> is already in use.` reads `why: session_in_use`
//! on its session (live, in the seat's stored list, and after aibd starts again); a program that
//! ends the same way saying something else, saying that line on stdout, or saying it and ending
//! rc 0 reads `why: null`, as does a session stopped from the page.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

const IN_USE: &str = "Error: Session ID 0b1c2d3e-0000-4000-8000-000000000001 is already in use.";

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_whose_program_says_its_conversation_is_held_reads_why_session_in_use() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let w = seat_dir(dir.path(), "why-seat");
    let mut d = Daemon::start(dir.path()).await;
    let (seat, first) = d.open("safe", &w).await;
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{first}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let cred = d.page(true).await;

    let mut ended = Vec::new();
    // both sides of each part of the rule: the line itself, its stream, a failed end
    for (n, said, rc, want) in [
        (1, format!("stderr:{IN_USE}"), 1, json!("session_in_use")),
        (
            2,
            "stderr:Error: something else went wrong.".to_owned(),
            1,
            Value::Null,
        ),
        (3, format!("stdout:{IN_USE}"), 1, Value::Null),
        (4, format!("stderr0:{IN_USE}"), 0, Value::Null),
    ] {
        std::fs::write(w.join("fake-exit-1"), &said).unwrap();
        let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": format!("why-{n}")});
        let r = d
            .call("POST", "/api/v1/act", Some(&cred), Some(&body.to_string()))
            .await;
        assert_eq!(r.code, 200, "reason: not_restarted_{n} {}", r.body);
        let sid = r.json["session_id"].as_str().unwrap().to_owned();
        let live = gone(&d, &sid, n).await;
        // exited, or stop_unconfirmed where the tree cannot be shown gone (macOS's coalition)
        eprintln!("ROUND {n} state={} why={}", live["state"], live["why"]);
        assert_eq!(live["exit_code"], json!(rc), "reason: rc_{n} {live}");
        assert_eq!(
            live["ended_by"],
            json!("root_exit"),
            "reason: ended_by_{n} {live}"
        );
        assert_eq!(live["why"], want, "reason: live_why_{n} {live}");
        ended.push((sid, want));
    }

    let stored = |list: &Value, id: &str| -> Value {
        list["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("reason: not_stored {id} {list}"))
    };
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    assert_eq!(
        stored(&r.json, &first)["why"],
        Value::Null,
        "reason: stopped_has_why"
    );
    for (sid, want) in &ended {
        assert_eq!(
            &stored(&r.json, sid)["why"],
            want,
            "reason: stored_why {}",
            r.body
        );
    }

    // the stored rows say it after aibd starts again (from the end events: no new column)
    std::fs::remove_file(w.join("fake-exit-1")).unwrap();
    d.shutdown().await;
    let mut d = Daemon::start(dir.path()).await;
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    for (sid, want) in &ended {
        assert_eq!(
            &stored(&r.json, sid)["why"],
            want,
            "reason: restart_why {}",
            r.body
        );
    }
    d.shutdown().await;
}

/// The session once it is no longer running (it ends by itself at once).
async fn gone(d: &Daemon, sid: &str, n: usize) -> Value {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let r = d
            .call("GET", &format!("/api/v1/sessions/{sid}"), None, None)
            .await;
        if r.code == 200 && r.json["state"] != "running" && r.json["state"] != "pending" {
            return r.json;
        }
        assert!(
            std::time::Instant::now() < end,
            "reason: still_running_{n} {}",
            r.body
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
