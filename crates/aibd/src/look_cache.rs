//! 建議 #8 (3e53b REVIEW-emptyfinger-08de5-3e53b-f3f406c0 N1): what aibd looks up on GitHub before
//! any window (the remote's head of a branch, a branch's open pull request) is looked up at most
//! once in [`SECS`] for one key. A page sending the same act again does not keep reaching GitHub
//! or the keychain.
//!
//! What a stale answer costs, in those 30 s: a head pushed meanwhile is asked for again (a window,
//! as before #8); a pull request closed meanwhile answers `pr_exists` until the look runs again.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// How long one look is kept.
pub const SECS: u64 = 30;

/// Looks kept by key, each with when it was made.
pub struct Looks<V> {
    kept: Mutex<HashMap<String, (u64, V)>>,
}

impl<V: Clone> Default for Looks<V> {
    fn default() -> Self {
        Self {
            kept: Mutex::new(HashMap::new()),
        }
    }
}

impl<V: Clone> Looks<V> {
    /// The look for `key` made less than [`SECS`] before `now`, or `look()` (kept from `now`).
    pub fn get_or(&self, key: &str, now: u64, look: impl FnOnce() -> V) -> V {
        if let Ok(kept) = self.kept.lock() {
            if let Some((at, v)) = kept.get(key) {
                if *at <= now && now < at.saturating_add(SECS) {
                    return v.clone();
                }
            }
        }
        let v = look();
        if let Ok(mut kept) = self.kept.lock() {
            kept.retain(|_, (at, _)| *at <= now && now < at.saturating_add(SECS));
            kept.insert(key.to_owned(), (now, v.clone()));
        }
        v
    }
}

/// Seconds since the epoch, for [`Looks::get_or`].
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// N1: one key is looked up once in 30 s; another key, or 30 s later, looks again.
    #[test]
    fn one_look_in_thirty_seconds() {
        let looks: Looks<Option<u64>> = Looks::default();
        let n = Cell::new(0);
        let look = || {
            n.set(n.get() + 1);
            Some(7)
        };
        assert_eq!(looks.get_or("a/b", 100, look), Some(7));
        assert_eq!(looks.get_or("a/b", 129, look), Some(7));
        assert_eq!(n.get(), 1, "reason: looked_again_within_30s");
        looks.get_or("a/c", 129, look);
        assert_eq!(n.get(), 2, "reason: another_key_not_looked");
        looks.get_or("a/b", 130, look);
        assert_eq!(n.get(), 3, "reason: kept_past_30s");
        looks.get_or("a/b", 99, look);
        assert_eq!(n.get(), 4, "reason: kept_for_an_earlier_clock");
    }
}
