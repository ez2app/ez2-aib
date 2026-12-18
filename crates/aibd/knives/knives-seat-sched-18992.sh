#!/usr/bin/env bash
# aib-knives: os=unix
# ZS1–ZS22 (seat_sched.rs; 18992 12-18; DESIGN-seat-schedule-9ad07-1218 r0–r2, afb95
# REVIEW-seat-schedule-jiff S1 S2): a run is had once whatever the clock or zone does; n times
# stops; missed times are one row and at most one run; a row not written sends nothing and holds
# nothing back; a change not signed again is not sent; an old aibd reads nothing from the new list.
# Each rule, broken, turns its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
zs() { python3 -I scripts/knife.py crates/aibd/src/seat_sched.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_sched::tests::$3"; }
# ZS1 a fresh look starts from the approval, not the last run (times had are counted missed)
zs '        book.last_due(&s.id).ok().flatten().unwrap_or(i64::MIN),' '        book.last_due(&s.id).ok().flatten().map_or(i64::MIN, |_| i64::MIN),' \
   three_days_off_runs_at_most_once
# ZS2 (S1) the key holds the instant: a zone moving west runs the same time again
zs '    let key = seat_when::run_key(&s.id, w, slot);' '    let key = format!("{}|{}", seat_when::run_key(&s.id, w, slot), slot.at);' \
   a_zone_moving_west_after_a_run_does_not_run_it_again
# ZS3 n times is not looked at
zs '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted)) {' '    if !seat_when::may_run(times_of(s).filter(|_| false), seat_when::done_count(s.done, counted)) {' \
   a_schedule_stops_after_n_runs
# ZS4 the file's count alone is believed
zs '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted)) {' '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted * 0)) {' \
   a_schedule_stops_after_n_runs
# ZS5 (S2) a skip schedule catches up
zs '    let catch_up = !on_time && missed_of(s) == Missed::OnceAfter;' '    let catch_up = !on_time || missed_of(s) == Missed::OnceAfter;' \
   three_days_off_runs_at_most_once
# ZS6 (S2) a once schedule never catches up
zs '    if on_time || catch_up {' '    if on_time || (catch_up && !catch_up) {' \
   three_days_off_runs_at_most_once
# ZS7 (r1) a run whose row was not written is sent
zs '            out.why = Some("run_not_written");' '            out.why = Some("run_not_written"); let _ = ty.send(s);' \
   a_row_not_written_sends_nothing_and_the_next_time_goes_on
# ZS8 a row not written holds the next time back (memory not moved)
zs '    seen.insert(s.id.clone(), last.at);' '    seen.retain(|_, _| last.at == i64::MIN);' \
   a_row_not_written_sends_nothing_and_the_next_time_goes_on
# ZS9 a run waits for its seat's turn for ever
zs '            if now.saturating_sub(r.due_at) > WAIT_TURN {' '            if now.saturating_sub(r.due_at) > WAIT_TURN * 1000 {' \
   a_run_waits_for_the_turn_then_is_done_or_given_up
# ZS10 a sent run is done while its turn is still on
zs '        } else if r.state == runs::SENT && !ty.in_turn(&s.seat_id) {' '        } else if r.state == runs::SENT && ty.in_turn(&s.seat_id) {' \
   a_run_waits_for_the_turn_then_is_done_or_given_up
# ZS11 what a missed time does is not signed
zs '        missed: &s.missed,' '        missed: SKIP,' \
   a_changed_schedule_not_signed_again_is_not_sent
# ZS12 the weekdays are not signed
zs '        days: &s.days,' '        days: &[],' \
   a_changed_schedule_not_signed_again_is_not_sent
# ZS13 the hour is not signed
zs '        hour: s.hour,' '        hour: 0,' \
   a_changed_schedule_not_signed_again_is_not_sent
# ZS14 n is not signed
zs '        times: s.times,' '        times: 0,' \
   a_changed_schedule_not_signed_again_is_not_sent
# ZS15 a cleared approval still sends
zs '    if c.revoked.iter().any(|r| r == &s.approval) {' '    if c.revoked.iter().any(|r| r == &s.approval && r.is_empty()) {' \
   a_changed_schedule_not_signed_again_is_not_sent
# ZS16 a zone not read is taken as this machine's guess
zs '    let Some(zone) = zone else {' '    let guess = seat_when::Local::now(); let Some(zone) = zone.or(guess.as_ref().map(|z| z as &dyn Zone)) else {' \
   a_zone_not_read_sends_nothing
# ZS17 the new list is written under the old list's key
zs '    schedules: Vec<Sched>,' $'    #[serde(rename = "ticks")]\n    schedules: Vec<Sched>,' \
   an_old_aibd_reads_no_sentence_from_the_new_list
# ZS18 one more than the cap per seat
zs '    if list.iter().filter(|o| o.seat_id == s.seat_id).count() >= MAX_PER_SEAT {' '    if list.iter().filter(|o| o.seat_id == s.seat_id).count() > MAX_PER_SEAT {' \
   a_seat_has_several_schedules_up_to_its_cap
# ZS19 an id moves to another seat
zs '        if o.seat_id != s.seat_id {' '        if o.seat_id != s.seat_id && o.id.is_empty() {' \
   a_seat_has_several_schedules_up_to_its_cap
# ZS20 a weekday named twice is kept
zs '            Some(x) if !*x => *x = true,' '            Some(x) => *x = true,' \
   an_old_aibd_reads_no_sentence_from_the_new_list
# ZS21 (afb95 r46 M1) the window's room is one short: words of exactly 80 are refused (red on eighty_refused)
zs '    crate::owner_ok::object_shown(resource).chars().count() <= crate::owner_ok::RESOURCE_MAX' \
   '    crate::owner_ok::object_shown(resource).chars().count() < crate::owner_ok::RESOURCE_MAX' \
   words_the_window_would_cut_are_refused_not_cut
# ZS22 (afb95 r46 M1) words past the window are asked, cut (red on cut_window_taken)
zs '    if !window_fits(&resource) {' '    if !window_fits(&resource) && false {' \
   words_the_window_would_cut_are_refused_not_cut
