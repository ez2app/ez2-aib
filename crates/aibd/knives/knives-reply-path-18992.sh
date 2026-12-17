#!/usr/bin/env bash
# aib-knives: os=unix
# NR1–NR5 (18992 12-18; DESIGN-r46-msg-need-wake r2 §3, afb95 REVIEW-r46-msg-need-wake L1; 9ad07
# q_56fa06f3 2 / q_c3ad64b4): a seat's letter to a seat that cannot write back says so in the
# answer, and nowhere else; a thread that refuses a seat says which limit, in plain words, and the
# quiet limit never sends the seat to another way of talking. Each rule, broken, turns its own
# test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ss() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_send::tests::$3"; }
si() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_send_reply_path "$3"; }
th() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "threads::tests::$3"; }
# NR1 a receiver that cannot write back is not said
ss '        Err(_) => json!({"reply_path": "none", "reply_words": REPLY_NONE_WORDS}),' \
   '        Err(_) => json!({}),' \
   reply_path_is_none_only_when_the_receiver_cannot_send_back
# NR2 the way back is judged the way the letter went (sender → receiver)
ss '    match may_send(to_mode, from_mode, dgrs_on) {' '    match may_send(from_mode, to_mode, dgrs_on) {' \
   reply_path_is_none_only_when_the_receiver_cannot_send_back
# NR3 the letter's answer does not carry it (judged for the sender's own mode both ways)
si '        &reply_path(fm.mode.as_deref(), tm.mode.as_deref(), dgrs_on),' \
   '        &reply_path(fm.mode.as_deref(), fm.mode.as_deref(), dgrs_on),' \
   a_letter_to_a_seat_that_cannot_write_back_says_so
# NR4 the quiet limit's words are not its own
th '        "thread_needs_a_person" => {' '        "thread_needs_a_person_" => {' \
   seats_stop_after_twenty_posts_without_a_person_and_a_minute_takes_twenty
# NR5 the minute limit says to wait for a person
th '            "not posted: this thread took 20 posts in the last minute; post again in 60 seconds"' \
   '            "not posted: wait for a person"' \
   seats_stop_after_twenty_posts_without_a_person_and_a_minute_takes_twenty
