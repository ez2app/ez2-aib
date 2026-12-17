//! r46 DESIGN-msg-need-wake r2 §1 A2: letters to seats put away by themselves. A letter closed
//! (`done`) 12 hours ago is archived as `done_12h`; a notice that was read is archived as
//! `notice_read` (aib-dmq's own reasons, aibd's move). Only the status moves; the text is kept as
//! 2.0 keeps every text.
//!
//! The sweep runs on [`crate::timers::MSG_SWEEP`] only while something waits to be put away: it
//! is started at aibd's start and when a letter is closed or read, and stops on a pass that finds
//! nothing left (no letter waiting: no thread).
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value};

use aib_dmq::{decide, Decision, Status};
use aib_store::{MessageDb, MessageRow, Updated};

use crate::api::AppState;

/// How long a closed letter stays before it is archived.
pub const DONE_KEEP_SECS: i64 = 12 * 3600;

/// What a pass does with one letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swept {
    /// archived now, with this reason
    Archived(&'static str),
    /// closed, its 12 hours not passed yet: the sweep goes on
    Later,
    /// nothing to do with it
    Never,
}

/// The letter's item put away at `now`, or why not (pure).
pub fn sweep_item(item: &Map<String, Value>, now: i64) -> (Swept, Option<Map<String, Value>>) {
    let s = |k: &str| item.get(k).and_then(Value::as_str);
    let why = match (s("status"), s("kind")) {
        (Some("done"), _) => {
            let at = item.get("done_at").and_then(Value::as_i64);
            match at {
                Some(at) if now.saturating_sub(at) >= DONE_KEEP_SECS => {
                    aib_dmq::spec::AUTO_ARCHIVE_WHY
                }
                Some(_) => return (Swept::Later, None),
                None => return (Swept::Never, None),
            }
        }
        (Some("read"), Some("notice")) => "notice_read",
        _ => return (Swept::Never, None),
    };
    let req = aib_dmq::Request {
        seat: "",
        to: Status::Archived,
        actor: Some("system"),
        why: Some(why),
        evidence: None,
        evidence_ref: (None, None),
        expect_status: None,
        caller_is_seat: false,
        now,
    };
    match decide(item, &req) {
        Decision::Allow(o) => (Swept::Archived(why), Some(o.item)),
        Decision::Refuse { .. } => (Swept::Never, None),
    }
}

/// One pass over `db`: what was archived, and whether a closed letter is still waiting for its
/// 12 hours.
pub fn pass(db: &MessageDb, now: i64, stamp: &str) -> (Vec<MessageRow>, bool) {
    let Ok(rows) = db.to_sweep(aib_store::PAGE_MAX) else {
        return (Vec::new(), true);
    };
    let (mut done, mut later) = (Vec::new(), false);
    for r in rows {
        match sweep_item(&r.item, now) {
            (Swept::Archived(_), Some(item)) => {
                if let Ok(Updated::Done(a)) = db.update(&r.message_id, r.rev, item, stamp) {
                    done.push(*a);
                }
            }
            (Swept::Later, _) => later = true,
            _ => {}
        }
    }
    (done, later)
}

static RUNNING: AtomicBool = AtomicBool::new(false);
/// A close or a read came since the running pass looked: look again before ending.
static AGAIN: AtomicBool = AtomicBool::new(false);

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// aibd's state, kept at aibd's start so a close or an alarm anywhere can start the sweep.
static STATE: std::sync::OnceLock<AppState> = std::sync::OnceLock::new();

/// At aibd's start: keep the state and sweep once (then on while a closed letter or an alarm
/// waits).
pub fn ensure_started(st: &AppState) {
    let _ = STATE.set(st.clone());
    poke();
}

/// A letter was closed or read: start the sweep unless it runs (nothing before aibd's start).
pub fn poke() {
    let Some(st) = STATE.get().cloned() else {
        return;
    };
    AGAIN.store(true, Ordering::SeqCst);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-msg-sweep".into())
        .spawn(move || {
            let op = crate::timers::MSG_SWEEP.begin(None);
            loop {
                AGAIN.store(false, Ordering::SeqCst);
                let now = unix_now();
                let (done, closed_wait) = pass(&st.messages, now, &crate::sessions::now_rfc3339());
                // r46 ④ (afb95: one timer with the sweep): the alarms looked at on the same pass
                let alarm_wait = crate::alarm::pass(&st, now);
                let later = closed_wait || alarm_wait;
                if !done.is_empty() {
                    let n = done.len();
                    let ok = crate::messages::journal_now(
                        &st.store,
                        &st.messages,
                        "message.swept",
                        serde_json::json!({"by": "system"}),
                        &done,
                    );
                    tracing::info!(target: "aibd::messages", n, journaled = ok, "message sweep");
                }
                if later {
                    if !op.tick() {
                        break;
                    }
                    continue;
                }
                if AGAIN.load(Ordering::SeqCst) {
                    continue;
                }
                // nothing closed waits for its 12 hours: the thread ends; a close starts it again
                RUNNING.store(false, Ordering::SeqCst);
                // a close between the last look and the end above: take the sweep back, unless
                // that close already started a new one
                if !AGAIN.load(Ordering::SeqCst) || RUNNING.swap(true, Ordering::SeqCst) {
                    return;
                }
            }
            RUNNING.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(status: &str, kind: &str, done_at: Option<i64>) -> Map<String, Value> {
        let r = crate::seat_send::queued_row(
            "seat_aaaaaaaaaaaaaaaa",
            "seat_bbbbbbbbbbbbbbbb",
            Some("safe"),
            "x",
            "s",
        )
        .unwrap();
        let mut it = r.item;
        it.insert("status".into(), json!(status));
        it.insert("kind".into(), json!(kind));
        if let Some(at) = done_at {
            it.insert("done_at".into(), json!(at));
        }
        it
    }

    const NOW: i64 = 1_800_000_000;

    /// MN3: a letter closed 12 hours ago is archived as done_12h; at 11 h 59 m it waits.
    #[test]
    fn a_closed_letter_is_archived_at_twelve_hours_and_not_before() {
        // twelve hours written out: a test that read the constant would move with it (XW2)
        const TWELVE_H: i64 = 43_200;
        let (w, it) = sweep_item(&item("done", "order", Some(NOW - TWELVE_H)), NOW);
        assert_eq!(w, Swept::Archived("done_12h"));
        let it = it.unwrap();
        assert_eq!(it["status"], "archived");
        assert_eq!(it["archived_why"], "done_12h");
        let (w, it) = sweep_item(&item("done", "order", Some(NOW - TWELVE_H + 60)), NOW);
        assert_eq!(w, Swept::Later);
        assert!(it.is_none());
        assert_eq!(
            sweep_item(&item("done", "order", None), NOW).0,
            Swept::Never
        );
    }

    /// MN4: a notice read is archived as notice_read; a plain letter or an order read is not.
    #[test]
    fn a_read_notice_is_archived_and_no_other_read_letter() {
        let (w, it) = sweep_item(&item("read", "notice", None), NOW);
        assert_eq!(w, Swept::Archived("notice_read"));
        assert_eq!(it.unwrap()["archived_why"], "notice_read");
        for k in ["other", "order", "rule", "pipeline"] {
            assert_eq!(
                sweep_item(&item("read", k, None), NOW).0,
                Swept::Never,
                "{k}"
            );
        }
        for s in ["queued", "delivered", "hold_human"] {
            assert_eq!(
                sweep_item(&item(s, "notice", None), NOW).0,
                Swept::Never,
                "{s}"
            );
        }
    }

    /// MN3 / MN4 on the library: one pass archives what is due, keeps what is not, says a closed
    /// letter still waits (the sweep goes on), and once nothing waits says so (the sweep ends).
    #[test]
    fn a_pass_archives_what_is_due_and_says_whether_a_closed_letter_waits() {
        let d = tempfile::tempdir().unwrap();
        let db = MessageDb::open(&d.path().join("messages.sqlite")).unwrap();
        let put = |status: &str, kind: &str, done_at: Option<i64>| {
            let mut r = crate::seat_send::queued_row(
                "seat_aaaaaaaaaaaaaaaa",
                "seat_bbbbbbbbbbbbbbbb",
                Some("safe"),
                "x",
                "s",
            )
            .unwrap();
            r.item = item(status, kind, done_at);
            r.item.insert("id".into(), json!(r.message_id.clone()));
            let id = r.message_id.clone();
            db.insert(r).unwrap();
            id
        };
        let old = put("done", "order", Some(NOW - DONE_KEEP_SECS - 1));
        let fresh = put("done", "order", Some(NOW - 60));
        let notice = put("read", "notice", None);
        let (done, later) = pass(&db, NOW, "t");
        let mut ids: Vec<_> = done.iter().map(|r| r.message_id.clone()).collect();
        ids.sort();
        let mut want = vec![old.clone(), notice.clone()];
        want.sort();
        assert_eq!(ids, want);
        assert!(later, "a closed letter still waits for its 12 hours");
        assert_eq!(db.get(&old).unwrap().unwrap().item["status"], "archived");
        assert_eq!(db.get(&fresh).unwrap().unwrap().item["status"], "done");
        // 12 hours on, the last one goes and nothing is left waiting
        let (done, later) = pass(&db, NOW + DONE_KEEP_SECS, "t");
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].message_id, fresh);
        assert!(!later, "nothing waits: the sweep ends");
    }
}
