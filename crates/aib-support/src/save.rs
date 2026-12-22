// SPDX-License-Identifier: Apache-2.0
//! Writes one report as one new file. An existing file is never written over and a link is never
//! followed (`create_new`); on macOS and Linux only the owner can read it. On Windows it has the
//! rights of the folder it is put in (the user's own folder by default).

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// How many names are tried when reports are made in the same second.
const TRIES: u32 = 20;

/// What a report made at `at` is called: also for the page, where the browser saves it.
pub fn file_name(at: u64) -> String {
    format!("aib-support-{}.txt", crate::shape::utc_name(at))
}

/// Saves `text` in `folder` as `aib-support-<time>.txt` and says where.
pub fn save(folder: &Path, at: u64, text: &str) -> std::io::Result<PathBuf> {
    let first = file_name(at);
    let stem = first.trim_end_matches(".txt");
    for n in 1..=TRIES {
        let name = if n == 1 {
            first.clone()
        } else {
            format!("{stem}-{n}.txt")
        };
        let path = folder.join(name);
        let mut how = std::fs::OpenOptions::new();
        how.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            how.mode(0o600);
        }
        match how.open(&path) {
            Ok(mut f) => {
                let done = f.write_all(text.as_bytes()).and_then(|()| f.sync_all());
                drop(f);
                if let Err(e) = done {
                    // ours, made just above: half a report is not left behind
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_report_never_writes_over_the_first() {
        let d = tempfile::tempdir().expect("temp folder");
        let a = save(d.path(), 0, "one").expect("first");
        let b = save(d.path(), 0, "two").expect("second");
        let read = |p: &Path| std::fs::read_to_string(p).expect("read");
        assert_eq!(read(&a), "one", "reason: written_over");
        assert_eq!(read(&b), "two", "reason: second");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_reads_it_and_a_link_is_not_followed() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().expect("temp folder");
        let elsewhere = d.path().join("elsewhere");
        std::os::unix::fs::symlink(
            &elsewhere,
            d.path().join("aib-support-19700101-000000Z.txt"),
        )
        .expect("link");
        let p = save(d.path(), 0, "x").expect("saved");
        assert!(!elsewhere.exists(), "reason: link_followed");
        let mode = std::fs::metadata(&p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "reason: others_can_read");
    }

    #[test]
    fn it_stops_with_an_error_when_every_name_is_taken_or_the_folder_is_gone() {
        let d = tempfile::tempdir().expect("temp folder");
        for n in 1..=TRIES {
            assert!(save(d.path(), 0, "x").is_ok(), "reason: try_{n}");
        }
        let kind = |r: std::io::Result<PathBuf>| r.map_err(|e| e.kind());
        assert_eq!(
            kind(save(d.path(), 0, "x")),
            Err(ErrorKind::AlreadyExists),
            "reason: every_name_taken"
        );
        assert_eq!(
            kind(save(&d.path().join("gone"), 0, "x")),
            Err(ErrorKind::NotFound),
            "reason: folder_gone"
        );
    }

    #[test]
    fn the_first_file_has_the_name_the_page_uses() {
        let d = tempfile::tempdir().expect("temp folder");
        let p = save(d.path(), 0, "x").expect("saved");
        assert_eq!(
            p.file_name().and_then(|n| n.to_str()),
            Some(file_name(0).as_str()),
            "reason: name"
        );
        assert_eq!(file_name(0), "aib-support-19700101-000000Z.txt");
    }
}
