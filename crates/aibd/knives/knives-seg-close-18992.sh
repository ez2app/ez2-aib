#!/usr/bin/env bash
# aib-knives: os=unix
# r42w (9ad07 12-17, test host 4b73f51e9a): both streams' ends close the session's segment and say
# so; the test waits for that close (at most 30 s, then red), never reads before it. Run from the
# repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# SC1 the segment is never closed after both ends: the test's bounded wait turns red
python3 -I scripts/knife.py crates/aibd/src/session_output.rs \
  '        if st.closed >= 2 {' '        if st.closed >= 3 {' \
  --expect-fail output_lines_are_events_and_read_back_after_a_restart \
  -- cargo test -p aibd --locked --test session_output output_lines_are_events_and_read_back_after_a_restart
