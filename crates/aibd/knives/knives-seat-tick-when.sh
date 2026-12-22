#!/usr/bin/env bash
# aib-knives: os=unix
# When a timed sentence is due, what is made up, when it is done, and the plugin's switch
# (seat_tick_when.rs and the acts; Andy 12-22 23:57, 12-23 00:49). TW30 to TW33 build a test of
# the whole way (tests/seat_tick_rounds.rs, tests/seat_tick.rs); the others the lib alone.
set -euo pipefail
k() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked "${@:5}"; }
wh() { k crates/aibd/src/seat_tick_when.rs "$1" "$2" "$3" --lib "seat_tick_when::tests::$3"; }
tk() { k crates/aibd/src/seat_tick.rs "$1" "$2" "$3" --lib "seat_tick::tests::$3"; }
# TW1 an entry first seen is due at once (a restart types to every listed seat)
wh '            base: Some(now),' '            base: Some(now - 9 * DAY), // knife' \
   a_missed_round_is_made_up_once_and_says_for_how_many
# TW2 a seat taken off the list is remembered
wh '    seen.retain(|s, _| list.iter().any(|t| &t.seat_id == s));' '    // knife' \
   a_list_let_go_again_makes_up_nothing
# TW3 a round made up does not say what was missed
wh '            s.missed = if late > GRACE { n } else { 0 };' '            s.missed = n.min(u32::from(late > i64::MAX - 1)); // knife' \
   a_missed_round_is_made_up_once_and_says_for_how_many
# TW4 each missed round is made up, one after another
wh '    s.base = Some(h.at);' '    s.base = s.base.map(|b| b + 60 * i64::from(t.every_min)); // knife' \
   a_missed_round_is_made_up_once_and_says_for_how_many
# TW5 the clocks go back and the hour runs a second time
wh '(from + 1..=last)' '(from..=last)' \
   a_daily_round_comes_once_a_date_whatever_the_clock_does
# TW6 the days of the week are one off
wh '    let iso = (day + 3).rem_euclid(7) + 1;' '    let iso = (day + 4).rem_euclid(7) + 1; // knife' \
   a_weekly_round_runs_on_its_days_only
# TW7 a turn that failed on the limit is called done
wh '    let limited = l.limited || h.limited;' '    let limited = l.limited && h.limited; // knife' \
   typed_is_not_done_until_its_turn_is
# TW8 typed again and again while the account keeps running out
wh '        if tries + 1 >= TRIES {' '        if tries >= TRIES * 9 { // knife' \
   typed_is_not_done_until_its_turn_is
# TW9 typed again right after the limit
wh 'l.full || now - h.at < RETRY_GAP' 'l.full || now < h.at' \
   typed_is_not_done_until_its_turn_is
# TW10 typed a second time after the seat went on by itself
wh '        if l.more_typed && !l.anew {' '        if l.more_typed && l.anew { // knife' \
   typed_is_not_done_until_its_turn_is
# TW11 a restart calls done what it never saw end
wh '    if !h.here || !l.live {' '    if !l.live { // knife' \
   typed_is_not_done_until_its_turn_is
# TW12 a mark from the file is taken for this run's
wh '    #[serde(skip)]' '    #[serde(default)] // knife' \
   a_handed_sentence_read_back_is_of_an_earlier_run
# TW13 a letter that failed is called done
wh '        Some(_) if failed => Step::Over("letter_failed"),' '        Some("none") if failed => Step::Over("letter_failed"), // knife' \
   a_bots_letter_is_over_when_it_is_answered_or_has_had_its_time
# TW14 a paused list let go again makes up what it stood for
wh '        if let Some(s) = seen.get_mut(&t.seat_id) {' '        if let Some(s) = seen.get_mut(&t.seat_id).filter(|_| now < 0) { // knife' \
   a_list_let_go_again_makes_up_nothing
# TW15 rounds that do not go in are never told
wh '                .is_multiple_of(STUCK_EVERY)' '                .is_multiple_of(u32::MAX) // knife' \
   three_rounds_in_a_row_that_do_not_go_in_are_told_and_then_every_three
# TW16 a round that goes in does not start the count again
wh '        DONE | WENT_ON => s.stuck = 0,' '        DONE | WENT_ON => s.stuck += 0, // knife' \
   three_rounds_in_a_row_that_do_not_go_in_are_told_and_then_every_three
# TW17 a seat that takes nothing for three periods is never told
wh '            let tell = late > seen.late && late.is_multiple_of(STUCK_EVERY);' '            let tell = late > seen.late && late.is_multiple_of(u32::MAX); // knife' \
   a_waiting_round_stays_one_and_is_not_said_missed
# TW20 the hour is not in the signed bytes
tk '        daily: &t.daily,' '        daily: "", // knife' \
   an_hour_is_signed_and_old_signatures_stay_what_they_were
# TW21 the days are not in the signed bytes
tk '        days: &t.days,' '        days: "", // knife' \
   an_hour_is_signed_and_old_signatures_stay_what_they_were
# TW22 a list that does not read is an empty one
tk '            unread: true,' '            unread: false, // knife' \
   a_list_that_does_not_read_is_not_an_empty_one
# TW23 a bot is not told that its letter makes up missed ones
tk '    let late = match missed {' '    let late = match missed / 99 { // knife' \
   a_bots_letter_says_it_is_aibds_and_when_it_makes_up_missed_rounds
# TW30 the plugin is off and the sentences go all the same
k crates/aibd/src/seat_tick.rs '    if !plugin_on() {' '    if false && !plugin_on() { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is --test seat_tick_rounds
# TW31 switched on again, the time it was off is made up
k crates/aibd/src/seat_tick.rs '        when::rest(&ticks, &mut all, at.now, at.local);' '        when::rest(&ticks, &mut all, at.now - 90_000, at.local); // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is --test seat_tick_rounds
# TW32 typed before the mark is on disk
k crates/aibd/src/seat_tick.rs '        if !mark(&t.seat_id, Some(hand.clone())) {' '        if !mark(&t.seat_id, Some(hand.clone())) && at.now < 0 { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is --test seat_tick_rounds
# TW33 the plugin is off and the acts answer as if it were on
k crates/aibd/src/seat_tick.rs '    let off = !plugin_on();' '    let off = !plugin_on() && list.len() > 99; // knife' \
   the_page_sets_lists_and_clears_a_seats_timed_sentence --test seat_tick
