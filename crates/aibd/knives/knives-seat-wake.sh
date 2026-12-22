#!/usr/bin/env bash
# aib-knives: os=unix
# When a bot is woken at a set time, and the one missed wake that is made up (seat_wake.rs, posted
# by seat_remind.rs; Andy 12-22 23:57)
set -euo pipefail
wk() { python3 -I scripts/knife.py crates/aibd/src/seat_wake.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_wake::tests::$3"; }
k() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# SW1 a time just added, or seen again after the plugin was off, is made up
wk '            let s = self.since.entry(*t).or_insert(now);' '            let s = self.since.entry(*t).or_insert(now - 9 * DAY); // knife' \
   a_time_just_added_or_seen_again_is_not_a_missed_one
# SW2 a restart wakes a second time (what was had is not kept)
wk '        w.last = d.at;' '        w.last = was.last.min(d.at); // knife' \
   a_time_wakes_once_and_a_missed_one_is_made_up_once
# SW3 the oldest missed is made up first, then the next
wk '        .max()' '        .min() // knife' \
   a_time_wakes_once_and_a_missed_one_is_made_up_once
# SW4 the date's year is lost: the same date a year on is taken as had
wk '    l.day * DAY + l.minute' '    l.day % 365 * DAY + l.minute // knife' \
   a_stamp_has_its_year
# SW5 a file that does not read is taken as "everything is owed"
wk '            .unwrap_or_default(),' '            .unwrap_or_else(|| Kept { since: (0..1440).map(|t| (t, 0)).collect(), seats: [("a".to_owned(), Woken::default())].into() }), // knife' \
   a_file_that_does_not_read_makes_up_nothing
# SW6 a wake goes on top of one that waits in the queue
wk '        if full || busy.queued || late && busy.open {' '        if full || late && busy.open { // knife' \
   none_goes_on_top_of_another_and_none_past_a_pause
# SW7 a made up wake goes on top of one not answered
wk '        if full || busy.queued || late && busy.open {' '        if full || busy.queued { // knife' \
   none_goes_on_top_of_another_and_none_past_a_pause
# SW8 a made up wake goes to a bot paused for answering in circles
wk '        if at <= w.last || busy.paused || busy.settling {' '        if at <= w.last || late && busy.paused || busy.settling { // knife' \
   none_goes_on_top_of_another_and_none_past_a_pause
# SW9 more than eight a day
wk '        let full = w.day == today && w.n >= A_DAY;' '        let full = w.day == today && w.n > A_DAY * 9; // knife' \
   none_goes_on_top_of_another_and_none_past_a_pause
# SW10 a clock that had stood ahead holds the wakes for years
wk '        if w.last > now + DAY {' '        if w.last > now + 9999 * DAY { // knife' \
   a_clock_set_back_wakes_nobody_twice
# SW11 woken as the lid opens, before the network is back
wk '        now - self.since < SETTLE - 5' '        now - self.since < SETTLE - 60 // knife' \
   nobody_is_woken_before_the_network_is_back
# SW12 a bot whose answer waits for its conversation is told it did not answer
k crates/aibd/src/seat_remind.rs '            ) && !held.contains(&r.message_id)' '            ) && !held.contains("") // knife' \
   a_bot_reminder_is_a_post_and_a_line_the_carrier_takes
