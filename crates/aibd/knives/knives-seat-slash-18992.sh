#!/usr/bin/env bash
# aib-knives: os=unix
# SL (afb95 OPINION-seat-slash-skill-afb95-1209 M; 5b560 12-09): claude runs a text block that starts with `/name` as the receiving seat's
# own skill. Words that are not the person's (another seat, a user folder page, aibd's reminder / work order / sent-back step) go in one
# block that starts with `[aibd]`; the person's own words (person_line, a thread post by the person) keep a block of their own (#999).
# Every mutant keeps the changed name in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
s() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "seat_send::tests::$3" -- cargo test -p aibd --locked --lib "seat_send::tests::$3"; }
# SL-K1 the not-the-person's text is its own block again (the bug)
s '        { "type": "text", "text": format!("{marker}\n{text}") },' '        { "type": "text", "text": marker }, { "type": "text", "text": text },' only_the_persons_slash_starts_a_block
# SL-K2 a thread post by the person loses its own block (the person's /name is no longer a skill)
s '    if person {' '    if person && text.is_empty() {' only_the_persons_slash_starts_a_block
# SL-K3 the person's one-to-one post is folded into one block too
s '    line_with(text, "[aibd] 來自 真人:共同對話裡點名你。")' '    one_block(text, "[aibd] 來自 真人:共同對話裡點名你。")' only_the_persons_slash_starts_a_block
# SL-K4 a user folder page's one-to-one row is taken as the owner's
s '        None if by_person(r) && !from_user_page(r) => person_line(text),' '        None if by_person(r) && !from_user_page(r).then_some(false).unwrap_or(false) => person_line(text),' a_call_in_a_thread_says_where_and_how_to_answer
# SL-K5 a user folder page's thread post is taken as the person's
s '    let person = matches!(from, Caller::Person);' '    let person = matches!(from, Caller::Person | Caller::UserPage);' only_the_persons_slash_starts_a_block
# SL-K6 a seat's own next step sent back is its own block
s '    one_block(text, NEXT_MARKER)' '    line_with(text, NEXT_MARKER)' only_the_persons_slash_starts_a_block
# afb95 REVIEW-seat-slash M1 / M2: what a user folder page types in a seat's box, and its one-to-one row
i() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "seat_input::tests::$3" -- cargo test -p aibd --locked --lib "seat_input::tests::$3"; }
e() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_user_pages_slash_reaches_the_seat_in_aibds_block_and_its_row_says_so -- cargo test -p aibd --locked --test seat_slash_user_page; }
# SL-K7 a user folder page's typed text is its own block again
i '        true => crate::seat_send::user_page_line(text),' '        true => user_line(text).or(crate::seat_send::user_page_line(text)),' only_the_owners_typed_slash_starts_a_block
# SL-K8 the owner's typed text is folded under aibd's mark (the owner's /name is no longer a skill)
i '        false => user_line(text),' '        false => crate::seat_send::user_page_line(text).or(user_line(text)),' only_the_owners_typed_slash_starts_a_block
# SL-K9 type_to_seat keeps the owner's line for a user folder page
e crates/aibd/src/seat_input.rs '    let line = if user_page {' '    let line = if user_page && text.is_empty() {'
# SL-K10 the one-to-one row forgets it came from a user folder page
e crates/aibd/src/messages.rs '        ("user_page", json!(typed.user_page)),' '        ("user_page", json!(typed.user_page && typed.len == 0)),'
