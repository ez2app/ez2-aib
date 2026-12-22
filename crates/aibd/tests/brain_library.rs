#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! r41 #9 (9ad07 12-16; Andy: the 第二大腦 picker had only 「先不指定」): the brains come from
//! the library's own index, each persona's 1.x brain is its usual one (preselected), a persona
//! whose 1.x brain is not in the library gets none (never another), a seat opened with a
//! library brain is bound to it, and brain_note's folder for it is the library's. Its own
//! binary: the library and the 1.x home are set in the process environment once.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, Daemon};
use serde_json::{json, Value};

/// The library at `<dir>/home/Ez2/Vault`, found as this aibd's default: HOME is set to that
/// home (r41, Andy 12-16: the library is ~/Ez2/Vault; no environment variable names it), with
/// the login files the harness looks for so it keeps this HOME.
fn library_home(dir: &std::path::Path) -> std::path::PathBuf {
    let home = dir.join("home");
    for (d, f) in [(".claude", ".credentials.json"), (".codex", "auth.json")] {
        std::fs::create_dir_all(home.join(d)).unwrap();
        std::fs::write(home.join(d).join(f), "{}").unwrap();
    }
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::env::remove_var("CODEX_HOME");
    home.join("Ez2").join("Vault")
}

#[tokio::test(flavor = "multi_thread")]
async fn library_brains_are_listed_preselected_by_the_1x_card_and_bound_at_open() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    // the library: two active brains in its index, one archived
    let lib = library_home(dir.path());
    std::fs::create_dir_all(lib.join(".ez2/index")).unwrap();
    std::fs::create_dir_all(lib.join("fld_g/fld_a")).unwrap();
    std::fs::create_dir_all(lib.join("fld_g/fld_h")).unwrap();
    let index = json!({"items": [
        {"status": "active", "routeKey": "proj.alpha", "title": "Alpha 專案", "folderPath": "fld_g/fld_a"},
        {"status": "active", "routeKey": "core.handoff", "title": "交接", "folderPath": "fld_g/fld_h"},
        {"status": "archived", "routeKey": "proj.old", "title": "舊", "folderPath": "fld_g/fld_o"}
    ]});
    std::fs::write(
        lib.join(".ez2/index/folder-id-index.json"),
        index.to_string(),
    )
    .unwrap();
    // the 1.x cards: un0eba named proj.alpha twice and core.handoff once; mnnftg named a
    // brain the library does not have
    let ez = dir.path().join("ez2-aib");
    let agents = ez.join("identity/agents");
    std::fs::create_dir_all(&agents).unwrap();
    let card = |f: &str, who: &str, route: &str, at: i64| {
        std::fs::write(
            agents.join(f),
            json!({"persona_card": who, "brain_route_key": route, "created_wall_ms": at})
                .to_string(),
        )
        .unwrap();
    };
    card("a1.json", "un0eba", "proj.alpha", 1);
    card("a2.json", "un0eba", "proj.alpha", 2);
    card("a3.json", "un0eba", "core.handoff", 3);
    card("b1.json", "mnnftg", "core.site_ops", 4);
    std::env::set_var("EZ2_AIB_HOME", &ez);

    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;

    // listed from the index (the archived one left out), said where from
    let r = d.call("GET", "/api/v1/brains", None, None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["library"], "ok",
        "reason: library_not_said {}",
        r.body
    );
    assert_eq!(r.json["demo"], false, "{}", r.body);
    assert_eq!(r.json["library_why"], Value::Null, "{}", r.body);
    assert_eq!(r.json["library_skipped"], json!([]), "{}", r.body);
    let brains = r.json["brains"].as_array().cloned().unwrap();
    let uid_of = |name: &str| {
        brains
            .iter()
            .find(|b| b["name"] == name)
            .and_then(|b| b["uid"].as_str())
            .map(str::to_owned)
    };
    let alpha =
        uid_of("Alpha 專案").unwrap_or_else(|| panic!("reason: library_not_listed {}", r.body));
    assert!(alpha.starts_with("brk_"), "{alpha}");
    assert_eq!(alpha, aibd::registry::library_uid("proj.alpha"));
    assert!(uid_of("交接").is_some(), "{}", r.body);
    assert!(uid_of("舊").is_none(), "reason: archived_listed {}", r.body);
    assert!(
        !r.body.contains("proj.alpha"),
        "reason: route_key_served {}",
        r.body
    );

    // preselected: un0eba's 1.x brain; mnnftg's is not in the library, so none (never another)
    let alpha_row = brains.iter().find(|b| b["uid"] == alpha.as_str()).unwrap();
    let for_: Vec<&str> = alpha_row["suggested_for"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        for_.contains(&"un0eba"),
        "reason: not_preselected {}",
        r.body
    );
    assert!(
        brains
            .iter()
            .all(|b| !b["suggested_for"].to_string().contains("mnnftg")),
        "reason: missing_route_preselected_another {}",
        r.body
    );
    let p = d.call("GET", "/api/v1/personas", None, None).await;
    let un0 = p.json["personas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["uid"] == "un0eba")
        .cloned()
        .unwrap();
    assert_eq!(
        un0["usual_brain"],
        alpha.as_str(),
        "reason: persona_not_preselected {}",
        p.body
    );

    // opened from the page with the library brain: bound to it (a brain is the page's open
    // field; POST /seats/open takes none)
    let body = json!({"type": "seat_open", "persona_uid": "un0eba", "provider": "claude",
        "mode": "safe", "brain": alpha, "idem_key": "lib-1"});
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 201, "reason: library_brain_refused {}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let store = aib_store::Store::open(&data_path(dir.path()).join("aibd.sqlite")).unwrap();
    let meta = store.seat_meta(&seat).unwrap().unwrap();
    assert_eq!(
        meta.brain_route.as_deref(),
        Some("proj.alpha"),
        "reason: brain_not_bound"
    );
    // the person's list says which brain the seat is really bound to, never its route key
    let r = d.call("GET", "/api/v1/seats", Some(&cred), None).await;
    let row = r.json["seats"]
        .as_array()
        .and_then(|a| a.iter().find(|s| s["seat_id"] == seat.as_str()))
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        row["brain"],
        json!({"uid": alpha, "name": "Alpha 專案", "archived": false, "why": null}),
        "reason: bound_brain_not_listed {}",
        r.body
    );
    assert!(
        !r.body.contains("proj.alpha"),
        "reason: route_key_served {}",
        r.body
    );
    // brain_note writes into that brain's own folder of the library
    assert_eq!(
        aibd::registry::brain_folder(&lib, "proj.alpha").as_deref(),
        Ok("fld_g/fld_a")
    );
    // a uid no brain has is refused at open
    let body = json!({"type": "seat_open", "persona_uid": "un0eba", "provider": "claude",
        "mode": "safe", "brain": "brk_00000000", "idem_key": "lib-2"});
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 400, "reason: unknown_brain_opened {}", r.body);
    assert_eq!(
        r.json["reason"], "brain",
        "reason: unknown_brain_opened {}",
        r.body
    );
    d.shutdown().await;
}
