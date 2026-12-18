#!/usr/bin/env bash
# aib-knives: os=unix
# SJ1–SJ11 (seat_when.rs; 18992 12-18; DESIGN-seat-schedule-9ad07-1218 r1 r2, afb95
# REVIEW-seat-schedule-jiff S1 C2 C3): a weekly time on local time; a skipped time runs once at the
# first instant after, a repeated one the first time only; a run's key is the local date and the
# schedule's time; jiff pinned. Each rule, broken, turns its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sj() { python3 -I scripts/knife.py crates/aibd/src/seat_when.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_when::tests::$3"; }
# SJ1 a repeated time runs the second time
sj '    fits.sort_unstable();' '    fits.sort_unstable_by(|a, b| b.cmp(a));' \
   a_repeated_time_runs_only_the_first_time
# SJ2 a skipped time runs at the last instant before the change
sj '    Some(hi)' '    Some(lo + (hi - hi))' \
   a_skipped_time_runs_once_at_the_first_minute_after_it
# SJ3 a skipped time never runs
sj '    let new = zone.offset(hi)?;' '    let new = zone.offset(hi)?; if new != i64::MIN { return None; }' \
   a_skipped_time_runs_once_at_the_first_minute_after_it
# SJ4 the week starts on another day
sj '    u8::try_from((day + 3).rem_euclid(7)).unwrap_or(0)' '    u8::try_from((day + 4).rem_euclid(7)).unwrap_or(0)' \
   days_and_times_are_checked
# SJ5 the time it is now counts as next
sj '        if u > t {' '        if u >= t {' \
   the_next_time_is_the_first_chosen_day_on_local_time_and_wraps_over_sunday
# SJ6 (S1) the key holds the UTC date
sj '    format!("{id}|{}|{}", date_of(s.day), hhmm(w))' '    format!("{id}|{}|{}", date_of(s.at.div_euclid(DAY) + (s.day - s.day)), hhmm(w))' \
   a_runs_key_is_the_local_date_and_the_time_whatever_the_clock_did
# SJ7 (S1) the key leaves the time out
sj '    format!("{id}|{}|{}", date_of(s.day), hhmm(w))' '    format!("{id}|{}|{}", date_of(s.day), hhmm(w).len() * 0)' \
   a_runs_key_is_the_local_date_and_the_time_whatever_the_clock_did
# SJ8 a time exactly now is left out of the ones that came
sj '        if s.at > to {' '        if s.at >= to {' \
   the_times_between_two_instants_are_listed_oldest_first
# SJ9 past the cap the oldest are kept
sj '            out.pop_front();' '            out.pop_back();' \
   the_times_between_two_instants_are_listed_oldest_first
# SJ10 (C2) a feature added to jiff is not seen
sj 'tzdb-bundle-platform"] }"#;' 'tzdb-bundle-platform", "serde"] }"#;' \
   jiff_is_pinned_and_only_aibd_uses_it
# SJ11 a zone that cannot be read is taken as no time having come
sj '        let s = next_slot(w, t, zone)?;' '        let Some(s) = next_slot(w, t, zone) else { break };' \
   the_times_between_two_instants_are_listed_oldest_first
