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
use crate::sshkey::SshKey;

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
    /// The roster has ssh keys not migrated yet: add waits for the migration (r1 §2).
    RosterNotMigrated,
    /// The key is another member's.
    KeyOtherMember,
    /// The key was revoked: a revoked key never comes back.
    RevokedKey,
    /// A renewal or another site would make the key end sooner while it also opens another
    /// site: that site's files would keep the later end (afb95 L2 on bc543f24ed).
    WouldShorten,
    /// `--expect-fp` was not given.
    ExpectFpMissing,
    /// `--expect-fp`, or the request's fingerprint, is not the key's.
    ExpectFpMismatch,
    /// The ticket is neither a request id nor a signed sheet's word.
    TicketShape,
    /// No request with that id for this tenant.
    TicketUnknown,
    /// The request was used already.
    TicketUsed,
    /// The request is another tenant's, site's or member's.
    TicketMismatch,
    /// The member has not confirmed the request.
    NotConfirmed,
    /// A signed sheet's ticket for a tenant that is not one of ours.
    SignNotInternal,
    /// The request's public key is not the key given (r1 §3, afb95 N1).
    KeyMismatch,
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
            SshKeyBad::RosterNotMigrated => "roster_not_migrated",
            SshKeyBad::KeyOtherMember => "key_other_member",
            SshKeyBad::RevokedKey => "revoked_key",
            SshKeyBad::WouldShorten => "would_shorten",
            SshKeyBad::ExpectFpMissing => "expect_fp_missing",
            SshKeyBad::ExpectFpMismatch => "expect_fp_mismatch",
            SshKeyBad::TicketShape => "ticket_shape",
            SshKeyBad::TicketUnknown => "ticket_unknown",
            SshKeyBad::TicketUsed => "ticket_used",
            SshKeyBad::TicketMismatch => "ticket_mismatch",
            SshKeyBad::NotConfirmed => "not_confirmed",
            SshKeyBad::SignNotInternal => "sign_not_internal",
            SshKeyBad::KeyMismatch => "key_mismatch",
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

/// The site's record must name the roster's tenant (r1 §3).
fn tenant_ok(read: &roster::Roster, site_tenant: Option<&str>) -> Result<(), SshKeyBad> {
    match site_tenant {
        None => Err(SshKeyBad::BadSite),
        Some(t) if t != read.tenant_id => Err(SshKeyBad::TenantMismatch),
        Some(_) => Ok(()),
    }
}

/// The member `id` of the roster and its place, when it is there and not revoked (`raw` = the
/// roster's `members`, in the order [`roster::parse`] keeps).
fn live_member<'r>(
    read: &'r roster::Roster,
    raw: &[Value],
    id: &str,
) -> Result<(usize, &'r roster::Member), SshKeyBad> {
    let (i, m) = read
        .members
        .iter()
        .enumerate()
        .find(|(_, m)| m.identity_id == id)
        .ok_or(SshKeyBad::MemberUnknown)?;
    if raw
        .get(i)
        .and_then(|m| m.get("revoked"))
        .is_some_and(|r| !r.is_null())
    {
        return Err(SshKeyBad::MemberRevoked);
    }
    Ok((i, m))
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
    revoke(roster, site_tenant, code, fp, Some(by), now)
}

/// [`plan_remove`] of a removal that was already allowed and then cut off: who asked was judged
/// when it began, and is not judged again (pv21 §5d; that member may be gone since).
pub fn plan_finish_remove(
    roster: &Value,
    site_tenant: Option<&str>,
    code: &str,
    fp: &str,
    now: &str,
) -> Result<Value, SshKeyBad> {
    revoke(roster, site_tenant, code, fp, None, now)
}

fn revoke(
    roster: &Value,
    site_tenant: Option<&str>,
    code: &str,
    fp: &str,
    by: Option<&str>,
    now: &str,
) -> Result<Value, SshKeyBad> {
    let text = serde_json::to_string(roster).map_err(|_| SshKeyBad::RosterUnread)?;
    let read = roster::parse(&text, &[code]).map_err(|_| SshKeyBad::RosterUnread)?;
    tenant_ok(&read, site_tenant)?;
    if created_secs(now).is_none() {
        return Err(SshKeyBad::ClockUnread);
    }
    let raw = roster
        .get("members")
        .and_then(Value::as_array)
        .ok_or(SshKeyBad::RosterUnread)?;
    let by = by.map(|id| live_member(&read, raw, id)).transpose()?;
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
    if let Some((bi, byer)) = by {
        let own = mi == bi;
        if own && !administers(byer, code) {
            return Err(SshKeyBad::NotAdmin);
        }
        if !own && !(byer.roles.contains(&Role::Owner) && administers(byer, code)) {
            return Err(SshKeyBad::NotOwnKey);
        }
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

/// The word a signed sheet's ticket starts with.
const SHEET_PREFIX: &str = "SIGN-";

/// Who asked for a key: a member's confirmed request, or a signed sheet of ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ticket<'a> {
    /// `R-<16 hex>`: the request file P4-a wrote, read by the host.
    Request(&'a str),
    /// A signed sheet's word (the sheet prefix, then 1..=80 of letters, digits, `.`, `_`,
    /// `-`): only for our own tenants.
    Sign(&'a str),
}

impl<'a> Ticket<'a> {
    /// `--ticket`'s word: `R-` and 16 lower-case hex digits, or a signed sheet's word.
    pub fn parse(word: &'a str) -> Result<Ticket<'a>, SshKeyBad> {
        if let Some(hex) = word.strip_prefix("R-") {
            if hex.len() == 16 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                return Ok(Ticket::Request(word));
            }
        } else if let Some(rest) = word.strip_prefix(SHEET_PREFIX) {
            let ok = (1..=80).contains(&rest.len())
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
            if ok {
                return Ok(Ticket::Sign(word));
            }
        }
        Err(SshKeyBad::TicketShape)
    }
}

/// One `site ssh-key add`.
#[derive(Debug, Clone, Copy)]
pub struct AddAsk<'a> {
    /// The site.
    pub code: &'a str,
    /// The member the key is for.
    pub member: &'a str,
    /// The key, read and encoded again by the host from `--key-file`.
    pub key: &'a SshKey,
    /// The fingerprint the host took of `key.blob`: the only one used as a value.
    pub fingerprint: &'a str,
    /// `--days`.
    pub days: Option<u16>,
    /// `--until`.
    pub until: Option<&'a str>,
    /// `--ticket`.
    pub ticket: Ticket<'a>,
    /// `--expect-fp`: compared, never used as a value.
    pub expect_fp: Option<&'a str>,
    /// Now, `YYYY-MM-DDThh:mm:ssZ`.
    pub now: &'a str,
    /// For [`Ticket::Request`], the request file the host read for that id (`None`: none).
    pub request: Option<&'a Value>,
}

/// What an add did to the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddKind {
    /// A key the roster did not hold.
    New,
    /// The member's key at this site again: a new end.
    Renew,
    /// The member's key, now also at this site (and the new end).
    NewSite,
}

/// The request's text field `k`.
fn req_text<'v>(r: &'v Value, k: &str) -> Option<&'v str> {
    r.get(k).and_then(Value::as_str)
}

/// Checks the ticket against the ask (r1 §3, afb95 N1): a request must be for this tenant,
/// site and member, confirmed and not used, and hold exactly this key; a signed sheet only
/// for one of our own tenants.
fn ticket_ok(ask: &AddAsk, tenant: &str, internal: &[&str]) -> Result<(), SshKeyBad> {
    match ask.ticket {
        Ticket::Sign(_) => {
            if internal.contains(&tenant) {
                Ok(())
            } else {
                Err(SshKeyBad::SignNotInternal)
            }
        }
        Ticket::Request(id) => {
            let r = ask.request.ok_or(SshKeyBad::TicketUnknown)?;
            if req_text(r, "id") != Some(id) {
                return Err(SshKeyBad::TicketUnknown);
            }
            let same = req_text(r, "tenant") == Some(tenant)
                && req_text(r, "site") == Some(ask.code)
                && req_text(r, "member") == Some(ask.member);
            if !same {
                return Err(SshKeyBad::TicketMismatch);
            }
            if r.get("used_at").is_some_and(|v| !v.is_null()) {
                return Err(SshKeyBad::TicketUsed);
            }
            if r.get("confirmed_at").is_none_or(Value::is_null) {
                return Err(SshKeyBad::NotConfirmed);
            }
            if req_text(r, "public_key") != Some(ask.key.line.as_str()) {
                return Err(SshKeyBad::KeyMismatch);
            }
            if req_text(r, "fingerprint") != Some(ask.fingerprint) {
                return Err(SshKeyBad::ExpectFpMismatch);
            }
            Ok(())
        }
    }
}

/// The roster with the key added for `ask.member` at `ask.code` until the end
/// [`until_word`] gives, for the site whose record names `site_tenant`; with what kind of
/// add it was and the end. `internal` = our own tenants (a signed sheet's ticket is only for
/// them). Refused while the roster has keys not migrated, and for a key that is another
/// member's or was revoked (P2a-0 r1 §2, §3, §6).
pub fn plan_add(
    roster: &Value,
    site_tenant: Option<&str>,
    internal: &[&str],
    ask: &AddAsk,
) -> Result<(Value, AddKind, String), SshKeyBad> {
    let text = serde_json::to_string(roster).map_err(|_| SshKeyBad::RosterUnread)?;
    let read = roster::parse(&text, &[ask.code]).map_err(|_| SshKeyBad::RosterUnread)?;
    tenant_ok(&read, site_tenant)?;
    if roster::unmigrated_ssh_keys(&read) > 0 {
        return Err(SshKeyBad::RosterNotMigrated);
    }
    let raw = roster
        .get("members")
        .and_then(Value::as_array)
        .ok_or(SshKeyBad::RosterUnread)?;
    let (mi, member) = live_member(&read, raw, ask.member)?;
    if !administers(member, ask.code) {
        return Err(SshKeyBad::NotAdmin);
    }
    match ask.expect_fp {
        None => return Err(SshKeyBad::ExpectFpMissing),
        Some(fp) if fp != ask.fingerprint => return Err(SshKeyBad::ExpectFpMismatch),
        Some(_) => {}
    }
    ticket_ok(ask, &read.tenant_id, internal)?;
    let end = until_word(ask.days, ask.until, ask.now)?;
    // the key anywhere in the roster (an entry key with the same text included)
    let mut at = None;
    for (i, m) in read.members.iter().enumerate() {
        for (j, k) in m.keys.iter().enumerate() {
            if k.public_key == ask.key.line {
                at = Some((
                    i,
                    j,
                    k.usage,
                    k.revoked,
                    k.sites.iter().any(|s| s == ask.code),
                ));
            }
        }
    }
    let mut out = roster.clone();
    let kind = match at {
        Some((i, ..)) if i != mi => return Err(SshKeyBad::KeyOtherMember),
        Some((_, _, KeyUse::Entry, ..)) => return Err(SshKeyBad::KeyOtherMember),
        Some((_, _, _, true, _)) => return Err(SshKeyBad::RevokedKey),
        Some((_, j, _, false, here)) => {
            // the end is the key's, at every site it opens: only this site's files are
            // rewritten, so an end sooner than now written is refused while it opens another
            let was = read.members.get(mi).and_then(|m| m.keys.get(j));
            let elsewhere = was.is_some_and(|k| k.sites.iter().any(|s| s != ask.code));
            let sooner = was
                .and_then(|k| k.expires.as_deref())
                .is_some_and(|e| end.as_str() < e);
            if elsewhere && sooner {
                return Err(SshKeyBad::WouldShorten);
            }
            let key = out
                .get_mut("members")
                .and_then(|m| m.get_mut(mi))
                .and_then(|m| m.get_mut("keys"))
                .and_then(|ks| ks.get_mut(j))
                .and_then(Value::as_object_mut)
                .ok_or(SshKeyBad::RosterUnread)?;
            key.insert(String::from("expires"), Value::String(end.clone()));
            if here {
                AddKind::Renew
            } else {
                let sites = key
                    .get_mut("sites")
                    .and_then(Value::as_array_mut)
                    .ok_or(SshKeyBad::RosterUnread)?;
                sites.push(Value::String(String::from(ask.code)));
                AddKind::NewSite
            }
        }
        None => {
            let keys = out
                .get_mut("members")
                .and_then(|m| m.get_mut(mi))
                .and_then(|m| m.get_mut("keys"))
                .and_then(Value::as_array_mut)
                .ok_or(SshKeyBad::RosterUnread)?;
            keys.push(serde_json::json!({
                "public_key": ask.key.line,
                "use": "ssh",
                "fingerprint": ask.fingerprint,
                "added": ask.now,
                "expires": end,
                "sites": [ask.code],
                "revoked": null,
            }));
            AddKind::New
        }
    };
    // what is written reads back as a roster
    let written = serde_json::to_string(&out).map_err(|_| SshKeyBad::RosterUnread)?;
    roster::parse(&written, &[ask.code]).map_err(|_| SshKeyBad::RosterUnread)?;
    Ok((out, kind, end))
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

    /// A person let into one site by ssh: an owner removes their key (held, paused or not), they remove
    /// and add nothing themselves, nobody adds them a key, and an owner's add leaves them as is.
    #[test]
    fn an_ssh_user_is_removed_by_an_owner_and_given_no_key() {
        const USER: &str = "u-00000000000000aa";
        let since = || json!("2026-12-09T00:00:00Z");
        for (held, paused) in [
            (Value::Null, Value::Null),
            (since(), Value::Null),
            (Value::Null, since()),
            (since(), since()),
        ] {
            let mut r = roster();
            r["members"][1] = json!({"identity_id": USER, "roles": ["ssh"], "scope": ["site1"],
                "sponsor": "c-0123456789abcdef", "held": held, "paused": paused, "keys": [ssh(KEY_B, FP_B, &["site1"])]});
            let out = plan_remove(&r, Some("t1"), "site1", FP_B, "o1", NOW).unwrap();
            assert_eq!(revoked_of(&out, 1), json!(NOW), "reason: owner_removes");
            let mut back = out.clone();
            back["members"][1]["keys"][0]["revoked"] = Value::Null;
            assert_eq!(back, r, "reason: only_that_key_changed");
            let own = plan_remove(&r, Some("t1"), "site1", FP_B, USER, NOW);
            assert_eq!(own, Err(SshKeyBad::NotAdmin), "reason: not_their_own");
            let other = plan_remove(&r, Some("t1"), "site1", FP_A, USER, NOW);
            assert_eq!(other, Err(SshKeyBad::NotOwnKey), "reason: nor_another");
            let k = key_d();
            let add = |who| {
                let a = ask(&k, who, Ticket::Sign(SHEET));
                plan_add(&r, Some("t1"), &["t1"], &a).map(|x| x.0)
            };
            assert_eq!(add(USER), Err(SshKeyBad::NotAdmin), "reason: no_second_key");
            assert_eq!(add("o1").unwrap()["members"][1], r["members"][1]);
            // their own key again, with a later end
            let b = crate::sshkey::valid_ssh_key(KEY_B).unwrap();
            let mut again = ask(&b, USER, Ticket::Sign(SHEET));
            (again.fingerprint, again.expect_fp) = (FP_B, Some(FP_B));
            let longer = plan_add(&r, Some("t1"), &["t1"], &again).map(|x| x.0);
            assert_eq!(longer, Err(SshKeyBad::NotAdmin), "reason: not_made_longer");
        }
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
        // a removal cut off is finished without judging who asked again; the rest is as ever
        assert_eq!(
            plan_finish_remove(&r, Some("t1"), "site1", FP_B, NOW),
            plan_remove(&r, Some("t1"), "site1", FP_B, "o1", NOW)
        );
        assert_eq!(
            plan_finish_remove(&r, Some("t2"), "site1", FP_B, NOW),
            Err(SshKeyBad::TenantMismatch)
        );
        assert_eq!(
            plan_finish_remove(&r, Some("t1"), "site2", FP_B, NOW),
            Err(SshKeyBad::FpUnknown)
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
    const KEY_D: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMD";
    const FP_D: &str = "SHA256:ddddddddddddddddddddddddddddddddddddddddddd";
    const SHEET: &str = "SIGN-devsite-2b";
    const REQ: &str = "R-0123456789abcdef";

    fn key_d() -> crate::sshkey::SshKey {
        crate::sshkey::valid_ssh_key(KEY_D).unwrap()
    }

    fn ask<'a>(key: &'a crate::sshkey::SshKey, member: &'a str, ticket: Ticket<'a>) -> AddAsk<'a> {
        AddAsk {
            code: "site1",
            member,
            key,
            fingerprint: FP_D,
            days: None,
            until: Some("202612220000Z"),
            ticket,
            expect_fp: Some(FP_D),
            now: NOW,
            request: None,
        }
    }

    fn request() -> Value {
        json!({"id": REQ, "tenant": "t1", "site": "site1", "member": "o1", "public_key": KEY_D,
               "fingerprint": FP_D, "created": NOW, "confirmed_at": NOW, "used_at": null})
    }

    /// A new key: appended to the member's keys with its fingerprint, end and this one site;
    /// the same key again at the site is a renewal (a new end), at another site a new site.
    #[test]
    fn an_add_writes_one_key_for_one_site_until_its_end() {
        let k = key_d();
        let (out, kind, end) = plan_add(
            &roster(),
            Some("t1"),
            &["t1"],
            &ask(&k, "o1", Ticket::Sign(SHEET)),
        )
        .unwrap();
        assert_eq!((kind, end.as_str()), (AddKind::New, "2026-12-22T00:00:00Z"));
        let added = &out["members"][0]["keys"][1];
        assert_eq!(added["public_key"], json!(KEY_D));
        assert_eq!(added["fingerprint"], json!(FP_D));
        assert_eq!(added["sites"], json!(["site1"]));
        assert_eq!(added["expires"], json!("2026-12-22T00:00:00Z"));
        assert_eq!(added["added"], json!(NOW));
        assert_eq!(added["use"], json!("ssh"));
        let mut back = out.clone();
        back["members"][0]["keys"].as_array_mut().unwrap().pop();
        assert_eq!(back, roster(), "reason: only_the_key_added");
        let mut later = ask(&k, "o1", Ticket::Sign(SHEET));
        later.until = Some("202701100000Z");
        let (again, kind, _) = plan_add(&out, Some("t1"), &["t1"], &later).unwrap();
        assert_eq!(kind, AddKind::Renew);
        assert_eq!(
            again["members"][0]["keys"][1]["expires"],
            json!("2027-01-10T00:00:00Z")
        );
        assert_eq!(again["members"][0]["keys"][1]["sites"], json!(["site1"]));
        later.code = "site2";
        let (two, kind, _) = plan_add(&out, Some("t1"), &["t1"], &later).unwrap();
        assert_eq!(kind, AddKind::NewSite);
        assert_eq!(
            two["members"][0]["keys"][1]["sites"],
            json!(["site1", "site2"])
        );
        // afb95 L2: sooner is refused while the key opens another site, at either site
        let mut sooner = ask(&k, "o1", Ticket::Sign(SHEET));
        sooner.until = Some("202612200000Z");
        assert_eq!(
            plan_add(&two, Some("t1"), &["t1"], &sooner).map(|x| x.1),
            Err(SshKeyBad::WouldShorten)
        );
        sooner.code = "site2";
        assert_eq!(
            plan_add(&two, Some("t1"), &["t1"], &sooner).map(|x| x.1),
            Err(SshKeyBad::WouldShorten)
        );
        // at its only site, sooner is a renewal (that site's files are rewritten); later is
        // taken at every site
        sooner.code = "site1";
        let (short, kind, _) = plan_add(&again, Some("t1"), &["t1"], &sooner).unwrap();
        assert_eq!(kind, AddKind::Renew);
        assert_eq!(
            short["members"][0]["keys"][1]["expires"],
            json!("2026-12-20T00:00:00Z")
        );
        let mut far = ask(&k, "o1", Ticket::Sign(SHEET));
        far.until = Some("202702010000Z");
        assert_eq!(
            plan_add(&two, Some("t1"), &["t1"], &far).map(|x| x.1),
            Ok(AddKind::Renew)
        );
    }

    /// Who and which key: the site the tenant's, the roster migrated, a member who
    /// administers the site and is not revoked, the fingerprint expected, a key that is not
    /// another member's and was never revoked.
    #[test]
    fn an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint() {
        let k = key_d();
        let r = roster();
        let sheet = Ticket::Sign(SHEET);
        let go = |r: &Value, t: Option<&str>, a: &AddAsk| plan_add(r, t, &["t1"], a).map(|x| x.1);
        assert_eq!(
            go(&r, Some("t2"), &ask(&k, "o1", sheet)),
            Err(SshKeyBad::TenantMismatch)
        );
        assert_eq!(go(&r, None, &ask(&k, "o1", sheet)), Err(SshKeyBad::BadSite));
        assert_eq!(
            go(&r, Some("t1"), &ask(&k, "zz", sheet)),
            Err(SshKeyBad::MemberUnknown)
        );
        assert_eq!(
            go(&r, Some("t1"), &ask(&k, "r1", sheet)),
            Err(SshKeyBad::MemberRevoked)
        );
        assert_eq!(
            go(&r, Some("t1"), &ask(&k, "e1", sheet)),
            Err(SshKeyBad::NotAdmin)
        );
        let mut a = ask(&k, "o1", sheet);
        a.expect_fp = None;
        assert_eq!(go(&r, Some("t1"), &a), Err(SshKeyBad::ExpectFpMissing));
        a.expect_fp = Some(FP_A);
        assert_eq!(go(&r, Some("t1"), &a), Err(SshKeyBad::ExpectFpMismatch));
        let b = crate::sshkey::valid_ssh_key(KEY_B).unwrap();
        let mut other = ask(&b, "o1", sheet);
        other.fingerprint = FP_B;
        other.expect_fp = Some(FP_B);
        assert_eq!(go(&r, Some("t1"), &other), Err(SshKeyBad::KeyOtherMember));
        let mut gone = roster();
        gone["members"][0]["keys"][0]["revoked"] = json!(NOW);
        let a0 = crate::sshkey::valid_ssh_key(KEY_A).unwrap();
        let mut revoked = ask(&a0, "o1", sheet);
        revoked.fingerprint = FP_A;
        revoked.expect_fp = Some(FP_A);
        assert_eq!(go(&gone, Some("t1"), &revoked), Err(SshKeyBad::RevokedKey));
        // a roster with a key not migrated waits for the migration
        let mut old = roster();
        old["members"][1]["keys"][0]
            .as_object_mut()
            .unwrap()
            .remove("expires");
        assert_eq!(
            go(&old, Some("t1"), &ask(&k, "o1", sheet)),
            Err(SshKeyBad::RosterNotMigrated)
        );
        // the end is until_word's
        let mut far = ask(&k, "o1", sheet);
        far.until = Some("202812010000Z");
        assert_eq!(go(&r, Some("t1"), &far), Err(SshKeyBad::UntilTooFar));
    }

    /// A signed sheet only for our own tenants; a request only when it is this tenant's,
    /// site's and member's, confirmed, unused and holds exactly this key and fingerprint.
    #[test]
    fn a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key() {
        let k = key_d();
        let r = roster();
        assert_eq!(
            plan_add(&r, Some("t1"), &[], &ask(&k, "o1", Ticket::Sign(SHEET))).map(|x| x.1),
            Err(SshKeyBad::SignNotInternal)
        );
        let go = |req: Option<&Value>| {
            let mut a = ask(&k, "o1", Ticket::Request(REQ));
            a.request = req;
            plan_add(&r, Some("t1"), &[], &a).map(|x| x.1)
        };
        assert_eq!(go(Some(&request())), Ok(AddKind::New));
        assert_eq!(go(None), Err(SshKeyBad::TicketUnknown));
        let with = |k: &str, v: Value| {
            let mut q = request();
            q[k] = v;
            q
        };
        assert_eq!(
            go(Some(&with("id", json!("R-ffffffffffffffff")))),
            Err(SshKeyBad::TicketUnknown)
        );
        assert_eq!(
            go(Some(&with("site", json!("site2")))),
            Err(SshKeyBad::TicketMismatch)
        );
        assert_eq!(
            go(Some(&with("member", json!("a1")))),
            Err(SshKeyBad::TicketMismatch)
        );
        assert_eq!(
            go(Some(&with("tenant", json!("t2")))),
            Err(SshKeyBad::TicketMismatch)
        );
        assert_eq!(
            go(Some(&with("used_at", json!(NOW)))),
            Err(SshKeyBad::TicketUsed)
        );
        assert_eq!(
            go(Some(&with("confirmed_at", Value::Null))),
            Err(SshKeyBad::NotConfirmed)
        );
        assert_eq!(
            go(Some(&with("public_key", json!(KEY_C)))),
            Err(SshKeyBad::KeyMismatch)
        );
        assert_eq!(
            go(Some(&with("fingerprint", json!(FP_C)))),
            Err(SshKeyBad::ExpectFpMismatch)
        );
        // the ticket's shape
        assert_eq!(Ticket::parse(REQ), Ok(Ticket::Request(REQ)));
        assert_eq!(Ticket::parse(SHEET), Ok(Ticket::Sign(SHEET)));
        for bad in [
            "R-0123456789ABCDEF",
            "R-0123",
            "SIGN-",
            "SIGN-a b",
            "sign-x",
            "",
            "X-1",
        ] {
            assert_eq!(Ticket::parse(bad), Err(SshKeyBad::TicketShape), "{bad}");
        }
        assert_eq!(SshKeyBad::KeyMismatch.as_str(), "key_mismatch");
    }
}
