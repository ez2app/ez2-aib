#!/usr/bin/env bash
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
