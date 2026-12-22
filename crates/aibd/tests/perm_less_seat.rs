#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! A permission template that turns 名單指令 (and 寫程式) off on 沙盒開發, as a seat lives it
//! (`aibd::perm_less`): opened from it, applied to it, started again after the template was changed
//! and removed, its own acts refused, its program's list read back, and its row not read. Its own
//! binary: the owner (a fake presence that says yes and counts) is set once, before aibd starts.
//! Where the program was not measured ([`aibd::perm_less::MEASURED_OFF`]) the same template opens
//! nothing, and no one is asked.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, Daemon, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Says yes to every window, and counts them.
struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Lets every window open.
struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

const NO_CMD: [&str; 4] = ["chat", "code", "own", "brain"];
const NEITHER: [&str; 3] = ["chat", "own", "brain"];
const WORK: [&str; 5] = ["chat", "code", "own", "cmd", "brain"];

fn items(on: &[&str]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, _) in aibd::perm_tpl::ITEMS {
        m.insert(k.to_owned(), json!(on.contains(&k)));
    }
    Value::Object(m)
}

async fn act(d: &Daemon, cred: &str, b: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&b.to_string()))
        .await
}

/// `b` sent, and sent again with the owner's ticket when it is asked for.
async fn approved(d: &Daemon, cred: &str, n: &AtomicUsize, mut b: Value) -> Reply {
    let was = n.load(Ordering::SeqCst);
    let r = act(d, cred, b.clone()).await;
    assert_eq!(r.code, 202, "reason: not_asked {}", r.body);
    b["ticket"] = r.json["ticket"].clone();
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) > was {
            tokio::time::sleep(Duration::from_millis(100)).await;
            return act(d, cred, b).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

async fn keep(d: &Daemon, cred: &str, name: &str, on: &[&str]) -> (String, i64) {
    let b = json!({"type": "perm_template_add", "name": name, "base": "work", "items": items(on)});
    let r = act(d, cred, b).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let uid = r.json["tpl_uid"].as_str().unwrap().to_owned();
    (uid, r.json["rev"].as_i64().unwrap())
}

/// Every start of the program in `cwd`: its arguments.
fn starts(cwd: &Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(cwd.join("fake-provider-args.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l.split_once(' ').unwrap().1).unwrap())
        .collect()
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !ok() {
        assert!(Instant::now() < end, "reason: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn after<'a>(a: &'a [String], flag: &str) -> &'a str {
    &a[a.iter().position(|w| w == flag).unwrap() + 1]
}

/// The `n`th start has `tools` and no rule for a command (nor, `code` off, for writing).
fn started_with(cwd: &Path, n: usize, tools: &str) {
    let a = &starts(cwd)[n];
    assert_eq!(after(a, "--tools"), tools, "reason: start_{n}_has_more");
    let allowed = after(a, "--allowedTools");
    assert!(!allowed.contains("Bash"), "reason: command_rule_left");
    assert_eq!(
        allowed.split(',').any(|t| t == "Write"),
        tools.contains("Write"),
        "reason: writing_rule"
    );
    assert!(after(a, "--settings").contains(r#""failIfUnavailable":true"#));
    let told = std::fs::read_to_string(after(a, "--append-system-prompt-file")).unwrap();
    assert!(
        told.contains("不能跑任何指令") && !told.contains("git commit"),
        "reason: told_it_may_run_commands"
    );
}

/// The seat's own pass at its last start.
fn pass(cwd: &Path) -> String {
    let log = std::fs::read_to_string(cwd.join("fake-provider-env.log")).unwrap();
    let last = log.lines().last().unwrap().split_once(' ').unwrap().1;
    let own: Value = serde_json::from_str(last).unwrap();
    std::fs::read_to_string(own["AIB_SEAT_TOKEN_FILE"].as_str().unwrap()).unwrap()
}

async fn running(d: &Daemon, seat: &str) -> Option<String> {
    let r = d
        .call("GET", &format!("/api/v1/seats/{seat}/sessions"), None, None)
        .await;
    r.json["sessions"]
        .as_array()?
        .iter()
        .find(|s| s["state"] == "running")
        .map(|s| s["id"].as_str().unwrap().to_owned())
}

async fn stop(d: &Daemon, seat: &str) {
    let sid = running(d, seat).await.expect("reason: not_running");
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{sid}"), None, None)
        .await;
    assert!(r.code < 300, "{}", r.body);
}

/// A whole seat lowered while it works: what goes counts as gone at once, and it is started again
/// with less when the turn is over, by aibd, nobody pressing anything.
async fn lowered_during_a_turn(d: &Daemon, cred: &str, less: &str, rev: i64) {
    let open = json!({"type": "seat_open", "provider": "claude", "mode": "work",
                      "persona_uid": "un0eba", "idem_key": "p-whole"});
    let r = act(d, cred, open).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let cwd = PathBuf::from(r.json["session"]["cwd"].as_str().unwrap());
    until("never_started", || starts(&cwd).len() == 1).await;
    assert!(after(&starts(&cwd)[0], "--tools").contains("Bash"));
    let r = d.act(Some(cred), &seat, "hold").await;
    assert!(r.code < 300, "{}", r.body);
    let apply =
        json!({"type": "perm_template_apply", "seat_id": seat, "tpl_uid": less, "rev": rev});
    let r = act(d, cred, apply).await;
    assert_eq!(r.json["restart_after_turn"], true, "{}", r.body);
    assert!(r.json["words"]["ko"].is_string(), "{}", r.body);
    assert_eq!(starts(&cwd).len(), 1, "reason: turn_cut");
    // while it waits: aibd's own reading of what it holds has it off (a raise starts from this)
    let me = pass(&cwd);
    let r = act(d, &me, json!({"type": "seat_perm_status"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(
        r.json["items"],
        json!(["chat", "code", "own", "brain"]),
        "reason: waiting_lower_not_counted {}",
        r.body
    );
    // nor is it started another way with its caller's own arguments
    let own = json!({"argv": ["/bin/echo"], "cwd": cwd});
    let path = format!("/api/v1/seats/{seat}/sessions");
    let r = d.call("POST", &path, None, Some(&own.to_string())).await;
    assert_eq!(r.code, 409, "reason: started_past_its_row {}", r.body);
    // the turn ends
    let r = d.act(Some(cred), &seat, "end").await;
    assert!(r.code < 300, "{}", r.body);
    until("lower_forgotten_after_the_turn", || starts(&cwd).len() == 2).await;
    started_with(&cwd, 1, "Read,Glob,Grep,Edit,Write");
    // and it stays so: started once, not again and again
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(starts(&cwd).len(), 2, "reason: started_again_and_again");
    stop(d, &seat).await;

    // stopped by the person before the turn was over: it stays stopped, and starts with less
    let open = json!({"type": "seat_open", "provider": "claude", "mode": "work",
                      "persona_uid": "un0eba", "idem_key": "p-whole-2"});
    let r = act(d, cred, open).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let cwd = PathBuf::from(r.json["session"]["cwd"].as_str().unwrap());
    until("never_started", || starts(&cwd).len() == 1).await;
    let r = d.act(Some(cred), &seat, "hold").await;
    assert!(r.code < 300, "{}", r.body);
    let apply =
        json!({"type": "perm_template_apply", "seat_id": seat, "tpl_uid": less, "rev": rev});
    let r = act(d, cred, apply).await;
    assert_eq!(r.json["restart_after_turn"], true, "{}", r.body);
    stop(d, &seat).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        starts(&cwd).len(),
        1,
        "reason: started_after_the_person_stopped_it"
    );
    let b = json!({"type": "seat_restart", "seat_id": seat, "idem_key": "w-1"});
    assert_eq!(act(d, cred, b).await.code, 200);
    until("not_started_again", || starts(&cwd).len() == 2).await;
    started_with(&cwd, 1, "Read,Glob,Grep,Edit,Write");
    stop(d, &seat).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_never_has_what_its_template_turned_off() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;

    let (edit, edit_rev) = keep(&d, &cred, "只改檔", &NO_CMD).await;
    let (read, read_rev) = keep(&d, &cred, "只讀", &NEITHER).await;
    let (odd, odd_rev) = keep(&d, &cred, "怪", &["chat", "own", "cmd", "brain"]).await;
    let open = |key: &str, uid: &str, rev: i64| {
        json!({"type": "seat_open", "provider": "claude", "mode": "work",
               "persona_uid": "un0eba", "idem_key": key, "tpl_uid": uid, "rev": rev})
    };

    // 寫程式 off alone is refused before anyone is asked, and says why in the four languages
    let r = act(&d, &cred, open("p-odd", &odd, odd_rev)).await;
    assert_eq!(r.code, 409, "reason: code_off_alone_opened {}", r.body);
    assert_eq!(r.json["error"]["code"], "template_more_than_given");
    let why = &r.json["error"]["why"][0];
    assert_eq!(why["item"], "code");
    assert_eq!(why["why"], "needs_cmd_off", "{}", r.body);
    for l in ["zh-TW", "en", "ja", "ko"] {
        assert!(why["words"][l].is_string(), "reason: no_words {l}");
    }

    let list = act(&d, &cred, json!({"type": "perm_template_list"})).await;
    let here = aibd::perm_less::measured("claude", std::env::consts::OS, "cmd");
    let row = list.json["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tpl_uid"] == edit.as_str())
        .unwrap()
        .clone();
    assert_eq!(row["brands"]["claude"]["ok"], here, "{}", list.body);
    assert_eq!(row["partly"][0]["why"], "code_no_commit");
    assert_eq!(
        list.json["turn_off"]["work"]["claude"][3]["can"], here,
        "{}",
        list.body
    );

    if !here {
        let r = act(&d, &cred, open("p-1", &edit, edit_rev)).await;
        assert_eq!(r.code, 409, "reason: unmeasured_opened {}", r.body);
        assert_eq!(r.json["error"]["why"][0]["why"], "not_measured");
        assert_eq!(
            n.load(Ordering::SeqCst),
            0,
            "reason: asked_for_a_refused_open"
        );
        d.shutdown().await;
        return;
    }

    // opened: still with the owner's fingerprint
    let r = approved(&d, &cred, &n, open("p-1", &edit, edit_rev)).await;
    assert_eq!(r.code, 201, "{}", r.body);
    assert_eq!(r.json["session"]["state"], "running", "{}", r.body);
    assert_eq!(r.json["partly"][0]["item"], "code", "{}", r.body);
    let seat = r.json["seat"]["seat_id"].as_str().unwrap().to_owned();
    let cwd = PathBuf::from(r.json["session"]["cwd"].as_str().unwrap());
    until("never_started", || starts(&cwd).len() == 1).await;
    started_with(&cwd, 0, "Read,Glob,Grep,Edit,Write");

    // its own acts: a receipt is refused; writing a file is not refused for this
    let me = pass(&cwd);
    let receipt = json!({"type": "receipt_request", "head": "a".repeat(40), "scope": "full"});
    let write = json!({"type": "pending_write", "file": "../x", "text": "x"});
    let r = act(&d, &me, receipt.clone()).await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert!(
        r.body.contains("item_off"),
        "reason: receipt_taken {}",
        r.body
    );
    let fetch = json!({"type": "seat_fetch", "sha": "a".repeat(40)});
    for b in [write.clone(), fetch] {
        let r = act(&d, &me, b).await;
        assert!(
            !r.body.contains("item_off"),
            "reason: too_much_refused {}",
            r.body
        );
    }

    // the smaller template on the open seat: no one asked, started again with less
    let was = n.load(Ordering::SeqCst);
    let apply = |uid: &str, rev: i64| json!({"type": "perm_template_apply", "seat_id": seat, "tpl_uid": uid, "rev": rev});
    let r = act(&d, &cred, apply(&read, read_rev)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["restarting"], true, "{}", r.body);
    assert_eq!(n.load(Ordering::SeqCst), was);
    until("not_started_again", || starts(&cwd).len() == 2).await;
    started_with(&cwd, 1, "Read,Glob,Grep");
    let me = pass(&cwd);
    for b in [
        write.clone(),
        json!({"type": "artifact_post", "title": "x", "files": ["TRY-x.html"]}),
        json!({"type": "seat_fetch", "sha": "a".repeat(40)}),
    ] {
        let r = act(&d, &me, b).await;
        assert_eq!(r.code, 403, "{}", r.body);
        assert!(
            r.body.contains("item_off"),
            "reason: write_taken {}",
            r.body
        );
    }
    let r = act(&d, &me, json!({"type": "pending_list"})).await;
    assert!(
        !r.body.contains("item_off"),
        "reason: reading_refused {}",
        r.body
    );

    // back up is a raise: the owner is asked, nothing changed meanwhile
    let r = act(&d, &cred, apply(&edit, edit_rev)).await;
    assert_eq!(r.code, 202, "reason: raised_unasked {}", r.body);

    // the template changed to the whole mode, then removed: the seat goes by its own row
    let set = json!({"type": "perm_template_set", "tpl_uid": read, "rev": read_rev, "name": "只讀",
                     "base": "work", "items": items(&WORK)});
    let r = approved(&d, &cred, &n, set).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let rev = r.json["rev"].as_i64().unwrap();
    let again = |key: &str| json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    stop(&d, &seat).await;
    let r = act(&d, &cred, again("r-1")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until("not_started_again", || starts(&cwd).len() == 3).await;
    started_with(&cwd, 2, "Read,Glob,Grep");
    let gone = json!({"type": "perm_template_remove", "tpl_uid": read, "rev": rev});
    assert_eq!(act(&d, &cred, gone).await.code, 200);
    stop(&d, &seat).await;
    let r = act(&d, &cred, again("r-2")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until("not_started_again", || starts(&cwd).len() == 4).await;
    started_with(&cwd, 3, "Read,Glob,Grep");
    let r = act(&d, &cred, open("p-2", &read, rev)).await;
    assert_eq!(r.code, 404, "reason: removed_template_opened {}", r.body);

    // a turn on what it was given goes on; one whose program has more is stopped
    let r = d.act(Some(&cred), &seat, "hello").await;
    assert!(r.code < 300, "{}", r.body);
    until("turn_never_ran", || {
        std::fs::read_to_string(cwd.join("fake-provider.log")).is_ok_and(|l| l.lines().count() >= 1)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        running(&d, &seat).await.is_some(),
        "reason: stopped_for_nothing"
    );
    std::fs::write(cwd.join("fake-more-tools"), "Bash\n").unwrap();
    let r = d.act(Some(&cred), &seat, "hold").await;
    assert!(r.code < 300, "{}", r.body);
    let end = Instant::now() + Duration::from_secs(15);
    while running(&d, &seat).await.is_some() {
        assert!(Instant::now() < end, "reason: ran_on_with_more_tools");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    std::fs::remove_file(cwd.join("fake-more-tools")).unwrap();
    // one that works and never says its tools is stopped too
    std::fs::write(cwd.join("fake-no-init"), "").unwrap();
    assert_eq!(act(&d, &cred, again("r-4")).await.code, 200);
    until("not_started_again", || starts(&cwd).len() == 5).await;
    // (what the stop above cut may be sent again by itself first, and end it already)
    d.act(Some(&cred), &seat, "hold").await;
    let end = Instant::now() + Duration::from_secs(15);
    while running(&d, &seat).await.is_some() {
        assert!(Instant::now() < end, "reason: ran_on_and_never_said");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    std::fs::remove_file(cwd.join("fake-no-init")).unwrap();

    lowered_during_a_turn(&d, &cred, &edit, edit_rev).await;

    // aibd stopped and started: the seat comes back by itself, with what its row has
    assert_eq!(act(&d, &cred, again("r-5")).await.code, 200);
    until("not_started_again", || starts(&cwd).len() == 6).await;
    d.shutdown().await;
    let mut d = Daemon::start(dir.path()).await;
    until("aibd_never_started_it", || starts(&cwd).len() == 7).await;
    started_with(&cwd, 6, "Read,Glob,Grep");

    // a row that cannot be read: not started, by the page or by aibd, and said why
    d.shutdown().await;
    let data = data_path(dir.path());
    let db = aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap();
    let bad = aib_store::PermState {
        tpl_uid: "tpl_x".into(),
        tpl_rev: 1,
        base: "work".into(),
        items_json: "{}".into(),
    };
    db.seat_perm_set_now(&seat, &bad, "raise_back", "test", "2026-01-01T00:00:00Z")
        .unwrap();
    drop(db);
    let was = starts(&cwd).len();
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        starts(&cwd).len(),
        was,
        "reason: unread_row_started_by_aibd"
    );
    let r = act(&d, &cred, again("r-3")).await;
    assert_eq!(r.code, 409, "reason: unread_row_started {}", r.body);
    assert!(
        r.body.contains("perm_row_bad"),
        "reason: why_unsaid {}",
        r.body
    );
    assert_eq!(starts(&cwd).len(), was, "reason: unread_row_started");
    d.shutdown().await;
}
