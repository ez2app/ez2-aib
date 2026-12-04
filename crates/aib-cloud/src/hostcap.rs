// SPDX-License-Identifier: Apache-2.0
//! Whether the host may take one more site, or one site a larger plan (PLAN-tier2 2c r3,
//! 6770f 12-05; Andy 12-04 22:13 "I want to oversell", ebab8 22:1x ratios and brakes).
//!
//! Two kinds of line, both must hold:
//! - what is handed out: the sum over every CT (platform ones included, the template not) plus
//!   the new one stays within (physical − platform reserve) × ratio, per resource;
//! - what is really used: memory in use, the host's own memory pressure and the thin pool's
//!   data / metadata fill stay under their brake.
//!
//! No I/O here: the host reads the numbers into a [`HostView`], this only judges. Every
//! number the judgement needs that was not read refuses (`host_unread`), never passes. Ratios
//! are thousandths and percentages hundredths, compared in u128: no floats, no overflow.

/// The host's lines, from its policy file. Changing one is a change of that file, not of
/// this program (PLAN-tier2 r2 §7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Memory handed out ≤ (MemTotal − reserve) × this / 1000 (start: 1500).
    pub mem_ratio_milli: u32,
    /// CPU handed out ≤ (threads − reserve) × this / 1000 (start: 3000).
    pub cpu_ratio_milli: u32,
    /// Root disks handed out ≤ thin pool × this / 1000 (start: 2000).
    pub disk_ratio_milli: u32,
    /// Memory kept for the host itself and the platform, never sold.
    pub reserve_mem_bytes: u64,
    /// Hundredths of a thread kept for the host and the platform.
    pub reserve_cpu_centi: u64,
    /// Refuse when memory in use (MemTotal − MemAvailable) reaches this percent (start: 75).
    pub mem_used_stop_pct: u8,
    /// Refuse when the pool's data or metadata fill reaches this percent (start: 80).
    pub pool_stop_pct: u8,
    /// Refuse when the host's memory pressure `some avg60` reaches this, in hundredths. `None`
    /// until it is measured on the host (PLAN 2c r3 §3 R1): then the pressure is not judged.
    pub psi_mem_some60_stop_centi: Option<u32>,
}

impl Policy {
    /// The start values ebab8 set 12-04 22:1x; the pressure line waits for its measurement,
    /// the reserve is the r3 estimate until R1 reads the host.
    pub const START: Policy = Policy {
        mem_ratio_milli: 1500,
        cpu_ratio_milli: 3000,
        disk_ratio_milli: 2000,
        reserve_mem_bytes: 6 * 1024 * 1024 * 1024,
        reserve_cpu_centi: 200,
        mem_used_stop_pct: 75,
        pool_stop_pct: 80,
        psi_mem_some60_stop_centi: None,
    };
}

/// What the host read. `None` = not read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostView {
    pub mem_total_bytes: Option<u64>,
    pub mem_available_bytes: Option<u64>,
    /// Hundredths of a thread (`nproc` × 100).
    pub cpu_threads_centi: Option<u64>,
    pub pool_bytes: Option<u64>,
    /// Sum of every CT's memory limit.
    pub handed_mem_bytes: Option<u64>,
    /// Sum of every CT's cpulimit, or its cores when no cpulimit, in hundredths.
    pub handed_cpu_centi: Option<u64>,
    /// Sum of every CT's root disk size.
    pub handed_disk_bytes: Option<u64>,
    /// The pool's `data_percent` and `metadata_percent`, in hundredths (2.18 % = 218).
    pub pool_data_centi: Option<u32>,
    pub pool_meta_centi: Option<u32>,
    /// `/proc/pressure/memory` `some avg60`, in hundredths (read on the host, not in a CT).
    pub psi_mem_some60_centi: Option<u32>,
}

/// What the new site (or the raise: the difference) asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub mem_bytes: u64,
    pub cpu_centi: u64,
    pub disk_bytes: u64,
}

/// Why the host takes no more. Each has its own code for the plan's own_stop detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The policy cannot be applied (a zero ratio, a percent over 100, a reserve as big as
    /// the host).
    Policy,
    /// A number the judgement needs was not read, or makes no sense.
    Unread,
    MemHanded,
    CpuHanded,
    DiskHanded,
    MemUsed,
    MemPressure,
    PoolFull,
}

impl Stop {
    pub fn code(self) -> &'static str {
        match self {
            Stop::Policy => "host_policy",
            Stop::Unread => "host_unread",
            Stop::MemHanded => "host_mem_alloc",
            Stop::CpuHanded => "host_cpu_alloc",
            Stop::DiskHanded => "host_disk_alloc",
            Stop::MemUsed => "host_mem_used",
            Stop::MemPressure => "host_psi_mem",
            Stop::PoolFull => "host_pool_full",
        }
    }
}

/// `handed + ask ≤ base × ratio / 1000`, exactly.
fn within(handed: u64, ask: u64, base: u64, ratio_milli: u32) -> bool {
    (u128::from(handed) + u128::from(ask)) * 1000 <= u128::from(base) * u128::from(ratio_milli)
}

/// May the host take `ask`? The first line crossed, in the order of the table in PLAN 2c r3 §1.
pub fn judge(p: &Policy, h: &HostView, ask: &Ask) -> Result<(), Stop> {
    if p.mem_ratio_milli == 0
        || p.cpu_ratio_milli == 0
        || p.disk_ratio_milli == 0
        || p.mem_used_stop_pct > 100
        || p.pool_stop_pct > 100
    {
        return Err(Stop::Policy);
    }
    let total = h.mem_total_bytes.ok_or(Stop::Unread)?;
    let avail = h.mem_available_bytes.ok_or(Stop::Unread)?;
    let threads = h.cpu_threads_centi.ok_or(Stop::Unread)?;
    let pool = h.pool_bytes.ok_or(Stop::Unread)?;
    let mem = h.handed_mem_bytes.ok_or(Stop::Unread)?;
    let cpu = h.handed_cpu_centi.ok_or(Stop::Unread)?;
    let disk = h.handed_disk_bytes.ok_or(Stop::Unread)?;
    let data = h.pool_data_centi.ok_or(Stop::Unread)?;
    let meta = h.pool_meta_centi.ok_or(Stop::Unread)?;
    if total == 0 || threads == 0 || pool == 0 || avail > total || data > 10_000 || meta > 10_000 {
        return Err(Stop::Unread);
    }
    let mem_base = total.checked_sub(p.reserve_mem_bytes).filter(|b| *b > 0);
    let cpu_base = threads.checked_sub(p.reserve_cpu_centi).filter(|b| *b > 0);
    let (Some(mem_base), Some(cpu_base)) = (mem_base, cpu_base) else {
        return Err(Stop::Policy);
    };
    if !within(mem, ask.mem_bytes, mem_base, p.mem_ratio_milli) {
        return Err(Stop::MemHanded);
    }
    if !within(cpu, ask.cpu_centi, cpu_base, p.cpu_ratio_milli) {
        return Err(Stop::CpuHanded);
    }
    if !within(disk, ask.disk_bytes, pool, p.disk_ratio_milli) {
        return Err(Stop::DiskHanded);
    }
    if u128::from(total - avail) * 100 >= u128::from(total) * u128::from(p.mem_used_stop_pct) {
        return Err(Stop::MemUsed);
    }
    if let Some(stop) = p.psi_mem_some60_stop_centi {
        if h.psi_mem_some60_centi.ok_or(Stop::Unread)? >= stop {
            return Err(Stop::MemPressure);
        }
    }
    let pool_stop = u32::from(p.pool_stop_pct) * 100;
    if data >= pool_stop || meta >= pool_stop {
        return Err(Stop::PoolFull);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    const GIB: u64 = 1024 * 1024 * 1024;

    /// EU02 as PLAN-tier2 r2 §1 read it (memory rounded to 62 GiB): far from every line.
    fn eu02() -> HostView {
        HostView {
            mem_total_bytes: Some(62 * GIB),
            mem_available_bytes: Some(56 * GIB),
            cpu_threads_centi: Some(1200),
            pool_bytes: Some(377 * GIB),
            handed_mem_bytes: Some(4 * GIB),
            handed_cpu_centi: Some(700),
            handed_disk_bytes: Some(56 * GIB),
            pool_data_centi: Some(218),
            pool_meta_centi: Some(150),
            psi_mem_some60_centi: Some(0),
        }
    }

    const PRO_SITE: Ask = Ask {
        mem_bytes: GIB,
        cpu_centi: 200,
        disk_bytes: 16 * GIB,
    };

    #[test]
    fn today_s_host_takes_a_site() {
        assert_eq!(judge(&Policy::START, &eu02(), &PRO_SITE), Ok(()));
    }

    #[test]
    fn each_handed_line_holds_at_exactly_its_value_and_stops_one_past() {
        let p = Policy::START;
        // memory: (62 − 6) × 1.5 = 84 GiB
        let mut h = eu02();
        h.handed_mem_bytes = Some(84 * GIB - GIB);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: mem_at_line");
        h.handed_mem_bytes = Some(84 * GIB - GIB + 1);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::MemHanded),
            "reason: mem_past_line"
        );
        // cpu: (12 − 2) × 3.0 = 30 threads
        let mut h = eu02();
        h.handed_cpu_centi = Some(3000 - 200);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: cpu_at_line");
        h.handed_cpu_centi = Some(3000 - 199);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::CpuHanded),
            "reason: cpu_past_line"
        );
        // disk: 377 × 2.0 = 754 GiB
        let mut h = eu02();
        h.handed_disk_bytes = Some(754 * GIB - 16 * GIB);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: disk_at_line");
        h.handed_disk_bytes = Some(754 * GIB - 16 * GIB + 1);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::DiskHanded),
            "reason: disk_past_line"
        );
    }

    #[test]
    fn the_reserve_is_taken_off_before_the_ratio() {
        let mut h = eu02();
        // 84 GiB is the line with the 6 GiB reserve; without it the line would be 93 GiB
        h.handed_mem_bytes = Some(88 * GIB);
        assert_eq!(
            judge(&Policy::START, &h, &PRO_SITE),
            Err(Stop::MemHanded),
            "reason: reserve_not_sold"
        );
        let p = Policy {
            reserve_mem_bytes: 62 * GIB,
            ..Policy::START
        };
        assert_eq!(
            judge(&p, &eu02(), &PRO_SITE),
            Err(Stop::Policy),
            "reason: reserve_whole_host"
        );
    }

    #[test]
    fn real_use_brakes_whatever_is_handed_out() {
        let p = Policy::START;
        let mut h = eu02();
        // 75 % of 62 GiB in use = 15.5 GiB available
        h.mem_available_bytes = Some(62 * GIB / 4 + 1);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: mem_used_under");
        h.mem_available_bytes = Some(62 * GIB / 4);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::MemUsed),
            "reason: mem_used_at"
        );
        let mut h = eu02();
        h.pool_data_centi = Some(7999);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: pool_under");
        h.pool_data_centi = Some(8000);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::PoolFull),
            "reason: pool_data_at"
        );
        let mut h = eu02();
        h.pool_meta_centi = Some(8000);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::PoolFull),
            "reason: pool_meta_at"
        );
    }

    #[test]
    fn pressure_is_judged_only_once_it_has_a_line() {
        let mut h = eu02();
        h.psi_mem_some60_centi = Some(9_000);
        assert_eq!(
            judge(&Policy::START, &h, &PRO_SITE),
            Ok(()),
            "reason: psi_no_line"
        );
        let p = Policy {
            psi_mem_some60_stop_centi: Some(1000),
            ..Policy::START
        };
        h.psi_mem_some60_centi = Some(999);
        assert_eq!(judge(&p, &h, &PRO_SITE), Ok(()), "reason: psi_under");
        h.psi_mem_some60_centi = Some(1000);
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::MemPressure),
            "reason: psi_at"
        );
        h.psi_mem_some60_centi = None;
        assert_eq!(
            judge(&p, &h, &PRO_SITE),
            Err(Stop::Unread),
            "reason: psi_unread"
        );
    }

    #[test]
    fn anything_unread_or_senseless_refuses() {
        let p = Policy::START;
        let clear: [fn(&mut HostView); 9] = [
            |h| h.mem_total_bytes = None,
            |h| h.mem_available_bytes = None,
            |h| h.cpu_threads_centi = None,
            |h| h.pool_bytes = None,
            |h| h.handed_mem_bytes = None,
            |h| h.handed_cpu_centi = None,
            |h| h.handed_disk_bytes = None,
            |h| h.pool_data_centi = None,
            |h| h.pool_meta_centi = None,
        ];
        for (i, c) in clear.iter().enumerate() {
            let mut h = eu02();
            c(&mut h);
            assert_eq!(
                judge(&p, &h, &PRO_SITE),
                Err(Stop::Unread),
                "reason: unread_{i}"
            );
        }
        let senseless: [fn(&mut HostView); 5] = [
            |h| h.mem_total_bytes = Some(0),
            |h| h.cpu_threads_centi = Some(0),
            |h| h.pool_bytes = Some(0),
            |h| h.mem_available_bytes = Some(63 * GIB),
            |h| h.pool_meta_centi = Some(10_001),
        ];
        for (i, c) in senseless.iter().enumerate() {
            let mut h = eu02();
            c(&mut h);
            assert_eq!(
                judge(&p, &h, &PRO_SITE),
                Err(Stop::Unread),
                "reason: senseless_{i}"
            );
        }
    }

    #[test]
    fn a_policy_that_cannot_hold_refuses_and_huge_numbers_do_not_wrap() {
        for p in [
            Policy {
                mem_ratio_milli: 0,
                ..Policy::START
            },
            Policy {
                pool_stop_pct: 101,
                ..Policy::START
            },
            Policy {
                reserve_cpu_centi: 1200,
                ..Policy::START
            },
        ] {
            assert_eq!(
                judge(&p, &eu02(), &PRO_SITE),
                Err(Stop::Policy),
                "reason: bad_policy"
            );
        }
        let mut h = eu02();
        h.handed_disk_bytes = Some(u64::MAX);
        assert_eq!(
            judge(&Policy::START, &h, &PRO_SITE),
            Err(Stop::DiskHanded),
            "reason: no_wrap"
        );
    }

    #[test]
    fn every_stop_has_its_own_code() {
        let all = [
            Stop::Policy,
            Stop::Unread,
            Stop::MemHanded,
            Stop::CpuHanded,
            Stop::DiskHanded,
            Stop::MemUsed,
            Stop::MemPressure,
            Stop::PoolFull,
        ];
        let mut codes: Vec<&str> = all.iter().map(|s| s.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
        assert!(codes.iter().all(|c| c.starts_with("host_")));
    }
}
