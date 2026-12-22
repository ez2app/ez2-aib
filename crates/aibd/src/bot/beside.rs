//! Work beside the bot carriers' own thread: the API bots' letters. An API may take two minutes to
//! answer ([`super::transport_api`]); on the carriers' thread the mailbox and Dots would wait for
//! it. One run at a time, so an API seat's letters stay in order.

use std::sync::{Arc, Mutex};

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #![allow(clippy::disallowed_methods)] // ADR 0005 named exception: a test's bounded wait
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(20);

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
