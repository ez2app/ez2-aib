#!/usr/bin/env bash
# aib-knives: os=unix
# Every line goes to the segments, what the seat says is kept as events too, a picture is left out (5b560 12-10; 001c4 12-11 no cap).
# Run from the repo root: bash crates/aibd/knives/knives-output-cap.sh
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
oc() { python3 -I scripts/knife.py crates/aibd/src/session_output.rs "$1" "$2" --expect-fail "session_output::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_output::tests::$3"; }
# OC1 every line is kept as an event again (the events fill as before the segments)
oc '        if st.silent || !(stream == "stdout" && says(b, cut)) {' \
   '        if st.silent || (!(stream == "stdout" && says(b, cut)) && false) { // knife' \
   every_line_is_kept_and_the_events_keep_what_the_seat_says
# OC2 a line does not reach the segments as a line
oc '                LINE,' \
   '                "session.output_not_a_line", // knife' \
   every_line_is_kept_and_the_events_keep_what_the_seat_says
# OC3 stderr reads as what the seat says
oc '        if st.silent || !(stream == "stdout" && says(b, cut)) {' \
   '        if st.silent || !((stream == "stdout" || true) && says(b, cut)) { // knife' \
   every_line_is_kept_and_the_events_keep_what_the_seat_says
# OC4 the segment is not closed when both streams have ended
oc '        if st.closed >= 2 {' \
   '        if st.closed >= 2 && false { // knife' \
   thirty_four_mb_and_the_answer_after_it_read_back
# OC4b a stream's end is not in the segments (ctl watch never ends)
oc '            w.append("session.output_closed", p.clone());' \
   '            let _ = (&w, p.clone()); // knife' \
   thirty_four_mb_and_the_answer_after_it_read_back
# OC5 what the seat says has no bound
oc '        if st.talk.saturating_add(n) > MAX_TALK {' \
   '        if st.talk.saturating_add(n) > MAX_TALK && false { // knife' \
   what_the_seat_says_stops_at_its_own_bound
# OC6 what the seat says is not counted
oc '        st.talk += n;' \
   '        st.talk += n & 0; // knife' \
   what_the_seat_says_stops_at_its_own_bound
# OC7 the end of a turn is not what the seat says
oc '        Some("result") => true,' \
   '        Some("result") => false, // knife' \
   every_line_is_kept_and_the_events_keep_what_the_seat_says
# OC8 a cut answer is dropped
oc '            || (line.starts_with(b"{\"type\":\"assistant\"")' \
   '            || (false && line.starts_with(b"{\"type\":\"assistant\"") // knife' \
   a_cut_line_is_told_by_its_start
# OC9 a long value is kept
oc '            if n > MAX_BASE64 {' \
   '            if n > MAX_BASE64 && false { // knife' \
   a_picture_in_a_tool_result_is_left_out
# OC10 the second copy of the picture is kept
oc '            && (out.ends_with(b"\"data\":\"") || out.ends_with(b"\"base64\":\""))' \
   '            && (out.ends_with(b"\"data\":\"") || (false && out.ends_with(b"\"base64\":\""))) // knife' \
   a_picture_in_a_tool_result_is_left_out
# OC11 an assistant's line loses its value too
oc '            && !out.starts_with(b"{\"type\":\"assistant\"")' \
   '            && (true || !out.starts_with(b"{\"type\":\"assistant\"")) // knife' \
   only_a_long_base64_value_is_left_out
# OC12 a value makes the line longer than its cap
oc '        out.truncate(cap);' \
   '        out.truncate(cap.max(usize::MAX)); // knife' \
   only_a_long_base64_value_is_left_out
# OC13 a long value ends at the first byte that is not base64: the rest of a key after it is stored (afb95 L1)
oc '            let long = n > MAX_BASE64;' \
   '            let long = n > MAX_BASE64 && false; // knife' \
   only_a_long_base64_value_is_left_out
# OC14 an escaped quote ends the value
oc "                b != b'\\n' && (b != b'\"' || self.escaped)" \
   "                b != b'\\n' && (b != b'\"' || (self.escaped && false)) // knife" \
   only_a_long_base64_value_is_left_out
