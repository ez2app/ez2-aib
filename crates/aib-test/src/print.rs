//! Fingerprints of the tree as it is now: the same sums `hook/record.cjs` writes.

use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sum(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Several parts as one sum, each with its length before it: `ab`+`c` is not `a`+`bc`.
pub fn sum_of(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    hex(&h.finalize())
}

/// Names as Node sorts and joins them (by UTF-16 unit), summed.
fn names_sum(mut names: Vec<String>) -> String {
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    sum(names.join("\n").as_bytes())
}

/// macOS and Windows find `Foo.js` for `foo`.
const NO_CASE: bool = cfg!(any(windows, target_os = "macos"));

fn low(s: &str) -> String {
    if NO_CASE {
        s.to_lowercase()
    } else {
        s.to_owned()
    }
}

/// What a folder holds: the names, each with `d`, `f` or `l` (folder, file, link).
type Names = Option<Vec<(String, char)>>;

fn list(dir: &Path) -> Names {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).ok()? {
        let e = e.ok()?;
        let kind = match e.file_type() {
            Ok(k) if k.is_dir() => 'd',
            Ok(k) if k.is_symlink() => 'l',
            Ok(k) if k.is_file() => 'f',
            Ok(k) => other(k).chars().next().unwrap_or('o'),
            _ => 'o',
        };
        out.push((e.file_name().to_string_lossy().into_owned(), kind));
    }
    Some(out)
}

/// What is asked of the tree now. Remembered until [`Tree::forget`], since many tests read the
/// same packages; a caller forgets after anything ran.
#[derive(Debug, Default)]
pub struct Tree {
    root: PathBuf,
    files: RefCell<BTreeMap<PathBuf, Option<String>>>,
    folders: RefCell<BTreeMap<PathBuf, Rc<Names>>>,
    links: RefCell<BTreeMap<PathBuf, Option<String>>>,
}

impl Tree {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            ..Self::default()
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn forget(&self) {
        self.files.borrow_mut().clear();
        self.folders.borrow_mut().clear();
        self.links.borrow_mut().clear();
    }

    /// A recorded path: inside the project it is kept relative, with `/`.
    pub fn at(&self, p: &str) -> PathBuf {
        self.root.join(p) // an absolute one replaces the root
    }

    /// How a path is kept in a record: relative and with `/` inside the project.
    pub fn name(&self, p: &str) -> String {
        match Path::new(p).strip_prefix(&self.root) {
            Ok(r) if r.as_os_str().is_empty() => ".".into(),
            Ok(r) if cfg!(windows) => r.to_string_lossy().replace('\\', "/"),
            Ok(r) => r.to_string_lossy().into_owned(),
            Err(_) => p.to_owned(),
        }
    }

    /// The sum of a file's bytes; `None` when it cannot be read.
    pub fn file(&self, p: &str) -> Option<String> {
        let at = self.at(p);
        if let Some(s) = self.files.borrow().get(&at) {
            return s.clone();
        }
        // a pipe would be waited for
        let is = std::fs::metadata(&at).is_ok_and(|m| m.is_file());
        let s = is
            .then(|| std::fs::read(&at).ok().map(|b| sum(&b)))
            .flatten();
        self.files.borrow_mut().insert(at, s.clone());
        s
    }

    fn folder(&self, p: &str) -> Rc<Names> {
        let at = self.at(p);
        if let Some(n) = self.folders.borrow().get(&at) {
            return n.clone();
        }
        let n = Rc::new(list(&at));
        self.folders.borrow_mut().insert(at, n.clone());
        n
    }

    /// The sum of a folder's names alone, as the recorder has it.
    pub fn names(&self, p: &str) -> Option<String> {
        let all = self.folder(p);
        let all = all.as_ref().as_ref()?;
        Some(names_sum(all.iter().map(|(n, _)| n.clone()).collect()))
    }

    /// The sum of a folder's names and what each is; `None` when it cannot be listed.
    pub fn dir(&self, p: &str) -> Option<String> {
        let all = self.folder(p);
        let all = all.as_ref().as_ref()?;
        Some(names_sum(
            all.iter().map(|(n, k)| format!("{n}\0{k}")).collect(),
        ))
    }

    /// The sum of the names in a folder that are `stem` or begin with `stem.`; a folder that
    /// is not there has none.
    pub fn stem(&self, p: &str, stem: &str) -> String {
        let stem = low(stem);
        let dotted = format!("{stem}.");
        let all = self.folder(p);
        let hit = all.iter().flatten().filter(|(n, _)| {
            let n = low(n);
            n == stem || n.starts_with(&dotted)
        });
        names_sum(hit.map(|(n, _)| n.clone()).collect())
    }

    /// `file`, `dir`, `pipe`, `socket` or `other` (a device), through links; `link` for one that leads
    /// nowhere; `none`; the last two with the system's number when the reason is another than that
    /// it is not there: a test can tell these apart.
    pub fn there(&self, p: &str) -> String {
        let at = self.at(p);
        let e = match std::fs::metadata(&at) {
            Ok(m) if m.is_dir() => return "dir".into(),
            Ok(m) if m.is_file() => return "file".into(),
            Ok(m) => return other(m.file_type()).into(),
            Err(e) => e,
        };
        let what = match std::fs::symlink_metadata(&at) {
            Ok(_) => "link",
            Err(_) => "none",
        };
        match e.raw_os_error() {
            _ if e.kind() == std::io::ErrorKind::NotFound => what.into(),
            Some(n) if cfg!(unix) => format!("{what}:{n}"),
            _ => format!("{what}:0"),
        }
    }

    /// Everything a test can learn by asking what a thing is like, but when it was last read
    /// (our own reading changes that).
    pub fn like(&self, p: &str) -> String {
        let at = self.at(p);
        let own = std::fs::symlink_metadata(&at)
            .ok()
            .filter(|m| m.file_type().is_symlink())
            .map_or_else(String::new, |m| facts(&m));
        let of = std::fs::metadata(&at).map_or_else(|_| String::new(), |m| facts(&m));
        format!("{} link=[{own}] {of}", self.there(p))
    }

    /// Its rights alone; `None` when it is not there.
    pub fn rights(&self, p: &str) -> Option<String> {
        let m = std::fs::metadata(self.at(p)).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            Some(format!("{:o}", m.permissions().mode() & 0o7777))
        }
        #[cfg(not(unix))]
        Some((!m.permissions().readonly()).to_string())
    }

    /// Size and time of change, as the recorder writes them.
    pub fn size_and_time(&self, p: &str) -> Option<(u64, i128)> {
        let m = std::fs::metadata(self.at(p)).ok()?;
        let t = m.modified().ok()?;
        let ns = match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => i128::try_from(d.as_nanos()).ok()?,
            Err(e) => -i128::try_from(e.duration().as_nanos()).ok()?,
        };
        Some((size(&m), ns))
    }

    /// What a link says; empty when what is there is no link, `None` when nothing is there.
    pub fn link(&self, p: &str) -> Option<String> {
        let at = self.at(p);
        if let Some(l) = self.links.borrow().get(&at) {
            return l.clone();
        }
        let l = match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => std::fs::read_link(&at)
                .ok()
                .map(|to| to.to_string_lossy().into_owned()),
            Ok(_) => Some(String::new()),
            Err(_) => None,
        };
        self.links.borrow_mut().insert(at, l.clone());
        l
    }
}

/// `pipe`, `socket`, or `other`: a test can ask which it is.
#[cfg(unix)]
fn other(t: std::fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt as _;
    if t.is_fifo() {
        "pipe"
    } else if t.is_socket() {
        "socket"
    } else {
        "other"
    }
}

#[cfg(not(unix))]
fn other(_: std::fs::FileType) -> &'static str {
    "other"
}

#[cfg(unix)]
fn size(m: &std::fs::Metadata) -> u64 {
    m.len()
}

/// Node says 0 for a folder there, and so do we.
#[cfg(not(unix))]
fn size(m: &std::fs::Metadata) -> u64 {
    if m.is_dir() {
        0
    } else {
        m.len()
    }
}

#[cfg(unix)]
fn facts(m: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt as _;
    format!(
        "{} {:o} {}:{} {} {}:{} {}.{} {}.{}",
        m.size(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.nlink(),
        m.dev(),
        m.ino(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    )
}

#[cfg(windows)]
fn facts(m: &std::fs::Metadata) -> String {
    use std::os::windows::fs::MetadataExt as _;
    format!(
        "{} {:x} {} {}",
        size(m),
        m.file_attributes(),
        m.last_write_time(),
        m.creation_time()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_do_not_run_together() {
        assert_ne!(sum_of(&[b"ab", b"c"]), sum_of(&[b"a", b"bc"]));
    }

    #[test]
    fn a_stem_is_the_name_itself_or_the_name_and_a_dot() {
        let d = tempfile::tempdir().unwrap();
        let t = Tree::new(d.path());
        let none = t.stem(".", "foo");
        assert_eq!(none, sum(b""));
        std::fs::write(d.path().join("food.js"), "").unwrap();
        t.forget();
        assert_eq!(t.stem(".", "foo"), none, "another name");
        std::fs::create_dir(d.path().join("foo")).unwrap();
        t.forget();
        let with = t.stem(".", "foo");
        assert_ne!(with, none);
        std::fs::write(d.path().join("foo.js"), "").unwrap();
        t.forget();
        assert_ne!(t.stem(".", "foo"), with, "a file that is loaded first");
        assert_eq!(t.stem("not/there", "foo"), none);
    }

    #[test]
    fn a_path_in_the_project_is_kept_relative() {
        let d = tempfile::tempdir().unwrap();
        let t = Tree::new(d.path());
        let p = d.path().join("a").join("b.js");
        assert_eq!(t.name(&p.to_string_lossy()), "a/b.js");
        assert_eq!(t.at("a/b.js"), d.path().join("a/b.js"));
        assert_eq!(t.name(&d.path().to_string_lossy()), ".");
    }
    #[test]
    fn a_folder_says_what_each_name_is_and_like_says_size_and_time() {
        let d = tempfile::tempdir().unwrap();
        let t = Tree::new(d.path());
        let p = d.path().join("x");
        std::fs::write(&p, "1").unwrap();
        let (dir, names, like) = (t.dir("."), t.names("."), t.like("x"));
        assert_eq!(like, t.like("x"));
        std::fs::write(&p, "12").unwrap();
        assert_ne!(t.like("x"), like);
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        t.forget();
        assert_eq!(t.names("."), names);
        assert_ne!(t.dir("."), dir, "a file became a folder");
        assert_eq!(t.like("gone"), "none link=[] ");
    }
}
