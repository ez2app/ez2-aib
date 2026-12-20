#!/usr/bin/env bash
# aib-knives: os=any
# RWT1–RWT16 (DESIGN-relay-wait-and-carry-18992-1219 r3 §2.1–§2.3; afb95 0M 2L, aeb5c 0M 4L): a
# relay held by the seat's own work is one wait, kept and said; what was not read is said so; a
# seat left on the list by a restart of aibd is counted down and goes. Each rule, broken, turns
# its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
ho_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::what_holds_a_seat_is_said_in_three_states \
  -- cargo test -p aibd --locked --lib relay_wait::tests::what_holds_a_seat_is_said_in_three_states; }
on_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_wait_is_one_wait_until_the_account_changes \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_wait_is_one_wait_until_the_account_changes; }
en_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_wait_ends_once_and_not_while_it_is_moved \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_wait_ends_once_and_not_while_it_is_moved; }
wo_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::the_same_work_is_said_the_same_way \
  -- cargo test -p aibd --locked --lib relay_wait::tests::the_same_work_is_said_the_same_way; }
ca_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_carried_seat_is_due_three_minutes_after_the_start \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_carried_seat_is_due_three_minutes_after_the_start; }
re_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_seat_left_waiting_by_a_restart_counts_down_and_goes \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_left_waiting_by_a_restart_counts_down_and_goes; }
pa_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_relay_held_by_the_seats_work_stays_a_wait \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_relay_held_by_the_seats_work_stays_a_wait; }
# RWT1 machines that were not read are taken for none (reason: unread_lease_taken_for_none)
ho_ crates/aibd/src/relay_wait.rs '        Some(_) if lease.is_none() => Some("lease_unknown"),' '        Some(_) if lease.is_none() && kids.is_none() => Some("lease_unknown"),'
# RWT2 receipts that were not read are taken for none (reason: unread_receipts_taken_for_none)
ho_ crates/aibd/src/relay_wait.rs '        Some(_) if receipts.is_none() => Some("receipt_unknown"),' '        Some(_) if receipts.is_none() && kids.is_none() => Some("receipt_unknown"),'
# RWT3 a wait is taken for a failed move (reason: wait_taken_for_failure)
ho_ crates/aibd/src/relay_wait.rs '            | "receipt_unknown"' '            | "receipt_unknown_"'
# RWT4 each failed try starts the wait over (reason: wait_started_over)
on_ crates/aibd/src/relay_wait.rs '    let since = old.map_or(now, |w| w.since);' '    let since = old.map_or(now, |w| w.since.max(now));'
# RWT5 the cap counts from the start of the wait, the receipt's time with it (reason: wait_started_over)
on_ crates/aibd/src/relay_wait.rs 'old.and_then(|w| w.cap_since).unwrap_or(now)' 'old.and_then(|w| w.cap_since.or(Some(w.since))).unwrap_or(now)'
# RWT6 another account is the same wait (reason: other_account_same_wait)
on_ crates/aibd/src/relay_wait.rs '    let old = m.get(seat).filter(|w| w.account == account);' '    let old = m.get(seat).filter(|w| w.account == account || !account.is_empty());'
# RWT7 the same reason is said at every look (reason: same_wait_said_twice)
on_ crates/aibd/src/relay_wait.rs '    let said = old.is_none_or(|w| w.why != why);' '    let said = old.is_none_or(|w| w.why != why || now > w.since);'
# RWT8 a seat being moved is said to have ended its wait (reason: wait_end_wrong)
en_ crates/aibd/src/relay_wait.rs '        .filter(|(_, w)| !w.moving)' '        .filter(|(_, w)| !w.moving || w.since > 0)'
# RWT9 kinds is the number of processes (reason: work_not_bounded)
wo_ crates/aibd/src/relay_wait.rs '            kinds: all.len(),' '            kinds: names.len(),'
# RWT10 the countdown starts while the seats are coming back (reason: carried_too_early)
ca_ crates/aibd/src/relay_wait.rs '        if now.saturating_sub(self.at) < CARRIED_AFTER_S {' '        if now.saturating_sub(self.at) < CARRIED_AFTER_S / 2 {'
# RWT11 a seat that went is carried still (reason: carried_twice)
ca_ crates/aibd/src/relay_wait.rs '        self.seats.remove(seat);' '        let _ = self.seats.contains(seat);'
# RWT12 a seat left on the list is skipped as before (reason: restart_waits_forever)
re_ crates/aibd/src/account_relay.rs '    seen.waiting.retain(|s, _| !carried.contains(s));' '    seen.waiting.retain(|s, _| !carried.contains(s) || !s.is_empty());'
# RWT13 the second look forgets the carried seats (reason: second_look_forgets)
pa_ crates/aibd/src/account_relay.rs 'let still = look(&b, now());' 'let still = seats_to_move(&b, &live, now(), &|x, f| in_use(&b, x, f), &|id| usable(&home, id));'
# RWT14 a wait is dropped as a failed move (reason: busy_wait_dropped)
pa_ crates/aibd/src/account_relay.rs 'if crate::relay_wait::keeps_waiting(why) {' 'if crate::relay_wait::keeps_waiting(why) && why.is_empty() {'
# RWT15 a relay reads what it waits for in two states (reason: relay_reads_two_states)
pa_ crates/aibd/src/account_relay.rs 'let busy = if emergency { look.busy } else { look.wait };' 'let busy = look.wait.and(look.busy);'
# RWT16 receipts that do not read are none (reason: unread_receipts_taken_for_none)
pa_ crates/aibd/src/receipt_run.rs '        on_disk()?' '        Some(load())?'
