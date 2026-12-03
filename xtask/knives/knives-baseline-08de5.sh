#!/usr/bin/env bash
# aib-xtask knife-baseline knives KB1-KB6 (08de5 12-03; ebab8 16:33: a knife "bites" only against a command that is green
# with no knife in, the 12-03 logtail 7/7 that bit a test already red).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kb() { python3 -I scripts/knife.py xtask/src/knife_baseline.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_baseline::tests::$3"; }
# KB1 a command red with no knife in is read as a baseline
kb '    if !ok {' \
   '    if false && !ok { // knife' \
   red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline
# KB2 a filter that ran none of the knives' tests is read as green
kb '        .filter(|t| !output.contains(t.as_str()))' \
   '        .filter(|t| false && !output.contains(t.as_str())) // knife' \
   red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline
# KB3 a knife left in a cut file is not seen
kb '        .filter_map(|l| l.get(3..).map(str::to_string))' \
   '        .filter_map(|l| l.get(3..).map(str::to_string)).filter(|_| false) // knife' \
   a_file_a_knife_cuts_with_changes_is_seen
# KB4 knives of scripts not named are run too
kb '            .filter(|k| crate::knife_precheck::written_in(&k.at) == s)' \
   '            .filter(|k| true || crate::knife_precheck::written_in(&k.at) == s) // knife' \
   knives_on_one_command_are_run_once_and_each_test_is_needed
# KB5 a script with no knife found passes as green
kb '        if mine.is_empty() {' \
   '        if false && mine.is_empty() { // knife' \
   a_script_with_no_knife_or_an_unknown_word_is_refused
# KB6 (3e53b N2) the baseline runs under the caller's umask, not the scripts' 022
kb '        c.args(["-c", "umask 022 && exec \"$0\" \"$@\""]).args(cmd);' \
   '        c.args(["-c", "umask 077 && exec \"$0\" \"$@\""]).args(cmd); // knife' \
   the_baseline_runs_under_the_scripts_umask
echo "KNIVES-OK baseline 6"
