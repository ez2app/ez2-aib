#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 9ad07 12-16 A (Andy 「全部專案」): `GET /api/v1/projects` lists the project cards
//! (`<home>/projects/*/card.json`) with `last_open_at` and `seats_ever` (`[{seat, code, at}]`):
//! a code that is a 2.0 seat's is that seat at its newest session start, any other code is
//! `seat: null` at the time the card says. The cards are not written, and a card unchanged is
//! not read again. Its own test binary: `EZ2_AIB_HOME` is set for the whole process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

fn code(seat: &str) -> String {
    seat.strip_prefix("seat_").unwrap()[..5].to_owned()
}

fn put(root: &Path, name: &str, card: &Value, mtime_s: u64) {
    let d = root.join(name);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("card.json");
    std::fs::write(&f, card.to_string()).unwrap();
    let fh = std::fs::File::options().write(true).open(&f).unwrap();
    fh.set_modified(UNIX_EPOCH + Duration::from_secs(mtime_s))
        .unwrap();
}

fn utc(secs: u64) -> String {
    // 1500000000 = 2017-07-14T02:40:00Z, 1600000000 = 2020-09-13T12:26:40Z
    match secs {
        1_500_000_000 => "2017-07-14T02:40:00.000Z".to_owned(),
        1_600_000_000 => "2020-09-13T12:26:40.000Z".to_owned(),
        1_600_000_100 => "2020-09-13T12:28:20.000Z".to_owned(),
        _ => unreachable!(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_card_is_listed_with_its_seats_and_when_one_last_worked() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("aib-home");
    let root = home.join("projects");
    std::fs::create_dir_all(&root).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    // the AI Dev Flow plugin on: its projects are listed too (9ad07 12-16, 39ac5's walk)
    std::fs::create_dir_all(home.join("state")).unwrap();
    aib_plugin::set_switch(&aib_plugin::switches_file(&home), "ai-dev-flow", true).unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let page = d.page(true).await;
    let a_at = {
        let r = d
            .call("GET", &format!("/api/v1/seats/{a}/sessions"), None, None)
            .await;
        let at = r.json["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s["started_at"].as_str().map(str::to_owned))
            .max()
            .unwrap();
        format!("{}.000Z", &at[..19])
    };

    let one = json!({
        "schema": "aib-project-card/v1",
        "project_uid": "proj:one",
        "title": "專案甲",
        "created_by_seat": "",
        "created_wall_ms": "1000",
        "layers": {
            "handoff": { "generated_at": "" },
            "work_state": {
                "owners": [format!("pm@{}", code(&a))],
                "seats": {
                    "c0de9": { "at": "2001-02-03T04:05:06-04:00", "now": "x" },
                    "_manual": { "at": "2030-01-01T00:00:00Z" }
                }
            }
        }
    });
    put(&root, "proj:one", &one, 1_500_000_000);
    let two = json!({
        "schema": "aib-project-card/v1",
        "project_uid": "proj:two",
        "title": "專案乙",
        "created_by_seat": "",
        "created_wall_ms": "1000",
        "layers": { "handoff": { "generated_at": "" }, "work_state": {} }
    });
    put(&root, "proj:two", &two, 1_600_000_000);
    let other = json!({ "schema": "aib-project-card/v2", "project_uid": "proj:new", "title": "x" });
    put(&root, "proj:new", &other, 1_600_000_000);
    let before = std::fs::read(root.join("proj:one").join("card.json")).unwrap();

    let get = || {
        let (d, page) = (&d, &page);
        async move {
            let r = d.call("GET", "/api/v1/projects", Some(page), None).await;
            assert_eq!(r.code, 200, "{}", r.body);
            r.json.as_array().unwrap().clone()
        }
    };
    let parsed0 = aibd::projects_api::parsed();
    let l = get().await;
    let cards: Vec<&Value> = l.iter().filter(|p| p["source"] == "card").collect();
    let uids: Vec<&str> = cards.iter().filter_map(|p| p["uid"].as_str()).collect();
    assert_eq!(uids, ["proj:one", "proj:two"], "reason: cards_listed {l:?}");
    assert_eq!(cards[0]["title"], "專案甲");
    assert_eq!(
        cards[0]["seats_ever"],
        json!([
            {"seat": a, "code": code(&a), "at": a_at},
            {"seat": null, "code": "c0de9", "at": "2001-02-03T08:05:06.000Z"}
        ]),
        "reason: card_seats {}",
        cards[0]
    );
    assert_eq!(
        cards[0]["last_open_at"],
        json!(a_at),
        "reason: session_last"
    );
    assert_eq!(cards[1]["seats_ever"], json!([]));
    // 39ac5 / 9ad07 L1: a card no AI worked on was never opened; the file's time apart
    assert_eq!(
        cards[1]["last_open_at"],
        Value::Null,
        "reason: card_never_opened {}",
        cards[1]
    );
    assert_eq!(
        cards[1]["card_mtime"],
        json!(utc(1_600_000_000)),
        "reason: card_file_time {}",
        cards[1]
    );
    assert_eq!(cards[1]["created_at"], json!("1970-01-01T00:00:01.000Z"));
    assert_eq!(
        aibd::projects_api::parsed() - parsed0,
        3,
        "each card read once"
    );

    // read again: nothing changed, nothing parsed
    let again = get().await;
    assert_eq!(again, l);
    assert_eq!(
        aibd::projects_api::parsed() - parsed0,
        3,
        "reason: unchanged_card_read_again"
    );

    // a card changed is read again; a card gone is gone
    let mut two2 = two.clone();
    two2["title"] = json!("專案乙二");
    put(&root, "proj:two", &two2, 1_600_000_100);
    std::fs::remove_dir_all(root.join("proj:new")).unwrap();
    let l = get().await;
    let two_now = l.iter().find(|p| p["uid"] == "proj:two").unwrap();
    assert_eq!(
        two_now["title"], "專案乙二",
        "reason: changed_card_not_read"
    );
    assert_eq!(two_now["card_mtime"], json!(utc(1_600_000_100)));
    assert_eq!(two_now["last_open_at"], Value::Null);
    assert_eq!(aibd::projects_api::parsed() - parsed0, 4);
    std::fs::remove_dir_all(root.join("proj:two")).unwrap();
    let l = get().await;
    assert!(
        l.iter().all(|p| p["uid"] != "proj:two"),
        "reason: gone_card_listed {l:?}"
    );
    assert_eq!(
        std::fs::read(root.join("proj:one").join("card.json")).unwrap(),
        before,
        "reason: card_written"
    );

    // 9ad07 12-16: a seat opened from a project is that project's (seat_meta.project_uid)
    let ctl = |uid: &str, cwd: &Path| {
        json!({"persona_uid": "un0eba", "provider": "claude", "mode": "safe",
               "cwd": cwd.to_str().unwrap(), "project_uid": uid})
        .to_string()
    };
    let r = d
        .call(
            "POST",
            "/api/v1/seats/open",
            None,
            Some(&ctl("proj:one", &seat_dir(dir.path(), "b"))),
        )
        .await;
    assert_eq!(r.code, 201, "reason: opened_with_project {}", r.body);
    let b = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let open = json!({"type": "seat_open", "provider": "claude", "mode": "safe",
                      "persona_uid": "un0eba", "idem_key": "pj-1", "project_uid": "proj:one"});
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&open.to_string()))
        .await;
    assert!(
        r.code / 100 == 2,
        "reason: page_opened_with_project {} {}",
        r.code,
        r.body
    );
    let c = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    // r41 #10A: the seat list says each seat's project (a reloaded page keeps it)
    let r = d.call("GET", "/api/v1/seats?all=1", None, None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let rows = r.json["seats"].as_array().cloned().unwrap_or_default();
    for s in [&b, &c] {
        let row = rows.iter().find(|x| x["seat_id"] == s.as_str()).unwrap();
        assert_eq!(
            row["project_uid"], "proj:one",
            "reason: seat_project_not_listed {row}"
        );
    }
    let l = get().await;
    let one_now = l.iter().find(|p| p["uid"] == "proj:one").unwrap();
    let seats: Vec<&str> = one_now["seats_ever"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["seat"].as_str())
        .collect();
    for s in [&b, &c] {
        assert!(
            seats.contains(&s.as_str()),
            "reason: project_seat_not_listed {s} {one_now}"
        );
    }
    // 39ac5 12-16 walk: a seat opened from a dev-flow project is listed under it too
    let made = json!({"type": "dev_flow_project_create", "name": "專案丙", "idem_key": "pj-df"});
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&made.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: dev_flow_project_not_made {}", r.body);
    let df = r.json["project"]["id"].as_str().unwrap().to_owned();
    let r = d
        .call(
            "POST",
            "/api/v1/seats/open",
            None,
            Some(&ctl(&df, &seat_dir(dir.path(), "e"))),
        )
        .await;
    assert_eq!(
        r.code, 201,
        "reason: opened_with_dev_flow_project {}",
        r.body
    );
    let e = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let l = get().await;
    let df_now = l
        .iter()
        .find(|p| p["uid"] == df.as_str())
        .unwrap_or_else(|| panic!("reason: dev_flow_project_not_listed {l:?}"));
    assert_eq!(df_now["source"], "dev-flow");
    assert_eq!(df_now["id"], df.as_str(), "its own fields kept");
    assert!(
        df_now["seats_ever"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["seat"] == e.as_str()),
        "reason: dev_flow_seat_not_listed {df_now}"
    );
    assert!(df_now["last_open_at"].is_string(), "{df_now}");

    // a project that is not there, or not a project uid, opens nothing
    for (uid, why) in [
        ("proj:nope", "project_unknown"),
        ("proj one", "project_uid"),
    ] {
        let r = d
            .call(
                "POST",
                "/api/v1/seats/open",
                None,
                Some(&ctl(uid, &seat_dir(dir.path(), "x"))),
            )
            .await;
        assert_eq!(r.code, 400, "reason: unknown_project_opened {}", r.body);
        assert_eq!(r.json["reason"], why, "{}", r.body);
    }
    let bad = json!({"type": "seat_open", "provider": "claude", "mode": "safe",
                     "persona_uid": "un0eba", "idem_key": "pj-2", "project_uid": "proj:nope"});
    let r = d
        .call("POST", "/api/v1/act", Some(&page), Some(&bad.to_string()))
        .await;
    assert_eq!(
        r.code, 400,
        "reason: page_unknown_project_opened {}",
        r.body
    );
    assert_eq!(r.json["reason"], "project_unknown", "{}", r.body);
    d.shutdown().await;
}
