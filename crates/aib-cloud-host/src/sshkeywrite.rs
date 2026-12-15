//! Writing one key file on the host and putting it back (P2a-1; P2a-0 r1 §7b, r4).
//!
//! A jump account's key file (`/etc/ssh/authorized_keys/ez2j-<code>`) is root's: sshd
//! reads it for every login through the jump host, so a half-written or wrong file either
//! shuts every member out or lets a key in that should not be. It is therefore only ever
//! changed whole, under the host lock, in this order:
//!
//! 0. the folder it is in must be a folder (not a link to one), owned by the file's owner and
//!    writable by nobody else: root does not write where another user could swap a name
//!    under it (001c4 L1, afb95 N1 on 9d522cf7a8);
//! 1. the file as it is now is read without following a link (a link, or anything but a
//!    regular file, is refused and nothing is written) and kept, or "it was not there";
//! 2. every line of the new text is read by `ssh-keygen -l` on its own: one it cannot read
//!    refuses the write before anything is on disk. `ssh-keygen -l` reads the key and skips
//!    the options in front of it without judging them (afb95 N3): the options are right
//!    because `aib_cloud::roster::jump_lines` / `ct_lines` wrote them, and an `expiry-time`
//!    ending in `Z` is right only on OpenSSH 9.1 or later, which `add` checks first. A text
//!    holding a carriage return or a NUL is refused before that (`lines` would drop a `\r`,
//!    so the line asked about would not be the line written: 001c4 N3, afb95 N2);
//! 3. the new text goes to a temporary file in the same directory, created only if it is
//!    not there yet (`O_CREAT | O_EXCL`: one left behind is somebody's, not ours to write
//!    over), owned root:root, mode 0644, synced;
//! 4. it is renamed over the file and the directory synced;
//! 5. the file is read back without following a link: a regular file, root:root, 0644, word
//!    for word the new text. Anything else puts the kept file back by the same steps (or
//!    removes the file when it was not there) and reads that back too.
//!
//! What can go wrong ends in one of three ways, each with its word for the log:
//! refused (nothing was changed, exit 2), rolled back (the file is what it was, exit 4) or
//! stuck (neither the new nor the old file could be read back, exit 7: a person looks).
//! The words are P2a-0 r1 §6's (`keygen_rejects_line`, `stage_failed`, `swap_failed`,
//! `readback_differs`) and the r5b addendum's (`temp_exists`, `key_text_unended`,
//! `key_file_is_link`, `key_file_not_regular`, `key_file_too_big`, `key_file_unreadable`),
//! with `key_dir_unsafe` and `key_text_bad_char`. `stage_failed` is a refusal: the key file
//! was not touched (001c4 N2).
//!
//! The site's own file inside the container is written by the container itself (`pct exec`),
//! never by the host through the container's root path (P2a-0 r1 §7b, 5b560 ②); that is
//! P2a-2. Nothing here is for Windows: the host is Linux only.

use crate::opstore::Held;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The mode every key file is written with and must read back with.
pub const KEY_FILE_MODE: u32 = 0o644;

/// The largest key file read back: more than a jump file ever holds (one line per live key
/// of one site), small enough that a file grown by somebody else is not read whole.
pub const KEY_FILE_MAX: u64 = 256 * 1024;

/// Who must own a key file. The host's is [`Owner::ROOT`]; tests use their own user, since
/// only root can give a file to root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub uid: u32,
    pub gid: u32,
}

impl Owner {
    pub const ROOT: Owner = Owner { uid: 0, gid: 0 };
}

/// Reads one key line the way sshd will: the host's is [`SshKeygen`], tests answer from a
/// list.
pub trait KeyLines {
    /// Whether `line` (options, kind, key, comment) is a key line `ssh-keygen -l` reads.
    fn reads(&self, line: &str) -> bool;
}

/// `ssh-keygen -l -f /dev/stdin` by its full path, an empty environment but a fixed PATH,
/// one line on its stdin: exit 0 is "reads".
pub struct SshKeygen;

/// The system ssh-keygen, never one found through a PATH.
pub const SSH_KEYGEN: &str = "/usr/bin/ssh-keygen";

impl KeyLines for SshKeygen {
    fn reads(&self, line: &str) -> bool {
        use std::process::Stdio;
        let mut cmd = crate::dns_check::host_command(SSH_KEYGEN);
        cmd.args(["-l", "-f", "/dev/stdin"])
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else {
            return false;
        };
        let wrote = child
            .stdin
            .take()
            .is_some_and(|mut i| i.write_all(format!("{line}\n").as_bytes()).is_ok());
        let ok = child.wait().is_ok_and(|s| s.success());
        wrote && ok
    }
}

/// What a key file held before it was written: what putting it back writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// There was no file.
    Absent,
    /// The file's bytes.
    Was(Vec<u8>),
}

/// How a write ended when it did not end well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteBad {
    /// Nothing was changed (exit 2).
    Refused(&'static str),
    /// The new file was written but did not read back; the old one is back and read back
    /// (exit 4).
    RolledBack(&'static str),
    /// Neither could be read back: the word, and the file a person must look at (exit 7).
    Stuck(&'static str, PathBuf),
}

impl WriteBad {
    /// The word for the log line (`refused:<word>`, `rolledback:<word>`, `stuck:<word>`).
    pub fn word(&self) -> String {
        match self {
            WriteBad::Refused(w) => format!("refused:{w}"),
            WriteBad::RolledBack(w) => format!("rolledback:{w}"),
            WriteBad::Stuck(w, _) => format!("stuck:{w}"),
        }
    }

    /// The command's exit code (P2a-0 r2 §C).
    pub fn exit_code(&self) -> i32 {
        match self {
            WriteBad::Refused(_) => 2,
            WriteBad::RolledBack(_) => 4,
            WriteBad::Stuck(..) => 7,
        }
    }
}

/// The temporary file next to `path`: the same directory, so the rename never crosses a
/// file system. Its name carries the operation: one left by an operation that was cut does not
/// stop the next (afb95 on sheet 2b r9, L1).
pub fn temp_path(path: &Path, op: &str) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{}.{op}.ez2new", name.unwrap_or_default()))
}

/// Opens `path` for reading without following a link: `Ok(None)` when it is not there.
fn open_nofollow(path: &Path) -> std::io::Result<Option<File>> {
    match OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether the folder of `path` is safe to write in as root: a folder (its own name not a
/// link), owned by `owner`'s user, with no write for group or others; `key_dir_unsafe`
/// otherwise, also when it cannot be read.
pub fn dir_safe(path: &Path, owner: Owner) -> Result<(), &'static str> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let m = fs::symlink_metadata(dir).map_err(|_| "key_dir_unsafe")?;
    if !m.file_type().is_dir() || m.uid() != owner.uid || m.mode() & 0o022 != 0 {
        return Err("key_dir_unsafe");
    }
    Ok(())
}

/// What `path` holds now, as a regular file read without following a link; `Err` with the
/// word when it is a link, not a regular file, too big or unreadable.
pub fn read_before(path: &Path) -> Result<Before, &'static str> {
    // a link: O_NOFOLLOW fails it with ELOOP, but say which it was
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("key_file_is_link");
    }
    let Some(f) = open_nofollow(path).map_err(|_| "key_file_unreadable")? else {
        return Ok(Before::Absent);
    };
    let m = f.metadata().map_err(|_| "key_file_unreadable")?;
    if !m.file_type().is_file() {
        return Err("key_file_not_regular");
    }
    if m.len() > KEY_FILE_MAX {
        return Err("key_file_too_big");
    }
    let mut bytes = Vec::new();
    f.take(KEY_FILE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "key_file_unreadable")?;
    // it may have grown between the stat and the read (001c4 N1): never keep a cut copy
    if bytes.len() as u64 > KEY_FILE_MAX {
        return Err("key_file_too_big");
    }
    Ok(Before::Was(bytes))
}

/// Whether `path` reads back as `want`: a regular file opened without following a link,
/// owned by `owner`, mode 0644, word for word `want`; `None` = it is not there at all.
pub(crate) fn reads_back(path: &Path, owner: Owner, want: Option<&[u8]>) -> bool {
    let Ok(f) = open_nofollow(path) else {
        return false;
    };
    let Some(f) = f else {
        return want.is_none();
    };
    let Some(want) = want else {
        return false;
    };
    let Ok(m) = f.metadata() else {
        return false;
    };
    if !m.file_type().is_file()
        || m.uid() != owner.uid
        || m.gid() != owner.gid
        || m.mode() & 0o7777 != KEY_FILE_MODE
        || m.len() != want.len() as u64
    {
        return false;
    }
    let mut got = Vec::new();
    f.take(KEY_FILE_MAX + 1).read_to_end(&mut got).is_ok() && got == want
}

/// Puts `bytes` at `path` by the temporary file and a rename: the temporary file must not be
/// there yet; it is owned by `owner`, mode 0644, synced, then renamed and the directory
/// synced. A temporary file this wrote and could not rename is removed again.
pub(crate) fn swap_in(
    path: &Path,
    bytes: &[u8],
    owner: Owner,
    op: &str,
) -> Result<(), &'static str> {
    let tmp = temp_path(path, op);
    let mut f = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(KEY_FILE_MODE)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&tmp)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err("temp_exists"),
        Err(_) => return Err("stage_failed"),
    };
    let written = f
        .write_all(bytes)
        .and_then(|_| std::os::unix::fs::fchown(&f, Some(owner.uid), Some(owner.gid)))
        // the mode given at create is cut by the umask: set it whole
        .and_then(|_| f.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE)))
        .and_then(|_| f.sync_all());
    drop(f);
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("stage_failed");
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("swap_failed");
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|_| "swap_failed")
}

/// Puts back what [`read_before`] kept, by the same steps, and reads it back: the kept bytes
/// written whole, or the file removed when there was none. `Ok` only when it reads back.
pub fn put_back(held: &Held, path: &Path, before: &Before, owner: Owner) -> Result<(), ()> {
    dir_safe(path, owner).map_err(|_| ())?;
    put_back_unlocked(path, before, owner, held.op())
}

fn put_back_unlocked(path: &Path, before: &Before, owner: Owner, op: &str) -> Result<(), ()> {
    match before {
        Before::Absent => {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(()),
            }
            let dir = path.parent().unwrap_or(Path::new("."));
            let _ = File::open(dir).and_then(|d| d.sync_all());
            if reads_back(path, owner, None) {
                Ok(())
            } else {
                Err(())
            }
        }
        Before::Was(bytes) => {
            // what was there might be refused by ssh-keygen today: it goes back as it was
            swap_in(path, bytes, owner, op).map_err(|_| ())?;
            if reads_back(path, owner, Some(bytes)) {
                Ok(())
            } else {
                Err(())
            }
        }
    }
}

/// Writes `text` as the key file at `path`, under the host lock, by the steps in this
/// module's notes; returns what was there before, for the caller to put back if a later
/// step of its own fails. Every line of `text` must be read by `lines`; an empty text is an
/// empty file (a site with no live key: nobody comes in).
pub fn write_key_file(
    held: &Held,
    path: &Path,
    text: &str,
    owner: Owner,
    lines: &dyn KeyLines,
) -> Result<Before, WriteBad> {
    write_key_file_then(held, path, text, owner, lines, |_| {})
}

/// [`write_key_file`] with `between` run after the rename and before the read-back: tests
/// change the file there to see the read-back put the old one back.
fn write_key_file_then(
    held: &Held,
    path: &Path,
    text: &str,
    owner: Owner,
    lines: &dyn KeyLines,
    between: impl FnOnce(&Path),
) -> Result<Before, WriteBad> {
    dir_safe(path, owner).map_err(WriteBad::Refused)?;
    let before = read_before(path).map_err(WriteBad::Refused)?;
    if text.contains(['\r', '\0']) {
        return Err(WriteBad::Refused("key_text_bad_char"));
    }
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(WriteBad::Refused("key_text_unended"));
    }
    if text.lines().any(|l| !lines.reads(l)) {
        return Err(WriteBad::Refused("keygen_rejects_line"));
    }
    match swap_in(path, text.as_bytes(), owner, held.op()) {
        Ok(()) => {}
        // the temporary file was there before us: not ours, nothing touched (the caller's log
        // line names [`temp_path`], 001c4 N4)
        Err("temp_exists") => return Err(WriteBad::Refused("temp_exists")),
        // the temporary file could not be written: the key file was never touched, so this
        // is a refusal, not a roll-back (001c4 N2)
        Err("stage_failed") => return Err(WriteBad::Refused("stage_failed")),
        // the rename or the directory sync failed (`swap_failed`: the file may or may not be
        // the new one); put the old one back all the same and read it back
        Err(w) => {
            return match put_back_unlocked(path, &before, owner, held.op()) {
                Ok(()) => Err(WriteBad::RolledBack(w)),
                Err(()) => Err(WriteBad::Stuck(w, path.to_path_buf())),
            }
        }
    }
    between(path);
    if reads_back(path, owner, Some(text.as_bytes())) {
        return Ok(before);
    }
    match put_back_unlocked(path, &before, owner, held.op()) {
        Ok(()) => Err(WriteBad::RolledBack("readback_differs")),
        Err(()) => Err(WriteBad::Stuck("readback_differs", path.to_path_buf())),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::opstore::{with_held, LockPaths};
    use std::cell::RefCell;

    const OP: &str = "20261210T000000Z-5a5b5c5d";
    const BOOT: &str = "0b0b0b0b-0000-4000-8000-000000000001";
    const LINE_A: &str = "restrict,port-forwarding,permitopen=\"10.77.0.12:22\",expiry-time=\"202701010000Z\",command=\"/usr/sbin/nologin\" ssh-ed25519 AAAAa a@x\n";
    const LINE_B: &str = "restrict,port-forwarding,permitopen=\"10.77.0.12:22\",expiry-time=\"202701010000Z\",command=\"/usr/sbin/nologin\" ssh-ed25519 AAAAb b@x\n";

    /// Reads every line but those holding a word it was told to refuse; counts what it read.
    struct Lines {
        refuse: &'static str,
        asked: RefCell<usize>,
    }

    impl KeyLines for Lines {
        fn reads(&self, line: &str) -> bool {
            *self.asked.borrow_mut() += 1;
            self.refuse.is_empty() || !line.contains(self.refuse)
        }
    }

    fn all() -> Lines {
        Lines {
            refuse: "",
            asked: RefCell::new(0),
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "aib-sshkeywrite-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("proc")).unwrap();
        fs::create_dir_all(d.join("keys")).unwrap();
        d
    }

    /// The host lock under `d`, held by this process as `op`, with the fake `/proc` it needs.
    fn locked<T>(d: &Path, f: impl FnOnce(&Held) -> T) -> T {
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        fs::write(&p.boot_id, format!("{BOOT}\n")).unwrap();
        let pid = 4321;
        let pd = p.proc_root.join(pid.to_string());
        fs::create_dir_all(&pd).unwrap();
        let mut stat = format!("{pid} (aib-cloud-host) S");
        for _ in 0..18 {
            stat.push_str(" 0");
        }
        stat.push_str(" 77 0 0\n");
        fs::write(pd.join("stat"), stat).unwrap();
        let mut out = None;
        with_held(&p, OP, pid, |h| {
            out = Some(f(h));
            Ok(())
        })
        .unwrap();
        out.unwrap()
    }

    /// The owner a test can give its files: its own user and the group its files get.
    fn me(d: &Path) -> Owner {
        let m = fs::metadata(d).unwrap();
        Owner {
            uid: m.uid(),
            gid: m.gid(),
        }
    }

    fn put(path: &Path, bytes: &[u8], mode: u32) {
        fs::write(path, bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// A new file: written whole, 0644, read back; nothing left beside it; every line asked.
    #[test]
    fn a_new_key_file_is_written_whole_and_read_back() {
        let d = scratch("new");
        let f = d.join("keys/ez2j-site1");
        let lines = all();
        let text = format!("{LINE_A}{LINE_B}");
        let got = locked(&d, |h| write_key_file(h, &f, &text, me(&d), &lines));
        assert_eq!(got, Ok(Before::Absent));
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        assert_eq!(fs::metadata(&f).unwrap().mode() & 0o7777, 0o644);
        assert!(!temp_path(&f, OP).exists(), "reason: temp_gone");
        assert_eq!(*lines.asked.borrow(), 2, "reason: every_line_asked");
        // and an empty text is an empty file: nobody comes in
        let again = locked(&d, |h| write_key_file(h, &f, "", me(&d), &all()));
        assert_eq!(again, Ok(Before::Was(text.into_bytes())));
        assert_eq!(fs::read(&f).unwrap(), b"");
    }

    /// A temporary file already there is somebody's: refused, not written over, the key file
    /// untouched (P2a-0 r1 §11).
    #[test]
    fn a_temporary_file_already_there_is_not_written_over() {
        let d = scratch("temp");
        let f = d.join("keys/ez2j-site1");
        put(&f, LINE_A.as_bytes(), 0o644);
        put(&temp_path(&f, OP), b"somebody else's\n", 0o600);
        let got = locked(&d, |h| write_key_file(h, &f, LINE_B, me(&d), &all()));
        assert_eq!(got, Err(WriteBad::Refused("temp_exists")));
        assert_eq!(got.unwrap_err().exit_code(), 2);
        assert_eq!(fs::read(temp_path(&f, OP)).unwrap(), b"somebody else's\n");
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
    }

    /// A line ssh-keygen cannot read: nothing written, no temporary file, the file as it was.
    #[test]
    fn a_line_ssh_keygen_cannot_read_stops_the_write() {
        let d = scratch("keygen");
        let f = d.join("keys/ez2j-site1");
        put(&f, LINE_A.as_bytes(), 0o644);
        let lines = Lines {
            refuse: "AAAAb",
            asked: RefCell::new(0),
        };
        let text = format!("{LINE_A}{LINE_B}");
        let got = locked(&d, |h| write_key_file(h, &f, &text, me(&d), &lines));
        assert_eq!(got, Err(WriteBad::Refused("keygen_rejects_line")));
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
        assert!(!temp_path(&f, OP).exists());
        // a text whose last line is not ended is refused too: sshd would glue the next to it
        let cut = locked(&d, |h| {
            write_key_file(h, &f, LINE_B.trim_end(), me(&d), &all())
        });
        assert_eq!(cut, Err(WriteBad::Refused("key_text_unended")));
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
    }

    /// The key file is a link: refused, the link and what it points at untouched.
    #[test]
    fn a_key_file_that_is_a_link_is_refused() {
        let d = scratch("link");
        let f = d.join("keys/ez2j-site1");
        let elsewhere = d.join("elsewhere");
        put(&elsewhere, b"not a key file\n", 0o644);
        std::os::unix::fs::symlink(&elsewhere, &f).unwrap();
        let got = locked(&d, |h| write_key_file(h, &f, LINE_A, me(&d), &all()));
        assert_eq!(got, Err(WriteBad::Refused("key_file_is_link")));
        assert!(fs::symlink_metadata(&f).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(&elsewhere).unwrap(), b"not a key file\n");
        // a directory where the file should be: refused the same
        let dir = d.join("keys/ez2j-site2");
        fs::create_dir(&dir).unwrap();
        let got = locked(&d, |h| write_key_file(h, &dir, LINE_A, me(&d), &all()));
        assert_eq!(got, Err(WriteBad::Refused("key_file_not_regular")));
    }

    /// The new file does not read back: the old one is put back, read back word for word,
    /// mode 0644; a file that was not there is removed again (P2a-0 r1 §11).
    #[test]
    fn a_file_that_does_not_read_back_is_put_back_as_it_was() {
        let d = scratch("back");
        let f = d.join("keys/ez2j-site1");
        put(&f, LINE_A.as_bytes(), 0o644);
        let got = locked(&d, |h| {
            write_key_file_then(h, &f, LINE_B, me(&d), &all(), |p| {
                fs::write(p, b"changed between\n").unwrap()
            })
        });
        assert_eq!(got, Err(WriteBad::RolledBack("readback_differs")));
        assert_eq!(got.unwrap_err().exit_code(), 4);
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
        assert_eq!(fs::metadata(&f).unwrap().mode() & 0o7777, 0o644);
        assert!(!temp_path(&f, OP).exists());
        // the wrong mode is not reading back either
        let got = locked(&d, |h| {
            write_key_file_then(h, &f, LINE_B, me(&d), &all(), |p| {
                fs::set_permissions(p, fs::Permissions::from_mode(0o666)).unwrap()
            })
        });
        assert_eq!(got, Err(WriteBad::RolledBack("readback_differs")));
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
        // nor a file another user owns: the same file, expected to be another uid's
        assert!(reads_back(&f, me(&d), Some(LINE_A.as_bytes())));
        let not_me = Owner {
            uid: me(&d).uid.wrapping_add(1),
            gid: me(&d).gid,
        };
        assert!(!reads_back(&f, not_me, Some(LINE_A.as_bytes())));
        // a file that was not there: removed again
        let g = d.join("keys/ez2j-site3");
        let got = locked(&d, |h| {
            write_key_file_then(h, &g, LINE_B, me(&d), &all(), |p| {
                fs::write(p, b"changed\n").unwrap()
            })
        });
        assert_eq!(got, Err(WriteBad::RolledBack("readback_differs")));
        assert!(!g.exists(), "reason: absent_put_back_absent");
    }

    /// Putting back reads back too: what was there returns byte for byte, a file that was
    /// not there is gone; a put-back that cannot be read back is an error.
    #[test]
    fn putting_back_reads_back_the_file_as_it_was() {
        let d = scratch("putback");
        let f = d.join("keys/ez2j-site1");
        put(&f, LINE_B.as_bytes(), 0o644);
        let before = Before::Was(LINE_A.as_bytes().to_vec());
        assert_eq!(locked(&d, |h| put_back(h, &f, &before, me(&d))), Ok(()));
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
        assert_eq!(
            locked(&d, |h| put_back(h, &f, &Before::Absent, me(&d))),
            Ok(())
        );
        assert!(!f.exists());
        // the directory is gone: nothing can be put back, and that is said
        let gone = d.join("nodir/ez2j-site1");
        assert_eq!(locked(&d, |h| put_back(h, &gone, &before, me(&d))), Err(()));
    }

    /// The folder: one others may write in, a link to a folder, or one another user owns is
    /// refused before anything is read or written (001c4 L1, afb95 N1); a text with a
    /// carriage return or a NUL is refused (001c4 N3, afb95 N2).
    #[test]
    fn a_key_folder_others_could_change_is_refused() {
        let d = scratch("dir");
        let keys = d.join("keys");
        let f = keys.join("ez2j-site1");
        put(&f, LINE_A.as_bytes(), 0o644);
        fs::set_permissions(&keys, fs::Permissions::from_mode(0o777)).unwrap();
        let got = locked(&d, |h| write_key_file(h, &f, LINE_B, me(&d), &all()));
        assert_eq!(got, Err(WriteBad::Refused("key_dir_unsafe")));
        assert_eq!(
            locked(&d, |h| put_back(h, &f, &Before::Absent, me(&d))),
            Err(())
        );
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            LINE_A,
            "reason: dir_unsafe_untouched"
        );
        fs::set_permissions(&keys, fs::Permissions::from_mode(0o775)).unwrap();
        assert_eq!(
            locked(&d, |h| write_key_file(h, &f, LINE_B, me(&d), &all())),
            Err(WriteBad::Refused("key_dir_unsafe"))
        );
        fs::set_permissions(&keys, fs::Permissions::from_mode(0o755)).unwrap();
        let not_me = Owner {
            uid: me(&d).uid.wrapping_add(1),
            gid: me(&d).gid,
        };
        assert_eq!(
            locked(&d, |h| write_key_file(h, &f, LINE_B, not_me, &all())),
            Err(WriteBad::Refused("key_dir_unsafe"))
        );
        let link = d.join("linkdir");
        std::os::unix::fs::symlink(&keys, &link).unwrap();
        assert_eq!(
            locked(&d, |h| write_key_file(
                h,
                &link.join("ez2j-site1"),
                LINE_B,
                me(&d),
                &all()
            )),
            Err(WriteBad::Refused("key_dir_unsafe"))
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_A);
        // the safe folder takes the write
        assert!(locked(&d, |h| write_key_file(h, &f, LINE_B, me(&d), &all())).is_ok());
        for bad in [
            format!("{}\r\n", LINE_A.trim_end()),
            format!("{}\0\n", LINE_A.trim_end()),
        ] {
            assert_eq!(
                locked(&d, |h| write_key_file(h, &f, &bad, me(&d), &all())),
                Err(WriteBad::Refused("key_text_bad_char"))
            );
        }
        assert_eq!(fs::read_to_string(&f).unwrap(), LINE_B);
    }

    /// The words and the exit codes the command prints (P2a-0 r2 §C).
    #[test]
    fn each_way_a_write_ends_has_its_word_and_exit_code() {
        let p = PathBuf::from("/x");
        assert_eq!(
            WriteBad::Refused("temp_exists").word(),
            "refused:temp_exists"
        );
        assert_eq!(
            WriteBad::RolledBack("readback_differs").word(),
            "rolledback:readback_differs"
        );
        assert_eq!(
            WriteBad::Stuck("readback_differs", p.clone()).word(),
            "stuck:readback_differs"
        );
        assert_eq!(
            [
                WriteBad::Refused("a").exit_code(),
                WriteBad::RolledBack("a").exit_code(),
                WriteBad::Stuck("a", p).exit_code()
            ],
            [2, 4, 7]
        );
        assert_eq!(
            temp_path(Path::new("/etc/ssh/authorized_keys/ez2j-site1"), OP),
            PathBuf::from("/etc/ssh/authorized_keys/.ez2j-site1.20261210T000000Z-5a5b5c5d.ez2new")
        );
    }
}
