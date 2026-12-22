//! What each knife is doing, told the moment it changes (DESIGN-per-knife-live-resume-1222-r3
//! §1): the runner says it here, whoever listens hears it. Telling changes nothing: the printed
//! lines and the exit code are as before with nobody listening.
//!
//! Every knife the runner is given is told an end, whatever became of it: the runner's early
//! `continue`s (not green before the knife, no anchor, a path that is not safe, a program that is
//! not here) used to be a printed line only.

use crate::outcome::{Outcome, Verdict, Why};
use crate::spec::Knife;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Its command runs with no knife in: is it green before?
    Base,
    /// The knife is in and its command runs.
    Run,
    /// The named test went red.
    Bit,
    /// Everything stayed green.
    Miss,
    /// Red, and not the test the knife names.
    Wrong,
    /// Not judged; `why` says why.
    NoRun,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub state: State,
    /// A fixed word, for `NoRun` only.
    pub why: Option<&'static str>,
    pub secs: Option<f64>,
    /// The tests that went red.
    pub failed: Vec<String>,
    /// What the command said (an end only).
    pub output: Option<String>,
}

impl Live {
    pub fn at(state: State) -> Live {
        Live {
            state,
            why: None,
            secs: None,
            failed: Vec::new(),
            output: None,
        }
    }
    pub fn no_run(why: &'static str, output: Option<&str>) -> Live {
        Live {
            why: Some(why),
            output: output.map(str::to_owned),
            ..Live::at(State::NoRun)
        }
    }
}

/// `cargo test` ran and every one of its programs ran 0 tests.
pub fn nothing_ran(out: &str) -> bool {
    let mut any = false;
    for l in out.lines().filter(|l| l.starts_with("test result: ")) {
        any = true;
        if !(l.contains(" 0 passed; 0 failed;")) {
            return false;
        }
    }
    any
}

/// The verdict as a state. `rc`: how the command ended.
pub fn of(v: &Verdict, rc: Option<i32>, output: Option<&str>, secs: f64) -> Live {
    let (state, why) = match &v.outcome {
        Outcome::Bit => (State::Bit, None),
        // the engine calls "red, and not the one it names" survived too
        Outcome::Survived if rc != Some(0) => (State::Wrong, None),
        Outcome::Survived if output.is_some_and(nothing_ran) => (State::NoRun, Some("nothing-ran")),
        Outcome::Survived => (State::Miss, None),
        Outcome::NotFallen => (State::NoRun, Some("not-built")),
        Outcome::AnchorMissing(_) => (State::NoRun, Some("anchor")),
        Outcome::Undecided(w) => (
            State::NoRun,
            Some(match w {
                Why::RestoreMismatch => "tree-changed",
                Why::Timeout => "timed-out",
                Why::Leftovers(_) | Why::ProcessesUnreadable => "leftovers",
                Why::OutputUnreadable => "output-unread",
                Why::Ambiguous => "ambiguous",
                Why::NotRunHere => "not-here",
                Why::KnifeGone => "knife-gone",
            }),
        ),
    };
    Live {
        state,
        why,
        secs: Some(secs),
        failed: v.failed.clone(),
        output: output.map(str::to_owned),
    }
}

/// Who hears a run's changes; it goes with that run alone.
pub struct Ear {
    hear: Box<Hear>,
    /// It has heard enough: no further knife is started.
    enough: AtomicBool,
}

type Hear = dyn Fn(&Knife, &Live) -> ControlFlow<()> + Send + Sync;

impl Ear {
    /// `hear` is called on the thread that runs the knife. `Break` = start no further knife; the
    /// ones already running come to their end. With somebody listening the runner prints nothing:
    /// what it would print is told.
    pub fn new(
        hear: impl Fn(&Knife, &Live) -> ControlFlow<()> + Send + Sync + 'static,
    ) -> Arc<Ear> {
        Arc::new(Ear {
            hear: Box::new(hear),
            enough: AtomicBool::new(false),
        })
    }
    pub(crate) fn tell(&self, k: &Knife, live: &Live) {
        if (self.hear)(k, live).is_break() {
            self.enough.store(true, Ordering::SeqCst);
        }
    }
    pub(crate) fn enough(&self) -> bool {
        self.enough.load(Ordering::SeqCst)
    }
}

pub(crate) fn tell(ear: Option<&Arc<Ear>>, k: &Knife, live: &Live) {
    if let Some(e) = ear {
        e.tell(k, live);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(outcome: Outcome) -> Verdict {
        Verdict {
            outcome,
            stop: false,
            failed: vec!["t::a".into()],
        }
    }

    #[test]
    fn red_in_another_test_and_no_test_at_all_are_not_a_miss() {
        let state = |o, rc, out: &str| {
            let l = of(&v(o), rc, Some(out), 1.0);
            (l.state, l.why)
        };
        let ran = "test result: ok. 3 passed; 0 failed; 0 ignored";
        let none = "test result: ok. 0 passed; 0 failed; 0 ignored\ntest result: ok. 0 passed; 0 failed; 0 ignored";
        assert_eq!(state(Outcome::Bit, Some(101), ran), (State::Bit, None));
        assert_eq!(state(Outcome::Survived, Some(0), ran), (State::Miss, None));
        assert_eq!(
            state(Outcome::Survived, Some(101), ran),
            (State::Wrong, None)
        );
        assert_eq!(
            state(Outcome::Survived, Some(0), none),
            (State::NoRun, Some("nothing-ran"))
        );
        // one program ran none, another ran some: that is a miss
        let some = format!("{none}\n{ran}");
        assert_eq!(state(Outcome::Survived, Some(0), &some).0, State::Miss);
        assert_eq!(state(Outcome::Survived, Some(0), "").0, State::Miss);
        assert_eq!(
            state(Outcome::Undecided(Why::Timeout), None, ""),
            (State::NoRun, Some("timed-out"))
        );
        assert_eq!(
            state(Outcome::NotFallen, Some(101), ""),
            (State::NoRun, Some("not-built"))
        );
    }
}
