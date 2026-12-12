#!/usr/bin/env bash
# aib-knives: os=unix
# The end of a job waits for what it wrote last (supervise.rs LAST_OUTPUT). Run from the repo root.
set -euo pipefail
umask 022
S=crates/aib-consent/src/supervise.rs
# LO1 the end is told without waiting for the reader
python3 -I scripts/knife.py $S '    seen.read_out(LAST_OUTPUT);' '    seen.read_out(LAST_OUTPUT * 0); // knife' \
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
