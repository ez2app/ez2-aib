//! PW1 (FLOW 2.3 做法 r3 §9-3; aeb5c r3 L6, 18992 r1 N2): is this machine on battery, and is
//! the system's low power mode on. The graph page stops its moving dots in either (R13, R15);
//! aibd asks only when a visible page asks it, at most once in five seconds (ADR 0005 §4), never
//! on a timer.
//!
//! - **macOS**: `IOPSGetTimeRemainingEstimate` (IOKit `IOPowerSources.h`, public; through
//!   `objc2-io-kit`'s checked binding): `kIOPSTimeRemainingUnlimited` (-2) is on a wall
//!   socket, anything else on battery (-1 is on battery, the time still worked out).
//!   `NSProcessInfo.isLowPowerModeEnabled` (Foundation, public, macOS 12+;
//!   unknown on an older one, where the method is not there to ask).
//! - **Windows**: WinRT `Windows.System.Power.PowerManager` (public, Windows 10+):
//!   `PowerSupplyStatus` `NotPresent` is on battery; `EnergySaverStatus` `On` is low power. A
//!   call that fails is unknown (18992 r1 N2: kept as unknown, not as a wall socket; the page
//!   runs its dots then and stops them when hidden, afb95 N1). Not yet
//!   run on a Windows machine (`not_yet_windows_verified`).
//! - **Linux** and elsewhere: unknown, both.
//!
//! Nothing here keeps state or waits; each call reads the system once.

/// What the system says about power; `None`: it could not be read (the page then treats it as
/// not saving power: the dots run, and stop when hidden as always).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerState {
    pub on_battery: Option<bool>,
    pub low_power: Option<bool>,
}

impl PowerState {
    /// Whether to save power: on battery or in low power mode (known only).
    pub fn saving(&self) -> bool {
        self.on_battery == Some(true) || self.low_power == Some(true)
    }
}

/// Windows has not been run on a machine yet (the same mark as [`crate::bootclock`]'s).
pub const NOT_YET_WINDOWS_VERIFIED: bool = cfg!(windows);

/// `IOPSGetTimeRemainingEstimate`'s answer as on battery: -2 (unlimited) is a wall socket;
/// -1 (not worked out yet) and a time left are on battery; anything else (not finite, another
/// negative) does not read.
pub fn on_battery_of(left: f64) -> Option<bool> {
    const UNLIMITED: f64 = -2.0;
    const UNKNOWN: f64 = -1.0;
    if !left.is_finite() {
        return None;
    }
    if (left - UNLIMITED).abs() < 0.5 {
        return Some(false);
    }
    if (left - UNKNOWN).abs() < 0.5 || left >= 0.0 {
        return Some(true);
    }
    None
}

/// Read the system once.
#[cfg(target_os = "macos")]
pub fn read() -> PowerState {
    let left = objc2_io_kit::IOPSGetTimeRemainingEstimate();
    let system = objc2_foundation::NSProcessInfo::processInfo();
    // aeb5c 2.3 L5, afb95 N2: the method is macOS 12's; asked of an older one it stops the process
    let since = objc2_foundation::NSOperatingSystemVersion {
        majorVersion: 12,
        minorVersion: 0,
        patchVersion: 0,
    };
    let low = system
        .isOperatingSystemAtLeastVersion(since)
        .then(|| system.isLowPowerModeEnabled());
    PowerState {
        on_battery: on_battery_of(left),
        low_power: low,
    }
}

/// Read the system once (`not_yet_windows_verified`).
#[cfg(windows)]
pub fn read() -> PowerState {
    use windows::System::Power::{EnergySaverStatus, PowerManager, PowerSupplyStatus};
    let on_battery = PowerManager::PowerSupplyStatus()
        .ok()
        .map(|s| s == PowerSupplyStatus::NotPresent);
    let low_power = PowerManager::EnergySaverStatus()
        .ok()
        .map(|s| s == EnergySaverStatus::On);
    PowerState {
        on_battery,
        low_power,
    }
}

/// Unknown on this OS.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn read() -> PowerState {
    PowerState::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // DGR-P1 (§9-3) unlimited is a wall socket, -1 and a time left are on battery, what does
    // not read is unknown
    #[test]
    fn the_time_left_reads_as_on_battery_or_not() {
        assert_eq!(on_battery_of(-2.0), Some(false), "reason: unlimited");
        assert_eq!(on_battery_of(-1.0), Some(true), "reason: unknown_left");
        assert_eq!(on_battery_of(3600.0), Some(true), "reason: time_left");
        assert_eq!(on_battery_of(f64::NAN), None, "reason: nan");
        assert_eq!(on_battery_of(-7.0), None, "reason: other_negative");
    }

    // DGR-P2 (§9-3) saving only on what is known
    #[test]
    fn saving_is_battery_or_low_power_when_known() {
        assert!(!PowerState::default().saving(), "reason: unknown_saves");
        let battery = PowerState {
            on_battery: Some(true),
            low_power: None,
        };
        assert!(battery.saving());
        let low = PowerState {
            on_battery: Some(false),
            low_power: Some(true),
        };
        assert!(low.saving());
    }

    /// The real read gives an answer and does not panic, on every OS.
    #[test]
    fn the_real_read_answers() {
        let s = read();
        if cfg!(not(any(target_os = "macos", windows))) {
            assert_eq!(s, PowerState::default(), "reason: linux_not_unknown");
        }
    }
}
