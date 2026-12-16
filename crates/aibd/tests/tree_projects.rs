#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 9ad07 12-16 (Andy 「還有什麼沒修的全修」, the projects page; 39ac5's shape): `GET /api/v1/tree`
//! gives each top item `last_open_at` and `seats_ever` (`[{seat, at}]`, newest first): the seats
//! the tree names on it or under it (`owner` / `with` / `reviewer`, seat codes) and the seats
//! assigned there, each at when its newest session began; an item under a top one gets neither.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

fn code(seat: &str) -> String {
    seat.strip_prefix("seat_").unwrap()[..5].to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_top_item_says_its_seats_and_when_one_last_worked() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let (b, _) = d.open("safe", &seat_dir(dir.path(), "b")).await;
    let tree = json!({"nodes": [
        {"id": "P", "parent": null, "title": "專案甲", "owner": "Andy"},
        {"id": "P.1", "parent": "P", "title": "一項", "owner": code(&a)},
        {"id": "Q", "parent": "", "title": "專案乙"},
        {"id": "R", "parent": null, "title": "專案丙"}]});
    std::fs::write(dir.path().join("data").join("tree.json"), tree.to_string()).unwrap();
    let page = d.page(true).await;
    let add = json!({"type": "assign_add", "node_id": "R", "seat_id": b, "role": "author"});
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&add.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_assigned {}", r.body);
    let assigned_at = r.json["assignment"]["created"].as_str().unwrap().to_owned();

    let started = |seat: &str| {
        let seat = seat.to_owned();
        let d = &d;
        async move {
            let r = d
                .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
                .await;
            r.json["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|s| s["started_at"].as_str().map(str::to_owned))
                .max()
                .unwrap()
        }
    };
    let a_at = started(&a).await;
    let b_at = started(&b).await;

    let r = d.call("GET", "/api/v1/tree", Some(&page), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let node = |id: &str| -> Value {
        r.json["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("reason: no_node {id} {}", r.body))
    };
    let p = node("P");
    assert_eq!(
        p["seats_ever"],
        json!([{"seat": a, "at": a_at}]),
        "reason: tree_owner_not_counted {p}"
    );
    assert_eq!(p["last_open_at"], json!(a_at), "reason: last_open {p}");
    assert!(
        node("P.1").get("seats_ever").is_none(),
        "reason: inner_item_has_keys"
    );
    let q = node("Q");
    assert_eq!(q["last_open_at"], Value::Null, "reason: empty_project {q}");
    assert_eq!(q["seats_ever"], json!([]), "reason: empty_project {q}");
    let r_ = node("R");
    // assigned after its session began: the assignment is its newest work there
    let b_want = assigned_at.clone().max(b_at.clone());
    assert_eq!(
        r_["seats_ever"],
        json!([{"seat": b, "at": b_want}]),
        "reason: assignment_not_counted {r_}"
    );
    d.shutdown().await;
}
