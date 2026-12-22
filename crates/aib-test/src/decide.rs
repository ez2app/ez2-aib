//! May the last green be used again? The one place that says so.
//!
//! The first reason that holds is the answer, and every reason means "run it". The order is
//! the one of the per-knife design §4.2, which is 1.x's `reuse_index.decide` with the reasons
//! that were missing. On a release this is not asked at all.

use crate::item::Item;
use crate::ledger::{History, Row};
use crate::print::Tree;
use crate::trace::first_change;
use std::collections::BTreeMap;

const HOUR: i64 = 3_600_000;
/// How long a green stands without a real run: 3 days, doubled each time a run after (nearly)
/// that long was green again, at most 14.
const FIRST_MS: i64 = 72 * HOUR;
const MOST_MS: i64 = 14 * 24 * HOUR;
/// A larger file is not looked through for dates; it is then run.
const DATES_MAX: u64 = 4 * 1024 * 1024;

/// The tree and the machine as they are now.
#[allow(missing_debug_implementations)] // it holds a question
pub struct Now<'a> {
    pub at_ms: i64,
    pub tree: &'a Tree,
    /// The settings by name, each with a salted sum.
    pub env: &'a BTreeMap<String, String>,
    pub tool: &'a BTreeMap<String, String>,
    /// Minutes east of UTC here.
    pub offset_min: i64,
    /// What the whole project is now, or why that cannot be told.
    pub whole: &'a dyn Fn() -> Result<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub reuse: bool,
    /// A code of README.md.
    pub why: &'static str,
    /// What it is about: names of files, folders, settings; never a value.
    pub detail: Vec<String>,
    /// Everything the test read is as it was. Shown, and not enough: the whole project has to be.
    pub by_record: bool,
    /// The run it stands on, when it may be used again.
    pub from: Option<Row>,
}

impl Answer {
    pub fn run(why: &'static str) -> Self {
        Self::about(why, Vec::new())
    }

    pub fn about(why: &'static str, detail: Vec<String>) -> Self {
        Self {
            reuse: false,
            why,
            detail,
            by_record: false,
            from: None,
        }
    }
}

pub fn decide(history: &History, item: &Item, now: &Now<'_>) -> Answer {
    if item.always {
        return Answer::run("marked");
    }
    if history.damaged {
        return Answer::run("record-bad");
    }
    if history.interrupted {
        return Answer::run("interrupted");
    }
    let Some(last) = history.rows.last() else {
        return Answer::run("never-ran");
    };
    if !last.passed() {
        return Answer::run("last-not-green");
    }
    match last.cells {
        Some(c) if c.ran == 0 => return Answer::run("nothing-ran"),
        Some(c) if c.skipped > 0 => return Answer::run("had-skips"),
        _ => {}
    }
    if last.id != item.id {
        return Answer::run("test-changed");
    }
    // green now, and red before with nothing it had read then changed since
    let twice = history.rows.iter().any(|r| {
        !r.passed()
            && r.answers()
            && (&r.id, &r.tool, &r.env) == (&last.id, &last.tool, &last.env)
            && first_change(&r.seen, now.tree).is_none()
    });
    if twice {
        return Answer::run("unstable");
    }
    let same: Vec<&Row> = history
        .rows
        .iter()
        .filter(|r| r.passed() && r.key == last.key)
        .collect();
    let tool = differs(&last.tool, now.tool);
    if !tool.is_empty() {
        return Answer::about("tool-changed", tool);
    }
    let env = differs(&last.env, now.env);
    if !env.is_empty() {
        return Answer::about("env-changed", env);
    }
    if !last.cannot.is_empty() {
        return Answer::about("cannot-tell", last.cannot.clone());
    }
    let age = now.at_ms - last.at_ms();
    if age < 0 {
        return Answer::run("record-bad");
    }
    if age > stands_for(&same) {
        return Answer::run("expired");
    }
    if let Some((why, what)) = first_change(&last.seen, now.tree) {
        return Answer::about(why, vec![what]);
    }
    for p in last.seen.files.keys() {
        if date_passed(p, last.at_ms(), now) {
            return Answer::about("date-passed", vec![p.clone()]);
        }
    }
    // Both have to say so. What the record has missed so far were mostly files of the project; what
    // is outside it (the clock, chance, the machine) only the record can tell.
    let whole = (now.whole)();
    let same = matches!((&last.whole, &whole), (Some(was), Ok(is)) if was == is);
    if !same {
        let answer = match whole {
            Ok(_) => Answer::run("project-changed"),
            Err(e) => Answer::about("cannot-tell", vec![e]),
        };
        return Answer {
            by_record: true,
            ..answer
        };
    }
    Answer {
        reuse: true,
        why: "same",
        detail: Vec::new(),
        by_record: true,
        from: Some(last.clone()),
    }
}

/// The names whose value is not the same in both, or that only one has.
fn differs(was: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = was
        .iter()
        .filter(|(k, v)| now.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .chain(now.keys().filter(|k| !was.contains_key(*k)).cloned())
        .collect();
    out.sort();
    out
}

/// How long the last of these runs (same key, all green, oldest first) stands.
fn stands_for(same: &[&Row]) -> i64 {
    let mut stands = FIRST_MS;
    for w in same.windows(2) {
        if w[0].cells != w[1].cells {
            stands = FIRST_MS; // it did something else this time
        } else if w[1].at_ms() - w[0].at_ms() >= stands / 10 * 9 {
            stands = (stands * 2).min(MOST_MS);
        }
    }
    stands
}

/// The file says a date, and that day began or ended between the run and now. A test that asks
/// the clock is run anyway; this is for one that gets the day some way we did not see.
fn date_passed(p: &str, since: i64, now: &Now<'_>) -> bool {
    if p.split('/').any(|d| d == "node_modules") {
        return false;
    }
    let at = now.tree.at(p);
    let Ok(m) = std::fs::metadata(&at) else {
        return true;
    };
    if m.len() > DATES_MAX {
        return true;
    }
    let Ok(b) = std::fs::read(&at) else {
        return true;
    };
    days_in(&b).into_iter().any(|day| {
        [day, day + 1].into_iter().any(|d| {
            [0, now.offset_min].into_iter().any(|off| {
                let start = d * 24 * HOUR - off * 60_000;
                since < start && start <= now.at_ms
            })
        })
    })
}

/// Every `20YY-MM-DD` or `20YY/MM/DD` in the bytes, as days since 1970.
fn days_in(b: &[u8]) -> Vec<i64> {
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let mut out = Vec::new();
    for i in 0..b.len().saturating_sub(9) {
        let w = &b[i..i + 10];
        let shape = w.starts_with(b"20")
            && w.iter().enumerate().all(|(n, c)| match n {
                4 | 7 => matches!(c, b'-' | b'/'),
                _ => c.is_ascii_digit(),
            });
        if !shape || (i > 0 && digit(i - 1)) || digit(i + 10) {
            continue;
        }
        let text = String::from_utf8_lossy(w).replace('/', "-");
        let at = aib_ledger::envelope::parse_rfc3339_ms(&format!("{text}T00:00:00.000Z"));
        out.extend(at.map(|ms| ms / (24 * HOUR)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Runner;
    use crate::ledger::{line, Cells};
    use crate::print::sum;
    use crate::run::{Level, State};

    const T0: i64 = 1_800_000_000_000; // 2027-01-15T08:00Z

    struct Bench {
        dir: tempfile::TempDir,
        env: BTreeMap<String, String>,
        tool: BTreeMap<String, String>,
    }

    fn map(k: &str, v: &str) -> BTreeMap<String, String> {
        BTreeMap::from([(k.to_owned(), v.to_owned())])
    }

    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("t.test.js"), "t").unwrap();
            std::fs::write(dir.path().join("data"), "one").unwrap();
            Self {
                dir,
                env: map("LANG", "1"),
                tool: map("node", "v22"),
            }
        }

        fn item(&self) -> Item {
            Item::new(self.dir.path(), "t.test.js", Runner::Node).unwrap()
        }

        fn green(&self, go: &str, at: i64) -> Row {
            let mut r = line("row", &self.item(), Level::Dev, go, at);
            r.state = State::Bit.code().into();
            r.cells = Some(Cells {
                ran: 1,
                failed: 0,
                skipped: 0,
            });
            r.env = self.env.clone();
            r.tool = self.tool.clone();
            r.seen.files.insert("data".into(), Some(sum(b"one")));
            r.whole = Some("w".into());
            r.key = r.sum();
            r
        }

        fn ask(&self, rows: Vec<Row>, at_ms: i64) -> Answer {
            let h = History {
                rows,
                ..History::default()
            };
            self.ask_of(&h, at_ms)
        }

        fn ask_of(&self, h: &History, at_ms: i64) -> Answer {
            let tree = Tree::new(self.dir.path());
            decide(
                h,
                &self.item(),
                &Now {
                    at_ms,
                    tree: &tree,
                    env: &self.env,
                    tool: &self.tool,
                    offset_min: 480,
                    whole: &|| Ok("w".into()),
                },
            )
        }
    }

    #[test]
    fn nothing_changed_is_used_again() {
        let b = Bench::new();
        let a = b.ask(vec![b.green("1", T0)], T0 + HOUR);
        assert!(a.reuse, "{a:?}");
        assert_eq!(a.from.unwrap().go, "1");
    }

    /// The record says "same", and it is run unless the whole project is known to be what it was.
    #[test]
    fn the_record_alone_is_not_enough() {
        type Whole = Result<String, String>;
        let b = Bench::new();
        let ask = |was: Option<&str>, is: Whole| {
            let mut g = b.green("1", T0);
            g.whole = was.map(str::to_owned);
            let h = History {
                rows: vec![g],
                ..History::default()
            };
            let now = Now {
                at_ms: T0 + HOUR,
                tree: &Tree::new(b.dir.path()),
                env: &b.env,
                tool: &b.tool,
                offset_min: 0,
                whole: &|| is.clone(),
            };
            let a = decide(&h, &b.item(), &now);
            assert!(a.by_record);
            assert_eq!(a.reuse, a.from.is_some());
            (a.reuse, a.why)
        };
        assert_eq!(ask(Some("w"), Ok("w".into())), (true, "same"));
        assert_eq!(ask(Some("w"), Ok("x".into())), (false, "project-changed"));
        assert_eq!(ask(None, Ok("w".into())), (false, "project-changed"));
        assert_eq!(ask(Some("w"), Err("e".into())), (false, "cannot-tell"));
        assert_eq!(ask(None, Err("e".into())), (false, "cannot-tell"));
    }

    #[test]
    fn each_reason_alone_makes_it_run() {
        let b = Bench::new();
        let g = b.green("1", T0);
        let with = |f: &dyn Fn(&mut Row)| {
            let mut r = g.clone();
            f(&mut r);
            b.ask(vec![r], T0 + HOUR)
        };
        assert_eq!(b.ask(vec![], T0).why, "never-ran");
        assert_eq!(with(&|r| r.state = "miss".into()).why, "last-not-green");
        assert_eq!(with(&|r| r.state = "norun".into()).why, "last-not-green");
        assert_eq!(with(&|r| r.id = "x".into()).why, "test-changed");
        assert_eq!(
            with(&|r| r.cells.as_mut().unwrap().ran = 0).why,
            "nothing-ran"
        );
        assert_eq!(
            with(&|r| r.cells.as_mut().unwrap().skipped = 1).why,
            "had-skips"
        );
        let a = with(&|r| r.tool = map("node", "v21"));
        assert_eq!((a.why, a.detail), ("tool-changed", vec!["node".to_owned()]));
        let a = with(&|r| r.env = map("CI", "1"));
        assert_eq!(a.why, "env-changed");
        assert_eq!(a.detail, ["CI", "LANG"]);
        assert_eq!(
            with(&|r| r.cannot = vec!["clock".into()]).why,
            "cannot-tell"
        );
        assert_eq!(b.ask(vec![g.clone()], T0 - 1).why, "record-bad");
        for (interrupted, damaged, why) in
            [(true, false, "interrupted"), (false, true, "record-bad")]
        {
            let h = History {
                rows: vec![g.clone()],
                interrupted,
                damaged,
            };
            assert_eq!(b.ask_of(&h, T0 + HOUR).why, why);
        }
    }

    #[test]
    fn what_it_read_changed() {
        let b = Bench::new();
        std::fs::write(b.dir.path().join("data"), "two").unwrap();
        let a = b.ask(vec![b.green("1", T0)], T0 + HOUR);
        assert_eq!((a.why, a.detail), ("file-changed", vec!["data".to_owned()]));
        std::fs::remove_file(b.dir.path().join("data")).unwrap();
        assert_eq!(b.ask(vec![b.green("1", T0)], T0 + HOUR).why, "file-changed");
    }

    #[test]
    fn one_red_with_the_same_key_and_it_is_never_used_again() {
        let b = Bench::new();
        let mut red = b.green("1", T0);
        red.state = "miss".into();
        let a = b.ask(vec![red.clone(), b.green("2", T0 + 1)], T0 + HOUR);
        assert_eq!(a.why, "unstable");
        // the red was with other bytes: it was repaired since
        red.seen.files.insert("other".into(), None);
        let a = b.ask(vec![red.clone(), b.green("2", T0 + 1)], T0 + HOUR);
        assert_eq!(
            a.why, "unstable",
            "it stopped before it read all the green one did"
        );
        red.seen.files.insert("data".into(), Some("old".into()));
        assert!(b.ask(vec![red, b.green("2", T0 + 1)], T0 + HOUR).reuse);
    }

    #[test]
    fn a_green_stands_three_days_then_longer_and_never_over_fourteen() {
        let b = Bench::new();
        let at = |rows: &[i64], now: i64| {
            let rows = rows
                .iter()
                .map(|t| b.green(&t.to_string(), T0 + t * HOUR))
                .collect();
            b.ask(rows, T0 + now * HOUR).why
        };
        assert_eq!(at(&[0], 72), "same");
        assert_eq!(at(&[0], 73), "expired");
        assert_eq!(at(&[0, 73], 73 + 144), "same");
        assert_eq!(at(&[0, 73], 73 + 145), "expired");
        assert_eq!(
            at(&[0, 1, 2, 3], 3 + 73),
            "expired",
            "runs close together prove nothing"
        );
        let long = [0, 73, 73 + 145, 73 + 145 + 289, 73 + 145 + 289 + 337];
        assert_eq!(at(&long, long[4] + 336), "same");
        assert_eq!(at(&long, long[4] + 337), "expired");
    }

    #[test]
    fn a_day_it_reads_about_went_by() {
        let b = Bench::new();
        let mut r = b.green("1", T0);
        let day = |text: &str| {
            std::fs::write(b.dir.path().join("data"), text).unwrap();
        };
        let mut why = |text: &str| {
            day(text);
            r.seen
                .files
                .insert("data".into(), Some(sum(text.as_bytes())));
            b.ask(vec![r.clone()], T0 + 24 * HOUR).why
        };
        assert_eq!(why("until 2027-01-16"), "date-passed");
        assert_eq!(why("until 2027/01/15"), "date-passed", "the day ended");
        assert_eq!(why("until 2027-01-20"), "same");
        assert_eq!(why("since 2026-12-01"), "same");
        assert_eq!(why("no 12027-01-16 nor 2027-01-160"), "same");
        assert_eq!(why("not a day: 2027-02-30"), "same");
    }
}
