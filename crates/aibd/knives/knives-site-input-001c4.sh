#!/usr/bin/env bash
# aib-knives: os=unix
# Site-seat input knives SI1–SI11 (001c4 12-11; 5b560 r20 acceptance: the owner's typing to a 管理網站 seat was refused
# seat_mode_takes_no_input). Both ways: the owner's typing reaches a site seat (SI1); no other seat's words do, by a letter,
# a work order, a conversation's call, the catch-up, a timed sentence, a 1.x move, a mail reminder or a relay (SI2–SI8,
# SI11); it reads the owner's rows only (SI9, SI10). Each rule, broken, turns its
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
mn() { python3 -I scripts/knife.py crates/aibd/src/mail_nudge.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
ms() { python3 -I scripts/knife.py crates/aibd/src/messages.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_seat_owner_input "$3"; }
tv() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_seat_owner_input "$3"; }
sn() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_seat_owner_input "$3"; }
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
# SI7 the one "owner's words only" judgment leaves a site seat out (it would read every row)
ss '    matches!(mode, Some("host") | Some(crate::site_seat::MODE))' \
   '    matches!(mode, Some("host")) || (false && mode == Some(crate::site_seat::MODE)) // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI8 a mail reminder is typed into a site seat
mn '    mode != Some(crate::site_seat::MODE)' \
   '    (true || mode != Some(crate::site_seat::MODE)) // knife' \
   no_seat_reaches_a_site_seat_and_the_owners_row_does
# SI9 a site seat's box lists another seat's rows (message_inbox / message_read)
ms '                Ok(Ok(m)) => crate::seat_send::person_only(m.and_then(|m| m.mode).as_deref()),' \
   '                Ok(Ok(m)) => m.and_then(|m| m.mode).as_deref() == Some("host"), // knife' \
   the_owner_types_to_every_seat_the_page_opens_and_a_site_seat_takes_no_other
# SI10 a site seat's view of a conversation gives another seat's post text
tv '    crate::seat_send::person_only(meta.and_then(|m| m.mode.as_deref()))' \
   '    meta.and_then(|m| m.mode.as_deref()) == Some("host") // knife' \
   the_owner_types_to_every_seat_the_page_opens_and_a_site_seat_takes_no_other
# SI11 a mode the page's open dialog lists takes no input (aeb5c 12-11 (b): the structural check)
si '        Some("safe" | "work" | "host" | "site") => true,' \
   '        Some("safe" | "work" | "host") => true, // knife' \
   every_mode_the_page_opens_takes_the_owners_typing
# SI12 the owner's typing to a site seat refused in the real stores (the r20 fault, end to end)
sn '        Some("safe" | "work" | "host" | "site") => true,' \
   '        Some("safe" | "work" | "host") => true, // knife' \
   the_owner_types_to_every_seat_the_page_opens_and_a_site_seat_takes_no_other
# SI13 a user folder page types into a site seat (only the owner's own page does)
si '    if mode == Some("safe") {' \
   '    if mode == Some("safe") || mode == Some("site") { // knife' \
   a_site_seat_takes_the_owners_typing
