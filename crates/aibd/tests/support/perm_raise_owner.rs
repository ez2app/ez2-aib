//! What tests/perm_raise.rs and tests/perm_raise_restart.rs share: an owner that signs, a claude
//! that keeps its conversation, and the raise's row set back in time.
#![allow(dead_code)]

use super::harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Says yes to every window, counts them, keeps what each said, and signs with the message.
#[derive(Clone, Default)]
pub struct Owner {
    pub asked: Arc<AtomicUsize>,
    pub said: Arc<Mutex<Vec<String>>>,
    /// Any signature is right: a test that sets a row back in time cannot sign it again.
    pub any: Arc<AtomicBool>,
    /// This computer has no window that signs.
    pub unsigned: Arc<AtomicBool>,
}

impl Owner {
    /// The process's owner from here on.
    pub fn set() -> Owner {
        let o = Owner::default();
        aibd::owner_ok::set_presence(Arc::new(o.clone()), Arc::new(Open));
        o
    }

    /// The windows answered: wait for the `n`th.
    pub async fn answered(&self, n: usize) {
        for _ in 0..100 {
            if self.asked.load(Ordering::SeqCst) >= n {
                // the answer is written just after the presence returns
                tokio::time::sleep(Duration::from_millis(100)).await;
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("reason: window_never_asked");
    }
}

impl aibd::touch::Presence for Owner {
    fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.said.lock().unwrap().push(reason.to_owned());
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn ask_until_keep(
        &self,
        reason: &str,
        msg: &[u8],
        _limit: Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        *keep = msg.to_vec();
        self.ask(reason, msg)
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        !sig.is_empty() && (sig == msg || self.any.load(Ordering::SeqCst))
    }
    fn signs(&self) -> bool {
        !self.unsigned.load(Ordering::SeqCst)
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

pub async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The starts of the seat in `cwd`, each its arguments.
pub fn starts(cwd: &Path) -> Vec<Vec<String>> {
    let t = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap_or_default();
    let whole = t.rfind('\n').map_or("", |i| &t[..=i]);
    whole
        .lines()
        .map(|l| serde_json::from_str(l.split_once(' ').unwrap().1).unwrap())
        .collect()
}

/// Every text written into the seat in `cwd`, one string each.
pub fn texts(cwd: &Path) -> Vec<String> {
    super::harness::read_log(cwd)
        .iter()
        .map(|(_, l)| String::from_utf8_lossy(l).into_owned())
        .collect()
}

pub async fn until(reason: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..1500 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("reason: {reason}");
}

/// No start of the seat is under way.
pub async fn settled(seat: &str) {
    until("seat_still_held", || aibd::revive::hold(seat).is_some()).await;
}

/// Typed by the person once the seat takes words.
pub async fn say(d: &Daemon, page: &str, seat: &str, cwd: &Path, words: &str) {
    for _ in 0..200 {
        let n = texts(cwd).len();
        if d.act(Some(page), seat, words).await.code == 200 {
            until("words_lost", || texts(cwd).len() > n).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("reason: seat_takes_no_words {words}");
}

/// In a turn that does not end by itself (said twice: the end of the one before may come late).
pub async fn in_a_turn(d: &Daemon, page: &str, seat: &str, cwd: &Path) {
    say(d, page, seat, cwd, "hold").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    say(d, page, seat, cwd, "hold").await;
}

/// claude keeps the conversation the seat in `cwd` was opened with, so a restart resumes it.
pub async fn keep_conversation(claude: &Path, cwd: &Path) -> String {
    until("never_started", || !starts(cwd).is_empty()).await;
    let first = starts(cwd).remove(0);
    let i = first.iter().position(|w| w == "--session-id").unwrap();
    let conv = first[i + 1].clone();
    let kept = aibd::revive::claude_dir_for(claude, cwd.to_str().unwrap());
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join(format!("{conv}.jsonl")), "{}\n").unwrap();
    conv
}

/// The last start took up `conv`.
pub fn resumed(cwd: &Path, conv: &str) -> bool {
    starts(cwd)
        .last()
        .is_some_and(|a| a.windows(2).any(|w| w[0] == "--resume" && w[1] == conv))
}

pub async fn mode_of(d: &Daemon, seat: &str) -> String {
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

pub async fn until_mode(d: &Daemon, seat: &str, mode: &str, reason: &str) {
    for _ in 0..900 {
        if mode_of(d, seat).await == mode {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("reason: {reason} ({})", mode_of(d, seat).await);
}

/// The row of the seat that is not over, as the page lists it.
pub async fn open_raise(d: &Daemon, page: &str, seat: &str) -> Value {
    let r = act(d, page, json!({"type": "perm_raise_list"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["raises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["seat_id"] == seat)
        .cloned()
        .unwrap_or(Value::Null)
}

pub async fn until_raise(d: &Daemon, page: &str, seat: &str, state: &str) -> Value {
    for _ in 0..900 {
        let r = open_raise(d, page, seat).await;
        if r["state"] == state || (state == "none" && r.is_null()) {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "reason: raise_not_{state} {}",
        open_raise(d, page, seat).await
    );
}

/// The person raises `seat` to `to` for `hold`: the window asked, its yes brought back.
pub async fn raise(d: &Daemon, o: &Owner, page: &str, body: &Value) -> Reply {
    let n = o.asked.load(Ordering::SeqCst);
    let first = act(d, page, body.clone()).await;
    assert_eq!(first.code, 202, "reason: raise_not_asked {}", first.body);
    o.answered(n + 1).await;
    let mut b = body.clone();
    b["at"] = first.json["at"].clone();
    b["ticket"] = first.json["ticket"].clone();
    act(d, page, b).await
}

fn db(data: &Path) -> rusqlite::Connection {
    let c = rusqlite::Connection::open(data.join("messages.sqlite")).unwrap();
    c.busy_timeout(Duration::from_secs(10)).unwrap();
    c
}

/// The seat's raise that is not over, set `secs` earlier (its signature no longer fits:
/// [`Owner::any`]). aibd may have read the row just before and write it back whole just after:
/// the times are looked at for a second and set again when that took them.
pub fn earlier(data: &Path, seat: &str, secs: i64) {
    let c = db(data);
    let (id, at): (String, i64) = c
        .query_row(
            "SELECT raise_id, at FROM perm_raise WHERE seat_id = ?1 AND state != 'over'",
            [seat],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("reason: no_open_row");
    for _ in 0..10 {
        c.execute(
            "UPDATE perm_raise SET at = at - ?2, latest = latest - ?2, took_at = took_at - ?2,
             until = until - ?2, seen_at = seen_at - ?2 WHERE raise_id = ?1 AND at = ?3",
            rusqlite::params![id, secs, at],
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    let now: i64 = c
        .query_row(
            "SELECT at FROM perm_raise WHERE raise_id = ?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(now, at - secs, "reason: not_set_earlier");
}

/// `words` written into aibd's file `file`.
pub fn sql(data: &Path, file: &str, words: &str) {
    let c = rusqlite::Connection::open(data.join(file)).unwrap();
    c.busy_timeout(Duration::from_secs(10)).unwrap();
    c.execute_batch(words).unwrap();
}

/// `(state, over_why)` of the seat's rows, oldest first.
pub fn rows(data: &Path, seat: &str) -> Vec<(String, String)> {
    let c = db(data);
    let mut st = c
        .prepare("SELECT state, coalesce(over_why, '') FROM perm_raise WHERE seat_id = ?1 ORDER BY rowid")
        .unwrap();
    let r = st
        .query_map([seat], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    r.map(Result::unwrap).collect()
}

/// The seat's permission row: its base.
pub fn perm_base(data: &Path, seat: &str) -> String {
    db(data)
        .query_row(
            "SELECT base FROM seat_perm WHERE seat_id = ?1",
            [seat],
            |r| r.get(0),
        )
        .unwrap()
}

pub fn data_of(dir: &Path) -> PathBuf {
    super::harness::data_path(dir)
}
