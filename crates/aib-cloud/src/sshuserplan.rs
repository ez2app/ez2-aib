// SPDX-License-Identifier: Apache-2.0
//! What letting a person into one site by ssh, and letting them in for longer, change in a roster
//! (DESIGN-gate-signed-ops r8 §12.1, §12.3, §12.4): pure planning, no I/O. A person is a member
//! with the role `ssh` ([`crate::roster`]). Stopping them is [`crate::sshkeyplan`]'s revoke.
//!
//! Who signed, the stopped list and the host's files are the caller's to look at; what the owner
//! read when they signed must be what the roster says, or nothing is changed.

use alloc::string::String;
use alloc::vec::Vec;
use serde_json::{json, Value};

use crate::customer::Role;
use crate::fresh::{created_secs, utc_stamp};
use crate::roster::{self, Member, Roster};
use crate::sshkey::SshKey;
use crate::sshname;

/// The most people one site lets in by ssh at a time.
pub const MAX_PER_SITE: usize = 3;
/// The longest a person is let in, from the moment it is carried out.
pub const MAX_SECS: u64 = 90 * 86_400;

/// Why a change was refused: nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserBad {
    /// The roster does not read, or is another tenant's than the site.
    RosterUnread,
    /// The roster has ssh keys not migrated yet.
    NotMigrated,
    /// The id is already somebody's, gone or not.
    IdTaken,
    /// Not a name a person may be given.
    NameBad,
    /// Somebody let in has a name that reads like it.
    NameTaken,
    /// The key is in the roster already, revoked or not.
    KeyKnown,
    /// The site lets in [`MAX_PER_SITE`] people already.
    SiteFull,
    /// The end is not after now, or no time.
    UntilPast,
    /// The end is more than [`MAX_SECS`] from now.
    UntilTooFar,
    /// The end is not after the one they have.
    UntilSooner,
    /// The roster has no such person with this name and key at this site, or they are out for
    /// good.
    UserUnknown,
    /// Their sponsor was stopped, or they are paused: longer would let nobody in.
    UserHeld,
    /// The roster would be too long to be read.
    RosterFull,
}

impl UserBad {
    /// The fixed word of the refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            UserBad::RosterUnread => "roster_unread",
            UserBad::NotMigrated => "roster_not_migrated",
            UserBad::IdTaken => "user_taken",
            UserBad::NameBad => "name_bad",
            UserBad::NameTaken => "name_taken",
            UserBad::KeyKnown => "key_known",
            UserBad::SiteFull => "site_full",
            UserBad::UntilPast => "until_past",
            UserBad::UntilTooFar => "until_too_far",
            UserBad::UntilSooner => "until_sooner",
            UserBad::UserUnknown => "user_unknown",
            UserBad::UserHeld => "user_held",
            UserBad::RosterFull => "roster_full",
        }
    }
}

/// The person as the owner signed them.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    /// The records' tenant.
    pub tenant: &'a str,
    /// The host's code of the site.
    pub site: &'a str,
    /// `u-` and 16 hex
    pub user: &'a str,
    pub name: &'a str,
    /// The key's fingerprint, taken by the host.
    pub fingerprint: &'a str,
    /// `YYYY-MM-DDThh:mm:00Z`
    pub until: &'a str,
    /// The computer that signed: it answers for them from now on.
    pub sponsor: &'a str,
    /// Now, `YYYY-MM-DDThh:mm:ssZ`.
    pub now: &'a str,
    /// The longest roster that is written.
    pub roster_max: usize,
}

/// Whether the person, or their one key, is out for good.
fn gone(m: &Member, raw: &Value) -> bool {
    raw.get("revoked").is_some_and(|r| !r.is_null()) || m.keys.iter().all(|k| k.revoked)
}

/// The roster's `ssh` members with how each is written.
fn people<'r>(read: &'r Roster, raw: &'r [Value]) -> Vec<(usize, &'r Member, &'r Value)> {
    let all = read.members.iter().zip(raw).enumerate();
    all.filter(|(_, (m, _))| m.roles.contains(&Role::Ssh))
        .map(|(i, (m, raw))| (i, m, raw))
        .collect()
}

/// How many people `site` lets in now, held and paused ones too: their place is kept.
fn at_site(people: &[(usize, &Member, &Value)], site: &str, now: &str) -> usize {
    let here = |m: &Member| {
        let mut keys = m.keys.iter();
        keys.any(|k| k.sites.iter().any(|s| s == site) && k.expires.as_deref() > Some(now))
    };
    let live = people.iter().filter(|(_, m, raw)| !gone(m, raw) && here(m));
    live.count()
}

/// The end, when it is after now, not too far, and as the roster writes it.
fn end(who: &Who) -> Result<(), UserBad> {
    let now = created_secs(who.now).ok_or(UserBad::UntilPast)?;
    let until = created_secs(who.until)
        .filter(|u| u % 60 == 0 && utc_stamp(*u) == who.until && *u > now)
        .ok_or(UserBad::UntilPast)?;
    if until > now + MAX_SECS {
        return Err(UserBad::UntilTooFar);
    }
    Ok(())
}

fn read_of(roster: &Value, who: &Who) -> Result<Roster, UserBad> {
    let text = serde_json::to_string(roster).map_err(|_| UserBad::RosterUnread)?;
    let read = roster::parse(&text, &[who.site]).map_err(|_| UserBad::RosterUnread)?;
    if read.tenant_id != who.tenant {
        return Err(UserBad::RosterUnread);
    }
    if roster::unmigrated_ssh_keys(&read) > 0 {
        return Err(UserBad::NotMigrated);
    }
    Ok(read)
}

fn raw_of(roster: &Value) -> Result<&Vec<Value>, UserBad> {
    let raw = roster.get("members").and_then(Value::as_array);
    raw.ok_or(UserBad::RosterUnread)
}

/// What is written reads back, and is not so long that the customer's own cards would be refused.
fn written(out: Value, who: &Who) -> Result<Value, UserBad> {
    read_of(&out, who)?;
    let text = serde_json::to_string_pretty(&out).map_err(|_| UserBad::RosterUnread)?;
    if text.len() >= who.roster_max {
        return Err(UserBad::RosterFull);
    }
    Ok(out)
}

/// The roster with a new person and their one key.
pub fn plan_user_add(roster: &Value, who: &Who, key: &SshKey) -> Result<Value, UserBad> {
    end(who)?;
    let read = read_of(roster, who)?;
    let people = people(&read, raw_of(roster)?);
    if read.members.iter().any(|m| m.identity_id == who.user) {
        return Err(UserBad::IdTaken);
    }
    if !sshname::valid(who.name) {
        return Err(UserBad::NameBad);
    }
    let alike = |raw: &Value| {
        let name = raw.get("name").and_then(Value::as_str);
        name.is_some_and(|n| sshname::alike(n, who.name))
    };
    if people.iter().any(|(_, m, raw)| !gone(m, raw) && alike(raw)) {
        return Err(UserBad::NameTaken);
    }
    let mut keys = read.members.iter().flat_map(|m| &m.keys);
    if keys.any(|k| k.public_key == key.line) {
        return Err(UserBad::KeyKnown);
    }
    if at_site(&people, who.site, who.now) >= MAX_PER_SITE {
        return Err(UserBad::SiteFull);
    }
    let mut out = roster.clone();
    let members = out.get_mut("members").and_then(Value::as_array_mut);
    members.ok_or(UserBad::RosterUnread)?.push(json!({
        "identity_id": who.user,
        "name": who.name,
        "roles": ["ssh"],
        "scope": [who.site],
        "sponsor": who.sponsor,
        "keys": [{
            "public_key": key.line,
            "use": "ssh",
            "fingerprint": who.fingerprint,
            "added": who.now,
            "expires": who.until,
            "sites": [who.site],
            "revoked": null,
        }],
    }));
    written(out, who)
}

/// The roster with the same person and key until later, the signing computer their sponsor; and
/// the computer that answered for them until now.
pub fn plan_user_extend(roster: &Value, who: &Who) -> Result<(Value, String), UserBad> {
    end(who)?;
    let read = read_of(roster, who)?;
    let people = people(&read, raw_of(roster)?);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(String::from);
    let same = |m: &Member, raw: &Value| {
        let key = raw.get("keys").and_then(|k| k.get(0));
        let fp = key.and_then(|k| text(k, "fingerprint"));
        m.identity_id == who.user
            && text(raw, "name").as_deref() == Some(who.name)
            && fp.as_deref() == Some(who.fingerprint)
            && m.keys.iter().all(|k| k.sites == [who.site])
    };
    let found = people
        .iter()
        .find(|(_, m, raw)| same(m, raw) && !gone(m, raw));
    let (at, m, _) = found.ok_or(UserBad::UserUnknown)?;
    if m.held || m.paused {
        return Err(UserBad::UserHeld);
    }
    let was = m.keys.first().and_then(|k| k.expires.as_deref());
    let was = was.ok_or(UserBad::RosterUnread)?;
    if who.until <= was {
        return Err(UserBad::UntilSooner);
    }
    // past their end their place was free, and may be somebody else's by now
    if was <= who.now && at_site(&people, who.site, who.now) >= MAX_PER_SITE {
        return Err(UserBad::SiteFull);
    }
    let before = m.sponsor.clone().ok_or(UserBad::RosterUnread)?;
    let mut out = roster.clone();
    let member = out.get_mut("members").and_then(|l| l.get_mut(*at));
    let member = member.ok_or(UserBad::RosterUnread)?;
    let key = member.get_mut("keys").and_then(|k| k.get_mut(0));
    let key = key.and_then(Value::as_object_mut);
    key.ok_or(UserBad::RosterUnread)?
        .insert("expires".into(), json!(who.until));
    let member = member.as_object_mut().ok_or(UserBad::RosterUnread)?;
    member.insert("sponsor".into(), json!(who.sponsor));
    Ok((written(out, who)?, before))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sshkey::valid_ssh_key;
    use alloc::format;
    use alloc::string::ToString;

    const NOW: &str = "2026-12-10T10:00:30Z";
    const UNTIL: &str = "2027-01-10T00:00:00Z";
    const C1: &str = "c-00000000000000c1";
    const C2: &str = "c-00000000000000c2";

    fn key(n: u8) -> SshKey {
        let end = ['A', 'E', 'I', 'M', 'Q', 'U', 'Y', 'c', 'g', 'k'][usize::from(n)];
        let body = format!("AAAAC3NzaC1lZDI1NTE5AAAAI{}{end}", "B".repeat(42));
        valid_ssh_key(&format!("ssh-ed25519 {body}")).unwrap()
    }

    fn fp(n: u8) -> String {
        format!("SHA256:{:043}", n)
    }

    fn user(n: u8) -> String {
        format!("u-{n:016x}")
    }

    fn base() -> Value {
        json!({"tenant_id": "t-aaa", "members": [
            {"identity_id": "m-01", "name": "Lin", "roles": ["owner"], "scope": "tenant", "keys": []}
        ]})
    }

    fn who<'a>(user: &'a str, name: &'a str, fp: &'a str) -> Who<'a> {
        Who {
            tenant: "t-aaa",
            site: "site3",
            user,
            name,
            fingerprint: fp,
            until: UNTIL,
            sponsor: C1,
            now: NOW,
            roster_max: 1 << 20,
        }
    }

    const NAMES: [&str; 6] = ["林一", "陳二", "張三", "李四", "王五", "趙六"];

    /// Person `n` added at `site`.
    fn plus(r: &Value, n: u8, site: &str) -> Result<Value, UserBad> {
        let (u, f) = (user(n), fp(n));
        let mut w = who(&u, NAMES[usize::from(n)], &f);
        w.site = site;
        plan_user_add(r, &w, &key(n))
    }

    fn with(ns: &[u8]) -> Value {
        ns.iter()
            .fold(base(), |r, n| plus(&r, *n, "site3").unwrap())
    }

    fn lines(r: &Value) -> String {
        let read = roster::parse(&r.to_string(), &[]).unwrap();
        roster::jump_lines(&read, "site3", "10.77.0.13", NOW)
            .unwrap()
            .join("\n")
    }

    #[test]
    fn a_new_person_is_whole_and_has_their_line() {
        let r = with(&[0]);
        assert_eq!(r["members"][0], base()["members"][0], "reason: others_kept");
        assert_eq!(
            r["members"][1],
            json!({"identity_id": user(0), "name": "林一", "roles": ["ssh"], "scope": ["site3"],
                "sponsor": C1, "keys": [{"public_key": key(0).line, "use": "ssh",
                "fingerprint": fp(0), "added": NOW, "expires": UNTIL, "sites": ["site3"],
                "revoked": null}]})
        );
        assert!(lines(&r).contains(&key(0).line), "reason: lets_them_in");
    }

    #[test]
    fn nobody_is_let_in_twice_or_under_another_s_name() {
        let r = with(&[0]);
        let (u0, u1, f1) = (user(0), user(1), fp(1));
        let add = |u: &str, name: &str, k: u8| plan_user_add(&r, &who(u, name, &f1), &key(k)).err();
        assert_eq!(add(&u1, "陳二", 1), None);
        assert_eq!(add(&u0, "陳二", 1), Some(UserBad::IdTaken));
        assert_eq!(add("m-01", "陳二", 1), Some(UserBad::IdTaken));
        assert_eq!(add("u-1", "陳二", 1), Some(UserBad::RosterUnread));
        assert_eq!(add(&u1, "林 一", 1), Some(UserBad::NameTaken));
        assert_eq!(add(&u1, "a\u{202e}b", 1), Some(UserBad::NameBad));
        assert_eq!(add(&u1, "陳二", 0), Some(UserBad::KeyKnown));
        // an owner's name is nobody's who was let in
        assert_eq!(add(&u1, "Lin", 1), None);
        // gone for good: the name is free, the id and the key are not
        for at in ["member", "key"] {
            let mut r = r.clone();
            match at {
                "member" => r["members"][1]["revoked"] = json!(NOW),
                _ => r["members"][1]["keys"][0]["revoked"] = json!(NOW),
            }
            let add = |u: &str, k: u8| plan_user_add(&r, &who(u, "林一", &f1), &key(k)).err();
            assert_eq!(add(&u1, 1), None, "reason: name_free {at}");
            assert_eq!(add(&u0, 1), Some(UserBad::IdTaken), "reason: id {at}");
            assert_eq!(add(&u1, 0), Some(UserBad::KeyKnown), "reason: key {at}");
        }
    }

    #[test]
    fn a_site_lets_three_people_in_at_a_time() {
        let r = with(&[0, 1, 2]);
        assert_eq!(plus(&r, 3, "site3"), Err(UserBad::SiteFull));
        assert!(plus(&r, 3, "site4").is_ok(), "reason: another_site");
        let changed = |f: &dyn Fn(&mut Value)| {
            let mut r = r.clone();
            f(&mut r["members"][1]);
            plus(&r, 3, "site3").err()
        };
        let past = json!("2026-12-10T10:00:00Z");
        assert_eq!(changed(&|m| m["revoked"] = json!(NOW)), None);
        assert_eq!(changed(&|m| m["keys"][0]["revoked"] = json!(NOW)), None);
        assert_eq!(changed(&|m| m["keys"][0]["expires"] = past.clone()), None);
        // their place is kept
        for k in ["held", "paused"] {
            let got = changed(&|m| m[k] = json!(NOW));
            assert_eq!(got, Some(UserBad::SiteFull), "reason: {k}");
        }
    }

    #[test]
    fn an_end_is_after_now_and_within_ninety_days() {
        let (u, f) = (user(0), fp(0));
        let until = |t: &str| {
            let mut w = who(&u, "林一", &f);
            w.until = t;
            let long = plan_user_extend(&with(&[0]), &w).err();
            (plan_user_add(&base(), &w, &key(0)).err(), long)
        };
        let both = |b| (Some(b), Some(b));
        assert_eq!(until("2026-12-10T10:00:00Z"), both(UserBad::UntilPast));
        assert_eq!(until("2027-01-11T00:00:30Z"), both(UserBad::UntilPast));
        assert_eq!(until("soon"), both(UserBad::UntilPast));
        assert_eq!(until("2027-03-10T10:00:00Z"), (None, None));
        assert_eq!(until("2027-03-10T10:01:00Z"), both(UserBad::UntilTooFar));
        let sooner = (None, Some(UserBad::UntilSooner));
        assert_eq!(until(UNTIL), sooner);
        assert_eq!(until("2026-12-11T00:00:00Z"), sooner);
    }

    #[test]
    fn longer_is_for_exactly_the_person_who_was_signed() {
        let r = with(&[0, 1]);
        let later = "2027-02-01T00:00:00Z";
        let (u0, u1, f0, f1) = (user(0), user(1), fp(0), fp(1));
        let long = |r: &Value, change: &dyn Fn(&mut Who)| {
            let mut w = who(&u0, "林一", &f0);
            (w.until, w.sponsor) = (later, C2);
            change(&mut w);
            // what `change` borrows lives in this test
            plan_user_extend(r, &w)
        };
        let (out, before) = long(&r, &|_| ()).unwrap();
        let mut want = r.clone();
        want["members"][1]["keys"][0]["expires"] = json!(later);
        want["members"][1]["sponsor"] = json!(C2);
        assert_eq!((out, before.as_str()), (want, C1), "reason: only_these_two");

        let unknown = Some(UserBad::UserUnknown);
        assert_eq!(long(&r, &|w| w.user = "u-1").err(), unknown);
        assert_eq!(long(&r, &|w| w.name = "陳二").err(), unknown);
        assert_eq!(long(&r, &|w| w.site = "site4").err(), unknown);
        assert_eq!(long(&r, &|w| w.user = "m-01").err(), unknown);
        let other = who(&u1, "林一", &f0);
        assert_eq!(plan_user_extend(&r, &other).err(), unknown);
        let other = who(&u0, "林一", &f1);
        assert_eq!(plan_user_extend(&r, &other).err(), unknown);
        let in_state = |k: &str| {
            let mut r = r.clone();
            match k {
                "key" => r["members"][1]["keys"][0]["revoked"] = json!(NOW),
                _ => r["members"][1][k] = json!(NOW),
            }
            long(&r, &|_| ()).err()
        };
        assert_eq!(in_state("revoked"), unknown);
        assert_eq!(in_state("key"), unknown);
        assert_eq!(in_state("held"), Some(UserBad::UserHeld));
        assert_eq!(in_state("paused"), Some(UserBad::UserHeld));
    }

    #[test]
    fn who_comes_back_after_their_end_needs_a_place() {
        let mut r = with(&[0, 1, 2]);
        r["members"][1]["keys"][0]["expires"] = json!("2026-12-10T10:00:00Z");
        let (u, f) = (user(0), fp(0));
        let w = who(&u, "林一", &f);
        assert!(plan_user_extend(&r, &w).is_ok(), "reason: still_free");
        let full = plus(&r, 3, "site3").unwrap();
        assert_eq!(plan_user_extend(&full, &w).err(), Some(UserBad::SiteFull));
    }

    #[test]
    fn a_roster_nobody_could_read_is_not_written() {
        let (u, f) = (user(1), fp(1));
        let mut w = who(&u, "陳二", &f);
        let len = serde_json::to_string_pretty(&with(&[0, 1])).unwrap().len();
        w.roster_max = len + 1;
        assert!(plan_user_add(&with(&[0]), &w, &key(1)).is_ok());
        w.roster_max = len;
        let got = plan_user_add(&with(&[0]), &w, &key(1));
        assert_eq!(got, Err(UserBad::RosterFull));
        w.roster_max = 1 << 20;
        w.tenant = "t-bbb";
        let got = plan_user_add(&with(&[0]), &w, &key(1));
        assert_eq!(got, Err(UserBad::RosterUnread), "reason: another_tenant");
        // keys not migrated yet: the lines made from this roster would leave them out
        let mut old = base();
        old["members"][0]["keys"] = json!([
            {"public_key": key(5).line, "use": "ssh", "added": "2026-11-11T00:00:00Z"}]);
        let got = plus(&old, 1, "site3");
        assert_eq!(got, Err(UserBad::NotMigrated));
    }
}
