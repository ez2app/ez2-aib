//! Files read and written, and folders made, without following a link: one place for what
//! `plugin_sig` did on its own (its `read_plain`), now shared by `design_put` and, later, the
//! artifact posts and file cards (DESIGN-artifact-post-aibd r2; afb95 r44-integration N1).
//!
//! - [`read`]: a plain file's bytes (unix `O_NOFOLLOW`; Windows the reparse point itself,
//!   refused), checked again on the opened handle, at most `max` bytes.
//! - [`dir_in`]: one folder made (or found) right under a plain folder, each level checked: the
//!   folder above is not a link, the name is one plain part, the folder is not a link.
//! - [`write_new`]: a new file, never over another nor through a link (unix 0600).
//!
//! No platform code is anywhere else for these; the differences are the `cfg` blocks here.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Why a plain read was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plain {
    /// a link, not a plain file, or it cannot be opened
    Unsafe,
    /// more than `max` bytes
    TooBig,
}

/// A plain file opened without following a link (Windows: the reparse point itself, refused),
/// checked again on the opened handle.
fn open_plain(p: &Path) -> Result<std::fs::File, Plain> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        o.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let f = o.open(p).map_err(|_| Plain::Unsafe)?;
    let m = f.metadata().map_err(|_| Plain::Unsafe)?;
    if m.file_type().is_symlink() || !m.is_file() {
        return Err(Plain::Unsafe);
    }
    Ok(f)
}

/// A plain file's bytes ([`open_plain`]), at most `max` bytes (more: [`Plain::TooBig`]).
pub fn read(p: &Path, max: u64) -> Result<Vec<u8>, Plain> {
    let mut bytes = Vec::new();
    open_plain(p)?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Plain::Unsafe)?;
    if bytes.len() as u64 > max {
        return Err(Plain::TooBig);
    }
    Ok(bytes)
}

/// A plain file's first `max` bytes ([`open_plain`]) and whether there was more.
pub fn read_head(p: &Path, max: u64) -> Result<(Vec<u8>, bool), Plain> {
    let mut bytes = Vec::new();
    open_plain(p)?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Plain::Unsafe)?;
    let more = bytes.len() as u64 > max;
    bytes.truncate(usize::try_from(max).unwrap_or(usize::MAX));
    Ok((bytes, more))
}

/// `p` is inside `root` by parts, and `root` and every folder between it and `p` is a plain
/// folder: no link at any level (a Windows junction is a link to std's `is_symlink`), afb95
/// REVIEW-r45-designput-artifact M1: O_NOFOLLOW guards only the last part. `p` itself is not
/// looked at here (its own read does that).
pub fn plain_under(root: &Path, p: &Path) -> bool {
    let Ok(rest) = p.strip_prefix(root) else {
        return false;
    };
    let parts: Vec<std::path::Component> = rest.components().collect();
    let Some((last, folders)) = parts.split_last() else {
        return false;
    };
    if !matches!(last, std::path::Component::Normal(_)) || !is_plain_dir(root) {
        return false;
    }
    let mut at = root.to_path_buf();
    for c in folders {
        let std::path::Component::Normal(n) = c else {
            return false;
        };
        at.push(n);
        if !is_plain_dir(&at) {
            return false;
        }
    }
    true
}

/// A folder itself, not a link to one.
pub fn is_plain_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir())
}

/// One part of a path that names a file or folder right here: not empty, not `.` or `..`, no
/// separator, no drive, no NUL.
pub fn one_part(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// `root/name`, a folder made if it is not there: `root` is a plain folder, `name` one part,
/// and what is there (or was made) a plain folder; any link at either level: refused, nothing
/// made through it.
pub fn dir_in(root: &Path, name: &str) -> std::io::Result<PathBuf> {
    let refused = |why: &str| std::io::Error::other(why.to_owned());
    if !one_part(name) {
        return Err(refused("not one part"));
    }
    if !is_plain_dir(root) {
        return Err(refused("the folder above is not a plain folder"));
    }
    let d = root.join(name);
    match std::fs::symlink_metadata(&d) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // made right here, never through a link: create_dir does not follow one at its end
            if let Err(e) = std::fs::create_dir(&d) {
                if e.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
        Err(e) => return Err(e),
    }
    // checked once it is there (made by another at the same time, or swapped for a link)
    if !is_plain_dir(&d) {
        return Err(refused("not a plain folder"));
    }
    Ok(d)
}

/// A new file at `p` (never over a file or through a link), flushed; unix 0600.
pub fn write_new(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    let mut f = o.open(p)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// A junction at `at` to the folder `to`, for tests: cmd's built-in `mklink /J` (no privilege
/// needed). One that cannot be made fails the test, never skips it.
#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used)]
pub(crate) fn test_junction(at: &Path, to: &Path) {
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join("cmd.exe");
    let made = std::process::Command::new(cmd)
        .args(["/c", "mklink", "/J"])
        .arg(at)
        .arg(to)
        .status()
        .unwrap()
        .success();
    assert!(made, "mklink /J failed");
    assert!(
        std::fs::read_dir(at).is_ok(),
        "the junction does not lead anywhere"
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Windows: a junction is a link. The folder itself, the folder above it, or a folder on the
    /// way to a file being one is refused, nothing is made through it, and a read of one is
    /// Unsafe (afb95 W1).
    #[cfg(windows)]
    #[test]
    fn a_junction_is_a_link_at_every_level() {
        let (t, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(elsewhere.path().join("notes.md"), b"x").unwrap();
        let root = t.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let j = root.join("design");
        test_junction(&j, elsewhere.path());
        assert!(!is_plain_dir(&j), "reason: junction_is_plain");
        assert!(
            dir_in(&root, "design").is_err(),
            "reason: junction_folder_taken"
        );
        assert_eq!(read(&j, 5), Err(Plain::Unsafe), "reason: junction_read");
        assert!(
            !plain_under(&root, &j.join("notes.md")),
            "reason: junction_folder_inside"
        );
        let up = t.path().join("up");
        test_junction(&up, elsewhere.path());
        assert!(
            dir_in(&up, "design").is_err(),
            "reason: junction_above_taken"
        );
        assert!(
            !plain_under(&up, &up.join("notes.md")),
            "reason: junction_root_inside"
        );
        assert!(
            !elsewhere.path().join("design").exists(),
            "reason: made_through_a_junction"
        );
    }

    /// A plain file reads; more than `max` is TooBig; a folder is Unsafe; a link to a plain file
    /// is Unsafe.
    #[test]
    fn a_plain_read_takes_a_plain_file_only() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a.txt");
        std::fs::write(&f, b"12345").unwrap();
        assert_eq!(read(&f, 5).unwrap(), b"12345");
        assert_eq!(read(&f, 4), Err(Plain::TooBig), "reason: over_max_read");
        assert_eq!(read(t.path(), 5), Err(Plain::Unsafe));
        assert_eq!(
            read_head(&f, 3).unwrap(),
            (b"123".to_vec(), true),
            "reason: head_not_cut"
        );
        assert_eq!(read_head(&f, 5).unwrap(), (b"12345".to_vec(), false));
        #[cfg(unix)]
        {
            let l = t.path().join("l.txt");
            std::os::unix::fs::symlink(&f, &l).unwrap();
            assert_eq!(read(&l, 5), Err(Plain::Unsafe), "reason: link_followed");
        }
    }

    /// A folder is made under a plain folder, found again the second time; a name of more than
    /// one part is refused; a link in its place, or a folder above that is a link, is refused
    /// and nothing is made through it.
    #[test]
    fn a_folder_is_made_with_no_link_at_any_level() {
        let t = tempfile::tempdir().unwrap();
        let d = dir_in(t.path(), "design").unwrap();
        assert!(is_plain_dir(&d));
        assert_eq!(dir_in(t.path(), "design").unwrap(), d);
        for bad in ["", ".", "..", "a/b", "a\\b", "c:x"] {
            assert!(dir_in(t.path(), bad).is_err(), "reason: not_one_part {bad}");
        }
        #[cfg(unix)]
        {
            let elsewhere = tempfile::tempdir().unwrap();
            let root = t.path().join("root");
            std::fs::create_dir(&root).unwrap();
            std::os::unix::fs::symlink(elsewhere.path(), root.join("design")).unwrap();
            assert!(
                dir_in(&root, "design").is_err(),
                "reason: link_folder_taken"
            );
            let up = t.path().join("up");
            std::os::unix::fs::symlink(elsewhere.path(), &up).unwrap();
            assert!(dir_in(&up, "design").is_err(), "reason: link_above_taken");
            assert!(
                !elsewhere.path().join("design").exists(),
                "reason: made_through_a_link"
            );
        }
    }

    /// Inside by parts with every folder between plain: a folder that is a link one level
    /// down, a `..` part, the root itself or a path elsewhere is not inside.
    #[test]
    fn under_a_root_means_no_link_at_any_level() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("pending");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        assert!(plain_under(&root, &root.join("a.md")));
        assert!(plain_under(&root, &root.join("sub").join("a.md")));
        assert!(!plain_under(&root, &root), "reason: root_inside");
        assert!(!plain_under(&root, &t.path().join("a.md")));
        assert!(
            !plain_under(&root, &root.join("..").join("a.md")),
            "reason: dotdot_inside"
        );
        assert!(!plain_under(&root, &root.join("none").join("a.md")));
        #[cfg(unix)]
        {
            let elsewhere = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(elsewhere.path(), root.join("x")).unwrap();
            assert!(
                !plain_under(&root, &root.join("x").join("notes.md")),
                "reason: link_folder_inside"
            );
        }
    }

    /// A new file is written once; never over one; never through a link; the owner's only.
    #[test]
    fn a_new_file_is_never_written_over_one() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("x.png");
        write_new(&f, b"one").unwrap();
        assert!(write_new(&f, b"two").is_err(), "reason: written_over");
        assert_eq!(std::fs::read(&f).unwrap(), b"one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&f).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "reason: not_owner_only");
            let target = t.path().join("target");
            let l = t.path().join("l.png");
            std::os::unix::fs::symlink(&target, &l).unwrap();
            assert!(write_new(&l, b"x").is_err(), "reason: link_followed");
            assert!(!target.exists(), "reason: link_followed");
        }
    }
}
