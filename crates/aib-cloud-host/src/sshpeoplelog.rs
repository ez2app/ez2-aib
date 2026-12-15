// SPDX-License-Identifier: Apache-2.0
//! What was done about the people a customer lets in by ssh, for the customer to read: one file a
//! tenant, root's alone, one line an action, only ever added to.
//!
//! ```text
//! <YYYY-MM-DDThh:mm:ssZ> <member> <c-…> <add|extend|stop> <domain> <name, base64url> <SHA256:…>
//! ```
//! A line is whole or not there: a writer that could not finish takes its piece back, and the next
//! one takes away a piece a power cut left. Linux host only; nothing here is for Windows.

use aib_cloud::site::valid_code;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

/// On the host.
pub const DIR: &str = "/var/lib/ez2-cloud/ssh-people-log";
/// How many the customer reads, the newest first.
pub const SHOWN: usize = 50;
/// The most one line takes: the longest name and domain fit.
const LINE_MAX: usize = 1024;

/// One action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    pub at: &'a str,
    pub member: &'a str,
    pub computer: &'a str,
    /// `add`, `extend` or `stop`
    pub action: &'a str,
    pub domain: &'a str,
    pub name: &'a str,
    pub fingerprint: &'a str,
}

impl Line<'_> {
    /// `None` when a value is not one word.
    fn text(&self) -> Option<String> {
        let all = [
            self.at,
            self.member,
            self.computer,
            self.action,
            self.domain,
            self.name,
            self.fingerprint,
        ];
        let word = |w: &&str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_graphic());
        let text = format!("{}\n", all.join(" "));
        (all.iter().all(word) && text.len() <= LINE_MAX).then_some(text)
    }
}

/// Where the last whole line ends.
fn whole(f: &mut File) -> std::io::Result<u64> {
    let len = f.metadata()?.len();
    let from = len.saturating_sub(LINE_MAX as u64);
    f.seek(SeekFrom::Start(from))?;
    let mut tail = Vec::new();
    f.take(LINE_MAX as u64).read_to_end(&mut tail)?;
    match tail.iter().rposition(|b| *b == b'\n') {
        Some(i) => Ok(from + i as u64 + 1),
        None if from == 0 => Ok(0),
        None => Err(std::io::Error::other("not a log")),
    }
}

/// Adds one line, on the disk when this is `Ok`.
pub fn add(dir: &Path, tenant: &str, line: &Line) -> Result<(), ()> {
    let text = line.text().filter(|_| valid_code(tenant)).ok_or(())?;
    if fs::symlink_metadata(dir).is_err() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(dir)
            .map_err(|_| ())?;
    }
    let wrote = || -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(dir.join(tenant))?;
        // held for one line only
        f.lock()?;
        let end = whole(&mut f)?;
        f.set_len(end)?;
        f.seek(SeekFrom::Start(end))?;
        let done = f.write_all(text.as_bytes()).and_then(|()| f.sync_all());
        if done.is_err() {
            let _ = f.set_len(end);
        }
        done.and_then(|()| File::open(dir)?.sync_all())
    };
    wrote().map_err(|_| ())
}

/// The last [`SHOWN`] lines, the newest first, each after `log `; `log_none` when nothing was done
/// yet. `None` when it cannot be read: never "nothing was done".
pub fn shown(dir: &Path, tenant: &str) -> Option<String> {
    if !valid_code(tenant) {
        return None;
    }
    let none = || Some("log_none\n".to_owned());
    let mut f = match OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(dir.join(tenant))
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return none(),
        Err(_) => return None,
    };
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let end = whole(&mut f).ok()?;
    let max = (SHOWN * LINE_MAX) as u64;
    let from = end.saturating_sub(max);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut text = String::new();
    f.take(end - from).read_to_string(&mut text).ok()?;
    // cut in the middle of a line: lines are ASCII, and more than enough of them follow
    let text = if from == 0 {
        &text
    } else {
        text.split_once('\n')?.1
    };
    let last = text.lines().rev().take(SHOWN);
    let out: String = last.map(|l| format!("log {l}\n")).collect();
    if out.is_empty() {
        return none();
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{Scratch, FP_A};

    fn line<'a>(at: &'a str, domain: &'a str) -> Line<'a> {
        Line {
            at,
            member: "m-01",
            computer: "c-00000000000000aa",
            action: "add",
            domain,
            name: "546L5bCP576O",
            fingerprint: FP_A,
        }
    }

    fn at(n: usize) -> String {
        aib_cloud::fresh::utc_stamp(1_800_000_000 + n as u64)
    }

    #[test]
    fn the_newest_fifty_come_first() {
        let d = Scratch::new("people-log");
        let dir = d.0.join("log");
        assert_eq!(shown(&dir, "t1").unwrap(), "log_none\n");
        for n in 0..60 {
            add(&dir, "t1", &line(&at(n), "one.example.com")).unwrap();
        }
        let out = shown(&dir, "t1").unwrap();
        let first = format!(
            "log {} m-01 c-00000000000000aa add one.example.com 546L5bCP576O {FP_A}",
            at(59)
        );
        assert_eq!(out.lines().next(), Some(first.as_str()));
        assert_eq!(out.lines().count(), SHOWN);
        assert!(out.lines().last().unwrap().contains(&at(10)));
        assert_eq!(shown(&dir, "t2").unwrap(), "log_none\n", "reason: others");
    }

    /// Long lines: the window starts in the middle of one, and fifty are still whole.
    #[test]
    fn a_long_log_is_read_from_its_end() {
        let d = Scratch::new("people-log-long");
        let long = "d".repeat(850);
        for n in 0..70 {
            add(&d.0, "t1", &line(&at(n), &long)).unwrap();
        }
        let out = shown(&d.0, "t1").unwrap();
        assert_eq!(out.lines().count(), SHOWN);
        let whole = |l: &str| l.starts_with("log 20") && l.ends_with(FP_A);
        assert!(out.lines().all(whole), "reason: a_piece_shown");
    }

    #[test]
    fn a_piece_left_by_a_power_cut_is_no_line() {
        let d = Scratch::new("people-log-cut");
        add(&d.0, "t1", &line(&at(1), "one.example.com")).unwrap();
        let path = d.0.join("t1");
        let one = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{one}2027-01-")).unwrap();
        assert_eq!(shown(&d.0, "t1").unwrap(), format!("log {one}"));
        add(&d.0, "t1", &line(&at(2), "one.example.com")).unwrap();
        let two = one.replace(&at(1), &at(2));
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{one}{two}"));
    }

    #[test]
    fn what_cannot_be_read_is_not_nothing() {
        let d = Scratch::new("people-log-unread");
        fs::create_dir(d.0.join("t1")).unwrap();
        assert_eq!(shown(&d.0, "t1"), None, "reason: a_folder");
        std::os::unix::fs::symlink("t1", d.0.join("t2")).unwrap();
        assert_eq!(shown(&d.0, "t2"), None, "reason: a_link");
        assert_eq!(shown(&d.0, "../t1"), None, "reason: a_path");
        assert!(add(&d.0, "t1", &line(&at(1), "one.example.com")).is_err());
        for bad in ["", "a b", "a\nb", "é"] {
            assert!(add(&d.0, "t3", &line(&at(1), bad)).is_err(), "{bad:?}");
        }
        assert!(!d.0.join("t3").exists());
    }
}
