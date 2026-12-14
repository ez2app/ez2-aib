// SPDX-License-Identifier: Apache-2.0
//! Plans for what an owner does about who comes in (DESIGN-gate-signed-ops-001c4-1210 r7): the three
//! on a customer's own access, the people let in by ssh, and another computer of the customer.
//!
//! ```text
//! site-plan ssh-key-add <code> <YYYY-MM-DDThh:mm:00Z> <type> <base64>
//! site-plan ssh-key-remove <code> <SHA256:…>
//! site-plan login-link <code> <sha256 of the token> <login>
//! site-plan ssh-user-add <code> <u-…> <name> <YYYY-MM-DDThh:mm:00Z> ssh-ed25519 <base64>
//! site-plan ssh-user-extend <code> <u-…> <name> <SHA256:…> <YYYY-MM-DDThh:mm:00Z>
//! site-plan ssh-user-stop <code> <u-…> <name> <SHA256:…>
//! site-plan ssh-user-pause <code> <u-…> <name> <SHA256:…>
//! site-plan ssh-user-resume <code> <u-…> <name> <SHA256:…>
//! site-plan ssh-user-vouch <code> <u-…> <name> <SHA256:…>      1 to 5 times these four
//! site-plan computer-stop <c-…> <its member> <its end> <replaced|lost>
//! ```
//! - A store format of its own (`ez2-site-plan-v3`), signed with a prefix of its own: neither a
//!   v1 nor a v2 signature carries one of these out, nor the other way round.
//! - Every one goes through `site-apply` with the owner's signature; none without.
//! - The member is the one root named for the card ([`member_of`]); root's worker looks again.
//! - What lets somebody in asks root's file `signed-ops/<customer>` ([`open_for`]). What only keeps
//!   somebody out ([`closes`]) asks neither that nor the writing switch, and waits for nothing else
//!   on the site.
//! - A name is written as it is signed ([`people::name_signed`]).
//! - A login link names the WordPress user it logs in (SPEC-site-login-card r8, afb95 r4 L2):
//!   exactly these four words, the login one of 1 to 60 of `A-Z a-z 0-9 _ . @ -`
//!   ([`proof::login_ok`]); another shape is `login_bad`, another count no plan at all. It is
//!   signed after the hash.
//!
//! The gate's side; nothing here changes a site. Linux host only.

use crate::site_operation_dispatch as d;
use aib_cloud_host::site_operation_people as people;
use aib_cloud_host::site_operation_proof as proof;
use aib_cloud_host::site_operation_replay as replay;

/// Root's files that say which of [`OPENS`] a customer has (`/etc/ez2/signed-ops/<customer>`).
pub const OPEN_DIR: &str = "signed-ops";
pub const ADD: &str = "ssh-key-add";
pub const REMOVE: &str = "ssh-key-remove";
pub const LOGIN: &str = "login-link";
pub const USER_ADD: &str = "ssh-user-add";
pub const USER_EXTEND: &str = "ssh-user-extend";
pub const USER_STOP: &str = "ssh-user-stop";
pub const USER_PAUSE: &str = "ssh-user-pause";
pub const USER_RESUME: &str = "ssh-user-resume";
pub const USER_VOUCH: &str = "ssh-user-vouch";
pub const COMPUTER_STOP: &str = "computer-stop";
/// What root's file opens for a customer, word by word.
const OPENS: [&str; 6] = [ADD, LOGIN, USER_ADD, USER_EXTEND, USER_RESUME, USER_VOUCH];
/// The target of an action that is at no site.
const NO_SITE: &str = "-";

/// The one kind of key a person is let in with.
const PERSON_KEY: &str = "ssh-ed25519";

/// One of these actions.
pub fn is_action(word: &str) -> bool {
    matches!(word, ADD | REMOVE | LOGIN) || of_all(word)
}

/// The action only keeps somebody out: always open.
pub fn closes(action: &str) -> bool {
    matches!(action, REMOVE | USER_STOP | USER_PAUSE | COMPUTER_STOP)
}

/// The action is about the customer's people and computers: for an owner of the whole customer,
/// and one of some sites only may not.
pub fn of_all(action: &str) -> bool {
    matches!(
        action,
        USER_ADD | USER_EXTEND | USER_STOP | USER_PAUSE | USER_RESUME | USER_VOUCH | COMPUTER_STOP
    )
}

/// The lines of one person vouched for; `member` and `count` stand before the first.
const VOUCHED: [&str; 5] = ["site", "domain", "user", "name", "fingerprint"];

/// The lines after the head, in order; `n` is how many lines there are, for the one action that
/// may have more or fewer.
fn rest_keys(action: &str, n: usize) -> Option<Vec<&'static str>> {
    let keys: &[&'static str] = match action {
        ADD => &[
            "member",
            "domain",
            "fingerprint",
            "until",
            "key_type",
            "key_base64",
        ],
        REMOVE => &["member", "domain", "fingerprint"],
        // the login after the hash: the signed bytes have them in this order
        LOGIN => &["member", "domain", "token_sha256", "login"],
        USER_ADD => &[
            "member",
            "domain",
            "user",
            "name",
            "fingerprint",
            "until",
            "key_type",
            "key_base64",
        ],
        USER_EXTEND => &["member", "domain", "user", "name", "fingerprint", "until"],
        USER_STOP | USER_PAUSE | USER_RESUME => {
            &["member", "domain", "user", "name", "fingerprint"]
        }
        COMPUTER_STOP => &[
            "member",
            "computer",
            "computer_member",
            "computer_end",
            "because",
        ],
        USER_VOUCH => {
            let people = n.checked_sub(2)? / VOUCHED.len();
            let mut keys = vec!["member", "count"];
            keys.extend(VOUCHED.iter().cycle().take(people * VOUCHED.len()));
            return Some(keys);
        }
        _ => return None,
    };
    Some(keys.to_vec())
}

/// A v3 plan as the gate stores it; its id is the SHA-256 of [`PlanV3::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanV3 {
    pub tenant: String,
    pub serial: String,
    pub action: String,
    /// the table's public code, the first one's when there are several; [`NO_SITE`]
    pub target: String,
    pub nonce: [u8; 32],
    pub issued: u64,
    pub expires: u64,
    /// the lines of [`rest_keys`]
    rest: Vec<(&'static str, String)>,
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
        for (k, v) in &self.rest {
            t.push_str(&format!("{k} {v}\n"));
        }
        t
    }

    pub fn id(&self) -> String {
        use sha2::Digest;
        d::hex(&sha2::Sha256::digest(self.text().as_bytes()))
    }

    /// The line `key`, the first of several; empty when this action has none.
    pub fn get(&self, key: &str) -> &str {
        let line = self.rest.iter().find(|(k, _)| *k == key);
        line.map_or("", |(_, v)| v.as_str())
    }

    /// Only a text [`PlanV3::text`] would write again, whose values are what they must be and
    /// whose key is the one its fingerprint names.
    pub fn parse(t: &str) -> Option<PlanV3> {
        if t.len() as u64 > d::PLAN_MAX {
            return None;
        }
        let l: Vec<&str> = t.strip_suffix('\n')?.split('\n').collect();
        let (head, rest) = l.split_at_checked(8)?;
        let ["ez2-site-plan-v3", tenant, serial, action, target, nonce, issued, expires] = head
        else {
            return None;
        };
        let keys = rest_keys(action, rest.len())?;
        if rest.len() != keys.len() {
            return None;
        }
        let mut values = Vec::new();
        for (line, want) in rest.iter().zip(keys) {
            let v = line.strip_prefix(want)?.strip_prefix(' ')?;
            if v.is_empty() || v.contains(' ') {
                return None;
            }
            values.push((want, v.to_owned()));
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
        let people = p.people();
        let shaped = p.proof_plan(&people).is_some_and(|x| p.is_signed_as(&x));
        let key_is = !matches!(p.action.as_str(), ADD | USER_ADD) || p.key().is_some();
        (shaped && key_is && p.text() == t).then_some(p)
    }

    /// The public key of an add, when it is the one the signed fingerprint names; a person's is
    /// `ssh-ed25519`.
    pub fn key(&self) -> Option<aib_cloud::sshkey::SshKey> {
        if self.action == USER_ADD && self.get("key_type") != PERSON_KEY {
            return None;
        }
        let line = format!("{} {}", self.get("key_type"), self.get("key_base64"));
        aib_cloud::sshkey::valid_ssh_key(&line)
            .ok()
            .filter(|k| crate::gate::fingerprint(&k.blob) == self.get("fingerprint"))
    }

    /// Each line of the plan is signed, as it stands here and in this order; the key itself is
    /// signed as its fingerprint.
    fn is_signed_as(&self, plan: &proof::Plan<'_>) -> bool {
        proof::signing_payload(plan).is_ok_and(|bytes| {
            let head = format!("\n{}\n{}\n", self.action, self.target);
            bytes.contains(&format!("{head}{}{}\n", self.signed(), self.id()))
        })
    }

    /// The lines that are signed.
    fn signed(&self) -> String {
        let lines = self.rest.iter().filter(|(k, _)| !k.starts_with("key_"));
        lines.map(|(k, v)| format!("{k} {v}\n")).collect()
    }

    /// The people vouched for; nobody in any other action.
    pub fn people(&self) -> Vec<people::Vouched<'_>> {
        if self.action != USER_VOUCH {
            return Vec::new();
        }
        let each = self.rest.get(2..).unwrap_or_default();
        let (each, _) = each.as_chunks::<{ VOUCHED.len() }>();
        each.iter()
            .map(
                |[(_, site), (_, domain), (_, user), (_, name), (_, fingerprint)]| {
                    people::Vouched {
                        site,
                        domain,
                        person: people::Person {
                            user,
                            name,
                            fingerprint,
                        },
                    }
                },
            )
            .collect()
    }

    /// Every site the plan names, with the domain the person read.
    pub fn sites(&self) -> Vec<(&str, &str)> {
        match self.action.as_str() {
            USER_VOUCH => self.people().iter().map(|p| (p.site, p.domain)).collect(),
            COMPUTER_STOP => Vec::new(),
            _ => vec![(self.target.as_str(), self.get("domain"))],
        }
    }

    /// What is signed; `people` is [`PlanV3::people`].
    pub fn proof_plan<'a>(&'a self, people: &'a [people::Vouched<'a>]) -> Option<proof::Plan<'a>> {
        let of = proof::Access {
            code: &self.target,
            member: self.get("member"),
            domain: self.get("domain"),
        };
        let fingerprint = self.get("fingerprint");
        let who = people::Person {
            user: self.get("user"),
            name: self.get("name"),
            fingerprint,
        };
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
                login: self.get("login"),
            },
            USER_ADD => proof::Target::SshUserAdd {
                of,
                who,
                until: self.get("until"),
            },
            USER_EXTEND => proof::Target::SshUserExtend {
                of,
                who,
                until: self.get("until"),
            },
            USER_STOP => proof::Target::SshUserStop { of, who },
            USER_PAUSE => proof::Target::SshUserPause { of, who },
            USER_RESUME => proof::Target::SshUserResume { of, who },
            USER_VOUCH => proof::Target::SshUserVouch {
                member: of.member,
                people,
            },
            COMPUTER_STOP => proof::Target::ComputerStop {
                member: of.member,
                computer: people::Computer {
                    id: self.get("computer"),
                    member: self.get("computer_member"),
                    end: self.get("computer_end"),
                },
                because: people::Because::parse(self.get("because"))?,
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
        out.push_str(&self.signed());
        out
    }
}

/// What root says with a v3 `site-plan`: `member <id>`, one line.
pub fn member_of(said: &str) -> Option<&str> {
    said.strip_prefix("member ")?
        .strip_suffix('\n')
        .filter(|m| aib_cloud::site::valid_code(m))
}

/// The customer has this action. A file that is not there, or says a word that is not one of
/// [`OPENS`], opens none; keeping somebody out is never asked here.
pub fn open_for(at: d::OpPlace, customer: &str, action: &str) -> bool {
    if closes(action) {
        return true;
    }
    (at.read_policy)(&at.etc.join(OPEN_DIR).join(customer), at.root_uid, 128).is_some_and(|t| {
        let known = t.lines().all(|l| OPENS.contains(&l));
        t.ends_with('\n') && known && t.lines().any(|l| l == action)
    })
}

/// The gate's switches for one action.
fn open(at: d::OpPlace, customer: &str, action: &str) -> Result<(), &'static str> {
    if !d::store_ok(at) || (!closes(action) && !d::enabled(at)) {
        return Err("ops_closed");
    }
    if open_for(at, customer, action) {
        Ok(())
    } else {
        Err("not_open_yet")
    }
}

/// `site-plan <one of these>`; `words` are the ones after `site-plan`.
/// `None`: not one of these. `Err`: a word for the page.
pub fn plan(
    at: d::OpPlace,
    t: &d::Tenant,
    member: Option<&str>,
    words: &[&str],
    now: u64,
) -> Option<Result<String, &'static str>> {
    let own = |v: &[&str]| v.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let (action, sites, rest): (&str, Vec<&str>, Vec<String>) = match *words {
        [ADD, code, until, kind, base64] => {
            let key = aib_cloud::sshkey::valid_ssh_key(&format!("{kind} {base64}"));
            let Ok(key) = key else {
                return Some(Err("key_bad"));
            };
            let fp = crate::gate::fingerprint(&key.blob);
            (ADD, vec![code], own(&[&fp, until, kind, base64]))
        }
        [REMOVE, code, fp] => (REMOVE, vec![code], own(&[fp])),
        // four words, never three: the old form without a login is no plan
        [LOGIN, code, sha256, login] => {
            if !proof::login_ok(login) {
                return Some(Err("login_bad"));
            }
            (LOGIN, vec![code], own(&[sha256, login]))
        }
        [USER_ADD, code, user, name, until, kind, base64] => {
            let key = aib_cloud::sshkey::valid_ssh_key(&format!("{kind} {base64}"));
            let Some(key) = key.ok().filter(|_| kind == PERSON_KEY) else {
                return Some(Err("key_bad"));
            };
            let fp = crate::gate::fingerprint(&key.blob);
            let rest = own(&[user, name, &fp, until, kind, base64]);
            (USER_ADD, vec![code], rest)
        }
        [USER_EXTEND, code, user, name, fp, until] => {
            (USER_EXTEND, vec![code], own(&[user, name, fp, until]))
        }
        [USER_STOP, code, user, name, fingerprint] => {
            let who = people::Person {
                user,
                name,
                fingerprint,
            }
            .to_stop();
            let rest = own(&[who.user, who.name, who.fingerprint]);
            (USER_STOP, vec![code], rest)
        }
        [action @ (USER_PAUSE | USER_RESUME), code, user, name, fp] => {
            (action, vec![code], own(&[user, name, fp]))
        }
        [USER_VOUCH, ref each @ ..]
            if each.len() % 4 == 0 && (1..=people::VOUCH_MAX).contains(&(each.len() / 4)) =>
        {
            let sites = each.iter().step_by(4).copied().collect();
            (USER_VOUCH, sites, own(each))
        }
        [COMPUTER_STOP, id, whose, end, because] => {
            (COMPUTER_STOP, vec![], own(&[id, whose, end, because]))
        }
        _ => return None,
    };
    Some(store(at, t, member, action, &sites, rest, now))
}

fn store(
    at: d::OpPlace,
    t: &d::Tenant,
    member: Option<&str>,
    action: &str,
    sites: &[&str],
    own: Vec<String>,
    now: u64,
) -> Result<String, &'static str> {
    open(at, t.name, action)?;
    let mut domains = Vec::new();
    for code in sites {
        let row = t.sites.iter().find(|(c, _)| c == code);
        domains.push((*row.ok_or("site_not_yours")?.1).to_owned());
    }
    let mut values = vec![member.ok_or("ops_closed")?.to_owned()];
    if action == USER_VOUCH {
        values.push(sites.len().to_string());
        for (who, domain) in own.chunks(4).zip(domains) {
            let mut who = who.iter().cloned();
            values.extend(who.next());
            values.push(domain);
            values.extend(who);
        }
    } else {
        values.extend(domains);
        values.extend(own);
    }
    let keys = rest_keys(action, values.len()).ok_or("plan_bad")?;
    let rest = keys.into_iter().zip(values).collect();
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| "ops_closed")?;
    let p = PlanV3 {
        tenant: t.name.into(),
        serial: t.serial.into(),
        action: action.into(),
        target: sites.first().copied().unwrap_or(NO_SITE).into(),
        nonce,
        issued: now,
        expires: now + d::PLAN_SECS,
        rest,
    };
    // the plan reads back as itself, every value in its shape, before it is stored
    if PlanV3::parse(&p.text()).as_ref() != Some(&p) {
        return Err("plan_bad");
    }
    let ends = matches!(action, ADD | USER_ADD | USER_EXTEND);
    if ends && proof::until_secs(p.get("until")).is_none_or(|u| u <= now) {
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
    let people = p.people();
    let plan = p.proof_plan(&people).ok_or(())?;
    let signed = |when| proof::verify(&plan, t.name, t.serial, when, &owner, None, &a.signature);
    let consumed = at.store.join("consumed");
    let op = d::new_op_id(now).ok_or(())?;
    // used before: still this owner's signature, then what became of it
    let used = std::fs::symlink_metadata(consumed.join(&a.plan_id)).is_ok();
    signed(if used { p.issued } else { now }).map_err(|_| ())?;
    let same = p.sites().iter().all(|(code, domain)| {
        let mut rows = t.sites.iter().filter(|(c, _)| c == code);
        // a person is stopped by the key, whatever the site is called now
        rows.any(|(_, now)| now == domain || p.action == USER_STOP)
    });
    if !used && !same {
        return Err(());
    }
    match replay::consume(&consumed, &a.plan_id, &op) {
        Ok(replay::Consumption::New) if !used => Ok(d::start(at, t, a, &op, worker)),
        Ok(replay::Consumption::Existing(old)) => d::existing(at, t, &a.plan_id, &old, now),
        _ => Err(()),
    }
}
