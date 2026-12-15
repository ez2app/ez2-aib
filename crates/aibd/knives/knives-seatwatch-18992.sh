#!/usr/bin/env bash
# aib-knives: os=unix
# WX1–WX6 (9ad07 COUNCIL-r40-chat-next6 item 2, condition B): GET /api/v1/seat-watch gives the
# built-in page each working seat's facts (aibd's own readings); only a changed fact or a gone
# seat is pushed as seat.watch. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/seat_watch.rs "$1" "$2" \
  --expect-fail "seat_watch::tests::$3" \
  -- cargo test -p aibd --locked --lib "seat_watch::tests::$3"; }
it() { python3 -I scripts/knife.py crates/aibd/src/seat_watch.rs "$1" "$2" \
  --expect-fail the_built_in_page_reads_each_working_seats_facts \
  -- cargo test -p aibd --locked --test seat_watch the_built_in_page_reads_each_working_seats_facts; }
# WX1 the same fact is pushed again (red on same_pushed)
un '        .filter(|(k, f)| old.get(*k) != Some(*f))' \
   '        .filter(|(k, f)| old.get(*k) != Some(*f) || true)' \
   only_a_changed_fact_or_a_gone_seat_is_pushed
# WX2 a seat no longer working is not told gone (red on gone_not_pushed)
un '            .filter(|k| !new.contains_key(*k))' \
   '            .filter(|k| !new.contains_key(*k) && false)' \
   only_a_changed_fact_or_a_gone_seat_is_pushed
# WX3 a running seat is not listed (red on the running assert, and not_listed)
un '    has_line || start_failed || matches!(session, Some("running" | "pending"))' \
   '    has_line || start_failed || matches!(session, Some("pending"))' \
   a_working_seat_is_listed_and_an_ended_one_is_not
# WX4 a failed start is not one (red on failed_start_not_listed)
un '    state == "failed" || ended_by == Some("spawn_failed")' \
   '    state == "failed" && ended_by == Some("spawn_failed")' \
   a_working_seat_is_listed_and_an_ended_one_is_not
# WX5 a user folder page reads the facts (red on user_page_reads)
it '        Caller::Page(p) => !p.preview && !crate::seat_input::held_as_user_page(p).await,' \
   '        Caller::Page(p) => !p.preview && (!crate::seat_input::held_as_user_page(p).await || true),'
# WX6 the status line's state is not given (red on now_state)
it '            now_state: line.map(|l| l.state),' \
   '            now_state: line.map(|l| l.state).filter(|_| false),'
