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
//!   check or a build has only its end to show, and must not speak of an error of its own.
//!
//! That the files stayed as they were all through the round is held against the round as a whole
//! ([`crate::round::Summary::exit`]). Knives are judged by their own engine (`aib-knife`).

use crate::item::State;
use crate::said::{bad_for_none, ran, speaks_of_errors, Ran};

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
    /// Its line does not let its own end through ([`crate::shell::hides_end`]).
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
        if not_installed(e) {
            return (State::NoRun, Some("tool-not-installed"));
        }
        return if e.test && bad_for_none(e.output) {
            (State::NoRun, Some("nothing-ran"))
        } else {
            let why = package_missing(e.output).then_some("package-missing");
            (State::Miss, why)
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
    match said {
        Some(Ran::Unknown) => return (State::Unsure, Some("not-counted")),
        Some(Ran::Part) => return (State::Unsure, Some("one-found-none")),
        _ if speaks_of_errors(e.output, e.test) => {
            return (State::Unsure, Some("says-errors"));
        }
        _ => {}
    }
    (State::Bit, None)
}

/// Its tool is not there: nothing was checked, so nothing is wrong yet. Said by the shell or by
/// Python itself; a test's own `/users/1: not found` is no such thing. Not when a test failed
/// before that.
fn not_installed(e: &End<'_>) -> bool {
    let lost = |l: &str| {
        let shell = [
            "sh: ",
            "bash: ",
            "/bin/sh: ",
            "/bin/bash: ",
            "zsh: ",
            "dash: ",
        ];
        let shell = shell.iter().any(|s| l.starts_with(s)) || e.code == Some(127);
        let python = |p: &str| {
            let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
            name.starts_with("python") && !name.contains(' ')
        };
        (shell && l.ends_with("not found") && l.contains(": "))
            || l.ends_with("is not recognized as an internal or external command,")
            || l.split_once(": No module named ")
                .is_some_and(|(p, _)| python(p))
    };
    // the very file that node was to start: `Cannot find module '…/node_modules/typescript/bin/tsc'`
    let first = |l: &str| {
        let file = l.split_once("Cannot find module '").map(|(_, f)| f);
        let own = |f: &str| f.replace('\\', "/").contains("/node_modules/");
        file.is_some_and(own) && e.output.contains("requireStack: []")
    };
    let lost = |l: &str| lost(l) || first(l);
    let said = || e.output.lines().rev().take(60).any(|l| lost(l.trim()));
    let nothing_ran = !e.test || !matches!(ran(e.output, e.each), Ran::Failed | Ran::Some);
    e.code.is_some() && nothing_ran && said()
}

/// A package that the project asks for is not there, or a name in it is wrong: the tool cannot tell
/// the two apart, so it stays failed and both are said.
fn package_missing(output: &str) -> bool {
    output.lines().any(|l| {
        let l = l.trim();
        let node = l
            .split_once("Cannot find module '")
            .or(l.split_once("Cannot find package '"));
        let own = |n: &str| n.starts_with(['.', '/', '\\']) || n.contains(":\\");
        node.is_some_and(|(_, n)| !own(n))
            || l.contains("ModuleNotFoundError: No module named '")
            || (l.contains("vendor/autoload.php") && l.contains("ailed to open"))
    })
}

/// What is in the list and has no command: known not to run, or not known.
pub fn without_command(why: &str) -> State {
    match why {
        "tests-above" | "not-all-seen" => State::Unsure,
        _ => State::NoRun,
    }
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
        let types = "a.ts(1,1): error TS2322: no\nℹ pass 3\nℹ fail 0";
        not(end(types), State::Unsure, "says-errors");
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
        // the tool is not there: nothing was checked
        for t in [
            "> vitest run\nsh: 1: vitest: not found",
            "sh: tsc: command not found",
            "/usr/bin/python3: No module named pytest",
            "'jest' is not recognized as an internal or external command,\noperable program",
        ] {
            let e = End {
                code: Some(1),
                ..end(t)
            };
            not(e, State::NoRun, "tool-not-installed");
        }
        // the file that node was to start, and one that a test asks for
        let gone = |from: &str| {
            format!("Error: Cannot find module '/p/node_modules/typescript/bin/tsc'\n  {from}")
        };
        for (from, state) in [
            ("requireStack: []", State::NoRun),
            ("requireStack: [ '/p/a.js' ]", State::Miss),
        ] {
            let text = gone(from);
            let e = End {
                code: Some(1),
                ..end(&text)
            };
            assert_eq!(decide(&e).0, state, "reason: missing_tool {from}");
        }
        let e = End {
            code: Some(127),
            ..end("not ok 1 - a\nsh: 1: tsc: not found")
        };
        assert_eq!(decide(&e).0, State::Miss, "reason: red_hidden");
        for t in [
            "Error: GET /users/1: not found",
            "error: ./a.css: not found",
            "ModuleNotFoundError: No module named 'python_x'",
        ] {
            let e = End {
                code: Some(1),
                ..end(t)
            };
            assert_eq!(decide(&e).0, State::Miss, "reason: red_hidden {t}");
        }
        for (t, why) in [
            (
                "Error: Cannot find module 'express'",
                Some("package-missing"),
            ),
            ("Error: Cannot find module './a'", None),
        ] {
            let e = End {
                code: Some(1),
                ..end(t)
            };
            assert_eq!(decide(&e), (State::Miss, why));
        }
        let two = "No tests found, exiting with code 0\nTests: 2 passed, 2 total";
        not(end(two), State::Unsure, "one-found-none");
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
        let build = End {
            test: false,
            ..end("a.ts(1,1): error TS2322: no")
        };
        not(build, State::Unsure, "says-errors");
    }
}
