// SPDX-License-Identifier: Apache-2.0
//! The card sshd's own list of revoked keys (`RevokedKeys`), made out of the stopped list
//! (DESIGN-gate-roster r5 §4): what still holds when the host goes back to a program that does
//! not read the stopped list.
//!
//! sshd lets **nobody** in when this file is broken, so it is always made whole under another
//! name, listed by `ssh-keygen` itself, and takes the name only when it holds exactly the
//! connection keys of the stopped list, no more and no fewer.
//!
//! [`remake`] is called inside [`crate::stoplist::add_then`], with the stopped list's lock held.
//! Linux host only; nothing here is for Windows.

use crate::stoplist::{Kind, Stopped};
use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine as _;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::Path;

/// Runs `ssh-keygen` with these words, within a time limit; its standard output when it ended
/// with 0.
pub type Keygen<'a> = &'a dyn Fn(&[&str]) -> Option<String>;

/// Makes the revocation list at `path` again out of `stopped`. `Err` is the word for what could
/// not be done; the file at `path` is then the one that was there.
pub fn remake(stopped: &Stopped, path: &Path, keygen: Keygen) -> Result<(), &'static str> {
    let want: BTreeSet<&str> = stopped
        .rows()
        .iter()
        .filter(|r| r.kind == Kind::Key)
        .map(|r| r.value.as_str())
        .collect();
    let spec = path.with_extension("spec");
    let new = path.with_extension("new");
    let made = make(&want, &spec, &new, path, keygen);
    // neither is of use to anyone once the list has its name, or could not be made
    let _ = fs::remove_file(&spec);
    let _ = fs::remove_file(&new);
    made
}

fn make(
    want: &BTreeSet<&str>,
    spec: &Path,
    new: &Path,
    path: &Path,
    keygen: Keygen,
) -> Result<(), &'static str> {
    const STAGE: &str = "revoked_keys_unwritten";
    for p in [spec, new] {
        match fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(STAGE),
        }
    }
    let lines: String = want.iter().map(|k| format!("hash: {k}\n")).collect();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(spec)
        .and_then(|mut f| f.write_all(lines.as_bytes()))
        .map_err(|_| STAGE)?;
    let (s, n) = (spec.to_str().ok_or(STAGE)?, new.to_str().ok_or(STAGE)?);
    keygen(&["-q", "-k", "-f", n, s]).ok_or("revoked_keys_not_made")?;
    let listed = keygen(&["-Q", "-l", "-f", n]).ok_or("revoked_keys_not_listed")?;
    if listed_keys(&listed).ok_or("revoked_keys_not_listed")?
        != want.iter().map(|k| (*k).to_owned()).collect()
    {
        return Err("revoked_keys_differ");
    }
    File::open(new)
        .and_then(|f| {
            f.set_permissions(fs::Permissions::from_mode(0o644))?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(new, path))
        .and_then(|()| File::open(path.parent().unwrap_or(Path::new("/")))?.sync_all())
        .map_err(|_| STAGE)
}

/// The keys `ssh-keygen -Q -l` lists, as `SHA256:<base64>`. It prints `# KRL version …` first
/// and every key as `hash: SHA256:<64 hex>`. `None` when that first line is not there or any
/// other line is: a list that revokes something this program did not put there is not ours.
fn listed_keys(text: &str) -> Option<BTreeSet<String>> {
    if !text.starts_with("# KRL version ") {
        return None;
    }
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let hex = l.strip_prefix("hash: SHA256:")?;
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let bytes: Vec<u8> = (0..64)
                .step_by(2)
                .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
                .collect::<Option<_>>()?;
            Some(format!("SHA256:{}", STANDARD_NO_PAD.encode(bytes)))
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{empty, place, Scratch, FP_A, FP_B};
    use crate::stoplist::{add, add_then, Kind};

    /// [`FP_A`] as `ssh-keygen -Q -l` of OpenSSH 9.9 printed it.
    const HEX_A: &str = "f7c0381f9f6cd50546854d259c6f055674d3fdbf4d965ace6295f86dad0abb65";
    const HEAD: &str = "# KRL version 0\n# Generated at 20261210T161122\n\n";

    fn real(words: &[&str]) -> Option<String> {
        let out = std::process::Command::new("ssh-keygen")
            .args(words)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).unwrap())
    }

    fn keys(fps: &[&str]) -> Vec<(Kind, String)> {
        fps.iter().map(|f| (Kind::Key, (*f).to_owned())).collect()
    }

    #[test]
    fn the_listing_is_read_as_the_stopped_list_writes_keys() {
        let one = format!("{HEAD}hash: SHA256:{HEX_A}\n");
        assert_eq!(listed_keys(&one), Some([FP_A.to_owned()].into()));
        assert_eq!(listed_keys(HEAD), Some(BTreeSet::new()));
        for bad in [
            String::new(),
            format!("hash: SHA256:{HEX_A}\n"),
            format!("{HEAD}hash: SHA256:{}\n", &HEX_A[2..]),
            format!("{HEAD}serial: 7\n"),
            format!("{HEAD}hash: SHA256:{HEX_A}\nkey: AAAA\n"),
        ] {
            assert_eq!(listed_keys(&bad), None, "reason: {bad:?}");
        }
    }

    /// With the machine's own `ssh-keygen`: none, one, two keys; an `sshkey` line is not in it;
    /// nothing is left beside it.
    #[test]
    fn it_holds_exactly_the_connection_keys() {
        let d = Scratch::new("krl");
        empty(&d.0);
        let krl = d.0.join("revoked.krl");
        for n in 0..3 {
            let mut what = keys(&[FP_A, FP_B][..n]);
            what.push((Kind::SshKey, format!("t-aaa/{FP_B}")));
            let p = place(&d.0);
            let made = add_then(&p, 7, &what, "ref-1", |_| true, |s| remake(s, &krl, &real));
            assert_eq!(made, Ok(Ok(())));
            let listed = real(&["-Q", "-l", "-f", krl.to_str().unwrap()]).unwrap();
            let want: BTreeSet<String> =
                [FP_A, FP_B][..n].iter().map(|f| (*f).to_owned()).collect();
            assert_eq!(listed_keys(&listed), Some(want), "reason: exactly_{n}");
        }
        assert!(!krl.with_extension("spec").exists() && !krl.with_extension("new").exists());
    }

    /// A key too few, a key too many, a listing that fails, a file that was not made: the list
    /// that was there stays, byte for byte.
    #[test]
    fn a_wrong_one_never_takes_the_name() {
        let d = Scratch::new("krl");
        empty(&d.0);
        let krl = d.0.join("revoked.krl");
        fs::write(&krl, "the one before").unwrap();
        let s = add(&place(&d.0), 7, &keys(&[FP_A]), "ref-1").unwrap();
        let hash = format!("hash: SHA256:{HEX_A}\n");
        let more = format!("hash: SHA256:{}\n", "0".repeat(64));
        for (listing, word) in [
            (Some(HEAD.to_owned()), "revoked_keys_differ"),
            (Some(format!("{HEAD}{hash}{more}")), "revoked_keys_differ"),
            (Some("odd".to_owned()), "revoked_keys_not_listed"),
            (None, "revoked_keys_not_listed"),
        ] {
            let fake = |w: &[&str]| {
                if w[0] == "-Q" {
                    return listing.clone();
                }
                fs::write(w[3], "new").unwrap();
                Some(String::new())
            };
            assert_eq!(remake(&s, &krl, &fake), Err(word), "reason: {listing:?}");
            assert_eq!(fs::read_to_string(&krl).unwrap(), "the one before");
        }
        assert_eq!(
            remake(&s, &krl, &|_| None),
            Err("revoked_keys_not_made"),
            "reason: not_made"
        );
        assert_eq!(fs::read_to_string(&krl).unwrap(), "the one before");
    }
}
