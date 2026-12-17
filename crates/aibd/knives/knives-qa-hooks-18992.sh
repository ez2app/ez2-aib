#!/usr/bin/env bash
# aib-knives: os=unix
# 問答 hooks (18992 DESIGN-qa-pair-aibd r4; afb95 appendix 1 L1): only the built-in page's own
# send and a card the person pressed are questions, said with the write itself; every other
# write freezes the open question; a failed write puts back what it changed; a seat's token
# reads none of it. Each, broken, turns qa_pairs' hook test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hk() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "qa_pairs::tests::$4"; }
# QH1 a user folder page's or a carried pairing's send is a question
hk seat_input.rs '    let person_asks = !page.carried && !held_as_user_page(&page).await;' \
   '    let person_asks = !page.carried || !held_as_user_page(&page).await;' \
   only_the_persons_send_and_a_pressed_card_are_questions
# QH2 every typing to a seat (aibd's own first lines too) is a question
hk seat_input.rs '    type_to_seat_as(st, page, seat_id, text, None).await' \
   '    type_to_seat_as(st, page, seat_id, text, Some(crate::qa_pairs::Ask { source: crate::qa_pairs::Source::Input, words: text.to_owned(), full: text.to_owned() }).filter(|_| text.is_empty())).await' \
   only_the_persons_send_and_a_pressed_card_are_questions
# QH3 a seat's token reads the questions
hk seat_input.rs '            if crate::qa_pairs::is_act(&body) {' '            if crate::qa_pairs::is_act(&body) && body.is_null() {' \
   only_the_persons_send_and_a_pressed_card_are_questions
# QH4 a write not the person's freezes nothing
hk sessions.rs '            (Some(q), None) => q.other_writes(seat_id, fresh),' '            (Some(q), None) => q.other_writes("", fresh),' \
   only_the_persons_send_and_a_pressed_card_are_questions
# QH5 a failed write keeps what it changed
hk sessions.rs '                        q.undo(&qa_undo2);' '                        q.undo(&crate::qa_pairs::Undo::Nothing); let _ = &qa_undo2;' \
   only_the_persons_send_and_a_pressed_card_are_questions
# QH6 a letter into a turn under way is taken as starting one, and freezes the question (reason: other_write_not_frozen)
hk sessions.rs '            (Some(q), None) => q.other_writes(seat_id, fresh),' '            (Some(q), None) => q.other_writes(seat_id, fresh || true),' \
   only_the_persons_send_and_a_pressed_card_are_questions
