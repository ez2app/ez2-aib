//! How many files aibd may hold open at once (Mac and Linux).
//!
//! macOS starts a launchd job with a soft limit of 256. A running seat holds its pipes and logs,
//! every open page a connection, every database its files; past the limit aibd takes no new
//! connection and starts no seat, while what runs goes on. At its start aibd raises its own soft
//! limit, inside the hard limit it was given; it never lowers one and never asks for more.
//!
//! What aibd starts (each AI's program, git, ssh) inherits the raised soft limit, on purpose:
//! - `aib_sys::stdio_only` marks every descriptor of the child up to the soft limit to close; with
//!   the limit put back to 256 first, one above 256 would not be marked.
//! - 10,240 is small enough for a program that walks its whole table at its start, and one that
//!   wants less sets it itself.
//!
//! Windows has no such limit for the handles aibd uses; nothing is done there.

/// What aibd asks for: macOS's own `OPEN_MAX`, the most its `setrlimit` takes when the hard
/// limit reads "no limit".
pub const WANTED: u64 = 10_240;

/// The soft limit to set from these two: `None` when it is high enough or cannot go up.
pub fn target(soft: u64, hard: u64) -> Option<u64> {
    let to = WANTED.min(hard);
    (to > soft).then_some(to)
}

/// Raises this process's soft limit to [`target`]: the soft limit as it is afterwards, or why it
/// could not be read or set.
#[cfg(unix)]
pub fn raise() -> Result<u64, String> {
    use nix::sys::resource::{getrlimit, setrlimit, Resource};
    let (soft, hard) = getrlimit(Resource::RLIMIT_NOFILE).map_err(|e| format!("read: {e}"))?;
    let Some(to) = target(soft, hard) else {
        return Ok(soft);
    };
    setrlimit(Resource::RLIMIT_NOFILE, to, hard).map_err(|e| format!("set {soft} to {to}: {e}"))?;
    Ok(to)
}

/// At the server's start. A limit that stays low is said in the log; aibd starts all the same.
pub fn at_start() {
    #[cfg(unix)]
    match raise() {
        Ok(n) if n < WANTED => tracing::warn!(
            soft = n,
            wanted = WANTED,
            "open files: the hard limit is lower"
        ),
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "open files: the limit was not raised"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down() {
        assert_eq!(target(256, u64::MAX), Some(WANTED), "a Mac's launchd job");
        assert_eq!(target(1024, 4096), Some(4096), "the hard limit is kept");
        assert_eq!(target(256, 256), None, "nothing to raise it to");
        assert_eq!(target(20_000, u64::MAX), None, "never lowered");
    }
}
