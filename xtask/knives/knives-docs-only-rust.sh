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
# DO1 a push to main can be light
do_ '    if event != "pull_request" {' '    if event != "pull_request" && false {' the_rust_one_passes_every_check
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
