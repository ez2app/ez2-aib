#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knife run (PV22 甲段 step 0, 001c4 12-15): every anchor counted before anything runs, a red
# baseline is never a bite, the exit code is 0 only when every script bit. Each knife breaks one of
# those rules and must turn its own test red. Unix only: run_files_* runs `sh -c` for real.
# Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kr() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "runner::tests::$3"; }
# KR0 control: a comment changes, every runner test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name KR0 \
  --mark crates/aib-knife/src/runner.rs '/// The verdict of a script whose knives ran: a red baseline wins (nothing else in it can be' \
  --run 'test runner::tests::=26' \
  -- cargo test -p aib-knife --locked --lib runner::tests
# KR1 a red baseline no longer wins over a knife that did not bite
kr '    if sum.baseline_red > 0 {' '    if sum.baseline_red > 0 && sum.bit > 99 { // knife' \
  a_red_baseline_wins_and_only_all_bites_is_all_bit
# KR2 a script with no knife at all is "all bit"
kr '    } else if total > 0 && sum.bit == total && sum.control_red == 0 {' \
   '    } else if sum.bit == total && sum.control_red == 0 { // knife' \
  a_red_baseline_wins_and_only_all_bites_is_all_bit
# KR3 an anchor found 0 times is not named (only "more than once" is)
kr '                if n != 1 {' '                if n > 1 { // knife' \
  every_anchor_not_there_once_is_named_before_anything_runs
# KR4 a script with a missing anchor runs anyway
kr '            (!p.is_empty()).then_some(FileVerdict::AnchorStop(p))' \
   '            (p.len() > 99).then_some(FileVerdict::AnchorStop(p)) // knife' \
  run_files_judges_each_script_and_never_counts_a_red_baseline_as_a_bite
# KR5 a red baseline is not counted, so the script reads as an ordinary red (or worse, all bit)
kr '                    g.baseline_red += 1;' '                    g.baseline_red += 0; // knife' \
  run_files_judges_each_script_and_never_counts_a_red_baseline_as_a_bite
# KR6 one script that bit is enough for exit 0
kr '    let all_bit = n("ALL-BIT") > 0 && n("ALL-BIT") + n("NOT-HERE") == runs.len();' \
   '    let all_bit = n("ALL-BIT") + n("NOT-HERE") > 0; // knife' \
  run_files_judges_each_script_and_never_counts_a_red_baseline_as_a_bite
# KR7 --precheck-only runs the knives anyway
kr '        ready.clear();' '        ready.truncate(99); // knife' \
  run_files_judges_each_script_and_never_counts_a_red_baseline_as_a_bite
