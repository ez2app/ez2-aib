// SPDX-License-Identifier: Apache-2.0
//! A key whose end has come: its connections that are still open are cut (DECISION-ssh-simple-first).
//! sshd lets nobody in with it any more, the line says so itself; it does not end who is in already.
//!
//! The timer asks the rosters, not the jump files: whoever is let in next has the file written without
//! the ended line, and the connection would be left open with nothing to tell of it. Each end is cut
//! once at each site of the key, everybody there twice two seconds apart as a stop does it
//! ([`crate::stopkeys`]); the record of it ([`crate::stopowed`]) is written before, paid after, and
//! stays. Let in for longer before it is cut: their end has not come. A record of an end that is still
//! to come was written while the clock was ahead, and is taken away: sshd lets them in again.
//! Linux host only; nothing here is for Windows.

use crate::jumpfile::fingerprints;
use crate::stopcmd::StopHost;
use crate::stopkeys::{Jump, UNWRITTEN, UNWRITTEN_MINUTES};
use crate::stopowed::{self, Cause, Of, Places, Seen, Wide};
use aib_cloud::fresh::created_secs;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// One site that was to be cut, or a customer whose ends could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    /// The site's code, or the tenant's when `why` is about all of its sites.
    pub at: String,
    /// Why a connection may still be open; `None`: they are gone.
    pub why: Option<String>,
}

/// A key's end, come or not: its fingerprint, the end, its sites.
type End = (String, u64, Vec<String>);
/// What is cut for, and the debt as it was seen; `None`: it could not be written down.
type Debt = (Cause, Option<Seen>);

/// One site in this run.
#[derive(Default)]
struct Due {
    debts: Vec<Debt>,
    /// A record could not be written or taken away: a connection may stay open, now or at its end.
    unwritten: bool,
}

/// The ends of the keys not revoked: who takes a key away cuts it too.
fn ends(roster: &str) -> Option<Vec<End>> {
    let roster: Value = serde_json::from_str(roster).ok()?;
    let mut out = Vec::new();
    for m in roster.get("members")?.as_array()? {
        let keys = m.get("keys").and_then(Value::as_array);
        for k in keys.into_iter().flatten() {
            let revoked = k.get("revoked").is_some_and(|r| !r.is_null());
            let word = |f: &str| k.get(f).and_then(Value::as_str);
            if revoked || word("use") != Some("ssh") || k.get("expires").is_none() {
                continue;
            }
            let end = created_secs(word("expires")?)?;
            let fp = fingerprints(word("public_key")?).into_iter().next()?;
            let sites = k.get("sites").and_then(Value::as_array);
            let sites = sites.into_iter().flatten().filter_map(Value::as_str);
            out.push((fp, end, sites.map(str::to_owned).collect()));
        }
    }
    Some(out)
}

/// Cuts every site where a key's end came and was not cut yet. Nothing to do: an empty answer.
pub fn cut_ended(host: &mut dyn StopHost) -> Vec<Cut> {
    let now = host.now();
    let bad = |at: &str, why: &str| Cut {
        at: at.to_owned(),
        why: Some(why.to_owned()),
    };
    let sites = match host.accounts() {
        Ok(s) => s,
        Err(w) => return vec![bad("-", &w)],
    };
    let mut said = Vec::new();
    let mut of_tenant: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for site in sites {
        match host.tenant_of(&site) {
            Ok(Some(t)) => {
                of_tenant.entry(t).or_default().insert(site);
            }
            // a site taken away has no connections
            Ok(None) => {}
            Err(w) => said.push(bad(&site, &w)),
        }
    }
    let (disk, run) = host.owed_at();
    let at = Places {
        disk: &disk,
        run: &run,
    };
    let mut to_cut: Vec<(String, String, Due)> = Vec::new();
    for (tenant, sites) in &of_tenant {
        let ends = match host.roster_text(tenant) {
            Ok(None) => continue,
            Ok(Some(t)) => ends(&t),
            Err(_) => None,
        };
        let Some(ends) = ends else {
            said.push(bad(tenant, "roster_unread"));
            continue;
        };
        // only this tenant's own sites, whatever its roster says
        for site in sites {
            let due = owed(host, at, (tenant, site), &ends, now);
            if !due.debts.is_empty() {
                to_cut.push((tenant.clone(), site.clone(), due));
            } else if due.unwritten {
                said.push(bad(site, UNWRITTEN));
            }
        }
    }
    let mut failed: BTreeMap<&String, String> = BTreeMap::new();
    for round in 0..2 {
        if round == 1 && !to_cut.is_empty() {
            host.pause();
        }
        for (_, site, _) in &to_cut {
            if let Err(w) = host.cut(site) {
                failed.insert(site, w);
            }
        }
    }
    for (tenant, site, due) in &to_cut {
        let why = match failed.remove(site) {
            Some(w) => Some(w),
            None => paid(host, at, (tenant, site), &due.debts)
                .err()
                .or_else(|| due.unwritten.then(|| UNWRITTEN.to_owned())),
        };
        said.push(Cut {
            at: site.clone(),
            why,
        });
    }
    said
}

/// What is to be cut at one site now, written down.
fn owed(
    host: &dyn StopHost,
    at: Places,
    (tenant, site): (&str, &str),
    ends: &[End],
    now: u64,
) -> Due {
    let mut out = Due::default();
    for (fp, end, sites) in ends {
        let cause = Cause::Expiry(fp.clone(), *end);
        let of = Of {
            tenant,
            site,
            cause: &cause,
        };
        let old = stopowed::seen(at, of);
        if !sites.iter().any(|s| s == site) {
            continue;
        }
        if *end > now {
            if let Some(old) = old {
                let jump = host.jump().ok().and_then(|j| j.lock);
                out.unwritten |= !jump.is_some_and(|l| stopowed::forget(&l, at, of, &old));
            }
            continue;
        }
        if old.as_ref().is_some_and(|s| !s.due) {
            continue;
        }
        let debt = match (old, host.jump()) {
            (Some(s), _) => Some(s),
            (None, Ok(Jump { lock: Some(l), .. })) => {
                stopowed::owe(&l, at, of, Wide::All, false, now).ok()
            }
            (None, _) => None,
        };
        // what cannot be written down would have everybody cut every minute
        let its_minute = (now / 60).is_multiple_of(UNWRITTEN_MINUTES);
        if debt.is_some() || its_minute || now.saturating_sub(*end) < 60 {
            out.debts.push((cause, debt));
        } else {
            out.unwritten = true;
        }
    }
    out
}

fn paid(
    host: &dyn StopHost,
    at: Places,
    (tenant, site): (&str, &str),
    debts: &[Debt],
) -> Result<(), String> {
    let jump = host.jump()?;
    let lock = jump.lock.as_ref().ok_or(UNWRITTEN)?;
    for (cause, debt) in debts {
        let of = Of {
            tenant,
            site,
            cause,
        };
        if !debt
            .as_ref()
            .is_some_and(|d| stopowed::pay(lock, at, of, d))
        {
            return Err(UNWRITTEN.to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sshkeycmd::tests::{two_keys, Fake};
    use crate::stopkeys::KeyStopHost as _;
    use serde_json::json;

    /// The fake host's clock, and an end a minute either side of it.
    fn times(f: &Fake) -> [String; 2] {
        let now = f.now();
        [now - 60, now + 60].map(|t| aib_cloud::fresh::utc_stamp(t / 60 * 60))
    }

    fn set(f: &mut Fake, member: usize, field: &str, v: Value) {
        let mut r: Value = serde_json::from_str(&f.roster).unwrap();
        r["members"][member]["keys"][0][field] = v;
        f.roster = r.to_string();
    }

    /// Two keys at site1, the first one's end a minute ago, the other's to come.
    fn one_ended() -> Fake {
        let (mut f, ..) = two_keys();
        let [past, later] = times(&f);
        set(&mut f, 0, "expires", json!(past));
        set(&mut f, 1, "expires", json!(later));
        f
    }

    fn site(why: Option<&str>) -> Vec<Cut> {
        vec![Cut {
            at: "site1".to_owned(),
            why: why.map(str::to_owned),
        }]
    }

    #[test]
    fn an_end_that_came_is_cut_once() {
        let mut f = one_ended();
        assert_eq!(cut_ended(&mut f), site(None));
        assert_eq!(f.jump_cuts, 2, "reason: not_twice");
        assert_eq!(cut_ended(&mut f), []);
        assert_eq!(f.jump_cuts, 2, "reason: cut_every_minute");
        // the other one's end, and the first one let in for longer and at the end again
        let [past, _] = times(&f);
        set(&mut f, 1, "expires", json!(past));
        assert_eq!(cut_ended(&mut f), site(None));
        let earlier = aib_cloud::fresh::utc_stamp(f.now() / 60 * 60 - 120);
        set(&mut f, 0, "expires", json!(earlier));
        assert_eq!(cut_ended(&mut f), site(None), "reason: another_end");
        assert_eq!(f.jump_cuts, 6);
    }

    /// Whoever was let in since has had the file written without the line.
    #[test]
    fn an_end_is_cut_though_its_line_is_gone() {
        let mut f = one_ended();
        f.jump = crate::sshkeywrite::Before::Absent;
        assert_eq!(cut_ended(&mut f), site(None));
        assert_eq!(f.jump_cuts, 2);
    }

    #[test]
    fn nobody_is_cut_for_an_end_to_come_a_key_taken_away_or_another_site() {
        let (mut f, ..) = two_keys();
        let [past, later] = times(&f);
        for m in [0, 1] {
            set(&mut f, m, "expires", json!(later));
        }
        assert_eq!(cut_ended(&mut f), []);
        set(&mut f, 0, "expires", json!(past));
        let ended = f.roster.clone();
        set(&mut f, 0, "revoked", json!(past));
        assert_eq!(cut_ended(&mut f), [], "reason: revoked");
        f.roster = ended;
        set(&mut f, 0, "sites", json!(["site2"]));
        assert_eq!(cut_ended(&mut f), [], "reason: another_site");
        assert_eq!(f.jump_cuts, 0);
    }

    /// The clock was ahead, or goes back: sshd lets them in again until the end comes once more. The
    /// record not to be taken away: said, and tried again.
    #[test]
    fn an_end_that_comes_again_is_cut_again() {
        let (mut f, ..) = two_keys();
        let [_, later] = times(&f);
        set(&mut f, 0, "expires", json!(later));
        f.later = 60;
        assert_eq!(cut_ended(&mut f), site(None));
        f.later = 0;
        f.fail = vec!["jump_lock"];
        assert_eq!(cut_ended(&mut f), site(Some(UNWRITTEN)));
        f.fail.clear();
        assert_eq!(cut_ended(&mut f), []);
        assert_eq!(f.jump_cuts, 2, "reason: cut_before_the_end");
        f.later = 60;
        assert_eq!(cut_ended(&mut f), site(None), "reason: not_cut_again");
        assert_eq!(f.jump_cuts, 4);
    }

    /// The record of it not to be written: cut in the minute of the end, then every ten minutes, not
    /// everybody at the site every minute, and said all the time; once it can be written, a last time.
    #[test]
    fn an_end_that_cannot_be_written_down_is_not_cut_every_minute() {
        let (mut f, ..) = two_keys();
        let [_, later] = times(&f);
        set(&mut f, 0, "expires", json!(later));
        f.fail = vec!["jump_lock"];
        for minute in 0..=20 {
            f.later = minute * 60;
            let was = f.jump_cuts;
            let said = if minute == 0 {
                vec![]
            } else {
                site(Some(UNWRITTEN))
            };
            assert_eq!(cut_ended(&mut f), said, "reason: not_said {minute}");
            let cuts = if matches!(minute, 1 | 10 | 20) { 2 } else { 0 };
            assert_eq!(f.jump_cuts - was, cuts, "reason: cuts {minute}");
        }
        f.fail.clear();
        f.later += 60;
        assert_eq!(cut_ended(&mut f), site(None));
        f.later = 30 * 60;
        assert_eq!(cut_ended(&mut f), []);
    }

    /// A cut that failed is done again by the next run; a roster that does not read is said.
    #[test]
    fn what_may_still_be_open_is_said_and_tried_again() {
        let mut f = one_ended();
        f.fail = vec!["cut"];
        assert_eq!(cut_ended(&mut f), site(Some("sessions_left")));
        f.fail.clear();
        assert_eq!(cut_ended(&mut f), site(None), "reason: given_up");
        assert_eq!(cut_ended(&mut f), []);
        for bad in [
            "{",
            r#"{"members": [{"keys": [{"use": "ssh", "expires": 7}]}]}"#,
        ] {
            f.roster = bad.to_owned();
            let said = cut_ended(&mut f);
            assert_eq!(said[0].at, "t1");
            assert_eq!(said[0].why.as_deref(), Some("roster_unread"));
        }
        // the end came while the roster did not read: cut by the first run that reads it
        let mut f = one_ended();
        let was = std::mem::replace(&mut f.roster, "{".to_owned());
        assert_eq!(cut_ended(&mut f)[0].why.as_deref(), Some("roster_unread"));
        assert_eq!(f.jump_cuts, 0);
        f.roster = was;
        assert_eq!(cut_ended(&mut f), site(None), "reason: end_passed_over");
        assert_eq!(f.jump_cuts, 2);
    }
}
