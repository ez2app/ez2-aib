//! When a bot is woken at a set time, and the one wake that is made up (Andy 12-22 23:57: a time
//! missed is made up once, on the host's own clock). The pass that posts is
//! [`crate::seat_remind`]'s; here is only what is due and what is kept of it.
//!
//! - A wake is one time of one date, kept as minutes since 1970 of the local clock ([`stamp`]): the
//!   year is in it, a clock set back and an hour that comes twice wake nobody a second time.
//! - However many were missed (the computer asleep, aibd down), only the newest is made up, and its
//!   line says so ([`Due::late`]). At most [`A_DAY`] a day for one bot, made up ones counted.
//! - A time is owed from when it was seen in the settings ([`Kept::since`]): one just added or
//!   moved, or seen again after the plugin was off, is not a missed one. Pausing the timed sentences
//!   (全部先停) is another plugin's and changes nothing here.
//! - It is kept per bot (`<data>/seat_wakes.json`, this user's only, written whole): on disk before
//!   the line is posted, and taken back when the post fails, so a bot whose post failed is tried
//!   again and one whose post went is never woken twice. When it cannot be written nobody is woken.
//!   A file that does not read is begun anew: nothing is made up.
//! - A bot whose earlier wake is still open gets no made up one on top, and none at all while one
//!   waits in its queue or an answer of the bot waits for its conversation ([`crate::bot::held`]); a
//!   bot paused for answering another in circles gets none until it goes again
//!   ([`crate::bot::loop_guard`]), and then the newest, said late. So does every bot in the first
//!   minute after aibd starts or the computer slept ([`Up`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::seat_tick_when::Local;

pub const FILE: &str = "seat_wakes.json";
/// Wakes a day for one bot at most (as many as there can be times).
pub const A_DAY: u32 = 8;
const DAY: i64 = 1440;

/// One bot: its newest wake, and how many it had on the local date `day`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Woken {
    pub last: i64,
    pub day: i64,
    pub n: u32,
}

/// What is kept over a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Each time in the settings (minute of the day) and the [`stamp`] it was first seen at.
    pub since: BTreeMap<i64, i64>,
    pub seats: BTreeMap<String, Woken>,
}

/// A wake to post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    /// The [`stamp`] of the time it is for.
    pub at: i64,
    /// More than the pass's own slack ago: it is made up.
    pub late: bool,
}

/// What stands in the way of a wake for a bot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Busy {
    /// An earlier wake waits in its queue.
    pub queued: bool,
    /// An earlier wake was delivered and is not answered.
    pub open: bool,
    /// Paused for answering in circles.
    pub paused: bool,
    /// The computer or aibd is only just up ([`Up`]): its network may not be.
    pub settling: bool,
}

/// Seconds between two looks that say the computer slept, or aibd was not there.
const GAP: i64 = 180;
/// How long after that nobody is woken: a letter that cannot go out is tried three times in some
/// 20 seconds and then given up, so a wake posted before the network is back would be lost.
const SETTLE: i64 = 60;

/// Since when the looks have come one after another (unix seconds).
#[derive(Debug, Clone, Copy, Default)]
pub struct Up {
    looked: i64,
    since: i64,
}

impl Up {
    /// A look at `now`; whether the computer is only just up.
    pub fn settling(&mut self, now: i64) -> bool {
        if (now - self.looked).abs() > GAP {
            self.since = now;
        }
        self.looked = now;
        now - self.since < SETTLE - 5
    }
}

/// Minutes since 1970 on the local clock.
pub fn stamp(l: Local) -> i64 {
    l.day * DAY + l.minute
}

/// The newest time of `times` that has come at `now` (a [`stamp`]) and is owed.
fn newest(since: &BTreeMap<i64, i64>, now: i64) -> Option<i64> {
    since
        .iter()
        .map(|(t, s)| {
            let at = now.div_euclid(DAY) * DAY + t;
            (if at > now { at - DAY } else { at }, *s)
        })
        .filter(|(at, s)| at > s)
        .map(|(at, _)| at)
        .max()
}

impl Kept {
    /// The times in the settings now: a new one is owed from `now` on, one taken out is forgotten.
    pub fn times(&mut self, times: &[i64], now: i64) {
        self.since.retain(|t, _| times.contains(t));
        for t in times {
            let s = self.since.entry(*t).or_insert(now);
            // a clock set back by more than a day: owed from now, not from a date to come
            if *s > now + DAY {
                *s = now;
            }
        }
    }

    /// The wake due for `seat` at `now`, `slack` minutes being how late a pass is still in time.
    /// One that may not be posted because of `busy` is booked as had, or stays owed while the bot
    /// is paused (its letters stay in its queue then, and would go out later with nothing said).
    pub fn due(&mut self, seat: &str, now: i64, slack: i64, busy: Busy) -> Option<Due> {
        let at = newest(&self.since, now)?;
        let late = now - at >= slack;
        let Some(w) = self.seats.get_mut(seat) else {
            // a bot not seen before was not there for a time long past
            let last = if late { at } else { at - 1 };
            self.seats.insert(
                seat.to_owned(),
                Woken {
                    last,
                    ..Woken::default()
                },
            );
            // (paused or only just up, it is owed: `last` is before it)
            let free = !busy.queued && !busy.paused && !busy.settling;
            return (!late && free).then_some(Due { at, late });
        };
        // the clock had stood ahead: `since` is counted from now already ([`Self::times`])
        if w.last > now + DAY {
            w.last = at - 1;
        }
        if at <= w.last || busy.paused || busy.settling {
            return None;
        }
        let today = now.div_euclid(DAY);
        let full = w.day == today && w.n >= A_DAY;
        if full || busy.queued || late && busy.open {
            w.last = at;
            return None;
        }
        Some(Due { at, late })
    }

    /// `seat` is woken for `d` at `now`; what it was before.
    pub fn woken(&mut self, seat: &str, d: Due, now: i64) -> Woken {
        let w = self.seats.entry(seat.to_owned()).or_default();
        let was = w.clone();
        let today = now.div_euclid(DAY);
        w.n = if w.day == today { w.n + 1 } else { 1 };
        w.day = today;
        w.last = d.at;
        was
    }

    /// Only the bots that are still there.
    pub fn only(&mut self, seats: &[String]) {
        self.seats.retain(|s, _| seats.contains(s));
    }
}

/// `HH:MM` of a stamp, with the date (`MM-DD`) before it when that is not `now`'s.
pub fn said(at: i64, now: i64) -> String {
    let (day, m) = (at.div_euclid(DAY), at.rem_euclid(DAY));
    let hm = format!("{:02}:{:02}", m / 60, m % 60);
    if day == now.div_euclid(DAY) {
        return hm;
    }
    let date = crate::sessions::rfc3339_of_unix(day * 86_400);
    format!("{} {hm}", date.get(5..10).unwrap_or_default())
}

/// What the file holds; nothing when there is none or it does not read.
pub fn load(p: &std::path::Path) -> Kept {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_file() && m.len() <= 256 * 1024 => std::fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default(),
        _ => Kept::default(),
    }
}

pub fn save(p: &std::path::Path, k: &Kept) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(k).map_err(std::io::Error::other)?;
    crate::platform::write_private_file(p, &bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const D: i64 = 20_000 * DAY;
    const FREE: Busy = Busy {
        queued: false,
        open: false,
        paused: false,
        settling: false,
    };
    fn at(day: i64, h: i64, m: i64) -> i64 {
        D + day * DAY + h * 60 + m
    }
    /// One look at `now` for the bot `a`, posted when due.
    fn look(k: &mut Kept, now: i64, b: Busy) -> Option<Due> {
        let d = k.due("a", now, 10, b)?;
        k.woken("a", d, now);
        Some(d)
    }
    /// Times 09:00 and 14:30, seen the day before at 20:00.
    fn kept() -> Kept {
        let mut k = Kept::default();
        k.times(&[540, 870], at(-1, 20, 0));
        assert_eq!(k.due("a", at(-1, 20, 0), 10, FREE), None);
        k.seats.insert("a".into(), Woken::default());
        k
    }

    #[test]
    fn a_time_wakes_once_and_a_missed_one_is_made_up_once() {
        let mut k = kept();
        assert_eq!(look(&mut k, at(0, 8, 59), FREE), None, "reason: early");
        let d = look(&mut k, at(0, 9, 1), FREE).unwrap();
        assert_eq!((d.at, d.late), (at(0, 9, 0), false));
        assert_eq!(look(&mut k, at(0, 9, 5), FREE), None, "reason: twice");
        // aibd restarted: read back, still once
        let mut k: Kept = serde_json::from_slice(&serde_json::to_vec(&k).unwrap()).unwrap();
        assert_eq!(
            look(&mut k, at(0, 9, 6), FREE),
            None,
            "reason: twice_after_a_restart"
        );
        // asleep over 14:30 and two whole days: one, the newest
        let d = look(&mut k, at(3, 8, 0), FREE).unwrap();
        assert_eq!((d.at, d.late), (at(2, 14, 30), true), "reason: not_newest");
        assert_eq!(
            look(&mut k, at(3, 8, 1), FREE),
            None,
            "reason: more_than_one"
        );
        let d = look(&mut k, at(3, 9, 0), FREE).unwrap();
        assert!(!d.late);
        // the same date and hour a year on is another
        assert!(look(&mut k, at(3 + 365, 9, 0), FREE).is_some());
        assert_eq!(said(at(0, 9, 5), at(0, 9, 30)), "09:05");
        assert_eq!(said(at(0, 23, 0), at(1, 7, 0)), "10-04 23:00");
    }

    #[test]
    fn a_stamp_has_its_year() {
        let l = |day| Local { day, minute: 540 };
        assert_eq!(stamp(l(20_000)), at(0, 9, 0));
        assert_eq!(
            stamp(l(20_365)) - stamp(l(20_000)),
            365 * DAY,
            "reason: no_year"
        );
    }

    #[test]
    fn a_time_just_added_or_seen_again_is_not_a_missed_one() {
        let mut k = kept();
        look(&mut k, at(0, 9, 0), FREE).unwrap();
        // 10:00 added at 10:05, and at 10:10 10:12
        k.times(&[540, 600, 870], at(0, 10, 5));
        assert_eq!(
            look(&mut k, at(0, 10, 5), FREE),
            None,
            "reason: just_added_made_up"
        );
        k.times(&[540, 600, 612, 870], at(0, 10, 10));
        assert_eq!(look(&mut k, at(0, 10, 12), FREE).unwrap().at, at(0, 10, 12));
        // the plugin off over 14:30, on again at 16:00
        k.times(&[], at(0, 12, 0));
        k.times(&[540, 870], at(0, 16, 0));
        assert_eq!(
            look(&mut k, at(0, 16, 1), FREE),
            None,
            "reason: off_time_made_up"
        );
        assert!(look(&mut k, at(1, 9, 0), FREE).is_some());
        // a bot made after the time
        assert_eq!(k.due("new", at(1, 9, 30), 10, FREE), None);
        assert_eq!(k.due("new", at(1, 9, 31), 10, FREE), None);
        assert!(k.due("newer", at(1, 14, 31), 10, FREE).is_some());
    }

    #[test]
    fn a_clock_set_back_wakes_nobody_twice() {
        let mut k = kept();
        look(&mut k, at(1, 9, 0), FREE).unwrap();
        assert_eq!(look(&mut k, at(1, 8, 50), FREE), None);
        assert_eq!(look(&mut k, at(1, 9, 0), FREE), None, "reason: twice");
        assert_eq!(look(&mut k, at(0, 23, 0), FREE), None, "reason: west");
        assert_eq!(look(&mut k, at(1, 9, 0), FREE), None, "reason: twice_west");
        // it had stood years ahead: from now on, and nothing made up
        assert_eq!(look(&mut k, at(-900, 10, 0), FREE), None);
        k.times(&[540, 870], at(-900, 10, 0));
        assert_eq!(look(&mut k, at(-900, 10, 1), FREE), None);
        assert!(
            look(&mut k, at(-900, 14, 30), FREE).is_some(),
            "reason: held_by_a_clock"
        );
    }

    #[test]
    fn none_goes_on_top_of_another_and_none_past_a_pause() {
        let queued = Busy {
            queued: true,
            ..FREE
        };
        let open = Busy { open: true, ..FREE };
        let paused = Busy {
            paused: true,
            ..FREE
        };
        let mut k = kept();
        assert_eq!(look(&mut k, at(0, 9, 0), queued), None, "reason: stacked");
        assert_eq!(
            look(&mut k, at(0, 9, 5), FREE),
            None,
            "reason: stacked_later"
        );
        // in time it goes to one that did not answer the last; a made up one does not
        assert!(look(&mut k, at(0, 14, 30), open).is_some());
        assert_eq!(
            look(&mut k, at(1, 10, 0), open),
            None,
            "reason: made_up_on_top"
        );
        assert_eq!(look(&mut k, at(1, 10, 1), FREE), None);
        // paused: owed until it goes again
        assert_eq!(
            look(&mut k, at(1, 15, 0), paused),
            None,
            "reason: past_a_pause"
        );
        assert_eq!(look(&mut k, at(1, 16, 0), FREE).unwrap().at, at(1, 14, 30));
        // in time is owed too: its letter would lie in the queue and go out days later unsaid
        assert_eq!(
            look(&mut k, at(2, 9, 0), paused),
            None,
            "reason: posted_to_a_paused_bot"
        );
        let d = look(&mut k, at(2, 12, 0), FREE).unwrap();
        assert_eq!((d.at, d.late), (at(2, 9, 0), true));
        // eight a day, the made up one counted
        let eight: Vec<i64> = (0..8).map(|i| 600 + i * 60).collect();
        k.times(&eight, at(1, 23, 0));
        k.times(&eight, at(1, 23, 0));
        look(&mut k, at(2, 10, 0), FREE).unwrap();
        k.seats.get_mut("a").unwrap().n = A_DAY;
        assert_eq!(look(&mut k, at(2, 11, 0), FREE), None, "reason: nine_a_day");
        assert!(look(&mut k, at(3, 10, 0), FREE).is_some());
    }

    #[test]
    fn nobody_is_woken_before_the_network_is_back() {
        let mut up = Up::default();
        let t = 1_700_000_000;
        assert!(up.settling(t), "reason: woken_as_aibd_starts");
        assert!(!up.settling(t + 60));
        assert!(!up.settling(t + 125), "a slow look is no sleep");
        assert!(up.settling(t + 7_200), "reason: woken_as_the_lid_opens");
        assert!(!up.settling(t + 7_260));
        assert!(up.settling(t), "the clock set back: looked at anew");
        let settling = Busy {
            settling: true,
            ..FREE
        };
        let mut k = kept();
        assert_eq!(look(&mut k, at(0, 12, 0), settling), None);
        let d = look(&mut k, at(0, 12, 1), FREE).unwrap();
        assert_eq!((d.at, d.late), (at(0, 9, 0), true), "reason: wake_lost");
        assert_eq!(k.due("new", at(0, 14, 30), 10, settling), None);
        assert!(k.due("new", at(0, 14, 31), 10, FREE).is_some());
    }

    #[test]
    fn a_file_that_does_not_read_makes_up_nothing() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        assert_eq!(load(&p), Kept::default());
        let k = kept();
        save(&p, &k).unwrap();
        assert_eq!(load(&p), k);
        std::fs::write(&p, "{\"since\":").unwrap();
        let mut k = load(&p);
        k.times(&[540, 870], at(3, 12, 0));
        assert_eq!(
            look(&mut k, at(3, 12, 1), FREE),
            None,
            "reason: broken_made_up"
        );
        assert!(look(&mut k, at(3, 14, 31), FREE).is_some());
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        assert_eq!(load(&p), Kept::default());
        assert!(save(&p, &k).is_err());
    }
}
