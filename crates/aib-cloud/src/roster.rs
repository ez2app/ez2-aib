// SPDX-License-Identifier: Apache-2.0
//! The roster of one customer (4.5 §4): who may reach that tenant's sites, with which
//! roles, how far (the whole tenant or a list of sites) and with which keys — the keys
//! for the entry and the keys for logging in to a site in **one** file, so a member who
//! leaves loses both at once.
//!
//! This module reads a roster strictly and writes the two kinds of `authorized_keys`
//! lines from it. No I/O: where the file lives, who may write it and putting the lines
//! on a host are the caller's (and a signed, approved step).
//!
//! ```text
//! {"tenant_id":"t-3k9f2a","name":"…","emails":["owner@example.com"],"cloudflare_accounts":["<32 hex>"],"members":[
//!   {"identity_id":"m-01","name":"…","roles":["owner"],"scope":"tenant","keys":[
//!     {"public_key":"ssh-ed25519 AAAA…","use":"entry","device":"…","added":"2026-11-11T00:00:00Z"}]},
//!   {"identity_id":"m-02","roles":["editor","publisher","analyst"],"scope":["site3"],"keys":[…]}]}
//! ```
//!
//! Strict means: a field this module does not name refuses the whole roster, and so does
//! any value that is not what it should be. Nothing is skipped and nothing is guessed —
//! a roster that is half read would give or keep rights nobody decided.
//!
//! What a roster cannot say: whose a site is. That is the site record's `tenant_id`, and
//! the entry asks it on every request; a site in a member's list that is not this
//! tenant's is simply not reached. For the same reason a tenant id may not be a site
//! code ([`Bad::TenantIsSiteCode`], checked on every load, not only when ids are issued).
//!
//! Names (`name`, `device`) are read for their type and never written into a line.
//! A key's `fingerprint` is read for its shape only: this crate has no hash, the host
//! compares it with the key.
//!
//! An ssh key (`"use":"ssh"`, DESIGN-customer-sshkey r7 §3, §4) is one of the three kinds of
//! [`crate::sshkey`], written in the host's own base64, and carries two more fields:
//! `expires` (a time on the minute) and `sites` (the sites it opens, not empty), each read
//! strictly when written. A member who reaches one more site later does not take an old key
//! there. An entry key has neither field and stays ed25519 only. An ssh key from before
//! these fields (one of them not written) is **not migrated**: the roster still reads, its
//! entry keys and every other key work as before, and that key alone opens nothing until it
//! carries both (r7 §3; [`unmigrated_ssh_keys`] counts them for `roster check`).
//!
//! A person the customer lets into **one** site by ssh is a member with the role `ssh`, and three
//! fields no other member may have (DESIGN-gate-signed-ops §12.1):
//!
//! ```text
//! {"identity_id":"u-<16 hex>","name":"…","roles":["ssh"],"scope":["site3"],"sponsor":"c-<16 hex>",
//!  "held":"2026-12-10T00:00:00Z","paused":"2026-12-10T00:00:00Z","keys":[{"use":"ssh","fingerprint":"SHA256:…","expires":"…","sites":["site3"],…}]}
//! ```
//!
//! `sponsor` is the computer that answers for them. Two reasons why their key opens nothing though
//! it is not revoked, each the time it began and neither there when it does not hold: `held`, that
//! computer was stopped (another one vouching for them ends it); `paused`, the customer paused them
//! (only the customer's own "resume" ends it, never a vouch). This version reads them, writes their
//! lines along with the others' and removes their key (`site ssh-key remove`); it adds none of
//! them, and neither pauses nor resumes.

use alloc::string::String;
use alloc::vec::Vec;

use serde_json::{Map, Value};

use crate::customer::{Operation, Role};
use crate::isolation::Ip;
use crate::site::valid_code;
use crate::sshkey::{valid_ssh_key, KeyKind, HOP_FROM, NOLOGIN};

/// The forced command of an entry line, before its arguments. The entry account is an
/// unprivileged one that holds nothing but these lines; the customer command needs root
/// (it asks the container runtime), so the account is allowed exactly this command
/// through `sudo -n`, and nothing else. The sudoers rule that goes with it must keep
/// `SSH_ORIGINAL_COMMAND` and `SSH_CONNECTION` (sudo resets the environment; without them
/// the command answers "entry is not set up"), and the file these lines are in must be one
/// the entry account cannot write: every right here rests on each line carrying `command=`.
pub const ENTRY_COMMAND: &str = "sudo -n /usr/local/sbin/aib-cloud-host customer";

/// What [`ENTRY_COMMAND`] runs as root: the program and its first word, as sudoers names it.
pub const ENTRY_TARGET: &str = "/usr/local/sbin/aib-cloud-host customer";

/// The entry account: one per host, password locked, shell `/bin/sh`, no `.ssh` of its own.
pub const ENTRY_ACCOUNT: &str = "cloudgate";

/// Where [`sudoers_file`] goes on the host (root:root 0440, checked by `visudo -c`).
pub const SUDOERS_PATH: &str = "/etc/sudoers.d/ez2-entry";

/// The first line of [`sudoers_file`]: the only line of it that starts with `#`. Any other
/// `#` line is not taken for a comment by `site verify` H14: in sudoers `#include` pulls in
/// another file and `#<uid>` names a user (33e28, #655 H1).
pub const SUDOERS_HEADER: &str =
    "# Ez2 Managed Cloud entry account. Generated by `aib-cloud-host roster sudoers`; do not edit by hand.";

/// The `Defaults` line of [`sudoers_file`]: no tty needed (entry lines carry `restrict`),
/// and the two variables the customer command reads kept through sudo.
pub const SUDOERS_DEFAULTS: &str =
    "Defaults:cloudgate !requiretty, env_keep += \"SSH_ORIGINAL_COMMAND SSH_CONNECTION\"";

/// The start of every rule line of [`sudoers_file`], up to the arguments.
pub const SUDOERS_RULE_HEAD: &str =
    "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer ";

/// Why a roster was refused. A fixed word: nothing from the file is echoed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    /// Not a JSON document.
    NotJson,
    /// A value has the wrong type, or a field that must be there is not.
    Shape,
    /// A field this module does not name.
    UnknownField,
    /// The tenant id is not a code.
    Tenant,
    /// The tenant id is also the code of a site.
    TenantIsSiteCode,
    /// A member's identity id is not a code.
    Member,
    /// A member's roles are empty, repeated or not roles.
    Roles,
    /// A member's scope is neither `"tenant"` nor a list of site codes without repeats.
    Scope,
    /// A key is not one public key of its use with nothing after it, or its use, fingerprint,
    /// one of its times or (an ssh key) its sites are not what they should be.
    Key,
    /// The same member or the same key appears twice.
    Repeated,
    /// An entry of `emails` is not one address (see [`crate::share::normalize`]), or two
    /// entries are the same address.
    Email,
    /// A member with the role `ssh` is not exactly one person, one site, one key with an end and
    /// a sponsor; or another member has what only they have.
    SshUser,
    /// `cloudflare_accounts` is not a list of Cloudflare account ids without repeats.
    CloudflareAccounts,
}

impl Bad {
    /// The word shown.
    pub fn as_str(self) -> &'static str {
        match self {
            Bad::NotJson => "not_json",
            Bad::Shape => "bad_shape",
            Bad::UnknownField => "unknown_field",
            Bad::Tenant => "bad_tenant_id",
            Bad::TenantIsSiteCode => "tenant_id_is_a_site_code",
            Bad::Member => "bad_identity_id",
            Bad::Roles => "bad_roles",
            Bad::Scope => "bad_scope",
            Bad::Key => "bad_key",
            Bad::Repeated => "repeated",
            Bad::Email => "bad_email",
            Bad::SshUser => "bad_ssh_user",
            Bad::CloudflareAccounts => "bad_cloudflare_accounts",
        }
    }
}

/// How far a member reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Every site of the tenant.
    Tenant,
    /// The listed sites, as far as they are the tenant's.
    Sites(Vec<String>),
}

/// What a key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyUse {
    /// Requests to the entry (`aib-cloud …`).
    Entry,
    /// Logging in to a site as the site user.
    Ssh,
}

/// One key of a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// `<kind> <base64>`, exactly: `ssh-ed25519` for an entry key, any of
    /// [`crate::sshkey::KeyKind`] for an ssh key.
    pub public_key: String,
    /// What it is for.
    pub usage: KeyUse,
    /// Whether it, or its member, has been revoked.
    pub revoked: bool,
    /// An ssh key's kind; `None` for an entry key.
    pub kind: Option<KeyKind>,
    /// An ssh key's end, `2026-12-22T00:00:00Z` (on the minute); `None` for an entry key,
    /// or an ssh key not migrated yet.
    pub expires: Option<String>,
    /// The sites an ssh key opens (not empty when written); empty for an entry key, or an
    /// ssh key not migrated yet.
    pub sites: Vec<String>,
}

/// One member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The member's opaque id.
    pub identity_id: String,
    /// The roles, in the order written.
    pub roles: Vec<Role>,
    /// The same roles as the comma-separated word of an entry line.
    pub roles_word: String,
    /// How far the member reaches.
    pub scope: Scope,
    /// The member's keys.
    pub keys: Vec<Key>,
    /// The computer that answers for an `ssh` member; `None` for every other member.
    pub sponsor: Option<String>,
    /// An `ssh` member whose sponsor was stopped: their key opens nothing until another vouches.
    pub held: bool,
    /// An `ssh` member the customer paused: their key opens nothing until the customer resumes it.
    pub paused: bool,
}

/// A roster that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roster {
    /// The customer.
    pub tenant_id: String,
    /// The members.
    pub members: Vec<Member>,
    /// The addresses the tenant's backups may be shared from (plan §14.7 #11), normalized
    /// by [`crate::share::normalize`]. Optional in the file; empty means none registered,
    /// and a restore from a shared backup then stops ([`crate::share::Gate::Unknown`]).
    pub emails: Vec<String>,
    /// The Cloudflare accounts that are the customer's: a site's DNS goes only into a
    /// zone of one of these (`crate::sitedns`). `None` when the roster does not say, which
    /// is "whose a zone is cannot be told", never "any".
    pub cloudflare_accounts: Option<Vec<String>>,
}

fn object<'a>(v: &'a Value, named: &[&str]) -> Result<&'a Map<String, Value>, Bad> {
    let map = v.as_object().ok_or(Bad::Shape)?;
    if map.keys().any(|k| !named.contains(&k.as_str())) {
        return Err(Bad::UnknownField);
    }
    Ok(map)
}

/// An optional field that, when there, is a string.
fn optional_text(map: &Map<String, Value>, key: &str) -> Result<(), Bad> {
    match map.get(key) {
        None => Ok(()),
        Some(v) if v.is_string() => Ok(()),
        Some(_) => Err(Bad::Shape),
    }
}

/// `2026-11-11T00:00:00Z`: the one spelling, so two rosters compare as text.
fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

/// An optional time: absent or `null` is "not set".
fn optional_time(map: &Map<String, Value>, key: &str) -> Result<bool, Bad> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) if is_time(s) => Ok(true),
        Some(_) => Err(Bad::Key),
    }
}

/// One ed25519 public key and nothing else: no options in front, no comment behind, so
/// nothing a member sends can become part of the line around it. (We issue by hand and
/// ask for ed25519; other kinds are refused rather than half supported.)
pub fn valid_public_key(line: &str) -> bool {
    let Some(body) = line.strip_prefix("ssh-ed25519 ") else {
        return false;
    };
    body.len() == 68
        && body.starts_with("AAAAC3NzaC1lZDI1NTE5AAAAI")
        && body
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
}

fn is_fingerprint(s: &str) -> bool {
    s.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

fn codes(v: &Value) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for item in v.as_array()? {
        let code = item.as_str().filter(|c| valid_code(c))?;
        if out.iter().any(|c| c == code) {
            return None;
        }
        out.push(String::from(code));
    }
    (!out.is_empty()).then_some(out)
}

/// A non-empty list of Cloudflare account ids, none twice.
fn cloudflare_accounts(v: &Value) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for item in v.as_array()? {
        let id = item.as_str().filter(|i| crate::sitedns::valid_id(i))?;
        if out.iter().any(|x| x == id) {
            return None;
        }
        out.push(String::from(id));
    }
    (!out.is_empty()).then_some(out)
}

fn roles(v: &Value) -> Option<(Vec<Role>, String)> {
    let mut out = Vec::new();
    let mut word = String::new();
    for item in v.as_array()? {
        let name = item.as_str()?;
        let role = Role::parse(name)?;
        if out.contains(&role) {
            return None;
        }
        if !word.is_empty() {
            word.push(',');
        }
        word.push_str(name);
        out.push(role);
    }
    (!out.is_empty()).then_some((out, word))
}

/// `emails`: absent is none; otherwise a list of addresses, each one address and none
/// twice once normalized. One bad entry refuses the roster (nothing is skipped).
fn emails(v: Option<&Value>) -> Result<Vec<String>, Bad> {
    let Some(v) = v else {
        return Ok(Vec::new());
    };
    let mut out: Vec<String> = Vec::new();
    for e in v.as_array().ok_or(Bad::Shape)? {
        let a = e
            .as_str()
            .and_then(crate::share::normalize)
            .ok_or(Bad::Email)?;
        if out.contains(&a) {
            return Err(Bad::Email);
        }
        out.push(a);
    }
    Ok(out)
}

/// `2026-12-22T00:00:00Z` with no seconds, a real day and time (001c4 N1 on 37aafcd160):
/// the time an `expiry-time` line can say.
fn is_minute(s: &str) -> bool {
    is_time(s) && s.get(17..19) == Some("00") && crate::fresh::created_secs(s).is_some()
}

/// What an ssh key adds to a key: its kind, its end, the sites it opens.
type SshFields = (Option<KeyKind>, Option<String>, Vec<String>);

/// An ssh key's own fields: the key in the host's base64, `expires` on the minute, `sites` a
/// list of codes the member reaches. The key is required; `expires` and `sites` are read
/// strictly when written, and a key without one of them is not migrated (it opens nothing).
fn ssh_fields(k: &Map<String, Value>, public_key: &str, scope: &Scope) -> Result<SshFields, Bad> {
    // valid_ssh_key takes `<kind> <base64>` alone, the base64 as the host writes it back
    let key = valid_ssh_key(public_key).map_err(|_| Bad::Key)?;
    let expires = match k.get("expires") {
        None => None,
        Some(Value::String(e)) if is_minute(e) => Some(String::from(e.as_str())),
        Some(_) => return Err(Bad::Key),
    };
    let sites = match k.get("sites") {
        None => Vec::new(),
        Some(v) => codes(v).ok_or(Bad::Key)?,
    };
    if let Scope::Sites(reach) = scope {
        if sites.iter().any(|s| !reach.contains(s)) {
            return Err(Bad::Key);
        }
    }
    Ok((Some(key.kind), expires, sites))
}

/// `<head><16 lower hex>`.
fn is_id(s: &str, head: &str) -> bool {
    s.strip_prefix(head)
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// What only an `ssh` member has.
#[derive(Default)]
struct SshUser {
    sponsor: Option<String>,
    held: bool,
    paused: bool,
}

/// [`SshUser`] of a member: `m` is the member as written, the rest as read. `None` is refused: such a member that is not whole, or another one
/// with any of it (a `u-` id too, so that an id says which of the two it is).
fn ssh_user(
    m: &Map<String, Value>,
    id: &str,
    roles: &[Role],
    scope: &Scope,
    keys: &[Key],
) -> Option<SshUser> {
    if !roles.contains(&Role::Ssh) {
        let theirs = ["sponsor", "held", "paused"];
        let plain = !id.starts_with("u-") && !theirs.iter().any(|k| m.contains_key(*k));
        return plain.then(SshUser::default);
    }
    let ([_], Scope::Sites(sites), [key]) = (roles, scope, keys) else {
        return None;
    };
    // without its fingerprint written, nothing could name the key to remove it
    let named = m
        .get("keys")
        .and_then(|k| k.get(0))
        .and_then(|k| k.get("fingerprint"))
        .is_some();
    let whole = is_id(id, "u-")
        && sites.len() == 1
        && key.usage == KeyUse::Ssh
        && key.sites == *sites
        && key.expires.is_some()
        && named;
    if !whole {
        return None;
    }
    let sponsor = m.get("sponsor")?.as_str().filter(|s| is_id(s, "c-"))?;
    Some(SshUser {
        sponsor: Some(String::from(sponsor)),
        held: optional_time(m, "held").ok()?,
        paused: optional_time(m, "paused").ok()?,
    })
}

/// Read a roster. `site_codes` are the codes of every site on the host: a tenant id that
/// is one of them is refused, whatever else the roster says.
pub fn parse(text: &str, site_codes: &[&str]) -> Result<Roster, Bad> {
    let doc: Value = serde_json::from_str(text).map_err(|_| Bad::NotJson)?;
    let top = object(
        &doc,
        &[
            "tenant_id",
            "name",
            "members",
            "emails",
            "cloudflare_accounts",
        ],
    )?;
    let tenant_id = top
        .get("tenant_id")
        .and_then(Value::as_str)
        .filter(|t| valid_code(t))
        .ok_or(Bad::Tenant)?;
    if site_codes.contains(&tenant_id) {
        return Err(Bad::TenantIsSiteCode);
    }
    optional_text(top, "name")?;
    let emails = emails(top.get("emails"))?;
    let cloudflare_accounts = match top.get("cloudflare_accounts") {
        None => None,
        Some(v) => Some(cloudflare_accounts(v).ok_or(Bad::CloudflareAccounts)?),
    };
    let mut members: Vec<Member> = Vec::new();
    let mut seen_keys: Vec<String> = Vec::new();
    for m in top
        .get("members")
        .and_then(Value::as_array)
        .ok_or(Bad::Shape)?
    {
        let m = object(
            m,
            &[
                "identity_id",
                "name",
                "roles",
                "scope",
                "keys",
                "revoked",
                "sponsor",
                "held",
                "paused",
            ],
        )?;
        let identity_id = m
            .get("identity_id")
            .and_then(Value::as_str)
            .filter(|i| valid_code(i))
            .ok_or(Bad::Member)?;
        if members.iter().any(|x| x.identity_id == identity_id) {
            return Err(Bad::Repeated);
        }
        optional_text(m, "name")?;
        let (roles, roles_word) = m.get("roles").and_then(roles).ok_or(Bad::Roles)?;
        let scope = match m.get("scope") {
            Some(Value::String(s)) if s == "tenant" => Scope::Tenant,
            Some(list) => Scope::Sites(codes(list).ok_or(Bad::Scope)?),
            None => return Err(Bad::Scope),
        };
        let member_revoked = optional_time(m, "revoked")?;
        let mut keys = Vec::new();
        for k in m.get("keys").and_then(Value::as_array).ok_or(Bad::Shape)? {
            let k = object(
                k,
                &[
                    "public_key",
                    "fingerprint",
                    "use",
                    "device",
                    "added",
                    "revoked",
                    "expires",
                    "sites",
                ],
            )?;
            let usage = match k.get("use").and_then(Value::as_str) {
                Some("entry") => KeyUse::Entry,
                Some("ssh") => KeyUse::Ssh,
                _ => return Err(Bad::Key),
            };
            let public_key = k
                .get("public_key")
                .and_then(Value::as_str)
                .ok_or(Bad::Key)?;
            let (kind, expires, sites) = match usage {
                KeyUse::Entry => {
                    let plain = valid_public_key(public_key)
                        && k.get("expires").is_none()
                        && k.get("sites").is_none();
                    if !plain {
                        return Err(Bad::Key);
                    }
                    (None, None, Vec::new())
                }
                KeyUse::Ssh => ssh_fields(k, public_key, &scope)?,
            };
            if seen_keys.iter().any(|p| p == public_key) {
                return Err(Bad::Repeated);
            }
            seen_keys.push(String::from(public_key));
            optional_text(k, "device")?;
            match k.get("fingerprint") {
                None => {}
                Some(Value::String(f)) if is_fingerprint(f) => {}
                Some(_) => return Err(Bad::Key),
            }
            if !optional_time(k, "added")? {
                return Err(Bad::Key);
            }
            let revoked = optional_time(k, "revoked")? || member_revoked;
            keys.push(Key {
                public_key: String::from(public_key),
                usage,
                revoked,
                kind,
                expires,
                sites,
            });
        }
        let user = ssh_user(m, identity_id, &roles, &scope, &keys).ok_or(Bad::SshUser)?;
        members.push(Member {
            identity_id: String::from(identity_id),
            roles,
            roles_word,
            scope,
            keys,
            sponsor: user.sponsor,
            held: user.held,
            paused: user.paused,
        });
    }
    Ok(Roster {
        tenant_id: String::from(tenant_id),
        members,
        emails,
        cloudflare_accounts,
    })
}

/// The entry's `authorized_keys` lines: one per entry key that is not revoked. Every
/// line names the tenant, so the entry asks each site's record whose it is; a member with
/// a site list gets `--sites`, which only narrows that.
pub fn entry_lines(roster: &Roster) -> Vec<String> {
    let mut out = Vec::new();
    for m in &roster.members {
        let args = entry_args(&roster.tenant_id, m);
        for k in &m.keys {
            if k.usage == KeyUse::Entry && !k.revoked {
                out.push(format!(
                    "command=\"{ENTRY_COMMAND} {args}\",restrict {} {}",
                    k.public_key, m.identity_id
                ));
            }
        }
    }
    out
}

/// What the host says of one entry key (`tenant`, `public_key`): the sha256 of its blob in 64 hex,
/// or `None` when it is stopped there (it gets no line and no rule). This crate reads no stopped
/// list and has no sha256: the host does both (DESIGN-card-revoke r4 §3f).
pub type EntryKeyOf<'a> = &'a dyn Fn(&str, &str) -> Option<String>;

/// Whether `s` is 64 lowercase hex: what `--key` takes.
pub fn key_hex_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// [`entry_lines`] with each line naming its key (`--key <64 hex>`), so the customer command can
/// ask the stopped list for that key; a key the host says is stopped gets no line.
pub fn entry_lines_keyed(roster: &Roster, key_of: EntryKeyOf) -> Vec<String> {
    let mut out = Vec::new();
    for m in &roster.members {
        let args = entry_args(&roster.tenant_id, m);
        for k in &m.keys {
            if k.usage != KeyUse::Entry || k.revoked {
                continue;
            }
            let Some(hex) = key_of(&roster.tenant_id, &k.public_key).filter(|h| key_hex_ok(h))
            else {
                continue;
            };
            out.push(format!(
                "command=\"{ENTRY_COMMAND} {args} --key {hex}\",restrict {} {}",
                k.public_key, m.identity_id
            ));
        }
    }
    out
}

/// The arguments after [`ENTRY_COMMAND`] for one member: tenant, scope, roles, and who the
/// member is (`--member`, P4-a: the host's ssh-key commands need to know who asks; never
/// taken from what the customer sends). The id is a code (`[a-z0-9.-]`), safe in sudoers.
fn entry_args(tenant_id: &str, m: &Member) -> String {
    let who = &m.identity_id;
    format!("{} --member {who}", entry_args_before(tenant_id, m))
}

/// The arguments an entry line written before P4-a carries: tenant, scope and roles, no
/// `--member`. Only for the sudoers rule kept while hosts move over ([`sudoers_file`]).
fn entry_args_before(tenant_id: &str, m: &Member) -> String {
    let scope = match &m.scope {
        Scope::Tenant => String::new(),
        Scope::Sites(list) => format!(" --sites {}", list.join(",")),
    };
    format!("--tenant {tenant_id}{scope} --roles {}", m.roles_word)
}

/// Why a set of rosters gives no sudoers file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SudoersBad {
    /// Two rosters name the same tenant: which one the host means cannot be told.
    DuplicateTenant,
    /// Two tenants register the same address (c477a, share gate M1): a backup shared from
    /// it could be restored by either.
    EmailOnTwoTenants,
}

impl SudoersBad {
    /// The fixed word for this refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            SudoersBad::DuplicateTenant => "duplicate_tenant",
            SudoersBad::EmailOnTwoTenants => "email_on_two_tenants",
        }
    }
}

/// Escape a word for a sudoers command argument: `\`, `,`, `:` and `=` would otherwise be
/// read as syntax (a bare `,` starts another command). Codes and role words hold only
/// `[a-z0-9.-]` and `,`; the others are escaped all the same.
fn sudoers_escape(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        if matches!(c, '\\' | ',' | ':' | '=') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The sudoers file of the entry account, from every roster on the host (c477a, #648 N2).
///
/// One rule per distinct forced command, **with its arguments written out** (and, while hosts
/// move to P4-a's `--member`, the rule of the line as it was before, too): the account
/// may run as root exactly what its keys are already forced to run, and nothing wider. A
/// hand-written `customer *` would let anyone who ever got a shell on the account name
/// another tenant or more roles. Rules are sorted and without repeats, so the same rosters
/// always give the same file. A member with no live entry key gives no rule.
pub fn sudoers_file(rosters: &[Roster]) -> Result<String, SudoersBad> {
    sudoers_file_keyed(rosters, &|_, _| None)
}

/// [`sudoers_file`] with one more rule for each entry key the host does not say is stopped: the
/// line [`entry_lines_keyed`] writes for it. The rules without `--key` stay in this release, so no
/// customer is shut out while a host rewrites its entry lines and this file in two steps
/// (DESIGN-card-revoke r4 §3f, step 2); the next one drops them.
pub fn sudoers_file_keyed(rosters: &[Roster], key_of: EntryKeyOf) -> Result<String, SudoersBad> {
    for (i, r) in rosters.iter().enumerate() {
        if rosters[..i].iter().any(|o| o.tenant_id == r.tenant_id) {
            return Err(SudoersBad::DuplicateTenant);
        }
        if rosters[..i]
            .iter()
            .any(|o| o.emails.iter().any(|e| r.emails.contains(e)))
        {
            return Err(SudoersBad::EmailOnTwoTenants);
        }
    }
    let mut rules: Vec<String> = Vec::new();
    for r in rosters {
        for m in &r.members {
            if m.keys
                .iter()
                .any(|k| k.usage == KeyUse::Entry && !k.revoked)
            {
                rules.push(format!(
                    "{SUDOERS_RULE_HEAD}{}",
                    sudoers_escape(&entry_args(&r.tenant_id, m))
                ));
                // the rule of the entry line as it was before P4-a, kept while a host rewrites
                // its entry keys and this file in two steps: whichever is written first, no
                // customer is shut out between them (aeb5c L2 on #1010). It names no member,
                // which the customer command reads as before.
                rules.push(format!(
                    "{SUDOERS_RULE_HEAD}{}",
                    sudoers_escape(&entry_args_before(&r.tenant_id, m))
                ));
                for k in &m.keys {
                    if k.usage != KeyUse::Entry || k.revoked {
                        continue;
                    }
                    if let Some(hex) = key_of(&r.tenant_id, &k.public_key).filter(|h| key_hex_ok(h))
                    {
                        let args = format!("{} --key {hex}", entry_args(&r.tenant_id, m));
                        rules.push(format!("{SUDOERS_RULE_HEAD}{}", sudoers_escape(&args)));
                    }
                }
            }
        }
    }
    rules.sort();
    rules.dedup();
    let mut out = String::from(SUDOERS_HEADER);
    out.push('\n');
    out.push_str(SUDOERS_DEFAULTS);
    out.push('\n');
    for rule in rules {
        out.push_str(&rule);
        out.push('\n');
    }
    Ok(out)
}

/// Whether `m` reaches `site` and its roles may `administer` it (owner, admin). A shell as
/// the site user can make a site administrator with wp-cli, so it goes with the login link,
/// not with `edit` (Andy 11-12: an editor gets neither).
pub(crate) fn administers(m: &Member, site: &str) -> bool {
    let reaches = reaches(m, site);
    reaches && m.roles.iter().any(|r| r.may(Operation::Administer))
}

fn reaches(m: &Member, site: &str) -> bool {
    match &m.scope {
        Scope::Tenant => true,
        Scope::Sites(list) => list.iter().any(|c| c == site),
    }
}

/// Whether a key of `m` may open `site`: they [`administers`] it, or are an `ssh` member of it
/// who is neither held nor paused.
fn logs_in(m: &Member, site: &str) -> bool {
    let ssh_user = m.roles.contains(&Role::Ssh) && reaches(m, site);
    !m.held && !m.paused && (administers(m, site) || ssh_user)
}

/// Whether `k` is an ssh key that opens `site`: not revoked and `site` among its sites (a key
/// not migrated lists none). Its end, and that it has one, are [`live_ssh_keys`]'s.
fn opens(k: &Key, site: &str) -> bool {
    k.usage == KeyUse::Ssh && !k.revoked && k.sites.iter().any(|s| s == site)
}

/// The site user's `authorized_keys` lines inside `site` in the shape written before the jump
/// account (no source): the ssh keys that open `site` and have not ended at `now`, of the members
/// who may log in to it ([`logs_in`]), each line ending at the key's end (afb95 L1 on 37aafcd160: a line
/// with no end would outlive its key). Kept for `roster ssh-lines` until `site ssh-key` (P2)
/// replaces it; new files are [`ct_lines`]. Like [`jump_lines`] and [`ct_lines`], it is asked
/// only for a site whose record names this roster's tenant: the caller checks that
/// (`roster ssh-lines` refuses any other site; P2 does the same, with its own knife).
pub fn ssh_lines(roster: &Roster, site: &str, now: &str) -> Result<Vec<String>, LinesBad> {
    Ok(live_ssh_keys(roster, site, now)?
        .into_iter()
        .map(|(key, end, who)| format!("restrict,pty,expiry-time=\"{end}\" {key} {who}"))
        .collect())
}

/// Why [`jump_lines`] / [`ct_lines`] gave no lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinesBad {
    /// The site is not a code.
    Site,
    /// `now` is not a time.
    Now,
    /// The container address is not one on the bridge (`10.77.x.y`, not the host's).
    CtAddress,
}

impl LinesBad {
    /// The word shown.
    pub fn as_str(self) -> &'static str {
        match self {
            LinesBad::Site => "bad_site",
            LinesBad::Now => "bad_now",
            LinesBad::CtAddress => "bad_ct_address",
        }
    }
}

/// How many ssh keys, not revoked, are not migrated yet: no `expires` or no `sites`. They open
/// nothing; `roster check` says so. A revoked key opens nothing either way and is left as it is
/// (001c4 L2 on 37aafcd160): the migration gives values only to keys still in use.
pub fn unmigrated_ssh_keys(roster: &Roster) -> usize {
    roster
        .members
        .iter()
        .flat_map(|m| &m.keys)
        .filter(|k| {
            k.usage == KeyUse::Ssh && !k.revoked && (k.expires.is_none() || k.sites.is_empty())
        })
        .count()
}

/// `now` (`2026-12-10T00:15:00Z`) in the form `expiry-time` takes (`202612100015Z`), to compare
/// with a line's end as text; `None` when it is not a time. A line whose end is at or before this
/// has ended (sshd refuses it from that minute on).
pub(crate) fn expiry_now(now: &str) -> Option<String> {
    is_time(now).then(|| expiry_word(now))
}

/// `2026-12-22T00:00:00Z` → `202612220000Z`: the form `expiry-time` takes, in UTC (the host's
/// and the container's time zones may differ; r1 L4).
fn expiry_word(expires: &str) -> String {
    let mut out = String::with_capacity(13);
    for (from, to) in [(0, 4), (5, 7), (8, 10), (11, 13), (14, 16)] {
        out.push_str(expires.get(from..to).unwrap_or_default());
    }
    out.push('Z');
    out
}

/// The ssh keys that open `site` at `now`: not revoked, not past their end, listing the site,
/// of a member who may log in to it ([`logs_in`]); with their end as `expiry-time` says it, and the member.
fn live_ssh_keys<'a>(
    roster: &'a Roster,
    site: &str,
    now: &str,
) -> Result<Vec<(&'a str, String, &'a str)>, LinesBad> {
    if !valid_code(site) {
        return Err(LinesBad::Site);
    }
    if !is_time(now) {
        return Err(LinesBad::Now);
    }
    let mut out = Vec::new();
    for m in roster.members.iter().filter(|m| logs_in(m, site)) {
        for k in &m.keys {
            let Some(end) = k.expires.as_deref() else {
                continue;
            };
            if opens(k, site) && end > now {
                out.push((
                    k.public_key.as_str(),
                    expiry_word(end),
                    m.identity_id.as_str(),
                ));
            }
        }
    }
    Ok(out)
}

/// The jump account's `authorized_keys` lines on the host for `site` (§2): each live key may
/// only forward to that site's port 22 until its end, and runs nothing. The end is in the
/// line itself, so a key stops working even if the daily sweep does not run.
/// `site` must be one whose record names this roster's tenant; the caller checks it (P2, with a
/// knife), as for [`ssh_lines`].
pub fn jump_lines(
    roster: &Roster,
    site: &str,
    ct: &str,
    now: &str,
) -> Result<Vec<String>, LinesBad> {
    let on_bridge = Ip::parse(ct).is_ok() && ct.starts_with("10.77.") && ct != HOP_FROM;
    if !on_bridge {
        return Err(LinesBad::CtAddress);
    }
    Ok(live_ssh_keys(roster, site, now)?
        .into_iter()
        .map(|(key, end, _)| {
            format!(
                "restrict,port-forwarding,permitopen=\"{ct}:22\",expiry-time=\"{end}\",command=\"{NOLOGIN}\" {key}"
            )
        })
        .collect())
}

/// The site user's `authorized_keys` lines inside the container for `site` (§2): each live
/// key from the host's bridge address only, with a terminal, until its end.
/// `site` must be one whose record names this roster's tenant; the caller checks it (P2, with a
/// knife), as for [`ssh_lines`].
pub fn ct_lines(roster: &Roster, site: &str, now: &str) -> Result<Vec<String>, LinesBad> {
    Ok(live_ssh_keys(roster, site, now)?
        .into_iter()
        .map(|(key, end, _)| {
            format!("from=\"{HOP_FROM}\",restrict,pty,expiry-time=\"{end}\" {key}")
        })
        .collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use serde_json::json;

    /// A made-up key: the fixed ed25519 header and filler.
    fn key(n: u8) -> String {
        let fill = char::from(b'A' + n);
        format!(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{}",
            core::iter::repeat_n(fill, 43).collect::<String>()
        )
    }

    fn sample() -> Value {
        json!({
            "tenant_id": "t-aaa", "name": "Agency",
            "members": [
                {"identity_id": "m-01", "name": "Owner", "roles": ["owner"], "scope": "tenant", "keys": [
                    {"public_key": key(0), "use": "entry", "device": "laptop", "added": "2026-11-11T00:00:00Z"},
                    {"public_key": key(1), "use": "ssh", "added": "2026-11-11T00:00:00Z", "revoked": null, "expires": "2027-02-01T00:00:00Z", "sites": ["site2", "site3"]},
                    {"public_key": key(2), "use": "entry", "added": "2026-11-01T00:00:00Z", "revoked": "2026-11-10T00:00:00Z"}]},
                {"identity_id": "m-02", "roles": ["editor", "publisher", "analyst"], "scope": ["site3"], "keys": [
                    {"public_key": key(3), "use": "entry", "added": "2026-11-11T00:00:00Z"},
                    {"public_key": key(4), "use": "ssh", "added": "2026-11-11T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]}]},
                {"identity_id": "m-03", "roles": ["viewer", "analyst"], "scope": ["site2", "site3"], "keys": [
                    {"public_key": key(5), "use": "entry", "added": "2026-11-11T00:00:00Z"},
                    {"public_key": key(6), "use": "ssh", "added": "2026-11-11T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site2"]}]},
            ]
        })
    }

    const SITES: &[&str] = &["site2", "site3", "site4"];
    /// Before every key's end in [`sample`].
    const NOW: &str = "2026-12-10T00:00:00Z";

    fn old_line(k: &str, who: &str) -> String {
        format!("restrict,pty,expiry-time=\"202702010000Z\" {k} {who}")
    }

    fn read(v: &Value) -> Result<Roster, Bad> {
        parse(&v.to_string(), SITES)
    }

    #[test]
    fn the_customers_cloudflare_accounts_are_read_strictly() {
        // not there: cannot tell, never "any"
        assert_eq!(read(&sample()).unwrap().cloudflare_accounts, None);
        let id = "0123456789abcdef0123456789abcdef";
        let mut v = sample();
        v["cloudflare_accounts"] = json!([id]);
        assert_eq!(
            read(&v).unwrap().cloudflare_accounts,
            Some(vec![String::from(id)])
        );
        for bad in [
            json!([]),
            json!([id, id]),
            json!(["0123456789ABCDEF0123456789ABCDEF"]),
            json!(["0123"]),
            json!([1]),
            json!(id),
            json!(null),
        ] {
            v["cloudflare_accounts"] = bad.clone();
            assert_eq!(read(&v), Err(Bad::CloudflareAccounts), "{bad}");
        }
        assert_eq!(Bad::CloudflareAccounts.as_str(), "bad_cloudflare_accounts");
    }

    #[test]
    fn one_roster_writes_both_kinds_of_lines() {
        let r = read(&sample()).unwrap();
        assert_eq!(
            entry_lines(&r),
            [
                format!("command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --roles owner --member m-01\",restrict {} m-01", key(0)),
                format!("command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site3 --roles editor,publisher,analyst --member m-02\",restrict {} m-02", key(3)),
                format!("command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site2,site3 --roles viewer,analyst --member m-03\",restrict {} m-03", key(5)),
            ]
        );
        // into a site: who reaches it and may administer it; an editor and a viewer +
        // analyst have no login (Andy 11-12)
        assert_eq!(
            ssh_lines(&r, "site3", NOW).unwrap(),
            [old_line(&key(1), "m-01")]
        );
        assert_eq!(
            ssh_lines(&r, "site2", NOW).unwrap(),
            [old_line(&key(1), "m-01")]
        );
    }

    /// Andy 11-12: a shell as the site user can make an administrator, so only owner and
    /// admin get one; an editor with a site in reach gets none, the same member made admin
    /// does.
    #[test]
    fn only_an_owner_or_admin_gets_a_login_into_the_site() {
        let r = read(&sample()).unwrap();
        assert!(!ssh_lines(&r, "site3", NOW)
            .unwrap()
            .iter()
            .any(|l| l.ends_with(" m-02")));
        let mut v = sample();
        v["members"][1]["roles"] = json!(["admin"]);
        let r = read(&v).unwrap();
        assert_eq!(
            ssh_lines(&r, "site3", NOW).unwrap(),
            [old_line(&key(1), "m-01"), old_line(&key(4), "m-02"),]
        );
    }

    /// [`sample`] with two people the customer lets into site3 by ssh, the second one held.
    fn with_ssh_users() -> Value {
        let mut v = sample();
        let user = |id: &str, n: u8, fp: &str| {
            json!({"identity_id": id, "name": "Kobayashi", "roles": ["ssh"], "scope": ["site3"],
                   "sponsor": "c-0123456789abcdef", "keys": [
                {"public_key": key(n), "use": "ssh", "fingerprint": format!("SHA256:{}", fp.repeat(43)),
                 "added": "2026-12-01T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]}]})
        };
        let members = v["members"].as_array_mut().unwrap();
        members.push(user("u-00000000000000aa", 7, "a"));
        members.push(user("u-00000000000000bb", 8, "b"));
        members[4]["held"] = json!("2026-12-09T00:00:00Z");
        v
    }

    /// The one site, on both sides of the jump, until the end; nothing for who is held,
    /// paused or revoked, and nothing at the entry.
    #[test]
    fn an_ssh_user_gets_lines_for_the_one_site_unless_held() {
        let r = read(&with_ssh_users()).unwrap();
        assert_eq!(r.members[3].sponsor.as_deref(), Some("c-0123456789abcdef"));
        assert_eq!((r.members[3].held, r.members[4].held), (false, true));
        let has = |r: &Roster, site: &str, n: u8| {
            let j = jump_lines(r, site, "10.77.0.13", NOW).unwrap();
            let c = ct_lines(r, site, NOW).unwrap();
            let k = key(n);
            let (j, c) = (
                j.iter().filter(|l| l.contains(&k)).count(),
                c.iter().filter(|l| l.contains(&k)).count(),
            );
            assert_eq!(j, c, "reason: both_sides");
            j == 1
        };
        assert!(has(&r, "site3", 7), "reason: ssh_user_in");
        assert!(has(&r, "site3", 1), "reason: owner_still_in");
        assert!(!has(&r, "site3", 8), "reason: held_out");
        assert!(
            !has(&r, "site2", 7) && !has(&r, "site4", 7),
            "reason: one_site"
        );
        let end = jump_lines(&r, "site3", "10.77.0.13", "2027-02-01T00:00:00Z").unwrap();
        assert!(end.is_empty(), "reason: ended");
        // each of the two alone keeps them out, and both; neither, and they are in again
        for (held, paused) in [(true, false), (false, true), (true, true), (false, false)] {
            let mut v = with_ssh_users();
            let m = v["members"][4].as_object_mut().unwrap();
            m.remove("held").unwrap();
            for (k, on) in [("held", held), ("paused", paused)] {
                if on {
                    m.insert(String::from(k), json!("2026-12-09T00:00:00Z"));
                }
            }
            let r = read(&v).unwrap();
            assert_eq!((r.members[4].held, r.members[4].paused), (held, paused));
            assert_eq!(
                has(&r, "site3", 8),
                !held && !paused,
                "reason: held_{held}_paused_{paused}"
            );
        }
        for revoked in ["key", "member"] {
            let mut v = with_ssh_users();
            let at = if revoked == "key" {
                &mut v["members"][3]["keys"][0]
            } else {
                &mut v["members"][3]
            };
            at["revoked"] = json!("2026-12-09T00:00:00Z");
            assert!(!has(&read(&v).unwrap(), "site3", 7), "reason: {revoked}");
        }
        // no entry line, no sudo rule: as if they were not there
        let without = read(&sample()).unwrap();
        assert_eq!(entry_lines(&r), entry_lines(&without));
        assert_eq!(sudoers_file(&[r]), sudoers_file(&[without]));
    }

    /// One person, one site, one key with an end and a fingerprint, one sponsor; and none of it
    /// on anybody else. The name is not judged when read.
    #[test]
    fn an_ssh_user_that_is_not_whole_refuses_the_roster() {
        type Change = fn(&mut Value);
        let of = |f: Change| {
            let mut v = with_ssh_users();
            f(&mut v["members"]);
            read(&v).map(|_| ())
        };
        let drop_field = |m: &mut Value, k: &str| {
            m.as_object_mut().unwrap().remove(k).unwrap();
        };
        let bad: [(&str, Change); 23] = [
            ("two_roles", |m| m[3]["roles"] = json!(["ssh", "viewer"])),
            ("owner_too", |m| m[3]["roles"] = json!(["owner", "ssh"])),
            ("whole_tenant", |m| m[3]["scope"] = json!("tenant")),
            ("two_sites", |m| {
                m[3]["scope"] = json!(["site3", "site2"]);
                m[3]["keys"][0]["sites"] = json!(["site3", "site2"]);
            }),
            ("no_key", |m| m[3]["keys"] = json!([])),
            ("two_keys", |m| {
                let mut k = m[3]["keys"][0].clone();
                k["public_key"] = json!(key(9));
                m[3]["keys"].as_array_mut().unwrap().push(k);
            }),
            ("entry_key", |m| {
                m[3]["keys"] = json!([{"public_key": key(7), "use": "entry", "added": NOW,
                    "fingerprint": format!("SHA256:{}", "a".repeat(43))}]);
            }),
            ("id_of_a_member", |m| m[3]["identity_id"] = json!("m-04")),
            ("id_short", |m| m[3]["identity_id"] = json!("u-00aa")),
            ("id_not_hex", |m| {
                m[3]["identity_id"] = json!("u-00000000000000zz");
            }),
            ("sponsor_odd", |m| m[3]["sponsor"] = json!("m-01")),
            ("sponsor_null", |m| m[3]["sponsor"] = json!(null)),
            ("held_odd", |m| m[4]["held"] = json!("yesterday")),
            ("held_true", |m| m[4]["held"] = json!(true)),
            ("other_sponsor", |m| {
                m[0]["sponsor"] = json!("c-0123456789abcdef");
            }),
            ("other_held", |m| m[0]["held"] = json!(NOW)),
            ("other_held_null", |m| m[0]["held"] = json!(null)),
            ("paused_odd", |m| m[3]["paused"] = json!("unpaid")),
            ("paused_true", |m| m[3]["paused"] = json!(true)),
            ("other_paused", |m| m[0]["paused"] = json!(NOW)),
            ("other_paused_null", |m| m[1]["paused"] = json!(null)),
            ("u_id_admin", |m| {
                m[1]["identity_id"] = json!("u-00000000000000cc");
                m[1]["roles"] = json!(["admin"]);
            }),
            ("u_id_any", |m| m[1]["identity_id"] = json!("u-1")),
        ];
        for (why, f) in bad {
            assert_eq!(of(f), Err(Bad::SshUser), "reason: {why}");
        }
        for k in ["expires", "sites", "fingerprint"] {
            let mut v = with_ssh_users();
            drop_field(&mut v["members"][3]["keys"][0], k);
            assert_eq!(read(&v), Err(Bad::SshUser), "reason: no_{k}");
        }
        let mut v = with_ssh_users();
        drop_field(&mut v["members"][3], "sponsor");
        assert_eq!(read(&v), Err(Bad::SshUser), "reason: no_sponsor");
        assert_eq!(Bad::SshUser.as_str(), "bad_ssh_user");
        assert_eq!(of(|m| m[4]["held"] = json!(null)), Ok(()));
        assert_eq!(of(|m| m[3]["name"] = json!("\u{202e} <b>")), Ok(()));
    }

    #[test]
    fn a_revoked_key_or_member_writes_no_line() {
        let r = read(&sample()).unwrap();
        // the revoked entry key of m-01 is in no line
        assert!(!entry_lines(&r).iter().any(|l| l.contains(&key(2))));
        // a member revoked: the entry key and the ssh key go together
        let mut v = sample();
        v["members"][1]["revoked"] = json!("2026-11-11T01:00:00Z");
        let r = read(&v).unwrap();
        assert!(!entry_lines(&r).iter().any(|l| l.ends_with(" m-02")));
        assert!(!ssh_lines(&r, "site3", NOW)
            .unwrap()
            .iter()
            .any(|l| l.ends_with(" m-02")));
        assert_eq!(entry_lines(&r).len(), 2);
    }

    /// DESIGN-card-revoke r4 §3f: each entry line and a rule of its own name the key; a key the
    /// host says is stopped has neither, and the rules without `--key` stay in this release.
    #[test]
    fn a_keyed_line_has_its_rule_and_a_stopped_key_neither() {
        let r = read(&sample()).unwrap();
        let all: Vec<String> = r
            .members
            .iter()
            .flat_map(|m| m.keys.iter().map(|k| k.public_key.clone()))
            .collect();
        let first = r.members[0].keys[0].public_key.clone();
        let key_of = |_: &str, k: &str| -> Option<String> {
            let i = all.iter().position(|x| x == k)?;
            (k != first).then(|| format!("{:064x}", i + 1))
        };
        let lines = entry_lines_keyed(&r, &key_of);
        assert_eq!(
            lines.len(),
            entry_lines(&r).len() - 1,
            "reason: stopped_has_no_line"
        );
        assert!(lines.iter().all(|l| l.contains(" --key ")));
        let file = sudoers_file_keyed(core::slice::from_ref(&r), &key_of).unwrap();
        for l in &lines {
            let cmd = l
                .split('"')
                .nth(1)
                .unwrap()
                .strip_prefix("sudo -n ")
                .unwrap();
            let rule = format!(
                "{ENTRY_ACCOUNT} ALL=(root) NOPASSWD: {}",
                cmd.replace(',', "\\,")
            );
            assert!(file.lines().any(|x| x == rule), "{rule}");
        }
        let keyed = file.lines().filter(|x| x.contains(" --key ")).count();
        assert_eq!(keyed, lines.len(), "reason: a_rule_per_live_key_only");
        for old in sudoers_file(core::slice::from_ref(&r)).unwrap().lines() {
            assert!(
                file.lines().any(|x| x == old),
                "reason: old_rules_kept {old}"
            );
        }
        assert!(
            entry_lines_keyed(&r, &|_, _| Some("ABC".into())).is_empty(),
            "reason: hex_only"
        );
        assert!(key_hex_ok(&"a".repeat(64)) && !key_hex_ok(&"A".repeat(64)));
    }

    #[test]
    fn the_sudoers_file_names_each_forced_command_and_nothing_wider() {
        let r = read(&sample()).unwrap();
        let mut other = sample();
        other["tenant_id"] = json!("t-bbb");
        // a second member with the same scope and roles: its own rule, naming it (P4-a)
        other["members"][2]["roles"] = json!(["owner"]);
        other["members"][2]["scope"] = json!("tenant");
        let o = read(&other).unwrap();
        let file = sudoers_file(&[r.clone(), o]).unwrap();
        let lines: Vec<&str> = file.lines().collect();
        assert_eq!(lines[0], SUDOERS_HEADER);
        assert_eq!(lines[1], SUDOERS_DEFAULTS);
        assert_eq!(
            &lines[2..],
            [
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --roles owner",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --roles owner --member m-01",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site2\\,site3 --roles viewer\\,analyst",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site2\\,site3 --roles viewer\\,analyst --member m-03",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site3 --roles editor\\,publisher\\,analyst",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --sites site3 --roles editor\\,publisher\\,analyst --member m-02",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-bbb --roles owner",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-bbb --roles owner --member m-01",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-bbb --roles owner --member m-03",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-bbb --sites site3 --roles editor\\,publisher\\,analyst",
                "cloudgate ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host customer --tenant t-bbb --sites site3 --roles editor\\,publisher\\,analyst --member m-02",
            ]
        );
        // no wildcard, and every rule is exactly an entry line's command
        assert!(!file.contains('*'));
        for l in entry_lines(&r) {
            let cmd = l
                .split('"')
                .nth(1)
                .unwrap()
                .strip_prefix("sudo -n ")
                .unwrap();
            let rule = format!("cloudgate ALL=(root) NOPASSWD: {}", cmd.replace(',', "\\,"));
            assert!(lines.contains(&rule.as_str()), "{rule}");
        }
        // the constants agree with each other
        assert_eq!(ENTRY_COMMAND, format!("sudo -n {ENTRY_TARGET}"));
        assert_eq!(
            SUDOERS_RULE_HEAD,
            format!("{ENTRY_ACCOUNT} ALL=(root) NOPASSWD: {ENTRY_TARGET} ")
        );
        assert!(SUDOERS_DEFAULTS.starts_with(&format!("Defaults:{ENTRY_ACCOUNT} ")));
        // a member whose entry keys are all revoked has no rule
        let mut v = sample();
        v["members"][0]["keys"][0]["revoked"] = json!("2026-11-11T01:00:00Z");
        let file = sudoers_file(&[read(&v).unwrap()]).unwrap();
        assert!(!file.contains("--tenant t-aaa --roles owner"));
        // two rosters of one tenant: refused
        assert_eq!(
            sudoers_file(&[r.clone(), r]),
            Err(SudoersBad::DuplicateTenant)
        );
        // two tenants registering one address: refused (c477a, share gate M1)
        let mut a = sample();
        a["emails"] = json!(["owner@example.com"]);
        let mut b = sample();
        b["tenant_id"] = json!("t-bbb");
        b["emails"] = json!(["other@example.com", "OWNER@example.com"]);
        assert_eq!(
            sudoers_file(&[read(&a).unwrap(), read(&b).unwrap()]),
            Err(SudoersBad::EmailOnTwoTenants)
        );
        assert_eq!(
            SudoersBad::EmailOnTwoTenants.as_str(),
            "email_on_two_tenants"
        );
        // different addresses: the file is written
        let mut b2 = b;
        b2["emails"] = json!(["other@example.com"]);
        assert!(sudoers_file(&[read(&a).unwrap(), read(&b2).unwrap()]).is_ok());
        // no roster: the header and Defaults only, the account may run nothing
        assert_eq!(sudoers_file(&[]).unwrap().lines().count(), 2);
        assert_eq!(sudoers_escape("a\\b,c:d=e"), "a\\\\b\\,c\\:d\\=e");
    }

    #[test]
    fn a_tenant_id_that_is_a_site_code_refuses_the_whole_roster() {
        let mut v = sample();
        v["tenant_id"] = json!("site3");
        assert_eq!(read(&v), Err(Bad::TenantIsSiteCode));
        // the same roster on a host without that site is a roster
        assert!(parse(&v.to_string(), &["site2"]).is_ok());
        v["tenant_id"] = json!("Not A Code");
        assert_eq!(read(&v), Err(Bad::Tenant));
        v["tenant_id"] = json!(7);
        assert_eq!(read(&v), Err(Bad::Tenant));
    }

    #[test]
    fn the_registered_addresses_are_read_normalized_and_optional() {
        // absent: none registered (an old roster still reads)
        assert!(read(&sample()).unwrap().emails.is_empty());
        let mut v = sample();
        v["emails"] = json!([" Owner@Example.com", "staff@example.com"]);
        assert_eq!(
            read(&v).unwrap().emails,
            ["owner@example.com", "staff@example.com"]
        );
        let bad = |emails: Value| {
            let mut v = sample();
            v["emails"] = emails;
            read(&v).unwrap_err()
        };
        // one bad entry refuses the roster; nothing is skipped
        assert_eq!(bad(json!(["owner@example.com", "owner"])), Bad::Email);
        assert_eq!(bad(json!(["owner@example.com", 1])), Bad::Email);
        // the same address twice, once normalized
        assert_eq!(
            bad(json!(["owner@example.com", "OWNER@example.com "])),
            Bad::Email
        );
        assert_eq!(bad(json!("owner@example.com")), Bad::Shape);
        assert_eq!(Bad::Email.as_str(), "bad_email");
    }

    #[test]
    fn strict_reading() {
        assert_eq!(parse("{", SITES), Err(Bad::NotJson));
        assert_eq!(parse("[]", SITES), Err(Bad::Shape));
        let bad = |edit: &dyn Fn(&mut Value)| {
            let mut v = sample();
            edit(&mut v);
            read(&v).unwrap_err()
        };
        // a field nobody named, at each level
        assert_eq!(bad(&|v| v["client_id"] = json!("x")), Bad::UnknownField);
        assert_eq!(
            bad(&|v| v["members"][0]["shell"] = json!(true)),
            Bad::UnknownField
        );
        assert_eq!(
            bad(&|v| v["members"][0]["keys"][0]["options"] = json!("pty")),
            Bad::UnknownField
        );
        assert_eq!(bad(&|v| v["name"] = json!(1)), Bad::Shape);
        assert_eq!(bad(&|v| v["members"] = json!({})), Bad::Shape);
        assert_eq!(bad(&|v| v["members"][0]["keys"] = json!(null)), Bad::Shape);
        assert_eq!(
            bad(&|v| v["members"][0]["identity_id"] = json!("M 1")),
            Bad::Member
        );
        assert_eq!(
            bad(&|v| v["members"][1]["identity_id"] = json!("m-01")),
            Bad::Repeated
        );
        for roles in [
            json!([]),
            json!(["owner", "owner"]),
            json!(["root"]),
            json!("owner"),
        ] {
            assert_eq!(
                bad(&|v| v["members"][0]["roles"] = roles.clone()),
                Bad::Roles
            );
        }
        for scope in [
            json!("all"),
            json!([]),
            json!(["site3", "site3"]),
            json!(["../x"]),
            json!(null),
        ] {
            assert_eq!(
                bad(&|v| v["members"][1]["scope"] = scope.clone()),
                Bad::Scope,
                "{scope}"
            );
        }
        assert_eq!(
            bad(&|v| {
                v["members"][1].as_object_mut().unwrap().remove("scope");
            }),
            Bad::Scope
        );
        // a key is one ed25519 key and nothing around it
        for line in [
            format!("{} me@laptop", key(0)),
            format!("no-pty {}", key(0)),
            format!("{}\n{}", key(0), key(1)),
            key(0).replace("ssh-ed25519", "ssh-rsa"),
            key(0)[..70].to_string(),
            String::new(),
        ] {
            assert_eq!(
                bad(&|v| v["members"][0]["keys"][0]["public_key"] = json!(line.clone())),
                Bad::Key,
                "{line:?}"
            );
        }
        assert_eq!(
            bad(&|v| v["members"][1]["keys"][0]["public_key"] = json!(key(0))),
            Bad::Repeated
        );
        assert_eq!(
            bad(&|v| v["members"][0]["keys"][0]["use"] = json!("both")),
            Bad::Key
        );
        assert_eq!(
            bad(&|v| v["members"][0]["keys"][0]["added"] = json!("yesterday")),
            Bad::Key
        );
        assert_eq!(
            bad(&|v| {
                v["members"][0]["keys"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("added");
            }),
            Bad::Key
        );
        assert_eq!(
            bad(&|v| v["members"][0]["keys"][0]["revoked"] = json!(true)),
            Bad::Key
        );
        assert_eq!(
            bad(&|v| v["members"][0]["keys"][0]["fingerprint"] = json!("MD5:aa")),
            Bad::Key
        );
        let mut v = sample();
        v["members"][0]["keys"][0]["fingerprint"] = json!(format!(
            "SHA256:{}",
            core::iter::repeat_n('a', 43).collect::<String>()
        ));
        assert!(read(&v).is_ok());
        assert_eq!(Bad::TenantIsSiteCode.as_str(), "tenant_id_is_a_site_code");
    }

    /// DESIGN-customer-sshkey r7 §3 / §4 (r1 L1): an ssh key's end and sites are read strictly
    /// when written; an entry key names neither and stays ed25519.
    #[test]
    fn an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither() {
        use crate::sshkey::tests::key_line;
        use crate::sshkey::KeyKind;
        let bad = |edit: &dyn Fn(&mut Value)| {
            let mut v = sample();
            edit(&mut v);
            read(&v).err()
        };
        // m-01's ssh key is members[0].keys[1]
        let ssh = |f: &'static str, x: Value| {
            move |v: &mut Value| v["members"][0]["keys"][1][f] = x.clone()
        };
        for (field, value) in [
            ("expires", json!("2027-02-01T00:00:30Z")),
            ("expires", json!("2027-02-01")),
            // a real day and time (001c4 N1)
            ("expires", json!("2027-13-01T00:00:00Z")),
            ("expires", json!("2027-02-29T00:00:00Z")),
            ("expires", json!("2027-02-01T24:00:00Z")),
            ("expires", json!("2027-02-01T00:60:00Z")),
            ("expires", json!(null)),
            ("expires", json!(1)),
            ("sites", json!([])),
            ("sites", json!(["site2", "site2"])),
            ("sites", json!(["../x"])),
            ("sites", json!("site2")),
            ("public_key", json!(format!("{} me@laptop", key(1)))),
            ("public_key", json!(key_line(KeyKind::SkEcdsa, 2, b"web:"))),
        ] {
            assert_eq!(
                bad(&ssh(field, value.clone())),
                Some(Bad::Key),
                "{field} {value}"
            );
        }
        // a member with a site list: a key opens only sites in that list
        assert_eq!(
            bad(&|v| v["members"][1]["keys"][1]["sites"] = json!(["site2"])),
            Some(Bad::Key),
            "reason: key_site_outside_scope"
        );
        // an entry key: ed25519, no end, no sites
        for (field, value) in [
            ("expires", json!("2027-02-01T00:00:00Z")),
            ("sites", json!(["site2"])),
            (
                "public_key",
                json!(key_line(KeyKind::SkEd25519, 2, b"ssh:")),
            ),
        ] {
            let edit = move |v: &mut Value| v["members"][0]["keys"][0][field] = value.clone();
            assert_eq!(bad(&edit), Some(Bad::Key), "reason: entry_key_{field}");
        }
        // the two security-key kinds are ssh keys like ed25519
        let mut v = sample();
        v["members"][0]["keys"][1]["public_key"] = json!(key_line(KeyKind::SkEd25519, 2, b"ssh:"));
        v["members"][1]["keys"][1]["public_key"] = json!(key_line(KeyKind::SkEcdsa, 3, b"ssh:"));
        let r = read(&v).unwrap();
        assert_eq!(r.members[0].keys[1].kind, Some(KeyKind::SkEd25519));
        assert_eq!(r.members[1].keys[1].kind, Some(KeyKind::SkEcdsa));
        assert_eq!(
            r.members[0].keys[1].expires.as_deref(),
            Some("2027-02-01T00:00:00Z")
        );
        assert_eq!(r.members[0].keys[1].sites, ["site2", "site3"]);
        assert_eq!(
            (r.members[0].keys[0].kind, r.members[0].keys[0].sites.len()),
            (None, 0)
        );
    }

    /// §2: the jump account's line forwards to the site's port 22 and nothing else; the site
    /// user's line takes the host's bridge address only; both end at the key's end, in UTC.
    #[test]
    fn the_jump_and_site_lines_open_one_site_until_the_key_ends() {
        let mut v = sample();
        v["members"][1]["roles"] = json!(["admin"]);
        // m-02's key ends earlier, on the minute
        v["members"][1]["keys"][1]["expires"] = json!("2026-12-22T09:30:00Z");
        let r = read(&v).unwrap();
        let now = "2026-12-10T00:00:00Z";
        assert_eq!(
            jump_lines(&r, "site3", "10.77.0.12", now).unwrap(),
            [
                format!("restrict,port-forwarding,permitopen=\"10.77.0.12:22\",expiry-time=\"202702010000Z\",command=\"/usr/sbin/nologin\" {}", key(1)),
                format!("restrict,port-forwarding,permitopen=\"10.77.0.12:22\",expiry-time=\"202612220930Z\",command=\"/usr/sbin/nologin\" {}", key(4)),
            ]
        );
        assert_eq!(
            ct_lines(&r, "site3", now).unwrap(),
            [
                format!(
                    "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202702010000Z\" {}",
                    key(1)
                ),
                format!(
                    "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202612220930Z\" {}",
                    key(4)
                ),
            ]
        );
        // a key opens only the sites it lists, even where its member reaches: m-01 reaches every
        // site of the tenant, its key lists site2 and site3, so site4 gets no line
        assert!(
            ct_lines(&r, "site4", now).unwrap().is_empty(),
            "reason: key_not_listing_site"
        );
        assert!(jump_lines(&r, "site4", "10.77.0.14", now)
            .unwrap()
            .is_empty());
        // and m-02 lists (and reaches) site3 alone
        assert_eq!(
            ct_lines(&r, "site2", now).unwrap(),
            [format!(
                "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202702010000Z\" {}",
                key(1)
            )]
        );
        assert_eq!(
            ssh_lines(&r, "site2", NOW).unwrap(),
            [old_line(&key(1), "m-01")]
        );
        // past its end a key gives no line, at the minute and after
        for later in ["2026-12-22T09:30:00Z", "2026-12-23T00:00:00Z"] {
            assert_eq!(
                ct_lines(&r, "site3", later).unwrap().len(),
                1,
                "reason: expired_key_line {later}"
            );
            assert_eq!(
                jump_lines(&r, "site3", "10.77.0.12", later).unwrap().len(),
                1
            );
            // the old-shape line too (afb95 L1)
            assert_eq!(
                ssh_lines(&r, "site3", later).unwrap().len(),
                1,
                "reason: expired_old_line {later}"
            );
        }
        assert_eq!(
            ssh_lines(&r, "site3", "2026-12-22T09:29:59Z")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(ssh_lines(&r, "site3", "now"), Err(LinesBad::Now));
        assert_eq!(ssh_lines(&r, "../x", now), Err(LinesBad::Site));
        assert_eq!(
            ct_lines(&r, "site3", "2026-12-22T09:29:59Z").unwrap().len(),
            2
        );
        // revoked, or a member who may not administer: no line
        let mut w = v.clone();
        w["members"][1]["keys"][1]["revoked"] = json!("2026-12-01T00:00:00Z");
        w["members"][0]["roles"] = json!(["editor"]);
        let r2 = read(&w).unwrap();
        assert!(
            ct_lines(&r2, "site3", now).unwrap().is_empty(),
            "reason: revoked_or_editor_line"
        );
        assert!(jump_lines(&r2, "site3", "10.77.0.12", now)
            .unwrap()
            .is_empty());
        // the container's address is one on the bridge, and not the host's
        for ct in [
            "10.77.0.1",
            "10.78.0.12",
            "10.77.0.012",
            "10.77.0",
            "site3",
            "",
        ] {
            assert_eq!(
                jump_lines(&r, "site3", ct, now),
                Err(LinesBad::CtAddress),
                "{ct:?}"
            );
        }
        assert_eq!(ct_lines(&r, "../x", now), Err(LinesBad::Site));
        assert_eq!(ct_lines(&r, "site3", "2026-12-10"), Err(LinesBad::Now));
        assert_eq!(
            jump_lines(&r, "site3", "10.77.0.12", "now"),
            Err(LinesBad::Now)
        );
        assert_eq!(LinesBad::CtAddress.as_str(), "bad_ct_address");
    }

    /// r7 §3 (5b560 12-09 on 18992's 6(a), 001c4 M1): a roster from before `expires` / `sites`
    /// still reads. Its ssh key without one of them is not migrated: it opens no site, the
    /// entry lines and every other key stay as they were, and the count says how many are left.
    #[test]
    fn an_ssh_key_not_migrated_opens_nothing_and_stops_nothing_else() {
        let now = "2026-12-10T00:00:00Z";
        let before = read(&sample()).unwrap();
        assert_eq!(unmigrated_ssh_keys(&before), 0);
        for field in ["expires", "sites"] {
            let mut v = sample();
            v["members"][0]["keys"][1]
                .as_object_mut()
                .unwrap()
                .remove(field);
            let r = read(&v).unwrap_or_else(|b| panic!("reason: old_roster_refused {field} {b:?}"));
            assert_eq!(
                unmigrated_ssh_keys(&r),
                1,
                "reason: unmigrated_not_counted {field}"
            );
            assert_eq!(
                entry_lines(&r),
                entry_lines(&before),
                "reason: entry_lines_changed {field}"
            );
            assert!(
                ct_lines(&r, "site3", now).unwrap().is_empty(),
                "reason: unmigrated_key_line {field}"
            );
            assert!(jump_lines(&r, "site3", "10.77.0.12", now)
                .unwrap()
                .is_empty());
            assert!(ssh_lines(&r, "site3", NOW).unwrap().is_empty());
            // the member's other keys, and a migrated key of an admin, still open
            let mut w = v.clone();
            w["members"][1]["roles"] = json!(["admin"]);
            let r = read(&w).unwrap();
            assert_eq!(
                ct_lines(&r, "site3", now).unwrap(),
                [format!(
                    "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202702010000Z\" {}",
                    key(4)
                )]
            );
        }
        // a revoked key opens nothing either way: it is not counted, the migration leaves it
        // as it is (001c4 L2); the same key not revoked is
        let mut v = sample();
        v["members"][1]["keys"][1]
            .as_object_mut()
            .unwrap()
            .remove("sites");
        assert_eq!(unmigrated_ssh_keys(&read(&v).unwrap()), 1);
        v["members"][1]["keys"][1]["revoked"] = json!("2026-12-01T00:00:00Z");
        assert_eq!(
            unmigrated_ssh_keys(&read(&v).unwrap()),
            0,
            "reason: revoked_counted"
        );
        v["members"][1]["keys"][1]["revoked"] = Value::Null;
        v["members"][1]["revoked"] = json!("2026-12-01T00:00:00Z");
        assert_eq!(
            unmigrated_ssh_keys(&read(&v).unwrap()),
            0,
            "reason: revoked_member_counted"
        );
    }
}
