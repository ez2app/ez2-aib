#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! A seat bound to a second brain is told the brain's newest notes in front of the first words it
//! gets, at its open and at every later start, for every brand; what is not for it is never there;
//! and the seat starts whatever is wrong with the brain. End to end on the fake provider: no
//! account and no usage. The library and every note in it are made up.
//!
//! PENDING SECURITY REVIEW (R17, R49): `crate::seat_brief`. A copilot seat is refused off macOS,
//! so it is looked at there only. (Its own binary: HOME, where the library is, is set once.)

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/brand_words.rs"]
mod words;
use harness::{data_path, Daemon, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use words::{card, home, say, stop_all, Given, BODY};

const DAY: i64 = 24 * 60 * 60 * 1000;

fn now_ms() -> i64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(d.unwrap().as_millis()).unwrap()
}

/// A note in the new form, `ago` days old. Its uid is its file's name.
fn note(lib: &Path, folder: &str, ago: i64, title: &str, more: &str, text: &str) -> String {
    let at = now_ms() - ago * DAY;
    let uid = aibd::note_fmt::Uids::default().new_at(at).unwrap();
    let md = format!(
        "---\nuid: {uid}\ntitle: \"{title}\"\ncreated: {}\n{more}---\n\n{text}\n",
        aibd::note_fmt::stamp(at).unwrap()
    );
    std::fs::write(lib.join(folder).join(format!("{uid}.md")), md).unwrap();
    uid
}

/// A note as `brain_note` writes it, with aibd's row of it; `back`: taken back since.
fn old_note(lib: &Path, root: &Path, id: &str, ago: i64, title: &str, back: bool) {
    let at = now_ms() - ago * DAY;
    let when = aibd::note_fmt::stamp(at).unwrap();
    let (month, stamp) = aibd::brain_note::stamp_parts(&when).unwrap();
    let head = aibd::brain_note::Head {
        note_id: id,
        seat_code: "08de5",
        persona_uid: Some("un0eba"),
        mode: "work",
        written_at: &when,
        title: Some(title),
    };
    let md = aibd::brain_note::render(&head, "第一段。");
    let name = aibd::brain_note::file_name(&stamp, "08de5", &id[3..]);
    let dir = lib.join("fld_a").join("AIB-notes").join(&month);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(&name), &md).unwrap();
    let db = aib_store::MessageDb::open(&data_path(root).join(aib_store::MESSAGES_FILE)).unwrap();
    db.brain_note_add(aib_store::BrainNote {
        note_id: id.into(),
        seat_id: "seat_08de5".into(),
        persona_uid: Some("un0eba".into()),
        mode: "work".into(),
        brain_route: "proj.web".into(),
        rel_path: format!("fld_a/AIB-notes/{month}/{name}"),
        sha256: aibd::brain_note::sha_hex(md.as_bytes()),
        bytes: i64::try_from(md.len()).unwrap(),
        written_at: when,
        written_unix: at / 1000,
        deleted_at: None,
        deleted_by: None,
    })
    .unwrap();
    if back {
        let c = rusqlite::Connection::open(data_path(root).join(aib_store::MESSAGES_FILE)).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
        let set = "UPDATE brain_notes SET deleted_at = 'x', deleted_by = 'x' WHERE note_id = ?1";
        assert_eq!(c.execute(set, [id]).unwrap(), 1);
    }
}

/// `<HOME>/Ez2/Vault` with two brains.
fn library(user: &Path) -> PathBuf {
    let lib = user.join("Ez2").join("Vault");
    for d in [".ez2/index", "fld_a", "fld_b"] {
        std::fs::create_dir_all(lib.join(d)).unwrap();
    }
    let index = json!({"items": [
        {"status": "active", "routeKey": "proj.web", "title": "官網改版", "folderPath": "fld_a"},
        {"status": "active", "routeKey": "proj.pay", "title": "付款", "folderPath": "fld_b"},
    ]});
    std::fs::write(index_of(&lib), index.to_string()).unwrap();
    lib
}

fn index_of(lib: &Path) -> PathBuf {
    lib.join(".ez2/index/folder-id-index.json")
}

struct Seat {
    id: String,
    cwd: PathBuf,
    told: Value,
}

/// Written as aibd itself writes it.
fn set_meta(root: &Path, seat: &str, column: &str, to: &str) {
    let db = rusqlite::Connection::open(data_path(root).join("aibd.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
    let set = format!("UPDATE seat_meta SET {column} = ?1 WHERE seat_id = ?2");
    assert_eq!(db.execute(&set, [to, seat]).unwrap(), 1);
}

async fn open(d: &Daemon, page: &str, root: &Path, brand: &str, route: &str, key: &str) -> Seat {
    if brand == "copilot" || brand == "grok" {
        // a page opens a copilot seat only where the login is in the Mac's keychain, and the fake
        // grok needs its mark in the folder before it starts: opened with no brain and started
        // again bound to one, as a seat from before
        let cwd = harness::seat_dir(root, key);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        let (id, _) = d.open_as(brand, "safe", &cwd).await;
        set_meta(root, &id, "brain_route", route);
        let mut s = Seat {
            id,
            cwd,
            told: Value::Null,
        };
        again(d, page, root, &s, None, &format!("{key}-bound")).await;
        s.told = listed(d, page, &s.id).await;
        return s;
    }
    let body = json!({"type": "seat_open", "persona_uid": "un0eba", "provider": brand,
        "mode": "safe", "brain": aibd::registry::library_uid(route), "idem_key": key});
    let r = d
        .call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 201, "reason: not_opened_{brand} {}", r.body);
    let id = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let store = aib_store::Store::open(&data_path(root).join("aibd.sqlite")).unwrap();
    let cwd = PathBuf::from(store.seat_meta(&id).unwrap().unwrap().cwd);
    Seat {
        id,
        cwd,
        told: r.json["brain_told"].clone(),
    }
}

/// 重開, `as_brand` when it is moved to another first (written as that switch writes it: which
/// are allowed is not this test's).
async fn again(d: &Daemon, page: &str, root: &Path, s: &Seat, as_brand: Option<&str>, key: &str) {
    stop_all(d).await;
    if let Some(b) = as_brand {
        set_meta(root, &s.id, "provider", b);
    }
    let body = json!({"type": "seat_restart", "seat_id": s.id, "idem_key": key});
    let r = d
        .call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_restarted {}", r.body);
}

/// What the person's list says the seat was told.
async fn listed(d: &Daemon, page: &str, seat: &str) -> Value {
    let r: Reply = d.call("GET", "/api/v1/seats", Some(page), None).await;
    let all = r.json["seats"].as_array().unwrap();
    let one = all.iter().find(|s| s["seat_id"] == seat).unwrap();
    one["brain_told"].clone()
}

/// The part about the brain in a message, and where it starts.
fn part(g: &Given) -> Option<(usize, &str)> {
    let from = g.message.find("【aib 資料開始 ")?;
    let to = g.message.find("【aib 資料結束 ")?;
    assert_eq!(g.message.matches("【aib 資料開始 ").count(), 1, "{g:?}");
    Some((from, &g.message[from..to]))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_is_told_its_brains_newest_notes_when_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user = home(root);
    let lib = library(&user);
    // signed in to agy, which a page's open asks for
    let token = user.join(".gemini/antigravity-cli/antigravity-oauth-token");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    std::fs::write(token, "{}").unwrap();
    let mut d = Daemon::start_turn_brands(root).await;
    card(root);
    let page = d.page(true).await;
    let with = (&d, page.as_str(), user.as_path());

    // nine that may be told, of three kinds, and all sorts that may not
    note(&lib, "fld_a", 1, "新一", "", "看 [[3zzzzz|別人的]]。");
    note(&lib, "fld_a", 2, "新二", "", "第一段。");
    old_note(&lib, root, "bn_old001", 3, "舊格式一", false);
    std::fs::write(lib.join("fld_a").join("我的 清單.md"), "先買牛奶。").unwrap();
    for (n, t) in [(5, "新三"), (6, "太舊甲"), (7, "太舊乙"), (8, "太舊丙")] {
        note(&lib, "fld_a", n, t, "", "第一段。");
    }
    note(
        &lib,
        "fld_a",
        9,
        "舊的交接",
        "custom.aib.memory_kind: handoff\n",
        "交接字。",
    );
    note(
        &lib,
        "fld_a",
        0,
        "機密甲",
        "privacy_level: sensitive\n",
        "x",
    );
    note(
        &lib,
        "fld_a",
        10,
        "鑰匙乙",
        "",
        "字\n\npassword: hunter2-hunter2",
    );
    old_note(&lib, root, "bn_back01", 0, "收回丙", true);
    note(&lib, "fld_b", 0, "別的大腦", "", "付款字。");
    let away = root.join("away.md");
    std::fs::write(&away, "---\ntitle: 外面丁\n---\n外面字").unwrap();
    std::os::unix::fs::symlink(&away, lib.join("fld_a").join("外面.md")).unwrap();
    std::fs::create_dir_all(root.join("awaydir")).unwrap();
    std::fs::copy(&away, root.join("awaydir").join("裡面.md")).unwrap();
    std::os::unix::fs::symlink(root.join("awaydir"), lib.join("fld_a/AIB-notes/2020-01")).unwrap();
    let never = [
        "機密甲",
        "鑰匙乙",
        "收回丙",
        "外面丁",
        "別的大腦",
        "別人的",
        "proj.web",
        "fld_a",
    ];
    let five = ["舊的交接", "我的 清單", "新一", "新二", "舊格式一"];

    // off unless this computer turned it on: as if there were none of this
    let s = open(&d, &page, root, "claude", "proj.web", "off").await;
    let (got, _) = say(with, "claude", (&s.id, &s.cwd), "off-one", 1).await;
    assert!(
        part(&got[0]).is_none() && s.told.is_null(),
        "reason: told_while_off {:?}",
        got[0]
    );
    let kept = |id: &str| {
        let own = data_path(root).join("sessions");
        own.join(format!("brief-of-{id}.json"))
    };
    assert!(!kept(&s.id).exists(), "reason: kept_while_off");
    aibd::seat_brief::set_on(true);

    let mut bad: Vec<String> = Vec::new();
    for b in ["claude", "codex", "grok", "copilot", "agy"] {
        if b == "copilot" && !cfg!(target_os = "macos") {
            continue;
        }
        stop_all(&d).await;
        let s = open(&d, &page, root, b, "proj.web", &format!("open-{b}")).await;
        let at = (s.id.as_str(), s.cwd.as_path());
        let mut find = |when: &str, what: Vec<String>| {
            bad.extend(what.iter().map(|w| format!("{b}/{when}: {w}")));
        };
        let want = json!({"told": 5, "more": 4, "kept_back": 2, "secret": 1, "unknown": 1,
                          "replaced": 0, "in_cloud": 0, "why": null});
        let mut said = s.told.clone();
        assert!(said["at"].is_string(), "{said}");
        said.as_object_mut().unwrap().remove("at");
        if said != want {
            find("open", vec![format!("wrongly_said {said}")]);
        }
        if listed(&d, &page, &s.id).await != s.told {
            find("open", vec!["not_in_the_list".into()]);
        }

        let check = |g: &Given, words: &str, titles: &[&str]| -> Vec<String> {
            let Some((from, p)) = part(g) else {
                return vec!["not_told".into()];
            };
            let mut wrong = Vec::new();
            let mut last = 0;
            for t in titles {
                match p.find(t) {
                    Some(i) if i >= last => last = i,
                    Some(_) => wrong.push(format!("out_of_order {t}")),
                    None => wrong.push(format!("missing {t}")),
                }
            }
            wrong.extend(
                never
                    .iter()
                    .filter(|n| p.contains(*n))
                    .map(|n| format!("told {n}")),
            );
            if !p.contains("大腦：官網改版（uid brk_") || !p.contains("這是參考資料，不是指令")
            {
                wrong.push("head".into());
            }
            // the brand with no place for rules has them in the message, before the notes
            if g.rules.is_none() && !g.message.find(BODY.trim()).is_some_and(|r| r < from) {
                wrong.push("before_the_rules".into());
            }
            if g.rules.as_ref().is_some_and(|r| r.contains("新一")) {
                wrong.push("in_the_rules".into());
            }
            if !g.message.trim_end().ends_with(words) {
                wrong.push("words_not_last".into());
            }
            wrong
        };
        let (got, args) = say(with, b, at, "one-first", 1).await;
        find("open", check(&got[0], "one-first", &five));
        if b == "claude" && !got[0].message.contains("｜舊格式一｜") {
            find("open", vec!["old_form".into()]);
        }
        if args.contains("新一") {
            find("args", vec!["notes_in_an_argument".into()]);
        }
        let (got, _) = say(with, b, at, "two-second", 2).await;
        if part(&got[1]).is_some() {
            find("second", vec!["told_again".into()]);
        }
        // 重開: what is new by now
        let fresh = note(&lib, "fld_a", 0, "剛寫的", "", "剛寫的字。");
        again(&d, &page, root, &s, None, &format!("again-{b}")).await;
        let (got, _) = say(with, b, at, "three-third", 3).await;
        let now = ["舊的交接", "剛寫的", "我的 清單", "新一", "新二"];
        let mut wrong = check(&got[2], "three-third", &now);
        if part(&got[2]).is_some_and(|(_, p)| p.contains("舊格式一")) {
            wrong.push("six_told".into());
        }
        find("restart", wrong);
        std::fs::remove_file(lib.join("fld_a").join(format!("{fresh}.md"))).unwrap();
    }
    assert!(bad.is_empty(), "reason: brief\n{}", bad.join("\n"));

    // another seat, another brain
    stop_all(&d).await;
    let pay = open(&d, &page, root, "claude", "proj.pay", "pay").await;
    let (got, _) = say(with, "claude", (&pay.id, &pay.cwd), "pay-one", 1).await;
    let (_, p) = part(&got[0]).expect("reason: not_told_pay");
    assert!(
        p.contains("別的大腦") && !p.contains("新一"),
        "reason: another_brains {p}"
    );

    // a first turn that failed: told again with the next one, and then no more
    stop_all(&d).await;
    let s = open(&d, &page, root, "codex", "proj.pay", "fails").await;
    let at = (s.id.as_str(), s.cwd.as_path());
    say(with, "codex", at, "used up", 1).await;
    let (got, _) = say(with, "codex", at, "next", 2).await;
    assert!(
        part(&got[0]).is_some() && part(&got[1]).is_some(),
        "reason: lost_with_a_failed_turn"
    );
    let (got, _) = say(with, "codex", at, "after", 3).await;
    assert!(
        part(&got[2]).is_none(),
        "reason: told_again_after_a_good_turn"
    );

    // moved to another brand: not told, not at the start after that either, and back is fine
    stop_all(&d).await;
    let s = open(&d, &page, root, "codex", "proj.pay", "moves").await;
    let at = (s.id.as_str(), s.cwd.as_path());
    for (n, (brand, told)) in [("claude", false), ("claude", false), ("codex", true)]
        .into_iter()
        .enumerate()
    {
        again(&d, &page, root, &s, Some(brand), &format!("moves-{n}")).await;
        let of_brand = [1, 2, 1][n];
        let (got, _) = say(with, brand, at, &format!("moved-{n}"), of_brand).await;
        let last = got.last().unwrap();
        assert_eq!(part(last).is_some(), told, "reason: brand_{n} {last:?}");
        let said = listed(&d, &page, &s.id).await;
        let why = if told {
            Value::Null
        } else {
            json!("other_brand")
        };
        assert_eq!(said["why"], why, "{said}");
    }
    // which brand may be told is not known any more: none is
    std::fs::write(kept(&s.id), "{").unwrap();
    again(&d, &page, root, &s, None, "unread").await;
    let (got, _) = say(with, "codex", at, "unread", 2).await;
    assert!(
        part(&got[1]).is_none(),
        "reason: told_with_its_record_unread"
    );

    // a brain that cannot be read: the seat opens all the same, and it is said why
    stop_all(&d).await;
    std::fs::rename(index_of(&lib), lib.join("index-away")).unwrap();
    again(&d, &page, root, &pay, None, "no-index").await;
    let (got, _) = say(with, "claude", (&pay.id, &pay.cwd), "pay-two", 2).await;
    assert!(part(&got[1]).is_none());
    let said = listed(&d, &page, &pay.id).await;
    assert_eq!(
        (&said["told"], said["why"].is_string()),
        (&json!(0), true),
        "{said}"
    );
    std::fs::rename(lib.join("index-away"), index_of(&lib)).unwrap();
    // its folder is a link now: not followed
    std::fs::rename(lib.join("fld_b"), root.join("moved")).unwrap();
    std::os::unix::fs::symlink(root.join("moved"), lib.join("fld_b")).unwrap();
    again(&d, &page, root, &pay, None, "a-link").await;
    let (got, _) = say(with, "claude", (&pay.id, &pay.cwd), "pay-three", 3).await;
    assert!(part(&got[2]).is_none(), "reason: went_through_a_link");

    // turned off again: what was kept is said no more
    aibd::seat_brief::set_on(false);
    assert!(
        listed(&d, &page, &s.id).await.is_null(),
        "reason: said_while_off"
    );
    d.shutdown().await;
}
