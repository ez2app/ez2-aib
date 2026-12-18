#!/usr/bin/env bash
# aib-knives: os=unix   # TX7, TX8 run talk_rounds_thread_call / thread_quiet_unlimited, which use the unix-only seat-input harness
# TX1–TX8 (seat_send.rs, talk_limit.rs, threads.rs; 18992 12-18; Andy 12-18 「這個卡對話的部份,一定要有一個設定是,全不設限」
# via 9ad07, r46): a fourth level `unlimited` lifts one seat's hour, the cabin's hour and its stop and the 40
# rounds; the minute's six stay and every count goes on; status says the two stops lifted; the person's own
# post calling a seat in a shared conversation, once written into it, counts its rounds again (a user folder
# page's does not); a thread's 20 posts in a row with no person are lifted too. Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ul() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# TX1 unlimited holds as off does (red on unlimited_held_a_pair_or_seat)
ul crates/aibd/src/seat_send.rs '        if self.level() == crate::talk_limit::Level::Unlimited {' \
   '        if self.level() == crate::talk_limit::Level::Unlimited && cabin.is_empty() {' \
   seat_send::tests::unlimited_lifts_the_three_stops_and_keeps_the_minute
# TX2 unlimited lifts the minute too and counts nothing (red on unlimited_lifted_the_minute)
ul crates/aibd/src/seat_send.rs '            return self.paced(from, to, cabin, now);' \
   '            return if to.is_empty() { self.paced(from, to, cabin, now) } else { Ok(()) };' \
   seat_send::tests::unlimited_lifts_the_three_stops_and_keeps_the_minute
# TX3 status says the two stops hold at unlimited (red on unlimited_says_cabin_held)
ul crates/aibd/src/talk_limit.rs '        self != Level::Unlimited' '        self != Level::Unlimited || self == Level::Unlimited' \
   talk_limit::tests::levels_and_body
# TX4 the word unlimited is read as off (red on levels_and_body)
ul crates/aibd/src/talk_limit.rs '            "unlimited" => Some(Level::Unlimited),' '            "unlimited" => Some(Level::Off),' \
   talk_limit::tests::levels_and_body
# TX5 a user folder page's post is taken as the person (red on user_page_taken_as_the_person)
ul crates/aibd/src/seat_send.rs '    by_person(r) && !from_user_page(r)' '    by_person(r) && (from_user_page(r) || !from_user_page(r))' \
   seat_send::tests::only_the_persons_own_post_counts_as_the_person_speaking
# TX6 a seat's row is taken as the person (red on seat_row_taken_as_the_person)
ul crates/aibd/src/seat_send.rs '    by_person(r) && !from_user_page(r)' '    (by_person(r) || r.from_key.starts_with("seat:")) && !from_user_page(r)' \
   seat_send::tests::only_the_persons_own_post_counts_as_the_person_speaking
# TX7 the person's call, written into the seat, does not count its rounds again (red on person_call_did_not_count_again)
python3 -I scripts/knife.py crates/aibd/src/seat_send.rs '                if person_wrote(&r) {' \
  '                if person_wrote(&r) && w.late && !w.late {' \
  --expect-fail a_persons_call_in_a_shared_conversation_counts_the_rounds_again \
  -- cargo test -p aibd --locked --test talk_rounds_thread_call a_persons_call_in_a_shared_conversation_counts_the_rounds_again
# TX8 unlimited keeps a thread's 20 posts in a row with no person (red on unlimited_kept_the_quiet_limit)
python3 -I scripts/knife.py crates/aibd/src/threads.rs '    let quiet_lifted = !crate::seat_send::level().stops_hold();' \
  '    let quiet_lifted = !crate::seat_send::level().stops_hold() && at < 0;' \
  --expect-fail unlimited_lets_seats_post_past_twenty_without_a_person \
  -- cargo test -p aibd --locked --test thread_quiet_unlimited unlimited_lets_seats_post_past_twenty_without_a_person
