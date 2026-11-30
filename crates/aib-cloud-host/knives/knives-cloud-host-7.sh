#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# ez2-host-gate `site <main domain>` and the site facts file (c2f0b 11-30; ebab8 23:27 F23–F25, 6770f 23:27).
# Run from the repo root.
set -eo pipefail
set -eu
hk() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud-host --locked "$4"; }
# SF1 (ebab8 23:27 F23–F25; DECISION §4 逐字等於表內) a main domain in another case is taken
hk gate.rs '        ["site", domain] => mine.iter().find(|c| c.domain == *domain).map(Action::Site),' \
   '        ["site", domain] => mine.iter().find(|c| c.domain.eq_ignore_ascii_case(domain)).map(Action::Site), // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF2 (6770f 23:27) a version of 1 or 5 numbers is taken
hk gate.rs '        && (2..=4).contains(&parts.len())' \
   '        && (1..=9).contains(&parts.len()) // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF3 (same) a version longer than 10 (an 80-letter ver line) is taken
hk gate.rs '    s.len() <= 10' \
   '    s.len() <= 20 // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF4 (same) one vmid twice in the facts file is taken
hk gate.rs '        if out.iter().any(|(x, _, _)| *x == vmid) {' \
   '        if out.iter().any(|(x, _, _)| *x == vmid) && false { // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF5 (same) a word not a version nor unknown is taken
hk gate.rs '                w if version_ok(w) => Some(Some(w.to_owned())),' \
   '                w if !w.is_empty() => Some(Some(w.to_owned())), // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF6 (F24) the site answer gives another container's versions
hk gate.rs '                .and_then(|b| b.iter().find(|(v, _, _)| *v == c.vmid));' \
   '                .and_then(|b| b.iter().find(|(v, _, _)| *v != c.vmid)); // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF7 (F24: 讀不到不寫 0) an unknown version is written 0
hk gate.rs '                v.and_then(Option::as_deref).unwrap_or("unknown").to_owned()' \
   '                v.and_then(Option::as_deref).unwrap_or("0").to_owned() // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF8 (F23) the site answer names the site code
hk gate.rs '            out.push_str(&format!("site {d} {st}\n"));' \
   '            out.push_str(&format!("site {} {st}\n", c.site)); let _ = d; // knife' \
   the_site_answer_is_one_site_by_its_exact_main_domain
# SF9 (3e53b M1) only the state folder is checked, not the one above it
hk gate.rs '    if !dir_kept(dir) || !dir.parent().is_some_and(dir_kept) {' \
   '    if !dir_kept(dir) && !dir.parent().is_some_and(dir_kept) { // knife' \
   the_backup_answer_reads_the_fresh_state_file_only
# SF10 (3e53b L1) an all-digit last label (an address's shape) passes as a main domain
hk gate.rs '            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase()))' \
   '            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase() || b.is_ascii_digit())) // knife' \
   a_table_not_kept_safe_refuses_everything
# SF11 (3e53b --try (b)) the forced command takes more than its four words
hk gate.rs '        [c1, customer, r1, role] if c1 == "--customer" && r1 == "--role" => {' \
   '        [c1, customer, r1, role, ..] if c1 == "--customer" && r1 == "--role" => { // knife' \
   the_host_text_is_read_into_a_word_and_numbers
