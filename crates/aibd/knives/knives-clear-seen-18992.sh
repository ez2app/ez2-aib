#!/usr/bin/env bash
# aib-knives: os=any
# RZ1–RZ16 (r46 18992, DESIGN-conversation-reset-18992-1218 r3, afb95 REVIEW-r46-gems-slash-reset
# Appendices 2–3, 9ad07 12-18 show only): a /clear the person typed through aibd is noted before
# it is written; claude's whole conversation_reset line after it gets aibd's note once, any other
# reset none; the clear names are the fixed ones the seat also names; a seat's line naming itself
# aibd's never reaches a segment or the store. No id is read and nothing is swapped. Each rule,
# broken, turns its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
C=crates/aibd/src/clear_seen.rs
O=crates/aibd/src/session_output.rs
I=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
nm_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::the_clear_names_are_the_fixed_ones_the_seat_also_names \
  -- cargo test -p aibd --locked --lib clear_seen::tests::the_clear_names_are_the_fixed_ones_the_seat_also_names; }
rs_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::a_reset_is_said_only_after_aibds_own_clear \
  -- cargo test -p aibd --locked --lib clear_seen::tests::a_reset_is_said_only_after_aibds_own_clear; }
fg_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::a_seats_line_naming_itself_aibds_is_told \
  -- cargo test -p aibd --locked --lib clear_seen::tests::a_seats_line_naming_itself_aibds_is_told; }
in_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::the_persons_own_clear_is_noted_before_it_is_written \
  -- cargo test -p aibd --locked --lib clear_seen::tests::the_persons_own_clear_is_noted_before_it_is_written; }
ou_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail session_output::tests::a_seats_aibd_line_is_never_kept_and_aibds_note_follows_its_own_clear_only \
  -- cargo test -p aibd --locked --lib session_output::tests::a_seats_aibd_line_is_never_kept_and_aibds_note_follows_its_own_clear_only; }
# RZ1 (afb95 R3) the seat's answer adds a clear name (reason: names_wrong)
nm_ "$C" '        .filter(|n| *n == CLEAR_NAMES[0] || aliases.contains(n))' '        .filter(|n| *n == CLEAR_NAMES[0] || aliases.contains(n) || !n.is_empty())'
# RZ2 no answer takes every fixed name (reason: names_wrong)
nm_ "$C" '        return vec![CLEAR_NAMES[0]];' '        return CLEAR_NAMES.to_vec();'
# RZ3 a longer name is taken for clear (reason: other_text_seen)
nm_ "$C" '    names.iter().any(|n| n.eq_ignore_ascii_case(name))' '    names.iter().any(|n| name.to_ascii_lowercase().starts_with(n))'
# RZ4 a cut reset line is read (reason: cut_reset_read)
rs_ "$C" '    if cut || line.first() != Some(&b'"'"'{'"'"') {' '    if (cut && line.is_empty()) || line.first() != Some(&b'"'"'{'"'"') {'
# RZ5 a reset of another trigger is read (reason: other_trigger_read)
rs_ "$C" '    v["type"] == "conversation_reset" && v["trigger"] == "clear"' '    v["type"] == "conversation_reset" && (v["trigger"] == "clear" || v["trigger"].is_string())'
# RZ6 the clear is not used up (reason: said_twice)
rs_ "$C" $'        .remove(seat);\n    at.is_some_and(' $'        .get(seat)\n        .copied();\n    at.is_some_and('
# RZ7 a clear past its time is said (reason: stale_clear_said)
rs_ "$C" '    at.is_some_and(|at| now.saturating_duration_since(at) <= CLEAR_SEEN)' '    at.is_some_and(|at| now.saturating_duration_since(at) <= CLEAR_SEEN * 2)'
# RZ8 a reset aibd did not cause is said (reason: not_typed_said)
rs_ "$C" '    at.is_some_and(|at| now.saturating_duration_since(at) <= CLEAR_SEEN)' '    at.map_or(true, |at| now.saturating_duration_since(at) <= CLEAR_SEEN)'
# RZ9 a clear that did not go in is kept (reason: failed_clear_said)
rs_ "$C" $'        .remove(seat);\n}\n\n/// Whether a stdout line' $'        .remove(&format!("{seat}-x"));\n}\n\n/// Whether a stdout line'
# RZ10 (afb95 R4 / R5) a whole line naming itself aibd's is kept (reason: forged_kept)
fg_ "$C" '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS));' '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS) && k.is_empty());'
# RZ11 a cut line naming itself aibd's is kept (reason: forged_kept)
fg_ "$C" '    head.starts_with(&format!("{{\"type\":\"{OURS}"))' '    head.starts_with(&format!("{{\"type\":\"{OURS}")) && head.is_empty()'
# RZ12 a line saying aibd_ anywhere is dropped (reason: own_line_dropped)
fg_ "$C" '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS));' '        return v.to_string().contains(OURS);'
# RZ13 (afb95 Appendix 3: never stored) the output keeps a seat's aibd line (reason: forged_stored)
ou_ "$O" '        if crate::clear_seen::forged(without_eol(raw)) {' '        if crate::clear_seen::forged(without_eol(raw)) && raw.is_empty() {'
# RZ14 the note follows any reset (reason: note_not_caused)
ou_ "$O" '            if seen {' '            if seen || !raw.is_empty() {'
# RZ15 the person's clear is not noted (reason: clear_not_noted_first; a source-string check)
in_ "$I" '        crate::clear_seen::typed(seat_id, std::time::Instant::now());' '        crate::clear_seen::typed(&format!("{seat_id}-x"), std::time::Instant::now());'
# RZ16 a user folder page's clear is noted (reason: user_page_clear_noted; a source-string check)
in_ "$I" '    let clear = !user_page && {' '    let clear = (!user_page || text.is_empty()) && {'
