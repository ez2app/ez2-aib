#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_pack: every brand is told its mode and persona, whichever way its seat starts (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sp-place (one brand is left without its words)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        "grok" | "copilot" | "agy" => Some(Place::FirstMessage),' \
  '        "grok" | "copilot" => Some(Place::FirstMessage),' \
  --expect-fail 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card'
# sp-attributes (the card's attributes go to the AI)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        Some(block) => &text[block.len()..],' \
  '        Some(block) => &text[block.len() - block.len()..],' \
  --expect-fail 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else'
# sp-told (「已套用」 of what is still to be given)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        "applied": matches!(by, Some(Place::SystemPrompt | Place::DeveloperInstructions)),' \
  '        "applied": by.is_some(),' \
  --expect-fail 'seat_pack::tests::an_open_says_where_the_persona_goes' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::an_open_says_where_the_persona_goes'
# sp-failed (a first turn that failed counts as told)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs \
  '    Ok(exit_ok && !failed)' \
  '    Ok(exit_ok || failed)' \
  --expect-fail 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed'
# sp-restart (a seat started again is not told: another account, model or brand, aibd's own start)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '    if crate::seat_pack::by_session(&meta.provider) {' \
  '    if crate::seat_pack::by_session(&meta.provider) && meta.provider == "codex" {' \
  --expect-fail 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins' \
  -- cargo test -p aibd --locked --test seat_first_words 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins'
# SPK0 control: a word after a comment changes nothing; the tests above stay green
cargo run -q --locked -p aib-xtask -- knife-control --name SPK0 \
  --mark crates/aibd/src/seat_pack.rs "/// The marks around the words where they share one message with the person's." \
  --named 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card' \
  --named 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else' \
  --named 'seat_pack::tests::an_open_says_where_the_persona_goes' \
  -- cargo test -p aibd --locked --lib -- seat_pack::
