//! Carrying the Codex desktop bots' letters (shared bot core plan §3 and §9, batch 8): what
//! waits for a bot seat whose row goes by the Codex desktop app ([`Via::CodexDesktop`], Dots)
//! is put in the desktop conversation's queue ([`super::transport_codex`]), and later passes look
//! for its turn: started is 已讀, finished is the reply, posted back as the seat.
//!
//! It runs on the bot carriers' timer, beside the API bots' pass ([`super::api_pass`]), with the
//! same shared limits ([`crate::bot::limits`]): a letter over `max_chars` is not sent and the
//! conversation is told; at most `per_min` letters a seat a minute; a send that failed on the way
//! is tried again on the next passes, [`RETRIES`] times in all, then the conversation is told.
//! The letters in the queue are kept in `<data>/<id>-codex-state.json` ([`State`]), so a restart
//! of aibd still finds their replies. A letter no turn took in [`GIVE_UP_SECS`] is closed and the
//! conversation is told.
//!
//! NOT TESTED against a real Codex desktop app (see [`super::transport_codex`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::caps::{self, Cap, Via};
use super::health::{chain, Outcome};
use super::limits::{self, BY_AIBD, RETRIES};
use super::transport::{Health, Response, Sent, Transport, TransportError};
use super::transport_codex::{Codex, NoRecord, Pending, Settings};
use crate::duet_mailbox::{guard_after_reply, Rows, Said};

/// The `why` a letter Dots answered closes with.
pub const ANSWERED: &str = super::api_pass::ANSWERED;
/// The `why` a letter that could not be queued closes with.
pub const NOT_SENT: &str = super::api_pass::NOT_SENT;
/// The `why` a letter no turn took closes with.
pub const GAVE_UP: &str = "沒回(太久沒人接手)";
/// How long a queued letter waits for its turn before it is closed: a week.
pub const GIVE_UP_SECS: i64 = 7 * 24 * 3600;

/// The state file of a Codex desktop bot: `<data>/<id>-codex-state.json`.
pub fn state_file(id: &str) -> String {
    format!("{id}-codex-state.json")
}

/// What has gone so far (the health check's steps 3 to 5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Tally {
    pub sent: u64,
    pub read: u64,
    pub replied: u64,
    #[serde(default)]
    pub last_reply: Option<i64>,
}

/// The letters in the desktop queue, and the tally.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct State {
    #[serde(default)]
    pub pending: Vec<Pending>,
    #[serde(default)]
    pub tally: Tally,
    /// The turns that answered earlier letters, the newest last ([`USED_KEPT`] at most).
    #[serde(default)]
    pub used: Vec<String>,
}

/// How many answered turns are remembered: more than a look reads
/// ([`super::transport_codex::TURNS`]).
pub const USED_KEPT: usize = 50;

impl State {
    /// Missing = a new state; a file that does not read is an error (nothing is sent then, so
    /// no letter is queued twice).
    pub fn load(data_dir: &Path, id: &str) -> Result<State, String> {
        let name = state_file(id);
        match std::fs::read(data_dir.join(&name)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{name}: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(format!("{name}: {e}")),
        }
    }

    /// Written beside, flushed to the disk, then renamed over (never half a file, which would
    /// stop the bot).
    pub fn save(&self, data_dir: &Path, id: &str) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::platform::write_private_file(&data_dir.join(state_file(id)), &text)
            .map_err(|e| e.to_string())
    }
}

/// The record a [`Codex`] reads and marks, over the state the pass works on.
struct Shared(Arc<Mutex<State>>);

impl super::transport_codex::Record for Shared {
    fn pending(&self) -> Vec<Pending> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.pending.clone()
    }
    fn used(&self) -> Vec<String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.used.clone()
    }
    fn took(&self, letter: &str, turn: &str) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = s.pending.iter_mut().find(|p| p.id == letter) {
            p.turn = turn.to_owned();
        }
    }
}

/// What the carrier keeps between passes (in memory): each letter's failed tries, and when each
/// seat's letters went (for `per_min`).
#[derive(Debug, Default)]
pub struct Carry {
    tries: BTreeMap<String, u32>,
    sent: BTreeMap<String, Vec<i64>>,
}

/// What one pass did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub queued: usize,
    pub read: usize,
    pub answered: usize,
    pub failed: usize,
    pub waiting: usize,
}

fn failed_line(e: &TransportError) -> String {
    let why = match e {
        TransportError::NotSet => super::transport_codex::say("codex_not_set").to_owned(),
        TransportError::NoCredentials => super::transport_codex::say("codex_refused").to_owned(),
        TransportError::Refused(w) | TransportError::Failed(w) => w.clone(),
    };
    format!("{BY_AIBD}{why}")
}

/// One pass over the Codex desktop bot seats of `rows`: queue what waits, then look for turns.
/// `transport_of` gives a row's transport (none: the conversation is told it is not set up);
/// `state` is the queue's record, shared with the transports' look (never locked across a
/// transport call); `keep` writes it to disk in the middle of the pass, right after a letter was
/// queued or answered, so an aibd stopped there still finds the reply; `now` is unix seconds.
/// Whether `state` changed.
pub fn pass(
    rows: &dyn Rows,
    transport_of: &dyn Fn(&'static Cap) -> Option<Box<dyn Transport>>,
    carry: &mut Carry,
    state: &Mutex<State>,
    keep: &dyn Fn(&State),
    now: i64,
) -> (Counts, bool) {
    let mut c = Counts::default();
    let mut changed = false;
    let seats = rows.seats();
    let mut caps_seen: Vec<&'static Cap> = Vec::new();
    for seat in &seats {
        if rows.via(seat) != Via::CodexDesktop {
            continue;
        }
        let Some(cap) = rows.provider(seat).and_then(|p| caps::of(&p)) else {
            continue;
        };
        if !caps_seen.iter().any(|k| k.id == cap.id) {
            caps_seen.push(cap);
        }
        // paused by the loop guard: nothing new is queued until the person's 「繼續」 (what is
        // already queued is still looked for, so its reply is not lost)
        if rows.paused(seat) {
            continue;
        }
        let waiting = rows.waiting(seat);
        if waiting.is_empty() {
            continue;
        }
        let transport = transport_of(cap);
        let lim = limits::Limits::of(cap).with_shared(rows.shared_settings().as_ref());
        for w in waiting {
            // queued already, and aibd stopped (or the library was not written) before its row
            // was marked: not queued a second time
            let queued = |s: &State| s.pending.iter().any(|p| p.id == w.id);
            if queued(&state.lock().unwrap_or_else(|e| e.into_inner())) {
                rows.delivered(&w.id);
                continue;
            }
            let key = |what: &str| format!("{what}:{}", w.id);
            let len = limits::chars(&w.text);
            if len > lim.max_chars {
                if rows.reply(
                    seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &limits::too_long_line(cap, &lim, len),
                    &key("too_long"),
                ) != Said::Later
                {
                    rows.answered(seat, &w.id, crate::duet_mailbox::TOO_LONG);
                }
                c.failed += 1;
                continue;
            }
            let Some(t) = transport.as_deref() else {
                if rows.reply(
                    seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &failed_line(&TransportError::NotSet),
                    &key("not_set"),
                ) != Said::Later
                {
                    rows.answered(seat, &w.id, NOT_SENT);
                }
                c.failed += 1;
                continue;
            };
            let sent = carry.sent.entry(seat.clone()).or_default();
            sent.retain(|at| now - *at < 60);
            if !limits::may_send(&lim, sent.iter().copied(), now) {
                c.waiting += 1;
                break;
            }
            sent.push(now);
            let letter = super::api_pass::letter_of(rows, seat, &w);
            match t.send(&letter) {
                Ok(Sent::Posted { remote }) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.pending.push(Pending {
                        id: w.id.clone(),
                        seat: seat.clone(),
                        thread: w.thread.clone(),
                        post_id: w.post_id.clone(),
                        sha: remote,
                        at: now,
                        read: false,
                        turn: String::new(),
                    });
                    st.tally.sent += 1;
                    // on disk first: a letter marked delivered that the record does not know of
                    // would never have its reply looked for
                    keep(&st);
                    drop(st);
                    rows.delivered(&w.id);
                    changed = true;
                    carry.tries.remove(&w.id);
                    c.queued += 1;
                }
                // the desktop app answers on its own time; an answer in the request is not its way
                Ok(Sent::Answered { .. }) => {}
                Err(e) => {
                    let n = carry.tries.entry(w.id.clone()).or_insert(0);
                    *n += 1;
                    if e.retry() && *n < RETRIES {
                        c.waiting += 1;
                        break;
                    }
                    if rows.reply(
                        seat,
                        &w.thread,
                        w.post_id.as_deref(),
                        &failed_line(&e),
                        &key("failed"),
                    ) != Said::Later
                    {
                        rows.answered(seat, &w.id, NOT_SENT);
                    }
                    carry.tries.remove(&w.id);
                    c.failed += 1;
                }
            }
        }
    }
    // the queued letters: gone seats dropped, letters waited on too long closed
    {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        let before = st.pending.len();
        let (keep, old): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut st.pending)
            .into_iter()
            .filter(|p| !rows.gone(&p.seat))
            .partition(|p| now - p.at < GIVE_UP_SECS);
        st.pending = keep;
        drop(st);
        for p in &old {
            let line = format!(
                "{BY_AIBD}這封排進 Codex 桌面版已經超過 7 天，一直沒有輪到，不再等它的回覆。"
            );
            if rows.reply(
                &p.seat,
                &p.thread,
                p.post_id.as_deref(),
                &line,
                &format!("gave_up:{}", p.id),
            ) != Said::Later
            {
                rows.answered(&p.seat, &p.id, GAVE_UP);
            }
        }
        if state.lock().map_or(0, |s| s.pending.len()) != before {
            changed = true;
        }
    }
    // the looks: one per bot with letters in its queue
    for cap in caps_seen {
        let has = state
            .lock()
            .map(|s| {
                s.pending
                    .iter()
                    .any(|p| rows.provider(&p.seat).as_deref() == Some(cap.id))
            })
            .unwrap_or(false);
        if !has {
            continue;
        }
        let Some(t) = transport_of(cap) else {
            continue;
        };
        // a failed look is tried again on the next pass; nothing is told
        let Ok(found) = t.poll() else {
            continue;
        };
        for r in found {
            let letter = match &r {
                Response::Read { letter } | Response::Reply { letter, .. } => letter.clone(),
            };
            let Some(p) = state
                .lock()
                .ok()
                .and_then(|s| s.pending.iter().find(|p| p.id == letter).cloned())
            else {
                continue;
            };
            match r {
                Response::Read { .. } => {
                    rows.read(&p.seat, &p.id);
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(q) = st.pending.iter_mut().find(|q| q.id == p.id) {
                        q.read = true;
                    }
                    st.tally.read += 1;
                    changed = true;
                    c.read += 1;
                }
                Response::Reply { text, .. } => {
                    let said = rows.reply(
                        &p.seat,
                        &p.thread,
                        p.post_id.as_deref(),
                        &text,
                        &format!("codex:{}", p.id),
                    );
                    match said {
                        Said::Later => continue,
                        Said::Never => rows.answered(&p.seat, &p.id, super::held::NO_PLACE),
                        Said::In => rows.answered(&p.seat, &p.id, ANSWERED),
                    }
                    guard_after_reply(rows, &p.seat, &p.thread, p.post_id.as_deref(), now);
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    if !p.read {
                        st.tally.read += 1;
                    }
                    let turn = st
                        .pending
                        .iter()
                        .find(|q| q.id == p.id)
                        .map(|q| q.turn.clone())
                        .unwrap_or_default();
                    if !turn.is_empty() {
                        st.used.push(turn);
                        let extra = st.used.len().saturating_sub(USED_KEPT);
                        st.used.drain(..extra);
                    }
                    st.pending.retain(|q| q.id != p.id);
                    st.tally.replied += 1;
                    st.tally.last_reply = Some(now);
                    keep(&st);
                    changed = true;
                    c.answered += 1;
                }
            }
        }
    }
    (c, changed)
}

/// Whether a Codex desktop bot has its settings file in `data_dir` (its pass runs then).
pub fn any_set(data_dir: &Path) -> bool {
    caps::TABLE
        .iter()
        .filter(|c| c.via == Via::CodexDesktop)
        .any(|c| {
            data_dir
                .join(super::transport_codex::settings_file(c.id))
                .is_file()
        })
}

/// The transport of a Codex desktop row on this computer: its settings in `data_dir`, the
/// queue's record from `state`.
pub fn live_transport(
    data_dir: &Path,
    cap: &'static Cap,
    state: Arc<Mutex<State>>,
) -> Option<Box<dyn Transport>> {
    if cap.via != Via::CodexDesktop {
        return None;
    }
    Some(Box::new(Codex::new(
        cap,
        data_dir.to_path_buf(),
        Box::new(Shared(state)),
    )))
}

/// One pass on this computer, for every Codex desktop row with settings (called from the bot
/// carriers' thread): its state read, the pass, the state kept.
pub fn tick(rows: &dyn Rows, data_dir: &Path, carry: &mut Carry, now: i64) {
    for cap in caps::TABLE.iter().filter(|c| c.via == Via::CodexDesktop) {
        if !data_dir
            .join(super::transport_codex::settings_file(cap.id))
            .is_file()
        {
            continue;
        }
        let st = match State::load(data_dir, cap.id) {
            Ok(s) => Arc::new(Mutex::new(s)),
            Err(e) => {
                tracing::warn!(error = %e, "bot codex: state not read, nothing sent");
                continue;
            }
        };
        let dir: PathBuf = data_dir.to_path_buf();
        let s2 = st.clone();
        let only = cap.id;
        let of = move |c: &'static Cap| {
            (c.id == only)
                .then(|| live_transport(&dir, c, s2.clone()))
                .flatten()
        };
        let keep = |s: &State| {
            if let Err(e) = s.save(data_dir, only) {
                tracing::warn!(error = %e, "bot codex: state not kept");
            }
        };
        let (c, changed) = pass(rows, &of, carry, &st, &keep, now);
        if c.queued + c.answered + c.failed > 0 {
            tracing::info!(
                queued = c.queued,
                answered = c.answered,
                failed = c.failed,
                "bot codex: pass"
            );
        }
        if changed {
            keep(&st.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }
}

/// Why a seat of a Codex desktop row cannot open now: the plugin is off, the settings are not
/// set, or the App Server is not reached or does not know the conversation. None: it can.
pub fn not_ready(data_dir: &Path, id: &str) -> Option<&'static str> {
    let on = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::duet_mailbox::PLUGIN));
    if !on {
        return Some("plugin_off");
    }
    let cap = caps::of(id)?;
    let t = Codex::new(cap, data_dir.to_path_buf(), Box::new(NoRecord));
    t.reach().err().map(|f| f.word())
}

/// A Codex desktop row of `capabilities.bots` with its readiness from its settings alone (no
/// connection is made for the page).
pub fn fill_row(row: &mut serde_json::Value, data_dir: Option<&Path>) {
    let Some(id) = row["id"].as_str().map(str::to_owned) else {
        return;
    };
    let set = data_dir.is_some_and(|d| matches!(Settings::load(d, &id), Ok(Some(_))));
    row["open"] = serde_json::json!(set);
    if set {
        if let Some(o) = row.as_object_mut() {
            o.remove("reason");
        }
    } else {
        row["reason"] = serde_json::json!("codex_not_set");
    }
}

/// The health check of a Codex desktop row: its settings, the App Server reached and the
/// conversation known, then what the queue's record says.
pub fn health(cap: &'static Cap, data_dir: &Path, now: i64) -> Health {
    let set = match Settings::load(data_dir, cap.id) {
        Ok(Some(_)) => Outcome::Pass,
        _ => Outcome::Fail("codex_not_set"),
    };
    let t = Codex::new(cap, data_dir.to_path_buf(), Box::new(NoRecord));
    let reach = || match t.reach() {
        Ok(()) => Outcome::Pass,
        Err(f) => Outcome::Fail(f.word()),
    };
    let state = State::load(data_dir, cap.id);
    chain(set, reach, || traffic(state.as_ref().ok(), cap, now))
}

/// Steps 3 to 5 from the queue's record.
pub fn traffic(state: Option<&State>, cap: &Cap, now: i64) -> [Outcome; 3] {
    let Some(s) = state else {
        return [
            Outcome::Fail("state_unreadable"),
            Outcome::NotRun,
            Outcome::NotRun,
        ];
    };
    if s.tally.sent == 0 {
        return [
            Outcome::Wait("never_sent"),
            Outcome::NotRun,
            Outcome::NotRun,
        ];
    }
    let late_read = s
        .pending
        .iter()
        .any(|p| p.read && now - p.at > i64::try_from(cap.reply_secs).unwrap_or(i64::MAX));
    let unread = s.pending.iter().any(|p| !p.read);
    if s.tally.read == 0 || (unread && s.tally.replied == 0) {
        return [
            Outcome::Pass,
            Outcome::Wait("codex_not_picked"),
            Outcome::NotRun,
        ];
    }
    if late_read {
        return [
            Outcome::Pass,
            Outcome::Pass,
            Outcome::Wait("codex_reply_late"),
        ];
    }
    if s.tally.replied == 0 {
        return [Outcome::Pass, Outcome::Pass, Outcome::Wait("no_reply")];
    }
    [Outcome::Pass; 3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::transport::{Letter, Turn};
    use crate::bot::transport_codex::fake::{start, turn, World};
    use crate::duet_mailbox::Waiting;

    const THREAD: &str = "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";

    /// The conversations' side, in memory: one Dots seat.
    #[derive(Default)]
    struct Book {
        waiting: Mutex<Vec<Waiting>>,
        said: Mutex<Vec<(String, String)>>,
        closed: Mutex<Vec<(String, String)>>,
        delivered: Mutex<Vec<String>>,
        read: Mutex<Vec<String>>,
        /// the loop guard paused the seat
        paused: bool,
        /// the loop guard finds the thread looping after a reply
        loops: bool,
    }

    impl Rows for Book {
        fn seats(&self) -> Vec<String> {
            vec!["seat_dots".into()]
        }
        fn paused(&self, _: &str) -> bool {
            self.paused
        }
        fn loop_check(&self, _: &str, _: &str, _: i64) -> Option<String> {
            self.loops.then(|| "迴圈，已暫停".to_owned())
        }
        // the row is not wired in the table yet (batch 6 turns it on), so the book says it
        fn via(&self, _: &str) -> Via {
            Via::CodexDesktop
        }
        fn provider(&self, _: &str) -> Option<String> {
            Some(super::super::transport_codex::DOTS.into())
        }
        fn waiting(&self, seat: &str) -> Vec<Waiting> {
            let done: Vec<String> = self
                .delivered
                .lock()
                .unwrap()
                .iter()
                .chain(self.closed.lock().unwrap().iter().map(|(id, _)| id))
                .cloned()
                .collect();
            self.waiting
                .lock()
                .unwrap()
                .iter()
                .filter(|w| w.seat == seat && !done.contains(&w.id))
                .cloned()
                .collect()
        }
        fn delivered(&self, id: &str) {
            self.delivered.lock().unwrap().push(id.to_owned());
        }
        fn reply(&self, _: &str, _: &str, _: Option<&str>, text: &str, key: &str) -> Said {
            self.said
                .lock()
                .unwrap()
                .push((key.to_owned(), text.to_owned()));
            Said::In
        }
        fn read(&self, _: &str, id: &str) {
            self.read.lock().unwrap().push(id.to_owned());
        }
        fn answered(&self, _: &str, id: &str, why: &str) {
            self.closed
                .lock()
                .unwrap()
                .push((id.to_owned(), why.to_owned()));
        }
        fn history(&self, _: &str, _: &str, _: Option<&str>) -> Vec<Turn> {
            Vec::new()
        }
    }

    fn line(i: usize, text: &str) -> Waiting {
        Waiting {
            id: format!("q_{i:016x}"),
            seat: "seat_dots".into(),
            thread: "th_1".into(),
            post_id: Some(format!("p{i}")),
            text: text.into(),
        }
    }

    fn cap() -> &'static Cap {
        caps::of(super::super::transport_codex::DOTS).unwrap()
    }

    #[test]
    fn a_line_is_queued_read_and_answered_across_passes_and_kept_on_disk() {
        let w = Arc::new(Mutex::new(World {
            thread: THREAD.into(),
            has_turns_list: true,
            ..World::default()
        }));
        let d = tempfile::tempdir().unwrap();
        Settings {
            endpoint: start(w.clone()),
            thread_id: THREAD.into(),
        }
        .save(d.path(), cap().id)
        .unwrap();
        let book = Book::default();
        book.waiting.lock().unwrap().push(line(1, "Dots 你好"));
        let mut carry = Carry::default();
        // pass 1: queued
        let st = Arc::new(Mutex::new(State::load(d.path(), cap().id).unwrap()));
        let (dir, s2) = (d.path().to_path_buf(), st.clone());
        let of = move |c: &'static Cap| live_transport(&dir, c, s2.clone());
        let (c, changed) = pass(&book, &of, &mut carry, &st, &|_| {}, 1000);
        assert!(changed);
        assert_eq!(c.queued, 1);
        assert_eq!(book.delivered.lock().unwrap().len(), 1);
        st.lock().unwrap().save(d.path(), cap().id).unwrap();
        let queued = w.lock().unwrap().queued[0].clone();
        assert_eq!(queued, "Dots 你好");
        // aibd restarts: the state is read back; the turn started
        w.lock().unwrap().turns = vec![turn("t1", "inProgress", &queued, &[])];
        let st = Arc::new(Mutex::new(State::load(d.path(), cap().id).unwrap()));
        assert_eq!(st.lock().unwrap().pending.len(), 1);
        let (dir, s2) = (d.path().to_path_buf(), st.clone());
        let of = move |c: &'static Cap| live_transport(&dir, c, s2.clone());
        let (c, _) = pass(&book, &of, &mut carry, &st, &|_| {}, 1010);
        assert_eq!(c.read, 1);
        assert_eq!(*book.read.lock().unwrap(), vec![line(1, "").id]);
        // finished: the reply is posted as the seat, the letter closed
        w.lock().unwrap().turns = vec![turn("t1", "completed", &queued, &["你好，我在。"])];
        let (c, _) = pass(&book, &of, &mut carry, &st, &|_| {}, 1020);
        assert_eq!(c.answered, 1);
        assert_eq!(book.said.lock().unwrap().last().unwrap().1, "你好，我在。");
        assert_eq!(book.closed.lock().unwrap()[0].1, ANSWERED);
        let s = st.lock().unwrap().clone();
        assert!(s.pending.is_empty());
        assert_eq!((s.tally.sent, s.tally.read, s.tally.replied), (1, 1, 1));
        assert_eq!(traffic(Some(&s), cap(), 1030), [Outcome::Pass; 3]);
    }

    /// A transport that answers from a list.
    struct Script(Mutex<Vec<Result<Sent, TransportError>>>);

    impl Transport for Script {
        fn cap(&self) -> &'static Cap {
            cap()
        }
        fn send(&self, _: &Letter) -> Result<Sent, TransportError> {
            self.0.lock().unwrap().remove(0)
        }
        fn poll(&self) -> Result<Vec<Response>, TransportError> {
            Ok(Vec::new())
        }
        fn health(&self) -> Health {
            Health::untried()
        }
    }

    /// A transport that queues every letter and, on a look, answers the letter it is given.
    struct Answers(String);

    impl Transport for Answers {
        fn cap(&self) -> &'static Cap {
            cap()
        }
        fn send(&self, _: &Letter) -> Result<Sent, TransportError> {
            Ok(Sent::Posted {
                remote: "sha".into(),
            })
        }
        fn poll(&self) -> Result<Vec<Response>, TransportError> {
            Ok(vec![Response::Reply {
                letter: self.0.clone(),
                text: "回覆".into(),
            }])
        }
        fn health(&self) -> Health {
            Health::untried()
        }
    }

    /// The loop guard (Andy 12-20): a seat it paused gets nothing new queued in the desktop app,
    /// while a letter queued before is still looked for, so its reply is not lost.
    #[test]
    fn a_paused_dots_seat_gets_nothing_queued() {
        let book = Book {
            paused: true,
            ..Book::default()
        };
        book.waiting.lock().unwrap().push(line(1, "在嗎"));
        let of = |_: &'static Cap| -> Option<Box<dyn Transport>> {
            Some(Box::new(Answers("q_none".into())))
        };
        let st = Mutex::new(State::default());
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &|_| {}, 1000);
        assert_eq!(c.queued, 0, "reason: paused_dots_seat_queued");
        assert!(book.delivered.lock().unwrap().is_empty());
        assert!(st.lock().unwrap().pending.is_empty());
    }

    /// The loop guard after the desktop app's reply: the thread looping ⇒ the line is said under
    /// aibd's name right after the reply.
    #[test]
    fn a_looping_dots_reply_pauses_the_seat() {
        let book = Book {
            loops: true,
            ..Book::default()
        };
        let id = line(1, "").id;
        let st = Mutex::new(State {
            pending: vec![Pending {
                id: id.clone(),
                seat: "seat_dots".into(),
                thread: "th_1".into(),
                post_id: Some("p1".into()),
                sha: "sha".into(),
                at: 900,
                read: false,
                turn: String::new(),
            }],
            ..State::default()
        });
        let of = move |_: &'static Cap| -> Option<Box<dyn Transport>> {
            Some(Box::new(Answers(id.clone())))
        };
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &|_| {}, 1000);
        assert_eq!(c.answered, 1);
        let said = book.said.lock().unwrap();
        assert_eq!(said.len(), 2, "reason: loop_not_checked_after_dots_reply");
        assert!(said[1].0.starts_with("loop_paused:seat_dots:") && said[1].1.starts_with(BY_AIBD));
    }

    /// aibd stopped right after a letter was queued: the record on disk knows it before the row is
    /// marked, so the next aibd neither queues it again nor misses its reply. The same words sent
    /// again get an answer of their own.
    #[test]
    fn a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice() {
        let w = Arc::new(Mutex::new(World {
            thread: THREAD.into(),
            has_turns_list: true,
            ..World::default()
        }));
        let d = tempfile::tempdir().unwrap();
        Settings {
            endpoint: start(w.clone()),
            thread_id: THREAD.into(),
        }
        .save(d.path(), cap().id)
        .unwrap();
        let book = Book::default();
        book.waiting.lock().unwrap().push(line(1, "繼續"));
        let st = Arc::new(Mutex::new(State::default()));
        let (dir, s2) = (d.path().to_path_buf(), st.clone());
        let of = move |c: &'static Cap| live_transport(&dir, c, s2.clone());
        // what was on disk when the row was marked delivered
        let seen = Mutex::new(Vec::new());
        let keep = |s: &State| {
            seen.lock()
                .unwrap()
                .push((s.pending.len(), book.delivered.lock().unwrap().len()));
        };
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &keep, 1000);
        assert_eq!(c.queued, 1);
        assert_eq!(
            seen.lock().unwrap().first(),
            Some(&(1, 0)),
            "reason: marked_before_it_was_on_disk"
        );
        // aibd stopped between the two: the row still waits, the record knows it
        book.delivered.lock().unwrap().clear();
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &keep, 1005);
        assert_eq!(
            (c.queued, st.lock().unwrap().pending.len()),
            (0, 1),
            "reason: queued_a_second_time"
        );
        assert_eq!(book.delivered.lock().unwrap().len(), 1);
        w.lock().unwrap().turns = vec![turn("t1", "completed", "繼續", &["第一次"])];
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &keep, 1010);
        assert_eq!(c.answered, 1);
        assert_eq!(st.lock().unwrap().used, ["t1"]);
        // the same words again, before their turn runs: no answer yet
        book.waiting.lock().unwrap().push(line(2, "繼續"));
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &keep, 1100);
        assert_eq!(
            (c.queued, c.answered),
            (1, 0),
            "reason: old_answer_given_again"
        );
        w.lock().unwrap().turns = vec![
            turn("t1", "completed", "繼續", &["第一次"]),
            turn("t2", "completed", "繼續", &["第二次"]),
        ];
        let (c, _) = pass(&book, &of, &mut Carry::default(), &st, &keep, 1110);
        assert_eq!(c.answered, 1);
        assert_eq!(book.said.lock().unwrap().last().unwrap().1, "第二次");
    }

    /// A state file cut in half stops this bot (nothing is queued twice); it is left as it is.
    #[test]
    fn a_broken_state_file_sends_nothing() {
        let d = tempfile::tempdir().unwrap();
        Settings {
            endpoint: "ws://127.0.0.1:9".into(),
            thread_id: THREAD.into(),
        }
        .save(d.path(), cap().id)
        .unwrap();
        let f = d.path().join(state_file(cap().id));
        std::fs::write(&f, b"{\"pending\":[").unwrap();
        let book = Book::default();
        book.waiting.lock().unwrap().push(line(1, "在嗎"));
        tick(&book, d.path(), &mut Carry::default(), 1000);
        assert!(book.said.lock().unwrap().is_empty() && book.closed.lock().unwrap().is_empty());
        assert_eq!(std::fs::read(&f).unwrap(), b"{\"pending\":[");
        let h = health(cap(), d.path(), 1000);
        assert!(h.stuck_at().is_some());
    }

    #[test]
    fn limits_and_failures_are_told_in_the_conversation() {
        let book = Book::default();
        book.waiting
            .lock()
            .unwrap()
            .push(line(1, &"長".repeat(cap().max_chars + 1)));
        book.waiting.lock().unwrap().push(line(2, "第二封"));
        let answers = Arc::new(Mutex::new(vec![
            Err(TransportError::Failed("連不上".into())),
            Err(TransportError::Failed("連不上".into())),
            Err(TransportError::Failed("連不上".into())),
        ]));
        let a = answers.clone();
        let of = move |_: &'static Cap| -> Option<Box<dyn Transport>> {
            let next = a.lock().unwrap().remove(0);
            Some(Box::new(Script(Mutex::new(vec![next]))))
        };
        let st = Mutex::new(State::default());
        let mut carry = Carry::default();
        // too long: told and closed; the second waits for its retry
        let (c, _) = pass(&book, &of, &mut carry, &st, &|_| {}, 0);
        assert_eq!((c.failed, c.waiting), (1, 1));
        assert!(book.said.lock().unwrap()[0].1.contains("上限"));
        pass(&book, &of, &mut carry, &st, &|_| {}, 100);
        let (c, _) = pass(&book, &of, &mut carry, &st, &|_| {}, 200);
        // the third failure is told
        assert_eq!(c.failed, 1);
        let said = book.said.lock().unwrap();
        assert!(
            said.last().unwrap().1.starts_with(BY_AIBD)
                && said.last().unwrap().1.contains("連不上")
        );
        assert_eq!(book.closed.lock().unwrap().last().unwrap().1, NOT_SENT);
        assert!(st.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn no_settings_is_told_and_a_week_old_letter_is_given_up() {
        let book = Book::default();
        book.waiting.lock().unwrap().push(line(1, "在嗎"));
        let none = |_: &'static Cap| -> Option<Box<dyn Transport>> { None };
        let st = Mutex::new(State {
            pending: vec![Pending {
                id: "q_old".into(),
                seat: "seat_dots".into(),
                thread: "th_1".into(),
                post_id: None,
                sha: "x".into(),
                at: 0,
                read: false,
                turn: String::new(),
            }],
            ..State::default()
        });
        let (c, changed) = pass(
            &book,
            &none,
            &mut Carry::default(),
            &st,
            &|_| {},
            GIVE_UP_SECS + 1,
        );
        assert!(changed);
        assert_eq!(c.failed, 1);
        let closed = book.closed.lock().unwrap();
        assert!(closed
            .iter()
            .any(|(id, why)| id == "q_old" && why == GAVE_UP));
        assert!(closed.iter().any(|(_, why)| why == NOT_SENT));
        assert!(st.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn the_health_traffic_follows_the_record() {
        let c = cap();
        let mut s = State::default();
        assert_eq!(traffic(Some(&s), c, 0)[0], Outcome::Wait("never_sent"));
        s.tally.sent = 1;
        s.pending.push(Pending {
            id: "q".into(),
            at: 0,
            ..Pending::default()
        });
        assert_eq!(
            traffic(Some(&s), c, 10)[1],
            Outcome::Wait("codex_not_picked")
        );
        s.tally.read = 1;
        s.pending[0].read = true;
        assert_eq!(traffic(Some(&s), c, 10)[2], Outcome::Wait("no_reply"));
        let late = i64::try_from(c.reply_secs).unwrap() + 1;
        assert_eq!(
            traffic(Some(&s), c, late)[2],
            Outcome::Wait("codex_reply_late")
        );
        assert_eq!(traffic(None, c, 0)[0], Outcome::Fail("state_unreadable"));
        for w in ["codex_not_picked", "codex_reply_late"] {
            assert!(!super::super::transport_codex::say(w).contains("沒過"));
        }
    }

    #[test]
    fn the_page_row_is_open_only_with_settings() {
        let d = tempfile::tempdir().unwrap();
        let mut row = serde_json::json!({"id": cap().id});
        fill_row(&mut row, Some(d.path()));
        assert_eq!(row["open"], false);
        assert_eq!(row["reason"], "codex_not_set");
        Settings {
            endpoint: "ws://127.0.0.1:4500".into(),
            thread_id: THREAD.into(),
        }
        .save(d.path(), cap().id)
        .unwrap();
        fill_row(&mut row, Some(d.path()));
        assert_eq!(row["open"], true);
        assert!(row.get("reason").is_none());
        assert!(any_set(d.path()));
    }
}
