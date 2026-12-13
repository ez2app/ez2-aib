#!/usr/bin/env bash
# aib-knives: os=macos
# aib-knives: job=mac-by-hand   # no CI cell runs this job: a receipt from a person's Mac does
# Run from the repo root, in a terminal or a live ssh session (aib-sys's background tier clamps what a
# launchd Background job starts: there the test is red with or without the knife, so run it with
# aib-knife --in-place, which runs the test without the knife first). Run again whenever the foreground_child line of
# drive_wake.rs or aib-sys's background.rs changes; the receipt says which Mac, terminal or ssh, and has the raw output.
set -eu
# BG2 (519d0 11-15 22:13 A) a child aibd starts stays in the darwin background tier (aib-slice 3.3x slower, killed at the limit)
python3 -I scripts/knife.py crates/aibd/src/drive_wake.rs '    aib_sys::background::foreground_child(&mut cmd);' '    let _ = &mut cmd; // knife' \
   --expect-fail a_child_aibd_starts_leaves_the_background_tier \
   -- cargo test -p aibd --locked --lib a_child_aibd_starts_leaves_the_background_tier
