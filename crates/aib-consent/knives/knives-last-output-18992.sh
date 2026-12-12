#!/usr/bin/env bash
# aib-knives: os=unix
# The end of a job waits for what it wrote last (supervise.rs LAST_OUTPUT). Run from the repo root.
set -euo pipefail
umask 022
S=crates/aib-consent/src/supervise.rs
# LO1 the end is told without waiting for the reader
python3 -I scripts/knife.py $S '    let output_cut = !seen.read_out(LAST_OUTPUT);' '    let output_cut = !seen.read_out(LAST_OUTPUT * 0); // knife' \
  --expect-fail the_last_output_is_there_when_the_end_is_told \
  -- cargo test -p aib-consent --locked --test supervise the_last_output_is_there_when_the_end_is_told
# LO2 the reader says it is at the end before it is
python3 -I scripts/knife.py $S '        while !self.eof.load(Ordering::Acquire) {' '        while !self.eof.load(Ordering::Acquire) && limit.is_zero() { // knife' \
  --expect-fail the_end_waits_for_the_last_output_and_not_for_ever \
  -- cargo test -p aib-consent --locked --lib the_end_waits_for_the_last_output_and_not_for_ever
# LO3 somebody who keeps the output open is said to have closed it
python3 -I scripts/knife.py $S '                return false;' '                return from.elapsed() >= limit; // knife' \
  --expect-fail the_end_waits_for_the_last_output_and_not_for_ever \
  -- cargo test -p aib-consent --locked --lib the_end_waits_for_the_last_output_and_not_for_ever
# LO4 an output still open is not said; LO5, LO6 the done record does not take it, or a log that could not be written
python3 -I scripts/knife.py $S '        "output_cut": output_cut,' '        "output_cut": output_cut && false, // knife' \
  --expect-fail an_output_kept_open_is_said_in_the_record \
  -- cargo test -p aib-consent --locked --test supervise an_output_kept_open_is_said_in_the_record
R=crates/aibd/src/consent_run.rs
python3 -I scripts/knife.py $R '    "output_cut",' '    "output_cut_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
python3 -I scripts/knife.py $R '    "log_failed",' '    "log_failed_never", // knife' \
  --expect-fail a_log_that_is_not_whole_is_said_in_the_done_record \
  -- cargo test -p aibd --locked --lib a_log_that_is_not_whole_is_said_in_the_done_record
# LO7 the group is told to end with the line still open
python3 -I scripts/knife.py $S '        if let Some((ctl, _)) = &cap_line {' '        if let Some((ctl, _)) = cap_line.as_ref().filter(|_| false) { // knife' \
  --expect-fail the_line_is_shut_before_the_group_is_told_to_end \
  -- cargo test -p aib-consent --locked --test cap the_line_is_shut_before_the_group_is_told_to_end
