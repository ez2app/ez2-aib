//! What a project is right now. Two answers, for two questions:
//! - [`hash`]: is it the very same project as then? Every file by path and bytes; installed
//!   packages by path, size and time of change (there are too many of them to read each time);
//! - [`mark`]: did anything move while a round ran? Every file by path, size and time.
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
    "DerivedData",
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
    place: In,
}

/// Every file, in a fixed order; none when it is not known whole.
fn files(root: &Path) -> Option<Vec<File>> {
    let croot = root.canonicalize().ok()?;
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
                    In::Source if BUILT.contains(&name) => In::Built,
                    p => p,
                };
                dirs.push((path, place));
                continue;
            }
            let link = kind.is_symlink();
            if link {
                // only one that stays inside: what it leads to is looked at where it lies.
                // Installed packages may lead to one program outside (`.venv/bin/python`)
                let t = path.canonicalize().ok()?;
                let program = place == In::Packages && t.is_file();
                if !t.starts_with(&croot) && !program {
                    return None;
                }
            } else if !kind.is_file() {
                return None;
            }
            out.push(File {
                rel: path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/"),
                path,
                link,
                place,
            });
            if out.len() > FILES_MAX {
                return None;
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Some(out)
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
    for f in files(root)? {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The project's own files and its installed packages: nothing a check does changes these.
    pub source: String,
    /// What a build writes.
    pub built: String,
}

pub fn mark(root: &Path) -> Option<Mark> {
    let (mut source, mut built) = (Sha256::new(), Sha256::new());
    for f in files(root)? {
        let h = if f.place == In::Built {
            &mut built
        } else {
            &mut source
        };
        put(h, f.rel.as_bytes());
        put(h, &seen(&f)?);
    }
    Some(Mark {
        source: hex(&source.finalize()),
        built: hex(&built.finalize()),
    })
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
        for f in ["__pycache__/a.pyc", "node_modules/.cache/x", ".git/index"] {
            put(f, "1");
            assert_eq!(hash(r).unwrap(), last.0, "reason: notes_counted {f}");
        }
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
        assert_eq!(mark(d.path()), None, "reason: link_out_taken");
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
        let a = e(&[("API", "1"), ("PWD", "/a")]);
        assert_eq!(a, e(&[("PWD", "/b"), ("API", "1")]));
        assert_ne!(a, e(&[("API", "2"), ("PWD", "/a")]), "reason: value_missed");
        assert_ne!(a, e(&[("API", "1"), ("NEW", "")]), "reason: name_missed");
    }
}
