// SPDX-License-Identifier: Apache-2.0
//! Whose SSH keys go when a computer or a member is stopped (DECISION-ssh-simple-first, 18992 12-10):
//! their own, and those of everybody they let in. Somebody who is leaving may have let in a key of
//! their own under another name; so the people a computer answers for (`sponsor` in the roster) go
//! with it, and with the member whose computer it is.
//!
//! A computer's own card is shut out by its line on the stopped list alone: the gate asks the list at
//! every command ([`crate::cards::who`]). The keys are then stopped one by one, as if each had been
//! asked for ([`crate::stopcmd`]).
//!
//! An add going on at the same moment: the list is written before the roster is read here, and an add
//! writes the roster before it asks the list ([`barred`]) under the jump files' lock. So either its key
//! is seen here or its line is not written.
//! Linux host only; nothing here is for Windows.

use crate::cards::Computer;
use crate::jumpfile::fingerprints;
use crate::stoplist::{Kind, Stopped};
use serde_json::Value;

/// Who is stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whom {
    /// `c-…`
    Computer(String),
    Member {
        tenant: String,
        member: String,
    },
}

impl Whom {
    /// The line it has on the stopped list.
    pub fn row(&self) -> (Kind, String) {
        match self {
            Whom::Computer(c) => (Kind::Computer, c.clone()),
            Whom::Member { tenant, member } => (Kind::Member, format!("{tenant}/{member}")),
        }
    }

    /// Whom a line of the list stops; `None` for a key or a serial.
    pub fn of(kind: Kind, value: &str) -> Option<Whom> {
        match kind {
            Kind::Computer | Kind::Replaced | Kind::Lost => Some(Whom::Computer(value.to_owned())),
            Kind::Member => value.split_once('/').map(|(t, m)| Whom::Member {
                tenant: t.to_owned(),
                member: m.to_owned(),
            }),
            Kind::Serial | Kind::Key | Kind::SshKey | Kind::Entry => None,
        }
    }

    pub fn listed(&self, list: &Stopped) -> bool {
        match self {
            Whom::Computer(c) => list.computer(c),
            Whom::Member { tenant, member } => list.member(tenant, member),
        }
    }
}

/// The host's files about computers, and how far their stops are.
pub trait WhomHost {
    /// Puts them on the stopped list, read back.
    fn list_whom(&mut self, whom: &Whom, why: &str) -> Result<(), String>;
    /// The code of every computer there is a file of.
    fn computers(&self) -> Result<Vec<String>, String>;
    /// `Ok(None)` only when there is no such file.
    fn computer(&self, id: &str) -> Result<Option<Computer>, String>;
    /// The tenant of a customer's word.
    fn tenant_word(&self, customer: &str) -> Option<String>;
    /// Whether nothing is left to do for them.
    fn whom_done(&self, whom: &Whom) -> bool;
    fn set_whom_done(&mut self, whom: &Whom) -> bool;
}

/// One person whose key goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub member: String,
    /// As the roster writes it; not every member has one.
    pub name: Option<String>,
    pub fp: String,
    pub sites: Vec<String>,
}

/// Who goes with them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// Empty when it could not be told.
    pub tenant: String,
    pub people: Vec<Person>,
    /// What could not be read, or lets them in and is no SSH key: not done while there is any.
    pub left: Vec<String>,
}

/// Everybody whose key goes with `whom`; `Ok(None)` when there is no such computer or member.
pub fn look(
    host: &dyn WhomHost,
    roster_text: &dyn Fn(&str) -> Result<Option<String>, String>,
    whom: &Whom,
) -> Option<Found> {
    let mut found = Found::default();
    let (member, computers) = match whom {
        Whom::Computer(id) => match host.computer(id) {
            Ok(None) => return None,
            Ok(Some(c)) => {
                let Some(t) = host.tenant_word(&c.customer) else {
                    found.left.push("tenant_unread".to_owned());
                    return Some(found);
                };
                found.tenant = t;
                (c.member, vec![id.clone()])
            }
            Err(w) => {
                found.left.push(w);
                return Some(found);
            }
        },
        Whom::Member { tenant, member } => {
            found.tenant.clone_from(tenant);
            let ids = computers_of(host, tenant, member, &mut found.left);
            (member.clone(), ids)
        }
    };
    let roster = roster_text(&found.tenant)
        .ok()
        .flatten()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let Some(members) = roster.as_ref().and_then(|r| r.get("members")?.as_array()) else {
        found.left.push("roster_unread".to_owned());
        return Some(found);
    };
    let mut there = false;
    for m in members {
        let id = m.get("identity_id").and_then(Value::as_str);
        let own = id == Some(member.as_str());
        there |= own;
        let sponsor = m.get("sponsor").and_then(Value::as_str);
        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s)) {
            keys_of(m, id.unwrap_or_default(), &mut found);
        }
    }
    (there || matches!(whom, Whom::Computer(_)) || !computers.is_empty()).then_some(found)
}

/// The computers that go with them, and what could not be read: a computer, or every computer of a
/// member whose file reads.
pub fn computers_of_whom(host: &dyn WhomHost, whom: &Whom) -> (Vec<String>, Vec<String>) {
    let mut left = Vec::new();
    let ids = match whom {
        Whom::Computer(id) => vec![id.clone()],
        Whom::Member { tenant, member } => computers_of(host, tenant, member, &mut left),
    };
    (ids, left)
}

/// The computers of a member. One whose file does not read may be theirs, and is said.
fn computers_of(
    host: &dyn WhomHost,
    tenant: &str,
    member: &str,
    left: &mut Vec<String>,
) -> Vec<String> {
    let ids = match host.computers() {
        Ok(ids) => ids,
        Err(w) => {
            left.push(w);
            return Vec::new();
        }
    };
    let mut theirs = Vec::new();
    for id in ids {
        match host.computer(&id) {
            Ok(Some(c)) if c.member == member => match host.tenant_word(&c.customer) {
                Some(t) if t == tenant => theirs.push(id),
                Some(_) => {}
                None => left.push(format!("tenant_unread:{id}")),
            },
            Ok(_) => {}
            Err(w) => left.push(format!("{w}:{id}")),
        }
    }
    theirs
}

/// A member's keys that are not revoked. An entry key lets them in by another door, which a stop
/// here does not shut: said, so that nobody takes them for shut out.
fn keys_of(m: &Value, id: &str, found: &mut Found) {
    let keys = m.get("keys").and_then(Value::as_array);
    for k in keys.into_iter().flatten() {
        if k.get("revoked").is_some_and(|r| !r.is_null()) {
            continue;
        }
        let word = |f: &str| k.get(f).and_then(Value::as_str);
        if word("use") == Some("entry") {
            found.left.push(format!("entry_key:{id}"));
            continue;
        }
        let Some(fp) = fp_of(k) else {
            found.left.push(format!("key_unread:{id}"));
            continue;
        };
        let sites = k.get("sites").and_then(Value::as_array);
        found.people.push(Person {
            member: id.to_owned(),
            name: m.get("name").and_then(Value::as_str).map(str::to_owned),
            fp,
            sites: sites
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect(),
        });
    }
}

/// The fingerprint of a roster's key, out of the key itself: what sshd goes by.
fn fp_of(k: &Value) -> Option<String> {
    fingerprints(k.get("public_key")?.as_str()?)
        .into_iter()
        .next()
}

/// The keys in a roster whose member, sponsor, or sponsor's member is stopped. `Err` when that
/// cannot be told. For who writes lines, under the jump files' lock.
pub fn barred(
    host: &dyn WhomHost,
    roster: &Value,
    tenant: &str,
    list: &Stopped,
) -> Result<Vec<String>, &'static str> {
    let members = roster
        .get("members")
        .and_then(Value::as_array)
        .ok_or("roster_unread")?;
    let mut out = Vec::new();
    for m in members {
        let word = |f: &str| m.get(f).and_then(Value::as_str);
        let mut stopped = word("identity_id").is_none_or(|id| list.member(tenant, id));
        if let Some(c) = word("sponsor") {
            // one without a file answers for nobody
            let file = host.computer(c).map_err(|_| "computer_unread")?;
            stopped |= list.computer(c) || file.is_none_or(|f| list.member(tenant, &f.member));
        }
        if stopped {
            let keys = m.get("keys").and_then(Value::as_array);
            out.extend(keys.into_iter().flatten().filter_map(fp_of));
        }
    }
    Ok(out)
}
