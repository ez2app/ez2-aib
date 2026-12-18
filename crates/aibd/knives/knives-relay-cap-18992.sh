#!/usr/bin/env bash
# aib-knives: os=any
# RCP1–RCP41 (DESIGN-relay-wait-and-carry-18992-1219 r3 §2.2, §2.4–§2.6; afb95 0M 2L, aeb5c
# 0M 4L; RCP25 on: the two code reviews of r46, afb95 L1 L2 N1, aeb5c L1 L2 L3 L5, afb95 L3): a seat's own background work is waited for up to the cap, counted down on the same card,
# and stopped only when everything read again still says so; what still runs is said. Each rule,
# broken, turns its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
cap_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::background_work_is_waited_for_up_to_the_cap \
  -- cargo test -p aibd --locked --lib relay_wait::tests::background_work_is_waited_for_up_to_the_cap; }
dr_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_countdown_of_the_cap_is_dropped_when_it_no_longer_holds \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_countdown_of_the_cap_is_dropped_when_it_no_longer_holds; }
st_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_forced_stop_is_refused_when_anything_changed \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_forced_stop_is_refused_when_anything_changed; }
fo_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_force_is_used_once_and_runs_out \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_force_is_used_once_and_runs_out; }
sa_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::what_still_runs_after_a_forced_stop_is_said \
  -- cargo test -p aibd --locked --lib relay_wait::tests::what_still_runs_after_a_forced_stop_is_said; }
ma_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::the_cap_counts_down_only_a_seat_that_could_go \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_cap_counts_down_only_a_seat_that_could_go; }
an_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::the_person_answers_the_caps_countdown \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_person_answers_the_caps_countdown; }
la_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_forced_stop_reads_the_turn_last \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_forced_stop_reads_the_turn_last; }
tu_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_turn_of_work_starts_the_cap_over \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_turn_of_work_starts_the_cap_over; }
un_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::an_unused_force_is_counted_down_again \
  -- cargo test -p aibd --locked --lib relay_wait::tests::an_unused_force_is_counted_down_again; }
wo_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_turn_that_only_hit_the_limit_is_no_work \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_turn_that_only_hit_the_limit_is_no_work; }
cr_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail relay_wait::tests::a_carried_seat_is_due_three_minutes_after_the_start \
  -- cargo test -p aibd --locked --lib relay_wait::tests::a_carried_seat_is_due_three_minutes_after_the_start; }
# RCP1 the cap the wrong way round (reason: cap_too_early)
cap_ crates/aibd/src/relay_wait.rs 'now.saturating_sub(c) >= RELAY_WAIT_MAX_S;' 'now.saturating_sub(c) <= RELAY_WAIT_MAX_S;'
# RCP2 the cap ends a wait for a machine or a receipt too (reason: cap_ends_another_wait)
cap_ crates/aibd/src/relay_wait.rs '    !w.moving && w.why == BACKGROUND && w.cap_since.is_some_and(long)' '    !w.moving && long(w.cap_since.unwrap_or(w.since))'
# RCP3 a seat whose relay is under way is counted down (reason: cap_for_a_seat_that_goes)
cap_ crates/aibd/src/relay_wait.rs '    !w.moving && w.why == BACKGROUND && w.cap_since.is_some_and(long)' '    w.why == BACKGROUND && w.cap_since.is_some_and(long)'
# RCP4 it goes with no countdown (reason: cap_not_counted_down)
cap_ crates/aibd/src/relay_wait.rs '        let over = now.saturating_sub(*at) >= countdown_s;' '        let over = now.saturating_sub(*at) >= countdown_s - countdown_s;'
# RCP5 a refused stop brings the card back at every look (reason: card_at_every_look)
cap_ crates/aibd/src/relay_wait.rs '            w.cap_since = Some(now);' '            w.cap_since = w.cap_since.or(Some(now));'
# RCP6 a countdown goes on when the seat may not go any more (reason: countdown_not_dropped)
dr_ crates/aibd/src/relay_wait.rs '    let due = |w: Option<&Wait>, s: &str| w.is_some_and(|w| over_cap(w, now)) && may(s);' '    let due = |w: Option<&Wait>, s: &str| w.is_some_and(|w| over_cap(w, now)) && (may(s) || !s.is_empty());'
# RCP7 a countdown goes on when the reason or the account changed (reason: countdown_not_dropped)
dr_ crates/aibd/src/relay_wait.rs '        let stays = due(waits.get(s), s);' '        let stays = due(waits.get(s), s) || may(s);'
# RCP8 a dropped countdown is not said (reason: countdown_not_dropped)
dr_ crates/aibd/src/relay_wait.rs '            out.dropped.push(s.clone());' '            out.dropped.extend(s.is_empty().then(|| s.clone()));'
# RCP9 stopped against the person (reason: stopped_against_the_person)
st_ crates/aibd/src/relay_wait.rs '    if held {' '    if held && in_turn {'
# RCP10 stopped in a turn (reason: stopped_in_a_turn)
st_ crates/aibd/src/relay_wait.rs '    if in_turn {' '    if in_turn && held {'
# RCP11 stopped though another reason holds it now (reason: stopped_for_another_reason)
st_ crates/aibd/src/relay_wait.rs '        Some(w) if w != f.why || w != BACKGROUND => Err(w),' '        Some(w) if w != f.why && w == BACKGROUND => Err(w),'
# RCP12 a force is not used up (reason: force_used_twice)
fo_ crates/aibd/src/relay_wait.rs '    forces().remove(seat).filter(holds)' '    forces().get(seat).cloned().filter(holds)'
# RCP13 a force never runs out (reason: force_never_runs_out)
fo_ crates/aibd/src/relay_wait.rs '    forces().get(seat).is_some_and(holds)' '    forces().get(seat).is_some_and(|f| holds(f) || f.at > 0)'
# RCP14 what still runs is said to be stopped (reason: running_said_stopped)
sa_ crates/aibd/src/relay_wait.rs '    Some((said(gone), said(still)))' '    Some((said(gone.into_iter().chain(still).collect()), Vec::new()))'
# RCP15 a process number given again is the old program (reason: number_taken_for_program)
sa_ crates/aibd/src/relay_wait.rs '            .is_some_and(|s| *s == p.start || *s == 0 || p.start == 0)' '            .is_some_and(|s| *s == p.start || *s == 0 || p.start < u64::MAX)'
# RCP16 "all that was seen is gone" is said as clean (reason: clean_claimed)
sa_ crates/aibd/src/relay_wait.rs '    if !clean.is_empty() && clean.iter().all(|c| *c) {' '    if !clean.is_empty() && clean.iter().any(|c| *c) {'
# RCP17 any name is told to the seat as it is (reason: name_told_as_is)
sa_ crates/aibd/src/relay_wait.rs '            && (1..=NAME_CHARS).contains(&n.len())' '            || (1..=NAME_CHARS).contains(&n.len())'
# RCP18 a seat the person stopped is counted down again (reason: cap_after_a_stop)
ma_ crates/aibd/src/account_relay.rs '        .filter(|s| !held_on_the_list(b, s))' '        .filter(|s| !held_on_the_list(b, s) || !s.is_empty())'
# RCP19 a seat that is not on the list is counted down (reason: cap_for_the_wrong_seat)
ma_ crates/aibd/src/account_relay.rs '        .filter(|s| b.waiting.contains_key(s) && !can.contains(s))' '        .filter(|s| !can.contains(s))'
# RCP20 an older stop holds a seat that came on the list after it (reason: old_stop_holds)
ma_ crates/aibd/src/account_relay.rs '        (Some(held), Some(listed)) => held >= listed,' '        (Some(held), Some(listed)) => held.max(listed) >= listed,'
# RCP21 the person's "now" is said to be the cap's (reason: now_waited)
an_ crates/aibd/src/account_relay.rs '        let (by, why) = ("person", crate::relay_wait::BACKGROUND);' '        let (by, why) = ("cap", crate::relay_wait::BACKGROUND);'
# RCP22 the turn is read before the rest (reason: turn_not_last)
la_ crates/aibd/src/account_relay.rs '    if let Err(why) = crate::relay_wait::may_stop(&f, look.wait, held, in_turn) {' '    tokio::task::yield_now().await; if let Err(why) = crate::relay_wait::may_stop(&f, look.wait, held, in_turn) {'
# RCP23 a seat the person stopped is relayed at the next pass (reason: relayed_against_the_person)
la_ crates/aibd/src/account_relay.rs '    if held_on_the_list(&book, seat_id) {' '    if t == 0 && held_on_the_list(&book, seat_id) {'
# RCP24 a seat whose handoff ran out while it waited never goes (reason: cap_needs_a_handoff)
la_ crates/aibd/src/account_relay.rs 'let stuck = stuck || (crate::relay_wait::forced(seat_id, t) && !st.sessions.in_turn(seat_id));' 'let stuck = stuck || (handoff.is_some() && crate::relay_wait::forced(seat_id, t));'
# RCP25 work a turn left running is counted from the old work (reason: new_work_stopped_early)
tu_ crates/aibd/src/relay_wait.rs '    if !worked || w.cap_since.is_none() {' '    if worked || w.cap_since.is_none() {'
# RCP26 a turn that failed on the limit starts the wait over (reason: letters_hold_it_forever)
wo_ crates/aibd/src/account_relay.rs '    last != input && !stuck_at_limit(failed, last, false)' '    last != input && (failed.is_none() || !stuck_at_limit(failed, last, failed.is_some()))'
# RCP27 an old failure hides work done after it (reason: new_work_stopped_early)
wo_ crates/aibd/src/account_relay.rs '    last != input && !stuck_at_limit(failed, last, false)' '    last != input && !stuck_at_limit(failed.and(last), last, false)'
# RCP28 a wait whose cap moved is not said (reason: new_cap_not_said)
tu_ crates/aibd/src/relay_wait.rs '    w.cap_since.replace(now).is_some()' '    w.cap_since.replace(now).is_none()'
# RCP29 a force no relay used is another whole wait (reason: another_whole_wait)
un_ crates/aibd/src/relay_wait.rs '    if f.by == "cap" && w.cap_since == Some(f.at) {' '    if f.by == "cap" && w.cap_since == Some(f.since) {'
# RCP30 an unused force cuts the wait of newer work (reason: new_work_stopped_early)
un_ crates/aibd/src/relay_wait.rs '    if f.by == "cap" && w.cap_since == Some(f.at) {' '    if f.by == "cap" && w.cap_since >= Some(f.at) {'
# RCP31 the person’s "now" cuts the wait it did not start (reason: new_work_stopped_early)
un_ crates/aibd/src/relay_wait.rs '    if f.by == "cap" && w.cap_since == Some(f.at) {' '    if !f.by.is_empty() && w.cap_since == Some(f.at) {'
# RCP32 a force is thrown away while it holds (reason: force_taken_early)
un_ crates/aibd/src/relay_wait.rs '    let over = |f: &Force| now.saturating_sub(f.at) >= FORCE_FOR_S;' '    let over = |f: &Force| now.saturating_sub(f.at) >= FORCE_FOR_S / 2;'
# RCP33 a stopped seat keeps its mark and is moved with no countdown (reason: moved_with_no_countdown)
an_ crates/aibd/src/account_relay.rs '    book_move_done(seat);' '    let _ = book_moved(seat);'
# RCP34 a stopped seat is not counted down again (reason: stopped_seat_not_counted_down)
an_ crates/aibd/src/account_relay.rs '    crate::relay_wait::carried().left(seat);' '    crate::relay_wait::carried().goes(seat);'
# RCP35 the same, in the list itself (reason: stopped_seat_not_counted_down)
cr_ crates/aibd/src/relay_wait.rs '        self.seats.insert(seat.to_owned());' '        let _ = self.seats.contains(seat);'
# RCP36 a refused forced stop is said only for a new reason (reason: refused_stop_not_said)
la_ crates/aibd/src/account_relay.rs '            wait_noted(st, seat_id, look.wait, look.work, true).await;' '            wait_noted(st, seat_id, look.wait, look.work, in_turn).await;'
# RCP37 a turn that came and went before the stop is not seen (reason: new_work_stopped_early)
la_ crates/aibd/src/account_relay.rs '        || worked_since(' '        || f.input.is_none() && worked_since('
# RCP38 a relay that did not come to the stop is not said (reason: did_not_go_not_said)
fo_ crates/aibd/src/relay_wait.rs '    f.is_some_and(|f| !std::mem::replace(&mut f.said, true))' '    f.is_some_and(|f| std::mem::replace(&mut f.said, true))'
# RCP39 it is said at every pass (reason: said_at_every_pass)
fo_ crates/aibd/src/relay_wait.rs '    f.is_some_and(|f| !std::mem::replace(&mut f.said, true))' '    f.is_some_and(|f| !std::mem::replace(&mut f.said, false))'
# RCP40 the pass does not say it (reason: did_not_go_not_said)
la_ crates/aibd/src/account_relay.rs '                        if let Some(w) = waits.filter(|_| again) {' '                        if let Some(w) = waits.filter(|_| again && why.is_empty()) {'
# RCP41 the new time of a wait a turn started over is the old one (reason: new_work_stopped_early)
tu_ crates/aibd/src/relay_wait.rs '    w.cap_since.replace(now).is_some()' '    w.cap_since.is_some_and(|c| c <= now)'
