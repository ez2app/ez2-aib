// SPDX-License-Identifier: Apache-2.0
//! Shutting customers' own SSH keys out of their sites at once (DESIGN-stop-computer-member r3 §4
//! steps 3 and 4, §5a; DESIGN-stop-ADD-sshuser r4 §3): without the host lock, which another
//! operation may hold for minutes. Cleaning up (roster, container files, hop) comes after, under
//! the host lock, and is not here.
//!
//! 1. the keys go on the stopped list;
//! 2. at **every** site of the tenant, not only at those the roster names (an add that was killed
//!    half-way left a line no roster knows), under the jump files' lock: what is to be cut is
//!    written down ([`crate::stopowed`]), then the lines are taken out;
//! 3. the connections open there are cut, and once more two seconds later, for the one that had
//!    its key accepted and no process yet; then the debt is paid.
//!
//! Another tenant's site is never touched, whatever keys its file holds: a public key is public.
//! Nothing stops half-way: what fails is said and the rest is still done.
//!
//! Cutting ends everybody's connections at that site, and the timer comes every minute. So a site
//! is cut when its record says so, and not whether the line is still there. Every site has a record
//! before a key is blocked: on a key that was on the list before this run, a site without one may
//! have lost its line and not its connections, and is cut once.
//!
//! A line that cannot be taken out: the site is cut the first time, then every ten minutes at most,
//! and always again once the line is out.
//! Linux host only; nothing here is for Windows.

use crate::jumpfile::JumpLock;
use crate::stopmarks::Stage;
use crate::stopowed::{self, Cause, Of, Places, Seen, Wide};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The jump files' lock as a stop gets it.
pub struct Jump {
    /// The lock; the one in memory when the files' own could not be opened; `None` without either.
    pub lock: Option<JumpLock>,
    /// Why it is not the files' own: an add may write at the same moment, so nothing is done.
    pub word: Option<&'static str>,
}

/// The host as a stop of keys sees it. None of these takes the host lock.
pub trait KeyStopHost {
    /// Whether the key is on the stopped list; also when the list cannot be read.
    fn listed(&self, tenant: &str, key: &str) -> bool;
    /// Puts the keys on the stopped list, read back; those already there stay as they are.
    fn list_keys(&mut self, tenant: &str, keys: &[String], why: &str) -> Result<(), String>;
    /// The site code of every jump account.
    fn accounts(&self) -> Result<Vec<String>, String>;
    /// The tenant of a site that has a record; `Ok(None)` when it has none.
    fn tenant_of(&self, site: &str) -> Result<Option<String>, String>;
    /// The fingerprints in the site's jump file.
    fn keys_at(&self, site: &str) -> Result<Vec<String>, String>;
    /// `Err` when another writer keeps it.
    fn jump(&self) -> Result<Jump, String>;
    /// Takes the lines of `keys` out of the site's jump file, read back; answers the keys whose
    /// lines went.
    fn take_out(&mut self, jump: &Jump, site: &str, keys: &[String])
        -> Result<Vec<String>, String>;
    /// Ends the connections of the site's jump account; `Ok` once those are gone.
    fn cut(&mut self, site: &str) -> Result<(), String>;
    /// The two seconds between the two cuts.
    fn pause(&mut self);
    /// Unix seconds.
    fn now(&self) -> u64;
    /// Where the records of [`crate::stopowed`] are: on the disk, in memory.
    fn owed_at(&self) -> (PathBuf, PathBuf);
    fn key_at(&self, stage: Stage, tenant: &str, key: &str) -> bool;
    fn set_key(&mut self, stage: Stage, tenant: &str, key: &str) -> bool;
}

/// One thing that was not done: a key may still get in, or the next run could not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// The key's fingerprint; `None` when it is about all of them.
    pub key: Option<String>,
    /// The site; `None` when it is about no one site.
    pub site: Option<String>,
    pub word: String,
}

/// What one run stops.
struct Run<'a> {
    at: Places<'a>,
    now: u64,
    tenant: &'a str,
    keys: &'a [String],
    named: &'a BTreeMap<String, BTreeSet<String>>,
    /// Those on the list before this run.
    again: &'a BTreeSet<String>,
}

/// A site to be cut.
struct ToCut {
    /// For which keys, with the debt as it was seen; `None` when it could not be written.
    debts: Vec<(Cause, Option<Seen>)>,
    /// Its lines could not be taken out: who is cut may be back, so nothing is paid.
    stays: bool,
}

/// A debt that can be written in neither place is cut in every tenth minute only, not by every run.
pub(crate) const UNWRITTEN_MINUTES: u64 = 10;

/// Shuts `keys` out of every site of `tenant`. `named`: for each key, the sites its source file or
/// the roster says it is at (cut even when the file there has no line of it any more).
///
/// A key with nothing left gets its `blocked` mark and is passed over next time. An empty answer
/// means all of them are blocked.
pub fn block(
    host: &mut dyn KeyStopHost,
    tenant: &str,
    keys: &[String],
    named: &BTreeMap<String, BTreeSet<String>>,
    why: &str,
) -> Vec<Left> {
    let mut left: Vec<Left> = Vec::new();
    if keys.is_empty() {
        return left;
    }
    let again: BTreeSet<String> = keys
        .iter()
        .filter(|k| host.listed(tenant, k))
        .cloned()
        .collect();
    // taking access away does not wait for the record of it
    if let Err(w) = host.list_keys(tenant, keys, why) {
        left.push(all(None, w));
    }
    let keys: Vec<String> = keys
        .iter()
        .filter(|k| !host.key_at(Stage::Blocked, tenant, k))
        .cloned()
        .collect();
    if keys.is_empty() {
        return left;
    }
    let mut sites: BTreeSet<String> = keys
        .iter()
        .filter_map(|k| named.get(k))
        .flatten()
        .cloned()
        .collect();
    match host.accounts() {
        Ok(a) => sites.extend(a),
        Err(w) => left.push(all(None, w)),
    }

    let (disk, run) = host.owed_at();
    let run = Run {
        at: Places {
            disk: &disk,
            run: &run,
        },
        now: host.now(),
        tenant,
        keys: &keys,
        named,
        again: &again,
    };
    // every line goes first, then each site is cut once for all its keys
    let mut to_cut: BTreeMap<String, ToCut> = BTreeMap::new();
    for site in &sites {
        if let Some(c) = lines_out(host, &run, site, &mut left) {
            to_cut.insert(site.clone(), c);
        }
    }
    let mut failed: BTreeMap<&String, String> = BTreeMap::new();
    for round in 0..2 {
        if round == 1 && !to_cut.is_empty() {
            host.pause();
        }
        for site in to_cut.keys() {
            if let Err(w) = host.cut(site) {
                failed.insert(site, w);
            }
        }
    }
    for (site, c) in &to_cut {
        match failed.get(site) {
            Some(w) => left.extend(c.debts.iter().map(|(k, _)| one(k, site, w))),
            // who cannot be told when it was cut is cut again
            None if c.stays => {
                stopowed::set_stuck(run.at, site, run.now);
            }
            None => pay(host, &run, site, &c.debts, &mut left),
        }
    }

    for key in &keys {
        let open = left.iter().any(|l| l.key.as_ref().is_none_or(|k| k == key));
        if !open && !host.set_key(Stage::Blocked, tenant, key) {
            left.push(Left {
                key: Some(key.clone()),
                site: None,
                word: UNWRITTEN.to_owned(),
            });
        }
    }
    left
}

pub(crate) const UNWRITTEN: &str = "mark_unwritten";

fn all(site: Option<&str>, word: String) -> Left {
    Left {
        key: None,
        site: site.map(str::to_owned),
        word,
    }
}

fn one(cause: &Cause, site: &str, word: &str) -> Left {
    Left {
        key: match cause {
            Cause::SshKey(k) => Some(k.clone()),
            _ => None,
        },
        site: Some(site.to_owned()),
        word: word.to_owned(),
    }
}

/// The site is cut: what was owed there when its lines went is paid.
fn pay(
    host: &dyn KeyStopHost,
    run: &Run,
    site: &str,
    debts: &[(Cause, Option<Seen>)],
    left: &mut Vec<Left>,
) {
    let jump = host.jump();
    for (cause, debt) in debts {
        let of = Of {
            tenant: run.tenant,
            site,
            cause,
        };
        let word = match (&jump, debt) {
            (Err(w), _) => w,
            (Ok(Jump { lock: Some(l), .. }), Some(d)) if stopowed::pay(l, run.at, of, d) => {
                continue
            }
            _ => UNWRITTEN,
        };
        left.push(one(cause, site, word));
    }
}

/// One site: what is owed there written down, then its lines of the keys out. `None` when it is not
/// to be cut: another tenant's, none of the keys, or cut a moment ago with the line still there.
fn lines_out(
    host: &mut dyn KeyStopHost,
    run: &Run,
    site: &str,
    left: &mut Vec<Left>,
) -> Option<ToCut> {
    match host.tenant_of(site) {
        Ok(Some(t)) if t == run.tenant => {}
        Ok(Some(_)) => return None,
        // whose it is cannot be told: its lines are not ours to take out, but it may be the tenant's
        Err(w) => {
            left.push(all(Some(site), w));
            return None;
        }
        // a site taken away has no file, or nobody in it
        Ok(None) => {
            match host.keys_at(site) {
                Ok(k) if k.is_empty() => {}
                Ok(_) => left.push(all(Some(site), "site_unknown".to_owned())),
                Err(w) => left.push(all(Some(site), w)),
            }
            return None;
        }
    }
    let jump = host.jump();
    let lock = jump.as_ref().ok().and_then(|j| j.lock.as_ref());
    // under the lock: an add that looked at the list before the keys were on it has ended
    let there = host.keys_at(site);
    let mut debts: Vec<(Cause, Option<Seen>)> = Vec::new();
    for key in run.keys {
        let cause = Cause::SshKey(key.clone());
        let of = Of {
            tenant: run.tenant,
            site,
            cause: &cause,
        };
        let has_line = there.as_ref().map_or(true, |t| t.contains(key));
        let again = run.again.contains(key);
        let old = stopowed::seen(run.at, of);
        let owes = match &old {
            Some(s) => s.due,
            None => again || run.named.get(key).is_some_and(|s| s.contains(site)),
        };
        if !has_line && !owes {
            let written =
                old.is_some() || lock.is_none_or(|l| stopowed::none_owed(l, run.at, of, run.now));
            if !written {
                left.push(one(&cause, site, UNWRITTEN));
            }
            continue;
        }
        let debt = match (old, lock) {
            (Some(s), _) if s.due => Some(s),
            (_, Some(l)) => stopowed::owe(l, run.at, of, Wide::Unproven, has_line, run.now).ok(),
            (_, None) => None,
        };
        let its_minute = (run.now / 60).is_multiple_of(UNWRITTEN_MINUTES);
        if debt.is_none() && !has_line && again && !its_minute {
            left.push(one(&cause, site, UNWRITTEN));
            continue;
        }
        debts.push((cause, debt));
    }
    let gone = match &jump {
        Ok(j) => host.take_out(j, site, run.keys).map(|g| (g, j.word)),
        Err(w) => Err(w.clone()),
    };
    let stays = match gone {
        Ok((gone, word)) => {
            stopowed::not_stuck(run.at, site);
            if let Some(w) = word {
                left.push(all(Some(site), w.to_owned()));
            }
            // without the files' own lock an add may have come in between
            for cause in gone.into_iter().map(Cause::SshKey) {
                if !debts.iter().any(|d| d.0 == cause) {
                    debts.push((cause, None));
                }
            }
            false
        }
        Err(w) => {
            left.push(all(Some(site), w));
            true
        }
    };
    let waits = stays && stopowed::waits(run.at, site, run.now);
    (!debts.is_empty() && !waits).then_some(ToCut { debts, stays })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{short_wait, Scratch, FP_A as A, FP_B as B};
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::path::Path;

    /// A tenth minute.
    const T0: u64 = 1_800_000_000;

    /// A host in memory, what is owed in real files. At the step `dies` the program is killed.
    struct Fake {
        d: Scratch,
        now: u64,
        listed: BTreeSet<String>,
        tenants: BTreeMap<String, &'static str>,
        files: RefCell<BTreeMap<String, Vec<String>>>,
        /// The connections open at a site, by the key they came in with.
        open: RefCell<BTreeMap<String, Vec<String>>>,
        blocked: BTreeSet<String>,
        /// How often each site was cut.
        times: BTreeMap<String, usize>,
        pauses: usize,
        /// Comes in at the first cut of the site, its key accepted before the line went.
        late: Option<(String, String)>,
        /// An add that had looked at the list too early: in the file once the lock is had; without
        /// the files' own lock, only as the lines are taken out.
        racing: RefCell<Option<(String, String)>>,
        fails: BTreeSet<String>,
        steps: Cell<usize>,
        dies: Option<usize>,
    }

    impl Fake {
        /// `t-a` has two sites, `t-b` one; everybody's file holds both keys, each with an open line.
        fn new() -> Fake {
            let d = Scratch::new("stopkeys");
            fs::create_dir(d.0.join("disk")).unwrap();
            let mut f = Fake {
                d,
                now: T0,
                listed: BTreeSet::new(),
                tenants: BTreeMap::new(),
                files: RefCell::default(),
                open: RefCell::default(),
                blocked: BTreeSet::new(),
                times: BTreeMap::new(),
                pauses: 0,
                late: None,
                racing: RefCell::default(),
                fails: BTreeSet::new(),
                steps: Cell::new(0),
                dies: None,
            };
            for (s, t) in [("a1", "t-a"), ("a2", "t-a"), ("b1", "t-b")] {
                f.tenants.insert(s.to_owned(), t);
                f.file(s, &[A, B]);
                f.online(s, &[A, B]);
            }
            f
        }

        fn file(&self, site: &str, keys: &[&str]) {
            let keys = keys.iter().map(|k| (*k).to_owned()).collect();
            self.files.borrow_mut().insert(site.to_owned(), keys);
        }

        fn online(&self, site: &str, keys: &[&str]) {
            let keys = keys.iter().map(|k| (*k).to_owned()).collect();
            self.open.borrow_mut().insert(site.to_owned(), keys);
        }

        fn step(&self) {
            self.steps.set(self.steps.get() + 1);
            if self.dies == Some(self.steps.get()) {
                std::panic::resume_unwind(Box::new("killed"));
            }
        }

        fn fails(&self, what: &str) -> Result<(), String> {
            if self.fails.contains(what) {
                return Err(format!("{what}_failed"));
            }
            Ok(())
        }

        fn race(&self) {
            if let Some((s, k)) = self.racing.take() {
                self.files.borrow_mut().get_mut(&s).unwrap().push(k.clone());
                self.open.borrow_mut().get_mut(&s).unwrap().push(k);
            }
        }

        fn inside(&self, site: &str, key: &str) -> bool {
            let has = |m: &RefCell<BTreeMap<String, Vec<String>>>| {
                m.borrow()[site].iter().any(|k| k == key)
            };
            has(&self.files) || has(&self.open)
        }

        fn cuts(&self, site: &str) -> usize {
            self.times.get(site).copied().unwrap_or(0)
        }

        fn owed(&self, site: &str, key: &str) -> Option<Seen> {
            let (disk, run) = self.owed_at();
            let at = Places {
                disk: &disk,
                run: &run,
            };
            let of = Of {
                tenant: "t-a",
                site,
                cause: &Cause::SshKey(key.to_owned()),
            };
            stopowed::seen(at, of)
        }
    }

    impl KeyStopHost for Fake {
        fn listed(&self, _t: &str, key: &str) -> bool {
            self.listed.contains(key)
        }
        fn list_keys(&mut self, _t: &str, keys: &[String], _why: &str) -> Result<(), String> {
            self.step();
            self.fails("list")?;
            self.listed.extend(keys.iter().cloned());
            Ok(())
        }
        fn accounts(&self) -> Result<Vec<String>, String> {
            self.fails("accounts")?;
            Ok(self.files.borrow().keys().cloned().collect())
        }
        fn tenant_of(&self, site: &str) -> Result<Option<String>, String> {
            self.fails(&format!("record {site}"))?;
            Ok(self.tenants.get(site).map(|t| (*t).to_owned()))
        }
        fn keys_at(&self, site: &str) -> Result<Vec<String>, String> {
            Ok(self.files.borrow().get(site).cloned().unwrap_or_default())
        }
        fn jump(&self) -> Result<Jump, String> {
            self.step();
            self.fails("jump")?;
            let word = self.fails("own lock").err().map(|_| "jump_lock");
            if word.is_none() {
                self.race();
            }
            let lock = JumpLock::take(&self.d.0, &short_wait).ok();
            Ok(Jump { lock, word })
        }
        fn take_out(
            &mut self,
            _jump: &Jump,
            site: &str,
            keys: &[String],
        ) -> Result<Vec<String>, String> {
            self.step();
            self.fails(&format!("file {site}"))?;
            self.race();
            let mut files = self.files.borrow_mut();
            let (gone, kept) = files[site].iter().cloned().partition(|k| keys.contains(k));
            files.insert(site.to_owned(), kept);
            Ok(gone)
        }
        fn cut(&mut self, site: &str) -> Result<(), String> {
            self.step();
            self.fails(&format!("cut {site}"))?;
            *self.times.entry(site.to_owned()).or_default() += 1;
            self.online(site, &[]);
            if self.late.as_ref().is_some_and(|l| l.0 == site) {
                let (s, k) = self.late.take().unwrap();
                self.online(&s, &[&k]);
            }
            Ok(())
        }
        fn pause(&mut self) {
            self.pauses += 1;
        }
        fn now(&self) -> u64 {
            self.now
        }
        fn owed_at(&self) -> (PathBuf, PathBuf) {
            (self.d.0.join("disk"), self.d.0.join("run"))
        }
        fn key_at(&self, _s: Stage, _t: &str, key: &str) -> bool {
            self.blocked.contains(key)
        }
        fn set_key(&mut self, stage: Stage, _t: &str, key: &str) -> bool {
            self.step();
            assert_eq!(stage, Stage::Blocked);
            self.blocked.insert(key.to_owned())
        }
    }

    fn run(f: &mut Fake, keys: &[&str]) -> Vec<Left> {
        let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
        block(f, "t-a", &keys, &BTreeMap::new(), "ticket-1")
    }

    /// Runs until it is killed at step `n`; `false` when it ended before.
    fn killed_at(f: &mut Fake, n: usize, named: &BTreeMap<String, BTreeSet<String>>) -> bool {
        f.steps.set(0);
        f.dies = Some(n);
        let go = std::panic::AssertUnwindSafe(|| block(f, "t-a", &[A.to_owned()], named, "t-1"));
        let killed = std::panic::catch_unwind(go).is_err();
        f.dies = None;
        killed
    }

    fn about(site: &str, word: &str) -> Left {
        one(&Cause::SshKey(A.to_owned()), site, word)
    }

    /// Nothing of `t-a`'s can be written below `dir`, as on a full disk; what is there still reads.
    fn full(dir: &Path) {
        for site in ["a1", "a2"] {
            let temp = format!("owed/t-a/{site}/.new-{}/x", std::process::id());
            fs::create_dir_all(dir.join(temp)).unwrap();
        }
    }

    #[test]
    fn a_key_is_out_of_every_site_of_its_tenant_and_of_no_other() {
        let mut f = Fake::new();
        assert_eq!(run(&mut f, &[A]), vec![]);
        for s in ["a1", "a2"] {
            assert!(!f.inside(s, A), "reason: still_in {s}");
            assert_eq!(f.keys_at(s).unwrap(), [B], "reason: another_key_taken {s}");
        }
        assert!(f.inside("b1", A), "reason: other_tenant_touched");
        assert_eq!(f.cuts("b1"), 0, "reason: other_tenant_cut");
        assert!(f.listed.contains(A) && f.blocked.contains(A));
        assert!(!f.blocked.contains(B));
    }

    /// And it has a record all the same: the next run knows that there was nothing.
    #[test]
    fn a_site_of_the_tenant_without_the_key_is_not_cut() {
        let mut f = Fake::new();
        f.file("a2", &[B]);
        f.online("a2", &[B]);
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert_eq!(f.cuts("a2"), 0, "reason: site_without_key_cut");
        assert!(f.owed("a2", A).unwrap().nothing());
        let paid = f.owed("a1", A).unwrap();
        assert!(!paid.due && !paid.nothing(), "reason: cut_and_not_paid");
        f.blocked.clear();
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert_eq!((f.cuts("a1"), f.cuts("a2")), (2, 0), "reason: cut_again");
    }

    #[test]
    fn two_keys_cut_a_site_once_and_again_after_the_pause() {
        let mut f = Fake::new();
        f.late = Some(("a1".to_owned(), A.to_owned()));
        assert_eq!(run(&mut f, &[A, B]), vec![]);
        assert!(!f.inside("a1", A), "reason: late_connection_stays");
        assert_eq!((f.cuts("a1"), f.pauses), (2, 1), "reason: cut_per_key");
    }

    /// With the roster naming the sites, and with nothing but the list to go by.
    #[test]
    fn killed_at_any_step_the_next_run_ends_the_same() {
        let sites = BTreeSet::from(["a1".to_owned(), "a2".to_owned()]);
        for named in [
            BTreeMap::new(),
            BTreeMap::from([(A.to_owned(), sites.clone())]),
        ] {
            let mut died = 0;
            for n in 1.. {
                let mut f = Fake::new();
                if !killed_at(&mut f, n, &named) {
                    break;
                }
                died = n;
                let left = block(&mut f, "t-a", &[A.to_owned()], &named, "t-1");
                assert_eq!(left, vec![], "died at {n}");
                for s in ["a1", "a2"] {
                    assert!(!f.inside(s, A), "reason: still_in {s}, died at {n}");
                }
                assert!(f.blocked.contains(A), "reason: not_blocked, died at {n}");
            }
            assert!(died > 10, "{died}");
        }
    }

    /// Cut the first time, then every ten minutes, and always once the line went.
    #[test]
    fn a_line_that_stays_has_its_site_cut_every_ten_minutes() {
        let mut f = Fake::new();
        f.fails.insert("file a1".to_owned());
        for minute in 0..10 {
            f.now = T0 + minute * 60;
            let left = run(&mut f, &[A]);
            assert_eq!(left, [all(Some("a1"), "file a1_failed".to_owned())]);
            assert_eq!(f.cuts("a1"), 2, "reason: cut_at_minute_{minute}");
        }
        assert!(!f.inside("a2", A), "reason: stopped_at_first_failure");
        assert_eq!(f.cuts("a2"), 2, "reason: cut_again_by_the_timer");
        assert!(!f.blocked.contains(A), "reason: blocked_with_a_line_left");
        assert!(f.owed("a1", A).unwrap().due, "reason: paid_with_the_line");
        f.now = T0 + 600;
        run(&mut f, &[A]);
        assert_eq!(f.cuts("a1"), 4, "reason: not_cut_after_ten_minutes");
        // back in right after; the line goes a minute later
        f.online("a1", &[A]);
        f.fails.clear();
        f.now += 60;
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert!(!f.inside("a1", A), "reason: waited_with_the_line_gone");
        assert!(f.blocked.contains(A));
    }

    #[test]
    fn a_connection_that_stays_is_said_and_tried_again() {
        let mut f = Fake::new();
        f.fails.insert("cut a1".to_owned());
        assert_eq!(
            run(&mut f, &[A]),
            [about("a1", "cut a1_failed")],
            "reason: uncut_not_said"
        );
        assert!(!f.blocked.contains(A));
        f.fails.clear();
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert!(!f.inside("a1", A), "reason: uncut_forgotten");
    }

    #[test]
    fn an_unwritten_list_does_not_keep_the_key_in() {
        let mut f = Fake::new();
        f.fails.insert("list".to_owned());
        assert_eq!(run(&mut f, &[A]), [all(None, "list_failed".to_owned())]);
        assert!(!f.inside("a1", A), "reason: waited_for_the_list");
        assert!(!f.blocked.contains(A), "reason: blocked_but_not_listed");
    }

    /// The disk full: what is owed is in memory, so a run killed there is ended by the next one, and
    /// nobody is cut twice for it.
    #[test]
    fn a_full_disk_keeps_nobody_in_and_cuts_once() {
        for n in 1.. {
            let mut f = Fake::new();
            full(&f.d.0.join("disk"));
            if !killed_at(&mut f, n, &BTreeMap::new()) {
                assert!(n > 10, "{n}");
                break;
            }
            run(&mut f, &[A]);
            for s in ["a1", "a2"] {
                assert!(!f.inside(s, A), "reason: still_in {s}, died at {n}");
            }
        }
        let mut f = Fake::new();
        full(&f.d.0.join("disk"));
        for minute in 0..12 {
            f.now = T0 + minute * 60;
            f.blocked.clear();
            run(&mut f, &[A]);
            assert_eq!(f.cuts("a1"), 2, "reason: cut_again_at_{minute}");
        }
    }

    /// Neither place: shut out and cut by this run, said, never blocked; the timer cuts in every
    /// tenth minute, not in each.
    #[test]
    fn what_is_written_nowhere_is_said_and_not_cut_every_minute() {
        let mut f = Fake::new();
        full(&f.d.0.join("disk"));
        full(&f.d.0.join("run"));
        let both = [about("a1", UNWRITTEN), about("a2", UNWRITTEN)];
        assert_eq!(run(&mut f, &[A]), both, "reason: unwritten_not_said");
        assert!(!f.inside("a1", A) && !f.inside("a2", A));
        for minute in 1..10 {
            f.now = T0 + minute * 60;
            assert_eq!(run(&mut f, &[A]), both);
        }
        assert_eq!(f.cuts("a1"), 2, "reason: cut_every_minute");
        f.online("a1", &[A]);
        f.now = T0 + 600;
        assert_eq!(run(&mut f, &[A]), both);
        assert!(!f.inside("a1", A), "reason: never_cut_again");
        assert!(!f.blocked.contains(A), "reason: blocked_without_a_record");
    }

    /// A site without the key needs its record too.
    #[test]
    fn a_site_whose_record_is_not_written_is_said() {
        let mut f = Fake::new();
        f.file("a2", &[B]);
        full(&f.d.0.join("disk"));
        full(&f.d.0.join("run"));
        let left = run(&mut f, &[A]);
        assert!(
            left.contains(&about("a2", UNWRITTEN)),
            "reason: no_record_not_said {left:?}"
        );
        assert_eq!(f.cuts("a2"), 0);
    }

    /// With the lock in memory everything is taken out, cut and paid, and it is still not done.
    #[test]
    fn without_the_files_own_lock_it_is_never_done() {
        let mut f = Fake::new();
        f.fails.insert("own lock".to_owned());
        let left = run(&mut f, &[A]);
        let want = ["a1", "a2"].map(|s| all(Some(s), "jump_lock".to_owned()));
        assert_eq!(left, want, "reason: other_lock_not_said");
        assert!(!f.inside("a1", A) && !f.inside("a2", A));
        assert!(!f.blocked.contains(A));
        f.fails.clear();
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert_eq!(f.cuts("a1"), 2, "reason: paid_and_cut_again");
    }

    /// Under the files' own lock it is seen; without it, as the lines go, and that is never done.
    #[test]
    fn a_line_an_add_wrote_meanwhile_goes_too() {
        for own in [true, false] {
            let mut f = Fake::new();
            f.file("a1", &[]);
            f.online("a1", &[]);
            f.racing = RefCell::new(Some(("a1".to_owned(), A.to_owned())));
            if !own {
                f.fails.insert("own lock".to_owned());
            }
            let left = run(&mut f, &[A]);
            assert!(!f.inside("a1", A), "reason: racing_add_stays {own}");
            assert_eq!(left.is_empty(), own, "{left:?}");
            assert_eq!(f.blocked.contains(A), own, "reason: done_without_the_lock");
        }
    }

    /// Another writer keeps the lock: nothing is taken out, who is in is cut once.
    #[test]
    fn a_lock_not_to_be_had_is_a_line_that_stays() {
        let mut f = Fake::new();
        f.fails.insert("jump".to_owned());
        for _ in 0..3 {
            assert_eq!(run(&mut f, &[A]).len(), 2);
        }
        assert_eq!((f.cuts("a1"), f.cuts("a2")), (2, 2));
        assert!(!f.blocked.contains(A));
        f.online("a1", &[A]);
        f.fails.clear();
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert!(!f.inside("a1", A) && f.blocked.contains(A));
    }

    /// A record that cannot be read may be the tenant's, and so may a file without one; a site taken
    /// away has neither.
    #[test]
    fn a_site_that_may_be_the_tenants_is_said() {
        let mut f = Fake::new();
        f.file("b1", &[B]);
        f.fails.insert("record b1".to_owned());
        for _ in 0..2 {
            let left = run(&mut f, &[A]);
            let want = [all(Some("b1"), "record b1_failed".to_owned())];
            assert_eq!(left, want, "reason: unread_record_not_said");
        }
        assert_eq!(f.cuts("b1"), 0, "reason: unknown_site_touched");
        f.fails.clear();
        f.tenants.remove("b1");
        let left = run(&mut f, &[A]);
        assert_eq!(left, [all(Some("b1"), "site_unknown".to_owned())]);
        f.file("b1", &[]);
        assert_eq!(run(&mut f, &[A]), vec![], "reason: never_done");
    }

    #[test]
    fn a_named_site_is_cut_once_though_its_line_is_gone() {
        let mut f = Fake::new();
        f.file("a1", &[]);
        let named = BTreeMap::from([(
            A.to_owned(),
            BTreeSet::from(["a1".to_owned(), "gone".to_owned()]),
        )]);
        for _ in 0..3 {
            f.blocked.clear();
            let left = block(&mut f, "t-a", &[A.to_owned()], &named, "ticket-1");
            assert_eq!(left, vec![]);
        }
        assert!(!f.inside("a1", A), "reason: named_site_not_cut");
        assert_eq!(f.cuts("a1"), 2, "reason: named_site_cut_again");
    }

    #[test]
    fn without_the_accounts_the_named_sites_are_still_done() {
        let mut f = Fake::new();
        f.fails.insert("accounts".to_owned());
        let named = BTreeMap::from([(A.to_owned(), BTreeSet::from(["a1".to_owned()]))]);
        assert_eq!(
            block(&mut f, "t-a", &[A.to_owned()], &named, "ticket-1"),
            [all(None, "accounts_failed".to_owned())]
        );
        assert!(!f.inside("a1", A), "reason: named_site_not_done");
        assert!(!f.blocked.contains(A));
    }

    #[test]
    fn a_blocked_key_is_passed_over() {
        let mut f = Fake::new();
        assert_eq!(run(&mut f, &[A]), vec![]);
        // not even looked for: a file that cannot be written now says nothing about this key
        f.fails.insert("file a1".to_owned());
        assert_eq!(run(&mut f, &[A]), vec![], "reason: blocked_key_done_again");
        assert_eq!(f.cuts("a1"), 2, "reason: blocked_key_cut_again");
        // another key is not passed over with it
        assert_eq!(run(&mut f, &[A, B]).len(), 1);
    }
}
