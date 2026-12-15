//! DBT1 (FLOW 1.1 做法 r2 M3; AI Dev Flow's time spans): milliseconds since this boot, **sleep
//! included**, so a night asleep shows as a gap and a moved wall clock changes nothing.
//!
//! - **macOS**: `clock_gettime(CLOCK_MONOTONIC)` (`time.h`, public; Apple: it goes on while the
//!   system sleeps). Not `CLOCK_UPTIME_RAW` (aib-procwatch's), which stops in sleep.
//! - **Linux**: `clock_gettime(CLOCK_BOOTTIME)` (`time.h`, public; includes suspend).
//! - **Windows**: `QueryInterruptTime` (`realtimeapiset.h`, public, Windows 10+; includes sleep),
//!   in 100 ns units. Not `QueryUnbiasedInterruptTime`, which leaves sleep out.
//!
//! Windows and Linux are as documented and not yet measured across a real sleep
//! (`not_yet_windows_verified`). Elsewhere there is none (`None`).

/// Seconds and nanoseconds as whole milliseconds; `None` for a negative or too large value.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn ms_of(sec: u64, nsec: u64) -> Option<u64> {
    sec.checked_mul(1000)?.checked_add(nsec / 1_000_000)
}

/// The clock that counts sleep on this OS.
#[cfg(target_os = "macos")]
const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
#[cfg(target_os = "linux")]
const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;

/// Milliseconds since this boot, sleep included; `None` when the call fails.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn boot_ms() -> Option<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a live, writable timespec for the call; integers otherwise.
    let r = unsafe { libc::clock_gettime(CLOCK, &mut ts) };
    if r != 0 {
        return None;
    }
    ms_of(
        u64::try_from(ts.tv_sec).ok()?,
        u64::try_from(ts.tv_nsec).ok()?,
    )
}

/// Milliseconds since this boot, sleep included (the interrupt time, in 100 ns units).
#[cfg(windows)]
pub fn boot_ms() -> Option<u64> {
    use windows_sys::Win32::System::WindowsProgramming::QueryInterruptTime;
    let mut t: u64 = 0;
    // SAFETY: `t` is a live, writable u64 for the call; the call has no failure.
    unsafe { QueryInterruptTime(&mut t) };
    Some(t / 10_000)
}

/// None on this OS.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn boot_ms() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn seconds_and_nanoseconds_are_whole_milliseconds() {
        assert_eq!(ms_of(2, 345_678_901), Some(2345), "reason: ms_of");
        assert_eq!(ms_of(0, 999_999), Some(0), "reason: ms_of_floor");
        assert_eq!(ms_of(u64::MAX, 0), None, "reason: ms_of_overflow");
    }

    /// DBT1: there is a reading, it never goes back, and it moves at the pace of real time
    /// (not microseconds, not seconds, taken as milliseconds).
    #[test]
    #[allow(clippy::disallowed_methods)] // test pacing only
    fn the_boot_clock_reads_and_moves_in_milliseconds() {
        // 3.1h knife-baseline (pro13, busy after a run of cargo): red once, green 3 of 3 alone.
        // The real time is bracketed so a busy machine cannot fail it: `inner` runs from after
        // `a` to before `b` (the clock moved at least that much), `outer` from before `a` to
        // after `b` (at most that much). SLACK is one tick of the coarsest clock (Windows'
        // interrupt time, ~15.6 ms) plus the rounding of two readings to whole ms.
        const SLACK: u64 = 20;
        let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        let t0 = Instant::now();
        let a = boot_ms().expect("reason: no_boot_clock");
        let t1 = Instant::now();
        std::thread::sleep(Duration::from_millis(300));
        let inner = ms(t1.elapsed());
        let b = boot_ms().expect("reason: no_boot_clock");
        let outer = ms(t0.elapsed());
        assert!(b >= a, "reason: went_back {a} {b}");
        let moved = b - a;
        assert!(
            moved + SLACK >= inner && moved <= outer + SLACK,
            "reason: not_milliseconds moved={moved} inner={inner} outer={outer}"
        );
    }
}
