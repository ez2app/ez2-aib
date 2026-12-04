// aib-start in aibd (ebab8 15:06 option 乙; f163c REVIEW-win-launcher-option-B-release R1 / R2):
// what the build does with the starter's bytes. One file, read by build.rs (`include!`) and
// tested in the crate (`mod starter_rule`), so the rule the build follows is the one tested.

/// What the build embeds for aib-start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterRule {
    /// Not a Windows aibd: nothing embedded, nothing named.
    NotWindows,
    /// The file named by `AIB_START_EXE` (it must be there and look like a Windows program).
    Embed,
    /// No starter: an empty stand-in marked `none`, which the setup refuses to install.
    /// Only for a build that is not a release (tests, a seat's own debug build).
    Empty,
    /// A release aibd for Windows without `AIB_START_EXE`: the build stops (R1: never a
    /// shipped aibd without its starter).
    Refuse,
}

/// The rule for this build: `target_os` (CARGO_CFG_TARGET_OS), `profile` (PROFILE) and whether
/// `AIB_START_EXE` is set (and not empty).
pub fn starter_rule(target_os: &str, profile: &str, asked: bool) -> StarterRule {
    match (target_os, asked) {
        ("windows", true) => StarterRule::Embed,
        ("windows", false) if profile == "release" => StarterRule::Refuse,
        ("windows", false) => StarterRule::Empty,
        _ => StarterRule::NotWindows,
    }
}

/// Smallest file taken as a starter (a Windows program is much larger).
pub const STARTER_MIN: usize = 1024;

/// Do these bytes look like a Windows program (`MZ`, at least [`STARTER_MIN`] bytes)?
pub fn starter_looks_right(b: &[u8]) -> bool {
    b.len() >= STARTER_MIN && b.starts_with(b"MZ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_for_windows_never_ships_without_its_starter() {
        assert_eq!(
            starter_rule("windows", "release", false),
            StarterRule::Refuse,
            "reason: release_refused"
        );
        assert_eq!(
            starter_rule("windows", "release", true),
            StarterRule::Embed,
            "reason: release_embeds"
        );
        assert_eq!(
            starter_rule("windows", "debug", true),
            StarterRule::Embed,
            "reason: debug_embeds_when_given"
        );
        assert_eq!(
            starter_rule("windows", "debug", false),
            StarterRule::Empty,
            "reason: debug_stand_in"
        );
        for os in ["macos", "linux"] {
            for prof in ["release", "debug"] {
                for asked in [true, false] {
                    assert_eq!(
                        starter_rule(os, prof, asked),
                        StarterRule::NotWindows,
                        "reason: not_windows {os} {prof} {asked}"
                    );
                }
            }
        }
    }

    #[test]
    fn only_a_windows_program_is_taken_as_the_starter() {
        let mut ok = vec![0u8; STARTER_MIN];
        ok[..2].copy_from_slice(b"MZ");
        assert!(starter_looks_right(&ok), "reason: program");
        assert!(
            !starter_looks_right(&ok[..STARTER_MIN - 1]),
            "reason: too_small"
        );
        assert!(!starter_looks_right(&[]), "reason: empty");
        let mut elf = ok.clone();
        elf[..2].copy_from_slice(b"\x7fE");
        assert!(!starter_looks_right(&elf), "reason: not_mz");
    }
}
