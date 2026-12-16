#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knife run --secs-tsv (PV22 甲段 A8, 001c4 12-17): only a script that ran green this time with
# nothing from the resume ledger writes its seconds into knife-secs.tsv; only its number changes, a
# new script goes in path order, a table that cannot be read is not written. Each knife breaks one
# rule and must turn its own test red. Unix only: the end-to-end test runs sh. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
se() { python3 -I scripts/knife.py crates/aib-knife/src/secs.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "secs::tests::$3"; }
e2e() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail only_a_green_run_of_its_own_writes_its_seconds \
         -- cargo test -p aib-knife --locked --test secs only_a_green_run_of_its_own_writes_its_seconds; }
# KSEC0 control: a comment changes, every secs test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name KSEC0 \
  --mark crates/aib-knife/src/secs.rs "/// One script's seconds as the table holds them: whole seconds, at least 1." \
  --run 'test secs::tests::=3' \
  -- cargo test -p aib-knife --locked --lib secs::tests
# KSEC1 a new line moves the lines after it, but their places are not moved: the next new one lands wrong
se '                    if *v >= pos {' '                    if *v > pos { // knife' \
  a_measured_script_changes_only_its_number_and_a_new_one_goes_in_path_order
# KSEC2 a number that is not one is read as seconds
se '        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || p.is_empty() {' \
   '        if n.is_empty() || p.is_empty() { // knife' \
  a_table_that_cannot_be_read_is_not_written
# KSEC3 a path twice in the table is not seen
se '        if at.insert(p.to_owned(), i).is_some() {' \
   '        if at.insert(p.to_owned(), i).is_some() && i == 0 { // knife' \
  a_table_that_cannot_be_read_is_not_written
# KSEC4 seconds are cut down, not up (1.2 s is written as 1)
se '        secs.ceil() as u64' '        secs.floor() as u64 // knife' \
  seconds_are_whole_and_at_least_one
# KSEC5 (runner) a run whose bites came from the ledger writes its seconds
e2e '        .filter(|r| r.verdict == FileVerdict::AllBit && r.summary.reused == 0)' \
    '        .filter(|r| r.verdict == FileVerdict::AllBit && r.summary.reused < 99) // knife'
# KSEC6 (runner) a red script writes its seconds
e2e '        .filter(|r| r.verdict == FileVerdict::AllBit && r.summary.reused == 0)' \
    '        .filter(|r| (r.verdict == FileVerdict::AllBit || r.secs >= 0.0) && r.summary.reused == 0) // knife'
# KSEC7 (bin, 9ad07 12-17) the table's lines are printed under the RUN line: RUN is no longer last
python3 -I scripts/knife.py crates/aib-knife/src/bin/aib-knife.rs '            said.extend(run_lines);' \
  '            run_lines.into_iter().rev().for_each(|l| said.insert(0, l)); // knife' \
  --expect-fail only_a_green_run_of_its_own_writes_its_seconds \
  -- cargo test -p aib-knife --locked --test secs only_a_green_run_of_its_own_writes_its_seconds
# KSEC8 (runner, 9ad07 12-17) the REUSED note goes above the RUN line, out of the last line
e2e '        out.push(reused_note(reused));' '        out.insert(0, reused_note(reused)); // knife'
