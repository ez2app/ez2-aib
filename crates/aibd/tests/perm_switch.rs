#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! r41 perm.switch (9ad07 12-16): `seat_perm_set` end to end through the built-in page. A raise
//! with no ticket is asked and changes nothing; a mode this machine's page could not open is
//! refused before anyone is asked; a ticket given for another set is not approved; its own
//! ticket writes seat_meta.mode and restarts the seat into the conversation it keeps
//! (`--resume`); a used ticket is not taken again; a lowering asks nothing and restarts too;
//! a user folder page and an item no mode gives change nothing; every step is an event. Its
//! own binary: the owner (a fake presence that says yes and counts) is set once.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{work_dir, Daemon};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Says yes to every window, counts them and keeps what each said.
struct Yes(Arc<AtomicUsize>, Arc<std::sync::Mutex<Vec<String>>>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.1.lock().unwrap().push(reason.to_owned());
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

fn items(on: &[&str]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, _) in aibd::perm_tpl::ITEMS {
        m.insert(k.to_owned(), json!(on.contains(&k)));
    }
    Value::Object(m)
}

/// The window answers on its own thread: wait until `n` windows were answered.
async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            // the answer is written just after the presence returns
            tokio::time::sleep(Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

fn args_of(cwd: &std::path::Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(cwd.join("fake-provider-args.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l.split_once(' ').unwrap().1).unwrap())
        .collect()
}

/// The seat's starts once there are `n`, each a whole line: the open (and a restart) answers
/// before the fake provider has written its argv.
async fn started(cwd: &std::path::Path, n: usize, reason: &str) -> Vec<Vec<String>> {
    for _ in 0..750 {
        let t = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap_or_default();
        if t.ends_with('\n') && t.lines().count() >= n {
            return args_of(cwd);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("reason: {reason}");
}

/// A start as a safe seat's: claude with no built-in tool (`--tools ""`).
fn safe_start(args: &[String]) -> bool {
    args.windows(2)
        .any(|w| w[0] == "--tools" && w[1].is_empty())
}

/// The two newest actions of a `seat_perm_log` answer (it lists newest first).
fn last_two(log: &Value) -> Vec<String> {
    log["log"]
        .as_array()
        .map(|a| {
            a.iter()
                .take(2)
                .map(|l| l["action"].as_str().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_default()
}

async fn mode_of(d: &Daemon, seat: &str) -> String {
    let r = d.call("GET", "/api/v1/seats?all=1", None, None).await;
    r.json["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["seat_id"] == seat)
        .and_then(|s| s["mode"].as_str())
        .unwrap_or("")
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation() {
    let n = Arc::new(AtomicUsize::new(0));
    let words = Arc::new(std::sync::Mutex::new(Vec::new()));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone(), words.clone())), Arc::new(Open));
    aibd::seat_input::set_dgrs_input(false);
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let wa = work_dir(dir.path(), "a");
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let (seat, _sid) = d.open("safe", &wa).await;
    // claude kept the seat's conversation: a restart resumes it
    let first = started(&wa, 1, "never_started").await;
    let conv = first[0]
        .iter()
        .position(|w| w == "--session-id")
        .map(|i| first[0][i + 1].clone())
        .unwrap();
    let kept = aibd::revive::claude_dir_for(&claude, wa.to_str().unwrap());
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join(format!("{conv}.jsonl")), "{}\n").unwrap();

    let set = |on: &[&str], t: Option<&str>| {
        // one request id for each set asked (a ticket is bound to it)
        let mut v = json!({"type": "seat_perm_set", "seat_id": seat, "items": items(on),
                           "idem_key": format!("k-{}", on.join("-"))});
        if let Some(t) = t {
            v["ticket"] = json!(t);
        }
        v
    };
    let post = |b: Value| {
        let (d, cred) = (&d, cred.clone());
        async move {
            d.call("POST", "/api/v1/act", Some(&cred), Some(&b.to_string()))
                .await
        }
    };

    // (a) work on a machine whose page does not open work seats: refused, nobody asked
    let r = post(set(&["chat", "code"], None)).await;
    assert_eq!(r.code, 403, "reason: work_without_switch {}", r.body);
    assert!(r.body.contains("dgrs_needs_switch"), "{}", r.body);
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "reason: asked_for_a_refused_mode"
    );
    aibd::seat_input::set_dgrs_input(true);

    // (b) an item no mode gives: refused, named, nothing asked
    let r = post(set(&["chat", "persona"], None)).await;
    assert_eq!(r.code, 409, "reason: unheld_item_taken {}", r.body);
    assert!(r.body.contains("item_not_enforceable"), "{}", r.body);
    assert_eq!(n.load(Ordering::SeqCst), 0);

    // (c) a raise with no ticket: asked, nothing changed
    let r = post(set(&["chat", "code"], None)).await;
    assert_eq!(r.code, 202, "reason: raise_not_asked {}", r.body);
    let mine = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 1).await;
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: raise_written_unasked"
    );
    // the window said which seat and from which mode to which, whole
    let said = words.lock().unwrap()[0].clone();
    let code: String = seat.trim_start_matches("seat_").chars().take(5).collect();
    assert!(
        said.contains(&format!("@{code}")),
        "reason: seat_not_in_window {said}"
    );
    assert!(
        said.contains("討論研究 → 沙盒開發"),
        "reason: modes_not_in_window {said}"
    );
    assert!(
        said.contains("這次多開"),
        "reason: items_not_in_window {said}"
    );

    // (d) the ticket the owner gave for another set (the brain on too): not approved
    let r = post(set(&["chat", "code", "brain"], None)).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let other = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 2).await;
    let r = post(set(&["chat", "code"], Some(&other))).await;
    assert_eq!(r.code, 403, "reason: other_ticket_taken {}", r.body);
    assert!(r.body.contains("owner_check_not_approved"), "{}", r.body);
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: other_ticket_written"
    );

    // (e) a user folder page changes nothing
    let user = d.page_form(true, "&to=user").await;
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&user),
            Some(&set(&["chat", "code"], Some(&mine)).to_string()),
        )
        .await;
    assert_eq!(r.code, 403, "reason: user_page_switched {}", r.body);
    assert!(r.body.contains("page_only"), "{}", r.body);
    // a page not confirmed changes nothing either
    let unconfirmed = d.page(false).await;
    let r = d
        .call(
            "POST",
            "/api/v1/act",
            Some(&unconfirmed),
            Some(&set(&["chat", "code"], Some(&mine)).to_string()),
        )
        .await;
    assert_eq!(r.code, 403, "reason: unconfirmed_page_switched {}", r.body);
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: unconfirmed_page_wrote"
    );

    // (f) its own ticket: the mode written, the seat started again in its conversation
    let starts = args_of(&wa).len();
    let r = post(set(&["chat", "code"], Some(&mine))).await;
    assert_eq!(r.code, 200, "reason: approved_switch_refused {}", r.body);
    assert_eq!(r.json["restarting"], true, "{}", r.body);
    assert_eq!(r.json["mode"], "work", "{}", r.body);
    assert_eq!(
        r.json["items"]["brain"], false,
        "reason: brain_given {}",
        r.body
    );
    assert_eq!(mode_of(&d, &seat).await, "work", "reason: mode_not_written");
    let args = started(&wa, starts + 1, "not_restarted").await;
    assert_eq!(args.len(), starts + 1, "reason: not_restarted");
    let last = args.last().unwrap();
    let at = last.iter().position(|w| w == "--resume");
    assert_eq!(
        at.map(|i| last[i + 1].as_str()),
        Some(conv.as_str()),
        "reason: conversation_not_resumed {last:?}"
    );
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(
        r.json["now"]["base"], "work",
        "reason: row_not_taken {}",
        r.body
    );
    assert!(r.json["pending"].is_null(), "{}", r.body);
    // the log, newest first: approved and waiting, then in effect at the restart (9ad07 12-17)
    assert_eq!(
        last_two(&r.json),
        ["restart_applied", "raise_pending"],
        "reason: raise_not_logged {}",
        r.body
    );

    // (g) the same set again: unchanged, nobody asked, nothing restarted
    let asked = n.load(Ordering::SeqCst);
    let r = post(set(&["chat", "code"], None)).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["unchanged"], true, "{}", r.body);
    assert_eq!(n.load(Ordering::SeqCst), asked);

    // (h) a lowering: nobody asked, the mode written, started again
    tokio::time::sleep(Duration::from_millis(200)).await;
    let starts = args_of(&wa).len();
    let r = post(set(&["chat"], None)).await;
    assert_eq!(r.code, 200, "reason: lower_refused {}", r.body);
    assert_eq!(r.json["restarting"], true, "{}", r.body);
    let lowered = r.json["session_id"].as_str().unwrap().to_owned();
    assert_eq!(n.load(Ordering::SeqCst), asked, "reason: lower_asked");
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: lower_not_written"
    );
    assert_eq!(
        started(&wa, starts + 1, "lower_not_restarted").await.len(),
        starts + 1,
        "reason: lower_not_restarted"
    );

    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(
        last_two(&r.json),
        ["restart_applied", "lower"],
        "reason: lower_not_logged {}",
        r.body
    );

    // (i) the used ticket again: not taken
    let r = post(set(&["chat", "code"], Some(&mine))).await;
    assert_eq!(r.code, 409, "reason: used_ticket_taken {}", r.body);
    assert!(r.body.contains("request_used"), "{}", r.body);
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: used_ticket_written"
    );

    // every step said so
    let r = d.call("GET", "/api/v1/events?limit=500", None, None).await;
    let states: Vec<String> = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "seat.perm.switch")
        .filter_map(|e| e["payload"]["state"].as_str().map(str::to_owned))
        .collect();
    for want in ["pending", "restarting", "done"] {
        assert_eq!(
            states.iter().filter(|s| *s == want).count(),
            2,
            "reason: steps_not_said {want} {states:?}"
        );
    }
    assert!(!states.iter().any(|s| s == "failed"), "{states:?}");
    let modes = r.json["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "seat.mode_set")
        .count();
    assert_eq!(modes, 2, "reason: mode_set_not_journaled");

    // (j) afb95 R2 (ii): a raise written (the mode too) whose restart never came — aibd gone
    // between the two — is waiting, not in effect; past its time the next start drops it, puts
    // the mode back and starts the seat at that mode
    let r = post(json!({"type": "session_stop", "session_id": lowered})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let data = harness::data_path(dir.path());
    // what a switch leaves before its restart: the row's change waiting (since `at`), the mode
    let left = |base: &str, items: String, at: &str, mode: &str| {
        let m = rusqlite::Connection::open(data.join(aib_store::MESSAGES_FILE)).unwrap();
        m.execute(
            "UPDATE seat_perm SET pending_tpl_uid = ?2, pending_rev = 1, pending_base = ?3,
             pending_items = ?4, pending_at = ?5, pending_by = 'page:x' WHERE seat_id = ?1",
            rusqlite::params![seat, format!("mode.{base}"), base, items, at],
        )
        .unwrap();
        let s = rusqlite::Connection::open(data.join("aibd.sqlite")).unwrap();
        let n = s
            .execute(
                "UPDATE seat_meta SET mode = ?2 WHERE seat_id = ?1",
                rusqlite::params![seat, mode],
            )
            .unwrap();
        assert_eq!(n, 1);
    };
    let restart = |k: String| json!({"type": "seat_restart", "seat_id": seat, "idem_key": k});
    let restarted = |k: &'static str| {
        let post = &post;
        async move {
            let mut r = post(restart(k.to_owned())).await;
            for _ in 0..50 {
                if !r.body.contains("seat_running") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                r = post(restart(k.to_owned())).await;
            }
            r
        }
    };
    let events = |kind: &'static str| {
        let d = &d;
        async move {
            let r = d.call("GET", "/api/v1/events?limit=500", None, None).await;
            r.json["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["type"] == kind)
                .map(|e| e["payload"].clone())
                .collect::<Vec<_>>()
        }
    };
    let work =
        aibd::perm_switch::effective("work", &aibd::perm_tpl::Items::from_keys(&["chat", "code"]))
            .json();
    let old = "2026-01-01T00:00:00.000Z";
    left("work", work.clone(), old, "work");
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(
        r.json["now"]["base"], "safe",
        "reason: waiting_raise_in_effect {}",
        r.body
    );
    assert_eq!(r.json["pending"]["base"], "work", "{}", r.body);
    let starts = args_of(&wa).len();
    let r = restarted("j-1").await;
    assert_eq!(r.code, 200, "reason: seat_closed_after_expiry {}", r.body);
    let j1 = r.json["session_id"].as_str().unwrap().to_owned();
    let a = started(&wa, starts + 1, "not_started_after_expiry").await;
    assert!(
        safe_start(a.last().unwrap()),
        "reason: started_raised_after_expiry {:?}",
        a.last()
    );
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: mode_not_put_back"
    );
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(
        r.json["now"]["base"], "safe",
        "reason: stale_raise_applied {}",
        r.body
    );
    assert!(
        r.json["pending"].is_null(),
        "reason: stale_raise_kept {}",
        r.body
    );
    assert_eq!(r.json["log"][0]["action"], "pending_dropped", "{}", r.body);
    let expired = events("seat.perm.pending_expired").await;
    assert_eq!(expired.len(), 1, "{expired:?}");
    assert_eq!(expired[0]["put_back"], true, "{expired:?}");
    assert!(events("seat.perm.rolled_back_conflict").await.is_empty());

    // (j2) afb95 R2 (i): the mode moved meanwhile (the way back does not match): never left
    // raised — dropped, the lowest, rolled_back_conflict said, started at the lowest
    let r = post(json!({"type": "session_stop", "session_id": j1})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let dgrs =
        aibd::perm_switch::effective("dgrs", &aibd::perm_tpl::Items::from_keys(&["net"])).json();
    left("dgrs", dgrs, old, "work");
    let starts = args_of(&wa).len();
    let r = restarted("j-2").await;
    assert_eq!(r.code, 200, "reason: seat_closed_after_conflict {}", r.body);
    let j2 = r.json["session_id"].as_str().unwrap().to_owned();
    let a = started(&wa, starts + 1, "not_started_after_conflict").await;
    assert!(
        safe_start(a.last().unwrap()),
        "reason: started_raised_after_conflict {:?}",
        a.last()
    );
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: left_raised_after_conflict"
    );
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(r.json["now"]["base"], "safe", "{}", r.body);
    assert!(r.json["pending"].is_null(), "{}", r.body);
    let c = events("seat.perm.rolled_back_conflict").await;
    assert_eq!(c.len(), 1, "reason: conflict_unsaid {c:?}");
    assert_eq!(c[0]["written"], true, "{c:?}");

    // (j3) afb95 N5: lowered in between — the row runs work, a raise to dgrs waited past its
    // time, and the mode was lowered to safe meanwhile: the way back (to work) does not match
    // and never raises the seat back up; it stays at the lowest
    let r = post(json!({"type": "session_stop", "session_id": j2})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let m = rusqlite::Connection::open(data.join(aib_store::MESSAGES_FILE)).unwrap();
    let rows = m
        .execute(
            "UPDATE seat_perm SET tpl_uid = 'mode.work', base = 'work', items_json = ?2 WHERE seat_id = ?1",
            rusqlite::params![seat, work],
        )
        .unwrap();
    assert_eq!(rows, 1);
    drop(m);
    let dgrs3 =
        aibd::perm_switch::effective("dgrs", &aibd::perm_tpl::Items::from_keys(&["net"])).json();
    left("dgrs", dgrs3, old, "safe");
    let starts = args_of(&wa).len();
    let r = restarted("j-3").await;
    assert_eq!(
        r.code, 200,
        "reason: seat_closed_after_lower_between {}",
        r.body
    );
    let a = started(&wa, starts + 1, "not_started_after_lower_between").await;
    assert!(
        safe_start(a.last().unwrap()),
        "reason: raised_back_after_lower_between {:?}",
        a.last()
    );
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: raised_back_after_lower_between"
    );
    let c = events("seat.perm.rolled_back_conflict").await;
    assert_eq!(
        c.len(),
        2,
        "reason: conflict_unsaid_after_lower_between {c:?}"
    );
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(
        r.json["now"]["base"], "safe",
        "reason: raised_back_after_lower_between {}",
        r.body
    );
    assert!(r.json["pending"].is_null(), "{}", r.body);

    // (m1) afb95 REVIEW-r41-A1-bodies M1: put below its row (the row work, a lower to safe
    // waiting, the mode safe — as a conflict or a failed restart leaves it), sending the row's
    // own work items back asks the owner (202), never switches unasked
    let m = rusqlite::Connection::open(data.join(aib_store::MESSAGES_FILE)).unwrap();
    let rows = m
        .execute(
            "UPDATE seat_perm SET tpl_uid = 'mode.work', base = 'work', items_json = ?2 WHERE seat_id = ?1",
            rusqlite::params![seat, work],
        )
        .unwrap();
    assert_eq!(rows, 1);
    let safe_items = aibd::perm_apply::mode_items("safe").json();
    left("safe", safe_items.clone(), old, "safe");
    let before = n.load(Ordering::SeqCst);
    let r = post(json!({"type": "seat_perm_set", "seat_id": seat,
                        "items": items(&["chat", "code"]), "idem_key": "k-m1"}))
    .await;
    assert_eq!(
        r.code, 202,
        "reason: conflict_raised_back_unasked {}",
        r.body
    );
    assert!(r.json["ticket"].is_string(), "{}", r.body);
    answered(&n, before + 1).await;
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: switched_before_asked"
    );
    // back to where (k) starts: the row safe, nothing waiting, the mode safe
    let rows = m
        .execute(
            "UPDATE seat_perm SET tpl_uid = 'mode.safe', base = 'safe', items_json = ?2,
             pending_tpl_uid = NULL, pending_rev = NULL, pending_base = NULL,
             pending_items = NULL, pending_at = NULL, pending_by = NULL WHERE seat_id = ?1",
            rusqlite::params![seat, safe_items],
        )
        .unwrap();
    assert_eq!(rows, 1);
    drop(m);

    // (k) afb95 R2: a raise whose restart fails is taken back at once, the mode too; no later
    // start applies it
    let asked = n.load(Ordering::SeqCst);
    let body = |t: Option<&str>| {
        let mut v = json!({"type": "seat_perm_set", "seat_id": seat,
                           "items": items(&["chat", "code"]), "idem_key": "k-rollback"});
        if let Some(t) = t {
            v["ticket"] = json!(t);
        }
        v
    };
    let r = post(body(None)).await;
    assert_eq!(r.code, 202, "{}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, asked + 1).await;
    // settings of a project came into its folder: the restart refuses it before anything is
    // started (a folder that is gone is refused before the owner is asked: `work_cwd_gone`)
    let settings = wa.join(".claude");
    std::fs::create_dir(&settings).unwrap();
    std::fs::write(settings.join("settings.json"), "{}").unwrap();
    let r = post(body(Some(&t))).await;
    std::fs::remove_dir_all(&settings).unwrap();
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["restart_failed"], true, "{}", r.body);
    assert_eq!(
        r.json["rolled_back"], true,
        "reason: raise_kept_after_failed_restart {}",
        r.body
    );
    assert_eq!(r.json["mode"], "safe", "{}", r.body);
    assert_eq!(
        mode_of(&d, &seat).await,
        "safe",
        "reason: mode_kept_after_failed_restart"
    );
    let r = post(json!({"type": "seat_perm_log", "seat_id": seat})).await;
    assert_eq!(r.json["now"]["base"], "safe", "{}", r.body);
    assert!(
        r.json["pending"].is_null(),
        "reason: raise_waits_after_failed_restart {}",
        r.body
    );
    assert_eq!(r.json["log"][0]["action"], "pending_dropped", "{}", r.body);
    d.shutdown().await;
}
