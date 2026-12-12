#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HSWP (001c4 12-12, 5b560 丙): host-swap check / apply / undo, the HOSTNEXT swap sheet's host part (r5) in the
# program. Each knife must turn its own test red (the reason named in the comment is the assert's own message, or
# the line it checks). Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# ---- arguments
# HSWP1 an undo time out of 3..=30 is taken (reason: undo_min_2)
k hostswap.rs '.filter(|m| (3..=30).contains(m))?;' '.filter(|m| (3..=30).contains(m) || *m > 0)?; // knife' \
  hostswap::tests::the_arguments_are_read_exactly
# HSWP2 an undo time with a zero before it is taken (reason: undo_min_05)
k hostswap.rs '            (m.to_string() == *text).then_some(Ask::Apply(want, m))' \
  '            (m.to_string() == *text || text.len() == 2).then_some(Ask::Apply(want, m)) // knife' \
  hostswap::tests::the_arguments_are_read_exactly
# ---- reads
# HSWP3 any word after the program name counts as work (reason: customer)
k hostswap.rs '        if BUSY_WORDS.contains(&word) {' '        if BUSY_WORDS.contains(&word) || !word.is_empty() { // knife' \
  hostswap::tests::a_working_word_is_found_after_the_program_name
# HSWP4 a site name of 41 characters is taken (reason: too_long)
k hostswap.rs '        && f[3].len() <= 40' '        && f[3].len() <= 41 // knife' \
  hostswap::tests::a_site_is_the_fourth_word_of_a_ct_line
# HSWP5 a key call refused with another code counts (reason: key_add_rc)
k hostswap.rs '                if r.rc == 2 && w.iter().any(|w| r.text.contains(w)) {' \
  '                if r.rc >= 1 && w.iter().any(|w| r.text.contains(w)) { // knife' \
  hostswap::tests::a_snapshot_is_whole_only_as_r5_judged_it
# HSWP6 a site read cut at the time limit is not seen (reason: ssh_cut)
k hostswap.rs '                } else if r.rc >= 124 {' '                } else if r.rc > 124 { // knife' \
  hostswap::tests::a_snapshot_is_whole_only_as_r5_judged_it
# HSWP7 entry lines without their check are whole (reason: entry_without_check)
k hostswap.rs '    if c < 1 || e != c || u != 1 || a != 1 || d != 1 {' \
  '    if c < 1 || (e != c && e == 0) || u != 1 || a != 1 || d != 1 { // knife' \
  hostswap::tests::a_snapshot_is_whole_only_as_r5_judged_it
# HSWP8 the last newline is not compared (reason: only_the_last_newline)
k hostswap.rs '    if old.text == new.text {' '    if old.text.trim_end() == new.text.trim_end() { // knife' \
  hostswap::tests::the_two_builds_must_say_the_same_bytes
# ---- work
# HSWP9 a known id is said as work (reason: known)
k hostswap.rs '        let head = if known.contains(id) { "KNOWN" } else { "WORK" };' \
  '        let head = if known.contains(id) && id.is_empty() { "KNOWN" } else { "WORK" }; // knife' \
  hostswap::tests::work_says_what_is_half_done_and_the_plans_lying_about
# HSWP10 an old page operation is said as waiting (reason: old)
k hostswap.rs '        if now.saturating_sub(m) < PAGE_OP_YOUNG {' '        if now.saturating_sub(m) < PAGE_OP_YOUNG * 10 { // knife' \
  hostswap::tests::work_says_what_is_half_done_and_the_plans_lying_about
# HSWP11 a plan a journal carried out is said as work (reason: escaped_and_used)
k hostswap.rs '            if field_is(l, "state", "verified", false) {' \
  '            if field_is(l, "state", "verified", false) && l.is_empty() { // knife' \
  hostswap::tests::work_says_what_is_half_done_and_the_plans_lying_about
# HSWP12 a plan lying about does not stop the swap (reason: plan_lying_about_rc)
k hostswap.rs '            !lines.iter().any(|l| l.starts_with("WORK "))' \
  '            !lines.iter().any(|l| l.starts_with("WORK ") && l.contains(" lock ")) // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# ---- B0
# HSWP13 a binary that is not --new-sha runs the swap (reason: new_sha said: this binary is not --new-sha)
k hostswap.rs '    if sha_bytes(&me) != w.new_sha {' '    if sha_bytes(&me) != w.new_sha && me.is_empty() { // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP14 another commit runs the swap (reason: other_commit_rc)
k hostswap.rs '    if !build_info_names(&places.build_info, version, &w.commit) {' \
  '    if !build_info_names(&places.build_info, version, &w.commit) && version.is_empty() { // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP15 an undo of an earlier sheet still waiting does not stop it (reason: old_undo_rc)
k hostswap.rs '    live.is_empty()' '    live.is_empty() || live.len() < 5 // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP16 the host lock is not waited for (reason: waited)
k hostswap.rs '    if let Err(why) = busy(places, sys, 30) {' '    if let Err(why) = busy(places, sys, 0) { // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP17 a process at work is not seen (reason: at_work_rc)
k hostswap.rs '        if let Some(word) = busy_word(line.trim_end()) {' \
  '        if let Some(word) = busy_word(line.trim_end()).filter(|w| *w != "backup") { // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP18 a host program others may write is swapped (reason: mode_775_rc)
k hostswap.rs $'    }\n    if hm != want_own(places, 0o755) {' $'    }\n    if hm != want_own(places, 0o755) && hm.is_empty() { // knife' \
  hostswap::tests::b0_stops_on_what_r5_stopped_on
# HSWP19 a stopped list others may write is taken (reason: list_writable_rc)
k hostswap.rs '        if !rootown(places, &sl) {' '        if !rootown(places, &sl) && sl.as_os_str().is_empty() { // knife' \
  hostswap::tests::a_list_others_may_write_stops_before_any_change
# ---- B2, B4
# HSWP20 apply does not compare the two builds before the change (reason: b2_compare_rc)
k hostswap.rs '    if let Err(n) = compare(&s0, &s1) {' '    if let Err(n) = compare(&s0, &s0).and(compare(&s1, &s1)) { // knife' \
  hostswap::tests::a_new_build_that_says_otherwise_stops_before_the_timer
# HSWP21 the timer is armed for seconds, not minutes (reason: timer_argv)
k hostswap.rs '            format!("--on-active={undo_min}m"),' '            format!("--on-active={undo_min}"), // knife' \
  hostswap::tests::apply_swaps_keeps_the_old_one_and_cancels_the_timer
# HSWP22 a timer that was not armed lets the swap go on (reason: arm_fails_rc)
k hostswap.rs '    if arm.rc != 0 {' '    if arm.rc != 0 && arm.out.len() > 1_000_000 { // knife' \
  hostswap::tests::a_timer_that_cannot_be_armed_changes_nothing
# ---- B5..B7
# HSWP23 the old file is not kept as .prev (reason: prev)
k hostswap.rs '            && fs::rename(&prev_new, self.places.with_suffix(".prev")).is_ok();' \
  '            && fs::rename(&prev_new, self.places.with_suffix(".prev2")).is_ok(); // knife' \
  hostswap::tests::apply_swaps_keeps_the_old_one_and_cancels_the_timer
# HSWP24 the new build in place is not compared (reason: b6_compare_swapped_anyway)
k hostswap.rs '    if let Err(n) = compare(&s0, &s2) {' '    if let Err(n) = compare(&s0, &s0).and(compare(&s2, &s2)) { // knife' \
  hostswap::tests::a_build_that_says_otherwise_once_in_place_is_put_back
# HSWP25 a timer that fired before B7 is not seen (reason: b7_saw_timer_rc)
k hostswap.rs '    if bk.join("AUTO-UNDO.log").exists() {' '    if bk.join("AUTO-UNDO.log").exists() && bk.as_os_str().is_empty() { // knife' \
  hostswap::tests::the_timer_firing_before_b7_puts_the_old_one_back
# HSWP26 the time budget is not kept (reason: b7_budget_rc)
k hostswap.rs '    if sys.elapsed().saturating_sub(armed) >= budget {' \
  '    if sys.elapsed().saturating_sub(armed) >= budget + 1000 { // knife' \
  hostswap::tests::the_time_budget_is_kept_before_b7
# HSWP27 the rollback reads back the wrong build (reason: rollback_read_back_failed)
k hostswap.rs '        let back = self.is(&self.w.old_sha);' '        let back = self.is(&self.w.new_sha); // knife' \
  hostswap::tests::a_build_that_says_otherwise_once_in_place_is_put_back
# HSWP28 the staged file is made others may write (reason: swap_ok_rc)
k hostswap.rs '    write_new(p, bytes, m.mode() & 0o7777, m.uid(), m.gid())' \
  '    write_new(p, bytes, (m.mode() & 0o7777) | 0o020, m.uid(), m.gid()) // knife' \
  hostswap::tests::apply_swaps_keeps_the_old_one_and_cancels_the_timer
# ---- undo
# HSWP29 undo writes over another program (reason: other)
k hostswap.rs '    } else if !there(hc) || same_bytes(&new, hc) {' '    } else if !there(hc) || same_bytes(&new, hc) || there(&kept) { // knife' \
  hostswap::tests::undo_puts_back_only_over_what_the_swap_placed
# HSWP30 undo does not put the old one back when none is there (reason: none_there)
k hostswap.rs '    } else if !there(hc) || same_bytes(&new, hc) {' '    } else if (!there(hc) && !there(&kept)) || same_bytes(&new, hc) { // knife' \
  hostswap::tests::undo_puts_back_only_over_what_the_swap_placed
# HSWP31 a keep dir others may write is used (reason: keep_dir_rc)
k hostswap.rs '.iter().all(|d| rootdir(places, d));' '.iter().all(|d| rootdir(places, d) || d.exists()); // knife' \
  hostswap::tests::a_keep_dir_others_may_write_stops_before_the_timer
# HSWP32 "no-hash" is taken as known: every plan without a hash would pass (reason: known_no_hash; afb95 L1)
k hostswap.rs '        if !known_id(id) || id == "no-hash" {' '        if !known_id(id) || id == "no-hash!" { // knife' \
  hostswap::tests::the_arguments_are_read_exactly
# HSWP33 the build info mark is written in the code again (reason: mark_in_code; the 77ccfbf893 build)
k hostswap.rs 'not commit {} with dirty=0",' 'not commit {} with dirty=0 aib-build-info", // knife' \
  hostswap::tests::this_module_writes_no_build_info_mark
# HSWP34 a build with dirty=1 is taken: only the first two words are read (reason: dirty_1)
k hostswap.rs "    rest.split(' ').eq(want.iter().map(String::as_str))" \
  "    rest.split(' ').take(2).eq(want.iter().take(2).map(String::as_str)) // knife" \
  hostswap::tests::the_build_info_is_read_word_by_word
# ---- the customers' tables (EU02 12-12: a `plan 4` line made the check panic)
# HSWP35 the fourth word is taken before the line is known to have one (reason: panicked at site_of_line, index out of bounds)
k hostswap.rs '    ok.then(|| f[3])' '    ok.then_some(f[3]) // knife' \
  hostswap::tests::a_site_is_the_fourth_word_of_a_ct_line
# HSWP36 the same, seen by a whole check on a table as the host has them (reason: panicked at site_of_line)
k hostswap.rs '    ok.then(|| f[3])' '    ok.then_some(f[3]) // knife' \
  hostswap::tests::check_reads_only_and_says_the_builds_agree
# HSWP37 a file that is no customer's table is read for sites (reason: s-not in the list)
k hostswap.rs '        if !n.ends_with(".list") {' '        if !n.ends_with(".list") && !n.ends_with(".txt") { // knife' \
  hostswap::tests::the_sites_are_read_out_of_a_whole_customers_table
