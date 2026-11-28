//! The built-in plugin `disk-clean` (Andy 11-27 22:26:「一個啟用之後可以清理空間」;
//! DESIGN-plugins-perf-clean-ebab8-1127 §C, 3e53b PRE-READ r1 C; IFACE-disk-clean-6770f-1127 r1):
//!
//! - `{"type":"clean_scan"}`: measures what a fixed table ([`RULES`]) says is safe to delete —
//!   old versions the AI tools' updaters left, download and app caches, logs (the skill
//!   ez2-ai-disk-clean, first class) — and lists each with an id. Nothing outside the table is
//!   ever listed; the current version, a pinned one, a newer one, one changed in the last hour,
//!   one a running process uses, a link, and anything whose current version cannot be told are
//!   left out with the reason. The list is kept in aibd (the newest scan only, 10 minutes).
//! - `{"type":"clean_apply","ids":[…],"ticket"?}`: the owner's fingerprint, then each listed id
//!   is checked again (still in the table, still a candidate, not a link, the same folder as
//!   scanned) and moved, by a rename on the same volume, into AIB's own trash. **The page sends
//!   ids, never paths** (3e53b M1): a page, or a page an AI wrote into, cannot name what moves.
//! - `{"type":"clean_empty","ticket"?}`: the owner's fingerprint, then the trash is emptied now.
//!
//! The trash (`<AIB home>/state/disk-clean/trash/<unix>-<id>/`) is emptied of items older than
//! [`PURGE_SECS`] at each scan and apply; until then an item can be moved back (`item.json` says
//! from where). Nothing is copied: a move that is not a rename is not done. Deleting goes through
//! `std::fs::remove_dir_all` (links are removed, never followed) on the trash's own children only.
//!
//! On Windows the table has only what is known (npm's documented cache under the Known Folder
//! LocalAppData); the other tools' Windows folders are not measured yet and are not listed.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const PLUGIN: &str = "disk-clean";
pub const SCAN: &str = "clean_scan";
pub const APPLY: &str = "clean_apply";
pub const EMPTY: &str = "clean_empty";
/// The owner's fingerprint for moving the listed entries into the trash.
pub const OP_APPLY: &str = "clean.apply";
/// The owner's fingerprint for emptying the trash now.
pub const OP_EMPTY: &str = "clean.empty";

/// A trash item is deleted for good this long after it was moved there.
pub const PURGE_SECS: u64 = 7 * 86_400;
/// A scan's ids are good for this long.
pub const SCAN_SECS: u64 = 600;
/// An entry changed this recently may be a download going on: left alone.
pub const RECENT_SECS: u64 = 3_600;
/// At most this many files are counted for one entry's size.
const SIZE_WALK_MAX: usize = 400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
}

/// Where a rule's path starts. Windows roots are Known Folders asked of the OS, never the
/// environment (3e53b PRE-READ C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    /// The account's home folder (macOS).
    Home,
    /// `FOLDERID_LocalAppData` (Windows).
    LocalAppData,
}

/// Which entries of a rule's folder are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// Each entry is a version: the newest is kept, and AIB's pinned copilot version.
    Newest,
    /// The link at this path (under the same root) leads to the current entry: it is kept, and
    /// so is every entry newer than it. A link that cannot be read, or that leads to no entry of
    /// the folder, keeps the whole folder (the current one cannot be told).
    Link(&'static [&'static str]),
    /// The folder itself is the one entry (a cache or a log folder).
    Whole,
}

/// One line of the fixed table.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub id: &'static str,
    pub os: Os,
    pub root: Root,
    /// The folder, from the root, as plain parts (no `.`, `..`, separators).
    pub parent: &'static [&'static str],
    pub keep: Keep,
    /// `old_version` / `download_cache` / `app_cache` / `log`: why it is safe, for the page.
    pub why: &'static str,
    /// While a program of one of these names runs, the rule moves nothing (an app's cache is
    /// not moved under the running app).
    pub busy: &'static [&'static str],
}

const NPM: &[&str] = &["npm", "npx", "npm-cli.js", "npx-cli.js"];
const CLAUDE_APP: &[&str] = &["Claude"];
const CURSOR_APP: &[&str] = &["Cursor"];
const AS: &str = "Application Support";

const fn r(
    id: &'static str,
    os: Os,
    root: Root,
    parent: &'static [&'static str],
    keep: Keep,
    why: &'static str,
    busy: &'static [&'static str],
) -> Rule {
    Rule {
        id,
        os,
        root,
        parent,
        keep,
        why,
        busy,
    }
}

/// The table: the skill ez2-ai-disk-clean's first class (measured on a Mac 11-26), and on
/// Windows only npm's documented cache. Only old versions, download caches, app caches and logs:
/// no login, token, setting, memory or conversation (every_rule_stays_away_from_logins_and_settings).
pub const RULES: &[Rule] = &[
    r(
        "copilot-old",
        Os::Mac,
        Root::Home,
        &["Library", "Caches", "copilot", "pkg", "darwin-arm64"],
        Keep::Newest,
        "old_version",
        &[],
    ),
    r(
        "copilot-old-x64",
        Os::Mac,
        Root::Home,
        &["Library", "Caches", "copilot", "pkg", "darwin-x64"],
        Keep::Newest,
        "old_version",
        &[],
    ),
    r(
        "claude-old",
        Os::Mac,
        Root::Home,
        &[".local", "share", "claude", "versions"],
        Keep::Link(&[".local", "bin", "claude"]),
        "old_version",
        &[],
    ),
    r(
        "codex-daemon-old",
        Os::Mac,
        Root::Home,
        &[".codex", "packages", "app-server-daemon", "releases"],
        Keep::Link(&[".codex", "packages", "app-server-daemon", "current"]),
        "old_version",
        &[],
    ),
    r(
        "codex-cli-old",
        Os::Mac,
        Root::Home,
        &[".codex", "packages", "standalone", "releases"],
        Keep::Link(&[".codex", "packages", "standalone", "current"]),
        "old_version",
        &[],
    ),
    r(
        "grok-old",
        Os::Mac,
        Root::Home,
        &[".grok", "downloads"],
        Keep::Link(&[".grok", "bin", "grok"]),
        "old_version",
        &[],
    ),
    r(
        "npm-cache",
        Os::Mac,
        Root::Home,
        &[".npm", "_cacache"],
        Keep::Whole,
        "download_cache",
        NPM,
    ),
    r(
        "npx-cache",
        Os::Mac,
        Root::Home,
        &[".npm", "_npx"],
        Keep::Whole,
        "download_cache",
        NPM,
    ),
    r(
        "claude-app-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Claude", "Cache"],
        Keep::Whole,
        "app_cache",
        CLAUDE_APP,
    ),
    r(
        "claude-app-code-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Claude", "Code Cache"],
        Keep::Whole,
        "app_cache",
        CLAUDE_APP,
    ),
    r(
        "claude-app-gpu-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Claude", "GPUCache"],
        Keep::Whole,
        "app_cache",
        CLAUDE_APP,
    ),
    r(
        "claude-app-dawn-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Claude", "GraphiteDawnCache"],
        Keep::Whole,
        "app_cache",
        CLAUDE_APP,
    ),
    r(
        "cursor-app-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Cursor", "Cache"],
        Keep::Whole,
        "app_cache",
        CURSOR_APP,
    ),
    r(
        "cursor-app-gpu-cache",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Cursor", "GPUCache"],
        Keep::Whole,
        "app_cache",
        CURSOR_APP,
    ),
    r(
        "cursor-app-vsix",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Cursor", "CachedExtensionVSIXs"],
        Keep::Whole,
        "app_cache",
        CURSOR_APP,
    ),
    r(
        "cursor-caches",
        Os::Mac,
        Root::Home,
        &["Library", "Caches", "Cursor"],
        Keep::Whole,
        "app_cache",
        CURSOR_APP,
    ),
    r(
        "cursor-logs",
        Os::Mac,
        Root::Home,
        &["Library", AS, "Cursor", "logs"],
        Keep::Whole,
        "log",
        CURSOR_APP,
    ),
    r(
        "antigravity-log",
        Os::Mac,
        Root::Home,
        &[".gemini", "antigravity-cli", "log"],
        Keep::Whole,
        "log",
        &[],
    ),
    // npm's documented default cache on Windows is %LocalAppData%\npm-cache
    r(
        "npm-cache",
        Os::Windows,
        Root::LocalAppData,
        &["npm-cache", "_cacache"],
        Keep::Whole,
        "download_cache",
        NPM,
    ),
    r(
        "npx-cache",
        Os::Windows,
        Root::LocalAppData,
        &["npm-cache", "_npx"],
        Keep::Whole,
        "download_cache",
        NPM,
    ),
];

/// The rules of this system.
pub fn rules_here() -> Vec<Rule> {
    let os = if cfg!(windows) { Os::Windows } else { Os::Mac };
    RULES.iter().copied().filter(|r| r.os == os).collect()
}

/// The roots as found now; a root that is not known is `None` (its rules list nothing).
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
}

impl Roots {
    fn of(&self, r: Root) -> Option<&Path> {
        match r {
            Root::Home => self.home.as_deref(),
            Root::LocalAppData => self.local_app_data.as_deref(),
        }
    }

    /// This machine's roots: the home folder on macOS; LocalAppData asked of the OS on Windows.
    pub fn here() -> Self {
        if cfg!(windows) {
            Roots {
                home: None,
                local_app_data: aib_sys::winshortcut::program_folder("LOCALAPPDATA"),
            }
        } else {
            Roots {
                home: crate::seats::home_dir(|k| std::env::var(k).ok()),
                local_app_data: None,
            }
        }
    }
}

/// One running process, as far as this check needs: its name and every path it shows (its
/// executable, its working folder, the arguments that are paths).
#[derive(Clone, Debug, Default)]
pub struct Proc {
    pub name: String,
    pub paths: Vec<PathBuf>,
}

/// The processes running now; `None` = they could not be read (then nothing is moved).
pub fn procs_now() -> Option<Vec<Proc>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cwd(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let out: Vec<Proc> = sys
        .processes()
        .values()
        .map(|p| {
            let mut paths: Vec<PathBuf> = Vec::new();
            paths.extend(p.exe().map(Path::to_path_buf));
            paths.extend(p.cwd().map(Path::to_path_buf));
            paths.extend(
                p.cmd()
                    .iter()
                    .map(PathBuf::from)
                    .filter(|a| a.is_absolute()),
            );
            Proc {
                name: p.name().to_string_lossy().into_owned(),
                paths,
            }
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// What says an entry is the same one that was scanned: device and inode on Unix; on Windows
/// the creation time (std has no stable file index), with the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ident {
    a: u64,
    b: u64,
    dir: bool,
}

#[cfg(unix)]
fn ident(m: &std::fs::Metadata) -> Ident {
    use std::os::unix::fs::MetadataExt;
    Ident {
        a: m.dev(),
        b: m.ino(),
        dir: m.is_dir(),
    }
}

#[cfg(windows)]
fn ident(m: &std::fs::Metadata) -> Ident {
    use std::os::windows::fs::MetadataExt;
    Ident {
        a: m.creation_time(),
        b: 0,
        dir: m.is_dir(),
    }
}

/// One entry that may be moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cand {
    pub rule: &'static str,
    pub why: &'static str,
    pub path: PathBuf,
    pub bytes: u64,
    pub ident: Ident,
}

/// One entry, or one rule, left alone, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skip {
    pub rule: &'static str,
    pub path: Option<PathBuf>,
    pub reason: &'static str,
}

/// `1.0.116` ⇒ `[1, 0, 116]`; a name that is not two or more dot-separated numbers is none.
pub fn version(s: &str) -> Option<Vec<u64>> {
    let v: Option<Vec<u64>> = s
        .split('.')
        .map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect();
    v.filter(|v| v.len() >= 2)
}

/// The folder of a rule, walked part by part: every part a real folder, none a link, and the
/// result still under the root once resolved. `Err(reason)` for a link; `Ok(None)` when it is
/// not there.
fn folder_of(root: &Path, parts: &[&str]) -> Result<Option<PathBuf>, &'static str> {
    match root.symlink_metadata() {
        Ok(m) if m.file_type().is_symlink() => return Err("root_link"),
        Ok(m) if m.is_dir() => {}
        _ => return Ok(None),
    }
    let mut p = root.to_path_buf();
    for part in parts {
        p.push(part);
        match p.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => return Err("link"),
            Ok(m) if m.is_dir() => {}
            _ => return Ok(None),
        }
    }
    let (Ok(real), Ok(real_root)) = (p.canonicalize(), root.canonicalize()) else {
        return Ok(None);
    };
    if !real.starts_with(&real_root) {
        return Err("link");
    }
    Ok(Some(p))
}

/// The size of everything under `p`, links not followed; at most [`SIZE_WALK_MAX`] entries.
pub fn size_of(p: &Path) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![p.to_path_buf()];
    while let Some(q) = stack.pop() {
        seen += 1;
        if seen > SIZE_WALK_MAX {
            break;
        }
        let Ok(m) = q.symlink_metadata() else {
            continue;
        };
        if m.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&q) {
                stack.extend(rd.filter_map(|e| e.ok().map(|e| e.path())));
            }
        } else if m.is_file() {
            total = total.saturating_add(m.len());
        }
    }
    total
}

fn modified_secs(m: &std::fs::Metadata) -> Option<u64> {
    m.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn name_of_proc_word(s: &str) -> String {
    let s = s.rsplit(['/', '\\']).next().unwrap_or(s);
    s.strip_suffix(".exe").unwrap_or(s).to_string()
}

/// Is a program of one of `busy`'s names running?
fn app_running(procs: &[Proc], busy: &[&str]) -> bool {
    procs.iter().any(|p| {
        busy.iter()
            .any(|b| name_of_proc_word(&p.name).eq_ignore_ascii_case(b))
            || p.paths.iter().any(|a| {
                a.file_name().is_some_and(|f| {
                    busy.iter()
                        .any(|b| f.to_string_lossy().eq_ignore_ascii_case(b))
                })
            })
    })
}

/// Does a running process show a path inside `entry` (its program, its folder, an argument)?
fn in_use(procs: &[Proc], entry: &Path) -> bool {
    procs
        .iter()
        .any(|p| p.paths.iter().any(|a| a.starts_with(entry)))
}

/// Is `a` older than `b`: by version when both names are versions, else by the time changed.
fn older(a: (&str, Option<u64>), b: (&str, Option<u64>)) -> Option<bool> {
    match (version(a.0), version(b.0)) {
        (Some(x), Some(y)) => Some(x < y),
        _ => Some(a.1? < b.1?),
    }
}

/// What one rule lists now: its candidates and what it leaves out.
pub fn scan_rule(
    rule: &Rule,
    roots: &Roots,
    procs: Option<&[Proc]>,
    now: SystemTime,
) -> (Vec<Cand>, Vec<Skip>) {
    let skip = |path: Option<PathBuf>, reason| Skip {
        rule: rule.id,
        path,
        reason,
    };
    let Some(root) = roots.of(rule.root) else {
        return (Vec::new(), Vec::new());
    };
    let folder = match folder_of(root, rule.parent) {
        Ok(Some(f)) => f,
        Ok(None) => return (Vec::new(), Vec::new()),
        Err(why) => return (Vec::new(), vec![skip(None, why)]),
    };
    // the processes could not be read: nothing is moved (失敗一律拒)
    let Some(procs) = procs else {
        return (Vec::new(), vec![skip(Some(folder), "procs_unreadable")]);
    };
    if app_running(procs, rule.busy) {
        return (Vec::new(), vec![skip(Some(folder), "app_running")]);
    }
    let now_secs = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // (path, name, metadata) of each entry, links set aside
    let mut entries: Vec<(PathBuf, String, std::fs::Metadata)> = Vec::new();
    let mut skips: Vec<Skip> = Vec::new();
    if rule.keep == Keep::Whole {
        match folder.symlink_metadata() {
            Ok(m) => entries.push((folder.clone(), String::new(), m)),
            Err(_) => return (Vec::new(), Vec::new()),
        }
    } else {
        let Ok(rd) = std::fs::read_dir(&folder) else {
            return (Vec::new(), vec![skip(Some(folder), "unreadable")]);
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = p.symlink_metadata() else {
                continue;
            };
            if m.file_type().is_symlink() {
                skips.push(skip(Some(p), "link"));
                continue;
            }
            entries.push((p, e.file_name().to_string_lossy().into_owned(), m));
        }
    }
    // which entry is current, by the rule's own way; not told ⇒ nothing of the rule moves
    let current: Option<String> = match rule.keep {
        Keep::Whole => None,
        Keep::Newest => entries
            .iter()
            .filter_map(|(_, n, _)| version(n).map(|v| (v, n.clone())))
            .max()
            .map(|(_, n)| n),
        Keep::Link(parts) => {
            let mut link = root.to_path_buf();
            link.extend(parts);
            let target = std::fs::read_link(&link).ok();
            let name = target
                .as_ref()
                .and_then(|t| t.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            match name.filter(|n| entries.iter().any(|(_, e, _)| e == n)) {
                Some(n) => Some(n),
                None => return (Vec::new(), vec![skip(Some(folder), "keep_unknown")]),
            }
        }
    };
    let current_mod = current.as_ref().and_then(|c| {
        entries
            .iter()
            .find(|(_, n, _)| n == c)
            .and_then(|(_, _, m)| modified_secs(m))
    });
    let mut cands = Vec::new();
    for (p, name, m) in entries {
        if rule.keep == Keep::Newest && version(&name).is_none() {
            continue; // not a version folder (copilot keeps a `tmp` beside them): not ours
        }
        let reason = if current.as_deref() == Some(name.as_str()) {
            Some("current")
        } else if rule.keep == Keep::Newest && name == aib_seatopen::COPILOT_PINNED {
            Some("pinned")
        } else if let Some(c) = &current {
            match older(
                (name.as_str(), modified_secs(&m)),
                (c.as_str(), current_mod),
            ) {
                Some(true) => None,
                Some(false) => Some("newer"),
                None => Some("keep_unknown"),
            }
        } else {
            None
        };
        let reason = reason.or_else(|| match modified_secs(&m) {
            Some(t) if now_secs.saturating_sub(t) >= RECENT_SECS => None,
            _ => Some("recent"),
        });
        let reason = reason.or_else(|| in_use(procs, &p).then_some("in_use"));
        match reason {
            Some(r) => skips.push(skip(Some(p), r)),
            None => cands.push(Cand {
                rule: rule.id,
                why: rule.why,
                bytes: size_of(&p),
                ident: ident(&m),
                path: p,
            }),
        }
    }
    (cands, skips)
}

/// Every rule, scanned.
pub fn scan_all(
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    now: SystemTime,
) -> (Vec<Cand>, Vec<Skip>) {
    let (mut c, mut s) = (Vec::new(), Vec::new());
    for r in rules {
        let (c1, s1) = scan_rule(r, roots, procs, now);
        c.extend(c1);
        s.extend(s1);
    }
    (c, s)
}

/// A scan kept in aibd: its id, when, and each candidate with the id the page sends back.
#[derive(Clone, Debug)]
pub struct Scan {
    pub id: String,
    pub at: u64,
    pub rows: Vec<(String, Cand)>,
}

static LAST: std::sync::Mutex<Option<Scan>> = std::sync::Mutex::new(None);

fn last() -> std::sync::MutexGuard<'static, Option<Scan>> {
    LAST.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The trash folder under the AIB home.
pub fn trash_dir(home: &Path) -> PathBuf {
    home.join("state").join("disk-clean").join("trash")
}

/// None of the trash folder and the two above it (`state/disk-clean/trash` under the AIB home)
/// is a link; one not made yet is fine (3e53b / f163c REVIEW-diskclean-337d57e9 N3): a link there
/// would move the listed entries, or empty, somewhere else.
fn no_link_above(trash: &Path) -> bool {
    trash.ancestors().take(3).all(|p| {
        !p.symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// The trash is a real folder reached through no link.
pub fn trash_is_real(trash: &Path) -> bool {
    no_link_above(trash) && trash.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// Makes the trash if it is not there, never through a link.
fn trash_ready(trash: &Path) -> bool {
    no_link_above(trash) && std::fs::create_dir_all(trash).is_ok() && trash_is_real(trash)
}

/// When a trash item was moved there, read from its name (`<unix>-<id>-<n>`); none = not an
/// item this module wrote.
fn item_at(name: &str) -> Option<u64> {
    name.split('-').next().and_then(|s| s.parse::<u64>().ok())
}

/// The trash's items by name, sorted: what emptying it now deletes, and what the owner's
/// fingerprint for emptying it binds (3e53b / f163c REVIEW-diskclean-337d57e9 N1).
pub fn trash_items(trash: &Path) -> Vec<String> {
    if !trash_is_real(trash) {
        return Vec::new();
    }
    let Ok(rd) = std::fs::read_dir(trash) else {
        return Vec::new();
    };
    let mut v: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| item_at(n).is_some())
        .collect();
    v.sort();
    v
}

/// The trash's items and their size: the same items [`trash_items`] lists and emptying deletes
/// (a file there that is no item, or a trash reached through a link, counts nothing; f163c
/// REVIEW-diskclean2-4b0b8a87 N1).
pub fn trash_count(trash: &Path) -> (u64, u64) {
    let items = trash_items(trash);
    let bytes = items.iter().map(|n| size_of(&trash.join(n))).sum();
    (items.len() as u64, bytes)
}

/// Deletes the trash items moved there `age` seconds or more before `now` (`0` = all). Only the
/// trash's own children are touched; the trash folder being a link deletes nothing. The items
/// and bytes deleted.
pub fn purge(trash: &Path, age: u64, now: SystemTime) -> (u64, u64) {
    purge_some(trash, age, now, None)
}

/// [`purge`] of only the items named in `only` (the ones the owner's window named; an item
/// moved in after it is kept).
pub fn purge_some(trash: &Path, age: u64, now: SystemTime, only: Option<&[String]>) -> (u64, u64) {
    let plan = purge_plan(trash, age, now, only);
    purge_run(trash, &plan)
}

/// 預覽試跑 (3e53b M2): the trash items [`purge_some`] deletes, with their size, read only; the
/// run deletes these and no other ([`purge_run`]).
pub fn purge_plan(
    trash: &Path,
    age: u64,
    now: SystemTime,
    only: Option<&[String]>,
) -> Vec<(String, u64)> {
    if !trash_is_real(trash) {
        return Vec::new();
    }
    let Ok(rd) = std::fs::read_dir(trash) else {
        return Vec::new();
    };
    let now = secs(now);
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(at) = item_at(&name) else {
            continue; // not an item this module wrote
        };
        if now.saturating_sub(at) < age {
            continue;
        }
        if only.is_some_and(|o| !o.contains(&name)) {
            continue; // not one the owner's window named
        }
        let p = trash.join(&name);
        if p.symlink_metadata().is_err() {
            continue;
        }
        out.push((name, size_of(&p)));
    }
    out.sort();
    out
}

/// Deletes the items of `plan` from `trash` (each a child of the trash, links removed, never
/// followed): how many went and their size.
pub fn purge_run(trash: &Path, plan: &[(String, u64)]) -> (u64, u64) {
    if !trash_is_real(trash) {
        return (0, 0);
    }
    let (mut n, mut bytes) = (0, 0);
    for (name, size) in plan {
        if item_at(name).is_none() || name.contains(['/', '\\']) {
            continue;
        }
        let p = trash.join(name);
        let Ok(m) = p.symlink_metadata() else {
            continue;
        };
        let gone = if m.is_dir() && !m.file_type().is_symlink() {
            std::fs::remove_dir_all(&p)
        } else {
            std::fs::remove_file(&p)
        };
        if gone.is_ok() {
            n += 1;
            bytes += size;
        }
    }
    (n, bytes)
}

/// What `clean_apply` asks: ids only (and the ticket). A path, or any other key, is refused.
pub fn asked_apply(body: &Value) -> Option<(Vec<String>, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket"))
    {
        return None;
    }
    let ids: Vec<String> = o
        .get("ids")?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_string))
        .collect::<Option<_>>()?;
    if ids.is_empty() || ids.len() > 500 {
        return None;
    }
    let ticket = match o.get("ticket") {
        None => None,
        Some(t) => Some(t.as_str()?.to_string()),
    };
    Some((ids, ticket))
}

/// One id's outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Moved {
        id: String,
        path: PathBuf,
        bytes: u64,
    },
    Skipped {
        id: String,
        reason: &'static str,
    },
}

fn same_volume(a: &Path, b: &Path) -> Option<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(a.symlink_metadata().ok()?.dev() == b.symlink_metadata().ok()?.dev())
    }
    #[cfg(not(unix))]
    {
        // Windows: a rename across volumes fails (ERROR_NOT_SAME_DEVICE) and is skipped
        let _ = (a, b);
        Some(true)
    }
}

/// What [`apply`] does with one id, decided before anything moves (預覽試跑, 3e53b M2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Planned {
    Move {
        /// The id's place among the ids asked (the trash item's name ends with it).
        n: usize,
        id: String,
        path: PathBuf,
        bytes: u64,
    },
    Skip {
        id: String,
        reason: &'static str,
    },
}

/// Moves each id of `scan` into `trash`, each checked again first ([`plan_apply`], then
/// [`run_apply`] on that very plan). `procs` and `roots` are read now by the caller, not taken
/// from the scan.
pub fn apply(
    scan: &Scan,
    ids: &[String],
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    trash: &Path,
    now: SystemTime,
) -> Vec<Done> {
    let plan = plan_apply(scan, ids, rules, roots, procs, now);
    run_apply(scan, &plan, trash, now)
}

/// The checks of [`apply`], read only: each id still in the table, still a candidate now, not a
/// link and the very entry scanned is a [`Planned::Move`]; anything else is skipped with why.
pub fn plan_apply(
    scan: &Scan,
    ids: &[String],
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    now: SystemTime,
) -> Vec<Planned> {
    let mut out = Vec::new();
    for (n, id) in ids.iter().enumerate() {
        let skipped = |reason| Planned::Skip {
            id: id.clone(),
            reason,
        };
        let Some((_, row)) = scan.rows.iter().find(|(i, _)| i == id) else {
            out.push(skipped("unknown_id"));
            continue;
        };
        // the rule is still in the table, and the entry is still one of its candidates now
        let Some(rule) = rules.iter().find(|r| r.id == row.rule) else {
            out.push(skipped("not_candidate"));
            continue;
        };
        let (cands, skips) = scan_rule(rule, roots, procs, now);
        if !cands.iter().any(|c| c.path == row.path) {
            let why = skips
                .iter()
                .find(|s| s.path.as_deref().is_none_or(|sp| row.path.starts_with(sp)))
                .map(|s| s.reason)
                .unwrap_or("not_candidate");
            out.push(skipped(why));
            continue;
        }
        // the last look before the move: not a link, and the very entry that was scanned (an
        // entry swapped for another under the same name is not moved)
        match row.path.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => {
                out.push(skipped("link"));
                continue;
            }
            Ok(m) if ident(&m) == row.ident => {}
            _ => {
                out.push(skipped("changed"));
                continue;
            }
        }
        out.push(Planned::Move {
            n,
            id: id.clone(),
            path: row.path.clone(),
            bytes: row.bytes,
        });
    }
    out
}

/// Moves what `plan` says moves, each entry looked at once more right before (not a link, the
/// entry scanned): the plan's moves and no other.
pub fn run_apply(scan: &Scan, plan: &[Planned], trash: &Path, now: SystemTime) -> Vec<Done> {
    let mut out = Vec::new();
    for p in plan {
        let (n, id) = match p {
            Planned::Skip { id, reason } => {
                out.push(Done::Skipped {
                    id: id.clone(),
                    reason,
                });
                continue;
            }
            Planned::Move { n, id, .. } => (*n, id),
        };
        let skipped = |reason| Done::Skipped {
            id: id.clone(),
            reason,
        };
        let Some((_, row)) = scan.rows.iter().find(|(i, _)| i == id) else {
            out.push(skipped("unknown_id"));
            continue;
        };
        // looked at once more right before the move (the plan's look may be a moment ago)
        let at_move = row.path.symlink_metadata();
        if at_move.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            out.push(skipped("link"));
            continue;
        }
        if at_move.ok().map(|m| ident(&m)).as_ref() != Some(&row.ident) {
            out.push(skipped("changed"));
            continue;
        }
        if !trash_ready(trash) {
            out.push(skipped("move_failed"));
            continue;
        }
        let item = trash.join(format!("{}-{}-{n}", secs(now), id));
        if std::fs::create_dir(&item).is_err() {
            out.push(skipped("move_failed"));
            continue;
        }
        let parent = row.path.parent().unwrap_or(&row.path);
        if same_volume(parent, &item) != Some(true) {
            let _ = std::fs::remove_dir(&item);
            out.push(skipped("other_volume"));
            continue;
        }
        let record =
            json!({"from": row.path, "rule": row.rule, "bytes": row.bytes, "at": secs(now)});
        let _ = std::fs::write(item.join("item.json"), format!("{record}\n"));
        match std::fs::rename(&row.path, item.join("moved")) {
            Ok(()) => out.push(Done::Moved {
                id: id.clone(),
                path: row.path.clone(),
                bytes: row.bytes,
            }),
            Err(e) => {
                let _ = std::fs::remove_file(item.join("item.json"));
                let _ = std::fs::remove_dir(&item);
                // EXDEV (18) on Unix, ERROR_NOT_SAME_DEVICE (17) on Windows: never copied
                let other = matches!(e.raw_os_error(), Some(18) if cfg!(unix))
                    || matches!(e.raw_os_error(), Some(17) if cfg!(windows));
                out.push(skipped(if other { "other_volume" } else { "move_failed" }));
            }
        }
    }
    out
}

// ---- the acts ----

fn refuse(status: StatusCode, code: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": code, "request_id": crate::guard::request_id() })),
    )
        .into_response()
}

fn home_now() -> Option<PathBuf> {
    crate::plugins_page::home_now()
}

fn trash_json(trash: &Path) -> Value {
    let (items, bytes) = trash_count(trash);
    json!({"items": items, "bytes": bytes, "purge_days": PURGE_SECS / 86_400})
}

/// `clean_scan`: the scan, kept in aibd, and the page's list.
pub fn scan_now(home: &Path, rules: &[Rule], roots: &Roots, procs: Option<&[Proc]>) -> Value {
    let now = SystemTime::now();
    let trash = trash_dir(home);
    purge(&trash, PURGE_SECS, now);
    let (cands, skips) = scan_all(rules, roots, procs, now);
    let mut rows = Vec::new();
    for c in cands {
        let Ok(id) = crate::sessions::new_id("c_") else {
            continue;
        };
        rows.push((id, c));
    }
    let scan_id = crate::sessions::new_id("cs_").unwrap_or_default();
    let page_rows: Vec<Value> = rows
        .iter()
        .map(|(id, c)| json!({"id": id, "rule": c.rule, "why": c.why, "path": c.path, "bytes": c.bytes}))
        .collect();
    let total: u64 = rows.iter().map(|(_, c)| c.bytes).sum();
    *last() = Some(Scan {
        id: scan_id.clone(),
        at: secs(now),
        rows,
    });
    json!({
        "state": "ok", "scan_id": scan_id, "scanned_at": secs(now),
        "rows": page_rows, "total_bytes": total,
        "skipped": skips.iter().map(|s| json!({"rule": s.rule, "path": s.path, "reason": s.reason})).collect::<Vec<_>>(),
        "trash": trash_json(&trash),
        "windows_rules_measured": false,
    })
}

fn plugin_on() -> Option<(PathBuf, bool)> {
    let h = home_now()?;
    let on = crate::plugins_page::builtin_on(&h, PLUGIN);
    Some((h, on))
}

pub async fn scan_act() -> Response {
    let got = tokio::task::spawn_blocking(|| {
        let (h, on) = plugin_on()?;
        if !on {
            return Some(Err(()));
        }
        let procs = procs_now();
        Some(Ok(scan_now(
            &h,
            &rules_here(),
            &Roots::here(),
            procs.as_deref(),
        )))
    })
    .await;
    match got {
        Ok(Some(Ok(v))) => Json(v).into_response(),
        Ok(Some(Err(()))) => refuse(StatusCode::CONFLICT, "plugin_off"),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

/// Bytes as megabytes with one decimal, for the window.
pub(crate) fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// The fingerprint window's ask for moving `ids` of `scan`: count, total, the first paths.
fn apply_ask(scan: &Scan, ids: &[String], by: String) -> crate::owner_ok::Ask {
    let rows: Vec<&Cand> = ids
        .iter()
        .filter_map(|i| scan.rows.iter().find(|(r, _)| r == i).map(|(_, c)| c))
        .collect();
    let total: u64 = rows.iter().map(|c| c.bytes).sum();
    let first: Vec<String> = rows
        .iter()
        .take(3)
        .map(|c| c.path.to_string_lossy().into_owned())
        .collect();
    let more = rows.len().saturating_sub(first.len());
    // the window shows the end of the object: the paths, then how many more
    let mut resource = first.join("、");
    if more > 0 {
        resource.push_str(&format!(" 另 {more} 條"));
    }
    let mut sorted = ids.to_vec();
    sorted.sort();
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_APPLY,
        resource,
        params: serde_json::to_vec(
            &json!({"scan": scan.id, "ids": sorted, "count": rows.len(), "bytes": total}),
        )
        .unwrap_or_default(),
        by,
    }
}

fn empty_ask(by: String, items: &[String]) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_EMPTY,
        resource: "立刻清空 AIB 垃圾桶(清理空間搬進去的東西,刪了就救不回來)".into(),
        params: serde_json::to_vec(&json!({"empty": true, "items": items})).unwrap_or_default(),
        by,
    }
}

/// The page's confirm card lines for moving `ids` (f163c REVIEW-plugins-ui L1; `[{k, v, up}]`, the
/// shape ws.js fpcOpen takes as aibd's, as c2f0b skills): how many, how much, the first three
/// paths, how many more, and when the space is really freed.
pub fn apply_shown(scan: &Scan, ids: &[String]) -> Value {
    let rows: Vec<&Cand> = ids
        .iter()
        .filter_map(|i| scan.rows.iter().find(|(r, _)| r == i).map(|(_, c)| c))
        .collect();
    let total: u64 = rows.iter().map(|c| c.bytes).sum();
    let mut out = vec![
        json!({"k": "條數", "v": format!("{} 條", rows.len())}),
        json!({"k": "合計", "v": mb(total), "up": true}),
    ];
    for c in rows.iter().take(3) {
        out.push(json!({"k": "路徑", "v": c.path.to_string_lossy()}));
    }
    let more = rows.len().saturating_sub(3);
    if more > 0 {
        out.push(json!({"k": "另", "v": format!("{more} 條")}));
    }
    out.push(json!({"k": "", "v": format!(
        "搬進 AIB 垃圾桶,{} 天後才真的空出來(之前可救回)",
        PURGE_SECS / 86_400
    )}));
    Value::Array(out)
}

/// The confirm card's lines for emptying the trash now: items, size, and that it cannot be undone.
pub fn empty_shown(items: u64, bytes: u64) -> Value {
    json!([
        {"k": "項數", "v": format!("{items} 項")},
        {"k": "大小", "v": mb(bytes), "up": true},
        {"k": "", "v": "立刻刪掉,刪了就救不回來"},
    ])
}

/// The owner's check asked, and the answer the page's card is drawn from: 202 with the ticket,
/// the check code (`sha8`), the window's top line (`words`) and `shown`; as every page ask does
/// when the check is not there.
fn asked_shown(ask: &crate::owner_ok::Ask, shown: Value) -> Response {
    match crate::owner_ok::ask(ask) {
        crate::owner_ok::Asked::Ticket(t) => {
            let sha = crate::owner_ok::params_sha256(&ask.params);
            let words = crate::owner_ok::plain_words(ask.operation, &ask.params)
                .unwrap_or_else(|| crate::owner_ok::action_words(ask.operation).to_string());
            (
                StatusCode::ACCEPTED,
                Json(
                    json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                    "sha8": sha.get(..8), "words": words, "shown": shown}),
                ),
            )
                .into_response()
        }
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
    }
}

/// `clean_apply`, for the built-in page `by`.
pub async fn apply_act(st: AppState, body: Value, by: String) -> Response {
    let Some((ids, ticket)) = asked_apply(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_clean_apply");
    };
    let Some((home, on)) = plugin_on() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    if !on {
        return refuse(StatusCode::CONFLICT, "plugin_off");
    }
    let scan = last().clone();
    let now = SystemTime::now();
    let Some(scan) = scan.filter(|s| secs(now).saturating_sub(s.at) < SCAN_SECS) else {
        return refuse(StatusCode::CONFLICT, "scan_expired");
    };
    let ask = apply_ask(&scan, &ids, by);
    // 預覽試跑 (3e53b M1 M2): the plan the run takes, nothing moved, no window
    if crate::dryrun::on() {
        let Some(ticket) = ticket else {
            return crate::dryrun::asked(&ask, apply_shown(&scan, &ids));
        };
        if !crate::owner_ok::dry_for(&ticket, &ask) {
            return crate::repos::not_approved();
        }
        let shown = apply_shown(&scan, &ids);
        let would = tokio::task::spawn_blocking(move || {
            let now = SystemTime::now();
            let procs = procs_now();
            let plan = plan_apply(
                &scan,
                &ids,
                &rules_here(),
                &Roots::here(),
                procs.as_deref(),
                now,
            );
            apply_would(&plan, &purge_plan(&trash_dir(&home), PURGE_SECS, now, None))
        })
        .await;
        let Ok(would) = would else {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, "clean_failed");
        };
        let sha = crate::owner_ok::params_sha256(&ask.params);
        return crate::dryrun::would(OP_APPLY, &sha, shown, would);
    }
    let Some(ticket) = ticket else {
        return asked_shown(&ask, apply_shown(&scan, &ids));
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let done = tokio::task::spawn_blocking(move || {
        let trash = trash_dir(&home);
        let procs = procs_now();
        let done = apply(
            &scan,
            &ids,
            &rules_here(),
            &Roots::here(),
            procs.as_deref(),
            &trash,
            SystemTime::now(),
        );
        purge(&trash, PURGE_SECS, SystemTime::now());
        (done, trash_json(&trash))
    })
    .await;
    let Ok((done, trash)) = done else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "clean_failed");
    };
    let mut moved = Vec::new();
    let mut skipped = Vec::new();
    let mut bytes = 0u64;
    for d in &done {
        match d {
            Done::Moved { id, path, bytes: b } => {
                bytes += b;
                moved.push(json!({"id": id, "path": path, "bytes": b}));
            }
            Done::Skipped { id, reason } => skipped.push(json!({"id": id, "reason": reason})),
        }
    }
    crate::seats::side_event(
        &st,
        "disk_clean",
        "clean.applied",
        json!({"moved": moved.len(), "bytes": bytes}),
    )
    .await;
    Json(json!({"state": "ok", "moved": moved, "skipped": skipped, "moved_bytes": bytes, "trash": trash}))
        .into_response()
}

/// 預覽試跑: what [`run_apply`] would move and skip, and what the purge after it would delete.
pub fn apply_would(plan: &[Planned], purge: &[(String, u64)]) -> Value {
    let mut moves = Vec::new();
    let mut skips = Vec::new();
    for p in plan {
        match p {
            Planned::Move {
                id, path, bytes, ..
            } => moves.push(json!({"id": id, "path": path, "bytes": bytes})),
            Planned::Skip { id, reason } => skips.push(json!({"id": id, "reason": reason})),
        }
    }
    json!({"move": moves, "skip": skips, "purge": empty_would(purge)["delete"]})
}

/// 預覽試跑: the trash items the run would delete.
pub fn empty_would(plan: &[(String, u64)]) -> Value {
    let items: Vec<Value> = plan
        .iter()
        .map(|(n, b)| json!({"item": n, "bytes": b}))
        .collect();
    json!({"delete": items})
}

/// What `clean_empty` asks: nothing but the ticket.
pub fn asked_empty(body: &Value) -> Option<Option<String>> {
    let o = body.as_object()?;
    if o.keys().any(|k| !matches!(k.as_str(), "type" | "ticket")) {
        return None;
    }
    match o.get("ticket") {
        None => Some(None),
        Some(t) => Some(Some(t.as_str()?.to_string())),
    }
}

/// What a ticket for emptying answers (f163c REVIEW-diskclean2-4b0b8a87 N2): a yes for the
/// items there now acts; a yes still open for this page but for another list (the trash changed
/// since the window) is `trash_changed`, the page asks again; anything else is not approved.
fn empty_answer(this_list: bool, approved_some: impl FnOnce() -> bool) -> Result<(), &'static str> {
    if this_list {
        return Ok(());
    }
    if approved_some() {
        Err("trash_changed")
    } else {
        Err("not_approved")
    }
}

/// `clean_empty`, for the built-in page `by`.
pub async fn empty_act(st: AppState, body: Value, by: String) -> Response {
    let Some(ticket) = asked_empty(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_clean_empty");
    };
    let Some((home, on)) = plugin_on() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    if !on {
        return refuse(StatusCode::CONFLICT, "plugin_off");
    }
    // the window names the items there now; the yes empties those and no other (N1)
    let trash = trash_dir(&home);
    let listed = {
        let trash = trash.clone();
        tokio::task::spawn_blocking(move || trash_items(&trash))
            .await
            .unwrap_or_default()
    };
    let ask = empty_ask(by, &listed);
    let dry = crate::dryrun::on();
    let Some(ticket) = ticket else {
        let names = listed.clone();
        let bytes = tokio::task::spawn_blocking(move || {
            names.iter().map(|n| size_of(&trash.join(n))).sum::<u64>()
        })
        .await
        .unwrap_or(0);
        let shown = empty_shown(listed.len() as u64, bytes);
        if dry {
            return crate::dryrun::asked(&ask, shown);
        }
        return asked_shown(&ask, shown);
    };
    // 預覽試跑 (3e53b M1 M2): the items the run deletes, nothing deleted
    if dry {
        // the same reason as the real run's: another list is trash_changed (3e53b N3)
        let dry_this_list = crate::owner_ok::dry_for(&ticket, &ask);
        if let Err(why) = empty_answer(dry_this_list, || crate::owner_ok::dry_held(&ticket, &ask)) {
            return if why == "trash_changed" {
                refuse(StatusCode::CONFLICT, why)
            } else {
                crate::repos::not_approved()
            };
        }
        let plan = tokio::task::spawn_blocking(move || {
            purge_plan(&trash, 0, SystemTime::now(), Some(&listed))
        })
        .await
        .unwrap_or_default();
        let bytes: u64 = plan.iter().map(|(_, b)| b).sum();
        let shown = empty_shown(plan.len() as u64, bytes);
        let sha = crate::owner_ok::params_sha256(&ask.params);
        return crate::dryrun::would(OP_EMPTY, &sha, shown, empty_would(&plan));
    }
    let this_list = crate::owner_ok::approved_for(&ticket, &ask);
    match empty_answer(this_list, || {
        matches!(
            crate::owner_ok::state(&ticket, &ask.by),
            crate::owner_ok::State::Approved { .. }
        )
    }) {
        Ok(()) => {}
        Err("trash_changed") => return refuse(StatusCode::CONFLICT, "trash_changed"),
        Err(_) => return crate::repos::not_approved(),
    }
    let got = tokio::task::spawn_blocking(move || {
        // purge_some is purge_plan then purge_run: the very list a dry run shows
        purge_some(&trash, 0, SystemTime::now(), Some(&listed))
    })
    .await;
    let Ok((items, bytes)) = got else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "clean_failed");
    };
    crate::seats::side_event(
        &st,
        "disk_clean",
        "clean.emptied",
        json!({"items": items, "bytes": bytes}),
    )
    .await;
    Json(json!({"state": "ok", "freed_bytes": bytes, "items": items})).into_response()
}

#[doc(hidden)]
pub fn test_after(secs_from_now: u64) -> SystemTime {
    SystemTime::now() + Duration::from_secs(secs_from_now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later() -> SystemTime {
        // two hours on: nothing made by the test is "recent"
        test_after(2 * RECENT_SECS)
    }

    fn mkdir(p: &Path) {
        std::fs::create_dir_all(p).expect("dir");
    }

    fn put(p: &Path, bytes: usize) {
        mkdir(p.parent().expect("parent"));
        std::fs::write(p, vec![b'x'; bytes]).expect("file");
    }

    fn roots(home: &Path) -> Roots {
        Roots {
            home: Some(home.to_path_buf()),
            local_app_data: Some(home.join("lad")),
        }
    }

    fn rule(id: &str) -> Rule {
        *RULES
            .iter()
            .find(|r| r.id == id && r.os == Os::Mac)
            .expect("rule")
    }

    #[cfg(unix)]
    fn versions(home: &Path) -> PathBuf {
        home.join(".local/share/claude/versions")
    }

    /// claude versions 2.0.1, 2.0.9 (current, the link), 2.1.0 (newer).
    #[cfg(unix)]
    fn claude_home() -> tempfile::TempDir {
        let t = tempfile::tempdir().expect("tmp");
        for v in ["2.0.1", "2.0.9", "2.1.0"] {
            put(&versions(t.path()).join(v), 1000);
        }
        mkdir(&t.path().join(".local/bin"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            versions(t.path()).join("2.0.9"),
            t.path().join(".local/bin/claude"),
        )
        .expect("link");
        t
    }

    fn reasons(s: &[Skip]) -> Vec<(String, &'static str)> {
        s.iter()
            .map(|s| {
                (
                    s.path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    s.reason,
                )
            })
            .collect()
    }

    /// 3e53b PRE-READ C3: the table has no login, token, credential, key, setting, memory or
    /// conversation; each rule is plain parts under its root.
    #[test]
    fn every_rule_stays_away_from_logins_and_settings() {
        const NEVER: [&str; 16] = [
            "auth",
            "token",
            "credential",
            "key",
            "cookie",
            "session",
            "storage",
            "indexeddb",
            "config",
            "settings",
            "memory",
            "projects",
            "conversation",
            "brain",
            "globalstorage",
            ".claude.json",
        ];
        for r in RULES {
            let mut all: Vec<&str> = r.parent.to_vec();
            if let Keep::Link(l) = r.keep {
                all.extend(l);
            }
            for part in all {
                let low = part.to_ascii_lowercase();
                assert!(
                    !NEVER.iter().any(|n| low.contains(n)),
                    "reason: rule_reaches_a_login_or_setting {} {part}",
                    r.id
                );
                assert!(
                    !part.is_empty()
                        && part != "."
                        && part != ".."
                        && !part.contains(['/', '\\', ':', '*', '?']),
                    "reason: rule_part_not_plain {} {part}",
                    r.id
                );
            }
            assert!(
                matches!(
                    r.why,
                    "old_version" | "download_cache" | "app_cache" | "log"
                ),
                "{}",
                r.id
            );
        }
        // Windows rules are asked of the OS's Known Folders, never the home folder's environment
        assert!(RULES
            .iter()
            .filter(|r| r.os == Os::Windows)
            .all(|r| r.root == Root::LocalAppData));
        // each id once per system
        for r in RULES {
            assert_eq!(
                RULES
                    .iter()
                    .filter(|x| x.id == r.id && x.os == r.os)
                    .count(),
                1,
                "{}",
                r.id
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_versions_older_than_the_current_one_are_listed() {
        let t = claude_home();
        let (c, s) = scan_rule(&rule("claude-old"), &roots(t.path()), Some(&[]), later());
        let names: Vec<_> = c
            .iter()
            .map(|c| c.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["2.0.1"], "reason: current_or_newer_listed");
        assert_eq!(c[0].bytes, 1000);
        let mut r = reasons(&s);
        r.sort();
        assert_eq!(
            r,
            [
                ("2.0.9".to_string(), "current"),
                ("2.1.0".to_string(), "newer")
            ]
        );
        // changed in the last hour: may be downloading, left alone
        let (c, s) = scan_rule(
            &rule("claude-old"),
            &roots(t.path()),
            Some(&[]),
            SystemTime::now(),
        );
        assert!(c.is_empty());
        assert!(reasons(&s).contains(&("2.0.1".into(), "recent")));
    }

    #[cfg(unix)]
    #[test]
    fn a_current_version_that_cannot_be_told_keeps_everything() {
        let t = claude_home();
        // the link leads nowhere in the folder
        std::fs::remove_file(t.path().join(".local/bin/claude")).expect("rm");
        std::os::unix::fs::symlink("/elsewhere/9.9.9", t.path().join(".local/bin/claude"))
            .expect("link");
        let (c, s) = scan_rule(&rule("claude-old"), &roots(t.path()), Some(&[]), later());
        assert!(c.is_empty(), "reason: keep_unknown_listed {c:?}");
        assert_eq!(s[0].reason, "keep_unknown");
        // no link at all (a plain file)
        std::fs::remove_file(t.path().join(".local/bin/claude")).expect("rm");
        put(&t.path().join(".local/bin/claude"), 1);
        let (c, _) = scan_rule(&rule("claude-old"), &roots(t.path()), Some(&[]), later());
        assert!(c.is_empty());
    }

    #[test]
    fn copilot_keeps_the_newest_and_the_pinned_version() {
        let t = tempfile::tempdir().expect("tmp");
        let pkg = t.path().join("Library/Caches/copilot/pkg/darwin-arm64");
        // 1.0.98 sorts last as text; 1.0.117 is the newest as numbers
        for v in ["1.0.97", "1.0.98", aib_seatopen::COPILOT_PINNED, "1.0.117"] {
            put(&pkg.join(v).join("index.js"), 10);
        }
        mkdir(&pkg.join("tmp"));
        let (c, s) = scan_rule(&rule("copilot-old"), &roots(t.path()), Some(&[]), later());
        let mut names: Vec<_> = c
            .iter()
            .map(|c| c.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["1.0.97", "1.0.98"]);
        let mut r = reasons(&s);
        r.sort();
        assert_eq!(
            r,
            [
                ("1.0.116".to_string(), "pinned"),
                ("1.0.117".to_string(), "current")
            ]
        );
        assert_eq!(version("1.0.98"), Some(vec![1, 0, 98]));
        assert_eq!(version("tmp"), None);
        assert_eq!(version("1"), None);
        assert_eq!(version("1..2"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_never_listed_and_a_linked_folder_lists_nothing() {
        let t = claude_home();
        let outside = tempfile::tempdir().expect("tmp");
        put(&outside.path().join("precious"), 5);
        // C2: an entry that is a link to a folder outside
        std::os::unix::fs::symlink(outside.path(), versions(t.path()).join("1.0.0")).expect("link");
        let (c, s) = scan_rule(&rule("claude-old"), &roots(t.path()), Some(&[]), later());
        assert!(
            c.iter().all(|c| c.path.file_name().unwrap() != "1.0.0"),
            "reason: link_listed"
        );
        assert!(reasons(&s).contains(&("1.0.0".into(), "link")));
        // a folder on the way that is a link: the rule lists nothing
        let t2 = tempfile::tempdir().expect("tmp");
        mkdir(&outside.path().join("_cacache"));
        put(&outside.path().join("_cacache/x"), 3);
        std::os::unix::fs::symlink(outside.path(), t2.path().join(".npm")).expect("link");
        let (c, s) = scan_rule(&rule("npm-cache"), &roots(t2.path()), Some(&[]), later());
        assert!(c.is_empty(), "reason: linked_folder_listed");
        assert_eq!(s[0].reason, "link");
    }

    #[test]
    fn what_a_running_program_uses_is_left_alone() {
        let t = tempfile::tempdir().expect("tmp");
        put(&t.path().join(".npm/_npx/abc/node_modules/x.js"), 7);
        let r = rule("npx-cache");
        let (c, _) = scan_rule(&r, &roots(t.path()), Some(&[]), later());
        assert_eq!(c.len(), 1);
        // a process runs from inside it
        let p = Proc {
            name: "node".into(),
            paths: vec![t.path().join(".npm/_npx/abc/node_modules/x.js")],
        };
        let (c, s) = scan_rule(
            &r,
            &roots(t.path()),
            Some(std::slice::from_ref(&p)),
            later(),
        );
        assert!(c.is_empty(), "reason: in_use_listed");
        assert_eq!(s[0].reason, "in_use");
        // npm itself runs: the cache is not moved under it
        let npm = Proc {
            name: "node".into(),
            paths: vec![PathBuf::from("/opt/x/lib/node_modules/npm/bin/npm-cli.js")],
        };
        let (c, s) = scan_rule(
            &r,
            &roots(t.path()),
            Some(std::slice::from_ref(&npm)),
            later(),
        );
        assert!(c.is_empty());
        assert_eq!(s[0].reason, "app_running");
        // the processes cannot be read: nothing
        let (c, s) = scan_rule(&r, &roots(t.path()), None, later());
        assert!(c.is_empty(), "reason: procs_unread_listed");
        assert_eq!(s[0].reason, "procs_unreadable");
    }

    #[cfg(unix)]
    fn scan_of(home: &Path, rules: &[Rule]) -> Scan {
        let (c, _) = scan_all(rules, &roots(home), Some(&[]), later());
        Scan {
            id: "cs_t".into(),
            at: secs(later()),
            rows: c
                .into_iter()
                .enumerate()
                .map(|(i, c)| (format!("c_{i}"), c))
                .collect(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn apply_moves_the_listed_ids_into_the_trash_and_nothing_else() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        assert_eq!(scan.rows.len(), 1);
        let trash = t.path().join("aib/trash");
        let done = apply(
            &scan,
            &["c_0".into(), "c_nope".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert!(
            matches!(&done[0], Done::Moved { bytes: 1000, .. }),
            "{done:?}"
        );
        assert_eq!(
            done[1],
            Done::Skipped {
                id: "c_nope".into(),
                reason: "unknown_id"
            }
        );
        assert!(!versions(t.path()).join("2.0.1").exists());
        assert!(versions(t.path()).join("2.0.9").exists());
        assert!(versions(t.path()).join("2.1.0").exists());
        let items: Vec<_> = std::fs::read_dir(&trash).unwrap().flatten().collect();
        assert_eq!(items.len(), 1);
        assert!(items[0].path().join("moved").is_file());
        let rec: Value = serde_json::from_str(
            &std::fs::read_to_string(items[0].path().join("item.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(rec["from"], json!(versions(t.path()).join("2.0.1")));
        assert_eq!(
            trash_count(&trash),
            (
                1,
                1000 + std::fs::metadata(items[0].path().join("item.json"))
                    .unwrap()
                    .len()
            )
        );
        // the same id again: no longer a candidate
        let again = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert!(matches!(again[0], Done::Skipped { .. }), "{again:?}");
    }

    #[cfg(unix)]
    #[test]
    fn an_entry_replaced_after_the_scan_is_not_moved() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        // C4: the scanned folder is swapped for another under the same name
        let p = versions(t.path()).join("2.0.1");
        // the old one is kept elsewhere, so its inode cannot be handed to the new one
        std::fs::rename(&p, t.path().join("kept-old")).unwrap();
        put(&p, 1000);
        let trash = t.path().join("aib/trash");
        let done = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert_eq!(
            done[0],
            Done::Skipped {
                id: "c_0".into(),
                reason: "changed"
            },
            "reason: replaced_entry_moved"
        );
        assert!(p.exists());
        // started running between scan and apply: left alone
        let scan = scan_of(t.path(), &rules);
        let user = Proc {
            name: "claude".into(),
            paths: vec![p.clone()],
        };
        let done = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(std::slice::from_ref(&user)),
            &trash,
            later(),
        );
        assert_eq!(
            done[0],
            Done::Skipped {
                id: "c_0".into(),
                reason: "in_use"
            }
        );
        // a rule taken out of the table is not applied from an older scan
        let done = apply(
            &scan,
            &["c_0".into()],
            &[],
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert_eq!(
            done[0],
            Done::Skipped {
                id: "c_0".into(),
                reason: "not_candidate"
            }
        );
        assert!(p.exists());
    }

    /// 3e53b M1 / C1: the page sends ids; a path, or anything else, is refused.
    #[test]
    fn clean_apply_takes_ids_only() {
        assert_eq!(
            asked_apply(&json!({"type": APPLY, "ids": ["c_1"]})),
            Some((vec!["c_1".to_string()], None))
        );
        assert_eq!(
            asked_apply(&json!({"type": APPLY, "ids": ["c_1"], "ticket": "ot_x"})),
            Some((vec!["c_1".to_string()], Some("ot_x".to_string())))
        );
        for bad in [
            json!({"type": APPLY, "ids": ["c_1"], "paths": ["/etc"]}),
            json!({"type": APPLY, "paths": ["/etc"]}),
            json!({"type": APPLY, "ids": []}),
            json!({"type": APPLY, "ids": [1]}),
            json!({"type": APPLY, "ids": "c_1"}),
            json!({"type": APPLY, "ids": ["c_1"], "ticket": 1}),
            json!([]),
        ] {
            assert_eq!(asked_apply(&bad), None, "reason: path_or_other_taken {bad}");
        }
        assert_eq!(asked_empty(&json!({"type": EMPTY})), Some(None));
        assert_eq!(asked_empty(&json!({"type": EMPTY, "path": "/"})), None);
    }

    #[test]
    fn the_trash_keeps_an_item_seven_days_and_empties_on_ask() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("trash");
        let now = SystemTime::now();
        let old = secs(now) - PURGE_SECS - 1;
        put(&trash.join(format!("{old}-c_a-0/moved/f")), 4);
        put(&trash.join(format!("{}-c_b-0/moved/f", secs(now))), 6);
        // not an item of this module: left alone even when emptying
        put(&trash.join("README"), 1);
        assert_eq!(purge(&trash, PURGE_SECS, now), (1, 4), "reason: purge_age");
        assert!(
            trash.join(format!("{}-c_b-0", secs(now))).exists(),
            "reason: fresh_item_purged"
        );
        assert_eq!(purge(&trash, 0, now), (1, 6));
        assert!(trash.join("README").exists());
        // a trash that is a link deletes nothing
        #[cfg(unix)]
        {
            let elsewhere = tempfile::tempdir().expect("tmp");
            put(&elsewhere.path().join(format!("{old}-c_c-0/f")), 2);
            let linked = t.path().join("linked-trash");
            std::os::unix::fs::symlink(elsewhere.path(), &linked).expect("link");
            assert_eq!(
                purge(&linked, 0, now),
                (0, 0),
                "reason: linked_trash_emptied"
            );
            assert!(elsewhere.path().join(format!("{old}-c_c-0/f")).exists());
        }
    }

    #[test]
    fn emptying_deletes_only_the_items_the_window_named() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("state/disk-clean/trash");
        let now = SystemTime::now();
        let a = format!("{}-c_a-0", secs(now));
        put(&trash.join(&a).join("moved/f"), 4);
        put(&trash.join("README"), 1);
        let named = trash_items(&trash);
        assert_eq!(named, vec![a.clone()], "reason: items_listed");
        // moved in after the window was shown
        let b = format!("{}-c_b-1", secs(now));
        put(&trash.join(&b).join("moved/f"), 6);
        // the yes for [a] is not a yes for [a, b]
        assert_ne!(
            empty_ask("page:x".into(), &named).params,
            empty_ask("page:x".into(), &trash_items(&trash)).params,
            "reason: ask_not_bound_to_items"
        );
        assert_eq!(purge_some(&trash, 0, now, Some(&named)), (1, 4));
        assert!(!trash.join(&a).exists());
        assert!(
            trash.join(&b).join("moved/f").exists(),
            "reason: item_moved_in_after_the_window_deleted"
        );
        assert!(trash.join("README").exists());
    }

    #[test]
    fn a_yes_for_another_list_asks_again() {
        assert_eq!(empty_answer(true, || unreachable!()), Ok(()));
        assert_eq!(
            empty_answer(false, || true),
            Err("trash_changed"),
            "reason: changed_list_not_asked_again"
        );
        assert_eq!(empty_answer(false, || false), Err("not_approved"));
        // clean_empty answers it 409 trash_changed, and nothing is emptied before the answer
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src
            .find("pub async fn empty_act(")
            .expect("reason: act_moved");
        let act = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let answered = act
            .find(
                "Err(\"trash_changed\") => return refuse(StatusCode::CONFLICT, \"trash_changed\"),",
            )
            .expect("reason: trash_changed_not_409");
        assert!(answered < act.find("purge_some(").expect("purge"));
        // the count the scan and apply show is the items the window lists
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("trash");
        put(&trash.join("1-c_a-0/moved/f"), 4);
        put(&trash.join("README"), 1);
        assert_eq!(trash_count(&trash), (1, 4), "reason: non_item_counted");
    }

    #[cfg(unix)]
    #[test]
    fn a_trash_reached_through_a_link_is_never_written() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        assert_eq!(scan.rows.len(), 1);
        // AIB home's state/disk-clean is a link to a folder elsewhere
        let elsewhere = tempfile::tempdir().expect("tmp");
        mkdir(&t.path().join("aib/state"));
        std::os::unix::fs::symlink(elsewhere.path(), t.path().join("aib/state/disk-clean"))
            .expect("link");
        let trash = t.path().join("aib/state/disk-clean/trash");
        let done = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert_eq!(
            done,
            vec![Done::Skipped {
                id: "c_0".into(),
                reason: "move_failed"
            }],
            "reason: moved_through_a_link"
        );
        assert!(versions(t.path()).join("2.0.1").exists());
        assert_eq!(
            std::fs::read_dir(elsewhere.path()).unwrap().count(),
            0,
            "reason: wrote_through_a_link"
        );
        assert!(!trash_is_real(&trash));
        assert_eq!(trash_items(&trash), Vec::<String>::new());
        // the same folders, no link: it moves
        std::fs::remove_file(t.path().join("aib/state/disk-clean")).expect("unlink");
        let done = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        assert!(matches!(&done[0], Done::Moved { .. }), "{done:?}");
        assert!(trash_is_real(&trash));
    }

    #[test]
    fn the_fingerprint_window_names_count_size_and_the_first_paths() {
        let mk = |n: u64| Cand {
            rule: "claude-old",
            why: "old_version",
            path: PathBuf::from(format!("/h/v/{n}")),
            bytes: 1_048_576,
            ident: Ident {
                a: n,
                b: n,
                dir: true,
            },
        };
        let scan = Scan {
            id: "cs_1".into(),
            at: 0,
            rows: (0..5).map(|n| (format!("c_{n}"), mk(n))).collect(),
        };
        let ids: Vec<String> = (0..5).map(|n| format!("c_{n}")).collect();
        let a = apply_ask(&scan, &ids, "page:x".into());
        assert_eq!(a.operation, OP_APPLY);
        assert_eq!(
            crate::owner_ok::plain_words(OP_APPLY, &a.params).as_deref(),
            Some("清理空間:5 條、共 5.0 MB 搬進垃圾桶(7 天後才真的刪)")
        );
        assert!(a.resource.contains("/h/v/0") && !a.resource.contains("/h/v/3"));
        assert!(a.resource.contains("另 2 條"));
        // the same ids in another order are the same ask (the ticket binds the set)
        let mut rev = ids.clone();
        rev.reverse();
        assert_eq!(apply_ask(&scan, &rev, "page:x".into()).params, a.params);
        assert!(crate::owner_ok::WIRED.contains(&OP_APPLY));
        assert!(crate::owner_ok::WIRED.contains(&OP_EMPTY));
        // f163c REVIEW-plugins-ui L1: the page's card has the same facts as the window
        let s = apply_shown(&scan, &ids);
        // the page takes aibd's lines only as [{k, v, up}] (ws.js fpcOpen, f163c 23:05)
        let lines: Vec<(String, String)> = s
            .as_array()
            .expect("reason: shown_not_an_array")
            .iter()
            .map(|l| {
                (
                    l["k"].as_str().unwrap().to_string(),
                    l["v"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(lines[0], ("條數".to_string(), "5 條".to_string()));
        assert_eq!(lines[1], ("合計".to_string(), "5.0 MB".to_string()));
        assert_eq!(s[1]["up"], true);
        assert_eq!(lines[2].1, "/h/v/0");
        assert_eq!(lines[4].1, "/h/v/2");
        assert_eq!(lines[5], ("另".to_string(), "2 條".to_string()));
        assert!(lines[6].1.contains("7 天後"), "{lines:?}");
        // an id that is not of the scan is not counted
        assert_eq!(apply_shown(&scan, &["c_x".to_string()])[0]["v"], "0 條");
        let e = empty_shown(3, 2 * 1_048_576);
        assert_eq!(e[1]["v"], "2.0 MB");
        assert!(e[2]["v"].as_str().unwrap().contains("救不回來"));
    }

    /// 預覽試跑 DR1 DR8 (3e53b M2): the plan moves nothing, and the run moves what the plan said
    /// and nothing else (the would a dry act answers is the run's own list).
    #[cfg(unix)]
    #[test]
    fn the_plan_writes_nothing_and_the_run_moves_what_it_said() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        let trash = t.path().join("aib/trash");
        let now = SystemTime::now();
        let old = secs(now) - PURGE_SECS - 1;
        put(&trash.join(format!("{old}-c_z-0/moved/f")), 5);
        let ids: Vec<String> = vec!["c_0".into(), "c_nope".into()];
        let plan = plan_apply(&scan, &ids, &rules, &roots(t.path()), Some(&[]), later());
        let purge_list = purge_plan(&trash, PURGE_SECS, now, None);
        let would = apply_would(&plan, &purge_list);
        assert!(
            versions(t.path()).join("2.0.1").exists(),
            "reason: plan_moved_an_entry"
        );
        assert!(
            trash.join(format!("{old}-c_z-0")).exists(),
            "reason: plan_purged"
        );
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 1);
        assert_eq!(would["move"].as_array().map(Vec::len), Some(1));
        assert_eq!(would["skip"][0]["reason"], "unknown_id");
        assert_eq!(would["purge"][0]["bytes"], 5);
        // the run on the same world: what the plan said, and the same purge
        let done = run_apply(&scan, &plan, &trash, later());
        let moved: Vec<&str> = done
            .iter()
            .filter_map(|d| match d {
                Done::Moved { id, .. } => Some(id.as_str()),
                Done::Skipped { .. } => None,
            })
            .collect();
        let planned: Vec<&str> = would["move"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["id"].as_str())
            .collect();
        assert_eq!(moved, planned, "reason: run_is_not_the_plan");
        assert!(!versions(t.path()).join("2.0.1").exists());
        assert_eq!(purge_run(&trash, &purge_list), (1, 5));
    }

    /// 預覽試跑 DR8: emptying deletes the plan's items, an item named nowhere else stays.
    /// 3e53b REVIEW-dryrun N3: dry, a ticket for another list answers trash_changed as the
    /// real run does, not not_approved.
    #[test]
    fn a_dry_empty_answers_the_real_reason() {
        let src = include_str!("disk_clean.rs");
        let body = &src[src.find("pub async fn empty_act(").expect("empty_act")..];
        let dry = body
            .find("    if dry {\n        // the same reason")
            .expect("dry branch");
        let real = body
            .find("let this_list = crate::owner_ok::approved_for(")
            .expect("real");
        assert!(
            body[dry..real].contains("empty_answer(dry_this_list, || crate::owner_ok::dry_held("),
            "reason: dry_empty_not_the_real_reason"
        );
    }

    #[test]
    fn emptying_runs_the_plan_it_showed() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("state/disk-clean/trash");
        let now = SystemTime::now();
        let a = format!("{}-c_a-0", secs(now));
        put(&trash.join(&a).join("moved/f"), 4);
        let named = trash_items(&trash);
        let plan = purge_plan(&trash, 0, now, Some(&named));
        assert!(trash.join(&a).exists(), "reason: plan_deleted");
        assert_eq!(empty_would(&plan)["delete"][0]["item"], json!(a));
        let b = format!("{}-c_b-1", secs(now));
        put(&trash.join(&b).join("moved/f"), 6);
        assert_eq!(purge_run(&trash, &plan), (1, 4));
        assert!(trash.join(&b).exists(), "reason: run_beyond_the_plan");
        // a name that is not a trash item of this module is never deleted by a plan
        put(&t.path().join("state/keep"), 1);
        assert_eq!(purge_run(&trash, &[("../../keep".into(), 1)]), (0, 0));
        assert!(t.path().join("state/keep").exists());
    }
}
