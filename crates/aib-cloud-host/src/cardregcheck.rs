// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host card-register … --check`: what a sheet looked at by hand before a card is
//! registered (project rule 12-12: host features are subcommands, a sheet only calls them,
//! compares and keeps a backup). Read-only, no lock: what `card-register` would print without
//! `--apply`, with the facts it stands on before it.
//!
//! ```text
//! aib-cloud-host card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> --expect-key SHA256:… --expect-ca SHA256:… [--computer c-…] [--expect-tenant <t>] --check
//! fact program trusted|untrusted     this program and every folder above it: root's, nobody else may write, no link
//! fact tenant same|absent|differs    site-tenants/<customer>: root's alone and reads as the one line <t> (default: the customer)
//! fact card absent|there             cards/<serial>
//! fact computers trusted|untrusted   the folder computers/ (and every folder above it)
//! fact cards trusted|untrusted       the folder cards/ (and every folder above it)
//! fact owners same|absent|differs|twice   owners/<customer>'s row of this serial against the row card-register writes
//! fact binding same|absent|differs|mode   the gate's serials/<serial>: 0600, the gate's, naming the key (mode: names it, but not so)
//! fact ca same|absent                ca.pub has a line (not commented out) with the certificate's signing key
//! fact stopped no|yes|unread         the stopped list has its serial, key, member or the named computer
//! PLAN …                             exactly as card-register prints it
//! ```
//! A plan that is refused ends as `card-register` does: `aib-cloud-host: refused: <word>`, rc 2,
//! after the facts. `--check` with `--apply` is refused. Linux host only.

use crate::cardcall::At;
use crate::cardwrite::{self, Ask};
use crate::gate::{self, Bound, Cert, Serials};
use crate::stoplist;
use aib_cloud_host::site_operation_proof as proof;
use std::path::{Component, Path};

const USAGE: &str = "card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> --expect-key SHA256:… --expect-ca SHA256:… [--computer c-…] [--expect-tenant <t>] --check";

/// The largest `ca.pub` read, as card-register reads it.
const CA_MAX: usize = 256 * 1024;

/// Whose files are trusted, and from which folder down they are asked.
#[derive(Clone, Copy)]
pub(crate) struct Trust<'a> {
    /// `/` on the host: every folder from here down to the file is asked.
    pub base: &'a Path,
    pub uid: u32,
}

impl Trust<'_> {
    /// `path` and every folder above it up to `base`: there, no link, `uid`'s, nobody else may
    /// write (what `read_host_policy` asks, and the sheet's `trusted`).
    pub(crate) fn ok(&self, path: &Path, want_dir: bool) -> bool {
        use std::os::unix::fs::MetadataExt;
        if !path.starts_with(self.base) || path.components().any(|c| c == Component::ParentDir) {
            return false;
        }
        let kept = |p: &Path, dir: bool| {
            std::fs::symlink_metadata(p).is_ok_and(|m| {
                let kind = if dir { m.is_dir() } else { m.is_file() };
                kind && m.uid() == self.uid && m.mode() & 0o022 == 0
            })
        };
        if !kept(path, want_dir) {
            return false;
        }
        for above in path.ancestors().skip(1) {
            if !above.starts_with(self.base) {
                break;
            }
            if !kept(above, true) {
                return false;
            }
        }
        true
    }
}

fn trusted(yes: bool) -> &'static str {
    if yes {
        "trusted"
    } else {
        "untrusted"
    }
}

fn not_there(p: &Path) -> bool {
    matches!(std::fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// `site-tenants/<customer>`: root's alone and read as the one line `want`.
fn tenant_fact(at: &At, trust: &Trust, customer: &str, want: &str) -> &'static str {
    if !gate::name_ok(customer) {
        return "differs";
    }
    let tenant_path = at.cards.etc.join("site-tenants").join(customer);
    if not_there(&tenant_path) {
        return "absent";
    }
    let read = at.cards.tenant(customer);
    if trust.ok(&tenant_path, false) && read.as_deref() == Some(want) {
        "same"
    } else {
        "differs"
    }
}

/// The rows of `owners/<customer>` for this serial against the one card-register writes.
fn owners_fact(at: &At, customer: &str, serial: &str, point: &str) -> &'static str {
    if !gate::name_ok(customer) {
        return "differs";
    }
    let owners_path = at.cards.etc.join("owners").join(customer);
    if not_there(&owners_path) {
        return "absent";
    }
    let read = (at.cards.read_policy)(&owners_path, at.cards.owner_uid, proof::OWNER_FILE_MAX);
    let Some(text) = read else {
        return "differs";
    };
    let want = proof::owner_row(serial, point);
    let want = want.as_deref().map(str::trim_end);
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.split(' ').next() == Some(serial))
        .collect();
    match rows[..] {
        [] => "absent",
        [one] if Some(one) == want => "same",
        [_] => "differs",
        _ => "twice",
    }
}

/// The first line of a file the gate's account keeps, a link not followed, a pipe not waited for.
fn raw_line(p: &Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut t = String::new();
    f.take(64).read_to_string(&mut t).ok()?;
    t.strip_suffix('\n').map(str::to_owned)
}

/// `serials/<serial>`: 0600, the gate's, naming the key; `mode` when it names the key but the
/// gate would not take it as it is (owner, mode or folder).
fn binding_fact(book: &Serials, serial: &str, key: &str) -> &'static str {
    use std::os::unix::fs::MetadataExt;
    let bound_path = book.dir.join(serial);
    let m = match std::fs::symlink_metadata(&bound_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "absent",
        Err(_) => return "differs",
        Ok(m) => m,
    };
    if book.look(serial, key) == Bound::Same && m.mode() & 0o7777 == 0o600 {
        return "same";
    }
    if m.is_file() && raw_line(&bound_path).as_deref() == Some(key) {
        "mode"
    } else {
        "differs"
    }
}

/// `ca.pub` has a line, not commented out, with the certificate's signing key.
fn ca_fact(at: &At, cert: &Cert) -> &'static str {
    let ca_key = |l: &str| l.split(' ').nth(1).map(str::to_owned);
    let want = ca_key(&cert.ca_line);
    let ca_path = at.cards.etc.join("ca.pub");
    let text = (at.cards.read_policy)(&ca_path, at.cards.owner_uid, CA_MAX);
    let has = text.is_some_and(|t| {
        t.lines()
            .any(|l| want.is_some() && !l.starts_with('#') && ca_key(l) == want)
    });
    if has {
        "same"
    } else {
        "absent"
    }
}

/// The stopped list has the serial, the key, the member or the computer named.
fn stopped_fact(at: &At, serial: &str, cert: &Cert, ask: &Ask) -> &'static str {
    let Ok(s) = stoplist::read(&at.cards.stopped) else {
        return "unread";
    };
    let member = at
        .cards
        .tenant(&ask.customer)
        .is_some_and(|t| s.member(&t, &ask.member));
    let computer = ask.computer.as_deref().is_some_and(|c| s.computer(c));
    if s.serial(serial) || s.key(&cert.key_fp) || computer || member {
        "yes"
    } else {
        "no"
    }
}

/// What is looked at besides root's files under `etc`.
pub(crate) struct Around<'a> {
    pub trust: Trust<'a>,
    pub book: Serials<'a>,
    /// This program as it runs.
    pub program: &'a Path,
    /// What `site-tenants/<customer>` must read.
    pub tenant: &'a str,
}

/// Every fact, in the order printed; `serial` is the certificate's.
pub(crate) fn facts(
    at: &At,
    around: &Around,
    serial: &str,
    ask: &Ask,
    cert: &Cert,
) -> Vec<(&'static str, &'static str)> {
    let etc = at.cards.etc;
    let card_path = etc.join("cards").join(serial);
    let card = if not_there(&card_path) {
        "absent"
    } else {
        "there"
    };
    let t = &around.trust;
    vec![
        ("program", trusted(t.ok(around.program, false))),
        ("tenant", tenant_fact(at, t, &ask.customer, around.tenant)),
        ("card", card),
        ("computers", trusted(t.ok(&etc.join("computers"), true))),
        ("cards", trusted(t.ok(&etc.join("cards"), true))),
        ("owners", owners_fact(at, &ask.customer, serial, &ask.owner)),
        ("binding", binding_fact(&around.book, serial, &cert.key_fp)),
        ("ca", ca_fact(at, cert)),
        ("stopped", stopped_fact(at, serial, cert, ask)),
    ]
}

/// The facts' lines, then the plan's line or the word it was refused with.
pub(crate) fn report(
    at: &At,
    around: &Around,
    ask: &Ask,
    cert: &Cert,
    now: u64,
    fresh: impl FnOnce() -> Option<String>,
) -> (String, Result<String, &'static str>) {
    let Some(serial) = gate::serial_code(&cert.key_id) else {
        return (String::new(), Err("cert_without_serial"));
    };
    let mut out = String::new();
    for (name, value) in facts(at, around, serial, ask, cert) {
        out.push_str(&format!("fact {name} {value}\n"));
    }
    let plan = cardwrite::plan(at, ask, cert, now, fresh).map(|m| format!("PLAN {}\n", m.line()));
    (out, plan)
}

/// How the words of `card-register` split: `--check` (and only with it `--expect-tenant`) taken
/// out, the rest card-register's own.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Split {
    /// `--check`: card-register's own words without it, and the tenant said.
    Check(Vec<String>, Option<String>),
    /// No `--check`: card-register as it is.
    Register,
    Bad,
}

/// A flag's value is never read as `--check`: every card-register flag but `--apply` has one.
pub(crate) fn split(args: &[String]) -> Split {
    let (mut check, mut apply, mut tenant) = (false, false, None);
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" if !check => check = true,
            "--check" => return Split::Bad,
            "--expect-tenant" if tenant.is_none() => match it.next() {
                Some(v) => tenant = Some(v.clone()),
                None => return Split::Bad,
            },
            "--expect-tenant" => return Split::Bad,
            "--apply" => {
                apply = true;
                rest.push(a.clone());
            }
            flag if flag.starts_with("--") => {
                rest.push(a.clone());
                if let Some(v) = it.next() {
                    rest.push(v.clone());
                }
            }
            _ => rest.push(a.clone()),
        }
    }
    match (check, apply, tenant) {
        (true, false, t) => Split::Check(rest, t),
        (true, true, _) => Split::Bad,
        (false, _, Some(_)) => Split::Bad,
        (false, _, None) => Split::Register,
    }
}

/// `card-register …`: with `--check` the facts and the plan, otherwise card-register itself.
pub fn route(args: &[String]) -> Result<u8, String> {
    match split(args) {
        Split::Check(rest, tenant) => cmd(&rest, tenant),
        Split::Register => cardwrite::cmd(args),
        Split::Bad => Err(USAGE.to_owned()),
    }
}

fn cmd(rest: &[String], tenant: Option<String>) -> Result<u8, String> {
    let (path, ask, apply) = cardwrite::parse(rest).ok_or(USAGE)?;
    if apply {
        return Err(USAGE.to_owned());
    }
    let cert = cardwrite::cert_file(Path::new(&path), 0)
        .ok_or("the certificate could not be read (an absolute path, root's alone)")?;
    // the gate's account owns the store: a store of root's is refused here
    let uid = crate::site_operation_worker::store_uid()?;
    let at = crate::cardcall::host(uid);
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let tenant = tenant.unwrap_or_else(|| ask.customer.clone());
    let around = Around {
        trust: Trust {
            base: Path::new("/"),
            uid: 0,
        },
        book: Serials::live(uid),
        program: &program,
        tenant: &tenant,
    };
    let fresh = || {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).ok()?;
        Some(format!("c-{}", crate::site_operation_dispatch::hex(&b)))
    };
    let (facts, plan) = report(&at, &around, &ask, &cert, crate::probe::unix_now(), fresh);
    print!("{facts}");
    let line = plan.map_err(|w| format!("refused: {w}"))?;
    print!("{line}");
    Ok(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::cardcall::tests::{owner_point, Host, NOW, SERIAL};
    use crate::stoplist::tests::{FP_A, FP_B};
    use crate::stoplist::Kind;
    use std::collections::BTreeMap;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    const NEW: &str = "00000000000000ff";
    const KEY: &str = "SHA256:aVdmP2YHfF2JNMoysBJ3o8D1uZGg0hklmWk8erberVc";
    const ID: &str = "c-00000000000000bb";

    fn cert() -> Cert {
        Cert {
            key_id: format!("ez2s-{NEW}-mac"),
            serial: 9,
            key_fp: KEY.into(),
            ca_fp: FP_B.into(),
            valid_after: NOW - 300,
            valid_before: NOW + 9000,
            principals: vec!["ez2:acmetrade:owner".into()],
            ca_line: "ssh-ed25519 QkJC".into(),
        }
    }

    fn ask() -> Ask {
        Ask {
            customer: "acmetrade".into(),
            member: "m-01".into(),
            owner: owner_point(2),
            end: NOW + 8000,
            expect_key: KEY.into(),
            expect_ca: FP_B.into(),
            computer: None,
        }
    }

    fn mode(p: &Path, m: u32) {
        fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    }

    /// A host as the sheet found it: every fact as it should be, the card not there yet.
    fn host() -> Host {
        let h = Host::new();
        let b = h.0 .0.clone();
        mode(&b, 0o755);
        h.owner_key(1);
        h.write(
            "ez2/ca.pub",
            "ssh-ed25519 QUFB old one\nssh-ed25519 QkJC ez2-card\n",
        );
        let row = proof::owner_row(NEW, &owner_point(2)).unwrap();
        let rows = fs::read_to_string(b.join("ez2/owners/acmetrade")).unwrap();
        h.write("ez2/owners/acmetrade", &format!("{rows}{row}"));
        fs::create_dir_all(b.join("bin")).unwrap();
        mode(&b.join("bin"), 0o755);
        h.write("bin/aib-cloud-host", "program");
        mode(&b.join("bin/aib-cloud-host"), 0o755);
        bind(&h, KEY, 0o600);
        h
    }

    fn bind(h: &Host, key: &str, m: u32) {
        let dir = h.0 .0.join("gate/serials");
        fs::create_dir_all(&dir).unwrap();
        mode(&h.0 .0.join("gate"), 0o700);
        mode(&dir, 0o700);
        let p = dir.join(NEW);
        let _ = fs::remove_file(&p);
        fs::write(&p, format!("{key}\n")).unwrap();
        mode(&p, m);
    }

    fn run(h: &Host, tenant: &str) -> (BTreeMap<String, String>, Result<String, &'static str>) {
        let b = &h.0 .0;
        let me = fs::metadata(b).unwrap().uid();
        let dir = b.join("gate/serials");
        let program = b.join("bin/aib-cloud-host");
        let around = Around {
            trust: Trust { base: b, uid: me },
            book: Serials {
                dir: &dir,
                owner_uid: me,
                bind_new: false,
            },
            program: &program,
            tenant,
        };
        let fresh = || Some(ID.to_owned());
        let (out, plan) = h.with(|at| report(at, &around, &ask(), &cert(), NOW, fresh));
        let mut seen = BTreeMap::new();
        for l in out.lines() {
            let w: Vec<&str> = l.split(' ').collect();
            let [fact, name, value] = w[..] else {
                panic!("reason: fact_line_shape {l}");
            };
            assert_eq!(fact, "fact", "reason: fact_line_shape");
            assert!(seen.insert(name.to_owned(), value.to_owned()).is_none());
        }
        (seen, plan)
    }

    fn fact(h: &Host, name: &str) -> String {
        run(h, "t-aaa").0.remove(name).unwrap()
    }

    /// Every file under the scratch folder, as it is.
    fn files(h: &Host) -> BTreeMap<String, Vec<u8>> {
        fn walk(p: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in fs::read_dir(p).unwrap() {
                let p = e.unwrap().path();
                let m = fs::symlink_metadata(&p).unwrap();
                if m.is_dir() {
                    walk(&p, out);
                } else if m.is_file() {
                    out.insert(p.display().to_string(), fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&h.0 .0, &mut out);
        out
    }

    #[test]
    fn all_facts_as_they_should_be_and_the_plan_writes_nothing() {
        let h = host();
        let before = files(&h);
        let (facts, plan) = run(&h, "t-aaa");
        let want: BTreeMap<String, String> = [
            ("program", "trusted"),
            ("tenant", "same"),
            ("card", "absent"),
            ("computers", "trusted"),
            ("cards", "trusted"),
            ("owners", "same"),
            ("binding", "same"),
            ("ca", "same"),
            ("stopped", "no"),
        ]
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect();
        assert_eq!(facts, want, "reason: all_facts");
        let plan = plan.unwrap();
        assert!(
            plan.starts_with(&format!("PLAN serial {NEW} computer {ID} ")) && plan.ends_with('\n'),
            "reason: plan_line {plan}"
        );
        let made = h
            .with(|at| cardwrite::plan(at, &ask(), &cert(), NOW, || Some(ID.to_owned())))
            .unwrap();
        assert_eq!(
            plan,
            format!("PLAN {}\n", made.line()),
            "reason: plan_as_card_register"
        );
        assert_eq!(files(&h), before, "reason: check_writes_nothing");
    }

    #[test]
    fn the_program_and_its_folders_are_roots_alone() {
        let h = host();
        let p = h.0 .0.join("bin/aib-cloud-host");
        assert_eq!(fact(&h, "program"), "trusted");
        mode(&p, 0o775);
        assert_eq!(fact(&h, "program"), "untrusted", "reason: program_writable");
        mode(&p, 0o755);
        mode(&h.0 .0.join("bin"), 0o777);
        assert_eq!(fact(&h, "program"), "untrusted", "reason: folder_writable");
        mode(&h.0 .0.join("bin"), 0o755);
        assert_eq!(fact(&h, "program"), "trusted", "reason: folder_back");
        // a link to a good program is not the program
        fs::rename(&p, h.0 .0.join("bin/real")).unwrap();
        std::os::unix::fs::symlink(h.0 .0.join("bin/real"), &p).unwrap();
        assert_eq!(fact(&h, "program"), "untrusted", "reason: program_link");
    }

    #[test]
    fn the_tenant_reads_as_said_or_not() {
        let h = host();
        assert_eq!(fact(&h, "tenant"), "same");
        assert_eq!(
            run(&h, "t-bbb").0["tenant"],
            "differs",
            "reason: tenant_other"
        );
        h.write("ez2/site-tenants/acmetrade", "t-aaa\nt-bbb\n");
        assert_eq!(fact(&h, "tenant"), "differs", "reason: tenant_two_lines");
        h.write("ez2/site-tenants/acmetrade", "t-aaa\n");
        mode(&h.0 .0.join("ez2/site-tenants/acmetrade"), 0o666);
        assert_eq!(fact(&h, "tenant"), "differs", "reason: tenant_writable");
        fs::remove_file(h.0 .0.join("ez2/site-tenants/acmetrade")).unwrap();
        assert_eq!(fact(&h, "tenant"), "absent", "reason: tenant_absent");
    }

    #[test]
    fn the_card_and_its_folders() {
        let h = host();
        assert_eq!(fact(&h, "card"), "absent");
        h.write(&format!("ez2/cards/{NEW}"), "?");
        assert_eq!(fact(&h, "card"), "there", "reason: card_there");
        let h = host();
        mode(&h.0 .0.join("ez2/computers"), 0o775);
        assert_eq!(
            fact(&h, "computers"),
            "untrusted",
            "reason: computers_writable"
        );
        assert_eq!(fact(&h, "cards"), "trusted", "reason: cards_kept");
        mode(&h.0 .0.join("ez2/cards"), 0o757);
        assert_eq!(fact(&h, "cards"), "untrusted", "reason: cards_writable");
        let h = host();
        mode(&h.0 .0.join("ez2"), 0o775);
        assert_eq!(fact(&h, "cards"), "untrusted", "reason: ez2_writable");
        assert_eq!(fact(&h, "computers"), "untrusted", "reason: ez2_writable");
    }

    #[test]
    fn the_owner_row_once_and_as_written() {
        let h = host();
        assert_eq!(fact(&h, "owners"), "same");
        let file = h.0 .0.join("ez2/owners/acmetrade");
        let text = fs::read_to_string(&file).unwrap();
        let row = proof::owner_row(NEW, &owner_point(2)).unwrap();
        h.write("ez2/owners/acmetrade", &format!("{text}{row}"));
        assert_eq!(fact(&h, "owners"), "twice", "reason: owners_twice");
        let other = proof::owner_row(NEW, &owner_point(3)).unwrap();
        h.write("ez2/owners/acmetrade", &text.replace(&row, &other));
        assert_eq!(fact(&h, "owners"), "differs", "reason: owners_other_key");
        h.write("ez2/owners/acmetrade", &text.replace(&row, ""));
        assert_eq!(fact(&h, "owners"), "absent", "reason: owners_no_row");
        fs::remove_file(&file).unwrap();
        assert_eq!(fact(&h, "owners"), "absent", "reason: owners_no_file");
    }

    #[test]
    fn the_binding_names_the_key_as_the_gate_keeps_it() {
        let h = host();
        assert_eq!(fact(&h, "binding"), "same");
        bind(&h, FP_A, 0o600);
        assert_eq!(fact(&h, "binding"), "differs", "reason: binding_other_key");
        // the gate would take 0400, the sheet says 0600
        bind(&h, KEY, 0o400);
        assert_eq!(fact(&h, "binding"), "mode", "reason: binding_0400");
        bind(&h, KEY, 0o640);
        assert_eq!(fact(&h, "binding"), "mode", "reason: binding_0640");
        fs::remove_file(h.0 .0.join("gate/serials").join(NEW)).unwrap();
        assert_eq!(fact(&h, "binding"), "absent", "reason: binding_absent");
    }

    #[test]
    fn the_signing_key_in_ca_pub() {
        let h = host();
        assert_eq!(fact(&h, "ca"), "same");
        h.write(
            "ez2/ca.pub",
            "ssh-ed25519 QUFB old one\n#ssh-ed25519 QkJC ez2-card\n",
        );
        assert_eq!(fact(&h, "ca"), "absent", "reason: ca_commented_out");
        h.write("ez2/ca.pub", "ssh-ed25519 QUFB old one\n");
        assert_eq!(fact(&h, "ca"), "absent", "reason: ca_absent");
    }

    #[test]
    fn the_stopped_list_is_asked() {
        let h = host();
        assert_eq!(fact(&h, "stopped"), "no");
        h.with(|at| {
            let what = [(Kind::Key, KEY.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        assert_eq!(fact(&h, "stopped"), "yes", "reason: stopped_key");
        let (_, plan) = run(&h, "t-aaa");
        assert_eq!(plan, Err("card_was_stopped"), "reason: plan_refused");
        let h = host();
        h.with(|at| {
            let what = [(Kind::Serial, NEW.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        assert_eq!(fact(&h, "stopped"), "yes", "reason: stopped_serial");
        let h = host();
        fs::remove_file(h.0 .0.join("stopped").join(stoplist::LIST)).unwrap();
        assert_eq!(fact(&h, "stopped"), "unread", "reason: stopped_unread");
        // the fixture's own card is stopped: not this one
        let h = host();
        h.with(|at| {
            let what = [(Kind::Serial, SERIAL.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        assert_eq!(fact(&h, "stopped"), "no", "reason: stopped_other");
    }

    #[test]
    fn check_takes_card_registers_words_and_never_apply() {
        let v = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let good =
            "--cert /c --customer a --member m --owner o --end 5 --expect-key k --expect-ca s";
        assert_eq!(split(&v(good)), Split::Register);
        assert_eq!(split(&v(&format!("{good} --apply"))), Split::Register);
        assert_eq!(
            split(&v(&format!("{good} --check"))),
            Split::Check(v(good), None)
        );
        assert_eq!(
            split(&v(&format!("--check {good} --expect-tenant t-1"))),
            Split::Check(v(good), Some("t-1".into()))
        );
        // a value that reads `--check` is a value
        let member = "--cert /c --customer a --member --check --owner o --end 5 --expect-key k --expect-ca s";
        assert_eq!(split(&v(member)), Split::Register, "reason: value_not_flag");
        for (name, bad) in [
            ("check_apply", format!("{good} --check --apply")),
            ("apply_check", format!("{good} --apply --check")),
            ("check_twice", format!("{good} --check --check")),
            (
                "tenant_without_check",
                format!("{good} --expect-tenant t-1"),
            ),
            (
                "tenant_without_value",
                format!("{good} --check --expect-tenant"),
            ),
        ] {
            assert_eq!(split(&v(&bad)), Split::Bad, "reason: {name} {bad}");
        }
    }
}
