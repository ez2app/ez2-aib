// SPDX-License-Identifier: Apache-2.0
//! Shutting customers' own SSH keys out of their sites at once (DESIGN-stop-computer-member r3 §4
//! steps 3 and 4, §5a): without the host lock, which another operation may hold for minutes.
//! Cleaning up (roster, container files, hop) comes after, under the host lock, and is not here.
//!
//! 1. the keys go on the stopped list;
//! 2. their lines are taken out of the jump file of **every** site of the tenant, not only of
//!    those the roster names: an add that was killed half-way left a line no roster knows;
//! 3. the connections open there are cut, and once more two seconds later, for the one that had
//!    its key accepted and no process yet.
//!
//! Another tenant's site is never touched, whatever keys its file holds: a public key is public.
//! Nothing stops half-way: what fails is said and the rest is still done.
//!
//! Cutting ends everybody's connections at that site, and the timer comes every minute. So a site
//! is cut for a key once, which the mark says ([`crate::stopmarks`]), and not whether the line is
//! still there: killed between the two, the next run still cuts.
//! Linux host only; nothing here is for Windows.

use crate::stopmarks::{Cut, Stage};
use std::collections::{BTreeMap, BTreeSet};

/// The host as a stop of keys sees it. None of these takes the host lock.
pub trait KeyStopHost {
    /// Puts the keys on the stopped list, read back; those already there stay as they are.
    fn list_keys(&mut self, tenant: &str, keys: &[String], why: &str) -> Result<(), String>;
    /// The site code of every jump account.
    fn accounts(&self) -> Result<Vec<String>, String>;
    /// The tenant of a site that has a record; `Ok(None)` when it has none.
    fn tenant_of(&self, site: &str) -> Result<Option<String>, String>;
    /// The fingerprints in the site's jump file.
    fn keys_at(&self, site: &str) -> Result<Vec<String>, String>;
    /// Takes the lines of `keys` out of the site's jump file, read back; answers the keys whose
    /// lines went. Under the jump files' lock, so it is asked for even when [`Self::keys_at`] saw
    /// none: an add that looked at the list before the keys were on it may be writing.
    fn take_out(&mut self, site: &str, keys: &[String]) -> Result<Vec<String>, String>;
    /// Ends the connections of the site's jump account; `Ok` once those are gone.
    fn cut(&mut self, site: &str) -> Result<(), String>;
    /// The two seconds between the two cuts.
    fn pause(&mut self);
    fn cut_at(&self, tenant: &str, key: &str, site: &str) -> Option<Cut>;
    fn set_cut(&mut self, tenant: &str, key: &str, site: &str, cut: Cut) -> bool;
    /// Every site with such a mark for the key; `None` when they cannot be read.
    fn cut_sites(&self, tenant: &str, key: &str) -> Option<Vec<String>>;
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

    // every line goes first, then each site is cut once for all its keys
    let mut to_cut: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for site in &sites {
        if let Some(due) = lines_out(host, tenant, &keys, named, site, &mut left) {
            to_cut.insert(site.clone(), due);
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
    for (site, due) in &to_cut {
        for key in due {
            let word = match failed.get(site) {
                Some(w) => w.clone(),
                None if host.set_cut(tenant, key, site, Cut::Done) => continue,
                None => "mark_unwritten".to_owned(),
            };
            left.push(one(key, site, word));
        }
    }

    for key in &keys {
        let open = left.iter().any(|l| l.key.as_ref().is_none_or(|k| k == key));
        if !open && !host.set_key(Stage::Blocked, tenant, key) {
            left.push(Left {
                key: Some(key.clone()),
                site: None,
                word: "mark_unwritten".to_owned(),
            });
        }
    }
    left
}

fn all(site: Option<&str>, word: String) -> Left {
    Left {
        key: None,
        site: site.map(str::to_owned),
        word,
    }
}

fn one(key: &str, site: &str, word: String) -> Left {
    Left {
        key: Some(key.to_owned()),
        site: Some(site.to_owned()),
        word,
    }
}

/// One site: its lines of `keys` out. Answers the keys it is now to be cut for, `None` when it is
/// not to be cut (another tenant's, none of the keys, or a line that is still there: who is cut
/// would be back at once, and everybody else there would be cut every minute).
fn lines_out(
    host: &mut dyn KeyStopHost,
    tenant: &str,
    keys: &[String],
    named: &BTreeMap<String, BTreeSet<String>>,
    site: &str,
    left: &mut Vec<Left>,
) -> Option<Vec<String>> {
    let whose = host.tenant_of(site);
    if matches!(&whose, Ok(Some(t)) if t != tenant) {
        return None;
    }
    let there = host.keys_at(site);
    let mine = matches!(whose, Ok(Some(_)));
    if !mine {
        // whose site it is cannot be told: its lines are not ours to take out, but one of these
        // keys in there is said (a site taken away has no file, or none of them in it)
        let word = whose.err().unwrap_or_else(|| "site_unknown".to_owned());
        match there {
            Ok(there) => left.extend(
                keys.iter()
                    .filter(|k| there.contains(k))
                    .map(|k| one(k, site, word.clone())),
            ),
            Err(w) => left.push(all(Some(site), w)),
        }
        return None;
    }
    let there = match there {
        Ok(t) => t,
        Err(w) => {
            left.push(all(Some(site), w));
            return None;
        }
    };
    let mut due: Vec<String> = Vec::new();
    for key in keys {
        let mark = host.cut_at(tenant, key, site);
        let has_line = there.contains(key);
        let is_named = named.get(key).is_some_and(|s| s.contains(site));
        if has_line || mark == Some(Cut::Due) || (is_named && mark.is_none()) {
            // not written: still cut below, by this run
            if mark != Some(Cut::Due) {
                host.set_cut(tenant, key, site, Cut::Due);
            }
            due.push(key.clone());
        }
    }
    match host.take_out(site, keys) {
        Ok(gone) => {
            for key in gone {
                if !due.contains(&key) {
                    host.set_cut(tenant, &key, site, Cut::Due);
                    due.push(key);
                }
            }
            (!due.is_empty()).then_some(due)
        }
        Err(w) => {
            // any of them may be in there by now
            left.push(all(Some(site), w));
            None
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const A: &str = "key-a";
    const B: &str = "key-b";

    /// A host in memory. Every change is a step; from step `dies` on nothing is changed any more,
    /// as when the machine loses its power there.
    #[derive(Default)]
    struct Fake {
        listed: BTreeSet<String>,
        tenants: BTreeMap<String, &'static str>,
        files: BTreeMap<String, Vec<String>>,
        /// The connections open at a site, by the key they came in with.
        open: BTreeMap<String, Vec<String>>,
        cuts: BTreeMap<(String, String), Cut>,
        blocked: BTreeSet<String>,
        /// How often each site was cut.
        times: BTreeMap<String, usize>,
        pauses: usize,
        /// Comes in at the first cut of the site, its key accepted before the line went.
        late: Option<(String, String)>,
        /// An add that had looked at the list too early: in the file once the lock is waited for.
        racing: Option<(String, String)>,
        fails: BTreeSet<String>,
        steps: usize,
        dies: Option<usize>,
    }

    impl Fake {
        /// `a` has two sites, `b` one; everybody's file holds both keys, each with an open line.
        fn new() -> Fake {
            let mut f = Fake::default();
            for (s, t) in [("a1", "a"), ("a2", "a"), ("b1", "b")] {
                f.tenants.insert(s.to_owned(), t);
                f.files
                    .insert(s.to_owned(), vec![A.to_owned(), B.to_owned()]);
                f.open
                    .insert(s.to_owned(), vec![A.to_owned(), B.to_owned()]);
            }
            f
        }

        fn alive(&mut self) -> bool {
            self.steps += 1;
            self.dies.is_none_or(|d| self.steps <= d)
        }

        fn fails(&self, what: &str) -> Result<(), String> {
            if self.fails.contains(what) {
                return Err(format!("{what}_failed"));
            }
            Ok(())
        }

        fn inside(&self, site: &str, key: &str) -> bool {
            self.files[site].iter().any(|k| k == key) || self.open[site].iter().any(|k| k == key)
        }
    }

    impl KeyStopHost for Fake {
        fn list_keys(&mut self, _t: &str, keys: &[String], _why: &str) -> Result<(), String> {
            self.fails("list")?;
            if self.alive() {
                self.listed.extend(keys.iter().cloned());
            }
            Ok(())
        }
        fn accounts(&self) -> Result<Vec<String>, String> {
            self.fails("accounts")?;
            Ok(self.files.keys().cloned().collect())
        }
        fn tenant_of(&self, site: &str) -> Result<Option<String>, String> {
            self.fails(&format!("record {site}"))?;
            Ok(self.tenants.get(site).map(|t| (*t).to_owned()))
        }
        fn keys_at(&self, site: &str) -> Result<Vec<String>, String> {
            Ok(self.files.get(site).cloned().unwrap_or_default())
        }
        fn take_out(&mut self, site: &str, keys: &[String]) -> Result<Vec<String>, String> {
            self.fails(&format!("file {site}"))?;
            if self.racing.as_ref().is_some_and(|r| r.0 == site) {
                let (s, k) = self.racing.take().unwrap();
                self.files.get_mut(&s).unwrap().push(k.clone());
                self.open.get_mut(&s).unwrap().push(k);
            }
            if !self.alive() {
                return Ok(Vec::new());
            }
            let (gone, kept) = self.files[site]
                .iter()
                .cloned()
                .partition(|k| keys.contains(k));
            self.files.insert(site.to_owned(), kept);
            Ok(gone)
        }
        fn cut(&mut self, site: &str) -> Result<(), String> {
            self.fails(&format!("cut {site}"))?;
            if self.alive() {
                *self.times.entry(site.to_owned()).or_default() += 1;
                self.open.insert(site.to_owned(), Vec::new());
                if self.late.as_ref().is_some_and(|l| l.0 == site) {
                    let (s, k) = self.late.take().unwrap();
                    self.open.get_mut(&s).unwrap().push(k);
                }
            }
            Ok(())
        }
        fn pause(&mut self) {
            self.pauses += 1;
        }
        fn cut_at(&self, _t: &str, key: &str, site: &str) -> Option<Cut> {
            self.cuts.get(&(key.to_owned(), site.to_owned())).copied()
        }
        fn set_cut(&mut self, _t: &str, key: &str, site: &str, cut: Cut) -> bool {
            if self.fails("mark").is_err() {
                return false;
            }
            if self.alive() {
                self.cuts.insert((key.to_owned(), site.to_owned()), cut);
            }
            true
        }
        fn cut_sites(&self, _t: &str, _key: &str) -> Option<Vec<String>> {
            unreachable!("only cleaning up asks")
        }
        fn key_at(&self, _s: Stage, _t: &str, key: &str) -> bool {
            self.blocked.contains(key)
        }
        fn set_key(&mut self, stage: Stage, _t: &str, key: &str) -> bool {
            assert_eq!(stage, Stage::Blocked);
            if self.fails("mark").is_err() {
                return false;
            }
            if self.alive() {
                self.blocked.insert(key.to_owned());
            }
            true
        }
    }

    fn run(f: &mut Fake, keys: &[&str]) -> Vec<Left> {
        let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
        block(f, "a", &keys, &BTreeMap::new(), "ticket-1")
    }

    #[test]
    fn a_key_is_out_of_every_site_of_its_tenant_and_of_no_other() {
        let mut f = Fake::new();
        assert_eq!(run(&mut f, &[A]), vec![]);
        for s in ["a1", "a2"] {
            assert!(!f.inside(s, A), "reason: still_in {s}");
            assert_eq!(f.files[s], [B], "reason: another_key_taken {s}");
        }
        assert!(f.inside("b1", A), "reason: other_tenant_touched");
        assert_eq!(f.times.get("b1"), None, "reason: other_tenant_cut");
        assert!(f.listed.contains(A) && f.blocked.contains(A));
        assert!(!f.blocked.contains(B));
    }

    #[test]
    fn a_site_of_the_tenant_without_the_key_is_not_cut() {
        let mut f = Fake::new();
        f.files.insert("a2".to_owned(), vec![B.to_owned()]);
        f.open.insert("a2".to_owned(), vec![B.to_owned()]);
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert_eq!(f.times.get("a2"), None, "reason: site_without_key_cut");
    }

    #[test]
    fn two_keys_cut_a_site_once_and_again_after_the_pause() {
        let mut f = Fake::new();
        f.late = Some(("a1".to_owned(), A.to_owned()));
        assert_eq!(run(&mut f, &[A, B]), vec![]);
        assert!(!f.inside("a1", A), "reason: late_connection_stays");
        assert_eq!((f.times["a1"], f.pauses), (2, 1), "reason: cut_per_key");
    }

    #[test]
    fn killed_at_any_step_the_next_run_ends_the_same() {
        let mut whole = Fake::new();
        run(&mut whole, &[A]);
        assert!(whole.steps > 8);
        for dies in 0..whole.steps {
            let mut f = Fake::new();
            f.dies = Some(dies);
            run(&mut f, &[A]);
            f.dies = None;
            assert_eq!(run(&mut f, &[A]), vec![], "dies at {dies}");
            for s in ["a1", "a2"] {
                assert!(!f.inside(s, A), "reason: still_in {s}, died at {dies}");
            }
            assert!(f.blocked.contains(A), "reason: not_blocked, died at {dies}");
        }
    }

    #[test]
    fn what_fails_is_named_and_the_rest_is_done() {
        let mut f = Fake::new();
        f.fails.insert("file a1".to_owned());
        let left = run(&mut f, &[A]);
        assert_eq!(left, [all(Some("a1"), "file a1_failed".to_owned())]);
        assert!(!f.inside("a2", A), "reason: stopped_at_first_failure");
        assert!(!f.blocked.contains(A), "reason: blocked_with_a_line_left");
        // the timer: nobody at either site is cut again while the file cannot be written
        run(&mut f, &[A]);
        run(&mut f, &[A]);
        assert_eq!(f.times.get("a1"), None, "reason: cut_with_the_line_there");
        assert_eq!(f.times["a2"], 2, "reason: cut_again_by_the_timer");
        f.fails.clear();
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert!(!f.inside("a1", A) && f.blocked.contains(A));
        assert_eq!(f.times["a2"], 2);
    }

    #[test]
    fn a_connection_that_stays_is_said_and_tried_again() {
        let mut f = Fake::new();
        f.fails.insert("cut a1".to_owned());
        assert_eq!(
            run(&mut f, &[A]),
            [one(A, "a1", "cut a1_failed".to_owned())],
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

    #[test]
    fn a_line_an_add_wrote_meanwhile_goes_too() {
        let mut f = Fake::new();
        f.files.insert("a1".to_owned(), vec![]);
        f.open.insert("a1".to_owned(), vec![]);
        f.racing = Some(("a1".to_owned(), A.to_owned()));
        assert_eq!(run(&mut f, &[A]), vec![]);
        assert!(!f.inside("a1", A), "reason: racing_add_stays");
    }

    #[test]
    fn a_named_site_is_cut_once_though_its_line_is_gone() {
        let mut f = Fake::new();
        f.files.insert("a1".to_owned(), vec![]);
        f.fails.insert("record b1".to_owned());
        let named = BTreeMap::from([(
            A.to_owned(),
            BTreeSet::from(["a1".to_owned(), "gone".to_owned()]),
        )]);
        // b1's record cannot be read and its file holds the key: said, and left as it is
        for _ in 0..3 {
            assert_eq!(
                block(&mut f, "a", &[A.to_owned()], &named, "ticket-1"),
                [one(A, "b1", "record b1_failed".to_owned())],
                "reason: unknown_site_not_said"
            );
        }
        assert!(f.inside("b1", A), "reason: unknown_site_touched");
        assert!(!f.inside("a1", A), "reason: named_site_not_cut");
        assert_eq!(f.times["a1"], 2, "reason: named_site_cut_again");
    }

    #[test]
    fn without_the_accounts_the_named_sites_are_still_done() {
        let mut f = Fake::new();
        f.fails.insert("accounts".to_owned());
        let named = BTreeMap::from([(A.to_owned(), BTreeSet::from(["a1".to_owned()]))]);
        assert_eq!(
            block(&mut f, "a", &[A.to_owned()], &named, "ticket-1"),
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
        assert_eq!(f.times["a1"], 2, "reason: blocked_key_cut_again");
        // another key is not passed over with it
        assert_eq!(run(&mut f, &[A, B]).len(), 1);
    }
}
