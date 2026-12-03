#!/usr/bin/env bash
# aib-xtask knife-baseline knives KB1-KB10 (08de5 12-03; ebab8 16:33: a knife "bites" only against a command that is green
# with no knife in, the 12-03 logtail 7/7 that bit a test already red; 3e53b N2, f163c M1 / L1 / L2 / N1).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kb() { python3 -I scripts/knife.py xtask/src/knife_baseline.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_baseline::tests::$3"; }
# KB1 a command red with no knife in is read as a baseline
kb '        Noop::Red => Some(format!("it fails with no knife in (rc {:?})", r.rc)),' \
   '        Noop::Red => { let _ = r.rc; None } // knife' \
   red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline
# KB2 a filter that ran none of the knives' tests is read as green
kb '        Noop::NotSeenPassing(m) => Some(format!("not seen passing: {}", m.join(", "))),' \
   '        Noop::NotSeenPassing(m) => { let _ = m; None } // knife' \
   red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline
# KB3 (f163c L1) a command past its limit is read as green
kb '        Noop::Dirty(why) => Some(format!("it did not end cleanly: {why:?}")),' \
   '        Noop::Dirty(why) => { let _ = why; None } // knife' \
   red_without_a_knife_or_a_test_that_never_ran_is_not_a_baseline
# KB4 knives of scripts not named are run too
kb '            .filter(|k| crate::knife_precheck::written_in(&k.at) == s)' \
   '            .filter(|k| true || crate::knife_precheck::written_in(&k.at) == s) // knife' \
   knives_on_one_command_are_run_once_and_each_test_is_needed
# KB5 a script with no knife found passes as green
kb '        if mine.is_empty() {' \
   '        if false && mine.is_empty() { // knife' \
   a_script_with_no_knife_or_an_unknown_word_is_refused
# KB6 (3e53b N2) the baseline runs under the caller's umask, not the scripts' 022
kb '        w.extend(["sh", "-c", "umask 022 && exec \"$0\" \"$@\""].map(String::from));' \
   '        w.extend(["sh", "-c", "umask 077 && exec \"$0\" \"$@\""].map(String::from)); // knife' \
   the_baseline_runs_under_the_scripts_umask
# KB7 (f163c M1 MA) a red command still ends in 0
kb '    u8::from(red > 0)' \
   '    u8::from(false && red > 0) // knife' \
   the_exit_code_says_green_red_or_refused
# KB8 (f163c M1 MB) a knife left in the file it cuts is run over
kb '        Ok(d) if d.is_empty() => {}' \
   '        Ok(d) if true || d.is_empty() => {} // knife' \
   the_exit_code_says_green_red_or_refused
# KB9 (f163c M1 MC) a refused scan ends in 0
kb '        Err(e) => return refused("the scripts", &e),' \
   '        Err(e) => return 0 & refused("the scripts", &e), // knife' \
   the_exit_code_says_green_red_or_refused
# KB10 (f163c N1) a renamed file is read as one path, its old name lost
kb "        if matches!(e.first(), Some(b'R' | b'C')) {" \
   "        if false && matches!(e.first(), Some(b'R' | b'C')) { // knife" \
   a_rename_and_a_path_with_spaces_are_read_whole
echo "KNIVES-OK baseline 10"
