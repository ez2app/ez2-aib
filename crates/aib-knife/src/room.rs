//! Is there room on the disk for the next piece of work, and did the disk fill while the last
//! one ran (DESIGN-disk-batch r2 §2, §3). Pure: the caller measures, this judges, so the knife
//! engine and `aib-xtask suite-run` answer the same way.
//!
//! What was not measured is never "enough" (R25). A full disk makes any test red or, worse, lets
//! a knife's named test fall for the wrong reason: whatever ended while the disk was full did not
//! run, green or red.

/// One GiB.
pub const GIB: u64 = 1024 * 1024 * 1024;
/// Free space a whole suite starts with (suite-env 2c).
pub const SUITE_START: u64 = 60 * GIB;
/// Never go below this while working.
pub const FLOOR: u64 = 15 * GIB;
/// A clean root for knives, before anything was measured.
pub const KNIFE_ROOT: u64 = 17 * GIB;
/// The same with a whole suite as its baseline (details.md, step 2: 33 to 45 GB).
pub const KNIFE_ROOT_WHOLE: u64 = 45 * GIB;

/// The free space to go by: what the system says, and no more than what is left of the budget
/// `(budget, used)`. A budget only makes it smaller. `None` = not measured.
pub fn available(system: Option<u64>, budget: Option<(u64, u64)>) -> Option<u64> {
    let system = system?;
    Some(match budget {
        Some((budget, used)) => system.min(budget.saturating_sub(used)),
        None => system,
    })
}

/// How much more the root will grow for the next knife: its own growth last time, else the most
/// any knife of this round took, else (the first one) the whole root.
pub fn growth(own_last: Option<u64>, round_max: Option<u64>, whole_baseline: bool) -> u64 {
    own_last.or(round_max).unwrap_or(if whole_baseline {
        KNIFE_ROOT_WHOLE
    } else {
        KNIFE_ROOT
    })
}

/// Before a piece of work that will take `grows`: `Err(why)` = do not start it. What would be left has
/// to be above the floor, as the knife engine asks it; exactly the floor is not enough.
pub fn before(available: Option<u64>, floor: u64, grows: u64) -> Result<(), String> {
    match available {
        None => Err("disk:free-not-measured".into()),
        Some(a) if a <= floor.saturating_add(grows) => Err(format!(
            "disk:free={} needs_more_than={}",
            gib(a),
            gib(floor.saturating_add(grows))
        )),
        Some(_) => Ok(()),
    }
}

/// After a piece of work: `Some(why)` = the disk was full, its results do not count, green or red.
/// At the floor it still had all the room it was promised.
pub fn after(available: Option<u64>, floor: u64, output: &str) -> Option<String> {
    if let Some(m) = full_mark(output) {
        return Some(format!("disk:full ({m})"));
    }
    match available {
        None => Some("disk:free-not-measured".into()),
        Some(a) if a < floor => Some(format!("disk:free={} floor={}", gib(a), gib(floor))),
        Some(_) => None,
    }
}

/// The words of a full disk or a spent quota, in any case: what the system says (Unix `ENOSPC` 28 and
/// `EDQUOT`, Windows 39 and 112), what node and MSVC's linker say, and the signal that ends a linker
/// writing through a memory map (`SIGBUS`). A number that means something else on another system
/// (69, 122) is not looked for by itself.
pub fn full_mark(output: &str) -> Option<&'static str> {
    const MARKS: [&str; 8] = [
        "no space left on device",
        "disk quota exceeded",
        "(os error 28)",
        "(os error 39)",
        "(os error 112)",
        "enospc",
        "lnk1180",
        "sigbus",
    ];
    let low = output.to_ascii_lowercase();
    MARKS.into_iter().find(|m| low.contains(m))
}

/// Bytes as `12.3G`.
pub fn gib(bytes: u64) -> String {
    let tenths = (u128::from(bytes) * 10) / u128::from(GIB);
    format!("{}.{}G", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_only_makes_the_free_space_smaller() {
        // DB2: the system says 200, the budget has 5 left
        let b = Some((50 * GIB, 45 * GIB));
        assert_eq!(available(Some(200 * GIB), b), Some(5 * GIB), "budget_wins");
        // a budget written too large does not add room
        let big = Some((900 * GIB, 0));
        assert_eq!(
            available(Some(20 * GIB), big),
            Some(20 * GIB),
            "system_wins"
        );
        assert_eq!(
            available(Some(20 * GIB), Some((GIB, 9 * GIB))),
            Some(0),
            "spent"
        );
        assert_eq!(available(Some(7), None), Some(7), "no_budget");
        assert_eq!(available(None, big), None, "not_measured_stays_so");
    }

    #[test]
    fn work_starts_only_with_the_floor_and_its_growth_free() {
        let f = FLOOR;
        assert!(
            before(Some(f + 2 * GIB + 1), f, 2 * GIB).is_ok(),
            "one_byte_above_goes"
        );
        let e = before(Some(f + 2 * GIB), f, 2 * GIB).expect_err("at_the_floor_stops");
        assert!(e.starts_with("disk:free="), "why: {e}");
        assert!(before(None, f, 0).is_err(), "not_measured_stops");
        assert!(before(Some(u64::MAX - 1), 1, u64::MAX).is_err(), "no_wrap");
    }

    #[test]
    fn what_ended_on_a_full_disk_did_not_run_green_or_red() {
        let ok = "test a ... ok\n";
        assert_eq!(after(Some(FLOOR), FLOOR, ok), None, "at_the_floor_counts");
        assert!(after(Some(FLOOR - 1), FLOOR, ok).is_some(), "below_floor");
        assert!(after(None, FLOOR, ok).is_some(), "not_measured");
        for said in [
            "write: No space left on device",
            "Os { .. } (os error 28)",
            "x (os error 112)",
            "x (os error 39)",
            "write: Disk quota exceeded (os error 122)",
            "Error: ENOSPC: no space left, write",
            "LINK : fatal error LNK1180: insufficient disk space",
            "collect2: ld terminated (signal: 7, SIGBUS: access to undefined memory)",
        ] {
            assert!(
                after(Some(u64::MAX), FLOOR, said).is_some(),
                "full_said {said}"
            );
        }
        // another error with the same first digits is not a full disk
        assert_eq!(
            after(Some(u64::MAX), FLOOR, "x (os error 2)"),
            None,
            "os_error_2"
        );
        assert_eq!(
            after(Some(u64::MAX), FLOOR, "x (os error 111)"),
            None,
            "os_error_111"
        );
        // 122 is another error on Windows; the words beside it say when it is the quota
        assert_eq!(
            after(Some(u64::MAX), FLOOR, "x (os error 122)"),
            None,
            "os_error_122"
        );
    }

    #[test]
    fn a_knife_is_counted_by_how_much_more_it_takes() {
        assert_eq!(growth(Some(3), Some(9), true), 3, "its_own_last_time");
        assert_eq!(growth(None, Some(9), true), 9, "the_rounds_most");
        assert_eq!(growth(None, None, false), KNIFE_ROOT, "first");
        assert_eq!(growth(None, None, true), KNIFE_ROOT_WHOLE, "first_whole");
    }

    #[test]
    fn sizes_read_in_tenths() {
        assert_eq!(gib(GIB + GIB / 2), "1.5G");
        assert_eq!(gib(0), "0.0G");
    }
}
