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
    next_slot(w, t, zone).map(|s| s.at)
}

/// One time a weekly schedule comes: its local day (days since 1970-01-01) and the instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub day: i64,
    pub at: i64,
}

/// [`next_after`] with the local day the time belongs to (a run's key is that day and the
/// schedule's hour and minute, afb95 S1).
pub fn next_slot(w: Weekly, t: i64, zone: &dyn Zone) -> Option<Slot> {
    let today = (t + zone.offset(t)?).div_euclid(DAY);
    let at = i64::from(w.hour) * 3600 + i64::from(w.minute) * 60;
    for day in today - 1..=today + 8 {
        if !w.days.has(weekday_of(day)) {
            continue;
        }
        let u = resolve(day * DAY + at, zone)?;
        if u > t {
            return Some(Slot { day, at: u });
        }
    }
    None
}

/// The times `w` came after `from` and at or before `to`, oldest first, at most `cap` (the
/// newest `cap` when more came). `None`: the zone could not be read.
pub fn slots_between(
    w: Weekly,
    from: i64,
    to: i64,
    cap: usize,
    zone: &dyn Zone,
) -> Option<Vec<Slot>> {
    let mut out: std::collections::VecDeque<Slot> = std::collections::VecDeque::new();
    let mut t = from;
    // a week has at most 7: this many weeks back is the most a look goes
    let start = to.saturating_sub(
        i64::try_from(cap / 7 + 2)
            .unwrap_or(i64::MAX)
            .saturating_mul(7 * DAY),
    );
    if t < start {
        t = start;
    }
    loop {
        // a zone that cannot be read is said, not taken as no time having come
        let s = next_slot(w, t, zone)?;
        if s.at > to {
            break;
        }
        out.push_back(s);
        if out.len() > cap {
            out.pop_front();
        }
        t = s.at;
    }
    Some(out.into())
}

/// A local day as `YYYY-MM-DD` (proleptic Gregorian; days since 1970-01-01).
pub fn date_of(day: i64) -> String {
    // H. Hinnant's civil_from_days
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A schedule's time as `HH:MM`.
pub fn hhmm(w: Weekly) -> String {
    format!("{:02}:{:02}", w.hour, w.minute)
}

/// The key of one run (afb95 S1): the schedule's id, the slot's local date and the schedule's
/// hour and minute. The same run has the same key whatever the clock or the zone did since.
pub fn run_key(id: &str, w: Weekly, s: Slot) -> String {
    format!("{id}|{}|{}", date_of(s.day), hhmm(w))
}

/// This computer's time zone, read through jiff (afb95 REVIEW-seat-schedule-jiff: `=1.1.1`, aibd
/// only, features std / tz-system / tzdb-zoneinfo / tzdb-bundle-platform; the only place aibd
/// uses it). Read fresh at each pass, so a change of zone (travel) is followed. A zone jiff
/// cannot determine is not read (never `Etc/Unknown`, which acts as UTC).
pub struct Local(jiff::tz::TimeZone);

impl Local {
    /// The system's zone now; `None` when it could not be read.
    pub fn now() -> Option<Local> {
        jiff::tz::TimeZone::try_system()
            .ok()
            .filter(|z| !z.is_unknown())
            .map(Local)
    }
}

impl Zone for Local {
    fn offset(&self, unix: i64) -> Option<i64> {
        let ts = jiff::Timestamp::from_second(unix).ok()?;
        Some(i64::from(self.0.to_offset(ts).seconds()))
    }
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

/// aibd's one line naming jiff (afb95 C2: pinned; a new feature or version is reviewed again).
#[cfg(test)]
const JIFF_LINE: &str = r#"jiff = { version = "=1.1.1", default-features = false, features = ["std", "tz-system", "tzdb-zoneinfo", "tzdb-bundle-platform"] }"#;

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
    const MON: i64 = 1_797_206_400;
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

    /// afb95 S1: a run's key is the slot's local date and the schedule's time; the slot after a
    /// skipped time keeps the skipped day's key; a clock that went back an hour, or a zone
    /// that moved west after the run, finds the same key again (so it is not had twice).
    #[test]
    fn a_runs_key_is_the_local_date_and_the_time_whatever_the_clock_did() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(MON / DAY), "2026-12-14", "reason: civil_date");
        assert_eq!(date_of(-1), "1969-12-31");
        assert_eq!(date_of(11_016), "2000-02-29", "reason: leap_day");
        let w = weekly(&[0], 9, 0);
        let plus9 = Fixed(9 * H);
        let ran = next_slot(w, MON - DAY, &plus9).unwrap();
        assert_eq!(run_key("sc_a", w, ran), "sc_a|2026-12-14|09:00");
        // the clock goes back an hour after the run: the same slot comes again, same key
        let again = next_slot(w, ran.at - H, &plus9).unwrap();
        assert_eq!(
            run_key("sc_a", w, again),
            run_key("sc_a", w, ran),
            "reason: clock_back_new_key"
        );
        // the zone moves west (+9 to +8) right after the run: 09:00 at +8 is still ahead, same day
        let moved = next_slot(w, ran.at + 30, &Fixed(8 * H)).unwrap();
        assert_eq!(
            run_key("sc_a", w, moved),
            run_key("sc_a", w, ran),
            "reason: zone_change_new_key"
        );
        // a local morning that is the day before in UTC: the key is the local date
        let early = weekly(&[0], 7, 0);
        let s0 = next_slot(early, MON - DAY, &Fixed(8 * H)).unwrap();
        assert_eq!(s0.at, MON - H);
        assert_eq!(
            run_key("k", early, s0),
            "k|2026-12-14|07:00",
            "reason: utc_date_in_key"
        );
        // spring forward: the run at 03:00 keeps 02:30's key
        let z = Change {
            at: MON + 6 * DAY + H,
            old: H,
            new: 2 * H,
        };
        let w2 = weekly(&[6], 2, 30);
        let s = next_slot(w2, MON, &z).unwrap();
        assert_eq!(
            run_key("x", w2, s),
            "x|2026-12-20|02:30",
            "reason: skipped_slot_key"
        );
    }

    /// The times that came between two instants: oldest first; the newest `cap` when more.
    #[test]
    fn the_times_between_two_instants_are_listed_oldest_first() {
        let z = Fixed(8 * H);
        let w = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        let got = slots_between(w, MON, MON + 3 * DAY + 2 * H, 10, &z).unwrap();
        let at: Vec<i64> = got.iter().map(|s| s.at).collect();
        assert_eq!(
            at,
            vec![MON + H, MON + DAY + H, MON + 2 * DAY + H, MON + 3 * DAY + H]
        );
        // exactly at a time: it is in (at or before `to`)
        assert_eq!(
            slots_between(w, MON, MON + H, 10, &z).unwrap().len(),
            1,
            "reason: to_left_out"
        );
        // exactly at `from`: it is not (after `from`)
        assert!(
            slots_between(w, MON + H, MON + H + 60, 10, &z)
                .unwrap()
                .is_empty(),
            "reason: from_in"
        );
        let cut = slots_between(w, MON, MON + 30 * DAY, 3, &z).unwrap();
        assert_eq!(cut.len(), 3);
        assert_eq!(cut[2].at, MON + 29 * DAY + H, "reason: cap_kept_oldest");
        assert_eq!(slots_between(w, MON, MON + DAY, 3, &Unread), None);
    }

    /// The real zone reads: an offset within a day of UTC, the same for the same instant.
    #[test]
    fn this_computers_zone_is_read() {
        let Some(z) = Local::now() else {
            // a machine whose zone cannot be read: the schedule says so and sends nothing
            return;
        };
        let o = z.offset(MON).unwrap();
        assert!(o.abs() <= WIDEST, "reason: offset_out_of_range {o}");
        assert_eq!(z.offset(MON), z.offset(MON));
    }

    /// afb95 C2 / C3: jiff is pinned to =1.1.1 with the four features and no default ones, and
    /// only aibd names it.
    #[test]
    fn jiff_is_pinned_and_only_aibd_uses_it() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut users = Vec::new();
        for e in std::fs::read_dir(&crates).unwrap() {
            let dir = e.unwrap().path();
            let Ok(toml) = std::fs::read_to_string(dir.join("Cargo.toml")) else {
                continue;
            };
            if toml.lines().any(|l| l.trim_start().starts_with("jiff")) {
                users.push(dir.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
        assert_eq!(users, vec!["aibd".to_owned()], "reason: jiff_outside_aibd");
        let own = std::fs::read_to_string(crates.join("aibd").join("Cargo.toml")).unwrap();
        let line = own
            .lines()
            .find(|l| l.trim_start().starts_with("jiff"))
            .unwrap();
        assert_eq!(
            line.trim(),
            JIFF_LINE,
            "reason: jiff_not_pinned_or_features_changed"
        );
        let root = std::fs::read_to_string(crates.join("..").join("Cargo.toml")).unwrap();
        assert!(!root.contains("jiff"), "reason: jiff_in_workspace_deps");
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
