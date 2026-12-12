//! The empty folder an agy seat's turns run in (afb95 REVIEW-agy-1529-empty-folder-afb95-1212).
//!
//! agy 1.5.29 copies the folder it runs in for its workers, and in a git repository adds a
//! branch and a worktree to it; no deny rule stops that (MEASURE-agy-1529-001c4-1212), and a
//! stop at the worker's first line may come late. So an agy seat is not handed the project:
//! each seat start gets a folder of its own, made by aibd, empty, the same one for all its
//! turns, and gone when the seat ends. The seat's own project stays on its card.
//!
//! It is not a wall. agy runs as the user, and an absolute path is kept from it by the
//! seat's deny rules only.
//!
//! Before every turn ([`ready`]): one of these folders, a real one, empty, and no `.git` or
//! `.agents` in it or anywhere above (agy would take either for its project). Anything else,
//! or anything that cannot be read, and the turn does not run; the project is never used
//! instead.
//!
//! TODO Windows: agy was not measured there, so a seat is refused.

use std::path::{Path, PathBuf};

/// The folder holding them, under aibd's data folder.
pub const FOLDERS: &str = "agy-folders";

/// Where they may be: aibd's data folder, else the system's temporary one. A home with a
/// `.agents` or `.git` of its own (Andy's has `~/.agents/skills`) rules out everything under
/// it. The temporary one is named for the data folder: a preview's aibd does not clear
/// another's.
pub fn places(data: &Path) -> [PathBuf; 2] {
    let of: String = crate::owner_method::sha256_hex(data.to_string_lossy().as_bytes())
        .chars()
        .take(16)
        .collect();
    [
        data.join(FOLDERS),
        std::env::temp_dir().join(format!("aibd-{of}-{FOLDERS}")),
    ]
}

/// A new folder for a seat that starts, in the first of `places` that passes [`ready`].
pub fn make(places: &[PathBuf]) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return Err("Antigravity seats are not measured on Windows yet (agy_windows)".to_owned());
    }
    let mut why = "no place for its folder".to_owned();
    for place in places {
        match make_in(place) {
            Ok(d) => return Ok(d),
            Err(e) => why = e,
        }
    }
    Err(format!("{why} (agy_folder)"))
}

fn make_in(place: &Path) -> Result<PathBuf, String> {
    let made = |_| "its empty folder could not be made".to_owned();
    crate::platform::create_private_dir(place).map_err(made)?;
    let real = std::fs::canonicalize(place).map_err(made)?;
    let name = crate::sessions::new_id("a_")
        .map_err(|_| "its empty folder could not be named".to_owned())?;
    let dir = real.join(name);
    crate::platform::create_private_dir(&dir).map_err(made)?;
    ready(&dir).inspect_err(|_| {
        let _ = std::fs::remove_dir(&dir);
    })?;
    Ok(dir)
}

/// `dir` has the name and the place of one of these folders.
pub fn is_ours(dir: &Path) -> bool {
    let name = |p: Option<&Path>| {
        p.and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    name(Some(dir))
        .strip_prefix("a_")
        .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric()))
        && name(dir.parent()).ends_with(FOLDERS)
}

/// Whether a turn may run in `dir`. One the system cleared away (a temporary folder, days
/// without a turn) is made again at the same place.
pub fn ready(dir: &Path) -> Result<(), String> {
    if !is_ours(dir) {
        return Err("it would run in a folder that is not the one aibd made for it".to_owned());
    }
    let made = |_| "its empty folder could not be made".to_owned();
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(place) = dir.parent() {
                crate::platform::create_private_dir(place).map_err(made)?;
            }
        }
        _ => return Err("its empty folder is not a real folder".to_owned()),
    }
    // owner only, whatever happened to it since
    crate::platform::create_private_dir(dir).map_err(made)?;
    if std::fs::canonicalize(dir).ok().as_deref() != Some(dir) {
        return Err("its empty folder is behind a link".to_owned());
    }
    let mut inside = std::fs::read_dir(dir).map_err(|_| "its empty folder cannot be read")?;
    if inside.next().is_some() {
        return Err("its empty folder has something in it".to_owned());
    }
    for up in dir.ancestors() {
        for mark in [".git", ".agents"] {
            match std::fs::symlink_metadata(up.join(mark)) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(format!("there is a {mark} above its empty folder")),
            }
        }
    }
    Ok(())
}

/// The folders an earlier aibd left in `places`, removed at its start, before any seat. Only
/// real folders named as these are. How many went.
pub fn clear_left(places: &[PathBuf]) -> usize {
    let mut gone = 0;
    for e in places
        .iter()
        .filter_map(|p| std::fs::read_dir(p).ok())
        .flatten()
        .flatten()
    {
        let dir = std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir());
        if is_ours(&e.path()) && dir && std::fs::remove_dir_all(e.path()).is_ok() {
            gone += 1;
        }
    }
    gone
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)] // the helpers below; clippy knows only a bare cfg(test)
mod tests {
    use super::*;

    /// A data folder with nothing above it that agy would take for a project.
    fn data() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(d.path()).unwrap();
        (d, real)
    }

    #[test]
    fn a_seats_folder_is_empty_its_own_and_the_owners_only() {
        let (_d, root) = data();
        let place = root.join(FOLDERS);
        let a = make(std::slice::from_ref(&place)).unwrap();
        let b = make(std::slice::from_ref(&place)).unwrap();
        assert_ne!(a, b, "reason: one_folder_for_two_seats");
        assert!(a.starts_with(&place) && is_ours(&a));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&a).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "reason: folder_open_to_others");
        ready(&a).unwrap();
        // cleared away by the system: there again for the next turn
        std::fs::remove_dir(&a).unwrap();
        ready(&a).unwrap();
        assert!(a.is_dir(), "reason: folder_not_made_again");
        assert_eq!(clear_left(&[place]), 2, "reason: folders_left");
        assert!(!a.exists());
    }

    #[test]
    fn a_folder_with_something_in_it_is_not_run_in() {
        let (_d, root) = data();
        let a = make(&[root.join(FOLDERS)]).unwrap();
        std::fs::write(a.join("x"), b"").unwrap();
        assert!(ready(&a).is_err(), "reason: full_folder_run_in");
    }

    #[test]
    fn a_link_is_not_run_in() {
        let (_d, root) = data();
        let a = make(&[root.join(FOLDERS)]).unwrap();
        let project = root.join("project");
        std::fs::create_dir(&project).unwrap();
        std::fs::remove_dir(&a).unwrap();
        std::os::unix::fs::symlink(&project, &a).unwrap();
        assert!(ready(&a).is_err(), "reason: link_run_in");
    }

    /// The whole place moved behind a link: the folder itself is a real one.
    #[test]
    fn a_folder_behind_a_link_is_not_run_in() {
        let (_d, root) = data();
        let a = make(&[root.join(FOLDERS)]).unwrap();
        std::fs::rename(root.join(FOLDERS), root.join("moved")).unwrap();
        std::os::unix::fs::symlink(root.join("moved"), root.join(FOLDERS)).unwrap();
        assert!(ready(&a).is_err(), "reason: folder_behind_link_run_in");
    }

    #[test]
    fn a_git_above_it_is_refused_and_the_next_place_used() {
        marked(".git");
    }

    #[test]
    fn an_agents_above_it_is_refused_and_the_next_place_used() {
        marked(".agents");
    }

    fn marked(mark: &str) {
        let (_d, root) = data();
        let (one, two) = (root.join("home/data").join(FOLDERS), root.join(FOLDERS));
        let a = make(std::slice::from_ref(&one)).unwrap();
        std::fs::create_dir(root.join("home").join(mark)).unwrap();
        assert!(ready(&a).is_err(), "reason: mark_above_passed {mark}");
        let why = make(std::slice::from_ref(&one)).unwrap_err();
        assert!(why.ends_with("(agy_folder)"), "{why}");
        assert!(make(&[one, two.clone()]).unwrap().starts_with(two));
    }

    #[test]
    fn a_project_folder_is_never_run_in() {
        let (_d, root) = data();
        for p in [root.clone(), root.join("a_project"), root.join("a_1x")] {
            std::fs::create_dir_all(&p).unwrap();
            assert!(ready(&p).is_err(), "reason: project_run_in {p:?}");
        }
    }
}
