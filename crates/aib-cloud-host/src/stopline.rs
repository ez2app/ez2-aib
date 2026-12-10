// SPDX-License-Identifier: Apache-2.0
//! `stop …` on the host, root only (DESIGN-stop-computer-member r3 §3, §5a, §7):
//!
//! - `stop ssh-key <tenant> <SHA256:…> --ref <word>`: one customer's SSH key, for a support sheet.
//!   `<word>` (the sheet's, 1 to 64 of `a-z`, `0-9`, `-`) goes on the stopped list with it;
//! - `stop resume`: what is not ended yet, for the timer. Prints nothing when there is nothing to do.
//!
//! What it did is one JSON line on stdout, whatever the exit code: 0 done, 7 shut out and still to be
//! cleaned up, 8 may still get in, the heaviest of them. A refusal is a word on stderr: 2 nothing of
//! that kind, or words that are not the command's; 3 something it needs could not be read. Computers
//! and members come with the card files. Linux host only; nothing here is for Windows.

use crate::opstore::LockPaths;
use crate::sshkeycmd::{key_of, Said};
use crate::sshkeyopen::Book;
use crate::stopcmd::{resume, stop_keys, At, Ended, StopHost};
use crate::stoplist::{why_ok, Kind};
use serde_json::{json, Value};

/// The timer's service, word for word. 7 is no failure: the timer does the rest.
pub const RESUME_SERVICE: &str = "\
# Ez2: ends the stops of keys that are not ended yet. Generated; do not edit by hand.
[Unit]
Description=Ez2 stopped keys, what is left to do

[Service]
Type=oneshot
SuccessExitStatus=7
ExecStart=/usr/local/sbin/aib-cloud-host stop resume
";

/// The timer, word for word: every minute on the minute, and so after a boot too.
pub const RESUME_TIMER: &str = "\
# Ez2 stopped keys, every minute. Generated; do not edit by hand.
[Unit]
Description=Ez2 stopped keys, every minute

[Timer]
OnCalendar=*-*-* *:*:00 UTC
AccuracySec=1s
RandomizedDelaySec=0
Unit=ez2-stop-resume.service

[Install]
WantedBy=timers.target
";

/// The unit name the two texts above are installed as (`<name>.service`, `<name>.timer`).
pub const RESUME_UNIT: &str = "ez2-stop-resume";

/// What was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Key {
        tenant: String,
        fp: String,
        why: String,
    },
    Resume,
}

fn parse(args: &[String]) -> Result<Asked, &'static str> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["resume"] => Ok(Asked::Resume),
        ["ssh-key", tenant, fp, "--ref", why] => {
            if !Kind::SshKey.takes(&format!("{tenant}/{fp}")) {
                return Err("key_shape");
            }
            if !why_ok(why) {
                return Err("ref_shape");
            }
            Ok(Asked::Key {
                tenant: tenant.to_owned(),
                fp: fp.to_owned(),
                why: why.to_owned(),
            })
        }
        _ => Err("usage: stop ssh-key <tenant> <SHA256:...> --ref <word> | stop resume"),
    }
}

/// The command on the host.
pub fn cmd(args: &[String]) -> u8 {
    let said = match (LockPaths::host(), crate::opstore::random4()) {
        (Ok(lock), Ok(r)) => {
            let op = crate::opstore::op_id(crate::probe::unix_now(), r);
            let at = At {
                lock: &lock,
                op: &op,
                pid: std::process::id(),
            };
            run(args, &mut crate::sshkeyhost::RealHost::host(), &at)
        }
        (Err(_), _) => refused(3, "unread:host_lock"),
        (_, Err(_)) => refused(3, "unread:random"),
    };
    // whoever asked may be gone: the exit code still says how it ended
    use std::io::Write as _;
    if !said.out.is_empty() {
        let _ = writeln!(std::io::stdout(), "{}", said.out);
    }
    if !said.err.is_empty() {
        let _ = writeln!(std::io::stderr(), "{}", said.err);
    }
    said.rc
}

fn refused(rc: u8, word: &str) -> Said {
    Said {
        rc,
        out: String::new(),
        err: word.to_owned(),
    }
}

/// The command with a host and a lock of the caller's.
pub fn run(args: &[String], host: &mut dyn StopHost, at: &At) -> Said {
    let ended = match parse(args) {
        Err(w) => return refused(2, &format!("refused:{w}")),
        Ok(Asked::Resume) => match resume(host, at) {
            Ok(e) => e,
            Err(w) => return refused(3, &format!("unread:{w}")),
        },
        Ok(Asked::Key { tenant, fp, why }) => {
            if nowhere(host, at, &tenant, &fp) {
                return refused(2, "refused:key_unknown");
            }
            stop_keys(host, at, &[(tenant, fp)], &why)
        }
    };
    if ended.is_empty() {
        return refused(0, "");
    }
    Said {
        rc: ended.iter().map(Ended::exit_code).max().unwrap_or(0),
        out: json!({ "keys": ended.iter().map(told).collect::<Vec<Value>>() }).to_string(),
        err: String::new(),
    }
}

/// Whether the tenant has no such key: not on the stopped list, not in the roster, in no add or
/// remove left unfinished and in no jump file of its sites. Only when all of it could be read: a key
/// that cannot be looked for is stopped.
pub(crate) fn nowhere(host: &dyn StopHost, at: &At, tenant: &str, fp: &str) -> bool {
    let unlisted = host.stopped().is_ok_and(|s| !s.ssh_key(tenant, fp));
    let not_in_roster = match host.roster_text(tenant) {
        Ok(None) => true,
        Ok(Some(t)) => {
            serde_json::from_str::<Value>(&t).is_ok_and(|roster| key_of(&roster, fp).is_none())
        }
        Err(_) => false,
    };
    let no_record = Book::beside(&at.lock.lock)
        .of_tenant(tenant)
        .is_ok_and(|open| open.iter().all(|o| o.as_ref().is_ok_and(|o| o.fp != fp)));
    let in_no_file = host.accounts().is_ok_and(|sites| {
        sites.iter().all(|s| {
            matches!(host.tenant_of(s), Ok(Some(t)) if t != tenant)
                || host
                    .keys_at(s)
                    .is_ok_and(|there| !there.iter().any(|k| k == fp))
        })
    });
    unlisted && not_in_roster && no_record && in_no_file
}

/// One key for the JSON: its last 8 letters are what a person compares.
fn told(e: &Ended) -> Value {
    let (tenant, fp) = &e.key;
    let state = match e.exit_code() {
        0 => "done",
        7 => "shut_out",
        _ => "may_get_in",
    };
    let open: Vec<Value> = e
        .open
        .iter()
        .map(|l| json!({ "site": l.site, "why": l.word }))
        .collect();
    json!({
        "tenant": tenant, "key_end": &fp[fp.len().saturating_sub(8)..], "state": state,
        "open": open, "cleaning": e.cleaning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn only_the_two_commands_are_read() {
        assert_eq!(parse(&words("resume")), Ok(Asked::Resume));
        let ok = parse(&words(&format!("ssh-key t1 {FP} --ref sheet-1")));
        assert!(matches!(ok, Ok(Asked::Key { .. })), "{ok:?}");
        for (line, word) in [
            (format!("ssh-key T/1 {FP} --ref sheet-1"), "key_shape"),
            (
                "ssh-key t1 SHA256:short --ref sheet-1".to_owned(),
                "key_shape",
            ),
            (format!("ssh-key t1 {FP} --ref Sheet_1"), "ref_shape"),
        ] {
            assert_eq!(parse(&words(&line)), Err(word), "{line}");
        }
        for line in ["", "resume now", "ssh-key t1", "computer c-1"] {
            let e = parse(&words(line)).err().unwrap_or_default();
            assert!(e.starts_with("usage"), "{line}: {e}");
        }
    }

    /// The texts fit each other, and 7 is not a failed unit while 8 and 3 are.
    #[test]
    fn the_timer_runs_resume_every_minute() {
        assert!(RESUME_TIMER.contains("\nOnCalendar=*-*-* *:*:00 UTC\n"));
        assert!(RESUME_TIMER.contains("\nAccuracySec=1s\n"));
        assert!(RESUME_TIMER.contains(&format!("\nUnit={RESUME_UNIT}.service\n")));
        let fine = format!("\nSuccessExitStatus={}\n", 7);
        assert!(RESUME_SERVICE.contains(&fine), "reason: waiting_is_failed");
        assert!(RESUME_SERVICE.ends_with("/aib-cloud-host stop resume\n"));
    }
}
