//! The agy a seat runs: AIB's own copy of the measured version (001c4 12-12; Andy 「偵測新版就彈
//! 升級」, 5b560 「固定版本:採納」; DESIGN-agy-1529-addendum-001c4-1212).
//!
//! agy updates itself: every start looks for a newer version in the background and swaps the
//! very file it runs from, wherever that file is (measured 12-12 on 1.5.25: a plain copy in
//! another folder, and one whose file was read-only, were 1.5.29 within a minute). It has no
//! switch for this. It skips the update when the folder it runs from cannot be written
//! ("not fully accessible … skipping update"), so that is where the copy is kept:
//!
//! - `<data>/pinned/agy/<version>/agy`, the folder 0555. The user's own agy is never changed
//!   and goes on updating itself.
//! - Only a file that is byte for byte the measured one ([`ROWS`], SHA-256 and size) is copied
//!   or run from there. It is copied from the program the session policy names, after the
//!   policy's own check of it ([`crate::sessions::admit`]); nothing is downloaded.
//! - No copy and no measured file to make one from: the seat's program is the policy's, as
//!   before, and the gate's version check decides. So this never lets in what the gate refuses.
//! - The bytes are checked when a seat starts; before each turn only the version it says.
//! - Not a guard: the user's other programs can write that folder too. It keeps an update from
//!   changing what a seat runs between two turns.
//!
//! TODO Windows (and Intel Macs): no row, so a seat there runs the policy's agy as before. A
//! read-only folder does not stop a write on Windows, it needs an ACL; not measured there.

use crate::provider_fetch::{program_name, this_platform, verify_placed, FetchRow};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The folder under the data folder.
pub const FOLDER: &str = "pinned";

/// The measured file of [`aib_seatopen::AGY_MEASURED`] for each platform it was measured on:
/// platform, SHA-256, bytes.
pub const ROWS: &[(&str, &str, u64)] = &[(
    "darwin-arm64",
    "73515a20ad4c9902aabf1bb2198099eaf1d9b5d96b700c96d16dbc166a1093a4",
    275_538_896,
)];

/// This machine's row, if agy was measured on it.
fn row_here() -> Option<FetchRow> {
    let here = this_platform()?;
    ROWS.iter().find(|r| r.0 == here).map(|r| FetchRow {
        provider: "agy".to_owned(),
        version: aib_seatopen::AGY_MEASURED.to_owned(),
        platform: r.0.to_owned(),
        url: String::new(),
        sha256: r.1.to_owned(),
        size: r.2,
    })
}

/// The program an agy seat runs: the pinned copy when it is there or can be made from
/// `policy` (the real path of the program the session policy names), else `policy` itself.
pub fn program_for_seat(policy: &Path) -> PathBuf {
    let (Some(root), Some(row)) = (crate::workspace::data_file(FOLDER), row_here()) else {
        return policy.to_path_buf();
    };
    let Some(pin) = pinned(&root, &row, policy) else {
        return policy.to_path_buf();
    };
    // the user's own agy moved on: the page says a newer one is out
    let said = crate::session_policy_swap::version_kept(policy);
    let newer = newer_than(&said, aib_seatopen::AGY_MEASURED);
    *NEWER.lock().unwrap_or_else(|e| e.into_inner()) = newer;
    pin
}

/// The version of the user's own agy when it is newer than the one seats run; read when a seat
/// was last opened.
static NEWER: Mutex<Option<String>> = Mutex::new(None);

/// [`NEWER`], for the seats' view.
pub fn newer() -> Option<String> {
    NEWER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The version `printed` says when it is three numbers and above `measured`.
fn newer_than(printed: &str, measured: &str) -> Option<String> {
    let nums = |v: &str| -> Option<[u32; 3]> {
        let mut it = v.split('.').map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse::<u32>().ok())
                .flatten()
        });
        let out = [it.next()??, it.next()??, it.next()??];
        it.next().is_none().then_some(out)
    };
    let said = printed.trim();
    (nums(said)? > nums(measured)?).then(|| said.to_owned())
}

/// One at a time: two seats opened together make one copy.
static MAKING: Mutex<()> = Mutex::new(());

/// The pinned copy under `root`, made from `from` when it is not there (or no longer the
/// measured file); `None` when neither is the measured file or the copy could not be made.
fn pinned(root: &Path, row: &FetchRow, from: &Path) -> Option<PathBuf> {
    let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    let of_agy = root.join(&row.provider);
    let dir = of_agy.join(&row.version);
    let fin = dir.join(program_name(&row.provider));
    if own_folder(&dir) && verify_placed(row, &fin).is_ok() {
        return close(&dir).is_ok().then_some(fin);
    }
    // looked at before anything there is touched: a newer agy is no reason to clear the folder
    verify_placed(row, from).ok()?;
    let new = of_agy.join(format!(".new-{}", std::process::id()));
    match make(root, &of_agy, &new, &dir, row, from) {
        Ok(()) => {
            tracing::info!(version = %row.version, "agy pinned: seats run AIB's own copy");
            Some(fin)
        }
        Err(e) => {
            let _ = clear(&new);
            tracing::warn!(error = %e, "agy not pinned: seats run the one the policy names");
            None
        }
    }
}

/// Copy `from` into `new`, check the copy, and put it at `dir`, closed.
fn make(
    root: &Path,
    of_agy: &Path,
    new: &Path,
    dir: &Path,
    row: &FetchRow,
    from: &Path,
) -> std::io::Result<()> {
    let bad = |why: &'static str| std::io::Error::other(why);
    std::fs::create_dir_all(of_agy)?;
    if !own_folder(root) || !own_folder(of_agy) {
        return Err(bad("a folder on the way is a link"));
    }
    clear(new)?;
    std::fs::create_dir(new)?;
    let copy = new.join(program_name(&row.provider));
    std::fs::copy(from, &copy)?;
    // the copy, not what it was copied from: that one may be swapped at any moment
    verify_placed(row, &copy).map_err(bad)?;
    set_mode(&copy, 0o555)?;
    clear(dir)?;
    std::fs::rename(new, dir)?;
    close(dir)
}

/// A folder itself, not a link to one.
fn own_folder(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

/// Nobody writes in `dir`: what makes agy leave its own file alone.
fn close(dir: &Path) -> std::io::Result<()> {
    set_mode(dir, 0o555)
}

/// `dir` gone, closed or not; a link goes as the link.
fn clear(dir: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => {
            set_mode(dir, 0o755)?;
            std::fs::remove_dir_all(dir)
        }
        Ok(_) => std::fs::remove_file(dir),
    }
}

#[cfg(unix)]
fn set_mode(p: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

/// Windows has no mode and no row ([`ROWS`]): never asked there outside the tests.
#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn row(bytes: &[u8]) -> FetchRow {
        FetchRow {
            provider: "agy".into(),
            version: "1.5.29".into(),
            platform: "x".into(),
            url: String::new(),
            sha256: Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            size: bytes.len() as u64,
        }
    }

    /// A test's folder can be removed again whatever mode the pin left.
    fn open_up(root: &Path) {
        let _ = set_mode(&root.join("agy").join("1.5.29"), 0o755);
    }

    #[test]
    fn the_measured_agy_is_copied_once_and_stays_when_the_users_own_moves_on() {
        let d = tempfile::tempdir().unwrap();
        let (root, own) = (d.path().join("pinned"), d.path().join("agy"));
        let r = row(b"measured");
        // the user's own is another version, no copy yet: nothing is made
        std::fs::write(&own, b"newer").unwrap();
        assert_eq!(pinned(&root, &r, &own), None, "reason: unmeasured_pinned");
        assert!(!root.exists(), "reason: folder_made_for_nothing");
        std::fs::write(&own, b"measured").unwrap();
        let pin = pinned(&root, &r, &own).expect("reason: measured_not_pinned");
        assert_eq!(
            pin,
            root.join("agy").join("1.5.29").join(program_name("agy"))
        );
        // it updated itself: the seat still runs the measured one, and the user's is untouched
        std::fs::write(&own, b"newer").unwrap();
        assert_eq!(
            pinned(&root, &r, &own).as_deref(),
            Some(pin.as_path()),
            "reason: pin_lost_on_update"
        );
        assert_eq!(std::fs::read(&pin).unwrap(), b"measured");
        assert_eq!(std::fs::read(&own).unwrap(), b"newer");
        assert_eq!(
            std::fs::read_dir(root.join("agy")).unwrap().count(),
            1,
            "reason: leftovers"
        );
        open_up(&root);
    }

    /// What agy looks at before it updates itself: can the folder it runs from be written.
    #[cfg(unix)]
    #[test]
    fn the_folder_the_copy_runs_from_is_closed_every_time() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let (root, own) = (d.path().join("pinned"), d.path().join("agy"));
        let r = row(b"measured");
        std::fs::write(&own, b"measured").unwrap();
        let pin = pinned(&root, &r, &own).unwrap();
        let dir = pin.parent().unwrap().to_path_buf();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o555, "reason: folder_left_open");
        assert_eq!(mode(&pin), 0o555, "reason: copy_not_runnable_or_writable");
        // opened by something since: closed again before the next seat
        set_mode(&dir, 0o755).unwrap();
        assert!(pinned(&root, &r, &own).is_some());
        assert_eq!(mode(&dir), 0o555, "reason: folder_not_closed_again");
        open_up(&root);
    }

    #[test]
    fn a_copy_that_is_no_longer_the_measured_file_is_made_again_or_not_run() {
        let d = tempfile::tempdir().unwrap();
        let (root, own) = (d.path().join("pinned"), d.path().join("agy"));
        let r = row(b"measured");
        std::fs::write(&own, b"measured").unwrap();
        let pin = pinned(&root, &r, &own).unwrap();
        let spoil = || {
            open_up(&root);
            std::fs::remove_file(&pin).unwrap();
            std::fs::write(&pin, b"changed!").unwrap();
        };
        spoil();
        assert_eq!(pinned(&root, &r, &own).as_deref(), Some(pin.as_path()));
        assert_eq!(
            std::fs::read(&pin).unwrap(),
            b"measured",
            "reason: not_mended"
        );
        // nothing to make it from: not run, and the gate looks at the policy's own
        spoil();
        std::fs::write(&own, b"newer").unwrap();
        assert_eq!(pinned(&root, &r, &own), None, "reason: changed_copy_run");
        open_up(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_place_of_a_folder_is_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let (root, own) = (d.path().join("pinned"), d.path().join("agy"));
        let other = d.path().join("other");
        let r = row(b"measured");
        std::fs::write(&own, b"measured").unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(&other, &root).unwrap();
        assert_eq!(pinned(&root, &r, &own), None, "reason: linked_root_used");
        // the version's folder is a link to one that holds the measured file: the link goes,
        // what it led to stays
        std::fs::remove_file(&root).unwrap();
        std::fs::remove_dir_all(&other).unwrap();
        std::fs::create_dir_all(root.join("agy")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("agy"), b"measured").unwrap();
        std::os::unix::fs::symlink(&other, root.join("agy").join("1.5.29")).unwrap();
        let pin = pinned(&root, &r, &own).expect("reason: link_not_replaced");
        assert!(own_folder(pin.parent().unwrap()), "reason: link_followed");
        assert!(other.join("agy").exists(), "reason: links_target_removed");
        open_up(&root);
    }

    #[test]
    fn only_a_higher_version_is_a_newer_one() {
        for (said, want) in [
            ("1.5.30\n", Some("1.5.30")),
            ("1.10.0", Some("1.10.0")),
            ("1.5.29\n", None),
            ("1.5.9", None),
            ("", None),
            ("agy 1.6.0", None),
            ("1.6", None),
            ("1.6.0.1", None), // ip-literal-ok: four-part version
            ("1.6.0-rc1", None),
        ] {
            assert_eq!(newer_than(said, "1.5.29").as_deref(), want, "{said:?}");
        }
    }

    /// The seat's gate and the seats' view use it (the real file cannot be in a test).
    #[test]
    fn the_gate_runs_the_pinned_one_and_the_view_tells_of_a_newer() {
        let gate = include_str!("sessions.rs");
        assert!(
            gate.contains(concat!("agy_pin::program_", "for_seat(")),
            "reason: gate_runs_the_users_own"
        );
        let view = include_str!("seats.rs");
        assert!(
            view.contains(concat!("v[\"provider_newer\"] = ", "newer;")),
            "reason: newer_not_in_the_view"
        );
        for (platform, sha, size) in ROWS {
            assert!(aib_seatopen::measured::PLATFORMS.contains(platform));
            assert_eq!(sha.len(), 64);
            assert!(*size > 0);
        }
    }
}
