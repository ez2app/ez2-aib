#!/usr/bin/env bash
# aib-knives: os=unix
# Site-seat input knives SI1–SI6 (001c4 12-11; 5b560 r20 acceptance: the owner's typing to a 管理網站 seat was refused
# seat_mode_takes_no_input). Both ways: the owner's typing reaches a site seat (SI1); no other seat's words do, by a letter,
# a work order, a conversation's call, the catch-up, a timed sentence or a 1.x move (SI2–SI6). Each rule, broken, turns its
# own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per file
si() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
ss() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
th() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
cu() { python3 -I scripts/knife.py crates/aibd/src/catch_up.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
tk() { python3 -I scripts/knife.py crates/aibd/src/seat_tick.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
sm() { python3 -I scripts/knife.py crates/aibd/src/seat_move.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# SI1 the owner's typing to a site seat is refused again (the r20 fault)
si '        Some("safe" | "work" | "host" | "site") => true,' \
   '        Some("safe" | "work" | "host") => true, // knife' \
   a_site_seat_takes_the_owners_typing
# SI2 another seat's letter, or a work order, reaches a site seat
ss '    if to_mode == Some("site") {' \
   '    if false && to_mode == Some("site") { // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI3 a seat's post in a conversation calls a site seat
th '        .or((!sender_is_person && to_mode == Some("site")).then_some(crate::seat_send::SITE_PERSON_ONLY))' \
   '        .or((false && !sender_is_person && to_mode == Some("site")).then_some(crate::seat_send::SITE_PERSON_ONLY)) // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI4 a site seat is told the other seats' words of its conversations
cu '    mode == Some("host") || mode == Some("site")' \
   '    mode == Some("host") || (false && mode == Some("site")) // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI5 a site seat is given a timed sentence
tk '    mode != Some("host") && mode != Some("site")' \
   '    mode != Some("host") && (true || mode != Some("site")) // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI6 a 1.x seat is moved into a site seat
sm '    if f.mode.as_deref() == Some("site") {' \
   '    if false && f.mode.as_deref() == Some("site") { // knife' \
   a_site_seat_is_no_target_of_a_move
