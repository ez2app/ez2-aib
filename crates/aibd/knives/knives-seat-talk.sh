#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_talk: 重開 on a new conversation, or on the one left last (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sta-word (a word aibd does not know is read as a plain restart)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        Some(_) => None,' \
  '        Some(_) => Some(Talk::AsItWas),' \
  --expect-fail 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another' \
  -- cargo test -p aibd --locked --lib 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another'
# sta-new (the seat does not keep its new conversation)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    let kept = swap(st, seat_id, old, conv).await;' \
  '    let kept = swap(st, seat_id, Some(conv.clone()), conv).await;' \
  --expect-fail 'an_open_seat_goes_on_with_the_persona_last_confirmed' \
  -- cargo test -p aibd --locked --test seat_persona_kept 'an_open_seat_goes_on_with_the_persona_last_confirmed'
# sta-gone (a conversation that is gone is gone back to)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        .any(|c| crate::revive::claude_dir_for(c, cwd).join(&name).is_file())' \
  '        .any(|c| !crate::revive::claude_dir_for(c, cwd).join(&name).is_dir())' \
  --expect-fail 'an_open_seat_goes_on_with_the_persona_last_confirmed' \
  -- cargo test -p aibd --locked --test seat_persona_kept 'an_open_seat_goes_on_with_the_persona_last_confirmed'
# sta-brand (a brand that cannot go back is not refused as such)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    if meta.provider != "claude" {' \
  '    if meta.provider.is_empty() {' \
  --expect-fail 'an_open_seat_goes_on_with_the_persona_last_confirmed' \
  -- cargo test -p aibd --locked --test seat_persona_kept 'an_open_seat_goes_on_with_the_persona_last_confirmed'
# STA0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name STA0 \
  --mark crates/aibd/src/seat_talk.rs "/// The conversation left last that claude still has, in any folder a seat may use." \
  --named 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another' \
  -- cargo test -p aibd --locked --lib -- seat_talk::
