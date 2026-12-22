#!/usr/bin/env bash
# aib-knives: os=any
# RJ1–RJ28 (18992 12-15, RJ8 re-anchored and RJ18–RJ25 added 12-18, RJ26–RJ28 12-19; DESIGN-usage-limit-relay §2A, afb95 2A M1 M2 N1 N2): a seat goes on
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
went() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_seat_that_went_on_is_stuck_again_only_after_a_turn_of_its_own \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_that_went_on_is_stuck_again_only_after_a_turn_of_its_own; }
carry() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation; }
# RJ1 a limit failure not kept (reason: limit_needs_handoff)
gate '    if failed.is_some_and(stops_account) {' '    if failed.is_some_and(stops_account) && failed.is_none() {'
# RJ2 any failure kept as a limit (reason: other_failure_taken_as_limit)
gate '    if failed.is_some_and(stops_account) {' '    if failed.is_some_and(stops_account) || failed.is_some() {'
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
# RJ8 the limit record kept after the relay: a second relay with no turn of its own (reason: record_kept_after_relay). One-line anchors since 12-18: the old one found the first of two same lines and a second stood in for it (final round r45, 001c4 NOTE-final-rj8-survived)
once crates/aibd/src/account_relay.rs '    limit_record_gone(judged.seat_id());' '    limit_record_gone(&judged.seat_id()[..0]);'
# RJ18 the book move kept after the relay: the seat still counts as stuck (reason: book_move_kept_after_relay)
once crates/aibd/src/account_relay.rs '    let by_book = book_move_done(seat_id);' '    let by_book = book_move_done(&seat_id[..0]);'
# RJ19 the limit record taken before the next account is picked: none to go to and the record is gone (reason: record_gone_before_pick)
once crates/aibd/src/account_relay.rs '    let how = RelayHow::Rejoined;' '    let how = RelayHow::Rejoined; limit_record_gone(judged.seat_id());'
# RJ20 the limit record not taken (reason: record_kept_after_relay)
went crates/aibd/src/account_relay.rs '    failed.remove(seat_id);' '    failed.remove(&seat_id[..0]);'
# RJ21 every seat's limit record taken (reason: another_seats_record_taken)
went crates/aibd/src/account_relay.rs '    failed.remove(seat_id);' '    failed.retain(|_, _| seat_id.is_empty());'
# RJ22 the book move not taken (reason: book_move_not_said)
went crates/aibd/src/account_relay.rs '    moved.remove(seat_id)' '    moved.remove(&seat_id[..0])'
# RJ23 every seat's book move taken (reason: another_seats_book_move_taken)
went crates/aibd/src/account_relay.rs '    moved.remove(seat_id)' '    { let had = moved.contains(seat_id); moved.retain(|_| seat_id.is_empty()); had }'
# RJ24 the account-disabled relay keeps the limit record (reason: disabled_record_kept_after_relay)
went crates/aibd/src/account_relay.rs $'    limit_record_gone(seat_id);\n    let _by_book' $'    limit_record_gone(&seat_id[..0]);\n    let _by_book'
# RJ25 the account-disabled relay takes the record before its pick (reason: disabled_record_gone_before_pick)
went crates/aibd/src/account_relay.rs '    let how = RelayHow::Disabled;' '    let how = RelayHow::Disabled; limit_record_gone(seat_id);'
# RJ26 the account-disabled relay keeps the book move: the seat still counts as stuck (reason: disabled_book_move_kept_after_relay)
went crates/aibd/src/account_relay.rs '    let _by_book = book_move_done(seat_id);' '    let _by_book = book_move_done(&seat_id[..0]);'
# RJ27 the account-disabled relay ends the book move before its pick: none to go to and the move is gone (reason: disabled_book_move_done_before_pick)
went crates/aibd/src/account_relay.rs '    let how = RelayHow::Disabled;' '    let how = RelayHow::Disabled; let _early = book_move_done(seat_id);'
# RJ28 the rejoin ends the book move before its pick, in a second line (reason: book_move_done_twice_in_rejoin)
once crates/aibd/src/account_relay.rs '    let how = RelayHow::Rejoined;' '    let how = RelayHow::Rejoined; let _early = book_move_done(seat_id);'
# RJ9 the page told a handoff was read (reason: page_not_told)
once crates/aibd/src/account_relay.rs '"handoff": false, "how": how.word()' '"handoff": true, "how": how.word()'
# RJ10 the context file kept (reason: context_file_kept)
once crates/aibd/src/account_relay.rs '    if let Some(p) = ctx {' '    if let Some(p) = ctx.filter(|_| false) {'
# RJ11 a turn that went well not read (reason: turn_end_not_read)
once crates/aibd/src/usage.rs '                        crate::account_relay::turn_ended(sid, None);' '                        crate::account_relay::turn_ended(sid, Some(""));'
# RJ12 the transcript not carried (reason: transcript_not_carried)
carry $'            Ok(()) => Carried::Copied,\n            Err(_) => drop_new(),' $'            Ok(()) => drop_new(),\n            Err(_) => drop_new(),'
# RJ13 the transcript written others may read (reason: transcript_not_owner_only)
carry '        || crate::platform::write_private_file(&new, &bytes).is_err()' '        || std::fs::write(&new, &bytes).is_err()'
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
