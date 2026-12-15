#!/usr/bin/env bash
# aib-knives: os=any
# RJ1–RJ17 (18992 12-15; DESIGN-usage-limit-relay §2A, afb95 2A M1 M2 N1 N2): a seat goes on
# without a handoff only when its last turn after its last text failed on its account's limit
# (aibd's own reading of the program's result line; a turn that went well or another failure
# takes it away); it rejoins once, the same conversation, the page told no handoff was read;
# the transcript is carried to the new account's folder owner-only (never over a file, never
# through a link, only an id aibd gives), else the last turns go as data under a fixed line, in
# a file that goes once the program read it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
S=crates/aibd/src/seats.rs
U=crates/aibd/src/usage.rs
# the test names written out: the knife contract reads only $1..$9
gate() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_goes_on_without_a_handoff_only_after_a_turn_failed_on_its_limit \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_goes_on_without_a_handoff_only_after_a_turn_failed_on_its_limit; }
once() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_seat_stuck_at_its_limit_rejoins_once_and_the_page_is_told \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_stuck_at_its_limit_rejoins_once_and_the_page_is_told; }
carry() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation; }
# RJ1 a limit failure not kept (reason: limit_needs_handoff)
gate '    if failed.is_some_and(is_usage_limit_text) {' '    if failed.is_some_and(is_usage_limit_text) && failed.is_none() {'
# RJ2 any failure kept as a limit (reason: other_failure_taken_as_limit)
gate '    if failed.is_some_and(is_usage_limit_text) {' '    if failed.is_some_and(is_usage_limit_text) || failed.is_some() {'
# RJ3 a turn that went well clears nothing (reason: success_did_not_clear)
gate $'    } else {\n        m.remove(seat_id);\n    }' $'    } else if failed.is_some() {\n        m.remove(seat_id);\n    }'
# RJ4 a seat in a turn rejoined (reason: rejoined_in_a_turn)
gate '    !in_turn && failed_at.is_some_and(' '    (!in_turn || in_turn) && failed_at.is_some_and('
# RJ5 a failure before the last text taken (reason: failure_before_last_text_taken)
gate 'last_input.is_some_and(|t| f >= t))' 'last_input.is_some_and(|t| f >= t || f < t))'
# RJ6 no text written taken (reason: no_text_written_taken)
gate 'last_input.is_some_and(|t| f >= t))' 'last_input.is_none_or(|t| f >= t))'
# RJ7 a seat without a handoff rejoined whatever its last turn (reason: rejoin_without_limit)
once crates/aibd/src/account_relay.rs $'        None if stuck => relay_rejoin(st, home, judged, t).await,\n        None => Err("no_handoff"),' $'        None if stuck || true => relay_rejoin(st, home, judged, t).await,\n        None => Err("no_handoff"),'
# RJ8 the record kept after the relay: a second relay with no turn of its own (reason: record_kept_after_relay) — anchored from its comment: disable_rejoin has the same three lines since 880870c0d
once crates/aibd/src/account_relay.rs $'    // once: a second relay needs a turn of its own that fails on the next account\'s limit\n    limit_failed()\n        .lock()\n        .unwrap_or_else(std::sync::PoisonError::into_inner)\n        .remove(seat_id);' $'    // once: a second relay needs a turn of its own that fails on the next account\'s limit\n    limit_failed()\n        .lock()\n        .unwrap_or_else(std::sync::PoisonError::into_inner)\n        .remove(&format!("{seat_id}-kept"));'
# RJ9 the page told a handoff was read (reason: page_not_told)
once crates/aibd/src/account_relay.rs '"handoff": false, "how": how.word()' '"handoff": true, "how": how.word()'
# RJ10 the context file kept (reason: context_file_kept)
once crates/aibd/src/account_relay.rs '    if let Some(p) = ctx {' '    if let Some(p) = ctx.filter(|_| false) {'
# RJ11 a turn that went well not read (reason: turn_end_not_read)
once crates/aibd/src/usage.rs '                        crate::account_relay::turn_ended(sid, None);' '                        crate::account_relay::turn_ended(sid, Some(""));'
# RJ12 the transcript not carried (reason: transcript_not_carried)
carry '    crate::platform::write_private_file(&dest, &bytes).is_ok()' '    crate::platform::write_private_file(&dest, &bytes).is_ok() && bytes.is_empty()'
# RJ13 the transcript written others may read (reason: transcript_not_owner_only)
carry '    crate::platform::write_private_file(&dest, &bytes).is_ok()' '    std::fs::write(&dest, &bytes).is_ok()'
# RJ14 a newer transcript there written over (reason: written_over)
carry 'if s > d)' 'if s > d || d >= s)'
# RJ15 a link followed (reason: link_carried)
carry '    let Ok(sm) = std::fs::symlink_metadata(&src) else {' '    let Ok(sm) = std::fs::metadata(&src) else {'
# RJ16 an id aibd would not give carried (reason: odd_id_carried)
carry "b.is_ascii_hexdigit() || b == b'-')" "b.is_ascii_hexdigit() || b == b'-' || b.is_ascii_alphabetic())"
# RJ17 the last turns not marked as data (reason: turns_not_marked_data)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '\n{CONTEXT_DATA_LINE}\n{}",' '\n{}\n{CONTEXT_DATA_LINE}",' \
  --expect-fail seats::tests::the_last_turns_carried_are_marked_as_data \
  -- cargo test -p aibd --locked --lib seats::tests::the_last_turns_carried_are_marked_as_data
echo "knives-limit-rejoin: 全咬"
