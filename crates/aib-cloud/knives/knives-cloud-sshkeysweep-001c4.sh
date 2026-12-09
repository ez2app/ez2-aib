#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SWP1-SWP27 (001c4 12-10, customer ssh P2b-1: DESIGN-p2b-sshkey-sweep r1-r3): the daily sweep only narrows. A line
# in a shape it did not write leaves the whole site as it is when it is in the jump file, and only the container's
# file and the hop when it is there (r2 §A, r3); without a roster to judge by only ended lines
# go; a stale line stays only if it is the roster's but for an earlier end; an orphan account is emptied, closed and
# cut; the hop is closed only when the roster opens nothing; only a missing jump block stops the run; exit codes take
# the worst in the order 7 > 4 > 3 > 0, findings go to the summary; the timer runs daily at 00:15 UTC and after a boot.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sw() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkeysweep.rs "$1" "$2" --expect-fail "sshkeysweep::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkeysweep::tests::$3"; }
# SWP1 a line the sweep did not write in the jump file no longer stops the site
sw '    if legacy_jump > 0 {' \
   '    if legacy_jump > 0 && false { // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP2 the container's file is not looked at for such lines
sw '    let legacy_ct = site.ct_actual.map_or(0, |c| legacy(c, shaped_ct));' \
   '    let legacy_ct = site.ct_actual.map_or(0, |c| legacy(c, shaped_ct) * 0); // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP3 a container line from any source passes as the sweep's
sw '    if from != HOP_FROM || !is_end(end) {' \
   '    if (from != HOP_FROM && false) || !is_end(end) { // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP4 a jump line with another forced command passes as the sweep's
sw "    if tail.strip_suffix('\"')? != NOLOGIN || !is_address(forward) || !is_end(end) {" \
   "    if (tail.strip_suffix('\"')? != NOLOGIN && false) || !is_address(forward) || !is_end(end) { // knife" \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP5 a stale line with a later end is kept
sw '                if as_wanted == **w && s.end <= want_end {' \
   '                if as_wanted == **w && (s.end <= want_end || !s.end.is_empty()) { // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
# SWP6 a stale line is compared by its end alone (another forward is kept)
sw '                if as_wanted == **w && s.end <= want_end {' \
   '                if (as_wanted == **w || !as_wanted.is_empty()) && s.end <= want_end { // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
# SWP7 a line ending at now is left
sw '        if s.end <= now_word {' \
   '        if s.end < now_word { // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SWP8 a revoked key is logged as merely removed
sw '                let what = if member.as_ref().is_some_and(|m| m.1) {' \
   '                let what = if member.as_ref().is_some_and(|m| m.1 && false) { // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SWP9 lines the roster wants and the files lack are not counted
sw '        .filter(|w| shape(w).is_some_and(|s| !present.contains(&s.key.line)))' \
   '        .filter(|w| shape(w).is_some_and(|s| !present.contains(&s.key.line) && false)) // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SWP10 without a roster, live lines go too
sw '        let Some(want) = want else {' \
   '        let Some(want) = want.or(Some(&[][..])) else { // knife' \
   without_a_roster_to_judge_by_only_ended_lines_go
# SWP11 a roster with keys not migrated is judged by anyway
sw '        RosterIn::Read(r) if roster::unmigrated_ssh_keys(r) > 0 => {' \
   '        RosterIn::Read(r) if roster::unmigrated_ssh_keys(r) > 99 => { // knife' \
   without_a_roster_to_judge_by_only_ended_lines_go
# SWP12 an orphan account's lines are not taken out as orphan
sw '            out.notes.push(note(What::Orphan));' \
   '            out.notes.push(note(What::Removed)); // knife' \
   an_orphan_account_is_emptied_closed_and_cut
# SWP13 an orphan account is not cut when its file is already empty
sw '    plan.disconnect = jump_changes || ct_changes || orphan;' \
   '    plan.disconnect = jump_changes || ct_changes || (orphan && false); // knife' \
   an_orphan_account_is_emptied_closed_and_cut
# SWP14 the hop is closed whenever the roster opens nothing, even when it is already closed
sw '        plan.hop_off = site.hop_on && want_jump.is_empty() && !ct_held;' \
   '        plan.hop_off = site.hop_on || want_jump.is_empty() && !ct_held; // knife' \
   the_hop_closes_when_the_roster_opens_nothing_and_never_opens
# SWP15 a jump block with more in it passes as the same
sw '        Some(text) if text == JUMP_DROPIN => CutOver::Same,' \
   '        Some(text) if text.starts_with(JUMP_DROPIN) => CutOver::Same, // knife' \
   the_cut_over_is_read_and_only_its_absence_stops
# SWP16 a stuck write ranks below a rolled-back one
sw '        7 => 3,' \
   '        7 => 1, // knife' \
   exit_codes_take_the_worst_in_their_order
# SWP17 a second calendar line in the timer (at midnight) is not seen
sw $'Persistent=true\nRandomizedDelaySec=0\nUnit=' \
   $'Persistent=true\nRandomizedDelaySec=0\nOnCalendar=*-*-* 00:00:00 UTC\nUnit=' \
   the_timer_runs_daily_at_a_quarter_past_midnight_utc_without_arguments
# SWP27 no run after a boot (5b560 12-10: daily and 5 minutes after a boot)
sw $'OnBootSec=5min\nPersistent=true' \
   $'OnStartupSec=5min\nPersistent=true' \
   the_timer_runs_daily_at_a_quarter_past_midnight_utc_without_arguments
# SWP18 a roster that cannot be used does not fail the run (5b560 §H)
sw '    if plan.skip.is_some() {' \
   '    if plan.skip.is_some() && false { // knife' \
   without_a_roster_to_judge_by_only_ended_lines_go
# SWP19 a customer's own line in the container stops the jump file narrowing too (afb95 L1 on r2)
sw '    let ct = site.ct_actual.filter(|_| !ct_held).map(|actual| {' \
   '    let ct = site.ct_actual.filter(|_| !ct_held || true).map(|actual| { // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP20 the hop is closed under a container line the sweep did not write
sw '        plan.hop_off = site.hop_on && want_jump.is_empty() && !ct_held;' \
   '        plan.hop_off = site.hop_on && want_jump.is_empty() && (!ct_held || true); // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP21 a customer's own line in the container is not counted as foreign (5b560 §H)
sw '            _ => plan.ct_legacy,' \
   '            _ => plan.ct_legacy * 0, // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP22 ended and revoked lines light the site's card
sw '        self.foreign > 0 || self.drift > 0' \
   '        self.foreign > 0 || self.drift > 0 || self.expired > 0 // knife' \
   the_summary_counts_what_was_found_and_lights_only_foreign_lines_and_drift
# SWP23 a stale line taken out is not counted as stale
sw '            stale: count(&[What::StaleKept, What::StaleRemoved]),' \
   '            stale: count(&[What::StaleKept]), // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
# SWP24 an end longer than the tool's 12 digits and Z passes as the tool's (aeb5c #1007 L1)
sw '    b.len() == 13 && b[..12].iter().all(u8::is_ascii_digit) && b[12] == b'"'"'Z'"'"'' \
   '    b.len() >= 13 && b[..12].iter().all(u8::is_ascii_digit) && b[12] == b'"'"'Z'"'"' // knife' \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP25 a forward to a name, not an address, passes as the tool's (aeb5c #1007 L1)
sw "    !s.is_empty() && s.len() <= 15 && s.bytes().all(|c| c.is_ascii_digit() || c == b'.')" \
   "    !s.is_empty() && s.len() <= 15 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.') // knife" \
   a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site
# SWP26 a stale line kept also brings the roster's line in: the sweep adds a line (aeb5c #1007 L1)
sw '                    out.notes.push(note(What::StaleKept));' \
   '                    out.notes.push(note(What::StaleKept)); out.kept.push(String::from(w.as_str())); // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
