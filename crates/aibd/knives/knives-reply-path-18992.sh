#!/usr/bin/env bash
# aib-knives: os=unix
# NR1–NR3, NR7, NR8, NR10, HH1, HH2 (seat_send.rs; 18992 12-18; DESIGN-r46-msg-need-wake r2 §1 A3 / §3; 9ad07
# q_56fa06f3 2): a seat's letter to a seat that cannot write back says so in the answer; a letter
# names its kind from a fixed list, kept on the letter. (Thread words: knives-thread-words-18992.sh;
# closing with evidence: knives-letter-kind-done-18992.sh; the tool: knives-seat-send-tool-18992.sh.)
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ss() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_send::tests::$3"; }
si() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_send_reply_path "$3"; }
lk() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test letter_kind "$3"; }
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
# NR7 a kind not on the list is taken (as other)
lk '            .and_then(|k| LETTER_KINDS.iter().copied().find(|x| *x == k)),' \
   '            .map(|k| LETTER_KINDS.iter().copied().find(|x| *x == k).unwrap_or("other")),' \
   a_work_order_is_closed_with_evidence_and_a_plain_letter_with_a_reason
# NR8 the kind asked is not kept on the letter
lk '    row.item.insert("kind".into(), json!(kind));' '    row.item.insert("kind_asked".into(), json!(kind));' \
   a_work_order_is_closed_with_evidence_and_a_plain_letter_with_a_reason
# NR10 the kinds that need evidence are the wrong ones (pipeline by a reason; other needs evidence)
lk 'pub const CLOSE_NEEDS_EVIDENCE: [&str; 2] = ["order", "pipeline"];' \
   'pub const CLOSE_NEEDS_EVIDENCE: [&str; 2] = ["order", "other"];' \
   a_work_order_is_closed_with_evidence_and_a_plain_letter_with_a_reason
# HH1 a letter that could not be given is not held for the person
ss '            if HOLD_CODES.contains(code) {' '            if HOLD_CODES.contains(code) && code.is_empty() {' \
   a_letter_that_could_not_be_given_waits_for_the_person
# HH2 a letter the seat never takes is held too
ss '    "seat_input_closed",' '    "seat_takes_no_input", "seat_input_closed",' \
   a_letter_that_could_not_be_given_waits_for_the_person
