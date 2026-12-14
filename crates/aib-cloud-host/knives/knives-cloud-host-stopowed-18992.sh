#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SO1-SO14 (18992 12-10, DESIGN-stop-ADD-sshuser r4 §2, §3): who is still to be cut is written down, is never lost or
# made narrower, and nobody is let in before it is paid. Each knife, put in, must turn its test red. Run from the repo
# root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
        -- cargo test -p aib-cloud-host --locked "$1::tests::$4"; }
# SO1 a record that does not read is paid
k stopowed '        line().filter(|l| l.text() == text).unwrap_or(Line {' \
  '        line().filter(|l| l.text() == text).map(Some).unwrap_or(line()).unwrap_or(Line { // knife' \
  what_does_not_read_is_due
# SO2 a record gets narrower
k stopowed '        wide: old.as_ref().map_or(wide, |s| s.wide.max(wide)),' '        wide: old.as_ref().map_or(wide, |s| s.wide.min(wide)), // knife' \
  a_record_only_gets_wider_and_a_stop_again_cuts_nobody
# SO3 a stop done again cuts everybody again
k stopowed '        if !s.due && s.wide >= wide && !a_line {' '        if !s.due && s.wide >= wide && !a_line && false { // knife' \
  a_record_only_gets_wider_and_a_stop_again_cuts_nobody
# SO4 a line that went after the cut is not owed
k stopowed '        if !s.due && s.wide >= wide && !a_line {' '        if !s.due && s.wide >= wide && (!a_line || true) { // knife' \
  a_record_only_gets_wider_and_a_stop_again_cuts_nobody
# SO5 cut for some counts as cut for all
k stopowed '        if !s.due && s.wide >= wide && !a_line {' '        if !s.due && s.wide >= wide.min(s.wide) && !a_line { // knife' \
  a_record_only_gets_wider_and_a_stop_again_cuts_nobody
# SO6 a debt made during the cut is paid by it
k stopowed '    if seen(at, of).as_ref() != Some(cut) {' \
  '    if seen(at, of).as_ref() != Some(cut) && false { // knife' \
  only_the_debt_that_was_seen_is_paid
# SO7 a debt that cannot go to the disk is not kept
k stopowed '    } else if !write_run(at, &p, &line) {' '    } else if !write_run(at, &p, &line) || true { // knife' \
  a_full_disk_neither_loses_a_debt_nor_cuts_for_ever
# SO8 written nowhere and said to be written
k stopowed '    } else if !write_run(at, &p, &line) {' '    } else if !write_run(at, &p, &line) && false { // knife' \
  a_full_disk_neither_loses_a_debt_nor_cuts_for_ever
# SO9 paid in memory does not count: everybody is cut every minute while the disk is full
k stopowed '        let paid = |d: &Line| run.as_ref().is_some_and(|r| !r.due && r.tag == d.tag);' \
  '        let paid = |d: &Line| run.as_ref().is_some_and(|r| !r.due && r.tag == d.tag && false); // knife' \
  a_full_disk_neither_loses_a_debt_nor_cuts_for_ever
# SO10 a site with a debt is clear
k stopowed '    if all.iter().any(|(_, s)| s.due) {' '    if all.iter().any(|(_, s)| s.due && false) { // knife' \
  a_line_may_be_written_only_where_nothing_is_owed
# SO11 a folder that cannot be read has no records
k stopowed '        Err(_) => return None,' '        Err(_) => return Some(Vec::new()), // knife' \
  a_line_may_be_written_only_where_nothing_is_owed
# SO12 a stopped sponsor whose sites were not gone through is clear
k stopowed '        if stopped && !has {' '        if stopped && !has && false { // knife' a_stopped_sponsor_without_a_record_is_due
# SO13 only the computer's own line counts, not its member's
k stopowed '        let stopped = list.computer(s.computer) || list.member(tenant, s.member);' \
  '        let stopped = list.computer(s.computer) || (list.member(tenant, s.member) && false); // knife' \
  a_stopped_sponsor_without_a_record_is_due
# SO14 a site whose lines stay is cut every minute
k stopowed '        .is_some_and(|ago| ago < STUCK_SECS)' '        .is_some_and(|ago| ago < STUCK_SECS.min(1)) // knife' \
  a_site_whose_lines_stay_is_cut_every_ten_minutes
