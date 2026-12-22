#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A seat whose permission is raised for a time is not told its brain's newest notes
//! (`crate::seat_brief`, security review pending): not at the start that raises it, not at one
//! while it is raised, though a note came in between; once it is back it is told again. End to end
//! on the fake provider; the library and its notes are made up.
//!
//! One test in its own binary: the owner, the raises and HOME are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{work_dir, Daemon};
use owner::{
    act, data_of, keep_conversation, open_raise, raise, say, settled, texts, until_mode,
    until_raise, Owner,
};
use serde_json::{json, Value};
use std::path::Path;

const BRIEF: &str = "【aib 資料開始 ";

fn note(brain: &Path, title: &str, ago_s: i64) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let at = i64::try_from(now.unwrap().as_millis()).unwrap() - ago_s * 1000;
    let uid = aibd::note_fmt::Uids::default().new_at(at).unwrap();
    let when = aibd::note_fmt::stamp(at).unwrap();
    let md = format!("---\nuid: {uid}\ntitle: \"{title}\"\ncreated: {when}\n---\n\n字。\n");
    std::fs::write(brain.join(format!("{uid}.md")), md).unwrap();
}

async fn told(d: &Daemon, page: &str, seat: &str) -> Value {
    let r = d.call("GET", "/api/v1/seats", Some(page), None).await;
    let all = r.json["seats"].as_array().unwrap();
    let one = all.iter().find(|s| s["seat_id"] == seat).unwrap();
    one["brain_told"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raised_seat_is_not_told_its_brains_notes_until_it_is_back() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let claude = root.join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let cwd = work_dir(root, "a");
    let mut d = Daemon::start(root).await;
    aibd::seat_input::set_dgrs_input(true);
    aibd::seat_brief::set_on(true);
    // the harness set HOME; the library is under it
    let lib = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join("Ez2/Vault");
    std::fs::create_dir_all(lib.join(".ez2/index")).unwrap();
    std::fs::create_dir_all(lib.join("fld_a")).unwrap();
    let index = json!({"items": [
        {"status": "active", "routeKey": "proj.web", "title": "官網", "folderPath": "fld_a"}]});
    std::fs::write(
        lib.join(".ez2/index/folder-id-index.json"),
        index.to_string(),
    )
    .unwrap();
    note(&lib.join("fld_a"), "提權前寫的", 60);
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &cwd).await;
    keep_conversation(&claude, &cwd).await;
    let db = rusqlite::Connection::open(data_of(root).join("aibd.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
    let bind = "UPDATE seat_meta SET brain_route = 'proj.web' WHERE seat_id = ?1";
    assert_eq!(db.execute(bind, [&a]).unwrap(), 1);

    let last = |words: &str| {
        let all = texts(&cwd);
        let one = all.iter().rfind(|t| t.contains(words)).unwrap();
        one.clone()
    };

    // raised: started again bound to the brain, and not told
    let up = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "30m"});
    let r = raise(&d, &o, &page, &up).await;
    assert_eq!(r.code, 200, "reason: raise_refused {}", r.body);
    until_mode(&d, &a, "dgrs", "not_raised").await;
    until_raise(&d, &page, &a, "on").await;
    settled(&a).await;
    say(&d, &page, &a, &cwd, "raised-one").await;
    assert!(
        !last("raised-one").contains(BRIEF),
        "reason: told_while_raised {}",
        last("raised-one")
    );
    assert_eq!(told(&d, &page, &a).await["why"], "raised");

    // a start of its own while it is raised, after another note was written
    note(&lib.join("fld_a"), "提權中寫的", 0);
    stop(&d, &a).await;
    let again = json!({"type": "seat_restart", "seat_id": a, "idem_key": "again"});
    // (a start at this permission asks the owner's window first)
    let r = raise(&d, &o, &page, &again).await;
    assert_eq!(r.code, 200, "reason: not_restarted {}", r.body);
    assert_eq!(open_raise(&d, &page, &a).await["state"], "on");
    say(&d, &page, &a, &cwd, "raised-two").await;
    assert!(
        !last("raised-two").contains(BRIEF),
        "reason: told_at_a_start_while_raised"
    );
    // its own list says nothing of it, not even that there is such a thing
    let own = aibd::seat_token::tokens().issue(&a).unwrap();
    let r = d.call("GET", "/api/v1/seats", Some(&own), None).await;
    assert!(
        r.code == 200 && !r.body.contains("brain_told"),
        "reason: said_to_the_seat {}",
        r.body
    );

    // back: told, the note from meanwhile too
    let back = json!({"type": "perm_raise_back", "seat_id": a, "now": true});
    let r = act(&d, &page, back).await;
    assert_eq!(r.code, 200, "reason: not_taken_back {}", r.body);
    until_mode(&d, &a, "safe", "still_raised").await;
    settled(&a).await;
    say(&d, &page, &a, &cwd, "back-one").await;
    let all = texts(&cwd);
    let one = all.iter().find(|t| t.contains(BRIEF)).unwrap_or_else(|| {
        panic!("reason: not_told_once_it_is_back {}", last("back-one"));
    });
    assert!(
        one.contains("提權中寫的") && one.contains("提權前寫的"),
        "{one}"
    );
    d.shutdown().await;
}

/// The seat's program is stopped, as the person stops it.
async fn stop(d: &Daemon, seat: &str) {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    for s in r.json["sessions"].as_array().unwrap() {
        if s["seat_id"] == seat && s["state"] == "running" {
            let at = format!("/api/v1/sessions/{}", s["id"].as_str().unwrap());
            let r = d.call("DELETE", &at, None, None).await;
            assert!(r.code < 300, "reason: not_stopped {}", r.body);
        }
    }
}
