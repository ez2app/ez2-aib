#!/usr/bin/env bash
# aib-knives: os=unix
# How a bot's letter stands, as the page reads it (crates/aibd/src/bot/queue.rs shown, said on
# calls[].bot by threads.rs). Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
q() { python3 -I scripts/knife.py crates/aibd/src/bot/queue.rs "$1" "$2" --expect-fail "bot::queue::tests::$3" \
        -- cargo test -p aibd --locked --lib "bot::queue::tests::$3"; }
# BLS1 a letter closed with no answer is said answered
q '        Some("done") if word("done_why").is_some_and(|w| NOT_ANSWERED.contains(&w)) => {' \
  '        Some("done") if word("done_why").is_some_and(|w| w.is_empty() && NOT_ANSWERED.contains(&w)) => {' \
  a_letters_row_reads_as_one_status
# BLS2 an answer that waits for its conversation is said late
q '        _ if held => (Status::Answered, false),' \
  '        _ if held && failed => (Status::Answered, false),' \
  a_letters_row_reads_as_one_status
# BLS3 a paused seat's letter does not say so
q '        "paused": waits && seat.paused})' \
  '        "paused": !waits && seat.paused})' \
  a_letters_row_reads_as_one_status
# BLS4 a program seat's call is given a bot's status
python3 -I scripts/knife.py crates/aibd/src/bot/queue.rs \
  '            let p = provider(id).filter(|p| crate::bot::is_bot(p))?;' \
  '            let p = provider(id).map(|p| if crate::bot::is_bot(&p) { p } else { crate::bot::DUET.to_owned() })?;' \
  --expect-fail 'bot::queue::tests::only_bot_seats_are_looked_up' \
  -- cargo test -p aibd --locked --lib 'bot::queue::tests::only_bot_seats_are_looked_up'
# BLS5 the held letters of another seat are named
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '        .filter(|(_, l)| l.seat == seat)' \
  '        .filter(|(_, l)| l.seat == seat || !l.seat.is_empty())' \
  --expect-fail 'bot::held::tests::a_held_letter_is_named_for_its_own_seat_only' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::a_held_letter_is_named_for_its_own_seat_only'
