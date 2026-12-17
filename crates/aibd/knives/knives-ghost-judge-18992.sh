#!/usr/bin/env bash
# aib-knives: os=unix
# GJ1–GJ16, GA4 (ghost.rs; 18992 12-18; DESIGN-ghost-seats-9ad07-1218 r1 §1/§3, afb95 REVIEW-ghost-seats-design
# decision 1 and M2): a seat is listed under one kind, at the limit and not a minute before; a seat
# that waits is not idle; what aibd could not read never lists a seat and never reads as clean; the
# batch takes clean, unmuted no-wake / idle seats and its match code is the sorted list's. Each rule,
# broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
gj() { python3 -I scripts/knife.py crates/aibd/src/ghost.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost::tests::$3"; }
# GJ1 stuck one minute late
gj '        if now - out >= lim.stuck_min * 60 {' '        if now - out > lim.stuck_min * 60 {' \
   a_busy_seat_with_no_output_for_twenty_minutes_is_stuck_and_nineteen_is_not
# GJ2 a stuck seat that says it waits is listed as plain stuck
gj '            let kind = if waits {' '            let kind = if waits && false {' \
   a_stuck_seat_that_says_it_waits_is_listed_and_marked
# GJ3 a turn aibd could not read is taken as closed
gj $'    if f.turn_open != Some(false) {\n        return None;' $'    if f.turn_open == Some(true) {\n        return None;' \
   an_open_turn_whose_state_aibd_cannot_read_is_never_listed_as_idle
# GJ4 an answer that could not reach is not told from no wake
gj '        if start >= at {' '        if start >= at && false {' \
   a_seat_that_answered_where_the_sender_cannot_read_is_no_reach_not_no_wake
# GJ5 a status line written after the letter does not count
gj '        if !turned && !said && now - at' '        if !turned && (!said || true) && now - at' \
   a_letter_unanswered_for_twenty_minutes_is_no_wake_unless_a_turn_or_a_status_came
# GJ6 no wake one minute late
gj '        if !turned && !said && now - at >= lim.wake_min * 60 {' '        if !turned && !said && now - at > lim.wake_min * 60 {' \
   a_letter_unanswered_for_twenty_minutes_is_no_wake_unless_a_turn_or_a_status_came
# GJ7 a seat that waits is listed idle
gj $'\n    if waits {\n        return None;' $'\n    if waits && false {\n        return None;' \
   two_hours_without_a_turn_is_idle_unless_it_waits
# GJ8 idle one minute late
gj '    (now - last >= lim.idle_min * 60).then_some(Judged {' '    (now - last > lim.idle_min * 60).then_some(Judged {' \
   two_hours_without_a_turn_is_idle_unless_it_waits
# GJ9 grace counts from the older start
gj '    now - aibd_started_at.max(seat) < GRACE_SECS' '    now - aibd_started_at.min(seat) < GRACE_SECS' \
   nothing_is_judged_ten_minutes_after_a_start
# GJ10 a program of the seat's own still running is clean
gj '        if self.work_running != Some(false) {' '        if self.work_running == Some(true) {' \
   unread_and_dirty_never_block_and_what_aibd_cannot_read_does
# GJ11 a turn aibd could not read is clean
gj '        if self.turn_open != Some(false) {' '        if self.turn_open == Some(true) {' \
   unread_and_dirty_never_block_and_what_aibd_cannot_read_does
# GJ12 a ticket count aibd could not read is clean
gj '        if self.tickets != Some(0) {' '        if self.tickets.unwrap_or(0) > 0 {' \
   unread_and_dirty_never_block_and_what_aibd_cannot_read_does
# GJ13 the match code is not of the sorted list
gj '    ids.sort_unstable();' '    ids.dedup();' \
   the_match_code_is_the_sorted_list_and_changes_with_one_seat
# GJ14 the batch takes a seat that is not clean
gj '        .filter(|r| r.judged.kind.in_rest_all() && r.check.clean() && !r.muted)' \
   '        .filter(|r| r.judged.kind.in_rest_all() && !r.muted)' \
   rest_all_takes_only_clean_unmuted_no_wake_and_idle
# GJ15 the batch takes a muted seat
gj '        .filter(|r| r.judged.kind.in_rest_all() && r.check.clean() && !r.muted)' \
   '        .filter(|r| r.judged.kind.in_rest_all() && r.check.clean())' \
   rest_all_takes_only_clean_unmuted_no_wake_and_idle
# GJ16 the batch takes a stuck seat
gj '        matches!(self, Kind::NoWake | Kind::Idle)' '        !matches!(self, Kind::NoReach)' \
   rest_all_takes_only_clean_unmuted_no_wake_and_idle
# GA4 the window's word for an open turn is not said
gj '        "turn_open" => Some("有一輪還沒做完".to_owned()),' '        "turn_open" => Some("open".to_owned()),' \
   a_block_word_is_said_in_the_window
