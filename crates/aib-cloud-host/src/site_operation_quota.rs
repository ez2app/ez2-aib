//! Admission policy for a customer-owned site creation plan.
//!
//! Read actual usage for every row in the authenticated tenant's table and recheck
//! under the provisioning lock. These inputs must come from the hosting machine.

/// Loaded from host policy after authenticating the tenant.
#[derive(Clone, Copy)]
pub struct Limits {
    pub ram_bytes: u64,
    pub storage_bytes: u64,
    pub sites: usize,
    pub min_host_remaining_percent: u8,
}

#[derive(Clone, Copy)]
pub struct SiteUsage {
    pub ram_bytes: Option<u64>,
    pub storage_bytes: Option<u64>,
}

pub struct HostCapacity {
    pub remaining: u64,
    pub total: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    InvalidPolicy,
    UsageUnknown,
    RamExceeded,
    StorageExceeded,
    SitesExceeded,
    HostCapacityLow,
}

/// Count the new site against the ceiling. RAM and storage are measured usage,
/// including storage held by archived sites. CPU is not an admission input.
pub fn admit_create(
    limits: Limits,
    current_sites: &[SiteUsage],
    host: Option<HostCapacity>,
) -> Result<(), Refusal> {
    if limits.min_host_remaining_percent > 100 {
        return Err(Refusal::InvalidPolicy);
    }
    if current_sites.len() >= limits.sites {
        return Err(Refusal::SitesExceeded);
    }
    let (ram, storage) = current_sites
        .iter()
        .try_fold((0u64, 0u64), |(ram, disk), site| {
            Some((
                ram.checked_add(site.ram_bytes?)?,
                disk.checked_add(site.storage_bytes?)?,
            ))
        })
        .ok_or(Refusal::UsageUnknown)?;
    if ram > limits.ram_bytes {
        return Err(Refusal::RamExceeded);
    }
    if storage > limits.storage_bytes {
        return Err(Refusal::StorageExceeded);
    }
    let host = host
        .filter(|h| h.total > 0 && h.remaining <= h.total)
        .ok_or(Refusal::UsageUnknown)?;
    if u128::from(host.remaining) * 100
        < u128::from(host.total) * u128::from(limits.min_host_remaining_percent)
    {
        return Err(Refusal::HostCapacityLow);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;
    const POLICY: Limits = Limits {
        ram_bytes: 16 * GIB,
        storage_bytes: 320 * GIB,
        sites: 100,
        min_host_remaining_percent: 20,
    };

    fn site(ram: u64, disk: u64) -> SiteUsage {
        SiteUsage {
            ram_bytes: Some(ram),
            storage_bytes: Some(disk),
        }
    }

    fn host(remaining: u64) -> Option<HostCapacity> {
        Some(HostCapacity {
            remaining,
            total: 100,
        })
    }

    #[test]
    fn exact_limits_are_allowed_without_rounding() {
        let all_three = [
            site(4 * GIB, 80 * GIB),
            site(8 * GIB, 160 * GIB),
            site(4 * GIB, 80 * GIB),
        ];
        assert_eq!(admit_create(POLICY, &all_three, host(20)), Ok(()));
        assert_eq!(
            admit_create(POLICY, &all_three, host(19)),
            Err(Refusal::HostCapacityLow)
        );
        assert_eq!(
            admit_create(POLICY, &[site(POLICY.ram_bytes + 1, 0)], host(20)),
            Err(Refusal::RamExceeded)
        );
        assert_eq!(
            admit_create(POLICY, &[site(0, POLICY.storage_bytes + 1)], host(20)),
            Err(Refusal::StorageExceeded)
        );
        assert_eq!(admit_create(POLICY, &[site(0, 0); 99], host(20)), Ok(()));
        assert_eq!(
            admit_create(POLICY, &[site(0, 0); 100], host(20)),
            Err(Refusal::SitesExceeded)
        );
    }

    #[test]
    fn host_can_adjust_each_threshold() {
        let measured = [site(4, 8), site(7, 9)];
        let limits = Limits {
            ram_bytes: 11,
            storage_bytes: 17,
            sites: 3,
            min_host_remaining_percent: 45,
        };
        assert_eq!(admit_create(limits, &measured, host(45)), Ok(()));
        assert_eq!(
            admit_create(
                Limits {
                    ram_bytes: 10,
                    ..limits
                },
                &measured,
                host(45)
            ),
            Err(Refusal::RamExceeded)
        );
        assert_eq!(
            admit_create(
                Limits {
                    storage_bytes: 16,
                    ..limits
                },
                &measured,
                host(45)
            ),
            Err(Refusal::StorageExceeded)
        );
        assert_eq!(
            admit_create(Limits { sites: 2, ..limits }, &measured, host(45)),
            Err(Refusal::SitesExceeded)
        );
        assert_eq!(
            admit_create(
                Limits {
                    min_host_remaining_percent: 46,
                    ..limits
                },
                &measured,
                host(45)
            ),
            Err(Refusal::HostCapacityLow)
        );
    }

    #[test]
    fn missing_or_unusable_measurements_refuse() {
        assert_eq!(admit_create(POLICY, &[], None), Err(Refusal::UsageUnknown));
        assert_eq!(
            admit_create(POLICY, &[], host(101)),
            Err(Refusal::UsageUnknown)
        );
        assert_eq!(
            admit_create(
                POLICY,
                &[SiteUsage {
                    ram_bytes: None,
                    storage_bytes: Some(0)
                }],
                host(20)
            ),
            Err(Refusal::UsageUnknown)
        );
        assert_eq!(
            admit_create(POLICY, &[site(u64::MAX, 0), site(1, 0)], host(20)),
            Err(Refusal::UsageUnknown)
        );
    }
}
