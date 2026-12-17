//! The disk gate (9ad07 12-18): a run's temp root grows on the disk of the system temp folder (one
//! r44 round: 17 GB), and a test machine must keep 15 GB free. A run starts only when
//! `free - root estimate` is still above the line, and says why not.

use std::path::Path;

const GB: u64 = 1024 * 1024 * 1024;

/// Whether a run may start with `free` bytes free, a root estimated at `root_gb` and a line at
/// `floor_gb`; the error says the numbers.
pub fn decide(free: u64, root_gb: u64, floor_gb: u64) -> Result<(), String> {
    let after = free.saturating_sub(root_gb.saturating_mul(GB));
    if after > floor_gb.saturating_mul(GB) {
        Ok(())
    } else {
        Err(format!(
            "DISK-GATE free={}G - root estimate {root_gb}G = {}G, not above the {floor_gb}G line: not started",
            free / GB,
            after / GB
        ))
    }
}

/// [`decide`] on the disk `dir` is on (the system temp folder for a run's root). The line it
/// printed (`DISK free=…`) on success; an error when the space cannot be read (not started).
pub fn gate(dir: &Path, root_gb: u64, floor_gb: u64) -> Result<String, String> {
    let free = aib_sys::diskfree::free_bytes(dir)
        .map_err(|e| format!("DISK-GATE free space of {} not read: {e}", dir.display()))?;
    decide(free, root_gb, floor_gb)?;
    Ok(format!(
        "DISK free={}G root_estimate={root_gb}G line={floor_gb}G at {}",
        free / GB,
        dir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_starts_only_above_the_line_after_the_root() {
        assert!(decide(33 * GB, 17, 15).is_ok(), "reason: 33_refused");
        let e = decide(32 * GB, 17, 15).unwrap_err();
        assert!(
            e.contains("free=32G") && e.contains("= 15G"),
            "reason: 32_taken {e}"
        );
        assert!(decide(10 * GB, 17, 15).is_err(), "reason: under_root_taken");
        assert!(
            gate(&std::env::temp_dir(), 0, 0).is_ok(),
            "reason: temp_not_read"
        );
    }
}
