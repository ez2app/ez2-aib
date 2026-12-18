#!/usr/bin/env bash
# aib-knives: os=unix
# RY9–RY12 (seat_send.rs; 18992 12-18; DESIGN-r46-reply-once-18992-1218 r2, afb95 M1 / L2): the answer is
# never typed into the dgrs seat (RA11), its allowance is spent on the letter's row (RA4 end to
# end), aibd writes the allowance on the letter (RA1 end to end), and a queued answer is typed as
# the notice too. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rs() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_send_reply_once "$3"; }
# RY9 the answer's text is typed (RA11)
rs '        Some(o) => match answer_line(&from, &o.message_id) {' '        Some(o) => match from_line(text, &o.message_id) {' \
   a_safe_seat_answers_a_full_permission_seats_letter_once_and_only_to_it
# RY10 the allowance is not written on the letter
rs '        row.item.insert("reply_allow".into(), a);' '        row.item.insert("reply_allow_".into(), a);' \
   a_safe_seat_answers_a_full_permission_seats_letter_once_and_only_to_it
# RY11 the allowance is not spent (a second answer goes)
rs '        let Some(item) = crate::reply_once::spent(&o.item, &message_id) else {' '        let Some(item) = Some(o.item.clone()).filter(|_| !message_id.is_empty()) else {' \
   a_safe_seat_answers_a_full_permission_seats_letter_once_and_only_to_it
# RY12 a queued answer is typed with its text
sl() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_send::tests::$3"; }
sl '        return answer_line(r.from_key.trim_start_matches("seat:"), letter);' '        return from_line(text, letter);' \
   a_queued_answer_is_typed_as_the_notice_without_its_words
