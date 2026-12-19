//! 暫時提權, the rules (DESIGN-perm-four-18992-1219-r4 §一): which permission a seat may be
//! raised to, for how long, what the owner's window says and signs, when a raise is over and
//! what the seat goes back to. Nothing here runs or writes: [`crate::perm_raise_do`] does.
//!
//! - A raise goes up only, to one the owner pressed for (30 minutes, an hour, till the day's
//!   end, or for good) with one fingerprint. What the key signed is the seat, from and to, how
//!   long, when it was pressed and the latest it may end.
//! - [`stands`] is the one place that says whether a raise holds now; every place that could
//!   start or keep the higher program asks it.
//! - Coming back goes down only: the lower of what the seat holds now and what it held before
//!   ([`lower_of`]). A change made in between never goes up again, and never makes a raise for
//!   a time one for good.

use crate::perm_tpl::{gives_now, Items};

/// The event of every step (never the seat's own reason).
pub const EVENT: &str = "seat.perm.raise";
/// How long after the press a raise may still take effect.
pub const WAIT_SECS: i64 = 3600;
/// How long a seat's turn may go on once its time is over.
pub const OVER_TURN_SECS: i64 = 600;
/// Whether a seat whose raise is over since `since` may still finish the turn it is in.
pub fn turn_may_finish(in_turn: bool, since: i64, now: i64) -> bool {
    in_turn && now - since < OVER_TURN_SECS
}

/// The clock put back by more than this: the raise is over.
pub const CLOCK_BACK_SECS: i64 = 120;
/// 「今天」 is not offered with less than this left.
pub const TODAY_LEAST_SECS: i64 = 600;
/// A card nobody answered goes.
pub const ASKED_SECS: i64 = 12 * 3600;
/// After 「不要」 the same one is not asked again for this long.
pub const REFUSED_SECS: i64 = 3600;
/// At most [`ASKS`] asks of one seat within this.
pub const ASKS_SECS: i64 = 600;
pub const ASKS: usize = 3;
/// The longest reason.
pub const WHY_MAX: usize = 200;

/// For how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    HalfHour,
    Hour,
    Today,
    Always,
}

impl Hold {
    pub fn word(self) -> &'static str {
        match self {
            Hold::HalfHour => "30m",
            Hold::Hour => "1h",
            Hold::Today => "today",
            Hold::Always => "always",
        }
    }

    pub fn of(w: &str) -> Option<Hold> {
        [Hold::HalfHour, Hold::Hour, Hold::Today, Hold::Always]
            .into_iter()
            .find(|h| h.word() == w)
    }

    /// The time counted from when it took effect; `None`: not counted that way.
    fn secs(self) -> Option<i64> {
        match self {
            Hold::HalfHour => Some(1800),
            Hold::Hour => Some(3600),
            Hold::Today | Hold::Always => None,
        }
    }

    /// The latest end the key signs, for a press at `at` on a day whose 23:59 is `day_end`.
    pub fn latest(self, at: i64, day_end: i64) -> Option<i64> {
        match self {
            Hold::Today => Some(day_end),
            Hold::Always => None,
            _ => self.secs().map(|s| at + s + WAIT_SECS),
        }
    }

    /// When it ends, once it took effect at `took_at`.
    pub fn until(self, took_at: i64, latest: Option<i64>) -> Option<i64> {
        match self {
            Hold::Today => latest,
            Hold::Always => None,
            _ => self.secs().map(|s| took_at + s),
        }
    }
}

/// Whether 「今天」 is offered at `at`.
pub fn today_offered(at: i64, day_end: i64) -> bool {
    day_end - at >= TODAY_LEAST_SECS
}

/// The times of a raise: `at` and `latest` signed, the others aibd's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    pub at: i64,
    pub latest: Option<i64>,
    pub took_at: Option<i64>,
    pub until: Option<i64>,
    /// The last moment aibd looked at it.
    pub seen_at: Option<i64>,
}

/// Whether a raise pressed `hold` holds at `now` (§一 4). `hold` as the row says it: one aibd
/// does not know does not hold. For `always` this is asked once, as it takes effect.
pub fn stands(hold: &str, t: &Times, now: i64) -> bool {
    let Some(hold) = Hold::of(hold) else {
        return false;
    };
    let Some(took) = t.took_at else {
        return false;
    };
    let waited = t.at <= took && took <= t.at + WAIT_SECS;
    let back = t.seen_at.is_some_and(|s| now < s - CLOCK_BACK_SECS) || now < took - CLOCK_BACK_SECS;
    if !waited || back {
        return false;
    }
    if hold == Hold::Always {
        return t.until.is_none() && t.latest.is_none();
    }
    let (Some(until), Some(latest)) = (t.until, t.latest) else {
        return false;
    };
    Some(until) == hold.until(took, t.latest) && until <= latest && now < until
}

/// Whether a raise still waiting for the turn's end may take effect at `now`.
pub fn may_take(at: i64, now: i64) -> bool {
    at - CLOCK_BACK_SECS <= now && now <= at + WAIT_SECS
}

/// How high a mode is: 討論 < 開發 < 管理 (one site or one machine) < 全開.
pub fn rank(mode: &str) -> Option<u8> {
    match mode {
        "safe" => Some(0),
        "work" => Some(1),
        "site" | "host" => Some(2),
        "dgrs" => Some(3),
        _ => None,
    }
}

/// Brands whose restart is a new conversation: raised, they would not remember why.
pub const LOSES_TALK: [&str; 3] = ["grok", "copilot", "agy"];

/// Whether a seat of `provider` in `from` may be raised to `to`; the refusal's code.
pub fn may_raise(provider: &str, from: &str, to: &str) -> Result<(), &'static str> {
    if LOSES_TALK.contains(&provider) {
        return Err("brand_loses_talk");
    }
    let Some(have) = rank(from) else {
        return Err("mode_unknown");
    };
    if from == "dgrs" {
        return Err("already_full");
    }
    // 管理 (one site, one machine) is its own paper: not given yet
    if matches!(to, "site" | "host") || matches!(from, "site" | "host") {
        return Err("manage_not_yet");
    }
    match rank(to) {
        None => Err("mode_unknown"),
        Some(want) if want <= have => Err("not_a_raise"),
        Some(_) => Ok(()),
    }
}

/// What one permission is: its mode and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub base: String,
    pub items: Items,
}

impl Held {
    pub fn new(base: &str, items: Items) -> Held {
        Held {
            base: base.to_owned(),
            items,
        }
    }

    /// A row's base and items; `None` when they do not read.
    pub fn read(base: &str, items: &str) -> Option<Held> {
        rank(base)?;
        let v = serde_json::from_str(items).ok()?;
        Some(Held::new(base, Items::parse(&v)?))
    }

    /// Whether nothing of it is above `other`.
    pub fn within(&self, other: &Held) -> bool {
        rank(&self.base) <= rank(&other.base) && self.items.both(&other.items) == self.items
    }
}

/// The lower of two: the lower mode, and the items both have that it gives. A mode aibd does
/// not know counts as the lowest.
pub fn lower_of(a: &Held, b: &Held) -> Held {
    let base = match (rank(&a.base), rank(&b.base)) {
        (Some(x), Some(y)) if x <= y => a.base.as_str(),
        (Some(_), Some(_)) => b.base.as_str(),
        _ => crate::perm_apply::LOWEST,
    };
    let gives = Items::from_keys(gives_now(base));
    Held::new(base, a.items.both(&b.items).both(&gives))
}

/// Whether a change to `new` while raised ends the raise: only one that leaves nothing above
/// what the seat held before it (§一 7). Any other goes on, and its time still comes.
pub fn change_ends(before: &Held, new: &Held) -> bool {
    new.within(before)
}

/// One ask before, as the limits read it.
pub struct Asked<'a> {
    pub at: i64,
    pub to: &'a str,
    pub over_why: Option<&'a str>,
    pub over_at: Option<i64>,
}

/// Whether the seat may ask for `to` at `now` after `before`.
pub fn may_ask(before: &[Asked<'_>], to: &str, now: i64) -> Result<(), &'static str> {
    let refused = before.iter().any(|a| {
        a.to == to
            && a.over_why == Some("refused")
            && a.over_at.is_some_and(|t| now - t < REFUSED_SECS)
    });
    if refused {
        return Err("refused_lately");
    }
    if before.iter().filter(|a| now - a.at < ASKS_SECS).count() >= ASKS {
        return Err("asked_too_often");
    }
    Ok(())
}

/// The seat's reason: one line, at most [`WHY_MAX`] characters, none of them unseen.
pub fn why_ok(s: &str) -> bool {
    let unseen = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{00ad}'
                    | '\u{061c}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{3164}'
                    | '\u{feff}'
                    | '\u{ffa0}'
            )
            || ('\u{200b}'..='\u{200f}').contains(&c)
            || ('\u{2028}'..='\u{202e}').contains(&c)
            || ('\u{2060}'..='\u{206f}').contains(&c)
            || ('\u{fe00}'..='\u{fe0f}').contains(&c)
            || ('\u{e0000}'..='\u{e0fff}').contains(&c)
    };
    let n = s.chars().count();
    (1..=WHY_MAX).contains(&n) && !s.trim().is_empty() && !s.chars().any(unseen)
}

/// A mode's word on the cards and in the window (Andy's four).
pub fn mode_word(mode: &str) -> &'static str {
    match mode {
        "safe" => "討論",
        "work" => "開發",
        "site" | "host" => "管理",
        "dgrs" => "全開",
        _ => "?",
    }
}

/// The window's line: the seat's code, from and to, for how long, and the latest it may begin
/// (`say(t)`: a local time as the window says it). At most [`crate::owner_ok::RESOURCE_MAX`].
pub fn window_line(
    code: &str,
    from: &str,
    to: &str,
    hold: Hold,
    at: i64,
    say: impl Fn(i64) -> String,
) -> String {
    let head = format!("讓 {code} 從{}提高到{}", mode_word(from), mode_word(to));
    let begin = say(at + WAIT_SECS);
    match hold {
        Hold::HalfHour => format!("{head} 30 分鐘 · 做完手上這步才開始,最晚到 {begin}"),
        Hold::Hour => format!("{head} 1 小時 · 做完手上這步才開始,最晚到 {begin}"),
        Hold::Today => format!("{head},到今天 23 點 59 分 · 做完手上這步才開始"),
        Hold::Always => format!("{head} · 一直開著,不會自動降回 · 做完手上這步才開始"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_800_000_000;

    fn held(base: &str) -> Held {
        Held::new(base, Items::from_keys(gives_now(base)))
    }

    fn took(hold: Hold, took_at: i64, day_end: i64) -> Times {
        let latest = hold.latest(AT, day_end);
        Times {
            at: AT,
            latest,
            took_at: Some(took_at),
            until: hold.until(took_at, latest),
            seen_at: Some(took_at),
        }
    }

    /// PR39, PR12: each of the three ways to end, at its edge; each time moved out of what was
    /// signed is over; a word aibd does not know is over.
    #[test]
    fn a_raise_holds_only_in_what_was_signed() {
        let half = took(Hold::HalfHour, AT + 600, 0);
        assert!(stands("30m", &half, AT + 600));
        assert!(stands("30m", &half, AT + 2399));
        assert!(!stands("30m", &half, AT + 2400), "reason: past_its_time");
        let hour = took(Hold::Hour, AT + WAIT_SECS, 0);
        assert!(stands("1h", &hour, AT + 7199));
        assert!(!stands("1h", &hour, AT + 7200));
        assert!(!stands("30m", &hour, AT + 3700), "reason: hold_swapped");
        let today = took(Hold::Today, AT + 60, AT + 9000);
        assert!(stands("today", &today, AT + 8999));
        assert!(!stands("today", &today, AT + 9000), "reason: past_the_day");
        let always = took(Hold::Always, AT + 60, 0);
        assert!(stands("always", &always, AT + 61));
        assert!(
            !stands("forever", &always, AT + 61),
            "reason: odd_hold_held"
        );
        // signed for a time, said to be for good
        assert!(
            !stands("always", &half, AT + 700),
            "reason: for_good_by_the_row"
        );
        let moved = |f: fn(&mut Times)| {
            let mut t = half;
            f(&mut t);
            stands("30m", &t, AT + 700)
        };
        assert!(!moved(|t| t.until = Some(AT + 9000)), "reason: until_moved");
        assert!(!moved(|t| t.until = None), "reason: until_gone");
        assert!(!moved(|t| t.latest = None), "reason: latest_gone");
        assert!(
            !moved(|t| t.latest = Some(AT + 2000)),
            "reason: past_latest"
        );
        assert!(!moved(|t| t.took_at = None), "reason: never_took");
        assert!(
            !moved(|t| t.took_at = Some(AT - 1)),
            "reason: took_before_the_press"
        );
        let late = took(Hold::HalfHour, AT + WAIT_SECS + 1, 0);
        assert!(
            !stands("30m", &late, AT + WAIT_SECS + 2),
            "reason: took_too_late"
        );
        // only these two have no other bound on when it took effect: their end is not counted
        // from it
        for hold in [Hold::Today, Hold::Always] {
            let from = |at: i64| stands(hold.word(), &took(hold, at, AT + 9000), at + 1);
            assert!(from(AT) && from(AT + WAIT_SECS), "{hold:?}");
            assert!(
                !from(AT + WAIT_SECS + 1),
                "reason: took_too_late_by_itself {hold:?}"
            );
            assert!(
                !from(AT - 1),
                "reason: took_before_the_press_by_itself {hold:?}"
            );
        }
    }

    /// PR7: over in the middle of a turn, the turn may end, for ten minutes and no more.
    #[test]
    fn a_turn_may_finish_for_ten_minutes() {
        assert!(
            turn_may_finish(true, 1_000, 1_000),
            "reason: cut_off_at_once"
        );
        assert!(turn_may_finish(true, 1_000, 1_599));
        assert!(
            !turn_may_finish(true, 1_000, 1_600),
            "reason: goes_on_for_good"
        );
        assert!(
            !turn_may_finish(false, 1_000, 1_000),
            "reason: waits_in_no_turn"
        );
    }

    /// PR29: the clock put back ends it, against the last look and against its beginning.
    #[test]
    fn the_clock_put_back_ends_it() {
        let mut t = took(Hold::Hour, AT + 60, 0);
        t.seen_at = Some(AT + 1800);
        assert!(stands("1h", &t, AT + 1800 - CLOCK_BACK_SECS));
        assert!(
            !stands("1h", &t, AT + 1800 - CLOCK_BACK_SECS - 1),
            "reason: clock_back_not_seen"
        );
        t.seen_at = None;
        assert!(!stands("1h", &t, AT - 100), "reason: before_it_began");
    }

    /// PR27, PR28.
    #[test]
    fn what_waits_too_long_never_takes_effect() {
        assert!(may_take(AT, AT + WAIT_SECS));
        assert!(
            !may_take(AT, AT + WAIT_SECS + 1),
            "reason: took_after_an_hour"
        );
        assert!(!may_take(AT, AT - CLOCK_BACK_SECS - 1));
        assert!(today_offered(AT, AT + 600));
        assert!(!today_offered(AT, AT + 540), "reason: nine_minutes_offered");
    }

    /// PR4, PR34.
    #[test]
    fn up_only_and_only_where_the_conversation_stays() {
        assert_eq!(may_raise("claude", "safe", "work"), Ok(()));
        assert_eq!(may_raise("codex", "work", "dgrs"), Ok(()));
        assert_eq!(may_raise("claude", "work", "safe"), Err("not_a_raise"));
        assert_eq!(may_raise("claude", "work", "work"), Err("not_a_raise"));
        assert_eq!(may_raise("claude", "dgrs", "dgrs"), Err("already_full"));
        assert_eq!(may_raise("claude", "safe", "root"), Err("mode_unknown"));
        assert_eq!(may_raise("claude", "safe", "site"), Err("manage_not_yet"));
        for b in LOSES_TALK {
            assert_eq!(
                may_raise(b, "safe", "work"),
                Err("brand_loses_talk"),
                "reason: {b}_raised"
            );
        }
    }

    /// PR18: coming back goes down only, in the mode and in each item.
    #[test]
    fn coming_back_never_goes_up() {
        let (safe, work, full) = (held("safe"), held("work"), held("dgrs"));
        assert_eq!(lower_of(&full, &work), work);
        assert_eq!(lower_of(&safe, &work), safe, "reason: lowered_seat_put_up");
        let mut keys: Vec<&str> = gives_now("dgrs").to_vec();
        keys.retain(|k| *k != "brain");
        let less = Held::new("dgrs", Items::from_keys(&keys));
        let back = lower_of(&less, &work);
        assert_eq!(back.base, "work");
        assert!(!back.items.on("brain"), "reason: item_came_back");
        assert!(back.items.on("cmd"));
        let odd = Held::new("root", full.items);
        assert_eq!(lower_of(&odd, &full).base, "safe", "reason: odd_mode_kept");
        // what ends a raise: nothing left above what there was
        assert!(change_ends(&work, &safe));
        assert!(change_ends(&work, &work));
        assert!(!change_ends(&safe, &work), "reason: halfway_ends_it");
        assert!(!change_ends(&work, &less), "reason: one_item_off_ends_it");
    }

    /// PR22.
    #[test]
    fn a_no_holds_an_hour_and_three_asks_ten_minutes() {
        let ask = |at: i64, why: Option<&'static str>| Asked {
            at,
            to: "dgrs",
            over_why: why,
            over_at: why.map(|_| at + 10),
        };
        let no = [ask(AT, Some("refused"))];
        assert_eq!(may_ask(&no, "dgrs", AT + 3609), Err("refused_lately"));
        assert_eq!(may_ask(&no, "dgrs", AT + 3610), Ok(()));
        assert_eq!(
            may_ask(&no, "work", AT + 20),
            Ok(()),
            "reason: other_one_held"
        );
        let three = [ask(AT, None), ask(AT + 1, None), ask(AT + 2, None)];
        assert_eq!(may_ask(&three, "work", AT + 599), Err("asked_too_often"));
        assert_eq!(may_ask(&three, "work", AT + 600), Ok(()));
        assert_eq!(may_ask(&three[1..], "work", AT + 5), Ok(()));
    }

    #[test]
    fn a_reason_is_one_seen_line() {
        assert!(why_ok("要看另一個資料夾的設定"));
        assert!(!why_ok(""), "reason: empty_why");
        assert!(!why_ok("  "));
        assert!(why_ok(&"字".repeat(WHY_MAX)));
        assert!(!why_ok(&"字".repeat(WHY_MAX + 1)), "reason: long_why");
        for c in [
            '\n',
            '\r',
            '\t',
            '\u{202e}',
            '\u{200b}',
            '\u{feff}',
            '\u{e0041}',
        ] {
            assert!(!why_ok(&format!("看{c}檔")), "reason: unseen_taken {c:?}");
        }
    }

    /// PR23: the longest line is shown whole, word for word.
    #[test]
    fn the_windows_line_is_shown_whole() {
        for h in [Hold::HalfHour, Hold::Hour, Hold::Today, Hold::Always] {
            let w = window_line("18992", "safe", "dgrs", h, AT, |_| {
                "23 點 59 分(UTC)".into()
            });
            assert!(
                w.chars().count() <= crate::owner_ok::RESOURCE_MAX,
                "reason: too_long {w}"
            );
            assert_eq!(
                crate::owner_ok::object_shown(&w),
                w,
                "reason: window_says_other_words"
            );
            assert_eq!(Hold::of(h.word()), Some(h));
        }
        assert_eq!(Hold::of("2h"), None);
    }
}
