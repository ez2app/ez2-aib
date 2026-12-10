// SPDX-License-Identifier: Apache-2.0
//! What an owner reads about the people let in by ssh, answered by root ([`crate::cardcall`]); fixed
//! lines, never the text of an ssh setting.
//!
//! ```text
//! ssh-connect <code>   ten lines: where to connect, and the two host keys
//! ssh-users            user <code> <domain> <u-…> <name> <SHA256:…> <end> <state> <c-…>, or users_none
//! ssh-log              crate::sshpeoplelog
//! ```
//! `None` is always "could not be read", never "none". Linux host only.
//!
//! A state is `active`, `expired`, `held`, `stopping` (to be shut out, and may still be in or get in)
//! or `stopped`.

use crate::cardcall::At;
use crate::cards::{Who, ROSTER_MAX};
use crate::gate::{self, Ct};
use crate::stopmarks::{key_at, Stage};
use crate::{sitehostkey, sshpeoplelog, stoplist};
use aib_cloud::customer::Role;
use aib_cloud::roster;
use aib_cloud::site::spec_from_record;
use aib_cloud::sshkey::{jump_account, valid_ssh_key};
use aib_cloud_host::site_operation_people as people;
use serde_json::Value;
use std::path::Path;

/// Where root's files of it are.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    /// [`sshpeoplelog::DIR`]
    pub log: &'a Path,
    /// How this host's ssh is reached from outside, put there by a sheet: `host <IPv4>`
    /// and `port <number>`.
    pub jump: &'a Path,
    /// The host's own ed25519 public key.
    pub hostkey: &'a Path,
}

/// On the host.
pub fn host() -> Place<'static> {
    Place {
        log: Path::new(sshpeoplelog::DIR),
        jump: Path::new("/etc/ez2/ssh-jump"),
        hostkey: Path::new("/etc/ssh/ssh_host_ed25519_key.pub"),
    }
}

/// The host and the port of [`Place::jump`].
fn jump_of(text: &str) -> Option<(&str, u16)> {
    let (host, port) = text.strip_prefix("host ")?.split_once("\nport ")?;
    let n: u16 = port.strip_suffix('\n')?.parse().ok()?;
    let named = host.parse::<std::net::Ipv4Addr>().is_ok();
    (named && n > 0 && text == format!("host {host}\nport {n}\n")).then_some((host, n))
}

/// The base64 of an ed25519 public key, with a comment or without.
fn ed25519(line: &str) -> Option<String> {
    let mut words = line.trim_end().splitn(3, ' ');
    let (kind, body) = (words.next()?, words.next()?);
    let key = valid_ssh_key(&format!("{kind} {body}")).ok()?;
    let body = key.line.strip_prefix("ssh-ed25519 ")?;
    Some(body.to_owned())
}

fn rows(at: &At, who: &Who) -> Option<Vec<Ct>> {
    gate::own_table(at.tables, &who.computer.customer, at.rule).map(|(mine, _)| mine)
}

/// `ssh-connect <code>`. Nobody is sent to a site whose host key is not its own.
pub fn connect(at: &At, who: &Who, code: &str) -> Option<String> {
    let read = |p: &Path, max| (at.cards.read_policy)(p, at.cards.owner_uid, max);
    let row = rows(at, who)?.into_iter().find(|c| c.code == code)?;
    let site_key = sitehostkey::own(at.records, &row.site, &read).ok()?;
    let record = read(&at.records.join(format!("{}.json", row.site)), 256 * 1024)?;
    let record: Value = serde_json::from_str(&record).ok()?;
    let spec = spec_from_record(&record).ok()?;
    let jump = read(at.ssh.jump, 512)?;
    let (host, port) = jump_of(&jump)?;
    let host_key = ed25519(&read(at.ssh.hostkey, 4096)?)?;
    Some(format!(
        "domain {}\ncode {code}\njump_host {host}\njump_port {port}\njump_user {}\njump_hostkey {host_key}\n\
         site_host {}\nsite_port 22\nsite_user {}\nsite_hostkey {}\n",
        row.domain,
        jump_account(&row.site),
        spec.ip(),
        row.site,
        ed25519(&site_key)?,
    ))
}

/// `ssh-users`: everybody ever let in at a site the customer still has.
pub fn users(at: &At, who: &Who, now: u64) -> Option<String> {
    let stopped = stoplist::read(&at.cards.stopped).ok()?;
    let path = at.cards.rosters.join(format!("{}.json", who.tenant));
    let text = (at.cards.read_policy)(&path, at.cards.owner_uid, ROSTER_MAX)?;
    let read = roster::parse(&text, &[]).ok()?;
    let raw: Value = serde_json::from_str(&text).ok()?;
    let raw = raw.get("members")?.as_array()?;
    let rows = rows(at, who)?;
    let now = aib_cloud::fresh::utc_stamp(now);
    let mut out = String::new();
    for (m, raw) in read.members.iter().zip(raw) {
        if !m.roles.contains(&Role::Ssh) {
            continue;
        }
        let (key, sponsor) = (m.keys.first()?, m.sponsor.as_deref()?);
        let site = key.sites.first()?;
        let Some(row) = rows.iter().find(|c| c.site == *site) else {
            continue;
        };
        // the key says which it is, not what is written beside it
        let body = key.public_key.split(' ').nth(1)?;
        let fp = gate::fingerprint(&gate::b64_decode(body)?);
        let name = people::name_signed(raw.get("name")?.as_str()?)?;
        let end = key.expires.as_deref()?;
        let gone = raw.get("revoked").is_some_and(|r| !r.is_null()) || key.revoked;
        let shut = key_at(at.cards.stopped.dir, Stage::Blocked, &who.tenant, &fp);
        let listed = stopped.ssh_key(&who.tenant, &fp);
        // who let them in is stopped: their key is listed next
        let member = at.cards.computer(sponsor).map(|c| c.member);
        let left =
            stopped.computer(sponsor) || member.is_some_and(|m| stopped.member(&who.tenant, &m));
        let out_for_good = if listed { shut } else { gone };
        let state = if out_for_good {
            "stopped"
        } else if listed || left {
            "stopping"
        } else if m.held || m.paused {
            "held"
        } else if end <= now.as_str() {
            "expired"
        } else {
            "active"
        };
        out.push_str(&format!(
            "user {} {} {} {name} {fp} {end} {state} {sponsor}\n",
            row.code, row.domain, m.identity_id
        ));
    }
    if out.is_empty() {
        out.push_str("users_none\n");
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::cardcall::tests::{Host, NOW, SERIAL};
    use crate::cards;
    use crate::stoplist::Kind;
    use serde_json::json;

    const A: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    const B: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIP8BAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    const C: &str = "c-00000000000000c1";

    fn fp(body: &str) -> String {
        gate::fingerprint(&gate::b64_decode(body).unwrap())
    }

    fn ask<T>(h: &Host, f: impl FnOnce(&At, &Who) -> T) -> T {
        h.with(|at| {
            let who = cards::who_planned(&at.cards, SERIAL, "acmetrade", NOW).unwrap();
            f(at, &who)
        })
    }

    fn site(h: &Host, hostkey: Option<&str>) {
        let mut r = json!({"tenant_id": "t-aaa", "site": "s-abcd23", "ct": 131, "ip": "10.77.0.21",
            "hosts": "one.example.com"});
        if let Some(k) = hostkey {
            r["ssh_hostkey"] = json!(format!("ssh-ed25519 {k}"));
        }
        h.write("sites/s-abcd23.json", &r.to_string());
    }

    #[test]
    fn where_to_connect_is_ten_lines() {
        let h = Host::new();
        let said = |h: &Host| ask(h, |at, who| connect(at, who, "abcd2345"));
        site(&h, Some(A));
        h.write("ssh-jump", "host 192.0.2.10\nport 22\n");
        h.write("host.pub", &format!("ssh-ed25519 {B} root@host\n"));
        let want = format!(
            "domain one.example.com\ncode abcd2345\njump_host 192.0.2.10\njump_port 22\n\
             jump_user ez2j-s-abcd23\njump_hostkey {B}\nsite_host 10.77.0.21\nsite_port 22\n\
             site_user s-abcd23\nsite_hostkey {A}\n"
        );
        assert_eq!(said(&h), Some(want));
        for (name, bad) in [
            ("ssh-jump", ""),
            ("ssh-jump", "host 192.0.2.10\n"),
            ("ssh-jump", "host ssh.example.net\nport 22\n"),
            ("ssh-jump", "host 192.0.2.10\nport 022\n"),
            ("ssh-jump", "host 192.0.2.10\nport 0\n"),
            ("ssh-jump", "host 192.0.2.10\nport 22\nx\n"),
            ("host.pub", "ssh-rsa AAAA root@host\n"),
        ] {
            let h = Host::new();
            site(&h, Some(A));
            h.write("ssh-jump", "host 192.0.2.10\nport 22\n");
            h.write("host.pub", &format!("ssh-ed25519 {B} root@host\n"));
            assert!(said(&h).is_some());
            h.write(name, bad);
            assert_eq!(said(&h), None, "reason: {name} {bad:?}");
        }
        site(&h, None);
        assert_eq!(said(&h), None, "reason: no_host_key");
        site(&h, Some(A));
        let same = json!({"tenant_id": "t-bbb", "ssh_hostkey": format!("ssh-ed25519 {A}")});
        h.write("sites/s-zzzz77.json", &same.to_string());
        assert_eq!(said(&h), None, "reason: another_s_host_key");
    }

    fn person(n: u8, site: &str, body: &str, end: &str) -> Value {
        json!({"identity_id": format!("u-{n:016x}"), "name": "王小美", "roles": ["ssh"],
            "scope": [site], "sponsor": C, "keys": [{"public_key": format!("ssh-ed25519 {body}"),
            "use": "ssh", "fingerprint": fp(body), "added": "2026-12-01T00:00:00Z",
            "expires": end, "sites": [site], "revoked": null}]})
    }

    /// The computer [`C`], another owner's than the one who asks.
    fn sponsor() -> cards::Computer {
        cards::Computer {
            id: C.to_owned(),
            customer: "acmetrade".to_owned(),
            member: "m-02".to_owned(),
            role: "owner".to_owned(),
            owner: format!("sha256:{}", "a".repeat(64)),
            end: NOW + 86_400,
        }
    }

    fn put(h: &Host, people: &[Value]) {
        let mut m = vec![
            json!({"identity_id": "m-01", "roles": ["owner"], "scope": "tenant",
            "keys": []}),
        ];
        m.extend_from_slice(people);
        let r = json!({"tenant_id": "t-aaa", "members": m});
        h.write("rosters/t-aaa.json", &r.to_string());
    }

    #[test]
    fn everybody_let_in_has_a_line_that_says_how_they_stand() {
        let h = Host::new();
        let said = |h: &Host| ask(h, |at, who| users(at, who, NOW));
        assert_eq!(said(&h).as_deref(), Some("users_none\n"));
        let (later, past) = ("2027-03-01T00:00:00Z", "2026-12-02T00:00:00Z");
        let p = person(1, "s-abcd23", A, later);
        put(&h, &[p.clone(), person(2, "s-gone99", B, later)]);
        let line = |state: &str, end: &str| {
            format!(
                "user abcd2345 one.example.com u-0000000000000001 546L5bCP576O {} {end} {state} {C}\n",
                fp(A)
            )
        };
        assert_eq!(said(&h), Some(line("active", later)));
        let with = |f: &dyn Fn(&mut Value)| {
            let mut p = p.clone();
            f(&mut p);
            put(&h, &[p]);
            said(&h).unwrap()
        };
        assert_eq!(
            with(&|p| p["keys"][0]["expires"] = json!(past)),
            line("expired", past)
        );
        assert_eq!(with(&|p| p["held"] = json!(past)), line("held", later));
        assert_eq!(with(&|p| p["paused"] = json!(past)), line("held", later));
        assert_eq!(
            with(&|p| p["revoked"] = json!(past)),
            line("stopped", later)
        );
        assert_eq!(
            with(&|p| p["keys"][0]["revoked"] = json!(past)),
            line("stopped", later)
        );
        // on the stopped list, and the roster does not say so yet
        let list = |kind, value: String| {
            h.with(|at| stoplist::add(&at.cards.stopped, NOW, &[(kind, value)], "t"))
                .unwrap();
        };
        list(Kind::SshKey, format!("t-aaa/{}", fp(A)));
        assert_eq!(with(&|_| ()), line("stopping", later), "reason: too_soon");
        assert_eq!(
            with(&|p| p["keys"][0]["revoked"] = json!(past)),
            line("stopping", later),
            "reason: the_roster_is_not_the_cut"
        );
        h.with(|at| {
            let dir = at.cards.stopped.dir;
            assert!(crate::stopmarks::set_key(
                dir,
                Stage::Blocked,
                "t-aaa",
                &fp(A)
            ));
        });
        assert_eq!(with(&|_| ()), line("stopped", later));
        // who let them in is stopped, and their own key is not listed yet
        for kind in [Kind::Computer, Kind::Member] {
            let h = Host::new();
            h.write(&format!("ez2/computers/{C}"), &sponsor().text());
            let mut p = p.clone();
            p["held"] = json!(past);
            for (p, before) in [(p, "held"), (person(1, "s-abcd23", A, later), "active")] {
                put(&h, &[p]);
                assert_eq!(said(&h), Some(line(before, later)));
            }
            let value = match kind {
                Kind::Computer => C,
                _ => "t-aaa/m-02",
            };
            h.with(|at| stoplist::add(&at.cards.stopped, NOW, &[(kind, value.to_owned())], "t"))
                .unwrap();
            assert_eq!(said(&h), Some(line("stopping", later)), "reason: {value}");
        }
        h.write("rosters/t-aaa.json", "{");
        let unread = h.with(|at| {
            let who = Who {
                card: at.cards.card(SERIAL).unwrap(),
                computer: at.cards.computer("c-00000000000000aa").unwrap(),
                tenant: "t-aaa".into(),
                roles: vec![Role::Owner],
                scope: roster::Scope::Tenant,
            };
            users(at, &who, NOW)
        });
        assert_eq!(unread, None, "reason: unread_is_none");
    }
}
