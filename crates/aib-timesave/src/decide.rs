//! Did it pass? The one place that says so of a command of the project.
//!
//! It passed only when there is something to show for it; the first thing that is missing is the
//! answer. What nothing speaks against and nothing proves is [`State::Unsure`]: neither passed
//! nor failed, said with its reason, and the round is then not all well.
//!
//! What a pass stands on:
//! - it ended by itself, with 0;
//! - its line lets that end through (`jest || true`, `jest | tee log` do not);
//! - tests: the tool is one we know, and says that at least one passed and none failed. A type
//!   check or a build has only its end to show.
//!
//! That the files stayed as they were all through the round is held against the round as a whole
//! ([`crate::round::Summary::exit`]). Knives are judged by their own engine (`aib-knife`).

use crate::item::State;
use crate::said::{bad_for_none, ran, Ran};

/// How a command came to its end.
#[derive(Debug, Clone, Default)]
pub struct End<'a> {
    /// None: it was ended.
    pub code: Option<i32>,
    pub timed_out: bool,
    /// Somebody asked the whole round to stop.
    pub stopped: bool,
    /// It runs tests.
    pub test: bool,
    /// It was told to name every test it runs (`go test -v`).
    pub each: bool,
    /// Its line does not let its own end through ([`hides_end`]).
    pub hidden: bool,
    pub output: &'a str,
}

pub fn decide(e: &End<'_>) -> (State, Option<&'static str>) {
    if e.timed_out {
        return (State::NoRun, Some("timed-out"));
    }
    if e.code.is_none() && e.stopped {
        return (State::NoRun, Some("stopped"));
    }
    if e.code != Some(0) {
        return if e.test && bad_for_none(e.output) {
            (State::NoRun, Some("nothing-ran"))
        } else {
            (State::Miss, None)
        };
    }
    let said = e.test.then(|| ran(e.output, e.each));
    match said {
        Some(Ran::Failed) => return (State::Miss, Some("said-failed")),
        Some(Ran::None) => return (State::NoRun, Some("nothing-ran")),
        _ => {}
    }
    if e.hidden {
        return (State::Unsure, Some("end-hidden"));
    }
    if said == Some(Ran::Unknown) {
        return (State::Unsure, Some("not-counted"));
    }
    (State::Bit, None)
}

/// What is in the list and has no command: known not to run, or not known.
pub fn without_command(why: &str) -> State {
    match why {
        "tests-above" | "not-all-seen" => State::Unsure,
        _ => State::NoRun,
    }
}

/// Can this line end well though a command in it did not? A shell gives on the end of the last
/// one of a pipe or a list, and of what stands after `||`. In quotes nothing is a command.
pub fn hides_end(line: &str) -> bool {
    if line.contains("pipefail") && !line.contains("||") {
        return false;
    }
    let c: Vec<char> = line.trim().chars().collect();
    let mut quoted = None;
    let mut n = 0;
    while n < c.len() {
        let next = c.get(n + 1).copied().unwrap_or(' ');
        match (quoted, c[n]) {
            (_, '\\') => n += 1,
            (Some(q), x) => {
                if x == q {
                    quoted = None;
                }
            }
            (None, x @ ('"' | '\'' | '`')) => quoted = Some(x),
            (None, '|') if next == '|' => {
                // `|| exit 1` says it all the same
                let rest: String = c[n + 2..].iter().collect();
                let code = rest.trim_start().strip_prefix("exit ");
                let code = code.and_then(|r| r.split_whitespace().next());
                if !code.is_some_and(|c| c.parse::<u8>().is_ok_and(|c| c > 0)) {
                    return true;
                }
                n += 1;
            }
            (None, '&') if next == '&' => n += 1,
            // `2>&1`, `&>file`
            (None, '&') if next == '>' || (n > 0 && c[n - 1] == '>') => {}
            (None, '|') => return true,
            (None, '&' | ';' | '\n') if n + 1 < c.len() => return true,
            (None, '&') => return true,
            _ => {}
        }
        n += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(output: &str) -> End<'_> {
        End {
            code: Some(0),
            test: true,
            output,
            ..End::default()
        }
    }

    #[test]
    fn it_passed_only_when_everything_a_pass_stands_on_is_there() {
        let well = "ℹ pass 3\nℹ fail 0";
        assert_eq!(decide(&end(well)), (State::Bit, None));
        let not = |e: End<'_>, state, why: &'static str| {
            assert_eq!(decide(&e), (state, Some(why)), "reason: taken_as_pass");
        };
        not(end("all good"), State::Unsure, "not-counted");
        not(end("ℹ pass 0"), State::NoRun, "nothing-ran");
        not(end("ℹ pass 3\nℹ fail 1"), State::Miss, "said-failed");
        let hidden = |output| End {
            hidden: true,
            ..end(output)
        };
        not(hidden(well), State::Unsure, "end-hidden");
        not(hidden("ℹ fail 1"), State::Miss, "said-failed");
        let late = End {
            timed_out: true,
            ..end(well)
        };
        not(late, State::NoRun, "timed-out");
        let cut = End {
            code: None,
            stopped: true,
            ..end(well)
        };
        not(cut, State::NoRun, "stopped");
        let none = End {
            code: Some(1),
            ..end("No tests found, exiting with code 1")
        };
        not(none, State::NoRun, "nothing-ran");
        for code in [Some(1), None] {
            let e = End { code, ..end(well) };
            assert_eq!(decide(&e), (State::Miss, None), "reason: bad_end_passed");
        }
        // a build has its end and nothing else
        let build = End {
            test: false,
            ..end("")
        };
        assert_eq!(decide(&build), (State::Bit, None));
        let build = End {
            hidden: true,
            ..build
        };
        not(build, State::Unsure, "end-hidden");
    }

    #[test]
    fn a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen() {
        for line in [
            "jest || true",
            "jest||:",
            "jest | tee t.log",
            "jest; echo done",
            "jest & wait",
            "jest &",
            "vitest run || exit 0",
            "set -o pipefail; jest | tee t || true",
            "a\nb",
        ] {
            assert!(hides_end(line), "reason: hidden_end_missed {line}");
        }
        for line in [
            "jest",
            "tsc && vite build",
            "jest 2>&1",
            "jest &> log",
            "jest || exit 1",
            "jest --testNamePattern 'a|b; c'",
            r"mocha --grep a\|b",
            "set -o pipefail && jest | tee t.log",
            "jest;",
        ] {
            assert!(!hides_end(line), "reason: said_of_a_plain_line {line}");
        }
    }
}
