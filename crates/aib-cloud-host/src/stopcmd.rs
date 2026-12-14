// SPDX-License-Identifier: Apache-2.0
//! Stopping customers' SSH keys from start to end (DESIGN-stop-computer-member r3 §4, §5a, §7), and
//! what the timer does with those not ended yet.
//!
//! 1. block ([`crate::stopkeys`]): at once, without the host lock;
//! 2. clean ([`crate::stopclean`]): under the host lock, tried for once. Held by another operation,
//!    the timer does it a minute later;
//! 3. the `done` mark, only when nothing is left of either.
//!
//! What is to do is not kept anywhere else: it is every `sshkey` line of the stopped list without
//! its `done` mark. So a run killed at any moment after the line was written is ended by the timer.
//!
//! A computer or a member is stopped by stopping every key that goes with them
//! ([`crate::stopwhom`]): their line on the list without its `done` mark is what is to do, too.
//! Linux host only; nothing here is for Windows.

use crate::opstore::{with_held_ssh_key, Held, LockPaths};
use crate::sshkeycmd::{finish_old, hold_signals, key_of, let_signals, time_of_op, SshHost};
use crate::sshkeyopen::Book;
use crate::stopclean::clean_stopped;
use crate::stopkeys::{block, KeyStopHost, Left};
use crate::stoplist::Kind;
use crate::stopmarks::Stage;
use crate::stopowed::{self, Cause, Places};
use crate::stopwhom::{look, Found, Whom, WhomHost};
use std::collections::{BTreeMap, BTreeSet};

/// The host as a stop needs it: shutting out and cleaning up.
pub trait StopHost: SshHost + KeyStopHost + WhomHost {}
impl<T: SshHost + KeyStopHost + WhomHost> StopHost for T {}

/// The host lock and this run.
pub struct At<'a> {
    pub lock: &'a LockPaths,
    /// This run's operation id; its clock.
    pub op: &'a str,
    pub pid: u32,
}

/// One key: whose, and its fingerprint.
pub type Key = (String, String);

/// How far one key's stop came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub key: Key,
    /// Why it may still get in; none: it is shut out everywhere.
    pub open: Vec<Left>,
    /// What is left to clean up, the first of it.
    pub cleaning: Option<String>,
}

impl Ended {
    /// 0 all done, 7 shut out and still to be cleaned up, 8 may still get in.
    pub fn exit_code(&self) -> u8 {
        code(self.open.is_empty(), self.cleaning.is_some())
    }
}

fn code(shut_out: bool, cleaning: bool) -> u8 {
    match (shut_out, cleaning) {
        (false, _) => 8,
        (true, true) => 7,
        (true, false) => 0,
    }
}

/// Stops `keys`, all of them as far as it goes: one that fails does not hold the others up. `why`
/// goes on the stopped list with those not on it yet.
pub fn stop_keys(host: &mut dyn StopHost, at: &At, keys: &[Key], why: &str) -> Vec<Ended> {
    let mut by_tenant: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (tenant, fp) in keys {
        if !host.key_at(Stage::Done, tenant, fp) {
            by_tenant.entry(tenant).or_default().push(fp.clone());
        }
    }
    let mut open: BTreeMap<&str, Vec<Left>> = BTreeMap::new();
    for (tenant, fps) in &by_tenant {
        let (named, unread) = named_sites(host, tenant, fps);
        let mut left = block(host, tenant, fps, &named, why);
        left.extend(unread);
        open.insert(tenant, left);
    }
    let mut ended: Vec<Ended> = keys
        .iter()
        .map(|(tenant, fp)| Ended {
            key: (tenant.clone(), fp.clone()),
            open: open
                .get(tenant.as_str())
                .into_iter()
                .flatten()
                .filter(|l| l.key.as_ref().is_none_or(|k| k == fp))
                .cloned()
                .collect(),
            cleaning: None,
        })
        .collect();
    let mut todo: Vec<&mut Ended> = ended
        .iter_mut()
        .filter(|e| !host.key_at(Stage::Done, &e.key.0, &e.key.1))
        .collect();
    if !todo.is_empty() {
        if let Err(w) = clean(host, at, &mut todo) {
            for e in todo {
                e.cleaning.get_or_insert_with(|| w.to_owned());
            }
        }
    }
    ended
}

/// The sites the roster says the keys are at. One that cannot be read is said: a connection may be
/// open at a site whose file has no line of the key any more.
fn named_sites(
    host: &dyn StopHost,
    tenant: &str,
    fps: &[String],
) -> (BTreeMap<String, BTreeSet<String>>, Option<Left>) {
    let roster = match host.roster_text(tenant) {
        Ok(None) => return (BTreeMap::new(), None),
        Ok(Some(t)) => serde_json::from_str::<serde_json::Value>(&t).ok(),
        Err(_) => None,
    };
    let Some(roster) = roster else {
        let left = Left {
            key: None,
            site: None,
            word: "roster_unread".to_owned(),
        };
        return (BTreeMap::new(), Some(left));
    };
    let named = fps
        .iter()
        .filter_map(|fp| Some((fp.clone(), key_of(&roster, fp)?.1.into_iter().collect())))
        .collect();
    (named, None)
}

/// `f` under the host lock, then what an ssh-key command that was killed with it left. `Err` when it
/// was not to be had, or not given back.
fn under_lock<T>(
    host: &mut dyn StopHost,
    at: &At,
    f: impl FnOnce(&mut dyn StopHost, &Held, &str) -> T,
) -> Result<T, &'static str> {
    let now = time_of_op(at.op).ok_or("clock")?;
    if !hold_signals() {
        return Err("signals");
    }
    let (mut f, mut out) = (Some(f), None);
    let got = with_held_ssh_key(at.lock, at.op, at.pid, true, |held, took| {
        out = f.take().map(|f| f(host, held, &now));
        if let Some(old) = took {
            finish_old(host, held, old, &now);
        }
        Ok(())
    });
    let_signals();
    match (got, out) {
        (Ok(()), Some(out)) => Ok(out),
        (_, Some(_)) => Err("host_lock_kept"),
        (Err(e), None) if crate::opstore::busy(&e) => Err("host_busy"),
        (_, None) => Err("host_lock"),
    }
}

/// Everything under the host lock, taken once for all the keys.
fn clean(host: &mut dyn StopHost, at: &At, todo: &mut [&mut Ended]) -> Result<(), &'static str> {
    under_lock(host, at, |host, held, now| {
        for e in todo.iter_mut() {
            e.cleaning = clean_one(host, held, e, now).err();
        }
    })
}

/// One key cleaned up, and its `done` mark when it is shut out too.
fn clean_one(host: &mut dyn StopHost, held: &Held, e: &Ended, now: &str) -> Result<(), String> {
    let (tenant, fp) = (&e.key.0, &e.key.1);
    let (disk, run) = host.owed_at();
    let owed = Places {
        disk: &disk,
        run: &run,
    };
    let marked =
        stopowed::sites_of(owed, tenant, &Cause::SshKey(fp.clone())).ok_or("marks_unread")?;
    let done = clean_stopped(host, held, tenant, fp, &marked, now).map_err(|b| b.word())?;
    if done.ct_skipped > 0 {
        return Err("container_stopped".to_owned());
    }
    if e.open.is_empty() && !host.set_key(Stage::Done, tenant, fp) {
        return Err("mark_unwritten".to_owned());
    }
    Ok(())
}

/// How far the stop of a computer or a member came, besides the keys that go with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhomEnded {
    pub whom: Whom,
    /// Why somebody who goes with them may still get in.
    pub open: Vec<String>,
    /// Their keys are not all done, or the mark could not be written.
    pub cleaning: Option<String>,
}

impl WhomEnded {
    /// As [`Ended::exit_code`].
    pub fn exit_code(&self) -> u8 {
        code(self.open.is_empty(), self.cleaning.is_some())
    }
}

/// Who goes with them, as the roster is now.
pub fn found(host: &dyn StopHost, whom: &Whom) -> Option<Found> {
    look(host, &|t| host.roster_text(t), whom)
}

fn keys_in(found: &Found) -> Vec<Key> {
    let mut keys: Vec<Key> = found
        .people
        .iter()
        .map(|p| (found.tenant.clone(), p.fp.clone()))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Stops a computer or a member: their line on the list first, so that nobody is let in by them any
/// more, then every key that goes with them.
pub fn stop_whom(
    host: &mut dyn StopHost,
    at: &At,
    whom: &Whom,
    why: &str,
) -> (Vec<Ended>, WhomEnded) {
    let unlisted = host.list_whom(whom, why).err();
    let found = found(host, whom);
    let keys = found.as_ref().map(keys_in).unwrap_or_default();
    let ended = stop_keys(host, at, &keys, why);
    let mut e = whom_end(host, at, whom, found);
    e.open.extend(unlisted);
    (ended, e)
}

/// After their keys were stopped: whether that is all.
fn whom_end(host: &mut dyn StopHost, at: &At, whom: &Whom, found: Option<Found>) -> WhomEnded {
    let mut e = WhomEnded {
        whom: whom.clone(),
        open: Vec::new(),
        cleaning: None,
    };
    // on the list and no file, no member: they were there when they were stopped
    let Some(found) = found else {
        e.open.push("whom_unknown".to_owned());
        return e;
    };
    let all = keys_in(&found)
        .iter()
        .all(|(t, k)| host.key_at(Stage::Done, t, k));
    e.open = found.left;
    if !all {
        e.cleaning = Some("keys".to_owned());
    } else if host.stopped().is_ok_and(|l| whom.listed(&l)) {
        match under_lock(host, at, |host, held, _| last_look(host, held, whom)) {
            Ok(Last::Done) => {}
            Ok(Last::Open(left)) => e.open = left,
            Ok(Last::Cleaning(w)) | Err(w) => e.cleaning = Some(w.to_owned()),
        }
    }
    e
}

/// What [`last_look`] found.
enum Last {
    Done,
    Open(Vec<String>),
    Cleaning(&'static str),
}

/// The roster read once more, then the `done` mark, which the timer never looks behind. An extend that
/// was going on had made somebody another computer's, and may have put them back since: it holds the
/// host lock from its first write to its last, so what is read under the lock stays (afb95
/// REVIEW-stop-computer-member M1). One that was killed half-way has its record still.
fn last_look(host: &mut dyn StopHost, held: &Held, whom: &Whom) -> Last {
    let Some(f) = found(host, whom) else {
        return Last::Open(vec!["whom_unknown".to_owned()]);
    };
    if !f.left.is_empty() {
        return Last::Open(f.left);
    }
    for (t, k) in keys_in(&f) {
        if !host.key_at(Stage::Blocked, &t, &k) {
            return Last::Open(vec!["key_not_stopped".to_owned()]);
        }
        if !host.key_at(Stage::Done, &t, &k) {
            return Last::Cleaning("keys");
        }
    }
    let open = Book::beside(&held.paths().lock).of_tenant(&f.tenant);
    if !open.is_ok_and(|o| o.is_empty()) {
        return Last::Cleaning("unfinished");
    }
    if host.set_whom_done(whom) {
        Last::Done
    } else {
        Last::Cleaning("mark_unwritten")
    }
}

/// How long the timer cleans up every minute; after that every [`LATER_MINUTES`]th minute only.
const AT_FIRST_SECS: u64 = 3600;
const LATER_MINUTES: u64 = 15;

/// Whether the timer takes up a key now that was listed at `at`. One that may still get in: always.
/// One only to be cleaned up may wait for days (a container that is stopped), and each try holds the
/// host lock other work wants.
fn its_turn(blocked: bool, at: u64, now: u64) -> bool {
    !blocked || now.saturating_sub(at) < AT_FIRST_SECS || (now / 60).is_multiple_of(LATER_MINUTES)
}

/// The timer: the keys on the stopped list without their `done` mark whose turn it is, and those that
/// go with a computer or a member on it and are not listed yet. `Err` when the list cannot be read,
/// which is never "nothing to do".
pub fn resume(host: &mut dyn StopHost, at: &At) -> Result<(Vec<Ended>, Vec<WhomEnded>), String> {
    let now = time_of_op(at.op)
        .and_then(|t| aib_cloud::fresh::created_secs(&t))
        .ok_or("clock")?;
    let list = host.stopped()?;
    let mut whoms: Vec<(Whom, Option<Found>)> = Vec::new();
    for r in list.rows() {
        let Some(w) = Whom::of(r.kind, &r.value) else {
            continue;
        };
        if !host.whom_done(&w) && !whoms.iter().any(|(x, _)| *x == w) {
            let f = found(host, &w);
            whoms.push((w, f));
        }
    }
    let mut keys: Vec<Key> = list
        .rows()
        .iter()
        .filter(|r| r.kind == Kind::SshKey)
        .filter_map(|r| r.value.split_once('/').map(|(t, k)| (r.at, t, k)))
        .filter(|(_, t, k)| !host.key_at(Stage::Done, t, k))
        .filter(|(since, t, k)| its_turn(host.key_at(Stage::Blocked, t, k), *since, now))
        .map(|(_, t, k)| (t.to_owned(), k.to_owned()))
        .collect();
    for (t, k) in whoms.iter().filter_map(|w| w.1.as_ref()).flat_map(keys_in) {
        if !list.ssh_key(&t, &k) && !keys.contains(&(t.clone(), k.clone())) {
            keys.push((t, k));
        }
    }
    let ended = stop_keys(host, at, &keys, "resume");
    let whoms = whoms
        .into_iter()
        .map(|(w, f)| whom_end(host, at, &w, f))
        .collect();
    Ok((ended, whoms))
}

#[cfg(test)]
mod tests {
    use super::its_turn;

    /// The first hour every minute, then every 15th; a key that may still get in every minute; a
    /// clock put back is no reason to wait.
    #[test]
    fn the_timer_waits_only_for_what_is_shut_out() {
        let min = |m: u64| 1_800_000_000 + m * 60; // a 15th minute, and 7 after it …
        assert!(its_turn(true, min(0), min(7)), "reason: slow_at_first");
        assert!(
            !its_turn(true, min(0), min(67)),
            "reason: the_lock_every_minute"
        );
        assert!(its_turn(true, min(0), min(75)), "reason: never_again");
        assert!(its_turn(false, min(0), min(67)), "reason: open_key_waits");
        assert!(its_turn(true, min(90), min(7)), "reason: clock_put_back");
    }
}
