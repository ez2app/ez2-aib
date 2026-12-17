#!/usr/bin/env bash
# aib-knives: os=unix
# XS1–XS20 (seat_sched.rs; 18992 12-18; DESIGN-seat-schedule-9ad07-1218 r0–r2, afb95
# REVIEW-seat-schedule-jiff S1 S2): a run is had once whatever the clock or zone does; n times
# stops; missed times are one row and at most one run; a row not written sends nothing and holds
# nothing back; a change not signed again is not sent; an old aibd reads nothing from the new list.
# Each rule, broken, turns its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xs() { python3 -I scripts/knife.py crates/aibd/src/seat_sched.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_sched::tests::$3"; }
# XS1 a fresh look starts from the approval, not the last run (times had are counted missed)
xs '        book.last_due(&s.id).ok().flatten().unwrap_or(i64::MIN),' '        book.last_due(&s.id).ok().flatten().map_or(i64::MIN, |_| i64::MIN),' \
   three_days_off_runs_at_most_once
# XS2 (S1) the key holds the instant: a zone moving west runs the same time again
xs '    let key = seat_when::run_key(&s.id, w, slot);' '    let key = format!("{}|{}", seat_when::run_key(&s.id, w, slot), slot.at);' \
   a_zone_moving_west_after_a_run_does_not_run_it_again
# XS3 n times is not looked at
xs '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted)) {' '    if !seat_when::may_run(times_of(s).filter(|_| false), seat_when::done_count(s.done, counted)) {' \
   a_schedule_stops_after_n_runs
# XS4 the file's count alone is believed
xs '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted)) {' '    if !seat_when::may_run(times_of(s), seat_when::done_count(s.done, counted * 0)) {' \
   a_schedule_stops_after_n_runs
# XS5 (S2) a skip schedule catches up
xs '    let catch_up = !on_time && missed_of(s) == Missed::OnceAfter;' '    let catch_up = !on_time || missed_of(s) == Missed::OnceAfter;' \
   three_days_off_runs_at_most_once
# XS6 (S2) a once schedule never catches up
xs '    if on_time || catch_up {' '    if on_time || (catch_up && !catch_up) {' \
   three_days_off_runs_at_most_once
# XS7 (r1) a run whose row was not written is sent
xs '            out.why = Some("run_not_written");' '            out.why = Some("run_not_written"); let _ = ty.send(s);' \
   a_row_not_written_sends_nothing_and_the_next_time_goes_on
# XS8 a row not written holds the next time back (memory not moved)
xs '    seen.insert(s.id.clone(), last.at);' '    seen.retain(|_, _| last.at == i64::MIN);' \
   a_row_not_written_sends_nothing_and_the_next_time_goes_on
# XS9 a run waits for its seat's turn for ever
xs '            if now.saturating_sub(r.due_at) > WAIT_TURN {' '            if now.saturating_sub(r.due_at) > WAIT_TURN * 1000 {' \
   a_run_waits_for_the_turn_then_is_done_or_given_up
# XS10 a sent run is done while its turn is still on
xs '        } else if r.state == runs::SENT && !ty.in_turn(&s.seat_id) {' '        } else if r.state == runs::SENT && ty.in_turn(&s.seat_id) {' \
   a_run_waits_for_the_turn_then_is_done_or_given_up
# XS11 what a missed time does is not signed
xs '        missed: &s.missed,' '        missed: SKIP,' \
   a_changed_schedule_not_signed_again_is_not_sent
# XS12 the weekdays are not signed
xs '        days: &s.days,' '        days: &[],' \
   a_changed_schedule_not_signed_again_is_not_sent
# XS13 the hour is not signed
xs '        hour: s.hour,' '        hour: 0,' \
   a_changed_schedule_not_signed_again_is_not_sent
# XS14 n is not signed
xs '        times: s.times,' '        times: 0,' \
   a_changed_schedule_not_signed_again_is_not_sent
# XS15 a cleared approval still sends
xs '    if c.revoked.iter().any(|r| r == &s.approval) {' '    if c.revoked.iter().any(|r| r == &s.approval && r.is_empty()) {' \
   a_changed_schedule_not_signed_again_is_not_sent
# XS16 a zone not read is taken as this machine's guess
xs '    let Some(zone) = zone else {' '    let guess = seat_when::Local::now(); let Some(zone) = zone.or(guess.as_ref().map(|z| z as &dyn Zone)) else {' \
   a_zone_not_read_sends_nothing
# XS17 the new list is written under the old list's key
xs '    schedules: Vec<Sched>,' $'    #[serde(rename = "ticks")]\n    schedules: Vec<Sched>,' \
   an_old_aibd_reads_no_sentence_from_the_new_list
# XS18 one more than the cap per seat
xs '    if list.iter().filter(|o| o.seat_id == s.seat_id).count() >= MAX_PER_SEAT {' '    if list.iter().filter(|o| o.seat_id == s.seat_id).count() > MAX_PER_SEAT {' \
   a_seat_has_several_schedules_up_to_its_cap
# XS19 an id moves to another seat
xs '        if o.seat_id != s.seat_id {' '        if o.seat_id != s.seat_id && o.id.is_empty() {' \
   a_seat_has_several_schedules_up_to_its_cap
# XS20 a weekday named twice is kept
xs '            Some(x) if !*x => *x = true,' '            Some(x) => *x = true,' \
   an_old_aibd_reads_no_sentence_from_the_new_list
