//! Windows: folders held open while AI Dev Flow deletes or moves something under them (FLOW
//! 3.4.4 and 6.3; afb95 3.4.4 r1 L1). What `openat(O_NOFOLLOW)` does on macOS and Linux is done
//! here with two rules, since Windows opens by path:
//!
//! - **Held**: each folder on the way is opened without sharing its deletion
//!   (`FILE_FLAG_OPEN_REPARSE_POINT`, so a junction or a link is seen as itself and refused).
//!   While it is held nobody can rename it, delete it, or put another in its place.
//! - **Checked by handle**: an empty folder can still be made a junction in place, so whatever is
//!   opened under a held folder is asked where it really is ([`aib_sys::fileid::final_path`]): its
//!   parent must be the held folder, else it is refused. It is then deleted or renamed by that
//!   same handle, never by its path: what was looked at is what goes.

/// One step of a way down on Windows: a name that names itself only. Not empty, `.` or `..`; no
/// separator, drive or stream (`:`), wildcard or control character; no dot or space at its end
/// (Windows drops those, so it would name another file).
pub fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && !s.ends_with(['.', ' '])
        && !s
            .chars()
            .any(|c| c < ' ' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
}

#[cfg(windows)]
pub use held::{plain_dir, plain_file, Held, READ, REMOVE};

#[cfg(windows)]
mod held {
    use aib_sys::fileid;
    use std::ffi::{OsStr, OsString};
    use std::fs::{File, Metadata, OpenOptions};
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    /// `DELETE | FILE_READ_ATTRIBUTES`: to remove or rename by handle.
    pub const REMOVE: u32 = 0x0001_0080;
    /// `GENERIC_READ`: to read it too.
    pub const READ: u32 = 0x8000_0000;
    /// `FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES`: a folder held.
    const HOLD: u32 = 0x0000_0081;
    /// `FILE_SHARE_READ | FILE_SHARE_WRITE`: no `FILE_SHARE_DELETE`, so it stays where it is.
    const STAYS: u32 = 3;
    /// Every sharing: an entry looked at holds nothing back.
    const SHARED: u32 = 7;
    /// `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT`: folders too, links as
    /// themselves.
    const AS_ITSELF: u32 = 0x0220_0000;
    /// `FILE_ATTRIBUTE_DIRECTORY`, `FILE_ATTRIBUTE_REPARSE_POINT`.
    const DIR: u32 = 0x10;
    const REPARSE: u32 = 0x400;
    const BACKSLASH: u16 = b'\\' as u16;

    /// A folder, and not a junction, mount point or link.
    pub fn plain_dir(m: &Metadata) -> bool {
        m.file_attributes() & (DIR | REPARSE) == DIR
    }

    /// A file, and not a link.
    pub fn plain_file(m: &Metadata) -> bool {
        m.file_attributes() & (DIR | REPARSE) == 0
    }

    fn open(p: &Path, access: u32, share: u32) -> io::Result<(File, Metadata)> {
        let f = OpenOptions::new()
            .access_mode(access)
            .share_mode(share)
            .custom_flags(AS_ITSELF)
            .open(p)?;
        let m = f.metadata()?;
        Ok((f, m))
    }

    /// A real folder held open: it can not be renamed, deleted or replaced until dropped.
    pub struct Held {
        file: File,
        path: PathBuf,
        /// Where it really is, as the system names it, with no `\` at its end.
        real: Vec<u16>,
    }

    impl Held {
        fn of(file: File, m: &Metadata, path: PathBuf) -> io::Result<Held> {
            if !plain_dir(m) {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "not_a_folder"));
            }
            let mut real = fileid::final_path(&file)?;
            if real.last() == Some(&BACKSLASH) {
                real.pop();
            }
            Ok(Held { file, path, real })
        }

        /// The folder `p` itself, a link at its last step refused.
        pub fn root(p: &Path) -> io::Result<Held> {
            let (f, m) = open(p, HOLD, STAYS)?;
            Held::of(f, &m, p.to_path_buf())
        }

        /// The folder `name` in this one, held; a link or a file refused.
        pub fn down(&self, name: &OsStr) -> io::Result<Held> {
            let path = self.path.join(name);
            let (f, m) = open(&path, HOLD, STAYS)?;
            self.is_parent_of(&f)?;
            Held::of(f, &m, path)
        }

        /// `name` in this folder as itself (a link is the link), open with `access`.
        pub fn entry(&self, name: &OsStr, access: u32) -> io::Result<(File, Metadata)> {
            let (f, m) = open(&self.path.join(name), access, SHARED)?;
            self.is_parent_of(&f)?;
            Ok((f, m))
        }

        /// The open file really is right under this folder, else `moved_elsewhere`.
        fn is_parent_of(&self, f: &File) -> io::Result<()> {
            let at = fileid::final_path(f)?;
            let cut = at.iter().rposition(|c| *c == BACKSLASH).unwrap_or(0);
            if at.get(..cut) == Some(self.real.as_slice()) {
                Ok(())
            } else {
                Err(io::Error::other("moved_elsewhere"))
            }
        }

        /// The names in this folder.
        pub fn names(&self) -> io::Result<Vec<OsString>> {
            let all = std::fs::read_dir(&self.path)?;
            Ok(all.filter_map(Result::ok).map(|e| e.file_name()).collect())
        }

        /// This folder's id, read from the handle that holds it.
        pub fn id(&self) -> io::Result<fileid::FileId> {
            fileid::of_open(&self.file)
        }

        /// `f`, open in `from` as `name`, becomes `to_name` in this folder: never over another
        /// (`AlreadyExists`), never across disks (`CrossesDevices`). When it did not land right
        /// under this folder it is given its old name back and the move is refused.
        pub fn take(
            &self,
            f: &File,
            from: &Held,
            name: &OsStr,
            to_name: &OsStr,
        ) -> io::Result<()> {
            fileid::rename_open(f, &self.path.join(to_name))?;
            let landed = self.is_parent_of(f);
            if landed.is_err() {
                if let Err(e) = fileid::rename_open(f, &from.path.join(name)) {
                    tracing::warn!(error = %e, "dev-flow: a file moved to the wrong folder could not be given its name back");
                }
            }
            landed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WH1: a name that would name another file, a stream, a drive or a folder up is refused.
    #[test]
    fn a_name_names_itself_only() {
        for good in ["a.txt", "target", ".git", "a name with .. and 字", "x-1212"] {
            assert!(name_ok(good), "reason: refused {good}");
        }
        for bad in [
            "", ".", "..", "a.", "a ", "a/b", "a\\b", "a:b", "C:", "a*", "a?", "a\nb", "a|b",
        ] {
            assert!(!name_ok(bad), "reason: taken {bad:?}");
        }
    }

    /// WH2: a held folder can not be renamed or deleted, a junction is not held, and what is
    /// opened through a junction is refused.
    #[cfg(windows)]
    #[test]
    fn a_held_folder_stays_and_a_junction_is_refused() {
        use std::ffi::OsStr;
        let d = tempfile::tempdir().expect("tempdir");
        let root = d.path().canonicalize().expect("real");
        let (a, out) = (root.join("a"), root.join("out"));
        std::fs::create_dir_all(a.join("in")).expect("a");
        std::fs::create_dir(&out).expect("out");
        std::fs::write(out.join("f"), b"f").expect("f");
        aib_sys::winlink::junction(&a.join("ln"), &out).expect("junction");
        let held = Held::root(&a).expect("held");
        assert!(
            std::fs::rename(&a, root.join("b")).is_err(),
            "reason: renamed_while_held"
        );
        assert!(
            held.down(OsStr::new("ln")).is_err(),
            "reason: junction_held"
        );
        assert!(
            held.entry(OsStr::new("ln\\f"), REMOVE).is_err(),
            "reason: through_a_junction"
        );
        assert!(held.down(OsStr::new("in")).is_ok());
        let (f, m) = held
            .entry(OsStr::new("ln"), REMOVE)
            .expect("the link itself");
        assert!(!plain_dir(&m) && !plain_file(&m));
        aib_sys::fileid::remove_now(&f).expect("the link goes");
        drop(f);
        assert!(out.join("f").exists(), "reason: deleted_through_a_junction");
        drop(held);
        std::fs::rename(&a, root.join("b")).expect("free again");
    }
}
