//! What each plugin would save, and what it costs itself, written down after a round
//! (DESIGN-auto-off-1222-r2 §1–3). **It is only written down**: nothing is switched by it, and no
//! result knows of it. The base counts; a plugin cannot say what it saved.
//!
//! Seconds of checks that would not run are never added up: beside a long one they would have
//! been over anyway. The same checks are laid out twice, with the plugin and without it, and the
//! two lengths are compared. The clock on the wall is not used: a busy computer is no plugin's
//! merit.

use crate::ask::{GRADE, HOSTS, PRECHECK, SHADOW};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// One check that ran in this round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Job {
    /// Its place in the list.
    pub n: usize,
    pub secs: f64,
    /// ③ would not run it again, and it passed again.
    pub same: bool,
    /// ② would not run it, and it did not pass: `secs` were for nothing.
    pub cannot: bool,
}

/// What ran, as it was laid out: batches one after another, `lanes` checks at once in each.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub batches: Vec<Vec<Job>>,
    pub lanes: usize,
    /// Lanes when ④ shares out; None = one computer, or its times there are not known.
    pub spread: Option<usize>,
}

/// Which of the three are on.
#[derive(Clone, Copy)]
struct On {
    shadow: bool,
    precheck: bool,
    hosts: bool,
}

/// When each check is over: a batch starts when the one before it is over, and a check goes
/// where it is free first.
pub fn ends(batches: &[Vec<(usize, f64)>], lanes: usize) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    // whole microseconds: they can be put in order, and a wild number from the record stays one
    let mut from = 0_u64;
    for b in batches {
        let lanes = lanes.min(b.len()).max(1);
        let mut free: BinaryHeap<Reverse<u64>> = (0..lanes).map(|_| Reverse(from)).collect();
        for (n, secs) in b {
            let start = free.pop().map_or(from, |Reverse(t)| t);
            let end = start.saturating_add((secs * 1e6).round() as u64);
            free.push(Reverse(end));
            out.push((*n, end as f64 / 1e6));
        }
        from = free.into_iter().map(|Reverse(t)| t).fold(from, u64::max);
    }
    out
}

impl Day {
    fn length(&self, on: On) -> f64 {
        let runs = |j: &&Job| !(on.shadow && j.same || on.precheck && j.cannot);
        let batches: Vec<Vec<(usize, f64)>> = self
            .batches
            .iter()
            .map(|b| b.iter().filter(runs).map(|j| (j.n, j.secs)).collect())
            .collect();
        let lanes = self.spread.filter(|_| on.hosts).unwrap_or(self.lanes);
        ends(&batches, lanes)
            .into_iter()
            .fold(0.0, |a, (_, e)| a.max(e))
    }

    /// `(what is shown, what decides)` for ③, ② and ④, in this order. The first ones add up to
    /// what all three save, each counted after the one before it; the second is what is lost
    /// when only that one is off, and is never added up.
    pub fn saves(&self) -> [(f64, f64); 3] {
        let len = |shadow, precheck, hosts| {
            self.length(On {
                shadow,
                precheck,
                hosts,
            })
        };
        let all = len(true, true, true);
        let (none, one, two) = (
            len(false, false, false),
            len(true, false, false),
            len(true, true, false),
        );
        [
            (none - one, len(false, true, true) - all),
            (one - two, len(true, false, true) - all),
            (two - all, len(true, true, false) - all),
        ]
    }
}

/// A check for ①: did a **new** red show, or is it not known because it never got its turn?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Red {
    No,
    New,
    Unknown,
}

/// By how many seconds ① showed the first new red sooner: `(at least, at most)`, below 0 when it
/// was later. What never got its turn may have been red, or not: the two ends. The second is not
/// known when nobody ever saw how long one of those takes (`timed`). None = there was no new red.
pub fn sooner(
    with: &[Vec<(usize, f64)>],
    without: &[Vec<(usize, f64)>],
    lanes: usize,
    red: &dyn Fn(usize) -> Red,
    timed: &dyn Fn(usize) -> bool,
) -> Option<(f64, Option<f64>)> {
    let first = |b: &[Vec<(usize, f64)>], unknown: bool| {
        ends(b, lanes)
            .into_iter()
            .filter(|(n, _)| red(*n) == Red::New || unknown && red(*n) == Red::Unknown)
            .map(|(_, e)| e)
            .reduce(f64::min)
    };
    let is = first(with, false)?;
    let all = without.iter().flatten();
    let known = all
        .clone()
        .all(|(n, _)| red(*n) != Red::Unknown || timed(*n));
    let most = first(without, false)? - is;
    Some((first(without, true)? - is, known.then_some(most)))
}

/// The seconds a check usually takes: the middle one of its last three runs here, `(seconds,
/// nothing had changed since the run before)`, newest first. A tool that keeps what it built
/// (`cached`) is only as slow as it is with nothing changed: the rest is not a plugin's merit.
pub fn usual(past: &[(f64, bool)], cached: bool) -> Option<f64> {
    let fit = past.iter().filter(|(_, again)| *again || !cached);
    let mut v: Vec<f64> = fit.take(3).map(|(s, _)| *s).collect();
    v.sort_by(f64::total_cmp);
    // of two, the shorter
    v.get(v.len().saturating_sub(1) / 2).copied()
}

/// What is written down of one plugin after a round.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub plugin: &'static str,
    /// Its program from start to end, and the base's look at its answer.
    pub cost: f64,
    /// What people are shown. For ① the least it can be.
    pub saves: Option<f64>,
    /// ①: the most it can be, when that is known.
    pub most: Option<f64>,
    /// ②③④: what is lost when only this one is off.
    pub alone: Option<f64>,
    /// ③: `saves` from the times of earlier rounds instead of this one's, to see how far off
    /// that is.
    pub guess: Option<f64>,
    /// Why there is no number: a fixed word.
    pub why: Option<&'static str>,
}

impl Saved {
    pub fn none(plugin: &'static str, cost: f64, why: &'static str) -> Saved {
        Saved {
            why: Some(why),
            saves: None,
            ..Saved::of(plugin, cost, 0.0)
        }
    }
    pub fn of(plugin: &'static str, cost: f64, saves: f64) -> Saved {
        Saved {
            plugin,
            cost,
            saves: Some(saves),
            most: None,
            alone: None,
            guess: None,
            why: None,
        }
    }
    pub fn json(&self) -> Value {
        // milliseconds are enough
        let r = |s: Option<f64>| s.map(|s| (s * 1000.0).round() / 1000.0);
        json!({
            "name": self.plugin, "cost": r(Some(self.cost)), "saves": r(self.saves),
            "most": r(self.most), "alone": r(self.alone), "guess": r(self.guess),
            "why": self.why,
        })
    }
}

/// What a round knows of itself when it is over.
pub struct Told<'a> {
    pub day: &'a Day,
    /// The same with every check at its usual time; None = that of one ③ named is not known.
    pub usual: Option<&'a Day>,
    /// The engine keeps the order it is given: else ① has moved nothing.
    pub in_order: bool,
    pub sooner: Option<(f64, Option<f64>)>,
    /// ③ could tell what was not touched.
    pub knows: bool,
    pub hosts: usize,
}

/// `asked`: the plugins that were started, what each cost, and whether its answer was taken.
pub fn tell(asked: &[(&'static str, f64, bool)], t: &Told<'_>) -> Vec<Saved> {
    let (now, then) = (t.day.saves(), t.usual.map(Day::saves));
    asked
        .iter()
        .map(|&(p, cost, taken)| {
            let of = |k: usize| Saved {
                alone: Some(now[k].1),
                ..Saved::of(p, cost, now[k].0)
            };
            match p {
                HOSTS if t.hosts < 2 => Saved::none(p, cost, "one-computer"),
                // it cost time and nothing of it was used
                _ if !taken => Saved::of(p, cost, 0.0),
                GRADE if !t.in_order => Saved::none(p, cost, "own-order"),
                GRADE => match t.sooner {
                    None => Saved::none(p, cost, "no-new-red"),
                    Some((least, most)) => Saved {
                        most,
                        ..Saved::of(p, cost, least)
                    },
                },
                SHADOW if !t.knows => Saved::none(p, cost, "no-data"),
                SHADOW => Saved {
                    guess: then.map(|t| t[0].0),
                    ..of(0)
                },
                PRECHECK => of(1),
                _ if t.day.spread.is_none() => Saved::none(p, cost, "no-data"),
                _ => of(2),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(n: usize, secs: f64, same: bool) -> Job {
        Job {
            n,
            secs,
            same,
            cannot: false,
        }
    }
    fn day(jobs: Vec<Job>, lanes: usize, spread: Option<usize>) -> Day {
        Day {
            batches: vec![jobs],
            lanes,
            spread,
        }
    }

    /// DESIGN-auto-off-1222-r2 §7, first line.
    #[test]
    fn what_would_have_been_over_anyway_saves_nothing() {
        let mut jobs = vec![job(0, 6.0, false)];
        jobs.extend((1..4).map(|n| job(n, 2.0, true)));
        // two lanes beside the long one take the three: over at 4, long before it
        assert_eq!(day(jobs.clone(), 3, None).saves()[0], (0.0, 0.0));
        // one after another each of them counts
        assert_eq!(day(jobs, 1, None).saves()[0], (6.0, 6.0));
    }

    /// The table of its §3: 120, 30, 40 and 10 seconds.
    #[test]
    fn two_that_help_each_other_are_not_counted_twice() {
        let jobs = (0..12).map(|n| job(n, 10.0, n < 9)).collect();
        let [shadow, precheck, hosts] = day(jobs, 1, Some(3)).saves();
        assert_eq!((shadow.0, hosts.0), (90.0, 20.0), "reason: shown_off");
        assert_eq!((shadow.1, hosts.1), (30.0, 20.0), "reason: deciding_off");
        assert_eq!(precheck, (0.0, 0.0));
    }

    #[test]
    fn one_that_both_would_leave_out_counts_once_and_a_batch_waits_for_the_one_before() {
        let both = Job {
            cannot: true,
            ..job(1, 5.0, true)
        };
        let only = Job {
            cannot: true,
            ..job(2, 3.0, false)
        };
        let d = Day {
            batches: vec![vec![job(0, 4.0, false), both], vec![only]],
            lanes: 2,
            spread: None,
        };
        // 5 and then 3; without the first 4 and then 3; without both 4
        let [shadow, precheck, _] = d.saves();
        assert_eq!((shadow.0, precheck.0), (1.0, 3.0));
        // off alone: ② still leaves out the one both would
        assert_eq!((shadow.1, precheck.1), (0.0, 3.0), "reason: counted_twice");
        let t = Told {
            day: &d,
            usual: None,
            in_order: true,
            sooner: None,
            knows: true,
            hosts: 1,
        };
        let v = tell(&[(SHADOW, 0.1, true)], &t);
        assert_eq!((v[0].saves, v[0].alone), (Some(1.0), Some(0.0)));
    }

    #[test]
    fn a_wild_number_of_lanes_or_seconds_is_no_trouble() {
        let jobs: Vec<Job> = (0..20_000).map(|n| job(n, 1.0, n % 2 == 0)).collect();
        assert_eq!(day(jobs, usize::MAX, None).saves()[0], (0.0, 0.0));
        let wild = [f64::MAX, f64::INFINITY, f64::NAN, -1.0, 2.0];
        let jobs = wild.iter().enumerate().map(|(n, s)| job(n, *s, true));
        let all = day(jobs.collect(), 0, None).saves();
        assert!(all.iter().all(|(a, b)| a.is_finite() && b.is_finite()));
    }

    #[test]
    fn sooner_is_only_about_a_new_red_and_says_both_ends() {
        let one =
            |v: &[(usize, f64)]| -> Vec<Vec<(usize, f64)>> { v.iter().map(|x| vec![*x]).collect() };
        // it put 3 first, which went red after 2 seconds; 1 and 2 never got their turn
        let with = one(&[(3, 2.0), (1, 1.0), (2, 17.0)]);
        let without = one(&[(1, 1.0), (2, 17.0), (3, 2.0)]);
        let red = |n: usize| if n == 3 { Red::New } else { Red::Unknown };
        assert_eq!(
            sooner(&with, &without, 1, &red, &|_| true),
            Some((-1.0, Some(18.0)))
        );
        // nobody ever saw how long 2 takes
        let most = sooner(&with, &without, 1, &red, &|n| n != 2);
        assert_eq!(most, Some((-1.0, None)), "reason: made_up");
        // all ran: one number
        let red = |n: usize| if n == 3 { Red::New } else { Red::No };
        assert_eq!(
            sooner(&with, &without, 1, &red, &|_| false),
            Some((18.0, Some(18.0)))
        );
        assert_eq!(sooner(&with, &without, 1, &|_| Red::No, &|_| true), None);
        assert_eq!(
            sooner(&with, &without, 1, &|_| Red::Unknown, &|_| true),
            None
        );
    }

    #[test]
    fn a_usual_time_is_no_peak_and_what_a_tool_keeps_is_not_counted() {
        let p = |v: &[f64]| -> Vec<(f64, bool)> { v.iter().map(|s| (*s, false)).collect() };
        assert_eq!(usual(&p(&[20.0, 3.0, 2.0, 1.0, 1.0]), false), Some(3.0));
        assert_eq!(usual(&p(&[3.0, 2.0]), false), Some(2.0));
        assert_eq!(usual(&[], false), None);
        // a type check: 3 seconds after a change, half a second with none
        let types = [(3.0, false), (0.5, true), (3.1, false)];
        assert_eq!(usual(&types, true), Some(0.5), "reason: cache_counted");
        assert_eq!(usual(&types[..1], true), None);
    }

    #[test]
    fn what_is_not_known_is_said_and_never_nought() {
        let d = day(vec![job(0, 2.0, true)], 1, None);
        let slow = day(vec![job(0, 3.0, true)], 1, None);
        let t = |knows, hosts, sooner| Told {
            day: &d,
            usual: Some(&slow),
            in_order: true,
            sooner,
            knows,
            hosts,
        };
        let all = |taken| [GRADE, PRECHECK, SHADOW, HOSTS].map(|p| (p, 0.5, taken));
        let why = |v: &[Saved]| v.iter().map(|s| (s.saves, s.why)).collect::<Vec<_>>();
        let no = |w| (None, Some(w));
        assert_eq!(
            why(&tell(&all(true), &t(false, 1, None))),
            [
                no("no-new-red"),
                (Some(0.0), None),
                no("no-data"),
                no("one-computer")
            ]
        );
        let v = tell(&all(true), &t(true, 2, Some((-1.0, Some(18.0)))));
        assert_eq!((v[0].saves, v[0].most), (Some(-1.0), Some(18.0)));
        assert_eq!((v[2].saves, v[2].guess), (Some(2.0), Some(3.0)));
        assert_eq!(v[3].why, Some("no-data"));
        // an answer that was dropped: the time it took stands against nothing
        for s in tell(&all(false), &t(true, 2, Some((1.0, None)))) {
            assert_eq!((s.saves, s.cost), (Some(0.0), 0.5), "{}", s.plugin);
        }
        // a knife engine keeps an order of its own, and one usual time is not known
        let t = Told {
            in_order: false,
            usual: None,
            ..t(true, 1, Some((1.0, None)))
        };
        let v = tell(&all(true), &t);
        assert_eq!((v[0].saves, v[0].why), (None, Some("own-order")));
        assert_eq!((v[2].saves, v[2].guess), (Some(2.0), None));
    }
}
