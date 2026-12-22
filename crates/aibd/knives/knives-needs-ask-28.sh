#!/usr/bin/env bash
# aib-knives: os=unix
# NEA (待決收齊, aibd::needs::ask_card): a claude seat that only says it waits is asked once a turn to put its card up:
# off until turned on, never twice, never with a card there, never on a doubt; its words are looked at with set phrases.
# Every mutant keeps the changed names in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
a() { python3 -I scripts/knife.py crates/aibd/src/needs/ask_card.rs "$1" "$2" --expect-fail "needs::ask_card::tests::$3" -- cargo test -p aibd --locked --lib "needs::ask_card::tests::$3"; }
w() { python3 -I scripts/knife.py crates/aibd/src/needs/wait_words.rs "$1" "$2" --expect-fail "needs::wait_words::tests::$3" -- cargo test -p aibd --locked --lib "needs::wait_words::tests::$3"; }
# NEA0 the control: a word in a comment changes nothing
cargo run -q -p aib-xtask --locked -- knife-control --name NEA0 \
  --mark crates/aibd/src/needs/ask_card.rs '/// Whether a seat opened in' \
  --run 'test needs::ask_card::=7' --run 'test needs::wait_words::=3' \
  -- cargo test -p aibd --locked --lib needs::
# NEA1 on when nothing is kept
a '    crate::page_prefs::get(data, crate::page_prefs::ASK_CARD).is_ok_and(|(v, _)| v["on"] == true)' '    crate::page_prefs::get(data, crate::page_prefs::ASK_CARD).is_ok_and(|(v, _)| v["on"] != false)' it_is_off_until_turned_on
# NEA2 a turn already held back is held again
a '    if hook["stop_hook_active"] == true || hook["hook_event_name"] != "Stop" {' '    if hook["stop_hook_active"] == "x" || hook["hook_event_name"] != "Stop" {' a_turn_is_asked_about_once_and_only_when_it_waits
# NEA3 an earlier turn's words are taken for this one's
a '        if row["type"] == "user" && crate::now_gate::is_turn_start(&row) {' '        if row["type"] == "users" && crate::now_gate::is_turn_start(&row) {' a_turn_is_asked_about_once_and_only_when_it_waits
# NEA4 held back though it is not known whether there is a card
a '    if card["on"] != true || card["has"] != false {' '    if card["on"] != true || card["has"] == true {' it_holds_a_turn_back_only_with_no_card_there
# NEA5 a seat that broke counts as having a card
a '    if mine.any(|n| OWN.contains(&n.kind)) {' '    if mine.any(|n| OWN.contains(&n.kind) || n.kind == super::BROKEN) {' only_the_seats_own_question_is_its_card
# NEA10 a kind of its own that was not read is no card, and the turn is held
a '    read.then_some(false)' '    Some(false).filter(|_| read || !list.unread.is_empty())' only_the_seats_own_question_is_its_card
# NEA6 the hook takes the place of the status gate
a '        stop.push(entry);' '        *stop = vec![entry];' the_hook_goes_into_the_one_settings_there_is
# NEA9 the hook is added again at each start of the seat
a '    if !stop.contains(&entry) {' '    if !stop.contains(&entry) || !stop.is_empty() {' the_hook_goes_into_the_one_settings_there_is
# NEA7 what is quoted counts as the seat's own words
w "        ('「', '」')," "        ('」', '「')," a_turn_that_does_not_is_left_alone
# NEA8 the middle of a long answer counts
w '    let from = blocks.len().saturating_sub(BLOCKS);' '    let from = blocks.len().saturating_sub(BLOCKS * 99);' only_the_end_of_the_turn_counts
# NEA11 the check takes any value of the key it learned (R29)
python3 -I scripts/knife.py crates/aibd/src/seat_now.rs \
  '            let card = body[crate::needs::ask_card::ASKS] == true;' \
  '            let card = !body[crate::needs::ask_card::ASKS].is_null();' \
  --expect-fail a_turn_that_says_it_waits_is_held_once_only_when_on_and_with_no_card \
  -- cargo test -p aibd --locked --test needs a_turn_that_says_it_waits_is_held_once_only_when_on_and_with_no_card
