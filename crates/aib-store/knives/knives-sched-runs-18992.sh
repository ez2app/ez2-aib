#!/usr/bin/env bash
# aib-knives: os=unix
# YS1–YS3 (sched_runs.rs; 18992 12-18; DESIGN-seat-schedule-9ad07-1218 r1, afb95 S1): a run key is
# had once; only real runs count toward n; a manual run does not move where the next look starts.
# Each rule, broken, turns its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ys() { python3 -I scripts/knife.py crates/aib-store/src/sched_runs.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "sched_runs::tests::$3"; }
# YS1 (S1) a key had is written again
ys '"INSERT OR IGNORE INTO seat_schedule_runs' '"INSERT OR REPLACE INTO seat_schedule_runs' \
   a_run_key_is_had_once_and_only_real_runs_count
# YS2 manual runs count toward n
ys 'WHERE sched_id = ?1 AND manual = 0 AND state IN' 'WHERE sched_id = ?1 AND manual >= 0 AND state IN' \
   a_run_key_is_had_once_and_only_real_runs_count
# YS3 a manual run moves where the next look starts
ys 'FROM seat_schedule_runs WHERE sched_id = ?1 AND manual = 0",' 'FROM seat_schedule_runs WHERE sched_id = ?1 AND manual >= 0",' \
   a_run_key_is_had_once_and_only_real_runs_count
