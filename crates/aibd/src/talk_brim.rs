//! 「快滿,先停互傳」 (DESIGN-talk-open-18992-1219-r2 §二 2): at the talk limit `unlimited` a seat
//! is not written to while no account it can go on with is below the brim.
//!
//! Its own name: 「快用完」 is a key at 80% of its cap ([`crate::account_relay::NEAR_CAP`]), said
//! on the accounts page; the brim stops letters and is closer to the end. A reading at the brim
//! stays until the window resets or a newer reading comes (a window only fills); a lower one, or
//! one with no reset time, is not known after half an hour, and what is not known is sent.

use crate::account_relay::Book;
use serde_json::Value;
use std::collections::BTreeMap;

/// The five-hour window, in percent.
pub const FIVE_HOURS: f64 = 95.0;
/// The seven-day window: closer to the end, since it may stop for days.
pub const SEVEN_DAYS: f64 = 98.0;
/// A key's spend this month, of its cap.
pub const KEY: f64 = 0.95;
/// The refusal's code.
pub const CODE: &str = "talk_account_brimming";
/// Its words, for the seat that wrote it.
pub const WORDS: &str = "not sent: the account that seat runs on is almost at its limit, and it has no other to go on with; seats write to it again when the window resets, or when the person lets them on the page (對方的帳號快滿了,也沒有別的可以換,先停互傳)";
/// How long 「照樣繼續」 holds when the hold has no time of its own (a key's spend).
pub const GO_ON_SECS: u64 = 24 * 3600;

/// Why one account is at the brim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Window,
    Key,
    Disabled,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Window => "window",
            Why::Key => "key",
            Why::Disabled => "disabled",
        }
    }
}

/// One account at the brim: until when (none: no window says), and whether it is past use
/// altogether (its limit met, its cap reached, disabled), where no press helps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brim {
    pub why: Why,
    pub until: Option<u64>,
    pub hard: bool,
}

/// Whether account `id` is at the brim at `now`; `reading` is its list of windows, as
/// [`crate::account_usage::by_account`] gives it.
pub fn of_account(b: &Book, id: &str, reading: Option<&Value>, now: u64) -> Option<Brim> {
    if b.disabled.contains_key(id) {
        return Some(Brim {
            why: Why::Disabled,
            until: None,
            hard: true,
        });
    }
    if b.cap_reached_at(id, now) {
        return Some(Brim {
            why: Why::Key,
            until: None,
            hard: true,
        });
    }
    let met = b.limits.get(id).map(|l| l.until).filter(|t| *t > now);
    // its payment or login refused: past use as well, until its next try
    let again = b.trouble_at(id, now).map(|x| x.at + x.lasts());
    let met = met.max(again);
    let mut full = met.is_some();
    let mut until = met;
    for w in reading.and_then(Value::as_array).into_iter().flatten() {
        let brim = match w["name"].as_str() {
            Some("five_hour") => FIVE_HOURS,
            Some("seven_day") => SEVEN_DAYS,
            _ => continue,
        };
        if w["used_pct"].as_f64().is_none_or(|p| p < brim) {
            continue;
        }
        match w["resets_at"].as_u64() {
            // the window has reset since: what it said is over
            Some(t) if t <= now => {}
            // the last of the windows that hold it: an earlier one's reset does not free it
            Some(t) => {
                full = true;
                until = Some(until.map_or(t, |u| u.max(t)));
            }
            None => full |= w["stale"] != true,
        }
    }
    if full {
        return Some(Brim {
            why: Why::Window,
            until,
            hard: met.is_some(),
        });
    }
    let near_cap = b
        .key_caps_usd
        .get(id)
        .is_some_and(|cap| *cap > 0.0 && b.spent_at(id, now) >= cap * KEY);
    near_cap.then_some(Brim {
        why: Why::Key,
        until: None,
        hard: false,
    })
}

/// A seat no letter wakes now: why, until when, whether the person may let letters go on, and
/// the accounts it was judged by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub why: Why,
    pub until: Option<u64>,
    pub can_go_on: bool,
    pub accounts: Vec<String>,
    /// The one it runs on now.
    pub in_use: String,
}

/// Whether every one of `ids` (the accounts a seat can go on with) is at the brim. None of
/// them, or one that is not: the seat is written to.
pub fn held(
    b: &Book,
    ids: &[String],
    in_use: &str,
    readings: &BTreeMap<String, Value>,
    now: u64,
) -> Option<Held> {
    let mut brims = Vec::with_capacity(ids.len());
    for id in ids {
        brims.push(of_account(b, id, readings.get(id), now)?);
    }
    let first = *brims.first()?;
    // the account that frees first frees the seat
    let soonest = brims
        .iter()
        .filter(|x| x.until.is_some())
        .min_by_key(|x| x.until);
    let said = soonest.copied().unwrap_or(first);
    Some(Held {
        why: said.why,
        until: said.until,
        can_go_on: brims.iter().any(|x| !x.hard),
        accounts: ids.to_vec(),
        in_use: in_use.to_owned(),
    })
}

/// The accounts `seat` of `family` can go on with: with the account switch on, its whole order
/// (`usable` here); off, the one it runs on.
pub fn can_use(
    b: &Book,
    family: &str,
    seat: &str,
    in_use: &str,
    switches: bool,
    usable: impl Fn(&str) -> bool,
) -> Vec<String> {
    if !switches {
        return vec![in_use.to_owned()];
    }
    b.ordered_with(family, Some(seat))
        .into_iter()
        .filter(|id| id == in_use || (b.may_take(id, Some(seat)) && usable(id)))
        .collect()
}

/// The kept readings `family`'s accounts are judged by. With the account switch off a seat's
/// stream is kept under its brand alone, and is the first account's, as the accounts page shows
/// it ([`crate::account_relay::usage_rows`]).
fn rows_read(mut rows: Vec<Value>, family: &str, switches: bool) -> Vec<Value> {
    if switches {
        return rows;
    }
    let first = crate::account_relay::first_id(family);
    let brands = |r: &Value| {
        r["engine"] == family
            && r["account"].is_null()
            && r["tier"] == crate::account_usage::STREAM_TIER
    };
    // each window by itself: seen last from a seat still on another account, the brand's row is
    // not the first account's; else it is, in place of what was kept of that one before
    let at = |r: &Value| r["observed_at"].as_str().and_then(crate::revive::unix_of);
    for w in ["5h", "7d"] {
        let newest = |of: &dyn Fn(&Value) -> bool| {
            let mine = rows.iter().filter(|r| r["window"] == w && of(r));
            mine.filter_map(at).max()
        };
        let others = newest(&|r| {
            r["engine"] == family && r["account"].as_str().is_some_and(|a| a != first.as_str())
        });
        if others.is_some() && others >= newest(&brands) {
            rows.retain(|r| r["window"] != w || !brands(r));
        }
        if rows.iter().any(|r| r["window"] == w && brands(r)) {
            rows.retain(|r| r["window"] != w || r["account"] != first.as_str());
        }
    }
    for r in &mut rows {
        if brands(r) {
            r["account"] = Value::String(first.clone());
        }
    }
    rows
}

/// [`held`] for `seat` as this machine knows it now (reads the account book: call it off the
/// async threads). A seat whose program has no accounts here is never held.
pub fn held_now(seat: &str, provider: &str, now: u64) -> Option<Held> {
    let family = crate::account_relay::family(provider)?;
    let home = crate::plugins_page::home_now()?;
    let b = crate::account_relay::read_book(&home);
    let in_use = crate::account_relay::in_use(&b, seat, family.name);
    let switches = crate::plugins_page::builtin_on(&home, crate::account_relay::PLUGIN);
    let ids = can_use(&b, family.name, seat, &in_use, switches, |id| {
        crate::account_relay::usable(&home, id)
    });
    let rows = crate::account_usage::stored();
    let readings = crate::account_usage::by_account(
        &rows_read(rows, family.name, switches),
        i64::try_from(now).unwrap_or(i64::MAX),
    );
    held(&b, &ids, &in_use, &readings, now)
}

/// The seats whose letters are held, for the person's cards, and the ones the person let on.
#[derive(Debug, Default)]
pub struct Brims {
    up: BTreeMap<String, Up>,
    on: BTreeMap<String, GoOn>,
}

/// One held seat's card.
#[derive(Debug)]
struct Up {
    held: Held,
    since: i64,
    /// [`Held::until`] as the card says it.
    said: Option<String>,
}

/// 「照樣繼續」: this seat, on these accounts, till then. In memory: a restart asks again.
#[derive(Debug)]
struct GoOn {
    accounts: Vec<String>,
    in_use: String,
    until: u64,
}

impl Brims {
    /// Whether `seat`'s letters stop for `held`: not when the person let them go on with these
    /// very accounts, and one of them can still be used.
    pub fn stops(&mut self, seat: &str, held: &Held, said: Option<String>, now: u64) -> bool {
        let goes_on = held.can_go_on
            && self.on.get(seat).is_some_and(|g| {
                now < g.until && g.accounts == held.accounts && g.in_use == held.in_use
            });
        if goes_on {
            return false;
        }
        self.on.remove(seat);
        let since = self
            .up
            .get(seat)
            .filter(|u| shown(u, now))
            .map_or_else(|| i64::try_from(now).unwrap_or(i64::MAX), |u| u.since);
        let up = Up {
            held: held.clone(),
            since,
            said,
        };
        self.up.insert(seat.to_owned(), up);
        true
    }

    /// The seats with a card up, and what each was held for.
    pub fn up(&self) -> Vec<(String, Held)> {
        let one = |(s, u): (&String, &Up)| (s.clone(), u.held.clone());
        self.up.iter().map(one).collect()
    }

    /// `seat` has an account again: its card goes.
    pub fn free(&mut self, seat: &str) {
        self.up.remove(seat);
    }

    /// The person pressed 「照樣繼續」 on the card of `seat` made at `since`: until when it holds.
    /// `None`: no such card now, or one with no such button.
    pub fn go_on(&mut self, seat: &str, since: i64, now: u64) -> Option<u64> {
        let u = self
            .up
            .get(seat)
            .filter(|u| u.since == since && u.held.can_go_on && shown(u, now))?;
        let until = u.held.until.unwrap_or(now + GO_ON_SECS);
        let on = GoOn {
            accounts: u.held.accounts.clone(),
            in_use: u.held.in_use.clone(),
            until,
        };
        self.up.remove(seat);
        self.on.insert(seat.to_owned(), on);
        Some(until)
    }

    /// The cards up now: the seat, since when, why, what time frees it, whether it has the
    /// button.
    pub fn cards(&self, now: u64) -> Vec<(String, i64, Why, Option<String>, bool)> {
        self.up
            .iter()
            .filter(|(_, u)| shown(u, now))
            .map(|(s, u)| {
                (
                    s.clone(),
                    u.since,
                    u.held.why,
                    u.said.clone(),
                    u.held.can_go_on,
                )
            })
            .collect()
    }
}

/// A card is up until its time, or a day when it has none.
fn shown(u: &Up, now: u64) -> bool {
    let made = u64::try_from(u.since).unwrap_or(0);
    now < u.held.until.unwrap_or(made + GO_ON_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account_relay::{Account, Disabled, Limit};
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;
    const ONE: &str = "claude:first";
    const TWO: &str = "claude:b1";

    fn two() -> Book {
        Book {
            accounts: vec![Account {
                id: TWO.into(),
                family: "claude".into(),
                label: "TWO".into(),
                method: "oauth".into(),
                key_last4: None,
                added_at: 1,
            }],
            ..Book::default()
        }
    }

    fn window(name: &str, pct: f64, resets: Option<u64>, stale: bool) -> Value {
        json!([{"name": name, "used_pct": pct, "resets_at": resets, "stale": stale}])
    }

    fn brim(r: &Value) -> Option<Brim> {
        of_account(&two(), ONE, Some(r), NOW)
    }

    #[test]
    fn where_each_window_and_a_key_come_to_the_brim() {
        let soon = Some(NOW + 600);
        assert!(
            brim(&window("five_hour", 94.0, soon, false)).is_none(),
            "reason: five_early"
        );
        assert!(
            brim(&window("five_hour", 95.0, soon, false)).is_some(),
            "reason: five_late"
        );
        assert!(
            brim(&window("seven_day", 97.0, soon, false)).is_none(),
            "reason: seven_early"
        );
        assert!(
            brim(&window("seven_day", 98.0, soon, false)).is_some(),
            "reason: seven_late"
        );
        let mut b = two();
        b.key_caps_usd.insert(ONE.into(), 100.0);
        b.key_spent_usd.insert(ONE.into(), 94.0);
        assert!(
            of_account(&b, ONE, None, NOW).is_none(),
            "reason: key_early"
        );
        b.key_spent_usd.insert(ONE.into(), 95.0);
        let k = of_account(&b, ONE, None, NOW).expect("reason: key_late");
        assert_eq!((k.why, k.until, k.hard), (Why::Key, None, false));
        b.key_spent_usd.insert(ONE.into(), 100.0);
        assert!(
            of_account(&b, ONE, None, NOW).unwrap().hard,
            "reason: cap_not_hard"
        );
        b.key_caps_usd.clear();
        assert!(
            of_account(&b, ONE, None, NOW).is_none(),
            "reason: no_cap_held"
        );
    }

    /// A reading at the brim holds until its window resets, however old; a lower one, or one
    /// with no reset time, is not known after half an hour.
    #[test]
    fn an_old_reading_at_the_brim_still_holds() {
        let soon = Some(NOW + 600);
        assert!(
            brim(&window("five_hour", 95.0, soon, true)).is_some(),
            "reason: old_brim_let_go"
        );
        assert!(
            brim(&window("five_hour", 95.0, None, true)).is_none(),
            "reason: unknown_held"
        );
        assert!(brim(&window("five_hour", 95.0, None, false)).is_some());
        assert!(brim(&window("five_hour", 10.0, soon, false)).is_none());
        assert!(
            brim(&window("five_hour", 99.0, Some(NOW), false)).is_none(),
            "reason: held_after_the_reset"
        );
        assert!(
            of_account(&two(), ONE, None, NOW).is_none(),
            "reason: no_reading_held"
        );
    }

    /// The readings as aibd keeps them: what a seat's stream said, through the store's rows, is
    /// what the brim reads.
    #[test]
    fn the_kept_readings_are_the_ones_judged() {
        let q = json!({"seen_at": NOW - 10, "status": "ok", "windows": [
            {"name": "five_hour", "used_pct": 96, "resets_at": NOW + 600, "status": "ok"}]});
        let mut rows = crate::account_usage::rows_of_quota("claude", &q, "2027-01-15T08:00:00Z");
        assert_eq!(rows.len(), 1, "reason: no_row_kept");
        rows[0]["account"] = json!(ONE);
        let r = crate::account_usage::by_account(&rows, NOW as i64);
        let h = held(&two(), &[ONE.to_owned()], ONE, &r, NOW);
        assert_eq!(
            h.and_then(|h| h.until),
            Some(NOW + 600),
            "reason: kept_reading_not_read"
        );
    }

    /// The switch off: the brand's own reading is the first account's, newer than one kept while
    /// the switch was on; on, a reading with no account is nobody's.
    #[test]
    fn with_the_switch_off_the_brands_reading_is_the_first_accounts() {
        let row = |account: Value, pct: u64| {
            json!({"engine": "claude", "window": "5h", "used_pct": pct, "resets_at": NOW + 600,
                "tier": crate::account_usage::STREAM_TIER, "status": "ok", "account": account})
        };
        let rows = vec![row(json!(ONE), 10), row(Value::Null, 96)];
        let full = |switches: bool| {
            let r = rows_read(rows.clone(), "claude", switches);
            let r = crate::account_usage::by_account(&r, NOW as i64);
            held(&two(), &[ONE.to_owned()], ONE, &r, NOW).is_some()
        };
        assert!(full(false), "reason: off_reading_lost");
        assert!(!full(true), "reason: nobodys_reading_taken");
        let rows = vec![row(json!(ONE), 96), row(Value::Null, 10)];
        let r = rows_read(rows, "claude", false);
        let r = crate::account_usage::by_account(&r, NOW as i64);
        assert!(
            held(&two(), &[ONE.to_owned()], ONE, &r, NOW).is_none(),
            "reason: reading_from_before_the_switch"
        );
        // the brand's row is what a seat still on the other account said last
        let mut rows = vec![
            row(json!(TWO), 100),
            row(Value::Null, 100),
            row(json!(ONE), 10),
        ];
        for r in &mut rows {
            r["observed_at"] = json!("2026-12-22T06:00:00Z");
        }
        let r = rows_read(rows, "claude", false);
        let r = crate::account_usage::by_account(&r, NOW as i64);
        assert!(
            held(&two(), &[ONE.to_owned()], ONE, &r, NOW).is_none(),
            "reason: another_accounts_reading_taken"
        );
    }

    #[test]
    fn both_windows_full_waits_for_the_later_one() {
        let r = json!([
            {"name": "five_hour", "used_pct": 99, "resets_at": NOW + 600, "stale": false},
            {"name": "seven_day", "used_pct": 99, "resets_at": NOW + 90_000, "stale": false}]);
        assert_eq!(
            brim(&r).unwrap().until,
            Some(NOW + 90_000),
            "reason: earlier_window_said"
        );
    }

    #[test]
    fn a_seat_is_held_only_when_no_account_is_left() {
        let b = two();
        let ids = vec![ONE.to_owned(), TWO.to_owned()];
        let mut r = BTreeMap::new();
        r.insert(
            ONE.to_owned(),
            window("five_hour", 95.0, Some(NOW + 900), false),
        );
        r.insert(
            TWO.to_owned(),
            window("five_hour", 10.0, Some(NOW + 300), false),
        );
        assert_eq!(
            held(&b, &ids, ONE, &r, NOW),
            None,
            "reason: held_with_one_left"
        );
        // the switch off: the one it runs on, whatever the others have
        let only = can_use(&b, "claude", "s", ONE, false, |_| true);
        assert!(
            held(&b, &only, ONE, &r, NOW).is_some(),
            "reason: off_looked_at_all"
        );
        assert_eq!(can_use(&b, "claude", "s", ONE, true, |_| true), ids);
        r.insert(
            TWO.to_owned(),
            window("five_hour", 96.0, Some(NOW + 300), false),
        );
        let h = held(&b, &ids, ONE, &r, NOW).expect("reason: never_held");
        assert_eq!(h.until, Some(NOW + 300), "reason: not_the_soonest");
        assert!(h.can_go_on);
        r.remove(TWO);
        assert_eq!(
            held(&b, &ids, ONE, &r, NOW),
            None,
            "reason: unknown_account_held"
        );
        assert_eq!(held(&b, &[], ONE, &r, NOW), None, "reason: no_account_held");
    }

    #[test]
    fn an_account_past_use_gives_no_button() {
        let mut b = two();
        b.limits.insert(ONE.into(), Limit { until: NOW + 60 });
        b.disabled.insert(
            TWO.into(),
            Disabled {
                at: 1,
                by: "page:00".into(),
                lease_left: Vec::new(),
            },
        );
        let ids = vec![ONE.to_owned(), TWO.to_owned()];
        let h = held(&b, &ids, ONE, &BTreeMap::new(), NOW).unwrap();
        assert!(!h.can_go_on, "reason: button_past_the_limit");
        assert_eq!(h.until, Some(NOW + 60));
        let off = held(&b, &ids[1..], TWO, &BTreeMap::new(), NOW).unwrap();
        assert_eq!(
            (off.why, off.until),
            (Why::Disabled, None),
            "reason: time_made_up"
        );
    }

    fn full(until: Option<u64>) -> Held {
        Held {
            why: Why::Window,
            until,
            can_go_on: true,
            accounts: vec![ONE.into()],
            in_use: ONE.into(),
        }
    }

    /// TO46: the press lets this seat's letters on, on these accounts, to the card's time.
    #[test]
    fn the_person_lets_one_seat_go_on() {
        let mut b = Brims::default();
        let h = full(Some(NOW + 600));
        assert!(b.stops("s", &h, None, NOW), "reason: not_stopped");
        let since = b.cards(NOW)[0].1;
        assert_eq!(
            b.go_on("s", since + 1, NOW),
            None,
            "reason: another_card_taken"
        );
        assert_eq!(b.go_on("other", since, NOW), None);
        assert_eq!(
            b.go_on("s", since, NOW),
            Some(NOW + 600),
            "reason: press_lost"
        );
        assert!(
            b.cards(NOW).is_empty(),
            "reason: card_stays_after_the_press"
        );
        assert!(!b.stops("s", &h, None, NOW + 1), "reason: press_not_kept");
        assert!(b.stops("t", &h, None, NOW + 1), "reason: every_seat_let_on");
        // the window reset and filled again: asked again
        assert!(
            b.stops("s", &full(Some(NOW + 9000)), None, NOW + 600),
            "reason: let_on_for_good"
        );
    }

    #[test]
    fn another_account_or_one_past_use_is_judged_again() {
        let mut b = Brims::default();
        let h = full(Some(NOW + 600));
        b.stops("s", &h, None, NOW);
        let since = b.cards(NOW)[0].1;
        b.go_on("s", since, NOW).unwrap();
        let moved = Held {
            in_use: TWO.into(),
            ..h.clone()
        };
        assert!(
            b.stops("s", &moved, None, NOW + 1),
            "reason: another_account_let_on"
        );
        let since = b.cards(NOW + 1)[0].1;
        b.go_on("s", since, NOW + 1).unwrap();
        let hard = Held {
            can_go_on: false,
            ..moved
        };
        assert!(
            b.stops("s", &hard, None, NOW + 2),
            "reason: let_past_the_limit"
        );
        let since = b.cards(NOW + 2)[0].1;
        assert_eq!(
            b.go_on("s", since, NOW + 2),
            None,
            "reason: pressed_without_a_button"
        );
    }

    #[test]
    fn a_card_is_one_until_its_time() {
        let mut b = Brims::default();
        b.stops("s", &full(Some(NOW + 600)), None, NOW);
        b.stops("s", &full(Some(NOW + 600)), None, NOW + 60);
        let c = b.cards(NOW + 60);
        assert_eq!(
            (c.len(), c[0].1),
            (1, 1_800_000_000),
            "reason: card_made_again"
        );
        assert!(b.cards(NOW + 600).is_empty(), "reason: card_past_its_time");
        b.stops("s", &full(None), None, NOW + 700);
        assert_eq!(b.cards(NOW + 800).len(), 1);
        b.free("s");
        assert!(
            b.cards(NOW + 800).is_empty(),
            "reason: card_stays_when_free"
        );
    }
}
