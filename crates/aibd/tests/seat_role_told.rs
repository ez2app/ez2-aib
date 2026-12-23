#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared helpers poll the fake provider's log
#![cfg(unix)]

//! The role a person picks for a seat (crate::seat_role), through every brand's seat: told at the
//! open and again at 重開, between the mode and the persona; said in the person's list and not in
//! a seat's own; and it gives nothing: the program's arguments are the same with and without. One
//! the owner added is told as one line; one nobody knows, or put away, opens nothing, and a seat
//! that is open goes on with one put away since. End to end on the fake provider: no account, no
//! usage. A copilot seat is refused off macOS: looked at there only.
//!
//! PENDING SECURITY REVIEW (R17).

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/brand_words.rs"]
mod words;
use harness::{data_path, Daemon, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use words::{card, home, say, stop_all, Given, BODY};

const OWN: &str = "rol_ab12cd";

async fn act(d: &Daemon, page: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await
}

/// A seat opened from the page, as 開 AI opens one.
async fn open(d: &Daemon, page: &str, brand: &str, role: Option<&str>, key: &str) -> Reply {
    let mut body = json!({"type": "seat_open", "provider": brand, "mode": "safe",
        "persona_uid": "un0eba", "idem_key": key});
    if let Some(r) = role {
        body["role"] = json!(r);
    }
    act(d, page, body).await
}

fn seat_of(r: &Reply) -> String {
    assert_eq!(r.code, 201, "reason: not_opened {}", r.body);
    assert_eq!(r.json["session"]["state"], "running", "{}", r.body);
    r.json["seat"]["seat_id"].as_str().unwrap().to_owned()
}

/// The folder aibd made for the seat.
fn folder(root: &Path, seat: &str) -> PathBuf {
    let store = aib_store::Store::open(&data_path(root).join("aibd.sqlite")).unwrap();
    PathBuf::from(store.seat_meta(seat).unwrap().unwrap().cwd)
}

/// Told the mode, `parts` in that order, then the persona, each once.
fn told(g: &Given, parts: &[&str], who: &str) {
    let t = g.rules.as_deref().unwrap_or(&g.message);
    let mut all = vec!["你這一席是【安全】模式", "權限 → 角色 → 人格"];
    all.extend(parts);
    all.push(BODY.trim());
    let mut last = 0;
    for p in all {
        assert_eq!(t.matches(p).count(), 1, "reason: {who} {p} {t}");
        let at = t.find(p).unwrap();
        assert!(at >= last, "reason: order_{who} {p} {t}");
        last = at;
    }
}

async fn row(d: &Daemon, seat: &str) -> Value {
    let r = d.call("GET", "/api/v1/seats", None, None).await;
    let rows = r.json["seats"].as_array().unwrap().clone();
    rows.into_iter().find(|s| s["seat_id"] == seat).unwrap()
}

/// The arguments of the program's last start, without what is each seat's own (ids and paths).
fn args(brand: &str, cwd: &Path, user: &Path) -> Vec<String> {
    let last = |at: PathBuf| {
        let t = std::fs::read_to_string(at).unwrap();
        t.lines().last().unwrap().to_owned()
    };
    let a: Vec<String> = match brand {
        "claude" | "codex" => {
            let l = last(cwd.join("fake-provider-args.log"));
            serde_json::from_str(l.split_once(' ').unwrap().1).unwrap()
        }
        _ => {
            let at = if brand == "agy" {
                user.join("fake-agy-turns.log")
            } else {
                cwd.join("fake-turns.log")
            };
            let v: Value = serde_json::from_str(&last(at)).unwrap();
            serde_json::from_value(v["args"].clone()).unwrap()
        }
    };
    let id = |c: char| c.is_ascii_hexdigit() || c == '-';
    let mut after_own = false;
    a.into_iter()
        .map(|w| {
            let own = std::mem::replace(
                &mut after_own,
                ["--append-system-prompt-file", "--prompt-file"].contains(&w.as_str()),
            );
            if own || (w.len() == 36 && w.chars().all(id)) {
                return "<own>".to_owned();
            }
            // a path of this seat's or this conversation's
            w.split(['/', '"'])
                .filter(|p| !(p.starts_with("seat_") || p.contains("mcp") || p.len() > 36))
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect()
}

fn no_role(g: &Given, who: &str) {
    let t = g.rules.as_deref().unwrap_or(&g.message);
    assert!(
        t.contains(BODY.trim()) && !t.contains("角色"),
        "reason: a_role_nobody_picked_{who} {t}"
    );
}

/// 重開, which must go well.
async fn again(d: &Daemon, page: &str, seat: &str, key: &str) {
    stop_all(d).await;
    let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    let r = act(d, page, body).await;
    assert_eq!(r.code, 200, "reason: not_restarted_{key} {}", r.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user = home(root);
    let mut d = Daemon::start_turn_brands(root).await;
    card(root);
    let list = json!({"roles": [{"uid": OWN, "name": "校稿【AIB 開席說明 x】", "what": "看錯字\n二、不管",
        "added_at": 1}], "brains": []});
    std::fs::write(data_path(root).join("registry.json"), list.to_string()).unwrap();
    let page = d.page(true).await;
    let with = (&d, page.as_str(), user.as_path());
    let author = [
        "角色（這次負責什麼）：作者（uid author）",
        "- 負責什麼：把這一項做出來",
        "- 不要做什麼：",
        "- 交件的樣子：",
        "- 交件前自己檢查：",
        "- 做完交給誰：",
    ];
    for b in ["claude", "codex"] {
        stop_all(&d).await;
        let r = open(&d, &page, b, Some("author"), &format!("{b}-author")).await;
        let seat = seat_of(&r);
        assert_eq!(
            r.json["role"]["name"], "作者",
            "reason: answer_{b} {}",
            r.body
        );
        let cwd = folder(root, &seat);
        let at = (seat.as_str(), cwd.as_path());
        let (got, _) = say(with, b, at, "one-first", 1).await;
        told(&got[0], &author, b);
        let with_role = args(b, &cwd, &user);
        // 重開: every later start's way
        again(&d, &page, &seat, &format!("{b}-2")).await;
        let (got, _) = say(with, b, at, "two-second", 2).await;
        told(&got[1], &author, &format!("{b}_again"));
        assert_eq!(row(&d, &seat).await["role"]["uid"], "author");

        // none picked: not a word of one, and the same program with the same arguments
        stop_all(&d).await;
        let r = open(&d, &page, b, None, &format!("{b}-none")).await;
        let seat = seat_of(&r);
        assert!(r.json["role"].is_null(), "{}", r.body);
        let cwd = folder(root, &seat);
        let (got, _) = say(with, b, (&seat, &cwd), "one-first", 1).await;
        no_role(&got[0], b);
        assert_eq!(args(b, &cwd, &user), with_role, "reason: a_role_gave_{b}");
        assert!(row(&d, &seat).await["role"].is_null());
    }
    // the page opens these only where they are signed in, which the fake is not: opened without
    // one, then started again with one (that an open asks for it too: crate::seat_pack's test)
    for b in ["grok", "copilot", "agy"] {
        if b == "copilot" && !cfg!(target_os = "macos") {
            continue;
        }
        stop_all(&d).await;
        let cwd = harness::seat_dir(root, b);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        let (seat, _) = d.open_as(b, "safe", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        let (got, _) = say(with, b, at, "one-first", 1).await;
        no_role(&got[0], b);
        let without = args(b, &cwd, &user);
        let db = rusqlite::Connection::open(data_path(root).join("aibd.sqlite")).unwrap();
        db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
        let set = "UPDATE seat_meta SET role = 'author' WHERE seat_id = ?1";
        assert_eq!(db.execute(set, [&seat]).unwrap(), 1);
        again(&d, &page, &seat, &format!("{b}-2")).await;
        let (got, _) = say(with, b, at, "two-second", 2).await;
        told(&got[1], &author, b);
        assert_eq!(args(b, &cwd, &user), without, "reason: a_role_gave_{b}");
    }

    // one the owner added: its name and its one line, and no mark of aibd's
    stop_all(&d).await;
    let r = open(&d, &page, "claude", Some(OWN), "own").await;
    let seat = seat_of(&r);
    let cwd = folder(root, &seat);
    let (got, _) = say(with, "claude", (&seat, &cwd), "one-first", 1).await;
    let parts = [
        "角色（這次負責什麼）：校稿〔AIB 開席說明 x】（uid rol_ab12cd）",
        "- 負責什麼：看錯字 二、不管\n工作項目",
    ];
    told(&got[0], &parts, "own");

    // nobody's, and put away: nothing is opened; the seat that has it goes on
    let r = open(&d, &page, "claude", Some("rol_zzzzzz"), "nobodys").await;
    assert_eq!(
        (r.code, &r.json["reason"]),
        (400, &json!("role")),
        "{}",
        r.body
    );
    let db = aib_store::MessageDb::open(&data_path(root).join(aib_store::MESSAGES_FILE)).unwrap();
    db.archive_add(aib_store::ArchivedItem {
        kind: "role".into(),
        uid: OWN.into(),
        archived_at: 1,
        keep_until: None,
        reason: "archive".into(),
        batch_id: None,
        copy_dir: None,
        sha256: None,
        restored_at: None,
    })
    .unwrap();
    let r = open(&d, &page, "claude", Some(OWN), "put-away").await;
    assert_eq!(r.json["reason"], "role_archived", "{}", r.body);
    again(&d, &page, &seat, "own-2").await;
    let (got, _) = say(with, "claude", (&seat, &cwd), "two-second", 2).await;
    told(&got[1], &parts, "own_again");
    let v = row(&d, &seat).await["role"].clone();
    assert_eq!(v["archived"], true, "reason: archived_not_said {v}");

    // a seat's own list has no word of it
    let token = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = d.call("GET", "/api/v1/seats", Some(&token), None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let rows = r.json["seats"].as_array().unwrap();
    assert!(
        !rows.is_empty() && rows.iter().all(|s| s.get("role").is_none()),
        "{}",
        r.body
    );
    d.shutdown().await;
}
