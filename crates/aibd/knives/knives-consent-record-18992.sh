#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run is macOS only (the approval agent is a LaunchAgent)
# The done record says when the log may not be whole. Run from the repo root.
set -euo pipefail
umask 022
# LO5 an output still open is not taken into the record; LO6 nor a log that could not be written
python3 -I scripts/knife.py crates/aibd/src/consent_run.rs '    "output_cut",' '    "output_cut_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
python3 -I scripts/knife.py crates/aibd/src/consent_run.rs '    "log_failed",' '    "log_failed_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
