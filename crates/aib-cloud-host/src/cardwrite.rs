// SPDX-License-Identifier: Apache-2.0
//! Registering a host card in one go, and moving a computer's end later (DESIGN-gate-roster r5 §4,
//! §5). Run by an approved sheet, as root:
//!
//! ```text
//! aib-cloud-host card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> [--computer c-…] [--apply]
//! ```
//! Five things make a card: the computer's file, the card's file, the owner key's row, the gate's
//! binding and the signing key's line in `ca.pub`. They are written in that order, what sshd
//! looks at last, so nothing half made lets anyone in; each is read back, and when one fails the
//! ones this run made are taken out again. One that is already there exactly as it would be
//! written is kept; one that is there and differs stops it.
//!
//! Serial, connection key, signing key, end and principal are read out of the certificate, never
//! typed. A connection key that is on another card, or was ever stopped, is not taken: a new card
//! is a new key. Without `--apply` everything is looked at and nothing is written.
//! Held under the host lock: removing a member looks for their computers under it too.
//! Linux host only; nothing here is for Windows.

use crate::cardcall::At;
use crate::cards::{self, Card, Computer};
use crate::gate::{self, Bound, Cert, Serials};
use crate::site_operation_worker::replace;
use crate::stoplist;
use aib_cloud::customer::Role;
use aib_cloud_host::site_operation_proof as proof;
use std::path::Path;

/// The largest `ca.pub` or owner file read.
const LIST_MAX: usize = 256 * 1024;
const CA_FILE: &str = "ca.pub";

/// What the sheet says; the rest is in the certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub customer: String,
    pub member: String,
    /// The owner key's uncompressed point, base64.
    pub owner: String,
    pub end: u64,
    /// A computer already registered gets a new card; `None`: a new computer.
    pub computer: Option<String>,
}

/// The gate's binding, written by the gate's own account: root does not write in its folder.
pub trait Bind {
    fn look(&self, serial: &str, key: &str) -> Bound;
    fn bind(&self, serial: &str, key: &str) -> bool;
    fn unbind(&self, serial: &str, key: &str) -> bool;
}

/// What would be written, every part checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    card: Card,
    computer: Computer,
    owner_row: String,
    ca_line: String,
}

impl Made {
    pub fn line(&self) -> String {
        let (c, m) = (&self.card, &self.computer);
        format!(
            "serial {} computer {} customer {} member {} role {} end {} cert_end {} key {} ca {} owner {}",
            c.serial, m.id, m.customer, m.member, m.role, m.end, c.cert_end, c.key, c.ca, m.owner
        )
    }
}

fn read(at: &At, name: &str) -> Option<String> {
    (at.cards.read_policy)(&at.cards.etc.join(name), at.cards.owner_uid, LIST_MAX)
}

/// Every other card's connection key; a file that is not a card stops it (it might be the one).
fn key_on_another(at: &At, serial: &str, key: &str) -> Result<bool, &'static str> {
    let dir = std::fs::read_dir(at.cards.etc.join("cards")).map_err(|_| "cards_unread")?;
    let mut found = false;
    for e in dir {
        let name = e.map_err(|_| "cards_unread")?.file_name();
        let name = name.to_str().ok_or("cards_unread")?;
        // a write cut short leaves its temporary name
        if name == serial || (name.starts_with('.') && name.ends_with(".new")) {
            continue;
        }
        found |= at.cards.card(name).ok_or("cards_unread")?.key == key;
    }
    Ok(found)
}

/// Every look; nothing is written. `fresh` gives a new computer's id.
pub fn plan(
    at: &At,
    ask: &Ask,
    cert: &Cert,
    now: u64,
    fresh: impl FnOnce() -> Option<String>,
) -> Result<Made, &'static str> {
    let serial = gate::serial_code(&cert.key_id).ok_or("cert_without_serial")?;
    if cert.valid_after > now || cert.valid_before <= now {
        return Err("cert_not_valid_now");
    }
    if cert.valid_before - cert.valid_after > gate::MAX_LIFE {
        return Err("cert_too_long");
    }
    // one principal, this customer's: the role is the certificate's, not the sheet's
    let [principal] = &cert.principals[..] else {
        return Err("cert_principals");
    };
    let role = principal
        .strip_prefix("ez2:")
        .and_then(|p| p.strip_prefix(ask.customer.as_str()))
        .and_then(|p| p.strip_prefix(':'))
        .filter(|r| gate::ROLES.contains(r))
        .ok_or("cert_principals")?;
    let tenant = at.cards.tenant(&ask.customer).ok_or("tenant_unread")?;
    let (roles, _) = cards::member(&at.cards, &tenant, &ask.member)?;
    if Role::parse(role).is_none_or(|r| !roles.contains(&r)) {
        return Err("member_without_the_role");
    }
    // the row as the signature check reads it, hash and all
    let owner = proof::owner_row(serial, &ask.owner).ok_or("owner_key")?;
    let hash = proof::owner_hash(&owner, serial).ok_or("owner_key")?;
    let (id, has) = match &ask.computer {
        None => (fresh().ok_or("no_random")?, None),
        Some(id) => {
            let c = at.cards.computer(id).ok_or("computer_unknown")?;
            let same = c.customer == ask.customer
                && c.member == ask.member
                && c.role == role
                && c.owner == hash;
            if !same {
                return Err("computer_of_another");
            }
            // an ended computer is a new one, with a new key; except the very same card again
            if c.end <= now {
                return Err("computer_ended");
            }
            (id.clone(), Some(c.end))
        }
    };
    if ask.computer.is_none() && at.cards.etc.join("computers").join(&id).exists() {
        return Err("no_random");
    }
    cards::end_ok(ask.end, now, cert.valid_before, has)?;
    let stopped = stoplist::read(&at.cards.stopped).map_err(stoplist::Bad::word)?;
    if stopped.serial(serial) || stopped.key(&cert.key_fp) || stopped.computer(&id) {
        return Err("card_was_stopped");
    }
    if stopped.member(&tenant, &ask.member) {
        return Err("member_stopped");
    }
    if key_on_another(at, serial, &cert.key_fp)? {
        return Err("key_on_another_card");
    }
    Ok(Made {
        card: Card {
            serial: serial.to_owned(),
            computer: id.clone(),
            key: cert.key_fp.clone(),
            ca: cert.ca_fp.clone(),
            cert_end: cert.valid_before,
        },
        computer: Computer {
            id,
            customer: ask.customer.clone(),
            member: ask.member.clone(),
            role: role.to_owned(),
            owner: hash,
            end: ask.end,
        },
        owner_row: owner,
        ca_line: format!("{} ez2-card-{serial}", cert.ca_line),
    })
}

/// One of root's files as it was, to be put back; `None`: it was not there.
struct Undo {
    folder: std::path::PathBuf,
    name: String,
    before: Option<String>,
}

impl Undo {
    fn back(&self) -> bool {
        let p = self.folder.join(&self.name);
        match &self.before {
            Some(t) => {
                replace(&self.folder, &self.name, t, 0o644).is_ok()
                    && std::fs::read_to_string(&p).is_ok_and(|r| r == *t)
            }
            None => {
                let _ = std::fs::remove_file(&p);
                std::fs::symlink_metadata(&p).is_err()
            }
        }
    }
}

/// `folder/name` = `text`, read back the way it will be read; what was there goes into `undo`.
fn put(
    at: &At,
    undo: &mut Vec<Undo>,
    folder: &str,
    name: &str,
    text: &str,
) -> Result<(), &'static str> {
    let dir = if folder.is_empty() {
        at.cards.etc.to_path_buf()
    } else {
        at.cards.etc.join(folder)
    };
    let path = dir.join(name);
    let get = || (at.cards.read_policy)(&path, at.cards.owner_uid, LIST_MAX);
    let before = match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // there, but not to be read: not ours to write over
        _ => Some(get().ok_or("unread")?),
    };
    if before.as_deref() == Some(text) {
        return Ok(());
    }
    undo.push(Undo {
        folder: dir.clone(),
        name: name.to_owned(),
        before,
    });
    replace(&dir, name, text, 0o644).map_err(|_| "unwritten")?;
    (get().as_deref() == Some(text))
        .then_some(())
        .ok_or("unwritten")
}

/// A list file with `line` added; the lines already there are kept as they are.
fn with_line(old: Option<String>, line: &str) -> Result<String, &'static str> {
    let old = old.unwrap_or_default();
    if !old.is_empty() && !old.ends_with('\n') {
        return Err("no_line_end");
    }
    Ok(format!("{old}{line}\n"))
}

/// Why it stopped, and whether everything this run made is out again.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed {
    pub at: &'static str,
    pub why: &'static str,
    pub undone: bool,
}

/// Writes what [`plan`] made, under the host lock.
pub fn apply(at: &At, made: &Made, bind: &dyn Bind) -> Result<(), Failed> {
    let (c, m) = (&made.card, &made.computer);
    let mut undo = Vec::new();
    let mut bound = false;
    let mut steps = || -> Result<(), (&'static str, &'static str)> {
        put(at, &mut undo, "computers", &m.id, &m.text()).map_err(|w| ("computer", w))?;
        // a card's file is never changed
        let path = at.cards.etc.join("cards").join(&c.serial);
        if std::fs::symlink_metadata(&path).is_ok() && at.cards.card(&c.serial).as_ref() != Some(c)
        {
            return Err(("card", "another_card_there"));
        }
        put(at, &mut undo, "cards", &c.serial, &c.text()).map_err(|w| ("card", w))?;
        let owners = read(at, &format!("owners/{}", m.customer));
        let row = made.owner_row.trim_end();
        let has = owners.as_deref().and_then(|t| {
            t.lines()
                .find(|l| l.split(' ').next() == Some(c.serial.as_str()))
        });
        match has {
            Some(l) if l == row => {}
            Some(_) => return Err(("owner", "another_row_there")),
            None => {
                let text = with_line(owners, row).map_err(|w| ("owner", w))?;
                if proof::owner_hash(&text, &c.serial).as_ref() != Some(&m.owner) {
                    return Err(("owner", "owner_file"));
                }
                put(at, &mut undo, "owners", &m.customer, &text).map_err(|w| ("owner", w))?;
            }
        }
        match bind.look(&c.serial, &c.key) {
            Bound::Same => {}
            Bound::No => return Err(("binding", "another_key_bound")),
            Bound::Free => {
                bound = true;
                if !bind.bind(&c.serial, &c.key) || bind.look(&c.serial, &c.key) != Bound::Same {
                    return Err(("binding", "unwritten"));
                }
            }
        }
        // last: from here on sshd takes the certificate
        let ca = read(at, CA_FILE).ok_or(("ca", "unread"))?;
        let key = |l: &str| l.split(' ').nth(1).map(str::to_owned);
        if !ca.lines().any(|l| key(l) == key(&made.ca_line)) {
            let text = with_line(Some(ca), &made.ca_line).map_err(|w| ("ca", w))?;
            put(at, &mut undo, "", CA_FILE, &text).map_err(|w| ("ca", w))?;
        }
        Ok(())
    };
    let Err((step, why)) = steps() else {
        return Ok(());
    };
    // the way back starts with what sshd looks at; every one is tried
    let mut undone = true;
    let ca_first = undo.iter().rev();
    let mut unbound = !bound;
    for u in ca_first {
        if u.name != CA_FILE && !unbound {
            undone &= bind.unbind(&c.serial, &c.key);
            unbound = true;
        }
        undone &= u.back();
    }
    if !unbound {
        undone &= bind.unbind(&c.serial, &c.key);
    }
    Err(Failed {
        at: step,
        why,
        undone,
    })
}

/// Moves a computer's end later, under the host lock: `from` must be what it is now (an answer to
/// an earlier state is not carried out twice), it must not have ended or been stopped, and the new
/// one stays inside its newest card.
pub fn extend(at: &At, id: &str, from: u64, to: u64, now: u64) -> Result<Computer, &'static str> {
    let mut c = at.cards.computer(id).ok_or("computer_unknown")?;
    if c.end != from {
        return Err("end_changed");
    }
    if c.end <= now {
        return Err("computer_ended");
    }
    let newest = newest_card(at, id, now)?;
    cards::end_ok(to, now, newest, Some(from))?;
    if to == from {
        return Err("end_same");
    }
    c.end = to;
    let mut undo = Vec::new();
    put(at, &mut undo, "computers", id, &c.text()).map_err(|w| {
        if undo.iter().all(Undo::back) {
            w
        } else {
            "half_written"
        }
    })?;
    Ok(c)
}

/// The latest end of the cards of `id` that were not stopped; the computer itself, its member and
/// those cards are asked the stopped list first.
fn newest_card(at: &At, id: &str, now: u64) -> Result<u64, &'static str> {
    let mut newest = None;
    for e in std::fs::read_dir(at.cards.etc.join("cards")).map_err(|_| "cards_unread")? {
        let name = e.map_err(|_| "cards_unread")?.file_name();
        let name = name.to_str().ok_or("cards_unread")?;
        if name.starts_with('.') && name.ends_with(".new") {
            continue;
        }
        let card = at.cards.card(name).ok_or("cards_unread")?;
        if card.computer != id {
            continue;
        }
        let customer = at.cards.computer(id).ok_or("computer_unknown")?.customer;
        match cards::who_planned(&at.cards, name, &customer, now) {
            Ok(_) => newest = newest.max(Some(card.cert_end)),
            // another card of the same computer may be gone; the computer may not
            Err("serial_stopped" | "key_stopped" | "card_ended") => {}
            Err(why) => return Err(why),
        }
    }
    newest.ok_or("no_live_card")
}

// ------------------------------------------------------------------ the host

/// The gate's account, through this same program run as it.
struct HostBind {
    uid: u32,
    gid: u32,
}

impl HostBind {
    fn run(&self, word: &str, serial: &str, key: &str) -> bool {
        use std::os::unix::process::CommandExt;
        std::env::current_exe().is_ok_and(|exe| {
            std::process::Command::new(exe)
                .args(["card-bind", word, serial, key])
                .env_clear()
                .current_dir("/")
                .uid(self.uid)
                .gid(self.gid)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }
}

impl Bind for HostBind {
    fn look(&self, serial: &str, key: &str) -> Bound {
        Serials::live(self.uid).look(serial, key)
    }
    fn bind(&self, serial: &str, key: &str) -> bool {
        self.run("add", serial, key)
    }
    fn unbind(&self, serial: &str, key: &str) -> bool {
        self.run("remove", serial, key)
    }
}

/// `card-bind add|remove <serial> <key>`: run by `card-register` as the gate's account.
pub fn bind_cmd(args: &[String]) -> Result<u8, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let [word, serial, key] = words[..] else {
        return Err("card-bind add|remove <serial> <key>".to_owned());
    };
    // /proc/self belongs to the account this runs as (the gate finds its own the same way)
    let me = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self")
            .map_err(|e| e.to_string())?
            .uid()
    };
    let book = Serials::live(me);
    Ok(u8::from(!bind_in(&book, word, serial, key)))
}

fn bind_in(book: &Serials, word: &str, serial: &str, key: &str) -> bool {
    if !gate::hex_code(serial) {
        return false;
    }
    match word {
        "add" => book.bind(serial, key) == Bound::Same,
        // only the one that names this key
        "remove" => match book.look(serial, key) {
            Bound::Same => {
                std::fs::remove_file(book.dir.join(serial)).is_ok()
                    && book.look(serial, key) == Bound::Free
            }
            Bound::Free => true,
            Bound::No => false,
        },
        _ => false,
    }
}

fn parse(args: &[String]) -> Option<(String, Ask, bool)> {
    let mut flags = std::collections::BTreeMap::new();
    let mut apply = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--apply" && !apply {
            apply = true;
            continue;
        }
        let name = a
            .strip_prefix("--")
            .filter(|n| ["cert", "customer", "member", "owner", "end", "computer"].contains(n))?;
        if flags.insert(name, it.next()?.clone()).is_some() {
            return None;
        }
    }
    let cert = flags.remove("cert")?;
    let ask = Ask {
        customer: flags.remove("customer")?,
        member: flags.remove("member")?,
        owner: flags.remove("owner")?,
        end: flags.remove("end")?.parse().ok()?,
        computer: flags.remove("computer"),
    };
    Some((cert, ask, apply))
}

/// The certificate file as `ssh-keygen` writes it: one line, type and base64 first.
fn cert_file(path: &Path) -> Option<Cert> {
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.len() > 16 * 1024 {
        return None;
    }
    let t = std::fs::read_to_string(path).ok()?;
    let line = t.strip_suffix('\n').unwrap_or(&t);
    if line.contains('\n') {
        return None;
    }
    gate::cert_of(&format!("publickey {line}"))
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    use std::os::unix::fs::MetadataExt;
    let (path, ask, go) = parse(args).ok_or("card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> [--computer c-…] [--apply]")?;
    let cert = cert_file(Path::new(&path)).ok_or("the certificate could not be read")?;
    let store = std::fs::symlink_metadata(crate::site_operation_dispatch::STORE)
        .map_err(|e| e.to_string())?;
    let uid = crate::site_operation_worker::store_uid()?;
    let at = crate::cardcall::host(uid);
    let bind = HostBind {
        uid,
        gid: store.gid(),
    };
    let now = crate::probe::unix_now;
    let fresh = || {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).ok()?;
        Some(format!("c-{}", crate::site_operation_dispatch::hex(&b)))
    };
    if !go {
        let made = plan(&at, &ask, &cert, now(), fresh).map_err(|w| format!("refused: {w}"))?;
        println!("PLAN {}", made.line());
        return Ok(0);
    }
    let paths = crate::opstore::LockPaths::host()?;
    let op = crate::opstore::op_id(now(), crate::opstore::random4()?);
    let pid = std::process::id();
    crate::site_archive::lock_at(&paths, &op, pid, &mut crate::sitecreaterun::pause)
        .map_err(|w| format!("refused: {w}"))?;
    let end = plan(&at, &ask, &cert, now(), fresh)
        .map_err(|w| format!("refused: {w}; nothing was written"))
        .and_then(|made| match apply(&at, &made, &bind) {
            Ok(()) => Ok(made),
            Err(f) => Err(format!(
                "failed at {}: {}; {}",
                f.at,
                f.why,
                if f.undone {
                    "what was written is out again"
                } else {
                    "NOT ALL OUT AGAIN: a person looks"
                }
            )),
        });
    let released = crate::opstore::release(&paths, &op, pid);
    let made = end?;
    println!("REGISTERED {}", made.line());
    released.map(|()| 0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::cardcall::tests::{owner_point, Host, NOW};
    use crate::stoplist::tests::{FP_A, FP_B};
    use crate::stoplist::Kind;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::fs;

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
            computer: None,
        }
    }

    fn fresh() -> Option<String> {
        Some(ID.to_owned())
    }

    /// The gate's book in memory; `broken` takes no new line, `stuck` gives none back.
    #[derive(Default)]
    struct Book {
        lines: RefCell<BTreeMap<String, String>>,
        broken: bool,
        stuck: bool,
    }

    impl Bind for Book {
        fn look(&self, s: &str, k: &str) -> Bound {
            match self.lines.borrow().get(s) {
                None => Bound::Free,
                Some(x) if x == k => Bound::Same,
                Some(_) => Bound::No,
            }
        }
        fn bind(&self, s: &str, k: &str) -> bool {
            if !self.broken {
                self.lines.borrow_mut().insert(s.into(), k.into());
            }
            !self.broken
        }
        fn unbind(&self, s: &str, _: &str) -> bool {
            if !self.stuck {
                self.lines.borrow_mut().remove(s);
            }
            !self.stuck
        }
    }

    fn host() -> Host {
        let h = Host::new();
        h.owner_key(1);
        h.write("ez2/ca.pub", "ssh-ed25519 QUFB old one\n");
        h
    }

    /// Every file under `ez2`, as it is.
    fn files(h: &Host) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for d in ["", "cards", "computers", "owners"] {
            for e in fs::read_dir(h.0 .0.join("ez2").join(d)).unwrap() {
                let p = e.unwrap().path();
                if p.is_file() {
                    let t = fs::read_to_string(&p).unwrap();
                    out.insert(p.display().to_string(), t);
                }
            }
        }
        out
    }

    fn planned(h: &Host, a: &Ask, c: &Cert) -> Result<Made, &'static str> {
        h.with(|at| plan(at, a, c, NOW, fresh))
    }

    #[test]
    fn all_five_are_written_and_the_card_comes_in() {
        let h = host();
        let book = Book::default();
        let before = files(&h);
        let made = planned(&h, &ask(), &cert()).unwrap();
        assert_eq!(files(&h), before, "reason: plan_writes_nothing");
        h.with(|at| apply(at, &made, &book)).unwrap();
        let who = h
            .with(|at| cards::who_planned(&at.cards, NEW, "acmetrade", NOW))
            .unwrap();
        assert_eq!((who.computer.id.as_str(), who.card.key.as_str()), (ID, KEY));
        assert_eq!(
            fs::read_to_string(h.0 .0.join("ez2/ca.pub")).unwrap(),
            format!("ssh-ed25519 QUFB old one\nssh-ed25519 QkJC ez2-card-{NEW}\n")
        );
        let p = crate::cardcall::Planned {
            customer: "acmetrade".into(),
            serial: NEW.into(),
            code: None,
            signed: true,
        };
        assert_eq!(h.with(|at| crate::cardcall::planned(at, &p, NOW)), Ok(()));
        assert_eq!(book.look(NEW, KEY), Bound::Same);
        // the same again changes nothing
        let after = files(&h);
        let again = Ask {
            computer: Some(ID.into()),
            ..ask()
        };
        let made = planned(&h, &again, &cert()).unwrap();
        h.with(|at| apply(at, &made, &book)).unwrap();
        assert_eq!(files(&h), after, "reason: again");
    }

    /// Whatever fails, what this run made is out again and what was there is as it was.
    #[test]
    fn a_step_that_fails_leaves_nothing_behind() {
        let h = host();
        let made = planned(&h, &ask(), &cert()).unwrap();
        let before = files(&h);
        let broken = Book {
            broken: true,
            ..Book::default()
        };
        let f = h.with(|at| apply(at, &made, &broken)).unwrap_err();
        assert_eq!((f.at, f.undone), ("binding", true));
        assert_eq!(files(&h), before, "reason: binding");
        // ca.pub without its last line end: a line added there would spoil the one before
        h.write("ez2/ca.pub", "ssh-ed25519 QUFB old one");
        let before = files(&h);
        let book = Book::default();
        let f = h.with(|at| apply(at, &made, &book)).unwrap_err();
        assert_eq!((f.at, f.why, f.undone), ("ca", "no_line_end", true));
        assert_eq!(files(&h), before, "reason: ca");
        assert!(book.lines.borrow().is_empty(), "reason: unbound");
        // a binding that stays is said
        let stuck = Book {
            stuck: true,
            ..Book::default()
        };
        assert!(!h.with(|at| apply(at, &made, &stuck)).unwrap_err().undone);
    }

    /// Another's row, card or binding under this serial is not written over.
    #[test]
    fn what_is_there_and_differs_stops_it() {
        let h = host();
        let made = planned(&h, &ask(), &cert()).unwrap();
        let book = Book::default();
        book.bind(NEW, FP_A);
        let before = files(&h);
        let f = h.with(|at| apply(at, &made, &book)).unwrap_err();
        assert_eq!((f.at, f.why), ("binding", "another_key_bound"));
        assert_eq!((files(&h), book.look(NEW, FP_A)), (before, Bound::Same));
        let mut other = made.card.clone();
        other.cert_end += 1;
        h.write(&format!("ez2/cards/{NEW}"), &other.text());
        let before = files(&h);
        let f = h.with(|at| apply(at, &made, &Book::default())).unwrap_err();
        assert_eq!((f.at, f.undone), ("card", true));
        assert_eq!(files(&h), before, "reason: card_kept");
    }

    #[test]
    fn what_may_not_be_registered() {
        let h = host();
        let c = cert();
        let no = |a: &Ask, c: &Cert, word: &str| {
            assert_eq!(planned(&h, a, c), Err(word).map_err(leak), "reason: {word}");
        };
        fn leak(s: &str) -> &'static str {
            Box::leak(s.to_owned().into_boxed_str())
        }
        let with = |f: &dyn Fn(&mut Cert)| {
            let mut x = c.clone();
            f(&mut x);
            x
        };
        // the connection key of a card that is there
        no(
            &ask(),
            &with(&|x| x.key_fp = FP_A.into()),
            "key_on_another_card",
        );
        no(
            &ask(),
            &with(&|x| x.key_id = "mac".into()),
            "cert_without_serial",
        );
        no(
            &ask(),
            &with(&|x| x.valid_before = NOW),
            "cert_not_valid_now",
        );
        no(
            &ask(),
            &with(&|x| x.valid_after = NOW + 1),
            "cert_not_valid_now",
        );
        no(
            &ask(),
            &with(&|x| x.valid_before = x.valid_after + gate::MAX_LIFE + 1),
            "cert_too_long",
        );
        for p in [
            vec![],
            vec!["ez2:other:owner".to_owned()],
            vec!["ez2:acmetrade:root".to_owned()],
            vec!["ez2:acmetrade:owner".to_owned(), "root".to_owned()],
        ] {
            no(
                &ask(),
                &with(&|x| x.principals.clone_from(&p)),
                "cert_principals",
            );
        }
        no(
            &ask(),
            &with(&|x| x.principals = vec!["ez2:acmetrade:editor".into()]),
            "member_without_the_role",
        );
        let a = |f: &dyn Fn(&mut Ask)| {
            let mut x = ask();
            f(&mut x);
            x
        };
        no(&a(&|x| x.member = "m-09".into()), &c, "member_unknown");
        no(&a(&|x| x.owner = "QUFB".into()), &c, "owner_key");
        no(&a(&|x| x.end = NOW + 9001), &c, "end_after_card");
        no(
            &a(&|x| x.computer = Some(ID.into())),
            &c,
            "computer_unknown",
        );
        // another owner key than that computer's
        no(
            &a(&|x| x.computer = Some("c-00000000000000aa".into())),
            &c,
            "computer_of_another",
        );
        fs::write(h.0 .0.join("ez2/cards/00000000000000ee"), "?").unwrap();
        no(&ask(), &c, "cards_unread");
        fs::remove_file(h.0 .0.join("ez2/cards/00000000000000ee")).unwrap();
        // once stopped, never again: the key alone is enough
        h.with(|at| {
            let what = [(Kind::Key, KEY.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        no(&ask(), &c, "card_was_stopped");
    }

    #[test]
    fn an_end_moves_once_from_what_it_was() {
        let h = host();
        let id = "c-00000000000000aa";
        let go = |from, to, now| h.with(|at| extend(at, id, from, to, now)).map(|c| c.end);
        assert_eq!(go(NOW + 500, NOW + 900, NOW), Ok(NOW + 900));
        // the same answer again
        assert_eq!(go(NOW + 500, NOW + 900, NOW), Err("end_changed"));
        assert_eq!(go(NOW + 900, NOW + 900, NOW), Err("end_same"));
        assert_eq!(go(NOW + 900, NOW + 800, NOW), Err("end_sooner"));
        assert_eq!(go(NOW + 900, NOW + 1001, NOW), Err("end_after_card"));
        assert_eq!(go(NOW + 900, NOW + 1000, NOW + 900), Err("computer_ended"));
        assert_eq!(
            h.with(|at| at.cards.computer(id)).unwrap().end,
            NOW + 900,
            "reason: unchanged"
        );
        h.with(|at| {
            let what = [(Kind::Computer, id.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        assert_eq!(go(NOW + 900, NOW + 1000, NOW), Err("computer_stopped"));
    }

    #[test]
    fn the_command_line_is_read_whole_or_not() {
        let v = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let good = "--cert /c --customer a --member m --owner o --end 5";
        let (cert, a, go) = parse(&v(good)).unwrap();
        assert_eq!(
            (cert.as_str(), a.end, a.computer, go),
            ("/c", 5, None, false)
        );
        assert!(parse(&v(&format!("{good} --apply"))).unwrap().2);
        for bad in [
            "--apply",
            "--cert /c --customer a --member m --owner o",
            "--cert /c --customer a --member m --owner o --end x",
            "--cert /c --cert /d --customer a --member m --owner o --end 5",
            "--cert /c --customer a --member m --owner o --end 5 --role owner",
            "--cert /c --customer a --member m --owner o --end 5 --apply --apply",
            "--cert /c --customer a --member m --owner o --end 5 --computer",
        ] {
            assert!(parse(&v(bad)).is_none(), "reason: {bad}");
        }
    }
}
