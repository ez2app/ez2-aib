//! The small file that says how many knives of one knife file bit (DESIGN-knife-count-18992-1213
//! r3): `--count-file PATH`, for whoever runs many of them. Read off the run, never off the
//! screen. Written once every file is put back; a run that stopped or failed leaves none, and one
//! that is there already is refused, so nobody reads an older run's.

use crate::runner::Summary;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Where the count goes: a new file in a folder that is there, out of the tree `repo`.
#[derive(Debug)]
pub struct CountFile(PathBuf);

impl CountFile {
    /// Asked before the first knife: a place that is no good is said with nothing run.
    pub fn at(repo: &Path, path: &Path) -> Result<CountFile, String> {
        let bad = |why: &str| format!("count file {}: {why}", path.display());
        let path = std::path::absolute(path).map_err(|e| bad(&e.to_string()))?;
        let dir = path.parent().ok_or_else(|| bad("no folder"))?;
        let dir = dir.canonicalize().map_err(|e| bad(&e.to_string()))?;
        let tree = repo.canonicalize().map_err(|e| bad(&e.to_string()))?;
        if dir.starts_with(&tree) {
            return Err(bad("inside the tree the knives change"));
        }
        if path.symlink_metadata().is_ok() {
            return Err(bad("there already"));
        }
        Ok(CountFile(path))
    }

    /// One line, tab separated. `here` / `left`: the file leaves on this system before its first
    /// knife.
    pub fn write(&self, knives: &Path, s: &Summary) -> Result<(), String> {
        let name = knives.to_string_lossy().replace('\\', "/");
        if name.contains(['\t', '\n', '\r']) {
            return Err(format!(
                "count file: the name {name:?} does not go on a line"
            ));
        }
        let line = format!(
            "aib-knife count 1\t{name}\t{}\t{}\t{}\t{}\n",
            s.bit,
            s.total(),
            s.control_green + s.control_red,
            if s.left_here { "left" } else { "here" },
        );
        let new = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&self.0);
        let mut f = new.map_err(|e| format!("count file {}: {e}", self.0.display()))?;
        f.write_all(line.as_bytes()).map_err(|e| {
            let _ = fs::remove_file(&self.0);
            format!("count file {}: {e}", self.0.display())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::TempRoot;

    fn sum(bit: usize, survived: usize, control_green: usize) -> Summary {
        Summary {
            bit,
            survived,
            control_green,
            ..Summary::default()
        }
    }

    #[test]
    fn the_count_says_the_file_what_bit_and_of_how_many() {
        let (t, tree) = (
            TempRoot::create("k").unwrap(),
            TempRoot::create("k").unwrap(),
        );
        let left = Summary {
            left_here: true,
            ..Summary::default()
        };
        for (i, (name, s, want)) in [
            (
                "crates/a/knives/k.sh",
                sum(3, 1, 2),
                "crates/a/knives/k.sh\t3\t4\t2\there",
            ),
            (
                r"crates\a\knives\k.sh",
                sum(1, 0, 0),
                "crates/a/knives/k.sh\t1\t1\t0\there",
            ),
            ("k.sh", left, "k.sh\t0\t0\t0\tleft"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = t.path.join(format!("c{i}"));
            let c = CountFile::at(&tree.path, &at).unwrap();
            assert!(!at.exists(), "reason: written_before_the_run");
            c.write(Path::new(name), &s).unwrap();
            let said = fs::read_to_string(&at).unwrap();
            assert_eq!(
                said,
                format!("aib-knife count 1\t{want}\n"),
                "reason: counts"
            );
            assert!(
                CountFile::at(&tree.path, &at).is_err(),
                "reason: taken_again"
            );
            assert!(
                c.write(Path::new(name), &s).is_err(),
                "reason: written_over"
            );
        }
        let c = CountFile::at(&tree.path, &t.path.join("n")).unwrap();
        assert!(c.write(Path::new("a\tb.sh"), &sum(1, 0, 0)).is_err());
        assert!(!t.path.join("n").exists(), "reason: half_a_file");
    }

    /// In the tree it would be one of the files a knife's command may read, and left there.
    #[test]
    fn a_count_goes_out_of_the_tree_into_a_folder_that_is_there() {
        let (t, tree) = (
            TempRoot::create("k").unwrap(),
            TempRoot::create("k").unwrap(),
        );
        fs::create_dir(tree.path.join("sub")).unwrap();
        for bad in [
            tree.path.join("c"),
            tree.path.join("sub").join("c"),
            t.path.join("not-there").join("c"),
        ] {
            let got = CountFile::at(&tree.path, &bad);
            assert!(got.is_err(), "reason: taken {}", bad.display());
        }
        CountFile::at(&tree.path, &t.path.join("c")).unwrap();
    }
}
