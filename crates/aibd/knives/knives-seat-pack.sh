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
  '    Ok(emitted_result && exit_ok && !failed && brand.in_talk())' \
  '    Ok(emitted_result && brand.in_talk())' \
  --expect-fail 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed'
# sp-no-result (a program that ended well with no answer counts as told)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs \
  '    Ok(emitted_result && exit_ok && !failed && brand.in_talk())' \
  '    Ok(exit_ok && !failed && brand.in_talk())' \
  --expect-fail 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::the_first_words_go_again_after_a_turn_that_failed'
# sp-taken (words the seat took count as heard, whatever became of the turn)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs \
  '    Ok(emitted_result && exit_ok && !failed && brand.in_talk())' \
  '    Ok(turns.limit > Duration::ZERO)' \
  --expect-fail 'turn_wire::tests::words_taken_before_a_turn_failed_are_not_heard' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::words_taken_before_a_turn_failed_are_not_heard'
# sp-no-name (the next turn begins a conversation that is told nothing)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs \
  '    Ok(emitted_result && exit_ok && !failed && brand.in_talk())' \
  '    Ok(emitted_result && exit_ok && !failed)' \
  --expect-fail 'turn_wire::tests::the_first_words_go_again_into_a_conversation_that_knows_nothing' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::the_first_words_go_again_into_a_conversation_that_knows_nothing'
# sp-stopped (a turn stopped after its model spoke is told all of it again)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs \
  '            heard |= of("assistant").is_some();' \
  '            heard |= of("assistant").is_some_and(|v| v.is_null());' \
  --expect-fail 'turn_wire::tests::a_stopped_turn_was_heard_when_its_model_did_something' \
  -- cargo test -p aibd --locked --lib 'turn_wire::tests::a_stopped_turn_was_heard_when_its_model_did_something'
# sp-grok-made (grok is asked to pick up a conversation that is not there)
python3 -I scripts/knife.py crates/aibd/src/grok_wire.rs \
  '        turn_args(&words, usize::from(self.made), &file)' \
  '        turn_args(&words, turn, &file)' \
  --expect-fail 'grok_wire::tests::a_conversation_is_picked_up_only_once_it_is_there' \
  -- cargo test -p aibd --locked --lib 'grok_wire::tests::a_conversation_is_picked_up_only_once_it_is_there'
# sp-agy-work (agy work seats are not told)
python3 -I scripts/knife.py crates/aibd/src/agy_work.rs \
  '                first: crate::seat_pack::FirstWords::new(persona),' \
  '                first: crate::seat_pack::FirstWords::new(persona.and(None)),' \
  --expect-fail 'seat_pack::tests::an_open_and_every_later_start_ask_here' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::an_open_and_every_later_start_ask_here'
# sp-agy-turn (an agy work turn that failed counts as told)
python3 -I scripts/knife.py crates/aibd/src/agy_work.rs \
  '                    self.first.turn_over(!is_err);' \
  '                    self.first.turn_over(is_err || !is_err);' \
  --expect-fail 'agy_work::tests::a_work_seat_is_told_its_rules_until_a_turn_heard_them' \
  -- cargo test -p aibd --locked --lib 'agy_work::tests::a_work_seat_is_told_its_rules_until_a_turn_heard_them'
# sp-mode (a seat started again in another mode is told the old one)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '                crate::seats::seat_prompt_file(&private, &m, role.as_ref(), persona.as_deref()).ok()' \
  '                crate::seats::seat_prompt_file(&private, &m.replace("safe", "work"), role.as_ref(), persona.as_deref()).ok()' \
  --expect-fail 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins' \
  -- cargo test -p aibd --locked --test seat_first_words 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins'
# sp-mode-session (the same for the brands told by their session)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '            crate::seat_pack::rules(&meta.provider, &mode, role.as_ref(), card.as_deref()),' \
  '            crate::seat_pack::rules(&meta.provider, "safe", role.as_ref(), card.as_deref()),' \
  --expect-fail 'seat_pack::tests::an_open_and_every_later_start_ask_here' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::an_open_and_every_later_start_ask_here'
# sp-marks (a card that looks like the marks stays so)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        out.push(if word.eq_ignore_ascii_case("aib") {' \
  '        out.push(if word == "AiB" {' \
  --expect-fail 'seat_pack::tests::the_words_in_a_message_say_where_they_end' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::the_words_in_a_message_say_where_they_end'
# sp-code (each start has the same marks)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        let code = crate::preview::sha256_hex(format!("{from}{n}").as_bytes())[..6].to_owned();' \
  '        let code = crate::preview::sha256_hex(format!("{}{n}", from.len()).as_bytes())[..6].to_owned();' \
  --expect-fail 'seat_pack::tests::the_words_in_a_message_say_where_they_end' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::the_words_in_a_message_say_where_they_end'
# sp-order (which part wins is not said)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        "前面的贏後面的：權限 → 人格。\n\' \
  '        "\n\' \
  --expect-fail 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card'
# sp-rule-block (words between two rules at the top are cut)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '    match crate::persona_write::front_block(text).filter(|b| is_attributes(b)) {' \
  '    match crate::persona_write::front_block(text).filter(|b| is_attributes(b) || !b.is_empty()) {' \
  --expect-fail 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else'
# sp-no-words (「已套用」 of a card with no words)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '    let told = crate::seat_pack::told(&req.provider, has_words);' \
  '    let told = crate::seat_pack::told(&req.provider, has_words || persona_file.is_some());' \
  --expect-fail 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins' \
  -- cargo test -p aibd --locked --test seat_first_words 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins'
# sp-restart (a seat started again is not told: another account, model or brand, aibd's own start)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '    if crate::seat_pack::by_session(&meta.provider) {' \
  '    if crate::seat_pack::by_session(&meta.provider) && meta.provider == "codex" {' \
  --expect-fail 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins' \
  -- cargo test -p aibd --locked --test seat_first_words 'every_brand_is_given_its_mode_and_persona_when_a_conversation_begins'
# sp-table (the page is told another way for a brand than an open takes)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '        .map(|b| ((*b).to_owned(), json!(place(b).map(Place::as_str))))' \
  '        .map(|b| ((*b).to_owned(), json!(place(b).filter(|_| *b != "agy").map(Place::as_str))))' \
  --expect-fail 'seat_pack::tests::the_table_of_brands_is_what_an_open_does' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::the_table_of_brands_is_what_an_open_does'
# sp-table-rules (a brand whose words go another way, the table as before)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '    if place(provider) != Some(Place::FirstMessage) {' \
  '    if place(provider) != Some(Place::FirstMessage) || provider == "agy" {' \
  --expect-fail 'seat_pack::tests::the_table_of_brands_is_what_an_open_does' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::the_table_of_brands_is_what_an_open_does'
# SPK0 control: a word after a comment changes nothing; the tests above stay green
cargo run -q --locked -p aib-xtask -- knife-control --name SPK0 \
  --mark crates/aibd/src/seat_pack.rs "/// The marks around the words where they share one message with the person's." \
  --named 'seat_pack::tests::every_brand_is_told_its_mode_then_its_card' \
  --named 'seat_pack::tests::a_cards_attributes_are_left_out_and_nothing_else' \
  --named 'seat_pack::tests::an_open_says_where_the_persona_goes' \
  -- cargo test -p aibd --locked --lib -- seat_pack::
