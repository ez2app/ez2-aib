#!/usr/bin/env bash
# aib-knives: os=any
# RNS1–RNS20 (18992 12-19; NOTE-relay-not-started-event r4, there NS1–NS20; NS5 and NS7 are not
# made): a seat the book moved to its next account and that did not start there is said to the
# page as account.relay_not_started (seat, why, auto, to_label, path) by the relay that was
# refused, once, with the new account's label; the pass says no account.relay_failed for it;
# the four classes of why are read from every kind of refusal by name. What is held is where
# the call stands and what the event carries: nothing runs the three relays end to end.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test name written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_moved_and_not_started_is_said_once_by_the_relay_that_was_refused \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_moved_and_not_started_is_said_once_by_the_relay_that_was_refused; }
# RNS1 the rejoin refused and nothing said (reason: not_started_not_said_rejoin)
k '            say_not_started(st, seat_id, &e, by_book, &to_label, how).await;' '            say_not_started(st, &seat_id[..0], &e, by_book, &to_label, how).await;'
# RNS2 the account-disabled relay refused and nothing said (reason: not_started_not_said_disabled)
k $'    let _by_book = book_move_done(seat_id);\n    let session = match crate::revive::rejoin_held(st, seat_id).await {\n        Ok(s) => s,\n        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),\n        Err(e) => {\n            say_not_started(st, seat_id, &e, false, &to_label, how).await;' $'    let _by_book = book_move_done(seat_id);\n    let session = match crate::revive::rejoin_held(st, seat_id).await {\n        Ok(s) => s,\n        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),\n        Err(e) => {\n            say_not_started(st, &seat_id[..0], &e, false, &to_label, how).await;'
# RNS3 the handoff relay refused and nothing said (reason: not_started_not_said_handoff)
k '            say_not_started(st, seat_id, &e, book_moved(seat_id), &to_label, how).await;' '            say_not_started(st, &seat_id[..0], &e, book_moved(seat_id), &to_label, how).await;'
# RNS4 a rejoin that went well said as not started too (reason: not_started_said_twice_rejoin)
k '    let typed = first_line_typed(st, seat_id, &session, &told).await;' '    say_not_started(st, seat_id, &crate::revive::NotRestarted::Unread, false, &to_label, how).await; let typed = first_line_typed(st, seat_id, &session, &told).await;'
# RNS18 the same on the account-disabled relay (reason: not_started_said_twice_disabled)
k '    let typed = first_line_typed(st, seat_id, &session, DISABLE_LINE).await;' '    say_not_started(st, seat_id, &crate::revive::NotRestarted::Unread, false, &to_label, how).await; let typed = first_line_typed(st, seat_id, &session, DISABLE_LINE).await;'
# RNS19 the same on the handoff relay (reason: not_started_said_twice_handoff)
k '    let typed = first_line_typed(st, seat_id, &session, &line).await;' '    say_not_started(st, seat_id, &crate::revive::NotRestarted::Unread, false, &to_label, how).await; let typed = first_line_typed(st, seat_id, &session, &line).await;'
# RNS6 an account with no name given something else as its label (reason: not_started_empty_label)
k '    json!({"seat": seat, "why": why.word(), "auto": auto, "to_label": to_label,' '    json!({"seat": seat, "why": why.word(), "auto": auto, "to_label": if to_label.is_empty() { seat } else { to_label },'
# RNS8 automatic said the wrong way round (reason: not_started_auto)
k '    json!({"seat": seat, "why": why.word(), "auto": auto, "to_label": to_label,' '    json!({"seat": seat, "why": why.word(), "auto": !auto, "to_label": to_label,'
# RNS9 the rejoin says the account it left (reason: not_started_old_label_rejoin)
k '            say_not_started(st, seat_id, &e, by_book, &to_label, how).await;' '            say_not_started(st, seat_id, &e, by_book, &from_label, how).await;'
# RNS10 the account-disabled relay says the account it left (reason: not_started_old_label_disabled)
k $'    let _by_book = book_move_done(seat_id);\n    let session = match crate::revive::rejoin_held(st, seat_id).await {\n        Ok(s) => s,\n        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),\n        Err(e) => {\n            say_not_started(st, seat_id, &e, false, &to_label, how).await;' $'    let _by_book = book_move_done(seat_id);\n    let session = match crate::revive::rejoin_held(st, seat_id).await {\n        Ok(s) => s,\n        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),\n        Err(e) => {\n            say_not_started(st, seat_id, &e, false, &from_label, how).await;'
# RNS11 the handoff relay says the account it left (reason: not_started_old_label_handoff)
k '            say_not_started(st, seat_id, &e, book_moved(seat_id), &to_label, how).await;' '            say_not_started(st, seat_id, &e, book_moved(seat_id), &from_label, how).await;'
# RNS12 the log still says the seat waits (reason: not_started_log_word waits_for_owner)
k '                "moved to the next account, not started: its owner starts it"' '                "account relay: the seat waits"'
# RNS13 the pass says account.relay_failed for it as well: two events for one failure (reason: pass_said_failed_too)
k '    why != "restart_refused"' '    why != "restart_refused" || !why.is_empty()'
# RNS14 a host seat told to press restart (reason: not_started_why_host_waits)
k '        N::Skip(S::HostWaits) => NotStartedWhy::WaitsForOwner,' '        N::Skip(S::HostWaits) => NotStartedWhy::StartFailed,'
# RNS15 a seat whose mode is not known told to press restart (reason: not_started_why_mode_unknown)
k '        N::Skip(S::ModeUnknownWaits) => NotStartedWhy::WaitsForOwner,' '        N::Skip(S::ModeUnknownWaits) => NotStartedWhy::StartFailed,'
# RNS16 a seat that runs already told to press restart (reason: not_started_why_running)
k '        N::Running => NotStartedWhy::RunsAlready,' '        N::Running => NotStartedWhy::StartFailed,'
# RNS17 a failed start said as anything else (reason: not_started_why_start)
k '        N::Skip(S::Start) => NotStartedWhy::StartFailed,' '        N::Skip(S::Start) => NotStartedWhy::Other,'
# RNS20 the rejoin said as the handoff relay (reason: not_started_path rejoin)
k '        RelayHow::Rejoined => "rejoin",' '        RelayHow::Rejoined => "handoff",'
echo "knives-relay-not-started: 全咬"
