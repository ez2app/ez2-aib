#!/usr/bin/env bash
# aib-knives: os=any
# MO1–MO12 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §3, afb95 REVIEW §3 M1): a post's mood
# is 1–3 [emoji, word, why]; emoji 1–16 bytes, word 1–12 characters, why 0–200; no control or
# hidden character (is_hidden_char: bidi, LRM / RLM, zero width, Tag), the emoji's U+200D aside,
# both sides (a Tag after the why ⇒ 400; a man and a laptop joined by U+200D ⇒ taken); none beside aibd's brought-back answer;
# kept, shown, and passed on by the MCP tool.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
unit() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail threads::tests::a_mood_is_three_short_plain_fields \
  -- cargo test -p aibd --locked --lib threads::tests::a_mood_is_three_short_plain_fields; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail a_mood_is_kept_as_written_and_a_hidden_one_refused \
  -- cargo test -p aibd --locked --test threads_react a_mood_is_kept_as_written_and_a_hidden_one_refused; }
# MO1 more than three (reason: mood_taken four)
unit '        Some(Value::Array(a)) if (1..=MOOD_MAX).contains(&a.len()) => a,' '        Some(Value::Array(a)) if !a.is_empty() => a,'
# MO2 hidden characters taken: a Tag after the why (reason: mood_taken …E0041)
unit $'    c.is_control() || (crate::nav_folders::is_hidden_char(c) && !(emoji && c == \'\\u{200D}\'))' $'    c.is_control() || (crate::nav_folders::is_hidden_char(c) && !(emoji && c == \'\\u{200D}\') && false)'
# MO3 stricter, the other side: the emoji's U+200D refused (reason: mood_refused zwj)
unit $'!(emoji && c == \'\\u{200D}\'))' $'!(emoji && c == \'\\u{200D}\' && false))'
# MO4 U+200D taken in the word too (reason: mood_taken 不\u200d服)
unit $'!(emoji && c == \'\\u{200D}\'))' $'!((emoji || true) && c == \'\\u{200D}\'))'
# MO5 a line break taken (reason: mood_taken 不\n服)
unit $'    c.is_control() || (crate::nav_folders' $'    (c.is_control() && false) || (crate::nav_folders'
# MO6 the emoji's length (reason: mood_taken 😤×5)
unit '        let fits = (1..=16).contains(&e.len())' '        let fits = (1..=64).contains(&e.len())'
# MO7 the word's length (reason: mood_taken 13 characters)
unit '            && (1..=12).contains(&w.chars().count())' '            && (1..=13).contains(&w.chars().count())'
# MO8 the why's length (reason: mood_taken 201)
unit '            && y.chars().count() <= 200' '            && y.chars().count() <= 201'
# MO9 a mood beside a brought-back answer (reason: mood_on_auto)
unit $'    if auto {\n        return Err("field_not_allowed");\n    }\n    for one in list {' $'    if auto && false {\n        return Err("field_not_allowed");\n    }\n    for one in list {'
# MO10 not kept (reason: mood_not_answered)
e2e '        post_item.insert("mood".into(), m);' '        post_item.insert("mood_x".into(), m);'
# MO11 kept, not shown (reason: mood_not_answered)
e2e $'            "usage_limit",\n            "mood",\n        ] {' $'            "usage_limit",\n        ] {'
# MO12 the MCP tool drops it (reason: mood_not_passed)
python3 -I scripts/knife.py crates/aibd/src/ctl.rs \
  '        body["mood"] = args["mood"].clone();' '        body["mood_x"] = args["mood"].clone();' \
  --expect-fail ctl::tests::a_seat_posts_in_a_thread_and_calls_another_seat \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_seat_posts_in_a_thread_and_calls_another_seat
echo "knives-thread-mood: 全咬"
