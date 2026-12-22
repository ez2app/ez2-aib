//! What a project is right now. Two answers, for two questions:
//! - [`hash`]: is it the very same project as then? Every file by path and bytes; installed
//!   packages by path, size and time of change (there are too many of them to read each time);
//! - [`mark`]: did anything move while a round ran? The project's own files by path and bytes,
//!   the others by size and time. What git was told to leave out counts as what a build writes.
//!
//! What cannot be looked at whole (a link that leads out, too many files, a file that cannot be
//! read) makes it **not known**, never "the same".

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Tools' own notes, made again when they are gone: they decide no result.
const NOTES: &[&str] = &[
    ".git",
    ".gradle",
    ".dart_tool",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".turbo",
    ".cache",
    ".vite",
    ".nyc_output",
    ".phpunit.cache",
    "DerivedData",
    "test-results",
    "playwright-report",
    ".hypothesis",
    ".tox",
    ".nox",
    ".angular",
    ".astro",
    ".docusaurus",
    ".parcel-cache",
];
/// The same, as files: how their names end.
const NOTE_FILES: &[&str] = &[
    ".tsbuildinfo",
    ".eslintcache",
    ".stylelintcache",
    ".phpunit.result.cache",
    ".coverage",
    "next-env.d.ts",
];
/// Folders of installed packages.
const PACKAGES: &[&str] = &[
    "node_modules",
    "vendor",
    ".venv",
    "venv",
    "Pods",
    "bower_components",
];
/// Folders a build writes.
const BUILT: &[&str] = &[
    "dist",
    "build",
    "out",
    "coverage",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".output",
];
/// The same, by their way below a PHP project (Laravel, Symfony): known also where there is no git.
const BUILT_BELOW: &[&str] = &[
    "storage/logs",
    "storage/framework",
    "bootstrap/cache",
    "var/cache",
    "var/log",
];
const FILES_MAX: usize = 400_000;
const READ_FILES_MAX: usize = 50_000;
const READ_BYTES_MAX: u64 = 512 << 20;

/// A folder with nothing of the project's own to find in it.
pub fn not_source(name: &str) -> bool {
    name == "target" || [NOTES, PACKAGES, BUILT].iter().any(|l| l.contains(&name))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A hash of parts, each with its length in front: `["ab","c"]` is not `["a","bc"]`.
pub fn hash_parts<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut h = Sha256::new();
    for p in parts {
        put(&mut h, p);
    }
    hex(&h.finalize())
}

fn put(h: &mut Sha256, p: &[u8]) {
    h.update((p.len() as u64).to_le_bytes());
    h.update(p);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum In {
    Source,
    Packages,
    Built,
}

struct File {
    rel: String,
    path: PathBuf,
    link: bool,
    /// A link to something in the project, which is looked at where it lies.
    inside: bool,
    place: In,
}

/// Every file, in a fixed order, and whether that is all: a link that leads out is in it by where
/// it points, and what lies there is not known. None when a part cannot be looked at.
fn files(root: &Path) -> Option<(Vec<File>, bool)> {
    let croot = root.canonicalize().ok()?;
    let left_out = crate::round::ignored(root);
    let mut whole = true;
    let mut out: Vec<File> = Vec::new();
    let mut dirs = vec![(root.to_path_buf(), In::Source)];
    while let Some((d, place)) = dirs.pop() {
        let cargo = d.join("Cargo.toml").is_file();
        for e in std::fs::read_dir(&d).ok()? {
            let e = e.ok()?;
            let (path, kind) = (e.path(), e.file_type().ok()?);
            let name = e.file_name();
            let name = name.to_str()?;
            if kind.is_dir() {
                if NOTES.contains(&name) || (cargo && name == "target") {
                    continue;
                }
                let place = match place {
                    In::Source if PACKAGES.contains(&name) => In::Packages,
                    In::Source if BUILT.contains(&name) || made(root, &path, &left_out) => {
                        In::Built
                    }
                    p => p,
                };
                dirs.push((path, place));
                continue;
            }
            if NOTE_FILES.iter().any(|n| name.ends_with(n)) {
                continue;
            }
            let link = kind.is_symlink();
            let mut inside = false;
            if link {
                // one that stays inside: what it leads to is looked at where it lies.
                // Installed packages may lead to one program outside (`.venv/bin/python`)
                let to = path.canonicalize();
                inside = to.as_ref().is_ok_and(|t| t.starts_with(&croot));
                whole &= inside || to.is_ok_and(|t| place == In::Packages && t.is_file());
            } else if !kind.is_file() {
                return None;
            }
            let rel = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
            out.push(File {
                place: match place {
                    In::Source if !setting(name) && left_out.contains(&rel) => In::Built,
                    p => p,
                },
                rel,
                path,
                link,
                inside,
            });
            if out.len() > FILES_MAX {
                return None;
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Some((out, whole))
}

/// Is this folder one that only tools write to?
fn made(root: &Path, dir: &Path, left_out: &std::collections::BTreeSet<String>) -> bool {
    let rel = dir.strip_prefix(root).ok().and_then(Path::to_str);
    let Some(rel) = rel.map(|r| r.replace('\\', "/")) else {
        return false;
    };
    let in_php = |p: &str| {
        let above = rel.strip_suffix(p);
        above.is_some_and(|a| {
            (a.is_empty() || a.ends_with('/')) && root.join(a).join("composer.json").is_file()
        })
    };
    left_out.contains(&format!("{rel}/")) || BUILT_BELOW.iter().any(|p| in_php(p))
}

/// Left out of git because it is somebody's own, not because a tool writes it: `.env`.
fn setting(name: &str) -> bool {
    name.starts_with(".env") || name.contains(".local")
}

/// A file by its size and time of change; a link by where it points, and the file there as well.
fn seen(f: &File) -> Option<Vec<u8>> {
    if f.link {
        let mut to: Vec<u8> = std::fs::read_link(&f.path).ok()?.to_str()?.into();
        if f.path.is_file() {
            to.extend(size_and_time(&f.path.metadata().ok()?)?);
        }
        return Some(to);
    }
    size_and_time(&f.path.symlink_metadata().ok()?)
}

fn size_and_time(m: &std::fs::Metadata) -> Option<Vec<u8>> {
    let at = m.modified().ok()?;
    let ns = match at.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => i128::try_from(d.as_nanos()).ok()?,
        Err(e) => -i128::try_from(e.duration().as_nanos()).ok()?,
    };
    Some([m.len().to_le_bytes().as_slice(), &ns.to_le_bytes()].concat())
}

/// The project at `root`, or none when it is not known whole.
pub fn hash(root: &Path) -> Option<String> {
    let mut h = Sha256::new();
    let (mut n, mut bytes) = (0, 0_u64);
    let (all, whole) = files(root)?;
    if !whole {
        return None;
    }
    for f in all {
        put(&mut h, f.rel.as_bytes());
        if f.link || f.place == In::Packages {
            put(&mut h, b"seen");
            put(&mut h, &seen(&f)?);
            continue;
        }
        n += 1;
        bytes += f.path.metadata().ok()?.len();
        if n > READ_FILES_MAX || bytes > READ_BYTES_MAX {
            return None;
        }
        put(&mut h, b"read");
        put(&mut h, &std::fs::read(&f.path).ok()?);
    }
    Some(hex(&h.finalize()))
}

/// How the project looks, by names, sizes and times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The project's own files and its installed packages: as a rule nothing a check does changes
    /// these.
    pub source: String,
    /// What a build and the tools write.
    pub built: String,
    /// A link leads out of the project: what changes there is not seen.
    pub whole: bool,
}

/// A look at the project, to be held against a later one in the same round.
pub struct Look {
    pub mark: Mark,
    /// The project's own files and its packages.
    files: std::collections::BTreeMap<String, One>,
}

#[derive(Clone, PartialEq, Eq)]
struct One {
    /// Its size and time, or where it points.
    seen: Vec<u8>,
    /// The sum of its bytes; none for a link, a package's file, and those past the limit.
    read: Option<Vec<u8>>,
}

impl One {
    fn same(&self, o: &One) -> bool {
        match (&self.read, &o.read) {
            (Some(a), Some(b)) => a == b,
            _ => self.seen == o.seen,
        }
    }
}

/// Files the tools write by themselves.
const LOCK_FILES: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "composer.lock",
    "pubspec.lock",
    "go.sum",
];

fn is_lock(rel: &str) -> bool {
    LOCK_FILES.contains(&rel.rsplit('/').next().unwrap_or(rel))
}

impl Look {
    /// The project's own files that are not as they were in `old`, by name. One that a tool wrote
    /// anew with the same bytes is as it was; a lock file that a tool wrote because there was none
    /// is no change of the project.
    pub fn moved_since(&self, old: &Look) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for (p, a) in &self.files {
            let well = match old.files.get(p) {
                Some(b) => a.same(b),
                None => is_lock(p),
            };
            if !well {
                v.push(p.clone());
            }
        }
        let gone = old.files.keys().filter(|p| !self.files.contains_key(*p));
        v.extend(gone.cloned());
        v.sort();
        v
    }
}

pub fn look(root: &Path) -> Option<Look> {
    look_from(root, None)
}

/// The same, later in the round: a file whose size and time are as they were is not read again.
pub fn look_again(root: &Path, old: &Look) -> Option<Look> {
    look_from(root, Some(old))
}

fn look_from(root: &Path, old: Option<&Look>) -> Option<Look> {
    let (mut source, mut built) = (Sha256::new(), Sha256::new());
    let mut own = std::collections::BTreeMap::new();
    let (all, whole) = files(root)?;
    let (mut n, mut bytes) = (0, 0_u64);
    for f in all {
        // what it leads to in the project is looked at there
        let is = if f.link && (f.inside || !f.path.is_file()) {
            std::fs::read_link(&f.path).ok()?.to_str()?.into()
        } else {
            seen(&f)?
        };
        let mut one = One {
            seen: is,
            read: None,
        };
        if !f.link && f.place == In::Source {
            n += 1;
            bytes += f.path.metadata().ok()?.len();
            let before = old.and_then(|o| o.files.get(&f.rel));
            if let Some(b) = before.filter(|b| b.seen == one.seen) {
                one.read.clone_from(&b.read);
            } else if n <= READ_FILES_MAX && bytes <= READ_BYTES_MAX {
                one.read = Some(Sha256::digest(std::fs::read(&f.path).ok()?).to_vec());
            }
        }
        let h = if f.place == In::Built || is_lock(&f.rel) {
            &mut built
        } else {
            &mut source
        };
        put(h, f.rel.as_bytes());
        put(h, one.read.as_ref().unwrap_or(&one.seen));
        if f.place != In::Built {
            own.insert(f.rel, one);
        }
    }
    Some(Look {
        mark: Mark {
            source: hex(&source.finalize()),
            built: hex(&built.finalize()),
            whole,
        },
        files: own,
    })
}

pub fn mark(root: &Path) -> Option<Mark> {
    look(root).map(|l| l.mark)
}

/// Set anew by every shell or window; nothing a test should go by.
const NOT_COUNTED: &[&str] = &[
    "_",
    "PWD",
    "OLDPWD",
    "SHLVL",
    "TERM_SESSION_ID",
    "SHELL_SESSION_ID",
    "WINDOWID",
    "SSH_AUTH_SOCK",
    "SSH_CLIENT",
    "SSH_CONNECTION",
    "SSH_TTY",
    "WT_SESSION",
    "WT_PROFILE_ID",
    "WSL_INTEROP",
    "ITERM_SESSION_ID",
    "ITERM_PROFILE",
    "TMUX",
    "TMUX_PANE",
    "STY",
    "WEZTERM_PANE",
    "WEZTERM_UNIX_SOCKET",
    "KITTY_WINDOW_ID",
    "KITTY_PID",
    "ALACRITTY_WINDOW_ID",
    "ALACRITTY_SOCKET",
    "ALACRITTY_LOG",
    "VSCODE_IPC_HOOK_CLI",
    "VSCODE_GIT_IPC_HANDLE",
    "VSCODE_INJECTION",
    "XDG_SESSION_ID",
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
    "DBUS_SESSION_BUS_ADDRESS",
    "INVOCATION_ID",
    "JOURNAL_STREAM",
    "GNOME_TERMINAL_SCREEN",
    "GNOME_TERMINAL_SERVICE",
    "KONSOLE_DBUS_SERVICE",
    "KONSOLE_DBUS_SESSION",
    "KONSOLE_DBUS_WINDOW",
    "COLUMNS",
    "LINES",
];

/// The system, the settings (one hash over names and values together: none can be read back) and
/// the programs used.
pub fn env_hash(
    vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    programs: &[PathBuf],
) -> String {
    let mut parts: Vec<Vec<u8>> = vec![
        std::env::consts::OS.into(),
        std::env::consts::ARCH.into(),
        env!("CARGO_PKG_VERSION").into(),
    ];
    let mut vars: Vec<_> = vars
        .into_iter()
        .filter(|(k, _)| !k.to_str().is_some_and(|k| NOT_COUNTED.contains(&k)))
        .collect();
    vars.sort();
    for (k, v) in vars {
        parts.push(k.into_encoded_bytes());
        parts.push(v.into_encoded_bytes());
    }
    for p in programs {
        // a version manager's link leads to a folder with the version in its name
        let real = p.canonicalize().unwrap_or_else(|_| p.clone());
        parts.push(real.as_os_str().as_encoded_bytes().to_vec());
        let len = real.metadata().map_or(0, |m| m.len());
        parts.push(len.to_le_bytes().to_vec());
    }
    hash_parts(parts.iter().map(Vec::as_slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_that_can_change_a_result_counts() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let put = |f: &str, t: &str| {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        put("src/a.ts", "1");
        put("node_modules/x/i.js", "1");
        put("dist/a.js", "1");
        let mut last = (hash(r).unwrap(), mark(r).unwrap());
        assert_eq!((hash(r).unwrap(), mark(r).unwrap()), last);
        // each longer than before: a clock that ticks slowly hides nothing
        for f in [
            "src/a.ts",
            ".env",
            "src/new.ts",
            "node_modules/x/i.js",
            "vendor/m/m.go",
            "dist/a.js",
        ] {
            put(f, "changed");
            let now = (hash(r).unwrap(), mark(r).unwrap());
            assert_ne!(now.0, last.0, "reason: not_counted {f}");
            let built = f.starts_with("dist");
            assert_eq!(now.1.source == last.1.source, built, "reason: place {f}");
            assert_eq!(now.1.built != last.1.built, built, "reason: place {f}");
            last = now;
        }
        // what a tool notes for itself is no change of the project
        for f in [
            "__pycache__/a.pyc",
            "node_modules/.cache/x",
            ".git/index",
            "tsconfig.tsbuildinfo",
            ".phpunit.result.cache",
            "web/.eslintcache",
        ] {
            put(f, "1");
            assert_eq!(hash(r).unwrap(), last.0, "reason: notes_counted {f}");
        }
    }

    #[test]
    fn a_lock_file_a_tool_wrote_first_is_no_change_and_a_later_one_is() {
        let d = tempfile::tempdir().unwrap();
        let first = look(d.path()).unwrap();
        std::fs::write(d.path().join("Cargo.lock"), "1").unwrap();
        let second = look(d.path()).unwrap();
        assert!(second.moved_since(&first).is_empty());
        std::fs::write(d.path().join("Cargo.lock"), "longer").unwrap();
        assert_eq!(look(d.path()).unwrap().moved_since(&second), ["Cargo.lock"]);
        std::fs::remove_file(d.path().join("Cargo.lock")).unwrap();
        assert_eq!(look(d.path()).unwrap().moved_since(&second), ["Cargo.lock"]);
    }

    /// A tool that writes a file anew with the same bytes, or one git was told to leave out, changes
    /// nothing of the project; a setting of somebody's own does, also when git leaves it out.
    #[test]
    fn what_a_tool_writes_is_no_change_of_the_project() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let put = |f: &str, t: &str| {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            // a time of its own for each length, so that a slow clock hides nothing
            std::fs::write(&p, t).unwrap();
            let at = std::time::SystemTime::now() + std::time::Duration::from_secs(t.len() as u64);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(at)
                .unwrap();
        };
        let git = std::process::Command::new("git")
            .current_dir(r)
            .args(["init", "-q"])
            .status();
        put(".gitignore", "*.sqlite3\n/reports/\n.env\n");
        put("main.js", "1");
        put(".env", "A=1");
        put("sub/composer.json", "{}");
        let first = look(r).unwrap();
        // the same bytes at another time
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        let f = std::fs::File::options().write(true).open(r.join("main.js"));
        f.unwrap().set_modified(later).unwrap();
        put("sub/storage/logs/laravel.log", "x");
        if git.is_ok_and(|s| s.success()) {
            put("db.sqlite3", "x");
            put("reports/junit.xml", "x");
        }
        let second = look_again(r, &first).unwrap();
        assert!(second.moved_since(&first).is_empty(), "reason: noise");
        assert_eq!(second.mark.source, first.mark.source, "reason: noise");
        assert_ne!(
            second.mark.built, first.mark.built,
            "reason: written_missed"
        );
        put(".env", "A=2");
        put("main.js", "2");
        let third = look_again(r, &second).unwrap();
        assert_eq!(third.moved_since(&second), [".env", "main.js"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_out_makes_it_not_known() {
        let d = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a"), "1").unwrap();
        std::os::unix::fs::symlink("a", d.path().join("in")).unwrap();
        assert!(hash(d.path()).is_some());
        std::os::unix::fs::symlink(out.path(), d.path().join("out")).unwrap();
        assert_eq!(hash(d.path()), None, "reason: link_out_taken");
        // what lies there is not known, and all else is still held against a later look
        let first = look(d.path()).unwrap();
        assert!(!first.mark.whole, "reason: link_out_taken");
        std::fs::write(d.path().join("a"), "longer").unwrap();
        let moved = look(d.path()).unwrap().moved_since(&first);
        assert_eq!(moved, ["a"], "reason: change_missed");
        std::fs::remove_file(d.path().join("out")).unwrap();
        // the one program an installed environment leads to is known by its size and time
        std::fs::write(out.path().join("python"), "1").unwrap();
        std::fs::create_dir_all(d.path().join(".venv/bin")).unwrap();
        let to = d.path().join(".venv/bin/python");
        std::os::unix::fs::symlink(out.path().join("python"), to).unwrap();
        let first = hash(d.path());
        assert!(first.is_some(), "reason: environment_not_known");
        std::fs::write(out.path().join("python"), "other").unwrap();
        assert_ne!(hash(d.path()), first, "reason: program_missed");
    }

    #[test]
    fn a_setting_counts_and_the_shells_own_do_not() {
        let e =
            |v: &[(&str, &str)]| env_hash(v.iter().map(|(k, v)| ((*k).into(), (*v).into())), &[]);
        let a = e(&[("API", "1"), ("PWD", "/a"), ("WT_SESSION", "1")]);
        assert_eq!(a, e(&[("PWD", "/b"), ("API", "1")]));
        assert_ne!(a, e(&[("API", "2"), ("PWD", "/a")]), "reason: value_missed");
        assert_ne!(a, e(&[("API", "1"), ("NEW", "")]), "reason: name_missed");
    }
}
