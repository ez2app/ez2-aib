//! `<data>/aibd.log` (ebab8 12-02 03:30): the server's log lines kept in its own data folder
//! beside stderr, so a desktop aibd's answers can be read without its window. The folder must
//! already be there (aibd never makes it for a log); a file past [`LIMIT`] at start is moved to
//! `aibd.log.1` (one kept), so it cannot grow without end.

use std::fs::{File, OpenOptions};
use std::path::Path;

/// The log file's name in the data folder.
pub const NAME: &str = "aibd.log";

/// A file this size or larger at start is moved aside first.
pub const LIMIT: u64 = 20 * 1024 * 1024;

/// The log file to append to, or `None` when the folder is not there or the file cannot be
/// opened (then the log stays on stderr only).
pub fn open(data: &Path) -> Option<File> {
    if !data.is_dir() {
        return None;
    }
    let path = data.join(NAME);
    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= LIMIT) {
        let _ = std::fs::rename(&path, data.join(format!("{NAME}.1")));
    }
    let mut o = OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_log_is_kept_in_the_data_folder_and_moved_aside_when_too_large() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            open(&d.path().join("missing")).is_none(),
            "reason: no_folder_no_file"
        );
        assert!(
            !d.path().join("missing").exists(),
            "reason: folder_not_made"
        );
        let mut f = open(d.path()).expect("opened");
        writeln!(f, "one").unwrap();
        drop(f);
        let mut f = open(d.path()).expect("reopened");
        writeln!(f, "two").unwrap();
        drop(f);
        assert_eq!(
            std::fs::read_to_string(d.path().join(NAME)).unwrap(),
            "one\ntwo\n",
            "reason: appended"
        );
        std::fs::File::create(d.path().join(NAME))
            .unwrap()
            .set_len(LIMIT)
            .unwrap();
        let mut f = open(d.path()).expect("after limit");
        writeln!(f, "new").unwrap();
        drop(f);
        assert_eq!(
            std::fs::metadata(d.path().join(format!("{NAME}.1")))
                .unwrap()
                .len(),
            LIMIT,
            "reason: old_moved_aside"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join(NAME)).unwrap(),
            "new\n",
            "reason: fresh_file"
        );
    }
}
