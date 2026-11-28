#!/usr/bin/env bash
# aib-knives: os=unix   # the whole-scan test makes a cargo build folder as the developer class's tests do
# CP1–CP5 (6770f 11-28; Andy 19:3x 「掃描時太久了，應該要有個真實的進度條」; IFACE-diskclean-progress-6770f-1128 r0,
# ebab8 19:41): clean_scan says each step when it is done (every rule, every big place there or not, the red level),
# the build caches' search counts its folders, one scan runs at a time and its claim ends however the scan ends.
# Each, broken, turns its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# CP1 a step done is not counted
python3 -I scripts/knife.py crates/aibd/src/disk_clean_progress.rs \
  '        g.steps_done += 1;' \
  '        g.steps_done += u64::from(g.steps_done == u64::MAX); // knife' \
  --expect-fail disk_clean_progress::tests::a_scan_says_each_step_and_only_one_runs \
  -- cargo test -p aibd --locked --lib disk_clean_progress::tests::a_scan_says_each_step_and_only_one_runs
# CP2 two scans at once
python3 -I scripts/knife.py crates/aibd/src/disk_clean_progress.rs \
  '        if g.scanning {' \
  '        if g.scanning && g.scan_no == u64::MAX { // knife' \
  --expect-fail disk_clean_progress::tests::a_scan_says_each_step_and_only_one_runs \
  -- cargo test -p aibd --locked --lib disk_clean_progress::tests::a_scan_says_each_step_and_only_one_runs
# CP3 a claim dropped (or a scan that panicked) leaves the scan running
python3 -I scripts/knife.py crates/aibd/src/disk_clean_progress.rs \
  '        self.0.end();' \
  '        let _ = self.0; // knife' \
  --expect-fail disk_clean_progress::tests::a_claimed_scan_ends_however_it_ends \
  -- cargo test -p aibd --locked --lib disk_clean_progress::tests::a_claimed_scan_ends_however_it_ends
# CP4 a big place that is not there is not a step done (the bar never reaches its end)
python3 -I scripts/knife.py crates/aibd/src/disk_clean_dev.rs \
  '        out.extend(big_one(&b, until));' \
  '        let Some(v) = big_one(&b, until) else { continue }; out.push(v); // knife' \
  --expect-fail disk_clean_dev::tests::a_whole_scan_says_every_step_it_makes \
  -- cargo test -p aibd --locked --lib disk_clean_dev::tests::a_whole_scan_says_every_step_it_makes
# CP5 the build caches' folders are not counted
python3 -I scripts/knife.py crates/aibd/src/disk_clean_dev.rs \
  '        crate::disk_clean_progress::with(|p| p.dir_seen());' \
  '        crate::disk_clean_progress::with(|p| { let _ = p; }); // knife' \
  --expect-fail disk_clean_dev::tests::a_whole_scan_says_every_step_it_makes \
  -- cargo test -p aibd --locked --lib disk_clean_dev::tests::a_whole_scan_says_every_step_it_makes
