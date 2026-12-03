#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! DESIGN-bridge-sender-tier-6770f-1203 (試點 f163c 12-03 17:22: a 1.x seat's letter to a code
//! moved into a dgrs web seat came in and was refused `safe_cannot_send_to_dgrs`): end to end,
//! a letter from a live dgrs 1.x seat of the cabin in bridge.json is typed to the dgrs web seat
//! that code was moved into; one from a seat whose 1.x file is not dgrs is still refused.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{read_log, seat_dir, text_of, Daemon};
use serde_json::{json, Value};

#[tokio::test(flavor = "multi_thread")]
async fn a_dgrs_seats_letter_crosses_to_a_moved_dgrs_seat_and_a_safe_ones_does_not() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let q = state.join("dm-queue");
    for c in ["f163c", "6770f", "c2f0b"] {
        std::fs::create_dir_all(q.join(c)).unwrap();
    }
    let seats = dir.path().join("instances").join("cab1").join("seats");
    std::fs::create_dir_all(&seats).unwrap();
    for (w, mode, code) in [("w1", "dgrs", "6770f"), ("w2", "safe", "c2f0b")] {
        std::fs::write(
            seats.join(format!("{w}.json")),
            json!({"mode": mode, "session_uuid": format!("x-4e6ba9d{code}")}).to_string(),
        )
        .unwrap();
    }
    std::env::set_var("AIBD_IMPORT_STATE", &state);
    let mut d = Daemon::start_max(dir.path(), 1).await;
    aibd::seat_input::set_dgrs_input(true);
    std::fs::write(
        dir.path().join("data").join("bridge.json"),
        json!({"legacy_cabin": "cab1"}).to_string(),
    )
    .unwrap();
    // one slot: a safe seat holds it, so the dgrs seat waits and starts once it is freed
    let (_, hold) = d.open("safe", &seat_dir(dir.path(), "hold")).await;
    let e_dir = seat_dir(dir.path(), "e");
    let body = json!({
        "persona_uid": "un0eba", "provider": "claude", "mode": "dgrs",
        "cwd": e_dir.to_str().unwrap(),
    })
    .to_string();
    let r = d
        .call("POST", "/api/v1/seats/open", None, Some(&body))
        .await;
    assert_eq!(r.json["session"]["state"], "pending", "{}", r.body);
    let e = r.json["seat"]["seat_id"].as_str().unwrap().to_string();
    let e_sid = r.json["session"]["id"].as_str().unwrap().to_string();
    let db = aib_store::MessageDb::open(&dir.path().join("data").join("messages.sqlite")).unwrap();
    db.seat_move("f163c", &e, "page:0123abcd", "2026-12-03T09:21:08Z")
        .unwrap();

    let mut files = Vec::new();
    // the dgrs sender's letter as the old tmux seat leaves it during the move (f163c / 3e53b
    // REVIEW r1: read, then wait with the fixed words, never closed): still OPEN in the ledger
    for (i, from) in ["6770f", "c2f0b"].iter().enumerate() {
        let id = format!("q_00000000000000b{i}");
        let mut l = json!({"id": id, "status": "queued", "sender_kind": "seat",
            "sender_seat": from, "sender_label": format!("@{from}"),
            "sender_hub": "aihub-cab1", "seat": "f163c",
            "msg": format!("來自{from}"), "sent_at": 1_796_290_000 + i});
        if i == 0 {
            l["status"] = json!("read");
            l["read_at"] = json!(1_796_290_100);
            l["wait"] = json!({"text": format!("已搬到網頁席 {e},由新席處理")});
        }
        let p = q.join("f163c").join(format!("{id}.json"));
        std::fs::write(&p, l.to_string()).unwrap();
        files.push(p);
    }
    let quiet = |_: &str| {};
    let c = aibd::dm_import::pass_with(&files, dir.path(), &db, true, &quiet).unwrap();
    assert_eq!(c.new, 2, "reason: not_in_inbox {c:?}");

    // free the slot: the dgrs seat starts and its inbox is written
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{hold}"), None, None)
        .await;
    assert!(r.code < 300, "{}", r.body);
    // 90856 lin bc13adce6d: never_redelivered after 10 s, the rows never tried. Say first
    // whether the waiting seat started (a slow start on Linux is not a delivery fault)
    let t0 = std::time::Instant::now();
    let mut started = Value::Null;
    for _ in 0..300 {
        let s = d
            .call("GET", &format!("/api/v1/sessions/{e_sid}"), None, None)
            .await;
        started = s.json.clone();
        if s.json["state"] == "running" || s.json["session"]["state"] == "running" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let start_ms = t0.elapsed().as_millis();
    assert!(
        started["state"] == "running" || started["session"]["state"] == "running",
        "reason: seat_never_started after {start_ms} ms {started}"
    );
    let mut rows: Vec<aib_store::MessageRow> = Vec::new();
    for _ in 0..200 {
        rows = db
            .open_to(&format!("seat:{e}"), 50)
            .unwrap()
            .into_iter()
            .filter(|r| r.item["imported"] == true && r.item["status"] == "queued")
            .collect();
        if rows.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // a written row stays in the inbox until the seat closes it; a refused one leaves
    if !rows.is_empty() {
        // 3e53b N1: the seat's state now (a seat that ran and then exited is not a delivery fault)
        let now = d
            .call("GET", &format!("/api/v1/sessions/{e_sid}"), None, None)
            .await;
        panic!(
            "reason: never_redelivered (seat running after {start_ms} ms; now {}) {rows:?}",
            now.json
        );
    }
    let ok_row = db
        .by_idem("import", "dm:q_00000000000000b0")
        .unwrap()
        .unwrap();
    assert_eq!(
        ok_row.item.get("delivery").and_then(Value::as_str),
        Some("written"),
        "reason: dgrs_sender_not_written {:?}",
        ok_row.item
    );
    // each written line: aibd's sender block, then the letter as a block of its own
    // the row says written before the fake CLI's log has the line: wait for it
    let mut typed: Vec<String> = Vec::new();
    for _ in 0..100 {
        typed = read_log(&e_dir)
            .iter()
            .map(|(_, l)| format!("{}\n{}", text_of(l), String::from_utf8_lossy(l)))
            .collect();
        if typed.iter().any(|t| t.contains("來自6770f")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        typed.iter().any(|t| t.contains("來自6770f")),
        "reason: dgrs_sender_refused {typed:?}"
    );
    assert!(
        !typed.iter().any(|t| t.contains("來自c2f0b")),
        "reason: safe_sender_typed {typed:?}"
    );
    assert_eq!(
        ok_row.item.get("dm_status").and_then(Value::as_str),
        Some("read"),
        "reason: old_seat_read_not_kept {:?}",
        ok_row.item
    );
    // f163c REVIEW r1 L1: the old seat's read + wait is copied onto this row (dm_view, dm_wait),
    // yet the new seat still has it to handle: it stays in that seat's open inbox (what
    // message_inbox lists and redeliver reads: aibd's own status, never dm_view / dm_wait)
    assert_ne!(
        ok_row.item["dm_view"], "unread",
        "reason: wait_not_copied {:?}",
        ok_row.item
    );
    let open: Vec<aib_store::MessageRow> = db.open_to(&format!("seat:{e}"), 50).unwrap();
    let still = open
        .iter()
        .find(|r| r.idem_key.as_deref() == Some("dm:q_00000000000000b0"));
    assert!(
        still.is_some_and(|r| r.item["status"] != "done"),
        "reason: new_seat_row_not_pending {open:?}"
    );
    let ledger: Value = serde_json::from_slice(
        &std::fs::read(q.join("f163c").join("q_00000000000000b0.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(ledger["status"], "read", "reason: ledger_not_open");
    // a read letter is still OPEN: a move made now hands it on
    std::fs::create_dir_all(q.join("ab123")).unwrap();
    let mut l = ledger.clone();
    l["id"] = json!("q_00000000000000c0");
    l["seat"] = json!("ab123");
    std::fs::write(
        q.join("ab123").join("q_00000000000000c0.json"),
        l.to_string(),
    )
    .unwrap();
    db.seat_move(
        "ab123",
        "seat_00000000000000c1",
        "page:0123abcd",
        "2026-12-03T09:30:00Z",
    )
    .unwrap();
    let handed =
        aibd::dm_import::forward_open(&db, dir.path(), &q, "ab123", "seat_00000000000000c1")
            .unwrap();
    assert_eq!(handed.len(), 1, "reason: read_letter_not_forwarded");
    let safe_row = db
        .by_idem("import", "dm:q_00000000000000b1")
        .unwrap()
        .unwrap();
    assert_eq!(
        safe_row.item.get("failed_code").and_then(Value::as_str),
        Some("safe_cannot_send_to_dgrs"),
        "reason: safe_sender_not_refused {:?}",
        safe_row.item
    );
    // f163c REVIEW-bridgetier N2: a letter the old seat closed (against the rule) before the
    // mirror's pass
    let done_p = q.join("f163c").join("q_00000000000000b2.json");
    std::fs::write(
        &done_p,
        json!({"id": "q_00000000000000b2", "status": "done", "sender_kind": "seat",
            "sender_seat": "6770f", "sender_label": "@6770f", "sender_hub": "aihub-cab1",
            "seat": "f163c", "msg": "已結的信", "sent_at": 1_796_290_010,
            "done_at": 1_796_290_020, "done_why": "舊席先結"})
        .to_string(),
    )
    .unwrap();
    let c = aibd::dm_import::pass_with(&[done_p], dir.path(), &db, true, &quiet).unwrap();
    let done_row = db.by_idem("import", "dm:q_00000000000000b2").unwrap();
    // what happens now, written down (DESIGN r1 §3): the mirror still brings it to the new seat,
    // marked done from the ledger, and it is queued to be typed like any other
    assert_eq!(c.new, 1, "reason: done_letter_not_mirrored {c:?}");
    let done_row = done_row.unwrap();
    assert_eq!(
        done_row.to_key,
        format!("seat:{e}"),
        "reason: done_letter_elsewhere"
    );
    assert_eq!(
        done_row.item["dm_status"], "done",
        "reason: ledger_done_not_copied"
    );
    assert_ne!(
        done_row.item["status"], "done",
        "reason: aibd_status_follows_ledger {:?}",
        done_row.item
    );
    d.shutdown().await;
}
