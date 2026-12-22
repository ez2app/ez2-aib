//! Fingerprints of the tree as it is now: the same sums `hook/record.cjs` writes.

use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

fn names(dir: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).ok()? {
        out.push(e.ok()?.file_name().to_string_lossy().into_owned());
    }
    Some(out)
}

/// What is asked of the tree now. Remembered until [`Tree::forget`], since many tests read the
/// same packages; a caller forgets after anything ran.
#[derive(Debug, Default)]
pub struct Tree {
    root: PathBuf,
    files: RefCell<BTreeMap<PathBuf, Option<String>>>,
}

impl Tree {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: RefCell::default(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn forget(&self) {
        self.files.borrow_mut().clear();
    }

    /// A recorded path: inside the project it is kept relative, with `/`.
    pub fn at(&self, p: &str) -> PathBuf {
        self.root.join(p) // an absolute one replaces the root
    }

    /// How a path is kept in a record: relative and with `/` inside the project.
    pub fn name(&self, p: &str) -> String {
        match Path::new(p).strip_prefix(&self.root) {
            Ok(r) if r.as_os_str().is_empty() => ".".into(),
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => p.to_owned(),
        }
    }

    /// The sum of a file's bytes; `None` when it cannot be read.
    pub fn file(&self, p: &str) -> Option<String> {
        let at = self.at(p);
        if let Some(s) = self.files.borrow().get(&at) {
            return s.clone();
        }
        let s = std::fs::read(&at).ok().map(|b| sum(&b));
        self.files.borrow_mut().insert(at, s.clone());
        s
    }

    /// The sum of a folder's names; `None` when it cannot be listed.
    pub fn dir(&self, p: &str) -> Option<String> {
        names(&self.at(p)).map(names_sum)
    }

    /// The sum of the names in a folder that are `stem` or begin with `stem.`; a folder that
    /// is not there has none.
    pub fn stem(&self, p: &str, stem: &str) -> String {
        let dotted = format!("{stem}.");
        let mut all = names(&self.at(p)).unwrap_or_default();
        all.retain(|n| n == stem || n.starts_with(&dotted));
        names_sum(all)
    }

    /// `file` (anything that is no folder), `dir` or `none`, through links.
    pub fn stat(&self, p: &str) -> &'static str {
        match std::fs::metadata(self.at(p)) {
            Ok(m) if m.is_dir() => "dir",
            Ok(_) => "file",
            Err(_) => "none",
        }
    }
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
        assert_eq!(t.stem(".", "foo"), none, "another name");
        std::fs::create_dir(d.path().join("foo")).unwrap();
        let with = t.stem(".", "foo");
        assert_ne!(with, none);
        std::fs::write(d.path().join("foo.js"), "").unwrap();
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
}
