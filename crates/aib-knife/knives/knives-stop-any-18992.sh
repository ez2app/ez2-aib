#!/usr/bin/env bash
# aib-knives: os=any
# What knives-stop-18992.sh shows on Unix only, on every system (afb95, aeb5c 12-13 on the Windows run).
# Run from the repo root.
set -eu
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-knife --locked --test stop; }
kr() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib runner::; }
kg() { python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs "$1" "$2" \
         --expect-fail output_held_open_by_another_ends_at_the_limit_or_a_stop \
         -- cargo test -p aib-sys --locked --lib run_group::; }
ka() { python3 -I scripts/knife.py crates/aib-knife/src/anchor.rs "$1" "$2" \
         --expect-fail line_ends_that_differ_are_said_and_nothing_else_is \
         -- cargo test -p aib-knife --locked --lib anchor::; }
# SA1 (ST6) --restore looks and puts nothing back
kt crates/aib-knife/src/bin/aib-knife.rs '    match restore(repo) {' \
  '    match Some(repo).filter(|_| false).map_or(Ok(Vec::new()), restore) {' \
  a_hard_kill_is_put_back_by_restore_alone
# SA2 (ST9) output held open: the time limit does not count; SA3 (ST10) a stop is not heard
kg '        if Instant::now() >= end {' '        if Instant::now() >= end && run.timed_out {'
kg '        let stopped = asked();' '        let stopped = asked() && run.timed_out;'
# SA4 (ST11) a knife the command took out again is judged all the same, in place; SA5 (ST12) in a root of its own
kr '            Place::Here(_, j) => (!j.put_back()?.is_empty(), true),' \
  '            Place::Here(_, j) => (!j.put_back()?.is_empty() || true, true),' \
  a_knife_the_command_put_back_is_no_bite
kr '                let held = fs::read(&target_path).is_ok_and(|b| b == mutated.as_bytes());' \
  '                let held = fs::read(&target_path).is_ok_and(|b| b == mutated.as_bytes()) || true;' \
  a_knife_the_command_put_back_is_no_bite
# SA6 line ends that differ are not said; SA7 said for any anchor of more lines that is not there
ka "    if lf.contains('\n') && !text.contains(old) && there() {" \
   "    if lf.contains('\n') && !text.contains(old) && there() && text.is_empty() {"
ka "    if lf.contains('\n') && !text.contains(old) && there() {" \
   "    if lf.contains('\n') && !text.contains(old) && (there() || true) {"
