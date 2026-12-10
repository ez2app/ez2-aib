// SPDX-License-Identifier: Apache-2.0
//! `stop …` on the host, root only (DESIGN-stop-computer-member r3 §3, §5a, §7):
//!
//! - `stop ssh-key <tenant> <SHA256:…> --ref <word>`: one customer's SSH key, for a support sheet.
//!   `<word>` (the sheet's, 1 to 64 of `a-z`, `0-9`, `-`) goes on the stopped list with it;
//! - `stop computer <c-…> --ref <word>`, `stop member <tenant> <member> --ref <word>`: them, their own
//!   SSH keys and everybody they let in ([`crate::stopwhom`]). With `--list` in place of `--ref <word>`
//!   nothing is changed: who would go with them, for the sheet that asks first. Every card of
//!   their computers goes too ([`crate::stopcard::stop_cards_of`]);
//! - `stop card <serial> --computer <c-…> --customer <word> --ref <word>`: one host card
//!   ([`crate::stopcard`]): its line on the list, then its binding at the gate when its files are the
//!   sheet's. `--list` in place of `--ref <word>` only says what it found;
//! - `stop resume`: what is not ended yet, and the connections of a key whose end came
//!   ([`crate::stopexpiry`]: `ends`), for the timer. Prints nothing when there is nothing to do.
//!
//! What it did is one JSON line on stdout, whatever the exit code: 0 done, 4 listed and the host has
//! no such card (a serial one letter off: the real one may be open), 7 shut out and still to be
//! cleaned up, 8 may still get in, the heaviest of them. A refusal is a word on stderr: 2 nothing of
//! that kind, or words that are not the command's; 3 something it needs could not be read. Linux
//! host only; nothing here is for Windows.

use crate::cardwrite::Bind;
use crate::opstore::LockPaths;
use crate::sshkeycmd::{key_of, Said};
use crate::sshkeyopen::Book;
use crate::stopcard::{show, show_cards_of, stop_card, stop_cards_of, CardEnded, CardHost, Sheet};
use crate::stopcmd::{found, resume, stop_keys, stop_whom, At, Ended, StopHost, WhomEnded};
use crate::stopexpiry::{cut_ended, Cut};
use crate::stoplist::{why_ok, Kind};
use crate::stopwhom::{Found, Whom};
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
    /// `why`: `None` only lists who would go.
    Whom {
        whom: Whom,
        why: Option<String>,
    },
    /// `why`: `None` only says what was found.
    Card {
        sheet: Sheet,
        why: Option<String>,
    },
    Resume,
}

const USAGE: &str = "usage: stop ssh-key <tenant> <SHA256:...> --ref <word> | stop computer <c-...> (--ref <word> | --list) | stop member <tenant> <member> (--ref <word> | --list) | stop card <serial> --computer <c-...> --customer <word> (--ref <word> | --list) | stop resume";

/// `--ref <word>` or `--list`.
fn why(words: &[&str]) -> Result<Option<String>, &'static str> {
    match words {
        ["--list"] => Ok(None),
        ["--ref", w] if why_ok(w) => Ok(Some((*w).to_owned())),
        ["--ref", _] => Err("ref_shape"),
        _ => Err(USAGE),
    }
}

fn whom(kind: Kind, value: &str, rest: &[&str]) -> Result<Asked, &'static str> {
    let why = why(rest)?;
    let whom = Whom::of(kind, value).filter(|_| kind.takes(value));
    whom.map(|whom| Asked::Whom { whom, why })
        .ok_or("whom_shape")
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
        ["card", serial, "--computer", computer, "--customer", customer, ref rest @ ..] => {
            let why = why(rest)?;
            let sheet = Sheet::of(serial, computer, customer).ok_or("card_shape")?;
            Ok(Asked::Card { sheet, why })
        }
        ["computer", id, ref rest @ ..] => whom(Kind::Computer, id, rest),
        ["member", tenant, member, ref rest @ ..] => {
            whom(Kind::Member, &format!("{tenant}/{member}"), rest)
        }
        _ => Err(USAGE),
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
            let bind = crate::cardwrite::host_bind();
            let bind = bind.as_deref().map_err(String::as_str);
            run(args, &mut crate::sshkeyhost::RealHost::host(), bind, &at)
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
pub fn run<H: StopHost + CardHost>(
    args: &[String],
    host: &mut H,
    bind: Result<&dyn Bind, &str>,
    at: &At,
) -> Said {
    let mut cards = Vec::new();
    let (ended, whoms) = match parse(args) {
        Err(w) => return refused(2, &format!("refused:{w}")),
        Ok(Asked::Card { sheet, why }) => {
            let e = match why {
                None => show(host, bind, &sheet),
                Some(why) => stop_card(host, bind, &sheet, &why),
            };
            return card_said(&e);
        }
        Ok(Asked::Resume) => {
            let stops = resume(host, at);
            // an end is cut though the stops could not be read
            return timer_said(stops, &cut_ended(host));
        }
        Ok(Asked::Whom { whom, why }) => {
            let found = found(host, &whom);
            let listed = host.stopped().map_or(true, |l| whom.listed(&l));
            match (found, why) {
                (None, _) if !listed => return refused(2, "refused:whom_unknown"),
                (f, None) => {
                    return who_goes(&f.unwrap_or_default(), &show_cards_of(host, bind, &whom))
                }
                (_, Some(why)) => {
                    let (ended, e) = stop_whom(host, at, &whom, &why);
                    cards = stop_cards_of(host, bind, &whom, &why);
                    (ended, vec![e])
                }
            }
        }
        Ok(Asked::Key { tenant, fp, why }) => {
            if nowhere(host, at, &tenant, &fp) {
                return refused(2, "refused:key_unknown");
            }
            (stop_keys(host, at, &[(tenant, fp)], &why), Vec::new())
        }
    };
    let mut s = said(&ended, &whoms, &[]);
    if !cards.is_empty() {
        s = with_cards(s, &cards);
    }
    s
}

/// The cards that went with them, in the same line, and in the exit code.
fn with_cards(s: Said, cards: &[CardEnded]) -> Said {
    let mut out: Value = serde_json::from_str(&s.out).unwrap_or_else(|_| json!({}));
    out["cards"] = cards.iter().map(CardEnded::json).collect();
    Said {
        rc: cards.iter().map(CardEnded::exit_code).fold(s.rc, u8::max),
        out: out.to_string(),
        err: s.err,
    }
}

fn card_said(e: &CardEnded) -> Said {
    Said {
        rc: e.exit_code(),
        out: json!({ "cards": [e.json()] }).to_string(),
        err: String::new(),
    }
}

fn timer_said(stops: Result<(Vec<Ended>, Vec<WhomEnded>), String>, ends: &[Cut]) -> Said {
    match stops {
        Ok((ended, whoms)) => said(&ended, &whoms, ends),
        Err(w) => Said {
            rc: 3,
            err: format!("unread:{w}"),
            ..said(&[], &[], ends)
        },
    }
}

fn said(ended: &[Ended], whoms: &[WhomEnded], ends: &[Cut]) -> Said {
    if ended.is_empty() && whoms.is_empty() && ends.is_empty() {
        return refused(0, "");
    }
    let codes = ended.iter().map(Ended::exit_code);
    Said {
        rc: codes
            .chain(whoms.iter().map(WhomEnded::exit_code))
            .chain(ends.iter().map(|c| if c.why.is_some() { 8 } else { 0 }))
            .max()
            .unwrap_or(0),
        out: json!({
            "keys": ended.iter().map(told).collect::<Vec<Value>>(),
            "whom": whoms.iter().map(whom_told).collect::<Vec<Value>>(),
            "ends": ends.iter().map(|c| json!({ "at": c.at, "why": c.why })).collect::<Vec<Value>>(),
        })
        .to_string(),
        err: String::new(),
    }
}

/// Who would go with them: 0, or 3 when that could not all be read.
fn who_goes(f: &Found, cards: &[CardEnded]) -> Said {
    let people: Vec<Value> = f
        .people
        .iter()
        .map(|p| {
            json!({ "member": p.member, "name": p.name, "key_end": end_of(&p.fp), "sites": p.sites })
        })
        .collect();
    Said {
        rc: if f.left.is_empty() && cards.iter().all(|c| c.why.is_none()) {
            0
        } else {
            3
        },
        out: json!({
            "tenant": f.tenant, "people": people, "open": f.left,
            "cards": cards.iter().map(CardEnded::json).collect::<Vec<Value>>(),
        })
        .to_string(),
        err: String::new(),
    }
}

/// The last 12 letters: what a person compares.
fn end_of(fp: &str) -> &str {
    &fp[fp.len().saturating_sub(12)..]
}

fn state(code: u8) -> &'static str {
    match code {
        0 => "done",
        7 => "shut_out",
        _ => "may_get_in",
    }
}

fn whom_told(e: &WhomEnded) -> Value {
    let (kind, of) = match &e.whom {
        Whom::Computer(c) => ("computer", c.clone()),
        Whom::Member { tenant, member } => ("member", format!("{tenant}/{member}")),
    };
    json!({ "kind": kind, "of": of, "state": state(e.exit_code()), "open": e.open, "cleaning": e.cleaning })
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

/// One key for the JSON.
fn told(e: &Ended) -> Value {
    let (tenant, fp) = &e.key;
    let open: Vec<Value> = e
        .open
        .iter()
        .map(|l| json!({ "site": l.site, "why": l.word }))
        .collect();
    json!({
        "tenant": tenant, "key_end": end_of(fp), "state": state(e.exit_code()),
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
        let card = parse(&words(
            "card 00000000000000aa --computer c-00000000000000c1 --customer ez2pm --ref sheet-1",
        ));
        assert!(
            matches!(&card, Ok(Asked::Card { why: Some(w), .. }) if w == "sheet-1"),
            "{card:?}"
        );
        for (line, word) in [
            (format!("ssh-key T/1 {FP} --ref sheet-1"), "key_shape"),
            (
                "ssh-key t1 SHA256:short --ref sheet-1".to_owned(),
                "key_shape",
            ),
            (format!("ssh-key t1 {FP} --ref Sheet_1"), "ref_shape"),
            (
                "card 00000000000000AA --computer c-00000000000000c1 --customer ez2pm --list"
                    .to_owned(),
                "card_shape",
            ),
            (
                "card 00000000000000aa --computer c-1 --customer ez2pm --ref s-1".to_owned(),
                "card_shape",
            ),
        ] {
            assert_eq!(parse(&words(&line)), Err(word), "{line}");
        }
        for line in [
            "",
            "resume now",
            "ssh-key t1",
            "computer c-1",
            "member t1 --list",
            "card 00000000000000aa --ref sheet-1",
            "card 00000000000000aa --customer ez2pm --computer c-00000000000000c1 --list",
        ] {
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
