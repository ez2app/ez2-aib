#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! What one seat writes into its second brain is what the next seat of that brain is told when it
//! starts; one taken back is not. End to end on the fake provider, a library made up here.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[allow(dead_code)]
#[path = "support/brand_words.rs"]
mod words;
use harness::{data_path, Daemon};
use serde_json::{json, Value};
use words::{card, home, say, stop_all};

const AT: &str = "2026-12-23T00:00:00.000Z";

fn work_seat(store: &aib_store::Store, seat: &str, route: &str) -> String {
    store
        .create_seat_with_meta(
            aib_store::Seat {
                seat_id: seat.into(),
                name: seat.into(),
                state: "CREATED".into(),
                revision: 1,
                created_at: AT.into(),
                updated_at: AT.into(),
            },
            aib_store::SeatMeta {
                seat_id: seat.into(),
                provider: "claude".into(),
                role: None,
                cwd: "/w".into(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: Some("un0eba".into()),
                brain_route: Some(route.into()),
                updated_at: AT.into(),
                mode: Some("work".into()),
                axis_id: None,
                cabin: None,
            },
            aib_store::NewEvent {
                event_id: format!("ev_c_{seat}"),
                aggregate_type: "seat".into(),
                aggregate_id: seat.into(),
                sequence: 1,
                event_type: "seat.created".into(),
                correlation_id: None,
                occurred_at: AT.into(),
                payload: json!({}),
            },
            None,
            201,
            json!({}),
        )
        .unwrap();
    aibd::seat_token::tokens().issue(seat).unwrap()
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Value {
    let r = d
        .call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    r.json
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_seat_writes_the_next_seat_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user = home(root);
    let lib = user.join("Ez2").join("Vault");
    std::fs::create_dir_all(lib.join(".ez2/index")).unwrap();
    std::fs::create_dir_all(lib.join("fld_a")).unwrap();
    let index = json!({"items": [{"status": "active", "routeKey": "proj.web", "title": "官網改版",
        "folderId": "fld_a00001", "folderPath": "fld_a"}]});
    std::fs::write(
        lib.join(".ez2/index/folder-id-index.json"),
        index.to_string(),
    )
    .unwrap();
    std::env::set_var("AIBD_SEAT_BRIEF", "1");
    let mut d = Daemon::start_turn_brands(root).await;
    card(root);
    let page = d.page(true).await;
    let store = aib_store::Store::open(&data_path(root).join("aibd.sqlite")).unwrap();
    let tok = work_seat(&store, "seat_writer1xyz", "proj.web");
    let one = act(
        &d,
        &tok,
        json!({"type": "brain_note", "title": "決定甲", "text": "用藍色。"}),
    )
    .await;
    let two = act(
        &d,
        &tok,
        json!({"type": "brain_note", "title": "決定乙", "text": "用紅色。"}),
    )
    .await;
    assert!(
        lib.join("fld_a")
            .join(one["file"].as_str().unwrap())
            .is_file(),
        "{one}"
    );
    act(
        &d,
        &page,
        json!({"type": "brain_note_delete", "note_id": two["note_id"]}),
    )
    .await;
    for b in ["claude", "codex"] {
        let r = act(
            &d,
            &page,
            json!({"type": "seat_open", "persona_uid": "un0eba", "provider": b,
            "mode": "safe", "brain": aibd::registry::library_uid("proj.web"), "idem_key": b}),
        )
        .await;
        let id = r["seat"]["seat_id"].as_str().unwrap().to_owned();
        assert_eq!(
            r["brain_told"]["told"], 1,
            "reason: not_told {}",
            r["brain_told"]
        );
        let cwd = std::path::PathBuf::from(store.seat_meta(&id).unwrap().unwrap().cwd);
        let (got, _) = say(
            (&d, page.as_str(), user.as_path()),
            b,
            (&id, &cwd),
            "one-first",
            1,
        )
        .await;
        let m = &got[0].message;
        println!("TOLD {b}\n{m}\n");
        assert!(m.contains("決定甲"), "reason: missing {m}");
        assert!(!m.contains("決定乙"), "reason: taken_back_told {m}");
        stop_all(&d).await;
    }
    d.shutdown().await;
}
