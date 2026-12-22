//! Work beside the bot carriers' own thread: the API bots' letters. An API may take two minutes to
//! answer ([`super::transport_api`]); on the carriers' thread the mailbox and Dots would wait for
//! it. One run at a time, so an API seat's letters stay in order.

use std::sync::{Arc, Mutex};

use super::api_pass::Counts;
use super::caps::Via;
use crate::duet_mailbox::Rows;

#[derive(Debug, Default)]
struct Now {
    busy: bool,
    /// A line was posted while it was busy: the letters it read may not hold that line.
    again: bool,
}

/// The one run, and whether another is wanted when it ends.
#[derive(Debug, Default)]
pub struct Beside(Mutex<Now>);

impl Beside {
    fn now(&self) -> std::sync::MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `job` on a thread of its own, unless one still runs. `woken` while one runs: `wake`
    /// of that run is called when it ends. Whether `job` was started.
    pub fn run(
        self: &Arc<Self>,
        woken: bool,
        job: impl FnOnce() + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> bool {
        {
            let mut n = self.now();
            if n.busy {
                n.again |= woken;
                return false;
            }
            *n = Now {
                busy: true,
                again: false,
            };
        }
        // ended also when `job` panics, else no letter would go any more
        struct End<F: FnOnce()>(Arc<Beside>, Option<F>);
        impl<F: FnOnce()> Drop for End<F> {
            fn drop(&mut self) {
                let again = std::mem::take(&mut *self.0.now()).again;
                if let (true, Some(wake)) = (again, self.1.take()) {
                    wake();
                }
            }
        }
        let end = End(self.clone(), Some(wake));
        // a thread that cannot start drops the closure, and `end` with it
        std::thread::Builder::new()
            .name("aibd-bot-api".into())
            .spawn(move || {
                let _end = end;
                job();
            })
            .inspect_err(|e| tracing::warn!(error = %e, "bot api: no thread"))
            .is_ok()
    }
}

/// The carriers' tick up to the API bots (`duet_mailbox::start`): the held lines
/// ([`super::held`]) of every other seat tried here, and beside this thread the API seats' held
/// lines, then their letters (`api`, one pass). `(set, woken)`: whether an API bot is set up, and
/// whether a new line woke this tick. Whether the run beside was started.
pub fn turn<R: Rows + Send + Sync + 'static>(
    rows: &Arc<R>,
    beside: &Arc<Beside>,
    (set, woken): (bool, bool),
    now: impl Fn() -> i64 + Send + 'static,
    api: impl FnOnce(&R, i64) -> Counts + Send + 'static,
) -> bool {
    let is_api = |rows: &R, seat: &str| rows.via(seat) == Via::Api;
    let n = super::held::retry(rows.as_ref(), now(), &|s| !is_api(rows, s));
    if n > 0 {
        tracing::info!(posted = n, "bot held lines: posted");
    }
    // an API bot that is set up no longer may still have an answer held
    if !set && !rows.held().values().any(|l| is_api(rows, &l.seat)) {
        return false;
    }
    let rows = rows.clone();
    beside.run(
        woken,
        move || {
            let n = super::held::retry(rows.as_ref(), now(), &|s| is_api(&rows, s));
            let c = api(&rows, now());
            if n + c.answered + c.failed > 0 {
                let (answered, failed) = (c.answered, c.failed);
                tracing::info!(held = n, answered, failed, "bot api: pass");
            }
        },
        super::queue::kick,
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #![allow(clippy::disallowed_methods)] // ADR 0005 named exception: a test's bounded wait
    use super::*;
    use crate::bot::held::{Book, Line, Lines};
    use crate::duet_mailbox::{Said, Waiting};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(20);

    /// Two seats, a mailbox bot's and an API bot's, and on which thread each held line went in.
    #[derive(Default)]
    struct Two {
        held: Book,
        said: Mutex<Vec<(String, std::thread::ThreadId)>>,
    }

    impl Rows for Two {
        fn seats(&self) -> Vec<String> {
            vec!["seat_box".into(), "seat_api".into()]
        }
        fn via(&self, seat: &str) -> Via {
            if seat == "seat_api" {
                Via::Api
            } else {
                Via::GithubMailbox
            }
        }
        fn waiting(&self, _: &str) -> Vec<Waiting> {
            Vec::new()
        }
        fn delivered(&self, _: &str) {}
        fn reply(&self, seat: &str, _: &str, _: Option<&str>, _: &str, _: &str) -> Said {
            let at = std::thread::current().id();
            self.said.lock().unwrap().push((seat.into(), at));
            Said::In
        }
        fn held(&self) -> Lines {
            self.held.all()
        }
        fn release(&self, id: &str) {
            self.held.release(id);
        }
    }

    fn held_for(seat: &str) -> Line {
        Line {
            seat: seat.into(),
            thread: "th".into(),
            post_id: Some("p".into()),
            text: "答案".into(),
            key: "k".into(),
            why: "已回".into(),
            answer: false,
            at: 0,
            n: 0,
        }
    }

    #[test]
    fn a_tick_tries_each_held_line_where_its_seats_letters_go() {
        let (rows, beside) = (Arc::new(Two::default()), Arc::new(Beside::default()));
        rows.held.hold("q_1", held_for("seat_box"));
        rows.held.hold("q_2", held_for("seat_api"));
        let (done, ended) = channel::<Vec<String>>();
        // no API bot is set up any more: its held answer still goes in
        let ran = turn(
            &rows,
            &beside,
            (false, false),
            || 1,
            move |r: &Two, _| {
                let said = r.said.lock().unwrap();
                done.send(said.iter().map(|(s, _)| s.clone()).collect())
                    .unwrap();
                Counts::default()
            },
        );
        assert!(ran, "reason: api_answer_held_for_ever");
        assert_eq!(
            ended.recv_timeout(LONG).unwrap(),
            ["seat_box", "seat_api"],
            "reason: held_lines_not_tried_first"
        );
        let me = std::thread::current().id();
        let said = rows.said.lock().unwrap().clone();
        assert!(
            said[0].1 == me && said[1].1 != me,
            "reason: api_line_on_the_carriers_thread"
        );
        assert!(rows.held.all().is_empty());
        // nothing set and nothing held: nothing beside; set: a pass each tick
        let idle = Arc::new(Beside::default());
        let api = |_: &Two, _| Counts::default();
        assert!(!turn(&rows, &idle, (false, true), || 1, api));
        assert!(turn(&rows, &idle, (true, false), || 1, api));
    }

    #[test]
    fn a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after() {
        let b = Arc::new(Beside::default());
        let (go, wait) = channel::<()>();
        let (woke, woken) = channel::<&str>();
        let w = woke.clone();
        assert!(b.run(
            false,
            move || wait.recv_timeout(LONG).unwrap(),
            move || w.send("after").unwrap()
        ));
        // this thread is free while the job waits; no second one beside it
        assert!(!b.run(false, || panic!("two at once"), || ()));
        assert!(!b.run(true, || panic!("two at once"), || ()));
        assert!(
            woken.try_recv().is_err(),
            "reason: looked_again_before_the_end"
        );
        go.send(()).unwrap();
        assert_eq!(
            woken.recv_timeout(LONG),
            Ok("after"),
            "reason: line_posted_meanwhile_waits_a_minute"
        );
        // nothing posted meanwhile: not looked at again, and the next run starts
        let (done, ended) = channel::<()>();
        assert!(b.run(
            true,
            move || done.send(()).unwrap(),
            move || woke.send("again").unwrap()
        ));
        ended.recv_timeout(LONG).unwrap();
        assert!(woken.recv_timeout(LONG).is_err(), "reason: looks_for_ever");
    }

    #[test]
    fn a_run_that_panics_ends_all_the_same() {
        let b = Arc::new(Beside::default());
        let (woke, woken) = channel::<()>();
        let (go, wait) = channel::<()>();
        assert!(b.run(
            false,
            move || {
                let _ = wait.recv_timeout(LONG);
                std::panic::resume_unwind(Box::new("test"));
            },
            move || woke.send(()).unwrap()
        ));
        assert!(!b.run(true, || (), || ()));
        go.send(()).unwrap();
        assert_eq!(
            woken.recv_timeout(LONG),
            Ok(()),
            "reason: stuck_after_a_panic"
        );
        assert!(b.run(false, || (), || ()));
    }
}
