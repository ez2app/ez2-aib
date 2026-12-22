//! Is the whole project what it was? One sum over every name, kind, right and byte in it, also of
//! what git does not follow (`node_modules`, `.env`, what was built). Only `.git` itself is left out.
//!
//! No sum is kept from before by a file's size and time: what `npm` unpacks carries a time of long
//! ago, and a tool can put any time on a file. Everything is read each time.

use crate::print::hex;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// More than this and it is not looked through: the tests are run.
const MOST_FILES: usize = 1_000_000;
const MOST_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// One thing in the project.
struct Thing {
    at: PathBuf,
    name: OsString,
    what: String,
    /// Its bytes are to be summed.
    read: bool,
}

/// The sum, or in a few words why there is none.
pub fn sum(root: &Path) -> Result<String, String> {
    let mut all = walk(root)?;
    all.sort_by(|a, b| a.name.cmp(&b.name));
    let to_read: Vec<usize> = (0..all.len()).filter(|n| all[*n].read).collect();
    let sums = read_all(&all, &to_read)?;
    let mut h = Sha256::new();
    let mut put = |b: &[u8]| {
        h.update((b.len() as u64).to_le_bytes());
        h.update(b);
    };
    let mut sums = sums.iter();
    let own = std::fs::metadata(root).map_err(|e| said("gone", root, root, &e))?;
    put(rights(&own).as_bytes());
    for t in &all {
        put(t.name.as_encoded_bytes());
        put(t.what.as_bytes());
        if t.read {
            put(sums.next().map_or(&[][..], |s| &s[..]));
        }
    }
    Ok(hex(&h.finalize()))
}

fn walk(root: &Path) -> Result<Vec<Thing>, String> {
    let mut out = Vec::new();
    let mut bytes = 0_u64;
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let bad = |e: std::io::Error| said("cannot-list", root, &dir, &e);
        for e in std::fs::read_dir(&dir).map_err(bad)? {
            let e = e.map_err(bad)?;
            if e.file_name() == ".git" {
                continue;
            }
            let at = e.path();
            let m = std::fs::symlink_metadata(&at).map_err(|e| said("gone", root, &at, &e))?;
            let kind = m.file_type();
            let (mut what, mut read) = (rights(&m), false);
            if kind.is_dir() {
                what.push_str(" dir");
                todo.push(at.clone());
            } else if kind.is_file() {
                bytes += m.len();
                read = true;
            } else if kind.is_symlink() {
                let to = std::fs::read_link(&at).map_err(|e| said("link", root, &at, &e))?;
                what = format!("link {}", hex(to.as_os_str().as_encoded_bytes()));
                match std::fs::canonicalize(&at) {
                    Ok(real) if real.starts_with(root) => {}
                    // what is behind it is no part of the project, and is looked at all the same
                    Ok(real) if real.is_file() => {
                        bytes += std::fs::metadata(&real).map_or(0, |m| m.len());
                        read = true;
                    }
                    Ok(_) => return Err(format!("link-out:{}", name_in(root, &at))),
                    Err(_) => what.push_str(" to nothing"),
                }
            } else {
                what.push_str(other(&m));
            }
            let name = at.strip_prefix(root).unwrap_or(&at).as_os_str().to_owned();
            out.push(Thing {
                at,
                name,
                what,
                read,
            });
            if out.len() > MOST_FILES || bytes > MOST_BYTES {
                return Err("project-too-big".into());
            }
        }
    }
    Ok(out)
}

fn name_in(root: &Path, at: &Path) -> String {
    let r = at.strip_prefix(root).unwrap_or(at);
    match cfg!(windows) {
        true => r.to_string_lossy().replace('\\', "/"),
        false => r.to_string_lossy().into_owned(),
    }
}

fn said(what: &str, root: &Path, at: &Path, e: &std::io::Error) -> String {
    format!("{what}:{} ({})", name_in(root, at), e.kind())
}

/// What one thread got: which file, and its sum.
type Part = Vec<(usize, [u8; 32])>;

/// The sums of the files at these places, in their order, by as many threads as help.
fn read_all(all: &[Thing], at: &[usize]) -> Result<Vec<[u8; 32]>, String> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let work = || {
        let mut got = Vec::new();
        let mut room = vec![0_u8; 256 * 1024];
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let Some(i) = at.get(n) else {
                return Ok(got);
            };
            let one = one(&all[*i].at, &mut room)
                .map_err(|e| format!("unreadable:{} ({})", all[*i].name.display(), e.kind()))?;
            got.push((n, one));
        }
    };
    let parts: Vec<Result<Part, String>> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        hands
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("unreadable".into())))
            .collect()
    });
    let mut out = vec![[0; 32]; at.len()];
    for p in parts {
        for (n, s) in p? {
            out[n] = s;
        }
    }
    Ok(out)
}

fn one(p: &Path, room: &mut [u8]) -> std::io::Result<[u8; 32]> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    loop {
        match f.read(room) {
            Ok(0) => return Ok(h.finalize().into()),
            Ok(n) => h.update(&room[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(unix)]
fn rights(m: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt as _;
    format!("{:o} {}:{}", m.mode() & 0o7777, m.uid(), m.gid())
}

#[cfg(not(unix))]
fn rights(m: &std::fs::Metadata) -> String {
    m.permissions().readonly().to_string()
}

#[cfg(unix)]
fn other(m: &std::fs::Metadata) -> &'static str {
    use std::os::unix::fs::FileTypeExt as _;
    let t = m.file_type();
    if t.is_fifo() {
        " pipe"
    } else if t.is_socket() {
        " socket"
    } else {
        " device"
    }
}

#[cfg(not(unix))]
fn other(_: &std::fs::Metadata) -> &'static str {
    " other"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bench() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(d.path()).unwrap().join("p");
        for f in ["src/a.js", "node_modules/x/index.js", ".env", "dist/out"] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, f).unwrap();
        }
        (d, root)
    }

    #[test]
    fn anything_that_is_another_thing_is_another_sum() {
        type Do = fn(&Path);
        let ways: &[Do] = &[
            |r| std::fs::write(r.join("src/a.js"), "src/b.js").unwrap(), // as long as before
            |r| std::fs::write(r.join("node_modules/x/index.js"), "").unwrap(),
            |r| std::fs::write(r.join(".env"), "A=1").unwrap(),
            |r| std::fs::write(r.join("dist/new"), "").unwrap(),
            |r| std::fs::create_dir(r.join("empty")).unwrap(),
            |r| std::fs::remove_file(r.join("dist/out")).unwrap(),
            |r| std::fs::rename(r.join("dist/out"), r.join("dist/our")).unwrap(),
        ];
        for (n, way) in ways.iter().enumerate() {
            let (_d, root) = bench();
            let was = sum(&root).unwrap();
            assert_eq!(sum(&root).unwrap(), was);
            way(&root);
            assert_ne!(sum(&root).unwrap(), was, "{n}");
        }
    }

    #[test]
    fn a_time_put_back_hides_nothing_and_a_new_time_is_no_change() {
        let (_d, root) = bench();
        let f = root.join("src/a.js");
        let was = sum(&root).unwrap();
        let at = std::fs::metadata(&f).unwrap().modified().unwrap();
        std::fs::write(&f, "src/b.js").unwrap();
        let open = || std::fs::File::options().write(true).open(&f).unwrap();
        open().set_modified(at).unwrap();
        assert_ne!(sum(&root).unwrap(), was);
        std::fs::write(&f, "src/a.js").unwrap();
        open().set_modified(std::time::UNIX_EPOCH).unwrap();
        assert_eq!(sum(&root).unwrap(), was);
    }

    #[test]
    fn git_s_own_folder_is_left_out() {
        let (_d, root) = bench();
        let was = sum(&root).unwrap();
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/index"), "1").unwrap();
        assert_eq!(sum(&root).unwrap(), was);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_rights() {
        use std::os::unix::fs::{symlink, PermissionsExt as _};
        let (d, root) = bench();
        let out = std::fs::canonicalize(d.path()).unwrap();
        std::fs::write(out.join("o"), "1").unwrap();
        symlink("src/a.js", root.join("in")).unwrap();
        symlink(out.join("o"), root.join("out")).unwrap();
        symlink("nowhere", root.join("dead")).unwrap();
        let mut last = sum(&root).unwrap();
        let mut other = |n: &str| {
            let now = sum(&root).unwrap();
            assert_ne!(now, last, "{n}");
            last = now;
        };
        std::fs::write(out.join("o"), "2").unwrap();
        other("what a link out of the project leads to");
        std::fs::remove_file(root.join("in")).unwrap();
        symlink("dist/out", root.join("in")).unwrap();
        other("where a link leads");
        std::fs::write(root.join("nowhere"), "").unwrap();
        other("a dead link that leads somewhere");
        let x = root.join("src/a.js");
        std::fs::set_permissions(&x, std::fs::Permissions::from_mode(0o755)).unwrap();
        other("rights");
        symlink(&out, root.join("far")).unwrap();
        assert_eq!(sum(&root).unwrap_err(), "link-out:far");
    }
}
