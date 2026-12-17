//! Seat schedules' clock (DESIGN-seat-schedule-9ad07-1218 r1, Andy 12-18: 「每週幾 n時n分自動執行
//! 什麼n次」): when a weekly time next comes, on this computer's local time, and the counting rules
//! around it. Pure: the time zone is behind one trait ([`Zone`]), so the time-zone crate (jiff,
//! pending afb95's review) sits in one place and every rule here is tested with a zone written in
//! the test.
//!
//! - A day is local midnight to midnight; Monday is weekday 0 (ISO).
//! - Daylight saving (9ad07's decision on the design, 12-18): a time the clock skips runs once, at
//!   the first instant that exists after it; a time the clock goes through twice runs only the
//!   first time.
//! - A zone aibd cannot read gives no time at all ([`next_after`] is `None`): the schedule is not
//!   sent and says so; it is never taken as UTC (r1).
//! - After a sleep, missed times are not caught up one by one: at most one run, and only when
//!   the schedule says to ([`Missed::OnceAfter`]).

/// Seconds in a day.
const DAY: i64 = 86_400;
/// The widest a zone's offset from UTC goes either way (UTC−12 … UTC+14), with room.
const WIDEST: i64 = 15 * 3600;

/// A time zone as the schedule needs it: the offset from UTC (seconds, east positive) in force
/// at a UTC instant; `None` when the zone could not be read.
pub trait Zone {
    fn offset(&self, unix: i64) -> Option<i64>;
}

/// Weekdays a schedule runs on, Monday bit 0 … Sunday bit 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days(u8);

impl Days {
    pub const ALL: Days = Days(0b111_1111);

    /// From weekday numbers 0 (Monday) … 6 (Sunday); `None` for an empty list or one past 6.
    pub fn of(days: &[u8]) -> Option<Days> {
        let mut bits = 0u8;
        for d in days {
            if *d > 6 {
                return None;
            }
            bits |= 1 << d;
        }
        (bits != 0).then_some(Days(bits))
    }

    pub fn has(self, weekday: u8) -> bool {
        weekday < 7 && self.0 & (1 << weekday) != 0
    }

    /// The weekday numbers, Monday first.
    pub fn list(self) -> Vec<u8> {
        (0..7).filter(|d| self.has(*d)).collect()
    }
}

/// One weekly time: which days, at what hour and minute (local).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weekly {
    pub days: Days,
    pub hour: u8,
    pub minute: u8,
}

impl Weekly {
    /// `None` when the hour or minute is out of range.
    pub fn new(days: Days, hour: u8, minute: u8) -> Option<Weekly> {
        (hour < 24 && minute < 60).then_some(Weekly { days, hour, minute })
    }
}

/// The local weekday (0 = Monday) of a local day number (days since 1970-01-01, a Thursday).
pub fn weekday_of(day: i64) -> u8 {
    // 1970-01-01 is a Thursday: weekday 3
    u8::try_from((day + 3).rem_euclid(7)).unwrap_or(0)
}

/// The UTC instant a local wall time `local` (seconds since 1970-01-01 00:00 local) is, as the
/// schedule takes it: the first of two when the clock goes through it twice; the first instant
/// that exists after it when the clock skips it. `None`: the zone could not be read.
pub fn resolve(local: i64, zone: &dyn Zone) -> Option<i64> {
    let before = zone.offset(local - WIDEST)?;
    let after = zone.offset(local + WIDEST)?;
    let mut fits: Vec<i64> = [before, after]
        .into_iter()
        .map(|o| local - o)
        .filter(|u| zone.offset(*u) == Some(local - *u))
        .collect();
    fits.sort_unstable();
    if let Some(first) = fits.first() {
        return Some(*first);
    }
    // skipped: the change lies between the two readings; the first instant after it
    let (mut lo, mut hi) = (
        (local - before).min(local - after),
        (local - before).max(local - after),
    );
    // offset(lo) is the old one, offset(hi) the new one; find the first instant of the new
    let new = zone.offset(hi)?;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if zone.offset(mid)? == new {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(hi)
}

/// The first time `w` comes strictly after the UTC instant `t`; `None` when the zone could not
/// be read. Looks at most eight local days ahead (a weekly time always comes within them).
pub fn next_after(w: Weekly, t: i64, zone: &dyn Zone) -> Option<i64> {
    let today = (t + zone.offset(t)?).div_euclid(DAY);
    let at = i64::from(w.hour) * 3600 + i64::from(w.minute) * 60;
    for day in today - 1..=today + 8 {
        if !w.days.has(weekday_of(day)) {
            continue;
        }
        let u = resolve(day * DAY + at, zone)?;
        if u > t {
            return Some(u);
        }
    }
    None
}

/// What a schedule does about times that passed while aibd or the computer was not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missed {
    /// they are skipped (the default)
    Skip,
    /// one run when aibd sees them, however many there were
    OnceAfter,
}

/// Whether a run is owed at `now` for times that came after `last` (the last time looked at:
/// the last run, or when the schedule was set) and before `now`, and were not run.
pub fn owed(w: Weekly, missed: Missed, last: i64, now: i64, zone: &dyn Zone) -> bool {
    missed == Missed::OnceAfter && next_after(w, last, zone).is_some_and(|due| due < now)
}

/// How many runs count as done: the larger of what the schedule's file says and what the
/// library's records say (the count is not in the signed bytes: a file that says fewer would
/// run more; DESIGN 防線).
pub fn done_count(file_says: u32, records_say: u32) -> u32 {
    file_says.max(records_say)
}

/// Whether one more run is allowed: `times` `None` = always; else while fewer than `times` are
/// done.
pub fn may_run(times: Option<u32>, done: u32) -> bool {
    times.is_none_or(|n| done < n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed offset.
    struct Fixed(i64);
    impl Zone for Fixed {
        fn offset(&self, _: i64) -> Option<i64> {
            Some(self.0)
        }
    }

    /// `old` before the UTC instant `at`, `new` from it on.
    struct Change {
        at: i64,
        old: i64,
        new: i64,
    }
    impl Zone for Change {
        fn offset(&self, unix: i64) -> Option<i64> {
            Some(if unix < self.at { self.old } else { self.new })
        }
    }

    struct Unread;
    impl Zone for Unread {
        fn offset(&self, _: i64) -> Option<i64> {
            None
        }
    }

    /// 2026-12-14 00:00 UTC, a Monday.
    const MON: i64 = 1_765_670_400;
    const H: i64 = 3600;

    fn weekly(days: &[u8], h: u8, m: u8) -> Weekly {
        Weekly::new(Days::of(days).unwrap(), h, m).unwrap()
    }

    #[test]
    fn days_and_times_are_checked() {
        assert_eq!(weekday_of(MON / DAY), 0, "reason: monday_not_0");
        assert_eq!(weekday_of(MON / DAY + 6), 6);
        assert_eq!(weekday_of(-1), 2, "1969-12-31 was a Wednesday");
        assert!(Days::of(&[]).is_none(), "reason: no_day_taken");
        assert!(Days::of(&[7]).is_none(), "reason: day_7_taken");
        assert_eq!(Days::of(&[6, 0]).unwrap().list(), [0, 6]);
        assert!(
            Weekly::new(Days::ALL, 24, 0).is_none(),
            "reason: hour_24_taken"
        );
        assert!(
            Weekly::new(Days::ALL, 23, 60).is_none(),
            "reason: minute_60_taken"
        );
        assert!(Weekly::new(Days::ALL, 23, 59).is_some());
    }

    /// The next time is the first chosen weekday's, on local time, strictly after now; past the
    /// week's last chosen day it wraps over Sunday to the next week.
    #[test]
    fn the_next_time_is_the_first_chosen_day_on_local_time_and_wraps_over_sunday() {
        let taipei = Fixed(8 * H);
        // Monday 09:00 local is 01:00 UTC
        let w = weekly(&[0, 2], 9, 0);
        assert_eq!(
            next_after(w, MON, &taipei),
            Some(MON + H),
            "reason: same_day_missed"
        );
        // exactly then: strictly after, so Wednesday
        assert_eq!(
            next_after(w, MON + H, &taipei),
            Some(MON + 2 * DAY + H),
            "reason: not_strictly_after"
        );
        // Sunday night after the last chosen day: next Monday
        let sun_night = MON + 6 * DAY + 14 * H; // Sunday 22:00 local
        assert_eq!(
            next_after(w, sun_night, &taipei),
            Some(MON + 7 * DAY + H),
            "reason: sunday_wrap"
        );
        // a zone west of UTC: Monday 09:00 at UTC−5 is 14:00 UTC
        let ny = Fixed(-5 * H);
        assert_eq!(
            next_after(weekly(&[0], 9, 0), MON, &ny),
            Some(MON + 14 * H),
            "reason: west_zone"
        );
        // local Sunday 23:30 at UTC+8 is Sunday 15:30 UTC
        let sunday = weekly(&[6], 23, 30);
        assert_eq!(
            next_after(sunday, MON, &taipei),
            Some(MON + 6 * DAY + 15 * H + 1800),
            "reason: local_sunday_misplaced"
        );
    }

    /// Spring forward: 02:30 does not exist that night; it runs once, at the first instant after
    /// the skip (03:00 new time), and the next week as usual.
    #[test]
    fn a_skipped_time_runs_once_at_the_first_minute_after_it() {
        // the change at Sunday 02:00 local (old +1h): 01:00 UTC; the clock jumps to 03:00
        let at = MON + 6 * DAY + H;
        let z = Change {
            at,
            old: H,
            new: 2 * H,
        };
        let w = weekly(&[6], 2, 30);
        let got = next_after(w, MON, &z).expect("reason: skipped_never_runs");
        assert_eq!(got, at, "reason: not_the_first_minute_after");
        assert_eq!(resolve(MON + 6 * DAY + 2 * H + 1800, &z), Some(at));
        // after it ran, the next is the next Sunday 02:30 (new offset): 00:30 UTC
        assert_eq!(
            next_after(w, got, &z),
            Some(MON + 13 * DAY + 1800),
            "reason: ran_twice_or_lost_a_week"
        );
    }

    /// Fall back: 01:30 comes twice; it runs the first time only.
    #[test]
    fn a_repeated_time_runs_only_the_first_time() {
        // the change at Sunday 02:00 local (old +2h) = 00:00 UTC; the clock goes back to 01:00
        let at = MON + 6 * DAY;
        let z = Change {
            at,
            old: 2 * H,
            new: H,
        };
        let w = weekly(&[6], 1, 30);
        let first = next_after(w, MON, &z).expect("reason: never_runs");
        // 01:30 at +2h is 23:30 UTC Saturday
        assert_eq!(first, at - 1800, "reason: not_the_first");
        // looked at again just after it ran, and at the second 01:30: next week, not again
        for t in [first, first + H] {
            assert_eq!(
                next_after(w, t, &z),
                Some(MON + 13 * DAY + 1800),
                "reason: ran_twice {t}"
            );
        }
    }

    #[test]
    fn a_zone_not_read_gives_no_time() {
        assert_eq!(
            next_after(weekly(&[0], 9, 0), MON, &Unread),
            None,
            "reason: taken_as_utc"
        );
        assert_eq!(resolve(MON, &Unread), None);
    }

    /// Three days off: times that passed are skipped, or run once, never one per missed time.
    #[test]
    fn missed_times_are_skipped_or_run_once() {
        let z = Fixed(8 * H);
        let w = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        let (last, now) = (MON, MON + 3 * DAY + 2 * H);
        assert!(
            !owed(w, Missed::Skip, last, now, &z),
            "reason: skip_caught_up"
        );
        assert!(
            owed(w, Missed::OnceAfter, last, now, &z),
            "reason: once_not_owed"
        );
        // nothing passed between: nothing owed
        assert!(
            !owed(w, Missed::OnceAfter, last, last + 60, &z),
            "reason: owed_unpassed"
        );
        // one owed run is one: after it, `last` is now and nothing more is owed
        assert!(
            !owed(w, Missed::OnceAfter, now, now + 60, &z),
            "reason: caught_up_twice"
        );
    }

    /// n times: done is the larger of the file's and the records' count; stops at n.
    #[test]
    fn a_schedule_stops_after_n_runs_and_a_smaller_file_count_does_not_run_more() {
        assert_eq!(done_count(1, 3), 3, "reason: file_count_trusted");
        assert_eq!(done_count(4, 3), 4);
        assert!(may_run(Some(3), 2));
        assert!(!may_run(Some(3), 3), "reason: ran_past_n");
        assert!(may_run(None, u32::MAX), "reason: always_stopped");
        assert!(
            !may_run(Some(3), done_count(0, 3)),
            "reason: lowered_count_ran_again"
        );
    }
}
