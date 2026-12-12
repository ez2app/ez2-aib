#!/usr/bin/env bash
# aib-knives: os=unix
# Seat output in segment files, no 32 MB cap (001c4 12-11, DECISION-seat-output-no-cap-5b560-1211,
# PLAN-seat-output-segments-001c4-1211 §5): numbered without a gap across segments, sha checked,
# a never-closed segment cut and its half line dropped, the disk bound, owner-only files that do not
# follow a link, backwards reads, the slot end and the guide reading segments, grew notices bounded.
# Run from the repo root: bash crates/aibd/knives/knives-output-seg-001c4.sh
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
os() { python3 -I scripts/knife.py crates/aibd/src/output_seg.rs "$1" "$2" --expect-fail "output_seg::tests::$3" \
  -- cargo test -p aibd --locked --lib "output_seg::tests::$3"; }
# OS1 a record skips a number
os '        let n = self.n + 1;' \
   '        let n = self.n + 2; // knife' \
   lines_are_numbered_from_one_and_read_back
# OS2 the next segment starts past the line after the last one (a line lost at the cut)
os '                let first = self.n + 1;' \
   '                let first = self.n + 2; // knife' \
   a_full_segment_goes_on_in_the_next_with_no_gap
# OS3 a segment never ends at its size
os '            .is_some_and(|o| o.bytes >= SEG_BYTES || o.opened.elapsed() >= SEG_SECS)' \
   '            .is_some_and(|o| (o.bytes >= SEG_BYTES && false) || o.opened.elapsed() >= SEG_SECS) // knife' \
   a_full_segment_goes_on_in_the_next_with_no_gap
# OS4 the sha is not checked
os '                    Some(x) if x.same => (State::Closed, x.lines, x.bytes),' \
   '                    Some(x) if x.same || true => (State::Closed, x.lines, x.bytes), // knife' \
   a_changed_segment_is_said_and_still_read
# OS5 a segment never closed reads as closed
os '                        State::Cut' \
   '                        State::Closed // knife' \
   an_unclosed_segment_is_cut_and_its_half_line_dropped
# OS6 the half line at the end of a cut segment is read as a line
os "            if *b == b'\\n' {" \
   "            if *b == b'\\n' || i + 1 == pending.len() { // knife" \
   an_unclosed_segment_is_cut_and_its_half_line_dropped
# OS7 a nearly full disk does not stop storing
os '        if !self.paused && free < PAUSE_BELOW {' \
   '        if !self.paused && free < PAUSE_BELOW && false { // knife' \
   a_nearly_full_disk_pauses_and_resumes_storing
# OS8 storing starts again at the stop bound (it flaps)
os '        } else if self.paused && free >= RESUME_AT {' \
   '        } else if self.paused && free >= PAUSE_BELOW { // knife' \
   a_nearly_full_disk_pauses_and_resumes_storing
# OS9 the folder is not owner-only
os '        b.mode(0o700);' \
   '        b.mode(0o755); // knife' \
   files_are_owner_only_and_a_link_is_not_followed
# OS10 a segment file is not owner-only
os '        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);' \
   '        o.mode(0o644).custom_flags(nix::libc::O_NOFOLLOW); // knife' \
   files_are_owner_only_and_a_link_is_not_followed
# OS11 a link where the session folder goes is followed
os '            if m.file_type().is_dir() {' \
   '            if m.file_type().is_dir() || m.file_type().is_symlink() { // knife' \
   files_are_owner_only_and_a_link_is_not_followed
# OS12 an open segment is not read on as it grows (the cached table is kept as it was)
os '    if size > from {' \
   '    if size > from && ix.offsets.is_empty() { // knife' \
   an_open_segment_reads_on_as_it_grows
# OS13 a session id with a path in it names a folder
os "            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')" \
   "            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'/' || b == b'.') // knife" \
   only_a_plain_session_id_names_a_folder
# OS14 grew is told for every line
python3 -I scripts/knife.py crates/aibd/src/events_push.rs \
  '        if now.duration_since(e.1) < GREW_EVERY {' \
  '        if now.duration_since(e.1) < GREW_EVERY && false { // knife' \
  --expect-fail events_push::tests::grew_is_told_at_most_twice_a_second_per_session \
  -- cargo test -p aibd --locked --lib events_push::tests::grew_is_told_at_most_twice_a_second_per_session
# OS15 a usage end in the segments is not read (the card is a plain notice)
python3 -I scripts/knife.py crates/aibd/src/slots.rs \
  '    if let Some(t) = tails.get(&exited.aggregate_id) {' \
  '    if let Some(t) = tails.get(&exited.aggregate_id).filter(|_| false) { // knife' \
  --expect-fail slots::tests::a_session_whose_lines_are_in_segments_ends_for_its_usage \
  -- cargo test -p aibd --locked --lib slots::tests::a_session_whose_lines_are_in_segments_ends_for_its_usage
# OS16 a seat whose lines are in segments has not spoken (the guide's first step never lights)
python3 -I scripts/knife.py crates/aibd/src/guide.rs \
  '            crate::output_seg::SEGMENT,' \
  '            "session.output_segment_not", // knife' \
  --expect-fail guide::tests::a_seat_whose_lines_are_in_segments_has_spoken \
  -- cargo test -p aibd --locked --lib guide::tests::a_seat_whose_lines_are_in_segments_has_spoken
# OS17 before= reads from the first line (the page loads everything at once)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '            (b.saturating_sub(limit).max(1), b.saturating_sub(1))' \
  '            (b.saturating_sub(limit).min(1), b.saturating_sub(1)) // knife' \
  --expect-fail output_lines_are_events_and_read_back_after_a_restart \
  -- cargo test -p aibd --locked --test session_output output_lines_are_events_and_read_back_after_a_restart
# OS18 before= and after= together are taken
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '    if q.after.is_some() && q.before.is_some() {' \
  '    if q.after.is_some() && q.before.is_some() && false { // knife' \
  --expect-fail output_lines_are_events_and_read_back_after_a_restart \
  -- cargo test -p aibd --locked --test session_output output_lines_are_events_and_read_back_after_a_restart
# OS19 a work seat may read every seat's output (aeb5c M2: the folder is not on the deny list)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '    crate::output_seg::DIR,' \
  '    crate::chat_keep::FILE, // knife' \
  --expect-fail seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# OS20 after= near the top wraps round below one (aeb5c M1: release builds do not check overflow)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '            let lo = a.max(0).saturating_add(1);' \
  '            let lo = a.max(0).wrapping_add(1); // knife' \
  --expect-fail sessions::tests::an_output_window_is_never_more_than_its_limit \
  -- cargo test -p aibd --locked --lib sessions::tests::an_output_window_is_never_more_than_its_limit
# OS21 after= gives one more than the limit
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '            (lo, lo.saturating_add(limit - 1))' \
  '            (lo, lo.saturating_add(limit)) // knife' \
  --expect-fail sessions::tests::an_output_window_is_never_more_than_its_limit \
  -- cargo test -p aibd --locked --lib sessions::tests::an_output_window_is_never_more_than_its_limit
# OS22 before= at the bottom wraps round to the top (afb95 REVIEW r2 M2: before=i64::MIN)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '            (b.saturating_sub(limit).max(1), b.saturating_sub(1))' \
  '            (b.saturating_sub(limit).max(1), b.wrapping_sub(1)) // knife' \
  --expect-fail sessions::tests::an_output_window_is_never_more_than_its_limit \
  -- cargo test -p aibd --locked --lib sessions::tests::an_output_window_is_never_more_than_its_limit
# OS23 a segment told while the events are read is not looked for: a quick program's lines are lost
os '    Ok(match told(store, session_id)? {' \
   '    Ok(match told(store, session_id)?.filter(|_| false) { // knife' \
   a_segment_that_comes_while_the_events_are_read_is_read
