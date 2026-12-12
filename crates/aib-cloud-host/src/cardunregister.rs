// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host card-unregister`: a card registered by a sheet taken out again, the sheet's undo
//! (project rule 12-12: the program does it, the sheet calls it, compares and keeps a backup).
//!
//! ```text
//! aib-cloud-host card-unregister --serial <16 hex> --expect-card-sha <64 lower hex> [--apply]
//! PLAN unregister serial <s> computer <c-…> card_sha <sha>
//! UNREGISTERED serial <s> computer <c-…> card=gone computer=gone          rc 0
//! UNREGISTERED serial <s> computer <c-…> card=gone computer=there         rc 3 (a person looks)
//! NOT-UNREGISTERED serial <s> computer <c-…> card=there computer=there    rc 3 (nothing removed)
//! kept owners binding ca                                                  (always the last line)
//! aib-cloud-host: refused: <word>                                         rc 2, nothing removed
//! ```
//! Only the two files `card-register` made for this card: `cards/<serial>` if it is still
//! byte for byte what the sheet registered (its sha256, said by the sheet), and the computer it
//! names if no other file in `cards/` names that computer and it is a plain root:root 0644 file.
//! The card goes first: a computer without a card lets nobody in. Each is read back gone. The
//! owner row, the gate's binding and the line in `ca.pub` are kept (the sheet says so).
//!
//! Refusals: `card_absent`, `card_unsafe` (not a plain file: a link, a folder), `card_unread`
//! (not read, or not a card), `card_changed`, `cards_unread` (another file in `cards/` that is
//! not read as a card: it might name the computer), `computer_shared`, `computer_unsafe` (not a
//! plain root:root 0644 file, or not there). With `--apply`, under the host lock `card-register`
//! takes, everything is looked at (again, after the plan) before the first removal.
//!
//! Cut short between the two removals (the card gone, the computer not): a second run says
//! `refused: card_absent` and removes nothing. The computer's file is then one no card names;
//! the sheet's PLAN line said its name, and a person removes `/etc/ez2/computers/<c-…>` by hand
//! (the sheet's undo notes say so). It lets nobody in without a card. Linux host only.

use crate::cards::Card;
use crate::gate::hex_code;
use std::path::{Path, PathBuf};

const USAGE: &str = "card-unregister --serial <16 hex> --expect-card-sha <64 lower hex> [--apply]";

/// The largest card file read.
const FILE_MAX: u64 = 1024;

/// Any serial: a card's text does not hold its own.
const ANY_SERIAL: &str = "0000000000000000";

/// Where root's files are, and whose they must be.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    /// `/etc/ez2`
    pub etc: &'a Path,
    pub uid: u32,
    pub gid: u32,
}

/// The card found as the sheet registered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub serial: String,
    pub computer: String,
    pub sha: String,
}

fn sha_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    crate::site_operation_dispatch::hex(&sha2::Sha256::digest(bytes))
}

/// A plain file's bytes, a link not followed, a pipe not waited for, at most [`FILE_MAX`].
fn read_plain(p: &Path) -> Option<Vec<u8>> {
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
    let mut b = Vec::new();
    f.take(FILE_MAX + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= FILE_MAX).then_some(b)
}

fn card_of(p: &Path, serial: &str) -> Option<Card> {
    let b = read_plain(p)?;
    Card::parse(serial, std::str::from_utf8(&b).ok()?)
}

/// Everything looked at; nothing removed.
pub(crate) fn look(at: &Place, serial: &str, sha: &str) -> Result<Found, &'static str> {
    use std::os::unix::fs::MetadataExt;
    // checked before either becomes part of a path
    if !hex_code(serial) || !sha_ok(sha) {
        return Err("arguments");
    }
    let cards = at.etc.join("cards");
    let card_path = cards.join(serial);
    let m = match std::fs::symlink_metadata(&card_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("card_absent"),
        Err(_) => return Err("card_unread"),
        Ok(m) => m,
    };
    if !m.is_file() {
        return Err("card_unsafe");
    }
    let bytes = read_plain(&card_path).ok_or("card_unread")?;
    if sha256_hex(&bytes) != sha {
        return Err("card_changed");
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "card_unread")?;
    let id = Card::parse(serial, text).ok_or("card_unread")?.computer;
    // every other file in cards/: a renewed card set aside and a write cut short included
    for e in std::fs::read_dir(&cards).map_err(|_| "cards_unread")? {
        let name = e.map_err(|_| "cards_unread")?.file_name();
        if name.to_str() == Some(serial) {
            continue;
        }
        let other = card_of(&cards.join(&name), ANY_SERIAL).ok_or("cards_unread")?;
        if other.computer == id {
            return Err("computer_shared");
        }
    }
    // the id was read as a computer's (`computer_ok`) before it becomes part of a path
    let computer_path = at.etc.join("computers").join(&id);
    let cm = std::fs::symlink_metadata(&computer_path).map_err(|_| "computer_unsafe")?;
    let safe = cm.is_file() && cm.uid() == at.uid && cm.gid() == at.gid;
    if !safe || cm.mode() & 0o7777 != 0o644 {
        return Err("computer_unsafe");
    }
    Ok(Found {
        serial: serial.to_owned(),
        computer: id,
        sha: sha.to_owned(),
    })
}

/// What is left after the removal, read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Gone {
    pub card: bool,
    pub computer: bool,
}

fn gone(p: &Path) -> bool {
    matches!(std::fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// The card's file, then the computer's; each read back. A card still there: the computer is
/// not touched. `rm` is `remove_file` on the host.
pub(crate) fn remove(at: &Place, f: &Found, rm: &dyn Fn(&Path) -> bool) -> Gone {
    let card: PathBuf = at.etc.join("cards").join(&f.serial);
    let comp: PathBuf = at.etc.join("computers").join(&f.computer);
    let _ = rm(&card);
    let card_gone = gone(&card);
    if !card_gone {
        return Gone {
            card: false,
            computer: gone(&comp),
        };
    }
    let _ = rm(&comp);
    let computer_gone = gone(&comp);
    Gone {
        card: true,
        computer: computer_gone,
    }
}

fn word(is_gone: bool) -> &'static str {
    if is_gone {
        "gone"
    } else {
        "there"
    }
}

const KEPT: &str = "kept owners binding ca\n";

pub(crate) fn plan_text(f: &Found) -> String {
    format!(
        "PLAN unregister serial {} computer {} card_sha {}\n{KEPT}",
        f.serial, f.computer, f.sha
    )
}

/// The lines after a removal, and the exit code: 0 only when both are gone.
pub(crate) fn said(f: &Found, g: Gone) -> (String, u8) {
    let what = format!(
        "serial {} computer {} card={} computer={}",
        f.serial,
        f.computer,
        word(g.card),
        word(g.computer)
    );
    match (g.card, g.computer) {
        (true, true) => (format!("UNREGISTERED {what}\n{KEPT}"), 0),
        (true, false) => (format!("UNREGISTERED {what}\n{KEPT}"), 3),
        (false, _) => (format!("NOT-UNREGISTERED {what}\n{KEPT}"), 3),
    }
}

/// `--serial`, `--expect-card-sha`, whether `--apply`; each once, nothing else.
pub(crate) fn parse(args: &[String]) -> Option<(String, String, bool)> {
    let (mut serial, mut sha, mut apply) = (None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--serial" if serial.is_none() => serial = Some(it.next()?.clone()),
            "--expect-card-sha" if sha.is_none() => sha = Some(it.next()?.clone()),
            "--apply" if !apply => apply = true,
            _ => return None,
        }
    }
    let (serial, sha) = (serial?, sha?);
    (hex_code(&serial) && sha_ok(&sha)).then_some((serial, sha, apply))
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let (serial, sha, apply) = parse(args).ok_or(USAGE)?;
    let at = Place {
        etc: Path::new("/etc/ez2"),
        uid: 0,
        gid: 0,
    };
    if !apply {
        let f = look(&at, &serial, &sha).map_err(|w| format!("refused: {w}"))?;
        print!("{}", plan_text(&f));
        return Ok(0);
    }
    let now = crate::probe::unix_now();
    let paths = crate::opstore::LockPaths::host()?;
    let op = crate::opstore::op_id(now, crate::opstore::random4()?);
    let pid = std::process::id();
    let mut lock = || {
        crate::site_archive::lock_at(&paths, &op, pid, &mut crate::sitecreaterun::pause)
            .map_err(|w| w.to_string())
    };
    let mut release = || crate::opstore::release(&paths, &op, pid);
    let rm = |p: &Path| std::fs::remove_file(p).is_ok();
    let (text, rc) = apply_locked(&at, &serial, &sha, &mut lock, &mut release, &rm)?;
    // what was removed is said whether or not the lock let go
    print!("{text}");
    rc
}

/// The lines said and the exit code (or the lock's error), or a refusal.
pub(crate) type Applied = Result<(String, Result<u8, String>), String>;

/// `--apply`: the host lock taken, everything looked at under it (card-register may have run
/// since the plan), removed, the lock let go even when refused. The lines said, and the exit code
/// or the lock's error.
pub(crate) fn apply_locked(
    at: &Place,
    serial: &str,
    sha: &str,
    lock: &mut dyn FnMut() -> Result<(), String>,
    release: &mut dyn FnMut() -> Result<(), String>,
    rm: &dyn Fn(&Path) -> bool,
) -> Applied {
    lock().map_err(|w| format!("refused: {w}"))?;
    let end = look(at, serial, sha).map(|f| {
        let g = remove(at, &f, rm);
        said(&f, g)
    });
    let released = release();
    let (text, rc) = end.map_err(|w| format!("refused: {w}; nothing was removed"))?;
    Ok((text, released.map(|()| rc)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::cardcall::tests::{Host, SERIAL};
    use std::cell::RefCell;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    const PC: &str = "c-00000000000000aa";

    fn at_of(h: &Host) -> (PathBuf, u32, u32) {
        let m = fs::metadata(&h.0 .0).unwrap();
        (h.0 .0.join("ez2"), m.uid(), m.gid())
    }

    fn sha_of(h: &Host, serial: &str) -> String {
        sha256_hex(&fs::read(h.0 .0.join("ez2/cards").join(serial)).unwrap())
    }

    fn looked(h: &Host, serial: &str, sha: &str) -> Result<Found, &'static str> {
        let (etc, uid, gid) = at_of(h);
        look(
            &Place {
                etc: &etc,
                uid,
                gid,
            },
            serial,
            sha,
        )
    }

    fn removed(h: &Host, f: &Found, rm: &dyn Fn(&Path) -> bool) -> Gone {
        let (etc, uid, gid) = at_of(h);
        remove(
            &Place {
                etc: &etc,
                uid,
                gid,
            },
            f,
            rm,
        )
    }

    fn there(h: &Host, name: &str) -> bool {
        fs::symlink_metadata(h.0 .0.join("ez2").join(name)).is_ok()
    }

    #[test]
    fn a_card_as_registered_comes_out_card_first() {
        let h = Host::new();
        // the customer's owners file, there before: unregister leaves it as it is
        let row = format!("{SERIAL} p256 AAAA sha256:{}\n", "0".repeat(64));
        h.write("ez2/owners/acmetrade", &row);
        let sha = sha_of(&h, SERIAL);
        let f = looked(&h, SERIAL, &sha).unwrap();
        assert_eq!(f.computer, PC);
        assert_eq!(
            plan_text(&f),
            format!("PLAN unregister serial {SERIAL} computer {PC} card_sha {sha}\nkept owners binding ca\n")
        );
        // the plan removed nothing
        assert!(there(&h, &format!("cards/{SERIAL}")) && there(&h, &format!("computers/{PC}")));
        let order = RefCell::new(Vec::new());
        let rm = |p: &Path| {
            let folder = p.parent().unwrap().file_name().unwrap();
            order
                .borrow_mut()
                .push(folder.to_string_lossy().into_owned());
            fs::remove_file(p).is_ok()
        };
        let g = removed(&h, &f, &rm);
        assert_eq!(
            g,
            Gone {
                card: true,
                computer: true
            },
            "reason: both_gone"
        );
        assert_eq!(
            *order.borrow(),
            ["cards", "computers"],
            "reason: card_first"
        );
        assert!(!there(&h, &format!("cards/{SERIAL}")) && !there(&h, &format!("computers/{PC}")));
        assert_eq!(
            said(&f, g),
            (
                format!("UNREGISTERED serial {SERIAL} computer {PC} card=gone computer=gone\nkept owners binding ca\n"),
                0
            )
        );
        // owners and ca.pub are not touched
        assert_eq!(
            fs::read_to_string(h.0 .0.join("ez2/owners/acmetrade")).ok(),
            Some(row),
            "reason: owners_kept"
        );
        // once more: nothing to take out
        assert_eq!(
            looked(&h, SERIAL, &sha),
            Err("card_absent"),
            "reason: card_absent_after"
        );
    }

    #[test]
    fn a_computer_that_is_not_removed_is_said_and_not_zero() {
        let h = Host::new();
        let f = looked(&h, SERIAL, &sha_of(&h, SERIAL)).unwrap();
        let rm = |p: &Path| p.ends_with(PC) || fs::remove_file(p).is_ok();
        let g = removed(&h, &f, &rm);
        assert_eq!(
            g,
            Gone {
                card: true,
                computer: false
            },
            "reason: partial"
        );
        let (text, rc) = said(&f, g);
        assert_eq!(rc, 3, "reason: partial_rc");
        assert!(
            text.starts_with(&format!(
                "UNREGISTERED serial {SERIAL} computer {PC} card=gone computer=there\n"
            )),
            "reason: partial_line {text}"
        );
    }

    #[test]
    fn a_card_that_is_not_removed_leaves_the_computer() {
        let h = Host::new();
        let f = looked(&h, SERIAL, &sha_of(&h, SERIAL)).unwrap();
        // a remover that says yes and removes nothing: the read-back decides
        let rm = |_: &Path| true;
        let g = removed(&h, &f, &rm);
        assert_eq!(
            g,
            Gone {
                card: false,
                computer: false
            },
            "reason: card_read_back"
        );
        assert!(
            there(&h, &format!("computers/{PC}")),
            "reason: computer_untouched"
        );
        let (text, rc) = said(&f, g);
        assert_eq!(rc, 3);
        assert!(
            text.starts_with("NOT-UNREGISTERED "),
            "reason: not_unregistered {text}"
        );
    }

    /// [`apply_locked`] on the scratch host, the lock and its release counted; `on_lock` runs as the lock
    /// is taken.
    fn applied(h: &Host, sha: &str, on_lock: &dyn Fn()) -> (Applied, u32, u32) {
        let (etc, uid, gid) = at_of(h);
        let at = Place {
            etc: &etc,
            uid,
            gid,
        };
        let (locks, releases) = (RefCell::new(0u32), RefCell::new(0u32));
        let mut lock = || {
            *locks.borrow_mut() += 1;
            on_lock();
            Ok(())
        };
        let mut release = || {
            *releases.borrow_mut() += 1;
            Ok(())
        };
        let rm = |p: &Path| fs::remove_file(p).is_ok();
        let r = apply_locked(&at, SERIAL, sha, &mut lock, &mut release, &rm);
        (r, locks.into_inner(), releases.into_inner())
    }

    #[test]
    fn apply_looks_again_under_the_lock() {
        let h = Host::new();
        let sha = sha_of(&h, SERIAL);
        // card-register renews the card after the plan, before the lock is had
        let card = h.0 .0.join("ez2/cards").join(SERIAL);
        let registered = fs::read(&card).unwrap();
        let renew = || {
            let mut other = registered.clone();
            other.push(b'\n');
            fs::write(&card, other).unwrap();
        };
        let (r, locks, releases) = applied(&h, &sha, &renew);
        assert_eq!(
            r.err().as_deref(),
            Some("refused: card_changed; nothing was removed"),
            "reason: looked_under_lock"
        );
        assert_eq!((locks, releases), (1, 1), "reason: released_when_refused");
        assert!(
            there(&h, &format!("cards/{SERIAL}")) && there(&h, &format!("computers/{PC}")),
            "reason: nothing_removed"
        );
        // the card as registered again: both out, the lock let go
        fs::write(&card, &registered).unwrap();
        let (r, locks, releases) = applied(&h, &sha, &|| {});
        let (text, rc) = r.expect("reason: applied");
        assert_eq!(rc, Ok(0), "reason: applied_rc");
        assert!(text.starts_with("UNREGISTERED "), "reason: applied {text}");
        assert_eq!((locks, releases), (1, 1), "reason: released");
    }

    #[test]
    fn what_is_not_as_registered_is_refused() {
        let h = Host::new();
        let sha = sha_of(&h, SERIAL);
        let no = |h: &Host, want: &'static str| {
            assert_eq!(looked(h, SERIAL, &sha), Err(want), "reason: {want}");
        };
        assert!(looked(&h, SERIAL, &sha).is_ok(), "reason: good_first");
        // another card's bytes
        let other = "0".repeat(64);
        assert_eq!(
            looked(&h, SERIAL, &other),
            Err("card_changed"),
            "reason: card_changed"
        );
        // a link to the very same bytes
        let card = h.0 .0.join("ez2/cards").join(SERIAL);
        let aside = h.0 .0.join("card-copy");
        fs::rename(&card, &aside).unwrap();
        std::os::unix::fs::symlink(&aside, &card).unwrap();
        no(&h, "card_unsafe");
        fs::remove_file(&card).unwrap();
        no(&h, "card_absent");
        fs::rename(&aside, &card).unwrap();
        // another card on the same computer, set aside or not
        let text = fs::read_to_string(&card).unwrap();
        h.write("ez2/cards/.0123456789abcde0.renewed", &text);
        no(&h, "computer_shared");
        fs::remove_file(h.0 .0.join("ez2/cards/.0123456789abcde0.renewed")).unwrap();
        h.write("ez2/cards/00000000000000ee", "?");
        no(&h, "cards_unread");
        fs::remove_file(h.0 .0.join("ez2/cards/00000000000000ee")).unwrap();
        // another card on another computer is no matter
        h.write(
            "ez2/cards/00000000000000ee",
            &text.replace(PC, "c-00000000000000cc"),
        );
        assert!(
            looked(&h, SERIAL, &sha).is_ok(),
            "reason: other_computer_fine"
        );
        // the computer's file: plain, root's (here: the owner's), 0644
        let pc = h.0 .0.join("ez2/computers").join(PC);
        fs::set_permissions(&pc, fs::Permissions::from_mode(0o664)).unwrap();
        no(&h, "computer_unsafe");
        fs::set_permissions(&pc, fs::Permissions::from_mode(0o644)).unwrap();
        let pc_aside = h.0 .0.join("pc-copy");
        fs::rename(&pc, &pc_aside).unwrap();
        std::os::unix::fs::symlink(&pc_aside, &pc).unwrap();
        no(&h, "computer_unsafe");
        fs::remove_file(&pc).unwrap();
        no(&h, "computer_unsafe");
        fs::rename(&pc_aside, &pc).unwrap();
        assert!(looked(&h, SERIAL, &sha).is_ok(), "reason: good_again");
        // a card that is not one, with the sha the sheet says of it
        h.write(&format!("ez2/cards/{SERIAL}"), "ez2-card-v1\n");
        let bad = sha_of(&h, SERIAL);
        assert_eq!(
            looked(&h, SERIAL, &bad),
            Err("card_unread"),
            "reason: card_unread"
        );
    }

    #[test]
    fn the_command_line_is_read_whole_or_not() {
        let v = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let sha = "a".repeat(64);
        let good = format!("--serial {SERIAL} --expect-card-sha {sha}");
        assert_eq!(parse(&v(&good)), Some((SERIAL.into(), sha.clone(), false)));
        assert_eq!(
            parse(&v(&format!("--apply {good}"))),
            Some((SERIAL.into(), sha.clone(), true))
        );
        for bad in [
            format!("--serial {SERIAL}"),
            format!("--expect-card-sha {sha}"),
            format!("{good} --apply --apply"),
            format!("{good} --serial {SERIAL}"),
            format!("--serial ../x --expect-card-sha {sha}"),
            format!("--serial {SERIAL} --expect-card-sha {}", "A".repeat(64)),
            format!("{good} --check"),
        ] {
            assert_eq!(parse(&v(&bad)), None, "reason: {bad}");
        }
    }
}
