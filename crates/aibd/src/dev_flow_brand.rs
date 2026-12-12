//! FLOW 2.4.5 B (做法 r12a §0, r12b E): which brands can write and which can review a task on this
//! machine now, and why another cannot. Every brand is listed; one that cannot is not chosen.
//!
//! - **Writes**: a seat that changes files (`pipe_modes` has `work`), in a copy of its own off
//!   another's folder (`seats::works_off_another`, what the open refuses by).
//! - **Reviews**: a seat that works the flow with its token (`flow_mode_may`) without the
//!   fingerprint of a dgrs one: `work` again. It needs no copy (`do=diff`).
//! - Both: its program is listed and there (`workspace::brand_ready`), and the version it says is
//!   one a seat of it starts at (`session_policy_swap::says_measured`, the seat gate's). A version
//!   that could not be read is no no: the open asks again and says it.

use crate::config::SessionPolicy;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// It opens only read-only seats here (the page: 這個品牌在這台只能開只讀的 AI).
pub const READ_ONLY_HERE: &str = "read_only_here";
/// A seat of it writes in its own folder only: it cannot take a copy off another's.
pub const NO_COPY: &str = "no_copy_off_another";
/// Its program is not on this machine, or AIB has not been told of it.
pub const NOT_HERE: &str = "not_here";
/// Its program is here at a version AIB does not start.
pub const VERSION: &str = "version_not_usable";

/// What this machine has of a brand: none, all that is needed; else [`NOT_HERE`] or [`VERSION`].
pub type Has = Option<&'static str>;

/// Why `brand` cannot write a task here; none: it can.
pub fn no_write(brand: &str, has: Has) -> Option<&'static str> {
    if !works(brand) {
        return Some(READ_ONLY_HERE);
    }
    if !crate::seats::works_off_another(brand) {
        return Some(NO_COPY);
    }
    has
}

/// Why `brand` cannot review a task here; none: it can.
pub fn no_review(brand: &str, has: Has) -> Option<&'static str> {
    (!works(brand)).then_some(READ_ONLY_HERE).or(has)
}

/// Whether a seat of `brand` that works the flow opens here with no fingerprint.
fn works(brand: &str) -> bool {
    let mode = "work";
    aib_seatopen::pipe_modes(brand).contains(&mode)
        && crate::dev_flow_read::flow_mode_may(Some(mode))
}

/// [`Has`] of `brand` now. Off the async threads: it may run the program's `--version`.
pub fn has_now(brand: &str, policy: &SessionPolicy) -> Has {
    has(brand, policy, &|real| said(real, Instant::now()))
}

fn has(brand: &str, policy: &SessionPolicy, says: &dyn Fn(&Path) -> String) -> Has {
    if crate::workspace::brand_ready(brand, policy).is_err() {
        return Some(NOT_HERE);
    }
    // a brand with no rule of its version, or one that cannot work here at all, is not asked
    crate::session_policy_swap::says_measured(brand, "").filter(|_| works(brand))?;
    let listed = policy.programs.iter().find(|p| p.name == brand)?;
    let real = std::fs::canonicalize(&listed.path).ok()?;
    let printed = says(&real);
    if printed.trim().is_empty() {
        return None;
    }
    let measured = crate::session_policy_swap::says_measured(brand, &printed)?;
    (!measured).then_some(VERSION)
}

/// How long what a program said of its version is kept.
const KEPT: Duration = Duration::from_secs(60);

static SAID: Mutex<Vec<(PathBuf, Instant, String)>> = Mutex::new(Vec::new());

/// What `real --version` prints, asked once in [`KEPT`]; one not read is not kept.
fn said(real: &Path, now: Instant) -> String {
    let fresh = |at: &Instant| now.saturating_duration_since(*at) < KEPT;
    {
        let mut kept = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(_, at, _)| fresh(at));
        if let Some((_, _, s)) = kept.iter().find(|(p, _, _)| p == real) {
            return s.clone();
        }
    }
    let printed = crate::session_policy_swap::version_printed(real);
    if !printed.trim().is_empty() {
        let mut kept = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push((real.to_path_buf(), now, printed.clone()));
    }
    printed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, path: PathBuf) -> SessionPolicy {
        let one = crate::allowlist::Program {
            name: name.to_owned(),
            path,
            signer: None,
        };
        SessionPolicy {
            programs: vec![one],
            ..SessionPolicy::default()
        }
    }

    // BRD1 (r12b E) not listed, not there, there at another version, there; a version not read
    // is left to the open to say
    #[test]
    fn what_this_machine_has_of_a_brand_is_said() {
        let d = tempfile::tempdir().expect("tempdir");
        let file = d.path().join("program");
        let says = |v: &'static str| move |_: &Path| v.to_owned();
        let ok = says("codex-cli 0.167.0");
        let none = SessionPolicy::default();
        assert_eq!(has("claude", &none, &ok), Some(NOT_HERE));
        let claude = listed("claude", file.clone());
        assert_eq!(has("claude", &claude, &ok), Some(NOT_HERE));
        std::fs::write(&file, b"").expect("write");
        assert_eq!(has("claude", &claude, &says("")), None);
        // codex is asked where a seat of it can work (macOS)
        let codex = listed("codex", file);
        let other = has("codex", &codex, &says("codex-cli 0.168.1"));
        let want = works("codex").then_some(VERSION);
        assert_eq!(other, want, "reason: another_version_taken");
        assert_eq!(has("codex", &codex, &ok), None);
        let unread = has("codex", &codex, &says(""));
        assert_eq!(unread, None, "reason: unread_is_a_no");
    }

    // BRD2 (r12a §0) who may do what: claude both; codex reviews where it works and writes
    // nowhere yet; the others neither. What this machine lacks is said last
    #[test]
    fn who_writes_and_who_reviews() {
        assert_eq!(no_write("claude", None), None);
        assert_eq!(no_review("claude", None), None);
        assert_eq!(no_write("claude", Some(NOT_HERE)), Some(NOT_HERE));
        assert_eq!(no_review("claude", Some(VERSION)), Some(VERSION));
        if works("codex") {
            let no = no_write("codex", None);
            assert_eq!(no, Some(NO_COPY), "reason: codex_takes_a_copy");
            assert_eq!(no_review("codex", None), None);
        } else {
            assert_eq!(no_write("codex", None), Some(READ_ONLY_HERE));
            assert_eq!(no_review("codex", None), Some(READ_ONLY_HERE));
        }
        for b in ["grok", "copilot", "agy"] {
            assert_eq!(no_write(b, None), Some(READ_ONLY_HERE));
            let no = no_review(b, None);
            assert_eq!(no, Some(READ_ONLY_HERE), "reason: a_safe_seat_reviews");
        }
    }
}
