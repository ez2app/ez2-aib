//! Reading what somebody else wrote, and writing so that a kill leaves the old file or the new one.
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

use nix::fcntl::OFlag;

#[derive(Debug, PartialEq, Eq)]
pub enum Read1 {
    Bytes(Vec<u8>),
    Absent,
    /// a link, not a plain file, another owner, too open, too large, or it does not read
    Bad,
}

/// `owner` must own it; none of the bits in `closed` may be set. Never follows a link in the last part
/// of the path and never waits on a pipe.
pub fn read(path: &Path, owner: u32, closed: u32, max: u64) -> Read1 {
    let flags = (OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits();
    let f = match OpenOptions::new().read(true).custom_flags(flags).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Read1::Absent,
        Err(_) => return Read1::Bad,
    };
    let Ok(m) = f.metadata() else {
        return Read1::Bad;
    };
    if !m.is_file() || m.uid() != owner || m.mode() & closed != 0 || m.len() > max {
        return Read1::Bad;
    }
    let mut b = Vec::new();
    match f.take(max + 1).read_to_end(&mut b) {
        Ok(n) if n as u64 <= max => Read1::Bytes(b),
        _ => Read1::Bad,
    }
}

pub fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// A new file beside it, on the disk, then renamed over it, and the folder on the disk too.
pub fn replace(dir: &Path, name: &str, bytes: &[u8], mode: u32) -> io::Result<()> {
    let tmp = dir.join(format!(".new-{name}"));
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, dir.join(name))?;
    sync_dir(dir)
}

pub fn private_dir(dir: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

/// The operations waiting in `ready`, oldest first, and whether something else is in there.
pub fn waiting(ready: &Path) -> io::Result<(Vec<String>, bool)> {
    let (mut ops, mut odd) = (Vec::new(), false);
    for e in fs::read_dir(ready)? {
        let e = e?;
        let name = e.file_name();
        match name
            .to_str()
            .and_then(|n| n.strip_suffix(".json"))
            .filter(|o| crate::notice::op_ok(o))
        {
            // gone between the two reads: the root side just moved it
            Some(op) => match e.metadata() {
                Ok(m) => ops.push((m.mtime(), op.to_string())),
                Err(x) if x.kind() == io::ErrorKind::NotFound => {}
                Err(x) => return Err(x),
            },
            None => odd = true,
        }
    }
    ops.sort();
    Ok((ops.into_iter().map(|(_, o)| o).collect(), odd))
}

/// The registered owners of one customer: 1 to 10 plain addresses, one a line. Anything else is no list.
pub fn owners(dir: &Path, tenant: &str, owner: u32) -> Result<Vec<String>, &'static str> {
    let b = match read(&dir.join(tenant), owner, 0o027, 4096) {
        Read1::Bytes(b) => b,
        Read1::Absent => return Err("no-owner-list"),
        Read1::Bad => return Err("owner-list-not-read"),
    };
    let s = String::from_utf8(b).map_err(|_| "owner-list-not-read")?;
    let mut l: Vec<String> = s.lines().map(String::from).collect();
    if l.is_empty() {
        return Err("owner-list-empty");
    }
    if l.len() > 10 || !l.iter().all(|a| crate::ses::address_ok(a)) {
        return Err("owner-list-line");
    }
    l.sort();
    l.dedup();
    Ok(l)
}
