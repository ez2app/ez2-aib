#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_persona: an open seat goes on with the persona last confirmed, and says which version it runs on (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# spe-site (a site seat is given a kept text: its card is checked against the persona folder at each start)
python3 -I scripts/knife.py crates/aibd/src/seat_persona.rs \
  '        Err(e) if mode == crate::site_seat::MODE => return Err(e),' \
  '        Err(e) if mode == crate::site_seat::MODE && dir.as_os_str().is_empty() => return Err(e),' \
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
  '            Err("persona_archived") => db.alias_resolve(&asked).map_err(|_| "store"),' \
  '            Err("persona_archived") => db.alias_resolve(&asked).map_err(|_| "store").and(Err("store")),' \
  --expect-fail 'an_open_seat_goes_on_with_the_persona_last_confirmed' \
  -- cargo test -p aibd --locked --test seat_persona_kept 'an_open_seat_goes_on_with_the_persona_last_confirmed'
# SPE0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name SPE0 \
  --mark crates/aibd/src/seat_persona.rs "/// How many left conversations are remembered." \
  --named 'seat_persona::tests::a_card_edited_outside_gives_the_version_the_list_names' \
  --named 'seat_persona::tests::a_version_no_seat_was_given_falls_back_to_this_seats_own' \
  --named 'seat_persona::tests::a_conversation_keeps_the_version_it_began_with' \
  -- cargo test -p aibd --locked --lib -- seat_persona::
