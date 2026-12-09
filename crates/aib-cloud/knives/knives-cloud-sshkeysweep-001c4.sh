#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SW1-SW18 (001c4 12-10, customer ssh P2b-1: DESIGN-p2b-sshkey-sweep r1 + r2): the daily sweep only narrows. A line
# in a shape it did not write leaves the whole site as it is (r2 §A); without a roster to judge by only ended lines
# go; a stale line stays only if it is the roster's but for an earlier end; an orphan account is emptied, closed and
# cut; the hop is closed only when the roster opens nothing; only a missing jump block stops the run; exit codes take
# the worst in the order 7 > 4 > 3 > 1 > 0; the timer runs daily at 00:15 UTC.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sw() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkeysweep.rs "$1" "$2" --expect-fail "sshkeysweep::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkeysweep::tests::$3"; }
# SW1 a line the sweep did not write no longer stops the site
sw '    if legacy_jump + legacy_ct > 0 {' \
   '    if legacy_jump + legacy_ct > 0 && false { // knife' \
   a_line_the_sweep_did_not_write_leaves_the_site_as_it_is
# SW2 the container's file is not looked at for such lines
sw '    let legacy_ct = site.ct_actual.map_or(0, |c| legacy(c, shaped_ct));' \
   '    let legacy_ct = site.ct_actual.map_or(0, |c| legacy(c, shaped_ct) * 0); // knife' \
   a_line_the_sweep_did_not_write_leaves_the_site_as_it_is
# SW3 a container line from any source passes as the sweep's
sw '    if from != HOP_FROM || !is_end(end) {' \
   '    if (from != HOP_FROM && false) || !is_end(end) { // knife' \
   a_line_the_sweep_did_not_write_leaves_the_site_as_it_is
# SW4 a jump line with another forced command passes as the sweep's
sw "    if tail.strip_suffix('\"')? != NOLOGIN || !is_address(forward) || !is_end(end) {" \
   "    if (tail.strip_suffix('\"')? != NOLOGIN && false) || !is_address(forward) || !is_end(end) { // knife" \
   a_line_the_sweep_did_not_write_leaves_the_site_as_it_is
# SW5 a stale line with a later end is kept
sw '                if as_wanted == **w && s.end <= want_end {' \
   '                if as_wanted == **w && (s.end <= want_end || !s.end.is_empty()) { // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
# SW6 a stale line is compared by its end alone (another forward is kept)
sw '                if as_wanted == **w && s.end <= want_end {' \
   '                if (as_wanted == **w || !as_wanted.is_empty()) && s.end <= want_end { // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
# SW7 a line ending at now is left
sw '        if s.end <= now_word {' \
   '        if s.end < now_word { // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SW8 a revoked key is logged as merely removed
sw '                let what = if member.as_ref().is_some_and(|m| m.1) {' \
   '                let what = if member.as_ref().is_some_and(|m| m.1 && false) { // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SW9 lines the roster wants and the files lack are not counted
sw '        .filter(|w| shape(w).is_some_and(|s| !present.contains(&s.key.line)))' \
   '        .filter(|w| shape(w).is_some_and(|s| !present.contains(&s.key.line) && false)) // knife' \
   revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added
# SW10 without a roster, live lines go too
sw '        let Some(want) = want else {' \
   '        let Some(want) = want.or(Some(&[][..])) else { // knife' \
   without_a_roster_to_judge_by_only_ended_lines_go
# SW11 a roster with keys not migrated is judged by anyway
sw '        RosterIn::Read(r) if roster::unmigrated_ssh_keys(r) > 0 => {' \
   '        RosterIn::Read(r) if roster::unmigrated_ssh_keys(r) > 99 => { // knife' \
   without_a_roster_to_judge_by_only_ended_lines_go
# SW12 an orphan account's lines are not taken out as orphan
sw '            out.notes.push(note(What::Orphan));' \
   '            out.notes.push(note(What::Removed)); // knife' \
   an_orphan_account_is_emptied_closed_and_cut
# SW13 an orphan account is not cut when its file is already empty
sw '    plan.disconnect = jump_changes || ct_changes || orphan;' \
   '    plan.disconnect = jump_changes || ct_changes || (orphan && false); // knife' \
   an_orphan_account_is_emptied_closed_and_cut
# SW14 the hop is closed whenever the roster opens nothing, even when it is already closed
sw '        plan.hop_off = site.hop_on && want_jump.is_empty();' \
   '        plan.hop_off = site.hop_on || want_jump.is_empty(); // knife' \
   the_hop_closes_when_the_roster_opens_nothing_and_never_opens
# SW15 a jump block with more in it passes as the same
sw '        Some(text) if text == JUMP_DROPIN => CutOver::Same,' \
   '        Some(text) if text.starts_with(JUMP_DROPIN) => CutOver::Same, // knife' \
   the_cut_over_is_read_and_only_its_absence_stops
# SW16 a stuck write ranks below a rolled-back one
sw '        7 => 4,' \
   '        7 => 2, // knife' \
   exit_codes_take_the_worst_in_their_order
# SW17 a second calendar line in the timer (at midnight) is not seen
sw 'Persistent=true
RandomizedDelaySec=0
Unit=' \
   'Persistent=true
RandomizedDelaySec=0
OnCalendar=*-*-* 00:00:00 UTC
Unit=' \
   the_timer_runs_daily_at_a_quarter_past_midnight_utc_without_arguments
# SW18 a stale line kept does not make the site worth a look
sw '        || plan.notes.iter().any(|n| n.what == What::StaleKept);' \
   '        || plan.notes.iter().any(|n| n.what == What::StaleKept && false); // knife' \
   a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end
