// SPDX-License-Identifier: Apache-2.0
//! Plans for the three actions on a customer's own access (DESIGN-gate-signed-ops-001c4-1210 r1):
//!
//! ```text
//! site-plan ssh-key-add <code> <YYYY-MM-DDThh:mm:00Z> <type> <base64>
//! site-plan ssh-key-remove <code> <SHA256:…>
//! site-plan login-link <code> <sha256 of the token>
//! ```
//! - A store format of its own (`ez2-site-plan-v3`), signed with a prefix of its own: neither a
//!   v1 nor a v2 signature carries one of these out, nor the other way round.
//! - Every one goes through `site-apply` with the owner's signature; none without.
//! - The member is the one root named for the card ([`member_of`]); root's worker looks again.
//! - Adding a key and a login ask root's file `signed-ops/<customer>` ([`open_for`]). Taking a key
//!   away asks neither that nor the writing switch, and waits for nothing else on the site.
//!
//! The gate's side; nothing here changes a site. Linux host only.

use crate::site_operation_dispatch as d;
use aib_cloud_host::site_operation_proof as proof;
use aib_cloud_host::site_operation_replay as replay;

/// Root's files that say which of the two a customer has (`/etc/ez2/signed-ops/<customer>`).
pub const OPEN_DIR: &str = "signed-ops";
pub const ADD: &str = "ssh-key-add";
pub const REMOVE: &str = "ssh-key-remove";
pub const LOGIN: &str = "login-link";
/// The largest plan; [`d::busy`] and root's worker read no more of one.
const PLAN_MAX: usize = 1024;

/// The lines after the head, in order.
fn rest_keys(action: &str) -> Option<&'static [&'static str]> {
    match action {
        ADD => Some(&[
            "member",
            "domain",
            "fingerprint",
            "until",
            "key_type",
            "key_base64",
        ]),
        REMOVE => Some(&["member", "domain", "fingerprint"]),
        LOGIN => Some(&["member", "domain", "token_sha256"]),
        _ => None,
    }
}

/// A v3 plan as the gate stores it; its id is the SHA-256 of [`PlanV3::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanV3 {
    pub tenant: String,
    pub serial: String,
    pub action: String,
    /// the table's public code
    pub target: String,
    pub nonce: [u8; 32],
    pub issued: u64,
    pub expires: u64,
    rest: Vec<String>,
}

impl PlanV3 {
    pub fn text(&self) -> String {
        let mut t = format!(
            "ez2-site-plan-v3\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.tenant,
            self.serial,
            self.action,
            self.target,
            d::hex(&self.nonce),
            self.issued,
            self.expires
        );
        for (k, v) in rest_keys(&self.action)
            .unwrap_or(&[])
            .iter()
            .zip(&self.rest)
        {
            t.push_str(&format!("{k} {v}\n"));
        }
        t
    }

    pub fn id(&self) -> String {
        use sha2::Digest;
        d::hex(&sha2::Sha256::digest(self.text().as_bytes()))
    }

    /// The line `key`; empty when this action has none.
    pub fn get(&self, key: &str) -> &str {
        rest_keys(&self.action)
            .unwrap_or(&[])
            .iter()
            .position(|k| *k == key)
            .and_then(|i| self.rest.get(i))
            .map_or("", String::as_str)
    }

    /// Only a text [`PlanV3::text`] would write again, whose values are what they must be and
    /// whose key is the one its fingerprint names.
    pub fn parse(t: &str) -> Option<PlanV3> {
        if t.len() > PLAN_MAX {
            return None;
        }
        let l: Vec<&str> = t.strip_suffix('\n')?.split('\n').collect();
        let (head, rest) = l.split_at_checked(8)?;
        let ["ez2-site-plan-v3", tenant, serial, action, target, nonce, issued, expires] = head
        else {
            return None;
        };
        let keys = rest_keys(action)?;
        if rest.len() != keys.len() {
            return None;
        }
        let mut values = Vec::new();
        for (line, want) in rest.iter().zip(keys) {
            let v = line.strip_prefix(want)?.strip_prefix(' ')?;
            if v.is_empty() || v.contains(' ') {
                return None;
            }
            values.push(v.to_owned());
        }
        let p = PlanV3 {
            tenant: (*tenant).into(),
            serial: (*serial).into(),
            action: (*action).into(),
            target: (*target).into(),
            nonce: d::unhex32(nonce)?,
            issued: issued.parse().ok()?,
            expires: expires.parse().ok()?,
            rest: values,
        };
        let shaped = p
            .proof_plan()
            .is_some_and(|x| proof::signing_payload(&x).is_ok());
        let key_is = p.action != ADD || p.key().is_some();
        (shaped && key_is && p.text() == t).then_some(p)
    }

    /// The public key of an add, when it is the one the signed fingerprint names.
    pub fn key(&self) -> Option<aib_cloud::sshkey::SshKey> {
        let line = format!("{} {}", self.get("key_type"), self.get("key_base64"));
        aib_cloud::sshkey::valid_ssh_key(&line)
            .ok()
            .filter(|k| crate::gate::fingerprint(&k.blob) == self.get("fingerprint"))
    }

    pub fn proof_plan(&self) -> Option<proof::Plan<'_>> {
        let of = proof::Access {
            code: &self.target,
            member: self.get("member"),
            domain: self.get("domain"),
        };
        let fingerprint = self.get("fingerprint");
        let target = match self.action.as_str() {
            ADD => proof::Target::SshKeyAdd {
                of,
                fingerprint,
                until: self.get("until"),
            },
            REMOVE => proof::Target::SshKeyRemove { of, fingerprint },
            LOGIN => proof::Target::LoginLink {
                of,
                token_sha256: self.get("token_sha256"),
            },
            _ => return None,
        };
        Some(proof::Plan {
            tenant: &self.tenant,
            serial_code: &self.serial,
            target,
            plan_sha256: d::unhex32(&self.id())?,
            nonce: self.nonce,
            issued_at: self.issued,
            expires_at: self.expires,
        })
    }

    /// The gate's answer: the head lines aibd already reads, then every signed line. The key
    /// itself is not said again.
    fn answer(&self) -> String {
        let id = self.id();
        let mut out = format!(
            "plan_id {id}\nplan_sha256 {id}\ntenant {}\nserial {}\naction {}\ntarget {}\nnonce {}\nexpires_at {}\n",
            self.tenant,
            self.serial,
            self.action,
            self.target,
            d::hex(&self.nonce),
            self.expires
        );
        for (k, v) in rest_keys(&self.action)
            .unwrap_or(&[])
            .iter()
            .zip(&self.rest)
        {
            if !k.starts_with("key_") {
                out.push_str(&format!("{k} {v}\n"));
            }
        }
        out
    }
}

/// What root says with a v3 `site-plan`: `member <id>`, one line.
pub fn member_of(said: &str) -> Option<&str> {
    said.strip_prefix("member ")?
        .strip_suffix('\n')
        .filter(|m| aib_cloud::site::valid_code(m))
}

/// The customer has this action. A file that is not there, or says a word that is not one of the
/// two, opens neither; taking a key away is never asked here.
pub fn open_for(at: d::OpPlace, customer: &str, action: &str) -> bool {
    if action == REMOVE {
        return true;
    }
    (at.read_policy)(&at.etc.join(OPEN_DIR).join(customer), at.root_uid, 64).is_some_and(|t| {
        t.ends_with('\n')
            && t.lines().all(|l| l == ADD || l == LOGIN)
            && t.lines().any(|l| l == action)
    })
}

/// The gate's switches for one action.
fn open(at: d::OpPlace, customer: &str, action: &str) -> Result<(), &'static str> {
    if !d::store_ok(at) || (action != REMOVE && !d::enabled(at)) {
        return Err("ops_closed");
    }
    if open_for(at, customer, action) {
        Ok(())
    } else {
        Err("not_open_yet")
    }
}

/// `site-plan ssh-key-add | ssh-key-remove | login-link`; `words` are the ones after `site-plan`.
/// `None`: not one of these. `Err`: a word for the page.
pub fn plan(
    at: d::OpPlace,
    t: &d::Tenant,
    member: Option<&str>,
    words: &[&str],
    now: u64,
) -> Option<Result<String, &'static str>> {
    let (action, code, rest): (&str, &str, Vec<String>) = match *words {
        [ADD, code, until, kind, base64] => {
            let key = aib_cloud::sshkey::valid_ssh_key(&format!("{kind} {base64}"));
            let Ok(key) = key else {
                return Some(Err("key_bad"));
            };
            let fp = crate::gate::fingerprint(&key.blob);
            let rest = vec![fp, until.into(), kind.into(), base64.into()];
            (ADD, code, rest)
        }
        [REMOVE, code, fp] => (REMOVE, code, vec![fp.into()]),
        [LOGIN, code, sha256] => (LOGIN, code, vec![sha256.into()]),
        _ => return None,
    };
    Some(store(at, t, member, action, code, rest, now))
}

fn store(
    at: d::OpPlace,
    t: &d::Tenant,
    member: Option<&str>,
    action: &str,
    code: &str,
    own: Vec<String>,
    now: u64,
) -> Result<String, &'static str> {
    open(at, t.name, action)?;
    let (_, domain) = t
        .sites
        .iter()
        .find(|(c, _)| *c == code)
        .ok_or("site_not_yours")?;
    let mut rest = vec![member.ok_or("ops_closed")?.to_owned(), (*domain).to_owned()];
    rest.extend(own);
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| "ops_closed")?;
    let p = PlanV3 {
        tenant: t.name.into(),
        serial: t.serial.into(),
        action: action.into(),
        target: code.into(),
        nonce,
        issued: now,
        expires: now + d::PLAN_SECS,
        rest,
    };
    // the plan reads back as itself, every value in its shape, before it is stored
    if PlanV3::parse(&p.text()).as_ref() != Some(&p) {
        return Err("plan_bad");
    }
    if action == ADD && proof::until_secs(p.get("until")).is_none_or(|u| u <= now) {
        return Err("until_past");
    }
    d::put_new(&at.store.join("plans"), &p.id(), &p.text()).map_err(|_| "ops_closed")?;
    Ok(p.answer())
}

/// `site-apply` of a v3 plan, the store lock held. The same plan again ⇒ the same operation.
pub fn apply(
    at: d::OpPlace,
    t: &d::Tenant,
    text: &str,
    a: &proof::ApplyProof,
    now: u64,
    worker: &dyn d::Worker,
) -> d::Answer {
    let p = PlanV3::parse(text).ok_or(())?;
    if p.id() != a.plan_id || p.tenant != t.name || p.serial != t.serial {
        return Err(());
    }
    open(at, t.name, &p.action).map_err(|_| ())?;
    let owner = (at.read_policy)(
        &at.etc.join("owners").join(t.name),
        at.root_uid,
        proof::OWNER_FILE_MAX,
    )
    .ok_or(())?;
    let plan = p.proof_plan().ok_or(())?;
    let signed = |when| proof::verify(&plan, t.name, t.serial, when, &owner, None, &a.signature);
    let consumed = at.store.join("consumed");
    let op = d::new_op_id(now).ok_or(())?;
    // used before: still this owner's signature, then what became of it
    let used = std::fs::symlink_metadata(consumed.join(&a.plan_id)).is_ok();
    signed(if used { p.issued } else { now }).map_err(|_| ())?;
    let same_site = t
        .sites
        .iter()
        .any(|(c, dom)| *c == p.target && *dom == p.get("domain"));
    if !used && !same_site {
        return Err(());
    }
    match replay::consume(&consumed, &a.plan_id, &op) {
        Ok(replay::Consumption::New) if !used => Ok(d::start(at, t, a, &op, worker)),
        Ok(replay::Consumption::Existing(old)) => d::existing(at, t, &a.plan_id, &old, now),
        _ => Err(()),
    }
}
