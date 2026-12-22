//! `aib test` in Rust: what a project has to test, each one run or its last green used again.
//!
//! The rules come from the 1.x tool (`aib/tools/verify/`, `reuse_index.decide`) with the three
//! ways it called a red one green closed: a test that reads through `node:sqlite`, a new
//! `foo.js` that is loaded before `foo/index.js`, a new nearer `node_modules`. One sentence
//! holds everywhere: what cannot be told is run.
//!
//! [`decide()`] is the only place that says "use again". It gets the record and the tree as it
//! is now, and changes nothing. README.md has the events, the reasons and the exit codes.

#![forbid(unsafe_code)]

pub mod decide;
pub mod item;
pub mod ledger;
pub mod node;
pub mod print;
pub mod run;
pub mod trace;
mod whole;

pub use decide::{decide, Answer, Now};
pub use item::{Item, Runner};
pub use ledger::{Cells, Fail, History, Row, Seen};
pub use run::{Event, Level, Opts, Project, Round, State, Stop, Summary};

/// Why something could not be done at all. A test that does not pass is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The caller asked for something that is not there or not allowed.
    Usage(String),
    /// The ledger could not be read or written: nothing may be believed.
    Ledger(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(s) => write!(f, "{s}"),
            Self::Ledger(s) => write!(f, "ledger: {s}"),
        }
    }
}

impl std::error::Error for Error {}
