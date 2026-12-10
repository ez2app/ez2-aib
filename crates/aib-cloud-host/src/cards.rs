// SPDX-License-Identifier: Apache-2.0
//! Whose card this is, out of root's own files only (DESIGN-gate-roster r5 §2, §3).
//!
//! ```text
//! /etc/ez2/cards/<16 hex>            /etc/ez2/computers/<c-…>
//! ez2-card-v1                        ez2-computer-v1
//! computer c-<16 hex>                customer <the word in the principal>
//! key SHA256:<connection key>        member <the roster's identity_id>
//! ca SHA256:<signing key>            role owner
//! cert_end <unix seconds>            owner sha256:<the owner key's hash>
//!                                    end <unix seconds>
//! ```
//! A line more, a line less, another order or anything that is not what this program writes:
//! the file is not read, and the card does not come in. A card's file is never changed; a
//! computer's only ever gets a later `end`. The tenant is in neither: there is one place for it,
//! `/etc/ez2/site-tenants/<customer>`.
//!
//! [`who`] asks, in this order: the stopped list, the card, its computer, the member in the
//! roster. Its refusals are words for root's own log; the customer is told one and the same.
//! Linux host only; nothing here is for Windows.

use crate::gate::{fp_ok, hex_code, name_ok, ROLES};
use crate::stoplist::{self, computer_ok, Stopped};
use aib_cloud::customer::{Operation, Role};
use aib_cloud::roster::{self, Scope};
use aib_cloud::site::valid_code;
use std::path::Path;

/// The largest card or computer file read.
const FILE_MAX: usize = 1024;
/// The largest roster read.
pub const ROSTER_MAX: usize = 4 * 1024 * 1024;
/// The furthest a computer's `end` may be from the moment it is written.
pub const END_MAX_SECS: u64 = 90 * 86_400;

/// One certificate: which computer, which keys, until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub serial: String,
    pub computer: String,
    pub key: String,
    pub ca: String,
    pub cert_end: u64,
}

impl Card {
    pub fn text(&self) -> String {
        format!(
            "ez2-card-v1\ncomputer {}\nkey {}\nca {}\ncert_end {}\n",
            self.computer, self.key, self.ca, self.cert_end
        )
    }

    pub fn parse(serial: &str, text: &str) -> Option<Card> {
        let [computer, key, ca, cert_end] =
            fields(text, "ez2-card-v1", ["computer", "key", "ca", "cert_end"])?;
        let c = Card {
            serial: serial.to_owned(),
            computer: computer.to_owned(),
            key: key.to_owned(),
            ca: ca.to_owned(),
            cert_end: cert_end.parse().ok()?,
        };
        (hex_code(serial) && computer_ok(computer) && fp_ok(key) && fp_ok(ca) && c.text() == text)
            .then_some(c)
    }
}

/// One computer: whose, as what, until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    pub id: String,
    pub customer: String,
    pub member: String,
    pub role: String,
    /// `sha256:<64 hex>` of the owner key this computer signs with.
    pub owner: String,
    pub end: u64,
}

impl Computer {
    pub fn text(&self) -> String {
        format!(
            "ez2-computer-v1\ncustomer {}\nmember {}\nrole {}\nowner {}\nend {}\n",
            self.customer, self.member, self.role, self.owner, self.end
        )
    }

    pub fn parse(id: &str, text: &str) -> Option<Computer> {
        let [customer, member, role, owner, end] = fields(
            text,
            "ez2-computer-v1",
            ["customer", "member", "role", "owner", "end"],
        )?;
        let c = Computer {
            id: id.to_owned(),
            customer: customer.to_owned(),
            member: member.to_owned(),
            role: role.to_owned(),
            owner: owner.to_owned(),
            end: end.parse().ok()?,
        };
        (computer_ok(id)
            && name_ok(customer)
            && valid_code(member)
            && ROLES.contains(&role)
            && owner_ok(owner)
            && c.text() == text)
            .then_some(c)
    }
}

fn owner_ok(s: &str) -> bool {
    s.strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// The values of exactly these lines in exactly this order after `head`.
fn fields<'t, const N: usize>(text: &'t str, head: &str, names: [&str; N]) -> Option<[&'t str; N]> {
    let mut lines = text.strip_suffix('\n')?.split('\n');
    if lines.next()? != head {
        return None;
    }
    let mut out = [""; N];
    for (value, name) in out.iter_mut().zip(names) {
        *value = lines.next()?.strip_prefix(name)?.strip_prefix(' ')?;
    }
    lines.next().is_none().then_some(out)
}

/// Where root's files are.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    /// `/etc/ez2`: `cards/`, `computers/`, `site-tenants/`.
    pub etc: &'a Path,
    /// `/etc/ez2-cloud/rosters`
    pub rosters: &'a Path,
    pub stopped: stoplist::Place<'a>,
    pub owner_uid: u32,
    /// The host: [`aib_cloud_host::site_operation_proof::read_host_policy`].
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
}

impl Place<'_> {
    fn read(&self, folder: &str, name: &str, max: usize) -> Option<String> {
        (self.read_policy)(&self.etc.join(folder).join(name), self.owner_uid, max)
    }

    /// The card of a serial; `None` when there is none or it is not one.
    pub fn card(&self, serial: &str) -> Option<Card> {
        // the name is checked before it becomes part of a path
        hex_code(serial)
            .then(|| self.read("cards", serial, FILE_MAX))?
            .and_then(|t| Card::parse(serial, &t))
    }

    pub fn computer(&self, id: &str) -> Option<Computer> {
        computer_ok(id)
            .then(|| self.read("computers", id, FILE_MAX))?
            .and_then(|t| Computer::parse(id, &t))
    }

    /// The records' tenant of a customer.
    pub fn tenant(&self, customer: &str) -> Option<String> {
        name_ok(customer)
            .then(|| self.read("site-tenants", customer, 64))?
            .and_then(|t| t.strip_suffix('\n').map(str::to_owned))
            .filter(|t| valid_code(t))
    }
}

/// What the gate says of the certificate it was shown, and the principal it came in by.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    pub serial: &'a str,
    pub key: &'a str,
    pub ca: &'a str,
    pub cert_end: u64,
    pub customer: &'a str,
    pub role: &'a str,
}

/// Who is asking, as root's files say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub card: Card,
    pub computer: Computer,
    pub tenant: String,
    /// The member's roles and reach in the roster now.
    pub roles: Vec<Role>,
    pub scope: Scope,
}

impl Who {
    /// Both the card's role and the member's must allow it: roles are not one line from low to
    /// high, so there is no lower of the two to take.
    pub fn may(&self, op: Operation) -> bool {
        Role::parse(&self.computer.role).is_some_and(|r| r.may(op))
            && self.roles.iter().any(|r| r.may(op))
    }

    /// The card's role and the member's are both the owner's.
    pub fn is_owner(&self) -> bool {
        self.computer.role == "owner" && self.roles.contains(&Role::Owner)
    }

    /// Whether the member reaches `site` (which is the tenant's: the caller asks its record).
    pub fn reaches(&self, site: &str) -> bool {
        match &self.scope {
            Scope::Tenant => true,
            Scope::Sites(codes) => codes.iter().any(|c| c == site),
        }
    }
}

/// Steps 1 to 4 for a line that just came in through the gate.
pub fn who(at: &Place, shown: &Shown, now: u64) -> Result<Who, &'static str> {
    let stopped = stoplist::read(&at.stopped).map_err(stoplist::Bad::word)?;
    // what was shown first: a stopped key under a serial that was never given is stopped too
    if stopped.serial(shown.serial) {
        return Err("serial_stopped");
    }
    if stopped.key(shown.key) {
        return Err("key_stopped");
    }
    let card = at.card(shown.serial).ok_or("card_unknown")?;
    if card.key != shown.key {
        return Err("other_key");
    }
    if card.ca != shown.ca {
        return Err("other_ca");
    }
    if card.cert_end != shown.cert_end {
        return Err("other_cert_end");
    }
    let who = of_card(at, &stopped, card, shown.customer, now)?;
    if who.computer.role != shown.role {
        return Err("other_role");
    }
    Ok(who)
}

/// The same for a plan the worker is about to carry out: it names the customer and the serial
/// only, so the connection key comes out of the card's file.
pub fn who_planned(
    at: &Place,
    serial: &str,
    customer: &str,
    now: u64,
) -> Result<Who, &'static str> {
    let stopped = stoplist::read(&at.stopped).map_err(stoplist::Bad::word)?;
    if stopped.serial(serial) {
        return Err("serial_stopped");
    }
    let card = at.card(serial).ok_or("card_unknown")?;
    if stopped.key(&card.key) {
        return Err("key_stopped");
    }
    of_card(at, &stopped, card, customer, now)
}

fn of_card(
    at: &Place,
    stopped: &Stopped,
    card: Card,
    customer: &str,
    now: u64,
) -> Result<Who, &'static str> {
    if stopped.computer(&card.computer) {
        return Err("computer_stopped");
    }
    let computer = at.computer(&card.computer).ok_or("computer_unknown")?;
    if now >= card.cert_end {
        return Err("card_ended");
    }
    if now >= computer.end {
        return Err("computer_ended");
    }
    if computer.customer != customer {
        return Err("other_customer");
    }
    let tenant = at.tenant(customer).ok_or("tenant_unread")?;
    if stopped.member(&tenant, &computer.member) {
        return Err("member_stopped");
    }
    let (roles, scope) = member(at, &tenant, &computer.member)?;
    Ok(Who {
        card,
        computer,
        tenant,
        roles,
        scope,
    })
}

/// The member's roles and reach, when they are in the tenant's roster and were not removed.
pub fn member(at: &Place, tenant: &str, id: &str) -> Result<(Vec<Role>, Scope), &'static str> {
    let path = at.rosters.join(format!("{tenant}.json"));
    let text = (at.read_policy)(&path, at.owner_uid, ROSTER_MAX).ok_or("roster_unread")?;
    let read = roster::parse(&text, &[]).map_err(|_| "roster_unread")?;
    if read.tenant_id != tenant {
        return Err("roster_of_another");
    }
    // the parsed roster does not say who was removed; its members are in the file's order
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|_| "roster_unread")?;
    let (i, m) = read
        .members
        .into_iter()
        .enumerate()
        .find(|(_, m)| m.identity_id == id)
        .ok_or("member_unknown")?;
    let m_raw = raw
        .get("members")
        .and_then(|l| l.get(i))
        .filter(|r| r.get("identity_id").and_then(|v| v.as_str()) == Some(id))
        .ok_or("roster_unread")?;
    if m_raw.get("revoked").is_some_and(|r| !r.is_null()) {
        return Err("member_removed");
    }
    Ok((m.roles, m.scope))
}

/// Whether a computer's `end` may be written as `end`: after `now`, within [`END_MAX_SECS`],
/// not after its newest certificate, and never sooner than the one it has.
pub fn end_ok(
    end: u64,
    now: u64,
    newest_cert_end: u64,
    has: Option<u64>,
) -> Result<(), &'static str> {
    if end <= now {
        return Err("end_past");
    }
    if end > now.saturating_add(END_MAX_SECS) {
        return Err("end_too_far");
    }
    if end > newest_cert_end {
        return Err("end_after_card");
    }
    if has.is_some_and(|h| end < h) {
        return Err("end_sooner");
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use crate::stoplist::tests::{empty, place as list_at, plain, Scratch, FP_A, FP_B};
    use crate::stoplist::Kind;
    use serde_json::json;
    use std::fs;

    const SERIAL: &str = "0123456789abcdef";
    const NOW: u64 = 1_800_000_000;
    const CA: &str = "SHA256:aVdmP2YHfF2JNMoysBJ3o8D1uZGg0hklmWk8erberVc";

    fn card() -> Card {
        Card {
            serial: SERIAL.into(),
            computer: "c-00000000000000aa".into(),
            key: FP_A.into(),
            ca: CA.into(),
            cert_end: NOW + 1000,
        }
    }

    fn computer() -> Computer {
        Computer {
            id: "c-00000000000000aa".into(),
            customer: "acmetrade".into(),
            member: "m-01".into(),
            role: "owner".into(),
            owner: format!("sha256:{}", "a".repeat(64)),
            end: NOW + 500,
        }
    }

    fn shown() -> Shown<'static> {
        Shown {
            serial: SERIAL,
            key: FP_A,
            ca: CA,
            cert_end: NOW + 1000,
            customer: "acmetrade",
            role: "owner",
        }
    }

    /// A host with one card, its computer and a roster of two.
    struct Host(Scratch);

    impl Host {
        fn new() -> Host {
            let h = Host(Scratch::new("cards"));
            for d in ["cards", "computers", "site-tenants", "rosters", "stopped"] {
                fs::create_dir(h.0 .0.join(d)).unwrap();
            }
            empty(&h.0 .0.join("stopped"));
            h.put(&card(), &computer());
            h.write("site-tenants/acmetrade", "t-aaa\n");
            h.roster(json!(null));
            h
        }

        fn write(&self, name: &str, text: &str) {
            fs::write(self.0 .0.join(name), text).unwrap();
        }

        fn put(&self, c: &Card, m: &Computer) {
            self.write(&format!("cards/{}", c.serial), &c.text());
            self.write(&format!("computers/{}", m.id), &m.text());
        }

        fn roster(&self, revoked: serde_json::Value) {
            let r = json!({"tenant_id": "t-aaa", "members": [
                {"identity_id": "m-02", "roles": ["editor"], "scope": ["site3"], "keys": []},
                {"identity_id": "m-01", "roles": ["owner"], "scope": "tenant", "keys": [],
                 "revoked": revoked}]});
            self.write("rosters/t-aaa.json", &r.to_string());
        }

        fn with<T>(&self, f: impl FnOnce(&Place) -> T) -> T {
            let (rosters, list) = (self.0 .0.join("rosters"), self.0 .0.join("stopped"));
            f(&Place {
                etc: &self.0 .0,
                rosters: &rosters,
                stopped: list_at(&list),
                owner_uid: 0,
                read_policy: plain,
            })
        }

        fn who(&self, s: &Shown) -> Result<Who, &'static str> {
            self.with(|at| who(at, s, NOW))
        }

        fn planned(&self) -> Result<Who, &'static str> {
            self.with(|at| who_planned(at, SERIAL, "acmetrade", NOW))
        }

        fn stop(&self, kind: Kind, value: &str) {
            self.with(|at| stoplist::add(&at.stopped, NOW, &[(kind, value.into())], "ref-1"))
                .unwrap();
        }
    }

    #[test]
    fn a_whole_card_comes_in_as_the_member() {
        let h = Host::new();
        let w = h.who(&shown()).unwrap();
        assert_eq!(
            (w.tenant.as_str(), w.computer.member.as_str()),
            ("t-aaa", "m-01")
        );
        assert!(w.is_owner() && w.may(Operation::Administer) && w.reaches("site9"));
        assert_eq!(h.planned(), Ok(w));
    }

    /// Each thing the certificate shows must be the card's own.
    #[test]
    fn anything_else_shown_is_refused() {
        let h = Host::new();
        let s = shown();
        for (bad, word) in [
            (
                Shown {
                    serial: "00000000000000ff",
                    ..s
                },
                "card_unknown",
            ),
            (
                Shown {
                    serial: "../cards/0123456",
                    ..s
                },
                "card_unknown",
            ),
            (Shown { key: FP_B, ..s }, "other_key"),
            (Shown { ca: FP_B, ..s }, "other_ca"),
            (
                Shown {
                    cert_end: s.cert_end + 1,
                    ..s
                },
                "other_cert_end",
            ),
            (
                Shown {
                    cert_end: s.cert_end - 1,
                    ..s
                },
                "other_cert_end",
            ),
            (
                Shown {
                    customer: "other",
                    ..s
                },
                "other_customer",
            ),
            (
                Shown {
                    role: "viewer",
                    ..s
                },
                "other_role",
            ),
        ] {
            assert_eq!(h.who(&bad), Err(word), "reason: {bad:?}");
        }
    }

    /// Any one line on the stopped list is enough, on both ways in; another tenant's is not ours.
    #[test]
    fn one_line_on_the_stopped_list_is_enough() {
        for (kind, value, word) in [
            (Kind::Serial, SERIAL, "serial_stopped"),
            (Kind::Key, FP_A, "key_stopped"),
            (Kind::Computer, "c-00000000000000aa", "computer_stopped"),
            (Kind::Member, "t-aaa/m-01", "member_stopped"),
        ] {
            let h = Host::new();
            h.stop(kind, value);
            assert_eq!(h.who(&shown()), Err(word), "reason: who {word}");
            assert_eq!(h.planned(), Err(word), "reason: planned {word}");
        }
        let h = Host::new();
        h.stop(Kind::Member, "t-bbb/m-01");
        h.stop(Kind::SshKey, &format!("t-aaa/{FP_A}"));
        assert!(h.who(&shown()).is_ok());
        // the list gone: nobody
        fs::remove_file(h.0 .0.join("stopped").join(stoplist::LIST)).unwrap();
        assert_eq!(h.who(&shown()), Err("stopped_list_unread"));
        assert_eq!(h.planned(), Err("stopped_list_unread"));
    }

    /// A stopped key under a new serial, its files written again after a put-back: still no.
    #[test]
    fn files_put_back_do_not_bring_a_stopped_one_in() {
        let h = Host::new();
        h.stop(Kind::Computer, "c-00000000000000aa");
        h.stop(Kind::Key, FP_A);
        let mut c = card();
        c.serial = "00000000000000ff".into();
        c.computer = "c-00000000000000bb".into();
        let mut m = computer();
        m.id = c.computer.clone();
        h.put(&c, &m);
        let s = Shown {
            serial: "00000000000000ff",
            ..shown()
        };
        assert_eq!(h.who(&s), Err("key_stopped"));
    }

    /// The last second is in, the end is not; the card's and the computer's each by itself.
    #[test]
    fn both_ends_hold() {
        let h = Host::new();
        let at = |now| h.with(|p| who(p, &shown(), now).map(|_| ()));
        assert_eq!(at(NOW + 499), Ok(()));
        assert_eq!(at(NOW + 500), Err("computer_ended"));
        let mut m = computer();
        m.end = NOW + 5000;
        h.put(&card(), &m);
        assert_eq!(at(NOW + 999), Ok(()));
        assert_eq!(at(NOW + 1000), Err("card_ended"));
    }

    #[test]
    fn the_member_is_asked_every_time() {
        let h = Host::new();
        h.roster(json!("2026-12-10T00:00:00Z"));
        assert_eq!(h.who(&shown()), Err("member_removed"));
        h.roster(json!(null));
        let mut m = computer();
        m.member = "m-03".into();
        h.put(&card(), &m);
        assert_eq!(h.who(&shown()), Err("member_unknown"));
        h.put(&card(), &computer());
        h.write(
            "rosters/t-aaa.json",
            &json!({"tenant_id": "t-bbb", "members": []}).to_string(),
        );
        assert_eq!(h.who(&shown()), Err("roster_of_another"));
        h.write("rosters/t-aaa.json", "{");
        assert_eq!(h.who(&shown()), Err("roster_unread"));
        fs::remove_file(h.0 .0.join("site-tenants/acmetrade")).unwrap();
        assert_eq!(h.who(&shown()), Err("tenant_unread"));
    }

    /// An owner's card in an editor's hands, and the other way round: what both allow.
    #[test]
    fn the_card_and_the_member_must_both_allow_it() {
        let h = Host::new();
        let mut m = computer();
        m.member = "m-02".into();
        h.put(&card(), &m);
        let w = h.who(&shown()).unwrap();
        assert!(w.may(Operation::Edit) && !w.may(Operation::Administer) && !w.is_owner());
        assert!(w.reaches("site3") && !w.reaches("site9"), "reason: scope");
        let mut m = computer();
        m.role = "viewer".into();
        h.put(&card(), &m);
        let s = Shown {
            role: "viewer",
            ..shown()
        };
        let w = h.who(&s).unwrap();
        assert!(w.may(Operation::ReadPrivate) && !w.may(Operation::Edit) && !w.is_owner());
    }

    /// Only what this program writes is read.
    #[test]
    fn an_odd_file_is_no_file() {
        let (c, m) = (card(), computer());
        assert_eq!(Card::parse(SERIAL, &c.text()), Some(c.clone()));
        assert_eq!(Computer::parse(&m.id, &m.text()), Some(m.clone()));
        let odd = |t: &str| {
            let mut l: Vec<&str> = t.lines().collect();
            l.swap(1, 2);
            vec![
                format!("{t}\n"),
                format!("{t}state active\n"),
                t.trim_end().to_owned(),
                t.replacen("-v1", "-v2", 1),
                t.replacen(' ', "  ", 1),
                t.replace("end ", "end 0"),
                t.replace("end ", "end +"),
                l.join("\n") + "\n",
                t.lines().take(4).map(|l| format!("{l}\n")).collect(),
            ]
        };
        for t in odd(&c.text()) {
            assert_eq!(Card::parse(SERIAL, &t), None, "reason: {t:?}");
        }
        for t in odd(&m.text()) {
            assert_eq!(Computer::parse(&m.id, &t), None, "reason: {t:?}");
        }
        let root = Computer {
            role: "root".into(),
            ..m.clone()
        };
        assert_eq!(Computer::parse(&m.id, &root.text()), None);
        assert_eq!(Computer::parse("c-1", &m.text()), None);
        assert_eq!(Card::parse("0123", &c.text()), None);
    }

    #[test]
    fn an_end_only_moves_later_and_never_past_the_card() {
        let far = NOW + END_MAX_SECS;
        assert_eq!(end_ok(far, NOW, far, None), Ok(()));
        assert_eq!(end_ok(far + 1, NOW, far + 9, None), Err("end_too_far"));
        assert_eq!(end_ok(far, NOW, far - 1, None), Err("end_after_card"));
        assert_eq!(end_ok(NOW, NOW, far, None), Err("end_past"));
        assert_eq!(end_ok(NOW + 5, NOW, far, Some(NOW + 6)), Err("end_sooner"));
        assert_eq!(end_ok(NOW + 6, NOW, far, Some(NOW + 6)), Ok(()));
    }
}
