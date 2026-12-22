#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 重開時補核工作資料夾 (afb95 12-19): a seat that works in a folder the person named does not
//! become a work seat there. Asked for it, the seat and the page are refused before a window
//! opens; written as one anyway, it is not started; brought down from 完全權限, it goes to the
//! lowest. A seat in a folder aibd made goes on as it did, whatever the start.
//!
//! One test in its own binary: the owner and the dgrs switch are the whole process's.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[path = "support/perm_raise_owner.rs"]
mod owner;
use harness::{seat_dir, work_dir, Daemon, Reply};
use owner::{
    act, data_of, keep_conversation, mode_of, raise, resumed, settled, sql, starts, until,
    until_mode, until_raise, Owner,
};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;

const OUTSIDE: &str = "work_cwd_outside_root";
/// Why codex is not let into a work seat in the person's folder. Its work mode is macOS's alone
/// (aib-seatopen `pipe_modes`): there the folder says no, elsewhere the brand's modes do, first.
const CODEX_THERE: &str = if cfg!(target_os = "macos") {
    OUTSIDE
} else {
    "mode_not_on_brand"
};

fn switch(seat: &str, on: &[&str], key: &str) -> Value {
    let mut m = serde_json::Map::new();
    for (k, _) in aibd::perm_tpl::ITEMS {
        m.insert(k.to_owned(), json!(on.contains(&k)));
    }
    json!({"type": "seat_perm_set", "seat_id": seat, "items": m, "idem_key": key})
}

/// The running program of the seat stopped, as the page stops it.
async fn stopped(d: &Daemon, page: &str, seat: &str) {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    let all = r.json["sessions"].as_array().unwrap().clone();
    let run = all
        .iter()
        .find(|s| s["seat_id"] == seat && s["state"] == "running")
        .unwrap_or_else(|| panic!("reason: not_running {}", r.body));
    let body = json!({"type": "session_stop", "session_id": run["id"]});
    let r = act(d, page, body).await;
    assert_eq!(r.code, 200, "{}", r.body);
}

async fn restart(d: &Daemon, page: &str, seat: &str, key: &str) -> Reply {
    act(
        d,
        page,
        json!({"type": "seat_restart", "seat_id": seat, "idem_key": key}),
    )
    .await
}

fn written(data: &Path, seat: &str, mode: &str) {
    let words = format!("UPDATE seat_meta SET mode = '{mode}' WHERE seat_id = '{seat}'");
    sql(data, "aibd.sqlite", &words);
}

fn in_folder(data: &Path, seat: &str, cwd: &Path) {
    let at = cwd.to_str().unwrap();
    let words = format!("UPDATE seat_meta SET cwd = '{at}' WHERE seat_id = '{seat}'");
    sql(data, "aibd.sqlite", &words);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_in_a_folder_the_person_named_never_starts_as_a_work_seat() {
    let o = Owner::set();
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-config");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    let out = seat_dir(dir.path(), "project");
    let full = seat_dir(dir.path(), "project2");
    let (own, tree) = (
        work_dir(dir.path(), "own"),
        work_dir(dir.path(), "wt0a1b/repo"),
    );
    let mut d = Daemon::start(dir.path()).await;
    let data = data_of(dir.path());
    aibd::seat_input::set_dgrs_input(true);
    let page = d.page(true).await;
    let (a, _) = d.open("safe", &out).await;
    until("never_started", || !starts(&out).is_empty()).await;

    // refused before the owner is asked: the page's switch, its raise, the seat's own ask
    let r = act(&d, &page, switch(&a, &["chat", "code"], "k1")).await;
    assert_eq!(r.code, 409, "reason: switched_outside {}", r.body);
    assert!(r.body.contains(OUTSIDE), "{}", r.body);
    assert!(
        r.body.contains("請另開一位開發席"),
        "reason: not_said {}",
        r.body
    );
    let up = json!({"type": "perm_raise_answer", "seat_id": a, "to": "work", "hold": "1h"});
    let r = act(&d, &page, up).await;
    assert_eq!(r.code, 409, "reason: raised_outside {}", r.body);
    assert!(r.body.contains(OUTSIDE), "{}", r.body);
    let ta = aibd::seat_token::tokens().issue(&a).unwrap();
    let ask = json!({"type": "perm_raise_ask", "to": "work", "why": "要改檔"});
    let r = act(&d, &ta, ask).await;
    assert_eq!(r.code, 409, "reason: card_for_outside {}", r.body);
    assert!(r.body.contains(OUTSIDE), "{}", r.body);
    assert_eq!(o.asked.load(Ordering::SeqCst), 0, "reason: a_window_opened");
    assert_eq!(mode_of(&d, &a).await, "safe");

    // written as a work seat by whatever way: not started, and it says why
    stopped(&d, &page, &a).await;
    written(&data, &a, "work");
    let before = starts(&out).len();
    let r = restart(&d, &page, &a, "r1").await;
    assert_eq!(r.code, 409, "reason: started_outside {}", r.body);
    assert!(r.body.contains(OUTSIDE), "reason: why_not_said {}", r.body);
    assert_eq!(starts(&out).len(), before, "reason: started_outside");
    // as it was opened it starts again
    written(&data, &a, "safe");
    let r = restart(&d, &page, &a, "r2").await;
    assert_eq!(r.code, 200, "reason: safe_shut_out {}", r.body);
    // only so many run at once on a machine: each is stopped once looked at
    stopped(&d, &page, &a).await;

    // down from 完全權限 to 沙盒開發: to 討論研究 there, and said
    let (b, _) = d.open("dgrs", &full).await;
    keep_conversation(&claude, &full).await;
    let r = act(&d, &page, switch(&b, &["chat", "code"], "k2")).await;
    assert_eq!(r.code, 200, "reason: lower_refused {}", r.body);
    assert_eq!(r.json["mode"], "safe", "reason: lowered_to_work {}", r.body);
    assert_eq!(r.json["lowered_further"], OUTSIDE, "{}", r.body);
    assert_eq!(mode_of(&d, &b).await, "safe", "reason: lowered_to_work");
    stopped(&d, &page, &b).await;
    // the same by the seat itself
    let full3 = seat_dir(dir.path(), "project3");
    let (c, _) = d.open("dgrs", &full3).await;
    keep_conversation(&claude, &full3).await;
    let tc = aibd::seat_token::tokens().issue(&c).unwrap();
    let r = act(&d, &tc, json!({"type": "perm_lower", "to": "work"})).await;
    assert_eq!(r.code, 202, "{}", r.body);
    assert_eq!(r.json["to"], "safe", "reason: said_work {}", r.body);
    until_mode(&d, &c, "safe", "seat_lowered_to_work").await;
    settled(&c).await;
    stopped(&d, &page, &c).await;

    // a seat aibd made the folder of: started again as a work seat, in its conversation
    for (n, cwd) in [("own", &own), ("tree", &tree)] {
        let (s, _) = d.open("work", cwd).await;
        let conv = keep_conversation(&claude, cwd).await;
        stopped(&d, &page, &s).await;
        let before = starts(cwd).len();
        let r = restart(&d, &page, &s, &format!("r-{n}")).await;
        assert_eq!(r.code, 200, "reason: work_seat_shut_out {n} {}", r.body);
        until("not_started_again", || starts(cwd).len() > before).await;
        assert!(resumed(cwd, &conv), "reason: another_conversation {n}");
        assert_eq!(mode_of(&d, &s).await, "work");
        stopped(&d, &page, &s).await;
    }
    // and one brought down from 完全權限 there is a work seat
    let down = work_dir(dir.path(), "down");
    let (e, _) = d.open("dgrs", &down).await;
    let conv = keep_conversation(&claude, &down).await;
    let r = act(&d, &page, switch(&e, &["chat", "code"], "k3")).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["mode"], "work", "reason: lowered_too_far {}", r.body);
    assert!(r.json["lowered_further"].is_null(), "{}", r.body);
    until("not_started_low", || resumed(&down, &conv)).await;

    // raised, and its folder is the person's by the time it goes back: to the lowest
    let moved = work_dir(dir.path(), "moved");
    let (f, _) = d.open("work", &moved).await;
    keep_conversation(&claude, &moved).await;
    let up = json!({"type": "perm_raise_answer", "seat_id": f, "to": "dgrs", "hold": "1h"});
    let r = raise(&d, &o, &page, &up).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_mode(&d, &f, "dgrs", "not_raised").await;
    until_raise(&d, &page, &f, "on").await;
    settled(&f).await;
    let theirs = seat_dir(dir.path(), "project4");
    in_folder(&data, &f, &theirs);
    let back = json!({"type": "perm_raise_back", "seat_id": f, "now": true});
    let r = act(&d, &page, back).await;
    assert_eq!(r.code, 200, "{}", r.body);
    until_raise(&d, &page, &f, "none").await;
    assert_eq!(
        mode_of(&d, &f).await,
        "safe",
        "reason: back_to_work_outside"
    );
    settled(&f).await;
    stopped(&d, &page, &f).await;

    // another brand for a work seat there, and a raise of a seat whose folder is gone: refused
    // before the owner is asked
    let (g, _) = d.open("work", &own).await;
    stopped(&d, &page, &g).await;
    in_folder(&data, &g, &theirs);
    let n = o.asked.load(Ordering::SeqCst);
    let brand = json!({"type": "seat_brand_set", "seat_id": g, "brand": "codex"});
    let r = act(&d, &page, brand).await;
    assert_eq!(r.code, 409, "reason: brand_changed_outside {}", r.body);
    assert_eq!(r.json["code"], CODEX_THERE, "reason: brand_why {}", r.body);
    // claude has a work mode on every system: a codex seat there going to it meets the folder
    let of = |p: &str| {
        let words = format!("UPDATE seat_meta SET provider = '{p}' WHERE seat_id = '{g}'");
        sql(&data, "aibd.sqlite", &words);
    };
    of("codex");
    let brand = json!({"type": "seat_brand_set", "seat_id": g, "brand": "claude"});
    let r = act(&d, &page, brand).await;
    of("claude");
    assert_eq!(r.code, 409, "reason: brand_changed_outside {}", r.body);
    assert_eq!(r.json["code"], OUTSIDE, "reason: brand_why {}", r.body);
    in_folder(&data, &a, &dir.path().join("not-there"));
    let up = json!({"type": "perm_raise_answer", "seat_id": a, "to": "dgrs", "hold": "1h"});
    let r = act(&d, &page, up).await;
    assert_eq!(r.code, 409, "reason: raised_with_no_folder {}", r.body);
    assert!(r.body.contains("work_cwd_gone"), "{}", r.body);
    assert_eq!(
        o.asked.load(Ordering::SeqCst),
        n,
        "reason: asked_for_nothing"
    );

    // aibd itself stops and starts, as for an update: the seat is picked up by itself
    let before = starts(&down).len();
    d.shutdown().await;
    let mut d = Daemon::start(dir.path()).await;
    until("work_seat_lost_at_aibds_start", || {
        starts(&down).len() > before
    })
    .await;
    assert!(resumed(&down, &conv), "reason: another_conversation_after");
    assert_eq!(mode_of(&d, &e).await, "work");
    d.shutdown().await;
}
