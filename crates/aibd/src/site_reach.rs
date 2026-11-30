// SPDX-License-Identifier: Apache-2.0
//! "Does aibd get into the registered test container?" (IFACE-site-first-6770f-1128 r3 / r4;
//! ebab8 11-29 10:25, 3e53b PRE-READ-site-first-r3-reach-after-register 0/0/3/4, f163c 10:25).
//!
//! Registering a site's container connects to nothing (`site_register`): on 11-29 the first
//! time anything went through the jump user into the container was a signed sheet, hours after
//! the registration. So, without making it a step for the person:
//!
//! - right after a registration is written, aibd itself checks once that it gets in: through
//!   the row's jump user to the container, one fixed command that does nothing, the two host
//!   keys held to the pinned ones (the same ssh file `host_jump` writes for a `host_exec`);
//! - before the owner is asked about a host seat, aibd checks again, now: what was kept is a
//!   hint an AI of this account can write, never a reason to go on.
//!
//! This file is the part that connects to nothing: what an ssh that ended means ([`code_of`]),
//! what of it leaves the paired built-in page ([`outward`]), what may go on ([`opens`],
//! [`may_try_again`]) and when a check is run at all ([`Turns`]: one a row at a time, an answer
//! of the last [`REUSE_SECS`] used again, so that aibd's partner key is nobody's door knocker,
//! 3e53b L2).

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// How long an answer for the same row is used again instead of connecting (3e53b L2).
pub const REUSE_SECS: u64 = 30;
/// The longest one check may take, seconds (as `host_reach::WAIT_S`).
pub const WAIT_S: u64 = 20;
/// How long after its start a check is still taken to be running. One that never said it ended
/// (the task that ran it panicked, was dropped, returned early) would hold its row for good
/// (3e53b L1 on 01f3db9d7d): past this it is taken as gone.
pub const HELD_SECS: u64 = WAIT_S + 10;

/// What one check found. Closed: the page has its own words for each, ssh's never reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The command that does nothing ran in the container.
    Ok,
    /// The jump user on the hosting machine did not take aibd's key.
    HopRefused,
    /// The container did not take it.
    TargetRefused,
    /// A host key is not the pinned one: the machine is not the one that was registered.
    HostkeyMismatch,
    /// Nothing answered in time, or there is no way there.
    Unreachable,
    /// aibd's partner key is not there as its own file of mode 600 (its content is never read).
    NoKey,
    /// Anything else: kept as a length and a hash only.
    Other,
}

impl Code {
    /// The word kept and given to the paired built-in page.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Ok => "ok",
            Code::HopRefused => "hop_refused",
            Code::TargetRefused => "target_refused",
            Code::HostkeyMismatch => "hostkey_mismatch",
            Code::Unreachable => "unreachable",
            Code::NoKey => "no_key",
            Code::Other => "other",
        }
    }

    /// The code a kept word stands for; a word this version does not know is `Other`.
    pub fn of(word: &str) -> Code {
        match word {
            "ok" => Code::Ok,
            "hop_refused" => Code::HopRefused,
            "target_refused" => Code::TargetRefused,
            "hostkey_mismatch" => Code::HostkeyMismatch,
            "unreachable" => Code::Unreachable,
            "no_key" => Code::NoKey,
            _ => Code::Other,
        }
    }
}

/// What ssh said when a host key was not the one in the file it was given. Looked for first: a
/// key that is not the pinned one is never read as "could not connect" (3e53b L3).
const KEY_WORDS: [&str; 3] = [
    "Host key verification failed",
    "REMOTE HOST IDENTIFICATION HAS CHANGED",
    "host key is known for",
];
/// What ssh said when there was no way to the machine.
const NO_WAY_WORDS: [&str; 7] = [
    "Connection timed out",
    "Operation timed out",
    "Connection refused",
    "No route to host",
    "Network is unreachable",
    "Could not resolve hostname",
    "Connection timed out during banner exchange",
];

/// What an ssh that ended means. `status` is its exit status (`None`: ended by a signal),
/// `timed_out` that aibd ended it at [`WAIT_S`]; `err` what it wrote to stderr, read here and
/// nowhere else. `hop_user` and `target_user` are the two users of the row.
///
/// A refusal names its user (`<user>@<address>: Permission denied (publickey).`), which tells
/// the jump from the container; when the two users are the same word, or the line names
/// neither, it is `Other`: nothing is guessed.
pub fn code_of(
    status: Option<i32>,
    timed_out: bool,
    err: &str,
    hop_user: &str,
    target_user: &str,
) -> Code {
    if KEY_WORDS.iter().any(|w| err.contains(w)) {
        return Code::HostkeyMismatch;
    }
    if timed_out {
        return Code::Unreachable;
    }
    if status == Some(0) {
        return Code::Ok;
    }
    let refused: Vec<&str> = err
        .lines()
        .filter(|l| l.contains("Permission denied"))
        .filter_map(|l| l.split('@').next())
        .map(str::trim)
        .collect();
    if let Some(user) = refused.first() {
        return match (*user == hop_user, *user == target_user) {
            (true, false) => Code::HopRefused,
            (false, true) => Code::TargetRefused,
            _ => Code::Other,
        };
    }
    if NO_WAY_WORDS.iter().any(|w| err.contains(w)) {
        return Code::Unreachable;
    }
    Code::Other
}

/// What leaves the paired built-in page (3e53b (c)): a seat's token, a page of the user's own
/// folder and a pairing that was carried get one of three words, never which side refused.
pub fn outward(code: Option<Code>) -> &'static str {
    match code {
        None => "unchecked",
        Some(Code::Ok) => "ok",
        Some(_) => "not_ok",
    }
}

/// A host seat may be asked for only when the check of this moment got in.
pub fn opens(code: Code) -> bool {
    code == Code::Ok
}

/// Whether the page may offer to check again. Never after a host key that is not the pinned
/// one (3e53b L3): that machine is registered again, with the owner's fingerprint, or not used.
pub fn may_try_again(code: Code) -> bool {
    !matches!(code, Code::Ok | Code::HostkeyMismatch)
}

/// What a kept answer was checked against: the row's address, port, user, host key, jump user
/// and the jump's own address, port and host key. A row changed in any of them is not checked
/// yet (as `host_reach::pin`, f163c L1 there).
pub fn pin(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_be_bytes());
        h.update(p.as_bytes());
    }
    h.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What is shown for a row: its kept answer when it was checked against the row as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// A check is running now.
    Checking,
    /// Never checked, or checked against a row that was another one.
    Unchecked,
    /// The last check, and when (seconds).
    Last(Code, u64),
}

/// `kept` = the kept pin, code and time; `pin_now` the row's pin as it is.
pub fn shown(kept: Option<(&str, Code, u64)>, pin_now: &str, running: bool) -> Shown {
    if running {
        return Shown::Checking;
    }
    match kept {
        Some((p, code, at)) if p == pin_now => Shown::Last(code, at),
        _ => Shown::Unchecked,
    }
}

/// What to do when a check of a row is wanted. A caller that gets `Busy` waits for that check's
/// answer or says "being checked": `Busy` is never taken as "got in".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Connect; [`Turns::ended`] must be called with what it found.
    Run,
    /// An answer of the last [`REUSE_SECS`] for the same row: use it, do not connect.
    Reuse(Code),
    /// A check of this row is running: do not start another.
    Busy,
}

/// Who may connect when (3e53b L2). In memory only: an aibd that was ended while a check ran
/// starts with nothing running and nothing to use again.
#[derive(Debug, Default)]
pub struct Turns {
    /// The rows a check runs for, and when each started.
    running: BTreeMap<String, u64>,
    last: BTreeMap<String, (String, Code, u64)>,
}

impl Turns {
    /// A check of row `id` (its pin `pin_now`) is wanted at `now` (seconds).
    pub fn ask(&mut self, id: &str, pin_now: &str, now: u64) -> Turn {
        if let Some(since) = self.running.get(id) {
            // a clock set back keeps it held; only time that really passed lets go
            if now < *since || now - *since <= HELD_SECS {
                return Turn::Busy;
            }
        }
        if let Some((p, code, at)) = self.last.get(id) {
            // an answer from the future (the clock was set back) is not used again
            if p == pin_now && now >= *at && now - *at < REUSE_SECS {
                return Turn::Reuse(*code);
            }
        }
        self.running.insert(id.to_owned(), now);
        Turn::Run
    }

    /// The check [`Turns::ask`] said to run has ended.
    pub fn ended(&mut self, id: &str, pin_then: &str, code: Code, now: u64) {
        self.running.remove(id);
        self.last
            .insert(id.to_owned(), (pin_then.to_owned(), code, now));
    }

    /// Whether a check of this row is taken to run at `now`.
    pub fn running(&self, id: &str, now: u64) -> bool {
        self.running
            .get(id)
            .is_some_and(|since| now < *since || now - *since <= HELD_SECS)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    /// The lines are what OpenSSH printed on the test host on 11-29 (the refusals) and what it prints
    /// for the other cases; the users are the row's.
    #[test]
    fn an_ssh_that_ended_is_one_of_seven_and_a_wrong_host_key_is_never_unreachable() {
        let c =
            |status, timed_out, err: &str| code_of(status, timed_out, err, "aibhop", "aibpartner");
        assert_eq!(c(Some(0), false, ""), Code::Ok);
        assert_eq!(
            c(Some(255), false, "aibhop@100.64.0.1: Permission denied (publickey).\nConnection closed by UNKNOWN port 65535\n"),
            Code::HopRefused
        );
        assert_eq!(
            c(
                Some(255),
                false,
                "aibpartner@10.77.0.18: Permission denied (publickey).\n"
            ),
            Code::TargetRefused
        );
        assert_eq!(
            c(
                Some(255),
                false,
                "ssh: connect to host 100.64.0.1 port 22: Operation timed out\n"
            ),
            Code::Unreachable
        );
        assert_eq!(
            c(
                Some(255),
                false,
                "ssh: connect to host 10.77.0.18 port 22: Connection refused\n"
            ),
            Code::Unreachable
        );
        assert_eq!(c(None, true, ""), Code::Unreachable);
        assert_eq!(
            c(Some(1), false, "something nobody has seen\n"),
            Code::Other
        );
        assert_eq!(c(None, false, ""), Code::Other);
        // a host key that is not the pinned one, however the run ended
        for (status, timed_out, err) in [
            (Some(255), false, "Host key verification failed.\n"),
            (Some(255), false, "@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@\n"),
            (Some(255), false, "No ED25519 host key is known for aib-target and you have requested strict checking.\nHost key verification failed.\n"),
            (None, true, "Host key verification failed.\nssh: connect to host x port 22: Connection timed out\n"),
            (Some(0), false, "Host key verification failed.\n"),
        ] {
            assert_eq!(c(status, timed_out, err), Code::HostkeyMismatch, "reason: wrong_key_read_as_something_else {err:?}");
        }
        // what the first real host_exec said on 11-29 (the ssh file's path was cut at a blank and
        // the jump's ssh never started): not a refusal, not "no way there", not a wrong key
        assert_eq!(
            c(Some(255), false, "Can't open user config file /Users/someone/Library/Application: No such file or directory\r\nbanner exchange: Connection to UNKNOWN port 65535: Broken pipe\r\n"),
            Code::Other
        );
        // a refusal that does not tell which side: nothing is guessed
        assert_eq!(
            c(Some(255), false, "Permission denied (publickey).\n"),
            Code::Other
        );
        assert_eq!(
            code_of(
                Some(255),
                false,
                "same@x: Permission denied (publickey).\n",
                "same",
                "same"
            ),
            Code::Other
        );
        // every code keeps its word, and a word of another version is Other
        for code in [
            Code::Ok,
            Code::HopRefused,
            Code::TargetRefused,
            Code::HostkeyMismatch,
            Code::Unreachable,
            Code::NoKey,
            Code::Other,
        ] {
            assert_eq!(Code::of(code.as_str()), code);
        }
        assert_eq!(Code::of("reached"), Code::Other);
    }

    #[test]
    fn only_three_words_leave_the_paired_page_and_only_ok_opens() {
        assert_eq!(outward(None), "unchecked");
        assert_eq!(outward(Some(Code::Ok)), "ok");
        for code in [
            Code::HopRefused,
            Code::TargetRefused,
            Code::HostkeyMismatch,
            Code::Unreachable,
            Code::NoKey,
            Code::Other,
        ] {
            assert_eq!(
                outward(Some(code)),
                "not_ok",
                "reason: a_side_told_outside {code:?}"
            );
            assert!(!opens(code), "reason: opened_without_getting_in {code:?}");
        }
        assert!(opens(Code::Ok));
        // a wrong host key is not something to try again (3e53b L3); the rest may be
        assert!(
            !may_try_again(Code::HostkeyMismatch),
            "reason: retry_after_a_wrong_host_key"
        );
        assert!(!may_try_again(Code::Ok));
        for code in [
            Code::HopRefused,
            Code::TargetRefused,
            Code::Unreachable,
            Code::NoKey,
            Code::Other,
        ] {
            assert!(may_try_again(code));
        }
    }

    #[test]
    fn a_kept_answer_counts_only_for_the_row_as_it_is_now() {
        let a = pin(&[
            "10.77.0.18",
            "22",
            "aibpartner",
            "ssh-ed25519 AAAA1",
            "aibhop",
            "100.64.0.1",
            "22",
            "ssh-ed25519 AAAA2",
        ]);
        let other_key = pin(&[
            "10.77.0.18",
            "22",
            "aibpartner",
            "ssh-ed25519 AAAA9",
            "aibhop",
            "100.64.0.1",
            "22",
            "ssh-ed25519 AAAA2",
        ]);
        assert_eq!(a.len(), 16);
        assert_ne!(a, other_key);
        // the parts are told apart: moving a character from one to the next is another pin
        assert_ne!(pin(&["ab", "c"]), pin(&["a", "bc"]));
        assert_eq!(
            shown(Some((&a, Code::Ok, 100)), &a, false),
            Shown::Last(Code::Ok, 100)
        );
        assert_eq!(
            shown(Some((&a, Code::Ok, 100)), &other_key, false),
            Shown::Unchecked,
            "reason: kept_ok_for_another_machine"
        );
        assert_eq!(shown(None, &a, false), Shown::Unchecked);
        assert_eq!(shown(Some((&a, Code::Ok, 100)), &a, true), Shown::Checking);
    }

    #[test]
    fn one_check_a_row_at_a_time_and_a_fresh_answer_is_used_again() {
        let mut t = Turns::default();
        assert_eq!(t.ask("h_1", "p", 1000), Turn::Run);
        assert!(t.running("h_1", 1000));
        assert_eq!(
            t.ask("h_1", "p", 1001),
            Turn::Busy,
            "reason: two_checks_of_one_row"
        );
        // another row is its own
        assert_eq!(t.ask("h_2", "q", 1001), Turn::Run);
        t.ended("h_1", "p", Code::HopRefused, 1005);
        assert!(!t.running("h_1", 1005));
        assert_eq!(t.ask("h_1", "p", 1006), Turn::Reuse(Code::HopRefused));
        assert_eq!(
            t.ask("h_1", "p", 1005 + REUSE_SECS - 1),
            Turn::Reuse(Code::HopRefused)
        );
        // a row that was changed is checked, not answered from before
        assert_eq!(
            t.ask("h_1", "p2", 1006),
            Turn::Run,
            "reason: old_answer_for_a_changed_row"
        );
        t.ended("h_1", "p2", Code::Ok, 1007);
        // after the time, it connects again; the clock set back does not make an answer fresh
        assert_eq!(
            t.ask("h_1", "p2", 1007 + REUSE_SECS),
            Turn::Run,
            "reason: answer_used_past_its_time"
        );
        t.ended("h_1", "p2", Code::Ok, 2000);
        assert_eq!(
            t.ask("h_1", "p2", 1990),
            Turn::Run,
            "reason: answer_from_the_future_used"
        );
        // 3e53b L1: a check that never says it ended does not hold its row for good
        let mut t = Turns::default();
        assert_eq!(t.ask("h_9", "p", 5000), Turn::Run);
        assert_eq!(t.ask("h_9", "p", 5000 + HELD_SECS), Turn::Busy);
        assert!(t.running("h_9", 5000 + HELD_SECS));
        assert!(!t.running("h_9", 5000 + HELD_SECS + 1));
        assert_eq!(
            t.ask("h_9", "p", 5000 + HELD_SECS + 1),
            Turn::Run,
            "reason: a_lost_check_holds_its_row_for_good"
        );
        // the one that took over holds it from its own start; the clock set back lets nothing go
        assert_eq!(t.ask("h_9", "p", 5000 + HELD_SECS + 2), Turn::Busy);
        assert_eq!(
            t.ask("h_9", "p", 10),
            Turn::Busy,
            "reason: clock_set_back_let_go"
        );
        // a lost check left no answer: nothing is used again, and Busy is not a code that opens
        t.ended("h_9", "p", Code::Unreachable, 6000);
        assert_eq!(t.ask("h_9", "p", 6001), Turn::Reuse(Code::Unreachable));
    }
}
