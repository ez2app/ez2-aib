#!/usr/bin/env bash
# aib-knives: os=unix
# RZ15, RZ17, RZ18, RZ20 (r46 18992, DESIGN-conversation-reset-18992-1218 r5; afb95
# REVIEW-r46-gems-slash-reset Appendix 6 N2 / N4): a /clear typed with the seat's own fresh
# handoff is aibd's own clear and answers which note it used; a clear that failed after its key
# was claimed gives the key back, so the same handoff typed again clears; a card answered with
# /clear is refused before the card is taken. Each rule, broken, turns its test red.
# os=unix: the clear end to end is unix only, as seat_clear's (Windows not_yet_windows_verified);
# the refusals are in knives-clear-seen-18992.sh (os=any). Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
e2e_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_typed_clear_is_aibds_own_clear_and_only_after_a_handoff \
  -- cargo test -p aibd --locked --test seat_clear_typed a_typed_clear_is_aibds_own_clear_and_only_after_a_handoff; }
rt_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_typed_clear_that_failed_is_tried_again_with_the_same_handoff \
  -- cargo test -p aibd --locked --test seat_clear_typed a_typed_clear_that_failed_is_tried_again_with_the_same_handoff; }
cd_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_page_answers_the_seat_waiting_for_it_and_the_card_leaves \
  -- cargo test -p aibd --locked --test slots a_page_answers_the_seat_waiting_for_it_and_the_card_leaves; }
ws_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_workspace_reads_the_tree_the_host_and_what_aibd_can_do \
  -- cargo test -p aibd --locked --test workspace the_workspace_reads_the_tree_the_host_and_what_aibd_can_do; }
# RZ15 (afb95 N1) the answer gives the note's whole path, not its name (reason: handoff_not_named)
e2e_ crates/aibd/src/seat_clear.rs '    v["handoff"] = json!({"name": file_name(&h.path), "at": h.at});' '    v["handoff"] = json!({"name": h.path, "at": h.at, "file": file_name(&h.path)});'
# RZ17 (N2) a clear that failed keeps its key claimed: typing again is refused (reason: key_kept_after_failure)
rt_ crates/aibd/src/seat_clear.rs '        Err(_) => store.idem_release(&k).map(|_| ()),' '        Err(_) => store.idem_peek(&k.scope, &k.key).map(|_| ()),'
# RZ18 (N4) a card answered with /clear is taken and typed as a clear (reason: clear_as_card_answer)
cd_ crates/aibd/src/slots.rs $'    if let Some(r) = crate::seat_clear::not_a_card_answer(text) {\n        return r;\n    }\n    if !taken().take(&card) {' $'    if let Some(r) = crate::seat_clear::not_a_card_answer(text).filter(|_| false) {\n        return r;\n    }\n    if !taken().take(&card) {'
# RZ20 (b58db r46) the page is not told a typed /clear is aibd's (reason: typed_clear_not_said)
ws_ crates/aibd/src/workspace.rs '            "typed_clear": true,' '            "typed_clear": false,'
