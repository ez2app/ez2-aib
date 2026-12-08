//! `aibd ctl login-key init` (PLAN-login-ticket-issue-aibd-08de5-1205 r1 §2, slice 3 commit 2):
//! the ML-DSA-65 key the root login run ticket's post-quantum half is signed with.
//!
//! - Kept in `<data>/login-key/`: [`SEED`] (the 32-byte FIPS 204 seed, the only secret; 0600, in
//!   a 0700 folder) and [`PUBLIC`] (the one line the host's `mldsa65` key file takes, read back by
//!   the same [`aib_login_ticket::parse_keys`] the gate uses; 0644).
//! - Never replaces a key: a folder that already holds either file is refused, and both files are
//!   made with `create_new`. Changing the key is its own step (`rotate`, not in this slice).
//! - This key does not stop an AI of the same account (spec §2): it is there for post-quantum.
//!   The owner's gate is the Secure Enclave signature over the same ticket.
//! - Unix only: tickets are issued on macOS (consent's Touch ID); Windows issues none
//!   (f163c N, r1).

use std::path::{Path, PathBuf};

use aib_login_ticket::mldsa::SigningKey;

/// The folder under aibd's data directory.
pub const DIR: &str = "login-key";
/// The seed file (secret).
pub const SEED: &str = "mldsa65.seed";
/// The public key line, ready for the host sheet.
pub const PUBLIC: &str = "mldsa65.pub";

/// `<data>/login-key`.
pub fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

/// Make the key from `seed` (the caller draws it from the system's random source) and return the
/// public key line. Refused when either file is already there; on a failure after the seed file
/// was written, what this call wrote is removed again.
#[cfg(unix)]
pub fn init(data: &Path, seed: &[u8; SigningKey::SEED_LEN]) -> Result<String, String> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let d = dir(data);
    let (s, p) = (d.join(SEED), d.join(PUBLIC));
    for f in [&s, &p] {
        // a link counts as there: symlink_metadata, not exists()
        if std::fs::symlink_metadata(f).is_ok() {
            return Err(format!(
                "login_key_exists: {} is already there; a login key is never replaced here",
                f.display()
            ));
        }
    }
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&d)
        .map_err(|e| format!("{}: {e}", d.display()))?;
    // a folder that was already there keeps its own mode: it must not let others in
    let mode = std::fs::symlink_metadata(&d)
        .map_err(|e| format!("{}: {e}", d.display()))?
        .permissions()
        .mode();
    if mode & 0o077 != 0 {
        return Err(format!(
            "login_key_dir_open: {} is mode {:o}; make it 0700 first",
            d.display(),
            mode & 0o777
        ));
    }
    let line = aib_login_ticket::key_line("mldsa65", &SigningKey::from_seed(seed).public_bytes());
    let write = |f: &Path, bytes: &[u8], mode: u32| -> Result<(), String> {
        let mut h = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(f)
            .map_err(|e| format!("{}: {e}", f.display()))?;
        // the mode above is cut by the process umask (a launchd job with Umask 077 made the
        // public file 0600): set it on the open file, so it is what this says whatever the umask
        h.set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(|e| format!("{}: {e}", f.display()))?;
        h.write_all(bytes)
            .and_then(|()| h.sync_all())
            .map_err(|e| format!("{}: {e}", f.display()))
    };
    write(&s, seed, 0o600)?;
    if let Err(e) = write(&p, line.as_bytes(), 0o644) {
        let _ = std::fs::remove_file(&s);
        let _ = std::fs::remove_file(&p);
        return Err(e);
    }
    Ok(line)
}

#[cfg(not(unix))]
pub fn init(_data: &Path, _seed: &[u8; SigningKey::SEED_LEN]) -> Result<String, String> {
    Err("login_key_unix_only: login tickets are issued on macOS only".into())
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn login_key_file_is_0600() {
        let t = tempfile::tempdir().unwrap();
        let line = init(t.path(), &[3u8; 32]).unwrap();
        let d = dir(t.path());
        assert_eq!(mode(&d), 0o700, "reason: dir_0700");
        assert_eq!(mode(&d.join(SEED)), 0o600, "reason: seed_0600");
        assert_eq!(mode(&d.join(PUBLIC)), 0o644, "reason: public_0644");
        assert_eq!(
            std::fs::read(d.join(SEED)).unwrap(),
            [3u8; 32],
            "reason: seed_kept"
        );
        assert_eq!(
            std::fs::read_to_string(d.join(PUBLIC)).unwrap(),
            line,
            "reason: public_line_is_the_answer"
        );
    }

    /// Run only as the child of [`login_key_modes_hold_under_umask_077`]: the umask is the whole
    /// process's, so it is set in a process of its own, never in the threaded test run.
    #[test]
    #[ignore = "run only as the child of the umask test"]
    fn login_key_umask_child() {
        login_key_file_is_0600();
    }

    /// #940 rust macOS on mini-ez2aib (launchd `Umask` 63): `mode(0o644)` alone gave 0600.
    #[test]
    fn login_key_modes_hold_under_umask_077() {
        let exe = std::env::current_exe().unwrap();
        // the test binary's path goes as an argument ($1), never into the shell text
        let out = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "umask 077 && exec \"$1\" --exact login_key::tests::login_key_umask_child --ignored --nocapture",
                "sh",
            ])
            .arg(&exe)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("1 passed"), "reason: child_ran {said}");
        assert!(
            out.status.success(),
            "reason: modes_under_umask_077 {said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn login_key_init_refuses_when_a_key_is_there() {
        let t = tempfile::tempdir().unwrap();
        let first = init(t.path(), &[3u8; 32]).unwrap();
        let again = init(t.path(), &[4u8; 32]).unwrap_err();
        assert!(
            again.starts_with("login_key_exists"),
            "reason: refused {again}"
        );
        // nothing changed
        let d = dir(t.path());
        assert_eq!(
            std::fs::read(d.join(SEED)).unwrap(),
            [3u8; 32],
            "reason: seed_untouched"
        );
        assert_eq!(
            std::fs::read_to_string(d.join(PUBLIC)).unwrap(),
            first,
            "reason: public_untouched"
        );
        // either file alone is enough to refuse, a link included
        let t2 = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir(t2.path())).unwrap();
        std::os::unix::fs::symlink("/nonexistent", dir(t2.path()).join(PUBLIC)).unwrap();
        let e = init(t2.path(), &[3u8; 32]).unwrap_err();
        assert!(
            e.starts_with("login_key_exists"),
            "reason: dangling_link_refused {e}"
        );
        assert!(
            std::fs::symlink_metadata(dir(t2.path()).join(SEED)).is_err(),
            "reason: no_seed_written"
        );
    }

    #[test]
    fn an_open_login_key_folder_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let d = dir(t.path());
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        let e = init(t.path(), &[3u8; 32]).unwrap_err();
        assert!(
            e.starts_with("login_key_dir_open"),
            "reason: open_dir_refused {e}"
        );
        assert!(
            std::fs::symlink_metadata(d.join(SEED)).is_err(),
            "reason: nothing_written"
        );
    }

    /// The line aibd writes is the host gate's `mldsa65` key file, read by the gate's own parser.
    #[test]
    fn the_login_key_line_is_what_the_gate_reads() {
        let t = tempfile::tempdir().unwrap();
        let line = init(t.path(), &[5u8; 32]).unwrap();
        let o = aib_login_ticket::testkit::owner(5);
        let (p256, _) = aib_login_ticket::testkit::key_files(&o);
        assert!(
            aib_login_ticket::parse_keys(Some(&p256), Some(&line)).is_ok(),
            "reason: gate_parses_line"
        );
        assert_eq!(
            line,
            aib_login_ticket::key_line(
                "mldsa65",
                &SigningKey::from_seed(&[5u8; 32]).public_bytes()
            ),
            "reason: line_from_seed"
        );
    }
}
