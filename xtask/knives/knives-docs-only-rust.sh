#!/usr/bin/env bash
# aib-xtask docs-only and ci-catchup knives (12-22, the Rust ones beside docs_only.py and ci_catchup.py).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
do_() { python3 -I scripts/knife.py xtask/src/docs_only.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --test docs_only "$3"; }
du_() { python3 -I scripts/knife.py xtask/src/docs_only.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "docs_only::tests::$3"; }
cu() { python3 -I scripts/knife.py xtask/src/ci_catchup.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "ci_catchup::tests::$3"; }
iv() { python3 -I scripts/knife.py xtask/src/invisible.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "invisible::tests::$3"; }
ci() { python3 -I scripts/knife.py .github/workflows/ci.yml "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --test ci_cells "$3"; }
# DO1 a push to main can be light
du_ '    if event != "pull_request" {' '    if event != "pull_request" && false {' a_push_is_never_light
# DO2 no file listed is a change of documents only
do_ '    if files.is_empty() {' '    if files.is_empty() && false {' the_rust_one_passes_every_check
# DO3 the workflows can be light when Rust means more one day
du_ '        .find(|f| f.trim().starts_with(NEVER_LIGHT))' '        .find(|f| f.trim().starts_with(NEVER_LIGHT) && false)' github_is_never_light_whatever_counts_as_rust
# DO4 a change that no list has leaves the Rust cells out
do_ '            Some(dir) => p.starts_with(dir),' '            Some(dir) => p == dir,' the_rust_one_passes_every_check
# DO5 a broken link is no problem
do_ '                .filter(|(_, _, dest)| !dest.exists())' '                .filter(|(_, _, dest)| !dest.exists() && false)' the_rust_one_passes_every_check
# DO6 what pointed at a deleted document is not looked at
do_ '    for b in after_delete(root, &gone) {' '    for b in after_delete(root, &[]) {' the_rust_one_passes_every_check
# DO7 problems are said and the check stays green
do_ '            u8::from(!ok)' '            u8::from(!ok && false)' the_rust_one_passes_every_check
# DO8 a line ends only at \n
du_ "        if c == '\\r' && it.next_if" "        if c == '~' && it.next_if" lines_have_python_s_numbers
# CU1 a red run is run again
cu 'text(run, "conclusion") == "cancelled"' 'text(run, "conclusion") != "success"' red_waiting_running_and_other_runs_are_left_alone
# CU2 no end to the tries
cu '        if attempt > self.max_reruns {' '        if attempt > self.max_reruns && false {' twice_for_one_commit_and_then_an_alert
# CU3 the head moved on and the old one is run again
cu '        if now != sha {' '        if now != sha && false {' what_changed_while_it_looked_is_left_alone
# CU4 another one was at it and it is run once more
cu '        if !cancelled(&again) || attempt_of(&again) != attempt {' '        if !cancelled(&again) {' what_changed_while_it_looked_is_left_alone
# CU5 any workflow of the commit counts
cu 'r["path"] == self.workflow && r["head_sha"] == sha' 'r["head_sha"] == sha' red_waiting_running_and_other_runs_are_left_alone
# CU6 what cannot be listed is nothing to do
cu '            Err(()) => {' '            Err(()) if false => { unreachable!() } Err(()) => { return Act::Nothing;' what_cannot_be_read_or_run_again_is_an_alert
# CU7 a rerun that was refused is a rerun
cu '        let (rc, out) = gh(&["run", "rerun", &id.to_string(), "--repo", self.repo]);' '        let (rc, out) = (0 * gh(&["run", "rerun", &id.to_string(), "--repo", self.repo]).0, String::new());' what_cannot_be_read_or_run_again_is_an_alert
# CU8 the oldest run of the commit decides
cu '        Ok(ours.max_by_key(when).cloned())' '        Ok(ours.min_by_key(when).cloned())' the_newest_run_of_the_commit_decides
# CC1 the machine that is asked for and the cell that runs are not the same any more
ci "      RUN_CELL: \${{ (matrix.os != 'macos-latest' || matrix.python == '3.12'" "      RUN_CELL: \${{ (matrix.os != 'macos-latest' || matrix.python == '3.14'" an_everyday_pull_request_runs_one_macos_cell
# CC2 fresh-machine runs on macOS for everybody
ci "      RUN_CELL: \${{ !(matrix.os == 'macos-latest'" "      RUN_CELL: \${{ !(matrix.os == 'macos-never'" an_everyday_pull_request_runs_one_macos_cell
# CC3 a push to main stops the one before it
ci "  cancel-in-progress: \${{ github.event_name == 'pull_request' }}" "  cancel-in-progress: true" a_new_push_stops_only_the_run_of_its_own_pull_request
# CC4 no push is ever old
ci '          if [ "$head" = "$GITHUB_SHA" ]; then' '          if true; then' only_an_older_push_to_main_is_stale
# CC5 an old head takes the newest one's place in the queue
ci "needs.tip.outputs.stale != 'true' && format('{0}-smoke-{1}" "format('{0}-smoke-{1}" macos_cells_of_main_wait_one_behind_the_other
# CC6 an edited text starts a run
ci 'labeled, ready_for_review]' 'labeled, ready_for_review, edited]' what_starts_ci_and_what_the_cells_need
# IC1 the marks that turn the direction are let through
iv "'\\u{202a}'..='\\u{202e}'" "'\\u{202a}'..='\\u{202d}'" every_edge_of_each_range
# IC2 a file that is no clean UTF-8 is left out
iv 'scan(&String::from_utf8_lossy(&raw))' 'scan(std::str::from_utf8(&raw).unwrap_or_default())' a_hidden_one_is_named_by_file_and_line
# IC3 nothing looked at is clean
iv '    if files.is_empty() {' '    if files.is_empty() && false {' nothing_looked_at_is_not_clean
# IC4 hits are counted and the exit says ok
iv 'u8::from(hits > 0)' 'u8::from(hits > 9)' a_hidden_one_is_named_by_file_and_line
