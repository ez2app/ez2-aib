#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! An open seat goes on with the persona it was last confirmed with (crate::seat_persona): its card
//! edited outside AIB, archived, or gone from the list used to leave it stopped at its next start,
//! also when aibd starts it by itself. A new seat is still refused, and the person's list says which
//! version a seat's conversation runs on. End to end on the fake claude: no account, no usage.
//!
//! PENDING SECURITY REVIEW (R17).

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon, Reply};
use serde_json::{json, Value};
use std::path::Path;

fn sha(text: &str) -> String {
    aibd::preview::sha256_hex(text.as_bytes())
}

/// The card's file, holding `text`.
fn write_card(root: &Path, text: &str) {
    let at = root.join("vault/lib/un0eba");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("角色.md"), text).unwrap();
}

/// The cards list, naming version `of` of the card (`None`: another persona only).
fn write_list(root: &Path, of: Option<&str>) {
    let mut cards = json!({"aaaaa1": {"uid": "aaaaa1", "display_name": "別人",
        "persona_sha": sha("別人")}});
    if let Some(text) = of {
        cards["un0eba"] = json!({"uid": "un0eba", "display_name": "企劃",
            "persona_sha": sha(text), "card_path_rel": "lib/un0eba/角色.md"});
    }
    let doc = json!({"schema_version": "aib-cards/v2",
        "source": {"vault_root": root.join("vault").to_str().unwrap()}, "cards": cards});
    std::fs::write(root.join("cards.json"), doc.to_string()).unwrap();
}

/// Stop the seat's session and restart the seat (`talk`: 重開's choice); the answer.
async fn restart(d: &Daemon, page: &str, seat: &str, talk: Option<&str>, n: usize) -> Reply {
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    for s in r.json["sessions"].as_array().unwrap() {
        if s["state"] == "running" {
            let at = format!("/api/v1/sessions/{}", s["id"].as_str().unwrap());
            d.call("DELETE", &at, None, None).await;
        }
    }
    let mut body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": format!("a{n}")});
    if let Some(t) = talk {
        body["talk"] = json!(t);
    }
    d.call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await
}

/// [`restart`] that must go well; the persona text its program was given.
async fn again(d: &Daemon, page: &str, seat: &str, cwd: &Path, n: usize) -> String {
    let r = restart(d, page, seat, None, n).await;
    assert_eq!(r.code, 200, "reason: left_stopped_{n} {}", r.body);
    given(cwd, n + 1)
}

/// The seat's permission, written as another act would write it.
fn set_mode(root: &Path, seat: &str, mode: &str) {
    let db = rusqlite::Connection::open(data_path(root).join("aibd.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
    let set = "UPDATE seat_meta SET mode = ?1 WHERE seat_id = ?2";
    assert_eq!(db.execute(set, [mode, seat]).unwrap(), 1);
}

/// The word after `flag` at the `n`th start.
fn after(cwd: &Path, n: usize, flag: &str) -> Option<String> {
    given(cwd, n);
    let log = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap();
    let l = log.lines().nth(n - 1).unwrap().split_once(' ').unwrap().1;
    let a: Vec<String> = serde_json::from_str(l).unwrap();
    a.iter().position(|w| w == flag).map(|i| a[i + 1].clone())
}

/// The rules file of the `n`th start.
fn given(cwd: &Path, n: usize) -> String {
    for _ in 0..100 {
        let log = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap_or_default();
        if let Some(l) = log.lines().nth(n - 1) {
            let a: Vec<String> = serde_json::from_str(l.split_once(' ').unwrap().1).unwrap();
            let i = a
                .iter()
                .position(|w| w == "--append-system-prompt-file")
                .unwrap();
            return std::fs::read_to_string(&a[i + 1]).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("reason: start_{n}_not_seen");
}

async fn used(d: &Daemon, seat: &str) -> Value {
    let r = d.call("GET", "/api/v1/seats", None, None).await;
    let rows = r.json["seats"].as_array().unwrap();
    let row = rows.iter().find(|s| s["seat_id"] == seat).unwrap();
    row["persona_used"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_seat_goes_on_with_the_persona_last_confirmed() {
    let (one, two) = ("一版\n## 紅線\n- 甲\n", "二版\n## 紅線\n- 乙\n");
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    write_card(dir.path(), one);
    write_list(dir.path(), Some(one));
    let page = d.page(true).await;
    let cwd = seat_dir(dir.path(), "s");
    let (seat, _) = d.open_as("claude", "safe", &cwd).await;
    assert!(given(&cwd, 1).ends_with(one));
    let v = used(&d, &seat).await;
    assert_eq!(v["sha"], sha(one), "reason: version_not_told {v}");
    assert_eq!(
        (&v["is_old"], &v["kept_why"]),
        (&json!(false), &Value::Null)
    );

    // edited outside: the version the list names goes on, the unseen words do not
    write_card(dir.path(), two);
    assert!(again(&d, &page, &seat, &cwd, 1).await.ends_with(one));
    let v = used(&d, &seat).await;
    assert_eq!(v["kept_why"], "persona_changed", "reason: not_said {v}");
    // a new seat is still refused
    let body = json!({"persona_uid": "un0eba", "provider": "claude", "mode": "safe",
        "cwd": cwd.to_str().unwrap()})
    .to_string();
    let open = || d.call("POST", "/api/v1/seats/open", None, Some(&body));
    let r = open().await;
    assert_eq!(r.code, 400, "reason: opened_on_an_unread_card {}", r.body);
    assert_eq!(r.json["reason"], "persona_changed");

    // confirmed: the list names the new version, and the seat is given it
    write_list(dir.path(), Some(two));
    let v = used(&d, &seat).await;
    assert_eq!(
        (&v["is_old"], &v["redline_changed"]),
        (&json!(true), &json!(true)),
        "reason: old_not_said {v}"
    );
    // claude kept the conversation: it goes on, with the version it began with (what aibd hands
    // over is new, what claude goes by is not)
    let store = aib_store::Store::open(&data_path(dir.path()).join("aibd.sqlite")).unwrap();
    let resume_id = || store.seat_meta(&seat).unwrap().unwrap().resume_id.unwrap();
    let conv = resume_id();
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let kept = aib_seatopen::claude_project_dir(&home.join(".claude"), cwd.to_str().unwrap());
    std::fs::create_dir_all(&kept).unwrap();
    let talk = kept.join(format!("{conv}.jsonl"));
    std::fs::write(&talk, "{}\n").unwrap();
    assert!(again(&d, &page, &seat, &cwd, 2).await.ends_with(two));
    let v = used(&d, &seat).await;
    assert_eq!(
        (&v["is_old"], &v["sha"], &v["kept_why"]),
        (&json!(true), &json!(sha(one)), &Value::Null),
        "reason: resumed_said_renewed {v}"
    );
    assert_eq!(after(&cwd, 3, "--resume").as_deref(), Some(conv.as_str()));

    // 全新開: a new conversation begins with the card as it is, and the old one is remembered
    let r = restart(&d, &page, &seat, Some("new"), 3).await;
    assert_eq!(r.code, 200, "reason: not_started_anew {}", r.body);
    let new = after(&cwd, 4, "--session-id").expect("reason: not_a_new_conversation");
    assert_ne!(new, conv, "reason: the_same_conversation");
    assert_eq!(resume_id(), new, "reason: not_kept");
    let v = used(&d, &seat).await;
    assert_eq!(
        (&v["is_old"], &v["can_go_back"]),
        (&json!(false), &json!(1)),
        "reason: new_talk {v}"
    );
    // back to the old one, with the version it began with
    let r = restart(&d, &page, &seat, Some("back"), 4).await;
    assert_eq!(r.code, 200, "reason: not_gone_back {}", r.body);
    assert_eq!(after(&cwd, 5, "--resume").as_deref(), Some(conv.as_str()));
    assert_eq!(resume_id(), conv);
    let v = used(&d, &seat).await;
    assert_eq!(
        (&v["is_old"], &v["sha"]),
        (&json!(true), &json!(sha(one))),
        "reason: back_said_new {v}"
    );
    // the one left now is not on disk (it never had a turn): refused, nothing changed or started
    let r = restart(&d, &page, &seat, Some("back"), 5).await;
    assert_eq!(r.code, 409, "reason: another_talk_in_its_place {}", r.body);
    assert!(r.body.contains("conversation_gone"), "{}", r.body);
    assert_eq!(resume_id(), conv, "reason: refused_but_changed");
    let r = restart(&d, &page, &seat, Some("old"), 5).await;
    assert_eq!(r.code, 400, "reason: a_word_not_known {}", r.body);
    std::fs::remove_file(&talk).unwrap();

    // archived: no new seat, and the open one goes on (a new conversation of the same id)
    let db = aib_store::MessageDb::open(&data_path(dir.path()).join(aib_store::MESSAGES_FILE));
    db.unwrap()
        .archive_add(aib_store::ArchivedItem {
            kind: "persona".into(),
            uid: "un0eba".into(),
            archived_at: 1,
            keep_until: None,
            reason: "archive".into(),
            batch_id: None,
            copy_dir: None,
            sha256: None,
            restored_at: None,
        })
        .unwrap();
    assert_eq!(open().await.json["reason"], "persona_archived");
    assert!(again(&d, &page, &seat, &cwd, 5).await.ends_with(two));

    let v = used(&d, &seat).await;
    assert_eq!(v["kept_why"], "persona_archived", "reason: not_said {v}");
    // but a seat that manages a site goes on with no persona that is not as confirmed (every
    // kind of seat with every way: crate::seat_persona's own test; a host's needs a host here)
    set_mode(dir.path(), &seat, "site");
    let r = restart(&d, &page, &seat, None, 60).await;
    assert_eq!(r.code, 409, "reason: went_on {}", r.body);
    let said = r.body.contains("persona_missing");
    assert!(said, "reason: past_the_persona {}", r.body);
    set_mode(dir.path(), &seat, "safe");

    // gone from the list, and a list that cannot be read
    write_list(dir.path(), None);
    assert!(again(&d, &page, &seat, &cwd, 6).await.ends_with(two));
    let v = used(&d, &seat).await;
    assert_eq!(v["kept_why"], "persona_missing", "reason: gone_not_said");
    assert_eq!(v["is_old"], Value::Null, "reason: a_guessed_version {v}");
    std::fs::write(dir.path().join("cards.json"), "{").unwrap();
    assert!(again(&d, &page, &seat, &cwd, 7).await.ends_with(two));
    let v = used(&d, &seat).await;
    assert_eq!(v["kept_why"], "persona_source_unavailable");
    let ev = d.call("GET", "/api/v1/events?cursor=0", None, None).await;
    assert_eq!(
        ev.body.matches("\"seat.persona_kept\"").count(),
        4,
        "reason: not_in_the_journal"
    );
    d.shutdown().await;
}
