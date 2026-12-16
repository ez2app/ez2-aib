//! `aib-knife one`: one knife of one script, run again alone (PV22 甲段 A1, ASSIGN-pv22-timesave
//! 9ad07 12-15; Andy 12-15 23:2x 「找到紅先單獨抽出來測，測完下一步怎麼做最好」).
//!
//! When a run shows a knife red (SURVIVED, NOT-FALLEN, NOT-RUN), that one knife is run again
//! by itself: its anchor counted, its command's baseline run before and after (a test that is red
//! on its own at some hours turns red half way), and the knife itself `times` times. What came
//! of it is one of four kinds, each with its own next step, so nobody presses Re-run on a whole
//! round of hours to learn what thirty seconds could:
//!
//! 1. the baseline is red (no knife in, the test is red anyway): fix the test; the file is not
//!    judged;
//! 2. the knife survives every time: the guard it names is really missing; fix the program, then
//!    run again only this knife, its file and the knives of the files that changed;
//! 3. the check is out of date (its anchor is found 0 or several times, or its change does not
//!    build): the knife's owner moves it or retires it, and it counts only once it really bites;
//! 4. it bites some times and not others: flaky; note the machine and the time, open a ticket,
//!    it is not green; a second time for the same knife goes up a level.
//!
//! A knife that bites every time here has no kind: the red it was asked about did not come from
//! this knife's code here (on the machine that saw it, that is kind 4).
//!
//! Nothing here is taken from the resume ledger: every run is run now (`reused=0`).

use crate::outcome::{Noop, Outcome};

/// How many times a knife is run alone unless told otherwise (Andy: 「單測重跑 3 次」).
pub const DEFAULT_TIMES: usize = 3;

/// What one knife run alone came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OneClass {
    /// Kind 1: the command is red with no knife in (before, or after the knife runs).
    BaselineRed,
    /// Kind 2: the knife survives every run.
    SurvivesAlways,
    /// Kind 3: the knife is out of date; why.
    StaleCheck(String),
    /// Kind 4: some runs bite and some do not.
    Flaky,
    /// No kind: it bites every run here.
    BitesAlways,
    /// No kind: nothing could be judged (a timeout, a restore that failed, a test not run); why.
    Undecided(String),
}

impl OneClass {
    pub fn tag(&self) -> &'static str {
        match self {
            OneClass::BaselineRed => "BASELINE-RED",
            OneClass::SurvivesAlways => "SURVIVES-ALWAYS",
            OneClass::StaleCheck(_) => "STALE-CHECK",
            OneClass::Flaky => "FLAKY",
            OneClass::BitesAlways => "BITES-ALWAYS",
            OneClass::Undecided(_) => "UNDECIDED",
        }
    }

    /// Andy's kind (1–4); `None` when it has none.
    pub fn kind(&self) -> Option<u8> {
        match self {
            OneClass::BaselineRed => Some(1),
            OneClass::SurvivesAlways => Some(2),
            OneClass::StaleCheck(_) => Some(3),
            OneClass::Flaky => Some(4),
            OneClass::BitesAlways | OneClass::Undecided(_) => None,
        }
    }

    /// The next step, for the person or seat who asked.
    pub fn next_step(&self) -> String {
        match self {
            OneClass::BaselineRed => "fix the test first (red with no knife in); this file is not judged / 先修測試，這一檔不判".to_owned(),
            OneClass::SurvivesAlways => "the guard is missing: fix the program, then run only this knife, its file and the knives of the changed files; if a second guard now catches it, it is kind 3 for the owner / 修程式，只補跑這把 + 同檔 + 改動檔關聯的刀".to_owned(),
            OneClass::StaleCheck(why) => format!("the check is out of date ({why}): its owner moves or retires it, and it counts only once it bites / 擁有者重錨或退役，要真咬才算"),
            OneClass::Flaky => "flaky: note the machine and the time, open a ticket; not green; a second time for this knife goes up a level / 偶發：記機器與時間、開單，不算綠".to_owned(),
            OneClass::BitesAlways => "it bites every time here: the red asked about did not come from this knife's code here; on the machine that saw it, it is flaky (kind 4) / 這裡每次都咬：那次紅在那台算偶發".to_owned(),
            OneClass::Undecided(why) => format!("nothing could be judged ({why}): look at the output above / 判不了，看上面的輸出"),
        }
    }
}

/// The kind of one knife run alone. `anchor`: how often its `old` text is in its file (only 1
/// runs anything); `before` / `after`: its command with no knife in, before and after the knife
/// runs (`after` is `None` when it was not run); `outs`: each run of the knife.
pub fn classify_one(
    anchor: usize,
    before: &Noop,
    after: Option<&Noop>,
    outs: &[Outcome],
) -> OneClass {
    if anchor != 1 {
        return OneClass::StaleCheck(format!("its anchor is found {anchor} times, must be 1"));
    }
    if *before != Noop::Green || after.is_some_and(|a| *a != Noop::Green) {
        return OneClass::BaselineRed;
    }
    let n = outs.len();
    if n == 0 {
        return OneClass::Undecided("the knife did not run".to_owned());
    }
    let count = |f: fn(&Outcome) -> bool| outs.iter().filter(|o| f(o)).count();
    let bit = count(|o| matches!(o, Outcome::Bit));
    let survived = count(|o| matches!(o, Outcome::Survived));
    let not_fallen = count(|o| matches!(o, Outcome::NotFallen));
    if bit == n {
        OneClass::BitesAlways
    } else if survived == n {
        OneClass::SurvivesAlways
    } else if not_fallen == n {
        OneClass::StaleCheck("its change does not build (NOT-FALLEN)".to_owned())
    } else if bit > 0 && bit + survived + not_fallen == n {
        OneClass::Flaky
    } else {
        // a run that could not be judged (timeout, restore, a test not run here, anchor gone)
        let why = outs
            .iter()
            .find(|o| !matches!(o, Outcome::Bit | Outcome::Survived | Outcome::NotFallen))
            .map(|o| o.to_string())
            .unwrap_or_default();
        OneClass::Undecided(format!(
            "{bit} bit, {survived} survived, {not_fallen} did not build, the rest: {why}"
        ))
    }
}

/// Which knife of a script a name picks: its own name (`k065@L236`), or its line (`L236`,
/// `@L236`, `236`). `None` when no knife or more than one matches.
pub fn pick<'a, T>(
    knives: &'a [T],
    name_of: impl Fn(&T) -> &str,
    want: &str,
) -> Result<&'a T, String> {
    let w = want.trim();
    let line = w.trim_start_matches('@').trim_start_matches('L');
    let by_line = !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit());
    let hits: Vec<&T> = knives
        .iter()
        .filter(|k| {
            let n = name_of(k);
            n == w || (by_line && n.rsplit_once("@L").is_some_and(|(_, l)| l == line))
        })
        .collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("no knife {w:?} in this script")),
        _ => Err(format!(
            "{} knives match {w:?}: give its whole name",
            hits.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::Why;

    const G: Noop = Noop::Green;

    #[test]
    fn a_knife_is_put_in_one_of_four_kinds_or_none() {
        use Outcome::{Bit, NotFallen, Survived};
        // anchor: only exactly once runs; 0 and 2 are the owner's to move (kind 3)
        assert_eq!(
            classify_one(1, &G, Some(&G), &[Bit, Bit, Bit]),
            OneClass::BitesAlways,
            "bites"
        );
        assert_eq!(
            classify_one(0, &G, Some(&G), &[]).kind(),
            Some(3),
            "anchor_0"
        );
        assert_eq!(
            classify_one(2, &G, Some(&G), &[]).kind(),
            Some(3),
            "anchor_2"
        );
        // baseline red before, or after (a test red at some hours turns red half way): kind 1
        assert_eq!(
            classify_one(1, &Noop::Red, Some(&G), &[Bit]),
            OneClass::BaselineRed,
            "before_red"
        );
        assert_eq!(
            classify_one(1, &G, Some(&Noop::Red), &[Bit]),
            OneClass::BaselineRed,
            "after_red"
        );
        assert_eq!(
            classify_one(1, &G, None, &[Bit]),
            OneClass::BitesAlways,
            "after_not_run"
        );
        // every run the same
        assert_eq!(
            classify_one(1, &G, Some(&G), &[Survived, Survived, Survived]),
            OneClass::SurvivesAlways,
            "survives"
        );
        assert_eq!(
            classify_one(1, &G, Some(&G), &[NotFallen, NotFallen, NotFallen]).kind(),
            Some(3),
            "not_fallen"
        );
        // mixed: flaky (kind 4), but only when one run bit
        assert_eq!(
            classify_one(1, &G, Some(&G), &[Bit, Survived, Bit]),
            OneClass::Flaky,
            "flaky"
        );
        assert_eq!(
            classify_one(1, &G, Some(&G), &[NotFallen, Bit, Bit]),
            OneClass::Flaky,
            "flaky_build"
        );
        assert_eq!(
            classify_one(1, &G, Some(&G), &[Survived, NotFallen, Survived]).tag(),
            "UNDECIDED",
            "no_bite_mixed"
        );
        // a run not judged is never read as a kind
        let und = Outcome::Undecided(Why::Timeout);
        assert_eq!(
            classify_one(1, &G, Some(&G), &[Bit, und.clone(), Bit]).tag(),
            "UNDECIDED",
            "timeout"
        );
        assert_eq!(
            classify_one(1, &G, Some(&G), &[und]).kind(),
            None,
            "timeout_kind"
        );
        assert_eq!(
            classify_one(1, &G, Some(&G), &[]).tag(),
            "UNDECIDED",
            "none_ran"
        );
    }

    #[test]
    fn each_kind_has_its_number_and_a_next_step() {
        let all = [
            (OneClass::BaselineRed, Some(1)),
            (OneClass::SurvivesAlways, Some(2)),
            (OneClass::StaleCheck("x".into()), Some(3)),
            (OneClass::Flaky, Some(4)),
            (OneClass::BitesAlways, None),
            (OneClass::Undecided("y".into()), None),
        ];
        for (c, k) in all {
            assert_eq!(c.kind(), k, "{}", c.tag());
            assert!(!c.next_step().is_empty(), "{}", c.tag());
        }
        assert!(OneClass::StaleCheck("its anchor".into())
            .next_step()
            .contains("its anchor"));
    }

    #[test]
    fn a_knife_is_picked_by_its_name_or_its_line_and_only_when_one_matches() {
        let ks = ["k001@L12", "k002@L30", "k003@L123"];
        let p = |w: &str| pick(&ks, |k| k, w).copied();
        assert_eq!(p("k002@L30"), Ok("k002@L30"), "name");
        assert_eq!(p("L30"), Ok("k002@L30"), "line_l");
        assert_eq!(p("@L30"), Ok("k002@L30"), "line_at");
        assert_eq!(p("30"), Ok("k002@L30"), "line_bare");
        assert!(p("3").is_err(), "a_line_is_whole_not_a_suffix");
        assert!(p("L13").is_err(), "no_such_line");
        assert!(p("k009@L30").is_err(), "no_such_name");
        assert!(p("").is_err(), "empty");
        let twice = ["k001@L5", "k002@L5"];
        assert!(
            pick(&twice, |k| k, "L5").unwrap_err().contains("2 knives"),
            "two_on_a_line"
        );
    }
}
