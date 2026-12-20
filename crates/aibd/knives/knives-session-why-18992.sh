#!/usr/bin/env bash
# aib-knives: os=unix
# SW1–SW7 (39ac5 12-16, 「接受了又死掉」): a session that ends by itself, failed, after its
# program said on stderr `Error: Session ID <id> is already in use.` reads `why:
# session_in_use`, live, in the seat's stored list and after aibd starts again; another line, the
# line on stdout, or an rc 0 end reads null. Run from the repo root; -eo pipefail like GitHub's
# `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
e2e() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_whose_program_says_its_conversation_is_held_reads_why_session_in_use \
  -- cargo test -p aibd --locked --test seat_session_why a_seat_whose_program_says_its_conversation_is_held_reads_why_session_in_use; }
unit() { python3 -I scripts/knife.py crates/aibd/src/session_output.rs "$1" "$2" \
  --expect-fail "session_output::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_output::tests::$3"; }
# SW1 heard on stdout too (red on live_why_3)
e2e crates/aibd/src/session_output.rs 'if stream == "stderr" && says_session_in_use(' \
  'if (stream == "stderr" || true) && says_session_in_use('
# SW2 kept on an rc 0 end too (red on live_why_4)
e2e crates/aibd/src/sessions.rs 'e.rec.why = heard.filter(|_| by == "root_exit" && failed);' \
  'e.rec.why = heard.filter(|_| by == "root_exit" && (failed || true));'
# SW3 the stored list drops it (red on stored_why)
e2e crates/aibd/src/sessions.rs '.and_then(|(_, w)| known_why(w));' \
  '.and_then(|(_, w)| known_why(w).filter(|_| false));'
# SW4 the end event does not say it, exited or stop_unconfirmed (red on stored_why: the stored
# list reads it there)
e2e crates/aibd/src/sessions.rs '        let why = rec.why;' \
  '        let why = rec.why.filter(|_| false);'
# SW5 an id with a space is heard (red on heard)
unit '.is_some_and(|id| !id.is_empty() && !id.contains(char::is_whitespace))' \
  '.is_some_and(|id| !id.is_empty() || !id.contains(char::is_whitespace))' \
  a_held_conversation_is_heard_only_from_the_whole_line
# SW6 another ending is heard (red on heard: "Error: Session ID abc")
unit '.and_then(|r| r.strip_suffix(" is already in use"))' \
  '.map(|r| r.strip_suffix(" is already in use").unwrap_or(r))' \
  a_held_conversation_is_heard_only_from_the_whole_line
# SW7 a why is not taken at its end (red on taken_twice)
unit '    v.remove(at);' '    let _ = v.get_mut(at);' \
  a_heard_why_is_taken_once_by_its_own_session
