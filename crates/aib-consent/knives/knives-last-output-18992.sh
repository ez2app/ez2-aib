#!/usr/bin/env bash
# aib-knives: os=unix
# The end of a job waits for what it wrote last (supervise.rs LAST_OUTPUT). Run from the repo root.
set -euo pipefail
umask 022
# LO1 the end is told without waiting for the reader
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '    let output_cut = !seen.read_out(LAST_OUTPUT);' '    let output_cut = !seen.read_out(LAST_OUTPUT * 0); // knife' \
  --expect-fail the_last_output_is_there_when_the_end_is_told \
  -- cargo test -p aib-consent --locked --test supervise the_last_output_is_there_when_the_end_is_told
# LO2 the reader says it is at the end before it is
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '        while !self.eof.load(Ordering::Acquire) {' '        while !self.eof.load(Ordering::Acquire) && limit.is_zero() { // knife' \
  --expect-fail the_end_waits_for_the_last_output_and_not_for_ever \
  -- cargo test -p aib-consent --locked --lib the_end_waits_for_the_last_output_and_not_for_ever
# LO3 somebody who keeps the output open is said to have closed it
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '                return false;' '                return from.elapsed() >= limit; // knife' \
  --expect-fail the_end_waits_for_the_last_output_and_not_for_ever \
  -- cargo test -p aib-consent --locked --lib the_end_waits_for_the_last_output_and_not_for_ever
# LO4 an output still open is not said; LO5, LO6 the done record does not take it, or a log that could not be written
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '        "output_cut": output_cut,' '        "output_cut": output_cut && false, // knife' \
  --expect-fail an_output_kept_open_is_said_in_the_record \
  -- cargo test -p aib-consent --locked --test supervise an_output_kept_open_is_said_in_the_record
python3 -I scripts/knife.py crates/aibd/src/consent_run.rs '    "output_cut",' '    "output_cut_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
python3 -I scripts/knife.py crates/aibd/src/consent_run.rs '    "log_failed",' '    "log_failed_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
# LO7 the group is told to end with the line still open
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '        shut();' '        // knife: not shut yet' \
  --expect-fail the_line_is_shut_before_the_group_is_told_to_end \
  -- cargo test -p aib-consent --locked --test cap the_line_is_shut_before_the_group_is_told_to_end
