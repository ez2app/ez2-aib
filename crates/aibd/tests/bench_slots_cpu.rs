#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 9ad07 q_050890eb condition c: the before / after numbers of the slots list's CPU work
//! (q_00d1ec79: the owner's aibd re-read a pending folder of ~65k files and the message
//! library on every list). 100 GET /api/v1/slots with a 1.x cabin set (the ledger cards read
//! pending), BENCH_FILES files in pending (65 000 by default; 1 in 20 a REVIEW-, 1 in 20 a
//! HANDOFF-), 5 000 waiting letters to one seat and 2 000 open 1.x letters; this process's CPU
//! seconds (user + system, the daemon runs in it) and the wall time. Not a check, a measure:
//! ignored; run by hand on a test host with
//! `cargo test -p aibd --locked --test bench_slots_cpu -- --ignored --nocapture`.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

fn cpu_s() -> f64 {
    use nix::sys::resource::{getrusage, UsageWho};
    let u = getrusage(UsageWho::RUSAGE_SELF).unwrap();
    let s = |t: nix::sys::time::TimeVal| t.tv_sec() as f64 + t.tv_usec() as f64 / 1e6;
    s(u.user_time()) + s(u.system_time())
}

fn row(n: i64, to: &str, item: serde_json::Value, idem: Option<String>) -> aib_store::MessageRow {
    aib_store::MessageRow {
        message_id: format!("m_{n:06}"),
        thread_id: String::new(),
        from_key: "seat:z".into(),
        to_key: to.into(),
        created: "2026-12-18T01:00:00Z".into(),
        created_unix: n,
        updated: String::new(),
        rev: 1,
        item: item.as_object().unwrap().clone(),
        body: Some("x".into()),
        body_sha256: String::new(),
        len: 1,
        idem_owner: idem.as_ref().map(|_| aibd::import::OWNER.to_owned()),
        idem_key: idem,
        journaled: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure, run by hand on a test host"]
async fn bench_100_slots_calls_with_a_big_pending_folder() {
    let files: usize = std::env::var("BENCH_FILES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(65_000);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pending = root.join("pending");
    std::fs::create_dir_all(&pending).unwrap();
    for i in 0..files {
        let name = match i % 20 {
            0 => format!("REVIEW-s{i}-7b81e-5d33a-{i:x}.md"),
            1 => format!("HANDOFF-s{i}-7b81e-1218.md"),
            _ => format!("RECEIPT-{i}-7b81e.out"),
        };
        std::fs::write(pending.join(name), b"").unwrap();
    }
    std::env::set_var("AIBD_PLAN_PENDING", &pending);
    // the 1.x cabin with one live seat, so the ledger cards are read
    let state = root.join("home1").join("state");
    std::fs::create_dir_all(state.join("dm-queue")).unwrap();
    let seats = root
        .join("home1")
        .join("instances")
        .join("c1")
        .join("seats");
    std::fs::create_dir_all(&seats).unwrap();
    std::fs::write(
        seats.join("s.json"),
        json!({"session_uuid": "00000000-0000-0000-0000-0000007b81e"}).to_string(),
    )
    .unwrap();
    let data = root.join("Application Support").join("aibd");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("bridge.json"),
        json!({"legacy_cabin": "c1", "import_state": state}).to_string(),
    )
    .unwrap();
    let mut d = Daemon::start(root).await;
    let (a, _) = d.open("safe", &seat_dir(root, "a")).await;
    let db = aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap();
    for n in 0..5_000 {
        db.insert(row(
            n,
            &format!("seat:{a}"),
            json!({"status": "queued"}),
            None,
        ))
        .unwrap();
    }
    for n in 5_000..7_000 {
        let item = json!({"status": "delivered", "dm_status": "delivered",
            "source": {"to": "7b81e"}});
        db.insert(row(n, "seat:z", item, Some(format!("dm:q_{n}"))))
            .unwrap();
    }
    let cred = d.page(true).await;
    let r = d.call("GET", "/api/v1/slots", Some(&cred), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    // BENCH_CALLS: more calls for a profiler to sample (100 by default, the number in the table)
    let calls: usize = std::env::var("BENCH_CALLS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    println!("BENCH-START calls={calls}");
    let (c0, w0) = (cpu_s(), std::time::Instant::now());
    for _ in 0..calls {
        let r = d.call("GET", "/api/v1/slots", Some(&cred), None).await;
        assert_eq!(r.code, 200, "{}", r.body);
    }
    let (cpu, wall) = (cpu_s() - c0, w0.elapsed().as_secs_f64());
    println!("BENCH slots_calls={calls} pending_files={files} cpu_s={cpu:.3} wall_s={wall:.3}");
    d.shutdown().await;
}
