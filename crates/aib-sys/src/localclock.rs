//! LC1: this machine's local date and time at a unix second, on Windows, where there is no
//! `date(1)` for aibd to ask (afb95 REVIEW-perm-raise-code M2: an owner's window must say the
//! time of the place it is in, and the end of 「today」 is that place's).
//!
//! `FileTimeToSystemTime`, then `SystemTimeToTzSpecificLocalTimeEx` with no zone given: the
//! machine's current zone, with the summer time of that date and not of today (`timezoneapi.h`,
//! public, Windows 7+). `not_yet_windows_verified` on a person's machine.

/// A local date and time, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// A unix second as a `FILETIME`: 100 ns units since 1601-01-01 UTC, high and low word.
#[cfg(any(windows, test))]
fn filetime_of(at: u64) -> Option<(u32, u32)> {
    let t = at.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    let low = u32::try_from(t & 0xffff_ffff).ok()?;
    Some((u32::try_from(t >> 32).ok()?, low))
}

/// The local date and time at the unix second `at`; `None` when the system does not say.
#[cfg(windows)]
pub fn at(at: u64) -> Option<Local> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx,
    };
    let (high, low) = filetime_of(at)?;
    let file = FILETIME {
        dwLowDateTime: low,
        dwHighDateTime: high,
    };
    let none = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let (mut utc, mut here) = (none, none);
    // SAFETY: `file` is a live FILETIME and `utc` a live, writable SYSTEMTIME for the call.
    if unsafe { FileTimeToSystemTime(&file, &mut utc) } == 0 {
        return None;
    }
    // SAFETY: a null zone means the machine's own; `utc` and `here` are live for the call, and
    // `here` is writable.
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut here) } == 0 {
        return None;
    }
    Some(Local {
        year: here.wYear,
        month: here.wMonth,
        day: here.wDay,
        hour: here.wHour,
        minute: here.wMinute,
        second: here.wSecond,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unix_second_is_counted_from_1601() {
        // 1970-01-01 is 0x019DB1DE_D53E8000 in FILETIME units
        assert_eq!(
            filetime_of(0),
            Some((0x019D_B1DE, 0xD53E_8000)),
            "reason: epoch"
        );
        let (h0, l0) = filetime_of(0).unwrap_or_default();
        let (h1, l1) = filetime_of(1).unwrap_or_default();
        let whole = |h: u32, l: u32| (u64::from(h) << 32) | u64::from(l);
        assert_eq!(whole(h1, l1) - whole(h0, l0), 10_000_000, "reason: unit");
        assert_eq!(filetime_of(u64::MAX), None, "reason: overflow");
    }

    /// Whatever the zone, its minutes are UTC's moved by a multiple of 15, the seconds are UTC's
    /// and the day is UTC's or the one beside it.
    #[cfg(windows)]
    #[test]
    fn the_local_time_is_utc_moved_by_a_zone() {
        // 2026-12-19 09:10:11 UTC
        let t = at(1_797_671_411).expect("reason: not_said");
        assert_eq!((t.year, t.month), (2026, 12), "reason: month {t:?}");
        assert!((18..=20).contains(&t.day), "reason: day {t:?}");
        assert_eq!((t.minute + 60 - 10) % 15, 0, "reason: minute {t:?}");
        assert_eq!(t.second, 11, "reason: second {t:?}");
    }
}
