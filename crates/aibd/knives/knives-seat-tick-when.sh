#!/usr/bin/env bash
# aib-knives: os=unix
# When a timed sentence is due, what is made up, when it is done, and the plugin's switch
# (seat_tick_when.rs and the acts; Andy 12-22 23:57, 12-23 00:49). TW30 to TW33, TW55 to TW59, TW76, TW77, TW80 and TW81 build a test of
# the whole way (tests/seat_tick_rounds.rs, tests/seat_tick_bot.rs, tests/seat_tick.rs); the others the lib alone.
set -euo pipefail
# each calls scripts/knife.py itself, with the test's name as its third word: aib-xtask and aib-knife
# read this file too, and neither reads a function that calls another
wh() { python3 -I scripts/knife.py crates/aibd/src/seat_tick_when.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_tick_when::tests::$3"; }
tk() { python3 -I scripts/knife.py crates/aibd/src/seat_tick.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_tick::tests::$3"; }
rd() { python3 -I scripts/knife.py crates/aibd/src/seat_tick.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_tick_rounds "$3"; }
pg() { python3 -I scripts/knife.py crates/aibd/src/seat_tick.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_tick "$3"; }
bt() { python3 -I scripts/knife.py crates/aibd/src/seat_tick.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_tick_bot "$3"; }
sw() { python3 -I scripts/knife.py crates/aibd/src/plugins_page.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_tick_rounds "$3"; }
# TW1 an entry first seen is due at once (a restart types to every listed seat)
wh '            base: Some(now),' '            base: Some(now - 9 * DAY), // knife' \
   a_missed_round_is_made_up_once_and_says_for_how_many
# TW2 a seat taken off the list is remembered
wh '    seen.retain(|s, _| list.iter().any(|t| &t.seat_id == s));' '    // knife' \
   a_list_let_go_again_makes_up_nothing
# TW3 a round made up does not say what was missed
wh '        s.missed = if late > GRACE { n } else { 0 };' '        s.missed = n.min(u32::from(late > i64::MAX - 1)); // knife' \
   a_missed_round_is_made_up_once_and_says_for_how_many
# TW4 each missed round is made up, one after another
wh '    s.base = Some(if long { now } else { h.at });' '    let _ = long; s.base = s.base.map(|b| b + 60 * i64::from(t.every_min)); // knife' \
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
wh '            let tell = late > seen.late && late.is_multiple_of(STUCK_EVERY) && !patient(why);' '            let tell = late > seen.late && late.is_multiple_of(u32::MAX) && !patient(why); // knife' \
   a_waiting_round_stays_one_and_is_not_said_missed
# TW20 the hour is not in the signed bytes
tk '        daily: &t.daily,' '        daily: "", // knife' \
   an_hour_is_signed_and_old_signatures_stay_what_they_were
# TW21 the days are not in the signed bytes
tk '        days: &t.days,' '        days: "", // knife' \
   an_hour_is_signed_and_old_signatures_stay_what_they_were
# TW22 a list that does not read is an empty one
tk '        unread: true,' '        unread: false, // knife' \
   a_list_that_does_not_read_is_not_an_empty_one
# TW23 a bot is not told that its letter makes up missed ones
tk '    let late = late.map(|l| format!("{l}\n")).unwrap_or_default();' '    let late = late.map(|_| String::new()).unwrap_or_default(); // knife' \
   a_bots_letter_says_it_is_aibds_and_when_it_makes_up_missed_rounds
# TW30 the plugin is off and the sentences go all the same
rd '    if !plugin_on() {' '    if false && !plugin_on() { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW31 switched on again and let go, the time it was off is made up
rd '            when::rest(&list, &mut all, at.now, at.local);' '            when::rest(&list, &mut all, at.now - 90_000, at.local); // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW32 typed before the mark is on disk
rd '        if !mark(&t.seat_id, Some(hand.clone())) {' '        if !mark(&t.seat_id, Some(hand.clone())) && at.now < 0 { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW33 the plugin is off and the acts answer as if it were on
pg '    let off = !plugin_on();' '    let off = !plugin_on() && list.len() > 99; // knife' \
   the_page_sets_lists_and_clears_a_seats_timed_sentence
# TW40 a turn longer than its period is followed by the next round at once, all day long
wh '    s.base = Some(if long { now } else { h.at });' '    s.base = Some(if long { h.at } else { h.at }); // knife' \
   a_waiting_round_stays_one_and_is_not_said_missed
# TW41 approved anew, what it did so far is gone
wh '            hist: self.hist,' '            hist: self.hist.into_iter().take(0).collect(), // knife' \
   approved_anew_it_is_counted_afresh_and_its_past_stays
# TW42 one stopped by itself goes all the same
wh '        if t.off {' '        if t.off && now < 0 { // knife' \
   one_stopped_by_itself_is_not_due_and_misses_nothing
# TW43 a wait for the account is told as trouble
wh '    [LIMIT, PAID, WORKING, "letter_open"].contains(&why)' '    [WORKING, "letter_open"].contains(&why) // knife' \
   a_waiting_round_stays_one_and_is_not_said_missed
# TW44 a turn that broke is called done
wh '        Some(false) => FAILED,' '        Some(false) => DONE, // knife' \
   typed_is_not_done_until_its_turn_is
# TW45 a turn whose end was not seen is called done
wh '        None => UNSEEN,' '        None => DONE, // knife' \
   typed_is_not_done_until_its_turn_is
# TW46 made up for a day it does not run on
wh '    let day = (last - 7..=last).rev().find(|d| runs_on(t, *d))?;' '    let day = (last - 7..=last).next_back()?; // knife' \
   a_round_made_up_says_when_it_was_meant
# TW60 a turn over before the typing is written down is never seen to end
wh '                ended: h.ended.or(ended),' '                ended: h.ended.or(ended.filter(|_| h.at < 0)), // knife' \
   a_turn_over_before_the_typing_is_written_down_keeps_its_end
# TW61 an end that comes a moment after the turn is over is not waited for
wh '    if h.ended.is_none() && !h.idle {' '    if h.ended.is_none() && !h.idle && now < 0 { // knife' \
   typed_is_not_done_until_its_turn_is
# TW50 a patient wait calls the owner
tk '            || (s.late >= STUCK_EVERY && !when::patient(&s.waits)))' '            || s.late >= STUCK_EVERY) // knife' \
   what_waits_for_its_owner_is_marked_and_a_patient_wait_is_not
# TW51 the end of an approval comes unsaid
tk 'pub const SOON: u64 = 3 * 24 * 3600;' 'pub const SOON: u64 = 0; // knife' \
   what_waits_for_its_owner_is_marked_and_a_patient_wait_is_not
# TW52 a yes for one entry fits the whole list
tk '    resume_of("resume_one", std::iter::once(t), by)' '    resume_of("resume", std::iter::once(t), by) // knife' \
   one_stopped_by_itself_is_asked_for_by_itself_and_changes_no_other_ask
# TW53 letting the list go takes those stopped by themselves along
tk '    resume_of("resume", list.iter().filter(|t| !t.off), by)' '    resume_of("resume", list.iter(), by) // knife' \
   one_stopped_by_itself_is_asked_for_by_itself_and_changes_no_other_ask
# TW54 one put aside goes over another
tk '    if std::fs::symlink_metadata(&to).is_ok() {' '    if std::fs::symlink_metadata(&to).is_ok_and(|m| m.len() > 1 << 40) { // knife' \
   a_list_put_aside_keeps_its_bytes_and_is_never_put_over_another
# TW55 the seat is not told that the words were not typed just now
rd '    } else if bot || missed == 0 {' '    } else if missed == 0 { body.clone() } else if bot { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW57 one stopped by itself is let go with no owner
rd '    let again = t.off && !on;' '    let again = t.off && !on && by.is_empty(); // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW58 nothing can be taken off the list while the plugin is off
rd '    if off && kind != CLEAR {' '    if off { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW59 a list that reads is put aside
pg '        if !unread {' '        if !unread && !list.is_empty() { // knife' \
   the_page_sets_lists_and_clears_a_seats_timed_sentence
# TW62 the book has the account at its limit and it is sent all the same
tk '    if a.failed || a.shut || a.limited && (a.key || !pay) {' '    if a.failed || a.shut || a.limited && a.key { // knife' \
   a_paid_key_is_used_only_where_its_owner_let_it
# TW63 a seat the relay moved to a paid key is sent to unasked
tk '    if a.key && !pay {' '    if a.key && !pay && a.only_key { // knife' \
   a_paid_key_is_used_only_where_its_owner_let_it
# TW64 a key is taken for the plan's own account
rd '        key: book.account(&on).is_some_and(|a| a.method != "oauth"),' '        key: book.account(&on).is_some_and(|a| a.method == "x"), // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW65 whether it may spend is not in the signed bytes: a line in the file is enough
tk '        pay: t.pay,' '        pay: false, // knife' \
   whether_it_may_spend_is_signed_and_said_in_the_window
# TW66 the owner's window does not say that it may spend
tk '        resource.insert_str(0, PAY_WORDS);' '        resource.insert_str(0, ""); // knife' \
   whether_it_may_spend_is_signed_and_said_in_the_window
# TW67 a bot paid by use gets its letter unasked
tk '        if paid && !t.pay {' '        if paid && !t.pay && at.now < 0 { // knife' \
   a_send_asks_whether_it_only_records_before_it_types
# TW68 what went by while a round waited is not said
wh '        s.missed = if late > GRACE { n } else { 0 };' '        if s.waits.is_empty() { s.missed = if late > GRACE { n } else { 0 }; } // knife' \
   a_round_that_waited_for_days_says_so_when_it_goes
# TW69 one that runs once a day calls its owner after days only
wh 'pub const CALL_AFTER: i64 = 3600;' 'pub const CALL_AFTER: i64 = 3 * 86_400; // knife' \
   a_daily_round_that_waits_for_a_closed_seat_calls_its_owner_after_an_hour
# TW70 and at every look from then on
wh '            let call = !seen.told && called(t, seen, now);' '            let call = called(t, seen, now); // knife' \
   a_daily_round_that_waits_for_a_closed_seat_calls_its_owner_after_an_hour
# TW71 what waits for its owner to allow money is not marked
tk '            || [when::COSTS, when::BACK].contains(&s.waits.as_str())' '            || [when::COSTS, when::BACK].contains(&"") // knife' \
   what_waits_for_its_owner_is_marked_and_a_patient_wait_is_not
# TW76 switched on again, those left go before their owner has seen them
sw '    if name == crate::seat_tick::PLUGIN && on && !builtin_on(home, &name) {' '    if name.is_empty() && on && !builtin_on(home, &name) { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW77 pressed on while it is on, a list that goes is held
sw '    if name == crate::seat_tick::PLUGIN && on && !builtin_on(home, &name) {' '    if name == crate::seat_tick::PLUGIN && on { // knife' \
   a_sentence_goes_once_a_round_and_is_done_only_when_its_turn_is
# TW78 a letter that stands in its queue has its time, and the next is put behind it
wh '        Some("queued") => Step::Wait(LETTER_QUEUED),' '        Some("queued") if now - at < period.max(LETTER_WAIT) => Step::Wait(LETTER_QUEUED), // knife' \
   a_bots_letter_is_over_when_it_is_answered_or_has_had_its_time
# TW79 one that stood for days goes out, and the hours in between are owed as well
wh '    if h.queued && !queued && now - h.at > GRACE {' '    if h.queued && !queued && now - h.at > i64::MAX - 1 { // knife' \
   a_letter_that_stood_is_the_round_of_when_it_goes_out
# TW80 put in the queue of a paused bot
bt '        return Outcome::Later(BOT_PAUSED);' '        let _ = Outcome::Later(BOT_PAUSED); // knife' \
   eight_rounds_to_a_paused_bot_are_one_letter_when_it_goes_on
# TW81 put behind a letter that has not gone out, once the sentence is set anew
bt 'Ok(open) if open.iter().any(is_queued_tick) =>' 'Ok(open) if open.is_empty() && open.iter().any(is_queued_tick) =>' \
   eight_rounds_to_a_paused_bot_are_one_letter_when_it_goes_on
