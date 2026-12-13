#!/usr/bin/env bash
# aib-knives: os=unix
# How many knives of a file bit is written down by aib-knife itself and read by run-knives.sh (DESIGN-knife-count
# r3; 18992 12-13): after the files are back, in a new file out of the tree, and nothing else is believed.
# Run from the repo root.
set -eu
kc() { python3 -I scripts/knife.py crates/aib-knife/src/count.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib count::; }
kb() { python3 -I scripts/knife.py crates/aib-knife/src/bin/aib-knife.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --test stop; }
kr() { python3 -I scripts/knife.py crates/aib-knife/run-knives.sh "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-xtask --locked run_knives::; }
# CF1 the count goes into the tree; CF2 an older one is taken; CF3 and written over
kc '        if dir.starts_with(&tree) {' '        if dir == tree.join("target") {' \
  a_count_goes_out_of_the_tree_into_a_folder_that_is_there
kc '        if path.symlink_metadata().is_ok() {' '        if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {' \
  the_count_says_the_file_what_bit_and_of_how_many
kc '            .create_new(true)' '            .create(true).truncate(true)' \
  the_count_says_the_file_what_bit_and_of_how_many
# CF4 what did not bite is left out of the total; CF5 a file that leaves here reads as one that ran
kc '            s.total(),' '            s.total() - s.survived,' \
  the_count_says_the_file_what_bit_and_of_how_many
kc '            if s.left_here { "left" } else { "here" },' '            if s.left_here { "here" } else { "here" },' \
  the_count_says_the_file_what_bit_and_of_how_many
# CF6 what the run says is not written
kb '            c.write(&knives, &sum)?;' '            let _ = (c, &knives, &sum);' \
  a_count_is_left_only_by_a_run_that_ended
# CF7 no count at all is green; CF8 one that did not bite is; CF9 nothing run is
kr '        why=no_count' '        why="" # knife' \
  a_runner_is_believed_only_by_the_count_it_leaves
kr '        [ "$n_bit" = "$n_all" ] || why=not_all_bit' '        : # knife' \
  a_runner_is_believed_only_by_the_count_it_leaves
kr '        [ "$n_all$n_ctl$left" != 00here ] || why=none_ran' '        : # knife' \
  a_runner_is_believed_only_by_the_count_it_leaves
# CF10 the count of another script is taken for this one's
kr '      if [[ "$said" =~ $count_re ]] && [ "${BASH_REMATCH[1]}" = "$f" ]; then' '      if [[ "$said" =~ $count_re ]]; then # knife' \
  a_runner_is_believed_only_by_the_count_it_leaves
# CF11 bash runs the script all the same; CF12 a runner in the tree is taken; CF13 the knives see the runner
kr '  [ -z "$runner" ] || cmd=(' '  [ -n "$runner" ] || cmd=(' \
  a_runner_is_believed_only_by_the_count_it_leaves
kr '    "$PWD"/*) echo' '    "$PWD"/knife/*) echo' \
  a_runner_in_the_tree_or_not_there_is_refused
kr 'unset AIB_KNIVES_RUNNER' ': # knife: kept' \
  a_runner_is_believed_only_by_the_count_it_leaves
