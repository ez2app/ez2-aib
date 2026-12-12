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
const FOLDERS: &str = "agy-folders";

/// Their name, before a random part.
const NAME: &str = "aibd-agy-";

/// Under aibd's data folder: the path of each one made since aibd started, a line each. What
/// an aibd that died left is cleared by this list, never by a look through the places.
const LIST: &str = "agy-folders.list";

/// Where they may be: aibd's data folder, else the system's temporary one, which is checked
/// like any other place. A home with a `.agents` or `.git` of its own (Andy's has
/// `~/.agents/skills`) rules out everything under it.
pub fn places(data: &Path) -> [PathBuf; 2] {
    [data.join(FOLDERS), std::env::temp_dir()]
}

/// A new folder for a seat that starts, in the first of `places` that passes [`ready`],
/// written down under `data`.
pub fn make(data: &Path, places: &[PathBuf]) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return Err("Antigravity seats are not measured on Windows yet (agy_windows)".to_owned());
    }
    let mut why = "no place for its folder".to_owned();
    for place in places {
        if place.starts_with(data) && crate::platform::create_private_dir(place).is_err() {
            continue;
        }
        match make_in(data, place) {
            Ok(d) => return Ok(d),
            Err(e) => why = e,
        }
    }
    Err(format!("{why} (agy_folder)"))
}

fn make_in(data: &Path, place: &Path) -> Result<PathBuf, String> {
    let made = |_| "its empty folder could not be made".to_owned();
    let real = std::fs::canonicalize(place).map_err(made)?;
    let name = crate::sessions::new_id(NAME)
        .map_err(|_| "its empty folder could not be named".to_owned())?;
    let dir = real.join(name);
    note(data, &dir).map_err(made)?;
    create(&dir)?;
    ready(&dir).inspect_err(|_| {
        let _ = std::fs::remove_dir(&dir);
    })?;
    Ok(dir)
}

/// A new folder and nothing that was there before: in a temporary folder everyone writes
/// (Linux), another user may have put something at any name.
fn create(dir: &Path) -> Result<(), String> {
    std::fs::create_dir(dir)
        .and_then(|()| crate::platform::create_private_dir(dir))
        .map_err(|_| "its empty folder could not be made".to_owned())
}

/// Write `dir` down, before it is made.
fn note(data: &Path, dir: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    let mut f = o.open(data.join(LIST))?;
    writeln!(f, "{}", dir.display())
}

/// `dir` has the name of one of these folders.
pub fn is_ours(dir: &Path) -> bool {
    dir.is_absolute()
        && dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix(NAME))
            .is_some_and(|r| r.len() >= 16 && r.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Whether a turn may run in `dir`. One the system cleared away (a temporary folder, days
/// without a turn) is made again at the same place; one with something in it is not emptied.
pub fn ready(dir: &Path) -> Result<(), String> {
    if !is_ours(dir) {
        return Err("it would run in a folder that is not the one aibd made for it".to_owned());
    }
    let made = |_| "its empty folder could not be made".to_owned();
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            create(dir)?;
        }
        _ => return Err("its empty folder is not a real folder".to_owned()),
    }
    // the owner's only, whatever happened to it since (another user's cannot be made so)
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

/// The folders an aibd that died left, by the list of those it made ([`LIST`]): removed at this
/// one's start, before any seat, real folders only. How many went.
pub fn clear_left(data: &Path) -> usize {
    let list = data.join(LIST);
    let gone = std::fs::read_to_string(&list)
        .unwrap_or_default()
        .lines()
        .map(Path::new)
        .filter(|d| {
            let dir = std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir());
            is_ours(d) && dir && std::fs::remove_dir_all(d).is_ok()
        })
        .count();
    let _ = std::fs::remove_file(&list);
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
        let a = make(&root, std::slice::from_ref(&place)).unwrap();
        let b = make(&root, std::slice::from_ref(&place)).unwrap();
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
        // an aibd that died: the ones it wrote down go, anything else named alike stays
        let other = place.join(format!("{NAME}0123456789abcdef"));
        std::fs::create_dir(&other).unwrap();
        assert_eq!(clear_left(&root), 2, "reason: folders_left");
        assert!(!a.exists() && !b.exists());
        assert!(other.exists(), "reason: not_its_own_removed");
        assert_eq!(clear_left(&root), 0);
    }

    #[test]
    fn a_folder_with_something_in_it_is_not_run_in() {
        let (_d, root) = data();
        let a = make(&root, &[root.join(FOLDERS)]).unwrap();
        std::fs::write(a.join("x"), b"").unwrap();
        assert!(ready(&a).is_err(), "reason: full_folder_run_in");
    }

    #[test]
    fn a_link_is_not_run_in() {
        let (_d, root) = data();
        let a = make(&root, &[root.join(FOLDERS)]).unwrap();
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
        let a = make(&root, &[root.join(FOLDERS)]).unwrap();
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

    /// The mark as a folder, as a file (a git worktree's `.git`) and as a link to nothing.
    fn marked(mark: &str) {
        marked_as(mark, |p| std::fs::create_dir(p));
        marked_as(mark, |p| std::fs::write(p, b"gitdir: elsewhere"));
        marked_as(mark, |p| std::os::unix::fs::symlink("/nowhere/at/all", p));
    }

    fn marked_as(mark: &str, put: impl Fn(&Path) -> std::io::Result<()>) {
        let (_d, root) = data();
        let (one, two) = (root.join("home/data"), root.join("tmp"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir(&two).unwrap();
        let a = make(&root, std::slice::from_ref(&one)).unwrap();
        put(&root.join("home").join(mark)).unwrap();
        assert!(ready(&a).is_err(), "reason: mark_above_passed {mark}");
        let why = make(&root, std::slice::from_ref(&one)).unwrap_err();
        assert!(why.ends_with("(agy_folder)"), "{why}");
        assert!(make(&root, &[one, two.clone()]).unwrap().starts_with(two));
    }

    #[test]
    fn a_project_folder_is_never_run_in() {
        let (_d, root) = data();
        for p in [root.clone(), root.join("aibd-agy-project"), root.join("a")] {
            std::fs::create_dir_all(&p).unwrap();
            assert!(ready(&p).is_err(), "reason: project_run_in {p:?}");
        }
    }

    #[test]
    fn what_is_already_there_is_not_taken_for_a_new_folder() {
        let (_d, root) = data();
        let at = root.join(format!("{NAME}0123456789abcdef"));
        std::fs::create_dir(&at).unwrap();
        assert!(create(&at).is_err(), "reason: anothers_folder_taken");
    }
}
