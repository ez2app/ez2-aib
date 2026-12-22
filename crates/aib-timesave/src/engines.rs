//! The two things that run items: the project's own commands, and the knife engine.
//!
//! One item = one command of the project here. One item per test file is `aib-test`'s (being
//! written); its library takes the place of [`Commands`] for tests, behind the same trait.

use crate::ask::program;
use crate::decide::{decide, End};
use crate::item::{knife_id, Item, State, What};
use crate::round::{Engine, Now, Tell};
use crate::said::{failed, left_out};
use aib_knife::live::{self, Ear};
use aib_knife::runner::{run_knives_heard, Source};
use aib_sys::run_group::run_with_timeout;
use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The project's own commands, one after another, in its folder as it is.
pub struct Commands {
    pub root: PathBuf,
    pub limit: Duration,
    /// Are the commands still the ones a person agreed to? Asked before each: a script may be
    /// changed while the one before it runs. If not: which files are others now.
    pub agreed: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

impl Engine for Commands {
    fn one_by_one(&self) -> bool {
        true
    }
    fn run(&self, items: &[&Item], _stop_at_red: bool, tell: Tell<'_>) -> Result<(), String> {
        for i in items {
            if let Err(files) = (self.agreed)() {
                tell(
                    i.id(),
                    Now {
                        why: Some("commands-changed".into()),
                        output: Some(files),
                        ..Now::at(State::NoRun)
                    },
                );
                continue;
            }
            tell(i.id(), Now::at(State::Run));
            tell(i.id(), self.one(i));
        }
        Ok(())
    }
}

impl Commands {
    fn one(&self, i: &Item) -> Now {
        let no = |why: &str, output: Option<String>| Now {
            why: Some(why.into()),
            output,
            ..Now::at(State::NoRun)
        };
        let What::Command {
            argv,
            dir,
            test,
            hidden,
        } = &i.what
        else {
            return no("not-started", None);
        };
        let cwd = self.root.join(dir);
        let Some(exe) = argv.first().and_then(|p| program(p, &cwd)) else {
            return no(
                // a file of the project's own cannot be installed
                if argv.first().is_some_and(|p| p.starts_with("./")) {
                    "not-started"
                } else {
                    "tool-not-installed"
                },
                argv.first().cloned(),
            );
        };
        let args: Vec<OsString> = argv[1..].iter().map(OsString::from).collect();
        let mut env = vec![(OsString::from("NO_COLOR"), OsString::from("1"))];
        if *test {
            // what a test runner that would stay and watch goes by to run once
            env.push(("CI".into(), "true".into()));
        }
        let start = Instant::now();
        let r = match run_with_timeout(exe.as_os_str(), &args, &cwd, &env, self.limit) {
            Ok(r) => r,
            Err(e) => {
                // `gradlew` that came without the right to run it
                let not_allowed = !may_run(&exe);
                let why = if not_allowed {
                    "not-allowed"
                } else {
                    "not-started"
                };
                return no(why, Some(e.to_string()));
            }
        };
        let go = ["go", "test", "-v"].map(str::to_owned);
        let (state, why) = decide(&End {
            code: r.rc,
            timed_out: r.timed_out,
            stopped: aib_sys::stop::asked(),
            test: *test,
            each: argv.starts_with(&go),
            hidden: hidden.is_some(),
            output: &r.output,
        });
        let mut now = Now {
            why: why.map(str::to_owned),
            left_out: if *test { left_out(&r.output) } else { 0 },
            failed: if *test && state.red() {
                failed(&r.output)
            } else {
                Vec::new()
            },
            ..Now::at(state)
        };
        now.secs = Some(start.elapsed().as_secs_f64());
        now.output = Some(r.output);
        now
    }
}

#[cfg(unix)]
fn may_run(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn may_run(_: &std::path::Path) -> bool {
    true
}

/// The knife engine: every knife through [`run_knives_with_workers`], each change heard as the
/// engine makes it. It groups knives by command itself, so inside one batch the order is its own.
pub struct Knives {
    pub repo: PathBuf,
    pub source: Source,
    pub workers: usize,
}

impl Engine for Knives {
    fn one_by_one(&self) -> bool {
        false
    }
    fn at_once(&self) -> usize {
        self.workers
    }
    fn in_order(&self) -> bool {
        false
    }
    fn run(&self, items: &[&Item], stop_at_red: bool, tell: Tell<'_>) -> Result<(), String> {
        let knives: Vec<_> = items
            .iter()
            .filter_map(|i| match &i.what {
                What::Knife(k) => Some((**k).clone()),
                _ => None,
            })
            .collect();
        let (tx, rx) = std::sync::mpsc::channel::<(String, Now)>();
        let tx = std::sync::Mutex::new(tx);
        let ear = Ear::new(move |k, l| {
            let n = now(l);
            let red = n.state.red();
            let _ = tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send((knife_id(k), n));
            if stop_at_red && red {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        std::thread::scope(|s| {
            // told on this thread: what the engine calls may not hold a reference of ours
            let (repo, src, workers) = (&self.repo, &self.source, self.workers);
            // the ear goes with the run: when it is over, so is the listening below
            let run = s.spawn(move || {
                run_knives_heard(repo, src, knives, true, workers, 0, Some(&ear)).map(|_| ())
            });
            for (id, n) in rx {
                tell(&id, n);
            }
            run.join()
                .unwrap_or_else(|_| Err("the knife engine broke".into()))
        })
    }
}

fn now(l: &live::Live) -> Now {
    Now {
        state: match l.state {
            live::State::Base => State::Base,
            live::State::Run => State::Run,
            live::State::Bit => State::Bit,
            live::State::Miss => State::Miss,
            live::State::Wrong => State::Wrong,
            live::State::NoRun => State::NoRun,
        },
        why: l.why.map(str::to_owned),
        secs: l.secs,
        failed: l.failed.clone(),
        output: l.output.clone(),
        left_out: 0,
    }
}
