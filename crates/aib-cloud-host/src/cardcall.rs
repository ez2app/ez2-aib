// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host card-call`: root's look at every line that comes in on a host card, before
//! anything is answered (DESIGN-gate-roster r5 §3).
//!
//! The gate (`ez2-host-gate`, its own account) runs it through `sudo` **without arguments**; what
//! it has to say is two lines on standard input ([`crate::gate::call_text`]):
//!
//! ```text
//! <serial> <connection key> <signing key> <cert end> <customer> <role>
//! <the customer's line>
//! ```
//! Root takes none of it as true by itself: the stopped list, the card, its computer, the member
//! in the roster ([`crate::cards`]), then what the line asks and of which site. Every look is one
//! line in root's own journal, written before the answer; no line, no answer. The customer reads
//! one refusal whatever the reason.
//!
//! The answer starts with [`crate::gate::CALL_OK`] on a line of its own. After it there is nothing for the
//! lines the gate goes on to answer itself; for `card` and `entry …` the answer follows.
//! Linux host only; nothing here is for Windows.

use crate::cardentry::{self, Ask};
use crate::cards::{self, Shown, Who};
use crate::gate::{self, hex_code, name_ok, TableRule, CALL_MAX, CALL_OK};
use crate::signedplan;
use crate::site_code;
use crate::sshpeopleread;
use crate::stoplist::{self, Stopped};
use aib_cloud::customer::Operation;
use aib_cloud::roster::{self, KeyUse, Scope};
use aib_cloud::site::record_tenant;
use aib_cloud_host::site_operation_proof::OWNER_FILE_MAX;
use std::path::Path;

/// The largest site record read.
const RECORD_MAX: usize = 256 * 1024;

/// Where root looks.
#[derive(Clone, Copy)]
pub struct At<'a> {
    pub cards: cards::Place<'a>,
    /// `/etc/ez2/customers`
    pub tables: &'a Path,
    pub rule: TableRule,
    /// The site records, and those of sites still opening (an own domain waiting for its DNS).
    pub records: &'a Path,
    pub creating: &'a Path,
    /// What the lines about people let in by ssh read.
    pub ssh: sshpeopleread::Place<'a>,
    /// The gate's account: the only one that may ask.
    pub gate_uid: u32,
}

/// Which site a line is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of<'a> {
    /// Every site of the customer: only for a member who reaches them all.
    All,
    /// The table's public code.
    Code(&'a str),
    /// The main domain.
    Domain(&'a str),
    /// None, or one only the plan names: the worker asks again with the plan in hand.
    Plan,
}

/// Who may ask it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needs {
    May(Operation),
    Owner,
}

/// What is done once the line is let through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does<'a> {
    /// The gate answers.
    Gate,
    /// The card's own lines.
    Card,
    /// The gate answers; it is told the member, for a plan that names who signs.
    Member,
    /// The sites the member reaches.
    Sites,
    /// This of the site with the table's code.
    Site(&'a str, Ask<'a>),
    /// The code of its plugins and themes.
    Code(&'a str, site_code::Ask<'a>),
    /// The ssh keys of the site with the table's code.
    SshKeys(&'a str),
    /// How to connect to the site of this code.
    SshConnect(&'a str),
    /// The people let in by ssh, and what was done about them.
    SshUsers,
    SshLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Asked<'a> {
    word: &'static str,
    needs: Needs,
    of: Of<'a>,
    does: Does<'a>,
}

/// The list of what a card may ask. What is not here is refused, whatever the gate would do.
fn asked(line: &str) -> Option<Asked<'_>> {
    const READ: Needs = Needs::May(Operation::ReadPrivate);
    // who may read a site's code is who may push it
    const CODE: Needs = Needs::Owner;
    let a = |word, needs, of| {
        Some(Asked {
            word,
            needs,
            of,
            does: Does::Gate,
        })
    };
    let ssh = |word, of, does| {
        let needs = Needs::Owner;
        Some(Asked {
            word,
            needs,
            of,
            does,
        })
    };
    if let Some(rest) = line.strip_prefix("entry ") {
        return entry(rest);
    }
    // a proof is JSON: everything after the first blank
    if line.starts_with("site-apply ") {
        return a("site-apply", Needs::Owner, Of::Plan);
    }
    if line.starts_with("stage-push-apply ") {
        return a("stage-push-apply", Needs::Owner, Of::Plan);
    }
    match line.split(' ').collect::<Vec<_>>()[..] {
        ["card"] => Some(Asked {
            word: "card",
            needs: READ,
            of: Of::Plan,
            does: Does::Card,
        }),
        ["ssh-connect", c] => ssh("ssh-connect", Of::Code(c), Does::SshConnect(c)),
        ["ssh-users"] => ssh("ssh-users", Of::All, Does::SshUsers),
        ["ssh-log"] => ssh("ssh-log", Of::All, Does::SshLog),
        ["status"] => a("status", READ, Of::All),
        ["disk"] => a("disk", READ, Of::All),
        ["sites"] => a("sites", READ, Of::All),
        ["usage"] => a("usage", READ, Of::All),
        ["backup"] => a("backup", READ, Of::All),
        ["plan"] => a("plan", READ, Of::All),
        ["site", d] => a("site", READ, Of::Domain(d)),
        ["ct-status", c] => a("ct-status", READ, Of::Code(c)),
        ["site-ops-targets"] => a("site-ops-targets", Needs::Owner, Of::All),
        ["site-ops-zones"] => a("site-ops-zones", Needs::Owner, Of::All),
        // looks at a name's DNS, at no site (a viewer may, as in the gate)
        ["site-dns-check", _] => a("site-dns-check", READ, Of::Plan),
        ["site-op-status", _] => a("site-op-status", Needs::Owner, Of::Plan),
        ["site-push-list", c] => a("site-push-list", Needs::Owner, Of::Code(c)),
        ["site-push-put", c, _, _] => a("site-push-put", Needs::Owner, Of::Code(c)),
        ["site-code-list", c] => Some(Asked {
            word: "site-code-list",
            needs: CODE,
            of: Of::Code(c),
            does: Does::Code(c, site_code::Ask::List),
        }),
        ["site-code-get", c, kind, slug] => Some(Asked {
            word: "site-code-get",
            needs: CODE,
            of: Of::Code(c),
            does: Does::Code(c, site_code::Ask::get(kind, slug)?),
        }),
        ["site-plan", "create", _] | ["site-plan", "create", _, _] => {
            a("site-plan", Needs::Owner, Of::All)
        }
        ["site-plan", "archive" | "remove" | "golive", c]
        | ["site-plan", "push", c, _, _, _]
        | ["site-plan", "push-undo", c, _] => a("site-plan", Needs::Owner, Of::Code(c)),
        // the plan names who signs: root says who that is
        ["site-plan", signedplan::ADD, c, _, _, _]
        | ["site-plan", signedplan::REMOVE, c, _]
        | ["site-plan", signedplan::LOGIN, c, _, _] => Some(Asked {
            word: "site-plan",
            needs: Needs::Owner,
            of: Of::Code(c),
            does: Does::Member,
        }),
        // people and computers: an owner of the whole customer; which sites, the gate and the
        // worker look at
        ["site-plan", w, ..] if signedplan::of_all(w) => Some(Asked {
            word: "site-plan",
            needs: Needs::Owner,
            of: Of::All,
            does: Does::Member,
        }),
        _ => None,
    }
}

/// `entry …`: named one by one. A site is the table's code of 8; the host's own code of a site is
/// not taken here, and neither is what [`cardentry::parse`] does not name.
fn entry(rest: &str) -> Option<Asked<'_>> {
    let (word, needs, of, does) = match rest.split(' ').collect::<Vec<_>>()[..] {
        // answered from the table: the member's own sites only
        ["sites"] => ("entry-sites", Operation::ReadPrivate, Of::Plan, Does::Sites),
        ["site", code, "ssh-key", "list"] => (
            "entry-ssh-key-list",
            Operation::Administer,
            Of::Code(code),
            Does::SshKeys(code),
        ),
        ["site", code, ref words @ ..] => {
            let ask = cardentry::parse(words)?;
            let (word, request) = ask.needs();
            let does = Does::Site(code, ask);
            // who may list the administrators is who may plan a login for one (`site-plan
            // login-link`): the card's owner
            if ask == Ask::LoginAdmins {
                return Some(Asked {
                    word,
                    needs: Needs::Owner,
                    of: Of::Code(code),
                    does,
                });
            }
            (word, request.operation(), Of::Code(code), does)
        }
        _ => return None,
    };
    Some(Asked {
        word,
        needs: Needs::May(needs),
        of,
        does,
    })
}

/// The two lines, or `None`: exactly two, each ended, nothing but printable ASCII in them.
fn parse(text: &[u8]) -> Option<(Shown<'_>, &str)> {
    if text.len() > CALL_MAX {
        return None;
    }
    let t = std::str::from_utf8(text).ok()?;
    let (first, line) = t.strip_suffix('\n')?.split_once('\n')?;
    if line.is_empty() || [first, line].iter().any(|l| !gate::printable(l)) {
        return None;
    }
    let [serial, key, ca, end, customer, role] = first.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let cert_end: u64 = end.parse().ok()?;
    (cert_end.to_string() == end).then_some((
        Shown {
            serial,
            key,
            ca,
            cert_end,
            customer,
            role,
        },
        line,
    ))
}

/// The site a line names, as the host's code, when it is in the customer's table, its record
/// names the customer's tenant, and the member reaches it.
fn site_of(at: &At, who: &Who, of: Of) -> Result<Option<String>, &'static str> {
    if of == Of::Plan {
        return Ok(None);
    }
    if of == Of::All {
        return match who.scope {
            Scope::Tenant => Ok(None),
            Scope::Sites(_) => Err("site_out_of_reach"),
        };
    }
    let (mine, _) =
        gate::own_table(at.tables, &who.computer.customer, at.rule).ok_or("table_unread")?;
    let row = mine
        .iter()
        .find(|c| match of {
            Of::Code(x) => c.code == x,
            Of::Domain(x) => c.domain == x,
            Of::All | Of::Plan => false,
        })
        .ok_or("site_not_theirs")?;
    record_is(at, row, &who.tenant)?;
    if !who.reaches(&row.site) {
        return Err("site_out_of_reach");
    }
    Ok(Some(row.site.clone()))
}

/// The record of a table's row names `tenant`. An own domain waiting for its DNS has its opening
/// record only; every other row must have the full one.
pub fn record_is(at: &At, row: &gate::Ct, tenant: &str) -> Result<(), &'static str> {
    let dir = if row.mark == gate::Mark::Live {
        at.records
    } else {
        at.creating
    };
    let path = dir.join(format!("{}.json", row.site));
    let rec: serde_json::Value = (at.cards.read_policy)(&path, at.cards.owner_uid, RECORD_MAX)
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("record_unread")?;
    if record_tenant(&rec) == Some(tenant) {
        Ok(())
    } else {
        Err("record_of_another")
    }
}

/// What was looked at, for root's line: only words and codes that passed their own check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    serial: Option<String>,
    customer: Option<String>,
    computer: Option<String>,
    site: Option<String>,
    word: Option<&'static str>,
}

impl Note {
    pub fn line(&self, result: &str) -> String {
        let d = |s: &Option<String>| s.clone().unwrap_or_else(|| "-".to_owned());
        format!(
            "card-call serial={} customer={} computer={} site={} action={} result={result}",
            d(&self.serial),
            d(&self.customer),
            d(&self.computer),
            d(&self.site),
            self.word.unwrap_or("-"),
        )
    }
}

/// Every look, in order; changes nothing. `Err` is a word for root's line only.
pub fn look<'t>(
    at: &At,
    caller: Option<u32>,
    text: &'t [u8],
    now: u64,
    note: &mut Note,
) -> Result<(Who, Does<'t>), &'static str> {
    if caller != Some(at.gate_uid) {
        return Err("other_caller");
    }
    let (shown, line) = parse(text).ok_or("bad_call")?;
    note.serial = hex_code(shown.serial).then(|| shown.serial.to_owned());
    note.customer = name_ok(shown.customer).then(|| shown.customer.to_owned());
    let asked = asked(line);
    note.word = asked.map(|a| a.word);
    let who = cards::who(&at.cards, &shown, now)?;
    note.computer = Some(who.computer.id.clone());
    let asked = asked.ok_or("not_offered")?;
    let may = match asked.needs {
        Needs::Owner => who.is_owner(),
        Needs::May(op) => who.may(op),
    };
    if !may {
        return Err("role_forbidden");
    }
    note.site = site_of(at, &who, asked.of)?;
    Ok((who, asked.does))
}

/// The card behind a plan the worker is about to carry out: the plan names its customer, its
/// serial and the site (`None`: a new one) and no more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub customer: String,
    pub serial: String,
    /// The table's public code.
    pub code: Option<String>,
    /// The plan carries the owner's signature (a stage push does not).
    pub signed: bool,
    /// The member a plan names as the one who signs: the computer's own, or it is refused.
    pub member: Option<String>,
}

/// The word a plan ends with when its card may not any more; why is in root's own log.
pub const CARD_STOPPED: &str = "card_stopped";

/// Whether the card behind a plan may still do it (§3.3): asked when the worker starts and again
/// once it holds its lock, since the card may have been stopped while it waited.
pub fn planned(at: &At, p: &Planned, now: u64) -> Result<(), &'static str> {
    let who = cards::who_planned(&at.cards, &p.serial, &p.customer, now)?;
    if !who.is_owner() {
        return Err("role_forbidden");
    }
    if p.member.as_ref().is_some_and(|m| *m != who.computer.member) {
        return Err("other_member");
    }
    // the key root checks the signature with is the one this computer was registered with
    if p.signed {
        let path = at.cards.etc.join("owners").join(&p.customer);
        let key = (at.cards.read_policy)(&path, at.cards.owner_uid, OWNER_FILE_MAX)
            .and_then(|t| aib_cloud_host::site_operation_proof::owner_hash(&t, &p.serial))
            .ok_or("owner_unread")?;
        if key != who.computer.owner {
            return Err("other_owner_key");
        }
    }
    let of = p.code.as_deref().map_or(Of::All, Of::Code);
    site_of(at, &who, of).map(|_| ())
}

/// [`planned`] on this host, with root's line for a refusal.
pub fn planned_here(p: &Planned) -> Result<(), &'static str> {
    // the caller is the worker, already root: the gate's account is not asked here
    planned(&host(u32::MAX), p, crate::probe::unix_now()).map_err(|why| {
        let note = Note {
            serial: hex_code(&p.serial).then(|| p.serial.clone()),
            customer: name_ok(&p.customer).then(|| p.customer.clone()),
            word: Some("site-op-run"),
            ..Note::default()
        };
        let _ = journal(&note.line(why));
        CARD_STOPPED
    })
}

/// What this program answers on a card beyond its first version, for a page that meets hosts of
/// several: a word is here only once its line is answered.
const OFFERS: &str = "status logs since-push cache-flush code-list code-get login-admins info";

/// `card`'s four lines: until when the computer comes in (the sooner of its own end and this
/// certificate's), as what, which computer it is, and [`OFFERS`].
fn card_lines(who: &Who) -> String {
    format!(
        "end {}\nrole {}\ncomputer {}\noffers {OFFERS}\n",
        who.computer.end.min(who.card.cert_end),
        who.computer.role,
        who.computer.id
    )
}

/// The sites the member reaches, by the table's codes. `None` when the table or a record of one
/// of them could not be read: a list that leaves a site out would hide it from its owner.
fn sites(at: &At, who: &Who) -> Option<String> {
    let (mine, _) = gate::own_table(at.tables, &who.computer.customer, at.rule)?;
    let mut list = Vec::new();
    for row in mine.iter().filter(|r| who.reaches(&r.site)) {
        match record_is(at, row, &who.tenant) {
            Ok(()) => {
                list.push(serde_json::json!({ "code": row.code, "domain": row.domain }));
            }
            Err("record_of_another") => {}
            Err(_) => return None,
        }
    }
    Some(serde_json::json!({ "sites": list }).to_string() + "\n")
}

/// The site's ssh keys that were not revoked nor stopped: fingerprint, member, end.
fn ssh_keys(at: &At, stopped: &Stopped, who: &Who, site: &str, code: &str) -> Option<String> {
    let path = at.cards.rosters.join(format!("{}.json", who.tenant));
    let text = (at.cards.read_policy)(&path, at.cards.owner_uid, cards::ROSTER_MAX)?;
    let read = roster::parse(&text, &[]).ok()?;
    let mut keys = Vec::new();
    for m in &read.members {
        for k in &m.keys {
            if k.usage != KeyUse::Ssh || k.revoked || !k.sites.iter().any(|s| s == site) {
                continue;
            }
            let body = k.public_key.split(' ').nth(1)?;
            let fp = gate::fingerprint(&gate::b64_decode(body)?);
            if stopped.ssh_key(&who.tenant, &fp) || stopped.member(&who.tenant, &m.identity_id) {
                continue;
            }
            keys.push(serde_json::json!({
                "fingerprint": fp, "member": m.identity_id, "until": k.expires
            }));
        }
    }
    Some(serde_json::json!({ "site": code, "keys": keys }).to_string() + "\n")
}

/// Root's own journal line.
fn journal(line: &str) -> bool {
    gate::journal_as("ez2-card-call", line)
}

/// `card-call`: no arguments, only through `sudo` from the gate's account.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    use std::io::Read;
    if !args.is_empty() {
        return Err("card-call takes no arguments".to_owned());
    }
    let mut text = Vec::new();
    std::io::stdin()
        .take(CALL_MAX as u64 + 1)
        .read_to_end(&mut text)
        .map_err(|e| e.to_string())?;
    let caller = std::env::var("SUDO_UID").ok().and_then(|u| u.parse().ok());
    let at = host(crate::site_operation_worker::store_uid()?);
    let mut note = Note::default();
    let found = look(&at, caller, &text, crate::probe::unix_now(), &mut note);
    let wrote = journal(&note.line(found.as_ref().err().copied().unwrap_or("ok")));
    let (who, does) = match found {
        Ok(f) if wrote => f,
        _ => {
            println!("{}", gate::REFUSED);
            return Ok(2);
        }
    };
    // what cannot be read is found out before the first word is said
    let site = note.site.as_deref();
    let said = match does {
        Does::Gate => Some(String::new()),
        Does::Card => Some(card_lines(&who)),
        Does::Member => Some(format!("member {}\n", who.computer.member)),
        Does::Sites => sites(&at, &who),
        Does::SshKeys(code) => stoplist::read(&at.cards.stopped)
            .ok()
            .and_then(|s| ssh_keys(&at, &s, &who, site?, code)),
        // a site of theirs, as the host knows it: `look` found it
        Does::Site(..) | Does::Code(..) if site.is_none() => {
            println!("{}", gate::REFUSED);
            return Ok(2);
        }
        Does::Site(code, ask) => return Ok(of_site(&who, site.unwrap_or(""), code, ask)),
        Does::Code(code, ask) => {
            let now = crate::probe::unix_now();
            let (text, rc) = site_code::run(site.unwrap_or(""), code, ask, now);
            print!("{CALL_OK}\n{text}");
            return Ok(rc);
        }
        Does::SshConnect(code) => sshpeopleread::connect(&at, &who, code),
        Does::SshUsers => sshpeopleread::users(&at, &who, crate::probe::unix_now()),
        Does::SshLog => crate::sshpeoplelog::shown(at.ssh.log, &who.tenant),
    };
    println!("{CALL_OK}");
    let Some(said) = said else {
        eprintln!("unavailable");
        return Ok(3);
    };
    print!("{said}");
    Ok(0)
}

/// What is asked of one site, done and said.
fn of_site(who: &Who, site: &str, code: &str, ask: Ask) -> u8 {
    println!("{CALL_OK}");
    if let Some((text, rc)) = cardentry::run(site, code, ask, crate::probe::unix_now()) {
        print!("{text}");
        return rc;
    }
    // the card's role was asked above; the member's are asked again there. The site was found
    // in the table and its record names the tenant (site_of), the member reaches it: only its own
    // record is read (DESIGN-site-seat-read-by-card r3 §10.1)
    crate::customercmd::status_of_one(&who.tenant, site, crate::sitecreatecmd::RECORDS, &who.roles)
}

/// The host's own places.
pub fn host(gate_uid: u32) -> At<'static> {
    let read_policy = aib_cloud_host::site_operation_proof::read_host_policy;
    At {
        cards: cards::Place {
            etc: Path::new("/etc/ez2"),
            rosters: Path::new(crate::cfdns::ROSTERS),
            stopped: stoplist::Place {
                dir: Path::new(stoplist::DIR),
                owner_uid: 0,
                read_policy,
                wait: &|| {},
            },
            owner_uid: 0,
            read_policy,
        },
        tables: Path::new(crate::site_operation_worker::TABLES),
        rule: TableRule::host(0),
        records: Path::new(crate::sitecreatecmd::RECORDS),
        creating: Path::new(crate::sitecreatecmd::CREATING),
        ssh: sshpeopleread::host(),
        gate_uid,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use crate::cards::{Card, Computer};
    use crate::stoplist::tests::{empty, place as list_at, plain, Scratch, FP_A, FP_B};
    use crate::stoplist::Kind;
    use serde_json::json;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    pub(crate) const SERIAL: &str = "0123456789abcdef";
    pub(crate) const NOW: u64 = 1_800_000_000;
    const GATE: u32 = 991;

    /// An owner key's point as a sheet gives it.
    pub(crate) fn owner_point(seed: u8) -> String {
        use base64::Engine as _;
        let k = p256::ecdsa::SigningKey::from_bytes((&[seed; 32]).into()).unwrap();
        let p = k.verifying_key().to_encoded_point(false);
        base64::engine::general_purpose::STANDARD.encode(p.as_bytes())
    }

    /// A host with one owner's card, two sites of theirs and one of another customer's.
    pub(crate) struct Host(pub(crate) Scratch);

    impl Host {
        pub(crate) fn new() -> Host {
            let h = Host(Scratch::new("cardcall"));
            for d in [
                "ez2",
                "ez2/cards",
                "ez2/computers",
                "ez2/site-tenants",
                "ez2/customers",
                "ez2/owners",
                "rosters",
                "stopped",
                "sites",
                "creating",
            ] {
                let p = h.0 .0.join(d);
                fs::create_dir(&p).unwrap();
                fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            }
            empty(&h.0 .0.join("stopped"));
            h.card("owner");
            h.write("ez2/site-tenants/acmetrade", "t-aaa\n");
            h.member(json!(["owner"]), json!("tenant"));
            h.write(
                "ez2/customers/acmetrade.list",
                "ct abcd2345 101 s-abcd23 one.example.com\nct qrst6723 137 s-qrst67 two.example.com waiting\n",
            );
            h.write(
                "ez2/customers/other.list",
                "ct zzzz7777 102 s-zzzz77 three.example.com\n",
            );
            h.record("sites/s-abcd23.json", "t-aaa");
            h.record("creating/s-qrst67.json", "t-aaa");
            h.record("sites/s-zzzz77.json", "t-bbb");
            h
        }

        pub(crate) fn write(&self, name: &str, text: &str) {
            let p = self.0 .0.join(name);
            fs::write(&p, text).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        }

        pub(crate) fn record(&self, name: &str, tenant: &str) {
            self.write(name, &json!({ "tenant_id": tenant }).to_string());
        }

        pub(crate) fn card(&self, role: &str) {
            let c = Card {
                serial: SERIAL.into(),
                computer: "c-00000000000000aa".into(),
                key: FP_A.into(),
                ca: FP_B.into(),
                cert_end: NOW + 1000,
            };
            let m = Computer {
                id: c.computer.clone(),
                customer: "acmetrade".into(),
                member: "m-01".into(),
                role: role.into(),
                owner: format!("sha256:{}", "a".repeat(64)),
                end: NOW + 500,
            };
            self.write(&format!("ez2/cards/{SERIAL}"), &c.text());
            self.write(&format!("ez2/computers/{}", m.id), &m.text());
        }

        /// An owner key for the card, and the computer registered with it.
        pub(crate) fn owner_key(&self, seed: u8) {
            use aib_cloud_host::site_operation_proof as proof;
            let row = proof::owner_row(SERIAL, &owner_point(seed)).unwrap();
            let hash = proof::owner_hash(&row, SERIAL).unwrap();
            self.write("ez2/owners/acmetrade", &row);
            let name = "ez2/computers/c-00000000000000aa";
            let text = fs::read_to_string(self.0 .0.join(name)).unwrap();
            self.write(
                name,
                &text.replace(&format!("sha256:{}", "a".repeat(64)), &hash),
            );
        }

        pub(crate) fn member(&self, roles: serde_json::Value, scope: serde_json::Value) {
            let r = json!({"tenant_id": "t-aaa", "members": [
                {"identity_id": "m-01", "roles": roles, "scope": scope, "keys": []}]});
            self.write("rosters/t-aaa.json", &r.to_string());
        }

        pub(crate) fn with<T>(&self, f: impl FnOnce(&At) -> T) -> T {
            let b = &self.0 .0;
            let (etc, rosters, list) = (b.join("ez2"), b.join("rosters"), b.join("stopped"));
            let (tables, records, creating) =
                (etc.join("customers"), b.join("sites"), b.join("creating"));
            let (log, jump, hostkey) = (b.join("log"), b.join("ssh-jump"), b.join("host.pub"));
            f(&At {
                cards: cards::Place {
                    etc: &etc,
                    rosters: &rosters,
                    stopped: list_at(&list),
                    owner_uid: 0,
                    read_policy: plain,
                },
                tables: &tables,
                rule: TableRule::host(fs::metadata(b).unwrap().uid()),
                records: &records,
                creating: &creating,
                ssh: sshpeopleread::Place {
                    log: &log,
                    jump: &jump,
                    hostkey: &hostkey,
                },
                gate_uid: GATE,
            })
        }

        /// What root's line says of one line of the customer's.
        fn ask(&self, role: &str, line: &str) -> String {
            let text = format!(
                "{SERIAL} {FP_A} {FP_B} {} acmetrade {role}\n{line}\n",
                NOW + 1000
            );
            self.raw(Some(GATE), text.as_bytes())
        }

        fn raw(&self, caller: Option<u32>, text: &[u8]) -> String {
            let mut n = Note::default();
            let r = self.with(|at| look(at, caller, text, NOW, &mut n).map(|_| ()));
            n.line(r.err().unwrap_or("ok"))
        }
    }

    fn result(line: &str) -> &str {
        line.rsplit_once("result=").unwrap().1
    }

    const ALL: [&str; 34] = [
        "ssh-connect abcd2345",
        "ssh-users",
        "ssh-log",
        "status",
        "disk",
        "sites",
        "usage",
        "backup",
        "plan",
        "card",
        "site one.example.com",
        "ct-status abcd2345",
        "site-ops-targets",
        "site-ops-zones",
        "site-dns-check new.example.com",
        "site-op-status 20261210T000000Z-00000000",
        "site-push-list abcd2345",
        "site-push-put abcd2345 00 1",
        "site-code-list abcd2345",
        "site-code-get abcd2345 plugin foo",
        "site-plan create new.example.com",
        "site-plan archive abcd2345",
        "site-plan golive qrst6723",
        "site-plan push abcd2345 plugin a 00",
        "site-plan push-undo abcd2345 00",
        "site-plan ssh-key-add abcd2345 x ssh-ed25519 y",
        "site-plan ssh-key-remove abcd2345 SHA256:x",
        "site-plan login-link abcd2345 00 ops",
        "site-apply {\"plan_id\": \"a b\"}",
        "stage-push-apply {}",
        "entry sites",
        "entry site abcd2345 cache flush",
        "entry site abcd2345 ssh-key list",
        "entry site abcd2345 login-admins",
    ];

    #[test]
    fn an_owner_may_ask_what_is_on_the_list() {
        let h = Host::new();
        for line in ALL {
            assert_eq!(result(&h.ask("owner", line)), "ok", "reason: {line}");
        }
        assert_eq!(
            h.ask("owner", "entry site abcd2345 logs nginx"),
            format!("card-call serial={SERIAL} customer=acmetrade computer=c-00000000000000aa site=s-abcd23 action=entry-logs result=ok")
        );
    }

    /// What the entry key could do and a card may not, and anything unknown.
    #[test]
    fn what_is_not_on_the_list_is_refused() {
        let h = Host::new();
        for line in [
            "entry site abcd2345 login-link",
            "entry site abcd2345 login-admins all",
            // the old login link of three words, and one word more
            "site-plan login-link abcd2345 00",
            "site-plan login-link abcd2345 00 ops more",
            "entry site abcd2345 restart",
            "entry site abcd2345 php-reload",
            "entry site abcd2345 backup",
            "entry site create new.example.com",
            "entry site abcd2345 domain add new.example.com",
            "entry usage",
            "entry sites ",
            "entry site abcd2345",
            "entry status",
            "entry ",
            "entry site abcd2345 ssh-key list all",
            "login-link",
            "status ",
            "site-plan",
            "site-plan ssh-key-add abcd2345",
            "site-push-put abcd2345",
            "site-code-list",
            "site-code-get abcd2345 plugin",
            "site-code-get abcd2345 mu-plugin foo",
            "site-code-get abcd2345 plugin ../themes",
            "site-code-get abcd2345 plugin -foo",
            "site-code-get abcd2345 plugin foo bar",
            "sh",
        ] {
            assert_eq!(
                result(&h.ask("owner", line)),
                "not_offered",
                "reason: {line:?}"
            );
        }
    }

    /// Another customer's site, one that does not exist, and a row whose record is another's.
    #[test]
    fn only_the_customers_own_sites() {
        let h = Host::new();
        for line in [
            "ct-status zzzz7777",
            "ssh-connect zzzz7777",
            "ct-status aaaa2222",
            "site three.example.com",
            "site-push-put zzzz7777 00 1",
            "site-code-list zzzz7777",
            "site-code-get zzzz7777 plugin foo",
            "site-plan archive zzzz7777",
            "entry site zzzz7777 status",
            // the host's own code of a site of theirs is not a name here
            "entry site s-abcd23 status",
            "entry site s-abcd23 ssh-key list",
        ] {
            assert_eq!(
                result(&h.ask("owner", line)),
                "site_not_theirs",
                "reason: {line}"
            );
        }
        h.record("sites/s-abcd23.json", "t-bbb");
        assert_eq!(
            result(&h.ask("owner", "ct-status abcd2345")),
            "record_of_another"
        );
        fs::remove_file(h.0 .0.join("sites/s-abcd23.json")).unwrap();
        // an opening record does not stand in for a live site's
        h.record("creating/s-abcd23.json", "t-aaa");
        assert_eq!(
            result(&h.ask("owner", "ct-status abcd2345")),
            "record_unread"
        );
    }

    /// A member of some sites: those only, and nothing that tells of all of them.
    #[test]
    fn a_member_of_some_sites_reaches_those_only() {
        let h = Host::new();
        h.member(json!(["owner"]), json!(["s-abcd23"]));
        for (line, word) in [
            ("ct-status abcd2345", "ok"),
            ("entry sites", "ok"),
            ("ct-status qrst6723", "site_out_of_reach"),
            ("entry site qrst6723 status", "site_out_of_reach"),
            ("sites", "site_out_of_reach"),
            ("ssh-connect abcd2345", "ok"),
            ("ssh-connect qrst6723", "site_out_of_reach"),
            ("ssh-users", "site_out_of_reach"),
            ("ssh-log", "site_out_of_reach"),
            ("site-plan create new.example.com", "site_out_of_reach"),
            ("site-plan ssh-key-remove abcd2345 x", "ok"),
            (
                "site-plan ssh-user-add abcd2345 u n t k b",
                "site_out_of_reach",
            ),
            (
                "site-plan ssh-user-extend abcd2345 u n f t",
                "site_out_of_reach",
            ),
            (
                "site-plan ssh-user-stop abcd2345 u n f",
                "site_out_of_reach",
            ),
            (
                "site-plan ssh-user-vouch abcd2345 u n f",
                "site_out_of_reach",
            ),
            ("site-plan computer-stop c m t lost", "site_out_of_reach"),
        ] {
            assert_eq!(result(&h.ask("owner", line)), word, "reason: {line}");
        }
    }

    /// An owner's card of a member who is a viewer now, and a viewer's card of an owner.
    #[test]
    fn the_smaller_of_both_roles_holds() {
        let h = Host::new();
        let both = |h: &Host, role: &str| {
            for (line, word) in [
                ("status", "ok"),
                ("site-dns-check new.example.com", "ok"),
                ("entry site abcd2345 status", "ok"),
                ("entry site abcd2345 logs nginx", "role_forbidden"),
                ("entry site abcd2345 cache flush", "role_forbidden"),
                ("entry site abcd2345 ssh-key list", "role_forbidden"),
                ("entry site abcd2345 login-admins", "role_forbidden"),
                ("site-push-put abcd2345 00 1", "role_forbidden"),
                ("site-code-list abcd2345", "role_forbidden"),
                ("site-code-get abcd2345 plugin foo", "role_forbidden"),
                ("stage-push-apply {}", "role_forbidden"),
                ("site-ops-targets", "role_forbidden"),
                ("ssh-connect abcd2345", "role_forbidden"),
                ("ssh-users", "role_forbidden"),
                ("ssh-log", "role_forbidden"),
                ("site-plan ssh-user-stop abcd2345 u n f", "role_forbidden"),
                ("site-plan computer-stop c m t lost", "role_forbidden"),
            ] {
                assert_eq!(result(&h.ask(role, line)), word, "reason: {role} {line}");
            }
        };
        h.member(json!(["viewer"]), json!("tenant"));
        both(&h, "owner");
        h.member(json!(["owner"]), json!("tenant"));
        h.card("viewer");
        both(&h, "viewer");
    }

    /// The login card's list of administrators is for the card's owner, as the login link is:
    /// an admin's card that may clear the cache may not list them (SPEC-site-login-card r8).
    #[test]
    fn only_an_owner_lists_the_administrators() {
        let h = Host::new();
        assert_eq!(
            h.ask("owner", "entry site abcd2345 login-admins"),
            format!("card-call serial={SERIAL} customer=acmetrade computer=c-00000000000000aa site=s-abcd23 action=entry-login-admins result=ok")
        );
        h.member(json!(["admin"]), json!("tenant"));
        h.card("admin");
        for (line, word) in [
            ("entry site abcd2345 cache flush", "ok"),
            ("entry site abcd2345 login-admins", "role_forbidden"),
            ("site-plan login-link abcd2345 00 ops", "role_forbidden"),
        ] {
            assert_eq!(result(&h.ask("admin", line)), word, "reason: admin {line}");
        }
        // another customer's site
        h.member(json!(["owner"]), json!("tenant"));
        h.card("owner");
        assert_eq!(
            result(&h.ask("owner", "entry site zzzz7777 login-admins")),
            "site_not_theirs"
        );
    }

    /// The card is asked before the line: a stopped one learns nothing of what is offered.
    #[test]
    fn a_stopped_card_is_refused_for_every_line() {
        let h = Host::new();
        h.with(|at| {
            stoplist::add(
                &at.cards.stopped,
                NOW,
                &[(Kind::Serial, SERIAL.into())],
                "ref-1",
            )
        })
        .unwrap();
        for line in ALL.into_iter().chain(["sh"]) {
            assert_eq!(
                result(&h.ask("owner", line)),
                "serial_stopped",
                "reason: {line}"
            );
        }
    }

    #[test]
    fn exactly_two_lines_from_the_gates_account() {
        let h = Host::new();
        let first = format!("{SERIAL} {FP_A} {FP_B} {} acmetrade owner", NOW + 1000);
        let good = format!("{first}\nstatus\n");
        assert_eq!(result(&h.raw(Some(GATE), good.as_bytes())), "ok");
        for caller in [None, Some(0), Some(GATE + 1)] {
            assert_eq!(
                result(&h.raw(caller, good.as_bytes())),
                "other_caller",
                "reason: {caller:?}"
            );
        }
        for bad in [
            String::new(),
            format!("{first}\n"),
            format!("{first}\n\n"),
            format!("{first}\nstatus"),
            format!("{first}\nstatus\ndisk\n"),
            format!("{first}\nstatus\n\n"),
            format!("{first}\nstatus\r\n"),
            format!("{first}\nstatus\0\n"),
            format!("{first} more\nstatus\n"),
            format!("{first}\nsite-apply {}\n", "a".repeat(CALL_MAX)),
            good.replacen(&(NOW + 1000).to_string(), &format!("+{}", NOW + 1000), 1),
        ] {
            assert_eq!(
                result(&h.raw(Some(GATE), bad.as_bytes())),
                "bad_call",
                "reason: {:?}",
                bad.get(..bad.len().min(200))
            );
        }
    }

    /// What the gate writes is what root reads.
    #[test]
    fn the_gates_words_are_read_back() {
        let cert = gate::Cert {
            key_id: format!("ez2s-{SERIAL}-a"),
            serial: 7,
            key_fp: FP_A.into(),
            ca_fp: FP_B.into(),
            valid_after: 0,
            valid_before: NOW + 1000,
            principals: Vec::new(),
            ca_line: String::new(),
        };
        let t =
            gate::call_text("acmetrade", "owner", &cert, SERIAL, "site-apply {\"a\": 1}").unwrap();
        let (s, line) = parse(t.as_bytes()).unwrap();
        assert_eq!(
            (s.serial, s.key, s.ca, s.cert_end, s.customer, s.role, line),
            (
                SERIAL,
                FP_A,
                FP_B,
                NOW + 1000,
                "acmetrade",
                "owner",
                "site-apply {\"a\": 1}"
            )
        );
        for bad in ["", "status\ndisk", "status\r", "狀態"] {
            assert_eq!(
                gate::call_text("acmetrade", "owner", &cert, SERIAL, bad),
                None,
                "reason: {bad:?}"
            );
        }
    }

    /// §3.3: what the worker asks with a plan in hand: every look of the gate's line but the
    /// certificate's, and the owner's key for a signed one.
    #[test]
    fn a_plan_is_looked_at_as_a_line_is() {
        let h = Host::new();
        let ask = |h: &Host, code: Option<&str>, signed: bool| {
            let p = Planned {
                customer: "acmetrade".into(),
                serial: SERIAL.into(),
                code: code.map(str::to_owned),
                signed,
                member: None,
            };
            h.with(|at| planned(at, &p, NOW))
        };
        // a stage push has no signature: the owner file is not asked for
        assert_eq!(ask(&h, Some("abcd2345"), false), Ok(()));
        assert_eq!(ask(&h, Some("abcd2345"), true), Err("owner_unread"));
        h.owner_key(1);
        h.card("owner");
        assert_eq!(ask(&h, Some("abcd2345"), true), Err("other_owner_key"));
        h.owner_key(1);
        assert_eq!(ask(&h, Some("abcd2345"), true), Ok(()));
        assert_eq!(ask(&h, None, true), Ok(()));
        assert_eq!(ask(&h, Some("zzzz7777"), true), Err("site_not_theirs"));
        // a plan that names who signs: the computer's own member
        for (member, want) in [("m-01", Ok(())), ("m-02", Err("other_member"))] {
            let p = Planned {
                customer: "acmetrade".into(),
                serial: SERIAL.into(),
                code: Some("abcd2345".into()),
                signed: true,
                member: Some(member.into()),
            };
            assert_eq!(h.with(|at| planned(at, &p, NOW)), want, "reason: {member}");
        }
        h.member(json!(["owner"]), json!(["s-abcd23"]));
        assert_eq!(ask(&h, Some("abcd2345"), true), Ok(()));
        assert_eq!(ask(&h, Some("qrst6723"), true), Err("site_out_of_reach"));
        assert_eq!(ask(&h, None, true), Err("site_out_of_reach"));
        h.member(json!(["admin"]), json!("tenant"));
        assert_eq!(ask(&h, Some("abcd2345"), false), Err("role_forbidden"));
        h.member(json!(["owner"]), json!("tenant"));
        h.with(|at| {
            let key = [(Kind::Key, FP_A.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &key, "ref-1")
        })
        .unwrap();
        assert_eq!(ask(&h, Some("abcd2345"), false), Err("key_stopped"));
    }

    /// The table's codes only, of the sites the member reaches and whose record is theirs.
    #[test]
    fn the_list_of_sites_names_the_tables_codes() {
        let h = Host::new();
        let list = |h: &Host| {
            let text = format!(
                "{SERIAL} {FP_A} {FP_B} {} acmetrade owner\nentry sites\n",
                NOW + 1000
            );
            h.with(|at| {
                let (who, does) =
                    look(at, Some(GATE), text.as_bytes(), NOW, &mut Note::default()).unwrap();
                assert_eq!(does, Does::Sites);
                sites(at, &who)
            })
        };
        let one = r#"{"code":"abcd2345","domain":"one.example.com"}"#;
        let two = r#"{"code":"qrst6723","domain":"two.example.com"}"#;
        assert_eq!(list(&h).unwrap(), format!("{{\"sites\":[{one},{two}]}}\n"));
        h.member(json!(["owner"]), json!(["s-abcd23"]));
        assert_eq!(list(&h).unwrap(), format!("{{\"sites\":[{one}]}}\n"));
        h.member(json!(["owner"]), json!("tenant"));
        h.record("sites/s-abcd23.json", "t-bbb");
        assert_eq!(list(&h).unwrap(), format!("{{\"sites\":[{two}]}}\n"));
        fs::remove_file(h.0 .0.join("sites/s-abcd23.json")).unwrap();
        assert_eq!(list(&h), None);
    }

    #[test]
    fn card_says_the_sooner_end() {
        let h = Host::new();
        let text = format!(
            "{SERIAL} {FP_A} {FP_B} {} acmetrade owner\ncard\n",
            NOW + 1000
        );
        let (mut who, does) = h
            .with(|at| look(at, Some(GATE), text.as_bytes(), NOW, &mut Note::default()))
            .unwrap();
        assert_eq!(does, Does::Card);
        let says = |end| {
            format!("end {end}\nrole owner\ncomputer c-00000000000000aa\noffers status logs since-push cache-flush code-list code-get login-admins info\n")
        };
        assert_eq!(card_lines(&who), says(NOW + 500));
        who.computer.end = NOW + 5000;
        assert_eq!(card_lines(&who), says(NOW + 1000));
    }

    /// 5b560 12-12: the five lines one click of aibd's login card sends (aibd's `site_login` test
    /// makes the same file with the code the card runs) are each read here as what they ask.
    #[test]
    fn every_line_of_the_login_card_reads_as_what_it_asks() {
        let text = include_str!("../fixtures/site-ops/login-asks.txt");
        let got: Vec<_> = text
            .lines()
            .map(|l| asked(l).map(|a| (a.word, a.needs == Needs::Owner, a.of, a.does)))
            .collect();
        let site = Of::Code("abcd2345");
        let want = [
            ("sites", false, Of::All, Does::Gate),
            (
                "entry-login-admins",
                true,
                site,
                Does::Site("abcd2345", Ask::LoginAdmins),
            ),
            ("site-plan", true, site, Does::Member),
            ("site-apply", true, Of::Plan, Does::Gate),
            ("site-op-status", true, Of::Plan, Does::Gate),
        ];
        assert_eq!(
            got,
            want.map(Some).to_vec(),
            "reason: login_card_line_not_read"
        );
    }

    /// DESIGN-site-seat-read-by-card r5 §12.1: every line aibd can write (aib_cloud::entryline::line,
    /// the one function it writes with) is read here as what it asks, word for word.
    #[test]
    fn every_line_aibd_writes_reads_as_what_it_asks() {
        use aib_cloud::entryline::{line, Code8, EntryAsk, PushId, Span};
        use aib_cloud::svc::LogSource;
        use cardentry::{Since, Source};
        const ID: &str = "0123456789abcdef0123456789abcdef";
        let code = Code8::new("xean46jw").unwrap();
        let read = |ask: &EntryAsk| -> Option<Does<'static>> {
            let text: &'static str = Box::leak(line(&code, ask)?.into_boxed_str());
            let a = asked(text)?;
            assert_eq!(a.of, Of::Code("xean46jw"), "{text}");
            Some(a.does)
        };
        let site = |ask| Some(Does::Site("xean46jw", ask));
        assert_eq!(read(&EntryAsk::Status), site(Ask::Status));
        assert_eq!(
            read(&EntryAsk::CacheFlush),
            site(Ask::CacheFlush),
            "reason: cache_line_not_read"
        );
        assert_eq!(
            read(&EntryAsk::LoginAdmins),
            site(Ask::LoginAdmins),
            "reason: admins_line_not_read"
        );
        assert_eq!(
            read(&EntryAsk::Info),
            site(Ask::Info),
            "reason: info_line_not_read"
        );
        let sources = [
            Source::Of(LogSource::Nginx),
            Source::Of(LogSource::Php),
            Source::Of(LogSource::Db),
            Source::Of(LogSource::Wp),
            Source::Web,
        ];
        for source in sources {
            let logs = EntryAsk::Logs {
                source,
                lines: 50,
                span: Span::Minutes(60),
            };
            let want = Ask::Logs {
                source,
                lines: 50,
                since: Since::Minutes(60),
            };
            assert_eq!(
                read(&logs),
                site(want),
                "reason: logs_line_not_read {source:?}"
            );
        }
        // the web server's file: its own word, its own source (afb95 r5 L1)
        let web = EntryAsk::Logs {
            source: Source::Web,
            lines: 2000,
            span: Span::SincePush(PushId::new(ID).unwrap()),
        };
        let want = Ask::Logs {
            source: Source::Web,
            lines: 2000,
            since: Since::Push(ID),
        };
        assert_eq!(read(&web), site(want));
        // the most aibd may ask is the most the host takes
        let most = EntryAsk::Logs {
            source: Source::Of(LogSource::Db),
            lines: aib_cloud::svc::LOG_LINES_MAX,
            span: Span::Minutes(aib_cloud::svc::LOG_MINUTES_MAX),
        };
        assert!(read(&most).is_some());
    }
}
