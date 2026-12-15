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
//! - `{"type":"clean_empty","ticket"?}`: the owner's fingerprint, then the trash is emptied now;
//!   a trash with no item is 200 `{done, nothing, reason: "trash_empty"}` (no card, no fingerprint).
//! - `clean_apply` naming no row of the scan is 200 `{done, nothing, reason: "nothing_to_clean"}`.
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
/// The clean log, for the page (DESIGN-cleanlog-6770f-1128 r1).
pub const LOG: &str = "clean_log";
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
    /// AIB's own program folder: `~/.ez2-aib/bin` (macOS), `%LOCALAPPDATA%\AIB` (Windows).
    AibBin,
    /// aibd's data folder (the OS default: `~/Library/Application Support/app.Ez2.AIB`,
    /// `%LOCALAPPDATA%\Ez2\AIB\data`).
    AibData,
    /// `FOLDERID_Profile` (Windows): where build caches are looked for.
    Profile,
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
    /// AIB's own release leftovers ([`Rel`]): what is kept is told by the running processes,
    /// the service entry, signatures and names, never by one file a program can write
    /// (DESIGN-diskclean-release-leftovers-ebab8-1128 r1, 3e53b PRE-READ M1–M3 / L1–L2).
    Release(Rel),
    /// Build caches cargo made, looked for under the root ([`crate::disk_clean_dev`]): each one
    /// is an entry, told by its marks and shape, never by its name (3e53b PRE-READ-dev-big M1).
    Build,
}

/// Which leftovers of AIB's own releases a [`Keep::Release`] rule lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rel {
    /// `aibd.bak-*` / `aibd.prev-*` (`aibd.exe.…` on Windows): hand-kept older builds. Never
    /// the updater's own `aibd.prev`; the newest one that can roll back is kept (M2).
    Backup,
    /// `aibd.*-staged`: a build put beside before a swap; never while an update runs (L2).
    Staged,
    /// `<prefix>*` folders of aibd's data (`install-backup-*`, `web.off-*`): the newest by the
    /// time in the name and the newest by the time changed are both kept (L1).
    NewestTwo(&'static str),
    /// `previews/<id>`: a preview that is no longer on the list (or retired) and that no
    /// process runs in (M3).
    PreviewEnded,
    /// `previews/<id>/ctlweb-*.log` older than a day.
    PreviewLog,
    /// `~/wt.noindex/*.bundle`: a branch handed over as a file, past [`DELIVERED_SECS`] (9ad07
    /// 12-15 q_18332456: the branch stays in git; the file is its copy).
    Bundle,
    /// `~/wt.noindex/r40-builds/aibd-*` (never `*.sha256`): a build handed over for a version,
    /// past [`DELIVERED_SECS`]; never one that is, by its content, the running aibd, a listed
    /// preview's, the service's or the installed one ([`builds_in_use`]), nor the newest two
    /// `aibd-before-*` (what a swap goes back to).
    Delivered,
}

/// How old a delivered bundle or build is before it is listed: seven days.
pub const DELIVERED_SECS: u64 = 7 * 86_400;

/// Why a delivered bundle or build may go (the page's 「舊的交件包」).
pub const OLD_BUNDLE: &str = "old_bundle";

/// The folder delivered bundles and builds are kept in, under the home folder (macOS: Spotlight
/// skips `.noindex`).
pub const DELIVERED_DIR: &str = "wt.noindex";

/// The folder of delivered builds in it.
pub const DELIVERED_BUILDS: &str = "r40-builds";

/// A delivered build's backup taken before a swap: the newest two are kept.
pub const BEFORE_PREFIX: &str = "aibd-before-";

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
    // AIB's own release leftovers (DESIGN-diskclean-release-leftovers-ebab8-1128 r1)
    r(
        "aib-old-build",
        Os::Mac,
        Root::AibBin,
        &[],
        Keep::Release(Rel::Backup),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-staged",
        Os::Mac,
        Root::AibBin,
        &[],
        Keep::Release(Rel::Staged),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-install-backup",
        Os::Mac,
        Root::AibData,
        &[],
        Keep::Release(Rel::NewestTwo("install-backup-")),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-web-off",
        Os::Mac,
        Root::AibData,
        &[],
        Keep::Release(Rel::NewestTwo("web.off-")),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-preview-ended",
        Os::Mac,
        Root::AibData,
        &[crate::preview::DIR],
        Keep::Release(Rel::PreviewEnded),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-preview-log",
        Os::Mac,
        Root::AibData,
        &[crate::preview::DIR],
        Keep::Release(Rel::PreviewLog),
        OLD_RELEASE,
        &[],
    ),
    // delivered bundles and builds (9ad07 12-15 q_18332456): macOS only, where they are made
    r(
        "dev-old-bundle",
        Os::Mac,
        Root::Home,
        &[DELIVERED_DIR],
        Keep::Release(Rel::Bundle),
        OLD_BUNDLE,
        &[],
    ),
    r(
        "dev-delivered-build",
        Os::Mac,
        Root::Home,
        &[DELIVERED_DIR, DELIVERED_BUILDS],
        Keep::Release(Rel::Delivered),
        OLD_BUNDLE,
        &[],
    ),
    r(
        "aib-old-build-win",
        Os::Windows,
        Root::AibBin,
        &[],
        Keep::Release(Rel::Backup),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-staged-win",
        Os::Windows,
        Root::AibBin,
        &[],
        Keep::Release(Rel::Staged),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-install-backup-win",
        Os::Windows,
        Root::AibData,
        &[],
        Keep::Release(Rel::NewestTwo("install-backup-")),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-web-off-win",
        Os::Windows,
        Root::AibData,
        &[],
        Keep::Release(Rel::NewestTwo("web.off-")),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-preview-ended-win",
        Os::Windows,
        Root::AibData,
        &[crate::preview::DIR],
        Keep::Release(Rel::PreviewEnded),
        OLD_RELEASE,
        &[],
    ),
    r(
        "aib-preview-log-win",
        Os::Windows,
        Root::AibData,
        &[crate::preview::DIR],
        Keep::Release(Rel::PreviewLog),
        OLD_RELEASE,
        &[],
    ),
    // the developer class (DESIGN-diskclean-release-leftovers-ebab8-1128 r3 1, 5): it lists only
    // where cargo left a build cache
    r(
        "dev-build",
        Os::Mac,
        Root::Home,
        &[],
        Keep::Build,
        crate::disk_clean_dev::BUILD_WHY,
        &[],
    ),
    r(
        "dev-build-win",
        Os::Windows,
        Root::Profile,
        &[],
        Keep::Build,
        crate::disk_clean_dev::BUILD_WHY,
        &[],
    ),
];

/// Why AIB's own release leftovers may go (the page's words).
pub const OLD_RELEASE: &str = "old_release";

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
    /// [`Root::AibBin`].
    pub aib_bin: Option<PathBuf>,
    /// [`Root::AibData`].
    pub aib_data: Option<PathBuf>,
    /// This aibd's own executable (only ever more kept: M1).
    pub own_exe: Option<PathBuf>,
    /// What the service entry starts (the launchd plist's program / the Run value `AIB`): kept,
    /// never a reason to list anything (M1).
    pub service: Vec<PathBuf>,
    /// The backups of [`Rel::Backup`] signed like the running aibd, with the version marked in
    /// them (read, never run: M2); `None`: it could not be checked (the class lists nothing).
    pub rollback_ok: Option<Vec<(PathBuf, Vec<u64>)>>,
    /// An update is under way (its record `<data>/install/update.json` is there: L2).
    pub update_running: bool,
    /// The previews on `previews.json` that are not retired; `None`: the list cannot be read
    /// (then no preview folder is listed). The list only ever adds candidates (M3).
    pub previews_live: Option<Vec<String>>,
    /// [`Root::Profile`] (Windows).
    pub profile: Option<PathBuf>,
    /// The Videos Known Folder (Windows; macOS has `~/Movies`): a big item, listed only.
    pub videos: Option<PathBuf>,
    /// The working folders of the open seats; `None` = they could not be read (then no build
    /// cache is listed: 3e53b PRE-READ-dev-big L3).
    pub seat_dirs: Option<Vec<PathBuf>>,
    /// How many local snapshots macOS keeps (a big item, counted only: N1).
    pub snapshots: Option<u64>,
}

impl Roots {
    fn of(&self, r: Root) -> Option<&Path> {
        match r {
            Root::Home => self.home.as_deref(),
            Root::LocalAppData => self.local_app_data.as_deref(),
            Root::AibBin => self.aib_bin.as_deref(),
            Root::AibData => self.aib_data.as_deref(),
            Root::Profile => self.profile.as_deref(),
        }
    }

    /// This machine's roots: the home folder on macOS; LocalAppData asked of the OS on Windows;
    /// and what AIB's own release rules read (its folders, the service entry, the signatures).
    pub fn here() -> Self {
        let mut r = if cfg!(windows) {
            let local = aib_sys::winshortcut::program_folder("LOCALAPPDATA");
            Roots {
                aib_bin: local.as_ref().map(|l| l.join(crate::winsetup::DIR_NAME)),
                local_app_data: local,
                profile: aib_sys::winshortcut::profile_folder(),
                videos: aib_sys::winshortcut::videos_folder(),
                ..Roots::default()
            }
        } else {
            let home = crate::seats::home_dir(|k| std::env::var(k).ok());
            Roots {
                aib_bin: home.as_ref().map(|h| h.join(".ez2-aib").join("bin")),
                service: home
                    .as_deref()
                    .and_then(mac_service_program)
                    .into_iter()
                    .collect(),
                home,
                ..Roots::default()
            }
        };
        #[cfg(windows)]
        {
            r.service = aib_sys::winrun::run_get(crate::winsetup::RUN_NAME)
                .ok()
                .flatten()
                .map(|v| PathBuf::from(v.trim().trim_matches('"')))
                .into_iter()
                .collect();
        }
        r.aib_data = crate::platform::default_data_dir();
        r.own_exe = std::env::current_exe().ok();
        r.update_running = r.aib_data.as_ref().is_some_and(|d| {
            d.join(crate::install::RECORD_DIR)
                .join(crate::install::update::UPDATE_FILE)
                .symlink_metadata()
                .is_ok()
        });
        r.previews_live = r.aib_data.as_deref().and_then(previews_live);
        r.rollback_ok = rollback_ok_here(r.aib_bin.as_deref(), r.own_exe.as_deref());
        r
    }

    /// [`Self::here`] with the working folders of the sessions aibd runs now (a build cache in
    /// one of them is in use).
    pub fn here_with(sessions: &crate::sessions::Sessions) -> Self {
        Roots {
            seat_dirs: Some(sessions.live_cwds()),
            ..Self::here()
        }
    }
}

/// One running process, as far as this check needs: its name and every path it shows (its
/// executable, its working folder, the arguments that are paths).
#[derive(Clone, Debug, Default)]
pub struct Proc {
    pub name: String,
    pub paths: Vec<PathBuf>,
    /// Its executable, as the system reports it (M1: what runs is kept).
    pub exe: Option<PathBuf>,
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
                // Windows gives an empty path for system processes: no file to look at
                exe: p
                    .exe()
                    .filter(|e| !e.as_os_str().is_empty())
                    .map(Path::to_path_buf),
            }
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// What says an entry is the same one that was scanned (F1, `aib_sys::fileid`): its volume and
/// its id there — device and inode on Unix, the volume serial and the 128-bit file id on
/// Windows (never the creation time, which a program can set) — with the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ident {
    a: u64,
    b: u128,
    dir: bool,
}

impl From<aib_sys::fileid::FileId> for Ident {
    fn from(f: aib_sys::fileid::FileId) -> Self {
        Ident {
            a: f.volume,
            b: f.id,
            dir: f.dir,
        }
    }
}

/// The identity of the entry `p` names itself (a link is the link; on Windows a reparse point
/// gives none): `None` when it cannot be read, which callers take as "not the same".
pub(crate) fn ident(p: &Path) -> Option<Ident> {
    aib_sys::fileid::of(p, false).ok().map(Ident::from)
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
            total = total.saturating_add(aib_sys::ondisk::bytes(&q, &m));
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
pub(crate) fn app_running(procs: &[Proc], busy: &[&str]) -> bool {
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
/// `a` is `base` or in it, part by part with the letter case set aside (N8, f163c REVIEW-chain
/// 1b78): NTFS and APFS (by default) take `C:\Users` and `c:\users` as one folder; on a volume
/// that does not, this keeps one more, never one less.
pub(crate) fn under(a: &Path, base: &Path) -> bool {
    use std::path::{Component, Prefix};
    // a drive or share is the same with or without `\\?\` (r4 N6): `\\?\C:` and `C:` are one
    let fold = |c: Component<'_>| match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::VerbatimDisk(d) | Prefix::Disk(d) => {
                format!("{}:", char::from(d)).to_lowercase()
            }
            Prefix::VerbatimUNC(s, h) | Prefix::UNC(s, h) => {
                format!("unc:{}:{}", s.to_string_lossy(), h.to_string_lossy()).to_lowercase()
            }
            _ => c.as_os_str().to_string_lossy().to_lowercase(),
        },
        _ => c.as_os_str().to_string_lossy().to_lowercase(),
    };
    let mut a = a.components();
    base.components()
        .all(|b| a.next().is_some_and(|x| fold(x) == fold(b)))
}

pub(crate) fn in_use(procs: &[Proc], entry: &Path) -> bool {
    procs
        .iter()
        .any(|p| p.paths.iter().any(|a| under(a, entry)))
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
    if rule.keep == Keep::Build {
        return crate::disk_clean_dev::scan_build(
            rule,
            &folder,
            procs,
            roots.seat_dirs.as_deref(),
            now,
            &crate::disk_clean_dev::LIMITS,
        );
    }
    if let Keep::Release(rel) = rule.keep {
        return scan_release(rule, rel, &folder, roots, procs, now);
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
        // a release or build rule was answered above
        Keep::Whole | Keep::Release(_) | Keep::Build => None,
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
        // an entry whose identity cannot be read is never listed: a move needs it to match (read
        // only for one not already left alone, 3e53b REVIEW-fileid N3)
        let id = reason.is_none().then(|| ident(&p)).flatten();
        match (reason, id) {
            (None, Some(ident)) => cands.push(Cand {
                rule: rule.id,
                why: rule.why,
                bytes: size_of(&p),
                ident,
                path: p,
            }),
            (r, _) => skips.push(skip(Some(p), r.unwrap_or("ident_unreadable"))),
        }
    }
    (cands, skips)
}

// ---- AIB's own release leftovers (DESIGN-diskclean-release-leftovers-ebab8-1128 r1) ----

/// The program's file name here: `aibd` (macOS), `aibd.exe` (Windows).
pub fn exe_stem() -> &'static str {
    if cfg!(windows) {
        "aibd.exe"
    } else {
        "aibd"
    }
}

/// `<stem>.bak-<x>` / `<stem>.prev-<x>`, `x` not empty (N1: only these, never `aibd*`; the
/// updater's own `<stem>.prev` is not one).
pub fn backup_name(name: &str, stem: &str) -> bool {
    name.strip_prefix(stem)
        .and_then(|r| r.strip_prefix(".bak-").or_else(|| r.strip_prefix(".prev-")))
        .is_some_and(|x| !x.is_empty())
}

/// `<stem>.<x>-staged`, `x` not empty, and not a backup's name.
pub fn staged_name(name: &str, stem: &str) -> bool {
    !backup_name(name, stem)
        && name
            .strip_prefix(stem)
            .and_then(|r| r.strip_prefix('.'))
            .and_then(|r| r.strip_suffix("-staged"))
            .is_some_and(|x| !x.is_empty())
}

/// The numbers of a name or a version, in order (`web.off-1118` ⇒ `[1118]`,
/// `0.1.61-preview.8` ⇒ `[0, 1, 61, 8]`): what "newest by its name" compares.
pub fn digits(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(u64::MAX))
        .collect()
}

/// The identity of what `p` leads to (links followed: a service entry may name a link):
/// `Ok(None)` when nothing is there (a program whose file was taken away), `Err` when it is
/// there but cannot be read.
fn ident_at(p: &Path) -> Result<Option<Ident>, ()> {
    match aib_sys::fileid::of(p, true) {
        Ok(f) => Ok(Some(f.into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// M1: what is kept whatever its name — every running program, this aibd, what the service
/// entry starts — by identity (a hard link or a renamed copy is the same file), with the
/// signal that keeps it. `None` when one of them is there but its identity cannot be read: then
/// nothing of the class is listed (3e53b PRE-READ-fileid L1 3).
fn kept_by_identity(procs: &[Proc], roots: &Roots) -> Option<Vec<(Ident, &'static str)>> {
    let mut out: Vec<(Ident, &'static str)> = Vec::new();
    for p in procs.iter().filter_map(|p| p.exe.as_deref()) {
        out.extend(ident_at(p).ok()?.map(|i| (i, "running")));
    }
    if let Some(e) = roots.own_exe.as_deref() {
        out.extend(ident_at(e).ok()?.map(|i| (i, "running")));
    }
    for s in &roots.service {
        out.extend(ident_at(s).ok()?.map(|i| (i, "service")));
    }
    Some(out)
}

/// The newest of `items` by the numbers in its name and the newest by the time changed: both
/// kept when they differ (L1: a time a program can set keeps one more, never one less).
fn newest_two(items: &[(PathBuf, String, Option<u64>)]) -> Vec<PathBuf> {
    let by_name = items
        .iter()
        .max_by(|a, b| digits(&a.1).cmp(&digits(&b.1)).then_with(|| a.1.cmp(&b.1)));
    let by_time = items.iter().filter(|i| i.2.is_some()).max_by_key(|i| i.2);
    by_name
        .into_iter()
        .chain(by_time)
        .map(|i| i.0.clone())
        .collect()
}

/// The newest `n` of `items` by the numbers in the name and the newest `n` by the time changed
/// (9ad07 12-15: the newest two `aibd-before-*`; a time a program can set keeps more, never
/// fewer).
fn newest_n(items: &[(PathBuf, String, Option<u64>)], n: usize) -> Vec<PathBuf> {
    let mut by_name: Vec<&(PathBuf, String, Option<u64>)> = items.iter().collect();
    by_name.sort_by(|a, b| digits(&b.1).cmp(&digits(&a.1)).then_with(|| b.1.cmp(&a.1)));
    let mut by_time: Vec<&(PathBuf, String, Option<u64>)> =
        items.iter().filter(|i| i.2.is_some()).collect();
    by_time.sort_by_key(|i| std::cmp::Reverse(i.2));
    by_name
        .into_iter()
        .take(n)
        .chain(by_time.into_iter().take(n))
        .map(|i| i.0.clone())
        .collect()
}

/// [`scan_rule`] for a [`Keep::Release`] rule; `folder` is the rule's own, resolved.
fn scan_release(
    rule: &Rule,
    rel: Rel,
    folder: &Path,
    roots: &Roots,
    procs: &[Proc],
    now: SystemTime,
) -> (Vec<Cand>, Vec<Skip>) {
    let skip = |path: PathBuf, reason| Skip {
        rule: rule.id,
        path: Some(path),
        reason,
    };
    let now_secs = secs(now);
    let stem = exe_stem();
    // (path, name, metadata) of the entries this rule is about; links set aside
    let mut entries: Vec<(PathBuf, String, std::fs::Metadata)> = Vec::new();
    let mut skips: Vec<Skip> = Vec::new();
    let dirs: Vec<PathBuf> = if rel == Rel::PreviewLog {
        std::fs::read_dir(folder)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        vec![folder.to_path_buf()]
    };
    for d in &dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            skips.push(skip(d.clone(), "unreadable"));
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = match rel {
                Rel::Backup => backup_name(&name, stem),
                Rel::Staged => staged_name(&name, stem),
                Rel::NewestTwo(prefix) => name.len() > prefix.len() && name.starts_with(prefix),
                Rel::PreviewEnded => e.file_type().is_ok_and(|t| t.is_dir()),
                Rel::PreviewLog => name.starts_with("ctlweb-") && name.ends_with(".log"),
                Rel::Bundle => {
                    name.len() > ".bundle".len()
                        && name.ends_with(".bundle")
                        && e.file_type().is_ok_and(|t| t.is_file())
                }
                Rel::Delivered => {
                    name.starts_with("aibd-")
                        && !name.ends_with(".sha256")
                        && e.file_type().is_ok_and(|t| t.is_file())
                }
            };
            if !ours {
                continue;
            }
            let p = e.path();
            let Ok(m) = p.symlink_metadata() else {
                continue;
            };
            if m.is_symlink() {
                skips.push(skip(p, "link"));
                continue;
            }
            entries.push((p, name, m));
        }
    }
    // what is kept, and why; a class that cannot tell what to keep lists nothing
    let mut kept: Vec<(PathBuf, &'static str)> = Vec::new();
    match rel {
        // ebab8 11-28 10:37: Windows has no check here that a build can roll back (no
        // signature asked of a backup), so this class lists nothing there, said as such
        Rel::Backup if rule.os == Os::Windows => {
            return (
                Vec::new(),
                vec![skip(
                    folder.to_path_buf(),
                    "rollback_not_checked_on_windows",
                )],
            );
        }
        Rel::Backup => match &roots.rollback_ok {
            // M2: only a build signed like this one can roll back; none ⇒ the class waits
            Some(ok) if !ok.is_empty() => {
                let mine: Vec<&(PathBuf, Vec<u64>)> = ok
                    .iter()
                    .filter(|(p, _)| p.parent() == Some(folder))
                    .collect();
                let items: Vec<(PathBuf, String, Option<u64>)> = entries
                    .iter()
                    .filter_map(|(p, _, m)| {
                        let (_, v) = mine.iter().find(|(q, _)| q == p)?;
                        let v = v
                            .iter()
                            .map(|n| format!("{n:020}"))
                            .collect::<Vec<_>>()
                            .join(".");
                        Some((p.clone(), v, modified_secs(m)))
                    })
                    .collect();
                if items.is_empty() {
                    return (
                        Vec::new(),
                        vec![skip(folder.to_path_buf(), "no_rollback_verified")],
                    );
                }
                kept.extend(
                    newest_two(&items)
                        .into_iter()
                        .map(|p| (p, "rollback_newest")),
                );
            }
            Some(_) => {
                return (
                    Vec::new(),
                    vec![skip(folder.to_path_buf(), "no_rollback_verified")],
                );
            }
            None => {
                return (
                    Vec::new(),
                    vec![skip(folder.to_path_buf(), "rollback_unknown")],
                )
            }
        },
        // L2: never under an update on its way
        Rel::Staged if roots.update_running => {
            return (
                Vec::new(),
                vec![skip(folder.to_path_buf(), "update_running")],
            );
        }
        Rel::Staged | Rel::PreviewLog | Rel::Bundle => {}
        Rel::Delivered => {
            let before: Vec<(PathBuf, String, Option<u64>)> = entries
                .iter()
                .filter(|(_, n, _)| n.len() > BEFORE_PREFIX.len() && n.starts_with(BEFORE_PREFIX))
                .map(|(p, n, m)| (p.clone(), n.clone(), modified_secs(m)))
                .collect();
            kept.extend(
                newest_n(&before, 2)
                    .into_iter()
                    .map(|p| (p, "rollback_newest")),
            );
        }
        Rel::NewestTwo(_) => {
            let items: Vec<(PathBuf, String, Option<u64>)> = entries
                .iter()
                .map(|(p, n, m)| (p.clone(), n.clone(), modified_secs(m)))
                .collect();
            kept.extend(newest_two(&items).into_iter().map(|p| (p, "newest")));
        }
        Rel::PreviewEnded => match &roots.previews_live {
            Some(live) => kept.extend(
                entries
                    .iter()
                    .filter(|(_, n, _)| live.iter().any(|l| l == n))
                    .map(|(p, _, _)| (p.clone(), "listed")),
            ),
            None => {
                return (
                    Vec::new(),
                    vec![skip(folder.to_path_buf(), "previews_unreadable")],
                )
            }
        },
    }
    let Some(by_identity) = kept_by_identity(procs, roots) else {
        return (
            Vec::new(),
            vec![skip(folder.to_path_buf(), "ident_unreadable")],
        );
    };
    let age = match rel {
        Rel::PreviewLog => 86_400,
        Rel::Bundle | Rel::Delivered => DELIVERED_SECS,
        Rel::Backup | Rel::Staged | Rel::NewestTwo(_) | Rel::PreviewEnded => RECENT_SECS,
    };
    // a delivered build in use is told by its content; not read ⇒ the class lists nothing
    let in_use_shas = if rel == Rel::Delivered {
        match builds_in_use(procs, roots) {
            Some(v) => v,
            None => {
                return (
                    Vec::new(),
                    vec![skip(folder.to_path_buf(), "in_use_unread")],
                )
            }
        }
    } else {
        Vec::new()
    };
    let mut cands = Vec::new();
    for (p, _, m) in entries {
        let Some(id) = ident(&p) else {
            skips.push(skip(p, "ident_unreadable"));
            continue;
        };
        let reason = by_identity
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, why)| *why)
            .or_else(|| kept.iter().find(|(k, _)| *k == p).map(|(_, why)| *why))
            .or_else(|| match modified_secs(&m) {
                Some(t) if now_secs.saturating_sub(t) >= age => None,
                _ => Some("recent"),
            })
            .or_else(|| in_use(procs, &p).then_some("in_use"))
            .or_else(|| match rel {
                Rel::Delivered => match sha_of_file(&p) {
                    Some(h) if in_use_shas.contains(&h) => Some("running"),
                    Some(_) => None,
                    None => Some("ident_unreadable"),
                },
                _ => None,
            });
        match reason {
            Some(r) => skips.push(skip(p, r)),
            None => cands.push(Cand {
                rule: rule.id,
                why: rule.why,
                bytes: size_of(&p),
                ident: id,
                path: p,
            }),
        }
    }
    (cands, skips)
}

/// The SHA-256 of a file's content, read in pieces; `None` when it cannot be read.
pub fn sha_of_file(p: &Path) -> Option<[u8; 32]> {
    use sha2::Digest as _;
    use std::io::Read as _;
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(h.finalize().into())
}

/// The content of every aibd build in use (9ad07 12-15: matched by content, a copy is the same
/// build): each running program named `aibd*`, this aibd, what the service starts, the
/// installed `aibd` and each listed preview's `previews/<id>/aibd`. One not there is skipped;
/// `None` when one is there and cannot be read, or the preview list cannot be read.
pub fn builds_in_use(procs: &[Proc], roots: &Roots) -> Option<Vec<[u8; 32]>> {
    let stem = exe_stem();
    let mut files: Vec<PathBuf> = procs
        .iter()
        .filter_map(|p| p.exe.clone())
        .filter(|e| {
            e.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("aibd"))
        })
        .collect();
    files.extend(roots.own_exe.clone());
    files.extend(roots.service.iter().cloned());
    files.extend(roots.aib_bin.as_ref().map(|b| b.join(stem)));
    let data = roots.aib_data.as_ref();
    for id in roots.previews_live.as_ref()? {
        files.extend(data.map(|d| d.join(crate::preview::DIR).join(id).join(stem)));
    }
    let mut out = Vec::new();
    for f in files {
        match std::fs::metadata(&f) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
            Ok(_) => out.push(sha_of_file(&f)?),
        }
    }
    Some(out)
}

/// The program the launchd plist of aibd starts (`~/Library/LaunchAgents/app.ez2.aibd.plist`).
fn mac_service_program(home: &Path) -> Option<PathBuf> {
    let plist = home
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{}.plist", crate::install::DEFAULT_LABEL));
    let text = std::fs::read_to_string(plist).ok()?;
    let v = crate::install::parse_plist(&text).ok()?;
    crate::install::seen(&v).program0.map(PathBuf::from)
}

/// The previews on `<data>/previews.json` that are not retired; `None` when it cannot be read.
pub fn previews_live(data: &Path) -> Option<Vec<String>> {
    let p = data.join(crate::preview::REGISTRY);
    let b = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let v: Value = serde_json::from_slice(&b).ok()?;
    let rows = v.get("previews")?.as_array()?;
    Some(
        rows.iter()
            .filter(|r| r.get("retired").and_then(Value::as_bool) != Some(true))
            .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect(),
    )
}

/// M2: the backups in `bin` signed like the running aibd (`own`), each with the version
/// marked in it, read and never run. `None` when it cannot be checked (no signature to compare
/// with: an ad-hoc build, or no codesign here).
fn rollback_ok_here(bin: Option<&Path>, own: Option<&Path>) -> Option<Vec<(PathBuf, Vec<u64>)>> {
    let (bin, own) = (bin?, own?);
    let cs = crate::platform::codesign();
    rollback_ok_in(bin, own, &Kept(&*cs), &|p| std::fs::read(p).ok())
}

/// A signature check of builds kept by content (ebab8 11-28 10:37): N backups are not N
/// codesigns at every scan. The same file (its metadata and its content's SHA-256,
/// [`crate::provider_maker::content_stamp_at`]) gets the answer it got, a yes for ten minutes,
/// a no for 30 seconds; an answer while the file changed, or no answer
/// ([`crate::install::update::NO_ANSWER`]), is never kept. The platform's check is bounded
/// itself (`platform::macos_codesign`).
pub struct Kept<'a>(pub &'a dyn crate::install::update::Codesign);

/// The kept requirement of the running aibd: one file, so one entry.
type KeptRequirement = Option<(PathBuf, crate::provider_maker::Stamp, Option<String>)>;
static OWN_REQUIREMENT: std::sync::Mutex<KeptRequirement> = std::sync::Mutex::new(None);

impl crate::install::update::Codesign for Kept<'_> {
    fn requirement_of(&self, p: &Path) -> Result<Option<String>, String> {
        use crate::provider_maker::content_stamp_at;
        let lock = || {
            OWN_REQUIREMENT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        let before = content_stamp_at(p);
        if let (Some(st), Some((q, s, r))) = (&before, lock().as_ref()) {
            if q == p && s == st {
                return Ok(r.clone());
            }
        }
        let r = self.0.requirement_of(p)?;
        if let Some(st) = before.filter(|st| content_stamp_at(p).as_ref() == Some(st)) {
            *lock() = Some((p.to_path_buf(), st, r.clone()));
        }
        Ok(r)
    }
    fn verify(&self, p: &Path, requirement: &str) -> Result<(), String> {
        use crate::provider_maker::{checked_once, content_stamp_at, ERR_UNCHECKED};
        checked_once(
            "aibd_build",
            requirement,
            p,
            || content_stamp_at(p),
            std::time::Instant::now(),
            || match self.0.verify(p, requirement) {
                Ok(()) => Ok(()),
                Err(e) if e == crate::install::update::NO_ANSWER => Err(ERR_UNCHECKED),
                Err(_) => Err("not_trusted"),
            },
        )
        .map_err(str::to_owned)
    }
}

/// [`rollback_ok_here`] with the signature check and the file reading given.
pub fn rollback_ok_in(
    bin: &Path,
    own: &Path,
    cs: &dyn crate::install::update::Codesign,
    read: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> Option<Vec<(PathBuf, Vec<u64>)>> {
    let stem = exe_stem();
    let rd = std::fs::read_dir(bin).ok()?;
    let backups: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| backup_name(&e.file_name().to_string_lossy(), stem))
        .map(|e| e.path())
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
        .collect();
    // nothing to check: no signature asked of anything
    if backups.is_empty() {
        return Some(Vec::new());
    }
    let requirement = cs.requirement_of(own).ok()??;
    let mut out = Vec::new();
    for p in backups {
        if cs.verify(&p, &requirement).is_err() {
            continue;
        }
        let version = read(&p)
            .and_then(|b| crate::install::update::version_in(&b).ok())
            .map(|v| digits(&v))
            .unwrap_or_default();
        out.push((p, version));
    }
    Some(out)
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
        // the page's progress (disk_clean_progress): the build caches are their own stage
        crate::disk_clean_progress::with(|p| {
            if r.keep == Keep::Build {
                p.stage("build", crate::disk_clean_dev::DEV_LIMIT);
            } else {
                p.stage("rules", Duration::ZERO);
            }
        });
        let (c1, s1) = scan_rule(r, roots, procs, now);
        crate::disk_clean_progress::with(|p| p.step(r.id, r.why));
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

/// The last scan, when one was made (the red clean tells its rows from the scan's other levels).
pub(crate) fn last_scan() -> Option<Scan> {
    last().clone()
}

pub(crate) fn secs(t: SystemTime) -> u64 {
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
/// A trash item a red clean moved (its record says level 4, disk_clean_red): the owner's empty
/// leaves it (3e53b REVIEW-reddelete L1: one fingerprint would delete it for good); its own
/// seven days take it.
pub fn red_item(trash: &Path, name: &str) -> bool {
    std::fs::read_to_string(trash.join(name).join("item.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["level"] == crate::disk_clean_red::RED)
}

/// The items the owner's empty names and deletes: every trash item but the red ones.
pub fn emptied_items(trash: &Path) -> Vec<String> {
    trash_items(trash)
        .into_iter()
        .filter(|n| !red_item(trash, n))
        .collect()
}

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
    let gone = purge_items(trash, age, now, only);
    (gone.len() as u64, gone.iter().map(|(_, b)| b).sum())
}

/// [`purge_some`], each item deleted and its size (for the clean log): the very items
/// [`purge_plan`] lists, deleted by [`purge_run`] (預覽試跑 3e53b M3: one plan, dry or real).
pub fn purge_items(
    trash: &Path,
    age: u64,
    now: SystemTime,
    only: Option<&[String]>,
) -> Vec<(String, u64)> {
    purge_run(trash, &purge_plan(trash, age, now, only))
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
/// followed): each item that went, and its size.
pub fn purge_run(trash: &Path, plan: &[(String, u64)]) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    if !trash_is_real(trash) {
        return out;
    }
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
            out.push((name.clone(), *size));
        }
    }
    out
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
        /// The trash item it went into (`<unix>-<id>-<n>`), for the clean log.
        item: String,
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

/// Moves `from` into the trash item `item_name` with its `record` (`item.json`): the same volume
/// only, never copied. `move_failed` / `other_volume` when it is not moved; nothing is left.
pub(crate) fn move_into(
    trash: &Path,
    item_name: &str,
    from: &Path,
    record: &Value,
) -> Result<(), &'static str> {
    if !trash_ready(trash) {
        return Err("move_failed");
    }
    let item = trash.join(item_name);
    if std::fs::create_dir(&item).is_err() {
        return Err("move_failed");
    }
    let parent = from.parent().unwrap_or(from);
    if same_volume(parent, &item) != Some(true) {
        let _ = std::fs::remove_dir(&item);
        return Err("other_volume");
    }
    let _ = std::fs::write(item.join("item.json"), format!("{record}\n"));
    match std::fs::rename(from, item.join("moved")) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(item.join("item.json"));
            let _ = std::fs::remove_dir(&item);
            // EXDEV (18) on Unix, ERROR_NOT_SAME_DEVICE (17) on Windows: never copied
            let other = matches!(e.raw_os_error(), Some(18) if cfg!(unix))
                || matches!(e.raw_os_error(), Some(17) if cfg!(windows));
            Err(if other { "other_volume" } else { "move_failed" })
        }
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
        // a build cache is checked again where it is (L1), not looked for again under the home
        let fresh = if rule.keep == Keep::Build {
            match (roots.of(rule.root), procs) {
                (Some(root), Some(p)) => crate::disk_clean_dev::still(
                    root,
                    &row.path,
                    p,
                    roots.seat_dirs.as_deref(),
                    now,
                ),
                (None, _) => Err("not_candidate"),
                (_, None) => Err("procs_unreadable"),
            }
        } else {
            let (cands, skips) = scan_rule(rule, roots, procs, now);
            if cands.iter().any(|c| c.path == row.path) {
                Ok(())
            } else {
                Err(skips
                    .iter()
                    .find(|s| s.path.as_deref().is_none_or(|sp| row.path.starts_with(sp)))
                    .map(|s| s.reason)
                    .unwrap_or("not_candidate"))
            }
        };
        if let Err(why) = fresh {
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
            Ok(_) if ident(&row.path) == Some(row.ident) => {}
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
        if at_move.is_err() || ident(&row.path) != Some(row.ident) {
            out.push(skipped("changed"));
            continue;
        }
        let item_name = format!("{}-{}-{n}", secs(now), id);
        let record =
            json!({"from": row.path, "rule": row.rule, "bytes": row.bytes, "at": secs(now)});
        match move_into(trash, &item_name, &row.path, &record) {
            Ok(()) => out.push(Done::Moved {
                id: id.clone(),
                path: row.path.clone(),
                bytes: row.bytes,
                item: item_name,
            }),
            Err(why) => out.push(skipped(why)),
        }
    }
    out
}

// ---- the acts ----

pub(crate) fn refuse(status: StatusCode, code: &str) -> Response {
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
    scan_now_at(home, rules, roots, procs, SystemTime::now())
}

/// [`scan_now`] with its steps said to the progress `claimed` (the page's
/// [`crate::disk_clean_progress::SCAN`]), which ends when the claim drops.
pub fn scan_now_said(
    home: &Path,
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    claimed: &crate::disk_clean_progress::Claimed,
) -> Value {
    let _on = crate::disk_clean_progress::on(claimed.progress());
    scan_now_at(home, rules, roots, procs, SystemTime::now())
}

fn scan_now_at(
    home: &Path,
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    now: SystemTime,
) -> Value {
    let places = if cfg!(windows) {
        crate::disk_clean_dev::big_places_win(
            roots.local_app_data.as_deref(),
            roots.profile.as_deref(),
            roots.videos.as_deref(),
        )
    } else {
        roots
            .home
            .as_deref()
            .map(crate::disk_clean_dev::big_places_mac)
            .unwrap_or_default()
    };
    // every rule, every big place, the red level (disk_clean_progress)
    let steps = rules.len() + places.len() + 1;
    crate::disk_clean_progress::with(|p| {
        p.total(u64::try_from(steps).unwrap_or(u64::MAX));
        p.stage("purge", Duration::ZERO);
    });
    let trash = trash_dir(home);
    let gone = scan_purged(&trash, now, crate::dryrun::on());
    log_emptied(home, "empty_auto", PURGE_BY, &trash, &gone, now);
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
        .map(|(id, c)| {
            json!({"id": id, "rule": c.rule, "why": c.why, "path": c.path, "bytes": c.bytes,
            "if_deleted": crate::disk_clean_dev::if_deleted(c.why),
            // the clean log's table by `why` (never the page's word): the page's four bands
            "level": aib_cleanlog::level_of(c.why)})
        })
        .collect();
    let big =
        crate::disk_clean_dev::big_list(places, roots.snapshots, crate::disk_clean_dev::BIG_LIMIT);
    // 紅級 (disk_clean_red): the big items of level 4 aibd found itself, each its own id
    crate::disk_clean_progress::with(|p| p.stage("red", Duration::ZERO));
    let (red_rows, red) = crate::disk_clean_red::scan_red(&scan_id, &big, procs, now);
    crate::disk_clean_progress::with(|p| p.step("red", "red"));
    let total: u64 = rows.iter().map(|(_, c)| c.bytes).sum();
    *last() = Some(Scan {
        id: scan_id.clone(),
        at: secs(now),
        rows,
    });
    crate::disk_clean_red::remember(red);
    json!({
        "state": "ok", "scan_id": scan_id, "scanned_at": secs(now),
        "rows": page_rows, "total_bytes": total, "big": big, "red": red_rows,
        "skipped": skips.iter().map(|s| json!({"rule": s.rule, "path": s.path, "reason": s.reason})).collect::<Vec<_>>(),
        "trash": trash_json(&trash),
        "windows_rules_measured": false,
    })
}

/// The old trash a scan deletes first, each item and its size (for the clean log): none while
/// dry (預覽試跑, 3e53b PRE-READ-pvtry-rejoin L1: a dry scan keeps the plan the dry acts read and
/// deletes nothing; the next scan that is not dry purges).
fn scan_purged(trash: &Path, now: SystemTime, scan_while_dry: bool) -> Vec<(String, u64)> {
    if scan_while_dry {
        return Vec::new();
    }
    purge_items(trash, PURGE_SECS, now, None)
}

pub(crate) fn plugin_on() -> Option<(PathBuf, bool)> {
    let h = home_now()?;
    let on = crate::plugins_page::builtin_on(&h, PLUGIN);
    Some((h, on))
}

pub async fn scan_act(st: &AppState) -> Response {
    // the plugin turned on since aibd started: the patrol starts with the first scan
    patrol_start(st);
    let sessions = st.sessions.clone();
    let got = tokio::task::spawn_blocking(move || {
        let (h, on) = plugin_on()?;
        if !on {
            return Some(Err("plugin_off"));
        }
        // one scan at a time; the page reads its steps meanwhile (clean_scan_progress)
        let Some(claimed) = crate::disk_clean_progress::claim(
            &crate::disk_clean_progress::SCAN,
            secs(SystemTime::now()),
        ) else {
            return Some(Err("scan_running"));
        };
        let procs = procs_now();
        let roots = Roots {
            snapshots: crate::disk_clean_dev::snapshots_now(),
            ..Roots::here_with(&sessions)
        };
        Some(Ok(scan_now_said(
            &h,
            &rules_here(),
            &roots,
            procs.as_deref(),
            &claimed,
        )))
    })
    .await;
    match got {
        Ok(Some(Ok(v))) => Json(v).into_response(),
        Ok(Some(Err("scan_running"))) => refuse(StatusCode::CONFLICT, "scan_running"),
        Ok(Some(Err(_))) => refuse(StatusCode::CONFLICT, "plugin_off"),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

/// Bytes as megabytes with one decimal, for the window.
pub(crate) fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// How a build cache was told, on the fingerprint window and the card (3e53b PRE-READ-dev-big M1 c:
/// the owner reads the paths, not only 「可重建」).
pub const BUILD_TOLD: &str = "(編譯暫存，依 cargo 留下的標記判斷，請看路徑)";

/// A build cache is among the rows.
fn told_by_marks(rows: &[&Cand]) -> bool {
    rows.iter()
        .any(|c| c.why == crate::disk_clean_dev::BUILD_WHY)
}

/// How many full paths the window and the card show: five when a build cache is among them (M1
/// c), else three.
fn shown_paths(rows: &[&Cand]) -> usize {
    if told_by_marks(rows) {
        5
    } else {
        3
    }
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
        .take(shown_paths(&rows))
        .map(|c| c.path.to_string_lossy().into_owned())
        .collect();
    let more = rows.len().saturating_sub(first.len());
    // the window shows the end of the object: the paths, then how many more
    let mut resource = first.join("、");
    if more > 0 {
        resource.push_str(&format!(" 另 {more} 條"));
    }
    if told_by_marks(&rows) {
        resource.push_str(BUILD_TOLD);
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
    let n = shown_paths(&rows);
    for c in rows.iter().take(n) {
        out.push(json!({"k": "路徑", "v": c.path.to_string_lossy()}));
    }
    let more = rows.len().saturating_sub(n);
    if more > 0 {
        out.push(json!({"k": "另", "v": format!("{more} 條")}));
    }
    if told_by_marks(&rows) {
        out.push(json!({"k": "", "v": BUILD_TOLD.trim()}));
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
/// How many of `ids` are rows of `scan` (f163c AUDIT-empty-finger #7): none ⇒ nothing to move,
/// so no card and no fingerprint.
pub fn known_ids(scan: &Scan, ids: &[String]) -> usize {
    ids.iter()
        .filter(|i| scan.rows.iter().any(|(r, _)| r == *i))
        .count()
}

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
    if known_ids(&scan, &ids) == 0 {
        return crate::repos::nothing_to_do("nothing_to_clean");
    }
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
        // the very roots the run reads (its seats' folders too), so dry and real plan alike
        let sessions = st.sessions.clone();
        let would = tokio::task::spawn_blocking(move || {
            let now = SystemTime::now();
            let procs = procs_now();
            let plan = plan_apply(
                &scan,
                &ids,
                &rules_here(),
                &Roots::here_with(&sessions),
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
    let sessions = st.sessions.clone();
    let log_by = ask.by.clone();
    let done = tokio::task::spawn_blocking(move || {
        let trash = trash_dir(&home);
        let procs = procs_now();
        let done = apply(
            &scan,
            &ids,
            &rules_here(),
            &Roots::here_with(&sessions),
            procs.as_deref(),
            &trash,
            SystemTime::now(),
        );
        log_applied(&home, &log_by, &scan, &done, SystemTime::now());
        let gone = purge_items(&trash, PURGE_SECS, SystemTime::now(), None);
        log_emptied(
            &home,
            "empty_auto",
            PURGE_BY,
            &trash,
            &gone,
            SystemTime::now(),
        );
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
            Done::Moved {
                id, path, bytes: b, ..
            } => {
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

/// What emptying answers before any card or fingerprint (ebab8 11-28 派工; #8 §五): a trash with
/// no item is `trash_empty` ([`crate::repos::nothing_to_do`]), never a 202 nor the owner's check
/// for nothing.
pub fn empty_refusal(listed: &[String]) -> Option<&'static str> {
    if listed.is_empty() {
        return Some("trash_empty");
    }
    None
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
        tokio::task::spawn_blocking(move || emptied_items(&trash))
            .await
            .unwrap_or_default()
    };
    if let Some(why) = empty_refusal(&listed) {
        return crate::repos::nothing_to_do(why);
    }
    let ask = empty_ask(by.clone(), &listed);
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
        // purge_items is purge_plan then purge_run: the very list a dry run shows
        let gone = purge_items(&trash, 0, SystemTime::now(), Some(&listed));
        log_emptied(&home, "empty", &by, &trash, &gone, SystemTime::now());
        (gone.len() as u64, gone.iter().map(|(_, b)| b).sum::<u64>())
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

// ---- the clean log (DESIGN-cleanlog-6770f-1128 r1; 3e53b PRE-READ-cleanlog-patrol M1): written
// here, shown by `clean_log`. Nothing that moves, deletes or decides reads it: the log's `read`
// is in `log_read` only (a test counts it). ----

/// Who empties the trash at seven days.
pub const PURGE_BY: &str = "aibd:trash_seven_days";

/// `by` as the log takes it (the page's `page:<hex>`); anything else is `page`.
fn log_by(by: &str) -> String {
    let ok = by.len() <= 120
        && by
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'));
    if ok {
        by.to_string()
    } else {
        "page".into()
    }
}

pub(crate) fn log_line(
    event: &str,
    at: u64,
    kind: &str,
    by: &str,
    path: &Path,
    why: &str,
) -> aib_cleanlog::Line {
    aib_cleanlog::Line {
        event: event.into(),
        at,
        host: "this".into(),
        scope: "B".into(),
        kind: kind.into(),
        path: path.to_string_lossy().into_owned(),
        by: log_by(by),
        why: why.into(),
        ..aib_cleanlog::Line::default()
    }
}

/// The clean log lines of one `clean_apply`: each moved item (`trashed`, its trash item) and each
/// item left (`skipped`, its reason). An id not in the scan names no path and is not written.
pub fn log_applied(home: &Path, by: &str, scan: &Scan, done: &[Done], now: SystemTime) {
    let event = aib_cleanlog::event_id(now);
    let at = secs(now);
    for d in done {
        let line = match d {
            Done::Moved {
                id,
                path,
                bytes,
                item,
            } => {
                let why = scan
                    .rows
                    .iter()
                    .find(|(i, _)| i == id)
                    .map_or("unknown", |(_, c)| c.why);
                let mut l = log_line(&event, at, "manual", by, path, why);
                l.result = "trashed".into();
                l.bytes.trashed = *bytes;
                l.trash_item = item.clone();
                l.restore = "trash".into();
                l
            }
            Done::Skipped { id, reason } => {
                let Some((_, c)) = scan.rows.iter().find(|(i, _)| i == id) else {
                    continue;
                };
                let mut l = log_line(&event, at, "manual", by, &c.path, c.why);
                l.result = "skipped".into();
                l.reason = (*reason).into();
                l.bytes.estimated = c.bytes;
                l
            }
        };
        // shown only: a line not written leaves the clean as it was
        let _ = aib_cleanlog::append(home, &line);
    }
}

/// The clean log lines of emptying `gone` (the trash items deleted and their sizes): `empty` by
/// the owner, `empty_auto` at seven days.
pub fn log_emptied(
    home: &Path,
    kind: &str,
    by: &str,
    trash: &Path,
    gone: &[(String, u64)],
    now: SystemTime,
) {
    if gone.is_empty() {
        return;
    }
    let event = aib_cleanlog::event_id(now);
    let at = secs(now);
    let why = if kind == "empty" {
        "trash_emptied"
    } else {
        "trash_seven_days"
    };
    for (name, bytes) in gone {
        let mut l = log_line(&event, at, kind, by, &trash.join(name), why);
        l.result = "removed".into();
        l.bytes.freed = *bytes;
        l.trash_item = name.clone();
        let _ = aib_cleanlog::append(home, &l);
    }
}

/// `clean_log` asks for a range (`day` / `week` / `month` / `year` / `all`) and, to page back,
/// the last event the page has (`before`).
pub fn asked_log(body: &Value) -> Option<(u64, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "range" | "before"))
    {
        return None;
    }
    let days = match o.get("range").map_or(Some("month"), Value::as_str)? {
        "day" => 1,
        "week" => 7,
        "month" => 30,
        "year" => 365,
        "all" => 0,
        _ => return None,
    };
    let before = match o.get("before") {
        None => None,
        Some(v) => Some(v.as_str().filter(|s| s.len() <= 40)?.to_string()),
    };
    Some((days, before))
}

/// The most cleans one `clean_log` answer lists, and the most items it shows of one clean.
pub const LOG_PAGE: usize = 50;
pub const LOG_ITEMS: usize = 200;

/// One host's lines read back: this host's own log, or a copy of another's (`remote/<name>/`,
/// labelled by the folder it was copied to, never by the line's own `host`: 3e53b L1).
fn log_read(home: &Path, since: u64) -> Vec<(String, aib_cleanlog::Read)> {
    let mut out = vec![("this".to_string(), aib_cleanlog::read(home, since))];
    let remote = home.join("state").join("disk-clean").join("remote");
    if let Ok(rd) = std::fs::read_dir(&remote) {
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|n| {
                !n.is_empty()
                    && n.len() <= 40
                    && n != "this"
                    && n.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
            .collect();
        names.sort();
        for n in names {
            let r = aib_cleanlog::read_dir(home, &remote.join(&n), since);
            out.push((n, r));
        }
    }
    out
}

fn line_json(l: &aib_cleanlog::Line, state: &str) -> Value {
    // a trashed item empties itself seven days after it was moved in
    let until = if l.result == "trashed" {
        l.at + PURGE_SECS
    } else {
        0
    };
    json!({"path": l.path, "why": l.why, "result": l.result, "reason": l.reason,
        "bytes": {"estimated": l.bytes.estimated, "freed": l.bytes.freed, "trashed": l.bytes.trashed},
        "state": state, "until": until, "level": l.level()})
}

fn totals_json(t: &aib_cleanlog::Totals) -> Value {
    json!({"freed": t.freed, "in_trash": t.in_trash, "left_trash": t.left_trash,
        "listed": t.listed, "items": t.items, "cleans": t.events})
}

/// One clean in the answer: (newest time, event, host) and its lines.
type Clean<'a> = ((u64, String, String), Vec<&'a aib_cleanlog::Line>);

/// The `clean_log` answer for lines `since` on, before the clean `before`; `trash_has` = a trash
/// item is there now. Cleans newest first, grouped by event and host; totals for this host and
/// for the others apart (L1); unreadable lines counted (L4).
pub fn log_answer(
    hosts: &[(String, aib_cleanlog::Read)],
    before: Option<&str>,
    trash_has: &dyn Fn(&str) -> bool,
) -> Value {
    let mut this = Vec::new();
    let mut others = Vec::new();
    let mut unreadable = 0usize;
    // (at, event, host) ⇒ lines
    let mut cleans: Vec<Clean<'_>> = Vec::new();
    let mut at_of: std::collections::HashMap<(&str, &str), usize> =
        std::collections::HashMap::new();
    let mut cut = false;
    for (host, r) in hosts {
        unreadable += r.unreadable;
        cut |= r.cut;
        for l in &r.lines {
            if host == "this" {
                this.push(l.clone());
            } else {
                others.push(l.clone());
            }
            match at_of.get(&(l.event.as_str(), host.as_str())) {
                Some(&i) => {
                    let (k, v) = &mut cleans[i];
                    k.0 = k.0.max(l.at);
                    v.push(l);
                }
                None => {
                    at_of.insert((l.event.as_str(), host.as_str()), cleans.len());
                    cleans.push(((l.at, l.event.clone(), host.clone()), vec![l]));
                }
            }
        }
    }
    cleans.sort_by(|a, b| b.0.cmp(&a.0));
    let start = before
        .and_then(|b| cleans.iter().position(|(k, _)| k.1 == b))
        .map_or(0, |i| i + 1);
    let shown: Vec<Value> = cleans[start.min(cleans.len())..]
        .iter()
        .take(LOG_PAGE)
        .map(|((at, event, host), ls)| {
            let state = |l: &aib_cleanlog::Line| match l.result.as_str() {
                "trashed" if host == "this" && trash_has(&l.trash_item) => "in_trash",
                "trashed" => "left_trash",
                "removed" => "freed",
                _ => "not_cleaned",
            };
            let (done, left): (Vec<&aib_cleanlog::Line>, Vec<_>) = ls
                .iter()
                .copied()
                .partition(|l| matches!(l.result.as_str(), "trashed" | "removed"));
            json!({
                "event": event, "at": at, "host": host, "kind": ls[0].kind, "by": ls[0].by,
                "items": done.iter().take(LOG_ITEMS).map(|&l| line_json(l, state(l))).collect::<Vec<_>>(),
                "skipped": left.iter().take(LOG_ITEMS).map(|&l| line_json(l, state(l))).collect::<Vec<_>>(),
                "more_items": (done.len() + left.len()).saturating_sub(done.len().min(LOG_ITEMS) + left.len().min(LOG_ITEMS)),
            })
        })
        .collect();
    let more = cleans.len() > start + shown.len();
    json!({
        "state": "ok",
        "cleans": shown,
        "more": more,
        "totals": {
            "this": totals_json(&aib_cleanlog::totals(&this, trash_has)),
            // another host's trash is not looked at from here: its trashed lines are not freed
            "others": totals_json(&aib_cleanlog::totals(&others, |_| false)),
        },
        "unreadable_lines": unreadable,
        // older files left unread (aib_cleanlog::READ_MAX): the totals are of what was read
        "cut": cut,
    })
}

/// `clean_log`, for the built-in page.
pub async fn log_act(body: Value) -> Response {
    let Some((days, before)) = asked_log(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_clean_log");
    };
    let Some((home, on)) = plugin_on() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    if !on {
        return refuse(StatusCode::CONFLICT, "plugin_off");
    }
    let got = tokio::task::spawn_blocking(move || {
        let now = secs(SystemTime::now());
        let since = if days == 0 {
            0
        } else {
            now.saturating_sub(days * 86_400)
        };
        let hosts = log_read(&home, since);
        let items: std::collections::HashSet<String> =
            trash_items(&trash_dir(&home)).into_iter().collect();
        log_answer(&hosts, before.as_deref(), &|n| items.contains(n))
    })
    .await;
    match got {
        Ok(v) => Json(v).into_response(),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "clean_log_failed"),
    }
}

// ---- the six-hour patrol (DESIGN-cleanlog-6770f-1128 r1 §三; 3e53b PRE-READ-cleanlog-patrol
// M2): what the scan would clean, and why the rest was left, written to the clean log. It asks the
// very scan the page asks (`scan_all`), judges nothing of its own, and moves and deletes nothing:
// scope B lists only (DECISION-autoclean-after-merge §五), its switches are not there yet. ----

/// How often the patrol looks ([`crate::timers::CLEAN_PATROL`]).
pub const PATROL_SECS: u64 = 6 * 3_600;
/// How often the patrol's timer looks whether [`PATROL_SECS`] have passed.
pub const PATROL_LOOK_SECS: u64 = 10 * 60;
/// The same item left for the same reason is written again a day later, not every six hours.
pub const PATROL_AGAIN_SECS: u64 = 86_400;
/// Who patrols.
pub const PATROL_BY: &str = "timer:clean_patrol";

static PATROLLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn patrol_file(home: &Path) -> PathBuf {
    home.join("state").join("disk-clean").join("patrol.json")
}

/// When the last patrol ran (`state/disk-clean/patrol.json`): a restart does not patrol again
/// before six hours have passed.
pub fn patrol_due(home: &Path, now: SystemTime) -> bool {
    let f = patrol_file(home);
    // a link in its place is not read (f163c N5, 3e53b REVIEW N1): due
    let plain = f.symlink_metadata().is_ok_and(|m| m.file_type().is_file());
    let at = plain
        .then(|| std::fs::read(&f).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("at").and_then(Value::as_u64));
    // a time after now (a clock set back, a file written by hand) is due, not never (f163c N3)
    let now = secs(now);
    at.is_none_or(|at| at > now || now - at >= PATROL_SECS)
}

/// One patrol: each candidate the scan finds is `listed` (`list_only`), each entry it left is
/// `skipped` with the scan's reason; an item written in the last day for the same result is not
/// written again (`seen`: path and result ⇒ when). The lines written.
pub fn patrol_once(
    home: &Path,
    rules: &[Rule],
    roots: &Roots,
    procs: Option<&[Proc]>,
    now: SystemTime,
    seen: &mut std::collections::HashMap<String, u64>,
) -> usize {
    let (cands, skips) = scan_all(rules, roots, procs, now);
    let event = aib_cleanlog::event_id(now);
    let at = secs(now);
    let mut lines = Vec::new();
    for c in &cands {
        let mut l = log_line(&event, at, "patrol", PATROL_BY, &c.path, c.why);
        l.result = "listed".into();
        l.reason = "list_only".into();
        l.bytes.estimated = c.bytes;
        lines.push(l);
    }
    for k in &skips {
        let Some(path) = &k.path else {
            continue;
        };
        let why = rules
            .iter()
            .find(|r| r.id == k.rule)
            .map_or("unknown", |r| r.why);
        let mut l = log_line(&event, at, "patrol", PATROL_BY, path, why);
        l.result = "skipped".into();
        l.reason = k.reason.into();
        lines.push(l);
    }
    let mut n = 0;
    for l in lines {
        let key = format!("{}\0{}\0{}", l.path, l.result, l.reason);
        if seen
            .get(&key)
            .is_some_and(|&t| at.saturating_sub(t) < PATROL_AGAIN_SECS)
        {
            continue;
        }
        if aib_cleanlog::append(home, &l).is_ok() {
            seen.insert(key, at);
            n += 1;
        }
    }
    seen.retain(|_, t| at.saturating_sub(*t) < PATROL_AGAIN_SECS);
    let f = patrol_file(home);
    let no_link_there = f
        .symlink_metadata()
        .ok()
        .is_none_or(|m| m.file_type().is_file());
    if no_link_above(&trash_dir(home)) && no_link_there {
        let _ = std::fs::write(&f, format!("{}\n", json!({"at": at})));
    }
    n
}

/// At server start and on each scan: while the disk-clean plugin is on, the patrol runs on
/// [`crate::timers::CLEAN_PATROL`]; off, no thread.
pub fn patrol_start(st: &AppState) {
    use std::sync::atomic::Ordering;
    let on = |h: &Path| crate::plugins_page::builtin_on(h, PLUGIN);
    let Some(home) = home_now() else {
        return;
    };
    if !on(&home) || PATROLLING.swap(true, Ordering::SeqCst) {
        return;
    }
    let sessions = st.sessions.clone();
    let spawned = std::thread::Builder::new()
        .name("aibd-clean-patrol".into())
        .spawn(move || {
            let op = crate::timers::CLEAN_PATROL.begin(None);
            let mut seen = std::collections::HashMap::new();
            // the timer looks every 10 minutes and patrols when six hours have passed since the
            // last one (patrol.json): the first patrol 10 minutes after start, and a restart
            // waits at most six hours and 10 minutes (f163c N1 N2)
            while op.tick() {
                let Some(home) = home_now().filter(|h| on(h)) else {
                    break;
                };
                let now = SystemTime::now();
                // 預覽試跑 (3e53b PRE-READ-pvtry-rejoin L1): no patrol line is written while dry
                if patrol_due(&home, now) && !crate::dryrun::on() {
                    let procs = procs_now();
                    let roots = Roots::here_with(&sessions);
                    let n = patrol_once(
                        &home,
                        &rules_here(),
                        &roots,
                        procs.as_deref(),
                        now,
                        &mut seen,
                    );
                    tracing::info!(lines = n, "clean patrol: listed");
                }
            }
            PATROLLING.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        PATROLLING.store(false, Ordering::SeqCst);
    }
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
            ..Roots::default()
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
                    "old_version"
                        | "download_cache"
                        | "app_cache"
                        | "log"
                        | "old_release"
                        | "build_cache"
                        | "old_bundle"
                ),
                "{}",
                r.id
            );
        }
        // Windows rules are asked of the OS's Known Folders, never the home folder's environment
        // (AIB's own folders are LocalAppData's, and the data folder the OS default gives)
        assert!(RULES
            .iter()
            .filter(|r| r.os == Os::Windows)
            .all(|r| matches!(
                r.root,
                Root::LocalAppData | Root::AibBin | Root::AibData | Root::Profile
            )));
        // AIB's own release rules: the same on both systems (DESIGN-diskclean-release §分工)
        let rel = |os| {
            RULES
                .iter()
                .filter(|r| r.os == os && matches!(r.keep, Keep::Release(_)))
                .map(|r| (r.id.trim_end_matches("-win"), r.root, r.parent, r.keep))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rel(Os::Mac),
            rel(Os::Windows),
            "reason: release_rules_one_platform"
        );
        assert_eq!(rel(Os::Mac).len(), 6);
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
        assert!(c[0].bytes >= 1000, "reason: size_not_counted");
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
            ..Proc::default()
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
            ..Proc::default()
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

    /// r4 N6 (f163c REVIEW-chain-r4): on Windows a drive or share written with `\\?\` is the
    /// same as without it
    #[cfg(windows)]
    #[test]
    fn a_verbatim_drive_path_is_in_the_same_folder() {
        assert!(
            under(
                Path::new(r"\\?\C:\Users\A\wt\target"),
                Path::new(r"C:\users\a\wt")
            ),
            "reason: verbatim_taken_as_other"
        );
        assert!(under(Path::new(r"C:\Users\A"), Path::new(r"\\?\c:\users")));
        assert!(!under(Path::new(r"D:\Users\A"), Path::new(r"C:\Users")));
    }

    /// N8 (f163c REVIEW-chain 1b78): a path is in a folder part by part, the letter case set
    /// aside (a seat typed `c:\users\…` works in `C:\Users\…`); a name that only starts the
    /// same is not in it
    #[test]
    fn a_path_is_in_a_folder_whatever_its_letter_case() {
        assert!(under(
            Path::new("/Users/Andy/wt/x/target"),
            Path::new("/users/andy/wt")
        ));
        assert!(under(Path::new("/a/b"), Path::new("/a/b")));
        assert!(
            !under(Path::new("/a/bc"), Path::new("/a/b")),
            "reason: prefix_taken"
        );
        assert!(!under(Path::new("/a"), Path::new("/a/b")));
        let proc = Proc {
            paths: vec![PathBuf::from("/Work/Tree/Target/debug/x")],
            ..Proc::default()
        };
        assert!(
            in_use(&[proc], Path::new("/work/tree/target")),
            "reason: case_missed"
        );
    }

    /// FI2 (3e53b PRE-READ-fileid L1 3): a program that runs, or the service entry, whose file is
    /// there but whose identity cannot be read ⇒ the class lists nothing, said as
    /// ident_unreadable; one whose file was taken away keeps nothing and blocks nothing
    #[cfg(unix)]
    #[test]
    fn a_kept_program_whose_identity_cannot_be_read_lists_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let b = Bin::new();
        put(&b.bin("aibd.bak-d"), 10);
        put(&b.bin("aibd.bak-z"), 10);
        let mut r = b.roots();
        r.rollback_ok = Some(vec![(b.bin("aibd.bak-z"), vec![9])]);
        // a folder that can be listed but not entered: what is in it cannot be looked at
        let shut = b.t.path().join("shut");
        mkdir(&shut);
        put(&shut.join("aibd"), 10);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let unread = std::fs::metadata(shut.join("aibd")).is_err();
        let hidden = Proc {
            exe: Some(shut.join("aibd")),
            ..Proc::default()
        };
        let (c, s) = scan_rule(
            &rel_rule("aib-old-build"),
            &r,
            Some(std::slice::from_ref(&hidden)),
            later(),
        );
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        if unread {
            // (a test run as root reads it anyway: then there is nothing to show here)
            assert!(c.is_empty(), "reason: unread_identity_listed {c:?}");
            assert_eq!(s.len(), 1);
            assert_eq!(s[0].reason, "ident_unreadable");
        }
        // the same for the service entry
        r.service = vec![shut.join("aibd")];
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), later());
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        if unread {
            assert!(c.is_empty(), "reason: unread_service_listed {c:?}");
            assert_eq!(s[0].reason, "ident_unreadable");
        }
        // a program whose file is gone: nothing to keep, the rest is listed
        r.service = Vec::new();
        let gone = Proc {
            exe: Some(b.t.path().join("gone").join("aibd")),
            ..Proc::default()
        };
        let (c, _) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[gone]), later());
        assert_eq!(names(&c), ["aibd.bak-d"], "reason: gone_program_blocks");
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
            matches!(&done[0], Done::Moved { bytes, .. } if *bytes >= 1000),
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
        // the size is what the item takes on disk (F2: blocks, not lengths), at least its bytes
        let (n, bytes) = trash_count(&trash);
        assert_eq!((n, bytes), (1, size_of(&items[0].path())));
        assert!(
            bytes
                >= 1000
                    + std::fs::metadata(items[0].path().join("item.json"))
                        .unwrap()
                        .len()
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
            ..Proc::default()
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

    /// The plan's own look at C4. `apply` as a whole cannot tell this look from the one right
    /// before the move (either alone answers "changed"), so each has a test of its own.
    #[cfg(unix)]
    #[test]
    fn the_plan_does_not_take_an_entry_replaced_after_the_scan() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        let p = versions(t.path()).join("2.0.1");
        std::fs::rename(&p, t.path().join("kept-old")).unwrap();
        put(&p, 1000);
        let plan = plan_apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            later(),
        );
        assert_eq!(
            plan,
            vec![Planned::Skip {
                id: "c_0".into(),
                reason: "changed"
            }],
            "reason: replaced_entry_planned"
        );
    }

    /// The look right before the move: the entry is swapped after the plan said "move".
    #[cfg(unix)]
    #[test]
    fn an_entry_replaced_after_the_plan_is_not_moved() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        let plan = plan_apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            later(),
        );
        assert!(matches!(plan[0], Planned::Move { .. }), "{plan:?}");
        let p = versions(t.path()).join("2.0.1");
        std::fs::rename(&p, t.path().join("kept-old")).unwrap();
        put(&p, 1000);
        let trash = t.path().join("aib/trash");
        let done = run_apply(&scan, &plan, &trash, later());
        assert_eq!(
            done,
            vec![Done::Skipped {
                id: "c_0".into(),
                reason: "changed"
            }],
            "reason: replaced_entry_moved_after_plan"
        );
        assert!(p.exists());
        assert!(t.path().join("kept-old").exists());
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
        let gone = size_of(&trash.join(format!("{old}-c_a-0")));
        assert!(gone >= 4);
        assert_eq!(
            purge(&trash, PURGE_SECS, now),
            (1, gone),
            "reason: purge_age"
        );
        assert!(
            trash.join(format!("{}-c_b-0", secs(now))).exists(),
            "reason: fresh_item_purged"
        );
        // what the disk gives back, not the 6 bytes written (lin APFS: 4096; 17088 lin gate)
        let fresh = size_of(&trash.join(format!("{}-c_b-0", secs(now))));
        assert!(fresh >= 6);
        assert_eq!(purge(&trash, 0, now), (1, fresh));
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
        let gone = size_of(&trash.join(&a));
        assert!(gone >= 4);
        assert_eq!(purge_some(&trash, 0, now, Some(&named)), (1, gone));
        assert!(!trash.join(&a).exists());
        assert!(
            trash.join(&b).join("moved/f").exists(),
            "reason: item_moved_in_after_the_window_deleted"
        );
        assert!(trash.join("README").exists());
    }

    /// #7 (f163c AUDIT-empty-finger-f163c-1128; ebab8 11-28 #8): ids naming no row of the scan are
    /// nothing to move: 200 nothing before the card, the owner's check and any move.
    #[test]
    fn ids_naming_no_row_of_the_scan_ask_nothing() {
        let c = Cand {
            rule: "claude-old",
            why: "old_version",
            path: PathBuf::from("/h/v/0"),
            bytes: 1,
            ident: Ident {
                a: 0,
                b: 0,
                dir: true,
            },
        };
        let scan = Scan {
            id: "cs_1".into(),
            at: 0,
            rows: vec![("c_0".into(), c)],
        };
        assert_eq!(
            known_ids(&scan, &["c_9".into(), "c_8".into()]),
            0,
            "reason: unknown_id_counted"
        );
        assert_eq!(known_ids(&scan, &["c_9".into(), "c_0".into()]), 1);
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src
            .find("pub async fn apply_act(")
            .expect("reason: act_moved");
        let act = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let nothing = act
            .find("if known_ids(&scan, &ids) == 0 {\n        return crate::repos::nothing_to_do(\"nothing_to_clean\");")
            .expect("reason: no_row_not_nothing");
        for later in ["apply_ask(", "asked_shown(", "approved_for(", "apply("] {
            assert!(
                act[nothing..].contains(later),
                "reason: nothing_after_{later}"
            );
        }
        assert_eq!(
            crate::repos::nothing_body("nothing_to_clean"),
            json!({"done": true, "nothing": true, "reason": "nothing_to_clean"}),
            "reason: nothing_shape"
        );
    }

    #[test]
    fn an_empty_trash_is_refused_before_the_card_and_the_fingerprint() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("state/disk-clean/trash");
        // no trash folder yet, then a trash holding only a file that is no item
        assert_eq!(empty_refusal(&trash_items(&trash)), Some("trash_empty"));
        put(&trash.join("README"), 1);
        assert_eq!(
            empty_refusal(&trash_items(&trash)),
            Some("trash_empty"),
            "reason: empty_trash_asks_the_fingerprint"
        );
        put(&trash.join("1-c_a-0/moved/f"), 4);
        assert_eq!(
            empty_refusal(&trash_items(&trash)),
            None,
            "reason: item_refused"
        );
        // clean_empty answers it 200 nothing before the 202 card, the owner's check and any delete
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src
            .find("pub async fn empty_act(")
            .expect("reason: act_moved");
        let act = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let refused = act
            .find("if let Some(why) = empty_refusal(&listed) {\n        return crate::repos::nothing_to_do(why);")
            .expect("reason: trash_empty_not_nothing");
        for later in [
            "empty_ask(",
            "asked_shown(",
            "approved_for(",
            "purge_items(",
        ] {
            assert!(
                refused < act.find(later).expect("later"),
                "reason: trash_empty_after_{later}"
            );
        }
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
        assert!(answered < act.find("purge_items(").expect("purge"));
        // the count the scan and apply show is the items the window lists
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("trash");
        put(&trash.join("1-c_a-0/moved/f"), 4);
        put(&trash.join("README"), 1);
        // the README (no item) adds nothing: the count is the one item's size on disk
        let item = size_of(&trash.join("1-c_a-0"));
        assert!(item >= 4);
        assert_eq!(trash_count(&trash), (1, item), "reason: non_item_counted");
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
                b: n.into(),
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
        // what the item takes on disk (ondisk F2), which is a whole block and not its 5 bytes
        let held = size_of(&trash.join(format!("{old}-c_z-0")));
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
        assert_eq!(would["purge"][0]["bytes"], held);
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
        assert_eq!(purge_run(&trash, &purge_list), purge_list);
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
        let held = size_of(&trash.join(&a)); // on disk (ondisk F2), not the 4 bytes written
        let named = trash_items(&trash);
        let plan = purge_plan(&trash, 0, now, Some(&named));
        assert!(trash.join(&a).exists(), "reason: plan_deleted");
        assert_eq!(empty_would(&plan)["delete"][0]["item"], json!(a));
        let b = format!("{}-c_b-1", secs(now));
        put(&trash.join(&b).join("moved/f"), 6);
        assert_eq!(plan, vec![(a.clone(), held)]);
        assert_eq!(purge_run(&trash, &plan), vec![(a.clone(), held)]);
        assert!(trash.join(&b).exists(), "reason: run_beyond_the_plan");
        // a name that is not a trash item of this module is never deleted by a plan
        put(&t.path().join("state/keep"), 1);
        assert!(purge_run(&trash, &[("../../keep".into(), 1)]).is_empty());
        assert!(t.path().join("state/keep").exists());
    }

    /// 預覽試跑 (3e53b PRE-READ-pvtry-rejoin L1): while dry a scan deletes no old trash (it only
    /// keeps its plan) and the patrol writes no line; off, the scan purges as before.
    #[test]
    fn a_scan_deletes_no_trash_while_dry() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = t.path().join("state/disk-clean/trash");
        let now = SystemTime::now();
        let old = format!("{}-c_a-0", secs(now) - PURGE_SECS - 1);
        put(&trash.join(&old).join("moved/f"), 4);
        let held = size_of(&trash.join(&old)); // on disk (ondisk F2), not the 4 bytes written
        assert!(
            scan_purged(&trash, now, true).is_empty(),
            "reason: dry_scan_purged"
        );
        assert!(trash.join(&old).exists(), "reason: dry_scan_deleted");
        assert_eq!(scan_purged(&trash, now, false), vec![(old.clone(), held)]);
        assert!(!trash.join(&old).exists(), "reason: scan_kept_old_trash");
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src.find("pub fn patrol_start(").expect("patrol");
        let patrol = &src[at..at + src[at..].find("\n}\n").expect("end")];
        assert!(
            patrol.contains(concat!(
                "if patrol_due(&home, now) && !crate::",
                "dryrun::on() {"
            )),
            "reason: patrol_writes_while_dry"
        );
    }

    /// DC20 (3e53b PRE-READ-dev-big M1 c): with a build cache among them, the window and the card
    /// name the first five full paths and say they were told by cargo's marks.
    #[test]
    fn the_window_names_build_caches_full_paths_and_how_they_were_told() {
        let mk = |n: u64| Cand {
            rule: "dev-build",
            why: crate::disk_clean_dev::BUILD_WHY,
            path: PathBuf::from(format!("/h/wt/p{n}/target")),
            bytes: 1_048_576,
            ident: Ident {
                a: n,
                b: n.into(),
                dir: true,
            },
        };
        let scan = Scan {
            id: "cs_1".into(),
            at: 0,
            rows: (0..7).map(|n| (format!("c_{n}"), mk(n))).collect(),
        };
        let ids: Vec<String> = (0..7).map(|n| format!("c_{n}")).collect();
        let a = apply_ask(&scan, &ids, "page:x".into());
        assert!(a.resource.contains("/h/wt/p4/target") && !a.resource.contains("/h/wt/p5/"));
        assert!(a.resource.contains("另 2 條"));
        assert!(
            a.resource.contains("依 cargo 留下的標記判斷"),
            "{}",
            a.resource
        );
        let s = apply_shown(&scan, &ids).to_string();
        assert!(
            s.contains("/h/wt/p4/target") && s.contains("依 cargo 留下的標記判斷"),
            "{s}"
        );
        assert!(!s.contains("安全"));
    }

    // ---- AIB's own release leftovers (3e53b PRE-READ-diskclean-release RL1–RL15) ----

    fn aged(p: &Path, secs_ago: u64) {
        let f = std::fs::File::options().write(true).open(p).expect("open");
        f.set_modified(SystemTime::now() - std::time::Duration::from_secs(secs_ago))
            .expect("mtime");
    }

    fn rel_rule(id: &str) -> Rule {
        rule(id)
    }

    fn names(c: &[Cand]) -> Vec<String> {
        let mut v: Vec<String> = c
            .iter()
            .map(|c| c.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// N1: only the three shapes, never the updater's own `.prev`, never `aibd*` at large
    #[test]
    fn only_the_three_shapes_of_a_kept_build_are_ours() {
        let st = "aibd";
        for yes in [
            "aibd.bak-1127-preview8",
            "aibd.prev-pv8-1122",
            "aibd.bak-sha-2e4b2e26",
        ] {
            assert!(backup_name(yes, st), "{yes}");
        }
        assert!(staged_name("aibd.official-preview8-staged", st));
        for no in [
            "aibd",
            "aibd.prev",
            "aibd.bak-",
            "aibd.sqlite",
            "aibd.sqlite-wal",
            "aibd-staged",
            "aibd.-staged",
            "aibdx.bak-1",
            "aib",
            "aibd.exe.new",
        ] {
            assert!(
                !backup_name(no, st) && !staged_name(no, st),
                "reason: not_ours_matched {no}"
            );
        }
        assert!(
            !staged_name("aibd.bak-x-staged", st),
            "a backup is not staged too"
        );
        assert!(backup_name("aibd.exe.bak-1", "aibd.exe"));
        assert!(!backup_name("aibd.exe.prev", "aibd.exe"));
        assert_eq!(
            digits("install-backup-bak-preview7-local-1122-0333"),
            [7, 1122, 333]
        );
        assert_eq!(digits("0.1.61-preview.8"), [0, 1, 61, 8]);
    }

    struct Bin {
        t: tempfile::TempDir,
    }

    impl Bin {
        fn new() -> Self {
            let t = tempfile::tempdir().expect("tmp");
            mkdir(&t.path().join("bin"));
            mkdir(&t.path().join("data").join(crate::preview::DIR));
            Bin { t }
        }
        fn bin(&self, n: &str) -> PathBuf {
            self.t.path().join("bin").join(n)
        }
        fn data(&self, n: &str) -> PathBuf {
            self.t.path().join("data").join(n)
        }
        fn roots(&self) -> Roots {
            Roots {
                aib_bin: Some(self.t.path().join("bin")),
                aib_data: Some(self.t.path().join("data")),
                rollback_ok: Some(Vec::new()),
                previews_live: Some(Vec::new()),
                ..Roots::default()
            }
        }
    }

    /// ebab8 11-28 10:37: a scan's signature checks are kept by content: the same build asks
    /// the platform once, a build written over asks again, a no is kept, no answer never, and
    /// the requirement is part of the question
    #[test]
    fn a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept() {
        use crate::install::update::Codesign as _;
        struct Counted {
            asked: std::sync::Mutex<Vec<String>>,
        }
        impl crate::install::update::Codesign for Counted {
            fn requirement_of(&self, p: &Path) -> Result<Option<String>, String> {
                let n = p.file_name().unwrap().to_string_lossy();
                self.asked.lock().unwrap().push(format!("req {n}"));
                Ok(Some("anchor apple generic".into()))
            }
            fn verify(&self, p: &Path, _: &str) -> Result<(), String> {
                let n = p.file_name().unwrap().to_string_lossy().into_owned();
                self.asked.lock().unwrap().push(n.clone());
                match n.as_str() {
                    "ok" => Ok(()),
                    "slow" => Err(crate::install::update::NO_ANSWER.into()),
                    _ => Err("codesign -v rc 3".into()),
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        let at = |n: &str| d.path().join(n);
        for n in ["ok", "slow", "bad", "own"] {
            std::fs::write(at(n), n).unwrap();
        }
        let fake = Counted {
            asked: std::sync::Mutex::new(Vec::new()),
        };
        let cs = Kept(&fake);
        let req = "anchor apple generic";
        for _ in 0..2 {
            assert_eq!(cs.verify(&at("ok"), req), Ok(()));
            assert!(cs.verify(&at("bad"), req).is_err());
            assert!(cs.verify(&at("slow"), req).is_err());
            assert_eq!(cs.requirement_of(&at("own")), Ok(Some(req.into())));
        }
        let asked = fake.asked.lock().unwrap().clone();
        assert_eq!(
            asked,
            ["ok", "bad", "slow", "req own", "slow"],
            "reason: asked_again_or_no_answer_kept"
        );
        // written over in place, same size: its content is the key
        std::fs::write(at("ok"), "ko").unwrap();
        std::fs::write(at("own"), "nwo").unwrap();
        assert_eq!(cs.verify(&at("ok"), req), Ok(()));
        assert!(cs.requirement_of(&at("own")).is_ok());
        let asked = fake.asked.lock().unwrap().clone();
        assert_eq!(asked[5..], ["ok", "req own"], "reason: changed_build_kept");
        assert_eq!(cs.verify(&at("ok"), "anchor apple"), Ok(()));
        assert_eq!(
            fake.asked.lock().unwrap().len(),
            8,
            "reason: requirement_not_in_question"
        );
        // the scan goes through it, and the platform's check is bounded and killed with its group
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap();
        assert!(code.contains("rollback_ok_in(bin, own, &Kept(&*cs), &|p| std::fs::read(p).ok())"));
        let mac = include_str!("platform/macos_codesign.rs").replace("\r\n", "\n");
        for want in [
            "c.args(args).env_clear().process_group(0);",
            "aib_sys::background::foreground_child(&mut c);",
            "match crate::gh_view::run_timed(c, &crate::timers::CODESIGN_WAIT, None) {",
            "(None, _) => Err(NO_ANSWER.to_owned()),",
        ] {
            assert!(mac.contains(want), "reason: codesign_unbounded {want}");
        }
        assert!(
            !mac.contains(".output()"),
            "reason: codesign_unbounded output"
        );
    }

    /// ebab8 11-28 10:37: on Windows no build kept for a rollback is listed, whatever is known
    /// of them, and the reason says it is Windows; the Mac class says its own
    #[test]
    fn a_backup_on_windows_is_never_listed_and_says_why() {
        let b = Bin::new();
        let st = exe_stem();
        for n in ["bak-1", "bak-2", "bak-3"] {
            put(&b.bin(&format!("{st}.{n}")), 10);
        }
        let mut r = b.roots();
        let now = SystemTime::now();
        for ok in [
            Some(vec![(b.bin(&format!("{st}.bak-3")), vec![3])]),
            Some(Vec::new()),
            None,
        ] {
            r.rollback_ok = ok;
            let win = *RULES
                .iter()
                .find(|r| r.id == "aib-old-build-win" && r.os == Os::Windows)
                .expect("rule");
            let (c, s) = scan_rule(&win, &r, Some(&[]), now);
            assert!(c.is_empty(), "reason: windows_backup_listed");
            let why: Vec<&str> = s.iter().map(|s| s.reason).collect();
            assert_eq!(
                why,
                ["rollback_not_checked_on_windows"],
                "reason: windows_reason"
            );
        }
        r.rollback_ok = Some(Vec::new());
        let (_, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), now);
        assert_eq!(s[0].reason, "no_rollback_verified");
    }

    /// RL1–RL4 (M1): what runs, this aibd under another name (a hard link), what the service
    /// entry starts: kept by identity; a service entry moved elsewhere keeps what runs anyway
    #[cfg(unix)]
    #[test]
    fn what_runs_or_the_service_starts_is_never_listed() {
        let b = Bin::new();
        for n in [
            "aibd",
            "aibd.bak-b",
            "aibd.prev-c",
            "aibd.bak-d",
            "aibd.bak-z",
        ] {
            put(&b.bin(n), 10);
        }
        std::fs::hard_link(b.bin("aibd"), b.bin("aibd.bak-a")).expect("link");
        let mut r = b.roots();
        r.own_exe = Some(b.bin("aibd"));
        r.service = vec![b.bin("aibd.bak-b")];
        // only z can roll back (so nothing else is kept by M2)
        r.rollback_ok = Some(vec![(b.bin("aibd.bak-z"), vec![9])]);
        let running = Proc {
            exe: Some(b.bin("aibd.prev-c")),
            ..Proc::default()
        };
        let (c, s) = scan_rule(
            &rel_rule("aib-old-build"),
            &r,
            Some(std::slice::from_ref(&running)),
            later(),
        );
        assert_eq!(names(&c), ["aibd.bak-d"], "reason: kept_build_listed {s:?}");
        let mut why = reasons(&s);
        why.sort();
        assert_eq!(
            why,
            [
                ("aibd.bak-a".to_string(), "running"),
                ("aibd.bak-b".to_string(), "service"),
                ("aibd.bak-z".to_string(), "rollback_newest"),
                ("aibd.prev-c".to_string(), "running"),
            ]
        );
        // RL3: the service entry made to name something else: what runs is still kept
        r.service = vec![PathBuf::from("/nonexistent/aibd")];
        let (c, _) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[running]), later());
        assert_eq!(
            names(&c),
            ["aibd.bak-b", "aibd.bak-d"],
            "reason: running_listed"
        );
        // the program itself is never one of ours
        assert!(!c.iter().any(|c| c.path == b.bin("aibd")));
    }

    /// RL5: processes that cannot be read ⇒ the class lists nothing
    #[test]
    fn unread_processes_list_no_kept_build() {
        let b = Bin::new();
        put(&b.bin("aibd.bak-d"), 10);
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &b.roots(), None, later());
        assert!(c.is_empty(), "reason: listed_without_processes");
        assert_eq!(s[0].reason, "procs_unreadable");
    }

    /// RL6 / RL7 (M2): only a build that can roll back counts as the one kept; a newer-looking
    /// one that cannot is listed; none that can ⇒ nothing; not checkable ⇒ nothing
    #[cfg(unix)]
    #[test]
    fn the_kept_build_is_one_that_can_roll_back() {
        let b = Bin::new();
        for n in ["aibd.bak-old", "aibd.bak-real", "aibd.bak-fake"] {
            put(&b.bin(n), 10);
        }
        aged(&b.bin("aibd.bak-old"), 30 * 86_400);
        aged(&b.bin("aibd.bak-real"), 20 * 86_400);
        aged(&b.bin("aibd.bak-fake"), 2 * 86_400);
        let mut r = b.roots();
        r.rollback_ok = Some(vec![
            (b.bin("aibd.bak-old"), vec![0, 1, 60]),
            (b.bin("aibd.bak-real"), vec![0, 1, 61]),
        ]);
        let now = SystemTime::now();
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), now);
        assert_eq!(
            names(&c),
            ["aibd.bak-fake", "aibd.bak-old"],
            "reason: fake_newest_kept {s:?}"
        );
        assert_eq!(
            reasons(&s),
            [("aibd.bak-real".to_string(), "rollback_newest")]
        );
        r.rollback_ok = Some(Vec::new());
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), now);
        assert!(c.is_empty(), "reason: no_rollback_listed");
        assert_eq!(s[0].reason, "no_rollback_verified");
        // signed builds elsewhere only: none here can roll back
        r.rollback_ok = Some(vec![(PathBuf::from("/elsewhere/aibd.bak-x"), vec![9])]);
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), now);
        assert!(c.is_empty(), "reason: none_here_can_roll_back_listed");
        assert_eq!(s[0].reason, "no_rollback_verified");
        r.rollback_ok = None;
        let (c, s) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), now);
        assert!(c.is_empty());
        assert_eq!(s[0].reason, "rollback_unknown");
    }

    struct FakeSign {
        asked: std::sync::Mutex<Vec<PathBuf>>,
        requirement: Option<String>,
    }

    impl crate::install::update::Codesign for FakeSign {
        fn requirement_of(&self, p: &Path) -> Result<Option<String>, String> {
            self.asked.lock().unwrap().push(p.to_path_buf());
            Ok(self.requirement.clone())
        }
        fn verify(&self, p: &Path, _: &str) -> Result<(), String> {
            self.asked.lock().unwrap().push(p.to_path_buf());
            if p.to_string_lossy().contains("unsigned") {
                Err("no".into())
            } else {
                Ok(())
            }
        }
    }

    /// RL8 (M2): the backups are checked by signature and their version read from their bytes;
    /// nothing is run (no program is started from this module), an ad-hoc build checks nothing
    #[test]
    fn a_kept_build_is_checked_and_read_never_run() {
        let b = Bin::new();
        let mark = |v: &str| {
            let mut m = crate::install::update::MARK_HEAD.to_vec();
            m.extend_from_slice(crate::install::update::MARK_TAIL);
            m.extend_from_slice(v.as_bytes());
            m.push(crate::install::update::MARK_END);
            m
        };
        let st = exe_stem();
        std::fs::write(b.bin(st), b"x").unwrap();
        std::fs::write(b.bin(&format!("{st}.bak-1")), mark("0.1.61-preview.8")).unwrap();
        std::fs::write(b.bin(&format!("{st}.bak-unsigned")), mark("0.1.99")).unwrap();
        std::fs::write(b.bin(&format!("{st}.other")), b"x").unwrap();
        let cs = FakeSign {
            asked: std::sync::Mutex::new(Vec::new()),
            requirement: Some("anchor apple generic".into()),
        };
        let got = rollback_ok_in(&b.t.path().join("bin"), &b.bin(st), &cs, &|p| {
            std::fs::read(p).ok()
        })
        .unwrap();
        assert_eq!(got, [(b.bin(&format!("{st}.bak-1")), vec![0, 1, 61, 8])]);
        let mut asked = cs.asked.lock().unwrap().clone();
        asked.sort();
        let mut want = vec![
            b.bin(st),
            b.bin(&format!("{st}.bak-1")),
            b.bin(&format!("{st}.bak-unsigned")),
        ];
        want.sort();
        assert_eq!(asked, want, "reason: checked_something_else");
        let adhoc = FakeSign {
            asked: std::sync::Mutex::new(Vec::new()),
            requirement: None,
        };
        assert_eq!(
            rollback_ok_in(&b.t.path().join("bin"), &b.bin(st), &adhoc, &|_| None),
            None,
            "reason: adhoc_build_checked"
        );
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap();
        assert!(
            !code.contains("Command::new"),
            "reason: disk_clean_runs_a_program"
        );
    }

    /// 9ad07 12-15 q_18332456: a delivered bundle or build past seven days is listed; a newer
    /// one, another kind of entry, the `.sha256` beside a build and the newest two
    /// `aibd-before-*` are not, nor a build that by its content is the installed one, a listed
    /// preview's or a running one; a preview list that cannot be read lists no build
    #[cfg(unix)]
    #[test]
    fn a_delivered_bundle_or_build_is_listed_after_seven_days_and_never_one_in_use() {
        let b = Bin::new();
        let home = b.t.path().join("home");
        let wt = home.join(DELIVERED_DIR);
        let builds = wt.join(DELIVERED_BUILDS);
        let file = |p: &Path, bytes: &[u8], ago: u64| {
            mkdir(p.parent().unwrap());
            std::fs::write(p, bytes).unwrap();
            aged(p, ago);
        };
        let week = DELIVERED_SECS + 3_600;
        file(&wt.join("x-18992-aaa.bundle"), b"b1", week);
        file(&wt.join("new.bundle"), b"b2", DELIVERED_SECS - 3_600);
        file(&wt.join("notes.md"), b"n", week);
        file(&wt.join(".bundle"), b"n", week);
        mkdir(&wt.join("dir.bundle"));
        file(&builds.join("aibd-r40-old"), b"old build", week);
        file(&builds.join("aibd-r40-old.sha256"), b"h", week);
        file(
            &builds.join("aibd-r40-new"),
            b"new build",
            DELIVERED_SECS - 3_600,
        );
        file(&builds.join("aibd-r40-installed"), b"installed build", week);
        file(&builds.join("aibd-r40-preview"), b"preview build", week);
        file(&builds.join("aibd-r40-running"), b"running build", week);
        // kept: the newest two by name (u, s) and the newest two by time (q, u); p listed
        file(&builds.join("aibd-before-r40p-1"), b"before 0", week + 400);
        file(
            &builds.join("aibd-before-r40q-164934"),
            b"before 1",
            week + 100,
        );
        file(
            &builds.join("aibd-before-r40s-202512"),
            b"before 2",
            week + 300,
        );
        file(
            &builds.join("aibd-before-r40u-1797346820"),
            b"before 3",
            week + 200,
        );
        file(&builds.join("VERSION.before-r40q-164934"), b"v", week);
        file(&b.bin("aibd"), b"installed build", 0);
        file(
            &b.data(crate::preview::DIR).join("pv_live").join("aibd"),
            b"preview build",
            0,
        );
        file(&home.join("run").join("aibd"), b"running build", 0);
        let running = Proc {
            exe: Some(home.join("run").join("aibd")),
            ..Proc::default()
        };
        let mut r = b.roots();
        r.home = Some(home.clone());
        r.previews_live = Some(vec!["pv_live".into()]);
        let now = SystemTime::now();
        let (c, s) = scan_rule(&rule("dev-old-bundle"), &r, Some(&[]), now);
        assert_eq!(
            names(&c),
            ["x-18992-aaa.bundle"],
            "reason: bundle_rule {s:?}"
        );
        assert_eq!(
            reasons(&s),
            [("new.bundle".to_string(), "recent")],
            "reason: new_bundle_listed"
        );
        let procs = [running];
        let (c, s) = scan_rule(&rule("dev-delivered-build"), &r, Some(&procs), now);
        assert_eq!(
            names(&c),
            ["aibd-before-r40p-1", "aibd-r40-old"],
            "reason: delivered_rule {s:?}"
        );
        let mut why = reasons(&s);
        why.sort();
        let want: Vec<(String, &str)> = [
            ("aibd-before-r40q-164934", "rollback_newest"),
            ("aibd-before-r40s-202512", "rollback_newest"),
            ("aibd-before-r40u-1797346820", "rollback_newest"),
            ("aibd-r40-installed", "running"),
            ("aibd-r40-new", "recent"),
            ("aibd-r40-preview", "running"),
            ("aibd-r40-running", "running"),
        ]
        .iter()
        .map(|(n, w)| (n.to_string(), *w))
        .collect();
        assert_eq!(why, want, "reason: build_in_use_listed");
        r.previews_live = None;
        let (c, s) = scan_rule(&rule("dev-delivered-build"), &r, Some(&procs), now);
        assert!(c.is_empty(), "reason: unread_previews_listed");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].reason, "in_use_unread");
        // the bundles do not wait on the previews
        let (c, _) = scan_rule(&rule("dev-old-bundle"), &r, Some(&procs), now);
        assert_eq!(names(&c), ["x-18992-aaa.bundle"]);
    }

    /// RL9 / RL10 (M3): a preview is kept while it is listed (and not retired) or anything runs
    /// in its folder; off the list and idle ⇒ listed; a list that cannot be read ⇒ nothing
    #[test]
    fn a_preview_is_listed_only_off_the_list_and_idle() {
        let b = Bin::new();
        let pv = b.data(crate::preview::DIR);
        for id in ["pv_live", "pv_busy", "pv_gone", "pv_old"] {
            put(&pv.join(id).join("aibd"), 10);
        }
        put(&pv.join("stray-file"), 1);
        let mut r = b.roots();
        r.previews_live = Some(vec!["pv_live".into()]);
        let busy = Proc {
            paths: vec![pv.join("pv_busy").join("data")],
            exe: Some(pv.join("pv_busy").join("aibd")),
            ..Proc::default()
        };
        let (c, s) = scan_rule(&rel_rule("aib-preview-ended"), &r, Some(&[busy]), later());
        assert_eq!(
            names(&c),
            ["pv_gone", "pv_old"],
            "reason: running_preview_listed {s:?}"
        );
        let mut why = reasons(&s);
        why.sort();
        assert_eq!(
            why,
            [
                ("pv_busy".to_string(), "in_use"),
                ("pv_live".to_string(), "listed")
            ]
        );
        r.previews_live = None;
        let (c, s) = scan_rule(&rel_rule("aib-preview-ended"), &r, Some(&[]), later());
        assert!(c.is_empty(), "reason: unread_list_listed");
        assert_eq!(s[0].reason, "previews_unreadable");
        // the list read: retired ones are not live
        std::fs::write(
            b.data(crate::preview::REGISTRY),
            br#"{"previews":[{"id":"pv_live","retired":false},{"id":"pv_old","retired":true}]}"#,
        )
        .unwrap();
        assert_eq!(
            previews_live(&b.t.path().join("data")),
            Some(vec!["pv_live".to_string()])
        );
        std::fs::write(b.data(crate::preview::REGISTRY), b"{").unwrap();
        assert_eq!(previews_live(&b.t.path().join("data")), None);
    }

    /// RL11 (L2): a staged build is never listed while an update runs, nor within its hour
    #[test]
    fn a_staged_build_waits_for_the_update_and_its_hour() {
        let b = Bin::new();
        put(&b.bin(&format!("{}.official-staged", exe_stem())), 10);
        let mut r = b.roots();
        let (c, _) = scan_rule(&rel_rule("aib-staged"), &r, Some(&[]), later());
        assert_eq!(c.len(), 1, "reason: old_staged_kept");
        let (c, s) = scan_rule(&rel_rule("aib-staged"), &r, Some(&[]), SystemTime::now());
        assert!(c.is_empty(), "reason: new_staged_listed");
        assert_eq!(s[0].reason, "recent");
        r.update_running = true;
        let (c, s) = scan_rule(&rel_rule("aib-staged"), &r, Some(&[]), later());
        assert!(c.is_empty(), "reason: staged_listed_under_update");
        assert_eq!(s[0].reason, "update_running");
    }

    /// RL12 (L1): the newest by name and the newest by time are both kept
    #[test]
    fn the_newest_by_name_and_by_time_are_both_kept() {
        let b = Bin::new();
        for (n, ago) in [
            ("install-backup-1122", 10u64),
            ("install-backup-1118", 1),
            ("install-backup-1001", 20),
            ("web.off-1118", 3),
            ("web.off-1001", 9),
        ] {
            put(&b.data(n), 10);
            aged(&b.data(n), ago * 86_400);
        }
        let r = b.roots();
        let now = SystemTime::now();
        let (c, s) = scan_rule(&rel_rule("aib-install-backup"), &r, Some(&[]), now);
        assert_eq!(
            names(&c),
            ["install-backup-1001"],
            "reason: newest_listed {s:?}"
        );
        let mut why = reasons(&s);
        why.sort();
        assert_eq!(
            why,
            [
                ("install-backup-1118".to_string(), "newest"),
                ("install-backup-1122".to_string(), "newest")
            ]
        );
        let (c, _) = scan_rule(&rel_rule("aib-web-off"), &r, Some(&[]), now);
        assert_eq!(names(&c), ["web.off-1001"]);
    }

    /// rule 5: a preview's pairing logs older than a day
    #[test]
    fn a_previews_old_pairing_logs_are_listed() {
        let b = Bin::new();
        let pv = b.data(crate::preview::DIR).join("pv_live");
        for (n, ago) in [
            ("ctlweb-1.log", 2 * 86_400u64),
            ("ctlweb-2.log", 7_200),
            ("aibd.log", 9 * 86_400),
        ] {
            put(&pv.join(n), 10);
            aged(&pv.join(n), ago);
        }
        let (c, s) = scan_rule(
            &rel_rule("aib-preview-log"),
            &b.roots(),
            Some(&[]),
            SystemTime::now(),
        );
        assert_eq!(
            names(&c),
            ["ctlweb-1.log"],
            "reason: young_or_other_log_listed {s:?}"
        );
        assert_eq!(reasons(&s), [("ctlweb-2.log".to_string(), "recent")]);
    }

    /// RL15: at the move, a listed build that has become what runs is not moved
    #[cfg(unix)]
    #[test]
    fn a_build_that_runs_by_the_move_is_not_moved() {
        let b = Bin::new();
        put(&b.bin("aibd.bak-d"), 10);
        put(&b.bin("aibd.bak-z"), 10);
        let mut r = b.roots();
        r.rollback_ok = Some(vec![(b.bin("aibd.bak-z"), vec![9])]);
        let (c, _) = scan_rule(&rel_rule("aib-old-build"), &r, Some(&[]), later());
        assert_eq!(names(&c), ["aibd.bak-d"]);
        let scan = Scan {
            id: "cs_1".into(),
            at: secs(later()),
            rows: vec![("c_1".into(), c[0].clone())],
        };
        let now_runs = Proc {
            exe: Some(b.bin("aibd.bak-d")),
            ..Proc::default()
        };
        let trash = b.t.path().join("trash");
        let done = apply(
            &scan,
            &["c_1".into()],
            &[rel_rule("aib-old-build")],
            &r,
            Some(&[now_runs]),
            &trash,
            later(),
        );
        assert_eq!(
            done,
            [Done::Skipped {
                id: "c_1".into(),
                reason: "running"
            }],
            "reason: running_build_moved"
        );
        assert!(b.bin("aibd.bak-d").exists());
    }

    // ---- the clean log (DESIGN-cleanlog-6770f-1128 r1) ----

    /// CL: a clean writes each moved item (`trashed`, its trash item) and each one left
    /// (`skipped`, its reason) under one event; the answer shows it in the trash, then freed once
    /// the trash is emptied (not twice: CL10), and an id the scan never had names no path.
    #[cfg(unix)]
    #[test]
    fn a_clean_and_an_emptying_are_logged_and_counted_once() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let scan = scan_of(t.path(), &rules);
        let trash = trash_dir(t.path());
        let mut done = apply(
            &scan,
            &["c_0".into()],
            &rules,
            &roots(t.path()),
            Some(&[]),
            &trash,
            later(),
        );
        done.push(Done::Skipped {
            id: "c_0".into(),
            reason: "in_use",
        });
        done.push(Done::Skipped {
            id: "c_nope".into(),
            reason: "unknown_id",
        });
        log_applied(t.path(), "page:00ff", &scan, &done, later());
        let r = aib_cleanlog::read(t.path(), 0);
        assert_eq!(r.unreadable, 0);
        let results: Vec<_> = r
            .lines
            .iter()
            .map(|l| (l.result.as_str(), l.reason.as_str()))
            .collect();
        assert_eq!(results.len(), 2, "reason: unknown_id_written {results:?}");
        assert!(results.contains(&("trashed", "")) && results.contains(&("skipped", "in_use")));
        let moved = r
            .lines
            .iter()
            .find(|l| l.result == "trashed")
            .expect("moved");
        assert_eq!(
            moved.path,
            versions(t.path()).join("2.0.1").to_string_lossy()
        );
        assert_eq!(moved.why, "old_version");
        assert!(
            trash.join(&moved.trash_item).is_dir(),
            "reason: trash_item_not_the_item"
        );
        let names = trash_items(&trash);
        let a = log_answer(
            &[("this".into(), aib_cleanlog::read(t.path(), 0))],
            None,
            &|n| names.iter().any(|x| x == n),
        );
        assert_eq!(a["totals"]["this"]["in_trash"], json!(moved.bytes.trashed));
        assert_eq!(
            a["totals"]["this"]["freed"],
            json!(0),
            "reason: trash_counted_freed"
        );
        assert_eq!(a["cleans"][0]["items"][0]["state"], json!("in_trash"));
        assert_eq!(a["cleans"][0]["skipped"][0]["reason"], json!("in_use"));
        // emptied: freed once
        let gone = purge_items(&trash, 0, later(), None);
        log_emptied(
            t.path(),
            "empty",
            "page:00ff",
            &trash,
            &gone,
            test_after(3 * RECENT_SECS),
        );
        let a = log_answer(
            &[("this".into(), aib_cleanlog::read(t.path(), 0))],
            None,
            &|_| false,
        );
        assert_eq!(
            a["totals"]["this"]["freed"],
            json!(moved.bytes.trashed),
            "reason: counted_twice"
        );
        assert_eq!(a["totals"]["this"]["in_trash"], json!(0));
        assert_eq!(a["totals"]["this"]["cleans"], json!(2));
        assert_eq!(
            a["cleans"][0]["kind"],
            json!("empty"),
            "reason: newest_first"
        );
    }

    /// L1 / CL7: another host's lines are labelled by the folder they were copied to, not by the
    /// host they name; their totals are apart from this host's, and their trash is not looked at.
    #[test]
    fn another_hosts_lines_are_labelled_by_where_they_came_from() {
        let t = tempfile::tempdir().expect("tmp");
        let mut l = aib_cleanlog::Line {
            event: "1795849000-0001".into(),
            at: 1_795_849_000,
            host: "this".into(),
            scope: "A".into(),
            kind: "receipt_tree".into(),
            path: "/Users/someone/wt.noindex/x-tree".into(),
            by: "seat:90856".into(),
            why: "green_done".into(),
            result: "removed".into(),
            ..aib_cleanlog::Line::default()
        };
        l.bytes.freed = 35_000;
        let remote = t.path().join("state/disk-clean/remote/lin-macmini");
        // the copy is written as the host wrote it: its own log format under remote/<name>/
        let other_home = t.path().join("other");
        aib_cleanlog::append(&other_home, &l).expect("append");
        std::fs::create_dir_all(remote.parent().expect("p")).expect("dir");
        std::fs::rename(aib_cleanlog::log_dir(&other_home), &remote).expect("mv");
        let hosts = log_read(t.path(), 0);
        let a = log_answer(&hosts, None, &|_| true);
        assert_eq!(
            a["cleans"][0]["host"],
            json!("lin-macmini"),
            "reason: host_from_line"
        );
        assert_eq!(
            a["totals"]["this"]["freed"],
            json!(0),
            "reason: other_host_counted_here"
        );
        assert_eq!(a["totals"]["others"]["freed"], json!(35_000));
    }

    /// M1 / CL1: the log is read in `log_read` only: nothing that moves, deletes or decides
    /// reads it.
    #[test]
    fn the_clean_log_is_read_for_the_page_only() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = 0;
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("src").flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    // a Windows checkout has CRLF: the split below is on LF
                    let src = std::fs::read_to_string(&p)
                        .expect("read")
                        .replace("\r\n", "\n");
                    // the program, not its tests (which read back what they wrote)
                    let prog = src.split("\n#[cfg(test)]\nmod tests").next().unwrap_or("");
                    found += prog.matches(&format!("aib_cleanlog::{}", "read")).count();
                }
            }
        }
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src.find("fn log_read(").expect("reason: log_read_moved");
        let body = &src[at..at + src[at..].find("\n}\n").expect("end")];
        let here = body.matches(&format!("aib_cleanlog::{}", "read")).count();
        assert_eq!(here, 2, "reason: log_read_reads_both");
        assert_eq!(found, here, "reason: log_read_elsewhere");
    }

    /// M2 / CL8: every reason a clean leaves an item with is one the log takes.
    #[test]
    fn every_skip_reason_is_one_the_log_takes() {
        let mut missing = Vec::new();
        for src in [
            include_str!("disk_clean.rs"),
            include_str!("disk_clean_dev.rs"),
        ] {
            for pat in ["skipped(\"", "reason: \"", "skip(None, \"", "Err(\""] {
                for (i, _) in src.match_indices(pat) {
                    let rest = &src[i + pat.len()..];
                    let code = &rest[..rest.find('"').unwrap_or(0)];
                    let a_code = !code.is_empty()
                        && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
                    // not a skip: the acts' answers and the log's own checks
                    let answer = matches!(
                        code,
                        "trash_changed"
                            | "not_approved"
                            | "trash_empty"
                            | "nothing_to_clean"
                            | "no"
                            // clean_scan's refusals (409), not a row's skip
                            | "plugin_off"
                            | "scan_running"
                    ) || code.starts_with("bad_")
                        || code.ends_with("_moved");
                    if a_code && !answer && !aib_cleanlog::REASONS.contains(&code) {
                        missing.push(code.to_string());
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "reason: skip_reason_not_in_log {missing:?}"
        );
    }

    /// `clean_log` takes a range and a clean to page back from, nothing else.
    #[test]
    fn clean_log_takes_a_range_only() {
        assert_eq!(asked_log(&json!({"type": LOG})), Some((30, None)));
        assert_eq!(
            asked_log(&json!({"type": LOG, "range": "day"})),
            Some((1, None))
        );
        assert_eq!(
            asked_log(&json!({"type": LOG, "range": "all"})),
            Some((0, None))
        );
        assert_eq!(
            asked_log(&json!({"type": LOG, "range": "week", "before": "1795849000-0a1b"})),
            Some((7, Some("1795849000-0a1b".into())))
        );
        for bad in [
            json!({"type": LOG, "range": "decade"}),
            json!({"type": LOG, "path": "/"}),
            json!({"type": LOG, "range": 7}),
        ] {
            assert_eq!(asked_log(&bad), None, "{bad}");
        }
    }

    /// The seven-day emptying is logged as `empty_auto`, an emptying of nothing writes nothing.
    #[test]
    fn the_seven_day_emptying_is_logged() {
        let t = tempfile::tempdir().expect("tmp");
        let trash = trash_dir(t.path());
        let now = SystemTime::now();
        let old = secs(now) - PURGE_SECS - 1;
        put(&trash.join(format!("{old}-c_a-0/moved/f")), 4);
        log_emptied(t.path(), "empty_auto", PURGE_BY, &trash, &[], now);
        assert!(aib_cleanlog::read(t.path(), 0).lines.is_empty());
        let gone = purge_items(&trash, PURGE_SECS, now, None);
        log_emptied(t.path(), "empty_auto", PURGE_BY, &trash, &gone, now);
        let r = aib_cleanlog::read(t.path(), 0);
        assert_eq!(r.lines.len(), 1);
        assert_eq!(
            (r.lines[0].kind.as_str(), r.lines[0].result.as_str()),
            ("empty_auto", "removed")
        );
        assert_eq!(r.lines[0].trash_item, format!("{old}-c_a-0"));
    }

    /// §三 / M2: the patrol lists what the scan would clean and moves nothing; the same item is
    /// not written again within the day; the next patrol is due six hours on.
    #[cfg(unix)]
    #[test]
    fn the_patrol_lists_and_moves_nothing() {
        let t = claude_home();
        let rules = [rule("claude-old")];
        let before = ident(&versions(t.path()).join("2.0.1"));
        assert!(patrol_due(t.path(), later()));
        let mut seen = std::collections::HashMap::new();
        let n = patrol_once(
            t.path(),
            &rules,
            &roots(t.path()),
            Some(&[]),
            later(),
            &mut seen,
        );
        assert!(n >= 1, "reason: nothing_listed");
        assert_eq!(
            ident(&versions(t.path()).join("2.0.1")),
            before,
            "reason: patrol_moved"
        );
        assert!(!trash_dir(t.path()).exists(), "reason: patrol_made_trash");
        let r = aib_cleanlog::read(t.path(), 0);
        let old = versions(t.path()).join("2.0.1");
        let line = r
            .lines
            .iter()
            .find(|l| Path::new(&l.path) == old)
            .expect("reason: candidate_not_listed");
        assert_eq!(
            (
                line.kind.as_str(),
                line.result.as_str(),
                line.reason.as_str()
            ),
            ("patrol", "listed", "list_only")
        );
        assert!(line.bytes.estimated >= 1000 && line.bytes.freed == 0);
        // the same again within the day: nothing more
        assert_eq!(
            patrol_once(
                t.path(),
                &rules,
                &roots(t.path()),
                Some(&[]),
                later(),
                &mut seen
            ),
            0,
            "reason: listed_every_patrol"
        );
        // just patrolled: not due; six hours on: due
        assert!(!patrol_due(t.path(), later()), "reason: due_right_after");
        assert!(patrol_due(
            t.path(),
            test_after(2 * RECENT_SECS + PATROL_SECS)
        ));
        assert!(!patrol_due(
            t.path(),
            test_after(2 * RECENT_SECS + PATROL_SECS - 60)
        ));
        // f163c N3: a last patrol after now is due, not never
        let f = patrol_file(t.path());
        std::fs::write(&f, format!("{}\n", json!({"at": secs(later()) + 86_400}))).expect("w");
        assert!(patrol_due(t.path(), later()), "reason: future_never_due");
        // f163c N5 / 3e53b N1: a link in its place is neither read nor written through
        let elsewhere = t.path().join("elsewhere.json");
        std::fs::write(&elsewhere, format!("{}\n", json!({"at": secs(later())}))).expect("w");
        std::fs::remove_file(&f).expect("rm");
        std::os::unix::fs::symlink(&elsewhere, &f).expect("link");
        assert!(patrol_due(t.path(), later()), "reason: read_through_link");
        seen.clear();
        patrol_once(
            t.path(),
            &rules,
            &roots(t.path()),
            Some(&[]),
            test_after(2 * RECENT_SECS + PATROL_SECS),
            &mut seen,
        );
        assert_eq!(
            std::fs::read_to_string(&elsewhere).expect("r"),
            format!("{}\n", json!({"at": secs(later())})),
            "reason: written_through_link"
        );
    }

    /// M2: the patrol asks the scan and judges, moves or deletes nothing of its own; it runs every
    /// six hours on a registered timer.
    #[test]
    fn the_patrol_asks_the_scan_and_touches_nothing() {
        let src = include_str!("disk_clean.rs").replace("\r\n", "\n");
        let at = src
            .find("pub fn patrol_once(")
            .expect("reason: patrol_moved");
        let body = &src[at..at + src[at..].find("\n}\n").expect("end")];
        assert!(
            body.contains("scan_all(rules, roots, procs, now)"),
            "reason: own_judgement"
        );
        for touch in [
            "apply(",
            "rename(",
            "remove_",
            "purge",
            "set_len",
            "OpenOptions",
        ] {
            assert!(!body.contains(touch), "reason: patrol_touches {touch}");
        }
        // looks every 10 minutes, patrols every six hours (f163c N1: a restart waits at most
        // six hours and one look)
        assert_eq!(
            crate::timers::CLEAN_PATROL.period,
            Duration::from_secs(PATROL_LOOK_SECS)
        );
        assert_eq!((PATROL_LOOK_SECS, PATROL_SECS), (600, 6 * 3_600));
    }

    /// Every rule's `why` has a level in the clean log's table (none falls to "look first" by a
    /// missing row); a build cache is level 2.
    #[test]
    fn every_rule_has_a_level() {
        for r in RULES {
            assert!(
                aib_cleanlog::LEVELS.iter().any(|(w, _)| *w == r.why),
                "reason: no_level {} {}",
                r.id,
                r.why
            );
        }
        assert_eq!(aib_cleanlog::level_of(crate::disk_clean_dev::BUILD_WHY), 2);
    }
}
