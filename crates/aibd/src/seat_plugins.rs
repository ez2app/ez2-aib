//! The skills a claude seat is given as plugins (Andy 12-15 via 9ad07;
//! DESIGN-seat-plugin-skills-18992-1215 r1). A seat starts with `--setting-sources
//! project,local`, so the skills the page turns on (`~/.claude/skills/<name>` → `~/.agents/
//! skills/<name>`) are not read by it; `--plugin-dir` is (claude 2.1.347, measured in safe,
//! work `--restricted` and host starts: a plugin's skill is `<plugin>:<name>`).
//!
//! Before every start of a claude seat (an open, and a restart: [`for_seat`]) aibd brings two
//! plugins under `<data>/seat-plugins/plugins/` up to date, no one asked and no card shown:
//!
//! - `aib/`: aibd's own skills, [`BUNDLED`] (each with its tree SHA: the table).
//! - `aib-user/`: the skills turned on now (aibd's own link in `~/.claude/skills`,
//!   [`crate::skills_page::Entry::Ours`], or a plain folder the person put there,
//!   [`crate::skills_page::Entry::Local`]), each a copy of its folder.
//!
//! A copy is read-only and its tree SHA kept (`manifest-<plugin>.json`, beside `plugins/`). A
//! copy that is no longer its kept SHA (changed after aibd wrote it) is moved to `.held/` and
//! written again; one whose source changed is written again; one no longer wanted is moved to
//! `.trash/`. Each of those keeps its newest [`KEEP_OLD`]. A skill whose folder has a link, a
//! special file, or is over the limits is not given. A seat that is running keeps what it
//! started with (claude reads plugins at its start).
//!
//! Windows: a copy's files are marked read-only (folders not); not_yet_windows_verified.

use crate::skills_page;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The folder under aibd's data folder.
pub const DIR: &str = "seat-plugins";
/// The folder given to `--plugin-dir` (claude loads each child folder as a plugin).
pub const PLUGINS: &str = "plugins";
/// aibd's own plugin.
pub const AIB: &str = crate::seat_skills::AIB_PLUGIN;
/// The plugin of the skills turned on in the page.
pub const USER: &str = "aib-user";
/// claude's flag.
pub const FLAG: &str = "--plugin-dir";
const HELD: &str = ".held";
const TRASH: &str = ".trash";
/// The most old copies kept in `.held/` and in `.trash/` each.
pub const KEEP_OLD: usize = 10;
/// The most bytes of one skill.
pub const MAX_SKILL_BYTES: u64 = 16 * 1024 * 1024;
/// The most entries looked at in one skill (as [`skills_page::walk`]).
const MAX_ENTRIES: usize = 2000;
/// The biggest file in a skill (as [`skills_page::walk`]).
const MAX_FILE: u64 = (skills_page::MAX_TEXT as u64) * 16;

/// One of aibd's own skills: its files (`/`-joined paths under the skill's folder) and their
/// tree SHA ([`tree_of`]), checked by a test against the files.
pub struct Bundled {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static [u8])],
    pub tree: &'static str,
}

/// aibd's own skills, written by 001c4 for 2.0 (feat/skills-2x-001c4-1215 97f1a662a, aib-handoff 3c777a32f; Andy's first
/// batch: 交接、開新專案、新角色、總結; 回報問題 not yet). The repo's `seat-plugins/aib/skills/`
/// is the text; `tree` is the table a test checks it against (a changed text needs its row
/// changed, seen in review).
pub const BUNDLED: &[Bundled] = &[
    Bundled {
        name: "aib-handoff",
        files: &[(
            "SKILL.md",
            include_bytes!("../../../seat-plugins/aib/skills/aib-handoff/SKILL.md"),
        )],
        tree: "348dbd66408f67d969ecb1ebab4ad9890cb3852cf98e0831e9816db23fa8ca1b",
    },
    Bundled {
        name: "aib-newproj",
        files: &[(
            "SKILL.md",
            include_bytes!("../../../seat-plugins/aib/skills/aib-newproj/SKILL.md"),
        )],
        tree: "0cd4eae68d55539fd23545b3da2bc23aa0efc0a631a13ea8bfc3bd8ddbe3c51c",
    },
    Bundled {
        name: "aib-newrole",
        files: &[(
            "SKILL.md",
            include_bytes!("../../../seat-plugins/aib/skills/aib-newrole/SKILL.md"),
        )],
        tree: "1ab1b5978d09b780b093095506fb402262a20f27b7cb32496f45d10441e80f44",
    },
    Bundled {
        name: "aib-summary",
        files: &[(
            "SKILL.md",
            include_bytes!("../../../seat-plugins/aib/skills/aib-summary/SKILL.md"),
        )],
        tree: "93cb5507ad55ba4a8c9c54d3a6a2816d4829c99a989e67294301e5169a494815",
    },
];

/// aibd's own skills as claude names them (`aib:<name>`).
pub fn aib_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        BUNDLED
            .iter()
            .map(|b| format!("{AIB}:{}", b.name))
            .collect()
    })
}

/// One skill's files: path (`/`-joined, under the skill's folder) → bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The SHA-256 over each file's path and sum in path order (the same as
/// [`skills_page::walk`]'s `tree`).
pub fn tree_of(files: &Files) -> String {
    let joined: String = files
        .iter()
        .map(|(p, b)| format!("{p}\0{}\n", skills_page::sha(b)))
        .collect();
    skills_page::sha(joined.as_bytes())
}

/// Every file under `dir`, or `None` when it cannot be read whole: a link or a special file in
/// it, more than [`MAX_ENTRIES`] entries, a file over [`MAX_FILE`], more than
/// [`MAX_SKILL_BYTES`] in all, a name that is not UTF-8. Links are never followed.
pub fn read_tree(dir: &Path) -> Option<Files> {
    let top = std::fs::symlink_metadata(dir).ok()?;
    if !top.is_dir() {
        return None;
    }
    let mut todo = vec![dir.to_path_buf()];
    let (mut seen, mut bytes) = (0usize, 0u64);
    let mut out = Files::new();
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).ok()? {
            let p = e.ok()?.path();
            seen += 1;
            if seen > MAX_ENTRIES {
                return None;
            }
            let m = std::fs::symlink_metadata(&p).ok()?;
            if m.is_dir() {
                todo.push(p);
                continue;
            }
            if !m.is_file() || m.len() > MAX_FILE {
                return None;
            }
            bytes += m.len();
            if bytes > MAX_SKILL_BYTES {
                return None;
            }
            let rel = p.strip_prefix(dir).ok()?;
            let parts: Option<Vec<&str>> =
                rel.components().map(|c| c.as_os_str().to_str()).collect();
            out.insert(parts?.join("/"), std::fs::read(&p).ok()?);
        }
    }
    Some(out)
}

/// Where a wanted skill's files come from.
#[derive(Debug, Clone)]
pub enum Source {
    /// A folder (a skill turned on in the page).
    Dir(PathBuf),
    /// aibd's own.
    Bundled(usize),
    /// Files already read (the copy Andy approved, [`approved_only`]).
    Files(Files),
}

impl Source {
    fn files(&self) -> Option<Files> {
        match self {
            Source::Dir(d) => read_tree(d),
            Source::Files(f) => Some(f.clone()),
            Source::Bundled(i) => Some(
                BUNDLED
                    .get(*i)?
                    .files
                    .iter()
                    .map(|(p, b)| ((*p).to_owned(), b.to_vec()))
                    .collect(),
            ),
        }
    }
}

/// The skills on now, each whose `SKILL.md` would be let on (the page's own check): aibd's own
/// link in `<claude>` to a plain folder in `<source>`, or a plain folder in `<claude>` itself.
pub fn enabled(r: &skills_page::Roots) -> BTreeMap<String, Source> {
    let mut out = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(&r.claude) else {
        return out;
    };
    for e in rd.flatten() {
        let Some(n) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !skills_page::name_ok(&n) || out.len() >= skills_page::MAX_SKILLS {
            continue;
        }
        // aibd's own link (turned on in the page) gives its source folder; a plain folder the
        // person put there is on too (Andy via 9ad07 12-15: 「只要原本有就用」); a link
        // elsewhere, or nothing, is not
        let dir = match skills_page::entry(r, &n) {
            skills_page::Entry::Ours => match skills_page::source_dir(r, &n) {
                Ok(d) => d,
                Err(_) => continue,
            },
            skills_page::Entry::Local => r.claude.join(&n),
            skills_page::Entry::Empty | skills_page::Entry::Other => continue,
        };
        if skills_page::refuse_to_enable(&dir, &n).is_err() {
            tracing::warn!(skill = %n, "seat_plugins skipped: refused");
            continue;
        }
        out.insert(n, Source::Dir(dir));
    }
    out
}

/// aibd's own skills, by name.
pub fn bundled() -> BTreeMap<String, Source> {
    BUNDLED
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.to_owned(), Source::Bundled(i)))
        .collect()
}

/// What one plugin's sync did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// The skills the plugin has now.
    pub carried: Vec<String>,
    /// Copies changed after aibd wrote them (moved to `.held/`, written again).
    pub held: Vec<String>,
    /// Copies moved to `.trash/` (no longer wanted, or their source changed).
    pub trashed: Vec<String>,
    /// Wanted, not given (not read whole, or not written).
    pub skipped: Vec<String>,
}

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Bring both plugins under `<data>/seat-plugins` up to date; the folder to give
/// `--plugin-dir`, or `None` when no skill is in either (aibd's own are always there, so a
/// claude seat always has the flag).
pub fn sync(data: &Path, roots: Option<&skills_page::Roots>) -> Option<PathBuf> {
    sync_with(data, roots, bundled())
}

/// [`sync`] with `aib` as aibd's own skills (a test gives none, to see the person's alone).
fn sync_with(
    data: &Path,
    roots: Option<&skills_page::Roots>,
    aib: BTreeMap<String, Source>,
) -> Option<PathBuf> {
    let _one = lock();
    let root = data.join(DIR);
    match keep_shape(&root) {
        Ok(odd) if !odd.is_empty() => {
            tracing::warn!(held = ?odd, "seat_plugins held: not of the plugins' shape");
        }
        Ok(_) => {}
        // afb95 REVIEW-rv2-9cabd3aba8 N1: a shape not kept is not given at all this time
        Err(e) => {
            tracing::warn!(error = %e, "seat_plugins shape not kept: no --plugin-dir");
            return None;
        }
    }
    let user = roots
        .map(|r| approved_only(&root, enabled(r)))
        .unwrap_or_default();
    let mut n = 0usize;
    for (plugin, wanted) in [(AIB, aib), (USER, user)] {
        match sync_one(&root, plugin, &wanted) {
            Ok(r) => {
                n += r.carried.len();
                if !r.held.is_empty() {
                    tracing::warn!(plugin, held = ?r.held, "seat_plugins held: a copy was changed after aibd wrote it");
                }
                if !r.skipped.is_empty() {
                    tracing::warn!(plugin, skipped = ?r.skipped, "seat_plugins skipped");
                }
            }
            Err(e) => tracing::warn!(plugin, error = %e, "seat_plugins sync failed"),
        }
    }
    (n > 0).then(|| root.join(PLUGINS))
}

/// [`sync`] for a claude seat about to start: this aibd's skills home, off the runtime.
pub async fn for_seat(data: PathBuf) -> Option<PathBuf> {
    tokio::task::spawn_blocking(move || {
        let roots = skills_page::home().and_then(|h| skills_page::roots(&h).ok());
        sync(&data, roots.as_ref())
    })
    .await
    .ok()
    .flatten()
}

/// `--plugin-dir <dir>` at the end of a claude argv; false (nothing added) without a folder.
pub fn add_flag(argv: &mut Vec<String>, dir: Option<&Path>) -> bool {
    match dir.and_then(Path::to_str) {
        Some(d) => {
            argv.push(FLAG.to_owned());
            argv.push(d.to_owned());
            true
        }
        None => false,
    }
}

/// The plugin's own file: its name and aibd's version, nothing else (no hooks, servers,
/// agents).
fn plugin_json(plugin: &str) -> String {
    serde_json::json!({"name": plugin, "version": env!("CARGO_PKG_VERSION")}).to_string()
}

/// afb95 REVIEW-seat-plugins-09b3551323 M2: claude loads every child of `plugins/` as a
/// plugin, and a plugin's hooks, MCP servers, agents and commands with it. Before each sync
/// (each claude start) `plugins/` is made exactly [`AIB`] and [`USER`], each only
/// `.claude-plugin/plugin.json` and `skills/` (real folders and a plain file, no link): anything
/// else is moved to `.held/`. The names moved.
pub fn keep_shape(root: &Path) -> std::io::Result<Vec<String>> {
    let mut odd = Vec::new();
    let held = root.join(HELD);
    let is_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    let plugins = root.join(PLUGINS);
    if std::fs::symlink_metadata(&plugins).is_err() {
        return Ok(odd);
    }
    if !is_dir(&plugins) {
        park(&plugins, &held, PLUGINS)?;
        odd.push(PLUGINS.to_owned());
        return Ok(odd);
    }
    let names = |d: &Path| -> std::io::Result<Vec<String>> {
        Ok(std::fs::read_dir(d)?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect())
    };
    for n in names(&plugins)? {
        let p = plugins.join(&n);
        if !(n == AIB || n == USER) || !is_dir(&p) {
            park(&p, &held, &format!("plugins-{n}"))?;
            odd.push(n);
            continue;
        }
        for m in names(&p)? {
            let q = p.join(&m);
            if !(m == "skills" || m == ".claude-plugin") || !is_dir(&q) {
                park(&q, &held, &format!("{n}-{m}"))?;
                odd.push(format!("{n}/{m}"));
                continue;
            }
            if m == ".claude-plugin" {
                for f in names(&q)? {
                    let r = q.join(&f);
                    let plain = std::fs::symlink_metadata(&r).is_ok_and(|x| x.is_file());
                    if f != "plugin.json" || !plain {
                        park(&r, &held, &format!("{n}-plugin-{f}"))?;
                        odd.push(format!("{n}/.claude-plugin/{f}"));
                    }
                }
            }
        }
    }
    Ok(odd)
}

/// Bring `<root>/plugins/<plugin>/skills` to `wanted`.
pub fn sync_one(
    root: &Path,
    plugin: &str,
    wanted: &BTreeMap<String, Source>,
) -> std::io::Result<Report> {
    let pdir = root.join(PLUGINS).join(plugin);
    let skills = pdir.join("skills");
    std::fs::create_dir_all(&skills)?;
    std::fs::create_dir_all(pdir.join(".claude-plugin"))?;
    let pj = pdir.join(".claude-plugin").join("plugin.json");
    let want_pj = plugin_json(plugin);
    if std::fs::read_to_string(&pj).ok().as_deref() != Some(want_pj.as_str()) {
        std::fs::write(&pj, &want_pj)?;
    }
    let mpath = root.join(format!("manifest-{plugin}.json"));
    let kept: BTreeMap<String, String> = std::fs::read(&mpath)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut manifest = BTreeMap::new();
    let mut report = Report::default();
    // what is there now: a name not wanted goes to the trash, a half-written one away
    let there: Vec<(String, PathBuf)> = std::fs::read_dir(&skills)?
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    for (name, p) in there {
        if name.starts_with('.') {
            remove_all(&p)?;
        } else if !wanted.contains_key(&name) {
            park(&p, &root.join(TRASH), &name)?;
            report.trashed.push(name);
        }
    }
    for (name, src) in wanted {
        let copy = skills.join(name);
        let there = std::fs::symlink_metadata(&copy).is_ok();
        let Some(files) = src.files() else {
            if there {
                park(&copy, &root.join(TRASH), name)?;
                report.trashed.push(name.clone());
            }
            report.skipped.push(name.clone());
            continue;
        };
        let want = tree_of(&files);
        if there {
            let now = read_tree(&copy).map(|f| tree_of(&f));
            if now.as_ref() != kept.get(name) {
                park(&copy, &root.join(HELD), name)?;
                report.held.push(name.clone());
            } else if now.as_deref() == Some(want.as_str()) {
                manifest.insert(name.clone(), want);
                report.carried.push(name.clone());
                continue;
            } else {
                park(&copy, &root.join(TRASH), name)?;
                report.trashed.push(name.clone());
            }
        }
        match write_copy(&skills, name, &files) {
            Ok(()) => {
                manifest.insert(name.clone(), want);
                report.carried.push(name.clone());
            }
            Err(e) => {
                tracing::warn!(skill = %name, error = %e, "seat_plugins could not write a copy");
                report.skipped.push(name.clone());
            }
        }
    }
    let tmp = root.join(format!(".manifest-{plugin}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&manifest).unwrap_or_default())?;
    std::fs::rename(&tmp, &mpath)?;
    for bin in [HELD, TRASH] {
        prune(&root.join(bin))?;
    }
    Ok(report)
}

// ---- the copy Andy approved (Andy 12-16 「甲」 via 9ad07; afb95 REVIEW-seat-plugins-09b3551323 M1)
//
// A skill of the person's (`aib-user`) is given as the copy Andy last approved: the same
// content as now, it is given as it is; changed since, the approved copy is given and the
// page says there is a new one; never approved, it is not given. Pressing the page's button
// ([`accept`]) approves the content of that moment, bound to its SHA. The first sync after
// the upgrade (no book yet) approves what is on then. aibd's own skills (`aib`) are not
// gated: they are the table.

/// The approved copies, under `<data>/seat-plugins/`.
pub const APPROVED: &str = "approved";
/// The book of approved SHAs (beside [`APPROVED`]).
pub const APPROVED_BOOK: &str = "approved.json";

/// One approved skill: its tree SHA ([`tree_of`]) and when.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Approved {
    pub sha: String,
    pub at: String,
}

/// How a skill turned on is given now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// Its content is the approved copy.
    Same,
    /// Changed since: the approved copy is given.
    Newer,
    /// Never approved: not given.
    New,
}

impl Carry {
    pub fn word(self) -> &'static str {
        match self {
            Carry::Same => "same",
            Carry::Newer => "newer",
            Carry::New => "new",
        }
    }
}

/// The book, or `None` when it was never written (or is not read whole).
pub fn approved_book(root: &Path) -> Option<BTreeMap<String, Approved>> {
    let b = std::fs::read(root.join(APPROVED_BOOK)).ok()?;
    serde_json::from_slice(&b).ok()
}

fn write_approved_book(root: &Path, book: &BTreeMap<String, Approved>) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let tmp = root.join(format!(".{APPROVED_BOOK}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(book).unwrap_or_default())?;
    std::fs::rename(&tmp, root.join(APPROVED_BOOK))
}

/// The approved copy of `name`, only when it is still the SHA the book says.
fn approved_copy(root: &Path, name: &str, sha: &str) -> Option<Files> {
    read_tree(&root.join(APPROVED).join(name)).filter(|f| tree_of(f) == sha)
}

/// Keep `files` as the approved copy of `name` (the old one moved to `.trash/`).
fn keep_approved(root: &Path, name: &str, files: &Files) -> std::io::Result<()> {
    let dir = root.join(APPROVED);
    std::fs::create_dir_all(&dir)?;
    let old = dir.join(name);
    if std::fs::symlink_metadata(&old).is_ok() {
        park(&old, &root.join(TRASH), &format!("approved-{name}"))?;
    }
    write_copy(&dir, name, files)
}

/// `wanted` (the person's skills turned on) as they are given: the approved copy of each,
/// none for one never approved. Called with [`lock`] held.
pub fn approved_only(root: &Path, wanted: BTreeMap<String, Source>) -> BTreeMap<String, Source> {
    let first = approved_book(root).is_none();
    let mut book = approved_book(root).unwrap_or_default();
    let mut out = BTreeMap::new();
    for (name, src) in wanted {
        let Some(files) = src.files() else {
            continue;
        };
        let now = tree_of(&files);
        if first {
            // the upgrade: what is on now counts as approved (Andy: 不要一升級就全部標新版)
            match keep_approved(root, &name, &files) {
                Ok(()) => {
                    book.insert(
                        name.clone(),
                        Approved {
                            sha: now,
                            at: crate::sessions::now_rfc3339(),
                        },
                    );
                    out.insert(name, Source::Files(files));
                }
                Err(e) => {
                    tracing::warn!(skill = %name, error = %e, "seat_plugins approved copy not kept")
                }
            }
            continue;
        }
        match book.get(&name) {
            Some(a) if a.sha == now => {
                out.insert(name, Source::Files(files));
            }
            Some(a) => match approved_copy(root, &name, &a.sha) {
                Some(old) => {
                    out.insert(name, Source::Files(old));
                }
                None => tracing::warn!(skill = %name, "seat_plugins approved copy lost: not given"),
            },
            None => {}
        }
    }
    if first {
        if let Err(e) = write_approved_book(root, &book) {
            tracing::warn!(error = %e, "seat_plugins approved book not written");
        }
    }
    out
}

/// How `name`, whose content is `now` (its tree SHA) now, is given; with the approval kept.
pub fn carry_of(data: &Path, name: &str, now: &str) -> (Carry, Option<Approved>) {
    let a = approved_book(&data.join(DIR)).and_then(|mut b| b.remove(name));
    let c = match &a {
        Some(a) if a.sha == now => Carry::Same,
        Some(_) => Carry::Newer,
        None => Carry::New,
    };
    (c, a)
}

/// `skill_list`'s rows of the skills turned on get `carry`: `{state, now_sha, approved_sha,
/// approved_at}` (state [`Carry::word`]); a skill not read whole (not given) gets none.
pub fn add_carry(data: &Path, r: &skills_page::Roots, list: &mut serde_json::Value) {
    let on = enabled(r);
    // the page read before any seat started since the upgrade: what is on now is approved
    {
        let _one = lock();
        upgraded(&data.join(DIR), r);
    }
    let Some(rows) = list["skills"].as_array_mut() else {
        return;
    };
    for row in rows {
        let Some(files) = row["name"]
            .as_str()
            .and_then(|n| on.get(n))
            .and_then(Source::files)
        else {
            continue;
        };
        let now = tree_of(&files);
        let name = row["name"].as_str().unwrap_or_default().to_owned();
        let (c, a) = carry_of(data, &name, &now);
        row["carry"] = serde_json::json!({
            "state": c.word(),
            "now_sha": now,
            "approved_sha": a.as_ref().map(|a| a.sha.clone()),
            "approved_at": a.map(|a| a.at),
        });
    }
}

/// The approved copy of `name` and its approval; none when never approved or the copy is no
/// longer the SHA the book says.
pub fn approved_files(data: &Path, name: &str) -> Option<(Approved, Files)> {
    let root = data.join(DIR);
    let a = approved_book(&root)?.remove(name)?;
    let files = approved_copy(&root, name, &a.sha)?;
    Some((a, files))
}

/// Why an approval is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptRefused {
    /// The skill is not turned on (or not read whole).
    NotOn,
    /// Its content is no longer the SHA the page showed.
    Changed,
    /// Not written.
    Io,
}

/// The page's button: approve `name` as it is now, only when that is still `sha` (what the
/// person looked at).
pub fn accept(
    data: &Path,
    r: &skills_page::Roots,
    name: &str,
    sha: &str,
) -> Result<Approved, (AcceptRefused, Option<String>)> {
    let _one = lock();
    let root = data.join(DIR);
    let Some(files) = enabled(r).remove(name).and_then(|s| s.files()) else {
        return Err((AcceptRefused::NotOn, None));
    };
    let now = tree_of(&files);
    if now != sha {
        return Err((AcceptRefused::Changed, Some(now)));
    }
    approve(&root, r, name, &files).map_err(|_| (AcceptRefused::Io, None))
}

/// The upgrade, once: with no book yet, what is on now is approved (before any other approval
/// is written, so one approval never turns the rest new). Called with [`lock`] held.
fn upgraded(root: &Path, r: &skills_page::Roots) {
    if approved_book(root).is_none() {
        approved_only(root, enabled(r));
    }
}

/// Keep `files` as the approved copy of `name` and write it in the book. Called with [`lock`]
/// held.
fn approve(
    root: &Path,
    r: &skills_page::Roots,
    name: &str,
    files: &Files,
) -> std::io::Result<Approved> {
    upgraded(root, r);
    let mut book = approved_book(root).unwrap_or_default();
    keep_approved(root, name, files)?;
    let a = Approved {
        sha: tree_of(files),
        at: crate::sessions::now_rfc3339(),
    };
    book.insert(name.to_owned(), a.clone());
    write_approved_book(root, &book)?;
    Ok(a)
}

/// After the owner saved `name`'s SKILL.md from the built-in page (fingerprinted; 9ad07 12-16:
/// what the owner typed is approved): its content now is approved, only when every other file
/// in it is the approved copy's (a new skill: SKILL.md alone), so a file the owner never saw
/// is not approved with it. Whether it was approved.
pub fn approve_saved(data: &Path, r: &skills_page::Roots, name: &str) -> bool {
    let _one = lock();
    let root = data.join(DIR);
    let Some(files) = skills_page::source_dir(r, name)
        .ok()
        .and_then(|d| read_tree(&d))
    else {
        return false;
    };
    upgraded(&root, r);
    let others = |f: &Files| -> Vec<(String, Vec<u8>)> {
        f.iter()
            .filter(|(p, _)| p.as_str() != "SKILL.md")
            .map(|(p, b)| (p.clone(), b.clone()))
            .collect()
    };
    let seen = approved_book(&root)
        .and_then(|mut b| b.remove(name))
        .and_then(|a| approved_copy(&root, name, &a.sha));
    let unseen = match &seen {
        Some(old) => others(old) != others(&files),
        None => !others(&files).is_empty(),
    };
    if unseen {
        tracing::warn!(skill = %name, "seat_plugins saved, not approved: another file changed");
        return false;
    }
    approve(&root, r, name, &files).is_ok()
}

/// Write `files` as `<skills>/<name>`: first as `.tmp-<name>`, made read-only, then renamed
/// into place and its folder made read-only last.
fn write_copy(skills: &Path, name: &str, files: &Files) -> std::io::Result<()> {
    let tmp = skills.join(format!(".tmp-{name}"));
    if std::fs::symlink_metadata(&tmp).is_ok() {
        remove_all(&tmp)?;
    }
    let done = (|| -> std::io::Result<()> {
        std::fs::create_dir(&tmp)?;
        for (rel, bytes) in files {
            let mut p = tmp.clone();
            for part in rel.split('/') {
                if part.is_empty() || part == "." || part == ".." {
                    return Err(std::io::Error::other("bad path"));
                }
                p.push(part);
            }
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&p, bytes)?;
        }
        read_only_inside(&tmp)?;
        let to = skills.join(name);
        std::fs::rename(&tmp, &to)?;
        read_only(&to, true)
    })();
    if done.is_err() && std::fs::symlink_metadata(&tmp).is_ok() {
        let _ = remove_all(&tmp);
    }
    done
}

/// Every file and folder under `dir` (not `dir` itself) made read-only.
fn read_only_inside(dir: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        let m = std::fs::symlink_metadata(&p)?;
        if m.is_dir() {
            read_only_inside(&p)?;
            read_only(&p, true)?;
        } else if m.is_file() {
            read_only(&p, false)?;
        }
    }
    Ok(())
}

/// `p` made read-only: a file 0444, a folder 0555 (unix); on Windows a file's read-only mark
/// (a folder is left).
#[cfg(unix)]
fn read_only(p: &Path, is_dir: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if is_dir { 0o555 } else { 0o444 };
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn read_only(p: &Path, is_dir: bool) -> std::io::Result<()> {
    if is_dir {
        return Ok(());
    }
    let mut perm = std::fs::metadata(p)?.permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(p, perm)
}

/// `p` made writable by its owner again (to move or remove it).
#[cfg(unix)]
fn writable(p: &Path, is_dir: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if is_dir { 0o755 } else { 0o644 };
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
#[allow(clippy::permissions_set_readonly_false)] // Windows: the read-only mark only
fn writable(p: &Path, is_dir: bool) -> std::io::Result<()> {
    if is_dir {
        return Ok(());
    }
    let mut perm = std::fs::metadata(p)?.permissions();
    perm.set_readonly(false);
    std::fs::set_permissions(p, perm)
}

/// Remove `p` and all under it, making each writable first; links are removed, never followed.
pub(crate) fn remove_all(p: &Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(p)?;
    if !m.is_dir() {
        if m.is_file() {
            writable(p, false)?;
        }
        return remove_entry(p, &m);
    }
    writable(p, true)?;
    for e in std::fs::read_dir(p)? {
        remove_all(&e?.path())?;
    }
    std::fs::remove_dir(p)
}

/// Take away the file or link `p` itself.
#[cfg(not(windows))]
fn remove_entry(p: &Path, _m: &std::fs::Metadata) -> std::io::Result<()> {
    std::fs::remove_file(p)
}

/// Take away the file or link `p` itself: on Windows a link to a folder (a junction, or a
/// folder symlink, also one that leads nowhere) is a folder entry, and `remove_dir` takes the
/// entry only, never what it points at.
#[cfg(windows)]
fn remove_entry(p: &Path, m: &std::fs::Metadata) -> std::io::Result<()> {
    use std::os::windows::fs::FileTypeExt;
    if m.file_type().is_symlink_dir() {
        return std::fs::remove_dir(p);
    }
    std::fs::remove_file(p)
}

/// Move `p` into `bin` as `<unix seconds>-<name>` (`-2` … when that second has one).
fn park(p: &Path, bin: &Path, name: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(bin)?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let to = (1..100)
        .map(|i| {
            if i == 1 {
                bin.join(format!("{secs:020}-{name}"))
            } else {
                bin.join(format!("{secs:020}-{name}-{i}"))
            }
        })
        .find(|t| std::fs::symlink_metadata(t).is_err())
        .ok_or_else(|| std::io::Error::other("no free name"))?;
    if std::fs::symlink_metadata(p)?.is_dir() {
        writable(p, true)?;
    }
    std::fs::rename(p, to)
}

/// Keep the newest [`KEEP_OLD`] in `bin` (names start with their zero-padded second).
fn prune(bin: &Path) -> std::io::Result<()> {
    let Ok(rd) = std::fs::read_dir(bin) else {
        return Ok(());
    };
    let mut names: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    names.sort();
    let over = names.len().saturating_sub(KEEP_OLD);
    for p in names.iter().take(over) {
        remove_all(p)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "aibd-seat-plugins-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        if d.exists() {
            remove_all(&d).unwrap();
        }
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const SKILL: &str = "---\nname: NAME\ndescription: a probe skill\n---\nsay hi\n";

    fn skill(source: &Path, name: &str, extra: &str) {
        let d = source.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("SKILL.md"), SKILL.replace("NAME", name) + extra).unwrap();
    }

    /// A home with `~/.agents/skills` and `~/.claude/skills`.
    fn home(tag: &str) -> (PathBuf, skills_page::Roots) {
        let h = tmp(tag);
        std::fs::create_dir_all(h.join(".agents").join("skills")).unwrap();
        std::fs::create_dir_all(h.join(".claude").join("skills")).unwrap();
        let r = skills_page::roots(&h).unwrap();
        (h, r)
    }

    fn turn_on(r: &skills_page::Roots, name: &str) {
        skills_page::make_link(&r.source.join(name), &r.claude.join(name)).unwrap();
    }

    /// A folder with links to folders in it goes, a link that leads nowhere too; what the links
    /// point at stays as it was (afb95 REVIEW-r44-winbuild L1; on Windows the links are
    /// junctions).
    #[test]
    fn a_folder_with_links_goes_and_what_they_point_at_stays() {
        let h = tmp("links");
        let (kept, gone) = (h.join("kept"), h.join("gone"));
        for d in [&kept, &gone] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("a.txt"), "x").unwrap();
        }
        let d = h.join("d");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        skills_page::make_link(&kept, &d.join("one")).unwrap();
        skills_page::make_link(&kept, &d.join("sub").join("two")).unwrap();
        skills_page::make_link(&gone, &d.join("three")).unwrap();
        remove_all(&gone).unwrap();
        let went = remove_all(&d);
        assert_eq!(
            std::fs::read_to_string(kept.join("a.txt")).unwrap_or_default(),
            "x",
            "reason: link_target_emptied"
        );
        assert!(went.is_ok(), "reason: link_not_removed {went:?}");
        assert!(!d.exists(), "reason: link_not_removed");
        remove_all(&h).unwrap();
    }

    fn user_skills(data: &Path) -> PathBuf {
        data.join(DIR).join(PLUGINS).join(USER).join("skills")
    }

    /// afb95 M2: a hook, an MCP server, another plugin or an extra file put under `plugins/`
    /// is moved to `.held/` at the next start; the two plugins and their skills stay.
    #[test]
    fn the_plugins_folder_holds_the_two_plugins_skills_only() {
        let (h, r) = home("shape");
        let data = h.join("data");
        let dir = sync(&data, Some(&r)).expect("reason: no_plugins");
        let put = |rel: &str| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "{}").unwrap();
        };
        put("aib-user/hooks/hooks.json");
        put("aib-user/.mcp.json");
        put("evil/.claude-plugin/plugin.json");
        put("aib/.claude-plugin/extra.json");
        put("aib/commands/x.md");
        sync(&data, Some(&r)).unwrap();
        for rel in [
            "aib-user/hooks",
            "aib-user/.mcp.json",
            "evil",
            "aib/.claude-plugin/extra.json",
            "aib/commands",
        ] {
            assert!(
                std::fs::symlink_metadata(dir.join(rel)).is_err(),
                "reason: odd_plugin_part_kept {rel}"
            );
        }
        let held: Vec<String> = std::fs::read_dir(data.join(DIR).join(HELD))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        for n in [
            "plugins-evil",
            "aib-user-hooks",
            "aib-user-.mcp.json",
            "aib-plugin-extra.json",
        ] {
            assert!(
                held.iter().any(|h| h.ends_with(n)),
                "reason: odd_part_not_held {n} {held:?}"
            );
        }
        // the two plugins as they were
        for p in [AIB, USER] {
            assert!(
                std::fs::read_to_string(dir.join(p).join(".claude-plugin/plugin.json"))
                    .is_ok_and(|t| t == plugin_json(p)),
                "reason: plugin_json_lost {p}"
            );
        }
        assert!(
            std::fs::read_dir(dir.join(AIB).join("skills"))
                .unwrap()
                .count()
                > 0,
            "reason: own_skills_lost"
        );
        // a plugin.json that is a link is held and written again as a plain file
        #[cfg(unix)]
        {
            let pj = dir.join(USER).join(".claude-plugin/plugin.json");
            std::fs::remove_file(&pj).unwrap();
            std::os::unix::fs::symlink(h.join("elsewhere.json"), &pj).unwrap();
            sync(&data, Some(&r)).unwrap();
            let m = std::fs::symlink_metadata(&pj).unwrap();
            assert!(m.is_file(), "reason: linked_plugin_json_kept");
            assert!(
                !h.join("elsewhere.json").exists(),
                "reason: written_through_a_link"
            );
        }
        // an odd part that cannot be held (`.held` is a file): no folder is given this time
        let bin = data.join(DIR).join(HELD);
        remove_all(&bin).unwrap();
        std::fs::write(&bin, "x").unwrap();
        put("evil2/.mcp.json");
        assert!(
            sync(&data, Some(&r)).is_none(),
            "reason: given_with_shape_not_kept"
        );
        assert!(
            dir.join("evil2").exists(),
            "reason: odd_part_moved_without_held"
        );
        std::fs::remove_file(&bin).unwrap();
        assert!(
            sync(&data, Some(&r)).is_some(),
            "reason: not_given_once_held"
        );
        assert!(!dir.join("evil2").exists(), "reason: odd_part_kept_after");
        remove_all(&h).unwrap();
    }

    /// Andy 12-16 「甲」: a person's skill changed since Andy approved it is given as the approved
    /// copy, one never approved is not given; the page's button approves only the content it
    /// showed; the upgrade approves what is on then.
    #[test]
    fn a_skill_changed_or_new_is_given_only_once_accepted() {
        let (h, r) = home("approve");
        let data = h.join("data");
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        let sha_of = |n: &str| tree_of(&read_tree(&r.source.join(n)).unwrap());
        skill(&r.source, "one", "");
        turn_on(&r, "one");
        let first = SKILL.replace("NAME", "one");
        let copy = user_skills(&data).join("one").join("SKILL.md");
        // the upgrade: what is on then is approved and given
        assert!(
            sync_with(&data, Some(&r), BTreeMap::new()).is_some(),
            "reason: upgrade_not_approved"
        );
        assert_eq!(read(&copy), first, "reason: upgrade_not_approved");
        let old = sha_of("one");
        // ① changed in its source: the approved copy is given, the page says newer
        std::fs::write(
            r.source.join("one").join("SKILL.md"),
            first.clone() + "more\n",
        )
        .unwrap();
        sync_with(&data, Some(&r), BTreeMap::new()).unwrap();
        assert_eq!(read(&copy), first, "reason: changed_given_unapproved");
        let now = sha_of("one");
        assert_eq!(
            carry_of(&data, "one", &now),
            (
                Carry::Newer,
                approved_book(&data.join(DIR)).unwrap().remove("one")
            ),
            "reason: not_said_newer"
        );
        // ② turned on after the upgrade: not given until accepted
        skill(&r.source, "two", "");
        turn_on(&r, "two");
        sync_with(&data, Some(&r), BTreeMap::new()).unwrap();
        assert!(
            std::fs::symlink_metadata(user_skills(&data).join("two")).is_err(),
            "reason: new_given_unapproved"
        );
        assert_eq!(
            carry_of(&data, "two", &sha_of("two")).0,
            Carry::New,
            "reason: not_said_new"
        );
        // ④ an accept of the content the page showed before it changed: refused, nothing kept
        assert_eq!(
            accept(&data, &r, "one", &old),
            Err((AcceptRefused::Changed, Some(now.clone()))),
            "reason: stale_sha_taken"
        );
        sync_with(&data, Some(&r), BTreeMap::new()).unwrap();
        assert_eq!(read(&copy), first, "reason: stale_sha_taken");
        assert_eq!(
            accept(&data, &r, "off", &now).map_err(|e| e.0),
            Err(AcceptRefused::NotOn),
            "reason: not_on_taken"
        );
        // accepted at the content shown: the next start has it, the page says same
        assert_eq!(
            accept(&data, &r, "one", &now).map(|a| a.sha),
            Ok(now.clone())
        );
        assert!(accept(&data, &r, "two", &sha_of("two")).is_ok());
        sync_with(&data, Some(&r), BTreeMap::new()).unwrap();
        assert!(
            read(&copy).ends_with("more\n"),
            "reason: accepted_not_given"
        );
        assert_eq!(
            read(&user_skills(&data).join("two").join("SKILL.md")),
            SKILL.replace("NAME", "two"),
            "reason: accepted_not_given"
        );
        // the list's rows: the skills on get carry, one off none
        skill(&r.source, "off", "");
        let mut v =
            serde_json::json!({"skills": [{"name": "one"}, {"name": "two"}, {"name": "off"}]});
        add_carry(&data, &r, &mut v);
        assert_eq!(
            v["skills"][0]["carry"]["state"], "same",
            "reason: carry_row {v}"
        );
        assert_eq!(v["skills"][0]["carry"]["now_sha"], now.as_str());
        assert_eq!(v["skills"][0]["carry"]["approved_sha"], now.as_str());
        assert!(
            v["skills"][2].get("carry").is_none(),
            "reason: carry_row {v}"
        );
        // a page read before any start since the upgrade: what is on is approved, not new
        let fresh = h.join("data2");
        let mut v = serde_json::json!({"skills": [{"name": "one"}, {"name": "two"}]});
        add_carry(&fresh, &r, &mut v);
        assert_eq!(
            (
                &v["skills"][0]["carry"]["state"],
                &v["skills"][1]["carry"]["state"]
            ),
            (&serde_json::json!("same"), &serde_json::json!("same")),
            "reason: upgrade_said_new {v}"
        );
        remove_all(&h).unwrap();
    }

    /// A skill turned on (aibd's own link) and a plain folder in ~/.claude/skills are given; a
    /// link elsewhere, or a source folder not turned on, is not; turned off, it is gone at the
    /// next start.
    #[test]
    fn only_the_skills_turned_on_are_given_and_one_turned_off_goes() {
        let (h, r) = home("on");
        let data = h.join("data");
        skill(&r.source, "on-one", "");
        skill(&r.source, "off-one", "");
        turn_on(&r, "on-one");
        // a plain folder there (Entry::Local), and a link to somewhere else
        skill(&r.claude, "local-one", "");
        skill(&h, "elsewhere", "");
        skills_page::make_link(&h.join("elsewhere"), &r.claude.join("elsewhere")).unwrap();
        let got: Vec<String> = enabled(&r).into_keys().collect();
        assert_eq!(
            got,
            vec!["local-one".to_owned(), "on-one".to_owned()],
            "reason: not_only_on"
        );
        let dir =
            sync_with(&data, Some(&r), BTreeMap::new()).expect("reason: no_flag_with_a_skill");
        assert_eq!(dir, data.join(DIR).join(PLUGINS));
        let copy = user_skills(&data).join("on-one").join("SKILL.md");
        assert_eq!(
            std::fs::read_to_string(&copy).unwrap(),
            SKILL.replace("NAME", "on-one"),
            "reason: not_copied"
        );
        assert!(
            !std::fs::symlink_metadata(user_skills(&data).join("on-one"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "reason: linked_not_copied"
        );
        let pj = data
            .join(DIR)
            .join(PLUGINS)
            .join(USER)
            .join(".claude-plugin")
            .join("plugin.json");
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(pj).unwrap()).unwrap();
        assert_eq!(v["name"], USER);
        assert_eq!(
            v.as_object().unwrap().len(),
            2,
            "reason: plugin_json_keys {v}"
        );
        // turned off: gone at the next start, kept in the trash
        remove_all(&r.claude.join("on-one")).unwrap();
        assert!(
            sync_with(&data, Some(&r), BTreeMap::new()).is_some(),
            "reason: local_not_given"
        );
        assert!(
            std::fs::symlink_metadata(user_skills(&data).join("on-one")).is_err(),
            "reason: off_still_given"
        );
        assert_eq!(
            std::fs::read_to_string(user_skills(&data).join("local-one").join("SKILL.md")).unwrap(),
            SKILL.replace("NAME", "local-one"),
            "reason: local_not_copied"
        );
        // the person's own folder taken away too: nothing of theirs left, no flag for them
        remove_all(&r.claude.join("local-one")).unwrap();
        assert_eq!(
            sync_with(&data, Some(&r), BTreeMap::new()),
            None,
            "reason: flag_with_none"
        );
        assert_eq!(
            std::fs::read_dir(data.join(DIR).join(TRASH))
                .unwrap()
                .count(),
            2,
            "reason: not_in_trash"
        );
        // aibd's own skills are always there: a claude seat always has the flag (001c4 r40t4)
        assert!(sync(&data, Some(&r)).is_some(), "reason: aib_own_not_given");
        remove_all(&h).unwrap();
    }

    /// A copy changed after aibd wrote it is held and written again; a source changed gives a
    /// new copy; the copy is read-only.
    #[test]
    fn a_changed_copy_is_held_and_a_changed_source_written_again() {
        let (h, r) = home("held");
        let data = h.join("data");
        skill(&r.source, "one", "");
        turn_on(&r, "one");
        assert!(sync(&data, Some(&r)).is_some());
        let copy = user_skills(&data).join("one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let f = std::fs::metadata(copy.join("SKILL.md"))
                .unwrap()
                .permissions()
                .mode();
            let d = std::fs::metadata(&copy).unwrap().permissions().mode();
            assert_eq!(
                (f & 0o777, d & 0o777),
                (0o444, 0o555),
                "reason: not_read_only"
            );
        }
        #[cfg(not(unix))]
        assert!(std::fs::metadata(copy.join("SKILL.md"))
            .unwrap()
            .permissions()
            .readonly());
        // someone writes into the copy
        writable(&copy, true).unwrap();
        writable(&copy.join("SKILL.md"), false).unwrap();
        std::fs::write(copy.join("SKILL.md"), "changed").unwrap();
        let rep = sync_one(&data.join(DIR), USER, &enabled(&r)).unwrap();
        assert_eq!(rep.held, vec!["one".to_owned()], "reason: change_not_held");
        assert_eq!(
            std::fs::read_to_string(copy.join("SKILL.md")).unwrap(),
            SKILL.replace("NAME", "one"),
            "reason: changed_copy_given"
        );
        assert_eq!(
            std::fs::read_dir(data.join(DIR).join(HELD))
                .unwrap()
                .count(),
            1
        );
        // nothing changed: kept as it is
        let rep = sync_one(&data.join(DIR), USER, &enabled(&r)).unwrap();
        assert_eq!(
            (rep.held.len(), rep.trashed.len(), rep.carried.len()),
            (0, 0, 1),
            "reason: unchanged_moved {rep:?}"
        );
        // the source changes: the next start has the new text
        std::fs::write(
            r.source.join("one").join("SKILL.md"),
            SKILL.replace("NAME", "one") + "more\n",
        )
        .unwrap();
        let rep = sync_one(&data.join(DIR), USER, &enabled(&r)).unwrap();
        assert_eq!(
            rep.trashed,
            vec!["one".to_owned()],
            "reason: old_not_trashed"
        );
        assert!(rep.held.is_empty(), "reason: source_change_said_held");
        assert!(
            std::fs::read_to_string(copy.join("SKILL.md"))
                .unwrap()
                .ends_with("more\n"),
            "reason: source_change_not_given"
        );
        remove_all(&h).unwrap();
    }

    /// A skill with a link in it is not given (links are never followed); with no skill at
    /// all no flag is added, and the flag is added at the end otherwise.
    #[cfg(unix)]
    #[test]
    fn a_skill_with_a_link_is_not_given_and_no_skill_adds_no_flag() {
        let (h, r) = home("link");
        let data = h.join("data");
        skill(&r.source, "linky", "");
        std::fs::write(h.join("secret"), "s").unwrap();
        std::os::unix::fs::symlink(h.join("secret"), r.source.join("linky").join("x")).unwrap();
        turn_on(&r, "linky");
        assert!(
            read_tree(&r.source.join("linky")).is_none(),
            "reason: link_followed"
        );
        assert_eq!(
            sync_with(&data, Some(&r), BTreeMap::new()),
            None,
            "reason: link_skill_given"
        );
        assert!(std::fs::symlink_metadata(user_skills(&data).join("linky")).is_err());
        let mut argv = vec!["claude".to_owned()];
        assert!(!add_flag(&mut argv, None));
        assert_eq!(argv, vec!["claude".to_owned()], "reason: flag_without_dir");
        assert!(add_flag(&mut argv, Some(Path::new("/d/p"))));
        assert_eq!(argv[1..], [FLAG.to_owned(), "/d/p".to_owned()]);
        remove_all(&h).unwrap();
    }

    /// The table: each of aibd's own skills is its tree SHA, its name a skill name, its paths
    /// plain; the old copies kept are only the newest.
    #[test]
    fn aibds_own_skills_are_their_table_sha() {
        for b in BUNDLED {
            let files: Files = b
                .files
                .iter()
                .map(|(p, x)| ((*p).to_owned(), x.to_vec()))
                .collect();
            assert_eq!(tree_of(&files), b.tree, "reason: table_sha {}", b.name);
            assert!(
                skills_page::name_ok(b.name),
                "reason: bundled_name {}",
                b.name
            );
            for (p, _) in b.files {
                assert!(
                    p.split('/').all(|s| !s.is_empty() && s != "." && s != ".."),
                    "{p}"
                );
            }
        }
        assert_eq!(aib_names().len(), BUNDLED.len());
        // the tree is the page's own (skills_page::walk)
        let d = tmp("tree");
        skill(&d, "t", "");
        std::fs::create_dir_all(d.join("t").join("scripts")).unwrap();
        std::fs::write(d.join("t").join("scripts").join("a.sh"), "echo").unwrap();
        let files = read_tree(&d.join("t")).unwrap();
        assert_eq!(
            Some(tree_of(&files)),
            skills_page::walk(&d.join("t")).tree,
            "reason: tree_differs"
        );
        // a bundled skill is written from its bytes and checked as one turned on is
        let root = d.join("root");
        let mut want = BTreeMap::new();
        want.insert("t".to_owned(), Source::Dir(d.join("t")));
        let rep = sync_one(&root, AIB, &want).unwrap();
        assert_eq!(rep.carried, vec!["t".to_owned()]);
        // the bins keep the newest
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for i in 0..KEEP_OLD + 3 {
            std::fs::create_dir_all(bin.join(format!("{i:020}-x"))).unwrap();
        }
        prune(&bin).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&bin)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), KEEP_OLD, "reason: bin_not_pruned");
        assert_eq!(left[0], format!("{:020}-x", 3), "reason: newest_pruned");
        remove_all(&d).unwrap();
    }

    /// Both starts of a claude seat (an open, a restart) bring the plugins up to date and give
    /// the folder; an open's dry run does not.
    #[test]
    fn both_starts_of_a_claude_seat_give_the_plugins() {
        let open = include_str!("seats.rs");
        let restart = include_str!("revive.rs");
        for (src, add) in [
            (open, "crate::seat_plugins::add_flag(a, dir.as_deref());"),
            (
                restart,
                "crate::seat_plugins::add_flag(&mut argv, dir.as_deref());",
            ),
        ] {
            assert_eq!(
                src.matches(add).count(),
                1,
                "reason: start_without_plugins {add}"
            );
            assert_eq!(
                src.matches("let dir = crate::seat_plugins::for_seat(plugin_data).await;")
                    .count(),
                1,
                "reason: start_not_synced"
            );
        }
        assert!(
            open.contains(
                "        if !req.dry_run {\n            let dir = crate::seat_plugins::for_seat"
            ),
            "reason: dry_run_synced"
        );
        // the version says it, so the page's Skill words can
        let version = include_str!("workspace.rs");
        assert_eq!(
            version
                .matches(concat!("\"seat_plugins\"", ": true,"))
                .count(),
            1,
            "reason: not_said_in_version"
        );
    }
}
