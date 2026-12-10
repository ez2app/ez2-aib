// SPDX-License-Identifier: Apache-2.0
//! The list of what may never come in again (DESIGN-gate-roster r5 §2.3): one file that only
//! grows, outside `/etc/ez2`, so that no sheet's put-back brings a stopped computer back.
//!
//! ```text
//! ez2-stopped-v1
//! <unix seconds> serial   <16 hex>                 <why>
//! <unix seconds> computer c-<16 hex>               <why>
//! <unix seconds> key      SHA256:<connection key>  <why>
//! <unix seconds> member   <tenant>/<member>        <why>
//! <unix seconds> sshkey   <tenant>/SHA256:<key>    <why>
//! <unix seconds> entry    <tenant>/SHA256:<key>    <why>
//! <unix seconds> replaced c-<16 hex>               <why>
//! <unix seconds> lost     c-<16 hex>               <why>
//! ```
//! (one space between the words.) The first line tells an empty list from a file that lost its
//! text: a list without it is not read, and what cannot be read lets nobody in.
//!
//! `key` is a computer's connection key; sshd's own revocation list holds exactly these.
//! `sshkey` is a customer's own key for a site, always with its tenant: a public key is public,
//! and another tenant that registers yours and then has it stopped must not shut you out.
//! `entry` is a customer's key at the entry (`cloudgate`), with its tenant for the same reason. It is
//! neither of the other two: one computer's entry key and card key may be the same key, and a stop of
//! one must not stop the other (DESIGN-card-revoke r4 §3d).
//! **A version that reads this list and does not know `entry` refuses everybody** once an `entry`
//! line is written: a host goes back only to one that knows it, or to one that reads no list.
//!
//! `replaced` and `lost` say why a computer was stopped. This version writes neither; it reads them,
//! so that going back to it from a later one does not shut everybody out, and takes either for a
//! stop of that computer, with or without its `computer` line ([`Stopped::computer`]).
//!
//! The list has a lock of its own, never the host lock (opening a site holds that one for
//! minutes). It is the last of the three: host lock, then the jump file's, then this one; while
//! this one is held neither of the others is waited for. The system lets it go when its holder
//! dies. Linux host only; nothing here is for Windows.

use crate::gate::{fp_ok, hex_code};
use aib_cloud::site::valid_code;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

/// Where the list is on the host.
pub const DIR: &str = "/var/lib/ez2-stopped";
/// The list's name in [`DIR`].
pub const LIST: &str = "list";
const LOCK: &str = "lock";
const TEMP: &str = ".list.new";
const HEAD: &str = "ez2-stopped-v1\n";
/// The largest list read or written (about forty thousand lines).
pub const MAX: usize = 4 * 1024 * 1024;
/// How much of it `sshkey` lines may take. A customer writes one with every key they revoke, and
/// the list is every tenant's: the other half stays for computers, serials, connection keys and
/// members, so that nobody can fill it and keep the others from being stopped (18992 L2).
pub const SSH_KEYS_MAX: usize = MAX / 2;
/// How many waits [`Place::wait`] a writer gives another one.
const LOCK_TRIES: u32 = 100;

/// What a line stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Serial,
    Computer,
    Key,
    Member,
    SshKey,
    /// A customer's key at the entry.
    Entry,
    /// The computer was replaced by another.
    Replaced,
    /// The computer is in somebody else's hands, or may be.
    Lost,
}

impl Kind {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Kind::Serial => "serial",
            Kind::Computer => "computer",
            Kind::Key => "key",
            Kind::Member => "member",
            Kind::SshKey => "sshkey",
            Kind::Entry => "entry",
            Kind::Replaced => "replaced",
            Kind::Lost => "lost",
        }
    }

    fn of(word: &str) -> Option<Kind> {
        Some(match word {
            "serial" => Kind::Serial,
            "computer" => Kind::Computer,
            "key" => Kind::Key,
            "member" => Kind::Member,
            "sshkey" => Kind::SshKey,
            "entry" => Kind::Entry,
            "replaced" => Kind::Replaced,
            "lost" => Kind::Lost,
            _ => return None,
        })
    }

    /// Whether `value` is one this kind holds.
    pub fn takes(self, value: &str) -> bool {
        match self {
            Kind::Serial => hex_code(value),
            Kind::Computer | Kind::Replaced | Kind::Lost => computer_ok(value),
            Kind::Key => fp_ok(value),
            Kind::Member => value
                .split_once('/')
                .is_some_and(|(t, m)| valid_code(t) && valid_code(m)),
            Kind::SshKey | Kind::Entry => value
                .split_once('/')
                .is_some_and(|(t, k)| valid_code(t) && fp_ok(k)),
        }
    }
}

/// A computer's code: `c-` and 16 lower hex.
pub fn computer_ok(s: &str) -> bool {
    s.strip_prefix("c-").is_some_and(hex_code)
}

/// The word that says why, or which sheet: 1 to 64 of `a-z`, `0-9`, `-`.
pub fn why_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// One line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub at: u64,
    pub kind: Kind,
    pub value: String,
    pub why: String,
}

impl Row {
    fn line(&self) -> String {
        format!(
            "{} {} {} {}\n",
            self.at,
            self.kind.word(),
            self.value,
            self.why
        )
    }

    fn read(line: &str) -> Option<Row> {
        let w: Vec<&str> = line.split(' ').collect();
        let [at, kind, value, why] = w[..] else {
            return None;
        };
        let row = Row {
            at: at.parse().ok()?,
            kind: Kind::of(kind)?,
            value: value.to_owned(),
            why: why.to_owned(),
        };
        // `007` or `+7` would read as a number too: a line is only what this program writes
        (row.kind.takes(value) && why_ok(why) && row.line().trim_end() == line).then_some(row)
    }
}

/// Why the list could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    /// Not there, not root's, too big, or a line that is not one.
    Unread,
    /// Another writer kept the lock.
    Busy,
    /// The lines would make it larger than [`MAX`], or its `sshkey` lines than
    /// [`SSH_KEYS_MAX`]: nothing was written.
    Full,
    /// A value or a reason that is not one: nothing was written.
    Value,
    /// The caller's own look at the list, under the lock, said no: nothing was written.
    Refused,
    /// It could not be written, or did not read back as written.
    Unwritten,
}

impl Bad {
    pub fn word(self) -> &'static str {
        match self {
            Bad::Unread => "stopped_list_unread",
            Bad::Busy => "stopped_list_busy",
            Bad::Full => "stopped_list_full",
            Bad::Value => "stopped_list_value",
            Bad::Refused => "stopped_list_refused",
            Bad::Unwritten => "stopped_list_unwritten",
        }
    }
}

/// The list, read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    rows: Vec<Row>,
    text: String,
}

impl Stopped {
    pub(crate) fn parse(text: String) -> Option<Stopped> {
        let body = text.strip_prefix(HEAD)?;
        let rows = if body.is_empty() {
            Vec::new()
        } else {
            body.strip_suffix('\n')?
                .split('\n')
                .map(Row::read)
                .collect::<Option<Vec<Row>>>()?
        };
        Some(Stopped { rows, text })
    }

    /// Every line, in the order written.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    fn has(&self, kind: Kind, value: &str) -> bool {
        self.rows.iter().any(|r| r.kind == kind && r.value == value)
    }

    pub fn serial(&self, code: &str) -> bool {
        self.has(Kind::Serial, code)
    }

    /// Any of the three lines that name a computer stops it.
    pub fn computer(&self, id: &str) -> bool {
        let of_a_computer = [Kind::Computer, Kind::Replaced, Kind::Lost];
        of_a_computer.iter().any(|k| self.has(*k, id))
    }

    /// A computer's connection key.
    pub fn key(&self, fp: &str) -> bool {
        self.has(Kind::Key, fp)
    }

    pub fn member(&self, tenant: &str, member: &str) -> bool {
        self.has(Kind::Member, &format!("{tenant}/{member}"))
    }

    /// A customer's own key, at this tenant only.
    pub fn ssh_key(&self, tenant: &str, fp: &str) -> bool {
        self.has(Kind::SshKey, &format!("{tenant}/{fp}"))
    }

    /// A customer's key at the entry, at this tenant only.
    pub fn entry_key(&self, tenant: &str, fp: &str) -> bool {
        self.has(Kind::Entry, &format!("{tenant}/{fp}"))
    }

    /// Past half of [`MAX`]: every stop and every check says so.
    pub fn half_full(&self) -> bool {
        self.text.len() > MAX / 2
    }
}

/// Where the list is, who owns it, and how a writer waits.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub dir: &'a Path,
    pub owner_uid: u32,
    /// The host: [`aib_cloud_host::site_operation_proof::read_host_policy`].
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
    /// One short wait between two tries for the lock.
    pub wait: &'a dyn Fn(),
}

/// The list's lock, held until dropped.
pub struct Lock {
    _file: File,
}

impl Lock {
    fn take(at: &Place) -> Result<Lock, Bad> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(at.dir.join(LOCK))
            .map_err(|_| Bad::Unwritten)?;
        for _ in 0..LOCK_TRIES {
            match file.try_lock() {
                Ok(()) => return Ok(Lock { _file: file }),
                Err(TryLockError::WouldBlock) => (at.wait)(),
                Err(TryLockError::Error(_)) => return Err(Bad::Unwritten),
            }
        }
        Err(Bad::Busy)
    }
}

/// The list as it is now. No lock: it is only ever replaced whole.
pub fn read(at: &Place) -> Result<Stopped, Bad> {
    (at.read_policy)(&at.dir.join(LIST), at.owner_uid, MAX)
        .and_then(Stopped::parse)
        .ok_or(Bad::Unread)
}

/// Adds what is not there yet, each line with `now` and `why`, and answers the list read back.
/// All of them or none, so `sshkey` lines go in a call of their own: their half may be full when
/// the rest is not. A value already there is not written again, so a stop may be done twice.
pub fn add(at: &Place, now: u64, what: &[(Kind, String)], why: &str) -> Result<Stopped, Bad> {
    add_then(at, now, what, why, |_| true, Stopped::clone)
}

/// [`add`] only when `may` says yes to the list as it is under the lock (a computer that stops
/// another must not have been stopped itself while it waited), then `then` with the list just
/// read back: **all of it under the list's lock**. Nothing to add: `then` alone. What is
/// made out of the list (sshd's revocation list) is made in here: made after the lock is let go,
/// the one of two stops at once could put its older text over the newer.
pub fn add_then<T>(
    at: &Place,
    now: u64,
    what: &[(Kind, String)],
    why: &str,
    may: impl FnOnce(&Stopped) -> bool,
    then: impl FnOnce(&Stopped) -> T,
) -> Result<T, Bad> {
    if !why_ok(why) || what.iter().any(|(k, v)| !k.takes(v)) {
        return Err(Bad::Value);
    }
    let _lock = Lock::take(at)?;
    let old = read(at)?;
    if !may(&old) {
        return Err(Bad::Refused);
    }
    let mut text = old.text.clone();
    let mut new: Vec<&(Kind, String)> = Vec::new();
    for w in what {
        if !old.has(w.0, &w.1) && !new.contains(&w) {
            new.push(w);
            text.push_str(
                &Row {
                    at: now,
                    kind: w.0,
                    value: w.1.clone(),
                    why: why.to_owned(),
                }
                .line(),
            );
        }
    }
    if new.is_empty() {
        return Ok(then(&old));
    }
    let of_ssh_keys: usize = Stopped::parse(text.clone())
        .ok_or(Bad::Value)?
        .rows
        .iter()
        .filter(|r| r.kind == Kind::SshKey)
        .map(|r| r.line().len())
        .sum();
    let adds_ssh_key = new.iter().any(|w| w.0 == Kind::SshKey);
    if text.len() > MAX || (adds_ssh_key && of_ssh_keys > SSH_KEYS_MAX) {
        return Err(Bad::Full);
    }
    put(at.dir, &text)?;
    let back = read(at)?;
    if back.text != text {
        return Err(Bad::Unwritten);
    }
    Ok(then(&back))
}

/// The whole text under a new name, synced, then renamed over the list. The lock is held: a
/// temporary file that is there was left by a writer that died.
fn put(dir: &Path, text: &str) -> Result<(), Bad> {
    let temp = dir.join(TEMP);
    match fs::remove_file(&temp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(Bad::Unwritten),
    }
    let write = || -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&temp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&temp, dir.join(LIST))?;
        File::open(dir)?.sync_all()
    };
    write().map_err(|_| Bad::Unwritten)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;

    pub(crate) const FP_A: &str = "SHA256:98A4H59s1QVGhU0lnG8FVnTT/b9NllrOYpX4ba0Ku2U";
    pub(crate) const FP_B: &str = "SHA256:WECvvv4ALyF6F4RrM4TKkHRP1Ys6v5VwUQ2qNm0msWY";
    const SERIAL: &str = "0123456789abcdef";
    const COMPUTER: &str = "c-0123456789abcdef";

    /// A folder of the test's own, removed at the end.
    pub(crate) struct Scratch(pub PathBuf);

    impl Scratch {
        pub(crate) fn new(name: &str) -> Scratch {
            let mut r = [0u8; 8];
            getrandom::fill(&mut r).unwrap();
            let d = std::env::temp_dir().join(format!(
                "ez2-{name}-{}-{:016x}",
                std::process::id(),
                u64::from_ne_bytes(r)
            ));
            fs::create_dir(&d).unwrap();
            Scratch(d)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The host's reader wants every folder up to `/` to be root's; a scratch folder is not.
    pub(crate) fn plain(p: &Path, _: u32, max: usize) -> Option<String> {
        fs::read_to_string(p).ok().filter(|t| t.len() <= max)
    }

    pub(crate) fn place(dir: &Path) -> Place<'_> {
        Place {
            dir,
            owner_uid: 0,
            read_policy: plain,
            wait: &short_wait,
        }
    }

    /// One wait for a lock: a child another test is starting may have its file open.
    pub(crate) fn short_wait() {
        let _ = std::process::Command::new("/bin/sleep")
            .arg("0.01")
            .status();
    }

    pub(crate) fn empty(dir: &Path) {
        fs::write(dir.join(LIST), HEAD).unwrap();
    }

    fn text(d: &Scratch) -> String {
        fs::read_to_string(d.0.join(LIST)).unwrap()
    }

    fn all() -> Vec<(Kind, String)> {
        vec![
            (Kind::Serial, SERIAL.into()),
            (Kind::Computer, COMPUTER.into()),
            (Kind::Key, FP_A.into()),
            (Kind::Member, "t-aaa/m-01".into()),
            (Kind::SshKey, format!("t-aaa/{FP_B}")),
            (Kind::Entry, format!("t-aaa/{FP_A}")),
        ]
    }

    /// Every kind is written, read back and found, and only under its own kind and tenant.
    #[test]
    fn what_is_added_is_found_as_itself_only() {
        let d = Scratch::new("stop");
        empty(&d.0);
        let s = add(&place(&d.0), 7, &all(), "ref-1").unwrap();
        assert_eq!(s, read(&place(&d.0)).unwrap());
        assert_eq!(s.rows().len(), 6);
        assert!(s.serial(SERIAL) && s.computer(COMPUTER) && s.key(FP_A));
        assert!(s.member("t-aaa", "m-01") && s.ssh_key("t-aaa", FP_B));
        assert!(!s.key(FP_B), "reason: an ssh key is not a connection key");
        assert!(!s.ssh_key("t-aaa", FP_A), "reason: nor the other way round");
        assert!(!s.ssh_key("t-bbb", FP_B), "reason: ssh_key_of_one_tenant");
        assert!(!s.member("t-bbb", "m-01"), "reason: member_of_one_tenant");
        assert!(s.entry_key("t-aaa", FP_A), "reason: entry_key_not_found");
        assert!(
            !s.entry_key("t-bbb", FP_A),
            "reason: entry_key_of_one_tenant"
        );
        assert!(
            !s.entry_key("t-aaa", FP_B),
            "reason: an ssh key is not an entry key"
        );
        assert!(
            !s.ssh_key("t-aaa", FP_A),
            "reason: nor an entry key an ssh key"
        );
    }

    /// The old text stays word for word in front; a value that is there is not written again.
    #[test]
    fn it_only_grows() {
        let d = Scratch::new("stop");
        empty(&d.0);
        add(&place(&d.0), 7, &all()[..2], "ref-1").unwrap();
        let before = text(&d);
        add(&place(&d.0), 9, &all(), "ref-2").unwrap();
        let after = text(&d);
        assert!(after.starts_with(&before), "reason: old_lines_kept");
        assert_eq!(after.lines().count(), 7, "reason: no_line_twice");
        add(&place(&d.0), 11, &all(), "ref-3").unwrap();
        assert_eq!(text(&d), after, "reason: a stop done twice writes nothing");
        let twice = [all()[0].clone(), all()[0].clone()];
        let e = Scratch::new("stop");
        empty(&e.0);
        add(&place(&e.0), 7, &twice, "ref-1").unwrap();
        assert_eq!(text(&e).lines().count(), 2, "reason: twice_in_one_call");
    }

    /// No list, a list without its first line, a cut or odd line: not read, and not written to.
    #[test]
    fn a_list_that_cannot_be_read_is_never_an_empty_one() {
        let d = Scratch::new("stop");
        let row = format!("7 serial {SERIAL} ref-1\n");
        assert_eq!(read(&place(&d.0)), Err(Bad::Unread), "reason: not_there");
        for bad in [
            String::new(),
            row.clone(),
            format!("{HEAD}7 serial {SERIAL} ref-1"),
            format!("{HEAD}{row}\n"),
            format!("{HEAD}07 serial {SERIAL} ref-1\n"),
            format!("{HEAD}7 serial {SERIAL} ref-1 more\n"),
            format!("{HEAD}7 serial {SERIAL}  ref-1\n"),
            format!("{HEAD}7 serial 0123 ref-1\n"),
            format!("{HEAD}7 card {SERIAL} ref-1\n"),
            format!("{HEAD}7 sshkey {FP_A} ref-1\n"),
            format!("{HEAD}7 member m-01 ref-1\n"),
            format!("{HEAD}7 serial {SERIAL} Ref_1\n"),
        ] {
            fs::write(d.0.join(LIST), &bad).unwrap();
            assert_eq!(read(&place(&d.0)), Err(Bad::Unread), "reason: {bad:?}");
            let r = add(&place(&d.0), 9, &all(), "ref-2");
            assert_eq!(r, Err(Bad::Unread), "reason: not_written_over {bad:?}");
            assert_eq!(text(&d), bad);
        }
        fs::write(d.0.join(LIST), format!("{HEAD}{row}")).unwrap();
        assert!(read(&place(&d.0)).unwrap().serial(SERIAL));
    }

    /// One value that is not one: none of them is written.
    #[test]
    fn all_of_them_or_none() {
        let d = Scratch::new("stop");
        empty(&d.0);
        for bad in [
            (Kind::Serial, "0123456789ABCDEF".to_owned()),
            (Kind::Computer, SERIAL.to_owned()),
            (Kind::Key, format!("t-aaa/{FP_A}")),
            (Kind::Member, "t-aaa/m-01 x".to_owned()),
            (Kind::SshKey, format!("t-aaa/{FP_A}\n")),
            (Kind::Entry, FP_B.to_owned()),
            (Kind::Entry, "t-aaa/m-01".to_owned()),
        ] {
            let mut w = all();
            w.push(bad.clone());
            assert_eq!(
                add(&place(&d.0), 7, &w, "ref-1"),
                Err(Bad::Value),
                "{bad:?}"
            );
        }
        assert_eq!(add(&place(&d.0), 7, &all(), "a b"), Err(Bad::Value));
        assert_eq!(text(&d), HEAD, "reason: nothing_written");
    }

    /// A list at its largest takes no more, says so, and still reads.
    #[test]
    fn a_full_list_is_not_written_and_still_read() {
        let d = Scratch::new("stop");
        let mut t = HEAD.to_owned();
        let mut n = 0u64;
        loop {
            let l = format!("7 serial {n:016x} ref-1\n");
            if t.len() + l.len() > MAX {
                break;
            }
            t.push_str(&l);
            n += 1;
        }
        fs::write(d.0.join(LIST), &t).unwrap();
        let s = read(&place(&d.0)).unwrap();
        assert!(s.half_full(), "reason: half_full_said");
        let r = add(&place(&d.0), 9, &all()[1..], "ref-2");
        assert_eq!(r, Err(Bad::Full), "reason: full_not_written");
        assert_eq!(read(&place(&d.0)).unwrap(), s);
        empty(&d.0);
        assert!(!read(&place(&d.0)).unwrap().half_full());
    }

    /// The `sshkey` lines' half is full: no more of them, and a computer is stopped all the same.
    #[test]
    fn ssh_keys_never_take_the_room_of_a_stop() {
        let d = Scratch::new("stop");
        let line = |n: u32| format!("7 sshkey t-aaa/SHA256:{n:043} ref-1\n");
        let fits = u32::try_from(SSH_KEYS_MAX / line(0).len()).unwrap();
        let mut t = HEAD.to_owned();
        t.extend((0..fits).map(line));
        fs::write(d.0.join(LIST), &t).unwrap();
        let r = add(&place(&d.0), 7, &all()[4..5], "ref-2");
        assert_eq!(r, Err(Bad::Full), "reason: ssh_key_half_full");
        let e = add(&place(&d.0), 7, &all()[5..], "ref-2").unwrap();
        assert!(
            e.entry_key("t-aaa", FP_A),
            "reason: an entry key is not in the ssh keys' half"
        );
        let s = add(&place(&d.0), 7, &all()[..4], "ref-2").unwrap();
        assert!(s.computer(COMPUTER), "reason: a_stop_still_has_room");
    }

    /// Entry lines take no room of the ssh keys' half: with the half one line short of full and
    /// entry lines besides, an ssh key still goes in.
    #[test]
    fn entry_lines_take_no_room_of_the_ssh_keys() {
        let d = Scratch::new("stop");
        let line = |n: u32| format!("7 sshkey t-aaa/SHA256:{n:043} ref-1\n");
        let fits = u32::try_from(SSH_KEYS_MAX / line(0).len()).unwrap();
        let mut t = HEAD.to_owned();
        t.extend((1..fits).map(line));
        t.extend((0..3u32).map(|n| format!("7 entry t-bbb/SHA256:{n:043} ref-1\n")));
        fs::write(d.0.join(LIST), &t).unwrap();
        let s = add(&place(&d.0), 7, &all()[4..5], "ref-2");
        assert!(s.is_ok(), "reason: entry_lines_counted_in_ssh_half");
    }

    /// Two writers: the second waits for the first, then both lines are there; one that never
    /// gets the lock writes nothing.
    #[test]
    fn two_writers_lose_no_line() {
        let d = Scratch::new("stop");
        empty(&d.0);
        let held = Cell::new(Some(Lock::take(&place(&d.0)).unwrap()));
        let never = add(&place(&d.0), 7, &all()[..1], "ref-1");
        assert_eq!(never, Err(Bad::Busy), "reason: waits_for_the_lock");
        assert_eq!(text(&d), HEAD);
        // the first writes while the second waits, then lets go
        let first = format!("{HEAD}7 computer {COMPUTER} ref-1\n");
        let wait = || {
            if let Some(l) = held.take() {
                fs::write(d.0.join(LIST), &first).unwrap();
                drop(l);
            } else {
                // a child another test is starting may have the lock file open a moment
                short_wait();
            }
        };
        let second = Place {
            wait: &wait,
            ..place(&d.0)
        };
        let s = add(&second, 8, &all()[..1], "ref-2").unwrap();
        assert!(
            s.computer(COMPUTER) && s.serial(SERIAL),
            "reason: read_under_the_lock"
        );
    }

    /// What is made out of the list is made before the lock is let go.
    #[test]
    fn then_runs_under_the_lock() {
        let d = Scratch::new("stop");
        empty(&d.0);
        for round in 0..2 {
            let inside = add_then(
                &place(&d.0),
                7,
                &all(),
                "ref-1",
                |_| true,
                |s| {
                    assert_eq!(s.rows().len(), 6);
                    Lock::take(&place(&d.0)).err()
                },
            );
            assert_eq!(inside, Ok(Some(Bad::Busy)), "reason: held {round}");
        }
        assert!(Lock::take(&place(&d.0)).is_ok(), "reason: let_go");
    }

    /// The one that stops was stopped while it waited: it stops nobody.
    #[test]
    fn may_is_asked_under_the_lock() {
        let d = Scratch::new("stop");
        empty(&d.0);
        let other = [(Kind::Computer, "c-00000000000000ff".to_owned())];
        add(&place(&d.0), 7, &all()[1..2], "ref-1").unwrap();
        let before = text(&d);
        let may = |s: &Stopped| !s.computer(COMPUTER) && Lock::take(&place(&d.0)).is_err();
        let r = add_then(&place(&d.0), 8, &other, "ref-2", may, |_| ());
        assert_eq!(r, Err(Bad::Refused), "reason: asked_before_writing");
        assert_eq!(text(&d), before);
        let held = |_: &Stopped| Lock::take(&place(&d.0)).is_err();
        let r = add_then(&place(&d.0), 8, &other, "ref-2", held, |_| ());
        assert_eq!(r, Ok(()), "reason: asked_while_held");
    }

    /// A later version's list: the computer it names is stopped, by the reason alone too, nobody
    /// else is, and an add here leaves those lines as they are. One of them in another shape is a
    /// list that is not read.
    #[test]
    fn a_reason_stops_its_computer_and_stays_on_the_list() {
        let other = "c-00000000000000ff";
        for word in ["replaced", "lost"] {
            let d = Scratch::new("stop");
            let reason = format!("7 {word} {COMPUTER} ref-1\n");
            for before in [
                format!("{HEAD}7 computer {COMPUTER} ref-1\n{reason}"),
                format!("{HEAD}{reason}"),
            ] {
                fs::write(d.0.join(LIST), &before).unwrap();
                let l = read(&place(&d.0)).unwrap();
                assert!(l.computer(COMPUTER), "reason: {word}_stops");
                assert!(!l.computer(other), "reason: {word}_only_its_own");
                assert!(!l.key(FP_A) && !l.serial(SERIAL) && !l.ssh_key("t-a", FP_A));
                let what = [(Kind::Key, FP_B.to_owned())];
                add(&place(&d.0), 9, &what, "ref-2").unwrap();
                assert_eq!(
                    fs::read_to_string(d.0.join(LIST)).unwrap(),
                    format!("{before}9 key {FP_B} ref-2\n"),
                    "reason: {word}_kept"
                );
            }
            for bad in ["c-1", SERIAL, "t-a/o1", FP_A] {
                fs::write(d.0.join(LIST), format!("{HEAD}7 {word} {bad} ref-1\n")).unwrap();
                let l = read(&place(&d.0));
                assert_eq!(l, Err(Bad::Unread), "reason: {word}_shape");
            }
        }
    }

    /// What was written does not read back whole: not said to be stopped.
    #[test]
    fn a_list_that_reads_back_otherwise_is_not_a_stop() {
        fn loses_the_last(p: &Path, uid: u32, max: usize) -> Option<String> {
            let t = plain(p, uid, max)?;
            let cut = t.trim_end().rfind('\n').map_or(t.len(), |i| i + 1);
            t.get(..cut).map(str::to_owned)
        }
        let d = Scratch::new("stop");
        empty(&d.0);
        let at = Place {
            read_policy: loses_the_last,
            ..place(&d.0)
        };
        let r = add(&at, 7, &all(), "ref-1");
        assert_eq!(r, Err(Bad::Unwritten), "reason: read_back");
    }

    /// A temporary file a dead writer left does not stop the next stop.
    #[test]
    fn a_left_temporary_file_is_cleared() {
        let d = Scratch::new("stop");
        empty(&d.0);
        fs::write(d.0.join(TEMP), "half").unwrap();
        assert!(add(&place(&d.0), 7, &all(), "ref-1").is_ok());
        assert!(!d.0.join(TEMP).exists());
    }
}
