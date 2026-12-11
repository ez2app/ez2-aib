//! AI Dev Flow 乙段 3.4.4: what can be cleaned when a task waits for space (做法 r3 §4).
//!
//! - **Whose folder**: only the seat's own work folder as aibd keeps it (the seat's `cwd` in
//!   the main database), read as its real path under `<data>/seat-work`
//!   ([`crate::seats::work_cwd_ok`]): never the folder itself, never a link, never the home
//!   folder or `/`. No path an AI sends is taken.
//! - **What**: only the names of [`NAMES`] (`target`, `node_modules/.cache`; r3 L4: `*.tmp`
//!   out), each a real folder at every step, sized with [`crate::disk_clean::size_of`].
//! - **Busy**: a running program showing a path under the folder leaves every entry
//!   (18992 L3); the programs not read leave them too (R25).
//! - **Which folder** (afb95 r2 M1): the list keeps the folder's id, its device and inode read
//!   from the folder opened without following a link (`O_DIRECTORY | O_NOFOLLOW`); the confirm
//!   opens it again the same way and refuses another (`workdir_changed`).
//! - **Down** (afb95 r2 M1, N1): from that open folder, one level at a time with
//!   `openat(O_NOFOLLOW | O_DIRECTORY)` and `unlinkat`: a link is deleted as a link, never
//!   followed; a folder on another device is left; at most [`MAX_DEPTH`] levels and
//!   [`MAX_SEEN`] entries; each level's folder closed once done. `remove_dir_all` is not used.
//! - **Windows** (afb95 r1 L1): a list is made (a reparse point is a link and is not listed),
//!   but nothing is deleted: [`clean`] says [`NOT_YET_WINDOWS`] until a way by handle
//!   (`FILE_FLAG_OPEN_REPARSE_POINT`, the volume and id checked on the handle, deleted by
//!   `FileDispositionInfo`) has run on a Windows machine. A way by path was there and is gone:
//!   between its look and its `read_dir` a folder put back as a junction led outside.
//!
//! The acts (the list, the confirm) are `dev_flow_queue`'s: page only.

use std::path::{Path, PathBuf};

/// What can be cleaned in a seat's folder: a name, its steps from the folder.
pub const NAMES: [&str; 2] = ["target", "node_modules/.cache"];
/// A list is confirmed within this or made again (afb95 r2 N2).
pub const LIST_TTL_MS: i64 = 10 * 60 * 1000;
/// Levels below a cleaned name.
pub const MAX_DEPTH: usize = 64;
/// Entries one name's cleaning looks at.
pub const MAX_SEEN: u64 = 4_000_000;
/// The Windows way has not run on a Windows machine.
pub const NOT_YET_WINDOWS: &str = "not_yet_windows_verified";
/// Ids of a list.
pub const LIST_ID_PREFIX: &str = "dfl_";
/// Ids of a cleaned entry.
pub const CLEANUP_ID_PREFIX: &str = "dfx_";

/// What happened to one entry of a list.
pub const CLEANED: &str = "cleaned";
/// Some of it left (a link's target, another device, too deep, not removable).
pub const PARTLY: &str = "partly";
/// A program was using the folder: nothing deleted.
pub const BUSY: &str = "busy";
/// Not there when confirmed.
pub const MISSING: &str = "missing";
/// A step down to it was not a real folder: nothing deleted.
pub const NOT_A_FOLDER: &str = "not_a_folder";

/// One entry that can be cleaned: its name in [`NAMES`], its size, whether a program uses it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Found {
    pub name: String,
    pub bytes: u64,
    pub busy: bool,
}

/// What one cleaning did: entries deleted and left.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub removed: u64,
    pub left: u64,
    pub seen: u64,
}

impl Tally {
    pub fn word(&self) -> &'static str {
        if self.left == 0 {
            CLEANED
        } else {
            PARTLY
        }
    }
}

/// The folder is not the one listed (another put there, or now a link).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changed;

/// Why [`clean`] deleted nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotClean {
    /// The folder is not the one listed.
    Changed,
    /// This system's way is not verified ([`NOT_YET_WINDOWS`]): nothing is deleted here.
    NotYetWindows,
}

/// The seat's folder `cwd` as aibd kept it, read as its real path: under `root`
/// (`<data>/seat-work`), not `root` itself, not a link, not `home`, not `/`. `Err` = the word.
pub fn folder_ok(cwd: &str, root: &Path, home: Option<&Path>) -> Result<PathBuf, &'static str> {
    crate::seats::work_cwd_ok(cwd, root)?;
    let Ok(real) = Path::new(cwd).canonicalize() else {
        return Err("work_cwd_outside_root");
    };
    let home = home.and_then(|h| h.canonicalize().ok());
    if real.parent().is_none() || home.as_deref() == Some(real.as_path()) {
        return Err("work_cwd_outside_root");
    }
    Ok(real)
}

/// `name`'s steps from the folder, when `name` is one of [`NAMES`].
fn steps(name: &str) -> Option<Vec<&str>> {
    NAMES.contains(&name).then(|| name.split('/').collect())
}

/// Every step of `name` below `folder` is a real folder (not a link, not a junction).
fn real_dir_below(folder: &Path, name: &str) -> bool {
    let Some(steps) = steps(name) else {
        return false;
    };
    let mut p = folder.to_path_buf();
    for s in steps {
        p.push(s);
        if !aib_sys::fileid::of(&p, false).is_ok_and(|f| f.dir) {
            return false;
        }
    }
    true
}

/// A program shows a path under `folder` (its real path, from [`folder_ok`]); programs not
/// read = busy (R25). A path a program shows another way (afb95 r1 N1: `/var` for
/// `/private/var`, a link) is read as its real path too.
pub fn busy(folder: &Path, procs: Option<&[PathBuf]>) -> bool {
    let real = |p: &PathBuf| p.canonicalize().is_ok_and(|r| r.starts_with(folder));
    let under = |p: &PathBuf| p.starts_with(folder) || real(p);
    procs.is_none_or(|ps| ps.iter().any(under))
}

/// What can be cleaned in `folder` (a real path from [`folder_ok`]) now.
pub fn found(folder: &Path, procs: Option<&[PathBuf]>) -> Vec<Found> {
    let busy = busy(folder, procs);
    let mut out = Vec::new();
    for name in NAMES {
        if !real_dir_below(folder, name) {
            continue;
        }
        let bytes = crate::disk_clean::size_of(&folder.join(name));
        out.push(Found {
            name: name.to_owned(),
            bytes,
            busy,
        });
    }
    out
}

/// The paths every running program shows; `None` when they could not be read.
pub fn procs_now() -> Option<Vec<PathBuf>> {
    let ps = crate::disk_clean::procs_now()?;
    Some(ps.into_iter().flat_map(|p| p.paths).collect())
}

/// The folder's id (device, inode; Windows: volume, file id), the folder opened without
/// following a link at its last step.
pub fn root_id(folder: &Path) -> std::io::Result<(String, String)> {
    #[cfg(unix)]
    {
        let (_fd, st) = at::open_root(folder)?;
        Ok(at::id_of(&st))
    }
    #[cfg(windows)]
    {
        let f = aib_sys::fileid::of(folder, false)?;
        if !f.dir {
            return Err(std::io::Error::other("not_a_folder"));
        }
        Ok((f.volume.to_string(), f.id.to_string()))
    }
}

/// Clean `name` (one of [`NAMES`]) in `folder`, the folder listed as `id`: `Err` when the
/// folder is now another one, or on Windows (nothing deleted there yet, afb95 r1 L1); else
/// what was deleted and left.
pub fn clean(folder: &Path, id: &(String, String), name: &str) -> Result<Tally, NotClean> {
    #[cfg(windows)]
    {
        let _ = (folder, id, name);
        Err(NotClean::NotYetWindows)
    }
    #[cfg(unix)]
    {
        let Some(steps) = steps(name) else {
            return Ok(Tally {
                left: 1,
                ..Tally::default()
            });
        };
        at::clean(folder, id, &steps).map_err(|Changed| NotClean::Changed)
    }
}

/// Unix: each name is one entry of an open folder, never a path; no link followed.
#[cfg(unix)]
mod at {
    use super::{Changed, Tally, MAX_DEPTH, MAX_SEEN};
    use nix::dir::Dir;
    use nix::errno::Errno;
    use nix::fcntl::{openat, OFlag};
    use nix::sys::stat::{fstat, FileStat, Mode};
    use nix::unistd::{unlinkat, UnlinkatFlags};
    use std::ffi::{CStr, CString};
    use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
    use std::path::Path;

    fn dir_flags() -> OFlag {
        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC
    }

    /// The folder `p` itself (a link at its last step refused) and what it is.
    pub fn open_root(p: &Path) -> std::io::Result<(OwnedFd, FileStat)> {
        let fd = nix::fcntl::open(p, dir_flags(), Mode::empty())?;
        let st = fstat(&fd)?;
        Ok((fd, st))
    }

    pub fn id_of(st: &FileStat) -> (String, String) {
        (st.st_dev.to_string(), st.st_ino.to_string())
    }

    /// `name` in `parent` as a folder, never through a link.
    fn open_in(parent: BorrowedFd<'_>, name: &CStr) -> nix::Result<OwnedFd> {
        openat(parent, name, dir_flags(), Mode::empty())
    }

    fn unlink(parent: BorrowedFd<'_>, name: &CStr, how: UnlinkatFlags, t: &mut Tally) {
        match unlinkat(parent, name, how) {
            Ok(()) => t.removed += 1,
            Err(Errno::ENOENT) => {}
            Err(_) => t.left += 1,
        }
    }

    pub fn clean(folder: &Path, id: &(String, String), steps: &[&str]) -> Result<Tally, Changed> {
        let (root, st) = open_root(folder).map_err(|_| Changed)?;
        if id_of(&st) != *id {
            return Err(Changed);
        }
        let mut t = Tally::default();
        let names: Vec<CString> = steps
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let Some((last, between)) = names.split_last() else {
            return Ok(t);
        };
        let mut here = root;
        for s in between {
            here = match open_in(here.as_fd(), s) {
                Ok(fd) => fd,
                Err(_) => {
                    t.left += 1;
                    return Ok(t);
                }
            };
        }
        remove_in(here.as_fd(), last, &st, MAX_DEPTH, &mut t);
        Ok(t)
    }

    /// `name` in `parent` deleted: a link or a file as itself; a folder on the root's device
    /// emptied level by level first, then deleted.
    fn remove_in(
        parent: BorrowedFd<'_>,
        name: &CStr,
        root: &FileStat,
        depth: usize,
        t: &mut Tally,
    ) {
        t.seen += 1;
        let fd = match open_in(parent, name) {
            Ok(fd) => fd,
            Err(Errno::ENOENT) => return,
            Err(Errno::ELOOP | Errno::ENOTDIR) => {
                return unlink(parent, name, UnlinkatFlags::NoRemoveDir, t);
            }
            Err(_) => {
                t.left += 1;
                return;
            }
        };
        let Ok(st) = fstat(&fd) else {
            t.left += 1;
            return;
        };
        if st.st_dev != root.st_dev || depth == 0 || t.seen > MAX_SEEN {
            t.left += 1;
            return;
        }
        let Ok(mut dir) = Dir::from_fd(fd) else {
            t.left += 1;
            return;
        };
        let names: Vec<CString> = dir
            .iter()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_owned())
            .filter(|n| n.as_bytes() != b"." && n.as_bytes() != b"..")
            .collect();
        for n in &names {
            remove_in(dir.as_fd(), n, root, depth - 1, t);
        }
        drop(dir);
        unlink(parent, name, UnlinkatFlags::RemoveDir, t);
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    const NONE_RUNNING: &[PathBuf] = &[];

    /// `<data>/seat-work/<seat>` with `target/a/b.bin` and `node_modules/.cache/c`.
    fn seat_folder(data: &Path, seat: &str) -> PathBuf {
        let f = data.join("seat-work").join(seat);
        let (t, c) = (f.join("target/a"), f.join("node_modules/.cache"));
        fs::create_dir_all(&t).expect("target");
        fs::write(t.join("b.bin"), [7u8; 64]).expect("bin");
        fs::create_dir_all(&c).expect("cache");
        fs::write(c.join("c"), b"cc").expect("c");
        fs::write(f.join("keep.rs"), b"fn main() {}").expect("keep");
        f
    }

    fn names(f: &[Found]) -> Vec<&str> {
        f.iter().map(|x| x.name.as_str()).collect()
    }

    /// 3.4.4 test 1: two seats each with a `target`: a seat's list is its own folder's only;
    /// the names are the table's, a file beside them is never listed.
    #[test]
    fn a_list_is_the_seat_own_folder_and_the_table_names_only() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let _b = seat_folder(d.path(), "wtB");
        let root = d.path().join("seat-work");
        let real = folder_ok(&a.to_string_lossy(), &root, None).expect("ok");
        let got = found(&real, Some(NONE_RUNNING));
        assert_eq!(names(&got), vec!["target", "node_modules/.cache"]);
        assert!(got.iter().all(|f| !f.busy && f.bytes > 0));
        assert!(fs::metadata(a.join("keep.rs")).is_ok());
    }

    /// 3.4.4 test 2 (knife cleaned_outside): a folder not under `<data>/seat-work`, the root
    /// itself, a link, the home folder: not listed.
    #[test]
    fn cleaned_outside() {
        let d = tempfile::tempdir().expect("tempdir");
        let root = d.path().join("seat-work");
        let a = seat_folder(d.path(), "wtA");
        let outside = d.path().join("elsewhere");
        fs::create_dir_all(outside.join("target")).expect("outside");
        let link = root.join("wtL");
        symlink(&outside, &link).expect("link");
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert!(folder_ok(&s(&outside), &root, None).is_err());
        assert!(folder_ok(&s(&root), &root, None).is_err());
        assert!(folder_ok(&s(&link), &root, None).is_err());
        assert!(folder_ok(&s(&a), &root, Some(&a)).is_err());
        assert!(folder_ok("/", &root, None).is_err());
        assert!(folder_ok(&s(&a), &root, None).is_ok());
    }

    /// 3.4.4 test 2: `target` itself a link to a folder outside: not listed, and cleaning it
    /// deletes the link only.
    #[test]
    fn a_target_that_is_a_link_is_not_listed_and_only_the_link_goes() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let outside = d.path().join("elsewhere");
        fs::create_dir_all(&outside).expect("outside");
        fs::write(outside.join("precious"), b"p").expect("precious");
        fs::remove_dir_all(a.join("target")).expect("rm");
        symlink(&outside, a.join("target")).expect("link");
        let listed = found(&a, Some(NONE_RUNNING));
        assert_eq!(names(&listed), vec!["node_modules/.cache"]);
        let id = root_id(&a).expect("id");
        let t = clean(&a, &id, "target").expect("same folder");
        assert_eq!(t.removed, 1);
        assert!(fs::symlink_metadata(a.join("target")).is_err());
        assert!(fs::metadata(outside.join("precious")).is_ok());
    }

    /// Knife cleaned_through_link (r3 L5, the 「刪除不跟連結」 test): a folder under `target`
    /// is a link to a folder outside: the link goes, the file outside stays, the rest of
    /// `target` goes.
    #[test]
    fn cleaned_through_link() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let outside = d.path().join("elsewhere");
        let precious = outside.join("deep/precious");
        fs::create_dir_all(outside.join("deep")).expect("outside");
        fs::write(&precious, b"p").expect("precious");
        symlink(&outside, a.join("target/a/out")).expect("link");
        let id = root_id(&a).expect("id");
        let t = clean(&a, &id, "target").expect("same folder");
        assert_eq!(t.word(), CLEANED);
        assert!(fs::symlink_metadata(a.join("target")).is_err());
        assert!(fs::metadata(&precious).is_ok());
        assert!(fs::metadata(a.join("keep.rs")).is_ok());
    }

    /// `node_modules` a link: `node_modules/.cache` is neither listed nor cleaned through it.
    #[test]
    fn a_step_that_is_a_link_is_not_walked() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let outside = d.path().join("elsewhere");
        let precious = outside.join(".cache/precious");
        fs::create_dir_all(outside.join(".cache")).expect("outside");
        fs::write(&precious, b"p").expect("precious");
        fs::remove_dir_all(a.join("node_modules")).expect("rm");
        symlink(&outside, a.join("node_modules")).expect("link");
        assert_eq!(names(&found(&a, Some(NONE_RUNNING))), vec!["target"]);
        let id = root_id(&a).expect("id");
        let t = clean(&a, &id, "node_modules/.cache").expect("same folder");
        assert_eq!(t.left, 1);
        assert!(fs::metadata(&precious).is_ok());
    }

    /// Knife workdir_swapped (file side): the folder listed, then moved away and another put
    /// in its place, or a link to it: the clean refuses and deletes nothing.
    #[test]
    fn workdir_swapped() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let id = root_id(&a).expect("id");
        let moved = d.path().join("moved");
        fs::rename(&a, &moved).expect("move");
        fs::create_dir_all(a.join("target")).expect("another");
        assert_eq!(clean(&a, &id, "target"), Err(NotClean::Changed));
        assert!(fs::metadata(a.join("target")).is_ok());
        fs::remove_dir_all(&a).expect("rm");
        symlink(&moved, &a).expect("link");
        assert_eq!(clean(&a, &id, "target"), Err(NotClean::Changed));
        assert!(fs::metadata(moved.join("target/a/b.bin")).is_ok());
    }

    /// A program showing a path under the folder, or programs not read: every entry busy.
    #[test]
    fn a_program_in_the_folder_or_none_read_is_busy() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let other = vec![d.path().join("elsewhere").join("cargo")];
        assert!(!busy(&a, Some(other.as_slice())));
        let inside = vec![a.join("target").join("debug").join("aibd")];
        assert!(busy(&a, Some(inside.as_slice())));
        assert!(busy(&a, None));
        assert!(found(&a, None).iter().all(|f| f.busy));
    }

    /// afb95 r1 N1: a program showing the folder another way (through a link to it; on macOS
    /// also `/var` for `/private/var`) is in the folder all the same: busy.
    #[test]
    fn a_program_seen_by_another_path_is_busy() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let real = a.canonicalize().expect("real path");
        let via = d.path().join("via");
        symlink(&a, &via).expect("link");
        let shown = vec![via.join("target/a/b.bin")];
        let seen = busy(&real, Some(shown.as_slice()));
        assert!(seen, "reason: other_path_not_busy");
        let as_given = vec![a.join("target/a/b.bin")];
        assert!(busy(&real, Some(as_given.as_slice())));
    }

    /// A name not in the table is never cleaned.
    #[test]
    fn a_name_not_in_the_table_is_left() {
        let d = tempfile::tempdir().expect("tempdir");
        let a = seat_folder(d.path(), "wtA");
        let id = root_id(&a).expect("id");
        let t = clean(&a, &id, "keep.rs").expect("same folder");
        assert_eq!((t.removed, t.left), (0, 1));
        assert!(fs::metadata(a.join("keep.rs")).is_ok());
    }
}

/// afb95 r1 L1: on Windows a list is made but nothing is deleted (runs on Windows only; not run
/// on this machine).
#[cfg(test)]
#[cfg(windows)]
mod windows_tests {
    use super::*;

    #[test]
    fn windows_cleans_nothing() {
        let d = tempfile::tempdir().expect("tempdir");
        let f = d.path().join("seat-work").join("wtA");
        let t = f.join("target").join("a");
        let bin = t.join("b.bin");
        std::fs::create_dir_all(&t).expect("target");
        std::fs::write(&bin, b"b").expect("bin");
        let listed = found(&f, Some(&[][..]));
        assert_eq!(listed.len(), 1, "reason: not_listed");
        let id = root_id(&f).expect("id");
        let got = clean(&f, &id, "target");
        assert_eq!(got, Err(NotClean::NotYetWindows));
        assert!(bin.exists(), "reason: deleted_on_windows");
    }
}
