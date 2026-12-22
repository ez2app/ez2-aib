#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_persona: an open seat goes on with the persona last confirmed, and says which version it runs on (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# spe-site (a site seat is given a kept text: its card is checked against the persona folder at each start)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '        Err(e) if !may_keep(mode) => return Err(e),' \
  '        Err(e) if !may_keep(mode) && dir.as_os_str().is_empty() => return Err(e),' \
  --expect-fail 'seat_persona::tests::a_version_no_seat_was_given_falls_back_to_this_seats_own' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::a_version_no_seat_was_given_falls_back_to_this_seats_own'
# spe-hash (a kept copy is given without its hash being checked again)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '    card_text(&p, sha).ok().map(|_| p)' \
  '    p.is_file().then_some(p)' \
  --expect-fail 'seat_persona::tests::a_card_edited_outside_gives_the_version_the_list_names' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::a_card_edited_outside_gives_the_version_the_list_names'
# spe-resumed (a conversation gone on with is told as renewed)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '    let began = if s.resumed {' \
  '    let began = if s.resumed && s.conv.is_empty() {' \
  --expect-fail 'seat_persona::tests::a_conversation_keeps_the_version_it_began_with' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::a_conversation_keeps_the_version_it_began_with'
# spe-archived (an open seat whose persona was archived is left stopped again)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '            Err("persona_archived") => db.alias_resolve(&asked).ok().map(|u| (u, true)),' \
  '            Err("persona_archived") => None,' \
  --expect-fail 'an_open_seat_goes_on_with_the_persona_last_confirmed' \
  -- cargo test -p aibd --locked --test seat_persona_kept 'an_open_seat_goes_on_with_the_persona_last_confirmed'
# spe-archived-host (a seat that manages a host goes on with an archived persona)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '    if archived && !may_keep(mode) {' \
  '    if archived && !may_keep(mode) && uid.is_empty() {' \
  --expect-fail 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed'
# spe-gone-host (the same with one gone from the list)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '    if !may_keep(mode) {' \
  '    if !may_keep(mode) && uid.is_empty() {' \
  --expect-fail 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed'
# spe-kinds (another kind of seat may go on)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '    matches!(mode, "safe" | "work" | "dgrs")' \
  '    mode != "site"' \
  --expect-fail 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed'
# spe-archived-said (an archived persona is used unsaid)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '        .or(archived.then_some("persona_archived"));' \
  '        .or(None);' \
  --expect-fail 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::who_goes_on_with_a_persona_that_is_not_as_confirmed'
# spe-room (another brand takes the places of what can be gone back to)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '        self.brand.as_deref().is_none_or(|b| b == "claude")' \
  '        self.brand.as_deref().is_none_or(|b| !b.is_empty())' \
  --expect-fail 'seat_persona::tests::only_what_claude_can_go_on_with_takes_a_place' \
  -- cargo test -p aibd --locked --lib 'seat_persona::tests::only_what_claude_can_go_on_with_takes_a_place'
# SPE0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name SPE0 \
  --mark crates/aibd/src/seat_persona.rs "/// How many left conversations are remembered." \
  --named 'seat_persona::tests::a_card_edited_outside_gives_the_version_the_list_names' \
  --named 'seat_persona::tests::a_version_no_seat_was_given_falls_back_to_this_seats_own' \
  --named 'seat_persona::tests::a_conversation_keeps_the_version_it_began_with' \
  -- cargo test -p aibd --locked --lib -- seat_persona::
