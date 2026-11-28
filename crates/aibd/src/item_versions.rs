//! The versions of a skill, and later of a plugin or a theme: one module with the kind as a
//! parameter (ebab8 PLAN-suggestions-11-1128 #11; Skill is the first user).
//!
//! A skill's versions (Andy 11-28 08:4x:「每一個skill 要有版本與版本的日期時間、可以編輯、更新、
//! 回退、刪除(每一個skill最多10版)」; DECISION-itemcard-council-ebab8-1128 §八 §十, 3e53b
//! PRE-READ-item-card r3 M7 L6 L7 N4 N5, knives SV1–SV12).
//!
//! ```text
//! <home>/.ez2-aib/state/item-versions/<kind>/<name>/index.json   {next, current, confirmed, versions:[…]}
//! <home>/.ez2-aib/state/item-versions/<kind>/<name>/v<N>.md      that version's bytes
//! ```
//!
//! - A version is made by a save, a revert (and, later, an update from git), each of which the
//!   owner's fingerprint already took; before the first one, the text that was there is kept
//!   as a `found` version, not confirmed, so the first edit can be undone.
//! - Numbers only go up and are never given again (L7): deleting v3 leaves the next one v12.
//! - At most [`MAX_VERSIONS`]; one more drops the oldest that is neither the current one nor the
//!   last confirmed one (L6: ten saves in a row cannot push out the good version, the skill
//!   then has eleven for a while). What was dropped cannot be had back.
//! - Every version's SHA-256 is in the index and is checked when the version is read (a file
//!   changed since is refused, SV3). The folder is one any program of this account can write:
//!   the sums find a change, they are no wall; what is written after the fingerprint is the
//!   bytes aibd read at the ask and kept in memory (SV2, in skills_page).
//! - Times are UTC seconds; the page shows them in the user's time zone (N4).
//! - A skill's versions are at most [`MAX_BYTES`] together (N5): one more is refused, saying so.
//! - The path is made by aibd from a checked name; no part of it may be a link (SV11).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The most versions kept per skill (L6 may keep one more for a while).
pub const MAX_VERSIONS: usize = 10;
/// The most bytes one skill's versions may have together.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// The index's own size cap.
const MAX_INDEX: u64 = 64 * 1024;
const INDEX: &str = "index.json";

/// Where a version came from.
pub const FROM_PASTE: &str = "paste";
pub const FROM_REVERT: &str = "revert";
pub const FROM_FOUND: &str = "found";

/// One version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub v: u64,
    /// UTC, seconds since 1970.
    pub at: u64,
    /// [`FROM_PASTE`], [`FROM_REVERT`] or [`FROM_FOUND`].
    pub source: String,
    /// The version a revert went back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_v: Option<u64>,
    pub sha256: String,
    pub bytes: u64,
    /// Lines added and taken away against the version before it.
    pub add: u64,
    pub del: u64,
    /// The maker's own version word (`metadata: version:`), when it says one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_version: Option<String>,
}

/// A skill's versions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// The number the next version gets (never lowered).
    pub next: u64,
    pub current: Option<u64>,
    /// The last version the owner's fingerprint took.
    pub confirmed: Option<u64>,
    /// Oldest first.
    pub versions: Vec<Version>,
}

impl Index {
    pub fn get(&self, v: u64) -> Option<&Version> {
        self.versions.iter().find(|x| x.v == v)
    }

    pub fn current_version(&self) -> Option<&Version> {
        self.current.and_then(|v| self.get(v))
    }

    fn bytes(&self) -> u64 {
        self.versions.iter().map(|x| x.bytes).sum()
    }
}

/// The most bytes of one version.
pub const MAX_ONE: u64 = MAX_BYTES;

/// The versions root of one kind under a home (`kind` = skill, plugin, theme).
pub fn root_of(home: &Path, kind: aib_plugin::card::Kind) -> PathBuf {
    home.join(".ez2-aib")
        .join("state")
        .join("item-versions")
        .join(kind.word())
}

/// A version's SHA-256, lower-case hex.
pub fn sha(b: &[u8]) -> String {
    crate::owner_ok::params_sha256(b)
}

/// Is `p` there and a link?
fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Is `d`, or one of the four folders above it, a link?
fn linked(d: &Path) -> bool {
    d.ancestors().take(5).any(is_link)
}

/// `<root>/<name>` with no link at it or at the three folders above it (SV11); made when
/// `make` and missing. `name` is already checked (`skills_page::name_ok`).
pub fn dir_of(root: &Path, name: &str, make: bool) -> Result<PathBuf, &'static str> {
    let d = root.join(name);
    if linked(&d) {
        return Err("versions_link");
    }
    if make {
        std::fs::create_dir_all(&d).map_err(|_| "versions_write")?;
        if linked(&d) {
            return Err("versions_link");
        }
    }
    Ok(d)
}

/// A plain file's bytes (no link), at most `max`; `None` when not there.
fn read_plain(p: &Path, max: u64) -> Result<Option<Vec<u8>>, &'static str> {
    match std::fs::symlink_metadata(p) {
        Err(_) => Ok(None),
        Ok(m) if !m.is_file() => Err("versions_link"),
        Ok(m) if m.len() > max => Err("versions_too_big"),
        Ok(_) => std::fs::read(p).map(Some).map_err(|_| "versions_read"),
    }
}

/// Write `bytes` as `<dir>/<file>`: a new file beside it, then renamed over it.
fn write_plain(dir: &Path, file: &str, bytes: &[u8]) -> Result<(), &'static str> {
    use std::io::Write;
    let id = crate::sessions::new_id("").map_err(|_| "versions_write")?;
    let tmp = dir.join(format!(".{file}.{id}.tmp"));
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, dir.join(file)));
    if wrote.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("versions_write");
    }
    Ok(())
}

/// The index of `name` (none yet = an empty one numbering from 1).
pub fn load(root: &Path, name: &str) -> Result<Index, &'static str> {
    let d = dir_of(root, name, false)?;
    match read_plain(&d.join(INDEX), MAX_INDEX)? {
        None => Ok(Index {
            next: 1,
            ..Index::default()
        }),
        Some(b) => {
            let i: Index = serde_json::from_slice(&b).map_err(|_| "versions_index")?;
            let numbered = i.versions.iter().all(|x| x.v < i.next);
            if !numbered || i.next == 0 {
                return Err("versions_index");
            }
            Ok(i)
        }
    }
}

fn save_index(d: &Path, i: &Index) -> Result<(), &'static str> {
    let b = serde_json::to_vec_pretty(i).map_err(|_| "versions_write")?;
    write_plain(d, INDEX, &b)
}

fn file_of(v: u64) -> String {
    format!("v{v}.md")
}

/// The bytes of version `v`, checked against the index's sum (SV3: a file changed since is
/// refused).
pub fn read_version(root: &Path, name: &str, i: &Index, v: u64) -> Result<Vec<u8>, &'static str> {
    let want = i.get(v).ok_or("no_version")?;
    let d = dir_of(root, name, false)?;
    let b = read_plain(&d.join(file_of(v)), MAX_ONE)?.ok_or("version_missing")?;
    if sha(&b) != want.sha256 {
        return Err("version_changed");
    }
    Ok(b)
}

/// Lines in `new` not in `old`, and in `old` not in `new`, each line counted as often as it
/// comes (a count, not a diff the page shows: the page makes its own from the two texts).
pub fn changed_lines(old: &[u8], new: &[u8]) -> (u64, u64) {
    use std::collections::BTreeMap;
    let count = |b: &[u8]| {
        let mut m: BTreeMap<Vec<u8>, i64> = BTreeMap::new();
        for l in b.split(|c| *c == b'\n') {
            *m.entry(l.strip_suffix(b"\r").unwrap_or(l).to_vec())
                .or_default() += 1;
        }
        m
    };
    let (a, b) = (count(old), count(new));
    let mut add = 0u64;
    let mut del = 0u64;
    for (l, n) in &b {
        let was = a.get(l).copied().unwrap_or(0);
        add += u64::try_from((n - was).max(0)).unwrap_or(0);
    }
    for (l, n) in &a {
        let now = b.get(l).copied().unwrap_or(0);
        del += u64::try_from((n - now).max(0)).unwrap_or(0);
    }
    (add, del)
}

/// What a new version is.
pub struct New<'a> {
    pub bytes: &'a [u8],
    pub source: &'static str,
    pub from_v: Option<u64>,
    /// Taken with the owner's fingerprint (every source but [`FROM_FOUND`]).
    pub confirmed: bool,
    pub author_version: Option<String>,
    pub at: u64,
}

/// Is there room for `bytes` more in `name`'s versions (N5)?
pub fn room_for(root: &Path, name: &str, bytes: usize) -> Result<(), &'static str> {
    let i = load(root, name)?;
    let more = u64::try_from(bytes).unwrap_or(u64::MAX);
    if i.bytes().saturating_add(more) > MAX_BYTES {
        return Err("versions_full");
    }
    Ok(())
}

/// The version one more would drop (L6: never the new current one, nor the last confirmed
/// one); `None` while there is room. `confirmed_new` = the new one is confirmed (it then becomes
/// the last confirmed, and nothing older is kept back).
pub fn drop_next(i: &Index, confirmed_new: bool) -> Option<u64> {
    if i.versions.len() < MAX_VERSIONS {
        return None;
    }
    let keep = if confirmed_new { None } else { i.confirmed };
    i.versions.iter().map(|x| x.v).find(|v| Some(*v) != keep)
}

/// Adds a version and makes it the current one: its number, and the number dropped to keep
/// [`MAX_VERSIONS`] (L6: never the current or the last confirmed one).
pub fn add(root: &Path, name: &str, n: &New) -> Result<(u64, Option<u64>), &'static str> {
    let d = dir_of(root, name, true)?;
    let mut i = load(root, name)?;
    let more = u64::try_from(n.bytes.len()).unwrap_or(u64::MAX);
    if i.bytes().saturating_add(more) > MAX_BYTES {
        return Err("versions_full");
    }
    let prev = match i.current {
        Some(c) => read_version(root, name, &i, c).unwrap_or_default(),
        None => Vec::new(),
    };
    let (add, del) = changed_lines(&prev, n.bytes);
    let v = i.next;
    write_plain(&d, &file_of(v), n.bytes)?;
    i.next = v + 1;
    i.versions.push(Version {
        v,
        at: n.at,
        source: n.source.to_owned(),
        from_v: n.from_v,
        sha256: sha(n.bytes),
        bytes: more,
        add,
        del,
        author_version: n.author_version.clone(),
    });
    i.current = Some(v);
    if n.confirmed {
        i.confirmed = Some(v);
    }
    let mut dropped = None;
    if i.versions.len() > MAX_VERSIONS {
        let keep = [i.current, i.confirmed];
        if let Some(pos) = i.versions.iter().position(|x| !keep.contains(&Some(x.v))) {
            let old = i.versions.remove(pos);
            let _ = std::fs::remove_file(d.join(file_of(old.v)));
            dropped = Some(old.v);
        }
    }
    save_index(&d, &i)?;
    Ok((v, dropped))
}

/// Takes away version `v` (never the current one, SV6).
pub fn delete(root: &Path, name: &str, v: u64) -> Result<(), &'static str> {
    let d = dir_of(root, name, false)?;
    let mut i = load(root, name)?;
    if i.current == Some(v) {
        return Err("current_kept");
    }
    let pos = i
        .versions
        .iter()
        .position(|x| x.v == v)
        .ok_or("no_version")?;
    i.versions.remove(pos);
    if i.confirmed == Some(v) {
        i.confirmed = None;
    }
    save_index(&d, &i)?;
    let _ = std::fs::remove_file(d.join(file_of(v)));
    Ok(())
}

/// Moves all of `name`'s versions to `to` (the skill's bin entry, SV12); none = nothing moved.
pub fn move_all(root: &Path, name: &str, to: &Path) -> Result<bool, &'static str> {
    let d = dir_of(root, name, false)?;
    if std::fs::symlink_metadata(&d).is_err() {
        return Ok(false);
    }
    std::fs::rename(&d, to).map_err(|_| "versions_move")?;
    Ok(true)
}

/// The number of versions `name` has (0 when none or unreadable).
pub fn count(root: &Path, name: &str) -> usize {
    load(root, name).map_or(0, |i| i.versions.len())
}

/// Seconds since 1970, UTC.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(b: &[u8], confirmed: bool) -> New<'_> {
        New {
            bytes: b,
            source: if confirmed { FROM_PASTE } else { FROM_FOUND },
            from_v: None,
            confirmed,
            author_version: None,
            at: 1_795_800_000,
        }
    }

    /// SV7 SV8 (L6 L7): an eleventh drops the oldest, skipping the last confirmed one; numbers
    /// are never given again.
    #[test]
    fn the_oldest_goes_but_never_the_last_confirmed_and_numbers_only_go_up() {
        let h = tempfile::tempdir().unwrap();
        let root = root_of(h.path(), aib_plugin::card::Kind::Skill);
        // v1 confirmed, then nine not confirmed (as `found` would be): ten in all
        add(&root, "s", &new(b"one", true)).unwrap();
        for k in 2..=10u8 {
            add(&root, "s", &new(&[b'x', k], false)).unwrap();
        }
        assert_eq!(count(&root, "s"), 10);
        let i = load(&root, "s").unwrap();
        // what one more would drop, said before it is added
        assert_eq!(drop_next(&i, false), Some(2));
        assert_eq!(drop_next(&i, true), Some(1));
        let (v, dropped) = add(&root, "s", &new(b"eleven", false)).unwrap();
        assert_eq!(v, 11);
        // v1 is the last confirmed: v2 goes instead
        assert_eq!(dropped, Some(2), "reason: dropped_the_confirmed_one");
        let i = load(&root, "s").unwrap();
        assert!(i.get(1).is_some() && i.get(2).is_none());
        assert!(!root.join("s").join("v2.md").exists());
        delete(&root, "s", 3).unwrap();
        let (v, _) = add(&root, "s", &new(b"twelve", true)).unwrap();
        assert_eq!(v, 12, "reason: number_given_again");
    }

    /// SV6: the current one is not deleted; SV3: a version file changed since is refused.
    #[test]
    fn the_current_one_stays_and_a_changed_file_is_refused() {
        let h = tempfile::tempdir().unwrap();
        let root = root_of(h.path(), aib_plugin::card::Kind::Skill);
        add(&root, "s", &new(b"a\nb\n", true)).unwrap();
        let (v2, _) = add(&root, "s", &new(b"a\nc\nd\n", true)).unwrap();
        assert_eq!(delete(&root, "s", v2), Err("current_kept"));
        let i = load(&root, "s").unwrap();
        let x = i.get(v2).unwrap();
        assert_eq!((x.add, x.del), (2, 1));
        assert_eq!(read_version(&root, "s", &i, 1).unwrap(), b"a\nb\n");
        std::fs::write(root.join("s").join("v1.md"), b"changed").unwrap();
        assert_eq!(read_version(&root, "s", &i, 1), Err("version_changed"));
        assert_eq!(read_version(&root, "s", &i, 9), Err("no_version"));
    }

    /// N5: the versions of one skill have a size cap.
    #[test]
    fn a_skills_versions_have_a_size_cap() {
        let h = tempfile::tempdir().unwrap();
        let root = root_of(h.path(), aib_plugin::card::Kind::Skill);
        // a SKILL.md alone is at most 256 KiB, so ten fit; a version of a whole folder (git) may not
        let three = vec![b'x'; 3 * 1024 * 1024];
        add(&root, "s", &new(&three, true)).unwrap();
        let two = vec![b'y'; 2 * 1024 * 1024];
        assert_eq!(add(&root, "s", &new(&two, true)), Err("versions_full"));
        assert_eq!(room_for(&root, "s", two.len()), Err("versions_full"));
        assert_eq!(count(&root, "s"), 1);
    }

    /// SV11: a link anywhere on the versions path is refused.
    #[cfg(unix)]
    #[test]
    fn a_link_on_the_versions_path_is_refused() {
        let h = tempfile::tempdir().unwrap();
        let root = root_of(h.path(), aib_plugin::card::Kind::Skill);
        std::fs::create_dir_all(&root).unwrap();
        let elsewhere = h.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join("s")).unwrap();
        assert_eq!(add(&root, "s", &new(b"a", true)), Err("versions_link"));
        assert_eq!(load(&root, "s"), Err("versions_link"));
        assert!(std::fs::read_dir(&elsewhere).unwrap().next().is_none());
    }
}
