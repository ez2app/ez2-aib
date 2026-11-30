// SPDX-License-Identifier: Apache-2.0
//! `site facts` as decisions (DECISION-council-ez2scope F24, 6770f 11-30): what a customer's
//! card shows about each site that only its container knows — the WordPress and PHP
//! versions. The host writes one line a site to a file the customer gate reads
//! (`ver <vmid> <wp> <php>`); a value that is not a plain version is `unknown`, so nothing
//! the site prints (a plugin can filter `wp core version`'s output, a broken PHP prints an
//! error) reaches the card but digits and dots. No I/O.

use alloc::string::String;

/// `v` if it is two to four parts joined by dots (`6.8`, `6.8.3`), each part 1 to 4 digits,
/// after trimming blanks; else `unknown`.
pub fn version_or_unknown(v: &str) -> &str {
    let v = v.trim();
    let parts: alloc::vec::Vec<&str> = v.split('.').collect();
    let ok = (2..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|c| c.is_ascii_digit()));
    if ok {
        v
    } else {
        "unknown"
    }
}

/// One line of the facts file.
pub fn line(vmid: u32, wp: Option<&str>, php: Option<&str>) -> String {
    alloc::format!(
        "ver {vmid} {} {}\n",
        wp.map_or("unknown", version_or_unknown),
        php.map_or("unknown", version_or_unknown)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_version_is_written() {
        assert_eq!(version_or_unknown("6.8.3\n"), "6.8.3");
        assert_eq!(version_or_unknown("8.3"), "8.3");
        for bad in [
            "",
            "6",
            "6.8.3-beta",
            "v6.8",
            "6..8",
            "1.2.3.4.5",
            "12345.1",
            "PHP Fatal error: x",
            "6.8 on node7",
        ] {
            assert_eq!(
                version_or_unknown(bad),
                "unknown",
                "reason: facts_shape {bad:?}"
            );
        }
    }

    #[test]
    fn a_line_names_the_ct_and_both_versions_or_unknown() {
        assert_eq!(
            line(112, Some("6.8.3"), Some("8.3.14")),
            "ver 112 6.8.3 8.3.14\n"
        );
        assert_eq!(
            line(118, None, Some("Warning: x")),
            "ver 118 unknown unknown\n"
        );
    }
}
