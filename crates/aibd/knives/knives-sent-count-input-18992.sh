#!/usr/bin/env bash
# aib-knives: os=unix
# SI1–SI4 (18992 12-17; 9ad07 DESIGN-sent-count-autofav r1 §2-3, afb95 L3): seat_input counts a
# person's send only once it reached the seat, one idem_key once, refuses a bad idem_key, and
# says what was counted. Each, broken, turns its own test red and still builds under -D warnings.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
si() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail a_send_is_counted_once_per_idem_key_and_the_answer_says_so \
  -- cargo test -p aibd --locked --test chat_keep a_send_is_counted_once_per_idem_key_and_the_answer_says_so; }
# SI1 the idem_key is not passed on (reason: idem_counted_twice)
si '            crate::chat_keep::history_add(&dir, &t, &to, idem_key.as_deref())' '            crate::chat_keep::history_add(&dir, &t, &to, idem_key.as_deref().filter(|_| false))'
# SI2 a bad idem_key is taken (reason: bad_idem_key_taken)
si '    (1..=128).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_graphic())' '    (1..=128).contains(&k.len()) || k.bytes().all(|b| b.is_ascii_graphic())'
# SI3 the answer does not say the count (reason: answer_no_count)
si '            "history": history.map(|h| json!({"n": h.n, "count": h.count,' '            "history": history.map(|h| json!({"n": h.n, "count": h.count * 0,'
# SI4 a late send (202) is counted before it reached the seat (reason: late_counted)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '    if !page.carried && !held_as_user_page(&page).await && !late {' \
  '    if !page.carried && !held_as_user_page(&page).await && (!late || true) {' \
  --expect-fail a_provider_that_stops_reading_gets_busy_not_a_hang \
  -- cargo test -p aibd --locked --test seat_input a_provider_that_stops_reading_gets_busy_not_a_hang
echo "knives-sent-count-input: 全咬"
