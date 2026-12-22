#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

//! A second-brain merge and its seats (設計「三塊一起運作」 item 9), through real requests: the
//! seats bound to the merged brain go to the kept one at their next open and the answers say so,
//! never that they switched; an undo puts them back the same way; one bound to another brain
//! since the preview, or since the merge, is left alone; a bot seat is named as not switching.
//! One test in this binary: it sets HOME (the library is its Ez2/Vault) for the daemon in this process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct Yes(Arc<AtomicUsize>, Arc<Mutex<String>>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        *self.1.lock().unwrap() = reason.to_owned();
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Gate;

impl aibd::owner_ok::WindowGate for Gate {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// Ask without a ticket (202), let the window answer, send again with the ticket.
async fn with_ticket(d: &Daemon, cred: &str, n: &AtomicUsize, body: Value) -> Reply {
    let before = n.load(Ordering::SeqCst);
    let r = act(d, cred, body.clone()).await;
    assert_eq!(r.code, 202, "reason: not_asked {}", r.body);
    let mut b = body;
    b["ticket"] = r.json["ticket"].clone();
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) > before {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return act(d, cred, b).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

fn home_of(dir: &Path) {
    let home = dir.join("home");
    for (d, f) in [(".claude", ".credentials.json"), (".codex", "auth.json")] {
        std::fs::create_dir_all(home.join(d)).unwrap();
        std::fs::write(home.join(d).join(f), "{}").unwrap();
    }
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::env::remove_var("CODEX_HOME");
}

static STARTS: AtomicUsize = AtomicUsize::new(0);

/// aibd's own stores, opened beside it.
struct Beside {
    msgs: aib_store::MessageDb,
    store: aib_store::Store,
}

impl Beside {
    /// Bind a seat's record to a brain now, as opening it with that brain does. (aibd writes its
    /// own events meanwhile, and a write of ours that began before one of those is refused.)
    fn bind(&self, seat: &str, route: &str, n: u32) {
        let event = format!("ev_bind_{seat}_{n}");
        let at = "2026-12-23T00:00:00.000Z";
        let mut last = None;
        for _ in 0..50 {
            let bound = self
                .store
                .switch_identity(seat, None, Some(route), "by_hand", &event, at);
            match bound {
                Ok(done) => return assert!(done),
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("reason: not_bound {last:?}");
    }
    fn bot(&self, seat: &str, route: &str) {
        let at = "2026-12-23T00:00:00.000Z";
        self.store
            .create_seat_with_meta(
                aib_store::Seat {
                    seat_id: seat.into(),
                    name: seat.into(),
                    state: "CREATED".into(),
                    revision: 1,
                    created_at: at.into(),
                    updated_at: at.into(),
                },
                aib_store::SeatMeta {
                    seat_id: seat.into(),
                    provider: "codexbot".into(),
                    role: None,
                    cwd: "/w".into(),
                    model: None,
                    model_pinned: false,
                    resume_id: None,
                    project_uid: None,
                    persona_uid: None,
                    brain_route: Some(route.into()),
                    updated_at: at.into(),
                    mode: Some("safe".into()),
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
                    occurred_at: at.into(),
                    payload: json!({}),
                },
                None,
                201,
                json!({}),
            )
            .unwrap();
    }
    fn on(&self, seat: &str) -> String {
        let m = self.store.seat_meta(seat).unwrap().unwrap();
        m.brain_route.unwrap()
    }
    fn next(&self, seat: &str) -> Option<String> {
        self.msgs
            .seat_next(seat)
            .unwrap()
            .and_then(|r| r.brain_next)
    }
    /// What a seat's start does with its waiting switch (`revive.rs` calls the same).
    fn start(&self, seat: &str) {
        aibd::seat_next_apply::apply_next(
            &self.msgs,
            &self.store,
            seat,
            &format!("ev_start_{seat}_{}", STARTS.fetch_add(1, Ordering::SeqCst)),
            "2026-12-23T00:00:01.000Z",
        )
        .unwrap();
    }
}

async fn preview(d: &Daemon, page: &str) -> Reply {
    let r = act(
        d,
        page,
        json!({"type": "merge_preview", "kind": "brain",
               "groups": [{"keep": "b_one", "merge": ["b_two"]}]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    r
}

/// Merge one brain into another; the batch's id.
async fn merge(d: &Daemon, page: &str, n: &AtomicUsize, keep: &str, gone: &str) -> String {
    let ask = json!({"type": "merge_preview", "kind": "brain",
                     "groups": [{"keep": keep, "merge": [gone]}]});
    let r = act(d, page, ask).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let run = json!({"type": "merge_run", "plan_sha": r.json["plan_sha"], "plan": r.json["plan"]});
    let r = with_ticket(d, page, n, run).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["seats"]["count"], 1,
        "reason: not_followed {}",
        r.body
    );
    r.json["batch_id"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn seats_follow_a_merged_brain_at_their_next_open_and_go_back_with_the_undo() {
    let n = Arc::new(AtomicUsize::new(0));
    let said = Arc::new(Mutex::new(String::new()));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone(), said.clone())), Arc::new(Gate));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    home_of(dir.path());
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let data = dir.path().join("data");
    std::fs::write(
        data.join("registry.json"),
        json!({"roles": [], "brains": [
            {"uid": "b_one", "name": "研究筆記", "route_key": "rk-one"},
            {"uid": "b_two", "name": "研究筆記-2", "route_key": "rk-two"},
            {"uid": "c_2", "name": "甲", "route_key": "rk-c2"},
            {"uid": "c_1", "name": "乙", "route_key": "rk-c1"},
            {"uid": "c_0", "name": "丙", "route_key": "rk-c0"}
        ]})
        .to_string(),
    )
    .unwrap();
    let mut seats = Vec::new();
    for name in ["runs", "started", "early", "late"] {
        let cwd = dir.path().join(name);
        std::fs::create_dir_all(&cwd).unwrap();
        seats.push(d.open("safe", &cwd).await.0);
    }
    let [runs, started, early, late] = &seats[..] else {
        panic!()
    };
    let b = Beside {
        msgs: aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap(),
        store: aib_store::Store::open(&data.join("aibd.sqlite")).unwrap(),
    };
    for s in [runs, started, early, late] {
        b.bind(s, "rk-two", 1);
    }
    // a Claude Duet kind of seat: no program that starts again
    b.bot("bot1", "rk-two");

    // the page does not say who follows
    let r = act(
        &d,
        &page,
        json!({"type": "merge_preview", "kind": "brain",
               "groups": [{"keep": "b_one", "merge": ["b_two"], "seat_to": {runs: "b_one"}}]}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: page_named_the_seats {}", r.body);

    let r = preview(&d, &page).await;
    let kinds: Vec<_> = r.json["groups"][0]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kinds,
        [
            "seat_next_brain",
            "seat_next_brain",
            "seat_next_brain",
            "seat_next_brain",
            "seat_brain_stays",
            "archive"
        ],
        "reason: seats_not_in_the_preview {}",
        r.body
    );
    // one is bound to another brain between the preview and the run
    b.bind(early, "rk-nine", 2);
    let run = json!({"type": "merge_run", "plan_sha": r.json["plan_sha"], "plan": r.json["plan"]});
    let r = with_ticket(&d, &page, &n, run).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["seats"],
        json!({"code": "switch_next_open", "count": 3}),
        "reason: seats_not_said {}",
        r.body
    );
    assert!(
        said.lock().unwrap().contains("4 位下次開會換"),
        "reason: window_without_seats {}",
        said.lock().unwrap()
    );
    let batch = r.json["batch_id"].clone();
    // not one running seat changed; what they open with next did
    for s in [runs, started, late] {
        assert_eq!(b.on(s), "rk-two", "reason: running_seat_switched");
        assert_eq!(b.next(s).as_deref(), Some("rk-one"), "reason: not_followed");
    }
    assert_eq!(
        (b.on(early).as_str(), b.next(early)),
        ("rk-nine", None),
        "reason: choice_written_over"
    );
    assert_eq!(b.next("bot1"), None, "reason: bot_seat_waits_for_ever");
    // two start again; one of them is then bound to another brain by hand
    b.start(started);
    b.start(late);
    assert_eq!(b.on(started), "rk-one");
    b.bind(late, "rk-nine", 3);

    let r = with_ticket(
        &d,
        &page,
        &n,
        json!({"type": "merge_undo", "batch_id": batch}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["seats"],
        json!({"code": "back_next_open", "count": 1}),
        "reason: said_back_already {}",
        r.body
    );
    let kept = r.json["kept_changed"].as_array().unwrap();
    assert!(
        kept.len() == 1
            && kept[0]["target"] == json!(late)
            && kept[0]["kind"] == "seat_brain_changed",
        "reason: choice_not_listed {}",
        r.body
    );
    // never started again: as it was, nothing waits
    assert_eq!((b.on(runs).as_str(), b.next(runs)), ("rk-two", None));
    // started on the kept brain: goes back when it opens next
    assert_eq!(b.on(started), "rk-one", "reason: running_seat_switched");
    assert_eq!(b.next(started).as_deref(), Some("rk-two"));
    b.start(started);
    assert_eq!(b.on(started), "rk-two");
    for s in [early, late] {
        assert_eq!(
            (b.on(s).as_str(), b.next(s)),
            ("rk-nine", None),
            "reason: choice_written_over"
        );
    }
    // two merges, one into the next (c_2 to c_1, then c_1 to c_0), both undone: in either order,
    // and whether or not the seat started between, it ends on the brain it had first
    for (round, starts, newest_first) in [
        (1, true, true),
        (2, true, false),
        (3, false, true),
        (4, false, false),
    ] {
        let say = format!("round {round} started {starts} newest first {newest_first}");
        // (one brain is archived at most once a second)
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        b.bind(runs, "rk-c2", 10 + round);
        assert_eq!(b.next(runs), None, "{say}");
        let first = merge(&d, &page, &n, "c_1", "c_2").await;
        if starts {
            b.start(runs);
        }
        let second = merge(&d, &page, &n, "c_0", "c_1").await;
        if starts {
            b.start(runs);
            assert_eq!(b.on(runs), "rk-c0", "{say}");
        }
        let order = if newest_first {
            [&second, &first]
        } else {
            [&first, &second]
        };
        let mut last = Value::Null;
        for batch in order {
            let ask = json!({"type": "merge_undo", "batch_id": batch});
            let r = with_ticket(&d, &page, &n, ask).await;
            assert_eq!(r.code, 200, "{say} {}", r.body);
            assert!(
                !r.body.contains("seat_brain_changed"),
                "reason: says_a_person_changed_it {say} {}",
                r.body
            );
            last = r.json;
            if starts {
                b.start(runs);
            }
        }
        assert_eq!(last["state"], "undone", "reason: {say} {last}");
        assert_eq!(
            (b.on(runs).as_str(), b.next(runs)),
            ("rk-c2", None),
            "reason: left_between {say} {last}"
        );
        // the first one, undone while the second held the seat, has nothing left to do
        if !newest_first {
            let ask = json!({"type": "merge_undo", "batch_id": first});
            let r = with_ticket(&d, &page, &n, ask).await;
            assert_eq!(r.json["state"], "undone", "{say} {}", r.body);
            assert_eq!(b.next(runs), None, "{say}");
        }
    }
    // three of them, undone the middle one, the last, then the first
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    b.bind(runs, "rk-c2", 20);
    let mut made = Vec::new();
    for (keep, gone) in [("c_1", "c_2"), ("c_0", "c_1"), ("b_one", "c_0")] {
        made.push(merge(&d, &page, &n, keep, gone).await);
        b.start(runs);
    }
    assert_eq!(b.on(runs), "rk-one");
    for i in [1, 2, 0] {
        let ask = json!({"type": "merge_undo", "batch_id": made[i]});
        let r = with_ticket(&d, &page, &n, ask).await;
        assert_eq!(r.code, 200, "{}", r.body);
        b.start(runs);
    }
    assert_eq!(
        (b.on(runs).as_str(), b.next(runs)),
        ("rk-c2", None),
        "reason: left_between"
    );
    d.shutdown().await;
}
