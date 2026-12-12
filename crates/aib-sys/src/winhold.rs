//! Windows: folders held open while AI Dev Flow deletes or moves something under them (FLOW
//! 3.4.4 and 6.3; afb95 3.4.4 r1 L1). What `openat(O_NOFOLLOW)` does on macOS and Linux is done
//! here with two rules, since Windows opens by path:
//!
//! - **Held**: each folder on the way is opened without sharing its deletion
//!   (`FILE_FLAG_OPEN_REPARSE_POINT`, so a junction or a link is seen as itself and refused).
//!   While it is held nobody can rename it, delete it, or put another in its place.
//! - **Checked by handle**: an empty folder can still be made a junction in place, so whatever is
//!   opened under a held folder is asked where it really is ([`crate::fileid::final_path`]): its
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

/// Whether the last step of where a file really is (UTF-16) is the name it was opened by: the
/// same, or the same but for the case of ASCII letters. An 8.3 short name (`GIT~1` for `.git`)
/// opens the long name's file and is not (afb95 int7 L1, 18992 int7 N1).
pub fn same_name(real: &[u16], asked: &[u16]) -> bool {
    let low = |c: &u16| match u8::try_from(*c) {
        Ok(b) => u16::from(b.to_ascii_lowercase()),
        Err(_) => *c,
    };
    real.len() == asked.len() && real.iter().zip(asked).all(|(a, b)| low(a) == low(b))
}

#[cfg(windows)]
pub use held::{plain_dir, plain_file, Held, READ, REMOVE};

#[cfg(windows)]
mod held {
    use crate::fileid;
    use std::ffi::{OsStr, OsString};
    use std::fs::{File, Metadata, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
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
            self.holds(&f, name)?;
            Held::of(f, &m, path)
        }

        /// `name` in this folder as itself (a link is the link), open with `access`.
        pub fn entry(&self, name: &OsStr, access: u32) -> io::Result<(File, Metadata)> {
            let (f, m) = open(&self.path.join(name), access, SHARED)?;
            self.holds(&f, name)?;
            Ok((f, m))
        }

        /// The open file really is `name` right under this folder, else `moved_elsewhere` or
        /// `another_name`.
        pub(super) fn holds(&self, f: &File, name: &OsStr) -> io::Result<()> {
            let at = fileid::final_path(f)?;
            let cut = at.iter().rposition(|c| *c == BACKSLASH).unwrap_or(0);
            if at.get(..cut) == Some(self.real.as_slice()) {
                let asked: Vec<u16> = name.encode_wide().collect();
                if super::same_name(at.get(cut + 1..).unwrap_or_default(), &asked) {
                    Ok(())
                } else {
                    Err(io::Error::other("another_name"))
                }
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
        /// under this folder it is given its old name back and the move is refused; when even that
        /// fails the error says so (the caller keeps the record).
        pub fn take(
            &self,
            f: &File,
            from: &Held,
            name: &OsStr,
            to_name: &OsStr,
        ) -> io::Result<()> {
            fileid::rename_open(f, &self.path.join(to_name))?;
            let Err(why) = self.holds(f, to_name) else {
                return Ok(());
            };
            match fileid::rename_open(f, &from.path.join(name)) {
                Ok(()) => Err(why),
                Err(e) => Err(io::Error::other(format!("{why}; not_put_back: {e}"))),
            }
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

    /// WH7: a file opened by its short name is not the file asked for; a letter's case is.
    #[test]
    fn a_short_name_is_not_the_files_own() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        for (real, asked) in [("target", "Target"), ("字.txt", "字.TXT")] {
            assert!(same_name(&w(real), &w(asked)), "reason: refused {asked}");
        }
        for (real, asked) in [(".git", "GIT~1"), ("target", "targe"), ("ä", "Ä"), ("a", "")] {
            assert!(!same_name(&w(real), &w(asked)), "reason: taken {asked}");
        }
    }

    /// WH2: a held folder can not be renamed or deleted, a junction is not held, and what is
    /// opened through a junction is refused.
    #[cfg(windows)]
    #[test]
    fn a_held_folder_stays_and_a_junction_is_refused() {
        use std::ffi::OsStr;
        use std::fs::File;
        let d = std::env::temp_dir().join(format!("aib-sys-winhold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir(&d).expect("tmp");
        let root = d.canonicalize().expect("real");
        let (a, out) = (root.join("a"), root.join("out"));
        std::fs::create_dir_all(a.join("in")).expect("a");
        std::fs::create_dir(&out).expect("out");
        std::fs::write(out.join("f"), b"f").expect("f");
        crate::winlink::junction(&a.join("ln"), &out).expect("junction");
        let held = Held::root(&a).expect("held");
        assert!(
            std::fs::rename(&a, root.join("b")).is_err(),
            "reason: renamed_while_held"
        );
        assert!(
            std::fs::rename(&root, root.with_extension("gone")).is_err(),
            "reason: parent_renamed_while_held"
        );
        assert!(
            held.down(OsStr::new("ln")).is_err(),
            "reason: junction_held"
        );
        assert!(
            held.entry(OsStr::new("ln\\f"), REMOVE).is_err(),
            "reason: through_a_junction"
        );
        // the same name under another folder: the folder itself is looked at, not the name only
        // (aeb5c int8 M1)
        let elsewhere = File::open(out.join("f")).expect("open");
        let said = held.holds(&elsewhere, OsStr::new("f"));
        assert_eq!(
            said.map_err(|e| e.to_string()),
            Err("moved_elsewhere".to_owned()),
            "reason: another_folders_file_held"
        );
        drop(elsewhere);
        assert!(held.down(OsStr::new("in")).is_ok());
        // where the disk makes 8.3 names, one opens the long name's folder and is refused
        std::fs::create_dir(a.join("a-long-name")).expect("long");
        if a.join("A-LONG~1").exists() {
            assert!(
                held.down(OsStr::new("A-LONG~1")).is_err(),
                "reason: short_name_held"
            );
        }
        let (f, m) = held
            .entry(OsStr::new("ln"), REMOVE)
            .expect("the link itself");
        assert!(!plain_dir(&m) && !plain_file(&m));
        crate::fileid::remove_now(&f).expect("the link goes");
        drop(f);
        assert!(out.join("f").exists(), "reason: deleted_through_a_junction");
        drop(held);
        std::fs::rename(&a, root.join("b")).expect("free again");
        let _ = std::fs::remove_dir_all(&d);
    }
}
