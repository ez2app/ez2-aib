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
//! - `stop entry-key <tenant> <SHA256:…> --ref <word>`: one customer's key at the entry
//!   ([`crate::stopentry`]). `stop computer` must say which of its member's entry keys go with it:
//!   `--entry-key <SHA256:…>` (again for more), `--entry-key all` or `--entry-key none`, before
//!   `--ref`; a key not that member's stops nothing. `stop member` stops all of theirs.
//!   `stop computer … --lost` (after `--entry-key`): the connection key of each of its cards too,
//!   on every card that has it, and sshd's list of revoked keys made again; its `--list` names the
//!   other customers whose cards go with it (§3c);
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
use crate::stopcard::{cards_of, keys_of, shared_with};
use crate::stopcard::{show, show_cards_of, stop_card, stop_cards_of, CardEnded, CardHost, Sheet};
use crate::stopcmd::{found, resume, stop_keys, stop_whom, At, Ended, StopHost, WhomEnded};
use crate::stopentry::{
    asked_keys, end_entry, entry_keys_of, left_open, open_in_file, resume_entries, rows,
    stop_entry_key, EntryAsk, EntryEnded, EntryHost, EntryKey,
};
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
    /// `why`: `None` only lists who would go. `entry`: what a computer's sheet says of the entry
    /// keys; a member's are all of them.
    Whom {
        whom: Whom,
        why: Option<String>,
        entry: Option<EntryAsk>,
        /// `--lost`: the computer's card keys too, everywhere.
        lost: bool,
    },
    Entry {
        tenant: String,
        fp: String,
        why: String,
    },
    /// `why`: `None` only says what was found.
    Card {
        sheet: Sheet,
        why: Option<String>,
    },
    Resume,
}

const USAGE: &str = "usage: stop ssh-key <tenant> <SHA256:...> --ref <word> | stop entry-key <tenant> <SHA256:...> --ref <word> | stop computer <c-...> (--entry-key <SHA256:...>... | --entry-key all | --entry-key none) [--lost] --ref <word> | stop computer <c-...> [--lost] --list | stop member <tenant> <member> (--ref <word> | --list) | stop card <serial> --computer <c-...> --customer <word> (--ref <word> | --list) | stop resume";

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
    let (mut words, mut rest) = (Vec::new(), rest);
    while let ["--entry-key", w, tail @ ..] = rest {
        words.push(*w);
        rest = tail;
    }
    let lost = matches!(rest, ["--lost", ..]);
    if lost {
        rest = &rest[1..];
    }
    let why = why(rest)?;
    let entry = match words[..] {
        [] => None,
        _ => Some(EntryAsk::of(&words).ok_or("entry_key_shape")?),
    };
    match (kind, &entry, &why) {
        (Kind::Member, Some(_), _) => return Err("entry_key_of_member_is_all"),
        (Kind::Member, _, _) if lost => return Err("lost_is_a_computer"),
        (Kind::Computer, None, Some(_)) => return Err("entry_key_needed"),
        _ => {}
    }
    let whom = Whom::of(kind, value).filter(|_| kind.takes(value));
    whom.map(|whom| Asked::Whom {
        whom,
        why,
        entry,
        lost,
    })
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
        ["entry-key", tenant, fp, "--ref", why] => {
            if !Kind::Entry.takes(&format!("{tenant}/{fp}")) {
                return Err("key_shape");
            }
            if !why_ok(why) {
                return Err("ref_shape");
            }
            Ok(Asked::Entry {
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

/// What a `stop computer` refused for its keys not read says to do (afb95 REVIEW 8bacb383fd N2).
const STOP_IT_FIRST: &str = "(stop the computer first: --entry-key none)";

fn refused(rc: u8, word: &str) -> Said {
    Said {
        rc,
        out: String::new(),
        err: word.to_owned(),
    }
}

/// The command with a host and a lock of the caller's.
pub fn run<H: StopHost + CardHost + EntryHost>(
    args: &[String],
    host: &mut H,
    bind: Result<&dyn Bind, &str>,
    at: &At,
) -> Said {
    let mut cards = Vec::new();
    let mut lost_said: Option<(Value, u8)> = None;
    let mut entries: Vec<EntryEnded> = Vec::new();
    let mut open: Vec<Value> = Vec::new();
    let mut open_rc = 0;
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
            let entries = match host.stopped() {
                Ok(l) => resume_entries(host, &l),
                Err(_) => Vec::new(),
            };
            if entries.is_empty() {
                // an end is cut though the stops could not be read
                return timer_said(stops, &cut_ended(host));
            }
            let s = timer_said(stops, &cut_ended(host));
            return with_entries(s, &entries, &[], 0);
        }
        Ok(Asked::Entry { tenant, fp, why }) => {
            let before = host.stopped().is_ok_and(|l| l.entry_key(&tenant, &fp));
            let listed = host
                .list_rows(&rows(&tenant, std::slice::from_ref(&fp)), &why)
                .is_ok();
            let e = stop_entry_key(host, before, listed, &tenant, &fp);
            return with_entries(refused(0, ""), &[e], &[], 0);
        }
        Ok(Asked::Whom {
            whom,
            why,
            entry,
            lost,
        }) => {
            let lost_keys = if lost {
                keys_of(&cards_of(host, &whom))
            } else {
                Vec::new()
            };
            let found = found(host, &whom);
            let listed = host.stopped().map_or(true, |l| whom.listed(&l));
            let theirs = entry_keys(host, &whom);
            match (found, why) {
                (None, _) if !listed => return refused(2, "refused:whom_unknown"),
                (f, None) => {
                    let s = who_goes(&f.unwrap_or_default(), &show_cards_of(host, bind, &whom));
                    let keys = match &theirs {
                        Ok((_, _, _, true)) => vec![json!({ "why": "roster_absent" })],
                        Ok((_, _, k, false)) => k.iter().map(EntryKey::json).collect(),
                        Err(w) => vec![json!({ "unread": w })],
                    };
                    let s = with_part(s, "entry_keys", Value::Array(keys), 0);
                    return match lost {
                        true => with_part(s, "lost", lost_part(host, &whom, &lost_keys), 0),
                        false => s,
                    };
                }
                (_, Some(why)) => {
                    let ask = entry.unwrap_or(EntryAsk::All);
                    let (tenant, keys) = match (&theirs, &ask) {
                        (Ok((t, _, k, _)), _) => match asked_keys(&ask, k) {
                            Err(w) => return refused(2, &format!("refused:{w}")),
                            Ok(fps) => {
                                open = left_open(&ask, k).iter().map(EntryKey::json).collect();
                                (t.clone(), fps)
                            }
                        },
                        // a key that cannot be held to the member is not stopped in its name
                        // the computer is still open then: say how to stop it first (N2)
                        (Err(w), EntryAsk::Keys(_)) if matches!(whom, Whom::Computer(_)) => {
                            return refused(3, &format!("unread:{w} {STOP_IT_FIRST}"));
                        }
                        (Err(w), EntryAsk::All) if matches!(whom, Whom::Computer(_)) => {
                            return refused(3, &format!("unread:{w} {STOP_IT_FIRST}"));
                        }
                        (Err(w), _) => {
                            open.push(json!({ "unread": w }));
                            (String::new(), Vec::new())
                        }
                    };
                    // the computer's line and its entry keys' in one write
                    let mut first = vec![whom.row()];
                    first.extend(rows(&tenant, &keys));
                    let together = if lost {
                        let Whom::Computer(id) = &whom else {
                            return refused(2, "refused:lost_is_a_computer");
                        };
                        first.push((Kind::Lost, id.clone()));
                        first.extend(lost_keys.iter().map(|k| (Kind::Key, k.clone())));
                        let (listed, rc, part) = match host.list_lost(&first, &why) {
                            Ok(Ok(())) if lost_keys.is_empty() => (true, 8, json!("no_card_keys")),
                            Ok(Ok(())) => (true, 0, json!("made")),
                            Ok(Err(w)) => (true, 8, json!({ "unmade": w })),
                            Err(w) => (false, 8, json!({ "unlisted": w })),
                        };
                        let mut l = lost_part(host, &whom, &lost_keys);
                        l["revoked_keys"] = part;
                        lost_said = Some((l, rc));
                        listed
                    } else {
                        host.list_rows(&first, &why).is_ok()
                    };
                    let (ended, e) = stop_whom(host, at, &whom, &why);
                    cards = stop_cards_of(host, bind, &whom, &why);
                    entries = keys
                        .iter()
                        .map(|fp| end_entry(host, &tenant, fp, together))
                        .collect();
                    // what still lets the member in, out of the key file and not the roster (L1)
                    if let Ok((t, m, _, absent)) = &theirs {
                        if *absent {
                            open.push(json!({ "why": "roster_absent" }));
                        }
                        let list = host.stopped().ok();
                        let (left, rc) = open_in_file(&*host, list.as_ref(), t, m);
                        // a key `none` named already (L2) is not named twice
                        let named: Vec<Value> =
                            open.iter().filter_map(|o| o.get("fp").cloned()).collect();
                        for l in left {
                            if !l.get("fp").is_some_and(|f| named.contains(f)) {
                                open.push(l);
                            }
                        }
                        open_rc = rc;
                    }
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
        let rc = cards.iter().map(CardEnded::exit_code).max().unwrap_or(0);
        s = with_part(s, "cards", cards.iter().map(CardEnded::json).collect(), rc);
    }
    if let Some((l, rc)) = lost_said {
        s = with_part(s, "lost", l, rc);
    }
    with_entries(s, &entries, &open, open_rc)
}

/// A lost computer's card keys, and who else has them.
fn lost_part<H: CardHost>(host: &H, whom: &Whom, keys: &[String]) -> Value {
    let id = match whom {
        Whom::Computer(id) => id.as_str(),
        Whom::Member { .. } => "",
    };
    let ends: Vec<&str> = keys.iter().map(|k| end_of(k)).collect();
    json!({ "keys": ends, "also": shared_with(host, keys, id) })
}

/// The tenant, the member and its entry keys, of a computer's member or of a member; and whether
/// the tenant has no roster (said as `roster_absent`).
fn entry_keys<H: StopHost>(
    host: &H,
    whom: &Whom,
) -> Result<(String, String, Vec<EntryKey>, bool), String> {
    let (tenant, member) = match whom {
        Whom::Member { tenant, member } => (tenant.clone(), member.clone()),
        Whom::Computer(id) => {
            let c = crate::stopwhom::WhomHost::computer(host, id)?.ok_or("computer_unknown")?;
            let t = host.tenant_word(&c.customer).ok_or("tenant_unread")?;
            (t, c.member)
        }
    };
    match host.roster_text(&tenant)? {
        None => Ok((tenant, member, Vec::new(), true)),
        Some(text) => {
            let keys = entry_keys_of(&text, &member)?;
            Ok((tenant, member, keys, false))
        }
    }
}

/// The entry keys that went, and those left open: by `none` (L2), and what the key file still lets
/// in (`open_rc`, L1); in the same line and exit code.
fn with_entries(s: Said, entries: &[EntryEnded], open: &[Value], open_rc: u8) -> Said {
    let mut s = s;
    if !entries.is_empty() {
        let rc = entries.iter().map(EntryEnded::exit_code).max().unwrap_or(0);
        s = with_part(
            s,
            "entries",
            entries.iter().map(EntryEnded::json).collect(),
            rc,
        );
    }
    if !open.is_empty() {
        s = with_part(s, "entry_open", Value::Array(open.to_vec()), open_rc);
    }
    s
}

/// One more part of the JSON line, and its exit code with the others'.
fn with_part(s: Said, name: &str, part: Value, rc: u8) -> Said {
    let mut out: Value = serde_json::from_str(&s.out).unwrap_or_else(|_| json!({}));
    out[name] = part;
    Said {
        rc: s.rc.max(rc),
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
        let e = parse(&words(&format!("entry-key t1 {FP} --ref sheet-1")));
        assert!(matches!(e, Ok(Asked::Entry { .. })), "{e:?}");
        let c = parse(&words(&format!(
            "computer c-00000000000000c1 --entry-key {FP} --ref sheet-1"
        )));
        assert!(
            matches!(&c, Ok(Asked::Whom { entry: Some(EntryAsk::Keys(k)), .. }) if k.len() == 1),
            "{c:?}"
        );
        let lost = parse(&words(
            "computer c-00000000000000c1 --entry-key none --lost --ref sheet-1",
        ));
        assert!(
            matches!(lost, Ok(Asked::Whom { lost: true, .. })),
            "{lost:?}"
        );
        let ask = parse(&words("computer c-00000000000000c1 --lost --list"));
        assert!(
            matches!(
                ask,
                Ok(Asked::Whom {
                    lost: true,
                    why: None,
                    ..
                })
            ),
            "{ask:?}"
        );
        let l = parse(&words("computer c-00000000000000c1 --list"));
        assert!(matches!(l, Ok(Asked::Whom { why: None, .. })), "{l:?}");
        let m = parse(&words("member t1 m-01 --ref sheet-1"));
        assert!(matches!(m, Ok(Asked::Whom { entry: None, .. })), "{m:?}");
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
                "computer c-00000000000000c1 --ref sheet-1".to_owned(),
                "entry_key_needed",
            ),
            (
                format!("member t1 m-01 --entry-key {FP} --ref sheet-1"),
                "entry_key_of_member_is_all",
            ),
            (
                "computer c-00000000000000c1 --entry-key all --entry-key none --ref s-1".to_owned(),
                "entry_key_shape",
            ),
            (format!("entry-key T/1 {FP} --ref sheet-1"), "key_shape"),
            (
                "member t1 m-01 --lost --ref sheet-1".to_owned(),
                "lost_is_a_computer",
            ),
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
