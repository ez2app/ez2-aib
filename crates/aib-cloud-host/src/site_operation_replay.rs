//! Persist plan consumption before any opening or archiving side effects.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum Consumption {
    New,
    Existing(String),
}

fn operation_id_valid(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 25
        && b[8] == b'T'
        && &b[15..17] == b"Z-"
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
        && b[17..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// Under the host operation lock, record a verified plan identifier before
/// applying its action. `dir` must be the host-owned plan consumption directory.
/// A failed or incomplete marker stops dispatch and must be inspected by maintenance.
#[cfg(unix)]
pub fn consume(dir: &Path, plan_id: &str, operation_id: &str) -> io::Result<Consumption> {
    use std::os::unix::fs::OpenOptionsExt;

    if plan_id.len() != 64
        || !plan_id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        || !operation_id_valid(operation_id)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid operation identity",
        ));
    }
    let path = dir.join(plan_id);
    let flags = nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(flags)
        .open(&path)
    {
        Ok(mut marker) => {
            writeln!(marker, "{operation_id}")?;
            marker.sync_all()?;
            File::open(dir)?.sync_all()?;
            Ok(Consumption::New)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let marker = OpenOptions::new()
                .read(true)
                .custom_flags(flags)
                .open(&path)?;
            if !marker.metadata()?.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid consumption marker",
                ));
            }
            let mut id = String::new();
            marker.take(27).read_to_string(&mut id)?;
            let id = id
                .strip_suffix('\n')
                .filter(|id| operation_id_valid(id))
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "incomplete consumption marker")
                })?;
            Ok(Consumption::Existing(id.to_owned()))
        }
        Err(e) => Err(e),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_consumed_plan_returns_the_original_operation_without_replacing_it() {
        let dir = std::env::temp_dir().join(format!(
            "ez2-site-replay-{}-{:x}",
            std::process::id(),
            getrandom::u64().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let plan = "ab".repeat(32);
        let first = "20261201T120000Z-01234567";
        let other = "20261201T120001Z-01234568";
        assert_eq!(consume(&dir, &plan, first).unwrap(), Consumption::New);
        assert_eq!(
            consume(&dir, &plan, other).unwrap(),
            Consumption::Existing(first.to_owned())
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(&plan)).unwrap(),
            format!("{first}\n")
        );
        let partial = "cd".repeat(32);
        std::fs::write(dir.join(&partial), b"incomplete").unwrap();
        assert_eq!(
            consume(&dir, &partial, other).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        std::fs::remove_file(dir.join(plan)).unwrap();
        std::fs::remove_file(dir.join(partial)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
