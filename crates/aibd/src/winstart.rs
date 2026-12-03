//! aib-start inside aibd (Andy 12-03 14:5x「先解決不要再開任何的 終端機 也可以用」; ebab8 15:06
//! option 乙; 3e53b 15:05 points 1–4; f163c REVIEW-win-launcher-option-B-release R1).
//!
//! The starter is its own crate (`crates/aib-start`, no dependencies: read it whole there). A
//! Windows aibd carries its bytes, embedded at build from `AIB_START_EXE` (build.rs,
//! [`crate::starter_rule`]), with their SHA-256 fixed at build. The setup writes them out as
//! `<local app data>\AIB\aib-start.exe` ([`crate::winsetup`]) and compares that SHA-256 before
//! and after; an aibd that carries no starter (the empty stand-in of a build that is not a
//! release) or bytes that do not match is refused before anything changes, so it never leaves
//! an install that starts aibd with a console window again.

/// The starter's file name beside aibd.exe (aib-start's own `NAME`).
pub const NAME: &str = "aib-start.exe";
/// What the sign-in entry gives the starter (`aib_start::SIGNIN`; the two crates do not depend
/// on each other, so a test reads the starter's source for it).
pub const SIGNIN: &str = "--signin";

/// The kind of starter a build carries: `real` (from `AIB_START_EXE`) or `none`.
pub const KIND_REAL: &str = "real";

/// The starter this aibd carries.
#[derive(Debug, Clone, Copy)]
pub struct Starter {
    pub bytes: &'static [u8],
    /// SHA-256 (hex) of `bytes`, fixed at build.
    pub sha256: &'static str,
    /// [`KIND_REAL`] or `none`.
    pub kind: &'static str,
}

/// The starter embedded in this build (Windows); none elsewhere.
pub fn embedded() -> Starter {
    #[cfg(windows)]
    {
        Starter {
            bytes: include_bytes!(concat!(env!("OUT_DIR"), "/aib-start.exe")),
            sha256: env!("AIB_START_SHA256"),
            kind: env!("AIB_START_KIND"),
        }
    }
    #[cfg(not(windows))]
    {
        Starter {
            bytes: &[],
            sha256: "",
            kind: "none",
        }
    }
}

/// SHA-256 (hex) of `b`.
pub fn sha256_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// Can the setup write this starter out? Only a real one, that looks like a Windows program,
/// whose bytes still have the SHA-256 fixed at build. The error says why nothing is installed.
pub fn usable(s: &Starter) -> Result<(), String> {
    if s.kind != KIND_REAL {
        return Err(format!(
            "installer_no_starter: this build carries no {NAME} (kind {}); not installing (build \
             aib-start first and give AIB_START_EXE)",
            s.kind
        ));
    }
    if !crate::starter_rule::starter_looks_right(s.bytes) {
        return Err(format!(
            "installer_no_starter: the {NAME} carried is not a Windows program ({} bytes); not \
             installing",
            s.bytes.len()
        ));
    }
    let have = sha256_hex(s.bytes);
    if !have.eq_ignore_ascii_case(s.sha256) {
        return Err(format!(
            "installer_starter_mismatch: the {NAME} carried has SHA-256 {have}, not the {} fixed \
             at build; not installing",
            s.sha256
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in starter of `n` bytes that looks like a Windows program.
    fn program(n: usize) -> &'static [u8] {
        let mut v = vec![0u8; n];
        v[..2].copy_from_slice(b"MZ");
        Box::leak(v.into_boxed_slice())
    }

    #[test]
    fn only_a_real_starter_with_its_own_hash_is_written_out() {
        let b = program(4096);
        let sha: &'static str = Box::leak(sha256_hex(b).into_boxed_str());
        let ok = Starter {
            bytes: b,
            sha256: sha,
            kind: KIND_REAL,
        };
        assert_eq!(usable(&ok), Ok(()), "reason: real");
        // the empty stand-in of a debug build
        let none = Starter {
            bytes: &[],
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            kind: "none",
        };
        let e = usable(&none).unwrap_err();
        assert!(e.starts_with("installer_no_starter"), "reason: none {e}");
        // a program marked none (a test flag) is refused whatever its bytes
        let flagged = Starter { kind: "none", ..ok };
        let e = usable(&flagged).unwrap_err();
        assert!(e.starts_with("installer_no_starter"), "reason: flagged {e}");
        // marked real but empty or not a program
        let e = usable(&Starter { bytes: &[], ..ok }).unwrap_err();
        assert!(
            e.starts_with("installer_no_starter"),
            "reason: empty_real {e}"
        );
        // bytes that are not the ones hashed at build
        let other = program(4097);
        let e = usable(&Starter { bytes: other, ..ok }).unwrap_err();
        assert!(
            e.starts_with("installer_starter_mismatch"),
            "reason: mismatch {e}"
        );
        assert_eq!(NAME, "aib-start.exe", "reason: name");
    }

    #[test]
    fn this_build_carries_what_its_platform_should() {
        let s = embedded();
        if cfg!(windows) {
            // a release carries the real one (build.rs refuses otherwise); a test build may
            // carry the stand-in, which the setup refuses
            assert!(
                s.kind == KIND_REAL || (s.kind == "none" && s.bytes.is_empty()),
                "reason: windows_kind {}",
                s.kind
            );
            assert_eq!(sha256_hex(s.bytes), s.sha256, "reason: hash_fixed_at_build");
        } else {
            assert!(s.bytes.is_empty(), "reason: none_off_windows");
            assert!(usable(&s).is_err(), "reason: refused_off_windows");
        }
    }

    #[test]
    fn the_sign_in_flag_is_the_one_the_starter_knows() {
        let src = include_str!("../../aib-start/src/lib.rs");
        assert!(
            src.contains(&format!("pub const SIGNIN: &str = \"{SIGNIN}\";")),
            "reason: aib_start_signin_differs"
        );
    }
}
