// SPDX-License-Identifier: Apache-2.0
//! Who is still to be cut (DESIGN-stop-ADD-sshuser r4 §3). Before a line is taken out of a site's
//! jump file, the site gets a small record that says its open connections are still to be cut;
//! whether anybody is cut is this record's word alone. So a run killed between the two is ended by
//! the next one, and nobody is let in again at a site before the old connections are gone.
//!
//! ```text
//! /var/lib/ez2-stopped/owed/<tenant>/<site>/<cause>
//! /run/ez2-stop/owed/<tenant>/<site>/<cause>          when the disk could not be written
//!
//! computer-<16 hex>            a computer was stopped
//! sshkey-<64 hex>              a key was stopped
//! expiry-<64 hex>-<seconds>    a key's end came
//! op-<operation>-<64 hex>      an operation took this key's line out
//! ```
//! One line each: `due|done all|unproven <first owed, seconds> <16 hex>`. The last word is new with
//! every debt and stays when it is paid: who cuts pays only what they saw before they cut.
//! What reads as anything else is `due all`.
//!
//! Both places count. One that is due is due, unless the one in memory says that very debt is paid:
//! a disk that cannot be written must not have everybody cut every minute.
//!
//! [`owe`], [`pay`] and [`forget`] are for the holder of the jump files' lock.
//! Linux host only; nothing here is for Windows.

use crate::gate::hex_code;
use crate::jumpfile::JumpLock;
use crate::stoplist::{computer_ok, Stopped};
use crate::stopmarks::{key_name, put};
use aib_cloud::op::valid_op_id;
use aib_cloud::site::valid_code;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

/// The place in memory on the host; the other is [`crate::stoplist::DIR`].
pub const RUN_DIR: &str = "/run/ez2-stop";
/// The longest record is under sixty bytes.
const TEXT_MAX: u64 = 128;
/// While a site's lines cannot be taken out, its connections are cut this often at most: who is cut
/// is back at once, and everybody else there is cut with them.
pub const STUCK_SECS: u64 = 600;

/// The last word of a record that says nothing was owed; no debt has it.
const NOTHING: &str = "0000000000000000";

/// The two places.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    pub disk: &'a Path,
    pub run: &'a Path,
}

/// Why connections are to be cut.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    /// `c-…`
    Computer(String),
    /// The key's fingerprint.
    SshKey(String),
    /// The fingerprint, and the end that came.
    Expiry(String, u64),
    /// The operation, and the fingerprint: one operation may have several keys at a site.
    Op(String, String),
}

/// `SHA256:…` of 64 hex.
fn fp_of(hex: &str) -> Option<String> {
    use base64::Engine as _;
    if hex.len() != 64 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let raw: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect::<Option<_>>()?;
    let b = base64::engine::general_purpose::STANDARD_NO_PAD.encode(raw);
    Some(format!("SHA256:{b}"))
}

impl Cause {
    /// The record's name; `None` when a part is not one.
    fn name(&self) -> Option<String> {
        Some(match self {
            Cause::Computer(c) => {
                format!("computer-{}", c.strip_prefix("c-").filter(|h| hex_code(h))?)
            }
            Cause::SshKey(fp) => format!("sshkey-{}", key_name(fp)?),
            Cause::Expiry(fp, end) => format!("expiry-{}-{end}", key_name(fp)?),
            Cause::Op(op, fp) if valid_op_id(op) => format!("op-{op}-{}", key_name(fp)?),
            Cause::Op(..) => return None,
        })
    }

    fn of(name: &str) -> Option<Cause> {
        let (kind, rest) = name.split_once('-')?;
        let cause = match kind {
            "computer" => Cause::Computer(format!("c-{rest}")),
            "sshkey" => Cause::SshKey(fp_of(rest)?),
            "expiry" => {
                let (fp, end) = rest.split_once('-')?;
                Cause::Expiry(fp_of(fp)?, end.parse().ok()?)
            }
            "op" => {
                let (op, fp) = rest.rsplit_once('-')?;
                Cause::Op(op.to_owned(), fp_of(fp)?)
            }
            _ => return None,
        };
        // only the name this program writes
        (cause.name().as_deref() == Some(name)).then_some(cause)
    }
}

/// Which record: why, at whose site.
#[derive(Debug, Clone, Copy)]
pub struct Of<'a> {
    pub tenant: &'a str,
    pub site: &'a str,
    pub cause: &'a Cause,
}

/// Whom to cut: those not proven to be another valid key's, or everybody at the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wide {
    Unproven,
    All,
}

/// One record's line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    due: bool,
    wide: Wide,
    since: u64,
    tag: String,
}

impl Line {
    fn text(&self) -> String {
        let state = if self.due { "due" } else { "done" };
        let wide = match self.wide {
            Wide::All => "all",
            Wide::Unproven => "unproven",
        };
        format!("{state} {wide} {} {}\n", self.since, self.tag)
    }

    /// What is not a record's line is due, for everybody, since ever.
    fn read(text: &str) -> Line {
        let w: Vec<&str> = text.trim_end_matches('\n').split(' ').collect();
        let line = || {
            let [state @ ("due" | "done"), wide, since, tag] = w[..] else {
                return None;
            };
            Some(Line {
                due: state == "due",
                wide: match wide {
                    "all" => Wide::All,
                    "unproven" => Wide::Unproven,
                    _ => return None,
                },
                since: since.parse().ok()?,
                tag: hex_code(tag).then(|| tag.to_owned())?,
            })
        };
        line().filter(|l| l.text() == text).unwrap_or(Line {
            due: true,
            wide: Wide::All,
            since: 0,
            tag: String::new(),
        })
    }
}

/// A debt as it was seen: in both places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub due: bool,
    pub wide: Wide,
    /// When it was first owed.
    pub since: u64,
    disk: Option<Line>,
    run: Option<Line>,
}

impl Seen {
    /// Written by [`none_owed`]: there was never anything to cut, nor a line.
    pub fn nothing(&self) -> bool {
        let mut lines = self.disk.iter().chain(&self.run);
        !self.due && lines.all(|l| l.tag == NOTHING)
    }

    fn of(disk: Option<Line>, run: Option<Line>) -> Option<Seen> {
        let paid = |d: &Line| run.as_ref().is_some_and(|r| !r.due && r.tag == d.tag);
        let open = |l: &&Line| l.due && !(Some(*l) == disk.as_ref() && paid(l));
        let both = || disk.iter().chain(run.iter());
        let due = both().any(|l| open(&l));
        let counted = || both().filter(|l| !due || open(l));
        Some(Seen {
            due,
            wide: counted().map(|l| l.wide).max()?,
            since: counted().map(|l| l.since).min()?,
            disk: disk.clone(),
            run: run.clone(),
        })
    }
}

/// A record that could be written in neither place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unwritten;

/// A debt's own word.
fn new_tag() -> Option<String> {
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).ok()?;
    let tag: String = r.iter().map(|b| format!("{b:02x}")).collect();
    (tag != NOTHING).then_some(tag)
}

fn line_at(path: &Path) -> Option<Line> {
    let read = || -> std::io::Result<String> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
            .open(path)?;
        if !f.metadata()?.is_file() {
            return Ok(String::new());
        }
        let mut text = String::new();
        f.take(TEXT_MAX).read_to_string(&mut text)?;
        Ok(text)
    };
    match read() {
        Ok(t) => Some(Line::read(&t)),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => Some(Line::read("")),
    }
}

/// `owed/<tenant>/<site>/<cause>`, each part checked: none leads out of the folder.
fn parts(of: Of) -> Option<[String; 4]> {
    let (tenant, site, name) = (of.tenant, of.site, of.cause.name()?);
    (valid_code(tenant) && valid_code(site))
        .then(|| ["owed".to_owned(), tenant.to_owned(), site.to_owned(), name])
}

fn under(dir: &Path, parts: &[String]) -> PathBuf {
    parts.iter().fold(dir.to_path_buf(), |p, x| p.join(x))
}

/// Writes the line and reads it back.
fn write(dir: &Path, parts: &[String], line: &Line) -> bool {
    put(dir, parts, &line.text()) && line_at(&under(dir, parts)).as_ref() == Some(line)
}

/// The place in memory is made when it is first needed.
fn make_run(at: Places) -> bool {
    match DirBuilder::new().mode(0o700).create(at.run) {
        Ok(()) => true,
        Err(e) => e.kind() == ErrorKind::AlreadyExists,
    }
}

fn write_run(at: Places, parts: &[String], line: &Line) -> bool {
    make_run(at) && write(at.run, parts, line)
}

fn remove(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => path
            .parent()
            .is_some_and(|d| File::open(d).and_then(|d| d.sync_all()).is_ok()),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}

/// The debt of this cause at this site; `None` when there is no record.
pub fn seen(at: Places, of: Of) -> Option<Seen> {
    let p = parts(of)?;
    Seen::of(line_at(&under(at.disk, &p)), line_at(&under(at.run, &p)))
}

/// Writes that the site's connections are to be cut, before its lines go. A record only gets
/// wider. One that is paid stays paid when it covers this and no line goes (`a_line`): a stop done
/// again cuts nobody again. Answers the debt as it is now.
pub fn owe(
    _lock: &JumpLock,
    at: Places,
    of: Of,
    wide: Wide,
    a_line: bool,
    now: u64,
) -> Result<Seen, Unwritten> {
    let p = parts(of).ok_or(Unwritten)?;
    let old = seen(at, of);
    if let Some(s) = &old {
        if !s.due && s.wide >= wide && !a_line {
            return Ok(s.clone());
        }
    }
    let line = Line {
        due: true,
        wide: old.as_ref().map_or(wide, |s| s.wide.max(wide)),
        since: old.as_ref().filter(|s| s.due).map_or(now, |s| s.since),
        tag: new_tag().ok_or(Unwritten)?,
    };
    if write(at.disk, &p, &line) {
        // the older one; left behind it only has the site cut once more
        remove(&under(at.run, &p));
    } else if !write_run(at, &p, &line) {
        return Err(Unwritten);
    }
    seen(at, of).ok_or(Unwritten)
}

/// Writes that nothing is owed at a site where there is nothing to cut: every site of the tenant
/// has a record before a stop is said to hold. A record that is there stays.
pub fn none_owed(_lock: &JumpLock, at: Places, of: Of, now: u64) -> bool {
    let Some(p) = parts(of) else {
        return false;
    };
    if let Some(s) = seen(at, of) {
        return !s.due;
    }
    let line = Line {
        due: false,
        wide: Wide::Unproven,
        since: now,
        tag: NOTHING.to_owned(),
    };
    write(at.disk, &p, &line)
}

/// After the cut: the debt is paid when it is still the one seen before the cut. `false`: it is
/// owed again since, or could not be written; the next run cuts.
pub fn pay(_lock: &JumpLock, at: Places, of: Of, cut: &Seen) -> bool {
    let Some(p) = parts(of) else {
        return false;
    };
    if seen(at, of).as_ref() != Some(cut) {
        return false;
    }
    let Some(last) = cut.disk.as_ref().or(cut.run.as_ref()) else {
        return false;
    };
    let done = Line {
        due: false,
        wide: cut.wide,
        since: cut.since,
        tag: last.tag.clone(),
    };
    // one that did not read has no word of its own to answer to
    if done.tag.is_empty() {
        let Some(tag) = new_tag() else {
            return false;
        };
        return write(at.disk, &p, &Line { tag, ..done }) && remove(&under(at.run, &p));
    }
    if write(at.disk, &p, &done) {
        return remove(&under(at.run, &p));
    }
    write_run(at, &p, &done)
}

/// Takes the record away, when it is still the one seen: what it was for is over.
pub fn forget(_lock: &JumpLock, at: Places, of: Of, was: &Seen) -> bool {
    let Some(p) = parts(of) else {
        return false;
    };
    seen(at, of).as_ref() == Some(was) && remove(&under(at.disk, &p)) && remove(&under(at.run, &p))
}

/// The names in a folder; one that is surely not there has none. A temporary file a killed run left
/// starts with a dot: no tenant, site or cause does.
fn names(dir: &Path) -> Option<Vec<String>> {
    let read = match fs::read_dir(dir) {
        Ok(n) => n,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut out = Vec::new();
    for n in read {
        let name = n.ok()?.file_name().into_string().ok()?;
        if !name.starts_with('.') {
            out.push(name);
        }
    }
    Some(out)
}

/// The names below `owed/<below>` in either place, once each.
fn both(at: Places, below: &[&str]) -> Option<Vec<String>> {
    let dir = |d: &Path| below.iter().fold(d.join("owed"), |p, x| p.join(x));
    let mut all = names(&dir(at.disk))?;
    all.extend(names(&dir(at.run))?);
    all.sort();
    all.dedup();
    Some(all)
}

/// Every record of a site; `None` when they cannot all be read, a name that is no cause's too.
pub fn at_site(at: Places, tenant: &str, site: &str) -> Option<Vec<(Cause, Seen)>> {
    if !valid_code(tenant) || !valid_code(site) {
        return None;
    }
    both(at, &[tenant, site])?
        .iter()
        // one taken away since it was listed is none
        .filter_map(|n| match Cause::of(n) {
            None => Some(None),
            Some(cause) => {
                let of = Of {
                    tenant,
                    site,
                    cause: &cause,
                };
                seen(at, of).map(|s| Some((cause, s)))
            }
        })
        .collect()
}

/// Every site with a record: its tenant, its code.
pub fn sites(at: Places) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    for t in both(at, &[])? {
        for s in both(at, &[&t])? {
            out.push((t.clone(), s));
        }
    }
    Some(out)
}

/// The sites of the tenant where this cause had a line or a connection to cut, paid or not; `None`
/// when they cannot all be read.
pub fn sites_of(at: Places, tenant: &str, cause: &Cause) -> Option<Vec<String>> {
    if !valid_code(tenant) {
        return None;
    }
    let mut out = both(at, &[tenant])?;
    if !out.iter().all(|s| valid_code(s)) {
        return None;
    }
    out.retain(|site| {
        let of = Of {
            tenant,
            site,
            cause,
        };
        seen(at, of).is_some_and(|s| !s.nothing())
    });
    Some(out)
}

/// Whether a line may be written at a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owed {
    /// Nothing is owed there: the only answer a line may be written on.
    Clear,
    /// Connections are still to be cut.
    Due,
    /// It cannot be told.
    Unread,
}

/// Who answers for a person let in by ssh: the computer (`c-…`) and its member, as the roster had
/// them **before** the change.
#[derive(Debug, Clone, Copy)]
pub struct Sponsor<'a> {
    pub computer: &'a str,
    pub member: &'a str,
}

/// Asked by everybody who writes a person's line (add, extend, vouch, resume), twice: before they
/// start, and under the jump files' lock right before the line is written.
///
/// A sponsor on the stopped list without a record here is a stop that has not got this far: due.
pub fn owed(
    at: Places,
    list: &Stopped,
    tenant: &str,
    site: &str,
    sponsor: Option<Sponsor>,
) -> Owed {
    let Some(all) = at_site(at, tenant, site) else {
        return Owed::Unread;
    };
    if all.iter().any(|(_, s)| s.due) {
        return Owed::Due;
    }
    if let Some(s) = sponsor {
        if !computer_ok(s.computer) {
            return Owed::Unread;
        }
        let stopped = list.computer(s.computer) || list.member(tenant, s.member);
        let has = all
            .iter()
            .any(|(c, _)| *c == Cause::Computer(s.computer.to_owned()));
        if stopped && !has {
            return Owed::Due;
        }
    }
    Owed::Clear
}

/// A site was taken away: its records go too. Only once its jump account has no process left.
pub fn drop_site(_lock: &JumpLock, at: Places, tenant: &str, site: &str) -> bool {
    if !valid_code(tenant) || !valid_code(site) {
        return false;
    }
    [at.disk, at.run].iter().all(|d| {
        let dir = d.join("owed").join(tenant).join(site);
        match fs::remove_dir_all(&dir) {
            Err(e) => e.kind() == ErrorKind::NotFound,
            Ok(()) => true,
        }
    })
}

fn stuck_parts(site: &str) -> Option<[String; 2]> {
    valid_code(site).then(|| ["stuck".to_owned(), site.to_owned()])
}

/// The site was cut at `now` though its lines could not be taken out. In memory only: after a boot
/// nobody is connected.
pub fn set_stuck(at: Places, site: &str, now: u64) -> bool {
    make_run(at) && stuck_parts(site).is_some_and(|p| put(at.run, &p, &format!("{now}\n")))
}

/// Its lines went: the next cut does not wait.
pub fn not_stuck(at: Places, site: &str) -> bool {
    stuck_parts(site).is_some_and(|p| remove(&under(at.run, &p)))
}

/// Whether a cut has to wait: the lines are still there, and it was cut less than [`STUCK_SECS`]
/// ago. A time that cannot be read, or is ahead of the clock, does not hold a cut back.
pub fn waits(at: Places, site: &str, now: u64) -> bool {
    stuck_parts(site)
        .and_then(|p| fs::read_to_string(under(at.run, &p)).ok())
        .and_then(|t| t.trim_end().parse::<u64>().ok())
        .and_then(|cut| now.checked_sub(cut))
        .is_some_and(|ago| ago < STUCK_SECS)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{empty, place, Scratch, FP_A, FP_B};
    use crate::stoplist::{self, Kind};

    const C: &str = "c-0123456789abcdef";
    const OP: &str = "20261210T010000Z-5a5b5c5f";

    struct Host {
        d: Scratch,
        disk: PathBuf,
        run: PathBuf,
        lock: JumpLock,
    }

    impl Host {
        fn new() -> Host {
            let d = Scratch::new("owed");
            let (disk, run) = (d.0.join("disk"), d.0.join("run"));
            fs::create_dir(&disk).unwrap();
            empty(&disk);
            let lock = JumpLock::take(&d.0, &stoplist::tests::short_wait).unwrap();
            Host { d, disk, run, lock }
        }
        fn at(&self) -> Places<'_> {
            Places {
                disk: &self.disk,
                run: &self.run,
            }
        }
        fn owe(&self, c: &Cause, wide: Wide, a_line: bool, now: u64) -> Seen {
            owe(&self.lock, self.at(), s1(c), wide, a_line, now).unwrap()
        }
        fn pay(&self, c: &Cause, s: &Seen) -> bool {
            pay(&self.lock, self.at(), s1(c), s)
        }
        fn seen(&self, c: &Cause) -> Option<Seen> {
            seen(self.at(), s1(c))
        }
        /// As a disk that is full, for root too: a folder in the temporary file's place.
        fn disk_writable(&self, yes: bool) {
            let temp = format!("owed/t-a/s1/.new-{}", std::process::id());
            let temp = self.disk.join(temp);
            if yes {
                fs::remove_dir(temp).unwrap();
            } else {
                fs::create_dir_all(temp).unwrap();
            }
        }
        fn owed(&self, sponsor: Option<Sponsor>) -> Owed {
            let list = stoplist::read(&place(&self.disk)).unwrap();
            owed(self.at(), &list, "t-a", "s1", sponsor)
        }
        fn stop(&self, kind: Kind, value: &str) {
            let what = [(kind, value.to_owned())];
            stoplist::add(&place(&self.disk), 7, &what, "test").unwrap();
        }
    }

    fn s1(cause: &Cause) -> Of<'_> {
        Of {
            tenant: "t-a",
            site: "s1",
            cause,
        }
    }

    fn computer() -> Cause {
        Cause::Computer(C.to_owned())
    }

    fn mine() -> Option<Sponsor<'static>> {
        Some(Sponsor {
            computer: C,
            member: "m-01",
        })
    }

    #[test]
    fn the_sites_of_a_cause_are_those_where_something_was_owed() {
        let h = Host::new();
        let a = Cause::SshKey(FP_A.to_owned());
        let of = |site, cause| Of {
            tenant: "t-a",
            site,
            cause,
        };
        let b = Cause::SshKey(FP_B.to_owned());
        assert_eq!(sites_of(h.at(), "t-a", &a), Some(vec![]));
        let paid = owe(&h.lock, h.at(), of("s1", &a), Wide::Unproven, true, 1).unwrap();
        assert!(pay(&h.lock, h.at(), of("s1", &a), &paid));
        owe(&h.lock, h.at(), of("s2", &a), Wide::Unproven, true, 1).unwrap();
        owe(&h.lock, h.at(), of("s3", &b), Wide::Unproven, true, 1).unwrap();
        assert!(none_owed(&h.lock, h.at(), of("s4", &a), 1));
        assert_eq!(
            sites_of(h.at(), "t-a", &a),
            Some(vec!["s1".to_owned(), "s2".to_owned()]),
            "reason: wrong_sites"
        );
        assert_eq!(sites_of(h.at(), "t-b", &a), Some(vec![]));
        fs::create_dir(h.disk.join("owed/t-a/No Site")).unwrap();
        assert_eq!(sites_of(h.at(), "t-a", &a), None, "reason: unread_is_none");
    }

    #[test]
    fn a_cause_is_read_back_from_its_name_and_nothing_else_is() {
        let all = [
            computer(),
            Cause::SshKey(FP_A.to_owned()),
            Cause::Expiry(FP_A.to_owned(), 1_796_894_190),
            Cause::Op(OP.to_owned(), FP_A.to_owned()),
            Cause::Op(OP.to_owned(), FP_B.to_owned()),
        ];
        let names: Vec<String> = all.iter().map(|c| c.name().unwrap()).collect();
        for (c, n) in all.iter().zip(&names) {
            assert_eq!(Cause::of(n).as_ref(), Some(c));
            assert_eq!(names.iter().filter(|m| *m == n).count(), 1);
            assert_eq!(Cause::of(&n.to_uppercase()), None);
            assert_eq!(Cause::of(&format!("{n}0")).filter(|x| x == c), None);
        }
        for bad in [
            "",
            "computer-",
            "sshkey-00",
            "other-0123456789abcdef",
            "op-x-y",
        ] {
            assert_eq!(Cause::of(bad), None, "reason: {bad}");
        }
        for bad in [
            Cause::Computer("../x".to_owned()),
            Cause::SshKey("../x".to_owned()),
            Cause::Op("../x".to_owned(), FP_A.to_owned()),
        ] {
            assert_eq!(bad.name(), None);
        }
    }

    /// What is no record's line is owed, by everybody.
    #[test]
    fn what_does_not_read_is_due() {
        let good = format!("done all 7 {}\n", "a".repeat(16));
        assert!(!Line::read(&good).due);
        for bad in [
            String::new(),
            good.trim_end().to_owned(),
            good.replace("done", "paid"),
            good.replace("all", "some"),
            good.replace(" 7 ", " 07 "),
            good.replace("aaaa", "AAAA"),
            format!("{good}{good}"),
        ] {
            let l = Line::read(&bad);
            assert!(l.due && l.wide == Wide::All, "reason: read {bad:?}");
        }
        let h = Host::new();
        let s = h.owe(&computer(), Wide::Unproven, true, 7);
        assert!(h.pay(&computer(), &s));
        let f = h.disk.join("owed/t-a/s1/computer-0123456789abcdef");
        let other = h.d.0.join("other");
        fs::rename(&f, &other).unwrap();
        std::os::unix::fs::symlink(&other, &f).unwrap();
        let s = h.seen(&computer()).unwrap();
        assert!(s.due && s.wide == Wide::All, "reason: link_followed");
        // and it can be paid
        assert!(h.pay(&computer(), &s));
        assert!(!h.seen(&computer()).unwrap().due);
    }

    #[test]
    fn a_record_only_gets_wider_and_a_stop_again_cuts_nobody() {
        let h = Host::new();
        let c = computer();
        let first = h.owe(&c, Wide::Unproven, true, 7);
        assert_eq!(
            (first.due, first.wide, first.since),
            (true, Wide::Unproven, 7)
        );
        let wider = h.owe(&c, Wide::All, false, 9);
        assert_eq!((wider.wide, wider.since), (Wide::All, 7));
        assert_eq!(h.owe(&c, Wide::Unproven, true, 11).wide, Wide::All);
        assert!(h.pay(&c, &h.seen(&c).unwrap()));
        for wide in [Wide::Unproven, Wide::All] {
            assert!(!h.owe(&c, wide, false, 13).due, "reason: cut_again");
        }
        let again = h.owe(&c, Wide::Unproven, true, 15);
        assert!(again.due && again.since == 15, "reason: a_line_went");
        // paid for some is not paid for all
        let k = Cause::SshKey(FP_A.to_owned());
        assert!(h.pay(&k, &h.owe(&k, Wide::Unproven, true, 7)));
        assert!(h.owe(&k, Wide::All, false, 9).due, "reason: wider_now");
    }

    /// Owed again while the connections were being cut: not paid by that cut.
    #[test]
    fn only_the_debt_that_was_seen_is_paid() {
        let h = Host::new();
        let c = computer();
        let before = h.owe(&c, Wide::All, true, 7);
        h.owe(&c, Wide::All, true, 7);
        assert!(!h.pay(&c, &before), "reason: another_debt_paid");
        assert!(!forget(&h.lock, h.at(), s1(&c), &before));
        let now = h.seen(&c).unwrap();
        assert!(now.due && h.pay(&c, &now));
        let paid = h.seen(&c).unwrap();
        assert!(forget(&h.lock, h.at(), s1(&c), &paid));
        assert_eq!(h.seen(&c), None);
    }

    /// The disk takes nothing: the debt is in memory, is paid there, and goes back.
    #[test]
    fn a_full_disk_neither_loses_a_debt_nor_cuts_for_ever() {
        let h = Host::new();
        let c = computer();
        // due on the disk, then nothing can be written there
        let s = h.owe(&c, Wide::Unproven, true, 7);
        h.disk_writable(false);
        assert!(h.pay(&c, &s), "reason: not_paid_in_memory");
        assert!(!h.seen(&c).unwrap().due, "reason: cut_every_minute");
        let s = h.owe(&c, Wide::All, true, 9);
        assert!(s.due && s.wide == Wide::All, "reason: lost");
        assert_eq!(h.owed(None), Owed::Due);
        assert!(h.pay(&c, &s));
        assert!(!h.seen(&c).unwrap().due, "reason: second_cut_every_minute");
        // a new one, in memory alone
        let k = Cause::SshKey(FP_A.to_owned());
        let s = h.owe(&k, Wide::Unproven, true, 9);
        assert!(h.run.join("owed/t-a/s1").is_dir());
        h.disk_writable(true);
        assert!(h.pay(&k, &s));
        assert!(!h.seen(&k).unwrap().due);
        assert_eq!(names(&h.run.join("owed/t-a/s1")).unwrap().len(), 1);
        // in neither place
        h.disk_writable(false);
        fs::remove_dir_all(&h.run).unwrap();
        fs::write(&h.run, "").unwrap();
        let k = Cause::SshKey(FP_B.to_owned());
        let r = owe(&h.lock, h.at(), s1(&k), Wide::All, true, 9);
        assert_eq!(r, Err(Unwritten), "reason: said_written");
    }

    /// The one question everybody who writes a line asks.
    #[test]
    fn a_line_may_be_written_only_where_nothing_is_owed() {
        let h = Host::new();
        assert_eq!(h.owed(None), Owed::Clear, "reason: never_stopped_anybody");
        assert_eq!(h.owed(mine()), Owed::Clear);
        let k = Cause::Expiry(FP_A.to_owned(), 7);
        let s = h.owe(&k, Wide::Unproven, true, 7);
        assert_eq!(h.owed(None), Owed::Due);
        assert!(h.pay(&k, &s));
        assert_eq!(h.owed(mine()), Owed::Clear);
        // a name that is no cause's, a folder that cannot be read
        let odd = h.disk.join("owed/t-a/s1/odd");
        fs::write(&odd, "").unwrap();
        assert_eq!(h.owed(None), Owed::Unread, "reason: odd_name");
        fs::remove_file(&odd).unwrap();
        fs::write(h.disk.join("owed/t-a/s1/.new-7"), "").unwrap();
        assert_eq!(h.owed(None), Owed::Clear, "reason: temporary_file");
        fs::remove_dir_all(h.disk.join("owed/t-a/s1")).unwrap();
        fs::write(h.disk.join("owed/t-a/s1"), "").unwrap();
        assert_eq!(h.owed(None), Owed::Unread, "reason: no_folder");
    }

    /// The list is written, the sites are not gone through yet.
    #[test]
    fn a_stopped_sponsor_without_a_record_is_due() {
        for (kind, value) in [(Kind::Computer, C), (Kind::Member, "t-a/m-01")] {
            let h = Host::new();
            h.stop(Kind::Member, "t-b/m-01");
            assert_eq!(h.owed(mine()), Owed::Clear, "reason: another_tenants");
            h.stop(kind, value);
            assert_eq!(h.owed(mine()), Owed::Due, "reason: {value}");
            assert_eq!(h.owed(None), Owed::Clear);
            assert!(none_owed(&h.lock, h.at(), s1(&computer()), 7));
            assert_eq!(h.owed(mine()), Owed::Clear, "reason: gone_through");
            // and what is owed is not written over
            h.owe(&computer(), Wide::All, true, 9);
            assert!(!none_owed(&h.lock, h.at(), s1(&computer()), 9));
            assert_eq!(h.owed(mine()), Owed::Due);
        }
    }

    #[test]
    fn the_records_of_a_site_go_with_it() {
        let h = Host::new();
        h.owe(&computer(), Wide::All, true, 7);
        let on = |site: &str| {
            let c = computer();
            let of = Of { site, ..s1(&c) };
            owe(&h.lock, h.at(), of, Wide::All, true, 7).unwrap();
        };
        on("s2");
        let codes = |v: &[&str]| -> Vec<(String, String)> {
            v.iter()
                .map(|s| ("t-a".to_owned(), (*s).to_owned()))
                .collect()
        };
        assert_eq!(sites(h.at()), Some(codes(&["s1", "s2"])));
        assert!(drop_site(&h.lock, h.at(), "t-a", "s1"));
        assert!(drop_site(&h.lock, h.at(), "t-a", "s1"), "reason: twice");
        assert_eq!(sites(h.at()), Some(codes(&["s2"])));
        assert!(!drop_site(&h.lock, h.at(), "t-a", ".."));
    }

    #[test]
    fn a_site_whose_lines_stay_is_cut_every_ten_minutes() {
        let h = Host::new();
        assert!(!waits(h.at(), "s1", 1000), "reason: the_first");
        assert!(set_stuck(h.at(), "s1", 1000) && set_stuck(h.at(), "s1", 1000));
        assert!(waits(h.at(), "s1", 1599) && !waits(h.at(), "s1", 1600));
        assert!(!waits(h.at(), "s1", 999), "reason: clock_put_back");
        assert!(!waits(h.at(), "s2", 1001), "reason: another_site");
        assert!(not_stuck(h.at(), "s1") && not_stuck(h.at(), "s1"));
        assert!(!waits(h.at(), "s1", 1001), "reason: its_lines_went");
        assert!(set_stuck(h.at(), "s1", 1000));
        fs::write(h.run.join("stuck/s1"), "x").unwrap();
        assert!(!waits(h.at(), "s1", 1001), "reason: unread_holds_back");
    }
}
