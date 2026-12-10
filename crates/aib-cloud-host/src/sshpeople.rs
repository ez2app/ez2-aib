// SPDX-License-Identifier: Apache-2.0
//! Letting a person into one site by ssh, and for longer, once their owner signed it
//! (DESIGN-gate-signed-ops r8 §12.1, §12.4). The rules are [`aib_cloud::sshuserplan`]'s, the writes
//! those of `site ssh-key add` ([`crate::sshkeycmd::carry_out`]): the roster, the container's file,
//! the jump file, the hop. Stopping them ([`stop`]) is [`crate::stopcmd`]'s. Linux host only.
//!
//! What ends it is a word for the page ([`done_of`]): `failed` when all is as it was,
//! `needs_recovery` when some of it may be there. The same person may then be let in for longer,
//! which writes all of it again, or stopped.

use crate::opstore::{busy, with_held_ssh_key, Held, LockPaths};
use crate::signedrun::Signed;
use crate::site_operation_worker::Done;
use crate::sshkeycmd::{
    carry_out, finish_old, hold_signals, let_signals, log_line, refused, roster_of, settle,
    time_of_op, Change, CmdBad, SshHost,
};
use crate::sshkeyopen::{Act, Book};
use crate::sshpeoplelog::Line;
use crate::stopcmd::{self, StopHost};
use crate::stopline::nowhere;
use aib_cloud::sshkey::SshKey;
use aib_cloud::sshuserplan::{plan_user_add, plan_user_extend, UserBad, Who};
use aib_cloud_host::site_operation_people as people;

/// The longest roster this writes: what stopping somebody reads, with a quarter left for what is
/// written into it later.
const ROSTER_WRITE_MAX: usize = crate::sshkeyhost::FILE_MAX as usize / 4 * 3;
/// How many one-second waits the host lock is given while another operation holds it.
const LOCK_TRIES: u32 = 60;

/// Who is let in where, as signed. Only [`Ask::of`] makes one.
#[derive(Debug, Clone)]
pub struct Ask {
    tenant: String,
    site: String,
    domain: String,
    member: String,
    /// The computer that signed.
    computer: String,
    user: String,
    name: String,
    /// as it is signed
    name_signed: String,
    fingerprint: String,
    until: String,
    /// The key of somebody new; `None`: who is there already, for longer.
    key: Option<SshKey>,
}

impl Ask {
    /// `None` when the plan is neither of the two, or a value is not one.
    pub fn of(s: &Signed, computer: &str) -> Option<Ask> {
        let key = match s.action() {
            crate::signedplan::USER_ADD => Some(s.key()?),
            crate::signedplan::USER_EXTEND => None,
            _ => return None,
        };
        Some(Ask {
            tenant: s.tenant().to_owned(),
            site: s.site().to_owned(),
            domain: s.domain().to_owned(),
            member: s.member().to_owned(),
            computer: computer.to_owned(),
            user: s.line("user").to_owned(),
            name: people::name_of(s.line("name"))?,
            name_signed: s.line("name").to_owned(),
            fingerprint: s.fingerprint().to_owned(),
            until: s.until().to_owned(),
            key,
        })
    }

    fn word(&self) -> &'static str {
        if self.key.is_some() {
            "add"
        } else {
            "extend"
        }
    }
}

/// What is asked besides the site's own files.
pub struct Looks<'a> {
    /// The card again, once the lock is held.
    pub card: &'a dyn Fn() -> Result<(), &'static str>,
    /// The site has a host key of its own ([`crate::sitehostkey::own`]).
    pub hostkey: &'a dyn Fn(&str) -> Result<(), &'static str>,
    /// The customer's log of it ([`crate::sshpeoplelog::add`]).
    pub log: &'a dyn Fn(&str, &Line) -> Result<(), ()>,
}

/// The host lock and this run.
pub struct At<'a> {
    pub lock: &'a LockPaths,
    /// This run's operation id; its clock.
    pub op: &'a str,
    pub pid: u32,
    /// One wait between two tries for the lock.
    pub wait: &'a dyn Fn(),
}

/// Lets them in, or for longer.
pub fn let_in(host: &mut dyn SshHost, at: &At, looks: &Looks, ask: &Ask) -> Result<(), CmdBad> {
    let unread = |w: &str| CmdBad::Unread(w.to_owned());
    let now = time_of_op(at.op).ok_or_else(|| unread("clock"))?;
    let mut waited = 0;
    loop {
        // TERM, HUP and INT wait while the lock is held, not while it is waited for
        if !hold_signals() {
            return Err(unread("signals"));
        }
        let mut done = None;
        let held = with_held_ssh_key(at.lock, at.op, at.pid, true, |held, took| {
            if let Some(old) = took {
                finish_old(host, held, old, &now);
            }
            let r = steps(host, held, looks, ask, &now);
            let result = match &r {
                Ok(()) => format!("ok until={}", ask.until),
                Err(e) => e.word(),
            };
            let fp = &ask.fingerprint;
            let line = log_line(&now, ask.word(), &ask.site, &ask.user, fp, "-", &result);
            host.log(&line);
            done = Some(r);
            Ok(())
        });
        let_signals();
        match (held, done) {
            (Ok(()), Some(r)) => return r,
            (Err(_), Some(_)) => return Err(CmdBad::Stuck("host_lock_kept".to_owned())),
            (Err(e), None) if busy(&e) && waited < LOCK_TRIES => {
                waited += 1;
                (at.wait)();
            }
            (Err(e), None) if busy(&e) => return Err(refused("host_busy")),
            (_, None) => return Err(unread("host_lock")),
        }
    }
}

fn steps(
    host: &mut dyn SshHost,
    held: &Held,
    looks: &Looks,
    ask: &Ask,
    now: &str,
) -> Result<(), CmdBad> {
    (looks.card)().map_err(refused)?;
    let site = match host.site_ssh(&ask.site) {
        Ok(Some(s)) if s.tenant == ask.tenant => s,
        Ok(_) => return Err(refused("site_unknown")),
        Err(_) => return Err(CmdBad::Unread("site_record".to_owned())),
    };
    (looks.hostkey)(&ask.site).map_err(refused)?;
    let book = Book::beside(&held.paths().lock);
    let over = unfinished(host, held, &book, ask, now)?;
    let stopped = host
        .stopped()
        .map_err(|_| CmdBad::Unread("stopped_list".to_owned()))?;
    if stopped.ssh_key(&ask.tenant, &ask.fingerprint) {
        return Err(refused("key_stopped"));
    }
    let roster = roster_of(host, &ask.tenant)?;
    let who = Who {
        tenant: &ask.tenant,
        site: &ask.site,
        user: &ask.user,
        name: &ask.name,
        fingerprint: &ask.fingerprint,
        until: &ask.until,
        sponsor: &ask.computer,
        now,
        roster_max: ROSTER_WRITE_MAX,
    };
    let bad = |b: UserBad| refused(b.as_str());
    let new_roster = match &ask.key {
        Some(key) => plan_user_add(&roster, &who, key).map_err(bad)?,
        None => {
            let (new, sponsor) = plan_user_extend(&roster, &who).map_err(bad)?;
            // stopped a moment ago, and the roster does not say so yet
            if stopped.computer(&sponsor) {
                return Err(bad(UserBad::UserHeld));
            }
            new
        }
    };
    let change = Change {
        site: &site,
        code: &ask.site,
        fp: &ask.fingerprint,
        by: &ask.user,
        now,
        ticket: "-",
        kind: if ask.key.is_some() { "new" } else { "renew" },
        roster: &roster,
        new_roster: &new_roster,
        stopped: &stopped,
    };
    let line = Line {
        at: now,
        member: &ask.member,
        computer: &ask.computer,
        action: ask.word(),
        domain: &ask.domain,
        name: &ask.name_signed,
        fingerprint: &ask.fingerprint,
    };
    // nobody is let in without the customer's log saying so: the line comes first
    carry_out(host, held, &change, &mut || {
        (looks.log)(&ask.tenant, &line).map_err(|()| refused("log_unwritten"))
    })?;
    for op in over {
        if book.close(held, &ask.tenant, &op).is_err() {
            return Err(CmdBad::Stuck("done_record_kept".to_owned()));
        }
    }
    Ok(())
}

/// The customer's operations not finished: one with nothing left to do is closed. Half of letting
/// this same person in is written again whole, and its record (given back here) closed after; any
/// other half stops this.
fn unfinished(
    host: &mut dyn SshHost,
    held: &Held,
    book: &Book,
    ask: &Ask,
    now: &str,
) -> Result<Vec<String>, CmdBad> {
    let read = || {
        let found = book.of_tenant(&ask.tenant);
        found.map_err(|()| CmdBad::Unread("open_records".to_owned()))
    };
    for o in read()?.iter().flatten() {
        let _ = settle(host, held, &o.site, &o.op, now, None);
    }
    let mut over = Vec::new();
    for o in read()? {
        match o {
            Ok(o)
                if o.fp == ask.fingerprint
                    && o.site == ask.site
                    && matches!(o.act, Act::Add(_)) =>
            {
                over.push(o.op);
            }
            _ => return Err(refused("unfinished")),
        }
    }
    Ok(over)
}

/// The stop of one key, as signed.
pub struct Stop<'a> {
    pub tenant: &'a str,
    /// Whose it is, for the customer's log.
    pub line: Line<'a>,
}

/// Shuts the key out of every site of the customer and cuts the connections open there. Never held
/// back by the log, nor by what is to be cleaned up after: the timer does that.
pub fn stop(
    host: &mut dyn StopHost,
    at: &stopcmd::At,
    log: &dyn Fn(&str, &Line) -> Result<(), ()>,
    ask: &Stop,
) -> Done {
    let (tenant, fp) = (ask.tenant, ask.line.fingerprint);
    if nowhere(host, at, tenant, fp) {
        return Done::Failed("user_unknown");
    }
    let ended = stopcmd::stop_keys(host, at, &[(tenant.to_owned(), fp.to_owned())], "owner");
    let logged = log(tenant, &ask.line).is_ok();
    let open: Vec<_> = ended.iter().flat_map(|e| &e.open).collect();
    if open.is_empty() && !ended.is_empty() {
        return if logged {
            Done::Succeeded(Vec::new())
        } else {
            Done::NeedsRecovery("stop_not_finished")
        };
    }
    // its line in no file that is left to do: only the cut is. What is of no key of a site, the stopped
    // list not written with it, is more than that
    let out = open.iter().all(|l| {
        let there = l.site.as_deref().map(|s| host.keys_at(s));
        l.key.is_some() && there.is_some_and(|t| t.is_ok_and(|t| !t.iter().any(|k| k == fp)))
    });
    Done::NeedsRecovery(if out && !open.is_empty() {
        "stop_not_cut"
    } else {
        "stop_not_finished"
    })
}

/// How the page is told. A word of the host's own files is not the customer's to act on: one for
/// them all, the rest is in root's log.
pub fn done_of(r: Result<(), CmdBad>) -> Done {
    /// What the page has words for.
    const SAID: [&str; 20] = [
        crate::cardcall::CARD_STOPPED,
        "ct_login_not_ready",
        "ct_not_running",
        "host_busy",
        "hostkey_missing",
        "hostkey_shared",
        "key_known",
        "key_stopped",
        "login_limit_off",
        "name_bad",
        "name_taken",
        "site_full",
        "site_unknown",
        "site_user_not_confined",
        "unfinished",
        "until_past",
        "until_sooner",
        "until_too_far",
        "user_held",
        "user_unknown",
    ];
    match r {
        Ok(()) => Done::Succeeded(Vec::new()),
        Err(CmdBad::Stuck(_)) => Done::NeedsRecovery("ssh_half_done"),
        Err(CmdBad::Refused(w)) => {
            let said = SAID.iter().find(|s| **s == w);
            Done::Failed(said.copied().unwrap_or("ssh_not_ready"))
        }
        Err(CmdBad::Unread(_) | CmdBad::RolledBack(_)) => Done::Failed("ssh_not_ready"),
    }
}

/// One of them on this host. Any other action is not carried out here yet.
pub fn on_host(signed: &Signed, card: Option<&crate::cardcall::Planned>) -> Done {
    const UNAVAILABLE: Done = Done::Failed("unavailable");
    let files = crate::cardcall::host(u32::MAX);
    let Some(computer) = card.and_then(|c| files.cards.card(&c.serial)) else {
        return Done::Failed(crate::cardcall::CARD_STOPPED);
    };
    let (Ok(lock), Ok(random)) = (LockPaths::host(), crate::opstore::random4()) else {
        return UNAVAILABLE;
    };
    // the plan's operation id is the gate account's to choose: never root's clock
    let op = &crate::opstore::op_id(crate::probe::unix_now(), random);
    let pid = std::process::id();
    let mut host = crate::sshkeyhost::RealHost::host();
    let log = |tenant: &str, line: &Line| crate::sshpeoplelog::add(files.ssh.log, tenant, line);
    if signed.action() == crate::signedplan::USER_STOP {
        let Some(now) = time_of_op(op) else {
            return UNAVAILABLE;
        };
        let ask = Stop {
            tenant: signed.tenant(),
            line: Line {
                at: &now,
                member: signed.member(),
                computer: &computer.computer,
                action: "stop",
                domain: signed.domain(),
                name: signed.line("name"),
                fingerprint: signed.fingerprint(),
            },
        };
        let at = stopcmd::At {
            lock: &lock,
            op,
            pid,
        };
        return stop(&mut host, &at, &log, &ask);
    }
    let Some(ask) = Ask::of(signed, &computer.computer) else {
        return UNAVAILABLE;
    };
    // ADR 0005: no sleep in this program; a child `sleep 1` is the one wait
    let wait = || {
        let _ = std::process::Command::new("/bin/sleep")
            .arg("1")
            .env_clear()
            .status();
    };
    let at = At {
        lock: &lock,
        op,
        pid,
        wait: &wait,
    };
    let read = |p: &std::path::Path, max| (files.cards.read_policy)(p, files.cards.owner_uid, max);
    let looks = Looks {
        card: &|| crate::site_operation_worker::card_still(card),
        hostkey: &|code| crate::sitehostkey::own(files.records, code, &read).map(|_| ()),
        log: &log,
    };
    done_of(let_in(&mut host, &at, &looks, &ask))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sshkeycmd::tests::{
        ct_line, jump_line, lock_paths, roster, scratch, stopping, two_keys, Fake, KEY_A, KEY_B,
        KEY_D,
    };
    use crate::sshkeycmd::LoginBad;
    use serde_json::Value;
    use std::cell::{Cell, RefCell};
    use std::path::Path;

    const U: &str = "u-00000000000000aa";
    const C1: &str = "c-00000000000000c1";
    const C2: &str = "c-00000000000000c2";
    const UNTIL: &str = "2027-01-01T00:00:00Z";
    const LATER: &str = "2027-02-01T00:00:00Z";

    fn fp(key: &str) -> String {
        crate::jumpfile::fingerprints(key).remove(0)
    }

    fn add() -> Ask {
        Ask {
            tenant: "t1".into(),
            site: "site1".into(),
            domain: "shop.example.com".into(),
            member: "o1".into(),
            computer: C1.into(),
            user: U.into(),
            name: "王小美".into(),
            name_signed: "546L5bCP576O".into(),
            fingerprint: fp(KEY_D),
            until: UNTIL.into(),
            key: Some(aib_cloud::sshkey::valid_ssh_key(KEY_D).unwrap()),
        }
    }

    fn extend() -> Ask {
        Ask {
            key: None,
            until: LATER.into(),
            computer: C2.into(),
            ..add()
        }
    }

    /// Somebody else at the same site.
    fn other() -> Ask {
        Ask {
            user: "u-00000000000000bb".into(),
            name: "林一".into(),
            fingerprint: fp(KEY_B),
            key: Some(aib_cloud::sshkey::valid_ssh_key(KEY_B).unwrap()),
            ..add()
        }
    }

    /// The owner's key at the site already.
    fn site() -> Fake {
        Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
    }

    struct World {
        card: Result<(), &'static str>,
        hostkey: Result<(), &'static str>,
        log_ok: bool,
        logged: RefCell<Vec<String>>,
    }

    impl Default for World {
        fn default() -> World {
            World {
                card: Ok(()),
                hostkey: Ok(()),
                log_ok: true,
                logged: RefCell::default(),
            }
        }
    }

    impl World {
        fn go(&self, f: &mut Fake, d: &Path, op: &str, ask: &Ask) -> Result<(), CmdBad> {
            self.go_with(f, d, op, ask, false, &|| {})
        }

        fn go_with(
            &self,
            f: &mut Fake,
            d: &Path,
            op: &str,
            ask: &Ask,
            busy: bool,
            wait: &dyn Fn(),
        ) -> Result<(), CmdBad> {
            let looks = Looks {
                card: &|| self.card,
                hostkey: &|_| self.hostkey,
                log: &|t, l| {
                    let line = format!("{t} {} {} {} {}", l.member, l.computer, l.action, l.name);
                    self.logged.borrow_mut().push(line);
                    self.log_ok.then_some(()).ok_or(())
                },
            };
            if busy {
                return stopping(d, true, |at| {
                    let (lock, pid) = (at.lock, at.pid);
                    let at = At {
                        lock,
                        op,
                        pid,
                        wait,
                    };
                    let_in(f, &at, &looks, ask)
                });
            }
            // a process of its own, gone at the end
            let pid = 7000 + u32::from(op.as_bytes()[24] - b'0');
            let lock = &lock_paths(d, &[pid]);
            let at = At {
                lock,
                op,
                pid,
                wait,
            };
            let run = std::panic::AssertUnwindSafe(|| let_in(f, &at, &looks, ask));
            let r = std::panic::catch_unwind(run);
            std::fs::remove_dir_all(lock.proc_root.join(pid.to_string())).unwrap();
            r.unwrap_or_else(|e| std::panic::resume_unwind(e))
        }

        /// [`World::go`] killed on the way: the lock and the record stay.
        fn killed(&self, f: &mut Fake, d: &Path, op: &str, ask: &Ask, at: &'static str) {
            f.cut = Some(at);
            let run = std::panic::AssertUnwindSafe(|| self.go(f, d, op, ask));
            assert!(std::panic::catch_unwind(run).is_err(), "reason: not_killed");
            f.cut = None;
            let_signals();
        }
    }

    const OP1: &str = "20261210T000100Z-00000001";
    const OP2: &str = "20261210T000200Z-00000002";
    const OP3: &str = "20261210T000300Z-00000003";

    fn member(f: &Fake) -> Value {
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        r["members"][2].clone()
    }

    fn open_records(d: &Path) -> usize {
        let book = Book::beside(&d.join("host.lock"));
        book.of_tenant("t1").unwrap().len()
    }

    /// How often the key is in the jump file and the container's.
    fn lines_with(f: &Fake, what: &str) -> (usize, usize) {
        let n = |t: &str| t.lines().filter(|l| l.contains(what)).count();
        (n(&f.jump_text()), n(&f.ct.clone().unwrap().join("\n")))
    }

    #[test]
    fn somebody_is_let_in_and_then_for_longer() {
        let (d, w, mut f) = (scratch("people-in"), World::default(), site());
        assert_eq!(w.go(&mut f, &d, OP1, &add()), Ok(()));
        assert_eq!(member(&f)["identity_id"], U);
        assert_eq!(member(&f)["sponsor"], C1);
        assert_eq!(lines_with(&f, KEY_D), (1, 1));
        assert_eq!(lines_with(&f, "202701010000Z"), (2, 2));
        assert_eq!(lines_with(&f, KEY_A), (1, 1), "reason: the_others_stay");
        assert_eq!(w.go(&mut f, &d, OP2, &extend()), Ok(()));
        assert_eq!(member(&f)["sponsor"], C2);
        assert_eq!(member(&f)["keys"][0]["expires"], LATER);
        assert_eq!(lines_with(&f, KEY_D), (1, 1));
        assert_eq!(lines_with(&f, "202702010000Z"), (1, 1));
        assert_eq!(
            *w.logged.borrow(),
            [
                format!("t1 o1 {C1} add 546L5bCP576O"),
                format!("t1 o1 {C2} extend 546L5bCP576O")
            ]
        );
        assert_eq!(open_records(&d), 0);
        assert!(f.unrecorded.is_empty() && f.unheld.is_empty());
        assert!(f.logs[0].contains("action=add site=site1 member=u-00000000000000aa"));
        assert!(!d.join("host.lock").exists());
    }

    /// Each with everything else in order: refused, and nothing is written or logged.
    #[test]
    fn what_is_not_in_order_lets_nobody_in() {
        type Change = fn(&mut World, &mut Fake, &mut Ask);
        let all: [(&str, Change); 10] = [
            ("card_stopped", |w, _, _| w.card = Err("card_stopped")),
            ("hostkey_shared", |w, _, _| {
                w.hostkey = Err("hostkey_shared")
            }),
            ("ct_login_not_ready", |_, f, _| {
                f.login = Err(LoginBad::CtNotReady);
            }),
            ("key_stopped", |_, f, a| {
                f.stopped = Some(format!("7 sshkey t1/{} test\n", a.fingerprint));
            }),
            ("stopped_list", |_, f, _| f.stopped = None),
            ("site_unknown", |_, _, a| a.tenant = "t2".into()),
            ("until_too_far", |_, _, a| {
                a.until = "2027-06-01T00:00:00Z".into()
            }),
            ("until_past", |_, _, a| {
                a.until = "2026-12-09T00:00:00Z".into()
            }),
            ("ct_not_running", |_, f, _| f.ct = None),
            ("legacy_lines", |_, f, _| {
                f.ct = Some(vec![KEY_A.to_owned()])
            }),
        ];
        for (word, change) in all {
            for mut ask in [add(), extend()] {
                let (d, mut w, mut f) = (scratch("people-no"), World::default(), site());
                if ask.key.is_none() {
                    w.go(&mut f, &d, OP1, &add()).unwrap();
                    w.logged.borrow_mut().clear();
                }
                change(&mut w, &mut f, &mut ask);
                let (roster, jump) = (f.roster.clone(), f.jump_text());
                let got = w.go(&mut f, &d, OP2, &ask).unwrap_err();
                let said = match &got {
                    CmdBad::Refused(x) | CmdBad::Unread(x) => x.as_str(),
                    other => panic!("reason: {word} {other:?}"),
                };
                assert_eq!(said, word, "reason: {}", ask.word());
                assert_eq!((&f.roster, f.jump_text()), (&roster, jump), "{word}");
                assert!(w.logged.borrow().is_empty(), "reason: logged {word}");
                assert_eq!(open_records(&d), 0, "{word}");
            }
        }
    }

    #[test]
    fn nobody_is_let_in_unlogged() {
        let (d, mut w, mut f) = (scratch("people-log"), World::default(), site());
        w.log_ok = false;
        let was = f.roster.clone();
        assert_eq!(w.go(&mut f, &d, OP1, &add()), Err(refused("log_unwritten")));
        assert_eq!((f.roster.as_str(), open_records(&d)), (was.as_str(), 0));
        assert_eq!(lines_with(&f, KEY_D), (0, 0));
    }

    #[test]
    fn a_stopped_sponsor_s_person_is_not_let_in_for_longer() {
        let (d, w, mut f) = (scratch("people-held"), World::default(), site());
        w.go(&mut f, &d, OP1, &add()).unwrap();
        f.stopped = Some(format!("7 computer {C2} test\n"));
        // the one that signs is the card's look; the old sponsor is asked here
        assert_eq!(w.go(&mut f, &d, OP2, &extend()), Ok(()));
        let again = Ask {
            until: "2027-02-02T00:00:00Z".into(),
            computer: C1.into(),
            ..extend()
        };
        assert_eq!(w.go(&mut f, &d, OP3, &again), Err(refused("user_held")));
    }

    /// Their computer is on the stopped list and the roster does not say so yet: somebody else let in
    /// at the same site does not bring their line back (afb95 M1 on 78fe03e5e7).
    #[test]
    fn letting_one_in_does_not_bring_back_a_stopped_sponsor_s_person() {
        let (d, w, mut f) = (scratch("people-sponsor"), World::default(), site());
        w.go(&mut f, &d, OP1, &add()).unwrap();
        assert_eq!(lines_with(&f, KEY_D), (1, 1));
        f.stopped = Some(format!("7 computer {C1} test\n"));
        let by_another = Ask {
            computer: C2.into(),
            ..other()
        };
        assert_eq!(w.go(&mut f, &d, OP2, &by_another), Ok(()));
        assert_eq!(lines_with(&f, KEY_B), (1, 1));
        assert_eq!(lines_with(&f, KEY_D), (0, 0), "reason: brought_back");
    }

    /// Killed after the roster: the same person for longer writes all of it, and no record stays.
    #[test]
    fn half_of_it_is_ended_by_letting_them_in_for_longer() {
        for at in ["write_ct", "write_jump"] {
            let (d, w, mut f) = (scratch("people-half"), World::default(), site());
            w.killed(&mut f, &d, OP1, &add(), at);
            assert_eq!((open_records(&d), lines_with(&f, KEY_D).0), (1, 0));
            // somebody else has to wait
            assert_eq!(w.go(&mut f, &d, OP2, &other()), Err(refused("unfinished")));
            assert_eq!(w.go(&mut f, &d, OP3, &extend()), Ok(()), "reason: {at}");
            assert_eq!(lines_with(&f, KEY_D), (1, 1), "reason: {at}");
            assert_eq!(open_records(&d), 0, "reason: {at}");
        }
    }

    /// Killed before its first change: nothing is left to do, and the next one is let in.
    #[test]
    fn one_that_changed_nothing_is_closed_by_the_next() {
        let (d, w, mut f) = (scratch("people-none"), World::default(), site());
        w.killed(&mut f, &d, OP1, &add(), "write_roster");
        assert_eq!(open_records(&d), 1);
        assert_eq!(w.go(&mut f, &d, OP2, &other()), Ok(()));
        assert_eq!((open_records(&d), lines_with(&f, KEY_B)), (0, (1, 1)));
        assert_eq!(lines_with(&f, KEY_D), (0, 0));
    }

    #[test]
    fn a_write_that_fails_is_taken_back() {
        let (d, w, mut f) = (scratch("people-back"), World::default(), site());
        let was = f.roster.clone();
        f.fail = vec!["write_jump"];
        let got = w.go(&mut f, &d, OP1, &add());
        assert_eq!(got, Err(CmdBad::RolledBack("temp_exists".into())));
        assert_eq!((&f.roster, lines_with(&f, KEY_D)), (&was, (0, 0)));
        assert_eq!(done_of(got), Done::Failed("ssh_not_ready"));
    }

    #[test]
    fn a_busy_host_is_waited_for_a_minute() {
        let (d, w, mut f) = (scratch("people-busy"), World::default(), site());
        let n = Cell::new(0);
        let got = w.go_with(&mut f, &d, OP1, &add(), true, &|| n.set(n.get() + 1));
        assert_eq!((got, n.get()), (Err(refused("host_busy")), 60));
        assert!(w.logged.borrow().is_empty());
    }

    #[test]
    fn the_page_is_told_words_it_knows_and_never_done_for_half() {
        let of = |r| done_of(Err(r));
        assert_eq!(done_of(Ok(())), Done::Succeeded(vec![]));
        assert_eq!(of(refused("site_full")), Done::Failed("site_full"));
        assert_eq!(of(refused("jump_account")), Done::Failed("ssh_not_ready"));
        let half = Done::NeedsRecovery("ssh_half_done");
        assert_eq!(of(CmdBad::Stuck("site_full".into())), half);
    }

    /// The admin's key of [`two_keys`] stopped; `logs`: the customer's log can be written.
    fn stopped(f: &mut Fake, d: &Path, fp: &str, logs: bool) -> (Done, Vec<String>) {
        let lines = RefCell::new(Vec::new());
        let ask = Stop {
            tenant: "t1",
            line: Line {
                at: "2026-12-10T00:00:00Z",
                member: "o1",
                computer: C1,
                action: "stop",
                domain: "shop.example.com",
                name: "-",
                fingerprint: fp,
            },
        };
        let log = |t: &str, l: &Line| {
            lines.borrow_mut().push(format!("{t} {}", l.action));
            logs.then_some(()).ok_or(())
        };
        let done = stopping(d, false, |at| stop(f, at, &log, &ask));
        (done, lines.into_inner())
    }

    #[test]
    fn a_stop_is_done_only_when_they_are_out_and_cut() {
        let d = scratch("people-stop");
        let (mut f, _, b) = two_keys();
        let (done, log) = stopped(&mut f, &d, &b.1, true);
        assert_eq!(done, Done::Succeeded(vec![]));
        assert_eq!(log, ["t1 stop"]);
        assert_eq!(lines_with(&f, KEY_B), (0, 0));
        assert_eq!(lines_with(&f, KEY_A), (1, 1));
        assert!(f.stopped.as_ref().unwrap().contains(&b.1));
        // once more: still done
        assert_eq!(stopped(&mut f, &d, &b.1, true).0, done);

        let not_finished = Done::NeedsRecovery("stop_not_finished");
        let d = scratch("people-stop-line");
        let (mut f, _, b) = two_keys();
        f.fail = vec!["take_out"];
        assert_eq!(stopped(&mut f, &d, &b.1, true).0, not_finished);

        let d = scratch("people-stop-cut");
        let (mut f, _, b) = two_keys();
        f.fail = vec!["cut"];
        let cut = Done::NeedsRecovery("stop_not_cut");
        assert_eq!(stopped(&mut f, &d, &b.1, true).0, cut);
        assert_eq!(lines_with(&f, KEY_B).0, 0);
        f.fail.clear();
        assert_eq!(stopped(&mut f, &d, &b.1, true).0, done, "reason: again");

        let d = scratch("people-stop-list");
        let (mut f, _, b) = two_keys();
        f.stopped = None;
        assert_eq!(stopped(&mut f, &d, &b.1, true).0, not_finished);
        assert_eq!(lines_with(&f, KEY_B).0, 0, "reason: held_back_by_the_list");

        let d = scratch("people-stop-log");
        let (mut f, _, b) = two_keys();
        assert_eq!(stopped(&mut f, &d, &b.1, false).0, not_finished);
        assert_eq!(
            lines_with(&f, KEY_B),
            (0, 0),
            "reason: held_back_by_the_log"
        );
    }

    #[test]
    fn a_key_the_customer_does_not_have_is_not_stopped() {
        let (d, (mut f, ..)) = (scratch("people-stop-who"), two_keys());
        let (done, log) = stopped(&mut f, &d, &fp(KEY_D), true);
        assert_eq!(done, Done::Failed("user_unknown"));
        assert!(log.is_empty() && f.stopped.unwrap().is_empty());
    }
}
