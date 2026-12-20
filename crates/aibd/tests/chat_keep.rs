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
use sha2::{Digest, Sha256};

/// `cred` as a pairing carried over an update (as slots_guard.rs puts one): read by the next start.
fn put_carry(dir: &std::path::Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let path = aibd::pair_carry::path(&harness::data_path(dir));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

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
        "fav_pin_order",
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
    // r9-2: an abbreviation and a pin, and the pinned order
    let r = keep(
        &d,
        &cred,
        json!({"type": "fav_edit", "fav_id": own, "abbr": " 常 ", "pinned": true}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    let r = keep(&d, &cred, json!({"type": "fav_pin_order", "order": [own]})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["pinned"][0]["pin_order"], 1, "{}", r.body);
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
        json!({"type": "fav_tag", "fav_id": fav_id, "tag": "x"}),
        json!({"type": "send_history_delete", "all": true}),
        json!({"type": "fav_edit", "fav_id": fav_id, "tag": "x"}),
        json!({"type": "fav_move", "fav_id": fav_id}),
        json!({"type": "fav_cats_get"}),
        json!({"type": "fav_cats_set", "cats": []}),
        json!({"type": "fav_pin_order", "order": []}),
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
    let later = d.page(true).await; // carried over the restart below
    d.shutdown().await;
    put_carry(dir.path(), &later);

    // aibd again on the same data folder (an update or a restart): all still there
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    // a pairing carried over the update reads nothing and says so (5b560 12-09 L2 b): not page_only
    for body in [
        json!({"type": "fav_list"}),
        json!({"type": "send_history_list"}),
        json!({"type": "fav_add", "text": "帶過來的配對"}),
    ] {
        let r = keep(&d, &later, body.clone()).await;
        assert_eq!(
            (r.code, r.json["code"].as_str()),
            (403, Some("pair_carried")),
            "reason: carried_pair_reached {body} {}",
            r.body
        );
    }
    // its send to a safe seat still goes (what a carried pairing may do), and is not kept
    let (seat2, _) = d.open("safe", &seat_dir(dir.path(), "seat2")).await;
    let sent = d.act(Some(&later), &seat2, "帶過來的配對送的").await;
    assert_eq!(sent.code, 200, "{}", sent.body);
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
    assert_eq!(
        (
            f[0]["abbr"].as_str(),
            f[0]["pinned"].as_bool(),
            f[0]["pin_order"].as_u64()
        ),
        (Some("常"), Some(true), Some(1)),
        "reason: pin_lost_on_restart {}",
        r.body
    );
    assert_eq!(
        (
            f[1]["abbr"].as_str(),
            f[1]["pinned"].as_bool(),
            f[1]["pin_order"].is_null()
        ),
        (Some(""), Some(false), true),
        "reason: unpinned_shape {}",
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
    assert!(
        !file.contains("帶過來的配對送的"),
        "reason: carried_send_kept"
    );
    d.shutdown().await;
}

/// DESIGN-sent-count-autofav r1 (9ad07 12-17): the answer to a person's send says what the sent
/// history counted; one idem_key counts once; a bad idem_key is refused before anything is sent;
/// the list gives the count and the seat it went to.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_is_counted_once_per_idem_key_and_the_answer_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "seat")).await;
    let cred = d.page(true).await;
    let send =
        |k: &str| json!({"type": "seat_input", "seat_id": seat, "text": "再跑一次", "idem_key": k});
    let r = keep(&d, &cred, send("k-1")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["history"]["count"], 1,
        "reason: answer_no_count {}",
        r.body
    );
    assert_eq!(r.json["history"]["auto_fav_added"], false, "{}", r.body);
    // the page sent it again with the same idem_key: not counted twice
    let r = keep(&d, &cred, send("k-1")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert!(
        r.json["history"].is_null(),
        "reason: idem_counted_twice {}",
        r.body
    );
    let r = keep(&d, &cred, send("k-2")).await;
    assert_eq!(
        r.json["history"]["count"], 2,
        "reason: idem_counted_twice {}",
        r.body
    );
    // no idem_key: counted as before
    let r = d.act(Some(&cred), &seat, "再跑一次").await;
    assert_eq!(
        r.json["history"]["count"], 3,
        "reason: send_not_counted {}",
        r.body
    );
    for bad in [
        json!(""),
        json!("有 空白"),
        json!(7),
        json!("x".repeat(129)),
    ] {
        let r = keep(
            &d,
            &cred,
            json!({"type": "seat_input", "seat_id": seat, "text": "不該送出", "idem_key": bad}),
        )
        .await;
        assert_eq!(r.code, 400, "reason: bad_idem_key_taken {}", r.body);
    }
    let r = keep(&d, &cred, json!({"type": "send_history_list"})).await;
    let rows = r.json["history"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        1,
        "reason: same_sentence_two_entries {}",
        r.body
    );
    assert_eq!(rows[0]["count"], 3, "{}", r.body);
    assert_eq!(
        rows[0]["to"],
        seat.as_str(),
        "reason: to_not_kept {}",
        r.body
    );
    d.shutdown().await;
}
