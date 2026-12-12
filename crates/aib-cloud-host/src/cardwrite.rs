// SPDX-License-Identifier: Apache-2.0
//! Registering a host card in one go, and moving a computer's end later (DESIGN-gate-roster r5 §4,
//! §5). Run by an approved sheet, as root:
//!
//! ```text
//! aib-cloud-host card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> --expect-key SHA256:… --expect-ca SHA256:… [--computer c-…] [--apply]
//! ```
//! Five things make a card: the computer's file, the card's file, the owner key's row, the gate's
//! binding and the signing key's line in `ca.pub`. They are written in that order, what sshd
//! looks at last, so nothing half made lets anyone in; each is read back, and when one fails the
//! ones this run made are taken out again. One that is already there exactly as it would be
//! written is kept; one that is there and differs stops it.
//!
//! Serial, connection key, signing key, end and principal are read out of the certificate, never
//! typed. Nothing here proves who signed it, and its signing key goes into `ca.pub`: so the sheet
//! says both fingerprints (the connection key's is the one read out over the telephone), the file
//! must be root's in root's folders, and a certificate with others is refused.
//! Cut short and run again, it goes on with the computer its card's file names.
//!
//! A connection key that is on another card, or was ever stopped, is not taken: a new card
//! is a new key. One narrow exception, the weekly renewal (afb95 DECISION-DRAFT-keys-pq r2, PLAN
//! ez2host-key-per-customer r2): the one other card with this key is on this very computer (so the
//! same customer, member, role and owner key), ends before the new one and was not stopped (but by
//! this very renewal, cut short: `renewed-by-<new serial>`). Then this run renews it:
//! first the old serial is stopped (the list only grows, so that is never taken back), then its file
//! is moved out of `cards/` to `.<serial>.renewed`, and only then is the new card written. At no
//! time are there two live cards with one key; cut short after the stop, the old card stays
//! stopped and the same sheet again writes the new one. Anything else is still
//! `key_on_another_card`. Without `--apply` everything is looked at and nothing is written.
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

/// The largest `ca.pub`, card or computer file read.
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
    /// The certificate's connection key and signing key, as the sheet says them.
    pub expect_key: String,
    pub expect_ca: String,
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
    /// The serial of the card this one renews: stopped and moved out first.
    retire: Option<String>,
    /// When it was planned: the time on the stopped list's line.
    now: u64,
}

impl Made {
    pub fn line(&self) -> String {
        let (c, m) = (&self.card, &self.computer);
        let line = format!(
            "serial {} computer {} customer {} member {} role {} end {} cert_end {} key {} ca {} owner {}",
            c.serial, m.id, m.customer, m.member, m.role, m.end, c.cert_end, c.key, c.ca, m.owner
        );
        match &self.retire {
            Some(old) => format!("{line} renews {old}"),
            None => line,
        }
    }
}

/// The longest `folder` file anybody who needs it reads.
fn most(folder: &str) -> usize {
    if folder == "owners" {
        proof::OWNER_FILE_MAX
    } else {
        LIST_MAX
    }
}

fn read(at: &At, folder: &str, name: &str) -> Option<String> {
    let path = at.cards.etc.join(folder).join(name);
    (at.cards.read_policy)(&path, at.cards.owner_uid, most(folder))
}

/// The owner file with `row` in it: `None` when it is there already.
fn owners_with(
    at: &At,
    customer: &str,
    serial: &str,
    row: &str,
) -> Result<Option<String>, &'static str> {
    let path = at.cards.etc.join("owners").join(customer);
    let old = match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => Some(read(at, "owners", customer).ok_or("owner_file_unread")?),
    };
    let has = old
        .as_deref()
        .and_then(|t| t.lines().find(|l| l.split(' ').next() == Some(serial)));
    match has {
        Some(l) if l == row => return Ok(None),
        Some(_) => return Err("another_row_there"),
        None => {}
    }
    let text = with_line(old, row)?;
    if text.len() > proof::OWNER_FILE_MAX {
        return Err("owner_file_full");
    }
    Ok(Some(text))
}

/// The card in `cards/<name>`; one that does not read is named to root, who has to look at it.
fn card_named(at: &At, name: &str) -> Result<Card, &'static str> {
    at.cards.card(name).ok_or_else(|| {
        eprintln!("not a card: {:?}", at.cards.etc.join("cards").join(name));
        "cards_unread"
    })
}

/// A name in `cards/` that is no card: a write cut short leaves its temporary name, and a renewed
/// card is moved aside under its own.
fn set_aside(name: &str) -> bool {
    name.starts_with('.') && (name.ends_with(".new") || name.ends_with(RENEWED))
}

const RENEWED: &str = ".renewed";

/// The reason on the stopped list's line for the card a renewal retires.
fn renewed_by(serial: &str) -> String {
    format!("renewed-by-{serial}")
}

/// Every other card with this connection key; a file that is not a card stops it (it might be one).
fn key_on_another(at: &At, serial: &str, key: &str) -> Result<Vec<Card>, &'static str> {
    let dir = std::fs::read_dir(at.cards.etc.join("cards")).map_err(|_| "cards_unread")?;
    let mut found = Vec::new();
    for e in dir {
        let name = e.map_err(|_| "cards_unread")?.file_name();
        let name = name.to_str().ok_or("cards_unread")?;
        if name == serial || set_aside(name) {
            continue;
        }
        let card = card_named(at, name)?;
        if card.key == key {
            found.push(card);
        }
    }
    Ok(found)
}

/// The card this one renews, if any: the only other card with its key, on the very computer this
/// card goes to (`id`: a computer that was there is this customer's, member's, role's and owner
/// key's, checked above; a new one's id is on no card), ending before this one. No other card:
/// `None`. Anything else is refused.
fn renews(others: &[Card], id: &str, cert_end: u64) -> Result<Option<String>, &'static str> {
    match others {
        [] => Ok(None),
        [old] if old.computer == id && old.cert_end < cert_end => Ok(Some(old.serial.clone())),
        _ => Err("key_on_another_card"),
    }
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
    if cert.key_fp != ask.expect_key {
        return Err("not_the_key_said");
    }
    if cert.ca_fp != ask.expect_ca {
        return Err("not_the_ca_said");
    }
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
    // looked at before the first file is written: a full one would stop every signature
    owners_with(at, &ask.customer, serial, owner.trim_end())?;
    // this very card's file is there: a run before this one was cut short, its computer goes on
    let begun = at
        .cards
        .card(serial)
        .filter(|c| (&c.key, &c.ca, c.cert_end) == (&cert.key_fp, &cert.ca_fp, cert.valid_before));
    let again = begun.is_some();
    let computer = ask.computer.clone().or(begun.map(|c| c.computer));
    let (id, has) = match &computer {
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
            // an ended computer does not come back, not with the very same card either: it is a
            // new one, with a new key
            if c.end <= now {
                return Err("computer_ended");
            }
            // the same card once more moves no end: that is `extend`'s, which is told the old one
            if again && c.end != ask.end {
                return Err("end_differs");
            }
            (id.clone(), Some(c.end))
        }
    };
    if computer.is_none() && at.cards.etc.join("computers").join(&id).exists() {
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
    let others = key_on_another(at, serial, &cert.key_fp)?;
    let retire = renews(&others, &id, cert.valid_before)?;
    // a card stopped for any other reason is not renewed (afb95 M1 on fe0f8913a3): `stop card`
    // leaves its file and key, so only this very renewal's own stop, cut short, goes on
    if let Some(old) = &retire {
        let ours = renewed_by(serial);
        let stopped_else = |r: &stoplist::Row| {
            r.kind == stoplist::Kind::Serial && r.value == *old && r.why != ours
        };
        if stopped.rows().iter().any(stopped_else) {
            return Err("renews_a_stopped_card");
        }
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
        retire,
        now,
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
    let get = || read(at, folder, name);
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
    let cards_dir = at.cards.etc.join("cards");
    let aside = |old: &str| cards_dir.join(format!(".{old}{RENEWED}"));
    let (mut moved, mut old_unbound) = (false, false);
    let mut steps = || -> Result<(), (&'static str, &'static str)> {
        // a renewal: the old card is stopped before anything else (the list only grows, so a stop
        // is never taken back), then moved out of `cards/`; only then is the new one written
        if let Some(old) = &made.retire {
            let why = renewed_by(&c.serial);
            let what = [(stoplist::Kind::Serial, old.clone())];
            let after = stoplist::add(&at.cards.stopped, made.now, &what, &why)
                .map_err(|_| ("retire", "unstopped"))?;
            if !after.serial(old) {
                return Err(("retire", "unstopped"));
            }
            std::fs::rename(cards_dir.join(old), aside(old)).map_err(|_| ("retire", "unmoved"))?;
            moved = true;
            // the gate's binding of the old serial goes too: a binding with no card is what
            // `card-check --all` counts bad (aeb5c L1 on fe0f8913a3); another key's stays
            if bind.look(old, &c.key) == Bound::Same {
                old_unbound = true;
                if !bind.unbind(old, &c.key) || bind.look(old, &c.key) != Bound::Free {
                    return Err(("retire", "unbound"));
                }
            }
        }
        put(at, &mut undo, "computers", &m.id, &m.text()).map_err(|w| ("computer", w))?;
        // a card's file is never changed
        let path = at.cards.etc.join("cards").join(&c.serial);
        if std::fs::symlink_metadata(&path).is_ok() && at.cards.card(&c.serial).as_ref() != Some(c)
        {
            return Err(("card", "another_card_there"));
        }
        put(at, &mut undo, "cards", &c.serial, &c.text()).map_err(|w| ("card", w))?;
        let row = made.owner_row.trim_end();
        let owners = owners_with(at, &m.customer, &c.serial, row).map_err(|w| ("owner", w))?;
        if let Some(text) = owners {
            if proof::owner_hash(&text, &c.serial).as_ref() != Some(&m.owner) {
                return Err(("owner", "owner_file"));
            }
            put(at, &mut undo, "owners", &m.customer, &text).map_err(|w| ("owner", w))?;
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
        let ca = read(at, "", CA_FILE).ok_or(("ca", "unread"))?;
        let key = |l: &str| l.split(' ').nth(1).map(str::to_owned);
        let there = |l: &str| !l.starts_with('#') && key(l) == key(&made.ca_line);
        if !ca.lines().any(there) {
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
    // the old card comes back, stopped: its key stays on a card, so no other may take it, and the
    // same sheet once more finishes the renewal
    if let (true, Some(old)) = (old_unbound, &made.retire) {
        undone &= bind.look(old, &c.key) == Bound::Same
            || (bind.bind(old, &c.key) && bind.look(old, &c.key) == Bound::Same);
    }
    if let (true, Some(old)) = (moved, &made.retire) {
        let back = cards_dir.join(old);
        undone &= std::fs::rename(aside(old), &back).is_ok() && at.cards.card(old).is_some();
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
        if set_aside(name) {
            continue;
        }
        let card = card_named(at, name)?;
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

/// The gate's account as `card-register` reaches it; `stop card` takes a binding out the same way.
pub(crate) fn host_bind() -> Result<Box<dyn Bind>, String> {
    use std::os::unix::fs::MetadataExt;
    let store = std::fs::symlink_metadata(crate::site_operation_dispatch::STORE)
        .map_err(|e| e.to_string())?;
    let uid = crate::site_operation_worker::store_uid()?;
    Ok(Box::new(HostBind {
        uid,
        gid: store.gid(),
    }))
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

const FLAGS: [&str; 8] = [
    "cert",
    "customer",
    "member",
    "owner",
    "end",
    "expect-key",
    "expect-ca",
    "computer",
];

pub(crate) fn parse(args: &[String]) -> Option<(String, Ask, bool)> {
    let mut flags = std::collections::BTreeMap::new();
    let mut apply = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--apply" && !apply {
            apply = true;
            continue;
        }
        let name = a.strip_prefix("--").filter(|n| FLAGS.contains(n))?;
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
        expect_key: flags.remove("expect-key")?,
        expect_ca: flags.remove("expect-ca")?,
        computer: flags.remove("computer"),
    };
    Some((cert, ask, apply))
}

/// The certificate file as `ssh-keygen` writes it: one line, type and base64 first. Only
/// `owner_uid` may have written it, and its folders (an absolute path, so never `/tmp`).
pub(crate) fn cert_file(path: &Path, owner_uid: u32) -> Option<Cert> {
    let t = proof::read_host_policy(path, owner_uid, 16 * 1024)?;
    let line = t.strip_suffix('\n').unwrap_or(&t);
    if line.contains('\n') {
        return None;
    }
    gate::cert_of(&format!("publickey {line}"))
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    use std::os::unix::fs::MetadataExt;
    let (path, ask, go) = parse(args).ok_or("card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> --expect-key SHA256:… --expect-ca SHA256:… [--computer c-…] [--apply]")?;
    let cert = cert_file(Path::new(&path), 0)
        .ok_or("the certificate could not be read (an absolute path, root's alone)")?;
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
                "failed at {}: {}; {}{}",
                f.at,
                f.why,
                if f.undone {
                    "what was written is out again"
                } else {
                    "NOT ALL OUT AGAIN: a person looks"
                },
                // a stop is never taken back: the old card may stay stopped
                match &made.retire {
                    Some(old) => format!(
                        "; the card it renews, {old}, may stay stopped: the same sheet again finishes it"
                    ),
                    None => String::new(),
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
    use crate::cardcall::tests::{owner_point, Host, NOW, SERIAL};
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
            expect_key: KEY.into(),
            expect_ca: FP_B.into(),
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
            member: None,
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

    /// sshd does not read a line that is commented out: it is not the signing key being there.
    #[test]
    fn a_signing_key_commented_out_is_written_again() {
        let h = host();
        h.write("ez2/ca.pub", "#ssh-ed25519 QkJC taken out\n");
        let made = planned(&h, &ask(), &cert()).unwrap();
        h.with(|at| apply(at, &made, &Book::default())).unwrap();
        assert_eq!(
            fs::read_to_string(h.0 .0.join("ez2/ca.pub")).unwrap(),
            format!("#ssh-ed25519 QkJC taken out\nssh-ed25519 QkJC ez2-card-{NEW}\n"),
            "reason: commented_out"
        );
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

    const OLD_PC: &str = "c-00000000000000aa";

    /// The weekly renewal: the fixture's card (key FP_A, on OLD_PC) again, on the same computer.
    fn renewal() -> (Ask, Cert) {
        let a = Ask {
            owner: owner_point(1),
            expect_key: FP_A.into(),
            computer: Some(OLD_PC.into()),
            ..ask()
        };
        let c = Cert {
            key_fp: FP_A.into(),
            ..cert()
        };
        (a, c)
    }

    fn card_call(h: &Host, serial: &str) -> Result<(), &'static str> {
        let p = crate::cardcall::Planned {
            customer: "acmetrade".into(),
            serial: serial.into(),
            code: None,
            signed: true,
            member: None,
        };
        h.with(|at| crate::cardcall::planned(at, &p, NOW))
    }

    fn live_with(h: &Host, key: &str) -> Vec<String> {
        let cards = h.with(|at| key_on_another(at, "", key)).unwrap();
        cards.into_iter().map(|c| c.serial).collect()
    }

    /// Same computer, customer, member and key: the old card is stopped by its serial and moved
    /// out in the same write; one live card holds the key, and the old serial is refused after.
    #[test]
    fn a_card_renewed_on_its_own_computer_retires_the_old_one() {
        let h = host();
        let (a, c) = renewal();
        let before = files(&h);
        assert_eq!(card_call(&h, SERIAL), Ok(()), "reason: old_live_before");
        let made = planned(&h, &a, &c).unwrap();
        assert_eq!(made.retire.as_deref(), Some(SERIAL), "reason: renews_old");
        assert!(
            made.line().ends_with(&format!(" renews {SERIAL}")),
            "reason: plan_says_it"
        );
        assert_eq!(files(&h), before, "reason: plan_writes_nothing");
        let stopped = || h.with(|at| stoplist::read(&at.cards.stopped).unwrap().serial(SERIAL));
        assert!(!stopped(), "reason: not_stopped_by_the_plan");
        h.with(|at| apply(at, &made, &Book::default())).unwrap();
        assert!(stopped(), "reason: old_serial_stopped");
        let dir = h.0 .0.join("ez2/cards");
        assert!(!dir.join(SERIAL).exists(), "reason: old_moved_out");
        assert!(
            dir.join(format!(".{SERIAL}.renewed")).exists(),
            "reason: old_kept_aside"
        );
        assert_eq!(
            live_with(&h, FP_A),
            vec![NEW.to_owned()],
            "reason: one_live_card"
        );
        assert_eq!(card_call(&h, NEW), Ok(()), "reason: new_live");
        assert!(card_call(&h, SERIAL).is_err(), "reason: old_refused");
        // the same sheet once more: nothing left to renew, nothing changes
        let after = files(&h);
        let again = planned(&h, &a, &c).unwrap();
        assert_eq!(again.retire, None, "reason: renewed_once");
        h.with(|at| apply(at, &again, &Book::default())).unwrap();
        assert_eq!(files(&h), after, "reason: again_changes_nothing");
    }

    /// The other way: the same key anywhere but this computer's one older card is still refused.
    #[test]
    fn a_key_on_another_computer_is_still_refused() {
        let h = host();
        let (a, c) = renewal();
        // a new computer
        let new_pc = Ask {
            computer: None,
            ..a.clone()
        };
        assert_eq!(
            planned(&h, &new_pc, &c),
            Err("key_on_another_card"),
            "reason: new_computer"
        );
        // another computer of the same customer, member and owner key
        let pc = fs::read_to_string(h.0 .0.join("ez2/computers").join(OLD_PC)).unwrap();
        let other = "c-00000000000000cc";
        h.write(
            &format!("ez2/computers/{other}"),
            &pc.replace(OLD_PC, other),
        );
        let other_pc = Ask {
            computer: Some(other.into()),
            ..a.clone()
        };
        assert_eq!(
            planned(&h, &other_pc, &c),
            Err("key_on_another_card"),
            "reason: other_computer"
        );
        // a card that does not end later renews nothing
        let sooner = Cert {
            valid_before: NOW + 1000,
            ..c.clone()
        };
        let a_sooner = Ask {
            end: NOW + 500,
            ..a.clone()
        };
        assert_eq!(
            planned(&h, &a_sooner, &sooner),
            Err("key_on_another_card"),
            "reason: not_later"
        );
        // two cards with the key: not one to renew
        let mut second = h.with(|at| at.cards.card(SERIAL)).unwrap();
        second.serial = "0123456789abcde0".into();
        h.write(&format!("ez2/cards/{}", second.serial), &second.text());
        assert_eq!(
            planned(&h, &a, &c),
            Err("key_on_another_card"),
            "reason: two_cards"
        );
        // the same, with the one older card: renewed (the test data on both sides)
        fs::remove_file(h.0 .0.join("ez2/cards").join(&second.serial)).unwrap();
        assert_eq!(
            planned(&h, &a, &c).unwrap().retire.as_deref(),
            Some(SERIAL),
            "reason: one_card"
        );
    }

    /// A card stopped for another reason is not renewed: only this renewal's own stop goes on
    /// (afb95 M1). Three cells: `stop card`, another renewal's stop, this one's.
    #[test]
    fn a_stopped_card_is_not_renewed_unless_this_renewal_stopped_it() {
        let (a, c) = renewal();
        let stop = |why: &str| {
            let h = host();
            h.with(|at| {
                stoplist::add(
                    &at.cards.stopped,
                    NOW - 10,
                    &[(Kind::Serial, SERIAL.into())],
                    why,
                )
            })
            .unwrap();
            h
        };
        let h = stop("owner-stopped");
        assert_eq!(
            planned(&h, &a, &c),
            Err("renews_a_stopped_card"),
            "reason: stop_card"
        );
        let h = stop("renewed-by-00000000000000fe");
        assert_eq!(
            planned(&h, &a, &c),
            Err("renews_a_stopped_card"),
            "reason: another_renewal"
        );
        let h = stop(&format!("renewed-by-{NEW}"));
        let made = planned(&h, &a, &c).unwrap();
        assert_eq!(made.retire.as_deref(), Some(SERIAL), "reason: this_renewal");
        h.with(|at| apply(at, &made, &Book::default())).unwrap();
        assert_eq!(
            live_with(&h, FP_A),
            vec![NEW.to_owned()],
            "reason: this_renewal_done"
        );
    }

    /// Cut short after the stop: the old card is stopped and back in its place (its key stays on
    /// a card, so no other computer takes it), nothing new is left, and the sheet again finishes it.
    #[test]
    fn a_renewal_cut_short_keeps_the_old_card_stopped_and_finishes_again() {
        let h = host();
        let (a, c) = renewal();
        let made = planned(&h, &a, &c).unwrap();
        let before = files(&h);
        let broken = Book {
            broken: true,
            ..Book::default()
        };
        let f = h.with(|at| apply(at, &made, &broken)).unwrap_err();
        assert_eq!((f.at, f.undone), ("binding", true), "reason: undone");
        assert_eq!(files(&h), before, "reason: old_card_back");
        assert!(
            h.with(|at| stoplist::read(&at.cards.stopped).unwrap().serial(SERIAL)),
            "reason: stop_stays"
        );
        let new_pc = Ask {
            computer: None,
            ..a.clone()
        };
        assert_eq!(
            planned(&h, &new_pc, &c),
            Err("key_on_another_card"),
            "reason: key_still_held"
        );
        let again = planned(&h, &a, &c).unwrap();
        assert_eq!(
            again.retire.as_deref(),
            Some(SERIAL),
            "reason: still_renews"
        );
        h.with(|at| apply(at, &again, &Book::default())).unwrap();
        assert_eq!(
            live_with(&h, FP_A),
            vec![NEW.to_owned()],
            "reason: finished"
        );
    }

    /// aeb5c L1 on fe0f8913a3: the old serial's binding goes in the same write (a binding with
    /// no card is `card-check --all`'s bad); cut short, it is bound again; one that will not go
    /// stops the renewal there.
    #[test]
    fn a_renewal_takes_the_old_binding_away_and_back_when_cut_short() {
        let (a, c) = renewal();
        // renewed: the old serial's binding gone, the new one bound, another key's kept
        let h = host();
        let book = Book::default();
        book.bind(SERIAL, FP_A);
        book.bind("0123456789abcde0", FP_B);
        let made = planned(&h, &a, &c).unwrap();
        h.with(|at| apply(at, &made, &book)).unwrap();
        assert_eq!(
            book.look(SERIAL, FP_A),
            Bound::Free,
            "reason: old_binding_kept"
        );
        assert_eq!(book.look(NEW, FP_A), Bound::Same, "reason: new_not_bound");
        assert_eq!(
            book.look("0123456789abcde0", FP_B),
            Bound::Same,
            "reason: another_binding_taken"
        );
        // cut short after it went (ca.pub without its line end): bound again, the card back
        let h = host();
        h.write("ez2/ca.pub", "ssh-ed25519 QUFB old one");
        let book = Book::default();
        book.bind(SERIAL, FP_A);
        let made = planned(&h, &a, &c).unwrap();
        let before = files(&h);
        let f = h.with(|at| apply(at, &made, &book)).unwrap_err();
        assert_eq!((f.at, f.undone), ("ca", true), "reason: ca_undone");
        assert_eq!(files(&h), before, "reason: old_card_back");
        assert_eq!(
            book.look(SERIAL, FP_A),
            Bound::Same,
            "reason: old_binding_not_back"
        );
        assert_eq!(
            book.look(NEW, FP_A),
            Bound::Free,
            "reason: new_binding_left"
        );
        // a binding that will not go: stopped there, the card back, nothing new written
        let h = host();
        let stuck = Book {
            stuck: true,
            ..Book::default()
        };
        stuck.bind(SERIAL, FP_A);
        let made = planned(&h, &a, &c).unwrap();
        let before = files(&h);
        let f = h.with(|at| apply(at, &made, &stuck)).err();
        assert_eq!(
            f.map(|f| (f.at, f.why, f.undone)),
            Some(("retire", "unbound", true)),
            "reason: stuck_binding"
        );
        assert_eq!(files(&h), before, "reason: stuck_card_back");
    }

    #[test]
    fn what_may_not_be_registered() {
        let h = host();
        let c = cert();
        let no = |a: &Ask, c: &Cert, word: &'static str| {
            assert_eq!(planned(&h, a, c), Err(word), "reason: {word}");
        };
        let with = |f: &dyn Fn(&mut Cert)| {
            let mut x = c.clone();
            f(&mut x);
            x
        };
        // the connection key of a card that is there
        let said = Ask {
            expect_key: FP_A.into(),
            ..ask()
        };
        let there = with(&|x| x.key_fp = FP_A.into());
        no(&said, &there, "key_on_another_card");
        // a certificate put in the place of the one the sheet is about
        no(&ask(), &there, "not_the_key_said");
        no(&ask(), &with(&|x| x.ca_fp = FP_A.into()), "not_the_ca_said");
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

    /// The last row that fits is taken, the next one is refused before anything is written.
    #[test]
    fn an_owner_file_is_never_made_too_long_to_read() {
        let h = host();
        let path = h.0 .0.join("ez2/owners/acmetrade");
        let row = |n: usize| proof::owner_row(&format!("{n:016x}"), &owner_point(2)).unwrap();
        let mut t = fs::read_to_string(&path).unwrap();
        let mut n = 0x1000;
        while t.len() + 2 * row(n).len() <= proof::OWNER_FILE_MAX {
            t.push_str(&row(n));
            n += 1;
        }
        h.write("ez2/owners/acmetrade", &t);
        let made = planned(&h, &ask(), &cert()).unwrap();
        h.with(|at| apply(at, &made, &Book::default())).unwrap();
        let full = fs::read_to_string(&path).unwrap();
        assert!(full.len() <= proof::OWNER_FILE_MAX && full.len() > t.len());
        let other = Cert {
            key_id: "ez2s-00000000000000fe-pc".into(),
            key_fp: "SHA256:bVdmP2YHfF2JNMoysBJ3o8D1uZGg0hklmWk8erberVc".into(),
            ..cert()
        };
        let a = Ask {
            expect_key: other.key_fp.clone(),
            ..ask()
        };
        let before = files(&h);
        let id = || Some("c-00000000000000cc".to_owned());
        let no = h.with(|at| plan(at, &a, &other, NOW, id));
        assert_eq!(no, Err("owner_file_full"));
        assert_eq!(files(&h), before, "reason: full");
    }

    /// Killed after the card's file: the same words again go on with the same computer.
    #[test]
    fn cut_short_it_goes_on_with_the_same_computer() {
        let h = host();
        let made = planned(&h, &ask(), &cert()).unwrap();
        h.write(&format!("ez2/computers/{ID}"), &made.computer.text());
        h.write(&format!("ez2/cards/{NEW}"), &made.card.text());
        let other = || Some("c-00000000000000cc".to_owned());
        let again = h.with(|at| plan(at, &ask(), &cert(), NOW, other)).unwrap();
        assert_eq!(again, made);
        let book = Book::default();
        h.with(|at| apply(at, &again, &book)).unwrap();
        assert_eq!(book.look(NEW, KEY), Bound::Same);
        assert!(!h.0 .0.join("ez2/computers/c-00000000000000cc").exists());
        // another end is another thing to ask for, whether the computer is named or not
        let before = files(&h);
        for computer in [None, Some(ID.to_owned())] {
            for end in [ask().end - 60, ask().end + 60] {
                let other = Ask {
                    end,
                    computer: computer.clone(),
                    ..ask()
                };
                let no = planned(&h, &other, &cert()).err();
                assert_eq!(no, Some("end_differs"), "reason: {computer:?} {end}");
            }
        }
        assert_eq!(files(&h), before, "reason: nothing_written");
    }

    /// Run by [`what_is_written_can_be_read_by_the_gate_whatever_the_umask`] in a child started
    /// under `umask 077` (the umask is the whole process's: never changed here).
    #[test]
    #[ignore = "run only as the child of the umask test"]
    fn umask_child_registers() {
        use std::os::unix::fs::PermissionsExt;
        if std::env::var_os("AIB_CARDWRITE_CHILD").is_none() {
            return;
        }
        let h = host();
        let mode = |name: &str| {
            let m = fs::metadata(h.0 .0.join("ez2").join(name)).unwrap();
            m.permissions().mode() & 0o777
        };
        let made = planned(&h, &ask(), &cert()).unwrap();
        let all = [
            format!("computers/{ID}"),
            format!("cards/{NEW}"),
            "owners/acmetrade".to_owned(),
            CA_FILE.to_owned(),
        ];
        // the way back first: what it puts back is read by the gate as well
        let broken = Book {
            broken: true,
            ..Book::default()
        };
        assert!(h.with(|at| apply(at, &made, &broken)).unwrap_err().undone);
        assert_eq!(mode(&all[2]), 0o644, "reason: umask_cut_the_way_back");
        h.with(|at| apply(at, &made, &Book::default())).unwrap();
        for f in &all {
            assert_eq!(mode(f), 0o644, "reason: umask_cut_mode {f}");
        }
    }

    #[test]
    fn what_is_written_can_be_read_by_the_gate_whatever_the_umask() {
        let out = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "umask 077 && exec \"$1\" --exact cardwrite::tests::umask_child_registers --ignored --nocapture",
                "sh",
            ])
            .arg(std::env::current_exe().unwrap())
            .env("AIB_CARDWRITE_CHILD", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{said}{err}"
        );
    }

    /// The certificate file is root's alone, its folders too.
    #[test]
    fn a_certificate_file_somebody_else_may_write_is_not_read() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // every folder above must be the owner's as well, so a good one cannot be made here: the
        // reader's own tests have it, and the container's cells register a card from such a file.
        // Here only the refusals (afb95 N3)
        let h = host();
        let p = h.0 .0.join("c.pub");
        fs::write(&p, "ssh-ed25519-cert-v01@openssh.com AAAA\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o666)).unwrap();
        let me = fs::metadata(&p).unwrap().uid();
        assert!(cert_file(&p, me).is_none());
        assert!(cert_file(Path::new("c.pub"), me).is_none());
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
        let good =
            "--cert /c --customer a --member m --owner o --end 5 --expect-key k --expect-ca s";
        let (cert, a, go) = parse(&v(good)).unwrap();
        assert_eq!(
            (cert.as_str(), a.end, a.computer, go),
            ("/c", 5, None, false)
        );
        assert!(parse(&v(&format!("{good} --apply"))).unwrap().2);
        for bad in [
            "--apply",
            "--cert /c --customer a --member m --owner o --expect-key k --expect-ca s",
            "--cert /c --customer a --member m --owner o --end x --expect-key k --expect-ca s",
            "--cert /c --customer a --member m --owner o --end 5 --expect-ca s",
            "--cert /c --customer a --member m --owner o --end 5 --expect-key k",
        ] {
            assert!(parse(&v(bad)).is_none(), "reason: {bad}");
        }
        for more in ["--cert /d", "--role owner", "--apply --apply", "--computer"] {
            assert!(
                parse(&v(&format!("{good} {more}"))).is_none(),
                "reason: {more}"
            );
        }
    }
}
