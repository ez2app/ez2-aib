#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# ez2-host-gate sites / usage / backup / plan / --check-tables and the table's five-word ct line and term
# (c2f0b 11-30; DECISION-council-ez2scope-ebab8-1130 r1 §3 0c / F2 / F3 / F6a, §10;
# DESIGN-ez2host-batch1-shapes-6770f-1130 §1–2). Run from the repo root.
set -eo pipefail
set -eu
hk() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud-host --locked "$4"; }
# GS1 (6770f shapes §1) an s- site code of 5 is taken
hk gate.rs '        return r.len() == 6' \
   '        return r.len() <= 6 // knife' \
   a_table_not_kept_safe_refuses_everything
# GS2 (same) a site + 4 digits code is taken
hk gate.rs '        .is_some_and(|r| (1..=3).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_digit()))' \
   '        .is_some_and(|r| (1..=4).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_digit())) // knife' \
   a_table_not_kept_safe_refuses_everything
# GS3 (0c) a one-label main domain (localhost) is taken
hk gate.rs '        && labels.len() >= 2' \
   '        && !labels.is_empty() // knife' \
   a_table_not_kept_safe_refuses_everything
# GS4 (0c) a label starting with - is taken
hk gate.rs '                && !l.starts_with('\''-'\'')' \
   '                && !l.is_empty() // knife' \
   a_table_not_kept_safe_refuses_everything
# GS5 (0c) a label ending with - is taken
hk gate.rs '                && !l.ends_with('\''-'\'')' \
   '                && !l.is_empty() // knife' \
   a_table_not_kept_safe_refuses_everything
# GS6 (6770f §1: 80 a line) a main domain longer than DOMAIN_MAX is taken
hk gate.rs '    s.len() <= DOMAIN_MAX' \
   '    s.len() <= 253 // knife' \
   a_table_not_kept_safe_refuses_everything
# GS7 (6770f §1: four columns unique) the same main domain in two lines is taken
hk gate.rs '    a.vmid == b.vmid || a.code == b.code || a.site == b.site || a.domain == b.domain' \
   '    a.vmid == b.vmid || a.code == b.code || a.site == b.site // knife' \
   a_table_not_kept_safe_refuses_everything
# GS8 (same) the same site code in two lines is taken
hk gate.rs '    a.vmid == b.vmid || a.code == b.code || a.site == b.site || a.domain == b.domain' \
   '    a.vmid == b.vmid || a.code == b.code || a.domain == b.domain // knife' \
   a_table_not_kept_safe_refuses_everything
# GS9 (Andy 23:0x) a second term line is taken
hk gate.rs '            if plan.term.is_some() {' \
   '            if plan.term.is_some() && false { // knife' \
   a_table_not_kept_safe_refuses_everything
# GS10 (same) 29 February of a common year is taken
hk gate.rs '        2 => 28,' \
   '        2 => 29, // knife' \
   a_table_not_kept_safe_refuses_everything
# GS11 (F2: no code in the answer) the sites answer names the container code
hk gate.rs '                out.push_str(&format!("site {} {s}\n", c.domain));' \
   '                out.push_str(&format!("site {} {s}\n", c.code)); // knife' \
   the_sites_answer_names_each_main_domain_and_state
# GS12 (6770f §2) the answers are not sorted by domain
hk gate.rs '    by_domain.sort_by(|a, b| a.domain.cmp(&b.domain));' \
   '    by_domain.sort_by(|a, b| a.code.cmp(&b.code)); // knife' \
   the_sites_answer_names_each_main_domain_and_state
# GS13 (90856 12) sites with one more word is taken
hk gate.rs '        ["sites"] => Some(Action::Sites),' \
   '        ["sites", ..] => Some(Action::Sites), // knife' \
   another_customers_code_answers_like_one_that_does_not_exist
# GS14 (same) usage with one more word is taken
hk gate.rs '        ["usage"] => Some(Action::Usage),' \
   '        ["usage", ..] => Some(Action::Usage), // knife' \
   another_customers_code_answers_like_one_that_does_not_exist
# GS15 (same) backup with one more word is taken
hk gate.rs '        ["backup"] => Some(Action::Backup),' \
   '        ["backup", ..] => Some(Action::Backup), // knife' \
   another_customers_code_answers_like_one_that_does_not_exist
# GS16 (same) plan with one more word is taken
hk gate.rs '        ["plan"] => Some(Action::Plan),' \
   '        ["plan", ..] => Some(Action::Plan), // knife' \
   another_customers_code_answers_like_one_that_does_not_exist
# GS17 (F3: 讀不到不寫 0) a part not read is written 0
hk gate.rs '            let n = |v: Option<u64>| v.map_or_else(|| "unknown".into(), |v| v.to_string());' \
   '            let n = |v: Option<u64>| v.unwrap_or(0).to_string(); // knife' \
   the_usage_answer_has_three_lines_a_site_and_unknown_for_what_was_not_read
# GS18 (F3) no limit is written unknown
hk gate.rs '                Some(None) => "none".to_owned(),' \
   '                Some(None) => "unknown".to_owned(), // knife' \
   the_usage_answer_has_three_lines_a_site_and_unknown_for_what_was_not_read
# GS19 (F3) the cpu line carries the memory numbers
hk gate.rs '                out.push_str(&format!("cpu {d} {} {}\n", n(u.cpu), lim(u.cpu_max)));' \
   '                out.push_str(&format!("cpu {d} {} {}\n", n(u.mem), lim(u.mem_max))); // knife' \
   the_usage_answer_has_three_lines_a_site_and_unknown_for_what_was_not_read
# GS20 (plan tab: 方案未載明、不猜) no plan line is written as 0
hk gate.rs '                None => out.push_str("plan none\n"),' \
   '                None => out.push_str("plan 0\n"), // knife' \
   the_plan_answer_says_what_the_table_names
# GS21 (plan tab) the site count is not this customer's
hk gate.rs '            out.push_str(&format!("sites {}\n", mine.len()));' \
   '            out.push_str(&format!("sites {}\n", mine.len().max(1) - 1)); // knife' \
   the_plan_answer_says_what_the_table_names
# GS22 (cgroup) cpu.max is not turned into thousandths of a core
hk gate.rs '    Some(Some(quota.saturating_mul(1000) / period))' \
   '    Some(Some(quota.saturating_mul(100) / period)) // knife' \
   the_cgroup_files_are_read_into_numbers_or_not_at_all
# GS23 (cgroup) memory.max max is read as not read
hk gate.rs '        "max" => Some(None),' \
   '        "max" => None, // knife' \
   the_cgroup_files_are_read_into_numbers_or_not_at_all
# GS24 (cgroup) the CPU used is not in thousandths of one core
hk gate.rs '    (wall_usec > 0 && u1 >= u0).then(|| (u1 - u0).saturating_mul(1000) / wall_usec)' \
   '    (wall_usec > 0 && u1 >= u0).then(|| (u1 - u0) / wall_usec) // knife' \
   the_cgroup_files_are_read_into_numbers_or_not_at_all
# GS25 (F6a) a backup state file others may write is taken
hk gate.rs 'before.mode() & 0o022 != 0' \
   'before.mode() & 0o022 == 0o777 // knife' \
   the_backup_answer_reads_the_fresh_state_file_only
# GS26 (F6a: 不拿舊日期充數) a stale backup state file is taken
hk gate.rs '    if age.as_secs() > BACKUP_FRESH_SECS {' \
   '    if age.as_secs() > BACKUP_FRESH_SECS * 1000 { // knife' \
   the_backup_answer_reads_the_fresh_state_file_only
# GS27 (F6a) a site the host says has no backup is shown unknown
hk gate.rs '                    Some(Some((_, None))) => "none".to_owned(),' \
   '                    Some(Some((_, None))) => "unknown".to_owned(), // knife' \
   the_backup_answer_reads_the_fresh_state_file_only
# GS28 (F6a) one vmid twice in the state file is taken
hk gate.rs '        if out.iter().any(|(v, _)| *v == vmid) {' \
   '        if out.iter().any(|(v, _)| *v == vmid) && false { // knife' \
   the_backup_answer_reads_the_fresh_state_file_only
# GS29 (check-tables) no table at all passes
hk gate.rs '    let mut bad = names.is_empty();' \
   '    let mut bad = names.is_empty() && false; // knife' \
   check_tables_names_each_table_and_fails_on_one_bad
# GS30 (check-tables) a clash passes
hk gate.rs '        bad |= word != "ok";' \
   '        bad |= word == "bad"; // knife' \
   check_tables_names_each_table_and_fails_on_one_bad
# GS31 (check-tables) a file name not of the customer shape is printed as it is
hk gate.rs '            format!("name_of_{}_bytes", n.len())' \
   '            n.clone() // knife' \
   check_tables_names_each_table_and_fails_on_one_bad
