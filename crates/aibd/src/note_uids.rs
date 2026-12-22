//! The uids the library uses, and a new one nobody has: one place for a note a seat writes
//! ([`crate::note_file`]) and for the copies a merge makes ([`crate::merge_uids`]). Both give a
//! uid and put its file in place under [`crate::brain_note::hold`]'s lock, so neither gives out
//! what the other is about to use.

use crate::note_fmt::{Uids, UID_EPOCH_MS};
use std::path::Path;

/// A folder or a list that is there and cannot be read is not one that uses none.
pub const UNREAD: &str = "notes_library_unread";

/// Every uid the library uses: its `<uid>.md` files (hidden folders and links not entered) and
/// what 1.x lists in `.ez2/index/uid-index.json`. Names only: no note is opened, so one kept in
/// a cloud is not fetched for it.
pub fn in_use(library: &Path) -> Result<Uids, &'static str> {
    let mut out = Uids::default();
    let index = library.join(".ez2").join("index").join("uid-index.json");
    match std::fs::read_to_string(index) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        r => out.index(&r.map_err(|_| UNREAD)?).map_err(|_| UNREAD)?,
    }
    let mut dirs = vec![library.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let entries = match std::fs::read_dir(&d) {
            // gone since its own folder was listed
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && d != library => continue,
            r => r.map_err(|_| UNREAD)?,
        };
        for e in entries {
            let e = e.map_err(|_| UNREAD)?;
            let name = e.file_name().to_string_lossy().into_owned();
            // of the entry itself, so a link is neither
            if !e.file_type().map_err(|_| UNREAD)?.is_dir() {
                out.file(&name, None);
            } else if !name.starts_with('.') {
                dirs.push(e.path());
            }
        }
    }
    Ok(out)
}

/// The second before now: a uid of this very second may be the one 1.x gives next.
fn gone_by() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    i64::try_from(now).unwrap_or(0) - 1000
}

/// The uid of a note written now.
pub fn of_now(uids: &mut Uids) -> Option<String> {
    uids.new_at(gone_by())
}

/// A uid just before `old`'s own second, or before now for one of a time to come.
pub fn near(uids: &mut Uids, old: &str) -> Option<String> {
    near_at(uids, old, gone_by())
}

fn near_at(uids: &mut Uids, old: &str, last: i64) -> Option<String> {
    let at = i64::from_str_radix(old, 36).map_or(last, |n| (UID_EPOCH_MS + n * 1000).min(last));
    uids.new_at(at).or_else(|| uids.new_at(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(uid: &str) -> i64 {
        UID_EPOCH_MS + i64::from_str_radix(uid, 36).unwrap() * 1000
    }

    #[test]
    fn what_the_library_uses_is_its_files_and_what_1x_lists() {
        let d = tempfile::tempdir().unwrap();
        let index = d.path().join(".ez2").join("index");
        std::fs::create_dir_all(&index).unwrap();
        std::fs::write(
            index.join("uid-index.json"),
            r#"{"items": [{"uid": "3n000b"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.path().join("Brains")).unwrap();
        std::fs::write(d.path().join("Brains").join("3n000a.md"), "").unwrap();
        let mut u = in_use(d.path()).unwrap();
        let last = ms("3n00zz");
        assert_eq!(
            near_at(&mut u, "3n000b", last).unwrap(),
            "3n0009",
            "reason: uid_taken"
        );
        assert_eq!(near_at(&mut u, "3n0009", last).unwrap(), "3n0008");
        // of a time to come: from now back
        assert_eq!(
            near_at(&mut u, "3n1000", last).unwrap(),
            "3n00zz",
            "reason: uid_ahead"
        );
        for bad in ["{\"items\": [", "{}", "\u{0}"] {
            std::fs::write(index.join("uid-index.json"), bad).unwrap();
            assert_eq!(
                in_use(d.path()).err(),
                Some(UNREAD),
                "reason: unread_as_none_in_use"
            );
        }
    }

    #[test]
    fn nothing_free_before_the_notes_own_second_is_any_second_gone_by() {
        let mut u = Uids::default();
        for n in ["000000", "000001", "00000a"] {
            u.file(&format!("{n}.md"), None);
        }
        for n in 2..10 {
            u.file(&format!("00000{n}.md"), None);
        }
        let last = ms("00000b");
        assert_eq!(near_at(&mut u, "00000a", last).unwrap(), "00000b");
        assert_eq!(near_at(&mut u, "00000a", last), None);
    }

    #[test]
    fn a_new_notes_uid_is_of_a_second_gone_by() {
        let mut u = Uids::default();
        let now = gone_by() + 1000;
        for _ in 0..30 {
            let uid = of_now(&mut u).unwrap();
            assert!(ms(&uid) < now, "reason: uid_of_a_note_not_written_yet");
        }
    }
}
