//! Carrying the API bots' letters (shared bot core plan §3 and §9, batch 5): what waits for a
//! bot seat whose row goes by the API ([`Via::Api`]) is sent through its [`Transport`] and the
//! answer is posted back into the conversation as the seat, in the same pass.
//!
//! It runs on the bot carriers' timer ([`crate::timers::DUET_MAILBOX`], woken at once when a
//! line to a bot seat is posted), whether or not the GitHub mailbox is set up. The shared limits
//! ([`crate::bot::limits`]) hold here: a letter over the row's `max_chars` is not sent and the
//! conversation is told; a seat sends at most `per_min` letters a minute (the rest wait for the
//! next pass); a send that failed on the way ([`TransportError::retry`]) is tried again on the
//! next passes, [`RETRIES`] times in all, and then the conversation is told why. Nothing waits
//! on a clock in between (ADR 0005): the next try is the next pass.
//!
//! What the bot answers is data: it only ever becomes the seat's line in the conversation. An
//! answer the conversation does not take is held ([`crate::bot::held`]) and its letter is not
//! asked again: every request is paid for.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::bot::caps::{self, Cap, Via};
use crate::bot::held::{post_or_hold, Line, Put, NO_PLACE};
use crate::bot::limits::{self, BY_AIBD, RETRIES};
use crate::bot::transport::{Letter, Sent, Transport, TransportError};
use crate::bot::transport_api::{self, Failure};
use crate::duet_mailbox::{Rows, Said, Waiting};

/// The `why` a letter answered by the API closes with.
pub const ANSWERED: &str = "已回";
/// The `why` a letter that could not be sent closes with.
pub const NOT_SENT: &str = "沒寄出(送不出去)";

/// What the carrier keeps between passes (in memory): each letter's failed tries, and when each
/// seat's letters went (for `per_min`).
#[derive(Debug, Default)]
pub struct Carry {
    tries: BTreeMap<String, u32>,
    sent: BTreeMap<String, Vec<i64>>,
    /// Where the daily cap's record is kept ([`crate::bot::day_cap`]): aibd's data folder. None
    /// (tests): kept in [`Carry::day`] only.
    day_dir: Option<PathBuf>,
    day: crate::bot::day_cap::DayBook,
}

impl Carry {
    /// A carrier whose daily cap is kept in `data_dir`, so a restart does not reset it.
    pub fn kept_in(data_dir: &Path) -> Self {
        Carry {
            day_dir: Some(data_dir.to_path_buf()),
            ..Carry::default()
        }
    }
}

/// What one pass did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub answered: usize,
    pub failed: usize,
    pub waiting: usize,
}

/// Whether a file is handed over as a picture (by its name; the transport checks its bytes).
pub fn is_picture(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp"))
}

/// What the conversation is told when a letter could not go.
pub fn failed_line(e: &TransportError) -> String {
    let why = match e {
        TransportError::NotSet => Failure::NotSet.words(),
        TransportError::NoCredentials => {
            "金鑰沒放好，或對方不接受這把金鑰，請到 BOT 串接外掛檢查。".to_owned()
        }
        TransportError::Refused(w) | TransportError::Failed(w) => w.clone(),
    };
    format!("{BY_AIBD}{why}")
}

/// One pass over the API bot seats of `rows`: `transport_of` gives the transport for a row
/// (none: the conversation is told it is not set up), `now` is unix seconds.
pub fn pass(
    rows: &dyn Rows,
    transport_of: &dyn Fn(&'static Cap) -> Option<Box<dyn Transport>>,
    carry: &mut Carry,
    now: i64,
) -> Counts {
    let mut c = Counts::default();
    // the daily cap's record: read once a pass, written back when a letter went
    let mut day = match &carry.day_dir {
        Some(d) => crate::bot::day_cap::DayBook::load(d),
        None => carry.day.clone(),
    };
    let per_day = crate::bot::day_cap::per_day(rows.shared_settings().as_ref());
    let mut day_changed = false;
    for seat in rows.seats() {
        if rows.via(&seat) != Via::Api {
            continue;
        }
        // paused by the loop guard: its letters wait until the person's 「繼續」
        if rows.paused(&seat) {
            continue;
        }
        let Some(cap) = rows.provider(&seat).and_then(|p| caps::of(&p)) else {
            continue;
        };
        let transport = transport_of(cap);
        // the row's limits, lowered by the plugin page's shared settings
        let lim = limits::Limits::of(cap).with_shared(rows.shared_settings().as_ref());
        for w in rows.waiting(&seat) {
            // its answer is here already and waits for the conversation; that conversation's
            // later letters wait behind it
            let held = rows.held();
            if held.contains_key(&w.id)
                || held
                    .values()
                    .any(|l| l.seat == seat && l.thread == w.thread)
            {
                c.waiting += 1;
                continue;
            }
            // no post to answer: its answer could go nowhere, so nobody is asked (and paid)
            if w.post_id.is_none() {
                rows.answered(&seat, &w.id, NO_PLACE);
                c.failed += 1;
                continue;
            }
            let key = |what: &str| format!("{what}:{}", w.id);
            let line = |text: String, what: &str, why: &str, answer: bool| Line {
                seat: seat.clone(),
                thread: w.thread.clone(),
                post_id: w.post_id.clone(),
                text,
                key: key(what),
                why: why.to_owned(),
                answer,
                at: now,
                n: 0,
            };
            // over the limit: not sent, the conversation told, the row closed
            let len = limits::chars(&w.text);
            if len > lim.max_chars {
                if rows.reply(
                    &seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &limits::too_long_line(cap, &lim, len),
                    &key("too_long"),
                ) != Said::Later
                {
                    rows.answered(&seat, &w.id, crate::duet_mailbox::TOO_LONG);
                }
                c.failed += 1;
                continue;
            }
            let Some(t) = transport.as_deref() else {
                if rows.reply(
                    &seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &failed_line(&TransportError::NotSet),
                    &key("not_set"),
                ) != Said::Later
                {
                    rows.answered(&seat, &w.id, NOT_SENT);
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
            // the daily cap (Andy 12-22): at the cap the letter waits, told once, never dropped
            if !day.may_send(cap.id, per_day, now) {
                let wait =
                    (!day.broken).then(|| day.next_free(cap.id, now).map_or(0, |at| at - now));
                let _ = rows.reply(
                    &seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &crate::bot::day_cap::cap_line(cap, per_day, wait),
                    &format!("day_cap:{seat}:{}", day.next_free(cap.id, now).unwrap_or(0)),
                );
                c.waiting += 1;
                break;
            }
            sent.push(now);
            day.note(cap.id, now);
            day_changed = true;
            // on disk before the request: an aibd stopped while the API answers still counts it
            if let Some(d) = &carry.day_dir {
                day_changed = day.save(d).is_err();
            }
            let letter = letter_of(rows, &seat, &w);
            match t.send(&letter) {
                Ok(Sent::Answered { text }) => {
                    carry.tries.remove(&w.id);
                    match post_or_hold(rows, &w.id, line(text, "api", ANSWERED, true), now) {
                        Put::Posted => c.answered += 1,
                        // the seat's later letters wait for the person's 「繼續」
                        Put::Paused => {
                            c.answered += 1;
                            break;
                        }
                        Put::Held => c.waiting += 1,
                        Put::Closed | Put::Lost => c.failed += 1,
                    }
                }
                // an API answers in the request; anything else is not this carrier's
                Ok(Sent::Posted { .. }) => {}
                Err(e) => {
                    let n = carry.tries.entry(w.id.clone()).or_insert(0);
                    *n += 1;
                    if e.retry() && *n < RETRIES {
                        // tried again on the next pass; this seat's later letters wait behind it
                        c.waiting += 1;
                        break;
                    }
                    let _ = post_or_hold(
                        rows,
                        &w.id,
                        line(failed_line(&e), "failed", NOT_SENT, false),
                        now,
                    );
                    carry.tries.remove(&w.id);
                    c.failed += 1;
                }
            }
        }
    }
    if day_changed {
        match &carry.day_dir {
            Some(d) => {
                if let Err(e) = day.save(d) {
                    tracing::warn!(error = %e, "bot api: daily cap record not kept");
                }
            }
            None => carry.day = day,
        }
    }
    c
}

/// The letter for one waiting line: the seat's second-brain line first, its pictures and files,
/// and the turns before it in the conversation.
pub fn letter_of(rows: &dyn Rows, seat: &str, w: &Waiting) -> Letter {
    let text = match rows.brain_line(seat) {
        Some(line) => format!("{line}\n\n{}", w.text),
        None => w.text.clone(),
    };
    let (images, files): (Vec<PathBuf>, Vec<PathBuf>) = rows
        .attachments(&w.id)
        .into_iter()
        .partition(|p| is_picture(p));
    Letter {
        seat: seat.to_owned(),
        id: w.id.clone(),
        text,
        images,
        files,
        history: rows.history(seat, &w.thread, w.post_id.as_deref()),
    }
}

/// Why a seat of an API row cannot open now, as the page reads it: the plugin is off, the
/// settings are missing or not read, or no key is where it should be. None: it can.
pub fn not_ready(data_dir: &Path, id: &str) -> Option<&'static str> {
    let on = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::duet_mailbox::PLUGIN));
    if !on {
        return Some("plugin_off");
    }
    if !matches!(transport_api::Settings::load(data_dir, id), Ok(Some(_))) {
        return Some("api_not_set");
    }
    let has = crate::bot::accounts::api_slot(id)
        .is_some_and(|slot| crate::bot::accounts::store(data_dir).has(&slot));
    (!has).then_some("no_key")
}

/// Why a seat of `provider` cannot open now, whatever its way: the mailbox's readiness for a
/// mailbox bot, the API's for an API bot.
pub fn not_ready_for(data_dir: &Path, provider: &str) -> Option<&'static str> {
    match caps::via_of(provider) {
        Some(Via::Api) => not_ready(data_dir, provider),
        Some(Via::GithubMailbox) => crate::duet_mailbox::not_ready(data_dir),
        Some(Via::CodexDesktop) => crate::bot::codex_pass::not_ready(data_dir, provider),
        _ => Some("not_carried"),
    }
}

/// `capabilities.bots` with each API row's own readiness (`open`, and `reason` when it
/// cannot open): the mailbox's readiness is not theirs.
pub fn fill_rows(rows: &mut serde_json::Value, data_dir: Option<&Path>) {
    let Some(list) = rows.as_array_mut() else {
        return;
    };
    for row in list {
        let Some(id) = row["id"].as_str().map(str::to_owned) else {
            continue;
        };
        if caps::via_of(&id) == Some(Via::CodexDesktop) {
            crate::bot::codex_pass::fill_row(row, data_dir);
            continue;
        }
        if caps::via_of(&id) != Some(Via::Api) {
            continue;
        }
        let why = data_dir.map_or(Some("api_not_set"), |d| not_ready(d, &id));
        row["open"] = serde_json::json!(why.is_none());
        match why {
            Some(w) => row["reason"] = serde_json::json!(w),
            None => {
                if let Some(o) = row.as_object_mut() {
                    o.remove("reason");
                }
            }
        }
    }
}

/// Whether any API bot has its settings file in `data_dir` (the carriers' thread starts then).
pub fn any_set(data_dir: &Path) -> bool {
    caps::TABLE
        .iter()
        .filter(|c| c.wired && c.via == Via::Api)
        .any(|c| data_dir.join(transport_api::settings_file(c.id)).is_file())
}

/// The transport of an API row on this computer: its settings in `data_dir`, its key where
/// this system keeps bot keys ([`crate::bot::accounts::store`]: the login keychain on macOS, a
/// key file only its owner reads on Windows and Linux), the system's own curl.
pub fn live_transport(data_dir: &Path, cap: &'static Cap) -> Option<Box<dyn Transport>> {
    if cap.via != Via::Api {
        return None;
    }
    Some(Box::new(transport_api::Api::new(
        cap,
        data_dir.to_path_buf(),
        std::sync::Arc::from(crate::bot::accounts::store(data_dir)),
        std::sync::Arc::new(transport_api::system_wire()),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::transport::{Health, Response, Turn};
    use std::sync::Mutex;

    /// The conversations' side, in memory.
    #[derive(Default)]
    struct Book {
        seats: Vec<(String, String)>,
        waiting: Mutex<Vec<Waiting>>,
        said: Mutex<Vec<(String, String)>>,
        closed: Mutex<Vec<(String, String)>>,
        delivered: Mutex<Vec<String>>,
        /// seats the loop guard paused
        paused: Vec<String>,
        /// the loop guard finds the thread looping after a reply
        loops: bool,
        /// the plugin page's shared settings
        shared: Option<serde_json::Value>,
        /// the conversation takes no post now
        full: Mutex<bool>,
        held: crate::bot::held::Book,
    }

    impl Rows for Book {
        fn shared_settings(&self) -> Option<serde_json::Value> {
            self.shared.clone()
        }
        fn seats(&self) -> Vec<String> {
            self.seats.iter().map(|(s, _)| s.clone()).collect()
        }
        fn paused(&self, seat: &str) -> bool {
            self.paused.iter().any(|s| s == seat)
        }
        fn loop_check(&self, _: &str, _: &str, _: i64) -> Option<String> {
            self.loops.then(|| "迴圈，已暫停".to_owned())
        }
        fn via(&self, seat: &str) -> Via {
            self.provider(seat)
                .and_then(|p| caps::via_of(&p))
                .unwrap_or(Via::GithubMailbox)
        }
        fn provider(&self, seat: &str) -> Option<String> {
            self.seats
                .iter()
                .find(|(s, _)| s == seat)
                .map(|(_, p)| p.clone())
        }
        fn waiting(&self, seat: &str) -> Vec<Waiting> {
            let closed = self.closed.lock().unwrap();
            self.waiting
                .lock()
                .unwrap()
                .iter()
                .filter(|w| w.seat == seat && !closed.iter().any(|(id, _)| *id == w.id))
                .cloned()
                .collect()
        }
        fn delivered(&self, id: &str) {
            self.delivered.lock().unwrap().push(id.to_owned());
        }
        fn held(&self) -> crate::bot::held::Lines {
            self.held.all()
        }
        fn hold(&self, id: &str, l: Line) -> bool {
            self.held.hold(id, l);
            true
        }
        fn release(&self, id: &str) {
            self.held.release(id);
        }
        fn reply(&self, _: &str, _: &str, _: Option<&str>, text: &str, key: &str) -> Said {
            if *self.full.lock().unwrap() {
                return Said::Later;
            }
            self.said
                .lock()
                .unwrap()
                .push((key.to_owned(), text.to_owned()));
            Said::In
        }
        fn answered(&self, _: &str, id: &str, why: &str) {
            self.closed
                .lock()
                .unwrap()
                .push((id.to_owned(), why.to_owned()));
        }
        fn history(&self, _: &str, _: &str, _: Option<&str>) -> Vec<Turn> {
            vec![Turn {
                from_bot: true,
                text: "早安".into(),
            }]
        }
        fn attachments(&self, _: &str) -> Vec<PathBuf> {
            vec![PathBuf::from("/x/a.PNG"), PathBuf::from("/x/b.pdf")]
        }
    }

    fn book(n: usize) -> Book {
        let b = Book {
            seats: vec![
                ("seat_g".into(), transport_api::GROK.into()),
                ("seat_d".into(), caps::DUET.into()),
            ],
            ..Book::default()
        };
        for i in 0..n {
            b.waiting.lock().unwrap().push(Waiting {
                id: format!("q_{i:016x}"),
                seat: "seat_g".into(),
                thread: "th_1".into(),
                post_id: Some(format!("p{i}")),
                text: format!("問題 {i}"),
            });
        }
        // a Duet seat's line is the mailbox's, never this carrier's
        b.waiting.lock().unwrap().push(Waiting {
            id: "q_dddddddddddddddd".into(),
            seat: "seat_d".into(),
            thread: "th_1".into(),
            post_id: Some("pd".into()),
            text: "給 Duet".into(),
        });
        b
    }

    /// A transport that answers from a list and keeps the letters it was given.
    struct Script {
        answers: Mutex<Vec<Result<Sent, TransportError>>>,
        letters: std::sync::Arc<Mutex<Vec<Letter>>>,
    }

    impl Transport for Script {
        fn cap(&self) -> &'static Cap {
            caps::of(transport_api::GROK).unwrap()
        }
        fn send(&self, l: &Letter) -> Result<Sent, TransportError> {
            self.letters.lock().unwrap().push(l.clone());
            self.answers.lock().unwrap().remove(0)
        }
        fn poll(&self) -> Result<Vec<Response>, TransportError> {
            Ok(Vec::new())
        }
        fn health(&self) -> Health {
            Health::untried()
        }
    }

    fn run(
        b: &Book,
        answers: Vec<Result<Sent, TransportError>>,
        carry: &mut Carry,
        now: i64,
    ) -> (Counts, Vec<Letter>) {
        let letters = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (a, l) = (Mutex::new(Some(answers)), letters.clone());
        let of = move |_: &'static Cap| -> Option<Box<dyn Transport>> {
            Some(Box::new(Script {
                answers: Mutex::new(a.lock().unwrap().take().unwrap_or_default()),
                letters: l.clone(),
            }))
        };
        let c = pass(b, &of, carry, now);
        let got = letters.lock().unwrap().clone();
        (c, got)
    }

    fn answer(t: &str) -> Result<Sent, TransportError> {
        Ok(Sent::Answered { text: t.into() })
    }

    /// The daily cap (Andy 12-22): at the cap a letter waits, the conversation is told, and the
    /// letter is not closed; 「長時間不限制」 does not lift it.
    #[test]
    fn at_the_daily_cap_a_letter_waits_and_is_told() {
        let b = book(3);
        let mut carry = Carry::default();
        for i in 0..crate::bot::day_cap::DEFAULT {
            carry
                .day
                .note(transport_api::GROK, 1000 - 500 + i64::from(i));
        }
        let (c, letters) = run(&b, vec![answer("一")], &mut carry, 1000);
        assert!(letters.is_empty(), "reason: sent_past_the_daily_cap");
        assert_eq!(c.waiting, 1);
        assert!(
            b.closed.lock().unwrap().is_empty(),
            "reason: capped_letter_dropped"
        );
        let said = b.said.lock().unwrap();
        assert!(said
            .iter()
            .any(|(k, t)| k.starts_with("day_cap:seat_g:") && t.contains("沒有丟")));
    }

    /// The day's count is kept in aibd's data folder, so a restart does not start it over.
    #[test]
    fn the_daily_count_is_kept_on_disk_for_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let b = book(1);
        let mut carry = Carry::kept_in(d.path());
        let (c, letters) = run(&b, vec![answer("一")], &mut carry, 1000);
        assert_eq!((c.answered, letters.len()), (1, 1));
        let kept = crate::bot::day_cap::DayBook::load(d.path());
        assert_eq!(
            kept.count(transport_api::GROK, 1000),
            1,
            "reason: daily_count_not_kept"
        );
    }

    /// 「長時間不限制」 lifts the hourly cap only; the paid API's daily cap holds (Andy 12-22),
    /// and the page's own number is the cap.
    #[test]
    fn the_long_run_switch_does_not_lift_the_daily_cap() {
        let mut b = book(1);
        b.shared = Some(serde_json::json!({"values": {
            crate::bot::long_run::FIELD: transport_api::GROK,
            crate::bot::day_cap::FIELD: 2,
        }}));
        let mut carry = Carry::default();
        carry.day.note(transport_api::GROK, 900);
        carry.day.note(transport_api::GROK, 950);
        let (c, letters) = run(&b, vec![answer("一")], &mut carry, 1000);
        assert!(letters.is_empty(), "reason: long_run_lifted_daily_cap");
        assert_eq!(c.waiting, 1);
    }

    /// An answer its conversation does not take (twenty seat posts in a row, say) is kept: the
    /// API is paid once for it, the conversation's later letters wait behind it, and it is
    /// posted when the conversation takes posts again.
    #[test]
    fn a_letter_no_post_can_answer_is_not_paid_for() {
        let b = book(1);
        b.waiting.lock().unwrap()[0].post_id = None;
        let (c, letters) = run(&b, vec![answer("一")], &mut Carry::default(), 1000);
        assert_eq!(
            (c.failed, letters.len()),
            (1, 0),
            "reason: paid_for_no_place"
        );
        assert_eq!(b.closed.lock().unwrap()[0].1, NO_PLACE);
    }

    #[test]
    fn an_answer_the_conversation_does_not_take_is_not_asked_for_again() {
        let b = book(2);
        *b.full.lock().unwrap() = true;
        let mut carry = Carry::default();
        let (c, letters) = run(&b, vec![answer("答案")], &mut carry, 1000);
        assert_eq!((letters.len(), c.answered, c.waiting), (1, 0, 2));
        for now in [1060, 1120, 1180] {
            let (_, letters) = run(&b, vec![answer("又問")], &mut carry, now);
            assert!(letters.is_empty(), "reason: api_paid_again_for_one_letter");
        }
        assert!(b.closed.lock().unwrap().is_empty(), "the letter stays open");
        *b.full.lock().unwrap() = false;
        assert_eq!(crate::bot::held::retry(&b, 1240, &|_| true), 1);
        assert_eq!(b.said.lock().unwrap()[0].1, "答案");
        assert_eq!(b.closed.lock().unwrap()[0].1, ANSWERED);
        let (c, letters) = run(&b, vec![answer("二")], &mut carry, 1240);
        assert_eq!((letters.len(), c.answered), (1, 1), "the next letter goes");
    }

    /// A refusal that could not be said is held too, not sent to the API again.
    #[test]
    fn a_failure_that_cannot_be_told_is_not_sent_again() {
        let b = book(1);
        *b.full.lock().unwrap() = true;
        let mut carry = Carry::default();
        run(
            &b,
            vec![Err(TransportError::NoCredentials)],
            &mut carry,
            1000,
        );
        let (_, letters) = run(&b, vec![answer("又問")], &mut carry, 1060);
        assert!(letters.is_empty(), "reason: refused_letter_sent_again");
        *b.full.lock().unwrap() = false;
        assert_eq!(crate::bot::held::retry(&b, 1120, &|_| true), 1);
        assert!(b.said.lock().unwrap()[0].1.contains("金鑰"));
        assert_eq!(b.closed.lock().unwrap()[0].1, NOT_SENT);
    }

    /// The day's count is on disk before the request goes, so an aibd stopped while the API
    /// answers (a swap in the middle of a long answer) still counts what was paid.
    #[test]
    fn the_daily_count_is_on_disk_before_the_answer() {
        struct Looks(PathBuf, std::sync::Arc<Mutex<usize>>);
        impl Transport for Looks {
            fn cap(&self) -> &'static Cap {
                caps::of(transport_api::GROK).unwrap()
            }
            fn send(&self, _: &Letter) -> Result<Sent, TransportError> {
                *self.1.lock().unwrap() =
                    crate::bot::day_cap::DayBook::load(&self.0).count(transport_api::GROK, 1000);
                answer("好")
            }
            fn poll(&self) -> Result<Vec<Response>, TransportError> {
                Ok(Vec::new())
            }
            fn health(&self) -> Health {
                Health::untried()
            }
        }
        let d = tempfile::tempdir().unwrap();
        let n = std::sync::Arc::new(Mutex::new(0));
        let (dir, n2) = (d.path().to_path_buf(), n.clone());
        let of = move |_: &'static Cap| -> Option<Box<dyn Transport>> {
            Some(Box::new(Looks(dir.clone(), n2.clone())))
        };
        pass(&book(1), &of, &mut Carry::kept_in(d.path()), 1000);
        assert_eq!(*n.lock().unwrap(), 1, "reason: counted_after_the_answer");
    }

    /// The loop guard (Andy 12-20): a seat it paused is sent nothing by the API.
    #[test]
    fn a_paused_api_seat_is_sent_nothing() {
        let mut b = book(2);
        b.paused = vec!["seat_g".into()];
        let (c, letters) = run(
            &b,
            vec![answer("一"), answer("二")],
            &mut Carry::default(),
            1000,
        );
        assert!(letters.is_empty(), "reason: paused_api_seat_sent_to");
        assert_eq!(c.answered, 0);
        assert!(b.closed.lock().unwrap().is_empty());
    }

    /// The loop guard after an API's answer: the thread looping ⇒ the line is said under aibd's
    /// name and the seat's later letters wait.
    #[test]
    fn a_looping_api_answer_pauses_the_seat() {
        let mut b = book(2);
        b.loops = true;
        let (c, letters) = run(
            &b,
            vec![answer("一"), answer("二")],
            &mut Carry::default(),
            1000,
        );
        assert_eq!(c.answered, 1);
        assert_eq!(
            letters.len(),
            1,
            "reason: loop_not_checked_after_api_answer"
        );
        let said = b.said.lock().unwrap();
        assert!(said
            .iter()
            .any(|(k, t)| k.starts_with("loop_paused:seat_g:") && t.starts_with(BY_AIBD)));
    }

    #[test]
    fn a_waiting_line_is_sent_and_its_answer_posted_as_the_seat() {
        let b = book(1);
        let (c, letters) = run(&b, vec![answer("答案")], &mut Carry::default(), 1000);
        assert_eq!(c.answered, 1);
        assert_eq!(letters.len(), 1, "reason: duet_line_not_carried_here");
        let l = &letters[0];
        assert_eq!((l.seat.as_str(), l.text.as_str()), ("seat_g", "問題 0"));
        assert_eq!(l.images, [PathBuf::from("/x/a.PNG")]);
        assert_eq!(l.files, [PathBuf::from("/x/b.pdf")]);
        assert_eq!(l.history.len(), 1);
        assert_eq!(
            *b.said.lock().unwrap(),
            [("api:q_0000000000000000".to_owned(), "答案".to_owned())]
        );
        assert_eq!(
            b.closed.lock().unwrap()[0],
            ("q_0000000000000000".to_owned(), ANSWERED.to_owned())
        );
        assert_eq!(b.delivered.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_failed_send_is_tried_on_the_next_passes_three_times_then_told() {
        let b = book(1);
        let mut carry = Carry::default();
        let busy = || Err(TransportError::Failed("對方忙線".into()));
        for (i, t) in [1000, 1001].into_iter().enumerate() {
            let (c, _) = run(&b, vec![busy()], &mut carry, t);
            assert_eq!((c.waiting, c.failed), (1, 0), "try {}", i + 1);
            assert!(b.said.lock().unwrap().is_empty());
        }
        let (c, _) = run(&b, vec![busy()], &mut carry, 1002);
        assert_eq!(c.failed, 1);
        let said = b.said.lock().unwrap();
        assert!(said[0].1.starts_with(BY_AIBD) && said[0].1.contains("對方忙線"));
        assert_eq!(b.closed.lock().unwrap()[0].1, NOT_SENT);
        assert!(carry.tries.is_empty());
    }

    #[test]
    fn a_refusal_is_told_at_once() {
        let b = book(1);
        let (c, _) = run(
            &b,
            vec![Err(TransportError::NoCredentials)],
            &mut Carry::default(),
            1000,
        );
        assert_eq!(c.failed, 1);
        assert!(b.said.lock().unwrap()[0].1.contains("金鑰"));
    }

    #[test]
    fn six_letters_a_minute_then_the_rest_wait() {
        let b = book(8);
        let mut carry = Carry::default();
        let (c, letters) = run(&b, (0..8).map(|_| answer("ok")).collect(), &mut carry, 1000);
        assert_eq!((c.answered, c.waiting), (6, 1));
        assert_eq!(letters.len(), 6);
        let (c, _) = run(&b, (0..2).map(|_| answer("ok")).collect(), &mut carry, 1030);
        assert_eq!(c.answered, 0, "reason: same_minute");
        let (c, _) = run(&b, (0..2).map(|_| answer("ok")).collect(), &mut carry, 1061);
        assert_eq!(c.answered, 2);
    }

    #[test]
    fn too_long_or_not_set_is_told_and_nothing_is_sent() {
        let b = book(0);
        b.waiting.lock().unwrap().push(Waiting {
            id: "q_1111111111111111".into(),
            seat: "seat_g".into(),
            thread: "th_1".into(),
            post_id: Some("p".into()),
            text: "字".repeat(8001),
        });
        let (c, letters) = run(&b, vec![], &mut Carry::default(), 1000);
        assert_eq!((c.failed, letters.len()), (1, 0));
        assert!(b.said.lock().unwrap()[0].1.contains("8000"));

        let b = book(1);
        let none = |_: &'static Cap| -> Option<Box<dyn Transport>> { None };
        let c = pass(&b, &none, &mut Carry::default(), 1000);
        assert_eq!(c.failed, 1);
        assert!(b.said.lock().unwrap()[0].1.contains("網址和模型"));
    }

    #[test]
    fn pictures_are_told_by_their_names() {
        assert!(is_picture(Path::new("/a/b.JPG")) && is_picture(Path::new("x.webp")));
        assert!(!is_picture(Path::new("x.pdf")) && !is_picture(Path::new("png")));
    }

    #[test]
    fn readiness_names_what_is_missing() {
        let d = tempfile::tempdir().unwrap();
        assert!(!any_set(d.path()));
        std::fs::write(
            d.path()
                .join(transport_api::settings_file(transport_api::GROK)),
            r#"{"base_url":"https://a.test/v1","model":"m"}"#,
        )
        .unwrap();
        assert!(any_set(d.path()));
        // the mailbox's readiness is not the API row's
        let mut rows = serde_json::json!([
            {"id": caps::DUET, "open": true},
            {"id": transport_api::GROK, "open": true}
        ]);
        fill_rows(&mut rows, Some(d.path()));
        assert_eq!(rows[0]["open"], true);
        assert_eq!(rows[1]["open"], false);
        assert!(rows[1]["reason"].is_string());
        assert_eq!(not_ready_for(d.path(), "claude"), Some("not_carried"));
        assert!(live_transport(d.path(), caps::of(caps::DUET).unwrap()).is_none());
        assert!(live_transport(d.path(), caps::of(transport_api::GROK).unwrap()).is_some());
    }
}
