#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep
#![cfg(unix)]

//! 5b560 12-09 「收藏只要升級或重開就不見」: the chat tools' sent history and favourites are kept
//! by aibd (IFACE-chat-tools-aibd-a9136-1121 rows 14–20). Through the real route: the built-in
//! page's send is kept, a favourite is kept, both are there after aibd starts again on the same
//! data folder; a user folder page is refused and its send is not kept; a token is not kept.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};
use serde_json::{json, Value};

async fn keep(d: &Daemon, cred: &str, body: Value) -> harness::Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

async fn history(d: &Daemon, cred: &str) -> Vec<String> {
    let r = keep(d, cred, json!({"type": "send_history_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["text"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn sent_history_and_favourites_are_there_after_aibd_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "seat")).await;
    let cred = d.page(true).await;
    // the version lists the acts: the page stops keeping them in its own memory
    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    for a in [
        "send_history_list",
        "send_history_delete",
        "fav_add",
        "fav_list",
        "fav_tag",
        "fav_delete",
        "fav_edit",
        "fav_move",
        "fav_cats_get",
        "fav_cats_set",
    ] {
        assert!(
            v.json["capabilities"]["acts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == a),
            "reason: act_not_listed {a} {}",
            v.body
        );
    }
    assert_eq!(d.act(Some(&cred), &seat, "第一句").await.code, 200);
    assert_eq!(d.act(Some(&cred), &seat, "第二句").await.code, 200);
    // a token typed to a seat still goes to the seat, and is not kept
    let token = "ghp_abcdefghijklmnopqrstuvwxyz0123";
    assert_eq!(d.act(Some(&cred), &seat, token).await.code, 200);
    assert_eq!(
        history(&d, &cred).await,
        ["第二句", "第一句"],
        "reason: send_not_kept"
    );
    let r = keep(&d, &cred, json!({"type": "fav_add", "message_id": "q_00000000000000a1", "seat_id": seat, "text": "常用指令", "tag": "工作"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let fav_id = r.json["fav_id"].as_str().unwrap().to_owned();
    let r = keep(&d, &cred, json!({"type": "fav_add", "message_id": "q_00000000000000a2", "seat_id": seat, "text": token})).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (400, Some("looks_like_secret")),
        "reason: token_kept {}",
        r.body
    );

    // the person's own words (no message), edited, moved first, and their categories
    let r = keep(
        &d,
        &cred,
        json!({"type": "fav_add", "text": "貼上的常用指令"}),
    )
    .await;
    assert_eq!(r.code, 200, "reason: no_id_favourite_refused {}", r.body);
    let own = r.json["fav_id"].as_str().unwrap().to_owned();
    let r = keep(
        &d,
        &cred,
        json!({"type": "fav_edit", "fav_id": own, "text": "改過的常用指令", "tag": "常用"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = keep(&d, &cred, json!({"type": "fav_move", "fav_id": fav_id})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = keep(
        &d,
        &cred,
        json!({"type": "fav_cats_set", "cats": ["常用", "工作"]}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    // a user folder page reads and keeps nothing, and its send is not kept
    let user = d.page_form(true, "&to=user").await;
    for body in [
        json!({"type": "fav_list"}),
        json!({"type": "send_history_list"}),
        json!({"type": "fav_add", "message_id": "q_00000000000000a3", "seat_id": seat, "text": "x"}),
        json!({"type": "fav_delete", "fav_id": fav_id}),
        json!({"type": "send_history_delete", "all": true}),
        json!({"type": "fav_edit", "fav_id": fav_id, "tag": "x"}),
        json!({"type": "fav_move", "fav_id": fav_id}),
        json!({"type": "fav_cats_get"}),
        json!({"type": "fav_cats_set", "cats": []}),
    ] {
        let r = keep(&d, &user, body.clone()).await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("page_only")),
            "reason: user_page_reached {body} {}",
            r.body
        );
    }
    assert_eq!(d.act(Some(&user), &seat, "使用者頁送的").await.code, 200);
    // the start-up token is not a page either
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            None,
            Some(&json!({"type": "fav_list"}).to_string()),
        )
        .await;
    assert_ne!(r.code, 200, "reason: startup_token_reached {}", r.body);
    d.shutdown().await;

    // aibd again on the same data folder (an update or a restart): all still there
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    assert_eq!(
        history(&d, &cred).await,
        ["第二句", "第一句"],
        "reason: history_lost_on_restart"
    );
    let r = keep(&d, &cred, json!({"type": "fav_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let f = r.json["favorites"].as_array().unwrap();
    assert_eq!(f.len(), 2, "reason: favourites_lost_on_restart {}", r.body);
    // the order as moved: the seat's message was moved last
    assert_eq!(
        (
            f[0]["fav_id"].as_str(),
            f[0]["text"].as_str(),
            f[0]["tag"].as_str()
        ),
        (Some(own.as_str()), Some("改過的常用指令"), Some("常用")),
        "reason: edit_lost_on_restart {}",
        r.body
    );
    assert_eq!(
        (
            f[1]["fav_id"].as_str(),
            f[1]["text"].as_str(),
            f[1]["tag"].as_str()
        ),
        (Some(fav_id.as_str()), Some("常用指令"), Some("工作")),
        "reason: order_lost_on_restart {}",
        r.body
    );
    let r = keep(&d, &cred, json!({"type": "fav_cats_get"})).await;
    assert_eq!(
        r.json["cats"],
        json!(["常用", "工作"]),
        "reason: cats_lost_on_restart {}",
        r.body
    );
    let file =
        std::fs::read_to_string(harness::data_path(dir.path()).join("chat-keep.json")).unwrap();
    assert!(!file.contains(token), "reason: token_in_file");
    assert!(
        !file.contains("使用者頁送的"),
        "reason: user_page_send_kept"
    );
    d.shutdown().await;
}
