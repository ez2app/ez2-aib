// SPDX-License-Identifier: Apache-2.0
//! What `site ssh-key` changes in a roster (P2a-0 r1 §3, r2 §A / §E, r4 §K): pure planning,
//! no I/O. The host command reads the roster and the site record, calls these, writes the
//! result and then the key files ([`crate::roster::jump_lines`], [`crate::roster::ct_lines`]).
//!
//! - [`until_word`]: a key's end from `--days` or `--until`, on the minute, never past a
//!   year from now.
//! - [`plan_remove`]: the key is written `revoked` (all its sites at once: a key that was
//!   handed somewhere it should not be is not half taken back). Always possible, also while
//!   the roster has keys left to migrate (r1 §2, 5b560 ①). Who removes is checked against
//!   the roster (r2 §E): someone else's key needs an owner who administers the site, one's
//!   own key needs administering it.
//!
//! Every refusal is one fixed word ([`SshKeyBad::as_str`]), the words of r1 §6 and the
//! addenda; nothing of a key is echoed.

use alloc::string::String;
use serde_json::Value;

use crate::customer::Role;
use crate::fresh::{created_secs, utc_stamp};
use crate::roster::{self, administers, KeyUse};

/// The longest a key is given, in days (DESIGN-customer-sshkey r7 §5).
pub const MAX_DAYS: u16 = 365;

const DAY_SECS: u64 = 86_400;

/// Why a change was refused: nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshKeyBad {
    /// The site has no record, or its record names no tenant.
    BadSite,
    /// The site is another tenant's than the roster's.
    TenantMismatch,
    /// The roster does not read ([`crate::roster::parse`]).
    RosterUnread,
    /// The time given as now does not read.
    ClockUnread,
    /// `--by` is not a member of the roster.
    MemberUnknown,
    /// `--by` is a revoked member.
    MemberRevoked,
    /// `--by` does not administer the site.
    NotAdmin,
    /// `--by` may not remove someone else's key (only an owner who administers the site).
    NotOwnKey,
    /// No ssh key of the roster with that fingerprint opens the site.
    FpUnknown,
    /// `--days` outside 1..=365, or neither `--days` nor `--until`.
    DaysRange,
    /// `--until` is not `YYYYMMDDhhmmZ`.
    UntilShape,
    /// `--until` is not after now.
    UntilPast,
    /// `--until` is more than a year from now.
    UntilTooFar,
    /// Both `--days` and `--until`.
    DaysAndUntil,
}

impl SshKeyBad {
    /// The fixed word of the refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            SshKeyBad::BadSite => "bad_site",
            SshKeyBad::TenantMismatch => "tenant_mismatch",
            SshKeyBad::RosterUnread => "roster_unread",
            SshKeyBad::ClockUnread => "clock_unread",
            SshKeyBad::MemberUnknown => "member_unknown",
            SshKeyBad::MemberRevoked => "member_revoked",
            SshKeyBad::NotAdmin => "not_admin",
            SshKeyBad::NotOwnKey => "not_own_key",
            SshKeyBad::FpUnknown => "fp_unknown",
            SshKeyBad::DaysRange => "days_range",
            SshKeyBad::UntilShape => "until_shape",
            SshKeyBad::UntilPast => "until_past",
            SshKeyBad::UntilTooFar => "until_too_far",
            SshKeyBad::DaysAndUntil => "days_and_until",
        }
    }
}

/// `--until`'s `YYYYMMDDhhmmZ` as seconds since the epoch; `None` for anything else.
fn cli_until_secs(u: &str) -> Option<u64> {
    let b = u.as_bytes();
    if b.len() != 13 || b[12] != b'Z' || !b[..12].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let text = alloc::format!(
        "{}-{}-{}T{}:{}:00Z",
        u.get(0..4)?,
        u.get(4..6)?,
        u.get(6..8)?,
        u.get(8..10)?,
        u.get(10..12)?
    );
    created_secs(&text)
}

/// A key's end as the roster writes it (`YYYY-MM-DDThh:mm:00Z`): `days` from `now` cut down
/// to the minute, or `until` (`YYYYMMDDhhmmZ`), which must be after `now` and at most
/// [`MAX_DAYS`] days from it. Exactly one of the two.
pub fn until_word(days: Option<u16>, until: Option<&str>, now: &str) -> Result<String, SshKeyBad> {
    let now = created_secs(now).ok_or(SshKeyBad::ClockUnread)?;
    let end = match (days, until) {
        (Some(_), Some(_)) => return Err(SshKeyBad::DaysAndUntil),
        (None, None) => return Err(SshKeyBad::DaysRange),
        (Some(d), None) => {
            if !(1..=MAX_DAYS).contains(&d) {
                return Err(SshKeyBad::DaysRange);
            }
            (now + u64::from(d) * DAY_SECS) / 60 * 60
        }
        (None, Some(u)) => {
            let end = cli_until_secs(u).ok_or(SshKeyBad::UntilShape)?;
            if end <= now {
                return Err(SshKeyBad::UntilPast);
            }
            if end > now + u64::from(MAX_DAYS) * DAY_SECS {
                return Err(SshKeyBad::UntilTooFar);
            }
            end
        }
    };
    Ok(utc_stamp(end))
}

/// The roster with the ssh key `fp` written `revoked` at `now`, asked by member `by` at
/// site `code` whose record names tenant `site_tenant` (r2 §A, §E). A key already revoked
/// gives the roster back unchanged: removing twice is not an error, and the key files are
/// rewritten all the same. The key must be an ssh key opening `code`.
pub fn plan_remove(
    roster: &Value,
    site_tenant: Option<&str>,
    code: &str,
    fp: &str,
    by: &str,
    now: &str,
) -> Result<Value, SshKeyBad> {
    let text = serde_json::to_string(roster).map_err(|_| SshKeyBad::RosterUnread)?;
    let read = roster::parse(&text, &[code]).map_err(|_| SshKeyBad::RosterUnread)?;
    match site_tenant {
        None => return Err(SshKeyBad::BadSite),
        Some(t) if t != read.tenant_id => return Err(SshKeyBad::TenantMismatch),
        Some(_) => {}
    }
    if created_secs(now).is_none() {
        return Err(SshKeyBad::ClockUnread);
    }
    let raw = roster
        .get("members")
        .and_then(Value::as_array)
        .ok_or(SshKeyBad::RosterUnread)?;
    let (bi, byer) = read
        .members
        .iter()
        .enumerate()
        .find(|(_, m)| m.identity_id == by)
        .ok_or(SshKeyBad::MemberUnknown)?;
    if raw
        .get(bi)
        .and_then(|m| m.get("revoked"))
        .is_some_and(|r| !r.is_null())
    {
        return Err(SshKeyBad::MemberRevoked);
    }
    // parse keeps the order of members and keys: (mi, ki) is the same key in both
    let mut at = None;
    for (mi, m) in read.members.iter().enumerate() {
        for (ki, k) in m.keys.iter().enumerate() {
            let named = raw
                .get(mi)
                .and_then(|m| m.get("keys"))
                .and_then(|ks| ks.get(ki))
                .and_then(|k| k.get("fingerprint"))
                .and_then(Value::as_str)
                == Some(fp);
            if named && k.usage == KeyUse::Ssh && k.sites.iter().any(|s| s == code) {
                at = Some((mi, ki));
            }
        }
    }
    let (mi, ki) = at.ok_or(SshKeyBad::FpUnknown)?;
    let own = mi == bi;
    if own && !administers(byer, code) {
        return Err(SshKeyBad::NotAdmin);
    }
    if !own && !(byer.roles.contains(&Role::Owner) && administers(byer, code)) {
        return Err(SshKeyBad::NotOwnKey);
    }
    let mut out = roster.clone();
    let key = out
        .get_mut("members")
        .and_then(|m| m.get_mut(mi))
        .and_then(|m| m.get_mut("keys"))
        .and_then(|ks| ks.get_mut(ki))
        .and_then(Value::as_object_mut)
        .ok_or(SshKeyBad::RosterUnread)?;
    if key.get("revoked").is_some_and(|r| !r.is_null()) {
        return Ok(roster.clone());
    }
    key.insert(String::from("revoked"), Value::String(String::from(now)));
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: &str = "2026-12-10T08:30:15Z";
    const KEY_A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const KEY_B: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
    const KEY_C: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC";
    const FP_A: &str = "SHA256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const FP_B: &str = "SHA256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const FP_C: &str = "SHA256:ccccccccccccccccccccccccccccccccccccccccccc";

    fn ssh(key: &str, fp: &str, sites: &[&str]) -> Value {
        json!({"public_key": key, "use": "ssh", "fingerprint": fp, "added": "2026-12-01T00:00:00Z",
               "expires": "2027-01-01T00:00:00Z", "sites": sites, "revoked": null})
    }

    /// owner o1 (tenant), admin a1 (site1 only), editor e1, a revoked admin r1.
    fn roster() -> Value {
        json!({"tenant_id": "t1", "members": [
            {"identity_id": "o1", "roles": ["owner"], "scope": "tenant", "keys": [ssh(KEY_A, FP_A, &["site1", "site2"])]},
            {"identity_id": "a1", "roles": ["admin"], "scope": ["site1"], "keys": [ssh(KEY_B, FP_B, &["site1"])]},
            {"identity_id": "e1", "roles": ["editor"], "scope": "tenant", "keys": []},
            {"identity_id": "r1", "roles": ["admin"], "scope": "tenant", "revoked": "2026-12-02T00:00:00Z",
             "keys": [ssh(KEY_C, FP_C, &["site1"])]}
        ]})
    }

    fn revoked_of(v: &Value, member: usize) -> Value {
        v["members"][member]["keys"][0]["revoked"].clone()
    }

    /// --days: from now, cut to the minute, 1..=365; --until: YYYYMMDDhhmmZ after now and at
    /// most a year away; exactly one of them.
    #[test]
    fn a_keys_end_is_on_the_minute_and_within_a_year() {
        assert_eq!(
            until_word(Some(1), None, NOW),
            Ok(String::from("2026-12-11T08:30:00Z"))
        );
        assert_eq!(
            until_word(Some(365), None, NOW),
            Ok(String::from("2027-12-10T08:30:00Z"))
        );
        assert_eq!(until_word(Some(0), None, NOW), Err(SshKeyBad::DaysRange));
        assert_eq!(until_word(Some(366), None, NOW), Err(SshKeyBad::DaysRange));
        assert_eq!(until_word(None, None, NOW), Err(SshKeyBad::DaysRange));
        assert_eq!(
            until_word(Some(30), Some("202701010000Z"), NOW),
            Err(SshKeyBad::DaysAndUntil)
        );
        assert_eq!(
            until_word(None, Some("202701010000Z"), NOW),
            Ok(String::from("2027-01-01T00:00:00Z"))
        );
        assert_eq!(
            until_word(None, Some("202612100830Z"), NOW),
            Err(SshKeyBad::UntilPast)
        );
        assert_eq!(
            until_word(None, Some("202612100831Z"), NOW),
            Ok(String::from("2026-12-10T08:31:00Z"))
        );
        assert_eq!(
            until_word(None, Some("202712100830Z"), NOW),
            Ok(String::from("2027-12-10T08:30:00Z"))
        );
        assert_eq!(
            until_word(None, Some("202712100831Z"), NOW),
            Err(SshKeyBad::UntilTooFar)
        );
        for bad in [
            "20270101000Z",
            "2027010100000",
            "202701010000",
            "2027-01-01T00:00Z",
            "202713010000Z",
            "20270101000aZ",
            "202701012400Z",
        ] {
            assert_eq!(
                until_word(None, Some(bad), NOW),
                Err(SshKeyBad::UntilShape),
                "{bad}"
            );
        }
        // an end exactly at now is past too
        assert_eq!(
            until_word(None, Some("202612100830Z"), "2026-12-10T08:30:00Z"),
            Err(SshKeyBad::UntilPast)
        );
        assert_eq!(
            until_word(Some(1), None, "yesterday"),
            Err(SshKeyBad::ClockUnread)
        );
        // what the roster then reads back
        let end = until_word(Some(90), None, NOW).unwrap();
        let mut r = roster();
        r["members"][0]["keys"][0]["expires"] = json!(end);
        assert!(roster::parse(&serde_json::to_string(&r).unwrap(), &["site1"]).is_ok());
    }

    /// An owner removes anyone's key at a site they administer; an admin only their own;
    /// an editor nobody's; a revoked or unknown member nothing. Only that key is written
    /// revoked, everything else as it was.
    #[test]
    fn who_may_remove_which_key_is_read_from_the_roster() {
        let r = roster();
        let by_owner = plan_remove(&r, Some("t1"), "site1", FP_B, "o1", NOW).unwrap();
        assert_eq!(revoked_of(&by_owner, 1), json!(NOW));
        let mut back = by_owner.clone();
        back["members"][1]["keys"][0]["revoked"] = Value::Null;
        assert_eq!(back, r, "reason: only_that_key_changed");
        let own = plan_remove(&r, Some("t1"), "site1", FP_B, "a1", NOW).unwrap();
        assert_eq!(revoked_of(&own, 1), json!(NOW));
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", FP_A, "a1", NOW),
            Err(SshKeyBad::NotOwnKey)
        );
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", FP_B, "e1", NOW),
            Err(SshKeyBad::NotOwnKey)
        );
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", FP_C, "r1", NOW),
            Err(SshKeyBad::MemberRevoked)
        );
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", FP_B, "zz", NOW),
            Err(SshKeyBad::MemberUnknown)
        );
        // an admin whose scope does not reach the site cannot remove even their own key there
        let mut far = roster();
        far["members"][1]["keys"][0]["sites"] = json!(["site1", "site2"]);
        far["members"][1]["scope"] = json!(["site1", "site2"]);
        far["members"][1]["roles"] = json!(["editor"]);
        assert_eq!(
            plan_remove(&far, Some("t1"), "site2", FP_B, "a1", NOW),
            Err(SshKeyBad::NotAdmin)
        );
    }

    /// The key must open the site; the site must be the roster's tenant's; a key already
    /// revoked is given back as it is.
    #[test]
    fn a_remove_names_one_ssh_key_of_one_site_of_the_tenant() {
        let r = roster();
        assert_eq!(
            plan_remove(&r, Some("t1"), "site2", FP_B, "o1", NOW),
            Err(SshKeyBad::FpUnknown)
        );
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", "SHA256:nope", "o1", NOW),
            Err(SshKeyBad::FpUnknown)
        );
        assert_eq!(
            plan_remove(&r, Some("t2"), "site1", FP_B, "o1", NOW),
            Err(SshKeyBad::TenantMismatch)
        );
        assert_eq!(
            plan_remove(&r, None, "site1", FP_B, "o1", NOW),
            Err(SshKeyBad::BadSite)
        );
        assert_eq!(
            plan_remove(&r, Some("t1"), "site1", FP_B, "o1", "now"),
            Err(SshKeyBad::ClockUnread)
        );
        let once = plan_remove(&r, Some("t1"), "site1", FP_B, "o1", NOW).unwrap();
        let twice = plan_remove(
            &once,
            Some("t1"),
            "site1",
            FP_B,
            "o1",
            "2026-12-11T00:00:00Z",
        );
        assert_eq!(
            twice,
            Ok(once.clone()),
            "reason: second_remove_keeps_first_time"
        );
        // a key not migrated (no sites) cannot be named at a site, but the roster still reads
        let mut old = roster();
        old["members"][1]["keys"][0]
            .as_object_mut()
            .unwrap()
            .remove("sites");
        assert_eq!(
            plan_remove(&old, Some("t1"), "site1", FP_B, "o1", NOW),
            Err(SshKeyBad::FpUnknown)
        );
        assert_eq!(
            revoked_of(
                &plan_remove(&old, Some("t1"), "site1", FP_A, "o1", NOW).unwrap(),
                0
            ),
            json!(NOW)
        );
        assert_eq!(SshKeyBad::NotOwnKey.as_str(), "not_own_key");
        assert_eq!(SshKeyBad::UntilTooFar.as_str(), "until_too_far");
    }
}
