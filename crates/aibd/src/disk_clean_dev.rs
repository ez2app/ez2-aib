//! disk-clean's developer class and the big items it only lists (Andy 11-28 12:15「清理所有主機，
//! 並把經驗用來優化磁碟」; DESIGN-diskclean-release-leftovers-ebab8-1128 r3; DESIGN-diskclean-dev-big-6770f-1128
//! r1; 3e53b PRE-READ-diskclean-dev-big-3e53b-1128 M1, L1–L4, N1–N2):
//!
//! - **Build caches** (`why = build_cache`, rule [`crate::disk_clean::Keep::Build`]): folders cargo
//!   made, found under the home folder (Windows: the profile Known Folder). A folder is cargo's
//!   only when all of these hold (M1 a): its `CACHEDIR.TAG` is cargo's, it has `.rustc_info.json`,
//!   one profile folder has `.fingerprint/` and `deps/`, and its first level has nothing but the
//!   names cargo makes. Never a folder with `.git` or `Cargo.toml` in it, the home folder or a
//!   work tree's root (M1 b). Left out while it was changed in the last [`IDLE_SECS`], while one of
//!   its lock files is held or cannot be checked (L2), while a running process or an open seat is
//!   in it or in its work tree; when the processes or the seats cannot be read the class lists
//!   nothing (L3). Every mark here can be forged; a forged one only lists more, and the owner reads
//!   the full paths on the fingerprint window (M1 c).
//! - **Big items, listed only** (`big`): VM and container images, backup folders, videos, local
//!   snapshots. Each is a fixed place aibd works out itself, shown with its size, what it is and
//!   where it is cleaned; there is no id `clean_apply` takes.
//! - **Sizes have a deadline** (r3 4): [`ROW_LIMIT`] a row, [`DEV_LIMIT`] the whole class,
//!   [`BIG_LIMIT`] the big items. A build cache not measured in time is not a row
//!   (`too_big_not_measured`). Measuring never follows a link (or a Windows reparse point), never
//!   enters another file system and counts a file with several links once (L4).

use std::collections::{HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::disk_clean::{under, Cand, Proc, Rule, Skip};

/// Why a build cache may go (the page's words).
pub const BUILD_WHY: &str = "build_cache";
/// A build cache changed this recently is left alone (r3: 3 days).
pub const IDLE_SECS: u64 = 3 * 86_400;
/// How deep under the home folder build caches are looked for.
pub const DEPTH: usize = 5;
/// At most this many folders are looked at in one search.
pub const DIRS_MAX: usize = 20_000;
/// One row's size is measured for at most this long.
pub const ROW_LIMIT: Duration = Duration::from_secs(20);
/// The whole developer class (search and sizes) takes at most this long.
pub const DEV_LIMIT: Duration = Duration::from_secs(90);
/// All the big items are measured in at most this long.
pub const BIG_LIMIT: Duration = Duration::from_secs(30);

/// The first line of every `CACHEDIR.TAG` (bford.info/cachedir).
const TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
/// What cargo puts at a build folder's first level (andymini + lin, cargo 1.99.1, 11-28), besides
/// one folder per `--target` triple.
const TOP_NAMES: &[&str] = &[
    "debug",
    "release",
    "doc",
    "tmp",
    "package",
    ".rustc_info.json",
    "CACHEDIR.TAG",
    ".cargo-lock",
    ".future-incompat-report.json",
];
/// The lock files cargo keeps in a profile folder (1.99 splits the build and artifact locks).
const LOCKS: &[&str] = &[".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

/// The bounds of one search.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub depth: usize,
    pub dirs: usize,
    pub row: Duration,
    pub all: Duration,
}

pub const LIMITS: Limits = Limits {
    depth: DEPTH,
    dirs: DIRS_MAX,
    row: ROW_LIMIT,
    all: DEV_LIMIT,
};

/// What deleting a row does, by its `why` (r3 3: never the word 「安全」); the page words it.
pub fn if_deleted(why: &str) -> &'static str {
    match why {
        BUILD_WHY => "next_build_slower",
        "old_version" => "old_version_gone",
        "download_cache" => "downloaded_again",
        "app_cache" => "app_rebuilds_cache",
        "log" => "log_gone",
        "old_release" => "no_rollback_to_it",
        "old_bundle" => "old_version_gone",
        _ => "unknown",
    }
}

/// A link, or on Windows any reparse point (a junction or a mount point too).
pub fn is_link(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        m.file_type().is_symlink() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}

/// The file system a file is on. Windows has no stable volume number in std: another volume is
/// reached there only through a mount point, a reparse point, which is never entered.
fn dev_of(m: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        m.dev()
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        0
    }
}

/// A file with more than one link: its (device, inode), so it is counted once.
fn linked_file(m: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (m.nlink() > 1).then(|| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        None
    }
}

/// A size and whether it was measured to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    pub complete: bool,
}

/// The size of everything under `p` by `lstat`, stopped at `until` (L4: no link or reparse point
/// followed, no other file system entered, a file with several links counted once).
pub fn measure(p: &Path, until: Instant) -> Measured {
    let Ok(top) = p.symlink_metadata() else {
        return Measured {
            bytes: 0,
            complete: false,
        };
    };
    let dev = dev_of(&top);
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut total = 0u64;
    let mut stack = vec![p.to_path_buf()];
    while let Some(q) = stack.pop() {
        if Instant::now() >= until {
            return Measured {
                bytes: total,
                complete: false,
            };
        }
        let Ok(m) = q.symlink_metadata() else {
            continue;
        };
        if is_link(&m) || dev_of(&m) != dev {
            continue;
        }
        if m.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&q) {
                stack.extend(rd.filter_map(|e| e.ok().map(|e| e.path())));
            }
        } else if m.is_file() {
            if linked_file(&m).is_some_and(|k| !seen.insert(k)) {
                continue;
            }
            total = total.saturating_add(aib_sys::ondisk::bytes(&q, &m));
        }
    }
    Measured {
        bytes: total,
        complete: true,
    }
}

/// A folder name not looked into for build caches: hidden ones (but `*.noindex`, where work trees
/// are kept off Spotlight), the system's own and npm's.
fn passed_over(name: &str) -> bool {
    (name.starts_with('.') && !name.ends_with(".noindex"))
        || matches!(name, "Library" | "AppData" | "node_modules")
}

/// The folders under `root` that carry a `CACHEDIR.TAG`, at most `lim.depth` deep and `lim.dirs`
/// folders looked at, before `until`; no link, reparse point or other file system entered, and a
/// tagged folder not entered. The flag says the search ran to the end.
pub fn tagged_under(root: &Path, lim: &Limits, until: Instant) -> (Vec<PathBuf>, bool) {
    let Ok(rm) = root.symlink_metadata() else {
        return (Vec::new(), true);
    };
    if is_link(&rm) || !rm.is_dir() {
        return (Vec::new(), true);
    }
    let dev = dev_of(&rm);
    let mut found = Vec::new();
    let mut looked = 0usize;
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(root.to_path_buf(), 0)]);
    while let Some((dir, depth)) = queue.pop_front() {
        looked += 1;
        crate::disk_clean_progress::with(|p| p.dir_seen());
        if looked > lim.dirs || Instant::now() >= until {
            return (found, false);
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if passed_over(&name) {
                continue;
            }
            let p = e.path();
            let Ok(m) = p.symlink_metadata() else {
                continue;
            };
            if is_link(&m) || !m.is_dir() || dev_of(&m) != dev {
                continue;
            }
            if p.join("CACHEDIR.TAG").symlink_metadata().is_ok() {
                found.push(p);
            } else if depth + 1 < lim.depth {
                queue.push_back((p, depth + 1));
            }
        }
    }
    (found, true)
}

/// `CACHEDIR.TAG` is a plain file that starts with the signature and names cargo.
fn tag_is_cargos(t: &Path) -> bool {
    use std::io::Read;
    let tag = t.join("CACHEDIR.TAG");
    if !tag.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(&tag).and_then(|f| f.take(4096).read_to_end(&mut head));
    read.is_ok()
        && head.starts_with(TAG_SIGNATURE)
        && head.windows(5).any(|w| w.eq_ignore_ascii_case(b"cargo"))
}

/// A `--target` triple's folder name: three or four parts of lowercase letters, digits, `_`, `.`.
fn triple(name: &str) -> bool {
    let parts: Vec<&str> = name.split('-').collect();
    (3..=4).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
        })
}

fn is_real_dir(p: &Path) -> bool {
    p.symlink_metadata()
        .is_ok_and(|m| !is_link(&m) && m.is_dir())
}

/// A profile folder cargo built into: its `.fingerprint` and `deps`.
fn built(p: &Path) -> bool {
    is_real_dir(&p.join(".fingerprint")) && is_real_dir(&p.join("deps"))
}

/// `t` is a folder cargo made (M1 a/b): its profile folders, or why not. `not_cargo`: the tag is
/// someone else's (pytest leaves one too), never listed nor said.
pub fn shape(t: &Path) -> Result<Vec<PathBuf>, &'static str> {
    if !tag_is_cargos(t) {
        return Err("not_cargo");
    }
    let Ok(rd) = std::fs::read_dir(t) else {
        return Err("unreadable");
    };
    let mut profiles = Vec::new();
    let mut info = false;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        let Ok(m) = p.symlink_metadata() else {
            return Err("unreadable");
        };
        if name == ".git" || name == "Cargo.toml" {
            return Err("source_tree");
        }
        if is_link(&m) {
            return Err("link");
        }
        if name == ".rustc_info.json" {
            info = m.is_file();
        }
        if TOP_NAMES.contains(&name.as_str()) {
            if m.is_dir() && name != "tmp" && name != "doc" && name != "package" {
                profiles.push(p);
            }
        } else if m.is_dir() && triple(&name) {
            let Ok(sub) = std::fs::read_dir(&p) else {
                return Err("unreadable");
            };
            let sub: Vec<PathBuf> = sub
                .flatten()
                .map(|s| s.path())
                .filter(|s| is_real_dir(s))
                .collect();
            // N7 (f163c REVIEW-chain 1b78): a triple folder holds a profile cargo built, not just
            // a name of the shape
            if !sub.iter().any(|s| built(s)) {
                return Err("not_cargo_shape");
            }
            profiles.extend(sub);
        } else {
            return Err("not_cargo_shape");
        }
    }
    if !info || !profiles.iter().any(|p| built(p)) {
        return Err("not_cargo_shape");
    }
    Ok(profiles)
}

fn mtime(p: &Path) -> Option<u64> {
    p.symlink_metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// The newest change of `t`, its first level and each profile folder's first level (not the
/// whole tree); one that cannot be read is none (then it counts as recent).
fn newest(t: &Path, profiles: &[PathBuf]) -> Option<u64> {
    let mut best = mtime(t)?;
    for dir in std::iter::once(t).chain(profiles.iter().map(PathBuf::as_path)) {
        let rd = std::fs::read_dir(dir).ok()?;
        for e in rd.flatten() {
            best = best.max(mtime(&e.path())?);
        }
    }
    Some(best)
}

/// One of the profile folders' lock files is held, or cannot be checked (L2). A lock file is
/// opened read-only (never made) and asked for a shared lock, given back at once; anything but
/// getting it is held. No lock file says nothing (the build folder may be elsewhere).
pub fn locked(profiles: &[PathBuf]) -> bool {
    for p in profiles {
        for l in LOCKS {
            let f = p.join(l);
            match f.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return true,
                Ok(m) if is_link(&m) || !m.is_file() => return true,
                Ok(_) => {}
            }
            let Ok(file) = std::fs::File::open(&f) else {
                return true;
            };
            if file.try_lock_shared().is_err() {
                return true;
            }
            let _ = file.unlock();
        }
    }
    false
}

/// The work tree `t` is in: the nearest folder above it, under `root`, with a `.git`.
fn tree_of(t: &Path, root: &Path) -> Option<PathBuf> {
    t.ancestors()
        .skip(1)
        .take_while(|a| a.starts_with(root) && *a != root)
        .find(|a| a.join(".git").symlink_metadata().is_ok())
        .map(Path::to_path_buf)
}

/// A running process shows a path in `t` or in its work tree, or an open seat works in it.
fn used(t: &Path, tree: Option<&Path>, procs: &[Proc], seats: &[PathBuf]) -> bool {
    let place = tree.unwrap_or(t);
    procs
        .iter()
        .any(|p| p.paths.iter().any(|a| under(a, t) || under(a, place)))
        || seats.iter().any(|s| under(s, place))
}

/// Whether `t` is a build cache that may be listed now, or why not.
pub fn verdict(
    t: &Path,
    root: &Path,
    procs: &[Proc],
    seats: &[PathBuf],
    now: u64,
) -> Result<(), &'static str> {
    if t == root {
        return Err("source_tree");
    }
    let profiles = shape(t)?;
    match newest(t, &profiles) {
        Some(s) if now.saturating_sub(s) >= IDLE_SECS => {}
        _ => return Err("recent"),
    }
    if locked(&profiles) {
        return Err("in_use");
    }
    if used(t, tree_of(t, root).as_deref(), procs, seats) {
        return Err("in_use");
    }
    Ok(())
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The build caches under `root` for `rule`, within `lim`. `seats` = the working folders of the
/// open seats; `None` (they could not be read) lists nothing (L3).
pub fn scan_build(
    rule: &Rule,
    root: &Path,
    procs: &[Proc],
    seats: Option<&[PathBuf]>,
    now: SystemTime,
    lim: &Limits,
) -> (Vec<Cand>, Vec<Skip>) {
    let skip = |path: Option<PathBuf>, reason| Skip {
        rule: rule.id,
        path,
        reason,
    };
    let Some(seats) = seats else {
        return (Vec::new(), vec![skip(None, "seats_unreadable")]);
    };
    let until = Instant::now() + lim.all;
    let (found, complete) = tagged_under(root, lim, until);
    let mut cands = Vec::new();
    let mut skips = Vec::new();
    if !complete {
        skips.push(skip(Some(root.to_path_buf()), "too_big_not_measured"));
    }
    for t in found {
        match verdict(&t, root, procs, seats, secs(now)) {
            Ok(()) => {}
            Err("not_cargo") => continue,
            Err(why) => {
                skips.push(skip(Some(t), why));
                continue;
            }
        }
        let m = measure(&t, (Instant::now() + lim.row).min(until));
        if !m.complete {
            skips.push(skip(Some(t), "too_big_not_measured"));
            continue;
        }
        let Some(ident) = crate::disk_clean::ident(&t) else {
            skips.push(skip(Some(t), "ident_unreadable"));
            continue;
        };
        cands.push(Cand {
            rule: rule.id,
            why: rule.why,
            bytes: m.bytes,
            ident,
            path: t,
        });
    }
    (cands, skips)
}

/// At `clean_apply`, a build cache row checked again (L1): each part from `root` down is a real
/// folder on the same file system (no link, no junction), and it is still one that may be listed.
pub fn still(
    root: &Path,
    path: &Path,
    procs: &[Proc],
    seats: Option<&[PathBuf]>,
    now: SystemTime,
) -> Result<(), &'static str> {
    let Some(seats) = seats else {
        return Err("seats_unreadable");
    };
    let rel = path.strip_prefix(root).map_err(|_| "changed")?;
    let rm = root.symlink_metadata().map_err(|_| "changed")?;
    if is_link(&rm) {
        return Err("link");
    }
    let dev = dev_of(&rm);
    let mut p = root.to_path_buf();
    for part in rel.components() {
        let Component::Normal(n) = part else {
            return Err("changed");
        };
        p.push(n);
        let m = p.symlink_metadata().map_err(|_| "changed")?;
        if is_link(&m) {
            return Err("link");
        }
        if !m.is_dir() || dev_of(&m) != dev {
            return Err("changed");
        }
    }
    verdict(path, root, procs, seats, secs(now))
}

// ---- big items, listed only ----

/// What a big item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    VmImage,
    ContainerImage,
    Backup,
    Video,
    Snapshot,
}

impl What {
    pub fn word(self) -> &'static str {
        match self {
            What::VmImage => "vm_image",
            What::ContainerImage => "container_image",
            What::Backup => "backup",
            What::Video => "video",
            What::Snapshot => "snapshot",
        }
    }
}

/// One big item: a place aibd worked out itself (never one a page sent), what it is, which app's,
/// and where it is cleaned (a key the page words).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Big {
    pub key: String,
    pub what: What,
    pub app: Option<&'static str>,
    pub path: Option<PathBuf>,
    pub clean_at: &'static str,
}

/// The places looked at on macOS, from the home folder: OrbStack, Docker, UTM, the movies folder,
/// and each first-level folder whose name has `backup` in it (only its name and size: N 補).
pub fn big_places_mac(home: &Path) -> Vec<Big> {
    let at = |key: &str, what, app, parts: &[&str], clean_at| Big {
        key: key.into(),
        what,
        app,
        path: Some(parts.iter().fold(home.to_path_buf(), |p, s| p.join(s))),
        clean_at,
    };
    let mut v = vec![
        at(
            "orbstack",
            What::VmImage,
            Some("orbstack"),
            &[".orbstack"],
            "orbstack_settings",
        ),
        at(
            "orbstack_group",
            What::VmImage,
            Some("orbstack"),
            &["Library", "Group Containers", "HUAQ24HBR6.dev.orbstack"],
            "orbstack_settings",
        ),
        at(
            "docker",
            What::ContainerImage,
            Some("docker"),
            &["Library", "Containers", "com.docker.docker"],
            "docker_settings",
        ),
        at(
            "utm",
            What::VmImage,
            Some("utm"),
            &["Library", "Containers", "com.utmapp.UTM"],
            "utm_library",
        ),
        at("movies", What::Video, None, &["Movies"], "finder"),
    ];
    v.extend(backups_in(home));
    v
}

/// The places looked at on Windows: Docker Desktop's and WSL's disk images under LocalAppData,
/// the Videos Known Folder, and the profile's `backup` folders.
pub fn big_places_win(
    local: Option<&Path>,
    profile: Option<&Path>,
    videos: Option<&Path>,
) -> Vec<Big> {
    let mut v = Vec::new();
    if let Some(l) = local {
        for (n, p) in vhdx_under(&l.join("Docker").join("wsl"), 4)
            .into_iter()
            .enumerate()
        {
            v.push(Big {
                key: format!("docker_{n}"),
                what: What::ContainerImage,
                app: Some("docker"),
                path: Some(p),
                clean_at: "docker_settings",
            });
        }
        if let Ok(rd) = std::fs::read_dir(l.join("Packages")) {
            let mut n = 0;
            for e in rd.flatten() {
                let p = e.path().join("LocalState").join("ext4.vhdx");
                if p.symlink_metadata()
                    .is_ok_and(|m| !is_link(&m) && m.is_file())
                {
                    v.push(Big {
                        key: format!("wsl_{n}"),
                        what: What::VmImage,
                        app: Some("wsl"),
                        path: Some(p),
                        clean_at: "wsl_unregister",
                    });
                    n += 1;
                }
            }
        }
    }
    if let Some(vd) = videos {
        v.push(Big {
            key: "videos".into(),
            what: What::Video,
            app: None,
            path: Some(vd.to_path_buf()),
            clean_at: "finder",
        });
    }
    if let Some(p) = profile {
        v.extend(backups_in(p));
    }
    v
}

fn backups_in(dir: &Path) -> Vec<Big> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return v;
    };
    let mut names: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("backup")
        })
        .map(|e| e.path())
        .filter(|p| is_real_dir(p))
        .collect();
    names.sort();
    for (n, p) in names.into_iter().enumerate() {
        v.push(Big {
            key: format!("backup_{n}"),
            what: What::Backup,
            app: None,
            path: Some(p),
            clean_at: "finder",
        });
    }
    v
}

/// `*.vhdx` files under `dir`, at most `depth` deep, no link or reparse point entered (L4).
fn vhdx_under(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(dir.to_path_buf(), 0)]);
    while let Some((d, n)) = queue.pop_front() {
        let Ok(m) = d.symlink_metadata() else {
            continue;
        };
        if is_link(&m) || !m.is_dir() {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(pm) = p.symlink_metadata() else {
                continue;
            };
            if is_link(&pm) {
                continue;
            }
            if pm.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("vhdx"))
            {
                out.push(p);
            } else if pm.is_dir() && n + 1 < depth {
                queue.push_back((p, n + 1));
            }
        }
    }
    out.sort();
    out
}

/// The page's `big` list: each place that is there, measured within `limit` in all and
/// [`ROW_LIMIT`] each (`measured`: `ok` / `timeout` / `unreadable`; a timed-out size is at
/// least what was counted), and the local snapshots' count. No `id` a clean takes (DC9).
pub fn big_list(places: Vec<Big>, snapshots: Option<u64>, limit: Duration) -> Vec<Value> {
    crate::disk_clean_progress::with(|p| p.stage("big", limit));
    let until = Instant::now() + limit;
    let mut out = Vec::new();
    for b in places {
        out.extend(big_one(&b, until));
        // the page's progress: a place not there is a step done too
        crate::disk_clean_progress::with(|pr| pr.step(&b.key, b.what.word()));
    }
    if let Some(n) = snapshots.filter(|n| *n > 0) {
        out.push(json!({
            "key": "b_snapshots", "what": What::Snapshot.word(), "app": "tm", "path": null,
            "bytes": null, "count": n, "measured": "ok", "where": "tmutil",
        }));
    }
    out
}

/// One big place measured by `until` ([`big_list`]); none when it is not there or is a link.
fn big_one(b: &Big, until: Instant) -> Option<Value> {
    let p = b.path.as_deref()?;
    let m = p.symlink_metadata().ok()?;
    if is_link(&m) {
        return None;
    }
    let got = measure(p, (Instant::now() + ROW_LIMIT).min(until));
    let measured = if got.complete {
        "ok"
    } else if got.bytes == 0 && Instant::now() < until {
        "unreadable"
    } else {
        "timeout"
    };
    Some(json!({
        "key": format!("b_{}", b.key), "what": b.what.word(), "app": b.app, "path": p,
        "bytes": got.bytes, "bytes_at_least": !got.complete, "measured": measured,
        "where": b.clean_at,
    }))
}

/// How many local snapshots macOS keeps of `/` (N1: `/usr/bin/tmutil`, empty environment,
/// bounded; only counted, no names). Not on Windows (restore points need an administrator).
pub fn snapshots_now() -> Option<u64> {
    if cfg!(windows) {
        return None;
    }
    let mut c = std::process::Command::new("/usr/bin/tmutil");
    c.args(["listlocalsnapshots", "/"]).env_clear();
    let (code, out) = crate::gh_view::run_timed(c, &crate::timers::SNAPSHOT_COUNT_WAIT, None);
    if code != Some(0) {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out)
            .lines()
            .filter(|l| l.trim_start().starts_with("com.apple."))
            .count() as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_clean::{apply, rules_here, scan_rule, Done, Keep, Roots, Scan};

    const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n";

    fn mkdir(p: &Path) {
        std::fs::create_dir_all(p).expect("dir");
    }

    fn put(p: &Path, body: &[u8]) {
        mkdir(p.parent().expect("parent"));
        std::fs::write(p, body).expect("file");
    }

    /// What the file `p` takes on disk (aib-sys ondisk), what sizes are counted in.
    #[cfg(unix)]
    fn on_disk(p: &Path) -> u64 {
        aib_sys::ondisk::bytes(p, &p.symlink_metadata().expect("meta"))
    }

    /// A build folder as cargo 1.99 leaves it (andymini / lin 11-28).
    fn cargo_target(t: &Path) {
        put(&t.join("CACHEDIR.TAG"), TAG.as_bytes());
        put(&t.join(".rustc_info.json"), b"{}");
        mkdir(&t.join("debug").join(".fingerprint"));
        put(
            &t.join("debug").join("deps").join("libx.rlib"),
            &[b'x'; 1000],
        );
        put(&t.join("debug").join(".cargo-lock"), b"");
    }

    /// Four days on: nothing the test made is recent.
    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_secs(IDLE_SECS + 86_400)
    }

    fn build_rule() -> Rule {
        rules_here()
            .into_iter()
            .find(|r| r.keep == Keep::Build)
            .expect("build rule")
    }

    fn roots(home: &Path) -> Roots {
        Roots {
            home: Some(home.to_path_buf()),
            profile: Some(home.to_path_buf()),
            seat_dirs: Some(Vec::new()),
            ..Roots::default()
        }
    }

    fn scan(home: &Path, procs: &[Proc], seats: &[PathBuf]) -> (Vec<Cand>, Vec<Skip>) {
        scan_build(&build_rule(), home, procs, Some(seats), later(), &LIMITS)
    }

    fn listed(c: &[Cand]) -> Vec<String> {
        let mut v: Vec<String> = c
            .iter()
            .map(|c| {
                c.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        v.sort();
        v
    }

    fn why(s: &[Skip], name: &str) -> Option<&'static str> {
        s.iter()
            .find(|s| {
                s.path
                    .as_deref()
                    .and_then(Path::file_name)
                    .is_some_and(|n| n == name)
            })
            .map(|s| s.reason)
    }

    /// DC1, DC12, DC13 (M1 a): a folder is a build cache by cargo's marks and shape; its name
    /// says nothing, and a tag that is not cargo's is not ours.
    #[test]
    fn a_build_cache_is_told_by_cargos_marks_and_shape_never_by_its_name() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        cargo_target(&home.join("a").join("my-target"));
        let tri = home.join("b").join("wincheck.noindex");
        cargo_target(&tri);
        std::fs::remove_dir_all(tri.join("debug")).expect("rm");
        mkdir(
            &tri.join("x86_64-pc-windows-msvc")
                .join("debug")
                .join(".fingerprint"),
        );
        put(
            &tri.join("x86_64-pc-windows-msvc")
                .join("debug")
                .join("deps")
                .join("liby.rlib"),
            &[b'x'; 1000],
        );
        // named target, no tag
        put(&home.join("c").join("target").join("debug").join("x"), b"x");
        // pytest's tag
        put(&home.join("d").join(".pytest").join("CACHEDIR.TAG"), b"x");
        put(
            &home.join("d").join("pycache").join("CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55\n# created by pytest\n",
        );
        // the tag, no .fingerprint / deps
        let nofp = home.join("e").join("nofp");
        cargo_target(&nofp);
        std::fs::remove_dir_all(nofp.join("debug").join(".fingerprint")).expect("rm");
        // the tag, no .rustc_info.json
        let noinfo = home.join("f").join("noinfo");
        cargo_target(&noinfo);
        std::fs::remove_file(noinfo.join(".rustc_info.json")).expect("rm");
        // a name cargo does not make
        let extra = home.join("g").join("extra");
        cargo_target(&extra);
        put(&extra.join("notes.txt"), b"mine");
        // N7: a name of a triple's shape with no build in it
        let fake = home.join("h").join("fake");
        cargo_target(&fake);
        mkdir(&fake.join("my-own-notes").join("x"));
        let (c, s) = scan(home, &[], &[]);
        assert_eq!(listed(&c), vec!["my-target", "wincheck.noindex"]);
        assert_eq!(why(&s, "pycache"), None, "reason: someone_elses_tag_said");
        assert_eq!(why(&s, "target"), None);
        assert_eq!(why(&s, "nofp"), Some("not_cargo_shape"));
        assert_eq!(why(&s, "noinfo"), Some("not_cargo_shape"));
        assert_eq!(why(&s, "extra"), Some("not_cargo_shape"));
        assert_eq!(
            why(&s, "fake"),
            Some("not_cargo_shape"),
            "reason: triple_shape_taken"
        );
        assert!(c.iter().all(|c| c.why == BUILD_WHY && c.bytes >= 1000));
    }

    /// DC2, DC14, DC15 (M1 b, L1): a folder with source in it, the home folder, a work tree's
    /// root and anything reached through a link are never listed; at apply each part is looked
    /// at again.
    #[cfg(unix)]
    #[test]
    fn source_trees_the_home_and_links_are_never_listed() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        cargo_target(home); // the home folder itself carries the marks
        let src = home.join("a").join("src-tree");
        cargo_target(&src);
        put(&src.join("Cargo.toml"), b"[package]");
        let git = home.join("b").join("git-tree");
        cargo_target(&git);
        mkdir(&git.join(".git"));
        let real = home.join("c").join("real");
        cargo_target(&real);
        std::os::unix::fs::symlink(&real, home.join("c").join("via-link")).expect("link");
        std::os::unix::fs::symlink(home.join("c"), home.join("linked-parent")).expect("link");
        let tagl = home.join("d").join("tag-link");
        cargo_target(&tagl);
        std::fs::remove_file(tagl.join("CACHEDIR.TAG")).expect("rm");
        std::os::unix::fs::symlink(real.join("CACHEDIR.TAG"), tagl.join("CACHEDIR.TAG"))
            .expect("link");
        let inner = home.join("e").join("inner-link");
        cargo_target(&inner);
        std::os::unix::fs::symlink(&real, inner.join("release")).expect("link");
        let (c, s) = scan(home, &[], &[]);
        assert_eq!(listed(&c), vec!["real"]);
        assert_eq!(why(&s, "src-tree"), Some("source_tree"));
        assert_eq!(why(&s, "git-tree"), Some("source_tree"));
        assert_eq!(why(&s, "inner-link"), Some("link"));
        assert_eq!(why(&s, "tag-link"), None, "reason: a_linked_tag_is_cargos");
        assert_eq!(
            verdict(home, home, &[], &[], secs(later())),
            Err("source_tree")
        );
        // apply: reached through a linked parent, or the folder is now a link
        assert_eq!(
            still(
                home,
                &home.join("linked-parent").join("real"),
                &[],
                Some(&[]),
                later()
            ),
            Err("link")
        );
        assert_eq!(still(home, &real, &[], Some(&[]), later()), Ok(()));
    }

    /// DC3, DC4, DC5, DC6, DC17 (r3, L2, c): changed in the last three days, a lock file held or
    /// not a plain file, a process or an open seat in it or in its work tree: left alone. A lock
    /// file that is not there is never made.
    #[test]
    fn a_build_cache_changed_lately_or_in_use_is_left_alone() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        let t = home.join("free");
        cargo_target(&t);
        assert_eq!(
            verdict(&t, home, &[], &[], secs(SystemTime::now())),
            Err("recent")
        );
        assert_eq!(verdict(&t, home, &[], &[], secs(later())), Ok(()));
        // a held lock
        let lock = std::fs::File::open(t.join("debug").join(".cargo-lock")).expect("open");
        lock.lock().expect("lock");
        assert_eq!(verdict(&t, home, &[], &[], secs(later())), Err("in_use"));
        lock.unlock().expect("unlock");
        drop(lock);
        // no lock file: nothing made, still listed
        std::fs::remove_file(t.join("debug").join(".cargo-lock")).expect("rm");
        assert_eq!(verdict(&t, home, &[], &[], secs(later())), Ok(()));
        assert!(
            !t.join("debug").join(".cargo-lock").exists(),
            "reason: lock_file_made"
        );
        // a lock name that is a folder cannot be checked
        mkdir(&t.join("debug").join(".cargo-build-lock"));
        assert_eq!(verdict(&t, home, &[], &[], secs(later())), Err("in_use"));
        std::fs::remove_dir(t.join("debug").join(".cargo-build-lock")).expect("rm");
        // a process in the work tree, an open seat in the work tree
        let tree = home.join("wt").join("tree");
        mkdir(&tree.join(".git"));
        let tt = tree.join("target");
        cargo_target(&tt);
        assert_eq!(verdict(&tt, home, &[], &[], secs(later())), Ok(()));
        let p = Proc {
            name: "zsh".into(),
            paths: vec![tree.join("src")],
            exe: None,
        };
        assert_eq!(
            verdict(&tt, home, std::slice::from_ref(&p), &[], secs(later())),
            Err("in_use")
        );
        assert_eq!(
            verdict(&tt, home, &[], &[tree.join("crates")], secs(later())),
            Err("in_use")
        );
        // a seat elsewhere does not hold it
        assert_eq!(
            verdict(&tt, home, &[], &[home.join("other")], secs(later())),
            Ok(())
        );
    }

    /// DC18 (L3): processes or seats that cannot be read list no build cache at all.
    #[test]
    fn unread_processes_or_seats_list_no_build_cache() {
        let h = tempfile::tempdir().expect("tmp");
        cargo_target(&h.path().join("t"));
        let r = roots(h.path());
        let (c, _) = scan_rule(&build_rule(), &r, Some(&[]), later());
        assert_eq!(c.len(), 1);
        let (c, s) = scan_rule(&build_rule(), &r, None, later());
        assert!(c.is_empty());
        assert!(s.iter().any(|s| s.reason == "procs_unreadable"));
        let blind = Roots {
            seat_dirs: None,
            ..roots(h.path())
        };
        let (c, s) = scan_rule(&build_rule(), &blind, Some(&[]), later());
        assert!(c.is_empty(), "reason: listed_without_the_seats");
        assert_eq!(s[0].reason, "seats_unreadable");
        let t = h.path().join("t");
        assert_eq!(still(h.path(), &t, &[], Some(&[]), later()), Ok(()));
        assert_eq!(
            still(h.path(), &t, &[], None, later()),
            Err("seats_unreadable")
        );
    }

    /// DC7, DC8, DC19 (r3 4, L4): the search stops at its depth and folder count, a size not
    /// measured in time is not a row, a file with two links is counted once.
    #[test]
    fn the_search_and_the_sizes_are_bounded() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        cargo_target(&home.join("1").join("2").join("3").join("4").join("t4"));
        cargo_target(
            &home
                .join("1")
                .join("2")
                .join("3")
                .join("4")
                .join("5")
                .join("t5"),
        );
        let (c, _) = scan(home, &[], &[]);
        assert_eq!(listed(&c), vec!["t4"], "reason: depth_not_bounded");
        let few = Limits { dirs: 2, ..LIMITS };
        let (found, complete) = tagged_under(home, &few, Instant::now() + LIMITS.all);
        assert!(found.is_empty() && !complete, "reason: folders_not_bounded");
        // out of time: measured to no end, and the row is left out
        let past = Instant::now();
        assert!(!measure(home, past).complete);
        let none = Limits {
            row: Duration::ZERO,
            ..LIMITS
        };
        let (c, s) = scan_build(&build_rule(), home, &[], Some(&[]), later(), &none);
        assert!(c.is_empty(), "reason: unmeasured_row_listed");
        assert_eq!(why(&s, "t4"), Some("too_big_not_measured"));
        #[cfg(unix)]
        {
            let d = home.join("hl");
            put(&d.join("a"), &[b'x'; 4096]);
            std::fs::hard_link(d.join("a"), d.join("b")).expect("hard link");
            let one = on_disk(&d.join("a"));
            assert!(one >= 4096);
            assert_eq!(measure(&d, Instant::now() + LIMITS.row).bytes, one);
        }
    }

    /// DC16 (L1): a build cache moved away and another put under its name after the scan is not
    /// moved; the one scanned is moved when it is still the same.
    #[test]
    fn a_build_cache_swapped_after_the_scan_is_not_moved() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path().join("home");
        let t = home.join("proj").join("target");
        cargo_target(&t);
        cargo_target(&home.join("other").join("target"));
        let r = roots(&home);
        let rule = build_rule();
        let (c, _) = scan_rule(&rule, &r, Some(&[]), later());
        assert_eq!(c.len(), 2);
        let scan = Scan {
            id: "cs_t".into(),
            at: secs(later()),
            rows: c
                .into_iter()
                .enumerate()
                .map(|(i, c)| (format!("c_{i}"), c))
                .collect(),
        };
        let swapped = scan
            .rows
            .iter()
            .find(|(_, c)| c.path == t)
            .map(|(i, _)| i.clone())
            .expect("row");
        let kept = scan
            .rows
            .iter()
            .find(|(_, c)| c.path != t)
            .map(|(i, _)| i.clone())
            .expect("row");
        std::fs::rename(&t, home.join("proj").join("was")).expect("mv");
        cargo_target(&t);
        let trash = h.path().join("trash");
        let done = apply(
            &scan,
            &[swapped.clone(), kept.clone()],
            &[rule],
            &r,
            Some(&[]),
            &trash,
            later(),
        );
        assert_eq!(
            done[0],
            Done::Skipped {
                id: swapped,
                reason: "changed"
            }
        );
        assert!(matches!(&done[1], Done::Moved { id, .. } if *id == kept));
        assert!(t.exists() && home.join("proj").join("was").exists());
    }

    /// DC16, the plan's own look: `apply` is the plan and then the move, and each looks at the
    /// entry again, so the test above stays green with either look gone. This one reads the
    /// plan alone (the look right before the move has its own in disk_clean's tests).
    #[test]
    fn the_plan_does_not_take_a_build_cache_swapped_after_the_scan() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path().join("home");
        let t = home.join("proj").join("target");
        cargo_target(&t);
        let r = roots(&home);
        let rule = build_rule();
        let (c, _) = scan_rule(&rule, &r, Some(&[]), later());
        assert_eq!(c.len(), 1);
        let scan = Scan {
            id: "cs_t".into(),
            at: secs(later()),
            rows: c.into_iter().map(|c| ("c_0".to_owned(), c)).collect(),
        };
        std::fs::rename(&t, home.join("proj").join("was")).expect("mv");
        cargo_target(&t);
        let plan =
            crate::disk_clean::plan_apply(&scan, &["c_0".into()], &[rule], &r, Some(&[]), later());
        assert_eq!(
            plan,
            vec![crate::disk_clean::Planned::Skip {
                id: "c_0".into(),
                reason: "changed"
            }],
            "reason: swapped_build_cache_planned"
        );
    }

    /// L2 (f163c REVIEW-chain-6770f-f163c-1b78c277): a sparse disk image says it is 16 GiB and
    /// holds nothing: the big item and a build row show what it takes on disk, not its length
    /// (Unix: a file made longer without writing is sparse; Windows: aib-sys ondisk's own test)
    #[cfg(unix)]
    #[test]
    fn a_sparse_disk_image_is_shown_by_what_it_holds() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        let img = home.join(".orbstack").join("data.img");
        mkdir(img.parent().expect("parent"));
        std::fs::File::create(&img)
            .and_then(|f| f.set_len(1 << 34))
            .expect("sparse");
        let v = crate::disk_clean::scan_now(home, &[], &roots(home), Some(&[]));
        let big = v["big"].as_array().expect("big");
        let b = big
            .iter()
            .find(|b| b["key"] == "b_orbstack")
            .and_then(|b| b["bytes"].as_u64())
            .expect("b_orbstack");
        assert!(b < 1_000_000, "reason: sparse_length_shown {b}");
        assert!(measure(img.parent().expect("dir"), Instant::now() + LIMITS.row).bytes < 1_000_000);
        assert!(crate::disk_clean::size_of(img.parent().expect("dir")) < 1_000_000);
    }

    /// DC9 (r3 2): VM and container images, backups and videos are listed with their size,
    /// what they are and where they are cleaned, never as a row and with no id a clean takes;
    /// a backup folder is named, never walked into the list.
    #[cfg(unix)]
    #[test]
    fn big_items_are_listed_with_no_id_a_clean_takes() {
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path();
        put(&home.join(".orbstack").join("data.img"), &[b'x'; 2048]);
        put(&home.join("Movies").join("a.mov"), &[b'x'; 100]);
        put(
            &home.join("Ez2-backup.noindex").join("secret-name.db"),
            &[b'x'; 10],
        );
        let r = Roots {
            snapshots: Some(3),
            ..roots(home)
        };
        let v = crate::disk_clean::scan_now(home, &[], &r, Some(&[]));
        let big = v["big"].as_array().expect("big");
        let key = |k: &str| big.iter().find(|b| b["key"] == k).cloned().expect(k);
        assert_eq!(key("b_orbstack")["what"], "vm_image");
        assert_eq!(
            key("b_orbstack")["bytes"],
            on_disk(&home.join(".orbstack").join("data.img"))
        );
        assert_eq!(key("b_orbstack")["where"], "orbstack_settings");
        assert_eq!(key("b_movies")["what"], "video");
        assert_eq!(
            key("b_backup_0")["bytes"],
            on_disk(&home.join("Ez2-backup.noindex").join("secret-name.db"))
        );
        assert_eq!(key("b_snapshots")["count"], 3);
        assert!(big.iter().all(|b| b.get("id").is_none()));
        assert!(
            !v.to_string().contains("secret-name"),
            "reason: backup_walked_into"
        );
        assert!(v["rows"].as_array().is_some_and(Vec::is_empty));
        let scan = Scan {
            id: "cs_t".into(),
            at: 0,
            rows: Vec::new(),
        };
        let ids: Vec<String> = big
            .iter()
            .map(|b| b["key"].as_str().unwrap_or("").into())
            .collect();
        assert_eq!(crate::disk_clean::known_ids(&scan, &ids), 0);
        // N1: the one program this class runs is tmutil by its full path, with no environment
        let src = include_str!("disk_clean_dev.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap_or_default();
        assert_eq!(code.matches("Command::new(").count(), 1);
        assert!(code.contains("Command::new(\"/usr/bin/tmutil\");"));
        assert!(code.contains(".env_clear();"));
    }

    /// DC10 (r3 3): each row says what deleting it does, in a word the page words; never 「安全」.
    #[cfg(unix)]
    #[test]
    fn each_row_says_what_deleting_it_does() {
        for r in crate::disk_clean::RULES {
            assert_ne!(if_deleted(r.why), "unknown", "{}", r.id);
        }
        assert_eq!(if_deleted(BUILD_WHY), "next_build_slower");
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path().join("home");
        cargo_target(&home.join("p").join("target"));
        // a scan four days on is not possible through scan_now (it reads the clock): age the files
        let old = SystemTime::now() - Duration::from_secs(IDLE_SECS + 86_400);
        for p in [
            home.join("p").join("target"),
            home.join("p").join("target").join("CACHEDIR.TAG"),
            home.join("p").join("target").join(".rustc_info.json"),
            home.join("p").join("target").join("debug"),
            home.join("p")
                .join("target")
                .join("debug")
                .join(".fingerprint"),
            home.join("p").join("target").join("debug").join("deps"),
            home.join("p")
                .join("target")
                .join("debug")
                .join(".cargo-lock"),
        ] {
            let f = std::fs::File::options().read(true).open(&p).expect("open");
            f.set_modified(old).expect("age");
        }
        let v = crate::disk_clean::scan_now(&home, &[build_rule()], &roots(&home), Some(&[]));
        assert_eq!(v["rows"][0]["if_deleted"], "next_build_slower", "{v}");
        assert_eq!(v["rows"][0]["level"], 2, "reason: row_level {v}");
        assert!(!v.to_string().contains("安全"));
    }

    /// IFACE-diskclean-progress r0 (Andy 11-28 19:3x): a whole scan says every step: each rule,
    /// each big place (there or not), the red level; the build caches' search counts its
    /// folders; every stage it went through is timed; at the end the steps are all done.
    #[test]
    fn a_whole_scan_says_every_step_it_makes() {
        static P: crate::disk_clean_progress::Progress =
            crate::disk_clean_progress::Progress::new();
        let h = tempfile::tempdir().expect("tmp");
        let home = h.path().join("home");
        cargo_target(&home.join("p").join("target"));
        let r = roots(&home);
        let rules = [build_rule()];
        let c = crate::disk_clean_progress::claim(&P, 1).expect("claim");
        let v = crate::disk_clean::scan_now_said(&home, &rules, &r, Some(&[]), &c);
        assert_eq!(v["state"], "ok", "{v}");
        assert_eq!(
            P.json()["state"],
            "scanning",
            "reason: ended_before_the_claim"
        );
        drop(c);
        let p = P.json();
        let places = if cfg!(windows) {
            big_places_win(
                r.local_app_data.as_deref(),
                r.profile.as_deref(),
                r.videos.as_deref(),
            )
        } else {
            big_places_mac(&home)
        };
        let total = (rules.len() + places.len() + 1) as u64;
        assert_eq!(p["steps_total"], total, "{p}");
        assert_eq!(p["steps_done"], total, "reason: steps_not_all_said {p}");
        assert_eq!(p["state"], "done");
        assert_eq!(p["now"], "red");
        assert_eq!(p["now_kind"], "red");
        assert!(
            p["build_dirs"].as_u64().unwrap() >= 1,
            "reason: dirs_not_counted {p}"
        );
        for s in ["start", "purge", "build", "big", "red"] {
            assert!(
                p["stage_ms"].get(s).is_some(),
                "reason: stage_not_timed {s} {p}"
            );
        }
        assert!(
            p["stage_ms"].get("rules").is_none(),
            "reason: build_said_as_rules {p}"
        );
    }

    /// DC11 (r3 5): on Windows build caches are looked for under the profile Known Folder (never
    /// an environment variable), and Docker's and WSL's disk images are found where they are.
    #[test]
    fn windows_looks_under_the_profile_known_folder_and_finds_the_disk_images() {
        let win = crate::disk_clean::RULES
            .iter()
            .find(|r| r.os == crate::disk_clean::Os::Windows && r.keep == Keep::Build)
            .expect("windows rule");
        assert_eq!(win.root, crate::disk_clean::Root::Profile);
        let src = include_str!("disk_clean.rs");
        assert!(
            src.contains("profile: aib_sys::winshortcut::profile_folder(),"),
            "reason: profile_not_asked_of_the_os"
        );
        let h = tempfile::tempdir().expect("tmp");
        let l = h.path();
        put(
            &l.join("Docker")
                .join("wsl")
                .join("disk")
                .join("docker_data.vhdx"),
            b"x",
        );
        put(
            &l.join("Packages")
                .join("CanonicalGroupLimited.Ubuntu")
                .join("LocalState")
                .join("ext4.vhdx"),
            b"x",
        );
        let v = big_places_win(Some(l), None, None);
        let words: Vec<(&str, &str)> = v.iter().map(|b| (b.what.word(), b.clean_at)).collect();
        assert_eq!(
            words,
            vec![
                ("container_image", "docker_settings"),
                ("vm_image", "wsl_unregister")
            ]
        );
    }
}
