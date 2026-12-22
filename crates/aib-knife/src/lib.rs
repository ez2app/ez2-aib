//! aib-knife — knife tests in Rust (replaces the 1.x `scripts/knife.py`, #525; RULES §9).
//!
//! A knife breaks one line on purpose, runs a test command, and restores the file. It
//! proves a test *bites*: the named test must go red for that change. Every knife ends in
//! exactly one [`outcome::Outcome`]; only `Bit` is good.
//!
//! This first part is pure (no files, no processes), so it is tested on every OS:
//! - [`spec`]: read and check a knife spec (JSON, same fields as knife.py);
//! - [`names`]: failed / passed test names from cargo, unittest and pytest output, and the
//!   name match rule;
//! - [`anchor`]: the anchor must occur exactly once; apply and check the restore;
//! - [`outcome`]: the verdict for one knife, the noop verdict, and the exit code;
//! - [`room`]: is there disk for the next knife or test group, and did it fill meanwhile;
//! - [`needs`]: the tests that need something a machine may not have.
//!
//! Running commands comes next, through aibd's `platform::session` (a63ab 11-09 2.2 ruling
//! A): aib-knife never calls OS process APIs itself (ADR 0004).
//!
//! Known limit, stated on purpose: aib-knife trusts the command's output. A program that
//! prints `test x ... FAILED` and exits 1 can fake a `Bit`. Knives measure whether tests
//! bite; they do not defend against a hostile test (Codex review, design §7.3).

pub mod anchor;
pub mod count;
pub mod names;
pub mod needs;
pub mod outcome;
pub mod parity;
pub mod read_sh;
pub mod room;
pub mod runner;
pub mod spec;

/// A console program of one's own to send Ctrl-Break to, for `aib-xtask`'s test of a stop.
#[cfg(windows)]
pub use aib_sys::job;
/// Being asked to stop, for `aib-xtask`, which reaches aib-sys through this crate only
/// (`xtask/src/deps.rs`, `SYS_VIA`).
pub use aib_sys::stop;
/// One command with its whole tree, stopped when the caller says so, for `aib-xtask suite-run`.
pub use aib_sys::watched::{run_watched, Watched};
/// What `aib-xtask env-check` asks the system through this crate: the local time on Windows, a
/// process's priority on macOS, "run as administrator" on Windows.
pub use aib_sys::{localclock, prio, winrun::elevated};
