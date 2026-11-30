#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 3e53b 11-29 (PREREAD-next-host-auto-waits L1): aibd stops on purpose and starts again on the
//! same data with a host seat that was running. The safe seat beside it is picked up again; the
//! host seat is not — `seat.rejoin_skipped` says `host_seat_waits_for_owner`, and no process of
//! it is started. The owner's fingerprint opened it with its hosts; a start of aibd is not the
//! owner.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon};
use std::path::Path;
use std::time::{Duration, Instant};

/// How many times a provider was started in `cwd` (the fake writes one line each start).
fn starts_in(cwd: &Path) -> usize {
    std::fs::read_to_string(cwd.join("fake-provider-args.log"))
        .unwrap_or_default()
        .lines()
        .count()
}

/// The seat's folder as aibd wrote it, with its conversation kept where claude keeps them (the
/// fake provider keeps none): a rejoin of this seat would find it and resume. aibd is stopped.
fn keep_conversation(data: &Path, claude: &Path, seat: &str) -> std::path::PathBuf {
    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();
    let meta = store.seat_meta(seat).unwrap().unwrap();
    let conv = meta
        .resume_id
        .unwrap_or_else(|| panic!("reason: no_conversation_id_kept {seat}"));
    let kept = aibd::revive::claude_dir_for(claude, &meta.cwd);
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join(format!("{conv}.jsonl")), "{}\n").unwrap();
    std::path::PathBuf::from(meta.cwd)
}

/// Every event so far, page after page (a seat's lines are events too).
async fn all_events(d: &Daemon) -> Vec<serde_json::Value> {
    let (mut all, mut cursor) = (Vec::new(), 0i64);
    loop {
        let r = d
            .call(
                "GET",
                &format!("/api/v1/events?limit=500&cursor={cursor}"),
                None,
                None,
            )
            .await;
        assert_eq!(r.code, 200, "{}", r.body);
        let page = r.json["events"].as_array().cloned().unwrap_or_default();
        let Some(last) = page.last().and_then(|e| e["global_seq"].as_i64()) else {
            return all;
        };
        all.extend(page);
        cursor = last;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_seat_stays_stopped_when_aibd_starts_again() {
    let n = host_seat::owner_says_yes();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let data = dir.path().join("data");
    let mut d = Daemon::start(dir.path()).await;
    host_seat::managed_host(&data, "mh_t1");
    let page = d.page(true).await;
    let h = host_seat::open_host(&d, &page, &n, "mh_t1").await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    // the host seat runs before the stop: only a seat that ran is looked at when aibd starts
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let r = d
            .call("GET", &format!("/api/v1/seats/{h}/sessions"), None, None)
            .await;
        let list = r.json["sessions"].as_array().cloned().unwrap_or_default();
        if list.iter().any(|s| s["state"] == "running") {
            break;
        }
        assert!(
            Instant::now() < end,
            "reason: host_seat_never_ran {}",
            r.body
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    d.shutdown().await;
    let host_cwd = keep_conversation(&data, &claude, &h);
    keep_conversation(&data, &claude, &a);
    let before = starts_in(&host_cwd);

    let mut d = Daemon::start(dir.path()).await;
    // the start-up pass says what it did with the host seat: skipped, or picked up
    let end = Instant::now() + Duration::from_secs(20);
    let said = loop {
        let evs = all_events(&d).await;
        let of_host = evs.iter().find(|e| {
            (e["type"] == "seat.rejoin_skipped" || e["type"] == "seat.rejoined")
                && e.to_string().contains(h.as_str())
        });
        if let Some(e) = of_host {
            break e.clone();
        }
        assert!(
            Instant::now() < end,
            "reason: start_up_said_nothing_of_the_host_seat ({} events read)",
            evs.len()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        said["type"], "seat.rejoin_skipped",
        "reason: host_seat_picked_up_by_itself {said}"
    );
    assert!(
        said.to_string().contains("host_seat_waits_for_owner"),
        "reason: host_seat_skipped_for_another_reason {said}"
    );
    // the safe seat beside it comes back: the pass ran, and it is the host seat alone that waits
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let r = d
            .call("GET", &format!("/api/v1/seats/{a}/sessions"), None, None)
            .await;
        let list = r.json["sessions"].as_array().cloned().unwrap_or_default();
        if list.iter().any(|s| s["state"] == "running") {
            break;
        }
        assert!(
            Instant::now() < end,
            "reason: safe_seat_not_picked_up {}",
            r.body
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // nothing of the host seat runs, and its provider was not started again
    let r = d
        .call("GET", &format!("/api/v1/seats/{h}/sessions"), None, None)
        .await;
    let list = r.json["sessions"].as_array().cloned().unwrap_or_default();
    assert!(
        list.iter()
            .all(|s| s["state"] != "running" && s["state"] != "pending"),
        "reason: host_seat_runs_after_the_start {}",
        r.body
    );
    assert_eq!(
        starts_in(&host_cwd),
        before,
        "reason: host_seat_provider_started_again"
    );
    d.shutdown().await;
}
