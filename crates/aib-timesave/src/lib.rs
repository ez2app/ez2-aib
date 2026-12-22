//! The base of the time-saving plugins (DESIGN-four-plugins-alone-together-1222-r2 and its delta
//! r3; DESIGN-per-knife-live-resume-1222-r3; DESIGN-five-for-users-1222-r3 §5).
//!
//! The base does the work; the four plugins only give opinions:
//! - [`detect`]: what the project is and how its own files say it is checked;
//! - [`item`]: the list, which is the base's alone, and the state of each item;
//! - [`ask`]: one question to each plugin that is installed and on, inside a time and a size
//!   limit, and what of its answer is taken;
//! - [`round`]: order, run, write down, show;
//! - [`ledger`]: one file per round, one row per change;
//! - [`engines`]: the project's own commands, and the knife engine;
//! - [`decide()`](decide::decide): did a command pass? The one place that says so;
//! - [`said`]: what the output of a test tool says of how many ran;
//! - [`saved`]: what each plugin would save and what it costs, only written down;
//! - [`shell`]: whether a script's line can end well though a part of it did not.
//!
//! With no plugin at all everything still works and everything runs. **In this version no plugin
//! makes anything run less**: what ② and ③ say is written down and compared with what happened.
//!
//! Idle it costs nothing: it is a program that ends; nothing stays behind, nothing polls.

pub mod ask;
pub mod decide;
pub mod detect;
pub mod engines;
pub mod item;
pub mod ledger;
pub mod pack;
pub mod round;
pub mod said;
pub mod saved;
pub mod shell;
pub mod tree;
pub mod words;
pub mod wrong;

/// Knives and where they are cut from are part of what this crate takes.
pub use aib_knife;

use std::path::{Path, PathBuf};

/// `<AIB home>`, as the plugin area finds it.
pub fn aib_home() -> Option<PathBuf> {
    aib_plugin::home(
        std::env::var("EZ2_AIB_HOME").ok().as_deref(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .as_deref(),
    )
}

/// The folder of ours for the project at `root`: outside the project, so it is never committed
/// and never counts as a change of it.
pub fn project_dir(aib_home: &Path, root: &Path) -> std::io::Result<PathBuf> {
    let real = root.canonicalize()?;
    let key = tree::hash_parts([real.as_os_str().as_encoded_bytes()]);
    Ok(aib_home.join("state").join("aib-timesave").join(&key[..16]))
}
