#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! ORDER-webonly-today 7 (a9136 11-20): the built-in page sets, lists and clears a seat's
//! timed sentence (act seat_tick_set / seat_tick_list / seat_tick_clear). Setting and letting
//! a paused list go again are the owner's fingerprint (DESIGN-drive-in-aibd r2 §4); this
//! daemon has none to ask, so neither writes.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn the_page_sets_lists_and_clears_a_seats_timed_sentence() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let wa = seat_dir(dir.path(), "a");
    let home = dir.path().join("aib-home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("EZ2_AIB_HOME", &home);
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &wa).await;
    let cred = d.page(true).await;
    let act = |v: serde_json::Value| v.to_string();
    let why = |r: &harness::Reply| r.json["reason"].as_str().map(str::to_owned);
    let file = dir.path().join("data").join("seat_ticks.json");
    let set = json!({"type": "seat_tick_set", "seat_id": a, "every_min": 20, "text": "繼續"});
    // the plugin 「AIB 排程」 is off until the user turns it on: every act says so and how many
    // entries stand, and the list from before there was a switch stays as it is
    let switch =
        |on| aib_plugin::set_switch(&aib_plugin::switches_file(&home), "aib-schedule", on).unwrap();
    let old = json!({"ticks": [{"seat_id": a, "every_min": 20, "text": "舊的一句"}]}).to_string();
    std::fs::write(&file, &old).unwrap();
    for v in [
        json!({"type": "seat_tick_list"}),
        set.clone(),
        json!({"type": "seat_tick_set_aside"}),
        json!({"type": "seat_tick_pause", "on": true}),
        json!({"type": "seat_tick_pause", "seat_id": a, "on": true}),
    ] {
        let r = d
            .call("POST", "/api/v1/act", Some(&cred), Some(&act(v.clone())))
            .await;
        assert_eq!(
            (r.code, &r.json["code"], &r.json["kept"]),
            (409, &json!("plugin_off"), &json!(1)),
            "reason: an_act_with_the_plugin_off {v} {}",
            r.body
        );
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        old,
        "reason: the_list_was_touched_with_the_plugin_off"
    );
    std::fs::remove_file(&file).unwrap();
    switch(true);
    // a list that does not read: said so, and put aside whole when a person says so; one that reads
    // is never put aside
    let say = |v: serde_json::Value| act(v);
    let aside = say(json!({"type": "seat_tick_set_aside"}));
    let list = say(json!({"type": "seat_tick_list"}));
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&aside))
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (409, Some("list_reads")),
        "{}",
        r.body
    );
    std::fs::write(&file, "{\"ticks\": [").unwrap();
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&list))
        .await;
    assert_eq!(r.json["unreadable"], true, "{}", r.body);
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&aside))
        .await;
    let name = r.json["aside"].as_str().unwrap_or_default().to_owned();
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        std::fs::read_to_string(file.with_file_name(&name)).unwrap(),
        "{\"ticks\": [",
        "reason: the_broken_list_is_gone"
    );
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&list))
        .await;
    assert!(r.json["unreadable"].is_null(), "{}", r.body);
    // setting is the owner's: no fingerprint can be asked here, so nothing is written
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&act(set.clone())))
        .await;
    assert_eq!(
        (r.code, why(&r).as_deref()),
        (403, Some("owner_check_unavailable")),
        "reason: set_without_fingerprint {}",
        r.body
    );
    // a ticket nobody approved sets nothing either
    let mut with_ticket = set.clone();
    with_ticket["ticket"] = json!("ot_made_up");
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&act(with_ticket)))
        .await;
    assert_eq!(
        (r.code, why(&r).as_deref()),
        (403, Some("owner_check_not_approved")),
        "reason: a_made_up_ticket_set {}",
        r.body
    );
    assert!(!file.exists(), "reason: written_without_fingerprint");
    // a file is a name under aibd's ticks folder, read before anyone is asked
    let ticks = dir.path().join("data").join("ticks");
    for (file, code) in [("nope.txt", "file_missing"), ("../x.txt", "file_name")] {
        let r = d
            .call(
                "POST",
                "/api/v1/act",
                Some(&cred),
                Some(&act(
                    json!({"type": "seat_tick_set", "seat_id": a, "every_min": 20, "file": file}),
                )),
            )
            .await;
        assert_eq!(r.code, 400, "reason: took_file_{file} {}", r.body);
        assert_eq!(r.json["code"], code, "{}", r.body);
    }
    std::fs::create_dir_all(&ticks).unwrap();
    std::fs::write(ticks.join("drive.txt"), "每 20 分做一輪\n").unwrap();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(
                json!({"type": "seat_tick_set", "seat_id": a, "every_min": 20, "file": "drive.txt"}),
            )),
        )
        .await;
    assert_eq!(
        (r.code, why(&r).as_deref()),
        (403, Some("owner_check_unavailable")),
        "reason: file_set_without_fingerprint {}",
        r.body
    );
    assert!(!file.exists(), "reason: file_written_without_fingerprint");
    assert!(
        !ticks.join(".approved").exists(),
        "reason: approved_copy_without_fingerprint"
    );
    // an entry from before the fingerprint, and one whose text was edited after its approval
    let sha = aibd::seat_tick::text_sha256("繼續");
    std::fs::write(
        &file,
        json!({"ticks": [
            {"seat_id": a, "every_min": 20, "text": "繼續"},
            {"seat_id": "seat_edited", "every_min": 30, "text": "改過的字",
             "approved": true, "text_sha256": sha},
        ]})
        .to_string(),
    )
    .unwrap();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_list"}))),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let ticks = r.json["ticks"].as_array().cloned().unwrap_or_default();
    assert_eq!(ticks.len(), 2, "reason: tick_not_listed {}", r.body);
    assert_eq!(ticks[0]["seat_id"], a.as_str());
    assert_eq!(ticks[0]["every_min"], 20);
    assert_eq!(
        (&ticks[0]["approved"], &ticks[0]["changed_since_approved"]),
        (&json!(false), &json!(false)),
        "reason: old_entry_not_marked {}",
        r.body
    );
    assert_eq!(
        (&ticks[1]["approved"], &ticks[1]["changed_since_approved"]),
        (&json!(true), &json!(true)),
        "reason: change_not_listed {}",
        r.body
    );
    // 急停 needs no one, keeps the list and says paused
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_pause", "on": true}))),
        )
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["paused"], true, "reason: not_paused {}", r.body);
    // going again is the owner's: with no fingerprint to ask the list stays paused
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_pause", "on": false}))),
        )
        .await;
    assert_eq!(
        (r.code, why(&r).as_deref()),
        (403, Some("owner_check_unavailable")),
        "reason: resumed_without_fingerprint {}",
        r.body
    );
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(
                json!({"type": "seat_tick_pause", "on": false, "ticket": "ot_made_up"}),
            )),
        )
        .await;
    assert_eq!(r.code, 403, "reason: a_made_up_ticket_resumed {}", r.body);
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_list"}))),
        )
        .await;
    assert_eq!(r.json["paused"], true, "reason: pause_not_kept {}", r.body);
    assert_eq!(r.json["ticks"].as_array().map(Vec::len), Some(2));
    // too short a period, and a seat that is not there
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(
                json!({"type": "seat_tick_set", "seat_id": a, "every_min": 1, "text": "x"}),
            )),
        )
        .await;
    assert_eq!(r.code, 400, "{}", r.body);
    assert_eq!(r.json["code"], "every_min_out_of_range");
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(
                json!({"type": "seat_tick_set", "seat_id": "nope", "every_min": 20, "text": "x"}),
            )),
        )
        .await;
    assert_eq!(r.code, 404, "reason: unknown_seat_set {}", r.body);
    // a list that is there and does not read is said so, and nothing is written over it
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, "{\"ticks\": [").unwrap();
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_list"}))),
        )
        .await;
    assert_eq!(
        (r.code, &r.json["unreadable"]),
        (200, &json!(true)),
        "reason: a_broken_list_read_as_empty {}",
        r.body
    );
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&cred),
            Some(&act(json!({"type": "seat_tick_pause", "on": true}))),
        )
        .await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (503, Some("list_unreadable")),
        "{}",
        r.body
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"ticks\": [",
        "reason: a_broken_list_was_written_over"
    );
    std::fs::write(&file, good).unwrap();
    // an AI with its own credential gets none of it: it neither sets, stops, clears nor reads the
    // sentences, nor switches the plugin
    let tok = aibd::seat_token::tokens().issue(&a).unwrap();
    let was = std::fs::read(&file).unwrap();
    let plugin = |on: bool| json!({"type": "plugin_set", "name": "aib-schedule", "on": on});
    for v in [
        set.clone(),
        json!({"type": "seat_tick_set", "seat_id": a, "every_min": 20, "text": "x", "pay": true}),
        json!({"type": "seat_tick_clear", "seat_id": a}),
        json!({"type": "seat_tick_clear", "all": true}),
        json!({"type": "seat_tick_list"}),
        json!({"type": "seat_tick_pause", "on": true}),
        json!({"type": "seat_tick_pause", "on": false}),
        json!({"type": "seat_tick_pause", "seat_id": a, "on": false}),
        json!({"type": "seat_tick_set_aside"}),
        plugin(false),
        plugin(true),
    ] {
        let r = d
            .call("POST", "/api/v1/act", Some(&tok), Some(&act(v.clone())))
            .await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (400, Some("unknown_act_type")),
            "reason: an_ai_reached_it {v} {}",
            r.body
        );
    }
    assert_eq!(std::fs::read(&file).unwrap(), was, "reason: an_ai_wrote_it");
    let on = aib_plugin::read_switches(&aib_plugin::switches_file(&home)).unwrap();
    assert_eq!(
        on.get("aib-schedule"),
        Some(&true),
        "reason: an_ai_switched_it"
    );
    // cleared once; a second clear finds nothing
    let clear = act(json!({"type": "seat_tick_clear", "seat_id": a}));
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&clear))
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["ticks"].as_array().map(Vec::len), Some(1));
    let r = d
        .call("POST", "/api/v1/act", Some(&cred), Some(&clear))
        .await;
    assert_eq!(r.code, 404, "{}", r.body);
    d.shutdown().await;
}
