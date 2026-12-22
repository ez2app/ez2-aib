//! What each key has cost this month, counted here before a message goes out (Andy: 「有設上限才
//! 自動用」). The numbers are this computer's own count, not the provider's bill.
//!
//! - Before a message is sent the most it can cost is taken off ([`Ledger::reserve`]) and that is
//!   on disk first; only then is there a [`Permit`], and without one nothing can be sent. What is
//!   counted, what is still out and this one together never pass the cap.
//! - After it ([`Ledger::settle`]) the real cost takes its place. A cost the provider did not
//!   say, or said in a way that is not understood, counts as the whole hold: never as nothing.
//! - aibd stopping between the two: at the next start the hold is counted whole
//!   ([`Ledger::recover`]) and the message is never sent again by itself.
//! - A cost above the hold means the hold was worked out wrong: it is counted as it is, and the
//!   key stops until the person looks.
//! - The month is UTC's and only goes forward: a clock set back does not give the money back.
//!
//! Amounts are whole millionths of a US dollar, rounded up.

use super::KeyId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BOOK_V: u32 = 1;
const BOOK_MAX: u64 = 4 * 1024 * 1024;
/// How many past messages of a key are kept to look at.
pub const LAST_MAX: usize = 100;

/// Why a key stopped until the person looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pause {
    /// A message cost more than was held for it.
    OverHold,
    /// The provider used the person's key at another company, whose cost is not told here.
    Byok,
}

/// How a cost was known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The provider said it.
    Reported,
    /// It did not: the whole hold.
    Estimated,
    /// Nothing went out.
    NotSent,
    /// aibd stopped meanwhile: the whole hold.
    Stopped,
}

/// Money held for a message that is out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hold {
    pub id: String,
    pub seat: String,
    pub at: u64,
    pub month: String,
    pub hold_micro: u64,
}

/// A message that is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Past {
    pub id: String,
    pub at: u64,
    pub hold_micro: u64,
    pub cost_micro: u64,
    pub how: How,
}

/// One key's month.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    /// `2026-12`.
    pub month: String,
    pub settled_micro: u64,
    /// The person was told that it is near its cap this month.
    pub warned: bool,
    pub paused: Option<Pause>,
    pub open: Vec<Hold>,
    pub last: Vec<Past>,
}

impl Account {
    /// The month goes forward with the clock, never back.
    fn turn_to(&mut self, month: &str) {
        if month > self.month.as_str() {
            self.month = month.to_owned();
            self.settled_micro = 0;
            self.warned = false;
        }
    }

    /// Counted and still out, this month.
    pub fn used_micro(&self) -> u64 {
        self.open
            .iter()
            .filter(|h| h.month == self.month)
            .fold(self.settled_micro, |a, h| a.saturating_add(h.hold_micro))
    }

    fn close(&mut self, h: Hold, cost: u64, how: How, at: u64) {
        // one sent last month is that month's
        if h.month == self.month {
            self.settled_micro = self.settled_micro.saturating_add(cost);
        }
        self.last.push(Past {
            id: h.id,
            at,
            hold_micro: h.hold_micro,
            cost_micro: cost,
            how,
        });
        let over = self.last.len().saturating_sub(LAST_MAX);
        self.last.drain(..over);
    }
}

/// `<data>/vault/spend.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub v: u32,
    pub keys: BTreeMap<KeyId, Account>,
}

/// Why nothing may be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpendNo {
    /// The key has no cap.
    NoCap,
    CapReached,
    /// Something is left, not enough for this one.
    NotEnough {
        left: u64,
        need: u64,
    },
    Paused(Pause),
    /// The count cannot be read or written: nothing is sent while it is so.
    BookUnread,
}

impl SpendNo {
    pub fn code(self) -> &'static str {
        match self {
            SpendNo::NoCap => "api_seat_no_cap",
            SpendNo::CapReached => "cap_reached",
            SpendNo::NotEnough { .. } => "not_enough",
            SpendNo::Paused(_) => "key_paused",
            SpendNo::BookUnread => "spend_book_unread",
        }
    }
}

/// The money for one message is held and on disk: what a send takes. Only [`Ledger::reserve`]
/// makes one, it is used once, and it cannot be copied.
#[derive(Debug)]
#[must_use = "a permit is money held: settle it"]
pub struct Permit {
    key: KeyId,
    id: String,
    hold_micro: u64,
}

impl Permit {
    pub fn key(&self) -> &KeyId {
        &self.key
    }
    pub fn hold_micro(&self) -> u64 {
        self.hold_micro
    }
}

/// How a message ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The provider said what it cost.
    Reported(u64),
    /// It may have been charged and what is not known.
    Unknown,
    /// It surely did not go out, or was turned away before it was given to a model.
    NotSent,
    /// It went on the person's key at another company.
    Byok,
}

/// What was counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    pub cost_micro: u64,
    pub how: How,
    /// The key stopped with this one.
    pub paused: Option<Pause>,
}

/// `2026-12` of a unix time (UTC, as OpenRouter's own month).
pub fn month_of(now: u64) -> String {
    let (y, m, ..) = crate::web_custom::civil(now);
    format!("{y:04}-{m:02}")
}

/// A whole number of millionths, rounded up, of a decimal number of dollars as JSON writes one
/// (`0.00014`, `1.4e-4`); `None`: not one, or below nothing. One too large to hold is the
/// largest.
pub(super) fn micro_of(text: &str) -> Option<u64> {
    let (number, exp) = match text.split_once(['e', 'E']) {
        Some((n, e)) => (n, e.strip_prefix('+').unwrap_or(e).parse::<i64>().ok()?),
        None => (text, 0),
    };
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() || !(whole.bytes().chain(part.bytes())).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{whole}{part}");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    // the value is digits × 10^(at) millionths
    let at = exp
        .saturating_sub(i64::try_from(part.len()).ok()?)
        .saturating_add(6);
    if at >= 0 {
        let zeros = usize::try_from(at).ok().filter(|z| *z <= 20);
        let whole = zeros.and_then(|z| format!("{digits}{}", "0".repeat(z)).parse::<u64>().ok());
        return Some(whole.unwrap_or(u64::MAX));
    }
    let drop = usize::try_from(at.unsigned_abs()).unwrap_or(usize::MAX);
    let kept = digits.len().saturating_sub(drop);
    let more = digits.as_bytes()[kept..].iter().any(|b| *b != b'0');
    let n = match &digits[..kept] {
        "" => 0,
        d => d.parse::<u64>().unwrap_or(u64::MAX),
    };
    Some(n.saturating_add(u64::from(more)))
}

/// What the answer's `usage` says it cost. `paid`: the model has a price. Not there, not a
/// number, below nothing, or nothing for a paid model that did work ⇒ [`End::Unknown`], which
/// counts the whole hold.
pub fn end_of(usage: Option<&Value>, paid: bool) -> End {
    let Some(u) = usage else { return End::Unknown };
    if u.get("is_byok").and_then(Value::as_bool) == Some(true) {
        return End::Byok;
    }
    let cost = match u.get("cost") {
        Some(Value::Number(n)) => micro_of(&n.to_string()),
        _ => None,
    };
    // work is taken as done unless the answer says none was
    let idle = u.get("total_tokens").and_then(Value::as_u64) == Some(0);
    match cost {
        Some(0) if paid && !idle => End::Unknown,
        Some(c) => End::Reported(c),
        None => End::Unknown,
    }
}

impl Default for Book {
    fn default() -> Book {
        Book {
            v: BOOK_V,
            keys: BTreeMap::new(),
        }
    }
}

impl Book {
    fn reserve(
        &mut self,
        key: &KeyId,
        cap: Option<u64>,
        hold_micro: u64,
        seat: &str,
        id: String,
        now: u64,
    ) -> Result<Permit, SpendNo> {
        let cap = cap.filter(|c| *c > 0).ok_or(SpendNo::NoCap)?;
        let a = self.keys.entry(key.clone()).or_default();
        a.turn_to(&month_of(now));
        if let Some(why) = a.paused {
            return Err(SpendNo::Paused(why));
        }
        let left = cap.saturating_sub(a.used_micro());
        if left == 0 {
            return Err(SpendNo::CapReached);
        }
        if hold_micro > left {
            return Err(SpendNo::NotEnough {
                left,
                need: hold_micro,
            });
        }
        a.open.push(Hold {
            id: id.clone(),
            seat: seat.to_owned(),
            at: now,
            month: a.month.clone(),
            hold_micro,
        });
        Ok(Permit {
            key: key.clone(),
            id,
            hold_micro,
        })
    }

    fn settle(&mut self, p: &Permit, end: End, now: u64) -> Option<Settled> {
        let a = self.keys.get_mut(&p.key)?;
        let at = a.open.iter().position(|h| h.id == p.id)?;
        a.turn_to(&month_of(now));
        let h = a.open.remove(at);
        let (cost_micro, how, paused) = match end {
            End::Reported(c) if c > h.hold_micro => (c, How::Reported, Some(Pause::OverHold)),
            End::Reported(c) => (c, How::Reported, None),
            End::Unknown => (h.hold_micro, How::Estimated, None),
            End::NotSent => (0, How::NotSent, None),
            End::Byok => (h.hold_micro, How::Estimated, Some(Pause::Byok)),
        };
        a.close(h, cost_micro, how, now);
        a.paused = a.paused.or(paused);
        Some(Settled {
            cost_micro,
            how,
            paused,
        })
    }
}

/// The book on disk. Every change is read, worked out and written under one lock, and none is
/// held while a message is out.
pub struct Ledger {
    path: PathBuf,
    one: Mutex<()>,
}

impl Ledger {
    pub fn new(path: &Path) -> Ledger {
        Ledger {
            path: path.to_path_buf(),
            one: Mutex::new(()),
        }
    }

    /// The book now. `used`: the index says a key was used before, so a book that is not there
    /// was taken away, and is not a new one.
    pub fn book(&self, used: bool) -> Result<Book, SpendNo> {
        let bytes = super::read_own(&self.path, BOOK_MAX).map_err(|()| SpendNo::BookUnread)?;
        let Some(bytes) = bytes else {
            return if used {
                Err(SpendNo::BookUnread)
            } else {
                Ok(Book::default())
            };
        };
        serde_json::from_slice::<Book>(&bytes)
            .ok()
            .filter(|b| b.v == BOOK_V)
            .ok_or(SpendNo::BookUnread)
    }

    fn change<T>(
        &self,
        used: bool,
        f: impl FnOnce(&mut Book) -> Result<T, SpendNo>,
    ) -> Result<T, SpendNo> {
        let _one = self
            .one
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut b = self.book(used)?;
        let out = f(&mut b)?;
        let bytes = serde_json::to_vec(&b).map_err(|_| SpendNo::BookUnread)?;
        crate::platform::write_private_file(&self.path, &bytes).map_err(|_| SpendNo::BookUnread)?;
        Ok(out)
    }

    /// Hold `hold_micro` of `key` for a message of `seat`: on disk before this returns.
    pub fn reserve(
        &self,
        key: &KeyId,
        cap: Option<u64>,
        used: bool,
        hold_micro: u64,
        seat: &str,
        now: u64,
    ) -> Result<Permit, SpendNo> {
        let id = crate::sessions::new_id("sp_").map_err(|_| SpendNo::BookUnread)?;
        self.change(used, |b| b.reserve(key, cap, hold_micro, seat, id, now))
    }

    /// The message is over. `Err`: it could not be written; the hold stays and is counted whole
    /// at the next start.
    pub fn settle(&self, p: Permit, end: End, now: u64) -> Result<Settled, SpendNo> {
        self.change(true, |b| b.settle(&p, end, now).ok_or(SpendNo::BookUnread))
    }

    /// At start: what aibd had out when it stopped is counted whole. Whose seats they were.
    pub fn recover(&self, used: bool, now: u64) -> Result<Vec<(KeyId, String)>, SpendNo> {
        if self.book(used)?.keys.values().all(|a| a.open.is_empty()) {
            return Ok(Vec::new());
        }
        self.change(used, |b| {
            let mut out = Vec::new();
            for (k, a) in &mut b.keys {
                for h in std::mem::take(&mut a.open) {
                    out.push((k.clone(), h.seat.clone()));
                    let whole = h.hold_micro;
                    a.close(h, whole, How::Stopped, now);
                }
            }
            Ok(out)
        })
    }

    /// The person looked and starts the key again (their fingerprint is the caller's to ask).
    pub fn resume(&self, key: &KeyId) -> Result<(), SpendNo> {
        self.change(true, |b| {
            if let Some(a) = b.keys.get_mut(key) {
                a.paused = None;
            }
            Ok(())
        })
    }

    /// `true` once a month: the key has used eight tenths of its cap.
    pub fn near(&self, key: &KeyId, cap: u64) -> Result<bool, SpendNo> {
        self.change(true, |b| {
            let Some(a) = b.keys.get_mut(key) else {
                return Ok(false);
            };
            let near = u128::from(a.used_micro()) * 10 >= u128::from(cap) * 8;
            let tell = near && !a.warned;
            a.warned |= near;
            Ok(tell)
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;
    use serde_json::json;

    /// 2026-12-31T23:59:00Z.
    const LATE: u64 = 1_798_761_540;

    fn key() -> KeyId {
        KeyId::parse("vk_0123456789abcdef").unwrap()
    }

    fn ledger() -> (tempfile::TempDir, Ledger) {
        let d = tempfile::tempdir().unwrap();
        let l = Ledger::new(&d.path().join("spend.json"));
        (d, l)
    }

    fn hold(l: &Ledger, cap: u64, n: u64, now: u64) -> Result<Permit, SpendNo> {
        l.reserve(&key(), Some(cap), false, n, "seat_a", now)
    }

    fn account(l: &Ledger) -> Account {
        l.book(true).unwrap().keys[&key()].clone()
    }

    #[test]
    fn the_cap_is_reached_exactly_and_never_passed() {
        let (_d, l) = ledger();
        let one = hold(&l, 100, 60, LATE).unwrap();
        assert_eq!(one.hold_micro(), 60);
        // still out counts too
        assert_eq!(
            hold(&l, 100, 41, LATE).unwrap_err(),
            SpendNo::NotEnough { left: 40, need: 41 },
            "reason: open_not_counted"
        );
        let two = hold(&l, 100, 40, LATE).expect("reason: exact_cap_refused");
        assert_eq!(hold(&l, 100, 1, LATE).unwrap_err(), SpendNo::CapReached);
        // what was not used of a hold is free again
        l.settle(one, End::Reported(10), LATE).unwrap();
        l.settle(two, End::NotSent, LATE).unwrap();
        assert_eq!(account(&l).used_micro(), 10);
        let three = hold(&l, 100, 90, LATE).unwrap();
        l.settle(three, End::Reported(90), LATE).unwrap();
        assert_eq!(hold(&l, 100, 1, LATE).unwrap_err(), SpendNo::CapReached);
    }

    #[test]
    fn no_cap_sends_nothing() {
        let (_d, l) = ledger();
        for cap in [None, Some(0)] {
            let r = l.reserve(&key(), cap, false, 1, "seat_a", LATE);
            assert_eq!(r.unwrap_err(), SpendNo::NoCap, "reason: sent_without_cap");
        }
    }

    #[test]
    fn two_at_once_do_not_both_get_the_last_of_it() {
        let (_d, l) = ledger();
        let won: usize = std::thread::scope(|s| {
            let t: Vec<_> = (0..8)
                .map(|_| s.spawn(|| usize::from(hold(&l, 100, 60, LATE).is_ok())))
                .collect();
            t.into_iter().map(|t| t.join().unwrap()).sum()
        });
        assert_eq!(won, 1, "reason: both_got_it");
        assert_eq!(account(&l).open.len(), 1);
    }

    #[test]
    fn a_cost_that_is_not_known_is_the_whole_hold() {
        let e = |u: Value| end_of(Some(&u), true);
        assert_eq!(end_of(None, true), End::Unknown);
        for u in [
            json!({}),
            json!({"cost": null}),
            json!({"cost": "0.1"}),
            json!({"cost": -0.1}),
            json!({"cost": 0}),
            json!({"cost": 0, "total_tokens": 9}),
            json!({"cost": {"a": 1}}),
        ] {
            assert_eq!(e(u.clone()), End::Unknown, "reason: taken_as_known {u}");
        }
        assert_eq!(e(json!({"cost": 0, "total_tokens": 0})), End::Reported(0));
        assert_eq!(
            end_of(Some(&json!({"cost": 0, "total_tokens": 9})), false),
            End::Reported(0)
        );
        assert_eq!(e(json!({"cost": 0.1, "is_byok": true})), End::Byok);
        assert_eq!(
            e(json!({"cost": 0.1, "is_byok": false})),
            End::Reported(100_000)
        );

        let (_d, l) = ledger();
        let p = hold(&l, 100, 60, LATE).unwrap();
        let s = l.settle(p, End::Unknown, LATE).unwrap();
        assert_eq!((s.cost_micro, s.how), (60, How::Estimated));
        assert_eq!(account(&l).settled_micro, 60, "reason: unknown_was_free");
    }

    #[test]
    fn dollars_are_rounded_up_to_a_millionth() {
        for (t, want) in [
            ("0", Some(0)),
            ("0.0", Some(0)),
            ("0.000001", Some(1)),
            ("0.0000001", Some(1)),
            ("1.4e-7", Some(1)),
            ("0.0000010000001", Some(2)),
            ("0.00014", Some(140)),
            ("1.4e-4", Some(140)),
            ("1.5", Some(1_500_000)),
            ("12", Some(12_000_000)),
            ("1e+3", Some(1_000_000_000)),
            ("1e300", Some(u64::MAX)),
            ("99999999999999999999", Some(u64::MAX)),
            ("-1", None),
            ("", None),
            (".5", None),
            ("1.2.3", None),
            ("NaN", None),
        ] {
            assert_eq!(micro_of(t), want, "reason: wrong_amount {t}");
        }
    }

    #[test]
    fn a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key() {
        let (_d, l) = ledger();
        let p = hold(&l, 100, 60, LATE).unwrap();
        let s = l.settle(p, End::Reported(5_000_000_000), LATE).unwrap();
        assert_eq!(s.paused, Some(Pause::OverHold));
        assert_eq!(
            account(&l).settled_micro,
            5_000_000_000,
            "reason: cut_to_the_hold"
        );
        // also when the cap is raised, or the month is over
        let no = SpendNo::Paused(Pause::OverHold);
        for now in [LATE, LATE + 86_400] {
            assert_eq!(
                hold(&l, u64::MAX, 1, now).unwrap_err(),
                no,
                "reason: goes_on"
            );
        }
        l.resume(&key()).unwrap();
        assert!(hold(&l, 100, 1, LATE + 86_400).is_ok());
        // a key at another company: nothing here can tell its cost
        let (_d, l) = ledger();
        let p = hold(&l, 100, 60, LATE).unwrap();
        let s = l.settle(p, End::Byok, LATE).unwrap();
        assert_eq!((s.cost_micro, s.paused), (60, Some(Pause::Byok)));
    }

    #[test]
    fn what_was_out_when_aibd_stopped_is_counted_whole() {
        let (d, l) = ledger();
        assert_eq!(l.recover(false, LATE), Ok(Vec::new()));
        assert!(
            !d.path().join("spend.json").exists(),
            "reason: made_unasked"
        );
        drop(hold(&l, 100, 60, LATE).unwrap());
        // the hold was on disk before the message could go
        let again = Ledger::new(&d.path().join("spend.json"));
        assert_eq!(
            again.recover(true, LATE + 5).unwrap(),
            [(key(), "seat_a".to_owned())]
        );
        let a = account(&again);
        assert!(a.open.is_empty());
        assert_eq!(a.settled_micro, 60, "reason: given_back");
        assert_eq!(a.last[0].how, How::Stopped);
        assert_eq!(again.recover(true, LATE + 9), Ok(Vec::new()));
    }

    #[test]
    fn a_month_starts_on_its_first_day_in_utc_and_never_goes_back() {
        assert_eq!(month_of(LATE), "2026-12");
        assert_eq!(month_of(LATE + 60), "2027-01");
        let (_d, l) = ledger();
        let old = hold(&l, 100, 60, LATE).unwrap();
        let p = hold(&l, 100, 40, LATE).unwrap();
        l.settle(p, End::Reported(40), LATE).unwrap();
        // one sent in the old month and answered in the new is the old one's
        let new = hold(&l, 100, 100, LATE + 60).expect("reason: old_month_counted");
        l.settle(old, End::Reported(60), LATE + 61).unwrap();
        assert_eq!(account(&l).used_micro(), 100);
        l.settle(new, End::Reported(100), LATE + 62).unwrap();
        // the clock set back: nothing is given back
        assert_eq!(
            hold(&l, 100, 1, LATE).unwrap_err(),
            SpendNo::CapReached,
            "reason: clock_gives_money_back"
        );
        assert_eq!(account(&l).month, "2027-01");
    }

    #[test]
    fn a_book_that_is_not_whole_or_is_gone_sends_nothing() {
        let (d, l) = ledger();
        let p = d.path().join("spend.json");
        drop(hold(&l, 100, 1, LATE).unwrap());
        let good = std::fs::read_to_string(&p).unwrap();
        for bad in [
            "{}".to_owned(),
            good.replace("\"v\":1", "\"v\":2"),
            good.replace("\"warned\"", "\"more\":1,\"warned\""),
            good[..good.len() - 1].to_owned(),
        ] {
            crate::platform::write_private_file(&p, bad.as_bytes()).unwrap();
            assert_eq!(
                hold(&l, 100, 1, LATE).unwrap_err(),
                SpendNo::BookUnread,
                "reason: sent_anyway"
            );
            assert_eq!(std::fs::read_to_string(&p).unwrap(), bad);
        }
        std::fs::remove_file(&p).unwrap();
        let r = l.reserve(&key(), Some(100), true, 1, "seat_a", LATE);
        assert_eq!(
            r.unwrap_err(),
            SpendNo::BookUnread,
            "reason: gone_book_is_new"
        );
        // a book that cannot be written: no permit
        let nowhere = Ledger::new(&d.path().join("no/such/spend.json"));
        assert_eq!(
            hold(&nowhere, 100, 1, LATE).unwrap_err(),
            SpendNo::BookUnread,
            "reason: permit_not_on_disk"
        );
    }

    #[test]
    fn near_the_cap_is_told_once_a_month() {
        let (_d, l) = ledger();
        let p = hold(&l, 100, 79, LATE).unwrap();
        assert_eq!(l.near(&key(), 100), Ok(false));
        l.settle(p, End::Reported(79), LATE).unwrap();
        drop(hold(&l, 100, 1, LATE).unwrap());
        assert_eq!(l.near(&key(), 100), Ok(true), "reason: not_told");
        assert_eq!(l.near(&key(), 100), Ok(false), "reason: told_twice");
        drop(hold(&l, 100, 80, LATE + 60).unwrap());
        assert_eq!(l.near(&key(), 100), Ok(true), "reason: next_month_not_told");
    }

    #[test]
    fn the_last_ones_kept_do_not_grow() {
        let (_d, l) = ledger();
        for _ in 0..LAST_MAX + 3 {
            let p = hold(&l, 1_000, 1, LATE).unwrap();
            l.settle(p, End::Reported(1), LATE).unwrap();
        }
        let a = account(&l);
        assert_eq!((a.last.len(), a.settled_micro), (LAST_MAX, 103));
    }
}
